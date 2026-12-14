//! A replay of the choice of the DPI pixel clock of a Raspberry Pi 3 and 4,
//! written from the arithmetic of the clock manager: a divider with 4
//! integer and 8 fraction bits, per parent, and the parent whose rate comes
//! nearest to the asked clock.
//!
//! The replay and the kernel differ in three places, none of which a grid
//! clock reaches:
//!
//! - The kernel keeps the low 32 bits of `rate x 4096 / asked`; the replay
//!   takes the top divider when the quotient does not fit. They differ only
//!   for a clock asked below `parent x 4096 / 2^32` (about 477 Hz from
//!   `plld_per`), far under every grid clock.
//! - The kernel computes the divider a second time from the mean rate of
//!   the first pass. For a whole divider N of a parent P the result is the
//!   same: the margin is `P / (256 x N^2)` hertz, more than the 1 kHz
//!   rounding of a grid clock.
//! - `clk_set_rate` does nothing when the rounded rate equals the rate now,
//!   so the old parent stays. The read-back of the clock after a commit
//!   finds this.

use std::ops::RangeInclusive;

use neptron_types::PCLOCK_GRID_DIVIDER_MAX;

/// The rate of `plld_per` that list B needs, in hertz. The firmware sets it
/// at each boot of a Pi 0 to 3; the start reads it as a guard.
pub const PLLD_PER_RATE_HZ: u64 = 500_000_000;

/// How far the rate read for `plld_per` may be from [`PLLD_PER_RATE_HZ`],
/// in hertz. A Pi 3 reports 500 000 006 Hz.
pub const PLLD_RATE_TOLERANCE_HZ: u64 = 1_000;

/// The whole dividers of `plld_per` that list B takes: 50 MHz down to
/// 33.3 MHz, up to the largest whole divider the field holds.
pub const PLLD_DIVIDERS: RangeInclusive<u32> = 10..=PCLOCK_GRID_DIVIDER_MAX as u32;

/// The divider field is a 12.12 fixed point value: this is 1.0.
pub const DIVIDER_ONE: u32 = 1 << DIVIDER_FRAC_BITS;

/// The smallest divider of the DPI clock: 1.0.
pub const DPI_DIVIDER_MIN: u32 = DIVIDER_ONE;

/// The largest divider of the DPI clock: 15 and 255/256, the 4 integer
/// and 8 fraction bits all set.
pub const DPI_DIVIDER_MAX: u32 = 0xFFF0;

/// One parent of the DPI clock mux, in the order of the mux.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClockParent {
    /// The name of the clock, as `/sys/kernel/debug/clk` gives it.
    pub name: String,
    /// The rate, in hertz. 0 for a parent that is off or not read.
    pub rate_hz: u64,
}

/// The parent and the divider that the kernel takes for an asked clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockChoice {
    /// The index of the parent in the list given.
    pub parent: usize,
    /// The divider, in 12.12 fixed point ([`DIVIDER_ONE`] is 1.0).
    pub divider: u32,
    /// The mean rate on the wire, in hertz.
    pub rate_hz: u64,
}

impl ClockChoice {
    /// The divider has no fraction, so the clock has no jitter.
    pub fn is_whole(&self) -> bool {
        self.divider.is_multiple_of(DIVIDER_ONE)
    }
}

/// The parent and the divider that the kernel takes for `asked_hz`.
///
/// For each parent the divider is `rate x 4096 / asked`, rounded down,
/// with the 4 fraction bits that the field does not hold cleared, and kept
/// from [`DPI_DIVIDER_MIN`] to [`DPI_DIVIDER_MAX`]. The mean rate is
/// `rate x 256 / (divider / 16)`, rounded down. The parent whose rate is
/// nearest to `asked_hz` wins; on a tie the first one in the list wins. A
/// rate that is not nearer than 0 Hz never wins. A parent with a rate of 0
/// is skipped, and so is a `pllc` parent when `skip_pllc` is true (a Pi 3,
/// where the firmware moves that PLL, and it is not the parent now).
/// `None` when no parent wins or `asked_hz` is 0.
pub fn dpi_clock_choice(
    parents: &[ClockParent],
    asked_hz: u64,
    skip_pllc: bool,
) -> Option<ClockChoice> {
    if asked_hz == 0 {
        return None;
    }
    let mut best = None;
    let mut best_error = asked_hz;
    for (parent, clock) in parents.iter().enumerate() {
        if clock.rate_hz == 0 || (skip_pllc && clock.name.starts_with("pllc")) {
            continue;
        }
        let divider = divider_for(clock.rate_hz, asked_hz);
        let rate_hz = rate_from(clock.rate_hz, divider);
        let error = rate_hz.abs_diff(asked_hz);
        if error < best_error {
            best_error = error;
            best = Some(ClockChoice {
                parent,
                divider,
                rate_hz,
            });
        }
    }
    best
}

/// The clocks, in kHz, that a whole divider in `dividers` of the parent
/// named `source` gives, each asked as the rate rounded down to a whole kHz
/// and kept only when [`dpi_clock_choice`] takes that parent with that
/// whole divider among all `parents`.
pub fn whole_divider_clocks_khz(
    parents: &[ClockParent],
    source: &str,
    dividers: RangeInclusive<u32>,
    skip_pllc: bool,
) -> Vec<u32> {
    let Some(index) = parents.iter().position(|p| p.name == source) else {
        return Vec::new();
    };
    let rate_hz = parents[index].rate_hz;
    dividers
        .filter_map(|n| {
            let khz = rate_hz.checked_div(u64::from(n))? / 1_000;
            let khz = u32::try_from(khz).ok().filter(|&k| k > 0)?;
            let choice = dpi_clock_choice(parents, u64::from(khz) * 1_000, skip_pllc)?;
            (choice.parent == index && choice.divider == n.checked_mul(DIVIDER_ONE)?).then_some(khz)
        })
        .collect()
}

/// List B of a Pi 3: the clocks of a whole divider of `plld_per` from
/// [`PLLD_DIVIDERS`], when its rate is within [`PLLD_RATE_TOLERANCE_HZ`] of
/// [`PLLD_PER_RATE_HZ`]. `current_parent` is the parent of the DPI clock
/// now (`clk_parent` in debugfs). The kernel skips the `pllc` parents only
/// when the clock does not run from one of them, so a clock that runs from
/// `pllc` now could move there, and the firmware moves that PLL: the list
/// is then empty. Empty too when `plld_per` has another rate or is not in
/// `parents`.
///
/// Each clock is the rate rounded down to a whole kHz, the value of the DRM
/// mode. The wire runs at the exact quotient, 8 to 16 ppm faster (45 454.5
/// against 45 454 kHz); pacing takes the rate of the mode, so the game runs
/// that much slower than the wire, far below what a player hears or sees.
pub fn pi3_plld_clocks_khz(parents: &[ClockParent], current_parent: &str) -> Vec<u32> {
    if current_parent.starts_with("pllc") {
        return Vec::new();
    }
    let plld_ok = parents
        .iter()
        .find(|p| p.name == "plld_per")
        .is_some_and(|p| p.rate_hz.abs_diff(PLLD_PER_RATE_HZ) <= PLLD_RATE_TOLERANCE_HZ);
    if !plld_ok {
        return Vec::new();
    }
    whole_divider_clocks_khz(parents, "plld_per", PLLD_DIVIDERS, true)
}

const DIVIDER_FRAC_BITS: u32 = 12;
const DPI_FRAC_BITS: u32 = 8;
const UNUSED_FRAC_MASK: u32 = (1 << (DIVIDER_FRAC_BITS - DPI_FRAC_BITS)) - 1;

fn divider_for(parent_hz: u64, asked_hz: u64) -> u32 {
    // Below 2^64 for any parent under 2^52 Hz; a quotient over u32 is
    // clamped to the top anyway.
    let raw = (u128::from(parent_hz) << DIVIDER_FRAC_BITS) / u128::from(asked_hz);
    let raw = u32::try_from(raw).unwrap_or(u32::MAX) & !UNUSED_FRAC_MASK;
    raw.clamp(DPI_DIVIDER_MIN, DPI_DIVIDER_MAX)
}

fn rate_from(parent_hz: u64, divider: u32) -> u64 {
    let field = u128::from(divider >> (DIVIDER_FRAC_BITS - DPI_FRAC_BITS));
    // `divider` is at least DPI_DIVIDER_MIN, so `field` is at least 256.
    let rate = (u128::from(parent_hz) << DPI_FRAC_BITS) / field.max(1);
    u64::try_from(rate).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parent(name: &str, rate_hz: u64) -> ClockParent {
        ClockParent {
            name: name.to_owned(),
            rate_hz,
        }
    }

    /// The clock mux of a Pi 3 as the kernel lists its parents: only
    /// `xosc` (19.2 MHz, the crystal of the device tree) and `plld_per`
    /// (500 MHz, set by the firmware) have a known rate. The other parents
    /// are off, or may change rate behind Linux, so they read 0.
    fn pi3() -> Vec<ClockParent> {
        vec![
            parent("gnd", 0),
            parent("xosc", 19_200_000),
            parent("testdebug0", 0),
            parent("testdebug1", 0),
            parent("plla_per", 0),
            parent("pllc_per", 0),
            parent("plld_per", 500_000_000),
            parent("pllh_aux", 0),
        ]
    }

    fn pi4() -> Vec<ClockParent> {
        let mut parents = pi3();
        parents[1].rate_hz = 54_000_000;
        parents[6].rate_hz = 750_000_000;
        parents
    }

    fn choice(parents: &[ClockParent], asked_hz: u64) -> (usize, u32, u64) {
        let c = dpi_clock_choice(parents, asked_hz, true).unwrap();
        (c.parent, c.divider, c.rate_hz)
    }

    #[test]
    fn a_pi_3_gets_the_parent_and_divider_of_the_kernel_arithmetic() {
        let p = pi3();
        // 25.175 MHz has no known parent: it lands on 19.2 MHz.
        assert_eq!(choice(&p, 25_175_000), (1, 4_096, 19_200_000));
        // 25.6 MHz and Recalbox's 25.452 MHz clamp plld_per at 15.996.
        assert_eq!(choice(&p, 25_600_000), (6, 65_520, 31_257_631));
        assert_eq!(choice(&p, 25_452_000), (6, 65_520, 31_257_631));
        assert_eq!(choice(&p, 33_333_000), (6, 61_440, 33_333_333));
        assert_eq!(choice(&p, 50_000_000), (6, 40_960, 50_000_000));
        assert_eq!(choice(&p, 50_350_000), (6, 40_672, 50_354_051));
        assert_eq!(choice(&p, 76_462_000), (6, 26_784, 76_463_560));
        assert_eq!(choice(&p, 6_400_000), (1, 12_288, 6_400_000));
        assert_eq!(choice(&p, 1_280_000), (1, 61_440, 1_280_000));
    }

    #[test]
    fn the_pi_4_crystal_gives_whole_and_fractional_dividers() {
        let p = pi4();
        assert_eq!(choice(&p, 27_000_000), (1, 8_192, 27_000_000));
        assert_eq!(choice(&p, 13_500_000), (1, 16_384, 13_500_000));
        // 8.4375: exact on average, not whole.
        let c = dpi_clock_choice(&p, 6_400_000, false).unwrap();
        assert_eq!(
            (c.divider, c.rate_hz, c.is_whole()),
            (34_560, 6_400_000, false)
        );
    }

    #[test]
    fn list_a_takes_the_crystal_whatever_the_other_rates() {
        for (crystal, dividers) in [(19_200_000u64, 1..=15u32), (54_000_000, 1..=15)] {
            for n in dividers {
                if (crystal / u64::from(n)) % 1_000 != 0 || crystal % u64::from(n) != 0 {
                    continue;
                }
                let asked = crystal / u64::from(n);
                // Every other parent at the asked rate itself, or at a rate
                // that also divides to it: the crystal comes first and has
                // no error, so a tie keeps it.
                for other in [asked, asked * 2, asked * 15, 500_000_000, 750_000_000] {
                    let p = vec![
                        parent("gnd", 0),
                        parent("xosc", crystal),
                        parent("testdebug0", other),
                        parent("testdebug1", other),
                        parent("plla_per", other),
                        parent("pllc_per", other),
                        parent("plld_per", other),
                        parent("pllh_aux", other),
                    ];
                    let c = dpi_clock_choice(&p, asked, false).unwrap();
                    assert_eq!(
                        (c.parent, c.rate_hz),
                        (1, asked),
                        "{crystal} / {n}, {other}"
                    );
                    assert!(c.is_whole());
                }
            }
        }
    }

    #[test]
    fn list_b_of_a_pi_3_holds_six_whole_dividers_of_plld() {
        let mut p = pi3();
        p[6].rate_hz = 500_000_006;
        assert_eq!(
            pi3_plld_clocks_khz(&p, "xosc"),
            vec![50_000, 45_454, 41_666, 38_461, 35_714, 33_333]
        );
        assert_eq!(pi3_plld_clocks_khz(&p, "plld_per").len(), 6);
    }

    #[test]
    fn list_b_is_empty_when_the_clock_runs_from_pllc_now() {
        let mut p = pi3();
        p[5].rate_hz = 1_000_000_000;
        assert!(pi3_plld_clocks_khz(&p, "pllc_per").is_empty());
        assert_eq!(pi3_plld_clocks_khz(&p, "xosc").len(), 6);
    }

    #[test]
    fn list_b_is_empty_with_another_plld_rate_or_no_plld() {
        let mut p = pi3();
        p[6].rate_hz = 600_000_000;
        assert!(pi3_plld_clocks_khz(&p, "xosc").is_empty());
        p.remove(6);
        assert!(pi3_plld_clocks_khz(&p, "xosc").is_empty());
    }

    #[test]
    fn list_b_drops_a_clock_that_another_parent_makes_nearer() {
        let mut p = pi3();
        // `pllh_aux` at 150 MHz makes 50 MHz with a divider of 3 and no
        // error: a tie, and plld_per, earlier in the mux, keeps it.
        p[7].rate_hz = 150_000_000;
        assert!(pi3_plld_clocks_khz(&p, "xosc").contains(&50_000));
        // `plla_per`, earlier in the mux than plld_per, makes 50 MHz with no
        // error too and wins the tie, so the clock is not from plld_per.
        p[4].rate_hz = 100_000_000;
        assert!(!pi3_plld_clocks_khz(&p, "xosc").contains(&50_000));
    }

    #[test]
    fn pllc_is_skipped_on_request_and_zero_is_none() {
        let mut p = pi3();
        p[5].rate_hz = 50_000_000;
        assert_eq!(dpi_clock_choice(&p, 50_000_000, true).unwrap().parent, 6);
        assert_eq!(dpi_clock_choice(&p, 50_000_000, false).unwrap().parent, 5);
        assert_eq!(dpi_clock_choice(&p, 0, false), None);
        assert_eq!(
            dpi_clock_choice(&[parent("gnd", 0)], 6_400_000, false),
            None
        );
    }

    #[test]
    fn an_error_of_the_whole_asked_clock_or_more_never_wins() {
        // 40 MHz for an asked 1 MHz clamps the divider at 15.996: about
        // 2.5 MHz, an error larger than 1 MHz, so no parent wins.
        let p = vec![parent("xosc", 40_000_000)];
        assert_eq!(dpi_clock_choice(&p, 1_000_000, false), None);
        // A parent at twice the clock divides by 2.0 with no error.
        let p = vec![parent("xosc", 2_000_000)];
        assert_eq!(
            dpi_clock_choice(&p, 1_000_000, false),
            Some(ClockChoice {
                parent: 0,
                divider: 2 * DIVIDER_ONE,
                rate_hz: 1_000_000
            })
        );
    }
}
