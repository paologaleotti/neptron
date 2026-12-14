//! The beep of the recovery hold at power-on in a run, in the game list:
//! the whole beep on the sound card at its fixed level, also at volume 0,
//! and its steps on the PC speaker; a hold that finds the output `auto`
//! beeps too, with no cue on top. A tone device that is absent or fails
//! changes nothing in the recovery.
//!
//! These tests prove the wiring of a run: which fire beeps, on which
//! device, and once. The rule of the level (the beep goes after the gain
//! and through the mute, so no volume scales it) is proved in a game by
//! the pipeline tests of `neptron-audio`; in the game list the beep goes
//! to the sink with no gain stage, and these tests see it whole.

use std::path::Path;
use std::sync::Arc;

use neptron::Outcome;
use neptron::beep::ToneSource;
use neptron::boot_write::PC_MARKER;
use neptron_audio::{INPUT_EVENT_BYTES, beep_samples};
use neptron_input::BLIND_RECOVERY_HOLD_NS;
use neptron_library::MachineClass;
use neptron_testkit::{AudioOptions, FakeAudio};
use neptron_types::Control;

use crate::rig::{Rig, in_child, test_name};

/// The frames that the recovery waits for the end of the run at most: the
/// writer thread writes the files first.
const FRAMES_TO_THE_END: u32 = 1_000;

/// The frames of the hold at 60 Hz, and a margin.
const HOLD_FRAMES: u32 = (BLIND_RECOVERY_HOLD_NS / 16_000_000) as u32 + 30;

/// A PC whose `neptron.toml` names `HDMI-A-1`, with the volume at 0 in the
/// global file and a fake sound card that keeps its samples.
fn pc_rig(dir: &Path) -> Rig {
    let mut rig = Rig::new(dir);
    rig.machine = Some(MachineClass::Pc);
    rig.output = "HDMI-A-1".to_owned();
    rig.audio = FakeAudio::with_options(
        rig.clock.clone(),
        48_000,
        AudioOptions {
            capacity_frames: 6_144,
            device_rate_mhz: None,
            keep_samples: true,
        },
    );
    std::fs::create_dir_all(&rig.paths.boot).expect("boot");
    std::fs::write(rig.paths.boot.join(PC_MARKER), "").expect("marker");
    std::fs::write(rig.paths.boot_file(), "[video]\noutput = \"HDMI-A-1\"\n")
        .expect("neptron.toml");
    neptron::boot_output::write(&rig.paths.boot_output(), "HDMI-A-1", Some("card1"))
        .expect("the output of this boot");
    std::fs::create_dir_all(rig.paths.config()).expect("config");
    std::fs::write(
        rig.paths.config().join("global.toml"),
        "schema_version = 1\n\n[audio]\nvolume = 0\n",
    )
    .expect("the settings");
    rig
}

/// A tone source under `dir` that does not wait: sysfs lists a PC speaker
/// as `event5`, and with `node` its event device is a plain file.
fn tones(dir: &Path, node: bool) -> ToneSource {
    let caps = dir.join("tones/sys/class/input/event5/device/capabilities");
    std::fs::create_dir_all(&caps).expect("sysfs");
    std::fs::write(caps.join("snd"), "6\n").expect("snd");
    if node {
        std::fs::create_dir_all(dir.join("tones/dev/input")).expect("dev");
        std::fs::write(dir.join("tones/dev/input/event5"), b"").expect("node");
    }
    ToneSource {
        sysfs: dir.join("tones/sys"),
        dev: dir.join("tones/dev"),
        pause: Arc::new(|_: u64| {}),
    }
}

/// The tones written to the event device of [`tones`], in hertz.
fn played(dir: &Path) -> Vec<i32> {
    let bytes = std::fs::read(dir.join("tones/dev/input/event5")).expect("the events");
    let at = INPUT_EVENT_BYTES - 4;
    bytes
        .chunks_exact(INPUT_EVENT_BYTES)
        .map(|e| i32::from_ne_bytes([e[at], e[at + 1], e[at + 2], e[at + 3]]))
        .collect()
}

/// A tone source under `dir` whose sysfs lists no input device: a machine
/// with no PC speaker.
fn no_tones(dir: &Path) -> ToneSource {
    std::fs::create_dir_all(dir.join("tones/sys/class/input")).expect("sysfs");
    ToneSource {
        sysfs: dir.join("tones/sys"),
        dev: dir.join("tones/dev"),
        pause: Arc::new(|_: u64| {}),
    }
}

/// Holds the recovery combination from the first frame until the run
/// ends, and gives the outcome.
fn hold_until_the_end(rig: &mut Rig) -> Option<Outcome> {
    rig.boot(None);
    rig.hold(&[Control::Select, Control::Start]);
    (0..HOLD_FRAMES + FRAMES_TO_THE_END).find_map(|_| rig.shell().step())
}

/// The hold at power-on in the game list of a PC at volume 0: the sound
/// card gets the whole beep at its fixed level, the PC speaker gets its
/// steps, and the recovery writes `auto` and restarts as before.
#[test]
#[ignore = "tier 2"]
fn the_hold_at_power_on_beeps_on_both_devices_at_volume_zero() {
    in_child(
        &test_name(
            module_path!(),
            "the_hold_at_power_on_beeps_on_both_devices_at_volume_zero",
        ),
        |dir| {
            let mut rig = pc_rig(dir);
            rig.tones = Some(tones(dir, true));
            let outcome = hold_until_the_end(&mut rig);
            assert!(
                matches!(outcome, Some(Outcome::Relaunch(ref next)) if next.game.is_none()),
                "{outcome:?}"
            );
            rig.finish();
            let heard: Vec<i16> = rig
                .audio
                .samples()
                .into_iter()
                .filter(|s| *s != 0)
                .collect();
            assert_eq!(heard, beep_samples(48_000), "one whole beep");
            assert_eq!(played(dir), [988, 1_319, 0]);
            assert_eq!(
                std::fs::read_to_string(rig.paths.boot_file()).expect("file"),
                "[video]\noutput = \"auto\"\n"
            );
        },
    );
}

/// A PC speaker whose event device does not open: the end of the run
/// logs it, and the recovery writes and restarts as before. The sound
/// card still beeps.
#[test]
#[ignore = "tier 2"]
fn a_tone_device_that_fails_changes_nothing_in_the_recovery() {
    in_child(
        &test_name(
            module_path!(),
            "a_tone_device_that_fails_changes_nothing_in_the_recovery",
        ),
        |dir| {
            let mut rig = pc_rig(dir);
            rig.tones = Some(tones(dir, false));
            let outcome = hold_until_the_end(&mut rig);
            assert!(
                matches!(outcome, Some(Outcome::Relaunch(ref next)) if next.game.is_none()),
                "{outcome:?}"
            );
            let messages = rig.shell.take().expect("a run").finish();
            assert_eq!(messages.len(), 1, "{messages:?}");
            assert!(
                messages[0].starts_with("the beep skips a tone device"),
                "{messages:?}"
            );
            assert!(
                rig.audio.samples().iter().any(|s| *s != 0),
                "the card beeps"
            );
            assert_eq!(
                std::fs::read_to_string(rig.paths.boot_file()).expect("file"),
                "[video]\noutput = \"auto\"\n"
            );
            assert!(
                !rig.paths.boot_output().exists(),
                "the next run chooses again"
            );
        },
    );
}

/// A machine with no tone device: the end of the run logs it once, and
/// the recovery writes `auto` and restarts as before. The sound card
/// still beeps.
#[test]
#[ignore = "tier 2"]
fn no_tone_device_changes_nothing_in_the_recovery() {
    in_child(
        &test_name(
            module_path!(),
            "no_tone_device_changes_nothing_in_the_recovery",
        ),
        |dir| {
            let mut rig = pc_rig(dir);
            rig.tones = Some(no_tones(dir));
            let outcome = hold_until_the_end(&mut rig);
            assert!(
                matches!(outcome, Some(Outcome::Relaunch(ref next)) if next.game.is_none()),
                "{outcome:?}"
            );
            let messages = rig.shell.take().expect("a run").finish();
            assert_eq!(
                messages,
                ["the beep has no tone device (no PC speaker)"],
                "{messages:?}"
            );
            let heard: Vec<i16> = rig
                .audio
                .samples()
                .into_iter()
                .filter(|s| *s != 0)
                .collect();
            assert_eq!(heard, beep_samples(48_000), "the card beeps");
            assert_eq!(
                std::fs::read_to_string(rig.paths.boot_file()).expect("file"),
                "[video]\noutput = \"auto\"\n"
            );
        },
    );
}

/// A hold at power-on in the game list of a PC whose output is `auto`
/// already: the usual blind recovery runs, with no write and no restart,
/// and its sound is the beep alone, on both devices, with no cue on top.
#[test]
#[ignore = "tier 2"]
fn a_hold_at_power_on_with_the_output_auto_beeps_with_no_cue() {
    in_child(
        &test_name(
            module_path!(),
            "a_hold_at_power_on_with_the_output_auto_beeps_with_no_cue",
        ),
        |dir| {
            let mut rig = pc_rig(dir);
            std::fs::write(rig.paths.boot_file(), "[video]\noutput = \"auto\"\n")
                .expect("neptron.toml");
            rig.tones = Some(tones(dir, true));
            rig.boot(None);
            rig.hold(&[Control::Select, Control::Start]);
            for _ in 0..HOLD_FRAMES {
                assert_eq!(rig.shell().step(), None, "no restart");
            }
            rig.release(&[Control::Select, Control::Start]);
            for _ in 0..60 {
                assert_eq!(rig.shell().step(), None, "the run goes on");
            }
            rig.finish();
            let heard: Vec<i16> = rig
                .audio
                .samples()
                .into_iter()
                .filter(|s| *s != 0)
                .collect();
            assert_eq!(heard, beep_samples(48_000), "one whole beep, no cue");
            assert_eq!(played(dir), [988, 1_319, 0]);
            assert_eq!(
                std::fs::read_to_string(rig.paths.boot_file()).expect("file"),
                "[video]\noutput = \"auto\"\n"
            );
        },
    );
}
