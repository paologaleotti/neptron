//! The saves on the share (`docs/spec/saves-on-share.md`) on a real disk:
//! the place of the saves, the switch to the internal folder during play,
//! and the last good copy.

use neptron_backend::Clock as _;
use neptron_session::{Flush, SAVE_RAM_FLUSH_INTERVAL_NS};
use neptron_testkit::{DisplayOptions, Render};

use crate::harness::{Rig, Setup, save_folders};
use crate::with_script;

const SAVE_SCRIPT: &str = "\
neptron-testcore 1
pixel_format rgb565
geometry 128 112 1333
timing 60000 48000
save_ram 64
at 20 sram_write 0 42
at 40 sram_write 1 43
";

fn quiet() -> Setup {
    Setup {
        display: DisplayOptions {
            render: Render::Off,
            ..DisplayOptions::default()
        },
        ..Setup::default()
    }
}

/// The save RAM as the script leaves it after frame 40, over `base`.
fn after_both(base: u8) -> Vec<u8> {
    let mut bytes = vec![base; 64];
    bytes[0] = 42;
    bytes[1] = 43;
    bytes
}

#[test]
fn saves_go_to_the_share_folder() {
    with_script!("saves_go_to_the_share_folder", SAVE_SCRIPT, |dir| {
        let (share, internal, last_good) = save_folders(dir);
        std::fs::create_dir_all(&share).unwrap();
        std::fs::write(share.join("game.srm"), [7_u8; 64]).unwrap();
        let mut rig = Rig::launch(dir, quiet());
        rig.run(50);
        let exit = rig.session.quit();
        assert_eq!(exit.save, Flush::Written);
        assert_eq!(exit.save_stats.saves_inside, None);
        assert_eq!(
            std::fs::read(share.join("game.srm")).unwrap(),
            after_both(7)
        );
        assert_eq!(std::fs::read(share.join("game.srm.bak")).unwrap(), [7; 64]);
        assert_eq!(
            std::fs::read(last_good.join("game.srm")).unwrap(),
            after_both(7)
        );
        assert!(!last_good.join("game.srm.write").exists());
        assert!(!internal.join("game.srm").exists());
    });
}

#[test]
fn a_share_that_does_not_work_keeps_the_saves_inside() {
    with_script!(
        "a_share_that_does_not_work_keeps_the_saves_inside",
        SAVE_SCRIPT,
        |dir| {
            let (share, internal, _) = save_folders(dir);
            std::fs::create_dir_all(&share).unwrap();
            // A read-only share still reads: the game starts from its save.
            std::fs::write(share.join("game.srm"), [7_u8; 64]).unwrap();
            let setup = Setup {
                share_works: false,
                ..quiet()
            };
            let mut rig = Rig::launch(dir, setup);
            rig.run(50);
            let exit = rig.session.quit();
            assert_eq!(exit.save, Flush::Written);
            assert_eq!(std::fs::read(share.join("game.srm")).unwrap(), [7; 64]);
            assert_eq!(
                std::fs::read(internal.join("game.srm")).unwrap(),
                after_both(7)
            );
        }
    );
}

#[test]
fn the_share_lost_during_play_keeps_the_game_running() {
    with_script!(
        "the_share_lost_during_play_keeps_the_game_running",
        SAVE_SCRIPT,
        |dir| {
            let (share, internal, _) = save_folders(dir);
            std::fs::create_dir_all(&share).unwrap();
            std::fs::write(share.join("game.srm"), [7_u8; 64]).unwrap();
            let mut rig = Rig::launch(dir, quiet());
            rig.run(30);
            // A folder at the temp path: every write of the share fails.
            std::fs::create_dir(share.join("game.srm.tmp")).unwrap();
            std::fs::write(share.join("game.srm.tmp/x"), [0]).unwrap();
            // The menu flushes the save RAM; the share fails, and the
            // write goes inside. The game goes on.
            rig.open_menu();
            rig.session.resume();
            let due = rig.clock.now_ns() + SAVE_RAM_FLUSH_INTERVAL_NS;
            while rig.clock.now_ns() <= due {
                rig.run(1);
            }
            let stats = rig.session.save_stats().unwrap();
            assert!(stats.saves_inside.is_some(), "{stats:?}");
            assert_eq!(stats.failures, 0);
            // The save RAM was written inside, so the exit has no change
            // to write.
            let exit = rig.session.quit();
            assert_eq!(exit.save, Flush::Unchanged);
            assert_eq!(
                std::fs::read(internal.join("game.srm")).unwrap(),
                after_both(7)
            );
            assert_eq!(std::fs::read(share.join("game.srm")).unwrap(), [7; 64]);
        }
    );
}

#[test]
fn the_last_good_copy_loads_after_a_damaged_share_copy() {
    with_script!(
        "the_last_good_copy_loads_after_a_damaged_share_copy",
        SAVE_SCRIPT,
        |dir| {
            let (share, _, last_good) = save_folders(dir);
            std::fs::create_dir_all(&last_good).unwrap();
            std::fs::write(last_good.join("game.srm"), [5_u8; 64]).unwrap();
            // A share file that does not read: a folder at its path.
            std::fs::create_dir_all(share.join("game.srm")).unwrap();
            std::fs::write(share.join("game.srm/inside"), [0]).unwrap();
            let mut rig = Rig::launch(dir, quiet());
            assert!(rig.session.save_restored());
            assert!(
                rig.session
                    .save_notes()
                    .iter()
                    .any(|n| n.contains("kept as")),
                "{:?}",
                rig.session.save_notes()
            );
            rig.run(50);
            let exit = rig.session.quit();
            assert_eq!(exit.save, Flush::Written);
            assert_eq!(
                std::fs::read(share.join("game.srm")).unwrap(),
                after_both(5)
            );
            assert!(
                share.join("game.srm.kept-1/inside").exists(),
                "the damaged file is kept"
            );
        }
    );
}
