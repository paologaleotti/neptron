//! The buttons that the player chose for the actions of the games, at each
//! level of the context.

use neptron_input::{LetterOverrides, OverrideLayers, control_key, control_of_key, is_axis};
use neptron_settings::{LETTERS_TABLE, Level};
use neptron_types::Control;

use super::{Config, ConfigIssue};

/// The start of the value of an action that lost its button to a choice of
/// the player for another action. The button that it got comes next, if any,
/// then [`BY`] and the other action: `moved_r_by_l`, `moved_by_l`. So the
/// file says for certain which two entries are one swap.
const MOVED: &str = "moved";

/// What stands before the name of the action whose choice moved this one.
const BY: &str = "_by_";

/// The letters that changed in one settings file, by name. `None` unsets.
pub type LetterChanges = Vec<(&'static str, Option<String>)>;

impl Config {
    /// The overrides of the three levels. A stored name that is no letter
    /// is not in them.
    pub fn overrides(&self) -> OverrideLayers {
        OverrideLayers {
            all: self.overrides_at(Level::Global),
            system: self.overrides_at(Level::System),
            game: self.overrides_at(Level::Game),
        }
    }

    /// The overrides of `level`.
    pub fn overrides_at(&self, level: Level) -> LetterOverrides {
        let mut overrides = LetterOverrides::default();
        for (game, button) in self.layer(level).letters() {
            // `letter_issues` tells about a damaged one.
            let _ = read(&mut overrides, game, button);
        }
        overrides
    }

    /// Whether the file of `level` holds buttons of the player, also when
    /// every one is damaged.
    pub fn holds_letters(&self, level: Level) -> bool {
        self.layer(level).has_letters_table()
    }

    /// Removes the buttons of `level` in memory, also the damaged ones.
    pub fn clear_letters(&mut self, level: Level) {
        self.layer_mut(level).clear_letters();
    }

    /// The stored buttons that do nothing: a name that is no letter, and a
    /// button that an earlier action of the same level has. One line for
    /// the log each.
    pub fn letter_issues(&self) -> Vec<ConfigIssue> {
        let mut issues = Vec::new();
        for level in Level::ORDER {
            for (game, button) in self.layer(level).letters() {
                if read(&mut LetterOverrides::default(), game, button).is_none() {
                    issues.push(format!(
                        "{LETTERS_TABLE}.{game} = \"{button}\" ({level}): not a letter; skipped"
                    ));
                }
            }
            for (game, button) in self.overrides_at(level).conflicts() {
                issues.push(format!(
                    "{LETTERS_TABLE}.{} ({level}): the button {} has an action already; this one gets no button",
                    control_key(game),
                    control_key(button)
                ));
            }
        }
        issues
    }

    /// Every letter of `level` as its settings file must have it, with a
    /// damaged value as it is, so that a write makes the file equal to the
    /// memory.
    pub fn every_letter(&self, level: Level) -> LetterChanges {
        let layer = self.layer(level);
        let stored = |key| layer.letters().find(|(k, _)| *k == key);
        neptron_input::LETTERS
            .map(control_key)
            .map(|key| (key, stored(key).map(|(_, value)| value.to_owned())))
            .to_vec()
    }

    /// Makes `new` the overrides of `level` in memory, and returns what
    /// changed, as the names of a settings file. A stored name that is no
    /// letter stays.
    pub fn set_overrides(&mut self, level: Level, new: &LetterOverrides) -> LetterChanges {
        let old = self.overrides_at(level);
        let mut changes = Vec::new();
        for letter in neptron_input::LETTERS {
            let key = control_key(letter);
            let value = stored(new, letter);
            if value == stored(&old, letter) {
                continue;
            }
            match &value {
                Some(value) => {
                    // The keys of the controls have the form of a name in a
                    // settings file, so the layer takes them.
                    let _ = self.layer_mut(level).set_letter(key, value);
                }
                None => self.layer_mut(level).remove_letter(key),
            }
            changes.push((key, value));
        }
        changes
    }
}

/// The value of `letter` in a settings file, or `None` with no override.
fn stored(overrides: &LetterOverrides, letter: Control) -> Option<String> {
    let button = overrides.get(letter)?.map_or("", control_key);
    let Some(by) = overrides.moved_by(letter).map(control_key) else {
        return Some(button.to_owned());
    };
    let separator = if button.is_empty() { "" } else { "_" };
    Some(format!("{MOVED}{separator}{button}{BY}{by}"))
}

/// Puts a stored entry into `overrides`: the letter `game` of the game and
/// its `value`. `None` when it is damaged; nothing changes then.
fn read(overrides: &mut LetterOverrides, game: &str, value: &str) -> Option<()> {
    let letter = |name| control_of_key(name).filter(|c| !is_axis(*c));
    let game = letter(game)?;
    let Some(moved) = value.strip_prefix(MOVED) else {
        let button = match value {
            "" => None,
            name => Some(letter(name)?),
        };
        overrides.set(game, button);
        return Some(());
    };
    let (button, by) = moved.split_once(BY)?;
    let by = letter(by).filter(|by| *by != game)?;
    let button = match button {
        "" => None,
        name => Some(letter(name.strip_prefix('_')?)?),
    };
    overrides.set_moved(game, button, by);
    Some(())
}

#[cfg(test)]
mod tests {
    use neptron_settings::Storage;
    use neptron_types::Control::{A, L, R, R3, X};

    use super::*;

    fn config() -> Config {
        Config::load(&Storage::new("/nonexistent/config"), None).0
    }

    #[test]
    fn every_letter_has_a_name_that_a_settings_file_takes() {
        let mut config = config();
        for letter in neptron_input::LETTERS {
            for button in [Some(letter), None] {
                for by in neptron_input::LETTERS {
                    let mut new = LetterOverrides::default();
                    if by == letter {
                        new.set(letter, button);
                    } else {
                        new.set_moved(letter, button, by);
                    }
                    config.set_overrides(Level::Game, &new);
                    assert_eq!(config.overrides_at(Level::Game), new, "{letter:?}");
                }
            }
        }
    }

    #[test]
    fn a_change_gives_only_what_changed() {
        let mut config = config();
        let mut new = LetterOverrides::default();
        new.set(L, Some(R));
        new.set(R3, None);
        let changes = config.set_overrides(Level::System, &new);
        let value = |v: &str| Some(v.to_owned());
        assert_eq!(changes, [("l", value("r")), ("r3", value(""))]);
        new.set_moved(L, Some(R), X);
        let changes = config.set_overrides(Level::System, &new);
        assert_eq!(changes, [("l", value("moved_r_by_x"))]);
        new.set_moved(L, None, X);
        let changes = config.set_overrides(Level::System, &new);
        assert_eq!(changes, [("l", value("moved_by_x"))]);
        assert_eq!(config.set_overrides(Level::System, &new), []);
        new.remove(L);
        assert_eq!(config.set_overrides(Level::System, &new), [("l", None)]);
        assert_eq!(config.overrides().system, new);
        assert!(config.overrides().game.is_empty());
    }

    #[test]
    fn a_damaged_entry_is_skipped_with_a_line_for_the_log() {
        let mut config = config();
        let layer = config.layer_mut(Level::Game);
        for (game, button) in [("l", "wheel"), ("left_x", "a"), ("a", "x"), ("b", "x")] {
            layer.set_letter(game, button).expect("a name");
        }
        let overrides = config.overrides_at(Level::Game);
        assert_eq!(overrides.get(L), None);
        assert_eq!(overrides.get(A), Some(Some(X)));
        let issues = config.letter_issues();
        assert_eq!(issues.len(), 3, "{issues:?}");
        assert!(
            issues
                .iter()
                .any(|i| i.contains("controls.letters.l = \"wheel\""))
        );
        assert!(issues.iter().any(|i| i.contains("has an action already")));
    }

    #[test]
    fn a_damaged_moved_entry_is_skipped_and_one_with_no_partner_acts() {
        for value in [
            "moved",
            "moved_",
            "moved_r",
            "moved_wheel",
            "moved_moved_r",
            "moved_by_",
            "moved_r_by_wheel",
            "moved_wheel_by_x",
            "moved__by_x",
            "movedr_by_x",
            "moved_r_by_l",
            "moved_r_by_left_x",
        ] {
            let mut config = config();
            let layer = config.layer_mut(Level::Game);
            layer.set_letter("l", value).expect("a name");
            assert!(config.overrides().game.is_empty(), "{value}");
            assert_eq!(config.letter_issues().len(), 1, "{value}");
            let every = config.every_letter(Level::Game);
            assert!(every.contains(&("l", Some(value.to_owned()))));
            assert_eq!(every.len(), neptron_input::LETTERS.len());
        }
        let mut config = config();
        let layer = config.layer_mut(Level::Game);
        layer.set_letter("l", "moved_r_by_x").expect("a name");
        let game = config.overrides().game;
        assert_eq!((game.get(L), game.moved_by(L)), (Some(Some(R)), Some(X)));
        assert!(config.letter_issues().is_empty());
    }
}
