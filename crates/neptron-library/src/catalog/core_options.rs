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
    /// NEPTRON sets it at each launch from a fact of the launch; a user
    /// value is ignored and the player never sees it.
    Rule(OptionRule),
}

/// An owned option whose value a fact of the launch picks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OptionRule {
    /// The signal of the cable of the display (`cable_signal`).
    Cable {
        /// The value for a VGA signal.
        vga: String,
        /// The value for an interlaced signal.
        interlaced: String,
    },
    /// The region of the file name of the game.
    Region {
        /// The value for a game with the region `pal`.
        pal: String,
        /// The value for every other game.
        other: String,
    },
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
    /// The core declares the key only for some games (`some_games = true`),
    /// so a game that the core does not declare it for is no fault.
    pub some_games: bool,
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
    /// The value is one of the values of the shown option, but the files
    /// of the player do not offer it ([`Offers`]).
    NotOffered,
}

/// The values of shown options that the files of the player offer, by
/// system and key: for example the BIOS kinds whose file is in the
/// player's `neogeo.zip`. A key with no limit offers every value of the
/// core file. The backend finds the files; this type only holds the
/// answer, so the pages and the launch decide in pure code.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Offers {
    limits: Vec<OfferLimit>,
}

/// The values that one shown option offers on one system.
#[derive(Debug, Clone, PartialEq, Eq)]
struct OfferLimit {
    system: String,
    key: String,
    values: Vec<String>,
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
            IgnoreReason::NotOffered => {
                "the files of the player do not offer this value, so the default runs"
            }
        };
        write!(
            f,
            "core option {} = {} at the {level} level is ignored: {why}",
            self.key, self.value
        )
    }
}

impl Offers {
    /// Offers only `values` for `key` on `system`, in place of an earlier
    /// limit of the same key and system.
    pub fn limit(&mut self, system: &str, key: &str, values: Vec<String>) {
        self.limits
            .retain(|l| !(l.system == system && l.key == key));
        self.limits.push(OfferLimit {
            system: system.to_owned(),
            key: key.to_owned(),
            values,
        });
    }

    /// True when the files offer `value` of `key` on `system`: the key has
    /// no limit there, or its limit lists the value.
    pub fn allows(&self, system: &str, key: &str, value: &str) -> bool {
        self.limits
            .iter()
            .find(|l| l.system == system && l.key == key)
            .is_none_or(|l| l.values.iter().any(|v| v == value))
    }
}

impl OptionClass {
    /// True for a fixed owned option and for a rule option.
    pub fn is_owned(&self) -> bool {
        matches!(self, Self::Owned | Self::Rule(_))
    }
}

impl OptionRule {
    /// Every value that the rule can pick.
    pub fn values(&self) -> [&str; 2] {
        match self {
            Self::Cable { vga, interlaced } => [vga, interlaced],
            Self::Region { pal, other } => [pal, other],
        }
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

    /// The values of the option `key` that the page of `system` lists, in
    /// menu order: the values of the core file that `offers` allows.
    pub fn offered<'a>(
        &'a self,
        system: &'a str,
        key: &'a str,
        offers: &'a Offers,
    ) -> impl Iterator<Item = &'a ShownValue> + 'a {
        self.values
            .iter()
            .filter(move |v| offers.allows(system, key, &v.value))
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
                OptionClass::Owned | OptionClass::Rule(_) => None,
            })
            .filter(move |(_, shown)| shown.on_system(system))
    }

    /// True when NEPTRON owns `key`, with a fixed value or with a rule.
    pub fn owns(&self, key: &str) -> bool {
        self.option_specs
            .iter()
            .any(|s| s.key == key && s.class.is_owned())
    }

    /// The rule options of the core, in file order, with their keys.
    /// [`CoreDef::resolve_options`] gives them no value: the launch picks
    /// it.
    pub fn option_rules(&self) -> impl Iterator<Item = (&str, &OptionRule)> {
        self.option_specs
            .iter()
            .filter_map(|spec| match &spec.class {
                OptionClass::Rule(rule) => Some((spec.key.as_str(), rule)),
                OptionClass::Owned | OptionClass::Shown(_) => None,
            })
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
    /// in the list, so the core keeps its own default. A user value that
    /// `offers` does not allow is ignored, so the default runs.
    pub fn resolve_options(
        &self,
        system: &str,
        machine: MachineClass,
        game: UserValues<'_>,
        system_values: UserValues<'_>,
        offers: &Offers,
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
                match self.user_check(system, key, value, offers) {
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

    fn user_check(
        &self,
        system: &str,
        key: &str,
        value: &str,
        offers: &Offers,
    ) -> Result<(), IgnoreReason> {
        if self.owns(key) {
            return Err(IgnoreReason::Owned);
        }
        let (_, shown) = self
            .shown_options(system)
            .find(|(k, _)| *k == key)
            .ok_or(IgnoreReason::NotShown)?;
        shown.value(value).ok_or(IgnoreReason::UnknownValue)?;
        if offers.allows(system, key, value) {
            Ok(())
        } else {
            Err(IgnoreReason::NotOffered)
        }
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
    values: ValuesFile,
    #[serde(default)]
    some_games: bool,
}

/// `values` of an `[[option]]` entry: a list for a shown option, a table
/// for a rule option.
#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum ValuesFile {
    List(Vec<ValueFile>),
    Table(BTreeMap<String, String>),
}

impl Default for ValuesFile {
    fn default() -> Self {
        Self::List(Vec::new())
    }
}

impl ValuesFile {
    fn is_empty(&self) -> bool {
        match self {
            Self::List(list) => list.is_empty(),
            Self::Table(table) => table.is_empty(),
        }
    }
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
            if specs.iter().any(|s| s.key == *key && s.class.is_owned()) {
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
            "owned" => parse_owned(source, &file, default.is_some())?,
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

/// An owned entry: the rule `fixed` with its value in `[options]`, or a
/// rule of the launch with its `values` table and no value in `[options]`.
fn parse_owned(
    source: &Source<'_>,
    file: &OptionFile,
    has_default: bool,
) -> Result<OptionClass, CatalogError> {
    let shown_keys = file.label.is_some()
        || file.help.is_some()
        || file.apply.is_some()
        || !file.systems.is_empty()
        || file.some_games;
    if shown_keys {
        return Err(bad_name(
            source,
            &file.key,
            "owned option (it has no label, help, apply, systems or some_games)",
        ));
    }
    let rule = file.rule.as_deref().unwrap_or("");
    if rule == "fixed" {
        if !file.values.is_empty() {
            return Err(bad_name(
                source,
                &file.key,
                "fixed option (it has no values)",
            ));
        }
        if !has_default {
            return Err(bad_name(
                source,
                &file.key,
                "owned option (its value goes in `[options]`)",
            ));
        }
        return Ok(OptionClass::Owned);
    }
    let names: [&str; 2] = match rule {
        "cable" => ["vga", "interlaced"],
        "region" => ["pal", "other"],
        _ => {
            return Err(bad_name(
                source,
                rule,
                "owned option rule (fixed, cable or region)",
            ));
        }
    };
    if has_default {
        return Err(bad_name(
            source,
            &file.key,
            "rule option (the rule sets it, so it has no value in `[options]`)",
        ));
    }
    let ValuesFile::Table(table) = &file.values else {
        return Err(bad_name(
            source,
            &file.key,
            "rule option (its values are a table)",
        ));
    };
    if let Some(extra) = table.keys().find(|k| !names.contains(&k.as_str())) {
        return Err(bad_name(source, extra, "rule value name"));
    }
    let pick = |name: &str| -> Result<String, CatalogError> {
        let value = table.get(name).ok_or_else(|| {
            bad_name(
                source,
                &file.key,
                "rule option (its values table names every case of the rule)",
            )
        })?;
        check_option_value(source, value)?;
        Ok(value.clone())
    };
    Ok(OptionClass::Rule(if rule == "cable" {
        OptionRule::Cable {
            vga: pick(names[0])?,
            interlaced: pick(names[1])?,
        }
    } else {
        OptionRule::Region {
            pal: pick(names[0])?,
            other: pick(names[1])?,
        }
    }))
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
    some_games: bool,
}

fn file_shown(file: &OptionFile) -> ShownFile<'_> {
    ShownFile {
        key: &file.key,
        rule: file.rule.as_deref(),
        label: file.label.as_deref(),
        help: file.help.as_deref(),
        apply: file.apply.as_deref(),
        systems: &file.systems,
        values: match &file.values {
            ValuesFile::List(list) => list,
            ValuesFile::Table(_) => &[],
        },
        some_games: file.some_games,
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
        some_games: file.some_games,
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
