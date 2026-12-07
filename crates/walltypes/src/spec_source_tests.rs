//! The spec that comes from the book: read through the shipped path, and its citations kept.

use crate::document;
use crate::table;

const SPEC: &[u8] = include_bytes!("../specs/site-supervision.txt");

#[test]
fn the_books_spec_reads_through_the_shipped_path_and_keeps_its_citations() {
    let spec = document::spec(SPEC, "site-supervision.txt").expect("a spec this crate reads");
    assert_eq!(spec.assemblies.len(), 20, "all four rows of the table: four aggregates, five ratings each");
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

#[test]
fn a_wall_the_book_covers_is_assigned_and_the_rest_are_questions() {
    use crate::assign::plan;
    use crate::plan::{Entry, Reason};

    let spec = document::spec(SPEC, "site-supervision.txt").expect("the book's spec");
    let snap = crate::snapshot::Snapshot::read(
        r#"{
          "wall_types": ["CON-SIL-125", "CON-CAR-100", "INT-120"],
          "rooms": [{"id": 11, "name": "Office 1", "level": "L1"}, {"id": 12, "name": "Office 2", "level": "L1"}],
          "walls": [
            {"id": 1, "type_name": "CON-SIL-125", "thickness_mm": 125.0, "level": "L1", "fire_rating": "2 hr", "sides": [11, 12]},
            {"id": 2, "type_name": "CON-CAR-100", "thickness_mm": 130.0, "level": "L1", "fire_rating": "2 hr", "sides": [11, 12]},
            {"id": 3, "type_name": "INT-120", "thickness_mm": 120.0, "level": "L1", "sides": [11, 12]}
          ]
        }"#,
    )
    .expect("a snapshot");
    let p = plan(&spec, &snap);
    let entry = |id: u64| {
        p.entries
            .iter()
            .find(|e| match e {
                Entry::Assign(a) => a.wall == id,
                Entry::Question(q) => q.wall == id,
            })
            .expect("every wall is in the plan")
    };
    match entry(1) {
        Entry::Assign(a) => assert_eq!(a.assembly, "CON-SIL-125", "125 mm of siliceous concrete at 2 hr is the table's own row"),
        Entry::Question(q) => panic!("this wall is covered by the book: {:?}", q.reason),
    }
    match entry(2) {
        Entry::Question(q) => assert_eq!(
            q.reason,
            Reason::Ambiguous,
            "five assemblies carry 2 hr and none of them is 130 mm thick, so the plan asks instead of picking one"
        ),
        Entry::Assign(a) => panic!("nothing in the book covers this wall, yet it was assigned {}", a.assembly),
    }
    match entry(3) {
        Entry::Question(q) => {
            assert!(matches!(q.reason, Reason::RatingMissing | Reason::NoCandidate), "an interior wall is a question: {:?}", q.reason)
        }
        Entry::Assign(a) => panic!("the book has no interior assembly, yet this was assigned {}", a.assembly),
    }
}
