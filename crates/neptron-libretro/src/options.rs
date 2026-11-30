//! Core options, as `SET_VARIABLES` (the version 0 API) and the version 1
//! and 2 calls declare them.

use std::ffi::{CStr, CString};

/// The most options that the host keeps for one core.
pub const MAX_OPTIONS: usize = 1024;

/// The most values of one option of a version 1 or 2 declaration
/// (`RETRO_NUM_CORE_OPTION_VALUES_MAX` of libretro.h). The host reads no
/// more.
pub const MAX_OPTION_VALUES: usize = 128;

/// One option of the core, with its current value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreOption {
    key: String,
    description: String,
    info: String,
    values: Vec<CString>,
    /// The label of each value, empty for a value with none.
    labels: Vec<String>,
    default: usize,
    current: usize,
    visible: bool,
    /// The frontend chose the value: a held value applied, or `set`. A new
    /// declaration keeps a chosen value; else the new default applies.
    chosen: bool,
}

/// Why an option value could not be set.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OptionError {
    /// The core declared no option with this key.
    #[error("the core has no option {key}")]
    UnknownKey {
        /// The key given.
        key: String,
    },
    /// The value is not in the list of the option.
    #[error("option {key} has no value {value}")]
    UnknownValue {
        /// The key.
        key: String,
        /// The value given.
        value: String,
    },
}

/// One option of a version 1 or 2 declaration, as the bytes of the core.
/// A null string is empty.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RawOption<'a> {
    pub(crate) key: &'a [u8],
    pub(crate) description: &'a [u8],
    pub(crate) info: &'a [u8],
    /// Each value with its label, at most [`MAX_OPTION_VALUES`].
    pub(crate) values: Vec<(&'a [u8], &'a [u8])>,
    pub(crate) default: &'a [u8],
}

impl CoreOption {
    /// The key, as the core asks for it.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The text that describes the option.
    pub fn description(&self) -> &str {
        &self.description
    }

    /// The help text of the option, empty when the core gives none (the
    /// version 0 API has none).
    pub fn info(&self) -> &str {
        &self.info
    }

    /// The values, in the order of the core.
    pub fn values(&self) -> impl Iterator<Item = &str> {
        self.values.iter().filter_map(|v| v.to_str().ok())
    }

    /// The label of `value`: the core's label, or the value itself when the
    /// core gives none. `None` for a value that is not in the list.
    pub fn label_of(&self, value: &str) -> Option<&str> {
        let i = self.index_of(value)?;
        match self.labels.get(i).map(String::as_str) {
            Some("") | None => self.values.get(i).and_then(|v| v.to_str().ok()),
            Some(label) => Some(label),
        }
    }

    /// The default value of the core.
    pub fn default_value(&self) -> &str {
        self.c_at(self.default).to_str().unwrap_or_default()
    }

    /// The current value.
    pub fn value(&self) -> &str {
        self.current_c().to_str().unwrap_or_default()
    }

    /// False when the core hides the option with
    /// `SET_CORE_OPTIONS_DISPLAY`.
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    fn index_of(&self, value: &str) -> Option<usize> {
        self.values.iter().position(|v| v.to_str() == Ok(value))
    }

    fn current_c(&self) -> &CStr {
        self.c_at(self.current)
    }

    fn c_at(&self, index: usize) -> &CStr {
        self.values.get(index).map_or(c"", CString::as_c_str)
    }

    /// Parses `"Description; default|value2|value3"`.
    fn parse(key: &[u8], declaration: &[u8]) -> Result<Self, &'static str> {
        let key = parse_key(key)?;
        let declaration =
            std::str::from_utf8(declaration).map_err(|_| "the declaration is not UTF-8")?;
        let (description, list) = declaration
            .split_once("; ")
            .ok_or("the declaration has no \"; \"")?;
        let values = list
            .split('|')
            .map(|v| parse_value(v.as_bytes()))
            .collect::<Result<Vec<_>, _>>()?;
        let labels = vec![String::new(); values.len()];
        Ok(Self {
            key,
            description: description.to_owned(),
            info: String::new(),
            values,
            labels,
            default: 0,
            current: 0,
            visible: true,
            chosen: false,
        })
    }

    /// Takes a version 1 or 2 definition. A default that is not in the
    /// list makes the first value the default.
    fn from_raw(raw: &RawOption<'_>) -> Result<Self, &'static str> {
        let key = parse_key(raw.key)?;
        let description =
            std::str::from_utf8(raw.description).map_err(|_| "the description is not UTF-8")?;
        if raw.values.is_empty() {
            return Err("the option has no value");
        }
        let mut values = Vec::with_capacity(raw.values.len());
        let mut labels = Vec::with_capacity(raw.values.len());
        for (value, label) in raw.values.iter().take(MAX_OPTION_VALUES) {
            values.push(parse_value(value)?);
            labels.push(String::from_utf8_lossy(label).into_owned());
        }
        let default = values
            .iter()
            .position(|v| v.as_bytes() == raw.default)
            .unwrap_or(0);
        Ok(Self {
            key,
            description: description.to_owned(),
            info: String::from_utf8_lossy(raw.info).into_owned(),
            values,
            labels,
            default,
            current: default,
            visible: true,
            chosen: false,
        })
    }
}

fn parse_key(key: &[u8]) -> Result<String, &'static str> {
    let key = std::str::from_utf8(key).map_err(|_| "the key is not UTF-8")?;
    if key.is_empty() {
        return Err("the key is empty");
    }
    Ok(key.to_owned())
}

fn parse_value(value: &[u8]) -> Result<CString, &'static str> {
    if value.is_empty() {
        return Err("a value is empty");
    }
    std::str::from_utf8(value).map_err(|_| "a value is not UTF-8")?;
    // A value from a C string holds no NUL.
    CString::new(value).map_err(|_| "a value holds a NUL")
}

/// The declared options, the held values and the update flag of
/// `GET_VARIABLE_UPDATE`.
#[derive(Debug, Default)]
pub(crate) struct OptionStore {
    options: Vec<CoreOption>,
    /// The initial values of the frontend, one per key.
    held: Vec<Held>,
    updated: bool,
}

/// One initial value of the frontend.
#[derive(Debug)]
struct Held {
    key: String,
    value: String,
    /// The value was applied once, or `set` changed the key. The key then
    /// keeps its current value at a later declaration.
    applied: bool,
}

impl OptionStore {
    pub(crate) fn options(&self) -> &[CoreOption] {
        &self.options
    }

    /// Keeps `values` as the held values, in place of the ones before, at
    /// most [`MAX_OPTIONS`] keys; a later pair for the same key wins. Each
    /// declared key that lists its held value gets it at once, as `set`
    /// gives it. Returns true when pairs were cut.
    pub(crate) fn hold(&mut self, values: &[(String, String)]) -> bool {
        let mut held: Vec<Held> = Vec::with_capacity(values.len().min(MAX_OPTIONS));
        let mut cut = false;
        for (key, value) in values {
            if let Some(slot) = held.iter_mut().find(|h| h.key == *key) {
                slot.value.clone_from(value);
            } else if held.len() < MAX_OPTIONS {
                held.push(Held {
                    key: key.clone(),
                    value: value.clone(),
                    applied: false,
                });
            } else {
                cut = true;
            }
        }
        for entry in &mut held {
            if let Some(option) = self.options.iter_mut().find(|o| o.key == entry.key)
                && let Some(index) = option.index_of(&entry.value)
            {
                if option.current != index {
                    option.current = index;
                    self.updated = true;
                }
                option.chosen = true;
                entry.applied = true;
            }
        }
        self.held = held;
        cut
    }

    /// The held values that never applied: a key that the core has not
    /// declared, or a value that the list of its key does not have.
    pub(crate) fn held_report(&self) -> Vec<OptionError> {
        self.held
            .iter()
            .filter(|h| !h.applied)
            .map(|h| match self.find(&h.key) {
                None => OptionError::UnknownKey { key: h.key.clone() },
                Some(_) => OptionError::UnknownValue {
                    key: h.key.clone(),
                    value: h.value.clone(),
                },
            })
            .collect()
    }

    /// Replaces the declared options with a `SET_VARIABLES` list. Returns
    /// the entries that were skipped, with the reason.
    pub(crate) fn declare<'a>(
        &mut self,
        entries: &[(&'a [u8], &'a [u8])],
    ) -> Vec<(&'a [u8], &'static str)> {
        let parsed = entries
            .iter()
            .take(MAX_OPTIONS)
            .map(|&(key, declaration)| CoreOption::parse(key, declaration).map_err(|r| (key, r)));
        let mut skipped = self.install(parsed);
        for &(key, _) in entries.iter().skip(MAX_OPTIONS) {
            skipped.push((key, "the core declares more options than the host keeps"));
        }
        skipped
    }

    /// Replaces the declared options with a version 1 or 2 list, as
    /// [`OptionStore::declare`] does.
    pub(crate) fn declare_raw<'a>(
        &mut self,
        entries: &[RawOption<'a>],
    ) -> Vec<(&'a [u8], &'static str)> {
        let parsed = entries
            .iter()
            .take(MAX_OPTIONS)
            .map(|raw| CoreOption::from_raw(raw).map_err(|r| (raw.key, r)));
        let mut skipped = self.install(parsed);
        for raw in entries.iter().skip(MAX_OPTIONS) {
            skipped.push((
                raw.key,
                "the core declares more options than the host keeps",
            ));
        }
        skipped
    }

    /// Takes the parsed options in place of the declared ones. A held value
    /// that never applied is applied when the new list has it, also for a
    /// key that was declared before; that sets no update flag, because the
    /// core reads its values after it declares them. Any other key that was
    /// declared before keeps its visibility, and its value when the frontend
    /// chose it and the new list still has it; else the new default applies. Returns the entries that failed to parse.
    fn install<'a>(
        &mut self,
        parsed: impl Iterator<Item = Result<CoreOption, (&'a [u8], &'static str)>>,
    ) -> Vec<(&'a [u8], &'static str)> {
        let mut skipped = Vec::new();
        let mut options = Vec::new();
        for result in parsed {
            let mut option = match result {
                Ok(option) => option,
                Err(entry) => {
                    skipped.push(entry);
                    continue;
                }
            };
            let pending = self
                .held
                .iter_mut()
                .filter(|h| !h.applied && h.key == option.key)
                .find_map(|h| option.index_of(&h.value).map(|i| (h, i)));
            let old = self.options.iter().find(|o| o.key == option.key);
            let start = match pending {
                Some((held, index)) => {
                    held.applied = true;
                    Some(index)
                }
                None => old.filter(|old| old.chosen).and_then(|old| {
                    let old_value = old.current_c();
                    option.values.iter().position(|v| v.as_c_str() == old_value)
                }),
            };
            if let Some(i) = start {
                option.current = i;
                option.chosen = true;
            }
            if let Some(old) = old {
                option.visible = old.visible;
            }
            options.push(option);
        }
        self.options = options;
        skipped
    }

    /// `SET_CORE_OPTIONS_DISPLAY`: shows or hides `key`. False for a key
    /// that is not declared.
    pub(crate) fn set_visible(&mut self, key: &[u8], visible: bool) -> bool {
        let Ok(key) = std::str::from_utf8(key) else {
            return false;
        };
        match self.options.iter_mut().find(|o| o.key == key) {
            Some(option) => {
                option.visible = visible;
                true
            }
            None => false,
        }
    }

    /// The current value of `key` for `GET_VARIABLE`. The string lives
    /// until the option changes or the options are declared again.
    pub(crate) fn value(&self, key: &[u8]) -> Option<&CStr> {
        let key = std::str::from_utf8(key).ok()?;
        self.find(key).map(CoreOption::current_c)
    }

    /// Sets `key` to `value`. Returns true when the value changed.
    pub(crate) fn set(&mut self, key: &str, value: &str) -> Result<bool, OptionError> {
        let option = self
            .options
            .iter_mut()
            .find(|o| o.key == key)
            .ok_or_else(|| OptionError::UnknownKey {
                key: key.to_owned(),
            })?;
        let index = option
            .index_of(value)
            .ok_or_else(|| OptionError::UnknownValue {
                key: key.to_owned(),
                value: value.to_owned(),
            })?;
        let changed = option.current != index;
        if changed {
            option.current = index;
            self.updated = true;
        }
        option.chosen = true;
        if let Some(held) = self.held.iter_mut().find(|h| h.key == key) {
            held.applied = true;
        }
        Ok(changed)
    }

    /// True once after any value changed.
    pub(crate) fn take_update(&mut self) -> bool {
        std::mem::take(&mut self.updated)
    }

    fn find(&self, key: &str) -> Option<&CoreOption> {
        self.options.iter().find(|o| o.key == key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> OptionStore {
        let mut s = OptionStore::default();
        let skipped = s.declare(&[
            (b"mode", b"Test mode; alpha|beta|gamma"),
            (b"level", b"Test level; 1|2|3"),
        ]);
        assert!(skipped.is_empty());
        s
    }

    #[test]
    fn declarations_parse_with_the_default_first() {
        let s = store();
        let o = &s.options()[0];
        assert_eq!(o.key(), "mode");
        assert_eq!(o.description(), "Test mode");
        assert_eq!(o.values().collect::<Vec<_>>(), ["alpha", "beta", "gamma"]);
        assert_eq!(o.value(), "alpha");
        assert_eq!(s.value(b"level"), Some(c"1"));
        assert_eq!(s.value(b"nothing"), None);
        assert_eq!(s.value(b"\xFF"), None);
    }

    #[test]
    fn set_checks_key_and_value_and_flags_the_update() {
        let mut s = store();
        assert!(!s.take_update());
        s.set("mode", "gamma").unwrap();
        assert_eq!(s.value(b"mode"), Some(c"gamma"));
        assert!(s.take_update());
        assert!(!s.take_update(), "the flag is read once");
        s.set("mode", "gamma").unwrap();
        assert!(!s.take_update(), "no change, no update");
        assert_eq!(
            s.set("speed", "1"),
            Err(OptionError::UnknownKey {
                key: "speed".to_owned()
            })
        );
        assert_eq!(
            s.set("mode", "delta"),
            Err(OptionError::UnknownValue {
                key: "mode".to_owned(),
                value: "delta".to_owned()
            })
        );
    }

    #[test]
    fn bad_declarations_are_skipped() {
        let mut s = OptionStore::default();
        let skipped = s.declare(&[
            (b"", b"Empty key; a|b"),
            (b"nosep", b"No separator|a|b"),
            (b"empty", b"Empty value; a||b"),
            (b"utf", b"Bad \xFF; a"),
            (b"good", b"Good; on|off"),
        ]);
        let reasons: Vec<_> = skipped.iter().map(|(_, r)| *r).collect();
        assert_eq!(
            reasons,
            [
                "the key is empty",
                "the declaration has no \"; \"",
                "a value is empty",
                "the declaration is not UTF-8"
            ]
        );
        assert_eq!(s.options().len(), 1);
    }

    #[test]
    fn a_new_declaration_keeps_values_that_still_exist() {
        let mut s = store();
        s.set("mode", "beta").unwrap();
        s.set("level", "3").unwrap();
        s.declare(&[(b"mode", b"Mode; beta|alpha"), (b"level", b"Level; 1|2")]);
        assert_eq!(s.value(b"mode"), Some(c"beta"));
        assert_eq!(s.value(b"level"), Some(c"1"), "3 is gone: the default");
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    #[test]
    fn held_values_apply_at_once_to_declared_keys() {
        let mut s = store();
        assert!(!s.hold(&pairs(&[("mode", "gamma"), ("level", "9")])));
        assert_eq!(s.value(b"mode"), Some(c"gamma"));
        assert_eq!(s.value(b"level"), Some(c"1"), "9 is not listed");
        assert!(
            s.take_update(),
            "a change at once is a change as `set` makes"
        );
        assert_eq!(
            s.held_report(),
            [OptionError::UnknownValue {
                key: "level".to_owned(),
                value: "9".to_owned()
            }]
        );
    }

    #[test]
    fn held_values_apply_to_keys_declared_later() {
        let mut s = OptionStore::default();
        s.hold(&pairs(&[
            ("dip", "on"),
            ("mode", "beta"),
            ("mode", "gamma"),
            ("level", "9"),
            ("speed", "2"),
        ]));
        assert!(s.options().is_empty());
        assert_eq!(s.held_report().len(), 4, "nothing is declared yet");
        s.declare(&[
            (b"mode", b"Mode; alpha|beta|gamma"),
            (b"level", b"Level; 1|2|3"),
            (b"dip", b"DIP; off|on"),
        ]);
        assert_eq!(s.value(b"mode"), Some(c"gamma"), "the later pair wins");
        assert_eq!(s.value(b"dip"), Some(c"on"));
        assert_eq!(
            s.value(b"level"),
            Some(c"1"),
            "9 is not listed: the default"
        );
        assert!(!s.take_update(), "a declaration sets no update flag");
        assert_eq!(
            s.held_report(),
            [
                OptionError::UnknownValue {
                    key: "level".to_owned(),
                    value: "9".to_owned()
                },
                OptionError::UnknownKey {
                    key: "speed".to_owned()
                },
            ]
        );
    }

    /// A value from the quick menu is never undone when the core declares
    /// its options again.
    #[test]
    fn a_second_declaration_keeps_the_current_value_over_the_held_one() {
        let mut s = OptionStore::default();
        s.hold(&pairs(&[("mode", "beta")]));
        s.declare(&[(b"mode", b"Mode; alpha|beta|gamma")]);
        assert_eq!(s.value(b"mode"), Some(c"beta"));
        s.set("mode", "alpha").unwrap();
        s.declare(&[
            (b"mode", b"Mode; alpha|beta|gamma"),
            (b"dip", b"DIP; off|on"),
        ]);
        assert_eq!(s.value(b"mode"), Some(c"alpha"));
        assert!(s.held_report().is_empty());
    }

    /// A key declared at open whose list lacks the held value, declared
    /// again at load with a list that has it: the core reads the held
    /// value, and nothing is reported.
    #[test]
    fn a_held_value_applies_when_a_later_declaration_offers_it() {
        let mut s = OptionStore::default();
        s.declare(&[(b"k", b"K; a|b")]);
        s.hold(&pairs(&[("k", "c")]));
        assert_eq!(s.value(b"k"), Some(c"a"));
        assert_eq!(s.held_report().len(), 1);
        s.declare(&[(b"k", b"K; a|b|c")]);
        assert_eq!(s.value(b"k"), Some(c"c"));
        assert!(s.held_report().is_empty());
        assert!(!s.take_update(), "a declaration sets no update flag");
    }

    /// A key set by `set` keeps its value, also when the held value never
    /// applied and a later list offers it.
    #[test]
    fn a_set_value_wins_over_a_held_value_that_never_applied() {
        let mut s = OptionStore::default();
        s.declare(&[(b"k", b"K; a|b")]);
        s.hold(&pairs(&[("k", "c")]));
        s.set("k", "b").unwrap();
        s.declare(&[(b"k", b"K; a|b|c")]);
        assert_eq!(s.value(b"k"), Some(c"b"));
        assert!(s.held_report().is_empty(), "the key was set");
    }

    #[test]
    fn held_values_beyond_the_limit_are_cut() {
        let keys: Vec<(String, String)> = (0..MAX_OPTIONS + 3)
            .map(|i| (format!("k{i}"), "a".to_owned()))
            .collect();
        let mut s = OptionStore::default();
        assert!(s.hold(&keys));
        assert_eq!(s.held_report().len(), MAX_OPTIONS);
        let mut again = keys.clone();
        again.truncate(MAX_OPTIONS);
        again.push(("k0".to_owned(), "b".to_owned()));
        assert!(!s.hold(&again), "a repeated key takes no room");
    }

    #[test]
    fn options_beyond_the_limit_are_skipped() {
        let keys: Vec<String> = (0..MAX_OPTIONS + 2).map(|i| format!("k{i}")).collect();
        let entries: Vec<(&[u8], &[u8])> =
            keys.iter().map(|k| (k.as_bytes(), &b"K; a"[..])).collect();
        let mut s = OptionStore::default();
        assert_eq!(s.declare(&entries).len(), 2);
        assert_eq!(s.options().len(), MAX_OPTIONS);
    }

    fn raw<'a>(key: &'a [u8], values: &[(&'a [u8], &'a [u8])], default: &'a [u8]) -> RawOption<'a> {
        RawOption {
            key,
            description: b"Dithering",
            info: b"The dot pattern of the console.",
            values: values.to_vec(),
            default,
        }
    }

    #[test]
    fn a_version_2_option_keeps_its_labels_its_help_and_its_default() {
        let mut s = OptionStore::default();
        let skipped = s.declare_raw(&[raw(
            b"dither",
            &[
                (b"disabled", b"Off"),
                (b"enabled", b""),
                (b"force", b"Always"),
            ],
            b"enabled",
        )]);
        assert!(skipped.is_empty());
        let o = &s.options()[0];
        assert_eq!(o.description(), "Dithering");
        assert_eq!(o.info(), "The dot pattern of the console.");
        assert_eq!(o.default_value(), "enabled");
        assert_eq!(o.value(), "enabled", "the default is not the first value");
        assert_eq!(o.label_of("disabled"), Some("Off"));
        assert_eq!(o.label_of("enabled"), Some("enabled"), "no label");
        assert_eq!(o.label_of("other"), None);
        assert!(o.is_visible());
    }

    #[test]
    fn a_version_2_default_outside_the_list_is_the_first_value() {
        let mut s = OptionStore::default();
        s.declare_raw(&[raw(b"k", &[(b"a", b""), (b"b", b"")], b"z")]);
        assert_eq!(s.options()[0].default_value(), "a");
        assert_eq!(s.value(b"k"), Some(c"a"));
    }

    #[test]
    fn bad_version_2_definitions_are_skipped() {
        let mut s = OptionStore::default();
        let skipped = s.declare_raw(&[
            raw(b"", &[(b"a", b"")], b"a"),
            raw(b"none", &[], b""),
            raw(b"empty", &[(b"", b"")], b""),
            raw(b"good", &[(b"on", b"On")], b"on"),
        ]);
        let reasons: Vec<_> = skipped.iter().map(|(_, r)| *r).collect();
        assert_eq!(
            reasons,
            [
                "the key is empty",
                "the option has no value",
                "a value is empty"
            ]
        );
        assert_eq!(s.options().len(), 1);
    }

    #[test]
    fn held_values_apply_to_a_version_2_declaration() {
        let mut s = OptionStore::default();
        s.hold(&pairs(&[("k", "b")]));
        s.declare_raw(&[raw(b"k", &[(b"a", b""), (b"b", b"")], b"a")]);
        assert_eq!(s.value(b"k"), Some(c"b"));
        assert!(s.held_report().is_empty());
    }

    #[test]
    fn the_core_hides_an_option_and_a_new_declaration_keeps_it_hidden() {
        let mut s = store();
        assert!(s.set_visible(b"mode", false));
        assert!(!s.set_visible(b"speed", false), "not declared");
        assert!(!s.options()[0].is_visible());
        s.declare(&[(b"mode", b"Mode; alpha|beta"), (b"level", b"Level; 1|2")]);
        assert!(!s.options()[0].is_visible());
        assert!(s.options()[1].is_visible());
    }

    #[test]
    fn a_new_declaration_takes_its_new_default_for_a_value_nobody_chose() {
        let mut s = OptionStore::default();
        s.declare(&[(b"k", b"K; 1|2|3"), (b"c", b"C; a|b")]);
        s.set("c", "a").unwrap();
        s.declare_raw(&[
            raw(b"k", &[(b"1", b""), (b"2", b""), (b"3", b"")], b"2"),
            raw(b"c", &[(b"a", b""), (b"b", b"")], b"b"),
        ]);
        assert_eq!(s.value(b"k"), Some(c"2"), "the new default");
        assert_eq!(s.value(b"c"), Some(c"a"), "the chosen value stays");
    }

    #[test]
    fn set_says_whether_the_value_changed() {
        let mut s = store();
        assert_eq!(s.set("mode", "beta"), Ok(true));
        assert_eq!(s.set("mode", "beta"), Ok(false));
    }
}
