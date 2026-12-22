//! The pad of a game: the device that the core gets, the travel of the
//! triggers, and the left stick as the D-pad. The test core reports what
//! it reads on port 0 in its log.

use neptron_input::{ControlTable, LETTERS, QUICK_MENU_HOLD_NS};
use neptron_session::PadSetup;
use neptron_testcore::TEST_DUALSHOCK;
use neptron_types::Control;

use crate::harness::{Rig, Setup};
use crate::with_script;

const SCRIPT: &str = "neptron-testcore 7\ncontrollers\n";

/// The report lines of the test core in the log of the last frame.
fn reports(rig: &Rig) -> Vec<String> {
    rig.session
        .core_logs()
        .iter()
        .filter(|r| r.text.starts_with("input "))
        .map(|r| r.text.clone())
        .collect()
}

#[test]
fn the_core_gets_its_analog_pad_and_the_travel_of_the_triggers() {
    with_script!(
        "the_core_gets_its_analog_pad_and_the_travel_of_the_triggers",
        SCRIPT,
        |dir| {
            let setup = Setup {
                pad: PadSetup {
                    device: Some(TEST_DUALSHOCK),
                    stick_dpad: false,
                },
                ..Setup::default()
            };
            let mut rig = Rig::launch(dir, setup);
            assert_eq!(rig.session.host().port_devices()[0], TEST_DUALSHOCK);
            rig.run(1);
            let now = rig.clock_ns();
            rig.input.set(now, 0, Control::L2Analog, 12_000);
            rig.input.set(now, 0, Control::LeftY, -20_000);
            rig.run(1);
            assert_eq!(
                reports(&rig),
                ["input device 261 l2 12000 r2 0 lx 0 ly -20000"]
            );
        }
    );
}

#[test]
fn with_no_analog_pad_the_core_gets_the_joypad() {
    with_script!(
        "with_no_analog_pad_the_core_gets_the_joypad",
        SCRIPT,
        |dir| {
            let rig = Rig::launch(dir, Setup::default());
            assert_eq!(rig.session.host().port_devices(), [1; 4]);
        }
    );
}

#[test]
fn on_a_core_with_no_stick_the_left_stick_moves_the_d_pad_of_the_game() {
    with_script!(
        "on_a_core_with_no_stick_the_left_stick_moves_the_d_pad_of_the_game",
        "neptron-testcore 1\n",
        |dir| {
            let setup = Setup {
                pad: PadSetup {
                    device: None,
                    stick_dpad: true,
                },
                ..Setup::default()
            };
            let mut rig = Rig::launch(dir, setup);
            rig.run(1);
            let now = rig.clock_ns();
            rig.input.set(now, 0, Control::LeftX, 25_000);
            rig.run(1);
            let frame = rig.core_frame();
            let right = 1 << 7;
            let picture = rig.session.last_frame().expect("a frame in memory");
            assert_eq!(
                crate::harness::frame_hash(&picture),
                crate::harness::expected(&picture, frame, right),
                "the core read Right"
            );
        }
    );
}

/// The bit of `letter` in the buttons that the test core read.
fn bit(letter: Control) -> u16 {
    let place = LETTERS.iter().position(|l| *l == letter).expect("a letter");
    1 << place
}

/// Launches the test core with `changes` on port 0, presses each letter of
/// `pairs` alone on the controller, and checks that the core reads the
/// other letter of the pair while the session keeps the letter that was
/// pressed.
fn reads_through(dir: &std::path::Path, changes: &[(Control, Control)], pairs: &[[Control; 2]]) {
    let mut rig = Rig::launch(dir, Setup::default());
    let table = ControlTable::one_to_one(changes).expect("a one-to-one table");
    rig.session.set_controls(0, table);
    rig.run(1);
    for [pressed, game] in pairs {
        let now = rig.clock_ns();
        rig.input.set(now, 0, *pressed, 1);
        rig.run(1);
        let frame = rig.core_frame();
        let picture = rig.session.last_frame().expect("a frame in memory");
        assert_eq!(
            crate::harness::frame_hash(&picture),
            crate::harness::expected(&picture, frame, bit(*game)),
            "{pressed:?} of the controller is {game:?} of the game"
        );
        assert!(rig.session.ports().is_held(0, *pressed));
        assert_eq!(
            rig.session
                .input_events()
                .iter()
                .map(|e| e.control)
                .collect::<Vec<_>>(),
            [*pressed],
            "the menus read the letter of the controller"
        );
        let now = rig.clock_ns();
        rig.input.set(now, 0, *pressed, 0);
        rig.run(1);
    }
}

#[test]
fn a_capcom_layout_gives_the_core_other_letters_than_the_menus() {
    use Control::{A, B, L, L2, R, R2, X, Y};
    with_script!(
        "a_capcom_layout_gives_the_core_other_letters_than_the_menus",
        "neptron-testcore 1\n",
        |dir| {
            reads_through(
                dir,
                &[(L, R), (R, R2), (L2, L), (R2, L2)],
                &[
                    [Y, Y],
                    [X, X],
                    [R, L],
                    [B, B],
                    [A, A],
                    [R2, R],
                    [L, L2],
                    [L2, R2],
                ],
            );
        }
    );
}

#[test]
fn a_neo_geo_row_gives_the_core_a_b_c_d_from_the_bottom_row() {
    use Control::{A, B, L2, R2, X, Y};
    with_script!(
        "a_neo_geo_row_gives_the_core_a_b_c_d_from_the_bottom_row",
        "neptron-testcore 1\n",
        |dir| {
            reads_through(
                dir,
                &[(Y, R2), (X, L2), (R2, Y), (L2, X)],
                &[[B, B], [A, A], [R2, Y], [L2, X]],
            );
        }
    );
}

#[test]
fn a_mega_drive_layout_gives_the_core_a_b_c_from_the_bottom_row() {
    use Control::{A, B, L, L2, R, R2, X, Y};
    with_script!(
        "a_mega_drive_layout_gives_the_core_a_b_c_from_the_bottom_row",
        "neptron-testcore 1\n",
        |dir| {
            reads_through(
                dir,
                &[(L, Y), (Y, B), (B, A), (A, R2), (L2, L), (R2, L2)],
                &[[Y, L], [X, X], [R, R], [B, Y], [A, B], [R2, A]],
            );
        }
    );
}

#[test]
fn a_table_of_one_port_leaves_the_other_ports_alone() {
    use Control::{A, B};
    with_script!(
        "a_table_of_one_port_leaves_the_other_ports_alone",
        "neptron-testcore 1\n",
        |dir| {
            let mut rig = Rig::launch(dir, Setup::default());
            let table = ControlTable::one_to_one(&[(B, A), (A, B)]).expect("a table");
            rig.session.set_controls(1, table);
            rig.session.set_controls(usize::MAX, table);
            rig.run(1);
            let now = rig.clock_ns();
            rig.input.set(now, 0, A, 1);
            rig.run(1);
            let frame = rig.core_frame();
            let picture = rig.session.last_frame().expect("a frame in memory");
            assert_eq!(
                crate::harness::frame_hash(&picture),
                crate::harness::expected(&picture, frame, bit(A))
            );
        }
    );
}

#[test]
fn the_travel_of_a_trigger_reaches_the_letter_that_the_table_gives_it() {
    use Control::{L, L2, L2Analog, R2, R2Analog};
    with_script!(
        "the_travel_of_a_trigger_reaches_the_letter_that_the_table_gives_it",
        SCRIPT,
        |dir| {
            let mut rig = Rig::launch(dir, Setup::default());
            let table = ControlTable::one_to_one(&[(L2, R2), (R2, L), (L, L2)]).expect("a table");
            rig.session.set_controls(0, table);
            rig.run(1);
            let now = rig.clock_ns();
            rig.input.set(now, 0, R2Analog, 12_000);
            rig.input.set(now, 0, L2Analog, 500);
            rig.input.set(now, 0, L, 1);
            rig.run(1);
            let device = rig.session.host().port_devices()[0];
            assert_eq!(
                reports(&rig),
                [format!("input device {device} l2 12000 r2 32767 lx 0 ly 0")]
            );
        }
    );
}

#[test]
fn the_quick_menu_opens_whatever_the_table_does_to_its_buttons() {
    use Control::{A, B, Select, Start};
    with_script!(
        "the_quick_menu_opens_whatever_the_table_does_to_its_buttons",
        "neptron-testcore 1\n",
        |dir| {
            let mut rig = Rig::launch(dir, Setup::default());
            let table =
                ControlTable::one_to_one(&[(Select, A), (A, Select), (Start, B), (B, Start)])
                    .expect("a table");
            rig.session.set_controls(0, table);
            rig.run(1);
            let now = rig.clock_ns();
            rig.input.set(now, 0, Select, 1);
            rig.input.set(now, 0, Start, 1);
            let frames = QUICK_MENU_HOLD_NS / 16_000_000 + 5;
            rig.run(frames);
            assert!(rig.session.paused(), "the quick menu opened");
        }
    );
}
