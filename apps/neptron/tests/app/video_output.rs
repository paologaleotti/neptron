//! The Video output row of the Display panel on every machine: a pick writes
//! `[video] output` in `neptron.toml`, then the boot include when the
//! change restarts the machine, and ends the run with a relaunch (exit
//! code 75) or a reboot (exit code 80). The recovery hold at power-on
//! goes back to `auto` on every machine. `[video]` is the one store:
//! `global.toml` holds no output after a pick.

use neptron::Outcome;
use neptron::boot_write::PC_MARKER;
use neptron::pi_output::{
    COMPOSITE_TEXT, FIRMWARE_CONFIG, NEXT_START_NOTICE, NOT_CHANGED_NOTICE, OUTPUT_FILE,
    POWER_ON_RECOVERY_WINDOW_NS, PiOutput,
};
use neptron::video_output::{
    APP_RESTART_MESSAGE, BOARD_RESTART_MESSAGE, MACHINE_RESTART_MESSAGE, RGB_DUAL_15_MESSAGE,
    RGB_DUAL_31_MESSAGE, directive_lines,
};
use neptron_input::BLIND_RECOVERY_HOLD_NS;
use neptron_library::MachineClass;
use neptron_types::Control;
use neptron_ui::snapshot::SettingValue;

use crate::rig::{Rig, in_child, test_name};
use crate::tv::composite_rig;

/// The frames that a change waits for the end of the run at most: the
/// writer thread writes the files first.
const FRAMES_TO_THE_END: u32 = 1_000;

/// The frames of the blind recovery hold at 60 Hz, and a margin.
const HOLD_FRAMES: u32 = (BLIND_RECOVERY_HOLD_NS / 16_000_000) as u32 + 30;

/// The entries of the Video output row of a Pi 4, in both states.
const PI4_ENTRIES: [&str; 4] = ["Auto", "HDMI-A-1", "HDMI-A-2", "Composite-1"];

/// The board entries that a Pi 4 lists after its connectors. No bench
/// proved a board on a Pi 4, so each is marked untested.
const PI4_BOARD_ENTRIES: [&str; 7] = [
    "VGA666 15 kHz (untested)",
    "VGA666 15-31 kHz (untested)",
    "VGA666 31 kHz (untested)",
    "Pi2SCART (untested)",
    "RGB-Pi (untested)",
    "RGB-Dual 15 kHz (untested)",
    "RGB-Dual 31 kHz (untested)",
];

/// The confirm texts of [`PI4_BOARD_ENTRIES`]: each board restarts the Pi.
fn pi4_board_messages() -> Vec<Option<String>> {
    let mut messages = vec![Some(BOARD_RESTART_MESSAGE.to_owned()); 5];
    messages.push(Some(RGB_DUAL_15_MESSAGE.to_owned()));
    messages.push(Some(RGB_DUAL_31_MESSAGE.to_owned()));
    messages
}

/// The Video output row of a Pi 4 with the entry `index` in use: the
/// connectors with their `confirms`, then the board entries, each with a
/// confirm.
fn pi4_row(index: usize, confirms: [bool; 4]) -> (usize, Vec<String>, Vec<bool>) {
    let labels = PI4_ENTRIES
        .iter()
        .chain(&PI4_BOARD_ENTRIES)
        .map(|l| (*l).to_owned())
        .collect();
    let flags = confirms.into_iter().chain([true; 7]).collect();
    (index, labels, flags)
}

/// Makes the boot partition of the rig, with its `config.txt`.
fn boot_partition(rig: &Rig) {
    std::fs::create_dir_all(&rig.paths.boot).expect("boot");
    std::fs::write(
        rig.paths.boot.join(FIRMWARE_CONFIG),
        "include neptron-output.txt\n",
    )
    .expect("config.txt");
}

/// A Pi 4 in the HDMI state, on HDMI0.
fn hdmi_rig(dir: &std::path::Path) -> Rig {
    let mut rig = Rig::new(dir);
    rig.machine = Some(MachineClass::Pi4);
    rig.output = "HDMI-A-1".to_owned();
    boot_partition(&rig);
    rig
}

/// Writes `neptron.toml` with `[video] output = output` before the boot.
fn store_output(rig: &Rig, output: &str) {
    std::fs::write(
        rig.paths.boot_file(),
        format!("# my notes\n[video]\noutput = \"{output}\"\n"),
    )
    .expect("neptron.toml");
}

/// The text of `neptron.toml`.
fn file(rig: &Rig) -> String {
    std::fs::read_to_string(rig.paths.boot_file()).unwrap_or_default()
}

/// The confirm message of each entry of the Video output row, `None` for an
/// entry that asks nothing.
fn messages(rig: &mut Rig) -> Vec<Option<String>> {
    let snapshot = rig.shell().snapshot();
    let row = snapshot
        .settings
        .rows
        .iter()
        .find(|r| r.label == "Video output")
        .expect("the Video output row");
    let SettingValue::Choice { options, .. } = &row.value else {
        panic!("a choice");
    };
    options
        .iter()
        .map(|o| o.confirm.as_ref().map(|c| c.message.clone()))
        .collect()
}

/// Opens Settings, then Display, from the game list.
fn open_display(rig: &mut Rig) {
    rig.scanned();
    rig.focus("Settings");
    rig.tap(&[Control::A]);
    rig.focus("Display");
    rig.tap(&[Control::A]);
    assert_eq!(rig.screen(), "display");
}

/// Opens the option list of the Video output row from the Display page.
fn open_output(rig: &mut Rig) {
    rig.focus("Video output");
    rig.tap(&[Control::A]);
    assert_eq!(rig.screen(), "options");
}

/// The Video output row: the entry in use, the entries, and which entries ask
/// before they apply.
fn output_row(rig: &mut Rig) -> (usize, Vec<String>, Vec<bool>) {
    let snapshot = rig.shell().snapshot();
    let row = snapshot
        .settings
        .rows
        .iter()
        .find(|r| r.label == "Video output")
        .expect("the Video output row");
    let SettingValue::Choice { index, options } = &row.value else {
        panic!("a choice");
    };
    (
        *index,
        options.iter().map(|o| o.label.clone()).collect(),
        options.iter().map(|o| o.confirm.is_some()).collect(),
    )
}

/// Picks `entry` on the option list on show, accepts the question, and
/// runs until the run ends or [`FRAMES_TO_THE_END`] pass.
fn pick(rig: &mut Rig, entry: &str) -> Option<Outcome> {
    rig.focus(entry);
    rig.tap(&[Control::A]);
    assert_eq!(rig.screen(), "confirm-action", "{entry}");
    assert_eq!(rig.focused().as_deref(), Some("Cancel"), "{entry}");
    rig.tap(&[Control::Right]);
    assert_eq!(rig.focused().as_deref(), Some(entry));
    // A tap runs frames, and the run can end in one of them: the writer
    // can finish before the release.
    rig.hold(&[Control::A]);
    let pressed = rig.shell().step();
    rig.release(&[Control::A]);
    pressed.or_else(|| (0..FRAMES_TO_THE_END).find_map(|_| rig.shell().step()))
}

/// The texts of the notices on show.
fn notices(rig: &mut Rig) -> Vec<String> {
    rig.shell()
        .snapshot()
        .notices
        .iter()
        .map(|n| n.text.clone())
        .collect()
}

/// Writes the output of this boot, as the first run of a boot keeps it
/// for a relaunch.
fn keep_boot_output(rig: &Rig) {
    neptron::boot_output::write(&rig.paths.boot_output(), "HDMI-A-1", Some("card1"))
        .expect("the output of this boot");
}

fn global(rig: &Rig) -> String {
    rig.state_file("config/global.toml")
}

#[test]
#[ignore = "tier 2"]
fn the_output_row_switches_a_pi_4_to_composite_with_a_reboot() {
    in_child(
        &test_name(
            module_path!(),
            "the_output_row_switches_a_pi_4_to_composite_with_a_reboot",
        ),
        |dir| {
            let mut rig = hdmi_rig(dir);
            store_output(&rig, "auto");
            let counter = rig.paths.video_restarts();
            std::fs::create_dir_all(counter.parent().expect("state")).expect("state");
            std::fs::write(&counter, "0\n").expect("counter");
            rig.boot(None);
            rig.frames(2);
            open_display(&mut rig);
            open_output(&mut rig);
            assert_eq!(output_row(&mut rig), pi4_row(0, [false, true, true, true]));
            assert_eq!(
                messages(&mut rig),
                [
                    vec![
                        None,
                        Some(APP_RESTART_MESSAGE.to_owned()),
                        Some(APP_RESTART_MESSAGE.to_owned()),
                        Some(MACHINE_RESTART_MESSAGE.to_owned())
                    ],
                    pi4_board_messages()
                ]
                .concat()
            );
            let outcome = pick(&mut rig, "Composite-1");
            assert_eq!(outcome, Some(Outcome::Reboot));
            assert_eq!(neptron::power::exit_code(&Outcome::Reboot), Some(80));
            rig.finish();
            let include =
                std::fs::read_to_string(rig.paths.boot.join(OUTPUT_FILE)).expect("the file");
            assert_eq!(
                directive_lines(&include),
                directive_lines(COMPOSITE_TEXT),
                "{include}"
            );
            assert_eq!(
                file(&rig),
                "# my notes\n[video]\noutput = \"Composite-1\"\n",
                "the comment stays"
            );
            assert!(!global(&rig).contains("output"), "{}", global(&rig));
            assert_eq!(
                std::fs::read_to_string(&counter).expect("counter"),
                "0\n",
                "a restart from the menu does not count"
            );
        },
    );
}

/// `auto` and `HDMI-A-2` both give HDMI: the include does not change, so
/// NEPTRON restarts alone.
#[test]
#[ignore = "tier 2"]
fn a_change_on_the_side_in_use_restarts_neptron_only() {
    in_child(
        &test_name(
            module_path!(),
            "a_change_on_the_side_in_use_restarts_neptron_only",
        ),
        |dir| {
            let mut rig = hdmi_rig(dir);
            keep_boot_output(&rig);
            rig.boot(None);
            rig.frames(2);
            open_display(&mut rig);
            open_output(&mut rig);
            let outcome = pick(&mut rig, "HDMI-A-2");
            assert!(
                matches!(outcome, Some(Outcome::Relaunch(ref next)) if next.game.is_none()),
                "{outcome:?}"
            );
            assert_eq!(neptron::RELAUNCH_EXIT_CODE, 75);
            rig.finish();
            assert!(
                !rig.paths.boot.join(OUTPUT_FILE).exists(),
                "no include write"
            );
            assert!(
                file(&rig).contains("[video]\noutput = \"HDMI-A-2\"\n"),
                "{}",
                file(&rig)
            );
            assert!(
                !rig.paths.boot_output().exists(),
                "the next run chooses again"
            );
        },
    );
}

/// A Pi 4 in the composite state lists the same entries. `auto` takes the
/// composite include, so it restarts NEPTRON only; an HDMI entry restarts
/// the Pi with the HDMI include.
#[test]
#[ignore = "tier 2"]
fn on_composite_a_pi_4_lists_the_same_entries_and_hdmi_restarts_the_pi() {
    in_child(
        &test_name(
            module_path!(),
            "on_composite_a_pi_4_lists_the_same_entries_and_hdmi_restarts_the_pi",
        ),
        |dir| {
            let mut rig = composite_rig(dir);
            rig.machine = Some(MachineClass::Pi4);
            boot_partition(&rig);
            std::fs::write(rig.paths.boot.join(OUTPUT_FILE), COMPOSITE_TEXT).expect("file");
            store_output(&rig, "Composite-1");
            rig.boot(None);
            rig.frames(2);
            open_display(&mut rig);
            open_output(&mut rig);
            assert_eq!(output_row(&mut rig), pi4_row(3, [true, true, true, false]));
            assert_eq!(
                messages(&mut rig),
                [
                    vec![
                        Some(APP_RESTART_MESSAGE.to_owned()),
                        Some(MACHINE_RESTART_MESSAGE.to_owned()),
                        Some(MACHINE_RESTART_MESSAGE.to_owned()),
                        None
                    ],
                    pi4_board_messages()
                ]
                .concat()
            );
            assert_eq!(pick(&mut rig, "HDMI-A-1"), Some(Outcome::Reboot));
            rig.finish();
            assert_eq!(
                neptron::pi_output::file_output(&rig.paths.boot),
                PiOutput::Hdmi
            );
            assert!(
                file(&rig).contains("output = \"HDMI-A-1\""),
                "{}",
                file(&rig)
            );
        },
    );
}

#[test]
#[ignore = "tier 2"]
fn a_pick_of_the_value_in_use_does_nothing() {
    in_child(
        &test_name(module_path!(), "a_pick_of_the_value_in_use_does_nothing"),
        |dir| {
            let mut rig = hdmi_rig(dir);
            store_output(&rig, "HDMI-A-1");
            rig.boot(None);
            rig.frames(2);
            open_display(&mut rig);
            open_output(&mut rig);
            rig.focus("HDMI-A-1");
            rig.tap(&[Control::A]);
            assert_eq!(rig.screen(), "display", "no question");
            let outcome = (0..FRAMES_TO_THE_END).find_map(|_| rig.shell().step());
            assert_eq!(outcome, None, "no restart");
            rig.finish();
            assert!(
                !rig.paths.boot.join(OUTPUT_FILE).exists(),
                "no include write"
            );
            assert!(
                !rig.paths.boot.join("neptron.toml.bak").exists(),
                "no file write"
            );
        },
    );
}

#[test]
#[ignore = "tier 2"]
fn a_boot_partition_that_cannot_be_written_changes_nothing_and_does_not_restart() {
    in_child(
        &test_name(
            module_path!(),
            "a_boot_partition_that_cannot_be_written_changes_nothing_and_does_not_restart",
        ),
        |dir| {
            let mut rig = hdmi_rig(dir);
            std::fs::remove_file(rig.paths.boot.join(FIRMWARE_CONFIG)).expect("unmount");
            rig.boot(None);
            rig.frames(2);
            open_display(&mut rig);
            open_output(&mut rig);
            assert_eq!(pick(&mut rig, "Composite-1"), None, "no restart");
            let notices: Vec<String> = rig
                .shell()
                .snapshot()
                .notices
                .iter()
                .map(|n| n.text.clone())
                .collect();
            assert!(
                notices.iter().any(|t| t == NOT_CHANGED_NOTICE),
                "{notices:?}"
            );
            assert_eq!(output_row(&mut rig).0, 0, "auto stays in use");
            rig.finish();
            assert!(!rig.paths.boot.join(OUTPUT_FILE).exists());
            assert!(!rig.paths.boot_file().exists(), "no file is made");
        },
    );
}

/// The file is written and the include is not: the file holds the new
/// choice, so the run restarts nothing and tells of the next start.
#[test]
#[ignore = "tier 2"]
fn a_written_file_with_a_failed_include_changes_the_output_at_the_next_start() {
    in_child(
        &test_name(
            module_path!(),
            "a_written_file_with_a_failed_include_changes_the_output_at_the_next_start",
        ),
        |dir| {
            let mut rig = hdmi_rig(dir);
            store_output(&rig, "auto");
            rig.boot(None);
            rig.frames(2);
            std::fs::create_dir_all(rig.paths.boot.join(OUTPUT_FILE))
                .expect("a folder in its place");
            open_display(&mut rig);
            open_output(&mut rig);
            assert_eq!(pick(&mut rig, "Composite-1"), None, "no restart");
            let notices = notices(&mut rig);
            assert!(
                notices.iter().any(|t| t == NEXT_START_NOTICE),
                "{notices:?}"
            );
            assert!(
                !notices.iter().any(|t| t == NOT_CHANGED_NOTICE),
                "{notices:?}"
            );
            rig.finish();
            assert_eq!(
                file(&rig),
                "# my notes\n[video]\noutput = \"Composite-1\"\n"
            );
        },
    );
}

/// A failed write of the hold at power-on is logged and shows the notice
/// of a failed write; the run goes on with no restart. This release plays
/// no tone for it.
#[test]
#[ignore = "tier 2"]
fn a_failed_write_of_the_hold_at_power_on_shows_its_notice_and_restarts_nothing() {
    in_child(
        &test_name(
            module_path!(),
            "a_failed_write_of_the_hold_at_power_on_shows_its_notice_and_restarts_nothing",
        ),
        |dir| {
            let mut rig = hdmi_rig(dir);
            store_output(&rig, "HDMI-A-1");
            rig.boot(None);
            std::fs::remove_file(rig.paths.boot.join(FIRMWARE_CONFIG)).expect("unmount");
            rig.hold(&[Control::Select, Control::Start]);
            let mut shown = false;
            for _ in 0..HOLD_FRAMES + FRAMES_TO_THE_END {
                assert_eq!(rig.shell().step(), None, "no restart");
                if notices(&mut rig).iter().any(|t| t == NOT_CHANGED_NOTICE) {
                    shown = true;
                    break;
                }
            }
            assert!(shown, "the notice of a failed write");
            rig.release(&[Control::Select, Control::Start]);
            for _ in 0..60 {
                assert_eq!(rig.shell().step(), None, "the run goes on");
            }
            rig.finish();
            assert_eq!(file(&rig), "# my notes\n[video]\noutput = \"HDMI-A-1\"\n");
            assert!(!rig.paths.boot.join(OUTPUT_FILE).exists());
        },
    );
}

/// A `neptron.toml` that does not parse is never written: every change
/// of the row is disabled with the line of the error.
#[test]
#[ignore = "tier 2"]
fn a_file_that_does_not_parse_disables_the_changes_of_the_row() {
    in_child(
        &test_name(
            module_path!(),
            "a_file_that_does_not_parse_disables_the_changes_of_the_row",
        ),
        |dir| {
            let mut rig = hdmi_rig(dir);
            std::fs::write(rig.paths.boot_file(), "[video\n").expect("neptron.toml");
            rig.boot(None);
            rig.frames(2);
            let notices = crate::tv::notice_texts(&mut rig);
            assert!(
                notices
                    .iter()
                    .any(|n| n.starts_with("neptron.toml does not parse")),
                "{notices:?}"
            );
            crate::tv::dismiss_notices(&mut rig);
            open_display(&mut rig);
            let snapshot = rig.shell().snapshot();
            let row = snapshot
                .settings
                .rows
                .iter()
                .find(|r| r.label == "Video output")
                .expect("the Video output row");
            let SettingValue::Choice { index, options } = &row.value else {
                panic!("a choice");
            };
            for (i, option) in options.iter().enumerate() {
                let want = (i != *index).then_some("Fix neptron.toml first (line 1)");
                assert_eq!(option.unavailable.as_deref(), want, "{i}");
            }
            rig.finish();
            assert_eq!(file(&rig), "[video\n", "the file stays");
        },
    );
}

/// A PC, a Pi 3 and a Pi 5 can change the row too: a connector restarts
/// NEPTRON. A PC lists every connector of its cards.
#[test]
#[ignore = "tier 2"]
fn every_machine_can_change_the_output_row() {
    in_child(
        &test_name(module_path!(), "every_machine_can_change_the_output_row"),
        |dir| {
            for machine in [MachineClass::Pc, MachineClass::Pi3, MachineClass::Pi5] {
                let mut rig = Rig::new(&dir.join(format!("{machine:?}")));
                rig.machine = Some(machine);
                rig.output = "HDMI-A-1".to_owned();
                std::fs::create_dir_all(&rig.paths.boot).expect("boot");
                let marker = match machine {
                    MachineClass::Pc => PC_MARKER,
                    _ => FIRMWARE_CONFIG,
                };
                std::fs::write(rig.paths.boot.join(marker), "").expect("marker");
                rig.boot(None);
                rig.frames(2);
                open_display(&mut rig);
                let writable = rig
                    .shell()
                    .snapshot()
                    .settings
                    .rows
                    .iter()
                    .any(|r| r.label == "Video output" && r.scopes.global);
                assert!(writable, "{machine:?}");
                let (index, entries, asks) = output_row(&mut rig);
                assert_eq!(index, 0, "{machine:?}: auto");
                assert!(asks[1..].iter().all(|a| *a), "{machine:?}: {entries:?}");
                open_output(&mut rig);
                let outcome = pick(&mut rig, "HDMI-A-1");
                assert!(
                    matches!(outcome, Some(Outcome::Relaunch(_))),
                    "{machine:?}: {outcome:?}"
                );
                rig.finish();
                assert!(
                    file(&rig).contains("[video]\noutput = \"HDMI-A-1\"\n"),
                    "{machine:?}: {}",
                    file(&rig)
                );
                assert!(!rig.paths.boot.join(OUTPUT_FILE).exists(), "{machine:?}");
            }
        },
    );
}

/// The output of 0.1 in `global.toml` moves into `[video]` at the first
/// start, and the row shows it.
#[test]
#[ignore = "tier 2"]
fn the_output_of_0_1_moves_into_video_at_the_first_start() {
    in_child(
        &test_name(
            module_path!(),
            "the_output_of_0_1_moves_into_video_at_the_first_start",
        ),
        |dir| {
            let mut rig = hdmi_rig(dir);
            std::fs::write(rig.paths.boot_file(), "# my notes\n").expect("neptron.toml");
            std::fs::create_dir_all(rig.paths.state.join("config")).expect("config");
            std::fs::write(
                rig.paths.state.join("config/global.toml"),
                "[display]\noutput = \"HDMI-A-2\"\n",
            )
            .expect("global");
            rig.boot(None);
            rig.frames(2);
            open_display(&mut rig);
            assert_eq!(output_row(&mut rig).0, 2, "HDMI-A-2 in use");
            rig.finish();
            assert!(
                file(&rig).contains("[video]\noutput = \"HDMI-A-2\"\n"),
                "{}",
                file(&rig)
            );
            assert!(!global(&rig).contains("output"), "{}", global(&rig));
        },
    );
}

#[test]
#[ignore = "tier 2"]
fn the_hold_at_power_on_takes_a_pi_4_in_composite_back_to_auto_on_hdmi() {
    in_child(
        &test_name(
            module_path!(),
            "the_hold_at_power_on_takes_a_pi_4_in_composite_back_to_auto_on_hdmi",
        ),
        |dir| {
            let mut rig = composite_rig(dir);
            rig.machine = Some(MachineClass::Pi4);
            boot_partition(&rig);
            std::fs::write(rig.paths.boot.join(OUTPUT_FILE), COMPOSITE_TEXT).expect("file");
            store_output(&rig, "Composite-1");
            rig.boot(None);
            rig.hold(&[Control::Select, Control::Start]);
            let outcome = (0..HOLD_FRAMES + FRAMES_TO_THE_END).find_map(|_| rig.shell().step());
            assert_eq!(outcome, Some(Outcome::Reboot));
            rig.finish();
            assert_eq!(
                neptron::pi_output::file_output(&rig.paths.boot),
                PiOutput::Hdmi
            );
            assert!(file(&rig).contains("output = \"auto\""), "{}", file(&rig));
        },
    );
}

/// A Pi 4 in the HDMI state with `HDMI-A-1` named and the display on the
/// other port: the hold at power-on goes back to `auto`. The include is
/// the HDMI form already, so NEPTRON restarts alone, and the next run
/// chooses the output again.
#[test]
#[ignore = "tier 2"]
fn the_hold_at_power_on_with_a_named_hdmi_output_restarts_neptron() {
    in_child(
        &test_name(
            module_path!(),
            "the_hold_at_power_on_with_a_named_hdmi_output_restarts_neptron",
        ),
        |dir| {
            let mut rig = hdmi_rig(dir);
            store_output(&rig, "HDMI-A-1");
            keep_boot_output(&rig);
            rig.boot(None);
            rig.hold(&[Control::Select, Control::Start]);
            let outcome = (0..HOLD_FRAMES + FRAMES_TO_THE_END).find_map(|_| rig.shell().step());
            assert!(
                matches!(outcome, Some(Outcome::Relaunch(ref next)) if next.game.is_none()),
                "{outcome:?}"
            );
            rig.finish();
            assert!(
                !rig.paths.boot.join(OUTPUT_FILE).exists(),
                "no include write"
            );
            assert!(file(&rig).contains("output = \"auto\""), "{}", file(&rig));
            assert!(
                !rig.paths.boot_output().exists(),
                "the next run chooses again"
            );
        },
    );
}

/// A PC and a Pi 3 with a named output: the hold at power-on writes
/// `auto`, removes `monitor` and `[display] output`, and restarts
/// NEPTRON. Neither has an include to change.
#[test]
#[ignore = "tier 2"]
fn the_hold_at_power_on_resets_a_named_output_on_a_pc_and_a_pi_3() {
    in_child(
        &test_name(
            module_path!(),
            "the_hold_at_power_on_resets_a_named_output_on_a_pc_and_a_pi_3",
        ),
        |dir| {
            for machine in [MachineClass::Pc, MachineClass::Pi3] {
                let mut rig = Rig::new(&dir.join(format!("{machine:?}")));
                rig.machine = Some(machine);
                rig.output = "HDMI-A-1".to_owned();
                std::fs::create_dir_all(&rig.paths.boot).expect("boot");
                let marker = match machine {
                    MachineClass::Pc => PC_MARKER,
                    _ => FIRMWARE_CONFIG,
                };
                std::fs::write(rig.paths.boot.join(marker), "").expect("marker");
                keep_boot_output(&rig);
                std::fs::write(
                    rig.paths.boot_file(),
                    "# my notes\n[display]\noutput = \"HDMI-A-1\"\nstyle = \"2x\"\n[video]\noutput = \"HDMI-A-1\"\n",
                )
                .expect("neptron.toml");
                rig.boot(None);
                rig.hold(&[Control::Select, Control::Start]);
                let outcome = (0..HOLD_FRAMES + FRAMES_TO_THE_END).find_map(|_| rig.shell().step());
                assert!(
                    matches!(outcome, Some(Outcome::Relaunch(ref next)) if next.game.is_none()),
                    "{machine:?}: {outcome:?}"
                );
                rig.finish();
                assert_eq!(
                    file(&rig),
                    "# my notes\n[display]\nstyle = \"2x\"\n[video]\noutput = \"auto\"\n",
                    "{machine:?}"
                );
                assert!(!rig.paths.boot.join(OUTPUT_FILE).exists(), "{machine:?}");
                assert!(!rig.paths.boot_output().exists(), "{machine:?}");
            }
        },
    );
}

/// A Pi 4 on the composite include with a `neptron.toml` that does not
/// parse: the file gives `auto` already and stays byte for byte; the hold
/// writes the HDMI include and reboots.
#[test]
#[ignore = "tier 2"]
fn the_hold_at_power_on_with_a_broken_file_resets_only_the_include() {
    in_child(
        &test_name(
            module_path!(),
            "the_hold_at_power_on_with_a_broken_file_resets_only_the_include",
        ),
        |dir| {
            let mut rig = composite_rig(dir);
            rig.machine = Some(MachineClass::Pi4);
            boot_partition(&rig);
            std::fs::write(rig.paths.boot.join(OUTPUT_FILE), COMPOSITE_TEXT).expect("file");
            std::fs::write(rig.paths.boot_file(), "[video\noutput = 1\n").expect("file");
            rig.boot(None);
            rig.hold(&[Control::Select, Control::Start]);
            let outcome = (0..HOLD_FRAMES + FRAMES_TO_THE_END).find_map(|_| rig.shell().step());
            assert_eq!(outcome, Some(Outcome::Reboot));
            rig.finish();
            let include =
                std::fs::read_to_string(rig.paths.boot.join(OUTPUT_FILE)).expect("include");
            assert!(directive_lines(&include).is_empty(), "{include}");
            assert_eq!(file(&rig), "[video\noutput = 1\n", "byte for byte");
            assert!(!rig.paths.boot.join("neptron.toml.bak").exists());
        },
    );
}

#[test]
#[ignore = "tier 2"]
fn a_hold_after_the_power_on_window_or_in_a_relaunch_is_the_usual_recovery() {
    in_child(
        &test_name(
            module_path!(),
            "a_hold_after_the_power_on_window_or_in_a_relaunch_is_the_usual_recovery",
        ),
        |dir| {
            let mut rig = composite_rig(dir);
            rig.machine = Some(MachineClass::Pi4);
            boot_partition(&rig);
            std::fs::write(rig.paths.boot.join(OUTPUT_FILE), COMPOSITE_TEXT).expect("file");
            rig.boot(None);
            rig.hold_for(POWER_ON_RECOVERY_WINDOW_NS);
            rig.hold(&[Control::Select, Control::Start]);
            rig.frames(HOLD_FRAMES);
            rig.release(&[Control::Select, Control::Start]);
            rig.frames(FRAMES_TO_THE_END);
            rig.finish();
            rig.boot(Some(neptron::NextRun {
                pads: Vec::new(),
                game: None,
                notice: None,
            }));
            rig.hold(&[Control::Select, Control::Start]);
            rig.frames(HOLD_FRAMES);
            rig.release(&[Control::Select, Control::Start]);
            rig.frames(FRAMES_TO_THE_END);
            rig.finish();
            assert_eq!(
                neptron::pi_output::file_output(&rig.paths.boot),
                PiOutput::Composite
            );
        },
    );
}
