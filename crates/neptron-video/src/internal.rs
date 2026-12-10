//! The internal resolution of a GL core: the whole scale `k` at which it
//! draws its picture (`docs/spec/internal-resolution.md`, section 2). Pure
//! code: the session picks with it, the app greys the values of the row
//! with it, and the screen simulator scales its GL source with it.

use neptron_types::{MonitorKind, ScanlineMode};

/// The largest internal resolution that a player can ask for and that the
/// session sets: 4x of 240 lines fills a 1080p panel, and the cost grows
/// with `k * k`.
pub const INTERNAL_SCALE_LIMIT: u8 = 4;

/// What the rule of the internal resolution reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScaleInputs<'a> {
    /// The monitor of the run.
    pub monitor: &'a MonitorKind,
    /// The scanline mode of the run.
    pub scanlines: ScanlineMode,
    /// The scale that the player asks for (`display.internal_resolution`):
    /// 1 for native.
    pub wanted: u8,
    /// The largest scale of the core on the machine class of the run, or
    /// `None` when the class has no limit.
    pub machine_max: Option<u8>,
    /// The screen lines that the game lines cover, and the lines of the
    /// native picture.
    pub lines: ScreenLines,
    /// The scales that the core offers, sorted, with 1.
    pub offered: &'a [u8],
}

/// The lines of the screen against the lines of the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenLines {
    /// The screen lines that the game lines cover: the length of the
    /// destination along the axis of the game lines, or before the first
    /// placement the lines of the largest mode of the panel.
    pub screen: u32,
    /// The lines of the native picture: the frame over its scale, or
    /// before the first placement the native lines of the core data.
    pub native: u16,
}

/// The scale that the rule gives, and why it is below the wanted scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScalePick {
    /// The scale `k` for the core.
    pub k: u8,
    /// Why `k` is below the wanted scale. `None` when it is not.
    pub reason: Option<ScaleReason>,
}

/// Why the core draws at a smaller scale than the player asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScaleReason {
    /// The monitor is a CRT or a TV: the mode carries the native lines.
    Tube,
    /// The scanlines are on, on a flat panel: they follow the native lines
    /// only at 1x.
    Scanlines,
    /// The core does not offer the scale.
    NotOffered,
    /// The scale is above [`INTERNAL_SCALE_LIMIT`].
    ScaleLimit,
    /// The scale is above the limit of the core on this machine class.
    MachineLimit,
    /// The core would draw more lines than the screen shows of the game.
    PictureLines,
}

impl std::fmt::Display for ScaleReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Tube => "the monitor is a CRT or a TV",
            Self::Scanlines => "the scanlines are on",
            Self::NotOffered => "the core does not offer it",
            Self::ScaleLimit => "it is above 4x",
            Self::MachineLimit => "it is above the limit of this machine",
            Self::PictureLines => "it gives more lines than the screen shows of the game",
        })
    }
}

/// The scale `k` for a GL core:
///
/// - 1 on a CRT and a TV, and with the scanlines on, on a flat panel.
/// - Else the largest offered `k` that is at most the wanted scale, at most
///   [`INTERNAL_SCALE_LIMIT`], at most the machine limit, and whose
///   `k * native` lines fit the screen lines; 1 always qualifies.
///
/// When `k` is below the wanted scale, the reason is the first limit that
/// the next offered scale above `k`, up to the wanted one, does not pass:
/// the scale limit, the machine limit, then the lines. With no offered
/// scale there, the core does not offer it.
pub fn internal_scale(inputs: &ScaleInputs<'_>) -> ScalePick {
    let wanted = inputs.wanted.max(1);
    let below = |reason| ScalePick {
        k: 1,
        reason: (wanted > 1).then_some(reason),
    };
    if !matches!(inputs.monitor, MonitorKind::FlatPanel { .. }) {
        return below(ScaleReason::Tube);
    }
    if inputs.scanlines == ScanlineMode::On {
        return below(ScaleReason::Scanlines);
    }
    let failed = |k: u8| limit_failed(inputs, k);
    let k = inputs
        .offered
        .iter()
        .copied()
        .filter(|&k| k > 1 && k <= wanted && failed(k).is_none())
        .max()
        .unwrap_or(1);
    let reason = (k < wanted).then(|| {
        inputs
            .offered
            .iter()
            .copied()
            .filter(|&o| o > k && o <= wanted)
            .min()
            .and_then(failed)
            .unwrap_or(ScaleReason::NotOffered)
    });
    ScalePick { k, reason }
}

/// The reason that the row of the internal resolution greys the value `k`
/// on `monitor` with the scanline mode `scanlines`, for a game of
/// `native_lines`: a CRT or a TV, the scanlines on a flat panel, or a flat
/// panel whose largest mode has fewer lines than `k * native_lines`.
/// `None` for native and for a value that this screen can show.
pub fn value_reason(
    k: u8,
    monitor: &MonitorKind,
    scanlines: ScanlineMode,
    native_lines: u16,
) -> Option<ScaleReason> {
    if k <= 1 {
        return None;
    }
    let MonitorKind::FlatPanel { .. } = monitor else {
        return Some(ScaleReason::Tube);
    };
    if scanlines == ScanlineMode::On {
        return Some(ScaleReason::Scanlines);
    }
    (u32::from(k) * u32::from(native_lines) > panel_lines(monitor))
        .then_some(ScaleReason::PictureLines)
}

/// The lines of the largest mode of a flat panel; 0 for another monitor
/// and for a panel with no mode.
pub fn panel_lines(monitor: &MonitorKind) -> u32 {
    match monitor {
        MonitorKind::FlatPanel { modes } => modes
            .iter()
            .map(|m| u32::from(m.vactive))
            .max()
            .unwrap_or(0),
        MonitorKind::Crt { .. } | MonitorKind::Tv { .. } => 0,
    }
}

/// The first limit of the rule that the scale `k` does not pass.
fn limit_failed(inputs: &ScaleInputs<'_>, k: u8) -> Option<ScaleReason> {
    let lines = u32::from(k) * u32::from(inputs.lines.native);
    if k > INTERNAL_SCALE_LIMIT {
        Some(ScaleReason::ScaleLimit)
    } else if inputs.machine_max.is_some_and(|max| k > max) {
        Some(ScaleReason::MachineLimit)
    } else if inputs.lines.native == 0 || lines > inputs.lines.screen {
        Some(ScaleReason::PictureLines)
    } else {
        None
    }
}

#[cfg(test)]
mod tests;
