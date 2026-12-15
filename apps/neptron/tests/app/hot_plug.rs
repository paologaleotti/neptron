//! Another monitor during a run: the display watch reads the connectors
//! on its own thread, and the guard decides again for the new monitor, as
//! at a start that never prompts.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use neptron::NextRun;
use neptron_video::{Phase, SafeReason};

use neptron_kms::{ConnectorProbe, ProbeError, ProbedStatus};
use neptron_types::Control;

use crate::output::{CRT_ANALOG, sysfs_with_vga};
use crate::panel::{PANEL_1080P, sysfs_with_panel};
use crate::rig::{Rig, in_child, test_name};

/// The longest wait for the watch to see the new monitor. The watch reads
/// in real time, so the bound is real time, not a count of frames; a read
/// takes far less.
const WATCH_WAIT_MAX: Duration = Duration::from_secs(60);

/// The screen of the keep dialog in the game list.
const CONFIRM_SCREEN: &str = "confirm";

/// The notice of another monitor that gets the safe picture.
const OTHER_DISPLAY: &str = "Another display: safe picture in use.";

/// Runs frames until `done` holds, for at most [`WATCH_WAIT_MAX`].
fn until_watch(rig: &mut Rig, what: &str, done: impl Fn(&mut Rig) -> bool) {
    let deadline = Instant::now() + WATCH_WAIT_MAX;
    while !done(rig) {
        assert!(
            Instant::now() < deadline,
            "{what} did not happen in {WATCH_WAIT_MAX:?}"
        );
        rig.frames(1);
    }
}

fn other_display_notices(rig: &mut Rig) -> usize {
    rig.shell()
        .snapshot()
        .notices
        .iter()
        .filter(|n| n.text == OTHER_DISPLAY)
        .count()
}

/// Runs frames until the log of the run holds `line`.
fn until_logged(rig: &mut Rig, line: &str) {
    until_watch(rig, line, |r| {
        r.shell()
            .log_lines(usize::MAX)
            .iter()
            .any(|l| l.contains(line))
    });
}

/// The VGA connector of `sysfs_with_vga` reads `disconnected`.
fn unplug_vga(rig: &Rig) {
    std::fs::write(
        rig.paths.sysfs.join("class/drm/card0-VGA-1/status"),
        "disconnected\n",
    )
    .expect("the status");
}

/// The forced probe of the connector `name` of a fake sysfs (the HDMI
/// connector of `sysfs_with_panel`, the VGA connector of
/// `sysfs_with_vga`). It writes the EDID of the monitor on the connector
/// now into the fake sysfs, as the kernel does at a probe. Until a probe,
/// the `edid` file keeps the EDID of the last one.
#[derive(Debug, Clone)]
struct SysfsProbe {
    name: String,
    connector: PathBuf,
    monitor: Arc<Mutex<Vec<u8>>>,
    calls: Arc<AtomicUsize>,
}

impl SysfsProbe {
    /// The probe of `name` in the fake sysfs of `rig`, with the monitor
    /// `edid` on the connector, and its count of calls.
    fn of(rig: &Rig, name: &str, edid: &[u8]) -> (Self, Arc<Mutex<Vec<u8>>>, Arc<AtomicUsize>) {
        let monitor = Arc::new(Mutex::new(edid.to_vec()));
        let calls = Arc::new(AtomicUsize::new(0));
        let probe = Self {
            name: name.to_owned(),
            connector: rig.paths.sysfs.join(format!("class/drm/card0-{name}")),
            monitor: monitor.clone(),
            calls: calls.clone(),
        };
        (probe, monitor, calls)
    }
}

impl ConnectorProbe for SysfsProbe {
    fn connector(&self) -> &str {
        &self.name
    }

    fn probe(&mut self) -> Result<ProbedStatus, ProbeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let failed = |e: std::io::Error| ProbeError::Failed {
            connector: self.name.clone(),
            reason: e.to_string(),
        };
        let status = std::fs::read_to_string(self.connector.join("status")).map_err(failed)?;
        let connected = status.trim() == "connected";
        let edid = if connected {
            self.monitor
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        } else {
            Vec::new()
        };
        std::fs::write(self.connector.join("edid"), edid).map_err(failed)?;
        Ok(if connected {
            ProbedStatus::Connected
        } else {
            ProbedStatus::Disconnected
        })
    }
}

fn write_global(rig: &Rig, text: &str) {
    let config = rig.paths.config();
    std::fs::create_dir_all(&config).expect("the config folder");
    std::fs::write(config.join("global.toml"), text).expect("the settings");
}

/// A PC CRT with an analog EDID and the preset `pc_31_120`, kept. A CRT
/// with no EDID then takes its place on the connector: the run gets the
/// safe default of the preset with the notice. `pc_31_120` has no range
/// under 19 kHz, so that is no signal, with the tone, and never 15 kHz.
#[test]
#[ignore = "tier 2"]
fn a_hot_plug_in_the_list_gives_the_safe_picture_of_the_new_monitor() {
    in_child(
        &test_name(
            module_path!(),
            "a_hot_plug_in_the_list_gives_the_safe_picture_of_the_new_monitor",
        ),
        |dir| {
            let mut rig = Rig::new(dir);
            rig.output = "VGA-1".to_owned();
            sysfs_with_vga(&rig.paths.sysfs, CRT_ANALOG);
            write_global(
                &rig,
                "schema_version = 1\n\n[display]\nmonitor = \"pc_31_120\"\n",
            );
            rig.boot(None);
            rig.frames(2);
            rig.keep();
            assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);
            let kept = rig.display.active_mode().expect("a mode");
            assert!(kept.line_rate_mhz() > 28_000_000, "{kept:?}");

            // A monitor with an EDID that reads none is the same monitor
            // until the connector reads disconnected in between.
            unplug_vga(&rig);
            until_logged(&mut rig, "VGA-1 reads disconnected");
            // The kernel shows an empty EDID file for a monitor with no EDID.
            sysfs_with_vga(&rig.paths.sysfs, &[]);
            let calls = rig.display.mode_calls().len();
            let tone = rig.audio.written_frames();
            until_watch(&mut rig, "the safe picture", |r| {
                r.shell().guard().phase() == Phase::Safe(SafeReason::OtherDisplay)
            });
            rig.frames(10);
            assert_eq!(
                rig.shell().guard().safe().monitor.profile().id,
                "pc_31_120@no_signal"
            );
            assert_eq!(other_display_notices(&mut rig), 1);
            assert_eq!(rig.display.active_mode(), None, "no signal");
            assert_eq!(rig.display.mode_calls().len(), calls, "no mode");
            assert!(rig.audio.written_frames() > tone, "the tone");
            rig.finish();
            let record = rig.state_file("video/guard.toml");
            assert!(record.contains("safe_mode = false"), "{record}");
        },
    );
}

/// The place (VGA-1, no EDID) had `generic_15` kept. A PC CRT with an
/// analog EDID runs the preset `pc_31_120`, kept; a CRT with no EDID then
/// takes its place. The preset is named, so the 15 kHz last known good of
/// that place is not used: the run gets no signal, and never 15 kHz.
#[test]
#[ignore = "tier 2"]
fn a_hot_plug_with_a_fixed_preset_never_takes_a_15_khz_last_known_good() {
    in_child(
        &test_name(
            module_path!(),
            "a_hot_plug_with_a_fixed_preset_never_takes_a_15_khz_last_known_good",
        ),
        |dir| {
            let mut rig = Rig::new(dir);
            rig.output = "VGA-1".to_owned();
            sysfs_with_vga(&rig.paths.sysfs, CRT_ANALOG);
            write_global(
                &rig,
                "schema_version = 1\n\n[display]\nmonitor = \"pc_31_120\"\n",
            );
            let video = rig.paths.state.join("video");
            std::fs::create_dir_all(&video).expect("the state folder");
            std::fs::write(
                video.join("guard.toml"),
                "version = 1\nfailed_boots = 0\nsafe_mode = false\noutput = \"VGA-1\"\nmonitor = \"none\"\n\n[last_known_good]\nkind = \"profile\"\nid = \"generic_15\"\n",
            )
            .expect("the record");
            rig.boot(None);
            rig.frames(2);
            rig.keep();
            assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);

            unplug_vga(&rig);
            until_logged(&mut rig, "VGA-1 reads disconnected");
            sysfs_with_vga(&rig.paths.sysfs, &[]);
            let calls = rig.display.mode_calls().len();
            until_watch(&mut rig, "the safe picture", |r| {
                r.shell().guard().phase() == Phase::Safe(SafeReason::OtherDisplay)
            });
            rig.frames(10);
            assert_eq!(rig.display.active_mode(), None, "no signal");
            assert_eq!(rig.display.mode_calls().len(), calls, "no mode");
            rig.finish();
            let global =
                std::fs::read_to_string(rig.paths.config().join("global.toml")).unwrap_or_default();
            assert!(global.contains("pc_31_120"), "{global}");
        },
    );
}

/// A PC CRT with an analog EDID and the preset `pc_31_120`, kept. Its DDC
/// reads then fail with no disconnect: the run keeps the monitor and its
/// picture, and never drops to 15 kHz.
#[test]
#[ignore = "tier 2"]
fn a_lost_edid_with_no_disconnect_keeps_the_monitor() {
    in_child(
        &test_name(
            module_path!(),
            "a_lost_edid_with_no_disconnect_keeps_the_monitor",
        ),
        |dir| {
            let mut rig = Rig::new(dir);
            rig.output = "VGA-1".to_owned();
            sysfs_with_vga(&rig.paths.sysfs, CRT_ANALOG);
            write_global(
                &rig,
                "schema_version = 1\n\n[display]\nmonitor = \"pc_31_120\"\n",
            );
            rig.boot(None);
            rig.frames(2);
            rig.keep();
            let kept = rig.display.active_mode().expect("a mode");
            let calls = rig.display.mode_calls().len();

            sysfs_with_vga(&rig.paths.sysfs, &[]);
            until_logged(&mut rig, "VGA-1 gives no EDID");
            rig.frames(10);
            assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);
            assert_eq!(other_display_notices(&mut rig), 0);
            assert_eq!(rig.display.active_mode(), Some(kept));
            assert_eq!(rig.display.mode_calls().len(), calls, "no modeset");

            // The EDID reads again: the same monitor, nothing to do.
            sysfs_with_vga(&rig.paths.sysfs, CRT_ANALOG);
            rig.frames(10);
            assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);
            rig.finish();
        },
    );
}

/// A flat panel runs `auto`, and the user picks `pc_31_120`: the keep
/// dialog opens. The panel is swapped for a display with no EDID while
/// the dialog is open. The change goes back with no revert notice, the
/// dialog closes, and the settings keep `auto`: the change is never
/// written.
#[test]
#[ignore = "tier 2"]
fn another_monitor_with_the_keep_dialog_open_takes_the_change_back() {
    in_child(
        &test_name(
            module_path!(),
            "another_monitor_with_the_keep_dialog_open_takes_the_change_back",
        ),
        |dir| {
            let mut rig = Rig::new(dir);
            rig.output = "HDMI-A-1".to_owned();
            sysfs_with_panel(&rig.paths.sysfs, PANEL_1080P);
            rig.boot(None);
            rig.frames(2);
            assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);
            rig.until(600, "the scan", |r| {
                !r.shell().snapshot().systems.is_empty()
            });
            rig.focus("Settings");
            rig.tap(&[Control::A]);
            rig.focus("Display");
            rig.tap(&[Control::A]);
            rig.focus("Screen type");
            rig.tap(&[Control::A]);
            rig.focus("PC 31 kHz");
            rig.tap(&[Control::A]);
            assert!(matches!(rig.shell().guard().phase(), Phase::Pending(_)));
            assert_eq!(rig.screen(), CONFIRM_SCREEN);
            assert_eq!(rig.shell().config().text("display.monitor"), "pc_31_120");

            std::fs::write(
                rig.paths.sysfs.join("class/drm/card0-HDMI-A-1/status"),
                "disconnected\n",
            )
            .expect("the status");
            until_logged(&mut rig, "HDMI-A-1 reads disconnected");
            sysfs_with_panel(&rig.paths.sysfs, &[]);
            until_watch(&mut rig, "the new monitor", |r| {
                r.shell().guard().pending().is_none()
            });
            rig.frames(4);
            assert_ne!(rig.screen(), CONFIRM_SCREEN, "the dialog closed");
            assert_eq!(rig.shell().config().text("display.monitor"), "auto");
            assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);
            // A display with no EDID and no Screen type gets no signal.
            assert_eq!(
                rig.shell().guard().active().monitor.profile().id,
                "auto@no_screen_type"
            );
            assert_eq!(rig.display.active_mode(), None, "no signal");
            let notices: Vec<String> = rig
                .shell()
                .snapshot()
                .notices
                .iter()
                .map(|n| n.text.clone())
                .collect();
            assert!(
                notices.iter().all(|n| !n.contains("undone")),
                "no revert notice: {notices:?}"
            );
            rig.finish();
            let global =
                std::fs::read_to_string(rig.paths.config().join("global.toml")).unwrap_or_default();
            assert!(!global.contains("pc_31_120"), "{global}");
        },
    );
}

/// An HDMI output with no EDID and `auto` gets no signal. A flat panel
/// that reports its EDID is then plugged in: it is trusted with `auto`,
/// so it gets the settings, its native mode, with no notice.
#[test]
#[ignore = "tier 2"]
fn a_hot_plug_to_a_trusted_panel_gives_the_settings() {
    in_child(
        &test_name(
            module_path!(),
            "a_hot_plug_to_a_trusted_panel_gives_the_settings",
        ),
        |dir| {
            let mut rig = Rig::new(dir);
            rig.output = "HDMI-A-1".to_owned();
            sysfs_with_panel(&rig.paths.sysfs, &[]);
            rig.boot(None);
            rig.frames(2);
            assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);
            assert_eq!(rig.display.active_mode(), None, "no signal");

            sysfs_with_panel(&rig.paths.sysfs, PANEL_1080P);
            until_watch(&mut rig, "the panel mode", |r| {
                r.display
                    .active_mode()
                    .is_some_and(|m| (m.hactive, m.vactive) == (1920, 1080))
            });
            assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);
            assert_eq!(other_display_notices(&mut rig), 0);
            rig.finish();
        },
    );
}

/// A game runs on an HDMI output with no EDID. A flat panel is plugged
/// in: the game keeps running, in a mode of the panel.
#[test]
#[ignore = "tier 2"]
fn a_game_keeps_running_after_a_hot_plug() {
    in_child(
        &test_name(module_path!(), "a_game_keeps_running_after_a_hot_plug"),
        |dir| {
            let mut rig = Rig::new(dir);
            rig.output = "HDMI-A-1".to_owned();
            sysfs_with_panel(&rig.paths.sysfs, &[]);
            rig.boot(None);
            rig.scanned();
            rig.finish();
            let next = NextRun {
                pads: Vec::new(),
                game: Some(neptron::relaunch::GameRef {
                    system: "nes".to_owned(),
                    path: "nes/Test Game.nes".to_owned(),
                }),
                notice: None,
            };
            rig.boot(Some(next));
            rig.frames(30);
            assert!(rig.shell().in_game());

            sysfs_with_panel(&rig.paths.sysfs, PANEL_1080P);
            until_watch(&mut rig, "a panel mode", |r| {
                r.display.active_mode().is_some_and(|m| m.vactive >= 480)
            });
            rig.frames(30);
            assert!(rig.shell().in_game(), "the game keeps running");
            assert!(!rig.shell().paused());
            assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);
            rig.finish();
        },
    );
}

/// An HDMI output with no EDID. The monitor is unplugged and a flat panel
/// is plugged in: the `status` file follows, and the `edid` file keeps the
/// empty EDID of the last probe. Only the forced probe after the change
/// shows the panel, and the run then takes its settings.
#[test]
#[ignore = "tier 2"]
fn a_monitor_behind_a_stale_edid_is_seen_after_the_probe() {
    in_child(
        &test_name(
            module_path!(),
            "a_monitor_behind_a_stale_edid_is_seen_after_the_probe",
        ),
        |dir| {
            let mut rig = Rig::new(dir);
            rig.output = "HDMI-A-1".to_owned();
            sysfs_with_panel(&rig.paths.sysfs, &[]);
            let connector = rig.paths.sysfs.join("class/drm/card0-HDMI-A-1");
            let (probe, monitor, calls) = SysfsProbe::of(&rig, "HDMI-A-1", &[]);
            rig.probe = Some(Box::new(probe));
            rig.boot(None);
            rig.frames(2);
            assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);
            assert_eq!(rig.display.active_mode(), None, "no signal");

            std::fs::write(connector.join("status"), "disconnected\n").expect("the status");
            until_logged(&mut rig, "HDMI-A-1 reads disconnected");
            *monitor.lock().unwrap_or_else(PoisonError::into_inner) = PANEL_1080P.to_vec();
            std::fs::write(connector.join("status"), "connected\n").expect("the status");
            until_watch(&mut rig, "the panel mode", |r| {
                r.display
                    .active_mode()
                    .is_some_and(|m| (m.hactive, m.vactive) == (1920, 1080))
            });
            assert!(calls.load(Ordering::SeqCst) >= 1);
            assert!(
                rig.shell()
                    .log_lines(usize::MAX)
                    .iter()
                    .any(|l| l.contains("HDMI-A-1 probed after a change: connected")),
                "{:?}",
                rig.shell().log_lines(usize::MAX)
            );
            assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);
            assert_eq!(other_display_notices(&mut rig), 0);
            rig.finish();
        },
    );
}

/// The frames of the hold of the blind recovery at 60 Hz, and a margin.
const RECOVERY_HOLD_FRAMES: u32 = (neptron_input::BLIND_RECOVERY_HOLD_NS / 16_000_000) as u32 + 30;

/// A KVM switch: the monitor on the HDMI connector changes and the
/// `status` file stays `connected`, so no read sees a change and the
/// `edid` file keeps the empty EDID of the monitor before. The blind
/// recovery asks the watch for a probe, and its safe default is the one of
/// the panel on the connector now, not the 15 kHz one of the monitor
/// before.
#[test]
#[ignore = "tier 2"]
fn the_blind_recovery_probes_a_monitor_behind_a_kvm_switch() {
    in_child(
        &test_name(
            module_path!(),
            "the_blind_recovery_probes_a_monitor_behind_a_kvm_switch",
        ),
        |dir| {
            let mut rig = Rig::new(dir);
            rig.output = "HDMI-A-1".to_owned();
            sysfs_with_panel(&rig.paths.sysfs, &[]);
            let (probe, monitor, calls) = SysfsProbe::of(&rig, "HDMI-A-1", &[]);
            rig.probe = Some(Box::new(probe));
            rig.boot(None);
            rig.frames(2);
            assert_eq!(rig.display.active_mode(), None, "no signal");

            *monitor.lock().unwrap_or_else(PoisonError::into_inner) = PANEL_1080P.to_vec();
            rig.frames(120);
            assert_eq!(calls.load(Ordering::SeqCst), 0, "no change of the status");
            rig.hold(&[Control::Select, Control::Start]);
            rig.until(RECOVERY_HOLD_FRAMES, "the recovery", |r| {
                r.shell().guard().phase() == Phase::Safe(SafeReason::Recovery)
            });
            rig.release(&[Control::Select, Control::Start]);
            rig.frames(2);
            assert_eq!(calls.load(Ordering::SeqCst), 1, "one probe at the recovery");
            let mode = rig.display.active_mode().expect("a mode");
            assert_eq!((mode.hactive, mode.vactive), (1920, 1080), "{mode:?}");
            assert!(
                rig.shell()
                    .log_lines(usize::MAX)
                    .iter()
                    .any(|l| l.contains("HDMI-A-1 probed at the recovery: connected")),
                "{:?}",
                rig.shell().log_lines(usize::MAX)
            );

            // The watch reads on: the reads after the probe find the panel
            // that the recovery found, so they start no change.
            let modes = rig.display.mode_calls().len();
            rig.frames(WATCH_PERIODS_AFTER * FRAMES_PER_PERIOD);
            assert_eq!(calls.load(Ordering::SeqCst), 1, "no second probe");
            assert!(
                !rig.shell()
                    .log_lines(usize::MAX)
                    .iter()
                    .any(|l| l.contains("another monitor")),
                "{:?}",
                rig.shell().log_lines(usize::MAX)
            );
            assert_eq!(rig.display.mode_calls().len(), modes, "no other mode");
            let mode = rig.display.active_mode().expect("a mode");
            assert_eq!((mode.hactive, mode.vactive), (1920, 1080), "{mode:?}");
            assert_eq!(
                rig.shell().guard().phase(),
                Phase::Safe(SafeReason::Recovery)
            );
            rig.finish();
        },
    );
}

/// The periods of the watch that a test runs after the recovery.
const WATCH_PERIODS_AFTER: u32 = 6;

/// The frames of one period of the watch at 60 Hz, and a margin.
const FRAMES_PER_PERIOD: u32 = 70;

/// The dangerous direction behind a KVM switch: the `edid` file keeps the
/// EDID of a 31 kHz PC CRT, and a 15 kHz tube with no EDID is on the
/// connector now, with the status `connected` all the time. The probe at
/// the recovery clears the EDID, and with no Screen type the recovery
/// gives no signal. No mode reaches the tube.
#[test]
#[ignore = "tier 2"]
fn the_blind_recovery_behind_a_kvm_switch_never_gives_a_tube_31_khz() {
    in_child(
        &test_name(
            module_path!(),
            "the_blind_recovery_behind_a_kvm_switch_never_gives_a_tube_31_khz",
        ),
        |dir| {
            let mut rig = Rig::new(dir);
            rig.output = "VGA-1".to_owned();
            sysfs_with_vga(&rig.paths.sysfs, CRT_ANALOG);
            let (probe, monitor, calls) = SysfsProbe::of(&rig, "VGA-1", CRT_ANALOG);
            rig.probe = Some(Box::new(probe));
            rig.boot(None);
            rig.frames(2);
            if rig.screen() == CONFIRM_SCREEN {
                rig.keep();
            }
            let kept = rig.display.active_mode().expect("a mode");
            assert!(kept.line_rate_mhz() > 28_000_000, "{kept:?}");

            monitor
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clear();
            rig.frames(120);
            assert_eq!(calls.load(Ordering::SeqCst), 0, "no change of the status");
            let modes = rig.display.mode_calls().len();
            rig.hold(&[Control::Select, Control::Start]);
            rig.until(RECOVERY_HOLD_FRAMES, "the recovery", |r| {
                r.shell().guard().phase() == Phase::Safe(SafeReason::Recovery)
            });
            rig.release(&[Control::Select, Control::Start]);
            rig.frames(WATCH_PERIODS_AFTER * FRAMES_PER_PERIOD);
            assert!(
                calls.load(Ordering::SeqCst) >= 1,
                "the probe at the recovery"
            );
            assert!(
                rig.shell()
                    .log_lines(usize::MAX)
                    .iter()
                    .any(|l| l.contains("VGA-1 probed at the recovery: connected")),
                "{:?}",
                rig.shell().log_lines(usize::MAX)
            );
            assert_eq!(
                rig.shell().guard().safe().monitor.profile().id,
                "auto@no_screen_type"
            );
            let after = &rig.display.mode_calls()[modes..];
            assert!(after.is_empty(), "no mode after the recovery: {after:?}");
            assert_eq!(rig.display.active_mode(), None, "no signal");
            rig.finish();
        },
    );
}

/// A flat panel runs `auto` on HDMI. An HDMI-to-VGA adapter that passes
/// the analog EDID of a PC CRT then takes its place on the connector. The
/// caps of the engine follow it as at a boot on it: the lowest pixel clock
/// goes up to the floor of a converter, and the output is off until a boot
/// shows its prompt.
#[test]
#[ignore = "tier 2"]
fn a_converter_that_comes_during_a_run_gets_the_clock_floor() {
    in_child(
        &test_name(
            module_path!(),
            "a_converter_that_comes_during_a_run_gets_the_clock_floor",
        ),
        |dir| {
            const CONVERTER_PCLOCK_MIN_HZ: u32 = 25_000_000;
            let mut rig = Rig::new(dir);
            rig.output = "HDMI-A-1".to_owned();
            sysfs_with_panel(&rig.paths.sysfs, PANEL_1080P);
            rig.boot(None);
            rig.frames(2);
            assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);
            let engine_floor = |r: &mut Rig| {
                let engine = r.shell().engine().expect("an engine");
                (
                    engine.caps().pclock_min_hz,
                    engine.odren().caps().pclock_min_hz,
                )
            };
            let (before, _) = engine_floor(&mut rig);
            assert!(before < CONVERTER_PCLOCK_MIN_HZ, "{before}");

            std::fs::write(
                rig.paths.sysfs.join("class/drm/card0-HDMI-A-1/status"),
                "disconnected\n",
            )
            .expect("the status");
            until_logged(&mut rig, "HDMI-A-1 reads disconnected");
            sysfs_with_panel(&rig.paths.sysfs, CRT_ANALOG);
            until_logged(&mut rig, "another monitor on HDMI-A-1");
            rig.frames(4);
            let (engine, policy) = engine_floor(&mut rig);
            assert!(engine >= CONVERTER_PCLOCK_MIN_HZ, "{engine}");
            assert!(policy >= CONVERTER_PCLOCK_MIN_HZ, "{policy}");
            assert_eq!(rig.display.active_mode(), None, "no signal");
            rig.finish();
        },
    );
}

/// Opens Settings > Display > Screen type from the home screen or the
/// Display page, and picks `label`.
fn pick_screen_type(rig: &mut Rig, label: &str) {
    while rig.screen() == "notice" {
        rig.tap(&[Control::A]);
    }
    if rig.screen() != "display" {
        rig.focus("Settings");
        rig.tap(&[Control::A]);
        rig.focus("Display");
        rig.tap(&[Control::A]);
    }
    rig.focus("Screen type");
    rig.tap(&[Control::A]);
    rig.focus(label);
    rig.tap(&[Control::A]);
}

/// A PC CRT with an analog EDID and the preset `pc_31_120`, kept. Once the
/// EDID counts as lost (two failed reads in a row), the picture stays, but
/// a pick of `auto` gives no mode from the EDID that is gone: it is the no
/// signal of a display with no Screen type. When the EDID reads again, a
/// pick of `auto` gives the profile of the EDID again.
#[test]
#[ignore = "tier 2"]
fn a_lost_edid_gives_no_new_mode_from_it() {
    in_child(
        &test_name(module_path!(), "a_lost_edid_gives_no_new_mode_from_it"),
        |dir| {
            const EDID_PROFILE: &str = "edid_npt_0071";
            let start = |dir: &std::path::Path| {
                let mut rig = Rig::new(dir);
                rig.output = "VGA-1".to_owned();
                sysfs_with_vga(&rig.paths.sysfs, CRT_ANALOG);
                write_global(
                    &rig,
                    "schema_version = 1\n\n[display]\nmonitor = \"pc_31_120\"\n",
                );
                rig.boot(None);
                rig.frames(2);
                rig.keep();
                rig.scanned();
                rig
            };
            let picked = |rig: &mut Rig| rig.shell().guard().active().monitor.clone();

            let mut rig = start(dir);
            let kept = picked(&mut rig);
            sysfs_with_vga(&rig.paths.sysfs, &[]);
            until_logged(&mut rig, "VGA-1 gives no EDID");
            rig.frames(10);
            assert_eq!(picked(&mut rig), kept, "the picture stays");
            pick_screen_type(&mut rig, "Auto");
            assert!(rig.shell().guard().pending().is_some());
            let lost = picked(&mut rig);
            assert!(
                lost.lacks_screen_type(),
                "no mode from a lost EDID: {lost:?}"
            );
            rig.until(4 * crate::panel::CONFIRM_WINDOW_FRAMES, "the revert", |r| {
                r.shell().guard().pending().is_none()
            });
            assert_eq!(picked(&mut rig), kept);

            sysfs_with_vga(&rig.paths.sysfs, CRT_ANALOG);
            until_logged(&mut rig, "VGA-1 gives its EDID again");
            pick_screen_type(&mut rig, "Auto");
            assert_eq!(picked(&mut rig).profile().id, EDID_PROFILE);
            rig.finish();
        },
    );
}
