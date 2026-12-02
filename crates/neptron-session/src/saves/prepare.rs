//! The launch side of the saves: read the facts of a game's save files,
//! choose with [`choose`], carry out the choice on the share, and give the
//! bytes to load and the paths of the writer.

use std::io;
use std::path::{Path, PathBuf};

use super::choice::{Choice, FileFact, Load, Place, SaveFacts, choose, place};
use super::fs::{EntryKind, SaveFs, with_suffix};
use super::guarded::SavePaths;
use super::kept::{keep_copy, set_aside};
use super::record::WriteRecord;
use super::{LAST_GOOD_RECORD_SUFFIX, RECORD_MAX_BYTES, STATES_SUFFIX};

const MAX_BYTES: usize = neptron_libretro::MAX_SAVE_RAM_BYTES;

/// The three save folders of one system, and whether the share works.
#[derive(Debug, Clone, Copy)]
pub struct SaveRoots<'a> {
    /// `/share/saves/<system>`.
    pub share: &'a Path,
    /// `/state/saves/<system>`.
    pub internal: &'a Path,
    /// `/state/last-good/<system>`.
    pub last_good: &'a Path,
    /// The share works (`saves::share_works` at the start of the app).
    pub share_works: bool,
}

/// What the launch of a game does with its saves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prepared {
    /// The choice.
    pub choice: Choice,
    /// The bytes to load into the save RAM; empty for none.
    pub loaded: Vec<u8>,
    /// The bytes that the share file holds now, as far as the launch
    /// knows, for the check of a change from a computer.
    pub share_holds: Vec<u8>,
    /// The paths of the writer.
    pub paths: SavePaths,
    /// What the launch did on the share, for the log.
    pub notes: Vec<String>,
}

/// Why the saves of a game cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum PrepareError {
    /// A save file does not read, and no copy of it does: the game does
    /// not start, so it cannot write over a save it did not load.
    #[error("cannot read the save file {path}: {source}")]
    Unreadable {
        /// The file.
        path: PathBuf,
        /// The cause.
        #[source]
        source: io::Error,
    },
}

/// The place of a game: the facts of [`place`] read from the internal
/// folder. `rel` is the save file below a system folder, `states` the
/// states folder.
pub fn game_place(fs: &impl SaveFs, roots: &SaveRoots<'_>, rel: Option<&Path>) -> Place {
    let Some(rel) = rel else {
        return place(roots.share_works, FileFact::Missing, false);
    };
    let internal = fact(&fs.read(&roots.internal.join(rel), MAX_BYTES));
    let states = states_inside(fs, &roots.internal.join(states_of(rel)));
    place(roots.share_works, internal, states)
}

/// Reads the facts of the save RAM file `rel` (below a system folder),
/// chooses, and carries out the choice on the share. An action that fails
/// makes the place inside for this session.
///
/// # Errors
///
/// [`PrepareError`] when the save does not read and no copy does.
pub fn prepare(
    fs: &impl SaveFs,
    roots: &SaveRoots<'_>,
    rel: &Path,
) -> Result<Prepared, PrepareError> {
    let internal_path = roots.internal.join(rel);
    let share_path = roots.share.join(rel);
    let temp_path = with_suffix(&share_path, ".tmp");
    let last_good_path = roots.last_good.join(rel);
    let note_path = with_suffix(&last_good_path, LAST_GOOD_RECORD_SUFFIX);
    let internal = fs.read(&internal_path, MAX_BYTES);
    let share = fs.read(&share_path, MAX_BYTES);
    let temp = fs.read(&temp_path, MAX_BYTES).ok().flatten();
    let last_good = fs.read(&last_good_path, MAX_BYTES).ok().flatten();
    // A note is written whole (temp file and rename on a journal), so any
    // file there is a set note; one that does not read or decode is set
    // too, and matches no temp file.
    let note = fs.read(&note_path, RECORD_MAX_BYTES);
    let note_set = !matches!(note, Ok(None));
    let record = note
        .ok()
        .flatten()
        .and_then(|bytes| WriteRecord::decode(&bytes));
    let share_bytes = share.as_ref().ok().cloned().flatten();
    let facts = SaveFacts {
        share_works: roots.share_works,
        internal: fact(&internal),
        internal_states: states_inside(fs, &roots.internal.join(states_of(rel))),
        share: fact(&share),
        note: note_set,
        temp_whole: matches!((&temp, record), (Some(t), Some(r)) if r.matches(t)),
        last_good: last_good.is_some(),
    };
    let mut choice = choose(&facts);
    let loaded = match choice.load {
        Load::Internal => internal.ok().flatten().unwrap_or_default(),
        Load::Share => share_bytes.clone().unwrap_or_default(),
        Load::LastGood => last_good.clone().unwrap_or_default(),
        Load::Nothing => Vec::new(),
        Load::Fail => {
            let (path, source) = match (internal, share) {
                (Err(source), _) => (internal_path, source),
                (_, Err(source)) => (share_path, source),
                _ => (share_path, io::ErrorKind::InvalidData.into()),
            };
            return Err(PrepareError::Unreadable { path, source });
        }
    };
    let mut notes = Vec::new();
    let mut share_holds = share_bytes.unwrap_or_default();
    let failed = |what: &str, e: io::Error, notes: &mut Vec<String>| {
        notes.push(format!(
            "{what} failed on {}: {e}; the saves of this game stay inside",
            share_path.display()
        ));
    };
    let mut inside = false;
    if choice.set_share_aside {
        match set_aside(fs, &share_path) {
            Ok(aside) => {
                share_holds.clear();
                notes.push(format!(
                    "{} is suspect (the last write did not end, or it does not read); it is kept as {}",
                    share_path.display(),
                    aside.display()
                ));
            }
            Err(e) => {
                failed("keeping the suspect save", e, &mut notes);
                inside = true;
            }
        }
    }
    if choice.keep_temp && !inside {
        let bytes = temp.as_deref().unwrap_or_default();
        match keep_copy(fs, &share_path, bytes, MAX_BYTES) {
            Ok(kept) => notes.push(format!(
                "the whole last write is kept as {}",
                kept.display()
            )),
            Err(e) => {
                failed("keeping the last write", e, &mut notes);
                inside = true;
            }
        }
    }
    if choice.keep_last_good {
        let bytes = last_good.as_deref().unwrap_or_default();
        match keep_copy(fs, &share_path, bytes, MAX_BYTES) {
            Ok(kept) => notes.push(format!(
                "the save is gone from the share; its last good copy is kept as {}",
                kept.display()
            )),
            Err(e) => {
                failed("keeping the last good copy", e, &mut notes);
                inside = true;
            }
        }
    }
    if inside {
        choice.place = Place::Inside;
    }
    Ok(Prepared {
        choice,
        loaded,
        share_holds,
        paths: SavePaths {
            share: (choice.place == Place::Share).then_some(share_path),
            internal: internal_path,
            last_good: last_good_path,
        },
        notes,
    })
}

/// The states folder of the save RAM file `rel`: `<save name>.states`
/// beside it.
pub fn states_of(rel: &Path) -> PathBuf {
    let stem = rel.file_stem().unwrap_or_default();
    let mut name = stem.to_owned();
    name.push(STATES_SUFFIX);
    rel.with_file_name(name)
}

fn fact(read: &io::Result<Option<Vec<u8>>>) -> FileFact {
    match read {
        Ok(Some(_)) => FileFact::Reads,
        Ok(None) => FileFact::Missing,
        Err(_) => FileFact::Unreadable,
    }
}

/// True when the folder holds a file that is not a temp file. A folder
/// that does not list counts as holding one: the game stays inside rather
/// than leave its states.
fn states_inside(fs: &impl SaveFs, dir: &Path) -> bool {
    match fs.kind(dir) {
        Ok(None) => false,
        Ok(Some(EntryKind::Folder)) => fs.list(dir).map_or(true, |entries| {
            entries.iter().any(|(name, kind)| {
                *kind != EntryKind::File || !name.to_string_lossy().ends_with(".tmp")
            })
        }),
        Ok(Some(_)) | Err(_) => true,
    }
}

#[cfg(test)]
mod tests {
    use super::super::fake::FakeFs;
    use super::*;

    fn roots() -> SaveRoots<'static> {
        SaveRoots {
            share: Path::new("/share/saves/nes"),
            internal: Path::new("/state/saves/nes"),
            last_good: Path::new("/state/last-good/nes"),
            share_works: true,
        }
    }

    fn disk() -> FakeFs {
        FakeFs::with_folders(&["/share/saves/nes", "/state/saves/nes"])
    }

    #[test]
    fn a_set_note_keeps_the_suspect_files_beside_at_launch() {
        let fs = disk();
        fs.add_file("/share/saves/nes/Z.srm", b"suspect");
        fs.add_file("/share/saves/nes/Z.srm.tmp", b"new");
        fs.add_file("/state/last-good/nes/Z.srm", b"good");
        fs.add_file(
            "/state/last-good/nes/Z.srm.write",
            &WriteRecord::of(b"new").encode(),
        );
        let prepared = prepare(&fs, &roots(), Path::new("Z.srm")).unwrap();
        assert_eq!(prepared.loaded, b"good");
        assert!(prepared.choice.restores());
        assert_eq!(prepared.choice.place, Place::Share);
        assert!(prepared.share_holds.is_empty());
        assert_eq!(fs.file("/share/saves/nes/Z.srm"), None);
        assert_eq!(
            fs.file("/share/saves/nes/Z.srm.kept-1").as_deref(),
            Some(&b"suspect"[..])
        );
        assert_eq!(
            fs.file("/share/saves/nes/Z.srm.kept-2").as_deref(),
            Some(&b"new"[..])
        );
        assert!(
            fs.file("/state/last-good/nes/Z.srm.write").is_some(),
            "the note clears only after a whole write"
        );
    }

    #[test]
    fn a_damaged_share_file_is_set_aside_and_the_last_good_copy_loads() {
        let fs = disk();
        fs.add_file("/share/saves/nes/Z.srm", b"bad");
        fs.disk()
            .unreadable
            .insert(PathBuf::from("/share/saves/nes/Z.srm"));
        fs.add_file("/state/last-good/nes/Z.srm", b"good");
        let prepared = prepare(&fs, &roots(), Path::new("Z.srm")).unwrap();
        assert_eq!(prepared.loaded, b"good");
        assert_eq!(prepared.choice.place, Place::Share);
        assert_eq!(
            fs.file("/share/saves/nes/Z.srm.kept-1").as_deref(),
            Some(&b"bad"[..])
        );
        assert!(prepared.share_holds.is_empty());
    }

    #[test]
    fn a_failed_action_keeps_the_game_inside() {
        let fs = disk();
        fs.add_file("/state/last-good/nes/Z.srm", b"good");
        fs.disk()
            .refused
            .insert(PathBuf::from("/share/saves/nes/Z.srm.kept-1.tmp"));
        let prepared = prepare(&fs, &roots(), Path::new("Z.srm")).unwrap();
        assert_eq!(prepared.choice.place, Place::Inside);
        assert_eq!(prepared.paths.share, None);
        assert!(prepared.loaded.is_empty());
    }

    #[test]
    fn a_save_that_does_not_read_and_has_no_copy_stops_the_launch() {
        let fs = disk();
        fs.add_file("/share/saves/nes/Z.srm", b"bad");
        fs.disk()
            .unreadable
            .insert(PathBuf::from("/share/saves/nes/Z.srm"));
        assert!(matches!(
            prepare(&fs, &roots(), Path::new("Z.srm")),
            Err(PrepareError::Unreadable { path, .. }) if path == Path::new("/share/saves/nes/Z.srm")
        ));
        assert_eq!(
            fs.file("/share/saves/nes/Z.srm").as_deref(),
            Some(&b"bad"[..])
        );
    }

    #[test]
    fn the_place_follows_the_internal_files_of_the_game() {
        let fs = disk();
        let rel = Path::new("rpg/Z.srm");
        assert_eq!(game_place(&fs, &roots(), Some(rel)), Place::Share);
        fs.add_file("/state/saves/nes/rpg/Z.states/slot-01.state.tmp", b"cut");
        assert_eq!(game_place(&fs, &roots(), Some(rel)), Place::Share);
        fs.add_file("/state/saves/nes/rpg/Z.states/slot-01.state", b"s");
        assert_eq!(game_place(&fs, &roots(), Some(rel)), Place::Inside);
        assert_eq!(states_of(rel), PathBuf::from("rpg/Z.states"));
        let off = SaveRoots {
            share_works: false,
            ..roots()
        };
        assert_eq!(game_place(&fs, &off, None), Place::Inside);
    }
}
