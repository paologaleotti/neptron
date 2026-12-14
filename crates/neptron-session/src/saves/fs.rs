//! The file system calls of the saves, as a trait, so the tests can stop
//! at any call, fill the disk, make it read-only and compare names with no
//! case as exFAT does.

use std::ffi::OsString;
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};

/// What is at a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum EntryKind {
    /// A regular file.
    File,
    /// A folder.
    Folder,
    /// A link, a device or anything else. NEPTRON never follows or moves
    /// it.
    Other,
}

/// The file system calls of the saves. The real one is [`DiskFs`].
pub trait SaveFs {
    /// Reads the regular file `path`, at most `max` bytes. `None` when it
    /// is missing. A link, a file that is not regular, a read error and a
    /// file longer than `max` are errors.
    fn read(&self, path: &Path, max: usize) -> io::Result<Option<Vec<u8>>>;
    /// What is at `path`, with no link followed. `None` when nothing is.
    fn kind(&self, path: &Path) -> io::Result<Option<EntryKind>>;
    /// The names in the folder `dir` and what each is.
    fn list(&self, dir: &Path) -> io::Result<Vec<(OsString, EntryKind)>>;
    /// Makes the folder `dir`. A folder there is fine; a link or a file is
    /// an error. The parent must exist. Syncs the parent after a new one.
    fn make_folder(&self, dir: &Path) -> io::Result<()>;
    /// Makes `path` with `create_new`, writes `bytes` and syncs the file.
    fn write_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()>;
    /// Renames `from` over `to`.
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    /// Renames `from` to `to`, and fails with `AlreadyExists` when a file
    /// is at `to`: it never takes the place of a file.
    fn rename_no_replace(&self, from: &Path, to: &Path) -> io::Result<()>;
    /// Removes the file `path`. A missing file is `NotFound`.
    fn remove(&self, path: &Path) -> io::Result<()>;
    /// Removes the folder `dir` only when it holds no entry: a folder
    /// with any entry, a hidden one included, fails with
    /// `DirectoryNotEmpty` (or `AlreadyExists`, which POSIX allows) and
    /// loses nothing. A link at `dir` is not followed and fails. A missing
    /// folder is `NotFound`.
    fn remove_empty_folder(&self, dir: &Path) -> io::Result<()>;
    /// Syncs the folder `dir`.
    fn sync_folder(&self, dir: &Path) -> io::Result<()>;
    /// Syncs the regular file `path`.
    fn sync_file(&self, path: &Path) -> io::Result<()>;
}

/// The file system of the machine.
#[derive(Debug, Clone, Copy, Default)]
pub struct DiskFs;

impl SaveFs for DiskFs {
    fn read(&self, path: &Path, max: usize) -> io::Result<Option<Vec<u8>>> {
        let meta = match std::fs::symlink_metadata(path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        if !meta.is_file() {
            return Err(not_regular());
        }
        let file = std::fs::File::open(path)?;
        let mut bytes = Vec::new();
        // The file can grow after the check; the bound still holds.
        file.take(max as u64 + 1).read_to_end(&mut bytes)?;
        if bytes.len() > max {
            return Err(too_large(max));
        }
        Ok(Some(bytes))
    }

    fn kind(&self, path: &Path) -> io::Result<Option<EntryKind>> {
        match std::fs::symlink_metadata(path) {
            Ok(meta) => Ok(Some(kind_of(&meta.file_type()))),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn list(&self, dir: &Path) -> io::Result<Vec<(OsString, EntryKind)>> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            out.push((entry.file_name(), kind_of(&entry.file_type()?)));
        }
        out.sort();
        Ok(out)
    }

    fn make_folder(&self, dir: &Path) -> io::Result<()> {
        match self.kind(dir)? {
            Some(EntryKind::Folder) => Ok(()),
            Some(_) => Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "a link or a file is at the path of a save folder",
            )),
            None => {
                std::fs::create_dir(dir)?;
                self.sync_folder(parent_of(dir))
            }
        }
    }

    fn write_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?;
        file.write_all(bytes)?;
        file.sync_all()
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        std::fs::rename(from, to)
    }

    fn rename_no_replace(&self, from: &Path, to: &Path) -> io::Result<()> {
        use rustix::fs::{CWD, RenameFlags, renameat_with};
        renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE).map_err(io::Error::from)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        std::fs::remove_file(path)
    }

    fn remove_empty_folder(&self, dir: &Path) -> io::Result<()> {
        // `rmdir(2)`: the kernel refuses a folder that holds an entry, and
        // a link (`ENOTDIR`), in the same call that removes, so no entry
        // that appears after a check can go with the folder.
        std::fs::remove_dir(dir)
    }

    fn sync_folder(&self, dir: &Path) -> io::Result<()> {
        std::fs::File::open(dir)?.sync_all()
    }

    fn sync_file(&self, path: &Path) -> io::Result<()> {
        std::fs::File::open(path)?.sync_all()
    }
}

/// The folder of `path`, `.` for a bare name.
pub(crate) fn parent_of(path: &Path) -> &Path {
    match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    }
}

/// `path` with `suffix` after its file name.
pub(crate) fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// The error of a path that is a link or not a regular file.
pub(crate) fn not_regular() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "a link or not a regular file is at the path of a save",
    )
}

/// The error of a file longer than its limit.
pub(crate) fn too_large(max: usize) -> io::Error {
    io::Error::new(
        io::ErrorKind::FileTooLarge,
        format!("the file is longer than {max} bytes"),
    )
}

/// Writes `bytes` to `path` so that a stop leaves the old file or the new
/// file: `<path>.tmp` (a left one removed first, made with `create_new`,
/// synced), renamed over `path`, then the folder synced.
pub(crate) fn write_atomic(fs: &impl SaveFs, path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = with_suffix(path, ".tmp");
    remove_if_there(fs, &tmp)?;
    fs.write_new(&tmp, bytes)?;
    fs.rename(&tmp, path)?;
    fs.sync_folder(parent_of(path))
}

/// Removes `path`; a missing file is fine.
pub(crate) fn remove_if_there(fs: &impl SaveFs, path: &Path) -> io::Result<()> {
    match fs.remove(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn kind_of(kind: &std::fs::FileType) -> EntryKind {
    if kind.is_file() {
        EntryKind::File
    } else if kind.is_dir() {
        EntryKind::Folder
    } else {
        EntryKind::Other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("neptron-saves-fs-{}-{name}", std::process::id()));
        // A leftover of an earlier run with the same process id; absence is
        // fine.
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_disk_writes_reads_and_never_replaces_with_no_replace() {
        let dir = temp_dir("disk");
        let fs = DiskFs;
        let a = dir.join("a.srm");
        write_atomic(&fs, &a, b"one").unwrap();
        assert_eq!(fs.read(&a, 16).unwrap().as_deref(), Some(&b"one"[..]));
        assert!(fs.read(&a, 2).is_err(), "longer than the limit");
        assert_eq!(fs.read(&dir.join("none"), 16).unwrap(), None);
        fs.write_new(&dir.join("b"), b"two").unwrap();
        let refused = fs.rename_no_replace(&dir.join("b"), &a).unwrap_err();
        assert_eq!(refused.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&a).unwrap(), b"one");
        fs.rename_no_replace(&dir.join("b"), &dir.join("c"))
            .unwrap();
        assert_eq!(std::fs::read(dir.join("c")).unwrap(), b"two");
        std::os::unix::fs::symlink(&a, dir.join("link")).unwrap();
        assert!(
            fs.read(&dir.join("link"), 16).is_err(),
            "a link is not read"
        );
        assert_eq!(fs.kind(&dir.join("link")).unwrap(), Some(EntryKind::Other));
        fs.make_folder(&dir.join("f")).unwrap();
        fs.make_folder(&dir.join("f")).unwrap();
        assert!(fs.make_folder(&dir.join("link")).is_err());
        let names: Vec<_> = fs.list(&dir).unwrap().into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["a.srm", "c", "f", "link"]);
        std::fs::write(dir.join("f/.hidden"), b"").unwrap();
        let holds = fs.remove_empty_folder(&dir.join("f")).unwrap_err();
        assert!(
            matches!(
                holds.kind(),
                io::ErrorKind::DirectoryNotEmpty | io::ErrorKind::AlreadyExists
            ),
            "{holds:?}"
        );
        assert!(dir.join("f/.hidden").exists(), "a hidden file stays");
        assert!(
            fs.remove_empty_folder(&dir.join("link")).is_err(),
            "a link is not removed as a folder"
        );
        assert_eq!(fs.kind(&dir.join("link")).unwrap(), Some(EntryKind::Other));
        std::fs::create_dir(dir.join("empty")).unwrap();
        std::os::unix::fs::symlink(dir.join("empty"), dir.join("folder-link")).unwrap();
        assert_eq!(
            fs.remove_empty_folder(&dir.join("folder-link"))
                .unwrap_err()
                .kind(),
            io::ErrorKind::NotADirectory,
            "a link to an empty folder is not followed"
        );
        assert!(dir.join("empty").is_dir());
        std::fs::remove_file(dir.join("f/.hidden")).unwrap();
        fs.remove_empty_folder(&dir.join("f")).unwrap();
        assert_eq!(fs.kind(&dir.join("f")).unwrap(), None);
        assert_eq!(
            fs.remove_empty_folder(&dir.join("f")).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
