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
    Catalog, CatalogError, CoreDef, DEFINITION_FORMAT, INTERNAL_SCALE_MAX, InternalResolution,
    NATIVE_LINES_MAX, PAD_NAME_MAX_CHARS, PadDevice, Source, SystemDef,
};
pub use changes::{Changes, changes};
pub use folders::{FolderStamp, MTIME_TRUST_WINDOW_NS, Mtime, trusted};
pub use index::{Game, Index, MAX_TEXT_BYTES, Marks, SystemGames, compare_names};
pub use scan::{
    MAX_FOLDER_DEPTH, MAX_REPORTED_ENTRIES, ScanError, ScanOutcome, ScanProgress, ScanReport,
    Unreadable, ensure_system_folders, refresh, scan,
};
pub use worker::ScanWorker;
