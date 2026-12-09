use std::fs;
use std::path::PathBuf;

use super::*;

/// The root `compatible` of each device tree that the image ships, with
/// the model it must give.
const SHIPPED: [(&[u8], Model); 7] = [
    (
        include_bytes!("../../../tests/fixtures/compatible/bcm2710-rpi-3-b"),
        Model::Pi3,
    ),
    (
        include_bytes!("../../../tests/fixtures/compatible/bcm2710-rpi-3-b-plus"),
        Model::Pi3,
    ),
    (
        include_bytes!("../../../tests/fixtures/compatible/bcm2710-rpi-zero-2-w"),
        Model::OtherArm,
    ),
    (
        include_bytes!("../../../tests/fixtures/compatible/bcm2711-rpi-4-b"),
        Model::Pi4,
    ),
    (
        include_bytes!("../../../tests/fixtures/compatible/bcm2712-rpi-5-b"),
        Model::Pi5,
    ),
    (
        include_bytes!("../../../tests/fixtures/compatible/bcm2712d0-rpi-5-b"),
        Model::Pi5,
    ),
    (
        include_bytes!("../../../tests/fixtures/compatible/bcm2712-d-rpi-5-b"),
        Model::Pi5,
    ),
];

fn folder(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("neptron-video-facts-{name}-{}", std::process::id()));
    // A leftover of an earlier run with the same process id; absence is fine.
    let _ = fs::remove_dir_all(&dir);
    dir
}

#[test]
fn each_shipped_device_tree_gives_its_model() {
    for (bytes, model) in SHIPPED {
        assert_eq!(
            Model::of_compatible(bytes),
            model,
            "{:?}",
            String::from_utf8_lossy(bytes)
        );
    }
}

#[test]
fn the_qemu_virt_board_is_another_arm_board() {
    let virt = include_bytes!("../../../tests/fixtures/compatible/qemu-virt");
    assert_eq!(Model::of_compatible(virt), Model::OtherArm);
}

#[test]
fn the_first_row_of_the_table_wins_whatever_the_order_of_the_strings() {
    assert_eq!(
        Model::of_compatible(b"brcm,bcm2711\0raspberrypi,4-model-b\0"),
        Model::Pi4
    );
    assert_eq!(
        Model::of_compatible(b"vendor,board\0brcm,bcm2712\0raspberrypi,5-model-b\0"),
        Model::Pi5
    );
}

#[test]
fn a_string_is_matched_whole_and_never_as_a_prefix() {
    assert_eq!(
        Model::of_compatible(b"raspberrypi,3-model-b-plu\0"),
        Model::OtherArm
    );
    assert_eq!(
        Model::of_compatible(b"raspberrypi,3-model\0"),
        Model::OtherArm
    );
    assert_eq!(Model::of_compatible(b"brcm,bcm2837\0"), Model::OtherArm);
}

#[test]
fn an_empty_file_is_another_arm_board() {
    assert_eq!(Model::of_compatible(b""), Model::OtherArm);
}

#[test]
fn a_last_string_with_no_nul_is_cut_and_does_not_count() {
    assert_eq!(
        Model::of_compatible(b"raspberrypi,4-model-b"),
        Model::OtherArm
    );
    assert_eq!(
        Model::of_compatible(b"raspberrypi,4-model-b\0brcm,bcm27"),
        Model::Pi4
    );
}

#[test]
fn a_machine_with_no_device_tree_is_a_pc() {
    let dir = folder("none");
    assert_eq!(Model::read(&dir.join("device-tree")), Model::Pc);
}

#[test]
fn a_device_tree_is_read_from_its_compatible_file() {
    let dir = folder("read");
    fs::create_dir_all(&dir).expect("the folder");
    assert_eq!(Model::read(&dir), Model::OtherArm, "no compatible file");
    fs::write(dir.join(COMPATIBLE_FILE), SHIPPED[3].0).expect("compatible");
    assert_eq!(Model::read(&dir), Model::Pi4);
    // The folder is the test's own; a failed removal leaves a temp folder.
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_names_of_a_pi_are_fixed_per_model() {
    assert_eq!(Model::Pi3.pi_connectors(), ["HDMI-A-1", "Composite-1"]);
    for model in [Model::Pi4, Model::Pi5] {
        assert_eq!(
            model.pi_connectors(),
            ["HDMI-A-1", "HDMI-A-2", "Composite-1"]
        );
    }
    assert!(Model::Pc.pi_connectors().is_empty());
    assert!(Model::OtherArm.pi_connectors().is_empty());
}

#[test]
fn the_cards_with_a_name_come_in_card_order() {
    let facts = MachineFacts::new(
        Model::Pc,
        vec![
            Card::new("card1", &["HDMI-A-1"]),
            Card::new("card0", &["HDMI-A-1", "DP-1"]),
        ],
    );
    assert_eq!(facts.cards_with("HDMI-A-1"), ["card1", "card0"]);
    assert_eq!(facts.cards_with("DP-1"), ["card0"]);
    assert!(facts.cards_with("VGA-1").is_empty());
}

fn connector(card: &str, name: &str) -> neptron_platform::Connector {
    neptron_platform::Connector {
        card: card.to_owned(),
        name: name.to_owned(),
        kind: name.rsplit_once('-').map_or(name, |(k, _)| k).to_owned(),
        status: neptron_platform::ConnectorStatus::Unknown,
        edid: None,
    }
}

#[test]
fn the_cards_follow_the_order_of_the_launcher_and_drop_writeback() {
    let platform = Platform {
        gpus: Vec::new(),
        connectors: vec![
            connector("card0", "HDMI-A-1"),
            connector("card0", "Writeback-1"),
            connector("card1", "VGA-1"),
            connector("card2", "DP-1"),
        ],
    };
    let held = ["card1".to_owned(), "card0".to_owned()];
    let facts = MachineFacts::of_platform(Model::Pc, &platform, Some(&held), String::new());
    assert_eq!(
        facts.cards,
        [
            Card::new("card1", &["VGA-1"]),
            Card::new("card0", &["HDMI-A-1"])
        ],
        "a card that the launcher does not hold cannot open"
    );
    let all = MachineFacts::of_platform(Model::Pi4, &platform, None, "x".to_owned());
    assert_eq!(
        all.cards,
        [
            Card::new("card0", &["HDMI-A-1"]),
            Card::new("card1", &["VGA-1"]),
            Card::new("card2", &["DP-1"])
        ]
    );
    assert_eq!(all.include, "x");
    assert_eq!(all.model, Model::Pi4);
}
