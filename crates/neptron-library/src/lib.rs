//! ROM scan, index cache, and core and system metadata.
//!
//! See the crate README for the scan rules, the sort order and the cache format.

#![forbid(unsafe_code)]

pub mod arcade;
pub mod bios;
pub mod cache;
mod catalog;
mod changes;
pub mod disc;
mod folders;
mod index;
mod scan;
#[cfg(test)]
mod test_dir;
mod worker;

pub use catalog::{
    AfterLoadSound, Apply, Catalog, CatalogError, CoreDef, DEFINITION_FORMAT, INTERNAL_SCALE_MAX,
    IgnoreReason, IgnoredValue, InternalResolution, MACHINE_CLASSES, MachineClass, MachineTables,
    NATIVE_LINES_MAX, OPTION_HELP_MAX_CHARS, OPTION_LABEL_MAX_CHARS, OptionClass, OptionSpec,
    PAD_NAME_MAX_CHARS, PadDevice, ResolvedOptions, STATES_AFTER_LOAD_FRAMES_MAX, ShownOption,
    ShownValue, Source, StatesAfterLoad, SystemDef, UserLevel, UserValues, VALUE_LABEL_MAX_CHARS,
};
pub use changes::{Changes, changes};
pub use folders::{FolderStamp, MTIME_TRUST_WINDOW_NS, Mtime, trusted};
pub use index::{Game, Index, MAX_TEXT_BYTES, Marks, SystemGames, compare_names};
pub use scan::{
    MAX_FOLDER_DEPTH, MAX_REPORTED_ENTRIES, ScanError, ScanOutcome, ScanProgress, ScanReport,
    Unreadable, ensure_system_folders, refresh, scan,
};
pub use worker::ScanWorker;
