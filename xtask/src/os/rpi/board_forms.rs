//! Behaviour of `check-board-forms.sh` with fake `dtmerge` and `fdtget`.
//! The fake `dtmerge` logs each group it applies and copies the tree; a
//! tree file holds only the name of its base tree, and the fake `fdtget`
//! answers from a table of facts for that tree. So the tests need no
//! device tree tools on the host.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Output;

use super::{TempDir, os_dir, stderr};

const TREES: [&str; 6] = [
    "bcm2710-rpi-3-b",
    "bcm2710-rpi-3-b-plus",
    "bcm2711-rpi-4-b",
    "bcm2712-rpi-5-b",
    "bcm2712d0-rpi-5-b",
    "bcm2712-d-rpi-5-b",
];

/// The include of an RGB-Pi at 15 kHz on a Pi 4, development variant: the
/// padhi format, its pin group and audremap.
const RGB_PI: &str = "# output = \"rgb-pi\", monitor = \"15khz\"\n\
    dtparam=composite=off\ncore_freq_fixed=1\nenable_uart=0\n\
    dtoverlay=vc4-kms-dpi-generic\ndtparam=rgb666-padhi\n\
    dtparam=clock-frequency=6400000\ndtparam=hactive=320\ndtparam=hfp=12\n\
    dtparam=hsync=28\ndtparam=hbp=47\ndtparam=vactive=240\ndtparam=vfp=3\n\
    dtparam=vsync=3\ndtparam=vbp=16\ndtparam=hsync-invert\ndtparam=vsync-invert\n\
    dtoverlay=neptron-dpi-pins,rgb666-padhi-gpio2\ndtoverlay=audremap,pins_18_19\n";

const FAKE_DTMERGE: &str = r#"#!/bin/sh
base=$1
out=$2
overlay=$(basename "$3" .dtbo)
shift 3
tree=$(head -n 1 "$base")
echo "$tree $overlay $*" >> "$FAKE_LOG"
if [ "$overlay" = audremap ]; then
	case $FAKE_AUDREMAP_FAILS:$tree in
	pi5:bcm2712* | all:*)
		echo "DTOVERLAY[error]: can't find symbol 'audio_pins'" >&2
		exit 1
		;;
	esac
fi
cp "$base" "$out"
"#;

const FAKE_FDTGET: &str = r#"#!/bin/sh
mode=value
while [ $# -gt 0 ]; do
	case $1 in
	-t) shift 2 ;;
	-p) mode=properties; shift ;;
	-l) mode=children; shift ;;
	-*) shift ;;
	*) break ;;
	esac
done
tree=$(head -n 1 "$1")
case $mode in
properties)
	awk -v n="$2" '$1 == n && !seen[$2]++ { print $2 }' "$FAKE_FACTS/$tree"
	exit 0
	;;
children)
	awk -v n="$2/" 'index($1, n) == 1 {
		rest = substr($1, length(n) + 1)
		if (rest !~ /\// && !seen[rest]++) print rest
	}' "$FAKE_FACTS/$tree"
	exit 0
	;;
esac
awk -v n="$2" -v p="$3" '
	$1 == n && $2 == p { $1 = ""; $2 = ""; sub(/^ +/, ""); print; found = 1; exit }
	END { exit !found }' "$FAKE_FACTS/$tree" || {
	echo "Error at '$3': FDT_ERR_NOTFOUND" >&2
	exit 1
}
"#;

/// The facts of a merged tree of `tree` with the RGB-Pi form, as the real
/// trees give them.
fn facts(tree: &str) -> String {
    let pi5 = tree.starts_with("bcm2712");
    let pins = |numbers: &str| {
        if pi5 {
            let names: Vec<String> = numbers
                .split_whitespace()
                .map(|n| format!("gpio{n}"))
                .collect();
            format!("pins {}", names.join(" "))
        } else {
            format!("brcm,pins {numbers}")
        }
    };
    let padhi = "2 3 4 5 6 7 8 9 12 13 14 15 16 17 20 21 22 23 24 25";
    let compatible = if pi5 {
        "raspberrypi,5-model-b brcm,bcm2712"
    } else {
        "raspberrypi,4-model-b brcm,bcm2711"
    };
    let (dpi_compatible, function) = if pi5 {
        ("raspberrypi,rp1dpi", "function dpi")
    } else {
        ("brcm,bcm2835-dpi", "brcm,function 6")
    };
    let mut lines = vec![
        "/__symbols__ dpi /soc/dpi".to_owned(),
        format!("/soc/dpi compatible {dpi_compatible}"),
        "/soc/dpi status okay".to_owned(),
        "/soc/dpi pinctrl-names default".to_owned(),
        "/soc/dpi pinctrl-0 11".to_owned(),
        "/soc/dpi/port/endpoint remote-endpoint 20".to_owned(),
        "/panel/port/endpoint phandle 20".to_owned(),
        "/__symbols__ dpi_18bit_gpio2 /soc/gpio/dpi_18bit_gpio2".to_owned(),
        "/soc/gpio/dpi_18bit_gpio2 phandle 10".to_owned(),
        format!(
            "/soc/gpio/dpi_18bit_gpio2 {}",
            pins("2 3 4 5 6 7 8 9 10 11")
        ),
        "/__symbols__ dpi_18bit_cpadhi_gpio2 /soc/gpio/dpi_18bit_cpadhi_gpio2".to_owned(),
        "/soc/gpio/dpi_18bit_cpadhi_gpio2 phandle 11".to_owned(),
        format!("/soc/gpio/dpi_18bit_cpadhi_gpio2 {}", pins(padhi)),
        format!("/soc/gpio/dpi_18bit_cpadhi_gpio2 {function}"),
        "/panel compatible panel-dpi".to_owned(),
        "/panel bus-format 1015".to_owned(),
        "/panel/panel-timing clock-frequency 6400000".to_owned(),
        "/panel/panel-timing hactive 320".to_owned(),
        "/panel/panel-timing hfront-porch 12".to_owned(),
        "/panel/panel-timing hsync-len 28".to_owned(),
        "/panel/panel-timing hback-porch 47".to_owned(),
        "/panel/panel-timing vactive 240".to_owned(),
        "/panel/panel-timing vfront-porch 3".to_owned(),
        "/panel/panel-timing vsync-len 3".to_owned(),
        "/panel/panel-timing vback-porch 16".to_owned(),
        "/panel/panel-timing hsync-active 0".to_owned(),
        "/panel/panel-timing vsync-active 0".to_owned(),
        "/__symbols__ vec /soc/vec".to_owned(),
        "/soc/vec status disabled".to_owned(),
        "/__symbols__ pixelvalve0 /soc/pixelvalve0".to_owned(),
        format!("/ compatible {compatible}"),
    ];
    if pi5 {
        lines.push("/soc/gpio/dpi_18bit_cpadhi_gpio2 bias-disable".to_owned());
    } else {
        lines.push("/__symbols__ audio_pins /soc/gpio/audio_pins".to_owned());
        lines.push("/soc/gpio/audio_pins brcm,pins 18 19".to_owned());
    }
    lines.join("\n") + "\n"
}

/// One run of the check: its boot partition, tools, fixtures and log.
struct Bench {
    dir: TempDir,
}

impl Bench {
    /// A bench with the six trees, the overlays, the fake tools, the
    /// facts of `facts` with `change` applied, and the include files
    /// `includes` (name, text).
    fn new(name: &str, change: impl Fn(&str, String) -> String, includes: &[(&str, &str)]) -> Self {
        let dir = TempDir::create(&format!("forms-{name}"));
        let root = dir.0.clone();
        for sub in [
            "boot/overlays",
            "tools",
            "images",
            "facts",
            "fixtures/include",
            "fixtures/compatible",
        ] {
            std::fs::create_dir_all(root.join(sub)).unwrap();
        }
        for tree in TREES {
            std::fs::write(root.join(format!("boot/{tree}.dtb")), format!("{tree}\n")).unwrap();
            std::fs::write(
                root.join(format!("facts/{tree}")),
                change(tree, facts(tree)),
            )
            .unwrap();
            let compatible = if tree.starts_with("bcm2712") {
                "raspberrypi,5-model-b\0brcm,bcm2712\0"
            } else {
                "raspberrypi,4-model-b\0brcm,bcm2711\0"
            };
            std::fs::write(root.join(format!("fixtures/compatible/{tree}")), compatible).unwrap();
        }
        for overlay in [
            "vc4-kms-v3d",
            "vc4-kms-v3d-pi4",
            "vc4-kms-v3d-pi5",
            "vc4-kms-dpi-generic",
            "audremap",
            "neptron-dpi-pins",
        ] {
            std::fs::write(root.join(format!("boot/overlays/{overlay}.dtbo")), "").unwrap();
        }
        std::fs::write(root.join("images/disable-bt.dtbo"), "").unwrap();
        for (tool, text) in [("dtmerge", FAKE_DTMERGE), ("fdtget", FAKE_FDTGET)] {
            let path = root.join("tools").join(tool);
            std::fs::write(&path, text).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        for (file, text) in includes {
            std::fs::write(root.join("fixtures/include").join(file), text).unwrap();
        }
        Bench { dir }
    }

    /// Runs `script` (the check of the board, or a copy) on the bench.
    fn run_script(&self, script: &Path, audremap_fails: &str) -> Output {
        let root = &self.dir.0;
        std::process::Command::new("sh")
            .arg(script)
            .arg(root.join("boot"))
            .arg(root.join("tools"))
            .arg(root.join("images"))
            .arg(root.join("merged"))
            .arg(root.join("fixtures"))
            .env("FAKE_LOG", root.join("dtmerge.log"))
            .env("FAKE_FACTS", root.join("facts"))
            .env("FAKE_AUDREMAP_FAILS", audremap_fails)
            .output()
            .unwrap()
    }

    fn run(&self, audremap_fails: &str) -> Output {
        self.run_script(
            &os_dir().join("board/rpi/check-board-forms.sh"),
            audremap_fails,
        )
    }

    /// The groups that dtmerge applied to `tree`, in order.
    fn groups(&self, tree: &str) -> Vec<String> {
        std::fs::read_to_string(self.dir.0.join("dtmerge.log"))
            .unwrap()
            .lines()
            .filter_map(|l| l.strip_prefix(&format!("{tree} ")))
            .map(|l| l.trim_end().to_owned())
            .collect()
    }
}

fn unchanged(_: &str, facts: String) -> String {
    facts
}

const BOARD: &[&str] = &[
    "vc4-kms-dpi-generic rgb666-padhi clock-frequency=6400000 hactive=320 hfp=12 hsync=28 \
     hbp=47 vactive=240 vfp=3 vsync=3 vbp=16 hsync-invert vsync-invert",
    "neptron-dpi-pins rgb666-padhi-gpio2",
    "audremap pins_18_19",
];

/// The lines of config.txt and the include reach dtmerge as the firmware
/// applies them: the empty dtoverlay gives the parameters before it to
/// the base tree, disable-bt comes before vc4-kms-v3d in the development
/// order, and each overlay takes the dtparam lines after it. audremap
/// does not apply on a Pi 5 and is skipped there only.
#[test]
fn each_board_form_is_applied_in_the_order_of_the_firmware() {
    let bench = Bench::new("order", unchanged, &[("rgb-pi-15khz-pi4-dev.txt", RGB_PI)]);
    let out = bench.run("pi5");
    assert!(out.status.success(), "{}", stderr(&out));
    let pi4 = [
        &["- audio=on", "vc4-kms-v3d-pi4 composite=off"][..],
        BOARD,
        &["- audio=on", "disable-bt", "vc4-kms-v3d-pi4 composite=off"],
        BOARD,
    ]
    .concat();
    assert_eq!(bench.groups("bcm2711-rpi-4-b"), pi4);
    let pi5 = [
        &["vc4-kms-v3d-pi5 composite composite=off"][..],
        BOARD,
        &["vc4-kms-v3d-pi5 composite composite=off"],
        BOARD,
    ]
    .concat();
    assert_eq!(bench.groups("bcm2712-rpi-5-b"), pi5);
    for tree in TREES {
        for order in ["release", "dev"] {
            let merged = bench
                .dir
                .0
                .join(format!("merged/{tree}/rgb-pi-15khz-pi4-dev-{order}.dtb"));
            assert!(merged.is_file(), "{merged:?} is kept");
        }
    }

    let bench = Bench::new(
        "audremap",
        unchanged,
        &[("rgb-pi-15khz-pi4-dev.txt", RGB_PI)],
    );
    let out = bench.run("all");
    assert!(!out.status.success());
    let err = stderr(&out);
    assert!(
        err.contains("bcm2711-rpi-4-b rgb-pi-15khz-pi4-dev, release order: the lines do not apply: audremap pins_18_19"),
        "{err}"
    );
    assert!(!err.contains("bcm2712"), "a Pi 5 skips audremap: {err}");
}

/// A change of the facts of a tree, by the name of the tree.
type FactsChange = fn(&str, String) -> String;

/// Runs the check with the RGB-Pi form on trees changed by `change`, and
/// asserts that it fails with `fault` on each tree.
fn assert_tree_fault(name: &str, change: FactsChange, fault: &str) {
    assert_fault_on(name, change, fault, &TREES);
}

/// As [`assert_tree_fault`], for the trees `trees` only: the other trees
/// do not have the fault.
fn assert_fault_on(name: &str, change: FactsChange, fault: &str, trees: &[&str]) {
    let bench = Bench::new(name, change, &[("rgb-pi-15khz-pi4-dev.txt", RGB_PI)]);
    let out = bench.run("pi5");
    assert!(!out.status.success(), "{name}");
    let err = stderr(&out);
    for tree in TREES.iter().filter(|t| !trees.contains(t)) {
        assert!(!err.contains(&format!("{tree} ")), "{name} {tree}: {err}");
    }
    for tree in trees {
        assert!(
            err.contains(&format!(
                "{tree} rgb-pi-15khz-pi4-dev, release order: {fault}"
            )),
            "{name} {tree}: {err}"
        );
    }
}

/// A pin group that drives GPIO 1, the ID EEPROM bus, is a fault.
#[test]
fn a_pin_group_on_gpio_1_is_a_fault() {
    assert_tree_fault(
        "gpio1",
        |_, f| {
            f.replace(" 2 3 4 5 6 7 8 9 12", " 1 2 3 4 5 6 7 8 9 12")
                .replace(
                    "gpio2 gpio3 gpio4 gpio5 gpio6 gpio7 gpio8 gpio9 gpio12",
                    "gpio1 gpio2 gpio3 gpio4 gpio5 gpio6 gpio7 gpio8 gpio9 gpio12",
                )
        },
        "dpi_18bit_cpadhi_gpio2 drives GPIO 1",
    );
}

/// A pin group whose pins are not the pins of the bus format is a fault.
#[test]
fn a_pin_group_other_than_the_bus_format_is_a_fault() {
    assert_tree_fault(
        "pins",
        |_, f| {
            f.replace(" 24 25", " 24")
                .replace("gpio24 gpio25", "gpio24")
        },
        "the pins of dpi_18bit_cpadhi_gpio2 are '2 3 4 5 6 7 8 9 12 13 14 15 16 17 20 21 22 23 24', not",
    );
}

/// A bus format other than the one of the include is a fault.
#[test]
fn a_wrong_bus_format_is_a_fault() {
    assert_tree_fault(
        "busformat",
        |_, f| f.replace("/panel bus-format 1015", "/panel bus-format 1009"),
        "the bus format is '1009', not '1015'",
    );
}

/// A panel timing with the interlaced flag is a fault.
#[test]
fn an_interlaced_panel_timing_is_a_fault() {
    assert_tree_fault(
        "interlaced",
        |_, f| f + "/panel/panel-timing interlaced\n",
        "the panel timing has an interlaced flag",
    );
}

/// A dpi node whose pinctrl-0 is not the group of the include is a fault.
#[test]
fn a_dpi_node_on_another_pin_group_is_a_fault() {
    assert_tree_fault(
        "group",
        |_, f| f.replace("/soc/dpi pinctrl-0 11", "/soc/dpi pinctrl-0 10"),
        "pinctrl-0 of the dpi node is '10', not the phandle 11 of dpi_18bit_cpadhi_gpio2",
    );
}

/// pinctrl-names other than the one string default is a fault.
#[test]
fn a_pin_state_name_other_than_default_is_a_fault() {
    assert_tree_fault(
        "names",
        |_, f| f.replace("pinctrl-names default", "pinctrl-names default sleep"),
        "pinctrl-names of the dpi node is 'default sleep', not default",
    );
}

/// A second pin state (pinctrl-1) of the dpi node is a fault.
#[test]
fn a_second_pin_state_is_a_fault() {
    assert_tree_fault(
        "state",
        |_, f| f + "/soc/dpi pinctrl-1 10\n",
        "the dpi node has pinctrl-1, a second pin state",
    );
}

/// A pin group with a child node is a fault.
#[test]
fn a_pin_group_with_a_child_node_is_a_fault() {
    assert_tree_fault(
        "child",
        |_, f| f + "/soc/gpio/dpi_18bit_cpadhi_gpio2/pins phandle 30\n",
        "dpi_18bit_cpadhi_gpio2 has the child node pins",
    );
}

/// A pin group with a property outside the form of the kernel groups is a fault.
#[test]
fn a_pin_group_with_another_property_is_a_fault() {
    assert_tree_fault(
        "pull",
        |_, f| f + "/soc/gpio/dpi_18bit_cpadhi_gpio2 brcm,pull 2\n",
        "dpi_18bit_cpadhi_gpio2 has the property brcm,pull",
    );
}

/// A pin group with a function other than the DPI is a fault.
#[test]
fn a_pin_group_with_another_function_is_a_fault() {
    assert_tree_fault(
        "function",
        |_, f| {
            f.replace("brcm,function 6", "brcm,function 4")
                .replace("function dpi", "function gpio")
        },
        "the function of dpi_18bit_cpadhi_gpio2 is '",
    );
}

/// A dpi endpoint that does not lead to the endpoint of the panel is a fault.
#[test]
fn a_dpi_endpoint_that_does_not_lead_to_the_panel_is_a_fault() {
    assert_tree_fault(
        "endpoint",
        |_, f| f.replace("remote-endpoint 20", "remote-endpoint 21"),
        "the endpoint of the dpi node leads to '21', not the endpoint 20 of the panel",
    );
}

/// A dpi node of another compatible than the DPI of the model is a fault.
#[test]
fn a_dpi_node_of_another_compatible_is_a_fault() {
    assert_tree_fault(
        "dpinode",
        |_, f| {
            f.replace("compatible brcm,bcm2835-dpi", "compatible other")
                .replace("compatible raspberrypi,rp1dpi", "compatible other")
        },
        "the dpi node is 'other', not",
    );
}

/// A dpi node that is not okay is a fault.
#[test]
fn a_disabled_dpi_node_is_a_fault() {
    assert_tree_fault(
        "status",
        |_, f| f.replace("/soc/dpi status okay", "/soc/dpi status disabled"),
        "the dpi node is 'disabled', not okay",
    );
}

/// Sound pins other than GPIO 18 and 19 after audremap on a Pi 3 and 4
/// are a fault.
#[test]
fn audio_pins_other_than_18_and_19_are_a_fault() {
    assert_fault_on(
        "audio",
        |_, f| f.replace("audio_pins brcm,pins 18 19", "audio_pins brcm,pins 40 41"),
        "the audio pins are '40 41', not 18 19",
        &TREES[..3],
    );
}

/// A composite encoder that is on is a fault.
#[test]
fn a_composite_encoder_that_is_on_is_a_fault() {
    assert_tree_fault(
        "vec",
        |_, f| f.replace("/soc/vec status disabled", "/soc/vec status okay"),
        "vec is okay, not disabled",
    );
}

/// "ok" is a valid spelling of okay in a device tree: a composite
/// encoder with that status is on, and a fault.
#[test]
fn a_composite_encoder_with_the_status_ok_is_a_fault() {
    assert_tree_fault(
        "vecok",
        |_, f| f.replace("/soc/vec status disabled", "/soc/vec status ok"),
        "vec is okay, not disabled",
    );
}

/// Pixel valve 0 that is off on a Pi 4 is a fault.
#[test]
fn pixel_valve_0_that_is_off_on_a_pi_4_is_a_fault() {
    assert_fault_on(
        "pixelvalve",
        |_, f| f + "/soc/pixelvalve0 status disabled\n",
        "pixelvalve0 is disabled, not okay",
        &["bcm2711-rpi-4-b"],
    );
}

/// Pixel valve 0 with the status "ok" is on.
#[test]
fn pixel_valve_0_with_the_status_ok_passes() {
    let bench = Bench::new(
        "pixelvalveok",
        |_, f| f + "/soc/pixelvalve0 status ok\n",
        &[("rgb-pi-15khz-pi4-dev.txt", RGB_PI)],
    );
    let out = bench.run("pi5");
    assert!(out.status.success(), "{}", stderr(&out));
}

/// A root compatible other than the fixture of the frontend is a fault.
#[test]
fn a_root_compatible_other_than_the_fixture_is_a_fault() {
    assert_tree_fault(
        "compatible",
        |_, f| f.replace("/ compatible ", "/ compatible acme,board "),
        "the root compatible is 'acme,board ",
    );
}

/// A positive horizontal sync is a fault.
#[test]
fn a_positive_horizontal_sync_is_a_fault() {
    assert_tree_fault(
        "hsync",
        |_, f| f.replace("hsync-active 0", "hsync-active 1"),
        "hsync-active is '1', not 0 (a negative sync)",
    );
}

/// A positive vertical sync is a fault.
#[test]
fn a_positive_vertical_sync_is_a_fault() {
    assert_tree_fault(
        "vsync",
        |_, f| f.replace("vsync-active 0", "vsync-active 1"),
        "vsync-active is '1', not 0 (a negative sync)",
    );
}

/// An overlay that the include names and the boot partition does not
/// hold is a fault on each tree.
#[test]
fn a_missing_overlay_is_a_fault() {
    let bench = Bench::new("nodtbo", unchanged, &[("rgb-pi-15khz-pi4-dev.txt", RGB_PI)]);
    std::fs::remove_file(bench.dir.0.join("boot/overlays/vc4-kms-dpi-generic.dtbo")).unwrap();
    let out = bench.run("pi5");
    assert!(!out.status.success());
    let err = stderr(&out);
    for tree in TREES {
        assert!(
            err.contains(&format!(
                "{tree} rgb-pi-15khz-pi4-dev, release order: the lines do not apply: no overlays/vc4-kms-dpi-generic.dtbo"
            )),
            "{tree}: {err}"
        );
    }
}

/// The panel timing is the one of the monitor answer, as the frontend
/// has it, even when the include and the tree agree on another value.
#[test]
fn a_panel_timing_other_than_the_one_of_the_monitor_is_a_fault() {
    let other = RGB_PI.replace("dtparam=hfp=12", "dtparam=hfp=13");
    let bench = Bench::new(
        "timing",
        |_, f| f.replace("hfront-porch 12", "hfront-porch 13"),
        &[("rgb-pi-15khz-pi4-dev.txt", &other)],
    );
    let out = bench.run("pi5");
    assert!(!out.status.success());
    let err = stderr(&out);
    for tree in TREES {
        assert!(
            err.contains(&format!(
                "{tree} rgb-pi-15khz-pi4-dev, release order: hfront-porch is '13', not '12' of the 15khz panel timing"
            )),
            "{tree}: {err}"
        );
    }
}

/// An include whose monitor answer has no panel timing is a fault.
#[test]
fn a_monitor_with_no_panel_timing_is_a_fault() {
    let other = RGB_PI.replace("monitor = \"15khz\"", "monitor = \"25khz\"");
    let bench = Bench::new(
        "monitor",
        unchanged,
        &[("rgb-pi-25khz-pi4-dev.txt", &other)],
    );
    let out = bench.run("pi5");
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("the include names the monitor '25khz', which has no panel timing"),
        "{}",
        stderr(&out)
    );
}

/// brcm,function may hold one cell for each pin, as the kernel allows.
#[test]
fn a_function_cell_for_each_pin_passes() {
    let bench = Bench::new(
        "perpin",
        |_, f| {
            f.replace(
                "brcm,function 6",
                &format!("brcm,function {}", ["6"; 20].join(" ")),
            )
        },
        &[("rgb-pi-15khz-pi4-dev.txt", RGB_PI)],
    );
    let out = bench.run("pi5");
    assert!(out.status.success(), "{}", stderr(&out));
}

/// brcm,function with a number of cells that is neither one nor the
/// number of pins is a fault.
#[test]
fn a_function_with_another_number_of_cells_is_a_fault() {
    let bench = Bench::new(
        "twocells",
        |_, f| f.replace("brcm,function 6", "brcm,function 6 6"),
        &[("rgb-pi-15khz-pi4-dev.txt", RGB_PI)],
    );
    let out = bench.run("pi5");
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains(
            "bcm2711-rpi-4-b rgb-pi-15khz-pi4-dev, release order: the function of dpi_18bit_cpadhi_gpio2 is '6 6', not 6 (ALT2) in one cell or one per pin"
        ),
        "{}",
        stderr(&out)
    );
}

/// With no board form in the fixtures the check has nothing to prove, and
/// that is a fault.
#[test]
fn no_board_form_is_a_fault() {
    let composite = "dtparam=composite=off\nenable_tvout=1\n";
    let bench = Bench::new(
        "none",
        unchanged,
        &[("composite-pi4-release.txt", composite)],
    );
    let out = bench.run("pi5");
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("no board form in"),
        "{}",
        stderr(&out)
    );
}

/// A config.txt that config-txt.sh refuses gives no lines: a fault of
/// each case of that order, not an empty set of lines that passes.
#[test]
fn a_config_txt_that_config_txt_sh_refuses_is_a_fault() {
    let bench = Bench::new(
        "configtxt",
        unchanged,
        &[("rgb-pi-15khz-pi4-dev.txt", RGB_PI)],
    );
    let board = bench.dir.0.join("board");
    std::fs::create_dir_all(&board).unwrap();
    for file in ["check-board-forms.sh", "config-txt.sh"] {
        std::fs::copy(os_dir().join("board/rpi").join(file), board.join(file)).unwrap();
    }
    let config = std::fs::read_to_string(os_dir().join("board/rpi/config.txt"))
        .unwrap()
        .replace("dtoverlay=vc4-kms-v3d-pi4\n", "");
    std::fs::write(board.join("config.txt"), config).unwrap();
    let out = bench.run_script(&board.join("check-board-forms.sh"), "pi5");
    assert!(!out.status.success());
    let err = stderr(&out);
    assert!(
        err.contains(
            "bcm2711-rpi-4-b rgb-pi-15khz-pi4-dev, dev order: no config.txt of the dev order"
        ),
        "{err}"
    );
}
