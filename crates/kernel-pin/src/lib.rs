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
    // The kernel measures the prism from its profile, without building the solid. The solid it builds is what
    // the kernel's own tests hold that answer to, and the answer here for a profile the fast path declines.
    if let Some(volume) = lili_geom::swept_volume(&region, height) {
        return volume.is_finite().then_some(volume);
    }
    let bodies = extrude(&Plane::XY, &[region], 0.0, height).ok()?;
    let volume = measure_mass(bodies.first()?).ok()?.volume;
    volume.is_finite().then_some(volume)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// What one wall's mass measurement costs, and whether a coarser accuracy moves the number: 520 walls, 520 distinct sections.
    #[test]
    #[ignore = "a measurement, not a check: it panics to print its numbers"]
    fn measure_the_520_wall_mass_accuracy() {
        let mut bodies = Vec::new();
        for i in 0..520u32 {
            let (w, d) = (1000.0 + f64::from(i), 200.0 + f64::from(i) / 10.0);
            let points = vec![Vec2::new(0.0, 0.0), Vec2::new(w, 0.0), Vec2::new(w, d), Vec2::new(0.0, d)];
            let region = region_from_loops(&[loop_from_polyline(&points).unwrap()]).unwrap();
            let made = extrude(&Plane::XY, &[region], 0.0, 3000.0).unwrap();
            bodies.push(made.into_iter().next().unwrap());
        }
        let mut parts: Vec<String> = Vec::new();
        let mut t = Instant::now();
        for b in &bodies {
            std::hint::black_box(b.smlib().unwrap());
        }
        parts.push(format!("smlib_convert={:?}", t.elapsed()));
        let mut truth: Vec<f64> = Vec::new();
        for a in [1e-8f64, 1e-6, 1e-4, 1e-3, 1e-2] {
            t = Instant::now();
            let mut out = Vec::new();
            for b in &bodies {
                out.push(b.smlib().unwrap().mass_properties(a).unwrap().volume);
            }
            let took = t.elapsed();
            let moved = if truth.is_empty() { 0.0 } else { out.iter().zip(&truth).map(|(x, y)| (x - y).abs()).fold(0.0, f64::max) };
            if truth.is_empty() {
                truth = out;
            }
            parts.push(format!("accuracy={a:e} took={took:?} max_move_mm3={moved:.6}"));
        }
        panic!("MEASURED WALL MASS (n={}): {}", bodies.len(), parts.join(" | "));
    }
}
