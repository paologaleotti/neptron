# The console's width on a 15 kHz RGB monitor

This spec makes exact the owner's decision of OP-122 for task T104 (2026-11-30). On a 15 kHz CRT, a console or a known arcade board gets the active time of the real hardware. Today the preset sets it: `generic_15` gives 48.86 µs of picture on a 63.56 µs line, where a PlayStation, SNES or Mega Drive draws 47.68 µs. Research and sources: `target/orchestrator/t104-research.md` of the main checkout. Every mode still goes through `neptron_safety::validate`.

## 1. The owner's decisions (binding)

1. The width only: the centre stays where the mode of today puts it, until a bench measure.
2. Every CRT range below 20 kHz. TV output, ranges of 20 kHz or more and panels keep today's mode.
3. A wider system gets its real width inside the limits of the preset. No user switch. Automatic fall-back (section 5).
4. The timing belongs to the board, not the folder. No value per game or system in code.

## 2. The calculator (the owner decides)

Both options take the console's active time for the frame width, and keep the line rate and the vertical timing of Switchres. Both run in `Ask::call` (`crates/neptron-modeline/src/policy/solve.rs`) after `onto_line_band` and in place of `whole_khz` for a game with a timing, so the GPU floor checks (`at_floor`, `dynamic`, `wide`) see the final clock. `neptron-safety` does not change.

### Option A: correct the Switchres mode

A pure step in `policy/console_line.rs`:

1. Target clock: `dot_clock_hz x hactive / frame_width`, or `hactive x 10^9 / active_ns`. `hactive` stays as today (native, multiple, wide 1280 or 1536).
2. For each `htotal` near `target / line_rate`, the whole-kHz clock that keeps the field rate of Switchres. Rank: inside the ranges, then the field rate (exact on a range of one rate such as `ntsc`, else within `REFRESH_MATCH_MHZ`), then the error of the active time.
3. Keep the sync time and the centre of the picture after the sync edge, both from the Switchres mode. The porches take the rest, half each.
4. A porch under 90 % of its nominal time moves the centre to keep the floor. When the blank cannot hold both floors, the active time is clamped (section 5).

From Switchres stay the range, lines, field rate, vertical porches, interlace, sync and centre. Size: about 200 lines of code and 300 of tests, plus section 3. Risks: `whole_khz` must not run after the step (its 8-pixel search moves up to 2.5 % of the width); the ranking must keep the exact rate on `ntsc`. No step to remove the C++.

### Option B: NEPTRON builds the horizontal line

A pure builder in `policy/line.rs` makes the horizontal timing from the line rate, the active time and the nominal porches and sync of the range, and does not read the Switchres horizontal timing. The centre is the nominal centre of the preset. A test runs it with the preset's own active time on every policy golden and proves the Switchres horizontal timing within one pixel. Size: about 300 lines of code, 400 of tests, the same wiring, and an ADR. Risks: the centre moves from today by up to the 8-pixel shift of `whole_khz`, a position change the owner deferred; a second calculation can drift where no golden covers it. It is a step to remove the C++ (the vertical half, ADR 0003, is left). ADR 0002 requires a builder written from the monitor specifications, not a translation of `modeline.cpp`.

### Common to both

- Rounding: one pixel of `htotal` is 1/427 of the line at worst (native 320 on the Pi, no clock floor): the active time is within 0.12 %.
- Clock step: whole kHz (ADR 0009). The policy does not model the Pi DPI divider. A rounded clock scales the whole line: the width stays, the rate changes, and the engine's read-back check sees it.
- Clock limits: a shorter active time raises the clock (Mega Drive 1280: 26.2 to 26.85 MHz); a clamped wider system lowers it, and the dynamic super width takes the next multiple over the 25 MHz PC floor. Every clock stays far under 165 MHz.

**Recommendation: A.** The centre of today stays by construction, so only the width changes, and the gate proves it (section 6). A needs no ADR: no contract, safety rule, dependency rule or licence changes, and ADR 0003 holds because the line rate stays. B needs one; its cross-check is worth doing later with the vertical half, as one decision to remove the C++.

## 3. The data

A CPS board has no folder, so the timing is not a key of `data/systems`. A new directory `data/timing/`, one file per video hardware, embedded and checked by `neptron-library`. Format 1, append-only, unknown keys refused:

| Key | Type | Meaning |
| --- | --- | --- |
| `format` | integer | `1` |
| `name` | string | Name in the gate table |
| `systems` | list of system ids | Console folders that use it (an alias resolves to its id) |
| `boards` | list of strings | `board` values of the arcade index (FBNeo `sourcefile`) that use it |
| `line_mhz` | integer, optional | Line rate when not the standard's (Neo Geo 15 625 000). The gate reference reads it |
| `[[active]]` | table | One row per clock |
| `active.region` | `ntsc`, `pal`, `any` | A game of 55.067 Hz or less (the threshold of T103) takes `pal`, other games `ntsc` |
| `active.widths` | list of integers, optional | Frame widths at this clock; empty for every width |
| `active.dot_clock_hz` | integer | Active time = width / clock |
| `active.active_ns` | integer | One active time for every width (the N64 interface scales its frame) |
| `active.source` | string | The source, and what is not verified |

A row has exactly one of `dot_clock_hz` and `active_ns`. A system id or a board in two files is an error. A system id with no system file is allowed (the PlayStation file comes before its system, S10), and a test lists such ids.

Files in T104: `nes`, `snes`, `megadrive`, `playstation` (`systems = ["psx"]`), `neogeo` (`boards = ["neogeo/d_neogeo.cpp"]`, no systems), and `cps` if the owner agrees. The values are the clocks of `crates/neptron-testkit/src/screen/consoles.rs`. N64 (`active_ns` 52 590 NTSC, 51 550 PAL) and Saturn (6 718 500 Hz for 320, 7 159 100 Hz for 352) come with their systems.

**One table for product and gate.** `neptron-types` holds the type (`ConsoleTiming`) and its pure lookup; `neptron-library` parses the files; the app puts the game's timing in `GameContext` and `PolicySettings::console_timing`. `neptron-testkit` takes `neptron-library` as a dependency (no rule forbids it) and reads the same files for its reference (b); `consoles.rs` loses its table. Each simulator source resolves with the app's function (`snes*`, `md_*`, `ps1_*`, `psx*` by system; `neogeo`, `cps2` by board). For a TV case the gate keeps its row rule (PAL row on a 625-line TV).

**The wide mode.** It takes the time of the first width of `widths`, and every width shares it at its factor of today. PlayStation 368 is 368 / 7 670 454 Hz = 47.98 µs, 0.6 % from 47.68 µs, inside the 1 % of the gate. (The 50.06 µs of the research is the display range of 2688 clocks, not the 368-pixel frame.) A width more than 1 % off is question 4.

## 4. The board rule

A folder of boards (`runs_arcade_boards`: `arcade`, `neogeo`) gives no timing itself: the set name gives the `board` of the arcade index, and the board gives the file. A console folder gives the file by its system id. Data of the DAT of the pinned FBNeo commit `d7450cf`, read on 2026-11-30:

| Board (`sourcefile`) | Sets | Frames | `romof` |
| --- | --- | --- | --- |
| `neogeo/d_neogeo.cpp` | 707 | 539 at 304x224, 161 at 320x224, 6 vertical | 703 chain to `neogeo` (a clone to its parent, the parent to `neogeo`); the PCB sets `ms5pcb`, `svcpcb`, `svcpcba`, `kf2k3pcb` have none |
| `capcom/d_cps1.cpp` | 436 | 419 at 384x224, 17 vertical | none |
| `capcom/d_cps2.cpp` | 418 | 404 at 384x224, 14 vertical | none |
| `capcom/d_cps2_custom.cpp`, `cps3/d_cps3.cpp` | 13, 63 | mixed | none; not in T104 |

So the key is `board`, not `romof`: it covers the PCB sets and CPS, and the index already carries it (`set.board`). The index build does not change.

**CPS.** CPS-1 and CPS-2 draw 384 pixels at 8 MHz (MAME `cps1.h`: 16 MHz / 2, 512 per line): 48.00 µs, about 49.06 µs today on `generic_15`. Cost: one data file, one gate case. Risk: MAME constants, no measure (question 2).

## 5. The limits and the fall-back

**Limits.** Each porch keeps at least 90 % of its nominal time (the floor of Switchres, `whole_khz` and the validator). The sync keeps the Switchres time. The longest active time is `line - 0.9 x (front + back) - sync`, and a longer target is clamped there. A shorter target has no limit: a longer blank is safe.

Neo Geo, line rates from simulator runs of today, against 304 px = 50.67 µs and 320 px = 53.33 µs:

| Preset | Line µs | Today µs | Limit µs | 304 | 320 |
| --- | --- | --- | --- | --- | --- |
| `generic_15`, `arcade_15`, `h9110`, `k7000` | 63.77 | 49.07 | 50.07 | 50.07: -1.2 % (today -3.2 %) | 50.07: -6.1 % (today -8.0 %) |
| `ntsc` (RGB preset) | 63.68 | 52.78 | 53.40 | exact (today +4.2 %) | exact (today -1.0 %) |
| `pal` (RGB preset, 50 Hz) | 64.10 | 52.10 | 52.83 | exact | -0.9 % |
| `d9200`, `d9400`, `d9800`, `m3129` | 65.50 | 51.90 | 52.79 | exact | -1.0 % |
| `ms2930`, `r666b` | 64.50 | 50.11 | 51.07 | exact | -4.2 % |
| `ms929` | 64.50 | 49.04 | 50.11 | -1.1 % | -6.0 % |

N64 (52.59 µs NTSC, 51.55 µs PAL):

| Preset | NTSC | PAL |
| --- | --- | --- |
| `generic_15` family | 50.24: -4.5 % (today -6.4 %) | 50.19: -2.6 % (today -4.6 %) |
| `ntsc` (RGB preset) | exact (today +0.4 %) | - |
| `pal` (RGB preset) | - | exact (today +1.1 %) |
| `ms929` | 50.30: -4.3 % | - |

A 47.68 µs console is never clamped. On a short-blank preset the change is large: a console picture is +10.7 % wide today on `ntsc`, +9.3 % on `pal`, +8.8 % on `d9800`, +13 % on `pstar`.

**Fall-back** to the mode of today, unchanged, when:

1. There is no timing: the system is in no file, or the set is not in the index, or its board is in no file.
2. The range is 20 kHz or more, or the monitor is a TV or a panel.
3. The frame width has no row (the 348-pixel Mega Drive overscan frame), or the scene turns the frame (the mode line is not the board line).
4. No `htotal` gives a mode inside the ranges with the field rate rule of step 2.
5. The validator or the GPU caps refuse the corrected mode: the plan walks to the mode of today, its next proposal.

## 6. The cases

Changed:

- The 16 "tube model" console cases on `generic_15` and `arcade_15` (all but `ps1_480i-arcade_15`) lose the accepted value and pass within 1 %. Their `PINNED` fill across drops by about 2.4 %; their `PINNED` centre must not move by more than 0.3 %, the test of "width only".
- `ps1_480i-arcade_15` (1280x248p, -1.2 % today, partly vertical) reads about -3.6 % and keeps a `TUBE_MODEL` value after a person looks at it.
- `ddonpach-*` and `pwrinst2-*` (no timing) do not change.

New:

| Case | Expect |
| --- | --- |
| `neogeo-generic_15` (folder `neogeo`, `mslug`) and `neogeo-generic_15-arcade` (folder `arcade`) | Equal modes field for field; -1.2 %, accepted: "the preset limits the width: porches at 90 %" |
| `neogeo_320-generic_15` | -6.1 %, accepted with the same reason |
| `neogeo-preset_ntsc`, `md_320-preset_ntsc`, `md_320-preset_pal` | Within 1 % |
| `md_320-generic_15-pi5` | Within 1 % |
| `cps2-generic_15` (if CPS is in) | Within 1 % against 48.00 µs |
| `rtype-generic_15`, `md_348-generic_15` (fall-back) | The mode of today, field for field |

Policy tests: a property test over every 15 kHz preset and row (each proposal validates, porches at least 90 %, the Switchres sync, active time within 0.2 % or at the clamp); every golden with no timing stays byte-equal; 59.940 Hz exact on `ntsc`; wide modes keep their factors. Library tests: the parser errors, and `mslug`, `kof98a` (clone) and `ms5pcb` (PCB set) resolve to one timing from both folders.

**Bench lines** (`needs-hardware`):

1. A Mega Drive and the PC on one 15 kHz monitor, controls unchanged, H40: widths within 1 %. Record both centres for the position task.
2. A Neo Geo set from both folders: one mode in the log; no bend at the left edge with porches at 90 %.
3. A PVM on `ntsc`: the console picture about 10 % narrower than before, no side cut.
4. The Pi DPI: read-back clock and field rate of a Mega Drive and a Neo Geo game.

## 7. Questions for the owner

1. **The calculator.** (A) correct the Switchres mode; (B) build the horizontal line in Rust, with an ADR. Recommendation: A: today's centre stays, only the width changes.
2. **CPS-1 and CPS-2.** (a) In T104, 48.00 µs from MAME; (b) wait for R01. Recommendation: (a): one data file, the board is in the index.
3. **The limit of a wider system.** (a) Porches down to 90 %, the floor of Switchres and the validator (Neo Geo 304 on `generic_15`: -1.2 %); (b) no porch shorter than today (Neo Geo stays at -3.2 %). Recommendation: (a). Risk: the left edge on a monitor set at the nominal porches (bench line 2).
4. **A width in play more than 1 % off the first (Saturn 352).** (a) Its own mode, real width, a black moment at each change; (b) the wide mode at the 320 time, 3.2 % narrow. Recommendation: (b): the console changes it with no new sync.
