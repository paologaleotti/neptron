# Picture position and width

This spec makes exact the owner's decisions of OP-123 for task S08 (2026-11-30). The player moves the picture on a CRT and makes it narrower or wider. A CRT does it by the timing of the line alone, and every mode still goes through `neptron_safety::validate`. `neptron-safety` does not change.

## 1. The owner's decisions

1. Three levels add: the picture gets the sum of the global value (the monitor), the system value and the game value.
2. Two places with the same controls: Settings > Display > "Picture position" on the grid pattern, for the global level; "Picture position" in the quick menu on the live game picture, for "This game" or "This system".
3. The D-pad moves the picture. The shoulder buttons make it narrower (L) or wider (R). Accept stores. Back restores. "Reset" sets the level to zero. The screen shows plain numbers: `H +3  V -1  Width +2`.
4. The vertical step is one line. The horizontal step and the width step are fixed steps of time of about 0.5 % of the width, so a step looks the same in each game width.
5. Each press applies at once. At the limit of the monitor profile the control stops with "Limit of this screen". There is no "Keep this picture?" prompt.
6. Each CRT profile (15, 25 and 31 kHz) gets position and width. A composite TV gets position only. On a flat panel the row is disabled with a short reason.
7. The global value applies to each mode on that monitor, the menu included. The system and game values apply only to their picture.
8. The global value is stored per monitor profile. The system and game values are stored with the other system and game settings.

The width changes the timing of the line and never scales the picture: each game pixel keeps a whole number of mode pixels. There is no vertical size.

## 2. The model

**The values.** Each level holds three integers in steps: `h` (positive: to the right), `v` (positive: down) and `width` (positive: wider). Each level value is in `-20..=20`. The sum of the three levels on each axis is held to `-20..=20` (`PICTURE_STEPS_MAX`). The policy reads the sum in `PolicySettings::picture` (`PictureAdjust`).

**The unit of a step.**

- Vertical: one scan line. In an interlaced mode that is two vertical units of the modeline (one unit is half a scan line), so the field order stays.
- Horizontal and width: `PICTURE_STEP_PER_MILLE` (5) thousandths of the nominal picture time of the range, `h_step_ps`. The nominal picture time is the shortest line of the range (`1 / h_max`) less its nominal front porch, sync and back porch. The step does not depend on the game width or on the mode width.
- TV: 4 samples of the 720-sample line per horizontal step (`TV_POSITION_STEP_SAMPLES`, 0.5 % of 704 samples is 3.5), one line per vertical step.

| Preset | Line at `h_max` | Nominal picture time | One step |
| --- | --- | --- | --- |
| `generic_15` | 63.492 µs | 48.792 µs | 243.96 ns |
| `arcade_15` | 61.728 µs | 47.028 µs | 235.14 ns |
| `pc_31_120` | 31.646 µs | 24.939 µs | 124.69 ns |

**From the sum to the modeline (CRT).** The step runs in `Ask::call` (`policy/solve.rs`) on each candidate, after the console step of `docs/spec/console-line-width.md` (or after `whole_khz` where that step does not apply), on every CRT range: 15, 25 and 31 kHz. It is one code path with the console step (`picture::adjusted` calls `console_line`):

1. Width: the target active time is the active time of the mode plus `width` steps. The console step finds the whole-kHz pixel clock and the total that give `hactive` pixels that time, at the line rate and the field rate of the mode (within `REFRESH_MATCH_MHZ`). `hactive` and `vactive` do not change, so the placement of the game does not change: a game pixel keeps its whole number of mode pixels. The centre of the picture after the sync edge keeps its time.
2. Horizontal position: the centre of the picture after the leading edge of the sync moves by `h` steps (later is to the right). The sync keeps its time.
3. Each horizontal porch keeps at least 90 % of its nominal time and the sync at most 110 %, as in the console step. These are the rules of the validator, or tighter.
4. Vertical position: the vertical sync moves inside the vertical blank by `v` scan lines (earlier is down). The vertical total, the active lines and the sync length do not change. Each vertical porch keeps the shortest time of the validator: 90 % of the nominal time, or the nominal time less one line if that is shorter.

**The limits.** No axis goes past a porch floor. Wider is limited by both porch floors (the clamp of the console step). Narrower has no floor: a longer blank is safe, and the limit is `PICTURE_STEPS_MAX`. The position is limited by the porch that gets shorter. The limits depend on the mode, because Switchres and the console step give each mode its own porches. Measured on a SNES game (256x224 at 60.099 Hz, `intel_gen9`), the most steps from 0:

| Preset | Console timing | Left | Right | Down | Up | Wider | Narrower |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `generic_15` | SNES, 47.68 µs | 6 | 4 | 8 | 9 | 11 | 20 |
| `arcade_15` | SNES, 47.68 µs | 7 | 4 | 8 | 9 | 11 | 20 |
| `generic_15` | none | 3 | 1 | 8 | 9 | 4 | 20 |
| `arcade_15` | none | 3 | 1 | 8 | 9 | 4 | 20 |
| `pc_31_120` | none (2x, 448 lines) | 3 | 1 | 20 | 20 | 3 | 20 |

A Neo Geo game on `generic_15` is at the porch floors already (`ConsoleWidth::Clamped`): it gets no wider. A 240-line mode on `generic_15` (an NES game, the menu) has a vertical blank of 22 lines and keeps about one line of room each way: the vertical floors of the validator leave no more. A 31 kHz mode, whose blank is longer in lines, has the 20 steps of `PICTURE_STEPS_MAX` up and down. The dynamic super width can take another whole multiple of the width at the clock of a width step; the game stays pixel exact.

**A sum outside the limits of another mode.** The sum is stored as it is. A mode that cannot reach it gets the nearest value its porches allow, on each axis: the mode is clamped and never refused. `Proposal::picture` (`PictureOutcome`) holds the sum it asked (`asked`) and the steps it got (`got`, rounded to the nearest step).

**TV.** A TV mode is one of the two fixed modes of its standard, and the validator takes only those, field for field. So a TV does not change the timing: the policy moves the placement of the game inside the 720 samples and the active lines, in whole steps, as far as the picture stays inside the active area. The width is not adjusted (`asked.width` is 0). The UI canvas of the menu moves by the global value in the same way (`tv_rect`).

**Flat panel.** The policy ignores the values (`PictureOutcome` of zeros).

## 3. Where the values are stored

- Global level: a new file per monitor profile, `config/monitors/<profile id>.toml` under the settings root (`Storage`, `Target::Monitor`). It has the format of the other settings files (`schema_version = 1`, TOML, append-only, written as temp file, fsync, rename) and holds only the `[display]` keys below. The profile id is the id of the active profile: a preset (`generic_15`), a TV standard (`tv_ntsc`) or an EDID profile. A 60 Hz game on a PAL TV runs on the `pal_60` modes, but the TV is the `pal` TV: its global value is the value of the profile of the TV setting.
- System and game levels: the keys in `systems/<system>.toml` and `games/<system>/<game>.toml`.

| Key | Type | Levels | Default |
| --- | --- | --- | --- |
| `display.picture_h` | integer `-20..=20` | game, system, global (the monitor file) | 0 |
| `display.picture_v` | integer `-20..=20` | game, system, global (the monitor file) | 0 |
| `display.picture_width` | integer `-20..=20` | game, system, global (the monitor file) | 0 |

The keys are expert keys of the schema: no plain row shows them, and the "Picture position" screens set them. A value of these keys in `global.toml` is not read: the monitor file holds the global level. A level value of 0 is removed from its file.

## 4. The screens

**Settings > Display.** A row "Picture position" after "Grid pattern". It opens the position screen at the global level, on the grid pattern (`pattern/grid` with no caption). The centre plate of the pattern shows only when it does not overlap the caption box of the screen. On a flat panel the row is disabled.

**Quick menu.** A row "Picture position" after "Video". It opens a choice "This game" or "This system", then the position screen at that level on the game picture: the UI frame holds only the rows of the caption box (`Screens::ui_band`, `SceneInputs::ui_band`), so the game shows around it. The core is paused, as under every page of the quick menu, and each press shows on the paused picture. A and B go back to the choice. On a flat panel the row is disabled.

**The position screen.** One caption box, the width of the safe area, its bottom 16 px above the bottom of the safe area, so the dashed frame of the safe area stays in sight under it, four lines:

| Line | Text |
| --- | --- |
| Title | `Picture position: this screen`, `Picture position: this system` or `Picture position: this game` |
| Values | `H +3  V -1  Width +2` on a CRT, `H +3  V -1` on a TV. Each number is the value of the level, with its sign (`0` has none) |
| Help 1 | `D-pad: move  L/R: width` on a CRT, `D-pad: move` on a TV, or `Limit of this screen` after a press that stopped |
| Help 2 | `A: store  B: back  X: reset` |

Texts of the rows:

| Place | Label | Value | Reason when disabled (24 characters at most) |
| --- | --- | --- | --- |
| Settings > Display | `Picture position` | none (a row that opens a screen) | `Not used on a flat panel` |
| Quick menu | `Picture position` | none | `Not used on a flat panel` |
| Quick menu choice | `This game`, `This system` | none | none |

**The controls.**

| Button | What it does |
| --- | --- |
| Left, Right | `h` of the level minus or plus one, applied at once |
| Up, Down | `v` of the level minus or plus one, applied at once |
| L, R | `width` of the level minus or plus one, applied at once (CRT only; nothing on a TV) |
| X | Reset: the three values of the level become 0, applied at once |
| A | Store the values of the level in its file, and close the screen |
| B | Restore the values that the file holds, apply them, and close the screen |

A press applies to the picture only. Nothing is written before A. A press stops, and the help line shows `Limit of this screen`, when the new value of the level is outside `-20..=20`, when the sum does not change, or when it asks more steps from 0 on that axis and the mode stops short on that axis (`press_stops`). A press back towards 0 always applies. The next press that applies removes the limit text.

## 5. The cases

Policy (`tests/integration/policy_picture.rs`, `policy/picture/tests.rs`):

- The levels add, and the sum is held to 20.
- The steps per preset (the table of section 2) and the limits per preset (the table above).
- A width step keeps the centre within two pixels and the placement; a position step keeps the active time within one pixel; a vertical step keeps the line.
- A sum past every limit gives a mode at its limits on every preset, never no mode.
- The Neo Geo at the floors gets no wider; the wide mode keeps its width; an interlaced mode moves by two units.
- A TV moves the placement and has no width; a panel is unchanged.
- Property: every adjusted proposal on every preset passes the validator wherever the proposal with no adjustment passes, and keeps its placement and a whole-kHz clock.

Simulator: a case with each axis set by `--set`, the picture moved and widened by the pinned amount; a case at the limit; a width that scales the pixels instead of the timing fails the gate (uneven columns); a position step that changes the width fails the gate.

## 6. Bench

`docs/hardware-checklist.md` gets one line per screen class: a 15 kHz CRT, a 31 kHz CRT and a composite TV. Each line checks that the picture moves by the expected amount, that the width changes with no uneven columns, and that the monitor keeps its sync at each limit.
