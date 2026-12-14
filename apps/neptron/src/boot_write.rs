//! The one writer of the boot partition: `neptron.toml`, its copy
//! `neptron.toml.bak`, and the boot include `neptron-output.txt`.
//!
//! The boot partition is FAT. A rename over a file on FAT is not one step
//! on the disk: Linux writes the new cluster into the entry of the file,
//! then removes the entry of the temporary name. So the writer never
//! removes a temporary file that it did not make: after a cut in the
//! rename that file and the live file can share their clusters, and a
//! removal would free the clusters of the live file. A leftover of any of
//! the three temporary names ([`LEFTOVERS`]) refuses every write until
//! `S07neptron-boot` checks the partition at the next start.
//!
//! What a power cut leaves at each step of a write, and each state boots:
//!
//! 1. The remount read-write: the old file. FAT marks the volume dirty; the
//!    firmware and Linux read a dirty volume.
//! 2. The temporary file, written and synced: the old file, and a
//!    temporary file, whole or in part, on clusters of its own. Nothing
//!    reads it.
//! 3. The rename: the old file and the temporary file; or the new file and
//!    the temporary name on the same clusters, with the clusters of the old
//!    file lost; or the new file. The new content is on the disk before the
//!    rename, so the file never holds part of each. The check repairs the
//!    shared clusters and can cut the file to nothing: an empty include
//!    drives no GPIO pin, and an empty `neptron.toml` means `auto`.
//! 4. The sync of the folder and the remount read-only: the new file.
//!
//! A folder with no marker of the boot partition ([`BootPlatform`]) is
//! refused: it is the empty mount point, and a write there would go to
//! the root file system and change nothing that the firmware reads.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::video_output::{BAK_TEMP, FILE_TEMP, Model, directive_lines};

/// The boot include that `config.txt` includes in each model section.
pub const INCLUDE_FILE: &str = "neptron-output.txt";

/// The temporary file of a write of [`INCLUDE_FILE`].
pub const INCLUDE_TEMP: &str = "neptron-output.txt.tmp";

/// The marker of the boot partition of a Raspberry Pi image.
pub const PI_MARKER: &str = "config.txt";

/// The marker of the boot partition of a PC image: the kernel file of the
/// partition labelled `NEPTRONBOOT`.
pub const PC_MARKER: &str = "bzImage";

/// The temporary names of every write. A leftover of one refuses every
/// write, and `S07neptron-boot` checks the partition when one is there.
pub const LEFTOVERS: [&str; 3] = [FILE_TEMP, BAK_TEMP, INCLUDE_TEMP];

/// The image of the machine, which decides the marker of its boot
/// partition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootPlatform {
    /// The Raspberry Pi image: [`PI_MARKER`].
    Pi,
    /// The PC image: [`PC_MARKER`].
    Pc,
}

impl BootPlatform {
    /// The platform of a model. Every machine with a device tree runs an
    /// ARM image, whose partition holds `config.txt`.
    pub fn of_model(model: Model) -> Self {
        match model {
            Model::Pc => Self::Pc,
            Model::Pi3 | Model::Pi4 | Model::Pi5 | Model::OtherArm => Self::Pi,
        }
    }

    /// The file at the root of the boot partition that marks it.
    pub fn marker(self) -> &'static str {
        match self {
            Self::Pi => PI_MARKER,
            Self::Pc => PC_MARKER,
        }
    }
}

/// Why a file of the boot partition was not written. The file then holds
/// its old content.
#[derive(Debug, thiserror::Error)]
pub enum BootWriteError {
    /// The folder has no marker: the boot partition is not mounted there.
    #[error("{} has no {marker}: the boot partition is not mounted", boot.display())]
    NotBootPartition {
        /// The folder.
        boot: PathBuf,
        /// The marker file.
        marker: &'static str,
    },
    /// A temporary file of an earlier write is there: a power cut stopped
    /// that write.
    #[error(
        "{} is a leftover of a power cut. The check at the next start removes it when the boot partition has no errors. If this line shows again, delete {} from the boot partition on another computer.",
        path.display(),
        path.file_name().unwrap_or_default().to_string_lossy()
    )]
    Leftover {
        /// The leftover.
        path: PathBuf,
    },
    /// The mount table cannot be read, so it is not known whether the
    /// partition is read-only.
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
    /// The write failed.
    #[error("cannot write {}: {source}", path.display())]
    Write {
        /// The file.
        path: PathBuf,
        /// The error of the write.
        source: io::Error,
    },
    /// The file reads back with other directive lines than the text that
    /// was written.
    #[error("{} reads back as {found:?}, not as {wanted:?}", path.display())]
    ReadBack {
        /// The file.
        path: PathBuf,
        /// The directive lines that were written.
        wanted: Vec<String>,
        /// The directive lines read back, or the error of the read.
        found: Result<Vec<String>, String>,
    },
}

/// Checks that `boot` is the boot partition (its root holds `marker`) and
/// that no temporary file of an earlier write is there. It changes
/// nothing.
///
/// # Errors
///
/// [`BootWriteError::NotBootPartition`] or [`BootWriteError::Leftover`].
pub fn check(boot: &Path, marker: &'static str) -> Result<(), BootWriteError> {
    if !boot.join(marker).is_file() {
        return Err(BootWriteError::NotBootPartition {
            boot: boot.to_owned(),
            marker,
        });
    }
    for name in LEFTOVERS {
        let path = boot.join(name);
        if path.symlink_metadata().is_ok() {
            return Err(BootWriteError::Leftover { path });
        }
    }
    Ok(())
}

/// The boot partition made writable for one write: mounted read-write
/// when it was read-only, and read-only again at [`Session::close`] or at
/// a drop, a panic included.
pub struct Session<'a, M: Remount> {
    writable: Option<Writable<'a, M>>,
    boot: &'a Path,
}

impl<'a, M: Remount> Session<'a, M> {
    /// Makes `boot` writable when it is mounted read-only.
    ///
    /// # Errors
    ///
    /// [`BootWriteError::MountTable`] or [`BootWriteError::Remount`]: the
    /// partition stays as it was.
    pub fn open(boot: &'a Path, mount: &'a mut M) -> Result<Self, BootWriteError> {
        let read_only = mount
            .read_only(boot)
            .map_err(|source| BootWriteError::MountTable {
                boot: boot.to_owned(),
                source,
            })?;
        let writable = if read_only {
            Some(
                Writable::open(mount, boot).map_err(|source| BootWriteError::Remount {
                    boot: boot.to_owned(),
                    source,
                })?,
            )
        } else {
            None
        };
        Ok(Self { writable, boot })
    }

    /// Mounts the partition read-only again, when the session made it
    /// writable. A partition that stays writable is a line of `log`: the
    /// files are written already.
    pub fn close(self, log: &mut Vec<String>) {
        if let Some(writable) = self.writable
            && let Some(e) = writable.close()
        {
            log.push(format!(
                "cannot mount {} read-only again: {e}",
                self.boot.display()
            ));
        }
    }
}

/// Replaces `name` in `dir` with `bytes` through the temporary file
/// `temp`: `create_new`, write, `fsync`, rename, then a sync of the
/// folder. `filled` runs between the fill and the rename, for the tests
/// of a cut. A sync of the folder that fails after the rename leaves the
/// new file: it is a line of `log`, not an error.
///
/// # Errors
///
/// The error of the step that failed. The file then holds its old
/// content.
pub fn replace(
    dir: &Path,
    name: &str,
    temp: &str,
    bytes: &[u8],
    log: &mut Vec<String>,
    filled: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    replace_with_sync(dir, name, temp, bytes, log, filled, |dir| {
        File::open(dir)?.sync_all()
    })
}

/// [`replace`] with the sync of the folder given.
fn replace_with_sync(
    dir: &Path,
    name: &str,
    temp: &str,
    bytes: &[u8],
    log: &mut Vec<String>,
    filled: impl FnOnce() -> io::Result<()>,
    sync: impl FnOnce(&Path) -> io::Result<()>,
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

/// What a write of the include did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncludeWritten {
    /// False when the file had the directive lines of the text already:
    /// nothing was written.
    pub changed: bool,
    /// Lines for the log: a folder that did not sync, a partition that
    /// stays writable.
    pub log: Vec<String>,
}

/// Writes `text` to [`INCLUDE_FILE`] in `boot`, whose root holds `marker`,
/// then reads the file back. A file whose directive lines are those of
/// `text` already is not written. The firmware reads only the directive
/// lines, so a change of a comment alone needs no write.
///
/// # Errors
///
/// [`BootWriteError`]: the partition, the write, or a read back whose
/// directive lines are not those of `text`. A caller restarts the machine
/// only after an `Ok`: an include that cannot be written or read back
/// must never restart it.
pub fn write_include(
    boot: &Path,
    marker: &'static str,
    text: &str,
    mount: &mut impl Remount,
) -> Result<IncludeWritten, BootWriteError> {
    write_include_with(boot, marker, text, mount, read_lines)
}

/// [`write_include`] with the read back given, for the tests of a file
/// that reads back different.
pub(crate) fn write_include_with(
    boot: &Path,
    marker: &'static str,
    text: &str,
    mount: &mut impl Remount,
    read_back: impl FnOnce(&Path) -> Result<Vec<String>, String>,
) -> Result<IncludeWritten, BootWriteError> {
    check(boot, marker)?;
    let path = boot.join(INCLUDE_FILE);
    let wanted = directive_lines(text);
    if directive_lines(&read_include(boot)) == wanted {
        return Ok(IncludeWritten {
            changed: false,
            log: Vec::new(),
        });
    }
    let mut log = Vec::new();
    let session = Session::open(boot, mount)?;
    let written = replace(
        boot,
        INCLUDE_FILE,
        INCLUDE_TEMP,
        text.as_bytes(),
        &mut log,
        || Ok(()),
    );
    session.close(&mut log);
    written.map_err(|source| BootWriteError::Write {
        path: path.clone(),
        source,
    })?;
    let found = read_back(&path);
    if found.as_ref().ok() != Some(&wanted) {
        return Err(BootWriteError::ReadBack {
            path,
            wanted,
            found,
        });
    }
    Ok(IncludeWritten { changed: true, log })
}

/// The text of [`INCLUDE_FILE`] in `boot` as the firmware sees it: empty
/// when the file is missing or cannot be read, because the firmware skips
/// an include that is not there.
pub fn read_include(boot: &Path) -> String {
    fs::read(boot.join(INCLUDE_FILE))
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default()
}

/// The directive line of the development image in [`PI_MARKER`]: it turns
/// the serial console on GPIO 14 and 15 on.
pub const SERIAL_CONSOLE_LINE: &str = "enable_uart=1";

/// True when [`PI_MARKER`] in `boot` turns the serial console on: the
/// development image. A file that cannot be read gives false, as the
/// release image: the board include then leaves the console line out,
/// and the console only shares its pins with the board.
pub fn read_dev_variant(boot: &Path) -> bool {
    fs::read(boot.join(PI_MARKER)).is_ok_and(|bytes| {
        directive_lines(&String::from_utf8_lossy(&bytes))
            .iter()
            .any(|line| line == SERIAL_CONSOLE_LINE)
    })
}

/// The directive lines of the file at `path`.
pub(crate) fn read_lines(path: &Path) -> Result<Vec<String>, String> {
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    Ok(directive_lines(&String::from_utf8_lossy(&bytes)))
}

/// Writes `bytes` to `file` and syncs it.
fn fill(mut file: File, bytes: &[u8]) -> io::Result<()> {
    file.write_all(bytes)?;
    file.sync_all()
}

/// Reads and changes how the boot partition is mounted.
pub trait Remount {
    /// True when `boot` is mounted read-only.
    ///
    /// # Errors
    ///
    /// The mount table cannot be read.
    fn read_only(&self, boot: &Path) -> io::Result<bool>;

    /// Mounts `boot` again, writable when `writable` is true.
    ///
    /// # Errors
    ///
    /// The mount failed.
    fn remount(&mut self, boot: &Path, writable: bool) -> io::Result<()>;
}

/// [`Remount`] through the mount table of the kernel and the `mount`
/// command of the system.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemMount;

/// The mount table of the process.
const MOUNTS: &str = "/proc/self/mounts";

impl Remount for SystemMount {
    fn read_only(&self, boot: &Path) -> io::Result<bool> {
        match std::fs::read_to_string(MOUNTS) {
            Ok(table) => Ok(mounted_read_only(&table, boot)),
            // A system with no mount table of Linux (a desktop run) has no
            // read-only boot partition to remount: the write tells.
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }

    fn remount(&mut self, boot: &Path, writable: bool) -> io::Result<()> {
        let option = if writable { "remount,rw" } else { "remount,ro" };
        let status = Command::new("/bin/mount")
            .arg("-o")
            .arg(option)
            .arg(boot)
            .status()?;
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::other(format!("mount -o {option} gave {status}")))
        }
    }
}

/// True when the last mount of `boot` in `table` (the format of
/// `/proc/self/mounts`) has the option `ro`. A folder that is no mount
/// point is not read-only by this table.
pub fn mounted_read_only(table: &str, boot: &Path) -> bool {
    table
        .lines()
        .rev()
        .find_map(|line| {
            let mut fields = line.split_whitespace();
            let point = fields.nth(1)?;
            let options = fields.nth(1)?;
            (Path::new(point) == boot).then_some(options)
        })
        .is_some_and(|options| options.split(',').any(|o| o == "ro"))
}

/// The boot partition, mounted read-write until [`Writable::close`] or a
/// drop, a panic included.
pub struct Writable<'a, M: Remount> {
    mount: &'a mut M,
    boot: &'a Path,
    open: bool,
}

impl<'a, M: Remount> Writable<'a, M> {
    /// Mounts `boot` read-write.
    ///
    /// # Errors
    ///
    /// The error of the mount: the partition stays as it was.
    pub fn open(mount: &'a mut M, boot: &'a Path) -> io::Result<Self> {
        mount.remount(boot, true)?;
        Ok(Self {
            mount,
            boot,
            open: true,
        })
    }

    /// Mounts the partition read-only again: the error when it stays
    /// writable.
    pub fn close(mut self) -> Option<io::Error> {
        self.open = false;
        self.mount.remount(self.boot, false).err()
    }
}

impl<M: Remount> Drop for Writable<'_, M> {
    fn drop(&mut self) {
        if self.open {
            // A drop has no caller to tell: the partition stays writable
            // until the reboot, as after a failed close.
            let _ = self.mount.remount(self.boot, false);
        }
    }
}

#[cfg(test)]
mod tests;
