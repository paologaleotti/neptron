//! The notices that the frontend shows only once: the ids of those shown
//! already, in `state/config/notices.toml`. Also the text of the notice of
//! a horizontal game on a turned screen, which shows at each start. The
//! same list, in the RAM run folder, holds the causes of the notices of
//! the display that a run of this boot showed (`Paths::display_notices`).
//!
//! Neither file is user data: a deleted or damaged file shows the notices
//! again and loses nothing, so a bad file reads as an empty list and never
//! stops the boot. Both are written with the write rule of user data
//! (temp file, fsync, rename): `notices.toml` by the writer thread, the
//! list of the display by the boot of a run, before its first frame.

use serde::{Deserialize, Serialize};

/// The notice of a vertical game that shows interlaced, with every pixel
/// exact, on a 15 kHz CRT or a TV.
pub const VERTICAL_INTERLACED: &str = "vertical_interlaced";

/// The text of [`VERTICAL_INTERLACED`].
pub const VERTICAL_INTERLACED_TEXT: &str = "This is a vertical game on a horizontal screen. It shows interlaced, with every pixel exact. Picture style Fit, in Settings > Display or in Picture in the quick menu, shows the whole picture as large as the screen allows, with no flicker. Settings > Display > Orientation turns the menus and the games for a screen on its side.";

/// The notice of a horizontal game across a turned screen that shows
/// interlaced, with every pixel exact, on a 15 kHz CRT or a TV.
pub const HORIZONTAL_INTERLACED: &str = "horizontal_interlaced";

/// The text of [`HORIZONTAL_INTERLACED`].
pub const HORIZONTAL_INTERLACED_TEXT: &str = "This is a horizontal game on a turned screen. It shows interlaced, with every pixel exact. Picture style Fit, in Settings > Display or in Picture in the quick menu, shows the whole picture as large as the screen allows, with no flicker.";

/// The text that the picture notice adds once at each start of a
/// horizontal game that stands across a turned screen
/// (`Turns::horizontal_on_turned_screen`). It is no one-time notice.
pub const HORIZONTAL_ON_TURNED_SCREEN_TEXT: &str =
    "This game is horizontal. It shows small on a turned screen.";

/// The notice of a machine that had the old fixed name `neptron` and got
/// its own name at its first boot of an image with the name rule
/// (`docs/spec/machine-name.md`).
pub const MACHINE_NAME_NEW: &str = "machine_name_new";

/// The text of [`MACHINE_NAME_NEW`] for the new name `name`.
pub fn machine_name_new_text(name: &str) -> String {
    format!(
        "This machine has a new name on the network: {name}. Settings > Network > Name gives back the old name neptron."
    )
}

/// The longest part of a refused name that the notice shows, in
/// characters.
pub const REFUSED_SHOWN_MAX_CHARS: usize = 20;

/// The text of the notice of a custom name in the settings file that is
/// not valid: `value` as the file has it, at most
/// [`REFUSED_SHOWN_MAX_CHARS`] characters with `...` after a longer one and
/// `?` for a control character, and `name`, the name in use.
pub fn machine_name_refused_text(value: &str, name: &str) -> String {
    let mut shown: String = value
        .chars()
        .take(REFUSED_SHOWN_MAX_CHARS)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect();
    if value.chars().count() > REFUSED_SHOWN_MAX_CHARS {
        shown.push_str("...");
    }
    format!(
        "The name \"{shown}\" in the settings file is not valid, so the network uses {name}. A name has 1 to 14 characters: a to z, 0 to 9 and -, not - first or last."
    )
}

/// The text of the notice of a collision: another machine on the network
/// has the name `name`.
pub fn machine_name_conflict_text(name: &str) -> String {
    format!(
        "Another machine on the network has the name {name}. Pick another name in Settings > Network > Name."
    )
}

/// The version of the file format. The format only grows.
const FORMAT: u32 = 1;

/// The ids of the one-time notices shown already.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShownNotices {
    ids: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct File {
    format: u32,
    #[serde(default)]
    shown: Vec<String>,
}

impl ShownNotices {
    /// The list in the text of a notices file. A text that does not parse,
    /// or a later format, gives the empty list and the reason.
    pub fn parse(text: &str) -> (Self, Option<String>) {
        Self::parse_as(text, "the notices file", "the one-time notices show again")
    }

    /// [`parse`](Self::parse) for the file `file`, whose reason ends in
    /// `then`.
    fn parse_as(text: &str, file: &str, then: &str) -> (Self, Option<String>) {
        match toml::from_str::<File>(text) {
            Ok(file_read) if file_read.format == FORMAT => (
                Self {
                    ids: file_read.shown,
                },
                None,
            ),
            Ok(file_read) => (
                Self::default(),
                Some(format!(
                    "{file} has format {}, not {FORMAT}; {then}",
                    file_read.format
                )),
            ),
            Err(e) => (
                Self::default(),
                Some(format!("{file} does not parse ({e}); {then}")),
            ),
        }
    }

    /// The list of the file at `path`, as [`load`](Self::load) gives it,
    /// with a reason that names `path` and ends in `then`.
    pub fn load_as(path: &std::path::Path, then: &str) -> (Self, Option<String>) {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse_as(&text, &path.display().to_string(), then),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Self::default(), None),
            Err(e) => (
                Self::default(),
                Some(format!("cannot read {}: {e}; {then}", path.display())),
            ),
        }
    }

    /// The list of the file at `path`: empty when the file is missing, and
    /// empty with the reason when it cannot be read or parsed.
    pub fn load(path: &std::path::Path) -> (Self, Option<String>) {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Self::default(), None),
            Err(e) => (
                Self::default(),
                Some(format!("cannot read {}: {e}", path.display())),
            ),
        }
    }

    /// True when the notice `id` was shown.
    pub fn contains(&self, id: &str) -> bool {
        self.ids.iter().any(|i| i == id)
    }

    /// Records `id` as shown. False when it was there already.
    pub fn insert(&mut self, id: &str) -> bool {
        if self.contains(id) {
            return false;
        }
        self.ids.push(id.to_owned());
        true
    }

    /// The items of `items` whose key, by `key`, this list does not hold
    /// yet, in their order. Each such key is recorded, so an item of the
    /// same key comes back only once.
    pub fn first_times<T>(&mut self, items: Vec<T>, key: impl Fn(&T) -> &str) -> Vec<T> {
        items
            .into_iter()
            .filter(|item| self.insert(key(item)))
            .collect()
    }

    /// The text of the file.
    pub fn to_text(&self) -> String {
        let file = File {
            format: FORMAT,
            shown: self.ids.clone(),
        };
        // A struct of a number and a list of strings always serializes.
        toml::to_string(&file).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_notices_say_the_name_and_cut_a_long_bad_value() {
        assert_eq!(
            machine_name_new_text("neptron-7f3a"),
            "This machine has a new name on the network: neptron-7f3a. Settings > Network > Name gives back the old name neptron."
        );
        assert_eq!(
            machine_name_conflict_text("neptron-den"),
            "Another machine on the network has the name neptron-den. Pick another name in Settings > Network > Name."
        );
        let short = machine_name_refused_text("Living Room", "neptron-7f3a");
        assert!(
            short.starts_with("The name \"Living Room\" in the settings file is not valid, so the network uses neptron-7f3a. A name has 1 to 14"),
            "{short}"
        );
        let long = machine_name_refused_text("abcdefghijklmnopqrstuvwxyz", "neptron-7f3a");
        assert!(
            long.starts_with("The name \"abcdefghijklmnopqrst...\" in"),
            "{long}"
        );
        let control = machine_name_refused_text("a\nb", "neptron-7f3a");
        assert!(control.starts_with("The name \"a?b\" in"), "{control}");
    }

    #[test]
    fn a_list_goes_through_its_text() {
        let mut shown = ShownNotices::default();
        assert!(!shown.contains(VERTICAL_INTERLACED));
        assert!(shown.insert(VERTICAL_INTERLACED));
        assert!(!shown.insert(VERTICAL_INTERLACED), "once");
        let text = shown.to_text();
        assert!(text.starts_with("format = 1\n"), "{text}");
        assert_eq!(ShownNotices::parse(&text), (shown, None));
    }

    #[test]
    fn a_bad_list_of_the_display_names_its_file() {
        let dir =
            std::env::temp_dir().join(format!("neptron-notices-display-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("the folder");
        let path = dir.join("display-notices.toml");
        std::fs::write(&path, "format = 2\n").expect("the file");
        let (shown, issue) = ShownNotices::load_as(&path, "they show again");
        assert_eq!(shown, ShownNotices::default());
        assert_eq!(
            issue,
            Some(format!(
                "{} has format 2, not 1; they show again",
                path.display()
            ))
        );
        std::fs::write(&path, "shown = 3").expect("the file");
        let (_, issue) = ShownNotices::load_as(&path, "they show again");
        let issue = issue.expect("an issue");
        assert!(
            issue.starts_with(&format!("{} does not parse (", path.display())),
            "{issue}"
        );
        // The folder is a temp folder of this test; a leftover is harmless.
        let _ = std::fs::remove_dir_all(&dir);
        let missing = dir.join("gone.toml");
        assert_eq!(
            ShownNotices::load_as(&missing, "x"),
            (ShownNotices::default(), None)
        );
    }

    #[test]
    fn first_times_gives_each_key_once() {
        let mut shown = ShownNotices::default();
        assert!(shown.insert("a"));
        let items = vec![("a", 1), ("b", 2), ("b", 3), ("c", 4)];
        assert_eq!(shown.first_times(items, |i| i.0), [("b", 2), ("c", 4)]);
        assert!(shown.first_times(vec![("c", 5)], |i| i.0).is_empty());
        assert!(shown.contains("b") && shown.contains("c"));
    }

    #[test]
    fn an_unknown_id_is_kept() {
        let (shown, issue) = ShownNotices::parse("format = 1\nshown = [\"later\"]\n");
        assert_eq!(issue, None);
        assert!(shown.contains("later"));
        assert!(shown.to_text().contains("later"));
    }

    #[test]
    fn a_bad_file_shows_the_notices_again() {
        for text in ["", "format = 2\nshown = []\n", "shown = 3", "\u{0}"] {
            let (shown, issue) = ShownNotices::parse(text);
            assert_eq!(shown, ShownNotices::default(), "{text:?}");
            assert!(issue.is_some(), "{text:?}");
        }
        let (shown, issue) = ShownNotices::parse("format = 1\n");
        assert_eq!((shown, issue), (ShownNotices::default(), None));
    }

    #[test]
    fn a_missing_file_is_an_empty_list_with_no_issue() {
        let path = std::env::temp_dir().join(format!(
            "neptron-notices-missing-{}.toml",
            std::process::id()
        ));
        assert_eq!(ShownNotices::load(&path), (ShownNotices::default(), None));
    }
}
