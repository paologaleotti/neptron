//! The speed that the session reports for the notices: every core frame
//! over the window, in wait and in late pacing, with the cause of the lost
//! time.

use neptron_safety::Rejection;
use neptron_session::{NOTICE_BLOCK_NS, NOTICE_SETTLE_NS, NOTICE_WINDOW_BLOCKS, SlowCause};
use neptron_testkit::preset::monitor_preset;
use neptron_testkit::{DisplayOptions, FlipFault, LateFlips};
use neptron_types::Modeline;
use neptron_video::Monitor;

use crate::harness::{Rig, Setup};
use crate::pacing::{SCRIPT, interval_ns, run_with_cost};
use crate::with_script;

/// The length of the window of the watch.
const WINDOW_NS: u64 = NOTICE_BLOCK_NS * NOTICE_WINDOW_BLOCKS as u64;

/// A display that shows one flip in four a field late, as the bench PC
/// did.
fn late_flips_setup() -> Setup {
    Setup {
        display: DisplayOptions {
            late_flips: Some(LateFlips {
                seed: 0xBE7C,
                per_million: 250_000,
                max_vblanks: 1,
            }),
            ..DisplayOptions::default()
        },
        ..Setup::default()
    }
}

/// Runs frames of a fast core until it has a reading, then checks that
/// `event` clears it, and that the next reading comes only after the settle
/// time and a full window from the end of the event.
fn clears_and_settles(test: &str, event: impl FnOnce(&mut Rig)) {
    with_script!(test, SCRIPT, |dir| {
        let mut rig = Rig::launch(dir, Setup::default());
        rig.run(30);
        let interval = interval_ns(&rig, 1);
        rig.cost.set(interval / 2, 0, 0);
        until_reading(&mut rig, 1_000);
        event(&mut rig);
        assert_eq!(rig.session.speed_reading(), None, "cleared");
        let from = rig.clock_ns();
        until_reading(&mut rig, 1_000);
        assert!(
            rig.clock_ns() >= from + NOTICE_SETTLE_NS + WINDOW_NS,
            "settled and filled again"
        );
        let reading = rig.session.speed_reading().unwrap();
        assert!(reading.permille >= 990, "{reading:?}");
    });
}

/// Runs frames until the session has a reading, at most `limit`.
fn until_reading(rig: &mut Rig, limit: u64) {
    for _ in 0..limit {
        if rig.session.speed_reading().is_some() {
            return;
        }
        rig.session.run_frame(None).unwrap();
    }
    panic!("no reading after {limit} frames");
}

/// A core at 1.3 intervals reads 1 / 1.3 of the mode's rate, and the
/// machine is the cause.
#[test]
fn a_core_at_1_3_intervals_reads_769_permille_with_the_core_as_cause() {
    with_script!(
        "a_core_at_1_3_intervals_reads_769_permille_with_the_core_as_cause",
        SCRIPT,
        |dir| {
            let mut rig = Rig::launch(dir, Setup::default());
            rig.run(30);
            run_with_cost(&mut rig, 1_300, 0, 600);
            let reading = rig.session.speed_reading().expect("a reading");
            assert!(reading.permille.abs_diff(769) <= 10, "{reading:?}");
            assert_eq!(reading.cause, SlowCause::Core);
            assert!(!reading.sound_off);
        }
    );
}

/// A fast core reads full speed.
#[test]
fn a_fast_core_reads_full_speed() {
    with_script!("a_fast_core_reads_full_speed", SCRIPT, |dir| {
        let mut rig = Rig::launch(dir, Setup::default());
        rig.run(30);
        run_with_cost(&mut rig, 500, 0, 600);
        let reading = rig.session.speed_reading().expect("a reading");
        assert!(reading.permille >= 990, "{reading:?}");
    });
}

/// No reading in the settle time and while the window fills.
#[test]
fn no_reading_before_the_settle_and_a_full_window() {
    with_script!(
        "no_reading_before_the_settle_and_a_full_window",
        SCRIPT,
        |dir| {
            let mut rig = Rig::launch(dir, Setup::default());
            let start = rig.clock_ns();
            rig.run(1);
            let interval = interval_ns(&rig, 1);
            rig.cost.set(interval / 2, 0, 0);
            while rig.clock_ns() < start + NOTICE_SETTLE_NS + WINDOW_NS - NOTICE_BLOCK_NS {
                rig.session.run_frame(None).unwrap();
                assert_eq!(rig.session.speed_reading(), None);
            }
            until_reading(&mut rig, 300);
        }
    );
}

/// The bench case: a core that fits, and a display that shows one flip in
/// four a field late. The reading is the speed of the core frames over its
/// window, taken at the frame that closed its last block; the display is
/// the cause, and the sound stays on.
#[test]
fn late_flips_of_the_display_read_the_true_speed_and_keep_the_sound() {
    with_script!(
        "late_flips_of_the_display_read_the_true_speed_and_keep_the_sound",
        SCRIPT,
        |dir| {
            let mut rig = Rig::launch(dir, late_flips_setup());
            rig.run(30);
            let interval = interval_ns(&rig, 1);
            rig.cost.set(interval / 2, 0, 0);
            let mut marks = Vec::new();
            let mut closed = None;
            for _ in 0..1_500 {
                rig.session.run_frame(None).unwrap();
                marks.push((rig.clock_ns(), rig.session.counters().core_frames));
                let reading = rig.session.speed_reading();
                if reading.is_some() && reading != closed.map(|(r, _)| r) {
                    closed = reading.map(|r| (r, marks.len() - 1));
                }
            }
            let (reading, at) = closed.expect("a reading");
            let (now, frames) = marks[at];
            let (then, before) = *marks.iter().find(|(t, _)| *t >= now - WINDOW_NS).unwrap();
            let truth = (frames - before) * interval * 1_000 / (now - then);
            assert!(
                u64::from(reading.permille).abs_diff(truth) <= 15,
                "{reading:?} for {truth}"
            );
            assert!(reading.permille < 950, "{reading:?}");
            assert_eq!(reading.cause, SlowCause::Display);
            assert!(!reading.sound_off, "{reading:?}");
        }
    );
}

/// A display whose blanks come at 59.95 Hz under a mode read back at the
/// core's 60 Hz: the frames come 0.08 % late, which is no slow game.
#[test]
fn a_display_a_little_slower_than_its_mode_reads_full_speed() {
    with_script!(
        "a_display_a_little_slower_than_its_mode_reads_full_speed",
        SCRIPT,
        |dir| {
            let setup = Setup {
                display: DisplayOptions {
                    refresh_mhz: Some(59_950),
                    ..DisplayOptions::default()
                },
                ..Setup::default()
            };
            let mut rig = Rig::launch(dir, setup);
            rig.run(30);
            run_with_cost(&mut rig, 500, 0, 600);
            let reading = rig.session.speed_reading().expect("a reading");
            assert!(reading.permille >= 985, "{reading:?}");
        }
    );
}

/// A core at 2.5 intervals runs below half speed: the reading says the
/// sound is off.
#[test]
fn a_core_below_half_speed_reads_sound_off() {
    with_script!("a_core_below_half_speed_reads_sound_off", SCRIPT, |dir| {
        let mut rig = Rig::launch(dir, Setup::default());
        rig.run(30);
        run_with_cost(&mut rig, 2_500, 0, 300);
        let reading = rig.session.speed_reading().expect("a reading");
        assert!(reading.sound_off, "{reading:?}");
        assert!(reading.permille.abs_diff(400) <= 10, "{reading:?}");
        assert_eq!(reading.cause, SlowCause::Core);
    });
}

#[test]
fn the_quick_menu_clears_the_window() {
    clears_and_settles("the_quick_menu_clears_the_window", |rig| {
        rig.open_menu();
        rig.run(30);
        rig.session.resume();
        rig.session.run_frame(None).unwrap();
    });
}

#[test]
fn a_modeset_clears_the_window() {
    clears_and_settles("a_modeset_clears_the_window", |rig| {
        let profile = monitor_preset("pc_31_120").unwrap();
        rig.session
            .video_mut()
            .set_monitor(Monitor::Profile(profile));
        let calls = rig.display.mode_calls().len();
        while rig.display.mode_calls().len() == calls {
            rig.session.run_frame(None).unwrap();
        }
    });
}

#[test]
fn a_display_error_clears_the_window() {
    clears_and_settles("a_display_error_clears_the_window", |rig| {
        let next = rig.display.next_present_index();
        rig.display
            .fault_flip(next + 1, FlipFault::Slow { timeouts: 1 });
        for frame in 0.. {
            assert!(frame < 10, "no display error");
            let report = rig.session.run_frame(None).unwrap();
            if report.display_error.is_some() {
                break;
            }
        }
    });
}

#[test]
fn a_refused_mode_clears_the_window() {
    clears_and_settles("a_refused_mode_clears_the_window", |rig| {
        rig.session
            .video_mut()
            .set_veto(Box::new(|mode: &Modeline| {
                Err(Rejection::NotAPanelMode {
                    mode: *mode,
                    panel_modes: 0,
                })
            }));
        rig.run(20);
        rig.session
            .video_mut()
            .set_veto(Box::new(|_: &Modeline| Ok(())));
        rig.session.run_frame(None).unwrap();
    });
}

/// Late flips that never come two in a row keep the loop in wait pacing,
/// where each costs a whole field: one in ten gives 10 frames in 11 fields.
/// The watch counts them.
#[test]
fn a_loss_in_wait_pacing_is_measured() {
    with_script!("a_loss_in_wait_pacing_is_measured", SCRIPT, |dir| {
        let mut rig = Rig::launch(dir, Setup::default());
        rig.run(30);
        let interval = interval_ns(&rig, 1);
        rig.cost.set(interval / 2, 0, 0);
        let first = rig.display.next_present_index() + 10;
        for index in (first..first + 1_200).step_by(10) {
            rig.display
                .fault_flip(index, FlipFault::Late { vblanks: 1 });
        }
        let late_before = rig.session.counters().late_frames;
        rig.run(1_000);
        let reading = rig.session.speed_reading().expect("a reading");
        assert!(reading.permille.abs_diff(909) <= 10, "{reading:?}");
        assert_eq!(reading.cause, SlowCause::Display);
        assert_eq!(
            rig.session.counters().late_frames,
            late_before,
            "wait pacing"
        );
    });
}
