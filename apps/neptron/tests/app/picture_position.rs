//! The picture position and width through the app (OP-123,
//! `docs/spec/picture-position.md`): the screen of Settings > Display for
//! the monitor, the screen of the quick menu for the game or the system,
//! each press on the wire at once, the limit text, Accept stores, Back
//! restores, Reset, the sum of the levels at launch, the menu mode on the
//! monitor value, a TV with no width and a flat panel with the row
//! disabled.

use std::path::Path;

use neptron::NextRun;
use neptron::pages::{NOT_USED_ON_A_PANEL, POSITION_LABEL};
use neptron_types::{Control, Modeline};
use neptron_ui::screens::{LIMIT_TEXT, POSITION_SCREEN};
use neptron_video::PictureAdjust;

use crate::rig::{Rig, in_child, test_name};

/// The monitor file of `generic_15`, below the config folder.
const MONITOR_FILE: &str = "monitors/generic_15.toml";

fn game() -> NextRun {
    NextRun {
        pads: Vec::new(),
        game: Some(neptron::relaunch::GameRef {
            system: "nes".to_owned(),
            path: "nes/Test Game.nes".to_owned(),
        }),
        notice: None,
    }
}

/// A rig on `generic_15` with `files` (path below the config folder, text)
/// written before the boot.
fn crt_rig(dir: &Path, files: &[(&str, &str)]) -> Rig {
    let rig = Rig::new(dir);
    let config = rig.paths.config();
    std::fs::create_dir_all(&config).expect("the config folder");
    std::fs::write(
        config.join("global.toml"),
        "schema_version = 1\n\n[display]\nmonitor = \"generic_15\"\n",
    )
    .expect("the settings");
    for (path, text) in files {
        let path = config.join(path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("folder");
        std::fs::write(path, text).expect("a file");
    }
    rig
}

fn picture_file(h: i16, v: i16, width: i16) -> String {
    format!(
        "schema_version = 1\n\n[display]\npicture_h = {h}\npicture_v = {v}\npicture_width = {width}\n"
    )
}

fn read(rig: &Rig, path: &str) -> Option<String> {
    std::fs::read_to_string(rig.paths.config().join(path)).ok()
}

fn wire(rig: &Rig) -> Modeline {
    rig.display.active_mode().expect("a mode")
}

/// The steps the mode on screen got.
fn got(rig: &mut Rig) -> PictureAdjust {
    let engine = rig.shell().engine().expect("an engine");
    engine
        .current()
        .expect("a mode")
        .chosen
        .proposal
        .picture
        .got
}

fn asked(rig: &mut Rig) -> PictureAdjust {
    let engine = rig.shell().engine().expect("an engine");
    engine
        .current()
        .expect("a mode")
        .chosen
        .proposal
        .picture
        .asked
}

/// Opens Settings > Display > Picture position from the game list.
fn to_monitor_position(rig: &mut Rig) {
    rig.focus("Settings");
    rig.tap(&[Control::A]);
    rig.focus("Display");
    rig.tap(&[Control::A]);
    rig.focus(POSITION_LABEL);
    rig.tap(&[Control::A]);
    rig.frames(2);
    assert_eq!(rig.screen(), POSITION_SCREEN);
}

/// Opens the quick menu, Picture position, and the row `level`.
fn to_game_position(rig: &mut Rig, level: &str) {
    rig.open_menu();
    rig.focus(POSITION_LABEL);
    rig.tap(&[Control::A]);
    rig.focus(level);
    rig.tap(&[Control::A]);
    rig.frames(2);
    assert_eq!(rig.screen(), POSITION_SCREEN);
}

fn labels(rig: &mut Rig) -> Vec<String> {
    rig.tree().rows.into_iter().map(|r| r.label).collect()
}

fn boot_list(rig: &mut Rig) {
    rig.boot(None);
    rig.scanned();
}

fn boot_game(rig: &mut Rig) {
    rig.boot(Some(game()));
    rig.scanned();
    rig.until(600, "the game's mode", |r| {
        r.display.active_mode().is_some_and(|m| m.vactive == 240)
    });
}

/// The monitor screen: a press moves the menu picture at once, Accept
/// writes the monitor file, and the mode keeps the value.
#[test]
#[ignore = "tier 2"]
fn the_monitor_value_applies_at_once_and_accept_stores_it_in_the_monitor_file() {
    let test = test_name(
        module_path!(),
        "the_monitor_value_applies_at_once_and_accept_stores_it_in_the_monitor_file",
    );
    in_child(&test, |dir| {
        let mut rig = crt_rig(dir, &[]);
        boot_list(&mut rig);
        let before = wire(&rig);
        to_monitor_position(&mut rig);
        assert!(labels(&mut rig).contains(&"H 0  V 0  Width 0".to_owned()));
        rig.tap(&[Control::Down]);
        rig.frames(4);
        let down = wire(&rig);
        assert_eq!(down.vsync_start + 1, before.vsync_start, "{down:?}");
        assert_eq!(
            (down.hactive, down.vactive),
            (before.hactive, before.vactive)
        );
        assert!(labels(&mut rig).contains(&"H 0  V +1  Width 0".to_owned()));
        assert_eq!(
            read(&rig, MONITOR_FILE),
            None,
            "nothing written before Accept"
        );
        rig.tap(&[Control::A]);
        rig.frames(4);
        assert_eq!(rig.screen(), "display");
        assert_eq!(wire(&rig), down);
        rig.finish();
        let file = read(&rig, MONITOR_FILE).expect("the monitor file");
        assert!(file.contains("picture_v = 1"), "{file}");
        assert!(
            !file.contains("picture_h"),
            "a value of 0 is not kept: {file}"
        );
    });
}

/// Back puts the stored values and their mode back.
#[test]
#[ignore = "tier 2"]
fn back_restores_the_mode() {
    let test = test_name(module_path!(), "back_restores_the_mode");
    in_child(&test, |dir| {
        let mut rig = crt_rig(dir, &[]);
        boot_list(&mut rig);
        let before = wire(&rig);
        to_monitor_position(&mut rig);
        rig.tap(&[Control::Left]);
        rig.tap(&[Control::L]);
        rig.frames(4);
        assert_ne!(wire(&rig), before);
        rig.tap(&[Control::B]);
        rig.frames(4);
        assert_eq!(rig.screen(), "display");
        assert_eq!(wire(&rig), before);
        rig.finish();
        assert_eq!(read(&rig, MONITOR_FILE), None);
    });
}

/// Right past the porch floor stops with the limit text, and the mode
/// does not move; Reset brings the level to 0.
#[test]
#[ignore = "tier 2"]
fn a_press_past_the_limit_stops_with_the_text_and_reset_gives_zero() {
    let test = test_name(
        module_path!(),
        "a_press_past_the_limit_stops_with_the_text_and_reset_gives_zero",
    );
    in_child(&test, |dir| {
        let mut rig = crt_rig(dir, &[]);
        boot_list(&mut rig);
        let before = wire(&rig);
        to_monitor_position(&mut rig);
        let mut last = before;
        let mut stopped = false;
        for _ in 0..25 {
            rig.tap(&[Control::Right]);
            rig.frames(4);
            if labels(&mut rig).contains(&LIMIT_TEXT.to_owned()) {
                assert_eq!(wire(&rig), last, "a stopped press changes nothing");
                stopped = true;
                break;
            }
            last = wire(&rig);
        }
        assert!(stopped, "no limit in 25 steps");
        let picture = rig.shell().snapshot().picture.expect("the screen");
        assert!(picture.limit);
        assert_eq!(got(&mut rig).h, picture.h);
        rig.tap(&[Control::X]);
        rig.frames(4);
        let picture = rig.shell().snapshot().picture.expect("the screen");
        assert_eq!((picture.h, picture.v, picture.width), (0, 0, Some(0)));
        assert!(!picture.limit);
        assert_eq!(wire(&rig), before);
        rig.finish();
    });
}

/// The three levels add at the launch of a game.
#[test]
#[ignore = "tier 2"]
fn the_levels_add_at_launch() {
    let test = test_name(module_path!(), "the_levels_add_at_launch");
    in_child(&test, |dir| {
        let monitor = picture_file(-1, -2, 0);
        let system = picture_file(-1, 0, -3);
        let game = picture_file(0, -1, 1);
        let mut rig = crt_rig(
            dir,
            &[
                (MONITOR_FILE, &monitor),
                ("systems/nes.toml", &system),
                ("games/nes/Test Game.toml", &game),
            ],
        );
        boot_game(&mut rig);
        let sum = PictureAdjust {
            h: -2,
            v: -3,
            width: -2,
        };
        assert_eq!(asked(&mut rig), sum);
        // A 240-line mode of `generic_15` has one line of room above: the
        // mode stops at the porch floor and keeps the other axes.
        assert_eq!(got(&mut rig), PictureAdjust { v: -1, ..sum });
        rig.finish();
    });
}

/// The monitor value moves the menu: the mode of the game list.
#[test]
#[ignore = "tier 2"]
fn the_monitor_value_moves_the_menu_mode() {
    let test = test_name(module_path!(), "the_monitor_value_moves_the_menu_mode");
    in_child(&test, |dir| {
        let monitor = picture_file(0, -1, 3);
        let mut rig = crt_rig(dir, &[(MONITOR_FILE, &monitor)]);
        boot_list(&mut rig);
        assert_eq!(
            asked(&mut rig),
            PictureAdjust {
                h: 0,
                v: -1,
                width: 3
            }
        );
        let got = got(&mut rig);
        assert_eq!(got.v, -1);
        assert!(got.width > 0, "{got:?}");
        rig.finish();
    });
}

/// The quick menu writes the game level, and the system level apart.
#[test]
#[ignore = "tier 2"]
fn the_quick_menu_stores_the_game_and_the_system_level() {
    let test = test_name(
        module_path!(),
        "the_quick_menu_stores_the_game_and_the_system_level",
    );
    in_child(&test, |dir| {
        let mut rig = crt_rig(dir, &[]);
        boot_game(&mut rig);
        let before = wire(&rig);
        to_game_position(&mut rig, "This game");
        assert!(labels(&mut rig).contains(&"Picture position: this game".to_owned()));
        rig.tap(&[Control::R]);
        rig.frames(4);
        let wider = wire(&rig);
        assert_eq!(wider.hactive, before.hactive);
        assert!(
            u64::from(wider.hactive) * 1_000_000_000 / u64::from(wider.pclock_hz)
                > u64::from(before.hactive) * 1_000_000_000 / u64::from(before.pclock_hz),
            "{wider:?} {before:?}"
        );
        // Over the game the UI is the band of the caption alone.
        let ui_dest = rig.display.frames().last().expect("a frame").scene.ui_dest;
        assert!(
            ui_dest.h > 0 && ui_dest.h < u32::from(wider.vactive) / 2,
            "{ui_dest:?}"
        );
        rig.tap(&[Control::A]);
        rig.frames(4);

        // Accept goes back to the choice of the level.
        assert_eq!(rig.screen(), "page");
        rig.focus("This system");
        rig.tap(&[Control::A]);
        rig.frames(2);
        rig.tap(&[Control::Up]);
        rig.tap(&[Control::A]);
        rig.frames(4);
        assert_eq!(
            asked(&mut rig),
            PictureAdjust {
                h: 0,
                v: -1,
                width: 1
            }
        );
        rig.finish();
        let file = read(&rig, "games/nes/Test Game.toml").expect("the game file");
        assert!(file.contains("picture_width = 1"), "{file}");
        assert!(!file.contains("picture_v"), "{file}");
        let file = read(&rig, "systems/nes.toml").expect("the system file");
        assert!(file.contains("picture_v = -1"), "{file}");
        assert!(!file.contains("picture_width"), "{file}");
    });
}

/// A TV moves the picture and has no width.
#[test]
#[ignore = "tier 2"]
fn a_tv_has_position_and_no_width() {
    let test = test_name(module_path!(), "a_tv_has_position_and_no_width");
    in_child(&test, |dir| {
        let mut rig = crate::tv::composite_rig(dir);
        boot_list(&mut rig);
        crate::tv::dismiss_notices(&mut rig);
        let before = rig.display.frames().last().expect("a frame").scene.ui_dest;
        to_monitor_position(&mut rig);
        assert!(labels(&mut rig).contains(&"H 0  V 0".to_owned()));
        assert!(labels(&mut rig).contains(&"D-pad: move".to_owned()));
        rig.tap(&[Control::R]);
        rig.tap(&[Control::Right]);
        rig.frames(4);
        let picture = rig.shell().snapshot().picture.expect("the screen");
        assert_eq!((picture.h, picture.width), (1, None));
        let after = rig.display.frames().last().expect("a frame").scene.ui_dest;
        assert_eq!(after.x, before.x + 4);
        assert_eq!(after.w, before.w);
        rig.tap(&[Control::A]);
        rig.frames(4);
        rig.finish();
        let file = read(&rig, "monitors/tv_ntsc.toml").expect("the TV file");
        assert!(file.contains("picture_h = 1"), "{file}");
        assert!(!file.contains("picture_width"), "{file}");
    });
}

/// A flat panel shows the row disabled with its reason.
#[test]
#[ignore = "tier 2"]
fn a_flat_panel_has_the_row_disabled() {
    let test = test_name(module_path!(), "a_flat_panel_has_the_row_disabled");
    in_child(&test, |dir| {
        let mut rig = Rig::new(dir);
        crate::panel::sysfs_with_panel(&rig.paths.sysfs, crate::panel::PANEL_1080P);
        rig.output = "HDMI-A-1".to_owned();
        boot_list(&mut rig);
        rig.focus("Settings");
        rig.tap(&[Control::A]);
        rig.focus("Display");
        rig.tap(&[Control::A]);
        rig.frames(2);
        let row = rig
            .shell()
            .snapshot()
            .settings
            .rows
            .iter()
            .find(|r| r.label == POSITION_LABEL)
            .cloned()
            .expect("the row");
        assert!(!row.is_enabled());
        assert_eq!(row.unavailable.as_deref(), Some(NOT_USED_ON_A_PANEL));
        rig.finish();
    });
}
