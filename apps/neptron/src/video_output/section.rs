use toml_edit::{Document, Item, Key, TableLike};

use crate::boot_file::{FILE_NAME, FileRead};

use super::board::MonitorAnswer;
use super::choice::VideoChoice;
use super::facts::MachineFacts;
use super::refusal::{OUTPUT_KEY, Reason, Refusal};
use super::validate::{Applied, Notice, applied_auto, validate};
use neptron_ui::snapshot::NoticeKind;

/// The section of `neptron.toml` that holds the video output.
pub const SECTION: &str = "video";

/// The key of the monitor answer in [`SECTION`].
pub const MONITOR_KEY: &str = "monitor";

/// The key of the table of the custom values in [`SECTION`].
pub const CUSTOM_KEY: &str = "custom";

/// The key of the interlace switch of a board in [`SECTION`]: `true` or
/// `false`, `true` when the line is missing.
pub const INTERLACE_KEY: &str = "interlace";

/// The keys of [`SECTION`], in the order of the error text.
pub const SECTION_KEYS: [&str; 4] = [OUTPUT_KEY, MONITOR_KEY, CUSTOM_KEY, INTERLACE_KEY];

/// The section of the 0.1 key of the output, `[display] output`.
pub const OLD_SECTION: &str = "display";

/// The name of the 0.1 key of a GPIO DAC in [`OLD_SECTION`].
pub const PI_DAC_NAME: &str = "pi_dac";

/// The end of every notice of an error in [`SECTION`].
const AUTO_END: &str = "The video output is auto.";

/// The `[video]` section as the file writes it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Section {
    /// `output`, with its line.
    pub output: Option<Located>,
    /// `monitor`, with its line.
    pub monitor: Option<Located>,
    /// `interlace`, with its line: the value, or `None` for a value that
    /// is not `true` or `false`.
    pub interlace: Option<(Option<bool>, usize)>,
    /// The 0.1 key `[display] output`, when the file has it.
    pub old_output: Option<OldKey>,
    /// The 0.1 key `[display] pi_dac`, when the file has it.
    pub pi_dac: Option<OldKey>,
}

/// A key of 0.1 that the file still has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OldKey {
    /// Its text value, or `None` when it is not text.
    pub value: Option<String>,
    /// The line of the key.
    pub line: usize,
}

/// A text value of the file and the line of its key, counted from 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Located {
    /// The value.
    pub value: String,
    /// The line of the key.
    pub line: usize,
}

/// Why the `[video]` section cannot be read. Each error gives `auto`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SectionError {
    /// The file is not valid TOML.
    #[error("{FILE_NAME} does not parse ({}). {AUTO_END}", at_line(*.line, message))]
    Unparseable {
        /// The line of the error, when the parser gives one.
        line: Option<usize>,
        /// The message of the parser.
        message: String,
    },
    /// `video` is a value or a list, not a section.
    #[error(
        "{FILE_NAME}, line {line}: {SECTION} must be a section, written [{SECTION}]. {AUTO_END}"
    )]
    NotASection {
        /// The line of the key.
        line: usize,
    },
    /// A key that the section does not have.
    #[error("{FILE_NAME}, line {line}: [{SECTION}] {} is not a key. Allowed: {}. {AUTO_END}", key.escape_debug(), SECTION_KEYS.join(", "))]
    UnknownKey {
        /// The line of the key.
        line: usize,
        /// The key as written.
        key: String,
    },
    /// A value that is not a string.
    #[error(
        "{FILE_NAME}, line {line}: [{SECTION}] {key} must be text in quotes, such as \"{}\". {AUTO_END}",
        example(key)
    )]
    NotText {
        /// The line of the key.
        line: usize,
        /// The key.
        key: &'static str,
    },
}

/// What the start uses: the applied form, and the notices of the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartChoice {
    /// The applied form of the choice of the file, or of `auto` when the
    /// file has an error.
    pub applied: Applied,
    /// The notices: the error of the file (Warning), or the notices of a
    /// valid choice, and the old place of the key (Info).
    pub notices: Vec<Notice>,
}

/// Reads the `[video]` section of the text of `neptron.toml`. A text with
/// no section, or a section with no `output`, has no value: that means
/// `auto`.
///
/// # Errors
///
/// [`SectionError`]: the text does not parse, or the section has a key
/// that it does not know or a value that is not text. The first error in
/// file order counts.
pub fn parse_section(text: &str) -> Result<Section, SectionError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let lines = Lines(text);
    let doc = Document::parse(text).map_err(|err| SectionError::Unparseable {
        line: err.span().map(|s| lines.line(s.start)),
        message: err.message().trim().to_owned(),
    })?;
    let root = doc.as_table();
    let old = root.get(OLD_SECTION).and_then(Item::as_table_like);
    let mut section = Section {
        old_output: old.and_then(|t| old_key(t, OUTPUT_KEY, &lines)),
        pi_dac: old.and_then(|t| old_key(t, PI_DAC_NAME, &lines)),
        ..Section::default()
    };
    let Some((key, item)) = root.get_key_value(SECTION) else {
        return Ok(section);
    };
    let Some(table) = item.as_table_like() else {
        return Err(SectionError::NotASection {
            line: lines.of_key(key),
        });
    };
    for (name, item) in table.iter() {
        let line = table
            .get_key_value(name)
            .map_or(1, |(key, _)| lines.of_key(key));
        let slot = match name {
            OUTPUT_KEY => &mut section.output,
            MONITOR_KEY => &mut section.monitor,
            // The custom values are read only with `output = "custom"`.
            // With any other output the table stays, so the user keeps
            // the values for later.
            CUSTOM_KEY => continue,
            INTERLACE_KEY => {
                section.interlace = Some((item.as_bool(), line));
                continue;
            }
            _ => {
                return Err(SectionError::UnknownKey {
                    line,
                    key: name.to_owned(),
                });
            }
        };
        let key = if name == OUTPUT_KEY {
            OUTPUT_KEY
        } else {
            MONITOR_KEY
        };
        let Some(value) = item.as_str() else {
            return Err(SectionError::NotText { line, key });
        };
        *slot = Some(Located {
            value: value.to_owned(),
            line,
        });
    }
    Ok(section)
}

/// The choice of the start from the file as the start read it, checked
/// against `facts`. Every error gives `auto` and one Warning notice that
/// names the line, the key and the allowed values. A file that is missing
/// or cannot be read gives `auto` with no notice of its own: the import of
/// the file reports it. Each `auto` keeps the notices of the HAT.
pub fn choose(file: &FileRead, facts: &MachineFacts) -> StartChoice {
    let text = match file {
        FileRead::Read(bytes) => std::str::from_utf8(bytes).ok(),
        FileRead::Missing | FileRead::Unreadable { .. } | FileRead::TooLarge { .. } => None,
    };
    let Some(text) = text else {
        return start_auto(Vec::new(), facts);
    };
    let section = match parse_section(text) {
        Ok(section) => section,
        Err(e) => return start_auto(vec![warning(e.to_string())], facts),
    };
    let mut notices = Vec::new();
    if let (Some(OldKey { line, .. }), Some(_)) = (&section.old_output, &section.output) {
        notices.push(Notice {
            kind: NoticeKind::Info,
            text: format!(
                "{FILE_NAME}, line {line}: [{OLD_SECTION}] {OUTPUT_KEY} is the old place of this key. [{SECTION}] {OUTPUT_KEY} is used."
            ),
        });
    }
    match checked(&section, facts) {
        Ok(mut applied) => {
            if let Some(notice) = apply_interlace(&mut applied, section.interlace) {
                notices.insert(0, notice);
            }
            let mut all = applied.notices.clone();
            all.extend(notices);
            StartChoice {
                applied,
                notices: all,
            }
        }
        Err(text) => {
            notices.insert(0, warning(text));
            start_auto(notices, facts)
        }
    }
}

/// The start choice of `auto` with `notices`, then the notices of `auto`
/// itself (the HAT that the firmware found).
pub fn start_auto(mut notices: Vec<Notice>, facts: &MachineFacts) -> StartChoice {
    let applied = applied_auto(facts);
    notices.extend(applied.notices.iter().cloned());
    StartChoice { applied, notices }
}

/// The applied form of a section that parsed, or the text of its error.
/// A board takes the `monitor` line; any other output refuses it. An
/// error of the answer names the line of `monitor`, any other error the
/// line of `output`. A board on a machine that is not a Raspberry Pi gets
/// that refusal before any check of its answer.
pub(super) fn checked(section: &Section, facts: &MachineFacts) -> Result<Applied, String> {
    let Some(Located { value, line }) = &section.output else {
        return match &section.monitor {
            Some(monitor) => Err(monitor_only_for_boards(monitor, &VideoChoice::Auto)),
            None => Ok(applied_auto(facts)),
        };
    };
    let at = |line: usize, text: String| format!("{FILE_NAME}, line {line}: {text} {AUTO_END}");
    let mut choice = VideoChoice::parse(value).map_err(|r| at(*line, r.to_string()))?;
    let refused = |r: Refusal| {
        let line = match (r.key, &section.monitor) {
            (MONITOR_KEY, Some(monitor)) => monitor.line,
            _ => *line,
        };
        at(line, r.to_string())
    };
    if matches!(choice, VideoChoice::Board { .. }) && !facts.model.is_pi() {
        return validate(&choice, facts).map_err(refused);
    }
    match (&mut choice, &section.monitor) {
        (VideoChoice::Board { board, monitor }, Some(located)) => {
            let Some(answer) = MonitorAnswer::parse(&located.value) else {
                let refusal = Refusal {
                    key: MONITOR_KEY,
                    value: located.value.clone(),
                    reason: Reason::MonitorNotAllowed { board: *board },
                    allowed: board
                        .preset()
                        .answers
                        .iter()
                        .map(|a| a.value().to_owned())
                        .collect(),
                };
                return Err(at(located.line, refusal.to_string()));
            };
            *monitor = Some(answer);
        }
        (VideoChoice::Board { .. }, None) => {}
        (_, Some(located)) => {
            validate(&choice, facts).map_err(refused)?;
            return Err(monitor_only_for_boards(located, &choice));
        }
        (_, None) => {}
    }
    validate(&choice, facts).map_err(refused)
}

/// The notice of an `interlace` value that is not `true` or `false`.
/// The value is then `true`, the default.
pub fn interlace_notice(line: usize) -> String {
    format!(
        "{FILE_NAME}, line {line}: [{SECTION}] {INTERLACE_KEY} must be true or false, with no quotes. Interlace stays on."
    )
}

/// Sets the interlace of a board choice from the `interlace` line:
/// `false` takes every interlaced mode away. The line changes nothing for
/// a choice that is not a board. A value that is not `true` or `false`
/// leaves the default, `true`, and gives a Warning.
fn apply_interlace(applied: &mut Applied, line: Option<(Option<bool>, usize)>) -> Option<Notice> {
    let (value, line) = line?;
    let Some(on) = value else {
        return Some(warning(interlace_notice(line)));
    };
    if matches!(applied.choice, VideoChoice::Board { .. }) {
        applied.interlace &= on;
    }
    None
}

/// The error of a `monitor` line with an output that is not a board.
fn monitor_only_for_boards(monitor: &Located, choice: &VideoChoice) -> String {
    format!(
        "{FILE_NAME}, line {}: {MONITOR_KEY} = \"{}\" is not allowed with {OUTPUT_KEY} = \"{choice}\". {MONITOR_KEY} is only for an RGB board. {AUTO_END}",
        monitor.line,
        monitor.value.escape_debug(),
    )
}

fn warning(text: String) -> Notice {
    Notice {
        kind: NoticeKind::Warning,
        text,
    }
}

/// The key `name` of an old section.
fn old_key(table: &dyn TableLike, name: &str, lines: &Lines<'_>) -> Option<OldKey> {
    let (key, item) = table.get_key_value(name)?;
    Some(OldKey {
        value: item.as_str().map(str::to_owned),
        line: lines.of_key(key),
    })
}

/// The example value of a key in the error text.
fn example(key: &str) -> &'static str {
    if key == MONITOR_KEY { "15khz" } else { "auto" }
}

fn at_line(line: Option<usize>, message: &str) -> String {
    match line {
        Some(line) => format!("line {line}: {message}"),
        None => message.to_owned(),
    }
}

/// The lines of a text, for the line of a byte offset.
struct Lines<'a>(&'a str);

/// The line of a byte offset of `text`, counted from 1.
pub(super) fn line_of(text: &str, offset: usize) -> usize {
    1 + text.bytes().take(offset).filter(|b| *b == b'\n').count()
}

impl Lines<'_> {
    /// The line of a byte offset, counted from 1.
    fn line(&self, offset: usize) -> usize {
        line_of(self.0, offset)
    }

    /// The line of a key, or 1 when the parser kept no place for it.
    fn of_key(&self, key: &Key) -> usize {
        key.span().map_or(1, |s| self.line(s.start))
    }
}

#[cfg(test)]
mod tests;
