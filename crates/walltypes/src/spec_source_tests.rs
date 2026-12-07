//! The spec that comes from the book: read through the shipped path, and its citations kept.

use crate::document;
use crate::table;

const SPEC: &[u8] = include_bytes!("../specs/site-supervision.txt");

#[test]
fn the_books_spec_reads_through_the_shipped_path_and_keeps_its_citations() {
    let spec = document::spec(SPEC, "site-supervision.txt").expect("a spec this crate reads");
    assert_eq!(spec.assemblies.len(), 10);
    let first = &spec.assemblies[0];
    assert_eq!(first.code, "CON-SIL-090");
    assert_eq!(first.thickness(), 90.0);
    assert_eq!(first.fire_rating.as_deref(), Some("1 hr"));
    assert_eq!(first.source.as_deref(), Some("§12.4 Table 12.1 (p. 408)"), "every assembly says where it comes from");
    assert!(spec.assemblies.iter().all(|a| a.source.is_some()));
}

#[test]
fn a_source_column_is_read_and_may_be_left_out() {
    let lines = vec!["Code\tLayers\tFire rating\tSource".to_string(), "A-1\t100 block structure\t1 hr\t§1.2 (p. 3)".to_string()];
    let spec = table::read(&lines).expect("a table this reads");
    assert_eq!(spec.assemblies[0].source.as_deref(), Some("§1.2 (p. 3)"));
    let lines = vec!["Code\tLayers\tFire rating".to_string(), "A-1\t100 block structure\t1 hr".to_string()];
    let spec = table::read(&lines).expect("a table without a source column");
    assert_eq!(spec.assemblies[0].source, None, "a spec that cites nothing says nothing");
}
