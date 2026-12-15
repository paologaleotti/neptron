//! The two records of a board clock fault and the rule that reads them.
//!
//! The run folder is on a RAM file system: each boot starts with no record
//! there. The record on the state partition outlives the boot, so it holds
//! the boot id of the kernel, and a start counts it only in the boot that
//! wrote it.

use std::io::Read;
use std::path::Path;

/// The boot id of the kernel: a new one at each boot.
pub const BOOT_ID_FILE: &str = "/proc/sys/kernel/random/boot_id";

/// The most bytes of the state record that a start reads. A larger file
/// is damaged.
pub const STATE_RECORD_LIMIT_BYTES: u64 = 4096;

/// The length of a boot id: a uuid in its text form.
pub const BOOT_ID_LEN: usize = 36;

/// What the start finds in place of the state record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StateRecord {
    /// No record.
    Absent,
    /// A record with this boot id.
    Boot(String),
    /// A record that cannot be read, or that holds no boot id, with the
    /// reason.
    Damaged(String),
}

/// What the state record means for this start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StateVerdict {
    /// No fault: no record, or the record of another boot.
    Clear,
    /// A fault of this boot, or a record that this start cannot place in
    /// a boot.
    Fault,
    /// A damaged record: a fault for this start, which writes a valid
    /// record of `boot_id` in its place.
    Replace {
        /// The boot id of this boot.
        boot_id: String,
    },
}

impl StateVerdict {
    /// True when the start refuses the board.
    pub fn is_fault(&self) -> bool {
        !matches!(self, Self::Clear)
    }
}

/// The verdict of `record` for the boot `boot_id`. A record whose boot id
/// equals this one is a fault of this boot, and a record of another boot is
/// stale. With a record present and no boot id, the start cannot tell the
/// boot, so the record counts. A damaged record counts for this start, and
/// the start replaces it so that the next boot does not lose the board.
pub fn state_verdict(record: &StateRecord, boot_id: &Result<String, String>) -> StateVerdict {
    match (record, boot_id) {
        (StateRecord::Absent, _) => StateVerdict::Clear,
        (_, Err(_)) => StateVerdict::Fault,
        (StateRecord::Boot(written), Ok(now)) => {
            if written.eq_ignore_ascii_case(now) {
                StateVerdict::Fault
            } else {
                StateVerdict::Clear
            }
        }
        (StateRecord::Damaged(_), Ok(now)) => StateVerdict::Replace {
            boot_id: now.clone(),
        },
    }
}

/// The boot id of a record or of the kernel file: the first line, trimmed,
/// in the form of a uuid. `None` for anything else.
pub fn parse_boot_id(bytes: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(bytes).ok()?;
    let line = text.lines().next()?.trim();
    is_uuid(line).then(|| line.to_owned())
}

/// The bytes of a state record: the boot id, then the line of the fault.
pub fn state_record_bytes(boot_id: &str, line: &str) -> Vec<u8> {
    format!("{boot_id}\n{line}\n").into_bytes()
}

/// The write of a fault to its records, in order: the run folder, and the
/// state partition only when the first write fails.
///
/// # Errors
///
/// Both errors when both writes fail.
pub fn write_walls(
    run: impl FnOnce() -> Result<(), String>,
    state: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let Err(run_error) = run() else {
        return Ok(());
    };
    state().map_err(|state_error| format!("{run_error}; {state_error}"))
}

/// Writes `line` to the record `run` in the run folder, and when that
/// fails, to the record `state` on the state partition with `boot_id`.
///
/// # Errors
///
/// Both errors when both writes fail. With no boot id, the state record
/// is not written: a record that names no boot cannot be placed in one.
pub fn record_fault_walls(
    run: &Path,
    state: &Path,
    boot_id: &Result<String, String>,
    line: &str,
) -> Result<(), String> {
    write_walls(
        || super::record_fault(run, line).map_err(|e| format!("{}: {e}", run.display())),
        || match boot_id {
            Ok(id) => write_state_record(state, id, line),
            Err(e) => Err(format!("{}: no boot id ({e})", state.display())),
        },
    )
}

/// Reads the state record at `path`.
pub fn read_state_record(path: &Path) -> StateRecord {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return StateRecord::Absent,
        Err(e) => return StateRecord::Damaged(format!("{}: {e}", path.display())),
    };
    let mut bytes = Vec::new();
    if let Err(e) = file
        .take(STATE_RECORD_LIMIT_BYTES + 1)
        .read_to_end(&mut bytes)
    {
        return StateRecord::Damaged(format!("{}: {e}", path.display()));
    }
    if bytes.len() as u64 > STATE_RECORD_LIMIT_BYTES {
        return StateRecord::Damaged(format!(
            "{}: more than {STATE_RECORD_LIMIT_BYTES} bytes",
            path.display()
        ));
    }
    match parse_boot_id(&bytes) {
        Some(id) => StateRecord::Boot(id),
        None => StateRecord::Damaged(format!("{}: no boot id", path.display())),
    }
}

/// Reads the boot id of the kernel at `path`.
///
/// # Errors
///
/// The path and the error of the read, or a file with no boot id.
pub fn read_boot_id(path: &Path) -> Result<String, String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(STATE_RECORD_LIMIT_BYTES).read_to_end(&mut bytes))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    parse_boot_id(&bytes).ok_or_else(|| format!("{}: no boot id", path.display()))
}

/// Writes the state record of `boot_id` with `line` to `path`, as temp
/// file, fsync, rename.
///
/// # Errors
///
/// The path and the error of the write.
pub fn write_state_record(path: &Path, boot_id: &str, line: &str) -> Result<(), String> {
    crate::atomic::write(path, &state_record_bytes(boot_id, line))
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn is_uuid(text: &str) -> bool {
    text.len() == BOOT_ID_LEN
        && text.char_indices().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

#[cfg(test)]
mod tests;
