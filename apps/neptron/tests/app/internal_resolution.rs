//! The Internal resolution row through the frontend
//! (`docs/spec/internal-resolution.md`, section 3): the row on the Game
//! options page and on the page of the system, a change in a game that
//! reaches the core at once, the keep prompt, the reasons of the values
//! that the screen cannot show, and no row on a class with limit 1.

use neptron::NextRun;
use neptron::core_pages::{
    GAME_OPTIONS_LABEL, MORE_THAN_SCREEN_LINES, NATIVE_ON_TUBE, NATIVE_WITH_SCANLINES,
    NONE_FOR_SYSTEM, RESOLUTION_HELP, RESOLUTION_LABEL,
};
use neptron::relaunch::GameRef;
use neptron_library::{Catalog, MachineClass, Source};
use neptron_types::Control;
use neptron_ui::snapshot::{Level, MenuItem, SettingValue};

use crate::rig::{Rig, core_path, in_child_with, test_name};

/// A GLES 2 core that declares the scale option at its load.
pub(crate) const SCRIPT: &str = "\
neptron-testcore 5
hw_render gles2 2 0
geometry 320 240 0
";

const SYSTEM: &str =
    "format = 1\nfolder = \"test3d\"\naliases = []\nname = \"Test 3D\"\nextensions = [\"ntc\"]\n";

/// A core with only an internal resolution table: 480 native lines, so
/// 3x and 4x are more lines than a 1080p panel has, and no scale above
/// 1 on a Pi 4.
const CORE: &str = r#"format = 1
id = "test3d"
name = "Test 3D Core"
library = "test3d_libretro.so"
systems = ["test3d"]
licence = "MIT"

[internal_resolution]
option = "neptron_testcore_scale"
native_lines = 480
values = { 1 = "1", 2 = "2", 3 = "3", 4 = "4" }
machine_max = { pi4 = 1 }
"#;

/// The option of the test core that the row sets.
const SCALE_KEY: &str = "neptron_testcore_scale";

fn catalog() -> Catalog {
    Catalog::from_sources(
        &[Source {
            name: "test3d",
            text: SYSTEM,
        }],
        &[Source {
            name: "test3d",
            text: CORE,
        }],
    )
    .expect("the test catalog")
}

/// A rig with the test system, its game, its GL core and a GL context on
/// the display, on `machine`, with the fake 1080p panel when `panel`.
pub(crate) fn res_rig(dir: &std::path::Path, machine: MachineClass, panel: bool) -> Rig {
    let mut rig = Rig::new(dir);
    rig.display = neptron_testkit::FakeDisplay::with_options(
        rig.clock.clone(),
        neptron_testkit::preset::CAPS_LOW_CLOCK,
        neptron_testkit::DisplayOptions {
            core_offer: Some(neptron_backend::ContextOffer {
                gles: Some(neptron_backend::GlVersion::new(2, 0)),
                gl_core: None,
                gl_compatibility: None,
            }),
            ..neptron_testkit::DisplayOptions::default()
        },
    );
    if panel {
        crate::panel::sysfs_with_panel(&rig.paths.sysfs, crate::panel::PANEL_1080P);
        rig.output = "HDMI-A-1".to_owned();
    }
    rig.catalog = Some(catalog());
    rig.machine = Some(machine);
    let link = rig.paths.cores.join("test3d_libretro.so");
    if !link.exists() {
        std::os::unix::fs::symlink(core_path(), link).expect("the core link");
    }
    let roms = rig.paths.roms().join("test3d");
    std::fs::create_dir_all(&roms).expect("the folder");
    std::fs::write(roms.join("Racer.ntc"), b"game").expect("the game");
    rig
}

/// The relaunch file of the game of the test system.
pub(crate) fn racer() -> NextRun {
    NextRun {
        pads: Vec::new(),
        game: Some(GameRef {
            system: "test3d".to_owned(),
            path: "test3d/Racer.ntc".to_owned(),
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

fn labels(rig: &mut Rig) -> Vec<String> {
    rig.shell()
        .snapshot()
        .settings
        .rows
        .iter()
        .map(|r| r.label.clone())
        .collect()
}

/// Each value of the row: its label, its detail and its reason.
fn values(row: &MenuItem) -> Vec<(String, String, Option<String>)> {
    let SettingValue::Choice { options, .. } = &row.value else {
        panic!("a choice: {:?}", row.value)
    };
    options
        .iter()
        .map(|o| (o.label.clone(), o.detail.clone(), o.unavailable.clone()))
        .collect()
}

/// The reasons of the values of the row, in order.
fn reasons(row: &MenuItem) -> Vec<Option<String>> {
    values(row).into_iter().map(|(_, _, r)| r).collect()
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

/// Opens Settings, Systems and the page of the test system.
fn open_system_page(rig: &mut Rig) {
    crate::tv::dismiss_notices(rig);
    rig.focus("Settings");
    rig.tap(&[Control::A]);
    rig.focus("Systems");
    rig.tap(&[Control::A]);
    rig.focus("Test 3D");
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

#[test]
#[ignore = "tier 2"]
fn a_game_options_change_reaches_the_core_at_once_and_the_keep_prompt_moves_it_to_the_system() {
    let name = test_name(
        module_path!(),
        "a_game_options_change_reaches_the_core_at_once_and_the_keep_prompt_moves_it_to_the_system",
    );
    in_child_with(&name, SCRIPT, |dir| {
        let mut rig = res_rig(dir, MachineClass::Pc, true);
        rig.boot(Some(racer()));
        rig.frames(30);
        assert_eq!(
            rig.shell().core_option(SCALE_KEY).as_deref(),
            Some("1"),
            "native by default on a panel"
        );
        open_game_options(&mut rig);
        assert_eq!(labels(&mut rig), [RESOLUTION_LABEL]);
        let item = row(&mut rig, RESOLUTION_LABEL);
        assert_eq!(item.help, RESOLUTION_HELP);
        assert_eq!(item.source, Level::Default);
        assert!(item.live);
        assert_eq!(
            values(&item),
            [
                ("Native".to_owned(), "480 lines".to_owned(), None),
                ("2x".to_owned(), "960 lines".to_owned(), None),
                (
                    "3x".to_owned(),
                    "1440 lines".to_owned(),
                    Some(MORE_THAN_SCREEN_LINES.to_owned())
                ),
                (
                    "4x".to_owned(),
                    "1920 lines".to_owned(),
                    Some(MORE_THAN_SCREEN_LINES.to_owned())
                ),
            ]
        );
        pick(&mut rig, RESOLUTION_LABEL, "2x");
        assert_eq!(row(&mut rig, RESOLUTION_LABEL).source, Level::Game);
        assert_eq!(
            rig.shell().core_option(SCALE_KEY).as_deref(),
            Some("2"),
            "a live change sets the option at once"
        );
        rig.tap(&[Control::B]);
        rig.tap(&[Control::B]);
        assert_eq!(rig.screen(), neptron_ui::screens::KEEP_SCREEN);
        rig.tap(&[Control::Right]);
        assert_eq!(rig.focused().as_deref(), Some("System"));
        rig.hold(&[Control::A]);
        rig.frames(1);
        rig.release(&[Control::A]);
        rig.frames(5);
        rig.finish();
        let system = read_settings(&rig, "systems/test3d.toml");
        assert!(system.contains("internal_resolution = \"2x\""), "{system}");
        let game = read_settings(&rig, "games/test3d/Racer.toml");
        assert!(!game.contains("internal_resolution"), "{game}");
    });
}

#[test]
#[ignore = "tier 2"]
fn the_page_of_the_system_writes_the_value_and_a_crt_greys_the_values_above_native() {
    let name = test_name(
        module_path!(),
        "the_page_of_the_system_writes_the_value_and_a_crt_greys_the_values_above_native",
    );
    in_child_with(&name, SCRIPT, |dir| {
        let mut rig = res_rig(dir, MachineClass::Pc, false);
        rig.boot(None);
        rig.scanned();
        open_system_page(&mut rig);
        assert_eq!(labels(&mut rig), ["Controller type", RESOLUTION_LABEL]);
        let item = row(&mut rig, RESOLUTION_LABEL);
        let tube = Some(NATIVE_ON_TUBE.to_owned());
        assert_eq!(
            reasons(&item),
            [None, tube.clone(), tube.clone(), tube],
            "the monitor of the run is a CRT"
        );
        assert!(item.scopes.system && !item.scopes.game && !item.scopes.global);
        rig.finish();
        assert!(!read_settings(&rig, "systems/test3d.toml").contains("internal_resolution"));
    });
}

#[test]
#[ignore = "tier 2"]
fn a_system_value_on_a_panel_reaches_the_core_at_the_launch() {
    let name = test_name(
        module_path!(),
        "a_system_value_on_a_panel_reaches_the_core_at_the_launch",
    );
    in_child_with(&name, SCRIPT, |dir| {
        let mut rig = res_rig(dir, MachineClass::Pc, true);
        rig.boot(None);
        rig.scanned();
        open_system_page(&mut rig);
        pick(&mut rig, RESOLUTION_LABEL, "2x");
        assert_eq!(row(&mut rig, RESOLUTION_LABEL).source, Level::System);
        rig.frames(5);
        rig.finish();
        let system = read_settings(&rig, "systems/test3d.toml");
        assert!(system.contains("internal_resolution = \"2x\""), "{system}");
        rig.boot(Some(racer()));
        rig.frames(30);
        assert_eq!(rig.shell().core_option(SCALE_KEY).as_deref(), Some("2"));
        rig.finish();
    });
}

#[test]
#[ignore = "tier 2"]
fn scanlines_of_the_game_grey_the_values_above_native() {
    let name = test_name(
        module_path!(),
        "scanlines_of_the_game_grey_the_values_above_native",
    );
    in_child_with(&name, SCRIPT, |dir| {
        let mut rig = res_rig(dir, MachineClass::Pc, true);
        write_settings(
            &rig,
            "games/test3d/Racer.toml",
            "[display]\nscanlines = \"on\"\ninternal_resolution = \"2x\"\n",
        );
        rig.boot(Some(racer()));
        rig.frames(30);
        assert_eq!(
            rig.shell().core_option(SCALE_KEY).as_deref(),
            Some("1"),
            "scanlines on a panel take native"
        );
        let logged = rig
            .shell()
            .log_lines(usize::MAX)
            .iter()
            .any(|l| l.contains("internal resolution 1x in place of 2x: the scanlines are on"));
        assert!(logged, "the log names the reason");
        open_game_options(&mut rig);
        let item = row(&mut rig, RESOLUTION_LABEL);
        let scanlines = Some(NATIVE_WITH_SCANLINES.to_owned());
        assert_eq!(
            reasons(&item)[..2],
            [None, scanlines],
            "the scanlines of the game"
        );
        assert_eq!(item.source, Level::Game, "the value of the player stays");
        rig.finish();
    });
}

#[test]
#[ignore = "tier 2"]
fn a_class_with_limit_1_has_no_row() {
    let name = test_name(module_path!(), "a_class_with_limit_1_has_no_row");
    in_child_with(&name, SCRIPT, |dir| {
        let mut rig = res_rig(dir, MachineClass::Pi4, true);
        write_settings(
            &rig,
            "systems/test3d.toml",
            "[display]\ninternal_resolution = \"4x\"\n",
        );
        rig.boot(Some(racer()));
        rig.frames(30);
        assert_eq!(rig.shell().core_option(SCALE_KEY).as_deref(), Some("1"));
        rig.open_menu();
        crate::tv::dismiss_notices(&mut rig);
        let item = row(&mut rig, GAME_OPTIONS_LABEL);
        assert_eq!(item.unavailable.as_deref(), Some(NONE_FOR_SYSTEM));
        rig.finish();
    });
}
