//! The video output of a Raspberry Pi 4: HDMI or the composite jack.
//!
//! On a Pi 4 the firmware turns HDMI off when composite is on, before Linux
//! starts, so a change of the output is a change of a file on the boot
//! partition and a reboot. `config.txt` includes [`OUTPUT_FILE`]: empty
//! for HDMI, or [`COMPOSITE_TEXT`] for the jack. A missing, empty or
//! damaged file gives HDMI.
//!
//! The rules are pure: [`boot_state`], [`boot_switch`],
//! [`power_on_recovery`], and for the Output row [`listed_outputs`] and
//! [`output_change`]. [`write`] writes the file.
//!
//! The boot partition is FAT. A rename over a file on FAT is not one step
//! on the disk: Linux writes the new cluster into the entry of the file,
//! then removes the entry of the temporary name. So [`write`] never
//! removes a [`TEMP_FILE`] that it did not make: after a cut in the rename
//! that file and [`OUTPUT_FILE`] can share their clusters, and a removal
//! would free the clusters of the live file. At the next start, only when
//! a leftover [`TEMP_FILE`] is there, `S07neptron-boot` unmounts the
//! partition, repairs it with `fsck.fat -a`, and removes the leftover only
//! when a second check, `fsck.fat -n`, finds no error.
//!
//! What a power cut leaves at each step of [`write`], and each state
//! boots:
//!
//! 1. The remount read-write: the old file. FAT marks the volume dirty; the
//!    firmware and Linux read a dirty volume.
//! 2. [`TEMP_FILE`], written and synced: the old file, and a temporary
//!    file, whole or in part, on clusters of its own. Nothing reads it. The
//!    next start removes it after the check; until then a write is
//!    refused ([`PiOutputError::Leftover`]).
//! 3. The rename: the old file and the temporary file; or the new file and
//!    the temporary name on the same clusters, with the clusters of the old
//!    file lost; or the new file. The new content is on the disk before the
//!    rename, so the file never holds part of each. The check repairs the
//!    shared clusters: it can cut [`OUTPUT_FILE`] to nothing, which gives
//!    HDMI. A missing, empty or damaged file gives HDMI.
//! 4. The sync of the folder and the remount read-only: the new file.
//!
//! A cut that tears a sector of the FAT or of the root folder in a write
//! can damage another entry. That depends on how the card writes a
//! sector, which only hardware can show.
//!
//! The write touches no other file: `config.txt`, the kernel and the
//! device trees stay as they are.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::Command;

use neptron_library::MachineClass;
use neptron_platform::Platform;

/// The file on the boot partition that `config.txt` includes in its
/// `[pi4]` section.
pub const OUTPUT_FILE: &str = "neptron-output.txt";

/// The temporary file of a write of [`OUTPUT_FILE`]. `S07neptron-boot`
/// removes a leftover after the check of the partition.
pub const TEMP_FILE: &str = "neptron-output.txt.tmp";

/// The content of [`OUTPUT_FILE`] for composite. The `dtparam` line sets a
/// parameter of the display overlay that comes before the include.
pub const COMPOSITE_TEXT: &str = "enable_tvout=1\ndtparam=composite\n";

/// The file that tells that the folder is the boot partition of the
/// image. The write refuses a folder without it: with the partition not
/// mounted, the file would go to the root file system and change nothing.
pub const FIRMWARE_CONFIG: &str = "config.txt";

/// The time after the start of the first run of a boot in which the blind
/// recovery hold also resets the output of a Pi 4, in nanoseconds. The
/// hold takes 5 s, so a hold from power-on ends well inside it.
pub const POWER_ON_RECOVERY_WINDOW_NS: u64 = 15_000_000_000;

/// The confirm question of a change of the video output.
pub const CHANGE_QUESTION: &str = "Change the video output?";

/// The confirm text of a change of the video output.
pub const CHANGE_MESSAGE: &str = "The Pi restarts to change the video output.";

/// The notice when the boot file was not written: nothing changed.
pub const NOT_CHANGED_NOTICE: &str =
    "The video output was not changed: the boot partition could not be written.";

/// The notice when the file is written but the run takes no reboot now.
pub const NEXT_START_NOTICE: &str = "The video output changes at the next start.";

/// The text on the confirm while the Pi restarts.
pub const RESTARTING: &str = "Restarting...";

/// The connectors of the two HDMI ports of a Pi 4.
pub const PI4_HDMI_PORTS: [&str; 2] = ["HDMI-A-1", "HDMI-A-2"];

/// The connector of the composite output of a Pi 4.
pub const PI4_COMPOSITE: &str = "Composite-1";

/// The output that the firmware of a Pi 4 turns on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PiOutput {
    /// Both HDMI ports. The jack has no video.
    Hdmi,
    /// The composite video of the jack. HDMI is off.
    Composite,
}

impl PiOutput {
    /// The content of [`OUTPUT_FILE`] for this output.
    pub fn file_text(self) -> &'static str {
        match self {
            Self::Hdmi => "",
            Self::Composite => COMPOSITE_TEXT,
        }
    }

    /// The output that the firmware takes from the content of
    /// [`OUTPUT_FILE`]: composite only with a `dtparam=composite` line.
    pub fn of_file(text: &str) -> Self {
        if text.lines().any(|line| line.trim() == "dtparam=composite") {
            Self::Composite
        } else {
            Self::Hdmi
        }
    }

    /// The output that a connector name of `display.output` needs, or
    /// `None` for a name that is no output of a Pi 4 ([`PI4_HDMI_PORTS`],
    /// [`PI4_COMPOSITE`]).
    pub fn of_connector(name: &str) -> Option<Self> {
        if PI4_HDMI_PORTS.contains(&name) {
            Some(Self::Hdmi)
        } else if name == PI4_COMPOSITE {
            Some(Self::Composite)
        } else {
            None
        }
    }
}

/// A value of `display.output` on a Pi 4: `auto` or one of its
/// connectors, in the order of the Output row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoChoice {
    /// `display.output = "auto"`: HDMI, and composite when no HDMI display
    /// answers at a boot.
    Auto,
    /// `display.output = "HDMI-A-1"`: HDMI0, never switched to composite.
    Hdmi0,
    /// `display.output = "HDMI-A-2"`: HDMI1, never switched to composite.
    Hdmi1,
    /// `display.output = "Composite-1"`.
    Composite,
}

impl VideoChoice {
    /// The four values, in the order of the Output row.
    pub const ALL: [Self; 4] = [Self::Auto, Self::Hdmi0, Self::Hdmi1, Self::Composite];

    /// The value of `display.output`.
    pub fn setting(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Hdmi0 => PI4_HDMI_PORTS[0],
            Self::Hdmi1 => PI4_HDMI_PORTS[1],
            Self::Composite => PI4_COMPOSITE,
        }
    }

    /// The output that the boot file gives for this value. `Auto` starts
    /// on HDMI: the boot rule switches to composite when no display
    /// answers.
    pub fn output(self) -> PiOutput {
        match self {
            Self::Auto | Self::Hdmi0 | Self::Hdmi1 => PiOutput::Hdmi,
            Self::Composite => PiOutput::Composite,
        }
    }

    /// The value that `display.output` holds: `None` for a name that is no
    /// connector of a Pi 4, such as `VGA-1`.
    pub fn of_setting(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.setting() == value)
    }
}

/// The state of a boot of a Pi 4: composite when the platform shows a
/// composite connector, which it does only in that state. `None` on every
/// other machine.
pub fn boot_state(platform: &Platform, machine: MachineClass) -> Option<PiOutput> {
    if machine != MachineClass::Pi4 {
        return None;
    }
    let composite = platform.connectors.iter().any(|c| c.kind == "Composite");
    Some(if composite {
        PiOutput::Composite
    } else {
        PiOutput::Hdmi
    })
}

/// The state of a run of a Pi 4 from the connector it drives: composite
/// on a composite connector, else HDMI. `None` on every other machine.
pub fn run_state(machine: MachineClass, output: &str) -> Option<PiOutput> {
    (machine == MachineClass::Pi4).then(|| {
        if PiOutput::of_connector(output) == Some(PiOutput::Composite) {
            PiOutput::Composite
        } else {
            PiOutput::Hdmi
        }
    })
}

/// The connectors that the Output row lists after `auto`. A Pi 4 (`state`
/// is `Some`) lists its three connectors always: the firmware shows only
/// the connectors of one state, and the row must offer the other one.
/// Every other machine lists the connected outputs that the run found.
pub fn listed_outputs(state: Option<PiOutput>, detected: &[String]) -> Vec<String> {
    match state {
        Some(_) => VideoChoice::ALL
            .iter()
            .filter(|c| **c != VideoChoice::Auto)
            .map(|c| c.setting().to_owned())
            .collect(),
        None => detected.to_vec(),
    }
}

/// The value that a pick of `chosen` on the Output row writes, with a
/// restart, when `display.output` holds `current`. Every change restarts
/// a Pi 4, also one on the side in use: the connector opens only at a
/// start. `None` changes nothing: no Pi 4 (`state` is `None`), the value
/// already set, or a name that is no value of a Pi 4.
pub fn output_change(state: Option<PiOutput>, current: &str, chosen: &str) -> Option<VideoChoice> {
    state?;
    if chosen == current {
        return None;
    }
    VideoChoice::of_setting(chosen)
}

/// The output the first run of a boot switches to, with one reboot, or
/// `None` to stay. `named` is `display.output` when it names a connector.
/// `no_display` says that the wait ended with no display that answers.
///
/// - A named HDMI or composite connector of a Pi 4 needs its state.
/// - Any other name counts as `auto`: no connector of a Pi 4 has it, so
///   the run drops it and the rule decides.
/// - `auto` in the HDMI state with no display: composite.
/// - `auto` in the composite state: stay, also when an HDMI display is
///   connected later. A sign of an HDMI display in the composite state
///   would enter in this arm only; no such sign is read, because no check
///   shows yet that a Pi 4 in that state sees the plug (OP-135).
/// - `file` is the output that the boot file holds now. When it names the
///   wanted output already, the last switch did not take effect: a new
///   write and reboot would loop, so the run stays.
pub fn boot_switch(
    state: PiOutput,
    named: Option<&str>,
    no_display: bool,
    file: PiOutput,
) -> Option<PiOutput> {
    let wanted = match named.and_then(PiOutput::of_connector) {
        Some(wanted) => wanted,
        None if state == PiOutput::Hdmi && no_display => PiOutput::Composite,
        None => return None,
    };
    (wanted != state && wanted != file).then_some(wanted)
}

/// True when the blind recovery hold at `since_start_ns` after the start
/// of the run resets the output of a Pi 4 to `auto`: in the first run of
/// a boot, inside [`POWER_ON_RECOVERY_WINDOW_NS`], in the composite state
/// or with a named output. With `auto` in the HDMI state the menu is on an
/// HDMI display already, and the hold is the usual recovery.
pub fn power_on_recovery(
    state: Option<PiOutput>,
    first_run: bool,
    since_start_ns: u64,
    named: bool,
) -> bool {
    let Some(state) = state else {
        return false;
    };
    first_run
        && since_start_ns <= POWER_ON_RECOVERY_WINDOW_NS
        && (state == PiOutput::Composite || named)
}

/// Carries out [`boot_switch`] for the first run of a boot in `state`:
/// writes the boot file in `boot` and returns true when the run must end
/// with a reboot. With no power control (`power`) the launcher cannot
/// reboot, so nothing is written. A write that fails keeps the state of
/// this boot. Each step goes to `log`.
pub fn switch_at_boot(
    boot: &Path,
    state: PiOutput,
    named: Option<&str>,
    no_display: bool,
    power: bool,
    mount: &mut impl Remount,
    mut log: impl FnMut(String),
) -> bool {
    let file = file_output(boot);
    let Some(wanted) = boot_switch(state, named, no_display, file) else {
        if named
            .and_then(PiOutput::of_connector)
            .is_some_and(|w| w != state)
        {
            log(format!(
                "{OUTPUT_FILE} gives {file:?} already, and the boot is on {state:?}; no second reboot"
            ));
        }
        return false;
    };
    if !power {
        log(format!(
            "the Pi 4 needs {wanted:?}, and the launcher carries out no reboot; the output stays"
        ));
        return false;
    }
    match write(boot, wanted, mount) {
        Ok((_, notes)) => {
            for note in notes {
                log(note);
            }
            log(format!(
                "{OUTPUT_FILE} now gives {wanted:?}; the Pi restarts"
            ));
            true
        }
        Err(e) => {
            log(format!("{e}; the output stays {state:?}"));
            false
        }
    }
}

/// What [`write`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Written {
    /// The file gives that output already: no write.
    Unchanged,
    /// The file is written.
    Written,
}

/// Why the boot file was not written.
#[derive(Debug, thiserror::Error)]
pub enum PiOutputError {
    /// The folder has no [`FIRMWARE_CONFIG`]: the boot partition is not
    /// mounted there.
    #[error("{} has no {FIRMWARE_CONFIG}: the boot partition is not mounted", boot.display())]
    NotBootPartition {
        /// The folder.
        boot: PathBuf,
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
    /// A [`TEMP_FILE`] of an earlier write is there: a power cut stopped
    /// that write. It can share its clusters with the file, so only the
    /// check of the partition at the next start removes it.
    #[error("{} is a leftover of a power cut; the check at the next start removes it", path.display())]
    Leftover {
        /// The leftover.
        path: PathBuf,
    },
    /// The partition could not be made writable.
    #[error("cannot mount {} read-write: {source}", boot.display())]
    Remount {
        /// The folder.
        boot: PathBuf,
        /// The error of the mount.
        source: io::Error,
    },
    /// The write failed. The file holds its old content.
    #[error("cannot write {}: {source}", path.display())]
    Write {
        /// The file.
        path: PathBuf,
        /// The error of the write.
        source: io::Error,
    },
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

/// Writes [`OUTPUT_FILE`] in `boot` for `output` with the steps of the
/// module documentation. A file that gives `output` already, or no file
/// for HDMI, is not written. On a read-only partition the write mounts it read-write,
/// writes, and mounts it read-only again on every path after the first
/// remount, a panic included ([`Writable`]). The second field holds lines
/// for the log of a written file: a folder that could not be synced, or
/// a partition that stays writable until the reboot.
///
/// # Errors
///
/// [`PiOutputError`]: the file then holds its old content.
pub fn write(
    boot: &Path,
    output: PiOutput,
    mount: &mut impl Remount,
) -> Result<(Written, Vec<String>), PiOutputError> {
    if !boot.join(FIRMWARE_CONFIG).is_file() {
        return Err(PiOutputError::NotBootPartition {
            boot: boot.to_owned(),
        });
    }
    let path = boot.join(OUTPUT_FILE);
    // A missing file gives HDMI as an empty one does: the firmware skips
    // an include that is not there.
    if file_output(boot) == output {
        return Ok((Written::Unchanged, Vec::new()));
    }
    let bytes = output.file_text().as_bytes();
    let read_only = mount
        .read_only(boot)
        .map_err(|source| PiOutputError::MountTable {
            boot: boot.to_owned(),
            source,
        })?;
    let sync = |dir: &Path| File::open(dir)?.sync_all();
    if !read_only {
        return replace(&path, bytes, sync).map(|notes| (Written::Written, notes));
    }
    let writable = Writable::open(mount, boot).map_err(|source| PiOutputError::Remount {
        boot: boot.to_owned(),
        source,
    })?;
    let written = replace(&path, bytes, sync);
    let left_writable = writable.close();
    written.map(|mut notes| {
        if let Some(e) = left_writable {
            notes.push(format!(
                "cannot mount {} read-only again: {e}",
                boot.display()
            ));
        }
        (Written::Written, notes)
    })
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

/// Replaces the file at `path` with `bytes` through [`TEMP_FILE`] in its
/// folder, and syncs the folder with `sync`. An error after the rename
/// leaves the new file: it is a line of the result, not an error.
fn replace(
    path: &Path,
    bytes: &[u8],
    sync: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<Vec<String>, PiOutputError> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let temp = dir.join(TEMP_FILE);
    if temp.symlink_metadata().is_ok() {
        return Err(PiOutputError::Leftover { path: temp });
    }
    let failed = |source| PiOutputError::Write {
        path: path.to_owned(),
        source,
    };
    let made = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(failed)?;
    if let Err(e) = fill(made, bytes).and_then(|()| fs::rename(&temp, path)) {
        // The file of this write: no rename moved it, so it shares no
        // cluster. A failed removal leaves a leftover for the check.
        let _ = fs::remove_file(&temp);
        return Err(failed(e));
    }
    Ok(match sync(dir) {
        Ok(()) => Vec::new(),
        Err(e) => vec![format!(
            "{} is written, but its folder did not sync: {e}",
            path.display()
        )],
    })
}

/// Writes `bytes` to `file` and syncs it.
fn fill(mut file: File, bytes: &[u8]) -> io::Result<()> {
    file.write_all(bytes)?;
    file.sync_all()
}

/// The output that the boot file in `boot` gives: HDMI for a missing or
/// unreadable file, as for the firmware.
pub fn file_output(boot: &Path) -> PiOutput {
    read_output(&boot.join(OUTPUT_FILE)).unwrap_or(PiOutput::Hdmi)
}

/// The output of the file at `path`, or `None` when it cannot be read.
fn read_output(path: &Path) -> Option<PiOutput> {
    let text = std::fs::read(path).ok()?;
    Some(PiOutput::of_file(&String::from_utf8_lossy(&text)))
}

#[cfg(test)]
mod tests;
