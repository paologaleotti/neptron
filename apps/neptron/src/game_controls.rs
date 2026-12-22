//! The actions of a game on the Controls page: their rows with the button
//! that does each one, the resets of the three levels, and the texts of the
//! change of a button. Pure: the shell gives it the words of the game and
//! the resolved controls.

use neptron_input::{ControllerKind, ControlsLevel, GameControls, LETTERS, PlayerMap};
use neptron_types::Control;
use neptron_ui::icons::Icon;
use neptron_ui::snapshot::{
    ActionButton, ActionId, Level as UiLevel, MenuItem, PadDrawing, PartLook, SettingKey,
    SettingValue,
};

use crate::pad_map_view::{map_drawing, now_text, pad_letter};
use crate::pad_test_view::{GameWord, letter_name};
use crate::pages::{ACTION_KEY_BASE, fit_name};

/// The action of the row of the first letter of [`LETTERS`]. The other
/// letters follow.
pub const CHANGE_ACTION_FIRST: u32 = 0x1200;

/// The action of the reset of the first level of [`RESET_LEVELS`]. The
/// others follow.
pub const RESET_CONTROLS_FIRST: u32 = 0x1220;

/// The levels of the resets, in the order of their rows.
pub const RESET_LEVELS: [ControlsLevel; 3] = [
    ControlsLevel::Game,
    ControlsLevel::System,
    ControlsLevel::All,
];

/// The label of the reset of the game.
pub const RESET_GAME_LABEL: &str = "Reset this game";

/// The label of the reset of every game.
pub const RESET_ALL_LABEL: &str = "Reset all games";

/// Why a reset is disabled: its level has no button of the player.
pub const NOTHING_TO_RESET: &str = "Nothing to reset";

/// The place of an action with no button.
pub const NO_BUTTON: &str = "none";

/// The row numbers of the first action and of the first reset.
const ACTION_ROW_FIRST: u32 = 110;
const RESET_ROW_FIRST: u32 = 130;

/// The most characters of the words of an action in the prompt and in the
/// question of a swap.
const WORDS_MAX_CHARS: usize = 30;

/// The most characters of the title of the question: a dialog in portrait
/// cuts a longer one.
const TITLE_MAX_CHARS: usize = 34;

/// The longest name of a system in the row of its reset, in characters. A
/// system with a longer name has its folder in capitals: `NES`.
const SYSTEM_NAME_MAX_CHARS: usize = 16;

/// What a row of an action of a game or of a reset asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlsAction {
    /// Change the button of this letter of the game.
    Change(Control),
    /// Remove the overrides of this level.
    Reset(ControlsLevel),
}

/// The action of a row of the Controls page, or `None` for another action.
pub fn controls_action(id: ActionId) -> Option<ControlsAction> {
    let place = |first: u32| usize::try_from(id.0.checked_sub(first)?).ok();
    let letter = place(CHANGE_ACTION_FIRST).and_then(|i| LETTERS.get(i));
    let level = place(RESET_CONTROLS_FIRST).and_then(|i| RESET_LEVELS.get(i));
    letter
        .map(|l| ControlsAction::Change(*l))
        .or_else(|| level.map(|l| ControlsAction::Reset(*l)))
}

/// The letter of the game of the row `key`, or `None` for another row.
pub fn letter_of_row(key: SettingKey) -> Option<Control> {
    let n = key.0.checked_sub(ACTION_KEY_BASE + ACTION_ROW_FIRST)?;
    LETTERS.get(usize::try_from(n).ok()?).copied()
}

/// The actions of the game in the order of their rows, with their words:
/// the buttons in the order of the core, then Start and Select, then the
/// directions. A game that gives no words has every letter, with its name.
pub fn actions(words: Option<&[GameWord]>) -> Vec<(Control, String)> {
    let named = |letter: Control| match words {
        None => Some(letter_name(letter).to_owned()),
        Some(words) => {
            let said = words.iter().find(|w| w.letter == letter)?.words.trim();
            Some(match said {
                "" => letter_name(letter).to_owned(),
                said => fit_name(said, WORDS_MAX_CHARS),
            })
        }
    };
    let order: Vec<Control> = match words {
        Some(words) => words.iter().map(|w| w.letter).collect(),
        None => BY_NAME.to_vec(),
    };
    let last = |letter: &Control| LAST.contains(letter);
    order
        .iter()
        .copied()
        .filter(|l| !last(l))
        .chain(LAST)
        .filter_map(|letter| Some((letter, named(letter)?)))
        .collect()
}

/// The buttons of a game with no words, in the order of the alphabet.
const BY_NAME: [Control; 10] = {
    use Control::{A, B, L, L2, L3, R, R2, R3, X, Y};
    [A, B, X, Y, L, R, L2, R2, L3, R3]
};

/// The letters after the buttons.
const LAST: [Control; 6] = {
    use Control::{Down, Left, Right, Select, Start, Up};
    [Start, Select, Up, Down, Left, Right]
};

/// The row of each of `actions` on a controller of `kind`.
pub fn action_rows(
    actions: &[(Control, String)],
    controls: &GameControls,
    kind: ControllerKind,
) -> Vec<MenuItem> {
    let row = |(letter, words): &(Control, String)| {
        let n = u32::try_from(LETTERS.iter().position(|l| l == letter)?).ok()?;
        let button = button_of(controls, kind, *letter);
        let level = controls.level(*letter).map_or(UiLevel::Default, ui_level);
        let item = MenuItem::new(
            SettingKey(ACTION_KEY_BASE + ACTION_ROW_FIRST + n),
            words,
            SettingValue::Action(ActionId(CHANGE_ACTION_FIRST + n)),
        );
        Some(item.with_button(button, level))
    };
    actions.iter().filter_map(row).collect()
}

fn ui_level(level: ControlsLevel) -> UiLevel {
    match level {
        ControlsLevel::Game => UiLevel::Game,
        ControlsLevel::System => UiLevel::System,
        ControlsLevel::All => UiLevel::Global,
    }
}

/// The button that does the letter `game`. A letter that the kind does not
/// have is no button, unless the player pressed it for this action: then it
/// is there, whatever the kind says.
fn button_of(controls: &GameControls, kind: ControllerKind, game: Control) -> ActionButton {
    let none = ActionButton {
        letter: String::new(),
        place: NO_BUTTON.to_owned(),
    };
    let Some(button) = controls.table().source(game) else {
        return none;
    };
    let place = place_of(kind, button);
    if !is_on(kind, button) && !controls.is_chosen(game) {
        return none;
    }
    let letter = letter_name(button);
    let place = match place {
        None if LAST.contains(&button) => letter,
        other => other.unwrap_or_default(),
    };
    ActionButton {
        letter: if LAST.contains(&button) { "" } else { letter }.to_owned(),
        place: place.to_owned(),
    }
}

/// The place of `button`, in the words of a row.
fn place_of(kind: ControllerKind, button: Control) -> Option<&'static str> {
    let place = kind.place(button)?.name;
    Some(place.strip_suffix(" press").unwrap_or(place))
}

/// Whether a controller of `kind` is known to have `button`. A controller of
/// the kind `Other` can have each one.
fn is_on(kind: ControllerKind, button: Control) -> bool {
    kind == ControllerKind::Other || kind.place(button).is_some()
}

/// The place of `button`, or its letter on a kind that has no place for it.
fn button_name(kind: ControllerKind, button: Control) -> &'static str {
    place_of(kind, button).unwrap_or_else(|| letter_name(button))
}

/// The three resets. `held` says which of [`RESET_LEVELS`] have something to
/// reset. `system` is the name of the system of the game and
/// `folder` its id.
pub fn reset_rows(held: [bool; 3], system: &str, folder: &str) -> Vec<MenuItem> {
    let short = if system.chars().count() > SYSTEM_NAME_MAX_CHARS {
        folder.to_uppercase()
    } else {
        system.to_owned()
    };
    let text = |level| match level {
        ControlsLevel::Game => (
            RESET_GAME_LABEL.to_owned(),
            "Reset the controls of this game?",
            format!("Your buttons for this game are removed. The {system} controls come back."),
        ),
        ControlsLevel::System => (
            format!("Reset {}", fit_name(&short, SYSTEM_NAME_MAX_CHARS)),
            "Reset the controls of this system?",
            format!("Your buttons for all {system} games are removed. Buttons of one game stay."),
        ),
        ControlsLevel::All => (
            RESET_ALL_LABEL.to_owned(),
            "Reset the controls of all games?",
            "Your buttons for all games are removed. Buttons of one system or one game stay."
                .to_owned(),
        ),
    };
    (0..)
        .zip(RESET_LEVELS.into_iter().zip(held))
        .map(|(n, (level, held))| {
            let (label, question, message) = text(level);
            let row = MenuItem::new(
                SettingKey(ACTION_KEY_BASE + RESET_ROW_FIRST + n),
                label,
                SettingValue::Action(ActionId(RESET_CONTROLS_FIRST + n)),
            )
            .with_icon(Icon::Undo)
            .with_confirm(question, message, "Resetting...")
            .with_go("Reset");
            if held {
                row
            } else {
                row.unavailable(NOTHING_TO_RESET)
            }
        })
        .collect()
}

/// What the change of an action asks for.
pub fn change_prompt(words: &str) -> String {
    format!("Press the button for {words}")
}

/// `Now: R, top row 3`: the button before the change.
pub fn now_line(controls: &GameControls, kind: ControllerKind, game: Control) -> String {
    let ActionButton { letter, place } = button_of(controls, kind, game);
    let text = match (letter.as_str(), place.as_str()) {
        ("", place) => place.to_owned(),
        (letter, "") => letter.to_owned(),
        (letter, place) => format!("{letter}, {place}"),
    };
    now_text(Some(&text))
}

/// The question when `new`, the pressed button, does the action `other`
/// already: its title, and what the swap gives. `old` is the button that
/// `words` had. On a kind that does not have it, `other` gets no button that
/// the player can press, and the text says so.
pub fn swap_text(
    kind: ControllerKind,
    (words, old): (&str, Option<Control>),
    (other, new): (&str, Control),
) -> (String, String) {
    let new = button_name(kind, new);
    let rest = match old.filter(|old| is_on(kind, *old)) {
        Some(old) => format!("{} does {other}", button_name(kind, old)),
        None => format!("{other} has no button"),
    };
    let message = format!("Swap: {new} does {words}, {rest}.");
    let mut title: String = new.chars().take(1).flat_map(char::to_uppercase).collect();
    title.extend(new.chars().skip(1));
    title.push_str(" does ");
    let room = TITLE_MAX_CHARS.saturating_sub(title.chars().count());
    title.push_str(&fit_name(other, room));
    (title, message)
}

/// The drawing of the prompt: every letter of `map` at rest, and `button`,
/// which does the action now, in the accent colour.
pub fn prompt_drawing(
    kind: ControllerKind,
    map: &PlayerMap,
    raw_buttons: u8,
    button: Option<Control>,
) -> PadDrawing {
    let mut drawing = map_drawing(kind, map, raw_buttons);
    let sticks = drawing.sticks.iter_mut().map(|s| &mut s.look);
    for look in drawing.parts.iter_mut().chain(sticks) {
        if *look == PartLook::Done {
            *look = PartLook::Rest;
        }
    }
    if let Some(letter) = button.and_then(pad_letter) {
        drawing.set_part(letter, PartLook::Target);
    }
    drawing
}

#[cfg(test)]
mod tests {
    use neptron_input::{ControlTable, KINDS, LetterOverrides, OverrideLayers};
    use neptron_types::Control::*;
    use neptron_ui::metrics::Form;
    use neptron_ui::snapshot::{MappingId, MappingStage, PadMapping, Snapshot};

    use super::*;

    fn words(list: &[(Control, &str)]) -> Vec<GameWord> {
        list.iter()
            .map(|(letter, words)| GameWord {
                letter: *letter,
                words: (*words).to_owned(),
            })
            .collect()
    }

    fn game(list: &[(Control, Option<Control>)]) -> OverrideLayers {
        let mut layers = OverrideLayers::default();
        for (letter, button) in list {
            layers.game.set(*letter, *button);
        }
        layers
    }

    fn rows(layers: &OverrideLayers, kind: ControllerKind) -> Vec<(String, String, String)> {
        let controls = layers.resolve(&ControlTable::SAME);
        action_rows(&actions(None), &controls, kind)
            .into_iter()
            .map(|row| {
                let button = row.button.expect("a button");
                (row.label, button.letter, button.place)
            })
            .collect()
    }

    #[test]
    fn the_buttons_come_first_then_start_select_and_the_directions() {
        let words = words(&[
            (Up, "Up"),
            (Start, "Start"),
            (Select, "Coin"),
            (Y, "Weak Punch"),
            (B, " Weak Kick "),
            (L3, ""),
        ]);
        let actions = actions(Some(&words));
        let said: Vec<_> = actions.iter().map(|(l, w)| (*l, w.as_str())).collect();
        assert_eq!(
            said,
            [
                (Y, "Weak Punch"),
                (B, "Weak Kick"),
                (L3, "L3"),
                (Start, "Start"),
                (Select, "Coin"),
                (Up, "Up")
            ]
        );
    }

    #[test]
    fn a_game_with_no_words_has_every_letter_with_its_name() {
        let actions = actions(None);
        assert_eq!(actions.len(), LETTERS.len());
        for (letter, words) in actions {
            assert_eq!(words, letter_name(letter));
        }
    }

    #[test]
    fn a_row_has_the_letter_the_place_and_the_level_of_its_button() {
        use ControllerKind::{Gamepad, Other, Stick8};
        let find = |rows: &[(String, String, String)], label: &str| {
            let row = rows.iter().find(|r| r.0 == label).expect("the row");
            (row.1.clone(), row.2.clone())
        };
        let at = |letter: &str, place: &str| (letter.to_owned(), place.to_owned());
        let none = OverrideLayers::default();
        let stick = rows(&none, Stick8);
        assert_eq!(find(&stick, "R"), at("R", "top row 3"));
        assert_eq!(find(&stick, "Start"), at("", "Start"));
        assert_eq!(find(&stick, "Up"), at("", "lever up"));
        assert_eq!(find(&stick, "L3"), at("", NO_BUTTON), "the stick has none");
        assert_eq!(find(&rows(&none, Gamepad), "L3"), at("L3", "left stick"));
        let other = rows(&none, Other);
        assert_eq!(find(&other, "X"), at("X", ""));
        assert_eq!(find(&other, "Up"), at("", "Up"));

        let layers = game(&[(A, Some(L3)), (L3, None)]);
        let stick = rows(&layers, Stick8);
        assert_eq!(find(&stick, "A"), at("L3", ""), "the player pressed it");
        assert_eq!(find(&stick, "L3"), at("", NO_BUTTON));
        let controls = layers.resolve(&ControlTable::SAME);
        let rows = action_rows(&actions(None), &controls, Stick8);
        let level = |label: &str| rows.iter().find(|r| r.label == label).map(|r| r.source);
        assert_eq!(level("A"), Some(UiLevel::Game));
        assert_eq!(level("B"), Some(UiLevel::Default));
    }

    #[test]
    fn each_row_has_its_own_key_and_action() {
        let controls = OverrideLayers::default().resolve(&ControlTable::SAME);
        let mut rows = action_rows(&actions(None), &controls, ControllerKind::Gamepad);
        for row in &rows {
            let SettingValue::Action(id) = row.value else {
                panic!("{row:?}");
            };
            let letter = letter_of_row(row.key).expect("a letter");
            assert_eq!(controls_action(id), Some(ControlsAction::Change(letter)));
            assert_eq!(crate::pad_page::pad_action(id), None);
        }
        rows.extend(reset_rows([false; 3], "Arcade", "arcade"));
        for (i, row) in rows.iter().enumerate() {
            assert!(rows[..i].iter().all(|r| r.key != row.key));
            assert!(row.key.0 < ACTION_KEY_BASE + 0x100, "the next range");
        }
        assert_eq!(letter_of_row(rows[16].key), None);
        for id in [0, CHANGE_ACTION_FIRST + 16, RESET_CONTROLS_FIRST + 3] {
            assert_eq!(controls_action(ActionId(id)), None);
        }
    }

    #[test]
    fn a_reset_is_enabled_for_a_level_with_a_button_of_the_player() {
        let rows = reset_rows([false, true, false], "Nintendo Entertainment System", "nes");
        let labels: Vec<_> = rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(labels, [RESET_GAME_LABEL, "Reset NES", RESET_ALL_LABEL]);
        let reasons: Vec<_> = rows.iter().map(|r| r.unavailable.as_deref()).collect();
        let nothing = Some(NOTHING_TO_RESET);
        assert_eq!(reasons, [nothing, None, nothing]);
        assert_eq!(
            reset_rows([true; 3], "Neo Geo", "neogeo")[1].label,
            "Reset Neo Geo"
        );
        for (n, level) in (0..).zip(RESET_LEVELS) {
            let id = ActionId(RESET_CONTROLS_FIRST + n);
            assert_eq!(controls_action(id), Some(ControlsAction::Reset(level)));
        }
    }

    #[test]
    fn the_question_of_a_swap_says_what_it_gives() {
        let kind = ControllerKind::Stick8;
        let strong = "Strong Punch";
        assert_eq!(
            swap_text(kind, (strong, Some(R)), ("3x Punch", L)),
            (
                "Top row 4 does 3x Punch".to_owned(),
                "Swap: top row 4 does Strong Punch, top row 3 does 3x Punch.".to_owned()
            )
        );
        let (_, message) = swap_text(kind, (strong, None), ("3x Punch", L));
        assert_eq!(
            message,
            "Swap: top row 4 does Strong Punch, 3x Punch has no button."
        );
        let (title, _) = swap_text(ControllerKind::Other, (strong, None), ("Jump", X));
        assert_eq!(title, "X does Jump");
    }

    #[test]
    fn a_swap_never_names_a_button_that_the_controller_does_not_have() {
        use ControllerKind::{Gamepad, Other, Stick6, Stick8};
        // Strong Punch is L, on top row 3 of a 6-button stick, and
        // 3x Punch is L2, which the stick does not have.
        for (kind, taker, taken, place) in
            [(Stick6, L2, L, "Top row 3"), (Stick8, L3, L, "Top row 4")]
        {
            let old = Some(taker);
            let (title, message) = swap_text(kind, ("3x Punch", old), ("Strong Punch", taken));
            assert_eq!(title, format!("{place} does Strong Punch"));
            let place = place.to_lowercase();
            assert_eq!(
                message,
                format!("Swap: {place} does 3x Punch, Strong Punch has no button.")
            );
            let mut layers = OverrideLayers::default();
            layers.game = layers.change(&ControlTable::SAME, taker, Some(taken));
            let controls = layers.resolve(&ControlTable::SAME);
            let none = button_of(&controls, kind, taken);
            assert_eq!((none.letter.as_str(), none.place.as_str()), ("", NO_BUTTON));
            assert_eq!(controls.level(taken), Some(ControlsLevel::Game));
            assert_eq!(now_line(&controls, kind, taken), "Now: none");
            assert_eq!(button_of(&controls, kind, taker).place, place);
        }
        let (_, message) = swap_text(Gamepad, ("3x Punch", Some(L2)), ("Strong Punch", L));
        assert!(
            message.ends_with("L trigger does Strong Punch."),
            "{message}"
        );
        let (_, message) = swap_text(Other, ("3x Punch", Some(L2)), ("Strong Punch", L));
        assert!(message.ends_with("L2 does Strong Punch."), "{message}");
    }

    #[test]
    fn the_line_of_the_button_now_says_the_letter_and_the_place() {
        let line = |layers: OverrideLayers, letter| {
            let controls = layers.resolve(&ControlTable::SAME);
            now_line(&controls, ControllerKind::Stick8, letter)
        };
        assert_eq!(line(game(&[]), R), "Now: R, top row 3");
        assert_eq!(line(game(&[]), Start), "Now: Start");
        assert_eq!(line(game(&[(R, None)]), R), "Now: none");
        assert_eq!(line(game(&[(R, Some(R3))]), R), "Now: R3");
    }

    /// The texts of `stage` on both canvases are whole.
    fn fits(kind: ControllerKind, stage: MappingStage) {
        for form in [Form::Landscape, Form::Portrait] {
            let theme = neptron_ui::Theme::default();
            let mut screens = neptron_ui::screens::Screens::with_form(theme, form);
            let mut frame = neptron_ui::UiFrame::new();
            let mut snap = Snapshot::default();
            let mut view = PadMapping::new(MappingId(1), "USB Encoder", stage.clone(), 1);
            view.drawing = prompt_drawing(kind, &PlayerMap::new(), 32, Some(A));
            snap.pad_mapping = Some(view);
            screens.update(&snap, &[], &mut frame);
            let cut = frame.tree.rows().find(|r| r.clipped);
            assert!(cut.is_none(), "{kind:?} {form:?}: {cut:?} is cut");
        }
    }

    #[test]
    fn the_longest_words_fit_the_prompt_and_the_question_on_every_kind() {
        let long = fit_name(
            "Heavy attack with the left arm of the robot",
            WORDS_MAX_CHARS,
        );
        for kind in KINDS {
            for letter in LETTERS {
                let mut overrides = LetterOverrides::default();
                overrides.set(A, Some(letter));
                let layers = OverrideLayers {
                    game: overrides,
                    ..Default::default()
                };
                let controls = layers.resolve(&ControlTable::SAME);
                fits(
                    kind,
                    MappingStage::Change {
                        prompt: change_prompt(&long),
                        now: now_line(&controls, kind, A),
                    },
                );
                let (title, message) = swap_text(kind, (&long, Some(letter)), (&long, letter));
                assert!(title.chars().count() <= TITLE_MAX_CHARS);
                fits(kind, MappingStage::Shared { title, message });
            }
        }
    }
}
