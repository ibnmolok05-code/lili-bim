//! Export presets. A preset decides which embedding rights a font needs.

use crate::fonts::EmbedTarget;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    /// Press-ready: full resolution, embedded fonts, bleed honoured.
    Print,
    /// Small enough to email, still readable on screen.
    Email,
    /// HTML/EPUB output: webfont rights required.
    Web,
}

impl Preset {
    pub fn parse(s: &str) -> Option<Preset> {
        match s {
            "print" => Some(Preset::Print),
            "email" => Some(Preset::Email),
            "web" => Some(Preset::Web),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Preset::Print => "print",
            Preset::Email => "email",
            Preset::Web => "web",
        }
    }

    /// Embedding rights every font in the document must grant for this preset.
    pub fn required_embedding(self) -> &'static [EmbedTarget] {
        match self {
            Preset::Print | Preset::Email => &[EmbedTarget::Print],
            Preset::Web => &[EmbedTarget::Web],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_map_to_rights() {
        assert_eq!(Preset::parse("print"), Some(Preset::Print));
        assert_eq!(Preset::Email.required_embedding(), &[EmbedTarget::Print]);
        assert_eq!(Preset::Web.required_embedding(), &[EmbedTarget::Web]);
        assert_eq!(Preset::parse("nope"), None);
    }
}
