mod standard;
mod width;

pub use standard::{SixtyHzGames, TV_60HZ_GAME_MIN_MHZ, standard_for_game};

pub use width::{
    TV_525_CONSOLE_WIDTH_SAMPLES, TV_525_PICTURE_LINES, TV_625_CONSOLE_WIDTH_SAMPLES,
    TV_625_PICTURE_LINES, TV_CONSOLE_LINES_MIN, TV_SAFE_WIDTH_SAMPLES,
    TV_WHOLE_FACTOR_TOLERANCE_PERCENT,
};

use width::{FOUR_THIRDS_MILLI, LineSystem};

use neptron_types::{GpuCaps, Modeline, Rect, TvStandard};

use super::fit::fit_larger;
use super::picture::tv_adjusted;
use super::placement::{centre, filter_for, line_crop, whole_u32};
use super::settings::Effective;
use super::source::div_round;
use super::{
    Considered, ConsoleWidth, Dropped, FORCE_50_MHZ, FORCE_60_MHZ,
    OVERSCAN_CROP_MAX_LINES_PER_EDGE, OrientedSource, OverscanCrop, PictureStyle, Placement, Plan,
    Proposal, REFRESH_MATCH_MHZ, RefreshKind, RefreshPolicy, RefreshTarget, Rung, ScaleClaim,
    SkippedTarget, SwitchresReason, Timing, TvWidth, walk_ladder,
};

/// The largest difference between the game's rate and the field rate of a
/// TV mode that shows no speed alert, in parts per million of the field
/// rate: the one alert threshold of every display class, 1 %.
///
/// The game always runs at the field rate, one frame per flip, and the
/// session always sets the audio run rate to the field rate that the
/// driver reads back, so the pitch follows the field rate at every
/// difference, with no repeated or dropped frame. This bound is only the
/// threshold of the alert ([`Timing::changes_speed`]): the standard fixes
/// the rate, so the user cannot choose another, and a difference this
/// small is not worth an alert.
pub const TV_SPEED_SILENT_PPM: u32 = super::SPEED_ALERT_MIN_PPM;

/// The plan on a TV profile: the modes of the standard's fixed table, no
/// Switchres.
///
/// A progressive game walks: its lines centred in the progressive mode
/// (240p or 288p); the progressive mode with up to
/// [`OVERSCAN_CROP_MAX_LINES_PER_EDGE`] lines hidden per edge; the
/// interlaced mode (480i or 576i) with its lines 1:1; the fit into the
/// progressive mode. An interlaced game takes the interlaced mode first.
/// No exact rung scales a line. The game runs at the field rate of the
/// mode; a doubled or forced rate is a skipped target, because the
/// standard fixes the rate. `2x`, `3x` and `4x` have no mode: their
/// multiples are dropped, and the walk goes on as for `native`.
pub(crate) fn tv_plan(
    source: &OrientedSource,
    settings: &Effective,
    standard: TvStandard,
    caps: &GpuCaps,
) -> Plan {
    let tv = Tv {
        source,
        settings,
        modes: standard.modes(),
        system: if standard.lines() == 525 {
            LineSystem::L525
        } else {
            LineSystem::L625
        },
    };
    let mut considered: Vec<Considered> = walk_ladder(settings.style)
        .iter()
        .filter_map(|&rung| match rung {
            Rung::Multiple(factor) => {
                Some(tv.dropped(rung, PROGRESSIVE, Dropped::TvNoMultiple { factor }))
            }
            _ => None,
        })
        .collect();
    if source.interlaced {
        considered.push(tv.interlaced(Rung::Native, caps));
        considered.push(tv.dropped(Rung::Interlaced, INTERLACED, Dropped::SameAsNative));
    } else if tv.fit_mode() {
        considered.extend(
            tv.progressive_native()
                .into_iter()
                .map(|c| tv.exact_or_fit(c)),
        );
        let interlaced = tv.interlaced(Rung::Interlaced, caps);
        considered.push(tv.exact_or_fit(interlaced));
    } else {
        considered.extend(tv.progressive_native());
        let fit = settings.asks_fit(source);
        considered.push(if fit {
            // The fit fills the progressive mode with no flicker.
            tv.dropped(
                Rung::Interlaced,
                INTERLACED,
                Dropped::VerticalFit {
                    fill_permille: tv.interlaced_fill_permille(),
                    interlaced: true,
                },
            )
        } else {
            tv.interlaced(Rung::Interlaced, caps)
        });
    }
    let fit = settings.asks_fit(source);
    if caps.interlace && tv.taller_than_progressive() && !fit {
        // A game taller than the progressive mode and its crop keeps
        // twice the lines in the interlaced mode, so its fit goes there.
        considered.push(tv.proposal(Rung::Fitted, INTERLACED, Fit::Fill));
    }
    considered.push(tv.proposal(Rung::Fitted, PROGRESSIVE, Fit::Fill));
    Plan {
        source: *source,
        style: settings.style,
        refresh: settings.refresh,
        horizontal: None,
        skipped: skipped(settings.refresh, source.refresh_mhz),
        considered,
        held_whole: None,
        interlace_held_by_gpu: !caps.interlace,
        interlace_frames_only: false,
    }
}

/// Index of the progressive mode in [`TvStandard::modes`].
const PROGRESSIVE: usize = 0;
/// Index of the interlaced mode in [`TvStandard::modes`].
const INTERLACED: usize = 1;

struct Tv<'a> {
    source: &'a OrientedSource,
    settings: &'a Effective,
    modes: [Modeline; 2],
    system: LineSystem,
}

/// How the game's lines sit in a TV mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fit {
    /// One game line per mode line, centred, less the lines of the
    /// overscan crop at the top and the bottom.
    Exact { crop: Option<OverscanCrop> },
    /// The game fills the active lines, scaled.
    Fill,
}

impl Tv<'_> {
    /// The game's share of the active lines of the interlaced mode, in
    /// per mille.
    fn interlaced_fill_permille(&self) -> u32 {
        let lines = u32::from(self.source.height) * 1_000;
        (lines / u32::from(self.modes[INTERLACED].vactive.max(1))).min(1_000)
    }

    /// The picture mode `fit` for a progressive game. Its fitted rung
    /// keeps the shape of the game ([`Tv::fill_size`]); the fitted rung of
    /// every other mode spans the active lines with the width of its rule.
    fn fit_mode(&self) -> bool {
        self.settings.style == PictureStyle::Fit && !self.source.interlaced
    }

    /// The picture mode `fit`: an exact picture stays only where it is as
    /// large as the fit of the progressive mode ([`fit_larger`]). The
    /// shares are the lines of each picture over the active lines.
    fn exact_or_fit(&self, considered: Considered) -> Considered {
        let Ok(proposal) = &considered.outcome else {
            return considered;
        };
        let progressive = &self.modes[PROGRESSIVE];
        let fit_lines = self.fill_size(progressive).1;
        let share = |lines: u32, mode: &Modeline| {
            let share = u64::from(lines) * 1_000 / u64::from(mode.vactive.max(1));
            u32::try_from(share.min(1_000)).unwrap_or(1_000)
        };
        let fill = share(proposal.placement.dest.h, &proposal.mode);
        let cut = proposal.overscan_crop.map_or(0, |crop| crop.lines());
        match fit_larger(
            fill,
            share(fit_lines, progressive),
            cut,
            proposal.mode.interlace,
        ) {
            Some(reason) => Considered {
                outcome: Err(reason),
                ..considered
            },
            None => considered,
        }
    }

    /// The width and the lines of the fit in `mode`: the active lines, or
    /// fewer for a game that is wider than the safe width at that height.
    /// The width keeps the shape that the width rule gives the game at its
    /// own lines ([`width::shape_samples`]), scaled with the lines. A width
    /// rule other than `aspect` gives its own width over the active lines.
    fn fill_size(&self, mode: &Modeline) -> (u32, u32) {
        let source = self.source;
        let lines = u32::from(mode.vactive);
        let safe = u32::from(TV_SAFE_WIDTH_SAMPLES.min(mode.hactive));
        let fields = if mode.interlace { 2 } else { 1 };
        if self.settings.tv_width != TvWidth::Aspect {
            let field_lines = u16::try_from(lines.div_ceil(fields)).unwrap_or(u16::MAX);
            let w = width::tv_samples(
                self.settings.tv_width,
                self.system,
                source.width,
                source.height,
                source.aspect_milli,
                field_lines,
            );
            return (w.min(safe), lines);
        }
        let own_field_lines =
            u16::try_from(u32::from(source.height).div_ceil(fields)).unwrap_or(u16::MAX);
        let own = u64::from(width::shape_samples(
            self.settings.arcade,
            self.system,
            source.width,
            source.height,
            source.aspect_milli,
            own_field_lines,
        ));
        let height = u64::from(source.height.max(1));
        let w = div_round(own * u64::from(lines), height);
        if w <= safe {
            return (w.max(1), lines);
        }
        let h = u64::from(safe) * height / own.max(1);
        (safe, u32::try_from(h).unwrap_or(lines).clamp(1, lines))
    }

    /// The source has more lines than the progressive mode shows with the
    /// overscan crop.
    fn taller_than_progressive(&self) -> bool {
        let reach = self.modes[PROGRESSIVE].vactive + 2 * OVERSCAN_CROP_MAX_LINES_PER_EDGE;
        self.source.height > reach
    }

    /// Rung 1 of a progressive game: centred when its lines fit, else the
    /// drop and, when at most the crop bound per edge is missing, the crop.
    fn progressive_native(&self) -> Vec<Considered> {
        let lines = self.source.height;
        let capacity = self.modes[PROGRESSIVE].vactive;
        if lines <= capacity {
            return vec![self.proposal(Rung::Native, PROGRESSIVE, Fit::Exact { crop: None })];
        }
        let mut out = vec![self.dropped(
            Rung::Native,
            PROGRESSIVE,
            Dropped::TvLines {
                lines,
                mode_lines: capacity,
            },
        )];
        let lines_per_edge = (lines - capacity).div_ceil(2);
        if lines_per_edge <= OVERSCAN_CROP_MAX_LINES_PER_EDGE {
            let crop = OverscanCrop {
                lines_per_edge,
                asked_lines: lines,
                capacity_lines: capacity,
            };
            out.push(self.proposal(Rung::Native, PROGRESSIVE, Fit::Exact { crop: Some(crop) }));
        }
        out
    }

    /// The interlaced mode with the game's lines 1:1: rung 1 of an
    /// interlaced game, rung 3 of a progressive game too tall for the
    /// progressive mode and its crop.
    fn interlaced(&self, rung: Rung, caps: &GpuCaps) -> Considered {
        let lines = self.source.height;
        if !self.source.interlaced {
            let progressive = self.modes[PROGRESSIVE].vactive;
            let reach = progressive + 2 * OVERSCAN_CROP_MAX_LINES_PER_EDGE;
            let limit = if lines <= progressive {
                Some(progressive)
            } else {
                (lines <= reach).then_some(reach)
            };
            if let Some(progressive_max) = limit {
                let reason = Dropped::FitsProgressive {
                    lines,
                    progressive_max,
                };
                return self.dropped(rung, INTERLACED, reason);
            }
        }
        if !caps.interlace {
            return self.dropped(rung, INTERLACED, Dropped::NoInterlace);
        }
        let capacity = self.modes[INTERLACED].vactive;
        if lines > capacity {
            let reason = Dropped::TvLines {
                lines,
                mode_lines: capacity,
            };
            return self.dropped(rung, INTERLACED, reason);
        }
        self.proposal(rung, INTERLACED, Fit::Exact { crop: None })
    }

    fn dropped(&self, rung: Rung, index: usize, reason: Dropped) -> Considered {
        Considered {
            rung,
            target: self.target(&self.modes[index]),
            outcome: Err(reason),
        }
    }

    fn proposal(&self, rung: Rung, index: usize, fit: Fit) -> Considered {
        let mode = self.modes[index];
        let target = self.target(&mode);
        let crop = match fit {
            Fit::Exact { crop } => crop,
            Fit::Fill => None,
        };
        let (placement, picture) =
            tv_adjusted(self.placement(&mode, fit), &mode, self.settings.picture);
        Considered {
            rung,
            target,
            outcome: Ok(Proposal {
                mode,
                source_index: index,
                horizontal: None,
                placement,
                timing: Timing {
                    game_mhz: self.source.refresh_mhz,
                    target,
                    line_rate_mhz: mode.line_rate_mhz(),
                    field_rate_mhz: mode.field_rate_mhz(),
                    speed_match_mhz: REFRESH_MATCH_MHZ,
                },
                bordered: matches!(fit, Fit::Exact { .. }) && self.shown_lines(crop) < mode.vactive,
                strategy_replaced: None,
                padding: None,
                overscan_crop: crop,
                console_width: ConsoleWidth::Switchres(SwitchresReason::NotCrt),
                picture,
            }),
        }
    }

    /// The game's lines after the crop.
    fn shown_lines(&self, crop: Option<OverscanCrop>) -> u16 {
        self.source
            .height
            .saturating_sub(crop.map_or(0, |c| c.lines()))
    }

    /// Where the game sits: its lines 1:1 and centred, or filling the
    /// active lines; the width by the `tv_width` rule, centred.
    fn placement(&self, mode: &Modeline, fit: Fit) -> Placement {
        let source = self.source;
        let (y, h, claim_y, crop_per_edge) = match fit {
            Fit::Exact { crop } => {
                let lines = self.shown_lines(crop);
                let mut y = centre(mode.vactive, u32::from(lines));
                if mode.interlace {
                    // An odd offset would put line 0 of an interlaced
                    // source in the second field and swap the field order.
                    y &= !1;
                }
                (
                    y,
                    u32::from(lines),
                    Some(1),
                    crop.map_or(0, |c| c.lines_per_edge),
                )
            }
            Fit::Fill if self.fit_mode() => {
                let h = self.fill_size(mode).1;
                let mut y = centre(mode.vactive, h);
                if mode.interlace {
                    y &= !1;
                }
                (y, h, whole_u32(h, source.height), 0)
            }
            Fit::Fill => (
                0,
                u32::from(mode.vactive),
                whole_u32(u32::from(mode.vactive), source.height),
                0,
            ),
        };
        // The aspect holds for the whole frame: a crop hides lines and does
        // not change the width; a fit spans the active lines.
        let frame_lines = match fit {
            Fit::Exact { .. } => u32::from(source.height),
            Fit::Fill => h,
        };
        let fields = if mode.interlace { 2 } else { 1 };
        let field_lines = u16::try_from(frame_lines.div_ceil(fields)).unwrap_or(u16::MAX);
        let clock = match fit {
            Fit::Exact { .. } => self.clock_width(mode),
            Fit::Fill => None,
        };
        let w = if fit == Fit::Fill && self.fit_mode() {
            self.fill_size(mode).0
        } else if let Some(w) = clock {
            w
        } else if self.settings.arcade && self.settings.tv_width == TvWidth::Aspect {
            width::board_samples(
                self.system,
                source.width,
                source.height,
                source.aspect_milli,
                field_lines,
            )
        } else {
            width::tv_samples(
                self.settings.tv_width,
                self.system,
                source.width,
                source.height,
                source.aspect_milli,
                field_lines,
            )
        }
        .min(u32::from(mode.hactive));
        let scale = ScaleClaim {
            x: whole_u32(w, source.width),
            y: claim_y,
        };
        Placement {
            crop: line_crop(source, crop_per_edge),
            dest: Rect {
                x: centre(mode.hactive, w),
                y,
                w,
                h,
            },
            filter: filter_for(scale),
            scale,
        }
    }

    /// The width of a console picture whose lines sit one on one line of
    /// `mode`, from the console's active time: the timing row of the
    /// game's width for the consoles of the mode's field rate. A PAL
    /// console draws its 288 lines at the width of its 240 lines, so the
    /// lines of the frame do not change it. `None` for the rules
    /// `integer` and `fill`, an arcade board, a turned frame, a frame
    /// that is not 4:3, or a console with no timing row for the width.
    fn clock_width(&self, mode: &Modeline) -> Option<u32> {
        let source = self.source;
        let four_thirds = source.aspect_milli.abs_diff(FOUR_THIRDS_MILLI) <= 1;
        if self.settings.tv_width != TvWidth::Aspect
            || self.settings.arcade
            || source.turned
            || !four_thirds
        {
            return None;
        }
        let rate = u32::try_from(mode.field_rate_mhz()).unwrap_or(u32::MAX);
        let time = self.settings.console?.time_for(source.width, rate)?;
        Some(width::clock_samples(
            source.width,
            time.picture_ps(source.width),
            mode.pclock_hz,
        ))
    }

    /// The field rate of the mode. A game near half of it shows each
    /// frame twice.
    fn target(&self, mode: &Modeline) -> RefreshTarget {
        let field = mode.field_rate_mhz();
        let game = u64::from(self.source.refresh_mhz);
        let repeat = if field.abs_diff(2 * game) < field.abs_diff(game) {
            2
        } else {
            1
        };
        RefreshTarget {
            kind: RefreshKind::Tv,
            rate_mhz: u32::try_from(field).unwrap_or(u32::MAX),
            repeat,
        }
    }
}

/// The rate that the refresh choice asks for, which a TV cannot give: the
/// standard fixes the field rate.
fn skipped(policy: RefreshPolicy, game_mhz: u32) -> Vec<SkippedTarget> {
    let asked = match policy {
        RefreshPolicy::Exact => return Vec::new(),
        RefreshPolicy::ExactX2 => (RefreshKind::Double, u64::from(game_mhz) * 2),
        RefreshPolicy::Force50 => (RefreshKind::Forced50, u64::from(FORCE_50_MHZ)),
        RefreshPolicy::Force60 => (RefreshKind::Forced60, u64::from(FORCE_60_MHZ)),
    };
    vec![SkippedTarget {
        kind: asked.0,
        rate_mhz: asked.1,
    }]
}
