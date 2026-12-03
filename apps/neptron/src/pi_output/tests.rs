use std::fs;

use neptron_platform::{Connector, ConnectorStatus, Gpu};

use super::*;

/// A boot partition in a temporary folder, with its `config.txt`.
fn boot(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("neptron-pi-output-{}-{name}", std::process::id()));
    // A folder of an earlier run of the same test: a failed removal shows
    // in the asserts below.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("boot folder");
    fs::write(dir.join(FIRMWARE_CONFIG), "include neptron-output.txt\n").expect("config.txt");
    dir
}

/// A mount that records its calls. Read-only only blocks the write
/// through the flag; the folder stays writable for the test.
#[derive(Default)]
struct FakeMount {
    read_only: bool,
    fail_table: bool,
    fail_rw: bool,
    fail_ro: bool,
    calls: Vec<bool>,
}

impl Remount for FakeMount {
    fn read_only(&self, _: &Path) -> io::Result<bool> {
        if self.fail_table {
            return Err(io::Error::other("no table"));
        }
        Ok(self.read_only)
    }

    fn remount(&mut self, _: &Path, writable: bool) -> io::Result<()> {
        self.calls.push(writable);
        if (writable && self.fail_rw) || (!writable && self.fail_ro) {
            return Err(io::Error::other("refused"));
        }
        self.read_only = !writable;
        Ok(())
    }
}

fn pi4(connectors: &[&str]) -> Platform {
    Platform {
        gpus: vec![Gpu {
            card: "card1".to_owned(),
            driver: Some("vc4-drm".to_owned()),
            pci_id: None,
            of_compatible: vec!["brcm,bcm2711-vc5".to_owned()],
        }],
        connectors: connectors
            .iter()
            .map(|kind| Connector {
                card: "card1".to_owned(),
                name: format!("{kind}-1"),
                kind: (*kind).to_owned(),
                status: ConnectorStatus::Unknown,
                edid: None,
            })
            .collect(),
    }
}

#[test]
fn only_a_dtparam_composite_line_gives_composite() {
    assert_eq!(PiOutput::of_file(""), PiOutput::Hdmi);
    assert_eq!(PiOutput::of_file(COMPOSITE_TEXT), PiOutput::Composite);
    assert_eq!(PiOutput::of_file("enable_tvout=1\n"), PiOutput::Hdmi);
    assert_eq!(PiOutput::of_file("\u{0}\u{1}garbage"), PiOutput::Hdmi);
    assert_eq!(
        PiOutput::of_file(&String::from_utf8_lossy(
            PiOutput::Hdmi.file_text().as_bytes()
        )),
        PiOutput::Hdmi
    );
}

#[test]
fn the_state_of_a_boot_is_composite_only_with_a_composite_connector_on_a_pi_4() {
    let hdmi = pi4(&["HDMI-A", "HDMI-A", "Writeback"]);
    let composite = pi4(&["Composite", "Writeback"]);
    assert_eq!(boot_state(&hdmi, MachineClass::Pi4), Some(PiOutput::Hdmi));
    assert_eq!(
        boot_state(&composite, MachineClass::Pi4),
        Some(PiOutput::Composite)
    );
    for other in [MachineClass::Pi3, MachineClass::Pi5, MachineClass::Pc] {
        assert_eq!(boot_state(&composite, other), None, "{other:?}");
    }
}

#[test]
fn auto_with_no_hdmi_display_switches_to_composite_once() {
    use PiOutput::{Composite, Hdmi};
    assert_eq!(boot_switch(Hdmi, None, true, Hdmi), Some(Composite));
    assert_eq!(
        boot_switch(Hdmi, None, false, Hdmi),
        None,
        "a display answered"
    );
    assert_eq!(boot_switch(Composite, None, true, Composite), None);
    assert_eq!(
        boot_switch(Hdmi, None, true, Composite),
        None,
        "the file says composite and the boot is on HDMI: no second reboot"
    );
}

#[test]
fn a_named_output_switches_the_state_it_needs_and_never_loops() {
    use PiOutput::{Composite, Hdmi};
    assert_eq!(
        boot_switch(Hdmi, Some("Composite-1"), false, Hdmi),
        Some(Composite)
    );
    assert_eq!(
        boot_switch(Composite, Some("HDMI-A-1"), false, Composite),
        Some(Hdmi)
    );
    assert_eq!(
        boot_switch(Composite, Some("HDMI-A-2"), true, Composite),
        Some(Hdmi)
    );
    assert_eq!(
        boot_switch(Hdmi, Some("HDMI-A-1"), true, Hdmi),
        None,
        "no switch to composite"
    );
    assert_eq!(
        boot_switch(Composite, Some("Composite-1"), false, Composite),
        None
    );
    assert_eq!(
        boot_switch(Hdmi, Some("Composite-1"), false, Composite),
        None
    );
}

/// A name that is no output of a Pi 4 is `auto` for the switch: else a
/// Pi 4 in the HDMI state with only a TV on the jack never gets a picture,
/// and a name such as `HDMI-A-3` in the composite state reboots at every
/// boot.
#[test]
fn a_name_that_is_no_output_of_a_pi_4_switches_as_auto() {
    use PiOutput::{Composite, Hdmi};
    for name in ["VGA-1", "DP-1", "HDMI-A-3", "Composite-2", "HDMI-A-10"] {
        assert_eq!(PiOutput::of_connector(name), None, "{name}");
        assert_eq!(
            boot_switch(Hdmi, Some(name), true, Hdmi),
            Some(Composite),
            "{name}: no display"
        );
        assert_eq!(boot_switch(Hdmi, Some(name), false, Hdmi), None, "{name}");
        assert_eq!(
            boot_switch(Composite, Some(name), false, Composite),
            None,
            "{name}: auto stays on composite"
        );
    }
    assert_eq!(PiOutput::of_connector("HDMI-A-2"), Some(Hdmi));
    assert_eq!(PiOutput::of_connector("Composite-1"), Some(Composite));
}

#[test]
fn the_power_on_hold_resets_only_early_in_the_first_run_of_a_pi_4() {
    use PiOutput::{Composite, Hdmi};
    let w = POWER_ON_RECOVERY_WINDOW_NS;
    assert!(power_on_recovery(
        Some(Composite),
        true,
        5_000_000_000,
        false
    ));
    assert!(power_on_recovery(Some(Composite), true, w, false));
    assert!(!power_on_recovery(Some(Composite), true, w + 1, false));
    assert!(
        !power_on_recovery(Some(Composite), false, 0, false),
        "a relaunch"
    );
    assert!(
        power_on_recovery(Some(Hdmi), true, 0, true),
        "a named output"
    );
    assert!(
        !power_on_recovery(Some(Hdmi), true, 0, false),
        "auto on HDMI"
    );
    assert!(!power_on_recovery(None, true, 0, true), "not a Pi 4");
}

#[test]
fn the_choices_map_to_the_setting_and_the_file() {
    for choice in VideoChoice::ALL {
        assert_eq!(VideoChoice::of_setting(choice.setting()), Some(choice));
    }
    let settings: Vec<&str> = VideoChoice::ALL.iter().map(|c| c.setting()).collect();
    assert_eq!(settings, ["auto", "HDMI-A-1", "HDMI-A-2", "Composite-1"]);
    assert_eq!(VideoChoice::Auto.output(), PiOutput::Hdmi);
    assert_eq!(VideoChoice::Hdmi0.output(), PiOutput::Hdmi);
    assert_eq!(VideoChoice::Hdmi1.output(), PiOutput::Hdmi);
    assert_eq!(VideoChoice::Composite.output(), PiOutput::Composite);
    for choice in [
        VideoChoice::Hdmi0,
        VideoChoice::Hdmi1,
        VideoChoice::Composite,
    ] {
        assert_eq!(
            PiOutput::of_connector(choice.setting()),
            Some(choice.output()),
            "{choice:?}"
        );
    }
    assert_eq!(VideoChoice::of_setting("VGA-1"), None);
    assert_eq!(VideoChoice::of_setting("HDMI-A-3"), None);
    assert_eq!(VideoChoice::of_setting(""), None);
}

/// The state of a run on each machine class: only a Pi 4 has one.
fn states(output: &str) -> [(MachineClass, Option<PiOutput>); 4] {
    [
        MachineClass::Pc,
        MachineClass::Pi3,
        MachineClass::Pi4,
        MachineClass::Pi5,
    ]
    .map(|m| (m, run_state(m, output)))
}

#[test]
fn a_pi_4_lists_its_three_outputs_in_both_states_and_others_list_what_they_find() {
    let found = ["VGA-1".to_owned(), "HDMI-A-1".to_owned()];
    let pi4 = ["HDMI-A-1", "HDMI-A-2", "Composite-1"];
    for output in ["auto", "HDMI-A-2", "Composite-1"] {
        for (machine, state) in states(output) {
            let listed = listed_outputs(state, &found);
            if machine == MachineClass::Pi4 {
                assert_eq!(listed, pi4, "{output}");
            } else {
                assert_eq!(listed, found, "{machine:?} {output}");
            }
        }
    }
    assert_eq!(
        run_state(MachineClass::Pi4, "Composite-1"),
        Some(PiOutput::Composite)
    );
    assert_eq!(listed_outputs(Some(PiOutput::Composite), &[]), pi4);
    assert_eq!(listed_outputs(Some(PiOutput::Hdmi), &[]), pi4);
    assert!(listed_outputs(None, &[]).is_empty());
}

#[test]
fn every_change_of_the_value_on_a_pi_4_restarts_in_both_states() {
    for state in [PiOutput::Hdmi, PiOutput::Composite] {
        for current in VideoChoice::ALL {
            for chosen in VideoChoice::ALL {
                let change = output_change(Some(state), current.setting(), chosen.setting());
                let want = (chosen != current).then_some(chosen);
                assert_eq!(change, want, "{state:?} {current:?} to {chosen:?}");
            }
        }
    }
    assert_eq!(
        output_change(Some(PiOutput::Hdmi), "auto", "HDMI-A-1"),
        Some(VideoChoice::Hdmi0),
        "same side"
    );
    assert_eq!(
        output_change(Some(PiOutput::Composite), "Composite-1", "auto"),
        Some(VideoChoice::Auto),
        "auto from composite"
    );
    assert_eq!(output_change(Some(PiOutput::Hdmi), "auto", "auto"), None);
}

#[test]
fn a_name_that_is_no_pi_4_output_or_a_machine_that_is_no_pi_4_changes_nothing() {
    for name in ["VGA-1", "HDMI-A-3", "DSI-1", ""] {
        assert_eq!(
            output_change(Some(PiOutput::Hdmi), "auto", name),
            None,
            "{name}"
        );
    }
    assert_eq!(
        output_change(Some(PiOutput::Hdmi), "VGA-1", "Composite-1"),
        Some(VideoChoice::Composite),
        "an old value of another machine"
    );
    for (machine, state) in states("HDMI-A-1") {
        if machine != MachineClass::Pi4 {
            assert_eq!(state, None, "{machine:?}");
            assert_eq!(
                output_change(state, "auto", "Composite-1"),
                None,
                "{machine:?}"
            );
        }
    }
}

#[test]
fn a_write_on_a_writable_partition_mounts_nothing() {
    let dir = boot("writable");
    let mut mount = FakeMount::default();
    let done = write(&dir, PiOutput::Composite, &mut mount).expect("write");
    assert_eq!(done.0, Written::Written);
    assert!(mount.calls.is_empty());
    assert_eq!(
        fs::read_to_string(dir.join(OUTPUT_FILE)).expect("file"),
        COMPOSITE_TEXT
    );
    assert_eq!(file_output(&dir), PiOutput::Composite);
    fs::remove_dir_all(&dir).expect("clean");
}

#[test]
fn a_write_on_a_read_only_partition_mounts_it_read_only_again() {
    let dir = boot("read-only");
    let mut mount = FakeMount {
        read_only: true,
        ..FakeMount::default()
    };
    let done = write(&dir, PiOutput::Composite, &mut mount).expect("write");
    assert_eq!(done.0, Written::Written);
    assert!(done.1.is_empty());
    assert_eq!(mount.calls, [true, false]);
    assert!(mount.read_only);
    assert!(!dir.join(TEMP_FILE).exists());
    let back = write(&dir, PiOutput::Hdmi, &mut mount).expect("write back");
    assert_eq!(back.0, Written::Written);
    assert_eq!(fs::read_to_string(dir.join(OUTPUT_FILE)).expect("file"), "");
    assert_eq!(file_output(&dir), PiOutput::Hdmi);
    fs::remove_dir_all(&dir).expect("clean");
}

#[test]
fn a_file_that_gives_the_output_already_is_not_written() {
    let dir = boot("same");
    fs::write(
        dir.join(OUTPUT_FILE),
        format!("# hand edit\n{COMPOSITE_TEXT}"),
    )
    .expect("file");
    let mut mount = FakeMount {
        read_only: true,
        ..FakeMount::default()
    };
    let done = write(&dir, PiOutput::Composite, &mut mount).expect("write");
    assert_eq!(done.0, Written::Unchanged);
    assert!(mount.calls.is_empty());
    assert!(
        fs::read_to_string(dir.join(OUTPUT_FILE))
            .expect("file")
            .starts_with("# hand edit")
    );
    fs::remove_dir_all(&dir).expect("clean");
}

#[test]
fn a_failed_write_keeps_the_old_file_and_mounts_read_only_again() {
    let dir = boot("failed");
    fs::write(dir.join(OUTPUT_FILE), "").expect("old file");
    // A folder in the place of the file: the rename cannot replace it.
    fs::remove_file(dir.join(OUTPUT_FILE)).expect("old file");
    fs::create_dir_all(dir.join(OUTPUT_FILE).join("x")).expect("block");
    let mut mount = FakeMount {
        read_only: true,
        ..FakeMount::default()
    };
    let error = write(&dir, PiOutput::Composite, &mut mount).expect_err("blocked");
    assert!(matches!(error, PiOutputError::Write { .. }), "{error}");
    assert_eq!(mount.calls, [true, false]);
    assert!(mount.read_only);
    assert!(
        !dir.join(TEMP_FILE).exists(),
        "the temporary file of this write is not on shared clusters: it goes"
    );
    fs::remove_dir_all(&dir).expect("clean");
}

/// On FAT a power cut in the rename can leave the temporary name and the
/// file on the same clusters. A removal would then free the clusters of
/// the live file, so the write leaves a leftover for the boot check.
#[test]
fn a_leftover_temporary_file_is_kept_and_the_write_refused() {
    let dir = boot("leftover");
    fs::write(dir.join(OUTPUT_FILE), COMPOSITE_TEXT).expect("live file");
    fs::write(dir.join(TEMP_FILE), COMPOSITE_TEXT).expect("leftover");
    let mut mount = FakeMount {
        read_only: true,
        ..FakeMount::default()
    };
    let error = write(&dir, PiOutput::Hdmi, &mut mount).expect_err("refused");
    assert!(matches!(error, PiOutputError::Leftover { .. }), "{error}");
    assert_eq!(
        fs::read_to_string(dir.join(TEMP_FILE)).expect("leftover"),
        COMPOSITE_TEXT
    );
    assert_eq!(file_output(&dir), PiOutput::Composite);
    assert_eq!(mount.calls, [true, false]);
    fs::remove_dir_all(&dir).expect("clean");
}

#[test]
fn a_mount_table_that_cannot_be_read_is_its_own_error() {
    let dir = boot("table");
    let mut mount = FakeMount {
        fail_table: true,
        ..FakeMount::default()
    };
    let error = write(&dir, PiOutput::Composite, &mut mount).expect_err("no table");
    assert!(matches!(error, PiOutputError::MountTable { .. }), "{error}");
    assert!(mount.calls.is_empty());
    fs::remove_dir_all(&dir).expect("clean");
}

#[test]
fn a_panic_while_the_partition_is_writable_mounts_it_read_only_again() {
    let dir = boot("panic");
    let mut mount = FakeMount {
        read_only: true,
        ..FakeMount::default()
    };
    let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _writable = Writable::open(&mut mount, &dir).expect("read-write");
        panic!("a fault between the two remounts");
    }));
    assert!(unwound.is_err());
    assert_eq!(mount.calls, [true, false]);
    assert!(mount.read_only);
    fs::remove_dir_all(&dir).expect("clean");
}

#[test]
fn a_folder_sync_that_fails_after_the_rename_is_a_written_file() {
    let dir = boot("folder-sync");
    let notes = replace(&dir.join(OUTPUT_FILE), COMPOSITE_TEXT.as_bytes(), |_| {
        Err(io::Error::other("sync refused"))
    })
    .expect("written");
    assert_eq!(file_output(&dir), PiOutput::Composite);
    assert_eq!(notes.len(), 1);
    assert!(notes[0].contains("sync refused"), "{notes:?}");
    fs::remove_dir_all(&dir).expect("clean");
}

#[test]
fn a_refused_remount_writes_nothing() {
    let dir = boot("refused");
    let mut mount = FakeMount {
        read_only: true,
        fail_rw: true,
        ..FakeMount::default()
    };
    let error = write(&dir, PiOutput::Composite, &mut mount).expect_err("refused");
    assert!(matches!(error, PiOutputError::Remount { .. }), "{error}");
    assert_eq!(mount.calls, [true]);
    assert!(!dir.join(OUTPUT_FILE).exists());
    fs::remove_dir_all(&dir).expect("clean");
}

#[test]
fn a_partition_left_writable_is_reported_with_the_written_file() {
    let dir = boot("left");
    let mut mount = FakeMount {
        read_only: true,
        fail_ro: true,
        ..FakeMount::default()
    };
    let done = write(&dir, PiOutput::Composite, &mut mount).expect("write");
    assert_eq!(done.0, Written::Written);
    assert_eq!(done.1.len(), 1, "{:?}", done.1);
    assert_eq!(file_output(&dir), PiOutput::Composite);
    fs::remove_dir_all(&dir).expect("clean");
}

#[test]
fn a_folder_with_no_config_txt_is_not_the_boot_partition() {
    let dir = boot("unmounted");
    fs::remove_file(dir.join(FIRMWARE_CONFIG)).expect("remove");
    let mut mount = FakeMount::default();
    let error = write(&dir, PiOutput::Composite, &mut mount).expect_err("refused");
    assert!(
        matches!(error, PiOutputError::NotBootPartition { .. }),
        "{error}"
    );
    assert!(!dir.join(OUTPUT_FILE).exists());
    fs::remove_dir_all(&dir).expect("clean");
}

#[test]
fn the_mount_table_gives_the_options_of_the_last_mount() {
    let table = "/dev/root / ext4 ro,relatime 0 0\n\
                 /dev/mmcblk0p1 /boot vfat ro,nodev,noatime,fmask=0133 0 0\n";
    assert!(mounted_read_only(table, Path::new("/boot")));
    let again = format!("{table}/dev/mmcblk0p1 /boot vfat rw,nodev,noatime 0 0\n");
    assert!(!mounted_read_only(&again, Path::new("/boot")));
    assert!(
        !mounted_read_only(table, Path::new("/data")),
        "no mount point"
    );
    let roaming = "/dev/sda1 /boot vfat rw,errors=remount-ro 0 0\n";
    assert!(!mounted_read_only(roaming, Path::new("/boot")));
}

#[test]
fn the_switch_at_boot_writes_the_file_and_asks_for_a_reboot() {
    let dir = boot("switch");
    let mut mount = FakeMount::default();
    let mut lines = Vec::new();
    let reboot = switch_at_boot(&dir, PiOutput::Hdmi, None, true, true, &mut mount, |l| {
        lines.push(l)
    });
    assert!(reboot);
    assert_eq!(file_output(&dir), PiOutput::Composite);
    // The second boot came up on HDMI all the same: no second reboot.
    let again = switch_at_boot(&dir, PiOutput::Hdmi, None, true, true, &mut mount, |l| {
        lines.push(l)
    });
    assert!(!again);
    fs::remove_dir_all(&dir).expect("clean");
}

#[test]
fn the_switch_at_boot_writes_nothing_with_no_power_control_or_a_failed_write() {
    let dir = boot("no-power");
    let mut mount = FakeMount::default();
    let mut lines = Vec::new();
    let named = Some("Composite-1");
    assert!(!switch_at_boot(
        &dir,
        PiOutput::Hdmi,
        named,
        false,
        false,
        &mut mount,
        |l| lines.push(l)
    ));
    assert!(!dir.join(OUTPUT_FILE).exists());
    fs::remove_file(dir.join(FIRMWARE_CONFIG)).expect("unmount");
    assert!(!switch_at_boot(
        &dir,
        PiOutput::Hdmi,
        named,
        false,
        true,
        &mut mount,
        |l| lines.push(l)
    ));
    assert!(
        lines.iter().any(|l| l.contains("the output stays")),
        "{lines:?}"
    );
    fs::remove_dir_all(&dir).expect("clean");
}

#[test]
fn the_state_of_a_run_follows_its_connector_on_a_pi_4_only() {
    assert_eq!(
        run_state(MachineClass::Pi4, "Composite-1"),
        Some(PiOutput::Composite)
    );
    assert_eq!(
        run_state(MachineClass::Pi4, "HDMI-A-2"),
        Some(PiOutput::Hdmi)
    );
    assert_eq!(run_state(MachineClass::Pi5, "Composite-1"), None);
    assert_eq!(run_state(MachineClass::Pc, "HDMI-A-1"), None);
}

/// The Pi scenes of the UI show the texts of the app.
#[test]
fn the_pi_scenes_show_the_texts_of_the_app() {
    use crate::output_start::not_driven_notice;
    use neptron_ui::screens::pi_texts;

    assert_eq!(RESTARTING, pi_texts::RESTARTING);
    assert_eq!(CHANGE_QUESTION, pi_texts::CHANGE_QUESTION);
    assert_eq!(CHANGE_MESSAGE, pi_texts::CHANGE_MESSAGE);
    assert_eq!(NOT_CHANGED_NOTICE, pi_texts::NOT_CHANGED);
    assert_eq!(NEXT_START_NOTICE, pi_texts::NEXT_START);
    assert_eq!(
        not_driven_notice(Some(PiOutput::Hdmi), "Composite-1"),
        pi_texts::STAYS_ON_HDMI
    );
    assert_eq!(
        not_driven_notice(Some(PiOutput::Composite), "HDMI-A-1"),
        pi_texts::STAYS_ON_COMPOSITE
    );
    assert_eq!(
        not_driven_notice(None, "Composite-1"),
        pi_texts::NOT_HERE_COMPOSITE
    );
    assert_eq!(not_driven_notice(None, "HDMI-A-2"), pi_texts::NOT_HERE_HDMI);
    assert_eq!(
        crate::devices::NO_BOARD_SOUND_NOTICE,
        pi_texts::NO_BOARD_SOUND
    );
    assert_eq!(crate::pages::NOT_ON_BOARD, pi_texts::NOT_ON_BOARD);
    let entries: Vec<String> = ["auto"]
        .into_iter()
        .map(str::to_owned)
        .chain(listed_outputs(Some(PiOutput::Hdmi), &[]))
        .collect();
    assert_eq!(entries, pi_texts::PI4_OUTPUTS);
}
