#!/bin/sh
# Checks the final configuration of the Raspberry Pi kernel. The kernel
# must set no mode of its own (the CRT safety model, layer 8), the SMB
# server of the network share must be built in, with no SMB1, no RDMA
# transport and no Kerberos, the watchdog driver must be built in (the
# power-off and the reboot of a Pi go through it), and vc4, v3d and the
# RP1 VEC must be built in with the I2C controllers of the HDMI DDC bus.
# The power button and the fan of a Pi 5 must work before any module
# loads. The drivers of the root filesystem on the SD card must be built
# in, the packet filter of the network share must be built in, and IPv6
# must be off. The DPI of the GPIO boards needs its panel driver and the
# RP1 DPI driver built in, the RP1 PIO driver off (so the RP1 DPI refuses
# interlace) with every driver that calls it, and debugfs for the clock reads. The kernel command line
# must not set a module parameter of the RP1 DPI driver. OF_CONFIGFS must
# be off: the frontend checks the live device tree before it opens the
# DPI card, and the tree must not change after the boot. The fragments set
# these options, but another option can select one again. Exits with 0
# when all hold, else with 1 and one line for each fault. A missing or
# unreadable file is a fault.
#
# Usage: check-kernel-config.sh BR2_CONFIG BUILD_DIR [CMDLINE]
#
# CMDLINE is the file with the kernel command line, by default the
# template cmdline.txt beside this script. A test gives another one.
#
# The kernel of this board is a custom tarball, which Buildroot builds in
# BUILD_DIR/linux-custom. A configuration with another kernel source is a
# fault: the file checked would not be the kernel of the image.

OPTIONS="VT FB DRM_FBDEV_EMULATION FRAMEBUFFER_CONSOLE DRM_SIMPLEDRM SYSFB_SIMPLEFB \
DRM_PANIC DRM_EFIDRM DRM_VESADRM DRM_CLIENT_LOG"
SHARE_OFF="SMB_INSECURE_SERVER SMB_SERVER_SMBDIRECT SMB_SERVER_KERBEROS5"
SHARE_ON="SMB_SERVER"
POWER_ON="BCM2835_WDT"
BOARD_ON="KEYBOARD_GPIO SENSORS_PWM_FAN"
DISPLAY_ON="DRM_VC4 DRM_V3D DRM_RP1_VEC I2C_BCM2835 I2C_BRCMSTB"
# The image has no initramfs: the kernel mounts the EROFS root from the SD
# card itself. The Pi 3 reads its card through the sdhost controller
# (MMC_BCM2835), the Pi 4 through sdhci-iproc (emmc2), and the Pi 5
# through sdhci-brcmstb.
# The DPI of the GPIO boards: panel-dpi is part of panel-simple, and the
# Pi 5 DPI is a driver of its own. debugfs holds the clock tree that the
# frontend reads before and after each DPI commit.
DPI_ON="DRM_PANEL_SIMPLE DRM_RP1_DPI DEBUG_FS"
# With the RP1 PIO driver reachable, the RP1 DPI driver takes interlaced
# and composite sync modes, which send a wrong sync with no GPIO 1.
DPI_OFF="RP1_PIO"
# The drivers that call the RP1 PIO driver. Their Kconfig does not
# always depend on it (PWM_PIO_RP1 needs only FIRMWARE_RP1), so with the
# PIO driver off such a module has undefined symbols and the kernel build
# stops.
PIO_USERS_OFF="PWM_PIO_RP1 WS2812_PIO_RP1 SERIAL_RP1_PIO_UART"
# The configfs interface that applies an overlay at run time. The app
# checks the live device tree once, before it opens the DPI card, and
# relies on a tree that does not change after that.
TREE_OFF="OF_CONFIGFS"
# The module parameters of the RP1 DPI driver. Each one changes the sync
# or the bus format of every mode, outside the validator.
DPI_CMDLINE="force_csync default_bus_fmt"
ROOT_ON="MMC_BLOCK MMC_BCM2835 MMC_SDHCI_IPROC MMC_SDHCI_BRCMSTB EROFS_FS EROFS_FS_ZIP"
# The packet filter that limits the network share to the local network.
FILTER_ON="NETFILTER NETFILTER_XTABLES NETFILTER_XTABLES_LEGACY IP_NF_IPTABLES IP_NF_IPTABLES_LEGACY IP_NF_FILTER"

set -eu

br2_config=$1
build_dir=$2
cmdline=${3:-$(dirname "$0")/cmdline.txt}
if [ ! -f "$br2_config" ] || ! grep -qx 'BR2_LINUX_KERNEL_CUSTOM_TARBALL=y' "$br2_config"; then
	echo "check-kernel-config: '$br2_config' does not build the kernel from a custom tarball" >&2
	exit 1
fi
config=$build_dir/linux-custom/.config
if [ ! -f "$config" ] || [ ! -r "$config" ]; then
	echo "check-kernel-config: the kernel configuration '$config' is missing" >&2
	exit 1
fi
if [ ! -f "$cmdline" ] || [ ! -r "$cmdline" ]; then
	echo "check-kernel-config: the kernel command line '$cmdline' is missing" >&2
	exit 1
fi
status=0

# 0 when CONFIG_$1 has a value that matches $2; exits on a read error.
has() {
	grep -q "^CONFIG_$1=$2\$" "$config"
	code=$?
	if [ "$code" -gt 1 ]; then
		echo "check-kernel-config: cannot read $config" >&2
		exit 1
	fi
	return "$code"
}

# 0 when the file $1 turns IPv6 off on the kernel command line.
disables_ipv6() {
	grep -v '^[[:space:]]*#' "$1" 2>/dev/null | grep -Eq '(^|[[:space:]])ipv6\.disable=1([[:space:]]|$)'
}

for option in $OPTIONS; do
	if has "$option" '[ym]'; then
		echo "check-kernel-config: CONFIG_$option is on in $config; the kernel must set no mode" >&2
		status=1
	fi
done
for option in $SHARE_OFF; do
	if has "$option" '[ym]'; then
		echo "check-kernel-config: CONFIG_$option is on in $config; the network share serves guests over SMB2 or newer only" >&2
		status=1
	fi
done
for option in $SHARE_ON; do
	if ! has "$option" y; then
		echo "check-kernel-config: CONFIG_$option is not built in in $config; the network share needs it" >&2
		status=1
	fi
done
for option in $POWER_ON; do
	if ! has "$option" y; then
		echo "check-kernel-config: CONFIG_$option is not built in in $config; the power-off and the reboot of a Pi need it" >&2
		status=1
	fi
done
for option in $BOARD_ON; do
	if ! has "$option" y; then
		echo "check-kernel-config: CONFIG_$option is not built in in $config; the power button and the fan of a Pi 5 need it" >&2
		status=1
	fi
done
for option in $DISPLAY_ON; do
	if ! has "$option" y; then
		echo "check-kernel-config: CONFIG_$option is not built in in $config; the display of a Pi needs it" >&2
		status=1
	fi
done
for option in $DPI_ON; do
	if ! has "$option" y; then
		echo "check-kernel-config: CONFIG_$option is not built in in $config; the DPI of the GPIO boards needs it" >&2
		status=1
	fi
done
for option in $DPI_OFF; do
	if has "$option" '[ym]'; then
		echo "check-kernel-config: CONFIG_$option is on in $config; the RP1 DPI must refuse interlace and composite sync" >&2
		status=1
	fi
done
for option in $PIO_USERS_OFF; do
	if has "$option" '[ym]'; then
		echo "check-kernel-config: CONFIG_$option is on in $config; it calls the RP1 PIO driver, which the image does not build" >&2
		status=1
	fi
done
for option in $TREE_OFF; do
	if has "$option" '[ym]'; then
		echo "check-kernel-config: CONFIG_$option is on in $config; the device tree must not change after the boot" >&2
		status=1
	fi
done
for option in $ROOT_ON; do
	if ! has "$option" y; then
		echo "check-kernel-config: CONFIG_$option is not built in in $config; the kernel mounts the root from the SD card with no initramfs" >&2
		status=1
	fi
done
for option in $FILTER_ON; do
	if ! has "$option" y; then
		echo "check-kernel-config: CONFIG_$option is not built in in $config; the packet filter of the network share needs it" >&2
		status=1
	fi
done
# The guest share is for the local network only, and IPv6
# autoconfiguration can give the port a global address. A module is
# accepted only when the command line turns it off, because the first IPv6
# socket loads it on demand.
if has IPV6 y; then
	echo "check-kernel-config: CONFIG_IPV6 is built in in $config; the network share must not be reachable over IPv6" >&2
	status=1
elif has IPV6 m && ! disables_ipv6 "$cmdline"; then
	echo "check-kernel-config: CONFIG_IPV6 is a module in $config and $cmdline does not set ipv6.disable=1; the network share must not be reachable over IPv6" >&2
	status=1
fi
# A parameter of the RP1 DPI driver on the command line, with any module
# prefix and any value.
for param in $DPI_CMDLINE; do
	if grep -v '^[[:space:]]*#' "$cmdline" 2>/dev/null | grep -Eq "(^|[[:space:]]|\.)$param(=|[[:space:]]|\$)"; then
		echo "check-kernel-config: $cmdline sets $param; the RP1 DPI driver must keep the sync and the bus format of the mode" >&2
		status=1
	fi
done
exit $status
