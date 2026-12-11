//! The game library of the frontend: the catalog, the index from the cache
//! and the background scan, and the numbers the UI uses for systems and
//! games.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::SystemTime;

use neptron_library::arcade::{self, ArcadeIndex, Verdict};
use neptron_library::bios::{BiosSurvey, has_board_games};
use neptron_library::cache::{self, CacheError, CacheLoad};
use neptron_library::{Catalog, Changes, CoreDef, Game, Index, SystemDef, changes, refresh};
use neptron_platform::{TimingFile, Timings};
use neptron_ui::snapshot::{
    GameEntry, GameId, GameMarks, GameSource, GameWindow, SystemEntry, SystemId,
};

use crate::relaunch::GameRef;

mod set_check;

pub use set_check::{BoardJob, CORE_BIOS_FOLDER, CheckJob, places};
use set_check::{CheckedIndex, Checking};

/// The catalog, the index and the scan that refreshes it.
///
/// The index is shared with the scan thread, which compares it with its
/// result, and with the writer thread, which writes it to the cache, so
/// neither needs a copy.
#[derive(Debug)]
pub struct Library {
    catalog: Catalog,
    index: Arc<Index>,
    ids: GameIds,
    scan: Option<Running>,
    /// `data/arcade/fbneo.idx`, which the set check reads too.
    arcade_file: PathBuf,
    arcade: ArcadeState,
    /// `data/arcade/flycast.idx`, the index of the Naomi and Atomiswave
    /// sets. The scan, the BIOS survey and the check of a BIOS zip read it.
    naomi_file: PathBuf,
    naomi: ArcadeState,
    check: Option<Checking>,
    /// `share/bios`, which each scan surveys after the games; empty for no
    /// survey.
    bios_folder: PathBuf,
    /// `state/system`, the system folders of the cores: Flycast looks for a
    /// BIOS archive in `<system>/dc` there before the folder of the game.
    core_systems: PathBuf,
    /// The BIOS files of the last survey: of a scan, or of the survey that
    /// the BIOS files page asked for. `None` before the first one.
    bios: Option<BiosSurvey>,
    /// The surveys that replaced `bios`, so the page knows a new one.
    bios_changes: u64,
    /// The survey that the page asked for, on its own thread.
    surveying: Option<Surveying>,
}

/// A survey of `share/bios` on the thread `neptron-bios` that the library
/// owns. Drop cancels it and joins the thread.
#[derive(Debug)]
struct Surveying {
    cancel: Arc<AtomicBool>,
    thread: Option<JoinHandle<(BiosSurvey, ArcadeState)>>,
}

impl Drop for Surveying {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            // The owner gave up the result, so a lost survey needs no
            // report here.
            let _ = thread.join();
        }
    }
}

/// What [`Library::start_check`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckStart {
    /// A check started; [`Library::poll_check`] gives its verdict.
    Started,
    /// The game is not an arcade game of a core with a check: it starts
    /// with no check.
    NotArcade,
    /// A check runs already; no second one starts.
    Running,
}

/// The core whose sets the arcade index lists, and whose sets the set
/// check reads before a launch.
pub const ARCADE_CORE: &str = "fbneo";

/// The core of the Naomi and Atomiswave sets. Its index comes from the
/// table of the core (`cargo xtask naomi-index`). The check before a
/// launch reads it for the BIOS set of the game.
pub const NAOMI_CORE: &str = "flycast";

/// The index file of `core` in `folder` (`data/arcade`).
pub fn index_file(folder: &Path, core: &str) -> PathBuf {
    folder.join(format!("{core}.idx"))
}

/// True when the games of `system` are arcade boards: the system data
/// sets `arcade_sets` (`arcade`, `neogeo`, `naomi`, `atomiswave`). A board
/// fills its monitor, so the video policy takes the arcade rules for it
/// (`PolicySettings::arcade`).
pub fn runs_arcade_boards(catalog: &Catalog, system: &str) -> bool {
    catalog.system(system).is_some_and(|s| s.arcade_sets)
}

/// The console timing file of a game (`data/timing`): in a folder of
/// arcade boards, the file of the board of the set, read from the index
/// of its core in `arcade_folder` (the FinalBurn Neo driver, or the BIOS
/// set of a Naomi or Atomiswave game); in a console folder, the file of
/// the system. The video policy gives the picture the active time of the
/// 15 kHz rows on a 15 kHz CRT, and of the 31 kHz rows on a CRT at the
/// console's VGA line. `None` for a board in no file, and with a log line
/// when the index or the timing data cannot be read: the game then keeps
/// the width of the preset.
pub fn console_timing(
    catalog: &Catalog,
    system: &str,
    stem: &str,
    arcade_folder: &Path,
) -> (Option<&'static TimingFile>, Option<String>) {
    let timings = match Timings::shared() {
        Ok(timings) => timings,
        Err(e) => {
            return (
                None,
                Some(format!("the console timing data is refused: {e}")),
            );
        }
    };
    let boards = runs_arcade_boards(catalog, system);
    let core = catalog.core_for(system).map_or("", |core| core.id.as_str());
    let (board, issue) = if boards {
        match arcade::board_of(&index_file(arcade_folder, core), stem) {
            Ok(board) => (board, None),
            Err(e) => (None, Some(format!("the board of {stem} is unknown: {e}"))),
        }
    } else {
        (None, None)
    };
    (timings.for_game(system, board.as_deref(), boards), issue)
}

/// The arcade index of the frontend. The first scan thread of the process
/// reads it, and the library keeps it for the life of the process: the
/// index of the image does not change while it runs.
#[derive(Debug, Clone)]
pub enum ArcadeState {
    /// No scan has read it yet.
    Unread,
    /// The index.
    Ready(Arc<ArcadeIndex>),
    /// The file is missing or cannot be read: why, as text. The arcade
    /// folders then list each zip by its file name, with no mark.
    Failed(String),
}

/// Why a scan runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanKind {
    /// The game list of a new boot, or of a return when no scan of every
    /// folder reached the cache in this power cycle. Every folder is read,
    /// because the stick may have been changed on another computer, whose
    /// exFAT driver may leave the folder times as they were.
    Boot,
    /// A return to the game list after a game, when a scan of every
    /// folder reached the cache in this power cycle
    /// ([`crate::Paths::library_scanned`]). Only the folders whose time
    /// changed are read.
    Check,
    /// The player asked for it. Every folder is read.
    Rescan,
}

/// What [`Library::start_scan`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanStart {
    /// A scan started.
    Started,
    /// A scan runs already; no second one starts.
    Running,
}

/// A scan that ended and replaced the index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scanned {
    /// Why it ran.
    pub kind: ScanKind,
    /// What changed from the index before it.
    pub changes: Changes,
    /// The index before it was empty: no cache, or a cache of another
    /// version.
    pub first: bool,
}

/// A scan on a thread that the library owns. Drop cancels the scan and
/// joins the thread; the scan stops at its next directory entry. The frame
/// thread only drops it at the end of the run.
#[derive(Debug)]
struct Running {
    kind: ScanKind,
    cancel: Arc<AtomicBool>,
    thread: Option<JoinHandle<Result<Prepared, String>>>,
}

/// What the scan thread gives back: the new index with its ids and its
/// changes, all made off the frame thread. The comparison and the ids of
/// 10,000 games take several milliseconds, up to tens on a loaded machine.
#[derive(Debug)]
struct Prepared {
    index: Arc<Index>,
    ids: GameIds,
    changes: Changes,
    arcade: ArcadeState,
    naomi: ArcadeState,
    bios: Option<BiosSurvey>,
}

/// The game ids of the index. An id comes from the system and the path of
/// its game, so it stays with the game when a scan adds or removes other
/// games, and the game list keeps its focus.
#[derive(Debug, Default)]
struct GameIds {
    /// The ids of each catalog system, in the order of its games.
    by_system: Vec<Vec<GameId>>,
    /// The ids of the folded clones of each catalog system, in the order
    /// of `SystemGames::folded`.
    folded: Vec<Vec<GameId>>,
    /// The catalog system and the place of each id.
    places: HashMap<u64, (usize, Slot)>,
}

/// Where a game is in the list of its system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slot {
    /// In the list, at this position.
    Listed(usize),
    /// Folded under its parent, at this position of the folded clones.
    Folded(usize),
}

/// A game of the index with its system and core.
#[derive(Debug, Clone, Copy)]
pub struct Found<'a> {
    /// The system.
    pub system: &'a SystemDef,
    /// The core of the system.
    pub core: &'a CoreDef,
    /// The game.
    pub game: &'a Game,
}

impl Library {
    /// The library with the index of the cache at `cache_path`. A missing
    /// cache, or one of an older format, gives an empty index; a damaged
    /// one gives an empty index and the reason. The scan then fills it.
    /// The cache load reads a file, so it runs at start, before the frame
    /// loop. `arcade_folder` holds the index of each core of arcade sets,
    /// which the first scan reads.
    pub fn load(
        catalog: Catalog,
        cache_path: &Path,
        arcade_folder: &Path,
    ) -> (Self, Option<String>) {
        let (index, issue) = match cache::load(cache_path, &catalog) {
            CacheLoad::Loaded(index) => (index, None),
            CacheLoad::Missing => (Index::new(), None),
            // An update writes a newer format; the old file is no fault,
            // and the scan that follows writes the new one.
            CacheLoad::Discarded(CacheError::Version { found, expected }) if found < expected => {
                (Index::new(), None)
            }
            CacheLoad::Discarded(e) => (Index::new(), Some(format!("library cache: {e}"))),
        };
        let mut library = Self::with_index(catalog, index);
        library.arcade_file = index_file(arcade_folder, ARCADE_CORE);
        library.naomi_file = index_file(arcade_folder, NAOMI_CORE);
        (library, issue)
    }

    fn with_index(catalog: Catalog, index: Index) -> Self {
        let ids = GameIds::of(&catalog, &index);
        Self {
            catalog,
            index: Arc::new(index),
            ids,
            scan: None,
            arcade_file: PathBuf::new(),
            arcade: ArcadeState::Unread,
            naomi_file: PathBuf::new(),
            naomi: ArcadeState::Unread,
            check: None,
            bios_folder: PathBuf::new(),
            core_systems: PathBuf::new(),
            bios: None,
            bios_changes: 0,
            surveying: None,
        }
    }

    /// Makes each later scan survey `folder` (`share/bios`) for the BIOS
    /// files of the catalog, on the scan thread.
    pub fn set_bios_folder(&mut self, folder: PathBuf) {
        self.bios_folder = folder;
    }

    /// Makes each later survey look for the BIOS archives of Naomi and
    /// Atomiswave in the `dc` folder of each system folder under `folder`
    /// (`state/system`) too, as the core does.
    pub fn set_core_systems(&mut self, folder: PathBuf) {
        self.core_systems = folder;
    }

    /// Starts a survey of the BIOS folder on its own thread, for the BIOS
    /// files page, when none runs and no scan runs. With `again` false it
    /// starts only when no survey is held: a game run has no scan, and the
    /// scan of the game list surveys after the games. The page passes true
    /// when it opens, so a file that the player copied since the last
    /// survey shows, and false when it loads again. The survey also looks
    /// for the BIOS archives of the Naomi and Atomiswave games of the index
    /// in their places under `roms` (`share/roms`), and reads the Flycast
    /// index when no scan has read it and the list has such a game.
    ///
    /// # Errors
    ///
    /// The text of the error when the thread cannot start.
    pub fn request_bios(&mut self, roms: &Path, again: bool) -> Result<(), String> {
        if (self.bios.is_some() && !again)
            || self.surveying.is_some()
            || self.scan.is_some()
            || self.bios_folder.as_os_str().is_empty()
        {
            return Ok(());
        }
        let catalog = self.catalog.clone();
        let folders = (
            self.bios_folder.clone(),
            roms.to_path_buf(),
            self.core_systems.clone(),
        );
        let index = Arc::clone(&self.index);
        let naomi = (self.naomi.clone(), self.naomi_file.clone());
        let cancel = Arc::new(AtomicBool::new(false));
        let theirs = Arc::clone(&cancel);
        let thread = thread::Builder::new()
            .name("neptron-bios".into())
            .spawn(move || {
                let naomi = if has_board_games(&catalog, &index, NAOMI_CORE) {
                    naomi.0.or_read(&naomi.1)
                } else {
                    naomi.0
                };
                let places = SurveyPlaces {
                    bios: folders.0.as_path(),
                    roms: folders.1.as_path(),
                    systems: folders.2.as_path(),
                };
                let survey = survey_all(&places, &catalog, &index, &naomi, &theirs);
                (survey, naomi)
            })
            .map_err(|e| format!("cannot start the BIOS survey thread: {e}"))?;
        self.surveying = Some(Surveying {
            cancel,
            thread: Some(thread),
        });
        Ok(())
    }

    /// Takes a finished survey of [`Library::request_bios`]. It never
    /// waits: the join runs only when the thread has ended. A Flycast
    /// index that the survey read is kept.
    pub fn poll_bios(&mut self) {
        let finished = self
            .surveying
            .as_ref()
            .and_then(|s| s.thread.as_ref())
            .is_some_and(JoinHandle::is_finished);
        if !finished {
            return;
        }
        let joined = self
            .surveying
            .take()
            .and_then(|mut s| s.thread.take())
            .map(JoinHandle::join);
        if let Some(Ok((survey, naomi))) = joined {
            self.bios = Some(survey);
            self.bios_changes += 1;
            if matches!(self.naomi, ArcadeState::Unread) {
                self.naomi = naomi;
            }
        }
    }

    /// The number of surveys that replaced the held one.
    pub fn bios_changes(&self) -> u64 {
        self.bios_changes
    }

    /// The BIOS files of the last survey, for the BIOS files page. `None`
    /// before the first survey of the run.
    pub fn bios(&self) -> Option<&BiosSurvey> {
        self.bios.as_ref()
    }

    /// Starts a scan of `roms` on its own thread, unless one runs. `now` is
    /// the wall time, which a [`ScanKind::Check`] compares with the folder
    /// times. The thread also compares the result with the index and makes
    /// the ids of the result.
    ///
    /// # Errors
    ///
    /// The text of the error when the thread cannot start.
    pub fn start_scan(
        &mut self,
        roms: PathBuf,
        kind: ScanKind,
        now: SystemTime,
    ) -> Result<ScanStart, String> {
        if self.scan.is_some() {
            return Ok(ScanStart::Running);
        }
        let catalog = self.catalog.clone();
        let previous = Arc::clone(&self.index);
        let cancel = Arc::new(AtomicBool::new(false));
        let theirs = Arc::clone(&cancel);
        let arcade = (self.arcade.clone(), self.arcade_file.clone());
        let naomi = (self.naomi.clone(), self.naomi_file.clone());
        let bios = self.bios_folder.clone();
        let systems = self.core_systems.clone();
        let thread = thread::Builder::new()
            .name("neptron-scan".into())
            .spawn(move || {
                let indexes = [arcade.0.or_read(&arcade.1), naomi.0.or_read(&naomi.1)];
                let mut prepared =
                    prepare(&roms, &catalog, indexes, &previous, kind, now, &theirs)?;
                if !bios.as_os_str().is_empty() {
                    let places = SurveyPlaces {
                        bios: &bios,
                        roms: &roms,
                        systems: &systems,
                    };
                    prepared.bios = Some(survey_all(
                        &places,
                        &catalog,
                        &prepared.index,
                        &prepared.naomi,
                        &theirs,
                    ));
                }
                Ok(prepared)
            })
            .map_err(|e| format!("cannot start the scan thread: {e}"))?;
        self.scan = Some(Running {
            kind,
            cancel,
            thread: Some(thread),
        });
        Ok(ScanStart::Started)
    }

    /// True while a scan runs.
    pub fn scanning(&self) -> bool {
        self.scan.is_some()
    }

    /// Takes the result of a finished scan: the new index replaces the old
    /// one, and the ids follow it. `None` while no scan has finished. It
    /// never waits: the join runs only when the thread has ended. A failed
    /// scan keeps the old index.
    ///
    /// The frame thread only swaps the new index in and drops the old one:
    /// about 0.4 ms for 10,000 games in the dev profile, which the test
    /// `ten_thousand_game_scan_end_fits_the_frame_budget` measures.
    pub fn poll(&mut self) -> Option<Result<Scanned, String>> {
        let finished = self
            .scan
            .as_ref()
            .and_then(|s| s.thread.as_ref())
            .is_some_and(JoinHandle::is_finished);
        if !finished {
            return None;
        }
        let mut running = self.scan.take()?;
        let kind = running.kind;
        let joined = running.thread.take()?.join();
        Some(match joined {
            Ok(Ok(prepared)) => Ok(self.replace(prepared, kind)),
            Ok(Err(e)) => Err(e),
            Err(_) => Err("the scan thread panicked".to_owned()),
        })
    }

    /// Puts a prepared index in place of the index, and says what changed.
    fn replace(&mut self, prepared: Prepared, kind: ScanKind) -> Scanned {
        let scanned = Scanned {
            kind,
            changes: prepared.changes,
            first: self.index.systems().is_empty(),
        };
        self.index = prepared.index;
        self.ids = prepared.ids;
        self.arcade = prepared.arcade;
        self.naomi = prepared.naomi;
        if prepared.bios.is_some() {
            self.bios = prepared.bios;
            self.bios_changes += 1;
        }
        scanned
    }

    /// The arcade index, as the last scan or check left it.
    pub fn arcade(&self) -> &ArcadeState {
        &self.arcade
    }

    /// The index of the Naomi and Atomiswave sets, as the last scan left
    /// it.
    pub fn naomi(&self) -> &ArcadeState {
        &self.naomi
    }

    /// Starts the set check of `game` on the thread `neptron-set-check`:
    /// the check of the set when its core has the arcade index, or the
    /// check of the BIOS zip of a Naomi or Atomiswave game. `roms` is
    /// `share/roms` and `bios` is `share/bios`. The frame thread then polls
    /// [`Library::poll_check`] and never waits.
    ///
    /// # Errors
    ///
    /// The text of the error when the thread cannot start.
    pub fn start_check(
        &mut self,
        game: GameId,
        roms: &Path,
        bios: &Path,
    ) -> Result<CheckStart, String> {
        if self.check.is_some() {
            return Ok(CheckStart::Running);
        }
        let Some(found) = self.game(game) else {
            return Ok(CheckStart::NotArcade);
        };
        let path = roms.join(found.game.path());
        let stem = found.game.stem().to_owned();
        let game_folder = path.parent().map(Path::to_path_buf).unwrap_or_default();
        let started = if found.core.id == ARCADE_CORE {
            Checking::start(
                game,
                CheckJob {
                    stem,
                    game_folder,
                    bios: bios.to_path_buf(),
                    arcade: self.arcade.clone(),
                    arcade_file: self.arcade_file.clone(),
                },
            )
        } else if found.core.id == NAOMI_CORE && found.system.arcade_sets {
            Checking::start_board(
                game,
                BoardJob {
                    stem,
                    content: path,
                    game_folder,
                    system_dc: self
                        .core_systems
                        .join(&found.system.folder)
                        .join(neptron_library::bios::CORE_DC_FOLDER),
                    index: self.naomi.clone(),
                    index_file: self.naomi_file.clone(),
                },
            )
        } else {
            return Ok(CheckStart::NotArcade);
        };
        let checking = started.map_err(|e| format!("cannot start the set check thread: {e}"))?;
        self.check = Some(checking);
        Ok(CheckStart::Started)
    }

    /// True while a set check runs.
    pub fn checking(&self) -> bool {
        self.check.is_some()
    }

    /// The game and the verdict of a finished set check, or `None` while
    /// none has finished. It never waits: the join runs only when the
    /// thread has ended. An index that the check read is kept: the index
    /// of FinalBurn Neo, or of Flycast.
    pub fn poll_check(&mut self) -> Option<(GameId, Result<Verdict, String>)> {
        if !self.check.as_ref().is_some_and(Checking::is_finished) {
            return None;
        }
        let checking = self.check.take()?;
        let game = checking.game;
        let kept = checking.index;
        let result = checking.join().map(|(verdict, state)| {
            let held = match kept {
                CheckedIndex::Arcade => &mut self.arcade,
                CheckedIndex::Naomi => &mut self.naomi,
            };
            if matches!(held, ArcadeState::Unread) {
                *held = state;
            }
            verdict
        });
        Some((game, result))
    }

    /// The index, shared, for the cache job of the writer thread.
    pub fn shared_index(&self) -> Arc<Index> {
        Arc::clone(&self.index)
    }

    /// The catalog.
    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    /// The index.
    pub fn index(&self) -> &Index {
        &self.index
    }

    /// The systems that hold games, in catalog order, for the home screen.
    pub fn systems(&self) -> Vec<SystemEntry> {
        self.catalog
            .systems()
            .iter()
            .enumerate()
            .filter_map(|(i, def)| {
                let count = self.index.count(&def.folder);
                (count > 0).then(|| {
                    SystemEntry::new(
                        system_id(i),
                        def.name.clone(),
                        u32::try_from(count).unwrap_or(u32::MAX),
                    )
                })
            })
            .collect()
    }

    /// The rows `first..first + count` of a game list. Favourites and
    /// recent games are not kept in the MVP, so their lists are empty.
    pub fn window(&self, source: GameSource, first: usize, count: usize) -> GameWindow {
        match source {
            GameSource::System(id) => self.system_window(id, first, count),
            GameSource::Versions(game) => self.versions_window(game, first, count),
            GameSource::Favourites | GameSource::Recents => {
                GameWindow::new(source, 0, 0, Vec::new())
            }
        }
    }

    fn system_window(&self, id: SystemId, first: usize, count: usize) -> GameWindow {
        let source = GameSource::System(id);
        let Some(def) = self.catalog.systems().get(id.0 as usize) else {
            return GameWindow::new(source, 0, 0, Vec::new());
        };
        let total = self.index.count(&def.folder);
        let ids = self
            .ids
            .by_system
            .get(id.0 as usize)
            .map_or(&[][..], |ids| ids.get(first..).unwrap_or(&[]));
        let list = self.index.system(&def.folder);
        let rows = self
            .index
            .page(&def.folder, first, count)
            .iter()
            .zip(ids)
            .map(|(game, game_id)| {
                let versions = list.map_or(0, |l| l.versions_range(game.stem()).len());
                entry(*game_id, id, game, game.name().to_owned())
                    .with_versions(u32::try_from(versions).unwrap_or(u32::MAX))
            })
            .collect();
        GameWindow::new(source, first, total, rows)
    }

    /// The game `parent` first, then its folded clones. Each row names its
    /// details, for example the region, because the versions often share
    /// one title.
    fn versions_window(&self, parent: GameId, first: usize, count: usize) -> GameWindow {
        let source = GameSource::Versions(parent);
        let Some(&(s, Slot::Listed(_))) = self.ids.places.get(&parent.0) else {
            return GameWindow::new(source, 0, 0, Vec::new());
        };
        let Some((def, found)) = self.catalog.systems().get(s).zip(self.game(parent)) else {
            return GameWindow::new(source, 0, 0, Vec::new());
        };
        let Some(list) = self.index.system(&def.folder) else {
            return GameWindow::new(source, 0, 0, Vec::new());
        };
        let range = list.versions_range(found.game.stem());
        let folded_ids = self.ids.folded.get(s).map_or(&[][..], Vec::as_slice);
        let clones = list
            .folded()
            .get(range.clone())
            .unwrap_or(&[])
            .iter()
            .zip(folded_ids.get(range).unwrap_or(&[]));
        let system = system_id(s);
        let all: Vec<GameEntry> = std::iter::once((found.game, &parent))
            .chain(clones)
            .map(|(game, id)| entry(*id, system, game, versioned_title(game)))
            .collect();
        let total = all.len();
        let rows = all.into_iter().skip(first).take(count).collect();
        GameWindow::new(source, first.min(total), total, rows)
    }

    /// The game with this id.
    pub fn game(&self, id: GameId) -> Option<Found<'_>> {
        let &(system_index, slot) = self.ids.places.get(&id.0)?;
        let system = self.catalog.systems().get(system_index)?;
        let list = self.index.system(&system.folder)?;
        let game = match slot {
            Slot::Listed(i) => list.games().get(i)?,
            Slot::Folded(i) => list.folded().get(i)?,
        };
        let core = self.catalog.core_for(&system.folder)?;
        Some(Found { system, core, game })
    }

    /// The game of a relaunch file.
    pub fn find(&self, game: &GameRef) -> Option<GameId> {
        let system_index = self
            .catalog
            .systems()
            .iter()
            .position(|s| s.folder == game.system)?;
        let list = self.index.system(&game.system)?;
        if let Some(i) = list.games().iter().position(|g| g.path() == game.path) {
            return self.ids.by_system.get(system_index)?.get(i).copied();
        }
        let i = list.folded().iter().position(|g| g.path() == game.path)?;
        self.ids.folded.get(system_index)?.get(i).copied()
    }

    /// The title of the game of a relaunch file, as the list shows it: the
    /// title of an arcade set, or the file name with no extension. A game
    /// the index does not list yet gets its file name.
    pub fn title(&self, game: &GameRef) -> String {
        self.find(game).and_then(|id| self.game(id)).map_or_else(
            || {
                Path::new(&game.path)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&game.path)
                    .to_owned()
            },
            |found| found.game.name().to_owned(),
        )
    }

    /// The relaunch reference of a game.
    pub fn reference(&self, id: GameId) -> Option<GameRef> {
        let found = self.game(id)?;
        Some(GameRef {
            system: found.system.folder.clone(),
            path: found.game.path().to_owned(),
        })
    }

    /// The system and core of a game that the index does not list yet: a
    /// relaunch into a game found by a scan that has not reached the cache,
    /// or a launch from the control protocol.
    pub fn resolve(&self, system: &str) -> Option<(&SystemDef, &CoreDef)> {
        let def = self.catalog.system(system)?;
        Some((def, self.catalog.core_for(system)?))
    }
}

/// The row of `game` in a list, with `title` and its marks.
fn entry(id: GameId, system: SystemId, game: &Game, title: String) -> GameEntry {
    let marks = game.marks();
    GameEntry::new(id, system, title).with_marks(GameMarks {
        vertical: marks.vertical,
        not_working: marks.not_working,
        unknown_set: marks.unknown_set,
    })
}

/// The title of a game with its details, `Star Patrol (Japan)`, or the
/// title alone when it has none.
fn versioned_title(game: &Game) -> String {
    if game.details().is_empty() {
        game.name().to_owned()
    } else {
        format!("{} ({})", game.name(), game.details())
    }
}

fn system_id(index: usize) -> SystemId {
    SystemId(u32::try_from(index).unwrap_or(u32::MAX))
}

impl Drop for Running {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            // The owner gave up the result, so a cancelled or failed scan
            // needs no report here.
            let _ = thread.join();
        }
    }
}

/// The work of the scan thread: the scan, the comparison with `previous`,
/// and the ids of the result. A [`ScanKind::Check`] keeps the unchanged
/// folders of `previous`; the other kinds read every folder.
fn prepare(
    roms: &Path,
    catalog: &Catalog,
    [arcade, naomi]: [ArcadeState; 2],
    previous: &Index,
    kind: ScanKind,
    now: SystemTime,
    cancel: &AtomicBool,
) -> Result<Prepared, String> {
    let none = Index::new();
    let base = match kind {
        ScanKind::Check => previous,
        ScanKind::Boot | ScanKind::Rescan => &none,
    };
    let mut indexes = arcade.indexes();
    indexes.extend(naomi.indexes());
    let outcome = refresh(roms, catalog, &indexes, base, now, cancel, &mut |_| {})
        .map_err(|e| e.to_string())?;
    Ok(Prepared {
        changes: changes(previous, &outcome.index),
        ids: GameIds::of(catalog, &outcome.index),
        index: Arc::new(outcome.index),
        arcade,
        naomi,
        bios: None,
    })
}

/// The folders of a survey of the BIOS files page.
struct SurveyPlaces<'a> {
    /// `share/bios`.
    bios: &'a Path,
    /// `share/roms`.
    roms: &'a Path,
    /// `state/system`, the system folders of the cores.
    systems: &'a Path,
}

/// The survey of the BIOS files page: the BIOS files in `share/bios`, and
/// the BIOS archives that the Naomi and Atomiswave games of `index` need,
/// looked for in their places under `share/roms` and `state/system`. With
/// no Flycast index the survey has no BIOS sets and records why, but only
/// when the list has such a game.
fn survey_all(
    places: &SurveyPlaces<'_>,
    catalog: &Catalog,
    index: &Index,
    naomi: &ArcadeState,
    cancel: &AtomicBool,
) -> BiosSurvey {
    let mut survey = neptron_library::bios::survey(places.bios, catalog, cancel);
    if !has_board_games(catalog, index, NAOMI_CORE) {
        return survey;
    }
    match naomi {
        ArcadeState::Ready(flycast) => {
            let needs = neptron_library::bios::board_needs(catalog, index, flycast);
            let found = neptron_library::bios::locate(places.roms, places.systems, needs, cancel);
            survey.with_boards(found)
        }
        ArcadeState::Failed(why) => {
            survey.unreadable.push(format!(
                "the BIOS sets of Naomi and Atomiswave are unknown: {why}"
            ));
            survey
        }
        ArcadeState::Unread => survey,
    }
}

impl ArcadeState {
    /// The state after a read of `file` when the index is unread; any
    /// other state as it is. The read takes a few hundred milliseconds, so
    /// only a thread that may block calls this.
    pub fn or_read(self, file: &Path) -> Self {
        match self {
            Self::Unread => match arcade::read(file) {
                Ok(index) => Self::Ready(Arc::new(index)),
                Err(e) => Self::Failed(e.to_string()),
            },
            other => other,
        }
    }

    /// The indexes for the scan: the index when it is ready, else none.
    pub fn indexes(&self) -> Vec<Arc<ArcadeIndex>> {
        match self {
            Self::Ready(index) => vec![Arc::clone(index)],
            Self::Unread | Self::Failed(_) => Vec::new(),
        }
    }
}

impl GameIds {
    /// The ids of every game of `index`. An id is the FNV-1a hash of the
    /// system and the path; an id that another game has already takes the
    /// next free number, so ids never collide, and they depend only on the
    /// index.
    fn of(catalog: &Catalog, index: &Index) -> Self {
        let mut by_system = Vec::with_capacity(catalog.systems().len());
        let mut folded = Vec::with_capacity(catalog.systems().len());
        let mut places = HashMap::with_capacity(index.total());
        for (s, def) in catalog.systems().iter().enumerate() {
            let list = index.system(&def.folder);
            let games = list.map_or(&[][..], |g| g.games());
            let clones = list.map_or(&[][..], |g| g.folded());
            let mut place = |game: &Game, slot: Slot| {
                let id = free_id(&places, stable_id(&def.folder, game.path()));
                places.insert(id, (s, slot));
                GameId(id)
            };
            let listed = games
                .iter()
                .enumerate()
                .map(|(i, g)| place(g, Slot::Listed(i)))
                .collect();
            let hidden = clones
                .iter()
                .enumerate()
                .map(|(i, g)| place(g, Slot::Folded(i)))
                .collect();
            by_system.push(listed);
            folded.push(hidden);
        }
        Self {
            by_system,
            folded,
            places,
        }
    }
}

/// `id`, or the next number after it that `places` does not hold. The
/// index holds far fewer than 2^64 games, so the loop ends.
fn free_id(places: &HashMap<u64, (usize, Slot)>, mut id: u64) -> u64 {
    while places.contains_key(&id) {
        id = id.wrapping_add(1);
    }
    id
}

/// The 64-bit FNV-1a hash of `system`, a zero byte and `path`.
fn stable_id(system: &str, path: &str) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    system
        .bytes()
        .chain([0])
        .chain(path.bytes())
        .fold(OFFSET, |h, b| (h ^ u64::from(b)).wrapping_mul(PRIME))
}

/// The notice text of the changes of a scan, for example `3 games added,
/// 1 removed.`, or `None` when nothing changed.
pub fn changes_text(changes: &Changes) -> Option<String> {
    let parts = [
        (changes.added, "added"),
        (changes.removed, "removed"),
        (changes.changed, "changed"),
    ];
    let mut text = String::new();
    for (n, what) in parts.into_iter().filter(|(n, _)| *n > 0) {
        if text.is_empty() {
            let noun = if n == 1 { "game" } else { "games" };
            text = format!("{n} {noun} {what}");
        } else {
            text.push_str(&format!(", {n} {what}"));
        }
    }
    (!text.is_empty()).then(|| text + ".")
}

#[cfg(test)]
mod tests {
    use neptron_library::SystemGames;

    use super::*;

    fn library() -> Library {
        let games = vec![
            Game::new("Beta".to_owned(), "snes/Beta.sfc".to_owned()),
            Game::new("Alpha".to_owned(), "snes/Alpha.sfc".to_owned()),
        ];
        Library::with_index(
            Catalog::builtin().expect("catalog"),
            Index::from_systems(vec![SystemGames::new("snes".to_owned(), games)]),
        )
    }

    #[test]
    fn only_systems_with_games_show() {
        let systems = library().systems();
        assert_eq!(systems.len(), 1);
        assert_eq!(systems[0].id, SystemId(1));
        assert_eq!(systems[0].game_count, 2);
    }

    #[test]
    fn a_window_holds_the_rows_and_their_numbers() {
        let lib = library();
        let window = lib.window(GameSource::System(SystemId(1)), 1, 10);
        assert_eq!(window.total, 2);
        assert_eq!(window.first, 1);
        assert_eq!(window.rows.len(), 1);
        let found = lib.game(window.rows[0].id).expect("the game");
        assert_eq!(found.game.name(), "Beta");
        assert_eq!(found.core.id, "snes9x");
        assert!(lib.window(GameSource::Favourites, 0, 10).rows.is_empty());
        assert!(
            lib.window(GameSource::System(SystemId(9)), 0, 10)
                .rows
                .is_empty()
        );
    }

    #[test]
    fn a_game_reference_finds_the_same_game() {
        let lib = library();
        let id = lib.find(&GameRef {
            system: "snes".to_owned(),
            path: "snes/Alpha.sfc".to_owned(),
        });
        let id = id.expect("found");
        assert_eq!(lib.game(id).expect("game").game.name(), "Alpha");
        assert_eq!(lib.reference(id).expect("ref").path, "snes/Alpha.sfc");
        assert!(lib.game(GameId(u64::MAX)).is_none());
    }

    /// A temporary games folder with `files`, removed on drop.
    struct Roms(PathBuf);

    impl Roms {
        fn new(label: &str, files: &[&str]) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "neptron-app-library-{label}-{}",
                std::process::id()
            ));
            // A leftover of an earlier run with the same process id.
            let _ = std::fs::remove_dir_all(&dir);
            for file in files {
                let path = dir.join(file);
                std::fs::create_dir_all(path.parent().expect("a folder")).expect("folder");
                std::fs::write(path, b"rom").expect("file");
            }
            Self(dir)
        }
    }

    impl Drop for Roms {
        fn drop(&mut self) {
            // A folder left in the temporary directory does no harm.
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Polls until the scan ends. The scan thread ends by itself, so the
    /// loop ends; it yields and never sleeps.
    fn wait(lib: &mut Library) -> Result<Scanned, String> {
        loop {
            if let Some(result) = lib.poll() {
                return result;
            }
            std::thread::yield_now();
        }
    }

    #[test]
    fn an_id_stays_with_its_game_when_the_list_changes() {
        let lib = library();
        let alpha = lib.find(&GameRef {
            system: "snes".to_owned(),
            path: "snes/Alpha.sfc".to_owned(),
        });
        let games = vec![
            Game::new("Beta".to_owned(), "snes/Beta.sfc".to_owned()),
            Game::new("Alpha".to_owned(), "snes/Alpha.sfc".to_owned()),
            Game::new("Aardvark".to_owned(), "snes/Aardvark.sfc".to_owned()),
        ];
        let grown = Library::with_index(
            Catalog::builtin().expect("catalog"),
            Index::from_systems(vec![SystemGames::new("snes".to_owned(), games)]),
        );
        let moved = grown.find(&GameRef {
            system: "snes".to_owned(),
            path: "snes/Alpha.sfc".to_owned(),
        });
        assert_eq!(moved, alpha);
        let window = grown.window(GameSource::System(SystemId(1)), 0, 10);
        assert_eq!(window.rows[1].id, alpha.expect("an id"));
        assert_eq!(window.rows[1].title, "Alpha");
    }

    #[test]
    fn a_taken_id_gives_the_next_free_number() {
        let mut places = HashMap::new();
        places.insert(7, (0, Slot::Listed(0)));
        places.insert(8, (0, Slot::Listed(1)));
        places.insert(u64::MAX, (0, Slot::Listed(2)));
        assert_eq!(free_id(&places, 7), 9);
        assert_eq!(free_id(&places, 5), 5);
        assert_eq!(free_id(&places, u64::MAX), 0);
        assert_ne!(stable_id("snes", "a/b"), stable_id("snes/a", "b"));
    }

    #[test]
    fn the_notice_text_names_each_kind_of_change() {
        let c = |added, removed, changed| Changes {
            added,
            removed,
            changed,
        };
        assert_eq!(changes_text(&c(0, 0, 0)), None);
        assert_eq!(
            changes_text(&c(3, 1, 0)).as_deref(),
            Some("3 games added, 1 removed.")
        );
        assert_eq!(
            changes_text(&c(0, 1, 1)).as_deref(),
            Some("1 game removed, 1 changed.")
        );
    }

    #[test]
    fn a_rescan_replaces_the_index_and_a_second_waits() {
        let roms = Roms::new("rescan", &["snes/Alpha.sfc", "nes/New.nes"]);
        let mut lib = library();
        let now = SystemTime::now();
        assert_eq!(
            lib.start_scan(roms.0.clone(), ScanKind::Rescan, now),
            Ok(ScanStart::Started)
        );
        assert!(lib.scanning());
        assert_eq!(
            lib.start_scan(roms.0.clone(), ScanKind::Check, now),
            Ok(ScanStart::Running)
        );
        let scanned = wait(&mut lib).expect("the scan");
        assert_eq!(scanned.kind, ScanKind::Rescan);
        assert!(!scanned.first);
        // Alpha had size 0 and now 3 bytes; Beta is gone; New is new.
        assert_eq!(
            scanned.changes,
            Changes {
                added: 1,
                removed: 1,
                changed: 1
            }
        );
        assert!(!lib.scanning());
        assert_eq!(lib.systems().len(), 2);
        assert!(lib.poll().is_none());
    }

    #[test]
    fn the_systems_of_arcade_sets_run_arcade_boards() {
        let catalog = Catalog::builtin().expect("catalog");
        for boards in ["arcade", "neogeo", "naomi", "atomiswave"] {
            assert!(runs_arcade_boards(&catalog, boards), "{boards}");
        }
        for console in ["nes", "snes", "megadrive", "dreamcast", "unknown"] {
            assert!(!runs_arcade_boards(&catalog, console), "{console}");
        }
    }

    /// A Neo Geo set gets the timing of its board from the `neogeo` and
    /// the `arcade` folder; a console gets the timing of its system; a set
    /// of a board with no timing, and a missing index, get none.
    #[test]
    fn a_game_gets_the_timing_of_its_board_or_its_system() {
        use neptron_library::arcade::{IndexSource, SetRecord};
        let catalog = Catalog::builtin().expect("catalog");
        let dir =
            std::env::temp_dir().join(format!("neptron-console-timing-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("fbneo.idx");
        let set = |name: &str, board: &str| {
            let mut set = SetRecord::new(name.to_owned(), name.to_owned());
            set.board = board.to_owned();
            set
        };
        let source = IndexSource {
            core: ARCADE_CORE.to_owned(),
            ..IndexSource::default()
        };
        let sets = vec![
            set("mslug", "neogeo/d_neogeo.cpp"),
            set("kof98a", "neogeo/d_neogeo.cpp"),
            set("ms5pcb", "neogeo/d_neogeo.cpp"),
            set("sf2", "capcom/d_cps1.cpp"),
            set("ssf2t", "capcom/d_cps2.cpp"),
            set("rtype", "irem/d_m72.cpp"),
        ];
        let index = ArcadeIndex::from_sets(source, sets).expect("valid");
        std::fs::write(&path, arcade::encode(&index).expect("encodes")).expect("index file");
        let timings = Timings::shared().expect("timing data");
        let neogeo = &timings
            .for_board("neogeo/d_neogeo.cpp")
            .expect("neogeo")
            .timing;
        for stem in ["mslug", "KOF98A", "ms5pcb"] {
            for system in ["neogeo", "arcade"] {
                let (got, issue) = console_timing(&catalog, system, stem, &dir);
                assert_eq!(got.map(|f| &f.timing), Some(neogeo), "{system}/{stem}");
                assert_eq!(issue, None);
            }
        }
        for stem in ["sf2", "ssf2t"] {
            let (got, _) = console_timing(&catalog, "arcade", stem, &dir);
            assert_eq!(
                got.and_then(|f| f.timing.time_for(384, 59_637)),
                Some(neptron_types::ActiveTime::DotClockHz(8_000_000)),
                "{stem}"
            );
        }
        assert_eq!(
            console_timing(&catalog, "arcade", "rtype", &dir),
            (None, None)
        );
        assert_eq!(
            console_timing(&catalog, "arcade", "nothere", &dir),
            (None, None)
        );
        let (snes, _) = console_timing(&catalog, "snes", "mslug", &dir);
        assert_eq!(snes, timings.for_system("snes"));
        let (none, issue) = console_timing(&catalog, "neogeo", "mslug", &dir.join("missing"));
        assert_eq!(none, None);
        assert!(issue.is_some_and(|i| i.contains("mslug")));
        // The folder is the test's own; a failed removal leaves a temp folder.
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn write_arcade_index(path: &Path) {
        use neptron_library::arcade::{IndexSource, SetRecord};
        let mut set = SetRecord::new("starpat".to_owned(), "Star Patrol".to_owned());
        set.flags.vertical = true;
        let source = IndexSource {
            core: ARCADE_CORE.to_owned(),
            ..IndexSource::default()
        };
        let index = ArcadeIndex::from_sets(source, vec![set]).expect("valid");
        std::fs::write(path, arcade::encode(&index).expect("encodes")).expect("index file");
    }

    #[test]
    fn the_first_scan_reads_the_arcade_index_and_keeps_it() {
        let roms = Roms::new(
            "arcade",
            &["roms/arcade/starpat.zip", "roms/arcade/odd.zip"],
        );
        let file = roms.0.join("fbneo.idx");
        write_arcade_index(&file);
        let (mut lib, _) = Library::load(
            Catalog::builtin().expect("catalog"),
            &roms.0.join("library.cache"),
            &roms.0,
        );
        assert!(matches!(lib.arcade(), ArcadeState::Unread));
        let now = SystemTime::now();
        lib.start_scan(roms.0.join("roms"), ScanKind::Boot, now)
            .expect("the thread starts");
        wait(&mut lib).expect("the scan");
        assert!(matches!(lib.arcade(), ArcadeState::Ready(_)));
        let arcade = lib.index().system("arcade").expect("arcade");
        let names: Vec<&str> = arcade.games().iter().map(Game::name).collect();
        assert_eq!(names, ["odd", "Star Patrol"]);
        assert!(arcade.games()[0].marks().unknown_set);

        std::fs::remove_file(&file).expect("remove the index");
        lib.start_scan(roms.0.join("roms"), ScanKind::Rescan, now)
            .expect("the thread starts");
        wait(&mut lib).expect("the scan");
        assert!(
            matches!(lib.arcade(), ArcadeState::Ready(_)),
            "the index is read once"
        );
    }

    /// An index of the `flycast` core with invented sets: a BIOS set, a
    /// vertical game of that BIOS and a clone.
    fn write_naomi_index(path: &Path) {
        use neptron_library::arcade::{IndexSource, SetRecord};
        let mut bios = SetRecord::new("zbios".to_owned(), "Zed BIOS".to_owned());
        bios.flags.bios = true;
        bios.roms.push(neptron_library::arcade::RomRecord {
            name: "zb1.bin".to_owned(),
            size: 64,
            crc: Some(0x32),
            merge: None,
        });
        let mut game = SetRecord::new("tallship".to_owned(), "Tall Ship".to_owned());
        game.flags.vertical = true;
        game.romof = Some("zbios".to_owned());
        game.board = "zbios".to_owned();
        let mut clone = SetRecord::new("tallshipj".to_owned(), "Tall Ship".to_owned());
        clone.parent = Some("tallship".to_owned());
        clone.romof = Some("tallship".to_owned());
        clone.details = "Japan".to_owned();
        let source = IndexSource {
            core: NAOMI_CORE.to_owned(),
            ..IndexSource::default()
        };
        let index = ArcadeIndex::from_sets(source, vec![bios, game, clone]).expect("valid");
        std::fs::write(path, arcade::encode(&index).expect("encodes")).expect("index file");
    }

    #[test]
    fn the_naomi_and_atomiswave_sets_come_from_the_index_of_flycast() {
        let roms = Roms::new(
            "naomi",
            &[
                "roms/naomi/tallship.zip",
                "roms/naomi/tallshipj.zip",
                "roms/naomi/zbios.zip",
                "roms/naomi/mystery.zip",
                "roms/atomiswave/tallship.zip",
                "roms/dreamcast/tallship.cdi",
            ],
        );
        write_naomi_index(&roms.0.join("flycast.idx"));
        let (mut lib, _) = Library::load(
            Catalog::builtin().expect("catalog"),
            &roms.0.join("library.cache"),
            &roms.0,
        );
        lib.start_scan(roms.0.join("roms"), ScanKind::Boot, SystemTime::now())
            .expect("the thread starts");
        wait(&mut lib).expect("the scan");
        let ArcadeState::Ready(index) = lib.naomi() else {
            panic!("the index of flycast is read: {:?}", lib.naomi());
        };
        assert!(
            matches!(lib.arcade(), ArcadeState::Failed(_)),
            "no fbneo.idx in the folder"
        );

        let naomi = lib.index().system("naomi").expect("naomi");
        let names: Vec<&str> = naomi.games().iter().map(Game::name).collect();
        assert_eq!(names, ["mystery", "Tall Ship"], "the BIOS set is hidden");
        assert!(naomi.games()[0].marks().unknown_set);
        let ship = &naomi.games()[1];
        assert!(ship.marks().vertical, "the turn is known before the launch");
        assert_eq!(naomi.versions(ship.stem()).len(), 1, "the clone is folded");
        let set = index.find(ship.stem()).expect("the set");
        assert_eq!(
            index.bios_of(set).map(|b| b.name.as_str()),
            Some("zbios"),
            "the BIOS of the game is known"
        );

        let aw = lib.index().system("atomiswave").expect("atomiswave");
        assert_eq!(aw.games()[0].name(), "Tall Ship");
        let dc = lib.index().system("dreamcast").expect("dreamcast");
        assert_eq!(dc.games()[0].name(), "tallship", "a disc keeps its name");
        assert!(!dc.games()[0].marks().unknown_set);

        let catalog = lib.catalog().clone();
        let (timing, issue) = console_timing(&catalog, "naomi", "tallship", &roms.0);
        assert_eq!(
            (timing, issue),
            (None, None),
            "the BIOS zbios of the test index is no board of the timing data, and the index is read"
        );
    }

    /// The BIOS zip of a Naomi game counts in the folder of the game and
    /// in the `dc` folder of the system folder: the clone in a subfolder
    /// misses it, and the Atomiswave game finds a 7z archive in `dc`.
    #[test]
    fn a_scan_finds_the_bios_sets_of_the_naomi_games_in_their_folders() {
        let roms = Roms::new(
            "naomi-bios",
            &[
                "roms/naomi/tallship.zip",
                "roms/naomi/zbios.zip",
                "roms/naomi/more/tallshipj.zip",
                "roms/aw/tallship.zip",
                "state/system/atomiswave/dc/zbios.7z",
            ],
        );
        write_naomi_index(&roms.0.join("flycast.idx"));
        let (mut lib, _) = Library::load(
            Catalog::builtin().expect("catalog"),
            &roms.0.join("library.cache"),
            &roms.0,
        );
        lib.set_bios_folder(roms.0.join("bios"));
        lib.set_core_systems(roms.0.join("state/system"));
        lib.start_scan(roms.0.join("roms"), ScanKind::Boot, SystemTime::now())
            .expect("the thread starts");
        wait(&mut lib).expect("the scan");
        let survey = lib.bios().expect("the scan surveys");
        type Sets<'a> = Vec<(&'a str, &'a str, Vec<(&'a str, usize, bool)>)>;
        let sets: Sets<'_> = survey
            .boards()
            .iter()
            .map(|b| {
                let folders = b
                    .folders
                    .iter()
                    .map(|f| (f.folder.as_str(), f.games, f.found))
                    .collect();
                (b.system.as_str(), b.set.as_str(), folders)
            })
            .collect();
        assert_eq!(
            sets,
            [
                (
                    "naomi",
                    "zbios",
                    vec![("naomi", 1, true), ("naomi/more", 1, false)]
                ),
                ("atomiswave", "zbios", vec![("aw", 1, true)]),
            ]
        );
        assert!(
            roms.0.join("roms/naomi/zbios.zip").is_file(),
            "nothing in roms is moved"
        );
    }

    #[test]
    fn the_page_survey_reads_the_flycast_index_and_keeps_it() {
        let roms = Roms::new("naomi-request", &["roms/naomi/tallship.zip"]);
        write_naomi_index(&roms.0.join("flycast.idx"));
        let games = vec![Game::new(
            "Tall Ship".to_owned(),
            "naomi/tallship.zip".to_owned(),
        )];
        let mut lib = Library::with_index(
            Catalog::builtin().expect("catalog"),
            Index::from_systems(vec![SystemGames::new("naomi".to_owned(), games)]),
        );
        lib.naomi_file = index_file(&roms.0, NAOMI_CORE);
        lib.set_bios_folder(roms.0.join("bios"));
        lib.request_bios(&roms.0.join("roms"), false)
            .expect("the thread starts");
        surveyed(&mut lib, 1);
        let survey = lib.bios().expect("a survey");
        assert_eq!(survey.boards().len(), 1);
        assert_eq!(survey.boards()[0].set, "zbios");
        assert_eq!(survey.boards()[0].name, "Naomi");
        assert!(!survey.boards()[0].is_found());
        assert!(
            matches!(lib.naomi(), ArcadeState::Ready(_)),
            "the index that the survey read is kept"
        );
    }

    /// Polls until the library holds `changes` surveys. The survey thread
    /// ends by itself, so the loop ends; it yields and never sleeps.
    fn surveyed(lib: &mut Library, changes: u64) {
        while lib.bios_changes() < changes {
            lib.poll_bios();
            std::thread::yield_now();
        }
    }

    /// A zip that the player copies after a survey shows when the page
    /// opens again; a page that only loads again keeps the held survey.
    #[test]
    fn the_page_surveys_again_when_it_opens() {
        let roms = Roms::new("naomi-again", &["roms/naomi/tallship.zip"]);
        write_naomi_index(&roms.0.join("flycast.idx"));
        let games = vec![Game::new(
            "Tall Ship".to_owned(),
            "naomi/tallship.zip".to_owned(),
        )];
        let mut lib = Library::with_index(
            Catalog::builtin().expect("catalog"),
            Index::from_systems(vec![SystemGames::new("naomi".to_owned(), games)]),
        );
        lib.naomi_file = index_file(&roms.0, NAOMI_CORE);
        lib.set_bios_folder(roms.0.join("bios"));
        let share = roms.0.join("roms");
        lib.request_bios(&share, true).expect("the thread starts");
        surveyed(&mut lib, 1);
        assert!(!lib.bios().expect("a survey").boards()[0].is_found());

        std::fs::write(share.join("naomi/zbios.zip"), b"zip").expect("the copy");
        lib.request_bios(&share, false).expect("no thread");
        assert!(
            lib.surveying.is_none(),
            "a load of the page keeps the survey"
        );
        lib.request_bios(&share, true).expect("the thread starts");
        assert!(lib.surveying.is_some(), "an open of the page surveys again");
        surveyed(&mut lib, 2);
        assert!(lib.bios().expect("a survey").boards()[0].is_found());
    }

    /// With no Naomi or Atomiswave game the survey reads no Flycast index
    /// and logs nothing about it.
    #[test]
    fn a_list_with_no_naomi_game_reads_no_flycast_index() {
        let roms = Roms::new("naomi-none", &["roms/snes/a.sfc"]);
        let games = vec![Game::new("a".to_owned(), "snes/a.sfc".to_owned())];
        let mut lib = Library::with_index(
            Catalog::builtin().expect("catalog"),
            Index::from_systems(vec![SystemGames::new("snes".to_owned(), games)]),
        );
        lib.naomi_file = index_file(&roms.0, NAOMI_CORE);
        lib.set_bios_folder(roms.0.join("bios"));
        lib.request_bios(&roms.0.join("roms"), true)
            .expect("the thread starts");
        surveyed(&mut lib, 1);
        let survey = lib.bios().expect("a survey");
        assert!(survey.boards().is_empty());
        assert!(survey.unreadable.is_empty(), "{:?}", survey.unreadable);
        assert!(
            matches!(lib.naomi(), ArcadeState::Unread),
            "no index file exists, and none is read"
        );
    }

    #[test]
    fn with_no_flycast_index_the_survey_says_why_and_lists_no_bios_set() {
        let roms = Roms::new("naomi-no-index", &["roms/naomi/tallship.zip"]);
        let games = vec![Game::new(
            "tallship".to_owned(),
            "naomi/tallship.zip".to_owned(),
        )];
        let index = Index::from_systems(vec![SystemGames::new("naomi".to_owned(), games)]);
        let naomi = ArcadeState::Unread.or_read(&roms.0.join("flycast.idx"));
        let (bios, share, systems) = (
            roms.0.join("bios"),
            roms.0.join("roms"),
            roms.0.join("state/system"),
        );
        let places = SurveyPlaces {
            bios: &bios,
            roms: &share,
            systems: &systems,
        };
        let survey = survey_all(
            &places,
            &Catalog::builtin().expect("catalog"),
            &index,
            &naomi,
            &AtomicBool::new(false),
        );
        assert!(survey.boards().is_empty());
        assert!(
            survey.unreadable.iter().any(|l| l.contains("flycast.idx")),
            "{:?}",
            survey.unreadable
        );
    }

    /// Polls until the set check ends. The check thread ends by itself, so
    /// the loop ends; it yields and never sleeps.
    fn checked(lib: &mut Library) -> (GameId, Result<Verdict, String>) {
        loop {
            if let Some(done) = lib.poll_check() {
                return done;
            }
            std::thread::yield_now();
        }
    }

    #[test]
    fn a_naomi_game_gets_the_check_of_its_bios_zip_and_the_index_is_kept() {
        let roms = Roms::new(
            "naomi-check",
            &["roms/naomi/tallship.zip", "roms/dreamcast/tallship.cdi"],
        );
        write_naomi_index(&roms.0.join("flycast.idx"));
        let mut lib = Library::with_index(
            Catalog::builtin().expect("catalog"),
            Index::from_systems(vec![
                SystemGames::new(
                    "naomi".to_owned(),
                    vec![Game::new(
                        "Tall Ship".to_owned(),
                        "naomi/tallship.zip".to_owned(),
                    )],
                ),
                SystemGames::new(
                    "dreamcast".to_owned(),
                    vec![Game::new(
                        "tallship".to_owned(),
                        "dreamcast/tallship.cdi".to_owned(),
                    )],
                ),
            ]),
        );
        lib.naomi_file = index_file(&roms.0, NAOMI_CORE);
        let (share_roms, bios) = (roms.0.join("roms"), roms.0.join("bios"));
        // A zip with an empty central directory: a split set that holds no
        // ROM of the BIOS set. A file that is no zip would pass the check.
        let mut empty_zip = 0x0605_4b50u32.to_le_bytes().to_vec();
        empty_zip.extend_from_slice(&[0; 18]);
        std::fs::write(share_roms.join("naomi/tallship.zip"), empty_zip).expect("the game");
        let naomi = lib
            .find(&GameRef {
                system: "naomi".to_owned(),
                path: "naomi/tallship.zip".to_owned(),
            })
            .expect("the Naomi game");
        assert_eq!(
            lib.start_check(naomi, &share_roms, &bios),
            Ok(CheckStart::Started)
        );
        assert_eq!(
            lib.start_check(naomi, &share_roms, &bios),
            Ok(CheckStart::Running)
        );
        assert_eq!(
            checked(&mut lib),
            (
                naomi,
                Ok(Verdict::MissingBoardBios {
                    bios: "zbios".to_owned()
                })
            )
        );
        assert!(
            matches!(lib.naomi(), ArcadeState::Ready(_)),
            "the index that the check read is kept"
        );
        assert!(matches!(lib.arcade(), ArcadeState::Unread));

        std::fs::write(roms.0.join("roms/naomi/zbios.zip"), b"zip").expect("the zip");
        assert_eq!(
            lib.start_check(naomi, &share_roms, &bios),
            Ok(CheckStart::Started)
        );
        let (_, verdict) = checked(&mut lib);
        assert!(matches!(verdict, Ok(Verdict::Pass { .. })), "{verdict:?}");

        let disc = lib
            .find(&GameRef {
                system: "dreamcast".to_owned(),
                path: "dreamcast/tallship.cdi".to_owned(),
            })
            .expect("the Dreamcast game");
        assert_eq!(
            lib.start_check(disc, &share_roms, &bios),
            Ok(CheckStart::NotArcade),
            "a disc of the same core gets no check of a BIOS zip"
        );
    }

    /// Every board that the Flycast index gives a Naomi or Atomiswave set,
    /// its BIOS set (`naomi` for a set with no BIOS), has the timing of the
    /// chip: the list is the BIOS sets of the core in the catalog, and the
    /// Dreamcast file names exactly these boards. No timing file names a
    /// folder of boards as a system: the board decides there.
    #[test]
    fn every_bios_set_of_flycast_is_a_board_of_the_dreamcast_timing() {
        let catalog = Catalog::builtin().expect("catalog");
        let timings = Timings::shared().expect("the timing data");
        for folder in ["naomi", "atomiswave"] {
            assert!(!catalog.bios_sets(folder).is_empty(), "{folder}");
            for &bios in catalog.bios_sets(folder) {
                assert_eq!(
                    timings
                        .for_game(folder, Some(bios), true)
                        .map(|f| f.id.as_str()),
                    Some("dreamcast"),
                    "{folder} {bios}"
                );
            }
        }
        let dreamcast = timings.for_system("dreamcast").expect("dreamcast");
        assert_eq!(dreamcast.boards, catalog.bios_sets("naomi"));
        for file in timings.files() {
            for system in &file.systems {
                assert!(
                    !runs_arcade_boards(&catalog, system),
                    "data/timing/{}.toml names the folder of boards {system} as a system",
                    file.id
                );
            }
        }
    }

    #[test]
    fn a_missing_arcade_index_lists_each_zip_by_its_name() {
        let roms = Roms::new(
            "no-arcade",
            &["roms/arcade/starpat.zip", "roms/arcade/neogeo.zip"],
        );
        let (mut lib, _) = Library::load(
            Catalog::builtin().expect("catalog"),
            &roms.0.join("library.cache"),
            &roms.0.join("missing"),
        );
        lib.start_scan(roms.0.join("roms"), ScanKind::Boot, SystemTime::now())
            .expect("the thread starts");
        wait(&mut lib).expect("the scan");
        match lib.arcade() {
            ArcadeState::Failed(why) => assert!(why.contains("fbneo.idx"), "{why}"),
            other => panic!("expected a failed read, got {other:?}"),
        }
        let arcade = lib.index().system("arcade").expect("arcade");
        let names: Vec<&str> = arcade.games().iter().map(Game::name).collect();
        assert_eq!(
            names,
            ["starpat"],
            "the BIOS table of the catalog still hides neogeo"
        );
        assert_eq!(arcade.games()[0].marks(), neptron_library::Marks::default());
    }

    #[test]
    fn a_missing_flycast_index_lists_each_naomi_zip_by_its_name() {
        let roms = Roms::new(
            "no-flycast",
            &[
                "roms/naomi/tallship.zip",
                "roms/naomi/naomi.zip",
                "roms/atomiswave/wavegame.zip",
                "roms/atomiswave/awbios.zip",
            ],
        );
        let (mut lib, _) = Library::load(
            Catalog::builtin().expect("catalog"),
            &roms.0.join("library.cache"),
            &roms.0.join("missing"),
        );
        lib.start_scan(roms.0.join("roms"), ScanKind::Boot, SystemTime::now())
            .expect("the thread starts");
        wait(&mut lib).expect("the scan");
        match lib.naomi() {
            ArcadeState::Failed(why) => assert!(why.contains("flycast.idx"), "{why}"),
            other => panic!("expected a failed read, got {other:?}"),
        }
        for (system, game) in [("naomi", "tallship"), ("atomiswave", "wavegame")] {
            let games = lib.index().system(system).expect(system).games();
            let names: Vec<&str> = games.iter().map(Game::name).collect();
            assert_eq!(
                names,
                [game],
                "the BIOS table of the catalog still hides the BIOS"
            );
            assert_eq!(
                games[0].marks(),
                neptron_library::Marks::default(),
                "{game}"
            );
        }
    }

    #[test]
    fn a_parent_lists_its_other_versions_and_each_can_start() {
        use neptron_library::Marks;
        let vertical = Marks {
            vertical: true,
            ..Marks::default()
        };
        let games = vec![
            Game::new("Star Patrol".to_owned(), "arcade/starpat.zip".to_owned())
                .with_details("World".to_owned())
                .with_marks(vertical),
            Game::new("Star Patrol".to_owned(), "arcade/starpatj.zip".to_owned())
                .with_parent(Some("starpat".to_owned()))
                .with_details("Japan".to_owned()),
            Game::new("Star Patrol".to_owned(), "arcade/starpatu.zip".to_owned())
                .with_parent(Some("starpat".to_owned())),
            Game::new("Alone".to_owned(), "arcade/alone.zip".to_owned()),
        ];
        let lib = Library::with_index(
            Catalog::builtin().expect("catalog"),
            Index::from_systems(vec![SystemGames::new("arcade".to_owned(), games)]),
        );
        let arcade = lib
            .catalog()
            .systems()
            .iter()
            .position(|s| s.folder == "arcade")
            .expect("arcade");
        let list = lib.window(GameSource::System(system_id(arcade)), 0, 10);
        assert_eq!(list.total, 2);
        let parent = &list.rows[1];
        assert_eq!((parent.title.as_str(), parent.versions), ("Star Patrol", 2));
        assert!(parent.marks.vertical);
        assert_eq!(list.rows[0].versions, 0);

        let versions = lib.window(GameSource::Versions(parent.id), 0, 10);
        let titles: Vec<&str> = versions.rows.iter().map(|r| r.title.as_str()).collect();
        assert_eq!(
            titles,
            ["Star Patrol (World)", "Star Patrol (Japan)", "Star Patrol"]
        );
        assert_eq!(versions.total, 3);
        assert_eq!(versions.rows[0].id, parent.id);
        let clone = versions.rows[1].id;
        let found = lib.game(clone).expect("a folded clone has an id");
        assert_eq!(found.game.path(), "arcade/starpatj.zip");
        let reference = lib.reference(clone).expect("a reference");
        assert_eq!(lib.find(&reference), Some(clone));

        let page = lib.window(GameSource::Versions(parent.id), 2, 10);
        assert_eq!((page.first, page.total, page.rows.len()), (2, 3, 1));
        assert!(
            lib.window(GameSource::Versions(clone), 0, 10)
                .rows
                .is_empty(),
            "a clone has no versions list"
        );
        assert!(
            lib.window(GameSource::Versions(GameId(1)), 0, 10)
                .rows
                .is_empty()
        );
    }

    #[test]
    fn a_game_reference_gives_the_title_of_the_list() {
        let games = vec![
            Game::new("Star Patrol".to_owned(), "arcade/starpat.zip".to_owned()),
            Game::new("Star Patrol".to_owned(), "arcade/starpatj.zip".to_owned())
                .with_parent(Some("starpat".to_owned())),
        ];
        let lib = Library::with_index(
            Catalog::builtin().expect("catalog"),
            Index::from_systems(vec![SystemGames::new("arcade".to_owned(), games)]),
        );
        let reference = |path: &str| GameRef {
            system: "arcade".to_owned(),
            path: path.to_owned(),
        };
        assert_eq!(lib.title(&reference("arcade/starpat.zip")), "Star Patrol");
        assert_eq!(
            lib.title(&reference("arcade/starpatj.zip")),
            "Star Patrol",
            "a folded clone too"
        );
        assert_eq!(
            lib.title(&reference("arcade/sub/unlisted.zip")),
            "unlisted",
            "a game the index does not list yet keeps its file name"
        );
    }

    #[test]
    fn a_failed_scan_keeps_the_index() {
        let roms = Roms::new("missing", &[]);
        let mut lib = library();
        lib.start_scan(roms.0.join("roms"), ScanKind::Rescan, SystemTime::now())
            .expect("the thread starts");
        let error = wait(&mut lib).expect_err("no ROM folder");
        assert!(error.contains("cannot read the ROM folder"), "{error}");
        assert_eq!(lib.index().total(), 2);
        assert!(!lib.scanning());
    }

    #[test]
    fn a_library_dropped_during_a_scan_stops_and_joins_it() {
        let roms = Roms::new("drop", &["nes/A.nes"]);
        let mut lib = library();
        lib.start_scan(roms.0.clone(), ScanKind::Boot, SystemTime::now())
            .expect("the thread starts");
        drop(lib);
    }

    #[test]
    fn a_cache_of_an_older_version_is_missing_with_no_notice() {
        let roms = Roms::new("old-cache", &[]);
        std::fs::create_dir_all(&roms.0).expect("folder");
        let path = roms.0.join("library.cache");
        let mut bytes = cache::encode(&library().index);
        bytes[8..12].copy_from_slice(&(cache::CACHE_VERSION - 1).to_le_bytes());
        std::fs::write(&path, &bytes).expect("old cache");
        let (lib, issue) =
            Library::load(Catalog::builtin().expect("catalog"), &path, Path::new(""));
        assert_eq!(issue, None);
        assert_eq!(lib.index().total(), 0);
        assert!(!path.exists(), "the old file is gone");

        bytes[8..12].copy_from_slice(&(cache::CACHE_VERSION + 1).to_le_bytes());
        std::fs::write(&path, &bytes).expect("newer cache");
        let (_, issue) = Library::load(Catalog::builtin().expect("catalog"), &path, Path::new(""));
        assert!(
            issue.is_some_and(|i| i.contains("version")),
            "a newer file warns"
        );
    }

    /// The work of the frame thread at the end of a scan of 10,000 games:
    /// the swap of the index and its ids, the drop of the old ones, and
    /// the shared index for the cache job. The comparison and the ids are
    /// made on the scan thread, outside the measure. The fastest of 5 runs
    /// must take at most `BUDGET`, a quarter of a frame at 60 Hz.
    #[test]
    fn ten_thousand_game_scan_end_fits_the_frame_budget() {
        const GAMES: usize = 10_000;
        const BUDGET: std::time::Duration = std::time::Duration::from_millis(4);
        let index = |extra: usize| {
            let games = (0..GAMES + extra)
                .map(|i| {
                    let name = format!("Game number {i:05} (USA)");
                    Game::new(name.clone(), format!("snes/{name}.sfc")).with_size(1 << 20)
                })
                .collect();
            Index::from_systems(vec![SystemGames::new("snes".to_owned(), games)])
        };
        let catalog = Catalog::builtin().expect("catalog");
        let mut fastest = std::time::Duration::MAX;
        for _ in 0..5 {
            let mut lib = Library::with_index(catalog.clone(), index(0));
            let next = index(1);
            let prepared = Prepared {
                changes: changes(&lib.index, &next),
                ids: GameIds::of(&catalog, &next),
                index: Arc::new(next),
                arcade: ArcadeState::Unread,
                naomi: ArcadeState::Unread,
                bios: None,
            };
            let t = std::time::Instant::now();
            let scanned = lib.replace(prepared, ScanKind::Rescan);
            let job = lib.shared_index();
            let elapsed = t.elapsed();
            drop(job);
            assert_eq!(scanned.changes.added, 1);
            fastest = fastest.min(elapsed);
        }
        eprintln!("end of a 10,000-game scan on the frame thread: fastest {fastest:?}");
        assert!(fastest <= BUDGET, "{fastest:?}");
    }
}
