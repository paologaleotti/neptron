# Core options

Task S05 of release 0.2. This spec is the design step: it writes no product code. Section 9 holds the questions for the owner. No implementer starts before the owner answers them.

The mission: as plug and play as possible, and an accurate, sharp picture on a CRT. A libretro core exposes many options. Most of them are not for the player: NEPTRON decides them, or a default per machine holds. A short list is for the player.

## 1. Today

| Part | What it does | Where |
| --- | --- | --- |
| Option API version | `GET_CORE_OPTIONS_VERSION` writes 0. | `crates/neptron-libretro/src/ffi/env.rs` |
| `SET_VARIABLES` | Accepted. The host parses `"Description; default\|v2\|v3"`, at most 1,024 options. A second call replaces the list and keeps each value that is still valid. | `env.rs`, `src/options.rs` (`OptionStore::declare`) |
| `GET_VARIABLE` | The current value, or `false` for an unknown key. | `env.rs`, `OptionStore::value` |
| `GET_VARIABLE_UPDATE` | `true` once after a value changed. | `OptionStore::take_update` |
| `SET_CORE_OPTIONS`, `_INTL`, `_V2`, `_V2_INTL`, `SET_CORE_OPTIONS_DISPLAY`, `SET_CORE_OPTIONS_UPDATE_DISPLAY_CALLBACK` | Refused and logged: "only the version 0 option API is supported". | `env.rs` |
| Held values (ADR 0016) | `Host::hold_options` keeps initial values and applies each one when the core declares its key, also inside `retro_load_game`. `held_option_report` names the values that never applied. | `src/host.rs`, `docs/spec/libretro-host.md` |
| Live change | `Host::set_option` checks the key and the value and sets the update flag. Only the internal resolution rule uses it today. | `crates/neptron-session/src/session/hw.rs` (`pick_scale`) |
| Launch | The session holds the `[options]` of the core file, then the value of the internal resolution rule, which wins. It counts refused values in `refused_options`. | `crates/neptron-session/src/session/launch.rs` |
| Core data | `[options]` (one value per key, every machine) and `[internal_resolution]`. The parser rejects an unknown key. | `data/cores/README.md`, `crates/neptron-library/src/catalog.rs` |
| Machine | `Machine::Pc` or `Machine::RaspberryPi`, from the target architecture at build time. | `crates/neptron-session/src/scale.rs`, `apps/neptron/src/shell/boot.rs` |
| User values | None. A `[core.<name>]` table in a settings file is kept and reported as unknown keys (OP-022). | `crates/neptron-settings/src/parse.rs` |
| Menu | No core options page. `Session::host_mut` exists "for `set_option` from the quick menu", but no page uses it. | `crates/neptron-session/src/session.rs` |
| Test core | Three options by `SET_VARIABLES`: two at `retro_set_environment`, one DIP option at load, and the scale option of the GL script. | `crates/neptron-testcore/src/options.rs` |

All four cores of section 6 fall back to the version 0 API when the frontend answers 0. They then lose their categories, their value labels and their help text, and the default value is the first in the list. Every core polls `GET_VARIABLE_UPDATE` in `retro_run` and reads all its options again, so a value set with `set_option` reaches the core. Some cores apply such a value only at load or at reset (section 3.3).

## 2. Decisions in this spec

1. The host keeps the version 0 API in 0.2. NEPTRON writes its own label, value labels and help text for each option that a player sees. Those texts must fit the UI rules, and the core's texts do not. Version 2 support is a later task, for the "all options" page if the owner wants one (Q3).
2. Each option of a core is in one of four classes (section 3.1).
3. A user value lives in the settings files, at the game and the system level (Q2).
4. The core data names the options that a player sees, with their values. The Settings menu can then show them when no core is loaded.

## 3. The model

### 3.1 Classes

| Class | Who sets the value | Shown to the player | Example |
| --- | --- | --- | --- |
| `owned` | NEPTRON, by a rule or by a fixed value. A user value is ignored. | No (Q5) | Internal resolution, cable, BIOS, aspect |
| `default` | The core file, for each machine. | No in 0.2 | Frame skip on the Pi 3 |
| `shown` | The player, on the core options page. The core file gives the default for each machine. | Yes | Dithering, Neo Geo BIOS |
| `core` | The core's own default. Any option that the core file does not name. | No in 0.2 | Game fixes, debug options |

The kinds of owned option:

| Kind | Rule | Why NEPTRON owns it |
| --- | --- | --- |
| Internal resolution | `docs/spec/hw-render.md`, section 4 (exists) | The picture policy needs a whole scale. |
| Renderer | The GL renderer of `hw-render.md` | The host offers GL only. |
| Cable and video signal | `cable_signal(profile)`, `docs/spec/interlaced-systems.md`, section 8 | The monitor decides the signal. |
| Region and broadcast | The region of the game, `docs/spec/disc-games.md`, section 4 | The BIOS and the rate follow the game. |
| BIOS | The BIOS check, `disc-games.md`, section 6 | Real BIOS when found, the core's HLE BIOS when the core has one and no file is found. |
| Memory card | Case A of `disc-games.md`, section 8 | One card for each game. |
| Aspect, crop, overscan, picture offset, widescreen hacks, upscale and smoothing filters | A fixed value: the whole native picture, the aspect that the core reports from the real machine | They fight the video policy and the picture position. |
| Interlace and deinterlace | The decisions of `interlaced-systems.md` | The policy decides 480i. |
| Rotation | A fixed value: the renderer turns the picture by the core's rotation (`docs/spec/tate.md`) | One code path for every turned game. |
| On-screen text of the core (FPS counters, info messages) | Off | The UI of NEPTRON shows notices. |
| Frame rate forcing (force 60 Hz, PAL timing override) | Off | The mode follows the true rate of the game. |
| Audio rate | The device rate of `docs/spec/pacing-audio.md` | One resampler. |

Frame skip and dithering are not owned. Frame skip is a `default`: a slow machine needs it, a PC does not. Dithering is `shown`: the real hardware dithers, and some players do not like it.

### 3.2 Resolution

For each key, at launch, the first value that exists wins:

1. The owned rule or the owned fixed value.
2. The user value at the game level, then at the system level.
3. The default of the core file for the machine class of the run.
4. The default of the core file for every machine (`[options]`).
5. The core's own default.

The resolver is pure code in `neptron-session`. It returns the `(key, value)` list that the session gives to `hold_options`. The internal resolution value stays last in that list, as today.

### 3.3 When a value applies

Each shown option has `apply = "live"` or `apply = "restart"` in the core file. The value comes from the core's source (section 6).

- `live`: the page calls `set_option` at once. The core reads it at its next `GET_VARIABLE_UPDATE`.
- `restart`: the page saves the value. The game must start again before the value applies (Q4).
- An owned rule that changes during a game (the monitor changes) uses `set_option` only for a `live` option. The internal resolution does this today. A `restart` owned option, for example the Flycast cable, keeps its value until the next launch.

### 3.4 Where a user value is stored

A user value goes in the settings file of its level, in the table `[core.<core id>]`, for example `[core.pcsx_rearmed]` in `systems/psx.toml`. Each system has exactly one core, so the system level is "this core for this system". This closes OP-022: the settings crate checks the key and the value against the shown options of the core file, not against the static schema.

### 3.5 A removed or renamed option, an unknown value

- A core file value that the core does not declare fails the data test against `tests/traces` at build time, as today. A new core pin that renames a key fails the same test.
- A user value whose key the core does not declare at the launch stays in the file, is not given to the core, and is logged once. A value of the core file that is not in the core's list is refused by the host and counted in `refused_options`, as today.
- A user value that is not a value of the shown option in the core file is ignored and logged once. The page shows the value in use and its source.
- A user value for an owned or a `default` option is ignored. The settings parser reports it as an unknown key, as today.

## 4. The core data format

`format` stays 1: every new key is optional and has a default (`data/cores/README.md`). The parser still rejects an unknown key.

| Key | Type | Meaning |
| --- | --- | --- |
| `[options]` | table of strings (exists) | Default for every machine. |
| `[machine.<class>]` | table of strings, optional | Default for one machine class. It wins over `[options]`. |
| `[[option]]` | list of tables, optional | One entry for each option that is `owned` or `shown`. |
| `option.key` | string | The core's key. |
| `option.class` | `"owned"` or `"shown"` | A key in `[options]` with no entry is `default`. |
| `option.rule` | string, `owned` only | `fixed` (the value of `[options]`), `region`, `bios`, `cable`, `audio_rate`. `internal_resolution` stays in its own table. |
| `option.map` | table, with `rule` | The rule result to the core value, for example `{ ntsc-j = "Japan", ntsc-u = "USA", pal = "Europe", unknown = "Default" }`. |
| `option.label` | string, `shown` only | The NEPTRON label, 21 characters at most. |
| `option.help` | string, `shown` only | The help text, 88 characters at most. |
| `option.apply` | `"live"` or `"restart"`, `shown` only | Section 3.3. |
| `option.values` | list of tables, `shown` only | `{ value = "<core value>", label = "<NEPTRON text>", help = "<optional>" }`, in menu order. Only these values are offered. |

The machine classes are `pc`, `pi3`, `pi4` and `pi5`. A Zero 2 W is `pi3`. The app reads the class at boot from `/sys/firmware/devicetree/base/compatible` on ARM (`raspberrypi,3-model-b`, `raspberrypi,3-model-b-plus`, `raspberrypi,model-zero-2-w`, `raspberrypi,4-model-b`, `raspberrypi,5-model-b`; UNVERIFIED on hardware: a line in `docs/hardware-checklist.md`). An unknown ARM board is `pi3`, the slowest. `Machine` in `scale.rs` gets these four values; the internal resolution rule treats every Pi as today.

An example:

```toml
[options]
pcsx_rearmed_neon_enhancement_enable = "disabled"
pcsx_rearmed_dithering = "enabled"

[machine.pi3]
pcsx_rearmed_frameskip_type = "auto"

[[option]]
key = "pcsx_rearmed_neon_enhancement_enable"
class = "owned"
rule = "fixed"

[[option]]
key = "pcsx_rearmed_dithering"
class = "shown"
label = "Dithering"
help = "The dot pattern of the real console. It hides colour bands."
apply = "live"
values = [
  { value = "enabled", label = "On" },
  { value = "disabled", label = "Off" },
]
```

Data tests: every key and value is in the trace of the core; every shown value has a label; every label, value label and help fits its limit; `[machine.<class>]` names a known class; an owned `rule` has its `map` when it needs one.

## 5. The menu page

**Where.** One page, "Game options", with the same rows in two places (Q1):

- In the quick menu of a game: the rows of the running core. A change is at the game level, and the keep prompt of the quick menu moves it to the system level, as for every quick menu change.
- In Settings, under each system that has shown options: "Settings > Systems > PlayStation > Game options". A change is at the system level. The page needs no loaded core, because the core file holds the values.

**A row.** The label of the core file, the value label, and the source (`game`, `system`, `default`), in the settings row of `docs/spec/ui-layout.md`: `OneLine` holds a label of 21, a value of 14 and a source of 7 characters; `Stacked` holds 32, 22 and 7. Accept opens the options screen. The help box shows `option.help`, then the help of the focused value.

**Limits.** The core file limits make every text fit the smallest form: label 21 characters, value label 14, help 88 (two lines of the landscape help box). A disabled row shows a reason of 24 characters at most:

| Reason | Characters |
| --- | --- |
| "Applies at next start" | 21 |
| "Not used by this game" | 21 |

The core's own description is never shown on this page. Core descriptions are long, some carry "Restart Required" in the label, and they hold texts that do not apply to NEPTRON. A core file label is short by rule, and the data test proves it.

**A restart option in a game.** The row value changes and the source shows `game`. The help box shows "Applies at next start". What happens next is Q4.

**The crawler.** The crawler must reach each shown row in both places and find no clipped text. It needs: the test core file (section 7) with one `live` and one `restart` shown option, and an owned option; the shown options as page rows that the UI tree lists with their page ids; and a system page under Settings for the test system. The crawler also checks that no owned key shows as a row.

## 6. The options of the 0.2 cores

Source: each core's `master` branch, read on 2026-11-30, the line where the option opens. The Buildroot pins of task S10 and S11 must be checked against these lines when they are set.

- PCSX ReARMed: `libretro/pcsx_rearmed`, `frontend/libretro_core_options.h`; logic in `frontend/libretro.c`, `update_variables`.
- Beetle PSX HW: `libretro/beetle-psx-libretro`, `libretro_core_options.h`; the prefix `beetle_psx_hw_` comes from `BEETLE_OPT` in `libretro_options.h`; logic in `libretro.c`, `check_variables`.
- Flycast: `flyinghead/flycast`, `shell/libretro/libretro_core_options.h`; the prefix `reicast_` comes from `libretro_core_option_defines.h`; logic in `shell/libretro/libretro.cpp`.
- FBNeo: `libretro/FBNeo`, `src/burner/libretro/retro_common.cpp` (the option definitions); logic in `libretro.cpp`, `check_variables`.

"Restart" means that the core reads the value at once but applies it only at load or reset. "CHECK" marks a fact this spec could not confirm.

### 6.1 PCSX ReARMed (Pi)

| Key | Line | Class | Value | Apply |
| --- | --- | --- | --- | --- |
| `pcsx_rearmed_region` | 109 | owned, fixed | `auto` (the disc tells) | restart |
| `pcsx_rearmed_bios` | 124 | owned, `bios` | `auto` when a BIOS is found, `HLE` when not | restart |
| `pcsx_rearmed_show_bios_bootlogo` | 139 | shown, "Console logo at start" | `disabled` | restart |
| `pcsx_rearmed_memcard1` | 154 | owned, fixed | `libretro` (case A) | restart |
| `pcsx_rearmed_memcard2` | 170 | owned, fixed | `none` (case C is not used) | restart |
| `pcsx_rearmed_dithering` | 331 | shown, "Dithering" | `enabled` | live |
| `pcsx_rearmed_frameskip_type` | 367 | default | `disabled`; `pi3`: `auto` (CHECK: to measure) | live |
| `pcsx_rearmed_display_fps_v2`, `pcsx_rearmed_display_info` | 437, 452 | owned, fixed | `disabled` | live |
| `pcsx_rearmed_fractional_framerate` | 466 | owned, fixed | `enabled`, the true rate (CHECK: the rate in the trace) | live |
| `pcsx_rearmed_scale_hires` | 510 | owned, fixed | `disabled` | live |
| `pcsx_rearmed_show_overscan` | 543 | owned, fixed | `auto`, the whole picture (CHECK: picture cases of S10) | live |
| `pcsx_rearmed_screen_centering` and `_x`, `_y`, `_h_adj` | 558 to 602 | owned, fixed | `auto`, 0, 0, 0 | live |
| `pcsx_rearmed_neon_interlace_enable_v2` | 617 | owned, fixed | `auto` (CHECK: against `interlaced-systems.md`) | live |
| `pcsx_rearmed_neon_enhancement_enable` | 632 | owned, fixed | `disabled` (native size on a Pi) | live |
| `pcsx_rearmed_multitap` | 1033 | owned, fixed | `disabled` (`docs/spec/input-players.md`) | live |
| `pcsx_rearmed_spu_interpolation` | 909 | default | `simple` | live |

### 6.2 Beetle PSX HW (PC)

| Key (`beetle_psx_hw_` +) | Line | Class | Value | Apply |
| --- | --- | --- | --- | --- |
| `renderer` | 309 | owned, fixed | `hardware_gl` | restart |
| `internal_resolution` | 291 | owned, `[internal_resolution]` | `1x(native)`, `2x`, `4x`, `8x`, `16x`; 240 native lines | live |
| `dither_mode` | 809 | shown, "Dithering" | `1x(native)`; also `internal resolution`, `disabled` | live |
| `filter` | 841 | owned, fixed | `nearest` | live |
| `pgxp_mode` | 1123 | shown, "Steady 3D" | `disabled`; also `memory only` | live |
| `widescreen_hack` | 1714 | owned, fixed | `disabled` | live |
| `aspect_ratio` | 1935 | owned, fixed | `corrected` | live |
| `crop_overscan` | 1951 | owned, fixed | `disabled` (CHECK: the five widths of `interlaced-systems.md`) | live |
| `image_crop`, `image_offset` | 1966, 1999 | owned, fixed | `disabled` | live |
| `initial_scanline`, `last_scanline` | 2131, 2184 | owned, fixed | `0`, `239` | live |
| `initial_scanline_pal`, `last_scanline_pal` | 2226, 2279 | owned, fixed | `0`, `287` | live |
| `deinterlacer`, `core_timing_fps` | 1891, 1877 | owned, fixed | CHECK: from `interlaced-systems.md`, decision 5 | live |
| `pal_video_timing_override` | 1922 | owned, fixed | `disabled` | live |
| `display_internal_fps`, `display_vram` | 1204, 1233 | owned, fixed | `disabled` | live |
| `region`, `override_bios` | 275, 259 | owned, fixed | `auto`, `disabled` | restart |
| `skip_bios` | 245 | shown, "Console logo at start" (inverted labels) | `disabled` (the logo shows) | restart |
| `use_mednafen_memcard0_method`, `enable_memcard1`, `shared_memory_cards` | 1505, 1519, 1533 | owned, fixed | `libretro`, `disabled`, `disabled` | restart |
| `cd_access_method` | 210 | default | `sync` | restart |

### 6.3 Flycast (Dreamcast, Naomi)

| Key | Line | Class | Value | Apply |
| --- | --- | --- | --- | --- |
| `reicast_internal_resolution` | 282 | owned, `[internal_resolution]` | 480 native lines; `1 = "640x480"`; the other strings CHECK in the trace | live |
| `reicast_cable_type` | 325 | owned, `cable` | `Vga` to `VGA`, `Interlaced` to `TV (RGB)` | restart |
| `reicast_region` | 111 | owned, `region` | `Japan`, `USA`, `Europe`; unknown to `Default` (CHECK: what `Default` does) | restart (CHECK) |
| `reicast_broadcast` | 340 | owned, `region` | `pal` to `PAL`, else `NTSC` (CHECK) | restart (CHECK) |
| `reicast_language` | 127 | shown, "Game language" | `English`; also `Japanese`, `German`, `French`, `Spanish`, `Italian` | restart (CHECK) |
| `reicast_hle_bios` | 146 | owned, `bios` | `disabled` when a BIOS is found, `enabled` when not | restart |
| `reicast_screen_rotation` | 357 | owned, fixed | `horizontal` (CHECK: the core then reports `SET_ROTATION` for a turned Naomi game) | live |
| `reicast_widescreen_hack`, `reicast_widescreen_cheats` | 713, 699 | owned, fixed | `disabled` | restart |
| `reicast_emulate_bba` | 239 | owned, fixed | `disabled` | restart |
| `reicast_per_content_vmus` | 1192 | owned, fixed | `VMU A1` (CHECK: where the file goes; case B) | live |
| `reicast_auto_skip_frame` | 661 | default | `disabled`; `pi4`: `some` (CHECK: to measure) | CHECK |
| `reicast_enable_dsp` | 160 | default | `enabled`; `pi4`: CHECK, to measure | CHECK |
| `reicast_threaded_rendering` | 633 | default | `enabled` (CHECK: with the shared GL context of `hw-render.md`) | restart |
| `reicast_alpha_sorting` | 371 | default | `per-triangle (normal)` | live |
| `reicast_pvr2_filtering` | 558 | owned, fixed | `disabled` | CHECK |

There is no `boot_to_bios` option and no `enable_purupuru` option on master; the `reicast_device_port<N>_slot<M>` keys replace the second.

### 6.4 FBNeo (arcade, Neo Geo)

| Key | Line | Class | Value | Apply |
| --- | --- | --- | --- | --- |
| `fbneo-vertical-mode` | 104 | owned, fixed (exists) | `disabled` | live |
| `fbneo-force-60hz` | 121 | owned, fixed | `disabled` | CHECK |
| `fbneo-frameskip-type` | 174 | default | `disabled`; `pi3`: CHECK, to measure | live |
| `fbneo-samplerate` | 281 | owned, `audio_rate` | `48000` | restart |
| `fbneo-neogeo-mode` | 419 | shown, "Neo Geo BIOS" | `DIPSWITCH` ("Arcade (set)"); also `MVS_EUR`, `MVS_USA`, `MVS_JAP`, `AES_EUR`, `AES_JAP`, `UNIBIOS` | restart |
| `fbneo-memcard-mode` | 438 | owned, fixed | `per-game` (CHECK: the file place) | restart |
| `fbneo-diagnostic-input` | 230 | default | as `docs/spec/arcade.md`: the core's `Hold Start` until a trace shows the key | live |
| `fbneo-hiscores` | 253 | default | `enabled` | CHECK |
| `fbneo-dipswitch-<driver>-<name>` | `libretro.cpp` 574 | `core` in 0.2 | the driver's default | live; some need a restart |

FBNeo changes some value strings with the frontend language (`retro_common.cpp`, 983 to 1103). NEPTRON reports English, so the English strings apply (CHECK in the trace).

## 7. Contracts, ADR, tests, work

**Contracts that change.**

1. `data/cores` format: `[machine.<class>]` and `[[option]]`, optional, format 1 (README and parser in `neptron-library`).
2. Settings files: `[core.<core id>]` at the game and the system level becomes a real value, checked against the core data. This closes OP-022.
3. `neptron-session`: `Machine` gets `Pc`, `Pi3`, `Pi4`, `Pi5`; `GameConfig` gets the resolved option list and the facts the owned rules need (region, BIOS found, cable signal).
4. `neptron-ui`: a new page id for "Game options" and a system page under Settings.
5. `neptron-libretro`: no change of the host contract. The API version stays 0.

**ADR.** Yes, one: "Core option classes and user values". It records the four classes, the resolution order, the settings namespace and the choice of NEPTRON texts over version 2 texts.

**Tests.**

- Pure: the resolver (each step of section 3.2 wins over the next, each owned rule with each input, a removed key, an unknown value); the parser of the new keys and every rejected form; the machine class from each `compatible` string.
- Data: section 4 checks on the four 0.2 core files, against their traces.
- The test core declares a fourth option, `neptron_testcore_restart` (`off`, `on`), that it reads only in `retro_load_game`, and writes each option value it reads into the frame hash. Its core file in `neptron-testkit` has one owned, one live shown and one restart shown option.
- Integration: a live change reaches the core in the next frame; a restart change does not reach it before the next launch; a game value wins over a system value.
- App: the crawler (section 5); a scene and a golden of the page in landscape and portrait.

**Work, in commit order.**

| # | Commit | Size |
| --- | --- | --- |
| 1 | `docs(adr)`: the ADR | S |
| 2 | `feat(library)`: the new keys of the core data, the parser, the data tests | M |
| 3 | `feat(session)`: the machine classes and their detection | S |
| 4 | `feat(settings)`: the `[core.<id>]` values, checked against the core data | M |
| 5 | `feat(session)`: the resolver and the owned rules at launch | M |
| 6 | `feat(testcore)`: the restart option and the option values in the frame | S |
| 7 | `feat(ui)`: the Game options page and its rows | M |
| 8 | `feat(app)`: the page in the quick menu and in Settings, the keep prompt, the crawler | M |
| 9 | `feat(data)`: the options of the four 0.2 cores (with S10 and S11, after their traces) | M |

About 2,500 lines with tests. Commit 9 depends on the traces of S10 and S11; the rows marked CHECK are confirmed there.

## 8. Not in this spec

- Version 2 of the option API, its categories and its visibility callback.
- An editor for DIP switches.
- The Pi frame skip values: they need a bench measurement on each board (`docs/hardware-checklist.md`).

## 9. Questions for the owner

**Q1. Does the player see a core options page in 0.2?**
- A: no page; NEPTRON decides every option.
- B: a short "Game options" page, with only the options that NEPTRON lists, in the quick menu and under each system in Settings.
- C: as B, in the quick menu only.

Recommendation: B. The list is short (one to three rows per core), and the Settings place lets a player set a system before a game starts.

**Q2. Where does a player's value apply?**
- A: this game and this system, with the keep prompt of the quick menu, as every other quick menu change.
- B: the system only.
- C: as A, plus all games of the core.

Recommendation: A. It is the rule the player knows already. Each system has one core, so the system level covers the core.

**Q3. Is there an advanced page with every option of the core?**
- A: no, not in 0.2.
- B: yes, under a "More options" row, with the core's own texts shortened, behind a warning.

Recommendation: A. The core's texts do not fit, and many options break the picture or the saves. Add it later with the version 2 API if players ask.

**Q4. A changed option needs a restart of the game. What happens?**
- A: the value is saved, and the row says "Applies at next start".
- B: a question "Restart the game now?" with "Restart" and "Later". "Restart" saves the game RAM and starts the game again.
- C: the game restarts at once.

Recommendation: B. The player sees the result at once and decides. The save RAM is written first.

**Q5. Does the player see the options that NEPTRON owns?**
- A: no, they are hidden.
- B: yes, dim, with the reason "Set by NEPTRON".

Recommendation: A. A dim row that never changes adds noise, and the page stays short. This matters only with Q3 B.

**Q6. Which options are shown?** The first list is: PlayStation "Dithering", "Steady 3D" (PC only) and "Console logo at start"; Dreamcast "Game language"; Neo Geo "Neo Geo BIOS". Add or remove any.

Recommendation: this list. It holds only choices that change what the player sees and that have no wrong answer.
