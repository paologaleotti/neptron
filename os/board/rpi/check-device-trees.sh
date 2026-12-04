#!/bin/sh
# Checks the device trees of the boot partition with the display overlay
# of each model, as the firmware applies them. For each model and output
# state it applies the overlay, with its parameter, to each base tree of
# the model, and checks the status of the display nodes in the result:
# HDMI, its DDC bus, the composite encoder (VEC) and v3d. An overlay that
# does not apply (a label that the base tree does not have) is a fault,
# because the firmware then starts Linux with no display.
#
# The pairs of model, overlay and parameter are fixed in this script, at
# the end. They are the lines of config.txt, which the xtask tests of
# os/rpi.rs and .github/check-pi-image.sh pin.
#
# fdtoverlay applies no overlay parameter. This script applies the forms
# of parameter that the image uses, for a parameter with no value (true):
# a fragment list (<0>, "=21!1-3") and a status property on a node of the
# overlay (<&label>, "status"), with the meaning that the Raspberry Pi
# documentation gives them (configuration/reference.adoc,
# "Overlay/fragment parameters" and "Special properties"). Another form
# is a fault. It reads the form from the __overrides__ node of the
# overlay, so a kernel that changes the parameter changes the check too.
#
# Exits with 0 when all hold, else with 1 and one line for each fault.
#
# Usage: check-device-trees.sh BOOT_DIR TOOLS_DIR
#
# BOOT_DIR is the boot partition tree (the .dtb files and overlays/).
# TOOLS_DIR holds dtc, fdtget and fdtoverlay (the host-dtc package).

set -u

if [ $# -ne 2 ]; then
	echo "usage: check-device-trees.sh BOOT_DIR TOOLS_DIR" >&2
	exit 1
fi
part=$1
tools=$2
if [ ! -d "$part" ]; then
	echo "check-device-trees: the boot partition tree $part does not exist" >&2
	exit 1
fi
for tool in dtc fdtget fdtoverlay; do
	if [ ! -x "$tools/$tool" ]; then
		echo "check-device-trees: $tools/$tool is missing or not executable; it comes from the host-dtc package" >&2
		exit 1
	fi
done
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
status=0

fault() {
	echo "check-device-trees: $*" >&2
	status=1
}

# Prints the entries of the override $2 of the overlay $1, one per line:
# "<phandle> <text>", with the phandle in decimal.
overrides() {
	"$tools/fdtget" -t bx "$1" /__overrides__ "$2" 2>/dev/null | tr ' ' '\n' | awk '
		function hex(s,   i, v) {
			v = 0
			for (i = 1; i <= length(s); i++)
				v = v * 16 + index("0123456789abcdef", tolower(substr(s, i, 1))) - 1
			return v
		}
		BEGIN { n = 0; ph = 0; text = "" }
		NF == 0 { next }
		{
			b = hex($1)
			if (n < 4) { ph = ph * 256 + b; n++; next }
			if (b == 0) { print ph, text; n = 0; ph = 0; text = ""; next }
			text = text sprintf("%c", b)
		}'
}

# Writes to $3 the overlay $1 with its parameter $2 set to true.
apply_parameter() {
	ovl=$1
	param=$2
	out=$3
	entries=$(overrides "$ovl" "$param")
	if [ -z "$entries" ]; then
		fault "$(basename "$ovl") has no parameter $param"
		return 1
	fi
	"$tools/dtc" -q -I dtb -O dts "$ovl" > "$work/ovl.dts" || return 1
	ops=""
	nodes=""
	while read -r phandle text; do
		if [ "$phandle" -eq 0 ]; then
			ops="$ops $text"
		elif [ "$text" = status ]; then
			nodes="$nodes $phandle"
		else
			fault "$(basename "$ovl") $param: the form <&node>, \"$text\" is not supported"
			return 1
		fi
	done <<EOF
$entries
EOF
	# A fragment list: "=N" and "+N" turn fragment N on, "!N" and "-N"
	# turn it off, for a true value. A fragment is on when its child is
	# __overlay__ and off when it is __dormant__. The same rename applies
	# under __local_fixups__, which mirrors the node names.
	awk -v ops="$ops" -v nodes="$nodes" '
		BEGIN {
			gsub(/[=+]/, " on:", ops); gsub(/[!-]/, " off:", ops)
			n = split(ops, list, " ")
			for (i = 1; i <= n; i++) {
				split(list[i], kv, ":")
				if (kv[2] != "") want[kv[2]] = kv[1]
			}
			m = split(nodes, ph, " ")
			for (i = 1; i <= m; i++) okay[sprintf("0x%02x", ph[i])] = 1
		}
		/^[ \t]*fragment@[0123456789]+ \{/ {
			frag = $1; sub(/fragment@/, "", frag)
		}
		{
			if (frag in want) {
				if (want[frag] == "on") sub(/__dormant__ \{/, "__overlay__ {")
				else sub(/__overlay__ \{/, "__dormant__ {")
			}
			lines[++count] = $0
			if ($0 ~ /phandle = </) {
				p = $0; sub(/.*phandle = </, "", p); sub(/>.*/, "", p)
				if (p in okay) mark[count] = 1
			}
		}
		END {
			# The status line of a node marked by its phandle: the nearest
			# status line above or below in the same node. Each scan stops
			# at the start or the end of a node, so a child keeps its own
			# status.
			for (i = 1; i <= count; i++) {
				if (!(i in mark)) continue
				for (j = i; j > 0 && lines[j] !~ /\{$/; j--)
					if (lines[j] ~ /status = /) sub(/status = "[abcdefghijklmnopqrstuvwxyz]*"/, "status = \"okay\"", lines[j])
				for (j = i; j <= count && lines[j] !~ /(\{|\};)$/; j++)
					if (lines[j] ~ /status = /) sub(/status = "[abcdefghijklmnopqrstuvwxyz]*"/, "status = \"okay\"", lines[j])
			}
			for (i = 1; i <= count; i++) print lines[i]
		}' "$work/ovl.dts" > "$work/param.dts"
	"$tools/dtc" -q -I dts -O dtb -o "$out" "$work/param.dts"
}

# Checks the status of the node with label $3 in the tree $2: $4 is okay
# or disabled. A node with no status property is okay; any other error of
# fdtget is a fault.
expect() {
	name=$1
	tree=$2
	label=$3
	want=$4
	path=$("$tools/fdtget" -t s "$tree" /__symbols__ "$label" 2>/dev/null) || {
		fault "$name: the tree has no node $label"
		return
	}
	if ! got=$("$tools/fdtget" -t s "$tree" "$path" status 2> "$work/fdtget.err"); then
		if grep -q FDT_ERR_NOTFOUND "$work/fdtget.err"; then
			got=okay
		else
			fault "$name: cannot read the status of $label: $(cat "$work/fdtget.err")"
			return
		fi
	fi
	[ "$got" = okay ] || [ "$got" = disabled ] || got=disabled
	[ "$got" = "$want" ] || fault "$name: $label is $got, not $want"
}

# Applies the overlay $3 (with the parameter $4, or none for "-") to the
# base tree $2 and checks the labels of the list $5 ("label=state ...").
check() {
	name=$1
	base=$part/$2.dtb
	ovl=$part/overlays/$3.dtbo
	param=$4
	list=$5
	[ -f "$base" ] || { fault "$name: no $2.dtb"; return; }
	[ -f "$ovl" ] || { fault "$name: no overlays/$3.dtbo"; return; }
	if [ "$param" != - ]; then
		apply_parameter "$ovl" "$param" "$work/ovl.dtbo" || { fault "$name: $3,$param does not compile"; return; }
		ovl=$work/ovl.dtbo
	fi
	if ! "$tools/fdtoverlay" -i "$base" -o "$work/merged.dtb" "$ovl" 2> "$work/err"; then
		fault "$name: $3 does not apply to $2: $(cat "$work/err")"
		return
	fi
	for item in $list; do
		expect "$name" "$work/merged.dtb" "${item%=*}" "${item#*=}"
	done
	shown=$3
	[ "$param" = - ] || shown="$3,$param"
	echo "check-device-trees: $name: $2 + $shown: checked"
}

PI3="hdmi=okay vec=okay v3d=okay"
for tree in bcm2710-rpi-3-b bcm2710-rpi-3-b-plus bcm2710-rpi-zero-2-w; do
	check "Pi 3 class" "$tree" vc4-kms-v3d composite "$PI3"
done
check "Pi 4, HDMI" bcm2711-rpi-4-b vc4-kms-v3d-pi4 - \
	"hdmi0=okay hdmi1=okay ddc0=okay ddc1=okay vec=disabled v3d=okay"
check "Pi 4, composite" bcm2711-rpi-4-b vc4-kms-v3d-pi4 composite \
	"hdmi0=disabled hdmi1=disabled ddc0=disabled ddc1=disabled vec=okay pixelvalve3=okay v3d=okay"
for tree in bcm2712-rpi-5-b bcm2712d0-rpi-5-b bcm2712-d-rpi-5-b; do
	check "Pi 5" "$tree" vc4-kms-v3d-pi5 composite \
		"hdmi0=okay hdmi1=okay ddc0=okay ddc1=okay vec=okay v3d=okay"
done
exit $status
