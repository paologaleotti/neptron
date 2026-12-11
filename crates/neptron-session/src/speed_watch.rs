//! The speed of the game for the notices: every core frame over a few
//! seconds, with the cause of the time it lost. The audio keeps its own
//! fast measure in `speed.rs`; this one is slow on purpose, so a notice
//! tells the speed that the player feels.

/// The length of one block of the window, in nanoseconds of the session
/// clock: 1 s.
pub const NOTICE_BLOCK_NS: u64 = 1_000_000_000;

/// The blocks of the window: 5 s. Many late flips of a display that is
/// late about 12 times a second fit in it, so their mean is steady to
/// about one point.
pub const NOTICE_WINDOW_BLOCKS: usize = 5;

/// The time after a start, a modeset, a return from the quick menu, a
/// hitch or any other frame that clears the window, in which no frame
/// counts, in nanoseconds: 3 s. The first frames after such a change are
/// slow for reasons that end by themselves (a modeset, a shader compile).
pub const NOTICE_SETTLE_NS: u64 = 3_000_000_000;

/// The longest cycle, in nanoseconds, that the window takes: 250 ms. A
/// longer one is a hitch (a disc read, a shader compile, a state load), not
/// the speed of the game: it clears the window, which settles again, so one
/// hitch never gives a notice of a slow machine.
pub const NOTICE_HITCH_NS: u64 = 250_000_000;

/// The share of the lost time that the display lost, in permille, above
/// which the display is the cause: 2/3.
pub const CAUSE_DISPLAY_ABOVE_PERMILLE: u64 = 667;

/// The share of the lost time that the display lost, in permille, below
/// which the core is the cause: 1/3. Between this and
/// [`CAUSE_DISPLAY_ABOVE_PERMILLE`], and with no lost time, the cause of
/// the reading before stays, so a share near one half does not flip it.
pub const CAUSE_CORE_BELOW_PERMILLE: u64 = 333;

/// What made the game lose its time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlowCause {
    /// The work of the frames (the core and the present) took more than
    /// the interval: the machine is too slow for the game.
    Core,
    /// The work fit, and the display showed the frames late.
    Display,
}

/// The speed of the game over the last [`NOTICE_WINDOW_BLOCKS`] blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeedReading {
    /// The core frames of the window over the frames that the run rate of
    /// the mode gives in the same time, in permille.
    pub permille: u32,
    /// The cause of the lost time, with the limits
    /// [`CAUSE_DISPLAY_ABOVE_PERMILLE`] and [`CAUSE_CORE_BELOW_PERMILLE`].
    pub cause: SlowCause,
    /// The audio was muted below half speed for more than half of the
    /// window.
    pub sound_off: bool,
    /// The number of the first block of the window, counted from 0 at the
    /// start of the game. A reading whose first block comes after the last
    /// block of another reading holds none of its frames.
    pub first_block: u64,
    /// The number of the last block of the window.
    pub last_block: u64,
}

/// One core frame for the watch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WatchFrame {
    /// The end of the frame, on the session clock.
    pub(crate) end_ns: u64,
    /// The time from the end of the frame before to the end of the frame.
    pub(crate) cycle_ns: u64,
    /// The time of one core frame at the run rate of the mode.
    pub(crate) run_interval_ns: u64,
    /// The work of the frame fit in one flip interval: a lost time is the
    /// display's.
    pub(crate) work_fit: bool,
    /// The audio was muted below half speed.
    pub(crate) muted: bool,
}

/// The sums of one block.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Block {
    elapsed_ns: u64,
    expected_ns: u64,
    core_lost_ns: u64,
    display_lost_ns: u64,
    muted_ns: u64,
}

impl Block {
    fn add(&mut self, other: &Block) {
        self.elapsed_ns = self.elapsed_ns.saturating_add(other.elapsed_ns);
        self.expected_ns = self.expected_ns.saturating_add(other.expected_ns);
        self.core_lost_ns = self.core_lost_ns.saturating_add(other.core_lost_ns);
        self.display_lost_ns = self.display_lost_ns.saturating_add(other.display_lost_ns);
        self.muted_ns = self.muted_ns.saturating_add(other.muted_ns);
    }
}

/// The blocks of the window, in a ring made at launch.
#[derive(Debug, Clone)]
pub(crate) struct SpeedWatch {
    blocks: [Block; NOTICE_WINDOW_BLOCKS],
    /// The index the next closed block goes to.
    next: usize,
    /// The closed blocks in the ring.
    len: usize,
    current: Block,
    /// The end of the first frame after a clear; `None` right after it.
    settle_from_ns: Option<u64>,
    reading: Option<SpeedReading>,
    /// The blocks closed since the start of the game. A clear keeps it.
    closed: u64,
    /// The cause of the last reading. A clear keeps it.
    cause: SlowCause,
}

impl SpeedWatch {
    /// An empty watch.
    pub(crate) fn new() -> Self {
        Self {
            blocks: [Block::default(); NOTICE_WINDOW_BLOCKS],
            next: 0,
            len: 0,
            current: Block::default(),
            settle_from_ns: None,
            reading: None,
            closed: 0,
            cause: SlowCause::Core,
        }
    }

    /// Drops every block. The frames of the next [`NOTICE_SETTLE_NS`] do
    /// not count.
    pub(crate) fn clear(&mut self) {
        *self = Self {
            closed: self.closed,
            cause: self.cause,
            ..Self::new()
        };
    }

    /// Adds one core frame.
    pub(crate) fn push(&mut self, frame: WatchFrame) {
        if frame.cycle_ns > NOTICE_HITCH_NS {
            self.clear();
            return;
        }
        let from = *self.settle_from_ns.get_or_insert(frame.end_ns);
        if frame.end_ns.saturating_sub(from) < NOTICE_SETTLE_NS {
            return;
        }
        let lost_ns = frame.cycle_ns.saturating_sub(frame.run_interval_ns);
        let block = &mut self.current;
        block.elapsed_ns = block.elapsed_ns.saturating_add(frame.cycle_ns);
        block.expected_ns = block.expected_ns.saturating_add(frame.run_interval_ns);
        if frame.work_fit {
            block.display_lost_ns = block.display_lost_ns.saturating_add(lost_ns);
        } else {
            block.core_lost_ns = block.core_lost_ns.saturating_add(lost_ns);
        }
        if frame.muted {
            block.muted_ns = block.muted_ns.saturating_add(frame.cycle_ns);
        }
        if block.elapsed_ns >= NOTICE_BLOCK_NS {
            self.close_block();
        }
    }

    /// The speed of the last full window, updated at the end of each
    /// block. `None` until the window is full.
    pub(crate) fn reading(&self) -> Option<SpeedReading> {
        self.reading
    }

    fn close_block(&mut self) {
        self.blocks[self.next] = std::mem::take(&mut self.current);
        self.next = (self.next + 1) % NOTICE_WINDOW_BLOCKS;
        self.len = (self.len + 1).min(NOTICE_WINDOW_BLOCKS);
        self.closed += 1;
        if self.len == NOTICE_WINDOW_BLOCKS {
            let reading = self.read();
            self.cause = reading.cause;
            self.reading = Some(reading);
        }
    }

    fn read(&self) -> SpeedReading {
        let mut sum = Block::default();
        for block in &self.blocks {
            sum.add(block);
        }
        let permille = u128::from(sum.expected_ns) * 1_000 / u128::from(sum.elapsed_ns.max(1));
        let lost = u128::from(sum.core_lost_ns) + u128::from(sum.display_lost_ns);
        let display_share = (lost > 0).then(|| u128::from(sum.display_lost_ns) * 1_000 / lost);
        let cause = match display_share {
            Some(share) if share > u128::from(CAUSE_DISPLAY_ABOVE_PERMILLE) => SlowCause::Display,
            Some(share) if share < u128::from(CAUSE_CORE_BELOW_PERMILLE) => SlowCause::Core,
            _ => self.cause,
        };
        SpeedReading {
            permille: u32::try_from(permille).unwrap_or(u32::MAX),
            cause,
            sound_off: u128::from(sum.muted_ns) * 2 > u128::from(sum.elapsed_ns),
            first_block: self.closed - NOTICE_WINDOW_BLOCKS as u64,
            last_block: self.closed - 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIELD_NS: u64 = 16_666_667;

    /// Pushes frames of `cycle_ns` from `start_ns` for `duration_ns`, and
    /// returns the end of the last one.
    fn run(watch: &mut SpeedWatch, start_ns: u64, duration_ns: u64, frame: WatchFrame) -> u64 {
        let mut now = start_ns;
        while now < start_ns + duration_ns {
            now += frame.cycle_ns;
            watch.push(WatchFrame {
                end_ns: now,
                ..frame
            });
        }
        now
    }

    fn frame(cycle_ns: u64, work_fit: bool) -> WatchFrame {
        WatchFrame {
            end_ns: 0,
            cycle_ns,
            run_interval_ns: FIELD_NS,
            work_fit,
            muted: false,
        }
    }

    const FULL_NS: u64 = NOTICE_SETTLE_NS + NOTICE_BLOCK_NS * NOTICE_WINDOW_BLOCKS as u64;

    #[test]
    fn a_steady_core_at_90_percent_reads_900() {
        let mut watch = SpeedWatch::new();
        run(
            &mut watch,
            0,
            FULL_NS + NOTICE_BLOCK_NS,
            frame(FIELD_NS * 10 / 9, false),
        );
        let reading = watch.reading().unwrap();
        assert!(reading.permille.abs_diff(900) <= 1, "{reading:?}");
        assert_eq!(reading.cause, SlowCause::Core);
        assert!(!reading.sound_off);
    }

    #[test]
    fn a_fast_core_reads_full_speed() {
        let mut watch = SpeedWatch::new();
        run(
            &mut watch,
            0,
            FULL_NS + NOTICE_BLOCK_NS,
            frame(FIELD_NS, true),
        );
        assert_eq!(watch.reading().unwrap().permille, 1_000);
    }

    #[test]
    fn no_reading_before_the_settle_and_a_full_window() {
        let mut watch = SpeedWatch::new();
        let end = run(
            &mut watch,
            0,
            FULL_NS - NOTICE_BLOCK_NS,
            frame(FIELD_NS * 2, false),
        );
        assert_eq!(watch.reading(), None);
        run(
            &mut watch,
            end,
            2 * NOTICE_BLOCK_NS,
            frame(FIELD_NS * 2, false),
        );
        assert!(watch.reading().is_some());
    }

    /// One frame in four is a field late while every work fits: the
    /// display made the frames late, and the speed is the true one.
    #[test]
    fn late_flips_of_frames_that_fit_read_the_display() {
        let mut watch = SpeedWatch::new();
        let mut now = 0;
        let mut k = 0_u64;
        while now < FULL_NS + NOTICE_BLOCK_NS {
            let cycle = if k % 4 == 3 { 2 * FIELD_NS } else { FIELD_NS };
            now += cycle;
            k += 1;
            watch.push(WatchFrame {
                end_ns: now,
                ..frame(cycle, true)
            });
        }
        let reading = watch.reading().unwrap();
        assert!(reading.permille.abs_diff(800) <= 5, "{reading:?}");
        assert_eq!(reading.cause, SlowCause::Display);
    }

    /// Pushes one pattern of `(cycle, work fit)` again and again, from
    /// `start_ns` for `duration_ns`, and returns the end of the last frame.
    fn run_pattern(
        watch: &mut SpeedWatch,
        start_ns: u64,
        duration_ns: u64,
        pattern: &[(u64, bool)],
    ) -> u64 {
        let mut now = start_ns;
        for &(cycle, fit) in pattern.iter().cycle() {
            if now >= start_ns + duration_ns {
                break;
            }
            now += cycle;
            watch.push(WatchFrame {
                end_ns: now,
                ..frame(cycle, fit)
            });
        }
        now
    }

    #[test]
    fn a_small_share_of_the_display_names_the_core() {
        let mut watch = SpeedWatch::new();
        let pattern = [
            (FIELD_NS * 4, false),
            (FIELD_NS * 2, true),
            (FIELD_NS, true),
        ];
        run_pattern(&mut watch, 0, FULL_NS + NOTICE_BLOCK_NS, &pattern);
        assert_eq!(watch.reading().unwrap().cause, SlowCause::Core);
    }

    /// A share of the display between 1/3 and 2/3 keeps the cause of the
    /// reading before, in both directions.
    #[test]
    fn the_cause_does_not_flip_near_one_half() {
        let window_ns = NOTICE_BLOCK_NS * (NOTICE_WINDOW_BLOCKS as u64 + 2);
        let half = [
            (FIELD_NS * 2, false),
            (FIELD_NS * 2, true),
            (FIELD_NS, true),
        ];
        let mut watch = SpeedWatch::new();
        let end = run_pattern(
            &mut watch,
            0,
            FULL_NS + NOTICE_BLOCK_NS,
            &[(FIELD_NS * 2, true)],
        );
        assert_eq!(watch.reading().unwrap().cause, SlowCause::Display);
        run_pattern(&mut watch, end, window_ns, &half);
        assert_eq!(watch.reading().unwrap().cause, SlowCause::Display);
        let mut watch = SpeedWatch::new();
        let end = run_pattern(
            &mut watch,
            0,
            FULL_NS + NOTICE_BLOCK_NS,
            &[(FIELD_NS * 2, false)],
        );
        assert_eq!(watch.reading().unwrap().cause, SlowCause::Core);
        run_pattern(&mut watch, end, window_ns, &half);
        assert_eq!(watch.reading().unwrap().cause, SlowCause::Core);
    }

    #[test]
    fn a_hitch_clears_the_window_and_settles_again() {
        let mut watch = SpeedWatch::new();
        let end = run(
            &mut watch,
            0,
            FULL_NS + NOTICE_BLOCK_NS,
            frame(FIELD_NS, true),
        );
        let before = watch.reading().unwrap();
        let hitch = NOTICE_HITCH_NS + 1;
        watch.push(WatchFrame {
            end_ns: end + hitch,
            ..frame(hitch, false)
        });
        assert_eq!(watch.reading(), None);
        let end = run(
            &mut watch,
            end + hitch,
            FULL_NS - NOTICE_BLOCK_NS,
            frame(FIELD_NS, true),
        );
        assert_eq!(watch.reading(), None, "settle and window again");
        run(&mut watch, end, 2 * NOTICE_BLOCK_NS, frame(FIELD_NS, true));
        let after = watch.reading().unwrap();
        assert_eq!(after.permille, 1_000);
        assert!(
            after.first_block > before.last_block,
            "{before:?} {after:?}"
        );
    }

    #[test]
    fn a_cycle_at_the_hitch_limit_counts() {
        let mut watch = SpeedWatch::new();
        let end = run(
            &mut watch,
            0,
            FULL_NS + NOTICE_BLOCK_NS,
            frame(FIELD_NS, true),
        );
        watch.push(WatchFrame {
            end_ns: end + NOTICE_HITCH_NS,
            ..frame(NOTICE_HITCH_NS, false)
        });
        assert!(watch.reading().is_some());
    }

    #[test]
    fn the_blocks_of_a_reading_are_numbered() {
        let mut watch = SpeedWatch::new();
        let end = run(
            &mut watch,
            0,
            FULL_NS + NOTICE_BLOCK_NS,
            frame(FIELD_NS, true),
        );
        let first = watch.reading().unwrap();
        assert_eq!(
            first.last_block - first.first_block,
            NOTICE_WINDOW_BLOCKS as u64 - 1
        );
        run(&mut watch, end, NOTICE_BLOCK_NS * 2, frame(FIELD_NS, true));
        let later = watch.reading().unwrap();
        assert!(later.last_block > first.last_block);
        assert!(later.first_block <= first.last_block, "the windows overlap");
    }

    #[test]
    fn a_mute_for_most_of_the_window_reads_sound_off() {
        let mut watch = SpeedWatch::new();
        let muted = WatchFrame {
            muted: true,
            ..frame(FIELD_NS * 5 / 2, false)
        };
        run(&mut watch, 0, FULL_NS + NOTICE_BLOCK_NS, muted);
        let reading = watch.reading().unwrap();
        assert!(reading.sound_off, "{reading:?}");
        assert!(reading.permille.abs_diff(400) <= 1, "{reading:?}");
    }

    #[test]
    fn a_short_mute_is_not_sound_off() {
        let mut watch = SpeedWatch::new();
        let end = run(&mut watch, 0, FULL_NS, frame(FIELD_NS * 2, false));
        let muted = WatchFrame {
            muted: true,
            ..frame(FIELD_NS * 2, false)
        };
        let end = run(&mut watch, end, NOTICE_BLOCK_NS, muted);
        run(&mut watch, end, NOTICE_BLOCK_NS, frame(FIELD_NS * 2, false));
        assert!(!watch.reading().unwrap().sound_off);
    }

    #[test]
    fn a_clear_drops_the_reading_and_settles_again() {
        let mut watch = SpeedWatch::new();
        let end = run(
            &mut watch,
            0,
            FULL_NS + NOTICE_BLOCK_NS,
            frame(FIELD_NS, true),
        );
        assert!(watch.reading().is_some());
        watch.clear();
        assert_eq!(watch.reading(), None);
        let end = run(
            &mut watch,
            end,
            FULL_NS - NOTICE_BLOCK_NS,
            frame(FIELD_NS, true),
        );
        assert_eq!(watch.reading(), None, "settle and window again");
        run(&mut watch, end, 2 * NOTICE_BLOCK_NS, frame(FIELD_NS, true));
        assert!(watch.reading().is_some());
    }

    #[test]
    fn the_window_follows_a_change_within_its_length() {
        let mut watch = SpeedWatch::new();
        let end = run(
            &mut watch,
            0,
            FULL_NS + NOTICE_BLOCK_NS,
            frame(FIELD_NS, true),
        );
        let window_ns = NOTICE_BLOCK_NS * NOTICE_WINDOW_BLOCKS as u64;
        run(
            &mut watch,
            end,
            window_ns + 2 * NOTICE_BLOCK_NS,
            frame(FIELD_NS * 2, false),
        );
        let reading = watch.reading().unwrap();
        assert!(reading.permille.abs_diff(500) <= 1, "{reading:?}");
    }
}
