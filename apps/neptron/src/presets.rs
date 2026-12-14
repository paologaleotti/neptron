//! The monitor presets, read from files at run time. The presets carry the
//! GPL licence of Switchres, so the binary embeds none of them (OP-044).

use std::io;
use std::path::{Path, PathBuf};

use neptron_types::{MonitorKind, MonitorProfile};

/// The start of the id of a built-in TV profile (`TvStandard::profile`).
/// No preset file may use it: the guard record keeps a monitor by its id,
/// and an id of this form must always rebuild as the TV profile.
pub const TV_PROFILE_ID_PREFIX: &str = "tv_";

/// The monitor presets of one folder, sorted by id.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Presets {
    profiles: Vec<MonitorProfile>,
}

/// A preset file that was left out.
#[derive(Debug, thiserror::Error)]
pub enum PresetError {
    /// The folder cannot be read.
    #[error("cannot read the monitor folder {}: {source}", path.display())]
    Folder {
        /// The folder.
        path: PathBuf,
        /// The error of the system.
        #[source]
        source: io::Error,
    },
    /// A file cannot be read.
    #[error("cannot read {}: {source}", path.display())]
    Read {
        /// The file.
        path: PathBuf,
        /// The error of the system.
        #[source]
        source: io::Error,
    },
    /// A file is not a monitor profile.
    #[error("{} is not a monitor profile: {message}", path.display())]
    Parse {
        /// The file.
        path: PathBuf,
        /// The parser message.
        message: String,
    },
    /// A file takes a place of the built-in TV profiles: its id starts
    /// with [`TV_PROFILE_ID_PREFIX`], or it is of the TV kind, whose fixed
    /// mode tables are built in. Or its id holds
    /// [`crate::display::DERIVED_ID_MARK`], the mark of a safe default
    /// that the frontend makes from a preset.
    #[error("{} holds the profile {id:?}, which is a built-in TV profile, of its form, or a reserved id", path.display())]
    Reserved {
        /// The file.
        path: PathBuf,
        /// The id in the file.
        id: String,
    },
    /// The id in a file is not its file name.
    #[error("{} holds the profile {id:?}, not the one of its file name", path.display())]
    IdMismatch {
        /// The file.
        path: PathBuf,
        /// The id in the file.
        id: String,
    },
}

impl Presets {
    /// Reads every `*.toml` file of `dir`. A file that cannot be used is
    /// left out and reported; the others load.
    ///
    /// # Errors
    ///
    /// [`PresetError::Folder`] when the folder cannot be read. The caller
    /// then has no preset, and every monitor is the safe default.
    pub fn load(dir: &Path) -> Result<(Self, Vec<PresetError>), PresetError> {
        let entries = std::fs::read_dir(dir).map_err(|source| PresetError::Folder {
            path: dir.to_owned(),
            source,
        })?;
        let mut paths: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "toml"))
            .collect();
        paths.sort();
        let mut profiles = Vec::with_capacity(paths.len());
        let mut issues = Vec::new();
        for path in paths {
            match read_profile(&path) {
                Ok(profile) => profiles.push(profile),
                Err(e) => issues.push(e),
            }
        }
        profiles.sort_by(|a, b| a.id.cmp(&b.id));
        Ok((Self { profiles }, issues))
    }

    /// Presets from profiles, for tests and tools.
    pub fn from_profiles(mut profiles: Vec<MonitorProfile>) -> Self {
        profiles.sort_by(|a, b| a.id.cmp(&b.id));
        profiles.dedup_by(|a, b| a.id == b.id);
        Self { profiles }
    }

    /// Every preset, sorted by id.
    pub fn profiles(&self) -> &[MonitorProfile] {
        &self.profiles
    }

    /// The preset with this id.
    pub fn get(&self, id: &str) -> Option<&MonitorProfile> {
        self.profiles
            .binary_search_by(|p| p.id.as_str().cmp(id))
            .ok()
            .map(|i| &self.profiles[i])
    }
}

/// The name that the menus show for the screen type `id`, with its short
/// form for the value column of a settings row when the name is longer
/// than that column. `None` for a model preset, such as `d9200`: it keeps
/// its id, which the owners of that monitor know from Switchres. The files
/// and the setting keep the id.
pub fn screen_type_name(id: &str) -> Option<(&'static str, Option<&'static str>)> {
    SCREEN_TYPE_NAMES
        .iter()
        .find(|(known, _, _)| *known == id)
        .map(|(_, name, short)| (*name, *short))
}

/// The id, the name and the short form of each generic preset.
const SCREEN_TYPE_NAMES: [(&str, &str, Option<&str>); 12] = [
    ("pal", "15 kHz PAL", None),
    ("ntsc", "15 kHz NTSC", None),
    ("generic_15", "Generic 15 kHz", None),
    ("arcade_15", "Arcade 15 kHz", None),
    ("arcade_15ex", "Arcade 15 kHz ext", Some("Arcade 15 ext")),
    ("arcade_25", "Arcade 25 kHz", None),
    ("arcade_31", "Arcade 31 kHz", None),
    ("arcade_15_25", "Arcade 15/25 kHz", Some("Arc 15/25 kHz")),
    ("arcade_15_31", "Arcade 15/31 kHz", Some("Arc 15/31 kHz")),
    (
        "arcade_15_25_31",
        "Arcade 15/25/31 kHz",
        Some("Arc 15/25/31"),
    ),
    ("pc_31_120", "PC 31 kHz", None),
    ("pc_70_120", "PC 31 to 70 kHz", Some("PC 31-70 kHz")),
];

fn read_profile(path: &Path) -> Result<MonitorProfile, PresetError> {
    let text = std::fs::read_to_string(path).map_err(|source| PresetError::Read {
        path: path.to_owned(),
        source,
    })?;
    let profile: MonitorProfile = toml::from_str(&text).map_err(|e| PresetError::Parse {
        path: path.to_owned(),
        message: e.to_string(),
    })?;
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    if profile.id != stem {
        return Err(PresetError::IdMismatch {
            path: path.to_owned(),
            id: profile.id,
        });
    }
    if profile.id.starts_with(TV_PROFILE_ID_PREFIX)
        || profile.id.contains(crate::display::DERIVED_ID_MARK)
        || matches!(profile.kind, MonitorKind::Tv { .. })
    {
        return Err(PresetError::Reserved {
            path: path.to_owned(),
            id: profile.id,
        });
    }
    Ok(profile)
}

#[cfg(test)]
mod tests {
    use neptron_types::TvStandard;

    use super::*;

    fn monitors_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/monitors")
    }

    #[test]
    fn the_shipped_presets_load_with_no_issue() {
        let (presets, issues) = Presets::load(&monitors_dir()).expect("the folder");
        assert!(issues.is_empty(), "{issues:?}");
        assert!(presets.get("generic_15").is_some());
        assert!(presets.get("pc_31_120").is_some());
        assert!(presets.get("nope").is_none());
        let ids: Vec<&str> = presets.profiles().iter().map(|p| p.id.as_str()).collect();
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        assert_eq!(ids, sorted);
    }

    #[test]
    fn each_generic_preset_has_a_name_that_fits_a_row_and_a_model_keeps_its_id() {
        let (presets, _) = Presets::load(&monitors_dir()).expect("the folder");
        for (id, _, _) in SCREEN_TYPE_NAMES {
            assert!(presets.get(id).is_some(), "{id} is a shipped preset");
        }
        for profile in presets.profiles() {
            let Some((name, short)) = screen_type_name(&profile.id) else {
                continue;
            };
            let shown = short.unwrap_or(name);
            assert!(shown.chars().count() <= 14, "{shown}");
            assert_eq!(short.is_some(), name.chars().count() > 14, "{name}");
        }
        assert_eq!(
            screen_type_name("generic_15"),
            Some(("Generic 15 kHz", None))
        );
        assert_eq!(
            screen_type_name("arcade_15_25_31"),
            Some(("Arcade 15/25/31 kHz", Some("Arc 15/25/31")))
        );
        for model in ["d9200", "m2929", "pstar", "nope"] {
            assert_eq!(screen_type_name(model), None, "{model}");
        }
    }

    #[test]
    fn a_bad_file_is_left_out_and_reported() {
        let dir = std::env::temp_dir().join(format!("neptron-presets-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let good = std::fs::read_to_string(monitors_dir().join("ntsc.toml")).expect("ntsc");
        std::fs::write(dir.join("ntsc.toml"), &good).expect("write");
        std::fs::write(dir.join("other.toml"), &good).expect("write");
        std::fs::write(dir.join("broken.toml"), "id = 3").expect("write");
        std::fs::write(dir.join("README.md"), "text").expect("write");
        let (presets, issues) = Presets::load(&dir).expect("the folder");
        assert_eq!(presets.profiles().len(), 1);
        assert_eq!(issues.len(), 2, "{issues:?}");
        assert!(
            issues
                .iter()
                .any(|e| matches!(e, PresetError::IdMismatch { .. }))
        );
        assert!(
            issues
                .iter()
                .any(|e| matches!(e, PresetError::Parse { .. }))
        );
        // The folder is the test's own; a failed removal leaves a temp folder.
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_cannot_take_the_place_of_a_tv_profile() {
        for standard in TvStandard::ALL {
            assert!(standard.profile().id.starts_with(TV_PROFILE_ID_PREFIX));
        }
        let dir = std::env::temp_dir().join(format!("neptron-presets-tv-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let good = std::fs::read_to_string(monitors_dir().join("ntsc.toml")).expect("ntsc");
        std::fs::write(dir.join("ntsc.toml"), &good).expect("write");
        let renamed = good.replace("id = \"ntsc\"", "id = \"tv_ntsc\"");
        assert_ne!(renamed, good, "the preset holds its id");
        std::fs::write(dir.join("tv_ntsc.toml"), renamed).expect("write");
        std::fs::write(
            dir.join("my_tv.toml"),
            "id = \"my_tv\"\n[kind.tv]\nstandard = \"pal\"\n",
        )
        .expect("write");
        let (presets, issues) = Presets::load(&dir).expect("the folder");
        let ids: Vec<&str> = presets.profiles().iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["ntsc"]);
        assert_eq!(issues.len(), 2, "{issues:?}");
        assert!(
            issues
                .iter()
                .all(|e| matches!(e, PresetError::Reserved { .. }))
        );
        // The folder is the test's own; a failed removal leaves a temp folder.
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_cannot_take_the_id_of_a_safe_default_made_from_a_preset() {
        let dir = std::env::temp_dir().join(format!("neptron-presets-mark-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let good = std::fs::read_to_string(monitors_dir().join("ntsc.toml")).expect("ntsc");
        let id = format!("ntsc{}15khz", crate::display::DERIVED_ID_MARK);
        let marked = good.replace("id = \"ntsc\"", &format!("id = \"{id}\""));
        std::fs::write(dir.join(format!("{id}.toml")), marked).expect("write");
        let (presets, issues) = Presets::load(&dir).expect("the folder");
        assert!(presets.profiles().is_empty());
        assert!(
            matches!(issues.as_slice(), [PresetError::Reserved { .. }]),
            "{issues:?}"
        );
        // The folder is the test's own; a failed removal leaves a temp folder.
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_folder_is_an_error() {
        assert!(Presets::load(Path::new("/nonexistent/monitors")).is_err());
    }
}
