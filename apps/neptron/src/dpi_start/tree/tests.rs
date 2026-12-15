use super::*;
use crate::dpi_start::fixtures::{
    PHANDLE_OF_DPI_OUT, PHANDLE_OF_GROUP, PHANDLE_OF_PANEL_IN, be, board_tree, board_tree_with,
    text,
};
use crate::video_output::{Board, PANEL_15_KHZ, PANEL_31_KHZ};

fn pins_node(model: Model) -> (&'static str, &'static str) {
    match model {
        Model::Pi5 => (
            "/axi/pcie@120000/rp1/gpio@d0000/rp1_dpi_18bit_gpio2",
            "pins",
        ),
        _ => ("/soc/gpio@7e200000/dpi_18bit_gpio2", "brcm,pins"),
    }
}

#[test]
fn each_board_on_each_model_passes() {
    for model in Model::PI {
        for board in Board::ALL {
            let bus = board.preset().bus;
            assert_eq!(
                check_tree(&board_tree(model, bus), model, bus, &PANEL_15_KHZ).map(|_| ()),
                Ok(()),
                "{board:?} on {model:?}"
            );
        }
    }
}

#[test]
fn the_tree_of_the_other_format_fails_on_the_pins() {
    let tree = board_tree(Model::Pi4, BusFormat::Rgb666);
    let err = check_tree(&tree, Model::Pi4, BusFormat::Rgb666Padhi, &PANEL_15_KHZ).unwrap_err();
    assert!(matches!(err, TreeMismatch::Pins { .. }), "{err:?}");
}

#[test]
fn a_gpio0_group_fails_and_names_both_pin_lists() {
    for model in Model::PI {
        let mut tree = board_tree(model, BusFormat::Rgb666);
        let (node, property) = pins_node(model);
        let gpio0: Vec<u32> = (0..=19).collect();
        let bytes = match model {
            Model::Pi5 => gpio0
                .iter()
                .flat_map(|p| text(&format!("gpio{p}")))
                .collect(),
            _ => be(&gpio0),
        };
        tree.insert(node, property, &bytes);
        let err = check_tree(&tree, model, BusFormat::Rgb666, &PANEL_15_KHZ).unwrap_err();
        assert_eq!(
            err,
            TreeMismatch::Pins {
                node: node.to_owned(),
                property,
                found: gpio0.clone(),
                wanted: (2..=21).collect(),
            },
            "{model:?}"
        );
        assert!(err.to_string().contains("brcm,pins") || model == Model::Pi5);
    }
}

#[test]
fn a_pin_list_that_does_not_parse_fails() {
    let mut tree = board_tree(Model::Pi4, BusFormat::Rgb666);
    let (node, property) = pins_node(Model::Pi4);
    tree.insert(node, property, &[0, 0, 2]);
    let err = check_tree(&tree, Model::Pi4, BusFormat::Rgb666, &PANEL_15_KHZ).unwrap_err();
    assert!(
        matches!(&err, TreeMismatch::Pins { found, .. } if found.is_empty()),
        "{err:?}"
    );
    let mut tree = board_tree(Model::Pi5, BusFormat::Rgb666);
    let (node, property) = pins_node(Model::Pi5);
    tree.insert(node, property, &text("pin2"));
    let err = check_tree(&tree, Model::Pi5, BusFormat::Rgb666, &PANEL_15_KHZ).unwrap_err();
    assert!(matches!(err, TreeMismatch::Pins { .. }), "{err:?}");
}

#[test]
fn a_wrong_format_fails_with_both_values() {
    let mut tree = board_tree(Model::Pi3, BusFormat::Rgb666);
    tree.insert("/panel", "bus-format", &be(&[0x100a]));
    let err = check_tree(&tree, Model::Pi3, BusFormat::Rgb666, &PANEL_15_KHZ).unwrap_err();
    assert_eq!(
        err,
        TreeMismatch::BusFormat {
            node: "/panel".to_owned(),
            found: Some(0x100a),
            wanted: 0x1009,
        }
    );
    assert_eq!(err.to_string(), "/panel: bus-format is 0x100a, not 0x1009");
}

#[test]
fn a_missing_format_fails() {
    let mut tree = board_tree(Model::Pi4, BusFormat::Rgb666Padhi);
    tree.insert("/panel", "bus-format", &[]);
    let err = check_tree(&tree, Model::Pi4, BusFormat::Rgb666Padhi, &PANEL_15_KHZ).unwrap_err();
    assert!(
        matches!(err, TreeMismatch::BusFormat { found: None, .. }),
        "{err:?}"
    );
}

#[test]
fn an_interlaced_flag_fails() {
    let mut tree = board_tree(Model::Pi4, BusFormat::Rgb666);
    tree.insert("/panel/panel-timing", "interlaced", &[]);
    assert_eq!(
        check_tree(&tree, Model::Pi4, BusFormat::Rgb666, &PANEL_15_KHZ),
        Err(TreeMismatch::Interlaced {
            node: "/panel/panel-timing".to_owned()
        })
    );
}

#[test]
fn a_disabled_dpi_node_fails() {
    for status in [Some("disabled"), None] {
        let mut tree = board_tree(Model::Pi4, BusFormat::Rgb666);
        let node = "/soc/dpi@7e208000";
        match status {
            Some(status) => tree.insert(node, "status", &text(status)),
            None => {
                tree.nodes.get_mut(node).expect("the node").remove("status");
            }
        }
        assert_eq!(
            check_tree(&tree, Model::Pi4, BusFormat::Rgb666, &PANEL_15_KHZ),
            Err(TreeMismatch::DpiOff {
                node: node.to_owned(),
                status: status.map(str::to_owned),
            })
        );
    }
}

#[test]
fn a_missing_dpi_node_fails_and_so_does_the_node_of_another_model() {
    let mut tree = board_tree(Model::Pi4, BusFormat::Rgb666);
    tree.nodes.remove("/soc/dpi@7e208000");
    assert_eq!(
        check_tree(&tree, Model::Pi4, BusFormat::Rgb666, &PANEL_15_KHZ),
        Err(TreeMismatch::DpiNode {
            compatible: "brcm,bcm2835-dpi",
            count: 0,
        })
    );
    let tree = board_tree(Model::Pi4, BusFormat::Rgb666);
    assert!(matches!(
        check_tree(&tree, Model::Pi5, BusFormat::Rgb666, &PANEL_15_KHZ),
        Err(TreeMismatch::DpiNode { count: 0, .. })
    ));
}

#[test]
fn a_pinctrl_of_two_groups_fails() {
    let mut tree = board_tree(Model::Pi4, BusFormat::Rgb666);
    tree.insert(
        "/soc/dpi@7e208000",
        "pinctrl-0",
        &be(&[PHANDLE_OF_GROUP, 1]),
    );
    assert_eq!(
        check_tree(&tree, Model::Pi4, BusFormat::Rgb666, &PANEL_15_KHZ),
        Err(TreeMismatch::Pinctrl {
            node: "/soc/dpi@7e208000".to_owned(),
            bytes: 8,
        })
    );
}

#[test]
fn a_phandle_with_no_node_fails() {
    let mut tree = board_tree(Model::Pi4, BusFormat::Rgb666);
    tree.insert("/soc/dpi@7e208000", "pinctrl-0", &be(&[0x42]));
    assert_eq!(
        check_tree(&tree, Model::Pi4, BusFormat::Rgb666, &PANEL_15_KHZ),
        Err(TreeMismatch::PinGroup {
            phandle: 0x42,
            count: 0
        })
    );
}

#[test]
fn a_missing_panel_or_timing_fails() {
    let mut tree = board_tree(Model::Pi4, BusFormat::Rgb666);
    tree.nodes.remove("/panel/panel-timing");
    assert_eq!(
        check_tree(&tree, Model::Pi4, BusFormat::Rgb666, &PANEL_15_KHZ),
        Err(TreeMismatch::NoTiming {
            node: "/panel".to_owned()
        })
    );
    tree.nodes.remove("/panel");
    assert_eq!(
        check_tree(&tree, Model::Pi4, BusFormat::Rgb666, &PANEL_15_KHZ),
        Err(TreeMismatch::Panel { count: 0 })
    );
}

/// A new empty folder for one test.
fn folder(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("neptron-dpi-tree-{}-{name}", std::process::id()));
    // A leftover of an earlier run with the same process id; absence is fine.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the folder");
    dir
}

/// Writes `tree` as a device tree folder under `root`.
fn write_tree(tree: &DeviceTree, root: &Path) {
    for (node, props) in &tree.nodes {
        let folder = root.join(node.trim_start_matches('/'));
        std::fs::create_dir_all(&folder).expect("a node folder");
        for (name, value) in props {
            std::fs::write(folder.join(name), value).expect("a property");
        }
    }
}

#[test]
fn the_read_of_a_tree_folder_gives_the_tree_back() {
    let dir = folder("read");
    let tree = board_tree(Model::Pi4, BusFormat::Rgb666Padhi);
    write_tree(&tree, &dir);
    let read = read_device_tree(&dir).expect("the read");
    // Each folder is a node, so the read also has the folders between the
    // nodes of the fixture, with no property.
    for (path, props) in &read.nodes {
        match tree.nodes.get(path) {
            Some(expected) => assert_eq!(props, expected, "{path}"),
            None => assert!(props.is_empty(), "{path}: {props:?}"),
        }
    }
    assert!(tree.nodes.keys().all(|path| read.nodes.contains_key(path)));
    assert!(read.nodes.contains_key("/soc"));
    assert_eq!(
        check_tree(&read, Model::Pi4, BusFormat::Rgb666Padhi, &PANEL_15_KHZ).map(|_| ()),
        Ok(())
    );
}

#[test]
fn a_large_property_reads_as_empty_and_a_missing_folder_is_an_error() {
    let dir = folder("large");
    let big = vec![1; usize::try_from(TREE_PROPERTY_BYTES_MAX).expect("small") + 1];
    std::fs::write(dir.join("blob"), &big).expect("a property");
    let read = read_device_tree(&dir).expect("the read");
    assert_eq!(read.property("", "blob"), Some(&[][..]));
    let err = read_device_tree(&dir.join("none")).unwrap_err();
    assert!(err.to_string().contains("none"), "{err}");
}

#[cfg(unix)]
#[test]
fn a_link_in_the_tree_is_not_followed() {
    let dir = folder("link");
    std::fs::create_dir(dir.join("node")).expect("a node");
    std::os::unix::fs::symlink(&dir, dir.join("node/loop")).expect("a link");
    let read = read_device_tree(&dir).expect("the read");
    assert_eq!(read.len(), 2);
}

#[test]
fn the_pin_groups_of_the_boards_leave_gpio_0_and_1_free() {
    assert_eq!(BusFormat::Rgb666.pins(), (2..=21).collect::<Vec<u32>>());
    assert_eq!(
        BusFormat::Rgb666Padhi.pins(),
        [
            2, 3, 4, 5, 6, 7, 8, 9, 12, 13, 14, 15, 16, 17, 20, 21, 22, 23, 24, 25
        ]
    );
    for board in Board::ALL {
        let pins = board.preset().bus.pins();
        assert!(!pins.contains(&0) && !pins.contains(&1), "{board:?}");
        assert!(pins.windows(2).all(|w| w[0] < w[1]), "sorted: {board:?}");
    }
    assert_eq!(BusFormat::Rgb666.media_bus_code(), 0x1009);
    assert_eq!(BusFormat::Rgb666Padhi.media_bus_code(), 0x1015);
}

#[test]
fn pinctrl_names_must_be_the_one_string_default() {
    for model in Model::PI {
        let dpi = match model {
            Model::Pi5 => "/axi/pcie@120000/rp1/dpi@110000",
            _ => "/soc/dpi@7e208000",
        };
        let bus = BusFormat::Rgb666;
        let cases: [(&str, Option<Vec<u8>>); 4] = [
            ("missing", None),
            ("another name", Some(text("sleep"))),
            ("two names", Some([text("default"), text("sleep")].concat())),
            ("no NUL", Some(b"default".to_vec())),
        ];
        for (case, value) in cases {
            let mut tree = board_tree(model, bus);
            match &value {
                Some(bytes) => tree.insert(dpi, "pinctrl-names", bytes),
                None => {
                    if let Some(props) = tree.nodes.get_mut(dpi) {
                        props.remove("pinctrl-names");
                    }
                }
            }
            let err = check_tree(&tree, model, bus, &PANEL_15_KHZ).unwrap_err();
            assert!(
                matches!(&err, TreeMismatch::PinctrlNames { node, .. } if node == dpi),
                "{model:?} {case}: {err:?}"
            );
        }
    }
}

#[test]
fn a_second_pin_state_fails() {
    for model in Model::PI {
        let dpi = match model {
            Model::Pi5 => "/axi/pcie@120000/rp1/dpi@110000",
            _ => "/soc/dpi@7e208000",
        };
        for name in ["pinctrl-1", "pinctrl-2"] {
            let mut tree = board_tree(model, BusFormat::Rgb666);
            tree.insert(dpi, name, &be(&[PHANDLE_OF_GROUP + 1]));
            let err = check_tree(&tree, model, BusFormat::Rgb666, &PANEL_15_KHZ).unwrap_err();
            assert_eq!(
                err,
                TreeMismatch::MorePinStates {
                    node: dpi.to_owned(),
                    property: name.to_owned(),
                },
                "{model:?}"
            );
        }
    }
}

#[test]
fn each_cell_of_the_panel_timing_must_be_that_of_the_answer() {
    let bus = BusFormat::Rgb666;
    for (property, wanted) in PANEL_15_KHZ.tree_cells() {
        let mut tree = board_tree(Model::Pi4, bus);
        tree.insert("/panel/panel-timing", property, &be(&[wanted + 1]));
        assert_eq!(
            check_tree(&tree, Model::Pi4, bus, &PANEL_15_KHZ),
            Err(TreeMismatch::Timing {
                node: "/panel/panel-timing".to_owned(),
                property,
                found: Some(wanted + 1),
                wanted,
            }),
            "{property}"
        );
        if let Some(props) = tree.nodes.get_mut("/panel/panel-timing") {
            props.remove(property);
        }
        assert!(
            matches!(
                check_tree(&tree, Model::Pi4, bus, &PANEL_15_KHZ),
                Err(TreeMismatch::Timing { found: None, .. })
            ),
            "{property} missing"
        );
    }
}

#[test]
fn the_31_khz_timing_fails_on_a_tree_of_the_15_khz_timing() {
    let bus = BusFormat::Rgb666;
    let tree = board_tree(Model::Pi4, bus);
    let err = check_tree(&tree, Model::Pi4, bus, &PANEL_31_KHZ).unwrap_err();
    assert!(matches!(err, TreeMismatch::Timing { .. }), "{err:?}");
    let tree = board_tree_with(Model::Pi4, bus, &PANEL_31_KHZ);
    assert_eq!(
        check_tree(&tree, Model::Pi4, bus, &PANEL_31_KHZ).map(|_| ()),
        Ok(())
    );
    assert!(err.to_string().contains("panel-timing"), "{err}");
}

#[test]
fn the_bounded_read_keeps_a_file_up_to_its_limit_only() {
    let dir = folder("bounded");
    std::fs::create_dir_all(&dir).expect("the folder");
    let path = dir.join("value");
    std::fs::write(&path, [7u8; 8]).expect("a file");
    assert_eq!(read_bounded(&path, 8).expect("read"), Some(vec![7; 8]));
    assert_eq!(read_bounded(&path, 7).expect("read"), None);
    assert!(read_bounded(&dir.join("missing"), 8).is_err());
}

#[test]
fn a_group_with_a_child_node_fails() {
    for model in Model::PI {
        let mut tree = board_tree(model, BusFormat::Rgb666);
        let (group, _) = pins_node(model);
        let child = format!("{group}/more");
        tree.insert(&child, "brcm,pins", &be(&[0, 1]));
        let err = check_tree(&tree, model, BusFormat::Rgb666, &PANEL_15_KHZ).unwrap_err();
        assert_eq!(
            err,
            TreeMismatch::GroupChild {
                node: group.to_owned(),
                child,
            },
            "{model:?}"
        );
    }
}

#[test]
fn a_group_with_another_mux_or_pull_property_fails() {
    for (model, property) in [
        (Model::Pi3, "brcm,pull"),
        (Model::Pi4, "pins"),
        (Model::Pi5, "brcm,function"),
        (Model::Pi5, "bias-pull-up"),
    ] {
        let mut tree = board_tree(model, BusFormat::Rgb666);
        let (group, _) = pins_node(model);
        tree.insert(group, property, &be(&[1]));
        let err = check_tree(&tree, model, BusFormat::Rgb666, &PANEL_15_KHZ).unwrap_err();
        assert_eq!(
            err,
            TreeMismatch::GroupProperty {
                node: group.to_owned(),
                property: property.to_owned(),
            },
            "{model:?} {property}"
        );
    }
}

#[test]
fn the_function_of_a_pi_3_and_4_group_is_alt2_in_one_cell_or_one_per_pin() {
    for model in [Model::Pi3, Model::Pi4] {
        let (group, _) = pins_node(model);
        let pins = BusFormat::Rgb666.pins().len();
        let per_pin = vec![6; pins];
        let mut tree = board_tree(model, BusFormat::Rgb666);
        tree.insert(group, "brcm,function", &be(&per_pin));
        assert_eq!(
            check_tree(&tree, model, BusFormat::Rgb666, &PANEL_15_KHZ).map(|_| ()),
            Ok(()),
            "{model:?}"
        );
        for (cells, found) in [
            (vec![4], vec!["4"]),
            (vec![6, 6], vec!["6", "6"]),
            (vec![], vec![]),
        ] {
            tree.insert(group, "brcm,function", &be(&cells));
            let err = check_tree(&tree, model, BusFormat::Rgb666, &PANEL_15_KHZ).unwrap_err();
            assert_eq!(
                err,
                TreeMismatch::Function {
                    node: group.to_owned(),
                    property: "brcm,function",
                    found: found.into_iter().map(str::to_owned).collect(),
                    wanted: "6, ALT2",
                },
                "{model:?} {cells:?}"
            );
        }
        let mut tree = board_tree(model, BusFormat::Rgb666);
        let mut props = tree.nodes.get(group).cloned().expect("the group");
        props.remove("brcm,function");
        tree.nodes.insert(group.to_owned(), props);
        let err = check_tree(&tree, model, BusFormat::Rgb666, &PANEL_15_KHZ).unwrap_err();
        assert!(matches!(err, TreeMismatch::Function { .. }), "{err:?}");
    }
}

#[test]
fn the_function_of_a_pi_5_group_is_dpi() {
    let (group, _) = pins_node(Model::Pi5);
    for value in [text("gpio"), text("dpi\0dpi"), b"dpi".to_vec()] {
        let mut tree = board_tree(Model::Pi5, BusFormat::Rgb666);
        tree.insert(group, "function", &value);
        let err = check_tree(&tree, Model::Pi5, BusFormat::Rgb666, &PANEL_15_KHZ).unwrap_err();
        assert!(
            matches!(
                &err,
                TreeMismatch::Function {
                    property: "function",
                    ..
                }
            ),
            "{value:?}: {err:?}"
        );
    }
}

#[test]
fn a_linux_phandle_counts_for_the_pin_group() {
    let model = Model::Pi4;
    let mut tree = board_tree(model, BusFormat::Rgb666);
    tree.insert(
        "/soc/gpio@7e200000/other",
        "linux,phandle",
        &be(&[PHANDLE_OF_GROUP]),
    );
    let err = check_tree(&tree, model, BusFormat::Rgb666, &PANEL_15_KHZ).unwrap_err();
    assert_eq!(
        err,
        TreeMismatch::PinGroup {
            phandle: PHANDLE_OF_GROUP,
            count: 2,
        }
    );
    let (group, _) = pins_node(model);
    let mut tree = board_tree(model, BusFormat::Rgb666);
    tree.insert(group, "linux,phandle", &be(&[PHANDLE_OF_GROUP]));
    assert_eq!(
        check_tree(&tree, model, BusFormat::Rgb666, &PANEL_15_KHZ).map(|_| ()),
        Ok(()),
        "both properties on one node count once"
    );
}

#[test]
fn the_endpoint_of_the_dpi_must_lead_to_the_checked_panel() {
    for model in Model::PI {
        let dpi = match model {
            Model::Pi5 => "/axi/pcie@120000/rp1/dpi@110000",
            _ => "/soc/dpi@7e208000",
        };
        let node = format!("{dpi}/port/endpoint");
        let mut tree = board_tree(model, BusFormat::Rgb666);
        tree.insert("/other/port/endpoint", "phandle", &be(&[0x99]));
        tree.insert(&node, "remote-endpoint", &be(&[0x99]));
        let err = check_tree(&tree, model, BusFormat::Rgb666, &PANEL_15_KHZ).unwrap_err();
        assert_eq!(
            err,
            TreeMismatch::Endpoint {
                node: node.clone(),
                found: Some("/other/port/endpoint".to_owned()),
                panel: "/panel".to_owned(),
            },
            "{model:?}"
        );
        let mut tree = board_tree(model, BusFormat::Rgb666);
        let mut props = tree.nodes.get(&node).cloned().expect("the endpoint");
        props.remove("remote-endpoint");
        tree.nodes.insert(node.clone(), props);
        let err = check_tree(&tree, model, BusFormat::Rgb666, &PANEL_15_KHZ).unwrap_err();
        assert!(
            matches!(&err, TreeMismatch::Endpoint { found: None, .. }),
            "{model:?}: {err:?}"
        );
    }
    assert_ne!(PHANDLE_OF_DPI_OUT, PHANDLE_OF_PANEL_IN);
}

#[test]
fn a_tree_that_passes_gives_the_node_the_pins_and_the_bus_format() {
    for model in Model::PI {
        let bus = BusFormat::Rgb666;
        let shown = check_tree(&board_tree(model, bus), model, bus, &PANEL_15_KHZ)
            .expect("the board tree passes");
        assert!(!shown.dpi_node.is_empty(), "{model:?}");
        assert_eq!(shown.pins, bus.pins(), "{model:?}");
        assert_eq!(shown.bus_format, bus.media_bus_code(), "{model:?}");
    }
}
