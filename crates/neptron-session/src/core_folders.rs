//! The check of the system folder and the save folder that the session
//! gives a core. A core that gets no folder, or the folder of its content,
//! writes next to the games (Flycast falls back to the content folder in
//! three places), so the launch stops before the load instead. The core
//! also never gets a folder of the player's games or BIOS files.

use std::io;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};

/// Which folder of the core a fault is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoreFolder {
    /// The answer to `GET_SYSTEM_DIRECTORY`.
    System,
    /// The answer to `GET_SAVE_DIRECTORY`.
    Save,
}

/// Why a folder cannot go to the core.
#[derive(Debug, thiserror::Error)]
pub enum CoreFolderFault {
    /// The path is relative, so its meaning depends on the folder of the
    /// process.
    #[error("{which} folder {path} is not an absolute path")]
    NotAbsolute {
        /// The folder.
        which: CoreFolder,
        /// The path.
        path: PathBuf,
    },
    /// The folder is missing, or is not a folder.
    #[error("{which} folder {path} is not a folder: {source}")]
    Missing {
        /// The folder.
        which: CoreFolder,
        /// The path.
        path: PathBuf,
        /// The error of the file system.
        #[source]
        source: io::Error,
    },
    /// The folder is the folder of the content, or holds it, in some
    /// spelling.
    #[error("{which} folder {path} is or holds the folder of the game {content}")]
    ContentFolder {
        /// The folder.
        which: CoreFolder,
        /// The path.
        path: PathBuf,
        /// The content.
        content: PathBuf,
    },
    /// The folder of the content cannot be resolved, so the check cannot
    /// prove that the folder is not that folder.
    #[error("{which} folder {path}: the folder of the game {content} cannot be read: {source}")]
    ContentUnknown {
        /// The folder.
        which: CoreFolder,
        /// The path.
        path: PathBuf,
        /// The content.
        content: PathBuf,
        /// The error of the file system.
        #[source]
        source: io::Error,
    },
    /// The folder is a folder of the player's games or BIOS files, or is
    /// inside one.
    #[error("{which} folder {path} is in the folder {root} of the player")]
    PlayerFolder {
        /// The folder.
        which: CoreFolder,
        /// The path.
        path: PathBuf,
        /// The root of the player's files that holds it.
        root: PathBuf,
    },
}

impl std::fmt::Display for CoreFolder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::System => "the system",
            Self::Save => "the save",
        })
    }
}

/// Checks that `folder` is absolute, is a folder that exists, is not the
/// folder of `content` or a folder above it, and is not one of
/// `player_roots` (the `roms` and `bios` folders) or inside one. Two
/// folders are the same when their device and inode are, so no spelling,
/// link or mount makes them differ. A root that does not exist holds
/// nothing. Returns the folder with every link resolved: the folder that
/// the check proved, for the core.
///
/// # Errors
///
/// [`CoreFolderFault`]; [`CoreFolderFault::ContentUnknown`] when `content`
/// is given and its folder cannot be resolved.
pub fn check_core_folder(
    which: CoreFolder,
    folder: &Path,
    content: Option<&Path>,
    player_roots: &[&Path],
) -> Result<PathBuf, CoreFolderFault> {
    if !folder.is_absolute() {
        return Err(CoreFolderFault::NotAbsolute {
            which,
            path: folder.to_owned(),
        });
    }
    let missing = |source| CoreFolderFault::Missing {
        which,
        path: folder.to_owned(),
        source,
    };
    let real = folder.canonicalize().map_err(missing)?;
    if !real.is_dir() {
        return Err(missing(io::Error::from(io::ErrorKind::NotADirectory)));
    }
    let chain = identities(&real).map_err(missing)?;
    for root in player_roots {
        if let Ok(root_id) = identity(root)
            && chain.contains(&root_id)
        {
            return Err(CoreFolderFault::PlayerFolder {
                which,
                path: folder.to_owned(),
                root: root.to_path_buf(),
            });
        }
    }
    if let Some(content) = content {
        let unknown = |source| CoreFolderFault::ContentUnknown {
            which,
            path: folder.to_owned(),
            content: content.to_owned(),
            source,
        };
        let content_folder = content
            .parent()
            .ok_or_else(|| unknown(io::Error::from(io::ErrorKind::NotFound)))?
            .canonicalize()
            .map_err(unknown)?;
        let folder_id = chain[0];
        if identities(&content_folder)
            .map_err(unknown)?
            .contains(&folder_id)
        {
            return Err(CoreFolderFault::ContentFolder {
                which,
                path: folder.to_owned(),
                content: content.to_owned(),
            });
        }
    }
    Ok(real)
}

/// The device and inode of a folder.
type Identity = (u64, u64);

fn identity(path: &Path) -> io::Result<Identity> {
    let meta = std::fs::metadata(path)?;
    Ok((meta.dev(), meta.ino()))
}

/// The identity of `real`, a resolved path, then of each folder above it,
/// up to the root.
fn identities(real: &Path) -> io::Result<Vec<Identity>> {
    real.ancestors().map(identity).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "neptron-core-folders-{}-{name}",
                std::process::id()
            ));
            // A leftover of an earlier run with the same process id;
            // absence is fine.
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("roms/naomi")).expect("roms");
            std::fs::create_dir_all(dir.join("state/saves/naomi")).expect("saves");
            std::fs::create_dir_all(dir.join("state/system/naomi")).expect("system");
            std::fs::create_dir_all(dir.join("bios")).expect("bios");
            std::fs::write(dir.join("roms/naomi/neptest.zip"), b"").expect("set");
            Self(dir)
        }

        fn content(&self) -> PathBuf {
            self.0.join("roms/naomi/neptest.zip")
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            // A test folder; a failed removal leaves only a temp folder.
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_system_folder_under_the_state_area_passes() {
        let dir = Dir::new("system");
        let system = dir.0.join("state/system/naomi");
        check_core_folder(CoreFolder::System, &system, Some(&dir.content()), &[]).expect("good");
        let save = dir.0.join("state/saves/naomi");
        check_core_folder(CoreFolder::Save, &save, Some(&dir.content()), &[]).expect("good");
        check_core_folder(CoreFolder::Save, &save, None, &[]).expect("no content");
    }

    /// The core must write into the folder that the check proved, not
    /// into one that a link swapped after the check.
    #[test]
    fn the_folder_comes_back_with_every_link_resolved() {
        let dir = Dir::new("resolved");
        let real = dir.0.join("state/saves/naomi");
        let link = dir.0.join("state/saves/link");
        std::os::unix::fs::symlink(&real, &link).expect("link");
        let checked =
            check_core_folder(CoreFolder::Save, &link.join("."), Some(&dir.content()), &[])
                .expect("good");
        assert_eq!(checked, real.canonicalize().expect("real"));
    }

    #[test]
    fn a_relative_or_missing_folder_is_refused() {
        let dir = Dir::new("missing");
        assert!(matches!(
            check_core_folder(CoreFolder::System, Path::new("state/system"), None, &[]),
            Err(CoreFolderFault::NotAbsolute { .. })
        ));
        assert!(matches!(
            check_core_folder(CoreFolder::Save, &dir.0.join("none"), None, &[]),
            Err(CoreFolderFault::Missing { .. })
        ));
        assert!(matches!(
            check_core_folder(CoreFolder::Save, &dir.content(), None, &[]),
            Err(CoreFolderFault::Missing { .. })
        ));
    }

    /// Flycast writes the NVRAM next to the set when its save folder is the
    /// content folder; it compares the two with and without a slash.
    #[test]
    fn the_content_folder_is_refused_in_every_spelling() {
        let dir = Dir::new("spelling");
        let roms = dir.0.join("roms/naomi");
        let slash = PathBuf::from(format!("{}/", roms.display()));
        let dots = dir.0.join("state/../roms/./naomi");
        let link = dir.0.join("state/saves/link");
        std::os::unix::fs::symlink(&roms, &link).expect("link");
        for which in [CoreFolder::System, CoreFolder::Save] {
            for folder in [&roms, &slash, &dots, &link] {
                let fault = check_core_folder(which, folder, Some(&dir.content()), &[]);
                assert!(
                    matches!(fault, Err(CoreFolderFault::ContentFolder { .. })),
                    "{which} {}: {fault:?}",
                    folder.display()
                );
            }
        }
    }

    #[test]
    fn a_content_reached_through_a_link_is_refused_too() {
        let dir = Dir::new("content-link");
        let link = dir.0.join("games");
        std::os::unix::fs::symlink(dir.0.join("roms/naomi"), &link).expect("link");
        let content = link.join("neptest.zip");
        let fault = check_core_folder(
            CoreFolder::Save,
            &dir.0.join("roms/naomi"),
            Some(&content),
            &[],
        );
        assert!(
            matches!(fault, Err(CoreFolderFault::ContentFolder { .. })),
            "{fault:?}"
        );
    }

    fn roots(dir: &Dir) -> [PathBuf; 2] {
        [dir.0.join("roms"), dir.0.join("bios")]
    }

    #[test]
    fn a_folder_of_the_player_or_inside_one_is_refused() {
        let dir = Dir::new("player");
        let [roms, bios] = roots(&dir);
        std::fs::create_dir_all(bios.join("dc")).expect("dc");
        let linked = dir.0.join("state/saves/linked");
        std::os::unix::fs::symlink(bios.join("dc"), &linked).expect("link");
        for folder in [
            &roms,
            &bios,
            &bios.join("dc"),
            &linked,
            &dir.0.join("roms/naomi"),
        ] {
            let fault = check_core_folder(CoreFolder::Save, folder, None, &[&roms, &bios]);
            assert!(
                matches!(fault, Err(CoreFolderFault::PlayerFolder { .. })),
                "{}: {fault:?}",
                folder.display()
            );
        }
        let system = dir.0.join("state/system/naomi");
        check_core_folder(CoreFolder::System, &system, None, &[&roms, &bios]).expect("good");
        let gone = dir.0.join("none");
        check_core_folder(CoreFolder::System, &system, None, &[&gone]).expect("no root");
    }

    #[test]
    fn a_folder_above_the_content_folder_is_refused() {
        let dir = Dir::new("above");
        for folder in [dir.0.join("roms"), dir.0.clone()] {
            let fault = check_core_folder(CoreFolder::Save, &folder, Some(&dir.content()), &[]);
            assert!(
                matches!(fault, Err(CoreFolderFault::ContentFolder { .. })),
                "{}: {fault:?}",
                folder.display()
            );
        }
    }

    #[test]
    fn a_content_folder_that_cannot_be_resolved_is_refused() {
        let dir = Dir::new("unknown");
        let save = dir.0.join("state/saves/naomi");
        let content = dir.0.join("gone/neptest.zip");
        let fault = check_core_folder(CoreFolder::Save, &save, Some(&content), &[]);
        assert!(
            matches!(fault, Err(CoreFolderFault::ContentUnknown { .. })),
            "{fault:?}"
        );
        let fault = check_core_folder(CoreFolder::Save, &save, Some(Path::new("/")), &[]);
        assert!(
            matches!(fault, Err(CoreFolderFault::ContentUnknown { .. })),
            "{fault:?}"
        );
    }
}
