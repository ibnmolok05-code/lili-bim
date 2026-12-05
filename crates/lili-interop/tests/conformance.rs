//! Runs the crate against `conformance/*.json`.
//!
//! The same fixtures are what the non-Rust member (LiliType) tests its adapter
//! against, so "passes conformance" means the same thing everywhere.

use lili_interop::{
    argv::{parse_args, ArgError, Theme},
    exit::Exit,
    fonts::{EmbedDenied, EmbedTarget, FontIndex},
    handoff::{Envelope, FailureCode, HandoffError, Intent, RunResult},
    presets::Preset,
    project::{Kind, Output, Project, ProjectError},
};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn conf_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance")
}

fn read(name: &str) -> Value {
    let p = conf_dir().join(name);
    let raw = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    serde_json::from_str(&raw).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn temp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lili-conf-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn argv_matches_fixtures() {
    let cases = read("argv.json");
    for case in cases.as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let args: Vec<String> = case["args"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap().to_string())
            .collect();
        let expect = &case["expect"];
        let got = parse_args(args);
        if expect["ok"].as_bool().unwrap() {
            let a = got.unwrap_or_else(|e| panic!("{name}: unexpected error {e:?}"));
            let s = |k: &str| expect[k].as_str().map(|v| v.to_string());
            if let Some(v) = s("open") {
                assert_eq!(
                    a.open.as_ref().map(|p| p.display().to_string()),
                    Some(v),
                    "{name}: open"
                );
            }
            if let Some(v) = s("export") {
                assert_eq!(
                    a.export.as_ref().map(|p| p.display().to_string()),
                    Some(v),
                    "{name}: export"
                );
            }
            if let Some(v) = s("handoff") {
                assert_eq!(
                    a.handoff.as_ref().map(|p| p.display().to_string()),
                    Some(v),
                    "{name}: handoff"
                );
            }
            if let Some(v) = s("export_preset") {
                assert_eq!(a.export_preset, Preset::parse(&v), "{name}: preset");
            }
            if let Some(v) = s("lang") {
                assert_eq!(a.lang.as_deref(), Some(v.as_str()), "{name}: lang");
            }
            if let Some(v) = s("theme") {
                let t = match v.as_str() {
                    "dark" => Theme::Dark,
                    "light" => Theme::Light,
                    _ => Theme::System,
                };
                assert_eq!(a.theme, Some(t), "{name}: theme");
            }
            assert_eq!(
                a.quiet,
                expect["quiet"].as_bool().unwrap_or(false),
                "{name}: quiet"
            );
            assert_eq!(
                a.new_window,
                expect["new_window"].as_bool().unwrap_or(false),
                "{name}: new_window"
            );
            if let Some(p) = expect["page"].as_u64() {
                assert_eq!(a.page, Some(p as u32), "{name}: page");
            }
        } else {
            let err = got.expect_err(&format!("{name}: expected an error"));
            let flag = expect["flag"].as_str().unwrap_or("");
            match expect["error"].as_str().unwrap() {
                "unknown-flag" => {
                    assert_eq!(err, ArgError::UnknownFlag(flag.to_string()), "{name}")
                }
                "missing-value" => {
                    assert_eq!(err, ArgError::MissingValue(flag.to_string()), "{name}")
                }
                "bad-value" => assert!(matches!(err, ArgError::BadValue { .. }), "{name}: {err:?}"),
                other => panic!("{name}: unknown expected error {other}"),
            }
        }
    }
}

#[test]
fn exit_codes_match_fixtures() {
    let f = read("exit-codes.json");
    let pairs = [
        ("ok", Exit::Ok),
        ("bad-args", Exit::BadArgs),
        ("file-missing", Exit::FileMissing),
        ("unsupported", Exit::Unsupported),
        ("license", Exit::License),
        ("export-failed", Exit::ExportFailed),
        ("target-missing", Exit::TargetMissing),
        ("hub-missing", Exit::HubMissing),
    ];
    for (name, code) in pairs {
        assert_eq!(f[name].as_i64().unwrap() as i32, code.code(), "{name}");
    }
}

#[test]
fn presets_match_fixtures() {
    let f = read("presets.json");
    for (name, rights) in f.as_object().unwrap() {
        let preset = Preset::parse(name).unwrap_or_else(|| panic!("preset {name}"));
        let expected: Vec<&str> = rights
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        let got: Vec<&str> = preset
            .required_embedding()
            .iter()
            .map(|t| t.as_str())
            .collect();
        assert_eq!(got, expected, "{name}");
    }
}

#[test]
fn fonts_match_fixtures() {
    let f = read("fonts.json");
    let index = FontIndex::from_json(&f["index"].to_string()).unwrap();
    for case in f["cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let allowed = case["allowed"].as_bool().unwrap();
        let result = if case.get("embedded").is_some() || case.get("declared").is_some() {
            let declared = case["declared"].as_str().unwrap_or("");
            let embedded = case["embedded"].as_str();
            let preset = Preset::parse(case["preset"].as_str().unwrap()).unwrap();
            index.check_embedded(declared, embedded, preset)
        } else if let Some(new) = case["newly_embedded"].as_array() {
            let families: Vec<String> = new
                .iter()
                .map(|v| v.as_str().unwrap().to_string())
                .collect();
            let preset = Preset::parse(case["preset"].as_str().unwrap()).unwrap();
            index.check_new_embeds(&families, preset)
        } else {
            let family = case["family"].as_str().unwrap();
            let target = match case["target"].as_str().unwrap() {
                "print" => EmbedTarget::Print,
                "app" => EmbedTarget::App,
                _ => EmbedTarget::Web,
            };
            index.can_embed(family, target)
        };
        match (allowed, result) {
            (true, Ok(())) => {}
            (false, Err(err)) => match case["error"].as_str().unwrap() {
                "not-permitted" => assert!(
                    matches!(err, EmbedDenied::NotPermitted { .. }),
                    "{name}: {err:?}"
                ),
                other => panic!("{name}: unexpected error kind {other}"),
            },
            (true, Err(err)) => panic!("{name}: expected allowed, got {err:?}"),
            (false, Ok(())) => panic!("{name}: expected refused"),
        }
    }
}

fn resolve(base: &Path, path: &str) -> String {
    if path.contains("://") || Path::new(path).is_absolute() {
        return path.to_string();
    }
    base.join(path).display().to_string()
}

#[test]
fn handoff_matches_fixtures() {
    let f = read("handoff.json");
    let base = conf_dir();
    for case in f["cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let mut env: Value = case["envelope"].clone();
        if let Some(files) = env["files"].as_array_mut() {
            for file in files.iter_mut() {
                if let Some(p) = file["path"].as_str() {
                    let resolved = resolve(&base, p);
                    file["path"] = json!(resolved);
                }
            }
        }
        let envelope: Envelope = serde_json::from_value(env).unwrap();
        let result = envelope.verify();
        if case["accept"].as_bool().unwrap() {
            result.unwrap_or_else(|e| panic!("{name}: {e:?}"));
            if let Some(intent) = case["intent"].as_str() {
                assert_eq!(envelope.intent, Intent::parse(intent), "{name}: intent");
            }
        } else {
            let err = result.expect_err(&format!("{name}: expected refusal"));
            let kind = match &err {
                HandoffError::Url(_) => "url",
                HandoffError::Missing(_) => "missing",
                HandoffError::MissingOutput => "missing-output",
                HandoffError::HashMismatch { .. } => "hash-mismatch",
                HandoffError::UnsupportedVersion(_) => "unsupported-version",
                other => panic!("{name}: unexpected {other:?}"),
            };
            assert_eq!(kind, case["error"].as_str().unwrap(), "{name}");
            if let Some(code) = case["exit"].as_i64() {
                assert_eq!(err.exit().code() as i64, code, "{name}: exit");
            }
        }
    }
}

/// The Hub keeps its project styles in an unknown field, so "unknown fields come back"
/// is a promise the family depends on, not an implementation detail: a file written by an
/// app that knows more than this crate must not lose that data, and a file with none must
/// not grow any.
#[test]
fn unknown_fields_survive_everywhere_and_none_appear_unasked() {
    let f = read("project-unknowns.json");
    let dir = temp("unknowns");
    let path = dir.join("p.lili");
    std::fs::write(&path, serde_json::to_vec_pretty(&f["input"]).unwrap()).unwrap();
    let p = Project::read(&path).unwrap();
    p.write_atomic(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    for level in ["top_level", "nested_in_settings", "nested_in_font"] {
        let key = f["expect"][level].as_str().unwrap();
        assert!(text.contains(key), "{key} must survive ({level}): {text}");
    }

    let min = dir.join("m.lili");
    std::fs::write(&min, serde_json::to_vec_pretty(&f["minimal"]).unwrap()).unwrap();
    let m = Project::read(&min).unwrap();
    m.write_atomic(&min).unwrap();
    let mtext = std::fs::read_to_string(&min).unwrap();
    for key in f["minimal_forbidden_keys"].as_array().unwrap() {
        let key = key.as_str().unwrap();
        assert!(
            !mtext.contains(key),
            "{key} appeared in a project that never had it: {mtext}"
        );
    }
}

#[test]
fn project_matches_fixtures() {
    let f = read("project.json");
    let dir = temp("project");
    let path = dir.join("book.lili");
    std::fs::write(&path, serde_json::to_vec_pretty(&f["input"]).unwrap()).unwrap();

    let mut p = Project::read(&path).unwrap();
    let expect = &f["expect"];
    assert_eq!(
        format!("{:?}", p.kind).to_lowercase(),
        expect["kind"].as_str().unwrap()
    );

    std::fs::create_dir_all(dir.join("out")).unwrap();
    std::fs::write(dir.join("out/print.pdf"), b"%PDF").unwrap();
    let mut out: Output = serde_json::from_value(f["add_output"].clone()).unwrap();
    out.path = dir.join("out/print.pdf").display().to_string();
    p.append_output(&dir, out).unwrap();
    p.write_atomic(&path).unwrap();

    let text = std::fs::read_to_string(&path).unwrap();
    let unknown = expect["unknown_field_preserved"].as_str().unwrap();
    assert!(
        text.contains(unknown),
        "unknown field {unknown} must survive"
    );

    let back = Project::read(&path).unwrap();
    assert_eq!(
        back.outputs[0].path,
        expect["output_path_relative"].as_str().unwrap()
    );
    assert!(back.outputs[0].sha256.is_some());
    assert_eq!(back.chain.len(), 0);

    for kind in f["kinds"].as_array().unwrap() {
        let _k: Kind = serde_json::from_value(kind.clone()).unwrap();
    }

    let bad = dir.join("v2.lili");
    std::fs::write(
        &bad,
        serde_json::to_vec(&f["reject"]["unsupported_version"]).unwrap(),
    )
    .unwrap();
    assert_eq!(
        Project::read(&bad).unwrap_err(),
        ProjectError::UnsupportedVersion(2)
    );
    let empty = dir.join("empty.lili");
    std::fs::write(
        &empty,
        serde_json::to_vec(&f["reject"]["empty_id"]).unwrap(),
    )
    .unwrap();
    assert!(matches!(
        Project::read(&empty),
        Err(ProjectError::Invalid(_))
    ));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn result_file_matches_fixtures() {
    let f = read("result-file.json");
    let dir = temp("result");

    let r: RunResult = serde_json::from_value(f["failure"].clone()).unwrap();
    assert!(!r.ok);
    assert_eq!(r.code, Some(FailureCode::ChecksumMismatch));
    assert_eq!(r.intent, Some(Intent::Ocr));
    assert_eq!(r.from.as_deref(), Some("lili.apps.pdf"));
    assert_eq!(r.to.as_deref(), Some("lili.apps.hub"));
    let path = dir.join("result.json");
    r.write_atomic(&path).unwrap();
    assert_eq!(
        RunResult::read(&path).unwrap().code,
        Some(FailureCode::ChecksumMismatch)
    );

    let future: RunResult = serde_json::from_value(f["unknown_code"].clone()).unwrap();
    assert_eq!(
        future.code,
        Some(FailureCode::EngineError),
        "a future code is still a failure"
    );
    assert_eq!(future.effective_code(), Some(FailureCode::EngineError));

    let codes: Vec<String> = f["codes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    for code in &codes {
        let parsed: FailureCode = serde_json::from_value(json!(code)).unwrap();
        assert_eq!(parsed.as_str(), code);
    }

    for case in f["answered"].as_array().unwrap() {
        let err = match case["error"].as_str().unwrap() {
            "hash-mismatch" => HandoffError::HashMismatch {
                path: "/tmp/a.pdf".into(),
                expected: "aa".into(),
                got: "bb".into(),
            },
            "missing" => HandoffError::Missing("/tmp/a.pdf".into()),
            "url" => HandoffError::Url("https://example.com/a.pdf".into()),
            "io" => HandoffError::Io("disk went away".into()),
            other => panic!("unknown fixture error {other}"),
        };
        let r = RunResult::for_handoff_error(&err, Intent::Ocr, "lili.apps.pdf", "lili.apps.hub")
            .unwrap_or_else(|| panic!("{err:?} must be answered"));
        assert_eq!(
            r.code.map(FailureCode::as_str),
            Some(case["code"].as_str().unwrap())
        );
        assert_eq!(r.intent, Some(Intent::Ocr));
    }

    for case in f["not_answered"].as_array().unwrap() {
        let err = match case["error"].as_str().unwrap() {
            "json" => HandoffError::Json("not json".into()),
            "unsupported-version" => HandoffError::UnsupportedVersion(2),
            other => panic!("unknown fixture error {other}"),
        };
        assert!(
            RunResult::for_handoff_error(&err, Intent::Ocr, "lili.apps.pdf", "lili.apps.hub")
                .is_none(),
            "{err:?} must not be answered"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}
