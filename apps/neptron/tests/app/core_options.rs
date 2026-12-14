//! The core options through the frontend (`docs/spec/core-options.md`):
//! the defaults of each machine class, the user values of the game and the
//! system, the Game options page with a live change and a restart, an
//! owned key in a user file, and an option that the core no longer has.

use neptron::NextRun;
use neptron::Outcome;
use neptron::core_pages::{GAME_OPTIONS_LABEL, NOT_USED_BY_GAME, RESTART_TITLE};
use neptron::relaunch::GameRef;
use neptron_library::{Catalog, MachineClass, Source};
use neptron_types::Control;
use neptron_ui::snapshot::{Level, MenuItem};

use crate::rig::{Rig, core_path, in_child_with, in_children_with, test_name};

/// The test core declares its options with the version 2 call, keeps 16
/// bytes of save RAM and writes one of them at frame 1.
pub(crate) const SCRIPT: &str =
    "neptron-testcore 8\nsave_ram 16\noptions_v2\nat 1 sram_write 0 42\n";

const SYSTEM: &str = "format = 1\nfolder = \"testopt\"\naliases = []\nname = \"Test Options\"\nextensions = [\"ntc\"]\n";

/// The core file: the mode is owned, the level and the restart option are
/// shown with a default for the Pi 4, and `neptron_testcore_gone` is an
/// option that the test core does not declare, as a key that a new core
/// version removed.
const CORE: &str = r#"format = 1
id = "testopt"
name = "Test Options Core"
library = "testopt_libretro.so"
systems = ["testopt"]
licence = "MIT"
pad_device = { id = 261, name = "Test DualShock" }

[options]
neptron_testcore_mode = "gamma"
neptron_testcore_level = "1"
neptron_testcore_restart = "off"
neptron_testcore_gone = "a"

[machine.pi4]
neptron_testcore_level = "2"

[[option]]
key = "neptron_testcore_mode"
class = "owned"
rule = "fixed"

[[option]]
key = "neptron_testcore_level"
class = "shown"
label = "Level"
help = "The level of the test core."
apply = "live"
values = [
  { value = "1", label = "One" },
  { value = "2", label = "Two" },
  { value = "3", label = "Three", help = "The core hides the restart option." },
]

[[option]]
key = "neptron_testcore_restart"
class = "shown"
label = "Restart option"
help = "Read only when the game starts."
apply = "restart"
values = [
  { value = "off", label = "Off" },
  { value = "on", label = "On" },
]

[[option]]
key = "neptron_testcore_gone"
class = "shown"
label = "Gone option"
help = "The core no longer has it."
apply = "live"
values = [
  { value = "a", label = "A" },
  { value = "b", label = "B" },
]
"#;

/// The catalog of the test system and its core.
pub(crate) fn catalog() -> Catalog {
    Catalog::from_sources(
        &[Source {
            name: "testopt",
            text: SYSTEM,
        }],
        &[Source {
            name: "testopt",
            text: CORE,
        }],
    )
    .expect("the test catalog")
}

/// A rig with the test system, its game and its core, on `machine`.
pub(crate) fn opt_rig(dir: &std::path::Path, machine: MachineClass) -> Rig {
    let mut rig = Rig::new(dir);
    rig.catalog = Some(catalog());
    rig.machine = Some(machine);
    let link = rig.paths.cores.join("testopt_libretro.so");
    if !link.exists() {
        std::os::unix::fs::symlink(core_path(), link).expect("the core link");
    }
    let roms = rig.paths.roms().join("testopt");
    std::fs::create_dir_all(&roms).expect("the folder");
    std::fs::write(roms.join("Quest.ntc"), b"game").expect("the game");
    rig
}

/// The relaunch file of the game of the test system.
pub(crate) fn quest() -> NextRun {
    NextRun {
        pads: Vec::new(),
        game: Some(GameRef {
            system: "testopt".to_owned(),
            path: "testopt/Quest.ntc".to_owned(),
        }),
        notice: None,
    }
}

fn write_settings(rig: &Rig, relative: &str, text: &str) {
    let path = rig.paths.config().join(relative);
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
    std::fs::write(path, text).expect("the settings");
}

fn read_settings(rig: &Rig, relative: &str) -> String {
    std::fs::read_to_string(rig.paths.config().join(relative)).unwrap_or_default()
}

fn option(rig: &mut Rig, key: &str) -> Option<String> {
    rig.shell().core_option(key)
}

fn row(rig: &mut Rig, label: &str) -> MenuItem {
    rig.shell()
        .snapshot()
        .settings
        .rows
        .iter()
        .find(|r| r.label == label)
        .cloned()
        .unwrap_or_else(|| panic!("no row {label}"))
}

/// Opens the quick menu and its Game options page.
fn open_game_options(rig: &mut Rig) {
    rig.frames(5);
    rig.open_menu();
    crate::tv::dismiss_notices(rig);
    rig.focus(GAME_OPTIONS_LABEL);
    rig.tap(&[Control::A]);
    rig.frames(2);
}

/// Picks the option `value` of the row `label` on the page on show.
fn pick(rig: &mut Rig, label: &str, value: &str) {
    rig.focus(label);
    rig.tap(&[Control::A]);
    assert_eq!(rig.screen(), "options");
    rig.focus(value);
    rig.tap(&[Control::A]);
    rig.frames(2);
}

fn log_count(rig: &mut Rig, text: &str) -> usize {
    rig.shell()
        .log_lines(usize::MAX)
        .iter()
        .filter(|l| l.contains(text))
        .count()
}

#[test]
#[ignore = "tier 2"]
fn the_defaults_follow_the_machine_and_the_owned_value_wins_over_a_user_file() {
    let name = test_name(
        module_path!(),
        "the_defaults_follow_the_machine_and_the_owned_value_wins_over_a_user_file",
    );
    in_children_with(&name, SCRIPT, 2, |dir, stage| {
        let machine = if stage == 0 {
            MachineClass::Pc
        } else {
            MachineClass::Pi4
        };
        let mut rig = opt_rig(dir, machine);
        write_settings(
            &rig,
            "games/testopt/Quest.toml",
            "[core.testopt]\nneptron_testcore_mode = \"alpha\"\n",
        );
        rig.boot(Some(quest()));
        assert!(rig.shell().in_game());
        let level = if stage == 0 { "1" } else { "2" };
        assert_eq!(
            option(&mut rig, "neptron_testcore_level").as_deref(),
            Some(level)
        );
        assert_eq!(
            option(&mut rig, "neptron_testcore_mode").as_deref(),
            Some("gamma"),
            "NEPTRON owns the mode"
        );
        assert_eq!(
            log_count(
                &mut rig,
                "core option neptron_testcore_mode = alpha at the game level is ignored: NEPTRON sets this option"
            ),
            1
        );
        // The core no longer declares this key: the launch goes on and says
        // it once.
        assert_eq!(
            log_count(
                &mut rig,
                "core option not used: the core has no option neptron_testcore_gone"
            ),
            1
        );
        rig.frames(5);
        rig.finish();
    });
}

#[test]
#[ignore = "tier 2"]
fn the_game_value_wins_over_the_system_value_and_the_page_shows_where_each_comes_from() {
    let name = test_name(
        module_path!(),
        "the_game_value_wins_over_the_system_value_and_the_page_shows_where_each_comes_from",
    );
    in_child_with(&name, SCRIPT, |dir| {
        let mut rig = opt_rig(dir, MachineClass::Pc);
        write_settings(
            &rig,
            "systems/testopt.toml",
            "[core.testopt]\nneptron_testcore_level = \"3\"\nneptron_testcore_restart = \"on\"\n",
        );
        write_settings(
            &rig,
            "games/testopt/Quest.toml",
            "[core.testopt]\nneptron_testcore_level = \"2\"\n",
        );
        rig.boot(Some(quest()));
        assert_eq!(
            option(&mut rig, "neptron_testcore_level").as_deref(),
            Some("2")
        );
        assert_eq!(
            option(&mut rig, "neptron_testcore_restart").as_deref(),
            Some("on")
        );

        open_game_options(&mut rig);
        assert_eq!(row(&mut rig, "Level").source, Level::Game);
        assert_eq!(row(&mut rig, "Restart option").source, Level::System);
        assert!(row(&mut rig, "Restart option").is_enabled());
        assert_eq!(
            row(&mut rig, "Gone option").unavailable.as_deref(),
            Some(NOT_USED_BY_GAME)
        );
        assert!(
            rig.shell()
                .snapshot()
                .settings
                .rows
                .iter()
                .all(|r| r.label != "neptron_testcore_mode" && r.label != "Test mode"),
            "the owned option is hidden"
        );
        rig.finish();
    });
}

#[test]
#[ignore = "tier 2"]
fn a_live_change_reaches_the_core_at_once_and_is_kept_for_the_game() {
    let name = test_name(
        module_path!(),
        "a_live_change_reaches_the_core_at_once_and_is_kept_for_the_game",
    );
    in_child_with(&name, SCRIPT, |dir| {
        let mut rig = opt_rig(dir, MachineClass::Pc);
        rig.boot(Some(quest()));
        open_game_options(&mut rig);
        pick(&mut rig, "Level", "Three");
        assert_eq!(
            option(&mut rig, "neptron_testcore_level").as_deref(),
            Some("3")
        );
        assert!(
            rig.shell().snapshot().notices.is_empty(),
            "a live option asks for no restart"
        );
        assert_eq!(
            row(&mut rig, "Restart option").unavailable.as_deref(),
            Some(NOT_USED_BY_GAME),
            "the core hides it at level 3"
        );
        // Back to the game: the core reads the new value in its next frame.
        rig.tap(&[Control::B]);
        rig.tap(&[Control::B]);
        // The keep prompt of the quick menu: this game.
        assert_eq!(rig.screen(), neptron_ui::screens::KEEP_SCREEN);
        // Each frame is checked: the core logs in the first frame it runs.
        rig.hold(&[Control::A]);
        let mut read = false;
        for frame in 0..60 {
            rig.frames(1);
            if frame == 0 {
                rig.release(&[Control::A]);
            }
            if rig
                .shell()
                .core_log()
                .iter()
                .any(|l| l == "option neptron_testcore_level = 3")
            {
                read = true;
                break;
            }
        }
        assert!(read, "the core reads the new level when the game runs");
        rig.finish();
        assert!(
            read_settings(&rig, "games/testopt/Quest.toml")
                .contains("neptron_testcore_level = \"3\""),
            "{}",
            read_settings(&rig, "games/testopt/Quest.toml")
        );
    });
}

/// Changes the restart option in the Game options page; the notice asks.
fn change_restart_option(rig: &mut Rig) {
    open_game_options(rig);
    pick(rig, "Restart option", "On");
    let notice = rig
        .shell()
        .snapshot()
        .notices
        .last()
        .cloned()
        .expect("the restart notice");
    assert_eq!(notice.title.as_deref(), Some(RESTART_TITLE));
    assert_eq!(notice.cancel.as_deref(), Some("Later"));
    assert_eq!(notice.choice.as_deref(), Some("Restart"));
    assert_eq!(rig.screen(), "notice");
    assert_eq!(
        option(rig, "neptron_testcore_restart").as_deref(),
        Some("off"),
        "the core reads it only at load"
    );
}

#[test]
#[ignore = "tier 2"]
fn restart_writes_the_save_and_starts_the_game_again_with_the_new_value() {
    let name = test_name(
        module_path!(),
        "restart_writes_the_save_and_starts_the_game_again_with_the_new_value",
    );
    in_children_with(&name, SCRIPT, 2, |dir, stage| {
        let mut rig = opt_rig(dir, MachineClass::Pc);
        if stage == 0 {
            rig.boot(Some(quest()));
            change_restart_option(&mut rig);
            rig.tap(&[Control::Right]);
            rig.hold(&[Control::A]);
            let outcome = rig.until_end(10);
            let Outcome::Relaunch(next) = outcome else {
                panic!("{outcome:?}")
            };
            assert_eq!(next.game, quest().game, "the same game starts again");
            let save = std::fs::read(rig.paths.saves("testopt").join("Quest.srm"))
                .expect("the save RAM is written before the restart");
            assert_eq!(save.first(), Some(&42));
            std::fs::write(dir.join("next"), "restart").expect("the marker");
        } else {
            assert!(dir.join("next").exists(), "stage 0 restarted");
            rig.boot(Some(quest()));
            assert_eq!(
                option(&mut rig, "neptron_testcore_restart").as_deref(),
                Some("on")
            );
            rig.frames(5);
            rig.finish();
        }
    });
}

#[test]
#[ignore = "tier 2"]
fn later_keeps_the_game_running_and_the_value_waits_for_the_next_start() {
    let name = test_name(
        module_path!(),
        "later_keeps_the_game_running_and_the_value_waits_for_the_next_start",
    );
    in_child_with(&name, SCRIPT, |dir| {
        let mut rig = opt_rig(dir, MachineClass::Pc);
        rig.boot(Some(quest()));
        change_restart_option(&mut rig);
        rig.tap(&[Control::A]);
        assert_ne!(rig.screen(), "notice");
        assert!(rig.shell().in_game());
        assert_eq!(
            option(&mut rig, "neptron_testcore_restart").as_deref(),
            Some("off")
        );
        rig.frames(5);
        rig.finish();
        assert!(
            read_settings(&rig, "games/testopt/Quest.toml")
                .contains("neptron_testcore_restart = \"on\"")
        );
    });
}

#[test]
#[ignore = "tier 2"]
fn the_page_of_a_system_writes_its_file_from_the_settings() {
    let name = test_name(
        module_path!(),
        "the_page_of_a_system_writes_its_file_from_the_settings",
    );
    in_child_with(&name, SCRIPT, |dir| {
        let mut rig = opt_rig(dir, MachineClass::Pc);
        rig.boot(None);
        rig.scanned();
        crate::tv::dismiss_notices(&mut rig);
        rig.focus("Settings");
        rig.tap(&[Control::A]);
        rig.focus("Systems");
        rig.tap(&[Control::A]);
        rig.focus("Test Options");
        rig.tap(&[Control::A]);
        rig.frames(2);
        let labels: Vec<String> = rig
            .shell()
            .snapshot()
            .settings
            .rows
            .iter()
            .map(|r| r.label.clone())
            .collect();
        assert_eq!(
            labels,
            ["Controller type", "Level", "Restart option", "Gone option"]
        );
        pick(&mut rig, "Level", "Two");
        assert_eq!(row(&mut rig, "Level").source, Level::System);
        pick(&mut rig, "Controller type", "Digital");
        assert_eq!(row(&mut rig, "Controller type").source, Level::System);
        rig.finish();
        let text = read_settings(&rig, "systems/testopt.toml");
        assert!(text.contains("neptron_testcore_level = \"2\""), "{text}");
        assert!(text.contains("pad_type = \"digital\""), "{text}");
    });
}
