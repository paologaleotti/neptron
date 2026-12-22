//! The list of the controllers whose kind NEPTRON knows, in
//! `data/input/controllers.toml`: read once at the start of a run.
//!
//! The list only helps: a file or an entry that is missing or damaged
//! leaves the proposal of `neptron_input::kind_of`, and never stops the
//! start.

use neptron_input::{ControllerKind, ListedController, UsbId};
use toml::{Table, Value};

/// The format of the file that this build reads.
pub const CONTROLLERS_FORMAT: i64 = 1;

/// The controllers in `text`, the content of the file, and the problems,
/// one line each. A damaged entry loses only itself. A text that does not
/// parse, or of another format, gives no controller.
pub fn parse(text: &str) -> (Vec<ListedController>, Vec<String>) {
    let table: Table = match toml::from_str(text) {
        Ok(table) => table,
        Err(e) => return (Vec::new(), vec![format!("the list does not parse: {e}")]),
    };
    match table.get("format").and_then(Value::as_integer) {
        Some(CONTROLLERS_FORMAT) => {}
        other => {
            let found = other.map_or_else(|| "none".to_owned(), |v| v.to_string());
            let reason = format!("the list has format {found}, not {CONTROLLERS_FORMAT}");
            return (Vec::new(), vec![reason]);
        }
    }
    let mut issues = Vec::new();
    let mut list = Vec::new();
    let entries = table.get("controller").and_then(Value::as_array);
    for (entry, n) in entries.into_iter().flatten().zip(1..) {
        match read_entry(entry) {
            Ok(entry) => list.push(entry),
            Err(reason) => issues.push(format!("controller {n}: {reason}")),
        }
    }
    (list, issues)
}

/// Reads the file at `path`. A file that cannot be read gives no
/// controller and the reason.
pub fn load(path: &std::path::Path) -> (Vec<ListedController>, Vec<String>) {
    match std::fs::read_to_string(path) {
        Ok(text) => parse(&text),
        Err(e) => (
            Vec::new(),
            vec![format!("cannot read {}: {e}", path.display())],
        ),
    }
}

fn read_entry(entry: &Value) -> Result<ListedController, String> {
    let entry = entry.as_table().ok_or("not a table")?;
    let text = |key: &str| {
        entry
            .get(key)
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .ok_or_else(|| format!("no {key}"))
    };
    let id = |key: &str| {
        let value = text(key)?;
        let hex = value.len() == 4 && value.bytes().all(|b| b.is_ascii_hexdigit());
        u16::from_str_radix(value, 16)
            .ok()
            .filter(|_| hex)
            .ok_or_else(|| format!("{key} \"{value}\" is not 4 hex digits"))
    };
    text("source")?;
    let kind = text("kind")?;
    Ok(ListedController {
        usb: UsbId {
            vendor: id("vendor")?,
            product: id("product")?,
        },
        kind: ControllerKind::from_key(kind).ok_or_else(|| format!("no kind \"{kind}\""))?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_list_is_whole_and_names_each_controller_once() {
        let (list, issues) = parse(include_str!("../../../data/input/controllers.toml"));
        assert_eq!(issues, [""; 0]);
        assert!(!list.is_empty());
        for (i, entry) in list.iter().enumerate() {
            assert!(
                list[i + 1..].iter().all(|e| e.usb != entry.usb),
                "{entry:?}"
            );
        }
    }

    #[test]
    fn a_damaged_entry_loses_only_itself() {
        let entry = |vendor: &str, kind: &str, source: &str| {
            format!(
                "[[controller]]\nvendor = \"{vendor}\"\nproduct = \"00AB\"\nkind = \"{kind}\"\n{source}\n"
            )
        };
        let source = "source = \"a page\"";
        let text = [
            "format = 1\n".to_owned(),
            entry("0f0d", "stick8", source),
            entry("0f0d", "wheel", source),
            entry("+f0d", "stick8", source),
            entry("0f0d", "stick8", ""),
        ]
        .concat();
        let (list, issues) = parse(&text);
        assert_eq!(
            list,
            [ListedController {
                usb: UsbId {
                    vendor: 0x0f0d,
                    product: 0xab
                },
                kind: ControllerKind::Stick8
            }]
        );
        assert_eq!(issues.len(), 3, "{issues:?}");
        assert!(issues[2].contains("no source"), "{issues:?}");
    }

    #[test]
    fn a_missing_damaged_or_newer_list_is_empty_with_a_reason() {
        for text in ["", "format = 2\n", "format = \"1\"\n", "[[controller]\n"] {
            let (list, issues) = parse(text);
            assert!(list.is_empty(), "{text:?}");
            assert_eq!(issues.len(), 1, "{text:?}: {issues:?}");
        }
        let (list, issues) = load(std::path::Path::new("/nonexistent/controllers.toml"));
        assert!(list.is_empty());
        assert_eq!(issues.len(), 1);
    }
}
