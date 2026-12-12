//! The shared kernel, in the app.
//!
//! This crate holds the workspace's one pinned revision of `lili-geom` (the root `Cargo.toml`, and
//! `docs/kernel-link.md`) and the little the app asks it for: [`ring_area`], the area a ring of points
//! encloses, which `bimcraft_core::geom::area` asks for every plan area in the app, and
//! [`swept_volume`], a section swept straight up into a solid, which `bimcraft_core::quantities`
//! measures a column's, a wall's and a beam's concrete with instead of working the area out itself.
//!
//! `tests/kernel_pin.rs` proves the pin resolves here, that a 100 x 60 mm rectangle swept 25 mm is
//! the 150,000 mm3 the analytic volume says, and that a ring's area is the number the app's own sum
//! gives.

use lili_geom::{extrude, loop_area, loop_from_polyline, measure_mass, region_from_loops};
use sketcore_record::{Loop2, Plane, Vec2};

/// The kernel commit this workspace is pinned to: the `v0.3.1` tag the root `Cargo.toml` asks for.
pub const KERNEL_REV: &str = "2264afd";

/// The area `ring` encloses, mm², signed (counter-clockwise positive): the kernel's own sum of each
/// segment's area term over the ring. `None` for a ring of fewer than three points, or one whose
/// numbers are not all finite, which leaves the caller its own sum.
///
/// This is the same formula a shoelace sum is, so for a ring of straight segments it is the same
/// number: what changes is whose it is. Every plan area in the app (`geom::area`, and through it a
/// wall's, a floor's, a roof's and a room's) is this call's.
pub fn ring_area(ring: &[[f64; 2]]) -> Option<f64> {
    if ring.len() < 3 {
        return None;
    }
    let points: Vec<Vec2> = ring.iter().map(|&[x, y]| Vec2::new(x, y)).collect();
    loop_area(&Loop2::polygon(&points))
}

/// `profile`, a closed loop of points in mm, swept straight up by `height` mm: the volume the kernel
/// measures for the solid, in mm3. `None` when the kernel declines the profile (one that crosses
/// itself, or encloses nothing) or the height, which leaves the caller its own measurement.
pub fn swept_volume(profile: &[[f64; 2]], height: f64) -> Option<f64> {
    if !height.is_finite() || height <= 0.0 {
        return None;
    }
    let points: Vec<Vec2> = profile.iter().map(|&[x, y]| Vec2::new(x, y)).collect();
    let region = region_from_loops(&[loop_from_polyline(&points).ok()?]).ok()?;
    let bodies = extrude(&Plane::XY, &[region], 0.0, height).ok()?;
    let volume = measure_mass(bodies.first()?).ok()?.volume;
    volume.is_finite().then_some(volume)
}
