use neptron_platform::Matrix;

use super::*;

/// The rates of a Pi 3 as its kernel reports them, with the names of
/// `clk-bcm2835.c` and of the crystal node of `bcm283x.dtsi` (`osc`): the
/// crystal, PLLA off, PLLC, PLLD at 500 MHz and HDMI off.
const PI3_RATES: [(&str, &str); 5] = [
    ("osc", "19200000\n"),
    ("plla_per", "0\n"),
    ("pllc_per", "1000000000\n"),
    ("plld_per", "500000000\n"),
    ("pllh_aux", "0\n"),
];

fn entry_caps(id: &str) -> GpuCaps {
    Matrix::builtin()
        .expect("the table")
        .entries()
        .iter()
        .find(|e| e.id == id)
        .expect("the entry")
        .caps
}

/// A new empty folder for one test.
fn folder(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("neptron-dpi-clocks-{}-{name}", std::process::id()));
    // A leftover of an earlier run with the same process id; absence is fine.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the folder");
    dir
}

/// The rate of the DPI clock in the folders of the tests, in hertz.
const DPI_RATE_HZ: u64 = 6_400_000;

/// Writes a clock folder of `debugfs` with `rates` and the DPI parent
/// `parent`, at [`DPI_RATE_HZ`].
fn clock_folder(name: &str, rates: &[(&str, &str)], parent: &str) -> PathBuf {
    let dir = folder(name);
    for (clock, rate) in rates {
        std::fs::create_dir_all(dir.join(clock)).expect("a clock");
        std::fs::write(dir.join(clock).join("clk_rate"), rate).expect("a rate");
    }
    std::fs::create_dir_all(dir.join(DPI_CLOCK)).expect("the DPI clock");
    std::fs::write(dir.join(DPI_CLOCK).join("clk_parent"), parent).expect("the parent");
    std::fs::write(
        dir.join(DPI_CLOCK).join("clk_rate"),
        format!("{DPI_RATE_HZ}\n"),
    )
    .expect("the DPI rate");
    dir
}

/// The rates of a Pi 4: the BCM2711 registers no PLLH, so its folder has
/// no `pllh_aux`.
const PI4_RATES: [(&str, &str); 4] = [
    ("osc", "54000000\n"),
    ("plla_per", "0\n"),
    ("pllc_per", "1000000000\n"),
    ("plld_per", "750000000\n"),
];

fn pi3_read(plld_hz: u64, current: &str) -> ClockRead {
    ClockRead {
        parents: dpi_clock_parents(Model::Pi3)
            .iter()
            .zip([19_200_000, 0, 1_000_000_000, plld_hz, 0])
            .map(|(name, rate_hz)| ClockParent {
                name: (*name).to_owned(),
                rate_hz,
            })
            .collect(),
        current: current.to_owned(),
        current_rate_hz: DPI_RATE_HZ,
    }
}

#[test]
fn the_read_of_a_pi_3_folder_gives_the_rates_in_the_order_of_the_mux() {
    let dir = clock_folder("pi3", &PI3_RATES, "osc\n");
    assert_eq!(
        read_clock_parents(&dir, Model::Pi3),
        Ok(pi3_read(500_000_000, "osc"))
    );
}

#[test]
fn the_read_of_a_pi_4_folder_has_no_pllh_aux() {
    let dir = clock_folder("pi4", &PI4_RATES, "osc\n");
    let read = read_clock_parents(&dir, Model::Pi4).expect("a Pi 4 folder");
    let names: Vec<&str> = read.parents.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["osc", "plla_per", "pllc_per", "plld_per"]);
    assert_eq!(read.parents[0].rate_hz, 54_000_000);
    assert_eq!(read.current, "osc");
}

#[test]
fn only_a_pi_3_and_a_pi_4_have_the_parents_of_a_dpi_clock_of_the_cprman() {
    assert_eq!(
        dpi_clock_parents(Model::Pi3),
        ["osc", "plla_per", "pllc_per", "plld_per", "pllh_aux"]
    );
    assert_eq!(
        dpi_clock_parents(Model::Pi4),
        ["osc", "plla_per", "pllc_per", "plld_per"]
    );
    for model in [Model::Pi5, Model::Pc, Model::OtherArm] {
        assert!(dpi_clock_parents(model).is_empty(), "{model:?}");
    }
}

#[test]
fn the_crystal_read_gives_the_rate_of_osc_alone() {
    let dir = folder("crystal");
    std::fs::create_dir_all(dir.join("osc")).expect("the crystal");
    std::fs::write(dir.join("osc").join("clk_rate"), "54000000\n").expect("a rate");
    assert_eq!(read_crystal(&dir), Ok(54_000_000));
    let err = read_crystal(&folder("no-crystal")).expect_err("no osc");
    assert!(
        matches!(&err, ClockReadError::Read { path, .. } if path.ends_with("osc/clk_rate")),
        "{err:?}"
    );
}

#[test]
fn a_missing_parent_and_a_bad_rate_are_errors() {
    let dir = clock_folder("missing", &PI3_RATES[..4], "osc\n");
    assert!(matches!(
        read_clock_parents(&dir, Model::Pi3),
        Err(ClockReadError::Read { path, .. }) if path.ends_with("pllh_aux/clk_rate")
    ));
    let mut rates = PI3_RATES;
    rates[3] = ("plld_per", "500 MHz\n");
    let dir = clock_folder("rate", &rates, "osc\n");
    assert!(matches!(
        read_clock_parents(&dir, Model::Pi3),
        Err(ClockReadError::Rate { text, .. }) if text == "500 MHz"
    ));
    let err = read_clock_parents(&folder("empty").join("none"), Model::Pi3).unwrap_err();
    assert!(err.to_string().starts_with("cannot read "), "{err}");
}

/// `current_parent_show` of the pinned `clk.c` prints the name only when
/// the clock has a parent: an orphan gives an empty `clk_parent`.
#[test]
fn an_empty_dpi_parent_is_a_clock_with_no_parent_now() {
    let dir = clock_folder("orphan", &PI3_RATES, "\n");
    assert_eq!(
        read_clock_parents(&dir, Model::Pi3),
        Ok(pi3_read(500_000_000, ""))
    );
}

#[test]
fn a_pi_3_with_plld_at_500_mhz_adds_list_b_to_the_grid() {
    let caps = entry_caps("pi_vc4_dpi");
    let list_a = caps.pclock_grid.expect("a grid").clocks_khz().to_vec();
    let (board, line) = board_grid(Model::Pi3, caps, &Ok(pi3_read(500_000_000, "osc")));
    let clocks = board.pclock_grid.expect("a grid").clocks_khz().to_vec();
    assert!(list_a.iter().all(|c| clocks.contains(c)), "{clocks:?}");
    assert!(clocks.contains(&50_000), "500 MHz / 10: {clocks:?}");
    assert!(
        clocks
            .iter()
            .all(|c| u64::from(*c) * 1_000 <= u64::from(caps.pclock_max_hz)),
        "{clocks:?}"
    );
    assert!(clocks.len() > list_a.len());
    assert!(line.starts_with("list A and list B"), "{line}");
    assert_eq!(
        GpuCaps {
            pclock_grid: caps.pclock_grid,
            ..board
        },
        caps,
        "only the grid changes"
    );
}

#[test]
fn a_pi_3_keeps_list_a_with_the_reason_in_the_log() {
    let caps = entry_caps("pi_vc4_dpi");
    for (read, reason) in [
        (
            Ok(pi3_read(500_000_000, "pllc_per")),
            "the DPI clock runs from pllc_per",
        ),
        (
            Ok(pi3_read(499_000_000, "osc")),
            "plld_per runs at 499000000 Hz",
        ),
        (
            Err(ClockReadError::Read {
                path: PathBuf::from("/sys/kernel/debug/clk/osc/clk_rate"),
                error: "No such file or directory".to_owned(),
            }),
            "cannot read /sys/kernel/debug/clk/osc/clk_rate",
        ),
    ] {
        let (board, line) = board_grid(Model::Pi3, caps, &read);
        assert_eq!(board, caps, "{line}");
        assert!(line.starts_with("list A only: "), "{line}");
        assert!(line.contains(reason), "{line}");
    }
}

#[test]
fn a_pi_4_and_an_output_with_no_grid_keep_the_caps_of_the_table() {
    let read = Ok(pi3_read(500_000_000, "osc"));
    let caps = entry_caps("pi4_vc4_dpi");
    assert_eq!(board_grid(Model::Pi4, caps, &read).0, caps);
    let caps = entry_caps("pi5_rp1_dpi");
    assert_eq!(board_grid(Model::Pi5, caps, &read).0, caps);
    assert_eq!(board_grid(Model::Pi3, caps, &read).0, caps);
}
