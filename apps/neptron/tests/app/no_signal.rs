//! A named fixed-frequency preset on a display with no EDID: its safe
//! default is no signal, with the tone, and its prompt opens again at each
//! boot and at the blind recovery until the user keeps it.

use neptron_backend::Clock;
use neptron_input::BLIND_RECOVERY_HOLD_NS;
use neptron_types::Control;
use neptron_video::{Phase, SafeReason};

use neptron::NextRun;
use neptron::shell::UNPACED_FRAME_NS;

use crate::output::sysfs_with_vga;
use crate::panel::CONFIRM_WINDOW_FRAMES;
use crate::rig::{Rig, in_child, test_name};

/// The frames of the recovery hold at 60 Hz, and a margin.
const HOLD_FRAMES: u32 = (BLIND_RECOVERY_HOLD_NS / 16_000_000) as u32 + 30;

/// The lowest line rate of `pc_31_120`, in millihertz.
const PC_31_LINE_RATE_MIN_MHZ: u64 = 30_000_000;

/// A VGA output with a monitor that gives no EDID, and `pc_31_120` named.
fn fixed_rig(dir: &std::path::Path) -> Rig {
    let mut rig = Rig::new(dir);
    rig.output = "VGA-1".to_owned();
    sysfs_with_vga(&rig.paths.sysfs, &[]);
    let config = rig.paths.config();
    std::fs::create_dir_all(&config).expect("the config folder");
    std::fs::write(
        config.join("global.toml"),
        "schema_version = 1\n\n[display]\nmonitor = \"pc_31_120\"\n",
    )
    .expect("the settings");
    rig
}

/// A record whose place (VGA-1, no EDID) has the last known good
/// `generic_15`: a 15 kHz tube was kept there before.
fn kept_15_khz_before(rig: &Rig) {
    let video = rig.paths.state.join("video");
    std::fs::create_dir_all(&video).expect("the state folder");
    std::fs::write(
        video.join("guard.toml"),
        "version = 1\nfailed_boots = 0\nsafe_mode = false\noutput = \"VGA-1\"\nmonitor = \"none\"\n\n[last_known_good]\nkind = \"profile\"\nid = \"generic_15\"\n",
    )
    .expect("the record");
}

/// The settings still name the preset.
fn assert_the_preset_stays(rig: &Rig) {
    let global =
        std::fs::read_to_string(rig.paths.config().join("global.toml")).expect("the settings");
    assert!(global.contains("pc_31_120"), "the preset stays: {global}");
}

fn game() -> NextRun {
    NextRun {
        pads: Vec::new(),
        game: Some(neptron::relaunch::GameRef {
            system: "nes".to_owned(),
            path: "nes/Test Game.nes".to_owned(),
        }),
        notice: None,
    }
}

fn wait_for_the_revert(rig: &mut Rig) {
    rig.until(4 * CONFIRM_WINDOW_FRAMES, "the revert", |r| {
        !matches!(r.shell().guard().phase(), Phase::Pending(_))
    });
}

/// Every mode on the wire is a mode of the preset, never 15 kHz, and the
/// output is off now.
fn assert_no_signal_and_never_15_khz(rig: &mut Rig) {
    rig.frames(5);
    assert_eq!(rig.display.active_mode(), None, "no signal");
    assert!(!rig.display.blank_calls().is_empty());
    for call in rig.display.mode_calls() {
        assert!(
            call.requested.line_rate_mhz() >= PC_31_LINE_RATE_MIN_MHZ,
            "call {} is under the preset: {:?}",
            call.call,
            call.requested
        );
    }
}

#[test]
#[ignore = "tier 2"]
fn an_unanswered_fixed_preset_gives_no_signal_and_asks_again() {
    in_child(
        &test_name(
            module_path!(),
            "an_unanswered_fixed_preset_gives_no_signal_and_asks_again",
        ),
        |dir| {
            let mut rig = fixed_rig(dir);
            rig.boot(None);
            assert!(matches!(rig.shell().guard().phase(), Phase::Pending(_)));
            assert!(rig.shell().guard().gives_no_signal());
            rig.frames(2);
            let shown = rig.display.active_mode().expect("the preset");
            assert!(shown.line_rate_mhz() >= PC_31_LINE_RATE_MIN_MHZ);
            let before = rig.audio.written_frames();
            wait_for_the_revert(&mut rig);
            assert_eq!(
                rig.shell().guard().phase(),
                Phase::Safe(SafeReason::NothingConfirmed)
            );
            assert_no_signal_and_never_15_khz(&mut rig);
            assert!(rig.audio.written_frames() > before, "the tone");
            // The loop goes on with no picture.
            let frame = rig.shell().frame();
            rig.frames(10);
            assert!(rig.shell().frame() > frame);
            rig.finish();
            let global = std::fs::read_to_string(rig.paths.config().join("global.toml"))
                .expect("the settings");
            assert!(global.contains("pc_31_120"), "the preset stays: {global}");

            rig.boot(None);
            assert!(
                matches!(rig.shell().guard().phase(), Phase::Pending(_)),
                "the next boot asks again"
            );
            rig.finish();
        },
    );
}

#[test]
#[ignore = "tier 2"]
fn a_kept_fixed_preset_needs_no_prompt() {
    in_child(
        &test_name(module_path!(), "a_kept_fixed_preset_needs_no_prompt"),
        |dir| {
            let mut rig = fixed_rig(dir);
            rig.boot(None);
            rig.frames(2);
            rig.keep();
            assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);
            rig.finish();
            rig.boot(None);
            rig.frames(2);
            assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);
            let mode = rig.display.active_mode().expect("the preset");
            assert!(mode.line_rate_mhz() >= PC_31_LINE_RATE_MIN_MHZ);
            rig.finish();
        },
    );
}

/// The kept preset, then the blind recovery: the preset waits for a Keep
/// with the tone, and with no Keep the output goes off. The next boot is
/// in safe mode and asks for the preset again; a Keep ends safe mode.
#[test]
#[ignore = "tier 2"]
fn the_recovery_with_a_fixed_preset_tries_it_again() {
    in_child(
        &test_name(
            module_path!(),
            "the_recovery_with_a_fixed_preset_tries_it_again",
        ),
        |dir| {
            let mut rig = fixed_rig(dir);
            rig.boot(None);
            rig.frames(2);
            rig.keep();
            let before = rig.audio.written_frames();
            rig.hold(&[Control::Select, Control::Start]);
            rig.until(HOLD_FRAMES, "the recovery", |r| {
                matches!(r.shell().guard().phase(), Phase::Pending(_))
            });
            rig.release(&[Control::Select, Control::Start]);
            assert!(rig.audio.written_frames() > before, "the tone");
            wait_for_the_revert(&mut rig);
            assert_eq!(
                rig.shell().guard().phase(),
                Phase::Safe(SafeReason::Recovery)
            );
            assert_no_signal_and_never_15_khz(&mut rig);
            rig.finish();
            let record = rig.state_file("video/guard.toml");
            assert!(record.contains("safe_mode = true"), "{record}");

            rig.boot(None);
            assert!(
                matches!(rig.shell().guard().phase(), Phase::Pending(_)),
                "safe mode asks for the preset"
            );
            rig.frames(2);
            rig.keep();
            assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);
            rig.finish();
            let record = rig.state_file("video/guard.toml");
            assert!(record.contains("safe_mode = false"), "{record}");
        },
    );
}

/// The place had `generic_15` kept, and the settings now name
/// `pc_31_120`. The boot prompt goes back to no signal, never to the
/// 15 kHz monitor of the record, and writes no setting.
#[test]
#[ignore = "tier 2"]
fn the_boot_prompt_of_a_fixed_preset_never_reverts_to_a_15_khz_last_known_good() {
    in_child(
        &test_name(
            module_path!(),
            "the_boot_prompt_of_a_fixed_preset_never_reverts_to_a_15_khz_last_known_good",
        ),
        |dir| {
            let mut rig = fixed_rig(dir);
            kept_15_khz_before(&rig);
            rig.boot(None);
            assert!(matches!(rig.shell().guard().phase(), Phase::Pending(_)));
            rig.frames(2);
            wait_for_the_revert(&mut rig);
            assert_eq!(
                rig.shell().guard().phase(),
                Phase::Safe(SafeReason::NothingConfirmed)
            );
            assert_no_signal_and_never_15_khz(&mut rig);
            rig.finish();
            assert_the_preset_stays(&rig);
            let record = rig.state_file("video/guard.toml");
            assert!(
                record.contains("generic_15"),
                "the place keeps its entry: {record}"
            );
        },
    );
}

/// The same place and settings, and a relaunch into a game with no boot
/// prompt before it: the game runs on no signal, paced by the clock, and
/// never on the 15 kHz monitor of the record.
#[test]
#[ignore = "tier 2"]
fn a_game_run_of_a_fixed_preset_never_takes_a_15_khz_last_known_good() {
    in_child(
        &test_name(
            module_path!(),
            "a_game_run_of_a_fixed_preset_never_takes_a_15_khz_last_known_good",
        ),
        |dir| {
            let mut rig = fixed_rig(dir);
            kept_15_khz_before(&rig);
            rig.boot(Some(game()));
            assert_eq!(
                rig.shell().guard().phase(),
                Phase::Safe(SafeReason::NothingConfirmed)
            );
            let start = rig.clock.now_ns();
            let frame = rig.shell().frame();
            rig.frames(30);
            assert!(rig.shell().frame() >= frame + 30, "the game runs");
            assert!(
                rig.clock.now_ns() - start >= 30 * UNPACED_FRAME_NS,
                "paced by the clock"
            );
            assert_no_signal_and_never_15_khz(&mut rig);
            rig.finish();
            assert_the_preset_stays(&rig);
        },
    );
}

/// The same place and settings: the run hangs with the boot prompt open,
/// and the start after it continues on no signal, never on the 15 kHz
/// monitor of the record.
#[test]
#[ignore = "tier 2"]
fn the_start_after_a_hung_prompt_of_a_fixed_preset_never_takes_a_15_khz_last_known_good() {
    in_child(
        &test_name(
            module_path!(),
            "the_start_after_a_hung_prompt_of_a_fixed_preset_never_takes_a_15_khz_last_known_good",
        ),
        |dir| {
            let mut rig = fixed_rig(dir);
            kept_15_khz_before(&rig);
            rig.boot(None);
            rig.frames(2);
            assert!(matches!(rig.shell().guard().phase(), Phase::Pending(_)));
            rig.shell = None;
            rig.prompt_hung = true;
            rig.boot(None);
            rig.prompt_hung = false;
            assert_eq!(
                rig.shell().guard().phase(),
                Phase::Safe(SafeReason::NothingConfirmed)
            );
            assert_no_signal_and_never_15_khz(&mut rig);
            rig.finish();
            assert_the_preset_stays(&rig);
        },
    );
}
