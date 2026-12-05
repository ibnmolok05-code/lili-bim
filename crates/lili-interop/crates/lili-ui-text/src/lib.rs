//! Bidi text for UI widgets.
//!
//! UI toolkits shape text well and order it badly. A toolkit that draws a string in the order it
//! is stored draws Arabic and Hebrew with their words reversed and their brackets on the wrong
//! side, because the string arrives in reading (logical) order and nothing reorders it. This crate
//! runs the Unicode Bidirectional Algorithm (UAX #9) and answers the two things a widget needs,
//! per paragraph: the string in display order, and the side to align it to.
//!
//! # The widget rule
//!
//! [`visual`] (and [`paragraph`]) return **display order**: the runs of the line are already
//! placed as the screen shows them, brackets inside right-to-left runs mirrored, and the letters
//! of each right-to-left run left in **reading order** for the shaper to reverse — which every
//! shaping toolkit does (harfrust in egui, HarfBuzz, DirectWrite, CoreText).
//!
//! So: hand the returned string to the widget and **do not reorder it again**. Do not run it
//! through another bidi pass, do not reverse it, do not wrap it in right-to-left markup. The one
//! thing left for the caller is the alignment the paragraph reports ([`Align::Right`] for
//! right-to-left text) and, for a painter that draws glyphs strictly left to right with no
//! shaper at all, [`screen_order`] instead of [`visual`].
//!
//! # The other way to get it wrong: do not re-segment the display string
//!
//! Display order has no logical anchoring left in it. Taking [`visual`]'s output and splitting it
//! into runs again re-reverses a bare Arabic-letter-plus-neutral paragraph, because the splitter
//! reads already-moved text as if it were reading order. The rule is UAX #9's, not any one
//! renderer's: take run boundaries and display order from the bidi pass on the **logical**
//! string, hand each right-to-left run to the shaper in reading order and let the shaper reverse
//! it, and never re-segment the display string to find runs. Judge a result by comparing the
//! placed order with the UAX #9 display order, each right-to-left run put back in reading order
//! for the comparison.
//!
//! The crate's own tests use `python-bidi`, the Python reference implementation, as that
//! oracle: `tests/oracle/gen.py` bakes its answers into `tests/oracle/oracle_data.rs`.
//!
//! # Off by default
//!
//! A paragraph with no right-to-left characters comes back byte-identical and left-aligned, so
//! Latin-only interfaces render exactly as they do today.
//!
//! # Scope
//!
//! Each line is its own paragraph and takes its direction from its first strong character. The
//! layout itself stays left to right: long right-to-left paragraphs are best kept to one line or
//! split with `\n`, since a toolkit that wraps a single string onto several lines keeps the order
//! of the whole string.

use std::borrow::Cow;
use std::ops::Range;
use unicode_bidi::ParagraphBidiInfo;
use unicode_segmentation::UnicodeSegmentation;

/// Which way a paragraph runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BaseDir {
    /// Take the direction from the first strong character (Unicode's paragraph rule, P2/P3).
    #[default]
    Auto,
    /// Force left-to-right.
    Ltr,
    /// Force right-to-left.
    Rtl,
}

/// Which side a paragraph is aligned to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Right,
}

/// A paragraph ready for a widget: the text in display order (see the crate docs), its base
/// direction, and the side to align it to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paragraph {
    pub text: String,
    pub base: BaseDir,
    pub align: Align,
}

/// Wraps a run that must stay one left-to-right unit inside right-to-left text: a left-to-right
/// override inside an isolate, so the run is placed as a whole and keeps its own order.
const UNIT_START: &str = "\u{2066}\u{202D}";
const UNIT_END: &str = "\u{202C}\u{2069}";

/// Whether `text` has a character from a right-to-left script (Hebrew, Arabic, Syriac, Thaana,
/// N'Ko, Samaritan, Mandaic and their presentation forms).
pub fn has_rtl(text: &str) -> bool {
    text.chars().any(|c| matches!(c, '\u{0590}'..='\u{08FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFC}'))
}

/// The base direction the text itself asks for: its first strong character's. Text with no strong
/// character (digits, punctuation, spaces) reads as left-to-right.
pub fn base_direction(text: &str) -> BaseDir {
    for c in text.chars() {
        if has_rtl(c.encode_utf8(&mut [0; 4])) {
            return BaseDir::Rtl;
        }
        if c.is_alphabetic() {
            return BaseDir::Ltr;
        }
    }
    BaseDir::Ltr
}

/// A paragraph for a widget: [`visual`] plus the base direction and alignment. `base` `Auto` takes
/// the direction from the text; `Ltr` hands the text back untouched (the off-by-default path).
pub fn paragraph(text: &str, base: BaseDir) -> Paragraph {
    let resolved = match base {
        BaseDir::Auto => base_direction(text),
        forced => forced,
    };
    if resolved == BaseDir::Ltr {
        return Paragraph { text: text.to_owned(), base: BaseDir::Ltr, align: Align::Left };
    }
    Paragraph { text: visual(text).into_owned(), base: BaseDir::Rtl, align: Align::Right }
}

/// `text` in the order the widget draws correctly (see the crate docs): runs in display order,
/// letters of right-to-left runs in reading order. Text without right-to-left characters is
/// returned as it is.
pub fn visual(text: &str) -> Cow<'_, str> {
    if !has_rtl(text) {
        return Cow::Borrowed(text);
    }
    let on_screen = screen_order(text);
    // The shaper reverses each run of right-to-left letters itself, so put those back in reading
    // order; everything between them stays where the algorithm placed it.
    let mut output = String::with_capacity(on_screen.len());
    // Whole clusters, so a combining mark travels with the letter it belongs to.
    let clusters: Vec<&str> = on_screen.graphemes(true).collect();
    // A space between two right-to-left words resolves to the right-to-left level in UAX #9, so it
    // stays inside the run: reversing the words separately would leave the run split where the
    // shaper expects it whole.
    let rtl: Vec<bool> = clusters
        .iter()
        .enumerate()
        .map(|(index, cluster)| {
            if has_rtl(cluster) {
                return true;
            }
            if !cluster.chars().all(char::is_whitespace) {
                return false;
            }
            let before = clusters[..index].iter().rev().find(|c| !c.chars().all(char::is_whitespace));
            let after = clusters[index + 1..].iter().find(|c| !c.chars().all(char::is_whitespace));
            matches!((before, after), (Some(b), Some(a)) if has_rtl(b) && has_rtl(a))
        })
        .collect();
    let mut letters: Vec<&str> = Vec::new();
    for (cluster, in_run) in clusters.iter().zip(&rtl) {
        if *in_run {
            letters.push(cluster);
        } else {
            output.extend(letters.drain(..).rev());
            output.push_str(cluster);
        }
    }
    output.extend(letters.drain(..).rev());
    Cow::Owned(output)
}

/// `text` as it appears on screen, read left to right: what [`visual`] makes a shaped widget draw.
/// For a painter with no shaper at all, which draws glyphs strictly in the string's order.
pub fn screen_order(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            output.push('\n');
        }
        visual_line(line, &mut output);
    }
    output
}

/// A message in display order (see [`visual`]), with each `{placeholder}` kept whole where it
/// stands, so a value substituted afterwards lands in the right place and keeps its own order: a
/// number, a file name, or a label that is already in display order.
pub fn visual_template(text: &str) -> Cow<'_, str> {
    if !has_rtl(text) || !text.contains('{') {
        return visual(text);
    }
    let mut marked = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        marked.push_str(before);
        let Some((name, remaining)) = after.split_once('}') else {
            marked.push('{');
            rest = after;
            continue;
        };
        marked.push_str(UNIT_START);
        marked.push('{');
        marked.push_str(name);
        marked.push('}');
        marked.push_str(UNIT_END);
        rest = remaining;
    }
    marked.push_str(rest);
    Cow::Owned(visual(&marked).into_owned())
}

/// One run of a line after the bidi pass: the bytes it covers in the logical string, the level
/// UAX #9 resolved for it (odd means right to left), and the bytes it occupies in display order.
///
/// A layout needs both halves: the caret, the selection and per-character formatting address the
/// logical string's own bytes, while drawing addresses [`screen_order`]. These runs are the bridge,
/// and using them is how an app avoids re-segmenting the display string.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    /// Byte range in the logical string.
    pub logical: Range<usize>,
    /// Resolved embedding level; odd levels are right to left.
    pub level: u8,
    /// Byte range in [`screen_order`]'s output, in display order.
    pub display: Range<usize>,
}

/// The bidi runs of `text`, in display order, with the mapping a layout needs between the
/// logical bytes it edits and the display bytes it draws.
pub fn runs(text: &str) -> Vec<Run> {
    let mut out = Vec::new();
    let mut display_len = 0usize;
    let mut offset = 0usize;
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            display_len += 1;
        }
        if !line.is_empty() {
            let info = ParagraphBidiInfo::new(line, None);
            let (levels, visual) = info.visual_runs(0..line.len());
            for run in visual {
                let Some(slice) = line.get(run.clone()) else { continue };
                let level = levels.get(run.start).map_or(0, |level| level.number());
                let start = display_len;
                let width: usize = if level % 2 == 1 {
                    slice.graphemes(true).filter(|g| !g.chars().all(is_control)).map(|g| mirrored(g).len()).sum()
                } else {
                    slice.chars().filter(|c| !is_control(*c)).map(char::len_utf8).sum()
                };
                display_len += width;
                out.push(Run {
                    logical: (offset + run.start)..(offset + run.end),
                    level,
                    display: start..display_len,
                });
            }
        }
        offset += line.len() + 1;
    }
    out
}

/// Every drawn cluster of `text`: its byte range in the logical string, its byte range in
/// [`screen_order`]'s output, and whether it belongs to a right-to-left run.
fn clusters(text: &str) -> Vec<(Range<usize>, Range<usize>, bool)> {
    let mut out = Vec::new();
    let mut display_len = 0usize;
    let mut offset = 0usize;
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            display_len += 1;
        }
        if !line.is_empty() {
            let info = ParagraphBidiInfo::new(line, None);
            let (levels, visual) = info.visual_runs(0..line.len());
            for run in visual {
                let Some(slice) = line.get(run.clone()) else { continue };
                let rtl = levels.get(run.start).is_some_and(|level| level.is_rtl());
                let mut cursor = run.start;
                let mut pieces: Vec<(Range<usize>, &str)> = Vec::new();
                for grapheme in slice.graphemes(true) {
                    let len = grapheme.len();
                    pieces.push((cursor..(cursor + len), grapheme));
                    cursor += len;
                }
                if rtl {
                    pieces.reverse();
                }
                for (logical, grapheme) in pieces {
                    if grapheme.chars().all(is_control) {
                        continue;
                    }
                    let drawn = if rtl { mirrored(grapheme) } else { grapheme };
                    let len = drawn.len();
                    out.push((
                        (offset + logical.start)..(offset + logical.end),
                        display_len..(display_len + len),
                        rtl,
                    ));
                    display_len += len;
                }
            }
        }
        offset += line.len() + 1;
    }
    out
}

/// Where a caret sitting at `logical` byte offset in `text` sits in [`screen_order`]'s output.
pub fn display_byte(text: &str, logical: usize) -> usize {
    let all = clusters(text);
    for (logical_range, display_range, rtl) in &all {
        if logical_range.start == logical {
            return if *rtl { display_range.end } else { display_range.start };
        }
    }
    for (logical_range, display_range, rtl) in &all {
        if logical_range.end == logical {
            return if *rtl { display_range.start } else { display_range.end };
        }
    }
    match all.last() {
        Some((_, display_range, _)) => display_range.end,
        None => 0,
    }
}

/// The logical byte offset a caret at `display` byte offset in [`screen_order`]'s output maps back
/// to.
///
/// One display position can serve two logical offsets: at the boundary between a right-to-left run
/// and a left-to-right one, the caret sits in the same place whether you think of it as the end of
/// the first run or the start of the second. [`display_byte`] sends both offsets to that one
/// position, and this function answers with the offset a caret drawn there sits before (trailing
/// affinity), which is the second of the two. An editor that needs the other one keeps the
/// affinity it already has from where the caret came from.
pub fn logical_byte(text: &str, display: usize) -> usize {
    let all = clusters(text);
    // A cluster that starts at this display position first, so the caret reads as sitting before
    // the character that begins there.
    for (logical_range, display_range, rtl) in &all {
        if display_range.start == display {
            return if *rtl { logical_range.end } else { logical_range.start };
        }
    }
    for (logical_range, display_range, rtl) in &all {
        if display_range.end == display {
            return if *rtl { logical_range.start } else { logical_range.end };
        }
    }
    if display == 0 {
        0
    } else {
        text.len()
    }
}

/// One line in display order.
fn visual_line(line: &str, output: &mut String) {
    // Empty paragraphs have no bidi levels. Their separators are kept by screen_order.
    if line.is_empty() {
        return;
    }
    let info = ParagraphBidiInfo::new(line, None);
    let (levels, runs) = info.visual_runs(0..line.len());
    for run in runs {
        let Some(text) = line.get(run.clone()) else { continue };
        let rtl = levels.get(run.start).is_some_and(|level| level.is_rtl());
        if rtl {
            // Whole grapheme clusters, reversed: a combining mark never separates from its base.
            output.extend(text.graphemes(true).rev().filter(|g| !g.chars().all(is_control)).map(mirrored));
        } else {
            output.extend(text.chars().filter(|c| !is_control(*c)));
        }
    }
}

/// Directional formatting characters: they steer the algorithm and have no glyph to draw.
fn is_control(c: char) -> bool {
    matches!(c, '\u{200E}' | '\u{200F}' | '\u{061C}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// The mirrored form of a paired punctuation mark drawn inside a right-to-left run (UAX #9 L4),
/// for the marks interface text uses.
fn mirrored(grapheme: &str) -> &str {
    match grapheme {
        "(" => ")",
        ")" => "(",
        "[" => "]",
        "]" => "[",
        "{" => "}",
        "}" => "{",
        "<" => ">",
        ">" => "<",
        "«" => "»",
        "»" => "«",
        "‹" => "›",
        "›" => "‹",
        "≤" => "≥",
        "≥" => "≤",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn left_to_right_text_is_unchanged() {
        for text in ["Extrude", "Save changes to Bracket?", "Units: mm", "", "a\nb", "↖ 2 selected", "Living room 24 m2"] {
            assert!(matches!(visual(text), Cow::Borrowed(t) if t == text), "{text}");
            let p = paragraph(text, BaseDir::Auto);
            assert_eq!(p.text, text, "byte-identical: {text:?}");
            assert_eq!(p.align, Align::Left);
        }
    }

    /// A right-to-left sentence is one run, spaces included, so the shaper reverses it whole and
    /// `visual` leaves its letters in reading order. The words only swap places on screen.
    #[test]
    fn a_right_to_left_sentence_is_one_run() {
        assert_eq!(visual("שלום"), "שלום");
        assert_eq!(screen_order("שלום"), "םולש");
        assert_eq!(visual("שמור בשם"), "שמור בשם");
        assert_eq!(screen_order("שמור בשם"), "םשב רומש");
    }

    #[test]
    fn numbers_units_and_latin_words_keep_their_order() {
        assert_eq!(visual("יחידות: mm"), "mm :יחידות");
        assert_eq!(screen_order("יחידות: mm"), "mm :תודיחי");
        assert_eq!(visual("סקיצה12"), "12סקיצה");
        assert_eq!(visual("ייצוא STEP"), "STEP ייצוא");
        assert_eq!(visual("עומק 20.5 mm"), "mm 20.5 עומק");
    }

    #[test]
    fn brackets_inside_right_to_left_text_are_mirrored() {
        assert_eq!(visual("פרמטרים (5)"), "(5) פרמטרים");
        assert_eq!(visual("غرفة (كبيرة)"), "(كبيرة) غرفة");
    }

    #[test]
    fn each_line_is_its_own_paragraph() {
        assert_eq!(visual("שלום עולם\nworld"), "שלום עולם\nworld");
        assert_eq!(visual("\nשלום עולם\n\nworld\n"), "\nשלום עולם\n\nworld\n");
        assert_eq!(screen_order("שלום עולם\nworld"), "םלוע םולש\nworld");
        assert_eq!(visual_template("שלום\n\n{count}"), "שלום\n\n{count}");
        assert_eq!(screen_order("\n\n"), "\n\n");
    }

    #[test]
    fn placeholders_stay_whole_where_they_stand() {
        assert_eq!(visual_template("לשמור את השינויים ב־{name}?"), "?{name}לשמור את השינויים ב־");
        assert_eq!(visual_template("{count} נבחרו"), "נבחרו {count}");
        assert_eq!(visual_template("Save {name}?"), "Save {name}?");
        assert_eq!(screen_order("{count} נבחרו"), "{count} ורחבנ");
        assert_eq!(visual_template("סגור {"), visual("סגור {"));
    }

    #[test]
    fn arabic_sentences_read_right_to_left() {
        let p = paragraph("غرفة المعيشة كبيرة ومريحة", BaseDir::Auto);
        assert_eq!(p.base, BaseDir::Rtl);
        assert_eq!(p.align, Align::Right);
        // One run in reading order, which for a whole right-to-left sentence is the logical text
        // itself; the shaper reverses it, and only then does the last word sit leftmost.
        assert_eq!(p.text, "غرفة المعيشة كبيرة ومريحة");
        let on_screen = screen_order(&p.text);
        assert_eq!(on_screen, p.text.chars().rev().collect::<String>());
        assert!(on_screen.starts_with("ةحيرمو"), "leftmost word is the last one: {:?}", on_screen);
        assert!(on_screen.ends_with("ةفرغ"), "rightmost word is the first one: {:?}", on_screen);
        assert_eq!(p.text.graphemes(true).count(), "غرفة المعيشة كبيرة ومريحة".graphemes(true).count());
    }

    #[test]
    fn runs_bridge_logical_bytes_and_display_bytes() {
        let text = "Hello مرحبا world";
        let found = runs(text);
        assert_eq!(found.len(), 3, "{found:?}");
        assert_eq!(found[0].logical, 0..6);
        assert_eq!(found[0].level % 2, 0);
        assert_eq!(found[1].logical, 6..16);
        assert_eq!(found[1].level % 2, 1);
        assert_eq!(found[2].logical, 16..22);
        // The display ranges tile the display string, in order, and nothing else.
        let on_screen = screen_order(text);
        let mut cursor = 0;
        for run in &found {
            assert_eq!(run.display.start, cursor);
            assert!(on_screen.get(run.display.clone()).is_some(), "{run:?}");
            cursor = run.display.end;
        }
        assert_eq!(cursor, on_screen.len());
        // Two lines: the second line's runs still address the whole logical string.
        let two = runs("abc\nمرحبا");
        assert_eq!(two.len(), 2);
        assert_eq!(two[1].logical, 4..14);
    }

    #[test]
    fn caret_positions_round_trip_through_display_order() {
        for text in ["Hello مرحبا world", "مرحبا", "abc 123 مرحبا xyz", "مرحبا abc 123"] {
            let all_runs = runs(text);
            let mut run_edges: Vec<usize> = Vec::new();
            for run in &all_runs {
                run_edges.push(run.logical.start);
                run_edges.push(run.logical.end);
            }
            let mut boundaries: Vec<usize> = vec![0];
            boundaries.extend(text.char_indices().map(|(index, c)| index + c.len_utf8()));
            for logical in boundaries {
                let display = display_byte(text, logical);
                let back = logical_byte(text, display);
                if run_edges.contains(&logical) {
                    // A run boundary is where one display position serves two logical offsets,
                    // so only the edge itself has to come back, not the same side of it.
                    assert!(
                        run_edges.contains(&back),
                        "{text:?}: run edge {logical} -> display {display} -> logical {back} (not a run edge)"
                    );
                } else {
                    assert_eq!(back, logical, "{text:?}: logical {logical} -> display {display} -> logical {back}");
                }
            }
        }
    }

    #[test]
    fn digits_inside_arabic_keep_their_order() {
        let p = paragraph("غرفة المعيشة 24 م²", BaseDir::Auto);
        assert_eq!(p.base, BaseDir::Rtl);
        assert!(p.text.contains("24"), "the number stays intact: {:?}", p.text);
        let at = p.text.find("24").unwrap();
        assert!(p.text[at..].starts_with("24"), "2 before 4: {:?}", p.text);
    }

    #[test]
    fn a_combining_mark_stays_with_its_letter() {
        // Ba + fatha: one cluster, never split across a run boundary.
        let p = paragraph("بَ", BaseDir::Rtl);
        assert_eq!(p.text.graphemes(true).count(), 1, "one cluster: {:?}", p.text);
        assert!(p.text.starts_with('ب'), "the letter keeps its mark after it: {:?}", p.text);
    }

    #[test]
    fn a_forced_base_is_honoured() {
        let p = paragraph("Living room", BaseDir::Rtl);
        assert_eq!(p.align, Align::Right);
        assert_eq!(p.base, BaseDir::Rtl);
        assert!(p.text.contains("Living"), "Latin keeps its own order: {:?}", p.text);
    }

    #[test]
    fn digits_only_read_left_to_right() {
        let p = paragraph("24", BaseDir::Auto);
        assert_eq!(p.base, BaseDir::Ltr);
        assert_eq!(p.text, "24");
    }
}
