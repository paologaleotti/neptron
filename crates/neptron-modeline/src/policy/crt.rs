use neptron_types::{CrtRange, GpuCaps, MonitorKind, MonitorProfile};

use super::fit::{fit_larger, fit_share_permille};
use super::ladder::walk_ladder;
use super::padding::forced_picture_lines;
use super::refresh::{
    below_ranges_double_target, game_target, native_double_target, refresh_targets,
};
use super::settings::Effective;
use super::shape::{Shape, blank_lines, border_width, overscan_crop, progressive_capacity, shape};
use super::solve::solve;
use super::{
    Considered, Dropped, EXACT_SPEED_MARGIN_PPM, HorizontalStrategy, OrientedSource, PictureStyle,
    Plan, PolicyError, Proposal, REFRESH_MATCH_MHZ, RefreshKind, RefreshTarget, Rung,
    SMALL_PICTURE_MIN_PERCENT, StrategyReplaced,
};
use crate::ModelineError;

/// The inputs of a plan on a CRT profile.
pub(crate) struct Crt<'a> {
    pub(crate) source: OrientedSource,
    pub(crate) settings: Effective,
    pub(crate) profile: &'a MonitorProfile,
    pub(crate) ranges: &'a [CrtRange],
    pub(crate) caps: &'a GpuCaps,
}

/// Steps 3 to 5 on a CRT profile: every rung of the walk at every refresh
/// target, then the last resort, in preference order.
///
/// The order is: every exact rung before every fitted rung, because the
/// fitted rung is the only one that is not pixel exact; a fitted mode at a
/// doubled or forced rate never beats an exact mode at the game's rate.
/// Then refresh target (the asked target, then the game's rate). Within a
/// target, the exact rungs that are not padded, in ladder order, then the
/// padded exact rungs, the one that fills more of its picture lines first.
/// A padded mode loses to every exact mode that is not padded, so line
/// doubling or double refresh wins on 31 kHz; it still wins over a fitted
/// scale, so a handheld on 15 kHz is centred with borders.
/// The last resort is the fitted rung at whatever rate Switchres reaches,
/// so a profile that has any mode for the source gives a proposal.
///
/// The `native` style shows the game's own lines and orders by rung first
/// (`native_key`): the native rung at each target, then at twice the game's
/// rate when the refresh choice did not ask for it; rung 3; every padded
/// exact mode, the fuller first; the fitted rung.
///
/// For every style, an exact mode at the asked rate (`exact_x2`,
/// `force_50`, `force_60`) ranks before every exact mode at another rate:
/// the asked rate is the user's choice, so no fill comparison and no crop
/// overrides it.
pub(crate) fn crt_plan(crt: &Crt<'_>) -> Result<Plan, PolicyError> {
    let style = crt.settings.style;
    let rungs = walk_ladder(style);
    let (mut targets, skipped) =
        refresh_targets(crt.settings.refresh, crt.source.refresh_mhz, crt.ranges);
    let below =
        below_ranges_double_target(crt.settings.refresh, crt.source.refresh_mhz, crt.ranges);
    if let Some(double) = below {
        targets.insert(targets.len().saturating_sub(1), double);
    }
    let mut walk: Vec<(RefreshTarget, &[Rung])> = targets.iter().map(|&t| (t, rungs)).collect();
    if style == PictureStyle::Native
        && below.is_none()
        && let Some(double) =
            native_double_target(crt.settings.refresh, crt.source.refresh_mhz, crt.ranges)
    {
        walk.push((double, &[Rung::Native]));
    }

    let singles = single_ranges(crt.profile, crt.ranges);
    let mut entries = Vec::with_capacity(walk.len() * rungs.len() + 1);
    for (tier, &(target, rungs)) in walk.iter().enumerate() {
        for (place, &rung) in rungs.iter().enumerate() {
            let mut outcomes = candidate(rung, target, true, crt)?;
            // Each range alone too: the whole profile may give a mode that
            // the validator refuses (a sync pulse too long on a narrow
            // mode) where another range holds the game.
            if !rung.is_fitted() {
                outcomes.extend(per_range(rung, target, crt, &singles)?);
            }
            for (sub, outcome) in outcomes.into_iter().enumerate() {
                let outcome = vertical_fit(crt, rung, outcome);
                entries.push(entry(style, (tier, place, sub), rung, target, outcome));
            }
        }
    }
    // The exact rungs gave no mode at the game's rate (or the nearest
    // covered one): try them at the nearest rate where a range holds the
    // game's lines.
    let base = game_target(crt.source.refresh_mhz, crt.ranges);
    let exact_at_base = entries
        .iter()
        .any(|(_, c)| !c.rung.is_fitted() && c.target == base && c.outcome.is_ok());
    let window = (!exact_at_base)
        .then(|| window_target(base.rate_mhz, crt.source.height, crt.ranges))
        .flatten();
    if let Some(target) = window {
        let tier = walk.len() + 1;
        for (place, &rung) in rungs.iter().enumerate().filter(|(_, r)| !r.is_fitted()) {
            let mut outcomes = candidate(rung, target, true, crt)?;
            outcomes.extend(per_range(rung, target, crt, &singles)?);
            for (sub, outcome) in outcomes.into_iter().enumerate() {
                let outcome = vertical_fit(crt, rung, outcome);
                entries.push(entry(style, (tier, place, sub), rung, target, outcome));
            }
        }
        // The fit of the `fit` mode: the window rate holds progressive
        // lines where the game's rate holds none (384 lines up to
        // 60.000 Hz on `arcade_25`), so the fit there has no flicker. It
        // ranks before the last resort, which Switchres may interlace.
        // `display.vertical = fit` under another mode adds no fitted rung
        // at the window rate.
        if crt.settings.style == PictureStyle::Fit && crt.settings.asks_fit(&crt.source) {
            for (sub, outcome) in candidate(Rung::Fitted, target, true, crt)?
                .into_iter()
                .enumerate()
            {
                entries.push(entry(
                    style,
                    (walk.len(), 0, sub),
                    Rung::Fitted,
                    target,
                    outcome,
                ));
            }
        }
    }
    let last_resort = RefreshTarget {
        kind: RefreshKind::Unmatched,
        ..game_target(crt.source.refresh_mhz, crt.ranges)
    };
    for (sub, outcome) in candidate(Rung::Fitted, last_resort, false, crt)?
        .into_iter()
        .enumerate()
    {
        entries.push(entry(
            style,
            (walk.len(), 1, sub),
            Rung::Fitted,
            last_resort,
            outcome,
        ));
    }

    if let (Some(target), Some(margin_ppm)) = (window, speed_margin_ppm(style)) {
        speed_order(&mut entries, target, margin_ppm);
    }
    entries.sort_by_key(|(key, _)| *key);
    if style == PictureStyle::Fit && !crt.source.interlaced {
        fit_pass(&mut entries, crt);
    }
    Ok(Plan {
        source: crt.source,
        style: crt.settings.style,
        refresh: crt.settings.refresh,
        horizontal: Some(crt.settings.horizontal),
        skipped,
        considered: entries.into_iter().map(|(_, c)| c).collect(),
        held_whole: None,
        interlace_held_by_gpu: !crt.caps.interlace
            && crt.ranges.iter().any(|r| r.interlaced_lines_max > 0),
        interlace_frames_only: crt.caps.interlace
            && crt.caps.pclock_grid.is_some()
            && crt.ranges.iter().any(|r| r.interlaced_lines_max > 0),
    })
}

type Outcome = Result<Proposal, Dropped>;

/// The band after every fitted entry.
const AFTER_FIT_BAND: u8 = 3;

/// The target of the exact rungs when they gave no mode at `base_mhz`
/// (the game's rate, or the nearest covered one): the rate nearest it, at
/// or below it, at which a range holds the game's lines, progressive or
/// interlaced, at least its fewest lines (`arcade_25` holds 384
/// progressive lines up to 60.000 Hz, not at 60.099 Hz). Fewer lines per
/// field at a lower rate is the only way a fixed line rate gives more.
/// `None` when no range holds them below `base_mhz`.
fn window_target(base_mhz: u32, game_lines: u16, ranges: &[CrtRange]) -> Option<RefreshTarget> {
    let base = u64::from(base_mhz);
    let highest = |range: &CrtRange, fewest: u16, most: u16, fields: u64| {
        let lines = u64::from(game_lines.max(fewest));
        if fewest == 0 || lines > u64::from(most) {
            return None;
        }
        // A field holds the lines of the field and the blanking.
        let blank = blank_lines(range, range.h_max_mhz);
        let rate = fields * range.h_max_mhz / (lines + fields * blank).max(1);
        let rate = rate.min(range.v_max_mhz).min(base);
        (rate >= range.v_min_mhz && rate < base).then_some(rate)
    };
    let rate = ranges
        .iter()
        .flat_map(|r| {
            [
                highest(r, r.progressive_lines_min, r.progressive_lines_max, 1),
                highest(r, r.interlaced_lines_min, r.interlaced_lines_max, 2),
            ]
        })
        .flatten()
        .max()?;
    Some(RefreshTarget {
        kind: RefreshKind::Nearest,
        rate_mhz: u32::try_from(rate).ok()?,
        repeat: 1,
    })
}

/// How much more an exact mode at the window rate may change the game's
/// speed than the fit and still win, in ppm, for `style`: none for
/// `speed` (the speed wins), [`EXACT_SPEED_MARGIN_PPM`] for the other
/// styles. `None` for `sharp`: every exact mode wins at any speed.
fn speed_margin_ppm(style: PictureStyle) -> Option<u64> {
    match style {
        PictureStyle::Sharp => None,
        PictureStyle::Speed => Some(0),
        PictureStyle::Auto
        | PictureStyle::Native
        | PictureStyle::X2
        | PictureStyle::X3
        | PictureStyle::X4
        | PictureStyle::Fit => Some(EXACT_SPEED_MARGIN_PPM),
    }
}

/// The exact entries at the window target win over the fit while they
/// change the game's speed at most `margin_ppm` more than the fit does,
/// within [`REFRESH_MATCH_MHZ`] (a whole-kHz clock moves a rate by a few
/// millihertz); beyond it they rank after the fit.
fn speed_order(entries: &mut [(Key, Considered)], window: RefreshTarget, margin_ppm: u64) {
    let error = |p: &Proposal| {
        let shown = p.timing.field_rate_mhz / u64::from(p.timing.repeat().max(1));
        shown.abs_diff(u64::from(p.timing.game_mhz))
    };
    let fit = entries
        .iter()
        .filter(|(_, c)| c.rung.is_fitted())
        .filter_map(|(_, c)| c.outcome.as_ref().ok())
        .map(error)
        .min();
    for (key, considered) in entries.iter_mut() {
        let Ok(proposal) = &considered.outcome else {
            continue;
        };
        let margin = u64::from(proposal.timing.game_mhz) * margin_ppm / 1_000_000;
        if considered.target == window
            && !considered.rung.is_fitted()
            && fit.is_some_and(|fit| error(proposal) >= fit + margin + REFRESH_MATCH_MHZ)
        {
            key.0 = AFTER_FIT_BAND;
        }
    }
}

/// `display.vertical = fit` for a turned game ([`Effective::asks_fit`]):
/// an interlaced 1:1 mode and an exact picture below
/// [`SMALL_PICTURE_MIN_PERCENT`] of the picture lines drop, so the fit
/// fills the screen with no flicker. An exact picture that fills more
/// stays. The `fit` style for a progressive game takes the rule of
/// [`fit_mode`].
fn vertical_fit(crt: &Crt<'_>, rung: Rung, outcome: Outcome) -> Outcome {
    let asked = crt.settings.asks_fit(&crt.source);
    let Ok(proposal) = outcome else {
        return outcome;
    };
    if !asked || rung.is_fitted() {
        return Ok(proposal);
    }
    if crt.settings.style == PictureStyle::Fit && !crt.source.interlaced {
        // `fit_pass` judges these once the fit is known.
        return Ok(proposal);
    }
    let fill_permille = proposal.padding.map_or(1_000, |p| p.fill_permille());
    let small = u64::from(fill_permille) * 100 < SMALL_PICTURE_MIN_PERCENT * 1_000;
    if proposal.mode.interlace || small {
        return Err(Dropped::VerticalFit {
            fill_permille,
            interlaced: proposal.mode.interlace,
        });
    }
    Ok(proposal)
}

/// The picture mode `fit` for a progressive game, on the entries in their
/// order: where the first fit of the plan is progressive, each exact
/// picture goes through [`fit_mode`]. Where it is interlaced, or the plan
/// has no fit, every exact picture stays: the mode never trades an exact
/// picture for an interlaced fit.
fn fit_pass(entries: &mut [(Key, Considered)], crt: &Crt<'_>) {
    let first_fit = entries
        .iter()
        .filter(|(_, c)| c.rung.is_fitted())
        .find_map(|(_, c)| c.outcome.as_ref().ok());
    if !first_fit.is_some_and(|p| !p.mode.interlace) {
        return;
    }
    for (_, considered) in entries.iter_mut() {
        if considered.rung.is_fitted() {
            continue;
        }
        if let Ok(proposal) = &considered.outcome {
            considered.outcome = fit_mode(crt, *proposal);
        }
    }
}

/// The picture mode `fit` for a progressive game: an exact picture stays
/// only where it is as large as the fit ([`fit_larger`]). Its share is
/// the game's lines over the picture lines of the mode: its active lines,
/// or the lines the minimum line rate of its range forces at the target.
fn fit_mode(crt: &Crt<'_>, proposal: Proposal) -> Outcome {
    let mode = &proposal.mode;
    let forced = crt.ranges.get(proposal.source_index).map_or(0, |range| {
        forced_picture_lines(range, proposal.timing.target.rate_mhz)
    });
    let picture = u32::from(mode.vactive).max(forced).max(1);
    let shown = proposal.placement.dest.h;
    let fill = u32::try_from(u64::from(shown) * 1_000 / u64::from(picture)).unwrap_or(u32::MAX);
    // The fit takes the most progressive lines a range holds at the
    // target; a range that forces more lines leaves it a border too.
    let capacity = u32::from(progressive_capacity(
        crt.ranges,
        proposal.timing.target.rate_mhz,
    ));
    let face_share = fit_share_permille(&crt.source, crt.settings.solver.monitor_aspect);
    let fit = u64::from(face_share) * u64::from(capacity) / u64::from(capacity.max(forced).max(1));
    let fit = u32::try_from(fit).unwrap_or(face_share);
    let cut = proposal.overscan_crop.map_or(0, |crop| crop.lines());
    match fit_larger(fill.min(1_000), fit, cut, mode.interlace) {
        Some(reason) => Err(reason),
        None => Ok(proposal),
    }
}

/// Each range of a profile with more than one range as a profile of its
/// own, with the index of the range in the whole profile.
fn single_ranges(profile: &MonitorProfile, ranges: &[CrtRange]) -> Vec<(usize, MonitorProfile)> {
    if ranges.len() < 2 {
        return Vec::new();
    }
    ranges
        .iter()
        .enumerate()
        .map(|(index, range)| {
            let single = MonitorProfile {
                id: profile.id.clone(),
                kind: MonitorKind::Crt {
                    ranges: vec![*range],
                },
            };
            (index, single)
        })
        .collect()
}

/// Steps 4 and 5 for one rung in each range that covers the target rate,
/// as if the range were the whole profile.
///
/// The ranges of a profile have gaps: 15 kHz holds 192 to 288 lines,
/// 31 kHz 400 to 512. Taken as one window, a 320-line game needs no
/// border (192 is the least) and fits no interlaced rung (512 is the
/// most), and Switchres then puts it in a range whose window starts above
/// it. Each range alone gives the border, the capacity and the interlaced
/// window of that range. The proposal keeps the index of the range in the
/// whole profile, so the validator and the padding read the right range.
fn per_range(
    rung: Rung,
    target: RefreshTarget,
    crt: &Crt<'_>,
    singles: &[(usize, MonitorProfile)],
) -> Result<Vec<Outcome>, ModelineError> {
    let rate = u64::from(target.rate_mhz);
    let mut outcomes = Vec::new();
    for (index, single) in singles {
        let MonitorKind::Crt { ranges } = &single.kind else {
            continue;
        };
        let covering = crt
            .ranges
            .iter()
            .filter(|r| r.v_min_mhz <= rate && rate <= r.v_max_mhz)
            .count();
        let covers = ranges
            .iter()
            .all(|r| r.v_min_mhz <= rate && rate <= r.v_max_mhz);
        // With one covering range the whole profile is that range already.
        if covering < 2 || !covers {
            continue;
        }
        let one = Crt {
            profile: single,
            ranges,
            ..*crt
        };
        let found = candidate(rung, target, true, &one)?;
        outcomes.extend(found.into_iter().map(|outcome| {
            outcome.map(|proposal| Proposal {
                source_index: *index,
                ..proposal
            })
        }));
    }
    Ok(outcomes)
}

/// Steps 4 and 5 for one rung at one target. One outcome, or two when the
/// horizontal strategy of the settings is below the GPU's pixel clock
/// floor: the dropped candidate, then the dynamic super width that
/// replaces it, so the screen still gets a mode. When a whole multiple
/// misses the lines the range holds, the dropped candidate is followed by
/// the same multiple with an overscan crop, if one fits.
fn candidate(
    rung: Rung,
    target: RefreshTarget,
    enforce_refresh: bool,
    crt: &Crt<'_>,
) -> Result<Vec<Outcome>, ModelineError> {
    let aspect = crt.settings.solver.monitor_aspect;
    let shape = match shape(
        rung,
        &crt.source,
        crt.ranges,
        crt.caps,
        aspect,
        target.rate_mhz,
    ) {
        Ok(shape) => fit_progressive(shape, target, crt),
        Err(dropped) => return Ok(vec![Err(dropped)]),
    };
    let mut outcomes = solve_replacing(&shape, target, enforce_refresh, crt)?;
    let missed = matches!(outcomes.last(), Some(Err(Dropped::RefreshMissed { .. })));
    let lines_missed = missed || matches!(outcomes.last(), Some(Err(Dropped::LinesChanged { .. })));
    if lines_missed
        && let Some(cropped) =
            overscan_crop(&shape, &crt.source, crt.ranges, aspect, target.rate_mhz)
    {
        outcomes.extend(solve_replacing(&cropped, target, enforce_refresh, crt)?);
        return Ok(outcomes);
    }
    if rung.is_fitted()
        && enforce_refresh
        && missed
        && let Some(retry) = fitted_at_capacity(&shape, target, crt)?
    {
        return Ok(retry);
    }
    Ok(outcomes)
}

/// The fitted rung when the fit is asked ([`Effective::asks_fit`]): the
/// most progressive lines a range holds at the rate, so the fit has no
/// flicker. Under the `fit` style the mode is also as wide as a game of
/// another shape needs to keep each of its columns ([`border_width`]): a
/// turned game fills the height in a third of the face, and a mode of
/// its own width would squeeze its columns. Every other shape stays.
fn fit_progressive(shape: Shape, target: RefreshTarget, crt: &Crt<'_>) -> Shape {
    let asked = crt.settings.asks_fit(&crt.source);
    let shape = if asked && shape.rung.is_fitted() && crt.settings.style == PictureStyle::Fit {
        let aspect = crt.settings.solver.monitor_aspect;
        Shape {
            base_width: border_width(&crt.source, shape.lines, shape.lines, aspect),
            ..shape
        }
    } else {
        shape
    };
    let capacity = progressive_capacity(crt.ranges, target.rate_mhz);
    // The `fit` mode fills the progressive lines, also above the game's
    // own; `display.vertical = fit` under another mode only lowers a fit
    // that is taller than them.
    let keeps = match crt.settings.style {
        PictureStyle::Fit => capacity == shape.lines,
        PictureStyle::Auto
        | PictureStyle::Native
        | PictureStyle::X2
        | PictureStyle::X3
        | PictureStyle::X4
        | PictureStyle::Sharp
        | PictureStyle::Speed => capacity >= shape.lines,
    };
    if !asked || !shape.rung.is_fitted() || capacity == 0 || keeps {
        return shape;
    }
    Shape {
        lines: capacity,
        interlace: false,
        ..shape
    }
}

/// Step 5 with the strategy of the settings, and the dynamic super width
/// in its place when that strategy is below the GPU's pixel clock floor.
/// The wide mode is followed by the mode of the GPU's default strategy.
fn solve_replacing(
    shape: &Shape,
    target: RefreshTarget,
    enforce_refresh: bool,
    crt: &Crt<'_>,
) -> Result<Vec<Outcome>, ModelineError> {
    let strategy = crt.settings.horizontal;
    // A bordered shape is wider than the game in proportion to its width,
    // so no one mode keeps every width at a whole factor. A width that the
    // system does not name (a core option that adds a border, 348 pixels
    // of Genesis Plus GX) is no width of the console. Both keep the mode
    // of today, so no frame is scaled by a fraction it does not need.
    let wide = match strategy {
        HorizontalStrategy::Wide { widths } => {
            shape.base_width == crt.source.width
                && !crt.source.turned
                && widths.as_slice().contains(&crt.source.width)
        }
        HorizontalStrategy::Native
        | HorizontalStrategy::DynamicSuperWidth
        | HorizontalStrategy::FixedSuperWidth { .. } => false,
    };
    if wide {
        // The default mode follows the wide one, so the validator still
        // finds the mode of today where it refuses the wide mode.
        let wide = solve(shape, target, enforce_refresh, strategy, crt)?;
        let default = HorizontalStrategy::default_for(crt.caps);
        let mut outcomes = vec![wide];
        outcomes.extend(solve_with(shape, target, enforce_refresh, default, crt)?);
        return Ok(outcomes);
    }
    let strategy = match strategy {
        HorizontalStrategy::Wide { .. } => HorizontalStrategy::default_for(crt.caps),
        other => other,
    };
    solve_with(shape, target, enforce_refresh, strategy, crt)
}

/// [`solve_replacing`] for one strategy that is not the wide mode.
fn solve_with(
    shape: &Shape,
    target: RefreshTarget,
    enforce_refresh: bool,
    strategy: HorizontalStrategy,
    crt: &Crt<'_>,
) -> Result<Vec<Outcome>, ModelineError> {
    let first = solve(shape, target, enforce_refresh, strategy, crt)?;
    // No whole multiple of a width above the GPU's widest mode fits it, so
    // the dynamic super width cannot replace that case.
    let replaceable =
        strategy != HorizontalStrategy::DynamicSuperWidth && shape.base_width <= crt.caps.max_width;
    let reason = match first {
        Err(reason @ Dropped::PixelClockFloor { .. }) if replaceable => reason,
        other => return Ok(vec![other]),
    };
    let dynamic = solve(
        shape,
        target,
        enforce_refresh,
        HorizontalStrategy::DynamicSuperWidth,
        crt,
    )?
    .map(|proposal| Proposal {
        strategy_replaced: Some(StrategyReplaced {
            from: strategy,
            reason,
        }),
        ..proposal
    });
    Ok(vec![Err(reason), dynamic])
}

/// The fitted rung at the target rate: when Switchres scales the source to
/// more lines than the ranges hold at the rate, ask again for the most
/// progressive lines a range holds at that rate, so the game keeps its
/// rate when the profile allows it ("refresh matches the core to two
/// decimals when the profile allows it").
///
/// `None` when there is no other line count to try, or when the retry
/// misses as well: the first reasons then stay.
fn fitted_at_capacity(
    shape: &Shape,
    target: RefreshTarget,
    crt: &Crt<'_>,
) -> Result<Option<Vec<Outcome>>, ModelineError> {
    let capacity = progressive_capacity(crt.ranges, target.rate_mhz);
    if capacity == 0 || capacity == shape.lines {
        return Ok(None);
    }
    let retry = Shape {
        lines: capacity,
        interlace: false,
        ..*shape
    };
    let outcomes = solve_replacing(&retry, target, true, crt)?;
    Ok(matches!(outcomes.last(), Some(Ok(_))).then_some(outcomes))
}

/// Band (exact at the asked rate, other exact, fitted), group, then four
/// places: the entries sort by it.
type Key = (u8, u8, usize, usize, usize, usize);

/// The order key of an entry; `(tier, place, sub)` is the refresh target,
/// the place on the ladder and the order within one candidate.
fn entry(
    style: PictureStyle,
    (tier, place, sub): (usize, usize, usize),
    rung: Rung,
    target: RefreshTarget,
    outcome: Outcome,
) -> (Key, Considered) {
    let rank = padded_rank(&outcome);
    // NativeDouble stays out: native takes it on its own, the user did not
    // ask for it.
    let asked_rate = matches!(
        target.kind,
        RefreshKind::Forced50 | RefreshKind::Forced60 | RefreshKind::Double
    );
    let band = u8::from(!asked_rate);
    let key = match (rung.is_fitted(), style) {
        (true, _) => (2, 0, tier, 0, place, sub),
        (false, PictureStyle::Native) => native_key(band, rung, rank, (tier, place, sub)),
        (false, _) => (band, 0, tier, order_rank(rung, &outcome), place, sub),
    };
    (
        key,
        Considered {
            rung,
            target,
            outcome,
        },
    )
}

/// The key of an exact entry of the `native` style, within its band: the
/// native rung with no crop and no padding at every target, then rung 3,
/// then the cropped native rung, then every padded mode by its fill, then
/// by target.
fn native_key(band: u8, rung: Rung, rank: usize, (tier, place, sub): (usize, usize, usize)) -> Key {
    match (rank, rung) {
        (0, Rung::Native) => (band, 0, tier, 0, place, sub),
        (0, _) => (band, 1, tier, 0, place, sub),
        (CROPPED_RANK, _) => (band, 2, tier, 0, place, sub),
        _ => (band, 3, rank, tier, place, sub),
    }
}

/// The rank of a cropped mode that is not padded.
const CROPPED_RANK: usize = 1;

/// The first rank of a small picture: a mode below
/// [`SMALL_PICTURE_MIN_PERCENT`] of the picture lines, and every
/// interlaced 1:1 mode. Every padded rank of a larger progressive picture
/// is below it.
const SMALL_RANK: usize = 1_002;

/// The rank of an exact entry of every style but `native`, within its
/// target: [`padded_rank`], except that a progressive picture of at least
/// [`SMALL_PICTURE_MIN_PERCENT`] of the picture lines ranks before every
/// interlaced 1:1 mode, and a smaller picture ranks with the interlaced
/// modes by its fill. So an interlaced 1:1 mode wins only where every
/// progressive exact picture is small, and then only when it fills more.
fn order_rank(rung: Rung, outcome: &Outcome) -> usize {
    let Ok(proposal) = outcome else {
        return 0;
    };
    let fill = proposal.padding.map_or(PERMILLE, |p| {
        usize::try_from(p.fill_permille()).unwrap_or(0)
    });
    let small = fill * 100 < usize::try_from(SMALL_PICTURE_MIN_PERCENT).unwrap_or(0) * PERMILLE;
    if rung == Rung::Interlaced || small {
        return SMALL_RANK + PERMILLE.saturating_sub(fill);
    }
    padded_rank(outcome)
}

const PERMILLE: usize = 1_000;

/// The rank of an exact entry within its target: 0 for a mode with no
/// crop and no padding (and for a dropped entry); [`CROPPED_RANK`] for a
/// cropped mode; above it for a padded mode, lower when it fills more of
/// its picture lines.
fn padded_rank(outcome: &Outcome) -> usize {
    match outcome {
        Ok(Proposal {
            padding: Some(padding),
            ..
        }) => {
            let fill = usize::try_from(padding.fill_permille()).unwrap_or(usize::MAX);
            1_002_usize.saturating_sub(fill).max(CROPPED_RANK + 1)
        }
        Ok(Proposal {
            overscan_crop: Some(_),
            ..
        }) => CROPPED_RANK,
        _ => 0,
    }
}
