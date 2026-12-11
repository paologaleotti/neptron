//! The times of the frame path: where in the frame the time goes, on the
//! simulated clock. The cost of a frame moves the clock in the input poll,
//! before the core runs, so the core run itself takes no simulated time.

use neptron_backend::{ContextOffer, GlVersion};
use neptron_session::FRAME_TIMES_WINDOW;
use neptron_testkit::DisplayOptions;

use crate::harness::{Rig, Setup};
use crate::pacing::{SCRIPT, interval_ns};
use crate::with_script;

const GL_SCRIPT: &str = "neptron-testcore 5\nhw_render gles2 2 0\ngeometry 320 240 0\n";

/// In wait pacing each frame starts at its flip: the commit lands the
/// cost of the frame into the field, the wait takes the rest, and every
/// flip comes one field after the one before.
#[test]
fn a_frame_in_time_commits_at_its_cost_and_flips_every_field() {
    with_script!(
        "a_frame_in_time_commits_at_its_cost_and_flips_every_field",
        SCRIPT,
        |dir| {
            let mut rig = Rig::launch(dir, Setup::default());
            rig.run(30);
            let interval = interval_ns(&rig, 1);
            let cost = interval / 2;
            rig.cost.set(cost, 0, 0);
            rig.run(FRAME_TIMES_WINDOW as u64 + 10);
            let times = rig.session.frame_times();
            assert_eq!(times.core_run.samples as usize, FRAME_TIMES_WINDOW);
            assert_eq!(times.core_run.max_ns, 0);
            assert_eq!(times.core_begin.samples, 0, "no GL core");
            assert_eq!(times.core_end.samples, 0, "no GL core");
            assert_eq!(times.commit_phase.p50_ns, cost, "{times:?}");
            assert_eq!(times.commit_phase.max_ns, cost, "{times:?}");
            let wait = times.flip_wait;
            assert!(wait.p50_ns.abs_diff(interval - cost) <= 1, "{wait:?}");
            let gap = times.flip_gap;
            assert_eq!(gap.samples as usize, FRAME_TIMES_WINDOW);
            assert!(gap.p50_ns.abs_diff(interval) <= 1, "{gap:?}");
            assert!(gap.max_ns.abs_diff(interval) <= 1, "{gap:?}");
            assert_eq!(times.late_gaps, 0);
            assert_eq!(times.late_core_run.samples, 0);
            assert_eq!(
                times.gpu_compose.samples, 0,
                "the fake display has no GPU times"
            );
            let to_flip = times.commit_to_flip;
            assert!(to_flip.p50_ns.abs_diff(interval - cost) <= 1, "{to_flip:?}");
        }
    );
}

/// A GPU that draws past the blank makes flips two fields apart. The
/// late split holds those flips only, with the commit phase of the frames
/// that queued them.
#[test]
fn flips_late_by_the_gpu_show_in_the_late_split() {
    with_script!(
        "flips_late_by_the_gpu_show_in_the_late_split",
        SCRIPT,
        |dir| {
            let setup = Setup {
                display: DisplayOptions {
                    gpu_ns: 1_666_667,
                    ..DisplayOptions::default()
                },
                ..Setup::default()
            };
            let mut rig = Rig::launch(dir, setup);
            rig.run(30);
            let interval = interval_ns(&rig, 1);
            rig.cost.set(interval * 95 / 100, 0, 0);
            rig.run(60);
            let times = rig.session.frame_times();
            assert!(times.late_gaps >= 1, "{times:?}");
            assert_eq!(times.late_core_run.samples, times.late_gaps);
            assert_eq!(times.late_commit_phase.samples, times.late_gaps);
            assert!(times.flip_gap.max_ns >= 2 * interval - 1, "{times:?}");
            assert!(
                times.late_commit_phase.max_ns >= interval * 95 / 100,
                "{times:?}"
            );
        }
    );
}

/// A GL core runs between begin and end, and both are measured apart.
#[test]
fn a_gl_core_reports_its_begin_and_end() {
    with_script!("a_gl_core_reports_its_begin_and_end", GL_SCRIPT, |dir| {
        let setup = Setup {
            display: DisplayOptions {
                core_offer: Some(ContextOffer {
                    gles: Some(GlVersion::new(3, 2)),
                    gl_core: None,
                    gl_compatibility: None,
                }),
                ..DisplayOptions::default()
            },
            ..Setup::default()
        };
        let mut rig = Rig::launch(dir, setup);
        rig.run(20);
        let times = rig.session.frame_times();
        assert_eq!(times.core_begin.samples, 20);
        assert_eq!(times.core_end.samples, 20);
        assert_eq!(times.core_run.samples, 20);
        let exit = rig.session.quit();
        assert_eq!(exit.frame_times, times);
    });
}
