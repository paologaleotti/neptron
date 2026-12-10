# PlayStation

Task S10 of release 0.2. It adds the system `psx` with two cores: Beetle PSX HW on the PC and PCSX ReARMed on the Raspberry Pi. The owner's decisions are OP-118, OP-119, OP-120, OP-122, OP-125, OP-126 and OP-127. This spec records what is built and the facts it rests on. It changes no decision.

The mission: as plug and play as possible, and an accurate, sharp picture on a CRT. A PlayStation game shows the frame that the console sends, at the rate of its region, with no enhancement unless the player asks.

## 1. The cores and their licences

Source read on 2026-12-01. Each fact names the file at the pinned commit.

| | PCSX ReARMed | Beetle PSX HW |
| --- | --- | --- |
| Repository | `libretro/pcsx_rearmed` | `libretro/beetle-psx-libretro` |
| Pinned commit | `921faa093e588c892d702b96419af2196f3d08dc` (2026-12-01) | `b76bfc5f3ea1e4894aa4dda5682cb3326d977921` (2026-11-27) |
| `library_name` | `PCSX-ReARMed` (`frontend/libretro.c`, line 1250) | `Beetle PSX HW` (`libretro_options.h`, line 14) |
| Library | `pcsx_rearmed_libretro.so` | `mednafen_psx_hw_libretro.so` |
| `valid_extensions` | `bin\|cue\|img\|mdf\|pbp\|toc\|cbn\|m3u\|chd\|iso\|exe` (line 1252) | `exe\|cue\|toc\|ccd\|m3u\|pbp\|chd\|bin\|img\|iso` (`libretro_options.h`, line 20) |
| Machines | `pi3`, `pi4`, `pi5` (OP-118) | `pc` (OP-118) |
| Licence of the core | GPL-2.0-or-later: `COPYING` is the GPL version 2, and every source file with a notice says "version 2 or later" | GPL-2.0-or-later: `COPYING` is the GPL version 2, and the Mednafen and PGXP files say "version 2 or later" |

**What each build compiles in, and its licence.** Only these parts are in the library. A part that the build leaves out is named under it.

PCSX ReARMed, `Makefile.libretro` with `platform=rpi3_64` (`ARCH := arm64`, `DYNAREC = ari64`, `BUILTIN_GPU = neon`):

| Part | Licence | Where |
| --- | --- | --- |
| The emulator (`libpcsxcore`, the `ari64` recompiler, `plugins/gpu_neon`, `plugins/gpulib`, `plugins/dfsound`, `plugins/cdrcimg`, `frontend`) | GPL-2.0-or-later, some files "any of these licenses: GPL-2.0-or-later or LGPL-2.1-or-later" | File headers |
| libchdr | BSD-3-Clause | `deps/libchdr/LICENSE.txt` |
| LZMA SDK 26.02 (decoder) | Public domain | `deps/libchdr/deps/lzma-26.02/LICENSE` |
| Zstandard 1.5.7 (decoder) | BSD-3-Clause or GPL-2.0-only | `deps/libchdr/deps/zstd-1.5.7/zstd.h` |
| miniz 3.1.2 | MIT | `deps/libchdr/deps/miniz-3.1.2/miniz.c` |
| dr_flac | Public domain or MIT-0 | `deps/libchdr/include/dr_libs/dr_flac.h` |
| libretro-common | MIT | File headers |

Left out of this build: lightrec and GNU Lightning (`DYNAREC = ari64` on arm64; lightning is LGPL-3.0-or-later, lightrec LGPL-2.1-or-later), `mman` (Windows only), `arm-mem` (32-bit ARM only), `libpicofe` (a git submodule for the standalone frontends; the libretro build does not use it and the GitHub archive does not hold it), and the physical CD-ROM code (`HAVE_PHYSICAL_CDROM=0`).

Beetle PSX HW, `Makefile` with `platform=unix-gles`, `HAVE_OPENGL=1`, `GLES3=1`, `HAVE_VULKAN=0`, `HAVE_LIGHTREC=0`, `HAVE_CDROM=0`:

| Part | Licence | Where |
| --- | --- | --- |
| The emulator (`mednafen`, `pgxp`, `rhi` with its GL renderer, `libretro.c`, `input.c`) | GPL-2.0-or-later | File headers and `COPYING` |
| The OpenBIOS image (`deps/openbios/openbios.bin.h`) | MIT, PCSX-Redux authors | `deps/openbios/LICENSE.txt` |
| libretro-common, with its own CHD reader (`formats/chd/rchd.c`) and its codecs | MIT | File headers |

Left out of this build: the Vulkan renderer with SPIRV-Cross and the Khronos headers (`HAVE_VULKAN=0`, Vulkan is release 0.3), lightrec and GNU Lightning (`HAVE_LIGHTREC=0`), the physical CD-ROM code (`HAVE_CDROM=0`). The core's dynamic recompiler option is `disabled` by default (`beetle_psx_hw_cpu_dynarec`, line 1763), so the interpreter that runs without lightrec is the default path.

Why `HAVE_LIGHTREC=0`: GNU Lightning is LGPL-3.0-or-later. Many files of Beetle carry no notice of their own and are only under `COPYING`, the GPL version 2. Whether such a file may be combined with LGPL 3 code is a licence question this task does not need to answer: the default path does not use the recompiler.

**Result.** No part of either build has a non-commercial or an unclear licence. Both cores are free software. They do not add to the list of cores that limit the sale of an image. The licence notes of the PC and Pi images name them, and the written offer of the notes covers their source.

**What each needs at run time.**

| | PCSX ReARMed | Beetle PSX HW |
| --- | --- | --- |
| Renderer | Software (`gpu_neon`, NEON code on arm64) | GL ES 3 (`RETRO_HW_CONTEXT_OPENGLES3`, `rhi/rhi_lib_gl.c`, line 7596), forced by `beetle_psx_hw_renderer = hardware_gl`. With no context it falls back to its software renderer |
| Why GLES 3 and not desktop GL | | The PC image has no desktop GL library and no GL headers: Mesa is built with `-Dglx=disabled -Dglvnd=disabled` (meson log of the build). A GLES 3 build needs `libGLESv2.so` only, which the image has. The host offers `OPENGLES3` on the PC (`docs/spec/hw-render.md`, section 1.2). No Buildroot option changes |
| BIOS | `scph5500`, `scph5501`, `scph5502` first, then `psxonpsp660`, `scph101`, `scph7001`, `scph1001`, by content (`frontend/libretro.c`, line 3696). With none: its HLE BIOS | One file per region, by name, then by SHA-1 (`libretro.c`, lines 683 to 860). With none: the OpenBIOS image in the core |
| Threads | `NDRC_THREAD`, `USE_ASYNC_CDROM`, `USE_ASYNC_GPU`, `USE_ASYNC_SPU` (`Makefile.libretro`) | `NEED_THREADING` (the GPU thread of the software renderer) |

## 2. BIOS files

NEPTRON checks a BIOS by its size and CRC-32 (`docs/spec/disc-games.md`, section 6). The values come from `dat/System.dat` of `libretro/libretro-database`, commit `ede7f0e392cc58af98e9755363bafa3e0bc6bc01` (the section "Sony - PlayStation"). These are facts about files; no BIOS file is in the repository, a test or an image.

**What each core accepts, at the pin.**

- PCSX ReARMed takes any file of 512 KiB whose header is a PlayStation BIOS (`bios_probe`, `frontend/libretro.c`, line 3781), whatever its name. It reads the region from the version text at offset 0x7FF51 (` A`, ` E`, ` J`; the two oldest Japanese dumps by their CRC-32, `try_use_bios`). It keeps one file for each region, the listed names first (`listed_bios`, line 3696: `scph5500`, `scph5501`, `scph5502`, `psxonpsp660`, `scph101`, `scph7001`, `scph1001`), then the others in name order. At reset it loads the file of the region of the disc, and with none the file of another region: "prefer wrong region bios to HLE" (`psxMemReset`, `libpcsxcore/psxmem.c`, line 290). So every version is accepted.
- Beetle PSX HW opens one name for the region of the disc (`firmware_is_present`, `libretro.c`, line 683): `scph5500.bin` (Japan), `scph5501.bin`, `scph5503.bin`, `scph7003.bin` (USA), `scph5502.bin`, `scph5552.bin` (Europe), in three spellings each. A file of that name is used whatever its content: another version only gives a log line "Firmware found but has invalid SHA1". With no such name it searches the folder for the SHA-1 of the one version it knows; with none it runs its OpenBIOS image. So Beetle takes every version too, but only under its name for the region of the disc.

**The entries.** Every console BIOS of 512 KiB in `System.dat`, one entry for each content, grouped by region (the region code of the model: SCPH-x000 Japan, x001 USA, x002 Europe). `psxonpsp660.bin` and `ps1_rom.bin` (the BIOS of the PSP and of the PS3) are not console BIOS files and are not entries.

| Region | `file`, CRC-32, in the order of the file |
| --- | --- |
| `ntsc-j` | `scph5500.bin` `ff3eeb8c`, `scph100.bin` `f2af798b`, `scph5000.bin` `8c93a399`, `scph3500.bin` `bc190209`, `scph3000.bin` `3539def6`, `scph1000.bin` `3b601fc8` |
| `ntsc-u` | `scph5501.bin` `8d8cb7e4` (also `scph7003.bin`), `scph7001.bin` `502224b6`, `scph101.bin` `171bdcec`, `scph1001.bin` `37157331` |
| `pal` | `scph5502.bin` `d786f0b9` (also `scph5552.bin`), `scph7002.bin` `318178bf` (also `scph7502.bin`, `scph9002(7502).bin`), `scph102A.bin` `0bad7ea9`, `scph102B.bin` `76b880e5` (also `scph102C.bin`), `scph1002.bin` `9bb87c4b` |

Every size is 524288. The names in brackets have the same content as the entry, so their files are found by the entry.

**Which BIOS a game gets** (OP-119, point 11; fact 7 of `disc-games.md`, section 12). The check of `disc-games.md`, section 6.4, does not change: one entry of any region must be found, and the notice names the first entry of the game's region. With two found entries of one region the first in the order of the table wins. NEPTRON then fills the system folder of the core (`disc-games.md`, section 6.5, with one addition):

- PCSX ReARMed: for each region, the first found entry of that region, under its own name. The core takes the one of the disc's region, and another region when that one is missing.
- Beetle PSX HW: its core file has the new optional table `bios_names` (`data/cores/README.md`): the name it opens for each region. Under each name NEPTRON puts the first found entry of that region; with none, the first found entry of the game's region (from its name); with none, the first found entry of any region. So the core always opens a real BIOS: the disc's region when there is one, any found one else, and never its OpenBIOS. A file of another region under the name gives the log line of the SHA-1, and the game runs.

**Other files in the system folder** (fact 3). Neither core needs one with the options of section 4: the first memory card is the save RAM, the second slot is empty, no card is shared.

## 3. The system

`data/systems/psx.toml`:

| Key | Value | Source |
| --- | --- | --- |
| `folder` | `psx` | OP-127 point 1; RetroPie `platforms.cfg` and Batocera `es_systems.yml` use `psx` |
| `aliases` | `ps1`, `playstation` | OP-127 point 1 |
| `name` | `PlayStation` | OP-127 point 1 |
| `extensions`, `discs` | `chd`, `cue`, `m3u` | OP-119 point 1. Each is in `valid_extensions` of both cores. The bin files of a cue are not games (`disc-games.md`, section 3) |
| `widths` | `320, 256, 640, 512, 368` | `docs/spec/interlaced-systems.md`, section 3 |
| `bios` | Section 2 | |

The timing file `data/timing/playstation.toml` exists and names `psx`.

**One core for each machine.** A system had exactly one core. PlayStation has one core on the PC and another on a Pi. A core file gets the optional key `machines`: the machine classes (`pc`, `pi3`, `pi4`, `pi5`, as `[machine.*]`) where the core runs. With no key it runs on every class. The catalog rule becomes: on each machine class, each system has at most one core, and each system has a core on at least one class. `Catalog::for_machine` keeps the cores of one class and the systems that have a core there; the app uses it at boot with the machine class of the run. A system with no core on the machine is not in the catalog of the run, so its folder shows nothing (OP-118: a system is hidden where no game of it can run). The format stays 1: the key is optional.

**What each machine gets.**

| Machine | Core | Internal resolution | Notes |
| --- | --- | --- | --- |
| PC | Beetle PSX HW, GLES 3 | The rule of `internal-resolution.md`, section 2: native by default; on a panel the value of the row Internal resolution (Native, 2x, 4x) of the system or the game; 1x on a CRT and a TV | "Steady 3D" is shown |
| Pi 3 | PCSX ReARMed, software, 1x | None: the core has no internal resolution with the enhancement off | OP-127 point 8: no frame skip; the bench decides whether PlayStation stays on the Pi 3 |
| Pi 4, Pi 5 | PCSX ReARMed | None | The Pi 4 and 5 images are task S09 |
| QEMU aarch64 test image | PCSX ReARMed (machine class `pi3`, the ARM default); the image also holds Beetle PSX HW for `cargo xtask core-trace` | | |

## 4. Core options

Classes and format: `docs/spec/core-options.md`. "Line" is the line of the key in `frontend/libretro_core_options.h` (PCSX ReARMed) or `libretro_core_options.h` (Beetle PSX HW, where `BEETLE_OPT(x)` is `beetle_psx_hw_x`, `libretro_options.h`, line 28) at the pinned commit. Every key and value is also in the trace of the core (`tests/traces`), and the data test checks it.

### 4.1 Shown options

| Label | PCSX ReARMed | Beetle PSX HW | Values (label: PCSX value, Beetle value) | Default | Apply |
| --- | --- | --- | --- | --- | --- |
| Dithering | `pcsx_rearmed_dithering` (332) | `dither_mode` (810) | On: `enabled`, `1x(native)`; Off: `disabled`, `disabled` | On (OP-127 point 4) | live |
| Console logo at start | `pcsx_rearmed_show_bios_bootlogo` (140) | `skip_bios` (246) | On: `enabled_no_pcsx`, `disabled`; Off: `disabled`, `enabled` | On (OP-127 point 4) | restart |
| Fast disc loading | `pcsx_rearmed_cd_turbo` (1713) | `cd_fastload` (227) | Off: `disabled`, `2x(native)`; On: `enabled`, `4x` | Off (OP-127 point 5) | restart |
| Steady 3D | none | `pgxp_mode` (1124) | Off: `disabled`; On: `memory only` | Off (OP-126) | restart |

`enabled_no_pcsx` shows the logo of the console without the mark that the core adds with `enabled` (`frontend/libretro.c`, line 4056). `4x` is the lowest speed above the console's own; the core warns that a higher one breaks some games.

### 4.2 Owned options

PCSX ReARMed:

| Key | Line | Value | Why |
| --- | --- | --- | --- |
| `pcsx_rearmed_region` | 110 | `auto` | The disc tells; a PAL disc runs at 50 Hz (OP-127 point 7) |
| `pcsx_rearmed_bios` | 125 | `auto` | NEPTRON starts a game only with a BIOS (OP-119); the core picks it by region |
| `pcsx_rearmed_memcard1` | 155 | `libretro` | Case A: the card is the save RAM (`disc-games.md`, section 8) |
| `pcsx_rearmed_memcard2` | 171 | `none` | No card shared by games (OP-127 point 9) |
| `pcsx_rearmed_psxclock` | 248 | `auto` | No overclock (OP-127 point 3) |
| `pcsx_rearmed_frameskip_type` | 368 | `disabled` | No frame skip (OP-127 point 8) |
| `pcsx_rearmed_display_fps_v2`, `pcsx_rearmed_display_info` | 438, 453 | `disabled` | No text on the picture |
| `pcsx_rearmed_fractional_framerate` | 467 | `enabled` | The true rate of the console as the core computes it (59.817 Hz, 49.747 Hz), which the picture policy needs |
| `pcsx_rearmed_scale_hires` | 511 | `disabled` | The full 480 lines |
| `pcsx_rearmed_show_overscan` | 544 | `auto` | The whole display range of the game, section 5 |
| `pcsx_rearmed_screen_centering` | 559 | `game` | The position that the game sets, as on the console |
| `pcsx_rearmed_neon_interlace_enable_v2` | 618 | `disabled` | Each 480i frame holds both fields, so a panel shows no comb (OP-120 point 8) and a CRT gets its fields from the mode |
| `pcsx_rearmed_neon_enhancement_enable` | 633 | `disabled` | No enhanced resolution (OP-127 point 3) |
| `pcsx_rearmed_multitap` | 1022 | `disabled` | Two pads (OP-127 point 6) |

Beetle PSX HW (keys without the prefix):

| Key | Line | Value | Why |
| --- | --- | --- | --- |
| `renderer` | 310 | `hardware_gl` | The GL renderer, section 1 |
| `region`, `override_bios` | 276, 260 | `auto`, `disabled` | The disc tells; the BIOS of NEPTRON |
| `cpu_freq_scale`, `gpu_overclock`, `gte_overclock` | 95, 178, 196 | `100%`, `1x(native)`, `disabled` | No overclock (OP-127 point 3) |
| `filter`, `depth`, `color_format` | 842, 794, 364 | `nearest`, `16bpp(native)`, `24bit` | No enhancement (OP-127 point 3) |
| `widescreen_hack` | 1715 | `disabled` | No enhancement (OP-127 point 3) |
| `aspect_ratio` | 1936 | `corrected` | The 4:3 of the console |
| `crop_overscan` | 1952 | `static` | Section 5 and open point D |
| `image_crop`, `image_offset` | 1967, 2000 | `disabled` | No crop |
| `initial_scanline`, `last_scanline` | 2132, 2185 | `0`, `239` | Every line of NTSC (OP-127 point 2) |
| `initial_scanline_pal`, `last_scanline_pal` | 2227, 2280 | `0`, `287` | Every line of PAL |
| `core_timing_fps` | 1878 | `auto_toggle` | The true rate of 240p and 480i |
| `deinterlacer` | 1892 | `weave` | Both fields in each 480i frame, as `pcsx_rearmed_neon_interlace_enable_v2` |
| `pal_video_timing_override` | 1923 | `disabled` | A PAL game runs at 50 Hz (OP-127 point 7) |
| `display_internal_fps`, `display_vram` | 1205, 1234 | `disabled` | No text, no VRAM view |
| `use_mednafen_memcard0_method`, `enable_memcard1`, `shared_memory_cards` | 1506, 1520, 1534 | `libretro`, `disabled`, `disabled` | Case A, one card for each game (OP-127 point 9) |
| `enable_multitap_port1`, `enable_multitap_port2` | 1318, 1332 | `disabled` | Two pads (OP-127 point 6) |
| `analog_toggle` | 1263 | `enabled` | The DualShock starts in digital mode and its mode changes as on the real pad (OP-125 point 2) |

`internal_resolution` (line 292) is the key of the `[internal_resolution]` table: native 240 lines, `1x(native)`, `2x`, `4x`, `8x`, `16x`. `msaa`, `super_sampling`, `adaptive_smoothing`, `mdec_yuv`, `track_textures`, `dump_textures` and `replace_textures` (lines 892 to 996) are declared only in a build with `HAVE_VULKAN`; this build does not declare them, so NEPTRON sets none of them (the trace has no such key).

### 4.3 Defaults that the player does not see

Every other key keeps the core's default. The ones that matter: `pcsx_rearmed_drc` `enabled`, `pcsx_rearmed_drc_thread` and `pcsx_rearmed_gpu_thread_rendering` `auto`, `beetle_psx_hw_gpu_thread` `enabled`, `beetle_psx_hw_cd_access_method` `sync`, `beetle_psx_hw_cpu_dynarec` `disabled`. No `[machine.*]` value: the Pi 3 runs with the defaults of PCSX ReARMed, and the bench decides (OP-127 point 8).

## 5. The picture

- **No crop** (OP-127 point 2). What each core sends, from the source at the pin. The console's line has 3413 GPU clocks (NTSC); the picture part of the raster runs from clock 488 to 3288, 2800 clocks (`libretro.c` of Beetle, `crop_line`). A game sets its display range in it; the standard range is clocks 608 to 3168 (2560 clocks), lines 16 to 256 on NTSC. Outside the display range the console sends black. For a 320-wide game (8 clocks a dot) with the standard range:

| Core and value | NTSC frame | PAL frame | Left out against the raster |
| --- | --- | --- | --- |
| Beetle, `crop_overscan = static` (owned) | 320x240 | 320x288 | 15 columns each side (the black border of 240 clocks); no line |
| Beetle, `crop_overscan = disabled` | 350x240 | 350x288 | nothing: the whole 2800 clocks |
| PCSX ReARMed, `show_overscan = auto` (owned) | 320x240 | 320x256 | the black border; on PAL every line after 256 (32 of 288) |
| PCSX ReARMed, `show_overscan = disabled` | 320x240 | 320x256 | as `auto`, and a display range wider than 2560 clocks is cut to 320 |

  `show_overscan = auto` gives a frame as wide as the game's display range when it is wider than the standard (`plugins/gpulib/gpu.c`, `update_width`), so no drawn column is lost; no value of PCSX ReARMed gives the black border, and its PAL frame has at most 256 lines (`update_height`). Beetle with `disabled` gives the whole raster with its border, at the widths 280, 350, 400, 560 and 700: none of them is in `widths` or in `data/timing/playstation.toml`, so on the PC a PlayStation game would lose the one wide mode and the console's line width on a CRT (OP-120 point 2, OP-122). The two cores cannot give the same frame. Beetle keeps `static` until the owner decides (open point D).
- **Widths.** The policy gets one wide mode for the five widths on a CRT (`interlaced-systems.md`). A width outside `widths` keeps the mode of today.
- **PAL** (OP-127 point 7). A PAL disc gives the region `pal` to the core, which reports 49.747 Hz (PCSX ReARMed with `fractional_framerate`) or 49.761 Hz (Beetle PSX HW). The policy gets a 50 Hz source and its own mode on a CRT and a TV, with no option to force 60 Hz (`pal_video_timing_override` is owned).
- **Simulator cases.** The `ps1_*` sources of the screen simulator take their widths from `data/systems/psx.toml` (a test holds them equal). Two new sources give the full PAL frame at the rate of each core: `ps1_320_pal` (320x288, Beetle PSX HW on the PC, 49.761 Hz) and `ps1_320_pal_pi` (320x256, PCSX ReARMed on a Pi, 49.747 Hz). Five gate cases hold them; their faults have the id OP-128 (open point F).

## 6. The pad

`pad_device = { id = 517, name = "DualShock" }` for both cores: `RETRO_DEVICE_SUBCLASS(RETRO_DEVICE_ANALOG, 1)`, the DualShock of `SET_CONTROLLER_INFO` (PCSX ReARMed `frontend/libretro.c`, line 885; Beetle `input.h`, line 9). `stick = true`. `shoulder_triggers = false`: L2 and R2 are buttons on the real pad (`pad-model.md`, section 4).

## 7. Discs

- **Discs added after the load** (fact 5). Both cores give `add_image_index` and `replace_image_index` (PCSX ReARMed `frontend/libretro.c`, lines 1592 and 1632; Beetle `libretro.c`, lines 4379 and 4430). So the default of Q3 of `disc-games.md` holds: no m3u file is written.
- **50 Hz for a PAL disc** (fact 6): section 5.
- **The frames of an open tray** (fact 4): `DISC_TRAY_OPEN_FRAMES` stays 60. No real multi-disc game can run in a test (no BIOS, no commercial disc). A bench line checks it.

## 8. The trace

`cargo xtask core-trace` runs each core with a test program and records its trace (`tests/traces/README.md`). No disc image with a clear free licence is known that the check can fetch. So the test program is a PS-EXE that `xtask` writes itself: a few MIPS instructions that set a 320x240 NTSC display and draw four colour bars with the GPU fill command, then loop. It is NEPTRON code under the NEPTRON licence, and no binary is in the repository.

With no BIOS in the test environment a real game cannot start: NEPTRON's BIOS check stops it before the core opens (OP-119). The trace does not go through that check: it calls the core directly, and the core runs the program with its own fall-back (the HLE BIOS of PCSX ReARMed, the OpenBIOS of Beetle). So the trace covers the core start, the option handshake, the AV info, the picture of the GPU and the save RAM. It does not cover the disc path or a real BIOS. The product rule does not change.

As run: PCSX ReARMed shows the four bars at 320x240. Beetle PSX HW starts a PS-EXE through a patch of the Sony BIOS, which its OpenBIOS image does not run, so its trace shows the boot animation of OpenBIOS at 640x472 and not the bars. Two runs gave the same traces (`tests/traces/README.md`).

## 9. Open points of this task

- A. Closed: the BIOS of another region on the PC follows OP-119 (section 2). Beetle never runs its OpenBIOS in a game that NEPTRON starts.
- B. The values of "Fast disc loading": `enabled` (PCSX ReARMed) and `4x` (Beetle) for On.
- C. `pcsx_rearmed_neon_interlace_enable_v2` and `beetle_psx_hw_deinterlacer` give full 480-line frames, not one field per frame.
- D. Closed (OP-128, decision 3): Beetle `crop_overscan` stays `static` (the game's display range, 320x240 and 320x288), the nominal picture of the console without the strip of 15 pixels at each side; PCSX ReARMed keeps `show_overscan = auto` and its 256 PAL lines (section 10).
- E. Closed: every console BIOS version is an entry (section 2). The BIOS files page shows one row for each of the 15 entries.
- F. The five PAL cases of the gate (as found by S10; T108 closes the three faults, below). The two 15 kHz cases failed on the tube model of the simulator, which had one vertical size, for 60 Hz; it now shows a 625-line mode at the height of its own standard (`docs/spec/screen-simulator.md`), and both pass: `ps1_320_pal-generic_15` (1280x288p, 26.600 MHz, 1697x315, 49.761 Hz) +0.3 % against the console, `ps1_320_pal_pi-generic_15-pi` (1280x256p) +0.3 %, 89 % of the height with a border above and below as on a console. Three faults of the product stay, with the id OP-128:
  - `ps1_320_pal-preset_pal`: shape -0.1 %, but the preset gives 50.00 Hz, so the game runs 0.48 % fast with the speed alert.
  - `ps1_320_pal-pal`: accepted +8.5 %: the 288 lines of Beetle fill the PAL field, so the picture is 8.5 % wider than the console's, and 0.64 % fast.
  - `ps1_320_pal_pi-pal`: accepted -1.5 % (the 13.5 MHz clock, as every PAL TV case); the game (49.747 Hz) runs 0.67 % fast in the 50.08 Hz mode, with no alert (below 1 %).
  - As built in T108: a console frame on a TV gets the width of the console's dot clock at every height, so `ps1_320_pal-pal` reads -1.5 %, as every PAL TV case (the whole samples of the 13.5 MHz clock). A screen with a fixed field rate runs the game at its rate (OP-128, decision 1), and a speed change below 1 % gives no alert and no notice (decision 2): the three cases keep their speed as accepted values.
- G. The console logo. PCSX ReARMed reads `pcsx_rearmed_bios` and `pcsx_rearmed_show_bios_bootlogo` only in `retro_init` (`loadPSXBios`, `frontend/libretro.c`, line 4211, calls `get_bios_config`, line 4029). The host held the launch values after `retro_init`, so the core started with its defaults: no logo (the core sent one black 640x480 frame and repeated it for 91 frames, then the game's first frame). The host now holds the launch values from the open (`Host::open_holding`), before `retro_init`.

## 10. Known limits

- **PAL frame of the Pi core** (OP-128, decision 3). PCSX ReARMed sends at most 256 PAL lines (`plugins/gpulib/gpu.c`, `update_height`): the lines 257 to 288 of a PAL game are not shown on a Pi. A game that draws to the bottom of the PAL frame loses its last 32 lines; the 256 lines sit centred in the 288 lines of a PAL TV or a 15 kHz tube, with a border above and below. The owner accepts this for release 0.2. A bench line of `docs/hardware-checklist.md` checks it.
- **The frame of each core** (OP-128, decision 3). Beetle PSX HW keeps `crop_overscan = static` and PCSX ReARMed keeps `show_overscan = auto`: both send the nominal picture of the console, 320 pixels for the standard display range, without the black strip of 15 pixels at each side of the raster. The PC shows all 288 PAL lines; the Pi shows 256.
- **Speed on a fixed field rate** (OP-128, decisions 1 and 2). A PAL game runs at the rate of the screen, with its sound. On the PC, Beetle PSX HW gives 49.761 Hz: the game runs 0.64 % fast on a PAL TV (50.080 Hz) and 0.48 % fast on the PAL RGB preset (50.000 Hz). On a Pi, PCSX ReARMed gives 49.747 Hz: the game runs 0.67 % fast on a PAL TV. No frame is shown twice or dropped. Below 1 % no alert and no notice show.
