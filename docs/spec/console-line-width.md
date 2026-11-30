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

The result is in whole kHz (ADR 0009), so `whole_khz` does not run after it. One pixel of `htotal` is 1/427 of the line at worst (native 320 on the Raspberry Pi, no clock floor). The policy does not model the divider of the Pi DPI clock; a clock that the kernel rounds scales the whole line, so the width stays and the rate changes, and the read-back check of the engine sees it.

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

A row has exactly one of `dot_clock_hz` and `active_ns`. A system id or a board in two files is an error. Files: `nes`, `snes`, `megadrive`, `playstation` (`systems = ["psx"]`, before its system file), `neogeo` (`boards = ["neogeo/d_neogeo.cpp"]`), `cps` (`boards = ["capcom/d_cps1.cpp", "capcom/d_cps2.cpp"]`).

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
2. `NotFifteenKhz`: the range of the mode is 20 kHz or more. A TV and a panel never reach the step.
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
