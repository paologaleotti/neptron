################################################################################
#
# libretro-flycast
#
################################################################################

# The commit of the tag v2.7.
LIBRETRO_FLYCAST_VERSION = 5aa091fde632fb332c8d8c34e280d62dc951954c
LIBRETRO_FLYCAST_SITE = $(call github,flyinghead,flycast,$(LIBRETRO_FLYCAST_VERSION))

# A GitHub archive holds no submodules. These five are the only ones that
# the libretro build with the options below uses; tinycmmc is a submodule
# of tinygettext, and its CMake modules are needed at configure time only.
LIBRETRO_FLYCAST_LIBCHDR_VERSION = 5f82799f2c8cad1e9cd26d39a0f8d36369a5534b
LIBRETRO_FLYCAST_ASIO_VERSION = d3402006e84efb6114ff93e4f2b8508412ed80d5
LIBRETRO_FLYCAST_XBYAK_VERSION = 0d67fd1530016b7c56f3cd74b3fca920f4c3e2b4
LIBRETRO_FLYCAST_TINYGETTEXT_VERSION = 41572a67f96013691685a38f0032f3c97aa34f79
LIBRETRO_FLYCAST_TINYCMMC_VERSION = 9a51e13802d930feb7261ba8876940659b258cb7
LIBRETRO_FLYCAST_EXTRA_DOWNLOADS = \
	https://github.com/flyinghead/libchdr/archive/$(LIBRETRO_FLYCAST_LIBCHDR_VERSION)/libchdr-$(LIBRETRO_FLYCAST_LIBCHDR_VERSION).tar.gz \
	https://github.com/flyinghead/asio/archive/$(LIBRETRO_FLYCAST_ASIO_VERSION)/asio-$(LIBRETRO_FLYCAST_ASIO_VERSION).tar.gz \
	https://github.com/herumi/xbyak/archive/$(LIBRETRO_FLYCAST_XBYAK_VERSION)/xbyak-$(LIBRETRO_FLYCAST_XBYAK_VERSION).tar.gz \
	https://github.com/flyinghead/tinygettext/archive/$(LIBRETRO_FLYCAST_TINYGETTEXT_VERSION)/tinygettext-$(LIBRETRO_FLYCAST_TINYGETTEXT_VERSION).tar.gz \
	https://github.com/Grumbel/tinycmmc/archive/$(LIBRETRO_FLYCAST_TINYCMMC_VERSION)/tinycmmc-$(LIBRETRO_FLYCAST_TINYCMMC_VERSION).tar.gz

# The library as built is GPL-3.0-only: xBRZ allows the GPL version 3 and
# no later version, and only the GPL-3.0-only choice of picoTCP combines
# with it (ADR 0031). The list after it gives the licence of each part.
LIBRETRO_FLYCAST_LICENSE = GPL-3.0-only, \
	GPL-2.0-or-later (Flycast, ARM7 core from VBA, log code from Dolphin, Naomi ROM table, neep font), \
	GPL-2.0 text with no version (Flycast files with no notice), \
	GPL-3.0-only (xBRZ), \
	GPL-3.0-or-later (ISO 9660 types from libcdio), \
	GPL-3.0 (achievements stub from DuckStation, chosen of GPL-3.0 OR CC-BY-NC-ND-4.0), \
	GPL-3.0-only (picoTCP, chosen of GPL-2.0-only OR GPL-3.0-only), \
	LGPL-2.1-or-later (MAME data of the Naomi ROM table), \
	MIT (RTL8139 model from QEMU, md5, nlohmann json, libretro-common, CMakeRC), \
	BSD-3-Clause (Naomi and Atomiswave carts from MAME, miniupnpc, libzip, vixl, libchdr, xbyak), \
	BSD-2-Clause (libelf, xxHash), \
	BSL-1.0 (nowide, asio), \
	Zlib (zlib, tinygettext), \
	MIT (dirent.h of tinygettext), \
	BSD-3-Clause or GPL-2.0-only (Zstandard), \
	Public Domain (LZMA SDK, jiskan fonts), \
	Public Domain or MIT (stb), \
	Public Domain or MIT-0 (dr_flac), \
	Happy Bunny or MIT (glm), \
	OFL-1.1 (Terminus font), \
	GPL-2.0-or-later with font embedding exception or OFL-1.1 (GNU Unifont 15.0.01), \
	Sony attribution licence (Sony 12x24rk font), \
	no licence stated (Naomi EEPROM and flash data, translations, F355 print template, cart decryption, AICA DSP, CDI parser)
LIBRETRO_FLYCAST_LICENSE_FILES = \
	LICENSE \
	core/deps/xbrz/License.txt \
	core/deps/picotcp/COPYING \
	core/deps/picotcp/LICENSE.GPLv2 \
	core/deps/picotcp/LICENSE.GPLv3 \
	core/deps/libchdr/LICENSE.txt \
	core/deps/libchdr/deps/zlib-1.3.1/LICENSE \
	core/deps/libchdr/deps/zstd-1.5.6/LICENSE \
	core/deps/libchdr/deps/zstd-1.5.6/COPYING \
	core/deps/libchdr/deps/lzma-24.05/LICENSE \
	core/deps/asio/asio/COPYING \
	core/deps/asio/asio/LICENSE_1_0.txt \
	core/deps/nowide/LICENSE \
	core/deps/xbyak/COPYRIGHT \
	core/deps/vixl/aarch64/assembler-aarch64.cc \
	core/deps/tinygettext/LICENSE.md \
	core/deps/libzip/LICENSE \
	core/deps/libelf/src/elf.c \
	core/deps/xxHash/LICENSE \
	core/deps/glm/copying.txt \
	core/deps/json/json.hpp \
	core/deps/stb/stb_image.h \
	core/deps/libretro-common/glsm/glsm.c \
	core/hw/naomi/awcartridge.cpp \
	core/hw/naomi/gdcartridge.cpp \
	core/hw/naomi/m1cartridge.cpp \
	core/hw/naomi/m4cartridge.cpp \
	core/hw/flashrom/x76f100.cpp \
	core/hw/bba/rtl8139c.cpp \
	neptron-notices/md5-LICENSE.txt \
	neptron-notices/cmrc-LICENSE.txt \
	neptron-notices/miniupnpc-LICENSE.txt \
	neptron-notices/libelf-BSD-2-Clause.txt \
	neptron-notices/terminus-font-OFL.txt \
	neptron-notices/sony-12x24rk-COPYING.txt \
	neptron-notices/unifont-15.0.01-COPYING.txt
LIBRETRO_FLYCAST_DEPENDENCIES = libgles
LIBRETRO_FLYCAST_SUPPORTS_IN_SOURCE_BUILD = NO

define LIBRETRO_FLYCAST_EXTRACT_SUBMODULE
	mkdir -p $(@D)/$(2)
	$(ZCAT) $(LIBRETRO_FLYCAST_DL_DIR)/$(1) | \
		$(TAR) --strip-components=1 -C $(@D)/$(2) $(TAR_OPTIONS) -
endef

# tinygettext comes before tinycmmc, which sits inside it.
define LIBRETRO_FLYCAST_EXTRACT_SUBMODULES
	$(call LIBRETRO_FLYCAST_EXTRACT_SUBMODULE,libchdr-$(LIBRETRO_FLYCAST_LIBCHDR_VERSION).tar.gz,core/deps/libchdr)
	$(call LIBRETRO_FLYCAST_EXTRACT_SUBMODULE,asio-$(LIBRETRO_FLYCAST_ASIO_VERSION).tar.gz,core/deps/asio)
	$(call LIBRETRO_FLYCAST_EXTRACT_SUBMODULE,xbyak-$(LIBRETRO_FLYCAST_XBYAK_VERSION).tar.gz,core/deps/xbyak)
	$(call LIBRETRO_FLYCAST_EXTRACT_SUBMODULE,tinygettext-$(LIBRETRO_FLYCAST_TINYGETTEXT_VERSION).tar.gz,core/deps/tinygettext)
	$(call LIBRETRO_FLYCAST_EXTRACT_SUBMODULE,tinycmmc-$(LIBRETRO_FLYCAST_TINYCMMC_VERSION).tar.gz,core/deps/tinygettext/external/tinycmmc)
endef
LIBRETRO_FLYCAST_POST_EXTRACT_HOOKS += LIBRETRO_FLYCAST_EXTRACT_SUBMODULES

# The notices of parts whose source has no licence text. They change no
# file of the core; they sit in the source folder so that
# LIBRETRO_FLYCAST_LICENSE_FILES can name them.
define LIBRETRO_FLYCAST_COPY_NOTICES
	mkdir -p $(@D)/neptron-notices
	cp $(LIBRETRO_FLYCAST_PKGDIR)/notices/*.txt $(@D)/neptron-notices/
endef
LIBRETRO_FLYCAST_POST_EXTRACT_HOOKS += LIBRETRO_FLYCAST_COPY_NOTICES

# The images have OpenGL ES 3 and no desktop GL library. Vulkan, Lua,
# breakpad and the Windows renderers are not in release 0.2. OpenMP off
# keeps libgomp out of the image and leaves texture upscaling out of the
# option list. Buildroot passes BUILD_SHARED_LIBS=ON, and the option()
# lines of the core then build nowide and libzip as nowide.so and zip.so,
# which the package does not install, so the core does not load. OFF
# links them into the core.
LIBRETRO_FLYCAST_CONF_OPTS = \
	-DBUILD_SHARED_LIBS=OFF \
	-DLIBRETRO=ON \
	-DUSE_GLES=ON \
	-DUSE_OPENGL=ON \
	-DUSE_VULKAN=OFF \
	-DUSE_OPENMP=OFF \
	-DUSE_LUA=OFF \
	-DUSE_BREAKPAD=OFF \
	-DUSE_DX9=OFF \
	-DUSE_DX11=OFF \
	-DCMAKE_BUILD_TYPE=Release

define LIBRETRO_FLYCAST_INSTALL_TARGET_CMDS
	$(INSTALL) -D -m 0755 $(LIBRETRO_FLYCAST_BUILDDIR)/flycast_libretro.so \
		$(TARGET_DIR)/usr/lib/libretro/flycast_libretro.so
endef

$(eval $(cmake-package))
