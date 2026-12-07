//! The room on each side of a wall, worked out from where the wall is and where the rooms are.
//!
//! A snapshot says which room is on each side of each wall. The app can read that from the model when the model keeps
//! room bounding; when it does not, this works it out: a room is on a side of a wall when the room's boundary has an edge
//! that lies along the wall, on that side, and overlaps it for more than the tolerance.
//!
//! It is deterministic and it refuses: a wall of no length, a ring of fewer than three points or of no area, and a side
//! that two rooms share are problems, not answers. Which side is left and which is right follows the wall's own direction,
//! from its first point to its second, and does not depend on the order the rings are given in or on the direction a ring
//! is written in.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::snapshot::{RoomId, WallId};

/// A point on the plan, in the project's units, mm.
pub type Point = [f64; 2];

/// A wall, as the two points it runs between.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segment {
    /// The wall.
    pub wall: WallId,
    /// Where it starts: its left side is on the left of the way from here to [`Segment::b`].
    pub a: Point,
    /// Where it ends.
    pub b: Point,
}

/// A room, as the ring its boundary runs round.
#[derive(Clone, Debug, PartialEq)]
pub struct Ring {
    /// The room.
    pub room: RoomId,
    /// Its boundary, in order, not repeating its first point.
    pub points: Vec<Point>,
}

/// The rooms on a wall's two sides, as the wall's own direction names them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sides {
    /// The room on the wall's left, from its first point to its second.
    pub left: Option<RoomId>,
    /// The room on its right.
    pub right: Option<RoomId>,
}

/// A plan this cannot read the sides of, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// A wall whose two points are the same, or nearer than the tolerance.
    DegenerateWall(WallId),
    /// A room whose ring has fewer than three points.
    ShortRing(RoomId),
    /// A room whose ring encloses no area.
    FlatRing(RoomId),
    /// A wall with two rooms on one side, which this cannot choose between.
    TwoRooms {
        /// The wall.
        wall: WallId,
        /// The rooms.
        rooms: Vec<RoomId>,
    },
}

impl Problem {
    /// The code the app renders.
    pub fn code(&self) -> &'static str {
        match self {
            Problem::DegenerateWall(_) => "degenerate_wall",
            Problem::ShortRing(_) => "short_ring",
            Problem::FlatRing(_) => "flat_ring",
            Problem::TwoRooms { .. } => "two_rooms",
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::DegenerateWall(w) => write!(f, "wall {w} has no length"),
            Problem::ShortRing(r) => write!(f, "room {r} has fewer than three points"),
            Problem::FlatRing(r) => write!(f, "room {r} encloses no area"),
            Problem::TwoRooms { wall, rooms } => {
                let rooms: Vec<String> = rooms.iter().map(|r| r.to_string()).collect();
                write!(f, "wall {wall} has rooms {} on one side", rooms.join(" and "))
            }
        }
    }
}

impl std::error::Error for Problem {}

/// The room on each side of every wall, in wall id order.
pub fn sides(walls: &[Segment], rings: &[Ring], tolerance_mm: f64) -> Result<BTreeMap<WallId, Sides>, Problem> {
    let mut rings_of: Vec<(RoomId, Vec<Point>, bool)> = Vec::with_capacity(rings.len());
    for ring in rings {
        if ring.points.len() < 3 {
            return Err(Problem::ShortRing(ring.room));
        }
        let area = area(&ring.points);
        if area.abs() <= tolerance_mm * tolerance_mm {
            return Err(Problem::FlatRing(ring.room));
        }
        rings_of.push((ring.room, ring.points.clone(), area > 0.0));
    }
    let mut out = BTreeMap::new();
    for wall in walls {
        let length = distance(wall.a, wall.b);
        if length <= tolerance_mm {
            return Err(Problem::DegenerateWall(wall.wall));
        }
        let d = [(wall.b[0] - wall.a[0]) / length, (wall.b[1] - wall.a[1]) / length];
        let left_normal = [-d[1], d[0]];
        let mut left: BTreeSet<RoomId> = BTreeSet::new();
        let mut right: BTreeSet<RoomId> = BTreeSet::new();
        for (room, points, counter_clockwise) in &rings_of {
            match touches(wall, d, length, points, tolerance_mm, *counter_clockwise, left_normal) {
                Some(true) => {
                    left.insert(*room);
                }
                Some(false) => {
                    right.insert(*room);
                }
                None => {}
            }
        }
        if left.len() > 1 || right.len() > 1 {
            let mut rooms: Vec<RoomId> = left.iter().chain(right.iter()).copied().collect();
            rooms.sort();
            rooms.dedup();
            return Err(Problem::TwoRooms { wall: wall.wall, rooms });
        }
        out.insert(wall.wall, Sides { left: left.iter().next().copied(), right: right.iter().next().copied() });
    }
    Ok(out)
}

/// Whether the ring lies along the wall on its left (`Some(true)`) or its right (`Some(false)`), or neither (`None`).
fn touches(
    wall: &Segment,
    d: [f64; 2],
    length: f64,
    points: &[Point],
    tolerance: f64,
    counter_clockwise: bool,
    left_normal: [f64; 2],
) -> Option<bool> {
    for index in 0..points.len() {
        let p = points[index];
        let q = points[(index + 1) % points.len()];
        if cross(d, [p[0] - wall.a[0], p[1] - wall.a[1]]).abs() > tolerance {
            continue;
        }
        if cross(d, [q[0] - wall.a[0], q[1] - wall.a[1]]).abs() > tolerance {
            continue;
        }
        let t_p = dot(d, [p[0] - wall.a[0], p[1] - wall.a[1]]);
        let t_q = dot(d, [q[0] - wall.a[0], q[1] - wall.a[1]]);
        let overlap = t_p.max(t_q).min(length) - t_p.min(t_q).max(0.0);
        if overlap <= tolerance {
            continue;
        }
        let edge = [q[0] - p[0], q[1] - p[1]];
        let edge_left = [-edge[1], edge[0]];
        let inside = if counter_clockwise { edge_left } else { [-edge_left[0], -edge_left[1]] };
        return Some(dot(inside, left_normal) > 0.0);
    }
    None
}

/// The signed area of a ring: positive written counter-clockwise.
fn area(points: &[Point]) -> f64 {
    let mut sum = 0.0;
    for index in 0..points.len() {
        let p = points[index];
        let q = points[(index + 1) % points.len()];
        sum += p[0] * q[1] - q[0] * p[1];
    }
    sum / 2.0
}

fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn distance(a: Point, b: Point) -> f64 {
    ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt()
}
