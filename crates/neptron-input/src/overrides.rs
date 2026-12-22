//! The buttons that the player chose for the actions of a game, on top of
//! the layout of the controller: three levels of overrides, and the one
//! rule that keeps every result one-to-one.

use neptron_types::Control;

use crate::control_table::{ControlTable, LETTER_COUNT, LETTERS, slot};

/// The level of an override. The narrower level wins, and the order here is
/// from the widest to the narrowest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ControlsLevel {
    /// Every game.
    All,
    /// Every game of one system.
    System,
    /// One game.
    Game,
}

impl ControlsLevel {
    /// Every level, from the widest to the narrowest.
    pub const ORDER: [Self; 3] = [Self::All, Self::System, Self::Game];
}

/// The override of one letter of the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Choice {
    /// The letter of the controller, or no button.
    button: Option<Control>,
    /// For the other half of a swap, the letter whose choice made it.
    moved_by: Option<Control>,
}

/// The overrides of one level: for a letter of the game, the letter of the
/// controller, or no button. A letter that is not there has no override.
///
/// An override is the choice of the player, or it is moved: the action lost
/// its button to the choice of another one, and this is what it got for it.
/// A moved override names that other letter, so the two halves of a swap stay
/// a pair on every layout.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LetterOverrides([Option<Choice>; LETTER_COUNT]);

impl LetterOverrides {
    /// Sets the choice of the player for the letter `game`: `controller`, or
    /// no button. Nothing changes for an axis.
    pub fn set(&mut self, game: Control, controller: Option<Control>) {
        self.put(
            game,
            Choice {
                button: controller,
                moved_by: None,
            },
        );
    }

    /// Sets what the letter `game` got when the choice for the letter `by`
    /// took its button. Nothing changes for an axis, or when the two letters
    /// are the same.
    pub fn set_moved(&mut self, game: Control, controller: Option<Control>, by: Control) {
        if by != game && slot(by).is_some() {
            self.put(
                game,
                Choice {
                    button: controller,
                    moved_by: Some(by),
                },
            );
        }
    }

    fn put(&mut self, game: Control, choice: Choice) {
        if let Some(slot) = slot(game)
            && choice.button.is_none_or(|c| self::slot(c).is_some())
        {
            self.0[slot] = Some(choice);
        }
    }

    fn choice(&self, game: Control) -> Option<Choice> {
        slot(game).and_then(|i| self.0[i])
    }

    /// Removes the override of the letter `game`.
    pub fn remove(&mut self, game: Control) {
        if let Some(slot) = slot(game) {
            self.0[slot] = None;
        }
    }

    /// The override of the letter `game`: `None` with no override,
    /// `Some(None)` for no button.
    pub fn get(&self, game: Control) -> Option<Option<Control>> {
        self.choice(game).map(|c| c.button)
    }

    /// The letter whose choice made the override of the letter `game`.
    /// `None` for a choice of the player, and with no override.
    pub fn moved_by(&self, game: Control) -> Option<Control> {
        self.choice(game)?.moved_by
    }

    /// True when `other` has the same override of the letter `game`, or none
    /// too.
    pub fn same(&self, game: Control, other: &Self) -> bool {
        self.choice(game) == other.choice(game)
    }

    /// Takes the override of the letter `game` from `other`, or none.
    pub fn copy(&mut self, game: Control, other: &Self) {
        if let Some(slot) = slot(game) {
            self.0[slot] = other.0[slot];
        }
    }

    /// True with no override.
    pub fn is_empty(&self) -> bool {
        self.0.iter().all(Option::is_none)
    }

    /// Each letter of the game with an override, in the order of
    /// [`LETTERS`], and its button.
    pub fn iter(&self) -> impl Iterator<Item = (Control, Option<Control>)> + '_ {
        LETTERS
            .into_iter()
            .zip(self.0)
            .filter_map(|(game, choice)| Some((game, choice?.button)))
    }

    /// The overrides whose button an earlier one of the same level has
    /// already, as `(letter of the game, letter of the controller)`. Such
    /// an action has no button.
    pub fn conflicts(&self) -> impl Iterator<Item = (Control, Control)> + '_ {
        self.iter().filter_map(|(game, chosen)| {
            let chosen = chosen?;
            self.loses(game).then_some((game, chosen))
        })
    }

    /// True when one of the two letters moved for the other, or both for the
    /// same choice.
    fn are_tied(&self, one: Control, other: Control) -> bool {
        let (first, second) = (self.moved_by(one), self.moved_by(other));
        self.get(one).is_some()
            && (first == Some(other) || second == Some(one) || (first.is_some() && first == second))
    }

    fn loses(&self, game: Control) -> bool {
        let chosen = self.get(game).flatten();
        chosen.is_some()
            && self
                .iter()
                .take_while(|(earlier, _)| *earlier != game)
                .any(|(_, c)| c == chosen)
    }
}

/// The overrides of the three levels that act on one game.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OverrideLayers {
    /// Of every game.
    pub all: LetterOverrides,
    /// Of the system of the game.
    pub system: LetterOverrides,
    /// Of the game.
    pub game: LetterOverrides,
}

/// The controls of a game on one controller: the table that the session
/// applies, and the level that set each letter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameControls {
    /// One letter of the controller for each letter of the game, always all
    /// of them. A letter with no button keeps its place here, so its button
    /// is free for the letter that needs one.
    seats: [Control; LETTER_COUNT],
    none: [bool; LETTER_COUNT],
    chosen: [bool; LETTER_COUNT],
    levels: [Option<ControlsLevel>; LETTER_COUNT],
}

impl GameControls {
    /// The controls of a controller with the table `layout`, with no
    /// override.
    fn new(layout: &ControlTable) -> Self {
        let sources = LETTERS.map(|game| layout.source(game));
        let mut free = LETTERS.into_iter().filter(|c| !sources.contains(&Some(*c)));
        // As many letters of the controller are free as letters of the game
        // have none, because a table is one-to-one.
        let mut seats = LETTERS;
        for (seat, source) in seats.iter_mut().zip(sources) {
            if let Some(control) = source.or_else(|| free.next()) {
                *seat = control;
            }
        }
        Self {
            seats,
            none: sources.map(|s| s.is_none()),
            chosen: [false; LETTER_COUNT],
            levels: [None; LETTER_COUNT],
        }
    }

    fn apply(&mut self, level: ControlsLevel, overrides: &LetterOverrides) {
        for (game, chosen) in overrides.iter() {
            let Some(at) = slot(game) else { continue };
            self.levels[at] = Some(level);
            self.chosen[at] = overrides.moved_by(game).is_none();
            let Some(chosen) = chosen.filter(|_| !overrides.loses(game)) else {
                self.none[at] = true;
                continue;
            };
            self.none[at] = false;
            let Some(other) = self.seats.iter().position(|c| *c == chosen) else {
                continue;
            };
            if other != at {
                self.seats.swap(at, other);
                self.chosen[other] = false;
                if !self.none[other] {
                    self.levels[other] = Some(level);
                }
            }
        }
    }

    /// The table for the session.
    pub fn table(&self) -> ControlTable {
        let mut sources = self.seats.map(Some);
        for (source, none) in sources.iter_mut().zip(self.none) {
            if none {
                *source = None;
            }
        }
        ControlTable::from_sources(sources)
    }

    /// The level whose override gave the letter `game` its button or took
    /// it away. `None` when the layout gives it.
    pub fn level(&self, game: Control) -> Option<ControlsLevel> {
        slot(game).and_then(|i| self.levels[i])
    }

    /// True when the player chose what the letter `game` has now. False when
    /// the layout gives it, or when the letter got it because a choice took
    /// its button.
    pub fn is_chosen(&self, game: Control) -> bool {
        slot(game).is_some_and(|i| self.chosen[i])
    }
}

impl OverrideLayers {
    /// The overrides of `level`.
    pub fn at(&self, level: ControlsLevel) -> &LetterOverrides {
        match level {
            ControlsLevel::All => &self.all,
            ControlsLevel::System => &self.system,
            ControlsLevel::Game => &self.game,
        }
    }

    /// The overrides of `level`, to change them.
    pub fn at_mut(&mut self, level: ControlsLevel) -> &mut LetterOverrides {
        match level {
            ControlsLevel::All => &mut self.all,
            ControlsLevel::System => &mut self.system,
            ControlsLevel::Game => &mut self.game,
        }
    }

    /// The controls of a controller with the table `layout`. The levels
    /// apply from the widest to the narrowest, each override as a swap: the
    /// action that loses its button takes the button that became free, at
    /// the level of that override.
    pub fn resolve(&self, layout: &ControlTable) -> GameControls {
        self.resolve_where(layout, |_| true)
    }

    fn resolve_where(
        &self,
        layout: &ControlTable,
        applies: impl Fn(ControlsLevel) -> bool,
    ) -> GameControls {
        let mut controls = GameControls::new(layout);
        for level in ControlsLevel::ORDER.into_iter().filter(|l| applies(*l)) {
            controls.apply(level, self.at(level));
        }
        controls
    }

    /// The overrides of the game after the player gives the letter `game`
    /// the button `controller`, or none. The action that had the button
    /// takes the old one ([`ControlTable::with`]). The overrides of the
    /// other actions stay as they are, also when they come from another
    /// layout.
    pub fn change(
        &self,
        layout: &ControlTable,
        game: Control,
        controller: Option<Control>,
    ) -> LetterOverrides {
        let wanted = self.resolve(layout).table().with(game, controller);
        self.reaching(layout, ControlsLevel::Game, &wanted, |l| {
            (l != game).then_some(game)
        })
    }

    /// The overrides of `level` that give `wanted` on top of the wider
    /// levels. Only the letters whose button changes at this level, or would
    /// change with the others, get a new override or lose theirs. `by` names the letter whose choice moves a
    /// letter, for its new override.
    fn reaching(
        &self,
        layout: &ControlTable,
        level: ControlsLevel,
        wanted: &ControlTable,
        by: impl Fn(Control) -> Option<Control>,
    ) -> LetterOverrides {
        let below = self.resolve_where(layout, |l| l < level).table();
        let now = self.resolve_where(layout, |l| l <= level).table();
        let old = self.at(level);
        let choice = |letter| Choice {
            button: wanted.source(letter),
            moved_by: by(letter),
        };
        let mut new = *old;
        for letter in LETTERS {
            let source = wanted.source(letter);
            if source == now.source(letter) {
                continue;
            }
            if source == below.source(letter) {
                new.remove(letter);
            } else {
                new.put(letter, choice(letter));
            }
        }
        // An action with no override of its own can stand on a button that
        // came free by a swap that is gone now, so it needs one. Each pass
        // gives an override to one letter more, so the letters bound it.
        for _ in 0..=LETTER_COUNT {
            let mut layers = *self;
            *layers.at_mut(level) = new;
            let given = layers.resolve_where(layout, |l| l <= level).table();
            if new.conflicts().next().is_some() {
                break;
            }
            if given == *wanted {
                return new;
            }
            let wrong = |l: &Control| given.source(*l) != wanted.source(*l);
            if let Some(letter) = LETTERS.into_iter().find(wrong) {
                new.put(letter, choice(letter));
            }
        }
        // Overrides that share a button, from a file changed by hand.
        let mut new = LetterOverrides::default();
        for letter in LETTERS {
            let source = wanted.source(letter);
            let same = old.choice(letter).filter(|c| c.button == source);
            let chosen = same.is_some_and(|c| c.moved_by.is_none());
            if chosen || source != below.source(letter) {
                new.put(letter, same.unwrap_or_else(|| choice(letter)));
            }
        }
        new
    }

    /// Takes the letter `game` back to what the wider levels give: the
    /// level that set it, and the overrides of that level after the change.
    /// Each action that stands on a button that comes back goes back too,
    /// so no action shares a button or loses the one it had. A choice and
    /// what it moved go together, also on a layout other than the one of the
    /// change. Another action that the player left with no button stays so.
    /// `None` when no override set the letter.
    pub fn without(
        &self,
        layout: &ControlTable,
        game: Control,
    ) -> Option<(ControlsLevel, LetterOverrides)> {
        let start = slot(game)?;
        let level = self.resolve(layout).level(game)?;
        let below = self.resolve_where(layout, |l| l < level);
        let with = self.resolve_where(layout, |l| l <= level);
        let old = self.at(level);
        let mut new = *old;
        // A lost override would take its button again when the winner goes.
        for (lost, _) in old.conflicts() {
            new.remove(lost);
        }
        let silenced = |l| old.get(l) == Some(None) && old.moved_by(l).is_none();
        let mut gone = [false; LETTER_COUNT];
        let mut at = start;
        for _ in 0..LETTER_COUNT {
            if at == start || !silenced(LETTERS[at]) {
                gone[at] = true;
            }
            let Some(next) = below.seats.iter().position(|c| *c == with.seats[at]) else {
                break;
            };
            if next == start {
                break;
            }
            at = next;
        }
        // Each pass that goes on adds a letter, so the loop ends.
        while let Some(at) = (0..LETTER_COUNT).find(|i| {
            let letter = LETTERS[*i];
            let pair = |(g, other): (&bool, Control)| *g && old.are_tied(letter, other);
            !gone[*i] && !silenced(letter) && gone.iter().zip(LETTERS).any(pair)
        }) {
            gone[at] = true;
        }
        for (letter, _) in LETTERS.into_iter().zip(gone).filter(|(_, gone)| *gone) {
            new.remove(letter);
        }
        Some((level, new))
    }

    /// Moves the overrides of the game for `letters` to the wider `level`.
    /// The game keeps its overrides too when its controls would change
    /// without them, as with an override of its system that wins over one
    /// of every game.
    pub fn kept_at(
        &self,
        layout: &ControlTable,
        level: ControlsLevel,
        letters: &[Control],
    ) -> Self {
        if level == ControlsLevel::Game {
            return *self;
        }
        let now = self.resolve(layout).table();
        let moved = || letters.iter().filter(|l| self.game.get(**l).is_some());
        let mut wide = *self;
        *wide.at_mut(level) = self.widened(layout, level, &now, moved);
        let mut alone = wide;
        for letter in moved() {
            alone.game.remove(*letter);
        }
        for layers in [alone, wide] {
            if layers.resolve(layout).table() == now {
                return layers;
            }
        }
        wide.game = wide.game_giving(layout, &now, &self.game);
        wide
    }

    /// The overrides of the wider `level` with those of the game for the
    /// letters `moved` on top.
    fn widened<'a, I: Iterator<Item = &'a Control>>(
        &self,
        layout: &ControlTable,
        level: ControlsLevel,
        now: &ControlTable,
        moved: impl Fn() -> I,
    ) -> LetterOverrides {
        let below = self.resolve_where(layout, |l| l < level).table();
        for explicit in [false, true] {
            let mut new = *self.at(level);
            for letter in moved() {
                let button = now.source(*letter);
                if explicit || button != below.source(*letter) {
                    let moved_by = self.game.moved_by(*letter);
                    new.put(*letter, Choice { button, moved_by });
                } else {
                    new.remove(*letter);
                }
            }
            let mut layers = *self;
            *layers.at_mut(level) = new;
            let table = layers.resolve_where(layout, |l| l <= level).table();
            if new.conflicts().next().is_none()
                && moved().all(|l| table.source(*l) == now.source(*l))
            {
                return new;
            }
        }
        let before = self.resolve_where(layout, |l| l <= level).table();
        let wanted = moved().fold(before, |t, l| t.with(*l, now.source(*l)));
        self.reaching(layout, level, &wanted, |l| {
            moved_for(&self.game, &before, &wanted, l)
        })
    }

    /// The overrides of the game that keep `now` when the wider levels
    /// changed. `old` says which of them moved, and for which choice.
    fn game_giving(
        &self,
        layout: &ControlTable,
        now: &ControlTable,
        old: &LetterOverrides,
    ) -> LetterOverrides {
        let before = self.resolve(layout).table();
        self.reaching(layout, ControlsLevel::Game, now, |l| {
            moved_for(old, &before, now, l)
        })
    }

    /// Takes a move of [`Self::kept_at`] from `before` to `after` back,
    /// because the wider file did not take it. A change that the player made
    /// since stays, and the game at hand never changes.
    pub fn move_undone(&self, layout: &ControlTable, before: &Self, after: &Self) -> Self {
        let now = self.resolve(layout).table();
        let mut back = *self;
        for level in ControlsLevel::ORDER {
            let old = before.at(level).0.iter().zip(after.at(level).0);
            for (choice, (old, moved)) in back.at_mut(level).0.iter_mut().zip(old) {
                if *choice == moved {
                    *choice = *old;
                }
            }
        }
        if back.resolve(layout).table() != now {
            back.game = back.game_giving(layout, &now, &self.game);
        }
        back
    }
}

/// The letter whose choice moved `letter`: what `old` says when it has an
/// override of it, or else the letter that `wanted` gives the button that
/// `letter` had `before`.
fn moved_for(
    old: &LetterOverrides,
    before: &ControlTable,
    wanted: &ControlTable,
    letter: Control,
) -> Option<Control> {
    if old.get(letter).is_some() {
        return old.moved_by(letter);
    }
    let taker = before.source(letter).and_then(|b| wanted.fed_by(b));
    taker.filter(|t| *t != letter)
}

#[cfg(test)]
mod tests {
    use Control::*;

    use super::*;

    fn overrides(list: &[(Control, Option<Control>)]) -> LetterOverrides {
        let mut out = LetterOverrides::default();
        for (game, controller) in list {
            out.set(*game, *controller);
        }
        out
    }

    /// `choices`, and what each of `moved` got for its button and for which
    /// choice.
    fn swapped(
        choices: &[(Control, Option<Control>)],
        moved: &[(Control, Option<Control>, Control)],
    ) -> LetterOverrides {
        let mut out = overrides(choices);
        for (game, controller, by) in moved {
            out.set_moved(*game, *controller, *by);
        }
        out
    }

    /// The letters whose override differs.
    fn differing(one: &LetterOverrides, other: &LetterOverrides) -> Vec<Control> {
        LETTERS
            .into_iter()
            .filter(|l| !one.same(*l, other))
            .collect()
    }

    fn game(list: &[(Control, Option<Control>)]) -> OverrideLayers {
        OverrideLayers {
            game: overrides(list),
            ..Default::default()
        }
    }

    /// The Capcom layout of an 8-button stick.
    fn capcom() -> ControlTable {
        ControlTable::one_to_one(&[(L, R), (R, R2), (L2, L), (R2, L2)]).unwrap()
    }

    fn assert_no_button_shared(table: &ControlTable) {
        for control in LETTERS {
            let fed = LETTERS
                .iter()
                .filter(|g| table.source(**g) == Some(control));
            assert!(fed.count() <= 1, "{control:?} in {table:?}");
        }
    }

    /// Overrides that a hand-edited file can hold, from a fixed sequence.
    fn any_layers(seed: &mut u32) -> OverrideLayers {
        let mut next = |n: usize| {
            *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (*seed >> 16) as usize % n
        };
        let mut layers = OverrideLayers::default();
        for level in ControlsLevel::ORDER {
            for _ in 0..next(5) {
                let from = next(LETTER_COUNT + 2);
                let game = LETTERS[next(LETTER_COUNT)];
                let by = LETTERS[next(LETTER_COUNT)];
                let button = LETTERS.get(from).copied();
                if next(2) == 0 {
                    layers.at_mut(level).set(game, button);
                } else {
                    layers.at_mut(level).set_moved(game, button, by);
                }
            }
        }
        layers
    }

    #[test]
    fn no_override_gives_the_layout() {
        let controls = OverrideLayers::default().resolve(&capcom());
        assert_eq!(controls.table(), capcom());
        assert!(LETTERS.iter().all(|l| controls.level(*l).is_none()));
        assert!(LetterOverrides::default().is_empty());
        let mut axis = LetterOverrides::default();
        axis.set(LeftX, Some(A));
        axis.set(A, Some(LeftX));
        assert!(axis.is_empty(), "an axis is no letter");
    }

    #[test]
    fn the_narrower_level_wins() {
        let mut layers = OverrideLayers {
            all: overrides(&[(A, Some(X)), (X, Some(A))]),
            system: overrides(&[(A, Some(Y)), (Y, Some(X))]),
            game: overrides(&[(A, Some(L3)), (L3, Some(Y))]),
        };
        let at = |layers: &OverrideLayers| {
            let controls = layers.resolve(&ControlTable::SAME);
            (controls.table().source(A), controls.level(A))
        };
        assert_eq!(at(&layers), (Some(L3), Some(ControlsLevel::Game)));
        layers.game = LetterOverrides::default();
        assert_eq!(at(&layers), (Some(Y), Some(ControlsLevel::System)));
        layers.system = LetterOverrides::default();
        assert_eq!(at(&layers), (Some(X), Some(ControlsLevel::All)));
        layers.all = LetterOverrides::default();
        assert_eq!(at(&layers), (Some(A), None));
    }

    #[test]
    fn a_change_stores_both_sides_of_the_swap() {
        let layers = OverrideLayers::default();
        let changed = layers.change(&capcom(), L, Some(L));
        assert_eq!(changed, swapped(&[(L, Some(L))], &[(L2, Some(R), L)]));
        let held = layers.change(&capcom(), L, None);
        assert_eq!(held, overrides(&[(L, None)]));
        // The free button feeds nothing, so a change to it asks nothing.
        let layers = OverrideLayers {
            game: held,
            ..layers
        };
        let taken = layers.change(&capcom(), A, Some(R));
        assert_eq!(taken, overrides(&[(L, None), (A, Some(R))]));
        // An action with no button takes one: the other action has none.
        let swapped = layers.change(&capcom(), L, Some(A));
        assert_eq!(swapped, self::swapped(&[(L, Some(A))], &[(A, None, L)]));
    }

    #[test]
    fn a_change_back_to_the_default_leaves_no_override() {
        let layers = game(&[(L, Some(L)), (L2, Some(R))]);
        assert!(layers.change(&capcom(), L, Some(R)).is_empty());
    }

    #[test]
    fn the_later_of_two_overrides_of_one_button_loses_it() {
        let layers = game(&[(B, Some(X)), (A, Some(X))]);
        assert_eq!(layers.game.conflicts().collect::<Vec<_>>(), [(A, X)]);
        let table = layers.resolve(&ControlTable::SAME).table();
        assert_eq!((table.source(B), table.source(A)), (Some(X), None));
        assert_no_button_shared(&table);
        let two_levels = OverrideLayers {
            system: overrides(&[(B, Some(X))]),
            game: overrides(&[(A, Some(X))]),
            ..Default::default()
        };
        let table = two_levels.resolve(&ControlTable::SAME).table();
        assert_eq!(table.source(A), Some(X), "the narrower level wins");
        assert!(
            table.source(B).is_some(),
            "and the wider one keeps a button"
        );
    }

    #[test]
    fn the_row_that_an_override_moved_shows_its_level() {
        let layers = OverrideLayers {
            all: overrides(&[(L, Some(A))]),
            ..Default::default()
        };
        let controls = layers.resolve(&capcom());
        assert_eq!(controls.table().source(A), Some(R), "the free button");
        assert_eq!(controls.level(A), Some(ControlsLevel::All));
        assert_eq!(controls.level(B), None);
    }

    #[test]
    fn one_row_of_a_swap_takes_the_other_back_too() {
        let layers = game(&[(L, Some(L)), (L2, Some(R)), (A, Some(X)), (X, Some(A))]);
        for row in [L, L2] {
            let (level, left) = layers.without(&capcom(), row).unwrap();
            assert_eq!(level, ControlsLevel::Game);
            assert_eq!(left, overrides(&[(A, Some(X)), (X, Some(A))]), "{row:?}");
        }
        assert_eq!(layers.without(&capcom(), Y), None, "no override set it");
        let layers = OverrideLayers {
            all: overrides(&[(L, Some(A))]),
            ..Default::default()
        };
        let (level, left) = layers.without(&capcom(), A).unwrap();
        assert_eq!(level, ControlsLevel::All);
        assert!(left.is_empty(), "the override that moved the row goes");
    }

    #[test]
    fn a_swap_with_an_action_that_had_no_button_goes_back_whole() {
        let mut layers = OverrideLayers {
            system: overrides(&[(L, None)]),
            ..Default::default()
        };
        layers.game = layers.change(&capcom(), L, Some(A));
        for row in [L, A] {
            let (level, left) = layers.without(&capcom(), row).unwrap();
            assert_eq!(level, ControlsLevel::Game);
            assert!(left.is_empty(), "{row:?}");
        }
    }

    #[test]
    fn a_row_that_goes_back_leaves_another_action_with_no_button_alone() {
        // R feeds L in this layout, and nothing after the hold.
        let mut layers = game(&[(L, None)]);
        layers.game = layers.change(&capcom(), A, Some(R));
        assert_eq!(layers.game, overrides(&[(L, None), (A, Some(R))]));
        let (_, left) = layers.without(&capcom(), A).unwrap();
        assert_eq!(left, overrides(&[(L, None)]));
        let (_, left) = layers.without(&capcom(), L).unwrap();
        assert!(left.is_empty(), "the button of L comes back from A");
        // An action behind the one with no button still goes back.
        let layers = game(&[(L, None), (A, Some(R)), (X, Some(A))]);
        let (_, left) = layers.without(&capcom(), A).unwrap();
        assert_eq!(left, overrides(&[(L, None)]));
    }

    #[test]
    fn a_choice_and_what_it_moved_are_told_apart() {
        let mut layers = OverrideLayers::default();
        let chosen = |layers: &OverrideLayers| {
            let controls = layers.resolve(&ControlTable::SAME);
            LETTERS
                .into_iter()
                .filter(|l| controls.is_chosen(*l))
                .collect::<Vec<_>>()
        };
        layers.game = layers.change(&ControlTable::SAME, L2, Some(L));
        assert_eq!(chosen(&layers), [L2]);
        // The action that moved keeps its button when the choice changes.
        layers.game = layers.change(&ControlTable::SAME, L2, Some(X));
        assert_eq!(layers.game.get(L), Some(Some(L2)));
        assert_eq!(chosen(&layers), [L2]);
        layers.game = layers.change(&ControlTable::SAME, L2, None);
        assert_eq!(layers.game.get(L), Some(Some(L2)));
        assert_eq!(chosen(&layers), [L2]);
        layers.game = layers.change(&ControlTable::SAME, L, Some(R));
        assert_eq!(chosen(&layers), [L, L2]);
        // A move to a wider level keeps the difference.
        let kept = layers.kept_at(&ControlTable::SAME, ControlsLevel::System, &LETTERS);
        assert_eq!(chosen(&kept), [L, L2]);
        // A stored choice alone moves the other action too.
        assert_eq!(chosen(&game(&[(L2, Some(L))])), [L2]);
    }

    #[test]
    fn a_move_that_failed_goes_back_and_a_later_change_stays() {
        let mut seed = 31;
        for _ in 0..3000 {
            let before = any_layers(&mut seed);
            let after = before.kept_at(&capcom(), ControlsLevel::System, &LETTERS);
            assert_eq!(after.move_undone(&capcom(), &before, &after), before);
            let mut later = after;
            let letter = LETTERS[seed as usize % LETTER_COUNT];
            later.game = later.change(&capcom(), letter, Some(Y));
            let back = later.move_undone(&capcom(), &before, &after);
            assert_eq!(back.system, before.system);
            assert_eq!(
                back.resolve(&capcom()).table(),
                later.resolve(&capcom()).table()
            );
        }
    }

    #[test]
    fn every_set_of_overrides_gives_each_button_one_action() {
        let mut seed = 7;
        for layout in [ControlTable::SAME, capcom()] {
            for _ in 0..3000 {
                let layers = any_layers(&mut seed);
                let controls = layers.resolve(&layout);
                let table = controls.table();
                assert_no_button_shared(&table);
                for (letter, from) in layers.game.iter() {
                    let lost = layers.game.loses(letter);
                    let wanted = from.filter(|_| !lost);
                    assert_eq!(table.source(letter), wanted, "{layers:?}");
                }
                // A button does nothing only for an action with none.
                let silent = LETTERS.iter().filter(|l| table.source(**l).is_none());
                let free = LETTERS.iter().filter(|l| table.fed_by(**l).is_none());
                assert_eq!(silent.count(), free.count());
            }
        }
    }

    #[test]
    fn every_change_does_what_the_player_chose_and_can_go_back() {
        let mut seed = 11;
        for _ in 0..3000 {
            let mut layers = any_layers(&mut seed);
            let before = layers.resolve(&capcom()).table();
            let letter = LETTERS[seed as usize % LETTER_COUNT];
            let button = LETTERS.get((seed >> 8) as usize % 20).copied();
            layers.game = layers.change(&capcom(), letter, button);
            let after = layers.resolve(&capcom());
            assert_eq!(after.table(), before.with(letter, button), "{layers:?}");
            assert_eq!(layers.game.conflicts().count(), 0);

            for row in LETTERS {
                let mut layers = layers;
                let Some((level, left)) = layers.without(&capcom(), row) else {
                    assert_eq!(after.level(row), None);
                    continue;
                };
                assert_eq!(after.level(row), Some(level));
                let below = layers.resolve_where(&capcom(), |l| l < level).table();
                *layers.at_mut(level) = left;
                let back = layers.resolve_where(&capcom(), |l| l <= level).table();
                assert_eq!(back.source(row), below.source(row), "{row:?} {layers:?}");
                assert_no_button_shared(&back);
            }
        }
    }

    #[test]
    fn a_kept_change_moves_and_the_game_plays_the_same() {
        let layers = game(&[(L, Some(L)), (L2, Some(R)), (A, Some(X)), (X, Some(A))]);
        for level in [ControlsLevel::System, ControlsLevel::All] {
            let kept = layers.kept_at(&capcom(), level, &[L, L2]);
            assert_eq!(*kept.at(level), overrides(&[(L, Some(L)), (L2, Some(R))]));
            assert_eq!(kept.game, overrides(&[(A, Some(X)), (X, Some(A))]));
        }
        assert_eq!(layers.kept_at(&capcom(), ControlsLevel::Game, &[L]), layers);
        // The system has its own button for L, so the game keeps its own.
        let own = OverrideLayers {
            system: overrides(&[(L, Some(Y)), (Y, Some(R))]),
            ..layers
        };
        let kept = own.kept_at(&capcom(), ControlsLevel::All, &[L, L2]);
        assert_eq!(kept.all, overrides(&[(L, Some(L)), (L2, Some(R))]));
        assert_eq!(kept.game, own.game);
    }

    #[test]
    fn a_kept_change_never_changes_the_game_at_hand() {
        let mut seed = 23;
        for _ in 0..3000 {
            let layers = any_layers(&mut seed);
            let now = layers.resolve(&capcom()).table();
            let letters = [LETTERS[seed as usize % LETTER_COUNT], A, L];
            for level in [ControlsLevel::System, ControlsLevel::All] {
                let kept = layers.kept_at(&capcom(), level, &letters);
                assert_eq!(kept.resolve(&capcom()).table(), now, "{layers:?}");
                assert_eq!(kept.at(level).conflicts().count(), 0);
            }
        }
    }

    /// The swap of the game's L and L2 that a Capcom layout stores.
    fn capcom_swap() -> LetterOverrides {
        swapped(&[(L, Some(L))], &[(L2, Some(R), L)])
    }

    #[test]
    fn a_change_on_another_layout_writes_only_its_own_letters() {
        let layers = OverrideLayers {
            all: capcom_swap(),
            ..Default::default()
        };
        // A game with no layout: R stands on L2 there, with no override.
        let mut other = layers;
        other.game = other.change(&ControlTable::SAME, A, Some(B));
        assert_eq!(other.game, swapped(&[(A, Some(B))], &[(B, Some(A), A)]));
        let kept = other.kept_at(&ControlTable::SAME, ControlsLevel::All, &[A, B]);
        assert_eq!(
            kept.all,
            swapped(
                &[(L, Some(L)), (A, Some(B))],
                &[(L2, Some(R), L), (B, Some(A), A)]
            )
        );
        assert!(kept.game.is_empty());
        // One game with a stick, then with a gamepad.
        let layers = OverrideLayers {
            game: capcom_swap(),
            ..Default::default()
        };
        let mut other = layers;
        other.game = other.change(&ControlTable::SAME, A, Some(B));
        assert_eq!(differing(&layers.game, &other.game), [B, A]);
        let (_, left) = other.without(&ControlTable::SAME, A).unwrap();
        assert_eq!(left, capcom_swap());
    }

    #[test]
    fn each_half_of_a_swap_takes_the_other_back_on_every_layout() {
        let neo_geo = ControlTable::one_to_one(&[(Y, L), (L, Y)]).unwrap();
        for level in ControlsLevel::ORDER {
            let mut layers = OverrideLayers::default();
            *layers.at_mut(level) = capcom_swap();
            for layout in [ControlTable::SAME, neo_geo, capcom()] {
                for row in [L, L2] {
                    let (at, left) = layers.without(&layout, row).unwrap();
                    assert_eq!((at, left), (level, LetterOverrides::default()), "{row:?}");
                }
            }
            // The row that only stands on the button of the pair.
            let (_, left) = layers.without(&ControlTable::SAME, R).unwrap();
            assert!(left.is_empty());
        }
    }

    #[test]
    fn a_moved_override_whose_choice_is_gone_acts_and_goes_back() {
        let layers = OverrideLayers {
            game: swapped(&[], &[(L2, Some(R), L), (X, Some(A), L)]),
            ..Default::default()
        };
        let controls = layers.resolve(&ControlTable::SAME);
        assert_eq!(controls.table().source(L2), Some(R));
        assert!(!controls.is_chosen(L2));
        let (_, left) = layers.without(&ControlTable::SAME, L2).unwrap();
        assert!(left.is_empty(), "what one choice moved goes together");
        let mut own = LetterOverrides::default();
        own.set_moved(L, Some(R), L);
        own.set_moved(L, Some(R), LeftX);
        assert!(own.is_empty(), "a letter does not move for itself");
    }

    #[test]
    fn a_sequence_on_several_layouts_writes_only_what_the_player_changed() {
        let neo_geo = ControlTable::one_to_one(&[(Y, L), (L, Y), (X, B), (B, X)]).unwrap();
        let layouts = [ControlTable::SAME, capcom(), neo_geo];
        let mut seed = 41_u32;
        let mut next = |n: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) as usize % n
        };
        for _ in 0..2000 {
            let mut layers = OverrideLayers::default();
            for _ in 0..8 {
                let layout = layouts[next(layouts.len())];
                let before = layers;
                let table = before.resolve(&layout).table();
                let letter = LETTERS[next(LETTER_COUNT)];
                if next(4) == 0 {
                    let Some((level, left)) = before.without(&layout, letter) else {
                        continue;
                    };
                    *layers.at_mut(level) = left;
                    for gone in differing(before.at(level), &left) {
                        assert_eq!(left.get(gone), None);
                        let tied = |l: &Control| {
                            let silenced = left.get(*l) == Some(None);
                            before.at(level).are_tied(*l, gone) && !silenced
                        };
                        assert!(
                            !LETTERS.iter().any(|l| left.get(*l).is_some() && tied(l)),
                            "half a swap stays: {before:?} {letter:?}"
                        );
                    }
                    continue;
                }
                let button = LETTERS.get(next(LETTER_COUNT + 1)).copied();
                let wanted = table.with(letter, button);
                layers.game = before.change(&layout, letter, button);
                assert_eq!(layers.resolve(&layout).table(), wanted);
                let touched = differing(&before.game, &layers.game);
                let moves = |l: &Control| {
                    let mut less = layers;
                    less.game.remove(*l);
                    table.source(*l) != wanted.source(*l) || less.resolve(&layout).table() != wanted
                };
                assert!(
                    touched.iter().all(moves),
                    "{before:?} {letter:?} {button:?}"
                );
                if next(2) == 0 {
                    let level = [ControlsLevel::System, ControlsLevel::All][next(2)];
                    let kept = layers.kept_at(&layout, level, &touched);
                    assert_eq!(kept.resolve(&layout).table(), wanted);
                    let written = differing(layers.at(level), kept.at(level));
                    let at = |layers: &OverrideLayers| {
                        layers.resolve_where(&layout, |l| l <= level).table()
                    };
                    let (was, is) = (at(&layers), at(&kept));
                    let moves = |l: &Control| {
                        let mut less = kept;
                        less.at_mut(level).remove(*l);
                        was.source(*l) != is.source(*l) || at(&less) != is
                    };
                    assert!(
                        written.iter().all(|l| touched.contains(l) || moves(l)),
                        "{layers:?} {touched:?} {written:?}"
                    );
                    layers = kept;
                }
                for level in ControlsLevel::ORDER {
                    assert_eq!(layers.at(level).conflicts().count(), 0);
                }
            }
        }
    }
}
