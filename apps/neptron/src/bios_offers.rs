//! The values of the BIOS row of a Neo Geo set that the player's files
//! offer. The backend reads the entries of each archive where FinalBurn
//! Neo looks for a BIOS, and `neptron_library::arcade` decides the BIOS
//! kinds from their CRC-32 alone, as the core does.

use std::fs::File;
use std::path::{Path, PathBuf};

use neptron_library::arcade::{NEO_GEO_BIOS_ARCHIVE, NEO_GEO_BIOS_OPTION, neo_geo_bios_values};
use neptron_library::{Catalog, Offers};

/// The game of a game run, as the BIOS row needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameSets {
    /// The system of the game.
    pub system: String,
    /// The file of the game.
    pub file: PathBuf,
    /// The archives of the set other than the BIOS archive, by file name:
    /// the set itself, then its parent when the arcade index gives one.
    pub archives: Vec<String>,
}

/// What [`read`] found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BiosOffers {
    /// The values that the pages list and that a launch holds.
    pub offers: Offers,
    /// A line for the log for each archive that is there and that cannot
    /// be read, with its path. Such an archive offers no BIOS.
    pub issues: Vec<String>,
}

/// The offers of the run, read at the boot. Each system whose core shows
/// the BIOS of a Neo Geo set gets the kinds whose CRC-32 is in an archive
/// of its places: the folder of the game for the system of `game`, else
/// the ROM folder of the system in `roms`, then `bios/fbneo` and `bios`.
/// In each place the archives are `neogeo.zip` and, for the system of
/// `game`, the archives of the set: the core takes a BIOS from any
/// archive of the set. A missing archive offers nothing and is no fault.
pub fn read(catalog: &Catalog, roms: &Path, bios: &Path, game: Option<&GameSets>) -> BiosOffers {
    let mut out = BiosOffers::default();
    for system in catalog.systems() {
        let Some(core) = catalog.core_for(&system.folder) else {
            continue;
        };
        let shows = core
            .shown_options(&system.folder)
            .any(|(key, _)| key == NEO_GEO_BIOS_OPTION);
        if !shows {
            continue;
        }
        let this_game = game.filter(|g| g.system == system.folder);
        let folder = match this_game {
            Some(g) => g
                .file
                .parent()
                .map_or_else(|| roms.join(&system.folder), Path::to_path_buf),
            None => roms.join(&system.folder),
        };
        let mut names = vec![NEO_GEO_BIOS_ARCHIVE.to_owned()];
        if let Some(g) = this_game {
            names.extend(g.archives.iter().cloned());
        }
        let mut crcs = Vec::new();
        for place in crate::library::places(&folder, bios) {
            for name in &names {
                crcs.extend(archive_crcs(&place.join(name), &mut out.issues));
            }
        }
        out.offers.limit(
            &system.folder,
            NEO_GEO_BIOS_OPTION,
            neo_geo_bios_values(&crcs),
        );
    }
    out
}

/// The CRC-32 of each entry of the archive at `path`. None for a missing
/// archive. An archive that is there and cannot be read adds a line with
/// its path to `issues`.
fn archive_crcs(path: &Path, issues: &mut Vec<String>) -> Vec<u32> {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(e) => {
            issues.push(format!(
                "the BIOS files of {} are not read: {e}",
                path.display()
            ));
            return Vec::new();
        }
    };
    match neptron_session::zip_entries(&mut file) {
        Ok(entries) => entries.into_iter().map(|e| e.crc32).collect(),
        Err(e) => {
            issues.push(format!(
                "the BIOS files of {} are not read: {e}",
                path.display()
            ));
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use neptron_library::arcade::NEO_GEO_BIOS_FILES;

    use super::*;

    /// A zip with a central directory of `entries` (name, CRC-32) and no
    /// data.
    fn zip_bytes(entries: &[(&str, u32)]) -> Vec<u8> {
        let mut directory = Vec::new();
        for (name, crc) in entries {
            directory.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            directory.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            directory.extend_from_slice(&crc.to_le_bytes());
            directory.extend_from_slice(&[0; 8]);
            directory.extend_from_slice(&u16::try_from(name.len()).unwrap().to_le_bytes());
            directory.extend_from_slice(&[0; 12]);
            directory.extend_from_slice(&0u32.to_le_bytes());
            directory.extend_from_slice(name.as_bytes());
        }
        let mut zip = directory.clone();
        zip.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        zip.extend_from_slice(&[0, 0, 0, 0]);
        let count = u16::try_from(entries.len()).unwrap().to_le_bytes();
        zip.extend_from_slice(&count);
        zip.extend_from_slice(&count);
        zip.extend_from_slice(&u32::try_from(directory.len()).unwrap().to_le_bytes());
        zip.extend_from_slice(&0u32.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip
    }

    /// The CRC-32 that the table of the core gives the file `name`.
    fn crc_of(name: &str) -> u32 {
        NEO_GEO_BIOS_FILES
            .iter()
            .flat_map(|(_, files)| files.iter())
            .find(|f| f.name == name)
            .map(|f| f.crc32)
            .unwrap()
    }

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("neptron-bios-offers-{}-{name}", std::process::id()));
        // A leftover of an earlier run with the same process id.
        let _ = std::fs::remove_dir_all(&dir);
        for folder in ["roms/neogeo", "roms/arcade", "bios/fbneo"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        dir
    }

    fn offered(offers: &Offers, system: &str) -> Vec<&'static str> {
        [
            "DIPSWITCH",
            "MVS_EUR",
            "MVS_USA",
            "MVS_JAP",
            "AES_EUR",
            "AES_JAP",
            "UNIBIOS",
        ]
        .into_iter()
        .filter(|v| offers.allows(system, NEO_GEO_BIOS_OPTION, v))
        .collect()
    }

    fn catalog() -> Catalog {
        Catalog::builtin().unwrap()
    }

    fn read_in(dir: &Path, game: Option<&GameSets>) -> BiosOffers {
        read(&catalog(), &dir.join("roms"), &dir.join("bios"), game)
    }

    #[test]
    fn no_archive_offers_the_game_default_alone_on_both_folders() {
        let dir = temp("none");
        let found = read_in(&dir, None);
        assert_eq!(offered(&found.offers, "neogeo"), ["DIPSWITCH"]);
        assert_eq!(offered(&found.offers, "arcade"), ["DIPSWITCH"]);
        assert_eq!(offered(&found.offers, "psx").len(), 7, "no limit elsewhere");
        assert!(found.issues.is_empty(), "a missing archive is no fault");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_unreadable_archive_offers_the_game_default_and_names_its_path() {
        let dir = temp("broken");
        let path = dir.join("roms/neogeo/neogeo.zip");
        std::fs::write(&path, b"not a zip").unwrap();
        let found = read_in(&dir, None);
        assert_eq!(offered(&found.offers, "neogeo"), ["DIPSWITCH"]);
        assert_eq!(found.issues.len(), 1, "{:?}", found.issues);
        assert!(
            found.issues[0].contains(&path.display().to_string()),
            "{:?}",
            found.issues
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn each_system_reads_its_folder_and_the_bios_folders() {
        let dir = temp("folders");
        std::fs::write(
            dir.join("roms/neogeo/neogeo.zip"),
            zip_bytes(&[("sp-s2.sp1", crc_of("sp-s2.sp1")), ("000-lo.lo", 1)]),
        )
        .unwrap();
        std::fs::write(
            dir.join("bios/fbneo/neogeo.zip"),
            zip_bytes(&[("uni-bios_4_0.rom", crc_of("uni-bios_4_0.rom"))]),
        )
        .unwrap();
        let found = read_in(&dir, None);
        assert_eq!(
            offered(&found.offers, "neogeo"),
            ["DIPSWITCH", "MVS_EUR", "UNIBIOS"]
        );
        assert_eq!(offered(&found.offers, "arcade"), ["DIPSWITCH", "UNIBIOS"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The core decides by the CRC-32: a right CRC under another name
    /// counts, and a right name with a wrong CRC does not.
    #[test]
    fn the_crc_of_an_entry_decides_and_its_name_does_not() {
        let dir = temp("crc");
        std::fs::write(
            dir.join("roms/neogeo/neogeo.zip"),
            zip_bytes(&[
                ("renamed.bin", crc_of("neo-po.bin")),
                ("uni-bios_4_0.rom", crc_of("uni-bios_4_0.rom") ^ 1),
            ]),
        )
        .unwrap();
        let found = read_in(&dir, None);
        assert_eq!(offered(&found.offers, "neogeo"), ["DIPSWITCH", "AES_JAP"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A game run reads the folder of the game, and the archives of the
    /// set and of its parent beside `neogeo.zip`.
    #[test]
    fn a_game_run_reads_the_folder_of_the_game_and_the_archives_of_the_set() {
        let dir = temp("game");
        std::fs::create_dir_all(dir.join("roms/arcade/neo")).unwrap();
        std::fs::write(
            dir.join("roms/arcade/neo/neogeo.zip"),
            zip_bytes(&[("neo-po.bin", crc_of("neo-po.bin"))]),
        )
        .unwrap();
        std::fs::write(
            dir.join("roms/arcade/neo/clone.zip"),
            zip_bytes(&[("sp-s3.sp1", crc_of("sp-s3.sp1"))]),
        )
        .unwrap();
        std::fs::write(
            dir.join("bios/parent.zip"),
            zip_bytes(&[("vs-bios.rom", crc_of("vs-bios.rom"))]),
        )
        .unwrap();
        std::fs::write(
            dir.join("roms/arcade/other.zip"),
            zip_bytes(&[("sp-e.sp1", crc_of("sp-e.sp1"))]),
        )
        .unwrap();
        let game = GameSets {
            system: "arcade".to_owned(),
            file: dir.join("roms/arcade/neo/clone.zip"),
            archives: vec!["clone.zip".to_owned(), "parent.zip".to_owned()],
        };
        let found = read_in(&dir, Some(&game));
        assert_eq!(
            offered(&found.offers, "arcade"),
            ["DIPSWITCH", "MVS_EUR", "MVS_JAP", "AES_JAP"]
        );
        assert_eq!(offered(&found.offers, "neogeo"), ["DIPSWITCH"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
