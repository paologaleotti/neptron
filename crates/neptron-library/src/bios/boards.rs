//! The BIOS sets of arcade boards whose core looks for the BIOS archive in
//! its system folder and in the folder of each game: Naomi and Atomiswave
//! with Flycast (`docs/spec/naomi-bios.md`).
//!
//! [`needed_set`], [`archive_name`], [`archive_places`], [`board_needs`]
//! and [`board_verdict`] are pure. [`locate`] and [`stat_file`] read file
//! metadata only: they never open an archive and never write.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::arcade::{ArcadeIndex, SetRecord, Verdict, ZipEntry};
use crate::catalog::{Catalog, SystemDef};
use crate::index::Index;

/// The BIOS sets whose archive has another name than the set, as pairs of
/// set and archive name. Flycast opens the `filename` of the `BIOS_t`
/// entry, which the index does not record (`naomi_roms.cpp` at the pin).
pub const BIOS_ARCHIVES: [(&str, &str); 3] = [
    ("naomidev", "naomi"),
    ("naomi-jp-d", "naomi"),
    ("naomi-ko-h", "naomi"),
];

/// The folder of the system folder of the core where Flycast looks for a
/// BIOS archive before the folder of the game.
pub const CORE_DC_FOLDER: &str = "dc";

/// One folder with games that need one BIOS set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetFolder {
    /// The folder, relative to `share/roms`, with `/` between the parts.
    pub folder: String,
    /// The games in the folder that need the set.
    pub games: usize,
    /// True when [`locate`] found the archive in one of its places
    /// ([`archive_places`]) for this folder.
    pub found: bool,
}

/// One BIOS set that games of one system need.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardBios {
    /// The system id.
    pub system: String,
    /// The display name of the system.
    pub name: String,
    /// The name of the BIOS archive, in lower case, as the core opens it
    /// ([`archive_name`]).
    pub set: String,
    /// Each folder with a game that needs the set, in path order.
    pub folders: Vec<SetFolder>,
}

/// The BIOS sets that [`locate`] looked for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BoardSurvey {
    /// The sets, in the order of [`board_needs`].
    pub boards: Vec<BoardBios>,
    /// Paths that could not be read, as text, for the log.
    pub unreadable: Vec<String>,
}

/// The result of one `stat` of a place of a BIOS archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stat {
    /// A file is there, also through a link.
    Found,
    /// Nothing is there, or something that is not a file.
    Absent,
    /// The metadata cannot be read for another reason than a missing file.
    Failed {
        /// The path, for the log and the message.
        path: PathBuf,
        /// The error of the file system.
        reason: String,
    },
}

/// What the check before launch found for one archive of a game or of its
/// parent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameArchive {
    /// No file is there.
    Absent,
    /// A file is there that the check cannot read: a 7z archive, a damaged
    /// zip, or an error of the file system.
    Unreadable,
    /// The entries of the central directory of a zip.
    Entries(Vec<ZipEntry>),
}

/// The verdict of the check before launch of a game that needs the BIOS
/// set `bios` (`docs/spec/naomi-bios.md`, section 4), from what the I/O
/// found: `places`, the [`stat_file`] of each of [`archive_places`], and
/// `archives`, the game archive and the parent archives. It never stops a
/// game that the core can start: a game passes when a place holds the
/// archive, when an archive holds one ROM of the set (the core needs one
/// of the region, found by CRC or by name), when the index has no ROM of
/// the set, or when an archive cannot be read. Otherwise an error of a
/// place gives message 6, and else the archive is missing (message 9).
pub fn board_verdict(bios: &SetRecord, places: &[Stat], archives: &[GameArchive]) -> Verdict {
    let pass = Verdict::Pass {
        bios_differences: Vec::new(),
    };
    if places.contains(&Stat::Found) || bios.roms.is_empty() {
        return pass;
    }
    let unproven = archives.iter().any(|archive| match archive {
        GameArchive::Absent => false,
        GameArchive::Unreadable => true,
        GameArchive::Entries(entries) => holds_bios_rom(entries, bios),
    });
    if unproven {
        return pass;
    }
    let failed = places.iter().find_map(|place| match place {
        Stat::Failed { path, reason } => Some((path, reason)),
        Stat::Found | Stat::Absent => None,
    });
    if let Some((path, reason)) = failed {
        let file = path.file_name().map_or_else(
            || path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        return Verdict::Unreadable {
            file,
            reason: reason.clone(),
        };
    }
    Verdict::MissingBoardBios {
        bios: archive_name(&bios.name).to_owned(),
    }
}

/// The BIOS set that the game `stem` needs, from the arcade index of its
/// core: the board of the set when the board is a BIOS set of the index
/// (Flycast gives each set the BIOS of its table entry, or `naomi`), else
/// the first BIOS set along `romof`. `None` for a set that the index lacks,
/// for a BIOS set, and for a set that needs no BIOS. The match ignores
/// ASCII case.
pub fn needed_set<'a>(arcade: &'a ArcadeIndex, stem: &str) -> Option<&'a SetRecord> {
    let set = arcade.find(stem)?;
    if set.flags.bios {
        return None;
    }
    arcade
        .find(&set.board)
        .filter(|board| board.flags.bios)
        .or_else(|| arcade.bios_of(set))
}

/// The name of the archive that the core opens for the BIOS set `set`:
/// the name of [`BIOS_ARCHIVES`] when it has one, else the set name.
pub fn archive_name(set: &str) -> &str {
    BIOS_ARCHIVES
        .iter()
        .find(|(name, _)| *name == set)
        .map_or(set, |&(_, archive)| archive)
}

/// The places of the BIOS archive `archive`, in the order of the core:
/// `<system_dc>/<archive>.zip`, `<game_folder>/<archive>.zip`, then the
/// same two with `.7z`. `system_dc` is the `dc` folder of the system
/// folder that NEPTRON gives the core.
pub fn archive_places(system_dc: &Path, game_folder: &Path, archive: &str) -> [PathBuf; 4] {
    let zip = format!("{archive}.zip");
    let seven = format!("{archive}.7z");
    [
        system_dc.join(&zip),
        game_folder.join(&zip),
        system_dc.join(&seven),
        game_folder.join(&seven),
    ]
}

/// True when `index` has a game of a system of arcade sets of the core
/// `core`: only then does a survey need the index of that core.
pub fn has_board_games(catalog: &Catalog, index: &Index, core: &str) -> bool {
    board_systems(catalog, core).any(|system| {
        index
            .system(&system.folder)
            .is_some_and(|games| games.all().next().is_some())
    })
}

/// The BIOS sets that the games of `index` need, for each system of arcade
/// sets whose core owns `arcade`. Systems keep the catalog order; the sets
/// of a system are in name order, and the folders of a set in path order.
/// No folder is marked found here: [`locate`] looks.
pub fn board_needs(catalog: &Catalog, index: &Index, arcade: &ArcadeIndex) -> Vec<BoardBios> {
    let mut boards = Vec::new();
    for system in board_systems(catalog, &arcade.source.core) {
        let Some(games) = index.system(&system.folder) else {
            continue;
        };
        let mut counts: BTreeMap<(&str, &str), usize> = BTreeMap::new();
        for game in games.all() {
            if let Some(bios) = needed_set(arcade, game.stem()) {
                let key = (archive_name(&bios.name), folder_of(game.path()));
                *counts.entry(key).or_default() += 1;
            }
        }
        let mut current: Option<BoardBios> = None;
        for ((set, folder), count) in counts {
            if current.as_ref().is_some_and(|board| board.set != set) {
                boards.extend(current.take());
            }
            current
                .get_or_insert_with(|| BoardBios {
                    system: system.folder.clone(),
                    name: system.name.clone(),
                    set: set.to_owned(),
                    folders: Vec::new(),
                })
                .folders
                .push(SetFolder {
                    folder: folder.to_owned(),
                    games: count,
                    found: false,
                });
        }
        boards.extend(current);
    }
    boards
}

/// Looks for the archive of each set of `boards` in the places of each of
/// its folders under `roms_root` (`share/roms`), with the system folders of
/// the core under `core_systems` (`state/system`). A folder is found when
/// one place holds a file. It stops early, with the rest not found, when
/// `cancel` is set.
pub fn locate(
    roms_root: &Path,
    core_systems: &Path,
    mut boards: Vec<BoardBios>,
    cancel: &AtomicBool,
) -> BoardSurvey {
    let mut unreadable = Vec::new();
    'boards: for board in &mut boards {
        let system_dc = core_systems.join(&board.system).join(CORE_DC_FOLDER);
        for place in &mut board.folders {
            if cancel.load(Ordering::Relaxed) {
                break 'boards;
            }
            let folder = roms_root.join(&place.folder);
            for path in archive_places(&system_dc, &folder, &board.set) {
                match stat_file(&path) {
                    Stat::Found => {
                        place.found = true;
                        break;
                    }
                    Stat::Absent => {}
                    Stat::Failed { path, reason } => {
                        unreadable.push(format!("{}: {reason}", path.display()));
                    }
                }
            }
        }
    }
    BoardSurvey { boards, unreadable }
}

/// Whether `path` is a file, as the core opens it: by that exact name,
/// through a link. A missing path, or one that is not a file, is
/// [`Stat::Absent`].
pub fn stat_file(path: &Path) -> Stat {
    match fs::metadata(path) {
        Ok(meta) if meta.is_file() => Stat::Found,
        Ok(_) => Stat::Absent,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Stat::Absent,
        Err(e) => Stat::Failed {
            path: path.to_path_buf(),
            reason: e.to_string(),
        },
    }
}

impl BoardBios {
    /// The file name for the player: the archive name and `.zip`.
    pub fn file(&self) -> String {
        format!("{}.zip", self.set)
    }

    /// The games that need the set, in every folder.
    pub fn games(&self) -> usize {
        self.folders.iter().map(|f| f.games).sum()
    }

    /// True when the archive is found for every folder.
    pub fn is_found(&self) -> bool {
        self.folders.iter().all(|f| f.found)
    }

    /// The first folder, in path order, for which the archive is not found.
    pub fn first_missing(&self) -> Option<&str> {
        self.folders
            .iter()
            .find(|f| !f.found)
            .map(|f| f.folder.as_str())
    }
}

/// True when an entry of `entries` is a ROM of `bios`: the same CRC-32, or
/// the same file name, as the core looks for it. The name match ignores
/// ASCII case and a folder in the zip, so it is never stricter than the
/// core.
fn holds_bios_rom(entries: &[ZipEntry], bios: &SetRecord) -> bool {
    entries.iter().any(|entry| {
        let name = entry.name.rsplit('/').next().unwrap_or(&entry.name);
        bios.roms
            .iter()
            .any(|rom| rom.crc == Some(entry.crc) || rom.name.eq_ignore_ascii_case(name))
    })
}

/// The systems of arcade sets whose core is `core`, in the catalog order.
fn board_systems<'a>(catalog: &'a Catalog, core: &'a str) -> impl Iterator<Item = &'a SystemDef> {
    catalog.systems().iter().filter(move |system| {
        system.arcade_sets
            && catalog
                .core_for(&system.folder)
                .is_some_and(|owner| owner.id == core)
    })
}

/// The folder part of a path relative to `share/roms`.
fn folder_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

#[cfg(test)]
mod tests;
