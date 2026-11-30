//! A composite TV output: a connector with the `TV mode` property, as
//! `vc4` gives it on a Raspberry Pi 3. The fake display refuses every mode
//! that does not come from a TV profile, as the KMS backend does, so every
//! path that sets a mode must build it from the TV profile of a standard.

use std::path::Path;

use neptron::NextRun;
use neptron::pages::NOT_USED_ON_A_TV;
use neptron_input::BLIND_RECOVERY_HOLD_NS;
use neptron_settings::Level;
use neptron_testkit::{DisplayOptions, FakeDisplay};
use neptron_types::{
    Control, GpuCaps, Modeline, Rect, TV_525_240P, TV_625_288P, TV_PCLOCK_HZ, TvStandard,
};
use neptron_video::{Phase, SafeReason};

use crate::rig::{Rig, in_child, in_children, in_children_with, test_name};

/// The caps of the composite entry of the capability table.
const COMPOSITE_CAPS: GpuCaps = GpuCaps {
    pclock_min_hz: TV_PCLOCK_HZ,
    pclock_max_hz: TV_PCLOCK_HZ,
    interlace: true,
    flip_per_field: false,
    max_width: 720,
    max_height: 576,
};

/// The confirm window and a margin, in frames at 60 Hz.
const CONFIRM_WINDOW_FRAMES: u32 = 960;

/// The frames of the blind recovery hold at 60 Hz, and a margin.
const HOLD_FRAMES: u32 = (BLIND_RECOVERY_HOLD_NS / 16_000_000) as u32 + 30;

/// A sysfs tree of a Pi 3 under `root`: the `vc4` card with HDMI
/// disconnected and the composite connector, whose status is `unknown`.
pub(crate) fn sysfs_with_composite(root: &Path) {
    let drm = root.join("class/drm");
    let card = drm.join("card1/device");
    std::fs::create_dir_all(&card).expect("the card");
    std::fs::write(
        card.join("uevent"),
        "DRIVER=vc4-drm\nOF_NAME=gpu\nOF_COMPATIBLE_0=brcm,bcm2835-vc4\nOF_COMPATIBLE_N=1\n",
    )
    .expect("the uevent");
    for (name, status) in [("HDMI-A-1", "disconnected"), ("Composite-1", "unknown")] {
        let connector = drm.join(format!("card1-{name}"));
        std::fs::create_dir_all(&connector).expect("the connector");
        std::fs::write(connector.join("status"), format!("{status}\n")).expect("the status");
    }
}

/// A rig on the composite connector of a Pi 3, whose `TV mode` property
/// lists every standard.
pub(crate) fn composite_rig(dir: &Path) -> Rig {
    let mut rig = Rig::new(dir);
    sysfs_with_composite(&rig.paths.sysfs);
    let standards = TvStandard::ALL.to_vec();
    rig.display = FakeDisplay::with_options(
        rig.clock.clone(),
        COMPOSITE_CAPS,
        DisplayOptions {
            tv_standards: Some(standards.clone()),
            ..DisplayOptions::default()
        },
    );
    rig.output = "Composite-1".to_owned();
    rig.tv_standards = Some(standards);
    rig
}

/// Every mode the run asked for carries a TV standard and is one of the
/// two modes of that standard, and the fake took each one.
fn assert_only_tv_modes(rig: &Rig) {
    let calls = rig.display.mode_calls();
    assert!(!calls.is_empty(), "no mode was set");
    for call in &calls {
        let standard = call
            .tv_standard
            .unwrap_or_else(|| panic!("no standard: {call:?}"));
        assert!(
            standard.modes().contains(&call.requested),
            "not a mode of {standard:?}: {call:?}"
        );
        assert!(call.result.is_ok(), "refused: {call:?}");
    }
}

pub(crate) fn on_wire(rig: &Rig) -> (Modeline, TvStandard) {
    (
        rig.display.active_mode().expect("a mode"),
        rig.display.active_tv_standard().expect("a standard"),
    )
}

fn last_ui_dest(rig: &Rig) -> Rect {
    rig.display.frames().last().expect("a frame").scene.ui_dest
}

/// Closes the notices on show with OK.
pub(crate) fn dismiss_notices(rig: &mut Rig) {
    for _ in 0..8 {
        if rig.screen() != "notice" {
            return;
        }
        rig.tap(&[Control::A]);
    }
}

/// Opens Settings, Display and the option list of `row`.
pub(crate) fn open_options(rig: &mut Rig, row: &str) {
    rig.focus("Settings");
    rig.tap(&[Control::A]);
    rig.focus("Display");
    rig.tap(&[Control::A]);
    rig.focus(row);
    rig.tap(&[Control::A]);
    assert_eq!(rig.screen(), "options");
}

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

#[test]
#[ignore = "tier 2"]
fn a_tv_output_starts_on_ntsc_240p_with_the_menu_at_twice_its_width() {
    in_child(
        &test_name(
            module_path!(),
            "a_tv_output_starts_on_ntsc_240p_with_the_menu_at_twice_its_width",
        ),
        |dir| {
            let mut rig = composite_rig(dir);
            rig.boot(None);
            rig.frames(2);
            assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);
            assert_eq!(on_wire(&rig), (TV_525_240P, TvStandard::Ntsc));
            assert_eq!(
                last_ui_dest(&rig),
                Rect {
                    x: 40,
                    y: 0,
                    w: 640,
                    h: 240
                }
            );
            let display = rig.shell().snapshot().display.clone().expect("display");
            assert_eq!(display.output, "Composite-1");
            assert_eq!(display.mode, "NTSC 240p 60.05 Hz");
            assert_eq!(display.monitor, "Composite TV");
            assert_only_tv_modes(&rig);
            rig.finish();
        },
    );
}

#[test]
#[ignore = "tier 2"]
fn a_new_standard_reverts_unless_kept_and_is_written_when_kept() {
    in_child(
        &test_name(
            module_path!(),
            "a_new_standard_reverts_unless_kept_and_is_written_when_kept",
        ),
        |dir| {
            let mut rig = composite_rig(dir);
            rig.boot(None);
            rig.frames(2);
            rig.until(600, "the scan", |r| {
                !r.shell().snapshot().systems.is_empty()
            });

            open_options(&mut rig, "TV standard");
            rig.focus("PAL (50 Hz)");
            rig.tap(&[Control::A]);
            assert!(matches!(rig.shell().guard().phase(), Phase::Pending(_)));
            assert_eq!(on_wire(&rig), (TV_625_288P, TvStandard::Pal));
            assert_eq!(
                last_ui_dest(&rig),
                Rect {
                    x: 40,
                    y: 24,
                    w: 640,
                    h: 240
                }
            );
            rig.frames(CONFIRM_WINDOW_FRAMES);
            assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);
            assert_eq!(on_wire(&rig), (TV_525_240P, TvStandard::Ntsc));
            assert_eq!(rig.shell().config().tv(), "auto");
            dismiss_notices(&mut rig);
            assert_eq!(rig.screen(), "display");
            rig.focus("TV standard");
            rig.tap(&[Control::A]);
            rig.focus("PAL (50 Hz)");
            rig.tap(&[Control::A]);
            rig.keep();
            assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);
            assert_eq!(on_wire(&rig), (TV_625_288P, TvStandard::Pal));
            let display = rig.shell().snapshot().display.clone().expect("display");
            assert_eq!(display.mode, "PAL 288p 50.08 Hz");
            assert_only_tv_modes(&rig);
            rig.finish();
            let global = rig.state_file("config/global.toml");
            assert!(global.contains("tv = \"pal\""), "{global}");
            let record = rig.state_file("video/guard.toml");
            assert!(record.contains("id = \"tv_pal\""), "{record}");

            rig.boot(None);
            rig.frames(2);
            assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);
            assert_eq!(on_wire(&rig), (TV_625_288P, TvStandard::Pal));
            rig.finish();
        },
    );
}

#[test]
#[ignore = "tier 2"]
fn the_blind_recovery_on_a_tv_gives_ntsc() {
    in_child(
        &test_name(module_path!(), "the_blind_recovery_on_a_tv_gives_ntsc"),
        |dir| {
            let mut rig = composite_rig(dir);
            std::fs::create_dir_all(rig.paths.config()).expect("config");
            std::fs::write(
                rig.paths.config().join("global.toml"),
                "schema_version = 1\n\n[display]\ntv = \"pal\"\n",
            )
            .expect("global.toml");
            rig.boot(None);
            rig.frames(2);
            assert_eq!(on_wire(&rig), (TV_625_288P, TvStandard::Pal));
            rig.hold(&[Control::Select, Control::Start]);
            rig.until(HOLD_FRAMES, "the recovery", |r| {
                r.shell().guard().phase() == Phase::Safe(SafeReason::Recovery)
            });
            rig.release(&[Control::Select, Control::Start]);
            rig.frames(2);
            assert_eq!(on_wire(&rig), (TV_525_240P, TvStandard::Ntsc));
            assert_only_tv_modes(&rig);
            rig.finish();

            // The next boot starts in safe mode, on NTSC too.
            rig.boot(None);
            rig.frames(2);
            assert!(matches!(rig.shell().guard().phase(), Phase::Safe(_)));
            assert_eq!(on_wire(&rig), (TV_525_240P, TvStandard::Ntsc));
            assert_only_tv_modes(&rig);
            rig.finish();
        },
    );
}

#[test]
#[ignore = "tier 2"]
fn a_monitor_preset_has_no_effect_on_a_tv_and_says_so() {
    in_child(
        &test_name(
            module_path!(),
            "a_monitor_preset_has_no_effect_on_a_tv_and_says_so",
        ),
        |dir| {
            let mut rig = composite_rig(dir);
            std::fs::create_dir_all(rig.paths.config()).expect("config");
            std::fs::write(
                rig.paths.config().join("global.toml"),
                "schema_version = 1\n\n[display]\nmonitor = \"pc_31_120\"\n",
            )
            .expect("global.toml");
            rig.boot(None);
            rig.frames(2);
            assert_eq!(on_wire(&rig), (TV_525_240P, TvStandard::Ntsc));
            let notices: Vec<String> = rig
                .shell()
                .snapshot()
                .notices
                .iter()
                .map(|n| n.text.clone())
                .collect();
            assert!(
                notices
                    .iter()
                    .any(|n| n.contains("no effect on a TV output")),
                "{notices:?}"
            );
            assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);
            rig.until(600, "the scan", |r| {
                !r.shell().snapshot().systems.is_empty()
            });
            dismiss_notices(&mut rig);
            rig.focus("Settings");
            rig.tap(&[Control::A]);
            rig.focus("Display");
            rig.tap(&[Control::A]);
            let rows = rig.shell().snapshot().settings.rows.clone();
            let monitor = rows.iter().find(|r| r.label == "Monitor profile");
            assert_eq!(
                monitor.and_then(|r| r.unavailable.as_deref()),
                Some(NOT_USED_ON_A_TV)
            );
            let refresh = rows.iter().find(|r| r.label == "Refresh rate");
            assert_eq!(
                refresh.and_then(|r| r.unavailable.as_deref()),
                Some(NOT_USED_ON_A_TV)
            );
            for label in ["TV standard", "TV picture width", "Picture mode"] {
                let row = rows.iter().find(|r| r.label == label).expect(label);
                assert!(row.is_enabled(), "{label}");
            }
            assert_only_tv_modes(&rig);
            rig.finish();

            // A relaunch is a run of the same boot: no notice again.
            rig.boot(Some(NextRun {
                pads: Vec::new(),
                game: None,
                notice: None,
            }));
            rig.frames(2);
            let again = rig
                .shell()
                .snapshot()
                .notices
                .iter()
                .any(|n| n.text.contains("no effect on a TV output"));
            assert!(!again, "the notice shows once per boot");
            rig.finish();
        },
    );
}

#[test]
#[ignore = "tier 2"]
fn a_game_on_a_tv_runs_in_the_modes_of_the_standard() {
    in_children(
        &test_name(
            module_path!(),
            "a_game_on_a_tv_runs_in_the_modes_of_the_standard",
        ),
        2,
        |dir, stage| {
            let mut rig = composite_rig(dir);
            if stage == 0 {
                rig.boot(None);
                rig.frames(2);
                rig.until(600, "the scan", |r| {
                    !r.shell().snapshot().systems.is_empty()
                });
                rig.finish();
                return;
            }
            rig.boot(Some(game()));
            rig.frames(400);
            assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);
            // 256x224, then 256x240 at frame 300: both fit 240p, so the
            // mode stays and only the placement moves.
            assert_eq!(on_wire(&rig), (TV_525_240P, TvStandard::Ntsc));
            let current = rig.shell().engine().and_then(|e| e.current()).cloned();
            let current = current.expect("a mode");
            assert_eq!(current.chosen.proposal.placement.dest.h, 240);
            let mut status = neptron_video::VideoStatusText::default();
            let shell = rig.shell();
            let status = match shell.engine() {
                Some(engine) => engine.video_status(&mut status).cloned(),
                None => None,
            }
            .expect("a status");
            assert_eq!(status.result, "exact", "60.099 Hz on 60.054 Hz is silent");
            assert_eq!(status.mode, "NTSC 240p 15.73 kHz 60.054 Hz");
            assert!(!status.alert);
            assert_only_tv_modes(&rig);
            rig.finish();
        },
    );
}

/// The global settings file with `text` after the version.
fn write_global(rig: &Rig, text: &str) {
    std::fs::create_dir_all(rig.paths.config()).expect("config");
    std::fs::write(
        rig.paths.config().join("global.toml"),
        format!("schema_version = 1\n\n{text}"),
    )
    .expect("global.toml");
}

/// The texts of the notices of the run.
pub(crate) fn notice_texts(rig: &mut Rig) -> Vec<String> {
    rig.shell()
        .snapshot()
        .notices
        .iter()
        .map(|n| n.text.clone())
        .collect()
}

/// The first boot of an image on a composite TV: the safe default is the
/// wanted configuration, so nothing asks and nothing goes back. A
/// standard from a file boots with no prompt too: a TV output is trusted.
#[test]
#[ignore = "tier 2"]
fn a_tv_first_boot_opens_no_prompt_and_no_reverted_notice() {
    in_child(
        &test_name(
            module_path!(),
            "a_tv_first_boot_opens_no_prompt_and_no_reverted_notice",
        ),
        |dir| {
            let mut rig = composite_rig(dir);
            rig.boot(None);
            for _ in 0..(2 * CONFIRM_WINDOW_FRAMES) {
                rig.frames(1);
                assert_ne!(rig.screen(), "confirm");
            }
            assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);
            assert_eq!(on_wire(&rig), (TV_525_240P, TvStandard::Ntsc));
            let notices = notice_texts(&mut rig);
            assert!(!notices.iter().any(|n| n.contains("undone")), "{notices:?}");
            rig.finish();

            // PAL from a file, as a hand edit gives it.
            write_global(&rig, "[display]\ntv = \"pal\"\n");
            rig.boot(None);
            rig.frames(2);
            assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);
            rig.frames(CONFIRM_WINDOW_FRAMES);
            assert_eq!(on_wire(&rig), (TV_625_288P, TvStandard::Pal));
            let notices = notice_texts(&mut rig);
            assert!(!notices.iter().any(|n| n.contains("undone")), "{notices:?}");
            assert_only_tv_modes(&rig);
            rig.finish();
        },
    );
}

/// A 640x480 source at the NTSC rate: the session takes 480 lines as
/// interlaced.
const SCRIPT_480: &str = "\
neptron-testcore 1
pixel_format rgb565
geometry 640 480 1333
max_size 640 480
timing 59940 48000
";

/// Runs the 480-line game on `standard` in two runs of one boot and
/// returns the mode and the UI rectangle of its last frame.
fn interlaced_game(dir: &Path, stage: u32, standard: &str) -> Option<(Modeline, Rect)> {
    let mut rig = composite_rig(dir);
    if stage == 0 {
        // The 576i picture of a 60 Hz game is the answer 50 Hz on PAL.
        write_global(
            &rig,
            &format!("[display]\ntv = \"{standard}\"\ntv_60hz_games = \"50hz\"\n"),
        );
        rig.boot(None);
        rig.frames(2);
        rig.until(600, "the scan", |r| {
            !r.shell().snapshot().systems.is_empty()
        });
        rig.finish();
        return None;
    }
    std::fs::write(dir.join("script.ntc"), SCRIPT_480).expect("the script");
    rig.boot(Some(game()));
    rig.frames(60);
    assert_only_tv_modes(&rig);
    let found = (
        rig.display.active_mode().expect("a mode"),
        last_ui_dest(&rig),
    );
    rig.finish();
    Some(found)
}

#[test]
#[ignore = "tier 2"]
fn the_ui_on_480i_is_640x480_at_the_top() {
    in_children(
        &test_name(module_path!(), "the_ui_on_480i_is_640x480_at_the_top"),
        2,
        |dir, stage| {
            if let Some((mode, ui)) = interlaced_game(dir, stage, "ntsc") {
                assert_eq!(mode, neptron_types::TV_525_480I);
                assert_eq!(
                    ui,
                    Rect {
                        x: 40,
                        y: 0,
                        w: 640,
                        h: 480
                    }
                );
            }
        },
    );
}

#[test]
#[ignore = "tier 2"]
fn the_ui_on_576i_is_640x480_48_lines_down() {
    in_children(
        &test_name(module_path!(), "the_ui_on_576i_is_640x480_48_lines_down"),
        2,
        |dir, stage| {
            if let Some((mode, ui)) = interlaced_game(dir, stage, "pal") {
                assert_eq!(mode, neptron_types::TV_625_576I);
                assert_eq!(
                    ui,
                    Rect {
                        x: 40,
                        y: 48,
                        w: 640,
                        h: 480
                    }
                );
            }
        },
    );
}

/// Sets the global TV standard as `neptronctl settings set display.tv
/// global <value>` does, and checks that the keep or revert dialog opens
/// over the running game.
fn set_tv_in_game(rig: &mut Rig, value: &str) {
    rig.shell()
        .set_from_protocol(
            "display.tv",
            Level::Global,
            &serde_json::Value::String(value.to_owned()),
        )
        .expect("the change");
    rig.frames(2);
    assert_eq!(rig.screen(), "confirm");
    assert!(!rig.shell().paused(), "the game runs under the dialog");
}

fn fields_missed(rig: &mut Rig) -> u64 {
    rig.shell().stats_now().fields_missed.expect("a game")
}

/// The keep or revert dialog over a running game holds the field rate: no
/// field is missed while it shows, on the old standard or the new one,
/// whether it reverts by itself or is kept. Its canvas is drawn again only
/// when its scene changes, about once a second for the count, not in
/// every frame. The fake display gives the frame loop no cost in time, so
/// this proves the frame order and the work per frame, not the time a
/// frame takes on a Raspberry Pi.
#[test]
#[ignore = "tier 2"]
fn the_keep_or_revert_dialog_over_a_game_misses_no_field() {
    in_children(
        &test_name(
            module_path!(),
            "the_keep_or_revert_dialog_over_a_game_misses_no_field",
        ),
        2,
        |dir, stage| {
            let mut rig = composite_rig(dir);
            if stage == 0 {
                rig.boot(None);
                rig.frames(2);
                rig.until(600, "the scan", |r| {
                    !r.shell().snapshot().systems.is_empty()
                });
                rig.finish();
                return;
            }
            rig.boot(Some(game()));
            rig.frames(120);
            dismiss_notices(&mut rig);
            assert_eq!(fields_missed(&mut rig), 0);

            set_tv_in_game(&mut rig, "pal");
            assert_eq!(on_wire(&rig), (TV_625_288P, TvStandard::Pal));
            let paints = rig.shell().canvas().paints();
            let flips = rig.display.flips().len();
            rig.frames(CONFIRM_WINDOW_FRAMES);
            assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);
            assert_eq!(on_wire(&rig), (TV_525_240P, TvStandard::Ntsc));
            assert_eq!(fields_missed(&mut rig), 0);
            let drawn = rig.shell().canvas().paints() - paints;
            assert!(
                drawn <= 30,
                "{drawn} canvas draws in {CONFIRM_WINDOW_FRAMES} frames"
            );
            let shown = rig.display.flips().len() - flips;
            assert!(
                shown >= CONFIRM_WINDOW_FRAMES as usize - 1,
                "{shown} flips in {CONFIRM_WINDOW_FRAMES} frames"
            );
            dismiss_notices(&mut rig);

            set_tv_in_game(&mut rig, "pal");
            rig.keep();
            assert_eq!(on_wire(&rig), (TV_625_288P, TvStandard::Pal));
            set_tv_in_game(&mut rig, "auto");
            rig.keep();
            assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);
            assert_eq!(on_wire(&rig), (TV_525_240P, TvStandard::Ntsc));
            assert_eq!(rig.shell().config().tv(), "auto");
            rig.frames(60);
            assert_eq!(fields_missed(&mut rig), 0);
            rig.finish();
        },
    );
}

/// The first run of a boot on a PAL TV: the game list in 288p, and the
/// scan that lists the game.
fn pal_menu_first(rig: &mut Rig, global: &str) {
    write_global(rig, &format!("[display]\ntv = \"pal\"\n{global}"));
    rig.boot(None);
    rig.frames(2);
    rig.until(600, "the scan", |r| {
        !r.shell().snapshot().systems.is_empty()
    });
    assert_eq!(on_wire(rig), (TV_625_288P, TvStandard::Pal));
    rig.finish();
}

/// The global settings file as the writer thread left it.
fn global_text(rig: &Rig) -> String {
    std::fs::read_to_string(rig.paths.config().join("global.toml")).unwrap_or_default()
}

/// Runs frames and asserts that no keep prompt opens.
fn no_prompt_for(rig: &mut Rig, frames: u32) {
    for _ in 0..frames {
        rig.frames(1);
        assert_ne!(rig.screen(), "confirm");
    }
}

/// A 50 Hz game: the PAL rate of the NES.
const SCRIPT_50HZ: &str = "\
neptron-testcore 1
pixel_format rgb565
geometry 256 240 1333
max_size 256 240
timing 50007 48000
";

/// The first 60 Hz game on a PAL TV opens the keep prompt over the game in
/// the 60 Hz mode with PAL colour. A Keep stores `60hz`, and the next game
/// starts in it with no prompt. The game list stays in 288p.
#[test]
#[ignore = "tier 2"]
fn a_kept_60_hz_picture_on_pal_is_stored_and_never_asked_again() {
    in_children(
        &test_name(
            module_path!(),
            "a_kept_60_hz_picture_on_pal_is_stored_and_never_asked_again",
        ),
        4,
        |dir, stage| {
            let mut rig = composite_rig(dir);
            match stage {
                0 => pal_menu_first(&mut rig, ""),
                1 => {
                    rig.boot(Some(game()));
                    rig.frames(2);
                    assert_eq!(rig.screen(), "confirm");
                    assert!(matches!(rig.shell().guard().phase(), Phase::Pending(_)));
                    assert_eq!(on_wire(&rig), (TV_525_240P, TvStandard::Pal60));
                    assert_eq!(
                        rig.display.mode_calls().first().map(|c| c.tv_standard),
                        Some(Some(TvStandard::Pal60)),
                        "the first mode of the game is the 60 Hz mode"
                    );
                    rig.keep();
                    assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);
                    assert_eq!(on_wire(&rig), (TV_525_240P, TvStandard::Pal60));
                    let notices = notice_texts(&mut rig);
                    assert!(!notices.iter().any(|n| n.contains("60 Hz")), "{notices:?}");
                    assert_only_tv_modes(&rig);
                    rig.finish();
                    assert!(
                        global_text(&rig).contains("tv_60hz_games = \"60hz\""),
                        "{}",
                        global_text(&rig)
                    );
                }
                2 => {
                    rig.boot(Some(game()));
                    no_prompt_for(&mut rig, 2 * CONFIRM_WINDOW_FRAMES);
                    assert_eq!(on_wire(&rig), (TV_525_240P, TvStandard::Pal60));
                    let shell = rig.shell();
                    let mut status = neptron_video::VideoStatusText::default();
                    let status = shell
                        .engine()
                        .and_then(|e| e.video_status(&mut status).cloned())
                        .expect("a status");
                    assert_eq!(status.mode, "PAL 60 240p 15.73 kHz 60.054 Hz");
                    assert!(!status.alert, "the game runs at its own speed");
                    assert_only_tv_modes(&rig);
                    rig.finish();
                }
                _ => {
                    rig.boot(None);
                    rig.frames(30);
                    assert_eq!(on_wire(&rig), (TV_625_288P, TvStandard::Pal));
                    assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);
                    rig.finish();
                }
            }
        },
    );
}

/// With no answer, the first 60 Hz game goes back to the 288p picture of
/// today, stores `50hz` and says so. The next game starts in 288p with no
/// prompt.
#[test]
#[ignore = "tier 2"]
fn an_unanswered_60_hz_picture_on_pal_goes_back_to_50_hz_for_good() {
    in_children(
        &test_name(
            module_path!(),
            "an_unanswered_60_hz_picture_on_pal_goes_back_to_50_hz_for_good",
        ),
        3,
        |dir, stage| {
            let mut rig = composite_rig(dir);
            match stage {
                0 => pal_menu_first(&mut rig, ""),
                1 => {
                    rig.boot(Some(game()));
                    rig.frames(2);
                    assert_eq!(rig.screen(), "confirm");
                    assert_eq!(on_wire(&rig), (TV_525_240P, TvStandard::Pal60));
                    rig.frames(CONFIRM_WINDOW_FRAMES);
                    assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);
                    assert_eq!(on_wire(&rig), (TV_625_288P, TvStandard::Pal));
                    let notices = notice_texts(&mut rig);
                    assert!(
                        notices
                            .iter()
                            .any(|n| n == neptron::pages::TV_60HZ_NOT_SHOWN),
                        "{notices:?}"
                    );
                    assert!(!notices.iter().any(|n| n.contains("undone")), "{notices:?}");
                    assert_eq!(
                        rig.shell().config().tv_60hz_answer(),
                        Some(neptron_video::SixtyHzGames::Fifty)
                    );
                    assert_only_tv_modes(&rig);
                    rig.finish();
                    assert!(
                        global_text(&rig).contains("tv_60hz_games = \"50hz\""),
                        "{}",
                        global_text(&rig)
                    );
                }
                _ => {
                    rig.boot(Some(game()));
                    no_prompt_for(&mut rig, 2 * CONFIRM_WINDOW_FRAMES);
                    assert_eq!(on_wire(&rig), (TV_625_288P, TvStandard::Pal));
                    let notices = notice_texts(&mut rig);
                    assert!(
                        !notices
                            .iter()
                            .any(|n| n == neptron::pages::TV_60HZ_NOT_SHOWN),
                        "{notices:?}"
                    );
                    rig.finish();
                }
            }
        },
    );
}

/// The answer Revert in the prompt is an answer too: `50hz` and the
/// notice.
#[test]
#[ignore = "tier 2"]
fn a_revert_of_the_60_hz_picture_on_pal_stores_50_hz() {
    in_children(
        &test_name(
            module_path!(),
            "a_revert_of_the_60_hz_picture_on_pal_stores_50_hz",
        ),
        2,
        |dir, stage| {
            let mut rig = composite_rig(dir);
            if stage == 0 {
                pal_menu_first(&mut rig, "");
                return;
            }
            rig.boot(Some(game()));
            rig.frames(2);
            assert_eq!(rig.screen(), "confirm");
            rig.tap(&[Control::A]);
            rig.frames(2);
            assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);
            assert_eq!(on_wire(&rig), (TV_625_288P, TvStandard::Pal));
            let notices = notice_texts(&mut rig);
            assert!(
                notices
                    .iter()
                    .any(|n| n == neptron::pages::TV_60HZ_NOT_SHOWN),
                "{notices:?}"
            );
            rig.finish();
            assert!(global_text(&rig).contains("tv_60hz_games = \"50hz\""));
        },
    );
}

/// A stored `50hz` gives a 60 Hz game the 288p picture of today with no
/// prompt, and a stored `60hz` the 60 Hz picture with no prompt.
#[test]
#[ignore = "tier 2"]
fn a_stored_answer_decides_with_no_prompt() {
    in_children(
        &test_name(module_path!(), "a_stored_answer_decides_with_no_prompt"),
        4,
        |dir, stage| {
            let mut rig = composite_rig(dir);
            let answer = if stage < 2 { "50hz" } else { "60hz" };
            if stage % 2 == 0 {
                pal_menu_first(&mut rig, &format!("tv_60hz_games = \"{answer}\"\n"));
                return;
            }
            rig.boot(Some(game()));
            no_prompt_for(&mut rig, 60);
            let expected = if answer == "50hz" {
                (TV_625_288P, TvStandard::Pal)
            } else {
                (TV_525_240P, TvStandard::Pal60)
            };
            assert_eq!(on_wire(&rig), expected, "{answer}");
            assert_eq!(rig.display.mode_calls().len(), 1, "one mode for the game");
            rig.finish();
        },
    );
}

/// A 50 Hz game on PAL keeps the 288p mode of today, with no prompt, and
/// stores no answer.
#[test]
#[ignore = "tier 2"]
fn a_50_hz_game_on_pal_is_unchanged() {
    in_children_with(
        &test_name(module_path!(), "a_50_hz_game_on_pal_is_unchanged"),
        SCRIPT_50HZ,
        2,
        |dir, stage| {
            let mut rig = composite_rig(dir);
            if stage == 0 {
                pal_menu_first(&mut rig, "");
                return;
            }
            rig.boot(Some(game()));
            no_prompt_for(&mut rig, 120);
            assert_eq!(on_wire(&rig), (TV_625_288P, TvStandard::Pal));
            assert_eq!(rig.shell().config().tv_60hz_answer(), None);
            rig.finish();
            assert!(!global_text(&rig).contains("tv_60hz_games"));
        },
    );
}

/// On NTSC nothing changes: a 50 Hz game stays in 240p NTSC, and a 60 Hz
/// game too, with no prompt.
#[test]
#[ignore = "tier 2"]
fn a_50_hz_game_on_ntsc_is_unchanged() {
    in_children_with(
        &test_name(module_path!(), "a_50_hz_game_on_ntsc_is_unchanged"),
        SCRIPT_50HZ,
        2,
        |dir, stage| {
            let mut rig = composite_rig(dir);
            if stage == 0 {
                rig.boot(None);
                rig.frames(2);
                rig.until(600, "the scan", |r| {
                    !r.shell().snapshot().systems.is_empty()
                });
                rig.finish();
                return;
            }
            rig.boot(Some(game()));
            no_prompt_for(&mut rig, 120);
            assert_eq!(on_wire(&rig), (TV_525_240P, TvStandard::Ntsc));
            rig.finish();
            assert!(!global_text(&rig).contains("tv_60hz_games"));
        },
    );
}

/// The row in the menu: 50 Hz is stored, and a pick of 60 Hz removes the
/// stored answer, so the next 60 Hz game asks again. The menu stays in
/// 288p.
#[test]
#[ignore = "tier 2"]
fn a_pick_of_60_hz_in_the_menu_asks_again_at_the_next_game() {
    in_child(
        &test_name(
            module_path!(),
            "a_pick_of_60_hz_in_the_menu_asks_again_at_the_next_game",
        ),
        |dir| {
            let mut rig = composite_rig(dir);
            write_global(&rig, "[display]\ntv = \"pal\"\ntv_60hz_games = \"50hz\"\n");
            rig.boot(None);
            rig.scanned();
            open_options(&mut rig, "60 Hz games on a PAL TV");
            rig.focus("60 Hz");
            rig.tap(&[Control::A]);
            rig.frames(2);
            assert_ne!(rig.screen(), "confirm", "the menu does not change");
            assert_eq!(on_wire(&rig), (TV_625_288P, TvStandard::Pal));
            assert_eq!(rig.shell().config().tv_60hz_answer(), None);
            rig.focus("60 Hz games on a PAL TV");
            rig.tap(&[Control::A]);
            assert_eq!(rig.screen(), "options");
            rig.focus("50 Hz");
            rig.tap(&[Control::A]);
            rig.frames(2);
            assert_eq!(
                rig.shell().config().tv_60hz_answer(),
                Some(neptron_video::SixtyHzGames::Fifty)
            );
            assert_eq!(on_wire(&rig), (TV_625_288P, TvStandard::Pal));
            rig.finish();
            assert!(global_text(&rig).contains("tv_60hz_games = \"50hz\""));
        },
    );
}
