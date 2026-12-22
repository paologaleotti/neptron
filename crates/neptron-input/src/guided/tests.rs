use super::*;
use crate::raw::{HatState, RawInput};
use crate::raw_state::RawReads;

const MS: u64 = 1_000_000;

/// A pad and a guided mapping, with the time of the frame.
struct Rig {
    state: RawState,
    guided: GuidedMapping,
    now: u64,
}

impl Rig {
    fn new(axes: &[(u8, i16)]) -> Self {
        let mut state = RawState::new(RawReads {
            buttons: 12,
            hats: 1,
            axes: 6,
        });
        for (index, value) in axes {
            state.apply(RawInput::JoyAxis {
                index: *index,
                value: *value,
            });
        }
        let mut rig = Self {
            state,
            guided: GuidedMapping::new(ControllerKind::Other),
            now: 1_000 * MS,
        };
        rig.frame(0);
        rig
    }

    fn frame(&mut self, after_ms: u64) -> Guided {
        self.now += after_ms * MS;
        self.guided.update(&self.state, self.now)
    }

    fn set(&mut self, input: RawInput) -> Guided {
        self.state.apply(input);
        self.frame(16)
    }

    fn button(&mut self, index: u8) -> Guided {
        self.set(RawInput::JoyButton {
            index,
            pressed: true,
        });
        self.set(RawInput::JoyButton {
            index,
            pressed: false,
        })
    }

    fn hat(&mut self, bits: u8) -> Guided {
        self.set(RawInput::JoyHat {
            index: 0,
            hat: HatState(bits),
        });
        self.set(RawInput::JoyHat {
            index: 0,
            hat: HatState::default(),
        })
    }

    fn axis(&mut self, index: u8, value: i16, rest: i16) -> Guided {
        self.set(RawInput::JoyAxis { index, value });
        self.set(RawInput::JoyAxis { index, value: rest })
    }

    fn hold(&mut self, index: u8, ms: u64) -> Guided {
        self.set(RawInput::JoyButton {
            index,
            pressed: true,
        });
        let shown = self.frame(ms);
        self.set(RawInput::JoyButton {
            index,
            pressed: false,
        });
        shown
    }

    fn prompt(&mut self) -> Prompt {
        match self.frame(0) {
            Guided::Prompt(prompt) => prompt,
            other => panic!("no prompt: {other:?}"),
        }
    }
}

fn up(index: u8) -> Binding {
    Binding::Hat {
        index,
        direction: HatDirection::Up,
    }
}

#[test]
fn each_kind_asks_for_its_places_and_every_step_once() {
    let counts = [
        (ControllerKind::Stick8, 12),
        (ControllerKind::Stick6, 10),
        (ControllerKind::Pad6, 12),
        (ControllerKind::Gamepad, 18),
        (ControllerKind::Other, 20),
    ];
    for (kind, count) in counts {
        let steps = guided_steps(kind);
        assert_eq!(steps.len(), count, "{kind:?}");
        for (i, control) in steps.iter().enumerate() {
            assert!(!steps[i + 1..].contains(control), "{kind:?}: {control:?}");
        }
        for place in kind.places() {
            let derived = matches!(place.letter, Control::Down | Control::Left);
            assert!(
                derived || steps.contains(&place.letter),
                "{kind:?}: {place:?}"
            );
        }
    }
}

#[test]
fn a_full_mapping_records_hats_buttons_axes_and_sticks() {
    let mut rig = Rig::new(&[(4, -32_768)]);
    let prompt = rig.prompt();
    assert_eq!((prompt.step, prompt.control), (0, Control::Up));
    for bits in [
        HatState::UP,
        HatState::DOWN,
        HatState::LEFT,
        HatState::RIGHT,
    ] {
        rig.hat(bits);
    }
    for index in [2, 1, 3, 0, 4, 5] {
        rig.button(index);
    }
    assert_eq!(rig.prompt().control, Control::L2);
    rig.axis(4, 32_767, -32_768);
    rig.axis(5, -20_000, 0);
    for index in [10, 11, 9, 8] {
        rig.button(index);
    }
    assert_eq!(rig.prompt().control, Control::LeftX);
    rig.axis(0, 32_767, 0);
    rig.axis(1, -32_768, 0);
    rig.axis(2, 30_000, 0);
    let done = rig.axis(3, 30_000, 0);
    let Guided::Done(map) = done else {
        panic!("{done:?}");
    };
    assert_eq!(map.get(Control::Up), Some(up(0)));
    assert_eq!(
        map.get(Control::Right),
        Some(Binding::Hat {
            index: 0,
            direction: HatDirection::Right
        })
    );
    assert_eq!(map.get(Control::A), Some(Binding::Button(2)));
    assert_eq!(map.get(Control::Select), Some(Binding::Button(8)));
    assert_eq!(
        map.get(Control::L2),
        Some(Binding::HalfAxis {
            index: 4,
            positive: true,
            full: true
        }),
        "a trigger at full travel counts from its rest"
    );
    assert_eq!(
        map.get(Control::R2),
        Some(Binding::HalfAxis {
            index: 5,
            positive: false,
            full: false
        })
    );
    assert_eq!(
        map.get(Control::LeftX),
        Some(Binding::Stick {
            index: 0,
            inverted: false
        })
    );
    assert_eq!(
        map.get(Control::LeftY),
        Some(Binding::Stick {
            index: 1,
            inverted: true
        }),
        "a move up for a prompt of down is an inverted axis"
    );
    assert_eq!(map.menu_gaps().count(), 0);
    assert!(map.has_menu_combo());
}

#[test]
fn the_pad_must_be_neutral_before_a_step_takes_an_input() {
    let mut rig = Rig::new(&[]);
    rig.guided = GuidedMapping::new(ControllerKind::Other);
    rig.set(RawInput::JoyButton {
        index: 2,
        pressed: true,
    });
    rig.set(RawInput::JoyButton {
        index: 2,
        pressed: false,
    });
    assert_eq!(
        rig.prompt().step,
        0,
        "the release of a press from before the start counts for nothing"
    );
    rig.set(RawInput::JoyHat {
        index: 0,
        hat: HatState(HatState::UP),
    });
    rig.set(RawInput::JoyButton {
        index: 3,
        pressed: true,
    });
    rig.set(RawInput::JoyHat {
        index: 0,
        hat: HatState::default(),
    });
    assert_eq!(rig.prompt().step, 1, "up is taken");
    rig.set(RawInput::JoyButton {
        index: 3,
        pressed: false,
    });
    assert_eq!(rig.prompt().step, 1, "a held button does not fill Down");
    rig.hat(HatState::DOWN);
    assert_eq!(rig.prompt().step, 2);
}

#[test]
fn a_hold_skips_a_step_and_a_shorter_press_records_it() {
    let mut rig = Rig::new(&[]);
    let shown = rig.hold(0, 1_900);
    assert!(matches!(shown, Guided::Prompt(p) if p.holding && p.step == 0));
    assert_eq!(rig.guided.map().get(Control::Up), Some(Binding::Button(0)));
    let shown = rig.hold(1, 2_000);
    assert!(
        matches!(shown, Guided::Prompt(p) if p.step == 2 && p.note == Some(GuidedNote::Skipped(Control::Down))),
        "{shown:?}"
    );
    assert_eq!(rig.guided.map().get(Control::Down), None);
    assert_eq!(
        rig.prompt().step,
        2,
        "the release of the hold counts for nothing"
    );
}

#[test]
fn a_hold_to_the_rest_limit_skips_every_step_that_is_left() {
    let mut rig = Rig::new(&[]);
    rig.hat(HatState::UP);
    rig.set(RawInput::JoyButton {
        index: 3,
        pressed: true,
    });
    let shown = rig.frame(2_000);
    assert!(
        matches!(shown, Guided::Prompt(p) if p.step == 2 && p.holding && p.note == Some(GuidedNote::Skipped(Control::Down))),
        "{shown:?}"
    );
    let shown = rig.frame(2_900);
    assert!(
        matches!(shown, Guided::Prompt(p) if p.step == 2 && p.holding),
        "not yet: {shown:?}"
    );
    let Guided::Done(map) = rig.frame(100) else {
        panic!("the rest is skipped")
    };
    assert_eq!(map.bindings().count(), 1, "only Up is set");
    assert!(!rig.guided.neutral(), "the button of the skip is down");
}

#[test]
fn a_release_after_a_skip_goes_on_with_the_next_step() {
    let mut rig = Rig::new(&[]);
    rig.hold(0, 2_000);
    let shown = rig.frame(4_000);
    assert!(
        matches!(shown, Guided::Prompt(p) if p.step == 1 && !p.holding),
        "the release ended the hold: {shown:?}"
    );
    rig.button(1);
    assert_eq!(
        rig.guided.map().get(Control::Down),
        Some(Binding::Button(1))
    );
}

#[test]
fn a_last_skip_ends_with_the_pad_held_and_neutral_follows_the_release() {
    let mut rig = Rig::new(&[]);
    for _ in 1..OTHER_STEPS.len() {
        rig.hold(0, 2_000);
    }
    assert!(rig.guided.neutral());
    rig.set(RawInput::JoyButton {
        index: 1,
        pressed: true,
    });
    let shown = rig.frame(2_000);
    assert!(matches!(shown, Guided::Done(_)), "{shown:?}");
    assert!(!rig.guided.neutral(), "the button of the skip is down");
    let shown = rig.set(RawInput::JoyButton {
        index: 1,
        pressed: false,
    });
    assert!(matches!(shown, Guided::Done(_)), "{shown:?}");
    assert!(rig.guided.neutral());
}

#[test]
fn an_input_used_twice_asks_and_another_input_goes_on() {
    let mut rig = Rig::new(&[]);
    rig.hat(HatState::UP);
    rig.hat(HatState::UP);
    let prompt = rig.prompt();
    assert_eq!(prompt.step, 1);
    assert_eq!(prompt.note, Some(GuidedNote::Taken(Control::Up)));
    rig.hat(HatState::DOWN);
    let prompt = rig.prompt();
    assert_eq!((prompt.step, prompt.note), (2, None));
}

#[test]
fn a_stick_step_takes_only_a_centred_axis_and_shares_it_with_the_d_pad() {
    let mut rig = Rig::new(&[(4, -32_768)]);
    rig.axis(1, -32_768, 0);
    rig.axis(1, 32_767, 0);
    rig.axis(0, -32_768, 0);
    rig.axis(0, 32_767, 0);
    for _ in 0..12 {
        rig.hold(0, 2_000);
    }
    assert_eq!(rig.prompt().control, Control::LeftX);
    rig.button(5);
    assert_eq!(rig.prompt().note, Some(GuidedNote::NeedsStick));
    rig.axis(4, 32_767, -32_768);
    let prompt = rig.prompt();
    assert_eq!(
        (prompt.control, prompt.note),
        (Control::LeftX, Some(GuidedNote::NeedsStick)),
        "a trigger is no stick"
    );
    rig.axis(0, 32_767, 0);
    assert_eq!(
        rig.prompt().control,
        Control::LeftY,
        "the D-pad axis is the stick too"
    );
    rig.axis(0, 32_767, 0);
    assert_eq!(
        rig.prompt().note,
        Some(GuidedNote::Taken(Control::Right)),
        "one axis is one stick axis"
    );
}

#[test]
fn an_axis_that_shakes_at_the_threshold_gives_one_press() {
    let mut rig = Rig::new(&[(4, -32_768)]);
    for value in [
        MAP_AXIS_THRESHOLD,
        MAP_AXIS_THRESHOLD - 100,
        MAP_AXIS_THRESHOLD,
    ] {
        rig.set(RawInput::JoyAxis { index: 0, value });
    }
    assert!(matches!(rig.frame(0), Guided::Prompt(p) if p.step == 0 && p.holding));
    let held = rig.prompt().remaining_ns;
    rig.frame(1_000);
    assert_eq!(
        rig.prompt().remaining_ns,
        held - 1_000 * MS,
        "a shake above the release level is no release"
    );
    rig.set(RawInput::JoyAxis {
        index: 0,
        value: MAP_AXIS_RELEASE,
    });
    assert_eq!(rig.prompt().step, 1, "released at the release level");
    // A trigger that rests low stays pressed until its low quarter.
    rig.set(RawInput::JoyAxis { index: 4, value: 0 });
    rig.set(RawInput::JoyAxis {
        index: 4,
        value: -10_000,
    });
    assert_eq!(rig.prompt().step, 1, "not released yet");
    rig.set(RawInput::JoyAxis {
        index: 4,
        value: -MAP_AXIS_THRESHOLD,
    });
    assert_eq!(rig.prompt().step, 2);
}

#[test]
fn a_pad_held_between_steps_asks_for_a_release() {
    let mut rig = Rig::new(&[]);
    rig.guided = GuidedMapping::new(ControllerKind::Other);
    rig.set(RawInput::JoyButton {
        index: 2,
        pressed: true,
    });
    assert!(!rig.prompt().release);
    rig.frame(MAP_RELEASE_HINT_NS / MS - 1);
    assert!(!rig.prompt().release, "not before the hint time");
    rig.frame(1);
    assert!(rig.prompt().release);
    rig.set(RawInput::JoyButton {
        index: 2,
        pressed: false,
    });
    assert!(!rig.prompt().release, "the pad is neutral");
    rig.set(RawInput::JoyButton {
        index: 3,
        pressed: true,
    });
    rig.frame(3_000);
    assert!(!rig.prompt().release, "a hold to skip is no wait");
}

#[test]
fn a_mapping_ends_at_its_total_time_even_with_input() {
    let mut rig = Rig::new(&[]);
    let start = rig.now;
    loop {
        rig.set(RawInput::JoyButton {
            index: 11,
            pressed: true,
        });
        let shown = rig.set(RawInput::JoyButton {
            index: 11,
            pressed: false,
        });
        if shown == Guided::TimedOut {
            break;
        }
        let Guided::Prompt(prompt) = shown else {
            panic!("{shown:?}");
        };
        let total_left = MAP_TOTAL_TIMEOUT_NS - (rig.now - start);
        assert_eq!(prompt.remaining_ns, total_left.min(MAP_IDLE_TIMEOUT_NS));
        // A stick step takes no button, so the mapping gets input and
        // never ends by itself.
        rig.frame(5_000);
    }
    let ran = rig.now - start;
    assert!(
        (MAP_TOTAL_TIMEOUT_NS..MAP_TOTAL_TIMEOUT_NS + 6_000 * MS).contains(&ran),
        "{ran}"
    );
}

#[test]
fn the_mapping_times_out_with_no_press_and_counts_down() {
    let mut rig = Rig::new(&[]);
    assert_eq!(rig.prompt().remaining_ns, MAP_IDLE_TIMEOUT_NS);
    assert_eq!(
        rig.frame(5_000),
        Guided::Prompt(Prompt {
            step: 0,
            steps: OTHER_STEPS.len(),
            control: Control::Up,
            end: None,
            note: None,
            remaining_ns: MAP_IDLE_TIMEOUT_NS - 5_000 * MS,
            holding: false,
            release: false,
        })
    );
    rig.button(4);
    assert_eq!(
        rig.prompt().remaining_ns,
        MAP_IDLE_TIMEOUT_NS,
        "a release starts it again"
    );
    rig.state.apply(RawInput::JoyAxis {
        index: 0,
        value: 3_000,
    });
    rig.frame(14_999);
    assert!(
        matches!(rig.frame(0), Guided::Prompt(_)),
        "noise is no input"
    );
    assert_eq!(rig.frame(1), Guided::TimedOut);
    rig.button(5);
    assert_eq!(rig.frame(0), Guided::TimedOut, "it stays over");
}

fn kind_rig(guided: GuidedMapping) -> Rig {
    let mut rig = Rig::new(&[(4, -32_768)]);
    rig.guided = guided;
    rig.frame(0);
    rig
}

fn b(text: &str) -> Binding {
    Binding::parse(text).expect("a binding")
}

fn done(shown: Guided) -> PlayerMap {
    let Guided::Done(map) = shown else {
        panic!("not done: {shown:?}");
    };
    map
}

#[test]
fn a_lever_on_a_hat_gives_down_and_left_with_no_step() {
    let mut rig = kind_rig(GuidedMapping::new(ControllerKind::Stick8));
    rig.hat(HatState::UP);
    let prompt = rig.prompt();
    assert_eq!(
        (prompt.step, prompt.steps, prompt.control),
        (1, 12, Control::Right)
    );
    rig.hat(HatState::RIGHT);
    let prompt = rig.prompt();
    assert_eq!(
        (prompt.step, prompt.steps, prompt.control),
        (2, 12, Control::Y)
    );
    let map = *rig.guided.map();
    assert_eq!(map.get(Control::Down), Some(b("h0down")));
    assert_eq!(map.get(Control::Left), Some(b("h0left")));
    let mut shown = rig.frame(0);
    for index in [0, 3, 5, 4, 1, 2, 7, 6, 9, 8] {
        shown = rig.button(index);
    }
    let map = done(shown);
    for (control, text) in [
        (Control::Y, "b0"),
        (Control::X, "b3"),
        (Control::R, "b5"),
        (Control::L, "b4"),
        (Control::B, "b1"),
        (Control::A, "b2"),
        (Control::R2, "b7"),
        (Control::L2, "b6"),
        (Control::Start, "b9"),
        (Control::Select, "b8"),
    ] {
        assert_eq!(map.get(control), Some(b(text)), "{control:?}");
    }
    assert_eq!(map.menu_gaps().count(), 0);
}

#[test]
fn a_lever_on_an_axis_gives_the_other_side_and_a_reversed_axis_too() {
    let mut rig = kind_rig(GuidedMapping::new(ControllerKind::Gamepad));
    rig.axis(1, 32_767, 0);
    rig.axis(0, 32_767, 0);
    let map = rig.guided.map();
    assert_eq!(map.get(Control::Up), Some(b("a1+")));
    assert_eq!(map.get(Control::Down), Some(b("a1-")));
    assert_eq!(map.get(Control::Left), Some(b("a0-")));
    assert_eq!(rig.prompt().control, Control::B);
}

#[test]
fn a_lever_on_buttons_asks_for_down_and_left_after_right() {
    let mut rig = kind_rig(GuidedMapping::new(ControllerKind::Stick6));
    assert_eq!(rig.prompt().steps, 10);
    rig.button(0);
    assert_eq!(
        (rig.prompt().control, rig.prompt().steps),
        (Control::Right, 11)
    );
    rig.button(1);
    assert_eq!(
        (rig.prompt().control, rig.prompt().steps),
        (Control::Down, 12)
    );
    rig.button(2);
    assert_eq!(rig.prompt().control, Control::Left);
    rig.button(3);
    assert_eq!(rig.prompt().control, Control::Y);
    assert_eq!(rig.guided.map().menu_gaps().count(), 2, "A and B");
}

#[test]
fn a_trigger_as_up_has_no_other_side() {
    let mut rig = kind_rig(GuidedMapping::new(ControllerKind::Stick6));
    rig.axis(4, 32_767, -32_768);
    assert_eq!(rig.guided.map().get(Control::Down), None);
    rig.hat(HatState::RIGHT);
    assert_eq!(rig.prompt().control, Control::Down);
}

#[test]
fn a_skipped_up_still_asks_for_down() {
    let mut rig = kind_rig(GuidedMapping::new(ControllerKind::Stick8));
    rig.hold(0, 2_000);
    rig.hat(HatState::RIGHT);
    assert_eq!(rig.prompt().control, Control::Down);
}

#[test]
fn an_input_with_a_letter_is_never_taken_for_a_second_one() {
    let mut rig = kind_rig(GuidedMapping::new(ControllerKind::Stick8));
    rig.hat(HatState::UP);
    rig.hat(HatState::RIGHT);
    rig.button(0);
    for _ in 0..3 {
        rig.button(0);
        let prompt = rig.prompt();
        assert_eq!(
            (prompt.control, prompt.note),
            (Control::X, Some(GuidedNote::Taken(Control::Y)))
        );
        assert_eq!(rig.guided.map().get(Control::X), None);
    }
    rig.hat(HatState::DOWN);
    assert_eq!(
        rig.prompt().note,
        Some(GuidedNote::Taken(Control::Down)),
        "also one that no step asked for"
    );
    rig.button(3);
    let prompt = rig.prompt();
    assert_eq!((prompt.control, prompt.note), (Control::R, None));
    rig.button(3);
    assert_eq!(rig.prompt().note, Some(GuidedNote::Taken(Control::X)));
    rig.hold(3, 2_000);
    assert_eq!(rig.prompt().control, Control::L, "a hold skips it");
}

#[test]
fn a_run_for_the_missing_controls_keeps_every_other_one() {
    let mut map = PlayerMap::new();
    for (control, text) in [
        (Control::Up, "h0up"),
        (Control::Down, "h0down"),
        (Control::A, "b2"),
        (Control::R3, "b11"),
    ] {
        map.set(control, Some(b(text))).unwrap();
    }
    let mut rig = kind_rig(GuidedMapping::missing(ControllerKind::Stick8, map));
    let prompt = rig.prompt();
    assert_eq!((prompt.control, prompt.steps), (Control::Right, 3));
    rig.hat(HatState::RIGHT);
    let prompt = rig.prompt();
    assert_eq!(
        (prompt.control, prompt.step, prompt.steps),
        (Control::B, 1, 2),
        "Left follows from Right"
    );
    let map = done(rig.button(1));
    assert_eq!(map.menu_gaps().count(), 0);
    assert_eq!(map.get(Control::A), Some(b("b2")));
    assert_eq!(map.get(Control::R3), Some(b("b11")));
    assert_eq!(map.get(Control::Y), None, "a skipped letter is not asked");

    let mut rig = kind_rig(GuidedMapping::missing(ControllerKind::Other, map));
    assert_eq!(done(rig.frame(0)), map, "nothing is missing");
}

#[test]
fn the_left_stick_does_not_move_against_the_d_pad_on_its_axis() {
    let mut rig = kind_rig(GuidedMapping::new(ControllerKind::Gamepad));
    rig.axis(1, -32_768, 0);
    rig.axis(0, 32_767, 0);
    for index in [0, 1] {
        rig.button(index);
    }
    for _ in 0..8 {
        rig.hold(9, 2_000);
    }
    assert_eq!(rig.prompt().control, Control::LeftX);
    for _ in 0..2 {
        rig.axis(0, -32_768, 0);
        let prompt = rig.prompt();
        assert_eq!(
            (prompt.control, prompt.note),
            (Control::LeftX, Some(GuidedNote::Taken(Control::Left)))
        );
    }
    rig.axis(0, 32_767, 0);
    assert_eq!(rig.guided.map().get(Control::LeftX), Some(b("a0")));
}

#[test]
fn a_run_for_the_missing_controls_keeps_the_letter_on_the_other_side_of_the_hat() {
    let mut map = PlayerMap::new();
    for (control, text) in [
        (Control::Left, "h0left"),
        (Control::Right, "h0right"),
        (Control::A, "b2"),
        (Control::B, "b3"),
        (Control::X, "h0down"),
    ] {
        map.set(control, Some(b(text))).unwrap();
    }
    let mut rig = kind_rig(GuidedMapping::missing(ControllerKind::Stick8, map));
    assert_eq!((rig.prompt().control, rig.prompt().steps), (Control::Up, 2));
    rig.hat(HatState::UP);
    assert_eq!(rig.prompt().control, Control::Down);
    let map = done(rig.button(0));
    assert_eq!(map.menu_gaps().count(), 0);
    assert_eq!(map.get(Control::X), Some(b("h0down")));
}

#[test]
fn a_run_for_the_missing_controls_asks_again_for_a_direction_against_the_stick() {
    let mut map = PlayerMap::new();
    for (control, text) in [
        (Control::Up, "a1-"),
        (Control::Down, "a1+"),
        (Control::Left, "a0-"),
        (Control::Right, "a0+"),
        (Control::A, "b2"),
        (Control::B, "b3"),
        (Control::LeftY, "-a1"),
    ] {
        map.set(control, Some(b(text))).unwrap();
    }
    let mut rig = kind_rig(GuidedMapping::missing(ControllerKind::Gamepad, map));
    assert_eq!((rig.prompt().control, rig.prompt().steps), (Control::Up, 2));
    rig.axis(1, -32_768, 0);
    assert_eq!(rig.prompt().note, Some(GuidedNote::Taken(Control::LeftY)));
    let map = done(rig.hat(HatState::UP));
    assert_eq!(map.menu_gaps().count(), 0);
    assert_eq!(map.get(Control::LeftY), Some(b("-a1")));
}

#[test]
fn a_change_of_one_control_takes_any_input_and_a_hold_clears_it() {
    let mut map = PlayerMap::new();
    map.set(Control::A, Some(b("b2"))).unwrap();
    map.set(Control::Up, Some(b("h0up"))).unwrap();
    let mut rig = kind_rig(GuidedMapping::single(Control::X, map));
    let prompt = rig.prompt();
    assert_eq!(
        (prompt.control, prompt.steps, prompt.end),
        (Control::X, 1, None)
    );
    let changed = done(rig.button(2));
    assert_eq!(changed.get(Control::X), Some(b("b2")));
    assert_eq!(changed.get(Control::A), None, "X had no input to give");
    let mut rig = kind_rig(GuidedMapping::single(Control::A, map));
    let changed = done(rig.hat(HatState::UP));
    assert_eq!(changed.get(Control::A), Some(b("h0up")));
    assert_eq!(changed.get(Control::Up), Some(b("b2")), "a swap");

    let mut rig = kind_rig(GuidedMapping::single(Control::Up, map));
    let changed = done(rig.button(5));
    assert_eq!(changed.get(Control::Up), Some(b("b5")));
    assert_eq!(changed.get(Control::Down), None, "one control changes");

    let mut rig = kind_rig(GuidedMapping::single(Control::A, map));
    let changed = done(rig.hold(7, 2_000));
    assert_eq!(changed.get(Control::A), None);
    assert_eq!(changed.get(Control::Up), Some(b("h0up")));
}

#[test]
fn an_axis_control_takes_a_stick_or_two_digital_inputs() {
    let single = |control| kind_rig(GuidedMapping::single(control, PlayerMap::new()));
    let mut rig = single(Control::LeftX);
    assert_eq!(rig.prompt().end, Some(AxisEnd::Minus));
    let map = done(rig.axis(2, -32_768, 0));
    assert_eq!(map.get(Control::LeftX), Some(b("a2")));
    let mut rig = single(Control::LeftX);
    let map = done(rig.axis(2, 32_767, 0));
    assert_eq!(
        map.get(Control::LeftX),
        Some(b("-a2")),
        "a stick that reads the other way"
    );

    let mut rig = single(Control::LeftX);
    rig.button(4);
    assert_eq!(rig.prompt().end, Some(AxisEnd::Plus));
    rig.button(4);
    assert_eq!(rig.prompt().note, Some(GuidedNote::SameInput));
    let map = done(rig.button(5));
    assert_eq!(map.get(Control::LeftX), Some(b("b4,b5")));

    let mut rig = single(Control::RightY);
    rig.hat(HatState::UP);
    let map = done(rig.axis(4, 32_767, -32_768));
    assert_eq!(
        map.get(Control::RightY),
        Some(b("h0up,a4+full")),
        "a trigger is digital"
    );
}
