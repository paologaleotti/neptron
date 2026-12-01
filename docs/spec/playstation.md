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

NEPTRON checks a BIOS by its size and CRC-32 (`docs/spec/disc-games.md`, section 6). The values come from `dat/System.dat` of `libretro/libretro-database`, commit `ede7f0e392cc58af98e9755363bafa3e0bc6bc01`, lines 512 to 514. These are facts about files; no BIOS file is in the repository, a test or an image.

| `file` | `region` | `size` | `crc32` |
| --- | --- | --- | --- |
| `scph5500.bin` | `ntsc-j` | 524288 | `ff3eeb8c` |
| `scph5501.bin` | `ntsc-u` | 524288 | `8d8cb7e4` |
| `scph5502.bin` | `pal` | 524288 | `d786f0b9` |

Both cores open these three names. `scph5552.bin` has the content of `scph5502.bin` (the same CRC-32); a user file of that name is found by its content and copied as `scph5502.bin`.

Other dumps (`scph1001.bin`, `scph7001.bin` and others) are not entries: Beetle PSX HW opens only the three names above, so a file that only PCSX ReARMed opens would let a game start on a Pi and not on the PC. The list is append-only and can grow when both cores take a file.

**The region that each core takes** (fact 7 of `disc-games.md`, section 12). NEPTRON copies every found entry into the system folder of the core.

- PCSX ReARMed: one BIOS for each region, from the files in its folder (`loadPSXBios`, `prepare_bios`), and the one of the region of the disc.
- Beetle PSX HW: the file of the region of the disc. When that file is missing it runs its OpenBIOS image, not the BIOS of another region (`libretro.c`, lines 3395 to 3480). So on the PC a game whose region has no BIOS starts with OpenBIOS, where the rule of OP-119 point 11 asks for "any region". See section 9, open point A.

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
| PC | Beetle PSX HW, GLES 3 | The rule of `hw-render.md`, section 4: 1x on a CRT and a TV, up to 4x on a panel | "Steady 3D" is shown |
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
| `pcsx_rearmed_fractional_framerate` | 467 | `enabled` | The true rate of the console (59.826 Hz, 49.761 Hz), which the picture policy needs |
| `pcsx_rearmed_scale_hires` | 511 | `disabled` | The full 480 lines |
| `pcsx_rearmed_show_overscan` | 544 | `disabled` | The frame has the width of the dot clock (256, 320, 368, 512, 640), section 5 |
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
| `crop_overscan` | 1952 | `static` | Section 5 |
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

- **No crop** (OP-127 point 2). Each core gives every line (240 on NTSC, up to 288 on PAL with Beetle, 256 with PCSX ReARMed) and the width of the dot clock of the mode. The console draws black outside the display range that the game sets, so the frame holds all that the console shows. PCSX ReARMed with `show_overscan = disabled` sends the width of the dot clock (`plugins/gpulib/gpu.c`, `update_width`); Beetle with `crop_overscan = static` sends the display range of the game (`libretro.c`, `crop_line`), 2560 GPU clocks in the usual case: 256, 320, 366, 512, 640.
- **Widths.** The policy gets one wide mode for the five widths on a CRT (`interlaced-systems.md`). A width outside `widths` keeps the mode of today.
- **PAL** (OP-127 point 7). A PAL disc gives the region `pal` to the core, which reports 49.761 Hz (PCSX ReARMed with `fractional_framerate`) or the Mednafen rate (Beetle). The policy gets a 50 Hz source and its own mode on a CRT and a TV, with no option to force 60 Hz (`pal_video_timing_override` is owned).
- **Simulator cases.** The `ps1_*` sources of the screen simulator take their widths from `data/systems/psx.toml` (a test holds them equal). Two new sources give the full PAL frame at 49.761 Hz: `ps1_320_pal` (320x288, Beetle PSX HW on the PC) and `ps1_320_pal_pi` (320x256, PCSX ReARMed on a Pi). The gate holds `ps1_320_pal_pi-pal`: the console's width less the 1.5 % of the composite clock, as every PAL TV case, with the speed alert of a 49.761 Hz game in the 50.08 Hz mode (0.64 % fast). The other cases fail and are not in the gate; section 9, open point F.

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

- A. On the PC, a game whose region has no BIOS file runs with the OpenBIOS of Beetle, not with the BIOS of another region (section 2). Default: as built; NEPTRON still asks for a BIOS before the start. To change: the session gives Beetle the found BIOS under the name of the game's region, or the owner accepts OpenBIOS as "good" (OP-119 point 7).
- B. The values of "Fast disc loading": `enabled` (PCSX ReARMed) and `4x` (Beetle) for On.
- C. `pcsx_rearmed_neon_interlace_enable_v2` and `beetle_psx_hw_deinterlacer` give full 480-line frames, not one field per frame.
- D. `beetle_psx_hw_crop_overscan = static`: the frame is the display range of the game. A game that sets a range wider than 2560 clocks gives a wider frame.
- E. The BIOS list holds three files (section 2).
- F. The screen gate on the full PAL frame (`cargo xtask screen gate` with the cases added by hand, 2026-12-01). These are faults of the picture policy or of the tube model, outside this task, so they are not stored cases:
  - `ps1_320_pal-generic_15` (Beetle, 320x288 at 49.761 Hz): mode 1280x288p 49.76 Hz; the bottom of the picture falls off the glass of the 15 kHz tube model and no test card is read. `ps1_320_pal_pi-generic_15-pi` (PCSX ReARMed, 256 lines, Pi DPI): mode 1280x256p 49.76 Hz, the same, centre 539 per mille down.
  - `ps1_320_pal-preset_pal`: mode 1280x288p at 50.00 Hz, shape -0.1 % against the console, but the game runs 0.48 % fast with the speed alert.
  - `ps1_320_pal-pal` (a PAL TV with the 288 lines of Beetle): 720x288p 50.08 Hz fills the whole field, so the shape is +8.5 % against the console. Only the PC gives 288 lines, and the composite TV is an output of the Pi, so this case is rare.
  - Every 49.761 Hz PlayStation game on a PAL TV runs 0.64 % fast in the 50.08 Hz mode, with the speed alert.
