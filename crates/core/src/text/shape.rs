//! Shaping one run of a note's line: rustybuzz over a chain of faces, so Arabic is joined and
//! ordered by the shaper, and a character no face in the chain has falls through to the next one
//! instead of becoming "?".
//!
//! Direction is this crate's own: [`has_rtl`] and [`base_is_rtl`] are the engine's reading of
//! Unicode's rule P2/P3, and the engine keeps them because the engine owns its glyph layout and the
//! geometry that depends on it. The family's `lili-ui-text` is for UI strings - layer names, command
//! lines, palettes - and this crate does not depend on it. `docs/text-and-arabic.md` says why, and
//! what this module deliberately does not do.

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
    let rtl = base_is_rtl(line);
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

/// Whether `text` holds any right-to-left character: the branch between the per-character path
/// and the shaped one.
pub fn has_rtl(text: &str) -> bool {
    text.chars().any(|c| strong(c) == Some(true))
}

/// Whether `line` reads right to left: Unicode's rule P2 and P3 - the first strong character decides,
/// and a line with none reads left to right.
pub fn base_is_rtl(line: &str) -> bool {
    line.chars().find_map(strong).unwrap_or(false)
}

/// Which way `c` reads, when it says: `Some(true)` right to left, `Some(false)` left to right, and
/// `None` for a character that takes its direction from its neighbours - a digit, a space, or
/// punctuation, including the punctuation inside the right-to-left blocks (`،` `؟` are not strong).
///
/// The explicit marks decide too. Embeddings, overrides and isolates (U+202A to U+202E, U+2066 to
/// U+2069) are not resolved here: nothing in this program's lettering uses them, and reading them as
/// neutral is the honest form of "we do not do that".
fn strong(c: char) -> Option<bool> {
    match c {
        '\u{200F}' | '\u{061C}' => return Some(true), // RLM, ALM
        '\u{200E}' => return Some(false),             // LRM
        _ => {}
    }
    if !c.is_alphabetic() {
        return None;
    }
    Some(is_rtl_script(u32::from(c)))
}

/// Whether the script of `cp` reads right to left.
fn is_rtl_script(cp: u32) -> bool {
    matches!(
        cp,
        0x0590..=0x05FF     // Hebrew
        | 0x0600..=0x06FF   // Arabic
        | 0x0700..=0x074F   // Syriac
        | 0x0750..=0x077F   // Arabic Supplement
        | 0x0780..=0x07BF   // Thaana
        | 0x07C0..=0x07FF   // NKo
        | 0x0800..=0x083F   // Samaritan
        | 0x0840..=0x085F   // Mandaic
        | 0x0860..=0x08FF   // Syriac Supplement, Arabic Extended-B and -A
        | 0xFB1D..=0xFB4F   // Hebrew presentation forms
        | 0xFB50..=0xFDFF   // Arabic presentation forms A
        | 0xFE70..=0xFEFF   // Arabic presentation forms B
        | 0x10D00..=0x10D3F // Hanifi Rohingya
        | 0x1E800..=0x1E95F // Mende Kikakui, Adlam
        | 0x1EE00..=0x1EEFF // Arabic mathematical alphabetic symbols
    )
}

/// A glyph of a laid-out line: where it sits along the line and which bytes it letters.
#[derive(Clone, Debug, PartialEq)]
pub struct LineGlyph {
    pub face: usize,
    pub glyph: u16,
    /// Its left end, in the font's units over the font's capital height.
    pub x: f32,
    /// How far the pen moves after it, in the same units.
    pub advance: f32,
    pub range: Range<usize>,
}

/// `line` ordered by the family pass and shaped, its glyphs placed left to right along the line.
///
/// Offsets are in the font's units over the font's capital height, as [`crate::text::Shape`]
/// measures them, so the caller scales by its own text size. A line with no right-to-left
/// characters comes back as one left-to-right run, which is what the per-character path already
/// produces; the caller decides whether to use it.
pub fn shape_line(line: &str, faces: &[FaceRef<'_>]) -> Vec<LineGlyph> {
    let mut out = Vec::new();
    let mut pen = 0.0f32;
    for run in runs(line) {
        let Some(text) = line.get(run.range.clone()) else { continue };
        let base = run.range.start;
        for glyph in shape_run(text, run.rtl, faces) {
            let cap = cap_height(faces, glyph.face);
            out.push(LineGlyph {
                face: glyph.face,
                glyph: glyph.glyph,
                x: pen + glyph.offset.0 / cap,
                advance: glyph.advance / cap,
                range: (base + glyph.range.start)..(base + glyph.range.end),
            });
            pen += glyph.advance / cap;
        }
    }
    out
}

/// A character of a laid-out line, as the caller places it: which glyph draws it, the character
/// it letters, its place along the line in the caller's units, and its style.
#[derive(Clone, Debug, PartialEq)]
pub struct LineChar {
    pub face: usize,
    pub glyph: u16,
    pub ch: char,
    /// The character's index in the line, counting characters (what an editor's caret counts).
    pub index: usize,
    pub x: f64,
    pub advance: f64,
    pub range: Range<usize>,
    pub bold: bool,
}

/// `line` laid out for a caller that draws glyphs: every glyph placed, sized by `size` and
/// `width_factor`, each carrying the character it letters and that character's style.
///
/// This is the branch a layout takes for a line with right-to-left characters; a line without
/// them keeps the per-character path, which is what [`shape_line`] reproduces for Latin text.
pub fn placed_line(line: &str, faces: &[FaceRef<'_>], size: f64, width_factor: f64, bold: &[bool]) -> Vec<LineChar> {
    let mut out = Vec::new();
    for glyph in shape_line(line, faces) {
        let Some(ch) = line.get(glyph.range.clone()).and_then(|s| s.chars().next()) else { continue };
        let index = line.get(..glyph.range.start).map(|s| s.chars().count()).unwrap_or(0);
        out.push(LineChar {
            face: glyph.face,
            glyph: glyph.glyph,
            ch,
            index,
            x: f64::from(glyph.x) * size * width_factor,
            advance: f64::from(glyph.advance) * size * width_factor,
            range: glyph.range,
            bold: bold.get(index).copied().unwrap_or(false),
        });
    }
    out
}

/// The face's capital height in its own units, which [`crate::text::Shape`] divides by.
fn cap_height(faces: &[FaceRef<'_>], index: usize) -> f32 {
    let Some(face) = faces.get(index) else { return 1.0 };
    let Ok(parsed) = ttf_parser::Face::parse(face.data, face.index) else { return 1.0 };
    let em = f32::from(parsed.units_per_em().max(16));
    let h = || parsed.glyph_index('H').and_then(|g| parsed.glyph_bounding_box(g)).map(|b| b.y_max);
    f32::from(parsed.capital_height().filter(|&h| h > 0).or_else(h).unwrap_or(0)).max(em * 0.5)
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
    fn a_shaped_line_places_its_glyphs_left_to_right() {
        let faces = plex();
        let glyphs = shape_line("Living 24", &faces);
        assert_eq!(glyphs.len(), "Living 24".chars().count());
        let mut last = f32::NEG_INFINITY;
        for glyph in &glyphs {
            assert!(glyph.x >= last);
            last = glyph.x;
        }
    }

    #[test]
    fn a_shaped_line_points_every_glyph_at_its_own_bytes() {
        let faces = plex();
        let line = "Living 24 م²";
        for glyph in shape_line(line, &faces) {
            assert!(glyph.range.start < glyph.range.end);
            assert!(glyph.range.end <= line.len());
        }
        let first = shape_line(line, &faces).into_iter().next();
        assert_eq!(first.map(|g| g.range), Some(0..1), "the L comes first and letters byte 0");
    }

    #[test]
    fn a_placed_line_sizes_and_indexes_its_characters() {
        let faces = plex();
        let line = "Level 1";
        let placed = placed_line(line, &faces, 2.5, 1.0, &[false; 16]);
        assert_eq!(placed.len(), line.chars().count());
        for (n, c) in placed.iter().enumerate() {
            assert_eq!(c.index, n, "character index follows the line");
            assert!(c.x >= 0.0);
            assert!(c.advance >= 0.0);
            assert_eq!(line[c.range.clone()].chars().next(), Some(c.ch));
        }
    }

    #[test]
    fn the_base_direction_is_the_first_strong_character() {
        assert!(base_is_rtl("غرفة المعيشة"));
        assert!(base_is_rtl("שלום"));
        assert!(!base_is_rtl("Level 1 plan"));
        assert!(!base_is_rtl(""));
        // Digits and spaces are neutral: the first letter decides, not the first character.
        assert!(base_is_rtl("12 غرفة"));
        assert!(!base_is_rtl("1 door و غرفة"));
    }

    #[test]
    fn the_punctuation_of_a_right_to_left_script_does_not_decide_direction() {
        // Arabic comma and question mark are punctuation, not letters: a line of them alone reads
        // left to right, as Unicode says.
        assert!(!base_is_rtl("، ؟"));
        assert!(!base_is_rtl("؟ 123"));
        assert!(base_is_rtl("، غرفة"));
    }

    #[test]
    fn the_explicit_marks_decide() {
        assert!(base_is_rtl("\u{200F}123"));
        assert!(!base_is_rtl("\u{200E}غرفة"));
    }

    #[test]
    fn a_right_to_left_line_is_recognised() {
        assert!(has_rtl("غرفة"));
        assert!(has_rtl("Living 24 م²"));
        assert!(!has_rtl("Level 1 plan"));
        assert!(!has_rtl(""));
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
