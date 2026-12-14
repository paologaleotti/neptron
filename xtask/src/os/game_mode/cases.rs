//! The case table, the search of the set files, and the plan of a run.

use std::path::{Path, PathBuf};

use super::super::{Arch, OsError};

/// The cases, in run order.
pub const CASES: [GameCase; 7] = [
    GameCase {
        id: "neogeo-mslugx",
        system: "neogeo",
        game: "mslugx.zip",
        alternatives: &[],
        others: &[Need::rom("neogeo.zip")],
        frame: ARCADE_FRAME,
        screens: &[
            (Arch::Aarch64, "neogeo-generic_15"),
            (Arch::X86_64, "neogeo-generic_15"),
        ],
    },
    GameCase {
        id: "arcade-mslugx",
        system: "arcade",
        game: "mslugx.zip",
        alternatives: &[],
        others: &[Need::rom("neogeo.zip")],
        frame: ARCADE_FRAME,
        screens: &[
            (Arch::Aarch64, "neogeo_in_arcade-generic_15"),
            (Arch::X86_64, "neogeo_in_arcade-generic_15"),
        ],
    },
    GameCase {
        id: "arcade-ddonpach",
        system: "arcade",
        game: "ddonpach.zip",
        alternatives: &[],
        others: &[],
        frame: ARCADE_FRAME,
        screens: &[
            (Arch::Aarch64, "ddonpach-generic_15-auto"),
            (Arch::X86_64, "ddonpach-generic_15-auto"),
        ],
    },
    GameCase {
        id: "psx-rtype-delta",
        system: "psx",
        game: "R-Type Delta (USA).cue",
        alternatives: &[],
        others: &[
            Need::rom("R-Type Delta (USA).bin"),
            Need::bios("SCPH1001.BIN"),
        ],
        frame: DISC_FRAME,
        // The aarch64 guest runs PCSX ReARMed and the x86_64 guest runs
        // Beetle PSX HW, and the two cores report different rates.
        screens: &[
            (Arch::Aarch64, "ps1_320_pcsx-generic_15"),
            (Arch::X86_64, "ps1_320-generic_15"),
        ],
    },
    // FinalBurn Neo declares this set 304 pixels wide (`d_neogeo.cpp`), so
    // its picture is the one of every 304-pixel Neo Geo game.
    GameCase {
        id: "neogeo-shocktro",
        system: "neogeo",
        game: "shocktro.zip",
        alternatives: &[],
        others: &[Need::rom("neogeo.zip")],
        frame: ARCADE_FRAME,
        screens: &[
            (Arch::Aarch64, "neogeo-generic_15"),
            (Arch::X86_64, "neogeo-generic_15"),
        ],
    },
    // Sets that FinalBurn Neo declares 320 pixels wide (`d_neogeo.cpp`):
    // the first one in the folder runs.
    GameCase {
        id: "neogeo-320",
        system: "neogeo",
        game: "garou.zip",
        alternatives: &["samsho.zip", "lastblad.zip", "pulstar.zip"],
        others: &[Need::rom("neogeo.zip")],
        frame: ARCADE_FRAME,
        screens: &[
            (Arch::Aarch64, "neogeo_320-generic_15"),
            (Arch::X86_64, "neogeo_320-generic_15"),
        ],
    },
    // FinalBurn Neo opens the disk image as `<set>/<disk>.chd` in the
    // folder of the set (`burn_hdd.cpp`).
    GameCase {
        id: "arcade-kinst",
        system: "arcade",
        game: "kinst.zip",
        alternatives: &[],
        others: &[Need::rom_in("kinst", "kinst.chd")],
        frame: ARCADE_FRAME,
        screens: &[
            (Arch::Aarch64, "kinst-generic_15"),
            (Arch::X86_64, "kinst-generic_15"),
        ],
    },
];

/// The frame of an arcade game at which the mode is read: two seconds of
/// the game, past the geometry that a core sets in its first frames.
pub const ARCADE_FRAME: u32 = 120;
/// The frame of a disc game at which the mode is read: the console logo
/// shows first, and the software renderer of the guest runs a few frames
/// a second.
pub const DISC_FRAME: u32 = 300;

/// One game launch to check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameCase {
    /// The name of the case.
    pub id: &'static str,
    /// The system id, which is also its ROM folder.
    pub system: &'static str,
    /// The file name of the game in the ROM folder of the system.
    pub game: &'static str,
    /// Other games that check the same thing, in order. When `game` is not
    /// in the folder, the first of them that is runs in its place.
    pub alternatives: &'static [&'static str],
    /// Every other file the game needs.
    pub others: &'static [Need],
    /// The frame of the game at which the mode is read.
    pub frame: u32,
    /// For each guest, the stored case of the screen simulator that gives
    /// the expected mode. A guest with no entry has no screen case.
    pub screens: &'static [(Arch, &'static str)],
}

impl GameCase {
    /// The game path under the ROM folder, as the relaunch file names it.
    pub fn rom_path(&self) -> String {
        format!("{}/{}", self.system, self.game)
    }

    /// The stored case of the screen simulator for the guest `arch`.
    pub fn screen_case(&self, arch: Arch) -> Option<&'static str> {
        self.screens
            .iter()
            .find(|(a, _)| *a == arch)
            .map(|(_, name)| *name)
    }

    /// Every file of the case, the game first.
    pub fn needs(&self) -> Vec<Need> {
        std::iter::once(Need::rom(self.game))
            .chain(self.others.iter().copied())
            .collect()
    }
}

/// A file that a case needs, by name, and its place in the guest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Need {
    /// The file name.
    pub file: &'static str,
    /// Where the guest finds it.
    pub place: Place,
}

impl Need {
    /// A file of the ROM folder of the system of the case.
    pub const fn rom(file: &'static str) -> Self {
        Self {
            file,
            place: Place::Roms,
        }
    }

    /// A file of the folder `folder` inside the ROM folder of the system
    /// of the case: the disk image of an arcade set.
    pub const fn rom_in(folder: &'static str, file: &'static str) -> Self {
        Self {
            file,
            place: Place::RomFolder(folder),
        }
    }

    /// A file of the BIOS folder.
    pub const fn bios(file: &'static str) -> Self {
        Self {
            file,
            place: Place::Bios,
        }
    }
}

/// Where a file of a case goes in the guest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// `/share/roms/<system>/`.
    Roms,
    /// `/share/roms/<system>/<folder>/`.
    RomFolder(&'static str),
    /// `/share/bios/`.
    Bios,
}

/// A case of a run: it runs with its files, or it is skipped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Planned {
    /// Every file is there.
    Run {
        /// The case.
        case: GameCase,
        /// The stored case of the screen simulator for the guest.
        screen_case: &'static str,
        /// Each file of the case with its path in the sets folder.
        files: Vec<(Need, PathBuf)>,
    },
    /// The case does not run.
    Skip {
        /// The case.
        case: GameCase,
        /// Why, for the summary.
        reason: String,
    },
}

/// The cases of `ids`, in the order of [`CASES`]; every case with no id.
///
/// # Errors
///
/// [`OsError::Usage`] for an id that is not a case.
pub fn select(ids: &[String]) -> Result<Vec<GameCase>, OsError> {
    if let Some(unknown) = ids.iter().find(|id| !CASES.iter().any(|c| c.id == *id)) {
        let known: Vec<&str> = CASES.iter().map(|c| c.id).collect();
        return Err(OsError::Usage(format!(
            "unknown case {unknown:?}; the cases are {}",
            known.join(", ")
        )));
    }
    Ok(CASES
        .into_iter()
        .filter(|c| ids.is_empty() || ids.iter().any(|id| id == c.id))
        .collect())
}

/// The plan of `cases` on the guest `arch` with the sets folder `sets`: a
/// case runs when it has a screen case for the guest and each of its files
/// is in the folder. Else it is skipped with the reason: no screen case for
/// the guest, or the names of the files that are missing. With no folder,
/// or a folder that does not exist, every case is skipped.
///
/// # Errors
///
/// [`OsError::Io`] when the folder cannot be read.
pub fn plan(cases: &[GameCase], arch: Arch, sets: Option<&Path>) -> Result<Vec<Planned>, OsError> {
    let Some(sets) = sets.filter(|dir| dir.is_dir()) else {
        let reason = match sets {
            Some(dir) => format!("the sets folder {} does not exist", dir.display()),
            None => "no sets folder (--sets DIR or NEPTRON_GAME_SETS)".to_owned(),
        };
        return Ok(cases
            .iter()
            .map(|&case| Planned::Skip {
                case,
                reason: reason.clone(),
            })
            .collect());
    };
    let mut out = Vec::new();
    for &case in cases {
        let Some(screen_case) = case.screen_case(arch) else {
            out.push(Planned::Skip {
                case,
                reason: format!("no screen case for the {} guest", arch.name()),
            });
            continue;
        };
        let mut present = None;
        for game in std::iter::once(case.game).chain(case.alternatives.iter().copied()) {
            if find_file(sets, game)?.is_some() {
                present = Some(game);
                break;
            }
        }
        let case = GameCase {
            game: present.unwrap_or(case.game),
            ..case
        };
        let mut files = Vec::new();
        let mut missing = Vec::new();
        let mut no_game = false;
        for need in case.needs() {
            match find_file(sets, need.file)? {
                Some(path) => files.push((need, path)),
                None if need.file == case.game && !case.alternatives.is_empty() => no_game = true,
                None => missing.push(need.file.to_owned()),
            }
        }
        let mut reason = missing.join(", ");
        if no_game {
            let all: Vec<&str> = std::iter::once(case.game)
                .chain(case.alternatives.iter().copied())
                .collect();
            let games = format!("one game of {}", all.join(", "));
            reason = if reason.is_empty() {
                games
            } else {
                format!("{reason} and {games}")
            };
        }
        out.push(if reason.is_empty() {
            Planned::Run {
                case,
                screen_case,
                files,
            }
        } else {
            Planned::Skip {
                case,
                reason: format!("missing {reason}"),
            }
        });
    }
    Ok(out)
}

/// The file `name` in `sets`, else in a folder directly inside it, the
/// folders in the order of their names. The search goes no deeper.
///
/// # Errors
///
/// [`OsError::Io`] when a folder cannot be read.
pub fn find_file(sets: &Path, name: &str) -> Result<Option<PathBuf>, OsError> {
    let here = sets.join(name);
    if here.is_file() {
        return Ok(Some(here));
    }
    let io = |source| OsError::Io {
        path: sets.to_path_buf(),
        source,
    };
    let mut folders = Vec::new();
    for entry in std::fs::read_dir(sets).map_err(io)? {
        let path = entry.map_err(io)?.path();
        if path.is_dir() {
            folders.push(path);
        }
    }
    folders.sort();
    Ok(folders
        .into_iter()
        .map(|folder| folder.join(name))
        .find(|path| path.is_file()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "xtask-game-mode-cases-{}-{name}",
            std::process::id()
        ));
        // A folder left by an earlier run that stopped; it may not exist.
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn touch(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"x").unwrap();
    }

    #[test]
    fn the_ids_are_unique_and_every_file_is_a_plain_name() {
        for (i, case) in CASES.iter().enumerate() {
            assert!(
                CASES[..i].iter().all(|c| c.id != case.id),
                "{} twice",
                case.id
            );
            let plain = |name: &str| {
                !name.is_empty() && !name.contains(['/', '\\', '\0']) && name != "." && name != ".."
            };
            for need in case.needs() {
                assert!(plain(need.file), "{}: {:?}", case.id, need.file);
                if let Place::RomFolder(folder) = need.place {
                    assert!(plain(folder), "{}: {folder:?}", case.id);
                }
            }
            assert!(case.frame > 0, "{}", case.id);
        }
    }

    #[test]
    fn the_cases_are_neo_geo_from_both_folders_an_arcade_fall_back_a_disc_and_two_widths() {
        let ids: Vec<&str> = CASES.iter().map(|c| c.id).collect();
        assert_eq!(
            ids,
            [
                "neogeo-mslugx",
                "arcade-mslugx",
                "arcade-ddonpach",
                "psx-rtype-delta",
                "neogeo-shocktro",
                "neogeo-320",
                "arcade-kinst",
            ]
        );
        assert_eq!(
            CASES[4].screen_case(Arch::X86_64),
            Some("neogeo-generic_15")
        );
        assert_eq!(
            CASES[5].screen_case(Arch::X86_64),
            Some("neogeo_320-generic_15")
        );
        assert_eq!(
            CASES[6].needs(),
            [Need::rom("kinst.zip"), Need::rom_in("kinst", "kinst.chd")]
        );
        assert_eq!(CASES[0].game, CASES[1].game);
        assert_eq!(CASES[1].rom_path(), "arcade/mslugx.zip");
        assert_eq!(
            CASES[3].needs(),
            [
                Need::rom("R-Type Delta (USA).cue"),
                Need::rom("R-Type Delta (USA).bin"),
                Need::bios("SCPH1001.BIN"),
            ]
        );
    }

    #[test]
    fn a_file_is_found_in_the_folder_then_one_level_down_in_name_order() {
        let dir = temp("find");
        touch(&dir.join("b").join("game.zip"));
        touch(&dir.join("a").join("game.zip"));
        touch(&dir.join("a").join("deep").join("bios.bin"));
        assert_eq!(
            find_file(&dir, "game.zip").unwrap(),
            Some(dir.join("a").join("game.zip"))
        );
        touch(&dir.join("game.zip"));
        assert_eq!(
            find_file(&dir, "game.zip").unwrap(),
            Some(dir.join("game.zip"))
        );
        assert_eq!(find_file(&dir, "bios.bin").unwrap(), None);
        assert_eq!(find_file(&dir, "other.zip").unwrap(), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_case_with_a_missing_file_is_skipped_with_its_names() {
        let dir = temp("plan");
        touch(&dir.join("mslugx.zip"));
        touch(&dir.join("ddonpach.zip"));
        let cases = select(&[]).unwrap();
        let planned = plan(&cases, Arch::Aarch64, Some(&dir)).unwrap();
        let reasons: Vec<(&str, Option<&str>)> = planned
            .iter()
            .map(|p| match p {
                Planned::Run { case, .. } => (case.id, None),
                Planned::Skip { case, reason } => (case.id, Some(reason.as_str())),
            })
            .collect();
        assert_eq!(
            reasons,
            [
                ("neogeo-mslugx", Some("missing neogeo.zip")),
                ("arcade-mslugx", Some("missing neogeo.zip")),
                ("arcade-ddonpach", None),
                (
                    "psx-rtype-delta",
                    Some("missing R-Type Delta (USA).cue, R-Type Delta (USA).bin, SCPH1001.BIN")
                ),
                ("neogeo-shocktro", Some("missing shocktro.zip, neogeo.zip")),
                (
                    "neogeo-320",
                    Some(
                        "missing neogeo.zip and one game of garou.zip, samsho.zip, lastblad.zip, pulstar.zip"
                    )
                ),
                ("arcade-kinst", Some("missing kinst.zip, kinst.chd")),
            ]
        );
        let Planned::Run {
            screen_case, files, ..
        } = &planned[2]
        else {
            panic!("{planned:?}");
        };
        assert_eq!(*screen_case, "ddonpach-generic_15-auto");
        assert_eq!(
            files,
            &[(Need::rom("ddonpach.zip"), dir.join("ddonpach.zip"))]
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_first_alternative_in_the_folder_runs_in_place_of_the_game() {
        let dir = temp("alternatives");
        touch(&dir.join("neogeo.zip"));
        touch(&dir.join("pulstar.zip"));
        let wide = CASES[5];
        let planned = plan(&[wide], Arch::Aarch64, Some(&dir)).unwrap();
        let [Planned::Run { case, files, .. }] = planned.as_slice() else {
            panic!("{planned:?}");
        };
        assert_eq!(case.game, "pulstar.zip");
        assert_eq!(case.rom_path(), "neogeo/pulstar.zip");
        assert_eq!(
            files[0],
            (Need::rom("pulstar.zip"), dir.join("pulstar.zip"))
        );
        touch(&dir.join("samsho.zip"));
        let planned = plan(&[wide], Arch::Aarch64, Some(&dir)).unwrap();
        let [Planned::Run { case, .. }] = planned.as_slice() else {
            panic!("{planned:?}");
        };
        assert_eq!(case.game, "samsho.zip", "the order of the list decides");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn with_no_sets_folder_every_case_is_skipped() {
        let cases = select(&[]).unwrap();
        for sets in [None, Some(Path::new("/no/such/neptron/sets"))] {
            let planned = plan(&cases, Arch::Aarch64, sets).unwrap();
            assert_eq!(planned.len(), CASES.len());
            assert!(
                planned.iter().all(|p| matches!(p, Planned::Skip { .. })),
                "{planned:?}"
            );
        }
    }

    #[test]
    fn each_guest_gets_the_screen_case_of_its_core() {
        let psx = CASES[3];
        assert_eq!(
            psx.screen_case(Arch::Aarch64),
            Some("ps1_320_pcsx-generic_15")
        );
        assert_eq!(psx.screen_case(Arch::X86_64), Some("ps1_320-generic_15"));
        for case in CASES {
            for arch in [Arch::Aarch64, Arch::X86_64] {
                assert!(case.screen_case(arch).is_some(), "{} {arch:?}", case.id);
            }
        }
    }

    #[test]
    fn a_case_with_no_screen_case_for_the_guest_is_skipped_with_the_reason() {
        let dir = temp("guest");
        touch(&dir.join("ddonpach.zip"));
        let only_arm = GameCase {
            screens: &[(Arch::Aarch64, "ddonpach-generic_15-auto")],
            ..CASES[2]
        };
        let on_x86 = plan(&[only_arm], Arch::X86_64, Some(&dir)).unwrap();
        assert_eq!(
            on_x86,
            [Planned::Skip {
                case: only_arm,
                reason: "no screen case for the x86_64 guest".to_owned(),
            }]
        );
        let on_arm = plan(&[only_arm], Arch::Aarch64, Some(&dir)).unwrap();
        assert!(
            matches!(
                on_arm.as_slice(),
                [Planned::Run {
                    screen_case: "ddonpach-generic_15-auto",
                    ..
                }]
            ),
            "{on_arm:?}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_case_id_selects_and_an_unknown_id_is_refused() {
        let one = select(&["arcade-ddonpach".to_owned()]).unwrap();
        assert_eq!(one, [CASES[2]]);
        let err = select(&["mslugx".to_owned()]).unwrap_err();
        assert!(err.to_string().contains("unknown case \"mslugx\""), "{err}");
        assert!(err.to_string().contains("neogeo-mslugx"), "{err}");
    }
}
