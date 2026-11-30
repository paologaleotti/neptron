//! The pad of a game: the device that the core gets, the travel of the
//! triggers, and the left stick as the D-pad. The test core reports what
//! it reads on port 0 in its log.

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
