//! The handoff envelope: how the Hub tells an app "open this, for this reason".
//!
//! The Hub is the only writer. An app reads the envelope, verifies it, does the
//! work, and exits. It never launches another app and never edits the envelope.

use crate::exit::Exit;
use crate::hash::sha256_file;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Intent {
    Open,
    Review,
    Import,
    Ocr,
    Compress,
    Export,
    Print,
}

impl<'de> Deserialize<'de> for Intent {
    /// An intent this build does not know yet reads as `open`, never as an error.
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(d)?;
        Ok(Intent::parse(&raw))
    }
}

impl Default for Intent {
    fn default() -> Self {
        Intent::Open
    }
}

impl Intent {
    pub fn parse(s: &str) -> Intent {
        match s {
            "review" => Intent::Review,
            "import" => Intent::Import,
            "ocr" => Intent::Ocr,
            "compress" => Intent::Compress,
            "export" => Intent::Export,
            "print" => Intent::Print,
            _ => Intent::Open,
        }
    }

    /// Does this intent promise an output file? The Hub holds an app to this:
    /// an export/ocr/compress that exits 0 with no reported output is a failed
    /// export (exit 6), not a silent success.
    pub fn produces_output(self) -> bool {
        matches!(self, Intent::Ocr | Intent::Compress | Intent::Export)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Intent::Open => "open",
            Intent::Review => "review",
            Intent::Import => "import",
            Intent::Ocr => "ocr",
            Intent::Compress => "compress",
            Intent::Export => "export",
            Intent::Print => "print",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileRef {
    pub role: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Envelope {
    pub handoff: u32,
    pub id: String,
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub intent: Intent,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default)]
    pub files: Vec<FileRef>,
    #[serde(default)]
    pub options: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub return_to: Option<String>,
    /// Where the produced file goes, absolute. Required for `export`, `ocr` and
    /// `compress` (contract v1.2); the app writes exactly there and derives
    /// nothing from the input name. Not the same field as `result`, which is
    /// where the app writes its `RunResult`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    /// Where the app writes its `RunResult` when it finishes. The Hub sets this;
    /// the app never invents it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
    #[serde(default)]
    pub created_at: String,
    /// Unknown fields are carried through, never dropped.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HandoffError {
    Io(String),
    Json(String),
    UnsupportedVersion(u32),
    /// An intent that produces output came without `output`: the request is malformed.
    MissingOutput,
    Url(String),
    Missing(String),
    HashMismatch {
        path: String,
        expected: String,
        got: String,
    },
}

impl HandoffError {
    pub fn exit(&self) -> Exit {
        match self {
            // An envelope whose version we cannot read is a contract version we do not support (4),
            // not a missing file. `conformance/exit-codes.json` says 4 is "format or contract version
            // not supported", and an app that answers 3 tells the user their file is missing when it
            // is right there - which is what two apps reported tonight.
            HandoffError::UnsupportedVersion(_) => Exit::Unsupported,
            HandoffError::MissingOutput => Exit::BadArgs,
            _ => Exit::FileMissing,
        }
    }
}

impl std::fmt::Display for HandoffError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HandoffError::Io(m) => write!(f, "{m}"),
            HandoffError::Json(m) => write!(f, "handoff JSON: {m}"),
            HandoffError::UnsupportedVersion(v) => write!(f, "إصدار الـhandoff {v} مش مدعوم"),
            HandoffError::Url(u) => write!(f, "ممنوع URL في الـhandoff: {u}"),
            HandoffError::MissingOutput => write!(f, "الطلب مش بيحدد ملف الإخراج (output)"),
            HandoffError::Missing(p) => write!(f, "ملف مش موجود: {p}"),
            HandoffError::HashMismatch { path, .. } => write!(f, "بصمة الملف مش مطابقة: {path}"),
        }
    }
}

impl Envelope {
    /// Parse and verify in one call. **This is the call to use.**
    ///
    /// A version this build does not speak, a URL, a missing file or a bad
    /// sha256 all come back as an error here, which is what makes the contract's
    /// "an envelope that is not ours leaves no result file" rule hold without the
    /// caller having to remember a second step.
    /// The error keeps the parsed envelope when there is one, because answering a
    /// failed envelope needs `result` and `intent` from the envelope itself.
    /// `EnvelopeError::answer` is the whole failure path in one call.
    pub fn open(path: &Path) -> Result<Envelope, EnvelopeError> {
        let env = Envelope::parse(path).map_err(|error| EnvelopeError {
            error,
            envelope: None,
        })?;
        match env.verify() {
            Ok(()) => Ok(env),
            Err(error) => Err(EnvelopeError {
                error,
                envelope: Some(env),
            }),
        }
    }

    /// Parse only. Does **not** check the handoff version or any file.
    ///
    /// Kept for the tests and for a reader that wants to look at an envelope it
    /// has already verified. Everything else should call [`Envelope::open`].
    #[deprecated(
        note = "Envelope::read does not verify the handoff version; use Envelope::open, which parses and verifies in one call"
    )]
    pub fn read(path: &Path) -> Result<Envelope, HandoffError> {
        Envelope::parse(path)
    }

    fn parse(path: &Path) -> Result<Envelope, HandoffError> {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| HandoffError::Io(format!("{}: {e}", path.display())))?;
        serde_json::from_str(&raw).map_err(|e| HandoffError::Json(e.to_string()))
    }

    pub fn write_atomic(&self, path: &Path) -> Result<(), HandoffError> {
        let tmp = path.with_extension("json.tmp");
        let body =
            serde_json::to_vec_pretty(self).map_err(|e| HandoffError::Json(e.to_string()))?;
        std::fs::write(&tmp, body).map_err(|e| HandoffError::Io(e.to_string()))?;
        std::fs::rename(&tmp, path).map_err(|e| HandoffError::Io(e.to_string()))
    }

    /// Everything an app must refuse before touching the file.
    pub fn verify(&self) -> Result<(), HandoffError> {
        if self.handoff != 1 {
            return Err(HandoffError::UnsupportedVersion(self.handoff));
        }
        // An output intent names its output. Nothing is derived from the input
        // name: two apps deriving names is how a user ends up with a file they
        // did not ask for, in a folder they did not choose.
        if self.intent.produces_output() && self.output.as_deref().unwrap_or("").trim().is_empty() {
            return Err(HandoffError::MissingOutput);
        }
        for f in &self.files {
            if f.path.contains("://") {
                return Err(HandoffError::Url(f.path.clone()));
            }
            let p = Path::new(&f.path);
            if !p.is_file() {
                return Err(HandoffError::Missing(f.path.clone()));
            }
            if let Some(expected) = &f.sha256 {
                let got = sha256_file(p).map_err(HandoffError::Io)?;
                if !got.eq_ignore_ascii_case(expected) {
                    return Err(HandoffError::HashMismatch {
                        path: f.path.clone(),
                        expected: expected.clone(),
                        got,
                    });
                }
            }
        }
        Ok(())
    }

    pub fn primary(&self) -> Option<&FileRef> {
        self.files
            .iter()
            .find(|f| f.role == "primary")
            .or_else(|| self.files.first())
    }
}

/// Why `Envelope::open` refused, and whether the app still owes an answer.
#[derive(Debug, Clone)]
pub struct EnvelopeError {
    pub error: HandoffError,
    /// The envelope, when it parsed at all. `None` means there is nothing to
    /// answer: the file was unreadable or not JSON, so no `result` path exists
    /// and nothing may be written.
    pub envelope: Option<Envelope>,
}

impl EnvelopeError {
    pub fn exit(&self) -> Exit {
        self.error.exit()
    }

    /// Write the `result.json` the contract asks for, if this failure may be
    /// answered at all, and say where it went.
    ///
    /// `Ok(None)` is the correct outcome for an envelope that was not ours: an
    /// unreadable file, malformed JSON, or a `handoff` version this build does not
    /// speak. `Ok(Some(path))` means the app answered and may exit non-zero.
    pub fn answer(&self, me: &str) -> Result<Option<std::path::PathBuf>, HandoffError> {
        let env = match &self.envelope {
            Some(env) => env,
            None => return Ok(None),
        };
        let out = match &env.result {
            Some(path) => path,
            None => return Ok(None),
        };
        match RunResult::for_handoff_error(&self.error, env.intent, me, &env.from) {
            None => Ok(None),
            Some(result) => {
                let path = std::path::PathBuf::from(out);
                result.write_atomic(&path)?;
                Ok(Some(path))
            }
        }
    }
}

/// What an app reports when a headless run finishes.
///
/// The app writes this file (the path comes from `Envelope::result`) and exits.
/// It does not touch the `.lili` project and does not build a return handoff:
/// the Hub reads this, appends the outputs and chain steps, and builds the
/// return handoff itself. That keeps one writer for the project and one router
/// for files.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunResult {
    pub ok: bool,
    /// Why it failed, in the small vocabulary the Hub can act on. Required when
    /// `ok` is false; the Hub shows it to the user instead of guessing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<FailureCode>,
    /// The intent the envelope asked for, echoed back so the Hub can match the
    /// result to the request even when two handoffs overlap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intent: Option<Intent>,
    /// Who reported: the receiving app, and the app that asked for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    #[serde(default)]
    pub outputs: Vec<crate::project::Output>,
    #[serde(default)]
    pub chain: Vec<crate::project::ChainStep>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Unknown fields are carried through, never dropped.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The closed set of failure codes. Anything else is an `engine_error`: a code
/// the Hub does not know is still a failure, never a success.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureCode {
    ChecksumMismatch,
    UnsupportedInput,
    /// The input is damaged or is not a readable file of its type.
    CorruptInput,
    /// The input is password-protected and no password was given.
    EncryptedInput,
    UnsupportedOutput,
    EngineError,
}

impl<'de> Deserialize<'de> for FailureCode {
    /// A code from a newer build reads as `engine_error`, never as an error and
    /// never as success. Readers ignore unknown enum values (contract §10).
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(d)?;
        Ok(match raw.as_str() {
            "checksum_mismatch" => FailureCode::ChecksumMismatch,
            "unsupported_input" => FailureCode::UnsupportedInput,
            "corrupt_input" => FailureCode::CorruptInput,
            "encrypted_input" => FailureCode::EncryptedInput,
            "unsupported_output" => FailureCode::UnsupportedOutput,
            _ => FailureCode::EngineError,
        })
    }
}

impl FailureCode {
    pub fn as_str(self) -> &'static str {
        match self {
            FailureCode::ChecksumMismatch => "checksum_mismatch",
            FailureCode::UnsupportedInput => "unsupported_input",
            FailureCode::CorruptInput => "corrupt_input",
            FailureCode::EncryptedInput => "encrypted_input",
            FailureCode::UnsupportedOutput => "unsupported_output",
            FailureCode::EngineError => "engine_error",
        }
    }

    /// The code that stands for a `HandoffError`, or `None` when the envelope
    /// itself was not ours to answer (malformed, or a version we do not speak):
    /// in that case nothing is written at all.
    pub fn for_handoff_error(err: &HandoffError) -> Option<FailureCode> {
        match err {
            HandoffError::Json(_)
            | HandoffError::UnsupportedVersion(_)
            | HandoffError::MissingOutput => None,
            HandoffError::HashMismatch { .. } => Some(FailureCode::ChecksumMismatch),
            HandoffError::Missing(_) | HandoffError::Url(_) => Some(FailureCode::UnsupportedInput),
            HandoffError::Io(_) => Some(FailureCode::EngineError),
        }
    }
}

impl RunResult {
    pub fn ok() -> RunResult {
        RunResult {
            ok: true,
            code: None,
            intent: None,
            from: None,
            to: None,
            outputs: vec![],
            chain: vec![],
            error: None,
            extra: Map::new(),
        }
    }

    /// A handled failure: the app tried, could not, and says why in the
    /// vocabulary the Hub understands.
    pub fn failure(
        code: FailureCode,
        intent: Intent,
        from: impl Into<String>,
        to: impl Into<String>,
        message: impl Into<String>,
    ) -> RunResult {
        RunResult {
            ok: false,
            code: Some(code),
            intent: Some(intent),
            from: Some(from.into()),
            to: Some(to.into()),
            outputs: vec![],
            chain: vec![],
            error: Some(message.into()),
            extra: Map::new(),
        }
    }

    /// The code the Hub acts on. A failed result that names no code is a
    /// contract violation, and it is read as `engine_error` rather than as a
    /// success: the app is old, or it is broken, and either way the run failed.
    pub fn effective_code(&self) -> Option<FailureCode> {
        if self.ok {
            return None;
        }
        Some(self.code.unwrap_or(FailureCode::EngineError))
    }

    /// The result to write for a failed envelope check, or `None` when nothing
    /// may be written.
    ///
    /// The rule the Hub depends on: an envelope that authenticated always leaves
    /// a `result.json`, success or failure, so a caller never has to guess
    /// between "failed" and "still running". An envelope that did not
    /// authenticate (unparseable, or a version this build does not speak) leaves
    /// nothing: there is no request to answer, and a file written then would be
    /// an answer to a question nobody asked.
    pub fn for_handoff_error(
        err: &HandoffError,
        intent: Intent,
        from: &str,
        to: &str,
    ) -> Option<RunResult> {
        let code = FailureCode::for_handoff_error(err)?;
        Some(RunResult::failure(code, intent, from, to, err.to_string()))
    }

    pub fn read(path: &Path) -> Result<RunResult, HandoffError> {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| HandoffError::Io(format!("{}: {e}", path.display())))?;
        serde_json::from_str(&raw).map_err(|e| HandoffError::Json(e.to_string()))
    }

    pub fn write_atomic(&self, path: &Path) -> Result<(), HandoffError> {
        let tmp = path.with_extension("json.tmp");
        let body =
            serde_json::to_vec_pretty(self).map_err(|e| HandoffError::Json(e.to_string()))?;
        std::fs::write(&tmp, body).map_err(|e| HandoffError::Io(e.to_string()))?;
        std::fs::rename(&tmp, path).map_err(|e| HandoffError::Io(e.to_string()))
    }

    /// Every reported output must exist and, when it carries a hash, match it.
    pub fn verify_outputs(&self) -> Result<(), HandoffError> {
        for out in &self.outputs {
            let p = Path::new(&out.path);
            if !p.is_file() {
                return Err(HandoffError::Missing(out.path.clone()));
            }
            if let Some(expected) = &out.sha256 {
                let got = sha256_file(p).map_err(HandoffError::Io)?;
                if !got.eq_ignore_ascii_case(expected) {
                    return Err(HandoffError::HashMismatch {
                        path: out.path.clone(),
                        expected: expected.clone(),
                        got,
                    });
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hash::sha256_hex;
    use serde_json::json;

    fn temp(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("lili-ho-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn base() -> Envelope {
        Envelope {
            handoff: 1,
            id: "ho_2".into(),
            from: "a".into(),
            to: "b".into(),
            intent: Intent::Open,
            project: None,
            files: vec![],
            options: Value::Null,
            return_to: None,
            output: None,
            result: None,
            created_at: String::new(),
            extra: Map::new(),
        }
    }

    /// An output intent that names no output is refused before anything is written.
    ///
    /// Nothing derived the name from the input file: two apps deriving names is how a user ends up
    /// with a file they did not ask for, in a folder they did not choose. The refusal has to be
    /// exit 3 (a missing file), not a panic and not a silent write.
    #[test]
    fn an_export_without_an_output_is_refused_and_writes_nothing() {
        let dir = temp("no-output");
        let target = dir.join("scan-export.pdf");
        for empty in [None, Some(String::new()), Some("   ".to_string())] {
            let mut envelope = base();
            envelope.intent = Intent::Export;
            envelope.output = empty.clone();
            let error = envelope.verify().unwrap_err();
            assert_eq!(
                error,
                HandoffError::MissingOutput,
                "output {empty:?} must be refused as a missing output"
            );
            assert_eq!(error.exit(), Exit::BadArgs);
            assert_eq!(
                error.exit() as i32,
                2,
                "a request with no output is malformed: exit 2"
            );
            assert_eq!(
                FailureCode::for_handoff_error(&error),
                None,
                "and nothing is written"
            );
            assert!(
                !target.exists(),
                "nothing may be written when verify refuses"
            );
        }
    }

    #[test]
    fn run_result_round_trips_and_keeps_unknown_fields() {
        let dir = temp("rr");
        let out = dir.join("scan-ocr.pdf");
        std::fs::write(&out, b"%PDF-1.7 ocr").unwrap();
        let path = dir.join("result.json");
        let mut rr = RunResult::ok();
        rr.outputs.push(crate::project::Output {
            role: "ocr".into(),
            path: out.display().to_string(),
            sha256: None,
            by: "lili.apps.pdf".into(),
            at: "2026-12-04T20:10:00Z".into(),
            extra: Map::new(),
        });
        rr.extra.insert("trace".into(), json!("kept"));
        rr.write_atomic(&path).unwrap();
        let back = RunResult::read(&path).unwrap();
        assert!(back.ok);
        assert_eq!(back.outputs.len(), 1);
        assert_eq!(back.extra.get("trace"), Some(&json!("kept")));
        back.verify_outputs().unwrap();
        std::fs::remove_file(&out).unwrap();
        assert!(back.verify_outputs().is_err());
    }

    #[test]
    fn intents_that_promise_an_output() {
        assert!(Intent::Export.produces_output());
        assert!(Intent::Ocr.produces_output());
        assert!(Intent::Compress.produces_output());
        assert!(!Intent::Open.produces_output());
        assert!(!Intent::Print.produces_output());
    }

    #[test]
    fn reads_verifies_and_keeps_unknown_fields() {
        let dir = temp("ok");
        let file = dir.join("a.pdf");
        std::fs::write(&file, b"%PDF-1.7 test").unwrap();
        let digest = sha256_hex(b"%PDF-1.7 test");
        let env = Envelope {
            handoff: 1,
            id: "ho_1".into(),
            from: "lilidocument".into(),
            to: "lilipdf".into(),
            intent: Intent::Review,
            project: None,
            files: vec![FileRef {
                role: "primary".into(),
                path: file.display().to_string(),
                mime: Some("application/pdf".into()),
                sha256: Some(digest),
            }],
            options: json!({"page": 12}),
            return_to: Some("lilidocument".into()),
            output: Some(dir.join("out.pdf").display().to_string()),
            result: Some(dir.join("result.json").display().to_string()),
            created_at: "2026-12-04T20:40:00Z".into(),
            extra: Map::new(),
        };
        let path = dir.join("ho.json");
        env.write_atomic(&path).unwrap();
        let mut back = Envelope::open(&path).unwrap();
        back.extra.insert("future_field".into(), json!(true));
        back.write_atomic(&path).unwrap();
        let reread = std::fs::read_to_string(&path).unwrap();
        assert!(
            reread.contains("future_field"),
            "unknown fields survive a write"
        );
        Envelope::open(&path).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[allow(deprecated)]
    fn read_parses_what_open_refuses() {
        // The sharp edge, pinned: `read` is parse-only, so an unsupported version
        // comes back Ok from it and only `verify`/`open` refuses. If this test
        // ever starts failing because `read` got strict, the deprecation can go.
        let dir = temp("read-open");
        let path = dir.join("v2.json");
        let env = base();
        let mut v: serde_json::Value = serde_json::to_value(&env).unwrap();
        v["handoff"] = json!(2);
        std::fs::write(&path, serde_json::to_vec_pretty(&v).unwrap()).unwrap();

        assert!(
            Envelope::read(&path).is_ok(),
            "read parses an envelope it should not accept"
        );
        let err = Envelope::open(&path).unwrap_err();
        assert_eq!(
            err.error,
            HandoffError::UnsupportedVersion(2),
            "open refuses the same file"
        );
        assert!(
            err.envelope.is_some(),
            "it parsed, so the app knows where a result would go"
        );
        assert_eq!(
            err.answer("lili.apps.pdf").unwrap(),
            None,
            "an unsupported version is not answered"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn refuses_urls_missing_files_and_bad_hashes() {
        let dir = temp("bad");

        let mut url = base();
        url.files = vec![FileRef {
            role: "primary".into(),
            path: "https://x/y.pdf".into(),
            mime: None,
            sha256: None,
        }];
        assert_eq!(
            url.verify(),
            Err(HandoffError::Url("https://x/y.pdf".into()))
        );
        assert_eq!(url.verify().unwrap_err().exit(), Exit::FileMissing);

        let mut missing = base();
        missing.files = vec![FileRef {
            role: "primary".into(),
            path: dir.join("nope.pdf").display().to_string(),
            mime: None,
            sha256: None,
        }];
        assert!(matches!(missing.verify(), Err(HandoffError::Missing(_))));

        let file = dir.join("b.pdf");
        std::fs::write(&file, b"x").unwrap();
        let mut bad = base();
        bad.files = vec![FileRef {
            role: "primary".into(),
            path: file.display().to_string(),
            mime: None,
            sha256: Some("0".repeat(64)),
        }];
        assert!(matches!(
            bad.verify(),
            Err(HandoffError::HashMismatch { .. })
        ));

        let mut v2 = base();
        v2.handoff = 2;
        assert_eq!(
            v2.verify().unwrap_err().exit(),
            Exit::Unsupported,
            "an envelope version we cannot read is a contract version we do not support, not a missing file"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn intent_parsing_falls_back_to_open() {
        assert_eq!(Intent::parse("compress"), Intent::Compress);
        assert_eq!(Intent::parse("something-new"), Intent::Open);
    }
}

#[cfg(test)]
mod result_file_tests {
    use super::*;

    #[test]
    fn authenticated_failure_writes_a_result() {
        let err = HandoffError::HashMismatch {
            path: "/tmp/a.pdf".into(),
            expected: "aa".into(),
            got: "bb".into(),
        };
        let r = RunResult::for_handoff_error(&err, Intent::Ocr, "lili.apps.pdf", "lili.apps.hub")
            .expect("a checksum mismatch is answered, not ignored");
        assert!(!r.ok);
        assert_eq!(r.code, Some(FailureCode::ChecksumMismatch));
        assert_eq!(r.intent, Some(Intent::Ocr));
        assert_eq!(r.from.as_deref(), Some("lili.apps.pdf"));
        assert_eq!(r.to.as_deref(), Some("lili.apps.hub"));
        assert!(r.error.is_some());
    }

    #[test]
    fn an_envelope_that_is_not_ours_leaves_nothing() {
        for err in [
            HandoffError::Json("bad".into()),
            HandoffError::UnsupportedVersion(2),
        ] {
            assert!(
                RunResult::for_handoff_error(&err, Intent::Ocr, "lili.apps.pdf", "lili.apps.hub")
                    .is_none(),
                "{err:?} must not produce a result file"
            );
        }
    }

    #[test]
    fn corrupt_and_encrypted_are_their_own_codes() {
        for (code, name) in [
            (FailureCode::CorruptInput, "corrupt_input"),
            (FailureCode::EncryptedInput, "encrypted_input"),
        ] {
            assert_eq!(code.as_str(), name);
            let json = serde_json::to_string(&code).unwrap();
            assert_eq!(json, format!("\"{name}\""));
            assert_eq!(serde_json::from_str::<FailureCode>(&json).unwrap(), code);
        }
    }

    #[test]
    fn a_missing_or_future_code_reads_as_engine_error() {
        let raw = r#"{"ok": false, "code": "some_future_code"}"#;
        let r: RunResult = serde_json::from_str(raw).unwrap();
        assert_eq!(r.code, Some(FailureCode::EngineError));
        assert_eq!(r.effective_code(), Some(FailureCode::EngineError));

        let bare: RunResult = serde_json::from_str(r#"{"ok": false}"#).unwrap();
        assert_eq!(bare.code, None);
        assert_eq!(
            bare.effective_code(),
            Some(FailureCode::EngineError),
            "a failure with no code is still a failure"
        );

        let fine = RunResult::ok();
        assert_eq!(fine.effective_code(), None);
    }

    #[test]
    fn every_code_round_trips() {
        for code in [
            FailureCode::ChecksumMismatch,
            FailureCode::UnsupportedInput,
            FailureCode::UnsupportedOutput,
            FailureCode::EngineError,
        ] {
            let json = serde_json::to_string(&code).unwrap();
            assert_eq!(json, format!("\"{}\"", code.as_str()));
            let back: FailureCode = serde_json::from_str(&json).unwrap();
            assert_eq!(back, code);
        }
    }

    #[test]
    fn a_failure_file_survives_the_write_and_read_cycle() {
        let dir = std::env::temp_dir().join(format!("lili-result-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("result.json");
        let r = RunResult::failure(
            FailureCode::UnsupportedOutput,
            Intent::Export,
            "lili.apps.pdf",
            "lili.apps.hub",
            "the preset needs a vector engine this build does not have",
        );
        r.write_atomic(&path).unwrap();
        let back = RunResult::read(&path).unwrap();
        assert!(!back.ok);
        assert_eq!(back.code, Some(FailureCode::UnsupportedOutput));
        assert_eq!(back.intent, Some(Intent::Export));
        assert!(!path.with_extension("json.tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod open_and_answer_tests {
    use super::*;

    fn temp(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("lili-open-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn write(
        dir: &std::path::Path,
        files: Vec<FileRef>,
        result: Option<String>,
    ) -> std::path::PathBuf {
        let env = Envelope {
            handoff: 1,
            id: "ho-1".into(),
            from: "lili.apps.hub".into(),
            to: "lili.apps.pdf".into(),
            intent: Intent::Ocr,
            project: None,
            files,
            options: serde_json::json!({}),
            return_to: None,
            output: Some(dir.join("out.pdf").display().to_string()),
            result,
            created_at: "2026-12-04T20:40:00Z".into(),
            extra: serde_json::Map::new(),
        };
        let path = dir.join("ho.json");
        env.write_atomic(&path).unwrap();
        path
    }

    #[test]
    fn a_bad_hash_is_answered_at_the_result_path() {
        let dir = temp("hash");
        let input = dir.join("in.pdf");
        std::fs::write(&input, b"%PDF-1.7").unwrap();
        let out = dir.join("result.json");
        let path = write(
            &dir,
            vec![FileRef {
                role: "primary".into(),
                path: input.display().to_string(),
                mime: None,
                sha256: Some("00".repeat(32)),
            }],
            Some(out.display().to_string()),
        );
        let err = Envelope::open(&path).unwrap_err();
        let answered = err
            .answer("lili.apps.pdf")
            .unwrap()
            .expect("a bad hash is answered");
        assert_eq!(answered, out);
        let r = RunResult::read(&out).unwrap();
        assert_eq!(r.code, Some(FailureCode::ChecksumMismatch));
        assert_eq!(r.from.as_deref(), Some("lili.apps.pdf"));
        assert_eq!(r.to.as_deref(), Some("lili.apps.hub"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_is_not_json_leaves_nothing() {
        let dir = temp("garbage");
        let path = dir.join("ho.json");
        std::fs::write(&path, b"not json at all").unwrap();
        let err = Envelope::open(&path).unwrap_err();
        assert!(err.envelope.is_none());
        assert_eq!(err.answer("lili.apps.pdf").unwrap(), None);
        assert!(!dir.join("result.json").exists(), "nothing may be written");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
