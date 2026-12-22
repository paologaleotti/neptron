//! The mapping of a controller: its kind, the guided mapping of a generic
//! pad and of a known pad, the change of one button, the trial, then play
//! with the new map; every way out with no change; and the file in the
//! settings folder across a relaunch and a new start.

use neptron_backend::Clock;
use neptron_input::{DeviceIdentity, HatState, JoystickCounts, PadButton, PadInfo, ScriptedPad};
use neptron_types::Control;
use neptron_ui::snapshot::{DrawKind, MappingStage, PadLetter, PartLook, SettingValue};

use crate::players::{launch_from_the_list, pad, rows};
use crate::rig::{Rig, in_child, test_name};

/// The file of the controller layouts under the state folder.
const PAD_MAPS: &str = "config/input/pads.toml";

/// A pad with no mapping: 12 buttons, a hat and 2 axes.
const STICK: JoystickCounts = JoystickCounts {
    buttons: 12,
    hats: 1,
    axes: 2,
};

fn joystick() -> PadInfo {
    PadInfo {
        identity: DeviceIdentity::from_parts(&[b"remap joystick"]),
        path: DeviceIdentity::from_parts(&[b"/dev/input/event7"]),
        name: "USB Joystick".to_owned(),
    }
}

/// One answer to a prompt of the guided mapping.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Raw {
    /// A raw button of a joystick.
    Button(u8),
    /// A hat direction of a joystick.
    Hat(u8),
    /// A button of the standard layout of a scripted gamepad.
    Pad(PadButton),
    /// A button of a scripted gamepad held until the step is skipped.
    SkipPad(PadButton),
}

/// The step of the prompt on show, from 1, or `None` with no prompt.
pub(crate) fn step(rig: &mut Rig) -> Option<u32> {
    match stage(rig) {
        Some(MappingStage::Step { step, .. }) => Some(step),
        _ => None,
    }
}

/// The part of the mapping on show.
pub(crate) fn stage(rig: &mut Rig) -> Option<MappingStage> {
    let mapping = rig.shell().snapshot().pad_mapping.as_ref();
    mapping.map(|m| m.stage.clone())
}

/// True while the trial of a new map shows.
pub(crate) fn on_trial(rig: &mut Rig) -> bool {
    stage(rig) == Some(MappingStage::Trial)
}

fn set(rig: &mut Rig, pad: ScriptedPad, raw: Raw, down: bool) {
    match raw {
        Raw::Button(index) => rig.pads.set_joy_button(pad, index, down),
        Raw::Hat(bits) => {
            let hat = if down {
                HatState(bits)
            } else {
                HatState::default()
            };
            rig.pads.set_joy_hat(pad, hat);
        }
        Raw::Pad(button) | Raw::SkipPad(button) => rig.pads.set(pad, button, down),
    }
}

/// Answers the prompt on show with `raw`, and checks that the mapping
/// moves on.
pub(crate) fn answer(rig: &mut Rig, pad: ScriptedPad, raw: Raw) {
    let before = step(rig);
    assert!(before.is_some(), "no prompt for {raw:?}");
    set(rig, pad, raw, true);
    match raw {
        Raw::SkipPad(_) => {
            // The last step shows until its input is released.
            rig.until(300, "the skip", |r| {
                step(r) != before
                    || matches!(
                        stage(r),
                        Some(MappingStage::Step { note, .. }) if note == "Release every control."
                    )
            });
        }
        _ => rig.frames(2),
    }
    set(rig, pad, raw, false);
    rig.frames(2);
    let after = step(rig);
    assert!(
        after != before,
        "{raw:?} did not move the mapping on from {before:?}"
    );
}

/// Opens the page of the controller of the row `row` of the Input panel,
/// from home, with the keyboard.
pub(crate) fn open_pad_page(rig: &mut Rig, row: &str) {
    rig.scanned();
    rig.focus("Settings");
    rig.tap(&[Control::A]);
    rig.focus("Input");
    rig.tap(&[Control::A]);
    rig.focus(row);
    rig.tap(&[Control::A]);
    rig.frames(2);
    assert!(
        rig.tree().rows.iter().any(|r| r.label == "Map buttons"),
        "{:?}",
        rig.tree()
    );
}

/// Starts the mapping from the page on show, with the keyboard.
pub(crate) fn map_buttons(rig: &mut Rig) {
    rig.focus("Map buttons");
    rig.tap(&[Control::A]);
    rig.frames(2);
    assert_eq!(rig.screen(), "pad-mapping");
}

/// Presses `raw` for two frames.
fn press(rig: &mut Rig, pad: ScriptedPad, raw: Raw) {
    set(rig, pad, raw, true);
    rig.frames(2);
    set(rig, pad, raw, false);
    rig.frames(3);
}

/// The input of a row of the page on show, or the text of another row.
fn row(rig: &mut Rig, label: &str) -> Option<String> {
    let rows = &rig.shell().snapshot().settings.rows;
    let row = rows.iter().find(|r| r.label == label)?;
    match &row.value {
        SettingValue::Text(text) => Some(text.clone()),
        _ => row.note.clone(),
    }
}

/// Where the head of the page of a controller says its layout comes from.
fn layout(rig: &mut Rig) -> String {
    let head = rig.shell().snapshot().pad_page.expect("the head");
    head.layout.as_str().to_owned()
}

/// Opens the change of the button of `label` from the page on show.
fn change(rig: &mut Rig, label: &str) {
    rig.focus(label);
    rig.tap(&[Control::A]);
    rig.frames(2);
    assert_eq!(rig.screen(), "pad-mapping/change");
}

/// True when `control` of player 1 is held while `raw` is down.
fn gives(rig: &mut Rig, pad: ScriptedPad, raw: Raw, control: Control) -> bool {
    set(rig, pad, raw, true);
    rig.frames(2);
    let held = rig.shell().ports().expect("ports").is_held(0, control);
    set(rig, pad, raw, false);
    rig.frames(2);
    held
}

/// The answers of a full mapping of [`STICK`] as an 8-button stick: the
/// hat for the lever, and the buttons of the places from top row 1 to
/// Select. Button 0 is A and 3 is B, not their places in the generic
/// layout.
const STICK_ANSWERS: [Raw; 12] = [
    Raw::Hat(HatState::UP),
    Raw::Hat(HatState::RIGHT),
    Raw::Button(9),
    Raw::Button(8),
    Raw::Button(5),
    Raw::Button(4),
    Raw::Button(3),
    Raw::Button(0),
    Raw::Button(7),
    Raw::Button(6),
    Raw::Button(11),
    Raw::Button(10),
];

/// Answers `Set up` to the notice of a new controller, and takes the
/// proposed kind, with the keyboard.
fn set_up(rig: &mut Rig) {
    assert_eq!(rig.screen(), "notice");
    rig.tap(&[Control::Right]);
    rig.tap(&[Control::A]);
    rig.frames(2);
    assert_eq!(rig.screen(), "pad-mapping/kind");
    rig.tap(&[Control::A]);
    rig.frames(2);
    assert_eq!(rig.screen(), "pad-mapping");
    assert_eq!(step(rig), Some(1));
}

#[test]
#[ignore = "tier 2"]
fn a_generic_pad_is_mapped_from_its_notice_and_plays_with_its_map_after_a_relaunch_and_a_restart() {
    let name = test_name(
        module_path!(),
        "a_generic_pad_is_mapped_from_its_notice_and_plays_with_its_map_after_a_relaunch_and_a_restart",
    );
    in_child(&name, |dir| {
        let mut rig = Rig::new(dir);
        rig.boot(None);
        rig.plug(pad(1));
        rig.frames(2);
        let stick = rig.plug_joystick(joystick(), STICK);
        rig.frames(2);
        let notice = rig.shell().snapshot().notices[0].clone();
        assert_eq!(notice.title.as_deref(), Some("New controller"));
        rig.tap(&[Control::Right]);
        rig.tap(&[Control::A]);
        rig.frames(2);
        let proposed = MappingStage::Kind {
            focus: DrawKind::Stick8,
            note: "Proposed",
        };
        assert_eq!(stage(&mut rig), Some(proposed));
        rig.tap(&[Control::A]);
        rig.frames(2);
        assert_eq!(
            stage(&mut rig),
            Some(MappingStage::Step {
                prompt: "Press the lever up".to_owned(),
                step: 1,
                steps: 12,
                note: String::new(),
            })
        );
        for raw in STICK_ANSWERS {
            answer(&mut rig, stick, raw);
        }
        assert_eq!(rig.screen(), "pad-mapping/trial");
        assert_eq!(rig.focused().as_deref(), Some("Keep"));

        // The new map drives the trial: A on button 0, which the generic
        // layout reads as Y, keeps it.
        rig.joy_tap(stick, 0);
        rig.frames(4);
        assert!(stage(&mut rig).is_none());
        rig.pads.set_joy_button(stick, 0, true);
        rig.frames(2);
        let ports = rig.shell().ports().expect("ports");
        assert!(
            ports.is_held(1, Control::A),
            "button 0 is A of player 2 now"
        );
        rig.pads.set_joy_button(stick, 0, false);
        rig.frames(2);

        // Back to home from the keyboard, then a game: the next run reads
        // the file, and the map holds on the port of the pad.
        for _ in 0..4 {
            rig.tap(&[Control::B]);
        }
        let next = launch_from_the_list(&mut rig);
        rig.finish();
        let file = rig.state_file(PAD_MAPS);
        assert!(file.contains("a = \"b0\""), "{file}");
        assert!(file.contains("up = \"h0up\""), "{file}");
        assert!(file.contains("left = \"h0left\""), "from right: {file}");
        assert!(file.contains("kind = \"stick8\""), "{file}");
        assert!(
            !file.contains("l3"),
            "a control with no step has no key: {file}"
        );
        rig.boot(Some(next));
        assert!(rig.shell().in_game());
        rig.frames(30);
        let stick = rig.joysticks[0].2;
        rig.pads.set_joy_button(stick, 0, true);
        rig.frames(2);
        let ports = rig.shell().ports().expect("ports");
        assert!(ports.is_held(1, Control::A), "the game reads the map");
        assert!(!ports.is_held(1, Control::Y));
        rig.pads.set_joy_button(stick, 0, false);
        rig.frames(2);
        rig.finish();

        // A new start of the machine: no relaunch file, the same file.
        rig.boot(None);
        rig.frames(2);
        open_pad_page(&mut rig, "Player 2");
        assert_eq!(layout(&mut rig), "Layout: custom");
        assert_eq!(row(&mut rig, "A").as_deref(), Some("Button 0"));
        assert_eq!(row(&mut rig, "Kind").as_deref(), Some("8-button stick"));
        assert!(
            rig.shell().snapshot().notices.is_empty(),
            "a pad with a layout of the player gets no generic notice"
        );
        rig.finish();
    });
}

/// The answers for a scripted gamepad: the D-pad of four buttons, A and B
/// swapped against the standard layout, the other buttons, and a hold for
/// the triggers and the sticks, which it lacks.
pub(crate) const PAD_ANSWERS: [Raw; 20] = [
    Raw::Pad(PadButton::DPadUp),
    Raw::Pad(PadButton::DPadRight),
    Raw::Pad(PadButton::DPadDown),
    Raw::Pad(PadButton::DPadLeft),
    Raw::Pad(PadButton::East),
    Raw::Pad(PadButton::South),
    Raw::Pad(PadButton::West),
    Raw::Pad(PadButton::North),
    Raw::Pad(PadButton::LeftShoulder),
    Raw::Pad(PadButton::RightShoulder),
    Raw::SkipPad(PadButton::North),
    Raw::SkipPad(PadButton::North),
    Raw::Pad(PadButton::Start),
    Raw::Pad(PadButton::Back),
    Raw::SkipPad(PadButton::North),
    Raw::SkipPad(PadButton::North),
    Raw::Pad(PadButton::LeftStick),
    Raw::SkipPad(PadButton::North),
    Raw::SkipPad(PadButton::North),
    Raw::Pad(PadButton::RightStick),
];

/// Boots with one gamepad, and maps it to the trial with [`PAD_ANSWERS`].
fn boot_to_the_trial(dir: &std::path::Path) -> (Rig, ScriptedPad) {
    let mut rig = Rig::new(dir);
    rig.boot(None);
    let one = rig.plug(pad(1));
    rig.frames(2);
    open_pad_page(&mut rig, "Player 1");
    map_to_the_trial(&mut rig, one);
    (rig, one)
}

fn map_to_the_trial(rig: &mut Rig, pad: ScriptedPad) {
    map_buttons(rig);
    for raw in PAD_ANSWERS {
        answer(rig, pad, raw);
    }
    assert!(on_trial(rig));
    rig.frames(2);
}

#[test]
#[ignore = "tier 2"]
fn a_known_pad_is_remapped_for_both_pads_of_its_model_and_reset() {
    let name = test_name(
        module_path!(),
        "a_known_pad_is_remapped_for_both_pads_of_its_model_and_reset",
    );
    in_child(&name, |dir| {
        let mut rig = Rig::new(dir);
        rig.boot(None);
        let first = rig.plug(pad(1));
        let twin = PadInfo {
            path: DeviceIdentity::from_parts(&[b"/dev/input/event42"]),
            ..pad(1)
        };
        let second = rig.plug(twin);
        rig.frames(2);
        open_pad_page(&mut rig, "Player 1");
        assert_eq!(layout(&mut rig), "Layout: built-in");
        assert_eq!(row(&mut rig, "A").as_deref(), Some("East button"));
        map_buttons(&mut rig);
        for raw in PAD_ANSWERS {
            answer(&mut rig, first, raw);
        }
        assert!(on_trial(&mut rig));
        rig.frames(2);
        // South is A in the new map, and the focus is on Keep.
        press(&mut rig, first, Raw::Pad(PadButton::South));
        assert!(rig.shell().snapshot().pad_mapping.is_none(), "kept");
        assert_eq!(layout(&mut rig), "Layout: custom");
        assert_eq!(row(&mut rig, "A").as_deref(), Some("Button 0"));
        assert_eq!(row(&mut rig, "Up").as_deref(), Some("Button 10"));

        // East is B in the new map, so the twin goes back to the panel.
        rig.pads.set(second, PadButton::East, true);
        rig.frames(2);
        let ports = rig.shell().ports().expect("ports");
        assert!(ports.is_held(1, Control::B), "the twin shares the map");
        assert!(!ports.is_held(1, Control::A));
        rig.pads.set(second, PadButton::East, false);
        rig.frames(2);
        assert_eq!(
            rows(&mut rig)[..2],
            [
                ("Player 1".to_owned(), "Pad 1 (custom)".to_owned()),
                ("Player 2".to_owned(), "Pad 1 (custom)".to_owned()),
            ]
        );

        // Reset layout, from the keyboard, through its question.
        rig.focus("Player 2");
        rig.tap(&[Control::A]);
        rig.frames(2);
        rig.focus("Reset layout");
        rig.tap(&[Control::A]);
        rig.tap(&[Control::Right]);
        rig.tap(&[Control::A]);
        rig.frames(4);
        assert_eq!(layout(&mut rig), "Layout: built-in");
        assert_eq!(rig.screen(), "page", "the reset closed its box");
        rig.pads.set(first, PadButton::South, true);
        rig.frames(2);
        let ports = rig.shell().ports().expect("ports");
        assert!(ports.is_held(0, Control::B), "the default map is back");
        rig.pads.set(first, PadButton::South, false);
        rig.frames(2);
        rig.finish();
        let file = rig.state_file(PAD_MAPS);
        assert!(!file.contains("[[pad]]"), "{file}");
    });
}

#[test]
#[ignore = "tier 2"]
fn a_mapping_ends_with_no_change_from_the_keyboard_and_at_its_timeouts() {
    let name = test_name(
        module_path!(),
        "a_mapping_ends_with_no_change_from_the_keyboard_and_at_its_timeouts",
    );
    in_child(&name, |dir| {
        let mut rig = Rig::new(dir);
        rig.boot(None);
        let one = rig.plug(pad(1));
        rig.frames(2);
        open_pad_page(&mut rig, "Player 1");

        // Back on the keyboard, in the middle of the mapping.
        map_buttons(&mut rig);
        answer(&mut rig, one, Raw::Pad(PadButton::DPadUp));
        for _ in 0..2 {
            press(&mut rig, one, Raw::Pad(PadButton::DPadUp));
            let shown = stage(&mut rig);
            assert!(
                matches!(&shown, Some(MappingStage::Step { step: 2, note, .. }) if note == "That is Up."),
                "one input has one letter: {shown:?}"
            );
        }
        rig.tap(&[Control::B]);
        rig.frames(2);
        assert!(rig.shell().snapshot().pad_mapping.is_none());
        assert_eq!(layout(&mut rig), "Layout: built-in");
        rig.pads.set(one, PadButton::West, true);
        rig.frames(2);
        assert!(
            rig.shell().ports().expect("ports").is_held(0, Control::Y),
            "the pad plays again with its old map"
        );
        rig.pads.set(one, PadButton::West, false);
        rig.frames(2);

        // No input at all: the prompt counts down and the mapping ends.
        map_buttons(&mut rig);
        let start = rig.clock.now_ns();
        let full = neptron_input::MAP_IDLE_TIMEOUT_NS;
        rig.until(2_000, "five seconds", |r| {
            r.clock.now_ns() - start >= 5_000_000_000
        });
        let left = rig
            .shell()
            .snapshot()
            .pad_mapping
            .as_ref()
            .map(|m| m.remaining_ns)
            .expect("the prompt");
        assert!(
            (full - 5_500_000_000..=full - 4_500_000_000).contains(&left),
            "the countdown shows {left} ns"
        );
        rig.until(2_000, "the timeout", |r| {
            r.shell().snapshot().pad_mapping.is_none()
        });
        // The count starts at the first read of the pad, a few frames
        // after the start.
        let waited = rig.clock.now_ns() - start;
        assert!(
            (full - 200_000_000..=full + 200_000_000).contains(&waited),
            "ended after {waited} ns"
        );
        assert_eq!(layout(&mut rig), "Layout: built-in");

        // A trial with no input gives the old map back.
        map_buttons(&mut rig);
        for raw in PAD_ANSWERS {
            answer(&mut rig, one, raw);
        }
        assert!(on_trial(&mut rig));
        rig.until(2_000, "the end of the trial", |r| {
            r.shell().snapshot().pad_mapping.is_none()
        });
        // The source takes the old maps at its next poll.
        rig.frames(3);
        assert_eq!(layout(&mut rig), "Layout: built-in");
        rig.pads.set(one, PadButton::West, true);
        rig.frames(2);
        assert!(rig.shell().ports().expect("ports").is_held(0, Control::Y));
        rig.pads.set(one, PadButton::West, false);
        rig.frames(2);

        // A layout with no A cannot be kept.
        map_buttons(&mut rig);
        for raw in PAD_ANSWERS.iter().take(5) {
            answer(&mut rig, one, *raw);
        }
        for _ in 5..20 {
            answer(&mut rig, one, Raw::SkipPad(PadButton::North));
        }
        assert_eq!(
            stage(&mut rig),
            Some(MappingStage::Incomplete {
                message: "Missing: A.\n\nThe menus need the four directions, A and B.".to_owned()
            })
        );
        rig.frames(2);
        assert_eq!(rig.focused().as_deref(), Some("Cancel"));
        rig.tap(&[Control::A]);
        rig.frames(2);
        assert!(rig.shell().snapshot().pad_mapping.is_none());
        rig.finish();
        assert_eq!(rig.state_file(PAD_MAPS), "", "nothing was written");
    });
}

/// A map with A and B swapped is on trial: its B, the old A, gives the old
/// map back at once.
#[test]
#[ignore = "tier 2"]
fn back_in_the_trial_gives_the_old_map_back_at_once() {
    let name = test_name(
        module_path!(),
        "back_in_the_trial_gives_the_old_map_back_at_once",
    );
    in_child(&name, |dir| {
        let (mut rig, one) = boot_to_the_trial(dir);
        press(&mut rig, one, Raw::Pad(PadButton::East));
        assert!(stage(&mut rig).is_none(), "East is B in the new map");
        assert_eq!(rig.screen(), "page");
        assert_eq!(layout(&mut rig), "Layout: built-in");
        assert!(gives(&mut rig, one, Raw::Pad(PadButton::West), Control::Y));

        // The keyboard does the same.
        map_to_the_trial(&mut rig, one);
        rig.tap(&[Control::B]);
        rig.frames(3);
        assert!(stage(&mut rig).is_none());
        assert_eq!(layout(&mut rig), "Layout: built-in");
        rig.finish();
        assert_eq!(rig.state_file(PAD_MAPS), "", "nothing was written");
    });
}

#[test]
#[ignore = "tier 2"]
fn the_trial_shows_each_input_waits_for_a_quiet_pad_and_always_ends() {
    let name = test_name(
        module_path!(),
        "the_trial_shows_each_input_waits_for_a_quiet_pad_and_always_ends",
    );
    in_child(&name, |dir| {
        let (mut rig, one) = boot_to_the_trial(dir);
        let left = |rig: &mut Rig| {
            let mapping = rig.shell().snapshot().pad_mapping.as_ref();
            mapping.map_or(0, |m| m.remaining_ns)
        };
        set(&mut rig, one, Raw::Pad(PadButton::West), true);
        rig.frames(2);
        let shown = rig.shell().snapshot().pad_mapping.clone().expect("a trial");
        assert_eq!(shown.drawing.part(PadLetter::Y), PartLook::Held);
        assert_eq!(shown.lines[0].text.as_str(), "Button 2 = Y, left button");
        assert_eq!(shown.lines[1].label, "", "Start and Select are set");
        set(&mut rig, one, Raw::Pad(PadButton::West), false);
        rig.frames(2);

        // An input that chatters starts the time again and again, up to
        // the longest trial.
        let start = rig.clock.now_ns();
        let mut down = false;
        while on_trial(&mut rig) {
            down = !down;
            set(&mut rig, one, Raw::Pad(PadButton::West), down);
            rig.clock.advance(5_000_000_000);
            rig.frames(2);
            let ran = rig.clock.now_ns() - start;
            assert!(ran < 310_000_000_000, "the trial does not end");
            assert!(ran > 280_000_000_000 || left(&mut rig) > 8_000_000_000);
        }
        assert!(rig.clock.now_ns() - start > 280_000_000_000);
        set(&mut rig, one, Raw::Pad(PadButton::West), false);
        rig.frames(3);
        assert_eq!(layout(&mut rig), "Layout: built-in");
        rig.finish();
        assert_eq!(rig.state_file(PAD_MAPS), "", "nothing was written");
    });
}

#[test]
#[ignore = "tier 2"]
fn redo_maps_again_and_the_second_map_is_kept() {
    let name = test_name(module_path!(), "redo_maps_again_and_the_second_map_is_kept");
    in_child(&name, |dir| {
        let (mut rig, one) = boot_to_the_trial(dir);
        press(&mut rig, one, Raw::Pad(PadButton::DPadLeft));
        assert_eq!(rig.focused().as_deref(), Some("Redo"));
        press(&mut rig, one, Raw::Pad(PadButton::South));
        assert_eq!(step(&mut rig), Some(1), "from the first step");
        for (n, raw) in PAD_ANSWERS.into_iter().enumerate() {
            // A on East this time, and B on South.
            answer(
                &mut rig,
                one,
                match n {
                    4 => Raw::Pad(PadButton::South),
                    5 => Raw::Pad(PadButton::East),
                    _ => raw,
                },
            );
        }
        rig.frames(2);
        press(&mut rig, one, Raw::Pad(PadButton::East));
        assert!(stage(&mut rig).is_none(), "East is A: kept");
        assert_eq!(layout(&mut rig), "Layout: custom");
        assert_eq!(row(&mut rig, "A").as_deref(), Some("Button 1"));
        rig.finish();
        assert!(rig.state_file(PAD_MAPS).contains("a = \"b1\""));
    });
}

#[test]
#[ignore = "tier 2"]
fn a_last_skip_held_with_back_of_the_new_map_leaves_the_trial_on_show() {
    let name = test_name(
        module_path!(),
        "a_last_skip_held_with_back_of_the_new_map_leaves_the_trial_on_show",
    );
    in_child(&name, |dir| {
        let mut rig = Rig::new(dir);
        rig.boot(None);
        let stick = rig.plug_joystick(joystick(), STICK);
        rig.frames(2);
        set_up(&mut rig);
        for raw in &STICK_ANSWERS[..11] {
            answer(&mut rig, stick, *raw);
        }
        // Button 3 is B in the new map. The last skip ends with it down.
        rig.pads.set_joy_button(stick, 3, true);
        rig.until(300, "the request to release", |r| {
            matches!(
                stage(r),
                Some(MappingStage::Step { note, .. }) if note == "Release every control."
            )
        });
        rig.frames(30);
        assert!(!on_trial(&mut rig), "the held B is no answer");
        rig.pads.set_joy_button(stick, 3, false);
        rig.frames(4);
        assert!(on_trial(&mut rig), "the release is no answer");
        let shown = rig.shell().snapshot().pad_mapping.clone().expect("a trial");
        assert_eq!(
            shown.lines[1].text.as_str(),
            "No Start and Select: no quick menu."
        );
        rig.joy_tap(stick, 0);
        rig.frames(4);
        assert!(stage(&mut rig).is_none());
        assert!(gives(&mut rig, stick, Raw::Button(0), Control::A), "kept");
        rig.finish();
    });
}

#[test]
#[ignore = "tier 2"]
fn one_button_changes_at_once_and_an_input_with_a_letter_swaps() {
    let name = test_name(
        module_path!(),
        "one_button_changes_at_once_and_an_input_with_a_letter_swaps",
    );
    in_child(&name, |dir| {
        let mut rig = Rig::new(dir);
        rig.boot(None);
        let one = rig.plug(pad(1));
        rig.frames(2);
        open_pad_page(&mut rig, "Player 1");
        // L3 on the left stick press gets no input: a hold.
        change(&mut rig, "L3");
        set(&mut rig, one, Raw::Pad(PadButton::LeftStick), true);
        rig.until(300, "the hold", |r| {
            matches!(
                stage(r),
                Some(MappingStage::Change { now, .. }) if now == "Release every control."
            )
        });
        set(&mut rig, one, Raw::Pad(PadButton::LeftStick), false);
        rig.frames(4);
        assert!(
            on_trial(&mut rig),
            "the first change moves the whole pad to a map of raw inputs"
        );
        rig.tap(&[Control::A]);
        rig.frames(3);
        assert!(stage(&mut rig).is_none());
        assert_eq!(rig.focused().as_deref(), Some("L3"), "the focus stays");
        assert_eq!(layout(&mut rig), "Layout: custom");
        assert_eq!(row(&mut rig, "L3").as_deref(), Some("None"));
        assert_eq!(row(&mut rig, "X").as_deref(), Some("Button 3"));

        // R3 takes the free button.
        change(&mut rig, "R3");
        assert_eq!(
            stage(&mut rig),
            Some(MappingStage::Change {
                prompt: "Press the button for R3".to_owned(),
                now: "Now: Button 9".to_owned(),
            })
        );
        press(&mut rig, one, Raw::Pad(PadButton::LeftStick));
        assert!(stage(&mut rig).is_none(), "no trial: the menus are safe");
        assert_eq!(row(&mut rig, "R3").as_deref(), Some("Button 8"));

        // L on the button of R, then X on the one of Y.
        change(&mut rig, "L");
        press(&mut rig, one, Raw::Pad(PadButton::RightShoulder));
        assert_eq!(
            stage(&mut rig),
            Some(MappingStage::Shared {
                title: "Button 7 is R".to_owned(),
                message: "Swap: Button 7 is L, Button 6 is R.".to_owned(),
            })
        );
        assert_eq!(rig.focused().as_deref(), Some("Cancel"));
        rig.tap(&[Control::Right]);
        assert_eq!(rig.focused().as_deref(), Some("Swap"));
        rig.tap(&[Control::A]);
        rig.frames(3);
        assert!(stage(&mut rig).is_none());
        assert_eq!(row(&mut rig, "L").as_deref(), Some("Button 7"));
        assert_eq!(row(&mut rig, "R").as_deref(), Some("Button 6"));

        change(&mut rig, "X");
        press(&mut rig, one, Raw::Pad(PadButton::West));
        rig.tap(&[Control::Right]);
        rig.tap(&[Control::A]);
        rig.frames(3);
        assert!(on_trial(&mut rig), "X opens a menu, so its change is tried");
        rig.tap(&[Control::A]);
        rig.frames(3);
        assert_eq!(row(&mut rig, "X").as_deref(), Some("Button 2"));
        assert_eq!(row(&mut rig, "Y").as_deref(), Some("Button 3"));

        // The answer Cancel, and the same input again, change nothing.
        change(&mut rig, "X");
        press(&mut rig, one, Raw::Pad(PadButton::North));
        assert_eq!(rig.screen(), "pad-mapping/shared");
        rig.tap(&[Control::A]);
        rig.frames(3);
        assert!(stage(&mut rig).is_none());
        change(&mut rig, "X");
        press(&mut rig, one, Raw::Pad(PadButton::West));
        assert!(stage(&mut rig).is_none());
        assert_eq!(row(&mut rig, "X").as_deref(), Some("Button 2"));
        rig.finish();
        let file = rig.state_file(PAD_MAPS);
        for line in [
            "x = \"b2\"",
            "y = \"b3\"",
            "l = \"b7\"",
            "r = \"b6\"",
            "r3 = \"b8\"",
        ] {
            assert!(file.contains(line), "{line}: {file}");
        }
    });
}

#[test]
#[ignore = "tier 2"]
fn a_change_of_a_menu_button_goes_on_trial_and_a_gap_asks_for_the_rest() {
    let name = test_name(
        module_path!(),
        "a_change_of_a_menu_button_goes_on_trial_and_a_gap_asks_for_the_rest",
    );
    in_child(&name, |dir| {
        let mut rig = Rig::new(dir);
        rig.boot(None);
        let one = rig.plug(pad(1));
        rig.frames(2);
        open_pad_page(&mut rig, "Player 1");
        change(&mut rig, "A");
        press(&mut rig, one, Raw::Pad(PadButton::West));
        assert_eq!(rig.screen(), "pad-mapping/shared");
        rig.tap(&[Control::Right]);
        rig.tap(&[Control::A]);
        rig.frames(3);
        assert!(on_trial(&mut rig), "A can take the menus away");
        rig.tap(&[Control::Left]);
        assert_eq!(rig.focused().as_deref(), Some("Redo"));
        rig.tap(&[Control::A]);
        rig.frames(2);
        assert_eq!(rig.screen(), "pad-mapping/change", "redo asks again");

        // A hold takes A away: the menus need it.
        set(&mut rig, one, Raw::Pad(PadButton::East), true);
        rig.hold_for(neptron_input::MAP_SKIP_HOLD_NS + 100_000_000);
        set(&mut rig, one, Raw::Pad(PadButton::East), false);
        rig.frames(4);
        assert_eq!(rig.screen(), "pad-mapping/incomplete");
        rig.tap(&[Control::Right]);
        assert_eq!(rig.focused().as_deref(), Some("Map them"));
        rig.tap(&[Control::A]);
        rig.frames(2);
        assert_eq!(
            stage(&mut rig),
            Some(MappingStage::Step {
                prompt: "Press the right button  (A)".to_owned(),
                step: 1,
                steps: 1,
                note: String::new(),
            }),
            "only what is missing"
        );
        press(&mut rig, one, Raw::Pad(PadButton::East));
        assert!(on_trial(&mut rig));
        press(&mut rig, one, Raw::Pad(PadButton::East));
        assert!(stage(&mut rig).is_none());
        assert_eq!(layout(&mut rig), "Layout: custom");
        assert_eq!(row(&mut rig, "A").as_deref(), Some("Button 1"));
        assert_eq!(row(&mut rig, "Y").as_deref(), Some("Button 2"));
        rig.finish();
    });
}

/// B on the button of A: the A that answers `Swap` is B in the new map. The
/// player still holds it when the trial opens.
#[test]
#[ignore = "tier 2"]
fn the_press_that_answers_a_question_does_not_answer_the_trial() {
    let name = test_name(
        module_path!(),
        "the_press_that_answers_a_question_does_not_answer_the_trial",
    );
    in_child(&name, |dir| {
        let mut rig = Rig::new(dir);
        rig.boot(None);
        let one = rig.plug(pad(1));
        rig.frames(2);
        open_pad_page(&mut rig, "Player 1");
        change(&mut rig, "B");
        press(&mut rig, one, Raw::Pad(PadButton::East));
        press(&mut rig, one, Raw::Pad(PadButton::DPadRight));
        assert_eq!(rig.focused().as_deref(), Some("Swap"));
        set(&mut rig, one, Raw::Pad(PadButton::East), true);
        rig.frames(20);
        assert!(on_trial(&mut rig));
        set(&mut rig, one, Raw::Pad(PadButton::East), false);
        rig.frames(3);
        assert!(on_trial(&mut rig));
        press(&mut rig, one, Raw::Pad(PadButton::East));
        assert!(stage(&mut rig).is_none(), "a new press is Back");
        assert_eq!(layout(&mut rig), "Layout: built-in");
        rig.finish();
    });
}

#[test]
#[ignore = "tier 2"]
fn a_question_with_no_answer_gives_the_old_map_back() {
    let name = test_name(
        module_path!(),
        "a_question_with_no_answer_gives_the_old_map_back",
    );
    in_child(&name, |dir| {
        let mut rig = Rig::new(dir);
        rig.boot(None);
        let one = rig.plug(pad(1));
        rig.frames(2);
        open_pad_page(&mut rig, "Player 1");
        for hold in [false, true] {
            change(&mut rig, "A");
            set(&mut rig, one, Raw::Pad(PadButton::West), true);
            if hold {
                rig.hold_for(neptron_input::MAP_SKIP_HOLD_NS + 100_000_000);
            } else {
                rig.frames(2);
            }
            set(&mut rig, one, Raw::Pad(PadButton::West), false);
            rig.frames(4);
            assert!(stage(&mut rig).is_some_and(|s| s.is_question()));
            rig.until(2_000, "the end of the question", |r| stage(r).is_none());
            rig.frames(3);
            assert_eq!(layout(&mut rig), "Layout: built-in");
        }
        rig.finish();
        assert_eq!(rig.state_file(PAD_MAPS), "", "nothing was written");
    });
}

#[test]
#[ignore = "tier 2"]
fn the_kind_changes_the_places_and_keeps_the_map() {
    let name = test_name(
        module_path!(),
        "the_kind_changes_the_places_and_keeps_the_map",
    );
    in_child(&name, |dir| {
        // A file of an older build: a map, and no kind.
        let text = format!(
            "version = 1\n[[pad]]\nidentity = \"{}\"\nup = \"b10\"\ndown = \"b11\"\nleft = \"b12\"\nright = \"b13\"\na = \"b0\"\nb = \"b1\"\n",
            identity_text(1)
        );
        write_pad_maps(dir, &text);
        let mut rig = Rig::new(dir);
        rig.boot(None);
        let one = rig.plug(pad(1));
        rig.frames(2);
        open_pad_page(&mut rig, "Player 1");
        assert_eq!(layout(&mut rig), "Layout: custom");
        assert_eq!(row(&mut rig, "Kind").as_deref(), Some("Gamepad"));
        rig.focus("Kind");
        rig.tap(&[Control::A]);
        rig.frames(2);
        assert_eq!(rig.focused().as_deref(), Some("Gamepad"));
        rig.tap(&[Control::Down]);
        rig.tap(&[Control::Down]);
        // An input of the pad, so the notice of a silent pad does not come.
        for button in [PadButton::DPadUp, PadButton::DPadDown] {
            press(&mut rig, one, Raw::Pad(button));
        }
        // The picker has no limit of time.
        rig.clock.advance(60_000_000_000);
        rig.frames(2);
        assert_eq!(rig.focused().as_deref(), Some("6-button stick"));
        rig.tap(&[Control::A]);
        rig.frames(3);
        assert_eq!(rig.screen(), "page");
        assert_eq!(rig.focused().as_deref(), Some("Kind"));
        assert_eq!(row(&mut rig, "Kind").as_deref(), Some("6-button stick"));
        assert_eq!(row(&mut rig, "A").as_deref(), Some("Button 0"));
        assert!(gives(&mut rig, one, Raw::Pad(PadButton::South), Control::A));

        // Reset removes the map and keeps the kind. A gave a tap on the
        // focused Kind row above.
        if stage(&mut rig).is_some() {
            rig.tap(&[Control::B]);
        }
        rig.focus("Reset layout");
        rig.tap(&[Control::A]);
        rig.tap(&[Control::Right]);
        rig.tap(&[Control::A]);
        rig.frames(4);
        assert_eq!(layout(&mut rig), "Layout: built-in");
        assert_eq!(row(&mut rig, "Kind").as_deref(), Some("6-button stick"));
        rig.tap(&[Control::B]);
        rig.frames(2);
        assert_eq!(
            rows(&mut rig)[0],
            ("Player 1".to_owned(), "Pad 1 (6-button stick)".to_owned())
        );
        rig.finish();
        let file = rig.state_file(PAD_MAPS);
        assert!(file.contains("version = 1"), "{file}");
        assert!(file.contains("[[controller]]"), "{file}");
        assert!(file.contains("kind = \"stick6\""), "{file}");
    });
}

#[test]
#[ignore = "tier 2"]
fn the_page_lights_its_drawing_and_gives_the_watch_to_the_test() {
    let name = test_name(
        module_path!(),
        "the_page_lights_its_drawing_and_gives_the_watch_to_the_test",
    );
    in_child(&name, |dir| {
        let mut rig = Rig::new(dir);
        rig.boot(None);
        let one = rig.plug(pad(1));
        rig.frames(2);
        open_pad_page(&mut rig, "Player 1");
        let look = |rig: &mut Rig| {
            let head = rig.shell().snapshot().pad_page.expect("the head");
            head.drawing.part(PadLetter::Y)
        };
        rig.frames(2);
        assert_eq!(look(&mut rig), PartLook::Rest);
        rig.pads.set(one, PadButton::West, true);
        rig.frames(2);
        assert_eq!(look(&mut rig), PartLook::Held);
        rig.pads.set(one, PadButton::West, false);
        rig.frames(2);
        assert_eq!(look(&mut rig), PartLook::Rest);

        rig.focus("Test controller");
        rig.tap(&[Control::A]);
        rig.frames(3);
        rig.pads.set(one, PadButton::West, true);
        rig.frames(2);
        let test = rig.shell().snapshot().pad_test.expect("the test");
        assert_eq!(test.drawing.part(PadLetter::Y), PartLook::Held);
        rig.pads.set(one, PadButton::West, false);
        rig.tap(&[Control::B]);
        rig.frames(3);
        rig.pads.set(one, PadButton::West, true);
        rig.frames(2);
        assert_eq!(look(&mut rig), PartLook::Held, "the page watches again");
        rig.pads.set(one, PadButton::West, false);
        rig.finish();
    });
}

/// Brings the mapping of a gamepad to one of its screens, from its page.
type Reach = fn(&mut Rig, ScriptedPad);

/// Each screen of a mapping, and the way to it.
pub(crate) const SCREENS: [(&str, Reach); 6] = [
    ("pad-mapping/kind", |rig, _| {
        rig.focus("Kind");
        rig.tap(&[Control::A]);
        rig.frames(2);
    }),
    ("pad-mapping", |rig, pad| {
        map_buttons(rig);
        answer(rig, pad, Raw::Pad(PadButton::DPadUp));
    }),
    ("pad-mapping/change", |rig, _| change(rig, "X")),
    ("pad-mapping/shared", |rig, pad| {
        change(rig, "X");
        press(rig, pad, Raw::Pad(PadButton::West));
    }),
    ("pad-mapping/incomplete", |rig, pad| {
        change(rig, "A");
        set(rig, pad, Raw::Pad(PadButton::East), true);
        rig.hold_for(neptron_input::MAP_SKIP_HOLD_NS + 100_000_000);
        set(rig, pad, Raw::Pad(PadButton::East), false);
        rig.frames(4);
    }),
    ("pad-mapping/trial", map_to_the_trial),
];

#[test]
#[ignore = "tier 2"]
fn a_pad_that_goes_away_ends_every_screen_of_its_mapping_with_no_change() {
    let name = test_name(
        module_path!(),
        "a_pad_that_goes_away_ends_every_screen_of_its_mapping_with_no_change",
    );
    in_child(&name, |dir| {
        let mut rig = Rig::new(dir);
        rig.boot(None);
        let one = rig.plug(pad(1));
        rig.frames(2);
        open_pad_page(&mut rig, "Player 1");
        for (screen, reach) in SCREENS {
            reach(&mut rig, one);
            assert_eq!(rig.screen(), screen);
            rig.pads.unplug(one);
            rig.frames(3);
            assert!(stage(&mut rig).is_none(), "{screen}");
            assert_eq!(
                crate::tv::notice_texts(&mut rig),
                ["The controller went away. Its layout did not change."],
                "{screen}"
            );
            crate::tv::dismiss_notices(&mut rig);
            assert!(
                rig.shell().snapshot().pad_page.is_none(),
                "{screen}: no controller, no head"
            );
            rig.pads.replug(one);
            rig.frames(3);
            assert_eq!(layout(&mut rig), "Layout: built-in", "{screen}");
            assert!(gives(&mut rig, one, Raw::Pad(PadButton::West), Control::Y));
        }
        rig.finish();
        assert_eq!(rig.state_file(PAD_MAPS), "", "nothing was written");
    });
}

/// Writes `text` as the file of the controller layouts before a boot.
fn write_pad_maps(dir: &std::path::Path, text: &str) {
    let path = dir.join("state").join(PAD_MAPS);
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
    std::fs::write(path, text).expect("the file");
}

/// The identity of [`pad`] `n` as the file writes it.
fn identity_text(n: u8) -> String {
    format!("{:016x}", pad(n).identity.0)
}

#[test]
#[ignore = "tier 2"]
fn a_stored_layout_with_no_b_is_not_used_and_its_notice_maps_only_b() {
    let name = test_name(
        module_path!(),
        "a_stored_layout_with_no_b_is_not_used_and_its_notice_maps_only_b",
    );
    in_child(&name, |dir| {
        // South is raw button 0; the B binding is damaged.
        let text = format!(
            "version = 1\n[[pad]]\nidentity = \"{}\"\nup = \"b10\"\ndown = \"b11\"\nleft = \"b12\"\nright = \"b13\"\na = \"b0\"\nb = \"b1 \"\n",
            identity_text(1)
        );
        write_pad_maps(dir, &text);
        let mut rig = Rig::new(dir);
        rig.boot(None);
        let one = rig.plug(pad(1));
        rig.frames(2);
        assert_eq!(crate::tv::notice_texts(&mut rig), ["Pad 1\n\nMissing: B."]);
        rig.pads.set(one, PadButton::South, true);
        rig.frames(2);
        let ports = rig.shell().ports().expect("ports");
        assert!(
            ports.is_held(0, Control::B),
            "the default map drives the pad"
        );
        assert!(!ports.is_held(0, Control::A));
        rig.pads.set(one, PadButton::South, false);
        rig.frames(2);
        assert_eq!(rig.state_file(PAD_MAPS), text, "the file stays as it is");
        // South was Back of the default map: it changes nothing. `Set up`
        // asks for B alone.
        if rig.screen() != "notice" {
            panic!("the notice waits: {}", rig.screen());
        }
        rig.tap(&[Control::Right]);
        rig.tap(&[Control::A]);
        rig.frames(2);
        assert_eq!(
            stage(&mut rig),
            Some(MappingStage::Step {
                prompt: "Press the bottom button  (B)".to_owned(),
                step: 1,
                steps: 1,
                note: String::new(),
            })
        );
        press(&mut rig, one, Raw::Pad(PadButton::East));
        assert!(on_trial(&mut rig));
        press(&mut rig, one, Raw::Pad(PadButton::South));
        assert!(stage(&mut rig).is_none(), "South is A of the stored map");
        rig.finish();
        let file = rig.state_file(PAD_MAPS);
        assert!(
            file.contains("b = \"b1\"") && file.contains("a = \"b0\""),
            "{file}"
        );
    });
}

/// A file with a map of the model `identity` whose D-pad is on the axes
/// of its left stick, with the input `down` for Down.
fn axis_map(identity: DeviceIdentity, down: &str) -> String {
    format!(
        "version = 1\n[[pad]]\nidentity = \"{:016x}\"\nup = \"a1-\"\ndown = \"{down}\"\nleft = \"a0-\"\nright = \"a0+\"\na = \"b0\"\nb = \"b1\"\nleft_y = \"a1\"\n",
        identity.0
    )
}

/// Moves a raw axis of a joystick to `value` and back.
fn push(rig: &mut Rig, pad: ScriptedPad, index: u8, value: i16) {
    rig.pads.set_joy_axis(pad, index, value);
    rig.frames(2);
    rig.pads.set_joy_axis(pad, index, 0);
    rig.frames(3);
}

#[test]
#[ignore = "tier 2"]
fn a_left_stick_against_the_d_pad_is_not_kept_and_the_right_way_goes_on_trial() {
    let name = test_name(
        module_path!(),
        "a_left_stick_against_the_d_pad_is_not_kept_and_the_right_way_goes_on_trial",
    );
    in_child(&name, |dir| {
        let text = axis_map(joystick().identity, "a1+");
        write_pad_maps(dir, &text);
        let mut rig = Rig::new(dir);
        rig.boot(None);
        let stick = rig.plug_joystick(joystick(), STICK);
        rig.frames(2);
        open_pad_page(&mut rig, "Player 1");
        assert_eq!(layout(&mut rig), "Layout: custom");

        // Down for the prompt of up: the stick reads the other way round.
        change(&mut rig, "Left stick Y");
        push(&mut rig, stick, 1, i16::MAX);
        assert_eq!(
            stage(&mut rig),
            Some(MappingStage::Incomplete {
                message: "Missing: Up, Down.\n\nThe menus need the four directions, A and B."
                    .to_owned()
            })
        );
        rig.tap(&[Control::A]);
        rig.frames(3);
        assert!(stage(&mut rig).is_none());

        // The left stick on two buttons: a change of the menus is tried.
        change(&mut rig, "Left stick X");
        press(&mut rig, stick, Raw::Button(4));
        press(&mut rig, stick, Raw::Button(5));
        assert!(on_trial(&mut rig));
        rig.tap(&[Control::B]);
        rig.frames(3);

        // The right stick on A: the swap takes A away.
        change(&mut rig, "Right stick X");
        press(&mut rig, stick, Raw::Button(4));
        press(&mut rig, stick, Raw::Button(0));
        assert_eq!(rig.screen(), "pad-mapping/shared");
        rig.tap(&[Control::Right]);
        rig.tap(&[Control::A]);
        rig.frames(3);
        assert_eq!(rig.screen(), "pad-mapping/incomplete");
        rig.tap(&[Control::A]);
        rig.frames(3);

        // The menu button on A: the same.
        change(&mut rig, "X");
        press(&mut rig, stick, Raw::Button(0));
        assert_eq!(
            stage(&mut rig),
            Some(MappingStage::Shared {
                title: "Button 0 is A".to_owned(),
                message: "Swap: Button 0 is X, A has no input.".to_owned(),
            })
        );
        rig.tap(&[Control::Right]);
        rig.tap(&[Control::A]);
        rig.frames(3);
        assert_eq!(rig.screen(), "pad-mapping/incomplete");
        rig.tap(&[Control::A]);
        rig.finish();
        assert_eq!(rig.state_file(PAD_MAPS), text, "nothing was written");
    });
}

#[test]
#[ignore = "tier 2"]
fn a_stored_input_on_two_letters_keeps_the_first_and_the_menus_ask_for_the_other() {
    let name = test_name(
        module_path!(),
        "a_stored_input_on_two_letters_keeps_the_first_and_the_menus_ask_for_the_other",
    );
    in_child(&name, |dir| {
        let text = axis_map(joystick().identity, "a1-");
        write_pad_maps(dir, &text);
        let mut rig = Rig::new(dir);
        rig.boot(None);
        let stick = rig.plug_joystick(joystick(), STICK);
        rig.frames(2);
        assert_eq!(
            crate::tv::notice_texts(&mut rig),
            ["USB Joystick\n\nMissing: Down."]
        );
        // The generic layout reads the pad: its hat moves the menus.
        assert!(gives(
            &mut rig,
            stick,
            Raw::Hat(HatState::DOWN),
            Control::Down
        ));
        rig.finish();
        assert_eq!(rig.state_file(PAD_MAPS), text, "the file stays as it is");
    });
}

#[test]
#[ignore = "tier 2"]
fn a_newer_file_is_not_used_and_a_new_layout_keeps_it_as_the_backup() {
    let name = test_name(
        module_path!(),
        "a_newer_file_is_not_used_and_a_new_layout_keeps_it_as_the_backup",
    );
    in_child(&name, |dir| {
        let newer = format!(
            "version = 2\n[[pad]]\nidentity = \"{}\"\nup = \"b10\"\ndown = \"b11\"\nleft = \"b12\"\nright = \"b13\"\na = \"b0\"\nb = \"b1\"\n",
            identity_text(1)
        );
        write_pad_maps(dir, &newer);
        let mut rig = Rig::new(dir);
        rig.boot(None);
        let one = rig.plug(pad(1));
        rig.frames(2);
        assert!(
            crate::tv::notice_texts(&mut rig)
                .iter()
                .any(|n| n.contains("version 2") && n.contains("pads.toml.bak")),
            "{:?}",
            crate::tv::notice_texts(&mut rig)
        );
        crate::tv::dismiss_notices(&mut rig);
        rig.pads.set(one, PadButton::South, true);
        rig.frames(2);
        assert!(
            rig.shell().ports().expect("ports").is_held(0, Control::B),
            "the newer layout is not used"
        );
        rig.pads.set(one, PadButton::South, false);
        rig.frames(2);

        open_pad_page(&mut rig, "Player 1");
        assert_eq!(layout(&mut rig), "Layout: built-in");
        map_buttons(&mut rig);
        for raw in PAD_ANSWERS {
            answer(&mut rig, one, raw);
        }
        assert!(on_trial(&mut rig));
        rig.frames(2);
        press(&mut rig, one, Raw::Pad(PadButton::South));
        assert!(rig.shell().snapshot().pad_mapping.is_none());
        assert_eq!(layout(&mut rig), "Layout: custom");

        // Reset works too, and the backup stays the newer file.
        rig.focus("Reset layout");
        rig.tap(&[Control::A]);
        rig.tap(&[Control::Right]);
        rig.tap(&[Control::A]);
        rig.frames(4);
        assert_eq!(layout(&mut rig), "Layout: built-in");
        rig.finish();
        let file = rig.state_file(PAD_MAPS);
        assert!(file.contains("version = 1"), "{file}");
        assert!(!file.contains("[[pad]]"), "{file}");
        assert_eq!(rig.state_file("config/input/pads.toml.bak"), newer);
    });
}
