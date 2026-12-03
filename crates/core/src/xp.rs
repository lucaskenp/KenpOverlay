//! Experience multiplier from the character level versus the area (monster) level.
//!
//! Governing: ADR-0007 (rule from the Path of Exile 2 Wiki, "Experience", read 2026-12-03).
//! Pure: no I/O.

/// Levels a character may be BELOW the monster level and still get full experience.
pub fn on_level_range(character_level: u32) -> u32 {
    match character_level {
        0..=15 => 3,
        16..=31 => 4,
        32..=47 => 5,
        48..=63 => 6,
        _ => 7,
    }
}

/// Where the character stands for the current area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XpStatus {
    /// Full experience (at or slightly below the area level).
    Ideal,
    /// Above the area level: penalised from the first level.
    Above,
    /// Below the area level beyond the on-level range.
    Below,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct XpBand {
    pub character_level: u32,
    pub area_level: u32,
    pub status: XpStatus,
    /// Levels outside the full-experience range (0 when `Ideal`).
    pub effective_difference: u32,
    /// Level-difference multiplier, 0.01..=1.0 (the high-level penalty is not included).
    pub multiplier: f64,
    /// Area levels that give full experience at this character level.
    pub ideal_areas: (u32, u32),
}

/// Effective level difference used by the penalty.
pub fn effective_difference(character_level: u32, area_level: u32) -> u32 {
    if character_level >= area_level {
        character_level - area_level
    } else {
        area_level.saturating_sub(character_level + on_level_range(character_level))
    }
}

/// `max(((L+5) / (L+5 + D^2.5))^1.3, 0.01)`.
pub fn level_difference_multiplier(character_level: u32, effective_difference: u32) -> f64 {
    if effective_difference == 0 {
        return 1.0;
    }
    let l = f64::from(character_level) + 5.0;
    let d = f64::from(effective_difference).powf(2.5);
    (l / (l + d)).powf(1.3).max(0.01)
}

/// Penalty for levels 66+, independent of the area (shown separately, if at all).
pub fn high_level_multiplier(character_level: u32) -> f64 {
    let over = |n: u32| f64::from(character_level.saturating_sub(n));
    0.985_f64.powf(over(65)) * 0.925_f64.powf(over(90)) * 0.530_f64.powf(over(95))
}

pub fn xp_band(character_level: u32, area_level: u32) -> XpBand {
    let effective_difference = effective_difference(character_level, area_level);
    let status = if effective_difference == 0 {
        XpStatus::Ideal
    } else if character_level > area_level {
        XpStatus::Above
    } else {
        XpStatus::Below
    };
    XpBand {
        character_level,
        area_level,
        status,
        effective_difference,
        multiplier: level_difference_multiplier(character_level, effective_difference),
        ideal_areas: (
            character_level,
            character_level + on_level_range(character_level),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wiki_example_level_32_vs_40() {
        // "a level 32 player fights a level 40 monster ... effective difference is 3"
        assert_eq!(effective_difference(32, 40), 3);
        assert_eq!(effective_difference(32, 30), 2);
        assert_eq!(effective_difference(32, 37), 0);
    }

    #[test]
    fn author_examples() {
        // Area 2, character 7: above, heavy penalty (~10%).
        let b = xp_band(7, 2);
        assert_eq!(b.status, XpStatus::Above);
        assert_eq!(b.effective_difference, 5);
        assert!((b.multiplier - 0.105).abs() < 0.01, "{}", b.multiplier);
        // Area 45, character 39: range +5 covers up to 44, so 1 level out (~97%).
        let b = xp_band(39, 45);
        assert_eq!(b.status, XpStatus::Below);
        assert_eq!(b.effective_difference, 1);
        assert!((b.multiplier - 0.971).abs() < 0.01, "{}", b.multiplier);
    }

    #[test]
    fn ideal_range_and_boundaries() {
        assert_eq!(xp_band(10, 10).status, XpStatus::Ideal);
        assert_eq!(xp_band(10, 13).status, XpStatus::Ideal);
        assert_eq!(xp_band(10, 14).status, XpStatus::Below);
        assert_eq!(xp_band(10, 9).status, XpStatus::Above);
        assert_eq!(xp_band(16, 20).ideal_areas, (16, 20));
        assert_eq!(xp_band(70, 77).status, XpStatus::Ideal);
    }

    #[test]
    fn multiplier_floor_and_range() {
        assert!((level_difference_multiplier(90, 40) - 0.01).abs() < f64::EPSILON);
        for d in 0..60 {
            let m = level_difference_multiplier(50, d);
            assert!((0.01..=1.0).contains(&m));
        }
    }

    #[test]
    fn high_level_penalty_shape() {
        assert!((high_level_multiplier(65) - 1.0).abs() < f64::EPSILON);
        assert!(high_level_multiplier(66) < 1.0);
        // 0.985^34 x 0.925^9 x 0.530^4 = ~0.0234 (the wiki's "< 0.1%" also counts other factors)
        let m = high_level_multiplier(99);
        assert!((0.02..0.03).contains(&m), "{m}");
    }
}
