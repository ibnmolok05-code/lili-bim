//! The document reader's tests: each kind read, and the one that is refused by name.

use crate::document::{self, Kind, Problem};
use crate::docx;

const WORD: &[u8] = include_bytes!("../tests/fixtures/spec.docx");
const TEXT: &[u8] = include_bytes!("../tests/fixtures/extracted.txt");
/// A Word document whose table merges a cell down over two rows, as Word writes a real specification.
const MERGED: &[u8] = include_bytes!("../tests/fixtures/merged.docx");
/// A specification written by python-docx, a library that writes what Word writes, not XML typed by hand.
const WORD_REAL: &[u8] = include_bytes!("../tests/fixtures/word-spec.docx");
/// The same, its header merged across two columns the rows below keep apart.
const WORD_MERGED_HEADER: &[u8] = include_bytes!("../tests/fixtures/word-merged-header.docx");

#[test]
fn a_word_document_is_read_into_the_spec_it_names() {
    let spec = document::spec(WORD, "wall types.docx").expect("a document this reads");
    assert_eq!(spec.assemblies.len(), 2);
    assert_eq!(spec.assemblies[0].code, "EXT-300");
    assert_eq!(spec.min_exterior_thickness_mm, Some(200.0));
}

#[test]
fn a_text_document_is_read_into_the_same_spec() {
    let spec = document::spec(TEXT, "wall types.txt").expect("a document this reads");
    assert_eq!(spec.assemblies.len(), 2);
    assert_eq!(spec.assemblies[1].code, "INT-120");
}

#[test]
fn markdown_is_read_as_text() {
    assert_eq!(document::kind_of("spec.markdown"), Some(Kind::Text));
    assert_eq!(document::kind_of("SPEC.MD"), Some(Kind::Text));
}

#[test]
fn a_pdf_is_refused_and_says_what_to_hand_over_instead() {
    assert_eq!(document::spec(b"%PDF-1.7 whatever", "spec.pdf"), Err(Problem::PdfNotRead));
    assert_eq!(Problem::PdfNotRead.code(), "pdf_not_read");
    assert!(Problem::PdfNotRead.advice().contains("Word document"), "the advice names what works");
}

#[test]
fn a_name_of_no_known_kind_is_refused() {
    assert_eq!(document::spec(b"anything", "spec.dwg"), Err(Problem::UnknownKind("spec.dwg".to_string())));
    assert_eq!(document::spec(b"anything", "spec"), Err(Problem::UnknownKind("spec".to_string())));
}

#[test]
fn a_file_named_word_that_is_not_one_is_refused_by_the_word_reader() {
    assert_eq!(document::spec(b"not a zip", "spec.docx"), Err(Problem::Docx(docx::Problem::NotAZip)));
}

#[test]
fn a_word_document_with_merged_cells_is_read_into_the_spec_it_names() {
    let spec = document::spec(MERGED, "merged.docx").expect("a document this reads");
    assert_eq!(spec.assemblies.len(), 3, "the second table's row is not an assembly, and reading stops there");
    assert_eq!(spec.assemblies[0].fire_rating.as_deref(), Some("EI 60"));
    assert_eq!(spec.assemblies[1].fire_rating.as_deref(), Some("EI 60"), "the rating written once over two rows is both rows'");
    assert_eq!(spec.assemblies[2].fire_rating.as_deref(), Some("EI 30"));
}

#[test]
fn a_specification_written_by_a_word_library_is_read() {
    let spec = document::spec(WORD_REAL, "word-spec.docx").expect("a document this reads");
    assert_eq!(spec.assemblies.len(), 3);
    assert_eq!(spec.assemblies[1].fire_rating.as_deref(), Some("EI 60"), "the rating merged over the two external walls");
    assert_eq!(spec.min_exterior_thickness_mm, Some(200.0), "a paragraph after the table is read too");
}

#[test]
fn a_specification_whose_header_is_merged_across_two_columns_is_read() {
    let spec = document::spec(WORD_MERGED_HEADER, "word-merged-header.docx").expect("a document this reads");
    assert_eq!(spec.assemblies.len(), 2);
    assert_eq!(spec.assemblies[0].fire_rating.as_deref(), Some("EI 60"));
    assert_eq!(spec.assemblies[1].fire_rating.as_deref(), Some("EI 30"));
    assert_eq!(spec.min_exterior_thickness_mm, Some(200.0));
}
