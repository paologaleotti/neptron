# System definitions

One TOML file per system. `neptron-library` embeds these files at build time and checks them at start. A system shows in the UI only when its folder holds games.

## Format

| Key | Type | Meaning |
| --- | --- | --- |
| `format` | integer | Format version of the file. The only version is `1`. |
| `folder` | string | Folder name under `share/roms/`. It is also the system id. |
| `aliases` | list of strings | Other folder names that hold games of this system. |
| `name` | string | Display name. |
| `extensions` | list of strings | File extensions of games, lower case, with no dot. The scan compares them with no regard to ASCII case. |
| `always_progressive` | boolean, optional, default `false` | Every frame of the system is progressive. The line count of a frame does not make it interlaced. An arcade board draws progressive frames, also tall ones. |
| `discs` | list of strings, optional, default empty | The disc formats of the system: `chd`, `cue`, `m3u`, `gdi` and `cdi`. Each one is also in `extensions`. A `gdi` sheet names its track files as a `cue` sheet does, and the launch checks them in the same way; a `cdi` file is one disc, as a `chd` file. `docs/spec/disc-games.md` gives the rules. |
| `bios` | list of tables, optional, default empty | The BIOS files that the core needs. Each table has `file` (the name that the core opens), `region` (optional: `ntsc-j`, `ntsc-u` or `pal`), `size` (bytes, 1 to 16 MiB) and `crc32` (a list of 8 lower-case hex digits). NEPTRON finds a file by its size and CRC-32, not by its name (`docs/spec/disc-games.md`, section 6). |
| `widths` | list of integers, optional, default empty | The widths in pixels that the games of the system draw in play with no new sync (the same lines and line timing), the most used first. Two to 8 different widths from 1 to 4096. A system with this key gets one wide mode on a CRT, so a change of the width needs no mode change (`docs/spec/interlaced-systems.md`, section 3). A system with no key keeps one mode per width. |
| `tall_frame_scan` | string, optional, default `"lines"` | How the session reads the scan of a frame of 289 lines or more. `"lines"`: it is interlaced, unless `always_progressive` is set. `"cable"`: it is interlaced when the cable of the console is the interlaced cable and progressive when it is the VGA cable; the cable comes from the monitor (`cable_signal`), and the same fact sets the cable option of the core. A shorter frame is progressive with both values. For a console with a VGA cable (`docs/spec/dreamcast.md`, section 4.2). |
| `arcade_sets` | boolean, optional, default `false` | The games of the system are arcade sets. The scan looks up each zip in the arcade index of the core (`data/arcade/<core>.idx`) for its title, its parent, its marks and the BIOS sets to hide, and the video policy takes the arcade rules (`PolicySettings::arcade`). A console of the same core, as the Dreamcast of Flycast, does not set it. |

The format is append-only. A new key gets a default, or a new `format` value. `discs`, `bios`, `widths`, `tall_frame_scan` and `arcade_sets` came after the first version with a default, so `format` stays `1`. A key is never renamed or removed. The parser rejects an unknown key, so a typing error cannot pass.

## Sources

Folder names and aliases come from two projects, read on 2026-11-11:

- RetroPie-Setup, commit `427e76216633591861791cfb28807ac1039c5ea8`:
  - `platforms.cfg` names the systems `nes`, `snes` and `megadrive`, and gives the `_exts` lists.
  - `scriptmodules/helpers.sh`, function `mkRomDir`, makes a `genesis` link to `megadrive`.
- Batocera, commit `26a5315773250e736d1e9884a190dc43c425ee2e`:
  - `package/batocera/emulationstation/batocera-es-system/es_systems.yml` has the keys `nes`, `snes` and `megadrive`. Its `megadrive` entry lists the platforms `genesis, megadrive`.

Neither project has a separate folder for Famicom or Super Famicom.

`psx` was read on 2026-12-01, from the same commits: `platforms.cfg` of RetroPie names it `psx` (`psx_exts=".cue .cbn .chd .img .iso .m3u .mdf .pbp .toc .z .znx"`, `psx_fullname="PlayStation"`), and Batocera's `es_systems.yml` has the key `psx` with the name `PlayStation`. The owner chose the name "PlayStation" and the other folder names `ps1` and `playstation` (OP-127 point 1). The extensions are the disc formats of release 0.2 only (OP-119 point 1): `chd`, `cue` and `m3u`, each in the `valid_extensions` of both cores. A bin file of a cue is not a game. `docs/spec/playstation.md` gives the cores, the BIOS entries and their source.

The extension list of a system is the intersection of two lists, plus `zip`. The two lists are the RetroPie `_exts` list and the `valid_extensions` of the core that runs the system (see `data/cores/README.md`). A `.zip` file is one game: the core host reads the ROM from the archive at launch. RetroPie lists `.zip` for all three systems. `.7z` is not in the lists, because NEPTRON does not read `.7z` archives.

`zip` was added to the lists after the first version of these files. A new value in a list is an addition, so `format` stays `1`.

| System | RetroPie `_exts` | Core `valid_extensions` | Result |
| --- | --- | --- | --- |
| `nes` | `.7z .nes .zip` | `fds nes unf unif` | `nes zip` |
| `snes` | `.7z .bin .bs .smc .sfc .fig .swc .mgd .zip` | `smc sfc swc fig bs st` | `bs fig sfc smc swc zip` |
| `megadrive` | `.7z .smd .bin .gen .md .sg .zip` | `m3u mdx md smd gen bin cue iso chd bms sms gg sg 68k sgd` | `bin gen md sg smd zip` |

The display names are the RetroPie `_fullname` values, except for `megadrive`, which takes the Batocera name "Mega Drive".

## Arcade

`arcade` and `neogeo` hold FinalBurn Neo ROM sets. `docs/spec/arcade.md` (sections 3 and 4) gives the decision and its sources:

| System | Aliases | Extensions | Core |
| --- | --- | --- | --- |
| `arcade` | `fbneo` (the Batocera folder), `fba` (the RetroPie folder) | `zip` | `fbneo` |
| `neogeo` | none | `zip` | `fbneo` |

- A set is a `.zip` file, and its file name is the set name of FinalBurn Neo. The core opens the zip itself and finds the parent set and the BIOS set by name.
- `.7z` is not accepted: NEPTRON has no `.7z` reader to check a set.
- `mame`, `mame-libretro`, `mame2003` and `mame2003-plus` are not system folders. MAME sets need a MAME core, and NEPTRON has none yet.
- Both systems set `always_progressive`: an arcade board draws progressive frames, also tall ones.
- Both systems set `arcade_sets`: the scan reads the arcade index of FinalBurn Neo for them.
- The scan hides a BIOS set of the core (for example `neogeo.zip`). The list is in `crates/neptron-library/src/catalog.rs`.

## Dreamcast, Naomi and Atomiswave

`docs/spec/dreamcast.md` (section 1) gives the decision and its sources. Flycast (`data/cores/flycast.toml`) runs the three systems on the PC and the Raspberry Pi 4 and 5. A Pi 3 does not show them.

| System | Aliases | Extensions | BIOS |
| --- | --- | --- | --- |
| `dreamcast` | `dc` | `chd`, `cdi`, `gdi`, `cue`, `m3u` (each a disc format) | `dc_boot.bin`, 2 MiB, CRC-32 `89f2b1a1` |
| `naomi` | `naomi2`, `naomigd` | `zip` | none: the BIOS sets are zips in the game folder |
| `atomiswave` | `aw` | `zip` | none: `awbios.zip` in the game folder |

- The extensions are the `valid_extensions` of the core (`chd\|cdi\|elf\|cue\|gdi\|lst\|bin\|dat\|zip\|7z\|m3u`, `shell/libretro/libretro.cpp` at the tag `v2.7`) that NEPTRON reads. `elf` is a development file that runs only with the HLE BIOS. For Naomi and Atomiswave `7z`, `bin`, `dat` and `lst` stay out, as for FinalBurn Neo.
- The BIOS entry of the Dreamcast is `dc/dc_boot.bin` of `dat/System.dat` of `libretro/libretro-database`, commit `ede7f0e392cc58af98e9755363bafa3e0bc6bc01`, with the MD5 `e10c53c2f8b90bab96ead2d368858623` of the libretro documentation. It has no region: one BIOS serves every region.
- Naomi 2 and the GD-ROM sets of Naomi are games of `naomi`: the core reads the platform of each set from its own table. A GD-ROM set is a zip and a folder of the same name with its disc. The disc is not a game of its own, because `chd` is not an extension of `naomi`.
- The scan hides the BIOS sets of the core (`naomi`, `naomi2`, `naomigd`, `naomidev`, `segasp`, `hod2bios`, `f355bios`, `f355dlx`, `airlbios`, `awbios`: `const BIOS_t BIOS[]` of `core/hw/naomi/naomi_roms.cpp`). The list is in `crates/neptron-library/src/catalog.rs`. With the index of the core, the index marks them.
- `naomi` and `atomiswave` set `arcade_sets`: the scan reads `data/arcade/flycast.idx` (`cargo xtask naomi-index`, made from the table of the core) for the title, the parent and the rotation of each set. `dreamcast` does not: its discs keep their file names.

## Widths in play

The real console changes its width with no new sync: the dot clock changes, the line timing stays. NEPTRON follows it with one mode for every width (`docs/spec/interlaced-systems.md`, section 3).

| System | `widths` | The console | The core |
| --- | --- | --- | --- |
| `snes` | `256, 512` | The low resolution modes and the high resolution modes 5 and 6 (pseudo hires too) share the line timing of 341 dots. | Snes9x sends each frame at 256 or 512 pixels with no geometry event; the size of the frame tells the change. |
| `megadrive` | `320, 256` | H40 and H32 share the line timing of 3420 master clocks. | Genesis Plus GX sends each frame at 320 or 256 pixels (with the overscan option `disabled`) and reports a new geometry (`tests/traces/genesis_plus_gx.trace`: a frame of 256x192 at load, then 320x224 with a geometry event). |
| `psx` | `320, 256, 640, 512, 368` | The five dot clocks of the GPU (53.693175 MHz over 8, 10, 4, 5 and 7) share one line timing. | PCSX ReARMed sends the width of the dot clock with `pcsx_rearmed_show_overscan = disabled`; Beetle PSX HW with `crop_overscan = static` sends the display range of the game, 2560 clocks in the usual case (366 pixels in the 368 mode). `tests/traces/pcsx_rearmed.trace` and `beetle_psx_hw.trace` show the 320 case. |

`nes`, `neogeo` and `arcade` draw one width per game and have no key.

## How to add a system

Do the steps in this order. Each step names where its rule is.

1. **The system file.** Add `data/systems/<folder>.toml` with the keys of the table above, and add it to `BUILTIN_SYSTEMS` in `crates/neptron-library/src/catalog.rs`. Give the sources of the folder name and the extensions in the section "Sources" of this file. A system of discs has `discs` and, when its core needs one, `bios`: the size and CRC-32 of each file from a pinned `System.dat` of `libretro-database`, and only the file names that every core of the system opens (`docs/spec/disc-games.md`, section 6).
2. **The core.** Add or name the core in `data/cores` (`data/cores/README.md`), and add a new file to `BUILTIN_CORES` in `catalog.rs`. A system has one core on each machine class: a core for some machines only names them in `machines`. A new core also needs:
   - its licence checked part by part before any package work, and recorded in a spec, in the package `.mk` and in `os/board/*/LICENCES.txt` (`xtask/src/os/licences.rs` tests the notes);
   - a Buildroot package under `os/package`, sourced in `os/Config.in`, on in the defconfig of each image of its machines, and named in `CORE_PACKAGES` (and `MACHINE_CORES` for a core of some machines) and `CORES_WITH_DATA` of `xtask/src/os/defconfig.rs`;
   - a case of `cargo xtask core-trace` (`CASES` in `xtask/src/os/trace.rs`) and its trace in `tests/traces`, added to the data test `builtin_core_options_are_announced_by_the_cores` in `crates/neptron-library/src/catalog/tests.rs`: every key and value of the core file must be in the trace;
   - for a GL core, its `[internal_resolution]` table; for an analog pad, `pad_device` and `stick`.
3. **The widths in play.** When the console changes its width with no new sync, add `widths`, the most used width first. Check the change in the core: does it send each frame at its own width, and does it report a new geometry?
4. **The timing.** Add `data/timing/<id>.toml` with `systems = ["<folder>"]` (`data/timing/README.md`). For each frame width give `dot_clock_hz`: the master clock of the video chip over its clocks per dot, rounded to the hertz, one row for NTSC and one for PAL when the clocks differ. Take the values from a hardware document (a wiki of the developer community, a data sheet, the source of an accurate emulator), write it in `source`, and check them: on the 525-line system, 135/22 MHz over the dot clock gives the known pixel aspect (8:7 at 5.37 MHz). Add the file to `BUILTIN` in `crates/neptron-platform/src/timing.rs`. With no timing the system keeps the width that the porches of the monitor preset give.
5. **An arcade platform.** A folder of arcade boards gives no timing itself: the board of each set does. Add `boards = ["<sourcefile>"]` with the `sourcefile` values of the FinalBurn Neo DAT for the board family, and no `systems`. Count the sets of each `sourcefile` in the DAT of the pinned core first: a driver file can hold boards with other clocks.
6. **The gate case.** Add the system as a source of the screen simulator (`SYSTEM_SOURCES` in `crates/neptron-testkit/src/screen/case.rs`, its widths in the test `the_system_widths_are_those_of_the_system_files`, its timing key in `screen/consoles.rs`) and a case on `generic_15` in `GATE_CASES` (`screen/gate.rs`); a system with PAL games also gets a 50 Hz source and its cases on a 15 kHz CRT and a PAL TV. Run `cargo xtask screen gate`, open the picture, and store its values. A 15 kHz case reads within 1 % of the console, or names an accepted value with its reason.
7. **The bench line.** Add a line to `docs/hardware-checklist.md`: the width of the picture against the real console on one 15 kHz monitor, labelled `needs-hardware`.
