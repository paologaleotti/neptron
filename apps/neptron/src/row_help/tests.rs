use neptron_input::{DeviceIdentity, MapKind, PadInfo, Roster, RosterEntry};
use neptron_library::{Catalog, MachineClass, Source as DataSource};
use neptron_session::DiscState;
use neptron_settings::{DisplayClass, Level, Storage, Value};
use neptron_video::{Phase, SafeReason};

use super::*;
use crate::controls_page::{CONTROLS_LABEL, CONTROLS_PAGE, LAYOUT_LABEL, PlayerPad, controls_page};
use crate::core_pages::{NONE_YET, RESOLUTION_LABEL, systems_page};
use crate::display::Detected;
use crate::network::{NameInfo, NetworkInfo};
use crate::pad_page::{PageOf, pad_page, pad_page_rows};
use crate::pages::{
    FormatRow, Names, Scope, advanced_page, audio_page, display_page, input_page, library_page,
    network_page, port_label, quick_menu_page, safe_mode_rows, system_page, video_page,
};
use crate::presets::Presets;
use crate::storage::FormatOffer;

/// The rows that have no help line: the placeholder of a Systems panel
/// with no system, the Internal resolution of a system, whose help is in
/// the help of each option, the Kind of a controller, which names it, and
/// the Controls of a game with their Layout, which say what they are. The
/// rows of the options of a core have the texts of the core file, and do
/// not show on the pages that [`real_pages`] builds.
const NO_HELP: [&str; 5] = [
    NONE_YET,
    RESOLUTION_LABEL,
    crate::pad_page::KIND_LABEL,
    CONTROLS_LABEL,
    LAYOUT_LABEL,
];

/// True for a row of [`NO_HELP`], and for the row of a control of a pad:
/// its place and its input say what it is.
fn has_no_help(row: &neptron_ui::snapshot::MenuItem) -> bool {
    NO_HELP.contains(&row.label.as_str()) || row.pad.is_some()
}

/// True for the test of the controller on the Controls page, which has no
/// help box. The same row on the page of a controller has its help line.
fn is_test_of_a_game(page: &SettingsPage, row: &neptron_ui::snapshot::MenuItem) -> bool {
    page.page == Some(CONTROLS_PAGE) && row.label == crate::pad_page::TEST_LABEL
}

fn config() -> Config {
    Config::load(&Storage::new("/nonexistent/config"), None).0
}

fn names<'a>(presets: &'a Presets, detected: &'a Detected, class: DisplayClass) -> Names<'a> {
    Names {
        presets,
        detected,
        choices: None,
        judging: false,
        scope: Scope::EveryGame,
        class,
        outputs: &[],
        video: None,
    }
}

fn pad(name: &str) -> RosterEntry {
    RosterEntry {
        pad: PadInfo {
            identity: DeviceIdentity(1),
            path: DeviceIdentity(2),
            name: name.to_owned(),
        },
        present: true,
        map: MapKind::Known,
    }
}

const SYSTEM: &str =
    "format = 1\nfolder = \"psx\"\naliases = []\nname = \"PlayStation\"\nextensions = [\"cue\"]\n";

const CORE: &str = r#"format = 1
id = "con"
name = "Con"
library = "con.so"
systems = ["psx"]
licence = "MIT"
pad_device = { id = 517, name = "DualShock" }

[internal_resolution]
option = "con_scale"
native_lines = 240
values = { 1 = "1x", 2 = "2x" }
"#;

fn catalog() -> Catalog {
    Catalog::from_sources(
        &[DataSource {
            name: "psx",
            text: SYSTEM,
        }],
        &[DataSource {
            name: "con",
            text: CORE,
        }],
    )
    .expect("the test catalog")
}

/// Every page of the help table as the app builds it, with each variant of
/// its rows: a CRT, a TV with PAL, a flat panel, safe mode after failed
/// boots, a game, a board as the video output of a Pi, the share on with
/// a name for the next start and a clash,
/// each pad page with and without a pad, extra pads, a format offer, and a
/// system with an analog pad.
fn real_pages() -> Vec<SettingsPage> {
    let mut config = config();
    config
        .set(Level::Global, DISPLAY_TV, Value::Text("pal".to_owned()))
        .expect("PAL");
    let presets = Presets::default();
    let detected = Detected {
        outputs: vec!["VGA-1".to_owned()],
        ..Detected::default()
    };
    let mut pages = Vec::new();
    for class in [DisplayClass::Crt, DisplayClass::Tv, DisplayClass::FlatPanel] {
        let names = names(&presets, &detected, class);
        for in_game in [false, true] {
            let mut display = display_page(&config, names, in_game);
            display
                .rows
                .extend(safe_mode_rows(Phase::Safe(SafeReason::FailedBoots)));
            pages.push(display);
        }
        pages.push(video_page(&config, names));
        let board = crate::pages::VideoMenu {
            entries: Vec::new(),
            power: true,
            blocked: None,
            interlace: Some(true),
            board: None,
        };
        pages.push(display_page(
            &config,
            crate::pages::Names {
                video: Some(&board),
                ..names
            },
            false,
        ));
        let discs = Some(DiscState {
            count: 2,
            index: 0,
            tray_open: false,
        });
        let mut quick = quick_menu_page(&config, names, discs, Some("DualShock"), true);
        crate::state_pages::place_quick_rows(
            &mut quick,
            crate::state_pages::quick_rows(&config, names, None, None),
        );
        pages.push(quick);
    }
    let names = names(&presets, &detected, DisplayClass::Crt);
    pages.push(audio_page(&config, names));
    pages.push(advanced_page(&config, names));
    pages.push(library_page(false, false));
    let mut roster = Roster::new();
    for (port, name) in [(0, "Pad A"), (1, "Pad B"), (5, "Pad F")] {
        roster.set(port, Some(pad(name))).expect("a port");
    }
    pages.push(input_page(&config, names, &roster, &[None; 8]));
    for port in 0..neptron_input::MAX_PORTS {
        let label = port_label(port);
        let pad = roster.get(port).map(|entry| PageOf {
            entry,
            map: neptron_input::PadMap::Known,
            kind: neptron_input::ControllerKind::Gamepad,
            facts: neptron_input::PadFacts::default(),
        });
        pages.push(pad_page_rows(
            pad_page(port),
            &label,
            pad.as_ref(),
            (false, true),
        ));
    }
    let (layouts, _) = crate::layouts::parse(include_str!("../../../../data/input/layouts.toml"));
    for kind in neptron_input::KINDS {
        let pad = PlayerPad {
            name: "Pad A",
            kind,
        };
        pages.push(controls_page(&config, layouts.first(), Some(pad), None));
    }
    pages.push(controls_page(&config, None, None, None));
    let record = neptron_platform::parse_name_record(
        "version = 1\nname = \"custom\"\nautomatic = \"neptron-1234\"\nsource = \"pi-serial\"\n",
    )
    .expect("a record");
    let name = NameInfo {
        record: Some(record),
        conflict: true,
    };
    let network = NetworkInfo::Known {
        status: neptron_platform::NetworkStatus {
            host_name: Some("custom".to_owned()),
            addresses: vec![neptron_platform::PortAddress {
                port: "eth0".to_owned(),
                ipv4: std::net::Ipv4Addr::new(192, 168, 1, 20),
            }],
        },
        share_on: true,
    };
    pages.push(network_page(&config, names, Some(&network), &name));
    let offer = FormatOffer {
        device: "/dev/sda4".to_owned(),
        start: 10240,
        sectors: 110_546_944,
        kind: "7".to_owned(),
    };
    pages.push(system_page(false, true, Some(&offer), FormatRow::Offered));
    let catalog = catalog();
    pages.push(systems_page(&catalog, MachineClass::Pc));
    pages.extend(crate::core_pages::system_page(
        &config,
        &catalog,
        0,
        MachineClass::Pc,
        None,
        &neptron_library::Offers::default(),
    ));
    for page in &mut pages {
        add_row_helps(&config, page);
    }
    pages
}

#[test]
fn every_row_of_every_real_page_has_a_help_line_or_is_named_as_one_with_none() {
    for page in real_pages() {
        for row in &page.rows {
            assert!(
                !row.help.is_empty() || has_no_help(row) || is_test_of_a_game(&page, row),
                "{:?} {}: no help line",
                page.page,
                row.label
            );
        }
    }
}

/// The rows of a pad page with an icon. Its other rows list the buttons
/// of the pad: data, with no icon.
const PAD_PAGE_ICON_ROWS: [&str; 4] = [
    crate::pad_page::TEST_LABEL,
    crate::pad_page::KIND_LABEL,
    crate::pad_page::MAP_BUTTONS_LABEL,
    crate::pad_page::RESET_LAYOUT_LABEL,
];

/// True for a row that has no icon on purpose: the placeholder of a Systems
/// panel with no system, and a button row of a pad page. The BIOS files
/// page, the slot pages and the option lists of a pick have no icons, and
/// [`real_pages`] builds none of them.
fn has_no_icon(page: &SettingsPage, row: &neptron_ui::snapshot::MenuItem) -> bool {
    let pad_page = page.page.and_then(crate::pad_page::port_of_page).is_some();
    row.label == NONE_YET || (pad_page && !PAD_PAGE_ICON_ROWS.contains(&row.label.as_str()))
}

#[test]
fn every_row_of_every_real_page_has_an_icon_but_the_data_rows() {
    for page in real_pages() {
        for row in &page.rows {
            assert_eq!(
                row.icon.is_some(),
                !has_no_icon(&page, row),
                "{:?} {}",
                page.page,
                row.label
            );
        }
    }
}

/// The landscape label column holds [`LABEL_CHARS_MIN`] characters of the
/// fixed-width font, so a label of that length or less takes one line.
/// The rows of safe mode are not rows of the page itself: `Try my settings
/// again` wraps there by design.
#[test]
fn every_label_of_the_display_page_fits_one_line_in_landscape() {
    use neptron_ui::metrics::LABEL_CHARS_MIN;
    let safe: Vec<String> = safe_mode_rows(Phase::Safe(SafeReason::FailedBoots))
        .into_iter()
        .map(|row| row.label)
        .collect();
    let pages: Vec<_> = real_pages()
        .into_iter()
        .filter(|page| page.is_for(neptron_ui::screens::DISPLAY_PAGE))
        .collect();
    assert!(!pages.is_empty());
    for page in &pages {
        for row in page.rows.iter().filter(|row| !safe.contains(&row.label)) {
            assert!(
                row.label.chars().count() <= LABEL_CHARS_MIN as usize,
                "{:?} wraps beside the icon",
                row.label
            );
        }
    }
    assert!(
        pages
            .iter()
            .flat_map(|page| &page.rows)
            .any(|row| row.label == "Orientation")
    );
}

/// The labels of the icon table of the scene fixtures that no page of the
/// test builds: the BIOS option of the Neo Geo core, which the test catalog
/// does not have, and the row after a load of a state.
const FIXTURE_LABELS_OFF_THE_REAL_PAGES: [&str; 2] = ["BIOS", "Undo load"];

#[test]
fn the_scene_fixtures_give_each_row_the_icon_of_the_real_row() {
    let mut pages = real_pages();
    pages.push(crate::pages::position_choice_page());
    let (presets, detected) = (Presets::default(), Detected::default());
    let name = NameInfo {
        record: None,
        conflict: false,
    };
    pages.push(network_page(
        &config(),
        names(&presets, &detected, DisplayClass::Crt),
        None,
        &name,
    ));
    let rows = || pages.iter().flat_map(|page| page.rows.iter());
    for row in rows() {
        if let Some(icon) = neptron_ui::screens::fixture_row_icon(&row.label) {
            assert_eq!(row.icon, Some(icon), "{}", row.label);
        }
    }
    let missing: Vec<&str> = neptron_ui::screens::fixture_row_labels()
        .filter(|label| {
            !rows().any(|row| row.label == *label)
                && !FIXTURE_LABELS_OFF_THE_REAL_PAGES.contains(label)
        })
        .collect();
    assert!(
        missing.is_empty(),
        "the fixtures give these labels an icon, and no real page has them: {missing:?}"
    );
}

#[test]
fn every_line_of_the_help_table_is_on_a_real_page() {
    let config = config();
    let pages = real_pages();
    for (on, which, help) in HELPS {
        let found = pages.iter().any(|page| {
            page.page.is_some_and(|id| on.holds(id))
                && page
                    .rows
                    .iter()
                    .any(|row| which.matches(setting_of(&config, row), row) && row.help == help)
        });
        assert!(found, "{on:?} {which:?}: on no real page");
    }
}

#[test]
fn the_pages_hold_the_rows_that_the_variants_add() {
    let labels: Vec<String> = real_pages()
        .iter()
        .flat_map(|p| p.rows.iter().map(|r| r.label.clone()))
        .collect();
    for label in [
        "60 Hz games",
        "Picture shape",
        KEEP_PICTURE_LABEL,
        TRY_SETTINGS_LABEL,
        EXTRA_PAD_LABEL,
        NEXT_NAME_LABEL,
        NAME_WARNING_LABEL,
        LOCAL_NAME_LABEL,
        SHARE_PASSWORD_LABEL,
        FORMAT_SHARE_LABEL,
        DISC_LABEL,
        PAD_TYPE_LABEL,
        "PlayStation",
    ] {
        assert!(labels.iter().any(|l| l == label), "{label}");
    }
}

#[test]
fn the_volume_says_this_game_in_the_quick_menu_only() {
    let config = config();
    let (presets, detected) = (Presets::default(), Detected::default());
    let names = names(&presets, &detected, DisplayClass::Crt);
    let volume = |page: &SettingsPage| {
        page.rows
            .iter()
            .find(|r| setting_of(&config, r) == Some(AUDIO_VOLUME))
            .map(|r| r.help.clone())
    };
    let mut audio = audio_page(&config, names);
    add_row_helps(&config, &mut audio);
    assert_eq!(volume(&audio).as_deref(), Some(help::VOLUME));
    let mut quick = quick_menu_page(&config, names, None, None, false);
    add_row_helps(&config, &mut quick);
    assert_eq!(volume(&quick).as_deref(), Some(help::GAME_VOLUME));
}

#[test]
fn a_row_with_its_own_help_keeps_it_and_the_placeholder_gets_none() {
    let config = config();
    let mut machine = system_page(false, true, None, FormatRow::Offered);
    machine.rows[0].help = "Its own help.".to_owned();
    add_row_helps(&config, &mut machine);
    assert_eq!(machine.rows[0].help, "Its own help.");
    let empty = Catalog::from_sources(&[], &[]).expect("an empty catalog");
    let mut systems = systems_page(&empty, MachineClass::Pc);
    add_row_helps(&config, &mut systems);
    assert_eq!(systems.rows[0].label, NONE_YET);
    assert_eq!(systems.rows[0].help, "");
    let mut unloaded = SettingsPage::default();
    add_row_helps(&config, &mut unloaded);
    assert!(unloaded.rows.is_empty());
}

#[test]
fn a_row_of_the_app_with_the_key_of_a_setting_is_not_that_setting() {
    let config = config();
    let schema_row = display_page(
        &config,
        names(&Presets::default(), &Detected::default(), DisplayClass::Crt),
        false,
    )
    .rows
    .remove(0);
    assert_eq!(setting_of(&config, &schema_row), Some(DISPLAY_OUTPUT));
    let other = MenuItem::new(
        schema_row.key,
        "Player 1",
        SettingValue::Text(String::new()),
    );
    assert_eq!(setting_of(&config, &other), None);
    assert_eq!(row_help(&config, INPUT_PAGE, &other), Some(help::PLAYER));
}
