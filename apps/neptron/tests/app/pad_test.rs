//! The test of a controller from the page of the controller: the live
//! drawing through scripted pads, the lines, and each rule that leaves.

use neptron_backend::Clock;
use neptron_input::{
    DeviceIdentity, HatState, JoystickCounts, PadAxis, PadButton, PadInfo, TEST_IDLE_TIMEOUT_NS,
    TEST_LEAVE_HOLD_NS, TEST_STUCK_NS,
};
use neptron_types::Control;
use neptron_ui::screens::PAD_TEST_SCREEN;
use neptron_ui::snapshot::{DrawKind, PadLetter, PadTest, PartLook};

use crate::players::pad;
use crate::remapping::open_pad_page;
use crate::rig::{Rig, in_child, test_name};

const MS: u64 = 1_000_000;

/// An arcade stick on a generic encoder: 14 buttons, a hat, 2 axes.
const ENCODER: JoystickCounts = JoystickCounts {
    buttons: 14,
    hats: 1,
    axes: 2,
};

/// A dance mat adapter: 16 buttons and nothing else.
const MAT: JoystickCounts = JoystickCounts {
    buttons: 16,
    hats: 0,
    axes: 0,
};

fn joystick(name: &str) -> PadInfo {
    PadInfo {
        identity: DeviceIdentity::from_parts(&[name.as_bytes()]),
        path: DeviceIdentity::from_parts(&[b"/dev/input/event9"]),
        name: name.to_owned(),
    }
}

/// Opens the test from the page of the controller on show, with the
/// keyboard.
pub(crate) fn open_test(rig: &mut Rig) {
    rig.focus(neptron::pad_page::TEST_LABEL);
    rig.tap(&[Control::A]);
    rig.frames(2);
    assert_eq!(rig.screen(), PAD_TEST_SCREEN);
}

/// The test on show.
pub(crate) fn shown(rig: &mut Rig) -> PadTest {
    rig.shell().snapshot().pad_test.expect("the test shows")
}

/// The text of the line with `label`, or `None` with no such line.
pub(crate) fn line(test: &PadTest, label: &str) -> Option<String> {
    test.lines
        .iter()
        .find(|l| l.label == label)
        .map(|l| l.text.as_str().to_owned())
}

fn is_open(rig: &mut Rig) -> bool {
    rig.shell().snapshot().pad_test.is_some()
}

#[test]
#[ignore = "tier 2"]
fn a_gamepad_lights_each_input_and_its_menu_buttons_drive_nothing() {
    let name = test_name(
        module_path!(),
        "a_gamepad_lights_each_input_and_its_menu_buttons_drive_nothing",
    );
    in_child(&name, |dir| {
        let mut rig = Rig::new(dir);
        rig.boot(None);
        let one = rig.plug(pad(1));
        rig.frames(2);
        open_pad_page(&mut rig, "Player 1");
        let page = rig.screen();
        open_test(&mut rig);
        let test = shown(&mut rig);
        assert_eq!(test.kind, DrawKind::Gamepad);
        assert_eq!(test.name.as_str(), "Pad 1");
        assert_eq!(test.player, 1);
        assert_eq!(line(&test, "Last:").as_deref(), Some(""));
        assert_eq!(test.part(PadLetter::Y), PartLook::Rest);

        rig.pads.set(one, PadButton::West, true);
        rig.frames(2);
        let test = shown(&mut rig);
        assert_eq!(test.part(PadLetter::Y), PartLook::Held);
        assert_eq!(
            line(&test, "Last:").as_deref(),
            Some("West button = Y, left button")
        );
        rig.pads.set(one, PadButton::West, false);

        rig.pads.set_axis(one, PadAxis::RightTrigger, 16_384);
        rig.pads.set_axis(one, PadAxis::RightX, 22_937);
        rig.frames(2);
        let test = shown(&mut rig);
        assert_eq!(test.triggers, [0, 50]);
        assert_eq!(test.sticks[1].x, 22_937);
        assert_eq!(
            line(&test, "Last:").as_deref(),
            Some("R trigger = R2, 50 %")
        );
        rig.pads.set_axis(one, PadAxis::RightTrigger, 0);
        rig.pads.set_axis(one, PadAxis::RightX, 0);
        rig.frames(2);

        // The menu buttons of the tested pad are test inputs.
        for button in [PadButton::South, PadButton::East, PadButton::DPadDown] {
            rig.pads.set(one, button, true);
            rig.frames(2);
            rig.pads.set(one, button, false);
            rig.frames(2);
            assert_eq!(rig.screen(), PAD_TEST_SCREEN, "{button:?} left the test");
        }
        assert_eq!(
            line(&shown(&mut rig), "Last:").as_deref(),
            Some("D-pad down = Down, D-pad")
        );

        // A stick that rests away from its centre drifts.
        rig.pads.set_axis(one, PadAxis::LeftY, 9_200);
        let start = rig.clock.now_ns();
        rig.until(1_000, "the drift time", |r| {
            r.clock.now_ns() - start >= neptron_input::TEST_DRIFT_NS + 100 * MS
        });
        let test = shown(&mut rig);
        assert_eq!(
            line(&test, "Note:").as_deref(),
            Some("Left stick Y drifts: 28 %.")
        );
        assert_eq!(test.sticks[0].look, PartLook::Warning);

        // Back on the keyboard leaves, and the focus stays on the row.
        rig.tap(&[Control::B]);
        assert!(!is_open(&mut rig));
        assert_eq!(rig.screen(), page);
        assert_eq!(
            rig.focused().as_deref(),
            Some(neptron::pad_page::TEST_LABEL)
        );
        rig.finish();
    });
}

#[test]
#[ignore = "tier 2"]
fn a_and_b_held_one_second_leave_and_the_pad_drives_the_menus_again() {
    let name = test_name(
        module_path!(),
        "a_and_b_held_one_second_leave_and_the_pad_drives_the_menus_again",
    );
    in_child(&name, |dir| {
        let mut rig = Rig::new(dir);
        rig.boot(None);
        let one = rig.plug(pad(1));
        rig.frames(2);
        open_pad_page(&mut rig, "Player 1");
        open_test(&mut rig);

        // A alone does not leave.
        rig.pads.set(one, PadButton::East, true);
        rig.hold_for(2 * TEST_LEAVE_HOLD_NS);
        assert!(is_open(&mut rig));

        // A and B: not before one second, then the test leaves.
        rig.pads.set(one, PadButton::South, true);
        rig.hold_for(TEST_LEAVE_HOLD_NS / 2);
        assert!(is_open(&mut rig), "left before one second");
        rig.until(120, "the leave", |r| !is_open(r));
        rig.pads.set(one, PadButton::East, false);
        rig.pads.set(one, PadButton::South, false);
        rig.frames(2);
        assert_ne!(rig.screen(), PAD_TEST_SCREEN);
        assert_eq!(
            rig.focused().as_deref(),
            Some(neptron::pad_page::TEST_LABEL),
            "the release of A and B does nothing in the menu"
        );

        // The pad drives the menus again: its A opens the test.
        rig.pads.set(one, PadButton::East, true);
        rig.frames(2);
        rig.pads.set(one, PadButton::East, false);
        rig.frames(2);
        assert_eq!(rig.screen(), PAD_TEST_SCREEN);
        rig.tap(&[Control::B]);
        assert!(!is_open(&mut rig));
        rig.finish();
    });
}

#[test]
#[ignore = "tier 2"]
fn a_stick_held_when_the_test_leaves_moves_the_menu_only_after_its_centre() {
    let name = test_name(
        module_path!(),
        "a_stick_held_when_the_test_leaves_moves_the_menu_only_after_its_centre",
    );
    in_child(&name, |dir| {
        let mut rig = Rig::new(dir);
        rig.boot(None);
        let one = rig.plug(pad(1));
        rig.frames(2);
        open_pad_page(&mut rig, "Player 1");
        open_test(&mut rig);
        rig.pads.set_axis(one, PadAxis::LeftY, 30_000);
        rig.pads.set(one, PadButton::DPadDown, true);
        rig.pads.set(one, PadButton::East, true);
        rig.pads.set(one, PadButton::South, true);
        rig.until(120, "the leave", |r| !is_open(r));

        rig.hold_for(2_000 * MS);
        let row = Some(neptron::pad_page::TEST_LABEL);
        assert_eq!(rig.focused().as_deref(), row, "a held control acted");
        rig.pads.set_axis(one, PadAxis::LeftY, 0);
        rig.frames(2);
        assert_eq!(rig.focused().as_deref(), row);
        // The stick acts again, also while the other controls stay down.
        rig.pads.set_axis(one, PadAxis::LeftY, 30_000);
        rig.frames(2);
        assert_ne!(rig.focused().as_deref(), row);
        rig.finish();
    });
}

#[test]
#[ignore = "tier 2"]
fn the_test_follows_its_pad_when_another_pad_goes_away() {
    let name = test_name(
        module_path!(),
        "the_test_follows_its_pad_when_another_pad_goes_away",
    );
    in_child(&name, |dir| {
        let mut rig = Rig::new(dir);
        rig.boot(None);
        let one = rig.plug(pad(1));
        rig.frames(2);
        let two = rig.plug(pad(2));
        rig.frames(2);
        open_pad_page(&mut rig, "Player 2");
        open_test(&mut rig);
        assert_eq!(shown(&mut rig).player, 2);

        // B goes down in the frame in which the pad moves to port 0.
        rig.unplug(one);
        rig.pads.set(two, PadButton::South, true);
        rig.frames(1);
        assert!(is_open(&mut rig), "B of the tested pad left the test");
        rig.frames(2);
        let test = shown(&mut rig);
        assert_eq!((test.name.as_str(), test.player), ("Pad 2", 1));
        assert_eq!(test.part(PadLetter::B), PartLook::Held);
        rig.pads.set(two, PadButton::South, false);
        rig.frames(2);
        rig.pads.set(two, PadButton::South, true);
        rig.frames(2);
        assert!(is_open(&mut rig), "a second B left the test");
        rig.pads.set(two, PadButton::South, false);

        // A new pad on the old port is another controller: its B leaves.
        let three = rig.plug(pad(3));
        rig.frames(3);
        assert_eq!(shown(&mut rig).player, 1);
        rig.pads.set(three, PadButton::South, true);
        rig.frames(2);
        assert!(!is_open(&mut rig), "the new pad is muted");
        rig.finish();
    });
}

#[test]
#[ignore = "tier 2"]
fn the_last_word_of_a_long_name_gives_the_kind() {
    let name = test_name(
        module_path!(),
        "the_last_word_of_a_long_name_gives_the_kind",
    );
    in_child(&name, |dir| {
        let mut rig = Rig::new(dir);
        rig.boot(None);
        rig.plug(PadInfo {
            name: "Universal Tournament Edition Pro Arcade Stick".to_owned(),
            ..pad(1)
        });
        rig.frames(2);
        open_pad_page(&mut rig, "Player 1");
        open_test(&mut rig);
        assert_eq!(shown(&mut rig).kind, DrawKind::Stick8);
        rig.finish();
    });
}

#[test]
#[ignore = "tier 2"]
fn the_test_leaves_after_30_seconds_with_no_input_and_when_the_pad_goes_away() {
    let name = test_name(
        module_path!(),
        "the_test_leaves_after_30_seconds_with_no_input_and_when_the_pad_goes_away",
    );
    in_child(&name, |dir| {
        let mut rig = Rig::new(dir);
        rig.boot(None);
        let one = rig.plug(pad(1));
        rig.frames(2);
        open_pad_page(&mut rig, "Player 1");
        open_test(&mut rig);

        let start = rig.clock.now_ns();
        rig.until(2_000, "ten seconds", |r| {
            r.clock.now_ns() - start >= 10_000 * MS
        });
        let left = shown(&mut rig).remaining_ns;
        let full = TEST_IDLE_TIMEOUT_NS;
        assert!(
            (full - 10_500 * MS..=full - 9_500 * MS).contains(&left),
            "the countdown shows {left} ns"
        );
        // An input starts the count again.
        rig.pads.set(one, PadButton::North, true);
        rig.frames(2);
        rig.pads.set(one, PadButton::North, false);
        rig.frames(2);
        let again = rig.clock.now_ns();
        assert!(shown(&mut rig).remaining_ns > full - 500 * MS);
        rig.until(4_000, "the idle leave", |r| !is_open(r));
        let waited = rig.clock.now_ns() - again;
        assert!(
            (full - 200 * MS..=full + 200 * MS).contains(&waited),
            "left after {waited} ns"
        );

        open_test(&mut rig);
        rig.unplug(one);
        rig.frames(3);
        assert!(!is_open(&mut rig));
        let notices: Vec<String> = rig
            .shell()
            .snapshot()
            .notices
            .iter()
            .map(|n| n.text.clone())
            .collect();
        assert!(
            notices
                .iter()
                .any(|n| n == neptron::pad_test_view::TEST_GONE_NOTICE),
            "{notices:?}"
        );
        rig.finish();
    });
}

#[test]
#[ignore = "tier 2"]
fn a_stick_on_an_encoder_shows_its_raw_inputs_places_and_a_stuck_button() {
    let name = test_name(
        module_path!(),
        "a_stick_on_an_encoder_shows_its_raw_inputs_places_and_a_stuck_button",
    );
    in_child(&name, |dir| {
        let mut rig = Rig::new(dir);
        rig.boot(None);
        let stick = rig.plug_joystick(joystick("USB Encoder"), ENCODER);
        rig.frames(2);
        crate::tv::dismiss_notices(&mut rig);
        open_pad_page(&mut rig, "Player 1");
        // Button 2, A in the generic layout, opens the test and stays down.
        rig.focus(neptron::pad_page::TEST_LABEL);
        rig.pads.set_joy_button(stick, 2, true);
        rig.frames(3);
        assert_eq!(rig.screen(), PAD_TEST_SCREEN);
        let test = shown(&mut rig);
        assert_eq!(test.kind, DrawKind::Stick8);
        assert_eq!(line(&test, "Lever:").as_deref(), Some("centre"));

        rig.pads.set_joy_button(stick, 0, true);
        rig.frames(2);
        let test = shown(&mut rig);
        assert_eq!(test.part(PadLetter::Y), PartLook::Held);
        assert_eq!(
            line(&test, "Last:").as_deref(),
            Some("Button 0 = Y, top row 1")
        );
        rig.pads.set_joy_button(stick, 0, false);

        rig.pads.set_joy_button(stick, 13, true);
        rig.frames(2);
        assert_eq!(
            line(&shown(&mut rig), "Last:").as_deref(),
            Some("Button 13 = not set")
        );
        rig.pads.set_joy_button(stick, 13, false);

        rig.pads.set_joy_hat(stick, HatState(HatState::UP));
        rig.frames(2);
        let test = shown(&mut rig);
        assert_eq!(test.part(PadLetter::Up), PartLook::Held);
        assert_eq!(line(&test, "Lever:").as_deref(), Some("Hat 0, up"));
        assert_eq!(
            line(&test, "Last:").as_deref(),
            Some("Hat 0 up = Up, lever")
        );
        rig.pads.set_joy_hat(stick, HatState::default());

        // The button held at the opening is stuck after its time, and it
        // does not count for the hold that leaves.
        let start = rig.clock.now_ns();
        rig.until(1_000, "the stuck time", |r| {
            r.clock.now_ns() - start >= TEST_STUCK_NS
        });
        let test = shown(&mut rig);
        assert_eq!(test.part(PadLetter::A), PartLook::Warning);
        assert_eq!(
            line(&test, "Note:").as_deref(),
            Some("Button 2 (A) is stuck. Check the wire.")
        );
        rig.pads.set_joy_button(stick, 1, true);
        rig.hold_for(2 * TEST_LEAVE_HOLD_NS);
        assert!(is_open(&mut rig), "a stuck A left the test");
        rig.pads.set_joy_button(stick, 1, false);
        rig.pads.set_joy_button(stick, 2, false);
        rig.frames(2);
        assert_eq!(shown(&mut rig).part(PadLetter::A), PartLook::Rest);
        rig.tap(&[Control::B]);
        assert!(!is_open(&mut rig));
        rig.finish();
    });
}

#[test]
#[ignore = "tier 2"]
fn a_controller_of_the_kind_other_shows_the_grid_of_its_raw_inputs() {
    let name = test_name(
        module_path!(),
        "a_controller_of_the_kind_other_shows_the_grid_of_its_raw_inputs",
    );
    in_child(&name, |dir| {
        // A device with no direction gets a port only with a layout of the
        // player: its arrows are buttons 12 to 15.
        let mat_info = joystick("Dance Mat Adapter");
        let text = format!(
            "version = 1\n[[pad]]\nidentity = \"{:016x}\"\nname = \"Dance Mat Adapter\"\n\
             up = \"b12\"\nright = \"b13\"\ndown = \"b14\"\nleft = \"b15\"\n\
             a = \"b2\"\nb = \"b1\"\n",
            mat_info.identity.0
        );
        let path = dir.join("state").join("config/input/pads.toml");
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
        std::fs::write(path, text).expect("the file");
        let mut rig = Rig::new(dir);
        rig.boot(None);
        let mat = rig.plug_joystick(mat_info, MAT);
        rig.frames(2);
        crate::tv::dismiss_notices(&mut rig);
        open_pad_page(&mut rig, "Player 1");
        open_test(&mut rig);
        let test = shown(&mut rig);
        assert_eq!(test.kind, DrawKind::Other);
        assert_eq!(test.cells().len(), 16);
        assert_eq!(test.cells()[8].raw.as_str(), "B8");
        assert_eq!(line(&test, "Axes:").as_deref(), Some("none. Hats: none."));

        rig.pads.set_joy_button(mat, 14, true);
        rig.frames(2);
        let test = shown(&mut rig);
        assert_eq!(test.cells()[14].look, PartLook::Held);
        assert_eq!(line(&test, "Last:").as_deref(), Some("Button 14 = Down"));
        assert_eq!(test.cells()[14].letter.as_str(), "Down");
        assert_eq!(test.cells()[3].letter.as_str(), "", "no letter");
        rig.pads.set_joy_button(mat, 14, false);
        rig.frames(2);
        rig.tap(&[Control::B]);
        assert!(!is_open(&mut rig));
        rig.finish();
    });
}
