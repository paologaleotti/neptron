# Dreamcast, Naomi and Atomiswave

Task S11 of release 0.2. It adds three systems with one core, Flycast: `dreamcast`, `naomi` and `atomiswave`. The owner's decisions are in the S11 entry of `docs/taskboard.toml` and in ADR 0031. This spec records what is built, the facts it rests on and the work in steps. It writes no product code.

The mission is the same as for PlayStation: as plug and play as possible, and an accurate, sharp picture on a CRT. A game shows the frame that the console or the board sends, at its own rate, with no enhancement unless the player asks.

Each fact names its file and line at the pin (section 2). A fact marked LIKELY or UNVERIFIED needs a trace, a game or the bench.

## 1. The systems and their folders

| System | `folder` | `aliases` | `name` | `extensions` | Machines |
| --- | --- | --- | --- | --- | --- |
| Dreamcast | `dreamcast` | `dc` | Dreamcast | `chd`, `cdi`, `gdi`, `cue`, `m3u` | `pc`, `pi4`, `pi5` |
| Naomi | `naomi` | `naomi2`, `naomigd` | Naomi | `zip` | `pc`, `pi4`, `pi5` |
| Atomiswave | `atomiswave` | `aw` | Atomiswave | `zip` | `pc`, `pi4`, `pi5` |

- Naomi 2 sets and the GD-ROM sets of Naomi are games of the `naomi` system. The core reads the platform of each set from its own table (`core/hw/naomi/naomi_roms.cpp`, `const Game Games[]`, line 248), so NEPTRON does not pick the platform (owner decision).
- The Pi 3 does not show the three systems (`docs/spec/hw-render.md`, decision Q2). The Pi 4 is in scope with the Pi 5 and the PC. The machine defaults (`[machine.pi4]`, `[machine.pi5]`) come from the bench (section 13).
- Naomi and Atomiswave are systems of their own (`docs/spec/hw-render.md`, decision Q11). They are not FBNeo sets and they are not in the `arcade` folder.

### 1.1 Content types

The core's `valid_extensions` are `chd|cdi|elf|cue|gdi|lst|bin|dat|zip|7z|m3u`, with `need_fullpath = true` (`shell/libretro/libretro.cpp`, about line 2560). The core takes `zip`, `7z`, `bin`, `dat` and `lst` as Naomi or Atomiswave content (lines 2270 to 2290).

- Dreamcast: `chd`, `cdi`, `gdi`, `cue` and `m3u`. `gdi` and `cdi` are new disc formats for the scan of `docs/spec/disc-games.md`. A `gdi` sheet names its track files as a `cue` sheet does, and the scan hides the track files in the same way. `elf` stays out of the list: it is a development file and runs only with the HLE BIOS (section 9).
- Naomi and Atomiswave: `zip` only, as for FBNeo. A set has the MAME name. `7z`, `bin`, `dat` and `lst` stay out: the core shows "Please upgrade to MAME romsets or expect issues" for the last three.
- A GD-ROM Naomi set is a zip and a folder of the same name with the disc: `roms/naomi/ikaruga.zip` and `roms/naomi/ikaruga/gdl-0010.chd`. The scan shows the zip and hides the folder of the set. The CHD in it is not a game of its own.

### 1.2 The game index of Naomi and Atomiswave

The core's table holds 360 sets in the libretro build, 12 of them BIOS sets (a count of `naomi_roms.cpp` at the pinned commit): name, parent, description, size, BIOS, cart type, rotation and the list of ROMs with offset, length and CRC-32. At build time NEPTRON makes an index from it, as from the FBNeo DAT (`docs/spec/arcade.md`, section 3): set name, title, parent, BIOS set, rotation (`ROT0` or `ROT270`) and platform. The index gives the list its titles, hides the BIOS sets and gives the picture policy the rotation before launch. The index ships in the image only, under the licence of `naomi_roms.cpp` (GPL-2.0-or-later, with the MAME data under LGPL-2.1-or-later), with its line in `LICENCES.txt`. The repository holds no excerpt of the table: test fixtures use invented sets. Two facts of the table shape the index. The sets of the linked cabinets are under `#ifdef NAOMI_MULTIBOARD`, which `core/build.h` defines only without `LIBRETRO`, so they are not in the core and not in the index. And one name (`shors2k2`) has two entries; the core takes the first entry of a name (`naomi_cart.cpp`), so the index keeps the first.

### 1.3 BIOS rules

**Dreamcast.** The BIOS is required, as for PlayStation (OP-119). NEPTRON starts a game only with a found BIOS. With none, the launch check gives the existing "BIOS missing" result and names the file.

| `file` | Size | Checksum |
| --- | --- | --- |
| `dc_boot.bin` | 2 MiB (`emulator.cpp`, `bios_size = 2_MB`) | MD5 `e10c53c2f8b90bab96ead2d368858623` (libretro documentation). The CRC-32 comes from `dat/System.dat` of `libretro-database` at a pinned commit, as for PlayStation. |

- The core opens `<system>/dc/dc_boot.bin`, else `<system>/dc/dc_bios.bin` (`core/nvmem.cpp`, `loadFiles`). NEPTRON copies the found file to `dc/dc_boot.bin` in the system folder of the core.
- The entry has no region. Every Dreamcast BIOS dump of this size is one world BIOS, and the console takes the region from the flash and from the options (section 3).
- The system file needs a place for the subfolder `dc/`. The proposal is a new optional key of the core file, `bios_subfolder = "dc"`, a safe folder name. NEPTRON then puts each copy and each name of `bios_names` under that folder. The `file` key of the system file stays a safe name with no subfolder. This is an append-only change of `data/cores/README.md`.

**Naomi and Atomiswave.** The BIOS sets are zips: `naomi`, `naomi2`, `naomigd`, `naomidev`, `segasp`, `hod2bios`, `f355bios`, `f355dlx`, `airlbios` and `awbios` (`naomi_roms.cpp`, `const BIOS_t BIOS[]`, line 27). The core looks for `<system>/dc/<bios>.zip`, then in the folder of the game (`core/oslib/oslib.cpp`, `findNaomiBios`, lines 118 to 130). So `roms/naomi/naomi.zip` works with no copy, as `neogeo.zip` does for FBNeo.

- The Naomi and Atomiswave BIOS comes from the game folder. NEPTRON copies no BIOS zip and never writes into `roms` or `share/bios`.
- The list hides a BIOS zip in the game folder, as `neogeo.zip` (owner decision). The index marks the ten names as BIOS sets.
- The two systems have no `bios` entries. Before launch NEPTRON checks that the BIOS archive of the set is in a place where the core looks (`state/system/<system>/dc` or the folder of the game, as `.zip` or `.7z`), or that the game or parent zip holds a ROM of the set. It stops the game with a notice that names the zip only when it can prove the BIOS missing. The BIOS files page lists each BIOS set that a game of the list needs, found or missing (`docs/spec/naomi-bios.md`, task T143).
- A BIOS zip in `share/bios` is not used: the core does not look there (open point OP-145).

### 1.4 The system folder of the core

The core reads and writes in `<system>/dc/`:

| Path | What | Reads | Writes |
| --- | --- | --- | --- |
| `dc/dc_boot.bin` | Dreamcast BIOS | yes | no |
| `dc/dc_nvmem.bin` | Dreamcast flash: date, language, settings | yes | yes, at unload (`nvmem.cpp`, `saveFiles`) |
| `dc/data/` | a folder that the core makes (`libretro.cpp`, about line 2336) | | mkdir |
| `dc/` shader cache | `getShaderCachePath` | LIKELY none with GL | LIKELY none |
| `dc/vmu_save_<port>.bin` | shared VMU, only with `per_content_vmus = disabled` | | not with the owned value |
| `dc/<name>` | screenshots and printer output, `getScreenshotsPath()` (`shell/libretro/oslib.cpp`, line 155): the system folder plus `/dc` | | only when the core saves a screenshot or a print. NEPTRON asks for neither. LIKELY none |

The core cannot be kept from writing `dc_nvmem.bin` and from making `dc/data`. No option moves them. So NEPTRON gives the core a system folder of its own, never `share/bios`:

- All three systems get `state/system/<system>/` as their system folder. Today a system with no `bios` entries keeps `share/bios` (`docs/spec/disc-games.md`, section 6). This changes for Naomi and Atomiswave: a new optional key of the core file, `own_system_folder = true`, gives every system of the core its own folder, with or without BIOS entries.
- NEPTRON never writes into `share/bios` or into a roms folder. The core writes only into `state/system/<system>/dc/` and into the save folder (section 5).
- Where the core writes user data in place (the flash in the system folder, the cards and the NVRAM in the save folder), NEPTRON keeps a `.bak` copy of each file before launch (section 5).

### 1.5 The folders that NEPTRON gives the core

The core falls back to the content folder when the frontend gives no folder. Three places in `shell/libretro/libretro.cpp` do it:

| Lines | Fallback | Result |
| --- | --- | --- |
| 2241 to 2246 | No answer to `GET_SYSTEM_DIRECTORY`: the system folder becomes the content folder | the core makes `dc/` and writes `dc_nvmem.bin` in `roms` |
| 2251 to 2252 | No answer to `GET_SAVE_DIRECTORY`: the card folder becomes `<system>/dc/` | the cards go to the system folder, or to `roms/dc/` with the first fallback |
| 2391 to 2408 | An arcade game whose save folder is missing or equal to the content folder (`strcmp` with the content folder and its trailing slash) | the NVRAM and EEPROM go next to the zip in `roms` |

So NEPTRON always answers `GET_SYSTEM_DIRECTORY` and `GET_SAVE_DIRECTORY` with an absolute folder that exists before `retro_load_game`, and that is never the content folder. The system folder is `state/system/<system>/`. The save folder is the save place of the game (`docs/spec/saves-on-share.md`): the share folder `share/saves/<system>/` when the share works, else the internal folder under `state/`. The check before the load does not ask for a place: the folder must be absolute, must exist, must not be the content folder or a folder above it, and must not be the `roms` or the `bios` folder or inside one. The session compares folders by device and inode after every link is resolved, so a trailing slash, a `..`, a link or a second mount cannot make them differ. When the folder of the content cannot be resolved, the check refuses, since it cannot prove the rule. A launch that cannot give such a folder stops with the existing "the game did not start" result, before the core loads. The core gets each folder as the check resolved it (every link resolved), not as it was written, so the core writes into the folder that the check proved.

Tests, one for each fallback (step 5):

- The system folder answer exists, is absolute, is under `state/system/<system>/`, and is not the content folder.
- The save folder answer exists, is absolute, and is not the content folder, on the share and inside.
- For a Naomi set, the save folder is not equal to the content folder in any spelling: with and without a trailing slash, and through a symbolic link. A layout where they would be equal is refused before the core loads.
- A save folder that links into `bios`, and a folder above the content folder, are refused before the core loads.

Trace step B proves it in the core (section 9).

## 2. The core

| | Flycast |
| --- | --- |
| Repository | `flyinghead/flycast` |
| Pin | tag `v2.7`, commit `5aa091fde632fb332c8d8c34e280d62dc951954c` (2026-08-19) |
| `library_name` | `Flycast` |
| Library | `flycast_libretro.so` |
| Build | CMake, `LIBRETRO=ON` |
| Machines | `pc`, `pi4`, `pi5` |
| Licence | GPL-3.0-only, the expression of the library as built (ADR 0031) |
| Graphics | GLES 3 build on every machine. The images have no desktop GL. |

### 2.1 Build options

`-DLIBRETRO=ON -DUSE_GLES=ON -DUSE_OPENGL=ON -DUSE_VULKAN=OFF -DUSE_OPENMP=OFF -DUSE_LUA=OFF -DUSE_BREAKPAD=OFF -DUSE_DX9=OFF -DUSE_DX11=OFF -DCMAKE_BUILD_TYPE=Release`.

- `USE_GLES` with `LIBRETRO` defines `GLES`, `GLES3`, `HAVE_OPENGLES`, `HAVE_OPENGLES3` and `HAVE_OIT`, and compiles `glsym_es3.c` (`CMakeLists.txt`, lines 934 to 973). `USE_OPENGL` stays on: it adds `glsm.c` and the `glsym` files.
- `USE_OPENMP=OFF` keeps libgomp out of the image. It also removes the texture upscaling option from the option list (section 3.2). The xBRZ code stays in the library and never runs.
- The dynamic recompilers stay on: `core/rec-x64` with xbyak on the PC, `core/rec-ARM64` with vixl on the Pi.

### 2.2 No patches

The owner decided option B of ADR 0031: NEPTRON builds the tag as upstream ships it and applies no patch. xBRZ, `core/imgread/iso9660.h`, the achievements stub and miniupnpc stay in the library. The library as built is GPL-3.0-only: xBRZ allows the GPL version 3 and no later version, and only the GPL-3.0-only choice of picoTCP combines with it. The frontend stays GPL-3.0-or-later. ADR 0031 lists the parts and the doubts.

The library reports the version `v0.0.0-0-g000000000` (`retro_get_system_info`). `CMakeLists.txt` reads the version with git (lines 135 to 152), and the GitHub archive of the tag has no `.git`, so the build takes this fallback. A change of that value is a patch, so the version stays. The package and `legal/manifest.csv` name the pinned commit.

### 2.3 The network features are off

The library holds the network code of the core: miniupnpc, picoTCP, asio and the modem and broadband adapter models. NEPTRON turns every network feature off with owned options (orchestrator decision): `reicast_upnp`, `reicast_dcnet`, `reicast_emulate_bba`, `reicast_network_output` and `reicast_linked_vmu_storage` are `disabled` (section 3.2). Two of them, `upnp` and `dcnet`, are `enabled` by default in the core. A player cannot turn them on: an owned option is not in the menu. Trace step A proves that each key exists and takes `disabled`.

## 3. The core file and its options

`data/cores/flycast.toml`. All option keys use the prefix `reicast_` (`core/libretro_core_option_defines.h`, `CORE_OPTION_NAME "reicast"`). The core uses the version 2 option API with categories and `SET_CORE_OPTIONS_DISPLAY`. Every line below is read in `shell/libretro/libretro_core_options.h` at the pin. The lines of `docs/spec/core-options.md`, section 6.3, were read on `master` and differ by one or more lines. This spec replaces them for S11.

### 3.1 Keys of the core file

| Key | Value |
| --- | --- |
| `library` | `flycast_libretro.so` |
| `systems` | `dreamcast`, `naomi`, `atomiswave` |
| `machines` | `["pc", "pi4", "pi5"]` |
| `licence` | `GPL-3.0-only` (ADR 0031) |
| `stick` | `true` |
| `shoulder_triggers` | `true` |
| `pad_device` | none: port device `RETRO_DEVICE_JOYPAD` |
| `bios_subfolder` | `"dc"` (new, section 1.3) |
| `own_system_folder` | `true` (new, section 1.4) |
| `[internal_resolution]` | `option = "reicast_internal_resolution"`, `native_lines = 480`, `values = { 1 = "640x480", 2 = "1280x960", 3 = "1920x1440", 4 = "2560x1920" }` |

The four values of `internal_resolution` exist at line 283 with these strings: `640x480` (native), `1280x960` (x2), `1920x1440` (x3), `2560x1920` (x4). The core reads the height after the `x`, and the scale is the height over 480. The core reads the option at each change: live.

### 3.2 Owned options

| Key (`reicast_` +) | Line | Value | Apply | Why |
| --- | --- | --- | --- | --- |
| `cable_type` | 326 | rule `cable`: `VGA` for a `Vga` signal, `TV (RGB)` for an `Interlaced` signal | restart | The cable decides the scan of a 480-line game (section 4). The core reads it only at the first start. |
| `region` | 112 | `Default` | restart | The region comes from the disc header: USA if it has `U`, else Europe if `E`, else Japan (`core/emulator.cpp`, lines 200 to 238). Owner decision. |
| `broadcast` | 341 | rule `region`: `PAL` for a file name with the region `pal`, else `NTSC` | restart | Owner decision. The file-name region is the one of `docs/spec/disc-games.md`, section 4. Some discs force their own standard (`emulator.cpp`, lines 287 to 307). |
| `hle_bios` | 147 | `disabled` | restart | The BIOS is required. Section 1.3. |
| `screen_rotation` | 358 | `horizontal` | live | A `ROT270` Naomi game then asks `SET_ROTATION` 1 and keeps its frame as drawn. NEPTRON turns it (`setRotation`, line 813). |
| `per_content_vmus` | 1165 | `All VMUs` | live | One card for each game and port in the save folder (section 5). |
| `force_freeplay` | 193 | `disabled` | restart | Naomi: coin on Select, as the FBNeo sets (owner decision). |
| `allow_service_buttons` | 179 | `enabled` | restart | Naomi: test on L3 and service on R3 reach the game only with this value (`libretro.cpp`, line 1665). |
| `upnp` | 254 | `disabled` | restart | Network owned off (orchestrator decision). The default is `enabled`. |
| `dcnet` | 268 | `disabled` | restart | Network owned off. The default is `enabled`. |
| `emulate_bba` | 240 | `disabled` | restart | Network owned off. |
| `network_output` | 907 | `disabled` | restart | Network owned off. |
| `linked_vmu_storage` | 1193 | `disabled` | restart | A DreamPotato link over the network. Also keeps the local card file in use. |
| `frame_skipping` | 667 | `disabled` | live | A skipped frame is judder on a CRT. |
| `detect_vsync_swap_interval` | 545 | `disabled` | live | The swap interval divides the rate that the core reports (line 751). |
| `widescreen_hack` | 700 | `disabled` | live | It widens the frame. |
| `widescreen_cheats` | 686 | `disabled` | restart | |
| `sh4clock` | 746 | `200` | restart | No overclock. The values at the pin are `100` to `500` in steps of 10. |
| `dc_32mb_mod` | 732 | `disabled` | restart | |
| `custom_textures`, `preload_custom_textures`, `dump_textures`, `dump_replaced_textures` | 799, 813, 827, 841 | `disabled` | restart | No texture packs, and no writes into the system folder. |
| `show_vmu_screen_settings`, `vmu1_screen_display` to `vmu4_screen_display` | 1206, 1220 onward | `disabled` | live | The VMU screens draw over the game. |
| `show_lightgun_settings`, `lightgun1_crosshair` to `lightgun4_crosshair` | 921, 973, 990, 1007, 1024 | `disabled` | live | No crosshair over the game. |

The rule `cable` and the rule `region` are new values of `option.rule` (`docs/spec/core-options.md`, section 3.1: "new `rule` values"). Both use a `values` table on the `[[option]]` entry:

```toml
[[option]]
key = "reicast_cable_type"
class = "owned"
rule = "cable"
values = { vga = "VGA", interlaced = "TV (RGB)" }

[[option]]
key = "reicast_broadcast"
class = "owned"
rule = "region"
values = { pal = "PAL", other = "NTSC" }
```

The parser refuses a `values` table with a missing key and a value that the core does not declare. The decision is pure code in `neptron-session` from the facts that it already has at launch: `cable_signal(profile)` and the file-name region. A TV on composite gets `TV (RGB)` too: the core gives the same frame for both, and a few discs that refuse RGB change to composite by themselves (`emulator.cpp`, line 248).

`texupscale` is not in the list. The core declares it only under `#ifdef _OPENMP` (lines 572 to 604), so a build with `USE_OPENMP=OFF` does not declare it (section 2.1). The value stays at the core default 1, and the xBRZ upscaler never runs.

### 3.3 Shown options

| Key | Line | Label | Values | Apply |
| --- | --- | --- | --- | --- |
| `reicast_language` | 128 | Game language | `English` (default), `Japanese`, `German`, `French`, `Spanish`, `Italian` | restart |

`Default` is left out: it keeps the value of the flash file, which the player cannot see.

### 3.4 Default options

Every other option keeps the core value and the class `default`. These get a `[machine.pi4]` and `[machine.pi5]` value from the bench (section 13): `reicast_alpha_sorting` (line 372, default `per-triangle (normal)`), `reicast_enable_dsp` (161), `reicast_auto_skip_frame` (648, default `disabled`) and `reicast_threaded_rendering` (634, default `enabled`). The core changes some defaults with `LOW_END` (lines 172, 386, 660, 725) and `LOW_RES` (line 319). The NEPTRON build defines neither.

## 4. The picture

### 4.1 What the core sends

- `retro_get_system_av_info` gives a base of 640x480, aspect 4:3 (3:4 for a turned game), and 44,100 Hz. `max_width` is the widest frame seen, and `max_height = max_width` (`setGameGeometry` and `setAVInfo`, lines 729 to 760).
- Flycast draws a whole frame and never sends fields. A 480i game and a 480p game both send one 640x480 frame at about 59.94 Hz (`core/rend/Renderer_if.cpp`, `render()`; `core/hw/pvr/spg.cpp`, lines 157 to 163). The frontend cannot tell them apart from the frame.
- A 240p game on an RGB or composite cable sends a frame of 240 lines, 640 or 320 wide, at about 59.83 Hz (`transform_matrix.cpp`, lines 41 to 61). LIKELY for the widths.
- A game on VGA that draws 240 lines doubles each line itself and sends 480 lines, or sends 240 with `fb_line_double`. LIKELY: the trace and a game tell.
- Naomi and Atomiswave set a 31 kHz mode and send 640x480 frames at about 59.94 Hz. LIKELY.
- A PAL game on a PAL cable sends 50 Hz frames. The height of a 576-line PAL frame is UNVERIFIED.

The video timing of the hardware (pixel clock, line, lines and field rate of each output) and the width of the picture that it gives on each screen are in `docs/spec/console-line-width.md`, section 8.

### 4.2 The cable rule

The owner decided the scan of a 480-line game:

| Display | `cable_signal` | Core cable | Scan of a 480-line frame | Result |
| --- | --- | --- | --- | --- |
| 15 kHz CRT, GPU sends interlace | `Interlaced` | `TV (RGB)` | interlaced | 480i at 1:1 |
| 15 kHz CRT, GPU does not send interlace (Intel) | `Interlaced` | `TV (RGB)` | interlaced | the existing notice `InterlaceNotSent` (`docs/spec/interlaced-systems.md`, decision 5), with its text |
| 31 kHz CRT, and a multi-sync tube with a range at 31.469 kHz | `Vga` | `VGA` | progressive | 480p at 1:1 |
| TV (composite or RF) | `Interlaced` | `TV (RGB)` | interlaced | 480i, by the TV rules |
| Flat panel | `Vga` | `VGA` | progressive | 480p, scaled by the panel rules |

A frame of 240 lines is always progressive: 240p at 1:1 on a 15 kHz CRT, and the 2x rule of a 240-line source on 31 kHz.

A game that refuses VGA changes to composite in the core (`emulator.cpp`, line 241). NEPTRON shows no notice for it (owner decision). The game then sends 480i or 240p into a 480p mode, and the frame keeps its size.

**How this fits the policy.** Today the session reads the scan from the frame: `interlaced = !rules.always_progressive && height >= INTERLACE_MIN_LINES` (`crates/neptron-session/src/source.rs`, `INTERLACE_MIN_LINES = 289`). That is right for an RGB cable and wrong for VGA. So:

- The system file gets a new optional key `tall_frame_scan`, with the values `"lines"` (default, today's rule) and `"cable"`. With `"cable"`, a frame of 289 lines or more is interlaced when `cable_signal(profile)` is `Interlaced`, and progressive when it is `Vga`. A shorter frame stays progressive.
- The session computes `cable_signal` once at launch, from the same profile that decides the core option. One fact gives the core cable and the scan, so they cannot differ.
- All three systems set `tall_frame_scan = "cable"`. Naomi and Atomiswave do not set `always_progressive`: a Naomi game on a 15 kHz monitor is 480i by the rule above (the existing arcade rule R6 of `docs/spec/arcade.md` for the 480x640 board agrees: 480i on 15 kHz).
- The append-only rule of `data/systems/README.md` holds: one new key, with a default that keeps every other system as it is.
- The scan only feeds the policy. Every mode that the policy picks goes through `ValidatedMode`, as for every other system.

Pure tests in `neptron-session` (step 4b):

- `tall_frame_scan = "cable"` with `cable_signal` `Interlaced` and a 640x480 frame gives an interlaced scan.
- The same with `Vga` gives a progressive scan.
- A frame of 288 lines or fewer stays progressive with both signals.
- The value of `reicast_cable_type` and the scan come from one `cable_signal` call: the test counts the calls, or passes one value to both decisions and checks both results.

Naomi and Atomiswave take the arcade rules of the policy (`PolicySettings::arcade`, R1 to R10). Open point OP-148.

### 4.3 Internal resolution

The internal resolution rule of `docs/spec/internal-resolution.md` applies: native (1x) by default on every display; the value of the row Internal resolution (Native, 2x, 3x, 4x) of the system or the game on a flat panel of the PC, at most the lines that the game covers on the screen; 1x on a CRT and a TV (decision A), with the scanlines on (decision B), and on a Pi 4 and a Pi 5 (`machine_max`, decision E). The `k` check of `hw-render.md`, section 4.1, assumes a native maximum. Flycast reports `max_height = max_width` and raises it as frames grow. The GL trace must show that `k` is right. If it is not, `k` falls back to 1: a soft picture on a panel, not a fault.

### 4.4 Turned Naomi games

23 of the 360 sets are `ROT270` (a count of `naomi_roms.cpp`). With `screen_rotation = horizontal` the core asks `SET_ROTATION` 1 (R90). The scene turns the frame, by the TATE rules of `docs/spec/tate.md` and R6. The index gives the rotation before launch, so the policy picks the mode before the first frame.

### 4.5 The simulator cases to add

New sources in `SYSTEM_SOURCES` (`crates/neptron-testkit/src/screen/case.rs`):

| Source | Size | Rate (mHz) | Interlaced | Rotation |
| --- | --- | --- | --- | --- |
| `dc_480i` | 640x480 | 59_944 | yes | none |
| `dc_480p` | 640x480 | 59_944 | no | none |
| `dc_240p` | 320x240 | 59_830 | no | none |
| `naomi_480i` | 640x480 | 59_944 | yes | none |
| `naomi_480p` | 640x480 | 59_944 | no | none |
| `naomi_480p_r270` | 640x480 | 59_944 | no | R90 |

The rates are LIKELY, worked from the SPG registers (200 MHz SH4, 858 pixels a line, 525 or 263 lines). 59_830 is rounded. OP-150 holds them until the GL trace gives the real numbers. The GL trace (section 9, results of step B) shows 59.945 Hz at load for 480 lines, and no new rate at a change to 263 lines: the core keeps 59.945 Hz. So the simulator sources keep their values until the owner decides on OP-150; the 240-line rate of the core is not the rate of the SPG registers. `dc_480i` and `naomi_480i` are the sources that the cable rule makes on an interlaced cable, not frames that the core marks. A Naomi game on a 15 kHz case uses `naomi_480i`; on 31 kHz and on a panel it uses `naomi_480p`.

New cases for `GATE_CASES` (`screen/gate.rs`), named `<source>-<display>[-pi4]` as in `docs/spec/interlaced-systems.md`, section 12:

| Display class | Cases | What they prove |
| --- | --- | --- |
| 15 kHz | `dc_480i-generic_15-pi4`, `dc_480i-generic_15` (Intel), `dc_480i-arcade_15`, `dc_240p-generic_15`, `naomi_480i-generic_15-pi4`, `naomi_480i-generic_15` (Intel) | 480i at 1:1 on a GPU with interlace; the notice and the soft picture on Intel; 240p at 1:1; Naomi as 480i on 15 kHz |
| 31 kHz | `dc_480p-pc_31_120`, `dc_480p-arcade_31`, `naomi_480p-arcade_31`, `dc_240p-arcade_31` | 480p at 1:1; 240 lines at 2x |
| Multi-sync arcade monitor | `dc_480p-arcade_15_25_31`, `dc_480p-d9800`, `naomi_480p-arcade_15_25_31` | VGA cable, 480p at 1:1 |
| TV on composite | `dc_480i-ntsc`, `dc_480i-pal`, `dc_240p-ntsc` | 480i on the TV rules; a 60 Hz game on a PAL TV |
| Panel | `dc_480p-1920x1080@60`, `naomi_480p-1920x1080@60`, `dc_240p-1920x1080@60` | 480p in 960 lines; 240 lines in all 1080 lines, the rule of every 240-line source on a 1080 panel |
| TATE | `naomi_480p_r270-arcade_31` on a horizontal tube; the same case with `display.orientation=90`; `naomi_480p_r270-generic_15-pi4` with `display.orientation=90` | A turned game upright on a horizontal tube, and 1:1 on a turned tube |

The `-pi4` cases use `pi4_vc4_dpi+interlace`: the Pi 4 DPI with the vc4 DPI patch, which sends interlace in the form of its pixel valve (`docs/spec/rgb-boards.md`, section 8.5). The Pi 5 DPI sends no interlace. The other 15 kHz cases use the default GPU `intel_gen9` (no interlace). The TV cases use `pi_vc4_composite`. Every case goes into `PINNED` after the orchestrator looks at its picture (CLAUDE.md rule 21). The same cases get lines in `docs/spec/video-policy-cases.md` and goldens in `crates/neptron-modeline/tests/golden/policy_sources.toml`.

## 5. Saves

### 5.1 What the core writes, and where

| File | Place | Writer | How |
| --- | --- | --- | --- |
| VMU cards | `<save>/<product id>.<port>.bin`, for example `T-8101N.A1.bin` | the core | in place, `rb+` or `wb+` (`core/hw/maple/maple_devs.cpp`, lines 437 to 462) |
| Dreamcast flash | `state/system/dreamcast/dc/dc_nvmem.bin` | the core, at unload | in place |
| Naomi and Atomiswave NVRAM | `<save>/reicast/<set>.nvmem`, Atomiswave also `.nvmem2` | the core, which makes `reicast/` | in place |
| Naomi EEPROM | beside the NVRAM | the core | in place. LIKELY |
| Save RAM through libretro | none: `retro_get_memory_data` gives only `RETRO_MEMORY_SYSTEM_RAM` | | |

`<save>` is the save folder that NEPTRON gives, in the save place of the game (the share or the internal folder): `<place>/dreamcast/<folders>/` for a Dreamcast disc (per folder, `docs/spec/disc-games.md`, section 8), and `<place>/naomi/` or `<place>/atomiswave/` for a set. The core writes into the save folder only because it is not the roms folder (`libretro.cpp`, line 2391).

### 5.2 The VMU rule

- `per_content_vmus = All VMUs` gives one card for each game and port. The name comes from the product id in the disc header, with `" /\:*?|<>"` changed to `_` (`hostfs::getVmuPath`). The core reads a legacy `<content name>.<port>.bin` if one exists.
- This is case B of `docs/spec/disc-games.md`, section 8: the core writes its own files. NEPTRON cannot give them its write rule.
- **Before launch** NEPTRON copies each card to a `.bak` beside it, with temp file, fsync, rename. NEPTRON does not know the product id before launch, so it looks at every file of the save folder that matches `*.[A-D][12].bin`. It copies a card that has no `.bak`, or whose content differs from its `.bak`. The decision compares the content, not the time of change. A card of another game of the same folder is copied too. That costs a read of 128 KiB per card at each launch, and a copy once after each change.
- NEPTRON writes nothing else into a card, and nothing into the roms or BIOS folders.

#### 5.2.1 When a file is trusted: the clean-unload marker

The core writes a card in place (`rb+`). So a power cut during a write can leave a card of full length with damaged content. After a card cut to zero, the core formats a new empty card of full length in the next session. The length of a file cannot show such damage. So the `.bak` rule trusts a file only when the session that wrote it last ended with a clean unload.

- **The marker.** The file `state/clean-unload/<system>` says that the last session of the core folders of this system ended with a clean unload. It holds the save folder and the system folder of that session. It lives under `state/`, never in a folder that the player owns.
- **At launch**, before the core opens, NEPTRON reads the marker and removes it, and syncs its folder. A launch that cannot remove it stops before the core opens. The marker is trusted only when it names the same save folder and system folder as this launch.
- **At the end**, the session writes the marker (temp file, fsync, rename, folder sync) after `retro_unload_game` returns, on a normal quit. A launch that fails, a core that crashes, a power cut and a session that ends with no quit write none.
- **With a trusted marker**, each file is the result of a clean session. A file whose content differs from its `.bak` replaces the `.bak`. The length guard stays: an empty file, or a file shorter than its `.bak`, never replaces a `.bak` that is not empty. The game log names the file and the two lengths, and the file stays as it is.
- **With no trusted marker** (a first launch, or a last session that did not end clean), a file with no `.bak` gets one. A file whose `.bak` differs leaves the `.bak` as it is, and NEPTRON also stores the content of the `.bak` under a kept name, `<file>.kept-<n>`, the kept names of the save RAM writer. No later launch overwrites a kept name. A kept name that holds the same content is used again, so the same `.bak` never makes a second kept copy.
- **When the length guard trips**, the content of the `.bak` also goes to a kept name, before a later launch can replace the `.bak`.
- **The limit** is the one of the kept names, 999 for each file (`KEPT_COPIES_MAX`). The oldest kept copies stay. When all 999 names hold other content, NEPTRON makes no new kept copy, leaves the `.bak` as it is, and names the file in the game log.
- The game log names each kept copy. A kept name, a `.bak` and a `.tmp` are never copied to a `.bak` of their own.

Two cases show the rule:

- A: a power cut leaves a damaged card of full length. The next launch finds no marker: the `.bak` stays byte for byte, and its content also goes to `<card>.kept-1`.
- B: a power cut leaves a card cut to zero. The next launch finds no marker: the `.bak` stays, and its content goes to `<card>.kept-1`. In that session the core formats a new empty card of full length, and the session ends clean. The launch after that trusts the new card and replaces the `.bak`, and the good content is still in `<card>.kept-1`.

Other cases:

- A file that becomes shorter for a good reason leaves its `.bak` as it is, with one line in the game log at each launch. No such case is known for Flycast.
- Flycast copies a legacy card `<content name>.<port>.bin` to the product-id name, then removes the legacy card. The `.bak` of the legacy name then stays as an orphan. NEPTRON does not remove it.
- A card that is a link, and a `reicast` folder that is a link, are skipped. A `.bak` that is a link is replaced by the rename of the new copy, and nothing is written through the link.
- A file whose name is not UTF-8 gets no copy, and the game log names it.
- A save state holds the whole card. After a state load, the next save in the game writes the card of the state into the card file. The `.bak` rule runs only at launch, so a state load can replace the card of the session with an older one, and no copy of the card from before the load is kept. Known limit: the session holds the patterns of the core only at launch, and a kept copy before each state load is not made in this task.

### 5.3 NVRAM and the flash

- Naomi and Atomiswave: the same `.bak` rule before launch for every regular file of `<save>/reicast/` that is not itself a `.bak`, with no list of suffixes (open point OP-144). The decision compares the content.
- Dreamcast flash: the same `.bak` rule for `state/system/dreamcast/dc/dc_nvmem.bin` before launch. The file is shared by every Dreamcast game, as on the console. The core cannot be kept from writing it into the system folder (section 1.4). The system folder is NEPTRON's own folder under `state/`, so this is not a write into `share/bios` (open point OP-143).
- The `.bak` rule uses the existing writer of save RAM, so the code path is one.
- The rule runs in the system folder only when the core has a system folder of its own (`own_system_folder`). Else the system folder is the shared `bios` folder, and NEPTRON never writes there: the catalog refuses a `system` pattern without `own_system_folder`, and the launch skips the system patterns and names the skip in the game log.

## 6. Input

The Dreamcast pad is the RetroPad with the left stick and analog L2 and R2 (`get_analog_trigger`, line 2766). This matches `docs/spec/pad-model.md`: no `pad_device`, `stick = true`, `shoulder_triggers = true`. A pad with no analog triggers gets them from the pad model (OP-125). The right stick is read too.

Naomi and Atomiswave on the RetroPad (`nao_joymap` and `aw_joymap`, lines 1495 to 1565):

| RetroPad | Naomi |
| --- | --- |
| B, A, Y, X | buttons 1, 2, 3, 4 |
| R, L | buttons 5, 6 |
| R2, L2 | buttons 7, 8 |
| Select | coin |
| Start | start |
| L3 | test |
| R3 | service |

This is the FBNeo layout of coin, test and service (owner decision). With the owned `force_freeplay = disabled` and `allow_service_buttons = enabled`, coin, test and service reach the game. The test menu of a board writes its NVRAM. The `.bak` of section 5.3 keeps the state before the session. Analog Naomi games read the axes of the game's own input table (`NaomiGameInputs`). The light gun and the other devices of `SET_CONTROLLER_INFO` are out of scope for 0.2.

## 7. Save states

- The core serializes under a mutex and asks `SET_SAVE_STATE_IN_BACKGROUND false`.
- The size, from the memories of each platform (`emulator.cpp`, lines 452 to 490): Dreamcast and Atomiswave more than 26 MiB; Naomi more than 56 MiB; Naomi 2 about 88 MiB. LIKELY.
- `MAX_STATE_BYTES` is 64 MiB. A game whose state is larger shows "not for this game" for save states in 0.2 (owner decision). The size is the one of `retro_serialize_size` at launch, so the rule needs no list of games.
- The GL trace reads 28_050_927 bytes (26.75 MiB) for the Dreamcast, under the limit. A Naomi and a Naomi 2 size need a set: a bench line (section 13).

## 8. The GL context

- In a GLES build, `glsm` asks for `RETRO_HW_CONTEXT_OPENGLES2` with no version, whatever `GET_PREFERRED_HW_RENDER` answers (`glsm.c`, about line 3010; `libretro.cpp`, lines 2085 to 2140 set `context_type` only without `HAVE_OPENGLES`). The core calls `GET_PREFERRED_HW_RENDER` first (about line 2347).
- It asks for `depth = true`, `stencil = true`, `bottom_left_origin = true` and `cache_context = false`.
- At `context_reset` it reads `GL_VERSION`. With 3.0 or later it takes the GLES 3 path (`#version 300 es`, OIT, "per-pixel" sorting). With 2.x it takes the GLES 2 path (`gles.cpp`, `findGLVersion`, line 505).
- `retro_load_game` returns false when no GL render API is found. With no GL offer the load fails.

**Fit with the S10 GL core work.** The host of `docs/spec/hw-render.md` makes an ES 2.0 context for a GLES2 request (`EGL_OPENGL_ES2_BIT`). Mesa then returns its highest compatible version, ES 3.1 on `v3d` and ES 3.2 on `iris`. LIKELY on hardware, not proven. The GL trace shows ES 3.1 on Mesa `softpipe` in the QEMU guest (section 9). If a GPU gives 2.0, the host must ask for the highest ES version for a GLES2 request, a change in `neptron-gfx` with its own test. The `CoreGl` framebuffer must give depth and stencil. Beetle PSX HW of S10 asks for the same, so S11 adds no new host feature if the S10 work holds.

## 9. The core trace

The trace runs in the QEMU aarch64 test image, as for the other cores (`tests/traces/README.md`, `xtask/src/os/trace.rs`). NEPTRON downloads no BIOS and no game. The trace program loads the core on a test file that `xtask` writes.

**Step A: no GL.** The existing trace host offers no GL. The trace proves:

- the library loads, and `retro_get_system_info` gives `Flycast`, the extensions and `need_fullpath`;
- the declared options match the core file: every owned and shown key exists, and every value is declared; `reicast_texupscale` is not declared;
- the `SET_HW_RENDER` request: `OPENGLES2`, depth, stencil, bottom-left origin;
- the load refuses with no GL and returns false, with no crash and a clean unload;
- `SET_CONTROLLER_INFO` and the port device.

**Step B: GL.** A trace host with a GLES context: `KmsDisplay` on the `vkms` device of the QEMU guest, with Mesa software GL (`softpipe`). The test file is a small SH4 ELF that `xtask` writes, with a pinned SHA-256, as `xtask/src/os/psx_exe.rs` does for PlayStation (`xtask/src/os/dc_elf.rs`). The core boots an ELF with its HLE BIOS whatever the value of `reicast_hle_bios` (`core/emulator.cpp`: "Elf only supported with HLE BIOS"), so the trace needs no BIOS option: it holds `reicast_hle_bios = disabled` of the core file, as the product does. The product rule (section 1.3) does not change. The HLE BIOS sets no video register, and the value of `VO_CONTROL` after a reset (`0x108`) blanks the picture (`core/hw/pvr/pvr_regs.cpp`, `core/rend/gles/gldraw.cpp`), so the program clears it. It sets a 640x480 RGB565 frame buffer and the 525-line interlaced timing, fills the buffer again and again, and changes to the 263-line progressive timing and back after a fixed count of fills. The trace runs with the owned and default options of the core file, and also sets `reicast_threaded_rendering = disabled`: with the emulator on its own thread, the sound of each frame depends on the speed of the guest and of its GL driver (`tests/traces/README.md`). The trace proves:

- the `GL_VERSION` that the core sees;
- the frame size, 640x480 at 1x, and the rate that the core reports;
- `retro_serialize_size` of a Dreamcast;
- the frames per second over a fixed run, in the trace log only (no claim of speed on hardware);
- the files that the core makes: `dc/data`, and no file outside the system and save folders of the trace;
- the folder rule of section 1.5: the content is a copy in a folder of its own, and the system folder holds `dc/dc_boot.bin`, an invented file in place of the BIOS. Both folders stay writable, so a write of the core shows as a change and not as a write error that the core can ignore. The trace hashes every file of both folders before the open and after the unload. In the content folder a changed, new or removed file fails the run. In the system folder a changed or removed file fails the run; a new file is listed, since the core makes `dc_nvmem.bin` and `dc/data` there by design (section 1.4).

**Results of step B** (`tests/traces/flycast-gl.aarch64.trace`, aarch64 guest; the x86\_64 guest has its own `tests/traces/flycast-gl.x86_64.trace`, see `tests/traces/README.md`):

- The display offers GLES 3.1, GL core 3.3 and GL compatibility 3.3. The core asks for GLES 2.0 with depth, stencil and the bottom-left origin, and logs `OpenGL ES version 3.1` (Mesa `softpipe`). So a GLES 2 request gets the highest ES version of the driver on this guest (OP-149, section 8).
- The core reports 640x480 at load, `fps_mhz=59945`, 44.1 kHz, and a maximum of 853x853. The 263-line timing gives 640x240 frames, with a `SET_GEOMETRY` and no new rate: the core keeps 59.945 Hz (OP-150, section 4.5).
- `retro_serialize_size` is 28_050_927 bytes.
- `SET_CONTROLLER_INFO` lists 14 devices on each of ports 0 to 3. Each port gets device 1, the joypad.
- No GL error in 240 frames.
- Files: the core writes `dc/dc_nvmem.bin` (131_072 bytes) into the system folder, and with `per_content_vmus = All VMUs` four cards into the save folder. An ELF has no product id, so a card takes the name of the content (`neptron-fill.A1.bin` to `D1`). The content folder and `dc/dc_boot.bin` do not change. The trace lists files only, so it does not show the empty folder `dc/data`.

**Where the GL trace lives.** `docs/definition/11-monorepo-layout.md` and `xtask/src/rules.rs` name no rule between `neptron-libretro` and `neptron-gfx`. Two rules still apply:

- The headless rule (`check_headless`) fails when the default resolve turns on `gles` or holds a GL crate. `cargo metadata` resolves dev-dependencies too. So `neptron-gfx` with `gles` as a dev-dependency of `neptron-libretro` breaks it.
- `docs/spec/hw-render.md`, section 2.3: GL and EGL types stay in `neptron-gfx`, and `neptron-libretro` sees only a framebuffer name and a lookup function. An optional feature edge from `neptron-libretro` to `neptron-gfx` goes against it, and that is a change of a dependency rule: a stop item.

So the GL trace program is an example of `apps/neptron`, `core_trace_gl`, with `required-features = ["kms"]`. The app already reaches `neptron-gfx` through `neptron-kms`, and an example with required features does not change the default resolve. It shares the trace writer of `crates/neptron-libretro/examples/core_trace.rs` through a small public module. With this place, no dependency rule changes.

## 10. Package and images

### 10.1 The package

`os/package/libretro-flycast/`: `Config.in`, `libretro-flycast.mk` and `libretro-flycast.hash`. The package has no patch (section 2.2).

- Source: the GitHub archive of the commit of the tag `v2.7`. `LIBRETRO_FLYCAST_VERSION` is the commit, not the tag: the test of `xtask/src/os/defconfig.rs` takes a 40-digit commit for each core. A GitHub archive holds no submodules, so `_EXTRA_DOWNLOADS` takes five archives at their commits. A post-extract hook puts each in its folder:

| Folder | Repository | Commit | Date |
| --- | --- | --- | --- |
| `core/deps/libchdr` | `flyinghead/libchdr` | `5f82799f2c8cad1e9cd26d39a0f8d36369a5534b` | 2025-04-02 |
| `core/deps/asio` | `flyinghead/asio` | `d3402006e84efb6114ff93e4f2b8508412ed80d5` | 2025-01-02 |
| `core/deps/xbyak` | `herumi/xbyak` (v7.23.1) | `0d67fd1530016b7c56f3cd74b3fca920f4c3e2b4` | 2025-02-06 |
| `core/deps/tinygettext` | `flyinghead/tinygettext` | `41572a67f96013691685a38f0032f3c97aa34f79` | 2025-12-07 |
| `core/deps/tinygettext/external/tinycmmc` | `Grumbel/tinycmmc` | `9a51e13802d930feb7261ba8876940659b258cb7` | 2023-12-04 |

- tinycmmc is a nested submodule of tinygettext. Its CMake modules are needed at configure time only: `mk/cmake/TinyCMMC.cmake` stops with `FATAL_ERROR` without it.
- The other 19 submodules of the tag (SDL, glslang, freetype, rcheevos, breakpad and others) are not used by this build and are not downloaded. So the `legal-info` source holds only what the build uses.
- Version: the archive has no `.git`, so CMake's `git describe` gives the fallback `v0.0.0-0-g000000000`. The package passes the version of the tag to the CMake variable that the build reads (checked at the pin in step 2), else accepts the fallback and writes the tag in `LICENCES.txt`.
- Installs `flycast_libretro.so` in `/usr/lib/libretro`. `LIBRETRO_FLYCAST_LICENSE` starts with `GPL-3.0-only`, then lists the licence of each part of ADR 0031. `LIBRETRO_FLYCAST_LICENSE_FILES` names the licence files and the notice files of ADR 0031, "What the image ships", item 2.
- The notice files that NEPTRON writes sit in `os/package/libretro-flycast/notices/`. Each names its source and its pin. A post-extract hook copies them into the source folder, so that `_LICENSE_FILES` can name them. They are not a patch: they change no file of the core.
- The Naomi index (section 1.2) is made as the FBNeo index: `os/package/neptron/neptron.mk` runs an `xtask` command on `core/hw/naomi/naomi_roms.cpp` of the extracted core and installs the result under `/usr/share/neptron/`.

### 10.2 Hashes

The `.hash` file holds a SHA-256 for the archive of the core, for each of the five archives, and for each licence file and notice file that the package names: `LICENSE` of Flycast, and the files of ADR 0031, "What the image ships", item 2 (for example `core/deps/xbrz/License.txt`, `core/deps/picotcp/COPYING`, `core/deps/picotcp/LICENSE.GPLv3`, `core/deps/libchdr/LICENSE.txt`, `core/deps/asio/asio/COPYING`, `core/deps/xbyak/COPYRIGHT`, `core/deps/tinygettext/LICENSE.md`, `core/deps/libzip/LICENSE`). Step 2 computes them from the downloads. The test `each_core_is_pinned_hashed_and_installed_under_its_library_name` of `xtask/src/os/defconfig.rs` checks that the package hashes its archive and its licence files, as for the other cores. Step 2 adds a check that each archive of `_EXTRA_DOWNLOADS` has a SHA-256.

### 10.3 Images

- `neptron_pc_x86_64_defconfig` and `neptron_rpi_arm64_defconfig` select the package. The Pi image keeps it, and the app hides the systems on a Pi 3 at run time.
- `neptron_qemu_aarch64_defconfig` selects it for the trace.
- The size, measured in the images of the S11 builds (pin `5aa091fd`). The disk images have fixed partitions, so the `.img` files do not grow: the PC image stays 739,246,080 bytes and the Pi image 809,500,672 bytes. The core takes room inside the read-only root file system (erofs, lz4hc):

  | Image | `flycast_libretro.so` | Stored in the root file system | `flycast.idx` (stored) | Root file system now |
  | --- | --- | --- | --- | --- |
  | PC, x86_64 | 34,191,400 bytes | 5,910,528 bytes | 131,025 bytes (45,056) | 223,014,912 bytes |
  | Pi, arm64 | 34,395,160 bytes | 5,881,856 bytes | 131,025 bytes (45,056) | 84,008,960 bytes |

  So the core and its index add about 6.0 MB to each root file system. The stored size is the count of compressed blocks of the file in the erofs image.
- `os/board/pc/LICENCES.txt` and `os/board/rpi/LICENCES.txt` get one line for the core: `flycast_libretro.so`, GPL-3.0-only, the upstream repository `github.com/flyinghead/flycast` and the commit of the pin, then each bundled part with its licence (ADR 0031). They get one more line for the Naomi index, with the licence of `naomi_roms.cpp`: GPL-2.0-or-later, with the MAME data under LGPL-2.1-or-later. A test in `xtask/src/os/licences.rs` checks both lines in both files.
- The sources are offered as ADR 0018 says: the `legal-info` sources archive beside each image holds the archive of the core and the five submodule archives, and the written offer of `LICENCES.txt` covers the core. The build recipe, `os/package/libretro-flycast/`, is part of the Corresponding Source and reaches users through the NEPTRON tree in the same archive.

## 11. The work in steps

S11 owns `os`, `crates/neptron-library`, `apps/neptron` and `docs/spec`. The "Owns" column names the paths of each step. A path outside the owns of S11 is marked "(outside)": the orchestrator widens the owns list on the board or gives that part to a task of its own before the step starts.

| Step | Work | Owns | Gate |
| --- | --- | --- | --- |
| 1 | This spec and ADR 0031 | `docs/spec/dreamcast.md`; `docs/adr/0031-flycast-core-and-licence.md`, `docs/adr/README.md` (outside) | review; `cargo xtask rules`; `cargo xtask verify --tier 0` |
| 2 | The package and its hashes; the core in the PC, Pi and QEMU images; the licence lines and the notice files; the licence tests | `os/package/libretro-flycast/` (with `notices/`), `os/Config.in`, `os/configs/neptron_pc_x86_64_defconfig`, `os/configs/neptron_rpi_arm64_defconfig`, `os/configs/neptron_qemu_aarch64_defconfig`, `os/board/pc/LICENCES.txt`, `os/board/rpi/LICENCES.txt`; `xtask/src/os/defconfig.rs`, `xtask/src/os/licences.rs` (outside) | `cargo xtask test -p xtask`; image builds: `cargo xtask os build --arch x86_64`, then `--arch rpi-arm64`; in each image, `/usr/lib/libretro/flycast_libretro.so` exists, `legal/licenses/libretro-flycast-<commit>/` holds each file of `_LICENSE_FILES`, `legal/manifest.csv` has the package line, and `legal-info/sources` holds the six archives |
| 3 | Trace step A (no GL): the trace case, the trace file | `xtask/src/os/trace.rs`, `tests/traces/` (outside) | image build: `cargo xtask os build --arch aarch64`; `cargo xtask core-trace`, the case passes, with the facts of section 9, step A |
| 4a | Core and system files: the three system files, the core file with the key `licence`, the keys `bios_subfolder` and `own_system_folder`, the BIOS zips hidden, the scan of `gdi` and `cdi` | `crates/neptron-library`; `data/systems/`, `data/cores/` (outside) | `cargo xtask test -p neptron-library`; a test for each new key and each refusal |
| 4b | The rules `cable` and `region`, and the key `tall_frame_scan` | `crates/neptron-library` (the parser); `crates/neptron-session`, `crates/neptron-settings`, `data/systems/README.md`, `data/cores/README.md` (outside) | `cargo xtask test -p neptron-library`, `-p neptron-session`, `-p neptron-settings`; the pure tests of section 4.2 |
| 4c | The Naomi index: the `xtask` command and the `neptron.mk` hook | `os/package/neptron/neptron.mk`, `crates/neptron-library` (the reader); `xtask/src/main.rs` and the module of the index command (outside) | `cargo xtask test -p xtask`, `-p neptron-library`; tests on invented sets only |
| 5 | Saves and folders: the `.bak` rule for the cards, the NVRAM and the flash; the folder answers of section 1.5; "not for this game" over 64 MiB | `crates/neptron-session`, `crates/neptron-libretro` (outside) | `cargo xtask test -p neptron-session`, `-p neptron-libretro`; tests with a fake core that writes the files; one test for each fallback of section 1.5 |
| 6 | Picture: the sources and cases of section 4.5, the goldens | `docs/spec/video-policy-cases.md`; `crates/neptron-testkit/src/screen/`, `crates/neptron-modeline/tests` (with `tests/golden/policy_sources.toml`) | `cargo xtask screen gate`; `cargo xtask test -p neptron-testkit`, `-p neptron-modeline`; the orchestrator looks at every new picture |
| 7 | Trace step B (GL): the example `core_trace_gl`, the shared trace writer, the SH4 ELF writer | `apps/neptron/examples/`, `apps/neptron/Cargo.toml`; `crates/neptron-libretro/examples/core_trace.rs` and its shared module, `xtask/src/os/trace.rs`, `xtask/src/os/dc_elf.rs`, `tests/traces/` (outside) | image build: `cargo xtask os build --arch aarch64`; `cargo xtask core-trace` with GL; the trace gives the facts of section 9, step B, and fails on any change in the content and BIOS folders |
| 8 | The full gate; the hardware lines of section 13 | `docs/hardware-checklist.md` (outside) | `cargo xtask verify --tier 2`; `cargo xtask core-trace`; image builds of the PC and the Pi, one after the other |

**Image builds.** Steps 2, 3, 7 and 8 build a Buildroot image; steps 4c and 5 do not. Only one Buildroot build runs at a time on the machine, for all tasks (`cargo xtask os build` runs one build at a time, `xtask/README.md`). A step that needs two images builds them one after the other. Only one QEMU guest runs at a time, with 2 GB of memory (CLAUDE.md rule 13).

## 12. Open points of this task

The orchestrator records them in `docs/open-points.md` with their ids.

| Id | Question | Safe default | Where | How to change |
| --- | --- | --- | --- | --- |
| OP-143 | The core writes `dc_nvmem.bin` and makes `dc/data` in its system folder. No option moves them. | The system folder is `state/system/dreamcast/`, never `share/bios`; a `.bak` of the flash before launch | sections 1.4 and 5.3 | A core patch that moves the flash to the save folder |
| OP-144 | Naomi NVRAM and EEPROM are written in place by the core. | `.bak` before launch of every regular file in `<save>/reicast/` that is not a `.bak` and whose content differs from its `.bak` | section 5.3 | A core patch with temp file, fsync, rename |
| OP-145 | A Naomi BIOS zip in `share/bios` is not seen by the core. | Only the game folder; the help text says so | section 1.3 | Copy the BIOS zips to `state/system/naomi/dc/` before launch |
| OP-146 | NEPTRON does not check a Naomi BIOS before launch. | Answered by T143: a launch check from the index, `docs/spec/naomi-bios.md`, section 4 | section 1.3 | |
| OP-147 | The VMU card name is the product id, not known before launch. | Copy every card of the save folder whose content differs from its `.bak` | section 5.2 | Read the product id from the disc header at scan time |
| OP-148 | Naomi and Atomiswave take the arcade rules R1 to R10. | On | section 4.2 | A system key, or the arcade flag off for these systems |
| OP-149 | The GLES2 request gets an ES 2.0 context; Mesa is LIKELY to give more. | The GL trace prints the version. The QEMU trace closes the point for Mesa software GL only (ES 3.1 on `softpipe`); `v3d` on the Pi 4 and 5 and `iris` on the PC need the hardware lines of section 13 | section 8 | Ask for the highest ES version for a GLES2 request |
| OP-150 | The rates of the new sources are worked from the SPG registers. | 59.944 Hz for 480 lines; 59.83 Hz, rounded, for 240 lines | section 4.5 | The values of the GL trace |
| OP-151 | The height of a 576-line PAL frame is not known. | No `dc_576i` source until the trace or a game shows it | section 4.1 | Add the source with the measured size |
| OP-152 | `own_system_folder` changes the system folder of Naomi and Atomiswave from `share/bios` to `state/system/<system>/`. | On for the Flycast core only | section 1.4 | Remove the key |

## 13. Hardware checklist lines

For a later step, into `docs/hardware-checklist.md`, each labelled `needs-hardware`:

- A Dreamcast game on an RGB cable on a 15 kHz CRT on a Pi 4 DPI with the vc4 DPI patch: 480i at 1:1, with no flicker beyond the game's own interlace. On a Pi 5 DPI: 480 lines fitted into 240, with the notice of an interlaced game on a GPU that sends no interlace.
- The same game on Intel at 15 kHz: the notice "interlace not sent" shows, and the picture is soft but stable.
- A Dreamcast game on a 31 kHz monitor: 480p at 1:1; a game that refuses VGA runs, with no notice.
- A 240p Dreamcast game on 15 kHz: 240p at 1:1.
- A Naomi game on a multi-sync arcade monitor: 480p at 1:1.
- A vertical Naomi game (`ROT270`) on a horizontal 31 kHz tube and on a turned tube: upright, right way round.
- A Dreamcast game on a TV on composite (Pi composite out): 480i.
- A Dreamcast game on a 1080p panel: native by default; with the value 4x on the PC, 2x in a destination of 960 lines; native on a Pi 4 and a Pi 5.
- The Pi 4 and the Pi 5 run a 3D Dreamcast game at full speed at 1x; the machine values of section 3.4 from the bench.
- The Pi 4 with 1 GB: the core reserves its address space and loads a Naomi game.
- A VMU save, then a restart: the card holds the save, and the `.bak` holds the state before the session.
- Naomi coin on Select, test on L3, service on R3; the test menu writes the NVRAM, and the `.bak` holds the old one.
- The save state size of a Naomi and a Naomi 2 game; "not for this game" for a state over 64 MiB.
- The first frame of a GD-ROM Naomi game comes before the 15 s watchdog.
- No file of the core outside `state/system/<system>/dc/` and the save folder after a session.
- The `GL_VERSION` that Flycast sees on the Pi 4 and the Pi 5 (`v3d`): 3.0 or later, and the core takes the GLES 3 path (OP-149).
- The `GL_VERSION` that Flycast sees on the PC (`iris`): 3.0 or later, and the core takes the GLES 3 path (OP-149).
