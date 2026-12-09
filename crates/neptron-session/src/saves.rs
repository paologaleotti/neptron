//! The saves on the share partition (`docs/spec/saves-on-share.md`): the
//! write probe, the move from the internal folder, the launch rule with
//! the last good copy, and the writes of save RAM with the switch to the
//! internal folder when the share fails. The file system is a trait, so
//! the tests stop at every step on a disk in memory.

mod choice;
mod clean_unload;
#[cfg(test)]
mod fake;
mod fs;
mod guarded;
mod kept;
mod kept_files;
mod moving;
mod prepare;
mod probe;
mod record;

pub use choice::{Choice, FileFact, Load, Place, SaveFacts, choose, place};
pub use clean_unload::CLEAN_MARKER_MAX_BYTES;
pub(crate) use clean_unload::CleanUnload;
pub use fs::{DiskFs, EntryKind, SaveFs};
pub use guarded::{SavePaths, SaveTarget, TargetError, WriteNote};
pub use kept::{KEPT_COPIES_MAX, kept_name};
pub use kept_files::{
    KEPT_COPY_SUFFIX, KEPT_FILE_MAX_BYTES, KeptFiles, KeptReport, LastEnd, keep_copies,
};
pub use moving::{
    MAX_MOVE_FILE_BYTES, MoveReport, Moved, SaveFolders, move_file, move_saves, proven_unchanged,
};
pub use prepare::{PrepareError, Prepared, SaveRoots, game_place, prepare, states_of};
pub use probe::{PROBE_BYTES, PROBE_FILE, ProbeError, ShareMount, probe, share_works};
pub use record::{RECORD_BYTES, RECORD_MAGIC, RECORD_VERSION, WriteRecord};

/// The name ending of a save RAM file.
pub const SAVE_RAM_SUFFIX: &str = ".srm";
/// The name ending of the states folder of a game.
pub const STATES_SUFFIX: &str = ".states";
/// The name ending of the write-intent note beside a last good copy.
pub const LAST_GOOD_RECORD_SUFFIX: &str = ".write";
/// The longest write-intent note that the launch reads, in bytes.
pub const RECORD_MAX_BYTES: usize = 4096;
