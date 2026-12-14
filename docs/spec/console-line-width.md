# The console's width on a 15 kHz RGB monitor

This spec makes exact the owner's decisions of OP-122 for task T104 (2026-11-30). On a 15 kHz CRT, a console or a known arcade board gets the active time of the real hardware. Before T104 the preset set it: `generic_15` gave 48.86 µs of picture on a 63.56 µs line, where a PlayStation, SNES or Mega Drive draws 47.68 µs. Research and sources: `target/orchestrator/t104-research.md` of the main checkout. Every mode still goes through `neptron_safety::validate`, and `neptron-safety` does not change.

## 1. The owner's decisions

1. The width only: the centre of the picture stays where the mode of Switchres puts it, until a bench measure.
2. Every CRT range below 20 kHz. The TV output (composite), ranges of 20 kHz or more and panels do not change.
3. A wider system gets its real width inside the limits of the preset: the porches go down to 90 % of their nominal time. Where that limit stops the width, the gate accepts the value by name, as the limit of the preset.
4. No user switch. Automatic fall-back to the mode of Switchres (section 5).
5. The timing belongs to the board, not the folder: a Neo Geo set gets the same mode from `neogeo` and from `arcade`. CPS-1 and CPS-2 are in T104.
6. No value per game or per system in code: the values are data.
7. A width in play whose active time differs by more than 1 % from the first width (Saturn 352 against 320) waits for that system.

## 2. The calculator

The policy corrects the Switchres mode (`crates/neptron-modeline/src/policy/console_line.rs`). The other option, a horizontal builder in Rust that replaces the Switchres horizontal timing, lost: it moves the centre by up to the 8-pixel shift of `whole_khz`, which the owner deferred, and it needs an ADR. The correction needs no ADR: no contract, safety rule, dependency rule or licence changes, and ADR 0003 holds because the line rate stays.

The step runs in `Ask::call` (`policy/solve.rs`) after `onto_line_band`, in place of `whole_khz`, so the GPU floor checks (`at_floor`, `dynamic`, `wide`) see the final clock:

1. Target clock: `dot_clock_hz x hactive / frame_width`, or `hactive x 10^9 / active_ns`. `hactive` stays (native, multiple, fixed or wide 1280 and 1536).
2. Line rate, field rate and vertical totals stay. For each `htotal` near `target / line_rate`, the whole-kHz clocks next to `line_rate x htotal`. Each candidate keeps the ranges where Switchres keeps them, and its field rate within `REFRESH_MATCH_MHZ` of the Switchres field rate. Rank: inside the ranges, then a field rate within 1 mHz of the Switchres rate, then the error of the active time, then the field rate error.
3. The sync keeps the Switchres time. The centre of the picture after the leading edge of the sync keeps the Switchres time.
4. Each porch and the sync keep at least 90 % of the nominal time of the range, and the sync at most 110 %, as `whole_khz` does. A porch at its floor moves the picture by the least amount that keeps it. When the blank cannot hold both floors, no `htotal` with a longer active time exists: the result is the longest active time the floors allow (the clamp).

The result is in whole kHz (ADR 0009), so `whole_khz` does not run after it. One pixel of `htotal` is 1/427 of the line at worst (native 320 on the Raspberry Pi 5, no clock floor). On an output with a pixel clock grid (the DPI of a Pi 3 and 4) the clock is fixed to the grid: the active pixels carry the console time at the grid clock, and the total keeps the field rate (`docs/spec/rgb-boards.md`, section 5.5).

Each proposal carries `ConsoleWidth`: the console's time with the active time it got, or the clamp with both times, or the mode of Switchres with the reason (section 5).

## 3. The data

A CPS board has no folder, so the timing is not a key of `data/systems`. `data/timing/` holds one file per video hardware. `neptron-platform` embeds and checks them (`Timings::builtin`), as it does `data/hardware/matrix.toml`; the app and the screen simulator already depend on it. `data/timing/README.md` gives the keys, the units and the sources. Format 1, append-only, unknown keys refused:

| Key | Type | Meaning |
| --- | --- | --- |
| `format` | integer | `1` |
| `name` | string | Name in the gate table |
| `systems` | list of system ids | Console folders that use it |
| `boards` | list of strings | `board` values of the arcade index (FBNeo `sourcefile`) that use it |
| `line_mhz` | integer, optional | Line rate when it is not that of the standard (Neo Geo, CPS: 15 625 000). The gate reference reads it |
| `[[active]]` | table | One row per clock |
| `active.region` | `ntsc`, `pal`, `any` | A game of 55.067 Hz or less takes a `pal` row, other games an `ntsc` row; `any` serves both |
| `active.widths` | list of integers, optional | Frame widths at this clock; no key for every width |
| `active.dot_clock_hz` | integer | Active time = width / clock |
| `active.active_ns` | integer | One active time for every width |
| `active.source` | string | The source, and what is not verified |

A row has exactly one of `dot_clock_hz` and `active_ns`. A system id or a board in two files is an error.

**Format 2** (section 8) adds one key, for hardware that sends the same frame width at two clocks:

| Key | Type | Meaning |
| --- | --- | --- |
| `active.output` | `15khz`, `31khz` | The scan that the hardware sends with this row. `15khz`: a TV output, read on a TV and on a CRT below 20 kHz. `31khz`: a VGA output, read on a CRT range that holds the VGA line (31.469 kHz) for a mode at that line, from 31.2 kHz up to, not including, 31.7 kHz (section 8.4), and by the screen simulator on a panel. No key: `15khz` |

A format 1 file refuses the key, so every row of a format 1 file is a `15khz` row, as before. A file has at least one `15khz` row. The policy reads the `15khz` rows exactly as it reads a format 1 file. The other files stay at format 1 and do not change.

Files: `nes`, `snes`, `megadrive`, `playstation` (`systems = ["psx"]`, before its system file), `neogeo` (`boards = ["neogeo/d_neogeo.cpp"]`), `cps` (`boards = ["capcom/d_cps1.cpp", "capcom/d_cps2.cpp"]`).

**One table for product and gate.** `neptron-types` holds `ConsoleTiming`, the rows that the policy reads, with its pure lookup by width and rate. The app puts the game's timing in `PolicySettings::console`. The screen simulator reads the same embedded files for its reference (b) (`screen/consoles.rs` keeps no table), and each of its sources resolves with `Timings::for_game`, the function of the app.

**The wide mode.** It takes the time of the first width of `widths`, and every width shares it at its factor. PlayStation 368 is 368 / 7 670 454 Hz = 47.98 µs, 0.6 % from 47.68 µs, inside the 1 % of the gate.

## 4. The board rule

`Timings::for_game(system, board, boards_folder)`: a folder of boards (`runs_arcade_boards`: `arcade`, `neogeo`) gives no timing itself; the set's `board` gives the file. A console folder gives the file by its system id. The app reads the board of the set from the arcade index file at the launch (`arcade::board_of`, a scan of the lines of the file, no full parse). Data of the DAT of the pinned FBNeo commit `d7450cf`, read on 2026-11-30:

| Board (`sourcefile`) | Sets | Frames | `romof` |
| --- | --- | --- | --- |
| `neogeo/d_neogeo.cpp` | 707 | 539 at 304x224, 161 at 320x224, 6 vertical | 703 chain to `neogeo`; the PCB sets `ms5pcb`, `svcpcb`, `svcpcba`, `kf2k3pcb` have none |
| `capcom/d_cps1.cpp` | 436 | 419 at 384x224, 17 vertical | none |
| `capcom/d_cps2.cpp` | 418 | 404 at 384x224, 14 vertical | none |
| `capcom/d_cps2_custom.cpp`, `cps3/d_cps3.cpp` | 13, 63 | mixed | none; no timing |

So the key is `board`, not `romof`: it covers the PCB sets and CPS. CPS-1 and CPS-2 draw 384 pixels at 8 MHz (MAME `cps1.h`: 16 MHz / 2, 512 per line): 48.00 µs. The value comes from MAME constants, with no measure.

## 5. The limits and the fall-back

**Limits.** The longest active time is `line - 0.9 x (front + back) - sync`. A shorter target has no limit: a longer blank is safe.

Neo Geo, line rates from simulator runs before T104, against 304 px = 50.67 µs and 320 px = 53.33 µs:

| Preset | Line µs | Before µs | Limit µs | 304 | 320 |
| --- | --- | --- | --- | --- | --- |
| `generic_15`, `arcade_15`, `h9110`, `k7000` | 63.77 | 49.07 | 50.07 | 50.07: -1.2 % (before -3.2 %) | 50.07: -6.1 % (before -8.0 %) |
| `ntsc` (RGB preset) | 63.68 | 52.78 | 53.40 | exact (before +4.2 %) | exact (before -1.0 %) |
| `pal` (RGB preset, 50 Hz) | 64.10 | 52.10 | 52.83 | exact | -0.9 % |
| `d9200`, `d9400`, `d9800`, `m3129` | 65.50 | 51.90 | 52.79 | exact | -1.0 % |
| `ms2930`, `r666b` | 64.50 | 50.11 | 51.07 | exact | -4.2 % |
| `ms929` | 64.50 | 49.04 | 50.11 | -1.1 % | -6.0 % |

N64 (52.59 µs NTSC, 51.55 µs PAL), for when it comes: `generic_15` 50.24 µs (-4.5 %) and 50.19 µs (-2.6 %); exact on the `ntsc` and `pal` RGB presets.

A 47.68 µs console is never clamped. On a short-blank preset the change is large: a console picture was +10.7 % wide on `ntsc`, +9.3 % on `pal`, +8.8 % on `d9800`, +13 % on `pstar`.

**Fall-back** to the mode of Switchres, unchanged, with its reason (`ConsoleWidth::Switchres`):

1. `NoTiming`: no timing for the game (the system is in no file; the set is not in the index; its board is in no file).
2. `NotFifteenKhz`: the range of the mode is 20 kHz or more, and the game has no `31khz` row or the mode is not at the VGA line (section 8.4). A TV and a panel never reach the step.
3. `NoRow`: the frame width has no row (the 348-pixel Mega Drive overscan frame).
4. `Turned`: the frame is turned for the screen, so the mode line is not the board line; or the shape is wider than the frame (a border), so the mode does not map the frame alone.
5. `NoMode`: no `htotal` keeps the rules of step 2 and 4.

The step keeps every rule that the validator checks for the horizontal timing and leaves the vertical timing as Switchres gave it, so a property test proves that the validator takes each corrected proposal wherever it takes the mode of Switchres.

## 6. The cases

Changed:

- The 16 "tube model" console cases on `generic_15` and `arcade_15` that judge against the console lose the accepted value and pass within 1 %. Their `PINNED` fill across goes down; their `PINNED` centre does not move by more than 0.3 %, the test of "width only".
- A case whose error is also vertical keeps a `TUBE_MODEL` value with its new number, after a person looks at it.
- `ddonpach-*`, `pwrinst2-*` and `rtype` (no timing) do not change.

New: Neo Geo on `generic_15` from the `neogeo` and the `arcade` folder (equal modes, accepted at the limit of the preset), Neo Geo 320 on `generic_15`, the `ntsc` and `pal` RGB presets, CPS-2 on `generic_15`, and the fall-back `rtype-generic_15`.

Policy tests: a property test over every 15 kHz preset and every row (each proposal validates, porches at least 90 %, the Switchres sync, the Switchres centre, the active time within 0.3 % or at the clamp); a plan with no timing is equal to the plan before T104; the wide modes keep their factors.

## 7. Bench

`docs/hardware-checklist.md` has the lines: the width against a real console on one 15 kHz monitor, the centre measure for the position task, and the edges of a Neo Geo game on `generic_15` with the porches at 90 %.

## 8. Dreamcast, Naomi and Atomiswave (T138)

The owner (2026-12-10): the most accurate picture possible on 15 kHz and on 31 kHz. `docs/spec/dreamcast.md`, section 4, has the frames that the core sends and the cable rule. This section gives the video timing of the hardware and how NEPTRON uses it.

### 8.1 Sources

- F: Flycast at the pin of `docs/spec/dreamcast.md` (commit `5aa091fd`). `core/hw/pvr/spg.cpp`: `PIXEL_CLOCK` is 27 MHz, and `CalculateSync` takes `PIXEL_CLOCK / (FB_R_CTRL.vclk_div ? 1 : 2)`. `core/hw/pvr/pvr_regs.h`: `SPG_LOAD.hcount` and `vcount` are 10 bits, `FB_R_CTRL.vclk_div` is bit 23, `VO_CONTROL.pixel_double` is bit 8. `core/hw/pvr/pvr_regs.cpp`: the reset value of `SPG_LOAD` is `0x01060359` (858 clocks, 263 lines). `core/build.h`: `SH4_MAIN_CLOCK` is 200 MHz.
- K: KallistiOS, `kernel/arch/dreamcast/hardware/video.c` at commit `60229d9c`: the table `vid_builtin` of the video modes, and `vid_set_mode_ex`, which sets bit 23 of `FB_R_CFG_1` (`FB_R_CTRL`) for the VGA cable only.
- M: MAME at commit `ff00703a`. `src/mame/sega/naomi.cpp`: Naomi 1, Naomi GD-ROM, Naomi 2 and Atomiswave are one machine base (`naomi_aw_base`) with the `POWERVR2` device ("CLX2/HOLLY"), and the Naomi video connector is "RGB Video Output @ 15kHz or 31.5kHz", with a 31 kHz DIP switch. The file gives no video frequency, connector or switch for the Atomiswave board: a 31 kHz output of the Atomiswave is UNVERIFIED. `src/mame/sega/powervr2.cpp`: the clocks of `update_screen_format` (26 944 080, 13 458 568 and 13 462 800 Hz) are not used here: the device has no clock ("FIXME: set clock so we can have a change of implementing proper timings").
- B: ITU-R BT.601: 13.5 MHz sampling, 858 samples per line on the 525-line system and 864 on the 625-line system, 720 active samples, and the 4:3 picture of 704 samples that the TV model of the screen simulator uses.

### 8.2 The timing

The pixel clock is 27 MHz on the VGA output and 13.5 MHz on the TV outputs (F, K). One frame pixel is one clock, or two with `pixel_double` (a 320-pixel frame). So a frame of 640, or of 320 doubled, takes 640 clocks of the line.

| Output | Clock | Clocks per line (K) | Line rate | Lines | Field rate | Active of 640 clocks |
| --- | --- | --- | --- | --- | --- | --- |
| NTSC 480i | 13.5 MHz | 858 | 15 734.27 Hz | 525, interlaced | 59.940 Hz | 47.407 µs of 63.556 µs |
| NTSC 240p | 13.5 MHz | 858 | 15 734.27 Hz | 263 | 59.826 Hz | 47.407 µs of 63.556 µs |
| PAL 576i and 480i | 13.5 MHz | 864 | 15 625.00 Hz | 625, interlaced | 50.000 Hz | 47.407 µs of 64.000 µs |
| VGA 480p | 27 MHz | 858 | 31 468.53 Hz | 525 (a 240-line mode doubles its lines) | 59.940 Hz | 23.704 µs of 31.778 µs |

- The 525-line TV line is the NTSC line (13.5 MHz / 858 = 4.5 MHz / 286), and the VGA line is twice it: the line and the field rate of the VGA 640x480 at 59.94 Hz of a PC. The PC mode draws its 640 pixels at 25.175 MHz in 25.42 µs. So on a monitor set up for the PC mode, the Dreamcast picture is 93.2 % of that width.
- On a TV, 640 clocks are 640 of the 704 samples of the 4:3 picture: 90.9 % of the 4:3 width. A 640x480 frame and a 320x240 frame on the 525-line system both have pixels of 10:11, the BT.601 pixel (B).
- The active time depends only on the clock: a 15 kHz line needs the 13.5 MHz clock, because 10 bits of `hcount` at 27 MHz give at most 1024 clocks, 37.9 µs, a line of 26.4 kHz or more. A 31 kHz line at 13.5 MHz has 429 clocks, fewer than 640. So the values of the registers that a BIOS or a game writes do not change the active time of a 640 frame. The position of the picture in the line does change with them (`VO_STARTX`, K: 164 on NTSC, 172 on VGA, 174 on PAL). NEPTRON keeps the position of Switchres (section 1, decision 1).
- PAL: the clock is the same 13.5 MHz (K, B), so one `any` row serves both regions. The PAL frame of the core is OP-151 and does not change here.

**The rate of the core.** Flycast counts the line in whole SH4 cycles: `Line_Cycles` is 200 MHz x 858 / 13.5 MHz = 12 711 (6 355 for an interlaced field and for VGA). So the rate of the model is 200 MHz / (6 355 x 525) = 59.945 Hz for 480 lines, against the real 59.940 Hz, and 200 MHz / (12 711 x 263) = 59.829 Hz for 263 lines, against the real 59.826 Hz. The GL trace shows that the libretro core reports 59.945 Hz and keeps it when the game changes to 263 lines (`docs/spec/dreamcast.md`, section 9). That is OP-150, and this task does not change it: the line width does not depend on the field rate.

**Naomi and Atomiswave.** They use the same CLX2/HOLLY video chip (M) and the same SPG code of Flycast (F has no branch by platform in `spg.cpp`). The Naomi sends 15 kHz or 31 kHz, set by a switch (M). LIKELY: the argument of the 10-bit `hcount` holds for every board of this chip, so a 15 kHz line takes 640 clocks at 13.5 MHz and a 31 kHz line 640 clocks at 27 MHz. The values of the registers that the Naomi and Atomiswave BIOS write have no source here. LIKELY: they move the picture in the line, not its width. No source gives a 31 kHz output of the Atomiswave (UNVERIFIED, section 8.1); its `31khz` rows stay, and they apply only on a 31 kHz monitor. So the three systems share one file, `data/timing/dreamcast.toml`: the Dreamcast by its system, the Naomi and the Atomiswave by their boards. LIKELY for Naomi and Atomiswave until a bench measure.

### 8.3 The data

`data/timing/dreamcast.toml`, format 2, `systems = ["dreamcast"]`. Naomi and Atomiswave are folders of arcade boards (`arcade_sets` of the catalog), so the board of the set decides, as decision 5 says for every board (section 4). The Flycast index gives the board of a set as its BIOS set, a name of `const BIOS_t BIOS[]` in `naomi_roms.cpp` (`naomi` for a set with no BIOS). So the file lists the ten BIOS sets of the pinned core as its `boards`: `airlbios`, `awbios`, `f355bios`, `f355dlx`, `hod2bios`, `naomi`, `naomi2`, `naomidev`, `naomigd`, `segasp`, the list of the catalog. A test of the app holds the list against the BIOS sets of the catalog, and holds that no timing file names a folder of boards as a system. A board in no file gives no timing, as for every folder of boards.

| Output | Region | Widths | Clock |
| --- | --- | --- | --- |
| `15khz` | `any` | 640 | 13 500 000 Hz |
| `15khz` | `any` | 320 | 6 750 000 Hz |
| `31khz` | `any` | 640 | 27 000 000 Hz |
| `31khz` | `any` | 320 | 13 500 000 Hz |

### 8.4 What the player sees

- **15 kHz CRT.** The `15khz` rows go into the `ConsoleTiming` of the game, so the step of section 2 gives the picture 47.41 µs, as for every other console. No new rule and no new code in the policy. Each mode still goes through the validator. A turned Naomi game keeps the mode of Switchres (section 5, `Turned`).
- **TV.** The TV policy reads the same rows (`clock_width` in `crates/neptron-modeline/src/policy/tv.rs`): 640 clocks at 13.5 MHz are 640 samples. That is the picture of today, so the product does not change on a TV. The gate now judges the TV cases against the console, and they pass exactly.
- **Panel.** No change: a panel scales the picture to its own pixels. The gate judges a console with a `31khz` row against its VGA picture scaled to the 4:3: a frame pixel is `(4 / width) / (3 / height)`.
- **31 kHz CRT.** The owner asked for the most accurate picture on 31 kHz too (2026-12-10), so section 1, decision 2, gets one exception. `PolicySettings` holds the `31khz` rows beside the `15khz` rows (`console_31khz`), and the launch puts both there. The step of section 2 runs with the `31khz` rows when the mode of Switchres is at the console's VGA line: the range of the mode holds 31.469 kHz, and the line rate of the mode is from 31.2 kHz up to, not including, 31.7 kHz: the 525 lines of the console at 59.43 to 60.38 Hz. The core runs them at 59.83 to 59.945 Hz (31.41 to 31.47 kHz), and the margin takes the clock in whole kHz and the field-rate tolerance. A mode at any other line, for example 28.5 kHz on a multisync range, is a line that the console never sends, so it keeps the mode of Switchres. It is the same step with the same code (`console_line`): the line rate, the field rate, the sync and the centre of Switchres stay, each porch keeps 90 % of the nominal time of the range, and the mode stays inside the range. So a Dreamcast 640x480p game on a 31.469 kHz range gets about 858 clocks at 27 MHz, 640 active: 23.70 µs, the line of the console. On a monitor set up for the 640x480 of a PC (25.175 MHz, 800 clocks, 25.42 µs) the picture is 93.2 % of the width, as a real Dreamcast is on that monitor.
- **The mode of today stays** (`ConsoleWidth::Switchres`, with the reasons of section 5):
  - the game has no `31khz` row (every other console, and a Dreamcast width with no row): the mode and the reason are those of today, `NotFifteenKhz` when the game has `15khz` rows;
  - the mode of Switchres is not at the VGA line: a range that does not hold 31.469 kHz (a 25 kHz monitor, a 28 to 30 kHz range), a mode off that line on a range that holds it (a 25 kHz or a 28.5 kHz mode of a multisync range), or a mode of twice the lines at about 63 kHz: `NotFifteenKhz`;
  - the frame is turned for the screen: `Turned`;
  - no `htotal` keeps the rules of section 2 in the range of the mode (a range whose porches leave no room): `NoMode`. When the floors of the porches cut the time, the mode gets the longest time that they allow (`Clamped`), as on 15 kHz.
  The step never makes a line rate or a field rate: a monitor whose ranges do not hold 31.469 kHz never gets the console's line, and the mode keeps the range that holds it. Every mode still goes through the validator and `ValidatedMode`.
- **A 240-line game on 31 kHz.** On VGA the console doubles its lines: a 320x240 frame becomes 480 lines at 31.469 kHz, with 640 clocks of 27 MHz per line (the `31khz` row of 320 is 13.5 MHz). The policy already shows a 240-line source with its lines doubled on 31 kHz (the 2x rule); the step gives that mode the console's 23.70 µs. The field rate stays that of the core (59.83 Hz, OP-150): the console on VGA runs 525 lines at 59.94 Hz, and the policy does not change the speed of a game.
- **The simulator.** A CRT of 20 kHz or more is a tube that the user sizes to each mode (`TubeClass::PerMode`), so it shows every active time as the full width. To show the console's line, a case can name the mode that the tube is set up for. The gate cases of the Dreamcast and the Naomi on 31 kHz set it to the standard 640x480 at 31.469 kHz (25.175 MHz, 800 clocks, porches 16, 96 and 48 pixels): the window is as wide as the 25.42 µs of that mode and as high as its 480 lines. The user centres the picture, so the window sits at the centre of the line and of the field that the porches of the range leave (`TubeClass::SetUp`). The ranges of `pc_31_120` have a longer back porch than the DMT mode, so a window at the DMT porches would put the centred picture of Switchres 4 % to the right and cut it. On such a tube the reference of the console is its own picture on that window, the same rule as on a 15 kHz tube: one dot is `1 / clock` of the window across, one frame line `480 / height` lines of the 480 down. Every other case keeps the tube sized to its own mode, so its numbers do not change.

### 8.5 The gate cases

Measured with `cargo xtask screen gate` (115 cases: 92 pass, 23 accepted, 0 fail). The line rate, the field rate and the speed of every case stay as before: the step changes only `htotal`, the porches and the clock.

| Case | Mode now | Fill across, before / now | Shape against the console |
| --- | --- | --- | --- |
| `dc_480i-generic_15-pi4`, `naomi_480i-generic_15-pi4`, `naomi_480p_r270-generic_15-pi4-o90` (Pi 4 DPI with the vc4 DPI patch) | The grid mode of `docs/spec/rgb-boards.md`, 5.5: 27 MHz, `htotal` 1716, about 1280 pixels for the 47.41 µs of the console. The gate prints the measures; none is stored yet | not stored | not stored |
| `dc_480i-generic_15`, `naomi_480i-generic_15` (Intel, 480 lines as 240p) | 1280x240p, 27.004 MHz, `htotal` 1726: 15.645 kHz, 59.94 Hz, 47.40 µs | 1000 / 963 | -0.3 % |
| `dc_240p-generic_15` | 1280x240p, 26.993 MHz, `htotal` 1722: 15.675 kHz, 59.83 Hz, 47.42 µs | 1000 / 966 | -0.3 % |
| `dc_480i-arcade_15` | 1280x248p, 26.993 MHz, `htotal` 1674, 59.94 Hz | 998 / 1000 | -0.4 % |
| `dc_480i-ntsc`, `dc_480i-pal`, `dc_240p-ntsc` | not changed: 640 of the 704 samples at 13.5 MHz | 1000 / 1000 | accepted -9.1 % against the core, now +0.0 % against the console |
| the panel cases and `naomi_480p_r270-arcade_31` (turned, `Turned`) | not changed | not changed | +0.0 %, as against the core before |

The turned Naomi case on a turned 15 kHz tube (`-o90`) is not `Turned` for the step: the board line is the mode line, so it gets the console's width. Its source is the progressive 480-line frame; the reference counts a frame of more than 288 lines as interlaced on the 15 kHz output, as the Naomi sends it there. This rule of the test card applies to every console, and no other stored case has a frame of more than 288 lines on a 15 kHz tube, so no other stored case changes.

On 31 kHz the step gives the console's VGA line (section 8.4). The line rate and the field rate of Switchres stay. The tube is set up for the 640x480 of VESA DMT (25.42 µs), so the picture fills 93.2 % of the width, centred, and the shape is that of the console within 0.2 %. The Naomi cases get the same modes as the Dreamcast cases on the same profile. The turned Naomi game on the turned `arcade_31` tube (`-o90`) gets the step too: its board line is the mode line. On the horizontal tube it stays `Turned`.

| Profile (cases) | Mode before | Mode now | Fill across, before / now |
| --- | --- | --- | --- |
| `pc_31_120` (`dc_480p`, `naomi_480p`) | 25.474 MHz, `htotal` 811: 31.411 kHz, 25.12 µs | 27.013 MHz, `htotal` 860: 31.410 kHz, 23.69 µs | 1000 / 932 |
| `arcade_31` (`dc_480p`, `naomi_480p`, and `naomi_480p_r270` on the turned tube, `-o90`) | 25.491 MHz, `htotal` 810: 31.470 kHz, 25.11 µs | 27.002 MHz, `htotal` 858: 31.471 kHz, 23.70 µs | 1000 / 932 |
| `arcade_31` (`dc_240p`, lines doubled, 59.83 Hz) | 25.380 MHz, `htotal` 808: 31.411 kHz, 25.22 µs | 26.982 MHz, `htotal` 859: 31.411 kHz, 23.72 µs | 1000 / 933 |
| `arcade_15_25_31` (`dc_480p`, `naomi_480p`) | 25.491 MHz, `htotal` 810: 31.470 kHz, 25.11 µs | 27.002 MHz, `htotal` 858: 31.471 kHz, 23.70 µs | 1000 / 932 |
| `d9800` (`dc_480p`, `naomi_480p`) | 25.208 MHz, `htotal` 801: 31.471 kHz, 25.39 µs | 27.002 MHz, `htotal` 858: 31.471 kHz, 23.70 µs | 1000 / 932 |

Each mode is 640x480p and passes the validator. The "before" fill is that of a tube sized to each mode; on the set-up tube the old modes would fill 98.8 % to 99.9 %.

### 8.6 Bench

For `docs/hardware-checklist.md`, `needs-hardware`: a Dreamcast game on a 15 kHz CRT next to a real Dreamcast on an RGB cable, the same width; the same for a Naomi game against a Naomi board on 15 kHz.

For the same list, `needs-hardware`: a Dreamcast game in 640x480p on a 31 kHz CRT or a VGA monitor next to a real Dreamcast on its VGA cable, the same width (the 27 MHz line, 23.70 µs of 640 clocks); the same for a Naomi game against a Naomi board set to 31 kHz.
