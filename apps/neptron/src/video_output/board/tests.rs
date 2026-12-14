use std::path::Path;

use neptron_types::GpuCaps;
use neptron_video::{ClockParent, dpi_clock_choice, validate_mode};

use super::*;
use crate::presets::Presets;

/// The shipped presets of `data/monitors`.
fn shipped_presets() -> Presets {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/monitors");
    let (presets, issues) = Presets::load(&dir).expect("the monitor folder");
    assert!(issues.is_empty(), "{issues:?}");
    presets
}

/// The DPI caps of a model, as the shipped hardware matrix gives them.
fn dpi_caps(model: Model) -> GpuCaps {
    let id = match model {
        Model::Pi3 => "pi_vc4_dpi",
        Model::Pi4 => "pi4_vc4_dpi",
        Model::Pi5 => "pi5_rp1_dpi",
        Model::Pc | Model::OtherArm => panic!("no DPI on {model:?}"),
    };
    let matrix = neptron_platform::Matrix::builtin().expect("the shipped matrix");
    matrix
        .entries()
        .iter()
        .find(|e| e.id == id)
        .map(|e| e.caps)
        .unwrap_or_else(|| panic!("{id} is in data/hardware/matrix.toml"))
}

/// The crystal of the DPI clock of a Pi 3 and a Pi 4, the first parent of
/// its mux.
fn crystal(model: Model) -> ClockParent {
    let rate_hz = match model {
        Model::Pi3 => 19_200_000,
        Model::Pi4 => 54_000_000,
        _ => panic!("no crystal parent on {model:?}"),
    };
    ClockParent {
        name: "xosc".to_owned(),
        rate_hz,
    }
}

#[test]
fn each_panel_timing_fits_the_default_preset_of_its_answer_on_every_model() {
    let presets = shipped_presets();
    for answer in MonitorAnswer::ALL {
        let profile = presets
            .get(answer.default_preset())
            .expect("the default preset is shipped");
        let mode = answer.panel_timing().modeline();
        for model in Model::PI {
            // The panel timing is never committed, so the clock grid of the
            // commit path does not judge it; the replay below does.
            let caps = GpuCaps {
                pclock_grid: None,
                ..dpi_caps(model)
            };
            if let Err(e) = validate_mode(&mode, profile, &caps) {
                panic!("{answer:?} on {model:?}: {e}");
            }
        }
    }
}

#[test]
fn each_panel_timing_is_an_exact_clock_of_the_crystal_of_a_pi_3_and_a_pi_4() {
    for timing in [PANEL_15_KHZ, PANEL_31_KHZ] {
        let asked = u64::from(timing.pclock_khz) * 1_000;
        for model in [Model::Pi3, Model::Pi4] {
            let parents = [crystal(model)];
            let choice = dpi_clock_choice(&parents, asked, true).expect("a choice");
            assert_eq!(choice.rate_hz, asked, "{timing:?} on {model:?}");
        }
    }
}

#[test]
fn the_panel_timings_have_the_rates_of_the_spec() {
    let rates = |t: PanelTiming| {
        let mode = t.modeline();
        (mode.line_rate_mhz(), mode.field_rate_mhz())
    };
    let (line, field) = rates(PANEL_15_KHZ);
    assert_eq!(line / 1_000, 15_724, "15.725 kHz");
    assert_eq!(field, 60_018, "60.02 Hz");
    let (line, field) = rates(PANEL_31_KHZ);
    assert_eq!(line / 1_000, 31_475, "31.475 kHz");
    assert_eq!(field / 10, 5_995, "59.95 Hz");
    for timing in [PANEL_15_KHZ, PANEL_31_KHZ] {
        let mode = timing.modeline();
        assert!(!mode.interlace && !mode.hsync_positive && !mode.vsync_positive);
    }
}

#[test]
fn the_timing_lines_are_the_ones_of_the_overlay() {
    assert_eq!(
        PANEL_15_KHZ.directive_lines(),
        [
            "dtparam=clock-frequency=6400000",
            "dtparam=hactive=320",
            "dtparam=hfp=12",
            "dtparam=hsync=28",
            "dtparam=hbp=47",
            "dtparam=vactive=240",
            "dtparam=vfp=3",
            "dtparam=vsync=3",
            "dtparam=vbp=16",
            "dtparam=hsync-invert",
            "dtparam=vsync-invert",
        ]
    );
    assert_eq!(
        PANEL_31_KHZ.directive_lines()[..9],
        [
            "dtparam=clock-frequency=19200000",
            "dtparam=hactive=480",
            "dtparam=hfp=12",
            "dtparam=hsync=48",
            "dtparam=hbp=70",
            "dtparam=vactive=480",
            "dtparam=vfp=10",
            "dtparam=vsync=3",
            "dtparam=vbp=32",
        ]
    );
}

#[test]
fn every_preset_of_the_15_khz_class_has_negative_syncs() {
    let presets = shipped_presets();
    let class: Vec<&MonitorProfile> = presets
        .profiles()
        .iter()
        .filter(|p| MonitorAnswer::Khz15.admits(p))
        .collect();
    assert!(class.iter().any(|p| p.id == "generic_15"));
    for profile in class {
        let MonitorKind::Crt { ranges } = &profile.kind else {
            panic!("{}: not a CRT", profile.id);
        };
        for range in ranges {
            assert!(
                !range.hsync_positive && !range.vsync_positive,
                "{} has a positive sync: a SCART board needs negative syncs",
                profile.id
            );
        }
    }
}

#[test]
fn each_answer_admits_its_default_preset_and_no_preset_of_another_class() {
    let presets = shipped_presets();
    let admits = |answer: MonitorAnswer, id: &str| {
        answer.admits(presets.get(id).unwrap_or_else(|| panic!("{id}")))
    };
    for answer in MonitorAnswer::ALL {
        assert!(admits(answer, answer.default_preset()), "{answer:?}");
    }
    assert!(!admits(MonitorAnswer::Khz15, "pc_31_120"));
    assert!(!admits(MonitorAnswer::Khz15, "arcade_15_31"));
    assert!(!admits(MonitorAnswer::Khz31, "generic_15"));
    assert!(!admits(MonitorAnswer::Khz31, "arcade_15_31"));
    assert!(admits(MonitorAnswer::Khz15And31, "generic_15"));
    assert!(admits(MonitorAnswer::Khz15And31, "pc_31_120"));
    for answer in MonitorAnswer::ALL {
        // A 25 kHz range is in no class of an answer.
        assert!(!admits(answer, "arcade_25"), "{answer:?}");
        assert!(!admits(answer, "arcade_15_25"), "{answer:?}");
        // m3129 has a positive 15 kHz range and ranges at 24 and 31 kHz.
        assert!(!admits(answer, "m3129"), "{answer:?}");
    }
}

#[test]
fn a_profile_with_no_crt_range_is_inside_no_class() {
    let panel = MonitorProfile {
        id: "panel".to_owned(),
        kind: MonitorKind::FlatPanel { modes: Vec::new() },
    };
    let empty = MonitorProfile {
        id: "empty".to_owned(),
        kind: MonitorKind::Crt { ranges: Vec::new() },
    };
    for answer in MonitorAnswer::ALL {
        assert!(!answer.admits(&panel), "{answer:?}");
        assert!(!answer.admits(&empty), "{answer:?}");
    }
}

#[test]
fn the_values_parse_in_any_case_and_each_board_has_its_row() {
    for (i, preset) in BOARDS.iter().enumerate() {
        assert_eq!(Board::ALL[i], preset.board);
        assert_eq!(preset.board.preset(), preset);
        assert_eq!(Board::parse(preset.value), Some(preset.board));
        assert_eq!(
            Board::parse(&preset.value.to_ascii_uppercase()),
            Some(preset.board)
        );
        assert!(preset.label.eq_ignore_ascii_case(preset.value));
    }
    assert_eq!(Board::parse("vga66"), None);
    assert_eq!(Board::parse("custom"), None);
    for answer in MonitorAnswer::ALL {
        assert_eq!(MonitorAnswer::parse(answer.value()), Some(answer));
        assert_eq!(
            MonitorAnswer::parse(&answer.value().to_ascii_uppercase()),
            Some(answer)
        );
    }
    assert_eq!(MonitorAnswer::parse("20khz"), None);
}

#[test]
fn only_the_scart_boards_with_one_answer_need_no_monitor_line() {
    assert_eq!(Board::Vga666.default_answer(), None);
    assert_eq!(Board::RgbDual.default_answer(), None);
    assert_eq!(Board::Pi2Scart.default_answer(), Some(MonitorAnswer::Khz15));
    assert_eq!(Board::RgbPi.default_answer(), Some(MonitorAnswer::Khz15));
    assert_eq!(Board::Vga666.preset().answers, MonitorAnswer::ALL);
    assert_eq!(
        Board::RgbDual.preset().answers,
        [MonitorAnswer::Khz15, MonitorAnswer::Khz31]
    );
}

#[test]
fn the_sound_follows_the_board_the_answer_and_the_model() {
    use BoardSound::{Gpio18And19, Jack, UsbOnly};
    use MonitorAnswer::{Khz15, Khz31};
    for model in [Model::Pi3, Model::Pi4] {
        assert_eq!(Board::Vga666.sound(model, Khz31), Jack);
        assert_eq!(Board::Pi2Scart.sound(model, Khz15), Jack);
        assert_eq!(Board::RgbPi.sound(model, Khz15), Gpio18And19);
        assert_eq!(Board::RgbDual.sound(model, Khz15), Gpio18And19);
        assert_eq!(Board::RgbDual.sound(model, Khz31), Jack);
    }
    for board in Board::ALL {
        assert_eq!(board.sound(Model::Pi5, Khz15), UsbOnly, "{board:?}");
    }
}

#[test]
fn interlace_is_offered_on_a_pi_3_and_a_pi_4_and_every_board_is_untested() {
    for preset in &BOARDS {
        assert_eq!(preset.interlace_models, [Model::Pi3, Model::Pi4]);
        assert!(preset.tested_models.is_empty(), "{:?}", preset.board);
        let twelve: &[Model] = match preset.bus {
            BusFormat::Rgb666 => &[Model::Pi5],
            BusFormat::Rgb666Padhi => &[],
        };
        assert_eq!(preset.twelve_bit_models, twelve, "{:?}", preset.board);
    }
}

/// The 320x240 canvas of the menu, as the app draws it.
static MENU_CANVAS: [u8; 320 * 240 * 2] = [0; 320 * 240 * 2];

/// The source of the menu canvas, as the app plans it.
const MENU_SOURCE: neptron_types::SourceGeometry = neptron_types::SourceGeometry {
    width: 320,
    height: 240,
    refresh_mhz: 60_000,
    aspect_milli: 1_333,
    interlaced: false,
    rotation: neptron_types::Rotation::R0,
};

/// The menu takes a progressive mode on each board and answer, on each
/// model, with interlace on or off in the caps: a wrong interlaced
/// picture can never hide the menu that turns interlace off.
#[test]
fn the_menu_mode_on_each_board_is_progressive() {
    use neptron_testkit::{FakeDisplay, SimClock};
    use neptron_types::{Frame, PixelFormat};
    use neptron_video::{Content, Monitor, PolicySettings, VideoEngine};
    let presets = shipped_presets();
    let canvas = Frame {
        data: &MENU_CANVAS,
        width: 320,
        height: 240,
        pitch: 640,
        format: PixelFormat::Rgb565,
    };
    for model in Model::PI {
        for interlace in [false, true] {
            for preset in &BOARDS {
                for answer in preset.answers {
                    let what = format!("{:?} {answer:?} {model:?} {interlace}", preset.board);
                    let caps = GpuCaps {
                        interlace,
                        ..dpi_caps(model)
                    };
                    let profile = presets
                        .get(answer.default_preset())
                        .expect("the default preset is shipped")
                        .clone();
                    let fake = FakeDisplay::new(SimClock::new(), caps);
                    let mut engine = VideoEngine::new(
                        fake.clone(),
                        Monitor::Profile(profile),
                        PolicySettings::default(),
                        true,
                    );
                    engine.set_content(Content::Menu);
                    engine.begin_frame(MENU_SOURCE);
                    engine
                        .present(None, Some(canvas))
                        .unwrap_or_else(|e| panic!("{what}: {e}"));
                    engine.wait_flip().unwrap_or_else(|e| panic!("{what}: {e}"));
                    let switches = fake.mode_switches();
                    assert!(!switches.is_empty(), "{what}: the menu has a mode");
                    for switch in switches {
                        assert!(!switch.requested.interlace, "{what}: {switch:?}");
                        assert!(!switch.active.interlace, "{what}: {switch:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_screen_type_inside_the_class_of_the_answer_is_used() {
    let presets = shipped_presets();
    assert_eq!(
        screen_type_for(MonitorAnswer::Khz15, "auto", &presets),
        ("generic_15".to_owned(), None)
    );
    assert_eq!(
        screen_type_for(MonitorAnswer::Khz15, "pal", &presets),
        ("pal".to_owned(), None)
    );
    assert_eq!(
        screen_type_for(MonitorAnswer::Khz15And31, "pc_31_120", &presets),
        ("pc_31_120".to_owned(), None)
    );
    assert_eq!(
        screen_type_for(MonitorAnswer::Khz31, "auto", &presets),
        ("pc_31_120".to_owned(), None)
    );
}

#[test]
fn a_screen_type_outside_the_class_gives_the_default_with_a_notice() {
    let presets = shipped_presets();
    assert_eq!(
        screen_type_for(MonitorAnswer::Khz15, "pc_31_120", &presets),
        (
            "generic_15".to_owned(),
            Some(
                "The screen type PC 31 kHz is not for a 15 kHz screen. This start uses Generic 15 kHz."
                    .to_owned()
            )
        )
    );
    let (id, notice) = screen_type_for(MonitorAnswer::Khz31, "flat", &presets);
    assert_eq!(id, "pc_31_120");
    assert!(notice.is_some());
    let (id, notice) = screen_type_for(MonitorAnswer::Khz15And31, "no_such_preset", &presets);
    assert_eq!(id, "arcade_15_31");
    assert_eq!(
        notice.as_deref(),
        Some(
            "The screen type no_such_preset is not for a 15-31 kHz screen. This start uses Arcade 15/31 kHz."
        )
    );
}
