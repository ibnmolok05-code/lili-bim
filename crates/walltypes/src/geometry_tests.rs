//! The geometry's tests: which room is on which side, and what it refuses to decide.

use crate::geometry::{Problem, Ring, Segment, Sides, sides};

const TOL: f64 = 1.0;

/// The wall every test but the degenerate one runs along: from (0,0) up to (0,1000), so its left is towards -x.
fn wall() -> Segment {
    Segment { wall: 7, a: [0.0, 0.0], b: [0.0, 1000.0] }
}

/// A room on the wall's left: x from -500 to 0.
fn left_room(room: u64) -> Ring {
    Ring { room, points: vec![[-500.0, 0.0], [0.0, 0.0], [0.0, 1000.0], [-500.0, 1000.0]] }
}

/// A room on the wall's right: x from 0 to 500.
fn right_room(room: u64) -> Ring {
    Ring { room, points: vec![[0.0, 0.0], [500.0, 0.0], [500.0, 1000.0], [0.0, 1000.0]] }
}

fn sides_of(rings: &[Ring]) -> Sides {
    let all = sides(&[wall()], rings, TOL).expect("a plan this reads");
    *all.get(&7).expect("a side for the wall")
}

#[test]
fn a_wall_between_two_rooms_has_one_on_each_side() {
    assert_eq!(sides_of(&[left_room(11), right_room(12)]), Sides { left: Some(11), right: Some(12) });
}

#[test]
fn an_exterior_wall_has_a_room_on_one_side_only() {
    assert_eq!(sides_of(&[right_room(12)]), Sides { left: None, right: Some(12) });
    assert_eq!(sides_of(&[]), Sides { left: None, right: None });
}

#[test]
fn the_direction_a_ring_is_written_in_does_not_change_its_side() {
    let mut room = left_room(11);
    room.points.reverse();
    assert_eq!(sides_of(&[room]).left, Some(11), "the same room, written the other way round");
}

#[test]
fn the_order_the_rings_come_in_does_not_change_the_answer() {
    assert_eq!(sides_of(&[left_room(11), right_room(12)]), sides_of(&[right_room(12), left_room(11)]));
}

#[test]
fn a_room_that_only_touches_a_corner_is_on_neither_side() {
    let corner = Ring { room: 13, points: vec![[0.0, 1000.0], [500.0, 1000.0], [500.0, 1500.0], [0.0, 1500.0]] };
    assert_eq!(sides_of(&[corner]), Sides { left: None, right: None }, "a shared corner is not a shared wall");
}

#[test]
fn two_rooms_on_one_side_are_refused() {
    let lower = Ring { room: 21, points: vec![[-500.0, 0.0], [0.0, 0.0], [0.0, 500.0], [-500.0, 500.0]] };
    let upper = Ring { room: 22, points: vec![[-500.0, 500.0], [0.0, 500.0], [0.0, 1000.0], [-500.0, 1000.0]] };
    assert_eq!(
        sides(&[wall()], &[lower, upper], TOL),
        Err(Problem::TwoRooms { wall: 7, rooms: vec![21, 22] }),
        "this does not choose between them"
    );
}

#[test]
fn a_wall_of_no_length_is_refused() {
    let point = Segment { wall: 9, a: [100.0, 100.0], b: [100.0, 100.0] };
    assert_eq!(sides(&[point], &[], TOL), Err(Problem::DegenerateWall(9)));
}

#[test]
fn a_ring_of_two_points_is_refused() {
    let line = Ring { room: 31, points: vec![[0.0, 0.0], [10.0, 0.0]] };
    assert_eq!(sides(&[wall()], &[line], TOL), Err(Problem::ShortRing(31)));
}

#[test]
fn a_ring_that_encloses_nothing_is_refused() {
    let flat = Ring { room: 32, points: vec![[0.0, 0.0], [10.0, 0.0], [20.0, 0.0]] };
    assert_eq!(sides(&[wall()], &[flat], TOL), Err(Problem::FlatRing(32)));
}

#[test]
fn a_room_along_half_the_wall_is_on_its_side() {
    let half = Ring { room: 41, points: vec![[-500.0, 0.0], [0.0, 0.0], [0.0, 400.0], [-500.0, 400.0]] };
    assert_eq!(sides_of(&[half]).left, Some(41), "any overlap past the tolerance counts");
}

#[test]
fn the_sides_come_out_for_every_wall_in_wall_id_order() {
    let walls = [Segment { wall: 2, a: [0.0, 0.0], b: [1000.0, 0.0] }, Segment { wall: 1, a: [0.0, 0.0], b: [0.0, 1000.0] }];
    let all = sides(&walls, &[left_room(11), right_room(12)], TOL).expect("a plan this reads");
    assert_eq!(all.keys().copied().collect::<Vec<u64>>(), vec![1, 2]);
}
