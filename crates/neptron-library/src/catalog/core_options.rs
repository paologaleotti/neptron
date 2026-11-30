//! The classes of the core options of a core file (`[machine.<class>]` and
//! `[[option]]`), and the value of each key for a launch
//! (`docs/spec/core-options.md`, ADR 0025). Pure code.

use std::collections::BTreeMap;
use std::fmt;

use serde::Deserialize;

use super::{CatalogError, CoreDef, Source, bad_name, check_option_key, check_option_value, empty};

/// The longest label of a shown option, in characters: the label column of
/// a settings row.
pub const OPTION_LABEL_MAX_CHARS: usize = 21;
/// The longest label of a value of a shown option, in characters: the
/// value column of a settings row.
pub const VALUE_LABEL_MAX_CHARS: usize = 14;
/// The longest help text of a shown option or of one of its values, in
/// characters: two lines of the smallest help box.
pub const OPTION_HELP_MAX_CHARS: usize = 88;

/// The kind of machine a run is on, for the defaults of a core file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MachineClass {
    /// A PC.
    Pc,
    /// A Raspberry Pi 3 or Zero 2 W, or an ARM board that is not known.
    Pi3,
    /// A Raspberry Pi 4.
    Pi4,
    /// A Raspberry Pi 5.
    Pi5,
}

/// Every machine class, in the order of the file format.
pub const MACHINE_CLASSES: [MachineClass; 4] = [
    MachineClass::Pc,
    MachineClass::Pi3,
    MachineClass::Pi4,
    MachineClass::Pi5,
];

/// The class of one owned or shown option of a core file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptionSpec {
    /// The key of the core option.
    pub key: String,
    /// What the class says.
    pub class: OptionClass,
}

/// Who sets an option that the core file names in `[[option]]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OptionClass {
    /// NEPTRON sets the value of `[options]` for the key; a user value is
    /// ignored and the player never sees it.
    Owned,
    /// The player sets it on the Game options page.
    Shown(ShownOption),
}

/// An option that the player sets, with the texts of the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownOption {
    /// The label, at most [`OPTION_LABEL_MAX_CHARS`] characters.
    pub label: String,
    /// The help text, at most [`OPTION_HELP_MAX_CHARS`] characters.
    pub help: String,
    /// When a new value reaches the game.
    pub apply: Apply,
    /// The systems of the core whose pages show it. Empty: every system of
    /// the core.
    pub systems: Vec<String>,
    /// The values that the page offers, in menu order. Two or more.
    pub values: Vec<ShownValue>,
}

/// One value of a shown option.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownValue {
    /// The value of the core.
    pub value: String,
    /// The label, at most [`VALUE_LABEL_MAX_CHARS`] characters.
    pub label: String,
    /// The help text, empty for none.
    pub help: String,
}

/// When a new value of a shown option reaches the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Apply {
    /// At once: the core reads it at its next `GET_VARIABLE_UPDATE`.
    Live,
    /// At the next start of the game.
    Restart,
}

/// The defaults of each machine class of a core file, by class.
pub type MachineTables = Vec<(MachineClass, Vec<(String, String)>)>;

/// The user values of one core, at one level, as the settings files hold
/// them: `(key, value)` pairs.
pub type UserValues<'a> = &'a [(String, String)];

/// The level of a user value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserLevel {
    /// The file of the game.
    Game,
    /// The file of the system.
    System,
}

/// A user value that the resolution did not use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IgnoredValue {
    /// The key.
    pub key: String,
    /// The value.
    pub value: String,
    /// Where it was set.
    pub level: UserLevel,
    /// Why it is not used.
    pub reason: IgnoreReason,
}

/// Why a user value is not used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IgnoreReason {
    /// NEPTRON owns the key.
    Owned,
    /// The key is not a shown option of the core on this system.
    NotShown,
    /// The value is not one of the values of the shown option.
    UnknownValue,
}

/// The values of a launch: what the session holds, and the user values
/// that it does not hold.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResolvedOptions {
    /// `(key, value)` pairs, by key.
    pub values: Vec<(String, String)>,
    /// The user values that were left out, game level first.
    pub ignored: Vec<IgnoredValue>,
}

impl MachineClass {
    /// The name in a core file: `pc`, `pi3`, `pi4` or `pi5`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Pc => "pc",
            Self::Pi3 => "pi3",
            Self::Pi4 => "pi4",
            Self::Pi5 => "pi5",
        }
    }

    /// The class of a name of a core file.
    pub fn from_name(name: &str) -> Option<Self> {
        MACHINE_CLASSES.into_iter().find(|c| c.name() == name)
    }
}

impl fmt::Display for IgnoredValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let level = match self.level {
            UserLevel::Game => "game",
            UserLevel::System => "system",
        };
        let why = match self.reason {
            IgnoreReason::Owned => "NEPTRON sets this option",
            IgnoreReason::NotShown => "the option is not on the Game options page",
            IgnoreReason::UnknownValue => "the page does not offer this value",
        };
        write!(
            f,
            "core option {} = {} at the {level} level is ignored: {why}",
            self.key, self.value
        )
    }
}

impl ShownOption {
    /// The value with this core value, if the page offers it.
    pub fn value(&self, value: &str) -> Option<&ShownValue> {
        self.values.iter().find(|v| v.value == value)
    }

    /// True when the page of `system` shows the option.
    pub fn on_system(&self, system: &str) -> bool {
        self.systems.is_empty() || self.systems.iter().any(|s| s == system)
    }
}

impl CoreDef {
    /// The shown options of the core on `system`, in file order, with their
    /// keys.
    pub fn shown_options<'a>(
        &'a self,
        system: &'a str,
    ) -> impl Iterator<Item = (&'a str, &'a ShownOption)> + 'a {
        self.option_specs
            .iter()
            .filter_map(|spec| match &spec.class {
                OptionClass::Shown(shown) => Some((spec.key.as_str(), shown)),
                OptionClass::Owned => None,
            })
            .filter(move |(_, shown)| shown.on_system(system))
    }

    /// True when NEPTRON owns `key`.
    pub fn owns(&self, key: &str) -> bool {
        self.option_specs
            .iter()
            .any(|s| s.key == key && s.class == OptionClass::Owned)
    }

    /// The default of `key` on `machine`: the table of the machine class,
    /// then `[options]`. `None`: the core's own default.
    pub fn default_option(&self, key: &str, machine: MachineClass) -> Option<&str> {
        let machine_value = self
            .machine_options
            .iter()
            .find(|(class, _)| *class == machine)
            .and_then(|(_, values)| values.iter().find(|(k, _)| k == key));
        machine_value
            .or_else(|| self.options.iter().find(|(k, _)| k == key))
            .map(|(_, v)| v.as_str())
    }

    /// The values of a launch of a game of `system` on `machine`, with the
    /// user values of the game and of the system: the owned value, then the
    /// game value, then the system value, then the default of the machine,
    /// then the default of every machine. A key with none of these is not
    /// in the list, so the core keeps its own default.
    pub fn resolve_options(
        &self,
        system: &str,
        machine: MachineClass,
        game: UserValues<'_>,
        system_values: UserValues<'_>,
    ) -> ResolvedOptions {
        let mut values: BTreeMap<&str, &str> = BTreeMap::new();
        for (key, value) in &self.options {
            values.insert(key, value);
        }
        if let Some((_, table)) = self.machine_options.iter().find(|(c, _)| *c == machine) {
            for (key, value) in table {
                values.insert(key, value);
            }
        }
        let mut ignored = Vec::new();
        let mut user: BTreeMap<&str, &str> = BTreeMap::new();
        for (level, list) in [(UserLevel::System, system_values), (UserLevel::Game, game)] {
            for (key, value) in list {
                match self.user_check(system, key, value) {
                    Ok(()) => {
                        user.insert(key, value);
                    }
                    Err(reason) => ignored.push(IgnoredValue {
                        key: key.clone(),
                        value: value.clone(),
                        level,
                        reason,
                    }),
                }
            }
        }
        values.extend(user);
        // The owned value is the value of `[options]`, which the parser
        // checked; the machine tables cannot name an owned key.
        for spec in &self.option_specs {
            if spec.class == OptionClass::Owned
                && let Some((_, value)) = self.options.iter().find(|(k, _)| *k == spec.key)
            {
                values.insert(&spec.key, value);
            }
        }
        ignored.sort_by_key(|i| i.level == UserLevel::System);
        ResolvedOptions {
            values: values
                .into_iter()
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .collect(),
            ignored,
        }
    }

    fn user_check(&self, system: &str, key: &str, value: &str) -> Result<(), IgnoreReason> {
        if self.owns(key) {
            return Err(IgnoreReason::Owned);
        }
        let (_, shown) = self
            .shown_options(system)
            .find(|(k, _)| *k == key)
            .ok_or(IgnoreReason::NotShown)?;
        shown
            .value(value)
            .map(|_| ())
            .ok_or(IgnoreReason::UnknownValue)
    }
}

/// `[[option]]` of a core file.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OptionFile {
    key: String,
    class: String,
    rule: Option<String>,
    label: Option<String>,
    help: Option<String>,
    apply: Option<String>,
    #[serde(default)]
    systems: Vec<String>,
    #[serde(default)]
    values: Vec<ValueFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ValueFile {
    value: String,
    label: String,
    #[serde(default)]
    help: String,
}

/// Checks `[machine.<class>]`: a known class, keys and values of the
/// option form, and no owned key.
pub(super) fn parse_machines(
    source: &Source<'_>,
    tables: BTreeMap<String, BTreeMap<String, String>>,
    specs: &[OptionSpec],
) -> Result<MachineTables, CatalogError> {
    let mut machines = Vec::with_capacity(tables.len());
    for (name, table) in tables {
        let class = MachineClass::from_name(&name)
            .ok_or_else(|| bad_name(source, &name, "machine class (pc, pi3, pi4 or pi5)"))?;
        for (key, value) in &table {
            check_option_key(source, key)?;
            check_option_value(source, value)?;
            if specs
                .iter()
                .any(|s| s.key == *key && s.class == OptionClass::Owned)
            {
                return Err(bad_name(
                    source,
                    key,
                    "machine default (the key is owned, so `[options]` alone sets it)",
                ));
            }
        }
        machines.push((class, table.into_iter().collect()));
    }
    machines.sort_by_key(|(class, _)| *class);
    Ok(machines)
}

/// Checks `[[option]]` against the rest of the file: each key once, an
/// owned key with its value in `[options]`, a shown option with its texts
/// in their limits, its systems among the systems of the core, two values
/// or more, and its default of `[options]` among them.
pub(super) fn parse_specs(
    source: &Source<'_>,
    files: Vec<OptionFile>,
    options: &BTreeMap<String, String>,
    core_systems: &[String],
) -> Result<Vec<OptionSpec>, CatalogError> {
    let mut specs: Vec<OptionSpec> = Vec::with_capacity(files.len());
    for file in files {
        check_option_key(source, &file.key)?;
        if specs.iter().any(|s| s.key == file.key) {
            return Err(bad_name(
                source,
                &file.key,
                "option entry (a key appears once)",
            ));
        }
        let default = options.get(&file.key);
        let class = match file.class.as_str() {
            "owned" => {
                if file.rule.as_deref() != Some("fixed") {
                    return Err(bad_name(
                        source,
                        file.rule.as_deref().unwrap_or(""),
                        "owned option rule (fixed)",
                    ));
                }
                let shown_keys = file.label.is_some()
                    || file.help.is_some()
                    || file.apply.is_some()
                    || !file.systems.is_empty()
                    || !file.values.is_empty();
                if shown_keys {
                    return Err(bad_name(
                        source,
                        &file.key,
                        "owned option (it has no label, help, apply, systems or values)",
                    ));
                }
                if default.is_none() {
                    return Err(bad_name(
                        source,
                        &file.key,
                        "owned option (its value goes in `[options]`)",
                    ));
                }
                OptionClass::Owned
            }
            "shown" => OptionClass::Shown(parse_shown(source, file_shown(&file), core_systems)?),
            other => return Err(bad_name(source, other, "option class (owned or shown)")),
        };
        if let OptionClass::Shown(shown) = &class {
            let listed = default.is_some_and(|d| shown.value(d).is_some());
            if !listed {
                return Err(bad_name(
                    source,
                    &file.key,
                    "shown option (its default in `[options]` is one of its values)",
                ));
            }
        }
        specs.push(OptionSpec {
            key: file.key,
            class,
        });
    }
    Ok(specs)
}

/// The fields of a shown entry, borrowed.
struct ShownFile<'a> {
    key: &'a str,
    rule: Option<&'a str>,
    label: Option<&'a str>,
    help: Option<&'a str>,
    apply: Option<&'a str>,
    systems: &'a [String],
    values: &'a [ValueFile],
}

fn file_shown(file: &OptionFile) -> ShownFile<'_> {
    ShownFile {
        key: &file.key,
        rule: file.rule.as_deref(),
        label: file.label.as_deref(),
        help: file.help.as_deref(),
        apply: file.apply.as_deref(),
        systems: &file.systems,
        values: &file.values,
    }
}

fn parse_shown(
    source: &Source<'_>,
    file: ShownFile<'_>,
    core_systems: &[String],
) -> Result<ShownOption, CatalogError> {
    if file.rule.is_some() {
        return Err(bad_name(source, file.key, "shown option (it has no rule)"));
    }
    let label = file.label.ok_or_else(|| empty(source, "option.label"))?;
    check_text(source, label, OPTION_LABEL_MAX_CHARS, "option label")?;
    let help = file.help.ok_or_else(|| empty(source, "option.help"))?;
    check_text(source, help, OPTION_HELP_MAX_CHARS, "option help")?;
    let apply = match file.apply {
        Some("live") => Apply::Live,
        Some("restart") => Apply::Restart,
        other => {
            return Err(bad_name(
                source,
                other.unwrap_or(""),
                "option apply (live or restart)",
            ));
        }
    };
    for system in file.systems {
        if !core_systems.contains(system) {
            return Err(bad_name(
                source,
                system,
                "option system (a system of the core)",
            ));
        }
    }
    if file.values.len() < 2 {
        return Err(bad_name(
            source,
            file.key,
            "shown option (it offers two values or more)",
        ));
    }
    let mut values: Vec<ShownValue> = Vec::with_capacity(file.values.len());
    for v in file.values {
        check_option_value(source, &v.value)?;
        if values.iter().any(|seen| seen.value == v.value) {
            return Err(bad_name(source, &v.value, "option value (each value once)"));
        }
        check_text(
            source,
            &v.label,
            VALUE_LABEL_MAX_CHARS,
            "option value label",
        )?;
        if !v.help.is_empty() {
            check_text(source, &v.help, OPTION_HELP_MAX_CHARS, "option value help")?;
        }
        values.push(ShownValue {
            value: v.value.clone(),
            label: v.label.clone(),
            help: v.help.clone(),
        });
    }
    Ok(ShownOption {
        label: label.to_owned(),
        help: help.to_owned(),
        apply,
        systems: file.systems.to_vec(),
        values,
    })
}

/// A text of the menus: printable ASCII, not empty, at most `max` characters.
fn check_text(
    source: &Source<'_>,
    text: &str,
    max: usize,
    what: &'static str,
) -> Result<(), CatalogError> {
    let ok = !text.is_empty()
        && text.len() <= max
        && text.chars().all(|c| c.is_ascii_graphic() || c == ' ');
    if ok {
        Ok(())
    } else {
        Err(bad_name(source, text, what))
    }
}

#[cfg(test)]
mod tests;
