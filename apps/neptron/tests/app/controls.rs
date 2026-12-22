//! The layouts of the games (`docs/spec/controls.md`, section 8) through
//! the frontend: the default of the kind of each controller, the Controls
//! page of the quick menu, the level of a choice, and a damaged file.

use neptron::NextRun;
use neptron::controls_page::{CONTROLS_LABEL, LAYOUT_LABEL, NONE_OPTION};
use neptron::relaunch::GameRef;
use neptron_input::{ControlTable, PadButton, PadInfo};
use neptron_library::{Catalog, Source};
use neptron_types::Control::{self, *};
use neptron_ui::snapshot::{Level, MenuItem};

use crate::pad_test::{line, open_test, shown};
use crate::players::pad;
use crate::rig::{Rig, core_path, in_child_with, test_name};

/// The test core names its buttons as a Capcom fighter and reports the
/// triggers that it reads on port 0.
pub(crate) const SCRIPT: &str = "neptron-testcore 11\ncontrollers\ndescriptors\n";

/// A rig with the game `Fight` of `system`, which the test core runs under
/// the id `core`, so the shipped layouts of the two are the ones of the
/// game.
pub(crate) fn fight_rig(dir: &std::path::Path, system: &str, core: &str) -> Rig {
    let mut rig = Rig::new(dir);
    let system_text = format!(
        "format = 1\nfolder = \"{system}\"\naliases = []\nname = \"Test System\"\nextensions = [\"ntc\"]\n"
    );
    let core_text = format!(
        "format = 1\nid = \"{core}\"\nname = \"Test Core\"\nlibrary = \"fight_libretro.so\"\nsystems = [\"{system}\"]\nlicence = \"MIT\"\n"
    );
    let source = |name, text| Source { name, text };
    let catalog = Catalog::from_sources(
        &[source(system, system_text.as_str())],
        &[source(core, core_text.as_str())],
    );
    rig.catalog = Some(catalog.expect("the test catalog"));
    let link = rig.paths.cores.join("fight_libretro.so");
    if !link.exists() {
        std::os::unix::fs::symlink(core_path(), link).expect("the core link");
    }
    let roms = rig.paths.roms().join(system);
    std::fs::create_dir_all(&roms).expect("the folder");
    std::fs::write(roms.join("Fight.ntc"), SCRIPT).expect("the game");
    rig
}

pub(crate) fn fight(system: &str) -> NextRun {
    NextRun {
        pads: Vec::new(),
        game: Some(GameRef {
            system: system.to_owned(),
            path: format!("{system}/Fight.ntc"),
        }),
        notice: None,
    }
}

/// An 8-button stick by its name.
pub(crate) fn stick8() -> PadInfo {
    PadInfo {
        name: "Test Arcade Stick".to_owned(),
        ..pad(1)
    }
}

pub(crate) fn write(rig: &Rig, relative: &str, text: &str) {
    let path = rig.paths.config().join(relative);
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
    std::fs::write(path, text).expect("the settings");
}

pub(crate) fn read(rig: &Rig, relative: &str) -> String {
    std::fs::read_to_string(rig.paths.config().join(relative)).unwrap_or_default()
}

/// Stores that pad 2 is a 6-button pad.
pub(crate) fn pad2_has_six_buttons(rig: &Rig) {
    let identity = pad(2).identity.0;
    let text = format!(
        "version = 1\n\n[[controller]]\nidentity = \"{identity:016x}\"\nname = \"Pad 2\"\nkind = \"pad6\"\n"
    );
    write(rig, "input/pads.toml", &text);
}

pub(crate) fn table(rig: &mut Rig, port: usize) -> ControlTable {
    rig.shell().controls(port).expect("a player port")
}

pub(crate) fn row(rig: &mut Rig, label: &str) -> MenuItem {
    let rows = &rig.shell().snapshot().settings.rows;
    let row = rows.iter().find(|r| r.label == label);
    row.cloned().unwrap_or_else(|| panic!("no row {label}"))
}

pub(crate) fn logged(rig: &mut Rig, text: &str) -> bool {
    let lines = rig.shell().log_lines(usize::MAX);
    lines.iter().any(|l| l.contains(text))
}

/// Opens the Controls page of the quick menu with the keyboard.
pub(crate) fn open_controls(rig: &mut Rig) {
    rig.open_menu();
    crate::tv::dismiss_notices(rig);
    assert_eq!(rig.screen(), "quick-menu");
    rig.focus(CONTROLS_LABEL);
    rig.tap(&[A]);
    rig.frames(2);
}

/// Picks `option` of the `Layout` row, leaves the quick menu, and answers
/// its keep prompt with the button `level`.
fn choose(rig: &mut Rig, option: &str, level: &str) {
    open_controls(rig);
    pick(rig, option);
    keep(rig, level);
}

/// Picks `option` of the `Layout` row of the open Controls page.
fn pick(rig: &mut Rig, option: &str) {
    rig.focus(LAYOUT_LABEL);
    rig.tap(&[A]);
    assert_eq!(rig.screen(), "options");
    rig.focus(option);
    rig.tap(&[A]);
    rig.frames(2);
}

/// Leaves the Controls page and the quick menu, and answers the keep prompt
/// with the button `level`.
pub(crate) fn keep(rig: &mut Rig, level: &str) {
    rig.tap(&[B]);
    rig.tap(&[B]);
    assert_eq!(rig.screen(), neptron_ui::screens::KEEP_SCREEN);
    let steps = ["This game", "System", "All games"];
    let right = steps.iter().position(|s| *s == level).expect("a level");
    for _ in 0..right {
        rig.tap(&[Right]);
    }
    rig.tap(&[A]);
    rig.frames(3);
    assert_eq!(rig.screen(), "game");
}

#[test]
#[ignore = "tier 2"]
fn each_player_gets_the_layout_of_his_controller_and_a_choice_goes_to_its_level() {
    let name = test_name(
        module_path!(),
        "each_player_gets_the_layout_of_his_controller_and_a_choice_goes_to_its_level",
    );
    in_child_with(&name, SCRIPT, |dir| {
        let mut rig = fight_rig(dir, "neogeo", "fbneo");
        pad2_has_six_buttons(&rig);
        let stick = rig.plug(stick8());
        rig.plug(pad(2));
        rig.boot(Some(fight("neogeo")));
        assert!(rig.shell().in_game());
        rig.frames(5);

        // No question: the stick has A B C D in a row, the pad its default.
        let row_table = table(&mut rig, 0);
        assert_eq!(row_table.source(Y), Some(R2));
        assert_eq!(table(&mut rig, 1), ControlTable::SAME);
        assert_eq!(table(&mut rig, 2), ControlTable::SAME, "no controller");

        // Top row 1 is Y of the stick and R2 of the game.
        let mut read_r2 = false;
        rig.pads.set(stick, PadButton::West, true);
        for _ in 0..5 {
            rig.frames(1);
            let log = rig.shell().core_log();
            read_r2 |= log.iter().any(|l| l.contains(" r2 32767"));
        }
        assert!(read_r2, "the core reads the letter of the layout");
        let ports = rig.shell().ports().expect("the ports");
        assert!(ports.is_held(0, Y) && !ports.is_held(0, R2));
        rig.pads.set(stick, PadButton::West, false);
        rig.frames(2);

        choose(&mut rig, "Box: A C over B D", "System");
        for port in [0, 1] {
            assert_eq!(table(&mut rig, port).source(Control::B), Some(Y), "{port}");
        }

        choose(&mut rig, NONE_OPTION, "This game");
        for port in [0, 1] {
            assert_eq!(table(&mut rig, port), ControlTable::SAME, "{port}");
        }
        rig.finish();
        let system = read(&rig, "systems/neogeo.toml");
        assert!(system.contains("[controls]\nlayout = \"box\""), "{system}");
        let game = read(&rig, "games/neogeo/Fight.toml");
        assert!(game.contains("[controls]\nlayout = \"none\""), "{game}");
        assert!(!read(&rig, "global.toml").contains("controls"));
    });
}

#[test]
#[ignore = "tier 2"]
fn a_stored_layout_waits_for_a_controller_of_its_kind() {
    let name = test_name(
        module_path!(),
        "a_stored_layout_waits_for_a_controller_of_its_kind",
    );
    in_child_with(&name, SCRIPT, |dir| {
        let mut rig = fight_rig(dir, "neogeo", "fbneo");
        pad2_has_six_buttons(&rig);
        let stored = "schema_version = 1\n\n[controls]\nlayout = \"row\"\n";
        write(&rig, "games/neogeo/Fight.toml", stored);
        rig.plug(pad(2));
        rig.boot(Some(fight("neogeo")));
        rig.frames(5);
        assert_eq!(table(&mut rig, 0), ControlTable::SAME);
        open_controls(&mut rig);
        assert_eq!(row(&mut rig, LAYOUT_LABEL).source, Level::Default);
        rig.tap(&[B]);
        rig.tap(&[B]);
        rig.frames(2);

        // A stick comes to port 1 of the players while the game runs.
        rig.plug(stick8());
        rig.frames(3);
        assert_eq!(table(&mut rig, 0), ControlTable::SAME);
        assert_eq!(table(&mut rig, 1).source(Y), Some(R2));
        rig.finish();
        assert_eq!(read(&rig, "games/neogeo/Fight.toml"), stored);
    });
}

#[test]
#[ignore = "tier 2"]
fn a_stored_layout_that_is_not_in_use_can_go_or_be_replaced() {
    let name = test_name(
        module_path!(),
        "a_stored_layout_that_is_not_in_use_can_go_or_be_replaced",
    );
    crate::rig::in_children_with(&name, SCRIPT, 2, |dir, stage| {
        let mut rig = fight_rig(dir, "neogeo", "fbneo");
        pad2_has_six_buttons(&rig);
        let file = "games/neogeo/Fight.toml";
        // A 6-button pad does not have `row`.
        let stored = "schema_version = 1\n\n[controls]\nlayout = \"row\"\n";
        write(&rig, file, stored);
        rig.plug(pad(2));
        rig.boot(Some(fight("neogeo")));
        rig.frames(5);
        open_controls(&mut rig);
        rig.focus(LAYOUT_LABEL);
        if stage == 0 {
            rig.tap(&[X]);
            rig.frames(2);
        } else {
            pick(&mut rig, "A B below, C D above");
            assert_eq!(row(&mut rig, LAYOUT_LABEL).source, Level::Game);
            keep(&mut rig, "This game");
        }
        rig.finish();
        let text = read(&rig, file);
        match stage {
            0 => assert!(!text.contains("layout"), "the reset: {text}"),
            _ => assert!(text.contains("layout = \"rows\""), "the pick: {text}"),
        }
    });
}

#[test]
#[ignore = "tier 2"]
fn all_games_gives_a_layout_to_every_game_of_the_system() {
    let name = test_name(
        module_path!(),
        "all_games_gives_a_layout_to_every_game_of_the_system",
    );
    crate::rig::in_children_with(&name, SCRIPT, 3, |dir, stage| {
        let (system, core) = match stage {
            2 => ("megadrive", "genesis_plus_gx"),
            _ => ("neogeo", "fbneo"),
        };
        let mut rig = fight_rig(dir, system, core);
        rig.plug(stick8());
        let mut run = fight(system);
        if stage == 1 {
            let next = rig.paths.roms().join("neogeo/Next.ntc");
            std::fs::write(next, SCRIPT).expect("the next game");
            run.game = Some(GameRef {
                system: "neogeo".to_owned(),
                path: "neogeo/Next.ntc".to_owned(),
            });
        }
        rig.boot(Some(run));
        assert!(rig.shell().in_game());
        rig.frames(5);
        let boxed = |rig: &mut Rig| table(rig, 0).source(Control::B) == Some(Y);
        match stage {
            0 => {
                choose(&mut rig, "Box: A C over B D", "All games");
                assert!(boxed(&mut rig));
                rig.finish();
                let system = read(&rig, "systems/neogeo.toml");
                assert!(system.contains("layout = \"box\""), "{system}");
                assert!(!read(&rig, "games/neogeo/Fight.toml").contains("layout"));
                assert!(!read(&rig, "global.toml").contains("controls"));
                return;
            }
            1 => {
                assert!(boxed(&mut rig), "the next game of the system");
                open_controls(&mut rig);
                assert_eq!(row(&mut rig, LAYOUT_LABEL).source, Level::System);
            }
            _ => {
                assert_eq!(table(&mut rig, 0).source(Control::B), Some(A));
                open_controls(&mut rig);
                assert_eq!(row(&mut rig, LAYOUT_LABEL).source, Level::Default);
            }
        }
        rig.finish();
    });
}

#[test]
#[ignore = "tier 2"]
fn the_pad_drives_the_menus_by_its_own_letters_under_a_layout() {
    let name = test_name(
        module_path!(),
        "the_pad_drives_the_menus_by_its_own_letters_under_a_layout",
    );
    in_child_with(&name, SCRIPT, |dir| {
        let mut rig = fight_rig(dir, "megadrive", "genesis_plus_gx");
        let stick = rig.plug(stick8());
        rig.boot(Some(fight("megadrive")));
        rig.frames(5);
        let md = table(&mut rig, 0);
        assert_eq!((md.source(B), md.source(A)), (Some(A), Some(R2)));

        let combo = [PadButton::Back, PadButton::Start];
        for button in combo {
            rig.pads.set(stick, button, true);
        }
        rig.until(300, "the quick menu", |r| r.screen() == "quick-menu");
        for button in combo {
            rig.pads.set(stick, button, false);
        }
        rig.frames(3);
        crate::tv::dismiss_notices(&mut rig);
        rig.focus(CONTROLS_LABEL);
        let press = |rig: &mut Rig, button| {
            rig.pads.set(stick, button, true);
            rig.frames(2);
            rig.pads.set(stick, button, false);
            rig.frames(2);
        };
        // A of the stick accepts and B goes back, as with no layout.
        press(&mut rig, PadButton::East);
        assert_eq!(rig.focused().as_deref(), Some(LAYOUT_LABEL));
        press(&mut rig, PadButton::South);
        assert_eq!(rig.screen(), "quick-menu");
        rig.finish();
    });
}

#[test]
#[ignore = "tier 2"]
fn the_test_in_a_game_gives_the_words_through_the_layout() {
    let name = test_name(
        module_path!(),
        "the_test_in_a_game_gives_the_words_through_the_layout",
    );
    in_child_with(&name, SCRIPT, |dir| {
        let mut rig = fight_rig(dir, "arcade", "fbneo");
        let stick = rig.plug(stick8());
        rig.boot(Some(fight("arcade")));
        rig.frames(5);
        open_controls(&mut rig);
        open_test(&mut rig);
        for (button, words) in [
            (PadButton::West, "Weak Punch"),
            (PadButton::RightShoulder, "Strong Punch"),
            (PadButton::LeftShoulder, "not used"),
        ] {
            rig.pads.set(stick, button, true);
            rig.frames(2);
            let said = line(&shown(&mut rig), "Game:");
            assert_eq!(said.as_deref(), Some(words), "{button:?}");
            rig.pads.set(stick, button, false);
            rig.frames(2);
        }
        rig.tap(&[B]);
        rig.finish();
    });
}

#[test]
#[ignore = "tier 2"]
fn a_damaged_layouts_file_or_entry_gives_no_layout_and_a_log_line() {
    let name = test_name(
        module_path!(),
        "a_damaged_layouts_file_or_entry_gives_no_layout_and_a_log_line",
    );
    let shipped = include_str!("../../../../data/input/layouts.toml");
    let entry = shipped.replacen("y = \"r2\"", "y = \"wheel\"", 1);
    let broken = format!("[[[{shipped}");
    crate::rig::in_children_with(&name, SCRIPT, 2, |dir, stage| {
        let mut rig = fight_rig(dir, "neogeo", "fbneo");
        // The shipped data, with a damaged file of the layouts.
        let data = dir.join("data");
        std::fs::create_dir_all(data.join("input")).expect("the folder");
        for folder in [
            "cores", "hardware", "monitors", "skins", "systems", "timing",
        ] {
            let link = data.join(folder);
            if !link.exists() {
                std::os::unix::fs::symlink(rig.paths.data.join(folder), link).expect("a link");
            }
        }
        let text = if stage == 0 { &entry } else { &broken };
        std::fs::write(data.join("input/layouts.toml"), text).expect("the layouts");
        rig.paths.data = data;
        rig.plug(stick8());
        rig.boot(Some(fight("neogeo")));
        assert!(rig.shell().in_game());
        rig.frames(5);
        assert_eq!(table(&mut rig, 0), ControlTable::SAME);
        assert!(logged(&mut rig, "input: layouts.toml: "));
        open_controls(&mut rig);
        assert_eq!(
            row(&mut rig, LAYOUT_LABEL).unavailable.as_deref(),
            Some(neptron::core_pages::NONE_FOR_SYSTEM)
        );
        rig.finish();
    });
}

#[test]
#[ignore = "tier 2"]
fn with_no_controller_the_page_says_so_and_a_controller_brings_the_layout() {
    let name = test_name(
        module_path!(),
        "with_no_controller_the_page_says_so_and_a_controller_brings_the_layout",
    );
    in_child_with(&name, SCRIPT, |dir| {
        let mut rig = fight_rig(dir, "neogeo", "fbneo");
        rig.boot(Some(fight("neogeo")));
        rig.frames(5);
        open_controls(&mut rig);
        let no = Some(neptron::pad_page::NO_CONTROLLER);
        assert_eq!(row(&mut rig, LAYOUT_LABEL).unavailable.as_deref(), no);
        rig.plug(stick8());
        rig.frames(3);
        let layout = row(&mut rig, LAYOUT_LABEL);
        assert!(layout.is_enabled(), "the page follows the controller");
        assert_eq!(table(&mut rig, 0).source(Y), Some(R2));
        rig.finish();
    });
}
