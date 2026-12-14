use neptron_types::{CrtRange, Modeline};

use super::clock::{inside, keeps_porches, keeps_range};

/// How far below the ideal horizontal total the search starts, and how far
/// above the total of the clamp it ends, in pixels. Each pixel of total
/// gives another field rate at a whole-kHz clock, so a few totals find
/// the field rate of Switchres to the millihertz; a range of one field
/// rate (`ntsc`) takes only that rate.
const HTOTAL_SEARCH_MARGIN: u64 = 8;

/// The most horizontal totals the search tries. A clamp of 10 % of a
/// 1920-pixel line is about 200 totals.
const HTOTAL_SEARCH_MAX: u64 = 1_024;

/// The share of the nominal time, in percent, that each horizontal porch
/// keeps: the floor of Switchres (`get_line_params`), of `whole_khz` and
/// of the validator.
const PORCH_MIN_PERCENT: u64 = 90;

/// The longest sync pulse, in percent of the nominal time, as `whole_khz`
/// keeps it.
const SYNC_MAX_PERCENT: u128 = 110;

/// The order of the search: outside the range, a missed single field
/// rate, the error of the active time in whole pixels, the field rate
/// error in millihertz, the error of the active time in picoseconds.
type Rank = (bool, bool, u64, u64, u64);

const PS_PER_S: u128 = 1_000_000_000_000;
const PS_PER_NS: u64 = 1_000;
const HZ_PER_KHZ: u64 = 1_000;

/// The mode with the console's active time, and whether the floors of the
/// porches cut that time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ConsoleMode {
    /// The corrected mode, with a whole-kHz clock.
    pub(crate) mode: Modeline,
    /// The active time of the console, in picoseconds.
    pub(crate) target_ps: u64,
    /// The active time of the corrected mode, in picoseconds.
    pub(crate) active_ps: u64,
    /// The console's time is longer than the porch floors of the range
    /// allow: the mode has the longest time they allow.
    pub(crate) clamped: bool,
}

/// The mode of Switchres with the active time of the console: the pixel
/// clock that gives `hactive` pixels the time `pclock` (`(numerator,
/// denominator)` hertz) asks for, at the line rate and the field rate of
/// Switchres.
///
/// The vertical timing stays. The sync keeps its time, and the centre of
/// the picture keeps its time after the leading edge of the sync, so only
/// the width changes. Each porch keeps at least 90 % of the nominal time
/// of `range`; a porch at its floor moves the picture by the least
/// amount. When the blank cannot hold both floors at the console's time,
/// the mode gets the longest active time that they allow.
///
/// The search tries each total from a little below the ideal one to a
/// little above the total of that longest time, with the whole-kHz clocks
/// next to the line rate of Switchres, and takes the first by: inside the
/// range, the exact field rate on a range of one field rate, the error of
/// the active time in whole pixels, the field rate error, the error of the
/// active time. The aim is the field rate of Switchres, clamped into the range.
/// A mode must keep the line rate and the field rate where Switchres has
/// them, the porches and the sync as `whole_khz` keeps them, and its field
/// rate within `REFRESH_MATCH_MHZ` of the aim. `None` when no total gives
/// such a mode.
///
/// `shift_ps` moves the centre of the picture by that time after the sync
/// edge: a positive time moves the picture to the right. The picture
/// position of the player uses it (`picture::adjusted`); the console step
/// gives 0.
pub(crate) fn console_line(
    mode: Modeline,
    range: &CrtRange,
    pclock: (u64, u64),
    field_match_mhz: u64,
    shift_ps: i64,
) -> Option<ConsoleMode> {
    let (num, den) = pclock;
    if mode.htotal == 0 || mode.vtotal == 0 || mode.pclock_hz == 0 || num == 0 || den == 0 {
        return None;
    }
    let before = u128::from(mode.pclock_hz);
    let htotal = u128::from(mode.htotal);
    let hactive = u128::from(mode.hactive);
    let target_ps = u64::try_from(hactive * PS_PER_S * u128::from(den) / u128::from(num)).ok()?;
    let sync_ps = u128::from(mode.hsync_end - mode.hsync_start) * PS_PER_S / before;
    // Twice the time from the leading edge of the sync to the centre of
    // the picture, so that half a pixel stays whole.
    let centre2_ps = (2 * u128::from(mode.htotal - mode.hsync_start) + hactive) * PS_PER_S / before;
    let centre2_ps =
        u128::try_from(i128::try_from(centre2_ps).ok()? + 2 * i128::from(shift_ps)).ok()?;
    let line_ps = htotal * PS_PER_S / before;
    let floors_ps = u128::from(min_ns(range.h_front_porch_ns) + min_ns(range.h_back_porch_ns))
        * u128::from(PS_PER_NS);
    let longest_ps = line_ps.saturating_sub(floors_ps + sync_ps);
    let clamped = u128::from(target_ps) > longest_ps;

    // The total at the console's time and at the longest time.
    let ideal = u128::from(num) * htotal / (u128::from(den) * before);
    let clamp = (hactive * line_ps)
        .checked_div(longest_ps)
        .map_or(ideal, |total| total + 1);
    let low = u64::try_from(ideal)
        .ok()?
        .saturating_sub(HTOTAL_SEARCH_MARGIN);
    let high = u64::try_from(ideal.max(clamp)).ok()? + HTOTAL_SEARCH_MARGIN;
    let high = high.min(low + HTOTAL_SEARCH_MAX).min(u64::from(u16::MAX));

    let want = mode
        .field_rate_mhz()
        .clamp(range.v_min_mhz, range.v_max_mhz.max(range.v_min_mhz));
    let single = range.v_min_mhz == range.v_max_mhz;
    let mut best: Option<(Rank, ConsoleMode)> = None;
    for total in low.max(u64::from(mode.hactive) + 3)..=high {
        let total = u16::try_from(total).ok()?;
        let scaled = before * u128::from(total);
        let below = scaled / (htotal * u128::from(HZ_PER_KHZ)) * u128::from(HZ_PER_KHZ);
        for clock in [below, below + u128::from(HZ_PER_KHZ)] {
            let Ok(pclock_hz) = u32::try_from(clock) else {
                continue;
            };
            if pclock_hz == 0 {
                continue;
            }
            let Some(next) = placed(mode, range, total, pclock_hz, sync_ps, centre2_ps) else {
                continue;
            };
            let error = next.field_rate_mhz().abs_diff(want);
            if error >= field_match_mhz
                || !keeps_range(&next, &mode, range)
                || !keeps_porches(&next, &mode, range)
            {
                continue;
            }
            let active_ps = active_ps(&next);
            let off_ps = active_ps.abs_diff(target_ps);
            let off_pixels = u128::from(off_ps) * u128::from(pclock_hz) / PS_PER_S;
            let key = (
                !inside(&next, range),
                single && error > 0,
                u64::try_from(off_pixels).unwrap_or(u64::MAX),
                error,
                off_ps,
            );
            if best.is_none_or(|(k, _)| key < k) {
                best = Some((
                    key,
                    ConsoleMode {
                        mode: next,
                        target_ps,
                        active_ps,
                        clamped,
                    },
                ));
            }
        }
    }
    best.map(|(_, found)| found)
}

/// The active time of `mode`, in picoseconds.
pub(crate) fn active_ps(mode: &Modeline) -> u64 {
    let ps = u128::from(mode.hactive) * PS_PER_S / u128::from(mode.pclock_hz.max(1));
    u64::try_from(ps).unwrap_or(u64::MAX)
}

/// The pixels of a line at a pixel clock that are not picture: the
/// shortest front and back porch, and the sync pulse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BlankPx {
    /// The shortest front porch: 90 % of the nominal time, rounded up.
    pub(crate) front_min: u128,
    /// The sync pulse.
    pub(crate) sync: u128,
    /// The shortest back porch: 90 % of the nominal time, rounded up.
    pub(crate) back_min: u128,
}

impl BlankPx {
    /// The pixels of the three, saturating.
    pub(crate) fn sum(&self) -> u128 {
        self.front_min
            .saturating_add(self.sync)
            .saturating_add(self.back_min)
    }
}

/// The blank of a line of `range` at `pclock_hz` with a sync pulse of
/// `sync_ps`: the sync at the nearest whole pixel, or one less when that
/// one is longer than the bound of `whole_khz` (110 % of the nominal time,
/// or `sync_ps` when that is longer), and never shorter than the floor of
/// the nominal time (90 %, as for a porch), at least 1 pixel.
pub(crate) fn blank_px(range: &CrtRange, pclock_hz: u32, sync_ps: u128) -> BlankPx {
    let clock = u128::from(pclock_hz);
    let floor = |ns: u32| {
        let ps = u128::from(min_ns(ns)) * u128::from(PS_PER_NS);
        (ps * clock).div_ceil(PS_PER_S)
    };
    let sync_max_ps =
        (u128::from(range.h_sync_ns) * SYNC_MAX_PERCENT / 100 * u128::from(PS_PER_NS)).max(sync_ps);
    let mut sync = ((sync_ps * clock + PS_PER_S / 2) / PS_PER_S).max(1);
    if sync > 1 && sync * PS_PER_S > sync_max_ps * clock {
        sync -= 1;
    }
    // The sync of Switchres can lie under the validator's floor once
    // rounded to the pixel of a fast clock: 17 pixels of 54 MHz are
    // 314.8 ns, under the 315 ns floor of a 350 ns sync.
    let sync = sync.max(floor(range.h_sync_ns));
    BlankPx {
        front_min: floor(range.h_front_porch_ns),
        sync,
        back_min: floor(range.h_back_porch_ns),
    }
}

/// The mode at `htotal` and `pclock_hz` with the sync of `sync_ps` and
/// the picture centre at `centre2_ps / 2` after the sync edge, moved to
/// keep each porch at its floor. `None` when the blank cannot hold both
/// floors and the sync.
pub(crate) fn placed(
    mode: Modeline,
    range: &CrtRange,
    htotal: u16,
    pclock_hz: u32,
    sync_ps: u128,
    centre2_ps: u128,
) -> Option<Modeline> {
    let clock = u128::from(pclock_hz);
    let pixels = |ps: u128| (ps * clock + PS_PER_S / 2) / PS_PER_S;
    let total = u128::from(htotal);
    let active = u128::from(mode.hactive);
    let BlankPx {
        front_min,
        sync,
        back_min,
    } = blank_px(range, pclock_hz, sync_ps);
    if active + front_min + sync + back_min > total {
        return None;
    }
    // From the centre: the sync starts `total + active / 2 - centre` after
    // the start of the picture, in pixels; twice it keeps the half.
    let start2 = (2 * total + active).checked_sub(pixels(centre2_ps))?;
    let start = start2.div_ceil(2);
    let start = start.max(active + front_min).min(total - back_min - sync);
    Some(Modeline {
        pclock_hz,
        hsync_start: u16::try_from(start).ok()?,
        hsync_end: u16::try_from(start + sync).ok()?,
        htotal,
        ..mode
    })
}

/// The floor of a nominal time, in nanoseconds: 90 %, rounded up, at
/// least 1.
fn min_ns(nominal_ns: u32) -> u64 {
    (u64::from(nominal_ns) * PORCH_MIN_PERCENT)
        .div_ceil(100)
        .max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `generic_15`.
    fn generic_15() -> CrtRange {
        CrtRange {
            h_min_mhz: 15_625_000,
            h_max_mhz: 15_750_000,
            v_min_mhz: 49_500,
            v_max_mhz: 65_000,
            h_front_porch_ns: 2_000,
            h_sync_ns: 4_700,
            h_back_porch_ns: 8_000,
            v_front_porch_ns: 64_000,
            v_sync_ns: 192_000,
            v_back_porch_ns: 1_024_000,
            hsync_positive: false,
            vsync_positive: false,
            progressive_lines_min: 192,
            progressive_lines_max: 288,
            interlaced_lines_min: 448,
            interlaced_lines_max: 576,
        }
    }

    /// The wide mode of a Mega Drive game on `generic_15` before the step:
    /// 1280 pixels over 48.9 µs of a 63.94 µs line, 59.922 Hz.
    fn md_1280() -> Modeline {
        Modeline {
            pclock_hz: 26_184_000,
            hactive: 1_280,
            hsync_start: 1_332,
            hsync_end: 1_455,
            htotal: 1_674,
            vactive: 224,
            vsync_start: 235,
            vsync_end: 240,
            vtotal: 261,
            interlace: false,
            doublescan: false,
            hsync_positive: false,
            vsync_positive: false,
        }
    }

    /// The Neo Geo mode on `generic_15` before the step: 1520 pixels at
    /// 30.989 MHz, 63.77 µs per line, 59.180 Hz.
    fn neogeo_1520() -> Modeline {
        Modeline {
            pclock_hz: 30_989_000,
            hactive: 1_520,
            hsync_start: 1_582,
            hsync_end: 1_728,
            htotal: 1_976,
            vactive: 224,
            vsync_start: 236,
            vsync_end: 242,
            vtotal: 265,
            interlace: false,
            doublescan: false,
            hsync_positive: false,
            vsync_positive: false,
        }
    }

    /// The time from the leading edge of the sync to the centre of the
    /// picture of `mode`, in picoseconds.
    fn centre_ps(mode: &Modeline) -> u64 {
        let pixels2 =
            2 * u128::from(mode.htotal.saturating_sub(mode.hsync_start)) + u128::from(mode.hactive);
        let ps = pixels2 * PS_PER_S / (2 * u128::from(mode.pclock_hz.max(1)));
        u64::try_from(ps).unwrap_or(u64::MAX)
    }

    fn sync_ps(m: &Modeline) -> u64 {
        u64::from(m.hsync_end - m.hsync_start) * 1_000_000_000_000 / u64::from(m.pclock_hz)
    }

    fn pixel_ps(m: &Modeline) -> u64 {
        1_000_000_000_000 / u64::from(m.pclock_hz)
    }

    #[test]
    fn a_mega_drive_gets_its_time_and_keeps_its_centre() {
        let before = md_1280();
        let got = console_line(before, &generic_15(), (6_711_647 * 1_280, 320), 5, 0).unwrap();
        let m = got.mode;
        assert!(!got.clamped);
        assert!(m.pclock_is_whole_khz());
        // 47.678 µs, within 0.05 %.
        assert_eq!(got.target_ps, 47_678_312);
        assert!(
            got.active_ps.abs_diff(got.target_ps) * 2_000 < got.target_ps,
            "{got:?}"
        );
        // The rates of Switchres stay.
        assert!(m.field_rate_mhz().abs_diff(before.field_rate_mhz()) <= 1);
        assert_eq!((m.hactive, m.vactive, m.vtotal), (1_280, 224, 261));
        assert_eq!((m.vsync_start, m.vsync_end), (235, 240));
        // The centre and the sync keep their times, within one pixel.
        assert!(centre_ps(&m).abs_diff(centre_ps(&before)) <= pixel_ps(&m));
        assert!(sync_ps(&m).abs_diff(sync_ps(&before)) <= pixel_ps(&m));
    }

    #[test]
    fn a_neo_geo_stops_at_the_floors_of_the_porches() {
        let before = neogeo_1520();
        let got = console_line(before, &generic_15(), (6_000_000 * 1_520, 304), 5, 0).unwrap();
        let m = got.mode;
        assert!(got.clamped);
        assert_eq!(got.target_ps, 50_666_666);
        // 50.07 µs: the longest time the porch floors of 1.8 and 7.2 µs
        // and the sync leave of the 63.77 µs line.
        assert!(
            (50_000_000..=50_100_000).contains(&got.active_ps),
            "{got:?}"
        );
        let ns = |px: u16| u64::from(px) * 1_000_000_000 / u64::from(m.pclock_hz);
        assert!(ns(m.hsync_start - m.hactive) >= 1_800);
        assert!(ns(m.htotal - m.hsync_end) >= 7_200);
        assert!(ns(m.htotal - m.hsync_end) < 7_200 + ns(2));
        assert!(m.field_rate_mhz().abs_diff(before.field_rate_mhz()) <= 1);
    }

    /// A Neo Geo set 320 pixels wide needs 53.33 µs at 6 MHz. The floors
    /// of the porches and the sync leave 50.05 µs of the line, so the
    /// picture is about 6 % narrower than on the console: a limit of the
    /// range, not of the step.
    #[test]
    fn a_320_neo_geo_stops_at_the_floors_of_the_porches() {
        let before = Modeline {
            pclock_hz: 26_094_000,
            hactive: 1_280,
            hsync_start: 1_332,
            hsync_end: 1_455,
            htotal: 1_664,
            ..neogeo_1520()
        };
        let got = console_line(before, &generic_15(), (6_000_000 * 1_280, 320), 5, 0).unwrap();
        let m = got.mode;
        assert!(got.clamped);
        assert_eq!(got.target_ps, 53_333_333);
        // About 50 µs: the longest time that the porch floors and the sync
        // leave of the line, at a whole-kHz clock whose pixel is 39 ns.
        assert!(
            (49_900_000..=50_100_000).contains(&got.active_ps),
            "{got:?}"
        );
        // About 6 % short: the screen gate measures -5.9 % on the glass.
        let short_permille = (got.target_ps - got.active_ps) * 1_000 / got.target_ps;
        assert!((60..=62).contains(&short_permille), "{got:?}");
        let ns = |px: u16| u64::from(px) * 1_000_000_000 / u64::from(m.pclock_hz);
        assert!(ns(m.hsync_start - m.hactive) >= 1_800);
        assert!(ns(m.htotal - m.hsync_end) >= 7_200);
        assert_eq!(m.hactive, 1_280);
        assert!(m.field_rate_mhz().abs_diff(before.field_rate_mhz()) <= 1);
    }

    #[test]
    fn a_shorter_time_widens_both_porches() {
        let before = md_1280();
        let m = console_line(before, &generic_15(), (6_711_647 * 1_280, 320), 5, 0)
            .unwrap()
            .mode;
        let ps = |px: u16, mode: &Modeline| {
            u64::from(px) * 1_000_000_000_000 / u64::from(mode.pclock_hz)
        };
        let front = |x: &Modeline| ps(x.hsync_start - x.hactive, x);
        let back = |x: &Modeline| ps(x.htotal - x.hsync_end, x);
        assert!(front(&m) > front(&before));
        assert!(back(&m) > back(&before));
    }

    #[test]
    fn no_mode_when_the_field_rate_cannot_stay() {
        // A match of 0 mHz cannot be met: the step gives up.
        assert_eq!(
            console_line(md_1280(), &generic_15(), (6_711_647 * 1_280, 320), 0, 0),
            None
        );
        assert_eq!(console_line(md_1280(), &generic_15(), (0, 1), 5, 0), None);
    }

    #[test]
    fn a_range_of_one_field_rate_keeps_it_exactly() {
        let ntsc = CrtRange {
            h_min_mhz: 15_734_260,
            h_max_mhz: 15_734_260,
            v_min_mhz: 59_940,
            v_max_mhz: 59_940,
            h_front_porch_ns: 1_500,
            h_back_porch_ns: 4_700,
            ..generic_15()
        };
        let before = Modeline {
            pclock_hz: 25_131_000,
            hactive: 1_600,
            hsync_start: 1_637,
            hsync_end: 1_755,
            htotal: 1_600 + 400,
            vtotal: 262,
            ..md_1280()
        };
        let before = Modeline {
            pclock_hz: u32::try_from(59_940u64 * 2_000 * 262 / 1_000).unwrap(),
            ..before
        };
        assert_eq!(before.field_rate_mhz(), 59_940);
        let got = console_line(before, &ntsc, (6_711_647 * 1_600, 320), 5, 0).unwrap();
        assert_eq!(got.mode.field_rate_mhz(), 59_940);
        assert!(
            got.active_ps.abs_diff(got.target_ps) * 500 < got.target_ps,
            "{got:?}"
        );
    }

    /// The 31 kHz range of `pstar` with a 350 ns sync: a Switchres sync of
    /// 320 ns is 17 pixels of 54 MHz, 314.8 ns, under the validator's
    /// 315 ns floor, so the blank takes 18.
    #[test]
    fn the_sync_never_lies_under_the_floor_of_the_validator() {
        let range = CrtRange {
            h_front_porch_ns: 170,
            h_sync_ns: 350,
            h_back_porch_ns: 5_500,
            ..generic_15()
        };
        let blank = blank_px(&range, 54_000_000, 320_000);
        assert_eq!(blank.sync, 18);
        assert!(blank.sync * PS_PER_S >= 315_000 * 54_000_000);
        assert_eq!(blank_px(&generic_15(), 54_000_000, 4_700_000).sync, 254);
    }
}
