//! The clean-unload marker: a file under `state/` that says that the last
//! session of a set of core folders ended with a clean unload. The launch
//! takes it before the core opens, and the session writes it again only
//! after `retro_unload_game` returns at a normal quit. So a crash, a power
//! cut or a failed launch leaves no marker, and the next launch trusts no
//! file that the core wrote in place.

use std::io;
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};

use super::fs::{DiskFs, EntryKind, SaveFs, parent_of, write_atomic};
use super::kept_files::LastEnd;

/// The longest marker that a launch reads, in bytes. A longer one is not
/// a marker that NEPTRON wrote.
pub const CLEAN_MARKER_MAX_BYTES: usize = 16 * 1024;

/// The marker of one session: where it goes and what it says. It writes
/// itself when it drops after [`CleanUnload::quit`], and the session holds
/// it as its last field, so it drops after the core host has unloaded the
/// game.
#[derive(Debug)]
pub(crate) struct CleanUnload {
    marker: Option<(PathBuf, Vec<u8>)>,
    quit: bool,
}

impl CleanUnload {
    /// A session with no marker.
    pub(crate) fn none() -> Self {
        Self {
            marker: None,
            quit: false,
        }
    }

    /// Takes the marker at `path` before the core opens: reads it, removes
    /// it and syncs its folder. The last end is [`LastEnd::Clean`] only when
    /// the marker names these two folders.
    ///
    /// # Errors
    ///
    /// An error of the file system other than a missing marker: the
    /// launch must not open the core while an old marker can stay.
    pub(crate) fn take(
        fs: &impl SaveFs,
        path: &Path,
        save_dir: &Path,
        system_dir: &Path,
    ) -> io::Result<(Self, LastEnd)> {
        let text = marker_text(save_dir, system_dir);
        let found = match fs.kind(path)? {
            None => None,
            Some(EntryKind::File) => fs.read(path, CLEAN_MARKER_MAX_BYTES).ok().flatten(),
            Some(_) => Some(Vec::new()),
        };
        let last_end = match found {
            None => LastEnd::Unknown,
            Some(found) => {
                fs.remove(path)?;
                fs.sync_folder(parent_of(path))?;
                if found == text {
                    LastEnd::Clean
                } else {
                    LastEnd::Unknown
                }
            }
        };
        let unload = Self {
            marker: Some((path.to_owned(), text)),
            quit: false,
        };
        Ok((unload, last_end))
    }

    /// The session quits: the marker is written when this drops, after the
    /// unload.
    pub(crate) fn quit(&mut self) {
        self.quit = true;
    }
}

impl Drop for CleanUnload {
    fn drop(&mut self) {
        let (true, Some((path, text))) = (self.quit, &self.marker) else {
            return;
        };
        // A drop cannot return the error. With no marker, the next launch
        // only keeps more copies, so the line on stderr is enough.
        if let Err(e) = write_marker(&DiskFs, path, text) {
            eprintln!(
                "neptron-session: no clean-unload marker at {}: {e}",
                path.display()
            );
        }
    }
}

/// What the marker says: the format, then the two folders.
fn marker_text(save_dir: &Path, system_dir: &Path) -> Vec<u8> {
    let mut text = b"neptron clean unload 1\nsave ".to_vec();
    text.extend_from_slice(save_dir.as_os_str().as_bytes());
    text.extend_from_slice(b"\nsystem ");
    text.extend_from_slice(system_dir.as_os_str().as_bytes());
    text.push(b'\n');
    text
}

/// Writes the marker as temp file, fsync, rename, folder sync, in a folder
/// that it makes when it is missing.
fn write_marker(fs: &impl SaveFs, path: &Path, text: &[u8]) -> io::Result<()> {
    fs.make_folder(parent_of(path))?;
    write_atomic(fs, path, text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::saves::fake::FakeFs;

    #[test]
    fn a_marker_of_the_same_folders_is_a_clean_end_and_is_removed() {
        let fs = FakeFs::with_folders(&["/state", "/state/clean-unload"]);
        let text = marker_text(Path::new("/s"), Path::new("/sys"));
        fs.add_file("/state/clean-unload/dc", &text);
        let path = Path::new("/state/clean-unload/dc");
        let (_, end) = CleanUnload::take(&fs, path, Path::new("/s"), Path::new("/sys")).unwrap();
        assert_eq!(end, LastEnd::Clean);
        assert_eq!(fs.file("/state/clean-unload/dc"), None);
    }

    #[test]
    fn a_missing_or_other_marker_is_no_clean_end() {
        let fs = FakeFs::with_folders(&["/state", "/state/clean-unload"]);
        let path = Path::new("/state/clean-unload/dc");
        let (_, end) = CleanUnload::take(&fs, path, Path::new("/s"), Path::new("/sys")).unwrap();
        assert_eq!(end, LastEnd::Unknown);
        let other = marker_text(Path::new("/other"), Path::new("/sys"));
        fs.add_file("/state/clean-unload/dc", &other);
        let (_, end) = CleanUnload::take(&fs, path, Path::new("/s"), Path::new("/sys")).unwrap();
        assert_eq!(end, LastEnd::Unknown, "another save folder");
        assert_eq!(fs.file("/state/clean-unload/dc"), None);
    }

    #[test]
    fn a_marker_that_cannot_be_removed_stops_the_take() {
        let fs = FakeFs::with_folders(&["/state", "/state/clean-unload"]);
        fs.add_file("/state/clean-unload/dc", b"x");
        fs.disk().read_only = Some(PathBuf::from("/state/clean-unload"));
        let path = Path::new("/state/clean-unload/dc");
        assert!(CleanUnload::take(&fs, path, Path::new("/s"), Path::new("/sys")).is_err());
    }

    #[test]
    fn the_marker_is_written_in_a_folder_it_makes() {
        let fs = FakeFs::with_folders(&["/state"]);
        let path = Path::new("/state/clean-unload/dc");
        let text = marker_text(Path::new("/s"), Path::new("/sys"));
        write_marker(&fs, path, &text).unwrap();
        assert_eq!(fs.file("/state/clean-unload/dc"), Some(text));
    }
}
