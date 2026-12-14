//! `cargo xtask core-trace --sets DIR`: the cases of the owner's sets. A
//! core declares some options only for some games, for example the BIOS
//! of a Neo Geo set, and no free test ROM is such a game.
//!
//! The command copies the files of each case from the sets folder into a
//! temporary folder outside the repository, runs the case in the guest
//! with that folder as the share, and removes the folder. It keeps only
//! the `option` lines of the keys of the case: facts of the core, with no
//! log line, no checksum and no file name of the set. It compares them
//! with the committed file in `tests/traces`; `--bless` writes it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use super::super::game_mode::{find_file, is_inside, process_alive, remove_left_folders};
use super::super::host::Cache;
use super::super::qemu::{Job, QemuArgs};
use super::super::trace::{self, Case, Load, Output};
use super::super::{OsError, image_cores};
use super::{TraceArgs, build_program};
use crate::repo::Repo;

/// One case of the owner's sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwnerCase {
    /// The trace case: its ROM is the path of the game in the share.
    pub case: Case,
    /// The other files that the game needs, beside it in its folder.
    pub others: &'static [&'static str],
    /// The keys whose `option` lines the file keeps.
    pub keys: &'static [&'static str],
    /// The file in `tests/traces` that holds those lines.
    pub file: &'static str,
}

/// The cases of the owner's sets.
pub const OWNER_CASES: [OwnerCase; 1] = [OwnerCase {
    case: Case {
        name: "fbneo-neogeo",
        library: "fbneo_libretro.so",
        rom: "neogeo/mslugx.zip",
        extensions: "zip",
        zip: false,
        presses: &[],
        load: Load::Runs,
        scaled: None,
        held: &[],
        per_arch: false,
    },
    others: &["neogeo.zip"],
    keys: &["fbneo-neogeo-mode"],
    file: "fbneo-neogeo.options",
}];

/// The text of the options file from the trace `lines` of one case: each
/// `option` line of one of `keys`, once, in the order of the trace, each
/// ended by a newline. Empty when the core declared none of the keys.
pub fn options_text(lines: &[String], keys: &[&str]) -> String {
    let mut kept: Vec<&str> = Vec::new();
    for line in lines {
        let Some(rest) = line.strip_prefix("option ") else {
            continue;
        };
        let named = rest
            .split_once(" = ")
            .is_some_and(|(key, _)| keys.contains(&key));
        if named && !kept.contains(&line.as_str()) {
            kept.push(line);
        }
    }
    kept.iter().map(|l| format!("{l}\n")).collect()
}

/// The start of the name of a stage folder: the process id follows.
const STAGE_PREFIX: &str = "neptron-core-options-";

/// A folder outside the repository that holds the share of the run, and
/// that goes when it drops: the copies of the owner's sets never stay.
struct Stage {
    dir: PathBuf,
}

impl Stage {
    fn make(parent: &Path, repo: &Path) -> Result<Self, OsError> {
        if is_inside(parent, repo) {
            return Err(OsError::Usage(format!(
                "the temporary folder {} is inside the repository {}; \
                 set TMPDIR to a folder outside it",
                parent.display(),
                repo.display()
            )));
        }
        let dir = parent.join(format!("{STAGE_PREFIX}{}", std::process::id()));
        remove(&dir)?;
        std::fs::create_dir_all(&dir).map_err(io(&dir))?;
        Ok(Self { dir })
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        if let Err(e) = remove(&self.dir) {
            eprintln!(
                "xtask: core-trace: remove {} by hand: {e}",
                self.dir.display()
            );
        }
    }
}

/// Runs [`OWNER_CASES`] with the sets of `sets`.
pub fn run(args: &TraceArgs, repo: &Repo, cache: &Cache, sets: &Path) -> Result<ExitCode, OsError> {
    check_sets(sets, &repo.root)?;
    let libraries = image_cores::read(&repo.root, args.arch)?;
    // A run that was killed did not drop its stage.
    remove_left_folders(&std::env::temp_dir(), STAGE_PREFIX, process_alive);
    let stage = Stage::make(&std::env::temp_dir(), &repo.root)?;
    let mut failures = 0;
    let mut cases = Vec::new();
    for owner in OWNER_CASES {
        if !libraries.contains(owner.case.library) {
            eprintln!(
                "xtask: FAIL {}: {} has no core package in the image",
                owner.case.name, owner.case.library
            );
            failures += 1;
            continue;
        }
        match stage_files(&owner, sets, stage.dir.as_path())? {
            Ok(()) => cases.push(owner),
            Err(missing) => {
                eprintln!(
                    "xtask: FAIL {}: missing {} in {}",
                    owner.case.name,
                    missing.join(", "),
                    sets.display()
                );
                failures += 1;
            }
        }
    }
    if !cases.is_empty() {
        let output = run_guest(args, repo, cache, &stage, &cases)?;
        let traces = repo.root.join("tests").join("traces");
        for owner in &cases {
            failures += usize::from(!check(owner, &output, &traces, args.bless)?);
        }
    }
    eprintln!(
        "xtask: core-trace of the owner's sets on {}: {} cases, {} ran, {} failures{}",
        args.arch.name(),
        OWNER_CASES.len(),
        cases.len(),
        failures,
        if args.bless { " (files written)" } else { "" }
    );
    Ok(super::super::exit_code(failures == 0))
}

/// Refuses a sets folder that does not exist or that is inside the
/// repository `repo`: the owner's sets never go into it.
fn check_sets(sets: &Path, repo: &Path) -> Result<(), OsError> {
    if !sets.is_dir() {
        return Err(OsError::Usage(format!(
            "the sets folder {} does not exist",
            sets.display()
        )));
    }
    if is_inside(sets, repo) {
        return Err(OsError::Usage(format!(
            "the sets folder {} is inside the repository; keep the game sets outside it",
            sets.display()
        )));
    }
    Ok(())
}

/// Copies the game and the other files of `owner` from `sets` into
/// `roms/<system>/` of `share`. The names of the files that `sets` lacks,
/// when one is missing.
fn stage_files(
    owner: &OwnerCase,
    sets: &Path,
    share: &Path,
) -> Result<Result<(), Vec<&'static str>>, OsError> {
    let (system, _) = owner
        .case
        .rom
        .split_once('/')
        .unwrap_or(("", owner.case.rom));
    let folder = share.join("roms").join(system);
    std::fs::create_dir_all(&folder).map_err(io(&folder))?;
    let mut missing = Vec::new();
    for name in std::iter::once(owner.case.rom_file()).chain(owner.others.iter().copied()) {
        match find_file(sets, name)? {
            Some(from) => {
                let to = folder.join(name);
                std::fs::copy(&from, &to).map_err(io(&to))?;
            }
            None => missing.push(name),
        }
    }
    Ok(if missing.is_empty() {
        Ok(())
    } else {
        Err(missing)
    })
}

/// Builds the trace program into the share, runs the cases in the guest,
/// and takes the output apart.
fn run_guest(
    args: &TraceArgs,
    repo: &Repo,
    cache: &Cache,
    stage: &Stage,
    cases: &[OwnerCase],
) -> Result<Output, OsError> {
    build_program(&repo.root, cache, args.arch, &stage.dir, false)?;
    let list: Vec<Case> = cases.iter().map(|o| o.case).collect();
    let script = stage.dir.join("run.sh");
    super::super::write_file(&script, &trace::guest_script(&list, &[], &BTreeMap::new()))?;
    let qemu = QemuArgs {
        arch: args.arch,
        images: None,
        timeout: args.timeout,
        share: Some(stage.dir.clone()),
        disk: None,
        ssh_port: None,
        nic: false,
        beside_launcher: false,
        job: Job::Script(script),
    };
    let mut console = Vec::new();
    let code = super::super::boot(&qemu, &mut console)?;
    if code != Some(0) {
        eprintln!("xtask: the guest script exited with {code:?}");
    }
    let lines: Vec<String> = String::from_utf8_lossy(&console)
        .lines()
        .map(str::to_owned)
        .collect();
    Ok(Output::parse(&lines))
}

/// Compares the options of `owner` in `output` with its committed file,
/// or writes the file with `bless`. False on a difference, and when the
/// core declared none of the keys.
fn check(owner: &OwnerCase, output: &Output, traces: &Path, bless: bool) -> Result<bool, OsError> {
    let lines = output
        .traces
        .get(owner.case.name)
        .map_or(&[][..], Vec::as_slice);
    let text = options_text(lines, owner.keys);
    if text.is_empty() {
        eprintln!(
            "xtask: FAIL {}: the core declared none of {}",
            owner.case.name,
            owner.keys.join(", ")
        );
        return Ok(false);
    }
    let path = traces.join(owner.file);
    if bless {
        super::super::write_file(&path, &text)?;
        eprintln!("xtask: wrote {}", path.display());
        return Ok(true);
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_default();
    if expected == text {
        return Ok(true);
    }
    eprintln!(
        "xtask: FAIL {}: the options differ from {}\nxtask: committed:\n{expected}xtask: this run:\n{text}",
        owner.case.name,
        path.display()
    );
    Ok(false)
}

fn remove(dir: &Path) -> Result<(), OsError> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(OsError::Io {
            path: dir.to_path_buf(),
            source: e,
        }),
        _ => Ok(()),
    }
}

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> OsError + '_ {
    move |source| OsError::Io {
        path: path.to_path_buf(),
        source,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo_dir() -> &'static Path {
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/.."))
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "xtask-core-trace-owner-{}-{name}",
            std::process::id()
        ));
        // A folder left by an earlier run that stopped; it may not exist.
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The file keeps the `option` lines of the keys alone, once each:
    /// no log line, no other option and no frame of the game.
    #[test]
    fn the_file_keeps_the_option_lines_of_the_keys_alone() {
        let lines: Vec<String> = [
            "format 2",
            "content mslugx.zip",
            "log load Info Using ROM with known crc",
            "option fbneo-samplerate = \"48000\" [44100|48000] Samplerate",
            "option fbneo-neogeo-mode = \"DIPSWITCH\" [DIPSWITCH|UNIBIOS] Neo-Geo mode",
            "option fbneo-neogeo-mode-extra = \"a\" [a|b] Other",
            "option fbneo-neogeo-mode = \"DIPSWITCH\" [DIPSWITCH|UNIBIOS] Neo-Geo mode",
            "options_after_load fbneo-neogeo-mode=DIPSWITCH",
            "hash 30 0123abcd",
        ]
        .map(str::to_owned)
        .to_vec();
        assert_eq!(
            options_text(&lines, &["fbneo-neogeo-mode"]),
            "option fbneo-neogeo-mode = \"DIPSWITCH\" [DIPSWITCH|UNIBIOS] Neo-Geo mode\n"
        );
        assert_eq!(options_text(&lines, &["fbneo-diagnostic-input"]), "");
    }

    #[test]
    fn every_owner_case_matches_its_core_and_system_and_has_its_file() {
        for owner in OWNER_CASES {
            let case = owner.case;
            let core = std::fs::read_to_string(
                repo_dir()
                    .join("data/cores")
                    .join(format!("{}.toml", case.core_file())),
            )
            .unwrap();
            assert!(core.contains(&format!("library = \"{}\"", case.library)));
            for key in owner.keys {
                assert!(core.contains(&format!("key = \"{key}\"")), "{key}");
            }
            let (system, _) = case.rom.split_once('/').unwrap();
            let text =
                std::fs::read_to_string(repo_dir().join(format!("data/systems/{system}.toml")))
                    .unwrap();
            assert!(text.contains(&format!("extensions = [\"{}\"]", case.extensions)));
            let file =
                std::fs::read_to_string(repo_dir().join("tests/traces").join(owner.file)).unwrap();
            assert!(!file.is_empty(), "{}", owner.file);
            for line in file.lines() {
                let key = line
                    .strip_prefix("option ")
                    .and_then(|rest| rest.split_once(" = "))
                    .map(|(key, _)| key);
                assert!(key.is_some_and(|k| owner.keys.contains(&k)), "{line}");
            }
        }
    }

    #[test]
    fn the_files_go_beside_the_game_and_a_missing_one_is_named() {
        let dir = temp("stage");
        let sets = dir.join("sets");
        std::fs::create_dir_all(sets.join("neo")).unwrap();
        std::fs::write(sets.join("mslugx.zip"), b"game").unwrap();
        let share = dir.join("share");
        let owner = OWNER_CASES[0];
        assert_eq!(
            stage_files(&owner, &sets, &share).unwrap(),
            Err(vec!["neogeo.zip"])
        );
        std::fs::write(sets.join("neo").join("neogeo.zip"), b"bios").unwrap();
        assert_eq!(stage_files(&owner, &sets, &share).unwrap(), Ok(()));
        let folder = share.join("roms").join("neogeo");
        assert_eq!(std::fs::read(folder.join("mslugx.zip")).unwrap(), b"game");
        assert_eq!(std::fs::read(folder.join("neogeo.zip")).unwrap(), b"bios");
        assert!(sets.join("mslugx.zip").is_file(), "the set file stays");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_sets_folder_inside_the_repository_or_missing_is_refused() {
        let dir = temp("sets");
        let inside = dir.join("repo").join("sets");
        let outside = dir.join("sets");
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        let repo = dir.join("repo");
        let err = check_sets(&inside, &repo).unwrap_err().to_string();
        assert!(err.contains("inside the repository"), "{err}");
        assert!(check_sets(&dir.join("none"), &repo).is_err());
        assert!(check_sets(&outside, &repo).is_ok());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_stage_of_a_killed_run_is_removed_and_a_live_one_stays() {
        let dir = temp("left");
        let dead = dir.join(format!("{STAGE_PREFIX}1"));
        let live = dir.join(format!("{STAGE_PREFIX}2"));
        for d in [&dead, &live] {
            std::fs::create_dir_all(d.join("roms")).unwrap();
        }
        remove_left_folders(&dir, STAGE_PREFIX, |pid| pid == 2);
        assert!(!dead.exists());
        assert!(live.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_stage_inside_the_repository_is_refused_and_one_outside_goes_on_drop() {
        let dir = temp("inside");
        let parent = dir.join("target");
        std::fs::create_dir_all(&parent).unwrap();
        assert!(Stage::make(&parent, &dir).is_err());
        let outside = temp("outside");
        let stage = Stage::make(&outside, &dir).unwrap();
        let path = stage.dir.clone();
        assert!(path.is_dir());
        drop(stage);
        assert!(!path.exists());
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::remove_dir_all(&outside).unwrap();
    }
}
