//! The writes of one save RAM file, for the writer thread: on the share
//! with the write record and the last good copy, or inside; the switch to
//! the internal folder when the share fails; and the copy of a file that a
//! computer changed during play.

use std::io;
use std::path::{Path, PathBuf};

use super::LAST_GOOD_RECORD_SUFFIX;
use super::fs::{SaveFs, parent_of, remove_if_there, with_suffix, write_atomic};
use super::kept::keep_copy;
use super::record::WriteRecord;

/// The largest save file, in bytes, as the host reads it.
const MAX_BYTES: usize = neptron_libretro::MAX_SAVE_RAM_BYTES;

/// The paths of one save RAM file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavePaths {
    /// The file on the share. `None` when the session plays inside from
    /// its launch.
    pub share: Option<PathBuf>,
    /// The file in the internal folder.
    pub internal: PathBuf,
    /// The last good copy, on the internal partition.
    pub last_good: PathBuf,
}

/// A failure of a write.
#[derive(Debug, thiserror::Error)]
#[error("cannot write {path} ({step}): {source}")]
pub struct TargetError {
    /// The file.
    pub path: PathBuf,
    /// The step.
    pub step: &'static str,
    /// The cause.
    #[source]
    pub source: io::Error,
}

/// What a good write did besides the write.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WriteNote {
    /// The share failed at this write, and the write went inside. The
    /// error of the share.
    pub went_inside: Option<String>,
    /// A share file that a computer changed was kept under this name.
    pub kept: Option<PathBuf>,
    /// A step on the internal partition failed (the record or the last
    /// good copy); the save is on the share.
    pub guard_issue: Option<String>,
}

/// The writes of one save RAM file. The writer thread owns it.
#[derive(Debug)]
pub struct SaveTarget<F> {
    fs: F,
    paths: SavePaths,
    inside: bool,
    /// The bytes that the share file holds as far as the session knows:
    /// the file loaded at launch, then each write.
    known: Vec<u8>,
    /// The first write of the session made its backup.
    backed_up: bool,
}

impl<F: SaveFs> SaveTarget<F> {
    /// The target of a session. `loaded` is the file as the launch loaded
    /// it from the place of the session.
    pub fn new(fs: F, paths: SavePaths, loaded: &[u8]) -> Self {
        let inside = paths.share.is_none();
        Self {
            fs,
            paths,
            inside,
            known: loaded.to_vec(),
            backed_up: false,
        }
    }

    /// True when the writes go to the internal folder.
    pub fn inside(&self) -> bool {
        self.inside
    }

    /// The file that the writes go to now.
    pub fn path(&self) -> &Path {
        match (&self.paths.share, self.inside) {
            (Some(share), false) => share,
            _ => &self.paths.internal,
        }
    }

    /// Writes `bytes`. On the share (`docs/spec/saves-on-share.md`,
    /// section 6): keeps a file that a computer changed, writes the
    /// record, makes the backup at the first write, writes the file, the
    /// last good copy, and removes the record. A failed step on the share
    /// writes the same bytes inside, and every later write goes there.
    ///
    /// # Errors
    ///
    /// [`TargetError`] when the write inside fails too, or inside from the
    /// start.
    pub fn write(&mut self, bytes: &[u8]) -> Result<WriteNote, TargetError> {
        let mut note = WriteNote::default();
        if !self.inside
            && let Some(share) = self.paths.share.clone()
        {
            match self.write_share(&share, bytes, &mut note) {
                Ok(()) => return Ok(note),
                Err(e) => {
                    note.went_inside = Some(e.to_string());
                    self.inside = true;
                    self.backed_up = false;
                }
            }
        }
        let internal = self.paths.internal.clone();
        self.write_with_backup(&internal, bytes)?;
        Ok(note)
    }

    /// Copies the file of the place to its `.bak`, after the writes before
    /// it: the backup before a save state loads.
    ///
    /// # Errors
    ///
    /// [`TargetError`] for a failed copy.
    pub fn back_up(&mut self) -> Result<(), TargetError> {
        let path = self.path().to_owned();
        back_up(&self.fs, &path)?;
        self.backed_up = true;
        Ok(())
    }

    fn write_share(
        &mut self,
        share: &Path,
        bytes: &[u8],
        note: &mut WriteNote,
    ) -> Result<(), TargetError> {
        let now = self
            .fs
            .read(share, MAX_BYTES)
            .map_err(error(share, "read"))?;
        if let Some(now) = now.filter(|now| *now != self.known) {
            let kept = keep_copy(&self.fs, share, &now, MAX_BYTES).map_err(error(share, "keep"))?;
            note.kept = Some(kept);
        }
        let record = with_suffix(&self.paths.last_good, LAST_GOOD_RECORD_SUFFIX);
        let record_bytes = WriteRecord::of(bytes).encode();
        // With no note a cut write could not be seen at the next launch,
        // so a note that cannot be written stops the write on the share.
        self.write_guard(&record, &record_bytes)?;
        self.write_with_backup(share, bytes)?;
        self.known.clear();
        self.known.extend_from_slice(bytes);
        let last_good = self.paths.last_good.clone();
        let guard = self
            .write_guard(&last_good, bytes)
            .and_then(|()| remove_if_there(&self.fs, &record).map_err(error(&record, "remove")))
            .and_then(|()| {
                self.fs
                    .sync_folder(parent_of(&record))
                    .map_err(error(&record, "sync"))
            });
        if let Err(e) = guard {
            note.guard_issue = Some(e.to_string());
        }
        Ok(())
    }

    /// A write on the internal partition, with its folders made.
    fn write_guard(&self, path: &Path, bytes: &[u8]) -> Result<(), TargetError> {
        let folder = parent_of(path);
        if self.fs.kind(folder).ok().flatten().is_none() {
            make_all(&self.fs, folder).map_err(error(folder, "folder"))?;
        }
        write_atomic(&self.fs, path, bytes).map_err(error(path, "write"))
    }

    /// The first write of the session copies the file to its `.bak` first.
    fn write_with_backup(&mut self, path: &Path, bytes: &[u8]) -> Result<(), TargetError> {
        // The internal folders of a game on the share are made only when
        // the share fails.
        let folder = parent_of(path);
        if self.fs.kind(folder).ok().flatten().is_none() {
            make_all(&self.fs, folder).map_err(error(folder, "folder"))?;
        }
        if !self.backed_up {
            back_up(&self.fs, path)?;
            self.backed_up = true;
        }
        write_atomic(&self.fs, path, bytes).map_err(error(path, "write"))
    }
}

/// Copies `path`, when it is there, to `<path>.bak` (temp file, sync,
/// rename).
fn back_up(fs: &impl SaveFs, path: &Path) -> Result<(), TargetError> {
    let Some(old) = fs.read(path, MAX_BYTES).map_err(error(path, "read"))? else {
        return Ok(());
    };
    let bak = with_suffix(path, ".bak");
    write_atomic(fs, &bak, &old).map_err(error(&bak, "backup"))
}

/// Makes `folder` and the folders above it that are missing.
fn make_all(fs: &impl SaveFs, folder: &Path) -> io::Result<()> {
    let mut missing = Vec::new();
    let mut at = folder;
    while fs.kind(at)?.is_none() {
        missing.push(at.to_owned());
        match at.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => at = parent,
            _ => break,
        }
    }
    for dir in missing.iter().rev() {
        fs.make_folder(dir)?;
    }
    Ok(())
}

fn error(path: &Path, step: &'static str) -> impl FnOnce(io::Error) -> TargetError {
    let path = path.to_owned();
    move |source| TargetError { path, step, source }
}

#[cfg(test)]
mod tests {
    use super::super::fake::FakeFs;
    use super::super::moving::{SaveFolders, move_saves};
    use super::super::prepare::{SaveRoots, prepare};
    use super::*;

    const SHARE: &str = "/share/saves/nes/Zelda.srm";
    const INSIDE: &str = "/state/saves/nes/Zelda.srm";
    const LAST_GOOD: &str = "/state/last-good/nes/Zelda.srm";
    const NOTE: &str = "/state/last-good/nes/Zelda.srm.write";

    fn paths() -> SavePaths {
        SavePaths {
            share: Some(PathBuf::from(SHARE)),
            internal: PathBuf::from(INSIDE),
            last_good: PathBuf::from(LAST_GOOD),
        }
    }

    fn roots() -> SaveRoots<'static> {
        SaveRoots {
            share: Path::new("/share/saves/nes"),
            internal: Path::new("/state/saves/nes"),
            last_good: Path::new("/state/last-good/nes"),
            share_works: true,
        }
    }

    fn disk() -> FakeFs {
        let fs = FakeFs::with_folders(&["/share/saves/nes", "/state/saves/nes"]);
        fs.add_file(SHARE, b"old");
        fs.add_file(LAST_GOOD, b"old");
        fs
    }

    /// What the next launch loads, by the launch rule on the disk as it
    /// is; the launch also does its work on the share.
    fn next_load(fs: &FakeFs) -> Vec<u8> {
        prepare(fs, &roots(), Path::new("Zelda.srm"))
            .unwrap()
            .loaded
    }

    #[test]
    fn the_last_good_copy_follows_each_share_write() {
        let fs = disk();
        let mut target = SaveTarget::new(fs.clone(), paths(), b"old");
        let note = target.write(b"new").unwrap();
        assert_eq!(note, WriteNote::default());
        assert_eq!(fs.file(SHARE).as_deref(), Some(&b"new"[..]));
        assert_eq!(fs.file(LAST_GOOD).as_deref(), Some(&b"new"[..]));
        assert_eq!(
            fs.file("/share/saves/nes/Zelda.srm.bak").as_deref(),
            Some(&b"old"[..])
        );
        assert_eq!(fs.file(NOTE), None);
        target.write(b"newer").unwrap();
        assert_eq!(fs.file(LAST_GOOD).as_deref(), Some(&b"newer"[..]));
        assert_eq!(
            fs.file("/share/saves/nes/Zelda.srm.bak").as_deref(),
            Some(&b"old"[..]),
            "one backup per session"
        );
        assert_eq!(fs.file(INSIDE), None);
    }

    /// A stop at each change of the write order (the note, the `.bak`, the
    /// share write and its sync, the last good copy, the clear): the next
    /// launch loads a whole save, the last good copy with the note set and
    /// the share file with it clear, and keeps every newer file. Then the
    /// game writes again, and the note clears only after that whole write.
    #[test]
    fn every_stop_of_the_write_order_loads_a_whole_save_and_runs_again() {
        let whole = disk();
        SaveTarget::new(whole.clone(), paths(), b"old")
            .write(b"new")
            .unwrap();
        let changes = whole.disk().changes;
        assert!(changes >= 10, "{changes}");
        for stop in 0..changes {
            let fs = disk();
            fs.disk().stop_at = Some(stop);
            let mut target = SaveTarget::new(fs.clone(), paths(), b"old");
            // The stop holds inside too: the process is gone.
            let _ = target.write(b"new");
            fs.disk().stop_at = None;
            let note_set = fs.file(NOTE).is_some();
            let last_good = fs.file(LAST_GOOD).unwrap();
            let new_on_share = fs.files().iter().any(|(p, b)| {
                p.starts_with("/share") && b == b"new" && !p.ends_with("Zelda.srm.tmp")
            });
            let temp_new = fs.file("/share/saves/nes/Zelda.srm.tmp").as_deref() == Some(b"new");
            let prepared = prepare(&fs, &roots(), Path::new("Zelda.srm")).unwrap();
            if note_set {
                assert!(prepared.choice.restores(), "stop {stop}");
                assert_eq!(prepared.loaded, last_good, "stop {stop}");
            } else {
                assert_eq!(prepared.loaded, fs.file(SHARE).unwrap(), "stop {stop}");
            }
            assert!(
                prepared.loaded == b"old" || prepared.loaded == b"new",
                "stop {stop}: {:?}",
                prepared.loaded
            );
            if new_on_share || temp_new {
                assert!(
                    fs.files()
                        .iter()
                        .any(|(p, b)| p.starts_with("/share") && b == b"new"),
                    "stop {stop}: the newest write is kept: {:?}",
                    fs.files()
                );
            }
            let restored = prepared.loaded.clone();
            let mut again = SaveTarget::new(fs.clone(), prepared.paths, &prepared.share_holds);
            again.write(&restored).unwrap();
            assert_eq!(fs.file(NOTE), None, "stop {stop}");
            assert_eq!(fs.file(SHARE), Some(restored.clone()), "stop {stop}");
            assert_eq!(fs.file(LAST_GOOD), Some(restored), "stop {stop}");
        }
    }

    #[test]
    fn a_note_that_cannot_be_written_keeps_the_share_as_it_is() {
        let fs = disk();
        fs.disk().read_only = Some(PathBuf::from("/state/last-good"));
        let mut target = SaveTarget::new(fs.clone(), paths(), b"old");
        let note = target.write(b"new").unwrap();
        assert!(note.went_inside.is_some(), "{note:?}");
        assert_eq!(fs.file(SHARE).as_deref(), Some(&b"old"[..]));
        assert_eq!(fs.file(INSIDE).as_deref(), Some(&b"new"[..]));
    }

    #[test]
    fn the_share_lost_during_play_moves_the_writes_inside() {
        let fs = disk();
        let mut target = SaveTarget::new(fs.clone(), paths(), b"old");
        target.write(b"one").unwrap();
        fs.disk().read_only = Some(PathBuf::from("/share"));
        let note = target.write(b"two").unwrap();
        assert!(note.went_inside.is_some(), "{note:?}");
        assert!(target.inside());
        assert_eq!(fs.file(INSIDE).as_deref(), Some(&b"two"[..]));
        assert_eq!(fs.file(SHARE).as_deref(), Some(&b"one"[..]));
        fs.disk().read_only = None;
        let note = target.write(b"three").unwrap();
        assert_eq!(note, WriteNote::default(), "the session stays inside");
        assert_eq!(fs.file(INSIDE).as_deref(), Some(&b"three"[..]));
        assert_eq!(fs.file(SHARE).as_deref(), Some(&b"one"[..]));
        assert_eq!(next_load(&fs), b"three");
    }

    /// The note is written, then the share fails before its write: the
    /// write goes inside with the note set. The next start proves the
    /// share file unchanged (it equals the last good copy), so the newer
    /// internal save takes its place, and the launch loads it.
    #[test]
    fn the_share_lost_between_the_note_and_the_write_keeps_the_newest_save() {
        let fs = disk();
        let mut target = SaveTarget::new(fs.clone(), paths(), b"old");
        target.write(b"one").unwrap();
        fs.disk().read_only = Some(PathBuf::from("/share"));
        assert!(target.write(b"two").unwrap().went_inside.is_some());
        assert!(fs.file(NOTE).is_some(), "the note stays set");
        fs.disk().read_only = None;
        let report = move_saves(
            &fs,
            SaveFolders {
                internal: Path::new("/state/saves"),
                share: Path::new("/share/saves"),
                last_good: Path::new("/state/last-good"),
            },
        );
        assert!(!report.saves_inside(), "{report:?}");
        assert_eq!(fs.file(SHARE).as_deref(), Some(&b"two"[..]));
        assert_eq!(
            fs.file("/share/saves/nes/Zelda.srm.kept-1").as_deref(),
            Some(&b"one"[..])
        );
        assert_eq!(fs.file(NOTE), None);
        assert_eq!(fs.file(LAST_GOOD).as_deref(), Some(&b"two"[..]));
        assert_eq!(next_load(&fs), b"two");
    }

    #[test]
    fn a_full_share_during_play_moves_the_writes_inside() {
        let fs = disk();
        {
            let mut disk = fs.disk();
            disk.limited = Some(PathBuf::from("/share"));
            disk.free = 4;
        }
        let mut target = SaveTarget::new(fs.clone(), paths(), b"old");
        let note = target.write(b"a longer save").unwrap();
        assert!(note.went_inside.is_some(), "{note:?}");
        assert_eq!(fs.file(INSIDE).as_deref(), Some(&b"a longer save"[..]));
        assert_eq!(fs.file(SHARE).as_deref(), Some(&b"old"[..]));
        assert_eq!(fs.file(LAST_GOOD).as_deref(), Some(&b"old"[..]));
        assert_eq!(next_load(&fs), b"a longer save");
    }

    #[test]
    fn a_save_changed_from_a_computer_during_play_is_kept_beside() {
        let fs = disk();
        let mut target = SaveTarget::new(fs.clone(), paths(), b"old");
        fs.add_file(SHARE, b"from a computer");
        let note = target.write(b"game").unwrap();
        assert_eq!(
            note.kept,
            Some(PathBuf::from("/share/saves/nes/Zelda.srm.kept-1"))
        );
        assert_eq!(fs.file(SHARE).as_deref(), Some(&b"game"[..]));
        assert_eq!(
            fs.file("/share/saves/nes/Zelda.srm.kept-1").as_deref(),
            Some(&b"from a computer"[..])
        );
        let note = target.write(b"game 2").unwrap();
        assert_eq!(note.kept, None, "the game's own write is no change");
    }

    #[test]
    fn a_session_inside_from_the_start_never_writes_the_share() {
        let fs = disk();
        let mut paths = paths();
        paths.share = None;
        let mut target = SaveTarget::new(fs.clone(), paths, b"");
        target.write(b"inside").unwrap();
        target.back_up().unwrap();
        assert_eq!(fs.file(INSIDE).as_deref(), Some(&b"inside"[..]));
        assert_eq!(
            fs.file("/state/saves/nes/Zelda.srm.bak").as_deref(),
            Some(&b"inside"[..])
        );
        assert_eq!(fs.file(SHARE).as_deref(), Some(&b"old"[..]));
        assert_eq!(fs.file(NOTE), None, "no note inside");
    }

    #[test]
    fn the_last_good_folders_are_made() {
        let fs = FakeFs::with_folders(&["/share/saves/nes/rpg", "/state"]);
        let paths = SavePaths {
            share: Some(PathBuf::from("/share/saves/nes/rpg/A.srm")),
            internal: PathBuf::from("/state/saves/nes/rpg/A.srm"),
            last_good: PathBuf::from("/state/last-good/nes/rpg/A.srm"),
        };
        let note = SaveTarget::new(fs.clone(), paths, b"").write(b"x").unwrap();
        assert_eq!(note.guard_issue, None);
        assert_eq!(
            fs.file("/state/last-good/nes/rpg/A.srm").as_deref(),
            Some(&b"x"[..])
        );
    }
}
