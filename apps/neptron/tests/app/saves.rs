//! The per-game files of games in folders: two games of one name in two
//! folders keep two saves and two settings files, and a game in a folder
//! takes the flat files of the earlier layout only when no game of its
//! name is at the top of the system folder.

use neptron::NextRun;
use neptron::relaunch::GameRef;
use neptron_session::saves::WriteRecord;
use neptron_ui::snapshot::NoticeKind;

use crate::rig::{Rig, in_children, test_name};

/// The settings file of `game`, a key below `games/nes`, with the picture
/// style `style`.
fn game_style(rig: &Rig, key: &str, style: &str) {
    let path = rig.paths.config().join(format!("games/nes/{key}.toml"));
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("the folder");
    std::fs::write(
        &path,
        format!("schema_version = 1\n\n[display]\nstyle = \"{style}\"\n"),
    )
    .expect("the settings file");
}

fn rom(rig: &Rig, path: &str) {
    let path = rig.paths.roms().join(path);
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("the folder");
    std::fs::write(path, b"test core content").expect("a game");
}

fn save(rig: &Rig, key: &str) -> Option<Vec<u8>> {
    std::fs::read(rig.paths.saves("nes").join(format!("{key}.srm"))).ok()
}

/// Plays the game at `path` until the core wrote its save RAM (byte 0 is
/// 7), then ends the run, which writes the save. Gives the game key and
/// the picture style of the run.
fn play(rig: &mut Rig, path: &str) -> (String, String) {
    rig.boot(Some(NextRun {
        pads: Vec::new(),
        game: Some(GameRef {
            system: "nes".to_owned(),
            path: path.to_owned(),
        }),
        notice: None,
    }));
    assert!(rig.shell().in_game(), "{path}");
    assert!(rig.pulse.in_game(), "the watchdog watches the game");
    rig.frames(400);
    let key = rig.shell().config().context().expect("a game").game.clone();
    let style = rig.shell().config().text("display.style");
    rig.finish();
    assert!(
        !rig.pulse.in_game(),
        "the last save flush of a run that ends in a game runs with the watchdog disarmed"
    );
    (key, style)
}

#[test]
#[ignore = "tier 2"]
fn games_of_one_name_in_two_folders_keep_their_own_files() {
    let name = test_name(
        module_path!(),
        "games_of_one_name_in_two_folders_keep_their_own_files",
    );
    in_children(&name, 3, |dir, stage| {
        let mut rig = Rig::new(dir);
        // `nes/Test Game.nes` is at the top; its flat files are its own.
        let flat = [9_u8; 64];
        if stage == 0 {
            rom(&rig, "nes/hacks/Test Game.nes");
            rom(&rig, "nes/translations/fr/Test Game.nes");
            game_style(&rig, "Test Game", "2x");
            game_style(&rig, "hacks/Test Game", "4x");
            std::fs::create_dir_all(rig.paths.saves("nes")).expect("the save folder");
            std::fs::write(rig.paths.saves("nes").join("Test Game.srm"), flat).expect("save");
        }
        match stage {
            0 => {
                let (key, style) = play(&mut rig, "nes/hacks/Test Game.nes");
                assert_eq!(key, "hacks/Test Game");
                assert_eq!(style, "4x", "the settings file of the folder");
                let own = save(&rig, "hacks/Test Game").expect("its own save");
                assert_eq!(own[..2], [7, 0], "not a copy of the flat save");
            }
            1 => {
                let (key, style) = play(&mut rig, "nes/translations/fr/Test Game.nes");
                assert_eq!(key, "translations/fr/Test Game");
                assert!(style != "4x" && style != "2x", "no file: {style}");
                assert!(
                    !rig.paths
                        .config()
                        .join("games/nes/translations/fr/Test Game.toml")
                        .exists(),
                    "the flat settings of the game on top are not copied"
                );
                let own = save(&rig, "translations/fr/Test Game").expect("its own save");
                assert_eq!(own[..2], [7, 0]);
            }
            _ => {
                let (key, style) = play(&mut rig, "nes/Test Game.nes");
                assert_eq!(key, "Test Game");
                assert_eq!(style, "2x");
                let top = save(&rig, "Test Game").expect("the flat save");
                assert_eq!(top[..2], [7, 9], "the game on top loads its flat save");
                let hack = save(&rig, "hacks/Test Game").expect("the save of stage 0");
                assert_eq!(hack[..2], [7, 0], "untouched by the others");
            }
        }
    });
}

/// A game that sat in a folder before the files followed the folders: its
/// flat save and settings are copied once, and the flat files stay.
#[test]
#[ignore = "tier 2"]
fn a_game_in_a_folder_takes_a_copy_of_its_earlier_flat_files() {
    let name = test_name(
        module_path!(),
        "a_game_in_a_folder_takes_a_copy_of_its_earlier_flat_files",
    );
    in_children(&name, 1, |dir, _| {
        let mut rig = Rig::new(dir);
        rom(&rig, "nes/old/Other Game.nes");
        game_style(&rig, "Other Game", "4x");
        let saves = rig.paths.saves("nes");
        std::fs::create_dir_all(&saves).expect("the save folder");
        std::fs::write(saves.join("Other Game.srm"), [9_u8; 64]).expect("save");
        let flat_settings =
            std::fs::read(rig.paths.config().join("games/nes/Other Game.toml")).expect("flat");

        let (key, style) = play(&mut rig, "nes/old/Other Game.nes");
        assert_eq!(key, "old/Other Game");
        assert_eq!(style, "4x", "the copied settings");
        assert_eq!(
            std::fs::read(rig.paths.config().join("games/nes/old/Other Game.toml"))
                .expect("the copy"),
            flat_settings
        );
        let own = save(&rig, "old/Other Game").expect("the copied save");
        assert_eq!(own[..2], [7, 9], "the copy, then the game's write");
        assert_eq!(
            std::fs::read(saves.join("old/Other Game.srm.bak")).expect("the backup"),
            [9; 64]
        );
        assert_eq!(
            std::fs::read(saves.join("Other Game.srm")).expect("the flat save"),
            [9; 64],
            "never moved or changed"
        );
        assert!(
            saves.join("old/Other Game.srm.adopted").exists(),
            "copied once"
        );
        assert!(
            rig.paths
                .config()
                .join("games/nes/old/Other Game.toml.adopted")
                .exists()
        );
        assert_eq!(
            std::fs::read(rig.paths.config().join("games/nes/Other Game.toml")).expect("flat"),
            flat_settings
        );
    });
}

fn notices(rig: &mut Rig) -> Vec<(NoticeKind, String)> {
    rig.shell()
        .snapshot()
        .notices
        .iter()
        .map(|n| (n.kind, n.text.clone()))
        .collect()
}

/// The saves of the internal folder move to the share at the first start
/// that finds it working, with one notice; the game then plays from the
/// share (`docs/spec/saves-on-share.md`, section 4).
#[test]
#[ignore = "tier 2"]
fn saves_move_to_the_share_with_one_notice() {
    let name = test_name(module_path!(), "saves_move_to_the_share_with_one_notice");
    in_children(&name, 2, |dir, stage| {
        let mut rig = Rig::new(dir);
        let inside = rig.paths.internal_saves().join("nes");
        if stage == 0 {
            std::fs::create_dir_all(&inside).expect("the internal folder");
            std::fs::write(inside.join("Test Game.srm"), [9_u8; 64]).expect("save");
            rig.boot(None);
            rig.scanned();
            let shown = notices(&mut rig);
            assert!(
                shown.contains(&(NoticeKind::Info, "Saves moved to the share.".to_owned())),
                "{shown:?}"
            );
            assert!(!inside.join("Test Game.srm").exists());
            assert_eq!(save(&rig, "Test Game").expect("moved")[..2], [9, 9]);
            rig.frames(2);
            rig.finish();
        } else {
            play(&mut rig, "nes/Test Game.nes");
            assert_eq!(save(&rig, "Test Game").expect("on the share")[..2], [7, 9]);
            assert!(!inside.join("Test Game.srm").exists());
        }
    });
}

/// A share mounted read-only: the game still starts and plays, its saves
/// go to the internal folder, and the start says so once per power cycle
/// (`docs/spec/saves-on-share.md`, section 3).
#[test]
#[ignore = "tier 2"]
fn saves_stay_inside_with_a_notice_when_the_share_is_read_only() {
    let name = test_name(
        module_path!(),
        "saves_stay_inside_with_a_notice_when_the_share_is_read_only",
    );
    in_children(&name, 2, |dir, stage| {
        let mut rig = Rig::new(dir);
        std::fs::create_dir_all(&rig.paths.run).expect("the run folder");
        std::fs::write(
            rig.paths.run.join("storage.toml"),
            "state = \"partition\"\nshare = \"partition\"\nshare_read_only = true\nshare_read_only_reason = \"fsck.exfat left errors\"\n",
        )
        .expect("the status");
        let inside = rig.paths.internal_saves().join("nes");
        if stage == 0 {
            rig.boot(None);
            rig.scanned();
            let shown = notices(&mut rig);
            let text = "Saves are kept inside the machine until the share works.";
            assert!(
                shown.contains(&(NoticeKind::Warning, text.to_owned())),
                "{shown:?}"
            );
            rig.frames(2);
            rig.finish();
        } else {
            play(&mut rig, "nes/Test Game.nes");
            let kept = std::fs::read(inside.join("Test Game.srm")).expect("inside");
            assert_eq!(kept[..2], [7, 0]);
            assert_eq!(save(&rig, "Test Game"), None, "nothing on the share");
        }
    });
}

/// The last write to the share did not end (the write-intent note is
/// set): the game starts with the last good copy, with the notice, the
/// suspect share file is kept beside it, and the note clears after the
/// restored save is written whole (`docs/spec/saves-on-share.md`,
/// section 5).
#[test]
#[ignore = "tier 2"]
fn a_cut_save_restores_the_last_good_copy_with_a_notice() {
    let name = test_name(
        module_path!(),
        "a_cut_save_restores_the_last_good_copy_with_a_notice",
    );
    in_children(&name, 1, |dir, _| {
        let mut rig = Rig::new(dir);
        let share = rig.paths.saves("nes");
        let last_good = rig.paths.last_good().join("nes");
        std::fs::create_dir_all(&share).expect("the share folder");
        std::fs::create_dir_all(&last_good).expect("the last good folder");
        std::fs::write(share.join("Test Game.srm"), [1_u8; 64]).expect("the cut save");
        std::fs::write(last_good.join("Test Game.srm"), [9_u8; 64]).expect("the copy");
        std::fs::write(
            last_good.join("Test Game.srm.write"),
            WriteRecord::of(&[3_u8; 64]).encode(),
        )
        .expect("the note");
        rig.boot(Some(NextRun {
            pads: Vec::new(),
            game: Some(GameRef {
                system: "nes".to_owned(),
                path: "nes/Test Game.nes".to_owned(),
            }),
            notice: None,
        }));
        assert!(rig.shell().in_game());
        rig.scanned();
        let shown = notices(&mut rig);
        let text = "The last save was not written whole. The save from before is used.";
        assert!(
            shown.contains(&(NoticeKind::Warning, text.to_owned())),
            "{shown:?}"
        );
        rig.frames(400);
        rig.finish();
        assert_eq!(save(&rig, "Test Game").expect("the save")[..2], [7, 9]);
        assert_eq!(
            std::fs::read(share.join("Test Game.srm.kept-1")).expect("kept"),
            [1; 64]
        );
        assert!(!last_good.join("Test Game.srm.write").exists());
    });
}
