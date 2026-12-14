use neptron_types::{GpuCaps, Modeline, MonitorKind, MonitorProfile, TvStandard};

use crate::measure::Measure;
use crate::pixel_valve::check_pixel_valve_interlace;
use crate::rails::check_rails;
use crate::range::{Polarity, check_ranges};
use crate::structure::check_structure;
use crate::{Axis, InterlaceLimit, Rejection};

/// A mode that passed `validate`. It is the only input that can program a
/// display.
///
/// The field is private and the type has no `Default`, no public
/// constructor and no `Deserialize`, so `validate` is the only way to make
/// one:
///
/// ```compile_fail,E0277
/// let mode: neptron_safety::ValidatedMode = Default::default();
/// ```
///
/// ```compile_fail,E0451
/// fn forge(mode: neptron_types::Modeline) -> neptron_safety::ValidatedMode {
///     neptron_safety::ValidatedMode { mode, tv: None }
/// }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ValidatedMode {
    mode: Modeline,
    tv: Option<TvStandard>,
}

impl ValidatedMode {
    /// The modeline that passed the checks.
    pub fn mode(&self) -> &Modeline {
        &self.mode
    }

    /// The TV standard the mode was validated with: the standard of a TV
    /// profile, `None` for every other kind. A backend sets it with the
    /// mode.
    pub fn tv_standard(&self) -> Option<TvStandard> {
        self.tv
    }
}

/// Checks `mode` against the monitor profile, the GPU capabilities and the
/// hard rails, with integer maths only. It judges the modeline it gets and
/// changes nothing.
///
/// # Errors
///
/// Returns the first [`Rejection`] it finds, with the value and the limit.
pub fn validate(
    mode: &Modeline,
    profile: &MonitorProfile,
    caps: &GpuCaps,
) -> Result<ValidatedMode, Rejection> {
    check_structure(mode)?;
    check_gpu(mode, caps)?;
    let tv = match &profile.kind {
        MonitorKind::Crt { ranges } => {
            let measure = Measure::of(mode);
            let sync = Polarity {
                h_positive: mode.hsync_positive,
                v_positive: mode.vsync_positive,
            };
            check_ranges(&measure, sync, ranges)?;
            check_rails(&measure)?;
            None
        }
        MonitorKind::FlatPanel { modes } => {
            check_panel(mode, modes)?;
            None
        }
        MonitorKind::Tv { standard } => {
            check_tv(mode, *standard)?;
            // A second opinion: a mistake in the fixed table cannot reach
            // the wire.
            check_rails(&Measure::of(mode))?;
            Some(*standard)
        }
    };
    Ok(ValidatedMode { mode: *mode, tv })
}

fn check_gpu(mode: &Modeline, caps: &GpuCaps) -> Result<(), Rejection> {
    if mode.pclock_hz < caps.pclock_min_hz || mode.pclock_hz > caps.pclock_max_hz {
        return Err(Rejection::PixelClock {
            value_hz: mode.pclock_hz,
            min_hz: caps.pclock_min_hz,
            max_hz: caps.pclock_max_hz,
        });
    }
    // A limit of 0 refuses every mode: `check_structure` has made sure that
    // both active sizes are at least 1.
    let sizes = [
        (Axis::Horizontal, mode.hactive, caps.max_width),
        (Axis::Vertical, mode.vactive, caps.max_height),
    ];
    for (axis, value_px, max_px) in sizes {
        if value_px > max_px {
            return Err(Rejection::ActiveSize {
                axis,
                value_px,
                max_px,
            });
        }
    }
    if mode.interlace && !caps.interlace {
        return Err(Rejection::Interlace {
            forbidden_by: InterlaceLimit::Gpu,
        });
    }
    if let Some(grid) = &caps.pclock_grid {
        if !grid.contains_hz(mode.pclock_hz) {
            let (below_khz, above_khz) = grid.around_hz(mode.pclock_hz);
            return Err(Rejection::PixelClockOffGrid {
                value_hz: mode.pclock_hz,
                below_khz,
                above_khz,
            });
        }
        if mode.interlace {
            check_pixel_valve_interlace(mode)?;
        }
    }
    Ok(())
}

/// A flat panel takes only the modes it lists, field for field.
fn check_panel(mode: &Modeline, modes: &[Modeline]) -> Result<(), Rejection> {
    if modes.contains(mode) {
        Ok(())
    } else {
        Err(Rejection::NotAPanelMode {
            mode: *mode,
            panel_modes: modes.len(),
        })
    }
}

/// A TV takes only the two modes of its standard, field for field.
fn check_tv(mode: &Modeline, standard: TvStandard) -> Result<(), Rejection> {
    if standard.modes().contains(mode) {
        Ok(())
    } else {
        Err(Rejection::NotATvMode {
            mode: *mode,
            standard,
        })
    }
}

#[cfg(test)]
mod tests {
    use neptron_types::CrtRange;

    use super::*;

    const CAPS: GpuCaps = GpuCaps {
        pclock_min_hz: 25_000_000,
        pclock_max_hz: 400_000_000,
        interlace: true,
        flip_per_field: false,
        pclock_grid: None,
        max_width: 4096,
        max_height: 4096,
    };

    fn vga() -> Modeline {
        Modeline {
            pclock_hz: 25_175_000,
            hactive: 640,
            hsync_start: 656,
            hsync_end: 752,
            htotal: 800,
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

    /// 320x240 at 60.03 Hz, 15.728 kHz, with porches and syncs at or
    /// above the nominal times of generic_15.
    fn mode_240p() -> Modeline {
        Modeline {
            pclock_hz: 6_700_000,
            hactive: 320,
            hsync_start: 334,
            hsync_end: 366,
            htotal: 426,
            vactive: 240,
            vsync_start: 241,
            vsync_end: 244,
            vtotal: 262,
            ..vga()
        }
    }

    fn generic_15() -> MonitorProfile {
        MonitorProfile {
            id: "generic_15".to_owned(),
            kind: MonitorKind::Crt {
                ranges: vec![CrtRange {
                    h_min_mhz: 15_625_000,
                    h_max_mhz: 15_750_000,
                    v_min_mhz: 49_500,
                    v_max_mhz: 65_000,
                    h_front_porch_ns: 2_000,
                    h_sync_ns: 4_700,
                    h_back_porch_ns: 8_000,
                    v_front_porch_ns: 64_000,
                    v_sync_ns: 192_000,
                    v_back_porch_ns: 1_024_000,
                    hsync_positive: false,
                    vsync_positive: false,
                    progressive_lines_min: 192,
                    progressive_lines_max: 288,
                    interlaced_lines_min: 448,
                    interlaced_lines_max: 576,
                }],
            },
        }
    }

    const LOW_CLOCK: GpuCaps = GpuCaps {
        pclock_min_hz: 1_000_000,
        ..CAPS
    };

    #[test]
    fn a_crt_mode_inside_the_profile_passes_unchanged() {
        let validated = validate(&mode_240p(), &generic_15(), &LOW_CLOCK).unwrap();
        assert_eq!(validated.mode(), &mode_240p());
    }

    #[test]
    fn a_crt_mode_outside_the_profile_is_rejected() {
        let vga_on_15 = validate(&vga(), &generic_15(), &CAPS);
        assert_eq!(
            vga_on_15,
            Err(Rejection::LineRate {
                value_mhz: 31_468_750,
                min_mhz: 15_625_000,
                max_mhz: 15_750_000
            })
        );
        let short_porch = Modeline {
            hsync_start: 330,
            hsync_end: 362,
            ..mode_240p()
        };
        // 10 px at 6.7 MHz is 1492.5 ns.
        assert_eq!(
            validate(&short_porch, &generic_15(), &LOW_CLOCK),
            Err(Rejection::Porch {
                axis: crate::Axis::Horizontal,
                edge: crate::PorchEdge::Front,
                value_ns: 1_492,
                min_ns: 1_800
            })
        );
    }

    /// The safe default with no signal of a named fixed-frequency preset is
    /// a CRT profile with no range: it takes no mode, so no mode reaches
    /// the hard rails or the display.
    #[test]
    fn the_safe_default_with_no_signal_takes_no_mode() {
        let no_signal = MonitorProfile {
            id: "pc_31_120@no_signal".to_owned(),
            kind: MonitorKind::Crt { ranges: Vec::new() },
        };
        let mode = mode_240p();
        assert_eq!(
            validate(&mode, &generic_15(), &LOW_CLOCK).map(|_| ()),
            Ok(())
        );
        assert!(matches!(
            validate(&mode, &no_signal, &LOW_CLOCK),
            Err(Rejection::LineRate {
                min_mhz: 0,
                max_mhz: 0,
                ..
            })
        ));
    }

    #[test]
    fn a_wrong_sync_polarity_is_refused() {
        let positive_h = Modeline {
            hsync_positive: true,
            ..mode_240p()
        };
        assert_eq!(
            validate(&positive_h, &generic_15(), &LOW_CLOCK),
            Err(Rejection::SyncPolarity {
                axis: crate::Axis::Horizontal,
                positive: true
            })
        );
        let positive_v = Modeline {
            vsync_positive: true,
            ..mode_240p()
        };
        assert_eq!(
            validate(&positive_v, &generic_15(), &LOW_CLOCK),
            Err(Rejection::SyncPolarity {
                axis: crate::Axis::Vertical,
                positive: true
            })
        );
        // A timing fault of the only range comes first: the polarity counts
        // only for a range that takes the timings.
        let fast = Modeline {
            pclock_hz: 13_400_000,
            ..positive_h
        };
        assert!(matches!(
            validate(&fast, &generic_15(), &LOW_CLOCK),
            Err(Rejection::LineRate { .. })
        ));
    }

    #[test]
    fn a_range_with_the_polarity_of_the_mode_accepts_it() {
        let MonitorKind::Crt { ranges } = generic_15().kind else {
            unreachable!("generic_15 is a CRT");
        };
        let positive_range = CrtRange {
            hsync_positive: true,
            vsync_positive: true,
            ..ranges[0]
        };
        let both = MonitorProfile {
            id: "both".to_owned(),
            kind: MonitorKind::Crt {
                ranges: vec![ranges[0], positive_range],
            },
        };
        let positive = Modeline {
            hsync_positive: true,
            vsync_positive: true,
            ..mode_240p()
        };
        assert!(validate(&positive, &both, &LOW_CLOCK).is_ok());
        assert!(validate(&mode_240p(), &both, &LOW_CLOCK).is_ok());
        let mixed = Modeline {
            vsync_positive: true,
            ..mode_240p()
        };
        assert_eq!(
            validate(&mixed, &both, &LOW_CLOCK),
            Err(Rejection::SyncPolarity {
                axis: crate::Axis::Vertical,
                positive: true
            }),
            "the first range that takes the timings names the axis"
        );
    }

    #[test]
    fn a_custom_profile_cannot_widen_the_hard_rails() {
        let MonitorKind::Crt { ranges } = generic_15().kind else {
            unreachable!("generic_15 is a CRT");
        };
        let wide = MonitorProfile {
            id: "custom".to_owned(),
            kind: MonitorKind::Crt {
                ranges: vec![CrtRange {
                    v_max_mhz: 130_000,
                    progressive_lines_min: 100,
                    ..ranges[0]
                }],
            },
        };
        // 112 lines at 120.06 Hz: inside the custom range, above the 80 Hz
        // rail of the 15 kHz class.
        let fast = Modeline {
            vactive: 112,
            vsync_start: 113,
            vsync_end: 116,
            vtotal: 131,
            ..mode_240p()
        };
        assert_eq!(
            validate(&fast, &wide, &LOW_CLOCK),
            Err(Rejection::HardRail {
                rail: "15 kHz class field rate max mHz",
                value: fast.field_rate_mhz(),
                limit: 80_000
            })
        );
        assert_eq!(fast.field_rate_mhz(), 120_059);
        assert!(validate(&mode_240p(), &wide, &LOW_CLOCK).is_ok());
    }

    #[test]
    fn gpu_limits_come_before_the_profile() {
        assert_eq!(
            validate(&mode_240p(), &generic_15(), &CAPS),
            Err(Rejection::PixelClock {
                value_hz: 6_700_000,
                min_hz: 25_000_000,
                max_hz: 400_000_000
            })
        );
    }

    fn panel(modes: Vec<Modeline>) -> MonitorProfile {
        MonitorProfile {
            id: "panel".to_owned(),
            kind: MonitorKind::FlatPanel { modes },
        }
    }

    #[test]
    fn a_listed_panel_mode_passes_unchanged() {
        let validated = validate(&vga(), &panel(vec![vga()]), &CAPS).unwrap();
        assert_eq!(validated.mode(), &vga());
    }

    #[test]
    fn a_panel_mode_must_match_every_field() {
        let other = Modeline {
            hsync_positive: true,
            ..vga()
        };
        assert_eq!(
            validate(&other, &panel(vec![vga()]), &CAPS),
            Err(Rejection::NotAPanelMode {
                mode: other,
                panel_modes: 1
            })
        );
        assert_eq!(
            validate(&vga(), &panel(Vec::new()), &CAPS),
            Err(Rejection::NotAPanelMode {
                mode: vga(),
                panel_modes: 0
            })
        );
    }

    #[test]
    fn structure_is_checked_first() {
        let broken = Modeline {
            htotal: 700,
            ..vga()
        };
        assert_eq!(
            validate(&broken, &panel(vec![broken]), &CAPS),
            Err(Rejection::Malformed {
                field: "htotal",
                value: 700,
                limit: 752
            })
        );
    }

    fn pclock(pclock_hz: u32) -> Result<ValidatedMode, Rejection> {
        let mode = Modeline { pclock_hz, ..vga() };
        validate(&mode, &panel(vec![mode]), &CAPS)
    }

    #[test]
    fn pixel_clock_boundaries() {
        let rejected = |value_hz| {
            Err(Rejection::PixelClock {
                value_hz,
                min_hz: 25_000_000,
                max_hz: 400_000_000,
            })
        };
        assert_eq!(pclock(24_999_999), rejected(24_999_999));
        assert!(pclock(25_000_000).is_ok());
        assert!(pclock(25_000_001).is_ok());
        assert!(pclock(399_999_999).is_ok());
        assert!(pclock(400_000_000).is_ok());
        assert_eq!(pclock(400_000_001), rejected(400_000_001));
        assert_eq!(pclock(6_000_000), rejected(6_000_000));
    }

    #[test]
    fn interlace_needs_gpu_support() {
        let interlaced = Modeline {
            interlace: true,
            ..vga()
        };
        let profile = panel(vec![interlaced]);
        assert!(validate(&interlaced, &profile, &CAPS).is_ok());
        let no_interlace = GpuCaps {
            interlace: false,
            ..CAPS
        };
        assert_eq!(
            validate(&interlaced, &profile, &no_interlace),
            Err(Rejection::Interlace {
                forbidden_by: InterlaceLimit::Gpu
            })
        );
        let progressive = panel(vec![vga()]);
        assert!(validate(&vga(), &progressive, &no_interlace).is_ok());
    }

    #[test]
    fn a_grid_refuses_every_other_clock_with_the_nearest_clocks() {
        let grid = neptron_types::PclockGrid::from_khz(&[6_400, 9_600, 19_200]).unwrap();
        let caps = GpuCaps {
            pclock_min_hz: 1_280_000,
            pclock_max_hz: 50_000_000,
            pclock_grid: Some(grid),
            ..CAPS
        };
        let on_grid = Modeline {
            pclock_hz: 19_200_000,
            ..vga()
        };
        assert!(validate(&on_grid, &panel(vec![on_grid]), &caps).is_ok());
        let off_grid = Modeline {
            pclock_hz: 25_175_000,
            ..vga()
        };
        assert_eq!(
            validate(&off_grid, &panel(vec![off_grid]), &caps),
            Err(Rejection::PixelClockOffGrid {
                value_hz: 25_175_000,
                below_khz: Some(19_200),
                above_khz: None,
            })
        );
        // The same mode with no grid passes the clock limits.
        let no_grid = GpuCaps {
            pclock_grid: None,
            ..caps
        };
        assert!(validate(&off_grid, &panel(vec![off_grid]), &no_grid).is_ok());
    }

    #[test]
    fn a_grid_takes_an_interlaced_mode_only_in_the_form_of_the_pixel_valve() {
        let grid = neptron_types::PclockGrid::from_khz(&[19_200]).unwrap();
        let caps = GpuCaps {
            pclock_min_hz: 1_280_000,
            pclock_max_hz: 50_000_000,
            pclock_grid: Some(grid),
            ..CAPS
        };
        let valve = Modeline {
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
        };
        assert!(validate(&valve, &panel(vec![valve]), &caps).is_ok());
        let even_total = Modeline {
            vtotal: 524,
            ..valve
        };
        assert_eq!(
            validate(&even_total, &panel(vec![even_total]), &caps),
            Err(Rejection::PixelValveInterlace {
                rule: crate::PixelValveRule::FrameLines,
                value: 524,
            })
        );
        // The rule is the valve's: an output with no grid keeps today's
        // rules for the same mode.
        let no_grid = GpuCaps {
            pclock_grid: None,
            ..caps
        };
        assert!(validate(&even_total, &panel(vec![even_total]), &no_grid).is_ok());
    }

    /// The digital limits of the GPU entry `pi4_vc4_hdmi`.
    const PI4_HDMI: GpuCaps = GpuCaps {
        pclock_min_hz: 25_000_000,
        pclock_max_hz: 340_000_000,
        interlace: false,
        flip_per_field: false,
        pclock_grid: None,
        max_width: 1_920,
        max_height: 1_080,
    };

    /// CTA-861 3840x2160 at 30 Hz: 297 MHz, inside the pixel clock range of
    /// `PI4_HDMI`.
    fn uhd_30() -> Modeline {
        Modeline {
            pclock_hz: 297_000_000,
            hactive: 3_840,
            hsync_start: 4_016,
            hsync_end: 4_104,
            htotal: 4_400,
            vactive: 2_160,
            vsync_start: 2_168,
            vsync_end: 2_178,
            vtotal: 2_250,
            interlace: false,
            doublescan: false,
            hsync_positive: true,
            vsync_positive: true,
        }
    }

    /// `vga()` with its active area set to `width` by `height` and the
    /// blank kept, as a panel mode.
    fn sized(width: u16, height: u16) -> Modeline {
        let m = vga();
        Modeline {
            hactive: width,
            hsync_start: width + (m.hsync_start - m.hactive),
            hsync_end: width + (m.hsync_end - m.hactive),
            htotal: width + (m.htotal - m.hactive),
            vactive: height,
            vsync_start: height + (m.vsync_start - m.vactive),
            vsync_end: height + (m.vsync_end - m.vactive),
            vtotal: height + (m.vtotal - m.vactive),
            pclock_hz: 148_500_000,
            ..m
        }
    }

    fn on_pi4(mode: Modeline) -> Result<ValidatedMode, Rejection> {
        validate(&mode, &panel(vec![mode]), &PI4_HDMI)
    }

    #[test]
    fn a_mode_larger_than_the_gpu_is_refused_on_a_listed_panel() {
        assert_eq!(
            on_pi4(uhd_30()),
            Err(Rejection::ActiveSize {
                axis: Axis::Horizontal,
                value_px: 3_840,
                max_px: 1_920
            })
        );
    }

    #[test]
    fn the_size_limits_of_the_gpu_are_inclusive() {
        assert!(on_pi4(sized(1_920, 1_080)).is_ok());
        assert!(on_pi4(sized(1_919, 1_079)).is_ok());
        assert_eq!(
            on_pi4(sized(1_921, 1_080)),
            Err(Rejection::ActiveSize {
                axis: Axis::Horizontal,
                value_px: 1_921,
                max_px: 1_920
            })
        );
        assert_eq!(
            on_pi4(sized(1_920, 1_081)),
            Err(Rejection::ActiveSize {
                axis: Axis::Vertical,
                value_px: 1_081,
                max_px: 1_080
            })
        );
        assert_eq!(
            on_pi4(sized(1_921, 1_081)),
            Err(Rejection::ActiveSize {
                axis: Axis::Horizontal,
                value_px: 1_921,
                max_px: 1_920
            }),
            "the horizontal axis is checked first"
        );
    }

    #[test]
    fn a_zero_size_limit_refuses_every_mode() {
        let mode = sized(1, 1);
        let no_width = GpuCaps {
            max_width: 0,
            ..PI4_HDMI
        };
        assert_eq!(
            validate(&mode, &panel(vec![mode]), &no_width),
            Err(Rejection::ActiveSize {
                axis: Axis::Horizontal,
                value_px: 1,
                max_px: 0
            })
        );
        let no_height = GpuCaps {
            max_height: 0,
            ..PI4_HDMI
        };
        assert_eq!(
            validate(&mode, &panel(vec![mode]), &no_height),
            Err(Rejection::ActiveSize {
                axis: Axis::Vertical,
                value_px: 1,
                max_px: 0
            })
        );
    }

    #[test]
    fn the_size_limits_hold_for_every_monitor_kind() {
        let narrow = GpuCaps {
            max_width: 319,
            ..LOW_CLOCK
        };
        assert!(validate(&mode_240p(), &generic_15(), &LOW_CLOCK).is_ok());
        assert_eq!(
            validate(&mode_240p(), &generic_15(), &narrow),
            Err(Rejection::ActiveSize {
                axis: Axis::Horizontal,
                value_px: 320,
                max_px: 319
            })
        );
        let short = GpuCaps {
            max_height: 575,
            ..VEC
        };
        let profile = TvStandard::Pal.profile();
        assert!(validate(&neptron_types::TV_625_576I, &profile, &VEC).is_ok());
        assert_eq!(
            validate(&neptron_types::TV_625_576I, &profile, &short),
            Err(Rejection::ActiveSize {
                axis: Axis::Vertical,
                value_px: 576,
                max_px: 575
            })
        );
    }

    #[test]
    fn the_pixel_clock_is_checked_before_the_size() {
        let slow = Modeline {
            pclock_hz: 24_000_000,
            ..uhd_30()
        };
        assert!(matches!(on_pi4(slow), Err(Rejection::PixelClock { .. })));
    }

    /// The GPU entry `pi_vc4_composite`: one pixel clock, interlace.
    const VEC: GpuCaps = GpuCaps {
        pclock_min_hz: 13_500_000,
        pclock_max_hz: 13_500_000,
        interlace: true,
        flip_per_field: false,
        pclock_grid: None,
        max_width: 720,
        max_height: 576,
    };

    #[test]
    fn each_standard_accepts_its_two_modes_and_carries_the_standard() {
        for standard in TvStandard::ALL {
            for mode in standard.modes() {
                let validated = validate(&mode, &standard.profile(), &VEC).unwrap();
                assert_eq!(validated.mode(), &mode);
                assert_eq!(validated.tv_standard(), Some(standard));
            }
        }
        let crt = validate(&mode_240p(), &generic_15(), &LOW_CLOCK).unwrap();
        assert_eq!(crt.tv_standard(), None);
        let flat = validate(&vga(), &panel(vec![vga()]), &CAPS).unwrap();
        assert_eq!(flat.tv_standard(), None);
    }

    #[test]
    fn a_standard_refuses_the_modes_of_the_other_line_system() {
        for standard in TvStandard::ALL {
            let other = if standard.lines() == 525 {
                TvStandard::Pal
            } else {
                TvStandard::Ntsc
            };
            for mode in other.modes() {
                assert_eq!(
                    validate(&mode, &standard.profile(), &VEC),
                    Err(Rejection::NotATvMode { mode, standard })
                );
            }
        }
    }

    #[test]
    fn a_tv_refuses_every_changed_field() {
        let wide = GpuCaps {
            pclock_min_hz: 1_000_000,
            ..CAPS
        };
        let base = neptron_types::TV_525_240P;
        let changed = [
            Modeline {
                pclock_hz: 13_501_000,
                ..base
            },
            Modeline {
                pclock_hz: 13_499_000,
                ..base
            },
            Modeline {
                hactive: 716,
                ..base
            },
            Modeline {
                hsync_start: 735,
                ..base
            },
            Modeline {
                hsync_end: 799,
                ..base
            },
            Modeline {
                htotal: 864,
                ..base
            },
            Modeline {
                vactive: 239,
                ..base
            },
            Modeline {
                vsync_start: 244,
                ..base
            },
            Modeline {
                vsync_end: 247,
                ..base
            },
            Modeline {
                vtotal: 263,
                ..base
            },
            Modeline {
                interlace: true,
                ..base
            },
            Modeline {
                doublescan: true,
                ..base
            },
            Modeline {
                hsync_positive: true,
                ..base
            },
            Modeline {
                vsync_positive: true,
                ..base
            },
        ];
        let profile = TvStandard::Ntsc.profile();
        for mode in changed {
            assert_eq!(
                validate(&mode, &profile, &wide),
                Err(Rejection::NotATvMode {
                    mode,
                    standard: TvStandard::Ntsc
                }),
                "{mode:?}"
            );
        }
    }

    #[test]
    fn every_tv_mode_passes_the_15_khz_rails() {
        for mode in [
            neptron_types::TV_525_240P,
            neptron_types::TV_525_480I,
            neptron_types::TV_625_288P,
            neptron_types::TV_625_576I,
        ] {
            let measure = Measure::of(&mode);
            assert!(measure.line_rate_mhz < crate::class::CLASS_25_KHZ_MIN_LINE_RATE_MHZ);
            assert_eq!(check_rails(&measure), Ok(()), "{mode:?}");
        }
    }

    #[test]
    fn gpu_limits_come_before_the_tv_table() {
        let profile = TvStandard::Pal.profile();
        assert_eq!(
            validate(&neptron_types::TV_625_288P, &profile, &CAPS),
            Err(Rejection::PixelClock {
                value_hz: 13_500_000,
                min_hz: 25_000_000,
                max_hz: 400_000_000
            })
        );
        let no_interlace = GpuCaps {
            interlace: false,
            ..VEC
        };
        assert_eq!(
            validate(&neptron_types::TV_625_576I, &profile, &no_interlace),
            Err(Rejection::Interlace {
                forbidden_by: InterlaceLimit::Gpu
            })
        );
        assert!(validate(&neptron_types::TV_625_288P, &profile, &no_interlace).is_ok());
    }
}
