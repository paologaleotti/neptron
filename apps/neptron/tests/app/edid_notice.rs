//! The notices of the detection of the display show one time per boot: a
//! game launch, a return to the game list and a restart of the launcher
//! detect the display again, and none of them shows a notice of a cause
//! that an earlier run of the boot showed. A new boot shows it again.

use std::path::Path;

use neptron::NextRun;
use neptron_types::Control;

use crate::panel::{PANEL_1080P, sysfs_with_panel};
use crate::rig::{Rig, in_child, in_child_with, test_name};

/// A sysfs tree under `root` with one GPU and a DP connector `DP-3` that
/// reports `edid`: the on-board DP-to-VGA converter of the bench PC.
pub(crate) fn sysfs_with_dp(root: &Path, edid: &[u8]) {
    let drm = root.join("class/drm");
    let card = drm.join("card0/device");
    std::fs::create_dir_all(&card).expect("the card");
    std::fs::write(card.join("uevent"), "DRIVER=fake\n").expect("the uevent");
    let connector = drm.join("card0-DP-3");
    std::fs::create_dir_all(&connector).expect("the connector");
    std::fs::write(connector.join("status"), "connected\n").expect("the status");
    std::fs::write(connector.join("edid"), edid).expect("the EDID");
}

/// A rig under `dir` on `DP-3` with the subconnector `subconnector` and a
/// digital EDID, and `display.monitor = monitor`.
pub(crate) fn dp_rig(dir: &Path, subconnector: &str, monitor: &str) -> Rig {
    let mut rig = Rig::new(dir);
    rig.output = "DP-3".to_owned();
    rig.subconnector = Some(subconnector.to_owned());
    sysfs_with_dp(&rig.paths.sysfs, PANEL_1080P);
    write_monitor(&rig, monitor);
    rig
}

/// Writes `display.monitor = monitor` in the global settings of `rig`.
pub(crate) fn write_monitor(rig: &Rig, monitor: &str) {
    let config = rig.paths.config();
    std::fs::create_dir_all(&config).expect("the config folder");
    std::fs::write(
        config.join("global.toml"),
        format!("schema_version = 1\n\n[display]\nmonitor = \"{monitor}\"\n"),
    )
    .expect("the settings");
}

/// The relaunch of a return to the game list.
pub(crate) fn back_to_the_list() -> NextRun {
    NextRun {
        pads: Vec::new(),
        game: None,
        notice: None,
    }
}

/// The relaunch of a game launch.
pub(crate) fn a_game() -> NextRun {
    NextRun {
        pads: Vec::new(),
        game: Some(neptron::relaunch::GameRef {
            system: "nes".to_owned(),
            path: "nes/Test Game.nes".to_owned(),
        }),
        notice: None,
    }
}

/// The notices of the run whose text holds `part`.
pub(crate) fn notices_with(rig: &mut Rig, part: &str) -> usize {
    rig.shell()
        .snapshot()
        .notices
        .iter()
        .filter(|n| n.text.contains(part))
        .count()
}

/// The new boot of a power cycle: the RAM run folder starts empty.
pub(crate) fn power_cycle(rig: &Rig) {
    // A run folder that is not there yet is already empty.
    let _ = std::fs::remove_dir_all(&rig.paths.run);
}

/// Runs a run with the relaunch `next` for a few frames and gives the
/// count of its notices whose text holds `part`.
fn run_and_count(rig: &mut Rig, next: Option<NextRun>, part: &str) -> usize {
    rig.boot(next);
    rig.frames(4);
    let count = notices_with(rig, part);
    rig.finish();
    count
}

#[test]
#[ignore = "tier 2"]
fn the_notice_of_an_edid_with_no_profile_shows_once_per_boot() {
    in_child(
        &test_name(
            module_path!(),
            "the_notice_of_an_edid_with_no_profile_shows_once_per_boot",
        ),
        |dir| {
            let mut rig = dp_rig(dir, "VGA", "auto");
            let edid = "EDID of DP-3";
            assert_eq!(run_and_count(&mut rig, None, edid), 1, "the first run");
            assert_eq!(
                run_and_count(&mut rig, Some(a_game()), edid),
                0,
                "a game launch"
            );
            assert_eq!(
                run_and_count(&mut rig, Some(back_to_the_list()), edid),
                0,
                "a return to the list"
            );
            assert_eq!(
                run_and_count(&mut rig, None, edid),
                0,
                "a restart of the launcher in the same boot"
            );
            power_cycle(&rig);
            assert_eq!(run_and_count(&mut rig, None, edid), 1, "a new boot");
        },
    );
}

#[test]
#[ignore = "tier 2"]
fn the_notice_of_a_panel_that_does_not_fit_shows_once_per_boot() {
    in_child(
        &test_name(
            module_path!(),
            "the_notice_of_a_panel_that_does_not_fit_shows_once_per_boot",
        ),
        |dir| {
            let mut rig = Rig::new(dir);
            rig.output = "HDMI-A-1".to_owned();
            sysfs_with_panel(&rig.paths.sysfs, PANEL_1080P);
            rig.display = neptron_testkit::FakeDisplay::new(
                rig.clock.clone(),
                neptron_types::GpuCaps {
                    max_width: 1280,
                    max_height: 1024,
                    ..neptron_testkit::preset::CAPS_LOW_CLOCK
                },
            );
            let native = "The panel's native mode 1920x1080";
            rig.boot(None);
            rig.frames(4);
            assert_eq!(notices_with(&mut rig, native), 1, "the first run");
            rig.tap(&[Control::A]);
            assert_eq!(notices_with(&mut rig, native), 0, "dismissed");
            // The pages of the run read the display state again.
            for _ in 0..3 {
                rig.focus("Settings");
                rig.tap(&[Control::A]);
                rig.tap(&[Control::B]);
            }
            assert_eq!(notices_with(&mut rig, native), 0, "the pages");
            rig.finish();
            assert_eq!(
                run_and_count(&mut rig, Some(back_to_the_list()), native),
                0,
                "a return to the list"
            );
            assert_eq!(
                run_and_count(&mut rig, None, native),
                0,
                "a restart of the launcher in the same boot"
            );
            power_cycle(&rig);
            assert_eq!(run_and_count(&mut rig, None, native), 1, "a new boot");
        },
    );
}

/// A boot that ends after the detection, as a game run whose game does
/// not start, records no cause: its notice never reached a run, so the
/// next run of the boot shows it.
#[test]
#[ignore = "tier 2"]
fn a_boot_that_ends_after_the_detection_hides_no_notice() {
    in_child_with(
        &test_name(
            module_path!(),
            "a_boot_that_ends_after_the_detection_hides_no_notice",
        ),
        "neptron-testcore 2\nload refuse\n",
        |dir| {
            let mut rig = Rig::new(dir);
            rig.output = "HDMI-A-1".to_owned();
            sysfs_with_panel(&rig.paths.sysfs, PANEL_1080P);
            rig.display = neptron_testkit::FakeDisplay::new(
                rig.clock.clone(),
                neptron_types::GpuCaps {
                    max_width: 1280,
                    max_height: 1024,
                    ..neptron_testkit::preset::CAPS_LOW_CLOCK
                },
            );
            let ended = rig.try_boot(Some(a_game()));
            assert!(ended.is_some(), "the game run ends at its boot");
            let native = "The panel's native mode 1920x1080";
            assert_eq!(
                run_and_count(&mut rig, Some(back_to_the_list()), native),
                1,
                "the next run"
            );
            assert_eq!(
                run_and_count(&mut rig, Some(back_to_the_list()), native),
                0,
                "a second return to the list"
            );
        },
    );
}

/// A game run shows no notice until its quick menu opens, and it can end
/// with no quick menu: it records no cause, so the game list that follows
/// shows the notice of a cause that is new in the game run.
#[test]
#[ignore = "tier 2"]
fn a_game_run_with_no_quick_menu_hides_no_notice() {
    in_child(
        &test_name(
            module_path!(),
            "a_game_run_with_no_quick_menu_hides_no_notice",
        ),
        |dir| {
            let mut rig = dp_rig(dir, "VGA", "auto");
            let edid = "EDID of DP-3";
            assert_eq!(
                run_and_count(&mut rig, Some(a_game()), edid),
                0,
                "the game run"
            );
            assert_eq!(
                run_and_count(&mut rig, Some(back_to_the_list()), edid),
                1,
                "the game list after it"
            );
            assert_eq!(
                run_and_count(&mut rig, Some(back_to_the_list()), edid),
                0,
                "a second return to the list"
            );
        },
    );
}

/// The notice of a Screen type that is not installed shows once per boot,
/// as the notices of the detection do.
#[test]
#[ignore = "tier 2"]
fn the_notice_of_a_screen_type_that_is_not_installed_shows_once_per_boot() {
    in_child(
        &test_name(
            module_path!(),
            "the_notice_of_a_screen_type_that_is_not_installed_shows_once_per_boot",
        ),
        |dir| {
            let mut rig = Rig::new(dir);
            write_monitor(&rig, "gone");
            let gone = "\"gone\"";
            assert_eq!(run_and_count(&mut rig, None, gone), 1, "the first run");
            assert_eq!(
                run_and_count(&mut rig, Some(back_to_the_list()), gone),
                0,
                "a return to the list"
            );
            assert_eq!(
                run_and_count(&mut rig, None, gone),
                0,
                "a restart of the launcher"
            );
            power_cycle(&rig);
            assert_eq!(run_and_count(&mut rig, None, gone), 1, "a new boot");
        },
    );
}
