//! The start after the launcher killed a run that hung with the keep
//! dialog open (`NEPTRON_PROMPT_HUNG`): it continues the boot on the
//! revert target, with a notice, and counts no failed boot.

use neptron_video::{Phase, SafeReason};

use crate::output::{CRT_ANALOG, sysfs_with_vga};
use crate::rig::{Rig, in_child, test_name};

/// The notice of the start after the kill.
const PROMPT_HUNG: &str = "Display change undone: NEPTRON did not answer.";

/// The boot prompt opens before the first frame. The pulse shows its time
/// left before the first present sets its mode, so a run that hangs in
/// that modeset or in its first flip is still stopped by the launcher.
#[test]
#[ignore = "tier 2"]
fn the_pulse_shows_the_boot_prompt_before_its_first_present() {
    in_child(
        &test_name(
            module_path!(),
            "the_pulse_shows_the_boot_prompt_before_its_first_present",
        ),
        |dir| {
            let mut rig = Rig::new(dir);
            rig.output = "VGA-1".to_owned();
            sysfs_with_vga(&rig.paths.sysfs, CRT_ANALOG);
            write_preset(&rig, "pc_31_120");
            rig.boot(None);
            assert!(matches!(rig.shell().guard().phase(), Phase::Pending(_)));
            assert!(rig.display.mode_calls().is_empty(), "no present yet");
            let left = rig.pulse.prompt_left_ns().expect("the boot prompt");
            assert!(left > 0, "{left}");
            rig.frames(2);
            assert!(!rig.display.mode_calls().is_empty());
            assert!(rig.pulse.prompt_left_ns().is_some());
            rig.finish();
        },
    );
}

fn write_preset(rig: &Rig, preset: &str) {
    let config = rig.paths.config();
    std::fs::create_dir_all(&config).expect("the config folder");
    std::fs::write(
        config.join("global.toml"),
        format!("schema_version = 1\n\n[display]\nmonitor = \"{preset}\"\n"),
    )
    .expect("the settings");
}

/// A boot with the preset `pc_31_120` on a PC CRT with an analog EDID
/// opens the boot prompt. The run dies with the dialog open, as after the
/// SIGKILL of the launcher. The next start never prompts, runs the safe
/// default, shows the notice once, and the record counts no failed boot.
#[test]
#[ignore = "tier 2"]
fn a_start_after_a_hung_prompt_continues_the_boot_with_the_notice() {
    in_child(
        &test_name(
            module_path!(),
            "a_start_after_a_hung_prompt_continues_the_boot_with_the_notice",
        ),
        |dir| {
            let mut rig = Rig::new(dir);
            rig.output = "VGA-1".to_owned();
            sysfs_with_vga(&rig.paths.sysfs, CRT_ANALOG);
            write_preset(&rig, "pc_31_120");
            rig.boot(None);
            rig.frames(2);
            assert!(matches!(rig.shell().guard().phase(), Phase::Pending(_)));
            // The run hangs and the launcher kills it: no clean exit.
            rig.shell = None;
            assert!(
                rig.state_file("video/guard.toml")
                    .contains("run_open = true")
            );

            rig.prompt_hung = true;
            rig.boot(None);
            rig.prompt_hung = false;
            rig.frames(2);
            assert_eq!(
                rig.shell().guard().phase(),
                Phase::Safe(SafeReason::NothingConfirmed),
                "the revert target, with no prompt"
            );
            let notices: Vec<_> = rig
                .shell()
                .snapshot()
                .notices
                .iter()
                .filter(|n| n.text == PROMPT_HUNG)
                .map(|n| n.text.clone())
                .collect();
            assert_eq!(notices.len(), 1, "{notices:?}");
            rig.finish();
            let record = rig.state_file("video/guard.toml");
            assert!(record.contains("failed_boots = 0"), "{record}");
            assert!(record.contains("run_open = false"), "{record}");

            // The settings still name the preset: the next new boot asks
            // again, with no notice of the hang.
            rig.boot(None);
            rig.frames(2);
            assert!(matches!(rig.shell().guard().phase(), Phase::Pending(_)));
            assert!(
                rig.shell()
                    .snapshot()
                    .notices
                    .iter()
                    .all(|n| n.text != PROMPT_HUNG)
            );
            rig.finish();
        },
    );
}
