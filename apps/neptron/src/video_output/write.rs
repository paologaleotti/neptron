use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write as _};
use std::path::{Path, PathBuf};

use crate::boot_file::{FILE_NAME, MAX_FILE_BYTES};
use crate::pi_output::{Remount, Writable};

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
}

/// Why `neptron.toml` was not written. The file then holds its old text.
#[derive(Debug, thiserror::Error)]
pub enum WriteError {
    /// The folder has no marker of the boot partition: the partition is
    /// not mounted there.
    #[error("{} has no {marker}: the boot partition is not mounted", boot.display())]
    NotBootPartition {
        /// The folder.
        boot: PathBuf,
        /// The marker file.
        marker: String,
    },
    /// A temporary file of an earlier write is there: a power cut stopped
    /// that write. On FAT it can share its clusters with the file, so only
    /// the check of the partition at the next start removes it.
    #[error("{} is a leftover of a power cut; the check at the next start removes it", path.display())]
    Leftover {
        /// The leftover.
        path: PathBuf,
    },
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
    /// The mount table cannot be read.
    #[error("cannot read the mount table for {}: {source}", boot.display())]
    MountTable {
        /// The folder.
        boot: PathBuf,
        /// The error of the read.
        source: io::Error,
    },
    /// The partition could not be made writable.
    #[error("cannot mount {} read-write: {source}", boot.display())]
    Remount {
        /// The folder.
        boot: PathBuf,
        /// The error of the mount.
        source: io::Error,
    },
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
    marker: &str,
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
    marker: &str,
    template: &Path,
    video: &VideoEdit,
    mount: &mut impl Remount,
    before: &mut dyn FnMut(Step) -> io::Result<()>,
) -> Result<Written, WriteError> {
    if !boot.join(marker).is_file() {
        return Err(WriteError::NotBootPartition {
            boot: boot.to_owned(),
            marker: marker.to_owned(),
        });
    }
    for name in [FILE_TEMP, BAK_TEMP] {
        let path = boot.join(name);
        if path.symlink_metadata().is_ok() {
            return Err(WriteError::Leftover { path });
        }
    }
    let path = boot.join(FILE_NAME);
    let mut log = Vec::new();
    let old = read_text(&path)?;
    let text = match &old {
        Some(old) => edit(old, video)?,
        None => from_template(template, video, &mut log)?,
    };
    if old.as_deref() == Some(text.as_str()) {
        return Ok(Written {
            change: FileChange::Unchanged,
            text,
            log,
        });
    }
    let read_only = mount
        .read_only(boot)
        .map_err(|source| WriteError::MountTable {
            boot: boot.to_owned(),
            source,
        })?;
    let writable = if read_only {
        Some(
            Writable::open(mount, boot).map_err(|source| WriteError::Remount {
                boot: boot.to_owned(),
                source,
            })?,
        )
    } else {
        None
    };
    let written = steps(boot, old.as_deref(), &text, before, &mut log);
    if let Some(writable) = writable
        && let Some(e) = writable.close()
    {
        log.push(format!(
            "cannot mount {} read-only again: {e}",
            boot.display()
        ));
    }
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
    let sync = |dir: &Path| File::open(dir)?.sync_all();
    if let Some(old) = old {
        let path = boot.join(BAK_FILE);
        before(Step::Backup)
            .and_then(|()| {
                replace(boot, BAK_FILE, BAK_TEMP, old.as_bytes(), sync, log, || {
                    before(Step::BackupFilled)
                })
            })
            .map_err(|source| WriteError::Backup { path, source })?;
    }
    let path = boot.join(FILE_NAME);
    before(Step::File)
        .and_then(|()| {
            replace(
                boot,
                FILE_NAME,
                FILE_TEMP,
                text.as_bytes(),
                sync,
                log,
                || before(Step::FileFilled),
            )
        })
        .map_err(|source| WriteError::Write { path, source })?;
    Ok(if old.is_some() {
        FileChange::Written
    } else {
        FileChange::Created
    })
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

/// Replaces `name` in `dir` with `bytes` through `temp` and syncs the
/// folder with `sync`. `filled` runs between the fill and the rename. A
/// sync that fails after the rename leaves the new file: it is a line of
/// `log`, not an error.
fn replace(
    dir: &Path,
    name: &str,
    temp: &str,
    bytes: &[u8],
    sync: impl Fn(&Path) -> io::Result<()>,
    log: &mut Vec<String>,
    filled: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    let path = dir.join(name);
    let temp = dir.join(temp);
    let made = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    if let Err(e) = fill(made, bytes) {
        // The file of this write: no rename touched it, so it shares no
        // cluster. A failed removal leaves a leftover for the check.
        let _ = fs::remove_file(&temp);
        return Err(e);
    }
    // After a failed rename the FAT can hold both names for one cluster
    // chain, so the temp file stays for the check of the partition.
    filled()?;
    fs::rename(&temp, &path)?;
    if let Err(e) = sync(dir) {
        log.push(format!(
            "{} is written, but its folder did not sync: {e}",
            path.display()
        ));
    }
    Ok(())
}

/// Writes `bytes` to `file` and syncs it.
fn fill(mut file: File, bytes: &[u8]) -> io::Result<()> {
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(test)]
mod tests;
