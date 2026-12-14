use toml_edit::{DocumentMut, Item, Table, TableLike, Value};

use crate::boot_file::FILE_NAME;

use super::choice::VideoChoice;
use super::refusal::OUTPUT_KEY;
use super::section::{INTERLACE_KEY, MONITOR_KEY, OLD_SECTION, SECTION, line_of};

/// The byte order mark that some Windows editors write. The edit keeps
/// it.
const BOM: char = '\u{feff}';

/// The keys that a NEPTRON write sets in `[video]`. Every other line of
/// the file stays as the user wrote it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoEdit {
    /// The value of `output`; `None` keeps the line as it is.
    pub output: Option<String>,
    /// What happens to `monitor`.
    pub monitor: MonitorEdit,
    /// True to remove the 0.1 key `[display] output`.
    pub remove_old_output: bool,
    /// The value of `interlace`; `None` keeps the line as it is.
    pub interlace: Option<bool>,
}

impl VideoEdit {
    /// The edit of a pick in the Video output row: `output`, and `monitor`
    /// for a board that asks for its monitor; no `monitor` line for any
    /// other choice.
    pub fn pick(choice: &VideoChoice) -> Self {
        let monitor = match choice {
            VideoChoice::Board {
                board,
                monitor: Some(answer),
            } if board.preset().needs_monitor => MonitorEdit::Set(answer.value().to_owned()),
            _ => MonitorEdit::Remove,
        };
        Self {
            output: Some(choice.file_value()),
            monitor,
            remove_old_output: false,
            interlace: None,
        }
    }

    /// The edit of the Interlace row: `interlace` only. The output and its
    /// monitor stay as the user wrote them.
    pub fn interlace(on: bool) -> Self {
        Self {
            output: None,
            monitor: MonitorEdit::Keep,
            remove_old_output: false,
            interlace: Some(on),
        }
    }

    /// The edit of the recovery: `auto`, no `monitor`, and no
    /// `[display] output`.
    pub fn recovery() -> Self {
        Self {
            output: Some(VideoChoice::Auto.file_value()),
            monitor: MonitorEdit::Remove,
            remove_old_output: true,
            interlace: None,
        }
    }
}

/// What a write does to the `monitor` key of `[video]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MonitorEdit {
    /// The line stays as the user wrote it, or stays absent. A write that
    /// is not a pick of the user, such as the migration, keeps it.
    Keep,
    /// The line is removed: a pick of a connector or `auto`.
    Remove,
    /// The key gets this value: a pick of a board.
    Set(String),
}

/// Why the file is not edited. NEPTRON does not replace a file of the
/// user that it cannot read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EditError {
    /// The file is not valid TOML.
    #[error("Fix {FILE_NAME} first{}.", line.map(|l| format!(" (line {l})")).unwrap_or_default())]
    Unparseable {
        /// The line of the error, when the parser gives one.
        line: Option<usize>,
        /// The message of the parser.
        message: String,
    },
    /// `video` is a value or a list, not a section.
    #[error("Fix {FILE_NAME} first: {SECTION} must be a section, written [{SECTION}].")]
    NotASection,
    /// A key of `[video]` holds a table, not a value.
    #[error("Fix {FILE_NAME} first: [{SECTION}] {key} must be text in quotes.")]
    NotAValue {
        /// The key.
        key: &'static str,
    },
}

/// The text of `neptron.toml` with `edit` applied. Comments, blank lines,
/// the order of the keys, the other sections and `[video.custom]` stay as
/// they are. A missing `[video]` section is added at the end. A value
/// that is replaced keeps the spaces and the comment around it. A text
/// with one or more `\r\n` line ends gets `\r\n` on every line, mixed
/// line ends too, and so do the raw line ends inside a multi-line string. A text whose keys already hold the values of `edit`
/// comes back as it is, byte for byte.
///
/// # Errors
///
/// [`EditError`]: the text does not parse, or `video` is not a section.
/// Nothing is changed.
pub fn edit(text: &str, edit: &VideoEdit) -> Result<String, EditError> {
    let (bom, body) = match text.strip_prefix(BOM) {
        Some(body) => (true, body),
        None => (false, text),
    };
    let mut doc: DocumentMut =
        body.parse()
            .map_err(|err: toml_edit::TomlError| EditError::Unparseable {
                line: err.span().map(|s| line_of(body, s.start)),
                message: err.message().trim().to_owned(),
            })?;
    let mut changed = false;
    if edit.remove_old_output {
        changed |= remove_key(&mut doc, OLD_SECTION, OUTPUT_KEY);
    }
    if !doc.contains_key(SECTION) {
        // toml_edit keeps the lines after the last value as the trailing
        // text of the document, which it writes after every table. The new
        // section goes after them, so they become its prefix.
        let mut table = Table::new();
        let trailing = doc.trailing().as_str().unwrap_or_default().to_owned();
        if !trailing.is_empty() {
            table.decor_mut().set_prefix(trailing);
            doc.set_trailing("");
        }
        doc.insert(SECTION, Item::Table(table));
        changed = true;
    }
    let video = doc
        .entry(SECTION)
        .or_insert_with(|| Item::Table(Table::new()));
    let table = video.as_table_like_mut().ok_or(EditError::NotASection)?;
    let mut added = 0;
    if let Some(output) = &edit.output {
        changed |= set(table, OUTPUT_KEY, output.as_str().into(), &[], &mut added)?;
    }
    changed |= match &edit.monitor {
        MonitorEdit::Keep => false,
        MonitorEdit::Remove => remove_key(&mut doc, SECTION, MONITOR_KEY),
        MonitorEdit::Set(monitor) => {
            let table = doc
                .get_mut(SECTION)
                .and_then(Item::as_table_like_mut)
                .ok_or(EditError::NotASection)?;
            set(
                table,
                MONITOR_KEY,
                monitor.as_str().into(),
                &[OUTPUT_KEY],
                &mut added,
            )?
        }
    };
    if let Some(on) = edit.interlace {
        let table = doc
            .get_mut(SECTION)
            .and_then(Item::as_table_like_mut)
            .ok_or(EditError::NotASection)?;
        changed |= set(
            table,
            INTERLACE_KEY,
            on.into(),
            &[OUTPUT_KEY, MONITOR_KEY],
            &mut added,
        )?;
    }
    if !changed {
        return Ok(text.to_owned());
    }
    let mut out = String::with_capacity(text.len() + 32);
    if bom {
        out.push(BOM);
    }
    let new = doc.to_string();
    // toml_edit writes "\n" for every line end it keeps. A file saved on
    // Windows keeps its "\r\n".
    if body.contains("\r\n") {
        out.push_str(&new.replace("\r\n", "\n").replace('\n', "\r\n"));
    } else {
        out.push_str(&new);
    }
    Ok(out)
}

/// Sets `key` to `value`, a text or a boolean, and tells whether the
/// value changed: `'auto'` and `"auto"` are the same value. A value that is there keeps
/// its spaces and its comment. A new key comes right after the last key
/// of `after` that the section has, so `output` stays above `monitor`.
/// With none of them, it comes right after the header of the section,
/// after the `added` keys that this write made before it. A table under
/// the key is the user's text, so it is never replaced.
fn set(
    table: &mut dyn TableLike,
    key: &'static str,
    value: Value,
    after: &[&str],
    added: &mut usize,
) -> Result<bool, EditError> {
    match table.get_mut(key) {
        Some(Item::Value(old)) if same(old, &value) => return Ok(false),
        Some(Item::Value(old)) => {
            let decor = old.decor().clone();
            *old = value;
            *old.decor_mut() = decor;
        }
        Some(Item::None) | None => {
            let behind = table
                .iter()
                .enumerate()
                .filter(|(_, (k, _))| after.contains(k))
                .map(|(i, _)| i + 1)
                .max();
            match behind {
                Some(index) => insert_at(table, index, key, Item::Value(value)),
                None => {
                    insert_at(table, *added, key, Item::Value(value));
                    *added += 1;
                }
            }
        }
        Some(Item::Table(_) | Item::ArrayOfTables(_)) => return Err(EditError::NotAValue { key }),
    }
    Ok(true)
}

/// Whether `old` holds the value of `new`, whatever its quotes.
fn same(old: &Value, new: &Value) -> bool {
    match (new.as_str(), new.as_bool()) {
        (Some(text), _) => old.as_str() == Some(text),
        (None, Some(on)) => old.as_bool() == Some(on),
        (None, None) => false,
    }
}

/// Inserts `key` as the entry number `index` of `table`. toml_edit adds a
/// new key at the end, so the entries from `index` on are taken out and
/// put back after it, each with its own decor.
fn insert_at(table: &mut dyn TableLike, index: usize, key: &str, item: Item) {
    let names: Vec<String> = table
        .iter()
        .skip(index)
        .map(|(k, _)| k.to_owned())
        .collect();
    let mut after = Vec::with_capacity(names.len());
    for name in &names {
        let Some(decorated) = table.key(name).cloned() else {
            continue;
        };
        if let Some(old) = table.remove(name) {
            after.push((decorated, old));
        }
    }
    table.insert(key, item);
    for (decorated, old) in after {
        match table.entry_format(&decorated) {
            toml_edit::Entry::Vacant(entry) => {
                entry.insert(old);
            }
            toml_edit::Entry::Occupied(mut entry) => {
                entry.insert(old);
            }
        }
    }
}

/// Removes the value `key` of the section `section` of `doc`, and tells
/// whether it was there. toml_edit keeps the comment and blank lines
/// above a key in the prefix of that key, and they are the user's text:
/// they move to the next value of the section, else to the next table
/// header, else to the end text of the document. An inline section has no
/// such lines.
fn remove_key(doc: &mut DocumentMut, section: &str, key: &str) -> bool {
    let Some(item) = doc.get_mut(section) else {
        return false;
    };
    let Some(table) = item.as_table_mut() else {
        return item
            .as_table_like_mut()
            .is_some_and(|t| t.remove(key).is_some());
    };
    let Some(lines) = table
        .key(key)
        .map(|k| raw(k.leaf_decor().prefix()).to_owned())
    else {
        return false;
    };
    let next = table
        .iter()
        .filter(|(_, item)| item.is_value())
        .map(|(k, _)| k.to_owned())
        .skip_while(|k| k != key)
        .nth(1);
    let position = table.position();
    table.remove(key);
    if lines.is_empty() {
        return true;
    }
    if let Some(next) = next
        && let Some(mut next_key) = table.key_mut(&next)
    {
        let decor = next_key.leaf_decor_mut();
        let joined = format!("{lines}{}", raw(decor.prefix()));
        decor.set_prefix(joined);
        return true;
    }
    let header = position.and_then(|at| {
        let mut later = Vec::new();
        positions(doc.as_table(), &mut later);
        later.into_iter().filter(|p| *p > at).min()
    });
    match header.and_then(|at| table_at(doc.as_table_mut(), at)) {
        Some(table) => {
            let joined = format!("{lines}{}", raw(table.decor().prefix()));
            table.decor_mut().set_prefix(joined);
        }
        None => {
            let joined = format!("{lines}{}", doc.trailing().as_str().unwrap_or_default());
            doc.set_trailing(joined);
        }
    }
    true
}

/// The text of a part of a decor, empty when it is unset.
fn raw(part: Option<&toml_edit::RawString>) -> &str {
    part.and_then(toml_edit::RawString::as_str)
        .unwrap_or_default()
}

/// The positions of the headers of every table under `table`.
fn positions(table: &Table, out: &mut Vec<isize>) {
    for (_, item) in table.iter() {
        if let Item::Table(child) = item {
            out.extend(child.position());
            positions(child, out);
        }
    }
}

/// The table under `table` whose header is at `position`.
fn table_at(table: &mut Table, position: isize) -> Option<&mut Table> {
    for (_, item) in table.iter_mut() {
        if let Item::Table(child) = item {
            if child.position() == Some(position) {
                return Some(child);
            }
            if let Some(found) = table_at(child, position) {
                return Some(found);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests;
