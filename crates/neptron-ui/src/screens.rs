//! The screens: which template shows which snapshot data, and the screen
//! stack. [`Screens`] is the router that the app owns and calls once per
//! frame. Each screen registers its scenes in [`SCENES`].
//!
//! The UI and the app agree on a few numbers: the pages of the display
//! panel, the audio panel and the quick menu, the pages that the UI shows
//! itself, and the menu actions that the UI carries out itself. They are at
//! [`RESERVED_ID_MIN`] and above; the app numbers its own pages and actions
//! below it.

mod breadcrumb;
mod chrome;
mod controls_scenes;
mod display;
mod game_list;
mod home;
mod layout_choice;
mod layout_scenes;
mod option_scenes;
mod options;
mod overlays;
mod pad_drawing;
mod pad_mapping;
mod pad_mapping_scenes;
mod pad_page;
mod pad_test;
mod pad_test_scenes;
mod page;
mod panel;
mod pattern;
mod pi_scenes;
pub mod picture_scenes;
mod position;
mod quick_menu;
mod router;
pub mod row_help;
mod scene_icons;
mod scenes;
pub use pi_scenes::pi_texts;
pub use picture_scenes::{PICTURE_MODE_TEXTS, REFRESH_RATE_TEXTS, picture_texts};
mod settings;
mod video;

#[cfg(test)]
mod tests;

pub use pad_test::PAD_TEST_SCREEN;
pub use panel::PAGE_SCREEN;
pub use quick_menu::MAX_CHANGES;
pub use router::{MAX_DEPTH, Screens};
pub use scene_icons::{fixture_row_icon, fixture_row_labels};

use crate::icons::Icon;
use crate::registry::SceneDef;
use crate::snapshot::{ActionId, PageId};

/// The first page and action number that the UI names. The app uses
/// numbers below it for its own pages and actions.
pub const RESERVED_ID_MIN: u32 = 0xFFFF_0000;

/// The page of the display panel: the rows of the display settings that the
/// app gives (output, monitor profile, picture mode, refresh rate,
/// scanlines, screensaver and, on a TV, its rows), and a row that opens
/// [`GRID_PAGE`].
pub const DISPLAY_PAGE: PageId = PageId(RESERVED_ID_MIN + 1);
/// The page of the quick menu: the rows a player can change during a game,
/// written at the game level, with rows for [`RESUME`] and [`QUIT_GAME`].
pub const QUICK_MENU_PAGE: PageId = PageId(RESERVED_ID_MIN + 2);

/// The page of the audio panel: the volume and the output device, written
/// at the global level.
pub const AUDIO_PAGE: PageId = PageId(RESERVED_ID_MIN + 3);

/// The grid test pattern. It is not a settings page and the app never
/// loads it: a [`crate::snapshot::SettingValue::Page`] row with this id
/// opens the pattern.
pub const GRID_PAGE: PageId = PageId(RESERVED_ID_MIN + 4);

/// The page that lists the settings panels ([`SETTINGS_PANELS`]). The UI
/// shows it itself and the app never loads it: a
/// [`crate::snapshot::SettingValue::Page`] row with this id opens it.
pub const SETTINGS_PAGE: PageId = PageId(RESERVED_ID_MIN + 5);

/// The video page of the quick menu: the video block, and the display
/// settings of the game, written at the game level.
pub const VIDEO_PAGE: PageId = PageId(RESERVED_ID_MIN + 6);

/// The Library panel: the rows about the games folder, such as the rescan
/// of the app, written at the global level.
pub const LIBRARY_PAGE: PageId = PageId(RESERVED_ID_MIN + 7);

/// The Machine panel: the rows of the app that reboot and turn off the
/// machine.
pub const SYSTEM_PAGE: PageId = PageId(RESERVED_ID_MIN + 8);

/// The Network panel: information rows of the app with the address, the
/// host name and the network share. It changes nothing.
pub const NETWORK_PAGE: PageId = PageId(RESERVED_ID_MIN + 9);

/// The screen id of the Network panel in the tree. The app reads the
/// screen on show to know whether the panel is open.
pub const NETWORK_SCREEN: &str = "network";

/// The screen id of the keep prompt of the quick menu in the tree. The app
/// reads the screen on show to judge the levels of the prompt first.
pub const KEEP_SCREEN: &str = "quick-menu/keep";

/// The Input panel: information rows of the app with the pad of each
/// player, and the input settings, written at the global level.
pub const INPUT_PAGE: PageId = PageId(RESERVED_ID_MIN + 10);

/// The screen id of the Input panel in the tree. The app reads the screen
/// on show to know whether the panel is open.
pub const INPUT_SCREEN: &str = "input";

/// The picture position screen of the monitor profile, on the grid
/// pattern. It is not a settings page and the app never loads it: a
/// [`crate::snapshot::SettingValue::Page`] row with this id opens it.
pub const POSITION_MONITOR_PAGE: PageId = PageId(RESERVED_ID_MIN + 11);

/// The picture position screen of the system of the running game, over the
/// live game picture. As [`POSITION_MONITOR_PAGE`].
pub const POSITION_SYSTEM_PAGE: PageId = PageId(RESERVED_ID_MIN + 12);

/// The picture position screen of the running game, over the live game
/// picture. As [`POSITION_MONITOR_PAGE`].
pub const POSITION_GAME_PAGE: PageId = PageId(RESERVED_ID_MIN + 13);

/// The screen id of the picture position screen in the tree.
pub const POSITION_SCREEN: &str = "pattern/position";

/// The Systems panel: a page row of the app for each system that has
/// something to set (the controller, the shown core options), which opens
/// the page of that system at the system level.
pub const SYSTEMS_PAGE: PageId = PageId(RESERVED_ID_MIN + 14);

/// The screen id of the Systems panel in the tree.
pub const SYSTEMS_SCREEN: &str = "systems";

/// The Advanced page, under Settings > Machine: rows of the machine that
/// a player who does not look for them never needs, such as the layout of
/// the screen buffers, written at the global level.
pub const ADVANCED_PAGE: PageId = PageId(RESERVED_ID_MIN + 15);

/// The screen id of the Advanced page in the tree.
pub const ADVANCED_SCREEN: &str = "advanced";

/// The text of the help line after a press that stopped at a limit.
pub const LIMIT_TEXT: &str = "Limit of this screen";

/// One row of the Settings page: a panel and the page it opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Panel {
    /// The label of the row, and the part of the breadcrumb of the panel.
    pub label: &'static str,
    /// The page of the panel. The app answers
    /// [`crate::Intent::LoadSettings`] for it, except for the reserved
    /// pages that the UI shows itself.
    pub page: PageId,
    /// The help line of the row: what the panel holds.
    pub help: &'static str,
    /// The icon of the row.
    pub icon: Icon,
}

/// The rows of the Settings page, in display order. A new panel is one
/// entry here and a page that the app loads; a page other than
/// [`DISPLAY_PAGE`] shows its rows in the generic page screen.
pub static SETTINGS_PANELS: &[Panel] = &[
    Panel {
        label: "Display",
        page: DISPLAY_PAGE,
        help: row_help::DISPLAY_PANEL,
        icon: Icon::Display,
    },
    Panel {
        label: "Audio",
        page: AUDIO_PAGE,
        help: row_help::AUDIO_PANEL,
        icon: Icon::Audio,
    },
    Panel {
        label: "Input",
        page: INPUT_PAGE,
        help: row_help::INPUT_PANEL,
        icon: Icon::Input,
    },
    Panel {
        label: "Systems",
        page: SYSTEMS_PAGE,
        help: row_help::SYSTEMS_PANEL,
        icon: Icon::System,
    },
    Panel {
        label: "Library",
        page: LIBRARY_PAGE,
        help: row_help::LIBRARY_PANEL,
        icon: Icon::Library,
    },
    Panel {
        label: "Network",
        page: NETWORK_PAGE,
        help: row_help::NETWORK_PANEL,
        icon: Icon::Network,
    },
    Panel {
        label: "Machine",
        page: SYSTEM_PAGE,
        help: row_help::MACHINE_PANEL,
        icon: Icon::Machine,
    },
];

/// A menu row that closes the quick menu and continues the game.
pub const RESUME: ActionId = ActionId(RESERVED_ID_MIN + 1);
/// A menu row that stops the game.
pub const QUIT_GAME: ActionId = ActionId(RESERVED_ID_MIN + 2);

/// The label of the tree row with the video status line of the game: what
/// the core asks for. Its value is [`crate::snapshot::VideoStatus::game`].
pub const VIDEO_GAME_ROW: &str = "video/game";
/// The label of the tree row with the mode on screen. Its value is
/// [`crate::snapshot::VideoStatus::mode`].
pub const VIDEO_MODE_ROW: &str = "video/mode";
/// The label of the tree row with the result in words. Its value is
/// [`crate::snapshot::VideoStatus::result`].
pub const VIDEO_RESULT_ROW: &str = "video/result";

/// The scenes of the screens, added to the registry after the template
/// scenes.
pub static SCENES: &[SceneDef] = scenes::SCENES;

/// The scenes of the page of a controller and of its mapping.
pub static PAD_SCENES: &[SceneDef] = pad_mapping_scenes::SCENES;

/// The scenes of the controls of a game.
pub static CONTROLS_SCENES: &[SceneDef] = layout_scenes::SCENES;

/// The scenes of the actions of a game and of the change of a button.
pub static ACTION_SCENES: &[SceneDef] = controls_scenes::SCENES;
