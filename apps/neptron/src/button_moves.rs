//! The moves of buttons to a wider settings file that the writer thread did
//! not answer yet, so that a move that failed can go back in memory. Memory
//! and the files then hold the same buttons.

use std::collections::VecDeque;

use neptron_input::{ControlTable, ControlsLevel, LETTERS, LetterOverrides, OverrideLayers};
use neptron_types::Control;

use crate::outbox::MoveResult;

/// The moves in flight, the oldest first.
#[derive(Debug, Default)]
pub struct ButtonMoves {
    next: u32,
    waiting: VecDeque<Waiting>,
}

#[derive(Debug)]
struct Waiting {
    id: u32,
    /// The layout of the controller at the move. The controller can be away
    /// when the answer comes.
    layout: ControlTable,
    before: OverrideLayers,
    after: OverrideLayers,
    /// A later write went to the file of the game.
    game_written: bool,
}

/// What a move that failed leaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Undone {
    /// The buttons for the memory.
    pub layers: OverrideLayers,
    /// The file of the game can hold others, so it needs a write of all of
    /// its buttons.
    pub write_game: bool,
}

impl ButtonMoves {
    /// Takes a move that goes to the writer thread now, and returns its
    /// number for the job.
    pub fn start(
        &mut self,
        layout: ControlTable,
        before: OverrideLayers,
        after: OverrideLayers,
    ) -> u32 {
        self.written(ControlsLevel::Game, &[]);
        self.next = self.next.wrapping_add(1);
        self.waiting.push_back(Waiting {
            id: self.next,
            layout,
            before,
            after,
            game_written: false,
        });
        self.next
    }

    /// Tells that `letters` of `level` go to their file outside of a move.
    /// A move that is older no longer says what the file holds for them.
    pub fn written(&mut self, level: ControlsLevel, letters: &[Control]) {
        for moved in &mut self.waiting {
            if level == ControlsLevel::Game {
                moved.game_written = true;
                continue;
            }
            for letter in letters {
                let after = *moved.after.at(level);
                moved.before.at_mut(level).copy(*letter, &after);
            }
        }
    }

    /// Takes the result of the move `id`. `now` is the memory. `None` when
    /// it holds what the files hold.
    pub fn finish(&mut self, id: u32, result: MoveResult, now: &OverrideLayers) -> Option<Undone> {
        let at = self.waiting.iter().position(|m| m.id == id)?;
        let mut lost = self.waiting.drain(..=at).next_back()?;
        match result {
            MoveResult::Stored => return None,
            MoveResult::OnlyWide => {
                lost.before.all = lost.after.all;
                lost.before.system = lost.after.system;
            }
            MoveResult::Nothing => {
                for level in [ControlsLevel::All, ControlsLevel::System] {
                    self.pass_on(level, lost.before.at(level), lost.after.at(level));
                }
            }
        }
        let layers = now.move_undone(&lost.layout, &lost.before, &lost.after);
        Some(Undone {
            layers,
            write_game: result == MoveResult::Nothing
                || lost.game_written
                || layers.game != lost.before.game,
        })
    }

    /// Gives the next move that writes a lost letter what the file really
    /// holds, for the case that it fails too.
    fn pass_on(&mut self, level: ControlsLevel, before: &LetterOverrides, after: &LetterOverrides) {
        let wrote = |b: &LetterOverrides, a: &LetterOverrides, l| !b.same(l, a);
        for letter in LETTERS.into_iter().filter(|l| wrote(before, after, *l)) {
            let mut later = self.waiting.iter_mut();
            if let Some(next) = later.find(|m| wrote(m.before.at(level), m.after.at(level), letter))
            {
                next.before.at_mut(level).copy(letter, before);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use Control::{A, B, L, L2, R, X};

    use super::*;

    const SYSTEM: ControlsLevel = ControlsLevel::System;

    fn capcom() -> ControlTable {
        ControlTable::one_to_one(&[(L, R), (R, Control::R2), (L2, L), (Control::R2, L2)])
            .expect("one-to-one")
    }

    /// A change of the game that goes to the system.
    fn moved(
        moves: &mut ButtonMoves,
        now: &mut OverrideLayers,
        letter: Control,
        button: Control,
    ) -> u32 {
        now.game = now.change(&capcom(), letter, Some(button));
        let before = *now;
        *now = before.kept_at(&capcom(), SYSTEM, &LETTERS);
        moves.start(capcom(), before, *now)
    }

    #[test]
    fn a_stored_move_changes_nothing() {
        let (mut moves, mut now) = (ButtonMoves::default(), OverrideLayers::default());
        let id = moved(&mut moves, &mut now, L, L);
        assert_eq!(moves.finish(id, MoveResult::Stored, &now), None);
        assert_eq!(moves.finish(id, MoveResult::Nothing, &now), None);
    }

    #[test]
    fn a_game_file_that_keeps_its_buttons_has_them_in_memory() {
        let (mut moves, mut now) = (ButtonMoves::default(), OverrideLayers::default());
        let id = moved(&mut moves, &mut now, L, L);
        assert!(now.game.is_empty());
        let back = moves.finish(id, MoveResult::OnlyWide, &now).expect("back");
        assert_eq!(back.layers.system, now.system);
        assert_eq!(
            back.layers.game, now.system,
            "the file of the game has them"
        );
        assert!(!back.write_game, "the file is right as it is");

        let id = moved(&mut moves, &mut now, A, X);
        moves.written(ControlsLevel::Game, &[A]);
        let back = moves.finish(id, MoveResult::OnlyWide, &now).expect("back");
        assert!(back.write_game, "a later write went to it");
    }

    #[test]
    fn two_lost_moves_of_one_action_go_back_to_the_file() {
        let (mut moves, mut now) = (ButtonMoves::default(), OverrideLayers::default());
        now.system.set(A, Some(B));
        now.system.set_moved(B, Some(A), A);
        let file = now.system;
        let first = moved(&mut moves, &mut now, A, X);
        let second = moved(&mut moves, &mut now, A, L);
        let played = now.resolve(&capcom()).table();
        for id in [first, second] {
            let back = moves.finish(id, MoveResult::Nothing, &now);
            now = back.expect("back").layers;
            assert_eq!(now.resolve(&capcom()).table(), played);
        }
        assert_eq!(now.system, file);
    }

    #[test]
    fn a_lost_move_before_a_stored_one_takes_only_its_own_letters_back() {
        let (mut moves, mut now) = (ButtonMoves::default(), OverrideLayers::default());
        let first = moved(&mut moves, &mut now, L, L);
        let second = moved(&mut moves, &mut now, A, X);
        let back = moves.finish(first, MoveResult::Nothing, &now);
        now = back.expect("back").layers;
        assert_eq!(moves.finish(second, MoveResult::Stored, &now), None);
        assert_eq!(now.system.get(L), None);
        assert_eq!(now.system.get(A), Some(Some(X)));
        assert_eq!(now.game.get(L), Some(Some(L)));
    }

    #[test]
    fn a_reset_after_a_lost_move_stays() {
        let (mut moves, mut now) = (ButtonMoves::default(), OverrideLayers::default());
        // The move takes the buttons of the system away: they say what the
        // layout says.
        now.system.set(L, Some(L));
        now.system.set_moved(L2, Some(R), L);
        let id = moved(&mut moves, &mut now, L, R);
        assert!(now.system.is_empty(), "{now:?}");
        now.system = LetterOverrides::default();
        moves.written(SYSTEM, &LETTERS);
        let back = moves.finish(id, MoveResult::Nothing, &now);
        let back = back.expect("back").layers;
        assert!(back.system.is_empty(), "the reset wrote the file");
        assert_eq!(
            back.resolve(&capcom()).table(),
            now.resolve(&capcom()).table()
        );
    }
}
