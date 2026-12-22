//! The buttons of the actions of a game (`docs/spec/controls.md`, section
//! 7.3) through the frontend: the change of one with the pad, the level of
//! a change, the way back, a damaged file, and the menus that no change
//! reaches.

use neptron::controls_page::CONTROLS_LABEL;
use neptron::game_controls::{NO_BUTTON, NOTHING_TO_RESET, RESET_ALL_LABEL, RESET_GAME_LABEL};
use neptron_input::{
    BLIND_RECOVERY_HOLD_NS, ControlTable, MAP_IDLE_TIMEOUT_NS, MAP_SKIP_HOLD_NS, PadButton,
    ScriptedPad,
};
use neptron_types::Control::{self, *};
use neptron_ui::snapshot::{Level, MappingStage, NoticeKind};
use neptron_video::{Phase, SafeReason};

use crate::controls::{
    SCRIPT, fight, fight_rig, keep, logged, open_controls, pad2_has_six_buttons, read, row, stick8,
    table, write,
};
use crate::players::pad;
use crate::rig::{Rig, in_child_with, in_children_with, test_name};

const PROMPT: &str = "pad-mapping/change";
const QUESTION: &str = "pad-mapping/shared";
const GAME_FILE: &str = "games/arcade/Fight.toml";
const SYSTEM_FILE: &str = "systems/arcade.toml";
const GLOBAL_FILE: &str = "global.toml";

/// The game `Fight` of the arcade system with a stick in port 0.
fn arcade(dir: &std::path::Path) -> (Rig, ScriptedPad) {
    let mut rig = fight_rig(dir, "arcade", "fbneo");
    let stick = rig.plug(stick8());
    (rig, stick)
}

fn start(rig: &mut Rig) {
    rig.boot(Some(fight("arcade")));
    assert!(rig.shell().in_game());
    rig.frames(5);
}

fn press(rig: &mut Rig, pad: ScriptedPad, button: PadButton) {
    rig.pads.set(pad, button, true);
    rig.frames(2);
    rig.pads.set(pad, button, false);
    rig.frames(2);
}

/// Opens the prompt of the action `words` with the keyboard.
fn prompt(rig: &mut Rig, words: &str) {
    rig.focus(words);
    rig.tap(&[A]);
    rig.frames(2);
    assert_eq!(rig.screen(), PROMPT, "{words}");
}

/// Gives `words` the button `button` of the pad, through the question.
fn swap(rig: &mut Rig, pad: ScriptedPad, words: &str, button: PadButton) {
    prompt(rig, words);
    press(rig, pad, button);
    assert_eq!(rig.screen(), QUESTION, "{words}");
    rig.tap(&[Right]);
    rig.tap(&[A]);
    rig.frames(2);
}

fn button(rig: &mut Rig, words: &str) -> (String, String, Level) {
    let row = row(rig, words);
    let button = row.button.expect("a button");
    (button.letter, button.place, row.source)
}

fn is(letter: &str, place: &str, level: Level) -> (String, String, Level) {
    (letter.to_owned(), place.to_owned(), level)
}

/// Accepts the reset `label` and its question.
fn reset(rig: &mut Rig, label: &str) {
    rig.focus(label);
    rig.tap(&[A]);
    rig.tap(&[Right]);
    rig.tap(&[A]);
    rig.frames(3);
}

/// The texts of the error notices that the player has now.
fn errors(rig: &mut Rig) -> Vec<String> {
    let snap = rig.shell().snapshot();
    let errors = snap.notices.iter().filter(|n| n.kind == NoticeKind::Error);
    errors.map(|n| n.text.clone()).collect()
}

/// Runs frames until `done`. The writer runs in real time, so the bound is
/// real time too.
fn wait_until(rig: &mut Rig, mut done: impl FnMut(&mut Rig) -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while !done(rig) {
        assert!(std::time::Instant::now() < deadline, "no end");
        rig.frames(1);
    }
}

/// Whether the core sees `letter` while the pad holds `button`.
fn core_reads(rig: &mut Rig, pad: ScriptedPad, button: PadButton, letter: &str) -> bool {
    let mut seen = false;
    rig.pads.set(pad, button, true);
    for _ in 0..5 {
        rig.frames(1);
        let log = rig.shell().core_log();
        seen |= log.iter().any(|l| l.contains(&format!(" {letter} 32767")));
    }
    rig.pads.set(pad, button, false);
    rig.frames(3);
    seen
}

#[test]
#[ignore = "tier 2"]
fn a_swap_acts_at_once_and_is_stored_for_the_game() {
    let name = test_name(
        module_path!(),
        "a_swap_acts_at_once_and_is_stored_for_the_game",
    );
    in_child_with(&name, SCRIPT, |dir| {
        let (mut rig, stick) = arcade(dir);
        start(&mut rig);
        open_controls(&mut rig);
        let strong = is("R", "top row 3", Level::Default);
        assert_eq!(button(&mut rig, "Strong Punch"), strong);

        // Cancel has the focus, and changes nothing.
        prompt(&mut rig, "Strong Punch");
        press(&mut rig, stick, PadButton::North);
        let view = rig.shell().snapshot().pad_mapping.clone();
        let Some(MappingStage::Shared { title, message }) = view.map(|v| v.stage) else {
            panic!("no question");
        };
        assert_eq!(title, "Top row 2 does Medium Punch");
        assert_eq!(
            message,
            "Swap: top row 2 does Strong Punch, top row 3 does Medium Punch."
        );
        rig.tap(&[A]);
        rig.frames(2);
        assert_eq!(button(&mut rig, "Strong Punch"), strong);

        // The same button changes nothing and asks nothing.
        prompt(&mut rig, "Strong Punch");
        press(&mut rig, stick, PadButton::RightShoulder);
        assert_eq!(button(&mut rig, "Strong Punch"), strong);

        swap(&mut rig, stick, "Strong Punch", PadButton::North);
        let at = |letter, place| is(letter, place, Level::Game);
        assert_eq!(button(&mut rig, "Strong Punch"), at("X", "top row 2"));
        assert_eq!(button(&mut rig, "Medium Punch"), at("R", "top row 3"));
        assert_eq!(table(&mut rig, 0).source(L), Some(X), "at once");

        keep(&mut rig, "This game");
        rig.finish();
        let text = read(&rig, GAME_FILE);
        assert!(text.contains("[controls.letters]"), "{text}");
        assert!(text.contains("l = \"x\"") && text.contains("x = \"moved_r_by_l\""));
    });
}

#[test]
#[ignore = "tier 2"]
fn a_button_that_the_game_does_not_name_swaps_with_no_question() {
    let name = test_name(
        module_path!(),
        "a_button_that_the_game_does_not_name_swaps_with_no_question",
    );
    in_child_with(&name, SCRIPT, |dir| {
        let (mut rig, stick) = arcade(dir);
        start(&mut rig);
        assert!(!core_reads(&mut rig, stick, PadButton::RightShoulder, "r2"));
        open_controls(&mut rig);
        prompt(&mut rig, "Strong Punch");
        // L2 of the stick is R2 of the game, which has no words.
        for value in [i16::MAX, 0] {
            rig.pads
                .set_axis(stick, neptron_input::PadAxis::LeftTrigger, value);
            rig.frames(2);
        }
        let place = is("L2", "bottom row 4", Level::Game);
        assert_eq!(button(&mut rig, "Strong Punch"), place);
        assert_eq!(table(&mut rig, 0).source(R2), Some(R));
        let session = rig.shell().snapshot().session.clone().expect("a game");
        assert_eq!(session.changed_controls, ["Strong Punch"]);
        keep(&mut rig, "This game");
        // The core of the test reports the triggers that it reads.
        assert!(core_reads(&mut rig, stick, PadButton::RightShoulder, "r2"));
        rig.finish();
    });
}

#[test]
#[ignore = "tier 2"]
fn the_menus_the_combination_and_the_hotkeys_ignore_the_buttons_of_a_game() {
    let name = test_name(
        module_path!(),
        "the_menus_the_combination_and_the_hotkeys_ignore_the_buttons_of_a_game",
    );
    in_child_with(&name, SCRIPT, |dir| {
        let (mut rig, stick) = arcade(dir);
        // A and B swapped, and Start and Select on other buttons.
        let stored = "schema_version = 1\n\n[controls.letters]\na = \"b\"\nb = \"a\"\nstart = \"x\"\nselect = \"\"\nup = \"down\"\ndown = \"up\"\nx = \"start\"\n";
        write(&rig, GAME_FILE, stored);
        let hold = "schema_version = 1\n\n[input]\nmenu_hold_start_seconds = 1\n";
        write(&rig, GLOBAL_FILE, hold);
        start(&mut rig);
        let controls = table(&mut rig, 0);
        assert_eq!(controls.source(A), Some(B));
        assert_eq!(controls.source(Start), Some(X));
        assert_eq!(controls.source(Select), None);

        // The combination reads the letters of the pad.
        for button in [PadButton::Back, PadButton::North] {
            rig.pads.set(stick, button, true);
        }
        rig.hold_for(BLIND_RECOVERY_HOLD_NS + 1_000_000_000);
        assert_eq!(rig.screen(), "game", "Select and the Start of the game");
        assert_eq!(rig.shell().guard().phase(), Phase::Confirmed);
        for button in [PadButton::Back, PadButton::North] {
            rig.pads.set(stick, button, false);
        }
        rig.frames(3);
        for button in [PadButton::Back, PadButton::Start] {
            rig.pads.set(stick, button, true);
        }
        rig.until(300, "the quick menu", |r| r.screen() == "quick-menu");
        for button in [PadButton::Back, PadButton::Start] {
            rig.pads.set(stick, button, false);
        }
        rig.frames(3);
        crate::tv::dismiss_notices(&mut rig);

        // Down goes down, A accepts and B goes back.
        let first = rig.focused();
        press(&mut rig, stick, PadButton::DPadDown);
        assert_ne!(rig.focused(), first);
        press(&mut rig, stick, PadButton::DPadUp);
        assert_eq!(rig.focused(), first);
        rig.focus(CONTROLS_LABEL);
        press(&mut rig, stick, PadButton::East);
        assert_eq!(rig.screen(), "page");
        // X on a row is the X of the pad, which is the Start of the game.
        rig.focus("Weak Kick");
        press(&mut rig, stick, PadButton::North);
        assert_eq!(table(&mut rig, 0).source(A), Some(A));
        assert_eq!(table(&mut rig, 0).source(B), Some(B));
        press(&mut rig, stick, PadButton::South);
        assert_eq!(rig.screen(), "quick-menu");
        press(&mut rig, stick, PadButton::South);
        assert_eq!(rig.screen(), "game");

        // The hold of Start alone reads the Start of the pad.
        rig.pads.set(stick, PadButton::North, true);
        rig.hold_for(2_000_000_000);
        assert_eq!(rig.screen(), "game", "the Start of the game");
        rig.pads.set(stick, PadButton::North, false);
        rig.frames(3);
        rig.pads.set(stick, PadButton::Start, true);
        rig.hold_for(1_200_000_000);
        assert_eq!(rig.screen(), "quick-menu", "the hold of Start");
        rig.pads.set(stick, PadButton::Start, false);
        rig.frames(3);

        // The blind recovery.
        for button in [PadButton::Back, PadButton::Start] {
            rig.pads.set(stick, button, true);
        }
        rig.hold_for(BLIND_RECOVERY_HOLD_NS + 100_000_000);
        let safe = Phase::Safe(SafeReason::Recovery);
        assert_eq!(rig.shell().guard().phase(), safe);
        for button in [PadButton::Back, PadButton::Start] {
            rig.pads.set(stick, button, false);
        }
        rig.finish();
    });
}

#[test]
#[ignore = "tier 2"]
fn the_answer_of_the_keep_prompt_moves_the_buttons_to_its_level() {
    let name = test_name(
        module_path!(),
        "the_answer_of_the_keep_prompt_moves_the_buttons_to_its_level",
    );
    in_children_with(&name, SCRIPT, 3, |dir, stage| {
        let (mut rig, stick) = arcade(dir);
        // An older button of this game is no change of this visit.
        let old = "schema_version = 1\n\n[controls.letters]\na = \"b\"\nb = \"a\"\n";
        write(&rig, GAME_FILE, old);
        for file in [SYSTEM_FILE, GLOBAL_FILE] {
            write(&rig, file, "schema_version = 1\n");
        }
        start(&mut rig);
        open_controls(&mut rig);
        swap(&mut rig, stick, "Strong Punch", PadButton::North);
        let session = rig.shell().snapshot().session.clone().expect("a game");
        assert_eq!(session.changed_controls, ["Medium Punch", "Strong Punch"]);
        let before = table(&mut rig, 0);
        let (answer, level) = [
            ("This game", Level::Game),
            ("System", Level::System),
            ("All games", Level::Global),
        ][stage as usize];
        keep(&mut rig, answer);
        assert_eq!(table(&mut rig, 0), before, "the game plays the same");

        // Nothing changed since, so the menu closes with no question.
        open_controls(&mut rig);
        let place = is("X", "top row 2", level);
        assert_eq!(button(&mut rig, "Strong Punch"), place);
        assert_eq!(button(&mut rig, "Weak Kick").2, Level::Game);
        rig.tap(&[B]);
        rig.tap(&[B]);
        rig.frames(2);
        assert_eq!(rig.screen(), "game");
        rig.finish();
        let files = [GAME_FILE, SYSTEM_FILE, GLOBAL_FILE];
        for (place, file) in files.into_iter().enumerate() {
            let text = read(&rig, file);
            let here = text.contains("l = \"x\"") && text.contains("x = \"moved_r_by_l\"");
            assert_eq!(here, place == stage as usize, "{file}: {text}");
        }
        assert!(read(&rig, GAME_FILE).contains("a = \"b\""));
    });
}

#[test]
#[ignore = "tier 2"]
fn a_hold_leaves_an_action_with_no_button_and_menu_brings_it_back() {
    let name = test_name(
        module_path!(),
        "a_hold_leaves_an_action_with_no_button_and_menu_brings_it_back",
    );
    in_child_with(&name, SCRIPT, |dir| {
        let (mut rig, stick) = arcade(dir);
        start(&mut rig);
        open_controls(&mut rig);
        prompt(&mut rig, "Strong Kick");
        rig.pads.set(stick, PadButton::East, true);
        rig.frames(2);
        rig.hold_for(MAP_SKIP_HOLD_NS + 100_000_000);
        assert_ne!(rig.screen(), PROMPT);
        let none = is("", NO_BUTTON, Level::Game);
        assert_eq!(button(&mut rig, "Strong Kick"), none);
        rig.pads.set(stick, PadButton::East, false);
        rig.frames(3);
        assert_eq!(rig.focused().as_deref(), Some("Strong Kick"));
        assert_ne!(rig.screen(), PROMPT, "the hold was no Accept");

        // The button of Strong Kick is free now: a change to it asks
        // nothing.
        prompt(&mut rig, "Weak Punch");
        rig.pads
            .set_axis(stick, neptron_input::PadAxis::RightTrigger, i16::MAX);
        rig.frames(2);
        rig.pads
            .set_axis(stick, neptron_input::PadAxis::RightTrigger, 0);
        rig.frames(2);
        let place = is("R2", "bottom row 3", Level::Game);
        assert_eq!(button(&mut rig, "Weak Punch"), place);

        rig.focus("Strong Kick");
        rig.tap(&[X]);
        rig.frames(2);
        let own = is("R2", "bottom row 3", Level::Default);
        assert_eq!(button(&mut rig, "Strong Kick"), own);
        let own = is("Y", "top row 1", Level::Default);
        assert_eq!(button(&mut rig, "Weak Punch"), own, "both rows go back");
        rig.tap(&[B]);
        rig.tap(&[B]);
        rig.frames(2);
        assert_eq!(rig.screen(), "game", "nothing is left to keep");
        rig.finish();
        assert!(!read(&rig, GAME_FILE).contains("letters"));
    });
}

#[test]
#[ignore = "tier 2"]
fn the_narrowest_level_wins_and_each_reset_removes_its_level() {
    let name = test_name(
        module_path!(),
        "the_narrowest_level_wins_and_each_reset_removes_its_level",
    );
    in_child_with(&name, SCRIPT, |dir| {
        let (mut rig, _) = arcade(dir);
        let letters = |button: &str| {
            format!(
                "schema_version = 1\n\n[controls]\n\n[controls.letters]\ny = \"{button}\"\n{button} = \"y\"\n"
            )
        };
        for (file, button) in [(GAME_FILE, "a"), (SYSTEM_FILE, "b"), (GLOBAL_FILE, "x")] {
            write(&rig, file, &letters(button));
        }
        start(&mut rig);
        open_controls(&mut rig);
        let source = |rig: &mut Rig| table(rig, 0).source(Y);
        let steps = [
            (RESET_GAME_LABEL, Some(A), Level::Game, GAME_FILE),
            ("Reset Test System", Some(B), Level::System, SYSTEM_FILE),
            (RESET_ALL_LABEL, Some(X), Level::Global, GLOBAL_FILE),
        ];
        for (label, wins, level, _) in steps {
            assert_eq!(source(&mut rig), wins);
            assert_eq!(button(&mut rig, "Weak Punch").2, level);
            assert!(row(&mut rig, label).is_enabled());

            // The question opens on the answer that changes nothing.
            rig.focus(label);
            rig.tap(&[A]);
            rig.tap(&[A]);
            rig.frames(2);
            assert_eq!(source(&mut rig), wins);

            reset(&mut rig, label);
            assert_ne!(source(&mut rig), wins, "{label}");
            let reason = row(&mut rig, label).unavailable;
            assert_eq!(reason.as_deref(), Some(NOTHING_TO_RESET));
        }
        assert_eq!(source(&mut rig), Some(Y));
        rig.finish();
        for (_, _, _, file) in steps {
            let text = read(&rig, file);
            assert!(!text.contains("letters"), "{file}: {text}");
        }
    });
}

#[test]
#[ignore = "tier 2"]
fn a_damaged_button_never_stops_the_game_and_the_page_can_change_it() {
    let name = test_name(
        module_path!(),
        "a_damaged_button_never_stops_the_game_and_the_page_can_change_it",
    );
    in_children_with(&name, SCRIPT, 3, |dir, stage| {
        let (mut rig, stick) = arcade(dir);
        let entries = "schema_version = 1\n\n[controls.letters]\nwheel = \"a\"\na = \"wheel\"\nb = 7\nl = \"x\"\nr = \"x\"\nleft_x = \"a\"\n";
        let text = [
            entries,
            "schema_version = 1\n\n[controls]\nletters = 3\n",
            "[controls.letters\nl = ",
        ][stage as usize];
        for file in [GAME_FILE, SYSTEM_FILE, GLOBAL_FILE] {
            write(&rig, file, text);
        }
        start(&mut rig);
        crate::tv::dismiss_notices(&mut rig);
        let now = table(&mut rig, 0);
        if stage == 0 {
            assert_eq!(now.source(L), Some(X));
            assert_eq!(now.source(R), None, "the later one lost its button");
            assert_eq!((now.source(A), now.source(B)), (Some(A), Some(B)));
            assert!(logged(&mut rig, "controls.letters.a = \"wheel\""));
            assert!(logged(&mut rig, "controls.letters.r"));
            open_controls(&mut rig);
            rig.focus("Strong Kick");
            rig.tap(&[X]);
            rig.frames(2);
            assert_eq!(button(&mut rig, "Strong Kick").2, Level::System);
            reset(&mut rig, RESET_GAME_LABEL);
        } else {
            assert_eq!(now.source(L), Some(R), "the layout");
            open_controls(&mut rig);
            swap(&mut rig, stick, "Strong Punch", PadButton::North);
            assert_eq!(table(&mut rig, 0).source(L), Some(X));
        }
        // The write of a file with an error fails, and the player has its
        // notice: the message comes on a frame, or with the end of the run.
        let mut told = errors(&mut rig);
        told.extend(rig.shell.take().expect("a run").finish());
        if stage == 0 {
            assert_eq!(told, [""; 0]);
        } else {
            assert!(told.iter().any(|t| t.contains("Fight.toml")), "{told:?}");
        }
        let after = read(&rig, GAME_FILE);
        match stage {
            0 => assert!(!after.contains("letters"), "{after}"),
            _ => assert_eq!(after, text, "a file with an error stays as it is"),
        }
    });
}

#[test]
#[ignore = "tier 2"]
fn a_level_with_only_damaged_buttons_can_be_reset() {
    let name = test_name(
        module_path!(),
        "a_level_with_only_damaged_buttons_can_be_reset",
    );
    in_child_with(&name, SCRIPT, |dir| {
        let (mut rig, _) = arcade(dir);
        let no_table = "schema_version = 1\n\n[controls]\nletters = 3\n";
        let no_letter = "schema_version = 1\n\n[controls.letters]\na = \"wheel\"\n";
        write(&rig, GAME_FILE, no_table);
        write(&rig, SYSTEM_FILE, no_letter);
        start(&mut rig);
        open_controls(&mut rig);
        for label in [RESET_GAME_LABEL, "Reset Test System"] {
            assert!(row(&mut rig, label).is_enabled(), "{label}");
            reset(&mut rig, label);
            assert!(!row(&mut rig, label).is_enabled(), "{label}");
        }
        assert!(!row(&mut rig, RESET_ALL_LABEL).is_enabled());
        rig.finish();
        for file in [GAME_FILE, SYSTEM_FILE] {
            let text = read(&rig, file);
            assert!(!text.contains("letters"), "{file}: {text}");
        }
    });
}

#[test]
#[ignore = "tier 2"]
fn a_move_to_a_file_that_cannot_be_written_leaves_the_buttons_in_the_game() {
    let name = test_name(
        module_path!(),
        "a_move_to_a_file_that_cannot_be_written_leaves_the_buttons_in_the_game",
    );
    in_child_with(&name, SCRIPT, |dir| {
        let (mut rig, stick) = arcade(dir);
        let broken = "[controls.letters\nl = ";
        write(&rig, SYSTEM_FILE, broken);
        start(&mut rig);
        crate::tv::dismiss_notices(&mut rig);
        open_controls(&mut rig);
        swap(&mut rig, stick, "Strong Punch", PadButton::North);
        let played = table(&mut rig, 0);
        keep(&mut rig, "System");
        wait_until(&mut rig, |rig| !errors(rig).is_empty());
        let told = errors(&mut rig);
        assert!(told.iter().any(|t| t.contains("arcade.toml")), "{told:?}");
        // The move comes back right after its message.
        rig.frames(5);
        assert_eq!(table(&mut rig, 0), played);
        open_controls(&mut rig);
        let place = is("X", "top row 2", Level::Game);
        assert_eq!(button(&mut rig, "Strong Punch"), place);
        rig.finish();
        assert_eq!(read(&rig, SYSTEM_FILE), broken);
        let text = read(&rig, GAME_FILE);
        assert!(text.contains("l = \"x\""), "{text}");
    });
}

/// Puts a pipe in the place of `file`, so a write of it waits until the test
/// gives the old content.
fn hold_file(rig: &Rig, file: &str) -> std::path::PathBuf {
    let path = rig.paths.config().join(file);
    if path.exists() {
        std::fs::remove_file(&path).expect("the settings file goes");
    }
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
    let made = std::process::Command::new("mkfifo").arg(&path).status();
    assert!(made.expect("mkfifo runs").success());
    path
}

#[test]
#[ignore = "tier 2"]
fn what_the_player_does_after_a_lost_move_stays_in_the_memory_and_in_the_file() {
    let name = test_name(
        module_path!(),
        "what_the_player_does_after_a_lost_move_stays_in_the_memory_and_in_the_file",
    );
    in_children_with(&name, SCRIPT, 3, |dir, stage| {
        let (mut rig, stick) = arcade(dir);
        // The stages share the folder, and a start would wait for the pipe.
        for file in [SYSTEM_FILE, GAME_FILE] {
            let path = rig.paths.config().join(file);
            if path.exists() {
                std::fs::remove_file(path).expect("the file of the stage before");
            }
        }
        start(&mut rig);
        crate::tv::dismiss_notices(&mut rig);
        let layout = table(&mut rig, 0);
        let pipe = hold_file(&rig, SYSTEM_FILE);
        open_controls(&mut rig);
        swap(&mut rig, stick, "Strong Punch", PadButton::North);
        keep(&mut rig, "System");
        open_controls(&mut rig);
        assert_eq!(button(&mut rig, "Strong Punch").2, Level::System);
        // The move waits for the pipe while the player goes on.
        let failures = match stage {
            0 => {
                swap(&mut rig, stick, "Weak Kick", PadButton::East);
                1
            }
            1 => {
                reset(&mut rig, "Reset Test System");
                1
            }
            _ => {
                swap(&mut rig, stick, "Strong Punch", PadButton::East);
                keep(&mut rig, "System");
                open_controls(&mut rig);
                2
            }
        };
        let played = table(&mut rig, 0);
        assert_eq!(played == layout, stage == 1);
        for _ in 0..failures {
            std::fs::write(&pipe, "[controls.letters\nl = ").expect("a reader");
            // A second text before the end of the read joins the first one.
            wait_until(&mut rig, |rig| !errors(rig).is_empty());
        }
        if stage == 1 {
            let old = "schema_version = 1\n\n[controls.letters]\na = \"b\"\n";
            std::fs::write(&pipe, old).expect("a reader");
        }
        let level = if stage == 1 {
            Level::Default
        } else {
            Level::Game
        };
        wait_until(&mut rig, |rig| {
            !errors(rig).is_empty() && button(rig, "Strong Punch").2 == level
        });
        rig.frames(5);
        assert_eq!(table(&mut rig, 0), played, "the game plays the same");
        assert!(!row(&mut rig, "Reset Test System").is_enabled());
        assert_eq!(row(&mut rig, RESET_GAME_LABEL).is_enabled(), stage != 1);
        let stored = rig
            .shell()
            .config()
            .every_letter(neptron_settings::Level::Game);
        // The notices have the failures already.
        rig.shell.take().expect("a run").finish();
        let text = read(&rig, GAME_FILE);
        for (letter, value) in stored {
            let line = value.map(|v| format!("\n{letter} = \"{v}\"\n"));
            match line {
                Some(line) => assert!(text.contains(&line), "{line} in {text}"),
                None => assert!(!text.contains(&format!("\n{letter} = ")), "{text}"),
            }
        }
        if stage == 1 {
            assert!(!read(&rig, SYSTEM_FILE).contains("letters"));
        }
    });
}

#[test]
#[ignore = "tier 2"]
fn a_game_file_that_keeps_its_buttons_keeps_its_reset() {
    let name = test_name(
        module_path!(),
        "a_game_file_that_keeps_its_buttons_keeps_its_reset",
    );
    in_child_with(&name, SCRIPT, |dir| {
        let (mut rig, stick) = arcade(dir);
        start(&mut rig);
        crate::tv::dismiss_notices(&mut rig);
        open_controls(&mut rig);
        swap(&mut rig, stick, "Strong Punch", PadButton::North);
        wait_until(&mut rig, |rig| read(rig, GAME_FILE).contains("l = \"x\""));
        let played = table(&mut rig, 0);
        write(&rig, GAME_FILE, "[controls.letters\nl = ");
        keep(&mut rig, "System");
        wait_until(&mut rig, |rig| !errors(rig).is_empty());
        rig.frames(5);
        assert_eq!(table(&mut rig, 0), played);
        open_controls(&mut rig);
        assert_eq!(button(&mut rig, "Strong Punch").2, Level::Game);
        assert!(row(&mut rig, RESET_GAME_LABEL).is_enabled());
        assert!(row(&mut rig, "Reset Test System").is_enabled());
        assert!(read(&rig, SYSTEM_FILE).contains("l = \"x\""));
    });
}

#[test]
#[ignore = "tier 2"]
fn a_swap_on_a_six_button_stick_names_no_button_that_it_does_not_have() {
    let script = "neptron-testcore 11\ncontrollers\n";
    let name = test_name(
        module_path!(),
        "a_swap_on_a_six_button_stick_names_no_button_that_it_does_not_have",
    );
    in_child_with(&name, script, |dir| {
        let (mut rig, stick) = arcade(dir);
        let identity = stick8().identity.0;
        let pads = format!(
            "version = 1\n\n[[controller]]\nidentity = \"{identity:016x}\"\nname = \"Stick\"\nkind = \"stick6\"\n"
        );
        write(&rig, "input/pads.toml", &pads);
        let rom = rig.paths.roms().join("arcade/Fight.ntc");
        std::fs::write(rom, script).expect("the game");
        start(&mut rig);
        open_controls(&mut rig);
        let none = |level| is("", NO_BUTTON, level);
        assert_eq!(button(&mut rig, "L2"), none(Level::Default));
        prompt(&mut rig, "L2");
        press(&mut rig, stick, PadButton::LeftShoulder);
        let view = rig.shell().snapshot().pad_mapping.clone();
        let Some(MappingStage::Shared { title, message }) = view.map(|v| v.stage) else {
            panic!("no question");
        };
        assert_eq!(title, "Top row 3 does L");
        assert_eq!(message, "Swap: top row 3 does L2, L has no button.");
        rig.tap(&[Right]);
        rig.tap(&[A]);
        rig.frames(2);
        let place = is("L", "top row 3", Level::Game);
        assert_eq!(button(&mut rig, "L2"), place);
        assert_eq!(button(&mut rig, "L"), none(Level::Game));
        rig.finish();
        assert!(read(&rig, GAME_FILE).contains("l = \"moved_l2_by_l2\""));
    });
}

#[test]
#[ignore = "tier 2"]
fn one_set_of_buttons_acts_for_both_players() {
    let name = test_name(module_path!(), "one_set_of_buttons_acts_for_both_players");
    in_child_with(&name, SCRIPT, |dir| {
        let (mut rig, stick) = arcade(dir);
        pad2_has_six_buttons(&rig);
        rig.plug(pad(2));
        start(&mut rig);
        assert_eq!(table(&mut rig, 1), ControlTable::SAME);
        open_controls(&mut rig);
        // The place that player 1 sees, on a stick with the Capcom layout.
        swap(&mut rig, stick, "Strong Punch", PadButton::North);
        for port in [0, 1] {
            assert_eq!(table(&mut rig, port).source(L), Some(X), "{port}");
        }
        assert_eq!(table(&mut rig, 0).source(X), Some(R));
        // The pad has no Capcom layout, and still one action for a button.
        let second = table(&mut rig, 1);
        let fed: Vec<Control> = neptron_input::LETTERS
            .into_iter()
            .filter_map(|button| second.fed_by(button))
            .collect();
        assert_eq!(fed.len(), neptron_input::LETTER_COUNT);
        assert_eq!(table(&mut rig, 2), ControlTable::SAME, "no controller");
        rig.finish();
    });
}

#[test]
#[ignore = "tier 2"]
fn a_game_with_no_words_shows_the_letters() {
    let script = "neptron-testcore 11\ncontrollers\n";
    let name = test_name(module_path!(), "a_game_with_no_words_shows_the_letters");
    in_child_with(&name, script, |dir| {
        let (mut rig, stick) = arcade(dir);
        let rom = rig.paths.roms().join("arcade/Fight.ntc");
        std::fs::write(rom, script).expect("the game");
        start(&mut rig);
        open_controls(&mut rig);
        for letter in ["A", "R3", "Start", "Right"] {
            assert!(row(&mut rig, letter).button.is_some(), "{letter}");
        }
        swap(&mut rig, stick, "A", PadButton::West);
        assert_eq!(table(&mut rig, 0).source(A), Some(Y));
        rig.finish();
    });
}

#[test]
#[ignore = "tier 2"]
fn the_prompt_ends_by_its_time_by_back_and_when_the_controller_goes() {
    let name = test_name(
        module_path!(),
        "the_prompt_ends_by_its_time_by_back_and_when_the_controller_goes",
    );
    in_child_with(&name, SCRIPT, |dir| {
        let (mut rig, stick) = arcade(dir);
        start(&mut rig);
        let before = table(&mut rig, 0);
        open_controls(&mut rig);

        prompt(&mut rig, "Weak Punch");
        rig.hold_for(MAP_IDLE_TIMEOUT_NS + 100_000_000);
        assert_ne!(rig.screen(), PROMPT, "the prompt");
        prompt(&mut rig, "Weak Punch");
        press(&mut rig, stick, PadButton::North);
        assert_eq!(rig.screen(), QUESTION);
        rig.hold_for(MAP_IDLE_TIMEOUT_NS + 100_000_000);
        assert_ne!(rig.screen(), QUESTION, "the question");
        prompt(&mut rig, "Weak Punch");
        rig.tap(&[B]);
        assert_ne!(rig.screen(), PROMPT, "back of the keyboard");
        assert_eq!(table(&mut rig, 0), before);

        // The pad drives the menu again after each end.
        press(&mut rig, stick, PadButton::DPadDown);
        assert_eq!(rig.focused().as_deref(), Some("Medium Punch"));

        prompt(&mut rig, "Weak Punch");
        rig.unplug(stick);
        rig.frames(5);
        assert_ne!(rig.screen(), PROMPT);
        let rows = rig.shell().snapshot().settings.rows.clone();
        assert!(rows.iter().all(|r| r.button.is_none()), "no controller");
        assert!(rows.iter().any(|r| r.label == RESET_GAME_LABEL));
        rig.finish();
    });
}
