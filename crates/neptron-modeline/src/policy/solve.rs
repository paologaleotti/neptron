use neptron_types::{
    ActiveTime, CRT_15KHZ_CLASS_MAX_LINE_RATE_MHZ, ConsoleTiming, CrtRange, GpuCaps, Modeline,
    MonitorKind, MonitorProfile, PclockGrid, Rotation, SourceGeometry,
};

use super::cable::VGA_LINE_RATE_MHZ;
use super::clock::{onto_line_band, whole_khz};
use super::console_line::console_line;
use super::crt::Crt;
use super::grid::{edge_match_mhz, frame_cannot_reach, nominal_picture_ps, onto_grid};
use super::padding::padding;
use super::picture::{PictureOutcome, adjusted, grid_adjusted};
use super::placement::{Vertical, crt_placement};
use super::settings::Effective;
use super::shape::Shape;
use super::{
    ConsoleWidth, Dropped, HorizontalScale, HorizontalStrategy, OrientedSource, Proposal,
    REFRESH_MATCH_MHZ, RefreshTarget, Rung, SwitchresReason, Timing,
};
use crate::{Aspect, Candidate, ConvertError, ModelineError, modelines_with};

/// The most Switchres calls the dynamic super width makes for one
/// candidate. Each step at least adds one to the multiple, and the estimate
/// usually lands in one step, so the bound is never reached on a range
/// whose pixel clock grows with the width.
const DYNAMIC_STEPS_MAX: usize = 16;

/// The aspect sent with every request: Switchres takes every source as 4:3
/// and does not read it.
const REQUEST_ASPECT_MILLI: u32 = 1_333;

const PS_PER_S: u64 = 1_000_000_000_000;

/// The line rates, in millihertz, of a mode at the line of the console's
/// VGA output: its 525 lines at 59.43 Hz up to, not including, 60.38 Hz.
/// The core runs those lines at 59.83 to 59.945 Hz (31.41 to 31.47 kHz)
/// and Switchres keeps the field rate of the core; the margin takes the
/// clock in whole kHz and the field-rate tolerance. Any other line is a
/// line that the console never sends.
const VGA_LINE_BAND_MHZ: std::ops::Range<u64> = 31_200_000..31_700_000;

/// The outcome of step 5 for one candidate: a proposal, a reason to drop
/// it, or an error of the profile that stops the whole plan.
pub(crate) type Solved = Result<Result<Proposal, Dropped>, ModelineError>;

/// Step 5: ask Switchres for the modeline of the shape at the target rate,
/// with the width that `strategy` gives.
///
/// The policy computes the width, so Switchres gets no pixel clock floor
/// and never doubles the width itself: the reason for the width is then
/// the policy's own rule. Of the modes Switchres returns, the first that
/// keeps the requested lines, scan and width, and reaches the target rate,
/// is the proposal. `enforce_refresh` is false only for the last resort.
///
/// The pixel clock is known only once Switchres gives the line rate, so a
/// native or fixed width below the GPU floor is dropped right after the
/// call, before a proposal is built (`PixelClockFloor`). The same holds
/// for a source wider than the GPU, at the GPU's widest mode.
pub(crate) fn solve(
    shape: &Shape,
    target: RefreshTarget,
    enforce_refresh: bool,
    strategy: HorizontalStrategy,
    crt: &Crt<'_>,
) -> Solved {
    let caps = crt.caps;
    let ask = Ask {
        shape,
        target,
        enforce_refresh,
        settings: &crt.settings,
        profile: crt.profile,
        caps,
        console: console_time(shape, &crt.source, crt.settings.console, strategy),
        console_31khz: console_time(shape, &crt.source, crt.settings.console_31khz, strategy),
    };
    let picked = match caps.pclock_grid {
        Some(grid) => ask.on_grid(&grid, strategy)?,
        None if shape.base_width > caps.max_width => ask.at_floor(ask.fixed(caps.max_width)?),
        None => ask.by_strategy(strategy)?,
    };
    let grid = caps.pclock_grid.is_some();
    Ok(picked.map(|found| {
        proposal(
            grid,
            shape,
            crt.settings.solver.monitor_aspect,
            target,
            &crt.source,
            crt.ranges,
            found,
        )
    }))
}

/// The active time of the console for the mode of `shape`, and the frame
/// width that the mode spans: the width of the source, or the first width
/// of the wide mode, whose time every width of the system shares. The
/// reason the mode keeps the width of Switchres when there is none.
fn console_time(
    shape: &Shape,
    source: &OrientedSource,
    timing: Option<&ConsoleTiming>,
    strategy: HorizontalStrategy,
) -> Result<(ActiveTime, u16), SwitchresReason> {
    let timing = timing.ok_or(SwitchresReason::NoTiming)?;
    if source.turned || shape.base_width != source.width {
        return Err(SwitchresReason::Turned);
    }
    let width = match strategy {
        HorizontalStrategy::Wide { widths } => {
            widths.as_slice().first().copied().unwrap_or(source.width)
        }
        HorizontalStrategy::Native
        | HorizontalStrategy::DynamicSuperWidth
        | HorizontalStrategy::FixedSuperWidth { .. } => source.width,
    };
    timing
        .time_for(width, source.refresh_mhz)
        .map(|time| (time, width))
        .ok_or(SwitchresReason::NoRow)
}

struct Ask<'a> {
    shape: &'a Shape,
    target: RefreshTarget,
    enforce_refresh: bool,
    settings: &'a Effective,
    profile: &'a MonitorProfile,
    caps: &'a GpuCaps,
    console: Result<(ActiveTime, u16), SwitchresReason>,
    console_31khz: Result<(ActiveTime, u16), SwitchresReason>,
}

/// What decides the width of a CRT mode, and what the picture position
/// and width of the player got in it.
type Line = (ConsoleWidth, PictureOutcome);

type Picked = Result<(Candidate, HorizontalScale, Line), Dropped>;

impl Ask<'_> {
    /// The mode of each horizontal strategy, on an output with no clock
    /// grid.
    fn by_strategy(&self, strategy: HorizontalStrategy) -> Result<Picked, ModelineError> {
        Ok(match strategy {
            HorizontalStrategy::Native => {
                self.onto_one_field_rate(self.at_floor(self.multiple(1)?))?
            }
            HorizontalStrategy::DynamicSuperWidth => self.onto_one_field_rate(self.dynamic()?)?,
            HorizontalStrategy::FixedSuperWidth { width } => self.at_floor(self.fixed(width)?),
            HorizontalStrategy::Wide { widths } => self.wide(widths.as_slice())?,
        })
    }

    /// The mode of every horizontal strategy on an output with a clock
    /// grid: the line and the vertical timing of Switchres for the width of
    /// the game, or the first width of a wide mode so that every width of
    /// the system asks the same mode (at most the widest mode of the GPU),
    /// with a clock, a total
    /// and active pixels of the grid ([`onto_grid`]). The active time is the
    /// console's, or the nominal picture time of the range, and the game is
    /// scaled across into it ([`HorizontalScale::Fixed`], the path of a
    /// super width), so the strategies of the settings, which pick a width
    /// for a free clock, give the same mode here. The picture settings then
    /// move whole pixels inside that mode ([`grid_adjusted`]).
    fn on_grid(
        &self,
        grid: &PclockGrid,
        strategy: HorizontalStrategy,
    ) -> Result<Picked, ModelineError> {
        let width = match strategy {
            HorizontalStrategy::Wide { widths } => widths.as_slice().first().copied(),
            HorizontalStrategy::Native
            | HorizontalStrategy::DynamicSuperWidth
            | HorizontalStrategy::FixedSuperWidth { .. } => None,
        };
        let width = width
            .unwrap_or(self.shape.base_width)
            .min(self.caps.max_width);
        let first = self.grid_pick(grid, width, self.caps.interlace)?;
        if first.is_ok() || !self.caps.interlace {
            return Ok(first);
        }
        // The pixel valve sends interlace only in its frames of 525 and
        // 625 lines, which reach few field rates and no 25 or 31 kHz range.
        // An interlaced mode of Switchres that no such frame holds leaves
        // the progressive mode that an output with no interlace gets.
        let progressive = self.grid_pick(grid, width, false)?;
        Ok(if progressive.is_ok() {
            progressive
        } else {
            first
        })
    }

    /// The first mode of Switchres for `width`, asked with or without
    /// `interlace`, that has a grid mode passing every check, or the reason
    /// the first one fails.
    fn grid_pick(
        &self,
        grid: &PclockGrid,
        width: u16,
        interlace: bool,
    ) -> Result<Picked, ModelineError> {
        let list = match self.switchres_scan(width, interlace)? {
            Ok(list) => list,
            Err(dropped) => return Ok(Err(dropped)),
        };
        let ranges = self.ranges();
        let mut first = None;
        for candidate in list {
            let Some(range) = ranges.get(candidate.range_index) else {
                continue;
            };
            let onto = onto_line_band(candidate.modeline, range);
            let Some((modeline, line)) = self.grid_line(onto, range, grid) else {
                continue;
            };
            let found = Candidate {
                modeline,
                ..candidate
            };
            match self.check(&found, modeline.hactive) {
                Ok(()) => {
                    return Ok(Ok((found, HorizontalScale::Fixed(modeline.hactive), line)));
                }
                Err(dropped) => {
                    first.get_or_insert(dropped);
                }
            }
        }
        Ok(Err(first.unwrap_or(Dropped::NoMode)))
    }

    /// The grid mode of the Switchres mode `onto`, with the picture
    /// settings, and what decides its width.
    fn grid_line(
        &self,
        onto: Modeline,
        range: &CrtRange,
        grid: &PclockGrid,
    ) -> Option<(Modeline, Line)> {
        let console = self.console_for(onto.line_rate_mhz(), range);
        let target_ps = match console {
            Ok((time, frame_width)) => time.picture_ps(frame_width),
            Err(_) => nominal_picture_ps(&onto, range),
        };
        let found = onto_grid(onto, grid, range, target_ps, self.caps.max_width)?;
        let console_width = match console {
            Ok(_) if found.clamped => ConsoleWidth::Clamped {
                target_ps: found.target_ps,
                active_ps: found.active_ps,
            },
            Ok(_) => ConsoleWidth::Console {
                target_ps: found.target_ps,
                active_ps: found.active_ps,
            },
            Err(reason) => ConsoleWidth::Switchres(reason),
        };
        let (mode, picture) =
            grid_adjusted(&found, range, self.settings.picture, self.caps.max_width);
        Some((mode, (console_width, picture)))
    }

    fn multiple(&self, k: u16) -> Result<Picked, ModelineError> {
        let width = u32::from(self.shape.base_width) * u32::from(k);
        let width = u16::try_from(width).unwrap_or(u16::MAX);
        Ok(self
            .call(width)?
            .map(|(c, w)| (c, HorizontalScale::Multiple(k), w)))
    }

    fn fixed(&self, width: u16) -> Result<Picked, ModelineError> {
        Ok(self
            .call(width)?
            .map(|(c, w)| (c, HorizontalScale::Fixed(width), w)))
    }

    /// The wide mode: the smallest whole multiple of the wide base whose
    /// pixel clock reaches the GPU floor, within the widest mode of the
    /// GPU. The game is scaled into it, so every width of the system shares
    /// the mode, each width of the base at a whole factor.
    fn wide(&self, widths: &[u16]) -> Result<Picked, ModelineError> {
        let max_width = self.caps.max_width;
        let floor_hz = self.caps.pclock_min_hz;
        let Some(base) = HorizontalStrategy::wide_base(widths, max_width) else {
            return Ok(Err(Dropped::PixelClockFloor {
                width: u32::from(max_width),
                pclock_hz: 0,
                floor_hz,
                max_width,
            }));
        };
        let mut last = (u32::from(base), 0);
        for k in 1..=DYNAMIC_STEPS_MAX {
            let width = u32::from(base).saturating_mul(u32::try_from(k).unwrap_or(u32::MAX));
            let Some(width) = u16::try_from(width).ok().filter(|w| *w <= max_width) else {
                break;
            };
            match self.fixed(width)? {
                Ok(found) if found.0.modeline.pclock_hz >= floor_hz => return Ok(Ok(found)),
                Ok(found) => last = (u32::from(width), found.0.modeline.pclock_hz),
                Err(dropped) => return Ok(Err(dropped)),
            }
        }
        Ok(Err(Dropped::PixelClockFloor {
            width: last.0,
            pclock_hz: last.1,
            floor_hz,
            max_width,
        }))
    }

    /// Drops a mode whose pixel clock is below the GPU floor, with the
    /// numbers, so the caller can go on with the dynamic super width.
    fn at_floor(&self, picked: Picked) -> Picked {
        let (candidate, horizontal, width) = picked?;
        let pclock_hz = candidate.modeline.pclock_hz;
        if pclock_hz < self.caps.pclock_min_hz {
            return Err(Dropped::PixelClockFloor {
                width: u32::from(candidate.modeline.hactive),
                pclock_hz,
                floor_hz: self.caps.pclock_min_hz,
                max_width: self.caps.max_width,
            });
        }
        Ok((candidate, horizontal, width))
    }

    /// On a range of one field rate (`ntsc`, `pal`) a mode must give that
    /// rate to the millihertz, and the whole-kHz clock of a narrow mode
    /// moves it by more than 10 mHz per step. A whole multiple of the width
    /// has proportionally finer steps, so the next multiples are tried, up
    /// to [`DYNAMIC_STEPS_MAX`] and the widest mode of the GPU, until one
    /// gives the rate. The game stays pixel exact across (a whole
    /// multiple). Only the native and dynamic widths come here: a fixed
    /// width is the player's choice and stays.
    fn onto_one_field_rate(&self, picked: Picked) -> Result<Picked, ModelineError> {
        let ranges = match &self.profile.kind {
            MonitorKind::Crt { ranges } => ranges.as_slice(),
            MonitorKind::FlatPanel { .. } | MonitorKind::Tv { .. } => &[],
        };
        // The one rate of the profile, when every range has that one rate.
        let Some(rate) = ranges.first().map(|r| r.v_min_mhz).filter(|&rate| {
            ranges
                .iter()
                .all(|r| r.v_min_mhz == rate && r.v_max_mhz == rate)
        }) else {
            return Ok(picked);
        };
        let hits = |c: &Candidate| c.modeline.field_rate_mhz() == rate;
        // One rate takes few clocks of a narrow mode: the console's width
        // may then miss by more than a pixel, and a multiple has finer
        // steps for it too.
        let fine = |c: &Candidate, (width, _): &Line| match width {
            ConsoleWidth::Console {
                target_ps,
                active_ps,
            } => {
                let pixel_ps = PS_PER_S / u64::from(c.modeline.pclock_hz.max(1));
                active_ps.abs_diff(*target_ps) <= pixel_ps
            }
            ConsoleWidth::Clamped { .. } | ConsoleWidth::Switchres(_) => true,
        };
        let k = match &picked {
            Ok((candidate, HorizontalScale::Multiple(k), width))
                if !hits(candidate) || !fine(candidate, width) =>
            {
                *k
            }
            // The clock may also miss the rate by the match: the next
            // multiples get the same chance.
            Err(Dropped::RefreshMissed { .. }) => 1,
            _ => return Ok(picked),
        };
        for step in 1..=DYNAMIC_STEPS_MAX {
            let next = u32::from(k) + u32::try_from(step).unwrap_or(u32::MAX);
            let width = u32::from(self.shape.base_width).saturating_mul(next);
            let (Ok(multiple), true) =
                (u16::try_from(next), width <= u32::from(self.caps.max_width))
            else {
                break;
            };
            if let Ok(found) = self.multiple(multiple)?
                && hits(&found.0)
                && fine(&found.0, &found.2)
            {
                return Ok(Ok(found));
            }
        }
        Ok(picked)
    }

    /// The smallest multiple of the base width whose pixel clock is at
    /// least the GPU floor, the bound the validator checks. The pixel clock
    /// grows with the width at a fixed line rate, so the next multiple to
    /// try is estimated from the last one.
    fn dynamic(&self) -> Result<Picked, ModelineError> {
        let floor = self.caps.pclock_min_hz;
        let base = u32::from(self.shape.base_width);
        let mut k: u32 = 1;
        let mut last = (base, 0);
        for _ in 0..DYNAMIC_STEPS_MAX {
            let Some(width) = multiple_width(self.shape.base_width, k)
                .filter(|&w| w <= u32::from(self.caps.max_width))
            else {
                break;
            };
            let multiple = u16::try_from(k).unwrap_or(u16::MAX);
            let found = match self.multiple(multiple)? {
                Ok(found) => found,
                Err(dropped) => return Ok(Err(dropped)),
            };
            let pclock = found.0.modeline.pclock_hz;
            if pclock >= floor {
                return Ok(Ok(found));
            }
            last = (width, pclock);
            let estimate = (u64::from(k) * u64::from(floor)).div_ceil(u64::from(pclock.max(1)));
            k = u32::try_from(estimate).unwrap_or(u32::MAX).max(k + 1);
        }
        Ok(Err(Dropped::PixelClockFloor {
            width: last.0,
            pclock_hz: last.1,
            floor_hz: floor,
            max_width: self.caps.max_width,
        }))
    }

    fn call(&self, width: u16) -> Result<Result<(Candidate, Line), Dropped>, ModelineError> {
        let mut list = match self.switchres(width)? {
            Ok(list) => list,
            Err(dropped) => return Ok(Err(dropped)),
        };
        let ranges = self.ranges();
        let mut widths = Vec::with_capacity(list.len());
        for candidate in &mut list {
            let range = ranges.get(candidate.range_index);
            let onto = match range {
                Some(range) => onto_line_band(candidate.modeline, range),
                None => candidate.modeline,
            };
            let (mode, line) = match range {
                Some(range) => {
                    let (mode, console_width) = self.console_mode(onto, range);
                    let (mode, picture) = adjusted(mode, range, self.settings.picture);
                    (mode, (console_width, picture))
                }
                None => (
                    whole_khz(onto, None),
                    (
                        ConsoleWidth::Switchres(SwitchresReason::NoMode),
                        PictureOutcome::default(),
                    ),
                ),
            };
            candidate.modeline = mode;
            widths.push(line);
        }
        Ok(self
            .pick(&list, width)
            .map(|index| (list[index], widths[index])))
    }

    /// The modes of Switchres for the shape at `width`, with no pixel clock
    /// floor: the policy computes the width.
    fn switchres(&self, width: u16) -> Result<Result<Vec<Candidate>, Dropped>, ModelineError> {
        self.switchres_scan(width, self.caps.interlace)
    }

    /// [`Self::switchres`] with the interlace of the GPU set to
    /// `interlace`.
    fn switchres_scan(
        &self,
        width: u16,
        interlace: bool,
    ) -> Result<Result<Vec<Candidate>, Dropped>, ModelineError> {
        let request = SourceGeometry {
            width,
            height: self.shape.lines,
            refresh_mhz: self.target.rate_mhz,
            aspect_milli: REQUEST_ASPECT_MILLI,
            interlaced: self.shape.interlace,
            rotation: Rotation::R0,
        };
        let caps = GpuCaps {
            pclock_min_hz: 0,
            interlace,
            ..*self.caps
        };
        // A timing outside its contract field comes from the request, not
        // from the profile, so it drops this candidate and the walk goes on.
        // Every other solver error is an error of the profile or the
        // settings and stops the plan.
        match modelines_with(&request, self.profile, &caps, &self.settings.solver) {
            Ok(list) => Ok(Ok(list)),
            Err(ModelineError::Convert {
                error: ConvertError::Timing { field, value, max },
                ..
            }) => Ok(Err(Dropped::TimingOutOfRange { field, value, max })),
            Err(error) => Err(error),
        }
    }

    /// The ranges of the profile: none on a flat panel and a TV.
    fn ranges(&self) -> &[CrtRange] {
        match &self.profile.kind {
            MonitorKind::Crt { ranges } => ranges.as_slice(),
            MonitorKind::FlatPanel { .. } | MonitorKind::Tv { .. } => &[],
        }
    }

    /// The active time of the console for a mode at `line_mhz` on `range`
    /// and the frame width it spans: the 15 kHz rows below the 20 kHz
    /// class, the 31 kHz rows at the VGA line of a range that holds it, or
    /// the reason the mode has none.
    fn console_for(
        &self,
        line_mhz: u64,
        range: &CrtRange,
    ) -> Result<(ActiveTime, u16), SwitchresReason> {
        if line_mhz < CRT_15KHZ_CLASS_MAX_LINE_RATE_MHZ {
            return self.console;
        }
        match self.console_31khz {
            Ok(found)
                if VGA_LINE_BAND_MHZ.contains(&line_mhz)
                    && (range.h_min_mhz..=range.h_max_mhz).contains(&VGA_LINE_RATE_MHZ) =>
            {
                Ok(found)
            }
            // A console with no 31 kHz rows, or a mode off the VGA line:
            // the reason of the 15 kHz rows, else `NotFifteenKhz`.
            _ => self.console.and(Err(SwitchresReason::NotFifteenKhz)),
        }
    }

    /// The mode of Switchres with the active time of the console on a
    /// 15 kHz range, or of its 31 kHz output at its VGA line, else in whole
    /// kHz as it is, with the reason.
    fn console_mode(&self, onto: Modeline, range: &CrtRange) -> (Modeline, ConsoleWidth) {
        // The step starts from the mode of Switchres in whole kHz, so the
        // sync and the centre it keeps are those of the mode it replaces.
        let today = whole_khz(onto, Some(range));
        let switchres = |reason| (today, ConsoleWidth::Switchres(reason));
        let (time, frame_width) = match self.console_for(today.line_rate_mhz(), range) {
            Ok(found) => found,
            Err(reason) => return switchres(reason),
        };
        let pclock = time.pclock_for(today.hactive, frame_width);
        match console_line(today, range, pclock, REFRESH_MATCH_MHZ, 0) {
            Some(found) if found.clamped => (
                found.mode,
                ConsoleWidth::Clamped {
                    target_ps: found.target_ps,
                    active_ps: found.active_ps,
                },
            ),
            Some(found) => (
                found.mode,
                ConsoleWidth::Console {
                    target_ps: found.target_ps,
                    active_ps: found.active_ps,
                },
            ),
            None => switchres(SwitchresReason::NoMode),
        }
    }

    /// The index of the first mode that passes every check, or the reason
    /// the first one fails.
    fn pick(&self, list: &[Candidate], width: u16) -> Result<usize, Dropped> {
        let mut first = None;
        for (index, candidate) in list.iter().enumerate() {
            match self.check(candidate, width) {
                Ok(()) => return Ok(index),
                Err(dropped) => {
                    first.get_or_insert(dropped);
                }
            }
        }
        Err(first.unwrap_or(Dropped::NoMode))
    }

    fn check(&self, candidate: &Candidate, width: u16) -> Result<(), Dropped> {
        let mode = &candidate.modeline;
        let shape = self.shape;
        if shape.rung != Rung::Fitted {
            if mode.vactive != shape.lines {
                return Err(Dropped::LinesChanged {
                    asked: shape.lines,
                    got: mode.vactive,
                });
            }
            // An interlaced source on a monitor with no interlaced range is
            // shown progressive: 480i as 480p.
            let deinterlaced = shape.rung == Rung::Native && shape.interlace && !mode.interlace;
            if mode.interlace != shape.interlace && !deinterlaced {
                return Err(Dropped::ScanChanged {
                    asked_interlace: shape.interlace,
                });
            }
            if mode.hactive != width {
                return Err(Dropped::WidthChanged {
                    asked: width,
                    got: mode.hactive,
                });
            }
        }
        let field = mode.field_rate_mhz();
        let target = u64::from(self.target.rate_mhz);
        let range = self.ranges().get(candidate.range_index);
        if self.enforce_refresh
            && field.abs_diff(target) >= self.refresh_match_mhz(mode, range)
            && !self.frame_takes_its_rate(mode, range)
        {
            return Err(Dropped::RefreshMissed {
                target_mhz: self.target.rate_mhz,
                got_mhz: field,
            });
        }
        Ok(())
    }
}

impl Ask<'_> {
    /// How near the field rate must come to the target:
    /// [`REFRESH_MATCH_MHZ`], or on an output with a clock grid
    /// [`edge_match_mhz`], which adds half a step of the total, or a full
    /// step at the edge of the line band of `range`.
    fn refresh_match_mhz(&self, mode: &Modeline, range: Option<&CrtRange>) -> u64 {
        speed_match_mhz(
            self.caps.pclock_grid.is_some(),
            mode,
            range,
            u64::from(self.target.rate_mhz),
        )
    }

    /// On an output with a clock grid, an interlaced mode whose frame of
    /// the pixel valve cannot reach the target at any line rate of `range`
    /// keeps the rate it reaches: interlace beats a picture of half the
    /// lines, and the speed alert tells the change.
    fn frame_takes_its_rate(&self, mode: &Modeline, range: Option<&CrtRange>) -> bool {
        self.caps.pclock_grid.is_some()
            && self.shape.interlace
            && range.is_some_and(|r| frame_cannot_reach(mode, r, u64::from(self.target.rate_mhz)))
    }
}

/// The difference of field rate from which the game runs at a rate other
/// than its own ([`Timing::speed_match_mhz`]): [`REFRESH_MATCH_MHZ`], or on
/// an output with a clock grid ([`edge_match_mhz`]) half a step of the
/// total more, the nearest the grid comes, or a full step when the band
/// of `range` cuts off the nearest total.
fn speed_match_mhz(grid: bool, mode: &Modeline, range: Option<&CrtRange>, target_mhz: u64) -> u64 {
    match (grid, range) {
        (false, _) => REFRESH_MATCH_MHZ,
        (true, Some(range)) => edge_match_mhz(mode, range, target_mhz),
        (true, None) => super::grid::match_mhz(mode),
    }
}

/// `base` times `k`, or `None` when the product does not fit a `u32`: the
/// search then stops, as for a width above the GPU's widest mode.
fn multiple_width(base: u16, k: u32) -> Option<u32> {
    u32::from(base).checked_mul(k)
}

fn proposal(
    grid: bool,
    shape: &Shape,
    monitor_aspect: Aspect,
    target: RefreshTarget,
    source: &OrientedSource,
    ranges: &[CrtRange],
    (candidate, horizontal, (console_width, picture)): (Candidate, HorizontalScale, Line),
) -> Proposal {
    let mode = candidate.modeline;
    let vertical = if shape.rung == Rung::Fitted {
        Vertical::Fill
    } else {
        Vertical::Exact {
            lines: shape.game_lines,
            factor: shape.factor,
            crop_per_edge: shape.crop.map_or(0, |c| c.lines_per_edge),
        }
    };
    let padded = match ranges.get(candidate.range_index) {
        Some(range) if shape.rung != Rung::Fitted => {
            padding(shape.game_lines, &mode, target.rate_mhz, range)
        }
        _ => None,
    };
    Proposal {
        mode,
        source_index: candidate.range_index,
        horizontal: Some(horizontal),
        placement: crt_placement(
            source,
            &mode,
            vertical,
            horizontal,
            shape.base_width,
            monitor_aspect,
        ),
        timing: Timing {
            game_mhz: source.refresh_mhz,
            target,
            line_rate_mhz: mode.line_rate_mhz(),
            field_rate_mhz: mode.field_rate_mhz(),
            speed_match_mhz: speed_match_mhz(
                grid,
                &mode,
                ranges.get(candidate.range_index),
                u64::from(target.rate_mhz),
            ),
        },
        bordered: shape.bordered,
        strategy_replaced: None,
        padding: padded,
        overscan_crop: shape.crop,
        console_width,
        picture,
    }
}

#[cfg(test)]
mod tests {
    use neptron_types::MonitorKind;

    use super::*;
    use crate::Settings;
    use crate::policy::{PictureStyle, RefreshKind, RefreshPolicy, TvWidth};

    #[test]
    fn a_multiple_of_the_width_stops_before_an_overflow() {
        assert_eq!(multiple_width(256, 5), Some(1_280));
        assert_eq!(multiple_width(u16::MAX, 65_537), Some(4_294_967_295));
        assert_eq!(multiple_width(u16::MAX, 65_538), None);
        assert_eq!(multiple_width(2, u32::MAX), None);
    }

    const SETTINGS: Effective = Effective {
        style: PictureStyle::Auto,
        refresh: RefreshPolicy::Exact,
        horizontal: HorizontalStrategy::Native,
        solver: Settings {
            doublescan: false,
            refresh_tolerance_mhz: 2_000,
            super_width: 2_560,
            monitor_aspect: crate::Aspect::STANDARD_CRT,
        },
        tv_width: TvWidth::Aspect,
        panel_scale: crate::policy::PanelScale::Auto,
        vertical: crate::policy::VerticalMode::Exact,
        panel_scanlines: false,
        arcade: false,
        console: None,
        console_31khz: None,
        picture: crate::policy::PictureAdjust::ZERO,
    };

    const NO_TIMING: Line = (
        ConsoleWidth::Switchres(SwitchresReason::NoTiming),
        PictureOutcome {
            asked: crate::policy::PictureAdjust::ZERO,
            got: crate::policy::PictureAdjust::ZERO,
        },
    );

    const CAPS: GpuCaps = GpuCaps {
        pclock_min_hz: 25_000_000,
        pclock_max_hz: 165_000_000,
        interlace: true,
        flip_per_field: false,
        pclock_grid: None,
        max_width: 1_920,
        max_height: 1_200,
    };

    fn profile() -> MonitorProfile {
        MonitorProfile {
            id: "none".into(),
            kind: MonitorKind::Crt { ranges: vec![] },
        }
    }

    fn shape(rung: Rung, lines: u16, interlace: bool) -> Shape {
        Shape {
            rung,
            game_lines: lines,
            factor: 1,
            lines,
            interlace,
            base_width: 256,
            bordered: false,
            crop: None,
        }
    }

    /// A mode of 400 pixels per line and 250 lines per field: 6,000,000 Hz
    /// gives exactly 60.000 Hz, progressive or interlaced, and each extra
    /// 100 Hz of pixel clock adds 1 mHz.
    fn candidate(hactive: u16, vactive: u16, interlace: bool, pclock_hz: u32) -> Candidate {
        let vtotal = if interlace { 500 } else { 250 };
        Candidate {
            modeline: Modeline {
                pclock_hz,
                hactive,
                hsync_start: hactive + 10,
                hsync_end: hactive + 30,
                htotal: 400,
                vactive,
                vsync_start: vactive + 3,
                vsync_end: vactive + 6,
                vtotal,
                interlace,
                doublescan: false,
                hsync_positive: false,
                vsync_positive: false,
            },
            range_index: 0,
            stretched: false,
            refresh_off: false,
            x_scale_milli: 1_000,
            y_scale_milli: 1_000,
            refresh_diff_mhz: 0,
        }
    }

    fn ask<'a>(shape: &'a Shape, profile: &'a MonitorProfile, enforce: bool) -> Ask<'a> {
        Ask {
            shape,
            target: RefreshTarget {
                kind: RefreshKind::Exact,
                rate_mhz: 60_000,
                repeat: 1,
            },
            enforce_refresh: enforce,
            settings: &SETTINGS,
            profile,
            caps: &CAPS,
            console: Err(SwitchresReason::NoTiming),
            console_31khz: Err(SwitchresReason::NoTiming),
        }
    }

    #[test]
    fn an_empty_list_is_no_mode() {
        let (s, p) = (shape(Rung::Native, 224, false), profile());
        assert_eq!(ask(&s, &p, true).pick(&[], 256), Err(Dropped::NoMode));
    }

    #[test]
    fn the_first_mode_that_passes_wins_and_else_the_first_reason_stays() {
        let (s, p) = (shape(Rung::Native, 224, false), profile());
        let wrong_lines = candidate(256, 240, false, 6_000_000);
        let good = candidate(256, 224, false, 6_000_000);
        let wrong_width = candidate(320, 224, false, 6_000_000);
        let a = ask(&s, &p, true);
        assert_eq!(a.pick(&[wrong_lines, good], 256), Ok(1));
        assert_eq!(
            a.pick(&[wrong_lines, wrong_width], 256),
            Err(Dropped::LinesChanged {
                asked: 224,
                got: 240
            })
        );
    }

    #[test]
    fn each_check_names_its_rule() {
        let (p, a_shape) = (profile(), shape(Rung::Multiple(2), 448, false));
        let a = ask(&a_shape, &p, true);
        assert_eq!(
            a.check(&candidate(256, 448, true, 12_000_000), 256),
            Err(Dropped::ScanChanged {
                asked_interlace: false
            })
        );
        assert_eq!(
            a.check(&candidate(341, 448, false, 6_000_000), 256),
            Err(Dropped::WidthChanged {
                asked: 256,
                got: 341
            })
        );
    }

    #[test]
    fn the_refresh_matches_below_5_mhz_and_misses_at_5() {
        let (s, p) = (shape(Rung::Native, 224, false), profile());
        let a = ask(&s, &p, true);
        // 6,000,400 Hz gives 60.004 Hz, 6,000,500 Hz gives 60.005 Hz.
        assert_eq!(a.check(&candidate(256, 224, false, 6_000_400), 256), Ok(()));
        assert_eq!(
            a.check(&candidate(256, 224, false, 6_000_500), 256),
            Err(Dropped::RefreshMissed {
                target_mhz: 60_000,
                got_mhz: 60_005
            })
        );
        let last_resort = ask(&s, &p, false);
        assert_eq!(
            last_resort.check(&candidate(256, 224, false, 5_000_000), 256),
            Ok(())
        );
    }

    #[test]
    fn only_an_interlaced_native_source_may_come_back_progressive() {
        let p = profile();
        let native_480i = shape(Rung::Native, 480, true);
        let progressive = candidate(256, 480, false, 6_000_000);
        assert_eq!(ask(&native_480i, &p, true).check(&progressive, 256), Ok(()));
        let rung_3 = shape(Rung::Interlaced, 480, true);
        assert_eq!(
            ask(&rung_3, &p, true).check(&progressive, 256),
            Err(Dropped::ScanChanged {
                asked_interlace: true
            })
        );
    }

    #[test]
    fn the_fitted_rung_keeps_any_lines_scan_and_width_but_not_any_rate() {
        let (s, p) = (shape(Rung::Fitted, 144, false), profile());
        let a = ask(&s, &p, true);
        assert_eq!(a.check(&candidate(714, 536, true, 6_000_000), 160), Ok(()));
        assert!(matches!(
            a.check(&candidate(714, 536, false, 5_000_000), 160),
            Err(Dropped::RefreshMissed { .. })
        ));
    }

    /// A range of 15 to 38 kHz, which holds the VGA line, with porches
    /// that leave room for 640 clocks of 27 MHz from 25 to 35 kHz.
    fn wide_range(h_max_mhz: u64) -> CrtRange {
        CrtRange {
            h_min_mhz: 15_000_000,
            h_max_mhz,
            v_min_mhz: 40_000,
            v_max_mhz: 80_000,
            h_front_porch_ns: 500,
            h_sync_ns: 2_000,
            h_back_porch_ns: 1_000,
            v_front_porch_ns: 0,
            v_sync_ns: 0,
            v_back_porch_ns: 0,
            hsync_positive: false,
            vsync_positive: false,
            progressive_lines_min: 192,
            progressive_lines_max: 600,
            interlaced_lines_min: 0,
            interlaced_lines_max: 0,
        }
    }

    /// A 640x480 mode of 1,000 clocks a line: the clock in kHz is the line
    /// rate in Hz, so `khz` 28,000 is a line of exactly 28.000 kHz.
    fn mode_at(khz: u32) -> Modeline {
        Modeline {
            pclock_hz: khz * 1_000,
            hactive: 640,
            hsync_start: 680,
            hsync_end: 760,
            htotal: 1_000,
            vactive: 480,
            vsync_start: 490,
            vsync_end: 492,
            vtotal: 525,
            interlace: false,
            doublescan: false,
            hsync_positive: false,
            vsync_positive: false,
        }
    }

    /// The width of `mode` on `range` for a console with both outputs:
    /// 47.41 us on 15 kHz and 640 clocks of 27 MHz on its VGA output.
    fn dreamcast_width(mode: Modeline, range: &CrtRange) -> ConsoleWidth {
        let (s, p) = (shape(Rung::Native, 480, false), profile());
        let a = Ask {
            console: Ok((ActiveTime::DotClockHz(13_500_000), 640)),
            console_31khz: Ok((ActiveTime::DotClockHz(27_000_000), 640)),
            ..ask(&s, &p, true)
        };
        a.console_mode(mode, range).1
    }

    /// The 31 kHz rows run from a line of 31.200 kHz up to, not including,
    /// 31.700 kHz, on a range that holds 31.469 kHz: a 25 kHz or a 28.5 kHz
    /// mode of a range that holds the VGA line keeps the mode of Switchres.
    #[test]
    fn the_31_khz_rows_run_only_at_the_vga_line() {
        let range = wide_range(38_000_000);
        let kept = ConsoleWidth::Switchres(SwitchresReason::NotFifteenKhz);
        for khz in [25_000, 28_000, 28_500, 31_199, 31_700, 35_000] {
            assert_eq!(dreamcast_width(mode_at(khz), &range), kept, "{khz} Hz");
        }
        for khz in [31_200, 31_410, 31_469, 31_699] {
            let width = dreamcast_width(mode_at(khz), &range);
            assert!(
                matches!(width, ConsoleWidth::Console { .. }),
                "{khz} Hz: {width:?}"
            );
        }
    }

    /// A range that ends at the VGA line holds it; one that ends 1 mHz
    /// below does not.
    #[test]
    fn a_range_that_ends_at_the_vga_line_holds_it() {
        let at = dreamcast_width(mode_at(31_400), &wide_range(31_468_531));
        assert!(matches!(at, ConsoleWidth::Console { .. }), "{at:?}");
        assert_eq!(
            dreamcast_width(mode_at(31_400), &wide_range(31_468_530)),
            ConsoleWidth::Switchres(SwitchresReason::NotFifteenKhz)
        );
    }

    #[test]
    fn a_mode_below_the_floor_is_dropped_with_its_numbers() {
        let (s, p) = (shape(Rung::Native, 224, false), profile());
        let a = ask(&s, &p, true);
        let low = candidate(256, 224, false, 6_000_000);
        assert_eq!(
            a.at_floor(Ok((low, HorizontalScale::Multiple(1), NO_TIMING))),
            Err(Dropped::PixelClockFloor {
                width: 256,
                pclock_hz: 6_000_000,
                floor_hz: 25_000_000,
                max_width: 1_920
            })
        );
        let high = candidate(1_280, 224, false, 25_000_000);
        assert!(
            a.at_floor(Ok((high, HorizontalScale::Multiple(5), NO_TIMING)))
                .is_ok()
        );
        assert_eq!(a.at_floor(Err(Dropped::NoMode)), Err(Dropped::NoMode));
    }
}
