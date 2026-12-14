//! The device trees of the tests: the nodes that the DPI include sets,
//! named as the kernel trees name them.

use crate::video_output::{BusFormat, Model, PANEL_15_KHZ, PanelTiming};

use super::DeviceTree;

/// The phandle of the pin group of the DPI.
pub(crate) const PHANDLE_OF_GROUP: u32 = 0x8f;

/// The phandle of the endpoint of the panel.
pub(crate) const PHANDLE_OF_PANEL_IN: u32 = 0x90;

/// The phandle of the endpoint of the DPI.
pub(crate) const PHANDLE_OF_DPI_OUT: u32 = 0x91;

/// The bytes of big-endian cells.
pub(crate) fn be(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

/// The bytes of one NUL-ended string.
pub(crate) fn text(value: &str) -> Vec<u8> {
    let mut bytes = value.as_bytes().to_vec();
    bytes.push(0);
    bytes
}

/// The nodes of the tree of `model` with the include of a board of `bus`
/// on a 15 kHz screen, named as the kernel trees name them and in the form
/// that the overlays make: the DPI node, its pin group (as `bcm270x.dtsi`
/// or the RP1 tree has it), the panel of `vc4-kms-dpi-generic`, its
/// timing, and the two endpoints of `vc4-kms-dpi.dtsi` that join them.
pub(crate) fn board_tree(model: Model, bus: BusFormat) -> DeviceTree {
    board_tree_with(model, bus, &PANEL_15_KHZ)
}

/// The tree of [`board_tree`] with the panel timing `timing`.
pub(crate) fn board_tree_with(model: Model, bus: BusFormat, timing: &PanelTiming) -> DeviceTree {
    let (dpi, group, compatible, pins) = match model {
        Model::Pi5 => (
            "/axi/pcie@120000/rp1/dpi@110000",
            "/axi/pcie@120000/rp1/gpio@d0000/rp1_dpi_18bit_gpio2",
            "raspberrypi,rp1dpi",
            "pins",
        ),
        _ => (
            "/soc/dpi@7e208000",
            "/soc/gpio@7e200000/dpi_18bit_gpio2",
            "brcm,bcm2835-dpi",
            "brcm,pins",
        ),
    };
    let mut tree = DeviceTree::default();
    tree.insert("", "compatible", &text("raspberrypi,4-model-b"));
    tree.insert(dpi, "compatible", &text(compatible));
    tree.insert(dpi, "status", &text("okay"));
    tree.insert(dpi, "pinctrl-0", &be(&[PHANDLE_OF_GROUP]));
    tree.insert(dpi, "pinctrl-names", &text("default"));
    tree.insert(group, "phandle", &be(&[PHANDLE_OF_GROUP]));
    let pin_bytes = match model {
        Model::Pi5 => bus
            .pins()
            .iter()
            .flat_map(|p| text(&format!("gpio{p}")))
            .collect(),
        _ => be(&bus.pins()),
    };
    tree.insert(group, pins, &pin_bytes);
    match model {
        Model::Pi5 => {
            tree.insert(group, "function", &text("dpi"));
            tree.insert(group, "bias-disable", &[]);
        }
        _ => tree.insert(group, "brcm,function", &be(&[6])),
    }
    tree.insert(
        group,
        "name",
        &text(group.rsplit('/').next().unwrap_or(group)),
    );
    let dpi_out = format!("{dpi}/port/endpoint");
    tree.insert(&dpi_out, "remote-endpoint", &be(&[PHANDLE_OF_PANEL_IN]));
    tree.insert(&dpi_out, "phandle", &be(&[PHANDLE_OF_DPI_OUT]));
    tree.insert_node(&format!("{dpi}/port"));
    tree.insert(
        "/panel/port/endpoint",
        "remote-endpoint",
        &be(&[PHANDLE_OF_DPI_OUT]),
    );
    tree.insert(
        "/panel/port/endpoint",
        "phandle",
        &be(&[PHANDLE_OF_PANEL_IN]),
    );
    tree.insert_node("/panel/port");
    tree.insert("/panel", "compatible", &text("panel-dpi"));
    tree.insert("/panel", "bus-format", &be(&[bus.media_bus_code()]));
    for (property, value) in timing.tree_cells() {
        tree.insert("/panel/panel-timing", property, &be(&[value]));
    }
    tree
}
