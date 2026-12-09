//! One geometric operation through the pinned kernel: a 100 x 60 mm rectangle extruded 25 mm must
//! measure 150,000 mm3. If the pin moves to a revision that breaks this, this test says so here,
//! before the app finds out.

use lili_geom::{extrude, loop_from_polyline, measure_mass, region_from_loops};
use sketcore_record::{Plane, Vec2};

#[test]
fn a_rectangle_extruded_through_the_pinned_kernel() {
    let loop_ = loop_from_polyline(&[
        Vec2::new(0.0, 0.0),
        Vec2::new(100.0, 0.0),
        Vec2::new(100.0, 60.0),
        Vec2::new(0.0, 60.0),
    ])
    .expect("a rectangle");
    let region = region_from_loops(&[loop_]).expect("one region");
    let bodies = extrude(&Plane::XY, &[region], 0.0, 25.0).expect("extruded");
    assert_eq!(bodies.len(), 1, "one region, one body");
    let volume = measure_mass(&bodies[0]).expect("measured").volume;
    assert!((volume - 150_000.0).abs() < 1e-6, "volume {volume}");
}
