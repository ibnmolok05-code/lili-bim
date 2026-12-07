//! The snapshot's tests: the contract's own example, and the snapshots it refuses.

use crate::snapshot::{Problem, Snapshot};

/// The example in `SNAPSHOT-CONTRACT.md`, character for character: this test is what keeps it from drifting.
const EXAMPLE: &str = r#"{
  "wall_types": ["EXT-300", "INT-120"],
  "rooms": [
    {"id": 11, "name": "Office 1", "number": "11", "level": "Level 1", "use_name": "office"},
    {"id": 12, "name": "Office 2", "number": "12", "level": "Level 1", "use_name": "office"}
  ],
  "walls": [
    {"id": 1, "type_name": "INT-120", "thickness_mm": 120.0, "level": "Level 1",
     "room_bounding": true, "fire_rating": "EI 30", "sides": [11, 12]},
    {"id": 2, "type_name": "INT-120", "thickness_mm": 150.0, "level": "Level 1",
     "room_bounding": true, "fire_rating": null, "sides": [null, 12]}
  ]
}"#;

#[test]
fn the_contracts_example_is_a_snapshot_this_crate_reads() {
    let snap = Snapshot::read(EXAMPLE).expect("the example the contract prints");
    assert_eq!(snap.walls.len(), 2);
    assert_eq!(snap.rooms.len(), 2);
    assert_eq!(snap.wall_types, vec!["EXT-300".to_string(), "INT-120".to_string()]);
    assert_eq!(snap.walls[0].sides, [Some(11), Some(12)], "left first, right second, as the wall runs");
    assert_eq!(snap.walls[1].sides, [None, Some(12)]);
    assert_eq!(snap.walls[0].fire_rating.as_deref(), Some("EI 30"));
    assert_eq!(snap.walls[1].fire_rating, None);
    assert!(snap.walls[0].room_bounding);
}

#[test]
fn a_wall_naming_a_room_the_snapshot_does_not_hold_is_refused() {
    let json = r#"{"rooms": [{"id": 11}], "walls": [{"id": 1, "thickness_mm": 100.0, "sides": [11, 99]}]}"#;
    assert_eq!(Snapshot::read(json), Err(Problem::UnknownRoom { wall: 1, room: 99 }));
}

#[test]
fn two_walls_of_one_id_are_refused() {
    let json = r#"{"walls": [{"id": 1, "thickness_mm": 100.0}, {"id": 1, "thickness_mm": 120.0}]}"#;
    assert_eq!(Snapshot::read(json), Err(Problem::DuplicateWall(1)));
}

#[test]
fn a_key_the_snapshot_does_not_know_is_refused() {
    let json = r#"{"walls": [{"id": 1, "thickness_mm": 100.0, "start": [0.0, 0.0]}]}"#;
    assert!(matches!(Snapshot::read(json), Err(Problem::Unreadable(_))), "a wall's start is not the snapshot's: sides are");
}

#[test]
fn a_thickness_past_the_cap_is_refused() {
    let json = r#"{"walls": [{"id": 1, "thickness_mm": 20000.0}]}"#;
    assert_eq!(Snapshot::read(json), Err(Problem::NotFinite(1)));
}

#[test]
fn the_defaults_are_the_models_own() {
    let json = r#"{"walls": [{"id": 1, "thickness_mm": 100.0}]}"#;
    let snap = Snapshot::read(json).expect("a snapshot of one bare wall");
    assert!(snap.walls[0].room_bounding, "a wall bounds rooms unless the model turned it off");
    assert_eq!(snap.walls[0].sides, [None, None]);
    assert_eq!(snap.walls[0].fire_rating, None);
    assert!(snap.wall_types.is_empty(), "unknown types mean no wall is questioned for its type");
}

#[test]
fn a_walls_sides_are_known_unless_the_app_says_otherwise() {
    let json = r#"{"walls": [{"id": 1, "thickness_mm": 100.0}]}"#;
    let snap = Snapshot::read(json).expect("a snapshot of one bare wall");
    assert!(snap.walls[0].sides_known, "a snapshot that says nothing knows its sides");
    let json = r#"{"walls": [{"id": 1, "thickness_mm": 100.0, "sides_known": false}]}"#;
    let snap = Snapshot::read(json).expect("a snapshot that says it could not work them out");
    assert!(!snap.walls[0].sides_known);
}

#[test]
fn a_wall_naming_a_disputed_room_the_snapshot_does_not_hold_is_refused() {
    let json = r#"{"rooms": [{"id": 11}], "walls": [{"id": 1, "thickness_mm": 100.0, "sides_disputed": [11, 99]}]}"#;
    assert_eq!(Snapshot::read(json), Err(Problem::UnknownRoom { wall: 1, room: 99 }));
}

#[test]
fn a_disputed_room_twice_is_refused() {
    let json = r#"{"rooms": [{"id": 11}], "walls": [{"id": 1, "thickness_mm": 100.0, "sides_disputed": [11, 11]}]}"#;
    assert_eq!(Snapshot::read(json), Err(Problem::UnknownRoom { wall: 1, room: 11 }));
}
