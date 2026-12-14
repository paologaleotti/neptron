# Internal resolution of a 3D core

Task T141 of release 0.2. This spec defines how many pixels a GL core draws (its internal resolution), who chooses it, and how the choice meets the other picture rules. `docs/spec/hw-render.md`, section 4, keeps the mechanism (the whole scale `k`, the native size for the picture policy, the frame check). `docs/spec/core-options.md` keeps the pages. This spec gives the rule and the row.

Status: design, decided. The owner answered the questions of section 9 on 2026-12-10.

## 0. The owner's decision (2026-12-10)

- The scaling of the game picture to the screen does not change.
- The internal resolution of a 3D core is native (the resolution of the console) by default, on every display, for every core that has such an option.
- The player can raise it: a row "Internal resolution" in the game options of the system (Settings, under each system), and an override for each game (the Game options page of the quick menu).

This replaces decisions Q3 and Q5 of `docs/spec/hw-render.md`.

## 1. The cores

| Core | Systems | Machines | Option | Native lines | Whole scales that the core offers | Apply |
| --- | --- | --- | --- | --- | --- | --- |
| Beetle PSX HW | `psx` | `pc` | `beetle_psx_hw_internal_resolution` | 240 | 1, 2, 4, 8, 16 (`1x(native)`, `2x`, `4x`, `8x`, `16x`) | live |
| Flycast | `dreamcast`, `naomi`, `atomiswave` | `pc`, `pi4`, `pi5` | `reicast_internal_resolution` | 480 | 1 to 8 (`640x480` to `5120x3840`, each `640k x 480k`); the core also offers sizes that are not whole scales, which NEPTRON never sets | live |

No other core of `data/cores` has an internal resolution table: FCEUmm, Snes9x, Genesis Plus GX, FBNeo and PCSX ReARMed draw in software. PCSX ReARMed has `pcsx_rearmed_neon_enhancement_enable`, a software 2x, which stays owned and off (`docs/spec/core-options.md`, 6.1).

Both cores read the option at each change, so both are `live`:

- Flycast (`shell/libretro/libretro.cpp`, `update_variables`, line 867 at the pinned commit) reads the height after the `x` into `config::RenderResolution` at each `GET_VARIABLE_UPDATE`. The renderer takes the new size at its next frame and calls `SET_SYSTEM_AV_INFO` when the frame grows above the maximum (`retro_resize_renderer`, line 782).
- Beetle PSX HW (`rhi/rhi_lib_gl.c`, `rhi_gl_refresh_variables`, line 7696 at the pinned commit) reads the option in `retro_refresh_variables`, makes new framebuffers at the new scale, and calls `SET_SYSTEM_AV_INFO`. If the frontend refuses that call, the core logs "Couldn't change frontend resolution" and keeps drawing at the new scale. The host accepts it (`docs/spec/libretro-host.md`, "Geometry and timing"), and `docs/spec/hw-render.md`, 3.3, grows the attachments between frames.

## 2. The rule

### 2.1 The value of the player

The setting `display.internal_resolution` holds the value of the player. Values: `native`, `2x`, `3x`, `4x` (the wanted scale `w` is 1, 2, 3 or 4). Default: `native`. Levels: game and system, as `input.pad_type` and `game.resume_on_start`. There is no global level: the owner asked for a value per system with an override per game.

The value of a game wins over the value of its system. With no value at either level, the default `native` holds.

### 2.2 The scale that the core gets

At each pick (2.3), the session gives the core the scale `k`:

1. `k = 1` when the core has no `[internal_resolution]` table.
2. `k = 1` on a CRT and on a TV, at 15, 25 and 31 kHz (decision Q4 of `hw-render.md`; decision A).
3. `k = 1` on a flat panel with the scanlines on (decision Q6 of `hw-render.md`; decision B).
4. Else, on a flat panel: the largest scale `k` of the core's table for which all of these hold:
   - `k <= w`;
   - `k <= INTERNAL_SCALE_LIMIT` (4; decision C);
   - `k <=` the machine limit of the core on this machine class (section 5);
   - `k * native_lines <= L`, where `L` is the number of screen lines that the game lines cover. When the session knows the placement of the picture, `L` is the length of the destination along the axis of the game lines (`dest.h`, or `dest.w` for a picture that turns across the lines), and `native_lines` is the line count of the native picture (the frame over its scale). Before the first placement of a game, `L` is the lines of the largest mode of the panel, and `native_lines` comes from the core data.
   - `k = 1` always qualifies.

So the core never draws more lines than the screen shows of the game. A larger picture than the destination would cost GPU time and would be shrunk by the renderer, which drops lines.

When `w` is a scale that the core does not offer (Beetle PSX HW has no 3x), the largest offered scale below it holds: `3x` gives 2x on Beetle PSX HW. The row never offers such a value (3.2), but a value written by hand can name it.

### 2.3 When the session picks `k`

- At the launch, before `retro_load_game`, as today. The session holds the option value with the other core options.
- At a change of the value of the player in a game (the row of the quick menu). The value is `live` for both cores.
- At a change of the scanline mode, of the monitor or of its class in a game, as today.
- At a change of the placement of the picture in a game (a new mode, a new picture mode, a turn), and once after the first placement of a game.

The session sets the option only when `k` changes. A core that takes the new value draws at it from its next frame. Each pick that gives a `k` below `w` writes one log line with the reason (display class, scanlines, machine limit, picture lines).

## 3. The row

### 3.1 Where it is

- The Game options page of the quick menu: the first row, before the shown options of the core. A change is at the game level. The keep prompt of the quick menu moves it to the system level, as every quick menu change.
- The page of the system in Settings > Systems: after `Controller type`, before the shown options of the core. A change is at the system level.

The row exists for a system whose core of this machine class has an `[internal_resolution]` table and offers at least one scale above 1 on this class after the machine limit (section 5). Else there is no row: a system of a software core, or Dreamcast on a Pi 4 or a Pi 5 while their limit is 1. The Systems panel lists a system that has this row, as it lists a system with a Controller or a shown option. The Game options row of the quick menu is enabled when the page has this row or a shown option.

### 3.2 What it shows

| Item | Text | Limit |
| --- | --- | --- |
| Label | `Internal resolution` | 21 (19) |
| Help of the row | `Native: the lines of the console. Higher: sharper 3D, slower.` | 88 (61), and 2 lines of 34 in portrait |

The values, in menu order: the scales of the core's table from 1 to the smaller of 4 and the machine limit. Beetle PSX HW on the PC: Native, 2x, 4x. Flycast on the PC: Native, 2x, 3x, 4x.

| Value | Label | Detail (the option list) | Help |
| --- | --- | --- | --- |
| `native` | `Native` | `<n> lines` | `The picture of the real console, line for line.` (47) |
| `2x` | `2x` | `<2n> lines` | `Two times the lines of the console. Sharper 3D, more work for the graphics card.` (80) |
| `3x` | `3x` | `<3n> lines` | `Three times the lines of the console. Sharper 3D, more work for the graphics card.` (82) |
| `4x` | `4x` | `<4n> lines` | `Four times the lines of the console. Sharper 3D, more work for the graphics card.` (81) |

`<n>` is `native_lines` of the core data: 240 for PlayStation, 480 for Dreamcast, Naomi and Atomiswave. So the PlayStation list shows 240, 480 and 960 lines, and the Dreamcast list 480, 960, 1440 and 1920 lines. The detail gives lines and not a size, because the width of a PlayStation picture changes with the game (256 to 640 pixels). One label form holds for every core (decision D).

The value column of the row shows the label of the value of the player and its source (`game`, `system`, `default`), as every settings row. It shows the value of the player even when the screen of the moment runs a smaller scale.

### 3.3 Values that this screen cannot show now

The option list shows a value above Native as not available, with a reason, when the monitor of the run or the scanlines decide 1x, or when the panel has too few lines. The player can still not choose it; the value of another level stays as it is.

| Case | Reason | Length |
| --- | --- | --- |
| The monitor of the run is a CRT or a TV | `Native on a CRT or TV` | 21 |
| A flat panel, and the scanlines at the level of the page are on | `Native with scanlines` | 21 |
| A flat panel with fewer lines in its largest mode than `k * native_lines` | `More than screen lines` | 22 |

The reasons fit the 24 characters of `docs/spec/core-options.md`, section 5. In portrait the reason does not fit half the row: a greyed value shows `Not available`, and with the focus on it the help box under the list shows `Not available. <reason>.` A value above the machine limit is not in the list at all: no screen and no setting of this machine makes it possible, so a grey value would only take space.

The session applies the same rule (2.2), and also limits `k` by the lines of the picture on the screen, which the page does not show: a picture mode `2x` on a panel gives 480 lines to a PlayStation game, so the game runs at 2x even with the value 4x.

## 4. The picture

### 4.1 The same picture on the screen at every scale

The picture policy and the scene see the native size: the frame over `k` (`hw-render.md`, 4.1). So the mode, the destination, the crop on the native picture, the picture position and the scanline decision do not depend on `k`. The crop in frame pixels is `k` times the native crop. Only the sampling changes: the filter of the placement holds when the destination is a whole multiple of the scaled crop on both axes, and is sharp bilinear when it is not.

The numbers for a picture mode that gives the largest whole multiple `m` of the native lines, a centred picture with no picture position offset, a PlayStation crop of 320x240 and a Dreamcast crop of 640x480, both 4:3. `x, y, w, h` is the destination; "per texel" is the screen lines for one line of the core's frame.

| Panel | Game | `m` | Destination | `k = 1` | `k = 2` | `k = 3` | `k = 4` |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1920x1080 | PlayStation | 4 | 320, 60, 1280, 960 | 4, nearest | 2, nearest | not offered | 1, nearest |
| 1920x1080 | Dreamcast | 2 | 320, 60, 1280, 960 | 2, nearest | 1, nearest | runs at 2 | runs at 2 |
| 2560x1440 | PlayStation | 6 | 320, 0, 1920, 1440 | 6, nearest | 3, nearest | not offered | 1.5, sharp bilinear |
| 2560x1440 | Dreamcast | 3 | 320, 0, 1920, 1440 | 3, nearest | 1.5, sharp bilinear | 1, nearest | runs at 3 |
| 3840x2160 | PlayStation | 9 | 480, 0, 2879, 2160 | 9, nearest | 4.5, sharp bilinear | not offered | 2.25, sharp bilinear |
| 3840x2160 | Dreamcast | 4 | 640, 120, 2559, 1920 | 4, nearest | 2, nearest | 1.33, sharp bilinear | 1, nearest |

The width is the destination height times the aspect of the core in thousandths (1333 for 4:3), to the nearest pixel, and the picture is centred with the half pixel to the left. So 2160 lines give 2879 pixels (2879.28) and 1920 lines give 2559 (2559.36), one less than an exact 4:3; 960 and 1440 lines give 1280 and 1920. The screen simulator measures these destinations (`ps1_320-panel_*`, `docs/spec/screen-simulator.md`). "Not offered": Beetle PSX HW has no 3x. "Runs at": `k * native_lines` is above the lines of the destination, so 2.2 takes the largest scale that fits. The destination is the same in each row at every `k`. A picture mode with a fraction (Fit) has the same destination at every `k` too, with sharp bilinear at every `k`.

### 4.2 Scanlines on a panel

Scanlines on a flat panel take 1x (decision Q6 of `hw-render.md`, rule 3 of 2.2). The scanline pattern of the renderer has the period of the destination lines over the frame lines, so at `k` above 1 it would follow the lines of the core's frame and not the lines of the console. Scanlines that follow the native lines at any `k` are a later renderer task (decision B), not part of 0.2.

### 4.3 A CRT and a TV

A CRT and a TV always take 1x, at 15, 25 and 31 kHz. The mode carries the native lines (each line once at 15 kHz, each line twice at 31 kHz), so a larger frame has no place on the tube: the renderer would shrink it, and a line of the tube would mix several lines of the core. The mission is an accurate, sharp picture on a CRT. A 2x frame of a 240-line game on a 480-line 31 kHz mode would put one core line on each tube line, sharper 3D but not the picture of the console and with no room for scanlines between the console lines. So no CRT class gets a raised scale (decision A).

### 4.4 Screenshot and save state picture

- The game stage of a screenshot (`neptronctl screenshot`) and `Session::last_frame()` give the frame as the core drew it: `k` times the native size. The read-back buffer of `hw-render.md`, 3.6, has the size of the largest frame that a read asked for: it grows at the first read request after the frame grows, never in a steady frame and never at a pick.
- The picture of a save state stays 64 by 48 pixels (`docs/spec/save-states.md`, section 3): the last picture scaled to that box by nearest pixel. The scale changes which texels the box takes, not its shape or its framing.

### 4.5 A game that is too slow

A raised scale costs GPU time, about `k * k` times the pixels of native. When the speed notice of `docs/spec/pacing-audio.md` ("The speed notices") shows while the game runs at a `k` above 1, its text names the setting:

`This game runs at {p}% speed. Lower Internal resolution in Game options.` (72 characters at 100 %)

At `k = 1` the text stays `This game runs at {p}% speed. This machine is too slow for it.` This is a choice of text in the app, with the rule of when a speed notice shows from T142. NEPTRON does not lower the scale by itself.

## 5. The machine limit

The core data gives the largest scale for each machine class, in the `[internal_resolution]` table: `machine_max`, a table from a class (`pc`, `pi3`, `pi4`, `pi5`) to a whole scale from 1 to 16. A class with no entry has no machine limit, only `INTERNAL_SCALE_LIMIT`.

- The limit caps the list of the row (3.2) and the rule (2.2). It cannot raise the default: the default is native everywhere.
- It is not a `[machine.<class>]` value. Those tables hold core option values, and the internal resolution key is owned (`core-options.md`, 3.1), so they cannot name it.
- The values for 0.2: Flycast `machine_max = { pi4 = 1, pi5 = 1 }` until the bench measures a Dreamcast 3D game at 2x on each board (`docs/hardware-checklist.md`). Beetle PSX HW runs on the PC only and needs no entry. With 1 there is no row on that class (3.1). The Pi 5 has the same limit as the Pi 4 (decision E).

The `Machine` of the session (PC or Raspberry Pi from the build target) goes. The limit comes from the machine class of the run (`Runtime::machine`, `core-options.md`, section 4).

## 6. Migration

A machine that ran 0.1 or an earlier 0.2 build has no `display.internal_resolution` value in any settings file. The schema default `native` holds, so every GL core draws at native on every display. No file is written for it.

On a PC with a flat panel this is a change that the player can see: an earlier 0.2 build raised the scale by itself (up to 4x for PlayStation on a 1080p panel). After the update the 3D picture is native and softer at the same size, until the player raises the value. The release task copies this line into the release notes of 0.2:

> 3D games (PlayStation, Dreamcast, Naomi, Atomiswave) now draw at the resolution of the console on every screen. On a flat panel of a PC the 3D picture is softer than in earlier 0.2 builds, at the same size. To make it sharper, set Internal resolution in Settings > Systems, or in Game options of the quick menu for one game.

A `[core.<core id>]` value for the internal resolution key in a settings file stays ignored with its log line (`core-options.md`, 3.5): the key is owned.

## 7. Work packages

Each package is one branch, mergeable alone, with its gate. Order: P1 and P2 in parallel, then P3, then P4 and P5 in parallel, then P6.

| # | Package | Owns | Tests | Gate |
| --- | --- | --- | --- | --- |
| P1 | Setting: the schema entry `display.internal_resolution` (values, default `native`, levels game and system, live, label and help) | `crates/neptron-settings` | The entry, its levels, a refused value, a global value refused, the default with no file | T1 |
| P2 | Core data: `machine_max` and `apply` (default `live`) in `[internal_resolution]`, append-only in format 1; the Flycast entry; the README text of the key (the rule of this spec in place of the old one) | `crates/neptron-library`, `data/cores` | Parser: each new key, each refused form (a class that is not known, 0, above 16, an `apply` that is not known); the data tests of both core files | T1 |
| P3 | Rule: a pure `internal_scale` with the inputs of 2.2 in place of `Machine`; `ScaleRule` keeps `w`, the machine limit and the last `L`; `Session::set_internal_resolution`; a pick at a change of the placement; the log line of 2.3 | `crates/neptron-session`, `crates/neptron-video` | Unit tests of each step of 2.2 and of each table row of 4.1 (`k` and the destination); session tests with the GL test core: native by default on a panel; `3x` reaches the core (its option log line, then frames of 3 times the size); a CRT and scanlines give 1x; a live change in a game; a pick after a mode change; the same destination at 1x and 3x | T2 with the GL test core |
| P4 | Pages: the row on the Game options page and on the page of the system (3.1, 3.2), the reasons of 3.3, the live apply in a game, the Systems panel, the speed notice text of 4.5 | `apps/neptron`, `crates/neptron-ui` | App tests through the rig: the row at each level, a quick menu change that reaches the core, the keep prompt, no row for a software core and on a class with limit 1, each reason; scenes with goldens of the page in landscape and portrait and of the option list with a value not available; the crawler reaches the row on both pages and the schema entry; the scene of the longest speed notice at 320x240 | T2 |
| P5 | Screen simulator: a GL source at a whole scale (`--set display.internal_resolution=3x`), and stored cases on a 1080p, a 1440p and a 4K panel that prove the same destination and the same glass at 1x and 3x (the shape card of the test core, not noise) | `crates/neptron-testkit` (not in the owns of T141 today: the orchestrator adds it) | The stored cases and their goldens | the screen gate |
| P6 | Real cores: the core trace in the guest of Flycast and Beetle PSX HW at 1x and 2x (the option value, the frame size, `SET_SYSTEM_AV_INFO` after a live change); hardware checklist lines for the PC cost at 4x and the Pi 4 and 5 at 2x | `tests/traces`, `docs/hardware-checklist.md` | core-trace | core-trace; needs-hardware |

P3 changes the test `a_pc_panel_takes_the_largest_whole_internal_resolution` of `crates/neptron-session/tests/integration/gl.rs`: its behaviour is gone, so the test becomes `a_pc_panel_takes_the_value_of_the_player` with a test that a panel with no value takes 1x. This is a change of behaviour that the owner decided, not a weaker test.

The other specs that state the old rule change with P2 and P3: `docs/spec/playstation.md` (the table of machines, "up to 4x on a panel") and `docs/spec/dreamcast.md`, 4.3.

## 8. Choices made here (not for the owner)

- A NEPTRON setting `display.internal_resolution` and not a user value of the core option in `[core.<core id>]`. The values `native` to `4x` mean the same for every core, so a value survives a change of core, and the schema gives the crawler, the levels and the default. The core option key stays owned.
- Fixed row keys outside the places of the shown options, so the keys of the shown options do not move: `GAME_OPTION_KEY_FIRST + 0xFFFF` on the Game options page, and the last key (`0xFF`) of the block of each system on its page.
- The limit by the lines of the picture (2.2, `L`): a scale that the screen cannot show costs GPU time and gives no sharper picture.
- `machine_max` in the `[internal_resolution]` table and not a new table.
- `apply` in the `[internal_resolution]` table, default `live`, so a later core that takes its scale at load gets the restart notice of `core-options.md`, 3.3.
- The read-back buffer grows at the first read request after the frame grows, not at the launch for 4x and not at a pick: a game at native, or a game that nobody reads back, keeps the memory of native.

## 9. Questions for the owner

**Decision: Owner, 2026-12-10: the recommendation of every question, A to F.**

- A (a): a CRT and a TV always take native. The values above Native show as not available with `Native on a CRT or TV`.
- B (a): scanlines on a flat panel take native in 0.2. The values above Native show as not available with `Native with scanlines`. Scanlines that follow the console lines at any scale, (c), are a later task.
- C (a): the highest value of the row is 4x, on every core and screen.
- D (a): the labels are `Native`, `2x`, `3x`, `4x`, with the lines in the detail.
- E (a): the Pi 4 and the Pi 5 take native only and show no row, until the bench measures 2x on each board.
- F (a): the speed notice at a raised scale names the setting.

The questions as they were asked:


**A. Internal resolution on a CRT and a TV.**
- (a) Native always. The values above Native show as not available with `Native on a CRT or TV`.
- (b) Native always, and the row is hidden while the monitor of the run is a CRT or a TV.
- (c) On a 31 kHz CRT, a 240-line game can take 2x: one core line on each tube line.
- (d) Any value, shrunk to the lines of the mode.
- Recommendation: (a). The tube shows the console lines; (a) keeps the value of the player visible for a machine that also drives a panel.

**B. Scanlines on a panel with a raised value.**
- (a) Scanlines on take native. The values above Native show as not available with `Native with scanlines`.
- (b) A raised value turns the scanlines off, and the scanline row says so.
- (c) The scanlines follow the console lines at any scale: a later renderer task.
- Recommendation: (a) for 0.2, (c) as a task for later.

**C. The highest value of the row.**
- (a) 4x on every core and screen.
- (b) Up to what the lines of the panel hold, up to the highest whole scale of the core: 8x for PlayStation and 4x for Dreamcast on a 4K panel.
- Recommendation: (a). 4x of 240 lines fills a 1080p panel; above it the cost grows by `k * k` on an Intel GPU that is not measured.

**D. The labels of the values.**
- (a) `Native`, `2x`, `3x`, `4x`, with the lines in the detail (`480 lines`).
- (b) A size in the label, `Native (640x480)`, `2x (1280x960)`, for a core with a fixed width (Flycast), and (a) for the rest.
- Recommendation: (a). One form for every core; a PlayStation picture has no fixed width; a label fits 14 characters.

**E. The Pi 4 and the Pi 5.**
- (a) Native only, and no row, until the bench measures 2x on each board.
- (b) A 2x value on the Pi 5 now.
- Recommendation: (a).

**F. The text of the speed notice at a raised value (4.5).**
- (a) `This game runs at {p}% speed. Lower Internal resolution in Game options.`
- (b) The text of today, with no hint.
- Recommendation: (a).
