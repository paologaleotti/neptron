# Clear names in the settings

Status: decided by the owner (T124). The owner took the recommendation of each question: 1 A, 2 A, 3 B, 4 A, 5 A, 6 A, 7 A, 8 A.

This spec gives the names that the player reads in the settings: the row labels, the values, the help lines, and the reasons and notices that name a row. Setting keys and the values in the files do not change. Formats on disk and on the wire are append-only, so only the texts on the screen change. The control protocol uses the row label as the row id, so a renamed row has a new id there.

## Width limits (landscape canvas, 320x240, font 6 px a character)

| Part | Limit | Source |
| --- | --- | --- |
| Label of a settings row on one line | 17 characters after the icon of the row (2 characters). A longer label wraps on to a second line; the value stays on the first line. Portrait always stacks. | `metrics.rs` (`LABEL_CHARS_MIN` = 17), `settings_list.rs` (`FIXED_CHARS` = 27: the icon and `COLUMNS_CHARS` = 25) |
| Value of a row | 14 characters (`VALUE_CHARS`). A longer option needs a short form (`ChoiceOption::with_short`). | `settings_list.rs` |
| Source column | 7 characters (`SOURCE_CHARS`). | `settings_list.rs`, `metrics.rs` |
| Name of a fact in the info box of the Display panel | 13 characters, the space included (`FIELD_NAME_CHARS`). | `chrome.rs` |
| Help box of a page | 2 lines. 276 px (46 characters) a line in landscape, 204 px (34 characters) in portrait. Every help line fits through the real wrap (`text::wrap`) in both forms. | `page.rs` (`HELP_LINES`), `screens/row_help.rs` |
| Keep dialog buttons | 200 px of room in landscape, 192 px in portrait. | `screens.rs` |

## Glossary (one term for one thing)

| Term | Meaning in NEPTRON | Replaces on the screen |
| --- | --- | --- |
| Screen | The device the player looks at: a CRT monitor, a TV or a flat panel. | "monitor", "display" (for the device) |
| Screen type | The limits of the screen that NEPTRON uses to make a picture (the profile: EDID, a preset). | "Monitor profile" |
| CRT, TV, flat panel | The three kinds of screen. "TV" is a TV on the composite output, with a TV standard. | "panel" alone |
| Video output | The connector of the machine that sends the picture: `HDMI-A-1`, `VGA-1`, `Composite-1`. Connector names stay as they are. | "Output", "output" alone |
| Audio output | The device that plays the sound. | "sound output" |
| Picture | The game as it shows on the screen. | |
| Picture style | How the game picture is sized and timed. | "Picture mode" |
| Mode | Only the video mode that the screen gets, in the info box and the video block. Never a menu choice. | |
| Refresh rate | How many pictures a second the screen gets. | |
| Orientation | How the screen stands: Yoko or Tate, in degrees. | |
| Rotation | The turn that NEPTRON gives the game picture. | "Game orientation" |
| Whole steps | A size that is a whole multiple of the game picture. | `integer` |
| Auto | NEPTRON chooses. Always written `Auto`. The detail of the option says what Auto gives now. | `auto`, `Automatic` |
| Controller | The device in the hands of the player. | "pad" on the screen |
| Controller type | Which controller of the console the game sees: analog or digital. | "Controller" for `input.pad_type` |
| Controls | The page of a game for its buttons: the layout, the test of the controller and the button of each action. | |
| Layout | Which button of the controller does what in the games of a system. `None` leaves the buttons as they are. | |
| System | A console or an arcade family: a folder under `roms`. | |
| Machine | The NEPTRON computer itself. | |
| All games, This system, This game | The three levels a value can belong to. | "global" |
| Restart | The machine stops and starts again. | "Reboot" |

## Names and help lines

Each settings row has a help line in the help box under the rows of its page. A page under the video block (the Display panel and the Picture page of the quick menu, in a game) shows no help box, so its rows keep the room. A page with no room for one row above the help box shows no help box either. The texts are in `crates/neptron-ui/src/screens/row_help.rs`, one source for the app and the scenes. The app gives each row its line from the table `HELPS` in `apps/neptron/src/row_help.rs`, by setting key or by label. A row that has its own help keeps it. These rows have no help line: `None yet` (the placeholder of an empty Systems panel), `Internal resolution` (each option has its own help), and `Controls` and `Layout` (the drawing shows what a layout does). The rows of the options of a core use the texts of the core file.

### Settings page

| Row | Help line |
| --- | --- |
| Display | Opens the screen and picture settings for all games. |
| Audio | Opens the sound settings. |
| Input | Opens the controllers. |
| Systems | Opens one page per console. |
| Library | Opens the game scan. |
| Network | Opens the address, the name and the share. |
| Machine | Opens BIOS files, restart, shut down. |

### Display panel

| Row before | Row now | Values now | Help line |
| --- | --- | --- | --- |
| Output | **Video output** | `Auto`, then the connectors. While `Auto` is chosen, its detail is the connector in use. On a Raspberry Pi, then one entry for each GPIO board and monitor answer, such as `VGA666 15-31 kHz (untested)`, short `VGA666 15-31k` (rgb-boards.md). | The connector that sends the picture. |
| (new) | **Interlace** | `On`, `Off`. Only while a GPIO board is the video output on a Pi 3 or 4. Help of `On`: "A game with 480 or 576 lines gets an interlaced mode." Help of `Off`: "No interlace: every game gets a progressive mode." | Lets a game with 480 or 576 lines use interlace. |
| Monitor profile | **Screen type** | `Auto` (detail: EDID name and mode), `Flat panel`, then the presets (see below) | What screen is connected. NEPTRON sends only modes it can show. |
| TV standard | same | `Auto` (detail `NTSC (60 Hz)`), the standards unchanged | The colour and line system of the TV. |
| 60 Hz games on a PAL TV | **60 Hz games** | `60 Hz`, `50 Hz` | What a 60 Hz game gets on a PAL TV. |
| Screen orientation | **Orientation** | `Yoko (0)`, `Tate left (90)`, `Yoko flipped (180)`, `Tate right (270)`; short `Yoko flip 180` | How the screen stands. The menus and the games turn with it. |
| TV picture width | **Picture shape** | `Console shape`, `Whole steps`, `Full width`, each with a help line | How wide the game is on a TV. |
| Picture mode | **Picture style** | `Auto`, `Sharp lines`, `Game speed`, `Fit`, `Native`, `2x`, `3x`, `4x` | How the game is sized: exact lines, game speed or full screen. |
| Refresh rate | same | same | How many pictures a second the screen gets. |
| Scanlines | same | same | Dark lines between the game lines. |
| Scanline strength | same | same | How dark the scanlines are. |
| Flicker filter | same | same | Blends lines on an interlaced picture. |
| Screensaver | same | same | A dark moving picture after a time with no input. |
| Screensaver time | **Screensaver after** | same | The time with no input before the screensaver starts. |
| Grid pattern | same | page | Shows a test grid. |
| Picture position | same | page; title `Picture position: this screen` | Moves the picture on this screen type. |
| Keep this picture | same | action, safe mode only | Ends safe mode with this picture. |
| Try my settings again | same | action, safe mode after failed boots | Ends safe mode and applies the settings again. |

The info box has `Video output`, `Mode` and `Screen` (before: `Output`, `Mode`, `Monitor`). The name column is 13 characters wide. `Screen` shows the name of the screen type in use, also for a generic preset that is not in the list of the row.

The Picture shape options and their help lines:

| Value in the file | Option | Help line |
| --- | --- | --- |
| `aspect` | Console shape | The width of the console on a TV, as the game was made to look. |
| `integer` | Whole steps | Each pixel has the same width. The picture can be narrower. |
| `fill` | Full width | The full 4:3 width. The edges can be outside the picture of the TV. |

The names of the 12 generic screen types. The 13 model presets (`m2929`, `d9800`, `d9400`, `d9200`, `k7000`, `k7131`, `m3129`, `h9110`, `polo`, `pstar`, `ms2930`, `ms929`, `r666b`) keep their id.

| Id | Name | Short form in the row |
| --- | --- | --- |
| `pal` | 15 kHz PAL | |
| `ntsc` | 15 kHz NTSC | |
| `generic_15` | Generic 15 kHz | |
| `arcade_15` | Arcade 15 kHz | |
| `arcade_15ex` | Arcade 15 kHz ext | Arcade 15 ext |
| `arcade_25` | Arcade 25 kHz | |
| `arcade_31` | Arcade 31 kHz | |
| `arcade_15_25` | Arcade 15/25 kHz | Arc 15/25 kHz |
| `arcade_15_31` | Arcade 15/31 kHz | Arc 15/31 kHz |
| `arcade_15_25_31` | Arcade 15/25/31 kHz | Arc 15/25/31 |
| `pc_31_120` | PC 31 kHz | |
| `pc_70_120` | PC 31 to 70 kHz | PC 31-70 kHz |

### Audio panel

| Row | Values now | Help line |
| --- | --- | --- |
| Volume | `0 %` to `100 %` | How loud the games are. |
| Audio output | `Auto` (no detail `Automatic`), the devices unchanged | The device that plays the sound. |

### Input panel and the page of a controller

| Row before | Row now | Values now | Help line |
| --- | --- | --- | --- |
| Player 1 to Player 4 | same | the pad name, `(away)`, **`(generic)`**, **`(custom)`**, `None` | The controller of each player. |
| Extra pad | **Extra controller** | the pad name; see the note below | A further controller: it drives the menus only. |
| Keyboard | same | `Player 1` | The keyboard plays as player 1. |
| Hold Start for menu | same | **`Off`** for 0, then `1 s` to `10 s`. The row is an option list. | Hold Start this long to open the quick menu. |
| Kind (page of a controller) | new | `Gamepad`, `6-button pad`, `6-button stick`, `8-button stick`, `Other` | none |
| Map buttons | same | action | Sets each button. |
| Reset to default | **Reset layout** | action; confirm "Reset the layout?" | Removes the custom layout of this model. |

Every row of the Input panel gives the note of a present pad in short words: ` (generic)` for the generic layout and ` (custom)` for a layout that the player made (before: ` (generic layout)` and ` (your layout)`). One function gives the note (`pages::pad_note`). The head of the page of the pad uses the same words: `Layout: built-in`, `Layout: generic`, `Layout: custom`. A kind that the player or the list of NEPTRON gave shows in place of the note: ` (8-button stick)`. A name too long for the row is cut, and the note stays. A pad that went away shows ` (away)`. The quick menu shows no pad note.

### Systems panel and the page of a system

| Row before | Row now | Values now | Help line |
| --- | --- | --- | --- |
| the system names | same | page | The settings of one console. |
| Controller | **Controller type** | the analog pad of the core or **`Analog`**, then **`Digital`** | Which controller of the console the games see. |

The help of the option `Digital` is "The plain controller of the console, no sticks. From the next start."

The rows of the options of a core take their label, their values and their help lines from the core file (`data/cores`). They show on the page of a system and on the Game options page of the quick menu:

| Row | Pages | Values | Help line |
| --- | --- | --- | --- |
| BIOS | The page of `neogeo` and of `arcade` (FinalBurn Neo), and the Game options page, where it is disabled with `Not used by this game` for a set that is not a Neo Geo set | `Game default`, `MVS Europe`, `MVS USA`, `MVS Japan`, `AES Europe`, `AES Japan`, `UniBIOS`; only `Game default` and the kinds whose file the player has (`docs/spec/core-options.md`, section 6.4) | Which Neo Geo system software the game starts with. |

### Library, Network, Machine

| Row before | Row now | Values now | Help line |
| --- | --- | --- | --- |
| Rescan games | same | action | Reads the games folder again. |
| Address `<port>` | same | IPv4 | The address of the machine on the network. |
| Name | **Machine name** | **`Auto (neptron-xxxx)`**, short **`Auto`**, the rest unchanged | The name of the machine on the network, from the next start. |
| At next start | **Name at next start** | the name | The name after the next start. |
| Warning | same | `Another machine has this name` | A clash on the network. |
| Host name | **Name in use** | the name | The name the machine has now. |
| Network name | **Local name** | `<name>.local` | The name to type to reach the share. |
| Share, Windows, macOS and Linux, Share user, Share password | same | | How to reach the share. |
| BIOS files | same | page | Shows which BIOS files are there. |
| Reboot | **Restart** | action; confirm "Restart NEPTRON?" | Stops and starts the machine. |
| Shut down | same | action | Turns the machine off. |
| Format share | same | action | Erases and formats the share partition at the next start. |
| Advanced | same | page | Settings that are rarely needed. |
| Screen buffer (Advanced page) | same | | The picture buffer layout. Change it only for a faulty picture. |

### Quick menu

| Row before | Row now | Help line |
| --- | --- | --- |
| Resume | same | Back to the game. |
| Volume | same | How loud this game is. |
| Controller | **Controller type** | Which controller of the console this game sees. |
| Game options | same | The options of the emulator for this game. |
| Video | **Picture** | The picture settings of this game. |
| Picture position | same | Moves the picture for this game or this system. |
| Disc | same | Changes the disc. |
| Save state, Load state, Undo load | same | their own help lines, unchanged |
| Resume on start | **Continue next time** | its own help line, unchanged |
| Settings | same | Settings for all games. |
| Quit game | same | Ends the game. |

The keep prompt keeps the buttons `This game`, `System`, `All games`. `This system` was the choice, with a check that the three buttons fit. They do not fit in portrait: the buttons are 62, 74 and 62 px with two gaps of 8 px, so 214 px, and the room is 200 px in landscape and 192 px in portrait. A test (`the_keep_buttons_fit_in_landscape_and_in_portrait`) holds the fit of the buttons as they are.

### Picture page of the quick menu

| Row before | Row now | Values now | Help line |
| --- | --- | --- | --- |
| Game orientation | **Game rotation** | `Auto`, `No turn`, `Turn left`, **`Upside down`**, `Turn right` | Turns this game picture when it shows on its side. |
| TV picture width | **Picture shape** | as on the Display panel | as on the Display panel |
| Picture mode | **Picture style** | as on the Display panel | as on the Display panel |
| Refresh rate, Scanlines, Scanline strength, Flicker filter | same | | as on the Display panel |

The status block keeps the heading `Video`.

### Keys with no row

| Key | Label before | Label now | Values on the screen |
| --- | --- | --- | --- |
| `display.vertical` | Vertical games | same | `Exact`, `Fit` |
| `display.panel_scale` | Panel scale | **Flat panel scaling** | `Auto`, `Whole steps` |

### Source column

`default`, `global`, `system`, `game` become `Default`, `All`, `System`, `Game`.

## Reasons, notices and help texts

| Text before | Text now |
| --- | --- |
| `This monitor does not take 50 Hz` | `This screen does not take 50 Hz` |
| `This monitor does not take a doubled rate` | `This screen does not take a doubled rate` |
| `Some games need 50 Hz, which this monitor does not take.` | `Some games need 50 Hz, which this screen does not take.` |
| `Limit of this monitor` | `Limit of this screen` |
| `Not for this monitor` | `Not for this screen` |
| `The game's own rate, or the nearest rate the monitor takes.` | `The game's own rate, or the nearest rate the screen takes.` |
| `Picture position: this monitor` | `Picture position: this screen` |
| `... and this monitor profile has no interlaced mode.` | `... and this screen type has no interlaced mode.` |
| `... an interlaced picture to a 15 kHz monitor ...` | `... an interlaced picture to a 15 kHz screen ...` |
| `Another monitor is not seen during the run: ...` | `Another screen is not seen during the run: ...` |
| `Not offered by this output` | `Not offered by this video output` |
| `The output {name} is not on this machine. The output is chosen automatically.` | `The video output {name} is not on this machine. NEPTRON uses Auto.` |
| `No sound output on this board. Connect a USB audio adapter.` | `No audio output on this board. Connect a USB audio adapter.` |
| `Mode to Auto too` (tag) | `Style to Auto too` |
| `Picture mode Fit, in Settings > Display or in Video in the quick menu` | `Picture style Fit, in Settings > Display or in Picture in the quick menu` |
| `Reboot NEPTRON?` | `Restart NEPTRON?` |
| `Reset this controller?` | `Reset the layout?` |
| `The first pad of the console, no sticks.` | `The plain controller of the console, no sticks.` |
| `The state was not saved: <reason>.` | A refused save gives its reason in plain words. A save that fails in the worker gives "The disk is full.", "The drive is read-only." or "The drive is not there." after "The state was not saved.", or that sentence alone for any other cause (`docs/spec/save-states.md`). |

## Help lines shortened to fit portrait

Three help lines of the first list took three lines in portrait. They are shorter now:

| Row | Before | Now |
| --- | --- | --- |
| Video output | Where the picture goes. With no picture, hold Select and Start at power-on. | The connector that sends the picture. |
| Screen type | What screen is connected, so that NEPTRON sends only modes it can show. | What screen is connected. NEPTRON sends only modes it can show. |
| Picture style | How the game picture is sized: exact lines, game speed or the full screen. | How the game is sized: exact lines, game speed or full screen. |
| Screen buffer | The layout of the picture buffer. Change it only for a faulty picture. | The picture buffer layout. Change it only for a faulty picture. |

## Tests

- `every_help_line_fits_the_help_box_in_both_forms` (`neptron-ui`): each help line through `text::wrap` at both forms.
- `apps/neptron/src/row_help/tests.rs`: each real page, with each variant of its rows, has a help line on each row or names the row in `NO_HELP`; each line of `HELPS` is on a real page.
- The scenes of the Display panel (landscape and portrait) and of the Settings page show the help box. The scene of the Display panel in a game with the video block shows no help box.
- `a_page_under_the_video_block_has_no_help_box_and_keeps_its_rows`: the Display panel and the Picture page under the video block show no help line and as many rows as with no help lines.
