//! The table that turns the letters of a controller into the letters of a
//! game, for one port.

use neptron_types::Control;

use crate::state::MAPPED_CONTROLS;

/// The number of letters of a [`ControlTable`]: the buttons of the
/// RetroPad, without its axes.
pub const LETTER_COUNT: usize = 16;

/// The letters of a [`ControlTable`], in the order of the libretro button
/// ids.
pub const LETTERS: [Control; LETTER_COUNT] = {
    let mut letters = [Control::B; LETTER_COUNT];
    let mut i = 0;
    while i < LETTER_COUNT {
        letters[i] = MAPPED_CONTROLS[i];
        i += 1;
    }
    letters
};

/// For each letter of the game, the letter of the controller that feeds
/// it, or none. The session applies it to the pad of a port on its way to
/// the core; the menus never see it.
///
/// One letter of the controller feeds at most one letter of the game: every
/// constructor and every change keeps this.
///
/// It is `Copy` and has a fixed size, so the frame thread reads it with no
/// allocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlTable([Option<Control>; LETTER_COUNT]);

/// Why a list of changes is no table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TableError {
    /// An axis stands where a letter must be.
    #[error("{control:?} is not a letter")]
    NotALetter {
        /// The axis.
        control: Control,
    },
    /// Two changes name the same letter of the game.
    #[error("the game letter {letter:?} is there twice")]
    GameLetterTwice {
        /// The letter.
        letter: Control,
    },
    /// Two letters of the game come from one letter of the controller, so
    /// another letter of the controller does nothing.
    #[error("the controller letter {letter:?} feeds two game letters")]
    ControllerLetterTwice {
        /// The letter.
        letter: Control,
    },
}

impl ControlTable {
    /// Each letter of the game from the same letter of the controller.
    pub const SAME: Self = {
        let mut sources = [None; LETTER_COUNT];
        let mut i = 0;
        while i < LETTER_COUNT {
            sources[i] = Some(LETTERS[i]);
            i += 1;
        }
        Self(sources)
    };

    /// The table of a layout, from its changes as `(letter of the game,
    /// letter of the controller)`. A letter with no change keeps the same
    /// letter.
    ///
    /// # Errors
    ///
    /// [`TableError`] when the result is not one-to-one: a layout never
    /// puts two actions on one button and never leaves a button with none.
    pub fn one_to_one(changes: &[(Control, Control)]) -> Result<Self, TableError> {
        let mut table = Self::SAME;
        for (i, (game, controller)) in changes.iter().enumerate() {
            for control in [*game, *controller] {
                if slot(control).is_none() {
                    return Err(TableError::NotALetter { control });
                }
            }
            if changes[..i].iter().any(|(letter, _)| letter == game) {
                return Err(TableError::GameLetterTwice { letter: *game });
            }
            if let Some(slot) = slot(*game) {
                table.0[slot] = Some(*controller);
            }
        }
        for (i, source) in table.0.iter().enumerate() {
            if let Some(letter) = source
                && table.0[..i].contains(source)
            {
                return Err(TableError::ControllerLetterTwice { letter: *letter });
            }
        }
        Ok(table)
    }

    /// The table of `sources`, in the order of [`LETTERS`]. A letter of
    /// the controller that an earlier place has already feeds nothing more.
    pub(crate) fn from_sources(mut sources: [Option<Control>; LETTER_COUNT]) -> Self {
        for i in 0..LETTER_COUNT {
            if sources[i].is_some() && sources[..i].contains(&sources[i]) {
                sources[i] = None;
            }
        }
        Self(sources)
    }

    /// The same table with the letter `game` of the game from `controller`,
    /// or from no button. The letter that `controller` fed before takes the
    /// old button of `game`, or none when `game` had none: a swap. Nothing
    /// changes for an axis.
    pub fn with(mut self, game: Control, controller: Option<Control>) -> Self {
        let Some(slot) = slot(game) else {
            return self;
        };
        if let Some(controller) = controller {
            if self::slot(controller).is_none() {
                return self;
            }
            if let Some(other) = self.0.iter().position(|s| *s == Some(controller)) {
                self.0[other] = self.0[slot];
            }
        }
        self.0[slot] = controller;
        self
    }

    /// The letter of the controller that feeds the letter `game` of the
    /// game. `None` for a letter with no button, and for an axis.
    pub fn source(&self, game: Control) -> Option<Control> {
        slot(game).and_then(|i| self.0[i])
    }

    /// The letter of the game that the letter `controller` of the
    /// controller feeds, or `None` for a free button.
    pub fn fed_by(&self, controller: Control) -> Option<Control> {
        LETTERS
            .into_iter()
            .find(|game| self.source(*game) == Some(controller))
    }
}

impl Default for ControlTable {
    fn default() -> Self {
        Self::SAME
    }
}

/// The place of `letter` in [`LETTERS`], or `None` for an axis.
pub(crate) fn slot(letter: Control) -> Option<usize> {
    let i = crate::state::index(letter);
    (i < LETTER_COUNT).then_some(i)
}

#[cfg(test)]
mod tests {
    use Control::*;

    use super::*;

    #[test]
    fn a_letter_with_no_change_keeps_the_same_letter() {
        assert_eq!(LETTERS[LETTER_COUNT - 1], R3, "the buttons come first");
        for letter in LETTERS {
            assert_eq!(ControlTable::SAME.source(letter), Some(letter));
            assert_eq!(ControlTable::SAME.fed_by(letter), Some(letter));
        }
        assert_eq!(ControlTable::one_to_one(&[]), Ok(ControlTable::SAME));
        assert_eq!(ControlTable::default(), ControlTable::SAME);
    }

    #[test]
    fn the_changes_of_a_layout_move_the_letters() {
        let table = ControlTable::one_to_one(&[(L, R), (R, R2), (L2, L), (R2, L2)]).unwrap();
        assert_eq!(table.source(L), Some(R));
        assert_eq!(table.source(R2), Some(L2));
        assert_eq!(table.source(Y), Some(Y));
        assert_eq!(table.fed_by(R), Some(L));
        assert_eq!(table.source(LeftX), None, "an axis is no letter");
    }

    #[test]
    fn a_table_that_is_not_one_to_one_is_refused() {
        assert_eq!(
            ControlTable::one_to_one(&[(L, R)]),
            Err(TableError::ControllerLetterTwice { letter: R })
        );
        assert_eq!(
            ControlTable::one_to_one(&[(L, R), (L, X)]),
            Err(TableError::GameLetterTwice { letter: L })
        );
        for change in [(LeftX, A), (A, R2Analog)] {
            assert!(matches!(
                ControlTable::one_to_one(&[change]),
                Err(TableError::NotALetter { .. })
            ));
        }
    }

    #[test]
    fn a_change_swaps_two_buttons_and_never_shares_one() {
        let table = ControlTable::SAME.with(L2, Some(L));
        assert_eq!(table.fed_by(L), Some(L2));
        assert_eq!(table.source(L), Some(L2), "L takes the old button of L2");
        let table = ControlTable::SAME.with(R3, None);
        assert_eq!((table.source(R3), table.fed_by(R3)), (None, None));
        let free = table.with(A, Some(R3));
        assert_eq!((free.source(A), free.fed_by(A)), (Some(R3), None));
        let none = table.with(R3, Some(A));
        assert_eq!((none.source(R3), none.source(A)), (Some(A), None));
        assert_eq!(table.with(LeftX, Some(A)), table);
        assert_eq!(table.with(A, Some(LeftX)), table);
        assert_eq!(table.with(A, Some(A)), table);
    }
}
