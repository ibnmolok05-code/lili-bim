//! The document reader's tests: what a Word document gives, and what it refuses.

use crate::docx::{self, Problem};

/// The specification the fixtures hold, as the reader hands it over.
const SPEC: &[u8] = include_bytes!("../tests/fixtures/spec.docx");
/// A Word document with no `word/document.xml` in it.
const NOT_A_SPEC: &[u8] = include_bytes!("../tests/fixtures/not-a-spec.docx");
/// A Word document written the way a real one is: a cell merged down over two rows, and a table whose row starts one
/// column in and spans two.
const MERGED: &[u8] = include_bytes!("../tests/fixtures/merged.docx");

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

#[test]
fn a_cell_merged_down_carries_its_text_into_every_row_it_spans() {
    let lines = docx::text(MERGED).expect("a document this reads");
    let rows: Vec<&str> = lines.iter().map(String::as_str).filter(|l| l.contains('\t')).collect();
    assert!(rows[1].contains("EI 60"), "the row the merged cell starts at: {:?}", rows[1]);
    assert!(rows[2].contains("EI 60"), "the row it spans, which holds no text of its own: {:?}", rows[2]);
    assert!(rows[3].contains("EI 30"), "a row with a cell of its own keeps it: {:?}", rows[3]);
}

#[test]
fn a_row_that_starts_short_or_spans_columns_keeps_the_tables_grid() {
    let lines = docx::text(MERGED).expect("a document this reads");
    let row = lines.iter().find(|l| l.contains("Merged across two columns")).expect("the second table's row");
    assert_eq!(row.matches('\t').count(), 3, "four columns: one empty before, the spanned one, then the note: {:?}", row);
}
