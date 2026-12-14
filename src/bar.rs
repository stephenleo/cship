//! Fill math shared by the progress bars in `context_bar` and `usage_limits`.
//!
//! Only the slot count lives here; glyphs and styling stay with each caller
//! (styling belongs in `ansi.rs`).

/// Default bar width in slots when none is configured.
pub const DEFAULT_BAR_WIDTH: usize = 10;

/// Number of filled slots for a bar of `width` slots showing `pct`, where
/// `full_at` is the percentage drawn as a full bar.
///
/// The count floors via `as usize` truncation, NOT round: the bar is a visual
/// approximation while the percentage text (rounded) is canonical. So 99.5% on
/// a 10-slot bar shows 9 filled slots next to "100%". The result is capped at
/// `width` once `pct` reaches `full_at`.
///
/// `as usize` saturates, so a negative or NaN ratio gives 0 and an infinite
/// one gives `width`. Callers validate `full_at` themselves; a non-positive
/// `full_at` is passed through unchanged.
pub fn filled_slots(pct: f64, full_at: f64, width: usize) -> usize {
    (((pct / full_at) * width as f64) as usize).min(width)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_percent_is_empty() {
        for width in [1, 3, 10, 40, 200] {
            assert_eq!(filled_slots(0.0, 100.0, width), 0, "width {width}");
        }
    }

    #[test]
    fn hundred_percent_is_full() {
        for width in [1, 3, 10, 40, 200] {
            assert_eq!(filled_slots(100.0, 100.0, width), width, "width {width}");
        }
    }

    #[test]
    fn above_hundred_is_capped_at_width() {
        for pct in [100.1, 150.0, 1e9, f64::MAX] {
            for width in [1, 3, 10, 40] {
                assert_eq!(filled_slots(pct, 100.0, width), width, "pct {pct}");
            }
        }
    }

    #[test]
    fn negative_is_empty() {
        for pct in [-0.0, -1.0, -100.0, f64::MIN] {
            for width in [1, 3, 10, 40] {
                assert_eq!(filled_slots(pct, 100.0, width), 0, "pct {pct}");
            }
        }
    }

    #[test]
    fn nan_is_empty() {
        for width in [1, 3, 10, 40] {
            assert_eq!(filled_slots(f64::NAN, 100.0, width), 0);
        }
    }

    #[test]
    fn infinities_saturate() {
        assert_eq!(filled_slots(f64::INFINITY, 100.0, 10), 10);
        assert_eq!(filled_slots(f64::NEG_INFINITY, 100.0, 10), 0);
    }

    #[test]
    fn truncates_rather_than_rounds() {
        assert_eq!(filled_slots(99.5, 100.0, 10), 9);
        assert_eq!(filled_slots(19.99, 100.0, 10), 1);
        assert_eq!(filled_slots(20.0, 100.0, 10), 2);
        assert_eq!(filled_slots(66.0, 100.0, 3), 1);
        assert_eq!(filled_slots(67.0, 100.0, 3), 2);
    }

    #[test]
    fn width_one_fills_only_at_full() {
        assert_eq!(filled_slots(99.9, 100.0, 1), 0);
        assert_eq!(filled_slots(100.0, 100.0, 1), 1);
    }

    #[test]
    fn wide_bar_is_proportional() {
        assert_eq!(filled_slots(50.0, 100.0, 40), 20);
        assert_eq!(filled_slots(2.5, 100.0, 40), 1);
        assert_eq!(filled_slots(2.4, 100.0, 40), 0);
        assert_eq!(filled_slots(35.0, 100.0, 200), 70);
    }

    #[test]
    fn full_at_at_the_percentage_is_full() {
        for full_at in [1.0, 50.0, 95.0, 100.0] {
            for width in [1, 3, 10, 40] {
                assert_eq!(
                    filled_slots(full_at, full_at, width),
                    width,
                    "full_at {full_at}"
                );
            }
        }
    }

    #[test]
    fn full_at_below_the_percentage_is_capped() {
        assert_eq!(filled_slots(96.0, 95.0, 10), 10);
        assert_eq!(filled_slots(100.0, 50.0, 40), 40);
    }

    #[test]
    fn full_at_scales_the_fill() {
        // 50% of a bar that fills at 95% is 5.26 slots, floored to 5
        assert_eq!(filled_slots(50.0, 95.0, 10), 5);
        assert_eq!(filled_slots(47.5, 95.0, 10), 5);
        assert_eq!(filled_slots(25.0, 50.0, 3), 1);
    }

    #[test]
    fn full_at_above_hundred_never_fills() {
        assert_eq!(filled_slots(100.0, 150.0, 10), 6);
        assert_eq!(filled_slots(100.0, 101.0, 10), 9);
        assert_eq!(filled_slots(100.0, 101.0, 1), 0);
        assert_eq!(filled_slots(100.0, 200.0, 40), 20);
    }

    #[test]
    fn fill_never_exceeds_width_or_decreases() {
        for width in [1usize, 2, 3, 7, 10, 40] {
            for full_at in [10.0, 95.0, 100.0, 150.0] {
                let mut prev = 0;
                for step in 0..=1000 {
                    let pct = step as f64 / 5.0; // 0.0 ..= 200.0
                    let filled = filled_slots(pct, full_at, width);
                    assert!(filled <= width, "pct {pct} full_at {full_at} width {width}");
                    assert!(filled >= prev, "pct {pct} full_at {full_at} width {width}");
                    prev = filled;
                }
            }
        }
    }

    #[test]
    fn zero_width_is_always_empty() {
        for pct in [0.0, 50.0, 100.0, 1e9, f64::NAN] {
            assert_eq!(filled_slots(pct, 100.0, 0), 0);
        }
    }
}
