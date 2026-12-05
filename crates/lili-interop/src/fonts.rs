//! Shared font catalog.
//!
//! One folder per machine and one per user, owned by the Hub:
//!   Windows  %PROGRAMDATA%\LiliApps\fonts   + %LOCALAPPDATA%\LiliApps\fonts
//!   Linux    /usr/local/share/liliapps/fonts + ~/.local/share/liliapps/fonts
//!   macOS    /Library/Application Support/LiliApps/fonts + ~/Library/Application Support/LiliApps/fonts
//!
//! The Hub sets `LILIFONTS` and `LILIFONTS_INDEX` for every child process.
//! Apps read those first, then their own bundled fonts, then the system.

use crate::presets::Preset;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FontIndex {
    pub version: u32,
    #[serde(default)]
    pub families: Vec<FontFamily>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FontFamily {
    pub family: String,
    #[serde(default)]
    pub weights: Vec<u16>,
    /// Variable axes, e.g. {"wght": [300, 900]}.
    #[serde(default)]
    pub axes: BTreeMap<String, serde_json::Value>,
    pub path: String,
    #[serde(default)]
    pub key_id: Option<String>,
    /// Rights granted by the font's license: any of "print", "app", "web".
    #[serde(default)]
    pub embedding: Vec<String>,
    /// Convenience mirror of "web" in `embedding`.
    #[serde(default)]
    pub web: bool,
    /// "OFL" | "commercial" | unknown.
    #[serde(default)]
    pub license: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmbedTarget {
    /// Embedding into a PDF or other print output.
    Print,
    /// Bundling the font inside an application package.
    App,
    /// Serving as a webfont in HTML/EPUB output.
    Web,
}

impl EmbedTarget {
    pub fn as_str(self) -> &'static str {
        match self {
            EmbedTarget::Print => "print",
            EmbedTarget::App => "app",
            EmbedTarget::Web => "web",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmbedDenied {
    /// The index lists this family and its terms do not grant this target.
    NotPermitted { family: String, target: EmbedTarget },
}

impl std::fmt::Display for EmbedDenied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EmbedDenied::NotPermitted { family, target } => write!(
                f,
                "ترخيص الخط «{family}» مش بيسمح بالتضمين في {}",
                match target {
                    EmbedTarget::Print => "ملف مطبوع",
                    EmbedTarget::App => "تطبيق",
                    EmbedTarget::Web => "ويب",
                }
            ),
        }
    }
}

impl FontIndex {
    pub fn from_json(raw: &str) -> Result<FontIndex, String> {
        serde_json::from_str(raw).map_err(|e| format!("fonts.index.json: {e}"))
    }

    pub fn load(path: &std::path::Path) -> Result<FontIndex, String> {
        let raw = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        FontIndex::from_json(&raw)
    }

    /// Read the index the Hub advertised in the environment.
    pub fn from_env() -> Option<FontIndex> {
        let path = index_path()?;
        FontIndex::load(&path).ok()
    }

    pub fn find(&self, family: &str) -> Option<&FontFamily> {
        self.families
            .iter()
            .find(|f| f.family.eq_ignore_ascii_case(family))
    }

    /// OFL fonts always may be embedded; a family the index lists follows its
    /// terms; a family the index does **not** list is allowed.
    ///
    /// Unknown is allowed on purpose: most real documents use Carlito, Caladea,
    /// Noto or another system face that no Lili index will ever list, and
    /// refusing those would block ordinary exports. Only a font the index
    /// explicitly restricts is refused, and it is named in the error.
    pub fn can_embed(&self, family: &str, target: EmbedTarget) -> Result<(), EmbedDenied> {
        let Some(entry) = self.find(family) else {
            return Ok(());
        };
        if entry.license.as_deref() == Some("OFL") {
            return Ok(());
        }
        let granted = entry.embedding.iter().any(|e| e == target.as_str())
            || (target == EmbedTarget::Web && entry.web);
        if granted {
            Ok(())
        } else {
            Err(EmbedDenied::NotPermitted {
                family: entry.family.clone(),
                target,
            })
        }
    }

    /// Check the fonts an export **newly** embeds.
    ///
    /// Fonts already embedded in an input file are NOT passed here: passing them
    /// through (merge, compress, OCR, page ops) is not re-embedding, and the Hub
    /// already cleared them when they were first embedded. Re-checking them would
    /// block work the user is licensed to do.
    pub fn check_new_embeds(
        &self,
        newly_embedded: &[String],
        preset: Preset,
    ) -> Result<(), EmbedDenied> {
        for family in newly_embedded {
            for target in preset.required_embedding() {
                self.can_embed(family, *target)?;
            }
        }
        Ok(())
    }

    /// The families that were embedded but that the index does not know.
    /// They are allowed; this is for logging, so a report can name the face an
    /// export used without pretending to know its terms.
    pub fn unknown_embeds(&self, families: &[String]) -> Vec<String> {
        families
            .iter()
            .filter(|f| self.find(f).is_none())
            .cloned()
            .collect()
    }

    /// Check the face that is **actually in the output after subsetting**.
    ///
    /// Subsetting and renaming can leave the file carrying a different family
    /// name than the document asked for (a substituted or fallback face). Check
    /// what landed in the file; when that name cannot be resolved, fall back to
    /// the family the document named.
    pub fn check_embedded(
        &self,
        declared: &str,
        embedded: Option<&str>,
        preset: Preset,
    ) -> Result<(), EmbedDenied> {
        let family = match embedded {
            Some(name) if !name.trim().is_empty() => name.trim(),
            _ => declared,
        };
        for target in preset.required_embedding() {
            self.can_embed(family, *target)?;
        }
        Ok(())
    }
}

pub fn fonts_dir() -> Option<PathBuf> {
    std::env::var_os("LILIFONTS").map(PathBuf::from)
}

pub fn index_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("LILIFONTS_INDEX") {
        return Some(PathBuf::from(p));
    }
    fonts_dir().map(|d| d.join("fonts.index.json"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn index() -> FontIndex {
        FontIndex::from_json(
            &json!({
                "version": 1,
                "families": [
                    {"family": "Hassan", "path": "hassan/Hassan[wght].ttf",
                     "embedding": ["print", "app"], "web": false, "license": "commercial",
                     "key_id": "LIC-1", "axes": {"wght": [300, 900]}},
                    {"family": "Cairo", "path": "cairo/Cairo.ttf", "license": "OFL"},
                    {"family": "Locked", "path": "locked/x.ttf", "embedding": [], "web": false,
                     "license": "commercial"}
                ]
            })
            .to_string(),
        )
        .unwrap()
    }

    #[test]
    fn permits_per_terms_and_allows_unknown() {
        let idx = index();
        assert!(idx.can_embed("Hassan", EmbedTarget::Print).is_ok());
        assert_eq!(
            idx.can_embed("Hassan", EmbedTarget::Web),
            Err(EmbedDenied::NotPermitted {
                family: "Hassan".into(),
                target: EmbedTarget::Web
            })
        );
        // Unknown is allowed: real documents use Carlito, Caladea, Noto, and
        // refusing them would block ordinary exports.
        assert!(idx.can_embed("Nope", EmbedTarget::Print).is_ok());
        assert_eq!(
            idx.unknown_embeds(&["Nope".into(), "Cairo".into()]),
            vec!["Nope".to_string()]
        );
        // The face actually embedded wins; when it is unknown, the declared one decides.
        assert!(idx
            .check_embedded("Nope", Some("Cairo"), Preset::Web)
            .is_ok());
        assert!(idx.check_embedded("Cairo", None, Preset::Web).is_ok());
        assert!(idx
            .check_embedded("Nope", Some("Locked"), Preset::Print)
            .is_err());
        assert!(idx.check_embedded("Hassan", None, Preset::Web).is_err());
        assert!(
            idx.can_embed("Cairo", EmbedTarget::Web).is_ok(),
            "OFL is always allowed"
        );
    }

    #[test]
    fn checks_only_new_embeds_for_the_preset() {
        let idx = index();
        let new = vec!["Hassan".to_string()];
        assert!(idx.check_new_embeds(&new, Preset::Print).is_ok());
        assert!(idx.check_new_embeds(&new, Preset::Web).is_err());
        // An input file's existing fonts are simply not in the list.
        assert!(idx.check_new_embeds(&[], Preset::Web).is_ok());
        assert!(idx
            .check_new_embeds(&["Locked".to_string()], Preset::Print)
            .is_err());
    }
}
