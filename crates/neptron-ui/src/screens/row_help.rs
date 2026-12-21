//! The help line of each settings row: what the row does, in one short
//! sentence, for the help box of its page. The app gives each row its line
//! from these texts, and the scenes use the same texts, so a scene shows
//! what the app shows. Each line fits the help box in both forms.

/// Display panel: Video output.
pub const VIDEO_OUTPUT: &str = "The connector that sends the picture.";
/// Display panel: Interlace, the row of a GPIO video board.
pub const INTERLACE: &str = "Lets a game with 480 or 576 lines use interlace.";
/// Display panel: Interlace, the option On.
pub const INTERLACE_ON: &str = "A game with 480 or 576 lines gets an interlaced mode.";
/// Display panel: Interlace, the option Off.
pub const INTERLACE_OFF: &str = "No interlace: every game gets a progressive mode.";
/// Display panel: Screen type.
pub const SCREEN_TYPE: &str = "What screen is connected. NEPTRON sends only modes it can show.";
/// Display panel: TV standard.
pub const TV_STANDARD: &str = "The colour and line system of the TV.";
/// Display panel: 60 Hz games.
pub const SIXTY_HZ_GAMES: &str = "What a 60 Hz game gets on a PAL TV.";
/// Display panel: Orientation.
pub const ORIENTATION: &str = "How the screen stands. The menus and the games turn with it.";
/// Display panel and the Picture page: Picture shape.
pub const PICTURE_SHAPE: &str = "How wide the game is on a TV.";
/// Display panel and the Picture page: Picture style.
pub const PICTURE_STYLE: &str = "How the game is sized: exact lines, game speed or full screen.";
/// Display panel and the Picture page: Refresh rate.
pub const REFRESH_RATE: &str = "How many pictures a second the screen gets.";
/// Display panel and the Picture page: Scanlines.
pub const SCANLINES: &str = "Dark lines between the game lines.";
/// Display panel and the Picture page: Scanline strength.
pub const SCANLINE_STRENGTH: &str = "How dark the scanlines are.";
/// Display panel and the Picture page: Flicker filter.
pub const FLICKER_FILTER: &str = "Blends lines on an interlaced picture.";
/// Display panel: Screensaver.
pub const SCREENSAVER: &str = "A dark moving picture after a time with no input.";
/// Display panel: Screensaver after.
pub const SCREENSAVER_AFTER: &str = "The time with no input before the screensaver starts.";
/// Display panel: Grid pattern.
pub const GRID_PATTERN: &str = "Shows a test grid.";
/// Display panel: Picture position.
pub const SCREEN_POSITION: &str = "Moves the picture on this screen type.";
/// Display panel in safe mode: Keep this picture.
pub const KEEP_PICTURE: &str = "Ends safe mode with this picture.";
/// Display panel in safe mode: Try my settings again.
pub const TRY_SETTINGS: &str = "Ends safe mode and applies the settings again.";
/// Picture page of the quick menu: Game rotation.
pub const GAME_ROTATION: &str = "Turns this game picture when it shows on its side.";

/// Audio panel: Volume.
pub const VOLUME: &str = "How loud the games are.";
/// Audio panel: Audio output.
pub const AUDIO_OUTPUT: &str = "The device that plays the sound.";

/// Input panel: Player 1 to Player 4.
pub const PLAYER: &str = "The controller of each player.";
/// Input panel: Extra controller.
pub const EXTRA_CONTROLLER: &str = "A further controller: it drives the menus only.";
/// Input panel: Keyboard.
pub const KEYBOARD: &str = "The keyboard plays as player 1.";
/// Input panel: Hold Start for menu.
pub const HOLD_START: &str = "Hold Start this long to open the quick menu.";
/// Page of a controller: Controller.
pub const CONTROLLER: &str = "The device on this port.";
/// Page of a controller: Layout.
pub const LAYOUT: &str = "Where the button layout comes from.";
/// Page of a controller: Test controller.
pub const TEST_CONTROLLER: &str = "Shows each button as you press it.";
/// Page of a controller: Map buttons.
pub const MAP_BUTTONS: &str = "Sets each button.";
/// Page of a controller: Reset layout.
pub const RESET_LAYOUT: &str = "Removes the custom layout of this model.";

/// Systems panel: the row of a system.
pub const SYSTEM: &str = "The settings of one console.";
/// Page of a system: Controller type.
pub const CONTROLLER_TYPE: &str = "Which controller of the console the games see.";

/// Library panel: Rescan games.
pub const RESCAN: &str = "Reads the games folder again.";

/// Network panel: the address of a port.
pub const ADDRESS: &str = "The address of the machine on the network.";
/// Network panel: Machine name.
pub const MACHINE_NAME: &str = "The name of the machine on the network, from the next start.";
/// Network panel: Name at next start.
pub const NAME_AT_NEXT_START: &str = "The name after the next start.";
/// Network panel: Warning.
pub const NAME_WARNING: &str = "A clash on the network.";
/// Network panel: Name in use.
pub const NAME_IN_USE: &str = "The name the machine has now.";
/// Network panel: Local name.
pub const LOCAL_NAME: &str = "The name to type to reach the share.";
/// Network panel: Share, Windows, macOS and Linux, Share user, Share
/// password.
pub const SHARE: &str = "How to reach the share.";

/// Machine panel: BIOS files.
pub const BIOS_FILES: &str = "Shows which BIOS files are there.";
/// Machine panel: Restart.
pub const RESTART: &str = "Stops and starts the machine.";
/// Machine panel: Shut down.
pub const SHUT_DOWN: &str = "Turns the machine off.";
/// Machine panel: Format share.
pub const FORMAT_SHARE: &str = "Erases and formats the share partition at the next start.";
/// Machine panel: Advanced.
pub const ADVANCED: &str = "Settings that are rarely needed.";
/// Advanced page: Screen buffer.
pub const SCREEN_BUFFER: &str = "The picture buffer layout. Change it only for a faulty picture.";

/// Quick menu: Resume.
pub const RESUME: &str = "Back to the game.";
/// Quick menu: Volume.
pub const GAME_VOLUME: &str = "How loud this game is.";
/// Quick menu: Controller type.
pub const GAME_CONTROLLER_TYPE: &str = "Which controller of the console this game sees.";
/// Quick menu: Game options.
pub const GAME_OPTIONS: &str = "The options of the emulator for this game.";
/// Quick menu: Picture.
pub const PICTURE: &str = "The picture settings of this game.";
/// Quick menu: Picture position.
pub const GAME_POSITION: &str = "Moves the picture for this game or this system.";
/// Quick menu: Disc.
pub const DISC: &str = "Changes the disc.";
/// Quick menu: Settings.
pub const SETTINGS: &str = "Settings for all games.";
/// Quick menu: Quit game.
pub const QUIT_GAME: &str = "Ends the game.";

/// Settings page: Display.
pub const DISPLAY_PANEL: &str = "Opens the screen and picture settings for all games.";
/// Settings page: Audio.
pub const AUDIO_PANEL: &str = "Opens the sound settings.";
/// Settings page: Input.
pub const INPUT_PANEL: &str = "Opens the controllers.";
/// Settings page: Systems.
pub const SYSTEMS_PANEL: &str = "Opens one page per console.";
/// Settings page: Library.
pub const LIBRARY_PANEL: &str = "Opens the game scan.";
/// Settings page: Network.
pub const NETWORK_PANEL: &str = "Opens the address, the name and the share.";
/// Settings page: Machine.
pub const MACHINE_PANEL: &str = "Opens BIOS files, restart, shut down.";

/// Every help line above, for the check that each one fits the help box.
pub const ALL: [&str; 63] = [
    VIDEO_OUTPUT,
    INTERLACE,
    INTERLACE_ON,
    INTERLACE_OFF,
    SCREEN_TYPE,
    TV_STANDARD,
    SIXTY_HZ_GAMES,
    ORIENTATION,
    PICTURE_SHAPE,
    PICTURE_STYLE,
    REFRESH_RATE,
    SCANLINES,
    SCANLINE_STRENGTH,
    FLICKER_FILTER,
    SCREENSAVER,
    SCREENSAVER_AFTER,
    GRID_PATTERN,
    SCREEN_POSITION,
    KEEP_PICTURE,
    TRY_SETTINGS,
    GAME_ROTATION,
    VOLUME,
    AUDIO_OUTPUT,
    PLAYER,
    EXTRA_CONTROLLER,
    KEYBOARD,
    HOLD_START,
    CONTROLLER,
    LAYOUT,
    MAP_BUTTONS,
    RESET_LAYOUT,
    SYSTEM,
    CONTROLLER_TYPE,
    RESCAN,
    ADDRESS,
    MACHINE_NAME,
    NAME_AT_NEXT_START,
    NAME_WARNING,
    NAME_IN_USE,
    LOCAL_NAME,
    SHARE,
    BIOS_FILES,
    RESTART,
    SHUT_DOWN,
    FORMAT_SHARE,
    ADVANCED,
    SCREEN_BUFFER,
    RESUME,
    GAME_VOLUME,
    GAME_CONTROLLER_TYPE,
    GAME_OPTIONS,
    PICTURE,
    GAME_POSITION,
    DISC,
    SETTINGS,
    QUIT_GAME,
    DISPLAY_PANEL,
    AUDIO_PANEL,
    INPUT_PANEL,
    SYSTEMS_PANEL,
    LIBRARY_PANEL,
    NETWORK_PANEL,
    MACHINE_PANEL,
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metrics::{Form, Metrics};
    use crate::text;
    use crate::theme::Theme;

    #[test]
    fn every_help_line_fits_the_help_box_in_both_forms() {
        let theme = Theme::default();
        for form in [Form::Landscape, Form::Portrait] {
            let metrics = Metrics::of(form, &theme);
            let (width, lines) = super::super::page::help_room(&metrics, &theme);
            for help in ALL {
                let wrapped: Vec<&str> = text::wrap(help, width).collect();
                assert!(
                    wrapped.len() <= lines,
                    "{form:?}, {width} px, {lines} lines: {wrapped:?}"
                );
            }
        }
    }

    #[test]
    fn the_list_holds_each_line_once() {
        for (i, help) in ALL.iter().enumerate() {
            assert!(!help.is_empty());
            assert!(!ALL[..i].contains(help), "{help}");
        }
    }
}
