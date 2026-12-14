//! The saves on the share at the start of the frontend
//! (`docs/spec/saves-on-share.md`): whether the share works, the move of
//! the saves from the internal folder, and the notices.

use std::path::Path;

use neptron_session::saves::{
    DiskFs, MoveReport, SaveFolders, SaveFs, ShareMount, move_saves, share_works,
};

use crate::paths::Paths;
use crate::storage::{Mounted, StorageStatus};

/// The notice after a move that moved at least one file (OP-132).
pub const MOVED_NOTICE: &str = "Saves moved to the share.";
/// The notice while saves are kept in the internal folder (OP-132).
pub const INSIDE_NOTICE: &str = "Saves are kept inside the machine until the share works.";

/// The notice of a game that restored the last good copy of its save
/// (the owner, 2026-12-02).
pub const RESTORED_NOTICE: &str =
    "The last save was not written whole. The save from before is used.";

/// What the start found and did.
#[derive(Debug, Default)]
pub struct SavesAtStart {
    /// The share works: a game plays from it.
    pub share_works: bool,
    /// The move moved at least one file.
    pub moved: bool,
    /// A save stays in the internal folder: the share does not work, or a
    /// file did not move.
    pub inside: bool,
    /// The lines for the log.
    pub log: Vec<String>,
}

/// The share as the storage status says.
pub fn mount_of(storage: Option<&StorageStatus>) -> ShareMount {
    match storage {
        None => ShareMount::Unknown,
        Some(s) if s.share == Mounted::Ram => ShareMount::Ram,
        Some(s) if s.share_read_only => ShareMount::ReadOnly,
        Some(_) => ShareMount::Partition,
    }
}

/// Decides whether the share works, and when it does, moves the saves of
/// the internal folder to it. Runs before the frame loop.
pub fn at_start(fs: &impl SaveFs, paths: &Paths, storage: Option<&StorageStatus>) -> SavesAtStart {
    let mut out = SavesAtStart::default();
    let share = paths.share_saves();
    if let Err(e) = share_works(fs, mount_of(storage), &share) {
        out.log.push(format!("saves: the share does not work: {e}"));
        out.inside = true;
        return out;
    }
    out.share_works = true;
    let internal = paths.internal_saves();
    let last_good = paths.last_good();
    let report = move_saves(
        fs,
        SaveFolders {
            internal: &internal,
            share: &share,
            last_good: &last_good,
        },
    );
    out.moved = !report.moved.is_empty();
    out.inside = report.saves_inside();
    out.log = move_log(&report);
    out
}

/// The notices of the start: the move, and the saves inside once per
/// power cycle (the marker `told`).
pub fn notices(found: &SavesAtStart, told: &Path) -> Vec<&'static str> {
    let mut out = Vec::new();
    if found.moved {
        out.push(MOVED_NOTICE);
    }
    if found.inside && !told.exists() {
        // With no marker the next start of this power cycle shows the
        // notice again, which only repeats it.
        let _ = std::fs::write(told, b"");
        out.push(INSIDE_NOTICE);
    }
    out
}

/// [`at_start`] on the disk.
pub fn at_start_on_disk(paths: &Paths, storage: Option<&StorageStatus>) -> SavesAtStart {
    at_start(&DiskFs, paths, storage)
}

fn move_log(report: &MoveReport) -> Vec<String> {
    let mut log = Vec::new();
    if !report.moved.is_empty() {
        log.push(format!(
            "saves: {} files moved to the share",
            report.moved.len()
        ));
    }
    for (from, to) in &report.kept {
        log.push(format!(
            "saves: {} kept as {}: the share has a file of that name",
            from.display(),
            to.display()
        ));
    }
    for (share, kept) in &report.replaced {
        log.push(format!(
            "saves: a newer save from inside takes the place of {}, which NEPTRON last wrote; it is kept as {}",
            share.display(),
            kept.display()
        ));
    }
    for (path, why) in &report.stayed {
        log.push(format!("saves: {} stays inside: {why}", path.display()));
    }
    if let Some(why) = &report.stopped {
        log.push(format!("saves: the move stopped: {why}"));
    }
    if !report.folders_removed.is_empty() {
        log.push(format!(
            "saves: empty folders removed from the internal folder: {}",
            report.folders_removed.len()
        ));
    }
    for (folder, why) in &report.folders_left {
        log.push(format!(
            "saves: the folder {} was not removed: {why}",
            folder.display()
        ));
    }
    log
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_paths(name: &str) -> Paths {
        let dir =
            std::env::temp_dir().join(format!("neptron-share-saves-{}-{name}", std::process::id()));
        // A leftover of an earlier run with the same process id; absence is
        // fine.
        let _ = std::fs::remove_dir_all(&dir);
        let mut paths = Paths::image();
        paths.share = dir.join("share");
        paths.state = dir.join("state");
        paths.run = dir.join("run");
        for p in [&paths.share, &paths.state, &paths.run] {
            std::fs::create_dir_all(p).unwrap();
        }
        paths
    }

    fn status(text: &str) -> StorageStatus {
        toml::from_str(text).unwrap()
    }

    #[test]
    fn the_saves_move_once_with_one_notice() {
        let paths = temp_paths("move");
        let inside = paths.internal_saves().join("nes");
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::write(inside.join("Zelda.srm"), b"save").unwrap();
        let found = at_start_on_disk(&paths, None);
        assert!(
            found.share_works && found.moved && !found.inside,
            "{found:?}"
        );
        assert_eq!(
            std::fs::read(paths.saves("nes").join("Zelda.srm")).unwrap(),
            b"save"
        );
        assert!(!inside.join("Zelda.srm").exists());
        assert!(!inside.exists(), "the empty folder of the system goes");
        assert!(paths.internal_saves().is_dir(), "the internal folder stays");
        assert!(
            found
                .log
                .contains(&"saves: empty folders removed from the internal folder: 1".to_owned()),
            "{:?}",
            found.log
        );
        let told = paths.run.join("told");
        assert_eq!(notices(&found, &told), [MOVED_NOTICE]);
        let again = at_start_on_disk(&paths, None);
        assert!(!again.moved && !again.inside);
        assert!(notices(&again, &told).is_empty());
    }

    #[test]
    fn the_log_names_a_folder_that_was_not_removed() {
        assert!(move_log(&MoveReport::default()).is_empty());
        let report = MoveReport {
            folders_left: vec![(
                std::path::PathBuf::from("/state/saves/nes"),
                "Input/output error (os error 5)".to_owned(),
            )],
            ..MoveReport::default()
        };
        assert_eq!(
            move_log(&report),
            ["saves: the folder /state/saves/nes was not removed: Input/output error (os error 5)"]
        );
    }

    #[test]
    fn a_share_that_does_not_work_keeps_the_saves_inside_with_one_notice() {
        let paths = temp_paths("inside");
        let inside = paths.internal_saves().join("nes");
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::write(inside.join("Zelda.srm"), b"save").unwrap();
        for text in [
            "state = \"partition\"\nshare = \"ram\"\n",
            "state = \"partition\"\nshare = \"partition\"\nshare_read_only = true\n",
        ] {
            let found = at_start_on_disk(&paths, Some(&status(text)));
            assert!(!found.share_works && found.inside, "{found:?}");
            assert!(inside.join("Zelda.srm").exists());
        }
        let found = at_start_on_disk(
            &paths,
            Some(&status("state = \"partition\"\nshare = \"ram\"\n")),
        );
        let told = paths.run.join("told");
        assert_eq!(notices(&found, &told), [INSIDE_NOTICE]);
        assert!(notices(&found, &told).is_empty(), "once per power cycle");
    }
}
