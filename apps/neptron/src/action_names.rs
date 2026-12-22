//! The short names of the actions of a game, for the buttons of a drawing:
//! from the words of the core, and never one name for two actions.

use neptron_input::ControllerKind;
use neptron_types::Control;

use crate::pad_test_view::GameWord;

/// The most characters on a button of a drawing of `kind`: the face buttons
/// of a gamepad are the small ones.
pub fn room(kind: ControllerKind) -> usize {
    match kind {
        ControllerKind::Gamepad => 2,
        ControllerKind::Stick8
        | ControllerKind::Stick6
        | ControllerKind::Pad6
        | ControllerKind::Other => 3,
    }
}

/// The name of each action of `words` in at most `room` characters, by its
/// letter of the game. Two actions with different words have different
/// names. Words that say nothing give an empty name.
pub fn action_names(words: &[GameWord], room: usize) -> Vec<(Control, String)> {
    let mut names: Vec<String> = words.iter().map(|w| short(&w.words, room)).collect();
    for i in shared(words, &names) {
        names[i] = longer(&words[i].words, room);
    }
    let still = shared(words, &names);
    for i in still {
        let first = names[i].chars().take(1).collect::<String>();
        // One digit more than there are names: one of them is free.
        let free = (1..=names.len() + 1)
            .map(|n| match n {
                1..=9 => format!("{first}{n}"),
                _ => n.to_string(),
            })
            .find(|name| !names.contains(name));
        if let Some(name) = free {
            names[i] = name;
        }
    }
    words.iter().map(|w| w.letter).zip(names).collect()
}

/// The places of the names that stand for actions with different words.
fn shared(words: &[GameWord], names: &[String]) -> Vec<usize> {
    let same = |i: usize, j: usize| names[i] == names[j] && words[i].words != words[j].words;
    (0..names.len())
        .filter(|i| !names[*i].is_empty() && (0..names.len()).any(|j| same(*i, j)))
        .collect()
}

/// The words of an action: `A` for `Button A`, `ABC` for `Buttons ABC`,
/// `WP` for `Weak Punch`, `3P` for `3 Punches`.
fn short(words: &str, room: usize) -> String {
    match said(words).as_slice() {
        [one] => one.chars().take(room).collect(),
        many => many
            .iter()
            .filter_map(|w| w.chars().next())
            .flat_map(char::to_uppercase)
            .take(room)
            .collect(),
    }
}

/// [`short`] with more of the last word: `SLe` for `Shoot Left` and `SLo`
/// for `Shoot Low`.
fn longer(words: &str, room: usize) -> String {
    let said = said(words);
    let Some((last, first)) = said.split_last() else {
        return String::new();
    };
    first
        .iter()
        .filter_map(|w| w.chars().next())
        .flat_map(char::to_uppercase)
        .chain(last.chars())
        .take(room)
        .collect()
}

/// The words with no `button`, which every button is.
fn said(words: &str) -> Vec<&str> {
    let all: Vec<&str> = words
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let is_button = |w: &str| {
        ["button", "buttons"]
            .iter()
            .any(|b| w.eq_ignore_ascii_case(b))
    };
    let named: Vec<&str> = all.iter().copied().filter(|w| !is_button(w)).collect();
    if named.is_empty() { all } else { named }
}

#[cfg(test)]
mod tests {
    use neptron_input::LETTERS;

    use super::*;

    fn names(words: &[&str], room: usize) -> Vec<String> {
        let words: Vec<GameWord> = LETTERS
            .iter()
            .zip(words)
            .map(|(letter, words)| GameWord {
                letter: *letter,
                words: (*words).to_owned(),
            })
            .collect();
        action_names(&words, room)
            .into_iter()
            .map(|(_, name)| name)
            .collect()
    }

    #[test]
    fn the_name_of_an_action_fits_a_button() {
        for (words, on_a_stick, on_a_gamepad) in [
            ("Button A", "A", "A"),
            ("A Button", "A", "A"),
            ("Button 1", "1", "1"),
            ("Weak Punch", "WP", "WP"),
            ("Strong kick", "SK", "SK"),
            ("3 Punches", "3P", "3P"),
            ("3x Punch", "3P", "3P"),
            ("Buttons 3+4", "34", "34"),
            ("Buttons ABC", "ABC", "AB"),
            ("Jump", "Jum", "Ju"),
            ("Left Flipper Up", "LFU", "LF"),
            ("Z", "Z", "Z"),
            ("Button", "But", "Bu"),
            ("", "", ""),
            ("---", "", ""),
        ] {
            assert_eq!(names(&[words], 3), [on_a_stick], "{words:?}");
            assert_eq!(names(&[words], 2), [on_a_gamepad], "{words:?}");
        }
    }

    #[test]
    fn two_actions_never_have_one_name() {
        let macros = ["Button A", "Buttons AB", "Buttons ABC", "Buttons BCD"];
        assert_eq!(names(&macros, 3), ["A", "AB", "ABC", "BCD"]);
        assert_eq!(names(&macros, 2), ["A", "A1", "A2", "BC"]);
        let shots = ["Shoot Left", "Shoot Low", "Jump"];
        assert_eq!(names(&shots, 3), ["SLe", "SLo", "Jum"]);
        assert_eq!(names(&shots, 2), ["S1", "S2", "Ju"]);
        // A free digit: `Attack 1` has `A1` already.
        assert_eq!(
            names(&["Attack 1", "Action", "Actor"], 2),
            ["A1", "A2", "A3"]
        );
        // The same action on two buttons keeps its name, and a letter with
        // no words has none.
        assert_eq!(names(&["Fire", "Fire", "", "-"], 3), ["Fir", "Fir", "", ""]);
        let many = [
            "Punch a", "Punch ab", "Punch ac", "Punch ad", "Punch ae", "Punch af", "Punch ag",
            "Punch ah", "Punch ai", "Punch aj", "Punch ak", "Punch al",
        ];
        let mut all = names(&many, 2);
        assert!(all.iter().all(|n| n.chars().count() <= 2), "{all:?}");
        all.sort();
        all.dedup();
        assert_eq!(all.len(), many.len());
    }
}
