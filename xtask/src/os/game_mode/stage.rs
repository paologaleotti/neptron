//! The stage folder of one case: copies of its set files, outside the
//! repository, removed when the stage drops.

use std::path::{Path, PathBuf};

use super::super::OsError;
use super::cases::{GameCase, Need, Place};

/// The name of the relaunch file in the stage, which the guest copies to
/// `/run/neptron/next.toml`.
pub const RELAUNCH_FILE: &str = "next.toml";
/// The start of the name of each stage folder in the temporary folder.
pub const STAGE_PREFIX: &str = "neptron-game-mode-";

/// A stage folder. Dropping it removes the folder and every copy in it.
#[derive(Debug)]
pub struct Stage {
    dir: PathBuf,
}

impl Stage {
    /// Makes the stage of `case` in `parent`: `roms/<system>/`, a folder
    /// inside it for a file that needs one, and `bios/`, with a copy of
    /// each file of `files`, and the relaunch file.
    /// On APFS the copy is a clone.
    ///
    /// # Errors
    ///
    /// [`OsError::Usage`] when `parent` is inside `repo`, so no copy of a
    /// set can land in the repository; [`OsError::Io`] when a copy fails.
    /// A stage that fails half way is removed.
    pub fn make(
        parent: &Path,
        repo: &Path,
        case: &GameCase,
        files: &[(Need, PathBuf)],
    ) -> Result<Self, OsError> {
        if is_inside(parent, repo) {
            return Err(OsError::Usage(format!(
                "the temporary folder {} is inside the repository {}; \
                 set TMPDIR to a folder outside it",
                parent.display(),
                repo.display()
            )));
        }
        let dir = parent.join(format!("{STAGE_PREFIX}{}-{}", std::process::id(), case.id));
        remove(&dir)?;
        let stage = Self { dir };
        for folder in [
            stage.dir.join("roms").join(case.system),
            stage.dir.join("bios"),
        ] {
            std::fs::create_dir_all(&folder).map_err(io(&folder))?;
        }
        for (need, from) in files {
            let to = stage.dir.join(staged_path(case, *need));
            if let Some(folder) = to.parent() {
                std::fs::create_dir_all(folder).map_err(io(folder))?;
            }
            std::fs::copy(from, &to).map_err(io(&to))?;
        }
        let relaunch = stage.dir.join(RELAUNCH_FILE);
        std::fs::write(&relaunch, relaunch_text(case)).map_err(io(&relaunch))?;
        Ok(stage)
    }

    /// The folder, which the guest gets as its share.
    pub fn path(&self) -> &Path {
        &self.dir
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        if let Err(e) = remove(&self.dir) {
            eprintln!(
                "xtask: game-mode-check: remove {} by hand: {e}",
                self.dir.display()
            );
        }
    }
}

/// The path of the copy of `need` inside the stage of `case`.
pub fn staged_path(case: &GameCase, need: Need) -> PathBuf {
    let roms = Path::new("roms").join(case.system);
    match need.place {
        Place::Roms => roms.join(need.file),
        Place::RomFolder(name) => roms.join(name).join(need.file),
        Place::Bios => Path::new("bios").join(need.file),
    }
}

/// The line that names each copy in the stage of `case`, for a failed
/// case: a file that the core lacks is then plain to see.
pub fn staged_line(case: &GameCase, files: &[(Need, PathBuf)]) -> String {
    let names: Vec<String> = files
        .iter()
        .map(|(need, _)| staged_path(case, *need).display().to_string())
        .collect();
    format!("stage:     {}", names.join(", "))
}

/// The relaunch file that starts `case`: version 1 with the game.
pub fn relaunch_text(case: &GameCase) -> String {
    format!(
        "version = 1\n\n[game]\nsystem = {}\npath = {}\n",
        toml_string(case.system),
        toml_string(&case.rom_path())
    )
}

/// `text` as a TOML basic string. The workspace builds `toml` with no
/// writer, so the few values of the relaunch file are quoted here.
fn toml_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Whether `path` is `root` or inside it, after both resolve. A path that
/// does not resolve is compared as given.
pub fn is_inside(path: &Path, root: &Path) -> bool {
    let resolve = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    resolve(path).starts_with(resolve(root))
}

/// Removes the stage folders in `parent` that a run of another process
/// left, when that process no longer runs: a run that was killed before
/// it removed its stage.
pub fn remove_left_stages(parent: &Path, alive: impl Fn(u32) -> bool) {
    remove_left_folders(parent, STAGE_PREFIX, alive);
}

/// Removes the folders in `parent` named `<prefix><pid>` or
/// `<prefix><pid>-<rest>` whose process no longer runs.
pub fn remove_left_folders(parent: &Path, prefix: &str, alive: impl Fn(u32) -> bool) {
    let Ok(entries) = std::fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid) = name
            .to_str()
            .and_then(|n| n.strip_prefix(prefix))
            .and_then(|rest| rest.split('-').next())
            .and_then(|pid| pid.parse::<u32>().ok())
        else {
            continue;
        };
        if pid != std::process::id()
            && !alive(pid)
            && let Err(e) = remove(&entry.path())
        {
            eprintln!("xtask: remove {} by hand: {e}", entry.path().display());
        }
    }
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
    use super::super::cases::CASES;
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "xtask-game-mode-stage-{}-{name}",
            std::process::id()
        ));
        // A folder left by an earlier run that stopped; it may not exist.
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_stage_holds_the_files_in_their_places_and_goes_when_it_drops() {
        let dir = temp("make");
        let sets = dir.join("sets");
        std::fs::create_dir_all(&sets).unwrap();
        let case = CASES[3];
        let files: Vec<(Need, PathBuf)> = case
            .needs()
            .into_iter()
            .map(|need| {
                let path = sets.join(need.file);
                std::fs::write(&path, need.file).unwrap();
                (need, path)
            })
            .collect();
        let parent = dir.join("tmp");
        std::fs::create_dir_all(&parent).unwrap();
        let repo = dir.join("repo");
        let stage = Stage::make(&parent, &repo, &case, &files).unwrap();
        let root = stage.path().to_path_buf();
        assert!(root.starts_with(&parent));
        let read = |p: &[&str]| {
            std::fs::read_to_string(p.iter().fold(root.clone(), |acc, part| acc.join(part)))
                .unwrap()
        };
        assert_eq!(
            read(&["roms", "psx", "R-Type Delta (USA).cue"]),
            "R-Type Delta (USA).cue"
        );
        assert_eq!(
            read(&["roms", "psx", "R-Type Delta (USA).bin"]),
            "R-Type Delta (USA).bin"
        );
        assert_eq!(read(&["bios", "SCPH1001.BIN"]), "SCPH1001.BIN");
        assert_eq!(read(&[RELAUNCH_FILE]), relaunch_text(&case));
        drop(stage);
        assert!(!root.exists());
        for need in case.needs() {
            assert!(sets.join(need.file).is_file(), "the set file stays");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_disk_image_goes_to_the_folder_of_its_set() {
        let dir = temp("disk");
        let sets = dir.join("sets");
        std::fs::create_dir_all(sets.join("kinst")).unwrap();
        let case = CASES.into_iter().find(|c| c.id == "arcade-kinst").unwrap();
        let files: Vec<(Need, PathBuf)> = case
            .needs()
            .into_iter()
            .map(|need| {
                let path = match need.place {
                    Place::RomFolder(folder) => sets.join(folder).join(need.file),
                    Place::Roms | Place::Bios => sets.join(need.file),
                };
                std::fs::write(&path, need.file).unwrap();
                (need, path)
            })
            .collect();
        let parent = dir.join("tmp");
        std::fs::create_dir_all(&parent).unwrap();
        let stage = Stage::make(&parent, &dir.join("repo"), &case, &files).unwrap();
        let root = stage.path().to_path_buf();
        let arcade = root.join("roms").join("arcade");
        assert_eq!(
            std::fs::read_to_string(arcade.join("kinst.zip")).unwrap(),
            "kinst.zip"
        );
        assert_eq!(
            std::fs::read_to_string(arcade.join("kinst").join("kinst.chd")).unwrap(),
            "kinst.chd"
        );
        assert!(!arcade.join("kinst.chd").exists());
        drop(stage);
        assert!(!root.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_stage_line_names_each_copy_by_its_path_in_the_stage() {
        let case = CASES.into_iter().find(|c| c.id == "arcade-kinst").unwrap();
        let files: Vec<(Need, PathBuf)> = case
            .needs()
            .into_iter()
            .map(|need| (need, PathBuf::from("/sets").join(need.file)))
            .collect();
        assert_eq!(
            staged_line(&case, &files),
            "stage:     roms/arcade/kinst.zip, roms/arcade/kinst/kinst.chd"
        );
    }

    #[test]
    fn a_stage_inside_the_repository_is_refused() {
        let dir = temp("inside");
        let parent = dir.join("target").join("tmp");
        std::fs::create_dir_all(&parent).unwrap();
        let err = Stage::make(&parent, &dir, &CASES[2], &[]).unwrap_err();
        assert!(err.to_string().contains("inside the repository"), "{err}");
        assert!(std::fs::read_dir(&parent).unwrap().next().is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_relaunch_file_names_the_system_and_the_game_path() {
        let text = relaunch_text(&CASES[3]);
        let value: toml::Table = text.parse().unwrap();
        assert_eq!(value["version"].as_integer(), Some(1));
        assert_eq!(value["game"]["system"].as_str(), Some("psx"));
        assert_eq!(
            value["game"]["path"].as_str(),
            Some("psx/R-Type Delta (USA).cue")
        );
    }

    #[test]
    fn a_quote_a_backslash_and_a_control_character_stay_inside_the_string() {
        let text = "a\"b\\c\td";
        let quoted = toml_string(text);
        let value: toml::Table = format!("k = {quoted}").parse().unwrap();
        assert_eq!(value["k"].as_str(), Some(text));
    }

    #[test]
    fn a_path_inside_a_root_is_found_after_both_resolve() {
        let dir = temp("resolve");
        std::fs::create_dir_all(dir.join("a").join("b")).unwrap();
        assert!(is_inside(&dir.join("a").join("b"), &dir));
        assert!(is_inside(&dir.join("a").join("..").join("a"), &dir));
        assert!(!is_inside(&dir, &dir.join("a")));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_stage_of_a_dead_process_is_removed_and_a_live_one_stays() {
        let dir = temp("left");
        let dead = dir.join(format!("{STAGE_PREFIX}1-neogeo-mslugx"));
        let live = dir.join(format!("{STAGE_PREFIX}2-neogeo-mslugx"));
        let other = dir.join("something-else");
        for d in [&dead, &live, &other] {
            std::fs::create_dir_all(d.join("roms")).unwrap();
        }
        remove_left_stages(&dir, |pid| pid == 2);
        assert!(!dead.exists());
        assert!(live.exists());
        assert!(other.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
