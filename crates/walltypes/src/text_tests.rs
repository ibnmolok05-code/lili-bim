//! The text reader's tests: lines from bytes, and the spec they make.

use crate::table;
use crate::text::{self, Problem};

const EXTRACTED: &[u8] = include_bytes!("../tests/fixtures/extracted.txt");
/// The same specification as `word-spec.docx`, exported to Markdown by pandoc: its table is aligned in columns under a line
/// of dashes, not separated by tabs.
const MARKDOWN: &[u8] = include_bytes!("../tests/fixtures/word-spec.md");

#[test]
fn a_documents_text_becomes_the_lines_the_table_reads() {
    let lines = text::lines(EXTRACTED).expect("text this reads");
    assert_eq!(lines[0], "Wall types from the specification");
    assert_eq!(lines[1], "Code\tName\tExterior\tFire rating\tLayers", "the tabs a table's cells are separated by are kept");
    assert_eq!(lines.len(), 6, "empty lines are dropped");
    let spec = table::read(&lines).expect("a table this reads");
    assert_eq!(spec.assemblies.len(), 2);
    assert_eq!(spec.min_exterior_thickness_mm, Some(200.0));
}

#[test]
fn a_byte_order_mark_and_windows_line_endings_are_read() {
    let bytes = b"\xEF\xBB\xBFCode\tLayers\r\nINT-100\t100 block structure\r\n";
    let lines = text::lines(bytes).expect("text this reads");
    assert_eq!(lines, vec!["Code\tLayers".to_string(), "INT-100\t100 block structure".to_string()]);
}

#[test]
fn bytes_that_are_not_utf8_are_refused() {
    assert_eq!(text::lines(b"Code\tLayers\n\xFF\xFE broken"), Err(Problem::NotUtf8));
}

#[test]
fn text_past_the_cap_is_refused() {
    let big = vec![b'a'; text::MAX_BYTES + 1];
    assert_eq!(text::lines(&big), Err(Problem::TooBig(text::MAX_BYTES + 1)));
}

#[test]
fn a_markdown_export_written_by_pandoc_is_read_into_the_same_spec() {
    let lines = text::lines(MARKDOWN).expect("text this reads");
    let spec = table::read(&lines).expect("a table this reads");
    assert_eq!(spec.assemblies.len(), 3, "the export's table, cut at the columns its ruler names");
    assert_eq!(spec.assemblies[0].fire_rating.as_deref(), Some("EI 60"));
    assert_eq!(spec.assemblies[2].fire_rating.as_deref(), Some("EI 30"));
    assert_eq!(spec.min_exterior_thickness_mm, Some(200.0), "the line after the table is still read");
}

#[test]
fn a_line_that_is_not_one_of_the_tables_rows_is_left_alone() {
    let lines = text::lines(MARKDOWN).expect("text this reads");
    assert!(lines.iter().any(|l| l == "Min exterior thickness: 200"), "a line left of the first column is not cut into cells");
    assert!(lines.iter().any(|l| l == "Wall types from the specification"), "and neither is the paragraph above it");
}
