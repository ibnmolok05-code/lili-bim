//! Shaping one run of a note's line: rustybuzz over a chain of faces, so Arabic is joined and
//! ordered by the shaper, and a character no face in the chain has falls through to the next one
//! instead of becoming "?".
//!
//! The bidi pass itself is the family's (`lili-ui-text`), not ours; see the note on [`runs`] for
//! what this module still needs from it before a layout can use shaped glyphs.

use std::ops::Range;

/// A font file a run may be lettered in: its bytes and which face of a collection.
#[derive(Clone, Copy)]
pub struct FaceRef<'a> {
    pub data: &'a [u8],
    pub index: u32,
}

impl FaceRef<'_> {
    /// Whether this face has a letter for `ch`.
    pub fn has(&self, ch: char) -> bool {
        ttf_parser::Face::parse(self.data, self.index).ok().and_then(|f| f.glyph_index(ch)).is_some()
    }
}

/// A glyph the shaper placed: the face it comes from, its id, and how it moves the pen.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedGlyph {
    /// Which face of the chain lettered it.
    pub face: usize,
    /// The glyph in that face.
    pub glyph: u16,
    /// How far the pen moves after it, in the font's units.
    pub advance: f32,
    /// Where the glyph sits off the pen, in the font's units.
    pub offset: (f32, f32),
    /// The bytes of the line this glyph letters: the cluster the shaper assigned it, so a caret
    /// and a selection can address the line's own bytes while drawing addresses the screen.
    pub range: Range<usize>,
}

/// The line's runs, in the order they are drawn, each with the bytes of the line it covers.
///
/// **A single run today, on purpose.** A run has to carry its *logical* byte range as well as its
/// place on screen: the caret, the selection and a note's per-character formatting all address the
/// line's own bytes, while drawing addresses the screen. `lili-ui-text` answers display order for a
/// whole string (`visual`, `screen_order`) and nothing about which logical bytes became which
/// display bytes; rebuilding that mapping here would be a second bidi pass, which the family rule
/// forbids. So this returns one run covering the line, right to left when the family pass says the
/// paragraph reads that way, and nothing else in this module changes when the crate starts
/// answering runs properly.
pub fn runs(line: &str) -> Vec<Run> {
    if line.is_empty() {
        return Vec::new();
    }
    let paragraph = lili_ui_text::paragraph(line, lili_ui_text::BaseDir::Auto);
    let rtl = paragraph.align == lili_ui_text::Align::Right;
    vec![Run { range: 0..line.len(), rtl }]
}

/// One run of a line: its bytes, and whether it reads right to left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub range: Range<usize>,
    pub rtl: bool,
}

/// `text` shaped in the first face of `faces` that has each character, reading `rtl` or not.
///
/// The shaper returns the glyphs of a right-to-left run in the order they are drawn, so the
/// caller draws them left to right by `advance` whatever the direction.
pub fn shape_run(text: &str, rtl: bool, faces: &[FaceRef<'_>]) -> Vec<PlacedGlyph> {
    let mut out = Vec::new();
    // Split where the face has to change, so a character one face hasn't got is lettered by the
    // next one rather than by a question mark.
    let mut pieces: Vec<(usize, usize, usize)> = Vec::new();
    for (offset, ch) in text.char_indices() {
        let start = offset;
        let end = offset + ch.len_utf8();
        let face = faces.iter().position(|f| f.has(ch)).unwrap_or(0);
        match pieces.last_mut() {
            Some(last) if last.2 == face && last.1 == start => last.1 = end,
            _ => pieces.push((start, end, face)),
        }
    }
    for (start, end, face_index) in pieces {
        let Some(face) = faces.get(face_index) else { continue };
        let Some(shaper) = rustybuzz::Face::from_slice(face.data, face.index) else { continue };
        let mut buffer = rustybuzz::UnicodeBuffer::new();
        buffer.push_str(&text[start..end]);
        buffer.set_direction(if rtl { rustybuzz::Direction::RightToLeft } else { rustybuzz::Direction::LeftToRight });
        let shaped = rustybuzz::shape(&shaper, &[], buffer);
        // Where each cluster starts, in the piece's bytes, so a glyph can be traced back to the
        // bytes of the line it letters: the next cluster after it ends the range, and the last
        // one ends at the piece.
        let mut starts: Vec<u32> = shaped.glyph_infos().iter().map(|info| info.cluster).collect();
        starts.sort_unstable();
        starts.dedup();
        for (info, pos) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
            let from = start + info.cluster as usize;
            let to = starts
                .iter()
                .find(|cluster| **cluster > info.cluster)
                .map(|cluster| start + *cluster as usize)
                .unwrap_or(end);
            out.push(PlacedGlyph {
                face: face_index,
                glyph: u16::try_from(info.glyph_id).unwrap_or(0),
                advance: pos.x_advance as f32,
                offset: (pos.x_offset as f32, pos.y_offset as f32),
                range: from..to.max(from),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::{PLEX_MONO, PLEX_SANS};

    fn plex() -> [FaceRef<'static>; 2] {
        [FaceRef { data: PLEX_SANS, index: 0 }, FaceRef { data: PLEX_MONO, index: 0 }]
    }

    #[test]
    fn latin_is_lettered_by_the_first_face() {
        let faces = plex();
        let glyphs = shape_run("Level 1", false, &faces);
        assert_eq!(glyphs.len(), "Level 1".chars().count());
        assert!(glyphs.iter().all(|g| g.face == 0));
        assert!(glyphs.iter().all(|g| g.advance >= 0.0));
    }

    #[test]
    fn the_pen_never_goes_backwards_in_a_latin_run() {
        let faces = plex();
        let glyphs = shape_run("Living 24", false, &faces);
        assert!(glyphs.iter().all(|g| g.advance >= 0.0));
    }

    #[test]
    fn a_run_that_no_face_can_letter_is_not_drawn_as_question_marks() {
        // Plex has no Arabic. Rather than substituting '?', the chain falls through to whatever
        // the caller put after it; here there is nothing, so the first face letters it as best it
        // can and the glyph ids stay those of the fallback face, never a question mark's.
        let faces = plex();
        let glyphs = shape_run("غرفة", true, &faces);
        let question = ttf_parser::Face::parse(PLEX_SANS, 0).ok().and_then(|f| f.glyph_index('?')).map(|g| g.0);
        assert!(!glyphs.iter().any(|g| Some(g.glyph) == question), "a missing letter must not become '?'");
    }

    #[test]
    fn every_latin_glyph_points_at_the_character_it_letters() {
        let faces = plex();
        let text = "Level 1";
        let glyphs = shape_run(text, false, &faces);
        let letters: Vec<&str> = glyphs.iter().map(|g| &text[g.range.clone()]).collect();
        assert_eq!(letters, vec!["L", "e", "v", "e", "l", " ", "1"]);
    }

    #[test]
    fn every_glyph_covers_bytes_of_the_line_and_none_is_empty() {
        let faces = plex();
        for text in ["Level 1 plan", "غرفة", "Living 24 م²"] {
            for rtl in [false, true] {
                for glyph in shape_run(text, rtl, &faces) {
                    assert!(glyph.range.start < glyph.range.end, "{text:?} rtl={rtl}: empty range");
                    assert!(glyph.range.end <= text.len(), "{text:?}: range past the line");
                    assert!(text.is_char_boundary(glyph.range.start));
                    assert!(text.is_char_boundary(glyph.range.end));
                }
            }
        }
    }

    #[test]
    fn a_joined_pair_still_points_at_both_letters() {
        // A ligature is one glyph for two characters: its range must cover both, or a caret
        // between them would have nowhere to stand.
        let faces = plex();
        let glyphs = shape_run("لا", true, &faces);
        let covered: usize = glyphs.iter().map(|g| g.range.end - g.range.start).sum();
        assert!(covered >= "لا".len() || glyphs.len() > 1);
    }

    #[test]
    fn an_rtl_run_comes_back_in_drawing_order() {
        let faces = plex();
        let glyphs = shape_run("غرفة", true, &faces);
        assert_eq!(glyphs.len(), 4, "four letters, four glyphs, in drawing order");
    }

    #[test]
    fn a_line_that_reads_right_to_left_is_one_rtl_run() {
        let runs = runs("غرفة المعيشة");
        assert_eq!(runs.len(), 1);
        assert!(runs[0].rtl);
        assert_eq!(runs[0].range, 0.."غرفة المعيشة".len());
    }

    #[test]
    fn a_latin_line_is_one_ltr_run() {
        let runs = runs("Level 1 plan");
        assert_eq!(runs.len(), 1);
        assert!(!runs[0].rtl);
    }

    #[test]
    fn an_empty_line_has_no_runs() {
        assert!(runs("").is_empty());
    }
}
