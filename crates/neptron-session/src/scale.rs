//! The internal resolution of a GL core: the whole scale `k` at which it
//! draws its picture (`docs/spec/internal-resolution.md`). Pure code; the
//! rule itself is `neptron_video::internal_scale`.

use neptron_video::ScaleReason;

/// The core option that sets the internal resolution of a GL core, from
/// the core data, with the limit of the machine and the value of the
/// player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InternalScale<'a> {
    /// The key of the core option.
    pub option: &'a str,
    /// The lines of the native picture of the core's systems.
    pub native_lines: u16,
    /// The value of the option for each scale `k` that the core offers,
    /// sorted by `k`, with `k = 1`.
    pub values: &'a [(u8, String)],
    /// The largest scale of the core on the machine class of the run
    /// (`machine_max` of the core data), or `None` with no limit.
    pub machine_max: Option<u8>,
    /// The scale that the player asks for (`display.internal_resolution`
    /// of the game or the system): 1 for native.
    pub wanted: u8,
}

/// Why the core of the game draws at a smaller scale than the player asks
/// for, from a pick of the session, for the log of the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScaleNote {
    /// The scale that the core gets.
    pub k: u8,
    /// The scale that the player asks for.
    pub wanted: u8,
    /// Why.
    pub reason: ScaleReason,
}

impl std::fmt::Display for ScaleNote {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "internal resolution {}x in place of {}x: {}",
            self.k, self.wanted, self.reason
        )
    }
}

/// The option value of `scale` for scale `k`, or `None` when the core
/// does not offer `k`.
pub fn scale_value<'a>(scale: &InternalScale<'a>, k: u8) -> Option<&'a str> {
    scale
        .values
        .iter()
        .find(|(offered, _)| *offered == k)
        .map(|(_, value)| value.as_str())
}

/// The scale of one frame of `width` by `height` from a core set to the
/// internal resolution `k`, whose largest frame is `max` and whose native
/// picture has `native_lines`: `k` when the core draws at `k` (its largest
/// frame has at least `k` times the native lines), both sides are
/// multiples of `k`, and the native size fits the native maximum (`max`
/// over `k`); else 1, and the session takes the frame as native. A core
/// that did not take the option reports its native maximum, so its frames
/// stay native.
pub(crate) fn frame_scale(
    (width, height): (u16, u16),
    k: u8,
    max: (u16, u16),
    native_lines: u16,
) -> u16 {
    let k = u16::from(k);
    let scaled = k > 1
        && u32::from(max.1) >= u32::from(k) * u32::from(native_lines)
        && width.is_multiple_of(k)
        && height.is_multiple_of(k)
        && width / k <= max.0 / k
        && height / k <= max.1 / k;
    if scaled { k } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(ks: &[u8]) -> Vec<(u8, String)> {
        ks.iter().map(|k| (*k, format!("{k}x"))).collect()
    }

    #[test]
    fn the_value_of_a_scale_comes_from_the_core_data() {
        let offered = values(&[1, 2, 4]);
        let scale = InternalScale {
            option: "res",
            native_lines: 240,
            values: &offered,
            machine_max: None,
            wanted: 1,
        };
        assert_eq!(scale_value(&scale, 2), Some("2x"));
        assert_eq!(scale_value(&scale, 3), None);
    }

    #[test]
    fn a_note_names_the_scale_the_wanted_scale_and_the_reason() {
        let note = ScaleNote {
            k: 2,
            wanted: 4,
            reason: ScaleReason::PictureLines,
        };
        assert_eq!(
            note.to_string(),
            "internal resolution 2x in place of 4x: it gives more lines than the screen shows of the game"
        );
    }

    #[test]
    fn a_frame_is_scaled_only_when_k_divides_it_and_its_native_size_fits() {
        let max = (2_560, 1_920);
        assert_eq!(frame_scale((1_280, 960), 4, max, 240), 4);
        assert_eq!(frame_scale((320, 240), 1, max, 240), 1);
        assert_eq!(frame_scale((1_282, 960), 4, max, 240), 1, "not a multiple");
        assert_eq!(frame_scale((1_280, 962), 4, max, 240), 1, "not a multiple");
        assert_eq!(
            frame_scale((1_284, 960), 4, (1_280, 960), 240),
            1,
            "above the maximum"
        );
    }

    #[test]
    fn a_core_that_did_not_take_the_option_keeps_native_frames() {
        assert_eq!(
            frame_scale((320, 240), 4, (640, 480), 240),
            1,
            "a native maximum: 320x240 is not 4x of 80x60"
        );
        assert_eq!(frame_scale((640, 480), 2, (640, 480), 240), 2);
    }
}
