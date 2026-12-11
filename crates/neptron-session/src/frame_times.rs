//! The times of the frame path over the last frames: where in the frame
//! the time goes, for a game that loses fields. Pure: the session gives it
//! the times it read on its clock, and it keeps them in rings made at
//! launch.

use std::fmt;

use neptron_backend::GpuFrameTime;

/// Loop frames, and flips, that the window keeps: 10 s at 60 Hz.
pub const FRAME_TIMES_WINDOW: usize = 600;

/// The times of one loop frame, in nanoseconds of the session clock.
/// `None` for a step that the frame did not take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FrameSample {
    /// The call of `retro_run`.
    pub core_run_ns: Option<u64>,
    /// `CoreRender::begin` before `retro_run`, for a GL core.
    pub core_begin_ns: Option<u64>,
    /// `CoreRender::end` after `retro_run`, for a GL core.
    pub core_end_ns: Option<u64>,
    /// Every wait for a flip in the frame, added.
    pub flip_wait_ns: Option<u64>,
    /// The first present of the frame: the scene, its draw, the swap and
    /// the commit.
    pub present_ns: Option<u64>,
    /// The end of the first present minus the last flip before it.
    pub commit_phase_ns: Option<u64>,
    /// The GPU work of the core in the newest frame whose GPU times came in
    /// during this loop frame ([`GpuFrameTime::core_ns`]).
    pub gpu_core_ns: Option<u64>,
    /// The GPU work of the composite of that frame.
    pub gpu_compose_ns: Option<u64>,
    /// The GPU hand-over from the core to the composite of that frame.
    pub gpu_gap_ns: Option<u64>,
    /// The GPU time of that whole frame.
    pub gpu_span_ns: Option<u64>,
}

impl FrameSample {
    /// Takes the GPU times of `time` when its frame is not `last`, the
    /// frame of the times taken before, and moves `last` to it. A display
    /// gives the same frame until a newer one comes, so each GPU frame is
    /// a sample once. A smaller number is a new frame too: the display
    /// made its renderer again and counts from 0.
    pub fn take_gpu(&mut self, time: Option<GpuFrameTime>, last: &mut Option<u64>) {
        let Some(time) = time.filter(|t| *last != Some(t.frame)) else {
            return;
        };
        *last = Some(time.frame);
        self.gpu_core_ns = time.core_ns;
        self.gpu_compose_ns = Some(time.compose_ns);
        self.gpu_gap_ns = time.gap_ns;
        self.gpu_span_ns = time.span_ns;
    }
}

/// One flip of a frame in which the core ran, after a flip before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FlipSample {
    /// The time between the flip event before and this one, on the clock
    /// of the display.
    pub gap_ns: u64,
    /// Fields between the two flips beyond the fields of one flip: 0 for a
    /// flip on time.
    pub missed_fields: u64,
    /// The flip, on the session clock, minus the end of the present that
    /// queued it.
    pub commit_to_flip_ns: Option<u64>,
    /// The call of `retro_run` of the frame that queued the flip.
    pub core_run_ns: Option<u64>,
    /// The commit phase of the present that queued the flip.
    pub commit_phase_ns: Option<u64>,
}

/// The median, the 99th percentile and the largest of one time over the
/// window, by the nearest rank, in nanoseconds. All 0 with no samples.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Spread {
    /// The samples in the window.
    pub samples: u32,
    /// The median.
    pub p50_ns: u64,
    /// The 99th percentile.
    pub p99_ns: u64,
    /// The largest sample.
    pub max_ns: u64,
}

/// The times of the frame path over the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FrameTimesReport {
    /// [`FrameSample::core_run_ns`].
    pub core_run: Spread,
    /// [`FrameSample::core_begin_ns`].
    pub core_begin: Spread,
    /// [`FrameSample::core_end_ns`].
    pub core_end: Spread,
    /// [`FrameSample::flip_wait_ns`].
    pub flip_wait: Spread,
    /// [`FrameSample::present_ns`].
    pub present: Spread,
    /// [`FrameSample::commit_phase_ns`].
    pub commit_phase: Spread,
    /// [`FlipSample::commit_to_flip_ns`].
    pub commit_to_flip: Spread,
    /// [`FlipSample::gap_ns`].
    pub flip_gap: Spread,
    /// Flips of the window that missed at least one field: for a
    /// progressive mode, a gap of two fields or more.
    pub late_gaps: u32,
    /// The core run of the frames whose flip missed a field.
    pub late_core_run: Spread,
    /// The commit phase of the frames whose flip missed a field.
    pub late_commit_phase: Spread,
    /// [`FrameSample::gpu_core_ns`].
    pub gpu_core: Spread,
    /// [`FrameSample::gpu_compose_ns`].
    pub gpu_compose: Spread,
    /// [`FrameSample::gpu_gap_ns`].
    pub gpu_gap: Spread,
    /// [`FrameSample::gpu_span_ns`].
    pub gpu_span: Spread,
}

/// The rings of the last [`FRAME_TIMES_WINDOW`] frames and flips.
#[derive(Debug, Clone)]
pub struct FrameTimes {
    frames: Ring<FrameSample>,
    flips: Ring<FlipSample>,
}

impl FrameTimes {
    /// Empty rings, made once.
    pub fn new() -> Self {
        FrameTimes {
            frames: Ring::new(),
            flips: Ring::new(),
        }
    }

    /// Keeps the times of a loop frame, over the oldest when full.
    pub fn push_frame(&mut self, sample: FrameSample) {
        self.frames.push(sample);
    }

    /// Keeps the times of a flip, over the oldest when full.
    pub fn push_flip(&mut self, sample: FlipSample) {
        self.flips.push(sample);
    }

    /// The spreads of the window. It sorts copies on the stack and
    /// allocates nothing, but costs a few tens of microseconds: a caller
    /// reads it on a request, not every frame.
    pub fn report(&self) -> FrameTimesReport {
        let frames = self.frames.values();
        let flips = self.flips.values();
        let late = |s: &FlipSample| s.missed_fields > 0;
        FrameTimesReport {
            core_run: spread(frames, |s| s.core_run_ns),
            core_begin: spread(frames, |s| s.core_begin_ns),
            core_end: spread(frames, |s| s.core_end_ns),
            flip_wait: spread(frames, |s| s.flip_wait_ns),
            present: spread(frames, |s| s.present_ns),
            commit_phase: spread(frames, |s| s.commit_phase_ns),
            commit_to_flip: spread(flips, |s| s.commit_to_flip_ns),
            flip_gap: spread(flips, |s| Some(s.gap_ns)),
            late_gaps: flips.iter().filter(|s| late(s)).count() as u32,
            late_core_run: spread(flips, |s| s.core_run_ns.filter(|_| late(s))),
            late_commit_phase: spread(flips, |s| s.commit_phase_ns.filter(|_| late(s))),
            gpu_core: spread(frames, |s| s.gpu_core_ns),
            gpu_compose: spread(frames, |s| s.gpu_compose_ns),
            gpu_gap: spread(frames, |s| s.gpu_gap_ns),
            gpu_span: spread(frames, |s| s.gpu_span_ns),
        }
    }
}

impl Default for FrameTimes {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for Spread {
    /// `n=600 p50=1.234ms p99=2.345ms max=3.456ms`: the log reads
    /// milliseconds, and a microsecond is the finest step that matters.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "n={} p50={} p99={} max={}",
            self.samples,
            Ms(self.p50_ns),
            Ms(self.p99_ns),
            Ms(self.max_ns)
        )
    }
}

impl fmt::Display for FrameTimesReport {
    /// One line with every spread, for the log.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "core_run [{}] core_begin [{}] core_end [{}] flip_wait [{}] present [{}] \
             commit_phase [{}] commit_to_flip [{}] flip_gap [{}] late_gaps {} \
             late_core_run [{}] late_commit_phase [{}] gpu_core [{}] gpu_compose [{}] \
             gpu_gap [{}] gpu_span [{}]",
            self.core_run,
            self.core_begin,
            self.core_end,
            self.flip_wait,
            self.present,
            self.commit_phase,
            self.commit_to_flip,
            self.flip_gap,
            self.late_gaps,
            self.late_core_run,
            self.late_commit_phase,
            self.gpu_core,
            self.gpu_compose,
            self.gpu_gap,
            self.gpu_span
        )
    }
}

/// Nanoseconds written as milliseconds with three decimals.
struct Ms(u64);

impl fmt::Display for Ms {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let us = self.0 / 1_000;
        write!(f, "{}.{:03}ms", us / 1_000, us % 1_000)
    }
}

/// A ring of the last [`FRAME_TIMES_WINDOW`] values, in a buffer made once.
#[derive(Debug, Clone)]
struct Ring<T> {
    items: Box<[T]>,
    next: usize,
    len: usize,
}

impl<T: Copy + Default> Ring<T> {
    fn new() -> Self {
        Ring {
            items: vec![T::default(); FRAME_TIMES_WINDOW].into_boxed_slice(),
            next: 0,
            len: 0,
        }
    }

    fn push(&mut self, item: T) {
        self.items[self.next] = item;
        self.next = (self.next + 1) % FRAME_TIMES_WINDOW;
        self.len = (self.len + 1).min(FRAME_TIMES_WINDOW);
    }

    /// The kept values, in no order: the spreads do not need one.
    fn values(&self) -> &[T] {
        &self.items[..self.len]
    }
}

/// The spread of the values that `pick` gives for `items`.
fn spread<T>(items: &[T], pick: impl Fn(&T) -> Option<u64>) -> Spread {
    let mut values = [0_u64; FRAME_TIMES_WINDOW];
    let mut n = 0;
    for value in items.iter().filter_map(pick).take(FRAME_TIMES_WINDOW) {
        values[n] = value;
        n += 1;
    }
    let values = &mut values[..n];
    if values.is_empty() {
        return Spread::default();
    }
    values.sort_unstable();
    Spread {
        samples: n as u32,
        p50_ns: values[rank(50, n)],
        p99_ns: values[rank(99, n)],
        max_ns: values[n - 1],
    }
}

/// The index of the `percent`-th percentile of `n` sorted values, by the
/// nearest rank. `n` is at least 1.
fn rank(percent: usize, n: usize) -> usize {
    (percent * n).div_ceil(100).max(1) - 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(core_run_ns: u64) -> FrameSample {
        FrameSample {
            core_run_ns: Some(core_run_ns),
            ..FrameSample::default()
        }
    }

    fn gpu(frame: u64, compose_ns: u64) -> GpuFrameTime {
        GpuFrameTime {
            frame,
            core_ns: Some(3_000_000),
            compose_ns,
            gap_ns: Some(50_000),
            span_ns: Some(4_000_000),
        }
    }

    #[test]
    fn a_gpu_frame_is_a_sample_once() {
        let mut last = None;
        let mut sample = FrameSample::default();
        sample.take_gpu(Some(gpu(4, 1_100_000)), &mut last);
        assert_eq!(last, Some(4));
        assert_eq!(sample.gpu_compose_ns, Some(1_100_000));
        assert_eq!(sample.gpu_core_ns, Some(3_000_000));
        assert_eq!(sample.gpu_gap_ns, Some(50_000));
        assert_eq!(sample.gpu_span_ns, Some(4_000_000));
        let mut again = FrameSample::default();
        again.take_gpu(Some(gpu(4, 1_100_000)), &mut last);
        assert_eq!(again, FrameSample::default(), "the same frame");
        again.take_gpu(None, &mut last);
        assert_eq!(again, FrameSample::default(), "no time");
        again.take_gpu(Some(gpu(5, 7)), &mut last);
        assert_eq!((again.gpu_compose_ns, last), (Some(7), Some(5)));
    }

    #[test]
    fn a_smaller_frame_number_is_a_new_renderer() {
        let mut last = Some(900);
        let mut sample = FrameSample::default();
        sample.take_gpu(Some(gpu(2, 600)), &mut last);
        assert_eq!((sample.gpu_compose_ns, last), (Some(600), Some(2)));
        let mut again = FrameSample::default();
        again.take_gpu(Some(gpu(2, 600)), &mut last);
        assert_eq!(again, FrameSample::default(), "the same frame once");
    }

    #[test]
    fn the_frame_seen_at_launch_is_not_a_sample() {
        let before = Some(gpu(41, 2_000_000));
        let mut last = before.map(|t| t.frame);
        let mut sample = FrameSample::default();
        sample.take_gpu(before, &mut last);
        assert_eq!(sample, FrameSample::default(), "a frame of the menu");
        sample.take_gpu(Some(gpu(42, 900)), &mut last);
        assert_eq!(sample.gpu_compose_ns, Some(900));
    }

    #[test]
    fn a_frame_with_no_core_has_a_composite_sample_only() {
        let mut last = None;
        let mut sample = FrameSample::default();
        let time = GpuFrameTime {
            core_ns: None,
            gap_ns: None,
            span_ns: None,
            ..gpu(0, 800)
        };
        sample.take_gpu(Some(time), &mut last);
        let mut times = FrameTimes::new();
        times.push_frame(sample);
        times.push_frame(FrameSample::default());
        let report = times.report();
        assert_eq!(report.gpu_compose.samples, 1);
        assert_eq!(report.gpu_compose.p50_ns, 800);
        assert_eq!(report.gpu_core.samples, 0);
        assert_eq!(report.gpu_span.samples, 0);
    }

    #[test]
    fn an_empty_window_reports_zeros() {
        assert_eq!(FrameTimes::new().report(), FrameTimesReport::default());
    }

    #[test]
    fn percentiles_take_the_nearest_rank() {
        let mut times = FrameTimes::new();
        for ns in 1..=100 {
            times.push_frame(frame(ns));
        }
        let core = times.report().core_run;
        assert_eq!(
            core,
            Spread {
                samples: 100,
                p50_ns: 50,
                p99_ns: 99,
                max_ns: 100
            }
        );
        let mut one = FrameTimes::new();
        one.push_frame(frame(7));
        let core = one.report().core_run;
        assert_eq!((core.p50_ns, core.p99_ns, core.max_ns), (7, 7, 7));
    }

    #[test]
    fn the_window_keeps_only_the_last_frames() {
        let mut times = FrameTimes::new();
        for _ in 0..FRAME_TIMES_WINDOW {
            times.push_frame(frame(1_000_000));
        }
        for _ in 0..FRAME_TIMES_WINDOW {
            times.push_frame(frame(5));
        }
        let core = times.report().core_run;
        assert_eq!(core.samples as usize, FRAME_TIMES_WINDOW);
        assert_eq!(core.max_ns, 5);
    }

    #[test]
    fn a_step_a_frame_did_not_take_is_not_a_sample() {
        let mut times = FrameTimes::new();
        times.push_frame(frame(10));
        times.push_frame(FrameSample {
            present_ns: Some(3),
            ..FrameSample::default()
        });
        let report = times.report();
        assert_eq!(report.core_run.samples, 1);
        assert_eq!(report.present.samples, 1);
        assert_eq!(report.core_begin, Spread::default());
    }

    #[test]
    fn late_flips_split_out_their_core_run_and_phase() {
        let mut times = FrameTimes::new();
        for i in 0..10 {
            let late = i % 5 == 0;
            times.push_flip(FlipSample {
                gap_ns: if late { 33 } else { 16 },
                missed_fields: u64::from(late),
                commit_to_flip_ns: Some(4),
                core_run_ns: Some(if late { 15 } else { 8 }),
                commit_phase_ns: Some(if late { 14 } else { 9 }),
            });
        }
        let report = times.report();
        assert_eq!(report.late_gaps, 2);
        assert_eq!(report.flip_gap.samples, 10);
        assert_eq!((report.flip_gap.p50_ns, report.flip_gap.max_ns), (16, 33));
        assert_eq!(report.late_core_run.samples, 2);
        assert_eq!(report.late_core_run.p50_ns, 15);
        assert_eq!(report.late_commit_phase.max_ns, 14);
        assert_eq!(report.commit_to_flip.p50_ns, 4);
    }

    #[test]
    fn the_log_line_names_every_spread_in_milliseconds() {
        let mut times = FrameTimes::new();
        times.push_frame(frame(16_683_333));
        let line = times.report().to_string();
        assert!(
            line.starts_with("core_run [n=1 p50=16.683ms p99=16.683ms max=16.683ms]"),
            "{line}"
        );
        assert!(line.contains("late_gaps 0"), "{line}");
        assert!(line.contains("late_commit_phase [n=0 p50=0.000ms p99=0.000ms max=0.000ms]"));
        assert!(
            line.ends_with(
                "gpu_core [n=0 p50=0.000ms p99=0.000ms max=0.000ms] \
                 gpu_compose [n=0 p50=0.000ms p99=0.000ms max=0.000ms] \
                 gpu_gap [n=0 p50=0.000ms p99=0.000ms max=0.000ms] \
                 gpu_span [n=0 p50=0.000ms p99=0.000ms max=0.000ms]"
            ),
            "{line}"
        );
    }
}
