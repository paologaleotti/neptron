//! The save states through the frontend (`docs/spec/save-states.md`): each
//! menu path of the quick menu, the question before a replace, the undo,
//! the notices, the rows of a core with no states, a kept bad file, and
//! "Continue next time" across a quit and a new run.

use neptron::NextRun;
use neptron::Outcome;
use neptron::relaunch::GameRef;
use neptron::state_pages::{
    DAMAGED, EMPTY, LOAD_STATE_LABEL, NO_STATES_YET, NOT_FOR_THIS_GAME, SAVE_RAM_NOTICE,
    SAVE_STATE_LABEL, UNDO_LOAD_LABEL,
};
use neptron_types::Control;
use neptron_ui::snapshot::MenuItem;

use crate::rig::{Rig, in_child, in_child_with, in_children, test_name};

fn game() -> NextRun {
    NextRun {
        pads: Vec::new(),
        game: Some(GameRef {
            system: "nes".to_owned(),
            path: "nes/Test Game.nes".to_owned(),
        }),
        notice: None,
    }
}

/// The run of the test game, after the scan of the start, with the quick
/// menu open.
fn in_menu(rig: &mut Rig) {
    rig.boot(Some(game()));
    assert!(rig.shell().in_game());
    rig.scanned();
    rig.frames(30);
    rig.open_menu();
    rig.frames(1);
    assert_eq!(rig.screen(), "quick-menu");
}

fn rows(rig: &mut Rig) -> Vec<MenuItem> {
    rig.shell().snapshot().settings.rows.clone()
}

fn row(rig: &mut Rig, label: &str) -> MenuItem {
    rows(rig)
        .into_iter()
        .find(|r| r.label == label)
        .unwrap_or_else(|| panic!("no row {label}"))
}

fn slot_file(rig: &Rig, slot: u8) -> std::path::PathBuf {
    rig.paths
        .saves("nes")
        .join("Test Game.states")
        .join(format!("slot-{slot:02}.state"))
}

/// Opens the page of the quick menu row `label`.
fn open(rig: &mut Rig, label: &str) {
    rig.focus(label);
    rig.tap(&[Control::A]);
    rig.frames(2);
}

/// Runs frames until the slot row `label` shows a state: the worker
/// writes the file on its own thread, so the bound is real time.
fn until_saved(rig: &mut Rig, label: &str) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let shown = rows(rig).into_iter().find(|r| r.label == label);
        let done = shown.is_some_and(|r| r.is_enabled() && r.note.as_deref() != Some(EMPTY));
        if done {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{label} was not saved: {}",
            on_show(rig)
        );
        rig.frames(1);
    }
}

/// Runs frames until the screen is `screen`, in real time for the worker.
fn until_screen(rig: &mut Rig, screen: &str) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while rig.screen() != screen {
        assert!(
            std::time::Instant::now() < deadline,
            "no screen {screen}: {}",
            on_show(rig)
        );
        rig.frames(1);
    }
}

/// The screen on show and the rows of the page, for a failure message.
fn on_show(rig: &mut Rig) -> String {
    let rows: Vec<String> = rows(rig)
        .iter()
        .map(|r| {
            let state = r.unavailable.as_deref().or(r.note.as_deref());
            format!("{} ({})", r.label, state.unwrap_or("-"))
        })
        .collect();
    format!("screen {}, rows {rows:?}", rig.screen())
}

#[test]
#[ignore = "tier 2"]
fn save_a_state_load_it_and_undo_the_load() {
    let name = test_name(module_path!(), "save_a_state_load_it_and_undo_the_load");
    in_child(&name, |dir| {
        let mut rig = Rig::new(dir);
        in_menu(&mut rig);
        assert_eq!(
            row(&mut rig, LOAD_STATE_LABEL).unavailable.as_deref(),
            Some(NO_STATES_YET)
        );
        assert!(rows(&mut rig).iter().all(|r| r.label != UNDO_LOAD_LABEL));
        open(&mut rig, SAVE_STATE_LABEL);
        let slots = rows(&mut rig);
        assert_eq!(slots.len(), 10);
        assert!(slots.iter().all(|r| r.note.as_deref() == Some(EMPTY)));
        assert!(slots.iter().all(|r| r.picture.is_some()));
        rig.focus("Slot 1");
        rig.tap(&[Control::A]);
        until_saved(&mut rig, "Slot 1");
        assert!(slot_file(&rig, 1).is_file());
        let saved = row(&mut rig, "Slot 1");
        assert!(saved.confirm.is_some(), "a used slot asks first");
        assert!(saved.picture.is_some_and(|p| p.width() == 64));
        // Back to the quick menu: Load state is enabled now.
        rig.tap(&[Control::B]);
        rig.frames(2);
        assert_eq!(rig.screen(), "quick-menu");
        assert_eq!(row(&mut rig, LOAD_STATE_LABEL).unavailable, None);
        open(&mut rig, LOAD_STATE_LABEL);
        assert_eq!(row(&mut rig, "Slot 2").unavailable.as_deref(), Some(EMPTY));
        rig.focus("Slot 1");
        rig.tap(&[Control::A]);
        // The menu closes and the game goes on from the state; the notice
        // waits for the next menu, since the game runs alone.
        until_screen(&mut rig, "game");
        let notices: Vec<String> = rig
            .shell()
            .snapshot()
            .notices
            .iter()
            .map(|n| n.text.clone())
            .collect();
        assert_eq!(notices, [SAVE_RAM_NOTICE]);
        // The menu again: the notice first, then the load can be undone,
        // once.
        rig.open_menu();
        rig.frames(1);
        assert_eq!(rig.screen(), "notice");
        rig.tap(&[Control::A]);
        assert_eq!(rig.screen(), "quick-menu");
        assert!(rows(&mut rig).iter().any(|r| r.label == UNDO_LOAD_LABEL));
        rig.focus(UNDO_LOAD_LABEL);
        rig.tap(&[Control::A]);
        until_screen(&mut rig, "game");
        rig.open_menu();
        rig.frames(1);
        assert!(rows(&mut rig).iter().all(|r| r.label != UNDO_LOAD_LABEL));
        assert!(
            rig.shell()
                .log_lines(200)
                .iter()
                .any(|l| l.starts_with("save state: Loaded { slot: None")),
            "{:?}",
            rig.shell().log_lines(200)
        );
        rig.finish();
    });
}

#[test]
#[ignore = "tier 2"]
fn a_save_onto_a_used_slot_asks_first() {
    let name = test_name(module_path!(), "a_save_onto_a_used_slot_asks_first");
    in_child(&name, |dir| {
        let mut rig = Rig::new(dir);
        in_menu(&mut rig);
        open(&mut rig, SAVE_STATE_LABEL);
        rig.focus("Slot 3");
        rig.tap(&[Control::A]);
        until_saved(&mut rig, "Slot 3");
        let first = std::fs::read(slot_file(&rig, 3)).expect("the state");
        rig.tap(&[Control::A]);
        assert_eq!(rig.screen(), "confirm-action");
        let tree = rig.tree();
        let labels: Vec<&str> = tree.rows.iter().map(|r| r.label.as_str()).collect();
        assert!(labels.contains(&"Replace this state?"), "{labels:?}");
        // The focus starts on Cancel.
        rig.tap(&[Control::A]);
        assert_eq!(rig.screen(), "page");
        assert_eq!(std::fs::read(slot_file(&rig, 3)).expect("kept"), first);
        rig.tap(&[Control::A]);
        rig.tap(&[Control::Right]);
        rig.tap(&[Control::A]);
        until_screen(&mut rig, "page");
        until_saved(&mut rig, "Slot 3");
        let second = std::fs::read(slot_file(&rig, 3)).expect("the new state");
        assert_ne!(second, first, "the slot holds the new moment");
        rig.finish();
    });
}

/// A replace that the worker cannot write: the box closes, and the notice
/// of a save that failed says so.
#[test]
#[ignore = "tier 2"]
fn a_replace_that_fails_closes_the_box_and_says_why() {
    let name = test_name(
        module_path!(),
        "a_replace_that_fails_closes_the_box_and_says_why",
    );
    in_child(&name, |dir| {
        let mut rig = Rig::new(dir);
        in_menu(&mut rig);
        open(&mut rig, SAVE_STATE_LABEL);
        rig.focus("Slot 3");
        rig.tap(&[Control::A]);
        until_saved(&mut rig, "Slot 3");
        // A file in place of the folder of the states: every write fails,
        // also for a user that may write anywhere.
        let folder = slot_file(&rig, 3).parent().expect("a folder").to_owned();
        std::fs::rename(&folder, folder.with_extension("moved")).expect("the move");
        std::fs::write(&folder, b"not a folder").expect("the file");
        rig.tap(&[Control::A]);
        rig.tap(&[Control::Right]);
        rig.tap(&[Control::A]);
        until_screen(&mut rig, "notice");
        let notices = rig.shell().snapshot().notices.clone();
        assert_eq!(notices.len(), 1, "{notices:?}");
        assert!(
            notices[0].text.starts_with("The state was not saved"),
            "{notices:?}"
        );
        rig.tap(&[Control::A]);
        assert_eq!(rig.screen(), "page", "the box closed with the failure");
        rig.finish();
    });
}

#[test]
#[ignore = "tier 2"]
fn a_kept_bad_file_shows_damaged_and_cannot_load() {
    let name = test_name(
        module_path!(),
        "a_kept_bad_file_shows_damaged_and_cannot_load",
    );
    in_child(&name, |dir| {
        let mut rig = Rig::new(dir);
        let file = slot_file(&rig, 2);
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folder");
        std::fs::write(&file, b"NEPSTATE and then nothing good").expect("a bad file");
        in_menu(&mut rig);
        assert_eq!(
            row(&mut rig, LOAD_STATE_LABEL).unavailable.as_deref(),
            Some(NO_STATES_YET)
        );
        open(&mut rig, SAVE_STATE_LABEL);
        let bad = row(&mut rig, "Slot 2");
        assert_eq!(bad.note.as_deref(), Some(DAMAGED));
        assert!(
            bad.confirm.is_some(),
            "a save onto the kept file asks first"
        );
        rig.focus("Slot 1");
        rig.tap(&[Control::A]);
        until_saved(&mut rig, "Slot 1");
        rig.tap(&[Control::B]);
        rig.frames(2);
        open(&mut rig, LOAD_STATE_LABEL);
        assert_eq!(
            row(&mut rig, "Slot 2").unavailable.as_deref(),
            Some(DAMAGED)
        );
        assert!(file.is_file(), "the bad file is kept");
        rig.finish();
    });
}

/// A core with no states: both rows are disabled with their reason.
const NO_STATES_SCRIPT: &str = "\
neptron-testcore 1
pixel_format rgb565
geometry 256 224 1333
save_ram 64
";

#[test]
#[ignore = "tier 2"]
fn a_core_with_no_states_disables_both_rows() {
    let name = test_name(module_path!(), "a_core_with_no_states_disables_both_rows");
    in_child_with(&name, NO_STATES_SCRIPT, |dir| {
        let mut rig = Rig::new(dir);
        in_menu(&mut rig);
        for label in [SAVE_STATE_LABEL, LOAD_STATE_LABEL] {
            assert_eq!(
                row(&mut rig, label).unavailable.as_deref(),
                Some(NOT_FOR_THIS_GAME),
                "{label}"
            );
        }
        rig.focus(SAVE_STATE_LABEL);
        rig.tap(&[Control::A]);
        assert_eq!(rig.screen(), "quick-menu", "a disabled row opens nothing");
        rig.finish();
    });
}

/// "Continue next time": run 0 turns it on for the game and quits; run 1
/// starts the game again and continues from the quit.
#[test]
#[ignore = "tier 2"]
fn resume_on_start_continues_the_game_after_a_quit() {
    let name = test_name(
        module_path!(),
        "resume_on_start_continues_the_game_after_a_quit",
    );
    in_children(&name, 2, |dir, stage| {
        let mut rig = Rig::new(dir);
        if stage == 0 {
            in_menu(&mut rig);
            rig.focus("Continue next time");
            rig.tap(&[Control::Right]);
            assert!(matches!(
                row(&mut rig, "Continue next time").value,
                neptron_ui::snapshot::SettingValue::Toggle(true)
            ));
            rig.focus("Quit game");
            rig.hold(&[Control::A]);
            rig.frames(1);
            rig.release(&[Control::A]);
            rig.frames(2);
            // The keep prompt: this game.
            assert_eq!(rig.screen(), "quick-menu/keep");
            rig.hold(&[Control::A]);
            let outcome = rig.until_end(10);
            rig.release(&[Control::A]);
            assert!(matches!(outcome, Outcome::Relaunch(_)), "{outcome:?}");
            let resume = rig
                .paths
                .saves("nes")
                .join("Test Game.states")
                .join("resume.state");
            assert!(resume.is_file(), "the quit keeps the place");
            rig.finish();
            return;
        }
        rig.boot(Some(game()));
        assert!(rig.shell().in_game());
        rig.scanned();
        rig.frames(30);
        let log = rig.shell().log_lines(200);
        assert!(
            log.iter().any(|l| l == "resume on start: Resumed"),
            "{log:?}"
        );
        // The start rule after the resume: one picture not shown, the
        // sound silent and ramped, and no underrun for the rate control.
        let counters = rig.shell().session_counters().expect("a game");
        assert_eq!(counters.after_load_hidden_pictures, 1);
        assert!(
            counters.after_load_shaped_frames
                > u64::from(neptron_session::AFTER_LOAD_SILENT_FRAMES),
            "{counters:?}"
        );
        let audio = rig.shell().audio_stats().expect("the audio");
        assert_eq!(audio.underruns, 0, "{audio:?}");
        rig.finish();
    });
}
