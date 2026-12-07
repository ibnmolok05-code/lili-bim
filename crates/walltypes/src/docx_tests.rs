//! The document reader's tests: what a Word document gives, and what it refuses.

use crate::docx::{self, Problem};

/// The specification the fixtures hold, as the reader hands it over.
const SPEC: &[u8] = include_bytes!("../tests/fixtures/spec.docx");
/// A Word document with no `word/document.xml` in it.
const NOT_A_SPEC: &[u8] = include_bytes!("../tests/fixtures/not-a-spec.docx");

#[test]
fn a_word_document_gives_its_paragraphs_and_its_table_rows() {
    let lines = docx::text(SPEC).expect("a document this reads");
    assert_eq!(lines[0], "Wall types from the specification");
    assert_eq!(lines[1], "Code\tName\tExterior\tFire rating\tLayers", "a row's cells are joined by tabs");
    assert!(lines[2].starts_with("EXT-300\t"), "the first assembly is a row: {:?}", lines[2]);
    assert_eq!(lines[4], "Min exterior thickness: 200", "a paragraph after the table is a line of its own");
}

#[test]
fn a_file_that_is_not_a_zip_is_refused() {
    assert_eq!(docx::text(b"a specification written in a text file"), Err(Problem::NotAZip));
}

#[test]
fn a_zip_with_no_word_document_is_refused() {
    assert_eq!(docx::text(NOT_A_SPEC), Err(Problem::NoDocument));
}

#[test]
fn an_empty_file_is_refused() {
    assert_eq!(docx::text(b""), Err(Problem::NotAZip));
}
