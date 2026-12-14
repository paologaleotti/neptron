################################################################################
#
# dtmerge
#
################################################################################

# The last commit of raspberrypi/utils that changes the dtmerge folder
# (2026-11-19). Only dtmerge is built: the other tools of the repository
# need target libraries, and the image check needs none of them.
DTMERGE_VERSION = 5e9e2da862917107d5819be4a8903d9560595b9e
DTMERGE_SITE = $(call github,raspberrypi,utils,$(DTMERGE_VERSION))
DTMERGE_LICENSE = BSD-3-Clause
DTMERGE_LICENSE_FILES = LICENCE
HOST_DTMERGE_DEPENDENCIES = host-dtc

# dtmerge and the overlay library it uses, as the CMake file of the
# folder builds them, against the libfdt of host-dtc. That package puts
# the libfdt headers in a folder of their own.
define HOST_DTMERGE_BUILD_CMDS
	$(HOSTCC) $(HOST_CFLAGS) -I$(HOST_DIR)/include/libfdt \
		-o $(@D)/dtmerge/dtmerge \
		$(@D)/dtmerge/dtmerge.c $(@D)/dtmerge/dtoverlay.c \
		$(HOST_LDFLAGS) -lfdt
endef

define HOST_DTMERGE_INSTALL_CMDS
	$(INSTALL) -D -m 0755 $(@D)/dtmerge/dtmerge $(HOST_DIR)/bin/dtmerge
endef

$(eval $(host-generic-package))
