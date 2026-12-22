# Core options

Task S05 of release 0.2. The owner answered the questions of section 8 on 2026-11-30 (OP-126). Task S03 (`docs/spec/pad-model.md`) added the Controller row and the setting `input.pad_type`; this spec builds on it.

The mission: as plug and play as possible, and an accurate, sharp picture on a CRT. A libretro core exposes many options. Most of them are not for the player: NEPTRON decides them, or a default per machine holds. A short list is for the player.

## 0. The owner's decisions

- Q1: a short page "Game options" that NEPTRON curates, in the quick menu of a game and under each system in Settings.
- Q2: a user value has the game level and the system level.
- Q3: no page with every option of a core in release 0.2.
- Q4: an option that needs a restart asks "Restart the game now?" with "Restart" and "Later". The save RAM is written before the restart.
- Q5: an option that NEPTRON owns is hidden.
- Q6: the first list: PlayStation "Dithering", "Steady 3D" (PC only, off by default, because the real console does not do it) and "Console logo at start"; Dreamcast "Game language"; Neo Geo "BIOS". The data of each core arrives with its system task (S10, S11); S05 builds the mechanism.

## 1. Before this task

| Part | What it did | Where |
| --- | --- | --- |
| Option API version | `GET_CORE_OPTIONS_VERSION` wrote 0. | `crates/neptron-libretro/src/ffi/env.rs` |
| `SET_VARIABLES` | Accepted. The host parses `"Description; default\|v2\|v3"`, at most 1,024 options. A second call replaces the list and keeps each value that is still valid. | `env.rs`, `src/options.rs` |
| `GET_VARIABLE`, `GET_VARIABLE_UPDATE` | The current value; `true` once after a value changed. | `OptionStore` |
| Version 1 and 2 calls, `SET_CORE_OPTIONS_DISPLAY`, the update display callback | Refused and logged. | `env.rs` |
| Held values (ADR 0016) | `Host::hold_options` keeps initial values and applies each one when the core declares its key, also inside `retro_load_game`. | `src/host.rs` |
| Launch | The session holds the `[options]` of the core file, then the value of the internal resolution rule, which wins. | `crates/neptron-session/src/session/launch.rs` |
| User values | None. A `[core.<name>]` table in a settings file was kept and reported as unknown keys (OP-022). | `crates/neptron-settings/src/parse.rs` |
| Menu | No core options page. | |

All four cores of section 6 fall back to the version 0 API when the frontend answers 0. Every one polls `GET_VARIABLE_UPDATE` in `retro_run` and reads all its options again, so a value set with `set_option` reaches the core. Some cores apply such a value only at load or at reset (section 3.3).

## 2. The host

The host answers `GET_CORE_OPTIONS_VERSION` with 2 (ADR 0025).

| Call | Answer |
| --- | --- |
| `SET_VARIABLES` | As before. The default is the first value. |
| `SET_CORE_OPTIONS`, `SET_CORE_OPTIONS_INTL` | `true`. The host reads each `retro_core_option_definition` (the `us` part of the `_INTL` form): key, description, info, the values with their labels, the default value. |
| `SET_CORE_OPTIONS_V2`, `SET_CORE_OPTIONS_V2_INTL` | `true`. As above, from `retro_core_option_v2_definition`. The host keeps no category. |
| `SET_CORE_OPTIONS_DISPLAY` | `true`. Sets the visible flag of the key. An unknown key is ignored. |
| `SET_CORE_OPTIONS_UPDATE_DISPLAY_CALLBACK` | `true`. The host keeps the callback and calls it after each change that `Host::set_option` makes. A null struct or callback removes it. |

A default value that is not in the list of its option makes the first value the default. A value list longer than `RETRO_NUM_CORE_OPTION_VALUES_MAX` (128) is cut. The held values of ADR 0016 apply to each form. A new declaration keeps the value of a key only when the frontend chose it (a held value that applied, or `set_option`); a value that nobody chose takes the new default, as a core that declares again at load with another default expects.

## 3. The model

### 3.1 Classes

| Class | Who sets the value | Shown to the player | Example |
| --- | --- | --- | --- |
| `owned` | NEPTRON, with a fixed value. A user value is ignored. | No | Overscan crop, rotation of FBNeo |
| `default` | The core file, for each machine class. | No | Frame skip on the Pi 3 |
| `shown` | The player, on the Game options page. The core file gives the default for each machine. | Yes | Dithering, Neo Geo BIOS |
| `core` | The core's own default: any option that the core file does not name. | No | Game fixes, debug options |

The kinds of owned option:

| Kind | Rule | Why NEPTRON owns it |
| --- | --- | --- |
| Internal resolution | `docs/spec/internal-resolution.md`, section 2 (its own table): native by default, the value of the NEPTRON setting `display.internal_resolution` within the limits of the display | The picture policy needs a whole scale. The player chooses through the row `Internal resolution` (section 5), not through a core option value. |
| Renderer | The GL renderer of `hw-render.md` | The host offers GL only. |
| Cable and video signal | `cable_signal(profile)`, `docs/spec/interlaced-systems.md`, section 8 (S11) | The monitor decides the signal. |
| Region and broadcast | The region of the game, `docs/spec/disc-games.md`, section 4 (S10, S11) | The BIOS and the rate follow the game. |
| BIOS | The BIOS check, `disc-games.md`, section 6 (S10, S11) | Real BIOS when found, the core's HLE BIOS when not. |
| Memory card | Case A of `disc-games.md`, section 8 | One card for each game. |
| Aspect, crop, overscan, picture offset, widescreen hacks, upscale and smoothing filters | A fixed value: the whole native picture, the aspect of the real machine | They fight the video policy and the picture position. |
| Interlace and deinterlace | The decisions of `interlaced-systems.md` | The policy decides 480i. |
| Rotation | A fixed value: the renderer turns the picture by the core's rotation | One code path for every turned game. |
| On-screen text of the core | Off | The UI of NEPTRON shows notices. |
| Frame rate forcing | Off | The mode follows the true rate of the game. |

S05 builds the fixed value (`rule = "fixed"`). The rules that need a fact of the game (region, BIOS, cable) come with S10 and S11, as new `rule` values.

### 3.2 Resolution

For each key, at launch, the first value that exists wins:

1. The owned value.
2. The user value at the game level, then at the system level.
3. The default of the core file for the machine class of the run.
4. The default of the core file for every machine (`[options]`).
5. The core's own default.

The resolver is pure code in `neptron-library`. It gives the `(key, value)` list that the session holds, and the user values it ignored, with the reason. The session holds the internal resolution value last, so it wins.

### 3.3 When a value applies

Each shown option has `apply = "live"` or `apply = "restart"` in the core file, from the core's source (section 6).

- `live`: in a game of that core and system, the app calls `Host::set_option` at once. The core reads it at its next `GET_VARIABLE_UPDATE`.
- `restart`: the app saves the value. In a game, a notice asks "Restart the game now?" with "Later" (the focus) and "Restart". "Restart" ends the game as "Quit game" does, so the session writes the save RAM (temp file, fsync, rename), and the run starts the same game again. "Later" closes the notice; the value applies at the next start. Outside a game no notice shows.

### 3.4 Where a user value is stored

A user value goes in the settings file of its level, in the table `[core.<core id>]`, for example `[core.fbneo]` in `systems/neogeo.toml`. The settings crate keeps these values in the layer and checks their form: a key of ASCII letters, digits, `_` and `-`; a value that is not empty and holds no `|` or `;`. A `[core]` table in `global.toml` is reported as a level that is not allowed. This closes OP-022.

### 3.5 Values that do not fit

None of these stops a launch. Each gives one line in the log at the launch.

- A user value for an owned key: ignored. The owned value wins.
- A user value for a key that is not shown on this system: ignored.
- A user value that is not one of the shown values: ignored. The next level applies.
- A key that the core does not declare by the end of the load (a new core version removed it): the host reports it, as for any held value. The page shows the row disabled with `Not used by this game`.
- A core file value that the core does not declare fails the data test against `tests/traces` at build time, as before.

The lines, as built (`core_pages::launch_lines`): `core option <key> = <value> at the game level is ignored: NEPTRON sets this option` (or `the option is not on the Game options page`, or `the page does not offer this value`), and `core option not used: the core has no option <key>`. A shown option with `some_games = true` gives no `core option not used` line when the core does not declare its key for the game and the player chose no value for it: the core then runs the game with its own default. A value that the player chose keeps the line, and so does every other option.

## 4. The core data format

`format` stays 1: every new key is optional and has a default (`data/cores/README.md`). The parser still rejects an unknown key.

| Key | Type | Meaning |
| --- | --- | --- |
| `[options]` | table of strings (exists) | Default for every machine. |
| `[machine.<class>]` | table of strings, optional | Default for one machine class. It wins over `[options]`. |
| `[[option]]` | list of tables, optional | One entry for each option that is `owned` or `shown`. |
| `option.key` | string | The core's key. |
| `option.class` | `"owned"` or `"shown"` | A key in `[options]` with no entry is `default`. |
| `option.rule` | `"fixed"`, `owned` only | The value of `[options]` for the key, which must exist. |
| `option.label` | string, `shown` only | The label, 21 characters at most. |
| `option.help` | string, `shown` only | The help text, 88 characters at most. |
| `option.apply` | `"live"` or `"restart"`, `shown` only | Section 3.3. |
| `option.systems` | list of strings, `shown` only, optional | The systems of the core that show it. Empty or missing: every system of the core. |
| `option.some_games` | boolean, `shown` only, optional | `true`: the core declares the key only for some games. Default `false`. |
| `option.values` | list of tables, `shown` only | `{ value, label, help }` in menu order; `help` is optional. The label has 14 characters at most, the help 88. Only these values are offered. |

The machine classes are `pc`, `pi3`, `pi4` and `pi5`. `neptron-platform` detects the GPU; the app reads the class from it:

| GPU | Class |
| --- | --- |
| Device tree compatible `brcm,bcm2711-vc5` | `pi4` |
| Device tree compatible `brcm,bcm2712-vc6`, or a driver `drm-rp1-dpi` or `drm-rp1-vec` | `pi5` (UNVERIFIED on a board: `docs/hardware-checklist.md`) |
| Device tree compatible `brcm,bcm2835-vc4` (Pi 3, Zero 2 W) | `pi3` |
| None of these, on an ARM build | `pi3`, the slowest |
| None of these, on any other build | `pc` |

The internal resolution takes its machine limit from the same class (`machine_max` of the `[internal_resolution]` table, `docs/spec/internal-resolution.md`, section 5).

Data tests: every key and every value of `[options]`, `[machine.*]` and `[[option]]` is in the trace of the core; every limit of this table holds; an owned key has its value in `[options]`; a shown option has two values or more, its default among them.

## 5. The pages

**In a game.** The first page of the quick menu shows `Game options` after `Controller type`. It opens a page with the row `Internal resolution` first, for a core that has it on this machine (`docs/spec/internal-resolution.md`, section 3), then one row for each shown option of the core on this system. With no row the Game options row is disabled with `None for this system`. A change is at the game level, and the keep prompt of the quick menu moves it to the system level, as every quick menu change. A row whose key the core does not declare, or hides with `SET_CORE_OPTIONS_DISPLAY`, is disabled with `Not used by this game`.

**In Settings.** The Settings page gets a panel `Systems`, after `Input`. It lists each system whose core has a `pad_device`, the row `Internal resolution` or a shown option. Each opens the page of the system, which writes at the system level: `Controller` (`input.pad_type`, disabled with `Not for this system` for a core with no `pad_device`), then `Internal resolution` (`display.internal_resolution`) when the core has it on this machine, then the shown options. With no such system the panel shows one information row `None yet`. The pages need no loaded core.

**A row.** The label of the core file, the value label and the source (`game`, `system`, `default`), in the settings row of `docs/spec/ui-layout.md`. Accept opens the options screen. The help box shows the help of the focused value, or the help of the option when the value has none.

**The row Internal resolution.** It is a NEPTRON setting, not a shown option of the core file: its texts, its values and its reasons are in `docs/spec/internal-resolution.md`, section 3. The core option that it sets stays owned. It is `live` for both 0.2 cores.

**Limits.** The data test proves that every text fits the smallest form: label 21, value label 14, help 88 (two lines of the landscape help box). Each reason has 24 characters at most: `None for this system` (20), `Not used by this game` (21), `Not for this system` (19), and the three reasons of the internal resolution row (22 at most).

**The restart notice.** Title `Restart the game now?`. Text: `<label> takes effect when the game starts again. The game writes its save first.` Buttons `Later` and `Restart`.

**Ids, as built.** The Game options page is `PageId(0x0203)`; the page of the system at place `n` of the catalog is `PageId(0x0300 + n)`. The Systems panel is `SYSTEMS_PAGE` (`RESERVED_ID_MIN + 14`), screen `systems`. A row of the Game options page has the key `0x0002_0000` plus its place; a row of the page of a system has `0x0003_0000 + 0x100 n` (Controller) plus 1 and the place of the option. The row Internal resolution has a fixed key, so the keys of the shown options do not move: `0x0002_FFFF` on the Game options page, `0x0003_0000 + 0x100 n + 0xFF` on the page of a system. A page row names the level of its page with `MenuItem::with_opens_at`; a notice names its title and its first button with `Notice::with_title` and `Notice::with_cancel`.

**The crawler.** It reaches every row of both pages with a test system whose core shows options and has an `[internal_resolution]` table, and finds no clipped text (`every_row_of_the_core_option_pages_is_reachable`).

## 6. The options of the 0.2 cores

Source: each core's `master` branch, read on 2026-11-30, the line where the option opens. "Restart" means that the core reads the value at once but applies it only at load or reset. "CHECK" marks a fact this spec could not confirm.

- PCSX ReARMed: `libretro/pcsx_rearmed`, `frontend/libretro_core_options.h`; logic in `frontend/libretro.c`, `update_variables`.
- Beetle PSX HW: `libretro/beetle-psx-libretro`, `libretro_core_options.h`; the prefix `beetle_psx_hw_` comes from `BEETLE_OPT` in `libretro_options.h`; logic in `libretro.c`, `check_variables`.
- Flycast: `flyinghead/flycast`, `shell/libretro/libretro_core_options.h`; the prefix `reicast_` comes from `libretro_core_option_defines.h`.
- FBNeo: `libretro/FBNeo`, `src/burner/libretro/retro_common.cpp`; logic in `libretro.cpp`, `check_variables`.

The tables of 6.1 to 6.3 are planned: S10 and S11 add the core files, with a trace of each core, and confirm every row there. No file exists for a core that the product does not ship.

### 6.1 PCSX ReARMed (Pi), planned for S10

| Key | Line | Class | Value | Apply |
| --- | --- | --- | --- | --- |
| `pcsx_rearmed_region` | 109 | owned | `auto` (the disc tells) | restart |
| `pcsx_rearmed_bios` | 124 | owned, BIOS rule | `auto` when a BIOS is found, `HLE` when not | restart |
| `pcsx_rearmed_show_bios_bootlogo` | 139 | shown, "Console logo at start" | `disabled` | restart |
| `pcsx_rearmed_memcard1`, `pcsx_rearmed_memcard2` | 154, 170 | owned | `libretro` (case A), `none` | restart |
| `pcsx_rearmed_dithering` | 331 | shown, "Dithering" | `enabled` | live |
| `pcsx_rearmed_frameskip_type` | 367 | default | `disabled`; `pi3`: `auto` (CHECK: to measure) | live |
| `pcsx_rearmed_display_fps_v2`, `pcsx_rearmed_display_info` | 437, 452 | owned | `disabled` | live |
| `pcsx_rearmed_fractional_framerate` | 466 | owned | `enabled`, the true rate (CHECK) | live |
| `pcsx_rearmed_scale_hires` | 510 | owned | `disabled` | live |
| `pcsx_rearmed_show_overscan` | 543 | owned | `auto` (CHECK: picture cases of S10) | live |
| `pcsx_rearmed_screen_centering` and `_x`, `_y`, `_h_adj` | 558 to 602 | owned | `auto`, 0, 0, 0 | live |
| `pcsx_rearmed_neon_interlace_enable_v2` | 617 | owned | `auto` (CHECK: `interlaced-systems.md`) | live |
| `pcsx_rearmed_neon_enhancement_enable` | 632 | owned | `disabled` (native size on a Pi) | live |
| `pcsx_rearmed_multitap` | 1033 | owned | `disabled` | live |

### 6.2 Beetle PSX HW (PC), planned for S10

| Key (`beetle_psx_hw_` +) | Line | Class | Value | Apply |
| --- | --- | --- | --- | --- |
| `renderer` | 309 | owned | `hardware_gl` | restart |
| `internal_resolution` | 291 | owned, `[internal_resolution]`; the player sets it through the row Internal resolution | `1x(native)` by default; also `2x`, `4x`, `8x`, `16x`; 240 native lines | live |
| `dither_mode` | 809 | shown, "Dithering" | `1x(native)`; also `disabled` | live |
| `pgxp_mode` | 1123 | shown, "Steady 3D" | `disabled` (OP-126); also `memory only` | live |
| `filter`, `widescreen_hack`, `aspect_ratio` | 841, 1714, 1935 | owned | `nearest`, `disabled`, `corrected` | live |
| `crop_overscan`, `image_crop`, `image_offset` | 1951, 1966, 1999 | owned | `disabled` (CHECK: the five widths of `interlaced-systems.md`) | live |
| `initial_scanline`, `last_scanline` and the PAL pair | 2131 to 2279 | owned | `0`, `239`; `0`, `287` | live |
| `deinterlacer`, `core_timing_fps` | 1891, 1877 | owned | CHECK: from `interlaced-systems.md` | live |
| `display_internal_fps`, `display_vram`, `pal_video_timing_override` | 1204, 1233, 1922 | owned | `disabled` | live |
| `region`, `override_bios` | 275, 259 | owned | `auto`, `disabled` | restart |
| `skip_bios` | 245 | shown, "Console logo at start" | `disabled` (the logo shows) | restart |
| `use_mednafen_memcard0_method`, `enable_memcard1`, `shared_memory_cards` | 1505, 1519, 1533 | owned | `libretro`, `disabled`, `disabled` | restart |

### 6.3 Flycast (Dreamcast, Naomi), planned for S11

| Key | Line | Class | Value | Apply |
| --- | --- | --- | --- | --- |
| `reicast_internal_resolution` | 282 | owned, `[internal_resolution]`; the player sets it through the row Internal resolution | `640x480` by default; 480 native lines; `2 = "1280x960"`, `3 = "1920x1440"`, `4 = "2560x1920"` | live |
| `reicast_cable_type` | 325 | owned, cable rule | `VGA`, or `TV (RGB)` for an interlaced signal | restart |
| `reicast_region`, `reicast_broadcast` | 111, 340 | owned, region rule | CHECK: what `Default` does | restart (CHECK) |
| `reicast_language` | 127 | shown, "Game language" | `English`; also `Japanese`, `German`, `French`, `Spanish`, `Italian` | restart (CHECK) |
| `reicast_hle_bios` | 146 | owned, BIOS rule | `disabled` when a BIOS is found, `enabled` when not | restart |
| `reicast_screen_rotation` | 357 | owned | `horizontal` (CHECK: `SET_ROTATION` for a turned Naomi game) | live |
| `reicast_widescreen_hack`, `reicast_widescreen_cheats`, `reicast_emulate_bba` | 713, 699, 239 | owned | `disabled` | restart |
| `reicast_per_content_vmus` | 1192 | owned | `VMU A1` (CHECK: the file place) | live |
| `reicast_auto_skip_frame`, `reicast_enable_dsp` | 661, 160 | default | core default; `pi4`: CHECK, to measure | CHECK |
| `reicast_threaded_rendering` | 633 | default | `enabled` (CHECK: with the shared GL context) | restart |

### 6.4 FBNeo (arcade, Neo Geo), in this task

Confirmed against `tests/traces/fbneo.trace`:

| Key | Class | Value | Apply |
| --- | --- | --- | --- |
| `fbneo-vertical-mode` | owned | `disabled` | live |
| `fbneo-force-60hz` | owned | `disabled` | live |

The BIOS of a Neo Geo set, from the source of the pinned core (`d7450cf138ef553c9ba00c86dd4fb5fb1d7646bb`), `src/burner/libretro/retro_common.cpp`:

| Key | Class | Default | Apply | Systems |
| --- | --- | --- | --- | --- |
| `fbneo-neogeo-mode` | shown, "BIOS" | `DIPSWITCH` (line 436) | restart | `neogeo`, `arcade` |

| Value | Label of the core (line) | NEPTRON label | What the core runs |
| --- | --- | --- | --- |
| `DIPSWITCH` | Use bios set in BIOS dipswitch (427) | Game default | The BIOS that the BIOS switch of the set selects |
| `MVS_EUR` | MVS Europe/Asia (English) (428) | MVS Europe | An MVS Europe BIOS file of `neogeo.zip`: `sp-s3.sp1`, `sp-s2.sp1`, `sp-s.sp1`, `sp-45.sp1` |
| `MVS_USA` | MVS USA (English - Censored) (429) | MVS USA | `sp-u2.sp1`, `sp1-u2`, `sp-e.sp1`, `sp1-u4.bin`, `sp1-u3.bin` |
| `MVS_JAP` | MVS Japan (Japanese) (430) | MVS Japan | `vs-bios.rom`, `sp-j2.sp1`, `sp1.jipan.1024`, `sp-j3.sp1`, `japan-j3.bin`, `sp1-j3.bin` |
| `AES_EUR` | AES Europe/Asia (English) (431) | AES Europe | `neo-epo.bin` |
| `AES_JAP` | AES Japan (Japanese) (432) | AES Japan | `neo-po.bin` |
| `UNIBIOS` | UNIBIOS (433) | UniBIOS | `uni-bios_4_0.rom` down to `uni-bios_1_0.rom` |

The file names come from the table `neogeo_bioses` (lines 12 to 46). The core marks a BIOS as there when it finds the file in the archives of the set, by its CRC (`set_neogeo_bios_availability`, lines 863 to 873). `check_variables` gives each value its mode (lines 1750 to 1771). The facts that decide the behaviour:

- The core declares the key only for a Neo Geo cartridge set with a BIOS switch whose default is 0 (`evaluate_neogeo_bios_mode`, lines 911 to 950; `set_environment`, lines 1089 to 1099). For any other set the row is disabled with `Not used by this game`, and the core runs the BIOS of the set. A Neo Geo set can be in the `arcade` folder too, so the row is on both systems. The library knows the board of a set only from the arcade index, which a game run does not always read, so the row does not test the board. The entry has `some_games = true` (section 4), so the launch of another game logs no `core option not used` line for the key at its default.
- The core sets the BIOS at load and at reset (`set_neo_system_bios`, called from `retro_load_game` and `retro_reset` of `libretro.cpp`), so the option applies at a restart.
- With no BIOS of the chosen kind in `neogeo.zip`, the core logs "No bios found for requested mode, falling back to DIPSWITCH" (line 906) and runs the BIOS of the switch.

So the row lists only the kinds that the core finds, and Game default always. The app decides as the core does: by the CRC-32 of the entries, not by their names (`set_neogeo_bios_availability`, lines 863 to 873). The core takes a BIOS from any archive of the set: the set, its parent and `neogeo` (`open_archive` and `locate_archive` of `libretro.cpp`), each in the folder of the game, `bios/fbneo` and `bios`. At the boot of each run the app reads the central directory (names and CRC-32, no data) of the archives that it can know:

- `neogeo.zip` in each of the three places, for each system that shows the row. Outside a game run the folder of the game is the ROM folder of the system.
- In a game run, also the archive of the set and, when the arcade index gives one, the archive of its parent, in the same places.

`neptron_library::arcade::neo_geo_bios_values` decides the kinds from the CRC-32 with the table `neogeo_bioses`. No archive gives Game default alone and no line. An archive that is there and cannot be read gives Game default alone (if no other archive offers more) and a line in the log of the run with its path. A stored value that the row no longer lists runs as Game default: the row shows Game default, the stored value stays in its file, and the launch logs once that the value is ignored (`IgnoreReason::NotOffered`).

The gaps, each with Game default as the result, which the core always runs:

- The core also opens `neogeo.7z` (and a `.7z` set). The app reads only zip files, so a BIOS in a 7z archive is not offered.
- With patched romsets on, the core also opens `bios/fbneo/patched/neogeo.zip` and matches there by name, not by CRC. The app does not read that folder, so such a BIOS is not offered.
- Outside a game run the app reads the main ROM folder of the system, not its alias folders (`aliases` in `data/systems`, for example `roms/fbneo` for `arcade`). A BIOS that is only in an alias folder is offered in a game run from that folder, and not on the page of the system in Settings.

`tests/traces/fbneo-neogeo.options` holds the option line of the key as the trace program prints it, from the source of the pinned core: the key, the default, the seven values and the description of the English string table (`retro_string.cpp`, entry 57). `cargo xtask core-trace --sets DIR` compares it byte for byte with a run of an owner's Neo Geo set (`--bless` writes it). The data test reads it for FinalBurn Neo beside the robby trace, which does not declare the key.

The overscan keys of FCEUmm, Snes9x and Genesis Plus GX in their `[options]` become owned: they crop the picture that the policy crops itself.

## 7. Contracts, tests, work

**Contracts.** All additions. ADR 0025.

1. `neptron-libretro`: the version 2 answer and the calls of section 2; `CoreOption` gets `label` of each value, `info`, `default` and `visible`.
2. `data/cores`: `[machine.<class>]` and `[[option]]`, format 1.
3. Settings files: `[core.<core id>]` at the game and the system level.
4. `neptron-ui`: `MenuItem::opens_at` (the level of the page that a row opens), and a `title` and a cancel label for a notice with a choice; the panel `Systems`.
5. `neptron-session` re-exports `CoreOption`, `OptionError`, `LogLevel` and `LogSource` of the host for the app.
6. The app: `Runtime::machine`.

**Tests, as built.** The app tests of `apps/neptron/tests/app/core_options.rs` run the test core with `options_v2` on a test system whose core file owns the mode, shows the level (live, with a Pi 4 default), the restart option and an option that the test core does not declare.

- `neptron-libretro`: each call of section 2 with a fake core; a default that is not in the list; the display callback after `set_option`.
- `neptron-library`: the parser of the new keys and every refused form; each step of the resolution; the data test against the traces.
- `neptron-settings`: the `[core]` values at each level, their edit and the refused forms.
- The test core (`options_v2`) declares with version 2, hides one option, gives a display callback, declares `neptron_testcore_restart` that it reads only at load, and logs `option <key> = <value>` at load and after each update.
- App, through the rig: the default of each machine class; a user value at the game and at the system level; a live change in a game; a restart change with Restart and with Later; an owned key in a user file; a removed option; the crawler on both pages; scenes and goldens of the page in landscape and portrait.

## 8. Questions for the owner

Answered in section 0. The recommendation of each question was taken, with one addition to Q6: "Steady 3D" is off by default.
