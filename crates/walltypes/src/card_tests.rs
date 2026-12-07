//! The card's tests: what a person reads before anything changes.

use serde_json::{Value, json};

use crate::card::{Card, GroupKey};
use crate::plan;
use crate::snapshot::Snapshot;
use crate::spec::Spec;

fn spec(v: Value) -> Spec {
    Spec::read(&v.to_string()).expect("a spec this crate reads")
}

fn snap(v: Value) -> Snapshot {
    Snapshot::read(&v.to_string()).expect("a snapshot this crate reads")
}

fn layer(function: &str, material: &str, thickness: f64) -> Value {
    json!({"function": function, "material": material, "thickness_mm": thickness})
}

fn two_assemblies() -> Value {
    json!({
        "min_exterior_thickness_mm": 200.0,
        "assemblies": [
            {"code": "EXT-300", "exterior": true, "thickness_mm": 300.0,
             "layers": [layer("structure", "concrete", 300.0)]},
            {"code": "INT-120", "exterior": false, "thickness_mm": 120.0,
             "layers": [layer("structure", "block", 120.0)]}
        ]
    })
}

fn room(id: u64, name: &str) -> Value {
    json!({"id": id, "name": name, "number": format!("{id}"), "level": "L1", "use_name": "office"})
}

fn wall(id: u64, thickness: f64, sides: [Option<u64>; 2]) -> Value {
    json!({"id": id, "type_name": "INT-120", "thickness_mm": thickness, "level": "L1", "sides": sides})
}

fn house() -> Snapshot {
    snap(json!({
        "wall_types": ["EXT-300", "INT-120"],
        "rooms": [room(11, "Office 1"), room(12, "Office 2")],
        "walls": [
            wall(3, 300.0, [None, Some(11)]),
            wall(1, 120.0, [Some(11), Some(12)]),
            wall(2, 150.0, [None, Some(12)])
        ]
    }))
}

fn card() -> Card {
    Card::of(&plan(&spec(two_assemblies()), &house()))
}

#[test]
fn the_card_groups_the_assignments_first_and_then_the_questions_in_order() {
    let c = card();
    let keys: Vec<GroupKey> = c.groups.iter().map(|g| g.key).collect();
    assert_eq!(keys, vec![GroupKey::Assigned, GroupKey::ThinExterior], "one group per kind present, in order");
}

#[test]
fn an_empty_group_is_left_out() {
    let c = card();
    assert!(c.group(GroupKey::NoRooms).is_none(), "no wall of this house has no rooms, so no group says so");
    assert!(c.group(GroupKey::Ambiguous).is_none());
}

#[test]
fn the_summary_counts_are_the_plans() {
    let p = plan(&spec(two_assemblies()), &house());
    let c = Card::of(&p);
    assert_eq!(c.summary.walls, p.totals.walls);
    assert_eq!(c.summary.assigned, p.totals.assigned);
    assert_eq!(c.summary.questions, p.totals.questions);
    assert_eq!(c.summary.walls, c.summary.assigned + c.summary.questions);
}

#[test]
fn a_row_keeps_the_evidence_that_decided_it() {
    let c = card();
    let assigned = c.group(GroupKey::Assigned).expect("a group of assignments");
    let interior = assigned.rows.iter().find(|r| r.wall == 1).expect("the partition");
    assert_eq!(interior.assembly.as_deref(), Some("INT-120"));
    assert_eq!(interior.current.as_deref(), Some("INT-120"));
    assert_eq!(interior.left.as_ref().map(|r| r.name.as_str()), Some("Office 1"));
    assert_eq!(interior.right.as_ref().map(|r| r.name.as_str()), Some("Office 2"));
    assert_eq!(interior.matched, vec![crate::plan::Criterion::Interior]);
}

#[test]
fn a_question_row_says_which_wall_and_which_room_made_it_a_question() {
    let c = card();
    let thin = c.group(GroupKey::ThinExterior).expect("the thin exterior wall");
    assert_eq!(thin.count, 1);
    let row = &thin.rows[0];
    assert_eq!(row.wall, 2);
    assert_eq!(row.right.as_ref().map(|r| r.name.as_str()), Some("Office 2"), "the room that made it exterior");
    assert_eq!(row.candidates, vec!["EXT-300".to_string()], "what it would take had it the thickness the spec asks");
    assert!(row.assembly.is_none(), "nothing is assigned to a wall the plan asks about");
}

#[test]
fn the_assigned_walls_are_what_a_person_starts_from() {
    let c = card();
    assert_eq!(c.assigned_walls(), vec![1, 3], "the two walls it would assign, by id");
}

#[test]
fn rows_are_by_wall_id_within_a_group() {
    let walls: Vec<Value> = (1..=5).map(|i| wall(100 + i, 120.0, [Some(11), Some(12)])).collect();
    let s = snap(json!({
        "wall_types": ["EXT-300", "INT-120"],
        "rooms": [room(11, "Office 1"), room(12, "Office 2")],
        "walls": walls
    }));
    let c = Card::of(&plan(&spec(two_assemblies()), &s));
    let assigned = c.group(GroupKey::Assigned).expect("assignments");
    let ids: Vec<u64> = assigned.rows.iter().map(|r| r.wall).collect();
    assert_eq!(ids, vec![101, 102, 103, 104, 105]);
}

#[test]
fn a_wall_of_unknown_sides_has_its_own_group_and_is_not_in_the_assignments() {
    let s = snap(json!({
        "wall_types": ["INT-120"],
        "walls": [{"id": 5, "type_name": "INT-120", "thickness_mm": 120.0, "level": "L1",
                   "sides_known": false, "sides": [null, null]}]
    }));
    let p = plan(&spec(two_assemblies()), &s);
    let c = Card::of(&p);
    let group = c.group(GroupKey::SidesUnknown).expect("the group is there");
    assert_eq!(group.rows.len(), 1);
    assert_eq!(group.rows[0].wall, 5);
    assert!(c.group(GroupKey::Assigned).is_none(), "nothing is assigned for a wall nobody can read");
    assert_eq!(c.summary.walls, 1, "and it is still counted");
}

#[test]
fn a_wall_two_rooms_share_is_its_own_group_and_names_them() {
    let s = snap(json!({
        "wall_types": ["EXT-300", "INT-120"],
        "rooms": [room(11, "Office 1"), room(21, "Store")],
        "walls": [
            {"id": 1, "type_name": "INT-120", "thickness_mm": 120.0, "level": "L1",
             "sides": [null, null], "sides_disputed": [11, 21]}
        ]
    }));
    let c = Card::of(&plan(&spec(two_assemblies()), &s));
    let group = c.group(GroupKey::TwoRooms).expect("the group for a shared side");
    assert_eq!(group.count, 1);
    let names: Vec<&str> = group.rows[0].disputed.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, vec!["Office 1", "Store"], "the card shows the two rooms, so the mistake can be found");
    assert!(group.rows[0].assembly.is_none(), "nothing is assigned to it");
}
