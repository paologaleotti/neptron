//! The settings pages of the UI: schema entries as menu rows, and a menu
//! value back as a schema value.

use neptron_audio::OutputDevice;
use neptron_input::{MapKind, PLAYER_PORTS, Roster, RosterEntry};
use neptron_library::bios::{BiosEntry, BiosStatus, BiosSurvey, BoardBios};
use neptron_library::disc::Region;
use neptron_session::DiscState;
use neptron_settings::{
    AUDIO_OUTPUT, AUDIO_VOLUME, DISPLAY_FLICKER_FILTER, DISPLAY_INTERLACE, DISPLAY_MONITOR,
    DISPLAY_ORIENTATION, DISPLAY_OUTPUT, DISPLAY_REFRESH_POLICY, DISPLAY_ROTATION,
    DISPLAY_SCANLINE_STRENGTH, DISPLAY_SCANLINES, DISPLAY_SCANOUT, DISPLAY_SCREENSAVER,
    DISPLAY_SCREENSAVER_MINUTES, DISPLAY_STYLE, DISPLAY_TV, DISPLAY_TV_60HZ_GAMES,
    DISPLAY_TV_WIDTH, DisplayClass, Entry, INPUT_MENU_HOLD_START_SECONDS, INPUT_PAD_TYPE, Kind,
    Level, NETWORK_NAME, Source, Value,
};
use neptron_types::{ScanlineMode, TvStandard};
use neptron_ui::Value as UiValue;
use neptron_ui::font::has_glyph;
use neptron_ui::icons::Icon;
use neptron_ui::screens::{
    ADVANCED_PAGE, AUDIO_PAGE, DISPLAY_PAGE, GRID_PAGE, INPUT_PAGE, LIBRARY_PAGE, NETWORK_PAGE,
    POSITION_GAME_PAGE, POSITION_MONITOR_PAGE, POSITION_SYSTEM_PAGE, QUICK_MENU_PAGE, QUIT_GAME,
    RESUME, SETTINGS_PAGE, SYSTEM_PAGE, VIDEO_PAGE,
};
use neptron_ui::snapshot::{
    ActionId, ChoiceOption, Level as UiLevel, MenuItem, PageId, Scopes, SettingKey, SettingValue,
    SettingsPage,
};
use neptron_video::{
    DeclineReason, Phase, PictureChoices, PictureStyle, RefreshPolicy, RowAnswer, RowChoice, Rung,
    SafeReason, SomeGames,
};

use crate::config::{Config, PicturePair};
use crate::display::{AUTO, Detected, FLAT};
use crate::network::{NameInfo, NetworkInfo};
use crate::pi_output::RESTARTING;
use crate::presets::Presets;
use crate::storage::FormatOffer;
use crate::video_output::{CHANGE_QUESTION, MenuEntry, MonitorAnswer, RestartKind};

/// The first setting key of an action row. Keys below it are positions in
/// the schema.
pub const ACTION_KEY_BASE: u32 = 0x0001_0000;

/// The action of the row that scans the games folder again. The UI hands
/// an action below its reserved numbers to the app.
pub const RESCAN_GAMES: ActionId = ActionId(1);

/// The label of the rescan row.
pub const RESCAN_LABEL: &str = "Rescan games";

/// The reason that the rescan row is disabled while a scan runs. The row
/// keeps its label.
pub const SCANNING_REASON: &str = "Scanning...";

/// The reason that the rescan row is disabled in a game: a game run lists
/// no games, and the return to the list checks the folders.
pub const RESCAN_IN_GAME: &str = "Not during a game";

/// The action of the `Restart` row of the Machine panel.
pub const REBOOT: ActionId = ActionId(2);

/// The action of the `Shut down` row of the Machine panel.
pub const POWER_OFF: ActionId = ActionId(3);

/// The action of the `Format share` row of the Machine panel.
pub const FORMAT_SHARE: ActionId = ActionId(4);

/// The action of the `Keep this picture` row of the Display panel in safe
/// mode.
pub const KEEP_PICTURE: ActionId = ActionId(5);

/// The label of the row that keeps the picture on screen in safe mode.
pub const KEEP_PICTURE_LABEL: &str = "Keep this picture";

/// The action of the `Try my settings again` row of the Display panel in
/// safe mode after failed boots.
pub const TRY_SETTINGS: ActionId = ActionId(6);

/// The label of the row that ends safe mode after failed boots and applies
/// the settings again.
pub const TRY_SETTINGS_LABEL: &str = "Try my settings again";

/// The label of the row that asks for the format of the share partition.
pub const FORMAT_SHARE_LABEL: &str = "Format share";

/// The reason that the format row is disabled after the request file could
/// not be written in this run.
pub const FORMAT_NOT_SAVED: &str = "Not saved";

/// The reason that the format row is disabled after the request file was
/// written but the run could not end with the reboot: the next start
/// formats.
pub const FORMAT_NEXT_RESTART: &str = "At next restart";

/// The Info notice when the request file is written but the run takes no
/// reboot now.
pub const FORMAT_NEXT_RESTART_NOTICE: &str = "The format runs at the next restart.";

/// What became of the format request of this run, for the format row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatRow {
    /// No request, or one that waits for the writer: the row is as offered.
    Offered,
    /// The request file was not written.
    NotSaved,
    /// The request file is written, and the run did not reboot.
    Written,
}

/// The Warning notice when the request file could not be written.
pub const FORMAT_NOT_SAVED_NOTICE: &str =
    "The format request was not saved, so nothing is formatted.";

/// The label of the row that reboots the machine.
pub const REBOOT_LABEL: &str = "Restart";

/// The label of the row that turns the machine off.
pub const SHUT_DOWN_LABEL: &str = "Shut down";

/// The reason that the rows of the Machine panel are disabled in a game:
/// the player quits the game first, so its quit writes the save RAM.
pub const POWER_IN_GAME: &str = "Not during a game";

/// The reason that the rows of the Machine panel are disabled in a run
/// that no launcher with power control started: the desktop window, or
/// the frontend alone on a bench.
pub const POWER_NO_LAUNCHER: &str = "Needs the launcher";

/// The reason that a row shows when its setting has no effect on the flat
/// panel that the run drives. It fits the value and source columns of a row.
pub const NOT_USED_ON_A_PANEL: &str = "Not used on a flat panel";

/// The reason that a row shows when its setting has no effect on the TV
/// that the run drives.
pub const NOT_USED_ON_A_TV: &str = "Not used on a TV";

/// The reason that the Controller type row of the quick menu is disabled: the
/// core of the game names no analog pad, so its ports get the plain pad.
pub const PAD_NOT_FOR_SYSTEM: &str = "Not for this system";

/// The label of the row of `input.pad_type`, on the quick menu and on the
/// page of a system. The page of a controller has a row `Controller` for
/// the device on its port.
pub const PAD_TYPE_LABEL: &str = "Controller type";

/// The label of the `analog` option of the Controller type row when the
/// core names no analog pad. The row is then disabled.
pub const ANALOG_PAD_LABEL: &str = "Analog";

/// The label of the `digital` option of the Controller type row.
pub const DIGITAL_PAD_LABEL: &str = "Digital";

/// The help line of the `analog` option of the Controller type row.
pub const ANALOG_PAD_HELP: &str = "Two sticks; it starts in digital mode. From the next start.";

/// The help line of the `digital` option of the Controller type row.
pub const DIGITAL_PAD_HELP: &str =
    "The plain controller of the console, no sticks. From the next start.";

/// The help line of both options of the Screen buffer row.
pub const SCREEN_BUFFER_HELP: &str =
    "Linear can fix a faulty picture. It applies at the next start.";

/// The help line of the `on` option of the Interlace row.
pub const INTERLACE_ON_HELP: &str = neptron_ui::screens::row_help::INTERLACE_ON;

/// The help line of the `off` option of the Interlace row.
pub const INTERLACE_OFF_HELP: &str = neptron_ui::screens::row_help::INTERLACE_OFF;

/// The help line of the `off` option of the Flicker filter row.
pub const FLICKER_FILTER_OFF_HELP: &str = "Thin lines on an interlaced picture can flicker.";

/// The help line of the `on` option of the Flicker filter row.
pub const FLICKER_FILTER_ON_HELP: &str =
    "Blends each line with its neighbours: less flicker, a softer picture.";

/// The help line of the `60 Hz` option of the row of 60 Hz games on a PAL
/// TV.
pub const TV_60HZ_GAMES_60_HELP: &str =
    "Games made for 60 Hz run at full speed and full height. The TV must show 60 Hz.";

/// The help line of the `50 Hz` option of the row of 60 Hz games on a PAL
/// TV.
pub const TV_60HZ_GAMES_50_HELP: &str =
    "Every game uses 50 Hz. A 60 Hz game runs slower, with black bars.";

/// The options of the Picture shape row, the width of the game on a TV:
/// the choice, the label and the help line.
pub const PICTURE_SHAPE_OPTIONS: [(&str, &str, &str); 3] = [
    (
        "aspect",
        "Console shape",
        "The width of the console on a TV, as the game was made to look.",
    ),
    (
        "integer",
        "Whole steps",
        "Each pixel has the same width. The picture can be narrower.",
    ),
    (
        "fill",
        "Full width",
        "The full 4:3 width. The edges can be outside the picture of the TV.",
    ),
];

/// The reason of the row of 60 Hz games on a TV whose standard is not
/// PAL: the row has an effect on PAL only.
pub const ONLY_WITH_PAL: &str = "Only with PAL";

/// The notice after the first 60 Hz picture on a PAL TV went back to 50 Hz
/// with no Keep.
pub const TV_60HZ_NOT_SHOWN: &str = "This TV did not show the 60 Hz picture. Games use 50 Hz.";

/// The standard of the `auto` option of the TV standard.
pub const TV_AUTO_STANDARD: TvStandard = crate::display::TV_SAFE_STANDARD;

/// The reason that a TV standard the output does not offer cannot be
/// chosen.
pub const NOT_OFFERED: &str = "Not offered by this video output";

/// The reason that a screen type cannot be chosen on a video output whose
/// pixel clock has a grid: no clock and total of the grid give a progressive
/// mode with a line rate and a field rate of the preset
/// (`grid_has_progressive_mode`).
pub const NO_GRID_MODE: &str = "Not possible on this video output";

/// The reason that SECAM cannot be chosen on the composite output of a
/// Raspberry Pi 5: its RP1 encoder has no SECAM (OP-134, Q9).
pub const NOT_ON_BOARD: &str = "Not on this board";

/// The label of the `flat` option of the Screen type row.
pub const FLAT_PANEL_LABEL: &str = "Flat panel";

/// The label of the address row with no port: no address, or none known.
pub const ADDRESS_LABEL: &str = "Address";

/// The text of the address row when the file is valid and no port has an
/// address.
pub const NO_ADDRESS: &str = "None (no cable or no network)";

/// The text of the address row when the address file is missing, cannot
/// be read, or is not valid.
pub const ADDRESS_NOT_KNOWN: &str = "Not known";

/// The text of the address row before the first read of the run ended.
pub const ADDRESS_READING: &str = "Reading...";

/// The name and the password of the published account of the network
/// share. They are public by design and must follow the user database of
/// the image (`os/board/common/rootfs-overlay/etc/ksmbd/ksmbdpwd.db`).
pub const SHARE_ACCOUNT: &str = "neptron";

/// The first key of the address rows of the Network panel: one row for
/// each port, after the action keys of the other rows.
const ADDRESS_KEY_BASE: u32 = ACTION_KEY_BASE + 0x100;

/// The rows of the display panel, written at the global level. The TV
/// rows show only on a TV. The expert keys that the picture mode covers
/// (vertical games, panel scale) have no row.
pub const DISPLAY_KEYS: [&str; 14] = [
    DISPLAY_OUTPUT,
    DISPLAY_INTERLACE,
    DISPLAY_MONITOR,
    DISPLAY_TV,
    DISPLAY_TV_60HZ_GAMES,
    DISPLAY_ORIENTATION,
    DISPLAY_TV_WIDTH,
    DISPLAY_STYLE,
    DISPLAY_REFRESH_POLICY,
    DISPLAY_SCANLINES,
    DISPLAY_SCANLINE_STRENGTH,
    DISPLAY_FLICKER_FILTER,
    DISPLAY_SCREENSAVER,
    DISPLAY_SCREENSAVER_MINUTES,
];

/// The keys that turn the picture: a change applies at once and is
/// stored, with no keep prompt.
pub const ORIENTATION_KEYS: [&str; 2] = [DISPLAY_ORIENTATION, DISPLAY_ROTATION];

/// The reason that the Orientation row is disabled in a game: a
/// turn would plan the game and the menu again at once.
pub const ORIENTATION_IN_GAME: &str = "Not during a game";

/// The help line of every option of the screensaver time.
pub const SCREENSAVER_TIME_HELP: &str = "The time with no input before the screensaver starts.";

/// The settings rows of the Input panel, after the rows of the players,
/// written at the global level.
pub const INPUT_KEYS: [&str; 1] = [INPUT_MENU_HOLD_START_SECONDS];

/// The text of a player row with no pad.
pub const NO_PAD: &str = "None";

/// What follows the name of a pad that went away in a game: its port waits
/// for it.
pub const AWAY_SUFFIX: &str = " (away)";

/// The note of a present pad that uses the generic layout.
pub const GENERIC_NOTE: &str = "generic";

/// The note of a present pad with a layout that the player made.
pub const CUSTOM_NOTE: &str = "custom";

/// The note that says where the layout of a present pad comes from, in
/// the same words on the rows of the Input panel and on the page of the
/// pad: none for a layout that NEPTRON knows.
pub fn pad_note(map: MapKind) -> Option<&'static str> {
    match map {
        MapKind::Known => None,
        MapKind::Generic => Some(GENERIC_NOTE),
        MapKind::Player => Some(CUSTOM_NOTE),
    }
}

/// The label of the row of a pad on an extra port: it drives the menus,
/// and the core does not read it.
pub const EXTRA_PAD_LABEL: &str = "Extra controller";

/// The characters that a row of a settings list holds with a scroll bar,
/// after the room of its icon: the label, one space and the text. A pad
/// name is cut to fit, so the row is never clipped.
const ROW_MAX_CHARS: usize = 42;

/// The characters of a row that opens a page, with a scroll bar: the arrow
/// takes the room of one more.
const LINK_ROW_MAX_CHARS: usize = 41;

/// The rows of the audio panel, written at the global level.
pub const AUDIO_KEYS: [&str; 2] = [AUDIO_VOLUME, AUDIO_OUTPUT];

/// The settings rows of the first page of the quick menu, written at the
/// game level.
pub const QUICK_MENU_KEYS: [&str; 1] = [AUDIO_VOLUME];

/// The rows of the video page of the quick menu, written at the game level.
/// The TV width shows only on a TV.
pub const VIDEO_KEYS: [&str; 7] = [
    DISPLAY_ROTATION,
    DISPLAY_TV_WIDTH,
    DISPLAY_STYLE,
    DISPLAY_REFRESH_POLICY,
    DISPLAY_SCANLINES,
    DISPLAY_SCANLINE_STRENGTH,
    DISPLAY_FLICKER_FILTER,
];

/// The detail of a stored output that the backend did not list.
const MISSING_OUTPUT_DETAIL: &str = "Not connected";

/// The choices of the setting rows that name things, from what the run
/// found.
#[derive(Debug, Clone, Copy)]
pub struct Names<'a> {
    /// The monitor presets.
    pub presets: &'a Presets,
    /// The detected outputs.
    pub detected: &'a Detected,
    /// The answers of the policy (`picture_choices`) for the options of
    /// the picture mode and refresh rows on the display now, from the
    /// engine, with the values of the level the page writes. `None` when
    /// the run has no engine: the options are then greyed.
    pub choices: Option<&'a PictureChoices>,
    /// The answers are in work: `choices` are the last settled answers of
    /// the page, or `None`. The offered options of the picture mode and
    /// refresh rows show [`JUDGING`] and take no pick until the new
    /// answers are there.
    pub judging: bool,
    /// Whom the page writes for: every game, or the game of the run.
    pub scope: Scope,
    /// The class of the display that the run drives. A row whose setting
    /// does not apply to it is disabled.
    pub class: DisplayClass,
    /// The playback devices the audio backend listed at start, as menu
    /// options.
    pub outputs: &'a [OutputDevice],
    /// The Video output row. `None` for a run with no connector of its own,
    /// where the row is read-only.
    pub video: Option<&'a VideoMenu>,
}

/// What the Video output row needs: a pick writes `[video]` in `neptron.toml`
/// and restarts NEPTRON or the machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoMenu {
    /// The entries, in the order of the menu
    /// ([`crate::video_output::menu_entries`]).
    pub entries: Vec<MenuEntry>,
    /// The run can restart the machine: the launcher gives power control.
    pub power: bool,
    /// Why a pick cannot write the file, such as `Fix neptron.toml first
    /// (line 7).`; `None` when it can.
    pub blocked: Option<String>,
    /// The value of the Interlace row, which shows only while a board
    /// that offers interlace on this model is the video output; `None`
    /// hides the row.
    pub interlace: Option<bool>,
    /// The monitor answer of the board that drives the screen in this
    /// run: the Screen type row greys the presets outside its class.
    /// `None` when no board drives the screen.
    pub board: Option<MonitorAnswer>,
}

/// The order of the picture modes in the menus. The schema list is
/// append-only, so the menus keep an order of their own: the trades first,
/// then the fixed scales.
pub const PICTURE_MODE_MENU_ORDER: [PictureStyle; 8] = [
    PictureStyle::Auto,
    PictureStyle::Sharp,
    PictureStyle::Speed,
    PictureStyle::Fit,
    PictureStyle::Native,
    PictureStyle::X2,
    PictureStyle::X3,
    PictureStyle::X4,
];

/// The label of a picture mode in the menus.
pub fn mode_label(style: PictureStyle) -> &'static str {
    match style {
        PictureStyle::Auto => "Auto",
        PictureStyle::Native => "Native",
        PictureStyle::X2 => "2x",
        PictureStyle::X3 => "3x",
        PictureStyle::X4 => "4x",
        PictureStyle::Sharp => "Sharp lines",
        PictureStyle::Speed => "Game speed",
        PictureStyle::Fit => "Fit",
    }
}

/// The help line of a picture mode: what it gives up.
pub fn mode_help(style: PictureStyle) -> &'static str {
    match style {
        PictureStyle::Auto => {
            "Exact lines first, at the game's speed. A notice names each compromise."
        }
        PictureStyle::Native => {
            "Each game line on one screen line. The picture can be small, with borders."
        }
        PictureStyle::X2 => "Each game line on two screen lines.",
        PictureStyle::X3 => "Each game line on three screen lines.",
        PictureStyle::X4 => "Each game line on four screen lines.",
        PictureStyle::Sharp => {
            "Exact lines over the game's speed. The picture can flicker or be small."
        }
        PictureStyle::Speed => "The game's own speed first. The picture can be soft.",
        PictureStyle::Fit => {
            "The whole picture, as large as the screen allows. The picture can be soft."
        }
    }
}

/// The label of a refresh choice in the menus.
pub fn refresh_label(refresh: RefreshPolicy) -> &'static str {
    match refresh {
        RefreshPolicy::Exact => "Auto",
        RefreshPolicy::ExactX2 => "Double rate",
        RefreshPolicy::Force50 => "50 Hz",
        RefreshPolicy::Force60 => "60 Hz",
    }
}

/// The help line of a refresh choice on a page that writes for `scope`.
pub fn refresh_help(refresh: RefreshPolicy, scope: Scope) -> &'static str {
    match (refresh, scope) {
        (RefreshPolicy::Exact, _) => "The game's own rate, or the nearest rate the screen takes.",
        (RefreshPolicy::ExactX2, _) => {
            "Each frame shows twice, at twice the game's rate. The game speed does not change."
        }
        (RefreshPolicy::Force50, Scope::EveryGame) => {
            "Games run at 50 Hz. A game made for 60 Hz runs slower."
        }
        (RefreshPolicy::Force50, Scope::ThisGame) => {
            "This game at 50 Hz. If it is made for 60 Hz, it runs slower."
        }
        (RefreshPolicy::Force60, Scope::EveryGame) => {
            "Games run at 60 Hz. A game made for 50 Hz runs faster."
        }
        (RefreshPolicy::Force60, Scope::ThisGame) => {
            "This game at 60 Hz. If it is made for 50 Hz, it runs faster."
        }
    }
}

/// The label of a scanline mode in the menus.
pub fn scanline_label(mode: ScanlineMode) -> &'static str {
    match mode {
        ScanlineMode::Auto => "Auto",
        ScanlineMode::Off => "Off",
        ScanlineMode::On => "On",
    }
}

/// The help line of a scanline mode on a display of `class`: what the
/// renderer's rule (`neptron_types::scanlines_for`) does there.
pub fn scanline_help(mode: ScanlineMode, class: DisplayClass) -> &'static str {
    match (mode, class) {
        (ScanlineMode::Auto, DisplayClass::Crt) => {
            "Drawn above 15 kHz when each game line is on two or more screen lines, with no interlace."
        }
        (ScanlineMode::Auto, DisplayClass::Tv) => "None on a TV.",
        (ScanlineMode::Auto, DisplayClass::FlatPanel) => {
            "None on a flat panel. Choose On to draw them."
        }
        (ScanlineMode::On, DisplayClass::Crt | DisplayClass::Tv) => {
            "Dark lines where each game line is on two or more screen lines, with no interlace."
        }
        (ScanlineMode::On, DisplayClass::FlatPanel) => {
            "Dark lines at a whole multiple of 2 or more. The picture then uses whole steps."
        }
        (ScanlineMode::Off, _) => "No scanlines.",
    }
}

/// The reason in the menus why the policy does not offer a candidate, on a
/// page that writes for `scope`. A rate that one game needs names that
/// game's rate only for the game of the run.
pub fn decline_text(reason: DeclineReason, scope: Scope) -> String {
    match reason {
        DeclineReason::NoPicture => "No picture with this choice".to_owned(),
        DeclineReason::RateFixedByTv { .. } | DeclineReason::OneRateOnTv => {
            "A TV has one rate".to_owned()
        }
        DeclineReason::RateOfPanel { .. } => "A flat panel uses its own rates".to_owned(),
        DeclineReason::RateNotCovered {
            asked: RefreshPolicy::ExactX2,
            ..
        } if scope == Scope::EveryGame => "This screen does not take a doubled rate".to_owned(),
        DeclineReason::RateNotCovered { rate_mhz, .. } => {
            format!("This screen does not take {} Hz", hz(rate_mhz))
        }
        DeclineReason::RateNotHeld { .. } => "No exact picture at this rate".to_owned(),
        DeclineReason::NotShownHere { .. } => {
            "Not possible with this screen and video output".to_owned()
        }
        DeclineReason::SmallerFillsMore {
            shown: Rung::Multiple(k),
            ..
        } => format!("{k}x fills more of this screen"),
        DeclineReason::InterlacedFillsMore { .. } => {
            "The interlaced picture fills more of this screen".to_owned()
        }
        // The policy gives this reason with a whole multiple only.
        DeclineReason::SmallerFillsMore { .. } => {
            "A smaller multiple fills more of this screen".to_owned()
        }
        DeclineReason::TooLargeForScreen { .. } => "Too large for this screen".to_owned(),
        DeclineReason::NoExactMode => "No exact mode on this screen".to_owned(),
        DeclineReason::SpeedNotHeld => "This screen cannot hold the game's speed".to_owned(),
    }
}

/// The sentence for an option that some games of Settings > Display do
/// not get, for the notice after a pick of it.
pub fn some_games_text(some: SomeGames, other: &str) -> String {
    match some {
        SomeGames::Declined(DeclineReason::RateNotCovered { rate_mhz, .. }) => format!(
            "Some games need {} Hz, which this screen does not take.",
            hz(rate_mhz)
        ),
        SomeGames::Declined(reason) => format!(
            "{NOT_ALL_GAMES}: {}.",
            lower_first(&decline_text(reason, Scope::ThisGame))
        ),
        SomeGames::NeedOtherAtAuto => {
            format!("Some games need {} at Auto for it.", row_label(other))
        }
    }
}

/// The words for the games that a write at `level` acts for, in a notice:
/// "for all games of this system", "for all games".
pub fn level_phrase(level: Level) -> &'static str {
    match level {
        Level::Global => "for all games",
        Level::System => "for all games of this system",
        Level::Game => "for this game",
    }
}

/// The tag in the row of an option that some games do not get.
pub const NOT_ALL_GAMES: &str = "Not all games";

/// The tag in the row of an option that also sets the row of `other` to
/// Auto.
pub fn reset_tag(other: &str) -> &'static str {
    match other {
        DISPLAY_STYLE => "Style to Auto too",
        _ => "Rate to Auto too",
    }
}

/// Millihertz as hertz with three decimals, as the status line shows it:
/// `59.728`.
fn hz(mhz: u64) -> String {
    format!("{}.{:03}", mhz / 1_000, mhz % 1_000)
}

/// The reason of an option of the picture mode or refresh rows when the
/// run has no engine to ask.
pub const NO_DECISION: &str = "Not available now";

/// The text of an option of the picture mode or refresh rows while its
/// answer is in work. Three full stops: the font of the menus has no
/// ellipsis character.
pub const JUDGING: &str = neptron_ui::snapshot::IN_WORK;

/// Whom a page writes for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// Every game: Settings > Display, which writes the global level. Its
    /// options are judged for the reference sources
    /// (`neptron_modeline::policy::REFERENCE_SOURCES`).
    EveryGame,
    /// The game of the run: the Video page of the quick menu, which writes
    /// the game level. Its options are judged for that game.
    ThisGame,
}

impl Scope {
    /// The scope of a page that writes `level`.
    pub fn of_level(level: Level) -> Self {
        match level {
            Level::Global => Self::EveryGame,
            Level::System | Level::Game => Self::ThisGame,
        }
    }
}

/// What a set of the picture mode or the refresh choice does, by the rule
/// that builds its option in the menu (`picture_choices`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gate {
    /// The value is set alone.
    Set {
        /// What some games do not get, for the notice after the pick.
        note: Option<String>,
    },
    /// The value is set, and the other row (`other`, a key) to Auto at the
    /// same level, in the same write.
    SetWithReset {
        /// The key of the other row.
        other: &'static str,
        /// What some games do not get, for the notice after the pick.
        note: Option<String>,
    },
    /// The value is not set, for this reason.
    Refused(String),
}

/// The key and the Auto value of the row that is not `key`, for the
/// picture mode and the refresh choice.
pub fn other_row(key: &str) -> Option<(&'static str, &'static str)> {
    match key {
        DISPLAY_STYLE => Some((DISPLAY_REFRESH_POLICY, RefreshPolicy::Exact.key())),
        DISPLAY_REFRESH_POLICY => Some((DISPLAY_STYLE, PictureStyle::Auto.key())),
        _ => None,
    }
}

/// The label of the row of `key` in the menus.
pub fn row_label(key: &str) -> &'static str {
    match key {
        DISPLAY_STYLE => "Picture style",
        _ => "Refresh rate",
    }
}

/// What a set of `value` for `key` does, from the answers `choices` for a
/// page that writes for `scope`: the rule of the option in the menu. Every
/// other key is [`Gate::Set`].
pub fn gate(key: &str, value: &str, choices: Option<&PictureChoices>, scope: Scope) -> Gate {
    let Some((other, _)) = other_row(key) else {
        return Gate::Set { note: None };
    };
    let Some(choices) = choices else {
        return Gate::Refused(NO_DECISION.to_owned());
    };
    let choice = match key {
        DISPLAY_STYLE => choices
            .modes
            .iter()
            .find(|(s, _)| s.key() == value)
            .map(|(_, c)| c),
        _ => choices
            .refresh
            .iter()
            .find(|(r, _)| r.key() == value)
            .map(|(_, c)| c),
    };
    let Some(choice) = choice else {
        return Gate::Refused(format!("{value} is not a choice"));
    };
    let note = choice.not_for_every_game.map(|s| some_games_text(s, other));
    match &choice.answer {
        RowAnswer::Plain(_) => Gate::Set { note },
        RowAnswer::ResetsOther { .. } => Gate::SetWithReset { other, note },
        RowAnswer::Declined(declined) => Gate::Refused(decline_text(declined.reason, scope)),
    }
}

/// The pair that a pick of `value` for `key` stores, with `other`, the
/// value of the other row.
pub fn pair_of(key: &str, value: Value, other: Value) -> PicturePair {
    match key {
        DISPLAY_STYLE => PicturePair {
            style: value,
            refresh: other,
        },
        _ => PicturePair {
            style: other,
            refresh: value,
        },
    }
}

/// The notice of a pick that also sets the row of `other` to Auto at
/// `level`.
pub fn reset_notice(other: &str, level: Level) -> String {
    match level {
        Level::Game => format!("{} is set to Auto too.", row_label(other)),
        Level::System | Level::Global => format!(
            "{} is set to Auto too, {}.",
            row_label(other),
            level_phrase(level)
        ),
    }
}

/// The reason that the keep prompt does not move the picture pair of the
/// game to every game.
pub const SYSTEM_OWN_PICTURE: &str = "This system has its own picture settings";

/// The notice of a write for every game, or for the system, while the game
/// of the run holds its own picture pair.
pub const GAME_KEEPS_OWN_PICTURE: &str = "This game has its own picture settings and keeps them.";

/// The notice of a write for every game while the system of the game of
/// the run holds its own picture pair.
pub const SYSTEM_KEEPS_OWN_PICTURE: &str =
    "This system has its own picture settings and keeps them.";

/// The notice of a keep that `level` refuses, for `reason`.
pub fn not_kept_notice(level: Level, reason: &str) -> String {
    format!(
        "Not kept {}: {}. The choice stays for this game.",
        level_phrase(level),
        lower_first(reason)
    )
}

/// What a keep of the picture pair whose mode is `style` does, from the
/// answers `choices` of the level, judged with that pair stored: the
/// option of the mode gives the pair (`Ok`, with the note for the games
/// that do not get it), or the reason that the level refuses it.
///
/// # Errors
///
/// The reason, as text.
pub fn keep_answer(
    style: &str,
    choices: &PictureChoices,
    scope: Scope,
) -> Result<Option<String>, String> {
    let Some((_, choice)) = choices.modes.iter().find(|(s, _)| s.key() == style) else {
        return Err(format!("{style} is not a choice"));
    };
    match &choice.answer {
        RowAnswer::Plain(_) => Ok(choice
            .not_for_every_game
            .map(|s| some_games_text(s, DISPLAY_REFRESH_POLICY))),
        RowAnswer::ResetsOther { stored_pair, .. } => Err(decline_text(*stored_pair, scope)),
        RowAnswer::Declined(declined) => Err(decline_text(declined.reason, scope)),
    }
}

/// `text` with its first letter in lower case, for a reason after a colon.
/// A text that starts with a name keeps it: a picture mode ("Native fills
/// more ...", "Game speed ...") or "Auto".
pub fn lower_first(text: &str) -> String {
    let named = PictureStyle::ALL
        .into_iter()
        .map(mode_label)
        .any(|name| text.starts_with(name) && text[name.len()..].starts_with([' ', ':', '.']));
    if named {
        return text.to_owned();
    }
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// Which level a page reads and writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    /// The global level: the value every game inherits.
    Global,
    /// The game of the run: game, system, global, default.
    Game,
}

/// The rows of the display panel. In a game the Orientation row is
/// disabled.
pub fn display_page(config: &Config, names: Names<'_>, in_game: bool) -> SettingsPage {
    let mut rows: Vec<MenuItem> = DISPLAY_KEYS
        .iter()
        .filter_map(|key| {
            let interlace = names.video.and_then(|menu| menu.interlace);
            if *key == DISPLAY_INTERLACE && interlace.is_none() {
                return None;
            }
            let row = row(config, names, key, View::Global)?;
            Some(match (names.video, interlace) {
                _ if in_game && *key == DISPLAY_ORIENTATION => row.unavailable(ORIENTATION_IN_GAME),
                (Some(menu), _) if *key == DISPLAY_OUTPUT => video_output_row(row, menu, in_game),
                (Some(menu), Some(on)) if *key == DISPLAY_INTERLACE => {
                    interlace_row(row, on, menu.blocked.as_deref())
                }
                _ => row,
            })
        })
        .collect();
    rows.push(page_row(0, GRID_LABEL, GRID_PAGE, Icon::Grid));
    rows.push(position_row(
        page_row(19, POSITION_LABEL, POSITION_MONITOR_PAGE, Icon::Position),
        names.class,
    ));
    SettingsPage::new(DISPLAY_PAGE, "Display", rows)
}

/// The Video output row: the entries of the menu, with the entry in use
/// selected. Each other entry asks the confirm of its restart. An entry is
/// disabled in a game, when `validate` refuses it, when the file cannot be
/// written, and, for a machine restart, with no power control.
pub fn video_output_row(mut row: MenuItem, menu: &VideoMenu, in_game: bool) -> MenuItem {
    let options = menu
        .entries
        .iter()
        .map(|entry| {
            let mut option = ChoiceOption::new(shown_name(&entry.label));
            if let Some(help) = entry.help {
                option = option.with_detail(help);
            }
            if let Some(help) = entry.help_line {
                option = option.with_help(help);
            }
            if let Some(short) = &entry.short {
                option = option.with_short(short.clone());
            }
            let Some(kind) = entry.restart else {
                return match &entry.refused {
                    Some(reason) => option.unavailable(reason.clone()),
                    None => option,
                };
            };
            let reason = if in_game {
                Some(POWER_IN_GAME.to_owned())
            } else if let Some(blocked) = &menu.blocked {
                // The option list ends a reason with its own full stop.
                Some(blocked.trim_end_matches('.').to_owned())
            } else if kind == RestartKind::Machine && !menu.power {
                Some(POWER_NO_LAUNCHER.to_owned())
            } else {
                None
            };
            let message = crate::video_output::confirm_message(entry, kind);
            match reason {
                Some(reason) => option.unavailable(reason),
                None => option.with_confirm(CHANGE_QUESTION, message, RESTARTING),
            }
        })
        .collect();
    row.value = SettingValue::Choice {
        index: crate::video_output::in_use(&menu.entries),
        options,
    };
    row
}

/// The Interlace row of a board: the value of `[video]`, not of the
/// settings, so it reads `on` while that file has no line. The file is the
/// store, so the row writes the global level only, and a file that does
/// not parse disables it with the reason of the Video output row.
pub fn interlace_row(mut row: MenuItem, on: bool, blocked: Option<&str>) -> MenuItem {
    if let SettingValue::Choice { index, .. } = &mut row.value {
        *index = if on { 0 } else { 1 };
    }
    row.source = UiLevel::Global;
    row.scopes = Scopes {
        global: true,
        ..Scopes::NONE
    };
    match blocked {
        // The row ends a reason with its own full stop.
        Some(reason) => row.unavailable(reason.trim_end_matches('.').to_owned()),
        None => row,
    }
}

/// Gives the `Auto` option of the Video output row of `page` the connector
/// in use, `in_use`, as its detail, while the row has `Auto` chosen: it is
/// the connector that the info box shows. With a named connector chosen
/// the run does not know what `Auto` would give, so the option has no
/// detail. An option with a detail of its own keeps it.
pub fn name_auto_output(config: &Config, page: &mut SettingsPage, in_use: &str) {
    if in_use.is_empty() || in_use == AUTO {
        return;
    }
    let Some(key) = config
        .schema()
        .entries()
        .iter()
        .position(|e| e.key == DISPLAY_OUTPUT)
        .and_then(|p| u32::try_from(p).ok())
    else {
        return;
    };
    for row in page.rows.iter_mut().filter(|r| r.key == SettingKey(key)) {
        let SettingValue::Choice { index, options } = &mut row.value else {
            continue;
        };
        if let Some(auto) = options
            .get_mut(*index)
            .filter(|o| o.label == AUTO_LABEL && o.detail.is_empty())
        {
            auto.detail = in_use.to_owned();
        }
    }
}

/// The rows that end safe mode, at the end of the Display panel: `Keep
/// this picture` in every safe state, and `Try my settings again` after
/// failed boots. None outside safe mode.
pub fn safe_mode_rows(phase: Phase) -> Vec<MenuItem> {
    let Phase::Safe(reason) = phase else {
        return Vec::new();
    };
    let mut rows = vec![action(9, KEEP_PICTURE_LABEL, KEEP_PICTURE, Icon::Ok)];
    if reason == SafeReason::FailedBoots {
        rows.push(action(10, TRY_SETTINGS_LABEL, TRY_SETTINGS, Icon::Restart));
    }
    rows
}

/// The rows of the audio panel.
pub fn audio_page(config: &Config, names: Names<'_>) -> SettingsPage {
    let rows = AUDIO_KEYS
        .iter()
        .filter_map(|key| row(config, names, key, View::Global))
        .collect();
    SettingsPage::new(AUDIO_PAGE, "Audio", rows)
}

/// The rows of the Input panel: the pad of each player, each pad on an
/// extra port, the keyboard, and the input settings.
pub fn input_page(
    config: &Config,
    names: Names<'_>,
    roster: &Roster,
    kinds: &[Option<&'static str>; neptron_input::MAX_PORTS as usize],
) -> SettingsPage {
    let kind = |port: u8| kinds.get(usize::from(port)).copied().flatten();
    let mut rows = Vec::new();
    for (port, n) in (0..PLAYER_PORTS).zip(1u32..) {
        let label = port_label(port);
        rows.push(match roster.get(port) {
            Some(entry) => pad_row(PLAYER_ROW_FIRST + n - 1, port, (entry, kind(port)), &label),
            None => text_row(PLAYER_ROW_FIRST + n - 1, &label, NO_PAD, Icon::Input),
        });
    }
    let extra = (PLAYER_PORTS..neptron_input::MAX_PORTS)
        .filter_map(|port| roster.get(port).map(|entry| (port, entry)));
    for ((port, entry), n) in extra.zip(EXTRA_ROW_FIRST..) {
        rows.push(pad_row(n, port, (entry, kind(port)), EXTRA_PAD_LABEL));
    }
    rows.push(text_row(28, KEYBOARD_LABEL, "Player 1", Icon::Keyboard));
    rows.extend(
        INPUT_KEYS
            .iter()
            .filter_map(|key| row(config, names, key, View::Global)),
    );
    SettingsPage::new(INPUT_PAGE, "Input", rows)
}

/// The label of the row of the pad on `port`, and the title of its page:
/// `Player 1` to `Player 4`, or `Extra controller`.
pub fn port_label(port: u8) -> String {
    if port < PLAYER_PORTS {
        format!("Player {}", port + 1)
    } else {
        EXTRA_PAD_LABEL.to_owned()
    }
}

/// The row of the pad on `port`: a present pad opens its page, an away
/// pad is an information row.
fn pad_row(
    n: u32,
    port: u8,
    (entry, kind): (&RosterEntry, Option<&'static str>),
    label: &str,
) -> MenuItem {
    let icon = if port < PLAYER_PORTS {
        Icon::Input
    } else {
        Icon::ExtraPad
    };
    if !entry.present {
        return text_row(n, label, &pad_text(entry, kind, label, ROW_MAX_CHARS), icon);
    }
    MenuItem::new(
        SettingKey(ACTION_KEY_BASE + n),
        label,
        SettingValue::Link {
            page: crate::pad_page::pad_page(port),
            text: pad_text(entry, kind, label, LINK_ROW_MAX_CHARS),
        },
    )
    .with_icon(icon)
}

/// The key of the row of the Input panel that shows the pad on `port` of
/// `roster`, or `None` when the port has no pad.
pub fn input_row_key(roster: &Roster, port: u8) -> Option<SettingKey> {
    roster.get(port)?;
    let n = if port < PLAYER_PORTS {
        PLAYER_ROW_FIRST + u32::from(port)
    } else {
        let before = roster
            .ports()
            .iter()
            .take(usize::from(port))
            .skip(usize::from(PLAYER_PORTS))
            .flatten()
            .count();
        EXTRA_ROW_FIRST + u32::try_from(before).ok()?
    };
    Some(SettingKey(ACTION_KEY_BASE + n))
}

/// The row number of the row of player 1. The rows of players 2 to 4
/// follow.
const PLAYER_ROW_FIRST: u32 = 20;

/// The row number of the first extra pad row. The rows of the 4 extra
/// ports follow, before the keyboard row.
const EXTRA_ROW_FIRST: u32 = 24;

/// The text of the row of a pad: its name, with `(away)` when it went
/// away, or the kind of a present pad when the player or the list of
/// NEPTRON gave it, else its [`pad_note`], `(generic)` or `(custom)`.
/// The name is cut so that the row with `label` fits.
fn pad_text(
    entry: &RosterEntry,
    kind: Option<&'static str>,
    label: &str,
    max_chars: usize,
) -> String {
    let suffix = if entry.present {
        kind.or(pad_note(entry.map))
            .map_or_else(String::new, |note| format!(" ({note})"))
    } else {
        AWAY_SUFFIX.to_owned()
    };
    let room = max_chars
        .saturating_sub(label.chars().count() + 1)
        .saturating_sub(suffix.chars().count());
    format!("{}{suffix}", fit_name(&entry.pad.name, room))
}

/// `name` in at most `room` characters: a character that the font does not
/// have shows as `?`, and a name that is too long ends with `...`.
pub(crate) fn fit_name(name: &str, room: usize) -> String {
    let shown: Vec<char> = name
        .chars()
        .map(|c| {
            if has_glyph(c) && !c.is_control() {
                c
            } else {
                '?'
            }
        })
        .collect();
    if shown.len() <= room {
        return shown.into_iter().collect();
    }
    let keep = room.saturating_sub(3);
    let kept: String = shown[..keep].iter().collect();
    // A space before the mark reads as a word cut off: `Gamepad...`, not
    // `Gamepad ...`.
    format!("{}...", kept.trim_end())
}

/// The rows of the first page of the quick menu: resume, quit, the volume
/// of the game, the Controls page, the Controller of the game, the video
/// page, the Disc page for a game whose core holds two discs or more
/// (`discs`) and the Settings page. The shell puts the save state rows
/// after quit
/// ([`crate::state_pages::place_quick_rows`]). `pad` is the name of the
/// analog pad of the core; with none the Controller row is disabled.
/// `game_options` says whether the core shows an option on the system of
/// the game; with none the Game options row is disabled.
pub fn quick_menu_page(
    config: &Config,
    names: Names<'_>,
    discs: Option<DiscState>,
    pad: Option<&str>,
    game_options: bool,
) -> SettingsPage {
    let mut rows = vec![
        action(1, RESUME_LABEL, RESUME, Icon::Resume),
        action(3, QUIT_LABEL, QUIT_GAME, Icon::Quit),
    ];
    rows.extend(
        QUICK_MENU_KEYS
            .iter()
            .filter_map(|key| row(config, names, key, View::Game)),
    );
    rows.push(crate::controls_page::controls_row());
    rows.extend(controller_row(config, names, pad));
    rows.push(crate::core_pages::game_options_row(game_options));
    rows.push(page_row(
        2,
        PICTURE_PAGE_LABEL,
        VIDEO_PAGE,
        Icon::PictureStyle,
    ));
    rows.push(position_row(
        page_row(20, POSITION_LABEL, POSITION_CHOICE_PAGE, Icon::Position),
        names.class,
    ));
    if discs.is_some_and(|d| d.count >= 2) {
        rows.push(page_row(9, DISC_LABEL, DISC_PAGE, Icon::Disc));
    }
    rows.push(page_row(5, SETTINGS_LABEL, SETTINGS_PAGE, Icon::Settings));
    SettingsPage::new(QUICK_MENU_PAGE, "Quick menu", rows)
}

/// The Controller row of a game, at the game level: the analog pad of the
/// core, named by `pad`, or the plain pad. With no `pad` the core plays on
/// the plain pad whatever the value, so the row is disabled.
fn controller_row(config: &Config, names: Names<'_>, pad: Option<&str>) -> Option<MenuItem> {
    let item = row(config, names, INPUT_PAD_TYPE, View::Game)?;
    let Some(name) = pad else {
        return Some(item.unavailable(PAD_NOT_FOR_SYSTEM));
    };
    let mut item = item;
    if let SettingValue::Choice { options, .. } = &mut item.value
        && let Some(analog) = options.first_mut()
    {
        analog.label = name.to_owned();
    }
    Some(item)
}

/// The row that scans the games folder again: disabled while a scan runs
/// and during a game.
pub fn rescan_row(scanning: bool, in_game: bool) -> MenuItem {
    match (scanning, in_game) {
        (_, true) => action(4, RESCAN_LABEL, RESCAN_GAMES, Icon::Scan).unavailable(RESCAN_IN_GAME),
        (true, false) => {
            action(4, RESCAN_LABEL, RESCAN_GAMES, Icon::Scan).unavailable(SCANNING_REASON)
        }
        (false, false) => action(4, RESCAN_LABEL, RESCAN_GAMES, Icon::Scan),
    }
}

/// The rows of the Library panel: the rescan of the games folder. The
/// panel is listed in a game too, where its row is disabled.
pub fn library_page(scanning: bool, in_game: bool) -> SettingsPage {
    SettingsPage::new(LIBRARY_PAGE, "Library", vec![rescan_row(scanning, in_game)])
}

/// The rows of the Machine panel: the BIOS files page, always enabled, as
/// it changes nothing; reboot and shut down, each behind a
/// confirm question, and the format of the share partition when the
/// storage script offers it (`offer`); with no offer that row is absent,
/// since no other state has a format that fixes it. With no power
/// control (`power`) every power and format row is disabled; in a game
/// too, and the panel is still listed. After a request of this run that
/// was not saved or that waits for the next restart (`format`), the format
/// row is disabled. The last row opens the Advanced page, always enabled:
/// its setting changes nothing until the next start.
pub fn system_page(
    in_game: bool,
    power: bool,
    offer: Option<&FormatOffer>,
    format: FormatRow,
) -> SettingsPage {
    let reason = match (power, in_game) {
        (false, _) => Some(POWER_NO_LAUNCHER),
        (true, true) => Some(POWER_IN_GAME),
        (true, false) => None,
    };
    let bios_row = page_row(10, BIOS_FILES_LABEL, BIOS_PAGE, Icon::File);
    let rows = [
        action(6, REBOOT_LABEL, REBOOT, Icon::Restart).with_confirm(
            "Restart NEPTRON?",
            "Settings and saves are written first. Then the machine starts again.",
            "Restarting...",
        ),
        action(7, SHUT_DOWN_LABEL, POWER_OFF, Icon::Power).with_confirm(
            "Shut down NEPTRON?",
            "Settings and saves are written first. Then the machine turns off.",
            "Shutting down...",
        ),
    ];
    let format_row = offer.map(|offer| {
        action(8, FORMAT_SHARE_LABEL, FORMAT_SHARE, Icon::Format).with_confirm(
            "Format the share partition?",
            format!(
                "NEPTRON finds no file system it can read on the partition for games ({}). Formatting it erases everything on it.",
                offer.size_text()
            ),
            "Formatting at the next start...",
        )
    });
    let format_row = format_row.map(|row| match (reason, format) {
        (None, FormatRow::NotSaved) => row.unavailable(FORMAT_NOT_SAVED),
        (None, FormatRow::Written) => row.unavailable(FORMAT_NEXT_RESTART),
        _ => row,
    });
    let advanced_row = page_row(29, ADVANCED_LABEL, ADVANCED_PAGE, Icon::Advanced);
    let rows = std::iter::once(bios_row)
        .chain(rows.into_iter().chain(format_row).map(|row| match reason {
            Some(reason) => row.unavailable(reason),
            None => row,
        }))
        .chain(std::iter::once(advanced_row))
        .collect();
    SettingsPage::new(SYSTEM_PAGE, "Machine", rows)
}

/// The label of the Machine row that opens [`ADVANCED_PAGE`], and its
/// title.
pub const ADVANCED_LABEL: &str = "Advanced";

/// The setting rows of the Advanced page.
pub const ADVANCED_KEYS: [&str; 1] = [DISPLAY_SCANOUT];

/// The rows of the Advanced page: the settings of the machine that a
/// player who does not look for them never needs, at the global level.
pub fn advanced_page(config: &Config, names: Names<'_>) -> SettingsPage {
    let rows = ADVANCED_KEYS
        .iter()
        .filter_map(|key| row(config, names, key, View::Global))
        .collect();
    SettingsPage::new(ADVANCED_PAGE, ADVANCED_LABEL, rows)
}

/// The rows of the Network panel: one address row for each port, the
/// `Machine name` row of the setting with the name of the next start and the
/// collision warning, the host name, the state of the share and, with the
/// share on, its mDNS name and how to reach it. With no read yet (`None`)
/// or an unknown status, the address row and the name rows alone: the
/// host name comes from the same file. With no valid host name the host
/// name rows go, and the share paths use the first address, or go too when
/// there is none.
pub fn network_page(
    config: &Config,
    names: Names<'_>,
    info: Option<&NetworkInfo>,
    name: &NameInfo,
) -> SettingsPage {
    let mut rows = match info {
        None => vec![text_row(11, ADDRESS_LABEL, ADDRESS_READING, Icon::Port)],
        Some(NetworkInfo::Unknown { .. }) => {
            vec![text_row(11, ADDRESS_LABEL, ADDRESS_NOT_KNOWN, Icon::Port)]
        }
        Some(NetworkInfo::Known { status, share_on }) => {
            let mut rows: Vec<MenuItem> = status
                .addresses
                .iter()
                .zip(ADDRESS_KEY_BASE..)
                .map(|(a, key)| {
                    MenuItem::new(
                        SettingKey(key),
                        format!("{ADDRESS_LABEL} {}", a.port),
                        SettingValue::Text(a.ipv4.to_string()),
                    )
                    .with_icon(Icon::Port)
                })
                .collect();
            if rows.is_empty() {
                rows.push(text_row(11, ADDRESS_LABEL, NO_ADDRESS, Icon::Port));
            }
            rows.extend(name_rows(config, names, name));
            // mDNS runs only with the share on: the share script starts
            // `mdnsd` with the SMB server.
            let mdns = status
                .host_name
                .as_ref()
                .filter(|_| *share_on)
                .map(|name| format!("{name}.local"));
            let target = status
                .addresses
                .first()
                .map(|a| a.ipv4.to_string())
                .or_else(|| mdns.clone());
            if let Some(name) = &status.host_name {
                rows.push(text_row(12, NAME_IN_USE_LABEL, name, Icon::Name));
            }
            if let Some(mdns) = &mdns {
                rows.push(text_row(13, LOCAL_NAME_LABEL, mdns, Icon::Name));
            }
            rows.push(text_row(
                14,
                SHARE_LABEL,
                if *share_on { "On" } else { "Off" },
                Icon::Share,
            ));
            if *share_on {
                if let Some(target) = &target {
                    rows.push(text_row(
                        15,
                        WINDOWS_LABEL,
                        &format!("\\\\{target}\\share"),
                        Icon::Computer,
                    ));
                    rows.push(text_row(
                        16,
                        UNIX_LABEL,
                        &format!("smb://{target}/share"),
                        Icon::Computer,
                    ));
                }
                rows.push(text_row(17, SHARE_USER_LABEL, SHARE_ACCOUNT, Icon::User));
                rows.push(text_row(18, SHARE_PASSWORD_LABEL, SHARE_ACCOUNT, Icon::Key));
            }
            rows
        }
    };
    if !matches!(info, Some(NetworkInfo::Known { .. })) {
        rows.extend(name_rows(config, names, name));
    }
    SettingsPage::new(NETWORK_PAGE, "Network", rows)
}

/// The setting rows of the Network panel.
pub const NETWORK_KEYS: [&str; 1] = [NETWORK_NAME];

/// The label of the row of the name setting.
pub const NAME_LABEL: &str = "Machine name";

/// The label of the row with the name of the next start.
pub const NEXT_NAME_LABEL: &str = "Name at next start";

/// The label of the row of the collision warning.
pub const NAME_WARNING_LABEL: &str = "Warning";

/// The text of the row of the collision warning.
pub const NAME_CONFLICT_TEXT: &str = "Another machine has this name";

/// The label of the `auto` option of a row that names a thing: the video
/// output, the screen type, the TV standard, the audio output and the
/// machine name. The value column of the name row shows it alone, as the
/// `Name in use` row shows the name.
pub const AUTO_LABEL: &str = "Auto";

/// The label of the `auto` option of the name row: `Auto` and the
/// automatic name of the machine, when the boot gave one.
pub fn automatic_name_label(name: &NameInfo) -> String {
    match &name.record {
        Some(record) => format!("{AUTO_LABEL} ({})", record.automatic),
        None => AUTO_LABEL.to_owned(),
    }
}

/// The label of the option `value` of a row that names a thing: `Auto` for
/// `auto`, which the files keep in lower case, else the value.
pub fn shown_name(value: &str) -> &str {
    if value == AUTO { AUTO_LABEL } else { value }
}

/// The `Machine name` row of the setting, the name that the setting gives at the
/// next start when it differs from the name in use, and the collision
/// warning.
fn name_rows(config: &Config, names: Names<'_>, name: &NameInfo) -> Vec<MenuItem> {
    let mut rows = Vec::new();
    if let Some(mut row) = row(config, names, NETWORK_NAME, View::Global) {
        if let SettingValue::Choice { options, .. } = &mut row.value
            && let Some(auto) = options.first_mut()
        {
            auto.label = automatic_name_label(name);
            auto.short = Some(AUTO_LABEL.to_owned());
        }
        rows.push(row);
    }
    if let Some(record) = &name.record {
        let setting = neptron_platform::name_setting(Some(config.text(NETWORK_NAME).as_str()));
        let next = neptron_platform::name_in_use(&setting, &record.automatic);
        if next != record.name {
            rows.push(text_row(19, NEXT_NAME_LABEL, next.as_str(), Icon::Name));
        }
        if name.conflict {
            rows.push(text_row(
                20,
                NAME_WARNING_LABEL,
                NAME_CONFLICT_TEXT,
                Icon::Warning,
            ));
        }
    }
    rows
}

/// The page of the BIOS files, under Settings > Machine.
pub const BIOS_PAGE: PageId = PageId(0x0200);

/// The Disc page of the quick menu.
pub const DISC_PAGE: PageId = PageId(0x0201);

/// The page of the quick menu that asks which level the picture position
/// changes: this game or this system.
pub const POSITION_CHOICE_PAGE: PageId = PageId(0x0202);

/// The label of the quick menu row that opens [`VIDEO_PAGE`], the picture
/// settings of the game, and the title of that page.
pub const PICTURE_PAGE_LABEL: &str = "Picture";

/// The label of the rows that open the picture position, and the title of
/// [`POSITION_CHOICE_PAGE`].
pub const POSITION_LABEL: &str = "Picture position";

/// The label of the Display row that opens the grid pattern.
pub const GRID_LABEL: &str = "Grid pattern";
/// The label of the Input row of the keyboard.
pub const KEYBOARD_LABEL: &str = "Keyboard";
/// The label of the quick menu row that goes back to the game.
pub const RESUME_LABEL: &str = "Resume";
/// The label of the quick menu row that opens the Settings page. The shell
/// puts the Continue next time row before it.
pub const SETTINGS_LABEL: &str = "Settings";
/// The label of the quick menu row that ends the game.
pub const QUIT_LABEL: &str = "Quit game";
/// The label of the Network row with the name the machine has now.
pub const NAME_IN_USE_LABEL: &str = "Name in use";
/// The label of the Network row with the `.local` name of the share.
pub const LOCAL_NAME_LABEL: &str = "Local name";
/// The label of the Network row that says whether the share is on.
pub const SHARE_LABEL: &str = "Share";
/// The label of the Network row with the share path for Windows.
pub const WINDOWS_LABEL: &str = "Windows";
/// The label of the Network row with the share address for macOS and Linux.
pub const UNIX_LABEL: &str = "macOS, Linux";
/// The label of the Network row with the user of the share.
pub const SHARE_USER_LABEL: &str = "Share user";
/// The label of the Network row with the password of the share.
pub const SHARE_PASSWORD_LABEL: &str = "Share password";

/// The row that opens the picture position: disabled on a flat panel,
/// which has no picture position (OP-123).
fn position_row(row: MenuItem, class: DisplayClass) -> MenuItem {
    if class == DisplayClass::FlatPanel {
        row.unavailable(NOT_USED_ON_A_PANEL)
    } else {
        row
    }
}

/// The rows of [`POSITION_CHOICE_PAGE`]: the picture position of this
/// game, or of this system.
pub fn position_choice_page() -> SettingsPage {
    SettingsPage::new(
        POSITION_CHOICE_PAGE,
        POSITION_LABEL,
        vec![
            page_row(21, "This game", POSITION_GAME_PAGE, Icon::Game),
            page_row(22, "This system", POSITION_SYSTEM_PAGE, Icon::System),
        ],
    )
}

/// The label of the Machine row that opens [`BIOS_PAGE`], and its title.
pub const BIOS_FILES_LABEL: &str = "BIOS files";

/// The text of the row of the BIOS files page when no system needs one.
pub const NO_BIOS_NEEDED: &str = "None needed";

/// The second sentence of the help line of a BIOS row with a good copy.
pub const BIOS_HELP_FOUND: &str = "Games use the file shown.";

/// The second sentence of the help line of a BIOS row with a wrong file.
pub const BIOS_HELP_WRONG: &str = "The file shown is not a good copy.";

/// The second sentence of the help line of a BIOS row with no copy.
pub const BIOS_HELP_MISSING: &str = "Put a good copy in the bios folder.";

/// The text of the row of the BIOS files page before the first survey.
pub const BIOS_READING: &str = "Reading...";

/// The label of the quick menu row that opens [`DISC_PAGE`], and its title.
pub const DISC_LABEL: &str = "Disc";

/// Why the row of the disc in the drive cannot be chosen.
pub const IN_THE_DRIVE: &str = "In the drive";

/// The action of the row of the first disc; the disc at index `i` has the
/// action `DISC_ACTION_FIRST + i`.
pub const DISC_ACTION_FIRST: u32 = 0x0200;

/// The most discs that the Disc page lists.
pub const DISC_ROWS_MAX: u32 = 64;

/// The first key of the rows of the BIOS files page and of the Disc page.
const LIST_KEY_BASE: u32 = ACTION_KEY_BASE + 0x200;

/// The disc index of a row of the Disc page, from its action.
pub fn disc_of_action(id: ActionId) -> Option<u32> {
    id.0.checked_sub(DISC_ACTION_FIRST)
        .filter(|i| *i < DISC_ROWS_MAX)
}

/// The rows of the BIOS files page: one for each BIOS file of each system
/// that has some, with its status and the file name
/// (`docs/spec/disc-games.md`, section 10.2), then one for each BIOS set
/// that Naomi and Atomiswave games need (`docs/spec/naomi-bios.md`,
/// section 3). `None` before the first survey of the run.
pub fn bios_page(survey: Option<&BiosSurvey>) -> SettingsPage {
    let rows = match survey {
        None => vec![bios_note(BIOS_READING)],
        Some(survey) if survey.systems().is_empty() && survey.boards().is_empty() => {
            vec![bios_note(NO_BIOS_NEEDED)]
        }
        Some(survey) => {
            let files = survey.systems().iter().flat_map(|system| {
                bios_rows(&system.entries).into_iter().map(move |row| {
                    let label = match row.region {
                        Some(region) => format!("{} ({})", system.name, region.word()),
                        None => system.name.clone(),
                    };
                    (label, row.text, row.help)
                })
            });
            let boards = survey
                .boards()
                .iter()
                .map(|board| (board.name.clone(), board_text(board), board_help(board)));
            files
                .chain(boards)
                .zip(LIST_KEY_BASE..)
                .map(|((label, text, help), key)| {
                    MenuItem::new(SettingKey(key), label, SettingValue::Text(text)).with_help(help)
                })
                .collect()
        }
    };
    SettingsPage::new(BIOS_PAGE, BIOS_FILES_LABEL, rows)
}

/// The one row of the BIOS files page before a survey or with nothing to
/// list. The page is a data list: its rows have no icon.
fn bios_note(text: &str) -> MenuItem {
    MenuItem::new(
        SettingKey(ACTION_KEY_BASE + 0x300),
        BIOS_FILES_LABEL,
        SettingValue::Text(text.to_owned()),
    )
}

/// The value of the row of a BIOS set: its state and the zip name.
fn board_text(board: &BoardBios) -> String {
    let state = if board.is_found() { "Found" } else { "Missing" };
    format!("{state}: {}", board.file())
}

/// The help line of the row of a BIOS set: how many games use a found
/// set, or the first folder, in path order, that lacks it. The help box
/// has two lines, so the line of a missing set gives the place only.
fn board_help(board: &BoardBios) -> String {
    let games = board.games();
    match board.first_missing() {
        None if games == 1 => "1 game uses it. It is next to the game.".to_owned(),
        None => format!("{games} games use it. It is next to the games."),
        Some(folder) if games == 1 => format!("Put it in roms/{folder}, next to the game."),
        Some(folder) => format!("Put it in roms/{folder}, next to the games."),
    }
}

/// One row of the BIOS files page.
struct BiosRow {
    region: Option<Region>,
    text: String,
    help: String,
}

/// The rows of the BIOS files page for the entries of one system: each
/// entry with no region alone, and one row for each region, in file order.
/// A region shows the found version that a game gets (the first found in
/// file order), else the first file of a wrong copy, else its preferred
/// file (the first entry) as missing.
fn bios_rows(entries: &[BiosEntry]) -> Vec<BiosRow> {
    let mut rows: Vec<BiosRow> = Vec::new();
    let mut done: Vec<Region> = Vec::new();
    for entry in entries {
        let Some(region) = entry.file.region else {
            rows.push(BiosRow {
                region: None,
                text: bios_text(entry),
                help: bios_help(1, &entry.status),
            });
            continue;
        };
        if done.contains(&region) {
            continue;
        }
        done.push(region);
        let group = || {
            entries
                .iter()
                .filter(move |e| e.file.region == Some(region))
        };
        let shown = group()
            .find(|e| e.is_found())
            .or_else(|| group().find(|e| matches!(e.status, BiosStatus::Wrong(_))))
            .unwrap_or(entry);
        rows.push(BiosRow {
            region: Some(region),
            text: bios_text(shown),
            help: bios_help(group().count(), &shown.status),
        });
    }
    rows
}

/// The help line of a BIOS row: how many versions the row accepts, and
/// what its state asks of the player (`docs/spec/disc-games.md`, section
/// 10.2).
fn bios_help(versions: usize, status: &BiosStatus) -> String {
    let next = match status {
        BiosStatus::Found(_) => BIOS_HELP_FOUND,
        BiosStatus::Wrong(_) => BIOS_HELP_WRONG,
        BiosStatus::Missing => BIOS_HELP_MISSING,
    };
    if versions == 1 {
        format!("1 version of this BIOS works. {next}")
    } else {
        format!("{versions} versions of this BIOS work. {next}")
    }
}

/// The value of a BIOS row: its state and the file name.
fn bios_text(entry: &BiosEntry) -> String {
    let state = match entry.status {
        BiosStatus::Found(_) => "Found",
        BiosStatus::Wrong(_) => "Wrong file",
        BiosStatus::Missing => "Missing",
    };
    format!("{state}: {}", entry.file.file)
}

/// The rows of the Disc page: one for each disc of the core, at most
/// [`DISC_ROWS_MAX`]. `numbers` gives the number of each disc of a group of
/// files; a disc beyond it takes its position. The disc in the drive is
/// disabled.
pub fn disc_page(discs: DiscState, numbers: &[u8]) -> SettingsPage {
    let rows = (0..discs.count.min(DISC_ROWS_MAX))
        .map(|i| {
            let number = numbers.get(i as usize).map_or(i + 1, |n| u32::from(*n));
            let row = MenuItem::new(
                SettingKey(LIST_KEY_BASE + i),
                format!("{DISC_LABEL} {number}"),
                SettingValue::Action(ActionId(DISC_ACTION_FIRST + i)),
            )
            .with_icon(Icon::Disc);
            if i == discs.index {
                row.unavailable(IN_THE_DRIVE)
            } else {
                row
            }
        })
        .collect();
    SettingsPage::new(DISC_PAGE, DISC_LABEL, rows)
}

/// The rows of the video page of the quick menu: the display settings of
/// the game.
pub fn video_page(config: &Config, names: Names<'_>) -> SettingsPage {
    let rows = VIDEO_KEYS
        .iter()
        .filter_map(|key| row(config, names, key, View::Game))
        .collect();
    SettingsPage::new(VIDEO_PAGE, PICTURE_PAGE_LABEL, rows)
}

/// The schema entry of a row key.
pub fn entry(config: &Config, key: SettingKey) -> Option<&Entry> {
    config.schema().entries().get(key.0 as usize)
}

/// The schema value of a menu value for `entry`. `None` for a value of
/// the wrong kind or out of the options.
pub fn value_of(entry: &Entry, value: UiValue, names: Names<'_>, config: &Config) -> Option<Value> {
    match (entry.kind, value) {
        (Kind::Bool { .. }, UiValue::Toggle(v)) => Some(Value::Bool(v)),
        (Kind::Int { .. }, UiValue::Number(n)) => Some(Value::Int(n)),
        (Kind::Int { min, max, .. }, UiValue::Choice(i))
            if entry.key == INPUT_MENU_HOLD_START_SECONDS =>
        {
            let seconds = min.checked_add(i64::try_from(i).ok()?)?;
            (seconds <= max).then_some(Value::Int(seconds))
        }
        (Kind::Choice { choices, .. }, UiValue::Choice(i)) => menu_choices(entry.key, choices)
            .get(i)
            .map(|c| Value::Text((*c).to_owned())),
        (Kind::Name { .. } | Kind::Text { .. }, UiValue::Choice(i)) => {
            names_of(entry.key, names, config)
                .get(i)
                .cloned()
                .map(Value::Text)
        }
        _ => None,
    }
}

/// The UI level of a settings level.
pub fn ui_level(level: Level) -> UiLevel {
    match level {
        Level::Global => UiLevel::Global,
        Level::System => UiLevel::System,
        Level::Game => UiLevel::Game,
    }
}

/// The settings level of a UI level; `None` for the default level, which
/// is never written.
pub fn settings_level(level: UiLevel) -> Option<Level> {
    match level {
        UiLevel::Default => None,
        UiLevel::Global => Some(Level::Global),
        UiLevel::System => Some(Level::System),
        UiLevel::Game => Some(Level::Game),
    }
}

/// The choices of `key` in the order of the menus: the picture modes in
/// [`PICTURE_MODE_MENU_ORDER`], every other key in the order of the
/// schema. A menu option maps to the value at its place in this list.
pub fn menu_choices(key: &str, choices: &'static [&'static str]) -> Vec<&'static str> {
    if key != DISPLAY_STYLE {
        return choices.to_vec();
    }
    PICTURE_MODE_MENU_ORDER
        .iter()
        .map(|style| style.key())
        .filter(|k| choices.contains(k))
        .collect()
}

fn row(config: &Config, names: Names<'_>, key: &str, view: View) -> Option<MenuItem> {
    let position = config
        .schema()
        .entries()
        .iter()
        .position(|e| e.key == key)?;
    let entry = &config.schema().entries()[position];
    if !entry.shown(names.class) {
        return None;
    }
    let resolved = match view {
        View::Global => config.resolved_global(key)?,
        View::Game => config.resolved(key)?,
    };
    let value = match entry.kind {
        Kind::Bool { .. } => SettingValue::Toggle(resolved.value == Value::Bool(true)),
        Kind::Int { min, max, .. } if key == INPUT_MENU_HOLD_START_SECONDS => {
            hold_choice(&resolved.value, min, max)
        }
        Kind::Int { min, max, .. } => SettingValue::Number {
            value: match resolved.value {
                Value::Int(v) => v,
                _ => min,
            },
            min,
            max,
            step: if key == DISPLAY_SCANLINE_STRENGTH || key == AUDIO_VOLUME {
                5
            } else {
                1
            },
            unit: unit(key).to_owned(),
        },
        Kind::Choice { choices, .. } => {
            let ordered = menu_choices(key, choices);
            SettingValue::Choice {
                index: ordered
                    .iter()
                    .position(|c| resolved.value == Value::Text((*c).to_owned()))
                    .unwrap_or(0),
                options: ordered
                    .iter()
                    .map(|c| choice_option(key, c, names))
                    .collect(),
            }
        }
        Kind::Name { .. } | Kind::Text { .. } => {
            let options = names_of(key, names, config);
            SettingValue::Choice {
                index: options
                    .iter()
                    .position(|n| resolved.value == Value::Text(n.clone()))
                    .unwrap_or(0),
                options: options
                    .into_iter()
                    .map(|n| name_option(key, n, names))
                    .collect(),
            }
        }
    };
    let mut item = MenuItem::new(
        SettingKey(u32::try_from(position).ok()?),
        entry.label,
        value,
    );
    item.source = match resolved.source {
        Source::Game => UiLevel::Game,
        Source::System => UiLevel::System,
        Source::Global => UiLevel::Global,
        Source::Default => UiLevel::Default,
    };
    item.scopes = match (view, key) {
        // A pick writes `[video]` and restarts, so the next start opens
        // the new connector.
        (View::Global, DISPLAY_OUTPUT) if names.video.is_some() => Scopes {
            global: true,
            ..Scopes::NONE
        },
        // A run with no connector of its own shows the row only.
        (_, DISPLAY_OUTPUT) => Scopes::NONE,
        (View::Global, _) => Scopes {
            global: entry.levels.allows(Level::Global),
            ..Scopes::NONE
        },
        (View::Game, _) => Scopes {
            global: entry.levels.allows(Level::Global),
            system: entry.levels.allows(Level::System),
            game: entry.levels.allows(Level::Game),
        },
    };
    item.live = entry.live;
    if let Some(reason) = not_used(entry, names.class) {
        item = item.unavailable(reason);
    } else if key == DISPLAY_TV_60HZ_GAMES
        && crate::display::tv_standard(&config.tv()) != Some(TvStandard::Pal)
    {
        item = item.unavailable(ONLY_WITH_PAL);
    }
    item.icon = crate::menu_icons::setting_icon(key);
    Some(item)
}

/// The reason a row of `entry` is disabled on a display of `class`, or
/// `None` when the setting has an effect there.
pub fn not_used(entry: &Entry, class: DisplayClass) -> Option<&'static str> {
    if entry.applies_to.applies(class) {
        return None;
    }
    Some(match class {
        DisplayClass::Tv => NOT_USED_ON_A_TV,
        DisplayClass::Crt | DisplayClass::FlatPanel => NOT_USED_ON_A_PANEL,
    })
}

/// The options of a row that names a thing: `auto`, then what the run
/// found. A value in the settings that the run did not find stays an
/// option, so the row shows it.
fn names_of(key: &str, names: Names<'_>, config: &Config) -> Vec<String> {
    let mut options = vec![AUTO.to_owned()];
    match key {
        DISPLAY_MONITOR => {
            if names.detected.panel.is_some() {
                options.push(FLAT.to_owned());
            }
            options.extend(names.presets.profiles().iter().map(|p| p.id.clone()));
        }
        DISPLAY_OUTPUT => match names.video {
            // The store of the row is `[video]`, not the settings.
            Some(menu) => return menu.entries.iter().map(|e| e.label.clone()).collect(),
            None => options.extend(names.detected.outputs.iter().cloned()),
        },
        AUDIO_OUTPUT => options.extend(names.outputs.iter().map(|o| o.name.clone())),
        NETWORK_NAME => options.extend(neptron_platform::PICK_LIST.map(str::to_owned)),
        _ => {}
    }
    let current = config.text(key);
    if !options.contains(&current) {
        options.push(current);
    }
    options
}

/// The option of a row that names a thing: `auto` and `flat` of the
/// screen type say what they drive, the panel's name and native mode, and
/// a screen type shows its name. An audio output shows its short label,
/// with the device part of its raw name as the detail.
fn name_option(key: &str, name: String, names: Names<'_>) -> ChoiceOption {
    if key == AUDIO_OUTPUT {
        return output_option(name, names.outputs);
    }
    let detail = match (key, name.as_str()) {
        (DISPLAY_MONITOR, AUTO) => Some(names.detected.auto_text()),
        (DISPLAY_MONITOR, FLAT) => names.detected.flat_text(),
        _ => None,
    };
    let outside = (key == DISPLAY_MONITOR)
        .then(|| outside_board_class(&name, names))
        .flatten();
    let refused = key == DISPLAY_MONITOR && !preset_has_grid_mode(&name, names);
    let option = match key {
        DISPLAY_MONITOR => screen_type_option(name),
        _ => ChoiceOption::new(shown_name(&name)),
    };
    let option = match detail {
        Some(detail) => option.with_detail(detail),
        None => option,
    };
    // The grid reason comes first: no setting makes the mode, so the
    // class of the board does not matter for it.
    if refused {
        option.unavailable(NO_GRID_MODE)
    } else if let Some(reason) = outside {
        option.unavailable(reason)
    } else {
        option
    }
}

/// The reason that the screen type `id` cannot be chosen while a board
/// drives the screen: a preset outside the class of its answer, and the
/// flat panel. `Auto` takes the preset of the answer, so it stays.
fn outside_board_class(id: &str, names: Names<'_>) -> Option<String> {
    let answer = names.video.and_then(|menu| menu.board)?;
    let inside = match id {
        AUTO => true,
        FLAT => false,
        _ => names
            .presets
            .get(id)
            .is_some_and(|profile| answer.admits(profile)),
    };
    (!inside).then(|| format!("Not for {}", answer.screen()))
}

/// The option of the screen type `id`: `Auto`, `Flat panel` for `flat`,
/// the name of a generic preset with its short form, or the id of any
/// other preset.
fn screen_type_option(id: String) -> ChoiceOption {
    match id.as_str() {
        AUTO => return ChoiceOption::new(AUTO_LABEL),
        FLAT => return ChoiceOption::new(FLAT_PANEL_LABEL),
        _ => {}
    }
    match crate::presets::screen_type_name(&id) {
        Some((name, Some(short))) => ChoiceOption::new(name).with_short(short),
        Some((name, None)) => ChoiceOption::new(name),
        None => ChoiceOption::new(id),
    }
}

/// The preset `id` has a progressive mode on the clock grid of the detected output,
/// or is no preset, or the output has no grid.
fn preset_has_grid_mode(id: &str, names: Names<'_>) -> bool {
    let Some(caps) = &names.detected.caps else {
        return true;
    };
    names
        .presets
        .get(id)
        .is_none_or(|profile| neptron_video::grid_has_progressive_mode(profile, caps))
}

/// The option of an audio output: `auto`, a listed device with its label
/// and detail, or a stored device that the backend did not list, by its
/// name. A listed device shows the head of its label in the row.
fn output_option(name: String, outputs: &[OutputDevice]) -> ChoiceOption {
    if name == AUTO {
        return ChoiceOption::new(AUTO_LABEL);
    }
    let Some(device) = outputs.iter().find(|o| o.name == name) else {
        return ChoiceOption::new(name).with_detail(MISSING_OUTPUT_DETAIL);
    };
    let mut option = ChoiceOption::new(device.label.clone());
    if !device.detail.is_empty() {
        option = option.with_detail(device.detail.clone());
    }
    match short_label(&device.label) {
        Some(short) => option.with_short(short),
        None => option,
    }
}

/// The head of a label of the form `head (where)`, for the value column of
/// a row: `HDMI/DP 1 (HDA Intel PCH)` gives `HDMI/DP 1`. `None` for a
/// label with no such tail.
fn short_label(label: &str) -> Option<&str> {
    let (head, _) = label.split_once(" (")?;
    (!head.is_empty()).then_some(head)
}

/// The option of choice `choice`: a picture mode or a refresh choice with
/// what the policy gives for it on the display now, a scanline mode with
/// its rule there, a TV standard with its name and rate.
fn choice_option(key: &str, choice: &str, names: Names<'_>) -> ChoiceOption {
    match key {
        DISPLAY_STYLE => match PictureStyle::ALL.into_iter().find(|s| s.key() == choice) {
            Some(style) => {
                let option = ChoiceOption::new(mode_label(style)).with_help(mode_help(style));
                let answer = names
                    .choices
                    .and_then(|c| c.modes.iter().find(|(s, _)| *s == style).map(|(_, a)| a));
                offered_option(
                    option,
                    answer,
                    DISPLAY_REFRESH_POLICY,
                    names.scope,
                    names.judging,
                )
            }
            None => ChoiceOption::new(choice),
        },
        DISPLAY_REFRESH_POLICY => {
            match RefreshPolicy::ALL.into_iter().find(|r| r.key() == choice) {
                Some(refresh) => {
                    let option = ChoiceOption::new(refresh_label(refresh))
                        .with_help(refresh_help(refresh, names.scope));
                    let answer = names.choices.and_then(|c| {
                        c.refresh
                            .iter()
                            .find(|(r, _)| *r == refresh)
                            .map(|(_, a)| a)
                    });
                    offered_option(option, answer, DISPLAY_STYLE, names.scope, names.judging)
                }
                None => ChoiceOption::new(choice),
            }
        }
        DISPLAY_SCANLINES => match ScanlineMode::from_key(choice) {
            Some(mode) => {
                ChoiceOption::new(scanline_label(mode)).with_help(scanline_help(mode, names.class))
            }
            None => ChoiceOption::new(choice),
        },
        DISPLAY_INTERLACE => match choice {
            "on" => ChoiceOption::new("On").with_help(INTERLACE_ON_HELP),
            "off" => ChoiceOption::new("Off").with_help(INTERLACE_OFF_HELP),
            _ => ChoiceOption::new(choice),
        },
        DISPLAY_FLICKER_FILTER => match choice {
            "off" => ChoiceOption::new("Off").with_help(FLICKER_FILTER_OFF_HELP),
            "on" => ChoiceOption::new("On").with_help(FLICKER_FILTER_ON_HELP),
            _ => ChoiceOption::new(choice),
        },
        INPUT_PAD_TYPE => match choice {
            "analog" => ChoiceOption::new(ANALOG_PAD_LABEL).with_help(ANALOG_PAD_HELP),
            "digital" => ChoiceOption::new(DIGITAL_PAD_LABEL).with_help(DIGITAL_PAD_HELP),
            _ => ChoiceOption::new(choice),
        },
        DISPLAY_TV_60HZ_GAMES => match choice {
            "60hz" => ChoiceOption::new("60 Hz").with_help(TV_60HZ_GAMES_60_HELP),
            "50hz" => ChoiceOption::new("50 Hz").with_help(TV_60HZ_GAMES_50_HELP),
            _ => ChoiceOption::new(choice),
        },
        DISPLAY_SCANOUT => match choice {
            "auto" => ChoiceOption::new("Auto").with_help(SCREEN_BUFFER_HELP),
            "linear" => ChoiceOption::new("Linear").with_help(SCREEN_BUFFER_HELP),
            _ => ChoiceOption::new(choice),
        },
        DISPLAY_TV_WIDTH => match PICTURE_SHAPE_OPTIONS.iter().find(|o| o.0 == choice) {
            Some((_, label, help)) => ChoiceOption::new(*label).with_help(*help),
            None => ChoiceOption::new(choice),
        },
        DISPLAY_TV => tv_option(choice, names.detected),
        DISPLAY_SCREENSAVER_MINUTES => {
            ChoiceOption::new(minutes_label(choice)).with_help(SCREENSAVER_TIME_HELP)
        }
        DISPLAY_ORIENTATION => match SCREEN_ORIENTATION_OPTIONS.iter().find(|o| o.0 == choice) {
            Some((_, label, short, help)) => ChoiceOption::new(*label)
                .with_short(*short)
                .with_help(*help),
            None => ChoiceOption::new(choice),
        },
        DISPLAY_ROTATION => match GAME_ORIENTATION_OPTIONS.iter().find(|o| o.0 == choice) {
            Some((_, label, help)) => ChoiceOption::new(*label).with_help(*help),
            None => ChoiceOption::new(choice),
        },
        _ => ChoiceOption::new(choice),
    }
}

/// An option of the picture mode or refresh rows from the answer of the
/// policy, on a page that writes for `scope`. For the game of the run the
/// detail is the line rate and field rate of the mode that a pick shows;
/// for every game no rate holds for all, so the detail is empty. A tag in
/// the detail says when a pick also sets the row of `other` to Auto, or
/// when some games do not get the option; the help line keeps the option's
/// own text. A declined option is greyed with its reason. With no answer
/// the option is greyed: only an offered option can be chosen. While
/// `judging`, `choice` is the last settled answer of the page: the option
/// shows it, and an offered option takes no pick until the new answers
/// are there.
fn offered_option(
    option: ChoiceOption,
    choice: Option<&RowChoice>,
    other: &str,
    scope: Scope,
    judging: bool,
) -> ChoiceOption {
    let Some(choice) = choice else {
        return option.unavailable(if judging { JUDGING } else { NO_DECISION });
    };
    let (plan, winner) = match choice.answer.offer() {
        Ok(offered) => (&offered.plan, Some(offered.winner)),
        Err(declined) => (&declined.plan, declined.winner),
    };
    let mode = winner
        .and_then(|i| plan.considered.get(i))
        .and_then(|c| c.outcome.as_ref().ok())
        .map(|p| p.mode);
    let option = match (mode, scope) {
        (Some(m), Scope::ThisGame) => {
            option.with_detail(rates(m.line_rate_mhz(), m.field_rate_mhz()))
        }
        (Some(_) | None, _) => option,
    };
    let option = match (&choice.answer, choice.not_for_every_game) {
        (RowAnswer::Declined(declined), _) => {
            return option.unavailable(decline_text(declined.reason, scope));
        }
        (RowAnswer::ResetsOther { .. }, _) => option.with_detail(reset_tag(other)),
        (RowAnswer::Plain(_), Some(_)) => option.with_detail(NOT_ALL_GAMES),
        (RowAnswer::Plain(_), None) => option,
    };
    // Last settled answers while new ones are made: the page looks the
    // same, but takes no pick until the new answers are there.
    if judging {
        option.unavailable(JUDGING)
    } else {
        option
    }
}

/// `15.73 kHz  59.940 Hz` from a line rate and a field rate in
/// millihertz, as the status line shows them: the line rate rounded to
/// two decimals, the field rate with its three.
fn rates(line_mhz: u64, field_mhz: u64) -> String {
    let line = (line_mhz + 5_000) / 10_000;
    format!("{}.{:02} kHz  {} Hz", line / 100, line % 100, hz(field_mhz))
}

/// The option of a TV standard: its name with its rate, and `auto` with
/// the standard it gives as the detail. A standard that the output does
/// not offer cannot be chosen.
fn tv_option(choice: &str, detected: &Detected) -> ChoiceOption {
    let (option, standard) = match TvStandard::from_key(choice) {
        Some(standard) => (
            ChoiceOption::new(crate::tv::label(standard)).with_short(crate::tv::short(standard)),
            standard,
        ),
        None => (
            ChoiceOption::new(shown_name(choice)).with_detail(crate::tv::label(TV_AUTO_STANDARD)),
            TV_AUTO_STANDARD,
        ),
    };
    if !detected.is_tv() || detected.offers(standard) {
        option
    } else if detected.rp1_composite && standard == TvStandard::Secam {
        option.unavailable(NOT_ON_BOARD)
    } else {
        option.unavailable(NOT_OFFERED)
    }
}

/// The options of the screen orientation: the choice, the label with the
/// word and the degrees, the short form of the row, and the help line. The
/// value column of a row holds 14 characters, and two labels are longer,
/// so the row shows the short form of every option, in one style.
pub const SCREEN_ORIENTATION_OPTIONS: [(&str, &str, &str, &str); 4] = [
    ("0", "Yoko (0)", "Yoko 0", "The screen stands as usual."),
    (
        "90",
        "Tate left (90)",
        "Tate left 90",
        "The screen is turned 90 degrees to the left: its top is on the left.",
    ),
    (
        "180",
        "Yoko flipped (180)",
        "Yoko flip 180",
        "The screen is upside down: its top is at the bottom.",
    ),
    (
        "270",
        "Tate right (270)",
        "Tate right 270",
        "The screen is turned 90 degrees to the right: its top is on the right.",
    ),
];

/// The options of the game orientation: the choice, the label and the
/// help line.
pub const GAME_ORIENTATION_OPTIONS: [(&str, &str, &str); 5] = [
    ("auto", "Auto", "The turn that the game asks for."),
    ("0", "No turn", "The picture shows as the game draws it."),
    (
        "90",
        "Turn left",
        "The picture turns 90 degrees to the left.",
    ),
    ("180", "Upside down", "The picture turns upside down."),
    (
        "270",
        "Turn right",
        "The picture turns 90 degrees to the right.",
    ),
];

/// The value of the Start hold for no hold.
pub const HOLD_OFF_LABEL: &str = "Off";

/// The Start hold as a list of whole seconds from `min` to `max`: `Off`
/// for 0, then `1 s` to `10 s`. A number row would show `0 s` for no hold.
fn hold_choice(value: &Value, min: i64, max: i64) -> SettingValue {
    let seconds = match value {
        Value::Int(v) => (*v).clamp(min, max),
        _ => min,
    };
    SettingValue::Choice {
        index: usize::try_from(seconds - min).unwrap_or(0),
        options: (min..=max)
            .map(|s| match s {
                0 => ChoiceOption::new(HOLD_OFF_LABEL),
                s => ChoiceOption::new(format!("{s} s")),
            })
            .collect(),
    }
}

/// `1 minute`, `5 minutes`: the option of a time in whole minutes.
fn minutes_label(minutes: &str) -> String {
    match minutes {
        "1" => "1 minute".to_owned(),
        _ => format!("{minutes} minutes"),
    }
}

fn unit(key: &str) -> &'static str {
    match key {
        DISPLAY_SCANLINE_STRENGTH => "%",
        AUDIO_VOLUME => "%",
        _ => "",
    }
}

/// The row of the schema setting `key` at the game level, as the quick
/// menu shows it; `None` for a key the display does not show.
pub fn game_row(config: &Config, names: Names<'_>, key: &str) -> Option<MenuItem> {
    row(config, names, key, View::Game)
}

/// A row that opens `page`. Its key is an action key, as for an action
/// row: it holds no setting.
fn page_row(n: u32, label: &str, page: PageId, icon: Icon) -> MenuItem {
    MenuItem::new(
        SettingKey(ACTION_KEY_BASE + n),
        label,
        SettingValue::Page(page),
    )
    .with_icon(icon)
}

/// An information row. Its key is an action key: it holds no setting.
fn text_row(n: u32, label: &str, text: &str, icon: Icon) -> MenuItem {
    MenuItem::new(
        SettingKey(ACTION_KEY_BASE + n),
        label,
        SettingValue::Text(text.to_owned()),
    )
    .with_icon(icon)
}

fn action(n: u32, label: &str, id: ActionId, icon: Icon) -> MenuItem {
    MenuItem::new(
        SettingKey(ACTION_KEY_BASE + n),
        label,
        SettingValue::Action(id),
    )
    .with_icon(icon)
}

#[cfg(test)]
mod tests {
    use neptron_settings::Storage;

    use super::*;
    use crate::video_output::{APP_RESTART_MESSAGE, MACHINE_RESTART_MESSAGE};

    fn config() -> Config {
        Config::load(&Storage::new("/nonexistent/config"), None).0
    }

    #[test]
    fn the_rescan_row_is_disabled_while_a_scan_runs_and_in_a_game() {
        let idle = rescan_row(false, false);
        assert_eq!(idle.label, RESCAN_LABEL);
        assert_eq!(idle.value, SettingValue::Action(RESCAN_GAMES));
        assert!(idle.is_enabled());
        let busy = rescan_row(true, false);
        assert_eq!(busy.label, RESCAN_LABEL, "the label stays");
        assert_eq!(busy.unavailable.as_deref(), Some(SCANNING_REASON));
        let page = library_page(false, false);
        assert!(page.is_for(LIBRARY_PAGE));
        assert_eq!(page.rows, [idle]);
        for scanning in [false, true] {
            let in_game = rescan_row(scanning, true);
            assert_eq!(in_game.unavailable.as_deref(), Some(RESCAN_IN_GAME));
        }
        const { assert!(RESCAN_GAMES.0 < neptron_ui::screens::RESERVED_ID_MIN) };
    }

    #[test]
    fn the_system_rows_ask_first_and_are_disabled_in_a_game_or_with_no_launcher() {
        let page = system_page(false, true, None, FormatRow::Offered);
        assert!(page.is_for(SYSTEM_PAGE));
        let rows: Vec<_> = page
            .rows
            .iter()
            .map(|r| (r.label.as_str(), &r.value, r.unavailable.as_deref()))
            .collect();
        assert_eq!(
            rows,
            [
                (BIOS_FILES_LABEL, &SettingValue::Page(BIOS_PAGE), None),
                (REBOOT_LABEL, &SettingValue::Action(REBOOT), None),
                (SHUT_DOWN_LABEL, &SettingValue::Action(POWER_OFF), None),
                (ADVANCED_LABEL, &SettingValue::Page(ADVANCED_PAGE), None),
            ]
        );
        let questions: Vec<_> = page
            .rows
            .iter()
            .map(|r| r.confirm.as_ref().map(|c| c.question.as_str()))
            .collect();
        assert_eq!(
            questions,
            [
                None,
                Some("Restart NEPTRON?"),
                Some("Shut down NEPTRON?"),
                None
            ]
        );
        for (in_game, power, reason) in [
            (true, true, POWER_IN_GAME),
            (false, false, POWER_NO_LAUNCHER),
            (true, false, POWER_NO_LAUNCHER),
        ] {
            let page = system_page(in_game, power, Some(&offer()), FormatRow::Offered);
            assert!(
                page.rows[0].is_enabled(),
                "the BIOS files page changes nothing"
            );
            let (advanced, power_rows) = page.rows[1..].split_last().expect("rows");
            assert!(
                power_rows
                    .iter()
                    .all(|r| r.unavailable.as_deref() == Some(reason)),
                "{in_game} {power}"
            );
            assert!(
                advanced.is_enabled(),
                "the Advanced page changes nothing at once"
            );
        }
        for id in [REBOOT, POWER_OFF, FORMAT_SHARE] {
            assert!(id.0 < neptron_ui::screens::RESERVED_ID_MIN);
            assert_ne!(id, RESCAN_GAMES);
        }
        assert_ne!(FORMAT_SHARE, REBOOT);
        assert_ne!(FORMAT_SHARE, POWER_OFF);
    }

    fn offer() -> FormatOffer {
        FormatOffer {
            device: "/dev/sda4".to_owned(),
            start: 10240,
            sectors: 110_546_944,
            kind: "7".to_owned(),
        }
    }

    #[test]
    fn the_format_row_is_there_only_with_an_offer_and_asks_first() {
        assert_eq!(
            system_page(false, true, None, FormatRow::Offered)
                .rows
                .len(),
            4
        );
        let page = system_page(false, true, Some(&offer()), FormatRow::Offered);
        let row = &page.rows[3];
        assert_eq!(page.rows.len(), 5);
        assert_eq!(page.rows[4].label, ADVANCED_LABEL, "Advanced stays last");
        assert_eq!(row.label, FORMAT_SHARE_LABEL);
        assert_eq!(row.value, SettingValue::Action(FORMAT_SHARE));
        assert!(row.is_enabled());
        let confirm = row.confirm.as_ref().expect("a question");
        assert_eq!(confirm.question, "Format the share partition?");
        assert_eq!(
            confirm.message,
            "NEPTRON finds no file system it can read on the partition for games (56.6 GB). Formatting it erases everything on it."
        );
        assert_eq!(confirm.working, "Formatting at the next start...");
        assert_eq!(
            system_page(true, true, Some(&offer()), FormatRow::Offered).rows[3]
                .unavailable
                .as_deref(),
            Some(POWER_IN_GAME)
        );
        assert_eq!(
            system_page(false, false, Some(&offer()), FormatRow::Offered).rows[3]
                .unavailable
                .as_deref(),
            Some(POWER_NO_LAUNCHER)
        );
        for (format, reason) in [
            (FormatRow::NotSaved, FORMAT_NOT_SAVED),
            (FormatRow::Written, FORMAT_NEXT_RESTART),
        ] {
            let page = system_page(false, true, Some(&offer()), format);
            assert_eq!(page.rows[3].unavailable.as_deref(), Some(reason));
            assert!(page.rows[..3].iter().all(|r| r.is_enabled()), "{format:?}");
            let no_power = system_page(false, false, Some(&offer()), format);
            assert_eq!(
                no_power.rows[3].unavailable.as_deref(),
                Some(POWER_NO_LAUNCHER),
                "the reason of the whole panel comes first"
            );
        }
    }

    #[test]
    fn the_display_audio_input_and_network_pages_hold_every_global_setting() {
        let config = config();
        let globals: Vec<_> = config
            .schema()
            .entries()
            .iter()
            .filter(|e| e.levels.allows(Level::Global) && !e.expert)
            .map(|e| e.key)
            .collect();
        let shown: Vec<_> = DISPLAY_KEYS
            .iter()
            .chain(&AUDIO_KEYS)
            .chain(&INPUT_KEYS)
            .chain(&NETWORK_KEYS)
            .chain(&ADVANCED_KEYS)
            .copied()
            .collect();
        assert_eq!(shown.len(), globals.len());
        for key in globals {
            assert!(shown.contains(&key), "{key} has no row");
        }
    }

    #[test]
    fn the_advanced_page_holds_the_screen_buffer_at_the_global_level() {
        let config = config();
        let presets = Presets::default();
        let detected = Detected::default();
        let names = Names {
            presets: &presets,
            detected: &detected,
            choices: None,
            judging: false,
            scope: Scope::ThisGame,
            outputs: &[],
            video: None,
            class: DisplayClass::Crt,
        };
        let page = advanced_page(&config, names);
        assert!(page.is_for(ADVANCED_PAGE));
        assert_eq!(page.title, ADVANCED_LABEL);
        assert_eq!(page.rows.len(), 1);
        let row = &page.rows[0];
        assert_eq!(row.label, "Screen buffer");
        assert!(!row.live, "it applies at the next start");
        assert!(row.scopes.global && !row.scopes.game && !row.scopes.system);
        assert!(row.is_enabled());
        let SettingValue::Choice { index, options } = &row.value else {
            panic!("a choice");
        };
        assert_eq!(*index, 0, "auto by default");
        let shown: Vec<_> = options
            .iter()
            .map(|o| (o.label.as_str(), o.help.as_str()))
            .collect();
        assert_eq!(
            shown,
            [("Auto", SCREEN_BUFFER_HELP), ("Linear", SCREEN_BUFFER_HELP)]
        );
        let entry = config.schema().get(DISPLAY_SCANOUT).expect("the key");
        assert_eq!(
            value_of(entry, UiValue::Choice(1), names, &config),
            Some(Value::Text("linear".to_owned()))
        );
        assert_eq!(
            SCREEN_BUFFER_HELP,
            neptron_ui::screens::picture_texts::SCREEN_BUFFER_HELP
        );
    }

    #[test]
    fn the_audio_page_shows_the_volume_and_the_outputs_with_auto_first() {
        let config = config();
        let presets = Presets::default();
        let detected = Detected::default();
        let outputs = neptron_audio::alsa_outputs(&neptron_audio::AlsaText {
            cards: " 0 [PCH            ]: HDA-Intel - HDA Intel PCH\n".to_owned(),
            pcm: "00-00: ALC221 Analog : ALC221 Analog : playback 1\n00-03: HDMI 0 : HDMI 0 : playback 1\n".to_owned(),
            elds: vec![(0, "monitor_present 1\neld_valid 1\nmonitor_name DELL U2724D\n".to_owned())],
        });
        let names = Names {
            presets: &presets,
            detected: &detected,
            choices: None,
            judging: false,
            scope: Scope::ThisGame,
            outputs: &outputs,
            video: None,
            class: DisplayClass::Crt,
        };
        let page = audio_page(&config, names);
        assert!(page.is_for(AUDIO_PAGE));
        assert_eq!(page.rows.len(), 2);
        assert_eq!(
            page.rows[0].value,
            SettingValue::Number {
                value: 80,
                min: 0,
                max: 100,
                step: 5,
                unit: "%".to_owned(),
            }
        );
        assert!(page.rows[0].live);
        assert!(page.rows[0].scopes.global && !page.rows[0].scopes.game);
        let SettingValue::Choice { index, options } = &page.rows[1].value else {
            panic!("a choice");
        };
        assert_eq!(*index, 0);
        let shown: Vec<_> = options
            .iter()
            .map(|o| (o.label.as_str(), o.detail.as_str()))
            .collect();
        assert_eq!(
            shown,
            [
                ("Auto", ""),
                ("Analog (HDA Intel PCH)", "ALC221 Analog"),
                ("DELL U2724D (HDMI/DP)", "Monitor connected"),
            ]
        );
        let shorts: Vec<_> = options.iter().map(|o| o.value_text()).collect();
        assert_eq!(shorts, ["Auto", "Analog", "DELL U2724D"]);
        assert!(!page.rows[1].live);
        let output = config.schema().get(AUDIO_OUTPUT).expect("output");
        assert_eq!(
            value_of(output, UiValue::Choice(1), names, &config),
            Some(Value::Text("hw:CARD=PCH,DEV=0".to_owned()))
        );
        assert_eq!(value_of(output, UiValue::Choice(3), names, &config), None);
    }

    #[test]
    fn a_short_label_is_the_head_before_the_place() {
        assert_eq!(short_label("HDMI/DP 1 (HDA Intel PCH)"), Some("HDMI/DP 1"));
        assert_eq!(short_label("Analog"), None);
        assert_eq!(short_label(" (HDA Intel PCH)"), None);
    }

    #[test]
    fn a_stored_output_that_is_not_connected_stays_an_option() {
        let mut config = config();
        config
            .set(
                Level::Global,
                AUDIO_OUTPUT,
                Value::Text("hw:CARD=Device,DEV=0".to_owned()),
            )
            .expect("set");
        let presets = Presets::default();
        let detected = Detected::default();
        let names = Names {
            presets: &presets,
            detected: &detected,
            choices: None,
            judging: false,
            scope: Scope::ThisGame,
            outputs: &[],
            video: None,
            class: DisplayClass::Crt,
        };
        let page = audio_page(&config, names);
        let SettingValue::Choice { index, options } = &page.rows[1].value else {
            panic!("a choice");
        };
        assert_eq!(*index, 1);
        assert_eq!(options[1].label, "hw:CARD=Device,DEV=0");
        assert_eq!(options[1].detail, "Not connected");
    }

    #[test]
    fn the_display_page_holds_its_global_settings_and_the_grid() {
        let config = config();
        let presets = Presets::default();
        let detected = Detected::default();
        let names = Names {
            presets: &presets,
            detected: &detected,
            choices: None,
            judging: false,
            scope: Scope::ThisGame,
            class: DisplayClass::Crt,
            outputs: &[],
            video: None,
        };
        let page = display_page(&config, names, false);
        assert!(page.is_for(DISPLAY_PAGE));
        assert_eq!(
            page.rows.len(),
            DISPLAY_KEYS.len() - 4 + 2,
            "no TV row on a CRT, and no Interlace row with no board"
        );
        assert_eq!(page.rows[0].scopes, Scopes::NONE, "the output is read-only");
        assert!(page.rows[1].scopes.global);
        assert!(
            !page.rows[2].scopes.game,
            "the panel writes the global level"
        );
    }

    /// The Video output row of the Display page for `menu`, or read-only with
    /// no menu. The run found the connector `VGA-1`.
    fn output_row(menu: Option<&VideoMenu>, in_game: bool) -> MenuItem {
        let config = config();
        let presets = Presets::default();
        let detected = Detected {
            outputs: vec!["VGA-1".to_owned()],
            ..Detected::default()
        };
        let names = Names {
            presets: &presets,
            detected: &detected,
            choices: None,
            judging: false,
            scope: Scope::EveryGame,
            class: DisplayClass::Crt,
            outputs: &[],
            video: menu,
        };
        let page = display_page(&config, names, in_game);
        page.rows
            .into_iter()
            .find(|r| r.label == "Video output")
            .expect("the Video output row")
    }

    #[test]
    fn auto_on_the_video_output_row_names_the_connector_in_use() {
        let config = config();
        let mut page = SettingsPage::new(DISPLAY_PAGE, "Display", vec![output_row(None, false)]);
        name_auto_output(&config, &mut page, "VGA-1");
        let SettingValue::Choice { index, options } = &page.rows[0].value else {
            panic!("{:?}", page.rows[0]);
        };
        assert_eq!(options[*index].label, AUTO_LABEL);
        assert_eq!(options[*index].detail, "VGA-1");
        assert!(
            options.iter().skip(1).all(|o| o.detail.is_empty()),
            "only Auto: {options:?}"
        );

        // A connector chosen by name: Auto has no detail.
        let mut named = SettingsPage::new(DISPLAY_PAGE, "Display", vec![output_row(None, false)]);
        if let SettingValue::Choice { index, .. } = &mut named.rows[0].value {
            *index = 1;
        }
        name_auto_output(&config, &mut named, "VGA-1");
        let SettingValue::Choice { options, .. } = &named.rows[0].value else {
            panic!("a choice");
        };
        assert!(options.iter().all(|o| o.detail.is_empty()), "{options:?}");

        // No connector known: nothing changes.
        let mut unknown = SettingsPage::new(DISPLAY_PAGE, "Display", vec![output_row(None, false)]);
        let before = unknown.clone();
        name_auto_output(&config, &mut unknown, "");
        assert_eq!(unknown, before);
    }

    fn pi4_menu(current: &str, composite: bool, power: bool) -> VideoMenu {
        use crate::video_output::{Card, MachineFacts, Model, VideoChoice, menu_entries};
        let cards = if composite {
            vec![Card::new("card1", &["Composite-1"])]
        } else {
            vec![Card::new("card1", &["HDMI-A-1", "HDMI-A-2"])]
        };
        let mut facts = MachineFacts::new(Model::Pi4, cards);
        if composite {
            facts.include = "enable_tvout=1\ndtparam=composite\n".to_owned();
        }
        let current = VideoChoice::parse(current).expect("a choice");
        VideoMenu {
            entries: menu_entries(&facts, &current, &[]),
            power,
            blocked: None,
            interlace: None,
            board: None,
        }
    }

    /// The labels of the rows of the Display panel with `menu`.
    fn display_labels(menu: Option<&VideoMenu>) -> Vec<String> {
        let config = config();
        let presets = Presets::default();
        let detected = Detected::default();
        let names = Names {
            presets: &presets,
            detected: &detected,
            choices: None,
            judging: false,
            scope: Scope::EveryGame,
            class: DisplayClass::Crt,
            outputs: &[],
            video: menu,
        };
        display_page(&config, names, false)
            .rows
            .into_iter()
            .map(|r| r.label)
            .collect()
    }

    fn interlace_of(menu: &VideoMenu) -> MenuItem {
        let config = config();
        let presets = Presets::default();
        let detected = Detected::default();
        let names = Names {
            presets: &presets,
            detected: &detected,
            choices: None,
            judging: false,
            scope: Scope::EveryGame,
            class: DisplayClass::Crt,
            outputs: &[],
            video: Some(menu),
        };
        display_page(&config, names, false)
            .rows
            .into_iter()
            .find(|r| r.label == "Interlace")
            .expect("the Interlace row")
    }

    #[test]
    fn the_interlace_row_shows_under_the_video_output_only_with_a_board() {
        let mut menu = pi4_menu("vga666", false, true);
        assert!(!display_labels(Some(&menu)).contains(&"Interlace".to_owned()));
        assert!(!display_labels(None).contains(&"Interlace".to_owned()));
        menu.interlace = Some(true);
        let labels = display_labels(Some(&menu));
        assert_eq!(labels[..2], ["Video output", "Interlace"]);
        for (on, index) in [(true, 0), (false, 1)] {
            menu.interlace = Some(on);
            let row = interlace_of(&menu);
            let (chosen, options) = options_of(&row);
            assert_eq!(chosen, index);
            let shown: Vec<(&str, &str)> = options
                .iter()
                .map(|o| (o.label.as_str(), o.help.as_str()))
                .collect();
            assert_eq!(
                shown,
                [
                    (
                        "On",
                        "A game with 480 or 576 lines gets an interlaced mode."
                    ),
                    ("Off", "No interlace: every game gets a progressive mode."),
                ]
            );
            assert_eq!(row.unavailable, None);
            assert_eq!(
                row.scopes,
                Scopes {
                    global: true,
                    ..Scopes::NONE
                }
            );
            assert_eq!(row.source, UiLevel::Global);
        }
        menu.blocked = Some("Fix neptron.toml first (line 7).".to_owned());
        assert_eq!(
            interlace_of(&menu).unavailable.as_deref(),
            Some("Fix neptron.toml first (line 7)")
        );
    }

    fn options_of(row: &MenuItem) -> (usize, Vec<&ChoiceOption>) {
        let SettingValue::Choice { index, options } = &row.value else {
            panic!("a choice");
        };
        (*index, options.iter().collect())
    }

    #[test]
    fn a_pi_4_lists_auto_and_its_three_outputs_and_asks_before_a_change() {
        for (output, composite, in_use, kinds) in [
            (
                "auto",
                false,
                0,
                [
                    None,
                    Some(APP_RESTART_MESSAGE),
                    Some(APP_RESTART_MESSAGE),
                    Some(MACHINE_RESTART_MESSAGE),
                ],
            ),
            (
                "HDMI-A-2",
                false,
                2,
                [
                    Some(APP_RESTART_MESSAGE),
                    Some(APP_RESTART_MESSAGE),
                    None,
                    Some(MACHINE_RESTART_MESSAGE),
                ],
            ),
            (
                "Composite-1",
                true,
                3,
                [
                    Some(APP_RESTART_MESSAGE),
                    Some(MACHINE_RESTART_MESSAGE),
                    Some(MACHINE_RESTART_MESSAGE),
                    None,
                ],
            ),
        ] {
            let menu = pi4_menu(output, composite, true);
            let row = output_row(Some(&menu), false);
            assert_eq!(
                row.scopes,
                Scopes {
                    global: true,
                    ..Scopes::NONE
                },
                "{output}"
            );
            let (index, options) = options_of(&row);
            assert_eq!(index, in_use, "{output}");
            let labels: Vec<_> = options.iter().map(|o| o.label.as_str()).collect();
            assert_eq!(labels[..4], ["Auto", "HDMI-A-1", "HDMI-A-2", "Composite-1"]);
            for option in &options[4..] {
                assert_eq!(option.unavailable, None, "{output}");
                assert!(option.label.ends_with(" (untested)"), "{}", option.label);
                assert!(
                    option.value_text().chars().count() <= 14,
                    "{}",
                    option.label
                );
                assert_eq!(option.help, crate::video_output::UNTESTED_HELP);
                let confirm = option.confirm.as_ref().expect("a confirm");
                let message = if option.label.starts_with("RGB-Dual 15") {
                    crate::video_output::RGB_DUAL_15_MESSAGE
                } else if option.label.starts_with("RGB-Dual 31") {
                    crate::video_output::RGB_DUAL_31_MESSAGE
                } else {
                    crate::video_output::BOARD_RESTART_MESSAGE
                };
                assert_eq!(confirm.message, message, "{}", option.label);
            }
            for (option, kind) in options.iter().zip(kinds) {
                assert_eq!(option.unavailable, None, "{output}");
                let message = option.confirm.as_ref().map(|c| {
                    assert_eq!(c.question, CHANGE_QUESTION);
                    assert_eq!(c.working, RESTARTING);
                    c.message.as_str()
                });
                assert_eq!(message, kind, "{output} {}", option.label);
            }
        }
    }

    #[test]
    fn in_a_game_or_with_no_power_control_the_restarts_are_disabled() {
        let menu = pi4_menu("HDMI-A-1", false, true);
        let row = output_row(Some(&menu), true);
        let (index, options) = options_of(&row);
        assert_eq!(index, 1);
        for (i, option) in options.iter().enumerate() {
            assert_eq!(option.confirm, None, "{i}");
            let want = (i != index).then_some(POWER_IN_GAME);
            assert_eq!(option.unavailable.as_deref(), want, "{i}");
        }
        let menu = pi4_menu("HDMI-A-1", false, false);
        let row = output_row(Some(&menu), false);
        let (_, options) = options_of(&row);
        let reasons: Vec<_> = options.iter().map(|o| o.unavailable.as_deref()).collect();
        assert_eq!(
            reasons,
            [vec![None, None, None], vec![Some(POWER_NO_LAUNCHER); 8]].concat(),
            "only a machine restart needs the launcher"
        );
    }

    #[test]
    fn a_file_that_does_not_parse_disables_every_change_with_its_line() {
        let mut menu = pi4_menu("auto", false, true);
        menu.blocked = Some("Fix neptron.toml first (line 7).".to_owned());
        let row = output_row(Some(&menu), false);
        let (index, options) = options_of(&row);
        for (i, option) in options.iter().enumerate() {
            let want = (i != index).then_some("Fix neptron.toml first (line 7)");
            assert_eq!(option.unavailable.as_deref(), want, "{i}");
            assert_eq!(option.confirm, None);
        }
    }

    #[test]
    fn a_pc_lists_every_connector_with_the_no_display_detail() {
        use crate::video_output::{
            Card, MachineFacts, Model, NO_DISPLAY_HELP, VideoChoice, menu_entries,
        };
        let facts = MachineFacts::new(Model::Pc, vec![Card::new("card0", &["VGA-1", "DP-1"])]);
        let displays = [("card0".to_owned(), "VGA-1".to_owned())];
        let menu = VideoMenu {
            entries: menu_entries(&facts, &VideoChoice::Auto, &displays),
            power: false,
            blocked: None,
            interlace: None,
            board: None,
        };
        let row = output_row(Some(&menu), false);
        let (index, options) = options_of(&row);
        assert_eq!(index, 0);
        let labels: Vec<_> = options
            .iter()
            .map(|o| (o.label.as_str(), o.detail.as_str()))
            .collect();
        assert_eq!(
            labels,
            [("Auto", ""), ("VGA-1", ""), ("DP-1", NO_DISPLAY_HELP)]
        );
        assert!(options[1..].iter().all(|o| {
            o.confirm
                .as_ref()
                .is_some_and(|c| c.message == APP_RESTART_MESSAGE)
        }));
    }

    #[test]
    fn with_no_menu_the_output_row_stays_read_only_with_what_the_run_found() {
        let row = output_row(None, false);
        assert_eq!(row.scopes, Scopes::NONE);
        let (_, options) = options_of(&row);
        let labels: Vec<_> = options.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(labels, ["Auto", "VGA-1"]);
        assert!(options.iter().all(|o| o.confirm.is_none()));
    }

    #[test]
    fn the_screen_orientation_row_follows_the_monitor_and_is_disabled_in_a_game() {
        let config = config();
        let presets = Presets::default();
        let detected = Detected::default();
        let names = Names {
            presets: &presets,
            detected: &detected,
            choices: None,
            judging: false,
            scope: Scope::EveryGame,
            class: DisplayClass::Crt,
            outputs: &[],
            video: None,
        };
        let page = display_page(&config, names, false);
        let labels: Vec<_> = page.rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(
            labels[..4],
            [
                "Video output",
                "Screen type",
                "Orientation",
                "Picture style"
            ]
        );
        let row = &page.rows[2];
        assert!(row.is_enabled() && row.live);
        assert_eq!(
            row.scopes,
            Scopes {
                global: true,
                ..Scopes::NONE
            }
        );
        let SettingValue::Choice { index, options } = &row.value else {
            panic!("{row:?}");
        };
        assert_eq!(*index, 0, "Yoko (0) by default");
        let texts: Vec<_> = options
            .iter()
            .map(|o| (o.label.as_str(), o.value_text(), o.help.as_str()))
            .collect();
        let want: Vec<_> = SCREEN_ORIENTATION_OPTIONS
            .iter()
            .map(|(_, label, short, help)| (*label, *short, *help))
            .collect();
        assert_eq!(texts, want);
        assert_eq!(texts[2].0, "Yoko flipped (180)");
        assert!(
            options.iter().all(|o| o.value_text().chars().count() <= 14),
            "the row value fits its column"
        );
        let key = row.key;
        let entry = entry(&config, key).unwrap();
        assert_eq!(
            value_of(entry, UiValue::Choice(3), names, &config),
            Some(Value::Text("270".into()))
        );
        let in_game = display_page(&config, names, true);
        let row = in_game.rows.iter().find(|r| r.key == key).unwrap();
        assert_eq!(row.unavailable.as_deref(), Some(ORIENTATION_IN_GAME));
        assert!(
            in_game
                .rows
                .iter()
                .filter(|r| r.key != key)
                .all(|r| page.rows.iter().any(|p| p == r)),
            "no other row changes in a game"
        );
    }

    #[test]
    fn the_game_orientation_is_the_first_row_of_the_video_page_at_the_game_level_only() {
        let config = config();
        let presets = Presets::default();
        let detected = Detected::default();
        let names = Names {
            presets: &presets,
            detected: &detected,
            choices: None,
            judging: false,
            scope: Scope::ThisGame,
            class: DisplayClass::Crt,
            outputs: &[],
            video: None,
        };
        let page = video_page(&config, names);
        let row = &page.rows[0];
        assert_eq!(row.label, "Game rotation");
        assert_eq!(
            row.scopes,
            Scopes {
                game: true,
                ..Scopes::NONE
            }
        );
        let SettingValue::Choice { index, options } = &row.value else {
            panic!("{row:?}");
        };
        assert_eq!(*index, 0, "Auto by default");
        let labels: Vec<_> = options.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(
            labels,
            ["Auto", "No turn", "Turn left", "Upside down", "Turn right"]
        );
        assert!(options.iter().all(|o| !o.help.is_empty()));
        assert!(
            display_page(&config, names, false)
                .rows
                .iter()
                .all(|r| r.label != "Game rotation"),
            "the key has no global level"
        );
    }

    #[test]
    fn the_display_page_ends_with_the_screensaver_rows_before_the_grid_and_the_position() {
        let config = config();
        let presets = Presets::default();
        let detected = Detected::default();
        let names = Names {
            presets: &presets,
            detected: &detected,
            choices: None,
            judging: false,
            scope: Scope::EveryGame,
            class: DisplayClass::Crt,
            outputs: &[],
            video: None,
        };
        let page = display_page(&config, names, false);
        let labels: Vec<_> = page.rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(
            labels[labels.len() - 4..],
            [
                "Screensaver",
                "Screensaver after",
                "Grid pattern",
                "Picture position"
            ]
        );
        let on = &page.rows[labels.len() - 4];
        assert_eq!(on.value, SettingValue::Toggle(true));
        assert!(on.scopes.global && !on.scopes.game && on.live);
        let time = &page.rows[labels.len() - 3];
        let SettingValue::Choice { index, options } = &time.value else {
            panic!("{time:?}");
        };
        assert_eq!(*index, 1, "5 minutes by default");
        let texts: Vec<_> = options
            .iter()
            .map(|o| (o.label.as_str(), o.help.as_str(), o.is_enabled()))
            .collect();
        assert_eq!(
            texts,
            [
                ("1 minute", SCREENSAVER_TIME_HELP, true),
                ("5 minutes", SCREENSAVER_TIME_HELP, true),
                ("10 minutes", SCREENSAVER_TIME_HELP, true),
                ("30 minutes", SCREENSAVER_TIME_HELP, true),
            ]
        );
        let entry = entry(&config, time.key).expect("the entry");
        assert_eq!(
            value_of(entry, UiValue::Choice(3), names, &config),
            Some(Value::Text("30".to_owned()))
        );
        let entry = super::entry(&config, on.key).expect("the entry");
        assert_eq!(
            value_of(entry, UiValue::Toggle(false), names, &config),
            Some(Value::Bool(false))
        );
    }

    #[test]
    fn menu_values_map_back_to_schema_values() {
        let config = config();
        let presets = Presets::default();
        let detected = Detected::default();
        let names = Names {
            presets: &presets,
            detected: &detected,
            choices: None,
            judging: false,
            scope: Scope::ThisGame,
            class: DisplayClass::Crt,
            outputs: &[],
            video: None,
        };
        let style = config.schema().get(DISPLAY_STYLE).expect("style");
        assert_eq!(
            value_of(style, UiValue::Choice(5), names, &config),
            Some(Value::Text("2x".to_owned()))
        );
        assert_eq!(value_of(style, UiValue::Choice(99), names, &config), None);
        assert_eq!(value_of(style, UiValue::Number(1), names, &config), None);
        let monitor = config.schema().get(DISPLAY_MONITOR).expect("monitor");
        assert_eq!(
            value_of(monitor, UiValue::Choice(0), names, &config),
            Some(Value::Text(AUTO.to_owned()))
        );
        let strength = config
            .schema()
            .get(DISPLAY_SCANLINE_STRENGTH)
            .expect("strength");
        assert_eq!(
            value_of(strength, UiValue::Number(50), names, &config),
            Some(Value::Int(50))
        );
    }

    /// The displays of the agreement test: a 15 kHz CRT, a 31 kHz CRT, a
    /// TV and a 1080p panel, with a GPU that sends interlace.
    fn agreement_displays() -> Vec<(DisplayClass, neptron_types::MonitorProfile)> {
        let preset = |id| neptron_testkit::preset::monitor_preset(id).expect(id);
        let p1080 = neptron_types::Modeline {
            pclock_hz: 148_500_000,
            hactive: 1920,
            hsync_start: 2008,
            hsync_end: 2052,
            htotal: 2200,
            vactive: 1080,
            vsync_start: 1084,
            vsync_end: 1089,
            vtotal: 1125,
            interlace: false,
            doublescan: false,
            hsync_positive: true,
            vsync_positive: true,
        };
        vec![
            (DisplayClass::Crt, preset("generic_15")),
            (DisplayClass::Crt, preset("arcade_31")),
            (DisplayClass::Tv, TvStandard::Ntsc.profile()),
            (
                DisplayClass::FlatPanel,
                neptron_types::MonitorProfile {
                    id: "panel".to_owned(),
                    kind: neptron_types::MonitorKind::FlatPanel { modes: vec![p1080] },
                },
            ),
        ]
    }

    fn open_caps() -> neptron_types::GpuCaps {
        neptron_types::GpuCaps {
            pclock_min_hz: 0,
            pclock_max_hz: u32::MAX,
            interlace: true,
            flip_per_field: false,
            pclock_grid: None,
            max_width: u16::MAX,
            max_height: u16::MAX,
        }
    }

    /// The options of the picture mode and refresh rows of both menus are
    /// the answers of the policy, for each display class and each stored
    /// picture mode and refresh choice: a plain option sets its row, an
    /// option with a reset says so in its help line and sets the other row
    /// too, a declined option is greyed with its reason; the gate of the
    /// menus and the protocol (`gate`) gives the same answer. The rows come
    /// from the answers and from nothing else.
    #[test]
    fn the_options_and_the_gate_are_the_answers_of_the_policy() {
        let config = config();
        let presets = Presets::default();
        let detected = Detected::default();
        let scanlines = neptron_video::ScanlineSettings {
            mode: ScanlineMode::Auto,
            strength_percent: 75,
        };
        let sources = [(256, 224, 60_099), (640, 400, 70_086), (320, 240, 50_000)];
        for (class, profile) in agreement_displays() {
            for (width, height, refresh_mhz) in sources {
                let source = neptron_types::SourceGeometry {
                    width,
                    height,
                    refresh_mhz,
                    aspect_milli: 1_333,
                    interlaced: false,
                    rotation: neptron_types::Rotation::R0,
                };
                for style in PictureStyle::ALL {
                    for refresh in RefreshPolicy::ALL {
                        let settings = neptron_video::PolicySettings {
                            style,
                            refresh,
                            ..neptron_video::PolicySettings::default()
                        };
                        let choices = neptron_video::picture_choices_on(
                            &source,
                            &settings,
                            scanlines,
                            &profile,
                            &open_caps(),
                        )
                        .expect("a plan");
                        for scope in [Scope::ThisGame, Scope::EveryGame] {
                            let names = Names {
                                presets: &presets,
                                detected: &detected,
                                choices: Some(&choices),
                                judging: false,
                                scope,
                                class,
                                outputs: &[],
                                video: None,
                            };
                            let case =
                                format!("{} {source:?} {style} {refresh} {scope:?}", profile.id);
                            for page in [
                                display_page(&config, names, false),
                                video_page(&config, names),
                            ] {
                                agree(&config, names, &page, &choices, &case);
                            }
                        }
                    }
                }
            }
        }
    }

    /// For every game: an option that some reference source declines is
    /// selectable with the tag "Not all games" in its row, and an option
    /// that every reference source declines is greyed.
    #[test]
    fn settings_display_judges_its_options_for_every_reference_game() {
        let config = config();
        let presets = Presets::default();
        let detected = Detected::default();
        let scanlines = neptron_video::ScanlineSettings {
            mode: ScanlineMode::Auto,
            strength_percent: 75,
        };
        for (class, profile) in agreement_displays() {
            for (style, refresh) in [
                (PictureStyle::Auto, RefreshPolicy::Exact),
                (PictureStyle::X2, RefreshPolicy::Force50),
                (PictureStyle::Speed, RefreshPolicy::ExactX2),
            ] {
                let settings = neptron_video::PolicySettings {
                    style,
                    refresh,
                    ..neptron_video::PolicySettings::default()
                };
                let per_source: Vec<PictureChoices> = neptron_video::REFERENCE_SOURCES
                    .iter()
                    .map(|source| {
                        neptron_video::picture_choices_on(
                            source,
                            &settings,
                            scanlines,
                            &profile,
                            &open_caps(),
                        )
                        .expect("a plan")
                    })
                    .collect();
                let choices = neptron_video::for_every_game(&per_source).expect("sources");
                let names = Names {
                    presets: &presets,
                    detected: &detected,
                    choices: Some(&choices),
                    judging: false,
                    scope: Scope::EveryGame,
                    class,
                    outputs: &[],
                    video: None,
                };
                let case = format!("{} {style} {refresh}", profile.id);
                agree(
                    &config,
                    names,
                    &display_page(&config, names, false),
                    &choices,
                    &case,
                );
                for (i, (_, choice)) in choices.modes.iter().enumerate() {
                    let declined_by = per_source
                        .iter()
                        .filter(|c| matches!(c.modes[i].1.answer, RowAnswer::Declined(_)))
                        .count();
                    let all = declined_by == per_source.len();
                    assert_eq!(
                        matches!(choice.answer, RowAnswer::Declined(_)),
                        all,
                        "{case}: mode {i}"
                    );
                    if declined_by > 0 && !all {
                        assert!(choice.not_for_every_game.is_some(), "{case}: mode {i}");
                    }
                }
            }
        }
    }

    /// The rows of `page` agree with `choices`, and so does the gate.
    fn agree(
        config: &Config,
        names: Names<'_>,
        page: &SettingsPage,
        choices: &PictureChoices,
        case: &str,
    ) {
        // Selectable, the help line (always the option's own), the tag in
        // the row when there is one, and the gate.
        let expected = |choice: &RowChoice, other: &'static str, help: &str| {
            let note = choice.not_for_every_game.map(|s| some_games_text(s, other));
            match (&choice.answer, choice.not_for_every_game) {
                (RowAnswer::Plain(_), None) => (true, help.to_owned(), None, Gate::Set { note }),
                (RowAnswer::Plain(_), Some(_)) => (
                    true,
                    help.to_owned(),
                    Some(NOT_ALL_GAMES.to_owned()),
                    Gate::Set { note },
                ),
                (RowAnswer::ResetsOther { .. }, _) => (
                    true,
                    help.to_owned(),
                    Some(reset_tag(other).to_owned()),
                    Gate::SetWithReset { other, note },
                ),
                (RowAnswer::Declined(d), _) => (
                    false,
                    help.to_owned(),
                    None,
                    Gate::Refused(decline_text(d.reason, names.scope)),
                ),
            }
        };
        let expected_modes: Vec<_> = PICTURE_MODE_MENU_ORDER
            .iter()
            .map(|m| {
                let c = &choices.modes.iter().find(|(s, _)| s == m).unwrap().1;
                let (ok, help, tag, gate) = expected(c, DISPLAY_REFRESH_POLICY, mode_help(*m));
                (m.key().to_owned(), ok, help, tag, gate)
            })
            .collect();
        let expected_rates: Vec<_> = choices
            .refresh
            .iter()
            .map(|(r, c)| {
                let (ok, help, tag, gate) =
                    expected(c, DISPLAY_STYLE, refresh_help(*r, names.scope));
                (r.key().to_owned(), ok, help, tag, gate)
            })
            .collect();
        for (key, expected) in [
            (DISPLAY_STYLE, expected_modes),
            (DISPLAY_REFRESH_POLICY, expected_rates),
        ] {
            let entry = config.schema().get(key).expect(key);
            let row = page
                .rows
                .iter()
                .find(|r| r.label == entry.label)
                .expect(key);
            let SettingValue::Choice { options, .. } = &row.value else {
                panic!("a choice");
            };
            let shown: Vec<_> = options
                .iter()
                .enumerate()
                .map(|(i, o)| {
                    let value = value_of(entry, UiValue::Choice(i), names, config)
                        .map(|v| v.to_string())
                        .unwrap();
                    let gate = gate(key, &value, Some(choices), names.scope);
                    // The tag of a selectable option; the detail column of
                    // every game holds nothing else.
                    let tag = [
                        NOT_ALL_GAMES,
                        reset_tag(DISPLAY_STYLE),
                        reset_tag(DISPLAY_REFRESH_POLICY),
                    ]
                    .contains(&o.detail.as_str())
                    .then(|| o.detail.clone())
                    .filter(|_| o.is_enabled());
                    if names.scope == Scope::EveryGame && o.is_enabled() && tag.is_none() {
                        assert!(
                            o.detail.is_empty(),
                            "{key} on {case}: no rate for every game"
                        );
                    }
                    (value, o.is_enabled(), o.help.clone(), tag, gate)
                })
                .collect();
            assert_eq!(shown, expected, "{key} on {case}");
            if row.is_enabled() {
                let auto = shown.iter().find(|(v, ..)| v == "auto" || v == "exact");
                assert!(
                    auto.is_some_and(|(_, ok, ..)| *ok),
                    "{key} on {case}: Auto is selectable on an enabled row"
                );
            }
        }
    }

    /// The rows of Settings > Display for the scenes of `neptron-ui`: a
    /// display, its profile and its GPU.
    fn scene_displays() -> Vec<(&'static str, DisplayClass, neptron_types::MonitorProfile)> {
        let mut displays: Vec<_> = agreement_displays()
            .into_iter()
            .map(|(class, profile)| ("", class, profile))
            .collect();
        displays[0].0 = "crt15";
        displays[1].0 = "crt31_arcade";
        displays[2].0 = "tv";
        displays[3].0 = "panel";
        displays.push((
            "crt31",
            DisplayClass::Crt,
            neptron_testkit::preset::monitor_preset("pc_31_120").expect("pc_31_120"),
        ));
        displays
    }

    /// The options of the picture rows of a page, built by the app.
    fn page_options(
        build: fn(&Config, Names<'_>) -> SettingsPage,
        class: DisplayClass,
        choices: &PictureChoices,
        scope: Scope,
        judging: bool,
    ) -> (Vec<ChoiceOption>, Vec<ChoiceOption>) {
        let config = config();
        let presets = Presets::default();
        let detected = Detected::default();
        let names = Names {
            presets: &presets,
            detected: &detected,
            choices: Some(choices),
            judging,
            scope,
            class,
            outputs: &[],
            video: None,
        };
        let page = build(&config, names);
        let options = |label: &str| {
            let row = page.rows.iter().find(|r| r.label == label).expect(label);
            let SettingValue::Choice { options, .. } = &row.value else {
                panic!("a choice");
            };
            options.clone()
        };
        (options("Picture style"), options("Refresh rate"))
    }

    /// The answers for every reference game with the default settings.
    fn every_game(profile: &neptron_types::MonitorProfile) -> PictureChoices {
        let scanlines = neptron_video::ScanlineSettings {
            mode: ScanlineMode::Auto,
            strength_percent: 75,
        };
        let per_source: Vec<PictureChoices> = neptron_video::REFERENCE_SOURCES
            .iter()
            .map(|source| {
                neptron_video::picture_choices_on(
                    source,
                    &neptron_video::PolicySettings::default(),
                    scanlines,
                    profile,
                    &open_caps(),
                )
                .expect("a plan")
            })
            .collect();
        neptron_video::for_every_game(&per_source).expect("sources")
    }

    /// The answers of the quick menu for one game on `generic_15`.
    fn this_game(
        width: u16,
        height: u16,
        refresh_mhz: u32,
        refresh: RefreshPolicy,
    ) -> PictureChoices {
        let profile = neptron_testkit::preset::monitor_preset("generic_15").expect("generic_15");
        neptron_video::picture_choices_on(
            &neptron_types::SourceGeometry {
                width,
                height,
                refresh_mhz,
                aspect_milli: 1_333,
                interlaced: false,
                rotation: neptron_types::Rotation::R0,
            },
            &neptron_video::PolicySettings {
                refresh,
                ..neptron_video::PolicySettings::default()
            },
            neptron_video::ScanlineSettings {
                mode: ScanlineMode::Auto,
                strength_percent: 75,
            },
            &profile,
            &open_caps(),
        )
        .expect("a plan")
    }

    /// A reason after a colon starts in lower case, but a mode name keeps
    /// its capital: "Not all games: 2x fills more of this screen.", "...:
    /// Native fills ...", "...: this monitor ...".
    #[test]
    fn a_mode_name_keeps_its_capital_after_a_colon() {
        assert_eq!(lower_first("Native fills more"), "Native fills more");
        assert_eq!(lower_first("Game speed is set"), "Game speed is set");
        assert_eq!(lower_first("Fit. Then"), "Fit. Then");
        assert_eq!(lower_first("This monitor"), "this monitor");
        assert_eq!(lower_first("Fitting"), "fitting");
        assert_eq!(lower_first("2x fills more"), "2x fills more");
        assert_eq!(lower_first(""), "");
        assert_eq!(
            some_games_text(
                SomeGames::Declined(DeclineReason::InterlacedFillsMore {
                    asked: PictureStyle::Native
                }),
                DISPLAY_REFRESH_POLICY
            ),
            "Not all games: the interlaced picture fills more of this screen."
        );
    }

    /// The confirm scenes show the message of the confirm dialog of the
    /// app.
    #[test]
    fn the_confirm_scenes_show_the_message_of_the_app() {
        assert_eq!(
            crate::shell::CONFIRM_TEXT,
            neptron_ui::screens::picture_scenes::picture_texts::CONFIRM_PICTURE
        );
    }

    /// The placeholder of an answer in work is the text of the scenes, and
    /// the font draws each of its characters.
    #[test]
    fn the_placeholder_of_an_answer_in_work_has_glyphs() {
        assert_eq!(
            JUDGING,
            neptron_ui::screens::picture_scenes::picture_texts::JUDGING
        );
        assert!(JUDGING.chars().all(has_glyph), "{JUDGING}");
    }

    /// A keep judges the pair of the game as stored at the new level: the
    /// option of its mode gives it plain, or the keep is refused with the
    /// reason of the stored pair, also where the menu would give the mode
    /// with the refresh rate at Auto.
    #[test]
    fn a_keep_takes_only_the_stored_pair() {
        let choices = this_game(256, 224, 60_099, RefreshPolicy::Force50);
        let speed = choices
            .modes
            .iter()
            .find(|(s, _)| *s == PictureStyle::Speed)
            .map(|(_, c)| &c.answer);
        assert!(
            matches!(speed, Some(RowAnswer::ResetsOther { .. })),
            "{speed:?}"
        );
        let refused = keep_answer("speed", &choices, Scope::ThisGame);
        assert!(refused.is_err(), "{refused:?}");
        assert_eq!(keep_answer("auto", &choices, Scope::ThisGame), Ok(None));
        assert_eq!(
            keep_answer("4x", &choices, Scope::ThisGame),
            Err("Not possible with this screen and video output".to_owned())
        );
        assert!(keep_answer("nine", &choices, Scope::ThisGame).is_err());
        assert_eq!(
            not_kept_notice(Level::Global, SYSTEM_OWN_PICTURE),
            "Not kept for all games: this system has its own picture settings. The choice stays for this game."
        );
    }

    /// The scenes of the picture rows in `neptron-ui` show the options
    /// that the app builds: Settings > Display on each scene display, for
    /// every reference game with the default settings, and the quick menu
    /// for a DOS game and for the SNES with a stored 50 Hz.
    #[test]
    fn the_scenes_of_the_picture_rows_show_what_the_app_builds() {
        use neptron_ui::screens::picture_scenes::{self as scenes, SceneDisplay};
        for (name, class, profile) in scene_displays() {
            let display = match name {
                "crt15" => SceneDisplay::Crt15,
                "crt31" => SceneDisplay::Crt31,
                "panel" => SceneDisplay::Panel,
                "tv" => SceneDisplay::Tv,
                _ => continue,
            };
            let (modes, rates) = page_options(
                |config, names| display_page(config, names, false),
                class,
                &every_game(&profile),
                Scope::EveryGame,
                false,
            );
            assert_eq!(modes, scenes::settings_modes(display), "{name}");
            assert_eq!(rates, scenes::settings_rates(display), "{name}");
        }
        // The quick menu cases come from the builder of the Video page,
        // which the quick menu shows.
        let (dos, _) = page_options(
            video_page,
            DisplayClass::Crt,
            &this_game(640, 400, 70_086, RefreshPolicy::Exact),
            Scope::ThisGame,
            false,
        );
        assert_eq!(dos, scenes::quick_dos_modes());
        let snes_answers = this_game(256, 224, 60_099, RefreshPolicy::Force50);
        let (snes, _) = page_options(
            video_page,
            DisplayClass::Crt,
            &snes_answers,
            Scope::ThisGame,
            false,
        );
        assert_eq!(snes, scenes::quick_reset_modes());
        // While new answers are in work, the page shows the last ones.
        let (last, _) = page_options(
            video_page,
            DisplayClass::Crt,
            &snes_answers,
            Scope::ThisGame,
            true,
        );
        assert_eq!(last, scenes::quick_last_modes());
        let modes: Vec<_> = PICTURE_MODE_MENU_ORDER
            .iter()
            .map(|m| (mode_label(*m), mode_help(*m)))
            .collect();
        assert_eq!(modes, scenes::PICTURE_MODE_TEXTS);
        let rates: Vec<_> = RefreshPolicy::ALL
            .iter()
            .map(|r| (refresh_label(*r), refresh_help(*r, Scope::EveryGame)))
            .collect();
        assert_eq!(rates, scenes::REFRESH_RATE_TEXTS);
        assert_eq!(
            scanline_help(ScanlineMode::Auto, DisplayClass::Crt),
            scenes::SCANLINES_AUTO_CRT_HELP
        );
        assert_eq!(NOT_USED_ON_A_TV, scenes::picture_texts::NOT_USED_ON_A_TV);
        assert_eq!(
            [
                TV_60HZ_GAMES_60_HELP,
                TV_60HZ_GAMES_50_HELP,
                ONLY_WITH_PAL,
                TV_60HZ_NOT_SHOWN
            ],
            [
                scenes::picture_texts::TV_60HZ_GAMES_60_HELP,
                scenes::picture_texts::TV_60HZ_GAMES_50_HELP,
                scenes::picture_texts::ONLY_WITH_PAL,
                scenes::picture_texts::TV_60HZ_NOT_SHOWN
            ]
        );
        assert_eq!(
            [FLICKER_FILTER_OFF_HELP, FLICKER_FILTER_ON_HELP],
            [
                scenes::picture_texts::FLICKER_FILTER_OFF_HELP,
                scenes::picture_texts::FLICKER_FILTER_ON_HELP
            ]
        );
        assert_eq!(
            NOT_USED_ON_A_PANEL,
            scenes::picture_texts::NOT_USED_ON_A_PANEL
        );
    }

    /// With no answer of the policy (no engine), no option of the picture
    /// mode or refresh rows can be chosen.
    #[test]
    fn with_no_answer_no_picture_option_can_be_chosen() {
        let config = config();
        let presets = Presets::default();
        let detected = Detected::default();
        let names = Names {
            presets: &presets,
            detected: &detected,
            choices: None,
            judging: false,
            scope: Scope::ThisGame,
            class: DisplayClass::Crt,
            outputs: &[],
            video: None,
        };
        let page = display_page(&config, names, false);
        for label in ["Picture style", "Refresh rate"] {
            let row = page.rows.iter().find(|r| r.label == label).expect(label);
            let SettingValue::Choice { options, .. } = &row.value else {
                panic!("a choice");
            };
            assert!(options.iter().all(|o| !o.is_enabled()), "{label}");
            assert!(
                options
                    .iter()
                    .all(|o| o.unavailable.as_deref() == Some(NO_DECISION))
            );
        }
    }

    #[test]
    fn every_picture_mode_has_a_label_and_a_help_line_in_the_menu_order() {
        let order: Vec<_> = PICTURE_MODE_MENU_ORDER.iter().map(|m| m.key()).collect();
        let mut sorted = order.clone();
        sorted.sort_unstable();
        let mut schema = neptron_settings::PICTURE_STYLES.to_vec();
        schema.sort_unstable();
        assert_eq!(sorted, schema, "the menu order holds every value once");
        let config = config();
        let presets = Presets::default();
        let detected = Detected::default();
        let names = Names {
            presets: &presets,
            detected: &detected,
            choices: None,
            judging: false,
            scope: Scope::ThisGame,
            class: DisplayClass::FlatPanel,
            outputs: &[],
            video: None,
        };
        for page in [
            display_page(&config, names, false),
            video_page(&config, names),
        ] {
            let mode = page
                .rows
                .iter()
                .find(|r| r.label == "Picture style")
                .expect("the picture mode row on a panel");
            let SettingValue::Choice { options, index } = &mode.value else {
                panic!("a choice");
            };
            assert_eq!(*index, 0, "auto");
            let labels: Vec<_> = options.iter().map(|o| o.label.as_str()).collect();
            assert_eq!(
                labels,
                [
                    "Auto",
                    "Sharp lines",
                    "Game speed",
                    "Fit",
                    "Native",
                    "2x",
                    "3x",
                    "4x"
                ]
            );
            for option in options {
                assert!(!option.help.is_empty(), "{}", option.label);
                assert!(option.help.len() <= 88, "two lines: {}", option.help);
            }
        }
        for style in PictureStyle::ALL {
            assert!(mode_help(style).len() <= 88, "{style}");
        }
        for refresh in RefreshPolicy::ALL {
            for scope in [Scope::EveryGame, Scope::ThisGame] {
                assert!(refresh_help(refresh, scope).len() <= 88, "{refresh}");
            }
        }
        for mode in ScanlineMode::ALL {
            for class in [DisplayClass::Crt, DisplayClass::Tv, DisplayClass::FlatPanel] {
                assert!(scanline_help(mode, class).len() <= 90, "{mode:?} {class:?}");
            }
        }
        let entry = config.schema().get(DISPLAY_STYLE).expect("style");
        assert_eq!(
            value_of(entry, UiValue::Choice(3), names, &config),
            Some(Value::Text("fit".to_owned())),
            "the fourth option of the menu is Fit"
        );
        assert_eq!(
            value_of(entry, UiValue::Choice(5), names, &config),
            Some(Value::Text("2x".to_owned()))
        );
    }

    #[test]
    fn the_monitor_row_names_the_panel_and_its_native_mode() {
        let config = config();
        let presets = Presets::default();
        let edid = include_bytes!("../tests/fixtures/edid/panel_1080p.bin");
        let platform = neptron_platform::Platform {
            gpus: Vec::new(),
            connectors: vec![neptron_platform::Connector {
                card: "card0".to_owned(),
                name: "HDMI-A-1".to_owned(),
                kind: "HDMI-A".to_owned(),
                status: neptron_platform::ConnectorStatus::Connected,
                edid: Some(edid.to_vec()),
            }],
        };
        let detected = Detected::of(&platform, "HDMI-A-1", None);
        let names = Names {
            presets: &presets,
            detected: &detected,
            choices: None,
            judging: false,
            scope: Scope::ThisGame,
            class: DisplayClass::Crt,
            outputs: &[],
            video: None,
        };
        let page = display_page(&config, names, false);
        let monitor = page
            .rows
            .iter()
            .find(|r| r.label == "Screen type")
            .expect("the monitor row");
        let SettingValue::Choice { options, index } = &monitor.value else {
            panic!("a choice");
        };
        assert_eq!(*index, 0);
        assert_eq!(options[0].label, AUTO_LABEL);
        assert_eq!(options[0].detail, "NPT FHD 24  1920x1080 60 Hz");
        assert_eq!(options[1].label, FLAT_PANEL_LABEL);
        assert_eq!(options.len(), 2, "no preset in this test");
        let screen = config.schema().get(DISPLAY_MONITOR).expect("monitor");
        assert_eq!(
            value_of(screen, UiValue::Choice(1), names, &config),
            Some(Value::Text(FLAT.to_owned())),
            "the value on disk stays flat"
        );
    }

    #[test]
    fn the_screen_type_row_refuses_a_preset_that_the_clock_grid_cannot_make() {
        let config = config();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/monitors");
        let (presets, refused) = Presets::load(&dir).expect("the presets");
        assert!(refused.is_empty(), "{refused:?}");
        let grid =
            neptron_types::PclockGrid::of_whole_dividers(19_200_000, 15, 1_280_000, 50_000_000)
                .expect("the grid of a Pi 3");
        let pi3 = Detected {
            caps: Some(neptron_types::GpuCaps {
                pclock_min_hz: 1_280_000,
                pclock_max_hz: 50_000_000,
                interlace: false,
                flip_per_field: false,
                pclock_grid: Some(grid),
                max_width: 1920,
                max_height: 1200,
            }),
            ..Detected::default()
        };
        let options = |detected: &Detected| {
            let names = Names {
                presets: &presets,
                detected,
                choices: None,
                judging: false,
                scope: Scope::ThisGame,
                class: DisplayClass::Crt,
                outputs: &[],
                video: None,
            };
            let page = display_page(&config, names, false);
            let screen_type = page
                .rows
                .into_iter()
                .find(|r| r.label == "Screen type")
                .expect("the screen type row");
            let SettingValue::Choice { options, .. } = screen_type.value else {
                panic!("a choice");
            };
            options
        };
        // The row shows the name of a preset, not its id.
        let reason = |options: &[ChoiceOption], name: &str| {
            options
                .iter()
                .find(|o| o.label == name)
                .unwrap_or_else(|| panic!("no option {name}"))
                .unavailable
                .clone()
        };
        // A Pi 4 with interlace makes 576i on `pal`, the frame of the pixel
        // valve, but no progressive mode: the row still refuses it.
        let pi4_grid =
            neptron_types::PclockGrid::of_whole_dividers(54_000_000, 15, 3_600_000, 54_000_000)
                .expect("the grid of a Pi 4");
        let pi4 = Detected {
            caps: Some(neptron_types::GpuCaps {
                pclock_min_hz: 3_600_000,
                pclock_max_hz: 54_000_000,
                interlace: true,
                pclock_grid: Some(pi4_grid),
                ..pi3.caps.expect("the caps of a Pi 3")
            }),
            ..Detected::default()
        };
        for detected in [&pi3, &pi4] {
            let on_grid = options(detected);
            for name in ["15 kHz NTSC", "15 kHz PAL"] {
                assert_eq!(
                    reason(&on_grid, name).as_deref(),
                    Some(NO_GRID_MODE),
                    "{name}"
                );
            }
            for name in [AUTO_LABEL, "Generic 15 kHz", "Arcade 15 kHz", "PC 31 kHz"] {
                assert_eq!(reason(&on_grid, name), None, "{name}");
            }
        }
        let free = options(&Detected::default());
        for name in ["15 kHz NTSC", "15 kHz PAL"] {
            assert_eq!(reason(&free, name), None, "{name}");
        }
    }

    #[test]
    fn the_screen_type_row_of_a_board_greys_the_presets_outside_its_class() {
        let config = config();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/monitors");
        let (presets, refused) = Presets::load(&dir).expect("the presets");
        assert!(refused.is_empty(), "{refused:?}");
        let detected = Detected::default();
        let options = |board: Option<MonitorAnswer>| {
            let menu = VideoMenu {
                entries: Vec::new(),
                power: true,
                blocked: None,
                interlace: Some(true),
                board,
            };
            let names = Names {
                presets: &presets,
                detected: &detected,
                choices: None,
                judging: false,
                scope: Scope::EveryGame,
                class: DisplayClass::Crt,
                outputs: &[],
                video: Some(&menu),
            };
            let page = display_page(&config, names, false);
            let screen_type = page
                .rows
                .into_iter()
                .find(|r| r.label == "Screen type")
                .expect("the screen type row");
            let SettingValue::Choice { options, .. } = screen_type.value else {
                panic!("a choice");
            };
            options
        };
        let reason = |options: &[ChoiceOption], name: &str| {
            options
                .iter()
                .find(|o| o.label == name)
                .unwrap_or_else(|| panic!("no option {name}"))
                .unavailable
                .clone()
        };
        let free = options(None);
        assert!(free.iter().all(|o| o.unavailable.is_none()), "{free:?}");
        for answer in [
            MonitorAnswer::Khz15,
            MonitorAnswer::Khz15And31,
            MonitorAnswer::Khz31,
        ] {
            let options = options(Some(answer));
            let not_for = format!("Not for {}", answer.screen());
            assert_eq!(reason(&options, AUTO_LABEL), None, "{answer:?}");
            let menu = VideoMenu {
                entries: Vec::new(),
                power: true,
                blocked: None,
                interlace: None,
                board: Some(answer),
            };
            let names = Names {
                presets: &presets,
                detected: &detected,
                choices: None,
                judging: false,
                scope: Scope::EveryGame,
                class: DisplayClass::Crt,
                outputs: &[],
                video: Some(&menu),
            };
            assert_eq!(outside_board_class(FLAT, names), Some(not_for.clone()));
            assert_eq!(outside_board_class(AUTO, names), None);
            for profile in presets.profiles() {
                let label = crate::presets::screen_type_name(&profile.id)
                    .map_or(profile.id.as_str(), |(name, _)| name);
                let expected = (!answer.admits(profile)).then(|| not_for.clone());
                assert_eq!(reason(&options, label), expected, "{answer:?} {label}");
            }
            assert!(
                options
                    .iter()
                    .any(|o| o.label != AUTO_LABEL && o.unavailable.is_none()),
                "{answer:?}: a preset stays"
            );
        }
        let khz15 = options(Some(MonitorAnswer::Khz15));
        assert_eq!(reason(&khz15, "Generic 15 kHz"), None);
        assert_eq!(
            reason(&khz15, "PC 31 kHz").as_deref(),
            Some("Not for a 15 kHz screen")
        );
        let khz31 = options(Some(MonitorAnswer::Khz31));
        assert_eq!(reason(&khz31, "PC 31 kHz"), None);
        assert_eq!(
            reason(&khz31, "Generic 15 kHz").as_deref(),
            Some("Not for a 31 kHz screen")
        );
    }

    /// The Screen type row of a board run on the DPI of a Pi 4, with the
    /// caps of its table entry: a preset with no mode on the clock grid
    /// gives the grid reason, also outside the class; a preset that the
    /// grid makes but the class does not take gives the class reason.
    #[test]
    fn the_screen_type_row_of_a_board_run_gives_the_grid_reason_first() {
        let config = config();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/monitors");
        let (presets, refused) = Presets::load(&dir).expect("the presets");
        assert!(refused.is_empty(), "{refused:?}");
        let caps = pi4_dpi_caps();
        assert!(caps.pclock_grid.is_some(), "the DPI of a Pi 4 has a grid");
        let detected = Detected {
            caps: Some(caps),
            ..Detected::default()
        };
        for answer in [
            MonitorAnswer::Khz15,
            MonitorAnswer::Khz15And31,
            MonitorAnswer::Khz31,
        ] {
            let options = board_screen_types(&config, &presets, &detected, answer);
            let not_for = format!("Not for {}", answer.screen());
            let reason = |name: &str| {
                options
                    .iter()
                    .find(|o| o.label == name)
                    .unwrap_or_else(|| panic!("no option {name}"))
                    .unavailable
                    .clone()
            };
            assert_eq!(reason(AUTO_LABEL), None, "{answer:?}");
            for profile in presets.profiles() {
                let label = crate::presets::screen_type_name(&profile.id)
                    .map_or(profile.id.as_str(), |(name, _)| name);
                let expected = if !neptron_video::grid_has_progressive_mode(profile, &caps) {
                    Some(NO_GRID_MODE.to_owned())
                } else if !answer.admits(profile) {
                    Some(not_for.clone())
                } else {
                    None
                };
                assert_eq!(reason(label), expected, "{answer:?} {label}");
            }
        }
        let khz15 = board_screen_types(&config, &presets, &detected, MonitorAnswer::Khz15);
        for name in ["15 kHz PAL", "15 kHz NTSC"] {
            let option = khz15.iter().find(|o| o.label == name).expect(name);
            assert_eq!(option.unavailable.as_deref(), Some(NO_GRID_MODE), "{name}");
        }
        let not_for = "Not for a 15 kHz screen";
        assert!(
            khz15
                .iter()
                .any(|o| o.unavailable.as_deref() == Some(not_for)),
            "{khz15:?}"
        );
        assert!(
            khz15
                .iter()
                .any(|o| o.label != AUTO_LABEL && o.unavailable.is_none()),
            "{khz15:?}"
        );
    }

    #[test]
    fn the_picture_position_rows_open_their_levels_and_a_panel_disables_them() {
        let config = config();
        let presets = Presets::default();
        let detected = Detected::default();
        for class in [DisplayClass::Crt, DisplayClass::FlatPanel, DisplayClass::Tv] {
            let names = Names {
                presets: &presets,
                detected: &detected,
                choices: None,
                judging: false,
                scope: Scope::ThisGame,
                class,
                outputs: &[],
                video: None,
            };
            let display = display_page(&config, names, false);
            let quick = quick_menu_page(&config, names, None, None, false);
            let find = |page: &SettingsPage| {
                page.rows
                    .iter()
                    .find(|r| r.label == POSITION_LABEL)
                    .cloned()
                    .expect("the row")
            };
            let (on_display, in_menu) = (find(&display), find(&quick));
            assert_eq!(on_display.value, SettingValue::Page(POSITION_MONITOR_PAGE));
            assert_eq!(in_menu.value, SettingValue::Page(POSITION_CHOICE_PAGE));
            let reason = (class == DisplayClass::FlatPanel).then(|| NOT_USED_ON_A_PANEL.to_owned());
            assert_eq!(on_display.unavailable, reason, "{class:?}");
            assert_eq!(in_menu.unavailable, reason, "{class:?}");
            assert!(NOT_USED_ON_A_PANEL.chars().count() <= 24);
            // The row follows Picture in the quick menu.
            let labels: Vec<_> = quick.rows.iter().map(|r| r.label.as_str()).collect();
            let video = labels
                .iter()
                .position(|l| *l == PICTURE_PAGE_LABEL)
                .expect("Picture");
            assert_eq!(labels[video + 1], POSITION_LABEL);
        }
        let choice = position_choice_page();
        let rows: Vec<_> = choice
            .rows
            .iter()
            .map(|r| (r.label.as_str(), r.value.clone()))
            .collect();
        assert_eq!(
            rows,
            [
                ("This game", SettingValue::Page(POSITION_GAME_PAGE)),
                ("This system", SettingValue::Page(POSITION_SYSTEM_PAGE)),
            ]
        );
    }

    #[test]
    fn rows_with_no_effect_on_the_display_are_disabled_with_the_reason() {
        let config = config();
        let presets = Presets::default();
        let detected = Detected::default();
        for class in [DisplayClass::Crt, DisplayClass::FlatPanel, DisplayClass::Tv] {
            let names = Names {
                presets: &presets,
                detected: &detected,
                choices: None,
                judging: false,
                scope: Scope::ThisGame,
                class,
                outputs: &[],
                video: None,
            };
            for page in [
                display_page(&config, names, false),
                quick_menu_page(&config, names, None, Some("DualShock"), false),
                video_page(&config, names),
            ] {
                for row in page.rows.iter().filter(|r| r.key.0 < ACTION_KEY_BASE) {
                    let entry = entry(&config, row.key).expect("a setting");
                    // `auto` is NTSC, and the row of 60 Hz games applies on PAL
                    // only.
                    let expected = not_used(entry, class)
                        .or((entry.key == DISPLAY_TV_60HZ_GAMES).then_some(ONLY_WITH_PAL))
                        .map(str::to_owned);
                    assert_eq!(row.unavailable, expected, "{} {class:?}", entry.key);
                    assert!(entry.shown(class), "{} {class:?}", entry.key);
                }
            }
        }
        let names = Names {
            presets: &presets,
            detected: &detected,
            choices: None,
            judging: false,
            scope: Scope::ThisGame,
            class: DisplayClass::FlatPanel,
            outputs: &[],
            video: None,
        };
        let page = video_page(&config, names);
        let disabled: Vec<_> = page
            .rows
            .iter()
            .filter(|r| !r.is_enabled())
            .map(|r| r.label.as_str())
            .collect();
        assert_eq!(
            disabled,
            ["Refresh rate", "Flicker filter"],
            "the picture mode applies to a panel, the refresh policy and the flicker filter do not"
        );
        let flicker = page.rows.iter().find(|r| r.label == "Flicker filter");
        assert_eq!(
            flicker.and_then(|r| r.unavailable.as_deref()),
            Some(NOT_USED_ON_A_PANEL),
            "the reason column of a row holds 24 characters"
        );
    }

    /// The row of 60 Hz games on a PAL TV: after the TV standard, at 60 Hz
    /// by default with the texts of the spec, enabled on PAL only, and
    /// absent on a display that is no TV.
    #[test]
    fn the_60_hz_games_row_applies_on_pal_only() {
        let presets = Presets::default();
        let detected = Detected::default();
        let names = |class| Names {
            presets: &presets,
            detected: &detected,
            choices: None,
            judging: false,
            scope: Scope::EveryGame,
            class,
            outputs: &[],
            video: None,
        };
        let label = "60 Hz games";
        let find = |page: &SettingsPage| page.rows.iter().find(|r| r.label == label).cloned();
        let mut config = config();
        for class in [DisplayClass::Crt, DisplayClass::FlatPanel] {
            assert!(find(&display_page(&config, names(class), false)).is_none());
        }
        let page = display_page(&config, names(DisplayClass::Tv), false);
        let labels: Vec<_> = page.rows.iter().map(|r| r.label.as_str()).collect();
        let at = labels.iter().position(|l| *l == label).expect("the row");
        assert_eq!(labels[at - 1], "TV standard");
        let row = find(&page).expect("the row");
        assert_eq!(
            row.unavailable.as_deref(),
            Some(ONLY_WITH_PAL),
            "auto is NTSC"
        );
        assert!(!row.live, "it applies at the next game");
        for tv in ["pal_60", "pal_n", "secam", "ntsc"] {
            config
                .set(Level::Global, DISPLAY_TV, Value::Text(tv.to_owned()))
                .expect("a standard");
            let row = find(&display_page(&config, names(DisplayClass::Tv), false));
            assert_eq!(
                row.and_then(|r| r.unavailable),
                Some(ONLY_WITH_PAL.to_owned()),
                "{tv}"
            );
        }
        config
            .set(Level::Global, DISPLAY_TV, Value::Text("pal".to_owned()))
            .expect("PAL");
        let row = find(&display_page(&config, names(DisplayClass::Tv), false)).expect("the row");
        assert!(row.is_enabled());
        let SettingValue::Choice { index, options } = &row.value else {
            panic!("a choice");
        };
        assert_eq!(*index, 0, "60 Hz by default");
        let texts: Vec<_> = options
            .iter()
            .map(|o| (o.label.as_str(), o.help.as_str()))
            .collect();
        assert_eq!(
            texts,
            [
                ("60 Hz", TV_60HZ_GAMES_60_HELP),
                ("50 Hz", TV_60HZ_GAMES_50_HELP)
            ]
        );
        assert!(
            find(&video_page(&config, names(DisplayClass::Tv))).is_none(),
            "no game level"
        );
    }

    /// The Flicker filter row: off by default, with the help of the spec
    /// on each option, enabled on a CRT and a TV.
    #[test]
    fn the_flicker_filter_row_has_the_texts_of_the_spec() {
        let config = config();
        let presets = Presets::default();
        let detected = Detected::default();
        for class in [DisplayClass::Crt, DisplayClass::Tv] {
            let names = Names {
                presets: &presets,
                detected: &detected,
                choices: None,
                judging: false,
                scope: Scope::EveryGame,
                class,
                outputs: &[],
                video: None,
            };
            for page in [
                display_page(&config, names, false),
                video_page(&config, names),
            ] {
                let row = page
                    .rows
                    .iter()
                    .find(|r| r.label == "Flicker filter")
                    .expect("the row");
                assert!(row.is_enabled(), "{class:?}");
                assert!(row.live);
                let SettingValue::Choice { index, options } = &row.value else {
                    panic!("a choice");
                };
                assert_eq!(*index, 0, "off by default");
                let texts: Vec<_> = options
                    .iter()
                    .map(|o| (o.label.as_str(), o.help.as_str()))
                    .collect();
                assert_eq!(
                    texts,
                    [
                        ("Off", FLICKER_FILTER_OFF_HELP),
                        ("On", FLICKER_FILTER_ON_HELP)
                    ]
                );
            }
        }
    }

    #[test]
    fn every_action_or_page_row_has_its_own_key() {
        let config = config();
        let presets = Presets::default();
        let detected = Detected::default();
        let names = Names {
            presets: &presets,
            detected: &detected,
            choices: None,
            judging: false,
            scope: Scope::ThisGame,
            class: DisplayClass::Crt,
            outputs: &[],
            video: None,
        };
        let mut keys: Vec<_> = [
            quick_menu_page(&config, names, None, None, false),
            display_page(&config, names, false),
            library_page(false, false),
            system_page(false, true, Some(&offer()), FormatRow::Offered),
        ]
        .iter()
        .flat_map(|page| page.rows.iter().map(|r| r.key))
        .filter(|k| k.0 >= ACTION_KEY_BASE)
        .collect();
        let count = keys.len();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), count, "{keys:?}");
    }

    #[test]
    fn the_controller_row_names_the_pad_of_the_core_or_is_disabled() {
        let config = config();
        let presets = Presets::default();
        let detected = Detected::default();
        let names = Names {
            presets: &presets,
            detected: &detected,
            choices: None,
            judging: false,
            scope: Scope::ThisGame,
            class: DisplayClass::Crt,
            outputs: &[],
            video: None,
        };
        let find = |page: &SettingsPage| {
            page.rows
                .iter()
                .find(|r| r.label == PAD_TYPE_LABEL)
                .cloned()
                .expect("the Controller row")
        };
        let row = find(&quick_menu_page(
            &config,
            names,
            None,
            Some("DualShock"),
            false,
        ));
        assert!(row.unavailable.is_none());
        assert!(row.scopes.game && !row.scopes.global, "the game level");
        let SettingValue::Choice { index, options } = &row.value else {
            panic!("{:?}", row.value)
        };
        assert_eq!(*index, 0, "analog by default");
        let labels: Vec<_> = options.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(labels, ["DualShock", DIGITAL_PAD_LABEL]);
        assert_eq!(options[0].help, ANALOG_PAD_HELP);
        assert_eq!(options[1].help, DIGITAL_PAD_HELP);

        let row = find(&quick_menu_page(&config, names, None, None, false));
        assert_eq!(row.unavailable.as_deref(), Some(PAD_NOT_FOR_SYSTEM));
        assert!(
            PAD_NOT_FOR_SYSTEM.chars().count() <= 24,
            "the reason column"
        );
    }

    #[test]
    fn the_quick_menu_has_its_actions_around_the_game_settings() {
        let config = config();
        let presets = Presets::default();
        let detected = Detected::default();
        let names = Names {
            presets: &presets,
            detected: &detected,
            choices: None,
            judging: false,
            scope: Scope::ThisGame,
            class: DisplayClass::Crt,
            outputs: &[],
            video: None,
        };
        let page = quick_menu_page(&config, names, None, None, false);
        let rows: Vec<_> = page
            .rows
            .iter()
            .map(|r| (r.label.as_str(), &r.value))
            .collect();
        assert_eq!(rows.len(), 9);
        assert_eq!(rows[0], ("Resume", &SettingValue::Action(RESUME)));
        assert_eq!(rows[1], ("Quit game", &SettingValue::Action(QUIT_GAME)));
        assert_eq!(rows[2].0, "Volume");
        assert!(page.rows[2].scopes.game, "the volume of the game");
        assert_eq!(
            rows[3],
            (
                crate::controls_page::CONTROLS_LABEL,
                &SettingValue::Page(crate::controls_page::CONTROLS_PAGE)
            )
        );
        assert_eq!(rows[4].0, PAD_TYPE_LABEL);
        assert_eq!(
            rows[5],
            (
                crate::core_pages::GAME_OPTIONS_LABEL,
                &SettingValue::Page(crate::core_pages::GAME_OPTIONS_PAGE)
            )
        );
        assert_eq!(
            page.rows[5].unavailable.as_deref(),
            Some(crate::core_pages::NONE_FOR_SYSTEM)
        );
        assert_eq!(rows[6], ("Picture", &SettingValue::Page(VIDEO_PAGE)));
        assert_eq!(
            rows[7],
            (POSITION_LABEL, &SettingValue::Page(POSITION_CHOICE_PAGE))
        );
        assert_eq!(rows[8], ("Settings", &SettingValue::Page(SETTINGS_PAGE)));
        let icons: Vec<_> = page.rows.iter().map(|r| r.icon).collect();
        assert_eq!(
            icons,
            [
                Icon::Resume,
                Icon::Quit,
                Icon::Volume,
                Icon::MapButtons,
                Icon::Joystick,
                Icon::Options,
                Icon::PictureStyle,
                Icon::Position,
                Icon::Settings,
            ]
            .map(Some)
        );
        let keys: Vec<_> = page.rows.iter().map(|r| r.key).collect();
        let mut unique = keys.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), keys.len(), "one key per row");
        let video = video_page(&config, names);
        assert!(video.is_for(VIDEO_PAGE));
        assert_eq!(
            video.rows.len(),
            VIDEO_KEYS.len() - 1,
            "no TV width on a CRT"
        );
        assert!(video.rows.iter().all(|r| r.scopes.game));
    }

    #[test]
    fn on_a_tv_the_display_page_shows_the_standard_and_the_width() {
        let config = config();
        let presets = Presets::default();
        let detected = Detected::default();
        let names = Names {
            presets: &presets,
            detected: &detected,
            choices: None,
            judging: false,
            scope: Scope::ThisGame,
            class: DisplayClass::Tv,
            outputs: &[],
            video: None,
        };
        let page = display_page(&config, names, false);
        let labels: Vec<_> = page.rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "Video output",
                "Screen type",
                "TV standard",
                "60 Hz games",
                "Orientation",
                "Picture shape",
                "Picture style",
                "Refresh rate",
                "Scanlines",
                "Scanline strength",
                "Flicker filter",
                "Screensaver",
                "Screensaver after",
                "Grid pattern",
                "Picture position",
            ]
        );
        assert_eq!(page.rows[1].unavailable.as_deref(), Some(NOT_USED_ON_A_TV));
        assert_eq!(
            page.rows[7].unavailable.as_deref(),
            Some(NOT_USED_ON_A_TV),
            "the standard fixes the rate"
        );
        let SettingValue::Choice { index, options } = &page.rows[2].value else {
            panic!("a choice");
        };
        assert_eq!(*index, 0);
        let shown: Vec<_> = options
            .iter()
            .map(|o| (o.label.as_str(), o.detail.as_str()))
            .collect();
        assert_eq!(shown[0], ("Auto", "NTSC (60 Hz)"));
        assert_eq!(shown[1], ("NTSC (60 Hz)", ""));
        assert_eq!(shown[4], ("PAL 60 (60 Hz)", ""));
        assert_eq!(
            options[4].value_text(),
            "PAL 60",
            "the short form in the row"
        );
        assert_eq!(shown[6], ("PAL (50 Hz)", ""));
        assert_eq!(options.len(), neptron_settings::TV_STANDARDS.len());
        assert!(page.rows[2].scopes.global && !page.rows[2].scopes.game);
        let tv = config.schema().get(DISPLAY_TV).expect("tv");
        assert_eq!(
            value_of(tv, UiValue::Choice(6), names, &config),
            Some(Value::Text("pal".to_owned()))
        );
        let SettingValue::Choice { options, .. } = &page.rows[5].value else {
            panic!("a choice");
        };
        let widths: Vec<_> = options.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(widths, ["Console shape", "Whole steps", "Full width"]);
        let helps: Vec<_> = options.iter().map(|o| o.help.as_str()).collect();
        assert_eq!(
            helps,
            PICTURE_SHAPE_OPTIONS.map(|(_, _, help)| help),
            "each width has a help line"
        );
        assert_eq!(
            value_of(
                config.schema().get(DISPLAY_TV_WIDTH).expect("width"),
                UiValue::Choice(2),
                names,
                &config
            ),
            Some(Value::Text("fill".to_owned())),
            "the value on disk stays the key"
        );
        let video = video_page(&config, names);
        assert_eq!(video.rows[1].label, "Picture shape");
        assert!(video.rows[1].scopes.game, "the width of one game");

        let detected = Detected::default().with_tv(Some(vec![TvStandard::Ntsc, TvStandard::Pal]));
        let names = Names {
            detected: &detected,
            ..names
        };
        let page = display_page(&config, names, false);
        let SettingValue::Choice { options, .. } = &page.rows[2].value else {
            panic!("a choice");
        };
        let enabled: Vec<_> = options
            .iter()
            .filter(|o| o.is_enabled())
            .map(|o| o.label.as_str())
            .collect();
        assert_eq!(enabled, ["Auto", "NTSC (60 Hz)", "PAL (50 Hz)"]);
        let reasons: Vec<_> = options
            .iter()
            .filter_map(|o| o.unavailable.as_deref())
            .collect();
        assert!(
            reasons
                .iter()
                .all(|r| *r == "Not offered by this video output"),
            "{reasons:?}"
        );

        // The RP1 encoder of a Pi 5 lists every standard but SECAM. Only
        // SECAM on that encoder says that the board has none.
        let pi5: Vec<_> = TvStandard::ALL
            .into_iter()
            .filter(|s| *s != TvStandard::Secam)
            .collect();
        for (rp1_composite, reason) in [
            (true, "Not on this board"),
            (false, "Not offered by this video output"),
        ] {
            let detected = Detected {
                rp1_composite,
                ..Detected::default()
            }
            .with_tv(Some(pi5.clone()));
            let names = Names {
                detected: &detected,
                ..names
            };
            let page = display_page(&config, names, false);
            let SettingValue::Choice { options, .. } = &page.rows[2].value else {
                panic!("a choice");
            };
            let disabled: Vec<_> = options
                .iter()
                .filter(|o| !o.is_enabled())
                .map(|o| (o.label.as_str(), o.unavailable.as_deref()))
                .collect();
            assert_eq!(disabled, [("SECAM (50 Hz)", Some(reason))]);
        }
    }

    fn network(addresses: &[(&str, [u8; 4])], share_on: bool) -> NetworkInfo {
        named(Some("neptron"), addresses, share_on)
    }

    fn named(host: Option<&str>, addresses: &[(&str, [u8; 4])], share_on: bool) -> NetworkInfo {
        NetworkInfo::Known {
            status: neptron_platform::NetworkStatus {
                host_name: host.map(str::to_owned),
                addresses: addresses
                    .iter()
                    .map(|&(port, ipv4)| neptron_platform::PortAddress {
                        port: port.to_owned(),
                        ipv4: std::net::Ipv4Addr::from(ipv4),
                    })
                    .collect(),
            },
            share_on,
        }
    }

    fn texts(page: &SettingsPage) -> Vec<(&str, &str)> {
        page.rows
            .iter()
            .map(|r| match &r.value {
                SettingValue::Text(text) => (r.label.as_str(), text.as_str()),
                other => panic!("not an information row: {other:?}"),
            })
            .collect()
    }

    fn names_for<'a>(presets: &'a Presets, detected: &'a Detected) -> Names<'a> {
        Names {
            presets,
            detected,
            choices: None,
            judging: false,
            scope: Scope::ThisGame,
            class: DisplayClass::Crt,
            outputs: &[],
            video: None,
        }
    }

    fn pad_entry(name: &str, present: bool) -> RosterEntry {
        RosterEntry {
            pad: neptron_input::PadInfo {
                identity: neptron_input::DeviceIdentity(1),
                path: neptron_input::DeviceIdentity(2),
                name: name.to_owned(),
            },
            present,
            map: neptron_input::MapKind::Known,
        }
    }

    /// The label and the text or value of each row of the Input panel.
    fn input_rows(roster: &Roster) -> Vec<(String, String)> {
        let (presets, detected) = (Presets::default(), Detected::default());
        let page = input_page(
            &config(),
            names_for(&presets, &detected),
            roster,
            &[None; 8],
        );
        assert!(page.is_for(INPUT_PAGE));
        page.rows
            .iter()
            .map(|r| {
                let text = match &r.value {
                    SettingValue::Text(text) | SettingValue::Link { text, .. } => text.clone(),
                    SettingValue::Choice { index, options } => options
                        .get(*index)
                        .map(|o| o.label.clone())
                        .unwrap_or_default(),
                    other => panic!("an unexpected row: {other:?}"),
                };
                (r.label.clone(), text)
            })
            .collect()
    }

    fn pairs(rows: &[(&str, &str)]) -> Vec<(String, String)> {
        rows.iter()
            .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
            .collect()
    }

    #[test]
    fn the_start_hold_is_off_or_a_whole_second_and_a_pick_writes_its_seconds() {
        let (presets, detected) = (Presets::default(), Detected::default());
        let names = names_for(&presets, &detected);
        let mut config = config();
        let hold = |config: &Config| {
            input_page(config, names, &Roster::new(), &[None; 8])
                .rows
                .into_iter()
                .find(|r| r.label == "Hold Start for menu")
                .map(|r| r.value)
        };
        let Some(SettingValue::Choice { index, options }) = hold(&config) else {
            panic!("the Start hold is a list");
        };
        assert_eq!(index, 0);
        let labels: Vec<&str> = options.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(labels.first(), Some(&HOLD_OFF_LABEL));
        assert_eq!(labels.get(1), Some(&"1 s"));
        assert_eq!(labels.last(), Some(&"10 s"));
        assert_eq!(options.len(), 11);
        let entry = *config
            .schema()
            .entries()
            .iter()
            .find(|e| e.key == INPUT_MENU_HOLD_START_SECONDS)
            .expect("the key");
        for (i, seconds) in [(0, 0), (3, 3), (10, 10)] {
            assert_eq!(
                value_of(&entry, UiValue::Choice(i), names, &config),
                Some(Value::Int(seconds))
            );
        }
        assert_eq!(value_of(&entry, UiValue::Choice(11), names, &config), None);
        config
            .set(Level::Global, INPUT_MENU_HOLD_START_SECONDS, Value::Int(3))
            .expect("a valid hold");
        let Some(SettingValue::Choice { index, .. }) = hold(&config) else {
            panic!("the Start hold is a list");
        };
        assert_eq!(index, 3, "3 s");
    }

    #[test]
    fn the_input_panel_with_no_pad_has_its_four_players() {
        assert_eq!(
            input_rows(&Roster::new()),
            pairs(&[
                ("Player 1", "None"),
                ("Player 2", "None"),
                ("Player 3", "None"),
                ("Player 4", "None"),
                ("Keyboard", "Player 1"),
                ("Hold Start for menu", HOLD_OFF_LABEL),
            ])
        );
    }

    #[test]
    fn the_input_panel_shows_each_pad_an_away_pad_and_the_extra_pads() {
        let mut roster = Roster::new();
        let pads = [
            (0, pad_entry("Xbox 360 Controller", true)),
            (1, pad_entry("PS4 Controller", false)),
            (3, pad_entry("Pad \u{e9}\u{1}\u{fffd}\u{263a}", true)),
            (5, pad_entry("Extra One", true)),
            (7, pad_entry("Extra Two", true)),
        ];
        for (port, pad) in pads {
            roster.set(port, Some(pad)).expect("a port");
        }
        assert_eq!(
            input_rows(&roster),
            pairs(&[
                ("Player 1", "Xbox 360 Controller"),
                ("Player 2", "PS4 Controller (away)"),
                ("Player 3", "None"),
                ("Player 4", "Pad \u{e9}???"),
                ("Extra controller", "Extra One"),
                ("Extra controller", "Extra Two"),
                ("Keyboard", "Player 1"),
                ("Hold Start for menu", HOLD_OFF_LABEL),
            ])
        );
    }

    fn generic_entry(name: &str, present: bool) -> RosterEntry {
        RosterEntry {
            map: MapKind::Generic,
            ..pad_entry(name, present)
        }
    }

    #[test]
    fn a_pad_with_a_map_of_the_player_says_so_and_still_fits() {
        let mut roster = Roster::new();
        let yours = |name: &str, present| RosterEntry {
            map: MapKind::Player,
            ..pad_entry(name, present)
        };
        roster
            .set(0, Some(yours("USB Joystick", true)))
            .expect("a port");
        roster
            .set(1, Some(yours("USB Joystick", false)))
            .expect("a port");
        roster
            .set(
                2,
                Some(yours("A Very Long Gamepad Name From A Vendor", true)),
            )
            .expect("a port");
        let rows = input_rows(&roster);
        assert_eq!(
            rows[..3],
            pairs(&[
                ("Player 1", "USB Joystick (custom)"),
                ("Player 2", "USB Joystick (away)"),
                ("Player 3", "A Very Long Gamepad... (custom)"),
            ])
        );
        for (label, text) in &rows[..3] {
            assert!(
                label.chars().count() + 1 + text.chars().count() <= ROW_MAX_CHARS,
                "{label} {text}"
            );
        }
    }

    #[test]
    fn a_pad_with_the_generic_layout_says_so_and_still_fits() {
        let mut roster = Roster::new();
        roster
            .set(0, Some(pad_entry("8BitDo Pad", true)))
            .expect("a port");
        roster
            .set(1, Some(generic_entry("USB Joystick", true)))
            .expect("a port");
        roster
            .set(2, Some(generic_entry("USB Joystick", false)))
            .expect("a port");
        roster
            .set(
                3,
                Some(generic_entry(
                    "A Very Long Gamepad Name From A Vendor",
                    true,
                )),
            )
            .expect("a port");
        roster
            .set(5, Some(generic_entry("USB Gamepad", true)))
            .expect("a port");
        roster
            .set(6, Some(generic_entry("Generic USB Joystick", true)))
            .expect("a port");
        let rows = input_rows(&roster);
        assert_eq!(
            rows[..6],
            pairs(&[
                ("Player 1", "8BitDo Pad"),
                ("Player 2", "USB Joystick (generic)"),
                ("Player 3", "USB Joystick (away)"),
                ("Player 4", "A Very Long Gamepad... (generic)"),
                ("Extra controller", "USB Gamepad (generic)"),
                ("Extra controller", "Generic USB... (generic)"),
            ])
        );
        for (label, text) in &rows[..6] {
            assert!(
                label.chars().count() + 1 + text.chars().count() <= ROW_MAX_CHARS,
                "{label} {text}"
            );
        }
    }

    #[test]
    fn a_kind_that_is_known_takes_the_place_of_the_note_of_the_layout() {
        let mut entry = pad_entry("Qanba Drone 2", true);
        entry.map = neptron_input::MapKind::Player;
        let text = |entry: &RosterEntry, kind| pad_text(entry, kind, "Player 1", ROW_MAX_CHARS);
        assert_eq!(
            text(&entry, Some("8-button stick")),
            "Qanba Drone 2 (8-button stick)"
        );
        assert_eq!(text(&entry, None), "Qanba Drone 2 (custom)");
        entry.present = false;
        assert_eq!(text(&entry, Some("8-button stick")), "Qanba Drone 2 (away)");
    }

    #[test]
    fn the_row_key_of_a_port_is_the_key_of_its_row_on_the_panel() {
        let mut roster = Roster::new();
        for port in [0, 2, 5, 7] {
            roster
                .set(port, Some(pad_entry("Pad", true)))
                .expect("a port");
        }
        let (presets, detected) = (Presets::default(), Detected::default());
        let page = input_page(
            &config(),
            names_for(&presets, &detected),
            &roster,
            &[None; 8],
        );
        let key_of = |label: &str, nth: usize| {
            page.rows
                .iter()
                .filter(|r| r.label == label)
                .nth(nth)
                .map(|r| r.key)
        };
        assert_eq!(input_row_key(&roster, 0), key_of("Player 1", 0));
        assert_eq!(input_row_key(&roster, 2), key_of("Player 3", 0));
        assert_eq!(input_row_key(&roster, 5), key_of("Extra controller", 0));
        assert_eq!(input_row_key(&roster, 7), key_of("Extra controller", 1));
        assert_eq!(input_row_key(&roster, 1), None, "no pad");
        assert_eq!(input_row_key(&roster, 9), None, "no port");
    }

    #[test]
    fn a_present_pad_opens_the_page_of_its_port_and_an_away_pad_does_not() {
        let mut roster = Roster::new();
        roster
            .set(0, Some(pad_entry("Pad A", true)))
            .expect("a port");
        roster
            .set(1, Some(pad_entry("Pad B", false)))
            .expect("a port");
        roster
            .set(5, Some(pad_entry("Pad F", true)))
            .expect("a port");
        let (presets, detected) = (Presets::default(), Detected::default());
        let page = input_page(
            &config(),
            names_for(&presets, &detected),
            &roster,
            &[None; 8],
        );
        let pages: Vec<_> = page
            .rows
            .iter()
            .map(|r| match &r.value {
                SettingValue::Link { page, .. } => Some(*page),
                _ => None,
            })
            .collect();
        assert_eq!(
            pages[..5],
            [
                Some(crate::pad_page::pad_page(0)),
                None,
                None,
                None,
                Some(crate::pad_page::pad_page(5)),
            ]
        );
        assert_eq!(port_label(5), "Extra controller");
        assert_eq!(port_label(3), "Player 4");
    }

    #[test]
    fn a_long_pad_name_is_cut_so_the_row_fits() {
        let long = "A Very Long Gamepad Name From A Vendor Database";
        let mut roster = Roster::new();
        roster.set(0, Some(pad_entry(long, true))).expect("a port");
        roster.set(1, Some(pad_entry(long, false))).expect("a port");
        roster.set(4, Some(pad_entry(long, true))).expect("a port");
        let rows = input_rows(&roster);
        assert_eq!(rows[0].1, "A Very Long Gamepad Name From...");
        assert_eq!(rows[1].1, "A Very Long Gamepad Nam... (away)");
        assert_eq!(rows[4].1, "A Very Long Gamepad N...");
        for (label, text) in [&rows[0], &rows[4]] {
            assert!(
                label.chars().count() + 1 + text.chars().count() <= LINK_ROW_MAX_CHARS,
                "the arrow of a present pad takes room: {label} {text}"
            );
        }
        for (label, text) in &rows[..5] {
            assert!(
                label.chars().count() + 1 + text.chars().count() <= ROW_MAX_CHARS,
                "{label} {text}"
            );
        }
        // A name that fits is kept whole.
        assert_eq!(fit_name("Pad", 3), "Pad");
        assert_eq!(fit_name("Pads", 3), "...");
    }

    /// The Network page of a run with no name file and the setting at its
    /// default, without its `Machine name` row: the information rows alone.
    fn net(info: Option<&NetworkInfo>) -> SettingsPage {
        let config = config();
        let (presets, detected) = (Presets::default(), Detected::default());
        let mut page = network_page(
            &config,
            names_for(&presets, &detected),
            info,
            &NameInfo::default(),
        );
        page.rows.retain(|r| r.label != NAME_LABEL);
        page
    }

    fn record(name: &str, automatic: &str) -> NameInfo {
        let text = format!(
            "version = 1\nname = \"{name}\"\nautomatic = \"{automatic}\"\nsource = \"pi-serial\"\n"
        );
        NameInfo {
            record: Some(neptron_platform::parse_name_record(&text).expect("a record")),
            conflict: false,
        }
    }

    /// The Network page of one port with `name` and the global file `text`.
    fn named_page(name: &NameInfo, text: &str) -> SettingsPage {
        let dir = std::env::temp_dir().join(format!(
            "neptron-pages-name-{}-{}",
            std::process::id(),
            text.len()
        ));
        std::fs::create_dir_all(&dir).expect("the folder");
        std::fs::write(dir.join("global.toml"), text).expect("the global file");
        let (config, issues) = Config::load(&Storage::new(&dir), None);
        // A folder left in the temp folder harms nothing.
        let _ = std::fs::remove_dir_all(&dir);
        assert!(issues.is_empty(), "{issues:?}");
        let (presets, detected) = (Presets::default(), Detected::default());
        network_page(
            &config,
            names_for(&presets, &detected),
            Some(&network(&[("eth0", [192, 168, 0, 112])], true)),
            name,
        )
    }

    #[test]
    fn the_name_row_offers_auto_with_the_name_and_the_pick_list() {
        let page = named_page(&record("neptron-7f3a", "neptron-7f3a"), "");
        assert_eq!(page.rows[0].label, "Address eth0");
        let row = &page.rows[1];
        assert_eq!(row.label, NAME_LABEL);
        let SettingValue::Choice { index, options } = &row.value else {
            panic!("{:?}", row.value)
        };
        assert_eq!(*index, 0);
        assert_eq!(options[0].value_text(), AUTO_LABEL);
        let labels: Vec<&str> = options.iter().map(|o| o.label.as_str()).collect();
        let mut expected = vec!["Auto (neptron-7f3a)"];
        expected.extend(neptron_platform::PICK_LIST);
        assert_eq!(labels, expected);
        for option in options {
            assert!(option.value_text().chars().count() <= 14, "{option:?}");
        }
        assert!(page.rows.iter().all(|r| r.label != NEXT_NAME_LABEL));
        assert!(page.rows.iter().all(|r| r.label != NAME_WARNING_LABEL));
        let none = net(None);
        assert!(
            none.rows.iter().all(|r| r.label != NAME_LABEL),
            "the helper drops it"
        );
        let config = config();
        let (presets, detected) = (Presets::default(), Detected::default());
        let desktop = network_page(
            &config,
            names_for(&presets, &detected),
            None,
            &NameInfo::default(),
        );
        let SettingValue::Choice { options, .. } = &desktop.rows[1].value else {
            panic!("{:?}", desktop.rows[1].value)
        };
        assert_eq!(options[0].label, AUTO_LABEL, "no name file on a desktop");
    }

    #[test]
    fn a_picked_name_shows_at_the_next_start_and_a_custom_one_joins_the_list() {
        let page = named_page(
            &record("neptron-7f3a", "neptron-7f3a"),
            "[network]\nname = \"neptron-office\"\n",
        );
        let SettingValue::Choice { index, options } = &page.rows[1].value else {
            panic!("{:?}", page.rows[1].value)
        };
        assert_eq!(options[*index].label, "neptron-office");
        assert_eq!(page.rows[2].label, NEXT_NAME_LABEL);
        assert_eq!(
            page.rows[2].value,
            SettingValue::Text("neptron-office".to_owned())
        );
        let custom = named_page(
            &record("arcade-1", "neptron-7f3a"),
            "[network]\nname = \"arcade-1\"\n",
        );
        let SettingValue::Choice { index, options } = &custom.rows[1].value else {
            panic!("{:?}", custom.rows[1].value)
        };
        assert_eq!(options.len(), 1 + neptron_platform::PICK_LIST.len() + 1);
        assert_eq!(options[*index].label, "arcade-1");
        assert!(
            custom.rows.iter().all(|r| r.label != NEXT_NAME_LABEL),
            "in use already"
        );
        let back = named_page(&record("arcade-1", "neptron-7f3a"), "");
        assert_eq!(
            back.rows[2].value,
            SettingValue::Text("neptron-7f3a".to_owned())
        );
    }

    #[test]
    fn a_collision_gives_the_warning_row() {
        let mut name = record("neptron-7f3a", "neptron-7f3a");
        name.conflict = true;
        let page = named_page(&name, "");
        let warning = page
            .rows
            .iter()
            .find(|r| r.label == NAME_WARNING_LABEL)
            .expect("the row");
        assert_eq!(
            warning.value,
            SettingValue::Text(NAME_CONFLICT_TEXT.to_owned())
        );
        assert!(NAME_WARNING_LABEL.len() + 1 + NAME_CONFLICT_TEXT.len() <= ROW_MAX_CHARS);
        assert!(NEXT_NAME_LABEL.len() + 1 + 14 <= ROW_MAX_CHARS);
    }

    #[test]
    fn the_network_rows_of_one_port_with_the_share_on() {
        let page = net(Some(&network(&[("eth0", [192, 168, 0, 112])], true)));
        assert!(page.is_for(NETWORK_PAGE));
        assert_eq!(
            texts(&page),
            [
                ("Address eth0", "192.168.0.112"),
                ("Name in use", "neptron"),
                ("Local name", "neptron.local"),
                ("Share", "On"),
                ("Windows", "\\\\192.168.0.112\\share"),
                ("macOS, Linux", "smb://192.168.0.112/share"),
                ("Share user", "neptron"),
                ("Share password", "neptron"),
            ]
        );
    }

    #[test]
    fn several_ports_give_one_row_each_and_the_share_uses_the_first() {
        let info = network(
            &[
                ("enx001122334455", [10, 0, 0, 5]),
                ("eth0", [192, 168, 0, 2]),
            ],
            true,
        );
        let page = net(Some(&info));
        let rows = texts(&page);
        assert_eq!(rows[0], ("Address enx001122334455", "10.0.0.5"));
        assert_eq!(rows[1], ("Address eth0", "192.168.0.2"));
        assert!(rows.contains(&("macOS, Linux", "smb://10.0.0.5/share")));
        let keys: std::collections::BTreeSet<_> = page.rows.iter().map(|r| r.key).collect();
        assert_eq!(keys.len(), page.rows.len(), "every key differs");
        let labels: std::collections::BTreeSet<_> = page.rows.iter().map(|r| &r.label).collect();
        assert_eq!(labels.len(), page.rows.len(), "every label differs");
        assert!(page.rows.iter().all(|r| r.key.0 >= ACTION_KEY_BASE));
    }

    #[test]
    fn with_no_address_the_share_uses_the_network_name() {
        let page = net(Some(&network(&[], true)));
        let rows = texts(&page);
        assert_eq!(rows[0], (ADDRESS_LABEL, NO_ADDRESS));
        assert!(rows.contains(&("Windows", "\\\\neptron.local\\share")));
        assert!(rows.contains(&("macOS, Linux", "smb://neptron.local/share")));
    }

    #[test]
    fn with_the_share_off_the_panel_does_not_say_how_to_reach_it() {
        let page = net(Some(&network(&[("eth0", [192, 168, 0, 112])], false)));
        assert_eq!(
            texts(&page),
            [
                ("Address eth0", "192.168.0.112"),
                ("Name in use", "neptron"),
                ("Share", "Off"),
            ],
            "with the share off mdnsd does not run, so no network name"
        );
    }

    #[test]
    fn an_unknown_status_or_no_read_gives_the_address_row_alone() {
        let unknown = NetworkInfo::Unknown {
            reason: "cannot read /run/neptron/network.toml".to_owned(),
        };
        assert_eq!(
            texts(&net(Some(&unknown))),
            [(ADDRESS_LABEL, ADDRESS_NOT_KNOWN)]
        );
        assert_eq!(texts(&net(None)), [(ADDRESS_LABEL, ADDRESS_READING)]);
    }

    #[test]
    fn with_no_valid_host_name_the_name_rows_go_and_the_address_stays() {
        let page = net(Some(&named(None, &[("eth0", [192, 168, 0, 112])], true)));
        assert_eq!(
            texts(&page),
            [
                ("Address eth0", "192.168.0.112"),
                ("Share", "On"),
                ("Windows", "\\\\192.168.0.112\\share"),
                ("macOS, Linux", "smb://192.168.0.112/share"),
                ("Share user", "neptron"),
                ("Share password", "neptron"),
            ]
        );
        let page = net(Some(&named(None, &[], true)));
        assert_eq!(
            texts(&page),
            [
                (ADDRESS_LABEL, NO_ADDRESS),
                ("Share", "On"),
                ("Share user", "neptron"),
                ("Share password", "neptron"),
            ],
            "no address and no name: no share path"
        );
    }

    #[test]
    fn a_host_name_with_dots_is_shown_as_it_is() {
        let page = net(Some(&named(Some("neptron.lan"), &[], true)));
        let rows = texts(&page);
        assert!(rows.contains(&("Name in use", "neptron.lan")));
        assert!(rows.contains(&("Local name", "neptron.lan.local")));
    }

    fn quick_names<'a>(presets: &'a Presets, detected: &'a Detected) -> Names<'a> {
        Names {
            presets,
            detected,
            choices: None,
            judging: false,
            scope: Scope::ThisGame,
            class: DisplayClass::Crt,
            outputs: &[],
            video: None,
        }
    }

    #[test]
    fn the_quick_menu_has_a_disc_row_for_two_discs_or_more() {
        let config = config();
        let (presets, detected) = (Presets::default(), Detected::default());
        let names = quick_names(&presets, &detected);
        let discs = |count| {
            Some(DiscState {
                count,
                index: 0,
                tray_open: false,
            })
        };
        for one in [None, discs(1)] {
            let page = quick_menu_page(&config, names, one, None, false);
            assert!(page.rows.iter().all(|r| r.label != DISC_LABEL));
        }
        let page = quick_menu_page(&config, names, discs(2), None, false);
        let labels: Vec<&str> = page.rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "Resume",
                "Quit game",
                "Volume",
                crate::controls_page::CONTROLS_LABEL,
                "Controller type",
                crate::core_pages::GAME_OPTIONS_LABEL,
                "Picture",
                POSITION_LABEL,
                "Disc",
                "Settings"
            ]
        );
        assert_eq!(page.rows[8].value, SettingValue::Page(DISC_PAGE));
    }

    #[test]
    fn the_disc_page_names_each_disc_and_the_one_in_the_drive() {
        let page = disc_page(
            DiscState {
                count: 3,
                index: 1,
                tray_open: false,
            },
            &[1, 3],
        );
        assert!(page.is_for(DISC_PAGE));
        assert_eq!(page.title, DISC_LABEL);
        let rows: Vec<_> = page
            .rows
            .iter()
            .map(|r| (r.label.as_str(), &r.value, r.unavailable.as_deref()))
            .collect();
        assert_eq!(
            rows,
            [
                (
                    "Disc 1",
                    &SettingValue::Action(ActionId(DISC_ACTION_FIRST)),
                    None
                ),
                (
                    "Disc 3",
                    &SettingValue::Action(ActionId(DISC_ACTION_FIRST + 1)),
                    Some(IN_THE_DRIVE)
                ),
                (
                    "Disc 3",
                    &SettingValue::Action(ActionId(DISC_ACTION_FIRST + 2)),
                    None
                ),
            ],
            "a disc beyond the numbers takes its position"
        );
        assert_eq!(disc_of_action(ActionId(DISC_ACTION_FIRST + 2)), Some(2));
        assert_eq!(
            disc_of_action(ActionId(DISC_ACTION_FIRST + DISC_ROWS_MAX)),
            None
        );
        assert_eq!(disc_of_action(RESCAN_GAMES), None);
        let many = disc_page(
            DiscState {
                count: 1000,
                index: 1000,
                tray_open: true,
            },
            &[],
        );
        assert_eq!(many.rows.len(), DISC_ROWS_MAX as usize);
        assert!(many.rows.iter().all(|r| r.is_enabled()));
        for page in [BIOS_PAGE, DISC_PAGE] {
            assert!(crate::pad_page::port_of_page(page).is_none());
            assert!(page.0 < neptron_ui::screens::RESERVED_ID_MIN);
        }
    }

    #[test]
    fn a_region_shows_the_version_in_use_or_its_preferred_file() {
        use neptron_library::bios::BiosFile;
        let entry = |file: &str, region: Option<Region>, status: BiosStatus| BiosEntry {
            file: BiosFile {
                file: file.to_owned(),
                region,
                size: 16,
                crc32: vec![1],
            },
            status,
        };
        let found = || BiosStatus::Found(std::path::PathBuf::from("/bios/x"));
        let wrong = || BiosStatus::Wrong(std::path::PathBuf::from("/bios/y"));
        let us = Some(Region::NtscU);
        let eu = Some(Region::Pal);
        let entries = [
            entry("us-1.bin", us, BiosStatus::Missing),
            entry("us-2.bin", us, wrong()),
            entry("us-3.bin", us, found()),
            entry("us-4.bin", us, found()),
            entry("eu-1.bin", eu, BiosStatus::Missing),
            entry("eu-2.bin", eu, wrong()),
            entry("all.bin", None, BiosStatus::Missing),
            entry("jp-1.bin", Some(Region::NtscJ), BiosStatus::Missing),
            entry("jp-2.bin", Some(Region::NtscJ), BiosStatus::Missing),
        ];
        let rows: Vec<_> = bios_rows(&entries)
            .into_iter()
            .map(|r| (r.region, r.text, r.help))
            .collect();
        let row = |region, text: &str, help: &str| (region, text.to_owned(), help.to_owned());
        assert_eq!(
            rows,
            [
                row(
                    us,
                    "Found: us-3.bin",
                    "4 versions of this BIOS work. Games use the file shown."
                ),
                row(
                    eu,
                    "Wrong file: eu-2.bin",
                    "2 versions of this BIOS work. The file shown is not a good copy."
                ),
                row(
                    None,
                    "Missing: all.bin",
                    "1 version of this BIOS works. Put a good copy in the bios folder."
                ),
                row(
                    Some(Region::NtscJ),
                    "Missing: jp-1.bin",
                    "2 versions of this BIOS work. Put a good copy in the bios folder."
                ),
            ]
        );
    }

    #[test]
    fn the_help_line_counts_the_versions_of_a_region() {
        let builtin = neptron_library::bios::survey(
            std::path::Path::new("/nonexistent"),
            &neptron_library::Catalog::builtin().unwrap(),
            &std::sync::atomic::AtomicBool::new(false),
        );
        let helps: Vec<_> = bios_page(Some(&builtin))
            .rows
            .into_iter()
            .map(|r| r.help)
            .collect();
        let missing = |n: usize| format!("{n} versions of this BIOS work. {BIOS_HELP_MISSING}");
        let dreamcast = format!("1 version of this BIOS works. {BIOS_HELP_MISSING}");
        assert_eq!(helps, [missing(6), missing(4), missing(5), dreamcast]);
        assert!(bios_page(None).rows.iter().all(|r| r.help.is_empty()));
    }

    #[test]
    fn the_bios_page_lists_each_file_with_its_state() {
        use crate::test_disc::{Dir, US, catalog};
        let texts = |page: &SettingsPage| -> Vec<(String, String)> {
            page.rows
                .iter()
                .map(|r| match &r.value {
                    SettingValue::Text(t) => (r.label.clone(), t.clone()),
                    other => panic!("{other:?}"),
                })
                .collect()
        };
        let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert_eq!(
            texts(&bios_page(None)),
            [pair(BIOS_FILES_LABEL, BIOS_READING)]
        );
        let cartridges = neptron_library::Catalog::from_sources(
            &[neptron_library::Source {
                name: "nes",
                text: "format = 1\nfolder = \"nes\"\naliases = []\nname = \"NES\"\nextensions = [\"nes\"]\n",
            }],
            &[neptron_library::Source {
                name: "c",
                text: "format = 1\nid = \"c\"\nname = \"C\"\nlibrary = \"c.so\"\nsystems = [\"nes\"]\nlicence = \"MIT\"\n",
            }],
        )
        .unwrap();
        let none = neptron_library::bios::survey(
            std::path::Path::new("/nonexistent"),
            &cartridges,
            &std::sync::atomic::AtomicBool::new(false),
        );
        assert_eq!(
            texts(&bios_page(Some(&none))),
            [pair(BIOS_FILES_LABEL, NO_BIOS_NEEDED)]
        );
        let builtin = neptron_library::bios::survey(
            std::path::Path::new("/nonexistent"),
            &neptron_library::Catalog::builtin().unwrap(),
            &std::sync::atomic::AtomicBool::new(false),
        );
        assert_eq!(
            texts(&bios_page(Some(&builtin))),
            [
                pair("PlayStation (Japan)", "Missing: scph5500.bin"),
                pair("PlayStation (USA)", "Missing: scph5501.bin"),
                pair("PlayStation (Europe)", "Missing: scph5502.bin"),
                pair("Dreamcast", "Missing: dc_boot.bin"),
            ],
            "one row for each region, with its preferred file, and one row for a world BIOS"
        );
        let dir = Dir::new("bios-page");
        dir.put("bios/x/any name.bin", US);
        dir.put("bios/TD-EU.bin", b"wrong 16 bytes!!");
        let survey = neptron_library::bios::survey(
            &dir.0.join("bios"),
            &catalog(),
            &std::sync::atomic::AtomicBool::new(false),
        );
        let page = bios_page(Some(&survey));
        assert!(page.is_for(BIOS_PAGE));
        assert_eq!(page.title, BIOS_FILES_LABEL);
        assert_eq!(
            texts(&page),
            [
                pair("Test Disc (USA)", "Found: td-us.bin"),
                pair("Test Disc (Europe)", "Wrong file: td-eu.bin"),
            ]
        );
        std::fs::remove_file(dir.0.join("bios/TD-EU.bin")).unwrap();
        let survey = neptron_library::bios::survey(
            &dir.0.join("bios"),
            &catalog(),
            &std::sync::atomic::AtomicBool::new(false),
        );
        assert_eq!(
            texts(&bios_page(Some(&survey)))[1],
            pair("Test Disc (Europe)", "Missing: td-eu.bin")
        );
    }

    fn board(system: &str, name: &str, set: &str, folders: &[(&str, usize, bool)]) -> BoardBios {
        BoardBios {
            system: system.to_owned(),
            name: name.to_owned(),
            set: set.to_owned(),
            folders: folders
                .iter()
                .map(|&(folder, games, found)| neptron_library::bios::SetFolder {
                    folder: folder.to_owned(),
                    games,
                    found,
                })
                .collect(),
        }
    }

    fn with_boards(survey: BiosSurvey, boards: Vec<BoardBios>) -> BiosSurvey {
        survey.with_boards(neptron_library::bios::BoardSurvey {
            boards,
            unreadable: Vec::new(),
        })
    }

    #[test]
    fn the_bios_page_lists_each_bios_set_of_a_board_after_the_files() {
        let builtin = neptron_library::bios::survey(
            std::path::Path::new("/nonexistent"),
            &neptron_library::Catalog::builtin().unwrap(),
            &std::sync::atomic::AtomicBool::new(false),
        );
        let survey = with_boards(
            builtin,
            vec![
                board("naomi", "Naomi", "naomi", &[("naomi", 3, true)]),
                board(
                    "naomi",
                    "Naomi",
                    "naomi2",
                    &[("naomi", 1, true), ("naomi/vertical", 1, false)],
                ),
                board("naomi", "Naomi", "hod2bios", &[("naomi", 1, false)]),
                board("atomiswave", "Atomiswave", "awbios", &[("aw", 1, true)]),
            ],
        );
        let page = bios_page(Some(&survey));
        let rows: Vec<(&str, &str, &str)> = page
            .rows
            .iter()
            .map(|r| match &r.value {
                SettingValue::Text(t) => (r.label.as_str(), t.as_str(), r.help.as_str()),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(rows.len(), 8);
        assert_eq!(rows[3].0, "Dreamcast", "the BIOS files come first");
        assert_eq!(
            rows[4..],
            [
                (
                    "Naomi",
                    "Found: naomi.zip",
                    "3 games use it. It is next to the games."
                ),
                (
                    "Naomi",
                    "Missing: naomi2.zip",
                    "Put it in roms/naomi/vertical, next to the games."
                ),
                (
                    "Naomi",
                    "Missing: hod2bios.zip",
                    "Put it in roms/naomi, next to the game."
                ),
                (
                    "Atomiswave",
                    "Found: awbios.zip",
                    "1 game uses it. It is next to the game."
                ),
            ]
        );
        let mut keys: Vec<u32> = page.rows.iter().map(|r| r.key.0).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), page.rows.len(), "each row has its own key");
    }

    #[test]
    fn a_page_with_only_bios_sets_has_no_none_needed_row() {
        let survey = with_boards(
            BiosSurvey::default(),
            vec![board("naomi", "Naomi", "naomi", &[("naomi", 2, false)])],
        );
        let page = bios_page(Some(&survey));
        assert_eq!(page.rows.len(), 1);
        assert_eq!(page.rows[0].label, "Naomi");
        assert_eq!(
            page.rows[0].value,
            SettingValue::Text("Missing: naomi.zip".to_owned())
        );
        assert_eq!(
            page.rows[0].help,
            "Put it in roms/naomi, next to the games."
        );
    }

    /// The caps of the DPI of a Pi 4, from the built-in table: the caps
    /// that the display and the start checks of a board run take.
    fn pi4_dpi_caps() -> neptron_types::GpuCaps {
        let gpu = neptron_platform::Gpu {
            card: "card0".to_owned(),
            driver: Some("vc4-drm".to_owned()),
            pci_id: None,
            of_compatible: vec!["brcm,bcm2711-vc5".to_owned()],
        };
        neptron_platform::Matrix::builtin()
            .expect("the table")
            .caps_for(&gpu, "DPI")
    }

    /// The options of the Screen type row while a board with `answer`
    /// drives the screen.
    fn board_screen_types(
        config: &Config,
        presets: &Presets,
        detected: &Detected,
        answer: MonitorAnswer,
    ) -> Vec<ChoiceOption> {
        let menu = VideoMenu {
            entries: Vec::new(),
            power: true,
            blocked: None,
            interlace: Some(true),
            board: Some(answer),
        };
        let names = Names {
            presets,
            detected,
            choices: None,
            judging: false,
            scope: Scope::EveryGame,
            class: DisplayClass::Crt,
            outputs: &[],
            video: Some(&menu),
        };
        let page = display_page(config, names, false);
        let screen_type = page
            .rows
            .into_iter()
            .find(|r| r.label == "Screen type")
            .expect("the screen type row");
        let SettingValue::Choice { options, .. } = screen_type.value else {
            panic!("a choice");
        };
        options
    }
}
