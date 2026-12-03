//! The video output of a Raspberry Pi 4: a pick on the Output row of the
//! Display panel writes the boot file and `display.output` and ends the
//! run with a reboot, and the recovery hold at power-on goes back to
//! `auto` on HDMI.

use neptron::Outcome;
use neptron::output_start::{Start, StartFacts, StartSteps, start_output};
use neptron::pi_output::{
    COMPOSITE_TEXT, FIRMWARE_CONFIG, NOT_CHANGED_NOTICE, OUTPUT_FILE, POWER_ON_RECOVERY_WINDOW_NS,
    PiOutput,
};
use neptron_input::BLIND_RECOVERY_HOLD_NS;
use neptron_library::MachineClass;
use neptron_platform::{Connector, ConnectorStatus, Gpu, Platform};
use neptron_types::Control;
use neptron_ui::snapshot::SettingValue;

use crate::rig::{Rig, in_child, test_name};
use crate::tv::composite_rig;

/// The frames that a change waits for the end of the run at most: the
/// writer thread writes the boot file first.
const FRAMES_TO_THE_END: u32 = 1_000;

/// The frames of the blind recovery hold at 60 Hz, and a margin.
const HOLD_FRAMES: u32 = (BLIND_RECOVERY_HOLD_NS / 16_000_000) as u32 + 30;

/// The entries of the Output row of a Pi 4, in both states.
const PI4_ENTRIES: [&str; 4] = ["auto", "HDMI-A-1", "HDMI-A-2", "Composite-1"];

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

/// Stores `display.output = output` before the boot.
fn store_output(rig: &Rig, output: &str) {
    std::fs::create_dir_all(rig.paths.state.join("config")).expect("config");
    std::fs::write(
        rig.paths.state.join("config/global.toml"),
        format!("[display]\noutput = \"{output}\"\n"),
    )
    .expect("global");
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

/// Opens the option list of the Output row from the Display page.
fn open_output(rig: &mut Rig) {
    rig.focus("Output");
    rig.tap(&[Control::A]);
    assert_eq!(rig.screen(), "options");
}

/// The Output row: the entry in use, the entries, and which entries ask
/// before they apply.
fn output_row(rig: &mut Rig) -> (usize, Vec<String>, Vec<bool>) {
    let snapshot = rig.shell().snapshot();
    let row = snapshot
        .settings
        .rows
        .iter()
        .find(|r| r.label == "Output")
        .expect("the Output row");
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
            rig.boot(None);
            rig.frames(2);
            open_display(&mut rig);
            open_output(&mut rig);
            assert_eq!(
                output_row(&mut rig),
                (
                    0,
                    PI4_ENTRIES.map(str::to_owned).to_vec(),
                    vec![false, true, true, true]
                )
            );
            let outcome = pick(&mut rig, "Composite-1");
            assert_eq!(outcome, Some(Outcome::Reboot));
            rig.finish();
            assert_eq!(
                std::fs::read_to_string(rig.paths.boot.join(OUTPUT_FILE)).expect("the file"),
                COMPOSITE_TEXT
            );
            assert!(
                global(&rig).contains("output = \"Composite-1\""),
                "{}",
                global(&rig)
            );
        },
    );
}

/// `auto` and `HDMI-A-2` both give HDMI, but the run opens its connector
/// only at a start: a change on the same side also asks and reboots.
#[test]
#[ignore = "tier 2"]
fn a_change_on_the_side_in_use_asks_and_reboots_too() {
    in_child(
        &test_name(
            module_path!(),
            "a_change_on_the_side_in_use_asks_and_reboots_too",
        ),
        |dir| {
            let mut rig = hdmi_rig(dir);
            rig.boot(None);
            rig.frames(2);
            open_display(&mut rig);
            open_output(&mut rig);
            assert_eq!(pick(&mut rig, "HDMI-A-2"), Some(Outcome::Reboot));
            rig.finish();
            assert_eq!(
                neptron::pi_output::file_output(&rig.paths.boot),
                PiOutput::Hdmi
            );
            assert!(
                global(&rig).contains("output = \"HDMI-A-2\""),
                "{}",
                global(&rig)
            );
        },
    );
}

/// A Pi 4 in the composite state lists the same entries, and a pick of
/// `auto` takes it back to HDMI.
#[test]
#[ignore = "tier 2"]
fn on_composite_a_pi_4_lists_the_same_entries_and_auto_goes_back_to_hdmi() {
    in_child(
        &test_name(
            module_path!(),
            "on_composite_a_pi_4_lists_the_same_entries_and_auto_goes_back_to_hdmi",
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
            assert_eq!(
                output_row(&mut rig),
                (
                    3,
                    PI4_ENTRIES.map(str::to_owned).to_vec(),
                    vec![true, true, true, false]
                )
            );
            assert_eq!(pick(&mut rig, "auto"), Some(Outcome::Reboot));
            rig.finish();
            assert_eq!(
                neptron::pi_output::file_output(&rig.paths.boot),
                PiOutput::Hdmi
            );
            assert!(
                global(&rig).contains("output = \"auto\""),
                "{}",
                global(&rig)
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
            assert_eq!(outcome, None, "no reboot");
            rig.finish();
            assert!(
                !rig.paths.boot.join(OUTPUT_FILE).exists(),
                "no boot file write"
            );
        },
    );
}

#[test]
#[ignore = "tier 2"]
fn a_boot_file_that_cannot_be_written_changes_nothing_and_does_not_reboot() {
    in_child(
        &test_name(
            module_path!(),
            "a_boot_file_that_cannot_be_written_changes_nothing_and_does_not_reboot",
        ),
        |dir| {
            let mut rig = hdmi_rig(dir);
            std::fs::remove_file(rig.paths.boot.join(FIRMWARE_CONFIG)).expect("unmount");
            rig.boot(None);
            rig.frames(2);
            open_display(&mut rig);
            open_output(&mut rig);
            assert_eq!(pick(&mut rig, "Composite-1"), None, "no reboot");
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
            assert!(!global(&rig).contains("output"), "{}", global(&rig));
        },
    );
}

/// On a PC, a Pi 3 and a Pi 5 the Output row stays read-only, with the
/// outputs that the run found and no question.
#[test]
#[ignore = "tier 2"]
fn only_a_pi_4_can_change_the_output_row() {
    in_child(
        &test_name(module_path!(), "only_a_pi_4_can_change_the_output_row"),
        |dir| {
            for machine in [MachineClass::Pc, MachineClass::Pi3, MachineClass::Pi5] {
                let mut rig = Rig::new(&dir.join(format!("{machine:?}")));
                rig.machine = Some(machine);
                rig.output = "HDMI-A-1".to_owned();
                rig.boot(None);
                rig.frames(2);
                open_display(&mut rig);
                let writable = rig
                    .shell()
                    .snapshot()
                    .settings
                    .rows
                    .iter()
                    .any(|r| r.label == "Output" && r.scopes.global);
                assert!(!writable, "{machine:?}: read-only");
                let (_, entries, asks) = output_row(&mut rig);
                assert!(
                    !entries.iter().any(|e| e == "Composite-1"),
                    "{machine:?}: {entries:?}"
                );
                assert!(asks.iter().all(|a| !a), "{machine:?}");
                rig.finish();
            }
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
            assert!(
                global(&rig).contains("output = \"auto\""),
                "{}",
                global(&rig)
            );
        },
    );
}

/// A Pi 4 in the HDMI state with `HDMI-A-1` named and the display on the
/// other port: the hold at power-on goes back to `auto` and reboots, so
/// the boot rule finds the display.
#[test]
#[ignore = "tier 2"]
fn the_hold_at_power_on_with_a_named_hdmi_output_reboots() {
    in_child(
        &test_name(
            module_path!(),
            "the_hold_at_power_on_with_a_named_hdmi_output_reboots",
        ),
        |dir| {
            let mut rig = hdmi_rig(dir);
            store_output(&rig, "HDMI-A-1");
            rig.boot(None);
            rig.hold(&[Control::Select, Control::Start]);
            let outcome = (0..HOLD_FRAMES + FRAMES_TO_THE_END).find_map(|_| rig.shell().step());
            assert_eq!(outcome, Some(Outcome::Reboot));
            rig.finish();
            assert_eq!(
                neptron::pi_output::file_output(&rig.paths.boot),
                PiOutput::Hdmi
            );
            assert!(
                global(&rig).contains("output = \"auto\""),
                "{}",
                global(&rig)
            );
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

/// A mount that says read-only and refuses the remount read-write when
/// `fail` is true.
struct Mount {
    fail: bool,
}

impl neptron::pi_output::Remount for Mount {
    fn read_only(&self, _: &std::path::Path) -> std::io::Result<bool> {
        Ok(true)
    }

    fn remount(&mut self, _: &std::path::Path, writable: bool) -> std::io::Result<()> {
        if writable && self.fail {
            Err(std::io::Error::other("refused"))
        } else {
            Ok(())
        }
    }
}

/// The start steps of a Pi 4 in the HDMI state with a display on HDMI0.
struct PiSteps {
    mount: Mount,
}

impl StartSteps for PiSteps {
    type Mount = Mount;

    fn platform(&mut self) -> Platform {
        let connector = |name: &str, kind: &str, status| Connector {
            card: "card1".to_owned(),
            name: name.to_owned(),
            kind: kind.to_owned(),
            status,
            edid: None,
        };
        Platform {
            gpus: vec![Gpu {
                card: "card1".to_owned(),
                driver: Some("vc4-drm".to_owned()),
                pci_id: None,
                of_compatible: vec!["brcm,bcm2711-vc5".to_owned()],
            }],
            connectors: vec![
                connector("HDMI-A-1", "HDMI-A", ConnectorStatus::Connected),
                connector("HDMI-A-2", "HDMI-A", ConnectorStatus::Disconnected),
            ],
        }
    }

    fn wait(&mut self) -> Option<bool> {
        Some(false)
    }

    fn mount(&mut self) -> &mut Mount {
        &mut self.mount
    }

    fn log(&mut self, _: String) {}
}

/// Sets one case up: the rig, the power control and the mount.
type SetCase = fn(&Rig, &mut bool, &mut Mount);

/// A Pi 4 in the HDMI state with `Composite-1` named cannot reboot to
/// composite in four ways. In each, the run takes the rule on HDMI and
/// shows the notice on the screen. The setting stays.
#[test]
#[ignore = "tier 2"]
fn a_pi_4_that_cannot_switch_to_a_named_output_shows_its_notice_on_hdmi() {
    in_child(
        &test_name(
            module_path!(),
            "a_pi_4_that_cannot_switch_to_a_named_output_shows_its_notice_on_hdmi",
        ),
        |dir| {
            let cases: [(&str, SetCase); 4] = [
                ("the boot file gives composite already", |rig, _, _| {
                    std::fs::write(rig.paths.boot.join(OUTPUT_FILE), COMPOSITE_TEXT)
                        .expect("boot file");
                }),
                ("no power control", |_, power, _| *power = false),
                ("not the boot partition", |rig, _, _| {
                    std::fs::remove_file(rig.paths.boot.join(FIRMWARE_CONFIG)).expect("config.txt");
                }),
                ("the remount fails", |_, _, mount| mount.fail = true),
            ];
            for (i, (case, set)) in cases.into_iter().enumerate() {
                let mut rig = hdmi_rig(&dir.join(i.to_string()));
                std::fs::create_dir_all(rig.paths.state.join("config")).expect("config");
                std::fs::write(
                    rig.paths.state.join("config/global.toml"),
                    "[display]\noutput = \"Composite-1\"\n",
                )
                .expect("global");
                let mut power = true;
                let mut steps = PiSteps {
                    mount: Mount { fail: false },
                };
                set(&rig, &mut power, &mut steps.mount);
                let before = std::fs::read(rig.paths.boot.join(OUTPUT_FILE)).ok();
                let facts = StartFacts {
                    named: Some("Composite-1"),
                    kept: None,
                    first_run: true,
                    arm: true,
                    boot: &rig.paths.boot,
                    power,
                    matrix: None,
                    held: None,
                };
                let Start::Open(opened) = start_output(&mut steps, &facts) else {
                    panic!("{case}: the display opens");
                };
                assert_eq!(opened.output, None, "{case}: the rule decides");
                assert_eq!(opened.card.as_deref(), Some("card1"), "{case}");
                let notice = opened.notice.expect("a notice");
                assert_eq!(
                    std::fs::read(rig.paths.boot.join(OUTPUT_FILE)).ok(),
                    before,
                    "{case}: the boot file is as it was"
                );
                // The connector choice of the backend takes the display.
                rig.output = "HDMI-A-1".to_owned();
                rig.card = opened.card;
                rig.notices.push(notice.clone());
                rig.boot(None);
                rig.frames(2);
                assert_eq!(rig.screen(), "notice", "{case}: the picture shows");
                let shown: Vec<String> = rig
                    .shell()
                    .snapshot()
                    .notices
                    .iter()
                    .map(|n| n.text.clone())
                    .collect();
                assert!(shown.contains(&notice), "{case}: {shown:?}");
                rig.finish();
                assert!(
                    global(&rig).contains("output = \"Composite-1\""),
                    "{case}: the setting stays: {}",
                    global(&rig)
                );
            }
        },
    );
}
