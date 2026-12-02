//! Save states in a session on the fakes with the test core
//! (`docs/spec/save-states.md`): the round trip, a load in a new process,
//! the bad files, the save RAM rule, the disc of a state, the resume state
//! and a long random sequence against a model.

use std::path::{Path, PathBuf};
use std::process::Command;

use neptron_session::states::{
    LoadFault, SlotView, StateBusy, StateFault, StateHeader, StatePicture, encode,
};
use neptron_session::{DiscState, ResumeOutcome, StateEvent, StateRequestError, StatesOff};
use neptron_testcore::SCRIPT_ENV;

use crate::harness::{Rig, STATE_TIME_S, Setup, expected, frame_hash};
use crate::with_script;

const SCRIPT: &str = "\
neptron-testcore 9
states
pixel_format rgb565
geometry 256 224 1333
max_size 320 240
timing 60000 48000
save_ram 32
at 200 sram_write 0 7
";

const NO_STATES: &str = "\
neptron-testcore 9
pixel_format rgb565
save_ram 32
";

const DISC_SCRIPT: &str = "\
neptron-testcore 9
states
discs 1
pixel_format rgb565
save_ram 32
";

/// The game identity of the tests.
const GAME: &str = "test/Game";

/// The most frames a test waits for the state worker: far more than a
/// write of a small state takes, so a test that reaches it has a fault.
const WAIT_FRAMES_MAX: u32 = 2_000_000;

fn setup(resume: bool) -> Setup {
    Setup {
        states: Some((GAME.to_owned(), resume)),
        ..Setup::default()
    }
}

fn states_dir(dir: &Path) -> PathBuf {
    dir.join("saves").join("game.states")
}

/// Runs paused frames until the state worker gives an event, and takes it.
fn wait_event(rig: &mut Rig) -> StateEvent {
    for _ in 0..WAIT_FRAMES_MAX {
        if let Some(event) = rig.session.take_state_event() {
            return event;
        }
        rig.session.run_frame(None).expect("frame");
    }
    panic!("the state worker gave no event");
}

/// Runs paused frames until the slots are listed and no job is in flight,
/// and `done` holds for the slots.
fn wait_slots(rig: &mut Rig, done: impl Fn(&[SlotView]) -> bool) {
    for _ in 0..WAIT_FRAMES_MAX {
        let states = rig.session.states().expect("states");
        if states.busy.is_none() && states.slots.len() == 10 && done(&states.slots) {
            return;
        }
        rig.session.run_frame(None).expect("frame");
    }
    panic!("the slots never matched: {:?}", rig.session.states());
}

/// The hash of the last frame.
fn last_hash(rig: &Rig) -> u64 {
    frame_hash(&rig.session.last_frame().expect("a frame"))
}

/// Runs `n` frames and gives the hash of each.
fn hashes(rig: &mut Rig, n: u32) -> Vec<u64> {
    (0..n)
        .map(|_| {
            rig.session.run_frame(None).expect("frame");
            last_hash(rig)
        })
        .collect()
}

/// The frame number of the test core for its next frame, while no load
/// took place: settle frames and loop frames both run the core.
fn next_frame(rig: &Rig) -> u64 {
    core_runs(rig)
}

/// The core frames run since the launch.
fn core_runs(rig: &Rig) -> u64 {
    let c = rig.session.counters();
    c.settle_frames + c.core_frames
}

#[test]
fn a_save_and_a_load_give_the_same_frames_again() {
    with_script!(
        "a_save_and_a_load_give_the_same_frames_again",
        SCRIPT,
        |dir| {
            let mut rig = Rig::launch(dir, setup(false));
            wait_slots(&mut rig, |s| s.iter().all(|v| *v == SlotView::Empty));
            rig.run(20);
            rig.open_menu();
            rig.session.save_state(1).expect("save");
            assert_eq!(
                rig.session.states().unwrap().busy,
                Some(StateBusy::Saving(neptron_session::states::StateFile::Slot(
                    1
                )))
            );
            assert_eq!(rig.session.save_state(2), Err(StateRequestError::Busy));
            let event = wait_event(&mut rig);
            assert!(
                matches!(
                    event,
                    StateEvent::Saved {
                        slot: 1,
                        free_bytes: Some(_)
                    }
                ),
                "{event:?}"
            );
            wait_slots(&mut rig, |s| {
                matches!(
                    s[0],
                    SlotView::Used {
                        saved_at_s: STATE_TIME_S,
                        rank: 1,
                        picture: Some(_)
                    }
                )
            });
            assert!(states_dir(dir).join("slot-01.state").is_file());
            rig.session.resume();
            let first = hashes(&mut rig, 60);
            rig.open_menu();
            rig.session.load_state(1).expect("load");
            let event = wait_event(&mut rig);
            assert_eq!(
                event,
                StateEvent::Loaded {
                    slot: Some(1),
                    first_with_save_ram: true
                }
            );
            assert!(rig.session.states().unwrap().undo);
            let shown = last_hash(&rig);
            let before = *rig.session.counters();
            assert_eq!(
                before.after_load_hidden_pictures, 1,
                "the hidden frame ran at the load"
            );
            rig.session.resume();
            let again = hashes(&mut rig, 59);
            // The start rule: the first frame after the load ran at the
            // load and is never shown; the screen kept the picture from
            // before. The next frames are the frames after the save.
            assert_ne!(shown, first[0]);
            assert_eq!(
                first[1..],
                again[..],
                "the frames after the load are the frames after the save"
            );
            let after = rig.session.counters();
            assert_eq!(after.after_load_hidden_pictures, 1);
            assert_eq!(
                after.after_load_hidden_pictures - before.after_load_hidden_pictures,
                0,
                "the hidden frame ran at the load"
            );
            // 6 silent frames, the first at the load, then 960 stereo
            // frames of ramp at 48 kHz: 2 frames of 800.
            assert_eq!(
                after.after_load_shaped_frames - before.after_load_shaped_frames,
                u64::from(neptron_session::AFTER_LOAD_SILENT_FRAMES) - 1 + 2
            );
            assert!(rig.audio.written_frames() > 0, "the sound goes on");
        }
    );
}

/// The states folder follows the place of the saves: the share folder
/// (the other tests), or the internal folder when the share does not
/// work (`docs/spec/saves-on-share.md`, section 5).
#[test]
fn states_go_to_the_internal_folder_when_the_share_does_not_work() {
    with_script!(
        "states_go_to_the_internal_folder_when_the_share_does_not_work",
        SCRIPT,
        |dir| {
            let setup = Setup {
                share_works: false,
                ..setup(false)
            };
            let mut rig = Rig::launch(dir, setup);
            wait_slots(&mut rig, |s| s.iter().all(|v| *v == SlotView::Empty));
            rig.run(20);
            rig.open_menu();
            rig.session.save_state(1).expect("save");
            let event = wait_event(&mut rig);
            assert!(
                matches!(event, StateEvent::Saved { slot: 1, .. }),
                "{event:?}"
            );
            assert!(
                dir.join("internal-saves/game.states/slot-01.state")
                    .is_file()
            );
            assert!(!states_dir(dir).exists());
        }
    );
}

#[test]
fn undo_load_goes_back_to_the_moment_before_the_load() {
    with_script!(
        "undo_load_goes_back_to_the_moment_before_the_load",
        SCRIPT,
        |dir| {
            let mut rig = Rig::launch(dir, setup(false));
            rig.run(5);
            rig.open_menu();
            rig.session.save_state(3).expect("save");
            assert!(matches!(
                wait_event(&mut rig),
                StateEvent::Saved { slot: 3, .. }
            ));
            rig.session.resume();
            rig.run(40);
            rig.open_menu();
            let before = next_frame(&rig);
            rig.session.load_state(3).expect("load");
            assert!(matches!(wait_event(&mut rig), StateEvent::Loaded { .. }));
            rig.session.undo_load().expect("undo");
            assert_eq!(
                wait_event(&mut rig),
                StateEvent::Loaded {
                    slot: None,
                    first_with_save_ram: false
                }
            );
            assert!(!rig.session.states().unwrap().undo);
            assert_eq!(rig.session.undo_load(), Err(StateRequestError::NoUndo));
            rig.session.resume();
            rig.run(1);
            let frame = rig.session.last_frame().expect("frame");
            // The undo ran frame `before` at the undo, not shown.
            assert_eq!(frame_hash(&frame), expected(&frame, before + 1, 0));
            assert_eq!(rig.session.counters().after_load_hidden_pictures, 2);
        }
    );
}

#[test]
fn a_game_whose_core_makes_no_state_offers_none() {
    with_script!(
        "a_game_whose_core_makes_no_state_offers_none",
        NO_STATES,
        |dir| {
            let mut rig = Rig::launch(dir, setup(false));
            assert!(rig.session.states().is_none());
            assert_eq!(rig.session.states_off(), Some(StatesOff::NotForThisGame));
            assert_eq!(
                rig.session.save_state(1),
                Err(StateRequestError::Off(StatesOff::NotForThisGame))
            );
            assert!(rig.session.take_state_event().is_none());
            assert!(!states_dir(dir).exists());
        }
    );
}

#[test]
fn a_slot_out_of_range_is_refused() {
    with_script!("a_slot_out_of_range_is_refused", SCRIPT, |dir| {
        let mut rig = Rig::launch(dir, setup(false));
        assert_eq!(rig.session.save_state(0), Err(StateRequestError::NoSlot(0)));
        assert_eq!(
            rig.session.load_state(11),
            Err(StateRequestError::NoSlot(11))
        );
        assert_eq!(rig.session.undo_load(), Err(StateRequestError::NoUndo));
    });
}

/// A file of a state for slot `slot` with this header and payload.
fn write_slot(dir: &Path, slot: u8, header: &StateHeader, state: &[u8]) {
    let mut bytes = Vec::new();
    encode(header, state, &mut bytes).expect("encode");
    std::fs::create_dir_all(states_dir(dir)).unwrap();
    std::fs::write(states_dir(dir).join(format!("slot-{slot:02}.state")), bytes).unwrap();
}

fn header_like(rig: &Rig) -> StateHeader {
    let info = rig.session.host().system_info();
    StateHeader {
        saved_at_s: 0,
        sequence: 1,
        disc: None,
        core_id: info.name.clone(),
        core_version: info.version.clone(),
        platform: std::env::consts::ARCH.to_owned(),
        game: GAME.to_owned(),
        picture: Some(StatePicture::black()),
    }
}

/// Every bad file case of the spec, section 7: the right slot view, the
/// right fault at a load, the game goes on, and the file is kept.
#[test]
fn bad_files_give_their_fault_and_are_kept() {
    with_script!("bad_files_give_their_fault_and_are_kept", SCRIPT, |dir| {
        let mut rig = Rig::launch(dir, setup(false));
        let header = header_like(&rig);
        let size = rig.session.host_mut().state_size().expect("size");
        let good: Vec<u8> = vec![0; size];
        // 1: cut off. 2: random bytes. 3: another version. 4: another
        // game. 5: a state of a wrong size. 6: a bad payload checksum.
        write_slot(
            dir,
            3,
            &StateHeader {
                core_version: "0.0 other".to_owned(),
                ..header.clone()
            },
            &good,
        );
        write_slot(
            dir,
            4,
            &StateHeader {
                game: "test/Other".to_owned(),
                ..header.clone()
            },
            &good,
        );
        write_slot(dir, 5, &header, &good[..size - 1]);
        write_slot(dir, 6, &header, &good);
        write_slot(dir, 1, &header, &good);
        let one = states_dir(dir).join("slot-01.state");
        let bytes = std::fs::read(&one).unwrap();
        std::fs::write(&one, &bytes[..bytes.len() - 3]).unwrap();
        std::fs::write(states_dir(dir).join("slot-02.state"), [0x42u8; 777]).unwrap();
        let six = states_dir(dir).join("slot-06.state");
        let mut bytes = std::fs::read(&six).unwrap();
        let last = bytes.len() - 2;
        bytes[last] ^= 0x55;
        std::fs::write(&six, &bytes).unwrap();
        // The list of the launch ran before the files: list again with a
        // save into slot 10.
        rig.open_menu();
        rig.session.save_state(10).expect("save");
        assert!(matches!(
            wait_event(&mut rig),
            StateEvent::Saved { slot: 10, .. }
        ));
        wait_slots(&mut rig, |s| matches!(s[9], SlotView::Used { .. }));
        let slots = rig.session.states().unwrap().slots.clone();
        assert!(
            matches!(slots[0], SlotView::Bad(StateFault::Damaged(_))),
            "{:?}",
            slots[0]
        );
        assert!(
            matches!(slots[1], SlotView::Bad(StateFault::Damaged(_))),
            "{:?}",
            slots[1]
        );
        assert_eq!(slots[2], SlotView::Bad(StateFault::OtherVersion));
        assert_eq!(slots[3], SlotView::Bad(StateFault::OtherGame));
        assert!(
            matches!(slots[4], SlotView::Used { .. }),
            "the header of 5 is good"
        );
        let expect = [
            (
                1,
                LoadFault::File(StateFault::Damaged(
                    "the file size does not match its header",
                )),
            ),
            (3, LoadFault::File(StateFault::OtherVersion)),
            (4, LoadFault::File(StateFault::OtherGame)),
            (5, LoadFault::Refused),
            (7, LoadFault::Missing),
        ];
        for (slot, fault) in expect {
            rig.session.load_state(slot).expect("load");
            let event = wait_event(&mut rig);
            assert_eq!(
                event,
                StateEvent::LoadFailed {
                    slot: Some(slot),
                    fault
                },
                "slot {slot}"
            );
        }
        for slot in [2, 6] {
            rig.session.load_state(slot).expect("load");
            let event = wait_event(&mut rig);
            assert!(
                matches!(
                    event,
                    StateEvent::LoadFailed {
                        fault: LoadFault::File(StateFault::Damaged(_)),
                        ..
                    }
                ),
                "slot {slot}: {event:?}"
            );
        }
        assert!(!rig.session.states().unwrap().undo, "no load took place");
        for slot in 1..=6 {
            assert!(
                states_dir(dir)
                    .join(format!("slot-{slot:02}.state"))
                    .is_file(),
                "slot {slot} is kept"
            );
        }
        rig.session.resume();
        rig.run(3);
        assert!(!rig.session.ended());
    });
}

/// The save RAM rule: before the first load, the save of that moment
/// becomes the backup, and the event says it once.
#[test]
fn a_load_keeps_the_newer_save_as_the_backup() {
    with_script!("a_load_keeps_the_newer_save_as_the_backup", SCRIPT, |dir| {
        std::fs::create_dir_all(dir.join("saves")).unwrap();
        std::fs::write(dir.join("saves/game.srm"), [1u8; 32]).unwrap();
        let mut rig = Rig::launch(dir, setup(false));
        rig.open_menu();
        rig.session.save_state(1).expect("save");
        assert!(matches!(wait_event(&mut rig), StateEvent::Saved { .. }));
        rig.session.resume();
        // The core writes save RAM byte 0 at its frame 200.
        rig.run(220);
        rig.open_menu();
        rig.session.load_state(1).expect("load");
        assert_eq!(
            wait_event(&mut rig),
            StateEvent::Loaded {
                slot: Some(1),
                first_with_save_ram: true
            }
        );
        rig.session.load_state(1).expect("load");
        assert_eq!(
            wait_event(&mut rig),
            StateEvent::Loaded {
                slot: Some(1),
                first_with_save_ram: false
            }
        );
        let report = rig.session.quit();
        assert_eq!(
            report.save_stats.backups, 1,
            "the second load finds no newer save than the first load left"
        );
        let backup = std::fs::read(dir.join("saves/game.srm.bak")).unwrap();
        assert_eq!(
            backup[0], 7,
            "the save of the moment before the load is the backup"
        );
        let save = std::fs::read(dir.join("saves/game.srm")).unwrap();
        assert_eq!(save[0], 1, "the save RAM of the state is in the file now");
    });
}

/// A state holds its disc, and a load puts that disc back.
#[test]
fn a_load_puts_the_disc_of_the_state_back() {
    with_script!(
        "a_load_puts_the_disc_of_the_state_back",
        DISC_SCRIPT,
        |dir| {
            let setup = Setup {
                more_discs: vec![dir.join("b.chd"), dir.join("c.chd")],
                ..setup(false)
            };
            let mut rig = Rig::launch(dir, setup);
            rig.open_menu();
            rig.session.change_disc(1).unwrap();
            assert_eq!(rig.session.states_off(), Some(StatesOff::TrayOpen));
            assert_eq!(
                rig.session.save_state(1),
                Err(StateRequestError::Off(StatesOff::TrayOpen))
            );
            rig.session.resume();
            rig.run(70);
            rig.open_menu();
            rig.session.save_state(1).expect("save");
            assert!(matches!(wait_event(&mut rig), StateEvent::Saved { .. }));
            rig.session.change_disc(2).unwrap();
            rig.session.load_state(1).expect("load");
            assert!(matches!(wait_event(&mut rig), StateEvent::Loaded { .. }));
            assert_eq!(
                rig.session.discs(),
                Some(DiscState {
                    count: 3,
                    index: 1,
                    tray_open: false
                })
            );
            assert_eq!(
                rig.session.states_off(),
                None,
                "the change of disc ended with the load"
            );
        }
    );
}

/// "Resume on start": the quit writes the resume state, and a new process
/// continues from it. The second half runs in its own process, as a
/// restart of NEPTRON does.
#[test]
fn a_resume_state_continues_the_game_after_a_restart() {
    with_script!(
        "a_resume_state_continues_the_game_after_a_restart",
        SCRIPT,
        |dir| {
            let mut rig = Rig::launch(dir, setup(true));
            assert_eq!(rig.session.resume_outcome(), Some(&ResumeOutcome::NoState));
            rig.run(50);
            rig.open_menu();
            rig.session.resume();
            let next = hashes(&mut rig, 30);
            rig.open_menu();
            rig.session.save_state(2).expect("save");
            assert!(matches!(wait_event(&mut rig), StateEvent::Saved { .. }));
            rig.session.set_resume_on_quit(true);
            rig.session.resume();
            let after_quit = hashes(&mut rig, 1)[0];
            // The resume state is the moment of the quit: after the frame
            // above.
            let report = rig.session.quit();
            assert_eq!(report.resume, Some(Ok(())));
            assert!(states_dir(dir).join("resume.state").is_file());
            std::fs::write(dir.join("expect"), format!("{after_quit} {}", next[0])).unwrap();
            second_process("second_half_of_the_resume_test", dir);
        }
    );
}

/// The second process of the test above. Alone, it does nothing.
#[test]
#[ignore = "the second process of a_resume_state_continues_the_game_after_a_restart"]
fn second_half_of_the_resume_test() {
    let Some(dir) = script_dir() else {
        return;
    };
    let text = std::fs::read_to_string(dir.join("expect")).unwrap();
    let (after_quit, _) = text.split_once(' ').unwrap();
    let after_quit: u64 = after_quit.parse().unwrap();
    let mut rig = Rig::launch(&dir, setup(true));
    assert_eq!(rig.session.resume_outcome(), Some(&ResumeOutcome::Resumed));
    let frame = rig.session.last_frame().expect("frame");
    let quit_frame = (0..100_000)
        .find(|&n| expected(&frame, n, 0) == after_quit)
        .expect("the frame of the quit");
    let settle = last_hash(&rig);
    let frame = rig.session.last_frame().expect("frame");
    assert_ne!(
        settle,
        expected(&frame, quit_frame + 1, 0),
        "the first frame after the resume is not shown"
    );
    let first = hashes(&mut rig, 1);
    let frame = rig.session.last_frame().expect("frame");
    assert_eq!(
        first[0],
        expected(&frame, quit_frame + 2, 0),
        "the game goes on from the quit"
    );
    assert_eq!(rig.session.counters().after_load_hidden_pictures, 1);
    // Slot 2 of the first process loads here too: a load after a restart.
    rig.open_menu();
    wait_slots(&mut rig, |s| matches!(s[1], SlotView::Used { .. }));
    rig.session.load_state(2).expect("load");
    assert!(matches!(
        wait_event(&mut rig),
        StateEvent::Loaded { slot: Some(2), .. }
    ));
    std::fs::write(dir.join("second-done"), "").unwrap();
}

#[test]
fn a_damaged_resume_state_starts_the_game_as_usual() {
    with_script!(
        "a_damaged_resume_state_starts_the_game_as_usual",
        SCRIPT,
        |dir| {
            std::fs::create_dir_all(states_dir(dir)).unwrap();
            std::fs::write(
                states_dir(dir).join("resume.state"),
                b"NEPSTATE and nothing",
            )
            .unwrap();
            let mut rig = Rig::launch(dir, setup(true));
            assert!(matches!(
                rig.session.resume_outcome(),
                Some(ResumeOutcome::Failed(LoadFault::File(StateFault::Damaged(
                    _
                ))))
            ));
            rig.run(3);
            assert!(!rig.session.ended());
            assert!(
                states_dir(dir).join("resume.state").is_file(),
                "the file is kept"
            );
            let report = rig.session.quit();
            assert_eq!(report.resume, None, "the setting is off for the quit");
        }
    );
}

/// The folder of the script that the parent gave this process.
fn script_dir() -> Option<PathBuf> {
    let path = std::env::var_os(SCRIPT_ENV)?;
    Some(PathBuf::from(path).parent()?.to_owned())
}

/// Runs the test `name` of this module in a new process, with the script
/// of `dir`, and checks that it finished.
fn second_process(name: &str, dir: &Path) {
    let test = format!("states::{name}");
    let status = Command::new(std::env::current_exe().expect("the test binary"))
        .args([
            &test,
            "--exact",
            "--include-ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(SCRIPT_ENV, dir.join("game.ntc"))
        .status()
        .expect("start the second process");
    assert!(status.success(), "the second process failed");
    assert!(
        dir.join("second-done").exists(),
        "the second process ran no test"
    );
}

/// One step of the random sequence.
#[derive(Debug, Clone, Copy)]
enum Step {
    Frames(u32),
    Save(u8),
    Load(u8),
    Undo,
}

/// The model: the frame of the test core of each slot and of the undo
/// state, and the offset from the core runs of the session to the frame
/// of the test core, which a load changes.
#[derive(Debug, Default)]
struct Model {
    slots: [Option<u64>; 4],
    undo: Option<u64>,
    offset: i64,
}

impl Model {
    /// The frame of the test core that runs next.
    fn moment(&self, rig: &Rig) -> u64 {
        core_runs(rig).wrapping_add_signed(self.offset)
    }

    /// The core is now at `frame`.
    fn set(&mut self, rig: &Rig, frame: u64) {
        self.offset = frame as i64 - core_runs(rig) as i64;
    }
}

/// The seeds of the random sequence. A failing seed prints its steps.
const SEEDS: [u64; 4] = [1, 7, 42, 2026];
/// Steps of each sequence.
const STEPS: usize = 30;

fn split_mix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn steps(seed: u64) -> Vec<Step> {
    let mut s = seed;
    (0..STEPS)
        .map(|_| {
            let slot = (split_mix(&mut s) % 4) as u8 + 1;
            match split_mix(&mut s) % 5 {
                0 => Step::Frames((split_mix(&mut s) % 20) as u32 + 1),
                1 | 2 => Step::Save(slot),
                3 => Step::Load(slot),
                _ => Step::Undo,
            }
        })
        .collect()
}

/// A long random sequence of save, load, undo, replace and frames against
/// the model, for each seed in a new folder of slots: after each step the
/// slots and the undo flag match the model, and after each load or undo
/// the next frame of the core is the frame of the model.
#[test]
fn a_random_sequence_of_states_follows_the_model() {
    with_script!(
        "a_random_sequence_of_states_follows_the_model",
        SCRIPT,
        |dir| {
            let mut rig = Rig::launch(dir, setup(false));
            let mut model = Model::default();
            rig.open_menu();
            for seed in SEEDS {
                let sequence = steps(seed);
                // Each seed starts with four empty slots: the test removes
                // the files of the seed before.
                for slot in 1..=4 {
                    let path = states_dir(dir).join(format!("slot-{slot:02}.state"));
                    if path.exists() {
                        std::fs::remove_file(path).unwrap();
                    }
                }
                model.slots = [None; 4];
                for (i, step) in sequence.iter().enumerate() {
                    let trace = format!("seed {seed}, step {i}, steps {:?}", &sequence[..=i]);
                    let hidden = rig.session.counters().after_load_hidden_pictures;
                    let mut loaded = false;
                    match *step {
                        Step::Frames(n) => {
                            rig.session.resume();
                            rig.run(u64::from(n));
                            rig.open_menu();
                        }
                        Step::Save(slot) => {
                            let moment = model.moment(&rig);
                            rig.session
                                .save_state(slot)
                                .unwrap_or_else(|e| panic!("{trace}: {e}"));
                            let event = wait_event(&mut rig);
                            assert!(
                                matches!(event, StateEvent::Saved { .. }),
                                "{trace}: {event:?}"
                            );
                            model.slots[usize::from(slot - 1)] = Some(moment);
                        }
                        Step::Load(slot) => {
                            let before = model.moment(&rig);
                            rig.session
                                .load_state(slot)
                                .unwrap_or_else(|e| panic!("{trace}: {e}"));
                            let event = wait_event(&mut rig);
                            match model.slots[usize::from(slot - 1)] {
                                Some(saved) => {
                                    assert!(
                                        matches!(event, StateEvent::Loaded { .. }),
                                        "{trace}: {event:?}"
                                    );
                                    model.undo = Some(before);
                                    // The first frame after the load ran
                                    // at the load, not shown.
                                    model.set(&rig, saved + 1);
                                    loaded = true;
                                }
                                None => assert_eq!(
                                    event,
                                    StateEvent::LoadFailed {
                                        slot: Some(slot),
                                        fault: LoadFault::Missing
                                    },
                                    "{trace}"
                                ),
                            }
                        }
                        Step::Undo => match model.undo.take() {
                            Some(before) => {
                                rig.session
                                    .undo_load()
                                    .unwrap_or_else(|e| panic!("{trace}: {e}"));
                                let event = wait_event(&mut rig);
                                assert!(
                                    matches!(event, StateEvent::Loaded { slot: None, .. }),
                                    "{trace}: {event:?}"
                                );
                                model.set(&rig, before + 1);
                                loaded = true;
                            }
                            None => assert_eq!(
                                rig.session.undo_load(),
                                Err(StateRequestError::NoUndo),
                                "{trace}"
                            ),
                        },
                    }
                    let want = model.slots;
                    wait_slots(&mut rig, |s| {
                        want.iter()
                            .zip(s)
                            .all(|(m, view)| m.is_none() || matches!(view, SlotView::Used { .. }))
                    });
                    assert_eq!(
                        rig.session.states().unwrap().undo,
                        model.undo.is_some(),
                        "{trace}"
                    );
                    if loaded {
                        assert_eq!(
                            rig.session.counters().after_load_hidden_pictures,
                            hidden + 1,
                            "{trace}"
                        );
                        let moment = model.moment(&rig);
                        rig.session.resume();
                        rig.run(1);
                        let frame = rig.session.last_frame().expect("frame");
                        assert_eq!(
                            frame_hash(&frame),
                            expected(&frame, moment, 0),
                            "{trace}: the next frame is not frame {moment}"
                        );
                        rig.open_menu();
                    }
                }
            }
        }
    );
}

/// A load in the silent time of an earlier load starts the rule again:
/// one more hidden picture, and 6 silent frames from the second load.
#[test]
fn a_load_during_the_silent_time_starts_the_rule_again() {
    with_script!(
        "a_load_during_the_silent_time_starts_the_rule_again",
        SCRIPT,
        |dir| {
            let mut rig = Rig::launch(dir, setup(false));
            rig.open_menu();
            rig.session.save_state(1).expect("save");
            assert!(matches!(wait_event(&mut rig), StateEvent::Saved { .. }));
            rig.session.load_state(1).expect("load");
            assert!(matches!(wait_event(&mut rig), StateEvent::Loaded { .. }));
            rig.session.resume();
            rig.run(3);
            rig.open_menu();
            let held = rig.session.counters().after_load_shaped_frames;
            rig.session.load_state(1).expect("load");
            assert!(matches!(wait_event(&mut rig), StateEvent::Loaded { .. }));
            rig.session.resume();
            rig.run(20);
            let c = rig.session.counters();
            assert_eq!(c.after_load_hidden_pictures, 2);
            assert_eq!(
                c.after_load_shaped_frames - held,
                u64::from(neptron_session::AFTER_LOAD_SILENT_FRAMES) + 2,
                "the second load starts the silent time again"
            );
        }
    );
}

/// A GLES 2 test core that makes states.
const GL_STATES_SCRIPT: &str =
    "neptron-testcore 9\nstates\nhw_render gles2 2 0\ngeometry 320 240 0\n";

/// The start rule on a GL core: the first frame after the load runs in
/// the core context at the load, and no present shows the image while it
/// holds that frame (the app draws the opaque quick menu over those
/// presents). The next frame of the loop is the first that shows the
/// game.
#[test]
fn on_a_gl_core_the_first_frame_after_a_load_is_never_presented() {
    with_script!(
        "on_a_gl_core_the_first_frame_after_a_load_is_never_presented",
        GL_STATES_SCRIPT,
        |dir| {
            let setup = Setup {
                display: neptron_testkit::DisplayOptions {
                    core_offer: Some(neptron_backend::ContextOffer {
                        gles: Some(neptron_backend::GlVersion::new(3, 2)),
                        gl_core: None,
                        gl_compatibility: None,
                    }),
                    ..neptron_testkit::DisplayOptions::default()
                },
                ..setup(false)
            };
            let mut rig = Rig::launch(dir, setup);
            assert!(rig.session.hw_request().is_some(), "a GL core");
            rig.run(5);
            rig.open_menu();
            rig.session.save_state(1).expect("save");
            assert!(matches!(wait_event(&mut rig), StateEvent::Saved { .. }));
            let calls_before = rig.display.core_calls().len();
            let presents_before = rig.display.frames().len();
            rig.session.load_state(1).expect("load");
            assert!(matches!(wait_event(&mut rig), StateEvent::Loaded { .. }));
            let calls = rig.display.core_calls();
            let begins = calls[calls_before..]
                .iter()
                .filter(|r| matches!(r.call, neptron_testkit::CoreCall::Begin(Ok(()))))
                .count();
            // The undo state, the load, and the hidden frame each ran in
            // the context.
            assert!(begins >= 3, "{:?}", &calls[calls_before..]);
            assert_eq!(rig.session.counters().after_load_hidden_pictures, 1);
            // The frame that took the load presented after it, and so does
            // each paused frame after it.
            rig.run(2);
            let frames = rig.display.frames();
            assert!(frames.len() > presents_before);
            assert!(
                frames[frames.len() - 3..]
                    .iter()
                    .all(|f| f.scene.game.is_none()),
                "no present shows the image while it holds the hidden frame"
            );
            rig.session.resume();
            rig.run(1);
            let last = rig.display.frames().last().cloned().expect("a frame");
            assert!(
                last.scene.game.is_some(),
                "the next frame of the core shows"
            );
            assert!(!rig.session.ended());
        }
    );
}
