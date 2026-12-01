################################################################################
#
# libretro-pcsx-rearmed
#
################################################################################

LIBRETRO_PCSX_REARMED_VERSION = 921faa093e588c892d702b96419af2196f3d08dc
LIBRETRO_PCSX_REARMED_SITE = $(call github,libretro,pcsx_rearmed,$(LIBRETRO_PCSX_REARMED_VERSION))
# The emulator is GPL-2.0-or-later. The other entries are the libraries
# that this build compiles in (docs/spec/playstation.md, section 1). A
# library with no licence file gives the source file whose header holds
# its notice: zstd.h, miniz.c, dr_flac.h and file_path.c of
# libretro-common (each of its files carries the same MIT notice). The
# arm64 build uses the ari64 recompiler, so lightrec and GNU Lightning
# stay out of the binary.
LIBRETRO_PCSX_REARMED_LICENSE = GPL-2.0+, BSD-3-Clause (libchdr), \
	Public Domain (LZMA SDK), BSD-3-Clause or GPL-2.0-only (zstd), \
	MIT (miniz, libretro-common), Public Domain or MIT-0 (dr_flac)
LIBRETRO_PCSX_REARMED_LICENSE_FILES = \
	COPYING \
	deps/libchdr/LICENSE.txt \
	deps/libchdr/deps/lzma-26.02/LICENSE \
	deps/libchdr/deps/zstd-1.5.7/zstd.h \
	deps/libchdr/deps/miniz-3.1.2/miniz.c \
	deps/libchdr/include/dr_libs/dr_flac.h \
	deps/libretro-common/file/file_path.c

# Buildroot selects BR2_cortex_a53 by default for aarch64, so the QEMU
# aarch64 image takes the Pi 3 flags too.
LIBRETRO_PCSX_REARMED_PLATFORM = rpi3_64

# NEPTRON gives the core disc images only, so the code that reads a
# physical CD-ROM drive stays out.
LIBRETRO_PCSX_REARMED_MAKE_OPTS = \
	platform=$(LIBRETRO_PCSX_REARMED_PLATFORM) \
	HAVE_PHYSICAL_CDROM=0

# The makefile asks git for the version, and the build directory is no git
# checkout. The value keeps the quotes and the leading space of upstream.
define LIBRETRO_PCSX_REARMED_BUILD_CMDS
	$(TARGET_CONFIGURE_OPTS) $(MAKE) -C $(@D) -f Makefile.libretro \
		$(LIBRETRO_PCSX_REARMED_MAKE_OPTS) \
		GIT_VERSION='" $(shell echo $(LIBRETRO_PCSX_REARMED_VERSION) | cut -c 1-7)"'
endef

define LIBRETRO_PCSX_REARMED_INSTALL_TARGET_CMDS
	$(INSTALL) -D -m 0755 $(@D)/pcsx_rearmed_libretro.so \
		$(TARGET_DIR)/usr/lib/libretro/pcsx_rearmed_libretro.so
endef

$(eval $(generic-package))
