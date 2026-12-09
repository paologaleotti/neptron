use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use crate::boot_file::{FILE_NAME, MAX_FILE_BYTES};
use crate::boot_write::{self, BootWriteError, Remount, Session};

use super::edit::{EditError, VideoEdit, edit};

/// The temporary file of a write of `neptron.toml`.
pub const FILE_TEMP: &str = "neptron.toml.tmp";

/// The copy of `neptron.toml` as it was before the last NEPTRON write.
pub const BAK_FILE: &str = "neptron.toml.bak";

/// The temporary file of a write of [`BAK_FILE`].
pub const BAK_TEMP: &str = "neptron.toml.bak.tmp";

/// What a write did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    /// What happened to the file.
    pub change: FileChange,
    /// The text of the file now.
    pub text: String,
    /// Lines for the log: a folder that did not sync, a partition that
    /// stays writable, a template that could not be used.
    pub log: Vec<String>,
}

/// What happened to `neptron.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileChange {
    /// The file has the keys already: no write.
    Unchanged,
    /// The file is written, and the old text is in [`BAK_FILE`].
    Written,
    /// There was no file: it is made from the template.
    Created,
    /// The recovery left the file as it is: a missing file, or a file with
    /// an error, gives `auto` already.
    Kept,
}

/// Why `neptron.toml` was not written. The file then holds its old text.
#[derive(Debug, thiserror::Error)]
pub enum WriteError {
    /// The boot partition is not there, holds a leftover, or cannot be
    /// made writable.
    #[error(transparent)]
    Boot(#[from] BootWriteError),
    /// The file cannot be read, so it cannot be edited.
    #[error("cannot read {}: {source}", path.display())]
    Read {
        /// The file.
        path: PathBuf,
        /// The error of the read.
        source: io::Error,
    },
    /// The file is larger than [`MAX_FILE_BYTES`] or is not UTF-8 text.
    #[error("{} is not a settings file: {reason}", path.display())]
    NotText {
        /// The file.
        path: PathBuf,
        /// Why.
        reason: String,
    },
    /// The text of the file cannot be edited.
    #[error(transparent)]
    Edit(#[from] EditError),
    /// The copy to [`BAK_FILE`] failed, so the file is not written.
    #[error("cannot copy {FILE_NAME} to {}: {source}", path.display())]
    Backup {
        /// The copy.
        path: PathBuf,
        /// The error of the write.
        source: io::Error,
    },
    /// The write of the file failed.
    #[error("cannot write {}: {source}", path.display())]
    Write {
        /// The file.
        path: PathBuf,
        /// The error of the write.
        source: io::Error,
    },
}

/// One step of a write that touches the disk, for the tests of a cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    /// The copy of the old text to [`BAK_FILE`].
    Backup,
    /// The write of [`FILE_TEMP`] and its rename to the file.
    File,
    /// [`BAK_TEMP`] is full and synced; its rename comes next.
    BackupFilled,
    /// [`FILE_TEMP`] is full and synced; its rename comes next.
    FileFilled,
}

/// Writes `edit` into `neptron.toml` in `boot`, whose root holds the file
/// `marker` of the boot partition.
///
/// The edit is made in memory first: a file that does not parse is never
/// written. A file that has the keys already is not written. Before a
/// write of an existing file, its old text goes to [`BAK_FILE`] through
/// [`BAK_TEMP`], `fsync` and rename; a failed copy stops the write. The
/// new text then goes to the file through [`FILE_TEMP`], `fsync` and
/// rename, and the folder is synced. With no file, the text comes from
/// `template` (the shipped file), or from an empty text when the template
/// cannot be used. On a read-only partition the write mounts it
/// read-write, and read-only again on every path.
///
/// A leftover temporary file refuses the write: on FAT it can share its
/// clusters with the live file after a cut in the rename, so only the
/// check of the partition at the next start removes it.
///
/// # Errors
///
/// [`WriteError`]: the file then holds its old text.
pub fn write(
    boot: &Path,
    marker: &'static str,
    template: &Path,
    edit: &VideoEdit,
    mount: &mut impl Remount,
) -> Result<Written, WriteError> {
    write_with(boot, marker, template, edit, mount, &mut |_| Ok(()))
}

/// [`write`] with `before`, called before each [`Step`]: an error from it
/// stops the write there, as a cut does.
pub(super) fn write_with(
    boot: &Path,
    marker: &'static str,
    template: &Path,
    video: &VideoEdit,
    mount: &mut impl Remount,
    before: &mut dyn FnMut(Step) -> io::Result<()>,
) -> Result<Written, WriteError> {
    boot_write::check(boot, marker)?;
    let path = boot.join(FILE_NAME);
    let mut log = Vec::new();
    // A cut in the rename can leave the file empty: it is a missing file,
    // so its empty text never goes to the .bak.
    let old = read_text(&path)?.filter(|old| !blank(old));
    let text = match &old {
        Some(old) => edit(old, video)?,
        None => from_template(template, video, &mut log)?,
    };
    replace_text(boot, old.as_deref(), text, mount, before, log)
}

/// Writes the recovery into `neptron.toml` in `boot`: `output = "auto"`,
/// with no `monitor` and no `[display] output`, after the copy to
/// [`BAK_FILE`], as [`write`] does. A missing or empty file is not made or
/// written, and a file that does not parse, whose `video` is not a section or that is not a
/// settings file, is not touched: the start reads `auto` from each of
/// them already. Both give [`FileChange::Kept`] with a log line.
///
/// # Errors
///
/// [`WriteError`]: the file then holds its old text.
pub fn write_recovery(
    boot: &Path,
    marker: &'static str,
    mount: &mut impl Remount,
) -> Result<Written, WriteError> {
    boot_write::check(boot, marker)?;
    let path = boot.join(FILE_NAME);
    let kept = |reason: String| {
        Ok(Written {
            change: FileChange::Kept,
            text: String::new(),
            log: vec![format!(
                "{reason}; the recovery leaves {FILE_NAME} as it is"
            )],
        })
    };
    let old = match read_text(&path) {
        Ok(Some(old)) if blank(&old) => {
            return kept(format!("{FILE_NAME} is empty, which means auto"));
        }
        Ok(Some(old)) => old,
        Ok(None) => return kept(format!("there is no {FILE_NAME}, which means auto")),
        Err(e @ WriteError::NotText { .. }) => {
            return kept(format!("{e}, which gives auto"));
        }
        Err(e) => return Err(e),
    };
    let text = match edit(&old, &VideoEdit::recovery()) {
        Ok(text) => text,
        Err(e) => {
            return kept(format!("{FILE_NAME} has an error, which gives auto ({e})"));
        }
    };
    replace_text(boot, Some(&old), text, mount, &mut |_| Ok(()), Vec::new())
}

/// Puts `text` in place of `old`, the text of the file or `None` with no
/// file: no write when they are equal.
fn replace_text(
    boot: &Path,
    old: Option<&str>,
    text: String,
    mount: &mut impl Remount,
    before: &mut dyn FnMut(Step) -> io::Result<()>,
    mut log: Vec<String>,
) -> Result<Written, WriteError> {
    if old == Some(text.as_str()) {
        return Ok(Written {
            change: FileChange::Unchanged,
            text,
            log,
        });
    }
    let session = Session::open(boot, mount)?;
    let written = steps(boot, old, &text, before, &mut log);
    session.close(&mut log);
    let change = written?;
    Ok(Written { change, text, log })
}

/// The copy and the write, in that order.
fn steps(
    boot: &Path,
    old: Option<&str>,
    text: &str,
    before: &mut dyn FnMut(Step) -> io::Result<()>,
    log: &mut Vec<String>,
) -> Result<FileChange, WriteError> {
    if let Some(old) = old.filter(|old| blank(old)) {
        log.push(format!(
            "{FILE_NAME} holds {} bytes of white space; {BAK_FILE} keeps its text",
            old.len()
        ));
    }
    if let Some(old) = old.filter(|old| !blank(old)) {
        let path = boot.join(BAK_FILE);
        before(Step::Backup)
            .and_then(|()| {
                boot_write::replace(boot, BAK_FILE, BAK_TEMP, old.as_bytes(), log, || {
                    before(Step::BackupFilled)
                })
            })
            .map_err(|source| WriteError::Backup { path, source })?;
    }
    let path = boot.join(FILE_NAME);
    before(Step::File)
        .and_then(|()| {
            boot_write::replace(boot, FILE_NAME, FILE_TEMP, text.as_bytes(), log, || {
                before(Step::FileFilled)
            })
        })
        .map_err(|source| WriteError::Write { path, source })?;
    Ok(if old.is_some() {
        FileChange::Written
    } else {
        FileChange::Created
    })
}

/// True for a text that is empty or holds only white space, as a cut in
/// the rename can leave the file: it counts as a missing file.
pub(super) fn blank(text: &str) -> bool {
    text.trim_start_matches('\u{feff}').trim().is_empty()
}

/// The text of the file, or `None` when there is none.
fn read_text(path: &Path) -> Result<Option<String>, WriteError> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(WriteError::Read {
                path: path.to_owned(),
                source,
            });
        }
    };
    let mut bytes = Vec::new();
    // One byte past the limit tells a file at the limit from a larger one.
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|source| WriteError::Read {
            path: path.to_owned(),
            source,
        })?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(WriteError::NotText {
            path: path.to_owned(),
            reason: format!("more than {MAX_FILE_BYTES} bytes"),
        });
    }
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| WriteError::NotText {
            path: path.to_owned(),
            reason: "not UTF-8 text".to_owned(),
        })
}

/// The text of a new file: the shipped template with `video` applied, or
/// `[video]` alone with a log line when the template cannot be used.
fn from_template(
    template: &Path,
    video: &VideoEdit,
    log: &mut Vec<String>,
) -> Result<String, WriteError> {
    let problem = match read_text(template) {
        Ok(Some(text)) => match edit(&text, video) {
            Ok(text) => return Ok(text),
            Err(e) => format!("the template {} cannot be used: {e}", template.display()),
        },
        Ok(None) => format!("no template at {}", template.display()),
        Err(e) => e.to_string(),
    };
    log.push(format!("{problem}; {FILE_NAME} gets [video] alone"));
    Ok(edit("", video)?)
}

#[cfg(test)]
mod tests;
