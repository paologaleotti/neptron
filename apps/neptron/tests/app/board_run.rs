//! A run whose start checks open the `DPI` connector of a board: the
//! screen type stays inside the class of the answer of the board, and the
//! Interlace row reaches the policy and the validator with no restart.

use neptron::video_output::{
    Board, MachineFacts, Model, MonitorAnswer, VideoChoice, shown_screen_type, validate,
};
use neptron_library::MachineClass;
use neptron_types::Control;

use crate::rig::{Rig, in_child, test_name};

/// A Pi 4 whose `[video]` and boot include hold a VGA666 board on a
/// 15 kHz screen, with the start checks passed.
fn board_rig(dir: &std::path::Path) -> (Rig, String) {
    let mut rig = Rig::new(dir);
    rig.machine = Some(MachineClass::Pi4);
    rig.output = "HDMI-A-1".to_owned();
    rig.board = Some(MonitorAnswer::Khz15);
    std::fs::create_dir_all(&rig.paths.boot).expect("boot");
    std::fs::write(rig.paths.boot.join(neptron::pi_output::FIRMWARE_CONFIG), "")
        .expect("config.txt");
    let file = "[video]\noutput = \"vga666\"\nmonitor = \"15khz\"\n".to_owned();
    std::fs::write(rig.paths.boot_file(), &file).expect("neptron.toml");
    let board = VideoChoice::Board {
        board: Board::Vga666,
        monitor: Some(MonitorAnswer::Khz15),
    };
    let facts = MachineFacts::new(Model::Pi4, Vec::new());
    let include = validate(&board, &facts)
        .expect("valid")
        .include
        .expect("a Pi");
    std::fs::write(
        rig.paths.boot.join(neptron::boot_write::INCLUDE_FILE),
        include.text,
    )
    .expect("the include");
    (rig, file)
}

fn engine_interlace(rig: &mut Rig) -> bool {
    rig.shell()
        .engine()
        .expect("an engine")
        .odren()
        .caps()
        .interlace
}

/// Picks `value` on the Interlace row and waits for its line in
/// `neptron.toml`, then for the result of the writer thread, which comes
/// after the file: the run takes the value from that result.
fn pick_interlace(rig: &mut Rig, value: &str, line: &str, on: bool) {
    crate::tv::open_options(rig, "Interlace");
    assert_eq!(rig.screen(), "options");
    rig.focus(value);
    rig.tap(&[Control::A]);
    rig.until(600, "the write", |r| {
        std::fs::read_to_string(r.paths.boot_file()).is_ok_and(|t| t.contains(line))
    });
    rig.until(600, "the engine takes the value", |r| {
        engine_interlace(r) == on
    });
    for _ in 0..4 {
        rig.tap(&[Control::B]);
    }
}

#[test]
#[ignore = "tier 2"]
fn the_interlace_row_of_a_board_reaches_the_engine_with_no_restart() {
    let name = test_name(
        module_path!(),
        "the_interlace_row_of_a_board_reaches_the_engine_with_no_restart",
    );
    in_child(&name, |dir| {
        let (mut rig, _) = board_rig(dir);
        rig.boot(None);
        rig.frames(2);
        rig.until(600, "the scan", |r| {
            !r.shell().snapshot().systems.is_empty()
        });
        crate::tv::dismiss_notices(&mut rig);
        assert!(engine_interlace(&mut rig), "the row is On");
        pick_interlace(&mut rig, "Off", "interlace = false", false);
        pick_interlace(&mut rig, "On", "interlace = true", true);
        rig.finish();
    });
}

#[test]
#[ignore = "tier 2"]
fn a_board_run_uses_a_screen_type_inside_its_class_and_says_so() {
    let name = test_name(
        module_path!(),
        "a_board_run_uses_a_screen_type_inside_its_class_and_says_so",
    );
    in_child(&name, |dir| {
        let (mut rig, _) = board_rig(dir);
        crate::continued::set_monitor(&rig, "pc_31_120");
        rig.boot(None);
        rig.frames(2);
        let notices: Vec<String> = rig
            .shell()
            .snapshot()
            .notices
            .iter()
            .map(|n| n.text.clone())
            .collect();
        let expected = format!(
            "The screen type {} is not for a 15 kHz screen. This start uses {}.",
            shown_screen_type("pc_31_120"),
            shown_screen_type("generic_15")
        );
        assert!(notices.contains(&expected), "{notices:?}");
        let profile = rig
            .shell()
            .engine()
            .expect("an engine")
            .odren()
            .monitor()
            .profile()
            .id
            .clone();
        assert_eq!(profile, "generic_15");
        assert!(
            rig.state_file("config/global.toml").contains("pc_31_120"),
            "the setting stays in the file"
        );
        rig.finish();
    });
}

/// A data folder for the rig in `dir`: a link to each entry of the shipped
/// `data` folder, but `monitors`, a copy with no preset `missing`.
fn data_without_preset(dir: &std::path::Path, missing: &str) -> std::path::PathBuf {
    let shipped = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let data = dir.join("data-copy");
    let monitors = data.join("monitors");
    std::fs::create_dir_all(&monitors).expect("the monitors");
    for entry in std::fs::read_dir(&shipped).expect("the data folder") {
        let entry = entry.expect("an entry");
        if entry.file_name() != "monitors" {
            std::os::unix::fs::symlink(entry.path(), data.join(entry.file_name())).expect("a link");
        }
    }
    for entry in std::fs::read_dir(shipped.join("monitors")).expect("the presets") {
        let entry = entry.expect("a preset");
        if entry.file_name() != format!("{missing}.toml").as_str() {
            std::fs::copy(entry.path(), monitors.join(entry.file_name())).expect("a copy");
        }
    }
    data
}

#[test]
fn a_board_run_whose_presets_have_no_screen_type_of_its_class_does_not_boot() {
    let name = test_name(
        module_path!(),
        "a_board_run_whose_presets_have_no_screen_type_of_its_class_does_not_boot",
    );
    in_child(&name, |dir| {
        let (mut rig, _) = board_rig(dir);
        rig.paths.data = data_without_preset(dir, "generic_15");
        let booted = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| rig.boot(None)));
        let panic = booted.expect_err("no boot");
        let text = panic.downcast_ref::<String>().cloned().unwrap_or_default();
        assert!(text.contains("ScreenType"), "{text}");
        assert!(text.contains("generic_15"), "{text}");
    });
}
