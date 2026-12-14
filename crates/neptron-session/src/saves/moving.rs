//! The move of the saves from the internal folder to the share folder:
//! copy, compare, sync, then remove the old file. Safe to stop at every
//! step and to run again.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

use super::fs::{EntryKind, SaveFs, parent_of, remove_if_there, with_suffix, write_atomic};
use super::kept::{KeptSlot, kept_slot, write_no_replace};
use super::record::WriteRecord;
use super::{LAST_GOOD_RECORD_SUFFIX, RECORD_MAX_BYTES, SAVE_RAM_SUFFIX, STATES_SUFFIX};

/// The largest file that the move copies, in bytes. A save state is at
/// most about 65 MiB; a larger file (a hard disk diff of an arcade core)
/// stays inside.
pub const MAX_MOVE_FILE_BYTES: usize = 128 * 1024 * 1024;

/// The three folders of the saves, each with one folder per system below
/// it.
#[derive(Debug, Clone, Copy)]
pub struct SaveFolders<'a> {
    /// `/state/saves`.
    pub internal: &'a Path,
    /// `/share/saves`.
    pub share: &'a Path,
    /// `/state/last-good`.
    pub last_good: &'a Path,
}

/// Where one file went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moved {
    /// The file on the share that holds it now.
    pub dest: PathBuf,
    /// The kept copy of the share file that it took the place of.
    pub share_kept: Option<PathBuf>,
}

/// What a move did.
#[derive(Debug, Default)]
pub struct MoveReport {
    /// Files that moved to the share, under their name or a kept name.
    pub moved: Vec<PathBuf>,
    /// Files that went to a kept name beside a share file of the same
    /// name, as (internal file, kept copy).
    pub kept: Vec<(PathBuf, PathBuf)>,
    /// Share files that a newer internal save took the place of, because
    /// they were proven unchanged, as (share file, its kept copy).
    pub replaced: Vec<(PathBuf, PathBuf)>,
    /// Files that stayed inside, and why. Temp files are not listed.
    pub stayed: Vec<(PathBuf, String)>,
    /// The move stopped early: the share is full or read-only. The files
    /// not reached stay inside.
    pub stopped: Option<String>,
    /// Folders below the internal folder that held no entry after the
    /// move of their files, and that the move removed.
    pub folders_removed: Vec<PathBuf>,
    /// Folders whose removal failed for a reason other than an entry in
    /// them, and why. Each file in them is listed in `stayed` when it is a
    /// save, so a folder here does not count as a save inside.
    pub folders_left: Vec<(PathBuf, String)>,
}

/// What the removal of a folder after the move of its files means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FolderEnd {
    /// The folder held no entry and is gone.
    Removed,
    /// The folder holds an entry (a temp file, a link, a file that did not
    /// move, a file of somebody else), or is gone already. It stays, and
    /// that is no error.
    Stays,
    /// The removal failed for another reason. The folder stays; the log
    /// names it.
    Failed(String),
}

/// Reads the result of [`SaveFs::remove_empty_folder`].
pub(crate) fn folder_end(result: &io::Result<()>) -> FolderEnd {
    match result {
        Ok(()) => FolderEnd::Removed,
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::DirectoryNotEmpty
                    | io::ErrorKind::AlreadyExists
                    | io::ErrorKind::NotFound
            ) =>
        {
            FolderEnd::Stays
        }
        Err(e) => FolderEnd::Failed(e.to_string()),
    }
}

impl MoveReport {
    /// True when a save stays inside after the move.
    pub fn saves_inside(&self) -> bool {
        !self.stayed.is_empty() || self.stopped.is_some()
    }
}

/// Moves every file of the internal folder to the share folder, with
/// the steps of each file in [`move_file`]. A temp file stays. An entry
/// that is a link or not a file or folder stays. A file that fails stays,
/// and the move goes on with the next; a full or read-only share stops it.
///
/// After the entries of a folder below the internal folder, the move
/// removes that folder when it holds no entry, so the deepest folders go
/// first. The internal folder itself stays. A folder that holds an entry
/// stays, and a removal that fails is only logged. After a stop, the
/// move removes no other folder. The folders that ended before the stop
/// can be gone already.
pub fn move_saves(fs: &impl SaveFs, folders: SaveFolders<'_>) -> MoveReport {
    let mut report = MoveReport::default();
    match fs.kind(folders.internal) {
        Ok(Some(EntryKind::Folder)) => {}
        Ok(_) => return report,
        Err(e) => {
            report.stopped = Some(format!("cannot read {}: {e}", folders.internal.display()));
            return report;
        }
    }
    if let Err(e) = fs.make_folder(folders.share) {
        report.stopped = Some(format!("cannot make {}: {e}", folders.share.display()));
        return report;
    }
    walk(fs, folders, Path::new(""), &mut report);
    report
}

/// The steps for one file, `rel` below the internal folder:
///
/// 1. Make the folders of the share path.
/// 2. Choose the destination: the share path when it is missing; done
///    when it holds the same bytes; for a save RAM file over a share file
///    proven unchanged ([`proven_unchanged`]), the share path, after a
///    kept copy of the share file; else the first kept name that holds
///    the same bytes or is free.
/// 3. Copy to `<destination>.tmp`, sync, rename with no replace, sync the
///    folder.
/// 4. Read the destination back and compare.
/// 5. Sync the destination and its folder.
/// 6. For a save RAM file at its own name: the last good copy follows it.
/// 7. Remove the internal file and sync its folder.
///
/// # Errors
///
/// The first step that fails. The internal file is still there.
pub fn move_file(fs: &impl SaveFs, folders: SaveFolders<'_>, rel: &Path) -> io::Result<Moved> {
    let from = folders.internal.join(rel);
    let to = folders.share.join(rel);
    let bytes = fs
        .read(&from, MAX_MOVE_FILE_BYTES)?
        .ok_or(io::ErrorKind::NotFound)?;
    make_folders(fs, folders.share, parent_of_rel(rel))?;
    let mut share_kept = None;
    let dest = match fs.kind(&to)? {
        None => {
            write_no_replace(fs, &to, &bytes)?;
            to.clone()
        }
        Some(_) if same_bytes(fs, &to, &bytes) => to.clone(),
        Some(_) if is_save_ram(rel) && proven_unchanged(fs, folders.last_good, rel, &to) => {
            let old = fs
                .read(&to, MAX_MOVE_FILE_BYTES)?
                .ok_or(io::ErrorKind::NotFound)?;
            let kept = match kept_slot(fs, &to, &old, MAX_MOVE_FILE_BYTES)? {
                KeptSlot::Done(name) => name,
                KeptSlot::Free(name) => {
                    write_no_replace(fs, &name, &old)?;
                    name
                }
            };
            write_atomic(fs, &to, &bytes)?;
            share_kept = Some(kept);
            to.clone()
        }
        Some(_) => match kept_slot(fs, &to, &bytes, MAX_MOVE_FILE_BYTES)? {
            KeptSlot::Done(name) => name,
            KeptSlot::Free(name) => {
                write_no_replace(fs, &name, &bytes)?;
                name
            }
        },
    };
    if !same_bytes(fs, &dest, &bytes) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{} read back other bytes", dest.display()),
        ));
    }
    fs.sync_file(&dest)?;
    fs.sync_folder(parent_of(&dest))?;
    if dest == to && is_save_ram(rel) {
        follow_last_good(fs, folders.last_good, rel, &bytes)?;
    }
    fs.remove(&from)?;
    fs.sync_folder(parent_of(&from))?;
    Ok(Moved { dest, share_kept })
}

/// True when the share file `to` is the file that NEPTRON last wrote
/// there, proven by its content: it equals the last good copy, which
/// holds the bytes of the last share write that ended clean; or the
/// write-intent note is set and `to` has its length and CRC-32, the whole
/// write of the note. No note and no copy, or other bytes, prove nothing.
pub fn proven_unchanged(fs: &impl SaveFs, last_good: &Path, rel: &Path, to: &Path) -> bool {
    let Ok(Some(share)) = fs.read(to, MAX_MOVE_FILE_BYTES) else {
        return false;
    };
    let copy = last_good.join(rel);
    if fs
        .read(&copy, MAX_MOVE_FILE_BYTES)
        .ok()
        .flatten()
        .as_deref()
        == Some(&share[..])
    {
        return true;
    }
    fs.read(
        &with_suffix(&copy, LAST_GOOD_RECORD_SUFFIX),
        RECORD_MAX_BYTES,
    )
    .ok()
    .flatten()
    .and_then(|note| WriteRecord::decode(&note))
    .is_some_and(|record| record.matches(&share))
}

/// True for a save RAM file: a `.srm` name that is not in a states
/// folder.
pub(crate) fn is_save_ram(rel: &Path) -> bool {
    rel.extension() == Some(OsStr::new(&SAVE_RAM_SUFFIX[1..]))
        && !rel
            .components()
            .any(|c| c.as_os_str().to_string_lossy().ends_with(STATES_SUFFIX))
}

/// Makes each folder of `rel` below `root`, which exists.
pub(crate) fn make_folders(fs: &impl SaveFs, root: &Path, rel: &Path) -> io::Result<()> {
    let mut at = root.to_path_buf();
    for part in rel.components() {
        at.push(part);
        fs.make_folder(&at)?;
    }
    Ok(())
}

fn parent_of_rel(rel: &Path) -> &Path {
    rel.parent().unwrap_or(Path::new(""))
}

fn same_bytes(fs: &impl SaveFs, path: &Path, bytes: &[u8]) -> bool {
    fs.read(path, MAX_MOVE_FILE_BYTES).ok().flatten().as_deref() == Some(bytes)
}

/// The last good copy of a save RAM file that moved takes its bytes, and
/// the write record goes. When the copy cannot be written, an old copy is
/// removed, so it never stands for a save that it does not hold.
fn follow_last_good(fs: &impl SaveFs, root: &Path, rel: &Path, bytes: &[u8]) -> io::Result<()> {
    let copy = root.join(rel);
    let written = fs
        .make_folder(root)
        .and_then(|()| make_folders(fs, root, parent_of_rel(rel)))
        .and_then(|()| write_atomic(fs, &copy, bytes));
    if written.is_err() {
        remove_if_there(fs, &copy)?;
    }
    remove_if_there(fs, &with_suffix(&copy, LAST_GOOD_RECORD_SUFFIX))
}

fn walk(fs: &impl SaveFs, folders: SaveFolders<'_>, rel: &Path, report: &mut MoveReport) {
    let dir = folders.internal.join(rel);
    let entries = match fs.list(&dir) {
        Ok(entries) => entries,
        Err(e) => {
            report
                .stayed
                .push((dir, format!("the folder cannot be read: {e}")));
            return;
        }
    };
    for (name, kind) in entries {
        if report.stopped.is_some() {
            return;
        }
        let rel = rel.join(&name);
        match kind {
            EntryKind::Folder => walk(fs, folders, &rel, report),
            EntryKind::Other => report.stayed.push((
                folders.internal.join(&rel),
                "a link or not a regular file".to_owned(),
            )),
            EntryKind::File if name.to_string_lossy().ends_with(".tmp") => {}
            EntryKind::File => {
                let from = folders.internal.join(&rel);
                match move_file(fs, folders, &rel) {
                    Ok(Moved { dest, share_kept }) => {
                        if dest != folders.share.join(&rel) {
                            report.kept.push((from.clone(), dest.clone()));
                        }
                        if let Some(kept) = share_kept {
                            report.replaced.push((dest.clone(), kept));
                        }
                        report.moved.push(dest);
                    }
                    Err(e) if stops_the_move(&e) => {
                        report.stopped = Some(format!("{}: {e}", from.display()));
                    }
                    Err(e) => report.stayed.push((from, e.to_string())),
                }
            }
        }
    }
    if !rel.as_os_str().is_empty() && report.stopped.is_none() {
        remove_if_empty(fs, &dir, report);
    }
}

/// The folder is not synced after the removal: a power cut that undoes it
/// leaves an empty folder, which the next move removes.
fn remove_if_empty(fs: &impl SaveFs, dir: &Path, report: &mut MoveReport) {
    match folder_end(&fs.remove_empty_folder(dir)) {
        FolderEnd::Removed => report.folders_removed.push(dir.to_owned()),
        FolderEnd::Stays => {}
        FolderEnd::Failed(why) => report.folders_left.push((dir.to_owned(), why)),
    }
}

/// A full share or a share that went read-only: no other file can move
/// either.
fn stops_the_move(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::StorageFull | io::ErrorKind::ReadOnlyFilesystem
    )
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::super::fake::FakeFs;
    use super::*;

    fn folders() -> SaveFolders<'static> {
        SaveFolders {
            internal: Path::new("/state/saves"),
            share: Path::new("/share/saves"),
            last_good: Path::new("/state/last-good"),
        }
    }

    /// Internal saves of two systems, with a states folder, a backup and a
    /// cut temp file, and a share that has a file of the same name with
    /// another case.
    fn disk() -> FakeFs {
        let fs = FakeFs::with_folders(&["/state/saves", "/share/saves"]);
        fs.disk().no_case = Some(PathBuf::from("/share"));
        fs.add_file("/state/saves/nes/Zelda.srm", b"zelda inside");
        fs.add_file("/state/saves/nes/Zelda.srm.bak", b"zelda backup");
        fs.add_file("/state/saves/nes/Zelda.states/slot-01.state", b"state 1");
        fs.add_file("/state/saves/nes/Zelda.states/resume.state", b"resume");
        fs.add_file("/state/saves/nes/Mario.srm.tmp", b"cut");
        fs.add_file("/state/saves/psx/rpg/Vagrant.srm", b"card");
        fs.add_file("/share/saves/nes/zelda.srm", b"zelda of retroarch");
        fs
    }

    fn originals() -> BTreeMap<PathBuf, Vec<u8>> {
        disk().files()
    }

    /// Every file that was on the disks is still held by a file that is
    /// not a temp file, or is the temp file that never moves.
    fn loses_nothing(fs: &FakeFs) {
        let files = fs.files();
        for (path, bytes) in originals() {
            let held = files.iter().any(|(p, b)| {
                b == &bytes && (p == &path || !p.to_string_lossy().ends_with(".tmp"))
            });
            assert!(held, "{} is lost: {files:?}", path.display());
        }
    }

    fn internal_folders(fs: &FakeFs) -> Vec<String> {
        fs.disk()
            .folders
            .iter()
            .filter(|p| p.starts_with("/state/saves"))
            .map(|p| p.to_string_lossy().into_owned())
            .collect()
    }

    fn after_a_whole_move(fs: &FakeFs) {
        let mut inside: Vec<_> = fs
            .files()
            .into_keys()
            .filter(|p| p.starts_with("/state/saves"))
            .collect();
        inside.sort();
        assert_eq!(inside, [PathBuf::from("/state/saves/nes/Mario.srm.tmp")]);
        assert_eq!(
            internal_folders(fs),
            ["/state/saves", "/state/saves/nes"],
            "only the folder with the temp file and the internal folder stay"
        );
        let file = |p: &str| fs.file(p);
        assert_eq!(
            file("/share/saves/nes/zelda.srm").as_deref(),
            Some(&b"zelda of retroarch"[..]),
            "the share file stays"
        );
        assert_eq!(
            file("/share/saves/nes/Zelda.srm.kept-1").as_deref(),
            Some(&b"zelda inside"[..])
        );
        assert_eq!(
            file("/share/saves/nes/Zelda.srm.bak").as_deref(),
            Some(&b"zelda backup"[..])
        );
        assert_eq!(
            file("/share/saves/nes/Zelda.states/slot-01.state").as_deref(),
            Some(&b"state 1"[..])
        );
        assert_eq!(
            file("/share/saves/psx/rpg/Vagrant.srm").as_deref(),
            Some(&b"card"[..])
        );
        assert_eq!(
            file("/state/last-good/psx/rpg/Vagrant.srm").as_deref(),
            Some(&b"card"[..]),
            "the last good copy follows a save RAM file at its own name"
        );
        assert_eq!(file("/state/last-good/nes/Zelda.srm"), None);
        assert!(
            !fs.files()
                .keys()
                .any(|p| p.starts_with("/share") && p.to_string_lossy().ends_with(".tmp"))
        );
    }

    #[test]
    fn the_move_stopped_at_every_step_and_run_again_loses_nothing() {
        let whole = disk();
        let report = move_saves(&whole, folders());
        assert!(!report.saves_inside(), "{report:?}");
        after_a_whole_move(&whole);
        let changes = whole.disk().changes;
        assert!(changes > 30, "{changes}");
        for stop in 0..changes {
            let fs = disk();
            fs.disk().stop_at = Some(stop);
            let stopped = move_saves(&fs, folders());
            // The last changes of the walk are the removals of `psx/rpg`
            // and `psx`, after the last file moved. A stop there leaves no
            // save inside, and the removals that it cut are in
            // `folders_left`.
            assert!(
                stopped.saves_inside()
                    || (stopped.moved.len() == report.moved.len()
                        && !stopped.folders_left.is_empty()),
                "stop {stop}: {stopped:?}"
            );
            loses_nothing(&fs);
            fs.disk().stop_at = None;
            let again = move_saves(&fs, folders());
            assert!(!again.saves_inside(), "stop {stop}: {again:?}");
            assert!(again.folders_left.is_empty(), "stop {stop}: {again:?}");
            loses_nothing(&fs);
            after_a_whole_move(&fs);
            // A third run finds nothing to do.
            let before = fs.files();
            let third = move_saves(&fs, folders());
            assert!(third.moved.is_empty(), "stop {stop}");
            assert!(third.folders_removed.is_empty(), "stop {stop}");
            assert_eq!(fs.files(), before);
        }
    }

    #[test]
    fn a_name_clash_keeps_both_files() {
        let fs = disk();
        let report = move_saves(&fs, folders());
        assert_eq!(
            report.kept,
            [(
                PathBuf::from("/state/saves/nes/Zelda.srm"),
                PathBuf::from("/share/saves/nes/Zelda.srm.kept-1")
            )]
        );
        after_a_whole_move(&fs);
    }

    #[test]
    fn a_case_clash_is_a_name_clash() {
        let fs = FakeFs::with_folders(&["/state/saves/nes", "/share/saves/nes"]);
        fs.disk().no_case = Some(PathBuf::from("/share"));
        fs.add_file("/state/saves/nes/MARIO.srm", b"inside");
        fs.add_file("/share/saves/nes/mario.SRM", b"share");
        fs.add_file("/share/saves/nes/Mario.srm.KEPT-1", b"user");
        move_saves(&fs, folders());
        assert_eq!(
            fs.file("/share/saves/nes/mario.srm").as_deref(),
            Some(&b"share"[..])
        );
        assert_eq!(
            fs.file("/share/saves/nes/mario.srm.kept-1").as_deref(),
            Some(&b"user"[..])
        );
        assert_eq!(
            fs.file("/share/saves/nes/MARIO.srm.kept-2").as_deref(),
            Some(&b"inside"[..])
        );
        let same = FakeFs::with_folders(&["/state/saves/nes", "/share/saves/nes"]);
        same.disk().no_case = Some(PathBuf::from("/share"));
        same.add_file("/state/saves/nes/MARIO.srm", b"same");
        same.add_file("/share/saves/nes/mario.srm", b"same");
        let report = move_saves(&same, folders());
        assert!(report.kept.is_empty(), "equal bytes are a move done");
        assert_eq!(same.files().len(), 2, "{:?}", same.files());
    }

    #[test]
    fn a_full_share_stops_the_move_and_keeps_the_rest_inside() {
        let fs = disk();
        {
            let mut disk = fs.disk();
            disk.limited = Some(PathBuf::from("/share"));
            disk.free = 16;
        }
        let report = move_saves(&fs, folders());
        assert!(report.stopped.is_some(), "{report:?}");
        assert!(report.saves_inside());
        loses_nothing(&fs);
        assert_eq!(
            fs.file("/state/saves/nes/Zelda.srm.bak").as_deref(),
            Some(&b"zelda backup"[..])
        );
        fs.disk().free = 1 << 20;
        let again = move_saves(&fs, folders());
        assert!(!again.saves_inside(), "{again:?}");
        after_a_whole_move(&fs);
    }

    #[test]
    fn a_read_only_share_moves_nothing() {
        let fs = disk();
        fs.disk().read_only = Some(PathBuf::from("/share"));
        let report = move_saves(&fs, folders());
        assert!(report.stopped.is_some(), "{report:?}");
        assert!(report.moved.is_empty());
        assert_eq!(fs.files(), originals());
        assert!(
            report.folders_removed.is_empty(),
            "a move that moved nothing removes no folder"
        );
    }

    #[test]
    fn temp_files_stay_inside() {
        let fs = disk();
        let report = move_saves(&fs, folders());
        assert!(report.stayed.is_empty());
        assert_eq!(
            fs.file("/state/saves/nes/Mario.srm.tmp").as_deref(),
            Some(&b"cut"[..])
        );
        assert_eq!(fs.file("/share/saves/nes/Mario.srm.tmp"), None);
    }

    #[test]
    fn a_refused_name_stays_inside() {
        let fs = disk();
        fs.add_file("/state/saves/nes/What?.srm", b"odd");
        fs.disk()
            .refused
            .insert(PathBuf::from("/share/saves/nes/What?.srm.tmp"));
        let report = move_saves(&fs, folders());
        assert_eq!(report.stayed.len(), 1, "{report:?}");
        assert_eq!(
            report.stayed[0].0,
            PathBuf::from("/state/saves/nes/What?.srm")
        );
        assert!(report.stopped.is_none(), "the other files move");
        assert!(
            internal_folders(&fs).contains(&"/state/saves/nes".to_owned()),
            "the folder of a file that did not move stays"
        );
        assert!(report.folders_left.is_empty(), "{report:?}");
        assert_eq!(
            fs.file("/state/saves/nes/What?.srm").as_deref(),
            Some(&b"odd"[..])
        );
        assert_eq!(
            fs.file("/share/saves/psx/rpg/Vagrant.srm").as_deref(),
            Some(&b"card"[..])
        );
    }

    #[test]
    fn the_states_folders_move_with_the_saves() {
        let fs = disk();
        move_saves(&fs, folders());
        assert_eq!(
            fs.file("/share/saves/nes/Zelda.states/resume.state")
                .as_deref(),
            Some(&b"resume"[..])
        );
        assert_eq!(fs.file("/state/saves/nes/Zelda.states/resume.state"), None);
        assert!(!is_save_ram(Path::new("nes/Zelda.states/x.srm")));
        assert!(is_save_ram(Path::new("nes/Zelda.srm")));
        assert!(!is_save_ram(Path::new("nes/Zelda.srm.bak")));
    }

    #[test]
    fn a_stale_last_good_copy_and_its_record_follow_the_move() {
        let fs = FakeFs::with_folders(&["/state/saves/nes", "/share/saves"]);
        fs.add_file("/state/saves/nes/A.srm", b"new");
        fs.add_file("/state/last-good/nes/A.srm", b"old");
        fs.add_file("/state/last-good/nes/A.srm.write", b"record");
        move_saves(&fs, folders());
        assert_eq!(
            fs.file("/state/last-good/nes/A.srm").as_deref(),
            Some(&b"new"[..])
        );
        assert_eq!(fs.file("/state/last-good/nes/A.srm.write"), None);
    }

    #[test]
    fn the_empty_folders_go_after_the_move() {
        let fs = disk();
        let report = move_saves(&fs, folders());
        assert_eq!(
            report.folders_removed,
            [
                PathBuf::from("/state/saves/nes/Zelda.states"),
                PathBuf::from("/state/saves/psx/rpg"),
                PathBuf::from("/state/saves/psx"),
            ],
            "the deepest folder first"
        );
        assert!(report.folders_left.is_empty(), "{report:?}");
        assert_eq!(internal_folders(&fs), ["/state/saves", "/state/saves/nes"]);
        assert!(
            fs.disk()
                .folders
                .contains(Path::new("/share/saves/psx/rpg")),
            "the folders of the share stay"
        );
    }

    #[test]
    fn a_full_share_keeps_the_folders_after_the_stop() {
        let fs = FakeFs::with_folders(&["/state/saves", "/share/saves"]);
        fs.add_file("/state/saves/a/Small.srm", b"s");
        fs.add_file(
            "/state/saves/b/Large.srm",
            b"a save too large for the share",
        );
        fs.add_file("/state/saves/c/Other.srm", b"o");
        {
            let mut disk = fs.disk();
            disk.limited = Some(PathBuf::from("/share"));
            disk.free = 8;
        }
        let report = move_saves(&fs, folders());
        assert!(report.stopped.is_some(), "{report:?}");
        assert_eq!(
            report.folders_removed,
            [PathBuf::from("/state/saves/a")],
            "the folder that ended before the stop is gone"
        );
        assert_eq!(
            fs.file("/share/saves/a/Small.srm").as_deref(),
            Some(&b"s"[..])
        );
        assert_eq!(
            internal_folders(&fs),
            ["/state/saves", "/state/saves/b", "/state/saves/c"]
        );
        assert!(fs.file("/state/saves/b/Large.srm").is_some());
        assert!(fs.file("/state/saves/c/Other.srm").is_some());
        fs.disk().free = 1 << 20;
        let again = move_saves(&fs, folders());
        assert!(!again.saves_inside(), "{again:?}");
        assert_eq!(internal_folders(&fs), ["/state/saves"]);
    }

    #[test]
    fn nested_empty_folders_go_and_the_internal_folder_stays() {
        let fs = FakeFs::with_folders(&[
            "/state/saves/psx/a/b/c",
            "/state/saves/snes/x/y",
            "/share/saves",
        ]);
        fs.add_file("/state/saves/psx/a/b/Game.srm", b"card");
        let report = move_saves(&fs, folders());
        assert_eq!(
            report.folders_removed,
            [
                PathBuf::from("/state/saves/psx/a/b/c"),
                PathBuf::from("/state/saves/psx/a/b"),
                PathBuf::from("/state/saves/psx/a"),
                PathBuf::from("/state/saves/psx"),
                PathBuf::from("/state/saves/snes/x/y"),
                PathBuf::from("/state/saves/snes/x"),
                PathBuf::from("/state/saves/snes"),
            ]
        );
        assert_eq!(internal_folders(&fs), ["/state/saves"]);
        assert_eq!(
            fs.file("/share/saves/psx/a/b/Game.srm").as_deref(),
            Some(&b"card"[..])
        );
        let again = move_saves(&fs, folders());
        assert!(again.folders_removed.is_empty() && again.folders_left.is_empty());
        assert_eq!(internal_folders(&fs), ["/state/saves"]);
    }

    #[test]
    fn a_folder_with_any_entry_stays() {
        let fs = FakeFs::with_folders(&["/state/saves/nes/A.states/old", "/share/saves"]);
        fs.add_file("/state/saves/nes/A.states/slot-01.state.tmp", b"cut");
        fs.add_file("/state/saves/nes/A.srm", b"a");
        fs.add_file("/state/saves/gb/.hidden.tmp", b"hidden");
        let report = move_saves(&fs, folders());
        assert_eq!(
            report.folders_removed,
            [PathBuf::from("/state/saves/nes/A.states/old")]
        );
        assert!(
            report.folders_left.is_empty(),
            "a folder that holds a file is no error"
        );
        assert!(!report.saves_inside(), "{report:?}");
        assert_eq!(
            internal_folders(&fs),
            [
                "/state/saves",
                "/state/saves/gb",
                "/state/saves/nes",
                "/state/saves/nes/A.states",
            ]
        );
        assert_eq!(
            fs.file("/state/saves/gb/.hidden.tmp").as_deref(),
            Some(&b"hidden"[..])
        );
    }

    #[test]
    fn a_failed_folder_removal_fails_no_move_and_the_next_run_removes_it() {
        let fs = disk();
        fs.disk()
            .stuck
            .insert(PathBuf::from("/state/saves/psx/rpg"));
        let report = move_saves(&fs, folders());
        assert!(!report.saves_inside(), "{report:?}");
        assert!(report.stopped.is_none());
        assert_eq!(report.folders_left.len(), 1, "{report:?}");
        assert_eq!(
            report.folders_left[0].0,
            PathBuf::from("/state/saves/psx/rpg")
        );
        assert_eq!(
            report.folders_removed,
            [PathBuf::from("/state/saves/nes/Zelda.states")],
            "the folder above a folder that stays holds it, with no error"
        );
        assert_eq!(
            fs.file("/share/saves/psx/rpg/Vagrant.srm").as_deref(),
            Some(&b"card"[..])
        );
        loses_nothing(&fs);
        fs.disk().stuck.clear();
        let again = move_saves(&fs, folders());
        assert!(again.moved.is_empty());
        assert_eq!(
            again.folders_removed,
            [
                PathBuf::from("/state/saves/psx/rpg"),
                PathBuf::from("/state/saves/psx"),
            ]
        );
        after_a_whole_move(&fs);
    }

    #[test]
    fn the_end_of_a_folder_removal_is_read_from_its_error() {
        let error = |kind: io::ErrorKind| -> io::Result<()> { Err(kind.into()) };
        assert_eq!(folder_end(&Ok(())), FolderEnd::Removed);
        for kind in [
            io::ErrorKind::DirectoryNotEmpty,
            io::ErrorKind::AlreadyExists,
            io::ErrorKind::NotFound,
        ] {
            assert_eq!(folder_end(&error(kind)), FolderEnd::Stays, "{kind:?}");
        }
        for kind in [
            io::ErrorKind::PermissionDenied,
            io::ErrorKind::ReadOnlyFilesystem,
            io::ErrorKind::NotADirectory,
            io::ErrorKind::ResourceBusy,
        ] {
            assert!(
                matches!(folder_end(&error(kind)), FolderEnd::Failed(_)),
                "{kind:?}"
            );
        }
    }

    /// On a real disk: a link to a folder outside is never followed or
    /// removed, and a system folder that holds only a link stays. An
    /// empty folder, a nested one included, goes; a folder with a hidden
    /// temp file stays.
    #[test]
    fn on_a_disk_only_empty_folders_go_and_no_link_is_followed() {
        use super::super::fs::DiskFs;

        let dir = std::env::temp_dir().join(format!(
            "neptron-saves-moving-{}-folders",
            std::process::id()
        ));
        // A leftover of an earlier run with the same process id; absence is
        // fine.
        let _ = std::fs::remove_dir_all(&dir);
        let internal = dir.join("state/saves");
        let outside = dir.join("outside");
        for folder in [
            internal.join("nes/Zelda.states"),
            internal.join("psx/a/b"),
            internal.join("snes"),
            outside.join("empty"),
            dir.join("share"),
        ] {
            std::fs::create_dir_all(folder).unwrap();
        }
        std::fs::write(internal.join("nes/Zelda.srm"), b"zelda").unwrap();
        std::fs::write(internal.join("snes/.hidden.tmp"), b"cut").unwrap();
        std::fs::write(outside.join("Keep.srm"), b"outside").unwrap();
        std::os::unix::fs::symlink(&outside, internal.join("arcade")).unwrap();
        std::os::unix::fs::symlink(&outside, internal.join("nes/Other")).unwrap();
        std::os::unix::fs::symlink(outside.join("Keep.srm"), internal.join("Link.srm")).unwrap();
        let share = dir.join("share/saves");
        let last_good = dir.join("state/last-good");
        let folders = SaveFolders {
            internal: &internal,
            share: &share,
            last_good: &last_good,
        };
        for run in 0..2 {
            let report = move_saves(&DiskFs, folders);
            assert!(report.folders_left.is_empty(), "run {run}: {report:?}");
            assert!(internal.is_dir(), "the internal folder stays");
            assert!(internal.join("nes").is_dir(), "run {run}: it holds a link");
            assert!(!internal.join("nes/Zelda.states").exists(), "run {run}");
            assert!(!internal.join("psx").exists(), "run {run}");
            assert!(internal.join("snes/.hidden.tmp").is_file(), "run {run}");
            for link in ["arcade", "Link.srm", "nes/Other"] {
                let meta = std::fs::symlink_metadata(internal.join(link)).unwrap();
                assert!(meta.file_type().is_symlink(), "run {run}: {link}");
                assert!(
                    report.stayed.iter().any(|(p, _)| p == &internal.join(link)),
                    "run {run}: {report:?}"
                );
            }
            assert!(outside.join("empty").is_dir(), "run {run}: not followed");
            assert_eq!(std::fs::read(outside.join("Keep.srm")).unwrap(), b"outside");
            assert_eq!(
                std::fs::read(share.join("nes/Zelda.srm")).unwrap(),
                b"zelda"
            );
            assert!(!share.join("arcade").exists(), "run {run}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The share as the last clean write left it (the last good copy
    /// holds its bytes), and a newer save inside from a time the share
    /// did not work.
    fn kept_inside_disk() -> FakeFs {
        let fs = FakeFs::with_folders(&["/state/saves/nes", "/share/saves/nes"]);
        fs.add_file("/share/saves/nes/Zelda.srm", b"clean write");
        fs.add_file("/state/last-good/nes/Zelda.srm", b"clean write");
        fs.add_file("/state/saves/nes/Zelda.srm", b"newer inside");
        fs
    }

    #[test]
    fn a_newer_internal_save_wins_over_a_proven_share_file() {
        let fs = kept_inside_disk();
        let report = move_saves(&fs, folders());
        assert_eq!(
            report.replaced,
            [(
                PathBuf::from("/share/saves/nes/Zelda.srm"),
                PathBuf::from("/share/saves/nes/Zelda.srm.kept-1")
            )]
        );
        assert_eq!(
            fs.file("/share/saves/nes/Zelda.srm").as_deref(),
            Some(&b"newer inside"[..])
        );
        assert_eq!(
            fs.file("/share/saves/nes/Zelda.srm.kept-1").as_deref(),
            Some(&b"clean write"[..])
        );
        assert_eq!(
            fs.file("/state/last-good/nes/Zelda.srm").as_deref(),
            Some(&b"newer inside"[..])
        );
        assert_eq!(fs.file("/state/saves/nes/Zelda.srm"), None);
        // Proven by the note too: the whole write that the share lost.
        let by_note = kept_inside_disk();
        by_note.add_file("/share/saves/nes/Zelda.srm", b"whole write");
        by_note.add_file(
            "/state/last-good/nes/Zelda.srm.write",
            &WriteRecord::of(b"whole write").encode(),
        );
        move_saves(&by_note, folders());
        assert_eq!(
            by_note.file("/share/saves/nes/Zelda.srm").as_deref(),
            Some(&b"newer inside"[..])
        );
        assert_eq!(by_note.file("/state/last-good/nes/Zelda.srm.write"), None);
        // Every stop of this move, then a run again.
        let whole = kept_inside_disk();
        move_saves(&whole, folders());
        let changes = whole.disk().changes;
        for stop in 0..changes {
            let fs = kept_inside_disk();
            fs.disk().stop_at = Some(stop);
            move_saves(&fs, folders());
            fs.disk().stop_at = None;
            assert!(!move_saves(&fs, folders()).saves_inside(), "stop {stop}");
            assert_eq!(
                fs.file("/share/saves/nes/Zelda.srm").as_deref(),
                Some(&b"newer inside"[..]),
                "stop {stop}"
            );
            assert_eq!(
                fs.file("/share/saves/nes/Zelda.srm.kept-1").as_deref(),
                Some(&b"clean write"[..]),
                "stop {stop}: {:?}",
                fs.files()
            );
        }
    }

    #[test]
    fn a_changed_share_file_stays_and_the_internal_save_is_kept_beside() {
        let fs = kept_inside_disk();
        fs.add_file("/share/saves/nes/Zelda.srm", b"copied from a computer");
        let report = move_saves(&fs, folders());
        assert!(report.replaced.is_empty());
        assert_eq!(
            fs.file("/share/saves/nes/Zelda.srm").as_deref(),
            Some(&b"copied from a computer"[..])
        );
        assert_eq!(
            fs.file("/share/saves/nes/Zelda.srm.kept-1").as_deref(),
            Some(&b"newer inside"[..])
        );
        assert_eq!(
            fs.file("/state/last-good/nes/Zelda.srm").as_deref(),
            Some(&b"clean write"[..])
        );
    }

    #[test]
    fn a_share_file_with_no_record_stays() {
        let fs = kept_inside_disk();
        fs.disk()
            .files
            .remove(Path::new("/state/last-good/nes/Zelda.srm"));
        let report = move_saves(&fs, folders());
        assert!(report.replaced.is_empty());
        assert_eq!(
            fs.file("/share/saves/nes/Zelda.srm").as_deref(),
            Some(&b"clean write"[..])
        );
        assert_eq!(
            fs.file("/share/saves/nes/Zelda.srm.kept-1").as_deref(),
            Some(&b"newer inside"[..])
        );
    }
}
