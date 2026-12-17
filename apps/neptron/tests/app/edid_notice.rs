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

/// The lines of the log of the run that hold `part`.
pub(crate) fn log_lines_with(rig: &mut Rig, part: &str) -> usize {
    rig.shell()
        .log_lines(400)
        .iter()
        .filter(|l| l.contains(part))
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
            rig.boot(None);
            rig.frames(4);
            let texts: Vec<String> = rig
                .shell()
                .snapshot()
                .notices
                .iter()
                .map(|n| n.text.clone())
                .filter(|t| t.contains(edid))
                .collect();
            assert_eq!(
                texts,
                [
                    "The EDID of DP-3 is not usable and no Screen type is set, so the output is off. Set the Screen type: [display] monitor in neptron.toml."
                ],
                "the first run"
            );
            let reasons = log_lines_with(&mut rig, "display: the EDID of DP-3 gives no profile");
            assert_eq!(reasons, 1, "the log has the reason");
            rig.finish();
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
            rig.boot(None);
            rig.frames(4);
            let texts: Vec<String> = rig
                .shell()
                .snapshot()
                .notices
                .iter()
                .map(|n| n.text.clone())
                .filter(|t| t.contains(gone))
                .collect();
            assert_eq!(
                texts,
                [
                    "The Screen type \"gone\" is not installed, so the 15 kHz safe start is used. Set the Screen type in Settings > Display."
                ],
                "the first run, with no wire"
            );
            rig.finish();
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

/// A chosen Screen type is the authority: an EDID that gives no profile
/// narrows nothing, so no notice shows, in no run of the boot and on no
/// page. The log has the reason once per boot. One process holds one
/// core, so each subconnector has its own test.
#[test]
#[ignore = "tier 2"]
fn a_chosen_screen_type_shows_no_notice_for_an_edid_with_no_profile() {
    in_child(
        &test_name(
            module_path!(),
            "a_chosen_screen_type_shows_no_notice_for_an_edid_with_no_profile",
        ),
        |dir| no_notice_with_a_chosen_screen_type(dir, "VGA", 1),
    );
}

/// [`a_chosen_screen_type_shows_no_notice_for_an_edid_with_no_profile`]
/// on a DP whose subconnector reads `Unknown`: a flat panel by its class,
/// so the EDID gives a profile and no log line.
#[test]
#[ignore = "tier 2"]
fn a_chosen_screen_type_on_an_unknown_subconnector_shows_no_notice() {
    in_child(
        &test_name(
            module_path!(),
            "a_chosen_screen_type_on_an_unknown_subconnector_shows_no_notice",
        ),
        |dir| no_notice_with_a_chosen_screen_type(dir, "Unknown", 0),
    );
}

/// The runs of a boot with `pc_31_120` on `DP-3` with `subconnector` and a
/// digital EDID show no notice; the first run logs `reason_lines` lines of
/// the reason, the later runs none.
fn no_notice_with_a_chosen_screen_type(dir: &Path, subconnector: &str, reason_lines: usize) {
    let mut rig = dp_rig(dir, subconnector, "pc_31_120");
    let what = format!("subconnector {subconnector}");
    rig.boot(None);
    rig.frames(4);
    if rig.shell().guard().pending().is_some() {
        rig.keep();
    }
    rig.frames(4);
    assert_eq!(notices_with(&mut rig, "EDID"), 0, "{what}: the first run");
    assert_eq!(
        log_lines_with(&mut rig, "display: the EDID of DP-3 gives no profile"),
        reason_lines,
        "{what}: the log of the first run"
    );
    if reason_lines > 0 {
        assert_eq!(
            log_lines_with(&mut rig, "the Screen type pc_31_120 is used"),
            1,
            "{what}: the log names the Screen type"
        );
    }
    for _ in 0..3 {
        rig.focus("Settings");
        rig.tap(&[Control::A]);
        rig.tap(&[Control::B]);
    }
    assert_eq!(notices_with(&mut rig, "EDID"), 0, "{what}: the pages");
    rig.finish();
    for (next, step) in [
        (Some(a_game()), "a game"),
        (Some(back_to_the_list()), "a return to the list"),
        (None, "a restart of the launcher"),
    ] {
        let game = next.as_ref().is_some_and(|n| n.game.is_some());
        rig.boot(next);
        rig.frames(4);
        if game {
            rig.open_menu();
        }
        assert_eq!(notices_with(&mut rig, "EDID"), 0, "{what}: {step}");
        assert_eq!(
            log_lines_with(&mut rig, "display: the EDID of DP-3 gives no profile"),
            0,
            "{what}: {step}, the log said it in this boot"
        );
        rig.finish();
    }
}

/// The notice of an EDID depends on the Screen type: a run with a preset
/// writes the log line only, and a later run of the boot with `auto`
/// still shows the notice.
#[test]
#[ignore = "tier 2"]
fn a_change_to_auto_in_the_boot_shows_the_notice() {
    in_child(
        &test_name(
            module_path!(),
            "a_change_to_auto_in_the_boot_shows_the_notice",
        ),
        |dir| {
            let mut rig = dp_rig(dir, "VGA", "pc_31_120");
            assert_eq!(
                run_and_count(&mut rig, None, "EDID of DP-3"),
                0,
                "the preset"
            );
            write_monitor(&rig, "auto");
            assert_eq!(
                run_and_count(&mut rig, Some(back_to_the_list()), "EDID of DP-3"),
                1,
                "auto in the same boot"
            );
            assert_eq!(
                run_and_count(&mut rig, Some(back_to_the_list()), "EDID of DP-3"),
                0,
                "auto again"
            );
        },
    );
}

/// Row 31 of the decision table: a DP that reads `unknown` is a converter
/// path, so its digital EDID gives no profile. With `auto` the output is
/// off, with one notice in the boot.
#[test]
#[ignore = "tier 2"]
fn a_dp_that_reads_unknown_with_a_digital_edid_gives_no_signal() {
    in_child(
        &test_name(
            module_path!(),
            "a_dp_that_reads_unknown_with_a_digital_edid_gives_no_signal",
        ),
        |dir| {
            let mut rig = Rig::new(dir);
            rig.output = "DP-3".to_owned();
            sysfs_with_dp(&rig.paths.sysfs, PANEL_1080P);
            std::fs::write(
                rig.paths.sysfs.join("class/drm/card0-DP-3/status"),
                "unknown\n",
            )
            .expect("the status");
            write_monitor(&rig, "auto");
            rig.boot(None);
            rig.frames(4);
            assert!(
                rig.shell().guard().active().monitor.gives_no_signal(),
                "{:?}",
                rig.shell().guard().active().monitor.profile().id
            );
            assert!(rig.shell().guard().pending().is_none(), "no prompt");
            assert_eq!(notices_with(&mut rig, "EDID of DP-3"), 1, "the first run");
            rig.finish();
            assert_eq!(
                run_and_count(&mut rig, Some(back_to_the_list()), "EDID of DP-3"),
                0,
                "a return to the list"
            );
        },
    );
}
