//! The UI crawler: it walks every menu path with the D-pad, accept and
//! back only, and reads the UI tree of the control protocol. It fails on a
//! dead end, on clipped text of any row, on a row outside the
//! overscan-safe area, on a schema setting it could not reach, and on a
//! setting row whose disabled state does not follow the schema's
//! `applies_to` for the display of the run. A TV setting must show on a
//! TV and nowhere else.
//!
//! It also checks the row rule of the menus: a row that opens a screen has
//! the kind `page` (the arrow), an enabled `page` row opens a screen, and
//! back from a screen gives the focus back to the row that opened it. The
//! control protocol does not carry the kind of a row, so the crawler reads
//! it from the tree of the frame.

use std::collections::BTreeSet;

use neptron::NextRun;
use neptron::pages::{
    FORMAT_SHARE_LABEL, NOT_USED_ON_A_PANEL, NOT_USED_ON_A_TV, REBOOT_LABEL, RESCAN_LABEL,
    SHUT_DOWN_LABEL,
};
use neptron_settings::{DisplayClass, Schema};
use neptron_types::Control;
use neptron_ui::{Form, RowKind, Size};

use crate::panel::{PANEL_1080P, sysfs_with_panel};
use crate::rig::{Rig, in_child, test_name};

/// Screens the crawler records and does not enter further: a game list
/// (accept launches), the options of a row (accept changes the value),
/// the grid pattern, the quick menu's keep prompt, and the question of a
/// row, whose second button does the action.
const LEAVES: [&str; 5] = [
    "games",
    "options",
    "pattern/grid",
    "quick-menu/keep",
    "confirm-action",
];

/// Rows the crawler never accepts: they end the menu or the run, or, for
/// the rescan row, open a notice when the scan ends, which takes the next
/// press of the crawl. `rescan.rs` presses that row. `Restart` and `Shut
/// down` open a confirm question that is no screen of the stack, and a
/// confirm ends the run; `system.rs` presses them, and the row that asks
/// for the format of the share partition.
const NEVER_ACCEPT: [&str; 6] = [
    "Resume",
    "Quit game",
    RESCAN_LABEL,
    REBOOT_LABEL,
    SHUT_DOWN_LABEL,
    FORMAT_SHARE_LABEL,
];

/// Rows the crawler never accepts: [`NEVER_ACCEPT`], and the rows of the
/// save states, which write a state or load one and close the menu.
/// `states.rs` presses them.
fn never_accept(label: &str) -> bool {
    NEVER_ACCEPT.contains(&label)
        || label == neptron::state_pages::UNDO_LOAD_LABEL
        || label
            .strip_prefix("Slot ")
            .is_some_and(|n| n.parse::<u8>().is_ok())
}

/// Action rows that open a screen with no arrow: the guided mapping and
/// the test of a controller, and the questions of the resets of a game.
/// The row of a control of a controller and of an action of a game opens
/// [`CHANGE_SCREEN`]. The crawl taps from a device that is not the
/// tested pad, so its back leaves the test as a keyboard does.
const OPENS_A_DIALOG: [&str; 5] = [
    neptron::pad_page::MAP_BUTTONS_LABEL,
    neptron::pad_page::TEST_LABEL,
    neptron::game_controls::RESET_GAME_LABEL,
    "Reset Test System",
    neptron::game_controls::RESET_ALL_LABEL,
];

/// The change of one button of a controller, which reads the pad and shows
/// no list.
const CHANGE_SCREEN: &str = "pad-mapping/change";

/// The trial of a new map of a controller. Its time gives the old map
/// back, so it opens on `Keep`, and back leaves it at once.
const TRIAL_SCREEN: &str = "pad-mapping/trial";

/// The deepest path from home or the quick menu.
const DEPTH_MAX: usize = 4;

struct Found {
    /// The class of the display of the rig.
    class: DisplayClass,
    screens: BTreeSet<String>,
    labels: BTreeSet<String>,
    /// The labels of the setting rows shown as disabled.
    disabled: BTreeSet<String>,
    /// The forms of the canvas the crawl saw.
    forms: BTreeSet<String>,
}

#[test]
#[ignore = "tier 2"]
fn every_screen_and_every_setting_is_reachable() {
    let name = test_name(
        module_path!(),
        "every_screen_and_every_setting_is_reachable",
    );
    in_child(&name, |dir| {
        // The 15 kHz safe start: a CRT.
        let found = crawl_all(Rig::new(dir), DisplayClass::Crt);
        assert_eq!(found.disabled, BTreeSet::new());
        assert_eq!(found.forms, [format!("{:?}", Form::Landscape)].into());
    });
}

#[test]
#[ignore = "tier 2"]
fn on_a_flat_panel_the_rows_it_ignores_are_disabled() {
    let name = test_name(
        module_path!(),
        "on_a_flat_panel_the_rows_it_ignores_are_disabled",
    );
    in_child(&name, |dir| {
        let mut rig = Rig::new(dir);
        sysfs_with_panel(&rig.paths.sysfs, PANEL_1080P);
        rig.output = "HDMI-A-1".to_owned();
        let found = crawl_all(rig, DisplayClass::FlatPanel);
        let expected: BTreeSet<String> =
            ["Refresh rate", "Flicker filter"].map(str::to_owned).into();
        assert_eq!(found.disabled, expected, "the picture mode applies");
    });
}

#[test]
#[ignore = "tier 2"]
fn on_a_tv_the_tv_rows_show_and_the_monitor_and_refresh_rows_are_disabled() {
    let name = test_name(
        module_path!(),
        "on_a_tv_the_tv_rows_show_and_the_monitor_and_refresh_rows_are_disabled",
    );
    in_child(&name, |dir| {
        let found = crawl_all(crate::tv::composite_rig(dir), DisplayClass::Tv);
        let expected: BTreeSet<String> = ["Screen type", "Refresh rate"].map(str::to_owned).into();
        assert_eq!(found.disabled, expected);
    });
}

/// Writes the screen orientation `degrees` to the global settings of
/// `rig`.
pub(crate) fn set_orientation(rig: &Rig, degrees: &str) {
    let config = rig.paths.config();
    std::fs::create_dir_all(&config).expect("the config folder");
    std::fs::write(
        config.join("global.toml"),
        format!("schema_version = 1\n\n[display]\norientation = \"{degrees}\"\n"),
    )
    .expect("the settings");
}

#[test]
#[ignore = "tier 2"]
fn on_a_turned_crt_every_screen_and_every_setting_is_reachable_in_portrait() {
    let name = test_name(
        module_path!(),
        "on_a_turned_crt_every_screen_and_every_setting_is_reachable_in_portrait",
    );
    in_child(&name, |dir| {
        let rig = Rig::new(dir);
        set_orientation(&rig, "90");
        let found = crawl_all(rig, DisplayClass::Crt);
        assert_eq!(found.disabled, BTreeSet::new());
        assert_eq!(found.forms, [format!("{:?}", Form::Portrait)].into());
    });
}

#[test]
#[ignore = "tier 2"]
fn on_a_turned_flat_panel_every_screen_and_every_setting_is_reachable_in_portrait() {
    let name = test_name(
        module_path!(),
        "on_a_turned_flat_panel_every_screen_and_every_setting_is_reachable_in_portrait",
    );
    in_child(&name, |dir| {
        let mut rig = Rig::new(dir);
        sysfs_with_panel(&rig.paths.sysfs, PANEL_1080P);
        rig.output = "HDMI-A-1".to_owned();
        set_orientation(&rig, "270");
        let found = crawl_all(rig, DisplayClass::FlatPanel);
        let expected: BTreeSet<String> =
            ["Refresh rate", "Flicker filter"].map(str::to_owned).into();
        assert_eq!(found.disabled, expected);
        assert_eq!(found.forms, [format!("{:?}", Form::Portrait)].into());
    });
}

/// The crawl never accepts an entry of an option list, so it lists the
/// Output entries of a Pi 4 and changes nothing. The test then opens the
/// question of one entry and leaves it on `Cancel`: back does nothing
/// there.
#[test]
#[ignore = "tier 2"]
fn on_a_pi_4_the_output_entries_and_their_question_are_found_and_never_accepted() {
    let name = test_name(
        module_path!(),
        "on_a_pi_4_the_output_entries_and_their_question_are_found_and_never_accepted",
    );
    in_child(&name, |dir| {
        let mut rig = Rig::new(dir);
        rig.machine = Some(neptron_library::MachineClass::Pi4);
        rig.output = "HDMI-A-1".to_owned();
        std::fs::create_dir_all(&rig.paths.boot).expect("boot");
        std::fs::write(rig.paths.boot.join(neptron::pi_output::FIRMWARE_CONFIG), "")
            .expect("config.txt");
        rig.boot(None);
        rig.frames(2);
        rig.until(600, "the scan", |r| {
            !r.shell().snapshot().systems.is_empty()
        });
        let mut found = Found {
            class: DisplayClass::Crt,
            screens: BTreeSet::new(),
            labels: BTreeSet::new(),
            disabled: BTreeSet::new(),
            forms: BTreeSet::new(),
        };
        // The frames of the crawl panic when the run ends.
        crawl(&mut rig, &mut found, 0);
        assert_eq!(rig.screen(), "home", "the crawl ends at home");
        rig.focus("Settings");
        rig.tap(&[Control::A]);
        rig.focus("Display");
        rig.tap(&[Control::A]);
        // The entries come from the row that the app built, so a renamed
        // entry is checked as it shows.
        let entries: Vec<String> = rig
            .shell()
            .snapshot()
            .settings
            .rows
            .iter()
            .find(|r| r.label == "Video output")
            .and_then(|r| match &r.value {
                neptron_ui::snapshot::SettingValue::Choice { options, .. } => {
                    Some(options.iter().map(|o| o.label.clone()).collect())
                }
                _ => None,
            })
            .expect("the Video output row");
        assert_eq!(
            entries.len(),
            11,
            "the four outputs and the seven board entries of a Pi 4: {entries:?}"
        );
        for label in std::iter::once("Video output").chain(entries.iter().map(String::as_str)) {
            assert!(
                found.labels.contains(label),
                "the row {label} is on no screen: {:?}",
                found.labels
            );
        }
        rig.focus("Video output");
        rig.tap(&[Control::A]);
        assert_eq!(rig.screen(), "options");
        rig.focus("Composite-1");
        rig.tap(&[Control::A]);
        assert_eq!(rig.screen(), "confirm-action");
        assert_eq!(rig.focused().as_deref(), Some("Cancel"));
        leave(&mut rig);
        assert_eq!(rig.screen(), "options");
        rig.frames(60);
        rig.finish();
        assert!(
            !rig.paths
                .boot
                .join(neptron::pi_output::OUTPUT_FILE)
                .exists()
        );
    });
}

/// With a board in `[video]` on a Pi 4, the crawl finds the Interlace
/// row under the Video output row, and a pick of Off writes only its line
/// with no restart.
#[test]
#[ignore = "tier 2"]
fn on_a_pi_4_with_a_board_the_interlace_row_is_found_and_writes_its_line() {
    let name = test_name(
        module_path!(),
        "on_a_pi_4_with_a_board_the_interlace_row_is_found_and_writes_its_line",
    );
    in_child(&name, |dir| {
        let mut rig = Rig::new(dir);
        rig.machine = Some(neptron_library::MachineClass::Pi4);
        rig.output = "HDMI-A-1".to_owned();
        std::fs::create_dir_all(&rig.paths.boot).expect("boot");
        std::fs::write(rig.paths.boot.join(neptron::pi_output::FIRMWARE_CONFIG), "")
            .expect("config.txt");
        let file = "[video]\noutput = \"vga666\"\nmonitor = \"15khz\"\n";
        std::fs::write(rig.paths.boot_file(), file).expect("neptron.toml");
        // The include of the board is in place, so the start restarts
        // nothing.
        let board = neptron::video_output::VideoChoice::Board {
            board: neptron::video_output::Board::Vga666,
            monitor: Some(neptron::video_output::MonitorAnswer::Khz15),
        };
        let facts =
            neptron::video_output::MachineFacts::new(neptron::video_output::Model::Pi4, Vec::new());
        let include = neptron::video_output::validate(&board, &facts)
            .expect("valid")
            .include
            .expect("a Pi");
        std::fs::write(
            rig.paths.boot.join(neptron::boot_write::INCLUDE_FILE),
            include.text,
        )
        .expect("the include");
        rig.boot(None);
        rig.frames(2);
        rig.until(600, "the scan", |r| {
            !r.shell().snapshot().systems.is_empty()
        });
        // A start with a board shows its notices before home.
        crate::tv::dismiss_notices(&mut rig);
        let mut found = Found {
            class: DisplayClass::Crt,
            screens: BTreeSet::new(),
            labels: BTreeSet::new(),
            disabled: BTreeSet::new(),
            forms: BTreeSet::new(),
        };
        crawl(&mut rig, &mut found, 0);
        assert!(found.labels.contains("Interlace"), "{:?}", found.labels);
        rig.focus("Settings");
        rig.tap(&[Control::A]);
        rig.focus("Display");
        rig.tap(&[Control::A]);
        let labels: Vec<String> = rig
            .shell()
            .snapshot()
            .settings
            .rows
            .iter()
            .map(|r| r.label.clone())
            .collect();
        assert_eq!(labels[..2], ["Video output", "Interlace"]);
        rig.focus("Interlace");
        rig.tap(&[Control::A]);
        assert_eq!(rig.screen(), "options");
        rig.focus("Off");
        rig.tap(&[Control::A]);
        rig.until(600, "the write", |r| {
            std::fs::read_to_string(r.paths.boot_file())
                .is_ok_and(|t| t.contains("interlace = false"))
        });
        rig.frames(10);
        assert_eq!(
            std::fs::read_to_string(rig.paths.boot_file()).expect("neptron.toml"),
            format!("{file}interlace = false\n")
        );
        rig.finish();
    });
}

#[test]
#[ignore = "tier 2"]
fn with_a_format_offer_the_row_is_found_and_never_accepted() {
    let name = test_name(
        module_path!(),
        "with_a_format_offer_the_row_is_found_and_never_accepted",
    );
    in_child(&name, |dir| {
        let mut rig = Rig::new(dir);
        crate::system::storage_status(&rig, crate::system::OFFER);
        rig.boot(None);
        rig.frames(2);
        for _ in 0..8 {
            if rig.screen() != "notice" {
                break;
            }
            rig.tap(&[Control::A]);
        }
        rig.until(600, "the scan", |r| {
            !r.shell().snapshot().systems.is_empty()
        });
        let mut found = Found {
            class: DisplayClass::Crt,
            screens: BTreeSet::new(),
            labels: BTreeSet::new(),
            disabled: BTreeSet::new(),
            forms: BTreeSet::new(),
        };
        // The frames of the crawl panic when the run ends.
        crawl(&mut rig, &mut found, 0);
        rig.finish();
        assert!(
            found.labels.contains(FORMAT_SHARE_LABEL),
            "the format row is on no screen: {:?}",
            found.labels
        );
        assert!(!rig.paths.share_format_request().exists());
    });
}

#[test]
#[ignore = "tier 2"]
fn every_row_of_the_core_option_pages_is_reachable() {
    let name = test_name(
        module_path!(),
        "every_row_of_the_core_option_pages_is_reachable",
    );
    crate::rig::in_child_with(&name, crate::core_options::SCRIPT, |dir| {
        let mut rig = crate::core_options::opt_rig(dir, neptron_library::MachineClass::Pc);
        rig.boot(None);
        rig.scanned();
        let mut found = Found {
            class: DisplayClass::Crt,
            screens: BTreeSet::new(),
            labels: BTreeSet::new(),
            disabled: BTreeSet::new(),
            forms: BTreeSet::new(),
        };
        crawl(&mut rig, &mut found, 0);
        rig.finish();
        let rows = [
            "Test Options",
            "Controller type",
            "Level",
            "Restart option",
            "Gone option",
        ];
        for label in rows {
            assert!(
                found.labels.contains(label),
                "{label} in the Settings: {:?}",
                found.labels
            );
        }

        let mut found = Found {
            class: DisplayClass::Crt,
            screens: BTreeSet::new(),
            labels: BTreeSet::new(),
            disabled: BTreeSet::new(),
            forms: BTreeSet::new(),
        };
        rig.boot(Some(crate::core_options::quest()));
        rig.frames(30);
        rig.open_menu();
        rig.frames(1);
        crate::tv::dismiss_notices(&mut rig);
        crawl(&mut rig, &mut found, 0);
        rig.finish();
        for label in [
            neptron::core_pages::GAME_OPTIONS_LABEL,
            "Level",
            "Restart option",
            "Gone option",
            "Three",
        ] {
            assert!(
                found.labels.contains(label),
                "{label} in the game: {:?}",
                found.labels
            );
        }
    });
}

#[test]
#[ignore = "tier 2"]
fn the_internal_resolution_row_is_reachable_on_both_pages() {
    let name = test_name(
        module_path!(),
        "the_internal_resolution_row_is_reachable_on_both_pages",
    );
    crate::rig::in_child_with(&name, crate::internal_resolution::SCRIPT, |dir| {
        let mut rig =
            crate::internal_resolution::res_rig(dir, neptron_library::MachineClass::Pc, true);
        let empty = |class| Found {
            class,
            screens: BTreeSet::new(),
            labels: BTreeSet::new(),
            disabled: BTreeSet::new(),
            forms: BTreeSet::new(),
        };
        rig.boot(None);
        rig.scanned();
        let mut found = empty(DisplayClass::FlatPanel);
        crawl(&mut rig, &mut found, 0);
        rig.finish();
        for label in ["Test 3D", neptron::core_pages::RESOLUTION_LABEL, "2x"] {
            assert!(
                found.labels.contains(label),
                "{label} in the Settings: {:?}",
                found.labels
            );
        }

        let mut found = empty(DisplayClass::FlatPanel);
        rig.boot(Some(crate::internal_resolution::racer()));
        rig.frames(30);
        rig.open_menu();
        rig.frames(1);
        crate::tv::dismiss_notices(&mut rig);
        crawl(&mut rig, &mut found, 0);
        rig.finish();
        for label in [
            neptron::core_pages::GAME_OPTIONS_LABEL,
            neptron::core_pages::RESOLUTION_LABEL,
            "Native",
            "4x",
        ] {
            assert!(
                found.labels.contains(label),
                "{label} in the game: {:?}",
                found.labels
            );
        }
    });
}

/// The questions of a mapping need the input of its pad, so the crawl does
/// not reach them. Each screen of the mapping passes the checks of the
/// crawl and gives the focus back to the row that opened it.
#[test]
#[ignore = "tier 2"]
fn every_screen_of_a_mapping_is_whole_and_left() {
    let name = test_name(
        module_path!(),
        "every_screen_of_a_mapping_is_whole_and_left",
    );
    in_child(&name, |dir| {
        let mut rig = Rig::new(dir);
        rig.boot(None);
        let one = rig.plug(crate::players::pad(1));
        rig.frames(2);
        crate::remapping::open_pad_page(&mut rig, "Player 1");
        let mut found = Found {
            class: DisplayClass::Crt,
            screens: BTreeSet::new(),
            labels: BTreeSet::new(),
            disabled: BTreeSet::new(),
            forms: BTreeSet::new(),
        };
        for (screen, reach) in crate::remapping::SCREENS {
            reach(&mut rig, one);
            assert_eq!(record(&mut rig, &mut found), screen);
            leave(&mut rig);
            rig.frames(2);
            assert_eq!(rig.screen(), "page", "back from {screen}");
        }
        rig.finish();
    });
}

/// Boots `rig` into the list and into a game, crawls both, and checks that
/// every screen and every setting was reached.
fn crawl_all(mut rig: Rig, class: DisplayClass) -> Found {
    // A pad, so the page of a controller and its guided mapping are on
    // the path.
    rig.plug(crate::players::pad(1));
    rig.boot(None);
    rig.frames(2);
    rig.until(600, "the scan", |r| {
        !r.shell().snapshot().systems.is_empty()
    });
    let mut found = Found {
        class,
        screens: BTreeSet::new(),
        labels: BTreeSet::new(),
        disabled: BTreeSet::new(),
        forms: BTreeSet::new(),
    };
    crawl(&mut rig, &mut found, 0);
    rig.finish();

    let game = neptron::relaunch::GameRef {
        system: "nes".to_owned(),
        path: "nes/Test Game.nes".to_owned(),
    };
    rig.boot(Some(NextRun {
        pads: Vec::new(),
        game: Some(game),
        notice: None,
    }));
    rig.frames(30);
    rig.open_menu();
    rig.frames(1);
    // A horizontal game across a turned 15 kHz screen shows interlaced,
    // and its one-time notice waits for the menu.
    crate::tv::dismiss_notices(&mut rig);
    assert_eq!(rig.screen(), "quick-menu");
    crawl(&mut rig, &mut found, 0);
    // The Internal resolution row is on the page of a system whose core
    // offers a scale above 1 on the machine class of the run.
    let machine = rig.shell().machine();
    let has_resolution =
        neptron::core_pages::settable_systems(rig.shell().library().catalog(), machine)
            .iter()
            .any(|(_, _, core)| neptron::core_pages::resolution_scales(core, machine).is_some());
    rig.finish();

    for screen in [
        "home",
        "games",
        "settings",
        "display",
        "audio",
        "input",
        "library",
        "network",
        "system",
        neptron_ui::screens::ADVANCED_SCREEN,
        "options",
        "pattern/grid",
        "quick-menu",
        "quick-menu/video",
        "pad-mapping",
        "pad-mapping/kind",
        CHANGE_SCREEN,
        neptron_ui::screens::PAD_TEST_SCREEN,
    ] {
        assert!(
            found.screens.contains(screen),
            "{screen} not reached: {:?}",
            found.screens
        );
    }
    // A flat panel has the picture position row disabled.
    if class != DisplayClass::FlatPanel {
        assert!(
            found.screens.contains(neptron_ui::screens::POSITION_SCREEN),
            "the picture position not reached: {:?}",
            found.screens
        );
    }
    for label in [
        RESCAN_LABEL,
        REBOOT_LABEL,
        SHUT_DOWN_LABEL,
        neptron::pages::BIOS_FILES_LABEL,
        neptron::pages::ADVANCED_LABEL,
        neptron::pages::POSITION_LABEL,
    ] {
        assert!(
            found.labels.contains(label),
            "the row {label} is on no screen"
        );
    }
    for entry in Schema::builtin().entries() {
        let shown = if entry.key == neptron_settings::DISPLAY_INTERNAL_RESOLUTION {
            entry.shown(class) && has_resolution
        } else if entry.key == neptron_settings::DISPLAY_INTERLACE {
            // The row shows only while a board is the video output.
            false
        } else {
            entry.shown(class)
        };
        assert_eq!(
            found.labels.contains(entry.label),
            shown,
            "the setting {} ({}) is on a screen only where it shows",
            entry.key,
            entry.label
        );
    }
    found
}

/// The kind of the focused row, from the tree of the last frame.
fn focused_kind(rig: &mut Rig) -> Option<RowKind> {
    rig.shell().ui().tree.focused().and_then(|r| r.kind)
}

/// Records the screen on show, then enters each of its rows and comes back
/// with back. The rows that scroll into view are recorded as the focus
/// moves down.
fn crawl(rig: &mut Rig, found: &mut Found, depth: usize) {
    let screen = record(rig, found);
    if depth == DEPTH_MAX || LEAVES.contains(&screen.as_str()) {
        return;
    }
    let mut visited = BTreeSet::new();
    for _ in 0..32 {
        let Some(focused) = rig.focused() else {
            return;
        };
        if !visited.insert(focused.clone()) {
            return;
        }
        if !never_accept(&focused) {
            let kind = focused_kind(rig);
            rig.tap(&[Control::A]);
            let entered = rig.screen();
            if entered != screen {
                if !OPENS_A_DIALOG.contains(&focused.as_str()) && entered != CHANGE_SCREEN {
                    assert_eq!(
                        kind,
                        Some(RowKind::Page),
                        "{screen}: the row {focused:?} opens {entered} but has no arrow"
                    );
                }
                crawl(rig, found, depth + 1);
                leave(rig);
                assert_eq!(
                    rig.screen(),
                    screen,
                    "back from {entered} did not return to {screen}: a dead end"
                );
                assert_eq!(
                    rig.focused().as_deref(),
                    Some(focused.as_str()),
                    "back from {entered} did not give the focus back to its row"
                );
            } else {
                assert_ne!(
                    kind,
                    Some(RowKind::Page),
                    "{screen}: the row {focused:?} has an arrow and opens nothing"
                );
            }
        }
        rig.tap(&[Control::Down]);
        record(rig, found);
    }
}

/// The buttons of the dialog on show, left to right, from the tree of the
/// last frame. Empty when no dialog shows.
fn dialog_buttons(rig: &mut Rig) -> Vec<String> {
    rig.shell()
        .ui()
        .tree
        .rows()
        .filter(|r| r.widget == neptron_ui::WidgetKind::Button)
        .map(|r| r.label.to_owned())
        .collect()
}

/// Leaves the screen on show. A dialog with two buttons or more ignores
/// back, so the crawl leaves it with accept on its first button, the safe
/// choice, which has the focus; any other screen is left with back.
fn leave(rig: &mut Rig) {
    let buttons = dialog_buttons(rig);
    let screen = rig.screen();
    if buttons.len() < 2 || screen == TRIAL_SCREEN {
        rig.tap(&[Control::B]);
        return;
    }
    rig.tap(&[Control::B]);
    assert_eq!(rig.screen(), screen, "back left the dialog {screen}");
    assert_eq!(
        rig.focused().as_deref(),
        buttons.first().map(String::as_str),
        "{screen}: the focus is on the safe choice"
    );
    rig.tap(&[Control::A]);
}

/// Records the screen on show and its visible rows, and checks each row:
/// inside the safe area of the canvas of the tree, not clipped, and
/// disabled exactly where its setting does not apply. Returns the screen.
fn record(rig: &mut Rig, found: &mut Found) -> String {
    let tree = rig.tree();
    let canvas = tree.canvas.expect("the tree names its canvas");
    let form = Size::new(canvas.width, canvas.height)
        .map(Size::form)
        .expect("the canvas has the size of a form");
    found.forms.insert(format!("{form:?}"));
    let safe = form.safe_area();
    let screen = tree.screen.clone();
    found.screens.insert(screen.clone());
    let buttons = dialog_buttons(rig);
    if screen == TRIAL_SCREEN {
        assert_eq!(tree.focused.as_deref(), Some("Keep"));
    } else if let Some(safe) = buttons.first() {
        assert_eq!(
            tree.focused.as_deref(),
            Some(safe.as_str()),
            "{screen}: a dialog opens with the focus on its first button, the safe choice"
        );
    }
    for row in &tree.rows {
        found.labels.insert(row.label.clone());
        let b = row.bounds;
        let inside = b.x >= safe.x
            && b.y >= safe.y
            && b.x + b.w as i32 <= safe.x + safe.w as i32
            && b.y + b.h as i32 <= safe.y + safe.h as i32;
        assert!(
            inside,
            "{screen} ({form:?}): the row {:?} is outside the safe area",
            row.label
        );
        assert!(
            !row.clipped,
            "{screen} ({form:?}): the row {:?} is clipped: {row:?}",
            row.label
        );
        let schema = Schema::builtin();
        if let Some(entry) = row.setting.as_deref().and_then(|key| schema.get(key)) {
            let disabled =
                [Some(NOT_USED_ON_A_PANEL), Some(NOT_USED_ON_A_TV)].contains(&row.value.as_deref());
            assert_eq!(
                disabled,
                !entry.applies_to.applies(found.class),
                "{screen}: the row {:?} does not follow applies_to: {row:?}",
                row.label
            );
            if disabled {
                found.disabled.insert(row.label.clone());
            }
        }
    }
    screen
}

#[test]
#[ignore = "tier 2"]
fn the_controls_page_of_a_game_and_each_layout_are_reachable() {
    use crate::controls::{SCRIPT, fight, fight_rig, stick8};
    use neptron::controls_page::{CONTROLS_LABEL, LAYOUT_LABEL, NONE_OPTION};
    let name = test_name(
        module_path!(),
        "the_controls_page_of_a_game_and_each_layout_are_reachable",
    );
    crate::rig::in_child_with(&name, SCRIPT, |dir| {
        let mut rig = fight_rig(dir, "neogeo", "fbneo");
        rig.plug(stick8());
        // An action with no button, and something to reset at each level.
        for (file, letters) in [
            ("games/neogeo/Fight.toml", "l = \"\""),
            ("systems/neogeo.toml", "a = \"b\""),
            ("global.toml", "x = \"y\""),
        ] {
            let text = format!("schema_version = 1\n\n[controls.letters]\n{letters}\n");
            crate::controls::write(&rig, file, &text);
        }
        rig.boot(Some(fight("neogeo")));
        rig.frames(30);
        rig.open_menu();
        rig.frames(1);
        crate::tv::dismiss_notices(&mut rig);
        let mut found = Found {
            class: DisplayClass::Crt,
            screens: BTreeSet::new(),
            labels: BTreeSet::new(),
            disabled: BTreeSet::new(),
            forms: BTreeSet::new(),
        };
        crawl(&mut rig, &mut found, 0);
        rig.finish();
        for label in [
            CONTROLS_LABEL,
            LAYOUT_LABEL,
            "A B C D in a row",
            "Box: A C over B D",
            NONE_OPTION,
            "Strong Punch",
            "Start",
            "Right",
            neptron::game_controls::RESET_GAME_LABEL,
            "Reset Test System",
            neptron::game_controls::RESET_ALL_LABEL,
        ] {
            assert!(found.labels.contains(label), "{label}: {:?}", found.labels);
        }
        for screen in ["pad-test", CHANGE_SCREEN, "confirm-action"] {
            assert!(found.screens.contains(screen), "{:?}", found.screens);
        }
    });
}
