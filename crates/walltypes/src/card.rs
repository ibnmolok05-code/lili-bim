//! The review card: the plan cut into the one thing a person reads before anything changes.
//!
//! The card is a view of a plan, and nothing else: it groups the walls the plan assigns and the walls it asks about, one
//! group per reason, in the order the plan read them, and each row keeps the evidence a person needs to agree or disagree.
//! It holds no model, no selection and no way to change anything; the window that draws it asks the person what to do.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::plan::{Criterion, Entry, Plan, Reason, RoomRef};
use crate::snapshot::WallId;

/// What a group of rows is: the walls the plan assigns, or the walls it asks about for one reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupKey {
    /// The walls it would assign, with the evidence.
    Assigned,
    /// The walls whose type the project lacks.
    UnknownType,
    /// The walls whose sides could not be worked out.
    SidesUnknown,
    /// The walls with two rooms on one side.
    TwoRooms,
    /// The walls with no room on either side.
    NoRooms,
    /// The exterior walls thinner than the spec allows.
    ThinExterior,
    /// The walls the spec rates and which carry no rating.
    RatingMissing,
    /// The walls no assembly fits.
    NoCandidate,
    /// The walls more than one assembly fits equally.
    Ambiguous,
}

impl GroupKey {
    /// Every key, in the order the card shows them: the assignments first, then the questions in the order the plan
    /// asks them.
    pub const ORDER: [GroupKey; 9] = [
        GroupKey::Assigned,
        GroupKey::UnknownType,
        GroupKey::SidesUnknown,
        GroupKey::TwoRooms,
        GroupKey::NoRooms,
        GroupKey::ThinExterior,
        GroupKey::RatingMissing,
        GroupKey::NoCandidate,
        GroupKey::Ambiguous,
    ];

    /// The code the app renders.
    pub fn code(self) -> &'static str {
        match self {
            GroupKey::Assigned => "assigned",
            GroupKey::UnknownType => Reason::UnknownType.code(),
            GroupKey::SidesUnknown => Reason::SidesUnknown.code(),
            GroupKey::TwoRooms => Reason::TwoRooms.code(),
            GroupKey::NoRooms => Reason::NoRooms.code(),
            GroupKey::ThinExterior => Reason::ThinExterior.code(),
            GroupKey::RatingMissing => Reason::RatingMissing.code(),
            GroupKey::NoCandidate => Reason::NoCandidate.code(),
            GroupKey::Ambiguous => Reason::Ambiguous.code(),
        }
    }

    /// The question this group asks, or none for the assignments.
    pub fn reason(self) -> Option<Reason> {
        match self {
            GroupKey::Assigned => None,
            GroupKey::UnknownType => Some(Reason::UnknownType),
            GroupKey::SidesUnknown => Some(Reason::SidesUnknown),
            GroupKey::TwoRooms => Some(Reason::TwoRooms),
            GroupKey::NoRooms => Some(Reason::NoRooms),
            GroupKey::ThinExterior => Some(Reason::ThinExterior),
            GroupKey::RatingMissing => Some(Reason::RatingMissing),
            GroupKey::NoCandidate => Some(Reason::NoCandidate),
            GroupKey::Ambiguous => Some(Reason::Ambiguous),
        }
    }
}

/// What the card says at the top, counted.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    /// The walls in the plan.
    pub walls: usize,
    /// How many it would assign.
    pub assigned: usize,
    /// How many it asks about.
    pub questions: usize,
}

/// One wall on the card: what it is now, what the plan would make it, and why.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Row {
    /// The wall.
    pub wall: WallId,
    /// The level it stands on.
    pub level: String,
    /// The name of the type it is now.
    pub current: Option<String>,
    /// The assembly the plan would give it, when it would give one.
    pub assembly: Option<String>,
    /// The assemblies that fit, when the question is which of them.
    pub candidates: Vec<String>,
    /// The room on its left side: for a wall of the model's, the exterior side.
    pub left: Option<RoomRef>,
    /// The room on its right side.
    pub right: Option<RoomRef>,
    /// The rooms that share a side of it, when that is the question: empty for every other row.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disputed: Vec<RoomRef>,
    /// What decided it, for a wall the plan assigns.
    pub matched: Vec<Criterion>,
}

/// A group of rows under one heading.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Group {
    /// What the group is.
    pub key: GroupKey,
    /// How many walls it holds: the number a person reads before opening it.
    pub count: usize,
    /// Its walls, by wall id.
    pub rows: Vec<Row>,
}

/// A plan as one card: what it says at the top, and its walls grouped.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Card {
    /// The counts at the top.
    pub summary: Summary,
    /// Its groups, empty ones left out, in [`GroupKey::ORDER`].
    pub groups: Vec<Group>,
}

impl Card {
    /// The card of a plan: every wall of it, grouped, in the plan's order.
    pub fn of(plan: &Plan) -> Card {
        let mut by: BTreeMap<GroupKey, Vec<Row>> = BTreeMap::new();
        for e in &plan.entries {
            match e {
                Entry::Assign(a) => {
                    by.entry(GroupKey::Assigned).or_default().push(Row {
                        wall: a.wall,
                        level: a.level.clone(),
                        current: a.current.clone(),
                        assembly: Some(a.assembly.clone()),
                        candidates: Vec::new(),
                        left: a.evidence.left.clone(),
                        right: a.evidence.right.clone(),
                        disputed: Vec::new(),
                        matched: a.evidence.matched.clone(),
                    });
                }
                Entry::Question(q) => {
                    let key = key_of(q.reason);
                    by.entry(key).or_default().push(Row {
                        wall: q.wall,
                        level: q.level.clone(),
                        current: None,
                        assembly: None,
                        candidates: q.candidates.clone(),
                        left: q.left.clone(),
                        right: q.right.clone(),
                        disputed: q.disputed.clone(),
                        matched: Vec::new(),
                    });
                }
            }
        }
        let groups =
            GroupKey::ORDER.into_iter().filter_map(|key| by.remove(&key).map(|rows| Group { key, count: rows.len(), rows })).collect();
        Card { summary: Summary { walls: plan.totals.walls, assigned: plan.totals.assigned, questions: plan.totals.questions }, groups }
    }

    /// The group of one key, when the card has it.
    pub fn group(&self, key: GroupKey) -> Option<&Group> {
        self.groups.iter().find(|g| g.key == key)
    }

    /// The walls the card would assign, by id: what a person starts from when they agree with the plan.
    pub fn assigned_walls(&self) -> Vec<WallId> {
        self.group(GroupKey::Assigned).map(|g| g.rows.iter().map(|r| r.wall).collect()).unwrap_or_default()
    }
}

/// The group a question's reason belongs to.
fn key_of(reason: Reason) -> GroupKey {
    match reason {
        Reason::UnknownType => GroupKey::UnknownType,
        Reason::SidesUnknown => GroupKey::SidesUnknown,
        Reason::TwoRooms => GroupKey::TwoRooms,
        Reason::NoRooms => GroupKey::NoRooms,
        Reason::ThinExterior => GroupKey::ThinExterior,
        Reason::RatingMissing => GroupKey::RatingMissing,
        Reason::NoCandidate => GroupKey::NoCandidate,
        Reason::Ambiguous => GroupKey::Ambiguous,
    }
}
