#!/bin/sh
# Checks that the Raspberry Pi kernel gets exactly one kernel patch: the
# NEPTRON patch that lets the vc4 DPI accept interlaced modes, with the
# SHA-256 that linux.hash gives for it. The Pi needs no other: the 15 kHz
# patch set of the PC image changes the DRM core and PC graphics drivers,
# and NEPTRON sets the modes of the Pi through atomic KMS. Each of these
# is a fault:
#
# - BR2_LINUX_KERNEL_PATCH is not empty (the PC defconfig sets it);
# - BR2_GLOBAL_PATCH_DIR is not exactly the patch directory of this board
#   (the PC uses os/patches, and a second directory would add its patches);
# - that directory holds any file other than the two hash files and the
#   one patch;
# - the patch is missing, or its SHA-256 is not the one of linux.hash.
#
# Exits with 0 when only the one patch can reach the kernel, else with 1
# and one line for each fault.
#
# Usage: check-kernel-patches.sh BR2_CONFIG EXTERNAL_DIR

set -eu

# The one patch directory of this board, as the defconfig writes it.
PATCH_DIR='$(BR2_EXTERNAL_NEPTRON_PATH)/board/rpi/patches'
# The one patch of the Pi kernel.
PATCH=linux/0001-drm-vc4-dpi-accept-interlaced-modes.patch
# The only files it may hold: the hashes of the Pi kernel and the patch.
ALLOWED="linux/linux.hash linux-headers/linux-headers.hash $PATCH"

br2_config=$1
external=$2
if [ ! -r "$br2_config" ]; then
	echo "check-kernel-patches: cannot read '$br2_config'" >&2
	exit 1
fi
status=0

patch=$(sed -n 's/^BR2_LINUX_KERNEL_PATCH="\(.*\)"$/\1/p' "$br2_config")
if [ -n "$patch" ]; then
	echo "check-kernel-patches: BR2_LINUX_KERNEL_PATCH is '$patch'; the Pi kernel takes only $PATCH" >&2
	status=1
fi

dirs=$(sed -n 's/^BR2_GLOBAL_PATCH_DIR="\(.*\)"$/\1/p' "$br2_config")
if [ "$dirs" != "$PATCH_DIR" ]; then
	echo "check-kernel-patches: BR2_GLOBAL_PATCH_DIR is '$dirs', not '$PATCH_DIR'" >&2
	status=1
fi

# Every file and folder below the patch directory, by its path in it.
patches=$external/board/rpi/patches
if [ ! -d "$patches" ]; then
	echo "check-kernel-patches: $patches is missing" >&2
	exit 1
fi
for path in $(cd "$patches" && find . -mindepth 1 | sed 's|^\./||'); do
	[ -d "$patches/$path" ] && [ ! -L "$patches/$path" ] && continue
	case " $ALLOWED " in
	*" $path "*) ;;
	*)
		echo "check-kernel-patches: $patches/$path is in the patch directory; it may hold only $ALLOWED" >&2
		status=1
		;;
	esac
done

# The SHA-256 of a file, with the tool of the build host or of macOS.
sha256() {
	if command -v sha256sum > /dev/null 2>&1; then
		sha256sum "$1" | cut -d ' ' -f 1
	else
		shasum -a 256 "$1" | cut -d ' ' -f 1
	fi
}

name=${PATCH#linux/}
if [ ! -f "$patches/$PATCH" ] || [ -L "$patches/$PATCH" ]; then
	echo "check-kernel-patches: $patches/$PATCH is missing; the Pi kernel needs it for interlace on the DPI" >&2
	status=1
else
	# A missing linux.hash gives no line, which is the fault below.
	want=$(awk -v f="$name" '$1 == "sha256" && $3 == f { print $2 }' "$patches/linux/linux.hash" 2>/dev/null) || want=
	got=$(sha256 "$patches/$PATCH")
	if [ -z "$want" ]; then
		echo "check-kernel-patches: $patches/linux/linux.hash has no sha256 line for $name" >&2
		status=1
	elif [ "$got" != "$want" ]; then
		echo "check-kernel-patches: $patches/$PATCH has the SHA-256 $got, not $want of linux.hash" >&2
		status=1
	fi
fi
exit $status
