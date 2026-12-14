#!/bin/sh
# Checks each board form of the video output include on the device trees
# of the boot partition, as the firmware applies it. The include fixtures
# of the frontend (apps/neptron/tests/fixtures/include) are the text that
# it writes. For each fixture that names vc4-kms-dpi-generic, each base
# tree and each order (release and development), it applies the
# directive lines of config.txt (config-txt.sh) with the include in place
# of its include line, with dtmerge: one overlay with the dtparam lines
# after it at a time, as the firmware does. Then it checks the merged
# tree:
#
# - the dpi node is on, with the pin group of the include, and that group
#   holds no GPIO 0 or 1 (the bus of the HAT EEPROM);
# - the bus format is the one of the include and of its pin group;
# - the panel has the timing of the include, negative syncs and no
#   interlaced flag;
# - the composite encoder is off, and pixel valve 0 is on on a Pi 4;
# - audremap moves the sound to GPIO 18 and 19 on a Pi 3 and 4;
# - the root compatible is the fixture of the frontend
#   (tests/fixtures/compatible).
#
# A Pi 5 tree has no audio_pins, so audremap does not apply there and the
# firmware skips the line; the check does the same, for that overlay on
# a Pi 5 only. Any other overlay that does not apply is a fault. Each
# merged tree is kept as MERGED_DIR/<tree>/<fixture>-<order>.dtb. No
# board form in the fixtures is a fault.
#
# Exits with 0 when all hold, else with 1 and one line for each fault.
#
# Usage: check-board-forms.sh BOOT_DIR TOOLS_DIR IMAGES_DIR MERGED_DIR [FIXTURES_DIR]
#
# BOOT_DIR is the boot partition tree (the .dtb files and overlays/).
# TOOLS_DIR holds fdtget (the host-dtc package) and dtmerge (the
# host-dtmerge package).
# IMAGES_DIR holds the overlays of the kernel build; the development order
# takes disable-bt.dtbo from there when the boot partition does not have
# it.
# MERGED_DIR receives the merged trees; it is made anew.
# FIXTURES_DIR is apps/neptron/tests/fixtures of this checkout by default.

# Not -e: a failed fdtget is a fault of the case, and the check goes on.
set -u

if [ $# -lt 4 ] || [ $# -gt 5 ]; then
	echo "usage: check-board-forms.sh BOOT_DIR TOOLS_DIR IMAGES_DIR MERGED_DIR [FIXTURES_DIR]" >&2
	exit 1
fi
part=$1
tools=$2
images=$3
merged=$4
board=$(cd "$(dirname "$0")" && pwd)
fixtures=${5:-$board/../../../apps/neptron/tests/fixtures}
if [ ! -d "$part" ]; then
	echo "check-board-forms: the boot partition tree $part does not exist" >&2
	exit 1
fi
for tool in fdtget dtmerge; do
	if [ ! -x "$tools/$tool" ]; then
		echo "check-board-forms: $tools/$tool is missing or not executable" >&2
		exit 1
	fi
done
for dir in "$fixtures/include" "$fixtures/compatible"; do
	if [ ! -d "$dir" ]; then
		echo "check-board-forms: the fixture folder $dir does not exist" >&2
		exit 1
	fi
done
# The script has no set -e, so a failed mktemp must stop it here: with an
# empty $work every later path would be at the root.
work=$(mktemp -d) || exit 1
[ -n "$work" ] && [ -d "$work" ] || {
	echo "check-board-forms: no temporary folder" >&2
	exit 1
}
trap 'rm -rf "$work"' EXIT
status=0

fault() {
	echo "check-board-forms: $*" >&2
	status=1
}

# Checks the status of the node with label $3 in the tree $2: $4 is okay
# or disabled. A node with no status property is okay; any other error of
# fdtget is a fault.
expect() {
	e_path=$("$tools/fdtget" -t s "$2" /__symbols__ "$3" 2>/dev/null) || {
		fault "$1: the tree has no node $3"
		return
	}
	if ! e_got=$("$tools/fdtget" -t s "$2" "$e_path" status 2> "$work/fdtget.err"); then
		if grep -q FDT_ERR_NOTFOUND "$work/fdtget.err"; then
			e_got=okay
		else
			fault "$1: cannot read the status of $3: $(cat "$work/fdtget.err")"
			return
		fi
	fi
	# "ok" is a valid spelling of okay (of_device_is_available); any other
	# value is off.
	case $e_got in
	okay | ok) e_got=okay ;;
	*) e_got=disabled ;;
	esac
	[ "$e_got" = "$4" ] || fault "$1: $3 is $e_got, not $4"
}

# Prints the directive lines of config.txt in the order $1 (release or
# dev) for the model section $2: the common part, then the section, with
# the include line replaced by the directive lines of the file $3.
directives() {
	"$board/config-txt.sh" "$board/config.txt" "$1" > "$work/config.txt" || return 1
	tr -d '\r' < "$work/config.txt" |
		awk -v s="[$2]" -v inc="$3" '
			/^[ \t]*(#|$)/ { next }
			/^\[/ { common = 0; inside = ($0 == s); next }
			BEGIN { common = 1 }
			!(common || inside) { next }
			$0 == "include neptron-output.txt" {
				while ((getline line < inc) > 0) {
					sub(/\r$/, "", line)
					if (line !~ /^[ \t]*(#|$)/) print line
				}
				close(inc)
				next
			}
			{ print }'
}

# The overlay file of the name $1: the boot partition, or for disable-bt
# the kernel build output.
overlay_file() {
	if [ -f "$part/overlays/$1.dtbo" ]; then
		echo "$part/overlays/$1.dtbo"
	elif [ "$1" = disable-bt ] && [ -f "$images/disable-bt.dtbo" ]; then
		echo "$images/disable-bt.dtbo"
	else
		return 1
	fi
}

# Applies the overlay $1 ("-" for the base tree) with the parameters $2 to
# the tree in $work/tree.dtb, as one dtoverlay line and the dtparam lines
# after it. Nothing to do for the base tree with no parameter.
merge_step() {
	[ "$1" = - ] && [ -z "$2" ] && return 0
	file=-
	if [ "$1" != - ]; then
		file=$(overlay_file "$1") || {
			echo "no overlays/$1.dtbo"
			return 1
		}
	fi
	# The parameters hold no space: each is one word of the list.
	# shellcheck disable=SC2086
	"$tools/dtmerge" "$work/tree.dtb" "$work/next.dtb" "$file" $2 > "$work/dtmerge.out" 2>&1 || {
		# The firmware skips an overlay that does not apply and goes on.
		# audremap moves the PWM of a Pi 3 and 4, and a Pi 5 has no
		# audio_pins for it: the include has one line for every model, so
		# on a Pi 5 the line is skipped. Any other failure is a fault.
		if [ "$1" = audremap ] && [ "$skip_audremap" = yes ] &&
			grep -q "can't find symbol 'audio_pins'" "$work/dtmerge.out"; then
			return 0
		fi
		echo "$1 $2: $(tr '\n' ' ' < "$work/dtmerge.out")"
		return 1
	}
	mv "$work/next.dtb" "$work/tree.dtb"
}

# Applies the directive lines on stdin to the base tree $1 into
# $work/tree.dtb, as the firmware does: a dtparam line sets a parameter of
# the last overlay, or of the base tree before any overlay and after
# "dtoverlay=" with no name. Other lines are not device tree lines.
merge_lines() {
	cp "$1" "$work/tree.dtb"
	current=-
	params=
	while IFS= read -r line; do
		case $line in
		dtoverlay=*)
			merge_step "$current" "$params" || return 1
			value=${line#dtoverlay=}
			current=${value%%,*}
			[ -n "$current" ] || current=-
			params=
			[ "$value" = "${value#*,}" ] || params=$(echo "${value#*,}" | tr ',' ' ')
			;;
		dtparam=*)
			params="$params $(echo "${line#dtparam=}" | tr ',' ' ')"
			;;
		esac
	done
	merge_step "$current" "$params"
}

# The value of the dtparam $2 in the include $1, or nothing.
include_value() {
	sed -n "s/^dtparam=$2=\\(.*\\)\$/\\1/p" "$1" | tail -n 1
}

# The path of the label $2 in the tree $1, or nothing.
label_path() {
	"$tools/fdtget" -t s "$1" /__symbols__ "$2" 2>/dev/null
}

# Checks the merged tree $1 of the base tree $2 with the include $3.
# $4 names the case in each fault line.
check_board_tree() {
	b_tree=$1
	b_name=$4
	b_dpi=$(label_path "$b_tree" dpi)
	[ -n "$b_dpi" ] || { fault "$b_name: no dpi node"; return; }
	b_got=$("$tools/fdtget" -t s "$b_tree" "$b_dpi" status 2>/dev/null)
	[ "$b_got" = okay ] || fault "$b_name: the dpi node is '$b_got', not okay"

	case $2 in
	*bcm2712*) b_dpi_compatible=raspberrypi,rp1dpi ;;
	*) b_dpi_compatible=brcm,bcm2835-dpi ;;
	esac
	b_got=$("$tools/fdtget" -t s "$b_tree" "$b_dpi" compatible 2>/dev/null)
	[ "$b_got" = "$b_dpi_compatible" ] ||
		fault "$b_name: the dpi node is '$b_got', not $b_dpi_compatible"
	# One pin state: a second one lets the kernel select other pins than
	# the group checked here.
	b_got=$("$tools/fdtget" -t s "$b_tree" "$b_dpi" pinctrl-names 2>/dev/null)
	[ "$b_got" = default ] || fault "$b_name: pinctrl-names of the dpi node is '$b_got', not default"
	for b_prop in $("$tools/fdtget" -p "$b_tree" "$b_dpi" 2>/dev/null); do
		case ${b_prop#pinctrl-} in
		"$b_prop" | names | 0 | "" | *[!0123456789]*) ;;
		*) fault "$b_name: the dpi node has $b_prop, a second pin state" ;;
		esac
	done

	if grep -qx 'dtparam=rgb666-padhi' "$3"; then
		b_format=1015
	else
		b_format=$(include_value "$3" bus-format | sed 's/^0x//')
	fi
	# The pins of the bus format of each board, as the frontend has them.
	case $b_format in
	1009) b_board_pins="2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21" ;;
	1015) b_board_pins="2 3 4 5 6 7 8 9 12 13 14 15 16 17 20 21 22 23 24 25" ;;
	*)
		fault "$b_name: the bus format '$b_format' of the include is not one of a board"
		return
		;;
	esac
	b_pins=$(sed -n 's/^dtoverlay=neptron-dpi-pins,\(.*\)$/\1/p' "$3")
	case $b_pins in
	rgb666-gpio2) b_group=dpi_18bit_gpio2 ;;
	rgb666-padhi-gpio2) b_group=dpi_18bit_cpadhi_gpio2 ;;
	rgb565-gpio2) b_group=dpi_16bit_gpio2 ;;
	rgb565-padhi-gpio2) b_group=dpi_16bit_cpadhi_gpio2 ;;
	*) fault "$b_name: the include sets no pin group of neptron-dpi-pins"; return ;;
	esac
	b_gpath=$(label_path "$b_tree" "$b_group")
	[ -n "$b_gpath" ] || { fault "$b_name: no pin group $b_group"; return; }
	b_want=$("$tools/fdtget" -t u "$b_tree" "$b_gpath" phandle 2>/dev/null)
	b_got=$("$tools/fdtget" -t u "$b_tree" "$b_dpi" pinctrl-0 2>/dev/null)
	[ -n "$b_want" ] && [ "$b_got" = "$b_want" ] ||
		fault "$b_name: pinctrl-0 of the dpi node is '$b_got', not the phandle $b_want of $b_group"
	# The form of the DPI groups of the kernel: no child node, and no other
	# mux or pull property than these.
	b_child=$("$tools/fdtget" -l "$b_tree" "$b_gpath" 2>/dev/null | head -n 1)
	[ -z "$b_child" ] || fault "$b_name: $b_group has the child node $b_child"
	case $2 in
	*bcm2712*) b_form="pins function bias-disable phandle linux,phandle" ;;
	*) b_form="brcm,pins brcm,function phandle linux,phandle" ;;
	esac
	for b_prop in $("$tools/fdtget" -p "$b_tree" "$b_gpath" 2>/dev/null); do
		case " $b_form " in
		*" $b_prop "*) ;;
		*) fault "$b_name: $b_group has the property $b_prop" ;;
		esac
	done
	# The pin numbers of the group: brcm,pins on a Pi 3 and 4, pins
	# ("gpioN") on a Pi 5.
	case $2 in
	*bcm2712*)
		b_numbers=$("$tools/fdtget" -t s "$b_tree" "$b_gpath" pins 2>/dev/null | sed 's/gpio//g')
		;;
	*) b_numbers=$("$tools/fdtget" -t u "$b_tree" "$b_gpath" brcm,pins 2>/dev/null) ;;
	esac
	[ -n "$b_numbers" ] || fault "$b_name: $b_group has no pins"
	for b_pin in $b_numbers; do
		case $b_pin in
		0 | 1) fault "$b_name: $b_group drives GPIO $b_pin" ;;
		esac
	done
	# shellcheck disable=SC2086 # one line for each pin number
	b_sorted=$(printf '%s\n' $b_numbers | sort -n | tr '\n' ' ' | sed 's/ $//')
	[ "$b_sorted" = "$b_board_pins" ] ||
		fault "$b_name: the pins of $b_group are '$b_sorted', not '$b_board_pins' of the bus format $b_format"
	# The DPI function: ALT2 (6) in one cell or one per pin on a Pi 3 and
	# 4, "dpi" on a Pi 5.
	case $2 in
	*bcm2712*)
		b_got=$("$tools/fdtget" -t s "$b_tree" "$b_gpath" function 2>/dev/null)
		[ "$b_got" = dpi ] || fault "$b_name: the function of $b_group is '$b_got', not dpi"
		;;
	*)
		b_got=$("$tools/fdtget" -t u "$b_tree" "$b_gpath" brcm,function 2>/dev/null)
		b_cells=$(echo "$b_got" | wc -w | tr -d ' ')
		b_count=$(echo "$b_numbers" | wc -w | tr -d ' ')
		b_ok=yes
		[ "$b_cells" -eq 1 ] || [ "$b_cells" -eq "$b_count" ] || b_ok=no
		for b_cell in $b_got; do
			[ "$b_cell" = 6 ] || b_ok=no
		done
		[ -n "$b_got" ] && [ "$b_ok" = yes ] ||
			fault "$b_name: the function of $b_group is '$b_got', not 6 (ALT2) in one cell or one per pin"
		;;
	esac

	# vc4-kms-dpi.dtsi adds the panel at the root, with no label in
	# __symbols__.
	b_panel=/panel
	b_got=$("$tools/fdtget" -t s "$b_tree" "$b_panel" compatible 2>/dev/null)
	[ "$b_got" = panel-dpi ] || fault "$b_name: the panel is '$b_got', not panel-dpi"
	b_want=$("$tools/fdtget" -t u "$b_tree" "$b_panel/port/endpoint" phandle 2>/dev/null)
	b_got=$("$tools/fdtget" -t u "$b_tree" "$b_dpi/port/endpoint" remote-endpoint 2>/dev/null)
	[ -n "$b_want" ] && [ "$b_got" = "$b_want" ] ||
		fault "$b_name: the endpoint of the dpi node leads to '$b_got', not the endpoint $b_want of the panel"
	b_got=$("$tools/fdtget" -t x "$b_tree" "$b_panel" bus-format 2>/dev/null)
	[ "$b_got" = "$b_format" ] ||
		fault "$b_name: the bus format is '$b_got', not '$b_format'"
	# The padhi format puts the colour on the high pins of each byte; a
	# group of the other kind drives the wrong pins. No board uses a 16-bit
	# format.
	case $b_format:$b_group in
	1015:dpi_18bit_cpadhi_gpio2 | 1009:dpi_18bit_gpio2) ;;
	*) fault "$b_name: the bus format $b_format does not match the pin group $b_group" ;;
	esac
	# The panel timing of the monitor answer, as the frontend has it:
	# clock-frequency, hactive, hfront-porch, hsync-len, hback-porch,
	# vactive, vfront-porch, vsync-len and vback-porch.
	b_monitor=$(sed -n 's/^# output = ".*", monitor = "\(.*\)"$/\1/p' "$3")
	case $b_monitor in
	15khz | 15-31khz) b_cells="6400000 320 12 28 47 240 3 3 16" ;;
	31khz) b_cells="19200000 480 12 48 70 480 10 3 32" ;;
	*)
		fault "$b_name: the include names the monitor '$b_monitor', which has no panel timing"
		b_cells=
		;;
	esac
	b_timing=$b_panel/panel-timing
	b_rest="$b_cells "
	for b_pair in clock-frequency:clock-frequency hactive:hactive hfp:hfront-porch \
		hsync:hsync-len hbp:hback-porch vactive:vactive vfp:vfront-porch \
		vsync:vsync-len vbp:vback-porch; do
		b_want=$(include_value "$3" "${b_pair%%:*}")
		b_got=$("$tools/fdtget" -t u "$b_tree" "$b_timing" "${b_pair#*:}" 2>/dev/null)
		[ -n "$b_want" ] && [ "$b_got" = "$b_want" ] ||
			fault "$b_name: ${b_pair#*:} is '$b_got', not '$b_want' of the include"
		if [ -n "$b_cells" ]; then
			b_cell=${b_rest%% *}
			b_rest=${b_rest#* }
			[ "$b_got" = "$b_cell" ] ||
				fault "$b_name: ${b_pair#*:} is '$b_got', not '$b_cell' of the $b_monitor panel timing"
		fi
	done
	for b_sync in hsync-active vsync-active; do
		b_got=$("$tools/fdtget" -t u "$b_tree" "$b_timing" "$b_sync" 2>/dev/null)
		[ "$b_got" = 0 ] || fault "$b_name: $b_sync is '$b_got', not 0 (a negative sync)"
	done
	if "$tools/fdtget" "$b_tree" "$b_timing" interlaced > /dev/null 2>&1; then
		fault "$b_name: the panel timing has an interlaced flag"
	fi

	expect "$b_name" "$b_tree" vec disabled
	if grep -qx 'dtoverlay=audremap,pins_18_19' "$3"; then
		case $2 in
		*bcm2712*) ;;
		*)
			b_apath=$(label_path "$b_tree" audio_pins)
			b_got=$("$tools/fdtget" -t u "$b_tree" "$b_apath" brcm,pins 2>/dev/null)
			[ "$b_got" = "18 19" ] || fault "$b_name: the audio pins are '$b_got', not 18 19"
			;;
		esac
	fi

	case $2 in
	bcm2711*) expect "$b_name" "$b_tree" pixelvalve0 okay ;;
	esac

	b_want=$(tr '\0' ' ' < "$fixtures/compatible/$(basename "$2" .dtb)" | sed 's/ $//')
	b_got=$("$tools/fdtget" -t s "$b_tree" / compatible 2>/dev/null)
	[ "$b_got" = "$b_want" ] || fault "$b_name: the root compatible is '$b_got', not '$b_want'"
}

rm -rf "$merged"
mkdir -p "$merged"
forms=0
for m_include in "$fixtures"/include/*.txt; do
	[ -f "$m_include" ] || continue
	# Only a board form has a dpi overlay; another form is not checked
	# here.
	grep -q '^dtoverlay=vc4-kms-dpi-generic' "$m_include" || continue
	forms=$((forms + 1))
	m_form=$(basename "$m_include" .txt)
	for m_pair in pi3:bcm2710-rpi-3-b pi3:bcm2710-rpi-3-b-plus pi4:bcm2711-rpi-4-b \
		pi5:bcm2712-rpi-5-b pi5:bcm2712d0-rpi-5-b pi5:bcm2712-d-rpi-5-b; do
		m_section=${m_pair%%:*}
		m_tree=${m_pair#*:}
		case $m_tree in
		bcm2712*) skip_audremap=yes ;;
		*) skip_audremap=no ;;
		esac
		for m_order in release dev; do
			m_name="$m_tree $m_form, $m_order order"
			[ -f "$part/$m_tree.dtb" ] || { fault "$m_name: no $m_tree.dtb"; continue; }
			directives "$m_order" "$m_section" "$m_include" > "$work/lines" || {
				fault "$m_name: no config.txt of the $m_order order"
				continue
			}
			if ! m_err=$(merge_lines "$part/$m_tree.dtb" < "$work/lines"); then
				fault "$m_name: the lines do not apply: $m_err"
				continue
			fi
			mkdir -p "$merged/$m_tree"
			cp "$work/tree.dtb" "$merged/$m_tree/$m_form-$m_order.dtb"
			check_board_tree "$merged/$m_tree/$m_form-$m_order.dtb" "$m_tree.dtb" "$m_include" "$m_name"
		done
	done
	echo "check-board-forms: $m_form: checked on each tree in both orders"
done
[ "$forms" -gt 0 ] || fault "no board form in $fixtures/include"
exit $status
