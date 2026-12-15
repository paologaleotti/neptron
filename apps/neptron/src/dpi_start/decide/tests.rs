use neptron_platform::{Connector, ConnectorStatus, Gpu};
use neptron_video::ClockParent;

use super::*;
use crate::dpi_start::clocks::dpi_clock_parents;
use crate::dpi_start::fixtures::board_tree;
use crate::presets::Presets;
use crate::video_output::{BusFormat, MonitorAnswer, NoScreenType};
use crate::video_restart::RuleOutput;

fn gpu(card: &str, driver: &str, compatible: &str) -> Gpu {
    Gpu {
        card: card.to_owned(),
        driver: Some(driver.to_owned()),
        pci_id: None,
        of_compatible: vec![compatible.to_owned()],
    }
}

fn connector(card: &str, name: &str) -> Connector {
    Connector {
        card: card.to_owned(),
        name: name.to_owned(),
        kind: name
            .rsplit_once('-')
            .map_or(name, |(kind, _)| kind)
            .to_owned(),
        status: ConnectorStatus::Unknown,
        edid: None,
    }
}

/// The cards of a Pi 3 or 4 with a board: one vc4 card with HDMI and the
/// DPI connector, and the GPU compatible string of `compatible`.
fn vc4(compatible: &str) -> Platform {
    Platform {
        gpus: vec![gpu("card0", "vc4-drm", compatible)],
        connectors: vec![connector("card0", "DPI-1"), connector("card0", "HDMI-A-1")],
    }
}

/// The cards of a Pi 5 with a board, and the composite card when
/// `composite` is true.
fn pi5(composite: bool) -> Platform {
    let mut platform = Platform {
        gpus: vec![
            gpu("card1", "vc4-drm", "brcm,bcm2712-vc6"),
            gpu("card2", "drm-rp1-dpi", "raspberrypi,rp1dpi"),
        ],
        connectors: vec![connector("card1", "HDMI-A-1"), connector("card2", "DPI-1")],
    };
    if composite {
        platform
            .gpus
            .push(gpu("card3", PI5_COMPOSITE_DRIVER, "raspberrypi,rp1-vec"));
        platform.connectors.push(connector("card3", "Composite-1"));
    }
    platform
}

fn pi3_clocks() -> Result<ClockRead, ClockReadError> {
    Ok(ClockRead {
        parents: dpi_clock_parents(Model::Pi3)
            .iter()
            .zip([19_200_000, 0, 1_000_000_000, 500_000_000, 0])
            .map(|(name, rate_hz)| ClockParent {
                name: (*name).to_owned(),
                rate_hz,
            })
            .collect(),
        current: "osc".to_owned(),
        current_rate_hz: 6_400_000,
    })
}

fn no_clocks() -> Result<ClockRead, ClockReadError> {
    Err(ClockReadError::Read {
        path: "/sys/kernel/debug/clk/osc/clk_rate".into(),
        error: "No such file or directory".to_owned(),
    })
}

/// The crystal of `model` as its device tree gives it: 19.2 MHz on a Pi
/// 3, 54 MHz on a Pi 4. Every other model has no `osc` of the cprman.
fn crystal_of(model: Model) -> Result<u64, ClockReadError> {
    match model {
        Model::Pi3 => Ok(19_200_000),
        Model::Pi4 => Ok(54_000_000),
        Model::Pi5 | Model::Pc | Model::OtherArm => Err(no_crystal()),
    }
}

/// The shipped presets of `data/monitors`.
fn shipped_presets() -> Presets {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/monitors");
    Presets::load(&dir).expect("the monitor folder").0
}

fn no_crystal() -> ClockReadError {
    ClockReadError::Read {
        path: "/sys/kernel/debug/clk/osc/clk_rate".into(),
        error: "No such file or directory".to_owned(),
    }
}

/// The check of `board` on `model` with `platform`, the built-in table,
/// the tree of the board on the model, `clocks`, and the crystal of the
/// model.
fn check_on(
    model: Model,
    board: Board,
    platform: &Platform,
    clocks: &Result<ClockRead, ClockReadError>,
) -> Result<DpiOpen, DpiRefusal> {
    check_with_crystal(model, board, platform, clocks, &crystal_of(model))
}

/// [`check_on`] with the crystal read `crystal`.
fn check_with_crystal(
    model: Model,
    board: Board,
    platform: &Platform,
    clocks: &Result<ClockRead, ClockReadError>,
    crystal: &Result<u64, ClockReadError>,
) -> Result<DpiOpen, DpiRefusal> {
    let matrix = Matrix::builtin().expect("the table");
    let tree = Ok(board_tree(model, board.preset().bus));
    check(&DpiFacts {
        model,
        board,
        answer: Some(MonitorAnswer::Khz15),
        platform,
        matrix: Some(&matrix),
        tree: &tree,
        clocks,
        crystal,
        presets: &shipped_presets(),
        stopped_before: false,
        clock_fault: false,
        power_failed: false,
    })
}

fn entry_caps(id: &str) -> GpuCaps {
    Matrix::builtin()
        .expect("the table")
        .entries()
        .iter()
        .find(|e| e.id == id)
        .expect("the entry")
        .caps
}

#[test]
fn a_pi_3_opens_the_dpi_with_the_grid_of_its_read() {
    let platform = vc4("brcm,bcm2835-vc4");
    let open = check_on(Model::Pi3, Board::Vga666, &platform, &pi3_clocks()).expect("open");
    assert_eq!(
        (open.card.as_str(), open.connector.as_str()),
        ("card0", "DPI-1")
    );
    let table = entry_caps("pi_vc4_dpi");
    let grid = open.caps.pclock_grid.expect("a grid");
    assert!(grid.clocks_khz().contains(&50_000), "list B: {grid:?}");
    assert_eq!(
        GpuCaps {
            pclock_grid: table.pclock_grid,
            ..open.caps
        },
        table
    );
    let open = check_on(Model::Pi3, Board::Vga666, &platform, &no_clocks()).expect("open");
    assert_eq!(open.caps, table, "list A only");
    assert!(
        open.log.iter().any(|l| l.contains("list A only")),
        "{:?}",
        open.log
    );
}

#[test]
fn a_pi_4_opens_the_dpi_with_the_grid_of_the_table() {
    for board in Board::ALL {
        // A read with list B parents does not change the grid of a Pi 4.
        let open =
            check_on(Model::Pi4, board, &vc4("brcm,bcm2711-vc5"), &pi3_clocks()).expect("open");
        assert_eq!(open.caps, entry_caps("pi4_vc4_dpi"), "{board:?}");
    }
}

#[test]
fn a_pi_4_with_the_entry_of_a_pi_3_does_not_open_the_dpi() {
    let err = check_on(
        Model::Pi4,
        Board::RgbPi,
        &vc4("brcm,bcm2835-vc4"),
        &no_clocks(),
    )
    .unwrap_err();
    assert_eq!(
        err,
        DpiRefusal::NoClockTable {
            model: Model::Pi4,
            entry: Some("pi_vc4_dpi".to_owned()),
            wanted: "pi4_vc4_dpi",
        }
    );
    assert_eq!(
        err.notice(RuleOutput::Hdmi),
        "NEPTRON cannot use the RGB board on this Pi model. This start uses HDMI."
    );
}

#[test]
fn the_notice_of_no_clock_table_names_the_output_of_the_rule() {
    let err = DpiRefusal::NoClockTable {
        model: Model::Pi4,
        entry: None,
        wanted: "pi4_vc4_dpi",
    };
    assert_eq!(
        err.notice(RuleOutput::Composite),
        "NEPTRON cannot use the RGB board on this Pi model. This start uses composite."
    );
    assert_eq!(
        err.notice(RuleOutput::Automatic),
        format!(
            "NEPTRON cannot use the RGB board on this Pi model. This start uses {}.",
            RuleOutput::Automatic.words()
        )
    );
}

#[test]
fn a_pi_3_with_no_table_or_no_entry_does_not_open_the_dpi() {
    let platform = vc4("brcm,bcm2835-vc4");
    let tree = Ok(board_tree(Model::Pi3, BusFormat::Rgb666));
    let clocks = pi3_clocks();
    let facts = DpiFacts {
        model: Model::Pi3,
        board: Board::Pi2Scart,
        answer: Some(MonitorAnswer::Khz15),
        platform: &platform,
        matrix: None,
        tree: &tree,
        clocks: &clocks,
        crystal: &crystal_of(Model::Pi4),
        presets: &shipped_presets(),
        stopped_before: false,
        clock_fault: false,
        power_failed: false,
    };
    assert_eq!(
        check(&facts),
        Err(DpiRefusal::NoClockTable {
            model: Model::Pi3,
            entry: None,
            wanted: "pi_vc4_dpi",
        })
    );
    let err = check_on(Model::Pi3, Board::Pi2Scart, &vc4("brcm,other"), &clocks).unwrap_err();
    assert!(
        matches!(err, DpiRefusal::NoClockTable { entry: None, .. }),
        "{err:?}"
    );
}

#[test]
fn another_arm_board_or_a_pc_with_a_dpi_connector_does_not_open_it() {
    let platform = vc4("brcm,bcm2835-vc4");
    for model in [Model::OtherArm, Model::Pc] {
        let err = check_on(model, Board::Vga666, &platform, &pi3_clocks()).unwrap_err();
        assert_eq!(err, DpiRefusal::NotAPi { model });
        assert_eq!(
            err.notice(RuleOutput::Automatic),
            "The video output did not change. This start uses the automatic output."
        );
    }
}

#[test]
fn no_dpi_connector_does_not_open_it() {
    let mut platform = vc4("brcm,bcm2711-vc5");
    platform.connectors.retain(|c| c.kind != DPI_KIND);
    assert_eq!(
        check_on(Model::Pi4, Board::Vga666, &platform, &no_clocks()),
        Err(DpiRefusal::NoConnector)
    );
}

#[test]
fn a_pi_5_opens_the_dpi_only_with_no_composite_card() {
    let open = check_on(Model::Pi5, Board::RgbPi, &pi5(false), &no_clocks()).expect("open");
    assert_eq!(
        (open.card.as_str(), open.connector.as_str()),
        ("card2", "DPI-1")
    );
    assert_eq!(open.caps, entry_caps("pi5_rp1_dpi"));
    let err = check_on(Model::Pi5, Board::RgbPi, &pi5(true), &no_clocks()).unwrap_err();
    assert_eq!(
        err,
        DpiRefusal::CompositeCard {
            card: "card3".to_owned()
        }
    );
    assert_eq!(
        err.notice(RuleOutput::Automatic),
        "The video output did not change. This start uses the automatic output."
    );
}

#[test]
fn a_tree_that_does_not_show_the_board_or_cannot_be_read_does_not_open_the_dpi() {
    let matrix = Matrix::builtin().expect("the table");
    let platform = vc4("brcm,bcm2711-vc5");
    let clocks = no_clocks();
    let other = Ok(board_tree(Model::Pi4, BusFormat::Rgb666Padhi));
    let facts = DpiFacts {
        model: Model::Pi4,
        board: Board::Vga666,
        answer: Some(MonitorAnswer::Khz15),
        platform: &platform,
        matrix: Some(&matrix),
        tree: &other,
        clocks: &clocks,
        crystal: &crystal_of(Model::Pi4),
        presets: &shipped_presets(),
        stopped_before: false,
        clock_fault: false,
        power_failed: false,
    };
    assert!(
        matches!(
            check(&facts),
            Err(DpiRefusal::Tree(TreeMismatch::Pins { .. }))
        ),
        "the tree of an RGB-Pi under a VGA666 choice"
    );
    let unread = Err("/proc/device-tree: Permission denied".to_owned());
    let facts = DpiFacts {
        tree: &unread,
        ..facts
    };
    let err = check(&facts).unwrap_err();
    assert_eq!(
        err.to_string(),
        "the device tree cannot be read: /proc/device-tree: Permission denied"
    );
    assert_eq!(
        err.notice(RuleOutput::Hdmi),
        "The video output did not change. This start uses HDMI."
    );
}

#[test]
fn the_caps_of_a_board_run_come_from_the_check_cut_to_the_buffers() {
    let open = check_on(
        Model::Pi3,
        Board::Vga666,
        &vc4("brcm,bcm2835-vc4"),
        &pi3_clocks(),
    )
    .expect("open");
    let backend = GpuCaps {
        pclock_max_hz: 600_000_000,
        pclock_grid: None,
        interlace: true,
        max_width: 1024,
        max_height: 4096,
        ..open.caps
    };
    let caps = board_caps(&backend, &open);
    assert_eq!(
        caps,
        GpuCaps {
            max_width: 1024,
            max_height: open.caps.max_height,
            ..open.caps
        }
    );
    assert!(caps.pclock_grid.is_some());
}

#[test]
fn a_crystal_off_the_rate_of_the_table_refuses_the_dpi() {
    let pi3 = vc4("brcm,bcm2835-vc4");
    let pi4 = vc4("brcm,bcm2711-vc5");
    let clocks = pi3_clocks();
    let on = |model, platform, crystal: Result<u64, ClockReadError>| {
        check_with_crystal(model, Board::Vga666, platform, &clocks, &crystal)
    };
    assert_eq!(
        on(Model::Pi3, &pi3, Ok(19_000_000)),
        Err(DpiRefusal::Crystal {
            read_hz: 19_000_000,
            table_hz: 19_200_000,
        })
    );
    assert_eq!(
        on(Model::Pi4, &pi4, Ok(19_200_000)),
        Err(DpiRefusal::Crystal {
            read_hz: 19_200_000,
            table_hz: 54_000_000,
        })
    );
    assert!(on(Model::Pi4, &pi4, Ok(54_000_000)).is_ok());
    assert!(on(Model::Pi3, &pi3, Ok(19_200_000)).is_ok());
    let err = DpiRefusal::Crystal {
        read_hz: 19_000_000,
        table_hz: 19_200_000,
    };
    assert_eq!(
        err.notice(RuleOutput::Hdmi),
        "The video output did not change. This start uses HDMI."
    );
}

#[test]
fn a_crystal_that_cannot_be_read_refuses_the_dpi_of_a_pi_3_and_4() {
    for (model, platform) in [
        (Model::Pi3, vc4("brcm,bcm2835-vc4")),
        (Model::Pi4, vc4("brcm,bcm2711-vc5")),
    ] {
        let refused = check_with_crystal(
            model,
            Board::Vga666,
            &platform,
            &pi3_clocks(),
            &Err(no_crystal()),
        );
        assert_eq!(
            refused,
            Err(DpiRefusal::CrystalUnread(no_crystal().to_string())),
            "{model:?}"
        );
    }
}

#[test]
fn the_crystal_is_read_alone_so_a_failed_parent_read_still_compares_it() {
    let pi4 = vc4("brcm,bcm2711-vc5");
    let refused = check_with_crystal(Model::Pi4, Board::Vga666, &pi4, &no_clocks(), &Ok(1));
    assert!(
        matches!(refused, Err(DpiRefusal::Crystal { read_hz: 1, .. })),
        "{refused:?}"
    );
    assert!(
        check_on(Model::Pi4, Board::Vga666, &pi4, &no_clocks()).is_ok(),
        "the grid of a Pi 4 needs no parent read"
    );
}

#[test]
fn a_pi_5_has_no_grid_so_its_crystal_is_not_compared() {
    let open = check_with_crystal(
        Model::Pi5,
        Board::Vga666,
        &pi5(false),
        &no_clocks(),
        &Err(no_crystal()),
    );
    assert!(open.is_ok(), "{open:?}");
}

#[test]
fn a_board_choice_with_no_answer_is_refused() {
    let matrix = Matrix::builtin().expect("the table");
    let platform = vc4("brcm,bcm2711-vc5");
    let tree = Ok(board_tree(Model::Pi4, BusFormat::Rgb666));
    let clocks = no_clocks();
    let facts = DpiFacts {
        model: Model::Pi4,
        board: Board::Vga666,
        answer: None,
        platform: &platform,
        matrix: Some(&matrix),
        tree: &tree,
        clocks: &clocks,
        crystal: &crystal_of(Model::Pi4),
        presets: &shipped_presets(),
        stopped_before: false,
        clock_fault: false,
        power_failed: false,
    };
    assert_eq!(check(&facts), Err(DpiRefusal::NoAnswer));
}

#[test]
fn the_tree_must_have_the_timing_of_the_answer() {
    let matrix = Matrix::builtin().expect("the table");
    let platform = vc4("brcm,bcm2711-vc5");
    let tree = Ok(board_tree(Model::Pi4, BusFormat::Rgb666));
    let clocks = no_clocks();
    let crystal = crystal_of(Model::Pi4);
    let presets = shipped_presets();
    let facts = |answer| DpiFacts {
        model: Model::Pi4,
        board: Board::Vga666,
        answer: Some(answer),
        platform: &platform,
        matrix: Some(&matrix),
        tree: &tree,
        clocks: &clocks,
        crystal: &crystal,
        presets: &presets,
        stopped_before: false,
        clock_fault: false,
        power_failed: false,
    };
    assert!(check(&facts(MonitorAnswer::Khz15)).is_ok());
    assert!(
        check(&facts(MonitorAnswer::Khz15And31)).is_ok(),
        "the 15 kHz timing"
    );
    assert!(matches!(
        check(&facts(MonitorAnswer::Khz31)),
        Err(DpiRefusal::Tree(TreeMismatch::Timing { .. }))
    ));
}

#[test]
fn an_answer_whose_default_preset_is_missing_or_of_another_class_is_refused() {
    let matrix = Matrix::builtin().expect("the table");
    let platform = vc4("brcm,bcm2711-vc5");
    let tree = Ok(board_tree(Model::Pi4, BusFormat::Rgb666));
    let clocks = no_clocks();
    let crystal = crystal_of(Model::Pi4);
    let empty = Presets::default();
    let facts = DpiFacts {
        model: Model::Pi4,
        board: Board::Vga666,
        answer: Some(MonitorAnswer::Khz31),
        platform: &platform,
        matrix: Some(&matrix),
        tree: &tree,
        clocks: &clocks,
        crystal: &crystal,
        presets: &empty,
        stopped_before: false,
        clock_fault: false,
        power_failed: false,
    };
    let refusal = check(&facts).expect_err("no preset");
    assert_eq!(
        refusal,
        DpiRefusal::ScreenType(NoScreenType {
            answer: MonitorAnswer::Khz31,
            preset: "pc_31_120",
        })
    );
    assert_eq!(
        refusal.notice(RuleOutput::Hdmi),
        "NEPTRON has no screen type for a 31 kHz screen, so it cannot use the RGB board. This start uses HDMI."
    );
    let wrong = presets_with_id_of("generic_15", "pc_31_120");
    let refusal = check(&DpiFacts {
        presets: &wrong,
        ..facts
    })
    .expect_err("a 15 kHz preset under the id of a 31 kHz one");
    assert!(matches!(refusal, DpiRefusal::ScreenType(_)), "{refusal:?}");
}

/// Presets of one file: the shipped preset `source` under the id `id`.
fn presets_with_id_of(source: &str, id: &str) -> Presets {
    let shipped = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/monitors");
    let text = std::fs::read_to_string(shipped.join(format!("{source}.toml"))).expect("a preset");
    let dir = std::env::temp_dir().join(format!("neptron-presets-{}-{id}", std::process::id()));
    // A leftover of an earlier run with the same process id; absence is fine.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the folder");
    let text = text.replace(&format!("id = \"{source}\""), &format!("id = \"{id}\""));
    std::fs::write(dir.join(format!("{id}.toml")), text).expect("the preset");
    let (presets, issues) = Presets::load(&dir).expect("the folder");
    assert!(issues.is_empty(), "{issues:?}");
    assert!(presets.get(id).is_some(), "the preset loads under {id}");
    presets
}

#[test]
fn a_stop_of_an_earlier_run_of_this_boot_refuses_the_dpi() {
    let matrix = Matrix::builtin().expect("the table");
    let platform = vc4("brcm,bcm2711-vc5");
    let tree = Ok(board_tree(Model::Pi4, BusFormat::Rgb666));
    let clocks = no_clocks();
    let crystal = crystal_of(Model::Pi4);
    let presets = shipped_presets();
    let facts = DpiFacts {
        model: Model::Pi4,
        board: Board::Vga666,
        answer: Some(MonitorAnswer::Khz15),
        platform: &platform,
        matrix: Some(&matrix),
        tree: &tree,
        clocks: &clocks,
        crystal: &crystal,
        presets: &presets,
        stopped_before: false,
        clock_fault: false,
        power_failed: false,
    };
    assert!(check(&facts).is_ok());
    let refusal = check(&DpiFacts {
        stopped_before: true,
        ..facts
    })
    .expect_err("a stop of this boot");
    assert_eq!(refusal, DpiRefusal::StoppedBefore);
    assert_eq!(
        refusal.notice(RuleOutput::Hdmi),
        "The video output did not change. This start uses HDMI."
    );
}

#[test]
fn a_clock_fault_of_an_earlier_run_refuses_the_dpi_with_its_notice() {
    let matrix = Matrix::builtin().expect("the table");
    let platform = vc4("brcm,bcm2711-vc5");
    let tree = Ok(board_tree(Model::Pi4, BusFormat::Rgb666));
    let clocks = no_clocks();
    let crystal = crystal_of(Model::Pi4);
    let presets = shipped_presets();
    let facts = DpiFacts {
        model: Model::Pi4,
        board: Board::Vga666,
        answer: Some(MonitorAnswer::Khz15),
        platform: &platform,
        matrix: Some(&matrix),
        tree: &tree,
        clocks: &clocks,
        crystal: &crystal,
        presets: &presets,
        stopped_before: false,
        clock_fault: false,
        power_failed: false,
    };
    assert!(check(&facts).is_ok(), "the same facts open the DPI");
    let refusal = check(&DpiFacts {
        clock_fault: true,
        ..facts
    })
    .expect_err("a fault of this boot");
    assert_eq!(refusal, DpiRefusal::ClockFault);
    assert_eq!(
        refusal.notice(RuleOutput::Hdmi),
        "NEPTRON turned the RGB board off: its signal timing was wrong. Until you restart, the video output is HDMI."
    );
}

#[test]
fn a_failed_power_off_of_the_run_before_refuses_the_dpi_with_its_notice() {
    let matrix = Matrix::builtin().expect("the table");
    let platform = vc4("brcm,bcm2711-vc5");
    let tree = Ok(board_tree(Model::Pi4, BusFormat::Rgb666));
    let clocks = no_clocks();
    let crystal = crystal_of(Model::Pi4);
    let presets = shipped_presets();
    let facts = DpiFacts {
        model: Model::Pi4,
        board: Board::Vga666,
        answer: Some(MonitorAnswer::Khz15),
        platform: &platform,
        matrix: Some(&matrix),
        tree: &tree,
        clocks: &clocks,
        crystal: &crystal,
        presets: &presets,
        stopped_before: false,
        clock_fault: false,
        power_failed: false,
    };
    assert!(check(&facts).is_ok(), "the same facts open the DPI");
    let refusal = check(&DpiFacts {
        power_failed: true,
        ..facts
    })
    .expect_err("a failed power-off");
    assert_eq!(refusal, DpiRefusal::PowerOffFailed);
    assert_eq!(
        refusal.notice(RuleOutput::Hdmi),
        "The RGB board had a fault and the Pi could not turn off. The board stays off until you restart. This start uses HDMI."
    );
    assert_eq!(
        check(&DpiFacts {
            power_failed: true,
            clock_fault: true,
            ..facts
        }),
        Err(DpiRefusal::ClockFault),
        "a record found needs no write again"
    );
}
