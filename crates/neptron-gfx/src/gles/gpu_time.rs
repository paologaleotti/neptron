//! The GPU times of a frame from GL timestamps (`docs/spec/gpu-frame.md`,
//! section 4): which query slot each half of a frame writes, which slots
//! wait for a result, and how the half of the core and the half of the
//! composite join into the times of one frame. Pure: the renderer does the
//! GL calls and gives the results here.
//!
//! The core context and the renderer's context share no object, so each
//! has its own ring of query slots, and each reads its own slots while it
//! is current. A frame has a number: the number of the present that shows
//! it. The core half of a frame is written before its present, so it takes
//! the number of the next present.

/// The query slots of each context: a result is read 2 or more frames
/// after it is written, and a slot that comes round again before its
/// result came drops that result.
pub(crate) const GPU_TIME_RING: usize = 4;

/// The longest composite or whole frame that counts. A longer time comes
/// from a GPU clock that jumped with no disjoint report, or from a hang,
/// and would hide every real time in the spreads.
pub(crate) const GPU_FRAME_TIME_MAX_NS: u64 = 1_000_000_000;

/// The GPU times of one frame, in nanoseconds of the GPU clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameGpuTimes {
    /// The number of the frame: a newer frame has a larger number.
    pub frame: u64,
    /// The work of the core, `None` for a frame with no core half.
    pub core_ns: Option<u64>,
    /// The clear and the draw of the renderer.
    pub compose_ns: u64,
    /// From the end of the core's work to the start of the composite.
    pub gap_ns: Option<u64>,
    /// From the start of the core's work to the end of the composite.
    pub span_ns: Option<u64>,
}

/// A first and a last timestamp, in nanoseconds of the GPU clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stamps {
    /// The timestamp before the first command.
    pub(crate) start: u64,
    /// The timestamp after the last command.
    pub(crate) end: u64,
}

/// The disjoint state of one context. A jump of the GPU clock spoils the
/// results that came in before the read that reports it, and those still
/// on their way: both the batch of that read and the next batch go.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Disjoint {
    pending: bool,
}

impl Disjoint {
    /// True when the batch of results read now goes: the clock `jumped`
    /// since the last read, or it jumped at the read before.
    pub(crate) fn drops(&mut self, jumped: bool) -> bool {
        let drop = jumped || self.pending;
        self.pending = jumped;
        drop
    }
}

/// One ring of query slots: the frame whose result each slot waits for.
#[derive(Debug, Clone, Copy, Default)]
struct Ring {
    waiting: [Option<u64>; GPU_TIME_RING],
}

impl Ring {
    /// The slot of `frame`, and the frame of an older result that still
    /// waited there: its slot came round, so that result is lost.
    fn write(&mut self, frame: u64) -> (usize, Option<u64>) {
        let slot = slot_of(frame);
        let lost = self.waiting[slot].filter(|old| *old != frame);
        self.waiting[slot] = Some(frame);
        (slot, lost)
    }

    /// The slot and the frame of each result that still waits.
    fn waiting(&self) -> impl Iterator<Item = (usize, u64)> + '_ {
        self.waiting
            .iter()
            .enumerate()
            .filter_map(|(slot, frame)| frame.map(|f| (slot, f)))
    }

    /// The frame that `slot` waits for, and the slot then waits for
    /// nothing.
    fn take(&mut self, slot: usize) -> Option<u64> {
        self.waiting.get_mut(slot).and_then(Option::take)
    }
}

/// The result of the composite of one frame.
#[derive(Debug, Clone, Copy)]
struct Compose {
    frame: u64,
    stamps: Stamps,
    with_core: bool,
}

/// The slots of both contexts and the results that came in.
#[derive(Debug, Clone, Default)]
pub(crate) struct GpuTimes {
    core: Ring,
    compose: Ring,
    core_done: [Option<(u64, Stamps)>; GPU_TIME_RING],
    compose_done: [Option<Compose>; GPU_TIME_RING],
    with_core: [bool; GPU_TIME_RING],
    open_core: Option<usize>,
    next_frame: u64,
    core_frame: Option<u64>,
    given: Option<u64>,
    latest: Option<FrameGpuTimes>,
    dropped: u64,
}

impl GpuTimes {
    /// No slot written and no result.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// The slot of a core run whose end timestamp is not written yet, and
    /// the run is then closed: the caller writes that end now. The end of
    /// a core frame closes its run, and the start of the next run closes a
    /// run left open, before any read, so no read asks for an end query
    /// that was never written.
    pub(crate) fn close_open(&mut self) -> Option<usize> {
        self.open_core.take()
    }

    /// The slot whose start timestamp a core run writes, open until
    /// [`close_open`](Self::close_open). A second core run before the
    /// present writes the same slot again: the last run counts.
    pub(crate) fn core_start(&mut self) -> usize {
        let frame = self.next_frame;
        self.core_frame = Some(frame);
        let (slot, lost) = self.core.write(frame);
        if let Some(lost) = lost {
            self.core_lost(lost);
        }
        self.open_core = Some(slot);
        slot
    }

    /// The slot that the composite of this present writes. The present
    /// ends the frame: the next core half belongs to the next frame. The
    /// frame waits for a core half only when it `shows_core`, the picture
    /// of a core run of this frame: a core run with no present after it
    /// does not make the next frame, a black frame for example, wait.
    pub(crate) fn compose_slot(&mut self, shows_core: bool) -> usize {
        let frame = self.next_frame;
        self.next_frame = frame.wrapping_add(1);
        let (slot, lost) = self.compose.write(frame);
        if lost.is_some() {
            self.drop_frame();
        }
        self.with_core[slot] = shows_core && self.core_frame == Some(frame);
        slot
    }

    /// Forgets the core half: a new core context has new queries, and the
    /// slots of the old one never come in. Their frames keep their
    /// composite times.
    pub(crate) fn forget_core(&mut self) {
        let waiting = self.core.waiting;
        for frame in waiting.into_iter().flatten() {
            self.core_lost(frame);
        }
        self.core = Ring::default();
        self.core_done = [None; GPU_TIME_RING];
        self.core_frame = None;
        self.open_core = None;
    }

    /// The core slots that wait for a result. The slot of an open run
    /// waits for its end timestamp first, so it is not among them.
    pub(crate) fn core_waiting(&self) -> impl Iterator<Item = usize> + '_ {
        self.core
            .waiting()
            .map(|(slot, _)| slot)
            .filter(|slot| self.open_core != Some(*slot))
    }

    /// The composite slots that wait for a result.
    pub(crate) fn compose_waiting(&self) -> impl Iterator<Item = usize> + '_ {
        self.compose.waiting().map(|(slot, _)| slot)
    }

    /// The result of a core slot came in; `None` drops it (a disjoint
    /// event of the GPU clock), and its frame keeps its composite time.
    pub(crate) fn core_read(&mut self, slot: usize, stamps: Option<Stamps>) {
        if self.open_core == Some(slot) {
            return;
        }
        if let Some(frame) = self.core.take(slot) {
            self.core_done[slot] = stamps.map(|s| (frame, s));
            if stamps.is_none() {
                self.core_lost(frame);
            }
        }
    }

    /// The result of a composite slot came in; `None` drops its frame.
    pub(crate) fn compose_read(&mut self, slot: usize, stamps: Option<Stamps>) {
        let Some(frame) = self.compose.take(slot) else {
            return;
        };
        if self.compose_done[slot].is_some_and(|old| self.waits_for_core(old)) {
            self.drop_frame();
        }
        self.compose_done[slot] = stamps.map(|stamps| Compose {
            frame,
            stamps,
            with_core: self.with_core[slot],
        });
        if stamps.is_none() {
            self.drop_frame();
        }
    }

    /// The core half of `frame` never comes: its composite, waiting or
    /// in, no longer waits for it.
    fn core_lost(&mut self, frame: u64) {
        for (slot, waiting) in self.compose.waiting() {
            if waiting == frame {
                self.with_core[slot] = false;
            }
        }
        for done in self.compose_done.iter_mut().flatten() {
            if done.frame == frame {
                done.with_core = false;
            }
        }
    }

    /// True when `compose` waits for a core half that is not in.
    fn waits_for_core(&self, compose: Compose) -> bool {
        compose.with_core && self.core_of(compose.frame).is_none()
    }

    fn drop_frame(&mut self) {
        self.dropped = self.dropped.saturating_add(1);
    }

    /// Keeps the newest whole frame for [`latest`](Self::latest). The
    /// renderer calls it after each read of results.
    pub(crate) fn settle(&mut self) {
        if let Some(times) = self.take() {
            self.latest = Some(times);
        }
    }

    /// The newest whole frame that [`settle`](Self::settle) kept.
    pub(crate) fn latest(&self) -> Option<FrameGpuTimes> {
        self.latest
    }

    /// Frames that never got times: the result of their composite was not
    /// in when its slot came round, a jump of the GPU clock spoiled it, a
    /// newer frame was given while it waited for its core half, or the
    /// frame took longer than [`GPU_FRAME_TIME_MAX_NS`]. A frame whose
    /// core half is lost keeps its composite time and is not counted.
    pub(crate) fn dropped(&self) -> u64 {
        self.dropped
    }

    /// The times of the newest frame that is whole since the last call: its
    /// composite came in, and its core half too when it had one. Every
    /// older result goes, so each frame is given at most once.
    pub(crate) fn take(&mut self) -> Option<FrameGpuTimes> {
        let newest = self
            .compose_done
            .iter()
            .flatten()
            .filter(|c| self.given.is_none_or(|g| after(c.frame, g)))
            .filter(|c| !c.with_core || self.core_of(c.frame).is_some())
            .copied()
            .reduce(|a, b| if after(b.frame, a.frame) { b } else { a })?;
        let core = if newest.with_core {
            self.core_of(newest.frame)
        } else {
            None
        };
        self.given = Some(newest.frame);
        let frame = newest.frame;
        let core_done = self.core_done;
        let mut passed = 0;
        for done in &mut self.compose_done {
            if let Some(c) = *done
                && !after(c.frame, frame)
            {
                let core_in = core_done.iter().flatten().any(|(f, _)| *f == c.frame);
                if c.frame != frame && c.with_core && !core_in {
                    passed += 1;
                }
                *done = None;
            }
        }
        self.dropped = self.dropped.saturating_add(passed);
        for done in &mut self.core_done {
            if done.is_some_and(|(f, _)| !after(f, frame)) {
                *done = None;
            }
        }
        let times = times(frame, newest.stamps, core);
        let real = times.compose_ns <= GPU_FRAME_TIME_MAX_NS
            && times.span_ns.is_none_or(|ns| ns <= GPU_FRAME_TIME_MAX_NS);
        if !real {
            self.drop_frame();
        }
        real.then_some(times)
    }

    fn core_of(&self, frame: u64) -> Option<Stamps> {
        self.core_done
            .iter()
            .flatten()
            .find(|(f, _)| *f == frame)
            .map(|(_, s)| *s)
    }
}

/// The slot of `frame` in a ring.
fn slot_of(frame: u64) -> usize {
    // The remainder is below GPU_TIME_RING, which fits a usize.
    (frame % GPU_TIME_RING as u64) as usize
}

/// True when frame `a` comes after frame `b`. The numbers wrap, and the
/// frames compared are never more than a few rings apart.
fn after(a: u64, b: u64) -> bool {
    a != b && a.wrapping_sub(b) < u64::MAX / 2
}

/// The times of a composite and of the core half before it. A timestamp
/// that comes before the one it should follow gives 0, not a wrap.
fn times(frame: u64, compose: Stamps, core: Option<Stamps>) -> FrameGpuTimes {
    FrameGpuTimes {
        frame,
        core_ns: core.map(|c| c.end.saturating_sub(c.start)),
        compose_ns: compose.end.saturating_sub(compose.start),
        gap_ns: core.map(|c| compose.start.saturating_sub(c.end)),
        span_ns: core.map(|c| compose.end.saturating_sub(c.start)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stamps(start: u64, end: u64) -> Option<Stamps> {
        Some(Stamps { start, end })
    }

    /// One frame with a core: the core run, its end, then the present of
    /// its picture.
    fn core_frame(times: &mut GpuTimes) -> (usize, usize) {
        let core = times.core_start();
        times.close_open();
        let compose = times.compose_slot(true);
        (core, compose)
    }

    #[test]
    fn a_frame_with_a_core_joins_both_halves() {
        let mut t = GpuTimes::new();
        let (core, compose) = core_frame(&mut t);
        t.core_read(core, stamps(1_000, 4_000));
        assert_eq!(t.take(), None, "the composite is not in yet");
        t.compose_read(compose, stamps(4_050, 5_150));
        assert_eq!(
            t.take(),
            Some(FrameGpuTimes {
                frame: 0,
                core_ns: Some(3_000),
                compose_ns: 1_100,
                gap_ns: Some(50),
                span_ns: Some(4_150),
            })
        );
        assert_eq!(t.take(), None, "a frame is given once");
    }

    #[test]
    fn a_composite_waits_for_the_core_half_of_its_frame() {
        let mut t = GpuTimes::new();
        let (core, compose) = core_frame(&mut t);
        t.compose_read(compose, stamps(4_050, 5_150));
        assert_eq!(t.take(), None);
        t.core_read(core, stamps(1_000, 4_000));
        assert_eq!(t.take().and_then(|f| f.core_ns), Some(3_000));
    }

    #[test]
    fn a_frame_with_no_core_has_the_composite_only() {
        let mut t = GpuTimes::new();
        let compose = t.compose_slot(false);
        assert_eq!(t.compose_waiting().collect::<Vec<_>>(), [compose]);
        t.compose_read(compose, stamps(10, 30));
        assert_eq!(
            t.take(),
            Some(FrameGpuTimes {
                frame: 0,
                core_ns: None,
                compose_ns: 20,
                gap_ns: None,
                span_ns: None,
            })
        );
    }

    #[test]
    fn a_core_half_belongs_to_the_next_present_only() {
        let mut t = GpuTimes::new();
        let (core, compose) = core_frame(&mut t);
        // The quick menu: presents with no core run.
        let menu = t.compose_slot(false);
        t.core_read(core, stamps(0, 10));
        t.compose_read(compose, stamps(20, 30));
        t.compose_read(menu, stamps(40, 45));
        assert_eq!(t.take().map(|f| (f.compose_ns, f.core_ns)), Some((5, None)));
        assert_eq!(t.take(), None, "the older frame went with the newer one");
        assert_eq!(
            t.dropped(),
            0,
            "a whole frame that a newer one passes is not lost"
        );
    }

    /// A core run with no present after it, then a black frame of a mode
    /// change: the black frame shows no core picture and waits for nothing.
    #[test]
    fn a_frame_with_no_core_picture_waits_for_no_core_half() {
        let mut t = GpuTimes::new();
        t.core_start();
        t.close_open();
        let black = t.compose_slot(false);
        t.compose_read(black, stamps(0, 7));
        assert_eq!(t.take().map(|f| (f.compose_ns, f.core_ns)), Some((7, None)));
    }

    #[test]
    fn the_newest_whole_frame_wins_and_older_ones_go() {
        let mut t = GpuTimes::new();
        let first = t.compose_slot(false);
        let second = t.compose_slot(false);
        t.compose_read(second, stamps(100, 110));
        t.compose_read(first, stamps(0, 50));
        assert_eq!(t.take().map(|f| f.compose_ns), Some(10));
        assert_eq!(t.take(), None);
        let third = t.compose_slot(false);
        t.compose_read(third, stamps(200, 203));
        assert_eq!(t.take().map(|f| f.compose_ns), Some(3));
    }

    #[test]
    fn a_slot_that_comes_round_drops_its_frame_and_counts_it() {
        let mut t = GpuTimes::new();
        let first = t.compose_slot(false);
        for _ in 1..GPU_TIME_RING {
            t.compose_slot(false);
        }
        assert_eq!(t.dropped(), 0);
        assert_eq!(t.compose_slot(false), first, "the ring came round");
        assert_eq!(t.dropped(), 1);
        assert_eq!(t.compose_waiting().count(), GPU_TIME_RING);
    }

    /// Frames with a core whose results never come: when the rings come
    /// round, each frame counts once, not once for each half.
    #[test]
    fn a_frame_lost_in_both_rings_counts_once() {
        let mut t = GpuTimes::new();
        for _ in 0..GPU_TIME_RING {
            core_frame(&mut t);
        }
        core_frame(&mut t);
        assert_eq!(t.dropped(), 1);
        core_frame(&mut t);
        assert_eq!(t.dropped(), 2);
    }

    #[test]
    fn a_second_core_run_in_one_frame_keeps_one_slot() {
        let mut t = GpuTimes::new();
        let a = t.core_start();
        assert_eq!(t.close_open(), Some(a));
        let b = t.core_start();
        assert_eq!(a, b);
        assert_eq!(t.close_open(), Some(b));
        assert_eq!(t.dropped(), 0);
        assert_eq!(t.core_waiting().count(), 1);
    }

    #[test]
    fn an_open_slot_waits_for_nothing_until_its_end_is_marked() {
        let mut t = GpuTimes::new();
        let slot = t.core_start();
        assert_eq!(t.core_waiting().count(), 0, "its end query is not written");
        t.core_read(slot, stamps(0, 10));
        assert_eq!(t.close_open(), Some(slot));
        assert_eq!(
            t.core_waiting().collect::<Vec<_>>(),
            [slot],
            "not read while open"
        );
        t.core_read(slot, stamps(0, 10));
        assert_eq!(t.core_waiting().count(), 0);
    }

    #[test]
    fn a_core_run_with_no_end_is_closed_by_the_next_start() {
        let mut t = GpuTimes::new();
        assert_eq!(t.close_open(), None, "no run is open");
        let first = t.core_start();
        t.compose_slot(true);
        assert_eq!(
            t.close_open(),
            Some(first),
            "the end of the first run comes first"
        );
        let second = t.core_start();
        assert_eq!(t.close_open(), Some(second));
        assert_eq!(t.close_open(), None);
    }

    #[test]
    fn a_new_core_context_has_no_open_run() {
        let mut t = GpuTimes::new();
        t.core_start();
        t.forget_core();
        assert_eq!(t.close_open(), None);
        assert_eq!(t.core_waiting().count(), 0);
    }

    /// A jump of the clock in the core's context spoils the core half: the
    /// frame keeps its composite time. A spoiled composite loses the
    /// frame, and it counts.
    #[test]
    fn a_clock_jump_in_the_core_keeps_the_composite() {
        let mut t = GpuTimes::new();
        let (core, compose) = core_frame(&mut t);
        t.core_read(core, None);
        assert_eq!(t.core_waiting().count(), 0);
        t.compose_read(compose, stamps(0, 10));
        assert_eq!(
            t.take().map(|f| (f.compose_ns, f.core_ns)),
            Some((10, None))
        );
        assert_eq!(t.dropped(), 0);
        let lost = t.compose_slot(false);
        t.compose_read(lost, None);
        assert_eq!(t.take(), None);
        assert_eq!(t.dropped(), 1);
    }

    /// A core that keeps a query buffer bound: no core result is read, and
    /// when the core ring comes round each frame goes with its composite
    /// time only.
    #[test]
    fn a_frame_whose_core_slot_is_lost_goes_with_its_composite() {
        let mut t = GpuTimes::new();
        let (_, compose) = core_frame(&mut t);
        t.compose_read(compose, stamps(0, 10));
        assert_eq!(t.take(), None, "it waits for its core half");
        for _ in 1..GPU_TIME_RING {
            core_frame(&mut t);
        }
        assert_eq!(t.take(), None);
        t.core_start();
        assert_eq!(
            t.take().map(|f| (f.frame, f.compose_ns, f.core_ns)),
            Some((0, 10, None))
        );
        assert_eq!(t.dropped(), 0);
    }

    /// A frame that waits for a core half that is late when a newer frame
    /// is given never gets times, and it counts.
    #[test]
    fn a_frame_passed_while_it_waits_for_its_core_counts() {
        let mut t = GpuTimes::new();
        let (core, compose) = core_frame(&mut t);
        let next = t.compose_slot(false);
        t.compose_read(compose, stamps(0, 10));
        t.compose_read(next, stamps(20, 25));
        assert_eq!(t.take().map(|f| f.frame), Some(1));
        assert_eq!(t.dropped(), 1);
        t.core_read(core, stamps(0, 5));
        assert_eq!(t.take(), None, "the late core half joins nothing");
        assert_eq!(t.dropped(), 1);
    }

    #[test]
    fn a_read_of_a_slot_that_waits_for_nothing_changes_nothing() {
        let mut t = GpuTimes::new();
        t.compose_read(2, stamps(0, 10));
        t.core_read(1, stamps(0, 10));
        assert_eq!(t.take(), None);
        assert_eq!(t.dropped(), 0);
    }

    #[test]
    fn a_new_core_context_leaves_the_old_frames_their_composite() {
        let mut t = GpuTimes::new();
        let (_, compose) = core_frame(&mut t);
        t.forget_core();
        assert_eq!(t.core_waiting().count(), 0);
        t.compose_read(compose, stamps(0, 10));
        assert_eq!(
            t.take().map(|f| (f.compose_ns, f.core_ns)),
            Some((10, None))
        );
        let next = t.compose_slot(false);
        assert_eq!(t.compose_waiting().count(), 1);
        t.compose_read(next, stamps(20, 22));
        assert_eq!(t.take().map(|f| f.core_ns), Some(None));
        assert_eq!(t.dropped(), 0);
    }

    #[test]
    fn stamps_out_of_order_give_zero() {
        let f = times(
            0,
            Stamps { start: 50, end: 40 },
            Some(Stamps { start: 10, end: 60 }),
        );
        assert_eq!(f.compose_ns, 0);
        assert_eq!(f.gap_ns, Some(0));
        assert_eq!(f.core_ns, Some(50));
        assert_eq!(f.span_ns, Some(30));
    }

    #[test]
    fn the_latest_frame_stays_until_a_newer_one_settles() {
        let mut t = GpuTimes::new();
        t.settle();
        assert_eq!(t.latest(), None);
        let first = t.compose_slot(false);
        let second = t.compose_slot(false);
        t.compose_read(first, stamps(0, 10));
        t.settle();
        assert_eq!(t.latest().map(|f| (f.frame, f.compose_ns)), Some((0, 10)));
        t.settle();
        assert_eq!(t.latest().map(|f| f.frame), Some(0), "it stays");
        t.compose_read(second, stamps(20, 23));
        t.settle();
        assert_eq!(t.latest().map(|f| (f.frame, f.compose_ns)), Some((1, 3)));
    }

    #[test]
    fn a_frame_longer_than_the_limit_is_dropped_and_counted() {
        let mut t = GpuTimes::new();
        let slow = t.compose_slot(false);
        t.compose_read(slow, stamps(0, GPU_FRAME_TIME_MAX_NS + 1));
        assert_eq!(t.take(), None);
        assert_eq!(t.dropped(), 1);
        let (core, compose) = core_frame(&mut t);
        t.core_read(core, stamps(0, 10));
        t.compose_read(
            compose,
            stamps(GPU_FRAME_TIME_MAX_NS, GPU_FRAME_TIME_MAX_NS + 20),
        );
        assert_eq!(t.take(), None, "the span is above the limit");
        let edge = t.compose_slot(false);
        t.compose_read(edge, stamps(5, 5 + GPU_FRAME_TIME_MAX_NS));
        assert_eq!(t.take().map(|f| f.compose_ns), Some(GPU_FRAME_TIME_MAX_NS));
        assert_eq!(t.dropped(), 2);
    }

    #[test]
    fn a_clock_jump_drops_its_batch_and_the_next_one() {
        let mut d = Disjoint::default();
        assert!(!d.drops(false));
        assert!(d.drops(true), "the batch of the read that saw the jump");
        assert!(d.drops(false), "the batch on its way during the jump");
        assert!(!d.drops(false));
        assert!(d.drops(true));
        assert!(d.drops(true));
        assert!(d.drops(false));
        assert!(!d.drops(false));
    }

    #[test]
    fn frame_numbers_compare_across_the_wrap() {
        assert!(after(0, u64::MAX));
        assert!(after(5, 3));
        assert!(!after(3, 5));
        assert!(!after(7, 7));
    }
}
