#!/bin/sh
# Post-image step of the Raspberry Pi image: the boot partition, the empty
# state partition, and the SD card image. Buildroot calls it with the
# images directory as $1 and HOST_DIR, BUILD_DIR, BASE_DIR and BR2_CONFIG
# in the environment.

set -eu

images=$1
board=$BR2_EXTERNAL_NEPTRON_PATH/board/rpi

# The disk signature is fixed for each build variant, so the root PARTUUID
# of an image never changes from build to build: "NPP" and R (release) or
# D (development).
dev=no
grep -qx 'BR2_PACKAGE_DROPBEAR=y' "$BR2_CONFIG" && dev=yes
case $dev in
no) signature=4e505052 ;;
yes) signature=4e505044 ;;
esac
echo "post-image: disk signature $signature, root PARTUUID $signature-02"

part=$images/boot-part
rm -rf "$part"
mkdir -p "$part/overlays" "$part/legal"
for file in bootcode.bin start.elf fixup.dat start4.elf fixup4.dat; do
	cp "$images/rpi-firmware/$file" "$part/$file"
done
cp "$images/Image" "$part/Image"
for dtb in bcm2710-rpi-3-b bcm2710-rpi-3-b-plus bcm2710-rpi-zero-2-w \
	bcm2711-rpi-4-b bcm2712-rpi-5-b bcm2712d0-rpi-5-b bcm2712-d-rpi-5-b; do
	cp "$images/$dtb.dtb" "$part/$dtb.dtb"
done
# vc4-kms-dpi-generic, audremap and neptron-dpi-pins are the overlays of
# the GPIO boards: the include of a board names them.
for overlay in vc4-kms-v3d vc4-kms-v3d-pi4 vc4-kms-v3d-pi5 vc4-kms-dpi-generic audremap; do
	cp "$images/$overlay.dtbo" "$part/overlays/$overlay.dtbo"
done
"$HOST_DIR/bin/dtc" -@ -q -I dts -O dtb -o "$part/overlays/neptron-dpi-pins.dtbo" \
	"$board/overlays/neptron-dpi-pins-overlay.dts"
variant=release
[ "$dev" = yes ] && variant=dev
"$board/config-txt.sh" "$board/config.txt" "$variant" > "$part/config.txt"
"$board/check-config-txt.sh" "$part/config.txt" "$variant" || exit 1
# The video output that config.txt includes in each model section.
# NEPTRON writes it from [video] in neptron.toml. Empty: the outputs of
# the overlay line of each model, never a GPIO board.
: > "$part/neptron-output.txt"
if [ "$dev" = yes ]; then
	cp "$images/disable-bt.dtbo" "$part/overlays/disable-bt.dtbo"
fi
"$board/check-device-trees.sh" "$part" "$HOST_DIR/bin" || exit 1
# The merged trees of each board form stay in the images directory for
# the boot checks of the board on the bench.
"$board/check-board-forms.sh" "$part" "$HOST_DIR/bin" "$images" "$images/merged-trees" || exit 1
"$board/cmdline.sh" "$board/cmdline.txt" "$signature" "$variant" > "$part/cmdline.txt"

cp "$board/neptron.toml" "$part/neptron.toml"
# The post-build step put the notes and the Rust crate notices in the
# target folder; the boot partition gets the same files.
cp "$TARGET_DIR/usr/share/licenses/LICENCES.txt" "$part/LICENCES.txt"
legal=$BASE_DIR/legal-info
cp "$legal/manifest.csv" "$legal/README" "$part/legal/"
cp -r "$legal/licenses" "$part/legal/licenses"
cp -r "$TARGET_DIR/usr/share/licenses/neptron-rust" "$part/legal/neptron-rust"
# The firmware licence asks that its notice and disclaimer come with the
# files; it is also in legal/licenses, under the package version.
broadcom=$(ls "$BUILD_DIR"/rpi-firmware-*/boot/LICENCE.broadcom)
cp "$broadcom" "$part/legal/LICENCE.broadcom"

rm -f "$images/state.ext4"
truncate -s 256M "$images/state.ext4"
"$HOST_DIR/sbin/mkfs.ext4" -q -L neptron-state "$images/state.ext4"

sed "s/@SIGNATURE@/0x$signature/" "$board/genimage.cfg" > "$images/genimage.cfg"
support/scripts/genimage.sh -c "$images/genimage.cfg"
