use neptron_types::{CrtRange, Modeline, Rect};

use super::REFRESH_MATCH_MHZ;
use super::console_line::{active_ps, console_line};
use super::grid::{GridMode, layout};
use super::placement::Placement;

/// The most steps on each axis, for each level and for the sum of the
/// levels. On the width it is 10 % of the nominal picture time of a range.
pub const PICTURE_STEPS_MAX: i16 = 20;

/// One horizontal step and one width step, in thousandths of the nominal
/// picture time of the range (owner, OP-123: about 0.5 % of the width).
pub const PICTURE_STEP_PER_MILLE: u64 = 5;

/// One horizontal step on a TV, in samples of the 720-sample line: 0.5 %
/// of the 704 samples of a 4:3 picture is 3.5 samples, and a whole sample
/// keeps the filter of the placement.
pub const TV_POSITION_STEP_SAMPLES: u32 = 4;

const PS_PER_NS: u64 = 1_000;
const PS_PER_S_MHZ: u128 = 1_000_000_000_000_000;
const PS_PER_S: u64 = 1_000_000_000_000;
const PER_MILLE: u64 = 1_000;
const PERCENT: u64 = 100;
const PORCH_MIN_PERCENT: u64 = 90;

/// The picture position and width that the player asks for, in steps:
/// the sum of the monitor, system and game levels (OP-123).
///
/// `h` moves the picture to the right by one horizontal step each, `v`
/// moves it down by one line each, and `width` makes it wider by one width
/// step each. Negative values go the other way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct PictureAdjust {
    /// Horizontal steps, to the right.
    pub h: i16,
    /// Lines, down.
    pub v: i16,
    /// Width steps, wider.
    pub width: i16,
}

/// One axis of the picture adjustment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PictureAxis {
    /// The horizontal position.
    H,
    /// The vertical position.
    V,
    /// The width.
    Width,
}

/// What the mode gave for the adjustment that the settings ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct PictureOutcome {
    /// The sum of the levels, each axis held to [`PICTURE_STEPS_MAX`]. A
    /// TV asks no width, and a flat panel asks nothing.
    pub asked: PictureAdjust,
    /// The steps that the mode has, rounded to the nearest step. An axis
    /// below `asked` stopped at a limit of the monitor profile.
    pub got: PictureAdjust,
}

impl PictureAdjust {
    /// No adjustment.
    pub const ZERO: PictureAdjust = PictureAdjust {
        h: 0,
        v: 0,
        width: 0,
    };

    /// The sum of `levels`, each axis held to [`PICTURE_STEPS_MAX`].
    pub fn sum(levels: &[PictureAdjust]) -> PictureAdjust {
        let add = |axis: fn(&PictureAdjust) -> i16| {
            let total: i32 = levels.iter().map(|l| i32::from(axis(l))).sum();
            hold(total)
        };
        PictureAdjust {
            h: add(|l| l.h),
            v: add(|l| l.v),
            width: add(|l| l.width),
        }
    }

    /// Each axis held to [`PICTURE_STEPS_MAX`].
    pub fn held(self) -> PictureAdjust {
        PictureAdjust::sum(&[self])
    }

    /// The value on `axis`.
    pub fn get(self, axis: PictureAxis) -> i16 {
        match axis {
            PictureAxis::H => self.h,
            PictureAxis::V => self.v,
            PictureAxis::Width => self.width,
        }
    }

    /// The adjustment with `value` on `axis`.
    pub fn with(self, axis: PictureAxis, value: i16) -> PictureAdjust {
        match axis {
            PictureAxis::H => PictureAdjust { h: value, ..self },
            PictureAxis::V => PictureAdjust { v: value, ..self },
            PictureAxis::Width => PictureAdjust {
                width: value,
                ..self
            },
        }
    }
}

impl PictureOutcome {
    /// True when the mode stops short of the asked value on `axis`.
    pub fn at_limit(&self, axis: PictureAxis) -> bool {
        self.asked.get(axis) != self.got.get(axis)
    }
}

/// The rule of a press on the picture position screen (OP-123): true when
/// the press must not apply and the screen shows "Limit of this screen".
///
/// `before` is the sum of the levels before the press, and `after` the
/// outcome of the mode with the sum after it. The press stops when the
/// sum does not change (it is at [`PICTURE_STEPS_MAX`]), or when it asks
/// more steps on `axis` and the mode stops short on that axis. A press back
/// towards 0 always applies, so a sum that another mode clamps can always
/// come back.
pub fn press_stops(before: PictureAdjust, after: &PictureOutcome, axis: PictureAxis) -> bool {
    let asked = after.asked.get(axis);
    let was = before.held().get(axis);
    let away = asked.unsigned_abs() > was.unsigned_abs();
    asked == was || (away && after.at_limit(axis))
}

/// One horizontal step and one width step on `range`, in picoseconds:
/// [`PICTURE_STEP_PER_MILLE`] of the nominal picture time, the shortest
/// line of the range less its nominal porches and sync.
pub fn h_step_ps(range: &CrtRange) -> u64 {
    let line_ps = PS_PER_S_MHZ / u128::from(range.h_max_mhz.max(1));
    let blank_ps = u128::from(
        (u64::from(range.h_front_porch_ns)
            + u64::from(range.h_sync_ns)
            + u64::from(range.h_back_porch_ns))
            * PS_PER_NS,
    );
    let active = line_ps.saturating_sub(blank_ps);
    u64::try_from(active * u128::from(PICTURE_STEP_PER_MILLE) / u128::from(PER_MILLE))
        .unwrap_or(u64::MAX)
        .max(1)
}

/// The CRT mode `base` with the picture position and width of `asked`.
///
/// The width step asks the console step ([`console_line`]) for the active
/// time of `base` plus `width` steps, and the horizontal step moves the
/// centre of the picture after the sync edge by `h` steps. That step keeps
/// the line rate, the field rate within [`REFRESH_MATCH_MHZ`], the sync
/// time and each porch at 90 % of its nominal time at least: past a limit
/// the mode gets the nearest time that the porches allow. The vertical
/// step moves the vertical sync inside the blank by whole lines, while
/// each vertical porch keeps the shortest time of the validator. The
/// active pixels and lines never change, so a game pixel keeps its whole
/// number of mode pixels.
pub(crate) fn adjusted(
    base: Modeline,
    range: &CrtRange,
    asked: PictureAdjust,
) -> (Modeline, PictureOutcome) {
    let asked = asked.held();
    let mut mode = base;
    let mut got = PictureAdjust::ZERO;
    if (asked.h != 0 || asked.width != 0) && base.pclock_hz > 0 && base.hactive > 0 {
        let step = i128::from(h_step_ps(range));
        let before = i128::from(active_ps(&base));
        let target = before + i128::from(asked.width) * step;
        let shift = i64::try_from(i128::from(asked.h) * step).unwrap_or(0);
        let found = u64::try_from(target).ok().filter(|t| *t > 0).and_then(|t| {
            let num = u64::from(base.hactive) * PS_PER_S;
            console_line(base, range, (num, t), REFRESH_MATCH_MHZ, shift)
        });
        if let Some(found) = found {
            mode = found.mode;
            got.width = steps(i128::from(found.active_ps) - before, step);
            got.h = steps(centre_ps(&mode) - centre_ps(&base), step);
        }
    }
    let (mode, v) = shift_v(mode, range, asked.v);
    got.v = v;
    (mode, PictureOutcome { asked, got })
}

/// The grid mode `base` with the picture position and width of `asked`.
///
/// The clock, the total, the line rate and the field rate stay: they are
/// the grid's. The width step changes the active pixels to the time of
/// `base` plus `width` steps, to the nearest pixel, and the horizontal
/// step moves whole pixels between the front and the back porch to put the
/// centre of the picture `h` steps later after the sync edge. Each porch
/// keeps 90 % of its nominal time at least, and the active time stops at
/// the longest the floors allow, the limits of [`adjusted`]. The vertical
/// step is that of [`adjusted`]. The game is scaled across into the active
/// pixels, so no game pixel needs a whole number of mode pixels here. The
/// active pixels never pass `max_width`.
pub(crate) fn grid_adjusted(
    base: &GridMode,
    range: &CrtRange,
    asked: PictureAdjust,
    max_width: u16,
) -> (Modeline, PictureOutcome) {
    let asked = asked.held();
    let mut mode = base.mode;
    let mut got = PictureAdjust::ZERO;
    if asked.h != 0 || asked.width != 0 {
        let step = i128::from(h_step_ps(range));
        let before = i128::from(base.active_ps);
        let target = before + i128::from(asked.width) * step;
        let shift = i64::try_from(i128::from(asked.h) * step).unwrap_or(0);
        let found = u64::try_from(target).ok().filter(|t| *t > 0).and_then(|t| {
            layout(
                base.mode,
                range,
                base.shape,
                base.mode.pclock_hz,
                base.mode.htotal,
                t,
                shift,
                max_width,
            )
        });
        if let Some(found) = found {
            mode = found.mode;
            got.width = steps(i128::from(found.active_ps) - before, step);
            got.h = steps(centre_ps(&mode) - centre_ps(&base.mode), step);
        }
    }
    let (mode, v) = shift_v(mode, range, asked.v);
    got.v = v;
    (mode, PictureOutcome { asked, got })
}

/// The TV placement with the picture position of `asked`: the picture
/// moves by [`TV_POSITION_STEP_SAMPLES`] per horizontal step and by one
/// line per vertical step, and stops at the edges of the active area. A TV
/// mode is fixed by its standard, so its timing never changes, and the
/// width is not adjusted.
pub(crate) fn tv_adjusted(
    placement: Placement,
    mode: &Modeline,
    asked: PictureAdjust,
) -> (Placement, PictureOutcome) {
    let asked = PictureAdjust {
        width: 0,
        ..asked.held()
    };
    let (dest, got) = tv_rect(placement.dest, mode, asked);
    (
        Placement { dest, ..placement },
        PictureOutcome { asked, got },
    )
}

/// `rect` in the TV `mode` moved by the steps of `asked`, inside the active
/// area, and the steps it moved. One line is two lines of an interlaced
/// mode, so the field order stays. The width is ignored.
pub fn tv_rect(rect: Rect, mode: &Modeline, asked: PictureAdjust) -> (Rect, PictureAdjust) {
    let unit_y = if mode.interlace { 2 } else { 1 };
    let (x, h) = moved(
        rect.x,
        rect.w,
        u32::from(mode.hactive),
        asked.h,
        TV_POSITION_STEP_SAMPLES,
    );
    let (y, v) = moved(rect.y, rect.h, u32::from(mode.vactive), asked.v, unit_y);
    (Rect { x, y, ..rect }, PictureAdjust { h, v, width: 0 })
}

/// `start` moved by `steps` of `unit`, as far as the span of `size` stays
/// inside `0..limit`, and the whole steps it moved.
fn moved(start: i32, size: u32, limit: u32, steps: i16, unit: u32) -> (i32, i16) {
    let unit = i64::from(unit.max(1));
    let start64 = i64::from(start);
    let room = if steps >= 0 {
        i64::from(limit) - i64::from(size) - start64
    } else {
        start64
    };
    let most = (room.max(0) / unit).min(i64::from(steps.unsigned_abs()));
    let signed = if steps >= 0 { most } else { -most };
    let start = i32::try_from(start64 + signed * unit).unwrap_or(start);
    (start, i16::try_from(signed).unwrap_or(0))
}

/// The time from the leading edge of the horizontal sync to the centre of
/// the picture of the next line, in picoseconds.
fn centre_ps(mode: &Modeline) -> i128 {
    let pixels2 =
        2 * u128::from(mode.htotal.saturating_sub(mode.hsync_start)) + u128::from(mode.hactive);
    let ps = pixels2 * u128::from(PS_PER_S) / (2 * u128::from(mode.pclock_hz.max(1)));
    i128::try_from(ps).unwrap_or(i128::MAX)
}

/// `time` in whole steps of `step`, the nearest.
fn steps(time: i128, step: i128) -> i16 {
    let step = step.max(1);
    let half = step / 2;
    let whole = if time >= 0 {
        (time + half) / step
    } else {
        -((-time + half) / step)
    };
    i16::try_from(whole).unwrap_or(0)
}

fn hold(total: i32) -> i16 {
    let max = i32::from(PICTURE_STEPS_MAX);
    // Inside `-max..=max`, so it fits an `i16`.
    i16::try_from(total.clamp(-max, max)).unwrap_or(0)
}

/// `mode` with its vertical sync moved by `lines` scan lines (positive:
/// earlier, so the picture moves down), as far as each vertical porch
/// keeps the shortest time of the validator, and the lines it moved.
fn shift_v(mode: Modeline, range: &CrtRange, lines: i16) -> (Modeline, i16) {
    if lines == 0 || mode.pclock_hz == 0 || mode.htotal == 0 {
        return (mode, 0);
    }
    // One vertical unit of an interlaced mode is half a scan line.
    let unit: u16 = if mode.interlace { 2 } else { 1 };
    let line_ps = u64::from(mode.htotal) * PS_PER_S / u64::from(mode.pclock_hz);
    let unit_ps = line_ps / u64::from(unit);
    let front = mode.vsync_start.saturating_sub(mode.vactive);
    let back = mode.vtotal.saturating_sub(mode.vsync_end);
    let line_ns = line_ps / PS_PER_NS;
    let room = |units: u16, nominal_ns: u32| {
        let min_ps = v_min_ns(u64::from(nominal_ns), line_ns) * PS_PER_NS;
        let needed = u16::try_from(min_ps.div_ceil(unit_ps.max(1))).unwrap_or(u16::MAX);
        units.saturating_sub(needed) / unit
    };
    let most = if lines > 0 {
        room(front, range.v_front_porch_ns)
    } else {
        room(back, range.v_back_porch_ns)
    };
    let moved = most.min(lines.unsigned_abs());
    let units = moved * unit;
    let next = if lines > 0 {
        Modeline {
            vsync_start: mode.vsync_start - units,
            vsync_end: mode.vsync_end - units,
            ..mode
        }
    } else {
        Modeline {
            vsync_start: mode.vsync_start + units,
            vsync_end: mode.vsync_end + units,
            ..mode
        }
    };
    let moved = i16::try_from(moved).unwrap_or(0);
    (next, if lines > 0 { moved } else { -moved })
}

/// The shortest vertical porch the validator takes, in nanoseconds: 90 %
/// of the nominal time rounded up, or the nominal time less one line when
/// that is shorter, at least 1.
pub(crate) fn v_min_ns(nominal_ns: u64, line_ns: u64) -> u64 {
    let share = (nominal_ns * PORCH_MIN_PERCENT).div_ceil(PERCENT);
    share.min(nominal_ns.saturating_sub(line_ns)).max(1)
}

#[cfg(test)]
mod tests;
