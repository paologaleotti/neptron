# Core definitions

One TOML file per libretro core. `neptron-library` embeds these files at build time and checks them at start.

## Format

| Key | Type | Meaning |
| --- | --- | --- |
| `format` | integer | Format version of the file. The only version is `1`. |
| `id` | string | Core id, equal to the file name. |
| `name` | string | Display name, equal to the core's `library_name`. |
| `library` | string | File name of the core's shared library. |
| `systems` | list of strings | Systems that the core runs, by the `folder` of `data/systems`. |
| `licence` | string | SPDX licence expression of the core. A licence with no SPDX id uses a `LicenseRef-` name. |
| `options` | table of strings, optional | Default core options, `key = "value"`. The frontend passes them to the core at launch. A key is ASCII letters, digits, `_` and `-`; a value is not empty and holds no `\|` or `;`. Each key and value must be one that the core announces: check it against the `option` lines of `tests/traces`. |
| `internal_resolution` | table, optional | The core option of a GL core that sets its internal resolution: `option` (the key), `native_lines` (the lines of the native picture of its systems, 1 to 1024), `values` (a table from each whole scale `k`, 1 to 16, to the option value for it; it must hold `1`), `machine_max` (optional: a table from a machine class, `pc`, `pi3`, `pi4` or `pi5`, to the largest `k` on that class, 1 to 16; a class with no entry has no limit of its own) and `apply` (optional, `live` or `restart`, default `live`: when the core takes a new value). The frontend sets the option by the rule of `docs/spec/internal-resolution.md`, section 2: native by default on every display; the value of the setting `display.internal_resolution` of the system or the game on a flat panel, at most 4x, at most `machine_max`, and at most the lines that the game covers on the screen; native on a CRT, on a TV and with scanlines on. With a limit of 1 on a class the row Internal resolution does not show there. A core with no table runs at its own default. |

| `pad_device` | table, optional | The analog pad of the core (ADR 0024): `id`, the device id that the core announces in `SET_CONTROLLER_INFO` (not 0, not 1, the joypad), and `name`, its name in the menus (printable ASCII, 1 to 16 characters). The setting `input.pad_type` chooses it (`analog`) or the joypad (`digital`). A core with no table gives every port the joypad. |
| `stick` | boolean, optional, default `false` | The pad of the consoles of the core has an analog stick. With `false`, the left stick of each player also moves the D-pad in a game, as it moves the menus. |
| `shoulder_triggers` | boolean, optional, default `false` | The pad of the consoles of the core has analog triggers: a pad with no L2 and no R2 presses them at full travel with L and R. |
| `machine` | table of tables, optional | Defaults for one machine class (ADR 0025): `[machine.pc]`, `[machine.pi3]`, `[machine.pi4]` or `[machine.pi5]`, each a table of strings as `options`. On its machine a value wins over `options`. It cannot name an owned key. |
| `machines` | list of strings, optional | The machine classes where the core runs: `pc`, `pi3`, `pi4`, `pi5`, each once. With no key the core runs on every class. A system has at most one core on each class and a core on at least one. The app keeps the cores of the class of the run (`Catalog::for_machine`); a system with no core on that class is hidden there (OP-118). |
| `bios_names` | table of strings, optional | The BIOS file name that the core opens for a game of each region, whatever its content: keys `ntsc-j`, `ntsc-u`, `pal`, values safe file names, each once. NEPTRON puts the BIOS that OP-119 picks under each name (`docs/spec/disc-games.md`, section 6.5). With no table the core finds its BIOS by content, and gets the first found entry of each region under its own name. |
| `bios_subfolder` | string, optional | The folder below the system folder where the core opens its BIOS files: a name of lower-case ASCII letters, digits, `-` and `_`. NEPTRON puts each BIOS copy and each name of `bios_names` there. With no key the copies go in the system folder itself. Flycast: `dc`. |
| `own_system_folder` | boolean, optional, default `false` | Every system of the core gets the system folder `state/system/<system>/`, with or without BIOS entries. Use it for a core that writes into its system folder. With `false`, a system with no BIOS entries gets `share/bios`, which the core must not write. |
| `in_place_files` | table, optional | The files that the core writes in place itself, so NEPTRON cannot give them its write rule: `save`, the patterns under the save folder of the core, and `system`, the patterns under its system folder, each a list of strings. A pattern is at most one folder name, then a file name where `*` matches any run of characters and `[AB]` one of the listed characters, or with `[A-D]` one of a range. Before each launch NEPTRON keeps a `.bak` of each regular file that a pattern names, when the file has no `.bak`. A changed file replaces its `.bak` only after a session that ended with a clean unload; else the `.bak` stays and its content also goes to a `.kept-<n>` file that no later launch overwrites. An empty file, or a file shorter than its `.bak`, never replaces a `.bak` that is not empty (`docs/spec/dreamcast.md`, section 5.2). A `system` pattern needs `own_system_folder = true`: else the system folder is the shared `bios` folder, and the catalog refuses the file. With no table, NEPTRON keeps no such copy. |
| `option` | list of tables, optional | The class of an option that NEPTRON owns or that the player sees (`docs/spec/core-options.md`, section 4). `key`; `class`, `owned` or `shown`. An owned entry has `rule = "fixed"` and its value in `options`, or a rule of the launch with a `values` table and no value in `options`: `rule = "cable"` with `values = { vga, interlaced }` takes the value for the cable signal of the monitor (`cable_signal`), and `rule = "region"` with `values = { pal, other }` takes `pal` for a game whose file name has the region `pal` (`docs/spec/dreamcast.md`, section 3.2). A shown entry has `label` (at most 21 characters), `help` (at most 88), `apply` (`live` or `restart`), optional `systems` (systems of the core whose pages show it; none: every system), optional `some_games` (`true` when the core declares the key only for some games: the launch then logs no `core option not used` line for it at its default), and `values`, a list of `{ value, label, help }` with two values or more, each label at most 14 characters and each help at most 88. Its default in `options` is one of its values. A key of `options` with no entry is a default that the player does not see. Every key and value must be one that the trace of the core announces. |

A key is added with a default or a new `format` value, and is never renamed. The parser refuses the key `states_after_load`, because every core gets the one rule of `neptron-session` after a state load (`docs/spec/save-states.md`, section 6.7).

An example of the `internal_resolution` table, for a core whose option `core_internal_resolution` takes `1x`, `2x` and `4x`, and that stays native on a Pi 4:

```toml
[internal_resolution]
option = "core_internal_resolution"
native_lines = 240
values = { 1 = "1x", 2 = "2x", 4 = "4x" }
machine_max = { pi4 = 1 }
```
 A key is never renamed or removed. The parser rejects an unknown key. Each system has exactly one core on each machine class where it shows.

## Default options

| Core | Options | Why |
| --- | --- | --- |
| `fceumm` | `fceumm_overscan_v_top = "0"`, `fceumm_overscan_v_bottom = "0"` | The full 256x240 picture. The core crops 8 lines at each edge by default |
| `snes9x` | `snes9x_overscan = "auto"` | 224 or 239 lines as the game asks. The default crops to 224 |
| `genesis_plus_gx` | `genesis_plus_gx_overscan = "disabled"` | No border. This is also the core's default |
| `fbneo` | `fbneo-vertical-mode = "disabled"`, `fbneo-force-60hz = "disabled"`, `fbneo-neogeo-mode = "DIPSWITCH"` | The core's own defaults, pinned. The BIOS of a Neo Geo set is shown (`docs/spec/core-options.md`, section 6.4). The renderer turns a vertical game by the rotation that the core asks for, and the rotation and the aspect that the core reports depend on the vertical mode. The mode follows the true rate of the game, so the core does not force 60 Hz |
| `pcsx_rearmed`, `beetle_psx_hw` | The owned and shown options of `docs/spec/playstation.md`, section 4 | No crop, no enhancement, the true rate, the region and BIOS of the disc, the memory card as save RAM. Each key with the line of its source |
| `flycast` | The owned and shown options of `docs/spec/dreamcast.md`, section 3 | The real BIOS, one memory card for each game, the coin, test and service buttons of the boards, no network feature, no overclock, no frame skip, no widescreen hack, no texture pack, no VMU screen and no crosshair over the game. Each key with the line of its source |

The policy crops overscan itself where the mode needs it, so the cores give the whole picture. Every option of this table is owned (`class = "owned"`, `rule = "fixed"`): a user value for it in a settings file is ignored. The PlayStation cores have shown options (`docs/spec/playstation.md`, section 4.1). FinalBurn Neo shows the BIOS of a Neo Geo set (`fbneo-neogeo-mode`) on the `neogeo` and `arcade` systems, with only the kinds whose file is in the player's `neogeo.zip` (`docs/spec/core-options.md`, section 6.4). Of the other cores none has a shown option.

FinalBurn Neo declares its options in `retro_load_game`, and the list depends on the game: it holds the DIP switches of the game. `docs/spec/arcade.md` proposes `fbneo-diagnostic-input = "Start + L + R"`, but the core does not declare that key for `robby` (and not for `gridlee`, tried first), so no trace shows its values and the file does not set it.

## Sources

Read on 2026-11-11, from each core's `master` branch at the commit below. The Buildroot packages pin their own commits; when a pin changes, check the library name, the extensions and the licence again.

| Core | Repository and commit | `library_name` and `valid_extensions` | Licence |
| --- | --- | --- | --- |
| `fceumm` | `libretro/libretro-fceumm`, `e0f3086a8104f8fbbe49a2615b10401504a9533f` | `src/drivers/libretro/libretro.c`: `FCEUmm`, `fds\|nes\|unf\|unif` | GPL version 2 "or (at your option) any later version", from the file headers, for example `src/fceu.c` |
| `snes9x` | `libretro/snes9x`, `fae2fea08f74180759ef540ee94259213f503480` | `libretro/libretro.cpp`: `Snes9x`, `smc\|sfc\|swc\|fig\|bs\|st` | The Snes9x licence in `LICENSE`: non-commercial use only |
| `genesis_plus_gx` | `libretro/Genesis-Plus-GX`, `b9c2316441978d4015ba30e9a95d9b0e6f8ee981` | `libretro/libretro.c`: `Genesis Plus GX`, `m3u\|mdx\|md\|smd\|gen\|bin\|cue\|iso\|chd\|bms\|sms\|gg\|sg\|68k\|sgd` | The Genesis Plus GX licence in `LICENSE.txt`: no sale, no commercial use |
| `fbneo` | `libretro/FBNeo`, `d7450cf138ef553c9ba00c86dd4fb5fb1d7646bb` (the pin of `os/package/libretro-fbneo`) | `tests/traces/fbneo.trace`: `FinalBurn Neo`, `zip\|7z\|cue\|ccd\|chd\|m3u` | The FB Neo licence in `src/license.txt`, with the MAME licence: no sale, no monetary profit, no requests for donations. It has no SPDX id, so the file names it `LicenseRef-FBNeo`. ADR 0014 records the decision |
| `pcsx_rearmed` | `libretro/pcsx_rearmed`, `921faa093e588c892d702b96419af2196f3d08dc` (the pin of `os/package/libretro-pcsx-rearmed`) | `frontend/libretro.c`, line 1250: `PCSX-ReARMed`, `bin\|cue\|img\|mdf\|pbp\|toc\|cbn\|m3u\|chd\|iso\|exe` | GPL-2.0-or-later (`COPYING` and the file headers); the libraries it compiles in are in `docs/spec/playstation.md`, section 1 |
| `beetle_psx_hw` | `libretro/beetle-psx-libretro`, `b76bfc5f3ea1e4894aa4dda5682cb3326d977921` (the pin of `os/package/libretro-beetle-psx-hw`) | `libretro_options.h`, lines 14 and 20: `Beetle PSX HW`, `exe\|cue\|toc\|ccd\|m3u\|pbp\|chd\|bin\|img\|iso`; the library is `mednafen_psx_hw_libretro.so` | GPL-2.0-or-later (`COPYING` and the Mednafen headers); OpenBIOS and libretro-common are MIT |
| `flycast` | `flyinghead/flycast`, tag `v2.7`, `5aa091fde632fb332c8d8c34e280d62dc951954c` (the pin of `os/package/libretro-flycast`) | `shell/libretro/libretro.cpp`, about line 2560: `Flycast`, `chd\|cdi\|elf\|cue\|gdi\|lst\|bin\|dat\|zip\|7z\|m3u` | GPL-3.0-only, the library as built: xBRZ allows the GPL version 3 and no later version. ADR 0031 lists every part |

The library file names follow the libretro convention `<core>_libretro.so`. RetroPie uses the same names, for example `genesis_plus_gx_libretro.so` in `scriptmodules/libretrocores/lr-genesis-plus-gx.sh`.
