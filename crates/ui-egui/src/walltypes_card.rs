//! The review card for a wall-type plan: every wall, the assembly it would take and the rooms that decided it, or the
//! question it raises instead of guessing.
//!
//! The card changes nothing. A person ticks the walls they agree with and the card hands back what they ticked; the app
//! gives those walls the type, one `modify` command each, and nothing else. There is no path from this file to a model.
//!
//! **Compiled on its own, never inside the app.** `bimcraft-core` cannot be built on the machine this was written on: its
//! `rustc` is killed with SIGKILL at about 1.8 GB. So this file is checked by a stand-alone harness that compiles it against
//! the real `egui` and the real `bimcraft-walltypes`, with the app's `lang` stubbed out (`NOTES.md` records it): it compiles,
//! clippy is clean under the repo's `-D warnings`, and it draws three real frames in a test. What has not happened is a build
//! inside `bimcraft-ui-egui`, and the card has never been seen on a screen. It follows the idioms of `filter.rs` and
//! `asset_manager.rs`.

use std::collections::BTreeSet;

use bimcraft_walltypes::{Card, Criterion, GroupKey, Plan, RoomRef, Row, WallId};
use egui::{Align, Button, CollapsingHeader, Grid, Layout, RichText, ScrollArea, Ui};

use crate::lang::{t, tf};

/// A document the crate would not read, drawn where a person chose the file: what happened, and what to hand over instead.
/// The app shows this from the dialog that opens a specification, so a person learns a PDF is not read yet from the place
/// they handed one over, not from a plan that never appeared.
pub fn refusal(ui: &mut Ui, problem: &bimcraft_walltypes::document::Problem) {
    ui.label(RichText::new(t("The specification was not read.")).strong());
    let advice = problem.advice();
    if !advice.is_empty() {
        ui.label(t(advice));
    }
    ui.label(RichText::new(problem.to_string()).weak());
}

/// What a person asks for from the card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Give these walls the assemblies the plan names, one command each, and nothing else.
    Apply(Vec<WallId>),
    /// Close the card and change nothing.
    Close,
}

/// The card's state between frames: the walls a person has ticked.
#[derive(Clone, Debug, Default)]
pub struct CardState {
    /// The walls ticked, by id.
    pub checked: BTreeSet<WallId>,
}

impl CardState {
    /// A card opened on a plan: the walls it would assign are ticked, since agreeing with the plan is the common case and
    /// unticking one wall is easier than ticking two hundred. Nothing is applied until a person presses Apply.
    pub fn opened(plan: &Plan) -> CardState {
        CardState { checked: Card::of(plan).assigned_walls().into_iter().collect() }
    }
}

/// The card, drawn. Returns what the person asked for, or none while they are still reading.
pub fn card(ui: &mut Ui, plan: &Plan, state: &mut CardState) -> Option<Request> {
    let card = Card::of(plan);
    let mut request = None;
    ui.heading(t("Wall types from the specification"));
    ui.label(tf(
        "{} walls: {} would be assigned, {} asked about",
        &[&card.summary.walls.to_string(), &card.summary.assigned.to_string(), &card.summary.questions.to_string()],
    ));
    ui.label(RichText::new(t("Nothing changes until you apply what you ticked.")).weak());
    ui.add_space(4.0);
    ScrollArea::vertical().max_height(460.0).auto_shrink([false, true]).show(ui, |ui| {
        for group in &card.groups {
            let heading = format!("{} ({})", group_label(group.key), group.count);
            CollapsingHeader::new(RichText::new(heading).strong())
                .id_salt(("walltypes", group.key.code()))
                .default_open(group.key == GroupKey::Assigned || group.count <= 20)
                .show(ui, |ui| {
                    Grid::new(("walltypes-rows", group.key.code())).num_columns(5).striped(true).show(ui, |ui| {
                        for row in &group.rows {
                            if group.key == GroupKey::Assigned {
                                let mut on = state.checked.contains(&row.wall);
                                if ui.checkbox(&mut on, "").changed() {
                                    if on {
                                        state.checked.insert(row.wall);
                                    } else {
                                        state.checked.remove(&row.wall);
                                    }
                                }
                            } else {
                                ui.label("");
                            }
                            ui.label(row.wall.to_string());
                            ui.label(row.level.as_str());
                            ui.label(change(row)).on_hover_text(why(row));
                            ui.label(rooms(row));
                            ui.end_row();
                        }
                    });
                });
        }
    });
    ui.add_space(6.0);
    let assigned = card.assigned_walls();
    let ticked = state.checked.len();
    ui.horizontal(|ui| {
        if ui.button(t("Tick all")).clicked() {
            state.checked.extend(assigned.iter().copied());
        }
        if ui.button(t("Untick all")).clicked() {
            state.checked.clear();
        }
        if ui.add_enabled(ticked > 0, Button::new(tf("Apply to {} walls", &[&ticked.to_string()]))).clicked() {
            let mut ids: Vec<WallId> = state.checked.iter().copied().collect();
            ids.sort_unstable();
            request = Some(Request::Apply(ids));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.button(t("Close")).clicked() {
                request = Some(Request::Close);
            }
        });
    });
    request
}

/// A group's heading, as a person reads it.
fn group_label(key: GroupKey) -> &'static str {
    match key {
        GroupKey::Assigned => t("Assign"),
        GroupKey::UnknownType => t("Type the project does not have"),
        GroupKey::SidesUnknown => t("Rooms on its sides unknown"),
        GroupKey::TwoRooms => t("Two rooms share a side"),
        GroupKey::NoRooms => t("No room on either side"),
        GroupKey::ThinExterior => t("Exterior wall thinner than the specification"),
        GroupKey::RatingMissing => t("No fire rating"),
        GroupKey::NoCandidate => t("No assembly fits"),
        GroupKey::Ambiguous => t("More than one assembly fits"),
    }
}

/// What a row would do with its wall: the type it is now and the assembly it would become, or the candidates of a question.
fn change(row: &Row) -> String {
    match (&row.current, &row.assembly) {
        (Some(now), Some(to)) if now != to => format!("{now} → {to}"),
        (Some(_), Some(to)) => to.clone(),
        (Some(now), None) if row.candidates.is_empty() => now.clone(),
        (Some(now), None) => format!("{now} ? {}", row.candidates.join(", ")),
        (None, Some(to)) => to.clone(),
        (None, None) => row.candidates.join(", "),
    }
}

/// The rooms on the wall's two sides, the evidence a person reads first; or, for a wall two rooms share a side of, those
/// two rooms: the mistake a person can then find and fix.
fn rooms(row: &Row) -> String {
    if !row.disputed.is_empty() {
        return row.disputed.iter().map(|r| room(Some(r))).collect::<Vec<_>>().join(" + ");
    }
    format!("{} | {}", room(row.left.as_ref()), room(row.right.as_ref()))
}

/// A room as a row shows it: its number and name, or the outside when there is none.
fn room(r: Option<&RoomRef>) -> String {
    match r {
        Some(r) if r.number.is_empty() => r.name.clone(),
        Some(r) => format!("{} {}", r.number, r.name),
        None => t("outside").to_string(),
    }
}

/// What decided the row, for the tooltip.
fn why(row: &Row) -> String {
    row.matched.iter().map(|c| criterion(*c)).collect::<Vec<_>>().join(" · ")
}

/// A criterion as a tooltip says it.
fn criterion(c: Criterion) -> &'static str {
    match c {
        Criterion::Exterior => t("Exterior"),
        Criterion::Interior => t("Interior"),
        Criterion::FireRating => t("Fire rating"),
        Criterion::Space => t("Space"),
        Criterion::Thickness => t("Thickness"),
    }
}
