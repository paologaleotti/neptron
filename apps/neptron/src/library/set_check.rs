//! The check of an arcade set before launch, on the thread
//! `neptron-set-check` that the library owns. For a FinalBurn Neo set the
//! thread lists the zips of the set, its parent and its BIOS, and looks
//! for the files of its disk images; `neptron_library::arcade::check_set`
//! decides. For a Naomi or Atomiswave set it looks for the BIOS archive in
//! the places of Flycast, and lists the game and parent zips when none is
//! there; `neptron_library::bios::board_verdict` decides
//! (`docs/spec/naomi-bios.md`, section 4).

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};

use neptron_library::arcade::{self, FoundZip, FoundZips, Verdict, ZipEntry};
use neptron_library::bios;
use neptron_ui::snapshot::GameId;

use super::ArcadeState;

/// The folder under `share/bios` that the core searches before
/// `share/bios` itself.
pub const CORE_BIOS_FOLDER: &str = "fbneo";

/// What the check thread needs.
#[derive(Debug, Clone)]
pub struct CheckJob {
    /// The zip stem of the game.
    pub stem: String,
    /// The folder of the game zip.
    pub game_folder: PathBuf,
    /// `share/bios`.
    pub bios: PathBuf,
    /// The arcade index as the library has it.
    pub arcade: ArcadeState,
    /// The index file, for an index that no scan has read yet.
    pub arcade_file: PathBuf,
}

/// What the check thread needs for a Naomi or Atomiswave game.
#[derive(Debug, Clone)]
pub struct BoardJob {
    /// The zip stem of the game.
    pub stem: String,
    /// The game archive, which can hold the ROMs of the BIOS set.
    pub content: PathBuf,
    /// The folder of the game archive, where the core looks for the BIOS
    /// archive and the parent archive.
    pub game_folder: PathBuf,
    /// `state/system/<system>/dc`, where the core looks for the BIOS archive
    /// first.
    pub system_dc: PathBuf,
    /// The Flycast index as the library has it.
    pub index: ArcadeState,
    /// The index file, for an index that no scan has read yet.
    pub index_file: PathBuf,
}

/// The index that a check reads, and that the library keeps after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CheckedIndex {
    /// The index of FinalBurn Neo.
    Arcade,
    /// The index of Flycast.
    Naomi,
}

/// A check on its own thread. Drop cancels it and joins the thread; the
/// check stops before its next zip.
#[derive(Debug)]
pub(super) struct Checking {
    pub(super) game: GameId,
    pub(super) index: CheckedIndex,
    cancel: Arc<AtomicBool>,
    thread: Option<JoinHandle<Option<(Verdict, ArcadeState)>>>,
}

impl Checking {
    /// Starts the check of `job` for `game`.
    pub(super) fn start(game: GameId, job: CheckJob) -> io::Result<Self> {
        Self::spawn(game, CheckedIndex::Arcade, move |cancel| run(job, cancel))
    }

    /// Starts the check of the BIOS zip of a Naomi or Atomiswave game.
    pub(super) fn start_board(game: GameId, job: BoardJob) -> io::Result<Self> {
        Self::spawn(game, CheckedIndex::Naomi, move |cancel| {
            run_board(job, cancel)
        })
    }

    fn spawn<F>(game: GameId, index: CheckedIndex, work: F) -> io::Result<Self>
    where
        F: FnOnce(&AtomicBool) -> Option<(Verdict, ArcadeState)> + Send + 'static,
    {
        let cancel = Arc::new(AtomicBool::new(false));
        let theirs = Arc::clone(&cancel);
        let thread = thread::Builder::new()
            .name("neptron-set-check".into())
            .spawn(move || work(&theirs))?;
        Ok(Self {
            game,
            index,
            cancel,
            thread: Some(thread),
        })
    }

    /// True when the thread has ended, so a join does not wait.
    pub(super) fn is_finished(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// The verdict and the index state of the finished thread. An error
    /// text when the thread panicked.
    pub(super) fn join(mut self) -> Result<(Verdict, ArcadeState), String> {
        let joined = self.thread.take().map(JoinHandle::join);
        match joined {
            Some(Ok(Some(result))) => Ok(result),
            Some(Ok(None)) => Err("the set check was cancelled".to_owned()),
            Some(Err(_)) | None => Err("the set check thread panicked".to_owned()),
        }
    }
}

impl Drop for Checking {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            // The owner gave up the result, so a cancelled check needs no
            // report here.
            let _ = thread.join();
        }
    }
}

/// The work of the thread. `None` when it was cancelled.
fn run(job: CheckJob, cancel: &AtomicBool) -> Option<(Verdict, ArcadeState)> {
    let state = job.arcade.or_read(&job.arcade_file);
    let ArcadeState::Ready(index) = &state else {
        return Some((Verdict::NoIndex, state));
    };
    let Some(wanted) = arcade::wanted(index, &job.stem) else {
        let verdict = arcade::check_set(index, &job.stem, &FoundZips::default());
        return Some((verdict, state));
    };
    let places = places(&job.game_folder, &job.bios);
    let mut found = FoundZips::default();
    for (name, list) in [
        (Some(wanted.set), &mut found.set),
        (wanted.parent, &mut found.parent),
        (wanted.bios, &mut found.bios),
    ] {
        let Some(name) = name else { continue };
        for place in &places {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            if let Some(zip) = list_zip(&place.join(format!("{name}.zip"))) {
                list.push(zip);
            }
        }
    }
    found.disks = present_disks(&arcade::disk_paths(index, &job.stem), &job.game_folder);
    let verdict = arcade::check_set(index, &job.stem, &found);
    Some((verdict, state))
}

/// The work of the thread for a Naomi or Atomiswave game. `None` when it
/// was cancelled. A game starts when the index cannot be read, when the
/// index does not know its set, or when its set needs no BIOS: the core
/// then decides, as with no check. The game and parent archives are read
/// only when no place holds the BIOS archive.
fn run_board(job: BoardJob, cancel: &AtomicBool) -> Option<(Verdict, ArcadeState)> {
    let pass = || Verdict::Pass {
        bios_differences: Vec::new(),
    };
    let state = job.index.or_read(&job.index_file);
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    let ArcadeState::Ready(index) = &state else {
        return Some((pass(), state));
    };
    let Some(set) = bios::needed_set(index, &job.stem) else {
        return Some((pass(), state));
    };
    let archive = bios::archive_name(&set.name);
    let places = bios::archive_places(&job.system_dc, &job.game_folder, archive);
    let stats: Vec<bios::Stat> = places
        .iter()
        .map(PathBuf::as_path)
        .map(bios::stat_file)
        .collect();
    let mut archives = Vec::new();
    if !stats.contains(&bios::Stat::Found) {
        let parent = index.find(&job.stem).and_then(|s| s.parent.as_deref());
        for path in game_archives(&job.content, &job.game_folder, parent) {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            archives.push(read_archive(&path));
        }
    }
    let verdict = bios::board_verdict(set, &stats, &archives);
    Some((verdict, state))
}

/// The archives that Flycast searches for the ROMs of the BIOS set before
/// the BIOS archive: the game archive, then each name that `OpenArchive`
/// tries for the parent in the folder of the game.
fn game_archives(content: &Path, game_folder: &Path, parent: Option<&str>) -> Vec<PathBuf> {
    let mut paths = vec![content.to_path_buf()];
    if let Some(parent) = parent {
        for extension in ["7z", "7Z", "zip", "ZIP"] {
            paths.push(game_folder.join(format!("{parent}.{extension}")));
        }
    }
    paths
}

/// What the check finds at `path`: no file, the entries of a zip, or a file
/// that it cannot read. A 7z archive is a file that it cannot read.
fn read_archive(path: &Path) -> bios::GameArchive {
    if !path.is_file() {
        return bios::GameArchive::Absent;
    }
    let is_zip = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    if !is_zip {
        return bios::GameArchive::Unreadable;
    }
    match list_zip(path) {
        Some(FoundZip {
            entries: Ok(entries),
            ..
        }) => bios::GameArchive::Entries(entries),
        Some(_) => bios::GameArchive::Unreadable,
        None => bios::GameArchive::Absent,
    }
}

/// The names of the disk images with a file at one of `paths`, relative
/// to the folder of the game zip. It checks only that a file is there:
/// an image takes hundreds of megabytes, and the core reads it.
fn present_disks(paths: &[arcade::DiskPath], game_folder: &Path) -> Vec<String> {
    let mut present: Vec<String> = Vec::new();
    for path in paths {
        if !present.contains(&path.disk) && game_folder.join(&path.path).is_file() {
            present.push(path.disk.clone());
        }
    }
    present
}

/// The folders the core searches, in its order: the folder of the game,
/// then `share/bios/fbneo`, then `share/bios`.
pub fn places(game_folder: &Path, bios: &Path) -> [PathBuf; 3] {
    [
        game_folder.to_path_buf(),
        bios.join(CORE_BIOS_FOLDER),
        bios.to_path_buf(),
    ]
}

/// The entries of the zip at `path`, or why it cannot be read. `None`
/// when no file is there. It reads only the central directory.
fn list_zip(path: &Path) -> Option<FoundZip> {
    let file = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    match std::fs::metadata(path) {
        Ok(meta) if meta.is_file() => {}
        Ok(_) => return None,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
        Err(e) => {
            return Some(FoundZip {
                file,
                entries: Err(e.to_string()),
            });
        }
    }
    let entries = File::open(path)
        .map_err(|e| e.to_string())
        .and_then(|mut f| neptron_session::zip_entries(&mut f).map_err(|e| e.to_string()))
        .map(|list| {
            list.into_iter()
                .map(|e| ZipEntry {
                    name: e.name,
                    size: u64::from(e.uncompressed_size),
                    crc: e.crc32,
                })
                .collect()
        });
    Some(FoundZip { file, entries })
}

#[cfg(test)]
mod tests;
