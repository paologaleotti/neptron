//! A file system in memory for the tests: it can stop at any change, be
//! full, be read-only, refuse a path, fail a read, and compare the names
//! below one folder with no case, as exFAT does.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use super::fs::{EntryKind, SaveFs, not_regular, parent_of, too_large};

/// The disk of a [`FakeFs`].
#[derive(Debug, Default)]
pub(crate) struct Disk {
    pub(crate) files: BTreeMap<PathBuf, Vec<u8>>,
    pub(crate) folders: BTreeSet<PathBuf>,
    /// Free bytes below `limited`; every file there takes its length.
    pub(crate) free: u64,
    /// The folder whose free space `free` counts. Elsewhere space has no
    /// end.
    pub(crate) limited: Option<PathBuf>,
    /// Changes below this folder fail with `EROFS`.
    pub(crate) read_only: Option<PathBuf>,
    /// Below this folder names compare with no case.
    pub(crate) no_case: Option<PathBuf>,
    /// A create or a rename to one of these paths fails with `EINVAL`, as
    /// exFAT refuses a name.
    pub(crate) refused: BTreeSet<PathBuf>,
    /// A read of one of these paths fails with `EIO`.
    pub(crate) unreadable: BTreeSet<PathBuf>,
    /// The removal of one of these folders fails with `EIO`.
    pub(crate) stuck: BTreeSet<PathBuf>,
    /// The changes made so far.
    pub(crate) changes: u64,
    /// The change of this number and every later one fail: the process
    /// stopped there.
    pub(crate) stop_at: Option<u64>,
}

/// A file system in memory, shared between clones.
#[derive(Debug, Clone, Default)]
pub(crate) struct FakeFs(pub(crate) Arc<Mutex<Disk>>);

fn os_error(code: i32) -> io::Error {
    io::Error::from_raw_os_error(code)
}

const EROFS: i32 = 30;
const ENOSPC: i32 = 28;
const EINVAL: i32 = 22;
const EIO: i32 = 5;

impl FakeFs {
    /// A disk with these folders.
    pub(crate) fn with_folders(folders: &[&str]) -> Self {
        let fs = Self::default();
        for folder in folders {
            fs.add_folder(folder);
        }
        fs
    }

    pub(crate) fn disk(&self) -> MutexGuard<'_, Disk> {
        // A test that panicked with the lock held fails anyway.
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Adds a folder and every folder above it.
    pub(crate) fn add_folder(&self, folder: &str) {
        let mut disk = self.disk();
        for at in Path::new(folder).ancestors() {
            if !at.as_os_str().is_empty() {
                disk.folders.insert(at.to_owned());
            }
        }
    }

    /// Adds a file, with its folders.
    pub(crate) fn add_file(&self, path: &str, bytes: &[u8]) {
        if let Some(parent) = Path::new(path).parent() {
            self.add_folder(&parent.to_string_lossy());
        }
        self.disk()
            .files
            .insert(PathBuf::from(path), bytes.to_vec());
    }

    /// The bytes of a file, found as the disk finds names.
    pub(crate) fn file(&self, path: &str) -> Option<Vec<u8>> {
        let disk = self.disk();
        disk.find_file(Path::new(path))
            .map(|p| disk.files[&p].clone())
    }

    /// Every file, with its bytes.
    pub(crate) fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        self.disk().files.clone()
    }
}

impl Disk {
    fn same(&self, a: &Path, b: &Path) -> bool {
        match &self.no_case {
            Some(root) if a.starts_with(root) && b.starts_with(root) => {
                a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
            }
            _ => a == b,
        }
    }

    fn find_file(&self, path: &Path) -> Option<PathBuf> {
        self.files.keys().find(|p| self.same(p, path)).cloned()
    }

    fn find_folder(&self, path: &Path) -> Option<PathBuf> {
        self.folders.iter().find(|p| self.same(p, path)).cloned()
    }

    /// Counts a change, and fails it when the process stopped.
    fn change(&mut self, path: &Path) -> io::Result<()> {
        let n = self.changes;
        self.changes += 1;
        if self.stop_at.is_some_and(|stop| n >= stop) {
            return Err(io::Error::other("stopped"));
        }
        if self.read_only.as_ref().is_some_and(|r| path.starts_with(r)) {
            return Err(os_error(EROFS));
        }
        Ok(())
    }

    fn room(&self, path: &Path) -> Option<u64> {
        self.limited
            .as_ref()
            .filter(|l| path.starts_with(l))
            .map(|_| self.free)
    }

    fn take(&mut self, path: &Path, bytes: u64) {
        if self.room(path).is_some() {
            self.free -= bytes;
        }
    }

    fn give(&mut self, path: &Path, bytes: u64) {
        if self.room(path).is_some() {
            self.free += bytes;
        }
    }

    fn parent_is_folder(&self, path: &Path) -> io::Result<()> {
        if self.find_folder(parent_of(path)).is_some() {
            Ok(())
        } else {
            Err(io::ErrorKind::NotFound.into())
        }
    }
}

impl SaveFs for FakeFs {
    fn read(&self, path: &Path, max: usize) -> io::Result<Option<Vec<u8>>> {
        let disk = self.disk();
        if disk.unreadable.iter().any(|p| disk.same(p, path)) {
            return Err(os_error(EIO));
        }
        if disk.find_folder(path).is_some() {
            return Err(not_regular());
        }
        match disk.find_file(path) {
            None => Ok(None),
            Some(p) if disk.files[&p].len() > max => Err(too_large(max)),
            Some(p) => Ok(Some(disk.files[&p].clone())),
        }
    }

    fn kind(&self, path: &Path) -> io::Result<Option<EntryKind>> {
        let disk = self.disk();
        Ok(if disk.find_file(path).is_some() {
            Some(EntryKind::File)
        } else if disk.find_folder(path).is_some() {
            Some(EntryKind::Folder)
        } else {
            None
        })
    }

    fn list(&self, dir: &Path) -> io::Result<Vec<(OsString, EntryKind)>> {
        let disk = self.disk();
        let dir = disk.find_folder(dir).ok_or(io::ErrorKind::NotFound)?;
        let name = |p: &PathBuf| p.file_name().map(std::ffi::OsStr::to_owned);
        let mut out: Vec<(OsString, EntryKind)> = disk
            .files
            .keys()
            .filter(|p| p.parent() == Some(dir.as_path()))
            .filter_map(|p| name(p).map(|n| (n, EntryKind::File)))
            .chain(
                disk.folders
                    .iter()
                    .filter(|p| p.parent() == Some(dir.as_path()))
                    .filter_map(|p| name(p).map(|n| (n, EntryKind::Folder))),
            )
            .collect();
        out.sort();
        Ok(out)
    }

    fn make_folder(&self, dir: &Path) -> io::Result<()> {
        let mut disk = self.disk();
        if disk.find_folder(dir).is_some() {
            return Ok(());
        }
        if disk.find_file(dir).is_some() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        disk.parent_is_folder(dir)?;
        disk.change(dir)?;
        if disk.refused.iter().any(|p| p == dir) {
            return Err(os_error(EINVAL));
        }
        disk.folders.insert(dir.to_owned());
        Ok(())
    }

    fn write_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let mut disk = self.disk();
        disk.parent_is_folder(path)?;
        disk.change(path)?;
        if disk.refused.iter().any(|p| p == path) {
            return Err(os_error(EINVAL));
        }
        if disk.find_file(path).is_some() || disk.find_folder(path).is_some() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        let room = disk.room(path).unwrap_or(u64::MAX);
        let len = (bytes.len() as u64).min(room);
        disk.take(path, len);
        // `len` is at most `bytes.len()`.
        disk.files
            .insert(path.to_owned(), bytes[..len as usize].to_vec());
        if len < bytes.len() as u64 {
            return Err(os_error(ENOSPC));
        }
        // The sync is a change of its own, so a test can stop between the
        // write and the sync.
        disk.change(path)
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        let mut disk = self.disk();
        disk.change(to)?;
        if disk.refused.iter().any(|p| p == to) {
            return Err(os_error(EINVAL));
        }
        let from = disk.find_file(from).ok_or(io::ErrorKind::NotFound)?;
        let bytes = disk.files.remove(&from).unwrap_or_default();
        if let Some(old) = disk.find_file(to) {
            let old_bytes = disk.files.remove(&old).unwrap_or_default();
            disk.give(&old, old_bytes.len() as u64);
        }
        disk.files.insert(to.to_owned(), bytes);
        Ok(())
    }

    fn rename_no_replace(&self, from: &Path, to: &Path) -> io::Result<()> {
        {
            let disk = self.disk();
            if disk.find_file(to).is_some() || disk.find_folder(to).is_some() {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
        }
        self.rename(from, to)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        let mut disk = self.disk();
        let found = disk.find_file(path).ok_or(io::ErrorKind::NotFound)?;
        disk.change(path)?;
        let bytes = disk.files.remove(&found).unwrap_or_default();
        disk.give(&found, bytes.len() as u64);
        Ok(())
    }

    fn remove_empty_folder(&self, dir: &Path) -> io::Result<()> {
        let mut disk = self.disk();
        if disk.find_file(dir).is_some() {
            return Err(io::ErrorKind::NotADirectory.into());
        }
        let found = disk.find_folder(dir).ok_or(io::ErrorKind::NotFound)?;
        // The attempt counts as a change also when the folder holds an
        // entry, so the stop tests stop at each removal that the walk
        // tries, as a process can stop in any rmdir call.
        disk.change(&found)?;
        if disk.stuck.iter().any(|p| disk.same(p, &found)) {
            return Err(os_error(EIO));
        }
        let inside = |p: &PathBuf| p.parent().is_some_and(|q| disk.same(q, &found));
        if disk.files.keys().any(inside) || disk.folders.iter().any(inside) {
            return Err(io::ErrorKind::DirectoryNotEmpty.into());
        }
        disk.folders.remove(&found);
        Ok(())
    }

    fn sync_folder(&self, dir: &Path) -> io::Result<()> {
        let mut disk = self.disk();
        if disk.find_folder(dir).is_none() {
            return Err(io::ErrorKind::NotFound.into());
        }
        disk.change(dir)
    }

    fn sync_file(&self, path: &Path) -> io::Result<()> {
        let mut disk = self.disk();
        if disk.find_file(path).is_none() {
            return Err(io::ErrorKind::NotFound.into());
        }
        disk.change(path)
    }
}
