//! The kept copy: a file that NEPTRON keeps beside another one so that
//! nothing is overwritten, under the name `<name>.kept-<n>`.

use std::io;
use std::path::{Path, PathBuf};

use super::fs::{SaveFs, parent_of, remove_if_there, with_suffix};

/// The highest `n` of a kept name that NEPTRON tries. A folder with this
/// many kept copies of one file gets no more: the file stays where it is.
pub const KEPT_COPIES_MAX: u32 = 999;

/// The kept name `n` of `path`: its name followed by `.kept-<n>`.
pub fn kept_name(path: &Path, n: u32) -> PathBuf {
    with_suffix(path, &format!(".kept-{n}"))
}

/// Where a kept copy of `bytes` beside `path` goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum KeptSlot {
    /// A kept copy with these bytes is there already.
    Done(PathBuf),
    /// This name is free.
    Free(PathBuf),
}

/// Finds the kept name for `bytes` beside `path`: the first one that holds
/// the same bytes, or else the first free one. A name that holds other
/// bytes, or that does not read, is skipped.
///
/// # Errors
///
/// An error of the file system other than a read of a kept name, or no
/// free name up to [`KEPT_COPIES_MAX`].
pub(crate) fn kept_slot(
    fs: &impl SaveFs,
    path: &Path,
    bytes: &[u8],
    max_bytes: usize,
) -> io::Result<KeptSlot> {
    for n in 1..=KEPT_COPIES_MAX {
        let name = kept_name(path, n);
        if fs.kind(&name)?.is_none() {
            return Ok(KeptSlot::Free(name));
        }
        if fs.read(&name, max_bytes).ok().flatten().as_deref() == Some(bytes) {
            return Ok(KeptSlot::Done(name));
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        format!(
            "{} has {KEPT_COPIES_MAX} kept copies already",
            path.display()
        ),
    ))
}

/// Writes `bytes` to the free name `to`: `<to>.tmp` (a left one removed
/// first), synced, renamed to `to` with no replace, and the folder
/// synced. A file that appears at `to` meanwhile makes the rename fail,
/// and nothing is replaced.
pub(crate) fn write_no_replace(fs: &impl SaveFs, to: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = with_suffix(to, ".tmp");
    remove_if_there(fs, &tmp)?;
    fs.write_new(&tmp, bytes)?;
    fs.rename_no_replace(&tmp, to)?;
    fs.sync_folder(parent_of(to))
}

/// Keeps a copy of `bytes` beside `path` under a kept name, once: a kept
/// copy with the same bytes is used again. Returns its path.
pub(crate) fn keep_copy(
    fs: &impl SaveFs,
    path: &Path,
    bytes: &[u8],
    max_bytes: usize,
) -> io::Result<PathBuf> {
    match kept_slot(fs, path, bytes, max_bytes)? {
        KeptSlot::Done(name) => Ok(name),
        KeptSlot::Free(name) => {
            write_no_replace(fs, &name, bytes)?;
            Ok(name)
        }
    }
}

/// Renames the file `path` that does not read to its first free kept
/// name, with no replace. Returns the new path.
pub(crate) fn set_aside(fs: &impl SaveFs, path: &Path) -> io::Result<PathBuf> {
    for n in 1..=KEPT_COPIES_MAX {
        let name = kept_name(path, n);
        if fs.kind(&name)?.is_some() {
            continue;
        }
        fs.rename_no_replace(path, &name)?;
        fs.sync_folder(parent_of(path))?;
        return Ok(name);
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        format!(
            "{} has {KEPT_COPIES_MAX} kept copies already",
            path.display()
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::super::fake::FakeFs;
    use super::*;

    #[test]
    fn a_kept_name_never_replaces_a_file() {
        let fs = FakeFs::with_folders(&["/share/saves/nes"]);
        fs.disk().no_case = Some(PathBuf::from("/share"));
        let save = Path::new("/share/saves/nes/Zelda.srm");
        fs.add_file("/share/saves/nes/ZELDA.SRM.KEPT-1", b"user file");
        let kept = keep_copy(&fs, save, b"mine", 64).unwrap();
        assert_eq!(kept, PathBuf::from("/share/saves/nes/Zelda.srm.kept-2"));
        assert_eq!(
            fs.file("/share/saves/nes/zelda.srm.kept-1").as_deref(),
            Some(&b"user file"[..])
        );
        assert_eq!(keep_copy(&fs, save, b"mine", 64).unwrap(), kept, "once");
        assert_eq!(fs.files().len(), 2);
    }

    #[test]
    fn a_rename_with_no_replace_never_takes_a_place() {
        let fs = FakeFs::with_folders(&["/s"]);
        fs.add_file("/s/a.tmp", b"new");
        fs.add_file("/s/a", b"old");
        let e = write_no_replace(&fs, Path::new("/s/a"), b"new").unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs.file("/s/a").as_deref(), Some(&b"old"[..]));
    }

    #[test]
    fn a_file_that_does_not_read_is_set_aside() {
        let fs = FakeFs::with_folders(&["/s"]);
        fs.add_file("/s/a.srm", b"bad");
        fs.add_file("/s/a.srm.kept-1", b"other");
        let aside = set_aside(&fs, Path::new("/s/a.srm")).unwrap();
        assert_eq!(aside, PathBuf::from("/s/a.srm.kept-2"));
        assert_eq!(fs.file("/s/a.srm"), None);
        assert_eq!(fs.file("/s/a.srm.kept-2").as_deref(), Some(&b"bad"[..]));
    }
}
