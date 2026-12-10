use neptron_types::{CrtRange, Modeline, TvStandard};

use super::*;

fn panel(lines: &[u16]) -> MonitorKind {
    MonitorKind::FlatPanel {
        modes: lines
            .iter()
            .map(|&vactive| Modeline {
                pclock_hz: 148_500_000,
                hactive: 1_920,
                hsync_start: 2_008,
                hsync_end: 2_052,
                htotal: 2_200,
                vactive,
                vsync_start: vactive + 4,
                vsync_end: vactive + 9,
                vtotal: vactive + 45,
                interlace: false,
                doublescan: false,
                hsync_positive: true,
                vsync_positive: true,
            })
            .collect(),
    }
}

const BEETLE: [u8; 5] = [1, 2, 4, 8, 16];
const FLYCAST: [u8; 4] = [1, 2, 3, 4];

/// The rule on a flat panel with no scanlines and no machine limit.
fn on_panel(wanted: u8, screen: u32, native: u16, offered: &[u8]) -> ScalePick {
    internal_scale(&ScaleInputs {
        monitor: &panel(&[1_080]),
        scanlines: ScanlineMode::Auto,
        wanted,
        machine_max: None,
        lines: ScreenLines { screen, native },
        offered,
    })
}

fn pick(k: u8, reason: Option<ScaleReason>) -> ScalePick {
    ScalePick { k, reason }
}

#[test]
fn native_is_the_default_and_gives_1x_on_every_display() {
    let crt = MonitorKind::Crt {
        ranges: Vec::<CrtRange>::new(),
    };
    let tv = MonitorKind::Tv {
        standard: TvStandard::Ntsc,
    };
    for monitor in [crt, tv, panel(&[2_160])] {
        let k = internal_scale(&ScaleInputs {
            monitor: &monitor,
            scanlines: ScanlineMode::Off,
            wanted: 1,
            machine_max: None,
            lines: ScreenLines {
                screen: 2_160,
                native: 240,
            },
            offered: &BEETLE,
        });
        assert_eq!(k, pick(1, None), "{monitor:?}");
    }
}

#[test]
fn a_crt_and_a_tv_always_take_1x() {
    let crt = MonitorKind::Crt {
        ranges: Vec::<CrtRange>::new(),
    };
    let tv = MonitorKind::Tv {
        standard: TvStandard::Pal,
    };
    for monitor in [crt, tv] {
        for scanlines in [ScanlineMode::Auto, ScanlineMode::Off, ScanlineMode::On] {
            let k = internal_scale(&ScaleInputs {
                monitor: &monitor,
                scanlines,
                wanted: 4,
                machine_max: None,
                lines: ScreenLines {
                    screen: 960,
                    native: 240,
                },
                offered: &BEETLE,
            });
            assert_eq!(k, pick(1, Some(ScaleReason::Tube)), "{monitor:?}");
        }
    }
}

#[test]
fn scanlines_on_a_panel_take_1x_and_auto_does_not() {
    let at = |scanlines| {
        internal_scale(&ScaleInputs {
            monitor: &panel(&[1_080]),
            scanlines,
            wanted: 4,
            machine_max: None,
            lines: ScreenLines {
                screen: 960,
                native: 240,
            },
            offered: &BEETLE,
        })
    };
    assert_eq!(at(ScanlineMode::On), pick(1, Some(ScaleReason::Scanlines)));
    assert_eq!(
        at(ScanlineMode::Auto),
        pick(4, None),
        "auto draws none here"
    );
    assert_eq!(at(ScanlineMode::Off), pick(4, None));
}

#[test]
fn a_panel_takes_the_value_of_the_player() {
    for wanted in 1..=4 {
        assert_eq!(on_panel(wanted, 1_920, 480, &FLYCAST), pick(wanted, None));
    }
}

#[test]
fn a_scale_the_core_does_not_offer_takes_the_largest_below_it() {
    assert_eq!(
        on_panel(3, 960, 240, &BEETLE),
        pick(2, Some(ScaleReason::NotOffered))
    );
    assert_eq!(
        on_panel(4, 960, 240, &[1]),
        pick(1, Some(ScaleReason::NotOffered))
    );
}

#[test]
fn the_scale_never_goes_above_4x() {
    assert_eq!(
        on_panel(8, 4_320, 240, &BEETLE),
        pick(4, Some(ScaleReason::ScaleLimit))
    );
    assert_eq!(on_panel(16, 4_320, 240, &BEETLE).k, 4);
}

#[test]
fn the_machine_limit_caps_the_scale() {
    let at = |machine_max| {
        internal_scale(&ScaleInputs {
            monitor: &panel(&[2_160]),
            scanlines: ScanlineMode::Off,
            wanted: 4,
            machine_max,
            lines: ScreenLines {
                screen: 1_920,
                native: 480,
            },
            offered: &FLYCAST,
        })
    };
    assert_eq!(at(Some(1)), pick(1, Some(ScaleReason::MachineLimit)));
    assert_eq!(at(Some(2)), pick(2, Some(ScaleReason::MachineLimit)));
    assert_eq!(at(Some(16)), pick(4, None));
    assert_eq!(at(None), pick(4, None));
}

#[test]
fn the_core_never_draws_more_lines_than_the_screen_shows_of_the_game() {
    assert_eq!(
        on_panel(4, 960, 480, &FLYCAST),
        pick(2, Some(ScaleReason::PictureLines)),
        "a picture mode 2x gives 960 lines to a Dreamcast game"
    );
    assert_eq!(
        on_panel(4, 480, 240, &BEETLE),
        pick(2, Some(ScaleReason::PictureLines)),
        "a picture mode 2x gives 480 lines to a PlayStation game"
    );
    assert_eq!(
        on_panel(2, 200, 240, &BEETLE),
        pick(1, Some(ScaleReason::PictureLines)),
        "1x always qualifies"
    );
    assert_eq!(
        on_panel(2, 1_080, 0, &BEETLE),
        pick(1, Some(ScaleReason::PictureLines)),
        "a picture with no lines stays native"
    );
}

#[test]
fn the_reason_is_the_first_limit_of_the_next_scale_above_k() {
    let k = internal_scale(&ScaleInputs {
        monitor: &panel(&[1_080]),
        scanlines: ScanlineMode::Off,
        wanted: 4,
        machine_max: Some(2),
        lines: ScreenLines {
            screen: 960,
            native: 480,
        },
        offered: &FLYCAST,
    });
    assert_eq!(
        k,
        pick(2, Some(ScaleReason::MachineLimit)),
        "3x fails the machine limit before the lines"
    );
}

/// The table of `docs/spec/internal-resolution.md`, section 4.1: the
/// destination of the picture mode that gives the largest whole multiple,
/// and the scale that each value of the player gives in it.
#[test]
fn each_row_of_the_picture_table_gives_its_scale() {
    /// The panel, the native lines, the destination lines, the offered
    /// scales, and `k` for the values 1x to 4x.
    type Row<'a> = (&'a str, u16, u32, &'a [u8], [u8; 4]);
    let rows: [Row<'_>; 6] = [
        ("1080p PlayStation", 240, 960, &BEETLE, [1, 2, 2, 4]),
        ("1080p Dreamcast", 480, 960, &FLYCAST, [1, 2, 2, 2]),
        ("1440p PlayStation", 240, 1_440, &BEETLE, [1, 2, 2, 4]),
        ("1440p Dreamcast", 480, 1_440, &FLYCAST, [1, 2, 3, 3]),
        ("4K PlayStation", 240, 2_160, &BEETLE, [1, 2, 2, 4]),
        ("4K Dreamcast", 480, 1_920, &FLYCAST, [1, 2, 3, 4]),
    ];
    for (name, native, dest, offered, ks) in rows {
        for (wanted, k) in (1..=4).zip(ks) {
            assert_eq!(
                on_panel(wanted, dest, native, offered).k,
                k,
                "{name} at {wanted}x"
            );
        }
    }
}

#[test]
fn a_value_greys_on_a_tube_with_scanlines_and_on_a_small_panel() {
    let crt = MonitorKind::Crt {
        ranges: Vec::<CrtRange>::new(),
    };
    let tv = MonitorKind::Tv {
        standard: TvStandard::Ntsc,
    };
    let full_hd = panel(&[720, 1_080]);
    assert_eq!(value_reason(1, &crt, ScanlineMode::On, 240), None, "native");
    assert_eq!(
        value_reason(2, &crt, ScanlineMode::Off, 240),
        Some(ScaleReason::Tube)
    );
    assert_eq!(
        value_reason(2, &tv, ScanlineMode::Off, 240),
        Some(ScaleReason::Tube)
    );
    assert_eq!(
        value_reason(2, &full_hd, ScanlineMode::On, 240),
        Some(ScaleReason::Scanlines)
    );
    assert_eq!(value_reason(4, &full_hd, ScanlineMode::Auto, 240), None);
    assert_eq!(
        value_reason(3, &full_hd, ScanlineMode::Off, 480),
        Some(ScaleReason::PictureLines),
        "1440 lines on a 1080p panel"
    );
    assert_eq!(value_reason(2, &full_hd, ScanlineMode::Off, 480), None);
    assert_eq!(panel_lines(&full_hd), 1_080);
    assert_eq!(panel_lines(&crt), 0);
    assert_eq!(panel_lines(&panel(&[])), 0);
}
