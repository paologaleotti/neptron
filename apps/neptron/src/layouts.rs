//! The layouts of the games of each system, in `data/input/layouts.toml`:
//! read once at the start of a run.
//!
//! A layout only helps: with a file or an entry that is missing or damaged,
//! a controller keeps its own letters in the games of that system. It never
//! stops the start or a game.

use neptron_input::{
    AUTO_LAYOUT, ControlTable, GameLayout, KINDS, NO_LAYOUT, SystemLayouts, control_of_key,
};
use neptron_settings::CONTROLS_LAYOUT_MAX_LEN;
use toml::{Table, Value};

/// The format of the file that this build reads.
pub const LAYOUTS_FORMAT: i64 = 1;

/// The layouts in `text`, the content of the file, and the problems, one
/// line each. A damaged entry of a system loses only itself, and it loses
/// itself whole: without its damaged layout, the next layout of the system
/// would become the default. A text that does not parse, or of another
/// format, gives no layout.
pub fn parse(text: &str) -> (Vec<SystemLayouts>, Vec<String>) {
    let table: Table = match toml::from_str(text) {
        Ok(table) => table,
        Err(e) => return (Vec::new(), vec![format!("the file does not parse: {e}")]),
    };
    match table.get("format").and_then(Value::as_integer) {
        Some(LAYOUTS_FORMAT) => {}
        other => {
            let found = other.map_or_else(|| "none".to_owned(), |v| v.to_string());
            let reason = format!("the file has format {found}, not {LAYOUTS_FORMAT}");
            return (Vec::new(), vec![reason]);
        }
    }
    let mut issues = Vec::new();
    let mut list: Vec<SystemLayouts> = Vec::new();
    let entries = table.get("system").and_then(Value::as_array);
    for (entry, n) in entries.into_iter().flatten().zip(1..) {
        match read_system(entry) {
            Ok(entry) if find(&list, &entry.system, &entry.core).is_some() => issues.push(format!(
                "system {n}: {} with {} is there twice",
                entry.system, entry.core
            )),
            Ok(entry) => list.push(entry),
            Err(reason) => issues.push(format!("system {n}: {reason}")),
        }
    }
    (list, issues)
}

/// Reads the file at `path`. A file that cannot be read gives no layout
/// and the reason.
pub fn load(path: &std::path::Path) -> (Vec<SystemLayouts>, Vec<String>) {
    match std::fs::read_to_string(path) {
        Ok(text) => parse(&text),
        Err(e) => (
            Vec::new(),
            vec![format!("cannot read {}: {e}", path.display())],
        ),
    }
}

/// The layouts of the games of `system` with the core `core`.
pub fn find<'a>(list: &'a [SystemLayouts], system: &str, core: &str) -> Option<&'a SystemLayouts> {
    list.iter().find(|s| s.system == system && s.core == core)
}

fn text(table: &Table, key: &str) -> Result<String, String> {
    table
        .get(key)
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| format!("no {key}"))
}

fn read_system(entry: &Value) -> Result<SystemLayouts, String> {
    let entry = entry.as_table().ok_or("not a table")?;
    let system = text(entry, "system")?;
    let core = text(entry, "core")?;
    let mut layouts: Vec<GameLayout> = Vec::new();
    let entries = entry.get("layout").and_then(Value::as_array);
    for (layout, n) in entries.into_iter().flatten().zip(1..) {
        let layout = read_layout(layout).map_err(|e| format!("{system}, layout {n}: {e}"))?;
        if layouts.iter().any(|l| l.id == layout.id) {
            return Err(format!("{system}: the id \"{}\" is there twice", layout.id));
        }
        layouts.push(layout);
    }
    if layouts.is_empty() {
        return Err(format!("{system}: no layout"));
    }
    Ok(SystemLayouts {
        system,
        core,
        layouts,
    })
}

fn read_layout(entry: &Value) -> Result<GameLayout, String> {
    let entry = entry.as_table().ok_or("not a table")?;
    text(entry, "source")?;
    let id = text(entry, "id")?;
    // The settings store the id, with the two words of their own.
    let storable = id.len() <= CONTROLS_LAYOUT_MAX_LEN
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if !storable || [AUTO_LAYOUT, NO_LAYOUT].contains(&id.as_str()) {
        return Err(format!("\"{id}\" cannot be an id"));
    }
    let short = match entry.get("short") {
        None => None,
        Some(_) => Some(text(entry, "short")?),
    };
    let needs_check = match entry.get("needs_check") {
        None => false,
        Some(value) => value.as_bool().ok_or("needs_check is not true or false")?,
    };
    let mut tables = [None; KINDS.len()];
    for (slot, kind) in tables.iter_mut().zip(KINDS) {
        if let Some(table) = entry.get(kind.key()) {
            *slot = Some(read_table(table).map_err(|e| format!("{}: {e}", kind.key()))?);
        }
    }
    if tables.iter().all(Option::is_none) {
        return Err("no table for a kind".to_owned());
    }
    Ok(GameLayout {
        id,
        name: text(entry, "name")?,
        short,
        needs_check,
        tables,
    })
}

fn read_table(table: &Value) -> Result<ControlTable, String> {
    let table = table.as_table().ok_or("not a table")?;
    let letter = |key: &str| control_of_key(key).ok_or_else(|| format!("no letter \"{key}\""));
    let changes = table
        .iter()
        .map(|(game, controller)| {
            let controller = controller.as_str().ok_or("a value that is no text")?;
            Ok((letter(game)?, letter(controller)?))
        })
        .collect::<Result<Vec<_>, String>>()?;
    ControlTable::one_to_one(&changes).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use neptron_input::ControllerKind::{self, Gamepad, Other, Pad6, Stick6, Stick8};
    use neptron_types::Control::{self, *};

    use super::*;

    const SHIPPED: &str = include_str!("../../../data/input/layouts.toml");

    fn shipped() -> Vec<SystemLayouts> {
        let (list, issues) = parse(SHIPPED);
        assert_eq!(issues, [""; 0], "each table is one-to-one");
        list
    }

    fn default_id(system: &str, core: &str, kind: ControllerKind) -> String {
        let list = shipped();
        let system = find(&list, system, core).unwrap();
        system
            .default_for(kind)
            .map_or(NO_LAYOUT.to_owned(), |o| o.layout.id.clone())
    }

    /// The letters of the game on the places `places` of the controller.
    fn on(
        system: &str,
        core: &str,
        id: &str,
        kind: ControllerKind,
        places: &[Control],
    ) -> Vec<Control> {
        let list = shipped();
        let found = find(&list, system, core).unwrap();
        let offered = found.offered(kind).find(|o| o.layout.id == id).unwrap();
        places
            .iter()
            .map(|place| offered.table.fed_by(*place).unwrap())
            .collect()
    }

    #[test]
    fn each_kind_gets_the_default_of_the_owner() {
        for (system, core, stick8, six) in [
            ("arcade", "fbneo", "capcom6", NO_LAYOUT),
            ("neogeo", "fbneo", "row", "rows"),
            ("megadrive", "genesis_plus_gx", "md6", "md6"),
            ("naomi", "flycast", NO_LAYOUT, NO_LAYOUT),
            ("atomiswave", "flycast", NO_LAYOUT, NO_LAYOUT),
        ] {
            assert_eq!(default_id(system, core, Stick8), stick8, "{system}");
            for kind in [Stick6, Pad6] {
                assert_eq!(default_id(system, core, kind), six, "{system} {kind:?}");
            }
            for kind in [Gamepad, Other] {
                assert_eq!(default_id(system, core, kind), NO_LAYOUT, "{system}");
            }
        }
        for system in ["psx", "dreamcast", "nes", "snes"] {
            assert!(shipped().iter().all(|s| s.system != system), "{system}");
        }
    }

    #[test]
    fn one_changed_button_keeps_one_action_for_each_button_on_every_layout() {
        use neptron_input::{ControlsLevel, LETTERS, OverrideLayers};
        let list = shipped();
        for system in &list {
            for kind in KINDS {
                for offered in system.offered(kind) {
                    for (level, game, button) in ControlsLevel::ORDER
                        .into_iter()
                        .flat_map(|level| LETTERS.map(|game| (level, game)))
                        .flat_map(|(level, game)| LETTERS.map(|button| (level, game, button)))
                    {
                        let mut layers = OverrideLayers::default();
                        layers.at_mut(level).set(game, Some(button));
                        let table = layers.resolve(&offered.table).table();
                        assert_eq!(table.source(game), Some(button));
                        for button in LETTERS {
                            assert!(
                                table.fed_by(button).is_some(),
                                "{} {kind:?}: {button:?} does nothing",
                                offered.layout.id
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_layout_that_needs_a_check_is_a_choice_and_never_a_default() {
        let list = shipped();
        for system in &list {
            for kind in KINDS {
                assert!(
                    system
                        .default_for(kind)
                        .is_none_or(|o| !o.layout.needs_check)
                );
            }
        }
        for system in ["naomi", "atomiswave"] {
            let system = find(&list, system, "flycast").unwrap();
            assert!(system.layouts.iter().all(|l| l.needs_check));
            assert_eq!(system.offered(Stick8).count(), 1);
        }
    }

    #[test]
    fn each_layout_puts_the_buttons_of_the_game_where_its_name_says() {
        let punches_and_kicks = [Y, X, L, B, A, R];
        assert_eq!(
            on("arcade", "fbneo", "capcom6", Stick8, &[Y, X, R, B, A, R2]),
            punches_and_kicks
        );
        // A B C D of the Neo Geo are B A Y X of the core.
        assert_eq!(
            on("neogeo", "fbneo", "row", Stick8, &[B, A, R2, L2]),
            [B, A, Y, X]
        );
        for kind in [Stick6, Pad6] {
            assert_eq!(
                on("neogeo", "fbneo", "rows", kind, &[B, A, Y, X]),
                [B, A, Y, X]
            );
        }
        for kind in [Stick8, Stick6, Pad6] {
            assert_eq!(
                on("neogeo", "fbneo", "box", kind, &[Y, X, B, A]),
                [B, Y, A, X],
                "A C over B D"
            );
        }
        // X Y Z of the Mega Drive are L X R of the core, and A B C are Y B A.
        let six_buttons = [L, X, R, Y, B, A];
        let mega_drive =
            |kind, places: &[Control]| on("megadrive", "genesis_plus_gx", "md6", kind, places);
        assert_eq!(mega_drive(Stick8, &[Y, X, R, B, A, R2]), six_buttons);
        for kind in [Stick6, Pad6] {
            assert_eq!(mega_drive(kind, &[Y, X, L, B, A, R]), six_buttons);
        }
        assert_eq!(
            on(
                "saturn",
                "beetle_saturn",
                "saturn6",
                Stick8,
                &[Y, X, R, B, A, R2]
            ),
            [Y, X, L, B, A, R],
            "X Y Z over A B C"
        );
        // Buttons 1 to 8 of Flycast are B A Y X R L R2 L2.
        for system in ["naomi", "atomiswave"] {
            assert_eq!(
                on(
                    system,
                    "flycast",
                    "panel",
                    Stick8,
                    &[Y, X, R, B, A, R2, L, L2]
                ),
                [B, A, Y, X, R, L, R2, L2]
            );
            for kind in [Stick6, Pad6] {
                assert_eq!(
                    on(system, "flycast", "panel", kind, &[Y, X, L, B, A, R]),
                    [B, A, Y, X, R, L]
                );
            }
        }
    }

    #[test]
    fn the_directions_start_and_select_never_move() {
        for system in shipped() {
            for layout in &system.layouts {
                for table in layout.tables.iter().flatten() {
                    for letter in [Up, Down, Left, Right, Start, Select, L3, R3] {
                        assert_eq!(table.source(letter), Some(letter), "{}", layout.id);
                    }
                }
            }
        }
    }

    fn entry(system: &str, layouts: &[&str]) -> String {
        let mut text = format!("[[system]]\nsystem = \"{system}\"\ncore = \"c\"\n");
        for layout in layouts {
            text.push_str("[[system.layout]]\n");
            text.push_str(layout);
            text.push('\n');
        }
        text
    }

    const GOOD: &str =
        "id = \"good\"\nname = \"Good\"\nsource = \"s\"\nstick8 = { a = \"b\", b = \"a\" }";

    #[test]
    fn a_damaged_layout_loses_the_whole_entry_of_its_system_and_no_other() {
        for (damage, reason) in [
            (GOOD.replace("b = \"a\"", ""), "feeds two"),
            (GOOD.replace("b = \"a\"", "b = \"q\""), "no letter \"q\""),
            (GOOD.replace("b = \"a\"", "b = 3"), "no text"),
            (GOOD.replace("b = \"a\"", "b = \"left_x\""), "not a letter"),
            (GOOD.replace("source = \"s\"", ""), "no source"),
            (GOOD.replace("\"good\"", "\"none\""), "cannot be an id"),
            (GOOD.replace("\"good\"", "\"auto\""), "cannot be an id"),
            (GOOD.replace("\"good\"", "\"a b\""), "cannot be an id"),
            (GOOD.replace("stick8", "wheel"), "no table"),
            (format!("needs_check = 1\n{GOOD}"), "needs_check"),
            (format!("short = 1\n{GOOD}"), "no short"),
        ] {
            let other = GOOD.replace("\"good\"", "\"other\"");
            let text = [
                "format = 1\n".to_owned(),
                entry("one", &[&damage, &other]),
                entry("two", &[GOOD]),
            ]
            .concat();
            let (list, issues) = parse(&text);
            let systems: Vec<_> = list.iter().map(|s| s.system.as_str()).collect();
            assert_eq!(systems, ["two"], "{damage}");
            assert_eq!(issues.len(), 1, "{damage}: {issues:?}");
            assert!(issues[0].contains(reason), "{reason}: {issues:?}");
        }
    }

    #[test]
    fn an_id_or_a_system_that_is_there_twice_is_damaged() {
        let text = format!("format = 1\n{}", entry("one", &[GOOD, GOOD]));
        let (list, issues) = parse(&text);
        assert!(list.is_empty());
        assert_eq!(issues.len(), 1);
        let text = [
            "format = 1\n",
            &entry("one", &[GOOD]),
            &entry("one", &[GOOD]),
        ]
        .concat();
        let (list, issues) = parse(&text);
        assert_eq!((list.len(), issues.len()), (1, 1), "{issues:?}");
        let (list, issues) = parse(&format!("format = 1\n{}", entry("one", &[])));
        assert_eq!((list.len(), issues.len()), (0, 1), "{issues:?}");
    }

    #[test]
    fn a_new_optional_key_keeps_the_layout() {
        let text = format!(
            "format = 1\n{}",
            entry("one", &[&format!("later = 1\n{GOOD}")])
        );
        let (list, issues) = parse(&text);
        assert_eq!((list.len(), issues.len()), (1, 0), "{issues:?}");
    }

    #[test]
    fn a_missing_damaged_or_newer_file_gives_no_layout_with_a_reason() {
        for text in ["", "format = 2\n", "format = \"1\"\n", "[[system]\n"] {
            let (list, issues) = parse(text);
            assert!(list.is_empty(), "{text:?}");
            assert_eq!(issues.len(), 1, "{text:?}: {issues:?}");
        }
        let (list, issues) = load(std::path::Path::new("/nonexistent/layouts.toml"));
        assert!(list.is_empty());
        assert_eq!(issues.len(), 1);
    }
}
