# Console timing

One TOML file per console or per family of arcade boards. Each file gives the time that the real hardware takes to draw the picture of one line: the active time. On a 15 kHz CRT the video policy gives the picture this time, so the picture has the width of the real console (`docs/spec/console-line-width.md`). The screen simulator reads the same files for its console reference, so the product and the gate cannot drift.

`neptron-platform` embeds these files (`Timings::builtin`) and checks them at build and test time. A new file goes in the `BUILTIN` list of `crates/neptron-platform/src/timing.rs`.

## Keys

| Key | Type | Meaning |
| --- | --- | --- |
| `format` | integer | Format of the file: `1` or `2`. Format 2 adds the key `active.output`. |
| `name` | string | The name in the gate table. |
| `systems` | list of system ids, optional | The console folders (`data/systems`) that use this timing. |
| `boards` | list of strings, optional | The `board` values of the arcade index (the `sourcefile` of the FinalBurn Neo DAT) that use this timing. |
| `line_mhz` | integer, optional | The line rate of the hardware, in millihertz, when it is not that of the TV standard. Only the gate reference reads it. |
| `[[active]]` | tables | One row per clock. |
| `active.output` | `15khz` or `31khz`, optional, format 2 | The scan that the hardware sends with this row. `15khz` (the default): a TV output, read on a TV and on a CRT below 20 kHz. `31khz`: a VGA output, read on a CRT range that holds the VGA line (31.469 kHz), for a mode at that line, from 31.2 kHz up to, not including, 31.7 kHz (`docs/spec/console-line-width.md`, section 8.4). |
| `active.region` | `ntsc`, `pal` or `any` | A game of 55.067 Hz or less reads a `pal` row, a faster game an `ntsc` row. `any` serves both. |
| `active.widths` | list of integers, optional | The frame widths, in pixels, that the hardware draws at this clock. No key: every width. |
| `active.dot_clock_hz` | integer | The dot clock, in hertz. A frame `w` pixels wide lasts `w / dot_clock_hz`. |
| `active.active_ns` | integer | One active time for every width, in nanoseconds, for hardware that scales its frame into a fixed time. |
| `active.source` | string | Where the value comes from, and what is not verified. |

A row has exactly one of `dot_clock_hz` and `active_ns`. A file has at least one `15khz` row: the video policy reads the `15khz` rows. A format 1 file refuses `output`, so all its rows are `15khz` rows. A file names at least one system or one board. A system id or a board in two files is an error. A system id with no system file is allowed: its timing waits for its system.

The format is append-only. A new key gets a default, or a new `format` value. A key is never renamed or removed. The parser refuses an unknown key.

## The board rule

A folder of arcade boards (`arcade`, `neogeo`, `naomi`, `atomiswave`) gives no timing itself. The set name gives its `board` in the arcade index, and the board gives the file. So a Neo Geo set gets the same timing from the `neogeo` folder and from the `arcade` folder. The FinalBurn Neo index gives the `sourcefile` of the driver as the board; the Flycast index gives the BIOS set of the game (`naomi` for a set with no BIOS), so `dreamcast.toml` lists every BIOS set of the core as a board. A board in no file gives no timing. A console folder gives the file of its system id.

## Sources

| File | Values | Source |
| --- | --- | --- |
| `nes.toml` | 256: 5 369 318 Hz NTSC, 5 320 342 Hz PAL | nesdev.org, Cycle reference chart: master clocks and clocks per dot |
| `snes.toml` | 256 and 512: 5 369 318 and 10 738 636 Hz NTSC, 5 320 343 and 10 640 685 Hz PAL | snes.nesdev.org, Timing; pineight.com, Dot clock rates and 50 Hz dot clock rates |
| `megadrive.toml` | 320 and 256: 6 711 647 and 5 369 318 Hz NTSC, 6 650 428 and 5 320 342 Hz PAL | pineight.com, Dot clock rates. The PAL master clock is from forum measures and is not verified. |
| `playstation.toml` | 256, 320, 368, 512, 640: the video clock (53.693175 MHz NTSC, 53.203425 MHz PAL) over 10, 8, 7, 5, 4 | psx-spx (nocash), GPU. The PAL clock differs between two places of that page. |
| `neogeo.toml` | 304 and 320: 6 MHz, every region; line 15.625 kHz | wiki.neogeodev.org, Display timing. A PAL clock is not verified. |
| `cps.toml` | 384: 8 MHz, every region; line 15.625 kHz | MAME `src/mame/capcom/cps1.h`: driver constants, not a measure. |
| `dreamcast.toml` | 640 and 320 (two clocks per pixel), every region: 13.5 MHz and 6.75 MHz on `15khz`, 27 MHz and 13.5 MHz on `31khz`. Also the Naomi and Atomiswave boards, by their BIOS sets | Flycast `core/hw/pvr/spg.cpp` and `pvr_regs.h` at `5aa091fd`; KallistiOS `video.c` at `60229d9c`. Naomi and Atomiswave: the same chip (MAME `naomi.cpp`), not measured; a 31 kHz output of the Atomiswave is UNVERIFIED. `docs/spec/console-line-width.md`, section 8. |

## How to check a value

1. Find the master clock of the video chip and the clocks per dot in a hardware document of the console (a wiki of the developer community, a data sheet, the source of an accurate emulator).
2. Compute `dot_clock_hz` = master clock / clocks per dot, rounded to the hertz.
3. Check the pixel aspect: on the 525-line system, 135/22 MHz over the dot clock is the pixel aspect that the sources name (8:7 at 5.37 MHz, 32:35 at 6.71 MHz). A test of `neptron-platform` holds this for the shipped files.
4. Check the active time against the research table of a source with a scope or a scaler measure, where one exists. A console of the 5.37 and 6.71 MHz family draws 47.68 microseconds.
5. Write the source and what is not verified in `source`.
