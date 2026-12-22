//! The button that the player presses for an action of a game: one letter
//! of the controller, or none for a long hold. Pure: the app gives it the
//! watched pad and the time of each frame.

use neptron_types::Control;

use crate::control_table::{LETTER_COUNT, LETTERS};
use crate::guided::{
    MAP_IDLE_TIMEOUT_NS, MAP_RELEASE_HINT_NS, MAP_SKIP_HOLD_NS, MAP_TOTAL_TIMEOUT_NS,
};
use crate::pad_test::test_bindings;
use crate::roster::Watched;

/// Waits for one letter of a controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LetterPrompt {
    started_ns: u64,
    /// The time of the last press or release, or of the start.
    changed_ns: u64,
    /// The letters down in the last frame. `None` before the first frame.
    down: Option<[bool; LETTER_COUNT]>,
    /// The letters down at the start, until their release: the button that
    /// opened the prompt is no answer.
    old: [bool; LETTER_COUNT],
    pressed: Option<(Control, u64)>,
}

/// What a frame of a [`LetterPrompt`] gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LetterStep {
    /// The prompt goes on.
    Wait {
        /// The time before the prompt ends with no change, in nanoseconds.
        remaining_ns: u64,
        /// A button is down since the start for [`MAP_RELEASE_HINT_NS`] or
        /// more.
        release: bool,
    },
    /// The player pressed and released this letter.
    Pressed(Control),
    /// The player held a letter for [`MAP_SKIP_HOLD_NS`]: no button.
    Held,
    /// The controller gave no press and no release for
    /// [`MAP_IDLE_TIMEOUT_NS`], or the prompt is open for
    /// [`MAP_TOTAL_TIMEOUT_NS`].
    TimedOut,
}

impl LetterPrompt {
    /// A prompt that opens at `now_ns`.
    pub fn new(now_ns: u64) -> Self {
        Self {
            started_ns: now_ns,
            changed_ns: now_ns,
            down: None,
            old: [false; LETTER_COUNT],
            pressed: None,
        }
    }

    /// Takes the pad of one frame at `now_ns`. It reads the letters as the
    /// map of the pad gives them.
    pub fn update(&mut self, pad: &Watched, now_ns: u64) -> LetterStep {
        let bindings = test_bindings(&pad.map);
        let down = LETTERS.map(|letter| {
            bindings
                .get(letter)
                .is_some_and(|binding| binding.value(&pad.state) != 0)
        });
        let before = *self.down.get_or_insert_with(|| {
            self.old = down;
            down
        });
        self.down = Some(down);
        if down != before {
            self.changed_ns = now_ns;
        }
        for (old, down) in self.old.iter_mut().zip(down) {
            *old &= down;
        }
        if let Some((letter, since_ns)) = self.pressed {
            if !LETTERS.into_iter().zip(down).any(|(l, d)| l == letter && d) {
                return LetterStep::Pressed(letter);
            }
            if now_ns.saturating_sub(since_ns) >= MAP_SKIP_HOLD_NS {
                return LetterStep::Held;
            }
        } else {
            let mut new = LETTERS.into_iter().zip(down.into_iter().zip(self.old));
            self.pressed = new
                .find(|(_, (down, old))| *down && !old)
                .map(|(letter, _)| (letter, now_ns));
        }
        let open_ns = now_ns.saturating_sub(self.started_ns);
        let remaining_ns = MAP_IDLE_TIMEOUT_NS
            .saturating_sub(now_ns.saturating_sub(self.changed_ns))
            .min(MAP_TOTAL_TIMEOUT_NS.saturating_sub(open_ns));
        if remaining_ns == 0 {
            return LetterStep::TimedOut;
        }
        LetterStep::Wait {
            remaining_ns,
            release: self.old.contains(&true) && open_ns >= MAP_RELEASE_HINT_NS,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generic_layout::JoystickCounts;
    use crate::pad_maps::{PadLayout, PadMap};
    use crate::player_map::{Binding, PlayerMap};
    use crate::raw::RawInput;
    use crate::raw_state::{RawReads, RawState};

    const MS: u64 = 1_000_000;

    /// A pad with A on button 0 and B on button 1, and `held` down.
    fn pad(held: &[u8]) -> Watched {
        let mut map = PlayerMap::new();
        map.set(Control::A, Some(Binding::Button(0))).unwrap();
        map.set(Control::B, Some(Binding::Button(1))).unwrap();
        let mut state = RawState::new(RawReads::clamped(2, 0, 0));
        for button in held {
            state.apply(RawInput::JoyButton {
                index: *button,
                pressed: true,
            });
        }
        Watched {
            layout: PadLayout::Joystick(JoystickCounts {
                buttons: 2,
                hats: 0,
                axes: 0,
            }),
            map: PadMap::Player(map),
            state,
        }
    }

    fn waits(step: LetterStep) -> bool {
        matches!(step, LetterStep::Wait { release: false, .. })
    }

    #[test]
    fn a_short_press_gives_its_letter_at_the_release() {
        let mut prompt = LetterPrompt::new(0);
        assert!(waits(prompt.update(&pad(&[]), 0)));
        assert!(waits(prompt.update(&pad(&[1]), 16 * MS)));
        assert!(waits(prompt.update(&pad(&[0, 1]), 32 * MS)));
        let step = prompt.update(&pad(&[0]), 48 * MS);
        assert_eq!(step, LetterStep::Pressed(Control::B), "the first one");
    }

    #[test]
    fn a_hold_gives_no_button() {
        let mut prompt = LetterPrompt::new(0);
        prompt.update(&pad(&[]), 0);
        assert!(waits(prompt.update(&pad(&[0]), 16 * MS)));
        let end = 16 * MS + MAP_SKIP_HOLD_NS;
        assert!(waits(prompt.update(&pad(&[0]), end - 1)));
        assert_eq!(prompt.update(&pad(&[0]), end), LetterStep::Held);
    }

    #[test]
    fn the_button_that_opened_the_prompt_counts_after_its_release() {
        let mut prompt = LetterPrompt::new(0);
        assert!(waits(prompt.update(&pad(&[0]), 0)));
        let late = prompt.update(&pad(&[0]), MAP_RELEASE_HINT_NS);
        assert!(matches!(late, LetterStep::Wait { release: true, .. }));
        // A button that never comes up does not stop the others.
        prompt.update(&pad(&[0, 1]), MAP_RELEASE_HINT_NS + MS);
        let step = prompt.update(&pad(&[0]), MAP_RELEASE_HINT_NS + 2 * MS);
        assert_eq!(step, LetterStep::Pressed(Control::B));

        let mut prompt = LetterPrompt::new(0);
        prompt.update(&pad(&[0]), 0);
        prompt.update(&pad(&[]), MS);
        prompt.update(&pad(&[0]), 2 * MS);
        let step = prompt.update(&pad(&[]), 3 * MS);
        assert_eq!(step, LetterStep::Pressed(Control::A));
    }

    #[test]
    fn the_prompt_ends_with_no_input() {
        let mut prompt = LetterPrompt::new(0);
        prompt.update(&pad(&[0]), 0);
        prompt.update(&pad(&[]), MS);
        let step = prompt.update(&pad(&[]), MS + MAP_IDLE_TIMEOUT_NS - 1);
        assert_eq!(
            step,
            LetterStep::Wait {
                remaining_ns: 1,
                release: false
            }
        );
        let step = prompt.update(&pad(&[]), MS + MAP_IDLE_TIMEOUT_NS);
        assert_eq!(step, LetterStep::TimedOut);
    }
}
