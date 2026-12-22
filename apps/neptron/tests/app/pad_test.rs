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
use crate::rig::{Rig, in_child, in_child_with, test_name};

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
        assert_eq!(test.drawing.kind, DrawKind::Gamepad);
        assert_eq!(test.name.as_str(), "Pad 1");
        assert_eq!(test.player, 1);
        assert_eq!(line(&test, "Last:").as_deref(), Some(""));
        assert_eq!(test.drawing.part(PadLetter::Y), PartLook::Rest);

        rig.pads.set(one, PadButton::West, true);
        rig.frames(2);
        let test = shown(&mut rig);
        assert_eq!(test.drawing.part(PadLetter::Y), PartLook::Held);
        assert_eq!(
            line(&test, "Last:").as_deref(),
            Some("West button = Y, left button")
        );
        rig.pads.set(one, PadButton::West, false);

        rig.pads.set_axis(one, PadAxis::RightTrigger, 16_384);
        rig.pads.set_axis(one, PadAxis::RightX, 22_937);
        rig.frames(2);
        let test = shown(&mut rig);
        assert_eq!(test.drawing.triggers, [0, 50]);
        assert_eq!(test.drawing.sticks[1].x, 22_937);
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
        assert_eq!(test.drawing.sticks[0].look, PartLook::Warning);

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
        assert_eq!(test.drawing.part(PadLetter::B), PartLook::Held);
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
        assert_eq!(shown(&mut rig).drawing.kind, DrawKind::Stick8);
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
        assert_eq!(test.drawing.kind, DrawKind::Stick8);
        assert_eq!(line(&test, "Lever:").as_deref(), Some("centre"));

        rig.pads.set_joy_button(stick, 0, true);
        rig.frames(2);
        let test = shown(&mut rig);
        assert_eq!(test.drawing.part(PadLetter::Y), PartLook::Held);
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
        assert_eq!(test.drawing.part(PadLetter::Up), PartLook::Held);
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
        assert_eq!(test.drawing.part(PadLetter::A), PartLook::Warning);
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
        assert_eq!(shown(&mut rig).drawing.part(PadLetter::A), PartLook::Rest);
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
        assert_eq!(test.drawing.kind, DrawKind::Other);
        assert_eq!(test.drawing.cells().len(), 16);
        assert_eq!(test.drawing.cells()[8].raw.as_str(), "B8");
        assert_eq!(line(&test, "Axes:").as_deref(), Some("none. Hats: none."));

        rig.pads.set_joy_button(mat, 14, true);
        rig.frames(2);
        let test = shown(&mut rig);
        assert_eq!(test.drawing.cells()[14].look, PartLook::Held);
        assert_eq!(line(&test, "Last:").as_deref(), Some("Button 14 = Down"));
        assert_eq!(test.drawing.cells()[14].letter.as_str(), "Down");
        assert_eq!(test.drawing.cells()[3].letter.as_str(), "", "no letter");
        rig.pads.set_joy_button(mat, 14, false);
        rig.frames(2);
        rig.tap(&[Control::B]);
        assert!(!is_open(&mut rig));
        rig.finish();
    });
}

/// The script of a game whose core names its buttons and reports the
/// stick it reads on port 0.
const NAMED: &str = "neptron-testcore 11\ncontrollers\ndescriptors\n";

/// The part of the report of the core that says that the left stick is up.
/// The dead zone changes the number, so the sign alone counts.
const STICK_UP: &str = " ly -";

/// The script of a game whose core names no button.
const UNNAMED: &str = "neptron-testcore 11\ncontrollers\n";

/// A rig with the test game `Racer` of the system `testpad`, whose
/// script is `script`.
fn game_rig(dir: &std::path::Path, script: &str) -> Rig {
    let mut rig = crate::pads::pad_rig(dir);
    let roms = rig.paths.roms().join("testpad");
    std::fs::write(roms.join("Racer.ntc"), script).expect("the game");
    rig.boot(Some(crate::pads::racer()));
    assert!(rig.shell().in_game());
    rig
}

/// Runs `frames` frames and counts those whose call into the core reported
/// the left stick up. The core log holds the lines of one call only.
fn frames_with_stick_up(rig: &mut Rig, frames: u32) -> usize {
    (0..frames)
        .filter(|_| {
            rig.frames(1);
            rig.shell().core_log().iter().any(|l| l.contains(STICK_UP))
        })
        .count()
}

const A_BIT: u16 = 1 << 8;
const B_BIT: u16 = 1;

/// Which of A and B the core read for the frame on screen. The core mixes
/// its buttons into the noise of its picture.
fn core_buttons(rig: &mut Rig) -> u16 {
    let scene = rig.display.frames().last().expect("a frame").scene;
    let screen = rig.display.screen().expect("the screen");
    let (dest, crop) = (scene.dest, scene.crop);
    let shows = |frame: u64, buttons: u16| {
        [(5, 7), (100, 40), (160, 120), (31, 200), (300, 90)]
            .into_iter()
            .all(|(x, y)| {
                let sx = dest.x as u32 + (2 * x + 1) * dest.w / (2 * crop.w);
                let sy = dest.y as u32 + (2 * y + 1) * dest.h / (2 * crop.h);
                let (x, y) = (crop.x as u32 + x, crop.y as u32 + y);
                let v = neptron_testcore::pixel(
                    neptron_testcore::PixelFormat::Xrgb8888,
                    frame,
                    buttons,
                    x,
                    y,
                );
                screen.pixel(sx, sy) == Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
            })
    };
    let masks = [0, A_BIT, B_BIT, A_BIT | B_BIT];
    (0..2_000)
        .find_map(|n| masks.into_iter().find(|m| shows(n, *m)))
        .expect("the screen shows a frame of the core")
}

/// Opens the test of player 1 from the quick menu, with the keyboard.
fn open_test_in_game(rig: &mut Rig) {
    rig.open_menu();
    crate::tv::dismiss_notices(rig);
    assert_eq!(rig.screen(), "quick-menu");
    rig.focus("Settings");
    rig.tap(&[Control::A]);
    rig.focus("Input");
    rig.tap(&[Control::A]);
    rig.focus("Player 1");
    rig.tap(&[Control::A]);
    rig.frames(2);
    open_test(rig);
}

#[test]
#[ignore = "tier 2"]
fn in_a_game_the_test_gives_the_words_of_the_game_and_the_game_reads_nothing() {
    let name = test_name(
        module_path!(),
        "in_a_game_the_test_gives_the_words_of_the_game_and_the_game_reads_nothing",
    );
    in_child_with(&name, NAMED, |dir| {
        let mut rig = game_rig(dir, NAMED);
        let one = rig.plug(pad(1));
        rig.frames(10);
        open_test_in_game(&mut rig);
        let test = shown(&mut rig);
        assert_eq!(line(&test, "Game:"), None, "no letter yet");

        rig.pads.set(one, PadButton::West, true);
        rig.frames(2);
        assert_eq!(
            line(&shown(&mut rig), "Game:").as_deref(),
            Some("Weak Punch")
        );
        rig.pads.set(one, PadButton::West, false);
        rig.pads.set(one, PadButton::LeftStick, true);
        rig.frames(2);
        assert_eq!(line(&shown(&mut rig), "Game:").as_deref(), Some("not used"));
        rig.pads.set(one, PadButton::LeftStick, false);

        // The game is paused under the test: it reads no input of it.
        rig.pads.set_axis(one, PadAxis::LeftY, -20_000);
        let mut read = frames_with_stick_up(&mut rig, 10);
        rig.pads.set_axis(one, PadAxis::LeftY, 0);
        rig.frames(2);
        rig.tap(&[Control::B]);
        assert!(!is_open(&mut rig));
        for _ in 0..3 {
            rig.tap(&[Control::B]);
        }
        rig.focus("Resume");
        rig.hold(&[Control::A]);
        read += frames_with_stick_up(&mut rig, 1);
        rig.release(&[Control::A]);
        read += frames_with_stick_up(&mut rig, 10);
        assert!(!rig.shell().paused(), "the game runs");
        assert_eq!(read, 0, "the game read the stick of the test");

        // The same move reaches the running game, so its report shows a leak.
        rig.pads.set_axis(one, PadAxis::LeftY, -20_000);
        assert!(frames_with_stick_up(&mut rig, 5) > 0);
        rig.finish();
    });
}

#[test]
#[ignore = "tier 2"]
fn with_no_names_from_the_core_the_test_in_a_game_has_no_game_line() {
    let name = test_name(
        module_path!(),
        "with_no_names_from_the_core_the_test_in_a_game_has_no_game_line",
    );
    in_child_with(&name, UNNAMED, |dir| {
        let mut rig = game_rig(dir, UNNAMED);
        let one = rig.plug(pad(1));
        rig.frames(10);
        open_test_in_game(&mut rig);
        rig.pads.set(one, PadButton::West, true);
        rig.frames(2);
        let test = shown(&mut rig);
        assert_eq!(
            line(&test, "Last:").as_deref(),
            Some("West button = Y, left button")
        );
        assert_eq!(line(&test, "Game:"), None);
        rig.pads.set(one, PadButton::West, false);
        rig.frames(2);
        rig.tap(&[Control::B]);
        assert!(!is_open(&mut rig));
        rig.finish();
    });
}

#[test]
#[ignore = "tier 2"]
fn the_a_and_b_that_leave_the_test_do_not_reach_the_game_after_resume() {
    let name = test_name(
        module_path!(),
        "the_a_and_b_that_leave_the_test_do_not_reach_the_game_after_resume",
    );
    in_child_with(&name, UNNAMED, |dir| {
        let mut rig = game_rig(dir, UNNAMED);
        let one = rig.plug(pad(1));
        rig.frames(10);
        assert_eq!(core_buttons(&mut rig), 0);
        open_test_in_game(&mut rig);
        rig.pads.set(one, PadButton::East, true);
        rig.pads.set(one, PadButton::South, true);
        rig.until(120, "the leave", |r| !is_open(r));
        rig.frames(5);
        assert_eq!(
            rig.focused().as_deref(),
            Some(neptron::pad_page::TEST_LABEL),
            "the hold does nothing in the menu"
        );

        // The pad keeps A and B down while the keyboard resumes the game.
        for _ in 0..3 {
            rig.tap(&[Control::B]);
        }
        rig.focus("Resume");
        rig.tap(&[Control::A]);
        assert!(!rig.shell().paused(), "the game runs");
        for _ in 0..30 {
            assert_eq!(core_buttons(&mut rig), 0, "the hold reached the game");
            rig.frames(1);
        }

        // After the release the same buttons reach the game.
        rig.pads.set(one, PadButton::East, false);
        rig.pads.set(one, PadButton::South, false);
        rig.frames(3);
        rig.pads.set(one, PadButton::East, true);
        rig.pads.set(one, PadButton::South, true);
        rig.frames(5);
        assert_eq!(core_buttons(&mut rig), A_BIT | B_BIT);
        rig.finish();
    });
}
