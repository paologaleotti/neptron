use std::path::Path;

use neptron_library::Source as DataSource;
use neptron_settings::Storage;

use super::*;
use crate::config::GameContext;

const SYSTEMS: [(&str, &str); 3] = [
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
values = [
  { value = "set", label = "Set" },
  { value = "aes", label = "Home", help = "The home console." },
]
"#;

const CONSOLE: &str = "format = 1\nid = \"con\"\nname = \"Con\"\nlibrary = \"con.so\"\nsystems = [\"psx\"]\nlicence = \"MIT\"\npad_device = { id = 517, name = \"DualShock\" }\n";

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
    dir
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
    assert_eq!(core_row(SettingKey(ACTION_KEY_BASE + 5)), None);
    assert_eq!(core_row(SettingKey(4)), None);
    assert_eq!(system_of_page(PageId(SYSTEM_PAGE_FIRST + 2)), Some(2));
    assert_eq!(system_of_page(GAME_OPTIONS_PAGE), None);
}

#[test]
fn the_systems_panel_lists_each_system_with_something_to_set() {
    let catalog = catalog();
    let page = systems_page(&catalog);
    let rows: Vec<_> = page
        .rows
        .iter()
        .map(|r| (r.label.as_str(), r.opens_at))
        .collect();
    assert_eq!(
        rows,
        [
            ("Neo Geo", Some(UiLevel::System)),
            ("PlayStation", Some(UiLevel::System))
        ],
        "the NES core has no pad and no option"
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
    let page = systems_page(&empty);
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
    let page = system_page(&config, &catalog, neogeo, MachineClass::Pc).expect("a page");
    assert_eq!(page.title, "Neo Geo");
    let labels: Vec<_> = page.rows.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(labels, ["Controller", "BIOS"]);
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
        system_page(&config, &catalog, 0, MachineClass::Pc).is_none(),
        "the NES"
    );
    let psx = catalog
        .systems()
        .iter()
        .position(|s| s.folder == "psx")
        .expect("psx");
    let page = system_page(&config, &catalog, psx, MachineClass::Pc).expect("a page");
    let SettingValue::Choice { options, .. } = &page.rows[0].value else {
        panic!("a choice")
    };
    assert_eq!(options[0].label, "DualShock");
    assert!(page.rows[0].is_enabled());
}

#[test]
fn the_game_options_page_takes_the_game_then_the_system_then_the_machine_default() {
    let dir = temp("game-options");
    let catalog = catalog();
    let core = catalog.core_for("neogeo").expect("the core");
    let config = config_in(&dir, Some("neogeo"));
    let page = game_options_page(&config, core, "neogeo", MachineClass::Pi3, &[]);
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
    let page = game_options_page(&config, core, "neogeo", MachineClass::Pc, &[]);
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
    let page = game_options_page(&config, core, "neogeo", MachineClass::Pc, &[]);
    assert_eq!(
        page.rows[0].source,
        UiLevel::System,
        "a value the page does not offer gives way"
    );
}

#[test]
fn the_texts_fit_their_columns() {
    assert!(NONE_FOR_SYSTEM.chars().count() <= 24);
    assert!(NOT_USED_BY_GAME.chars().count() <= 24);
    assert!(GAME_OPTIONS_LABEL.chars().count() <= 21);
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
    let lines = launch_lines(core, "neogeo", MachineClass::Pc, &config, &refused);
    assert_eq!(
        lines,
        [
            "core option arc-skip = 1 at the game level is ignored: the option is not on the Game options page",
            "core option not used: the core has no option arc-bios",
        ]
    );
}
