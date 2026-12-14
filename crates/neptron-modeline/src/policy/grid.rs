use neptron_types::{
    CrtRange, GpuCaps, Modeline, MonitorKind, MonitorProfile, PIXEL_VALVE_INTERLACED_FRAMES_LINES,
    PclockGrid,
};

use super::REFRESH_MATCH_MHZ;
use super::clock::{inside, line_band};
use super::console_line::{active_ps, blank_px, placed};
use super::picture::v_min_ns;

/// The field rate from which an interlaced mode on a grid gets the
/// 525-line frame, in millihertz; below it, the 625-line frame.
const FIELD_RATE_525_MIN_MHZ: u64 = 55_000;

/// How many steps of total on each side of the nearest one the policy
/// tries when the nearest leaves the range or the porches.
const HTOTAL_TRIES: u16 = 4;

/// How many lines on each side of the lines of Switchres the policy tries
/// for a progressive mode on a grid: each line moves the field rate by
/// about 0.4 %, so two reach a rate between two totals.
const VTOTAL_TRIES: i16 = 2;

/// The lines of an interlaced frame that make one line of each field.
const FRAME_LINES_PER_FIELD_LINE: u16 = 2;

const PS_PER_S: u128 = 1_000_000_000_000;
const PS_PER_NS: u128 = 1_000;
const MILLI: u64 = 1_000;

/// The CRT `profile` has a line rate and a field rate that the clock grid
/// of `caps` can make: a grid clock and a whole total give a line rate
/// inside a range, and a whole number of lines gives a field rate inside
/// it, progressive or, when `caps` sends interlace, in a frame of the
/// pixel valve. Always true for an output with no grid and for a profile
/// that is not a CRT.
///
/// The Screen type row offers no preset for which this is false: the policy
/// finds no mode for any game on it. A one-rate preset (`ntsc`, `pal`)
/// is the usual case, as its band of line rates is a few millihertz wide.
pub fn grid_has_mode(profile: &MonitorProfile, caps: &GpuCaps) -> bool {
    let (Some(grid), MonitorKind::Crt { ranges }) = (caps.pclock_grid, &profile.kind) else {
        return true;
    };
    ranges.iter().any(|range| {
        grid.clocks_khz()
            .iter()
            .any(|&khz| clock_has_mode(khz, range, caps.interlace))
    })
}

/// A mode on the clock grid, and the active time it aims for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GridMode {
    /// The mode: a grid clock, its total, and the active pixels nearest
    /// the aim.
    pub(crate) mode: Modeline,
    /// The active time the mode aims for, in picoseconds.
    pub(crate) target_ps: u64,
    /// The active time of the mode, in picoseconds.
    pub(crate) active_ps: u64,
    /// The aim is longer than the porch floors of the range allow: the
    /// mode has the longest time they allow.
    pub(crate) clamped: bool,
    /// The sync and the picture centre that every layout of the mode keeps.
    pub(crate) shape: LineShape,
}

/// The sync pulse and the picture centre of a line, as times: a grid mode
/// keeps those of the mode of Switchres, as the console step does on an
/// output with no grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LineShape {
    /// The sync pulse, in picoseconds.
    sync_ps: u128,
    /// Twice the time from the leading edge of the sync to the centre of
    /// the picture, in picoseconds, so that half a pixel stays whole.
    centre2_ps: u128,
}

impl LineShape {
    /// The shape of `mode`, or `None` for a mode with no clock or a sync
    /// outside the line.
    pub(crate) fn of(mode: &Modeline) -> Option<Self> {
        let clock = u128::from(mode.pclock_hz);
        if clock == 0 {
            return None;
        }
        let sync = u128::from(mode.hsync_end.checked_sub(mode.hsync_start)?);
        let after = u128::from(mode.htotal.checked_sub(mode.hsync_start)?);
        Some(Self {
            sync_ps: sync * PS_PER_S / clock,
            centre2_ps: (2 * after + u128::from(mode.hactive)) * PS_PER_S / clock,
        })
    }
}

/// The mode of Switchres moved onto the grid. The active lines stay (an
/// interlaced mode first takes [`interlace_form`]); the clock, the total,
/// the active pixels and, for a progressive mode, the number of lines are
/// new:
///
/// - The clock is the highest of the grid whose active pixels for
///   `target_ps` fit `max_width`. A faster clock gives finer pixels, finer
///   steps of the picture position and of the field rate, and no cliff: the
///   clock follows the picture, not the line rate of the mode.
/// - The lines are those of Switchres, or up to [`VTOTAL_TRIES`] more or
///   fewer for a progressive mode ([`with_vtotal`]); an interlaced mode
///   keeps the frame of the pixel valve. For each, the total is the one
///   nearest the field rate of Switchres (an even one for an interlaced
///   mode), up to [`HTOTAL_TRIES`] steps away, with the line rate and the
///   field rate inside `range`, and for other lines than those of
///   Switchres each vertical porch at its floor. The
///   pair nearest the field rate of Switchres wins; on a tie, the lines of
///   Switchres.
/// - The active pixels give `target_ps` to the nearest pixel, or the most
///   that the porch floors allow. The sync and the picture centre keep the
///   times of Switchres, and each porch keeps its floor ([`placed`]).
///
/// `None` when no clock and total give such a mode, or the interlaced form
/// does not fit.
pub(crate) fn onto_grid(
    switchres: Modeline,
    grid: &PclockGrid,
    range: &CrtRange,
    target_ps: u64,
    max_width: u16,
) -> Option<GridMode> {
    let shape = LineShape::of(&switchres)?;
    let mode = if switchres.interlace {
        interlace_form(switchres)?
    } else {
        switchres
    };
    let fields: u64 = if mode.interlace { 2 } else { 1 };
    let step = total_step(&mode);
    // The aim is the field rate of Switchres: the interlaced form changes
    // the number of lines and not the clock, so its own rate is off.
    let field_mhz = switchres.field_rate_mhz();
    if field_mhz == 0 || mode.vtotal == 0 {
        return None;
    }
    let tries = if mode.interlace { 0 } else { VTOTAL_TRIES };
    let lines: Vec<(u16, Modeline)> = (-tries..=tries)
        .filter_map(|delta| Some((delta.unsigned_abs(), with_vtotal(mode, delta)?)))
        .collect();
    for &khz in grid.clocks_khz().iter().rev() {
        let Ok(pclock_hz) = u32::try_from(u64::from(khz) * MILLI) else {
            continue;
        };
        let best = lines
            .iter()
            .flat_map(|&(away, lined)| {
                // Below 2^32 * 10^3 * 2, so the product fits a u64.
                let exact =
                    u64::from(pclock_hz) * MILLI * fields / (u64::from(lined.vtotal) * field_mhz);
                let nearest = u16::try_from(exact).ok();
                nearest
                    .into_iter()
                    .flat_map(move |nearest| totals(nearest, step))
                    // No width cut here: a clock whose picture is wider
                    // than the GPU gives way to a slower one instead.
                    .filter_map(move |htotal| {
                        layout(
                            lined,
                            range,
                            shape,
                            pclock_hz,
                            htotal,
                            target_ps,
                            0,
                            u16::MAX,
                        )
                    })
                    // The lines of Switchres keep their porches as before;
                    // only lines added or taken must show their floors.
                    .filter(move |found| {
                        found.mode.hactive <= max_width
                            && inside(&found.mode, range)
                            && (away == 0 || vertical_floors_hold(&found.mode, range))
                    })
                    .map(move |found| (found, away))
            })
            .min_by_key(|(found, away)| (found.mode.field_rate_mhz().abs_diff(field_mhz), *away));
        if let Some((found, _)) = best {
            return Some(found);
        }
    }
    None
}

/// The progressive `mode` with `delta` lines more (or fewer), taken from
/// the vertical blank: half of them, rounded toward zero, from the front
/// porch and the rest from the back porch, so the sync and the active
/// lines keep their place in the frame to half a line and the picture
/// stays centred. `None` when a porch would have no line.
fn with_vtotal(mode: Modeline, delta: i16) -> Option<Modeline> {
    // The back porch takes `delta - front_delta` through the new total.
    let front_delta = delta / 2;
    let move_by = |lines: u16, by: i16| lines.checked_add_signed(by);
    let vsync_start = move_by(mode.vsync_start, front_delta)?;
    let vsync_end = move_by(mode.vsync_end, front_delta)?;
    let vtotal = move_by(mode.vtotal, delta)?;
    let next = Modeline {
        vsync_start,
        vsync_end,
        vtotal,
        ..mode
    };
    (vsync_start > next.vactive && vtotal > vsync_end).then_some(next)
}

/// Each vertical porch of `mode` holds at least the time the validator
/// takes for it on `range` ([`v_min_ns`]).
fn vertical_floors_hold(mode: &Modeline, range: &CrtRange) -> bool {
    if mode.pclock_hz == 0 {
        return false;
    }
    let units: u64 = if mode.interlace { 2 } else { 1 };
    let line_ps = u128::from(mode.htotal) * PS_PER_S / u128::from(mode.pclock_hz);
    let Ok(line_ns) = u64::try_from(line_ps / PS_PER_NS) else {
        return false;
    };
    let held = |porch_units: u16, nominal_ns: u32| {
        u64::from(porch_units) * line_ns / units >= v_min_ns(u64::from(nominal_ns), line_ns)
    };
    held(
        mode.vsync_start.saturating_sub(mode.vactive),
        range.v_front_porch_ns,
    ) && held(
        mode.vtotal.saturating_sub(mode.vsync_end),
        range.v_back_porch_ns,
    )
}

/// `mode` at `pclock_hz` and `htotal` with the active pixels nearest
/// `target_ps`, or the most that the porch floors of `range` and
/// `max_width` allow, the sync of `shape`, and the picture centre of
/// `shape` moved by `shift_ps` (positive: to the right), held so each
/// porch keeps its floor. `None` when the line has no room for one active
/// pixel.
#[expect(
    clippy::too_many_arguments,
    reason = "the line, its shape, the clock, the total, the aim, the shift and the widest mode are each one input of the layout"
)]
pub(crate) fn layout(
    mode: Modeline,
    range: &CrtRange,
    shape: LineShape,
    pclock_hz: u32,
    htotal: u16,
    target_ps: u64,
    shift_ps: i64,
    max_width: u16,
) -> Option<GridMode> {
    let clock = u128::from(pclock_hz);
    let blank = blank_px(range, pclock_hz, shape.sync_ps);
    let room = u128::from(htotal)
        .checked_sub(blank.sum())?
        .min(u128::from(max_width));
    let want = (u128::from(target_ps) * clock + PS_PER_S / 2) / PS_PER_S;
    let hactive = u16::try_from(want.min(room)).ok().filter(|&px| px > 0)?;
    let centre2 = i128::try_from(shape.centre2_ps).ok()? + 2 * i128::from(shift_ps);
    let centre2_ps = u128::try_from(centre2).ok()?;
    let next = placed(
        Modeline { hactive, ..mode },
        range,
        htotal,
        pclock_hz,
        shape.sync_ps,
        centre2_ps,
    )?;
    Some(GridMode {
        mode: next,
        target_ps,
        active_ps: active_ps(&next),
        clamped: want > room,
        shape,
    })
}

/// The picture time of `range` on the line of `mode`: the line less the
/// nominal porches and sync, in picoseconds. The aim of a game with no
/// console timing. The active time of `mode` when the nominal blank fills
/// the line.
pub(crate) fn nominal_picture_ps(mode: &Modeline, range: &CrtRange) -> u64 {
    let line_ps = u128::from(mode.htotal) * PS_PER_S / u128::from(mode.pclock_hz.max(1));
    let blank_ps = (u128::from(range.h_front_porch_ns)
        + u128::from(range.h_sync_ns)
        + u128::from(range.h_back_porch_ns))
        * PS_PER_NS;
    match line_ps.checked_sub(blank_ps).filter(|&ps| ps > 0) {
        Some(ps) => u64::try_from(ps).unwrap_or(u64::MAX),
        None => active_ps(mode),
    }
}

/// How near the field rate of a grid mode must come to the aim, and how
/// far the game speed may move before the policy calls it a change:
/// [`REFRESH_MATCH_MHZ`] and half a step of the total. One pixel of total
/// (two for an interlaced mode) moves the rate by 9 to 150 mHz, so the
/// nearest total can miss the aim by half of that.
pub(crate) fn match_mhz(mode: &Modeline) -> u64 {
    if mode.htotal == 0 {
        return REFRESH_MATCH_MHZ;
    }
    let step = if mode.interlace {
        u64::from(FRAME_LINES_PER_FIELD_LINE)
    } else {
        1
    };
    REFRESH_MATCH_MHZ + mode.field_rate_mhz() * step / (2 * u64::from(mode.htotal))
}

/// The match of the grid mode `mode` on `range` for the aim `target_mhz`:
/// [`match_mhz`], or [`REFRESH_MATCH_MHZ`] and one full step of the total
/// when the total nearest the aim puts the line rate outside the band of
/// `range`. The band does not move, so the nearest total inside it is the
/// best the output can do, and it can miss the aim by up to one step.
pub(crate) fn edge_match_mhz(mode: &Modeline, range: &CrtRange, target_mhz: u64) -> u64 {
    if mode.htotal == 0 || !nearest_total_leaves_band(mode, range, target_mhz) {
        return match_mhz(mode);
    }
    REFRESH_MATCH_MHZ + mode.field_rate_mhz() * u64::from(total_step(mode)) / u64::from(mode.htotal)
}

/// The interlaced grid mode `mode` cannot reach `target_mhz` with any
/// total, and the rate it reaches is near enough to take: its frame of the
/// pixel valve (525 or 625 lines) at the line rates of the band of `range`
/// gives only field rates above or below the aim. A 625-line frame at
/// 15.625 kHz or more is 50.000 Hz or more, so a PAL game at 49.761 Hz
/// takes the rate the frame reaches, a speed change of 0.48 %.
///
/// False when `target_mhz` is outside the field rates of `range`, or when
/// the nearest rate the frame reaches is more than
/// [`FRAME_RATE_CHANGE_MAX_PPM`] away: such a game is not a near miss of
/// the frame, and the refresh check refuses the mode as before.
pub(crate) fn frame_cannot_reach(mode: &Modeline, range: &CrtRange, target_mhz: u64) -> bool {
    if !mode.interlace || mode.vtotal == 0 {
        return false;
    }
    if !(range.v_min_mhz..=range.v_max_mhz).contains(&target_mhz) {
        return false;
    }
    let (low, high) = line_band(range, target_mhz);
    let field =
        |line_mhz: u64| line_mhz * u64::from(FRAME_LINES_PER_FIELD_LINE) / u64::from(mode.vtotal);
    let reached = if target_mhz < field(low) {
        field(low)
    } else if target_mhz > field(high) {
        field(high)
    } else {
        return false;
    };
    let bound = target_mhz * FRAME_RATE_CHANGE_MAX_PPM / PPM;
    reached.abs_diff(target_mhz) <= bound
}

/// The largest speed change that an interlaced frame of the pixel valve
/// may give a game whose rate it cannot reach, in parts per million: 1 %.
/// 576i for a 49.76 Hz game is 0.48 %.
pub(crate) const FRAME_RATE_CHANGE_MAX_PPM: u64 = 10_000;

const PPM: u64 = 1_000_000;

/// One step of total: one pixel, or two for an interlaced mode, whose
/// total is even.
fn total_step(mode: &Modeline) -> u16 {
    if mode.interlace {
        FRAME_LINES_PER_FIELD_LINE
    } else {
        1
    }
}

/// The total nearest `target_mhz` at the clock and the lines of `mode`
/// (an even one for an interlaced mode) gives a line rate outside the
/// band of `range`.
fn nearest_total_leaves_band(mode: &Modeline, range: &CrtRange, target_mhz: u64) -> bool {
    let fields_per_frame: u64 = if mode.interlace { 2 } else { 1 };
    let step = u64::from(total_step(mode));
    let den = u64::from(mode.vtotal) * target_mhz;
    if den == 0 {
        return false;
    }
    // Below 2^32 * 10^3 * 2, so the product fits a u64.
    let num = u64::from(mode.pclock_hz) * MILLI * fields_per_frame;
    let below = (num / den) / step * step;
    let field = |htotal: u64| {
        num.checked_div(htotal * u64::from(mode.vtotal))
            .unwrap_or(0)
    };
    let nearest = [below, below + step]
        .into_iter()
        .filter(|&h| h > 0)
        .min_by_key(|&h| field(h).abs_diff(target_mhz));
    let Some(htotal) = nearest else {
        return false;
    };
    let line_mhz = u64::from(mode.pclock_hz) * MILLI / htotal;
    let (low, high) = line_band(range, target_mhz);
    !(low..=high).contains(&line_mhz)
}

/// The interlaced `mode` in the form that the pixel valve sends as a 2:1
/// interlace: 525 lines at 55 Hz or more, else 625; the sync start on an
/// even line, at least one line per field after the active lines; the
/// sync length of `mode` rounded up to an even number of lines, so each
/// field keeps at least the sync of the mode; the lines added to or taken
/// from the back porch. `None` for an odd number of active lines, more
/// active lines than the frame holds, or a sync that leaves no back porch.
pub(crate) fn interlace_form(mode: Modeline) -> Option<Modeline> {
    let pair = FRAME_LINES_PER_FIELD_LINE;
    if !mode.vactive.is_multiple_of(pair) {
        return None;
    }
    let lines = if mode.field_rate_mhz() >= FIELD_RATE_525_MIN_MHZ {
        525
    } else {
        625
    };
    let (vtotal, active_max) = PIXEL_VALVE_INTERLACED_FRAMES_LINES
        .into_iter()
        .find(|(total, _)| *total == lines)?;
    if mode.vactive > active_max {
        return None;
    }
    let sync = mode.vsync_end.saturating_sub(mode.vsync_start).max(pair);
    let sync = sync.checked_add(sync % pair)?;
    let start = mode.vsync_start.checked_add(mode.vsync_start % pair)?;
    let vsync_start = start.max(mode.vactive.checked_add(pair)?);
    let vsync_end = vsync_start.checked_add(sync)?;
    if vsync_end.checked_add(pair)? >= vtotal {
        return None;
    }
    Some(Modeline {
        vsync_start,
        vsync_end,
        vtotal,
        ..mode
    })
}

/// Some total and number of lines at the clock of `khz` give a mode with
/// its line rate and its field rate inside `range` ([`inside`]).
fn clock_has_mode(khz: u32, range: &CrtRange, interlace: bool) -> bool {
    let Ok(pclock_hz) = u32::try_from(u64::from(khz) * MILLI) else {
        return false;
    };
    let clock_mhz = u64::from(pclock_hz) * MILLI;
    // The validator takes a line rate down to one field rate under
    // `h_min_mhz`, never above `h_max_mhz`.
    let low = range
        .h_min_mhz
        .min(range.h_max_mhz.saturating_sub(range.v_max_mhz))
        .max(1);
    let high = range.h_max_mhz.max(1);
    let first = u16::try_from(clock_mhz / high).unwrap_or(u16::MAX);
    let last = u16::try_from(clock_mhz.div_ceil(low)).unwrap_or(u16::MAX);
    let probe = |htotal, vtotal, interlace| Modeline {
        pclock_hz,
        hactive: 0,
        hsync_start: 0,
        hsync_end: 0,
        htotal,
        vactive: 0,
        vsync_start: 0,
        vsync_end: 0,
        vtotal,
        interlace,
        doublescan: false,
        hsync_positive: false,
        vsync_positive: false,
    };
    (first.max(1)..=last).any(|htotal| {
        let line_mhz = clock_mhz / u64::from(htotal);
        let progressive = range.progressive_lines_max > 0 && {
            let fewest = u16::try_from(line_mhz / range.v_max_mhz.max(1)).unwrap_or(u16::MAX);
            let most = u16::try_from(line_mhz.div_ceil(range.v_min_mhz.max(1))).unwrap_or(u16::MAX);
            (fewest.max(range.progressive_lines_min.saturating_add(1))..=most)
                .any(|vtotal| inside(&probe(htotal, vtotal, false), range))
        };
        let interlaced = interlace
            && range.interlaced_lines_max > 0
            && PIXEL_VALVE_INTERLACED_FRAMES_LINES
                .into_iter()
                .filter(|&(_, active_max)| active_max >= range.interlaced_lines_min)
                .any(|(vtotal, _)| inside(&probe(htotal & !1, vtotal, true), range));
        progressive || interlaced
    })
}

/// `nearest`, then `step` more and less, up to [`HTOTAL_TRIES`] steps, each
/// total even when `step` is 2.
fn totals(nearest: u16, step: u16) -> Vec<u16> {
    let start = if step == FRAME_LINES_PER_FIELD_LINE {
        nearest & !1
    } else {
        nearest
    };
    let mut out = vec![start];
    for n in 1..=HTOTAL_TRIES {
        out.extend(start.checked_add(n * step));
        out.extend(start.checked_sub(n * step));
    }
    out
}

#[cfg(test)]
mod tests;
