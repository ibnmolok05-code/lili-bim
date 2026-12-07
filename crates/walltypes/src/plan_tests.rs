//! The plan's tests: the cases it assigns, and, first, every case it refuses to pick.

use serde_json::{Value, json};

use crate::plan::{Criterion, Entry, Reason};
use crate::snapshot::{Problem as SnapProblem, Snapshot};
use crate::spec::{Problem as SpecProblem, Spec};
use crate::{Plan, plan};

fn spec(v: Value) -> Spec {
    Spec::read(&v.to_string()).expect("a spec this crate reads")
}

fn snap(v: Value) -> Snapshot {
    Snapshot::read(&v.to_string()).expect("a snapshot this crate reads")
}

fn layer(function: &str, material: &str, thickness: f64) -> Value {
    json!({"function": function, "material": material, "thickness_mm": thickness})
}

/// An exterior assembly of 300 mm, an interior one of 120, and a wet one of 120 for bathrooms.
fn four_assemblies() -> Value {
    json!({
        "fire_rating_parameter": "Fire Rating",
        "min_exterior_thickness_mm": 200.0,
        "assemblies": [
            {"code": "EXT-300", "name": "Exterior 300", "exterior": true, "thickness_mm": 300.0,
             "layers": [layer("finish", "plaster", 20.0), layer("structure", "concrete", 200.0),
                        layer("thermal", "insulation", 50.0), layer("finish", "plaster", 30.0)]},
            {"code": "INT-120", "name": "Partition 120", "exterior": false, "thickness_mm": 120.0,
             "layers": [layer("finish", "plaster", 15.0), layer("structure", "block", 90.0),
                        layer("finish", "plaster", 15.0)]},
            {"code": "WET-120", "name": "Wet partition 120", "exterior": false, "spaces": ["bathroom"],
             "thickness_mm": 120.0,
             "layers": [layer("finish", "tile", 15.0), layer("membrane", "waterproofing", 5.0),
                        layer("structure", "block", 85.0), layer("finish", "tile", 15.0)]}
        ]
    })
}

fn room(id: u64, name: &str, use_name: &str) -> Value {
    json!({"id": id, "name": name, "number": format!("{id}"), "level": "L1", "use_name": use_name})
}

fn wall(id: u64, type_name: &str, thickness: f64, sides: [Option<u64>; 2]) -> Value {
    json!({"id": id, "type_name": type_name, "thickness_mm": thickness, "level": "L1", "sides": sides})
}

/// Two offices, a bathroom, an office on an outside wall, and a partition between the offices.
fn house() -> Snapshot {
    snap(json!({
        "wall_types": ["EXT-300", "INT-120", "WET-120"],
        "rooms": [room(11, "Office 1", "office"), room(12, "Office 2", "office"), room(13, "Bathroom", "bathroom")],
        "walls": [
            wall(1003, "INT-120", 120.0, [Some(11), Some(12)]),
            wall(1001, "EXT-300", 300.0, [None, Some(11)]),
            wall(1002, "INT-120", 120.0, [Some(11), Some(13)])
        ]
    }))
}

fn entry_of(p: &Plan, wall: u64) -> &Entry {
    p.entries
        .iter()
        .find(|e| match e {
            Entry::Assign(a) => a.wall == wall,
            Entry::Question(q) => q.wall == wall,
        })
        .expect("the plan holds every wall")
}

fn assembly_of(p: &Plan, wall: u64) -> String {
    match entry_of(p, wall) {
        Entry::Assign(a) => a.assembly.clone(),
        Entry::Question(q) => panic!("wall {wall} was asked about: {:?}", q.reason),
    }
}

#[test]
fn every_wall_appears_once_in_id_order() {
    let p = plan(&spec(four_assemblies()), &house());
    let ids: Vec<u64> = p
        .entries
        .iter()
        .map(|e| match e {
            Entry::Assign(a) => a.wall,
            Entry::Question(q) => q.wall,
        })
        .collect();
    assert_eq!(ids, vec![1001, 1002, 1003], "one entry per wall, by id");
    assert_eq!(p.totals.walls, 3);
    assert_eq!(p.totals.assigned + p.totals.questions, 3);
}

#[test]
fn an_exterior_wall_takes_the_exterior_assembly() {
    let p = plan(&spec(four_assemblies()), &house());
    assert_eq!(assembly_of(&p, 1001), "EXT-300");
    let Entry::Assign(a) = entry_of(&p, 1001) else { panic!("the plan assigns this wall") };
    assert_eq!(a.evidence.matched.first(), Some(&Criterion::Exterior));
    assert!(a.evidence.left.is_none(), "its left side is the outside");
}

#[test]
fn an_interior_wall_takes_the_interior_assembly() {
    let p = plan(&spec(four_assemblies()), &house());
    assert_eq!(assembly_of(&p, 1003), "INT-120");
    let Entry::Assign(a) = entry_of(&p, 1003) else { panic!("the plan assigns this wall") };
    assert_eq!(a.evidence.matched, vec![Criterion::Interior]);
}

#[test]
fn the_space_a_room_names_decides_between_two_assemblies() {
    let p = plan(&spec(four_assemblies()), &house());
    assert_eq!(assembly_of(&p, 1002), "WET-120", "a bathroom partition is the wet one, not the plain one");
    let Entry::Assign(a) = entry_of(&p, 1002) else { panic!("the plan assigns this wall") };
    assert!(a.evidence.matched.contains(&Criterion::Space));
}

#[test]
fn a_wall_already_of_its_assembly_is_still_shown() {
    let p = plan(&spec(four_assemblies()), &house());
    let Entry::Assign(a) = entry_of(&p, 1001) else { panic!("the plan assigns this wall") };
    assert_eq!(a.current.as_deref(), Some("EXT-300"), "the plan says what the wall is now, too");
}

#[test]
fn a_wall_with_no_room_on_either_side_is_a_question() {
    let s = snap(json!({"rooms": [], "walls": [wall(7, "INT-120", 120.0, [None, None])]}));
    let p = plan(&spec(four_assemblies()), &s);
    let Entry::Question(q) = entry_of(&p, 7) else { panic!("asked, not picked") };
    assert_eq!(q.reason, Reason::NoRooms);
    assert!(q.candidates.is_empty());
}

#[test]
fn thirteen_thin_exterior_walls_are_thirteen_questions_named_by_id() {
    let walls: Vec<Value> = (1..=13).map(|i| wall(2000 + i, "INT-120", 150.0, [None, Some(11)])).collect();
    let s = snap(json!({
        "wall_types": ["EXT-300", "INT-120"],
        "rooms": [room(11, "Office 1", "office")],
        "walls": walls
    }));
    let p = plan(&spec(four_assemblies()), &s);
    let asked = p.walls_asked(Reason::ThinExterior);
    assert_eq!(asked.len(), 13, "every thin exterior wall is asked about");
    assert_eq!(asked.first(), Some(&2001));
    assert_eq!(asked.last(), Some(&2013));
    assert_eq!(p.totals.questions, 13);
    assert_eq!(p.totals.by_reason.get(&Reason::ThinExterior), Some(&13));
    assert_eq!(p.totals.assigned, 0, "nothing is guessed");
    let Entry::Question(q) = entry_of(&p, 2007) else { panic!("the plan assigns this wall") };
    assert_eq!(q.candidates, vec!["EXT-300".to_string()], "what it would take had it the thickness the spec asks");
}

#[test]
fn two_assemblies_that_fit_equally_are_a_question() {
    let s = spec(json!({
        "assemblies": [
            {"code": "A", "exterior": false, "layers": [layer("structure", "block", 100.0)]},
            {"code": "B", "exterior": false, "layers": [layer("structure", "brick", 100.0)]}
        ]
    }));
    let p = plan(&s, &house());
    let Entry::Question(q) = entry_of(&p, 1003) else { panic!("asked, not picked") };
    assert_eq!(q.reason, Reason::Ambiguous);
    assert_eq!(q.candidates, vec!["A".to_string(), "B".to_string()]);
}

#[test]
fn a_wall_that_fits_no_assembly_is_a_question() {
    let s = spec(json!({
        "assemblies": [{"code": "EXT-300", "exterior": true, "layers": [layer("structure", "concrete", 300.0)]}]
    }));
    let p = plan(&s, &house());
    let Entry::Question(q) = entry_of(&p, 1003) else { panic!("asked, not picked") };
    assert_eq!(q.reason, Reason::NoCandidate, "an interior wall is never given an exterior assembly");
}

/// A plain interior assembly and a rated one: the spec asks a rated wall for its rating, and leaves a plain wall the plain
/// assembly.
fn rated_spec() -> Spec {
    spec(json!({
        "fire_rating_parameter": "Fire Rating",
        "assemblies": [
            {"code": "INT-120", "exterior": false, "layers": [layer("structure", "block", 120.0)]},
            {"code": "INT-90-EI60", "exterior": false, "fire_rating": "EI 60",
             "layers": [layer("structure", "block", 90.0)]}
        ]
    }))
}

#[test]
fn a_rating_the_wall_does_not_carry_is_a_question() {
    let p = plan(&rated_spec(), &house());
    let Entry::Question(q) = entry_of(&p, 1003) else { panic!("asked, not picked") };
    assert_eq!(q.reason, Reason::RatingMissing, "the spec names a rating and the wall carries none");
}

#[test]
fn a_rating_the_wall_carries_decides_it_and_60_and_60_are_one_rating() {
    let s = snap(json!({
        "rooms": [room(11, "Office 1", "office"), room(12, "Office 2", "office")],
        "walls": [{"id": 5, "type_name": "x", "thickness_mm": 90.0, "fire_rating": "EI60",
                   "sides": [Some(11), Some(12)]}]
    }));
    let p = plan(&rated_spec(), &s);
    assert_eq!(assembly_of(&p, 5), "INT-90-EI60");
    let Entry::Assign(a) = entry_of(&p, 5) else { panic!("the plan assigns this wall") };
    assert!(a.evidence.matched.contains(&Criterion::FireRating));
}

#[test]
fn a_wall_whose_type_the_project_lacks_is_a_question() {
    let s = snap(json!({
        "wall_types": ["EXT-300"],
        "rooms": [room(11, "Office 1", "office"), room(12, "Office 2", "office")],
        "walls": [wall(9, "A type the project deleted", 120.0, [Some(11), Some(12)])]
    }));
    let p = plan(&spec(four_assemblies()), &s);
    let Entry::Question(q) = entry_of(&p, 9) else { panic!("asked, not picked") };
    assert_eq!(q.reason, Reason::UnknownType);
}

#[test]
fn the_same_spec_and_snapshot_give_the_same_plan() {
    let s = spec(four_assemblies());
    let h = house();
    assert_eq!(plan(&s, &h), plan(&s, &h), "nothing about a plan depends on the run");
}

#[test]
fn an_assembly_whose_layers_do_not_sum_to_its_thickness_is_refused() {
    let bad = json!({"assemblies": [{"code": "EXT-300", "exterior": true, "thickness_mm": 300.0,
                                     "layers": [layer("structure", "concrete", 200.0)]}]});
    let e = Spec::read(&bad.to_string()).expect_err("refused");
    assert_eq!(e, SpecProblem::ThicknessMismatch { code: "EXT-300".to_string(), layers: 200.0, declared: 300.0 });
    assert_eq!(e.code(), "thickness_mismatch");
}

#[test]
fn two_assemblies_of_one_code_are_refused() {
    let bad = json!({"assemblies": [
        {"code": "A", "exterior": true, "layers": [layer("structure", "concrete", 100.0)]},
        {"code": "A", "exterior": false, "layers": [layer("structure", "block", 100.0)]}
    ]});
    assert_eq!(Spec::read(&bad.to_string()).expect_err("refused"), SpecProblem::DuplicateCode("A".to_string()));
}

#[test]
fn a_spec_assembly_that_names_no_criterion_is_refused() {
    let bad = json!({"assemblies": [{"code": "ANY", "layers": [layer("structure", "concrete", 100.0)]}]});
    assert_eq!(Spec::read(&bad.to_string()).expect_err("refused"), SpecProblem::NoCriteria("ANY".to_string()));
}

#[test]
fn an_assembly_with_no_structure_is_refused() {
    let bad = json!({"assemblies": [{"code": "SKIN", "exterior": true,
                                     "layers": [layer("finish", "plaster", 15.0)]}]});
    assert_eq!(Spec::read(&bad.to_string()).expect_err("refused"), SpecProblem::NoStructure("SKIN".to_string()));
}

#[test]
fn a_snapshot_naming_a_room_it_does_not_hold_is_refused() {
    let bad = json!({"rooms": [room(11, "Office 1", "office")],
                     "walls": [wall(1, "INT-120", 120.0, [Some(11), Some(99)])]});
    let e = Snapshot::read(&bad.to_string()).expect_err("refused");
    assert_eq!(e, SnapProblem::UnknownRoom { wall: 1, room: 99 });
    assert_eq!(e.code(), "unknown_room");
}

#[test]
fn a_wall_whose_sides_could_not_be_worked_out_is_a_question_and_stays_in_the_plan() {
    let s = snap(json!({
        "wall_types": ["INT-120"],
        "rooms": [room(11, "Office 1", "office")],
        "walls": [{"id": 8, "type_name": "INT-120", "thickness_mm": 120.0, "level": "L1",
                   "sides_known": false, "sides": [null, null]}]
    }));
    let p = plan(&spec(four_assemblies()), &s);
    let Entry::Question(q) = entry_of(&p, 8) else { panic!("asked, not dropped") };
    assert_eq!(q.reason, Reason::SidesUnknown);
    assert_eq!(p.totals.walls, 1, "the wall is in the plan");
    assert_eq!(p.totals.questions, 1);
    assert_eq!(p.walls_asked(Reason::SidesUnknown), vec![8], "and it is named");
}

#[test]
fn a_wall_of_unknown_sides_is_asked_about_before_one_of_no_rooms() {
    let s = snap(json!({
        "walls": [
            {"id": 9, "type_name": "INT-120", "thickness_mm": 120.0, "sides_known": false, "sides": [null, null]},
            {"id": 10, "type_name": "INT-120", "thickness_mm": 120.0, "sides": [null, null]}
        ]
    }));
    let p = plan(&spec(four_assemblies()), &s);
    let Entry::Question(unknown) = entry_of(&p, 9) else { panic!("asked") };
    let Entry::Question(none) = entry_of(&p, 10) else { panic!("asked") };
    assert_eq!(unknown.reason, Reason::SidesUnknown, "a wall we could not read is not a wall with no rooms");
    assert_eq!(none.reason, Reason::NoRooms);
}

#[test]
fn two_rooms_that_share_a_side_are_a_question_naming_both() {
    let s = snap(json!({
        "wall_types": ["EXT-300", "INT-120", "WET-120"],
        "rooms": [room(11, "Office 1", "office"), room(12, "Office 2", "office"), room(21, "Store", "store")],
        "walls": [
            {"id": 3001, "type_name": "INT-120", "thickness_mm": 120.0, "level": "L1",
             "sides": [null, null], "sides_disputed": [11, 21]},
            wall(3002, "INT-120", 120.0, [Some(11), Some(12)])
        ]
    }));
    let p = plan(&spec(four_assemblies()), &s);
    let Entry::Question(q) = entry_of(&p, 3001) else { panic!("a wall two rooms share is asked about, never assigned") };
    assert_eq!(q.reason, Reason::TwoRooms);
    let names: Vec<&str> = q.disputed.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, vec!["Office 1", "Store"], "the question says which two rooms, not only that it cannot choose");
    assert_eq!(p.totals.by_reason.get(&Reason::TwoRooms), Some(&1));
    assert_eq!(p.totals.assigned, 1, "the wall beside it is still assigned");
}
