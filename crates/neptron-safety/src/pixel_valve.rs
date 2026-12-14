use std::fmt;

use neptron_types::{
    CRT_15KHZ_CLASS_MAX_LINE_RATE_MHZ, Modeline, PIXEL_VALVE_INTERLACED_FRAMES_LINES,
};

use crate::Rejection;

/// A rule that an interlaced mode on the pixel valve must keep, so that the
/// valve sends a 2:1 interlace with the timing of the mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PixelValveRule {
    /// The line rate is in the 15 kHz class. The value is in millihertz.
    FifteenKhzClass,
    /// The frame has 525 or 625 lines. The value is `vtotal`.
    FrameLines,
    /// The frame holds at most 480 (525 lines) or 576 (625 lines) active
    /// lines. The value is `vactive`.
    ActiveLines,
    /// The horizontal total is even, so that the half line of the odd
    /// field is a whole number of pixels. The value is `htotal`.
    HorizontalTotalEven,
    /// The active lines are even: the kernel halves them per field. The
    /// value is `vactive`.
    ActiveLinesEven,
    /// The sync start is even: the kernel halves it per field. The value
    /// is `vsync_start`.
    SyncStartEven,
    /// The sync end is even: the kernel halves it per field. The value is
    /// `vsync_end`.
    SyncEndEven,
}

/// The first rule of [`PixelValveRule`] that the interlaced `mode` breaks.
///
/// The kernel halves `vactive`, `vsync_start`, `vsync_end` and `vtotal`
/// by integer division, gives the odd field one back porch line more, and
/// starts its vertical sync `htotal / 2` pixels late. With these rules the
/// two fields are each 262.5 or 312.5 lines from sync to sync, and every
/// porch is what the mode says.
pub(crate) fn check_pixel_valve_interlace(mode: &Modeline) -> Result<(), Rejection> {
    let frame = PIXEL_VALVE_INTERLACED_FRAMES_LINES
        .iter()
        .find(|(lines, _)| *lines == mode.vtotal);
    let line_rate_mhz = mode.line_rate_mhz();
    let rules = [
        (
            line_rate_mhz < CRT_15KHZ_CLASS_MAX_LINE_RATE_MHZ,
            PixelValveRule::FifteenKhzClass,
            line_rate_mhz,
        ),
        (
            frame.is_some(),
            PixelValveRule::FrameLines,
            u64::from(mode.vtotal),
        ),
        (
            frame.is_some_and(|(_, active)| mode.vactive <= *active),
            PixelValveRule::ActiveLines,
            u64::from(mode.vactive),
        ),
        (
            mode.htotal.is_multiple_of(2),
            PixelValveRule::HorizontalTotalEven,
            u64::from(mode.htotal),
        ),
        (
            mode.vactive.is_multiple_of(2),
            PixelValveRule::ActiveLinesEven,
            u64::from(mode.vactive),
        ),
        (
            mode.vsync_start.is_multiple_of(2),
            PixelValveRule::SyncStartEven,
            u64::from(mode.vsync_start),
        ),
        (
            mode.vsync_end.is_multiple_of(2),
            PixelValveRule::SyncEndEven,
            u64::from(mode.vsync_end),
        ),
    ];
    match rules.into_iter().find(|(kept, _, _)| !kept) {
        Some((_, rule, value)) => Err(Rejection::PixelValveInterlace { rule, value }),
        None => Ok(()),
    }
}

impl fmt::Display for PixelValveRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            PixelValveRule::FifteenKhzClass => {
                "the line rate must be in the 15 kHz class (the value is in mHz)"
            }
            PixelValveRule::FrameLines => "the frame must have 525 or 625 lines",
            PixelValveRule::ActiveLines => {
                "the active lines must be at most 480 of 525 or 576 of 625"
            }
            PixelValveRule::HorizontalTotalEven => "the horizontal total must be even",
            PixelValveRule::ActiveLinesEven => "the active lines must be even",
            PixelValveRule::SyncStartEven => "the vertical sync start must be even",
            PixelValveRule::SyncEndEven => "the vertical sync end must be even",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 480i at 19.2 MHz on a Pi 3: the form the policy makes.
    fn pi3_480i() -> Modeline {
        Modeline {
            pclock_hz: 19_200_000,
            hactive: 960,
            hsync_start: 1_000,
            hsync_end: 1_090,
            htotal: 1_220,
            vactive: 480,
            vsync_start: 488,
            vsync_end: 494,
            vtotal: 525,
            interlace: true,
            doublescan: false,
            hsync_positive: false,
            vsync_positive: false,
        }
    }

    fn broken(mode: Modeline) -> Option<(PixelValveRule, u64)> {
        match check_pixel_valve_interlace(&mode) {
            Ok(()) => None,
            Err(Rejection::PixelValveInterlace { rule, value }) => Some((rule, value)),
            Err(other) => panic!("not a pixel valve rejection: {other}"),
        }
    }

    #[test]
    fn the_four_modes_of_the_design_pass() {
        let pi3_576i = Modeline {
            htotal: 1_228,
            vactive: 576,
            vsync_start: 580,
            vsync_end: 586,
            vtotal: 625,
            ..pi3_480i()
        };
        let pi4_480i = Modeline {
            pclock_hz: 27_000_000,
            htotal: 1_716,
            ..pi3_480i()
        };
        let pi4_576i = Modeline {
            pclock_hz: 27_000_000,
            htotal: 1_728,
            ..pi3_576i
        };
        for mode in [pi3_480i(), pi3_576i, pi4_480i, pi4_576i] {
            assert_eq!(broken(mode), None, "{mode:?}");
        }
    }

    #[test]
    fn each_rule_alone_refuses_with_its_value() {
        let base = pi3_480i();
        let cases = [
            (
                Modeline {
                    htotal: 610,
                    vtotal: 525,
                    ..base
                },
                PixelValveRule::FifteenKhzClass,
                31_475_410,
            ),
            (
                Modeline {
                    vtotal: 527,
                    ..base
                },
                PixelValveRule::FrameLines,
                527,
            ),
            (
                Modeline {
                    vtotal: 524,
                    ..base
                },
                PixelValveRule::FrameLines,
                524,
            ),
            (
                Modeline {
                    vactive: 482,
                    vsync_start: 488,
                    ..base
                },
                PixelValveRule::ActiveLines,
                482,
            ),
            (
                Modeline {
                    htotal: 1_221,
                    ..base
                },
                PixelValveRule::HorizontalTotalEven,
                1_221,
            ),
            (
                Modeline {
                    vactive: 479,
                    ..base
                },
                PixelValveRule::ActiveLinesEven,
                479,
            ),
            (
                Modeline {
                    vsync_start: 487,
                    ..base
                },
                PixelValveRule::SyncStartEven,
                487,
            ),
            (
                Modeline {
                    vsync_end: 493,
                    ..base
                },
                PixelValveRule::SyncEndEven,
                493,
            ),
        ];
        for (mode, rule, value) in cases {
            assert_eq!(broken(mode), Some((rule, value)), "{rule:?}");
        }
    }

    /// The field timing that the pixel valve sends, from its rules: the
    /// halves of the vertical values, one more back porch line in the odd
    /// field, and its sync half a line late.
    #[test]
    fn the_valve_sends_two_fields_of_262_and_a_half_lines() {
        let mode = pi3_480i();
        let half = |v: u16| u32::from(v / 2);
        let front = half(mode.vsync_start) - half(mode.vactive);
        let sync = half(mode.vsync_end) - half(mode.vsync_start);
        let back_even = half(mode.vtotal) - half(mode.vsync_end);
        let back_odd = back_even + 1;
        let active = half(mode.vactive);
        assert_eq!((active, front, sync, back_even), (240, 4, 3, 15));
        let even = active + front + sync + back_even;
        let odd = active + front + sync + back_odd;
        assert_eq!(even + odd, u32::from(mode.vtotal));
        // In half lines, from the leading edge of one vertical sync to the
        // next: the odd sync starts one half line late.
        let even_to_odd = 2 * even + 1;
        let odd_to_even = 2 * odd - 1;
        assert_eq!((even_to_odd, odd_to_even), (525, 525));
        // In half lines from its own sync edge to the first active line:
        // the odd field is one half line lower.
        let even_start = 2 * (sync + back_even);
        let odd_start = 2 * (sync + back_odd) - 1;
        assert_eq!(odd_start, even_start + 1);
    }
}
