# 7. The screens and the UI flow

This page covers what the player sees and presses in the menus: the screens, the buttons between them, the rows of each page, the video block, the confirm dialog, the keep prompt, the notices, and when a change reaches its settings file. The UI (`neptron-ui`) decides nothing about the display. It sends intents, and the app (`apps/neptron/src/shell`) carries them out. A display change goes through [the guard](03-guard.md); the mode comes from [ODREN](04-odren.md) and [the policy](05-policy.md).

The menu canvas is 320x240. The golden pictures below are the reference renders. They use test fixtures (system names, game titles, video modes). A test of the app (`the_scenes_of_the_picture_rows_show_what_the_app_builds`) holds the options of the picture rows in the scenes equal to the options that the app builds. This page quotes the texts of the code.

## Diagrams

### Overview: the screen stack

One run of the frontend is one process. A run shows the menus, or it runs one game. A launch and the end of a game end the run with exit code `RELAUNCH_EXIT_CODE` = 75, and the next run starts on Home. See [frontend boot](02-frontend-boot.md).

```mermaid
flowchart TD
    Home["Home<br/>systems, Favourites,<br/>Recent games, Settings"]
    List["Game list"]
    Set["Settings page<br/>Display, Audio, Input, Systems,<br/>Library, Network, Machine"]
    Sys["Machine panel<br/>BIOS files, Restart, Shut down"]
    Ask["Confirm question<br/>focus on Cancel"]
    Power["Run ends: exit 80 or 81<br/>launcher asks init"]
    Disp["Display panel"]
    Aud["Audio panel"]
    Opt["Option list"]
    Grid["Grid pattern"]
    Relaunch["Run ends: exit 75<br/>next run runs the game"]
    Game["Game<br/>nothing drawn"]
    QM["Quick menu<br/>game paused"]
    Keep["Keep prompt"]
    Quit["Run ends: exit 75<br/>next run starts on Home"]

    Home -->|"Accept on a system,<br/>Favourites or Recent games"| List
    Home -->|"Accept on Settings"| Set
    Set -->|"Accept on Display"| Disp
    Set -->|"Accept on Audio"| Aud
    Set -->|"Accept on System"| Sys
    Set -->|"Accept on Library"| Lib["Library panel<br/>Rescan games"]
    Lib -->|"Back"| Set
    Set -->|"Accept on Network"| Net["Network panel<br/>address, host name, share"]
    Net -->|"Back"| Set
    Set -->|"Accept on Input"| In["Input panel<br/>players, pads"]
    In -->|"Accept on a present pad"| Pad["Page of a controller<br/>Test controller, Kind, Map buttons,<br/>one row per button"]
    Pad -->|"Accept on Map buttons, Kind<br/>or a button"| Map["Mapping of a controller"]
    Map -->|"Keep, cancel, back, no input,<br/>pad away"| Pad
    Pad -->|"Accept on Test controller"| Test["Test of a controller"]
    Test -->|"Hold A+B 1 s, 30 s with no input, 300 s in all,<br/>Back on another device, pad away"| Pad
    Pad -->|"Back"| In
    In -->|"Back"| Set
    Sys -->|"Accept on Restart or Shut down<br/>game list run only"| Ask
    Ask -->|"Accept on Cancel"| Sys
    Ask -->|"Right, then Accept"| Power
    Sys -->|"Back"| Set
    Set -->|"Back"| Home
    List -->|"Back"| Home
    List -->|"Accept on a game"| Relaunch
    Relaunch --> Game
    Disp -->|"Accept on a choice row"| Opt
    Aud -->|"Accept on a choice row"| Opt
    Disp -->|"Accept on Grid pattern"| Grid
    Opt -->|"Accept or Back"| Disp
    Grid -->|"Accept or Back"| Disp
    Disp -->|"Back"| Set
    Aud -->|"Back"| Set
    Game -->|"Select+Start held 0.5 s, or Start hold"| QM
    QM -->|"Accept on Controls"| Ctl["Controls page<br/>Layout, Test controller,<br/>actions, resets"]
    Ctl -->|"Accept on Layout"| Opt
    Ctl -->|"Accept on Test controller"| Test
    Ctl -->|"Back"| QM
    QM -->|"Resume or Back,<br/>no change noted"| Game
    QM -->|"Resume, Back or Quit game<br/>with changes noted"| Keep
    Keep -->|"a button"| Game
    QM -->|"Quit game, no change"| Quit
```

From the quick menu the player also reaches the video page, the Settings page with its panels, the option lists and the grid pattern (next diagram). Back closes the screen on top, and the screen under it gets the focus back on the row that opened the closed screen. Back on Home does nothing. With no games, Home has one row `Settings`, so the display and audio panels are reachable on a new stick.

### Detail: the quick menu

```mermaid
stateDiagram-v2
    [*] --> Rows : Select and Start held 0.5 s, or Start hold
    Rows --> VideoPage : Accept on Picture
    VideoPage --> OptionList : Accept on a choice row
    OptionList --> VideoPage : Accept or Back
    VideoPage --> Rows : Back
    Rows --> SettingsPage : Accept on Settings
    SettingsPage --> DisplayPanel : Accept on Display
    DisplayPanel --> SettingsPage : Back
    SettingsPage --> Rows : Back
    Rows --> Resumed : Resume or Back with no change
    Rows --> KeepPrompt : Resume or Back or Quit with a change
    KeepPrompt --> Resumed : button after Resume
    KeepPrompt --> Quitting : button after Quit
    Rows --> Quitting : Quit game with no change
    Quitting --> Rows : Back if the game did not stop
    Resumed --> [*]
    Quitting --> [*] : session ends, run relaunches
```

- The grid pattern opens from the display panel, also when the quick menu opened that panel (`Settings > Display`).
- The keep prompt sees only changes at the game level (the first page, the video page and the Controls page). A change on a panel of the Settings page never starts it.
- The keep prompt forgets a change that the app took back (the guard reverted a display change that was not kept). When the player leaves the video page, and when the prompt would open, a change whose row no longer shows that value at the game level is not asked about and not moved.
- The UI takes no more actions in the frame of a change at the game level, so a Back in the same frame does not leave the page before the snapshot shows the change.
- The quick menu hotkey does nothing while the menu is open, at any depth: the session ignores it while the core is paused.

### Detail: who gets a button press

Each frame the router gives each action to one place only, in this order.

```mermaid
flowchart TD
    A["UI action"] --> SS{"Screensaver<br/>in the snapshot?"}
    SS -->|"yes"| Drop["Dropped"]
    SS -->|"no"| C{"Confirm dialog<br/>in the snapshot?"}
    C -->|"yes"| CD["Confirm dialog"]
    C -->|"no"| PM{"Mapping of a controller<br/>in the snapshot?"}
    PM -->|"yes"| PMD["Mapping"]
    PM -->|"no"| N{"Unread notice, and<br/>not a game shown alone?"}
    N -->|"yes"| ND["Notice"]
    N -->|"no"| T{"Screen on top"}
    T -->|"Game"| G["Menu opens the quick menu,<br/>every other action is ignored"]
    T -->|"another screen"| S["That screen"]
```

While the game is shown alone (top screen `Game`, no confirm dialog, no guided mapping), the app drops every navigation action except the `Menu` action that it makes from the quick menu hotkey. So the X button does nothing during play. The session pauses itself at the hotkey. While a confirm dialog is on screen the app holds that `Menu` action back, because the dialog takes every action; the frame after the dialog closes, the action opens the quick menu. So a paused game always shows the dialog or the quick menu.

### Detail: the confirm dialog

```mermaid
stateDiagram-v2
    [*] --> OnRevert : new confirmation id
    OnRevert --> OnKeep : Right, a fresh press, while time is left
    OnKeep --> OnRevert : Left, or the time runs out
    OnRevert --> Answered : Accept or Back sends RevertMode
    OnKeep --> Answered : Accept sends KeepMode
    OnKeep --> Answered : Back sends RevertMode
    Answered --> [*] : snapshot drops the confirmation
    OnRevert --> [*] : deadline, the app reverts
    OnKeep --> [*] : deadline, the app reverts
    Answered --> [*] : deadline, the app reverts
```

`OnRevert` and `OnKeep` are not names in the code. They stand for the focus of the `Dialog` in `Confirm`. `Answered` is the field `answered`. The UI cannot tell a fresh press from a key repeat. The app sends only fresh presses to a confirmation, because `Navigator::hold_back` stops every repeat and ignores every key held when the prompt opens. At 0 s the dialog shows `Revert` alone.

### Detail: what a settings change does

```mermaid
flowchart TD
    I["SetValue or ResetValue<br/>at a level"] --> O{"display.output, or<br/>no file for the level?"}
    O -->|"yes"| X["Ignored"]
    O -->|"no"| M{"Value accepted<br/>in memory?"}
    M -->|"no"| E["Error notice:<br/>The setting was not changed"]
    M -->|"yes"| S{"Safety of the setting"}
    S -->|"None: scanlines,<br/>strength, Start hold"| W["Written at once,<br/>applied live"]
    S -->|"Validated or ConfirmOrRevert:<br/>style, refresh, monitor"| P{"Display config same as<br/>the active one, no prompt open?"}
    P -->|"yes"| W2["Written at once,<br/>no dialog"]
    P -->|"no"| G["Guard.propose:<br/>new mode on screen,<br/>confirm dialog opens"]
    G -->|"Keep"| K["Confirmed: written"]
    G -->|"Revert, timeout,<br/>or no picture"| R["Rolled back in memory,<br/>Note notice"]
```

## States and screens

The screen id is the id in the widget tree (`out.tree.set_screen`).

| Screen | Screen id | What the user sees | Golden picture |
| --- | --- | --- | --- |
| Home | `home` | Title `NEPTRON`. A box with one row per system that has games (name, then `1 game` or `N games`), then `Favourites`, `Recent games`, `Settings`, each with an arrow. Hint `Accept: open`. | [home.ppm](../../crates/neptron-ui/tests/golden/screens/home.ppm) |
| Home with no games | `home` | The text `No games yet.` and where to copy games (the `roms` folder of the share partition, one folder per system, for example `roms/snes` and `roms/arcade`; plain files and `.zip` files), then one row `Settings` at the bottom, with its arrow. The tier 3 boot golden shows this screen under a notice. | [home-empty.ppm](../../crates/neptron-ui/tests/golden/screens/home-empty.ppm) |
| Settings page | `settings` | Title `Settings` (the breadcrumb). One row per panel of `SETTINGS_PANELS`: `Display`, `Audio`, `Input`, `Systems`, `Library`, `Network`, `Machine`. Under them a help box with what the focused panel holds. Hints `Accept: open`, `Back: return`. | [settings.ppm](../../crates/neptron-ui/tests/golden/screens/settings.ppm) |
| Input panel | `input` | Title `Settings > Input`. Rows `Player 1` to `Player 4` with the name of the pad of each port, `<name> (away)` for a pad that went away in a game, or `None`; one `Extra controller` row for each pad on ports 4 to 7; `Keyboard` with `Player 1`. Then the option row `Hold Start for menu` (`Off`, `1 s` to `10 s`). A row of a present pad opens the page of that pad; a row with no pad or an away pad is information only. The rows follow the pads while the panel is on screen. `docs/spec/input-players.md` and `docs/spec/input-remapping.md` have the rules. | [input.ppm](../../crates/neptron-ui/tests/golden/screens/input.ppm), [input-empty.ppm](../../crates/neptron-ui/tests/golden/screens/input-empty.ppm) |
| Page of a controller | `page` | Title: the label of the row (`Player 1`). The head: the drawing of the kind, lit while an input is held, the name and `Layout: built-in`, `custom` or `generic`. Rows `Test controller`, `Kind`, `Map buttons`, `Reset layout`, then one row per place with its letter and its input; Accept on such a row changes that button. `Test controller` needs only a present pad and also opens in a game (quick menu, `Settings`, `Input`). In a game the other actions are disabled with `Not during a game`. `docs/spec/controls.md`, 7.1, has the rows. | [pad-page-stick8.ppm](../../crates/neptron-ui/tests/golden/screens/pad-page-stick8.ppm), [pad-page-gamepad.ppm](../../crates/neptron-ui/tests/golden/screens/pad-page-gamepad.ppm), [pad-page-other.ppm](../../crates/neptron-ui/tests/golden/screens/pad-page-other.ppm) |
| Test of a controller | `pad-test` | Title `Test controller`, right `Player N`. The name and the kind of the controller, the drawing of its kind (gamepad, 6-button pad, 6-button stick, 8-button stick) or the grid of raw inputs (kind `Other`), lit while each input is held. Lines `Last:` (raw input, letter, place), `Game:` (in a game whose core names its buttons), `Lever:` (sticks), `Axes:` (kind `Other`), `Note:` (a stuck input or a drifting stick). Hints `Hold A+B: leave` and `No input: leave in N s`. The tested pad drives no menu: hold A and B for 1 s to leave. Back from a keyboard or another pad leaves. In a game the core stays paused and reads nothing. `docs/spec/controls.md`, 7.2, has the rules. | [pad-test-stick8.ppm](../../crates/neptron-ui/tests/golden/screens/pad-test-stick8.ppm), [pad-test-stick6.ppm](../../crates/neptron-ui/tests/golden/screens/pad-test-stick6.ppm), [pad-test-pad6.ppm](../../crates/neptron-ui/tests/golden/screens/pad-test-pad6.ppm), [pad-test-gamepad.ppm](../../crates/neptron-ui/tests/golden/screens/pad-test-gamepad.ppm), [pad-test-other.ppm](../../crates/neptron-ui/tests/golden/screens/pad-test-other.ppm), [pad-test-in-game.ppm](../../crates/neptron-ui/tests/golden/screens/pad-test-in-game.ppm) |
| Kind of a controller | `pad-mapping/kind` | Title `Kind of controller`. The five kinds, `In use` or `Proposed` at the right of one of them, and the drawing of the focused kind. Hints `Accept: choose`, `Back: cancel`. No limit of time. Game list run only, as every screen of the mapping. | [pad-kind.ppm](../../crates/neptron-ui/tests/golden/screens/pad-kind.ppm), [pad-kind-gamepad.ppm](../../crates/neptron-ui/tests/golden/screens/pad-kind-gamepad.ppm), [pad-kind-other.ppm](../../crates/neptron-ui/tests/golden/screens/pad-kind-other.ppm) |
| Step of the mapping | `pad-mapping` | Title `Map buttons`, right `Step N of M`. The name and the kind, the drawing with the target lit, the prompt (the place first, the letter second), a progress bar, a note when there is one, `No input: cancel in N s`. Hints `Hold: skip`, `Keyboard Back: cancel`. `docs/spec/controls.md`, 6.3 and 6.4, has the steps and the texts. | [pad-mapping-lever.ppm](../../crates/neptron-ui/tests/golden/screens/pad-mapping-lever.ppm), [pad-mapping-stick8.ppm](../../crates/neptron-ui/tests/golden/screens/pad-mapping-stick8.ppm), [pad-mapping-gamepad.ppm](../../crates/neptron-ui/tests/golden/screens/pad-mapping-gamepad.ppm), [pad-mapping-other.ppm](../../crates/neptron-ui/tests/golden/screens/pad-mapping-other.ppm), [pad-mapping-skip.ppm](../../crates/neptron-ui/tests/golden/screens/pad-mapping-skip.ppm), [pad-mapping-taken.ppm](../../crates/neptron-ui/tests/golden/screens/pad-mapping-taken.ppm) |
| Change one button | `pad-mapping/change` | Title `Change one button`, right `Player N`. The same screen for one button, with `Now: Button 7`. Hints `Hold: none`, `Keyboard Back: cancel`. | [pad-change-one.ppm](../../crates/neptron-ui/tests/golden/screens/pad-change-one.ppm) |
| Swap | `pad-mapping/shared` | A dialog: the pressed input drives another button already. Title `Button 7 is R`, what the swap gives, buttons `Cancel` (focus), `Swap`. Back does nothing. | [pad-change-shared.ppm](../../crates/neptron-ui/tests/golden/screens/pad-change-shared.ppm) |
| Layout not complete | `pad-mapping/incomplete` | A dialog: the new map lacks a direction, A or B. What is missing, buttons `Cancel` (focus), `Map them`. Back does nothing. | [pad-incomplete.ppm](../../crates/neptron-ui/tests/golden/screens/pad-incomplete.ppm) |
| Trial of a layout | `pad-mapping/trial` | Title `Keep this layout?`. The test screen with the new map, and the buttons `Cancel`, `Redo`, `Keep` (focus). Hints `Accept: choose`, `No input: old layout in N s`. Back gives the old layout back at once. | [pad-trial.ppm](../../crates/neptron-ui/tests/golden/screens/pad-trial.ppm), [pad-trial-gamepad.ppm](../../crates/neptron-ui/tests/golden/screens/pad-trial-gamepad.ppm) |
| Library panel | `library` | Title `Settings > Library`. One action row, `Rescan games` (see the transitions). | [library-scanning.ppm](../../crates/neptron-ui/tests/golden/screens/library-scanning.ppm) |
| Network panel | `network` | Title `Settings > Network`. Information rows (kind `Info`: no input, no hint, no arrow) and one choice row: `Address <port>` with its IPv4 address for each wired port (or `Address` with `None (no cable or no network)`, `Not known` or `Reading...`), the choice row `Machine name` (`Auto (<name>)` or a name), `Name at next start` when the setting gives another name, `Name in use`, `Share` (`On` or `Off`) and, with the share on, `Local name` (`<host_name>.local`), `Windows` (`\\<address>\share`), `macOS, Linux` (`smb://<address>/share`), `Share user` and `Share password` (`neptron`). The rows follow `/run/neptron/network.toml` while the panel is on screen. Hint `Back: return`. `docs/spec/network-panel.md` has every state. | [network.ppm](../../crates/neptron-ui/tests/golden/screens/network.ppm), [network-no-address.ppm](../../crates/neptron-ui/tests/golden/screens/network-no-address.ppm), [network-unknown.ppm](../../crates/neptron-ui/tests/golden/screens/network-unknown.ppm), [network-share-off.ppm](../../crates/neptron-ui/tests/golden/screens/network-share-off.ppm), [network-two-ports.ppm](../../crates/neptron-ui/tests/golden/screens/network-two-ports.ppm) |
| Machine panel | `system` | Title `Settings > Machine`. The row `BIOS files`, with an arrow, always enabled. Two action rows, `Restart` and `Shut down`, with no arrow, and a further one, `Format share`, only when `storage.toml` offers a format of the share partition. In a game every action row is disabled with the reason `Not during a game`; in a run with no launcher that has power control, with `Needs the launcher`. Hints `Accept: choose`, `Back: return`. | [system.ppm](../../crates/neptron-ui/tests/golden/screens/system.ppm), [system-format.ppm](../../crates/neptron-ui/tests/golden/screens/system-format.ppm) |
| BIOS files page | `page` | Title `Settings > Machine > BIOS files`. One information row for each BIOS file of each system: the system name with the region (`PlayStation (USA)`) and `Found: <file>`, `Missing: <file>` or `Wrong file: <file>`. With no system that needs one: `BIOS files`, `None needed`. Before the first survey: `Reading...`. | [bios-files.ppm](../../crates/neptron-ui/tests/golden/screens/bios-files.ppm), [bios-files-none.ppm](../../crates/neptron-ui/tests/golden/screens/bios-files-none.ppm) |
| Confirm question | `confirm-action` | A dialog over the Machine panel. Title `Restart NEPTRON?` or `Shut down NEPTRON?`. Message `Settings and saves are written first. Then the machine starts again.` or `... Then the machine turns off.`. For the format: title `Format the share partition?`, message `NEPTRON finds no file system it can read on the partition for games (<size>). Formatting it erases everything on it.`. Buttons `Cancel` (focus) and the label of the row. Hint `Accept: choose`. Back does nothing. | [system-shutdown-confirm.ppm](../../crates/neptron-ui/tests/golden/screens/system-shutdown-confirm.ppm), [system-format-confirm.ppm](../../crates/neptron-ui/tests/golden/screens/system-format-confirm.ppm) |
| After the confirm | `confirm-action/working` | A box with no buttons over the Machine panel. Title `Shut down`, `Restart` or `Format share`. Text `Shutting down...`, `Restarting...` or `Formatting at the next start...`. No hints. It is the last frame of the run, and it stays on the wire until init stops the launcher. Back closes it. | [system-shutting-down.ppm](../../crates/neptron-ui/tests/golden/screens/system-shutting-down.ppm) |
| Audio panel | `audio` | Title `Settings > Audio`. The rows `Volume` and `Audio output`. Hints of the focused row, `Back: return`. | [audio.ppm](../../crates/neptron-ui/tests/golden/screens/audio.ppm), [audio-output.ppm](../../crates/neptron-ui/tests/golden/screens/audio-output.ppm) |
| Game list | `games` | Title: the system name, `Favourites` or `Recent games` (`Games` if the system is not found). Right of the title: `N/total`. A list of titles, `*` after a favourite, `...` for a row not loaded yet. Under the list, the focused title in full on two lines. Hints `Accept: play` (only when the list has a game) and `Back: systems` (a system list) or `Back: home` (Favourites, Recent games). Arcade lists: see `docs/spec/arcade.md`. | [games-top.ppm](../../crates/neptron-ui/tests/golden/screens/games-top.ppm), [games-middle.ppm](../../crates/neptron-ui/tests/golden/screens/games-middle.ppm), [games-end.ppm](../../crates/neptron-ui/tests/golden/screens/games-end.ppm), [games-one.ppm](../../crates/neptron-ui/tests/golden/screens/games-one.ppm), [games-arcade.ppm](../../crates/neptron-ui/tests/golden/screens/games-arcade.ppm), [games-versions.ppm](../../crates/neptron-ui/tests/golden/screens/games-versions.ppm) |
| Empty game list | `games` | A text that says why: `This system has no games now.` plus where to put them, `No favourites yet.` plus `Press Menu on a game in a game list to add it here.`, or `No games played yet.` | [games-empty.ppm](../../crates/neptron-ui/tests/golden/screens/games-empty.ppm) |
| Display panel | `display` | Title `Settings > Display`. An info box: `Video output`, `Mode`, `Screen`. Under it the rows of the display page, then the help box of the focused row. Hints of the focused row, `Back: return`. | [display.ppm](../../crates/neptron-ui/tests/golden/screens/display.ppm), [display-tv.ppm](../../crates/neptron-ui/tests/golden/screens/display-tv.ppm), [display-safe-mode.ppm](../../crates/neptron-ui/tests/golden/screens/display-safe-mode.ppm) |
| Display panel in a game | `display` | The info box shows `Video output` and `Screen` only. Under it the video block (heading `Video`, lines `Game`, `Mode`, result). Then the rows, with no help box while the block shows. The block shows only when two lines of rows fit under it; else, and with a skin whose rows are too tall, the panel keeps the three-line info box and no block, and the help box shows under the rows. | [display-video.ppm](../../crates/neptron-ui/tests/golden/screens/display-video.ppm) |
| Option list | `options` | Title: the breadcrumb, which ends with the row label. One line per option with its detail. A small mark left of the option in use. A dim option shows its reason. Under the list, the detail of the focused option in full, or `Not available. ` and the reason. Hints `Accept: use`, `Back: cancel`. | [display-style.ppm](../../crates/neptron-ui/tests/golden/screens/display-style.ppm), [picture-mode.ppm](../../crates/neptron-ui/tests/golden/screens/picture-mode.ppm), [refresh-rate.ppm](../../crates/neptron-ui/tests/golden/screens/refresh-rate.ppm) |
| Grid pattern | `pattern/grid` | A fixed test picture: dim grid with a 16 px pitch, white border on the canvas edge, dashed cyan frame on the safe area (5 %), amber frame at 10 %, a large white circle and four small ones near the corners, a centre plate with `NEPTRON`, the mode and the line rate, the caption `Back: return`. It ignores the skin. | [grid.ppm](../../crates/neptron-ui/tests/golden/pattern/grid.ppm) |
| Screensaver | `screensaver` | A black screen with `NEPTRON` that moves and bounces, after `Screensaver after` with no input, in the menus and in a paused game. The wake input is consumed. `docs/spec/screensaver.md` has the rules. | [screensaver-start.ppm](../../crates/neptron-ui/tests/golden/screens/screensaver-start.ppm), [screensaver-wall.ppm](../../crates/neptron-ui/tests/golden/screens/screensaver-wall.ppm), [screensaver-later.ppm](../../crates/neptron-ui/tests/golden/screens/screensaver-later.ppm) |
| Game | `game` | Nothing. The game picture only. Under a confirm dialog the UI draws its background over the game. | none |
| Quick menu | `quick-menu` | Title: the game name. Right of the title: `Paused`. The rows `Resume`, `Volume`, `Controls`, `Controller type`, `Game options`, `Picture`, `Picture position`, `Disc` (only for a game whose core holds two discs or more), `Save state`, `Load state`, `Undo load` (while a load can be undone), `Continue next time`, `Settings`, `Quit game`. Under them the help box of the focused row. Hints of the focused row, `Back: resume`. | [quick-menu.ppm](../../crates/neptron-ui/tests/golden/screens/quick-menu.ppm), [quick-menu-volume.ppm](../../crates/neptron-ui/tests/golden/screens/quick-menu-volume.ppm), [quick-menu-disc.ppm](../../crates/neptron-ui/tests/golden/screens/quick-menu-disc.ppm) |
| Disc page | `page` | Title `<game> > Disc`. One action row for each disc, `Disc 1`, `Disc 2`, ...; the disc in the drive is disabled with `In the drive`. Accept on another disc changes the disc. | [disc.ppm](../../crates/neptron-ui/tests/golden/screens/disc.ppm) |
| Picture page | `quick-menu/video` | Title `<game> > Picture`. The video block (when a status exists and there is room), then the display rows of the game. Hints of the focused row, `Back: return`. | [quick-menu-video.ppm](../../crates/neptron-ui/tests/golden/screens/quick-menu-video.ppm), [quick-menu-video-filtered.ppm](../../crates/neptron-ui/tests/golden/screens/quick-menu-video-filtered.ppm), [quick-menu-video-long.ppm](../../crates/neptron-ui/tests/golden/screens/quick-menu-video-long.ppm), [quick-menu-panel.ppm](../../crates/neptron-ui/tests/golden/screens/quick-menu-panel.ppm), [breadcrumb-long.ppm](../../crates/neptron-ui/tests/golden/screens/breadcrumb-long.ppm) |
| Controls page | `page` | Title `<game> > Controls`. The head line `Player 1` with the name of the controller, or `No controller`. Rows `Layout` (the layout in use and its level; `None for this system` or `No controller` when disabled) and `Test controller`, one row for each action of the game with its button, its place and its level, then the resets of the game, the system and all games. X on an action takes its change back. `docs/spec/controls.md`, 7.3, has the rules. | [quick-menu-controls.ppm](../../crates/neptron-ui/tests/golden/screens/quick-menu-controls.ppm), [quick-menu-controls-none.ppm](../../crates/neptron-ui/tests/golden/screens/quick-menu-controls-none.ppm) |
| Change of a button | `pad-mapping/change` | The drawing of the controller with the button of the action in the accent colour, `Press the button for <action>`, `Now: <button>`, `No input: cancel in 12 s`. Hints `Hold: none`, `Keyboard Back: cancel`. | [controls-change.ppm](../../crates/neptron-ui/tests/golden/screens/controls-change.ppm) |
| Question of the swap | `pad-mapping/shared` | A dialog over the Controls page. Title `Top row 4 does 3x Punch`, the message says what the swap gives. Buttons `Cancel` (focus), `Swap`. | [controls-swap.ppm](../../crates/neptron-ui/tests/golden/screens/controls-swap.ppm) |
| Layout choice | `options` | Title `<game> > Controls > Layout`. The layouts for the kind of the controller of player 1, `Default` at the right of the default, then `None: my buttons as they are`. Under the list, the drawing of the controller with the actions of the game on the places of the focused option, and the name of the controller. Hints `Accept: use`, `Back: cancel`. `docs/spec/controls.md`, 7.4, has the rules. | [layout-neogeo.ppm](../../crates/neptron-ui/tests/golden/screens/layout-neogeo.ppm), [layout-neogeo-box.ppm](../../crates/neptron-ui/tests/golden/screens/layout-neogeo-box.ppm), [layout-neogeo-stick6.ppm](../../crates/neptron-ui/tests/golden/screens/layout-neogeo-stick6.ppm), [layout-capcom.ppm](../../crates/neptron-ui/tests/golden/screens/layout-capcom.ppm), [layout-megadrive.ppm](../../crates/neptron-ui/tests/golden/screens/layout-megadrive.ppm), [layout-gamepad.ppm](../../crates/neptron-ui/tests/golden/screens/layout-gamepad.ppm), [layout-naomi.ppm](../../crates/neptron-ui/tests/golden/screens/layout-naomi.ppm) |
| Keep prompt | `quick-menu/keep` | A dialog over the quick menu. Title `Keep the changes?`. Message `Keep the new settings for this game only, for all games of this system, or for all games?`, then `Changed:` with the names of the changes. Buttons `This game` (focus), `System`, `All games`. Hint `Accept: choose`. Back does nothing. | [quick-menu-keep.ppm](../../crates/neptron-ui/tests/golden/screens/quick-menu-keep.ppm) |
| Confirm dialog | `confirm` | A dialog over any screen, also over a running game. Title `Keep this picture?`. Message: `Keep the new picture?`, `No answer brings the old one back.`, an empty line, then `The old picture returns in N s.` (N counts down, rounded up to whole seconds), or `The old picture comes back now.` at 0. Buttons `Revert` (focus), `Keep`. Hints `Accept: revert`, `Right, then Accept: keep`. At 0 s only `Revert` shows, with the hint `Accept: revert`. In the frame of an answer the last line is `One moment.` and the hints are empty. | [confirm-10s.ppm](../../crates/neptron-ui/tests/golden/screens/confirm-10s.ppm), [confirm-3s.ppm](../../crates/neptron-ui/tests/golden/screens/confirm-3s.ppm), [confirm-0s.ppm](../../crates/neptron-ui/tests/golden/screens/confirm-0s.ppm) |
| Notice | `notice` | A dialog over any screen except a game shown alone. Title `Note`, `Warning` or `Error`, coloured by kind (see [Notices](#notices)). The text. One button `OK` with the hint `Accept: OK`; or, for a notice with a choice, `Cancel` or `Later` (focus) and the choice (for example `Set up`), with the hint `Accept: choose`; Back does nothing there. | [notice.ppm](../../crates/neptron-ui/tests/golden/screens/notice.ppm) (error), [notice-warning.ppm](../../crates/neptron-ui/tests/golden/screens/notice-warning.ppm) (warning), [notice-new-controller.ppm](../../crates/neptron-ui/tests/golden/screens/notice-new-controller.ppm) (choice) |

## Transitions

Buttons: the menus use the RetroPad. `nav.rs` maps D-pad to Up, Down, Left, Right, A to Accept, B to Back, X to Menu. Start and Select give no menu action: they are the hotkeys.

| From | To | Button or exact condition | Constant = value | What happens on the wire or on disk |
| --- | --- | --- | --- | --- |
| any list | same | Up, Down: one row. Left, Right: one page. Lists stop at their ends. | none | nothing |
| any menu | same | A held direction repeats | `REPEAT_DELAY_NS` = 400 ms, then `REPEAT_INTERVAL_NS` = 66 ms | nothing |
| Home | Game list | Accept on a system row, `Favourites` or `Recent games` | none | `LoadGames` asks for rows |
| Home, also with no games | Settings page | Accept on `Settings` | none | nothing: the UI shows the page |
| Settings page | Display, audio, Input, Library, Network or Machine panel | Accept on `Display`, `Audio`, `Input`, `Library`, `Network` or `Machine` | none | `LoadSettings` for `DISPLAY_PAGE`, `AUDIO_PAGE`, `INPUT_PAGE`, `LIBRARY_PAGE`, `NETWORK_PAGE` or `SYSTEM_PAGE` |
| Network panel | same | The panel comes on screen, then every second while it stays there | none | The app asks the reader thread for a read of `network.toml`; a changed status rebuilds the page. Accept, left, right and Menu do nothing. Nothing is read while the panel is closed |
| Settings page | Home or quick menu | Back | none | nothing |
| Game list | Home | Back | none | nothing |
| Game list | same | Scroll past the loaded rows | `WINDOW_ROWS` = 128, `PREFETCH_ROWS` = 32 | One `LoadGames` per frame, 128 rows centred on the visible rows, until the snapshot holds the visible rows plus 32 on each side |
| Game list | Game (next run) | Accept on a loaded game | `RELAUNCH_EXIT_CODE` = 75 | The run writes the relaunch file with the game and exits 75. The launcher starts the next run, which loads the core. See [the session](06-session.md). |
| Game list | same | Menu (X) on a game | none | `ToggleFavourite`. The app does nothing with it: favourites are not kept. |
| Display panel | Option list | Accept on a choice row (Video output, Screen type, Picture style, Refresh rate, Scanlines) | none | nothing until a choice |
| Display panel | Grid pattern | Accept on `Grid pattern` | none | nothing |
| Library panel | same | Accept on `Rescan games` (game list run only; disabled in a game with the reason `Not during a game`) | none | A full scan of `share/roms` starts on the scan thread. The row keeps its label and is disabled with the reason `Scanning...` until the scan ends. The lists stay usable with the old index. At the end, the index and the cache are replaced, a game list on show keeps its focused game (when it moved by at most `MOVED_GAME_MARGIN_ROWS` = 64 rows), and an Info notice says what changed. |
| Machine panel | Confirm question | Accept on `Restart` or `Shut down` (game list run with power control only) | none | nothing: the UI opens the dialog with the focus on `Cancel` |
| Confirm question | Machine panel | Accept on `Cancel` | none | nothing. The focus stays on the row |
| Confirm question | (process ends) | Right, then Accept on `Restart` or `Shut down` | `REBOOT_EXIT_CODE` = 80, `POWER_OFF_EXIT_CODE` = 81 | `Intent::Action` of the row. The box `Shutting down...` or `Restarting...` replaces the dialog, and the app presents that frame once in the mode on screen. Before the boot is good, and only when the guard does not hold the boot to be failed (`Confirmed`, `Safe(NothingConfirmed)`), the guard record gets back the failed boot of this start; in `Safe(NoValidMode)`, `Safe(FailedBoots)` and `Safe(Recovery)` the count stays (see [frontend boot](02-frontend-boot.md), "What counts as a failed boot"). The run ends as a quit: the writer thread writes the queued settings and the guard record, the threads are joined, no relaunch file is written, the display keeps the last validated mode (the launcher holds the descriptor). Exit 80 or 81. The launcher asks init for the reboot or the power-off: see [Power-on](01-power-on.md), "Shutdown" |
| Confirm question | Machine panel | The row goes away or is disabled | none | The dialog closes and sends nothing |
| Display panel | Settings page | Back | none | nothing |
| Display panel | same | Left, Right on a number row | step 5 for `Scanline strength` | `SetValue` at the global level (see the change flow) |
| Input panel | same | Accept on `Hold Start for menu`, then a pick in the option list | `Off`, `1 s` to `10 s` | `SetValue` at the global level (see the change flow) |
| Input panel | same | A pad comes, goes or moves while the panel is on screen | none | The app builds the page again from the roster of the input source |
| Input panel | Page of a controller | Accept on the row of a present pad | none | The page of that port (`pad_page(port)`) |
| Page of a controller | Kind of a controller | Accept on `Kind` | none | nothing until a choice. A choice stores the kind (`pads.toml`, `[[controller]]`) and changes no button |
| Page of a controller | Step of the mapping | Accept on `Map buttons` | none | The source captures the pad: it sends no event to the menus |
| Page of a controller | Change one button | Accept on the row of a button | none | as above |
| Step, Change | Trial, Swap, Layout not complete, or the page | The last step has its input, and the pad is neutral | `MAP_SKIP_HOLD_NS` = 2 s skips a step, `MAP_SKIP_REST_HOLD_NS` = 5 s the rest | A change of L, R, Y, L2, R2, L3, R3, Start, Select or the right stick is stored at once, except the first change of a pad with a known map. Every other map goes on trial: the pad reads it, nothing is written |
| Trial | Page of a controller | Accept on `Keep` | none | The map goes to `config/input/pads.toml` on the writer thread |
| Trial | Page of a controller | Back, Accept on `Cancel`, no input, or the pad goes away | `MAP_REVIEW_TIMEOUT_NS` = 15 s with no input, `MAP_TRIAL_TOTAL_NS` = 300 s in all | The old map reads the pad again. Nothing is written |
| Trial | Step or Change | Accept on `Redo` | none | The old map comes back, and the same task starts again |
| Kind, Step, Change, Swap, Layout not complete | Page of a controller | Cancel, Back (in a step from a keyboard or another pad), or the pad goes away | `MAP_IDLE_TIMEOUT_NS` = 15 s with no input, `MAP_TOTAL_TIMEOUT_NS` = 300 s in all; the questions 15 s; the kind picker has no limit | nothing changes. A pad that goes away gives a notice |
| Notice `New controller` | Kind of a controller | Accept on `Set up` | none | The answer is stored, with no kind (`Later` too). A choice of the kind stores it and goes on to the first step |
| any settings page | same | Menu (X) on a row whose value comes from the page level | none | `ResetValue` at that level: the row inherits again |
| Option list | page under it | Accept on an enabled option | none | `SetValue` with that option, only when it is not the option in use and the row allows the page level. Then the list closes. |
| Option list | same | Accept on a dim option | none | nothing |
| Option list | page under it | Back | none | nothing |
| Grid pattern | page under it | Accept or Back | none | nothing. Other buttons do nothing, so the pad can be touched while the monitor is adjusted. |
| Game | Quick menu | Select and Start held together on one port for 0.5 s | `QUICK_MENU_COMBO` = Select, Start; `QUICK_MENU_HOLD_NS` = 0.5 s | The session pauses the core, mutes the audio and flushes save RAM. The app sends `Menu` to the UI the next frame. |
| Game | Quick menu | Start held alone on one port | `input.menu_hold_start_seconds`, default 0 (off), max `MENU_HOLD_START_MAX_SECONDS` = 10 s | as above |
| Quick menu | Picture page | Accept on `Picture` | none | `LoadSettings` for `VIDEO_PAGE` |
| Quick menu | Settings page | Accept on `Settings` | none | nothing: the UI shows the page |
| Quick menu | same | Left, Right on `Volume` | step 5 | `SetValue` at the game level |
| Quick menu | Controls page | Accept on `Controls` | none | `LoadSettings` for `CONTROLS_PAGE` |
| Controls page | Layout choice | Accept on `Layout` | none | nothing until a choice. A choice is `SetValue` at the game level, and the game has the new buttons from its next frame |
| Controls page | Test of a controller | Accept on `Test controller` | none | The core stays paused |
| Controls page | Change of a button | Accept on an action | none | nothing until a press. The controller of player 1 sends no UI action |
| Change of a button | Controls page | A press of a button that does nothing, or whose action the game does not name; a hold (no button); Back of a keyboard or another controller; no input | none | A press or a hold writes the game file, and the game has the button from its next frame. The other ways change nothing |
| Change of a button | Question of the swap | A press of a button that does another action | none | nothing |
| Question of the swap | Controls page | `Cancel`, `Swap`, or no answer for 15 s | none | `Swap` writes both actions to the game file |
| Controls page | Question of a reset | Accept on `Reset this game`, the reset of the system or `Reset all games` | none | `Reset` removes the buttons of that level from its file |
| Picture page | Option list | Accept on `Picture style`, `Refresh rate` or `Scanlines` | none | nothing until a choice |
| Picture page | Quick menu | Back | none | The quick menu forgets a noted change that the app took back |
| Quick menu | Game | Accept on `Resume`, or Back, no change noted | none | `Resume`: the core runs from the next frame. Buttons held now reach the core only after their release. A modeset that failed on the device is tried again. |
| Quick menu | Keep prompt | Resume, Back or `Quit game` after a change at the game level in this visit | `MAX_CHANGES` = 16 noted changes | nothing yet |
| Keep prompt | Game or quitting | Accept on `This game` | none | nothing more: the changes are at the game level already |
| Keep prompt | Game or quitting | Accept on `System` or `All games` | none | For each noted change whose row allows that level: `SetValue` at that level, then `ResetValue` at the game level. `All games` moves a layout to the system level |
| Quick menu | quitting | `Quit game` with no change, or after the keep prompt | none | `QuitGame`: the session ends, save RAM is written, the run exits 75 and the next run starts on Home. While it waits, the quick menu takes only Back. |
| any | Confirm dialog | The guard opens a prompt (a display change) | `CONFIRM_WINDOW_NS` = 15 s | The new mode is on the wire. Every held key is ignored until its release (`hold_back`). |
| Confirm dialog | screen under it | Accept with the focus on `Revert`, or Back | none | `RevertMode`: the guard declines, the old mode goes back on the wire, a Note notice |
| Confirm dialog | screen under it | Right, then Accept on `Keep` | none: a fresh press moves the focus at once | `KeepMode`: the guard confirms, the waiting settings go to their files, the guard record is saved |
| Confirm dialog | screen under it | No answer before the deadline | `CONFIRM_WINDOW_NS` = 15 s | The guard reverts (`Timeout`), a Note notice |
| Notice | screen under it | Accept or Back (with a choice: Accept on `Cancel`) | `NOTICES_MAX` = 8 notices kept, the oldest goes | `DismissNotice` removes it from the snapshot. The next notice shows. |
| Notice with a choice | depends on the notice | Right, then Accept on the choice | none | `AcceptNotice` |
| menus, paused game | Screensaver | No input for `display.screensaver_minutes`, screensaver on, no confirm dialog open, and no mapping of a controller with a time limit | default 5 min | The wake input is consumed; the screen under it shows again with the same focus |
| any | safe mode | Select and Start held together on one port | `BLIND_RECOVERY_HOLD_NS` = 5 s | The guard puts the safe default on the wire. A Warning notice. Also a short tone, in the game list and in a game (`CUE_MS` = 200 ms at `CUE_HZ` = 880 Hz). See [the guard](03-guard.md). |

## The rows of each screen

A settings row shows: the label on the left, the value in the middle (with `<` and `>` around it on a focused number row), the source (`Default`, `All` for the global level, `System` or `Game`), and at the right edge an arrow when Accept opens something. The source is dim for `Default` and in the accent colour for the others. A long choice shows its short form in the row (`HDMI/DP 1`) and its full label in the option list (`HDMI/DP 1 (HDA Intel PCH)`). Each settings row has a help line that says what the row does, for example `How dark the scanlines are.` (`apps/neptron/src/row_help.rs`). A page with a help line shows the help line of the focused row in a box under the rows. A row with a help of its own, such as a BIOS file or a save slot, keeps it.

One rule for the rows of every list (`docs/spec/ui-navigation.md`): a row that opens a page, an option list or the grid pattern has the arrow; a row that changes in place keeps `< value >`; an action row (`Resume`, `Quit game`) has neither. The footer hint follows the focused row: `Accept: open`, `Accept: change` (a switch), `Left/Right: change` (a number), `Accept: choose` (an action), none for a disabled row.

A choice row never changes in place on these pages: Left and Right do nothing, Accept opens its option list. A number row steps with Left and Right. Accept on an action row runs it. Menu (X) on a row resets the value at the page level when the value comes from that level.

The title band shows a breadcrumb: `Settings > Audio > Audio output`, or `<game> > Picture` in a game. A path too long for the band keeps its last two parts after `... > `, then cuts the second last part at its end with `...`, then keeps only the last part, cut the same way.

### Display panel rows (`DISPLAY_PAGE`, written at the global level)

| Row | Values | What it does |
| --- | --- | --- |
| `Video output` | `Auto` (`auto` in the file; while it is chosen, its detail is the connector in use, as in the info box), then the connectors the run found, then the value in the file when the run did not find it | A run that opens a connector of its own (the launcher gives it, `docs/spec/video-output.md`): a pick asks a confirm, writes `[video]` in `neptron.toml`, and restarts NEPTRON or the machine; an option that cannot apply is dim with its reason. Any other run shows the row read-only: the option list opens, but a choice sends nothing (`Scopes::NONE`), and the app also refuses `display.output`. |
| `Screen type` | `Auto` (`auto`), `Flat panel` (`flat`, only when a panel was detected), the presets, then the value in the file when it is not among them. A generic preset shows its name, for example `Generic 15 kHz` (`generic_15`), `Arcade 15/25/31 kHz` (`arcade_15_25_31`, short form `Arc 15/25/31` in the row) or `PC 31 kHz` (`pc_31_120`). A model preset shows its id, for example `d9200`. The file keeps the id. | The detail of `Auto` names what it drives: the EDID name and native mode, for example `NPT FHD 24  1920x1080 60 Hz`, `<name>  EDID ranges`, or `No signal: set a Screen type` on a physical output with no EDID (`NO_SCREEN_TYPE_TEXT`). `Flat panel` shows the same for the panel profile. A change opens the confirm dialog. Disabled with `Not used on a TV` on a TV. |
| `TV standard` | `Auto` (`auto`, detail `NTSC (60 Hz)`), `NTSC (60 Hz)`, `NTSC-J (60 Hz)`, `NTSC 4.43 (60 Hz)`, `PAL 60 (60 Hz)`, `PAL-M (60 Hz)`, `PAL (50 Hz)`, `PAL-N (50 Hz)`, `SECAM (50 Hz)`, `Mono (60 Hz)`, `Mono (50 Hz)`; the row shows the short form with no rate, for example `PAL 60` | Only on a TV. A standard the output does not offer is dim with `Not offered by this video output`. A change opens the confirm dialog. |
| `60 Hz games` | `60 Hz`, `50 Hz`, each with a help line | Only on a TV, and enabled only with `PAL`; otherwise dim with `Only with PAL`. Applies at the next start of a game. |
| `Orientation` | `Yoko (0)`, `Tate left (90)`, `Yoko flipped (180)`, `Tate right (270)`; the row shows the short form, for example `Yoko 0` | How the screen stands. A change turns the menus and the games at once and is stored. Disabled in a game. |
| `Picture shape` | `Console shape` (`aspect`), `Whole steps` (`integer`), `Full width` (`fill`), each with a help line | Only on a TV. A change opens the confirm dialog. |
| `Picture style` | Auto, Sharp lines, Game speed, Fit, Native, 2x, 3x, 4x | Each option has a help line with its compromises. The page writes for every game, so it judges each option for the running game and the reference sources (`REFERENCE_SOURCES`) and shows no rate: an option no game can have is dim with the reason, for example `Not possible with this screen and video output`; an option that some games cannot have shows the tag `Not all games`, and the notice after the pick says why; an option that needs the refresh rate at Auto shows the tag `Rate to Auto too`. The options show `...` while the frame makes their answers; after a pick the declined options keep their reasons, and the offered options show `...` in place of their rates or tags and take no pick until the new answers are there. |
| `Refresh rate` | Auto, Double rate, 50 Hz, 60 Hz | The same rules. Disabled with `Not used on a flat panel` on a panel and `Not used on a TV` on a TV. |
| `Scanlines` | `Auto`, `Off`, `On` | Written at once, applied live. |
| `Scanline strength` | 0 to 100 `%`, step 5, default 75 | Written at once, applied live. |
| `Flicker filter` | `Off`, `On`, each with a help line | Blends lines on an interlaced picture. |
| `Screensaver` | `On`, `Off`, default On | Written at once, applied live. See `docs/spec/screensaver.md`. |
| `Screensaver after` | `1 minute`, `5 minutes`, `10 minutes`, `30 minutes`, default 5 | Written at once, applied live. |
| `Grid pattern` | page | Opens the grid pattern. |
| `Picture position` | page | Moves the picture on this screen type. Disabled with `Not used on a flat panel` on a panel. |
| `Keep this picture` | action | Only in safe mode. Ends safe mode with the picture on screen. See [the guard](03-guard.md). |
| `Try my settings again` | action | Only in safe mode after failed boots (`Safe(FailedBoots)`). Ends safe mode and applies the settings again. |

Info box: `Video output` is the connector name (`none` with no display). `Mode` is the mode the driver read back, for example `640x480p 59.94 Hz`, or on a TV the standard and the lines, `NTSC 240p 60.05 Hz`, with ` (safe mode)` after it while the guard is in safe mode. It is empty before the first read back. `Screen` is the screen type that the guard gave the engine, by the name of the option list. A monitor of its EDID (`auto` with an EDID, or `flat`) shows the monitor name of the EDID (`DisplayInfo::monitor`), or its profile id when the EDID has no name, for example `NPT FHD 24`. `not set` shows only before the app gives a monitor.

The display panel judges the picture options for every game (the running game and the reference sources) and shows no rate detail. The quick menu shows the line rate and the field rate of the mode that each option gives the running game.

### Input panel rows (`INPUT_PAGE`, written at the global level)

| Row | Values | What it does |
| --- | --- | --- |
| `Player 1` to `Player 4`, `Extra controller`, `Keyboard` | text | A present pad opens its page. Otherwise information only. |
| `Hold Start for menu` | `Off`, `1 s` to `10 s` (the file keeps 0 to 10), default `Off` | Written at once, applied live. `Off` (0) turns the Start hold off. |

### Quick menu rows (`QUICK_MENU_PAGE`, written at the game level)

| Row | What it does |
| --- | --- |
| `Resume` | Leaves the menu (through the keep prompt when a change was made). |
| `Volume` | The volume of the game. Left and Right step 5. Written at once. |
| `Controls` | Opens the controls of the game: the layout of the buttons, the test of the controller, and the button of each action. |
| `Controller type` | The controller of the console that this game sees: the pad of the core (for example `DualShock`) or `Digital`. From the next start. Disabled with `Not for this system` when the core names no analog pad. |
| `Game options` | Opens the options of the emulator for this game. |
| `Picture` | Opens the picture page of the game. |
| `Picture position` | Opens the picture position for this game or this system. |
| `Disc` | Only for a game whose core holds two discs or more. Opens the disc list. |
| `Save state`, `Load state`, `Undo load` | Save and load moments of the game (`docs/spec/save-states.md`). |
| `Continue next time` | A switch. On, `Quit game` keeps the place of the game, and the next start continues from it. |
| `Settings` | Opens the Settings page. Its panels write the global level, not the game level, and the keep prompt does not see them. |
| `Quit game` | Ends the game (through the keep prompt when a change was made). |

### Picture page rows (`VIDEO_PAGE`, written at the game level)

| Row | What it does |
| --- | --- |
| `Game rotation` | `Auto`, `No turn`, `Turn left`, `Upside down`, `Turn right`. Turns this game picture when it shows on its side. Applies at once and is stored. |
| `Picture shape` | Only on a TV, at the game level. A change opens the confirm dialog. |
| `Picture style`, `Refresh rate` | As on the display panel, at the game level, judged for the running game: an option the game cannot have is dim with the reason. |
| `Scanlines` | At the game level. Written at once. |
| `Scanline strength` | At the game level. Written at once. |
| `Flicker filter` | At the game level. Written at once. |

### The video block

The video block shows on the Picture page of the quick menu, and in the display panel while a game runs and the driver has read a mode back. It has five lines of fixed layout: the heading `Video`, the `Game` line, the `Mode` line and two lines for the result. A result longer than two lines ends with an ellipsis. A block needs room for at least `MIN_PAGE_ROWS` = 2 rows under it, else it is not shown. A page under the block shows no help box, so its rows keep the room. A page with no room for one row above its help box shows no help box either. The text comes from `write_video_status`; the UI draws it as it is.

| Line | Content | Example |
| --- | --- | --- |
| `Game` | What the core asks for: size padded to `STATUS_COLUMN_CHARS` = 10 characters, 10 spaces, field rate with 3 decimals | `256x224             60.099 Hz` |
| `Mode` | The read back mode: size with `p` or `i`, line rate, field rate, two spaces, the rung: `native`, `Nx`, `fit` or `panel`. On a TV: the standard, the lines with `p` or `i`, the line rate and the field rate, with no rung | `768x448p  30.05 kHz 60.099 Hz  2x`, `NTSC 240p 15.73 kHz 60.054 Hz` |
| result | The result words, joined with `, `, in this order | `exact`, `[!] cropped 2 lines, speed (60.099 to 59.940 Hz)` |

| Result word | When it shows |
| --- | --- |
| `exact` | Not fitted, not sharp, no crop, no padding and the speed did not change |
| `sharp` | Flat panel only: the filter is not nearest, or one axis has no whole scale. Never an alert. |
| `double refresh` | The mode shows each game frame two or more times (`repeat >= 2`) |
| `cropped N lines` | The overscan crop removes N lines in total (2 x the lines per edge) |
| `small picture N%` | Padding: the game lines fill N percent of the picture lines, rounded |
| `filtered` | CRT only: the winner is the fitted rung (`Rung::Fitted`). Alert. |
| `speed (X to Y Hz)` | The shown rate (field rate divided by the repeat) differs from the game rate by `REFRESH_MATCH_MHZ` = 5 mHz or more on a CRT, or by more than 5000 ppm on a flat panel (`PANEL_SPEED_SILENT_PPM`) or 10000 ppm on a TV (`TV_SPEED_SILENT_PPM`). X is the game rate, Y the shown rate, 3 decimals. Alert above 10000 ppm (`SPEED_ALERT_MIN_PPM`). |
| `[!] ` | The start of the result when it is an alert (`filtered` or `speed`). The result is then drawn in the warning colour. |

When the picture of a game is not exact, the app also adds one Warning notice, at the first picture and after a change of the picture mode or the refresh choice: one sentence per reason, or `Picture: <result>.` for a fit or a crop with no reason of its own (`docs/spec/video-policy-cases.md`, section 8.9). It shows when the player opens the quick menu (see Notices).

### Notices

| Kind | Title | Title bar colour (default palette) | Examples from the code |
| --- | --- | --- | --- |
| Info | `Note` | accent `#50C8F0` | After a scan: `3 games added, 1 removed.`, `1 game changed.`, `No games added or removed.` (a rescan only). `Display change undone: not kept in time.`, `Display change undone.`, `Display change undone: no picture.`, `Display change undone: the clock went back.` A superseded change, and a revert to the configuration on screen, show none. |
| Warning | `Warning` | warning `#FF8020` | `Safe mode: the last starts gave no picture. Keep a picture in Settings, Display to leave it.`, `Safe mode: the picture was reset. Keep a picture in Settings, Display to leave it.` (at a start: once per power cycle), `Safe mode: the display settings gave no picture.`, `Safe mode: no display setting was kept.`, the picture notice (`Picture: <result>.` or the sentences of spec section 8.9), `The game scan failed: <error>.` (the list keeps its games), `The game scan did not start: <error>.`, settings file issues and backend issues from the boot |
| Error | `Error` | error `#FF6060` | `The setting was not changed: <error>.`, `The display setting does not map to a picture.`, a failed write of the writer thread (for example `cannot write the guard record: <error>`), and the notice of the relaunch file: `The game stopped: <error>.`, `The game was not saved: <error>.`, or why a game did not start |

Notices show oldest first, one at a time. Only Accept or Back dismisses one, so a notice cannot be passed over by accident. A notice with a choice ignores Back: Accept on `Cancel` dismisses it, and Accept on the choice sends the choice and removes it too. A notice never shows over a game shown alone: it waits for the quick menu, where it takes the buttons first. The notices of a run live in memory only. A notice from a game run that the player did not see is lost when the run ends, except the one that the run writes into the relaunch file.

### Settings levels and when a setting reaches the disk

| Level | File | Written from |
| --- | --- | --- |
| global | `global.toml` | The Settings panels, the keep prompt (`All games`), the revert of a boot prompt |
| system | `systems/<system>.toml` | The keep prompt (`System`), only in a game run |
| game | `games/<system>/<game>.toml` | The quick menu, its Picture page and their option lists, and the Controls page, only in a game run |

A value resolves game, then system, then global, then the built-in default. The source column shows where it comes from. For the folders see [on disk](08-on-disk.md).

| Setting | When it reaches its file |
| --- | --- |
| `Scanlines`, `Scanline strength`, `Screensaver`, `Screensaver after`, `Hold Start for menu`, `Volume`, `Audio output` (safety none) | At once, on the writer thread. Applied live. |
| `Picture style`, `Refresh rate`, `Picture shape` (safety validated), `Screen type`, `TV standard` (confirm or revert) | Only on `Confirmed` (Keep). Taken back in memory on a revert or safe mode. Written at once, with no dialog, when the new display configuration equals the active one and no prompt is open. |
| The button of an action (`[controls.letters]`) | At once, in the file of the game. The answer of the keep prompt moves it to the file of the system or to `global.toml`: the wider file first. When a write fails, the button stays in the file of the game, and the menu shows the buttons that the files hold. |
| `Video output` | In `[video]` of `neptron.toml`, after the confirm of the pick, before the restart. Never in `global.toml` from the menu. |

All writes go to the writer thread (`outbox.rs`): temp file, fsync, rename. A failed write comes back as an Error notice.

## What can go wrong

| Case | What the user sees | Way out |
| --- | --- | --- |
| A display change that the player cannot see | The confirm dialog over a dark or wrong picture, counting down from 15 s after the change settles. | Press nothing, or press Accept or Back: the old picture comes back. Only Right then Accept keeps. |
| A held direction when the dialog opens | The focus stays on `Revert`. | Release the key. Held keys are ignored until their release (`Navigator::hold_back`); then a fresh Right moves the focus at once. |
| Keep refused by the guard (no valid picture now, or no frame of the change shown yet) | The dialog says `One moment.` for one frame, then shows the count again with the focus on `Keep`. | Press Accept again when the picture is on screen. The app logs `keep refused: <reason>`. With no accepted keep the change goes back at the deadline with `Display change undone: not kept in time.` |
| No answer in time | At 0 s only `Revert` shows; then `Display change undone: not kept in time.` | Make the change again and keep it. |
| A picture mode or refresh rate the display cannot give | The option is dim, with the reason in the row (or `Not available` when the reason is longer than half the row) and `Not available. {reason}.` under the list. Accept does nothing. The control protocol refuses the value with the same reason. | Choose another option, or change the monitor profile. |
| A game the monitor cannot show exactly | The video block result is `[!] filtered` or `[!] speed (X to Y Hz)` in the warning colour, or `cropped N lines` or `small picture N%`. A Warning notice waits for the quick menu. | Try another picture mode or refresh rate in the quick menu. See [the policy](05-policy.md). |
| A change on the in-game display panel (`Settings > Display`) has no visible effect | The row changes to `All`, no confirm dialog. | The game or its system has its own value, which wins over global. Change it on the Picture page of the quick menu, or reset the game row with Menu (X). |
| Output must change on a run with no connector of its own | The `Video output` option list does not apply a choice. | Edit `display.output` in `global.toml`. A new connector at the next start opens the boot prompt. |
| A two-button pad | Reset to inherited and favourites need the Menu button (X). | Use a pad with X, or edit the settings file. |
| Favourites and Recent games | Both lists are always empty: `No favourites yet.`, `No games played yet.` | None. |
| A settings write fails (read-only or full state partition) | An Error notice with the reason. The value stays in memory for this run. | Fix the storage. See [on disk](08-on-disk.md). |
| A game stops (core error, display stall) | The next run starts on Home with an Error notice `The game stopped: <error>.` | Dismiss it with Accept. |
| After `Quit game` the game does not stop | The quick menu takes only Back. | Back gives the quick menu back. |
| After the end of a game | The run starts on Home, not on the game list of the system. | Navigate again. |

## Source

- [crates/neptron-ui/src/screens/router.rs](../../crates/neptron-ui/src/screens/router.rs): `Screens::update`, `Screens::shows_ui`, `follow`, `handle`, `open`, `draw`, `MAX_DEPTH`.
- [crates/neptron-ui/src/screens.rs](../../crates/neptron-ui/src/screens.rs): `DISPLAY_PAGE`, `QUICK_MENU_PAGE`, `AUDIO_PAGE`, `GRID_PAGE`, `SETTINGS_PAGE`, `VIDEO_PAGE`, `LIBRARY_PAGE`, `SETTINGS_PANELS`, `RESUME`, `QUIT_GAME`, `RESERVED_ID_MIN`.
- [crates/neptron-ui/src/screens/settings.rs](../../crates/neptron-ui/src/screens/settings.rs): `SettingsMenu::handle`, `SettingsMenu::draw`.
- [crates/neptron-ui/src/screens/panel.rs](../../crates/neptron-ui/src/screens/panel.rs): `PagePanel`, the generic page screen, and `screen_id`.
- [crates/neptron-ui/src/screens/pad_mapping.rs](../../crates/neptron-ui/src/screens/pad_mapping.rs) and its folder: the mapping of a controller.
- [apps/neptron/src/shell/mapping.rs](../../apps/neptron/src/shell/mapping.rs): the flow of a mapping, its times and what it stores.
- [crates/neptron-ui/src/screensaver.rs](../../crates/neptron-ui/src/screensaver.rs): `SCREENSAVER_SCREEN`.
- [crates/neptron-ui/src/screens/breadcrumb.rs](../../crates/neptron-ui/src/screens/breadcrumb.rs): `fit`, `SEPARATOR`.
- [crates/neptron-ui/src/screens/home.rs](../../crates/neptron-ui/src/screens/home.rs): `Home::handle`, `Home::draw`, `NO_GAMES`.
- [crates/neptron-ui/src/screens/game_list.rs](../../crates/neptron-ui/src/screens/game_list.rs): `GameList::handle`, `GameList::request`, `GameList::draw`, `empty_text`, `WINDOW_ROWS`, `PREFETCH_ROWS`.
- [crates/neptron-ui/src/screens/display.rs](../../crates/neptron-ui/src/screens/display.rs): `DisplayPanel::handle`, `DisplayPanel::sync`, `DisplayPanel::draw`.
- [crates/neptron-ui/src/screens/options.rs](../../crates/neptron-ui/src/screens/options.rs): `Options::handle`, `Options::draw`.
- [crates/neptron-ui/src/screens/quick_menu.rs](../../crates/neptron-ui/src/screens/quick_menu.rs): `QuickMenu::handle`, `record`, `forget_taken_back`, `ask`, `leave`, `keep_at`, `KEEP_BUTTONS`, `MAX_CHANGES`.
- [crates/neptron-ui/src/screens/overlays.rs](../../crates/neptron-ui/src/screens/overlays.rs): `Confirm::follow`, `Confirm::handle`, `Confirm::draw`, `Notices::current`, `Notices::handle`, `Notices::draw`.
- [crates/neptron-ui/src/screens/video.rs](../../crates/neptron-ui/src/screens/video.rs): `status`, `fits`, `draw`, `result`, `MIN_PAGE_ROWS`.
- [crates/neptron-ui/src/screens/pattern.rs](../../crates/neptron-ui/src/screens/pattern.rs): `handle`, `draw`, `GRID_PITCH_PX`.
- [crates/neptron-ui/src/widgets/settings_list.rs](../../crates/neptron-ui/src/widgets/settings_list.rs): `SettingsList::handle`, `SettingsList::kind`, `SettingsList::hint`, `intent_for`, `next_value`, `next_choice`, `source_label`.
- [crates/neptron-ui/src/widgets/list.rs](../../crates/neptron-ui/src/widgets/list.rs): `List::handle`.
- [crates/neptron-ui/src/screens/scenes.rs](../../crates/neptron-ui/src/screens/scenes.rs): the scenes of the golden pictures.
- [crates/neptron-video/src/status.rs](../../crates/neptron-video/src/status.rs): `write_video_status`, `write_result`, `write_rung`, `ALERT_MARK`, `STATUS_COLUMN_CHARS`.
- [apps/neptron/src/pages.rs](../../apps/neptron/src/pages.rs): `display_page`, `safe_mode_rows`, `audio_page`, `input_page`, `quick_menu_page`, `video_page`, `system_page`, `row`, `names_of`, `short_label`, `DISPLAY_KEYS`, `QUICK_MENU_KEYS`, `VIDEO_KEYS`.
- [apps/neptron/src/nav.rs](../../apps/neptron/src/nav.rs): `action_of`, `Navigator::update`, `Navigator::hold_back`, `REPEAT_DELAY_NS`, `REPEAT_INTERVAL_NS`.
- [crates/neptron-ui/src/screens/page.rs](../../crates/neptron-ui/src/screens/page.rs): `Page::handle`, `Page::answer`, `asked_row`, the confirm question of an action row.
- [apps/neptron/src/power.rs](../../apps/neptron/src/power.rs): `REBOOT_EXIT_CODE`, `POWER_OFF_EXIT_CODE`, `POWER_ENV`, `control_from`, `exit_code`.
- [apps/neptron/src/shell/intents.rs](../../apps/neptron/src/shell/intents.rs): `intent`, `launch`, `end_for`, `end_game`, `keep`, `change_setting`, `propose`, `apply_live`.
- [apps/neptron/src/shell/view.rs](../../apps/neptron/src/shell/view.rs): `refresh_view`, `refresh_mode`, `refresh_profile`, `load_page`, `style_options`, `notice`, `CONFIRM_TEXT`, `NOTICES_MAX`.
- [apps/neptron/src/shell/guard_events.rs](../../apps/neptron/src/shell/guard_events.rs): `on_guard`, `recover`, `reverted_text`, `safe_text`, `write_setting`.
- [apps/neptron/src/shell/frame.rs](../../apps/neptron/src/shell/frame.rs): `list_frame`, `game_frame`, `update_ui`, `notice_picture`.
- [crates/neptron-input/src/hotkeys.rs](../../crates/neptron-input/src/hotkeys.rs): `Hotkeys::update`, `QUICK_MENU_COMBO`, `BLIND_RECOVERY_HOLD_NS`.
- [crates/neptron-settings/src/builtin.rs](../../crates/neptron-settings/src/builtin.rs): the settings with their labels, choices, levels and safety.
