//! The pages of the core options (`docs/spec/core-options.md`): the Game
//! options page of the quick menu, the Systems panel and the page of each
//! system, and what a launch logs about the values. The texts of a row come
//! from the core file; the values from the settings and the defaults.

use neptron_library::arcade::NEO_GEO_BIOS_OPTION;
use neptron_library::{
    Catalog, CoreDef, InternalResolution, MachineClass, Offers, ShownOption, ShownValue, SystemDef,
};
use neptron_session::{CoreOption, OptionError};
use neptron_settings::{
    DISPLAY_INTERNAL_RESOLUTION, DISPLAY_SCANLINES, INPUT_PAD_TYPE, INTERNAL_RESOLUTIONS, Level,
    Resolved, Source, Value, internal_resolution_scale,
};
use neptron_types::{MonitorKind, ScanlineMode};
use neptron_ui::icons::Icon;
use neptron_ui::screens::SYSTEMS_PAGE;
use neptron_ui::snapshot::{
    ChoiceOption, Level as UiLevel, MenuItem, PageId, Scopes, SettingKey, SettingValue,
    SettingsPage,
};
use neptron_video::{INTERNAL_SCALE_LIMIT, ScaleReason, value_reason};

use crate::config::Config;
use crate::pages::{
    ACTION_KEY_BASE, ANALOG_PAD_HELP, DIGITAL_PAD_HELP, DIGITAL_PAD_LABEL, PAD_NOT_FOR_SYSTEM,
};

/// The Game options page of the quick menu.
pub const GAME_OPTIONS_PAGE: PageId = PageId(0x0203);

/// The page of the first system of the catalog under the Systems panel.
/// The systems that follow have the next ids.
pub const SYSTEM_PAGE_FIRST: u32 = 0x0300;

/// The most systems that have a page.
const SYSTEM_PAGES_MAX: u32 = 0x0100;

/// The key of the row of the first shown option of the Game options page.
/// The options that follow have the next keys.
pub const GAME_OPTION_KEY_FIRST: u32 = 0x0002_0000;

/// The key of the first row of the page of the first system: its
/// Controller. Its shown options follow; each system has
/// [`SYSTEM_KEYS`] keys.
pub const SYSTEM_KEY_FIRST: u32 = 0x0003_0000;

/// The keys of the page of one system.
pub const SYSTEM_KEYS: u32 = 0x0100;

/// The label of the row of the quick menu that opens the Game options
/// page, and the title of that page.
pub const GAME_OPTIONS_LABEL: &str = "Game options";

/// The reason that the Game options row is disabled: the core shows no
/// option on this system.
pub const NONE_FOR_SYSTEM: &str = "None for this system";

/// The reason that a row of the Game options page is disabled: the core
/// does not declare its key in this game, or hides it.
pub const NOT_USED_BY_GAME: &str = "Not used by this game";

/// The label of the information row of the Systems panel when no system has
/// a page.
pub const NONE_YET: &str = "None yet";

/// The title of the notice after a change that needs a restart.
pub const RESTART_TITLE: &str = "Restart the game now?";

/// The button of the notice that restarts the game.
pub const RESTART_LABEL: &str = "Restart";

/// The button of the notice that keeps the game running.
pub const LATER_LABEL: &str = "Later";

/// The row number of the Game options row of the quick menu.
pub const GAME_OPTIONS_ROW: u32 = 24;

/// The row number of the first system of the Systems panel.
const SYSTEM_ROW_FIRST: u32 = 0x0100;

/// The key of the Internal resolution row of the Game options page: out of
/// the places of the shown options, so their keys do not move.
pub const GAME_RESOLUTION_KEY: u32 = GAME_OPTION_KEY_FIRST + 0xFFFF;

/// The row of the Internal resolution in the block of keys of a system: the
/// last one, out of the places of the shown options.
const SYSTEM_RESOLUTION_ROW: u32 = SYSTEM_KEYS - 1;

/// The label of the Internal resolution row.
pub const RESOLUTION_LABEL: &str = "Internal resolution";

/// The help of the Internal resolution row.
pub const RESOLUTION_HELP: &str = "Native: the lines of the console. Higher: sharper 3D, slower.";

/// The help of each value of the Internal resolution row, for the scales 1
/// to 4.
pub const RESOLUTION_VALUE_HELPS: [&str; 4] = [
    "The picture of the real console, line for line.",
    "Two times the lines of the console. Sharper 3D, more work for the graphics card.",
    "Three times the lines of the console. Sharper 3D, more work for the graphics card.",
    "Four times the lines of the console. Sharper 3D, more work for the graphics card.",
];

/// The labels of the values of the Internal resolution row, for the scales
/// 1 to 4.
pub const RESOLUTION_VALUE_LABELS: [&str; 4] = ["Native", "2x", "3x", "4x"];

/// The reason that a value above Native is not available: the monitor of
/// the run is a CRT or a TV.
pub const NATIVE_ON_TUBE: &str = "Native on a CRT or TV";

/// The reason that a value above Native is not available: the scanlines of
/// the page are on, on a flat panel.
pub const NATIVE_WITH_SCANLINES: &str = "Native with scanlines";

/// The reason that a value is not available: the largest mode of the panel
/// has fewer lines than the value gives.
pub const MORE_THAN_SCREEN_LINES: &str = "More than screen lines";

/// What a row of the core option pages sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoreRow {
    /// The shown option with this place on the Game options page.
    GameOption(usize),
    /// The Controller of the system with this place in the catalog.
    SystemController(usize),
    /// The shown option `option` of the system `system` (places).
    SystemOption {
        /// The place of the system in the catalog.
        system: usize,
        /// The place of the option on the page of the system.
        option: usize,
    },
    /// The Internal resolution of the Game options page.
    GameResolution,
    /// The Internal resolution of the system with this place in the
    /// catalog.
    SystemResolution(usize),
}

/// The screen that the values of the Internal resolution row are for: the
/// monitor of the run and the scanline mode of the level of the page.
#[derive(Debug, Clone, Copy)]
pub struct RunScreen<'a> {
    /// The monitor of the run.
    pub monitor: &'a MonitorKind,
    /// The scanline mode of the level of the page.
    pub scanlines: ScanlineMode,
}

/// The text of the notice after a change of the option `label` that needs
/// a restart.
pub fn restart_text(label: &str) -> String {
    format!("{label} takes effect when the game starts again. The game writes its save first.")
}

/// The row that a key of the core option pages names, or `None` for any
/// other key.
pub fn core_row(key: SettingKey) -> Option<CoreRow> {
    let key = key.0;
    if key == GAME_RESOLUTION_KEY {
        return Some(CoreRow::GameResolution);
    }
    if (GAME_OPTION_KEY_FIRST..SYSTEM_KEY_FIRST).contains(&key) {
        return usize::try_from(key - GAME_OPTION_KEY_FIRST)
            .ok()
            .map(CoreRow::GameOption);
    }
    let offset = key.checked_sub(SYSTEM_KEY_FIRST)?;
    let system = offset / SYSTEM_KEYS;
    if system >= SYSTEM_PAGES_MAX {
        return None;
    }
    let system = usize::try_from(system).ok()?;
    match offset % SYSTEM_KEYS {
        0 => Some(CoreRow::SystemController(system)),
        SYSTEM_RESOLUTION_ROW => Some(CoreRow::SystemResolution(system)),
        row => Some(CoreRow::SystemOption {
            system,
            option: usize::try_from(row - 1).ok()?,
        }),
    }
}

/// The place in the catalog of the system of the page `page`, or `None` for
/// another page.
pub fn system_of_page(page: PageId) -> Option<usize> {
    let index = page.0.checked_sub(SYSTEM_PAGE_FIRST)?;
    (index < SYSTEM_PAGES_MAX)
        .then(|| usize::try_from(index).ok())
        .flatten()
}

/// The systems of the catalog that have a page on the machine class
/// `machine`, with their place in the catalog: the core names an analog
/// pad, shows an option on the system, or has an Internal resolution row.
pub fn settable_systems(
    catalog: &Catalog,
    machine: MachineClass,
) -> Vec<(usize, &SystemDef, &CoreDef)> {
    systems_where(catalog, |system, core| {
        has_options(system, core) || resolution_scales(core, machine).is_some()
    })
}

/// The ids of the systems that can have a page on some machine class, so
/// their files are read at the start.
pub fn settable_ids(catalog: &Catalog) -> Vec<String> {
    systems_where(catalog, |system, core| {
        has_options(system, core) || core.internal_resolution.is_some()
    })
    .into_iter()
    .map(|(_, system, _)| system.folder.clone())
    .collect()
}

/// The scales that the Internal resolution row of `core` lists on the
/// machine class `machine`: the scales of its table from 1 to the smaller
/// of 4 and the machine limit. `None` when the core has no table or offers
/// no scale above 1 there: then there is no row.
pub fn resolution_scales(core: &CoreDef, machine: MachineClass) -> Option<Vec<u8>> {
    let table = core.internal_resolution.as_ref()?;
    let top = table
        .machine_limit(machine)
        .map_or(INTERNAL_SCALE_LIMIT, |max| max.min(INTERNAL_SCALE_LIMIT));
    let mut scales: Vec<u8> = table
        .values
        .iter()
        .map(|(k, _)| *k)
        .filter(|k| (2..=top).contains(k))
        .collect();
    if scales.is_empty() {
        return None;
    }
    scales.insert(0, 1);
    Some(scales)
}

/// The value of `display.internal_resolution` for the scale `k`.
pub fn resolution_value(k: u8) -> Option<&'static str> {
    INTERNAL_RESOLUTIONS
        .iter()
        .copied()
        .find(|value| internal_resolution_scale(value) == Some(k))
}

/// The text of a reason that greys a value of the Internal resolution row.
pub fn resolution_reason(reason: ScaleReason) -> Option<&'static str> {
    match reason {
        ScaleReason::Tube => Some(NATIVE_ON_TUBE),
        ScaleReason::Scanlines => Some(NATIVE_WITH_SCANLINES),
        ScaleReason::PictureLines => Some(MORE_THAN_SCREEN_LINES),
        ScaleReason::NotOffered | ScaleReason::ScaleLimit | ScaleReason::MachineLimit => None,
    }
}

/// The scanline mode of the system `system` alone (its file, the global
/// file, the default), for the reasons of its page.
pub fn system_scanlines(config: &Config, system: &str) -> ScanlineMode {
    config
        .resolved_for_system(system, DISPLAY_SCANLINES)
        .and_then(|r| ScanlineMode::from_key(&r.value.to_string()))
        .unwrap_or(ScanlineMode::Off)
}

/// The Systems panel: one page row for each system that has a page, whose
/// page writes at the system level, or an information row.
pub fn systems_page(catalog: &Catalog, machine: MachineClass) -> SettingsPage {
    let mut rows: Vec<MenuItem> = settable_systems(catalog, machine)
        .into_iter()
        .filter_map(|(i, system, _)| {
            let n = u32::try_from(i).ok()?;
            Some(
                MenuItem::new(
                    SettingKey(ACTION_KEY_BASE + SYSTEM_ROW_FIRST + n),
                    &system.name,
                    SettingValue::Page(PageId(SYSTEM_PAGE_FIRST + n)),
                )
                .with_opens_at(UiLevel::System)
                .with_icon(Icon::System),
            )
        })
        .collect();
    if rows.is_empty() {
        rows.push(MenuItem::new(
            SettingKey(ACTION_KEY_BASE + SYSTEM_ROW_FIRST - 1),
            NONE_YET,
            SettingValue::Text(String::new()),
        ));
    }
    SettingsPage::new(SYSTEMS_PAGE, "Systems", rows)
}

/// The page of the system at place `index` of the catalog: its Controller,
/// its Internal resolution, and the shown options of its core, at the
/// system level. The values of the Internal resolution are greyed for
/// `monitor` with the scanlines of the system. A shown option lists the
/// values that `offers` allows. `None` for a place with no page.
pub fn system_page(
    config: &Config,
    catalog: &Catalog,
    index: usize,
    machine: MachineClass,
    monitor: Option<&MonitorKind>,
    offers: &Offers,
) -> Option<SettingsPage> {
    let (_, system, core) = settable_systems(catalog, machine)
        .into_iter()
        .find(|(i, _, _)| *i == index)?;
    let n = u32::try_from(index).ok()?;
    let first = SYSTEM_KEY_FIRST + n * SYSTEM_KEYS;
    let mut rows = vec![controller_row(config, system, core, SettingKey(first))];
    if let (Some(table), Some(scales)) =
        (&core.internal_resolution, resolution_scales(core, machine))
    {
        let screen = monitor.map(|monitor| RunScreen {
            monitor,
            scanlines: system_scanlines(config, &system.folder),
        });
        let resolved = config.resolved_for_system(&system.folder, DISPLAY_INTERNAL_RESOLUTION);
        let mut item = resolution_row(
            SettingKey(first + SYSTEM_RESOLUTION_ROW),
            table,
            &scales,
            resolved,
            screen,
        );
        item.scopes = Scopes {
            system: true,
            ..Scopes::NONE
        };
        rows.push(item);
    }
    let layer = config.system_layer(&system.folder);
    for ((key, shown), row) in core.shown_options(&system.folder).zip(first + 1..) {
        let user = [(
            layer.and_then(|l| l.core_value(&core.id, key)),
            UiLevel::System,
        )];
        let listed = Listed {
            system: &system.folder,
            key,
            offers,
        };
        let default = core.default_option(key, machine);
        let mut item = option_row(SettingKey(row), shown, listed, &user, default);
        item.scopes = Scopes {
            system: true,
            ..Scopes::NONE
        };
        rows.push(item);
    }
    Some(SettingsPage::new(
        PageId(SYSTEM_PAGE_FIRST + n),
        &system.name,
        rows,
    ))
}

/// The Controller row of the page of a system: `input.pad_type` of the
/// system, disabled for a core with no analog pad.
fn controller_row(
    config: &Config,
    system: &SystemDef,
    core: &CoreDef,
    key: SettingKey,
) -> MenuItem {
    let resolved = config.resolved_for_system(&system.folder, INPUT_PAD_TYPE);
    let digital = resolved
        .as_ref()
        .is_some_and(|r| r.value == Value::Text("digital".to_owned()));
    let analog_label = core
        .pad_device
        .as_ref()
        .map_or(crate::pages::ANALOG_PAD_LABEL, |pad| pad.name.as_str());
    let mut item = MenuItem::new(
        key,
        crate::pages::PAD_TYPE_LABEL,
        SettingValue::Choice {
            index: usize::from(digital),
            options: vec![
                ChoiceOption::new(analog_label).with_help(ANALOG_PAD_HELP),
                ChoiceOption::new(DIGITAL_PAD_LABEL).with_help(DIGITAL_PAD_HELP),
            ],
        },
    );
    item.source = match resolved.map(|r| r.source) {
        Some(Source::System) => UiLevel::System,
        _ => UiLevel::Default,
    };
    item.scopes = Scopes {
        system: true,
        ..Scopes::NONE
    };
    if core.pad_device.is_none() {
        item = item.unavailable(PAD_NOT_FOR_SYSTEM);
    }
    item.with_icon(Icon::Joystick)
}

/// The Game options page of the running game of `system`: the Internal
/// resolution and the shown options of `core`, at the game level, with the
/// values of the game and the system files. `declared` is what the core
/// declared: a key it does not declare, or hides, gives a disabled row.
/// The values of the Internal resolution are greyed for `monitor` with the
/// scanlines of the game. A shown option lists the values that `offers`
/// allows.
pub fn game_options_page(
    config: &Config,
    core: &CoreDef,
    system: &str,
    machine: MachineClass,
    declared: &[CoreOption],
    monitor: Option<&MonitorKind>,
    offers: &Offers,
) -> SettingsPage {
    let game = config.core_values(Level::Game, &core.id);
    let system_values = config.core_values(Level::System, &core.id);
    let value_of = |list: &[(String, String)], key: &str| {
        list.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
    };
    let mut rows = Vec::new();
    if let (Some(table), Some(scales)) =
        (&core.internal_resolution, resolution_scales(core, machine))
    {
        let screen = monitor.map(|monitor| RunScreen {
            monitor,
            scanlines: config.scanlines().map_or(ScanlineMode::Off, |s| s.mode),
        });
        let mut item = resolution_row(
            SettingKey(GAME_RESOLUTION_KEY),
            table,
            &scales,
            config.resolved(DISPLAY_INTERNAL_RESOLUTION),
            screen,
        );
        item.scopes = Scopes {
            system: true,
            game: true,
            global: false,
        };
        rows.push(item);
    }
    for ((key, shown), row) in core.shown_options(system).zip(GAME_OPTION_KEY_FIRST..) {
        let game_value = value_of(&game, key);
        let system_value = value_of(&system_values, key);
        let user = [
            (game_value.as_deref(), UiLevel::Game),
            (system_value.as_deref(), UiLevel::System),
        ];
        let listed = Listed {
            system,
            key,
            offers,
        };
        let mut item = option_row(
            SettingKey(row),
            shown,
            listed,
            &user,
            core.default_option(key, machine),
        );
        item.scopes = Scopes {
            system: true,
            game: true,
            global: false,
        };
        let used = declared.iter().any(|o| o.key() == key && o.is_visible());
        if !used {
            item = item.unavailable(NOT_USED_BY_GAME);
        }
        rows.push(item);
    }
    SettingsPage::new(GAME_OPTIONS_PAGE, GAME_OPTIONS_LABEL, rows)
}

/// True when the Game options page of `core` on `system` has a row on the
/// machine class `machine`: the Internal resolution or a shown option.
pub fn game_options_shown(core: &CoreDef, system: &str, machine: MachineClass) -> bool {
    core.shown_options(system).next().is_some() || resolution_scales(core, machine).is_some()
}

/// The row of the quick menu that opens the Game options page, disabled
/// when the page has no row on the system of the game.
pub fn game_options_row(shown: bool) -> MenuItem {
    let item = MenuItem::new(
        SettingKey(ACTION_KEY_BASE + GAME_OPTIONS_ROW),
        GAME_OPTIONS_LABEL,
        SettingValue::Page(GAME_OPTIONS_PAGE),
    )
    .with_icon(Icon::Options);
    if shown {
        item
    } else {
        item.unavailable(NONE_FOR_SYSTEM)
    }
}

/// The Internal resolution row: the values `scales` of `table` with their
/// lines and helps, the value of the player of `resolved` and its level,
/// and with `screen` the reason of each value that the screen cannot show.
/// A wanted value that the row does not list shows as the largest listed
/// value below it, as the session runs it.
fn resolution_row(
    key: SettingKey,
    table: &InternalResolution,
    scales: &[u8],
    resolved: Option<Resolved<'_>>,
    screen: Option<RunScreen<'_>>,
) -> MenuItem {
    let wanted = resolved
        .as_ref()
        .map_or(1, |r| crate::config::wanted_scale(&r.value.to_string()));
    let index = scales.iter().rposition(|k| *k <= wanted).unwrap_or(0);
    let options = scales
        .iter()
        .filter_map(|&k| {
            let place = usize::from(k).checked_sub(1)?;
            let lines = u32::from(k) * u32::from(table.native_lines);
            let option = ChoiceOption::new(*RESOLUTION_VALUE_LABELS.get(place)?)
                .with_detail(format!("{lines} lines"))
                .with_help(*RESOLUTION_VALUE_HELPS.get(place)?);
            let reason = screen
                .and_then(|s| value_reason(k, s.monitor, s.scanlines, table.native_lines))
                .and_then(resolution_reason);
            Some(match reason {
                Some(reason) => option.unavailable(reason),
                None => option,
            })
        })
        .collect();
    let mut item = MenuItem::new(
        key,
        RESOLUTION_LABEL,
        SettingValue::Choice { index, options },
    )
    .with_help(RESOLUTION_HELP)
    .with_icon(Icon::Resolution);
    item.source = match resolved.map(|r| r.source) {
        Some(Source::Game) => UiLevel::Game,
        Some(Source::System) => UiLevel::System,
        Some(Source::Global | Source::Default) | None => UiLevel::Default,
    };
    item.live = table.apply == neptron_library::Apply::Live;
    item
}

/// True when the system has a Controller or shows an option of its core.
fn has_options(system: &SystemDef, core: &CoreDef) -> bool {
    core.pad_device.is_some() || core.shown_options(&system.folder).next().is_some()
}

/// The systems of the catalog with a core, and their place, for which
/// `keep` is true.
fn systems_where(
    catalog: &Catalog,
    keep: impl Fn(&SystemDef, &CoreDef) -> bool,
) -> Vec<(usize, &SystemDef, &CoreDef)> {
    catalog
        .systems()
        .iter()
        .enumerate()
        .filter_map(|(i, system)| Some((i, system, catalog.core_for(&system.folder)?)))
        .filter(|(_, system, core)| keep(system, core))
        .collect()
}

/// Which values of a shown option a row lists: those of the option `key`
/// on `system` that `offers` allows.
#[derive(Debug, Clone, Copy)]
struct Listed<'a> {
    system: &'a str,
    key: &'a str,
    offers: &'a Offers,
}

/// The row of one shown option: the first user value of `user` that the
/// row lists, with its level, or the default of the core file. A stored
/// value that the row no longer lists shows as the default, as the launch
/// runs it.
fn option_row(
    key: SettingKey,
    shown: &ShownOption,
    listed: Listed<'_>,
    user: &[(Option<&str>, UiLevel)],
    default: Option<&str>,
) -> MenuItem {
    let values: Vec<&ShownValue> = shown
        .offered(listed.system, listed.key, listed.offers)
        .collect();
    let offered =
        |value: Option<&str>| value.and_then(|v| values.iter().position(|o| o.value == v));
    let (index, source) = user
        .iter()
        .find_map(|(value, level)| offered(*value).map(|i| (i, *level)))
        .unwrap_or((offered(default).unwrap_or(0), UiLevel::Default));
    let options = values
        .iter()
        .map(|v| {
            let help = if v.help.is_empty() {
                &shown.help
            } else {
                &v.help
            };
            ChoiceOption::new(&v.label).with_help(help)
        })
        .collect();
    let icon = if listed.key == NEO_GEO_BIOS_OPTION {
        Icon::File
    } else {
        Icon::Options
    };
    let mut item =
        MenuItem::new(key, &shown.label, SettingValue::Choice { index, options }).with_icon(icon);
    item.source = source;
    item.live = shown.apply == neptron_library::Apply::Live;
    item
}

/// The value of the shown option at `place` of `system` for a menu pick:
/// its key and the value of the core at `index` of the list of the row,
/// which holds the values that `offers` allows.
pub fn picked(
    core: &CoreDef,
    system: &str,
    place: usize,
    index: usize,
    offers: &Offers,
) -> Option<(String, String)> {
    let (key, shown) = core.shown_options(system).nth(place)?;
    let value = shown.offered(system, key, offers).nth(index)?;
    Some((key.to_owned(), value.value.clone()))
}

/// The lines that a launch logs about its option values: the user values
/// it ignored (one that `offers` does not allow among them), and the
/// values that the core did not take (a key that the core no longer
/// declares, or a value it does not list).
///
/// A shown option that the core file marks as declared for some games
/// (`some_games`) gives no line when the core does not declare its key
/// and the player chose no value for it: the core then runs the game
/// with its own default, which is the default of the file. A value that
/// the player chose keeps its line.
pub fn launch_lines(
    core: &CoreDef,
    system: &str,
    machine: MachineClass,
    config: &Config,
    refused: &[OptionError],
    offers: &Offers,
) -> Vec<String> {
    let game = config.core_values(Level::Game, &core.id);
    let system_values = config.core_values(Level::System, &core.id);
    let resolved = core.resolve_options(system, machine, &game, &system_values, offers);
    let chosen = |key: &str| {
        game.iter().chain(&system_values).any(|(k, v)| {
            k == key
                && !resolved
                    .ignored
                    .iter()
                    .any(|i| i.key == key && i.value == *v)
        })
    };
    let quiet = |e: &OptionError| match e {
        OptionError::UnknownKey { key } => {
            core.shown_options(system)
                .any(|(k, shown)| k == key && shown.some_games)
                && !chosen(key)
        }
        OptionError::UnknownValue { .. } => false,
    };
    let mut lines: Vec<String> = resolved.ignored.iter().map(ToString::to_string).collect();
    lines.extend(
        refused
            .iter()
            .filter(|e| !quiet(e))
            .map(|e| format!("core option not used: {e}")),
    );
    lines
}

#[cfg(test)]
mod tests;
