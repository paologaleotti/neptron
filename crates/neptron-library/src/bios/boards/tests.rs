use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use super::*;
use crate::arcade::{IndexSource, SetRecord};
use crate::index::{Game, SystemGames};
use crate::test_dir::TestDir;

/// A Flycast index of invented games, with BIOS sets of the core's names.
fn flycast() -> ArcadeIndex {
    let bios = |name: &str| {
        let mut set = SetRecord::new(name.to_owned(), name.to_owned());
        set.flags.bios = true;
        set.board = name.to_owned();
        set
    };
    let game = |name: &str, board: &str, parent: Option<&str>| {
        let mut set = SetRecord::new(name.to_owned(), format!("Title of {name}"));
        set.parent = parent.map(str::to_owned);
        set.romof = parent.map(str::to_owned);
        set.board = board.to_owned();
        set
    };
    let source = IndexSource {
        core: "flycast".to_owned(),
        ..IndexSource::default()
    };
    ArcadeIndex::from_sets(
        source,
        vec![
            bios("naomi"),
            bios("naomi2"),
            bios("naomidev"),
            bios("awbios"),
            game("starbeam", "naomi", None),
            game("devkit", "naomidev", None),
            game("starbeamj", "naomi2", Some("starbeam")),
            game("tidepool", "naomi", None),
            game("windmill", "awbios", None),
        ],
    )
    .expect("the test index")
}

fn catalog() -> Catalog {
    Catalog::builtin().expect("the built-in definitions are valid")
}

fn games(system: &str, paths: &[&str]) -> SystemGames {
    let games = paths
        .iter()
        .map(|path| Game::new((*path).to_owned(), (*path).to_owned()))
        .collect();
    SystemGames::new(system.to_owned(), games)
}

/// The name of the BIOS set that `stem` needs.
fn need<'a>(index: &'a ArcadeIndex, stem: &str) -> Option<&'a str> {
    needed_set(index, stem).map(|bios| bios.name.as_str())
}

fn folder(folder: &str, games: usize) -> SetFolder {
    SetFolder {
        folder: folder.to_owned(),
        games,
        found: false,
    }
}

#[test]
fn a_game_needs_the_bios_set_of_its_board() {
    let index = flycast();
    assert_eq!(need(&index, "starbeam"), Some("naomi"));
    assert_eq!(need(&index, "windmill"), Some("awbios"));
    assert_eq!(
        need(&index, "starbeamj"),
        Some("naomi2"),
        "a clone takes its own board, not the BIOS of its parent"
    );
    assert_eq!(need(&index, "STARBEAM"), Some("naomi"), "case");
}

#[test]
fn three_bios_sets_have_the_archive_of_naomi() {
    let index = flycast();
    assert_eq!(need(&index, "devkit"), Some("naomidev"));
    assert_eq!(archive_name("naomidev"), "naomi");
    assert_eq!(archive_name("naomi-jp-d"), "naomi");
    assert_eq!(archive_name("naomi-ko-h"), "naomi");
    assert_eq!(archive_name("naomi2"), "naomi2");
    assert_eq!(archive_name("awbios"), "awbios");
    let list = Index::from_systems(vec![games(
        "naomi",
        &["naomi/devkit.zip", "naomi/starbeam.zip"],
    )]);
    let needs = board_needs(&catalog(), &list, &flycast());
    assert_eq!(needs.len(), 1, "{needs:?}");
    assert_eq!(needs[0].file(), "naomi.zip");
    assert_eq!(needs[0].games(), 2);
}

#[test]
fn the_places_follow_the_order_of_the_core() {
    let places = archive_places(Path::new("/s/naomi/dc"), Path::new("/r/naomi"), "naomi");
    assert_eq!(
        places,
        [
            PathBuf::from("/s/naomi/dc/naomi.zip"),
            PathBuf::from("/r/naomi/naomi.zip"),
            PathBuf::from("/s/naomi/dc/naomi.7z"),
            PathBuf::from("/r/naomi/naomi.7z"),
        ]
    );
}

#[test]
fn only_a_list_with_a_naomi_or_atomiswave_game_has_board_games() {
    let catalog = catalog();
    assert!(!has_board_games(&catalog, &Index::new(), "flycast"));
    let disc = Index::from_systems(vec![games("dreamcast", &["dreamcast/a.chd"])]);
    assert!(!has_board_games(&catalog, &disc, "flycast"));
    let arcade = Index::from_systems(vec![games("arcade", &["arcade/a.zip"])]);
    assert!(!has_board_games(&catalog, &arcade, "flycast"));
    let naomi = Index::from_systems(vec![games("atomiswave", &["aw/windmill.zip"])]);
    assert!(has_board_games(&catalog, &naomi, "flycast"));
    assert!(!has_board_games(&catalog, &naomi, "fbneo"));
}

#[test]
fn a_bios_set_and_an_unknown_set_need_nothing() {
    let index = flycast();
    assert_eq!(need(&index, "naomi"), None);
    assert_eq!(need(&index, "no-such-set"), None);
}

#[test]
fn a_board_that_is_no_bios_set_falls_back_to_the_romof_chain() {
    let mut bios = SetRecord::new("sysbios".to_owned(), "System".to_owned());
    bios.flags.bios = true;
    let mut parent = SetRecord::new("rocket".to_owned(), "Rocket".to_owned());
    parent.romof = Some("sysbios".to_owned());
    parent.board = "maker/d_rocket.cpp".to_owned();
    let mut clone = SetRecord::new("rocketa".to_owned(), "Rocket".to_owned());
    clone.parent = Some("rocket".to_owned());
    clone.romof = Some("rocket".to_owned());
    clone.board = "maker/d_rocket.cpp".to_owned();
    let mut alone = SetRecord::new("pebble".to_owned(), "Pebble".to_owned());
    alone.board = "maker/d_pebble.cpp".to_owned();
    let index = ArcadeIndex::from_sets(IndexSource::default(), vec![bios, parent, clone, alone])
        .expect("the test index");
    assert_eq!(need(&index, "rocket"), Some("sysbios"));
    assert_eq!(need(&index, "rocketa"), Some("sysbios"));
    assert_eq!(need(&index, "pebble"), None);
}

#[test]
fn the_needs_are_by_system_then_set_then_folder() {
    let index = Index::from_systems(vec![
        games("atomiswave", &["aw/windmill.zip", "aw/unknown.zip"]),
        games(
            "naomi",
            &[
                "naomi/starbeam.zip",
                "naomi/tidepool.zip",
                "naomi/shmups/starbeam.zip",
                "naomi2/starbeamj.zip",
            ],
        ),
        games("dreamcast", &["dreamcast/starbeam.chd"]),
        games("arcade", &["arcade/starbeam.zip"]),
    ]);
    let needs = board_needs(&catalog(), &index, &flycast());
    assert_eq!(
        needs,
        [
            BoardBios {
                system: "naomi".to_owned(),
                name: "Naomi".to_owned(),
                set: "naomi".to_owned(),
                folders: vec![folder("naomi", 2), folder("naomi/shmups", 1)],
            },
            BoardBios {
                system: "naomi".to_owned(),
                name: "Naomi".to_owned(),
                set: "naomi2".to_owned(),
                folders: vec![folder("naomi2", 1)],
            },
            BoardBios {
                system: "atomiswave".to_owned(),
                name: "Atomiswave".to_owned(),
                set: "awbios".to_owned(),
                folders: vec![folder("aw", 1)],
            },
        ],
        "the catalog order, not the index order; no Dreamcast disc and no game of another core"
    );
    assert_eq!(needs[0].games(), 3);
    assert_eq!(needs[0].file(), "naomi.zip");
}

#[test]
fn a_clone_folded_under_its_parent_still_needs_its_set() {
    let clone = Game::new("Starbeam J".to_owned(), "naomi/starbeamj.zip".to_owned())
        .with_parent(Some("starbeam".to_owned()));
    let parent = Game::new("Starbeam".to_owned(), "naomi/starbeam.zip".to_owned());
    let index = Index::from_systems(vec![SystemGames::new(
        "naomi".to_owned(),
        vec![parent, clone],
    )]);
    let sets: Vec<String> = board_needs(&catalog(), &index, &flycast())
        .into_iter()
        .map(|b| b.set)
        .collect();
    assert_eq!(sets, ["naomi", "naomi2"]);
}

#[test]
fn an_index_of_another_core_gives_no_need() {
    let index = Index::from_systems(vec![games("naomi", &["naomi/starbeam.zip"])]);
    let mut other = flycast();
    other.source.core = "fbneo".to_owned();
    assert!(board_needs(&catalog(), &index, &other).is_empty());
    assert!(board_needs(&catalog(), &Index::new(), &flycast()).is_empty());
}

#[test]
fn a_zip_counts_only_in_the_folder_of_the_game() {
    let dir = TestDir::new("boards-found");
    dir.file("naomi/naomi.zip");
    dir.dir("naomi/shmups");
    dir.file("bios/naomi.zip");
    let needs = vec![BoardBios {
        system: "naomi".to_owned(),
        name: "Naomi".to_owned(),
        set: "naomi".to_owned(),
        folders: vec![folder("naomi", 2), folder("naomi/shmups", 1)],
    }];
    let survey = locate(
        dir.path(),
        &dir.path().join("system"),
        needs,
        &AtomicBool::new(false),
    );
    assert!(survey.unreadable.is_empty(), "{:?}", survey.unreadable);
    let board = &survey.boards[0];
    assert!(board.folders[0].found);
    assert!(!board.folders[1].found);
    assert!(!board.is_found());
    assert_eq!(board.first_missing(), Some("naomi/shmups"));
}

#[test]
fn a_zip_in_every_folder_is_found() {
    let dir = TestDir::new("boards-every");
    dir.file("naomi/naomi.zip");
    dir.file("naomi/shmups/naomi.zip");
    let needs = vec![BoardBios {
        system: "naomi".to_owned(),
        name: "Naomi".to_owned(),
        set: "naomi".to_owned(),
        folders: vec![folder("naomi", 2), folder("naomi/shmups", 1)],
    }];
    let survey = locate(
        dir.path(),
        &dir.path().join("system"),
        needs,
        &AtomicBool::new(false),
    );
    assert!(survey.boards[0].is_found());
    assert_eq!(survey.boards[0].first_missing(), None);
}

#[test]
fn a_7z_archive_and_an_archive_in_the_dc_folder_count() {
    let dir = TestDir::new("boards-places");
    dir.file("system/naomi/dc/naomi.zip");
    dir.file("aw/awbios.7z");
    dir.dir("naomi");
    let needs = vec![
        BoardBios {
            system: "naomi".to_owned(),
            name: "Naomi".to_owned(),
            set: "naomi".to_owned(),
            folders: vec![folder("naomi", 1)],
        },
        BoardBios {
            system: "atomiswave".to_owned(),
            name: "Atomiswave".to_owned(),
            set: "awbios".to_owned(),
            folders: vec![folder("aw", 1)],
        },
    ];
    let survey = locate(
        dir.path(),
        &dir.path().join("system"),
        needs,
        &AtomicBool::new(false),
    );
    assert!(survey.unreadable.is_empty(), "{:?}", survey.unreadable);
    assert!(survey.boards[0].is_found(), "the zip in the dc folder");
    assert!(survey.boards[1].is_found(), "the 7z next to the game");
}

#[test]
fn a_folder_with_the_name_of_the_zip_is_not_a_zip() {
    let dir = TestDir::new("boards-dir");
    dir.dir("naomi/naomi.zip");
    assert_eq!(stat_file(&dir.path().join("naomi/naomi.zip")), Stat::Absent);
    assert_eq!(
        stat_file(&dir.path().join("missing/naomi.zip")),
        Stat::Absent
    );
}

#[test]
fn a_game_folder_that_is_a_file_is_an_error_and_not_found() {
    let dir = TestDir::new("boards-not-dir");
    dir.file("naomi");
    let needs = vec![BoardBios {
        system: "naomi".to_owned(),
        name: "Naomi".to_owned(),
        set: "naomi".to_owned(),
        folders: vec![folder("naomi", 1)],
    }];
    let survey = locate(
        dir.path(),
        &dir.path().join("system"),
        needs,
        &AtomicBool::new(false),
    );
    assert!(!survey.boards[0].is_found());
    assert_eq!(
        survey.unreadable.len(),
        2,
        "the zip and the 7z: {:?}",
        survey.unreadable
    );
    assert!(
        survey.unreadable[0].contains("naomi.zip"),
        "{:?}",
        survey.unreadable
    );
    assert!(matches!(
        stat_file(&dir.path().join("naomi/naomi.zip")),
        Stat::Failed { .. }
    ));
}

#[cfg(unix)]
#[test]
fn a_link_to_a_zip_counts_as_the_core_opens_it() {
    let dir = TestDir::new("boards-link");
    let target = dir.file("store/naomi.zip");
    dir.dir("naomi");
    std::os::unix::fs::symlink(&target, dir.path().join("naomi/naomi.zip")).unwrap();
    assert_eq!(stat_file(&dir.path().join("naomi/naomi.zip")), Stat::Found);
}

#[test]
fn a_cancelled_survey_finds_nothing() {
    let dir = TestDir::new("boards-cancel");
    dir.file("naomi/naomi.zip");
    let needs = vec![BoardBios {
        system: "naomi".to_owned(),
        name: "Naomi".to_owned(),
        set: "naomi".to_owned(),
        folders: vec![folder("naomi", 1)],
    }];
    let survey = locate(
        dir.path(),
        &dir.path().join("system"),
        needs.clone(),
        &AtomicBool::new(true),
    );
    assert_eq!(survey.boards, needs);
}

#[test]
fn a_survey_keeps_the_boards_and_their_unreadable_paths() {
    let mut survey = crate::bios::BiosSurvey::default();
    survey.unreadable.push("bios: denied".to_owned());
    assert!(survey.boards().is_empty());
    let board = BoardBios {
        system: "naomi".to_owned(),
        name: "Naomi".to_owned(),
        set: "naomi".to_owned(),
        folders: vec![folder("naomi", 1)],
    };
    let survey = survey.with_boards(BoardSurvey {
        boards: vec![board.clone()],
        unreadable: vec!["naomi: denied".to_owned()],
    });
    assert_eq!(survey.boards(), [board]);
    assert_eq!(survey.unreadable, ["bios: denied", "naomi: denied"]);
}
