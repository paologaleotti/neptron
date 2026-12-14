use std::fmt;

use neptron_types::Modeline;

use super::picture::PictureOutcome;
use super::units::{Hz, KHz};
use super::{
    Dropped, HorizontalScale, HorizontalStrategy, OrientedSource, OverscanCrop, Padding,
    PictureStyle, Placement, RefreshKind, RefreshPolicy, RefreshTarget, Rung, SkippedTarget,
    TV_SPEED_SILENT_PPM,
};

/// Everything the policy decided for one source: the candidates in the
/// order the engine walks them, each with its reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// The source after step 1.
    pub source: OrientedSource,
    /// The picture mode the plan walks.
    pub style: PictureStyle,
    /// The refresh choice the plan follows.
    pub refresh: RefreshPolicy,
    /// The horizontal strategy after step 2. `None` on a flat panel and on
    /// a TV.
    pub horizontal: Option<HorizontalStrategy>,
    /// Refresh targets that no range covers: the reason the plan falls back
    /// to the game's rate. On a TV, every doubled or forced rate: the
    /// standard fixes the field rate.
    pub skipped: Vec<SkippedTarget>,
    /// Every candidate, in preference order. A dropped candidate keeps its
    /// place, and the engine skips it.
    pub considered: Vec<Considered>,
    /// On a flat panel, what keeps the game at a whole multiple where the
    /// picture mode would fill the height. `None` on a CRT and on a TV.
    pub held_whole: Option<HeldWhole>,
    /// The display takes interlaced modes and the GPU does not send them
    /// (`GpuCaps::interlace` is false): a CRT with a range that declares
    /// interlaced lines, or a TV. False on a flat panel, which shows no
    /// interlaced mode.
    pub interlace_held_by_gpu: bool,
    /// The GPU sends interlace only in the frames of its pixel valve (an
    /// output with a clock grid and interlace on), to a CRT with a range
    /// that declares interlaced lines. False on a flat panel and a TV.
    pub interlace_frames_only: bool,
}

/// A flat panel keeps the game at a whole multiple where the picture mode
/// would fill the height. The notice names why.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HeldWhole {
    /// What keeps the whole multiple.
    pub by: WholeReason,
    /// The scale, in thousandths, from which the picture mode would fill.
    pub fill_from_milli: u32,
}

/// Why a flat panel keeps a whole multiple in place of the fill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WholeReason {
    /// `display.scanlines = on`: the renderer draws scanlines only at a
    /// whole vertical scale of 2 or more.
    Scanlines,
    /// The expert key `display.panel_scale = integer`.
    PanelScaleKey,
}

/// One candidate of a plan: a rung at a refresh target, and what came of
/// it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Considered {
    /// The rung of the ladder.
    pub rung: Rung,
    /// The field rate it aims for.
    pub target: RefreshTarget,
    /// The mode and its placement, or why the policy dropped it.
    pub outcome: Result<Proposal, Dropped>,
}

/// A mode the engine can validate and set, with the game's place in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Proposal {
    /// The mode to validate and set.
    pub mode: Modeline,
    /// Index of the profile range (CRT), of the listed mode (panel), or of
    /// the mode in `TvStandard::modes` (TV: 0 progressive, 1 interlaced)
    /// that gives the mode.
    pub source_index: usize,
    /// How the width was filled. `None` on a flat panel and on a TV, where
    /// the mode is 720 samples wide and the placement holds the width.
    pub horizontal: Option<HorizontalScale>,
    /// Crop, destination, filter and UI destination.
    pub placement: Placement,
    /// Field rate, line rate and how game frames map to fields.
    pub timing: Timing,
    /// The game sits in a mode with more lines than it has, because the
    /// profile allows no fewer.
    pub bordered: bool,
    /// The horizontal strategy of the settings could not reach the GPU's
    /// pixel clock floor, and the dynamic super width replaced it.
    pub strategy_replaced: Option<StrategyReplaced>,
    /// The range forces so many lines that the game fills too little of
    /// the screen: the plan puts this mode after every exact mode that is
    /// not padded.
    pub padding: Option<Padding>,
    /// Source lines hidden at the top and the bottom so that a whole
    /// multiple fits the lines the range holds. The crop of the placement
    /// leaves them out.
    pub overscan_crop: Option<OverscanCrop>,
    /// Whether the mode has the active time of the console, and why not.
    pub console_width: ConsoleWidth,
    /// The picture position and width that the settings ask for, and what
    /// the mode got: a CRT changes the timing, a TV moves the placement,
    /// and a flat panel has none.
    pub picture: PictureOutcome,
}

/// What decides the width of the picture of a CRT mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ConsoleWidth {
    /// The mode has the active time of the console.
    Console {
        /// The active time of the console, in picoseconds.
        target_ps: u64,
        /// The active time of the mode, in picoseconds.
        active_ps: u64,
    },
    /// The console's time is longer than the porches of the range allow
    /// at 90 % of their nominal time: the mode has the longest time they
    /// allow, the limit of the preset.
    Clamped {
        /// The active time of the console, in picoseconds.
        target_ps: u64,
        /// The active time of the mode, in picoseconds.
        active_ps: u64,
    },
    /// The mode of Switchres: the porches of the preset decide the width.
    /// On an output with a clock grid (`GpuCaps::pclock_grid`) the mode
    /// has the nominal picture time of the range: the line less the
    /// nominal porches and sync.
    Switchres(SwitchresReason),
}

/// Why a CRT mode keeps the width of Switchres.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SwitchresReason {
    /// The game has no console timing (`PolicySettings::console`).
    NoTiming,
    /// The range of the mode is 20 kHz or more.
    NotFifteenKhz,
    /// The timing has no row for the width and the region of the frame.
    NoRow,
    /// The frame is turned for the screen, or the mode is wider than the
    /// frame: the line of the mode is not the line of the board.
    Turned,
    /// No total keeps the field rate, the ranges and the porch floors.
    NoMode,
    /// A flat panel or a TV: the width has its own rules there.
    NotCrt,
}

/// A horizontal strategy that the dynamic super width replaced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StrategyReplaced {
    /// The strategy of the settings.
    pub from: HorizontalStrategy,
    /// Why it gave no mode: a `PixelClockFloor` with the numbers.
    pub reason: Dropped,
}

/// The rates of a proposal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Timing {
    /// The game's frame rate, in millihertz.
    pub game_mhz: u32,
    /// The field rate the proposal aims for.
    pub target: RefreshTarget,
    /// Line rate of the mode, in millihertz.
    pub line_rate_mhz: u64,
    /// Field rate of the mode, in millihertz.
    pub field_rate_mhz: u64,
    /// The difference of the field rate from the game's rate, in
    /// millihertz, from which the game runs at another rate
    /// ([`Timing::changes_speed`]):
    /// [`REFRESH_MATCH_MHZ`](super::REFRESH_MATCH_MHZ), or on an output
    /// with a clock grid that plus half a step of the total, the nearest
    /// the grid comes to a rate.
    pub speed_match_mhz: u64,
}

impl Plan {
    /// The proposals in the order the engine walks them, with their index
    /// in [`Plan::considered`].
    pub fn proposals(&self) -> impl Iterator<Item = (usize, &Considered, &Proposal)> {
        self.considered
            .iter()
            .enumerate()
            .filter_map(|(i, c)| c.outcome.as_ref().ok().map(|p| (i, c, p)))
    }
}

/// The speed of a game at `game_mhz` shown at `shown_mhz` (the field rate
/// per game frame) changes by more than `ppm` of the shown rate. The one
/// comparison of a speed change: the alert, the speed word of a panel and
/// a TV, and the speed sentence of a panel's notice all read it, with the
/// shown rate as the one denominator.
pub fn speed_beyond(game_mhz: u64, shown_mhz: u64, ppm: u32) -> bool {
    u128::from(shown_mhz.abs_diff(game_mhz)) * 1_000_000 > u128::from(shown_mhz) * u128::from(ppm)
}

impl Timing {
    /// The field rate per game frame, in millihertz: the rate the game runs
    /// at.
    pub fn shown_mhz(&self) -> u64 {
        self.field_rate_mhz / u64::from(self.repeat().max(1))
    }

    /// Fields per game frame: 2 for double refresh, else 1. The engine
    /// runs the core one frame per this many flips.
    pub fn repeat(&self) -> u8 {
        self.target.repeat
    }

    /// The game runs at a rate other than its own: the field rate per game
    /// frame differs from the game's rate by `speed_match_mhz` or more.
    /// The speed changes by `field_rate_mhz / (repeat * game_mhz)`.
    ///
    /// On a TV ([`RefreshKind::Tv`]) the bound is [`TV_SPEED_SILENT_PPM`]
    /// of the field rate instead. The game and its audio run at the field
    /// rate at every difference; this is only the threshold of the speed
    /// alert, and a smaller difference counts as exact.
    pub fn changes_speed(&self) -> bool {
        let shown = u64::from(self.game_mhz) * u64::from(self.repeat());
        let off = self.field_rate_mhz.abs_diff(shown);
        if self.target.kind == RefreshKind::Tv {
            speed_beyond(
                u64::from(self.game_mhz),
                self.shown_mhz(),
                TV_SPEED_SILENT_PPM,
            )
        } else {
            off >= self.speed_match_mhz
        }
    }
}

impl fmt::Display for Considered {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} at {} ({}): ",
            self.rung,
            Hz(u64::from(self.target.rate_mhz)),
            self.target.kind
        )?;
        match &self.outcome {
            Err(dropped) => write!(f, "dropped, {dropped}"),
            Ok(p) => {
                write!(f, "{p}")?;
                if let Some(replaced) = p.strategy_replaced {
                    write!(f, ", replaces {}: {}", replaced.from, replaced.reason)?;
                }
                if let Some(crop) = p.overscan_crop {
                    write!(
                        f,
                        ", {} lines cropped per edge: {} lines do not fit {}",
                        crop.lines_per_edge, crop.asked_lines, crop.capacity_lines
                    )?;
                }
                if let Some(pad) = p.padding {
                    write!(
                        f,
                        ", padded: {} of {} lines at {} and {}",
                        pad.game_lines,
                        pad.picture_lines,
                        KHz(pad.line_rate_min_mhz),
                        Hz(u64::from(pad.field_rate_mhz))
                    )?;
                }
                Ok(())
            }
        }
    }
}

impl fmt::Display for Proposal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let m = &self.mode;
        let d = &self.placement.dest;
        write!(
            f,
            "{}x{}{} at {} and {}, game {}x{} at {},{}",
            m.hactive,
            m.vactive,
            if m.interlace { "i" } else { "p" },
            KHz(self.timing.line_rate_mhz),
            Hz(self.timing.field_rate_mhz),
            d.w,
            d.h,
            d.x,
            d.y
        )
    }
}
