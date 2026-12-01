################################################################################
#
# wsdd2
#
################################################################################

# The last commit of the NETGEAR repository (2023-12-20), which OpenWrt
# packages too. The NETGEAR repository is gone; the fork RMerl/wsdd2 holds
# the commit.
WSDD2_VERSION = b676d8ac8f1aef792cb0761fb68a0a589ded3207
WSDD2_SITE = $(call github,RMerl,wsdd2,$(WSDD2_VERSION))
# Each source file says "version 3 of the License, or (at your option) any
# later version". nl_debug.c and nl_debug.h (BSD-3-Clause) are a debug
# tool that is not built.
WSDD2_LICENSE = GPL-3.0+
WSDD2_LICENSE_FILES = LICENSE

# The three files of the server, as the upstream makefile builds them,
# with the flags of the target in place of its -O0 -g.
define WSDD2_BUILD_CMDS
	$(TARGET_CC) $(TARGET_CFLAGS) $(TARGET_LDFLAGS) \
		-o $(@D)/wsdd2 $(@D)/wsdd2.c $(@D)/wsd.c $(@D)/llmnr.c
endef

define WSDD2_INSTALL_TARGET_CMDS
	$(INSTALL) -D -m 0755 $(@D)/wsdd2 $(TARGET_DIR)/usr/sbin/wsdd2
endef

$(eval $(generic-package))
