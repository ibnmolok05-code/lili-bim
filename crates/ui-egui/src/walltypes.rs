//! Manage > Wall Types: read a project specification, plan a type for every wall from the rooms on its sides, and give the
//! walls a person ticked the types the plan names, one command each, and nothing else. The decisions are
//! `bimcraft-walltypes`': this file hands it the project as a snapshot and runs what a person approved.
//!
//! **Written, never compiled.** `bimcraft-core` cannot be built on the machine this was written on: `rustc` is killed with
//! SIGKILL at about 1.8 GB, so `bimcraft-ui-egui` never builds there and this file has not been through a compiler. It
//! follows the idioms of `classification.rs` and `codes.rs` and the core's own signatures; `BUILD-WINDOWS.md` in
//! `crates/walltypes` says what to run to build it, and what to look at when it does.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use bimcraft_core::ids::Guid;
use bimcraft_core::model::{Element, Model};
use bimcraft_i18n::msg;
use bimcraft_walltypes::document::{self, Problem};
use bimcraft_walltypes::{Entry, Plan, Room as PlanRoom, RoomId, Snapshot, Spec, Wall as PlanWall, WallId, geometry, plan as make_plan};
use egui::{Context, Id as UiId, RichText};
use serde_json::json;

use crate::BimApp;
use crate::Status;
use crate::lang::{t, tf};
use crate::popup::{self, Modal};
use crate::walltypes_card::{self, CardState, Request};

/// How far a room's edge and a wall's line may be apart and still be one line, mm. A millimetre: the model's own
/// tolerance, and finer than any wall is drawn.
const SIDE_TOLERANCE_MM: f64 = 1.0;

/// What Manage > Wall Types holds while it is open: the specification it read, or why it read none.
pub(crate) struct WallTypes {
    /// The file the specification was read from, as the dialog names it.
    source: String,
    /// The plan, when a specification was read.
    planned: Option<Planned>,
    /// A specification that was not read, and why: shown where it was handed over.
    refused: Option<Problem>,
}

/// A specification read, the plan made from it, and what a person has ticked.
struct Planned {
    /// The specification, kept so the plan can be made again from the project as it is after an apply.
    spec: Spec,
    /// Every wall of the project, assigned or asked about.
    plan: Plan,
    /// The walls a person has ticked.
    card: CardState,
    /// What the app could not work out while it read the project: a level whose rooms have no boundary, a curved wall, a
    /// refusal from the geometry. Said in the dialog, so a question in the plan is not mistaken for a fact of the model.
    notes: Vec<String>,
    /// The assemblies the plan assigns that the project has no wall type for, by code, with how many walls take each.
    missing: BTreeMap<String, usize>,
}

impl BimApp {
    /// Manage > Wall Types: asks for the specification, and reads it when the dialog answers.
    pub(crate) fn open_walltypes(&mut self, ctx: &Context) {
        let dialog = rfd::AsyncFileDialog::new().add_filter(t("Specifications (Word, text, Markdown)"), &["docx", "txt", "md"]);
        self.ask_file(ctx, dialog, false, |app, path| app.read_walltypes(&path));
    }

    /// Reads a specification and plans the project's walls against it. A document that is not read opens the dialog on the
    /// refusal, not on a plan that never appeared: a person learns a PDF is not read yet from where they handed it over.
    fn read_walltypes(&mut self, path: &Path) {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string());
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                self.status = Status { text: e.to_string(), error: true };
                return;
            }
        };
        match document::spec(&bytes, &name) {
            Ok(spec) => {
                let planned = planned(&self.session.model, spec);
                self.walltypes = Some(WallTypes { source: name, planned: Some(planned), refused: None });
            }
            Err(refused) => self.walltypes = Some(WallTypes { source: name, planned: None, refused: Some(refused) }),
        }
    }

    /// Manage > Wall Types, drawn: the specification it read, the plan, and the walls a person ticks. Nothing changes until
    /// they press Apply, and then only the walls they ticked.
    pub(crate) fn walltypes_window(&mut self, ctx: &Context) {
        let Some(mut shown) = self.walltypes.take() else { return };
        let (mut close, mut apply) = (false, None);
        let r = Modal::new(UiId::new("wall-types"), t("Wall Types")).width(1000.0).min_height(480.0).show(ctx, |ui| {
            popup::body(ui, |ui| match (&shown.refused, &mut shown.planned) {
                (Some(refused), _) => walltypes_card::refusal(ui, refused),
                (None, Some(planned)) => {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(t("Specification")).strong());
                        ui.label(shown.source.as_str());
                        ui.label(RichText::new(tf("{} assemblies", &[&planned.spec.assemblies.len().to_string()])).weak());
                    });
                    match &planned.spec.fire_rating_parameter {
                        Some(parameter) => {
                            ui.label(RichText::new(tf("Fire rating from the wall parameter \"{}\"", &[parameter])).weak());
                        }
                        None => {
                            let said = msg!("The specification names no fire rating parameter, so a rated assembly is a question");
                            ui.label(RichText::new(t(said)).weak());
                        }
                    }
                    for note in &planned.notes {
                        ui.label(RichText::new(note.as_str()).weak());
                    }
                    if !planned.missing.is_empty() {
                        let codes: Vec<String> = planned.missing.keys().cloned().collect();
                        let said = tf(
                            "The project has no wall type for {} assemblies ({}): Edit Type makes them, then read the specification again",
                            &[&codes.len().to_string(), &codes.join(", ")],
                        );
                        ui.label(RichText::new(said).strong());
                    }
                    if let Some(request) = walltypes_card::card(ui, &planned.plan, &mut planned.card) {
                        match request {
                            Request::Apply(walls) => apply = Some(walls),
                            Request::Close => close = true,
                        }
                    }
                }
                (None, None) => {}
            });
        });
        let shut = close || r.should_close();
        self.walltypes = Some(shown);
        if let Some(walls) = apply {
            self.apply_walltypes(walls);
            // The plan is made again from the project as it now is, so what the dialog shows is what is left to decide.
            self.replan_walltypes();
        } else if shut {
            self.walltypes = None;
        }
    }

    /// Gives the walls a person ticked the assemblies the plan named: one `modify` command each, and nothing else. A wall
    /// that has left the project, or whose assembly the project has no type for, is not touched, and both are said.
    fn apply_walltypes(&mut self, walls: Vec<WallId>) {
        let Some(planned) = self.walltypes.as_ref().and_then(|w| w.planned.as_ref()) else { return };
        let mut assembly: BTreeMap<WallId, String> = BTreeMap::new();
        for entry in &planned.plan.entries {
            if let Entry::Assign(a) = entry {
                assembly.insert(a.wall, a.assembly.clone());
            }
        }
        let model = self.session.model.clone();
        let (mut given, mut gone) = (0usize, 0usize);
        let mut missing: BTreeSet<String> = BTreeSet::new();
        for wall in walls {
            // The wall must still be the wall the plan named: a project can change under a plan.
            if !matches!(model.elements.get(wall), Some(Element::Wall(_))) {
                gone += 1;
                continue;
            }
            let Some(code) = assembly.get(&wall) else { continue };
            if !model.types.wall.contains_key(code) {
                missing.insert(code.clone());
                continue;
            }
            if self.run("modify", json!({"ids": [wall], "type": code})).is_some() {
                given += 1;
            }
        }
        let mut said = tf("{} walls given the type the plan names", &[&given.to_string()]);
        if gone > 0 {
            said.push_str(&format!("; {}", tf("{} are no longer walls of the project", &[&gone.to_string()])));
        }
        if !missing.is_empty() {
            let codes: Vec<String> = missing.iter().cloned().collect();
            said.push_str(&format!("; {}", tf("the project has no type for {}", &[&codes.join(", ")])));
        }
        self.status = Status { text: said, error: gone > 0 || !missing.is_empty() };
    }

    /// The plan again, from the project as it is now, keeping the dialog and the walls already ticked aside.
    fn replan_walltypes(&mut self) {
        let Some(spec) = self.walltypes.as_ref().and_then(|w| w.planned.as_ref()).map(|p| p.spec.clone()) else { return };
        let planned = planned(&self.session.model, spec);
        if let Some(w) = self.walltypes.as_mut() {
            w.planned = Some(planned);
        }
    }
}

/// A specification planned against a project: the snapshot read, the plan made, and what was missing on both sides.
fn planned(model: &Model, spec: Spec) -> Planned {
    let (snapshot, notes) = snapshot_of(model, &spec);
    let plan = make_plan(&spec, &snapshot);
    let missing = missing_types(model, &plan);
    let card = CardState::opened(&plan);
    Planned { spec, plan, card, notes, missing }
}

/// The assemblies the plan assigns that the project has no wall type for, by code, with how many walls take each. A wall
/// given an assembly the project cannot make would be a command that fails one wall at a time, so they are counted here,
/// before a person ticks anything.
fn missing_types(model: &Model, plan: &Plan) -> BTreeMap<String, usize> {
    let mut missing = BTreeMap::new();
    for entry in &plan.entries {
        if let Entry::Assign(a) = entry
            && !model.types.wall.contains_key(&a.assembly)
        {
            *missing.entry(a.assembly.clone()).or_insert(0) += 1;
        }
    }
    missing
}

/// The project as the plan reads it: every wall, every room, and the project's wall types.
///
/// The sides are worked out a level at a time, because [`geometry::sides`] compares one flat plan and a project is not
/// flat: a room on the level below would otherwise be the side of a wall on this one. A wall is handed as the model's own
/// centre line, so a curved wall arrives as its chords and the crate gathers their rooms into one wall's sides.
///
/// A room with no boundary stops nothing by itself: its ring is left out, and only the walls whose side could have been
/// that room (`geometry::could_change`) get `sides_known: false`. A wall with a room on both sides is known whatever the
/// missing rooms are. A geometry the crate refuses leaves its level's walls with `sides_known: false`. Either way the plan
/// asks about them instead of guessing, and no wall is dropped from it.
fn snapshot_of(model: &Model, spec: &Spec) -> (Snapshot, Vec<String>) {
    let mut notes = Vec::new();
    let mut rooms = Vec::new();
    let mut rings: BTreeMap<Guid, Vec<geometry::Ring>> = BTreeMap::new();
    // The rooms with no boundary to read: no region at all, or a ring the geometry cannot use.
    let mut unbounded: BTreeMap<Guid, Vec<RoomId>> = BTreeMap::new();
    for (id, element) in model.elements.iter() {
        let Element::Room(room) = element else { continue };
        let named = room.type_name.trim();
        let use_name = (!named.is_empty()).then(|| named.to_lowercase());
        rooms.push(PlanRoom { id, name: room.name.clone(), number: room.number.clone(), level: level_name(model, room.level), use_name });
        match model.room_region(room) {
            Some(region) if region.outer.len() >= 3 => {
                let points = region.outer.iter().map(|p| [p.0, p.1]).collect();
                rings.entry(room.level).or_default().push(geometry::Ring { room: id, points });
            }
            _ => unbounded.entry(room.level).or_default().push(id),
        }
    }

    let mut walls = Vec::new();
    let mut segments: BTreeMap<Guid, Vec<geometry::Segment>> = BTreeMap::new();
    let mut level_of: BTreeMap<WallId, Guid> = BTreeMap::new();
    let mut curved: BTreeMap<Guid, usize> = BTreeMap::new();
    for (id, element) in model.elements.iter() {
        let Element::Wall(wall) = element else { continue };
        level_of.insert(id, wall.level);
        let mut read = PlanWall {
            id,
            type_name: wall.type_name.clone(),
            thickness_mm: model.thickness(wall),
            level: level_name(model, wall.level),
            room_bounding: wall.room_bounding,
            fire_rating: rating(wall, spec),
            sides_known: true,
            sides: [None, None],
            sides_disputed: Vec::new(),
        };
        // The model's own centre line: a straight wall is its two ends, and a curved one is the chords the model itself
        // draws it with, so no chord of this is invented here.
        let path = bimcraft_core::walls::centre_line(model, id);
        if path.len() < 2 {
            read.sides_known = false;
        } else {
            for pair in path.windows(2) {
                let segment = geometry::Segment { wall: id, a: [pair[0].0, pair[0].1], b: [pair[1].0, pair[1].1] };
                segments.entry(wall.level).or_default().push(segment);
            }
            if wall.arc != 0.0 {
                *curved.entry(wall.level).or_default() += 1;
            }
        }
        walls.push(read);
    }

    let index: BTreeMap<WallId, usize> = walls.iter().enumerate().map(|(i, w)| (w.id, i)).collect();
    for (level, segs) in &segments {
        let empty = Vec::new();
        let rings_here = rings.get(level).unwrap_or(&empty);
        // The rooms on this level whose boundary cannot be read: no region at all, a ring too short, or one enclosing
        // nothing. They are left out of the rings, and the walls their missing side could belong to are asked about.
        let mut missing: Vec<RoomId> = unbounded.get(level).cloned().unwrap_or_default();
        missing.extend(geometry::unreadable_rings(rings_here, SIDE_TOLERANCE_MM));
        let readable: Vec<geometry::Ring> = rings_here.iter().filter(|r| !missing.contains(&r.room)).cloned().collect();
        match geometry::read(segs, &readable, SIDE_TOLERANCE_MM) {
            Ok(read) => {
                for (id, side) in &read.sides {
                    if let Some(i) = index.get(id) {
                        walls[*i].sides = [side.left, side.right];
                    }
                }
                // Two rooms on one side of a wall: the plan asks about it and names both, so a person can see the mistake.
                for (id, rooms) in &read.disputed {
                    if let Some(i) = index.get(id) {
                        walls[*i].sides_known = false;
                        walls[*i].sides = [None, None];
                        walls[*i].sides_disputed = rooms.clone();
                    }
                }
                if !missing.is_empty() {
                    notes.push(tf(
                        "{} rooms on {} have no boundary to read, so the walls whose side could be one of them are asked about",
                        &[&missing.len().to_string(), &level_name(model, *level)],
                    ));
                    for wall in geometry::could_change(&read.sides) {
                        if let Some(i) = index.get(&wall) {
                            walls[*i].sides_known = false;
                            walls[*i].sides = [None, None];
                        }
                    }
                }
            }
            Err(problem) => {
                notes.push(tf(
                    "The sides of the walls on {} could not be worked out ({}): {}",
                    &[&level_name(model, *level), problem.code(), &problem.to_string()],
                ));
                forget_sides(&mut walls, &index, &level_of, *level);
            }
        }
    }
    for (level, count) in &curved {
        notes.push(tf(
            "{} curved walls on {}: read as the chords the model draws them with",
            &[&count.to_string(), &level_name(model, *level)],
        ));
    }

    let snapshot = Snapshot { walls, rooms, wall_types: model.types.wall.keys().cloned().collect() };
    (snapshot, notes)
}

/// Every wall on one level has sides the app could not work out: `sides_known: false`, no room either side. The wall stays
/// in the snapshot, so the plan asks about it rather than dropping it.
fn forget_sides(walls: &mut [PlanWall], index: &BTreeMap<WallId, usize>, level_of: &BTreeMap<WallId, Guid>, level: Guid) {
    for (id, at) in level_of {
        if *at != level {
            continue;
        }
        if let Some(i) = index.get(id) {
            walls[*i].sides_known = false;
            walls[*i].sides = [None, None];
        }
    }
}

/// A wall's fire rating: the value of the parameter the specification names, as text, or none when the project keeps no
/// such parameter or the wall has no value for it. The model has no fire-rating field, and this reads no other one.
fn rating(wall: &bimcraft_core::model::Wall, spec: &Spec) -> Option<String> {
    let key = spec.fire_rating_parameter.as_ref()?;
    match wall.params.get(key)? {
        serde_json::Value::String(s) if !s.trim().is_empty() => Some(s.clone()),
        serde_json::Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// A level's name, or empty when the model has no such level.
fn level_name(model: &Model, level: Guid) -> String {
    model.level(level).map(|l| l.name.clone()).unwrap_or_default()
}
