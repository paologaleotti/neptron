use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use thiserror::Error;

use crate::video_output::{BusFormat, Model, PanelTiming};

/// A view of a device tree: each node by its path from the root (`""` for
/// the root, `/soc/dpi@7e208000` for a node), with its properties as the
/// raw bytes of the kernel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceTree {
    nodes: BTreeMap<String, BTreeMap<String, Vec<u8>>>,
}

/// What the live tree check found for a board that it passed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TreeShown {
    /// The path of the DPI node.
    pub dpi_node: String,
    /// The GPIO pins of the pin group of the DPI node, in order.
    pub pins: Vec<u32>,
    /// The media bus format code of the panel.
    pub bus_format: u32,
}

/// Why the live device tree does not show the board of the choice. Each
/// reason names the node, the property and the two values.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TreeMismatch {
    /// No node, or more than one, has the compatible of the DPI.
    #[error("the device tree has {count} nodes with compatible {compatible:?}, not one")]
    DpiNode {
        /// The compatible string of the DPI of the model.
        compatible: &'static str,
        /// The number of nodes found.
        count: usize,
    },
    /// The DPI node is not on.
    #[error("{node}: status is {status:?}, not \"okay\"")]
    DpiOff {
        /// The DPI node.
        node: String,
        /// The status, or `None` when the node has no status.
        status: Option<String>,
    },
    /// `pinctrl-0` of the DPI node does not hold one phandle.
    #[error("{node}: pinctrl-0 holds {bytes} bytes, not one phandle")]
    Pinctrl {
        /// The DPI node.
        node: String,
        /// The length of the property.
        bytes: usize,
    },
    /// `pinctrl-names` of the DPI node is not the one string `default`.
    #[error("{node}: pinctrl-names is {found:?}, not [\"default\"]")]
    PinctrlNames {
        /// The DPI node.
        node: String,
        /// The names of the property.
        found: Vec<String>,
    },
    /// The DPI node has a second pin state, which the kernel can select
    /// in place of the group of the board.
    #[error("{node} has {property}: the DPI has more than one pin state")]
    MorePinStates {
        /// The DPI node.
        node: String,
        /// The property of the second state, such as `pinctrl-1`.
        property: String,
    },
    /// No node, or more than one, has the phandle of `pinctrl-0`.
    #[error("{count} nodes have the phandle {phandle:#x} of pinctrl-0, not one")]
    PinGroup {
        /// The phandle.
        phandle: u32,
        /// The number of nodes found.
        count: usize,
    },
    /// The pin group drives other pins than the group of the board.
    #[error("{node}: {property} is {found:?}, not {wanted:?}")]
    Pins {
        /// The pin group node.
        node: String,
        /// The property of the pins.
        property: &'static str,
        /// The pins of the tree, sorted; empty when the property does not
        /// parse.
        found: Vec<u32>,
        /// The pins of the board, sorted.
        wanted: Vec<u32>,
    },
    /// The pin group node has a child node, whose pins the check does not
    /// read.
    #[error("{node} has the child node {child}: a pin group of the DPI has none")]
    GroupChild {
        /// The pin group node.
        node: String,
        /// The child node.
        child: String,
    },
    /// The pin group node has a property that the DPI groups of the kernel
    /// do not have, such as another mux or pull setting.
    #[error("{node} has the property {property}, which a pin group of the DPI does not have")]
    GroupProperty {
        /// The pin group node.
        node: String,
        /// The property.
        property: String,
    },
    /// The pin group selects another function than the DPI.
    #[error("{node}: {property} is {found:?}, not the function of the DPI ({wanted})")]
    Function {
        /// The pin group node.
        node: String,
        /// The property of the function.
        property: &'static str,
        /// The values of the tree, as text.
        found: Vec<String>,
        /// The function of the DPI.
        wanted: &'static str,
    },
    /// The endpoint of the DPI does not lead to the endpoint of the checked
    /// panel.
    #[error("{node}: remote-endpoint leads to {}, not to the endpoint of the panel {panel}", .found.as_deref().unwrap_or("no node"))]
    Endpoint {
        /// The endpoint node of the DPI.
        node: String,
        /// The node of its remote endpoint, or `None`.
        found: Option<String>,
        /// The checked panel node.
        panel: String,
    },
    /// No node, or more than one, has the compatible of the panel.
    #[error("the device tree has {count} nodes with compatible \"panel-dpi\", not one")]
    Panel {
        /// The number of nodes found.
        count: usize,
    },
    /// The panel has another bus format than the board.
    #[error("{node}: bus-format is {}, not {wanted:#x}", cell_text(*.found))]
    BusFormat {
        /// The panel node.
        node: String,
        /// The value of the tree, or `None` when it is missing or not one
        /// cell.
        found: Option<u32>,
        /// The bus format of the board.
        wanted: u32,
    },
    /// The panel has no timing node.
    #[error("{node} has no panel-timing node")]
    NoTiming {
        /// The panel node.
        node: String,
    },
    /// A cell of the panel timing is not the value of the include for
    /// the monitor answer.
    #[error("{node}: {property} is {}, not {wanted}", found.map_or_else(|| "missing".to_owned(), |c| c.to_string()))]
    Timing {
        /// The timing node.
        node: String,
        /// The property.
        property: &'static str,
        /// The value of the tree, or `None` when it is missing or not one
        /// cell.
        found: Option<u32>,
        /// The value of the include.
        wanted: u32,
    },
    /// The panel timing is interlaced: the include is not NEPTRON's.
    #[error("{node}: the timing has the property interlaced")]
    Interlaced {
        /// The timing node.
        node: String,
    },
}

/// The compatible string of the panel that the DPI overlay adds.
pub const PANEL_COMPATIBLE: &str = "panel-dpi";

/// The most nodes that [`read_device_tree`] reads. A Pi tree has some
/// hundreds; a loop of links or a damaged file system stops here.
pub const TREE_NODES_MAX: usize = 20_000;

/// The largest property that [`read_device_tree`] reads, in bytes. The
/// properties that the check reads are a few cells; a larger file is
/// kept empty.
pub const TREE_PROPERTY_BYTES_MAX: u64 = 64 * 1024;

impl DeviceTree {
    /// Sets the property `name` of the node `node`, and makes the node
    /// when it is new.
    pub fn insert(&mut self, node: &str, name: &str, value: &[u8]) {
        self.nodes
            .entry(node.to_owned())
            .or_default()
            .insert(name.to_owned(), value.to_vec());
    }

    /// Makes the node `node` with no property, when it is new.
    pub fn insert_node(&mut self, node: &str) {
        self.nodes.entry(node.to_owned()).or_default();
    }

    /// The bytes of the property `name` of the node `node`.
    pub fn property(&self, node: &str, name: &str) -> Option<&[u8]> {
        self.nodes.get(node)?.get(name).map(Vec::as_slice)
    }

    /// The number of nodes.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// True for a tree with no node.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// The paths of the nodes whose `compatible` holds `compatible`.
    fn with_compatible(&self, compatible: &str) -> Vec<&str> {
        self.nodes
            .iter()
            .filter(|(_, props)| {
                props
                    .get("compatible")
                    .is_some_and(|bytes| strings(bytes).contains(&compatible))
            })
            .map(|(path, _)| path.as_str())
            .collect()
    }

    /// The paths of the nodes whose `phandle` or `linux,phandle` is
    /// `phandle`. A node with both counts once.
    fn with_phandle(&self, phandle: u32) -> Vec<&str> {
        self.nodes
            .iter()
            .filter(|(_, props)| {
                [PHANDLE, LINUX_PHANDLE]
                    .iter()
                    .any(|name| props.get(*name).and_then(|b| one_cell(b)) == Some(phandle))
            })
            .map(|(path, _)| path.as_str())
            .collect()
    }

    /// The first node under `node`, if any.
    fn child_of(&self, node: &str) -> Option<&str> {
        let prefix = format!("{node}/");
        self.nodes
            .range(prefix.clone()..)
            .next()
            .map(|(path, _)| path.as_str())
            .filter(|path| path.starts_with(&prefix))
    }
}

/// Checks that the live tree shows the board of `bus` on `model` with the
/// panel timing `timing`, as the include of NEPTRON sets it: the DPI node
/// on, with one pin state (`pinctrl-names` is `default` alone, and no
/// `pinctrl-1` or later), its one pin group in the form of the DPI groups
/// of the kernel (no child node, only the properties of [`group_form`],
/// the DPI function) with the pins of the board and no GPIO 0 or 1, the
/// panel with the bus format of the board, the endpoint of the DPI that
/// leads to the endpoint of that panel, and a progressive panel timing
/// whose cells are those of `timing`. What it found comes back for the
/// control request `output`.
///
/// # Errors
///
/// The first [`TreeMismatch`] in that order.
pub fn check_tree(
    tree: &DeviceTree,
    model: Model,
    bus: BusFormat,
    panel_timing: &PanelTiming,
) -> Result<TreeShown, TreeMismatch> {
    let (compatible, pins_property) = match model {
        Model::Pi5 => ("raspberrypi,rp1dpi", "pins"),
        _ => ("brcm,bcm2835-dpi", "brcm,pins"),
    };
    let dpi = only(tree.with_compatible(compatible))
        .map_err(|count| TreeMismatch::DpiNode { compatible, count })?;
    let status = tree.property(dpi, "status");
    if status.map(trim_nul) != Some(STATUS_OKAY) {
        return Err(TreeMismatch::DpiOff {
            node: dpi.to_owned(),
            status: status.map(|b| String::from_utf8_lossy(trim_nul(b)).into_owned()),
        });
    }
    check_pin_states(tree, dpi)?;
    let pinctrl = tree.property(dpi, "pinctrl-0").unwrap_or_default();
    let phandle = one_cell(pinctrl).ok_or_else(|| TreeMismatch::Pinctrl {
        node: dpi.to_owned(),
        bytes: pinctrl.len(),
    })?;
    let group = only(tree.with_phandle(phandle))
        .map_err(|count| TreeMismatch::PinGroup { phandle, count })?;
    check_group_form(tree, group, model)?;
    let mut found = tree
        .property(group, pins_property)
        .and_then(|bytes| match model {
            Model::Pi5 => gpio_names(bytes),
            _ => cells(bytes),
        })
        .unwrap_or_default();
    found.sort_unstable();
    let wanted = bus.pins();
    if found != wanted {
        return Err(TreeMismatch::Pins {
            node: group.to_owned(),
            property: pins_property,
            found,
            wanted,
        });
    }
    check_group_function(tree, group, model, wanted.len())?;
    let panel = only(tree.with_compatible(PANEL_COMPATIBLE))
        .map_err(|count| TreeMismatch::Panel { count })?;
    check_endpoint(tree, dpi, panel)?;
    let format = tree.property(panel, "bus-format").and_then(one_cell);
    if format != Some(bus.media_bus_code()) {
        return Err(TreeMismatch::BusFormat {
            node: panel.to_owned(),
            found: format,
            wanted: bus.media_bus_code(),
        });
    }
    let timing = format!("{panel}/{PANEL_TIMING}");
    if !tree.nodes.contains_key(&timing) {
        return Err(TreeMismatch::NoTiming {
            node: panel.to_owned(),
        });
    }
    if tree.property(&timing, "interlaced").is_some() {
        return Err(TreeMismatch::Interlaced { node: timing });
    }
    for (property, wanted) in panel_timing.tree_cells() {
        let found = tree.property(&timing, property).and_then(one_cell);
        if found != Some(wanted) {
            return Err(TreeMismatch::Timing {
                node: timing,
                property,
                found,
                wanted,
            });
        }
    }
    Ok(TreeShown {
        dpi_node: dpi.to_owned(),
        pins: found,
        bus_format: bus.media_bus_code(),
    })
}

/// Reads the device tree folder `root` (`/proc/device-tree`): each folder
/// is a node, each file a property. A property over
/// [`TREE_PROPERTY_BYTES_MAX`] is kept empty, and the read stops with an
/// error at [`TREE_NODES_MAX`] nodes.
///
/// # Errors
///
/// The error of a folder or a file that cannot be read, with its path.
pub fn read_device_tree(root: &Path) -> io::Result<DeviceTree> {
    let mut tree = DeviceTree::default();
    let mut folders = vec![(root.to_path_buf(), String::new())];
    while let Some((folder, node)) = folders.pop() {
        if tree.len() >= TREE_NODES_MAX {
            return Err(io::Error::other(format!(
                "{}: more than {TREE_NODES_MAX} nodes",
                root.display()
            )));
        }
        tree.insert_node(&node);
        let entries = std::fs::read_dir(&folder)
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", folder.display())))?;
        for entry in entries {
            let entry = entry
                .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", folder.display())))?;
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            // `symlink_metadata`: a link in the tree is not followed, so a
            // loop cannot make the read endless.
            let meta = std::fs::symlink_metadata(&path)
                .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
            if meta.is_dir() {
                folders.push((path, format!("{node}/{name}")));
            } else if meta.is_file() {
                let value = read_bounded(&path, TREE_PROPERTY_BYTES_MAX)?.unwrap_or_default();
                tree.insert(&node, &name, &value);
            }
        }
    }
    Ok(tree)
}

/// Reads at most `limit` bytes of the file `path`: `None` for a larger
/// file. The read stops at `limit + 1` bytes whatever size the file
/// system gives, so a file of `sysfs` or `debugfs`, whose size is not
/// known before the read, cannot make it long.
///
/// # Errors
///
/// The error of the open or the read, with the path.
pub(crate) fn read_bounded(path: &Path, limit: u64) -> io::Result<Option<Vec<u8>>> {
    use std::io::Read;
    let with_path = |e: io::Error| io::Error::new(e.kind(), format!("{}: {e}", path.display()));
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(with_path)?
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(with_path)?;
    Ok(u64::try_from(bytes.len())
        .is_ok_and(|len| len <= limit)
        .then_some(bytes))
}

/// The DPI node `dpi` has one pin state: `pinctrl-names` is the one
/// string `default`, and no `pinctrl-1` or later exists. A second state
/// lets the kernel select pins other than the group that the check reads.
fn check_pin_states(tree: &DeviceTree, dpi: &str) -> Result<(), TreeMismatch> {
    if let Some(props) = tree.nodes.get(dpi)
        && let Some(property) = props.keys().find(|name| {
            name.strip_prefix("pinctrl-")
                .and_then(|n| n.parse::<u32>().ok())
                .is_some_and(|n| n >= 1)
        })
    {
        return Err(TreeMismatch::MorePinStates {
            node: dpi.to_owned(),
            property: property.clone(),
        });
    }
    let names = tree.property(dpi, "pinctrl-names");
    if names != Some(PINCTRL_DEFAULT) {
        return Err(TreeMismatch::PinctrlNames {
            node: dpi.to_owned(),
            found: names
                .map(|b| strings(b).into_iter().map(str::to_owned).collect())
                .unwrap_or_default(),
        });
    }
    Ok(())
}

/// The properties of a DPI pin group of the kernel on `model`: those of
/// `dpi_*_gpio*` in `bcm270x.dtsi` on a Pi 3 and 4, and of `rp1_dpi_*` in
/// the RP1 tree on a Pi 5, with the `phandle` and the `name` of every
/// node of the live tree.
fn group_form(model: Model) -> &'static [&'static str] {
    match model {
        Model::Pi5 => &[
            "pins",
            RP1_FUNCTION,
            "bias-disable",
            PHANDLE,
            LINUX_PHANDLE,
            "name",
        ],
        _ => &["brcm,pins", BRCM_FUNCTION, PHANDLE, LINUX_PHANDLE, "name"],
    }
}

/// The pin group `group` has no child node and no property outside
/// [`group_form`].
fn check_group_form(tree: &DeviceTree, group: &str, model: Model) -> Result<(), TreeMismatch> {
    if let Some(child) = tree.child_of(group) {
        return Err(TreeMismatch::GroupChild {
            node: group.to_owned(),
            child: child.to_owned(),
        });
    }
    let form = group_form(model);
    if let Some(property) = tree
        .nodes
        .get(group)
        .and_then(|props| props.keys().find(|name| !form.contains(&name.as_str())))
    {
        return Err(TreeMismatch::GroupProperty {
            node: group.to_owned(),
            property: property.clone(),
        });
    }
    Ok(())
}

/// The pin group `group` of `pins` pins selects the DPI: on a Pi 3 and 4
/// `brcm,function` is ALT2 (6), in one cell or in one cell per pin; on a
/// Pi 5 `function` is the one string `dpi`.
fn check_group_function(
    tree: &DeviceTree,
    group: &str,
    model: Model,
    pins: usize,
) -> Result<(), TreeMismatch> {
    let bytes = tree.property(
        group,
        if model == Model::Pi5 {
            RP1_FUNCTION
        } else {
            BRCM_FUNCTION
        },
    );
    let (property, wanted, found, ok) = match model {
        Model::Pi5 => {
            let found: Vec<String> = bytes
                .map(strings)
                .unwrap_or_default()
                .into_iter()
                .map(str::to_owned)
                .collect();
            (
                RP1_FUNCTION,
                "\"dpi\"",
                found,
                bytes == Some(b"dpi\0".as_slice()),
            )
        }
        _ => {
            let cells = bytes.and_then(cells).unwrap_or_default();
            let ok = !cells.is_empty()
                && (cells.len() == 1 || cells.len() == pins)
                && cells.iter().all(|c| *c == BCM2835_FSEL_ALT2);
            let found = cells.iter().map(u32::to_string).collect();
            (BRCM_FUNCTION, "6, ALT2", found, ok)
        }
    };
    if ok {
        return Ok(());
    }
    Err(TreeMismatch::Function {
        node: group.to_owned(),
        property,
        found,
        wanted,
    })
}

/// The endpoint of the DPI node `dpi` leads to the endpoint of `panel`.
fn check_endpoint(tree: &DeviceTree, dpi: &str, panel: &str) -> Result<(), TreeMismatch> {
    let node = format!("{dpi}/{ENDPOINT}");
    let wanted = format!("{panel}/{ENDPOINT}");
    let found = tree
        .property(&node, "remote-endpoint")
        .and_then(one_cell)
        .and_then(|phandle| only(tree.with_phandle(phandle)).ok());
    if found == Some(wanted.as_str()) {
        return Ok(());
    }
    Err(TreeMismatch::Endpoint {
        found: found.map(str::to_owned),
        node,
        panel: panel.to_owned(),
    })
}

const PINCTRL_DEFAULT: &[u8] = b"default\0";
const LINUX_PHANDLE: &str = "linux,phandle";
const BRCM_FUNCTION: &str = "brcm,function";
const RP1_FUNCTION: &str = "function";
const ENDPOINT: &str = "port/endpoint";
/// `BCM2835_FSEL_ALT2` of `dt-bindings/pinctrl/bcm2835.h`: the DPI function
/// of GPIO 0 to 27.
const BCM2835_FSEL_ALT2: u32 = 6;
const STATUS_OKAY: &[u8] = b"okay";
const PANEL_TIMING: &str = "panel-timing";
const PHANDLE: &str = "phandle";

/// A cell for a message: in hexadecimal, or `missing`.
fn cell_text(cell: Option<u32>) -> String {
    cell.map_or_else(|| "missing".to_owned(), |c| format!("{c:#x}"))
}

/// The one item of `items`, or their number.
fn only(items: Vec<&str>) -> Result<&str, usize> {
    match items.as_slice() {
        [one] => Ok(one),
        _ => Err(items.len()),
    }
}

/// The NUL-ended strings of a property. A last part with no NUL counts
/// too: a reader of the check must not depend on it.
fn strings(bytes: &[u8]) -> Vec<&str> {
    bytes
        .split(|b| *b == 0)
        .filter(|s| !s.is_empty())
        .filter_map(|s| std::str::from_utf8(s).ok())
        .collect()
}

fn trim_nul(bytes: &[u8]) -> &[u8] {
    bytes.strip_suffix(&[0]).unwrap_or(bytes)
}

/// The cells of a property: big-endian 32-bit numbers. `None` when the
/// length is not a whole number of cells.
fn cells(bytes: &[u8]) -> Option<Vec<u32>> {
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    Some(
        bytes
            .chunks_exact(4)
            .map(|c| u32::from_be_bytes([c[0], c[1], c[2], c[3]]))
            .collect(),
    )
}

/// The value of a property of exactly one cell.
fn one_cell(bytes: &[u8]) -> Option<u32> {
    match cells(bytes)?.as_slice() {
        [one] => Some(*one),
        _ => None,
    }
}

/// The pin numbers of a list of names such as `gpio2`. `None` when a
/// name is not of that form.
fn gpio_names(bytes: &[u8]) -> Option<Vec<u32>> {
    strings(bytes)
        .into_iter()
        .map(|name| name.strip_prefix("gpio")?.parse().ok())
        .collect()
}

#[cfg(test)]
mod tests;
