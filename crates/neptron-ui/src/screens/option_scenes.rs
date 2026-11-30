//! The scenes of the core options (`docs/spec/core-options.md`): the
//! Systems panel, the page of a system, the Game options page of the quick
//! menu and the restart notice.

use crate::frame::UiFrame;
use crate::input::UiAction;
use crate::metrics::Form;
use crate::snapshot::{
    ChoiceOption, Level, MenuItem, Notice, NoticeId, NoticeKind, PageId, Scopes, SettingKey,
    SettingValue, SettingsPage, Snapshot,
};
use crate::theme::Theme;

use super::scenes::{TO_SYSTEMS, in_game, quick_rows, with_systems};
use super::{QUICK_MENU_PAGE, SYSTEMS_PAGE, Screens};

/// The page of the Neo Geo under the Systems panel, as the app numbers it.
pub(super) const NEO_GEO_PAGE: PageId = PageId(0x0300);
/// The Game options page of the quick menu, as the app numbers it.
pub(super) const GAME_OPTIONS_PAGE: PageId = PageId(0x0203);
/// The BIOS row of the page of the Neo Geo.
pub(super) const BIOS: SettingKey = SettingKey(0x0003_0001);
/// The Dithering row of the Game options page.
pub(super) const DITHERING: SettingKey = SettingKey(0x0002_0000);
/// The restart text of the notice, with the longest label of a shown
/// option (21 characters).
pub(super) const RESTART_TEXT: &str = "Console logo at start takes effect when the game starts again. The game writes its save first.";

const SYSTEM_SCOPES: Scopes = Scopes {
    global: false,
    system: true,
    game: true,
};

/// The rows of the Systems panel: a page row for each system, whose page
/// writes at the system level.
pub(super) fn with_systems_panel() -> Snapshot {
    let mut snap = with_systems();
    let row = |key: u32, label: &str, page: u32| {
        MenuItem::new(
            SettingKey(0x0001_0100 + key),
            label,
            SettingValue::Page(PageId(page)),
        )
        .with_opens_at(Level::System)
    };
    snap.settings = SettingsPage::new(
        SYSTEMS_PAGE,
        "Systems",
        vec![
            row(0, "Neo Geo", NEO_GEO_PAGE.0),
            row(1, "PlayStation", NEO_GEO_PAGE.0 + 1),
        ],
    );
    snap
}

fn option_row(key: SettingKey, label: &str, index: usize, options: Vec<ChoiceOption>) -> MenuItem {
    let mut row = MenuItem::new(key, label, SettingValue::Choice { index, options });
    row.scopes = SYSTEM_SCOPES;
    row
}

/// The rows of the page of the Neo Geo: the Controller of a core with no
/// analog pad, and the BIOS, set for the system.
pub(super) fn neo_geo_rows() -> Vec<MenuItem> {
    let controller = option_row(
        SettingKey(0x0003_0000),
        "Controller",
        0,
        vec![
            ChoiceOption::new("Analog pad"),
            ChoiceOption::new("Digital pad"),
        ],
    )
    .unavailable("Not for this system");
    let mut bios = option_row(
        BIOS,
        "BIOS",
        4,
        vec![
            ChoiceOption::new("Set").with_help("The BIOS that the set names."),
            ChoiceOption::new("Arcade (EUR)"),
            ChoiceOption::new("Arcade (USA)"),
            ChoiceOption::new("Arcade (JAP)"),
            ChoiceOption::new("Home (EUR)").with_help("The home console: no coin, more lives."),
            ChoiceOption::new("Home (JAP)"),
            ChoiceOption::new("UniBIOS"),
        ],
    );
    bios.source = Level::System;
    vec![controller, bios]
}

/// The rows of the Game options page of a PlayStation game: a live option
/// set for this game, an option that needs a restart, and an option that
/// the core does not use in this game.
pub(super) fn game_option_rows() -> Vec<MenuItem> {
    let mut dithering = option_row(
        DITHERING,
        "Dithering",
        1,
        vec![
            ChoiceOption::new("On").with_help("The dot pattern of the console."),
            ChoiceOption::new("Off").with_help("Smooth colours, with bands."),
        ],
    );
    dithering.source = Level::Game;
    dithering.live = true;
    let logo = option_row(
        SettingKey(0x0002_0001),
        "Console logo at start",
        0,
        vec![ChoiceOption::new("Off"), ChoiceOption::new("On")],
    );
    let steady = option_row(
        SettingKey(0x0002_0002),
        "Steady 3D",
        0,
        vec![ChoiceOption::new("Off"), ChoiceOption::new("On")],
    )
    .unavailable("Not used by this game");
    vec![dithering, logo, steady]
}

/// The Systems panel.
pub(super) fn systems(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let snap = with_systems_panel();
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_SYSTEMS, frame);
    screens.update(&snap, &[], frame);
}

/// The page of the Neo Geo, opened from the Systems panel, with the focus
/// on the BIOS.
pub(super) fn system_page(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut snap = with_systems_panel();
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_SYSTEMS, frame);
    screens.update(&snap, &[UiAction::Accept], frame);
    snap.settings = SettingsPage::new(NEO_GEO_PAGE, "Neo Geo", neo_geo_rows());
    screens.update(&snap, &[], frame);
    screens.update(&snap, &[UiAction::Down], frame);
}

/// The quick menu of a game with the Game options row, opened on its page.
fn game_options_of(frame: &mut UiFrame, theme: &Theme, form: Form) -> (Screens, Snapshot) {
    let mut snap = in_game();
    let mut rows = quick_rows();
    rows.insert(
        2,
        MenuItem::new(
            SettingKey(0x0001_0040),
            "Game options",
            SettingValue::Page(GAME_OPTIONS_PAGE),
        ),
    );
    snap.settings = SettingsPage::new(QUICK_MENU_PAGE, "Quick menu", rows);
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &[], frame);
    screens.update(
        &snap,
        &[
            UiAction::Menu,
            UiAction::Down,
            UiAction::Down,
            UiAction::Accept,
        ],
        frame,
    );
    snap.settings = SettingsPage::new(GAME_OPTIONS_PAGE, "Game options", game_option_rows());
    screens.update(&snap, &[], frame);
    (screens, snap)
}

/// The Game options page of the quick menu.
pub(super) fn game_options(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let (mut screens, snap) = game_options_of(frame, theme, form);
    screens.update(&snap, &[UiAction::Down, UiAction::Down], frame);
}

/// The notice after a change of an option that needs a restart: `Later`
/// has the focus.
pub(super) fn restart_notice(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let (mut screens, mut snap) = game_options_of(frame, theme, form);
    snap.notices.push(restart_notice_of(NoticeId(1)));
    screens.update(&snap, &[], frame);
}

/// The notice that asks for the restart of the game.
pub(super) fn restart_notice_of(id: NoticeId) -> Notice {
    Notice::new(id, RESTART_TEXT, NoticeKind::Info)
        .with_title("Restart the game now?")
        .with_cancel("Later")
        .with_choice("Restart")
}
