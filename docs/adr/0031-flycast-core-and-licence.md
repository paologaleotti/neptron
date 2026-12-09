# 0031: Flycast is the Dreamcast, Naomi and Atomiswave core, shipped as built under GPL-3.0-only

- Status: accepted. The owner decided on 2026-12-09: option B.
- Date: 2026-12-09
- Task: S11

## Context

NEPTRON 0.2 adds Dreamcast, Naomi and Atomiswave (`docs/spec/dreamcast.md`). Flycast is the only libretro core that runs all three. The pin is the tag `v2.7`, commit `5aa091fde632fb332c8d8c34e280d62dc951954c`. The root `LICENSE` is the text of the GNU GPL version 2, and most files with a notice say "version 2 or later".

Three parts of the libretro build name the GPL version 3:

- The xBRZ upscaler, `core/deps/xbrz/`: GPL-3.0 (`License.txt`, and the header of `xbrz.cpp` with no "or later"), with an exception for MAME, FreeFileSync, Snes9x and ePSXe only. `CMakeLists.txt` line 921 compiles `xbrz.cpp` into every build. No CMake option removes it.
- The ISO 9660 types from libcdio, `core/imgread/iso9660.h`: GPL-3.0-or-later. `isofs.cpp` includes it.
- The achievements file from DuckStation, `core/achievements/achievements.cpp`: "GPL-3.0 OR CC-BY-NC-ND-4.0". Only the stub after `#else // !USE_RACHIEVEMENTS`, about 20 lines, is compiled.

xBRZ allows the GPL version 3 and no later version. picoTCP is "GPL-2.0-only OR GPL-3.0-only", and only its GPL-3.0-only choice combines with xBRZ. So the licence expression of the library as built is `GPL-3.0-only`.

This ADR lists the licence of every part of the libretro build, read at the pinned tag and at the pinned submodule commits on 2026-12-09. The list comes from `CMakeLists.txt` with the options of `docs/spec/dreamcast.md`, section 2.1, and from the head of every compiled file (1,261 files read), and from `resources/resources.cmake` for the data that the build embeds.

### Parts in the build

| Part | Where | Licence | Evidence |
| --- | --- | --- | --- |
| Flycast, files with a notice (about 241) | `core/`, `shell/libretro/` | GPL-2.0-or-later | file headers |
| Flycast, files with no notice (about 140) | `core/hw/{aica,arm7,gdrom,holly,maple,mem,pvr,sh4}`, `core/reios`, `core/imgread`, `core/rend/gles`, `core/linux`, `core/rec-x64/rec_x64.cpp`, `core/nullDC.cpp`, `core/serialize.cpp`, `core/stdclass.*`, `core/types.h`, `core/build.h` and others | the root `LICENSE`, GPL version 2 text with no version statement | root `LICENSE` |
| xBRZ | `core/deps/xbrz` | **GPL-3.0-only**, with an exception for four named projects that does not apply to NEPTRON | `License.txt`, `xbrz.cpp` header |
| ISO 9660 types, from libcdio | `core/imgread/iso9660.h` | **GPL-3.0-or-later** | header |
| Achievements, from DuckStation | `core/achievements/achievements.cpp`, stub only | **GPL-3.0 OR CC-BY-NC-ND-4.0**; NEPTRON takes GPL-3.0 | SPDX line |
| ARM7 core, derived from VBA | `core/hw/arm7/arm-new.h` | GPL-2.0-or-later | header |
| Log code, from Dolphin | `core/log/*`, `shell/libretro/LogManager.*` | GPL-2.0-or-later ("Licensed under GPLv2+") | headers |
| RTL8139 model, from QEMU | `core/hw/bba/rtl8139c.cpp` | MIT | header |
| Naomi and Atomiswave carts, from MAME | `core/hw/naomi/{awcartridge,gdcartridge,m1cartridge,m4cartridge}.*`, `core/hw/flashrom/x76f100.*` | BSD-3-Clause | headers |
| Naomi ROM table | `core/hw/naomi/naomi_roms.*` | GPL-2.0-or-later; the data "from mame, license:LGPL-2.1+" | header |
| Naomi EEPROM dumps | `core/hw/naomi/naomi_roms_eeprom.h`, included by `naomi_roms.cpp` and compiled in | no licence stated for the data; ships in the binary. The file header says GPL-2.0-or-later. The 31 arrays are EEPROM contents of real boards (settings and calibration, for example "calibration done") | header, file content |
| Cart decryption, from Yabause and MAME | `core/hw/naomi/decrypt.cpp` | no licence line | header names the origin only |
| AICA DSP | `core/hw/aica/dsp.cpp` | "See LICENSE & COPYRIGHT files"; there is no `COPYRIGHT` file | header |
| MD5 | `core/deps/md5/md5.cpp` | no header; upstream `ulwanski/md5` is MIT | GitHub API |
| CDI parser | `core/deps/chdpsr/cdipsr.*` | no header, origin unknown | |
| picoTCP | `core/deps/picotcp` | GPL-2.0-only OR GPL-3.0-only; NEPTRON takes GPL-3.0-only | `COPYING`, `LICENSE.GPLv2`, `LICENSE.GPLv3` |
| miniupnpc 2.2.5 | `core/deps/miniupnpc` | BSD-3-Clause upstream; its `LICENSE` is a broken link to `../LICENSE` | tree; `LICENSE` of `miniupnp/miniupnp` at the tag `miniupnpc_2_2_5` |
| libelf | `core/deps/libelf` | BSD-2-Clause | SPDX lines |
| LZMA SDK | `core/deps/lzma` | public domain | headers |
| libzip | `core/deps/libzip` | BSD-3-Clause | `LICENSE` |
| nowide | `core/deps/nowide` | BSL-1.0 | `LICENSE` |
| xxHash, library only | `core/deps/xxHash` | BSD-2-Clause; the GPL `cli` and `tests` files are not built | `LICENSE` |
| glm | `core/deps/glm` | Happy Bunny licence or MIT | `copying.txt` |
| nlohmann json 3.10.5 | `core/deps/json` | MIT | header |
| stb | `core/deps/stb` | public domain or MIT | headers |
| vixl, aarch64 only | `core/deps/vixl` | BSD-3-Clause | file headers; the folder has no licence file |
| libretro-common | `core/deps/libretro-common`, `shell/libretro` headers | MIT; `glsym_es3.c` is generated with no header | headers |
| CMakeRC | `shell/cmake/CMakeRC.cmake`, its generated code is in the library | no header; upstream `vector-of-bool/cmrc` is MIT | GitHub API |
| libchdr (submodule `5f82799f`) | `core/deps/libchdr` | BSD-3-Clause | `LICENSE.txt`, file headers |
| dr_flac | `libchdr/include/dr_libs/dr_flac.h` | public domain or MIT-0 | header |
| LZMA SDK 24.05 | `libchdr/deps/lzma-24.05` | public domain | `LICENSE` |
| zlib 1.3.1 | `libchdr/deps/zlib-1.3.1` | Zlib | `LICENSE` |
| Zstandard 1.5.6 | `libchdr/deps/zstd-1.5.6` | BSD-3-Clause OR GPL-2.0-only | `LICENSE`, `COPYING` |
| asio (submodule `d3402006`) | `core/deps/asio` | BSL-1.0 | `asio/COPYING`, `LICENSE_1_0.txt` |
| xbyak (submodule `0d67fd15`), x86_64 only | `core/deps/xbyak` | BSD-3-Clause | `COPYRIGHT` |
| tinygettext (submodule `41572a67`) | `core/deps/tinygettext` | Zlib; its `dirent.h` is MIT | `LICENSE.md` |
| tinycmmc (nested submodule `9a51e138`), build only | `tinygettext/external/tinycmmc` | Zlib | `LICENSE.md` |
| Naomi flash presets | `resources/flash/*.nvmem.zip` and `*.nvmem2.zip` (21 files for 20 sets), embedded | no licence stated; ships in the binary. Flash contents of real boards with settings (free play, printer on, network settings) | `resources/resources.cmake` |
| F355 print template | `resources/picture/f355_print_template.png`, embedded | no licence stated; ships in the binary | `resources/resources.cmake` |
| Translations | `resources/i18n/*.po`, embedded | no licence stated; translations of the Flycast strings | `resources/resources.cmake` |
| Embedded printer and BIOS fonts | `fonts/printer_*.bin.zip`, `fonts/biosfont.bin.zip` | made from Sony 12x24rk (attribution), jiskan16 and jiskan24 (public domain), GNU Unifont 15.0.01 ("GPL", no version), Terminus (OFL-1.1) and neep (GPL-2.0-or-later) | `fonts/` notes |

Not compiled with the options of the spec: `core/hw/aica/dsp_interp.cpp` ("All rights reserved"; `FEAT_DSPREC == DYNAREC_JIT` on x86_64 and arm64, `core/build.h` lines 84 to 90), `core/network/ifaddrs.c` (Android only), libgomp (`USE_OPENMP=OFF`), the Roboto and Font Awesome fonts (`if(NOT LIBRETRO)` in `resources.cmake`), and SDL, glslang, Vulkan, VMA, breakpad, freetype, imgui, rcheevos, ggpo, libjuice, websocketpp, Lua, DreamPicoPort and the other submodules (`NOT LIBRETRO` blocks, or options off).

No part has a non-commercial term that applies: the achievements stub has a choice of licence, and NEPTRON takes GPL-3.0, not CC-BY-NC-ND-4.0.

## Decision

The owner decided on 2026-12-09: option B.

1. Flycast at `v2.7` is the core of `dreamcast`, `naomi` and `atomiswave` on the PC and the Raspberry Pi 4 and 5.
2. NEPTRON ships the core as upstream builds it with the options of `docs/spec/dreamcast.md`, section 2.1. NEPTRON applies no patch that removes a part for a licence reason. xBRZ, `iso9660.h`, the achievements stub and miniupnpc stay in the library.
3. NEPTRON states the licence of the core as `GPL-3.0-only`, the expression of the library as built: in `data/cores/flycast.toml` (key `licence`), in the line of the core in `os/board/pc/LICENCES.txt` and `os/board/rpi/LICENCES.txt`, and first in `LIBRETRO_FLYCAST_LICENSE`. `LIBRETRO_FLYCAST_LICENSE` then lists the licence of each part of the table. The owner's first statement was `GPL-3.0-or-later`; the review corrected it as a fact, because xBRZ and the picoTCP choice allow no later version.
4. The licence of the frontend does not change. It stays GPL-3.0-or-later (ADR 0002), and that licence allows a combination under the GPL version 3.
5. The network features of the core stay in the library and are off by owned options (`docs/spec/dreamcast.md`, section 2.3). This is a product rule of the orchestrator, not a licence rule.
6. The image ships the licence text or notice of every part of the table that is in the library (item 2 under "What the image ships" lists them). `.hash` holds the SHA-256 of each.
7. Sources follow ADR 0018: the `legal-info` sources archive of each image holds the archive of the core and the five submodule archives, and is published beside the image. The written offer of `LICENCES.txt` covers the core.
8. A change of the pin is a new check of the licence: the table above, read again at the new tag and submodule commits. A part with a licence that does not allow distribution with the GPL frontend stops the update.

## Consequences

### What the image ships

1. **The core as a separate library.** `flycast_libretro.so` sits in `/usr/lib/libretro`. The frontend loads it at run time through the libretro API, one core at a time (ADR 0019). The frontend has no Flycast code.
2. **The licence texts and notices.** `LIBRETRO_FLYCAST_LICENSE_FILES` names:
   - from the source of the core: `LICENSE` of Flycast; `core/deps/xbrz/License.txt`; `core/deps/picotcp/COPYING`, `LICENSE.GPLv2` and `LICENSE.GPLv3`; `core/deps/libchdr/LICENSE.txt` and the files of zlib, Zstandard and the LZMA SDK in it; `core/deps/asio/asio/COPYING`; `core/deps/nowide/LICENSE`; `core/deps/xbyak/COPYRIGHT`; a vixl file header; `core/deps/tinygettext/LICENSE.md`; `core/deps/libzip/LICENSE`; a libelf file header; `core/deps/xxHash/LICENSE`; `core/deps/glm/copying.txt`; a json and a stb header; a libretro-common header; the BSD-3-Clause headers of `core/hw/naomi/awcartridge.cpp`, `gdcartridge.cpp`, `m1cartridge.cpp`, `m4cartridge.cpp` and `core/hw/flashrom/x76f100.cpp`; the MIT header of `core/hw/bba/rtl8139c.cpp`;
   - notice files that NEPTRON writes in `os/package/libretro-flycast/notices/`. A post-extract hook copies them into the source folder, so `_LICENSE_FILES` can name them, and `.hash` holds the SHA-256 of each. Each file names its source: the MIT text of `md5.cpp` (`LICENSE` of `ulwanski/md5`, commit `bca18c217a18aa5e4381da4293552b962f4f663d`); the MIT text of CMakeRC (`LICENSE.txt` of `vector-of-bool/cmrc`, commit `952ffddba731fc110bd50409e8d2b8a06abbd237`); the BSD-3-Clause text of miniupnpc 2.2.5 (`LICENSE` of `miniupnp/miniupnp` at the tag `miniupnpc_2_2_5`); the OFL-1.1 text and the copyright notice of Terminus, from a pinned Terminus release; the attribution of Sony 12x24rk, from the X.Org `font-sony-misc` notice; and the statement of GNU Unifont 15.0.01, from its release.

   Step 2 of the spec reads each file at its pin and fixes the list. `make legal-info` copies them to `legal-info/licenses/libretro-flycast-<commit>/`. `install-licences.sh` puts them in `/usr/share/licenses`, and the post-image step of each board puts them in `legal/licenses` on the boot partition.
3. **The list of parts.** `legal-info/manifest.csv`, in `/usr/share/licenses` and in `legal/` on the boot partition, has one line for the package with `LIBRETRO_FLYCAST_LICENSE`. `LICENCES.txt` has the line of the core: the licence `GPL-3.0-only`, then each bundled part with its licence, as the lines of the other cores do. It has one more line for the Naomi index (`docs/spec/dreamcast.md`, section 1.2), with the licence of `naomi_roms.cpp`: GPL-2.0-or-later, with the MAME data under LGPL-2.1-or-later.
4. **The source.** The package pins the commit of the tag in `LIBRETRO_FLYCAST_VERSION`, and each submodule archive at its commit. `LICENCES.txt` names the upstream repository `github.com/flyinghead/flycast` and the commit `5aa091fde632fb332c8d8c34e280d62dc951954c`. The `legal-info` sources archive beside the image holds the six archives. NEPTRON changes no source file, so there is no patch to publish.
5. **The build recipe.** The files of `os/package/libretro-flycast/` (the makefile with the CMake flags, the post-extract hook, the hashes and the notice files) are part of the Corresponding Source of the library: they are the scripts that control its build. They reach users through the NEPTRON tree at the commit of the image, which the sources archive of ADR 0018 holds. The written offer covers an image that reached somebody without its source.

### Checks that prove it

- `cargo xtask verify --tier 1` runs the tests of `xtask/src/os/defconfig.rs`. With `libretro-flycast` in `CORE_PACKAGES`, the test `each_core_is_pinned_hashed_and_installed_under_its_library_name` proves that the version is a commit, that the archive of the core has a SHA-256, that each file of `_LICENSE_FILES` has a SHA-256 (the notice files included), and that the library goes to `/usr/lib/libretro`. Step 2 adds a test there that each archive of `_EXTRA_DOWNLOADS` has a SHA-256, and a test in `xtask/src/os/licences.rs` (the licence tests of the images) that both `LICENCES.txt` files name `flycast_libretro.so` with `GPL-3.0-only`, and the Naomi index with its licence. `cargo deny` in tier 0 covers the Rust crates only, not the core.
- The image build: Buildroot checks each hash at download and at `legal-info`. `install-licences.sh` fails with no `manifest.csv`. The gate of step 2 reads `legal/licenses/libretro-flycast-<commit>/` and `legal/manifest.csv` on the boot partition of the PC and the Pi image, and checks that `legal-info/sources` holds the six archives.

### What is not certain

This ADR records the facts that the research read. It is not a legal opinion.

- **Files with no notice.** About 140 Flycast files have no notice. They are under the root `LICENSE`, the GPL version 2 text with no version statement. Section 9 of the GPL version 2 says: if the Program does not specify a version number of the licence, the recipient may choose any version ever published. So the GPL version 3 is available for these files. The doubt is small: a holder could still say that the project meant version 2 only. Every distribution that ships this library carries the same doubt. The project can ask the Flycast author to confirm "or later".
- `decrypt.cpp` and `dsp.cpp` name an origin but no licence. Yabause is GPL-2.0-or-later, and MAME is BSD-3-Clause today. `cdipsr.*` has no header and an unknown origin. With option B the project ships these files as built and carries this risk, with the files with no notice.
- The fonts are made from free fonts; GNU Unifont 15.0.01 names "GPL" with no version in the `fonts/` notes. Step 2 reads the statement of the Unifont release.
- The Naomi ROM table cites MAME data "license:LGPL-2.1+".

### Other consequences

- The package keeps no NEPTRON patch. A pin update is a new tag, new archive hashes and a new read of the table (Decision 8).
- Texture upscaling cannot be turned on. The build has `USE_OPENMP=OFF`, so the core does not declare `reicast_texupscale` (`libretro_core_options.h`, lines 572 to 604, under `#ifdef _OPENMP`). The value stays at the core default 1. The xBRZ code is in the library but never runs. Trace step A proves that the key is not declared.

## Alternatives

- **Option A, not taken.** Four NEPTRON patches: a CMake option that leaves xBRZ out, an ISO 9660 header written from ECMA-119, a new achievements stub, and a build without miniupnpc. The core would then have no GPL-3.0-only part. picoTCP would stay, so the result would be GPL-2.0-only, not GPL-2.0-or-later. The owner did not take it. The frontend is GPL-3.0-or-later, so a GPL-3.0-only core is compatible. The patches cost work at each new tag, and every other distribution ships the library as built.
- Build with the upstream Makefile of the libretro fork: that fork is behind the tag and has the same files.
- Fetch every submodule with Git: simpler, but 24 submodules, a large download, and `legal-info` would carry sources that the build does not use.
- No Dreamcast in 0.2: the taskboard puts it in 0.2.
