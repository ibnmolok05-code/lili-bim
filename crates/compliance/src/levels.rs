//! A building's height and storey count, read from the model's own levels and, when the caller has them, its roofs.
//!
//! The app hands this plain numbers in millimetres: each level's name and elevation as `Model::levels()` holds them
//! (core `model.rs:6279`), and the top elevation of every roof slab and wall it can read. The functions are pure, so their
//! tests run without the core. A height is a difference between two elevations. Nothing here adds an offset or sums a
//! thickness.
//!
//! Decisions on record (Hassan, relayed by Main, 2026-12-06):
//! - Two heights are kept, each named for what it is: `top_level_m` (ground to the highest level) and
//!   `highest_point_m` (ground to the top of the highest roof, else of the highest wall). The rule uses the larger, and
//!   `HeightBasis` says which one that was, so a refusal can say. The top-level figure is the fallback when nothing
//!   stands above it.
//! - Ground: a level at exactly elevation 0, or named Ground / الدور الأرضي, is ground whatever the lowest level says.
//!   A per-project setting (`GroundRule::Elevation`) overrides that. Otherwise ground is the lowest level at or above
//!   zero. Levels below ground are basements and count in no number. A site whose ground is negative needs the setting;
//!   the function does not guess it.
//! - No level at or above ground, or no usable level data: every number is `None`, and a height-conditioned rule is not
//!   checkable. A height is never 0.0 for lack of data.
//! - Two levels at one elevation are one storey.

/// Elevations closer than this (mm) are one level.
const SAME_LEVEL_MM: f64 = 1.0;

/// One level as the model holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct LevelInput {
    pub name: String,
    pub elevation_mm: f64,
}

impl LevelInput {
    pub fn new(name: &str, elevation_mm: f64) -> LevelInput {
        LevelInput { name: name.to_string(), elevation_mm }
    }
}

/// How ground is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum GroundRule {
    /// A level at 0 or named Ground, else the lowest level at or above 0.
    #[default]
    Default,
    /// The project's own setting: ground is at this elevation (mm), whatever the levels say.
    Elevation(f64),
}

/// Where ground came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroundSource {
    /// The project's own setting.
    Setting,
    /// A level at exactly elevation 0.
    LevelAtZero,
    /// A level named Ground / الدور الأرضي.
    NamedGround,
    /// The lowest level at or above 0.
    LowestAboveZero,
}

/// What the height rests on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeightBasis {
    /// The top of the highest roof.
    Roof,
    /// The top of the highest wall, there being no roof.
    Wall,
    /// The highest level: nothing readable stands above it.
    TopLevel,
}

/// The reading the rules use.
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub ground_mm: f64,
    pub ground_source: GroundSource,
    /// What the model's own levels say ground is, with no setting. The figure that lost when the setting disagrees.
    pub model_ground_mm: Option<f64>,
    /// True when a project setting is in use and the model's own levels give a different ground (or none).
    pub ground_overridden: bool,
    /// Ground to the highest level.
    pub top_level_m: f64,
    /// Ground to the top of the highest roof, else wall. `None` when the caller supplied neither.
    pub highest_point_m: Option<f64>,
    /// The larger of the two: the number a height rule compares.
    pub height_m: f64,
    pub basis: HeightBasis,
    pub storeys: u32,
}

fn is_ground_name(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    n == "ground" || n.starts_with("ground ") || n.contains("الدور الأرضي") || n.contains("الدور الارضي")
}

/// Ground's elevation (mm) and where it came from, or `None` when there is none.
pub fn ground(levels: &[LevelInput], rule: GroundRule) -> Option<(f64, GroundSource)> {
    if let GroundRule::Elevation(e) = rule {
        return e.is_finite().then_some((e, GroundSource::Setting));
    }
    let ok: Vec<&LevelInput> = levels.iter().filter(|l| l.elevation_mm.is_finite()).collect();
    if let Some(l) = ok.iter().find(|l| l.elevation_mm == 0.0) {
        return Some((l.elevation_mm, GroundSource::LevelAtZero));
    }
    if let Some(l) = ok.iter().filter(|l| is_ground_name(&l.name)).min_by(|a, b| a.elevation_mm.total_cmp(&b.elevation_mm)) {
        return Some((l.elevation_mm, GroundSource::NamedGround));
    }
    ok.iter().map(|l| l.elevation_mm).filter(|e| *e >= 0.0).min_by(|a, b| a.total_cmp(b)).map(|e| (e, GroundSource::LowestAboveZero))
}

/// Ground's elevation (mm), or `None` when there is none.
pub fn ground_mm(levels: &[LevelInput], rule: GroundRule) -> Option<f64> {
    ground(levels, rule).map(|g| g.0)
}

/// Read height and storeys. `roof_tops_mm` and `wall_tops_mm` are absolute top elevations, as the caller read them.
pub fn read(levels: &[LevelInput], roof_tops_mm: &[f64], wall_tops_mm: &[f64], rule: GroundRule) -> Option<Reading> {
    let (ground, ground_source) = ground(levels, rule)?;
    let model_ground_mm = self::ground(levels, GroundRule::Default).map(|g| g.0);
    let ground_overridden = ground_source == GroundSource::Setting && model_ground_mm != Some(ground);
    let mut above: Vec<f64> = levels.iter().map(|l| l.elevation_mm).filter(|e| e.is_finite() && *e >= ground).collect();
    above.sort_by(|a, b| a.total_cmp(b));
    if above.is_empty() {
        return None;
    }
    let mut storeys = 0u32;
    let mut last: Option<f64> = None;
    for e in &above {
        if last.is_none_or(|l| e - l >= SAME_LEVEL_MM) {
            storeys += 1;
            last = Some(*e);
        }
    }
    let top_level_m = (last.unwrap_or(ground) - ground) / 1000.0;
    let max_of = |v: &[f64]| v.iter().copied().filter(|x| x.is_finite()).max_by(|a, b| a.total_cmp(b));
    let (point, kind) = match (max_of(roof_tops_mm), max_of(wall_tops_mm)) {
        (Some(r), _) => (Some(r), HeightBasis::Roof),
        (None, Some(w)) => (Some(w), HeightBasis::Wall),
        _ => (None, HeightBasis::TopLevel),
    };
    let highest_point_m = point.map(|p| (p - ground) / 1000.0);
    let (height_m, basis) = match highest_point_m {
        Some(h) if h > top_level_m => (h, kind),
        _ => (top_level_m, HeightBasis::TopLevel),
    };
    Some(Reading {
        ground_mm: ground,
        ground_source,
        model_ground_mm,
        ground_overridden,
        top_level_m,
        highest_point_m,
        height_m,
        basis,
        storeys,
    })
}

/// `(height_m, storeys)` from level elevations alone, top-level basis, default ground.
pub fn height_and_storeys(elevations_mm: &[f64]) -> (Option<f64>, Option<u32>) {
    let levels: Vec<LevelInput> = elevations_mm.iter().map(|e| LevelInput::new("", *e)).collect();
    match read(&levels, &[], &[], GroundRule::Default) {
        Some(r) => (Some(r.height_m), Some(r.storeys)),
        None => (None, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_levels_gives_nothing_and_never_zero() {
        assert_eq!(height_and_storeys(&[]), (None, None));
    }

    #[test]
    fn only_basements_gives_nothing() {
        assert_eq!(height_and_storeys(&[-3000.0, -6000.0]), (None, None));
    }

    #[test]
    fn a_single_level_is_one_storey_of_no_height() {
        assert_eq!(height_and_storeys(&[0.0]), (Some(0.0), Some(1)));
    }

    #[test]
    fn eight_levels_of_four_metres_are_twenty_eight_metres_and_eight_storeys() {
        let e: Vec<f64> = (0..8).map(|i| i as f64 * 4000.0).collect();
        assert_eq!(height_and_storeys(&e), (Some(28.0), Some(8)));
    }

    #[test]
    fn order_does_not_matter_and_basements_are_left_out() {
        let (h, s) = height_and_storeys(&[8000.0, -3000.0, 0.0, 4000.0]);
        assert_eq!((h, s), (Some(8.0), Some(3)));
    }

    #[test]
    fn two_levels_at_one_elevation_are_one_storey() {
        assert_eq!(height_and_storeys(&[0.0, 3000.0, 3000.0]), (Some(3.0), Some(2)));
    }

    #[test]
    fn ground_above_zero_is_measured_from_itself() {
        // A site at +100 mm: the height is between levels, not from the datum.
        assert_eq!(height_and_storeys(&[100.0, 3100.0]), (Some(3.0), Some(2)));
    }

    #[test]
    fn a_non_finite_elevation_is_ignored_not_trusted() {
        assert_eq!(height_and_storeys(&[0.0, f64::NAN, 3000.0, f64::INFINITY]), (Some(3.0), Some(2)));
    }

    #[test]
    fn a_threshold_of_22_86_m_runs_on_it() {
        let (h, _) = height_and_storeys(&[0.0, 23000.0]);
        assert!(h.unwrap() > 22.86);
        let (h, _) = height_and_storeys(&[0.0, 22000.0]);
        assert!(h.unwrap() < 22.86);
    }

    fn lv(v: &[(&str, f64)]) -> Vec<LevelInput> {
        v.iter().map(|(n, e)| LevelInput::new(n, *e)).collect()
    }

    #[test]
    fn a_level_at_zero_is_ground_even_with_a_basement_and_a_lower_named_level() {
        let l = lv(&[("B1", -3000.0), ("L1", 0.0), ("L2", 4000.0)]);
        assert_eq!(ground_mm(&l, GroundRule::Default), Some(0.0));
    }

    #[test]
    fn a_level_named_ground_is_ground_whatever_the_lowest_says() {
        let l = lv(&[("Level 0", 200.0), ("Ground", 1500.0), ("L2", 5000.0)]);
        assert_eq!(ground_mm(&l, GroundRule::Default), Some(1500.0));
        let l = lv(&[("سرداب", 100.0), ("الدور الأرضي", 3000.0), ("الأول", 6000.0)]);
        assert_eq!(ground_mm(&l, GroundRule::Default), Some(3000.0));
        let r = read(&l, &[], &[], GroundRule::Default).unwrap();
        assert_eq!((r.top_level_m, r.storeys), (3.0, 2));
    }

    #[test]
    fn a_negative_ground_needs_the_project_setting_and_is_not_guessed() {
        let l = lv(&[("A", -3000.0), ("B", 0.5), ("C", 3000.0)]);
        assert_eq!(ground_mm(&l, GroundRule::Default), Some(0.5));
        let r = read(&l, &[], &[], GroundRule::Elevation(-3000.0)).unwrap();
        assert_eq!((r.top_level_m, r.storeys), (6.0, 3));
    }

    #[test]
    fn the_highest_roof_beats_the_top_level_and_the_basis_says_so() {
        let l = lv(&[("L1", 0.0), ("L2", 20000.0)]);
        let r = read(&l, &[23500.0, 22000.0], &[], GroundRule::Default).unwrap();
        assert_eq!((r.top_level_m, r.height_m, r.basis), (20.0, 23.5, HeightBasis::Roof));
        assert!(r.height_m > 22.86 && r.top_level_m < 22.86, "the level figure alone would have said compliant");
    }

    #[test]
    fn with_no_roof_the_highest_wall_is_used() {
        let l = lv(&[("L1", 0.0), ("L2", 20000.0)]);
        let r = read(&l, &[], &[23000.0, 21000.0], GroundRule::Default).unwrap();
        assert_eq!((r.height_m, r.basis, r.highest_point_m), (23.0, HeightBasis::Wall, Some(23.0)));
    }

    #[test]
    fn a_roof_is_preferred_over_a_taller_wall_but_the_larger_number_still_wins_over_the_level() {
        let l = lv(&[("L1", 0.0), ("L2", 10000.0)]);
        let r = read(&l, &[11000.0], &[30000.0], GroundRule::Default).unwrap();
        assert_eq!((r.height_m, r.basis), (11.0, HeightBasis::Roof));
    }

    #[test]
    fn nothing_above_the_top_level_falls_back_to_it_and_keeps_both_figures() {
        let l = lv(&[("L1", 0.0), ("L2", 10000.0)]);
        let r = read(&l, &[9000.0], &[], GroundRule::Default).unwrap();
        assert_eq!((r.height_m, r.basis, r.highest_point_m), (10.0, HeightBasis::TopLevel, Some(9.0)));
        let r = read(&l, &[], &[], GroundRule::Default).unwrap();
        assert_eq!((r.height_m, r.basis, r.highest_point_m), (10.0, HeightBasis::TopLevel, None));
    }

    #[test]
    fn non_finite_roofs_are_ignored_and_no_levels_gives_none() {
        let l = lv(&[("L1", 0.0), ("L2", 3000.0)]);
        let r = read(&l, &[f64::NAN, f64::INFINITY], &[], GroundRule::Default).unwrap();
        assert_eq!(r.basis, HeightBasis::TopLevel);
        assert!(read(&[], &[5000.0], &[], GroundRule::Default).is_none());
        assert!(read(&lv(&[("B", -3000.0)]), &[], &[], GroundRule::Default).is_none());
    }

    #[test]
    fn a_setting_that_disagrees_with_the_model_is_visible_in_the_reading() {
        let l = lv(&[("Ground", 0.0), ("L2", 4000.0)]);
        let r = read(&l, &[], &[], GroundRule::Elevation(-3000.0)).unwrap();
        assert_eq!((r.ground_mm, r.ground_source), (-3000.0, GroundSource::Setting));
        assert_eq!(r.model_ground_mm, Some(0.0));
        assert!(r.ground_overridden);
        assert_eq!(r.top_level_m, 7.0);
    }

    #[test]
    fn a_setting_that_agrees_is_not_an_override_and_no_setting_names_its_source() {
        let l = lv(&[("L1", 0.0), ("L2", 4000.0)]);
        let r = read(&l, &[], &[], GroundRule::Elevation(0.0)).unwrap();
        assert!(!r.ground_overridden);
        let r = read(&l, &[], &[], GroundRule::Default).unwrap();
        assert_eq!((r.ground_source, r.ground_overridden), (GroundSource::LevelAtZero, false));
        let r = read(&lv(&[("Ground", 1500.0), ("L2", 5000.0)]), &[], &[], GroundRule::Default).unwrap();
        assert_eq!(r.ground_source, GroundSource::NamedGround);
        let r = read(&lv(&[("A", 200.0), ("B", 3000.0)]), &[], &[], GroundRule::Default).unwrap();
        assert_eq!(r.ground_source, GroundSource::LowestAboveZero);
    }
}
