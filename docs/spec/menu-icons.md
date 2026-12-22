# Menu icons, the quick menu order and the version in the title

Status: decided by the owner (T153). A design step made the icon pack and mock pictures. The owner chose the solid pack and gave the rules below.

## What the player sees

- A small icon before the label of each menu row: Home, the Settings page, every settings page, the quick menu and its pages, the pages of a system and of a game, the core option rows and the action rows.
- No icon on the rows of a data list: the games of a list, the BIOS files page, the slots of a save state page, the button rows of the page of a controller, the options of a choice row and the buttons of a dialog.
- The quick menu starts with Resume, Quit game, Save state and Load state.
- Quit game ends the game at once. There is no confirm question.
- The home title shows the version after the name: `NEPTRON v0.2.0`.

## The icon

- An icon is a mask of 9 by 9 pixels: ink or no ink. There is no second colour and no accent colour in an icon.
- The icon has the colour of the label of its row: the text colour, the focus text colour on the focus bar, and the dim colour on a row that is not available and has no focus.
- The pack is the solid style (variant A of the design step), 65 icons. 6 icons are in reserve: no row uses them yet (`missing`, `wifi`, `update`, `info`, `language`, `storage`). `panel_scaling` is in the table of the settings for `Flat panel scaling`, a key that has no row today. The pack uses the same rules for all of them.
- Rules for a tube: a vertical stroke is 2 pixels wide where the shape allows it, because a 15 kHz tube blurs a pixel along the line. A horizontal stroke can be 1 pixel tall. No single pixel carries a meaning: the shape reads with a lost pixel.
- The source of the pack is `crates/neptron-ui/assets/icons/icons.txt`: a line `[name] description` and 9 rows of `#` and `.` for each icon. `cargo xtask icons` generates `crates/neptron-ui/src/icons/pack.rs` (the enum `Icon` and the rows). A test in `xtask` fails when the table differs from the source.

### The gear of Settings

The owner said that the gear of the design step looks like a black hole: a large round hole and teeth of one pixel at the corners. The new gear has 8 teeth: 4 straight teeth of 3 by 2 pixels and 4 corner teeth of 3 pixels in an L, a body of 5 by 5 pixels, and a hole of 1 pixel. The hole is no meaning of its own: the gear reads without it. Three candidates are in `target/ui/icons-design/gear-candidates.png` (outside git).

```
.#.###.#.
##.###.##
..#####..
#########
####.####
#########
..#####..
##.###.##
.#.###.#.
```

## Place in a row

All numbers are for the landscape form with the default skin (row 12 px, padding 4 px). The rules are in characters and padding, so the portrait form and other skins follow.

- The icon takes 2 character cells, 12 px, before the label. The label starts 12 px to the right of where a row with no icon starts it.
- The left edge of the icon is 1 px left of the start of the text column: x = 21 on a list box at x = 16, 3 px in from the focus bar. The gap between the icon and the label is 3 px.
- The top of the icon is 1 px under the top of the glyph box of the label: the 9 rows cover the capitals (8 px) and 1 row under the baseline.
- A list in which one row has an icon keeps the room of an icon on every row, so the labels line up. A row with no icon there has an empty icon cell.
- A row of two lines (a stacked row in portrait, a wrapped label, an information row with its text on the second line) has the icon on its first line. The second line does not move: its indent of 2 characters is under the label.
- The icon is drawn as filled rectangles, one for each block of ink, in the colour of the label. The scene keeps its five primitives.

### Columns of a settings row

- The value column keeps 14 characters, and the values keep their texts. The 2 characters of the icon come from the label column: 17 characters in landscape (it was 19).
- A label that is longer than its column wraps on to a second line of the row. The value, or the reason of a row that is not available, stays on the first line. The second line of the label starts under the first, after the icon. This is the two-line row of `Try my settings again`.
- `LABEL_CHARS_MIN` is 17, so the landscape settings list keeps the one-line shape and does not stack.
- Portrait: a stacked row has its label on the first line after the icon, so a label has 2 characters less than before.
- The information rows and the link rows of the app (Input panel, Network panel, the page of a controller) count 2 characters less for the label and the text: a pad name is cut 2 characters earlier. A cut name has no space before its `...`.
- A row whose label and text do not fit one line takes two lines, as before: the Network rows `Windows` and `macOS, Linux` with a host name of 14 characters do this now.

## The icon of each row

The app gives each row its icon. A setting row gets it from one table by setting key (`apps/neptron/src/menu_icons.rs`); a test fails for a setting that the menus show and that has no icon. Every other row gets its icon where its page builds it. The UI gives the icons of its own rows: the rows of Home and of the Settings page. The UI never chooses an icon from a label.

### Home

| Row | Icon |
| --- | --- |
| Each system | `system` (one icon for every system) |
| Favourites | `favourite` |
| Recent games | `recent` |
| Settings | `settings` |

### Settings page

| Row | Icon |
| --- | --- |
| Display | `display` |
| Audio | `audio` |
| Input | `input` |
| Systems | `system` |
| Library | `library` |
| Network | `network` |
| Machine | `machine` |

### Display panel, Advanced page and safe mode

| Row | Icon |
| --- | --- |
| Video output | `video_output` |
| Interlace | `interlace` |
| Screen type | `screen_type` |
| TV standard | `tv_standard` |
| 60 Hz games | `refresh_rate` |
| Orientation | `orientation` |
| Picture shape | `picture_shape` |
| Picture style | `picture_style` |
| Refresh rate | `refresh_rate` |
| Scanlines | `scanlines` |
| Scanline strength | `scanline_strength` |
| Flicker filter | `flicker_filter` |
| Screensaver | `screensaver` |
| Screensaver after | `timer` |
| Grid pattern | `grid` |
| Picture position | `position` |
| Vertical games (`display.vertical`, a key with no row) | `orientation` |
| Flat panel scaling (`display.panel_scale`, a key with no row) | `panel_scaling` |
| Horizontal and vertical position (`display.picture_h`, `display.picture_v`: keys of the Picture position screens, with no row) | `position` |
| Width (`display.picture_width`: a key of the Picture position screens, with no row) | `picture_shape` |
| Keep this picture | `ok` |
| Try my settings again | `restart` |
| Screen buffer (Advanced) | `buffer` |

### Audio panel

| Row | Icon |
| --- | --- |
| Volume | `volume` |
| Audio output | `headphones` |

### Input panel and the page of a controller

| Row | Icon |
| --- | --- |
| Player 1 to Player 4 | `input` |
| Extra controller | `extra_pad` |
| Keyboard | `keyboard` |
| Hold Start for menu | `timer` |
| Kind | `layout` |
| Map buttons | `map_buttons` |
| Reset layout | `undo` |
| The rows of the buttons | none |

### Systems panel and the page of a system

| Row | Icon |
| --- | --- |
| Each system | `system` |
| None yet | none |
| Controller type | `joystick` |
| Internal resolution | `resolution` |
| BIOS (the Neo Geo option of FinalBurn Neo, key `fbneo-neogeo-mode`) | `file` |
| Every other option of a core | `options` |

### Library, Network, Machine

| Row | Icon |
| --- | --- |
| Rescan games | `scan` |
| Address (each port, and the row with no address) | `port` |
| Machine name, Name at next start, Name in use, Local name | `name` |
| Warning | `warning` |
| Share | `share` |
| Windows, macOS and Linux | `computer` |
| Share user | `user` |
| Share password | `key` |
| BIOS files | `file` |
| Restart | `restart` |
| Shut down | `power` |
| Format share | `format` |
| Advanced | `advanced` |

### Quick menu and its pages

| Row | Icon |
| --- | --- |
| Resume | `resume` |
| Quit game | `quit` |
| Save state | `save` |
| Load state | `load` |
| Undo load | `undo` |
| Volume | `volume` |
| Controls | `map_buttons` |
| Layout (Controls page) | `layout` |
| Test controller (Controls page) | `joystick` |
| Reset this game, the reset of the system, Reset all games (Controls page) | `undo` |
| The actions of a game (Controls page) | none: the letter of the button is the sign |
| Controller type | `joystick` |
| Game options | `options` |
| Picture | `picture_style` |
| Picture position | `position` |
| Disc | `disc` |
| Continue next time | `bookmark` |
| Settings | `settings` |
| Game rotation (Picture page) | `rotation` |
| The other rows of the Picture page | as on the Display panel |
| This game, This system (Picture position) | `game`, `system` |
| Each disc (Disc page) | `disc` |
| Each slot (Save state, Load state) | none |
| Each option of a core (Game options) | as on the page of a system |

## The quick menu order

Resume, Quit game, Save state, Load state, Undo load, then the other rows in the order they had: Volume, Controls, Controller type, Game options, Picture, Picture position, Disc, Continue next time, Settings. A row that a game does not have stays absent (Disc for a game with one disc, Undo load before a load, Continue next time where the display hides it). Undo load stays next to Load state, as before.

The app builds the first page with Resume, Quit game, Volume, Controls, Controller type, Game options, Picture, Picture position, Disc and Settings, then puts the save state rows after Quit game and Continue next time before Settings (`state_pages::place_quick_rows`).

## The version in the home title

- The home title is `NEPTRON`, one space, then `v` and the version, both in the dim colour: `NEPTRON v0.2.0`. Only the home title shows it.
- The version is the Cargo package version of the app as it is: `v0.2.0` for a release, `v0.2.0-dev` for a development build. The app gives the version with no `v`; the UI draws the `v`. `neptron-ui` depends on no other crate of the workspace: the app puts the version in `Snapshot::version`. An empty version shows the name alone.
- The tree row of the title stays `NEPTRON`: the control protocol does not change.
- The app gives the version to the run as an input of the shell (`Runtime::version`): the product backends give the version of the package, and the tier 2 rig a fixed `0.0.0-test`. The scenes use a fixed `0.2.0`. So a new version changes no golden.
- An empty version shows no `v`.

## Tests

- `xtask`: `the_committed_table_matches_the_source_grids`, and the parser tests of the source format.
- `neptron-ui`: each icon has a name and ink; the blocks of an icon cover its mask with no overlap; an icon is drawn 1 px left of the text column and 1 px down. The scene `icons/pack` shows every icon at 1x on the panel colour and on the focus bar.
- The goldens of the screens show the icons in both forms, and the fit check runs on every scene in both forms.
- `neptron-ui`: a value row with a label longer than its column wraps the label and keeps the value on the first line.
- `apps/neptron`: `every_setting_that_a_menu_shows_has_an_icon`; `every_row_of_every_real_page_has_an_icon_but_the_data_rows`; `the_scene_fixtures_give_each_row_the_icon_of_the_real_row` (the scene fixtures give an icon by label, and this test holds that table to the real rows); the quick menu order.
- The tier 2 rig gives the run a fixed version (`RIG_VERSION`), so a new version changes no golden of the app.
