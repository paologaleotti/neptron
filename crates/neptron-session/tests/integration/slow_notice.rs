//! The speed that the session reports for the notice of a game that the
//! machine cannot keep at full speed, and the sound that is off below half
//! speed, for cores of a fixed cost.

use neptron_session::{LATE_HOLD_FRAMES, NOTICE_BLOCK_NS, NOTICE_SETTLE_NS, NOTICE_WINDOW_BLOCKS};

use crate::harness::{Rig, Setup};
use crate::pacing::{RUN_FRAMES, SCRIPT, interval_ns, run_with_cost};
use crate::with_script;

/// The lowest speed, in permille, of a core whose cost jitters around one
/// interval: the presented rate of `docs/spec/pacing-audio.md` for that
/// case is above 96%.
const JITTER_MIN_PERMILLE: u32 = 960;

/// The lowest speed, in permille, of a fast core after one long frame: the
/// frame costs one field in a window of about 300.
const ONE_LONG_FRAME_MIN_PERMILLE: u32 = 985;

/// A core at `permille` of the interval reads `1000 / x` within 10 when it
/// is slower than the interval, and full speed within 10 when it fits; the
/// sound is off only below half speed.
fn reports(test: &str, permille: u64) {
    with_script!(test, SCRIPT, |dir| {
        let mut rig = Rig::launch(dir, Setup::default());
        rig.run(30);
        run_with_cost(&mut rig, permille, 0, RUN_FRAMES);
        let speed = (1_000_000 / permille).min(1_000);
        let reading = rig.session.speed_reading().expect("a reading");
        assert!(
            u64::from(reading.permille).abs_diff(speed) <= 10,
            "{reading:?} at {permille}"
        );
        assert_eq!(rig.session.sound_too_slow(), speed < 500);
        assert_eq!(reading.sound_off, speed < 500, "{reading:?}");
    });
}

#[test]
fn a_fast_core_reports_full_speed() {
    reports("a_fast_core_reports_full_speed", 900);
}

#[test]
fn a_core_two_percent_too_slow_reports_98_percent() {
    reports("a_core_two_percent_too_slow_reports_98_percent", 1_020);
}

#[test]
fn a_core_four_percent_too_slow_reports_96_percent() {
    reports("a_core_four_percent_too_slow_reports_96_percent", 1_040);
}

#[test]
fn a_core_at_1_3_intervals_reports_76_percent() {
    reports("a_core_at_1_3_intervals_reports_76_percent", 1_300);
}

#[test]
fn a_core_at_2_5_intervals_reports_40_percent_and_no_sound() {
    reports(
        "a_core_at_2_5_intervals_reports_40_percent_and_no_sound",
        2_500,
    );
}

#[test]
fn a_core_that_jitters_at_the_limit_is_not_slow() {
    with_script!(
        "a_core_that_jitters_at_the_limit_is_not_slow",
        SCRIPT,
        |dir| {
            let mut rig = Rig::launch(dir, Setup::default());
            rig.run(30);
            run_with_cost(&mut rig, 1_000, 50, RUN_FRAMES);
            let reading = rig.session.speed_reading().expect("a reading");
            assert!(reading.permille >= JITTER_MIN_PERMILLE, "{reading:?}");
        }
    );
}

/// One long frame of a fast core never makes a slow game: it is in the
/// window for 5 s, and the window holds about 300 frames.
#[test]
fn a_single_late_frame_is_not_slow() {
    with_script!("a_single_late_frame_is_not_slow", SCRIPT, |dir| {
        let mut rig = Rig::launch(dir, Setup::default());
        let window = NOTICE_SETTLE_NS + NOTICE_BLOCK_NS * (NOTICE_WINDOW_BLOCKS as u64 + 1);
        let start = rig.clock_ns();
        while rig.session.speed_reading().is_none() {
            assert!(rig.clock_ns() < start + window, "no reading");
            rig.session.run_frame(None).unwrap();
        }
        let interval = interval_ns(&rig, 1);
        rig.cost.set(interval * 3 / 2, 0, 0);
        rig.run(1);
        rig.cost.set(0, 0, 0);
        for _ in 0..4 * LATE_HOLD_FRAMES {
            rig.session.run_frame(None).unwrap();
            let reading = rig.session.speed_reading().expect("a reading");
            assert!(
                reading.permille >= ONE_LONG_FRAME_MIN_PERMILLE,
                "{reading:?}"
            );
        }
    });
}
