//! A snapshot of what a model holds that a plan is made from: its walls, the rooms around them, and the types it has.
//!
//! The snapshot is plain data, so this crate needs nothing of the core, and a plan can be made of a file, a test or a
//! project read elsewhere. What fills it is the app's work: for each wall, the room on each side. A snapshot naming a room
//! it does not hold, or two walls or rooms of one id, is refused rather than half used.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

/// The most walls a snapshot may hold.
pub const MAX_WALLS: usize = 200_000;
/// The most rooms a snapshot may hold.
pub const MAX_ROOMS: usize = 200_000;
/// The thickest wall a snapshot may hold, mm.
pub const MAX_THICKNESS_MM: f64 = 10_000.0;
/// The longest name, number or level a snapshot may hold, in characters.
pub const MAX_TEXT: usize = 256;

/// A wall's id in the model it came from.
pub type WallId = u64;
/// A room's id in the model it came from.
pub type RoomId = u64;

/// One wall, as the plan needs it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wall {
    /// Its id in the model.
    pub id: WallId,
    /// The name of the type it is now.
    #[serde(default)]
    pub type_name: String,
    /// Its thickness as the model has it, mm.
    pub thickness_mm: f64,
    /// The level it stands on, as the model names it.
    #[serde(default)]
    pub level: String,
    /// Whether it bounds rooms: off, no room is on either side of it and it is not a partition.
    #[serde(default = "yes")]
    pub room_bounding: bool,
    /// Its fire rating, read from the spec's parameter when the project keeps one.
    #[serde(default)]
    pub fire_rating: Option<String>,
    /// Whether `sides` says what the app knows, or is empty because the app could not work the sides out. `false`, the
    /// plan asks about the wall (`sides_unknown`) and never drops it.
    #[serde(default = "yes")]
    pub sides_known: bool,
    /// The room on each side, `[left, right]`. A wall's left is its exterior side, as the model's own walls have it.
    /// `None` is no room: the outside, or a space no room was placed in.
    #[serde(default)]
    pub sides: [Option<RoomId>; 2],
    /// The rooms on one side of it, when the app could not choose between them: two rooms that share the wall, which is
    /// usually a modelling mistake. The plan asks about the wall and names them (`two_rooms`); it does not pick one and does
    /// not drop the wall. Empty, the wall's sides are the ones `sides` names.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sides_disputed: Vec<RoomId>,
}

/// One room, as the plan needs it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Room {
    /// Its id in the model.
    pub id: RoomId,
    /// Its name.
    #[serde(default)]
    pub name: String,
    /// Its number.
    #[serde(default)]
    pub number: String,
    /// The level it is on, as the model names it.
    #[serde(default)]
    pub level: String,
    /// What the room is used as, as the model names it ("bathroom", "corridor"): the spec's spaces are matched to this.
    #[serde(default)]
    pub use_name: Option<String>,
}

/// What a model holds that a plan is made from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    /// Its walls.
    pub walls: Vec<Wall>,
    /// Its rooms.
    #[serde(default)]
    pub rooms: Vec<Room>,
    /// The names of the wall types the project has: a wall of any other is a question. Empty, the project's types are
    /// not known and no wall is questioned for its type.
    #[serde(default)]
    pub wall_types: Vec<String>,
}

impl Snapshot {
    /// A snapshot read from JSON, refused when it does not hold together.
    pub fn read(json: &str) -> Result<Snapshot, Problem> {
        let snap: Snapshot = serde_json::from_str(json).map_err(|e| Problem::Unreadable(e.to_string()))?;
        snap.check()?;
        Ok(snap)
    }

    /// What is wrong with the snapshot, if anything.
    pub fn check(&self) -> Result<(), Problem> {
        if self.walls.len() > MAX_WALLS {
            return Err(Problem::TooManyWalls(self.walls.len()));
        }
        if self.rooms.len() > MAX_ROOMS {
            return Err(Problem::TooManyRooms(self.rooms.len()));
        }
        let mut rooms: BTreeSet<RoomId> = BTreeSet::new();
        for r in &self.rooms {
            if !rooms.insert(r.id) {
                return Err(Problem::DuplicateRoom(r.id));
            }
            for s in [&r.name, &r.number, &r.level] {
                text(s)?;
            }
            if let Some(u) = &r.use_name {
                text(u)?;
            }
        }
        let mut walls: BTreeSet<WallId> = BTreeSet::new();
        for w in &self.walls {
            if !walls.insert(w.id) {
                return Err(Problem::DuplicateWall(w.id));
            }
            text(&w.type_name)?;
            text(&w.level)?;
            if !w.thickness_mm.is_finite() || !(0.0..=MAX_THICKNESS_MM).contains(&w.thickness_mm) {
                return Err(Problem::NotFinite(w.id));
            }
            if let Some(r) = &w.fire_rating {
                text(r)?;
            }
            for side in w.sides.iter().flatten() {
                if !rooms.contains(side) {
                    return Err(Problem::UnknownRoom { wall: w.id, room: *side });
                }
            }
            let mut disputed: BTreeSet<RoomId> = BTreeSet::new();
            for room in &w.sides_disputed {
                if !rooms.contains(room) || !disputed.insert(*room) {
                    return Err(Problem::UnknownRoom { wall: w.id, room: *room });
                }
            }
        }
        for t in &self.wall_types {
            text(t)?;
        }
        Ok(())
    }

    /// The room of an id, when it is one of the snapshot's.
    pub fn room(&self, id: RoomId) -> Option<&Room> {
        self.rooms.iter().find(|r| r.id == id)
    }

    /// Whether the project has a wall type of this name; `None` when the snapshot does not say what types it has.
    pub fn has_type(&self, name: &str) -> Option<bool> {
        if self.wall_types.is_empty() {
            return None;
        }
        Some(self.wall_types.iter().any(|t| t == name))
    }
}

/// A snapshot this crate refuses, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The text is not a snapshot: a key it does not know, a missing one, a value of the wrong kind.
    Unreadable(String),
    /// More walls than a snapshot may hold.
    TooManyWalls(usize),
    /// More rooms than a snapshot may hold.
    TooManyRooms(usize),
    /// Two walls of one id.
    DuplicateWall(WallId),
    /// Two rooms of one id.
    DuplicateRoom(RoomId),
    /// A wall with a room on a side that the snapshot does not hold.
    UnknownRoom {
        /// The wall.
        wall: WallId,
        /// The room it names.
        room: RoomId,
    },
    /// A wall's thickness that is not a finite number in range.
    NotFinite(WallId),
    /// A name, a number or a level past [`MAX_TEXT`].
    LongText(String),
}

impl Problem {
    /// The code the app renders.
    pub fn code(&self) -> &'static str {
        match self {
            Problem::Unreadable(_) => "unreadable",
            Problem::TooManyWalls(_) => "too_many_walls",
            Problem::TooManyRooms(_) => "too_many_rooms",
            Problem::DuplicateWall(_) => "duplicate_wall",
            Problem::DuplicateRoom(_) => "duplicate_room",
            Problem::UnknownRoom { .. } => "unknown_room",
            Problem::NotFinite(_) => "not_finite",
            Problem::LongText(_) => "long_text",
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::Unreadable(e) => write!(f, "the snapshot is not one: {e}"),
            Problem::TooManyWalls(n) => write!(f, "{n} walls; a snapshot holds up to {MAX_WALLS}"),
            Problem::TooManyRooms(n) => write!(f, "{n} rooms; a snapshot holds up to {MAX_ROOMS}"),
            Problem::DuplicateWall(id) => write!(f, "two walls have the id {id}"),
            Problem::DuplicateRoom(id) => write!(f, "two rooms have the id {id}"),
            Problem::UnknownRoom { wall, room } => {
                write!(f, "wall {wall} has room {room} on a side, and the snapshot holds no such room")
            }
            Problem::NotFinite(id) => write!(f, "wall {id}'s thickness is not a number from 0 to {MAX_THICKNESS_MM}"),
            Problem::LongText(s) => write!(f, "`{s}` is longer than {MAX_TEXT} characters"),
        }
    }
}

impl std::error::Error for Problem {}

fn yes() -> bool {
    true
}

fn text(s: &str) -> Result<(), Problem> {
    if s.chars().count() > MAX_TEXT {
        return Err(Problem::LongText(s.to_string()));
    }
    Ok(())
}
