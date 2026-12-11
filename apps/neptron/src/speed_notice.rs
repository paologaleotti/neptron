//! The notice of a game that runs slower than its rate. The session
//! measures the speed over a few seconds (`Session::speed_reading`); this
//! module decides when a notice shows and what it says
//! (`docs/spec/speed-notices.md`).

use neptron_session::{SlowCause, SpeedReading};

/// The speed, in permille of the mode's run rate, below which a game is
/// slow.
pub const SLOW_ENTER_PERMILLE: u32 = 950;

/// The speed, in permille, at or above which a slow game is no longer
/// slow. The gap to [`SLOW_ENTER_PERMILLE`] keeps a game near the limit
/// from turning slow and back again.
pub const SLOW_LEAVE_PERMILLE: u32 = 985;

/// The drop of the speed, in permille, below the speed of the last notice
/// at which a slow game gets a new notice: 15 points.
pub const WORSE_STEP_PERMILLE: u32 = 150;

/// The most speed notices in one game.
pub const SPEED_NOTICES_MAX: u32 = 3;

/// The longest text of a speed notice, in characters: 5 lines of a notice
/// in landscape (35 characters) and in portrait (34).
pub const SPEED_NOTICE_MAX_CHARS: usize = 140;

/// The sentence that a speed notice adds when the sound turned off.
pub const SOUND_OFF_SENTENCE: &str = "The sound is off below half speed.";

/// The causes of a speed notice: each has its own notice in the list.
pub const SPEED_CAUSES: usize = 2;

/// The place of `cause` in a list of [`SPEED_CAUSES`] items.
pub fn cause_slot(cause: SlowCause) -> usize {
    match cause {
        SlowCause::Core => 0,
        SlowCause::Display => 1,
    }
}

/// A notice about the speed of the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeedNotice {
    /// The speed, in percent of the rate of the mode, rounded down.
    pub percent: u32,
    /// What made the game slow.
    pub cause: SlowCause,
    /// The notice tells that the sound is off.
    pub sound_off: bool,
}

impl SpeedNotice {
    /// The text for the player and the log. `raised` is true when the core
    /// draws above its native resolution: the text of a slow machine then
    /// names the setting that lowers the cost.
    pub fn text(self, raised: bool) -> String {
        let percent = self.percent;
        let cause = match self.cause {
            SlowCause::Core if raised => "Lower Internal resolution in Game options.",
            SlowCause::Core => "This machine is too slow for it.",
            SlowCause::Display => "The display shows its frames late.",
        };
        let sound = if self.sound_off {
            format!(" {SOUND_OFF_SENTENCE}")
        } else {
            String::new()
        };
        format!("This game runs at {percent}% speed. {cause}{sound}")
    }
}

/// When the speed notices of a game show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SpeedNotices {
    /// The game is slow: it went below [`SLOW_ENTER_PERMILLE`] and not yet
    /// back to [`SLOW_LEAVE_PERMILLE`].
    slow: bool,
    /// Notices shown in this game.
    shown: u32,
    /// A notice named the machine as the cause.
    core_told: bool,
    /// A notice named the display as the cause.
    display_told: bool,
    /// The cause of the notice that told that the sound is off.
    sound_cause: Option<SlowCause>,
    /// The speed of the last notice, in permille.
    last_permille: Option<u32>,
    /// The last block of the window of the last notice.
    last_block: Option<u64>,
}

impl SpeedNotices {
    /// The state at the start of a game: nothing shown yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// One frame with the `reading` of the session, `None` while it has
    /// none. `waits` tells whether the notice of a cause still waits for
    /// the quick menu: a new notice of that cause replaces its text.
    /// Returns the notice to show now, if any.
    ///
    /// A game is slow below [`SLOW_ENTER_PERMILLE`] until it is back at
    /// [`SLOW_LEAVE_PERMILLE`]. A slow game gets a notice the first time
    /// for each cause. It gets one again only from a reading whose whole
    /// window came after the last notice: when its speed is
    /// [`WORSE_STEP_PERMILLE`] below the last notice, or when its sound
    /// turned off and no notice told it. At most [`SPEED_NOTICES_MAX`] in a
    /// game. A notice that replaces a waiting notice of its cause keeps the
    /// sound sentence of that notice.
    pub fn step(
        &mut self,
        reading: Option<SpeedReading>,
        waits: impl Fn(SlowCause) -> bool,
    ) -> Option<SpeedNotice> {
        let reading = reading?;
        if self.slow {
            self.slow = reading.permille < SLOW_LEAVE_PERMILLE;
        } else {
            self.slow = reading.permille < SLOW_ENTER_PERMILLE;
        }
        if !self.slow || self.shown >= SPEED_NOTICES_MAX {
            return None;
        }
        let new_cause = match reading.cause {
            SlowCause::Core => !self.core_told,
            SlowCause::Display => !self.display_told,
        };
        let settled = self
            .last_block
            .is_none_or(|last| reading.first_block > last);
        let worse = settled
            && self
                .last_permille
                .is_some_and(|last| reading.permille.saturating_add(WORSE_STEP_PERMILLE) <= last);
        let new_sound = settled && reading.sound_off && self.sound_cause.is_none();
        if !(new_cause || worse || new_sound) {
            return None;
        }
        match reading.cause {
            SlowCause::Core => self.core_told = true,
            SlowCause::Display => self.display_told = true,
        }
        let kept_sound = self.sound_cause == Some(reading.cause) && waits(reading.cause);
        if new_sound {
            self.sound_cause = Some(reading.cause);
        }
        self.last_permille = Some(reading.permille);
        self.last_block = Some(reading.last_block);
        self.shown += 1;
        Some(SpeedNotice {
            percent: reading.permille / 10,
            cause: reading.cause,
            sound_off: new_sound || kept_sound,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Readings one after the other, each from a new window, as the
    /// session gives them every 5 s.
    struct Feed {
        notices: SpeedNotices,
        block: u64,
        /// The notices of this game still wait for the quick menu.
        waiting: bool,
    }

    impl Feed {
        fn new() -> Self {
            Self {
                notices: SpeedNotices::new(),
                block: 0,
                waiting: false,
            }
        }

        fn reading(&mut self, permille: u32, cause: SlowCause, sound_off: bool) -> SpeedReading {
            let first_block = self.block;
            self.block += 5;
            SpeedReading {
                permille,
                cause,
                sound_off,
                first_block,
                last_block: first_block + 4,
            }
        }

        fn take(&mut self, reading: SpeedReading) -> Option<SpeedNotice> {
            let waiting = self.waiting;
            self.notices.step(Some(reading), |_| waiting)
        }

        fn core(&mut self, permille: u32) -> Option<SpeedNotice> {
            let reading = self.reading(permille, SlowCause::Core, false);
            self.take(reading)
        }

        fn display(&mut self, permille: u32) -> Option<SpeedNotice> {
            let reading = self.reading(permille, SlowCause::Display, false);
            self.take(reading)
        }

        fn quiet(&mut self, permille: u32) -> Option<SpeedNotice> {
            let reading = self.reading(permille, SlowCause::Core, true);
            self.take(reading)
        }
    }

    fn slow(percent: u32, sound_off: bool) -> Option<SpeedNotice> {
        Some(SpeedNotice {
            percent,
            cause: SlowCause::Core,
            sound_off,
        })
    }

    #[test]
    fn no_reading_shows_nothing() {
        let mut state = SpeedNotices::new();
        assert_eq!(state.step(None, |_| false), None);
    }

    #[test]
    fn a_game_is_slow_below_95_percent() {
        let mut feed = Feed::new();
        assert_eq!(feed.core(950), None, "at the limit");
        assert_eq!(feed.core(949), slow(94, false));
    }

    #[test]
    fn a_game_near_the_limit_does_not_flip() {
        let mut feed = Feed::new();
        assert!(feed.core(940).is_some());
        for permille in [960, 984, 940, 970, 930, 984] {
            assert_eq!(feed.core(permille), None, "{permille}");
        }
        assert!(feed.notices.slow, "still slow below 98.5 %");
        assert_eq!(feed.core(985), None);
        assert!(!feed.notices.slow, "full speed at 98.5 %");
        assert_eq!(feed.core(949), None, "slow again, same cause");
    }

    #[test]
    fn each_cause_shows_once() {
        let mut feed = Feed::new();
        assert!(feed.core(800).is_some());
        assert_eq!(feed.core(1_000), None);
        assert_eq!(feed.core(800), None, "the machine again");
        let notice = feed.display(800).unwrap();
        assert_eq!(notice.cause, SlowCause::Display);
        assert_eq!(feed.display(800), None);
    }

    #[test]
    fn a_game_15_points_worse_shows_again() {
        let mut feed = Feed::new();
        assert!(feed.core(900).is_some());
        assert_eq!(feed.core(751), None, "14.9 points");
        assert_eq!(feed.core(750).unwrap().percent, 75);
        assert_eq!(feed.core(700), None, "from the last notice");
        assert_eq!(feed.core(600).unwrap().percent, 60);
    }

    /// A reading whose window began before the last notice ended holds
    /// frames of the change: it shows nothing, and the first reading of a
    /// whole new window shows the settled speed.
    #[test]
    fn only_a_settled_reading_shows_again() {
        let mut feed = Feed::new();
        let first = feed.reading(900, SlowCause::Core, false);
        assert!(feed.take(first).is_some());
        let overlap = SpeedReading {
            permille: 600,
            first_block: first.last_block,
            last_block: first.last_block + 4,
            ..first
        };
        assert_eq!(feed.take(overlap), None, "in the middle of the change");
        let quiet = SpeedReading {
            sound_off: true,
            ..overlap
        };
        assert_eq!(feed.take(quiet), None, "the sound too");
        assert_eq!(feed.core(400), slow(40, false));
    }

    #[test]
    fn the_sound_is_told_once() {
        let mut feed = Feed::new();
        assert!(!feed.core(600).unwrap().sound_off);
        assert!(feed.quiet(450).unwrap().sound_off);
        assert_eq!(feed.quiet(450), None);
        assert_eq!(feed.core(600), None);
        assert_eq!(feed.quiet(450), None, "told already");
    }

    #[test]
    fn a_slow_game_with_no_sound_gets_one_notice() {
        let mut feed = Feed::new();
        assert_eq!(feed.quiet(410), slow(41, true));
        for _ in 0..1_000 {
            assert_eq!(feed.quiet(410), None);
        }
    }

    #[test]
    fn at_most_three_notices_in_a_game() {
        let mut feed = Feed::new();
        assert!(feed.core(940).is_some());
        assert!(feed.core(780).is_some());
        assert!(feed.display(600).is_some());
        assert_eq!(feed.quiet(300), None);
        assert_eq!(feed.core(100), None);
    }

    /// The scenes of Killer Instinct get heavier while the player does not
    /// open the quick menu: each notice replaces the one that waits, and
    /// the last one keeps the sound sentence of the one before it.
    #[test]
    fn a_waiting_notice_keeps_its_sound_sentence() {
        let mut feed = Feed {
            waiting: true,
            ..Feed::new()
        };
        assert_eq!(feed.core(1_000), None);
        assert_eq!(feed.core(890), slow(89, false));
        assert_eq!(feed.core(780), None, "11 points");
        assert_eq!(feed.quiet(670), slow(67, true));
        assert_eq!(feed.quiet(560), None, "11 points");
        assert_eq!(feed.quiet(450), slow(45, true));
    }

    /// The same scenes, and the player read each notice: the last one does
    /// not tell the sound again.
    #[test]
    fn a_read_notice_does_not_pass_its_sound_sentence_on() {
        let mut feed = Feed::new();
        assert_eq!(feed.core(890), slow(89, false));
        assert_eq!(feed.quiet(670), slow(67, true));
        assert_eq!(feed.quiet(450), slow(45, false));
    }

    /// A notice of the other cause does not take the sound sentence of a
    /// waiting notice of the machine.
    #[test]
    fn the_sound_sentence_stays_with_its_cause() {
        let mut feed = Feed {
            waiting: true,
            ..Feed::new()
        };
        assert_eq!(feed.quiet(450), slow(45, true));
        let notice = feed.display(300).unwrap();
        assert_eq!(notice.cause, SlowCause::Display);
        assert!(!notice.sound_off);
    }

    #[test]
    fn each_cause_has_its_slot() {
        assert_ne!(cause_slot(SlowCause::Core), cause_slot(SlowCause::Display));
        assert!(cause_slot(SlowCause::Core) < SPEED_CAUSES);
        assert!(cause_slot(SlowCause::Display) < SPEED_CAUSES);
    }

    #[test]
    fn the_texts() {
        let notice = SpeedNotice {
            percent: 45,
            cause: SlowCause::Core,
            sound_off: false,
        };
        assert_eq!(
            notice.text(false),
            "This game runs at 45% speed. This machine is too slow for it."
        );
        assert_eq!(
            notice.text(true),
            "This game runs at 45% speed. Lower Internal resolution in Game options."
        );
        let display = SpeedNotice {
            cause: SlowCause::Display,
            ..notice
        };
        assert_eq!(
            display.text(true),
            "This game runs at 45% speed. The display shows its frames late."
        );
        let quiet = SpeedNotice {
            sound_off: true,
            ..notice
        };
        assert_eq!(
            quiet.text(false),
            "This game runs at 45% speed. This machine is too slow for it. \
             The sound is off below half speed."
        );
    }

    #[test]
    fn every_text_fits_the_limit() {
        for cause in [SlowCause::Core, SlowCause::Display] {
            for raised in [false, true] {
                let notice = SpeedNotice {
                    percent: 100,
                    cause,
                    sound_off: true,
                };
                let length = notice.text(raised).chars().count();
                assert!(length <= SPEED_NOTICE_MAX_CHARS, "{length}");
            }
        }
        let longest = SpeedNotice {
            percent: 94,
            cause: SlowCause::Core,
            sound_off: true,
        };
        assert_eq!(longest.text(true).chars().count(), 106);
    }
}
