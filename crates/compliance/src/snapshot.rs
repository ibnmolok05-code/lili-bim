//! The plain snapshot of a model, and the one function that turns it into what the check reads.
//!
//! The split is deliberate. Filling a snapshot from the app's own types is a thin layer that has to live where those
//! types are, and it needs the model crate, which could not be compiled on the machine this crate was written on.
//! Everything that decides *what a rule sees* is here instead: plain data, read from JSON, mapped in one function, and
//! tested. A thin layer that fills this struct wrongly is a bug the app can show; the mapping itself is proven here.
//!
//! A snapshot leaves out what the app computes at run time. A room's area and boundary are found from the walls around
//! it, and its clear height from its top level and limit offset; a snapshot that carried a number nobody computed would
//! make the check pass on an invented value. Left out, they come through as `None`, and the check reports the room as
//! unmeasured, which is not a pass.

use crate::engine::{Building, Door, Equipment, Obstacle, P2, Space, Stair};
use serde::Deserialize;

/// A model as the check sees it, in plain data.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Snapshot {
    /// The building's height above ground in metres, read from the model by the app. Left out: a rule that depends on
    /// it is not checkable, never silently out of scope.
    pub height_m: Option<f64>,
    /// The number of storeys above ground, read from the model.
    pub storeys: Option<u32>,
    pub rooms: Vec<RoomSnapshot>,
    pub doors: Vec<DoorSnapshot>,
    pub stairs: Vec<StairSnapshot>,
    pub equipment: Vec<EquipmentSnapshot>,
    pub obstacles: Vec<ObstacleSnapshot>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct RoomSnapshot {
    pub id: String,
    pub name: String,
    /// The level's name, which is what a result says.
    pub level: String,
    /// What the app computed for the room, or `None` when it has not computed one.
    pub area_m2: Option<f64>,
    /// Its clear height.
    pub height_mm: Option<f64>,
    /// The narrowest width of the room, for a corridor rule.
    pub width_mm: Option<f64>,
    /// Its boundary, for the egress distance. Empty: the point alone is used.
    pub boundary: Vec<[f64; 2]>,
    /// A point inside it.
    pub point: Option<[f64; 2]>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct DoorSnapshot {
    pub id: String,
    pub name: String,
    pub level: String,
    pub width_mm: Option<f64>,
    pub at: Option<[f64; 2]>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct StairSnapshot {
    pub id: String,
    pub name: String,
    pub riser_mm: Option<f64>,
    pub tread_mm: Option<f64>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct EquipmentSnapshot {
    pub id: String,
    pub name: String,
    pub facing: Option<[f64; 2]>,
    pub footprint: Vec<[f64; 2]>,
    pub z_min: f64,
    pub z_max: f64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ObstacleSnapshot {
    pub id: String,
    pub name: String,
    pub footprint: Vec<[f64; 2]>,
    /// A wall's centre line, with its half thickness.
    pub path: Option<Vec<[f64; 2]>>,
    pub half_thickness_mm: f64,
    pub z_min: f64,
    pub z_max: f64,
}

fn point(p: [f64; 2]) -> P2 {
    P2::new(p[0], p[1])
}

fn points(list: &[[f64; 2]]) -> Vec<P2> {
    list.iter().map(|p| point(*p)).collect()
}

impl Snapshot {
    pub fn from_json(json: &str) -> Result<Snapshot, String> {
        serde_json::from_str(json).map_err(|e| format!("the snapshot is not JSON this crate reads: {e}"))
    }

    /// The building the check runs over. A room whose area the snapshot does not hold is counted in `skipped_rooms`
    /// and given an area of zero, which every room rule skips and the engine reports: the room is not checked, and
    /// that is said out loud rather than passing.
    pub fn into_building(&self) -> Building {
        let mut skipped_rooms = 0;
        let spaces: Vec<Space> = self
            .rooms
            .iter()
            .map(|r| {
                let area = r.area_m2.filter(|a| *a > 0.0);
                if area.is_none() {
                    skipped_rooms += 1;
                }
                let mut boundary = points(&r.boundary);
                if boundary.is_empty() {
                    if let Some(p) = r.point {
                        boundary.push(point(p));
                    }
                }
                Space {
                    id: r.id.clone(),
                    name: r.name.clone(),
                    level: r.level.clone(),
                    area_m2: area.unwrap_or(0.0),
                    height_mm: r.height_mm,
                    width_mm: r.width_mm,
                    points: boundary,
                }
            })
            .collect();
        Building {
            spaces,
            doors: self
                .doors
                .iter()
                .map(|d| Door { id: d.id.clone(), name: d.name.clone(), level: d.level.clone(), width_mm: d.width_mm, at: d.at.map(point) })
                .collect(),
            stairs: self
                .stairs
                .iter()
                .map(|s| Stair { id: s.id.clone(), name: s.name.clone(), riser_mm: s.riser_mm, tread_mm: s.tread_mm })
                .collect(),
            equipment: self
                .equipment
                .iter()
                .map(|e| Equipment {
                    id: e.id.clone(),
                    name: e.name.clone(),
                    facing: e.facing.map(point),
                    footprint: points(&e.footprint),
                    z_min: e.z_min,
                    z_max: e.z_max,
                })
                .collect(),
            obstacles: self
                .obstacles
                .iter()
                .map(|o| Obstacle {
                    id: o.id.clone(),
                    name: o.name.clone(),
                    footprint: points(&o.footprint),
                    path: o.path.as_ref().map(|p| points(p)),
                    half_thickness_mm: o.half_thickness_mm,
                    z_min: o.z_min,
                    z_max: o.z_max,
                })
                .collect(),
            skipped_rooms,
            height_m: self.height_m,
            storeys: self.storeys,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{self, ArchFamily, RuleFamily, Severity, ViolationCode};
    use crate::rule::{Rule, types};

    /// Derived from `samples/arabic-rooms.bimc`, a real model in this repository: its four rooms, their names, their
    /// level and their point, and nothing the file does not hold. Not captured from the running app, and not edited.
    const REAL: &str = include_str!("../tests/fixtures/arabic-rooms.snapshot.json");

    fn approved(id: &str, ty: &str, threshold: f64) -> Rule {
        let mut r = Rule { id: id.into(), type_key: ty.into(), threshold, ..Rule::default() };
        r.approve();
        r
    }

    fn families() -> Vec<&'static dyn RuleFamily> {
        static ARCH: ArchFamily = ArchFamily { exit_words: Vec::new() };
        vec![&ARCH as &dyn RuleFamily]
    }

    #[test]
    fn a_real_models_snapshot_gives_four_rooms_and_nothing_it_does_not_hold() {
        let snap = Snapshot::from_json(REAL).expect("the fixture reads");
        assert_eq!(snap.rooms.len(), 4);
        assert_eq!(snap.doors.len(), 0, "the model has no doors, so the snapshot must not invent one");
        let b = snap.into_building();
        assert_eq!(b.spaces.len(), 4);
        assert_eq!(b.skipped_rooms, 4, "the file holds no room area: the app computes it from the walls");
        assert!(b.spaces.iter().all(|s| s.area_m2 == 0.0));
        let names: Vec<&str> = b.spaces.iter().map(|s| s.name.as_str()).collect();
        assert!(names.contains(&"غرفة المعيشة"), "{names:?}");
        assert!(b.spaces.iter().all(|s| s.level == "Level 1"), "every room of the model is on Level 1");
    }

    #[test]
    fn a_room_the_snapshot_has_no_area_for_is_not_checked_and_the_check_says_so() {
        let b = Snapshot::from_json(REAL).expect("the fixture reads").into_building();
        let res = engine::run(&b, &[approved("1", types::MIN_ROOM_AREA, 10.0)], &families());
        assert_eq!(res.error_count(), 0, "nothing was measured, so nothing failed: {:?}", res.violations);
        assert_eq!(res.not_checkable_count(), 1, "{:?}", res.violations);
        assert!(matches!(res.violations[0].code, ViolationCode::NoMatchingElements));
        assert!(!res.is_clean(), "a check that measured nothing is not clean");
    }

    #[test]
    fn a_constructed_snapshot_checks_rooms_doors_and_stairs() {
        // Constructed, not captured: the same shapes the app holds, with the values it computes filled in.
        let json = r#"{
          "rooms": [
            {"id": "r1", "name": "Living", "level": "Level 1", "area_m2": 18.0, "height_mm": 2700.0,
             "boundary": [[0,0],[4000,0],[4000,4500],[0,4500]], "point": [2000,2250]},
            {"id": "r2", "name": "Store", "level": "Level 1", "area_m2": 2.0, "height_mm": null,
             "boundary": [[4000,0],[5000,0],[5000,2000],[4000,2000]], "point": [4500,1000]}
          ],
          "doors": [
            {"id": "d1", "name": "Exit 1200", "level": "Level 1", "width_mm": 1200.0, "at": [4000,0]},
            {"id": "d2", "name": "Door 780", "level": "Level 1", "width_mm": 780.0, "at": [5000,1000]}
          ],
          "stairs": [{"id": "s1", "name": "Stair A", "riser_mm": 180.0, "tread_mm": 280.0}],
          "equipment": [{"id": "e1", "name": "Panel", "facing": [0,1],
                         "footprint": [[0,0],[600,0],[600,200],[0,200]], "z_min": 0, "z_max": 2000}],
          "obstacles": [{"id": "w1", "name": "Wall", "footprint": [[0,700],[600,700],[600,800],[0,800]],
                         "half_thickness_mm": 0, "z_min": 0, "z_max": 3000}]
        }"#;
        let b = Snapshot::from_json(json).expect("the snapshot reads").into_building();
        assert_eq!(b.skipped_rooms, 0);

        let res = engine::run(
            &b,
            &[
                approved("1", types::MIN_ROOM_AREA, 10.0),
                approved("2", types::MIN_CEILING_HEIGHT, 2400.0),
                approved("3", types::MIN_DOOR_WIDTH, 850.0),
                approved("4", types::MAX_STAIR_RISER, 175.0),
                approved("5", types::MIN_CLEARANCE, 800.0),
            ],
            &families(),
        );
        // The store is under 10 m², the stair riser is 180 > 175, the door is 780 < 850, the clearance is 500 < 800.
        assert_eq!(res.error_count(), 4, "{:?}", res.violations);
        // The store has no height, so the ceiling rule could not check it: one not-checkable, never a pass.
        assert_eq!(res.not_checkable_count(), 1, "{:?}", res.violations);
        assert!(res.violations.iter().any(|v| v.severity == Severity::NotCheckable && v.element_id == "r2"));
        assert!(!res.is_clean());
        // Measured: two rooms by area, one of them by height, two doors, one stair, one panel.
        assert_eq!(res.checked_total(), 7);
    }

    #[test]
    fn a_snapshot_that_is_not_json_is_an_error_and_not_an_empty_model() {
        assert!(Snapshot::from_json("{not json").is_err());
        let empty = Snapshot::from_json("{}").expect("an empty object is an empty snapshot");
        assert_eq!(empty.into_building().spaces.len(), 0);
    }

    #[test]
    fn a_height_condition_runs_only_when_the_snapshot_carries_the_height() {
        // The app reads the height from the model and puts it in the snapshot. Left out, a rule that depends on it is
        // not checkable; a height computed here instead would be a number nobody measured.
        let without = r#"{
          "doors": [{"id": "d1", "name": "Door 800", "level": "L1", "width_mm": 800.0, "at": [0,0]}]
        }"#;
        let with = r#"{
          "height_m": 30.0, "storeys": 8,
          "doors": [{"id": "d1", "name": "Door 800", "level": "L1", "width_mm": 800.0, "at": [0,0]}]
        }"#;
        let mut r = Rule {
            id: "HI-01".into(),
            type_key: types::MIN_DOOR_WIDTH.into(),
            threshold: 900.0,
            applies_when: "height_m > 22.86".into(),
            ..Rule::default()
        };
        r.approve();

        let missing = Snapshot::from_json(without).expect("reads").into_building();
        assert!(missing.height_m.is_none());
        let res = engine::run(&missing, std::slice::from_ref(&r), &families());
        assert_eq!(res.error_count(), 0);
        assert_eq!(res.not_checkable_count(), 1, "no height in the snapshot: not checkable, not out of scope");
        assert!(res.out_of_scope.is_empty());

        let carried = Snapshot::from_json(with).expect("reads").into_building();
        assert_eq!(carried.height_m, Some(30.0));
        let res = engine::run(&carried, std::slice::from_ref(&r), &families());
        assert_eq!(res.error_count(), 1, "the rule applies at 30 m: {:?}", res.violations);
        assert!(res.out_of_scope.is_empty());
    }
}
