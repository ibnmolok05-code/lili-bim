//! One geometric operation through the pinned kernel: a 100 x 60 mm rectangle extruded 25 mm must
//! measure 150,000 mm3. If the pin moves to a revision that breaks this, this test says so here,
//! before the app finds out.

use lili_geom::{extrude, loop_from_polyline, measure_mass, region_from_loops};
use sketcore_record::{Plane, Vec2};

#[test]
fn a_rectangle_extruded_through_the_pinned_kernel() {
    let loop_ = loop_from_polyline(&[Vec2::new(0.0, 0.0), Vec2::new(100.0, 0.0), Vec2::new(100.0, 60.0), Vec2::new(0.0, 60.0)])
        .expect("a rectangle");
    let region = region_from_loops(&[loop_]).expect("one region");
    let bodies = extrude(&Plane::XY, &[region], 0.0, 25.0).expect("extruded");
    assert_eq!(bodies.len(), 1, "one region, one body");
    let volume = measure_mass(&bodies[0]).expect("measured").volume;
    assert!((volume - 150_000.0).abs() < 1e-6, "volume {volume}");
}

#[test]
fn a_columns_section_swept_up_is_measured_by_the_kernel() {
    // The section the app's default column uses, 300 x 300 mm, swept its 3 m height: 0.27 m3. This is
    // the measurement `quantities::column_take` asks the kernel for, held here where it can be read
    // without a model, a session or a counter.
    let volume = bimcraft_kernel_pin::swept_volume(&[[0.0, 0.0], [300.0, 0.0], [300.0, 300.0], [0.0, 300.0]], 3000.0)
        .expect("the kernel sweeps a column's section");
    assert!((volume - 270_000_000.0).abs() < 1e-3, "volume {volume} mm3, 0.27 m3 expected");
}

#[test]
fn a_profile_swept_up_is_measured_by_the_kernel() {
    // 100 x 60 mm swept 25 mm, the same body the smoke test builds, through the app's own entry.
    let volume = bimcraft_kernel_pin::swept_volume(&[[0.0, 0.0], [100.0, 0.0], [100.0, 60.0], [0.0, 60.0]], 25.0)
        .expect("the kernel sweeps a rectangle");
    assert!((volume - 150_000.0).abs() < 1e-6, "volume {volume}");
}

#[test]
fn a_profile_that_crosses_itself_is_declined() {
    // No single region encloses a boundary that crosses itself, so the caller keeps its own answer.
    let crossed = [[0.0, 0.0], [10.0, 10.0], [10.0, 0.0], [0.0, 10.0]];
    assert!(bimcraft_kernel_pin::swept_volume(&crossed, 5.0).is_none());
}
