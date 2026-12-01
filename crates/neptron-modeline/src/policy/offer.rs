use neptron_types::{
    GpuCaps, Modeline, MonitorKind, MonitorProfile, Rotation, ScanlineKind, ScanlineMode,
    ScreenClass, SourceGeometry, scanlines_for,
};

use super::choose::mode_refusal;
use super::{
    Considered, Notice, PictureStyle, Plan, PolicyError, PolicySettings, RefreshKind,
    RefreshPolicy, Rung, decide_shown,
};

/// The scanline settings of a candidate: the resolved values of
/// `display.scanlines` and `display.scanline_strength`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ScanlineChoice {
    /// The scanline mode.
    pub mode: ScanlineMode,
    /// How much a dark line loses, in whole percent.
    pub strength_percent: u8,
}

impl ScanlineChoice {
    /// No scanlines: what the engine draws until the session passes the
    /// settings.
    pub const OFF: Self = Self {
        mode: ScanlineMode::Off,
        strength_percent: 0,
    };
}

/// Why the policy does not offer a candidate on the connected display.
/// The menus grey the option and the app maps each reason to its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeclineReason {
    /// The plan of the candidate has no picture: nothing validates. A
    /// stored candidate shows the picture of `auto`, or else of `fit`
    /// ([`super::decide_shown`]), when one has a picture.
    NoPicture,
    /// A TV standard fixes the field rate: only `exact` applies.
    RateFixedByTv {
        /// The refresh choice that was asked.
        asked: RefreshPolicy,
    },
    /// A flat panel runs at the rates of its own modes: only `exact`
    /// applies.
    RateOfPanel {
        /// The refresh choice that was asked.
        asked: RefreshPolicy,
    },
    /// No range of the CRT profile covers the asked rate.
    RateNotCovered {
        /// The refresh choice that was asked.
        asked: RefreshPolicy,
        /// The asked field rate, in millihertz.
        rate_mhz: u64,
    },
    /// A range covers the asked rate, but the winner runs at another rate:
    /// no mode at the asked rate validates, or a mode at another rate (an
    /// exact picture or a fit) ranks before every mode at the asked one.
    /// Where the winner runs at the asked rate, also as a soft fit, the
    /// option is offered: it gives the rate it names, and the notice names
    /// the soft picture.
    RateNotHeld {
        /// The refresh choice that was asked.
        asked: RefreshPolicy,
    },
    /// `native` or a multiple on a CRT or a TV: the display (the monitor
    /// with its video output) cannot show that rung whole at the rate of
    /// the winner, and the winner is another one. The policy does not tell the limit of the monitor from
    /// the limit of the output: that would need a second decision with
    /// other limits.
    NotShownHere {
        /// The picture mode that was asked.
        asked: PictureStyle,
        /// The rung that the display shows in its place.
        shown: Rung,
    },
    /// A multiple on a CRT or a TV: the asked rung is reachable whole at
    /// the rate of the winner, but the winner, a smaller whole multiple,
    /// ranks first and fills more of the screen height (its padding leaves
    /// fewer empty lines). The order of the plan is the policy of `auto`'s
    /// walk and does not change.
    SmallerFillsMore {
        /// The picture mode that was asked.
        asked: PictureStyle,
        /// The rung that the display shows in its place.
        shown: Rung,
    },
    /// `native` or a multiple on a CRT or a TV: the asked rung is reachable
    /// whole at the rate of the winner, but the winner, the interlaced
    /// picture, ranks first and fills more of the screen height.
    InterlacedFillsMore {
        /// The picture mode that was asked.
        asked: PictureStyle,
    },
    /// `native` or a multiple on a flat panel: the factor does not fit the
    /// panel, and the winner is a smaller one or the fit.
    TooLargeForScreen {
        /// The picture mode that was asked.
        asked: PictureStyle,
        /// The rung that the panel shows in its place.
        shown: Rung,
    },
    /// `sharp`: no exact mode validates, the winner is the fit.
    NoExactMode,
    /// `speed` on a TV: its one field rate leaves no speed to choose.
    OneRateOnTv,
    /// `speed`: the winner still changes the game's speed by more than
    /// 0.5 % of the shown rate, the bound of the audio rate control, so the
    /// mode does not give what it names.
    SpeedNotHeld,
}

/// What the scanline settings give on the winner of a candidate. The
/// renderer draws by the rule of `neptron_types::scanlines_for`; this is
/// that rule read back, so the app can say why none show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScanlineOutcome {
    /// The renderer draws scanlines.
    Drawn,
    /// The settings ask for none here: `off`, or `auto` on a screen where
    /// `auto` draws none.
    NotAsked,
    /// The strength is 0.
    NoStrength,
    /// The mode is interlaced: no scanline is drawn on one.
    Interlaced,
    /// The picture has no whole vertical multiple of 2 or more.
    NoWholeMultiple,
}

/// A candidate that the display gives: the plan, the winner the validator
/// accepted, its notice and its scanlines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offered {
    /// The plan of the candidate, from [`decide`].
    pub plan: Plan,
    /// Index of the winner in [`Plan::considered`].
    pub winner: usize,
    /// The notice of the winner, from [`notice`].
    pub notice: Option<Notice>,
    /// What the scanline settings give on the winner.
    pub scanlines: ScanlineOutcome,
}

/// A candidate that the display does not give, and what it would show in
/// its place. A stored candidate of this kind still runs: the engine shows
/// the winner of the same plan, which the validator accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declined {
    /// Why.
    pub reason: DeclineReason,
    /// The plan of the candidate.
    pub plan: Plan,
    /// Index of the winner the display shows in its place, or `None` when
    /// nothing validates.
    pub winner: Option<usize>,
    /// What the scanline settings give on that winner, or `None` with no
    /// winner.
    pub scanlines: Option<ScanlineOutcome>,
}

/// The answer for one candidate.
pub type Offer = Result<Offered, Declined>;

/// The answer for one option of the picture mode row or the refresh row.
/// A pick stores the option at a level; the engine then runs the pair of
/// that option and the stored value of the other row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowAnswer {
    /// The pair of the option and the stored value of the other row is
    /// offered: a pick sets this row only.
    Plain(Offered),
    /// The pair with the stored value of the other row is declined, and
    /// the pair with the other row at Auto is offered: a pick sets this row
    /// and the other row to Auto, at the same level, in the same write.
    ResetsOther {
        /// The answer for the pair with the other row at Auto.
        offered: Offered,
        /// Why the pair with the stored value of the other row is
        /// declined.
        stored_pair: DeclineReason,
    },
    /// The pair with the other row at Auto is declined too: the option is
    /// greyed with this reason, which is a reason of this row alone.
    Declined(Declined),
}

impl RowAnswer {
    /// The answer of the pair that a pick runs: the offered pair, or the
    /// declined pair with the other row at Auto.
    pub fn offer(&self) -> Result<&Offered, &Declined> {
        match self {
            Self::Plain(offered) | Self::ResetsOther { offered, .. } => Ok(offered),
            Self::Declined(declined) => Err(declined),
        }
    }
}

/// What a selectable option judged for several sources does not give to
/// every one of them ([`for_every_game`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SomeGames {
    /// Some sources decline the option for this reason, a reason of its
    /// own row: the reason of the first such source.
    Declined(DeclineReason),
    /// Some sources give the option only with the other row at Auto: for
    /// them the pair that the pick stores is declined, and the engine shows
    /// the safe picture of 8.7.
    NeedOtherAtAuto,
}

/// An option of a row, with what it does not give to every game when the
/// answer covers more than one source ([`for_every_game`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowChoice {
    /// The answer.
    pub answer: RowAnswer,
    /// For a selectable option judged for more than one source: what some
    /// of the sources do not get. A reason of this row comes before the
    /// need of the other row at Auto. `None` when every source gets it,
    /// and for one source.
    pub not_for_every_game: Option<SomeGames>,
}

/// The answers for the options of the two menu rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PictureChoices {
    /// Each picture mode, in the order of [`PictureStyle::ALL`].
    pub modes: Vec<(PictureStyle, RowChoice)>,
    /// Each refresh choice, in the order of [`RefreshPolicy::ALL`].
    pub refresh: Vec<(RefreshPolicy, RowChoice)>,
}

/// The sources that Settings > Display judges its options for: that page
/// writes the global level, which every game reads, and the policy has no
/// list of every game. Each entry is a real shape that the others do not
/// cover; the geometry and the rate are those of the arcade table of the
/// policy tests (`docs/spec/arcade.md` for the boards):
///
/// - Game Boy, 160x144 at 59.728 Hz, aspect 10:9: a small frame, which
///   needs the largest multiples.
/// - SNES, 256x224 at 60.099 Hz: the common 60 Hz console frame.
/// - PlayStation, 320x240 at 59.826 Hz: a full 240-line frame at 60 Hz.
/// - NES PAL, 256x240 at 50.007 Hz: a 50 Hz console.
/// - Amiga PAL, 320x256 at 49.920 Hz: a tall 50 Hz frame, more lines than
///   a 60 Hz mode holds at 15 kHz.
/// - PlayStation 480i, 640x480 interlaced at 59.940 Hz: an interlaced
///   source.
/// - Neo Geo, 304x224 at 59.180 Hz: a board rate more than 0.5 % off 60 Hz,
///   which a panel at 60 Hz cannot hold at its speed.
/// - Mortal Kombat, 400x256 at 54.700 Hz: a board rate far from 50 and
///   60 Hz.
/// - DoDonPachi, 320x240 turned at 57.550 Hz: a vertical board, the only
///   case where `display.vertical` and the fit of a turned game act.
/// - DOS VGA, 640x480 progressive at 59.940 Hz: a 480-line progressive
///   frame.
pub const REFERENCE_SOURCES: [SourceGeometry; 10] = [
    reference(160, 144, 59_728, 1_111, false, Rotation::R0),
    reference(256, 224, 60_099, 1_333, false, Rotation::R0),
    reference(320, 240, 59_826, 1_333, false, Rotation::R0),
    reference(256, 240, 50_007, 1_333, false, Rotation::R0),
    reference(320, 256, 49_920, 1_333, false, Rotation::R0),
    reference(640, 480, 59_940, 1_333, true, Rotation::R0),
    reference(304, 224, 59_180, 1_333, false, Rotation::R0),
    reference(400, 256, 54_700, 1_333, false, Rotation::R0),
    reference(320, 240, 57_550, 1_333, false, Rotation::R90),
    reference(640, 480, 59_940, 1_333, false, Rotation::R0),
];

/// Scanlines show on a flat panel: the mode `on` with a strength above 0.
/// `auto` draws none on a panel. The policy then keeps a whole vertical
/// multiple. The engine and [`offer`] read this one rule.
pub fn panel_scanlines(kind: &MonitorKind, scanlines: ScanlineChoice) -> bool {
    matches!(kind, MonitorKind::FlatPanel { .. })
        && scanlines.mode == ScanlineMode::On
        && scanlines.strength_percent > 0
}

/// Which reasons a decision of [`judge`] checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Judge {
    /// A stored candidate, or an option of the picture mode row: the
    /// refresh reasons where the display reads the refresh choice (a CRT),
    /// then the mode reasons.
    Candidate,
    /// An option of the refresh row: the refresh reasons on every display,
    /// then the mode reasons. A TV and a flat panel do not read the
    /// refresh choice, so they give none but `exact`.
    RefreshOption,
}

/// The one decision of a candidate (the picture mode and the refresh
/// choice of `settings`, with `scanlines`) on the connected display: the
/// same [`decide`] and [`choose`] as the engine, then the refusal rules.
/// The app names a stored candidate that it declines. A TV and a flat
/// panel do not read the refresh choice, so it declines nothing there.
///
/// `validate` is the validator of the engine.
///
/// # Errors
///
/// [`PolicyError`] when the source or the profile gives no plan.
pub fn offer<E>(
    source: &SourceGeometry,
    settings: &PolicySettings,
    scanlines: ScanlineChoice,
    profile: &MonitorProfile,
    caps: &GpuCaps,
    validate: impl FnMut(&Modeline) -> Result<(), E>,
) -> Result<Offer, PolicyError> {
    let display = Display {
        source,
        scanlines,
        profile,
        caps,
    };
    judge(&display, settings, Judge::Candidate, validate)
}

/// [`offer`] for each option of the two menu rows. An option is judged
/// as the pair that a pick stores and the engine runs: the option with the
/// stored value of the other row ([`RowAnswer::Plain`]); where that pair is
/// declined, the option with the other row at Auto
/// ([`RowAnswer::ResetsOther`]); where that pair is declined too, the
/// option is greyed with the reason of that pair, a reason of the row
/// itself ([`RowAnswer::Declined`]). Auto of a row is offered with the
/// other row at Auto wherever the display shows a picture, so it is never
/// greyed there.
///
/// # Errors
///
/// [`PolicyError`] when the source or the profile gives no plan.
pub fn picture_choices<E>(
    source: &SourceGeometry,
    settings: &PolicySettings,
    scanlines: ScanlineChoice,
    profile: &MonitorProfile,
    caps: &GpuCaps,
    mut validate: impl FnMut(&Modeline) -> Result<(), E>,
) -> Result<PictureChoices, PolicyError> {
    let mut work = ChoicesWork::new(&[*source], *settings, scanlines);
    while !work.step(profile, caps, &mut validate, usize::MAX) {}
    work.finish()
}

/// The answers of [`picture_choices`] for one source, or for several as
/// one answer by [`for_every_game`], built a few decisions at a time: the
/// same decisions in the same order, so a caller with a time budget per
/// frame can spread them over frames. The inputs that are not in the work
/// (the profile, the caps and the validator) must not change between
/// steps: a caller that changes them starts a new work.
#[derive(Debug, Clone)]
pub struct ChoicesWork {
    sources: Vec<SourceGeometry>,
    settings: PolicySettings,
    scanlines: ScanlineChoice,
    /// The index of the source in work.
    next: usize,
    /// The options of the source in work.
    current: Option<Vec<RowJob>>,
    /// The answers of each source done, in order.
    done: Vec<PictureChoices>,
    /// The first error of a source that has no plan.
    error: Option<PolicyError>,
}

/// An option in work: its pair, its pair with the other row at Auto, and
/// what the decisions gave so far.
#[derive(Debug, Clone)]
struct RowJob {
    pair: PolicySettings,
    at_auto: PolicySettings,
    which: Judge,
    /// The reason of the pair, declined, while the pair with the other row
    /// at Auto waits for its decision.
    stored: Option<DeclineReason>,
    answer: Option<RowAnswer>,
}

impl ChoicesWork {
    /// A work for `sources` with `settings` and `scanlines`. One source
    /// gives its own answers; several give one answer for every game.
    pub fn new(
        sources: &[SourceGeometry],
        settings: PolicySettings,
        scanlines: ScanlineChoice,
    ) -> Self {
        Self {
            sources: sources.to_vec(),
            settings,
            scanlines,
            next: 0,
            current: None,
            done: Vec::with_capacity(sources.len()),
            error: None,
        }
    }

    /// Makes at most `budget` decisions. Returns whether the work is done.
    pub fn step<E>(
        &mut self,
        profile: &MonitorProfile,
        caps: &GpuCaps,
        mut validate: impl FnMut(&Modeline) -> Result<(), E>,
        budget: usize,
    ) -> bool {
        let mut left = budget;
        while let Some(source) = self.sources.get(self.next) {
            let display = Display {
                source,
                scanlines: self.scanlines,
                profile,
                caps,
            };
            let jobs = self.current.get_or_insert_with(|| row_jobs(&self.settings));
            let mut failed = None;
            for job in jobs.iter_mut() {
                while job.answer.is_none() {
                    if left == 0 {
                        return false;
                    }
                    left -= 1;
                    if let Err(error) = advance(job, &display, &mut validate) {
                        failed = Some(error);
                        break;
                    }
                }
                if failed.is_some() {
                    break;
                }
            }
            let jobs = self.current.take().unwrap_or_default();
            match failed {
                Some(error) => {
                    self.error.get_or_insert(error);
                }
                None => self.done.extend(assemble(jobs)),
            }
            self.next += 1;
        }
        true
    }

    /// The answers: of the one source, or one answer for every source that
    /// has a plan.
    ///
    /// # Errors
    ///
    /// [`PolicyError`] of the first source with no plan, when no answer is
    /// there.
    pub fn finish(self) -> Result<PictureChoices, PolicyError> {
        let answer = if self.sources.len() == 1 {
            self.done.into_iter().next()
        } else {
            for_every_game(&self.done)
        };
        match (answer, self.error) {
            (Some(answer), _) => Ok(answer),
            (None, Some(error)) => Err(error),
            (None, None) => Err(PolicyError::EmptySource {
                width: 0,
                height: 0,
                refresh_mhz: 0,
            }),
        }
    }
}

/// The options of the two rows for the stored pair of `settings`, in the
/// order of [`PictureStyle::ALL`] then [`RefreshPolicy::ALL`].
fn row_jobs(settings: &PolicySettings) -> Vec<RowJob> {
    let modes = PictureStyle::ALL.into_iter().map(|style| {
        let pair = PolicySettings { style, ..*settings };
        RowJob {
            pair,
            at_auto: PolicySettings {
                refresh: RefreshPolicy::Exact,
                ..pair
            },
            which: Judge::Candidate,
            stored: None,
            answer: None,
        }
    });
    let refresh = RefreshPolicy::ALL.into_iter().map(|refresh| {
        let pair = PolicySettings {
            refresh,
            ..*settings
        };
        RowJob {
            pair,
            at_auto: PolicySettings {
                style: PictureStyle::Auto,
                ..pair
            },
            which: Judge::RefreshOption,
            stored: None,
            answer: None,
        }
    });
    modes.chain(refresh).collect()
}

/// One decision for `job`: its pair, or else its pair with the other row
/// at Auto.
fn advance<E>(
    job: &mut RowJob,
    display: &Display<'_>,
    validate: impl FnMut(&Modeline) -> Result<(), E>,
) -> Result<(), PolicyError> {
    match job.stored {
        None => match judge(display, &job.pair, job.which, validate)? {
            Ok(offered) => job.answer = Some(RowAnswer::Plain(offered)),
            Err(declined) if job.pair == job.at_auto => {
                job.answer = Some(RowAnswer::Declined(declined));
            }
            Err(declined) => job.stored = Some(declined.reason),
        },
        Some(stored_pair) => {
            job.answer = Some(match judge(display, &job.at_auto, job.which, validate)? {
                Ok(offered) => RowAnswer::ResetsOther {
                    offered,
                    stored_pair,
                },
                Err(declined) => RowAnswer::Declined(declined),
            });
        }
    }
    Ok(())
}

/// The answers of the rows of one source, from its finished jobs: `None`
/// when a job has no answer.
fn assemble(jobs: Vec<RowJob>) -> Option<PictureChoices> {
    let mut answers = Vec::with_capacity(jobs.len());
    for job in jobs {
        answers.push(RowChoice {
            answer: job.answer?,
            not_for_every_game: None,
        });
    }
    let mut answers = answers.into_iter();
    let modes = PictureStyle::ALL
        .into_iter()
        .zip(answers.by_ref())
        .collect();
    let refresh = RefreshPolicy::ALL.into_iter().zip(answers).collect();
    Some(PictureChoices { modes, refresh })
}

/// The answers of [`picture_choices`] for several sources, as one answer
/// for a page that writes for every game: an option declined for every
/// source is greyed with the reason of the first; else it is selectable,
/// plain where some source gives the pair with the stored value of the
/// other row, else with the reset of the other row, and with the reason of
/// the first source that the stored pair does not give
/// ([`RowChoice::not_for_every_game`]). The detail of the option is the
/// answer of the first source that gives it. `None` for no source.
pub fn for_every_game(per_source: &[PictureChoices]) -> Option<PictureChoices> {
    let first = per_source.first()?;
    let modes = (0..first.modes.len())
        .map(|i| {
            let answers: Vec<&RowAnswer> = per_source
                .iter()
                .filter_map(|c| c.modes.get(i))
                .map(|(_, r)| &r.answer)
                .collect();
            (
                first.modes[i].0,
                combine(&first.modes[i].1.answer, &answers),
            )
        })
        .collect();
    let refresh = (0..first.refresh.len())
        .map(|i| {
            let answers: Vec<&RowAnswer> = per_source
                .iter()
                .filter_map(|c| c.refresh.get(i))
                .map(|(_, r)| &r.answer)
                .collect();
            (
                first.refresh[i].0,
                combine(&first.refresh[i].1.answer, &answers),
            )
        })
        .collect();
    Some(PictureChoices { modes, refresh })
}

/// One answer for the answers of an option on several sources, of which
/// `first` is the first.
fn combine(first: &RowAnswer, answers: &[&RowAnswer]) -> RowChoice {
    let plain = answers.iter().find_map(|a| match a {
        RowAnswer::Plain(offered) => Some(offered),
        RowAnswer::ResetsOther { .. } | RowAnswer::Declined(_) => None,
    });
    let reset = answers.iter().find_map(|a| match a {
        RowAnswer::ResetsOther {
            offered,
            stored_pair,
        } => Some((offered, *stored_pair)),
        RowAnswer::Plain(_) | RowAnswer::Declined(_) => None,
    });
    let own_reason = answers.iter().find_map(|a| match a {
        RowAnswer::Declined(declined) => Some(SomeGames::Declined(declined.reason)),
        RowAnswer::Plain(_) | RowAnswer::ResetsOther { .. } => None,
    });
    match (plain, reset) {
        (Some(offered), reset) => RowChoice {
            answer: RowAnswer::Plain(offered.clone()),
            not_for_every_game: own_reason.or_else(|| reset.map(|_| SomeGames::NeedOtherAtAuto)),
        },
        (None, Some((offered, stored_pair))) => RowChoice {
            answer: RowAnswer::ResetsOther {
                offered: offered.clone(),
                stored_pair,
            },
            not_for_every_game: own_reason,
        },
        (None, None) => RowChoice {
            answer: first.clone(),
            not_for_every_game: None,
        },
    }
}

/// The inputs of a decision that every candidate shares.
struct Display<'a> {
    source: &'a SourceGeometry,
    scanlines: ScanlineChoice,
    profile: &'a MonitorProfile,
    caps: &'a GpuCaps,
}

/// The decision of one candidate, with the reasons of `which`.
fn judge<E>(
    display: &Display<'_>,
    settings: &PolicySettings,
    which: Judge,
    mut validate: impl FnMut(&Modeline) -> Result<(), E>,
) -> Result<Offer, PolicyError> {
    let Display {
        source,
        scanlines,
        profile,
        caps,
    } = *display;
    let settings = PolicySettings {
        panel_scanlines: panel_scanlines(&profile.kind, scanlines),
        ..*settings
    };
    let shown = decide_shown(source, &settings, profile, caps, &mut validate)?;
    let notice = shown.notice();
    let fallback = shown.fallback;
    let plan = shown.plan;
    let winner = shown.winner.map(|(index, ())| index);
    let Some((index, considered, proposal)) = winner.and_then(|index| {
        let considered = plan.considered.get(index)?;
        let proposal = *considered.outcome.as_ref().ok()?;
        Some((index, considered, proposal))
    }) else {
        return Ok(Err(Declined {
            reason: DeclineReason::NoPicture,
            plan,
            winner: None,
            scanlines: None,
        }));
    };
    let refresh = || refresh_refusal(&plan, &profile.kind, settings.refresh, considered);
    let mode = || match fallback {
        // A picture of another mode: the mode of the settings has none.
        // Auto has none of its own, and takes the Fill picture.
        Some(_) if settings.style != PictureStyle::Auto => Some(DeclineReason::NoPicture),
        Some(_) => None,
        None => mode_refusal(&plan, settings.style, considered),
    };
    let reason = match which {
        Judge::Candidate => match profile.kind {
            MonitorKind::Crt { .. } => refresh().or_else(mode),
            MonitorKind::Tv { .. } | MonitorKind::FlatPanel { .. } => mode(),
        },
        Judge::RefreshOption => refresh().or_else(mode),
    };
    let reason = reason.map(|reason| ranked_after(reason, &plan, considered, &mut validate));
    let multiple = proposal.placement.vertical_multiple(source.rotation);
    let outcome = scanline_outcome(scanlines, multiple, &profile.kind, &proposal.mode);
    if let Some(reason) = reason {
        return Ok(Err(Declined {
            reason,
            plan,
            winner: Some(index),
            scanlines: Some(outcome),
        }));
    }
    Ok(Ok(Offered {
        winner: index,
        notice,
        scanlines: outcome,
        plan,
    }))
}

/// `reason`, made true where it is `NotShownHere` but the asked rung is
/// reachable whole at the target of the winner (its kind and its rate): a
/// proposal of it there, with no crop, passes `validate`, and ranks after
/// the winner. Then the reason says why the winner ranks first, from the
/// fill of the two proposals: [`DeclineReason::SmallerFillsMore`] where
/// the winner is a smaller whole multiple that fills more of the screen
/// height, [`DeclineReason::InterlacedFillsMore`] where the winner, the
/// interlaced picture, fills more. The order of the plan does not change; only the reason
/// is true.
fn ranked_after<E>(
    reason: DeclineReason,
    plan: &Plan,
    won: &Considered,
    mut validate: impl FnMut(&Modeline) -> Result<(), E>,
) -> DeclineReason {
    let DeclineReason::NotShownHere { asked, shown } = reason else {
        return reason;
    };
    let own = super::walk_ladder(asked).first().copied();
    let reachable = plan.proposals().find(|(_, c, p)| {
        Some(c.rung) == own
            && c.target.kind == won.target.kind
            && c.target.rate_mhz == won.target.rate_mhz
            && p.overscan_crop.is_none()
            && validate(&p.mode).is_ok()
    });
    let (Some((_, _, asked_proposal)), Ok(winner)) = (reachable, won.outcome.as_ref()) else {
        return reason;
    };
    let smaller = match (won.rung, own) {
        (Rung::Multiple(k), Some(Rung::Multiple(n))) => k < n,
        _ => false,
    };
    let fills_more = fill_permille(winner) > fill_permille(asked_proposal);
    if smaller && fills_more {
        DeclineReason::SmallerFillsMore { asked, shown }
    } else if fills_more && won.rung == Rung::Interlaced {
        DeclineReason::InterlacedFillsMore { asked }
    } else {
        // Not reached in the exhaustive runs of the tests: there a winner
        // that fills more than the asked rung is a smaller multiple or the
        // interlaced picture.
        reason
    }
}

/// The share of the screen height that the game fills, in per mille: the
/// lines of the game on the screen over the lines the screen scans, the
/// active lines of the mode or, for a padded picture, the lines that the
/// range forces, whichever is more.
fn fill_permille(proposal: &super::Proposal) -> u64 {
    let fields = if proposal.mode.interlace { 2 } else { 1 };
    let forced = proposal
        .padding
        .map_or(0, |p| u64::from(p.picture_lines) * fields);
    let screen = u64::from(proposal.mode.vactive).max(forced).max(1);
    u64::from(proposal.placement.dest.h) * 1_000 / screen
}

/// Why the display does not give the refresh choice `asked`, whose plan
/// has the winner `won`. `exact` is always given: it is the game's rate,
/// or the nearest the display reaches. A winner at the asked target is
/// given, a soft fit too: the option gives the rate it names.
fn refresh_refusal(
    plan: &Plan,
    kind: &MonitorKind,
    asked: RefreshPolicy,
    won: &Considered,
) -> Option<DeclineReason> {
    let wanted = match asked {
        RefreshPolicy::Exact => return None,
        RefreshPolicy::ExactX2 => RefreshKind::Double,
        RefreshPolicy::Force50 => RefreshKind::Forced50,
        RefreshPolicy::Force60 => RefreshKind::Forced60,
    };
    match kind {
        MonitorKind::Tv { .. } => Some(DeclineReason::RateFixedByTv { asked }),
        MonitorKind::FlatPanel { .. } => Some(DeclineReason::RateOfPanel { asked }),
        MonitorKind::Crt { .. } if won.target.kind == wanted => None,
        MonitorKind::Crt { .. } => Some(match plan.skipped.iter().find(|s| s.kind == wanted) {
            Some(skipped) => DeclineReason::RateNotCovered {
                asked,
                rate_mhz: skipped.rate_mhz,
            },
            None => DeclineReason::RateNotHeld { asked },
        }),
    }
}

/// The scanline rule read back for the winner: `scanlines_for` with the
/// winner's multiple, screen class and scan, and with each condition
/// lifted in turn to find the one that stops it.
fn scanline_outcome(
    scanlines: ScanlineChoice,
    multiple: Option<u16>,
    kind: &MonitorKind,
    mode: &Modeline,
) -> ScanlineOutcome {
    let screen = ScreenClass::of(kind, mode);
    let draws = |strength, multiple, interlaced| {
        scanlines_for(scanlines.mode, strength, multiple, screen, interlaced).kind
            != ScanlineKind::None
    };
    if draws(scanlines.strength_percent, multiple, mode.interlace) {
        ScanlineOutcome::Drawn
    } else if !draws(100, Some(2), false) {
        ScanlineOutcome::NotAsked
    } else if !draws(scanlines.strength_percent, Some(2), false) {
        ScanlineOutcome::NoStrength
    } else if mode.interlace {
        ScanlineOutcome::Interlaced
    } else {
        ScanlineOutcome::NoWholeMultiple
    }
}

/// A source of [`REFERENCE_SOURCES`].
const fn reference(
    width: u16,
    height: u16,
    refresh_mhz: u32,
    aspect_milli: u32,
    interlaced: bool,
    rotation: Rotation,
) -> SourceGeometry {
    SourceGeometry {
        width,
        height,
        refresh_mhz,
        aspect_milli,
        interlaced,
        rotation,
    }
}
