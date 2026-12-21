//! The help line of each settings row: what the row does, in one short
//! sentence, for the help box of its page. Pure: the shell adds the lines
//! to a page after it builds it. The texts are in
//! [`neptron_ui::screens::row_help`], which the scenes of the UI use too. A
//! row that has a help line of its own, such as a BIOS file or a save state
//! slot, keeps it.

use neptron_settings::{
    AUDIO_OUTPUT, AUDIO_VOLUME, DISPLAY_FLICKER_FILTER, DISPLAY_INTERLACE, DISPLAY_MONITOR,
    DISPLAY_ORIENTATION, DISPLAY_OUTPUT, DISPLAY_REFRESH_POLICY, DISPLAY_ROTATION,
    DISPLAY_SCANLINE_STRENGTH, DISPLAY_SCANLINES, DISPLAY_SCANOUT, DISPLAY_SCREENSAVER,
    DISPLAY_SCREENSAVER_MINUTES, DISPLAY_STYLE, DISPLAY_TV, DISPLAY_TV_60HZ_GAMES,
    DISPLAY_TV_WIDTH, INPUT_MENU_HOLD_START_SECONDS, INPUT_PAD_TYPE, NETWORK_NAME,
};
use neptron_ui::screens::row_help as help;
use neptron_ui::screens::{
    ADVANCED_PAGE, AUDIO_PAGE, DISPLAY_PAGE, INPUT_PAGE, LIBRARY_PAGE, NETWORK_PAGE,
    QUICK_MENU_PAGE, SYSTEM_PAGE, SYSTEMS_PAGE, VIDEO_PAGE,
};
use neptron_ui::snapshot::{MenuItem, PageId, SettingValue, SettingsPage};

use crate::config::Config;
use crate::core_pages::{GAME_OPTIONS_LABEL, system_of_page};
use crate::pad_page::{
    LAYOUT_LABEL, MAP_BUTTONS_LABEL, PAD_LABEL, RESET_LAYOUT_LABEL, TEST_LABEL, port_of_page,
};
use crate::pages::{
    ADDRESS_LABEL, ADVANCED_LABEL, BIOS_FILES_LABEL, DISC_LABEL, EXTRA_PAD_LABEL,
    FORMAT_SHARE_LABEL, GRID_LABEL, KEEP_PICTURE_LABEL, KEYBOARD_LABEL, LOCAL_NAME_LABEL,
    NAME_IN_USE_LABEL, NAME_WARNING_LABEL, NEXT_NAME_LABEL, PAD_TYPE_LABEL, PICTURE_PAGE_LABEL,
    POSITION_LABEL, QUIT_LABEL, REBOOT_LABEL, RESCAN_LABEL, RESUME_LABEL, SETTINGS_LABEL,
    SHARE_LABEL, SHARE_PASSWORD_LABEL, SHARE_USER_LABEL, SHUT_DOWN_LABEL, TRY_SETTINGS_LABEL,
    UNIX_LABEL, WINDOWS_LABEL,
};

/// The pages a line of [`HELPS`] is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    /// One page.
    Page(PageId),
    /// The page of any controller.
    PadPage,
    /// The page of any system.
    SystemPage,
}

/// The row of a page that a line of [`HELPS`] is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    /// The row of the schema setting with this key.
    Setting(&'static str),
    /// The row with this label that holds no setting.
    Label(&'static str),
    /// Each row whose label starts with this text and that holds no
    /// setting, such as `Player 1` or `Address eth0`.
    Prefix(&'static str),
    /// Each row that opens a page.
    OpensPage,
}

/// The help line of each row: the pages, the row, and the line. The first
/// line that fits a row is its line.
pub const HELPS: [(On, Row, &str); 65] = [
    (
        On::Page(DISPLAY_PAGE),
        Row::Setting(DISPLAY_OUTPUT),
        help::VIDEO_OUTPUT,
    ),
    (
        On::Page(DISPLAY_PAGE),
        Row::Setting(DISPLAY_INTERLACE),
        help::INTERLACE,
    ),
    (
        On::Page(DISPLAY_PAGE),
        Row::Setting(DISPLAY_MONITOR),
        help::SCREEN_TYPE,
    ),
    (
        On::Page(DISPLAY_PAGE),
        Row::Setting(DISPLAY_TV),
        help::TV_STANDARD,
    ),
    (
        On::Page(DISPLAY_PAGE),
        Row::Setting(DISPLAY_TV_60HZ_GAMES),
        help::SIXTY_HZ_GAMES,
    ),
    (
        On::Page(DISPLAY_PAGE),
        Row::Setting(DISPLAY_ORIENTATION),
        help::ORIENTATION,
    ),
    (
        On::Page(DISPLAY_PAGE),
        Row::Setting(DISPLAY_TV_WIDTH),
        help::PICTURE_SHAPE,
    ),
    (
        On::Page(DISPLAY_PAGE),
        Row::Setting(DISPLAY_STYLE),
        help::PICTURE_STYLE,
    ),
    (
        On::Page(DISPLAY_PAGE),
        Row::Setting(DISPLAY_REFRESH_POLICY),
        help::REFRESH_RATE,
    ),
    (
        On::Page(DISPLAY_PAGE),
        Row::Setting(DISPLAY_SCANLINES),
        help::SCANLINES,
    ),
    (
        On::Page(DISPLAY_PAGE),
        Row::Setting(DISPLAY_SCANLINE_STRENGTH),
        help::SCANLINE_STRENGTH,
    ),
    (
        On::Page(DISPLAY_PAGE),
        Row::Setting(DISPLAY_FLICKER_FILTER),
        help::FLICKER_FILTER,
    ),
    (
        On::Page(DISPLAY_PAGE),
        Row::Setting(DISPLAY_SCREENSAVER),
        help::SCREENSAVER,
    ),
    (
        On::Page(DISPLAY_PAGE),
        Row::Setting(DISPLAY_SCREENSAVER_MINUTES),
        help::SCREENSAVER_AFTER,
    ),
    (
        On::Page(DISPLAY_PAGE),
        Row::Label(GRID_LABEL),
        help::GRID_PATTERN,
    ),
    (
        On::Page(DISPLAY_PAGE),
        Row::Label(POSITION_LABEL),
        help::SCREEN_POSITION,
    ),
    (
        On::Page(DISPLAY_PAGE),
        Row::Label(KEEP_PICTURE_LABEL),
        help::KEEP_PICTURE,
    ),
    (
        On::Page(DISPLAY_PAGE),
        Row::Label(TRY_SETTINGS_LABEL),
        help::TRY_SETTINGS,
    ),
    (
        On::Page(VIDEO_PAGE),
        Row::Setting(DISPLAY_ROTATION),
        help::GAME_ROTATION,
    ),
    (
        On::Page(VIDEO_PAGE),
        Row::Setting(DISPLAY_TV_WIDTH),
        help::PICTURE_SHAPE,
    ),
    (
        On::Page(VIDEO_PAGE),
        Row::Setting(DISPLAY_STYLE),
        help::PICTURE_STYLE,
    ),
    (
        On::Page(VIDEO_PAGE),
        Row::Setting(DISPLAY_REFRESH_POLICY),
        help::REFRESH_RATE,
    ),
    (
        On::Page(VIDEO_PAGE),
        Row::Setting(DISPLAY_SCANLINES),
        help::SCANLINES,
    ),
    (
        On::Page(VIDEO_PAGE),
        Row::Setting(DISPLAY_SCANLINE_STRENGTH),
        help::SCANLINE_STRENGTH,
    ),
    (
        On::Page(VIDEO_PAGE),
        Row::Setting(DISPLAY_FLICKER_FILTER),
        help::FLICKER_FILTER,
    ),
    (
        On::Page(AUDIO_PAGE),
        Row::Setting(AUDIO_VOLUME),
        help::VOLUME,
    ),
    (
        On::Page(AUDIO_PAGE),
        Row::Setting(AUDIO_OUTPUT),
        help::AUDIO_OUTPUT,
    ),
    (On::Page(INPUT_PAGE), Row::Prefix("Player "), help::PLAYER),
    (
        On::Page(INPUT_PAGE),
        Row::Label(EXTRA_PAD_LABEL),
        help::EXTRA_CONTROLLER,
    ),
    (
        On::Page(INPUT_PAGE),
        Row::Label(KEYBOARD_LABEL),
        help::KEYBOARD,
    ),
    (
        On::Page(INPUT_PAGE),
        Row::Setting(INPUT_MENU_HOLD_START_SECONDS),
        help::HOLD_START,
    ),
    (On::PadPage, Row::Label(TEST_LABEL), help::TEST_CONTROLLER),
    (On::PadPage, Row::Label(PAD_LABEL), help::CONTROLLER),
    (On::PadPage, Row::Label(LAYOUT_LABEL), help::LAYOUT),
    (
        On::PadPage,
        Row::Label(MAP_BUTTONS_LABEL),
        help::MAP_BUTTONS,
    ),
    (
        On::PadPage,
        Row::Label(RESET_LAYOUT_LABEL),
        help::RESET_LAYOUT,
    ),
    (On::Page(SYSTEMS_PAGE), Row::OpensPage, help::SYSTEM),
    (
        On::SystemPage,
        Row::Label(PAD_TYPE_LABEL),
        help::CONTROLLER_TYPE,
    ),
    (
        On::Page(LIBRARY_PAGE),
        Row::Label(RESCAN_LABEL),
        help::RESCAN,
    ),
    (
        On::Page(NETWORK_PAGE),
        Row::Prefix(ADDRESS_LABEL),
        help::ADDRESS,
    ),
    (
        On::Page(NETWORK_PAGE),
        Row::Setting(NETWORK_NAME),
        help::MACHINE_NAME,
    ),
    (
        On::Page(NETWORK_PAGE),
        Row::Label(NEXT_NAME_LABEL),
        help::NAME_AT_NEXT_START,
    ),
    (
        On::Page(NETWORK_PAGE),
        Row::Label(NAME_WARNING_LABEL),
        help::NAME_WARNING,
    ),
    (
        On::Page(NETWORK_PAGE),
        Row::Label(NAME_IN_USE_LABEL),
        help::NAME_IN_USE,
    ),
    (
        On::Page(NETWORK_PAGE),
        Row::Label(LOCAL_NAME_LABEL),
        help::LOCAL_NAME,
    ),
    (On::Page(NETWORK_PAGE), Row::Label(SHARE_LABEL), help::SHARE),
    (
        On::Page(NETWORK_PAGE),
        Row::Label(WINDOWS_LABEL),
        help::SHARE,
    ),
    (On::Page(NETWORK_PAGE), Row::Label(UNIX_LABEL), help::SHARE),
    (
        On::Page(NETWORK_PAGE),
        Row::Label(SHARE_USER_LABEL),
        help::SHARE,
    ),
    (
        On::Page(NETWORK_PAGE),
        Row::Label(SHARE_PASSWORD_LABEL),
        help::SHARE,
    ),
    (
        On::Page(SYSTEM_PAGE),
        Row::Label(BIOS_FILES_LABEL),
        help::BIOS_FILES,
    ),
    (
        On::Page(SYSTEM_PAGE),
        Row::Label(REBOOT_LABEL),
        help::RESTART,
    ),
    (
        On::Page(SYSTEM_PAGE),
        Row::Label(SHUT_DOWN_LABEL),
        help::SHUT_DOWN,
    ),
    (
        On::Page(SYSTEM_PAGE),
        Row::Label(FORMAT_SHARE_LABEL),
        help::FORMAT_SHARE,
    ),
    (
        On::Page(SYSTEM_PAGE),
        Row::Label(ADVANCED_LABEL),
        help::ADVANCED,
    ),
    (
        On::Page(ADVANCED_PAGE),
        Row::Setting(DISPLAY_SCANOUT),
        help::SCREEN_BUFFER,
    ),
    (
        On::Page(QUICK_MENU_PAGE),
        Row::Label(RESUME_LABEL),
        help::RESUME,
    ),
    (
        On::Page(QUICK_MENU_PAGE),
        Row::Setting(AUDIO_VOLUME),
        help::GAME_VOLUME,
    ),
    (
        On::Page(QUICK_MENU_PAGE),
        Row::Setting(INPUT_PAD_TYPE),
        help::GAME_CONTROLLER_TYPE,
    ),
    (
        On::Page(QUICK_MENU_PAGE),
        Row::Label(GAME_OPTIONS_LABEL),
        help::GAME_OPTIONS,
    ),
    (
        On::Page(QUICK_MENU_PAGE),
        Row::Label(PICTURE_PAGE_LABEL),
        help::PICTURE,
    ),
    (
        On::Page(QUICK_MENU_PAGE),
        Row::Label(POSITION_LABEL),
        help::GAME_POSITION,
    ),
    (
        On::Page(QUICK_MENU_PAGE),
        Row::Label(DISC_LABEL),
        help::DISC,
    ),
    (
        On::Page(QUICK_MENU_PAGE),
        Row::Label(SETTINGS_LABEL),
        help::SETTINGS,
    ),
    (
        On::Page(QUICK_MENU_PAGE),
        Row::Label(QUIT_LABEL),
        help::QUIT_GAME,
    ),
];

/// Gives each row of `page` with no help line the help line of
/// [`row_help`], when it has one.
pub fn add_row_helps(config: &Config, page: &mut SettingsPage) {
    let Some(id) = page.page else {
        return;
    };
    for row in &mut page.rows {
        if row.help.is_empty()
            && let Some(help) = row_help(config, id, row)
        {
            row.help = help.to_owned();
        }
    }
}

/// The help line of `row` on the page `page`, or `None` for a row with
/// none.
pub fn row_help(config: &Config, page: PageId, row: &MenuItem) -> Option<&'static str> {
    let setting = setting_of(config, row);
    HELPS
        .iter()
        .find(|(on, which, _)| on.holds(page) && which.matches(setting, row))
        .map(|(_, _, help)| *help)
}

impl On {
    /// True for the page `page`.
    pub fn holds(self, page: PageId) -> bool {
        match self {
            On::Page(id) => id == page,
            On::PadPage => port_of_page(page).is_some(),
            On::SystemPage => system_of_page(page).is_some(),
        }
    }
}

impl Row {
    /// True for `row`, which holds the schema setting `setting`.
    pub fn matches(self, setting: Option<&str>, row: &MenuItem) -> bool {
        match self {
            Row::Setting(key) => setting == Some(key),
            Row::Label(label) => setting.is_none() && row.label == label,
            Row::Prefix(prefix) => setting.is_none() && row.label.starts_with(prefix),
            Row::OpensPage => matches!(row.value, SettingValue::Page(_)),
        }
    }
}

/// The key of the schema setting that `row` holds. The key of a setting
/// row is the place of its entry in the schema, and the row has the label
/// of the entry; a row of the app or of a core can have a key in the same
/// range, but not that label.
fn setting_of(config: &Config, row: &MenuItem) -> Option<&'static str> {
    crate::pages::entry(config, row.key)
        .filter(|e| e.label == row.label)
        .map(|e| e.key)
}

#[cfg(test)]
mod tests;
