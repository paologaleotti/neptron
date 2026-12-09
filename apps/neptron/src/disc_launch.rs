//! What the game run checks and prepares before it opens the core of a
//! disc game or of a system with BIOS files (`docs/spec/disc-games.md`,
//! sections 5 and 6): the disc files, the BIOS files, and the system folder
//! of the core. The texts of the notices are here.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use neptron_library::bios::{self, BiosEntry, BiosProblem, BiosStatus, BiosSurvey};
use neptron_library::disc::{self, DiscProblem, Region};
use neptron_library::{CoreDef, SystemDef};

/// What the launch of a disc game or a game with BIOS files needs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiscLaunch {
    /// The discs that the launch adds after the load.
    pub more_discs: Vec<PathBuf>,
    /// The number of each disc for the Disc page, the first disc first.
    /// Empty for a game that is not a disc game.
    pub numbers: Vec<u8>,
    /// The system folder of the core: `share/bios`, or the folder that
    /// holds NEPTRON's copies of the BIOS files.
    pub system_dir: PathBuf,
    /// The BIOS files that the launch found, for the BIOS files page.
    /// `None` when the system has none.
    pub survey: Option<BiosSurvey>,
}

/// Where the core of a system finds its BIOS files and keeps its own
/// files, from its core file.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CoreLayout<'a> {
    /// The names that the core opens for each region
    /// (`CoreDef::bios_names`).
    pub bios_names: &'a [(Region, String)],
    /// The folder below the system folder where the core opens its BIOS
    /// files (`CoreDef::bios_subfolder`).
    pub bios_subfolder: Option<&'a str>,
    /// Every system of the core gets its own system folder under the state
    /// area (`CoreDef::own_system_folder`).
    pub own_system_folder: bool,
}

impl<'a> CoreLayout<'a> {
    /// The layout of `core`.
    pub fn of(core: &'a CoreDef) -> Self {
        Self {
            bios_names: &core.bios_names,
            bios_subfolder: core.bios_subfolder.as_deref(),
            own_system_folder: core.own_system_folder,
        }
    }
}

/// Why the game does not start: the notice, and the log lines.
pub type Stop = (String, Vec<String>);

/// The notice when the BIOS copies for the core cannot be written.
pub fn prepare_notice(game: &str) -> String {
    format!("{game} did not start: the BIOS files could not be prepared.")
}

/// The notice of a missing or wrong BIOS file.
pub fn bios_notice(game: &str, system: &str, problem: &BiosProblem) -> String {
    match problem {
        BiosProblem::Missing { file } => format!(
            "{game} did not start: the {system} BIOS is missing. Put {file} in the bios folder."
        ),
        BiosProblem::Wrong { file } => format!(
            "{game} did not start: {file} is not a good {system} BIOS. Put a good copy of {file} in the bios folder."
        ),
    }
}

/// The notice of a missing disc file.
pub fn disc_notice(game: &str, problem: &DiscProblem) -> String {
    match problem {
        DiscProblem::Missing { file, list } => {
            format!("{game} did not start: the disc file {file} is missing. Put it beside {list}.")
        }
        DiscProblem::NoDisc { list } => {
            format!("{game} did not start: {list} names no disc file.")
        }
    }
}

/// The notice when the system folder of the core cannot be made.
pub fn folder_notice(game: &str) -> String {
    format!("{game} did not start: the folder of the core could not be made.")
}

/// Checks and prepares the launch of `content`, a game of `system`, named
/// `game` in the list. `bios_root` is `share/bios`, `core_system` the
/// system folder of the core under the state area, `layout` where the core
/// finds its BIOS files. The copies go in `core_system`, or in its
/// `bios_subfolder`. A system with no BIOS files gets `bios_root`, unless
/// its core has a folder of its own: then `core_system`, made here, so that
/// the core never writes into `share/bios`.
///
/// # Errors
///
/// The notice and the log lines when a disc file or a BIOS file is
/// missing, or the copies cannot be written.
pub fn prepare(
    system: &SystemDef,
    content: &Path,
    game: &str,
    (bios_root, core_system): (&Path, &Path),
    layout: &CoreLayout<'_>,
) -> Result<DiscLaunch, Stop> {
    let mut launch = DiscLaunch {
        system_dir: bios_root.to_path_buf(),
        ..DiscLaunch::default()
    };
    let bios_names = layout.bios_names;
    let format = content
        .extension()
        .and_then(|e| e.to_str())
        .and_then(|e| system.disc_format(e));
    if let Some(format) = format {
        let plan =
            disc::plan_discs(content, format).map_err(|p| (disc_notice(game, &p), Vec::new()))?;
        launch.more_discs = plan.more;
        launch.numbers = plan.numbers;
    }
    if system.bios.is_empty() {
        if layout.own_system_folder {
            fs::create_dir_all(core_system).map_err(|e| {
                let line = format!("cannot make {}: {e}", core_system.display());
                (folder_notice(game), vec![line])
            })?;
            launch.system_dir = core_system.to_path_buf();
        }
        return Ok(launch);
    }
    let survey = bios::survey_systems(bios_root, &[system], &AtomicBool::new(false));
    let entries = survey.entries(&system.folder);
    let log: Vec<String> = entries.iter().map(entry_line).collect();
    let region = disc::region_of(game);
    if let Err(problem) = bios::check(entries, region) {
        return Err((bios_notice(game, &system.name, &problem), log));
    }
    let copies = plan_copies(entries, bios_names, region);
    let copy_folder = layout
        .bios_subfolder
        .map_or_else(|| core_system.to_path_buf(), |sub| core_system.join(sub));
    if let Err(e) = fill_system_folder(&copy_folder, entries, bios_names, &copies) {
        let mut log = log;
        log.push(format!(
            "cannot write the BIOS copies in {}: {e}",
            copy_folder.display()
        ));
        return Err((prepare_notice(game), log));
    }
    launch.system_dir = core_system.to_path_buf();
    launch.survey = Some(survey);
    Ok(launch)
}

/// The copies of the system folder: each target name with the BIOS entry
/// it gets (`docs/spec/disc-games.md`, section 6.5).
///
/// A core with no `bios_names` finds a BIOS by its content and picks the
/// region itself: it gets every found file with no region, and for each
/// region the first found entry of that region in file order.
///
/// A core with `bios_names` opens one name for each region of a disc,
/// whatever the content, so it gets under each name the first found entry
/// of that region; with none, the first found entry of the region of the
/// game; with none, the first found entry of any region (OP-119, point
/// 11).
pub fn plan_copies<'a>(
    entries: &'a [BiosEntry],
    bios_names: &[(Region, String)],
    game_region: Option<Region>,
) -> Vec<(String, &'a BiosEntry)> {
    let first_of = |region: Option<Region>| {
        entries
            .iter()
            .find(|e| e.is_found() && e.file.region.is_some() && e.file.region == region)
    };
    let mut copies: Vec<(String, &BiosEntry)> = entries
        .iter()
        .filter(|e| e.is_found() && e.file.region.is_none())
        .map(|e| (e.file.file.clone(), e))
        .collect();
    if bios_names.is_empty() {
        let mut regions: Vec<Region> = Vec::new();
        for entry in entries.iter().filter(|e| e.is_found()) {
            if let Some(region) = entry.file.region
                && !regions.contains(&region)
            {
                regions.push(region);
                copies.push((entry.file.file.clone(), entry));
            }
        }
        return copies;
    }
    let any = entries
        .iter()
        .find(|e| e.is_found() && e.file.region.is_some());
    for (region, name) in bios_names {
        let source = first_of(Some(*region))
            .or_else(|| game_region.and_then(|r| first_of(Some(r))))
            .or(any);
        if let Some(entry) = source {
            copies.push((name.clone(), entry));
        }
    }
    copies
}

/// Puts each copy of `copies` in `folder` under its name (temp file,
/// fsync, rename), unless the copy there is equal (size and CRC-32), and
/// removes a file that carries the name of a BIOS entry or of
/// `bios_names` and is not a copy now: an old copy of NEPTRON. A file of
/// any other name stays: a core can keep its own files there. A copy, so
/// a core that writes into its system folder never changes a user's file.
pub fn fill_system_folder(
    folder: &Path,
    entries: &[BiosEntry],
    bios_names: &[(Region, String)],
    copies: &[(String, &BiosEntry)],
) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let names = entries
        .iter()
        .map(|e| e.file.file.as_str())
        .chain(bios_names.iter().map(|(_, n)| n.as_str()));
    for name in names {
        if copies.iter().any(|(target, _)| target == name) {
            continue;
        }
        let target = folder.join(name);
        match fs::symlink_metadata(&target) {
            Ok(meta) if !meta.is_dir() => fs::remove_file(&target)?,
            _ => {}
        }
    }
    for (name, entry) in copies {
        let BiosStatus::Found(source) = &entry.status else {
            continue;
        };
        let target = folder.join(name);
        let bytes = fs::read(source)?;
        let sum = bios::crc32(&bytes);
        if bytes.len() as u64 != entry.file.size || !entry.file.crc32.contains(&sum) {
            return Err(io::Error::other(format!(
                "{} changed after the check",
                source.display()
            )));
        }
        if same_copy(&target, entry.file.size, sum) {
            continue;
        }
        crate::atomic::write(&target, &bytes)?;
    }
    Ok(())
}

/// True when `path` is a regular file of `size` bytes with the CRC-32
/// `sum`. A file of another size is not read.
fn same_copy(path: &Path, size: u64, sum: u32) -> bool {
    let regular = fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.len() == size);
    regular && fs::read(path).is_ok_and(|bytes| bios::crc32(&bytes) == sum)
}

/// The log line of one BIOS file: its status and its path.
fn entry_line(entry: &BiosEntry) -> String {
    let file = &entry.file.file;
    match &entry.status {
        BiosStatus::Found(path) => format!("BIOS {file}: found at {}", path.display()),
        BiosStatus::Wrong(path) => format!("BIOS {file}: wrong file at {}", path.display()),
        BiosStatus::Missing => format!("BIOS {file}: missing"),
    }
}

#[cfg(test)]
mod tests;
