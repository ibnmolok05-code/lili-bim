//! A building's height and storey count, read from the model's own level elevations.
//!
//! The app hands this the elevation of every level, in millimetres, exactly as `Model::levels()` holds them. The
//! function is pure so its tests run without the core. Nothing here adds an offset or sums a thickness: a height is a
//! difference between two level elevations, and that is all it ever is.
//!
//! Conventions, each one a decision the owner can change in one place:
//! - Ground is the lowest level at or above zero elevation. Levels below it are basements and count in neither number.
//! - Two levels at one elevation are one storey.
//! - `height_m` is from ground to the highest level. That is a lower bound on the building's true height, because a roof
//!   or parapet stands above the top level. It is never an over-estimate, so a rule "above 22.86 m" can miss a building
//!   that is just over the line, and cannot flag one that is under it.
//! - No level data, or no level at or above zero: both are `None`, and a rule with a height condition is not checkable.

/// Elevations closer than this (mm) are one level.
const SAME_LEVEL_MM: f64 = 1.0;

/// `(height_m, storeys)` from the level elevations in millimetres. Non-finite values are ignored.
pub fn height_and_storeys(elevations_mm: &[f64]) -> (Option<f64>, Option<u32>) {
    let mut above: Vec<f64> = elevations_mm.iter().copied().filter(|e| e.is_finite() && *e >= 0.0).collect();
    above.sort_by(|a, b| a.total_cmp(b));
    let Some(&ground) = above.first() else {
        return (None, None);
    };
    let mut storeys = 0u32;
    let mut last: Option<f64> = None;
    for e in &above {
        if last.is_none_or(|l| e - l >= SAME_LEVEL_MM) {
            storeys += 1;
            last = Some(*e);
        }
    }
    let top = last.unwrap_or(ground);
    (Some((top - ground) / 1000.0), Some(storeys))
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
}
