use std::path::Path;

use neptron_library::Source as DataSource;
use neptron_settings::Storage;

use super::*;
use crate::config::GameContext;

const SYSTEMS: [(&str, &str); 4] = [
    (
        "nes",
        "format = 1\nfolder = \"nes\"\naliases = []\nname = \"NES\"\nextensions = [\"nes\"]\n",
    ),
    (
        "neogeo",
        "format = 1\nfolder = \"neogeo\"\naliases = []\nname = \"Neo Geo\"\nextensions = [\"zip\"]\n",
    ),
    (
        "psx",
        "format = 1\nfolder = \"psx\"\naliases = []\nname = \"PlayStation\"\nextensions = [\"cue\"]\n",
    ),
    (
        "dc",
        "format = 1\nfolder = \"dc\"\naliases = []\nname = \"Dreamcast\"\nextensions = [\"gdi\"]\n",
    ),
];

const PLAIN: &str = "format = 1\nid = \"plain\"\nname = \"Plain\"\nlibrary = \"plain.so\"\nsystems = [\"nes\"]\nlicence = \"MIT\"\n";

const ARCADE: &str = r#"format = 1
id = "arc"
name = "Arc"
library = "arc.so"
systems = ["neogeo"]
licence = "MIT"

[options]
arc-bios = "set"
arc-skip = "0"

[machine.pi3]
arc-bios = "aes"

[[option]]
key = "arc-bios"
class = "shown"
label = "BIOS"
help = "The BIOS of the board."
apply = "restart"
some_games = true
values = [
  { value = "set", label = "Set" },
  { value = "aes", label = "Home", help = "The home console." },
]
"#;

const CONSOLE: &str = r#"format = 1
id = "con"
name = "Con"
library = "con.so"
systems = ["psx"]
licence = "MIT"
pad_device = { id = 517, name = "DualShock" }

[internal_resolution]
option = "con_scale"
native_lines = 240
values = { 1 = "1x", 2 = "2x", 4 = "4x", 8 = "8x", 16 = "16x" }
"#;

/// A 3D core with no pad and no shown option: only the Internal
/// resolution gives its system a page, and not on a Pi 4.
const THREE_D: &str = r#"format = 1
id = "tri"
name = "Tri"
library = "tri.so"
systems = ["dc"]
licence = "MIT"

[internal_resolution]
option = "tri_scale"
native_lines = 480
values = { 1 = "640x480", 2 = "1280x960", 3 = "1920x1440", 4 = "2560x1920" }
machine_max = { pi4 = 1, pi5 = 2 }
"#;

fn catalog() -> Catalog {
    let systems: Vec<DataSource<'_>> = SYSTEMS
        .iter()
        .map(|(name, text)| DataSource { name, text })
        .collect();
    let cores = [
        DataSource {
            name: "plain",
            text: PLAIN,
        },
        DataSource {
            name: "arc",
            text: ARCADE,
        },
        DataSource {
            name: "con",
            text: CONSOLE,
        },
        DataSource {
            name: "tri",
            text: THREE_D,
        },
    ];
    Catalog::from_sources(&systems, &cores).expect("the test catalog")
}

fn config_in(dir: &Path, system: Option<&str>) -> Config {
    let storage = Storage::new(dir);
    let context = system.map(|s| GameContext {
        system: s.to_owned(),
        game: "Game".to_owned(),
        arcade: false,
        widths: Vec::new(),
        console: None,
        console_31khz: None,
    });
    let (mut config, _) = Config::load(&storage, context);
    let issues = config.load_systems(&storage, &settable_ids(&catalog()));
    assert!(issues.is_empty(), "{issues:?}");
    config
}

fn temp(name: &str) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("neptron-core-pages-{}-{name}", std::process::id()));
    // A leftover of an earlier run; absence is fine.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("systems")).expect("the folder");
    std::fs::create_dir_all(dir.join("games/neogeo")).expect("the folder");
    std::fs::create_dir_all(dir.join("games/dc")).expect("the folder");
    dir
}

fn place(catalog: &Catalog, folder: &str) -> usize {
    catalog
        .systems()
        .iter()
        .position(|s| s.folder == folder)
        .expect("the system")
}

fn panel(lines: u16) -> MonitorKind {
    MonitorKind::FlatPanel {
        modes: vec![neptron_types::Modeline {
            pclock_hz: 148_500_000,
            hactive: 1_920,
            hsync_start: 2_008,
            hsync_end: 2_052,
            htotal: 2_200,
            vactive: lines,
            vsync_start: lines + 4,
            vsync_end: lines + 9,
            vtotal: lines + 45,
            interlace: false,
            doublescan: false,
            hsync_positive: true,
            vsync_positive: true,
        }],
    }
}

/// The labels, the details and the reasons of the values of a row.
fn values(row: &MenuItem) -> Vec<(String, String, Option<String>)> {
    let SettingValue::Choice { options, .. } = &row.value else {
        panic!("a choice: {:?}", row.value)
    };
    options
        .iter()
        .map(|o| (o.label.clone(), o.detail.clone(), o.unavailable.clone()))
        .collect()
}

fn value(label: &str, detail: &str, reason: Option<&str>) -> (String, String, Option<String>) {
    (
        label.to_owned(),
        detail.to_owned(),
        reason.map(str::to_owned),
    )
}

#[test]
fn keys_and_pages_decode_to_their_rows() {
    assert_eq!(
        core_row(SettingKey(GAME_OPTION_KEY_FIRST + 2)),
        Some(CoreRow::GameOption(2))
    );
    assert_eq!(
        core_row(SettingKey(SYSTEM_KEY_FIRST + 3 * SYSTEM_KEYS)),
        Some(CoreRow::SystemController(3))
    );
    assert_eq!(
        core_row(SettingKey(SYSTEM_KEY_FIRST + 3 * SYSTEM_KEYS + 2)),
        Some(CoreRow::SystemOption {
            system: 3,
            option: 1
        })
    );
    assert_eq!(
        core_row(SettingKey(GAME_RESOLUTION_KEY)),
        Some(CoreRow::GameResolution)
    );
    assert_eq!(
        core_row(SettingKey(SYSTEM_KEY_FIRST + 3 * SYSTEM_KEYS + 0xFF)),
        Some(CoreRow::SystemResolution(3))
    );
    assert_eq!(core_row(SettingKey(ACTION_KEY_BASE + 5)), None);
    assert_eq!(core_row(SettingKey(4)), None);
    assert_eq!(system_of_page(PageId(SYSTEM_PAGE_FIRST + 2)), Some(2));
    assert_eq!(system_of_page(GAME_OPTIONS_PAGE), None);
}

#[test]
fn the_systems_panel_lists_each_system_with_something_to_set() {
    let catalog = catalog();
    let page = systems_page(&catalog, MachineClass::Pc);
    let rows: Vec<_> = page
        .rows
        .iter()
        .map(|r| (r.label.as_str(), r.opens_at))
        .collect();
    assert_eq!(
        rows,
        [
            ("Neo Geo", Some(UiLevel::System)),
            ("PlayStation", Some(UiLevel::System)),
            ("Dreamcast", Some(UiLevel::System))
        ],
        "the NES core has no pad and no option"
    );
    let labels: Vec<_> = systems_page(&catalog, MachineClass::Pi4)
        .rows
        .iter()
        .map(|r| r.label.clone())
        .collect();
    assert_eq!(
        labels,
        ["Neo Geo", "PlayStation"],
        "the 3D core has no scale above 1 on a Pi 4"
    );
    let empty = Catalog::from_sources(
        &[DataSource {
            name: "nes",
            text: SYSTEMS[0].1,
        }],
        &[DataSource {
            name: "plain",
            text: PLAIN,
        }],
    )
    .expect("a catalog");
    let page = systems_page(&empty, MachineClass::Pc);
    assert_eq!(page.rows.len(), 1);
    assert_eq!(page.rows[0].label, NONE_YET);
}

#[test]
fn the_page_of_a_system_shows_its_controller_and_its_options_at_the_system_level() {
    let dir = temp("system-page");
    std::fs::write(
        dir.join("systems/neogeo.toml"),
        "[core.arc]\narc-bios = \"aes\"\n",
    )
    .expect("the file");
    let config = config_in(&dir, None);
    let catalog = catalog();
    let neogeo = catalog
        .systems()
        .iter()
        .position(|s| s.folder == "neogeo")
        .expect("neogeo");
    let page = system_page(
        &config,
        &catalog,
        neogeo,
        MachineClass::Pc,
        None,
        &Offers::default(),
    )
    .expect("a page");
    assert_eq!(page.title, "Neo Geo");
    let labels: Vec<_> = page.rows.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(labels, ["Controller type", "BIOS"]);
    assert_eq!(
        page.rows[0].unavailable.as_deref(),
        Some(PAD_NOT_FOR_SYSTEM)
    );
    let bios = &page.rows[1];
    assert_eq!(bios.source, UiLevel::System);
    assert!(bios.scopes.system && !bios.scopes.game && !bios.scopes.global);
    let SettingValue::Choice { index, options } = &bios.value else {
        panic!("{:?}", bios.value)
    };
    assert_eq!(*index, 1);
    assert_eq!(
        options[0].help, "The BIOS of the board.",
        "the help of the option"
    );
    assert_eq!(
        options[1].help, "The home console.",
        "the help of the value"
    );
    assert_eq!(
        core_row(bios.key),
        Some(CoreRow::SystemOption {
            system: neogeo,
            option: 0
        })
    );
    assert!(
        system_page(
            &config,
            &catalog,
            0,
            MachineClass::Pc,
            None,
            &Offers::default()
        )
        .is_none(),
        "the NES"
    );
    let psx = catalog
        .systems()
        .iter()
        .position(|s| s.folder == "psx")
        .expect("psx");
    let page = system_page(
        &config,
        &catalog,
        psx,
        MachineClass::Pc,
        None,
        &Offers::default(),
    )
    .expect("a page");
    let SettingValue::Choice { options, .. } = &page.rows[0].value else {
        panic!("a choice")
    };
    assert_eq!(options[0].label, "DualShock");
    assert!(page.rows[0].is_enabled());
    assert_eq!(page.rows[1].label, RESOLUTION_LABEL, "after the Controller");
}

#[test]
fn the_internal_resolution_lists_the_scales_of_the_core_up_to_4x_and_the_machine_limit() {
    let catalog = catalog();
    let con = catalog.core_for("psx").expect("the core");
    let tri = catalog.core_for("dc").expect("the core");
    assert_eq!(
        resolution_scales(con, MachineClass::Pc),
        Some(vec![1, 2, 4])
    );
    assert_eq!(
        resolution_scales(tri, MachineClass::Pc),
        Some(vec![1, 2, 3, 4])
    );
    assert_eq!(resolution_scales(tri, MachineClass::Pi5), Some(vec![1, 2]));
    assert_eq!(resolution_scales(tri, MachineClass::Pi4), None, "limit 1");
    let arc = catalog.core_for("neogeo").expect("the core");
    assert_eq!(resolution_scales(arc, MachineClass::Pc), None, "no table");
    assert_eq!(resolution_value(1), Some("native"));
    assert_eq!(resolution_value(4), Some("4x"));
    assert_eq!(resolution_value(0), None);
    assert_eq!(resolution_value(5), None);
}

#[test]
fn the_system_page_shows_the_internal_resolution_with_its_lines_and_the_value_of_the_system() {
    let dir = temp("resolution-system");
    std::fs::write(
        dir.join("systems/dc.toml"),
        "[display]\ninternal_resolution = \"3x\"\n",
    )
    .expect("the file");
    let config = config_in(&dir, None);
    let catalog = catalog();
    let dc = place(&catalog, "dc");
    let page = system_page(
        &config,
        &catalog,
        dc,
        MachineClass::Pc,
        Some(&panel(2_160)),
        &Offers::default(),
    )
    .expect("a page");
    let labels: Vec<_> = page.rows.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(labels, ["Controller type", RESOLUTION_LABEL]);
    let row = &page.rows[1];
    assert_eq!(row.help, RESOLUTION_HELP);
    assert_eq!(row.source, UiLevel::System);
    assert!(row.live);
    assert!(row.scopes.system && !row.scopes.game && !row.scopes.global);
    assert_eq!(core_row(row.key), Some(CoreRow::SystemResolution(dc)));
    assert!(matches!(row.value, SettingValue::Choice { index: 2, .. }));
    assert_eq!(
        values(row),
        [
            value("Native", "480 lines", None),
            value("2x", "960 lines", None),
            value("3x", "1440 lines", None),
            value("4x", "1920 lines", None),
        ]
    );
    let SettingValue::Choice { options, .. } = &row.value else {
        panic!("a choice")
    };
    let helps: Vec<_> = options.iter().map(|o| o.help.as_str()).collect();
    assert_eq!(helps, RESOLUTION_VALUE_HELPS);
    assert!(
        system_page(
            &config,
            &catalog,
            dc,
            MachineClass::Pi4,
            None,
            &Offers::default()
        )
        .is_none(),
        "no row and no page on a Pi 4"
    );
}

#[test]
fn a_value_the_screen_cannot_show_is_greyed_with_its_reason() {
    let dir = temp("resolution-reasons");
    let catalog = catalog();
    let dc = place(&catalog, "dc");
    let config = config_in(&dir, None);
    let crt = MonitorKind::Crt { ranges: Vec::new() };
    let tv = MonitorKind::Tv {
        standard: neptron_types::TvStandard::Pal,
    };
    let row = |config: &Config, monitor: &MonitorKind| {
        system_page(
            config,
            &catalog,
            dc,
            MachineClass::Pc,
            Some(monitor),
            &Offers::default(),
        )
        .expect("a page")
        .rows[1]
            .clone()
    };
    for tube in [&crt, &tv] {
        assert_eq!(
            values(&row(&config, tube)),
            [
                value("Native", "480 lines", None),
                value("2x", "960 lines", Some(NATIVE_ON_TUBE)),
                value("3x", "1440 lines", Some(NATIVE_ON_TUBE)),
                value("4x", "1920 lines", Some(NATIVE_ON_TUBE)),
            ]
        );
    }
    assert_eq!(
        values(&row(&config, &panel(1_080))),
        [
            value("Native", "480 lines", None),
            value("2x", "960 lines", None),
            value("3x", "1440 lines", Some(MORE_THAN_SCREEN_LINES)),
            value("4x", "1920 lines", Some(MORE_THAN_SCREEN_LINES)),
        ]
    );
    std::fs::write(
        dir.join("systems/dc.toml"),
        "[display]\nscanlines = \"on\"\n",
    )
    .expect("the file");
    let config = config_in(&dir, None);
    let reasons: Vec<_> = values(&row(&config, &panel(2_160)))
        .into_iter()
        .map(|(_, _, reason)| reason)
        .collect();
    let scanlines = Some(NATIVE_WITH_SCANLINES.to_owned());
    assert_eq!(
        reasons,
        [None, scanlines.clone(), scanlines.clone(), scanlines],
        "the scanlines of the system"
    );
}

#[test]
fn the_game_options_page_starts_with_the_internal_resolution_of_the_game() {
    let dir = temp("resolution-game");
    std::fs::write(
        dir.join("systems/dc.toml"),
        "[display]\ninternal_resolution = \"2x\"\n",
    )
    .expect("the file");
    let catalog = catalog();
    let core = catalog.core_for("dc").expect("the core");
    let config = config_in(&dir, Some("dc"));
    let monitor = panel(2_160);
    let page = game_options_page(
        &config,
        core,
        "dc",
        MachineClass::Pc,
        &[],
        Some(&monitor),
        &Offers::default(),
    );
    let row = &page.rows[0];
    assert_eq!(row.label, RESOLUTION_LABEL);
    assert_eq!(core_row(row.key), Some(CoreRow::GameResolution));
    assert_eq!(row.source, UiLevel::System);
    assert!(row.scopes.system && row.scopes.game && !row.scopes.global);
    assert!(matches!(row.value, SettingValue::Choice { index: 1, .. }));
    assert!(row.is_enabled());

    std::fs::write(
        dir.join("games/dc/Game.toml"),
        "[display]\ninternal_resolution = \"4x\"\n",
    )
    .expect("the file");
    let config = config_in(&dir, Some("dc"));
    let page = game_options_page(
        &config,
        core,
        "dc",
        MachineClass::Pc,
        &[],
        Some(&monitor),
        &Offers::default(),
    );
    assert_eq!(page.rows[0].source, UiLevel::Game);
    assert!(matches!(
        page.rows[0].value,
        SettingValue::Choice { index: 3, .. }
    ));
    assert!(game_options_shown(core, "dc", MachineClass::Pc));
    assert!(!game_options_shown(core, "dc", MachineClass::Pi4));
    let page = game_options_page(
        &config,
        core,
        "dc",
        MachineClass::Pi4,
        &[],
        None,
        &Offers::default(),
    );
    assert!(page.rows.is_empty(), "no row on a class with limit 1");
}

#[test]
fn a_wanted_scale_that_the_core_does_not_offer_shows_the_largest_below_it() {
    let dir = temp("resolution-not-offered");
    std::fs::write(
        dir.join("systems/psx.toml"),
        "[display]\ninternal_resolution = \"3x\"\n",
    )
    .expect("the file");
    let config = config_in(&dir, None);
    let catalog = catalog();
    let page = system_page(
        &config,
        &catalog,
        place(&catalog, "psx"),
        MachineClass::Pc,
        None,
        &Offers::default(),
    )
    .expect("a page");
    let row = &page.rows[1];
    assert_eq!(
        values(row),
        [
            value("Native", "240 lines", None),
            value("2x", "480 lines", None),
            value("4x", "960 lines", None),
        ]
    );
    assert!(matches!(row.value, SettingValue::Choice { index: 1, .. }));
}

#[test]
fn the_game_options_page_takes_the_game_then_the_system_then_the_machine_default() {
    let dir = temp("game-options");
    let catalog = catalog();
    let core = catalog.core_for("neogeo").expect("the core");
    let config = config_in(&dir, Some("neogeo"));
    let page = game_options_page(
        &config,
        core,
        "neogeo",
        MachineClass::Pi3,
        &[],
        None,
        &Offers::default(),
    );
    let row = &page.rows[0];
    assert_eq!(row.source, UiLevel::Default);
    assert!(
        matches!(row.value, SettingValue::Choice { index: 1, .. }),
        "the Pi 3 default"
    );
    assert_eq!(
        row.unavailable.as_deref(),
        Some(NOT_USED_BY_GAME),
        "nothing declared"
    );
    assert!(!row.live, "a restart option");

    std::fs::write(
        dir.join("systems/neogeo.toml"),
        "[core.arc]\narc-bios = \"aes\"\n",
    )
    .expect("the file");
    std::fs::write(
        dir.join("games/neogeo/Game.toml"),
        "[core.arc]\narc-bios = \"set\"\n",
    )
    .expect("the file");
    let config = config_in(&dir, Some("neogeo"));
    let page = game_options_page(
        &config,
        core,
        "neogeo",
        MachineClass::Pc,
        &[],
        None,
        &Offers::default(),
    );
    assert_eq!(page.rows[0].source, UiLevel::Game);
    assert!(matches!(
        page.rows[0].value,
        SettingValue::Choice { index: 0, .. }
    ));

    std::fs::write(
        dir.join("games/neogeo/Game.toml"),
        "[core.arc]\narc-bios = \"unknown\"\n",
    )
    .expect("the file");
    let config = config_in(&dir, Some("neogeo"));
    let page = game_options_page(
        &config,
        core,
        "neogeo",
        MachineClass::Pc,
        &[],
        None,
        &Offers::default(),
    );
    assert_eq!(
        page.rows[0].source,
        UiLevel::System,
        "a value the page does not offer gives way"
    );
}

/// The characters of a line of the help box of a page in portrait.
const PORTRAIT_HELP_CHARS: u32 = 34;
/// The lines of the help box of a page.
const PORTRAIT_HELP_LINES: usize = 2;

#[test]
fn the_texts_fit_their_columns() {
    assert!(NONE_FOR_SYSTEM.chars().count() <= 24);
    assert!(NOT_USED_BY_GAME.chars().count() <= 24);
    assert!(GAME_OPTIONS_LABEL.chars().count() <= 21);
    assert!(RESOLUTION_LABEL.chars().count() <= 21);
    assert!(RESOLUTION_HELP.chars().count() <= 88);
    let portrait = neptron_ui::font::ADVANCE * PORTRAIT_HELP_CHARS;
    let lines: Vec<&str> = neptron_ui::text::wrap(RESOLUTION_HELP, portrait).collect();
    assert!(
        lines.len() <= PORTRAIT_HELP_LINES,
        "the help box of a portrait page: {lines:?}"
    );
    for reason in [
        NATIVE_ON_TUBE,
        NATIVE_WITH_SCANLINES,
        MORE_THAN_SCREEN_LINES,
    ] {
        assert!(reason.chars().count() <= 24, "{reason}");
    }
    let longest = "x".repeat(neptron_library::OPTION_LABEL_MAX_CHARS);
    assert!(restart_text(&longest).len() <= 120);
}

#[test]
fn a_launch_names_the_values_it_does_not_use() {
    let dir = temp("launch-lines");
    std::fs::write(
        dir.join("games/neogeo/Game.toml"),
        "[core.arc]\narc-skip = \"1\"\n",
    )
    .expect("the file");
    let config = config_in(&dir, Some("neogeo"));
    let catalog = catalog();
    let core = catalog.core_for("neogeo").expect("the core");
    let refused = [OptionError::UnknownKey {
        key: "arc-bios".to_owned(),
    }];
    let lines = launch_lines(
        core,
        "neogeo",
        MachineClass::Pc,
        &config,
        &refused,
        &Offers::default(),
    );
    assert_eq!(
        lines,
        [
            "core option arc-skip = 1 at the game level is ignored: the option is not on the Game options page"
        ],
        "an option for some games at its default gives no line when the game does not declare it"
    );
    std::fs::write(
        dir.join("games/neogeo/Game.toml"),
        "[core.arc]\narc-bios = \"aes\"\n",
    )
    .expect("the file");
    let chosen = config_in(&dir, Some("neogeo"));
    let lines = launch_lines(
        core,
        "neogeo",
        MachineClass::Pc,
        &chosen,
        &refused,
        &Offers::default(),
    );
    assert_eq!(
        lines,
        ["core option not used: the core has no option arc-bios"],
        "a value that the player chose keeps its line"
    );
    let unknown_value = [OptionError::UnknownValue {
        key: "arc-bios".to_owned(),
        value: "set".to_owned(),
    }];
    std::fs::remove_file(dir.join("games/neogeo/Game.toml")).expect("the file");
    let plain = config_in(&dir, Some("neogeo"));
    let lines = launch_lines(
        core,
        "neogeo",
        MachineClass::Pc,
        &plain,
        &unknown_value,
        &Offers::default(),
    );
    assert_eq!(
        lines,
        ["core option not used: option arc-bios has no value set"],
        "a value that the core does not list keeps its line"
    );
    let every_game = ARCADE.replace("some_games = true\n", "");
    let systems: Vec<DataSource<'_>> = SYSTEMS
        .iter()
        .map(|(name, text)| DataSource { name, text })
        .collect();
    let cores = [
        DataSource {
            name: "plain",
            text: PLAIN,
        },
        DataSource {
            name: "arc",
            text: &every_game,
        },
        DataSource {
            name: "con",
            text: CONSOLE,
        },
        DataSource {
            name: "tri",
            text: THREE_D,
        },
    ];
    let catalog = Catalog::from_sources(&systems, &cores).expect("the catalog");
    let core = catalog.core_for("neogeo").expect("the core");
    let lines = launch_lines(
        core,
        "neogeo",
        MachineClass::Pc,
        &plain,
        &refused,
        &Offers::default(),
    );
    assert_eq!(
        lines,
        ["core option not used: the core has no option arc-bios"],
        "an option that the core declares for every game keeps its line"
    );
}

/// A stored value that the files of the player no longer offer: the row
/// lists only the offered values and shows the default, a pick takes the
/// value at its place in the shorter list, and the launch logs once that
/// the default runs.
#[test]
fn a_value_that_the_files_do_not_offer_is_hidden_and_the_default_runs() {
    let dir = temp("offers");
    std::fs::write(
        dir.join("games/neogeo/Game.toml"),
        "[core.arc]\narc-bios = \"aes\"\n",
    )
    .expect("the file");
    let config = config_in(&dir, Some("neogeo"));
    let catalog = catalog();
    let core = catalog.core_for("neogeo").expect("the core");
    let mut offers = Offers::default();
    offers.limit("neogeo", "arc-bios", vec!["set".to_owned()]);
    let page = game_options_page(
        &config,
        core,
        "neogeo",
        MachineClass::Pc,
        &[],
        None,
        &offers,
    );
    let row = &page.rows[0];
    let SettingValue::Choice { index, options } = &row.value else {
        panic!("{:?}", row.value);
    };
    let labels: Vec<&str> = options.iter().map(|o| o.label.as_str()).collect();
    assert_eq!(labels, ["Set"]);
    assert_eq!((*index, row.source), (0, UiLevel::Default));
    assert_eq!(
        picked(core, "neogeo", 0, 0, &offers),
        Some(("arc-bios".to_owned(), "set".to_owned()))
    );
    assert_eq!(picked(core, "neogeo", 0, 1, &offers), None);
    let lines = launch_lines(core, "neogeo", MachineClass::Pc, &config, &[], &offers);
    assert_eq!(
        lines,
        ["core option arc-bios = aes at the game level is ignored: \
          the files of the player do not offer this value, so the default runs"]
    );
    let neogeo = place(&catalog, "neogeo");
    let page =
        system_page(&config, &catalog, neogeo, MachineClass::Pc, None, &offers).expect("a page");
    let bios = page
        .rows
        .iter()
        .find(|r| r.label == "BIOS")
        .expect("the row");
    let SettingValue::Choice { options, .. } = &bios.value else {
        panic!("{:?}", bios.value);
    };
    assert_eq!(options.len(), 1, "the system page lists the offered values");
    // The stored value stays: it runs again when its file is back.
    assert_eq!(
        std::fs::read_to_string(dir.join("games/neogeo/Game.toml")).expect("the file"),
        "[core.arc]\narc-bios = \"aes\"\n"
    );
    assert!(
        config
            .core_values(Level::Game, "arc")
            .iter()
            .any(|(k, v)| k == "arc-bios" && v == "aes")
    );
    let mut all = Offers::default();
    all.limit(
        "neogeo",
        "arc-bios",
        vec!["set".to_owned(), "aes".to_owned()],
    );
    let lines = launch_lines(core, "neogeo", MachineClass::Pc, &config, &[], &all);
    assert!(lines.is_empty(), "{lines:?}");
}
