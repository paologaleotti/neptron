#!/bin/sh
# Prints the config.txt of the boot partition of a build variant. The
# release variant is the file as it is. The development variant adds the
# serial console:
#
# - enable_uart=1 in the common part, after disable_fw_kms_setup=1;
# - dtoverlay=disable-bt in [pi3], [pi02] and [pi4], before the
#   vc4-kms-v3d line and its comment.
#
# So the include of neptron-output.txt stays the last line of its section,
# and an enable_uart=0 in it comes after enable_uart=1. A dtparam of the
# include then sets a parameter of vc4-kms-v3d, not of disable-bt.
#
# Exits with 1 and prints nothing when a place for a line is not found
# exactly once.
#
# Usage: config-txt.sh CONFIG_TXT release|dev

set -eu

if [ $# -ne 2 ]; then
	echo "usage: config-txt.sh CONFIG_TXT release|dev" >&2
	exit 1
fi
config=$1
case $2 in
release)
	cat "$config"
	exit 0
	;;
dev) ;;
*)
	echo "config-txt.sh: the variant is release or dev, not '$2'" >&2
	exit 1
	;;
esac

out=$(awk '
	function flush() {
		for (i = 1; i <= held; i++) print buffer[i]
		held = 0
	}
	BEGIN { section = "all"; held = 0; uart = 0; bt = 0 }
	/^\[/ { flush(); section = substr($0, 2, length($0) - 2); print; next }
	/^#/ { buffer[++held] = $0; next }
	/^dtoverlay=vc4-kms-v3d/ && (section == "pi3" || section == "pi02" || section == "pi4") {
		print "# The development variant: the PL011 UART goes to GPIO 14 and 15,"
		print "# and Bluetooth is off. The clock of the PL011 does not follow the"
		print "# core clock, so the baud rate stays right. It comes before the"
		print "# vc4-kms-v3d line, so a dtparam of the include does not reach it."
		print "dtoverlay=disable-bt"
		bt++
		flush(); print; next
	}
	{ flush(); print }
	$0 == "disable_fw_kms_setup=1" && section == "all" {
		print "# The development variant: the serial port on GPIO 14 (TX) and 15"
		print "# (RX), 115200 baud, 3.3 V. It carries the kernel log"
		print "# (console=serial0 in cmdline.txt). On a Pi 5 the UART of GPIO 14"
		print "# and 15 is not shared with Bluetooth, so [pi5] has no disable-bt."
		print "enable_uart=1"
		uart++
	}
	END {
		flush()
		if (uart != 1 || bt != 3) {
			printf "config-txt.sh: enable_uart=1 placed %d times and disable-bt %d times, not 1 and 3\n", uart, bt > "/dev/stderr"
			exit 1
		}
	}' "$config")
printf '%s\n' "$out"
