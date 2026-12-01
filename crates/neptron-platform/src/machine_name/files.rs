//! The two files of the machine name: the stored automatic name on the
//! state partition, and the run file that the boot writes for the
//! frontend. Both have a version and only grow.

use std::fmt::Write;

use serde::Deserialize;
use thiserror::Error;

use super::{MachineName, NameSource, check_name};

/// The version of both files that this build reads and writes.
pub const MACHINE_NAME_FILE_VERSION: u32 = 1;

/// The longest `refused` value that the run file keeps, in bytes.
const REFUSED_MAX_BYTES: usize = 63;

/// `/state/machine-name.toml`: the automatic name, made once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredName {
    /// The automatic name.
    pub automatic: MachineName,
    /// The input that gave it.
    pub source: NameSource,
    /// 32 hex digits for `/etc/machine-id`.
    pub machine_id: String,
}

/// `/run/neptron/name.toml`: what the boot decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameRecord {
    /// The name in use.
    pub name: MachineName,
    /// The automatic name of this machine.
    pub automatic: MachineName,
    /// The input of the automatic name.
    pub source: NameSource,
    /// True only at the boot that gave a machine with the old fixed name
    /// its new name.
    pub new_name: bool,
    /// The custom name of the setting that failed the check, cut to 63
    /// bytes.
    pub refused: Option<String>,
}

/// Why a name file cannot be used.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum NameFileError {
    /// The text is not TOML, or a field is missing or has the wrong type.
    #[error("the name file does not parse: {reason}")]
    Parse {
        /// The parser's message.
        reason: String,
    },
    /// The file has another version.
    #[error(
        "the name file has version {found}; this build reads version {MACHINE_NAME_FILE_VERSION}"
    )]
    Version {
        /// The version of the file.
        found: u32,
    },
    /// A name of the file fails the check.
    #[error("the name file holds the name {name:?}, which is not valid")]
    Name {
        /// The name.
        name: String,
    },
    /// The source key is not known.
    #[error("the name file holds the source {source_key:?}, which is not known")]
    Source {
        /// The key.
        source_key: String,
    },
    /// The machine id is not 32 lower-case hex digits.
    #[error("the name file holds the machine id {id:?}, which is not 32 hex digits")]
    MachineId {
        /// The id.
        id: String,
    },
}

/// The fields after the version, which [`check_version`] reads first.
#[derive(Deserialize)]
struct StoredFile {
    automatic: String,
    source: String,
    machine_id: String,
}

#[derive(Deserialize)]
struct RecordFile {
    name: String,
    automatic: String,
    source: String,
    #[serde(default)]
    new_name: bool,
    #[serde(default)]
    refused: Option<String>,
}

/// Parses the text of `/state/machine-name.toml`.
///
/// # Errors
///
/// A text that does not parse, another version, or a field that fails its
/// check.
pub fn parse_stored_name(text: &str) -> Result<StoredName, NameFileError> {
    check_version(text)?;
    let file: StoredFile = toml::from_str(text).map_err(parse_error)?;
    let id = file.machine_id;
    if id.len() != 32
        || !id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(NameFileError::MachineId { id });
    }
    Ok(StoredName {
        automatic: name(&file.automatic)?,
        source: source(&file.source)?,
        machine_id: id,
    })
}

/// Parses the text of `/run/neptron/name.toml`.
///
/// # Errors
///
/// A text that does not parse, another version, or a field that fails its
/// check.
pub fn parse_name_record(text: &str) -> Result<NameRecord, NameFileError> {
    check_version(text)?;
    let file: RecordFile = toml::from_str(text).map_err(parse_error)?;
    Ok(NameRecord {
        name: name(&file.name)?,
        automatic: name(&file.automatic)?,
        source: source(&file.source)?,
        new_name: file.new_name,
        refused: file.refused,
    })
}

impl StoredName {
    /// The text of the file.
    pub fn to_text(&self) -> String {
        format!(
            "version = {MACHINE_NAME_FILE_VERSION}\nautomatic = {}\nsource = {}\nmachine_id = {}\n",
            quoted(self.automatic.as_str()),
            quoted(self.source.key()),
            quoted(&self.machine_id),
        )
    }
}

impl NameRecord {
    /// The text of the file. `refused` is cut to 63 bytes on a character
    /// boundary.
    pub fn to_text(&self) -> String {
        let mut text = format!(
            "version = {MACHINE_NAME_FILE_VERSION}\nname = {}\nautomatic = {}\nsource = {}\nnew_name = {}\n",
            quoted(self.name.as_str()),
            quoted(self.automatic.as_str()),
            quoted(self.source.key()),
            self.new_name,
        );
        if let Some(refused) = &self.refused {
            text.push_str(&format!("refused = {}\n", quoted(&cut(refused))));
        }
        text
    }
}

/// The version is read first, so a later version with other fields gives
/// a version error and not a parse error.
fn check_version(text: &str) -> Result<(), NameFileError> {
    let table: toml::Table = toml::from_str(text).map_err(parse_error)?;
    let found = table
        .get("version")
        .and_then(toml::Value::as_integer)
        .ok_or_else(|| NameFileError::Parse {
            reason: "no integer version".to_owned(),
        })?;
    match u32::try_from(found) {
        Ok(MACHINE_NAME_FILE_VERSION) => Ok(()),
        Ok(found) => Err(NameFileError::Version { found }),
        Err(_) => Err(NameFileError::Parse {
            reason: format!("the version {found} is out of range"),
        }),
    }
}

fn parse_error(e: toml::de::Error) -> NameFileError {
    NameFileError::Parse {
        reason: e.message().to_owned(),
    }
}

fn name(text: &str) -> Result<MachineName, NameFileError> {
    check_name(text).map_err(|_| NameFileError::Name {
        name: text.to_owned(),
    })
}

fn source(key: &str) -> Result<NameSource, NameFileError> {
    NameSource::from_key(key).ok_or_else(|| NameFileError::Source {
        source_key: key.to_owned(),
    })
}

/// `text` as a TOML basic string. The crate has the parser of `toml` but
/// not its writer, and these files hold a few strings.
fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => {
                // Writing to a String cannot fail.
                let _ = write!(out, "\\u{:04X}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn cut(text: &str) -> String {
    let mut end = text.len().min(REFUSED_MAX_BYTES);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored() -> StoredName {
        StoredName {
            automatic: check_name("neptron-7f3a").unwrap(),
            source: NameSource::PiSerial,
            machine_id: "0123456789abcdef0123456789abcdef".to_owned(),
        }
    }

    fn record() -> NameRecord {
        NameRecord {
            name: check_name("neptron-den").unwrap(),
            automatic: check_name("neptron-7f3a").unwrap(),
            source: NameSource::WiredPort,
            new_name: true,
            refused: None,
        }
    }

    #[test]
    fn the_stored_name_goes_through_its_text() {
        let text = stored().to_text();
        assert!(text.starts_with("version = 1\n"), "{text}");
        assert_eq!(parse_stored_name(&text), Ok(stored()));
    }

    #[test]
    fn the_record_goes_through_its_text_with_and_without_a_refused_name() {
        let text = record().to_text();
        assert!(!text.contains("refused"), "{text}");
        assert_eq!(parse_name_record(&text), Ok(record()));
        let refused = NameRecord {
            refused: Some("Living Room".to_owned()),
            ..record()
        };
        assert_eq!(parse_name_record(&refused.to_text()), Ok(refused));
    }

    #[test]
    fn a_refused_value_with_quotes_and_control_characters_goes_through() {
        let odd = NameRecord {
            refused: Some("a\"b\\c\nd\u{7f}".to_owned()),
            ..record()
        };
        assert_eq!(parse_name_record(&odd.to_text()), Ok(odd));
    }

    #[test]
    fn a_long_refused_value_is_cut_on_a_character_boundary() {
        let long = NameRecord {
            refused: Some("é".repeat(40)),
            ..record()
        };
        let back = parse_name_record(&long.to_text()).unwrap();
        assert_eq!(back.refused, Some("é".repeat(31)));
    }

    #[test]
    fn a_damaged_or_other_file_is_refused() {
        assert_eq!(
            parse_stored_name("version = 2\nother = 1\n"),
            Err(NameFileError::Version { found: 2 })
        );
        assert!(matches!(
            parse_stored_name("not toml ["),
            Err(NameFileError::Parse { .. })
        ));
        assert!(matches!(
            parse_stored_name(""),
            Err(NameFileError::Parse { .. })
        ));
        assert!(matches!(
            parse_stored_name("version = 1\nautomatic = \"x\"\n"),
            Err(NameFileError::Parse { .. })
        ));
        let good = stored().to_text();
        assert!(matches!(
            parse_stored_name(&good.replace("neptron-7f3a", "Neptron")),
            Err(NameFileError::Name { .. })
        ));
        assert!(matches!(
            parse_stored_name(&good.replace("pi-serial", "mac")),
            Err(NameFileError::Source { .. })
        ));
        assert!(matches!(
            parse_stored_name(&good.replace("0123456789abcdef0123456789abcdef", "0123")),
            Err(NameFileError::MachineId { .. })
        ));
        assert!(matches!(
            parse_name_record(&record().to_text().replace("neptron-den", "-den")),
            Err(NameFileError::Name { .. })
        ));
    }
}
