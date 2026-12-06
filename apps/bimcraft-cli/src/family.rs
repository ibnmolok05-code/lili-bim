//! The Lili family's launch form: the arguments every Lili app parses, the exit codes they answer
//! with, and the handoff envelope a run comes from. `lili-interop` owns the contract; this is the
//! thin adapter that puts it over the same session the rest of this command line drives.
//!
//! A run is the family's launch form when it carries one of [`FAMILY`]'s flags; every other run is
//! this app's own commands (`run`, `info`, `convert`, `commands`, `mcp`, `skill`) and never reaches
//! this module.

use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use lili_interop::argv::{Args, parse_args};
use lili_interop::exit::Exit;
use lili_interop::handoff::{Envelope, FailureCode, RunResult};
use lili_interop::project::Output;

/// Who this app is in the family: what a handoff is addressed to and what a result reports from.
pub const ME: &str = bimcraft_lili::APP_ID;

/// What the family's launch form asks of the app.
pub trait App {
    /// Open `path` as the project this run works on.
    fn open(&mut self, path: &Path) -> Result<(), String>;
    /// Write the project to `path`, in the format its extension names.
    fn save(&mut self, path: &Path) -> Result<(), String>;
}

/// The family's flags. A run with one of them is the family's launch form; a run with none is one
/// of this app's own commands. The app's own flags (`--save`, `--cmd`, `--script`, `--sample`,
/// `--highrise`, `--read-only`, `--connect`) share no name with these.
const FAMILY: [&str; 10] = [
    "--open", "--page", "--export", "--export-preset", "--project", "--handoff", "--lang", "--theme", "--new-window", "--quiet",
];

/// Whether `args` are the family's launch form.
pub fn is_family(args: &[String]) -> bool {
    args.iter().any(|a| FAMILY.contains(&a.split('=').next().unwrap_or(a)))
}

/// The family's exit code for a failure code: what the Hub acts on.
fn exit_for(failure: FailureCode) -> Exit {
    match failure {
        FailureCode::ChecksumMismatch => Exit::FileMissing,
        FailureCode::UnsupportedInput | FailureCode::CorruptInput | FailureCode::EncryptedInput => Exit::Unsupported,
        FailureCode::UnsupportedOutput | FailureCode::EngineError => Exit::ExportFailed,
    }
}

fn code(exit: Exit) -> ExitCode {
    ExitCode::from(u8::try_from(exit.code()).unwrap_or(1))
}

/// Runs the family's launch form over `app`.
pub fn run(app: &mut dyn App, args: &[String], out: &mut dyn Write) -> ExitCode {
    let args = match parse_args(args) {
        Ok(args) => args,
        Err(e) => {
            eprintln!("{e}");
            return code(Exit::BadArgs);
        }
    };
    if let Some(path) = &args.handoff {
        return handoff(app, path);
    }
    opened(app, &args, out)
}

/// `--open`, and what the run asks of it: an export, and a `.lili` project to record it in.
fn opened(app: &mut dyn App, args: &Args, out: &mut dyn Write) -> ExitCode {
    let Some(open) = &args.open else {
        eprintln!("--export, --page, --project and --export-preset need --open");
        return code(Exit::BadArgs);
    };
    if !open.is_file() {
        eprintln!("{}: no such file", open.display());
        return code(Exit::FileMissing);
    }
    if let Err(e) = app.open(open) {
        eprintln!("{}: {e}", open.display());
        return code(Exit::Unsupported);
    }
    let Some(export) = &args.export else {
        return ExitCode::SUCCESS;
    };
    if let Err(e) = app.save(export) {
        eprintln!("{}: {e}", export.display());
        return code(Exit::ExportFailed);
    }
    if let Some(project) = &args.project {
        if let Err(e) = record(project, export) {
            eprintln!("{}: {e}", project.display());
            return code(Exit::ExportFailed);
        }
    }
    if !args.quiet {
        let _ = writeln!(out, "{}", export.display());
    }
    ExitCode::SUCCESS
}

/// Records `export` in the `.lili` project's outputs, the way every app in the family does: the path
/// relative to the project file's folder, and its sha256.
fn record(project: &Path, export: &Path) -> Result<(), String> {
    let mut lili = lili_interop::project::Project::read(project).map_err(|e| e.to_string())?;
    let base = project.parent().unwrap_or(Path::new("."));
    let out = Output {
        role: "primary".to_string(),
        path: export.to_string_lossy().into_owned(),
        sha256: None,
        by: ME.to_string(),
        at: now(),
        extra: Default::default(),
    };
    lili.append_output(base, out).map_err(|e| e.to_string())?;
    lili.write_atomic(project).map_err(|e| e.to_string())
}

/// A handoff the Hub wrote: run what it asks, then leave the result where it says.
fn handoff(app: &mut dyn App, path: &Path) -> ExitCode {
    let env = match Envelope::open(path) {
        Ok(env) => env,
        Err(e) => {
            eprintln!("{}: {}", path.display(), e.error);
            // An envelope that parsed owes the Hub an answer; one that did not leaves nothing.
            if let Ok(Some(written)) = e.answer(ME) {
                eprintln!("wrote {}", written.display());
            }
            return code(e.exit());
        }
    };
    let (from, intent) = (env.from.clone(), env.intent);
    match work(app, &env) {
        Ok(outputs) => {
            let mut result = RunResult::ok();
            result.intent = Some(intent);
            result.from = Some(ME.to_string());
            result.to = Some(from);
            result.outputs = outputs;
            finish(&env, &result);
            ExitCode::SUCCESS
        }
        Err((failure, message)) => {
            eprintln!("{message}");
            let result = RunResult::failure(failure, intent, ME, from, message);
            finish(&env, &result);
            code(exit_for(failure))
        }
    }
}

/// What the envelope asks for, done: its primary file opened, and the output it names written when
/// the intent promises one.
fn work(app: &mut dyn App, env: &Envelope) -> Result<Vec<Output>, (FailureCode, String)> {
    let primary = env.primary().ok_or((FailureCode::UnsupportedInput, "the handoff names no primary file".to_string()))?;
    let input = Path::new(&primary.path);
    app.open(input).map_err(|e| (FailureCode::UnsupportedInput, e))?;
    if !env.intent.produces_output() {
        return Ok(Vec::new());
    }
    let named = env.output.clone().ok_or((FailureCode::UnsupportedInput, "an export handoff names no output".to_string()))?;
    let out = Path::new(&named);
    app.save(out).map_err(|e| (FailureCode::UnsupportedOutput, e))?;
    let sha256 = lili_interop::hash::sha256_file(out).ok();
    Ok(vec![Output { role: "primary".to_string(), path: named, sha256, by: ME.to_string(), at: now(), extra: Default::default() }])
}

/// Leaves the run's result where the envelope said to, if it said.
fn finish(env: &Envelope, result: &RunResult) {
    let Some(path) = &env.result else { return };
    if let Err(e) = result.write_atomic(Path::new(path)) {
        eprintln!("{path}: {e}");
    }
}

/// Now, as UTC ISO 8601 to the second: what a `.lili` output records.
fn now() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    utc_stamp(secs)
}

/// `secs` since 1970-01-01T00:00:00Z as `YYYY-MM-DDTHH:MM:SSZ`.
fn utc_stamp(secs: u64) -> String {
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let rem = secs % 86_400;
    let (h, m, s) = (rem / 3_600, (rem % 3_600) / 60, rem % 60);
    let (y, mo, d) = civil_from_days(days);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{m:02}:{s:02}Z")
}

/// The year, month and day of `days` since 1970-01-01 (Howard Hinnant's `civil_from_days`).
fn civil_from_days(days: i64) -> (i64, u64, u64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = u64::try_from(z - era * 146_097).unwrap_or(0);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = i64::try_from(yoe).unwrap_or(0) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// An app that records what it was asked to do, and fails when told to.
    #[derive(Default)]
    struct Fake {
        calls: Vec<String>,
        fails_open: bool,
        fails_save: bool,
    }

    impl App for Fake {
        fn open(&mut self, path: &Path) -> Result<(), String> {
            self.calls.push(format!("open {}", path.display()));
            if self.fails_open { Err("not a project".to_string()) } else { Ok(()) }
        }

        fn save(&mut self, path: &Path) -> Result<(), String> {
            self.calls.push(format!("save {}", path.display()));
            if self.fails_save { Err("cannot write".to_string()) } else { Ok(()) }
        }
    }

    fn dir() -> PathBuf {
        static N: AtomicUsize = AtomicUsize::new(0);
        let d = std::env::temp_dir().join(format!("lili-family-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::create_dir_all(&d);
        d
    }

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    /// The code `run` answered with: `ExitCode` shows it only in its `Debug`.
    fn exit(run: ExitCode) -> u8 {
        format!("{run:?}").chars().filter(char::is_ascii_digit).collect::<String>().parse().unwrap_or(255)
    }

    #[test]
    fn the_family_flags_are_recognised_and_the_apps_own_commands_are_not() {
        assert!(is_family(&args(&["--open", "house.bimc"])));
        assert!(is_family(&args(&["--handoff=env.json"])));
        assert!(is_family(&args(&["--quiet", "--open", "house.bimc"])));
        for own in [
            vec!["run", "house.bimc", "--save", "out.ifc"],
            vec!["info", "house.bimc"],
            vec!["convert", "a.bimc", "b.ifc"],
            vec!["commands"],
            vec!["mcp", "--read-only"],
        ] {
            assert!(!is_family(&args(&own)), "{own:?} is one of this app's commands");
        }
    }

    #[test]
    fn an_unknown_flag_is_bad_arguments() {
        let mut app = Fake::default();
        let mut out = Vec::new();
        assert_eq!(exit(run(&mut app, &args(&["--open", "a.bimc", "--frobnicate"]), &mut out)), 2);
        assert!(app.calls.is_empty());
    }

    #[test]
    fn a_file_that_is_not_there_is_exit_three() {
        let mut app = Fake::default();
        let mut out = Vec::new();
        let missing = dir().join("not-here.bimc");
        assert_eq!(exit(run(&mut app, &args(&["--open", &missing.to_string_lossy()]), &mut out)), 3);
        assert!(app.calls.is_empty(), "a missing file is not opened");
    }

    #[test]
    fn open_then_export_goes_through_the_app_and_says_where() {
        let d = dir();
        let input = d.join("house.bimc");
        std::fs::write(&input, b"project").unwrap();
        let output = d.join("house.ifc");
        let mut app = Fake::default();
        let mut out = Vec::new();
        let code = run(&mut app, &args(&["--open", &input.to_string_lossy(), "--export", &output.to_string_lossy()]), &mut out);
        assert_eq!(exit(code), 0);
        assert_eq!(app.calls, vec![format!("open {}", input.display()), format!("save {}", output.display())]);
        assert_eq!(String::from_utf8_lossy(&out).trim(), output.to_string_lossy());
    }

    #[test]
    fn quiet_says_nothing() {
        let d = dir();
        let input = d.join("house.bimc");
        std::fs::write(&input, b"project").unwrap();
        let mut app = Fake::default();
        let mut out = Vec::new();
        let code = run(&mut app, &args(&["--open", &input.to_string_lossy(), "--export", "x.ifc", "--quiet"]), &mut out);
        assert_eq!(exit(code), 0);
        assert!(out.is_empty());
    }

    #[test]
    fn an_export_that_fails_is_exit_six() {
        let d = dir();
        let input = d.join("house.bimc");
        std::fs::write(&input, b"project").unwrap();
        let mut app = Fake { fails_save: true, ..Fake::default() };
        let mut out = Vec::new();
        assert_eq!(exit(run(&mut app, &args(&["--open", &input.to_string_lossy(), "--export", "x.ifc"]), &mut out)), 6);
    }

    #[test]
    fn a_project_that_will_not_open_is_unsupported() {
        let d = dir();
        let input = d.join("house.bimc");
        std::fs::write(&input, b"project").unwrap();
        let mut app = Fake { fails_open: true, ..Fake::default() };
        let mut out = Vec::new();
        assert_eq!(exit(run(&mut app, &args(&["--open", &input.to_string_lossy()]), &mut out)), 4);
    }

    #[test]
    fn an_export_without_open_is_bad_arguments() {
        let mut app = Fake::default();
        let mut out = Vec::new();
        assert_eq!(exit(run(&mut app, &args(&["--export", "x.ifc"]), &mut out)), 2);
    }

    #[test]
    fn a_handoff_is_run_and_its_result_left_where_it_says() {
        let d = dir();
        let input = d.join("house.bimc");
        std::fs::write(&input, b"project").unwrap();
        let result = d.join("result.json");
        let envelope = d.join("envelope.json");
        std::fs::write(
            &envelope,
            format!(
                r#"{{"handoff":1,"id":"h-1","from":"lili.apps.hub","to":"{ME}","intent":"open","files":[{{"role":"primary","path":{}}}],"result":{}}}"#,
                serde_json::to_string(&input.to_string_lossy().into_owned()).unwrap(),
                serde_json::to_string(&result.to_string_lossy().into_owned()).unwrap()
            ),
        )
        .unwrap();
        let mut app = Fake::default();
        let mut out = Vec::new();
        assert_eq!(exit(run(&mut app, &args(&["--handoff", &envelope.to_string_lossy()]), &mut out)), 0);
        assert_eq!(app.calls, vec![format!("open {}", input.display())]);
        let written: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&result).unwrap()).unwrap();
        assert_eq!(written["ok"], serde_json::json!(true));
        assert_eq!(written["from"], serde_json::json!(ME));
        assert_eq!(written["to"], serde_json::json!("lili.apps.hub"));
    }

    #[test]
    fn an_export_handoff_writes_its_output_and_reports_it() {
        let d = dir();
        let input = d.join("house.bimc");
        std::fs::write(&input, b"project").unwrap();
        let output = d.join("house.ifc");
        let result = d.join("result.json");
        let envelope = d.join("envelope.json");
        let q = |s: &str| serde_json::to_string(s).unwrap();
        std::fs::write(
            &envelope,
            format!(
                r#"{{"handoff":1,"id":"h-2","from":"lili.apps.hub","to":"{ME}","intent":"export","files":[{{"role":"primary","path":{}}}],"output":{},"result":{}}}"#,
                q(&input.to_string_lossy()),
                q(&output.to_string_lossy()),
                q(&result.to_string_lossy())
            ),
        )
        .unwrap();
        let mut app = Fake::default();
        let mut out = Vec::new();
        assert_eq!(exit(run(&mut app, &args(&["--handoff", &envelope.to_string_lossy()]), &mut out)), 0);
        assert_eq!(app.calls.len(), 2, "opened, then saved");
        let written: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&result).unwrap()).unwrap();
        assert_eq!(written["ok"], serde_json::json!(true));
        assert_eq!(written["outputs"][0]["path"], serde_json::json!(output.to_string_lossy()));
        assert_eq!(written["outputs"][0]["role"], serde_json::json!("primary"));
    }

    #[test]
    fn an_envelope_of_a_version_we_do_not_speak_exits_four_and_leaves_nothing() {
        let d = dir();
        let result = d.join("result.json");
        let envelope = d.join("envelope.json");
        let q = |s: &str| serde_json::to_string(s).unwrap();
        std::fs::write(
            &envelope,
            format!(
                r#"{{"handoff":99,"id":"h-3","from":"lili.apps.hub","to":"{ME}","intent":"open","files":[],"result":{}}}"#,
                q(&result.to_string_lossy())
            ),
        )
        .unwrap();
        let mut app = Fake::default();
        let mut out = Vec::new();
        assert_eq!(exit(run(&mut app, &args(&["--handoff", &envelope.to_string_lossy()]), &mut out)), 4);
        assert!(app.calls.is_empty(), "an envelope we cannot read runs nothing");
        // An envelope that is not ours leaves no result at all: the contract says so, and a result
        // file the Hub did not ask for would be a second, wrong answer.
        assert!(!result.exists(), "a version we do not speak is answered with silence");
    }

    #[test]
    fn a_handoff_whose_file_is_gone_exits_three_and_answers() {
        let d = dir();
        let result = d.join("result.json");
        let envelope = d.join("envelope.json");
        let q = |s: &str| serde_json::to_string(s).unwrap();
        std::fs::write(
            &envelope,
            format!(
                r#"{{"handoff":1,"id":"h-4","from":"lili.apps.hub","to":"{ME}","intent":"open","files":[{{"role":"primary","path":{}}}],"result":{}}}"#,
                q(&d.join("gone.bimc").to_string_lossy()),
                q(&result.to_string_lossy())
            ),
        )
        .unwrap();
        let mut app = Fake::default();
        let mut out = Vec::new();
        assert_eq!(exit(run(&mut app, &args(&["--handoff", &envelope.to_string_lossy()]), &mut out)), 3);
        let written: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&result).unwrap()).unwrap();
        assert_eq!(written["ok"], serde_json::json!(false));
    }

    #[test]
    fn a_time_is_written_as_utc_iso() {
        assert_eq!(utc_stamp(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc_stamp(1_709_210_096), "2024-02-29T12:34:56Z");
        assert_eq!(utc_stamp(951_868_800), "2000-03-01T00:00:00Z");
        assert_eq!(utc_stamp(1_796_443_200), "2026-12-05T04:00:00Z");
    }
}
