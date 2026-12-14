#!/bin/sh
# Checks the config.txt of a boot partition of a build variant:
#
# - the first directive line is "dtoverlay=" with no value, so the
#   firmware loads no overlay from a HAT EEPROM;
# - in [pi3], [pi4] and [pi5], the last directive line is
#   "include neptron-output.txt", and the directive line before it starts
#   with dtoverlay=vc4-kms-v3d. A dtparam of the include then sets a
#   parameter of that overlay, and no later line of the section undoes
#   the include;
# - the directive lines are those of the variant, in their order: the
#   development variant has enable_uart=1 in the common part and
#   dtoverlay=disable-bt before the vc4-kms-v3d line of [pi3], [pi02] and
#   [pi4]; the release variant has neither.
#
# Comment lines and blank lines do not count. A carriage return at the end
# of a line is ignored. Exits with 0 when all hold, else with 1 and one
# line for each fault.
#
# Usage: check-config-txt.sh CONFIG_TXT release|dev

set -eu

if [ $# -ne 2 ]; then
	echo "usage: check-config-txt.sh CONFIG_TXT release|dev" >&2
	exit 1
fi
config=$1
variant=$2
fail() {
	echo "check-config-txt: $*" >&2
	status=1
}
status=0
[ -f "$config" ] || {
	echo "check-config-txt: no file at $config" >&2
	exit 1
}

case $variant in
release)
	uart=
	bt=
	;;
dev)
	uart=enable_uart=1
	bt=dtoverlay=disable-bt
	;;
*)
	echo "check-config-txt: the variant is release or dev, not '$variant'" >&2
	exit 1
	;;
esac

lines=$(tr -d '\r' < "$config" | awk '/^[ \t]*(#|$)/ { next } { print }')

for section in pi3 pi4 pi5; do
	body=$(echo "$lines" | awk -v s="[$section]" '
		/^\[/ { inside = ($0 == s); next }
		inside { print }')
	last=$(echo "$body" | tail -n 1)
	before=$(echo "$body" | tail -n 2 | head -n 1)
	[ "$last" = "include neptron-output.txt" ] ||
		fail "the last line of [$section] is \"$last\", not \"include neptron-output.txt\""
	case $before in
	dtoverlay=vc4-kms-v3d*) ;;
	*) fail "the line before the include of [$section] is \"$before\", not the vc4-kms-v3d line" ;;
	esac
done

first=$(echo "$lines" | head -n 1)
[ "$first" = "dtoverlay=" ] ||
	fail "the first directive line is \"$first\", not \"dtoverlay=\"; the firmware would load the overlay of a HAT EEPROM"

want=$(
	for line in dtoverlay= arm_64bit=1 kernel=Image disable_splash=1 disable_fw_kms_setup=1 $uart \
		'[pi3]' core_freq_fixed=1 dtparam=audio=on $bt dtoverlay=vc4-kms-v3d,composite \
		'include neptron-output.txt' \
		'[pi02]' core_freq_fixed=1 $bt dtoverlay=vc4-kms-v3d,composite enable_tvout=1 \
		'[pi4]' dtparam=audio=on $bt dtoverlay=vc4-kms-v3d-pi4 'include neptron-output.txt' \
		'[pi5]' dtoverlay=vc4-kms-v3d-pi5,composite 'include neptron-output.txt' \
		'[all]'; do
		echo "$line"
	done
)
if [ "$lines" != "$want" ]; then
	fail "the directive lines are not those of the $variant variant in their order"
	got=$(mktemp) || exit 1
	trap 'rm -f "$got"' EXIT
	echo "$lines" > "$got"
	# diff exits with 1 when the lines differ, which they do here; under
	# set -e that would stop the script before its own exit status.
	echo "$want" | diff - "$got" >&2 || true
fi

[ "$status" -eq 0 ] && echo "check-config-txt: $config is the config.txt of the $variant variant"
exit $status
