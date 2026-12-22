# UI navigation: the Settings page, the row arrow and the breadcrumb

This spec settles OP-090. It describes how the menus are put together. It does not change a setting, a level, the guard or the confirm dialog. `docs/flows/07-screens.md` describes the screens as built.

## Facts that drive the design

- The snapshot holds the rows of one settings page at a time (`Snapshot::settings`). A screen asks for its page with `Intent::LoadSettings`, and the app answers in a later frame.
- Each screen on the stack of the router keeps its own cursor. A screen that closes gives the screen under it back with its cursor.
- Every screen lays out on the canvas of the form of the screen: 320x240 in landscape, 240x320 in portrait on a turned screen. A change of the screen orientation lays every screen on the stack out again in the next frame; each keeps its cursor and its first visible row (`docs/spec/ui-layout.md`, section 6.6).
- The quick menu notes each change at the game level, so that the keep prompt can move it to the system or the global level. It notes the scopes of the row with the change, because with sub pages the row is often not in the snapshot when the prompt opens.
- The tier 3 boot golden `os/tests/golden/boot-game-list.ppm` shows the empty home screen under a notice: the empty-state text and one row `Settings`, with the focus and its arrow. Tier 3 needs QEMU.
- The control protocol (`neptron-ipc`, version 3, serving versions 1 to 3) is append-only. A new reply field needs a new protocol version; a reply holds only the fields of the version of its request.
- The session ignores the quick menu hotkey while the core is paused (`Hotkey::QuickMenu` only acts in `State::Running`). The end-to-end test checks that a second hotkey does not close the menu.

## Home

Home lists the systems that have games, then `Favourites`, `Recent games` and one row `Settings`. Home has no `Display` or `Audio` row.

Home with no games follows the same rule: the text that says where the games go, and one row `Settings` at the bottom, with its arrow. So every panel is reachable on a new stick with no games; the display panel is two presses away (`Settings > Display`). No notice or hint text names the row. The boot golden of tier 3 shows this row.

## The Settings page

`Settings` opens a page that lists the settings panels. The list is data: `screens::SETTINGS_PANELS`, a static table of `Panel { label, page }` in `neptron-ui`. It holds `Display` (`DISPLAY_PAGE`), `Audio` (`AUDIO_PAGE`), `Input` (`INPUT_PAGE`), `Library` (`LIBRARY_PAGE`), `Network` (`NETWORK_PAGE`) and `Machine` (`SYSTEM_PAGE`), in that order. A new panel is one line in that table and one page id; the app then answers `LoadSettings` for that page. A panel page other than the display page shows in the generic page screen (see "Pages"), so a new panel needs no new screen code.

The Settings page writes nothing. Its panels write at the global level, also when the page opens from the quick menu.

Screen id: `settings`.

## Rows: one rule for every list

A row has one of five kinds. The kind decides how the row looks, what accept does and what the footer says.

| Kind | What the row does | How it looks | Footer, left |
| --- | --- | --- | --- |
| `page` | Accept opens a page, an option list or the grid pattern | A right arrow at the right edge of the row | `Accept: open` |
| `value` | Changes its value in place | `< value >` while focused (a number), the value alone (a switch) | `Left/Right: change` for a number, `Accept: change` for a switch |
| `action` | Accept does something: resume, quit, play a game, use an option. An action row with a confirm question opens a dialog first (see "The confirm question of an action row") | Neither an arrow nor `< >` | `Accept: choose`, or the hint of its screen (`Accept: play`, `Accept: use`) |
| `disabled` | Nothing: the row is unavailable now | Dim, with its reason, no arrow. With the focus: a solid bar in the `border` colour with the text in `text`, the look of a focused option that cannot be chosen (a one-pixel edge can vanish under scanlines) | none |
| `info` | Nothing: a text to read, no control | No arrow, the focus look of a row that cannot act | none |

The kind of a settings row comes from its value:

- `SettingValue::Page(id)` and `SettingValue::Link`: `page`. Accept opens the page.
- `SettingValue::Choice` in a list with pickers (every screen): `page`. Accept opens the option list.
- `SettingValue::Toggle` and `SettingValue::Number`: `value`.
- `SettingValue::Action(id)`: `action`.
- `SettingValue::Text`: `info`.
- Any row with a reason (`MenuItem::unavailable`): `disabled`.

The kind of a `List` row is in `ListItem::kind`. Home rows and Settings rows are `page`; game rows and option rows are `action`.

The grid pattern has the reserved page id `GRID_PAGE`: it is not a settings page, but a row that opens it is a `page` row like the others.

### The arrow

The arrow is a small shape drawn with rectangles, not a glyph. The font has `>`, but a `>` at the right edge reads as the right half of `< value >`. The arrow is a right-pointing triangle, 4 px wide and 7 px high: four columns of 7, 5, 3 and 1 px, centred on the row. It sits at the right edge of the row inside the padding, in a column of `ARROW_COLUMN_PX` = 8 px that every row of a settings list keeps free, so the value and source columns of all rows stay aligned. Colour: `focus_text` on the focused row, `text_dim` on the others. The arrow uses colours of the skin and fixed sizes, so the skin format does not change.

With the default skin the label column of a settings row is 118 px (19 characters) wide, 114 px with a scroll bar. `Hold Start for menu` (19 characters) still fits.

### The value column

A settings row shows a short form of a long value. `ChoiceOption` gets an optional `short` text (`ChoiceOption::with_short`). The row shows `short` when the option has one, else the label. The option list always shows the full label. The app sets `short` for an audio output: the head of the label before ` (`, so `HDMI/DP 1 (HDA Intel PCH)` shows as `HDMI/DP 1` and `Analog (HDA Intel PCH)` as `Analog`. It sets `short` for a TV standard too: the name of the standard, and the field rate for the two monochrome standards (`Mono 60`, `Mono 50`).

### The tree

`TreeRow` gets `kind: Option<RowKind>`: `Some` for a row of a list or a settings list, `None` for a label, a dialog text, a button and a video line. The control protocol does not carry the kind: that needs a new protocol version (see "Not built"). The UI crawler reads the kind from the tree of the frame (`Shell::ui`), not from the protocol.

## The breadcrumb

The title band of every page below home and of every quick menu page shows where the player is. The parts are, from the root:

- Below home: `Settings`, then the label of each row that opened a page.
- In a game: the title of the game, then the label of each row that opened a page.
- An option list adds the label of its row.

Examples: `Settings`, `Settings > Display`, `Settings > Audio > Audio output`, `Astro Racer`, `Astro Racer > Picture`, `Astro Racer > Picture > Picture style`, `Astro Racer > Settings > Display`. The game list keeps its title (the system name and the count). Home keeps `NEPTRON`.

The separator is ` > `: space, `>`, space. The font has `>`.

### Truncation

The title box is 280 px (46 characters) with the default skin, or 232 px (38 characters) on the first page of the quick menu, which keeps `Paused` on the right. The rule, in characters of the font:

1. The whole path, when it fits.
2. Else, with three parts or more: `... > ` and the last two parts.
3. Else the second last part is cut at its end and ends with `...`. With two parts there is no `... > ` before it.
4. When that leaves fewer than 4 characters for the second last part (one character and `...`), it goes: `... > ` and the last part.
5. When the last part alone does not fit, it is cut at its end with `...`.

Examples at 38 characters: `Astro Racer > Settings > Display > Screen type` (46) gives `... > Display > Screen type` (27). `Super Mario Bros. 3 (USA) (Virtual Console) > Video` (51) gives `Super Mario Bros. 3 (USA) (... > Video` (38): the title keeps its first 27 characters and ends with `...`.

The text is formatted into a `StackText` and allocates nothing. The tree has one label row with the text as drawn. When the rule shortened the path, the row has the whole path as its value. The row is not marked as clipped: the cut is the rule, not a layout fault.

## Back and the focus

Back closes the screen on top and nothing else. The screen under it keeps its cursor, so the focus is on the row that opened the closed screen. This holds at every level: Settings, a panel, an option list, the quick menu and its sub pages. On the first page of the quick menu Back resumes the game, through the keep prompt after a change.

A page whose rows are not in the snapshot yet takes only Back. An up, down or accept in that frame would clamp the cursor to an empty list and lose the row the player came from.

## Back in a dialog

A player who maps a pad can have Accept and Back swapped. So Back must never choose in a dialog. One rule holds for every dialog, in the menus and in the quick menu during a game. The dialog widget (`Dialog::handle`) holds it, and no screen reads Back for a dialog:

| Dialog | Accept | Back | Left and Right | Menu |
| --- | --- | --- | --- | --- |
| Two buttons or more | acts on the focused button | does nothing: no close, no cancel, no move of the focus | move the focus | does nothing |
| One button (`OK`, or `Cancel` or `Revert` alone) | closes it, as the button does | closes it, as the button does | do nothing | does nothing |
| No button (the box after a confirm) | does nothing | closes it | do nothing | does nothing |

- The focus starts on the first button, and the first button is the safe choice: the one that changes nothing or that gives the old state back (`Cancel`, `Later`, `Revert`, `This game`). A dialog has no way to open with the focus on another button.
- The footer of a dialog with two buttons or more shows only the hint of Accept (`Accept: choose`). It shows no hint of Back.
- A timed dialog keeps its timer: with no answer, the old state comes back.
- One named policy of the widget, `Dialog::reverting`, lets Back choose the safe button at once, at any focus. Only the confirm dialog of a display change uses it: `Keep this picture?` (also the boot prompt and the 60 Hz prompt of a PAL TV). `docs/spec/display-guard.md` and `docs/spec/raspberry-pi.md` give Back the meaning "revert now" there, so Back reverts at once, as Accept on `Revert` does. The focus starts on `Revert`, and only Right, then Accept, keeps. A swapped Back there gives the old picture back, which is the safe result.

## Footer hints

The left hint follows the kind of the focused row (see the table above). A page with no rows loaded shows no left hint. The right hint: `Back: return` on every page below home and every quick menu sub page, `Back: resume` on the first page of the quick menu, `Back: cancel` in an option list. The game list, the dialogs, the notice and the keep prompt keep their hints. A dialog shows no hint of Back when it has two buttons or more (see "Back in a dialog").

## Pages

A page that is not the display panel, the Settings page, the grid pattern or the first page of the quick menu shows in one generic screen: a framed box with the rows of the page, under the breadcrumb. It writes at the level of the screen that opened it: the global level from the Settings page, the game level from a quick menu page. The display panel always writes the global level.

The generic screen shows the video block above its rows for `VIDEO_PAGE` while a game runs with a video status, when the block leaves room for at least 2 rows under it.

Screen ids: `audio` for `AUDIO_PAGE`, `input` for `INPUT_PAGE` (`INPUT_SCREEN`), `library` for `LIBRARY_PAGE`, `network` for `NETWORK_PAGE` (`NETWORK_SCREEN`), `system` for `SYSTEM_PAGE`, `quick-menu/video` for `VIDEO_PAGE`, `page` for any other page.

### The Library panel

`Settings > Library` holds the `Rescan games` action row of the app (no arrow). While a scan runs the row keeps its label and is disabled with the reason `Scanning...`. In a game the panel is still listed, and the row is disabled with the reason `Not during a game`: one list of panels for the menus and the game is simpler than a list that changes. The row keys of the app are all different: the `Settings` row of the quick menu has its own key, and a test checks it.

### The Machine panel

`Settings > Machine` opens with the row `BIOS files`, which opens the page of the BIOS files (`docs/spec/disc-games.md`, section 10.2); it changes nothing, so it stays enabled in a game and with no power control. Then it holds two action rows of the app, with no arrow: `Restart` and `Shut down`, and a further row when a format of the share partition is on offer (see below). Each row has a confirm question, so accept opens a dialog first:

| Row | Dialog title | Dialog message | Buttons |
| --- | --- | --- | --- |
| `Restart` | `Restart NEPTRON?` | `Settings and saves are written first. Then the machine starts again.` | `Cancel`, `Restart` |
| `Shut down` | `Shut down NEPTRON?` | `Settings and saves are written first. Then the machine turns off.` | `Cancel`, `Shut down` |

When the player confirms, the app ends its run as a quit (the settings and the guard record are written, the threads are joined, the display stays in the last validated mode) and exits with a code that asks the launcher for a reboot or a power-off. The launcher then asks init, and init runs the shutdown steps of the image (`docs/flows/01-power-on.md`, "Shutdown"). A confirm before the boot is good gives back the failed boot that the guard counted at the start, but only on a boot the guard does not hold to be failed (`Confirmed`, `Safe(NothingConfirmed)`). After `Safe(NoValidMode)` the count stays, so boots with no valid picture still reach `Safe(FailedBoots)`; `Safe(FailedBoots)` and `Safe(Recovery)` keep their own rules.

In a game the panel is still listed, and both rows are disabled with the reason `Not during a game`, the rule of the rescan row. With no power control the reason is `Needs the launcher`, in a game too. A game has save RAM that only its own quit writes in full, so the player quits the game first and a save is never cut.

A run that no launcher with power control started (the desktop window, a bench run of the frontend alone) shows both rows disabled with the reason `Needs the launcher`. The rows stay in the list, so the panel looks the same on every rig and the crawler finds it everywhere. A hidden row would make the desktop and the image differ. The launcher gives power control only with a DRM device, never with `--no-device`, so a desktop run can never reboot the computer it runs on.

#### Format share

A third action row, `Format share`, comes after `Shut down`, but only when the storage script offers a format: `storage.toml` holds `share_fix = "format"` with the device, start, size and type of partition 4 (`os/REFERENCE.md`, "A format that the user confirms"). With no offer the row is absent, not disabled: no other state has a format that can fix it. The row takes the reason of the other two rows: `Needs the launcher` with no power control, else `Not during a game` in a game.

| Row | Dialog title | Dialog message | Buttons |
| --- | --- | --- | --- |
| `Format share` | `Format the share partition?` | `NEPTRON finds no file system it can read on the partition for games (<size>). Formatting it erases everything on it.` | `Cancel`, `Format share` |

`<size>` is the size that `storage.toml` names, in decimal units with one decimal: `56.6 GB`, `512.0 MB`. The focus starts on `Cancel`, as for every confirm question.

The frontend never formats. On the confirm it writes the request file `/state/share-format-request` (the device, start, size and type of the offer, one `key=value` per line) through the writer thread, with the write rule of user data (temp file, fsync, rename), and shows the working box `Formatting at the next start...`. The run ends with the reboot outcome (exit code 80), as `Restart` does, only after the writer thread has written the file. When the write fails, the run goes on: a Warning notice says `The format request was not saved, so nothing is formatted.`, and the row is disabled with `Not saved` for the rest of the run, which closes the working box. When the file is written but the run cannot end now (a display change opened its confirmation while the writer wrote), the run goes on: an Info notice says `The format runs at the next restart.`, and the row is disabled with `At next restart` for the rest of the run. The next start formats, after every check. At the next boot the storage script reads the request, removes it first, checks every condition again on the disk, and only then formats and mounts. A request that does not match the disk formats nothing.

The Warning notice of a share in a RAM folder gains one sentence when a format is on offer and the run has power control: `Settings > Machine can format it.` With no power control the row is disabled, so the notice does not point to it. After a boot with a request, `storage.toml` holds `share_format` (`done`, `refused` or `failed`) and, when it is not `done`, `share_format_reason`. The frontend shows `The share partition is formatted.` as an Info notice, or `The share partition was not formatted (<reason>).` as a Warning.

Not in this panel yet: the version and a sleep timer.

### The Input panel

`Settings > Input` shows the pad of each of the four players as information rows (`Player 1` to `Player 4`), one `Extra controller` row for each pad on ports 4 to 7, `Keyboard` (`Player 1`), and the option row `Hold Start for menu` (`Off`, `1 s` to `10 s`). A pad that went away in a game shows with `(away)`. The app builds the page again when a pad comes, goes or moves while the page is in the snapshot. `docs/spec/input-players.md` is the spec.

### The Network panel

`Settings > Network` shows the local address of each wired port, the host name, the state of the network share and, with the share on, its mDNS name, the share path for Windows and for macOS and Linux, and the published account. Every row is an information row (`SettingValue::Text`, kind `Info`): it takes no input, shows no hint, and has the focus look of a row that cannot act. The panel changes nothing, and in a game it shows the same rows. The app reads `/run/neptron/network.toml` off the frame thread, while the panel is on screen, so a late lease shows with no need to leave the panel. `docs/spec/network-panel.md` is the spec: the rows and their texts for each state, the reader, and the text limits.

### The confirm question of an action row

`MenuItem::with_confirm(question, message, working)` gives an action row a confirm question. Accept on such a row opens the dialog widget over its page, and sends nothing yet:

- The title is the question and the message says what happens. The buttons are `Cancel`, then the label of the row.
- The focus starts on `Cancel`, so a blind press of accept cancels. Only right, then accept, sends the action of the row.
- Accept on `Cancel` cancels. Back does nothing (see "Back in a dialog"). A cancel sends nothing, and the focus stays on the row.
- When the row is gone from the page, is disabled, or has no question any more, the dialog closes and sends nothing.
- The hint is `Accept: choose` alone. The tree holds the rows of the dialog only, under the screen id `confirm-action`.
- After the confirm, a box with the label of the row as its title and the third text of the question (`Shutting down...`, `Restarting...`) replaces the dialog, with no buttons and no hints, under the screen id `confirm-action/working`. The app presents this frame once, through the normal present in the mode on screen, and ends the run; the launcher keeps it on the wire until init stops it. So a slow or failed shutdown never looks like a frozen dialog. The box takes only Back, which closes it, so a run that does not end leaves no box the player cannot close.

## The quick menu

The first page of the quick menu (`QUICK_MENU_PAGE`, written at the game level):

| Row | Kind | What it does |
| --- | --- | --- |
| `Resume` | action | Leaves the menu, through the keep prompt after a change |
| `Quit game` | action | Ends the game at once, with no confirm question; after a change, the keep prompt comes first |
| `Volume` | value | The volume of the game, Left and Right step 5 |
| `Picture` | page | Opens `VIDEO_PAGE` |
| `Settings` | page | Opens the Settings page: Display, Audio, Input, Library, Network and System, at the global level |

The app adds rows to this page. The full order is in `docs/spec/menu-icons.md`, "The quick menu order": Resume, Quit game, Save state, Load state, Undo load, Volume, Controls, Controller type, Game options, Picture, Picture position, Disc, Continue next time, Settings. A row that a game does not have is absent.

`VIDEO_PAGE` (written at the game level): the video block, then `Game rotation` (`docs/spec/tate.md`, section 9.2), `Picture shape` (on a TV only), `Picture style`, `Refresh rate`, `Scanlines` and `Scanline strength`. The vertical games and the panel scale are expert keys of the settings files, and the menus do not show them. The options of Picture style and Refresh rate come from one decision of the policy (`offer`), which greys an option the display does not give (`docs/spec/video-policy-cases.md`, section 8).

In a game the player reaches the display rows of the game under `Picture`, the volume on the first page, and the global panels under `Settings`: Display, Audio, Input, Library, Network and System.

### The keep prompt with sub pages

The quick menu notes a change at the game level from any screen above it, with the scopes of the row, from the page in the snapshot of that frame (the page that sent the change). The prompt moves a change to the system or global level when those noted scopes allow the level. A layout has no global level, so `All games` moves it to the system level (`docs/spec/controls.md`, section 7.6). Every other change whose scopes do not allow the level stays at the game level. The app checks the scopes of each `SetValue` again.

The buttons of the actions of a game are no setting rows. The app gives their names in `SessionInfo::changed_controls`, and the UI sends the answer as one `KeepControls` for all of them (`docs/spec/controls.md`, section 7.6). The prompt names the changes in its line `Changed:`, at most 3.

A change that the app took back (the guard reverted it) must not be asked about. The quick menu checks this at two moments: when the player leaves a sub page with Back, and when the prompt would open. It checks a change only against the page that made it (the page in the snapshot of that frame). A global panel holds the same keys with a value that never comes from the game level, so its rows must not count. A change whose page is not in the snapshot at that moment stays noted. The UI takes no more actions in the frame of a change at the game level: the snapshot of that frame still shows the old value, and the confirm dialog of a display change opens in the next frame. So the player is still on the page of the change when the dialog opens, the dialog takes every action until it closes, and the player leaves the page later with Back, which checks the change.

### The hotkey

The quick menu hotkey (Select and Start held together for 0.5 s, or the Start hold) does nothing while the menu is open, at any depth. The session ignores it while the core is paused, so the UI gets no `Menu` action from it. The end-to-end test checks it. The menu closes only through Resume or Back on its first page, and Quit game. The Menu button (X) on a settings row resets the value at the level of the page, on every page.

## Ids

| Id | Value | Use |
| --- | --- | --- |
| `DISPLAY_PAGE` | `PageId(RESERVED_ID_MIN + 1)` | The display panel |
| `QUICK_MENU_PAGE` | `PageId(RESERVED_ID_MIN + 2)` | The first page of the quick menu |
| `AUDIO_PAGE` | `PageId(RESERVED_ID_MIN + 3)` | The audio panel |
| `GRID_PAGE` | `PageId(RESERVED_ID_MIN + 4)` | The grid pattern, as the target of a `page` row |
| `SETTINGS_PAGE` | `PageId(RESERVED_ID_MIN + 5)` | The Settings page, as the target of a `page` row. The app never loads it |
| `VIDEO_PAGE` | `PageId(RESERVED_ID_MIN + 6)` | The video page of the quick menu |
| `LIBRARY_PAGE` | `PageId(RESERVED_ID_MIN + 7)` | The Library panel: the rescan of the games folder |
| `SYSTEM_PAGE` | `PageId(RESERVED_ID_MIN + 8)` | The Machine panel: reboot, shut down, and the format of the share partition when it is on offer |
| `NETWORK_PAGE` | `PageId(RESERVED_ID_MIN + 9)` | The Network panel: the address, the host name and the share |
| `INPUT_PAGE` | `PageId(RESERVED_ID_MIN + 10)` | The Input panel: the pad of each player and `Hold Start for menu` (`docs/spec/input-players.md`) |
| `POSITION_MONITOR_PAGE` | `PageId(RESERVED_ID_MIN + 11)` | The picture position of the monitor profile, on the grid pattern (`docs/spec/picture-position.md`). The app never loads it |
| `POSITION_SYSTEM_PAGE` | `PageId(RESERVED_ID_MIN + 12)` | The picture position of the system of the game, over the game. The app never loads it |
| `POSITION_GAME_PAGE` | `PageId(RESERVED_ID_MIN + 13)` | The picture position of the game, over the game. The app never loads it |
| `SYSTEMS_PAGE` | `PageId(RESERVED_ID_MIN + 14)` | The Systems panel of Settings: a page row for each system with a controller or a shown core option, whose page writes at the system level (`docs/spec/core-options.md`). The app loads it |
| `RESUME`, `QUIT_GAME` | unchanged | The actions of the quick menu |

A row opens the display panel with `SettingValue::Page(DISPLAY_PAGE)` and the grid pattern with `SettingValue::Page(GRID_PAGE)`. `MAX_DEPTH` is 8. The deepest stack is home, game list, the versions of a game, game, quick menu, Settings, display panel, option list: 8 screens.

## Scenes and goldens

Scenes: `screens/system` (the Machine panel), `screens/system-shutdown-confirm` (the confirm question of `Shut down`, with the focus on `Cancel`), `screens/system-shutting-down` (the last frame after the confirm), `screens/settings` (the Settings page), `screens/breadcrumb-long` (a long game title cut by the rule, on the video page) and `screens/library-scanning` (the Library panel during a scan, with a focused disabled row). The Network panel has `screens/network`, `screens/network-two-ports`, `screens/network-no-address`, `screens/network-unknown` and `screens/network-share-off` (`docs/spec/network-panel.md`). The Input panel has `screens/input` and `screens/input-empty` (`docs/spec/input-players.md`). Existing scenes show the other states: `screens/audio-output` an option list with a three-part breadcrumb (`Settings > Audio > Audio output`), `screens/quick-menu-video` the video page of the quick menu with the video block, `screens/home` the `Settings` row and `screens/quick-menu` the first page. `screens/home-empty` shows the `Settings` row with its arrow, as the tier 3 boot golden does. The TV scenes `screens/display-tv`, `screens/display-tv-standard` and `screens/quick-menu-video-filtered` show the Display panel on a TV, its standard list and the video page with a filtered result.

## Tests

- The widget: the arrow on a `page` row, none on a `value`, `action` or `disabled` row, and the tree kind of each; the aligned columns with the arrow column; the short value in the row and the full label in the option list.
- The breadcrumb: each step of the truncation rule, with long names, and the 38 and 46 character widths.
- The router: Back closes one level and gives the focus back to the row it came from, at every level, from home and from the quick menu; a page that is not loaded takes only Back; the footer hint of each kind.
- The quick menu: a change on the video page is moved by the keep prompt; a change that the guard took back on the video page is not asked about; the hotkey case is a tier 2 test that exists.
- The empty home: one `Settings` row of the kind `page`, which opens the Settings page; the scene `screens/home-empty` shows it.
- The crawler (tier 2): every row that opens a screen has the kind `page`, every enabled `page` row opens a screen, Back from every screen returns to the screen under it with the focus on the row it came from. Every dialog it meets opens with the focus on its first button; it leaves a dialog with Accept on that button, never with Back. It finds the Machine panel and never accepts `Restart` or `Shut down`: accept opens their confirm question, and a confirm ends the run.
- Back in a dialog: a table test over every kind of dialog (the focus at open, Back, Menu, Accept on the safe choice), which allows `Dialog::reverting` only for the picture confirm; a test over the scenes, which fails for a dialog screen that is not in the table; and a test that reads the source of each screen that holds a dialog, which fails for a new place that reads `UiAction::Back`.
- The confirm question: accept opens it with the focus on `Cancel`; accept on `Cancel` sends nothing; back does nothing and keeps the focus; right, then accept, sends the action once; a row that goes away or is disabled closes it.
- The Machine panel (tier 2): confirm `Restart` ends the run with `Outcome::Reboot`, confirm `Shut down` with `Outcome::PowerOff`, cancel changes nothing, and in a game both rows are disabled.
- The format row (tier 2): an offer in `storage.toml` shows the row, and no offer hides it; confirm writes the request file with the numbers of the offer and ends the run with `Outcome::Reboot`; cancel writes nothing; in a game and with no power control the row is disabled. The crawler, with an offer, finds the row and never accepts it. Scenes `screens/system-format` (the panel with the row) and `screens/system-format-confirm` (its question, focus on `Cancel`).

## Not built

- The kind in the control protocol (`ui_tree` of `neptronctl`, OP-093). It needs a new protocol version: a contract change with its own branch and ADR.
