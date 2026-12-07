//! The plan a person reviews: every wall, the assembly it would take and the evidence that decided it, or the question it
//! raises instead of guessing. Nothing here changes a model.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::snapshot::{RoomId, WallId};

/// What decided a wall's assembly.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Criterion {
    /// It is an exterior wall: a room on one side and none on the other.
    Exterior,
    /// It is an interior wall: a room on each side.
    Interior,
    /// Its fire rating is the assembly's.
    FireRating,
    /// A room around it is one of the spaces the assembly serves.
    Space,
    /// Its thickness is the assembly's, and that is what decided between assemblies the other criteria left equal.
    Thickness,
}

impl Criterion {
    /// The code the app renders.
    pub fn code(self) -> &'static str {
        match self {
            Criterion::Exterior => "exterior",
            Criterion::Interior => "interior",
            Criterion::FireRating => "fire_rating",
            Criterion::Space => "space",
            Criterion::Thickness => "thickness",
        }
    }
}

/// A room a wall has on a side, as the plan names it to the person reading.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoomRef {
    /// Its id in the model.
    pub id: RoomId,
    /// Its name.
    pub name: String,
    /// Its number.
    pub number: String,
    /// What it is used as.
    pub use_name: Option<String>,
}

/// The evidence that decided a wall's assembly.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Evidence {
    /// The room on its left side: for a wall of the model's, the exterior side.
    pub left: Option<RoomRef>,
    /// The room on its right side.
    pub right: Option<RoomRef>,
    /// What decided it, in the order the plan read them.
    pub matched: Vec<Criterion>,
}

/// A wall the plan would change to an assembly.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Assignment {
    /// The wall.
    pub wall: WallId,
    /// The assembly's code.
    pub assembly: String,
    /// The name of the type the wall is now, when it has one.
    pub current: Option<String>,
    /// The level it stands on, as the model names it.
    pub level: String,
    /// What decided it.
    pub evidence: Evidence,
}

/// Why the plan asks instead of picking.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// The wall's type is not one the project has.
    UnknownType,
    /// The app could not work out the rooms on the wall's sides, so nothing here says what the wall is. The wall is
    /// asked about, never dropped: a person sees every wall the model has.
    SidesUnknown,
    /// Two rooms share a side of the wall, so which one it serves is not this plan's to say. The question names both, in
    /// [`Question::disputed`]: a person can see the modelling mistake and fix it.
    TwoRooms,
    /// No room on either side, so nothing says what the wall is.
    NoRooms,
    /// An exterior wall thinner than the spec allows: the model may not be saying what it is.
    ThinExterior,
    /// The spec names a fire rating for an assembly that would fit, and the wall carries none.
    RatingMissing,
    /// No assembly fits the wall.
    NoCandidate,
    /// More than one assembly fits it equally.
    Ambiguous,
}

impl Reason {
    /// The code the app renders.
    pub fn code(self) -> &'static str {
        match self {
            Reason::UnknownType => "unknown_type",
            Reason::SidesUnknown => "sides_unknown",
            Reason::TwoRooms => "two_rooms",
            Reason::NoRooms => "no_rooms",
            Reason::ThinExterior => "thin_exterior",
            Reason::RatingMissing => "rating_missing",
            Reason::NoCandidate => "no_candidate",
            Reason::Ambiguous => "ambiguous",
        }
    }
}

/// A wall the plan asks about.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Question {
    /// The wall.
    pub wall: WallId,
    /// The level it stands on, as the model names it.
    pub level: String,
    /// Why.
    pub reason: Reason,
    /// The assemblies that would fit, when the question is which of them, or which the wall would take had it the
    /// thickness the spec asks.
    pub candidates: Vec<String>,
    /// The room on its left side, when the snapshot has one.
    pub left: Option<RoomRef>,
    /// The room on its right side, when the snapshot has one.
    pub right: Option<RoomRef>,
    /// The rooms that share a side of it, when that is the question: empty for every other reason.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disputed: Vec<RoomRef>,
}

/// What the plan would do with one wall.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Entry {
    /// Give it an assembly.
    Assign(Assignment),
    /// Ask about it.
    Question(Question),
}

/// What a plan holds, counted.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Totals {
    /// The walls in the plan.
    pub walls: usize,
    /// How many it would assign.
    pub assigned: usize,
    /// How many it asks about.
    pub questions: usize,
    /// The questions by reason.
    pub by_reason: BTreeMap<Reason, usize>,
}

/// Every wall of a snapshot, assigned or asked about, ordered by wall id.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    /// Its entries, one per wall, by wall id.
    pub entries: Vec<Entry>,
    /// What it holds, counted.
    pub totals: Totals,
}

impl Plan {
    /// The walls asked about for one reason, by id: how a person sees the thirteen thin exterior walls at once.
    pub fn walls_asked(&self, reason: Reason) -> Vec<WallId> {
        self.entries
            .iter()
            .filter_map(|e| match e {
                Entry::Question(q) if q.reason == reason => Some(q.wall),
                _ => None,
            })
            .collect()
    }

    /// The walls it would assign.
    pub fn assignments(&self) -> impl Iterator<Item = &Assignment> {
        self.entries.iter().filter_map(|e| match e {
            Entry::Assign(a) => Some(a),
            Entry::Question(_) => None,
        })
    }

    /// The walls it asks about.
    pub fn questions(&self) -> impl Iterator<Item = &Question> {
        self.entries.iter().filter_map(|e| match e {
            Entry::Question(q) => Some(q),
            Entry::Assign(_) => None,
        })
    }
}
