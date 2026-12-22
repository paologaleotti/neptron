//! The read-only snapshot of what the UI shows. The app converts the library,
//! the settings schema and the session state into these types, so a change
//! inside those crates cannot break a screen.

use crate::icons::Icon;

mod pad_test;

pub use pad_test::{
    ActionButton, DRAW_KINDS, DrawKind, LayoutPicture, LineTone, PAD_LETTERS, PAD_NAME_BYTES,
    PAD_TEST_CELLS, PAD_TEST_LINE_BYTES, PAD_TEST_LINES, PAD_TEST_NAME_BYTES, PadControl,
    PadDrawing, PadLetter, PadNames, PadPage, PadRow, PadTest, PadTestCell, PadTestId, PadTestLine,
    PartLook, StickView,
};

/// The number of a system, given by the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SystemId(pub u32);

/// The number of a game, given by the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GameId(pub u64);

/// The number of a setting in the settings schema, given by the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SettingKey(pub u32);

/// The number of a monitor profile, given by the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ProfileId(pub u32);

/// The number of a menu action (a row that does something instead of
/// holding a value), given by the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ActionId(pub u32);

/// The number of a settings page (a group of rows, such as the display
/// panel or the quick menu), given by the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PageId(pub u32);

/// Which games a game list shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GameSource {
    /// The games of one system.
    System(SystemId),
    /// The favourite games of every system.
    Favourites,
    /// The games played last, newest first.
    Recents,
    /// The other versions of one arcade game: the game itself first, then
    /// the clones that the list folds under it.
    Versions(GameId),
}

/// A settings level. A value comes from the most specific level that has
/// one: game, then system, then global, then the built-in default.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Level {
    /// The built-in default.
    Default,
    /// Every game.
    Global,
    /// Every game of one system.
    System,
    /// One game.
    Game,
}

/// The reason of an option whose answer the app still makes: the option
/// takes no choice yet, and the help line shows this text alone, with no
/// "Not available". Three full stops: the font has no ellipsis character.
pub const IN_WORK: &str = "...";

/// The levels at which a setting can hold a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Scopes {
    /// The global level.
    pub global: bool,
    /// The system level.
    pub system: bool,
    /// The game level.
    pub game: bool,
}

/// Everything the UI can show in one frame.
///
/// The app keeps one snapshot and passes it by reference each frame; the UI
/// never copies it. The systems are complete. The games and the settings
/// rows are the data of one view each: the UI asks for a view with
/// [`crate::Intent::LoadGames`] or [`crate::Intent::LoadSettings`], and the
/// app answers in a later snapshot. [`GameWindow`] and [`SettingsPage`] say
/// which view their data belongs to, so a screen can tell old data from
/// current data.
///
/// The type is `#[non_exhaustive]` so that a new field does not break the
/// app: start from [`Snapshot::default`] and set the fields.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Snapshot {
    /// Every system that contains games, in display order.
    pub systems: Vec<SystemEntry>,
    /// A window of rows of one game list.
    pub games: GameWindow,
    /// The rows of one settings page.
    pub settings: SettingsPage,
    /// The monitor profiles the player can pick.
    pub profiles: Vec<ProfileEntry>,
    /// The active monitor profile.
    pub active_profile: Option<ProfileId>,
    /// The output and the mode on screen now.
    pub display: Option<DisplayInfo>,
    /// A signal change that waits for the player to keep it.
    pub confirm: Option<PendingConfirm>,
    /// The game that runs now, if any.
    pub session: Option<SessionInfo>,
    /// Messages for the player, oldest first.
    pub notices: Vec<Notice>,
    /// What the running game asks for and what the screen shows, as text.
    /// The screens show it only while [`Snapshot::session`] holds a game.
    pub video: Option<VideoStatus>,
    /// The guided mapping of a controller, while it runs. It shows over
    /// every screen, under a pending confirmation.
    pub pad_mapping: Option<PadMapping>,
    /// The test screen of a controller, while it shows. It shows over
    /// every screen, under the guided mapping and a pending confirmation.
    pub pad_test: Option<PadTest>,
    /// The head of the page of a controller, while its rows are in
    /// [`Snapshot::settings`]: the drawing lights the inputs held now.
    pub pad_page: Option<PadPage>,
    /// The values of the picture position screen on show, from the
    /// [`crate::Intent::Picture`] that opened it until it closes.
    pub picture: Option<PicturePosition>,
    /// The UI frames the screensaver has shown, from 0 at its start, while
    /// it shows: the word moves one step in each. It then covers every screen and overlay, and the screens
    /// take no action.
    pub screensaver: Option<u64>,
    /// The actions that ended in this frame while the run goes on, in the
    /// order they ended: the app fills it for one
    /// [`crate::screens::Screens::update`] and then clears it. The box
    /// after the confirm of each of these actions closes, if it was open
    /// at the start of that update. An action that ends the run gives no
    /// answer.
    pub action_done: Vec<ActionId>,
    /// The version of NEPTRON, such as `0.2.0`: the home title shows it in
    /// the dim colour after the name. Empty shows the name alone.
    pub version: &'static str,
}

/// A window of rows of one game list: `rows[0]` is the game at index
/// `first` of a list of `total` games. A list of 10,000 games needs only
/// the rows around the cursor in the snapshot.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct GameWindow {
    /// The list the rows belong to. `None` before the app loaded a list.
    pub source: Option<GameSource>,
    /// The index of `rows[0]` in the whole list.
    pub first: usize,
    /// The number of games in the whole list.
    pub total: usize,
    /// The rows, in display order.
    pub rows: Vec<GameEntry>,
}

/// The rows of one settings page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct SettingsPage {
    /// The page the rows belong to. `None` before the app loaded a page.
    pub page: Option<PageId>,
    /// The title of the page.
    pub title: String,
    /// The rows, in display order.
    pub rows: Vec<MenuItem>,
    /// The line above the rows, or `None` for a page with none.
    pub head: Option<PageHead>,
}

/// The line above the rows of a page: what the rows are about. The focus
/// never goes there.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PageHead {
    /// The name at the left: `Player 1`.
    pub label: String,
    /// The text at the right. A text with no room is cut.
    pub text: String,
}

/// One system of the home screen.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct SystemEntry {
    /// The system.
    pub id: SystemId,
    /// The display name.
    pub name: String,
    /// The number of games.
    pub game_count: u32,
}

/// One game of a game list.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct GameEntry {
    /// The game.
    pub id: GameId,
    /// The system of the game.
    pub system: SystemId,
    /// The display title.
    pub title: String,
    /// True when the player marked the game as a favourite.
    pub favourite: bool,
    /// The number of other versions folded under the game. Accept on a
    /// game with other versions opens them ([`GameSource::Versions`]).
    pub versions: u32,
    /// The marks of the game.
    pub marks: GameMarks,
}

/// The marks of a game in a list. An arcade game gets them from the arcade
/// index of its core.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GameMarks {
    /// The game has a vertical screen.
    pub vertical: bool,
    /// The core does not run the game well.
    pub not_working: bool,
    /// The file name is not a set name of the arcade index.
    pub unknown_set: bool,
}

/// One row of a settings page.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct MenuItem {
    /// The setting, or the action's key for an action row.
    pub key: SettingKey,
    /// The label.
    pub label: String,
    /// The current value and its kind.
    pub value: SettingValue,
    /// The level that the current value comes from.
    pub source: Level,
    /// The level of a stored value that is not in use now, so the row shows
    /// another one: a layout that the controller does not have. Menu resets
    /// it at that level, and a pick of the option in use replaces it.
    /// `None` when the stored value is the one that shows.
    pub waiting: Option<Level>,
    /// The levels that can hold a value of this setting.
    pub scopes: Scopes,
    /// An answer of the keep prompt past the widest level of `scopes` keeps
    /// the change at that widest level. False: it stays at the game level.
    pub keep_widest: bool,
    /// True when a change applies at once, with no restart of the game.
    pub live: bool,
    /// Why the setting has no effect now, for example `Not used on a flat
    /// panel`. The row shows the reason in place of its value and takes no
    /// change. `None` when the row is enabled.
    pub unavailable: Option<String>,
    /// The question an action row asks before the UI sends its action.
    /// `None` sends the action at once.
    pub confirm: Option<Confirmation>,
    /// The level that the page of a page row writes at. `None`: the level
    /// of the page of the row. The Settings page writes at the global level,
    /// and the page of a system below it writes at the system level.
    pub opens_at: Option<Level>,
    /// The help line of the row, for the help box of the page while the
    /// cursor is on the row: at most two lines. Empty for no help. A page
    /// with a row that has help shows the help box under its rows.
    pub help: String,
    /// A small picture of the row, such as the picture of a save state. A
    /// page with a row that has one shows the picture of the focused row
    /// at the left of its help box, which grows to hold it. A row with
    /// [`RowPicture::none`] shows an empty frame there.
    pub picture: Option<RowPicture>,
    /// A text of an action row in its value column, such as the date of a
    /// save state. `None` shows the label alone.
    pub note: Option<String>,
    /// The icon before the label. A page in which a row has an icon keeps
    /// the room of an icon on every row, so the labels line up.
    pub icon: Option<Icon>,
    /// The control of a row of the page of a controller, and its place.
    pub pad: Option<PadRow>,
    /// The button of an action of a game: the label is the words of the
    /// game, and `source` is the level that set the button. Accept sends
    /// the action of the row, and Menu resets the button at that level.
    pub button: Option<ActionButton>,
    /// True for an action row that opens a screen of the app over the
    /// page: it has the arrow of a page row.
    pub opens: bool,
}

/// The picture of a settings row: XRGB8888 pixels, rows first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowPicture {
    width: u32,
    height: u32,
    pixels: Vec<u32>,
}

/// The largest side of a [`RowPicture`], in pixels.
pub const ROW_PICTURE_MAX_PX: u32 = 64;

impl RowPicture {
    /// A picture of `width * height` pixels. `None` for a wrong pixel
    /// count or a side above [`ROW_PICTURE_MAX_PX`].
    pub fn new(width: u32, height: u32, pixels: Vec<u32>) -> Option<Self> {
        let fits = width <= ROW_PICTURE_MAX_PX && height <= ROW_PICTURE_MAX_PX;
        (fits && pixels.len() as u64 == u64::from(width) * u64::from(height)).then_some(Self {
            width,
            height,
            pixels,
        })
    }

    /// No picture: the row of a page of pictures that has none, such as an
    /// empty slot.
    pub fn none() -> Self {
        Self {
            width: 0,
            height: 0,
            pixels: Vec::new(),
        }
    }

    /// Width in pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// The pixels.
    pub fn pixels(&self) -> &[u32] {
        &self.pixels
    }
}

/// The question that an action row asks before the UI sends its action: a
/// dialog with the buttons `Cancel`, which has the focus, and the label of
/// the row. For an action that the player cannot take back, such as a
/// power-off.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Confirmation {
    /// The title of the dialog, for example `Shut down NEPTRON?`.
    pub question: String,
    /// The message of the dialog: what the action does.
    pub message: String,
    /// What happens after the confirm, for example `Shutting down...`.
    /// The UI shows it in a box with no buttons once it has sent the
    /// action, so the last picture before the end of the run says what
    /// comes. The box closes when [`Snapshot::action_done`] holds the
    /// action, when the player presses back, or when its page leaves the
    /// screen. The row can change while the box shows: the box keeps the
    /// label and the text it opened with.
    pub working: String,
    /// The label of the button that sends the action. `None`: the label of
    /// the row, which names what happens. A short word serves a row whose
    /// label is too long for a button.
    pub go: Option<String>,
}

/// The value of a settings row, with what the UI needs to change it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingValue {
    /// On or off.
    Toggle(bool),
    /// An integer in a range.
    Number {
        /// The value.
        value: i64,
        /// The smallest value.
        min: i64,
        /// The largest value.
        max: i64,
        /// The change for one press. Zero or less means 1.
        step: i64,
        /// The unit shown after the value, for example `Hz`. It can be empty.
        unit: String,
    },
    /// One option of a list.
    Choice {
        /// The selected option.
        index: usize,
        /// The options, in display order.
        options: Vec<ChoiceOption>,
    },
    /// A row that does something when the player accepts it.
    Action(ActionId),
    /// A row that opens a page when the player accepts it: a settings
    /// page, or a screen of the UI with a reserved page id such as
    /// [`crate::screens::GRID_PAGE`].
    Page(PageId),
    /// A text that the player reads, such as an address. The row takes no
    /// change and has no source.
    Text(String),
    /// A text that the player reads, on a row that opens a page when the
    /// player accepts it, such as the name of a controller that opens the
    /// page of that controller. It shows as [`SettingValue::Text`] with the
    /// arrow of a page row.
    Link {
        /// The page it opens.
        page: PageId,
        /// The text.
        text: String,
    },
}

/// One option of a [`SettingValue::Choice`]: its label, what it gives, and
/// whether the player can choose it now.
///
/// The quick menu uses the detail for the line rate and the field rate that
/// a picture mode gives the running game, Settings > Display for a tag such
/// as `Not all games`, and the reason for a mode that the display cannot
/// show.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ChoiceOption {
    /// The label, for example `2x`.
    pub label: String,
    /// What the option gives, for example `31.5 kHz 59.94 Hz`. It can be
    /// empty.
    pub detail: String,
    /// Why the player cannot choose the option now, for example
    /// `Not possible with this screen and video output`. `None` when the
    /// player can choose it.
    pub unavailable: Option<String>,
    /// A short form of the label for the value column of a settings row,
    /// for example `HDMI/DP 1` for `HDMI/DP 1 (HDA Intel PCH)`. `None`
    /// shows the label. The option list always shows the label.
    pub short: Option<String>,
    /// What the option gives up, for the help line under the option list,
    /// for example the compromises of a picture mode. Empty shows the
    /// detail there.
    pub help: String,
    /// A question that the option list asks before it applies the option,
    /// for an option whose change ends the run, such as a restart. `None`
    /// applies the option at once.
    pub confirm: Option<Confirmation>,
    /// The letters of the game on the controller, for an option that is a
    /// layout. The option list then shows the drawing of the focused option
    /// in place of the help line.
    pub layout: Option<Box<LayoutPicture>>,
}

/// One monitor profile.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ProfileEntry {
    /// The profile.
    pub id: ProfileId,
    /// The display name.
    pub name: String,
}

/// The output and the mode on screen.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct DisplayInfo {
    /// The output, for example `VGA-1`.
    pub output: String,
    /// The mode as the player reads it, for example `320x240 59.92 Hz`.
    pub mode: String,
    /// The line rate of the mode, for example `15.73 kHz`; empty when no
    /// mode is known.
    pub line_rate: String,
    /// The name of the monitor when it is not one of the profiles (a
    /// monitor of its EDID, for example `NPT FHD 24`); empty otherwise.
    pub monitor: String,
}

/// A signal change that reverts unless the player keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PendingConfirm {
    /// What changed, as the player reads it.
    pub description: String,
    /// Time left before the revert, in nanoseconds.
    pub remaining_ns: u64,
    /// The confirmation. Each signal change that waits for the player gets
    /// a new id, also one that replaces another at once.
    pub id: ConfirmId,
}

/// The guided mapping of a controller, as text that the app makes. The UI
/// draws it and decides nothing about it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PadMapping {
    /// The mapping. Each mapping gets a new id, so a new one starts with
    /// the focus on the first button of its review.
    pub id: MappingId,
    /// The name of the controller.
    pub pad: String,
    /// The player of the controller, from 1; 0 for none.
    pub player: u8,
    /// The drawing of the controller with the place that the prompt asks
    /// for, or with the inputs held now in the trial.
    pub drawing: PadDrawing,
    /// The lines under the drawing in the trial.
    pub lines: [PadTestLine; PAD_TEST_LINES],
    /// What the player does now.
    pub stage: MappingStage,
    /// Time left before the mapping ends with no change, in nanoseconds.
    pub remaining_ns: u64,
}

/// The number of a guided mapping, given by the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MappingId(pub u32);

/// The part of the mapping of a controller on show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MappingStage {
    /// The choice of the kind of the controller.
    Kind {
        /// The kind that has the focus when the list opens.
        focus: DrawKind,
        /// What the row of that kind says, for example `Proposed`.
        note: &'static str,
    },
    /// One place to press.
    Step {
        /// What to do: `Press top row 3  (R)`.
        prompt: String,
        /// The step, from 1.
        step: u32,
        /// The number of steps.
        steps: u32,
        /// What the player must know to go on, for example `L2 skipped.`;
        /// empty for nothing.
        note: String,
    },
    /// The change of one button.
    Change {
        /// What to do: `Press the button for top row 3  (R)`.
        prompt: String,
        /// The input that the letter has now: `Now: Button 7`.
        now: String,
    },
    /// The new input has another letter already.
    Shared {
        /// The title: `Button 4 is L`.
        title: String,
        /// What the swap gives.
        message: String,
    },
    /// The trial of the new map: the test with its three choices, and
    /// [`PadMapping::lines`] under the drawing.
    Trial,
    /// The new map lacks a control that the menus need.
    Incomplete {
        /// What is missing: `Missing: Left, B.`
        message: String,
    },
}

impl MappingStage {
    /// True for a stage that asks the player to choose a button of a
    /// dialog.
    pub fn is_question(&self) -> bool {
        matches!(
            self,
            Self::Shared { .. } | Self::Trial | Self::Incomplete { .. }
        )
    }
}

/// The number of a confirmation, given by the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ConfirmId(pub u32);

/// The game that runs.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct SessionInfo {
    /// The game.
    pub game: GameId,
    /// Its display title.
    pub title: String,
    /// True while the core is paused.
    pub paused: bool,
    /// The levels of the keep prompt that the app cannot judge yet: their
    /// answers are in work. Their buttons take no choice until then.
    pub keep_waits: Scopes,
    /// The actions of the game whose button changed at the game level in
    /// this visit of the quick menu, in the order of their rows. The keep
    /// prompt names them and asks for their level.
    pub changed_controls: Vec<String>,
}

/// The video status of the running game, as text that the app makes. The
/// UI draws the text and decides nothing about it.
///
/// The app keeps one value and writes new text into the same strings when
/// the status changes, so a frame allocates nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct VideoStatus {
    /// What the core asks for: the source size and the field rate, for
    /// example `256x224  60.099 Hz`.
    pub game: String,
    /// The mode on screen as the kernel reports it, and the rung that the
    /// picture uses, for example `768x448p 30.05 kHz 60.099 Hz  2x`.
    pub mode: String,
    /// The result in words, for example `exact`, `filtered` or
    /// `[!] cropped 2 lines, speed (57.550 to 59.940 Hz)`.
    pub result: String,
    /// True when the player must notice the result: the UI draws it with
    /// emphasis.
    pub alert: bool,
}

/// The number of a notice, given by the app. Two notices in one snapshot
/// have different numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NoticeId(pub u32);

/// A message for the player. It stays in the snapshot until the player
/// dismisses it ([`crate::Intent::DismissNotice`]) or the app removes it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Notice {
    /// The notice.
    pub id: NoticeId,
    /// The text.
    pub text: String,
    /// How serious it is.
    pub kind: NoticeKind,
    /// The label of a second button, for example `Start`, for a notice
    /// that asks the player to choose. The dialog then shows `Cancel`,
    /// which has the focus, and this button, which sends
    /// [`crate::Intent::AcceptNotice`]. `None` for a notice that only
    /// informs.
    pub choice: Option<String>,
    /// The title of the dialog, for example `Restart the game now?`. `None`:
    /// the name of its kind (`Note`, `Warning`, `Error`).
    pub title: Option<String>,
    /// The label of the first button of a notice with a choice, which has
    /// the focus and dismisses it, for example `Later`. `None`: `Cancel`.
    pub cancel: Option<String>,
}

/// How serious a notice is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NoticeKind {
    /// For information.
    Info,
    /// Something the player should know about.
    Warning,
    /// Something failed.
    Error,
}

impl Scopes {
    /// No level: the setting cannot be changed.
    pub const NONE: Self = Self {
        global: false,
        system: false,
        game: false,
    };
    /// Every level.
    pub const ALL: Self = Self {
        global: true,
        system: true,
        game: true,
    };

    /// True when `level` can hold a value. The default level never can.
    pub fn allows(&self, level: Level) -> bool {
        match level {
            Level::Default => false,
            Level::Global => self.global,
            Level::System => self.system,
            Level::Game => self.game,
        }
    }
}

impl GameWindow {
    /// A window of `rows` that starts at index `first` of a list of `total`
    /// games from `source`.
    pub fn new(source: GameSource, first: usize, total: usize, rows: Vec<GameEntry>) -> Self {
        Self {
            source: Some(source),
            first,
            total,
            rows,
        }
    }

    /// True when the rows belong to the list of `source`.
    pub fn is_for(&self, source: GameSource) -> bool {
        self.source == Some(source)
    }

    /// The game at `index` of the whole list, when the window holds it.
    pub fn get(&self, index: usize) -> Option<&GameEntry> {
        self.rows.get(index.checked_sub(self.first)?)
    }

    /// True when the window holds the rows `first..first + count` of the
    /// list of `source`, as far as the list has them.
    pub fn covers(&self, source: GameSource, first: usize, count: usize) -> bool {
        let end = first.saturating_add(count).min(self.total);
        let held = self.first.saturating_add(self.rows.len());
        self.is_for(source) && (first >= end || (first >= self.first && end <= held))
    }
}

impl SettingsPage {
    /// The rows of `page`, under `title`.
    pub fn new(page: PageId, title: impl Into<String>, rows: Vec<MenuItem>) -> Self {
        Self {
            page: Some(page),
            title: title.into(),
            rows,
            head: None,
        }
    }

    /// The same page with the line `label`, `text` above its rows.
    #[must_use]
    pub fn with_head(mut self, label: impl Into<String>, text: impl Into<String>) -> Self {
        self.head = Some(PageHead {
            label: label.into(),
            text: text.into(),
        });
        self
    }

    /// True when the rows belong to `page`.
    pub fn is_for(&self, page: PageId) -> bool {
        self.page == Some(page)
    }
}

impl SystemEntry {
    /// A system with its name and game count.
    pub fn new(id: SystemId, name: impl Into<String>, game_count: u32) -> Self {
        Self {
            id,
            name: name.into(),
            game_count,
        }
    }
}

impl GameEntry {
    /// A game that is not a favourite.
    pub fn new(id: GameId, system: SystemId, title: impl Into<String>) -> Self {
        Self {
            id,
            system,
            title: title.into(),
            favourite: false,
            versions: 0,
            marks: GameMarks::default(),
        }
    }

    /// The same game with `versions` other versions folded under it.
    pub fn with_versions(mut self, versions: u32) -> Self {
        self.versions = versions;
        self
    }

    /// The same game with marks.
    pub fn with_marks(mut self, marks: GameMarks) -> Self {
        self.marks = marks;
        self
    }
}

impl MenuItem {
    /// A row with the value from the default level, no level the player
    /// can write, and no live change. Set `source`, `scopes` and `live`
    /// after.
    pub fn new(key: SettingKey, label: impl Into<String>, value: SettingValue) -> Self {
        Self {
            key,
            label: label.into(),
            value,
            source: Level::Default,
            waiting: None,
            scopes: Scopes::NONE,
            keep_widest: false,
            live: false,
            unavailable: None,
            confirm: None,
            opens_at: None,
            help: String::new(),
            picture: None,
            note: None,
            icon: None,
            pad: None,
            button: None,
            opens: false,
        }
    }

    /// The same row, for a control of a controller: its label is the
    /// letter, and `pad` gives its place.
    pub fn with_pad(mut self, pad: PadRow) -> Self {
        self.pad = Some(pad);
        self
    }

    /// The same action row, for an action of a game: `button` does it, and
    /// `source` set that button.
    pub fn with_button(mut self, button: ActionButton, source: Level) -> Self {
        self.button = Some(button);
        self.source = source;
        self
    }

    /// The same action row, with the arrow of a row that opens a screen.
    pub fn with_arrow(mut self) -> Self {
        self.opens = true;
        self
    }

    /// The same row, with `icon` before its label.
    pub fn with_icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The same action row, with `note` in its value column.
    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// The same row, with a picture for the help box of its page.
    pub fn with_picture(mut self, picture: RowPicture) -> Self {
        self.picture = Some(picture);
        self
    }

    /// The same row, with a help line for the help box of its page.
    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = help.into();
        self
    }

    /// The same page row, whose page writes at `level`.
    pub fn with_opens_at(mut self, level: Level) -> Self {
        self.opens_at = Some(level);
        self
    }

    /// The same row, with a confirm question before its action, and the
    /// text of the box that shows after the confirm.
    pub fn with_confirm(
        mut self,
        question: impl Into<String>,
        message: impl Into<String>,
        working: impl Into<String>,
    ) -> Self {
        self.confirm = Some(Confirmation {
            question: question.into(),
            message: message.into(),
            working: working.into(),
            go: None,
        });
        self
    }

    /// The same row, with `label` on the button of its confirm question that
    /// sends the action. Nothing changes for a row with no question.
    pub fn with_go(mut self, label: impl Into<String>) -> Self {
        if let Some(confirm) = &mut self.confirm {
            confirm.go = Some(label.into());
        }
        self
    }

    /// The same row, disabled for `reason`.
    pub fn unavailable(mut self, reason: impl Into<String>) -> Self {
        self.unavailable = Some(reason.into());
        self
    }

    /// True when the row takes a change.
    pub fn is_enabled(&self) -> bool {
        self.unavailable.is_none()
    }
}

impl ChoiceOption {
    /// An option that the player can choose, with a label and no detail.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            detail: String::new(),
            unavailable: None,
            short: None,
            help: String::new(),
            confirm: None,
            layout: None,
        }
    }

    /// The same option, with the picture of the layout that it gives.
    pub fn with_layout(mut self, layout: LayoutPicture) -> Self {
        self.layout = Some(Box::new(layout));
        self
    }

    /// The same option, with a confirm question before it applies, and the
    /// text of the box that shows after the confirm.
    pub fn with_confirm(
        mut self,
        question: impl Into<String>,
        message: impl Into<String>,
        working: impl Into<String>,
    ) -> Self {
        self.confirm = Some(Confirmation {
            question: question.into(),
            message: message.into(),
            working: working.into(),
            go: None,
        });
        self
    }

    /// The same option with a help text: the help line of the option list
    /// shows it in place of the detail.
    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = help.into();
        self
    }

    /// The same option with `short` in the value column of its row.
    pub fn with_short(mut self, short: impl Into<String>) -> Self {
        self.short = Some(short.into());
        self
    }

    /// The text of the option in the value column of a settings row: the
    /// short form, or the label.
    pub fn value_text(&self) -> &str {
        self.short.as_deref().unwrap_or(&self.label)
    }

    /// The same option with a detail text.
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = detail.into();
        self
    }

    /// The same option, marked as one the player cannot choose, for
    /// `reason`.
    pub fn unavailable(mut self, reason: impl Into<String>) -> Self {
        self.unavailable = Some(reason.into());
        self
    }

    /// True when the player can choose the option.
    pub fn is_enabled(&self) -> bool {
        self.unavailable.is_none()
    }
}

impl From<&str> for ChoiceOption {
    fn from(label: &str) -> Self {
        Self::new(label)
    }
}

impl From<String> for ChoiceOption {
    fn from(label: String) -> Self {
        Self::new(label)
    }
}

impl ProfileEntry {
    /// A profile with its name.
    pub fn new(id: ProfileId, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
        }
    }
}

impl DisplayInfo {
    /// An output and its mode.
    pub fn new(output: impl Into<String>, mode: impl Into<String>) -> Self {
        Self {
            output: output.into(),
            mode: mode.into(),
            line_rate: String::new(),
            monitor: String::new(),
        }
    }

    /// The same with the line rate of the mode.
    pub fn line_rate(mut self, text: impl Into<String>) -> Self {
        self.line_rate = text.into();
        self
    }

    /// The same with the name of a monitor that is not one of the
    /// profiles.
    pub fn monitor(mut self, name: impl Into<String>) -> Self {
        self.monitor = name.into();
        self
    }
}

impl PendingConfirm {
    /// A change with its id and the time left before it reverts.
    pub fn new(id: ConfirmId, description: impl Into<String>, remaining_ns: u64) -> Self {
        Self {
            description: description.into(),
            remaining_ns,
            id,
        }
    }
}

impl PadMapping {
    /// A mapping with its id, the name of its controller, its stage and
    /// the time left.
    pub fn new(
        id: MappingId,
        pad: impl Into<String>,
        stage: MappingStage,
        remaining_ns: u64,
    ) -> Self {
        Self {
            id,
            pad: pad.into(),
            player: 0,
            drawing: PadDrawing::default(),
            lines: [PadTestLine::default(); PAD_TEST_LINES],
            stage,
            remaining_ns,
        }
    }
}

impl SessionInfo {
    /// A running game that is not paused.
    pub fn new(game: GameId, title: impl Into<String>) -> Self {
        Self {
            game,
            title: title.into(),
            paused: false,
            keep_waits: Scopes::NONE,
            changed_controls: Vec::new(),
        }
    }
}

impl VideoStatus {
    /// A status with its three texts and no alert.
    pub fn new(
        game: impl Into<String>,
        mode: impl Into<String>,
        result: impl Into<String>,
    ) -> Self {
        Self {
            game: game.into(),
            mode: mode.into(),
            result: result.into(),
            alert: false,
        }
    }

    /// The same status with the alert set to `alert`.
    pub fn with_alert(mut self, alert: bool) -> Self {
        self.alert = alert;
        self
    }
}

impl Notice {
    /// A message of a kind, with its number.
    pub fn new(id: NoticeId, text: impl Into<String>, kind: NoticeKind) -> Self {
        Self {
            id,
            text: text.into(),
            kind,
            choice: None,
            title: None,
            cancel: None,
        }
    }

    /// The same notice with the title `title` in place of the name of its
    /// kind.
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// The same notice with `label` on its first button in place of
    /// `Cancel`.
    pub fn with_cancel(mut self, label: impl Into<String>) -> Self {
        self.cancel = Some(label.into());
        self
    }

    /// The same notice with a second button labelled `label`.
    pub fn with_choice(mut self, label: impl Into<String>) -> Self {
        self.choice = Some(label.into());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scopes_never_allow_the_default_level() {
        let all = Scopes {
            global: true,
            system: true,
            game: true,
        };
        assert!(!all.allows(Level::Default));
        assert!(all.allows(Level::Game));
        let global_only = Scopes {
            global: true,
            ..Scopes::default()
        };
        assert!(global_only.allows(Level::Global));
        assert!(!global_only.allows(Level::System));
    }

    fn games(first: usize, n: usize) -> Vec<GameEntry> {
        (first..first + n)
            .map(|i| GameEntry::new(GameId(i as u64), SystemId(1), format!("Game {i}")))
            .collect()
    }

    #[test]
    fn a_game_window_maps_list_indices_to_rows() {
        let nes = GameSource::System(SystemId(1));
        let w = GameWindow::new(nes, 100, 10_000, games(100, 50));
        assert!(w.is_for(nes));
        assert!(!w.is_for(GameSource::Recents));
        assert_eq!(w.get(100).map(|g| g.id), Some(GameId(100)));
        assert_eq!(w.get(149).map(|g| g.id), Some(GameId(149)));
        assert_eq!(w.get(99), None);
        assert_eq!(w.get(150), None);
        assert_eq!(w.get(usize::MAX), None);
    }

    #[test]
    fn a_game_window_knows_what_it_covers() {
        let nes = GameSource::System(SystemId(1));
        let w = GameWindow::new(nes, 100, 120, games(100, 20));
        assert!(w.covers(nes, 100, 20));
        assert!(w.covers(nes, 110, 50));
        assert!(!w.covers(nes, 90, 20));
        assert!(!w.covers(GameSource::Favourites, 100, 5));
        assert!(w.covers(nes, usize::MAX, usize::MAX));
        assert!(!GameWindow::default().covers(nes, 0, 1));
    }

    #[test]
    fn a_settings_page_names_its_page() {
        let page = SettingsPage::new(PageId(3), "Display", Vec::new());
        assert!(page.is_for(PageId(3)));
        assert!(!page.is_for(PageId(4)));
        assert!(!SettingsPage::default().is_for(PageId(3)));
    }

    #[test]
    fn constructors_take_safe_defaults() {
        let item = MenuItem::new(SettingKey(1), "Interlace", SettingValue::Toggle(false));
        assert_eq!(
            (item.source, item.scopes, item.live),
            (Level::Default, Scopes::NONE, false)
        );
        assert!(!GameEntry::new(GameId(1), SystemId(1), "x").favourite);
        assert!(!SessionInfo::new(GameId(1), "x").paused);
        let notice = Notice::new(NoticeId(7), "Cannot start the game.", NoticeKind::Error);
        assert_eq!((notice.id, notice.kind), (NoticeId(7), NoticeKind::Error));
    }

    #[test]
    fn a_choice_option_is_enabled_until_it_has_a_reason() {
        let option = ChoiceOption::new("2x").with_detail("31.5 kHz 59.94 Hz");
        assert!(option.is_enabled());
        assert_eq!(option.detail, "31.5 kHz 59.94 Hz");
        let option = option.unavailable("Needs a 31 kHz monitor");
        assert!(!option.is_enabled());
        assert_eq!(ChoiceOption::from("Auto"), ChoiceOption::new("Auto"));
        assert_eq!(ChoiceOption::from(String::from("Auto")).detail, "");
    }

    #[test]
    fn a_choice_option_shows_its_short_form_in_the_value_column() {
        let option = ChoiceOption::new("HDMI/DP 1 (HDA Intel PCH)");
        assert_eq!(option.value_text(), "HDMI/DP 1 (HDA Intel PCH)");
        let option = option.with_short("HDMI/DP 1");
        assert_eq!(option.value_text(), "HDMI/DP 1");
        assert_eq!(option.label, "HDMI/DP 1 (HDA Intel PCH)");
    }

    #[test]
    fn a_video_status_has_no_alert_until_it_is_set() {
        let status = VideoStatus::new("256x224  60.099 Hz", "768x448p", "exact");
        assert!(!status.alert);
        assert_eq!(status.result, "exact");
        assert!(status.with_alert(true).alert);
        assert_eq!(Snapshot::default().video, None);
    }

    #[test]
    fn levels_order_from_least_to_most_specific() {
        assert!(Level::Default < Level::Global);
        assert!(Level::Global < Level::System);
        assert!(Level::System < Level::Game);
    }
}

/// The level that a picture position screen changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PictureScope {
    /// The monitor profile: every mode on it, the menu included. It opens
    /// from Settings > Display on the grid pattern.
    Monitor,
    /// The system of the running game. It opens from the quick menu.
    System,
    /// The running game. It opens from the quick menu.
    Game,
}

/// The picture position screen as the app holds it: the values of its
/// level, as the picture shows them now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PicturePosition {
    /// The level that the screen changes.
    pub scope: PictureScope,
    /// Horizontal steps, to the right.
    pub h: i16,
    /// Lines, down.
    pub v: i16,
    /// Width steps, wider; `None` on a TV, which has no width.
    pub width: Option<i16>,
    /// The last press stopped at a limit of the monitor profile.
    pub limit: bool,
}
