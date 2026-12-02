//! The scripted session: launch, play, the quick menu, save RAM, double
//! refresh and exit, on the fakes with the test core.

use std::cell::RefCell;
use std::rc::Rc;

use neptron_backend::{AudioSink, Clock};
use neptron_input::QUICK_MENU_HOLD_NS;
use neptron_libretro::SaveFileError;
use neptron_session::{
    EndReason, Flush, LATE_PRESS_MAX_FRAMES, LaunchError, SAVE_RAM_FLUSH_INTERVAL_NS, SaveError,
    SessionError,
};
use neptron_testkit::{DisplayOptions, FakeAudio, FakeDisplay, Render};
use neptron_types::{Control, Frame, PixelFormat};
use neptron_video::{
    Directive, PictureStyle, PolicySettings, RefreshPolicy, VideoStatusText, scanline_settings,
};

use crate::harness::{
    DEVICE_RATE_HZ, Rig, SINK_CAPACITY_FRAMES, Setup, TestSession, expected, frame_hash, launch_on,
};
use crate::with_script;

const SCRIPT: &str = "\
neptron-testcore 1
pixel_format rgb565
geometry 256 224 1333
max_size 320 240
timing 60099 32040
save_ram 64
";

/// The RetroPad bit of each button, as the test core reads it.
const START: u16 = 1 << 3;
const A: u16 = 1 << 8;

/// The UI canvas: 320x240 XRGB8888.
static CANVAS: [u8; 320 * 240 * 4] = [0; 320 * 240 * 4];

fn canvas() -> Frame<'static> {
    Frame {
        data: &CANVAS,
        width: 320,
        height: 240,
        pitch: 320 * 4,
        format: PixelFormat::Xrgb8888,
    }
}

/// The last game frame shows test core frame `n` with `buttons`.
fn assert_frame(session: &TestSession, n: u64, buttons: u16) {
    let frame = session.last_frame().expect("a game frame");
    assert_eq!(
        frame_hash(&frame),
        expected(&frame, n, buttons),
        "core frame {n} with buttons {buttons:#x}"
    );
}

#[test]
fn the_core_runs_one_frame_per_flip() {
    with_script!("the_core_runs_one_frame_per_flip", SCRIPT, |dir| {
        let mut rig = Rig::launch(dir, Setup::default());
        rig.run(600);
        let counters = *rig.session.counters();
        assert_eq!(counters.core_frames, 600);
        assert_eq!(counters.flips, 600);
        assert_eq!(counters.flipless_frames, 0);
        assert_eq!(rig.display.mode_calls().len(), 1);
        assert!(rig.display.dropped_frames().is_empty());
        assert_eq!(rig.display.repeated_vblanks(), 0);
        assert_frame(&rig.session, rig.core_frame(), 0);
        let mode = rig.display.active_mode().unwrap();
        assert_eq!(rig.session.run_rate_mhz(), Some(mode.field_rate_mhz()));
        assert!(
            rig.audio.underruns().is_empty(),
            "{:?}",
            rig.audio.underruns()
        );
        assert!(rig.audio.overruns().is_empty());
        let level = rig.session.audio_stats().unwrap().level_frames;
        assert!((1_382..=1_690).contains(&level), "queue level {level}");
    });
}

#[test]
fn the_core_reads_the_input_of_its_frame() {
    with_script!("the_core_reads_the_input_of_its_frame", SCRIPT, |dir| {
        let mut rig = Rig::launch(dir, Setup::default());
        rig.run(5);
        rig.press(&[Control::A]);
        rig.run(1);
        assert_frame(&rig.session, rig.core_frame(), A);
        rig.release(&[Control::A]);
        rig.run(1);
        assert_frame(&rig.session, rig.core_frame(), 0);
    });
}

#[test]
fn the_quick_menu_pauses_the_core_and_is_never_a_toggle() {
    with_script!(
        "the_quick_menu_pauses_the_core_and_is_never_a_toggle",
        SCRIPT,
        |dir| {
            let mut rig = Rig::launch(dir, Setup::default());
            rig.run(10);
            rig.press(&[Control::Select, Control::Start]);
            let start = rig.clock.now_ns();
            loop {
                let now = rig.clock.now_ns();
                let report = rig.session.run_frame(Some(canvas())).unwrap();
                if now - start < QUICK_MENU_HOLD_NS {
                    assert!(!report.menu_opened, "{} ns into the hold", now - start);
                    assert!(report.ran_core);
                    assert_frame(&rig.session, rig.core_frame(), 0);
                    continue;
                }
                assert!(report.menu_opened, "the menu opens at the hold time");
                assert!(!report.ran_core);
                assert_eq!(report.flips, 1);
                break;
            }
            let frozen = rig.core_frame();
            assert!(rig.session.paused());
            rig.release(&[Control::Select, Control::Start]);
            let audio_frames = rig.session.audio_stats().unwrap().frames;

            for _ in 0..60 {
                let report = rig.session.run_frame(Some(canvas())).unwrap();
                assert!(!report.ran_core);
                assert_eq!(report.flips, 1, "the display keeps flipping");
            }
            assert_eq!(rig.core_frame(), frozen, "the core is paused");
            assert_frame(&rig.session, frozen, 0);
            assert_eq!(
                rig.session.audio_stats().unwrap().frames,
                audio_frames,
                "no audio frame while paused"
            );
            let last = rig.display.frames().last().unwrap().clone();
            assert_eq!(last.scene.ui, Some((320, 240)), "the menu is drawn");
            assert!(last.scene.game.is_some(), "over the frozen frame");

            // The combination again opens nothing and closes nothing.
            rig.press(&[Control::Select, Control::Start]);
            for _ in 0..60 {
                let report = rig.session.run_frame(Some(canvas())).unwrap();
                assert!(!report.menu_opened);
            }
            rig.release(&[Control::Select, Control::Start]);
            let report = rig.session.run_frame(Some(canvas())).unwrap();
            assert!(!report.menu_opened);
            rig.press(&[Control::Select, Control::Start]);
            rig.session.run_frame(Some(canvas())).unwrap();
            assert!(rig.session.paused());
            assert_eq!(rig.display.mode_calls().len(), 1, "no mode switch");

            // Resume with Select, Start and A held: the core sees them up
            // until each one is released.
            rig.press(&[Control::A]);
            rig.session.run_frame(Some(canvas())).unwrap();
            rig.session.resume();
            assert!(!rig.session.paused());
            for frame in 1..=60 {
                let report = rig.session.run_frame(None).unwrap();
                assert!(report.ran_core);
                assert!(
                    !report.menu_opened,
                    "a combination held across the resume does not open it again"
                );
                assert_frame(&rig.session, frozen + frame, 0);
            }
            rig.release(&[Control::Select, Control::Start, Control::A]);
            rig.run(1);
            assert_frame(&rig.session, frozen + 61, 0);
            rig.press(&[Control::A]);
            rig.run(1);
            assert_frame(&rig.session, frozen + 62, A);
            assert!(rig.audio.overruns().is_empty());
        }
    );
}

/// The RetroPad bit of Select, as the test core reads it.
const SELECT: u16 = 1 << 2;

#[test]
fn a_coin_and_a_start_that_overlap_reach_the_game_and_open_no_menu() {
    with_script!(
        "a_coin_and_a_start_that_overlap_reach_the_game_and_open_no_menu",
        SCRIPT,
        |dir| {
            let mut rig = Rig::launch(dir, Setup::default());
            rig.run(5);
            let mut seen = Vec::new();
            let mut frame = |rig: &mut Rig, n: u64| {
                for _ in 0..n {
                    let report = rig.session.run_frame(None).unwrap();
                    assert!(!report.menu_opened);
                    let frame = rig.session.last_frame().expect("a game frame");
                    let buttons = [0, SELECT, START, SELECT | START]
                        .into_iter()
                        .find(|b| frame_hash(&frame) == expected(&frame, rig.core_frame(), *b))
                        .expect("a frame with Select or Start or none");
                    seen.push(buttons);
                }
            };
            rig.press(&[Control::Select]);
            frame(&mut rig, 3);
            rig.press(&[Control::Start]);
            frame(&mut rig, 6);
            rig.release(&[Control::Select]);
            frame(&mut rig, 3);
            rig.release(&[Control::Start]);
            frame(&mut rig, 30);
            assert!(!rig.session.paused(), "the overlap opens no menu");
            let expected_seen: Vec<u16> = [SELECT; 9]
                .into_iter()
                .chain([START; 3])
                .chain([0; 30])
                .collect();
            assert_eq!(seen, expected_seen, "one coin, then one start");
        }
    );
}

#[test]
fn the_quick_menu_leaves_no_press_of_the_combination_in_the_game() {
    with_script!(
        "the_quick_menu_leaves_no_press_of_the_combination_in_the_game",
        SCRIPT,
        |dir| {
            let mut rig = Rig::launch(dir, Setup::default());
            rig.run(5);
            rig.press(&[Control::Select]);
            rig.run(1);
            assert_frame(&rig.session, rig.core_frame(), SELECT);
            let frames = rig.open_menu();
            assert!((31..=33).contains(&frames), "{frames} frames for 0.5 s");
            assert_frame(&rig.session, rig.core_frame(), SELECT);
            rig.run(5);
            rig.session.resume();
            for _ in 0..30 {
                rig.run(1);
                assert_frame(&rig.session, rig.core_frame(), 0);
            }
            assert!(!rig.session.paused());
        }
    );
}

#[test]
fn a_combination_after_a_start_hold_replays_its_press_for_the_longest_late_press() {
    with_script!(
        "a_combination_after_a_start_hold_replays_its_press_for_the_longest_late_press",
        SCRIPT,
        |dir| {
            let setup = Setup {
                start_hold_ns: 2_000_000_000,
                ..Setup::default()
            };
            let mut rig = Rig::launch(dir, setup);
            rig.run(5);
            rig.press(&[Control::Start]);
            let mut frames = 0;
            while !rig.session.run_frame(None).unwrap().menu_opened {
                frames += 1;
                assert!(frames < 200, "the Start hold never fired");
            }
            rig.session.resume();
            // Start stays down: Select makes a combination that opens no
            // menu, and the core sees neither button.
            rig.press(&[Control::Select]);
            for _ in 0..200 {
                let report = rig.session.run_frame(None).unwrap();
                assert!(!report.menu_opened);
                assert_frame(&rig.session, rig.core_frame(), 0);
            }
            rig.release(&[Control::Select]);
            for _ in 0..LATE_PRESS_MAX_FRAMES {
                rig.run(1);
                assert_frame(&rig.session, rig.core_frame(), SELECT);
            }
            rig.run(1);
            assert_frame(&rig.session, rig.core_frame(), 0);
        }
    );
}

#[test]
fn the_start_hold_opens_the_menu_and_the_core_sees_start_released() {
    with_script!(
        "the_start_hold_opens_the_menu_and_the_core_sees_start_released",
        SCRIPT,
        |dir| {
            let setup = Setup {
                start_hold_ns: 2_000_000_000,
                ..Setup::default()
            };
            let mut rig = Rig::launch(dir, setup);
            rig.run(5);
            rig.press(&[Control::Start]);
            let mut frames = 0;
            loop {
                let report = rig.session.run_frame(None).unwrap();
                frames += 1;
                if report.menu_opened {
                    break;
                }
                assert_frame(&rig.session, rig.core_frame(), START);
                assert!(frames < 200, "the hold never fired");
            }
            assert!((119..=122).contains(&frames), "{frames} frames for 2 s");
            rig.session.resume();
            rig.run(1);
            assert_frame(&rig.session, rig.core_frame(), 0);
            rig.release(&[Control::Start]);
            rig.run(1);
            rig.press(&[Control::Start]);
            rig.run(1);
            assert_frame(&rig.session, rig.core_frame(), START);
        }
    );
}

#[test]
fn the_blind_recovery_is_reported_also_under_the_menu() {
    with_script!(
        "the_blind_recovery_is_reported_also_under_the_menu",
        SCRIPT,
        |dir| {
            let mut rig = Rig::launch(dir, Setup::default());
            rig.run(5);
            rig.open_menu();
            rig.run(1);
            rig.press(&[Control::Select, Control::Start]);
            let mut recovery = None;
            for frame in 0..400 {
                let report = rig.session.run_frame(None).unwrap();
                assert!(!report.menu_opened);
                if report.blind_recovery.is_some() {
                    recovery = Some(frame);
                    assert_eq!(report.blind_recovery, Some(0));
                    break;
                }
            }
            let frame = recovery.expect("the recovery hold fired");
            assert!((299..=302).contains(&frame), "after 5 s: frame {frame}");
            assert!(rig.session.paused());
        }
    );
}

const SAVE_SCRIPT: &str = "\
neptron-testcore 1
pixel_format rgb565
geometry 256 224 1333
timing 60000 48000
save_ram 64
at 20 sram_write 0 42
";

fn write_old_save(dir: &std::path::Path) -> std::path::PathBuf {
    let saves = dir.join("saves");
    std::fs::create_dir_all(&saves).unwrap();
    let path = saves.join("game.srm");
    std::fs::write(&path, [7_u8; 64]).unwrap();
    path
}

#[test]
fn the_save_ram_is_loaded_at_launch_and_written_at_exit_with_a_backup() {
    with_script!(
        "the_save_ram_is_loaded_at_launch_and_written_at_exit_with_a_backup",
        SAVE_SCRIPT,
        |dir| {
            let path = write_old_save(dir);
            let mut rig = Rig::launch(dir, Setup::default());
            rig.run(30);
            assert_eq!(rig.session.save_stats().unwrap().sent, 0);
            let exit = rig.session.quit();
            assert_eq!(exit.save, Flush::Written);
            assert_eq!(exit.save_stats.written, 1);
            assert_eq!(exit.save_stats.failures, 0);
            let mut expected = [7_u8; 64];
            expected[0] = 42;
            assert_eq!(std::fs::read(&path).unwrap(), expected);
            assert_eq!(
                std::fs::read(dir.join("saves/game.srm.bak")).unwrap(),
                [7; 64]
            );
        }
    );
}

/// A save file longer than the core's save RAM: the core gets the first
/// 64 bytes, and the write keeps the other 16 after them.
fn in_folders(folders: &[&str], adopt_flat_save: bool) -> Setup {
    Setup {
        save_folders: folders.iter().map(|f| (*f).to_owned()).collect(),
        adopt_flat_save,
        ..Setup::default()
    }
}

/// Plays the game once with `setup`: the core writes 42 at byte 0.
fn play(dir: &std::path::Path, setup: Setup) {
    let mut rig = Rig::launch(dir, setup);
    rig.run(30);
    assert_eq!(rig.session.quit().save, Flush::Written);
}

/// Two games of one name in two folders keep two saves, and neither
/// touches the flat save of the game of that name at the top.
#[test]
fn games_of_one_name_in_two_folders_keep_two_saves() {
    with_script!(
        "games_of_one_name_in_two_folders_keep_two_saves",
        SAVE_SCRIPT,
        |dir| {
            let flat = write_old_save(dir);
            let saves = dir.join("saves");
            // The save of the game of the same name in another folder.
            std::fs::create_dir_all(saves.join("hacks")).unwrap();
            std::fs::write(saves.join("hacks/game.srm"), [5_u8; 64]).unwrap();
            play(dir, in_folders(&["translations", "fr"], false));
            let mut fresh = [0_u8; 64];
            fresh[0] = 42;
            assert_eq!(
                std::fs::read(saves.join("translations/fr/game.srm")).unwrap(),
                fresh,
                "a save of its own, not the flat one"
            );
            assert_eq!(
                std::fs::read(saves.join("hacks/game.srm")).unwrap(),
                [5; 64]
            );
            assert_eq!(std::fs::read(&flat).unwrap(), [7; 64]);
            assert!(!saves.join("game.srm.bak").exists());
        }
    );
}

/// A game in a folder that used the flat save before gets a copy of it,
/// and the flat save stays as it was.
#[test]
fn the_flat_save_is_copied_and_kept() {
    with_script!("the_flat_save_is_copied_and_kept", SAVE_SCRIPT, |dir| {
        let flat = write_old_save(dir);
        let saves = dir.join("saves");
        play(dir, in_folders(&["hacks"], true));
        let mut expected = [7_u8; 64];
        expected[0] = 42;
        let own = saves.join("hacks/game.srm");
        assert_eq!(std::fs::read(&own).unwrap(), expected);
        assert_eq!(
            std::fs::read(saves.join("hacks/game.srm.bak")).unwrap(),
            [7; 64]
        );
        assert_eq!(
            std::fs::read(&flat).unwrap(),
            [7; 64],
            "never moved or changed"
        );
        assert!(
            saves.join("hacks/game.srm.adopted").exists(),
            "the copy is recorded"
        );
    });
}

/// The copy happens once: a player who removed the copied save to start
/// again gets no old save back.
#[test]
fn a_recorded_copy_is_never_made_again() {
    with_script!("a_recorded_copy_is_never_made_again", SAVE_SCRIPT, |dir| {
        let flat = write_old_save(dir);
        std::fs::create_dir_all(dir.join("saves/hacks")).unwrap();
        std::fs::write(dir.join("saves/hacks/game.srm.adopted"), b"").unwrap();
        play(dir, in_folders(&["hacks"], true));
        let own = std::fs::read(dir.join("saves/hacks/game.srm")).unwrap();
        assert_eq!(own[..2], [42, 0], "blank save RAM, not the flat save");
        assert_eq!(std::fs::read(&flat).unwrap(), [7; 64]);
    });
}

/// A game in a folder with a save of its own never gets the flat save.
#[test]
fn an_own_save_is_never_replaced_by_the_flat_save() {
    with_script!(
        "an_own_save_is_never_replaced_by_the_flat_save",
        SAVE_SCRIPT,
        |dir| {
            let flat = write_old_save(dir);
            let own = dir.join("saves/hacks/game.srm");
            std::fs::create_dir_all(dir.join("saves/hacks")).unwrap();
            std::fs::write(&own, [5_u8; 64]).unwrap();
            play(dir, in_folders(&["hacks"], true));
            assert_eq!(std::fs::read(&own).unwrap()[..2], [42, 5]);
            assert_eq!(std::fs::read(&flat).unwrap(), [7; 64]);
            assert!(
                dir.join("saves/hacks/game.srm.adopted").exists(),
                "settled once: removing the own save later brings no copy"
            );
        }
    );
}

/// The caller found a game of the same name at the top: the flat save is
/// its save, and the game in the folder starts with none.
#[test]
fn a_flat_save_that_is_not_adopted_stays_with_its_game() {
    with_script!(
        "a_flat_save_that_is_not_adopted_stays_with_its_game",
        SAVE_SCRIPT,
        |dir| {
            let flat = write_old_save(dir);
            play(dir, in_folders(&["hacks"], false));
            let own = std::fs::read(dir.join("saves/hacks/game.srm")).unwrap();
            assert_eq!(own[..2], [42, 0], "blank save RAM, not the flat save");
            assert_eq!(std::fs::read(&flat).unwrap(), [7; 64]);
        }
    );
}

/// A game at the top keeps the flat save path, adopted or not.
#[test]
fn a_game_at_the_top_keeps_the_flat_save() {
    with_script!(
        "a_game_at_the_top_keeps_the_flat_save",
        SAVE_SCRIPT,
        |dir| {
            let flat = write_old_save(dir);
            play(dir, in_folders(&[], true));
            assert_eq!(std::fs::read(&flat).unwrap()[..2], [42, 7]);
        }
    );
}

/// A link in the save folders is never followed: the launch stops, and
/// nothing is written where the link points.
#[test]
fn a_link_in_the_save_folders_stops_the_launch() {
    with_script!(
        "a_link_in_the_save_folders_stops_the_launch",
        SAVE_SCRIPT,
        |dir| {
            write_old_save(dir);
            let outside = dir.join("outside");
            std::fs::create_dir_all(&outside).unwrap();
            std::os::unix::fs::symlink(&outside, dir.join("saves/hacks")).unwrap();
            let failed = Rig::start(dir, in_folders(&["hacks"], true))
                .err()
                .expect("the launch fails");
            assert!(
                matches!(
                    failed.error,
                    LaunchError::SaveFolder(SaveFileError::NotAFolder { .. })
                ),
                "{:?}",
                failed.error
            );
            assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0);
        }
    );
}

#[test]
fn a_save_file_longer_than_the_save_ram_is_never_cut() {
    with_script!(
        "a_save_file_longer_than_the_save_ram_is_never_cut",
        SAVE_SCRIPT,
        |dir| {
            let saves = dir.join("saves");
            std::fs::create_dir_all(&saves).unwrap();
            let old: Vec<u8> = (0..80).collect();
            std::fs::write(saves.join("game.srm"), &old).unwrap();
            let mut rig = Rig::launch(dir, Setup::default());
            assert_eq!(rig.session.save_stats().unwrap().kept_tail_bytes, 16);
            rig.run(30);
            let exit = rig.session.quit();
            assert_eq!(exit.save, Flush::Written);
            let mut expected = old.clone();
            expected[0] = 42;
            assert_eq!(std::fs::read(saves.join("game.srm")).unwrap(), expected);
            assert_eq!(std::fs::read(saves.join("game.srm.bak")).unwrap(), old);
        }
    );
}

#[test]
fn a_failed_write_at_exit_is_reported_and_the_old_file_kept() {
    with_script!(
        "a_failed_write_at_exit_is_reported_and_the_old_file_kept",
        SAVE_SCRIPT,
        |dir| {
            let path = write_old_save(dir);
            let mut rig = Rig::launch(dir, Setup::default());
            rig.run(30);
            // A folder in place of the backup makes the write fail before
            // the new file replaces the old one. The write then goes to
            // the internal folder, where a file in place of the folder
            // makes it fail too.
            let bak = dir.join("saves/game.srm.bak");
            std::fs::create_dir(&bak).unwrap();
            std::fs::write(bak.join("inside"), [0]).unwrap();
            std::fs::write(dir.join("internal-saves"), [0]).unwrap();
            let exit = rig.session.quit();
            assert_eq!(exit.save, Flush::WriteFailed);
            assert_eq!(exit.save_stats.written, 0);
            assert!(matches!(
                exit.save_stats.last_error,
                Some(SaveError::Target(_))
            ));
            assert_eq!(std::fs::read(&path).unwrap(), [7; 64], "the old file stays");
        }
    );
}

#[test]
fn the_save_ram_is_flushed_on_the_timer_when_it_changed() {
    // More than 30 s of frames: a small frame and no scene record keep it
    // fast, and nothing here reads a picture.
    let script = SAVE_SCRIPT.replace("geometry 256 224", "geometry 128 112");
    with_script!(
        "the_save_ram_is_flushed_on_the_timer_when_it_changed",
        &script,
        |dir| {
            write_old_save(dir);
            let setup = Setup {
                display: DisplayOptions {
                    render: Render::Off,
                    ..DisplayOptions::default()
                },
                ..Setup::default()
            };
            let mut rig = Rig::launch(dir, setup);
            let due = rig.clock.now_ns() + SAVE_RAM_FLUSH_INTERVAL_NS;
            while rig.clock.now_ns() < due {
                rig.run(1);
            }
            assert_eq!(rig.session.save_stats().unwrap().sent, 0, "not due yet");
            rig.run(1);
            assert_eq!(rig.session.save_stats().unwrap().sent, 1);
            rig.open_menu();
            let stats = rig.session.save_stats().unwrap();
            assert_eq!((stats.sent, stats.unchanged), (1, 1), "unchanged: no write");
            let exit = rig.session.quit();
            assert_eq!(exit.save, Flush::Unchanged);
            assert_eq!(exit.save_stats.written, 1);
        }
    );
}

/// The `.bak` holds the save as it was when the game started, through
/// every timed write of the session: a bad save that the game writes in
/// play never reaches it.
#[test]
fn the_backup_keeps_the_save_from_the_start_of_the_session() {
    let script = format!(
        "{}at 2000 sram_write 1 43\n",
        SAVE_SCRIPT.replace("geometry 256 224", "geometry 128 112")
    );
    with_script!(
        "the_backup_keeps_the_save_from_the_start_of_the_session",
        &script,
        |dir| {
            let path = write_old_save(dir);
            let setup = Setup {
                display: DisplayOptions {
                    render: Render::Off,
                    ..DisplayOptions::default()
                },
                ..Setup::default()
            };
            let mut rig = Rig::launch(dir, setup);
            // The second timed flush is due one interval after the first,
            // which comes in the frame after its due time.
            let bound = rig.clock.now_ns() + 3 * SAVE_RAM_FLUSH_INTERVAL_NS;
            while rig.session.save_stats().unwrap().sent < 2 && rig.clock.now_ns() < bound {
                rig.run(1);
            }
            assert_eq!(
                rig.session.save_stats().unwrap().sent,
                2,
                "two timed writes"
            );
            let exit = rig.session.quit();
            assert_eq!(exit.save, Flush::Unchanged);
            assert_eq!(exit.save_stats.written, 2);
            let mut expected = [7_u8; 64];
            expected[0] = 42;
            expected[1] = 43;
            assert_eq!(std::fs::read(&path).unwrap(), expected);
            assert_eq!(
                std::fs::read(dir.join("saves/game.srm.bak")).unwrap(),
                [7; 64],
                "the save from the start of the session"
            );
        }
    );
}

#[test]
fn opening_the_menu_flushes_the_save_ram() {
    with_script!(
        "opening_the_menu_flushes_the_save_ram",
        SAVE_SCRIPT,
        |dir| {
            write_old_save(dir);
            let mut rig = Rig::launch(dir, Setup::default());
            rig.run(30);
            rig.open_menu();
            assert_eq!(rig.session.save_stats().unwrap().sent, 1);
        }
    );
}

#[test]
fn a_core_shutdown_ends_the_session_and_the_save_ram_is_flushed() {
    let script = format!("{SAVE_SCRIPT}at 40 shutdown\n");
    with_script!(
        "a_core_shutdown_ends_the_session_and_the_save_ram_is_flushed",
        &script,
        |dir| {
            let mut rig = Rig::launch(dir, Setup::default());
            let mut ended = None;
            for _ in 0..100 {
                let report = rig.session.run_frame(None).unwrap();
                if report.ended.is_some() {
                    ended = report.ended;
                    break;
                }
            }
            assert_eq!(ended, Some(EndReason::CoreShutdown));
            assert_eq!(rig.core_frame(), 40);
            assert!(rig.session.ended());
            assert!(matches!(
                rig.session.run_frame(None),
                Err(SessionError::Ended)
            ));
            let exit = rig.session.quit();
            assert_eq!(exit.save, Flush::Written);
            assert_eq!(std::fs::read(dir.join("saves/game.srm")).unwrap()[0], 42);
        }
    );
}

#[test]
fn double_refresh_presents_each_frame_twice_at_the_game_rate() {
    with_script!(
        "double_refresh_presents_each_frame_twice_at_the_game_rate",
        SCRIPT,
        |dir| {
            let setup = Setup {
                monitor: "pc_31_120",
                policy: PolicySettings {
                    style: PictureStyle::Native,
                    refresh: RefreshPolicy::ExactX2,
                    ..PolicySettings::default()
                },
                ..Setup::default()
            };
            let mut rig = Rig::launch(dir, setup);
            for _ in 0..600 {
                let report = rig.session.run_frame(None).unwrap();
                assert_eq!(report.flips, 2);
            }
            let counters = *rig.session.counters();
            assert_eq!(counters.core_frames, 600);
            assert_eq!(counters.flips, 1_200);
            assert_eq!(counters.missed_fields, 0, "the second flip is on time");
            let mode = rig.display.active_mode().unwrap();
            let field = mode.field_rate_mhz();
            assert!(field.abs_diff(2 * 60_099) < 10, "field rate {field}");
            assert_eq!(rig.session.run_rate_mhz(), Some(field / 2));
            assert_eq!(rig.display.repeated_vblanks(), 0);
            let hashes = rig.display.frame_hashes();
            assert!(hashes.chunks(2).all(|pair| pair[0] == pair[1]));
            assert!(rig.audio.underruns().is_empty());
            assert!(rig.audio.overruns().is_empty());
            let mut status = VideoStatusText::default();
            let status = rig.session.video_status(&mut status).unwrap();
            assert!(status.result.contains("double refresh"), "{status:?}");
        }
    );
}

#[test]
fn the_engine_gets_the_flicker_filter_at_launch_and_live() {
    with_script!(
        "the_engine_gets_the_flicker_filter_at_launch_and_live",
        SCRIPT,
        |dir| {
            let setup = Setup {
                flicker_filter: true,
                ..Setup::default()
            };
            let mut rig = Rig::launch(dir, setup);
            assert!(rig.session.video().odren().flicker_filter());
            rig.session.set_flicker_filter(false);
            assert!(!rig.session.video().odren().flicker_filter());
        }
    );
}

#[test]
fn the_engine_gets_the_scanline_settings_and_the_status_is_the_read_back() {
    with_script!(
        "the_engine_gets_the_scanline_settings_and_the_status_is_the_read_back",
        SCRIPT,
        |dir| {
            let scanlines = scanline_settings("on", 50).unwrap();
            let setup = Setup {
                scanlines,
                ..Setup::default()
            };
            let mut rig = Rig::launch(dir, setup);
            let mut status = VideoStatusText::default();
            assert!(
                rig.session.video_status(&mut status).is_none(),
                "no mode yet"
            );
            rig.run(1);
            assert_eq!(rig.session.video().odren().scanlines(), scanlines);
            let status = rig.session.video_status(&mut status).unwrap();
            assert!(status.game.starts_with("256x224"), "{status:?}");
            let mode = rig.display.active_mode().unwrap();
            let size = format!("{}x{}", mode.hactive, mode.vactive);
            assert!(status.mode.starts_with(&size), "{status:?}");
        }
    );
}

#[test]
fn core_options_from_the_settings_are_set_and_unknown_ones_counted() {
    with_script!(
        "core_options_from_the_settings_are_set_and_unknown_ones_counted",
        SCRIPT,
        |dir| {
            let setup = Setup {
                core_options: vec![
                    ("neptron_testcore_mode".to_owned(), "beta".to_owned()),
                    ("neptron_testcore_level".to_owned(), "9".to_owned()),
                    ("no_such_key".to_owned(), "x".to_owned()),
                ],
                ..Setup::default()
            };
            let rig = Rig::launch(dir, setup);
            assert_eq!(rig.session.counters().refused_options, 2);
            let mode = rig
                .session
                .host()
                .options()
                .iter()
                .find(|o| o.key() == "neptron_testcore_mode")
                .unwrap();
            assert_eq!(mode.value(), "beta");
        }
    );
}

#[test]
fn a_timing_change_makes_a_new_pipeline_and_a_debounced_modeset() {
    let script = format!("{SCRIPT}at 300 av_info 256 224 1333 320 240 50007 32040\n");
    with_script!(
        "a_timing_change_makes_a_new_pipeline_and_a_debounced_modeset",
        &script,
        |dir| {
            let mut rig = Rig::launch(dir, Setup::default());
            rig.run(900);
            assert_eq!(rig.display.mode_calls().len(), 2);
            let mode = rig.display.active_mode().unwrap();
            assert!(mode.field_rate_mhz().abs_diff(50_007) < 10);
            assert_eq!(rig.session.run_rate_mhz(), Some(mode.field_rate_mhz()));
            let counters = rig.session.counters();
            assert_eq!(counters.refused_timings, 0);
            assert!(!counters.audio_lost);
            assert_eq!(counters.flips, counters.core_frames);
            assert!(rig.audio.overruns().is_empty());
            let stats = rig.session.audio_stats().unwrap();
            assert!(stats.frames < 900, "a new pipeline counts from the change");
        }
    );
}

/// A source whose modeset failed on the device, then for one frame a
/// source that needs no new mode, then the failed source again: its block
/// holds, and the scale-only record hides the failure.
const BLOCKED_SCRIPT: &str = "\
neptron-testcore 1
pixel_format rgb565
geometry 256 224 1333
max_size 512 480
timing 60099 32040
at 20 geometry 512 448 1333
at 40 geometry 256 224 1334
at 41 geometry 512 448 1333
";

#[test]
fn closing_the_menu_retries_a_blocked_source_whatever_the_last_record() {
    with_script!(
        "closing_the_menu_retries_a_blocked_source_whatever_the_last_record",
        BLOCKED_SCRIPT,
        |dir| {
            let mut rig = Rig::launch(dir, Setup::default());
            rig.display.fault_mode(
                1,
                neptron_testkit::ModeFault::Device {
                    reason: "EIO".to_owned(),
                },
            );
            while rig.core_frame() < 70 {
                let _ = rig.session.run_frame(None);
            }
            assert!(rig.session.video().source_blocked());
            assert!(
                !matches!(
                    rig.session.video().trace().last().map(|r| &r.outcome),
                    Some(neptron_video::Outcome::SetModeFailed(_))
                ),
                "a later record hides the failure"
            );
            let calls = rig.display.mode_calls().len();
            rig.open_menu();
            rig.run(1);
            assert!(rig.session.paused());
            rig.session.resume();
            rig.run(1);
            assert_eq!(
                rig.display.mode_calls().len(),
                calls + 1,
                "the blocked source is tried again"
            );
        }
    );
}

#[test]
fn a_recovery_hold_opens_the_menu_first_and_never_reaches_the_core() {
    with_script!(
        "a_recovery_hold_opens_the_menu_first_and_never_reaches_the_core",
        SCRIPT,
        |dir| {
            let mut rig = Rig::launch(dir, Setup::default());
            rig.run(5);
            rig.press(&[Control::Select, Control::Start]);
            let (mut opened, mut recovered) = (None, None);
            for frame in 0..330 {
                let report = rig.session.run_frame(None).unwrap();
                if report.menu_opened {
                    assert!(opened.is_none(), "one quick menu per hold");
                    opened = Some(frame);
                } else if opened.is_none() {
                    assert!(report.ran_core);
                    assert_frame(&rig.session, rig.core_frame(), 0);
                }
                if report.blind_recovery.is_some() {
                    recovered = Some(frame);
                }
            }
            let opened = opened.expect("the hold opened the quick menu");
            let recovered = recovered.expect("the 5 s hold fired the recovery");
            assert!((30..=32).contains(&opened), "after 0.5 s: frame {opened}");
            assert!(
                (299..=302).contains(&recovered),
                "after 5 s: frame {recovered}"
            );
            assert!(rig.session.paused());
            rig.session.resume();
            // Both stay up for the core until each one is released.
            rig.release(&[Control::Select]);
            rig.run(1);
            assert_frame(&rig.session, rig.core_frame(), 0);
            rig.release(&[Control::Start]);
            rig.run(1);
            assert_frame(&rig.session, rig.core_frame(), 0);
            rig.press(&[Control::Start]);
            rig.run(1);
            assert_frame(&rig.session, rig.core_frame(), START);
        }
    );
}

/// The 200 ms recovery tone at the 48 kHz of the fake sink.
fn tone() -> Vec<i16> {
    (0..9_600).flat_map(|_| [4_000_i16, 4_000]).collect()
}

#[test]
fn the_tone_plays_whole_under_the_quick_menu() {
    with_script!("the_tone_plays_whole_under_the_quick_menu", SCRIPT, |dir| {
        let mut rig = Rig::launch(dir, Setup::default());
        rig.run(5);
        rig.open_menu();
        rig.run(1);
        assert!(rig.session.paused());
        rig.press(&[Control::Select, Control::Start]);
        let mut recovered = false;
        for _ in 0..330 {
            let report = rig.session.run_frame(Some(canvas())).unwrap();
            if report.blind_recovery.is_some() {
                assert_eq!(rig.session.write_cue(&tone()), 9_600);
                recovered = true;
                break;
            }
        }
        assert!(recovered, "the 5 s hold fired the recovery");
        for _ in 0..60 {
            let report = rig.session.run_frame(Some(canvas())).unwrap();
            assert!(!report.ran_core);
        }
        let stats = rig.session.audio_stats().unwrap();
        assert_eq!(
            stats.cue_frames, 9_600,
            "the whole tone with the core paused"
        );
        assert_eq!(stats.overrun_frames, 0);
    });
}

#[test]
fn the_tone_plays_whole_with_the_output_off() {
    with_script!("the_tone_plays_whole_with_the_output_off", SCRIPT, |dir| {
        let mut rig = Rig::launch(dir, Setup::default());
        rig.run(20);
        rig.session
            .video_mut()
            .set_veto(Box::new(|mode: &neptron_types::Modeline| {
                Err(neptron_safety::Rejection::NotAPanelMode {
                    mode: *mode,
                    panel_modes: 0,
                })
            }));
        assert!(rig.session.run_frame(None).unwrap().blanked);
        assert_eq!(rig.session.write_cue(&tone()), 9_600);
        for _ in 0..60 {
            let report = rig.session.run_frame(None).unwrap();
            assert!(report.blanked && !report.ran_core);
            // With the output off nothing paces the loop; the app does.
            rig.clock.advance(16_666_667);
        }
        let stats = rig.session.audio_stats().unwrap();
        assert_eq!(
            stats.cue_frames, 9_600,
            "the whole tone with the output off"
        );
        assert_eq!(stats.overrun_frames, 0);
    });
}

#[test]
fn a_timing_change_keeps_the_rest_of_the_tone() {
    let script = format!("{SCRIPT}at 40 av_info 256 224 1333 320 240 50007 32040\n");
    with_script!(
        "a_timing_change_keeps_the_rest_of_the_tone",
        &script,
        |dir| {
            let mut rig = Rig::launch(dir, Setup::default());
            while rig.core_frame() < 36 {
                rig.run(1);
            }
            assert_eq!(rig.session.write_cue(&tone()), 9_600);
            let (mut played, mut last_cue, mut last_frames, mut retimed) = (0, 0, 0, false);
            for _ in 0..60 {
                rig.run(1);
                let stats = rig.session.audio_stats().unwrap();
                if stats.frames < last_frames {
                    // A new pipeline for the new timing.
                    played += last_cue;
                    retimed = true;
                }
                last_cue = stats.cue_frames;
                last_frames = stats.frames;
            }
            assert!(retimed, "the timing changed");
            played += last_cue;
            assert_eq!(played, 9_600, "the whole tone across the timing change");
        }
    );
}

/// A sink that records, for each write, whether a flip of the display was
/// pending then: true between a present and its flip.
struct Ordered {
    audio: FakeAudio,
    display: FakeDisplay,
    writes: Rc<RefCell<Vec<(usize, bool)>>>,
}

impl AudioSink for Ordered {
    fn rate_hz(&self) -> u32 {
        self.audio.rate_hz()
    }

    fn queued_frames(&self) -> usize {
        self.audio.queued_frames()
    }

    fn write(&mut self, stereo: &[i16]) -> usize {
        let frames = self.display.frames();
        let pending = frames
            .last()
            .is_some_and(|f| f.present.is_ok() && f.flip.is_none());
        self.writes.borrow_mut().push((frames.len(), pending));
        self.audio.write(stereo)
    }
}

/// What [`ordered_run`] saw.
struct OrderedRun {
    /// For each write: the presents made before it, and whether a flip was
    /// pending.
    writes: Vec<(usize, bool)>,
    /// The frames whose directive was a modeset.
    modesets: Vec<usize>,
    /// The audio device.
    audio: FakeAudio,
    /// The underruns that the pipeline counted.
    underruns: u64,
}

/// Runs `frames` frames of the script in `dir` with a modeset of
/// `modeset_ns` and the recording sink.
fn ordered_run(dir: &std::path::Path, modeset_ns: u64, frames: u64) -> OrderedRun {
    let writes = Rc::new(RefCell::new(Vec::new()));
    let log = writes.clone();
    let device = Rc::new(RefCell::new(None));
    let keep = device.clone();
    let setup = Setup {
        display: DisplayOptions {
            modeset_ns,
            ..DisplayOptions::default()
        },
        ..Setup::default()
    };
    let (mut session, _clock) = launch_on(dir, setup, move |clock, display| {
        let audio = FakeAudio::new(clock.clone(), DEVICE_RATE_HZ, SINK_CAPACITY_FRAMES);
        *keep.borrow_mut() = Some(audio.clone());
        Ordered {
            audio,
            display: display.clone(),
            writes: log,
        }
    });
    let mut modesets = Vec::new();
    for index in 0..frames {
        let report = session.run_frame(None).expect("frame");
        if report.directive == Directive::Modeset {
            modesets.push(usize::try_from(index).unwrap());
        }
    }
    let audio = device.borrow_mut().take().unwrap();
    let writes = writes.borrow().clone();
    let underruns = session.audio_stats().unwrap().underruns;
    OrderedRun {
        writes,
        modesets,
        audio,
        underruns,
    }
}

/// The audio of each frame goes out after its present and before the wait
/// for its flip, so the resampler runs while the GPU draws. The sink tells
/// the two orders apart in every frame: it records whether a flip was
/// pending at each write. Only the mute of a modeset frame writes before
/// its present.
#[test]
fn the_audio_of_each_frame_goes_out_between_its_present_and_its_flip() {
    let script = format!("{SCRIPT}at 300 av_info 256 224 1333 320 240 50007 32040\n");
    with_script!(
        "the_audio_of_each_frame_goes_out_between_its_present_and_its_flip",
        &script,
        |dir| {
            let OrderedRun {
                writes, modesets, ..
            } = ordered_run(dir, 0, 600);
            assert_eq!(modesets.len(), 2, "the launch mode and the new timing");
            // Frame n (from 0) writes before its present when n presents
            // were made, or after it, with its flip pending, when n + 1 were.
            for (presents, pending) in &writes {
                assert!(
                    *pending || modesets.contains(presents),
                    "a write before the present of frame {presents}, which sets no mode"
                );
            }
            for n in 0..600 {
                assert!(writes.contains(&(n + 1, true)), "frame {n}");
            }
        }
    );
}

/// A 30 ms modeset at launch (60.099 Hz) and another in the game (to
/// 50.007 Hz). The mute fills the queue with silence up to the cover,
/// 100 ms (`MUTE_COVER_MS`), which covers the modeset; the frame's audio,
/// written after the present, covers the field until the first flip of the
/// new mode. So the device never runs dry, and the pipeline counts no
/// underrun. A modeset longer than the cover empties the queue.
#[test]
fn a_30_ms_modeset_leaves_audio_in_the_queue() {
    let script = format!("{SCRIPT}at 300 av_info 256 224 1333 320 240 50007 32040\n");
    with_script!(
        "a_30_ms_modeset_leaves_audio_in_the_queue",
        &script,
        |dir| {
            let run = ordered_run(dir, 30_000_000, 600);
            assert_eq!(run.modesets.len(), 2);
            let dry = run.audio.underruns();
            assert!(dry.is_empty(), "{dry:?}");
            assert_eq!(run.underruns, 0);
        }
    );
}

#[test]
fn a_paused_session_can_show_the_ui_with_no_game_picture() {
    with_script!(
        "a_paused_session_can_show_the_ui_with_no_game_picture",
        SCRIPT,
        |dir| {
            let mut rig = Rig::launch(dir, Setup::default());
            rig.run(10);
            rig.session.hide_picture(true);
            rig.session.run_frame(None).unwrap();
            let shown = rig.display.frames().last().unwrap().clone();
            assert!(
                shown.scene.game.is_some(),
                "a running game shows its picture"
            );
            rig.press(&[Control::Select, Control::Start]);
            while !rig.session.paused() {
                rig.session.run_frame(Some(canvas())).unwrap();
            }
            rig.release(&[Control::Select, Control::Start]);
            rig.session.hide_picture(true);
            rig.session.run_frame(Some(canvas())).unwrap();
            let hidden = rig.display.frames().last().unwrap().clone();
            assert_eq!(hidden.scene.ui, Some((320, 240)));
            assert!(hidden.scene.game.is_none(), "the UI alone");
            rig.session.hide_picture(false);
            rig.session.run_frame(Some(canvas())).unwrap();
            let back = rig.display.frames().last().unwrap().clone();
            assert!(back.scene.game.is_some());
            rig.session.hide_picture(true);
            rig.session.resume();
            rig.session.run_frame(None).unwrap();
            let resumed = rig.display.frames().last().unwrap().clone();
            assert!(resumed.scene.game.is_some(), "a resume shows the game");
        }
    );
}
