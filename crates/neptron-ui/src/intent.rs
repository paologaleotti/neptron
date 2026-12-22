//! What goes out of the UI: requests that the app carries out. The UI never
//! acts itself.

use crate::snapshot::{
    ActionId, DrawKind, GameId, GameSource, Level, NoticeId, PageId, PictureScope, ProfileId,
    SettingKey,
};

/// A request from the UI to the app.
///
/// The enum is exhaustive on purpose: a new intent must break the build of
/// the app until the app handles it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Intent {
    /// Put the rows `first..first + count` of a game list in
    /// [`crate::Snapshot::games`]. The app may send more rows around them.
    LoadGames {
        /// The list.
        source: GameSource,
        /// The index of the first row needed.
        first: usize,
        /// The number of rows needed.
        count: usize,
    },
    /// Put the rows of a settings page in [`crate::Snapshot::settings`].
    LoadSettings {
        /// The page.
        page: PageId,
    },
    /// Start a game.
    Launch {
        /// The game.
        game: GameId,
    },
    /// Add a game to the favourites or remove it.
    ToggleFavourite {
        /// The game.
        game: GameId,
    },
    /// Write a setting value at a level.
    SetValue {
        /// The setting.
        key: SettingKey,
        /// The level to write.
        level: Level,
        /// The new value.
        value: Value,
    },
    /// Remove the value of a setting at a level, so that it inherits again.
    ResetValue {
        /// The setting.
        key: SettingKey,
        /// The level to clear.
        level: Level,
    },
    /// Move the buttons of the actions of the game that changed in this
    /// visit of the quick menu
    /// ([`crate::snapshot::SessionInfo::changed_controls`]) from the game
    /// level to this wider level.
    KeepControls(Level),
    /// Run a menu action.
    Action(ActionId),
    /// Change the monitor profile.
    SelectProfile(ProfileId),
    /// Keep the signal change that waits for confirmation.
    KeepMode,
    /// Revert the signal change that waits for confirmation.
    RevertMode,
    /// Close the quick menu and continue the game.
    Resume,
    /// Stop the game. The run ends, and the next run starts on the home
    /// screen.
    QuitGame,
    /// Remove a notice from the snapshot: the player has read it, or chose
    /// `Cancel` in a notice with a choice.
    DismissNotice(NoticeId),
    /// The player chose the second button of a notice with a choice
    /// ([`crate::snapshot::Notice::choice`]). The app removes the notice.
    AcceptNotice(NoticeId),
    /// Keep the map on trial of the mapping on show.
    KeepPadMapping,
    /// End the mapping on show with no change.
    CancelPadMapping,
    /// Start the guided mapping again, from the trial of its map.
    RedoPadMapping,
    /// Give the controller of the mapping on show this kind.
    ChoosePadKind(DrawKind),
    /// The new input has a letter already: the two letters swap inputs.
    SwapPadInput,
    /// Map only the letters that the new map lacks for the menus.
    MapMissingControls,
    /// Leave the test screen of a controller.
    LeavePadTest,
    /// A step of the picture position screen.
    Picture(PictureIntent),
}

/// What the picture position screen asks of the app. The app applies each
/// change at once, and writes only on [`PictureIntent::Store`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PictureIntent {
    /// Open the screen at a level: the snapshot shows its stored values.
    Open(PictureScope),
    /// One step on one axis, applied at once, unless it passes a limit.
    Step {
        /// The axis.
        axis: PictureStep,
        /// +1 or -1.
        delta: i8,
    },
    /// Set the three values of the level to 0, applied at once.
    Reset,
    /// Write the values of the level, and close the screen.
    Store,
    /// Apply the stored values again, and close the screen.
    Restore,
}

/// An axis of a picture position step.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PictureStep {
    /// The horizontal position: +1 is to the right.
    H,
    /// The vertical position: +1 is down.
    V,
    /// The width: +1 is wider.
    Width,
}

/// A new setting value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Value {
    /// On or off.
    Toggle(bool),
    /// An integer.
    Number(i64),
    /// The index of an option.
    Choice(usize),
}
