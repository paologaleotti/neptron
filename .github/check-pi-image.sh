#!/bin/sh
# Checks the SD card image of the Raspberry Pi without a Pi: the
# partition table that os/board/rpi/genimage.cfg describes, the signature
# of the variant, the files of the boot partition for the Pi 3, 4 and 5
# with the overlays of the GPIO boards, config.txt
# (os/board/rpi/check-config-txt.sh, dtoverlay= first), the empty video output
# include, the shipped neptron.toml, and the command line of the variant.
# Needs sfdisk (util-linux) and mtools.
#
# Usage: check-pi-image.sh IMAGE [release|dev]
#
# The variant is release when it is not given.

set -eu
export MTOOLS_SKIP_CHECK=1

img=$1
variant=${2:-release}
repo=$(cd "$(dirname "$0")/.." && pwd)
case $variant in
release) signature=4e505052 ;;
dev) signature=4e505044 ;;
*)
	echo "check-pi-image: the variant is release or dev, not '$variant'" >&2
	exit 1
	;;
esac
fail() {
	echo "check-pi-image: $*" >&2
	exit 1
}

[ -f "$img" ] || fail "no image at $img"
dump=$(sfdisk --dump "$img")
echo "$dump"

echo "$dump" | grep -qx 'label: dos' || fail "the table is not MBR"
echo "$dump" | grep -qx "label-id: 0x$signature" || fail "the disk signature is not $signature ($variant)"
# Sectors of 512 bytes: 4 MiB, 132 MiB and 516 MiB; sizes 128, 384, 256 MiB.
for row in '1 8192 262144 c' '2 270336 786432 83' '3 1056768 524288 83'; do
	set -- $row
	echo "$dump" | grep -Eq "^$img$1 : start= *$2, size= *$3, type=$4" ||
		fail "partition $1 is not at sector $2 with $3 sectors and type $4"
done
if echo "$dump" | grep -q "^${img}4 "; then
	fail "the image has a partition 4; the first boot makes the share"
fi

boot="$img@@$((8192 * 512))"
for file in bootcode.bin start.elf fixup.dat start4.elf fixup4.dat config.txt \
	neptron-output.txt cmdline.txt Image \
	bcm2710-rpi-3-b.dtb bcm2710-rpi-3-b-plus.dtb bcm2710-rpi-zero-2-w.dtb \
	bcm2711-rpi-4-b.dtb bcm2712-rpi-5-b.dtb bcm2712d0-rpi-5-b.dtb bcm2712-d-rpi-5-b.dtb \
	overlays/vc4-kms-v3d.dtbo overlays/vc4-kms-v3d-pi4.dtbo overlays/vc4-kms-v3d-pi5.dtbo \
	overlays/vc4-kms-dpi-generic.dtbo overlays/audremap.dtbo overlays/neptron-dpi-pins.dtbo \
	LICENCES.txt legal/manifest.csv legal/LICENCE.broadcom \
	legal/neptron-rust/neptron.txt legal/neptron-rust/neptron-launch.txt \
	legal/neptron-rust/neptronctl.txt neptron.toml; do
	mdir -i "$boot" "::$file" > /dev/null 2>&1 || fail "the boot partition has no $file"
done
if mdir -i "$boot" ::overlays/disable-bt.dtbo > /dev/null 2>&1; then
	[ "$variant" = dev ] || fail "the release image holds the overlay of the development variant"
else
	[ "$variant" = release ] || fail "the development image has no overlays/disable-bt.dtbo"
fi

# The video output include is empty in the image: the outputs of the
# overlay line of each model, HDMI on a Pi 4, and never a GPIO board.
[ -z "$(mtype -i "$boot" ::neptron-output.txt)" ] ||
	fail "neptron-output.txt is not empty; the image must start on the outputs of config.txt"

# neptron.toml is the shipped text, byte for byte.
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mcopy -n -i "$boot" ::neptron.toml "$work/neptron.toml"
cmp -s "$work/neptron.toml" "$repo/os/board/rpi/neptron.toml" ||
	fail "neptron.toml of the boot partition is not os/board/rpi/neptron.toml"

mcopy -n -i "$boot" ::config.txt "$work/config.txt"
sh "$repo/os/board/rpi/check-config-txt.sh" "$work/config.txt" "$variant" ||
	fail "config.txt is not the config.txt of the $variant variant"

# Each overlay that config.txt names is on the partition.
keys=$(tr -d '\r' < "$work/config.txt" | awk '/^[ \t]*(#|$)/ { next } { print }')
# An empty dtoverlay first stops the overlay of a HAT EEPROM.
[ "$(echo "$keys" | head -n 1)" = "dtoverlay=" ] ||
	fail "the first directive line of config.txt is not dtoverlay="
for overlay in $(echo "$keys" | sed -n 's/^dtoverlay=\([^,]*\).*/\1/p' | sort -u); do
	mdir -i "$boot" "::overlays/$overlay.dtbo" > /dev/null 2>&1 ||
		fail "config.txt names the overlay $overlay, which is not on the partition"
done
cmdline=$(mtype -i "$boot" ::cmdline.txt)
echo "cmdline.txt: $cmdline"
case $cmdline in
*root=PARTUUID=$signature-02*) ;;
*) fail "cmdline.txt does not name the $variant root" ;;
esac
case $variant-" $cmdline " in
release-*" quiet "*) ;;
release-*) fail "cmdline.txt of the release image has no quiet" ;;
dev-*" quiet "*) fail "cmdline.txt of the development image has quiet" ;;
esac
echo "check-pi-image: the layout of $img is the $variant layout"
