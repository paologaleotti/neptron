################################################################################
#
# libretro-beetle-psx-hw
#
################################################################################

LIBRETRO_BEETLE_PSX_HW_VERSION = b76bfc5f3ea1e4894aa4dda5682cb3326d977921
LIBRETRO_BEETLE_PSX_HW_SITE = $(call github,libretro,beetle-psx-libretro,$(LIBRETRO_BEETLE_PSX_HW_VERSION))
# Mednafen and the core are GPL-2.0-or-later. The OpenBIOS image in the
# core is MIT. libretro-common, with its CHD reader and codecs, is MIT;
# file_path.c holds the notice that each of its files carries
# (docs/spec/playstation.md, section 1).
LIBRETRO_BEETLE_PSX_HW_LICENSE = GPL-2.0+, MIT (OpenBIOS, libretro-common)
LIBRETRO_BEETLE_PSX_HW_LICENSE_FILES = \
	COPYING \
	deps/openbios/LICENSE.txt \
	libretro-common/file/file_path.c
LIBRETRO_BEETLE_PSX_HW_DEPENDENCIES = libgles

# The images have OpenGL ES 3 and no desktop GL library, so the renderer
# is the GLES 3 build of the GL renderer. Vulkan is not in release 0.2.
# GNU Lightning, which the lightrec recompiler needs, is LGPL-3.0-or-later;
# the core's recompiler is off by default, so the build leaves it out. The
# image reads disc images only, so the physical CD-ROM code stays out.
# The makefile finds an x86 host with uname, which names the build
# machine, not the target.
LIBRETRO_BEETLE_PSX_HW_MAKE_OPTS = \
	platform=unix-gles \
	HAVE_OPENGL=1 \
	GLES3=1 \
	HAVE_VULKAN=0 \
	HAVE_LIGHTREC=0 \
	HAVE_CDROM=0
ifeq ($(BR2_x86_64),y)
LIBRETRO_BEETLE_PSX_HW_MAKE_OPTS += IS_X86=1
endif

# The makefile asks git for the version, and the build directory is no git
# checkout. The value keeps the quotes and the leading space of upstream.
define LIBRETRO_BEETLE_PSX_HW_BUILD_CMDS
	$(TARGET_CONFIGURE_OPTS) $(MAKE) -C $(@D) \
		$(LIBRETRO_BEETLE_PSX_HW_MAKE_OPTS) \
		GIT_VERSION='" $(shell echo $(LIBRETRO_BEETLE_PSX_HW_VERSION) | cut -c 1-7)"'
endef

define LIBRETRO_BEETLE_PSX_HW_INSTALL_TARGET_CMDS
	$(INSTALL) -D -m 0755 $(@D)/mednafen_psx_hw_libretro.so \
		$(TARGET_DIR)/usr/lib/libretro/mednafen_psx_hw_libretro.so
endef

$(eval $(generic-package))
