//! The maps of the player and the kinds of his controllers in
//! `config/input/pads.toml`: read at the start of a run, and written whole
//! by the writer thread when the player keeps or resets a map, or a kind
//! is set.
//!
//! The format is append-only. A write starts from the file as the run
//! read it and changes only the one `[[pad]]` or `[[controller]]` table of
//! the identity, so a table or a key of a newer build survives. An entry
//! with a key `system` or `game` is a map for one system or one game: this
//! build skips it and keeps it.
//!
//! A file of a newer version is not used: this build cannot know what its
//! bindings mean. A write then starts a new file, and the writer keeps the
//! newer file as `pads.toml.bak` first ([`PadMapsFile::backs_up`]). So the
//! player can still map and reset a pad, and the newer file is not lost.

use neptron_input::{Binding, CONTROL_KEYS, ControllerKind, DeviceIdentity, PlayerMap, PlayerMaps};
use toml::{Table, Value};

/// The version of the layout of the file that this build writes.
pub const PAD_MAPS_VERSION: i64 = 1;

/// The key of the version.
const VERSION_KEY: &str = "version";

/// The key of the array of the maps.
const PAD_KEY: &str = "pad";

/// The key of the array of the controllers and their kinds.
const CONTROLLER_KEY: &str = "controller";

/// The key of the kind in a controller entry.
const KIND_KEY: &str = "kind";

/// The key in a controller entry that says that the player answered the
/// notice of a new controller. An entry can have it and no kind.
const ASKED_KEY: &str = "asked";

/// The key of the identity in every entry.
const IDENTITY_KEY: &str = "identity";

/// The keys that make an entry a map for one system or one game.
const SCOPE_KEYS: [&str; 2] = ["system", "game"];

/// The maps of the player and the file they came from.
#[derive(Debug, Clone)]
pub struct PadMapsFile {
    maps: PlayerMaps,
    kinds: Vec<(DeviceIdentity, ControllerKind)>,
    /// The models whose notice of a new controller the player answered.
    asked: Vec<DeviceIdentity>,
    /// The file as read, or an empty table for a newer file; `None` when
    /// it cannot be written: it did not parse, or this build cannot keep
    /// all of it.
    table: Option<Table>,
    /// Why the file cannot be written, for the player.
    locked: Option<String>,
    /// Why the file is not used: a newer build wrote it. A write replaces
    /// it, and keeps it as the backup first.
    newer: Option<String>,
    /// Makes the text of the file. A test gives one that fails.
    render: Render,
}

/// What makes the text of the file from its table.
type Render = fn(&Table) -> Result<String, String>;

impl Default for PadMapsFile {
    fn default() -> Self {
        Self {
            maps: PlayerMaps::new(),
            kinds: Vec::new(),
            asked: Vec::new(),
            table: None,
            locked: None,
            newer: None,
            render: render_toml,
        }
    }
}

/// Why a map cannot be stored.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PadMapsError {
    /// The file of the maps is damaged, and a write could lose it.
    #[error("{0}")]
    Locked(String),
    /// The text of the file cannot be made. The file is not written.
    #[error("the file of the controller layouts cannot be made: {0}")]
    Render(String),
}

impl PadMapsFile {
    /// Reads `text`, the content of the file, or `None` for no file.
    /// Returns the maps and the problems, one line each. A file that does
    /// not parse gives no map and cannot be written. A file that cannot
    /// be written, or of a newer version, gives no map.
    pub fn parse(text: Option<&str>) -> (Self, Vec<String>) {
        let mut issues = Vec::new();
        let Some(text) = text else {
            return (
                Self {
                    table: Some(Table::new()),
                    ..Self::default()
                },
                issues,
            );
        };
        let table: Table = match toml::from_str(text) {
            Ok(table) => table,
            Err(e) => {
                let reason = format!("the file of the controller layouts cannot be read: {e}");
                issues.push(reason.clone());
                return (
                    Self {
                        locked: Some(reason),
                        ..Self::default()
                    },
                    issues,
                );
            }
        };
        let version = match table.get(VERSION_KEY) {
            None => Some(1),
            Some(Value::Integer(v)) => Some(*v),
            Some(_) => None,
        };
        let bad_key = [PAD_KEY, CONTROLLER_KEY]
            .into_iter()
            .find(|key| !table.get(*key).is_none_or(Value::is_array));
        let locked = match (bad_key, version) {
            // A write would replace the key, so a value that this build
            // does not read could be lost: the file stays as it is.
            (Some(key), _) => Some(format!(
                "the key {key} of the file of the controller layouts is not a list"
            )),
            (None, Some(_)) => None,
            (None, None) => {
                Some("the version of the file of the controller layouts is not a number".to_owned())
            }
        };
        issues.extend(locked.clone());
        if locked.is_some() {
            return (
                Self {
                    locked,
                    ..Self::default()
                },
                issues,
            );
        }
        if let Some(v) = version.filter(|v| *v > PAD_MAPS_VERSION) {
            let reason = format!(
                "the file of the controller layouts has version {v}, newer than {PAD_MAPS_VERSION}"
            );
            issues.push(reason.clone());
            return (
                Self {
                    table: Some(Table::new()),
                    newer: Some(reason),
                    ..Self::default()
                },
                issues,
            );
        }
        let mut maps = PlayerMaps::new();
        let entries = table.get(PAD_KEY).and_then(Value::as_array);
        for (n, entry) in entries.into_iter().flatten().enumerate() {
            let Some(entry) = entry.as_table() else {
                issues.push(format!("controller layout {}: not a table", n + 1));
                continue;
            };
            if SCOPE_KEYS.iter().any(|k| entry.contains_key(*k)) {
                continue;
            }
            match read_entry(entry, n + 1, &mut issues) {
                Some((identity, map)) => maps.insert(identity, map),
                None => continue,
            }
        }
        let mut kinds = Vec::new();
        let mut asked = Vec::new();
        let entries = table.get(CONTROLLER_KEY).and_then(Value::as_array);
        for (entry, n) in entries.into_iter().flatten().zip(1..) {
            match read_controller(entry) {
                Ok(controller) => {
                    if let Some(kind) = controller.kind {
                        set_kind(&mut kinds, controller.identity, kind);
                    }
                    if controller.asked {
                        asked.push(controller.identity);
                    }
                }
                Err(reason) => issues.push(format!("controller {n}: {reason}")),
            }
        }
        (
            Self {
                maps,
                kinds,
                asked,
                table: Some(table),
                ..Self::default()
            },
            issues,
        )
    }

    /// The maps of the player.
    pub fn maps(&self) -> &PlayerMaps {
        &self.maps
    }

    /// The kind that the file has for the controller model `identity`.
    pub fn kind(&self, identity: DeviceIdentity) -> Option<ControllerKind> {
        self.kinds
            .iter()
            .find(|(id, _)| *id == identity)
            .map(|(_, kind)| *kind)
    }

    /// True when the player answered the notice of a new controller for
    /// the model `identity`, or set its kind or its buttons.
    pub fn asked(&self, identity: DeviceIdentity) -> bool {
        self.asked.contains(&identity)
            || self.kind(identity).is_some()
            || self.maps.get(identity).is_some()
    }

    /// Why the file cannot be written, or `None` when it can.
    pub fn locked(&self) -> Option<&str> {
        self.locked.as_deref()
    }

    /// Why the file is not used because a newer build wrote it, or
    /// `None`.
    pub fn newer(&self) -> Option<&str> {
        self.newer.as_deref()
    }

    /// True when a write must keep the file on disk as the backup first:
    /// the run read a newer file, and a write replaces it.
    pub fn backs_up(&self) -> bool {
        self.newer.is_some()
    }

    /// The maps that the source does not give their pad: each has a menu
    /// gap ([`PlayerMap::menu_gaps`]), so the pad could not drive the
    /// menus. A hand edit or a damaged binding can leave one. The map stays
    /// in the file.
    pub fn unusable(&self) -> usize {
        self.maps
            .iter()
            .filter(|(_, map)| map.menu_gaps().next().is_some())
            .count()
    }

    /// Reads the file at `path`. A missing file is no map. A file that
    /// cannot be read gives no map and cannot be written.
    pub fn load(path: &std::path::Path) -> (Self, Vec<String>) {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(Some(&text)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::parse(None),
            Err(e) => {
                let reason = format!("cannot read {}: {e}", path.display());
                (
                    Self {
                        locked: Some(reason.clone()),
                        ..Self::default()
                    },
                    vec![reason],
                )
            }
        }
    }

    /// Sets the map of `identity` and returns the text of the new file.
    ///
    /// # Errors
    ///
    /// [`PadMapsError::Locked`] when the file cannot be written, and
    /// [`PadMapsError::Render`] when its text cannot be made. Nothing
    /// changes then.
    pub fn store(
        &mut self,
        identity: DeviceIdentity,
        name: &str,
        map: &PlayerMap,
    ) -> Result<String, PadMapsError> {
        let mut table = self.writable()?.clone();
        let mut entries = take_entries(&mut table, PAD_KEY);
        // The parse keeps the last entry of an identity in memory, so the
        // write replaces that one.
        let at = entries.iter().rposition(|e| is_entry_of(e, identity));
        let mut entry = at
            .and_then(|i| entries.get(i))
            .and_then(Value::as_table)
            .cloned()
            .unwrap_or_default();
        for (_, key) in CONTROL_KEYS {
            entry.remove(key);
        }
        entry.insert(IDENTITY_KEY.to_owned(), Value::String(hex(identity)));
        entry.insert("name".to_owned(), Value::String(name.to_owned()));
        for (control, binding) in map.bindings() {
            entry.insert(
                neptron_input::control_key(control).to_owned(),
                Value::String(binding.to_string()),
            );
        }
        match at.and_then(|i| entries.get_mut(i)) {
            Some(slot) => *slot = Value::Table(entry),
            None => entries.push(Value::Table(entry)),
        }
        // A hand edit can leave another entry of the identity; the one
        // just written is the map now.
        let kept = at.unwrap_or(entries.len().saturating_sub(1));
        let mut index = 0;
        entries.retain(|e| {
            let keep = index == kept || !is_entry_of(e, identity);
            index += 1;
            keep
        });
        put_entries(&mut table, entries);
        let text = self.commit(table)?;
        self.maps.insert(identity, *map);
        Ok(text)
    }

    /// Sets the kind of `identity` and returns the text of the new file.
    /// The map of the controller does not change.
    ///
    /// # Errors
    ///
    /// [`PadMapsError::Locked`] when the file cannot be written, and
    /// [`PadMapsError::Render`] when its text cannot be made. Nothing
    /// changes then.
    pub fn store_kind(
        &mut self,
        identity: DeviceIdentity,
        name: &str,
        kind: ControllerKind,
    ) -> Result<String, PadMapsError> {
        let value = Value::String(kind.key().to_owned());
        let text = self.store_controller(identity, name, (KIND_KEY, value))?;
        set_kind(&mut self.kinds, identity, kind);
        Ok(text)
    }

    /// Keeps that the player answered the notice of a new controller for
    /// the model `identity`, and returns the text of the new file. It is
    /// no choice of a kind.
    ///
    /// # Errors
    ///
    /// [`PadMapsError::Locked`] when the file cannot be written, and
    /// [`PadMapsError::Render`] when its text cannot be made. Nothing
    /// changes then.
    pub fn store_asked(
        &mut self,
        identity: DeviceIdentity,
        name: &str,
    ) -> Result<String, PadMapsError> {
        let text = self.store_controller(identity, name, (ASKED_KEY, Value::Boolean(true)))?;
        self.asked.push(identity);
        Ok(text)
    }

    /// Sets one key of the controller entry of `identity`.
    fn store_controller(
        &mut self,
        identity: DeviceIdentity,
        name: &str,
        (key, value): (&str, Value),
    ) -> Result<String, PadMapsError> {
        let mut table = self.writable()?.clone();
        let mut entries = take_entries(&mut table, CONTROLLER_KEY);
        // The parse keeps the last entry of an identity in memory.
        let mut entry = entries
            .iter()
            .rev()
            .filter_map(Value::as_table)
            .find(|e| identity_of(e) == Some(identity))
            .cloned()
            .unwrap_or_default();
        entries.retain(|e| e.as_table().and_then(identity_of) != Some(identity));
        entry.insert(IDENTITY_KEY.to_owned(), Value::String(hex(identity)));
        entry.insert("name".to_owned(), Value::String(name.to_owned()));
        entry.insert(key.to_owned(), value);
        entries.push(Value::Table(entry));
        table.insert(CONTROLLER_KEY.to_owned(), Value::Array(entries));
        self.commit(table)
    }

    /// Removes the map of `identity` and returns the text of the new
    /// file.
    ///
    /// # Errors
    ///
    /// [`PadMapsError::Locked`] when the file cannot be written, and
    /// [`PadMapsError::Render`] when its text cannot be made. Nothing
    /// changes then.
    pub fn remove(&mut self, identity: DeviceIdentity) -> Result<String, PadMapsError> {
        let mut table = self.writable()?.clone();
        let mut entries = take_entries(&mut table, PAD_KEY);
        entries.retain(|e| !is_entry_of(e, identity));
        put_entries(&mut table, entries);
        let text = self.commit(table)?;
        self.maps.remove(identity);
        Ok(text)
    }

    fn writable(&self) -> Result<&Table, PadMapsError> {
        let locked = self.locked.clone();
        self.table.as_ref().ok_or_else(|| {
            PadMapsError::Locked(locked.unwrap_or_else(|| {
                "the file of the controller layouts cannot be written".to_owned()
            }))
        })
    }

    /// Makes the text of `table` and, when it can, keeps `table` as the
    /// file. A text that cannot be made changes nothing, so no write ever
    /// replaces the file with an empty one.
    fn commit(&mut self, mut table: Table) -> Result<String, PadMapsError> {
        table.insert(VERSION_KEY.to_owned(), Value::Integer(PAD_MAPS_VERSION));
        let text = (self.render)(&table).map_err(PadMapsError::Render)?;
        self.table = Some(table);
        Ok(text)
    }
}

/// The TOML text of `table`.
fn render_toml(table: &Table) -> Result<String, String> {
    toml::to_string(table).map_err(|e| e.to_string())
}

/// Takes the array `key` out of `table`: empty when it is missing. A file
/// whose key is no array is never written (see [`PadMapsFile::parse`]).
fn take_entries(table: &mut Table, key: &str) -> Vec<Value> {
    match table.remove(key) {
        Some(Value::Array(entries)) => entries,
        _ => Vec::new(),
    }
}

fn put_entries(table: &mut Table, entries: Vec<Value>) {
    table.insert(PAD_KEY.to_owned(), Value::Array(entries));
}

/// True for the entry of all games of `identity`.
fn is_entry_of(entry: &Value, identity: DeviceIdentity) -> bool {
    let Some(entry) = entry.as_table() else {
        return false;
    };
    !SCOPE_KEYS.iter().any(|k| entry.contains_key(*k)) && identity_of(entry) == Some(identity)
}

fn identity_of(entry: &Table) -> Option<DeviceIdentity> {
    entry
        .get(IDENTITY_KEY)
        .and_then(Value::as_str)
        .and_then(parse_identity)
}

fn set_kind(
    kinds: &mut Vec<(DeviceIdentity, ControllerKind)>,
    identity: DeviceIdentity,
    kind: ControllerKind,
) {
    match kinds.iter_mut().find(|(id, _)| *id == identity) {
        Some(slot) => slot.1 = kind,
        None => kinds.push((identity, kind)),
    }
}

/// A controller entry.
struct Controller {
    identity: DeviceIdentity,
    kind: Option<ControllerKind>,
    asked: bool,
}

/// Reads a controller entry, or gives why it is not used.
fn read_controller(entry: &Value) -> Result<Controller, String> {
    let entry = entry.as_table().ok_or("not a table")?;
    let identity = identity_of(entry).ok_or("no identity of 16 hex digits")?;
    let asked = entry.get(ASKED_KEY).and_then(Value::as_bool) == Some(true);
    let key = entry.get(KIND_KEY).and_then(Value::as_str);
    let kind = key.and_then(ControllerKind::from_key);
    if kind.is_none() && !(asked && key.is_none()) {
        return Err(format!("no kind that is known: {}", key.unwrap_or("none")));
    }
    Ok(Controller {
        identity,
        kind,
        asked,
    })
}

/// An identity from its 16 hex digits, in either case.
fn parse_identity(text: &str) -> Option<DeviceIdentity> {
    if text.len() != 16 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u64::from_str_radix(text, 16).ok().map(DeviceIdentity)
}

/// The identity and the map of one entry. A damaged binding loses only
/// itself, and so does the later one of two bindings with one input; an
/// entry with no valid identity is skipped.
fn read_entry(
    entry: &Table,
    n: usize,
    issues: &mut Vec<String>,
) -> Option<(DeviceIdentity, PlayerMap)> {
    let Some(identity) = identity_of(entry) else {
        issues.push(format!(
            "controller layout {n}: no identity of 16 hex digits"
        ));
        return None;
    };
    let mut map = PlayerMap::new();
    for (control, key) in CONTROL_KEYS {
        let Some(value) = entry.get(key) else {
            continue;
        };
        let result = value
            .as_str()
            .ok_or_else(|| "not a text".to_owned())
            .and_then(|text| Binding::parse(text).map_err(|e| e.to_string()))
            .and_then(|binding| map.set(control, Some(binding)).map_err(|e| e.to_string()));
        if let Err(reason) = result {
            issues.push(format!("controller layout {n}, {key}: {reason}"));
        }
    }
    Some((identity, map))
}

/// An identity as 16 hex digits: TOML has no unsigned 64-bit integer.
fn hex(identity: DeviceIdentity) -> String {
    format!("{:016x}", identity.0)
}

#[cfg(test)]
mod tests {
    use neptron_input::HatDirection;
    use neptron_types::Control;

    use super::*;

    fn sample() -> PlayerMap {
        let mut map = PlayerMap::new();
        let hat = Binding::Hat {
            index: 0,
            direction: HatDirection::Up,
        };
        map.set(Control::Up, Some(hat)).unwrap();
        map.set(Control::A, Some(Binding::Button(2))).unwrap();
        let trigger = Binding::HalfAxis {
            index: 4,
            positive: true,
            full: true,
        };
        map.set(Control::L2, Some(trigger)).unwrap();
        let stick = Binding::Stick {
            index: 1,
            inverted: true,
        };
        map.set(Control::LeftY, Some(stick)).unwrap();
        map
    }

    const ID: DeviceIdentity = DeviceIdentity(0x8f3a_2b1c_0d4e_5f60);

    #[test]
    fn a_stored_map_reads_back_from_its_file() {
        let (mut file, issues) = PadMapsFile::parse(None);
        assert!(issues.is_empty());
        let text = file.store(ID, "USB Joystick", &sample()).unwrap();
        assert!(text.contains("version = 1"), "{text}");
        assert!(text.contains("identity = \"8f3a2b1c0d4e5f60\""), "{text}");
        assert!(text.contains("l2 = \"a4+full\""), "{text}");
        assert!(text.contains("left_y = \"-a1\""), "{text}");
        let (again, issues) = PadMapsFile::parse(Some(&text));
        assert!(issues.is_empty(), "{issues:?}");
        assert_eq!(again.maps().get(ID), Some(&sample()));
        assert_eq!(again.maps(), file.maps());
    }

    #[test]
    fn a_store_replaces_only_its_entry_and_keeps_what_it_does_not_know() {
        let text = r#"
version = 1
future = "kept"

[[pad]]
identity = "8f3a2b1c0d4e5f60"
name = "Old"
a = "b9"
turbo = "b5"

[[pad]]
identity = "8f3a2b1c0d4e5f60"
system = "snes"
a = "b1"

[[pad]]
identity = "0000000000000001"
b = "b0"
"#;
        let (mut file, issues) = PadMapsFile::parse(Some(text));
        assert!(issues.is_empty(), "{issues:?}");
        assert_eq!(
            file.maps().get(ID).and_then(|m| m.get(Control::A)),
            Some(Binding::Button(9)),
            "the entry of a system is skipped"
        );
        let written = file.store(ID, "USB Joystick", &sample()).unwrap();
        let (again, _) = PadMapsFile::parse(Some(&written));
        assert_eq!(again.maps().get(ID), Some(&sample()));
        assert!(again.maps().get(DeviceIdentity(1)).is_some());
        let table: Table = toml::from_str(&written).unwrap();
        assert_eq!(table.get("future").and_then(Value::as_str), Some("kept"));
        let entries = table.get("pad").and_then(Value::as_array).unwrap();
        assert_eq!(entries.len(), 3);
        let first = entries[0].as_table().unwrap();
        assert_eq!(first.get("turbo").and_then(Value::as_str), Some("b5"));
        assert_eq!(first.get("a").and_then(Value::as_str), Some("b2"));
        assert_eq!(
            first.get("name").and_then(Value::as_str),
            Some("USB Joystick")
        );
        let system = entries[1].as_table().unwrap();
        assert_eq!(system.get("a").and_then(Value::as_str), Some("b1"));

        let removed = file.remove(ID).unwrap();
        let (gone, _) = PadMapsFile::parse(Some(&removed));
        assert_eq!(gone.maps().get(ID), None);
        let table: Table = toml::from_str(&removed).unwrap();
        let entries = table.get("pad").and_then(Value::as_array).unwrap();
        assert_eq!(entries.len(), 2, "the entry of the system stays");
    }

    #[test]
    fn a_damaged_binding_loses_only_itself_and_a_bad_identity_its_entry() {
        let text = r#"
[[pad]]
identity = "8f3a2b1c0d4e5f60"
a = "b2"
b = "b99"
x = 3
left_x = "b1"

[[pad]]
identity = "nothex"
a = "b1"
"#;
        let (file, issues) = PadMapsFile::parse(Some(text));
        let map = file.maps().get(ID).unwrap();
        assert_eq!(map.get(Control::A), Some(Binding::Button(2)));
        assert_eq!(map.get(Control::B), None);
        assert_eq!(map.get(Control::LeftX), None);
        assert_eq!(file.maps().iter().count(), 1);
        assert_eq!(issues.len(), 4, "{issues:?}");
        assert!(issues.iter().any(|i| i.contains("button 99")), "{issues:?}");
    }

    #[test]
    fn a_kind_is_stored_beside_the_maps_and_reads_back() {
        let (mut file, _) = PadMapsFile::parse(None);
        file.store(ID, "USB Encoder", &sample()).unwrap();
        let text = file
            .store_kind(ID, "USB Encoder", ControllerKind::Stick6)
            .unwrap();
        assert!(text.contains("version = 1"), "{text}");
        let text = file
            .store_kind(ID, "USB Encoder", ControllerKind::Stick8)
            .unwrap();
        assert_eq!(text.matches("[[controller]]").count(), 1, "{text}");
        assert!(text.contains("kind = \"stick8\""), "{text}");
        let (mut again, issues) = PadMapsFile::parse(Some(&text));
        assert!(issues.is_empty(), "{issues:?}");
        assert_eq!(again.kind(ID), Some(ControllerKind::Stick8));
        assert_eq!(again.kind(DeviceIdentity(1)), None);
        assert_eq!(again.maps().get(ID), Some(&sample()), "the map stays");
        let text = again.remove(ID).unwrap();
        let (again, _) = PadMapsFile::parse(Some(&text));
        assert_eq!(
            again.kind(ID),
            Some(ControllerKind::Stick8),
            "a reset of the map keeps it"
        );
    }

    #[test]
    fn an_answered_notice_is_stored_with_no_kind_and_a_kind_keeps_it() {
        let (mut file, _) = PadMapsFile::parse(None);
        assert!(!file.asked(ID));
        let text = file.store_asked(ID, "USB Encoder").unwrap();
        assert!(!text.contains("kind"), "{text}");
        let (mut again, issues) = PadMapsFile::parse(Some(&text));
        assert!(issues.is_empty(), "{issues:?}");
        assert!(file.asked(ID) && again.asked(ID));
        assert_eq!(again.kind(ID), None, "a proposal is no choice");
        assert!(!again.asked(DeviceIdentity(1)));
        let text = again
            .store_kind(ID, "USB Encoder", ControllerKind::Pad6)
            .unwrap();
        assert!(text.contains("asked = true"), "{text}");
        assert_eq!(text.matches("[[controller]]").count(), 1, "{text}");
        let kind = "[[controller]]\nidentity = \"8f3a2b1c0d4e5f60\"\nkind = \"pad6\"\n";
        assert!(PadMapsFile::parse(Some(kind)).0.asked(ID), "a set kind");
        let not = kind.replace("kind = \"pad6\"", "asked = false");
        let (file, issues) = PadMapsFile::parse(Some(&not));
        assert!(!file.asked(ID));
        assert_eq!(issues.len(), 1, "{issues:?}");
        let (mut locked, _) = PadMapsFile::parse(Some("pad = 1\n"));
        assert!(locked.store_asked(ID, "x").is_err());
        assert!(!locked.asked(ID));
    }

    #[test]
    fn a_damaged_controller_entry_loses_only_itself() {
        let text = r#"
[[controller]]
identity = "8f3a2b1c0d4e5f60"
kind = "stick8"
colour = "red"

[[controller]]
identity = "0000000000000001"
kind = "wheel"

[[controller]]
kind = "pad6"

[[pad]]
identity = "8f3a2b1c0d4e5f60"
a = "b2"
left_x = "b4,b5"
left_y = "b4,"
"#;
        let (mut file, issues) = PadMapsFile::parse(Some(text));
        assert_eq!(issues.len(), 3, "{issues:?}");
        assert_eq!(file.kind(ID), Some(ControllerKind::Stick8));
        assert_eq!(file.kind(DeviceIdentity(1)), None);
        let map = file.maps().get(ID).copied().unwrap();
        assert_eq!(map.get(Control::LeftX), Binding::parse("b4,b5").ok());
        assert_eq!(map.get(Control::LeftY), None);
        let text = file.store_kind(ID, "Stick", ControllerKind::Other).unwrap();
        assert!(
            text.contains("wheel"),
            "a kind of a newer build stays: {text}"
        );
        assert!(text.contains("colour"), "{text}");
        assert!(text.contains("left_x = \"b4,b5\""), "{text}");
    }

    #[test]
    fn a_kind_of_a_locked_or_newer_file_follows_the_rules_of_a_map() {
        let (mut file, issues) = PadMapsFile::parse(Some("controller = 3\n"));
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert!(file.locked().is_some_and(|r| r.contains("controller")));
        assert!(file.store_kind(ID, "x", ControllerKind::Pad6).is_err());
        assert_eq!(file.kind(ID), None);
        let newer =
            "version = 2\n[[controller]]\nidentity = \"8f3a2b1c0d4e5f60\"\nkind = \"pad6\"\n";
        let (mut file, _) = PadMapsFile::parse(Some(newer));
        assert_eq!(file.kind(ID), None);
        assert!(file.store_kind(ID, "x", ControllerKind::Pad6).is_ok());
        assert!(file.backs_up());
        file.render = fails;
        assert!(file.store_kind(ID, "x", ControllerKind::Other).is_err());
        assert_eq!(file.kind(ID), Some(ControllerKind::Pad6), "nothing changed");
    }

    fn fails(_: &Table) -> Result<String, String> {
        Err("no text".to_owned())
    }

    #[test]
    fn a_file_that_cannot_be_rendered_is_not_written_and_nothing_changes() {
        let (mut file, _) = PadMapsFile::parse(Some(
            "[[pad]]\nidentity = \"8f3a2b1c0d4e5f60\"\na = \"b9\"\n",
        ));
        file.render = fails;
        let before = file.maps().clone();
        assert!(matches!(
            file.store(ID, "x", &sample()),
            Err(PadMapsError::Render(_))
        ));
        assert!(matches!(file.remove(ID), Err(PadMapsError::Render(_))));
        assert_eq!(file.maps(), &before, "the maps did not change");
        file.render = render_toml;
        let text = file.remove(DeviceIdentity(1)).unwrap();
        assert!(
            text.contains("a = \"b9\""),
            "the table did not change: {text}"
        );
    }

    #[test]
    fn an_identity_written_by_hand_in_capitals_is_the_same_identity() {
        let text = "[[pad]]\nidentity = \"8F3A2B1C0D4E5F60\"\na = \"b9\"\nfirst = 1\n\n[[pad]]\nidentity = \"8f3a2b1c0d4e5f60\"\nb = \"b7\"\nlast = 2\n";
        let (mut file, issues) = PadMapsFile::parse(Some(text));
        assert!(issues.is_empty(), "{issues:?}");
        assert_eq!(
            file.maps().get(ID).and_then(|m| m.get(Control::B)),
            Some(Binding::Button(7)),
            "the last entry is the map in memory"
        );
        let written = file.store(ID, "Pad", &sample()).unwrap();
        let table: Table = toml::from_str(&written).unwrap();
        let entries = table.get("pad").and_then(Value::as_array).unwrap();
        assert_eq!(entries.len(), 1, "replaced, not added: {written}");
        let entry = entries[0].as_table().unwrap();
        assert!(
            entry.contains_key("last"),
            "the entry in memory is kept: {written}"
        );
        assert!(!entry.contains_key("first"));
        let (again, _) = PadMapsFile::parse(Some(&written));
        assert_eq!(again.maps().get(ID), Some(&sample()));
        let (mut file, _) = PadMapsFile::parse(Some(text));
        let removed = file.remove(ID).unwrap();
        assert!(!removed.contains("identity"), "both entries go: {removed}");
        assert_eq!(parse_identity("8f3a2b1c0d4e5f6"), None);
        assert_eq!(parse_identity("+f3a2b1c0d4e5f60"), None);
    }

    #[test]
    fn a_pad_key_that_is_not_a_list_keeps_the_file_as_it_is() {
        for text in [
            "pad = \"mine\"\n",
            "[pad]\nidentity = \"8f3a2b1c0d4e5f60\"\n",
        ] {
            let (mut file, issues) = PadMapsFile::parse(Some(text));
            assert_eq!(issues.len(), 1, "{issues:?}");
            assert!(file.locked().is_some_and(|r| r.contains("not a list")));
            assert!(matches!(
                file.store(ID, "x", &sample()),
                Err(PadMapsError::Locked(_))
            ));
            assert!(file.remove(ID).is_err());
        }
    }

    #[test]
    fn a_damaged_or_newer_file_is_never_written() {
        let (mut file, issues) = PadMapsFile::parse(Some("[[pad]\nbroken"));
        assert_eq!(issues.len(), 1);
        assert!(file.maps().iter().next().is_none());
        assert!(matches!(
            file.store(ID, "x", &sample()),
            Err(PadMapsError::Locked(_))
        ));
        assert!(file.remove(ID).is_err());

        assert!(!file.backs_up());

        let (file, issues) = PadMapsFile::parse(Some(
            "version = \"one\"\n[[pad]]\nidentity = \"8f3a2b1c0d4e5f60\"\na = \"b2\"\n",
        ));
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert!(file.locked().is_some());
        assert!(
            file.maps().iter().next().is_none(),
            "a locked file is not used, as the boot notice says"
        );
    }

    #[test]
    fn a_newer_file_is_not_used_and_a_store_starts_a_new_file_that_backs_it_up() {
        let newer =
            "version = 2\nfuture = 1\n[[pad]]\nidentity = \"8f3a2b1c0d4e5f60\"\na = \"b2\"\n";
        let (mut file, issues) = PadMapsFile::parse(Some(newer));
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert!(issues[0].contains("version 2"), "{issues:?}");
        assert_eq!(file.locked(), None, "the player can map and reset");
        assert!(file.newer().is_some_and(|r| r.contains("version 2")));
        assert!(file.maps().iter().next().is_none(), "its maps are not used");
        assert!(file.backs_up());
        let text = file.store(ID, "x", &sample()).unwrap();
        assert!(text.contains("version = 1"), "{text}");
        assert!(!text.contains("future"), "a new file: {text}");
        assert_eq!(file.maps().get(ID), Some(&sample()));
        assert!(file.backs_up(), "every write of the run asks for it");
        let text = file.remove(ID).unwrap();
        assert!(!text.contains("identity"), "{text}");
    }

    #[test]
    fn a_map_with_a_menu_gap_is_reported() {
        let text = "[[pad]]\nidentity = \"8f3a2b1c0d4e5f60\"\na = \"b2\"\nb = \"b2 \"\n";
        let (file, issues) = PadMapsFile::parse(Some(text));
        assert_eq!(issues.len(), 1, "the damaged b: {issues:?}");
        assert!(file.maps().get(ID).is_some(), "kept, so a write keeps it");
        assert_eq!(file.unusable(), 1, "the source gives its pad the default");
        let full = sample_with_menus();
        let (mut file, _) = PadMapsFile::parse(None);
        let text = file.store(ID, "x", &full).unwrap();
        assert_eq!(PadMapsFile::parse(Some(&text)).0.unusable(), 0);
        let opposed = text.replace("up = \"h0up\"", "up = \"a1-\"");
        assert_ne!(opposed, text);
        let (file, issues) = PadMapsFile::parse(Some(&opposed));
        assert!(issues.is_empty(), "each binding is good: {issues:?}");
        assert_eq!(file.unusable(), 1, "the stick reads Up as Down");
    }

    #[test]
    fn an_input_on_two_letters_stays_on_the_first_one() {
        let (mut file, _) = PadMapsFile::parse(None);
        let text = file.store(ID, "x", &sample_with_menus()).unwrap();
        let shared = format!("{text}l = \"b5\"\n").replace("left = \"b3\"", "left = \"b1\"");
        let (file, issues) = PadMapsFile::parse(Some(&shared));
        assert_eq!(
            issues,
            [
                "controller layout 1, left: b1 drives Down already, so it cannot drive Left too",
                "controller layout 1, l: b5 drives B already, so it cannot drive L too",
            ]
        );
        let map = file.maps().get(ID).unwrap();
        assert_eq!(map.get(Control::Down), Some(Binding::Button(1)));
        assert_eq!(map.get(Control::Left), None);
        assert_eq!(map.get(Control::L), None);
        assert_eq!(file.unusable(), 1, "the menus lack Left");
    }

    fn sample_with_menus() -> PlayerMap {
        let mut map = sample();
        for (control, index) in [
            (Control::Down, 1),
            (Control::Left, 3),
            (Control::Right, 4),
            (Control::B, 5),
        ] {
            map.set(control, Some(Binding::Button(index))).unwrap();
        }
        map
    }
}
