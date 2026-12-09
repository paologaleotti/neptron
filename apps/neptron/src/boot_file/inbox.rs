//! The inbox with a fingerprint of its values. The file is also the store
//! of `[video]`, which NEPTRON writes; a hash of the whole file would see
//! such a write as a new file and copy its values again over newer menu
//! values. So the inbox keeps the SHA-256 of the values it copies, and
//! only a change of a value starts a new import.

use neptron_settings::{DISPLAY_OUTPUT, IssueKind, Level, Schema, Value, parse_layer};

use super::{FILE_NAME, FileRead, PI_DAC_KEY, problem};
use crate::sha256;

/// The file of the inbox fingerprint in the state folder.
pub const FINGERPRINT_FILE: &str = "neptron-inbox.sha256";

/// What the start read of the stored marks of the last import.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InboxState<'a> {
    /// The stored fingerprint, as 64 hex digits.
    pub fingerprint: Option<&'a str>,
    /// The hash of the whole file that 0.1 stored, as 64 hex digits. It
    /// counts only while there is no fingerprint.
    pub old_hash: Option<&'a str>,
}

/// What the inbox does with the file.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Inbox {
    /// The values to copy into `config/global.toml`, in key order.
    pub changes: Vec<(&'static str, Value)>,
    /// The fingerprint to store once the values are written, or `None` to
    /// keep the stored one.
    pub fingerprint: Option<String>,
    /// True when the values of the file are not imported yet: the file is
    /// newer than `global.toml`.
    pub fresh: bool,
    /// The problems for the player and the log, each with its line.
    pub problems: Vec<String>,
    /// Lines for the log only.
    pub log: Vec<String>,
}

/// Decides the import of `file` with the fingerprint of its values.
///
/// - With no fingerprint and a 0.1 hash equal to the hash of the file, the
///   file is imported already: the fingerprint is stored, and nothing is
///   copied.
/// - A fingerprint equal to the one of the file: nothing.
/// - Else every value that the schema accepts at the global level is
///   copied, and the fingerprint is stored.
///
/// A file that cannot be read or parsed changes nothing. The keys of
/// `[video]` and `[display] pi_dac` are no inbox values, and their own
/// reads report them.
pub fn decide_inbox(schema: &Schema, file: &FileRead, state: InboxState<'_>) -> Inbox {
    let refuse = |problem: String| Inbox {
        problems: vec![problem],
        ..Inbox::default()
    };
    let bytes = match file {
        FileRead::Missing => {
            return Inbox {
                log: vec![format!(
                    "no {FILE_NAME} on the boot partition; the settings stand"
                )],
                ..Inbox::default()
            };
        }
        FileRead::Unreadable { message } => {
            return refuse(format!(
                "{FILE_NAME} cannot be read ({message}). No setting changes."
            ));
        }
        FileRead::TooLarge { bytes } => {
            return refuse(format!(
                "{FILE_NAME} has {bytes} bytes, more than {}. No setting changes.",
                super::MAX_FILE_BYTES
            ));
        }
        FileRead::Read(bytes) => bytes,
    };
    let Ok(text) = std::str::from_utf8(bytes) else {
        return refuse(format!(
            "{FILE_NAME} is not UTF-8 text. No setting changes."
        ));
    };
    let (changes, problems) = match values(schema, text) {
        Ok(values) => values,
        Err(message) => {
            return refuse(format!(
                "{FILE_NAME} does not parse ({message}). No setting changes."
            ));
        }
    };
    let fingerprint = fingerprint(&changes);
    let imported_by_0_1 =
        state.fingerprint.is_none() && state.old_hash == Some(sha256::hex(bytes).as_str());
    if imported_by_0_1 {
        return Inbox {
            fingerprint: Some(fingerprint),
            log: vec![format!(
                "{FILE_NAME} was imported by an earlier version; its fingerprint is stored"
            )],
            ..Inbox::default()
        };
    }
    if state.fingerprint == Some(fingerprint.as_str()) {
        return Inbox {
            log: vec![format!(
                "the values of {FILE_NAME} have not changed since their import; the settings stand"
            )],
            ..Inbox::default()
        };
    }
    let copied = if changes.is_empty() {
        "no setting to copy".to_owned()
    } else {
        let keys: Vec<&str> = changes.iter().map(|(key, _)| *key).collect();
        format!("copied {} into config/global.toml", keys.join(", "))
    };
    Inbox {
        changes,
        fingerprint: Some(fingerprint),
        fresh: true,
        problems,
        log: vec![format!("the values of {FILE_NAME} have changed: {copied}")],
    }
}

/// The fingerprint of the inbox values of `text`, or `None` when it does
/// not parse.
pub fn fingerprint_of(schema: &Schema, text: &str) -> Option<String> {
    values(schema, text)
        .ok()
        .map(|(changes, _)| fingerprint(&changes))
}

/// The SHA-256 of the sorted lines `key=value` of `changes`, with no
/// `display.output`. The migration moves that key into `[video]` and
/// removes it from the file; with the key in the fingerprint, that write
/// would start a new import and copy the file again over newer menu
/// values.
fn fingerprint(changes: &[(&'static str, Value)]) -> String {
    let mut lines: Vec<String> = changes
        .iter()
        .filter(|(key, _)| *key != DISPLAY_OUTPUT)
        .map(|(key, value)| format!("{key}={value}\n"))
        .collect();
    lines.sort();
    sha256::hex(lines.concat().as_bytes())
}

/// The values that the inbox copies, in key order.
type Changes = Vec<(&'static str, Value)>;

/// The inbox values of `text` and the problems to list.
///
/// # Errors
///
/// The message of the parser when the text does not parse.
fn values(schema: &Schema, text: &str) -> Result<(Changes, Vec<String>), String> {
    let parsed = parse_layer(schema, Level::Global, text);
    if let Some(message) = parsed.issues.iter().find_map(|i| match &i.kind {
        IssueKind::Unparseable { message } => Some(message.clone()),
        _ => None,
    }) {
        return Err(message);
    }
    let problems = parsed
        .issues
        .iter()
        .filter(|issue| issue.key.as_deref() != Some(PI_DAC_KEY))
        .filter_map(|issue| problem(issue, text))
        .collect();
    let changes = parsed
        .layer
        .iter()
        .map(|(key, value)| (key, value.clone()))
        .collect();
    Ok((changes, problems))
}

#[cfg(test)]
mod tests;
