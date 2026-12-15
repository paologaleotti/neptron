use super::*;

fn mode() -> Modeline {
    Modeline {
        pclock_hz: 6_400_000,
        hactive: 320,
        hsync_start: 332,
        hsync_end: 360,
        htotal: 407,
        vactive: 240,
        vsync_start: 243,
        vsync_end: 246,
        vtotal: 262,
        interlace: false,
        doublescan: false,
        hsync_positive: false,
        vsync_positive: false,
    }
}

fn board_start(model: Model, checked: Result<(String, TreeShown), String>) -> StartOutput {
    StartOutput {
        model,
        include: Some("dtoverlay=vc4-kms-dpi-generic\n".to_owned()),
        board: Some(BoardStart {
            board: Board::Vga666,
            checked,
        }),
        card: Some("card1".to_owned()),
        connector: "DPI-1".to_owned(),
    }
}

fn passed() -> Result<(String, TreeShown), String> {
    Ok((
        "pi4_vc4_dpi".to_owned(),
        TreeShown {
            dpi_node: "/soc/dpi@7e208000".to_owned(),
            pins: (2..=21).collect(),
            bus_format: 0x1009,
        },
    ))
}

#[test]
fn the_report_holds_the_start_facts_and_the_mode() {
    let start = board_start(Model::Pi4, passed());
    let report = report(&start, Some(mode()));
    assert_eq!(report.model, "pi4");
    let include = report.include.as_ref().expect("an include");
    assert_eq!(include.text, "dtoverlay=vc4-kms-dpi-generic\n");
    assert_eq!(include.sha256, crate::sha256::hex(include.text.as_bytes()));
    assert_eq!(include.sha256.len(), 64);
    let board = report.board.as_ref().expect("a board");
    assert_eq!(board.board, "vga666");
    assert_eq!(board.refusal, None);
    assert_eq!(board.caps_entry.as_deref(), Some("pi4_vc4_dpi"));
    assert_eq!(board.dpi_node.as_deref(), Some("/soc/dpi@7e208000"));
    assert_eq!(board.pins.first(), Some(&2));
    assert_eq!(board.bus_format, Some(0x1009));
    assert_eq!(report.card.as_deref(), Some("card1"));
    assert_eq!(report.connector.as_deref(), Some("DPI-1"));
    assert_eq!(report.mode, Some(mode()));
    assert_eq!(report.line_rate_mhz, Some(mode().line_rate_mhz()));
    assert_eq!(report.field_rate_mhz, Some(mode().field_rate_mhz()));
    assert_eq!(report.clock, None);
}

#[test]
fn a_refused_board_gives_its_refusal_and_no_read() {
    let start = board_start(
        Model::Pi4,
        Err("the device tree does not show the board".to_owned()),
    );
    let mut report = report(&start, None);
    let board = report.board.as_ref().expect("a board");
    assert_eq!(
        board.refusal.as_deref(),
        Some("the device tree does not show the board")
    );
    assert_eq!(board.caps_entry, None);
    assert!(board.pins.is_empty());
    assert_eq!(report.line_rate_mhz, None);
    assert_eq!(local_read(&report), LocalRead::Nothing);
    complete(
        &mut report,
        || panic!("no clock read with no board on the wire"),
        || panic!("no log read with no board on the wire"),
    );
    assert_eq!(report.clock, None);
}

#[test]
fn each_model_reads_what_its_board_needs() {
    for (model, read) in [
        (Model::Pi3, LocalRead::DpiClock),
        (Model::Pi4, LocalRead::DpiClock),
        (Model::Pi5, LocalRead::KernelLog),
    ] {
        assert_eq!(
            local_read(&report(&board_start(model, passed()), None)),
            read,
            "{model:?}"
        );
    }
    let pc = StartOutput {
        model: Model::Pc,
        include: None,
        board: None,
        card: Some("card0".to_owned()),
        connector: "HDMI-A-1".to_owned(),
    };
    let pc = report(&pc, Some(mode()));
    assert_eq!(pc.model, "pc");
    assert_eq!(pc.include, None);
    assert_eq!(pc.board, None);
    assert_eq!(local_read(&pc), LocalRead::Nothing);
}

#[test]
fn the_clock_read_goes_into_the_report_or_its_error() {
    let mut pi4 = report(&board_start(Model::Pi4, passed()), None);
    complete(
        &mut pi4,
        || {
            Ok(DpiClock {
                rate_hz: 6_400_000,
                parent: "osc".to_owned(),
            })
        },
        || panic!("no log read on a Pi 4"),
    );
    assert_eq!(
        pi4.clock,
        Some(ClockReadBack {
            rate_hz: 6_400_000,
            parent: "osc".to_owned()
        })
    );
    let mut failed = report(&board_start(Model::Pi3, passed()), None);
    complete(
        &mut failed,
        || Err("/sys/kernel/debug/clk/dpi/clk_rate: no such file".to_owned()),
        || panic!("no log read on a Pi 3"),
    );
    assert_eq!(failed.clock, None);
    assert_eq!(
        failed.clock_error.as_deref(),
        Some("/sys/kernel/debug/clk/dpi/clk_rate: no such file")
    );
}

#[test]
fn a_pi_5_takes_the_last_rp1_dpi_line_of_the_kernel_log() {
    let log = "[    2.0] rp1-dpi 1f000c0000.dpi: probe\n\
               [    3.1] usb 1-1: new device\n\
               [    9.5] rp1-dpi 1f000c0000.dpi: rp1dpi_hw_setup: in_fmt 0x1009, got 6400000 Hz \n\
               [   10.0] other driver\n";
    let mut pi5 = report(&board_start(Model::Pi5, passed()), None);
    complete(
        &mut pi5,
        || panic!("no clock read on a Pi 5"),
        || Ok(log.to_owned()),
    );
    assert_eq!(
        pi5.rp1_dpi.as_deref(),
        Some("[    9.5] rp1-dpi 1f000c0000.dpi: rp1dpi_hw_setup: in_fmt 0x1009, got 6400000 Hz")
    );
    assert_eq!(last_rp1_line("no line of it\n"), None);
    let mut no_log = report(&board_start(Model::Pi5, passed()), None);
    complete(
        &mut no_log,
        || panic!("no clock read on a Pi 5"),
        || Err("dmesg: not found".to_owned()),
    );
    assert_eq!(no_log.rp1_dpi, None);
    assert_eq!(no_log.kernel_log_error.as_deref(), Some("dmesg: not found"));
    assert_eq!(no_log.clock_error, None, "the clock is not read on a Pi 5");
}

#[test]
fn every_model_has_its_name() {
    let names: Vec<&str> = [
        Model::Pc,
        Model::Pi3,
        Model::Pi4,
        Model::Pi5,
        Model::OtherArm,
    ]
    .into_iter()
    .map(model_name)
    .collect();
    assert_eq!(names, ["pc", "pi3", "pi4", "pi5", "other_arm"]);
}
