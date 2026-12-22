use super::*;
use crate::generic_layout::JoystickCounts;
use crate::pad_maps::PadLayout;
use crate::raw::{HatState, RawInput};
use crate::raw_state::RawReads;

const MS: u64 = 1_000_000;
const S: u64 = 1_000 * MS;

/// A test clock that starts at an odd time, so no rule reads 0 as the
/// opening.
const T0: u64 = 7 * S;

fn counts(buttons: u32, hats: u32, axes: u32) -> JoystickCounts {
    JoystickCounts {
        buttons,
        hats,
        axes,
    }
}

/// An encoder with 12 buttons, a hat and 2 axes, read with the generic
/// layout: button 1 is B, button 2 is A, hat 0 is the D-pad.
fn encoder() -> Watched {
    let counts = counts(12, 1, 2);
    Watched {
        layout: PadLayout::Joystick(counts),
        map: PadMap::Generic(GenericLayout::for_counts(counts).unwrap()),
        state: RawState::new(RawReads::clamped(12, 1, 2)),
    }
}

/// A known gamepad: button 0 is South (B), button 1 East (A), axis 1
/// the left stick Y, axis 5 the right trigger.
fn gamepad() -> Watched {
    Watched {
        layout: PadLayout::Gamepad(counts(15, 1, 6)),
        map: PadMap::Known,
        state: RawState::new(RawReads {
            buttons: 14,
            hats: 0,
            axes: 6,
        }),
    }
}

fn press(pad: &mut Watched, index: u8, pressed: bool) {
    pad.state.apply(RawInput::JoyButton { index, pressed });
}

fn hat(pad: &mut Watched, bits: u8) {
    pad.state.apply(RawInput::JoyHat {
        index: 0,
        hat: HatState(bits),
    });
}

fn axis(pad: &mut Watched, index: u8, value: i16) {
    pad.state.apply(RawInput::JoyAxis { index, value });
}

/// One side of an axis.
fn side(index: u8, positive: bool) -> TestInput {
    TestInput::Axis { index, positive }
}

/// A test opened at `T0` on `pad` as it is.
fn opened(pad: &Watched) -> PadTest {
    let mut test = PadTest::new(T0);
    assert_eq!(test.update(pad, T0), TestStep::Stay);
    test
}

#[test]
fn the_last_input_is_a_button_with_its_letter() {
    let mut pad = encoder();
    let mut test = opened(&pad);
    assert_eq!(test.last(), None);
    press(&mut pad, 0, true);
    test.update(&pad, T0 + MS);
    assert_eq!(test.last(), Some(TestInput::Button(0)));
    assert_eq!(test.letter_of(TestInput::Button(0)), Some(Control::Y));
    assert!(test.held(Control::Y));
    press(&mut pad, 0, false);
    test.update(&pad, T0 + 2 * MS);
    assert_eq!(
        test.last(),
        Some(TestInput::Button(0)),
        "a release keeps the last press"
    );
    assert!(!test.held(Control::Y));
}

#[test]
fn an_input_with_no_letter_is_not_set() {
    let mut pad = encoder();
    let mut test = opened(&pad);
    press(&mut pad, 11, true);
    test.update(&pad, T0 + MS);
    assert_eq!(test.last(), Some(TestInput::Button(11)));
    assert_eq!(test.letter_of(TestInput::Button(11)), Some(Control::R3));
    let mut pad = encoder();
    pad.state = RawState::new(RawReads::clamped(16, 1, 2));
    let mut test = opened(&pad);
    press(&mut pad, 14, true);
    test.update(&pad, T0 + MS);
    assert_eq!(test.last(), Some(TestInput::Button(14)));
    assert_eq!(test.letter_of(TestInput::Button(14)), None, "not set");
}

#[test]
fn a_letter_with_no_input_is_not_bound() {
    let mut player = PlayerMap::new();
    player.set(Control::A, Some(Binding::Button(0))).unwrap();
    let pad = Watched {
        map: PadMap::Player(player),
        ..encoder()
    };
    let test = opened(&pad);
    assert!(test.bound(Control::A));
    assert!(!test.bound(Control::B));
    assert_eq!(test.input_of(Control::B), None);
    assert!(!test.held(Control::B));
}

#[test]
fn the_last_input_is_a_hat_direction() {
    let mut pad = encoder();
    let mut test = opened(&pad);
    hat(&mut pad, HatState::LEFT);
    test.update(&pad, T0 + MS);
    let left = TestInput::Hat {
        index: 0,
        direction: HatDirection::Left,
    };
    assert_eq!(test.last(), Some(left));
    assert_eq!(test.letter_of(left), Some(Control::Left));
    hat(&mut pad, HatState::LEFT | HatState::UP);
    test.update(&pad, T0 + 2 * MS);
    let up = TestInput::Hat {
        index: 0,
        direction: HatDirection::Up,
    };
    assert_eq!(test.last(), Some(up), "the direction that went down");
    assert!(test.held(Control::Up) && test.held(Control::Left));
}

#[test]
fn the_last_input_is_a_half_axis_with_the_letter_of_its_side() {
    let counts = counts(12, 0, 2);
    let mut pad = Watched {
        layout: PadLayout::Joystick(counts),
        map: PadMap::Generic(GenericLayout::for_counts(counts).unwrap()),
        state: RawState::new(RawReads::clamped(12, 0, 2)),
    };
    let mut test = opened(&pad);
    axis(&mut pad, 1, -32_768);
    test.update(&pad, T0 + MS);
    assert_eq!(test.last(), Some(side(1, false)));
    assert_eq!(test.letter_of(side(1, false)), Some(Control::Up));
    assert!(test.held(Control::Up));
    axis(&mut pad, 1, 0);
    test.update(&pad, T0 + 2 * MS);
    assert_eq!(
        test.last(),
        Some(side(1, false)),
        "the release of up stays up"
    );
    assert_eq!(test.letter_of(side(1, false)), Some(Control::Up));
    axis(&mut pad, 1, -32_768);
    test.update(&pad, T0 + 3 * MS);
    axis(&mut pad, 1, 32_767);
    test.update(&pad, T0 + 4 * MS);
    assert_eq!(
        test.last(),
        Some(side(1, true)),
        "from one end to the other in one frame"
    );
    assert_eq!(test.letter_of(side(1, true)), Some(Control::Down));
}

#[test]
fn the_last_input_is_a_trigger_with_its_travel() {
    let mut pad = gamepad();
    let mut test = opened(&pad);
    axis(&mut pad, 5, 16_000);
    test.update(&pad, T0 + MS);
    assert_eq!(test.last(), Some(side(5, true)));
    assert_eq!(test.letter_of(side(5, true)), Some(Control::R2));
    assert_eq!(test.axis_percent(side(5, true)), Some(48));
    assert_eq!(test.travel_percent(Control::R2), 48);
    assert!(!test.held(Control::R2), "under the threshold");
    axis(&mut pad, 5, 20_000);
    test.update(&pad, T0 + 2 * MS);
    assert!(test.held(Control::R2));
    assert_eq!(test.travel_percent(Control::L2), 0);
}

#[test]
fn a_known_pad_reads_its_standard_layout() {
    let mut pad = gamepad();
    let mut test = opened(&pad);
    assert!(test.standard());
    press(&mut pad, 0, true);
    axis(&mut pad, 1, 9_000);
    test.update(&pad, T0 + MS);
    assert_eq!(test.letter_of(TestInput::Button(0)), Some(Control::B));
    assert!(test.held(Control::B));
    assert_eq!(test.stick(Control::LeftY), Some(9_000));
    assert_eq!(test.stick(Control::A), None);
    assert_eq!(test.letter_of(side(1, true)), Some(Control::LeftY));
}

#[test]
fn a_stick_inside_the_dead_zone_is_no_input_and_no_last() {
    let mut pad = gamepad();
    let mut test = opened(&pad);
    axis(&mut pad, 0, STICK_DEAD_ZONE);
    test.update(&pad, T0 + MS);
    assert_eq!(test.last(), None, "inside the dead zone");
    assert_eq!(
        test.remaining_ns(T0 + MS),
        TEST_IDLE_TIMEOUT_NS - MS,
        "no input"
    );
    axis(&mut pad, 0, 3 * TEST_AXIS_MOVE);
    test.update(&pad, T0 + 2 * MS);
    assert_eq!(test.last(), Some(side(0, true)));
    assert_eq!(test.remaining_ns(T0 + 2 * MS), TEST_IDLE_TIMEOUT_NS);
}

#[test]
fn an_input_held_at_the_opening_is_stuck_after_its_time() {
    let mut pad = encoder();
    press(&mut pad, 2, true);
    let mut test = opened(&pad);
    let a = TestInput::Button(2);
    test.update(&pad, T0 + TEST_STUCK_NS - MS);
    assert_eq!(
        test.stuck(T0 + TEST_STUCK_NS - MS),
        None,
        "the time to release"
    );
    assert!(!test.is_stuck(a, T0 + TEST_STUCK_NS - MS));
    test.update(&pad, T0 + TEST_STUCK_NS);
    assert_eq!(test.stuck(T0 + TEST_STUCK_NS), Some(a));
    assert!(test.is_stuck(a, T0 + TEST_STUCK_NS));
    assert_eq!(test.last(), None, "held since the opening: no press");

    press(&mut pad, 2, false);
    test.update(&pad, T0 + TEST_STUCK_NS + MS);
    assert_eq!(test.stuck(T0 + TEST_STUCK_NS + MS), None, "released");
    press(&mut pad, 2, true);
    test.update(&pad, T0 + TEST_STUCK_NS + 2 * MS);
    assert_eq!(test.stuck(T0 + 10 * S), None, "a new press is not stuck");
}

#[test]
fn a_hat_held_at_the_opening_is_stuck() {
    let mut pad = encoder();
    hat(&mut pad, HatState::DOWN);
    let test = opened(&pad);
    assert_eq!(
        test.stuck(T0 + TEST_STUCK_NS),
        Some(TestInput::Hat {
            index: 0,
            direction: HatDirection::Down
        })
    );
}

#[test]
fn an_axis_that_rests_past_the_dead_zone_drifts_after_its_time() {
    let mut pad = gamepad();
    let mut test = opened(&pad);
    axis(&mut pad, 1, 9_000);
    test.update(&pad, T0 + S);
    assert_eq!(test.drifting(T0 + S), None, "it just moved");
    axis(&mut pad, 1, 9_500);
    test.update(&pad, T0 + S + TEST_DRIFT_NS - MS);
    assert_eq!(test.drifting(T0 + S + TEST_DRIFT_NS - MS), None);
    test.update(&pad, T0 + S + TEST_DRIFT_NS);
    assert_eq!(test.drifting(T0 + S + TEST_DRIFT_NS), Some(1));

    press(&mut pad, 3, true);
    test.update(&pad, T0 + 5 * S);
    assert_eq!(test.drifting(T0 + 5 * S), None, "another input");
}

#[test]
fn an_axis_in_the_dead_zone_or_at_its_end_does_not_drift() {
    let mut pad = gamepad();
    axis(&mut pad, 0, STICK_DEAD_ZONE);
    axis(&mut pad, 4, 20_000);
    let mut test = opened(&pad);
    test.update(&pad, T0 + 10 * S);
    assert_eq!(test.drifting(T0 + 10 * S), None, "dead zone and a trigger");

    let mut pad = encoder();
    pad.state = RawState::new(RawReads::clamped(12, 1, 4));
    axis(&mut pad, 3, -32_768);
    let mut test = opened(&pad);
    test.update(&pad, T0 + 10 * S);
    assert_eq!(test.drifting(T0 + 10 * S), None, "an axis at its end");
}

#[test]
fn a_and_b_held_for_their_time_leave_and_only_both() {
    let mut pad = encoder();
    let mut test = opened(&pad);
    press(&mut pad, 2, true);
    assert_eq!(test.update(&pad, T0 + S), TestStep::Stay, "A alone");
    assert_eq!(
        test.update(&pad, T0 + 5 * S),
        TestStep::Stay,
        "A alone, long"
    );
    press(&mut pad, 1, true);
    assert_eq!(
        test.update(&pad, T0 + 6 * S),
        TestStep::Stay,
        "both, from now"
    );
    assert_eq!(
        test.update(&pad, T0 + 6 * S + TEST_LEAVE_HOLD_NS - MS),
        TestStep::Stay
    );
    press(&mut pad, 1, false);
    test.update(&pad, T0 + 6 * S + TEST_LEAVE_HOLD_NS - MS / 2);
    press(&mut pad, 1, true);
    assert_eq!(
        test.update(&pad, T0 + 6 * S + TEST_LEAVE_HOLD_NS),
        TestStep::Stay,
        "a release starts the hold again"
    );
    let since = T0 + 6 * S + TEST_LEAVE_HOLD_NS;
    assert_eq!(
        test.update(&pad, since + TEST_LEAVE_HOLD_NS),
        TestStep::Leave(TestLeave::Held)
    );
}

#[test]
fn a_stuck_a_never_counts_for_the_hold() {
    let mut pad = encoder();
    press(&mut pad, 2, true);
    let mut test = opened(&pad);
    press(&mut pad, 1, true);
    test.update(&pad, T0 + S);
    assert_eq!(test.update(&pad, T0 + 5 * S), TestStep::Stay);
    press(&mut pad, 2, false);
    test.update(&pad, T0 + 6 * S);
    press(&mut pad, 2, true);
    test.update(&pad, T0 + 7 * S);
    assert_eq!(
        test.update(&pad, T0 + 7 * S + TEST_LEAVE_HOLD_NS),
        TestStep::Leave(TestLeave::Held),
        "a new press of A counts"
    );
}

#[test]
fn thirty_seconds_with_no_input_leave() {
    let mut pad = encoder();
    let mut test = opened(&pad);
    assert_eq!(test.remaining_ns(T0), TEST_IDLE_TIMEOUT_NS);
    assert_eq!(
        test.update(&pad, T0 + TEST_IDLE_TIMEOUT_NS - MS),
        TestStep::Stay
    );
    press(&mut pad, 5, true);
    let at = T0 + TEST_IDLE_TIMEOUT_NS - MS;
    test.update(&pad, at);
    assert_eq!(test.remaining_ns(at), TEST_IDLE_TIMEOUT_NS, "an input");
    assert_eq!(
        test.update(&pad, at + TEST_IDLE_TIMEOUT_NS - MS),
        TestStep::Stay,
        "a held button is no input"
    );
    assert_eq!(
        test.update(&pad, at + TEST_IDLE_TIMEOUT_NS),
        TestStep::Leave(TestLeave::Idle)
    );
    assert_eq!(test.remaining_ns(at + TEST_IDLE_TIMEOUT_NS), 0);
}

#[test]
fn a_new_map_changes_the_letters_at_once() {
    let mut pad = encoder();
    let mut test = opened(&pad);
    assert_eq!(test.letter_of(TestInput::Button(0)), Some(Control::Y));
    let mut player = PlayerMap::new();
    player.set(Control::A, Some(Binding::Button(0))).unwrap();
    pad.map = PadMap::Player(player);
    test.update(&pad, T0 + MS);
    assert_eq!(test.letter_of(TestInput::Button(0)), Some(Control::A));
    assert!(!test.standard());
}

#[test]
fn a_full_half_axis_is_a_trigger_with_its_travel() {
    let mut player = PlayerMap::new();
    let l2 = Binding::HalfAxis {
        index: 2,
        positive: true,
        full: true,
    };
    player.set(Control::L2, Some(l2)).unwrap();
    let mut pad = Watched {
        map: PadMap::Player(player),
        ..encoder()
    };
    pad.state = RawState::new(RawReads::clamped(12, 1, 4));
    axis(&mut pad, 2, -32_768);
    let mut test = opened(&pad);
    assert_eq!(test.travel_percent(Control::L2), 0);
    axis(&mut pad, 2, 0);
    test.update(&pad, T0 + 10 * S);
    assert_eq!(test.travel_percent(Control::L2), 50);
    assert_eq!(test.last(), Some(side(2, true)), "a half pull");
    assert_eq!(test.letter_of(side(2, true)), Some(Control::L2));
    assert_eq!(test.drifting(T0 + 20 * S), None, "a trigger does not drift");
}

#[test]
fn the_test_bindings_cover_the_standard_and_the_generic_layouts() {
    let standard = test_bindings(&PadMap::Known);
    assert_eq!(standard.get(Control::B), Some(Binding::Button(0)));
    assert_eq!(standard.get(Control::Right), Some(Binding::Button(13)));
    assert!(matches!(
        standard.get(Control::R2),
        Some(Binding::HalfAxis { index: 5, .. })
    ));
    let layout = GenericLayout::for_counts(counts(12, 0, 4)).unwrap();
    let generic = test_bindings(&PadMap::Generic(layout));
    assert_eq!(generic.get(Control::Y), Some(Binding::Button(0)));
    assert_eq!(
        generic.get(Control::Left),
        Some(Binding::HalfAxis {
            index: 0,
            positive: false,
            full: false
        })
    );
    assert_eq!(
        generic.get(Control::RightY),
        Some(Binding::Stick {
            index: 3,
            inverted: false
        })
    );
}

/// A pad whose axis 2 is L2 over its full range, resting at -32768, and
/// whose axis 3 has no letter.
fn full_trigger_pad() -> Watched {
    let mut player = PlayerMap::new();
    let l2 = Binding::HalfAxis {
        index: 2,
        positive: true,
        full: true,
    };
    player.set(Control::L2, Some(l2)).unwrap();
    player.set(Control::A, Some(Binding::Button(2))).unwrap();
    let mut pad = Watched {
        map: PadMap::Player(player),
        ..encoder()
    };
    pad.state = RawState::new(RawReads::clamped(12, 1, 4));
    axis(&mut pad, 2, -32_768);
    axis(&mut pad, 3, -32_768);
    pad
}

#[test]
fn an_axis_that_rests_at_its_end_is_the_last_input_from_any_pull() {
    for index in [2, 3] {
        for value in [32_767, 0, -20_000] {
            let mut pad = full_trigger_pad();
            let mut test = opened(&pad);
            axis(&mut pad, index, value);
            test.update(&pad, T0 + MS);
            assert_eq!(
                test.last(),
                Some(side(index, true)),
                "axis {index} to {value} in one frame"
            );
            assert!(test.input_down(side(index, true)));
        }
    }
}

#[test]
fn a_slow_release_does_not_take_the_last_input_back() {
    for index in [2, 3] {
        let mut pad = full_trigger_pad();
        let mut test = opened(&pad);
        axis(&mut pad, index, 32_767);
        test.update(&pad, T0 + MS);
        press(&mut pad, 2, true);
        test.update(&pad, T0 + 2 * MS);
        for (n, value) in (3..).zip((-32_768..=32_767).rev().step_by(5_000)) {
            axis(&mut pad, index, value);
            test.update(&pad, T0 + n * MS);
            assert_eq!(
                test.last(),
                Some(TestInput::Button(2)),
                "axis {index} at {value}"
            );
        }
        axis(&mut pad, index, -32_768);
        test.update(&pad, T0 + 50 * MS);
        assert_eq!(test.last(), Some(TestInput::Button(2)));
        assert!(!test.input_down(side(index, true)));
    }
}

#[test]
fn a_stick_gives_its_signed_percent() {
    let mut pad = gamepad();
    let mut test = opened(&pad);
    axis(&mut pad, 1, -13_107);
    test.update(&pad, T0 + MS);
    let up = side(1, false);
    assert_eq!(test.last(), Some(up));
    assert_eq!(test.axis_percent(up), Some(-40));
    axis(&mut pad, 1, -32_768);
    test.update(&pad, T0 + 2 * MS);
    assert_eq!(test.axis_percent(up), Some(-100));
    assert_eq!(test.axis_percent(TestInput::Button(0)), None);
}

#[test]
fn a_direction_comes_from_its_letter_or_from_the_left_stick() {
    let mut pad = gamepad();
    let mut test = opened(&pad);
    assert_eq!(test.direction_input(Control::Up), None);
    axis(&mut pad, 1, -STICK_DPAD_PRESS);
    test.update(&pad, T0 + MS);
    assert_eq!(test.direction_input(Control::Up), Some(side(1, false)));
    assert_eq!(test.direction_input(Control::Down), None);
    assert_eq!(test.direction_input(Control::A), None);
    axis(&mut pad, 1, 1 - STICK_DPAD_PRESS);
    test.update(&pad, T0 + 2 * MS);
    assert_eq!(test.direction_input(Control::Up), None, "not far enough");
    press(&mut pad, 10, true);
    test.update(&pad, T0 + 3 * MS);
    let held: Vec<_> = [Control::Up, Control::Down, Control::Left, Control::Right]
        .into_iter()
        .filter_map(|c| test.direction_input(c))
        .collect();
    assert_eq!(held, [TestInput::Button(10)], "a D-pad button");
}

#[test]
fn the_test_ends_after_its_total_time_also_with_input() {
    let mut pad = encoder();
    let mut test = opened(&pad);
    let mut at = T0;
    let mut down = false;
    let left = loop {
        at += S;
        down = !down;
        press(&mut pad, 5, down);
        match test.update(&pad, at) {
            TestStep::Stay => assert!(at - T0 < TEST_TOTAL_TIMEOUT_NS, "the test does not end"),
            TestStep::Leave(why) => break why,
        }
    };
    assert_eq!(left, TestLeave::TooLong);
    assert_eq!(at - T0, TEST_TOTAL_TIMEOUT_NS);
}

#[test]
fn an_axis_of_two_buttons_shows_each_button_and_the_value_of_the_stick() {
    let mut pad = joystick_with_pair();
    let mut test = PadTest::new(0);
    test.update(&pad, 0);
    assert_eq!(test.stick(Control::LeftX), Some(0));
    for (index, value) in [(4, -32_767), (5, 32_767)] {
        pad.state.apply(RawInput::JoyButton {
            index,
            pressed: true,
        });
        test.update(&pad, 1);
        assert_eq!(test.last(), Some(TestInput::Button(index)));
        assert_eq!(
            test.letter_of(TestInput::Button(index)),
            Some(Control::LeftX)
        );
        assert_eq!(
            test.input_of(Control::LeftX),
            Some(TestInput::Button(index))
        );
        assert_eq!(test.stick(Control::LeftX), Some(value));
        pad.state.apply(RawInput::JoyButton {
            index,
            pressed: false,
        });
        test.update(&pad, 2);
    }
}

fn joystick_with_pair() -> Watched {
    let mut player = PlayerMap::new();
    player
        .set(Control::LeftX, Binding::parse("b4,b5").ok())
        .unwrap();
    let counts = crate::JoystickCounts {
        buttons: 8,
        hats: 0,
        axes: 0,
    };
    Watched {
        layout: crate::PadLayout::Joystick(counts),
        map: PadMap::Player(player),
        state: RawState::new(crate::RawReads::clamped(8, 0, 0)),
    }
}
