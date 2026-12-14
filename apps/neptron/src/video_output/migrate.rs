use std::io;
use std::path::PathBuf;

use neptron_settings::{DISPLAY_OUTPUT, Schema, StorageError, Value};
use neptron_ui::snapshot::NoticeKind;

use crate::boot_file::{FILE_NAME, FileRead, Inbox, InboxState, PI_DAC_NONE, decide_inbox};

use super::edit::{MonitorEdit, VideoEdit};
use super::facts::MachineFacts;
use super::refusal::OUTPUT_KEY;
use super::section::{OLD_SECTION, PI_DAC_NAME, SECTION, checked, parse_section};
use super::validate::Notice;
use super::write::WriteError;

/// What the start read before the migration.
#[derive(Debug, Clone, Copy)]
pub struct MigrationInput<'a> {
    /// `neptron.toml` as the start read it.
    pub file: &'a FileRead,
    /// The stored inbox fingerprint and the 0.1 hash.
    pub inbox: InboxState<'a>,
    /// `display.output` of `global.toml`, or `None` when it is unset.
    pub global_output: Option<&'a str>,
    /// The machine, for the check of `[video]` that the start makes.
    pub facts: &'a MachineFacts,
}

/// What the migration does, decided before any write.
#[derive(Debug, Clone, PartialEq)]
pub struct MigrationPlan {
    /// The inbox: the values to copy and the fingerprint to store.
    pub inbox: Inbox,
    /// The write of `[video] output`, when an old place holds the choice.
    pub write: Option<VideoEdit>,
    /// True to unset `display.output` of `global.toml`: after the write,
    /// or at once when there is no write.
    pub unset_global: bool,
    /// The choice of this start.
    pub this_start: ThisStart,
    /// The notices of the old keys.
    pub notices: Vec<Notice>,
}

/// Where this start takes its choice from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThisStart {
    /// The `[video]` section of the file, which gives `auto` when it has
    /// no output or an error.
    File,
    /// This value of `output`, from an old place. It holds also when the
    /// write of the file fails.
    Value(String),
}

/// Why an effect of the migration failed.
#[derive(Debug, thiserror::Error)]
pub enum MigrationError {
    /// `global.toml` cannot be changed.
    #[error("cannot change global.toml: {0}")]
    Settings(#[source] StorageError),
    /// The inbox fingerprint cannot be stored.
    #[error("cannot store {}: {source}", path.display())]
    Fingerprint {
        /// The fingerprint file.
        path: PathBuf,
        /// The error of the write.
        #[source]
        source: io::Error,
    },
    /// `neptron.toml` cannot be written. It holds its old text.
    #[error(transparent)]
    File(#[from] WriteError),
}

/// The effects of the migration, so that a test can cut it at any step.
pub trait MigrationIo {
    /// Copies the inbox values into `global.toml`.
    ///
    /// # Errors
    ///
    /// [`MigrationError::Settings`].
    fn copy_inbox(&mut self, changes: &[(&'static str, Value)]) -> Result<(), MigrationError>;

    /// Stores the inbox fingerprint.
    ///
    /// # Errors
    ///
    /// [`MigrationError::Fingerprint`].
    fn store_fingerprint(&mut self, fingerprint: &str) -> Result<(), MigrationError>;

    /// Writes `edit` into `neptron.toml` and returns its new text.
    ///
    /// # Errors
    ///
    /// [`MigrationError::File`]. The file then holds its old text.
    fn write_file(&mut self, edit: &VideoEdit) -> Result<String, MigrationError>;

    /// Unsets `display.output` in `global.toml`.
    ///
    /// # Errors
    ///
    /// [`MigrationError::Settings`].
    fn unset_global_output(&mut self) -> Result<(), MigrationError>;
}

/// What the migration did, for the start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Migrated {
    /// The choice of this start.
    pub this_start: ThisStart,
    /// The notices for the player.
    pub notices: Vec<Notice>,
    /// Lines for the log.
    pub log: Vec<String>,
}

/// Decides the migration of the output of 0.1 into `[video] output`.
///
/// - A file that does not parse, cannot be read or is not text stops it:
///   nothing is written, and this start uses `auto` through the file.
/// - An empty file, or one of white space only, is a missing file:
///   nothing is written, and `display.output` of `global.toml` is the
///   choice of this start.
/// - The inbox runs first and says whether the file is newer than
///   `global.toml`.
/// - `[video] output` wins, and the old places are not read. A
///   `display.output` in `global.toml`, left by a cut or copied by the
///   inbox of this start, is unset.
/// - Else `[display] output`, when the file is newer or `display.output`
///   of `global.toml` is unset, or else `display.output` of
///   `global.toml`, is written to `[video] output`, and `[display]
///   output` is removed. Then `display.output` is unset.
/// - Else `display.output` of `global.toml`, when it is not `auto`, is
///   written to `[video] output` when the file exists. An `auto` there
///   is unset with no write.
/// - An error in `[video]`, as the start sees it, moves nothing: this
///   start uses `auto`. A write never touches `monitor`.
pub fn plan(schema: &Schema, input: &MigrationInput<'_>) -> MigrationPlan {
    let inbox = decide_inbox(schema, input.file, input.inbox);
    let nothing = |inbox: Inbox, this_start: ThisStart| MigrationPlan {
        inbox,
        write: None,
        unset_global: false,
        this_start,
        notices: Vec::new(),
    };
    // A cut in the rename can leave the file empty: it is a missing file,
    // and the migration writes nothing into it.
    let missing = match input.file {
        FileRead::Missing => true,
        FileRead::Read(bytes) => std::str::from_utf8(bytes).is_ok_and(super::write::blank),
        FileRead::Unreadable { .. } | FileRead::TooLarge { .. } => false,
    };
    if missing {
        let this_start = input
            .global_output
            .map_or(ThisStart::File, |v| ThisStart::Value(v.to_owned()));
        return nothing(inbox, this_start);
    }
    let text = match input.file {
        FileRead::Read(bytes) => std::str::from_utf8(bytes).ok(),
        FileRead::Missing | FileRead::Unreadable { .. } | FileRead::TooLarge { .. } => None,
    };
    let Some(Ok(section)) = text.map(parse_section) else {
        return nothing(inbox, ThisStart::File);
    };
    // A section that the start refuses is the user's text to fix: moving
    // a value into it would hide the error and could change the user's
    // keys.
    if checked(&section, input.facts).is_err() {
        return nothing(inbox, ThisStart::File);
    }
    let mut notices = Vec::new();
    if let Some(pi_dac) = &section.pi_dac
        && pi_dac.value.as_deref() != Some(PI_DAC_NONE)
    {
        notices.push(Notice {
            kind: NoticeKind::Info,
            text: format!(
                "{FILE_NAME}, line {}: [{OLD_SECTION}] {PI_DAC_NAME} is replaced by [{SECTION}] {OUTPUT_KEY}. It is ignored.",
                pi_dac.line
            ),
        });
    }
    let old = section.old_output.as_ref().and_then(|o| o.value.clone());
    // The inbox of this start copies [display] output into global.toml
    // when the file is fresh, so the unset must follow the copy too.
    let set_in_global =
        input.global_output.is_some() || inbox.changes.iter().any(|(k, _)| *k == DISPLAY_OUTPUT);
    let (write, unset_global, this_start) = if section.output.is_some() {
        (None, set_in_global, ThisStart::File)
    } else if let Some(old) = old {
        // An unset display.output is not newer than the file: a completed
        // migration leaves it unset, so a later [display] output of the
        // user wins.
        let value = match input.global_output {
            Some(global) if !inbox.fresh => global.to_owned(),
            _ => old,
        };
        let edit = VideoEdit {
            output: Some(value.clone()),
            monitor: MonitorEdit::Keep,
            remove_old_output: true,
            interlace: None,
        };
        (Some(edit), true, ThisStart::Value(value))
    } else if let Some(global) = input.global_output.filter(|g| *g != super::AUTO) {
        let edit = VideoEdit {
            output: Some(global.to_owned()),
            monitor: MonitorEdit::Keep,
            remove_old_output: false,
            interlace: None,
        };
        (Some(edit), true, ThisStart::Value(global.to_owned()))
    } else {
        (None, set_in_global, ThisStart::File)
    };
    MigrationPlan {
        inbox,
        write,
        unset_global,
        this_start,
        notices,
    }
}

/// Carries out `plan` in a fixed order: the inbox copy, its fingerprint,
/// the write of the file, and the unset of `display.output`. Each state
/// that a cut leaves reads correctly at the next start: the file is
/// written only after the inbox is current, so the changed file starts
/// no new import over newer menu values, and the old place in
/// `global.toml` is cleared only after the file holds the choice.
pub fn execute(plan: MigrationPlan, io: &mut dyn MigrationIo) -> Migrated {
    let MigrationPlan {
        inbox,
        write,
        unset_global,
        this_start,
        mut notices,
    } = plan;
    let mut log = inbox.log;
    for problem in inbox.problems {
        log.push(problem.clone());
        notices.push(Notice {
            kind: NoticeKind::Warning,
            text: problem,
        });
    }
    // A fingerprint to store means that the stored marks are not current
    // yet: a write of the file before the store would start a new import.
    let mut inbox_current = !inbox.fresh && inbox.fingerprint.is_none();
    if inbox.fresh || inbox.fingerprint.is_some() {
        let copied = if inbox.changes.is_empty() {
            Ok(())
        } else {
            io.copy_inbox(&inbox.changes)
        };
        match copied {
            Ok(()) => {
                if let Some(fingerprint) = &inbox.fingerprint {
                    match io.store_fingerprint(fingerprint) {
                        Ok(()) => inbox_current = true,
                        Err(e) => log.push(format!(
                            "the inbox fingerprint is not stored ({e}); the next start copies {FILE_NAME} again"
                        )),
                    }
                }
            }
            Err(e) => notices.push(Notice {
                kind: NoticeKind::Warning,
                text: format!(
                    "The settings of {FILE_NAME} are not copied ({e}). The next start tries again."
                ),
            }),
        }
    }
    let written = match &write {
        None => true,
        Some(_) if !inbox_current => {
            log.push(format!(
                "{FILE_NAME} is not written while its values are not imported; this start uses the old place, and the next start tries again"
            ));
            false
        }
        Some(edit) => match io.write_file(edit) {
            Ok(_) => {
                log.push(format!(
                    "{FILE_NAME}: [{SECTION}] {OUTPUT_KEY} = \"{}\" is written from the old place",
                    edit.output.as_deref().unwrap_or_default()
                ));
                true
            }
            Err(e) => {
                log.push(format!(
                    "{FILE_NAME} is not written ({e}); this start uses the old place, and the next start tries again"
                ));
                false
            }
        },
    };
    if unset_global && written {
        match io.unset_global_output() {
            Ok(()) => log.push("display.output is unset in global.toml".to_owned()),
            Err(e) => log.push(format!(
                "display.output is not unset in global.toml ({e}); the next start tries again"
            )),
        }
    }
    Migrated {
        this_start,
        notices,
        log,
    }
}

mod files;

pub use files::{FilesIo, migrate};

#[cfg(test)]
mod tests;
