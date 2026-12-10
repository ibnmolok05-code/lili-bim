//! The shared kernel, in the app.
//!
//! This crate holds the workspace's one pinned revision of `lili-geom` (the root `Cargo.toml`, and
//! `docs/kernel-link.md`) and the little the app asks it for. The first of those is a section swept
//! straight up into a solid: a column's concrete, which `bimcraft_core::quantities` measures with
//! [`swept_volume`] instead of working the section's area out itself.
//!
//! `tests/kernel_pin.rs` proves the pin resolves here and that a 100 x 60 mm rectangle swept 25 mm
//! is the 150,000 mm3 the analytic volume says.

use lili_geom::{extrude, loop_from_polyline, measure_mass, region_from_loops};
use sketcore_record::{Plane, Vec2};

/// The kernel commit this workspace is pinned to: the `v0.2.0` tag the root `Cargo.toml` asks for.
pub const KERNEL_REV: &str = "deb90cd";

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
