#!/bin/sh
# Checks the SD card image of the Raspberry Pi release variant without a
# Pi: the partition table that os/board/rpi/genimage.cfg describes, the
# release signature, the files of the boot partition for the Pi 3, 4 and
# 5, the model sections of config.txt, and the release command line.
# Needs sfdisk (util-linux) and mtools.

set -eu
export MTOOLS_SKIP_CHECK=1

img=$1
fail() {
	echo "check-pi-image: $*" >&2
	exit 1
}

[ -f "$img" ] || fail "no image at $img"
dump=$(sfdisk --dump "$img")
echo "$dump"

echo "$dump" | grep -qx 'label: dos' || fail "the table is not MBR"
echo "$dump" | grep -qx 'label-id: 0x4e505052' || fail "the disk signature is not 4e505052 (release)"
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
	LICENCES.txt legal/manifest.csv legal/LICENCE.broadcom \
	legal/neptron-rust/neptron.txt legal/neptron-rust/neptron-launch.txt \
	legal/neptron-rust/neptronctl.txt; do
	mdir -i "$boot" "::$file" > /dev/null 2>&1 || fail "the boot partition has no $file"
done
if mdir -i "$boot" ::overlays/disable-bt.dtbo > /dev/null 2>&1; then
	fail "the release image holds the overlay of the development variant"
fi

# The output file of a Pi 4 is empty in the image: HDMI.
[ -z "$(mtype -i "$boot" ::neptron-output.txt)" ] ||
	fail "neptron-output.txt is not empty; the image must start a Pi 4 on HDMI"

# The keys of config.txt for each model section, as "section:key". Lines
# before the first section are for every model ("all").
keys=$(mtype -i "$boot" ::config.txt | tr -d '\r' | awk '
	BEGIN { s = "all" }
	/^[ \t]*(#|$)/ { next }
	/^\[/ { s = substr($0, 2, length($0) - 2); next }
	{ print s ":" $0 }')
for want in pi3:dtparam=audio=on pi3:dtoverlay=vc4-kms-v3d,composite \
	pi02:dtoverlay=vc4-kms-v3d,composite pi02:enable_tvout=1 \
	pi4:dtparam=audio=on pi4:dtoverlay=vc4-kms-v3d-pi4 "pi4:include neptron-output.txt" \
	pi5:dtoverlay=vc4-kms-v3d-pi5,composite; do
	echo "$keys" | grep -qxF "$want" || fail "config.txt has no line ${want#*:} in [${want%%:*}]"
done
if echo "$keys" | grep -Eq '^all:dt(overlay|param)='; then
	fail "config.txt has a dtoverlay or dtparam line for every model"
fi
if echo "$keys" | grep -Eq '^pi4:(enable_tvout|.*composite)'; then
	fail "config.txt turns composite on for a Pi 4; the image must start it on HDMI"
fi
# Each overlay that config.txt names is on the partition.
for overlay in $(echo "$keys" | sed -n 's/^[^:]*:dtoverlay=\([^,]*\).*/\1/p' | sort -u); do
	mdir -i "$boot" "::overlays/$overlay.dtbo" > /dev/null 2>&1 ||
		fail "config.txt names the overlay $overlay, which is not on the partition"
done

cmdline=$(mtype -i "$boot" ::cmdline.txt)
echo "cmdline.txt: $cmdline"
case $cmdline in
*root=PARTUUID=4e505052-02*) ;;
*) fail "cmdline.txt does not name the release root" ;;
esac
case " $cmdline " in
*" quiet "*) ;;
*) fail "cmdline.txt of the release image has no quiet" ;;
esac
echo "check-pi-image: the layout of $img is the release layout"
