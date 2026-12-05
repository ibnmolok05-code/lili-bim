//! The `.lili` project file: a JSON sidecar that survives the handoff chain.
//!
//! Any app may read it. Only the app named in `owner_product` writes structural
//! fields; every app may append `outputs` and `chain`. Unknown fields are kept,
//! so an app built against an older contract cannot destroy a newer file.

use crate::hash::sha256_file;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Book,
    Document,
    Markdown,
    Drawing,
    Font,
    Model,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Asset {
    pub id: String,
    pub role: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Output {
    pub role: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    pub by: String,
    pub at: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChainStep {
    pub step: u32,
    pub app: String,
    pub action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub out: Option<String>,
    #[serde(default)]
    pub at: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectFont {
    pub family: String,
    pub path: String,
    #[serde(default)]
    pub axes: Map<String, Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_id: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub lili: u32,
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub owner_product: String,
    pub created_by: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub settings: Value,
    #[serde(default)]
    pub assets: Vec<Asset>,
    #[serde(default)]
    pub outputs: Vec<Output>,
    #[serde(default)]
    pub fonts: Vec<ProjectFont>,
    #[serde(default)]
    pub chain: Vec<ChainStep>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectError {
    Io(String),
    Json(String),
    UnsupportedVersion(u32),
    Invalid(String),
}

impl std::fmt::Display for ProjectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProjectError::Io(m) => write!(f, "{m}"),
            ProjectError::Json(m) => write!(f, "ملف المشروع: {m}"),
            ProjectError::UnsupportedVersion(v) => write!(f, "إصدار ملف المشروع {v} مش مدعوم"),
            ProjectError::Invalid(m) => write!(f, "ملف مشروع غير سليم: {m}"),
        }
    }
}

impl Project {
    pub fn read(path: &Path) -> Result<Project, ProjectError> {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| ProjectError::Io(format!("{}: {e}", path.display())))?;
        let p: Project =
            serde_json::from_str(&raw).map_err(|e| ProjectError::Json(e.to_string()))?;
        if p.lili != 1 {
            return Err(ProjectError::UnsupportedVersion(p.lili));
        }
        if p.id.trim().is_empty() {
            return Err(ProjectError::Invalid("id فاضي".into()));
        }
        Ok(p)
    }

    pub fn write_atomic(&self, path: &Path) -> Result<(), ProjectError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| ProjectError::Io(e.to_string()))?;
        }
        let tmp = path.with_extension("lili.tmp");
        let body =
            serde_json::to_vec_pretty(self).map_err(|e| ProjectError::Json(e.to_string()))?;
        std::fs::write(&tmp, body).map_err(|e| ProjectError::Io(e.to_string()))?;
        std::fs::rename(&tmp, path).map_err(|e| ProjectError::Io(e.to_string()))
    }

    /// Record a produced file. `base` is the project file's folder; the path is
    /// stored relative to it when possible.
    pub fn append_output(&mut self, base: &Path, mut out: Output) -> Result<(), ProjectError> {
        out.path = relative(base, &out.path);
        if out.sha256.is_none() {
            let abs = base.join(&out.path);
            if abs.is_file() {
                out.sha256 = sha256_file(&abs).ok();
            }
        }
        self.outputs.push(out);
        Ok(())
    }

    pub fn append_chain(&mut self, base: &Path, mut step: ChainStep) {
        if let Some(out) = step.out.take() {
            step.out = Some(relative(base, &out));
        }
        step.step = self.chain.iter().map(|s| s.step).max().unwrap_or(0) + 1;
        self.chain.push(step);
    }

    /// The most recent output for a role, as an absolute path.
    pub fn output_for(&self, base: &Path, role: &str) -> Option<PathBuf> {
        self.outputs
            .iter()
            .rev()
            .find(|o| o.role == role)
            .map(|o| base.join(&o.path))
    }
}

/// Make a path relative to the project folder, keeping it as-is when it is
/// outside that folder.
pub fn relative(base: &Path, path: &str) -> String {
    let p = Path::new(path);
    if let Ok(stripped) = p.strip_prefix(base) {
        return stripped.to_string_lossy().replace('\\', "/");
    }
    path.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lili-prj-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn round_trips_and_preserves_unknown_fields() {
        let dir = temp("ok");
        let path = dir.join("book.lili");
        let raw = json!({
            "lili": 1,
            "id": "prj_1",
            "kind": "book",
            "title": "حساب الأعمدة",
            "owner_product": "lilibook",
            "created_by": "lilibook",
            "settings": {"page": {"size": "A4"}},
            "assets": [{"id": "a1", "role": "pages", "path": "src/columns.pdf", "from": "lilipdf"}],
            "future_top_level": {"keep": "me"}
        });
        std::fs::write(&path, serde_json::to_vec_pretty(&raw).unwrap()).unwrap();
        let mut p = Project::read(&path).unwrap();
        assert_eq!(p.kind, Kind::Book);

        std::fs::create_dir_all(dir.join("out")).unwrap();
        std::fs::write(dir.join("out/print.pdf"), b"pdf").unwrap();
        p.append_output(
            &dir,
            Output {
                role: "print-pdf".into(),
                path: dir.join("out/print.pdf").display().to_string(),
                sha256: None,
                by: "lilipdf".into(),
                at: "2026-12-04T20:44:00Z".into(),
                extra: Map::new(),
            },
        )
        .unwrap();
        p.append_chain(
            &dir,
            ChainStep {
                step: 0,
                app: "lilipdf".into(),
                action: "compress".into(),
                out: Some(dir.join("out/print.pdf").display().to_string()),
                at: "2026-12-04T20:44:00Z".into(),
                extra: Map::new(),
            },
        );
        p.write_atomic(&path).unwrap();

        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("future_top_level"),
            "unknown top-level field survives"
        );
        let back = Project::read(&path).unwrap();
        assert_eq!(back.outputs[0].path, "out/print.pdf");
        assert!(back.outputs[0].sha256.is_some());
        assert_eq!(back.chain[0].step, 1);
        assert_eq!(
            back.output_for(&dir, "print-pdf").unwrap(),
            dir.join("out/print.pdf")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_other_versions_and_empty_ids() {
        let dir = temp("bad");
        let path = dir.join("x.lili");
        std::fs::write(
            &path,
            r#"{"lili":2,"id":"p","kind":"book","title":"t","owner_product":"o","created_by":"c"}"#,
        )
        .unwrap();
        assert_eq!(
            Project::read(&path).unwrap_err(),
            ProjectError::UnsupportedVersion(2)
        );
        std::fs::write(
            &path,
            r#"{"lili":1,"id":" ","kind":"book","title":"t","owner_product":"o","created_by":"c"}"#,
        )
        .unwrap();
        assert!(matches!(
            Project::read(&path),
            Err(ProjectError::Invalid(_))
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn kind_names_are_fixed() {
        for (text, kind) in [
            ("book", Kind::Book),
            ("document", Kind::Document),
            ("markdown", Kind::Markdown),
            ("drawing", Kind::Drawing),
            ("font", Kind::Font),
            ("model", Kind::Model),
        ] {
            let v: Kind = serde_json::from_str(&format!("\"{text}\"")).unwrap();
            assert_eq!(v, kind);
        }
    }
}
