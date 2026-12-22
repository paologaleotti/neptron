//! The map of the player: the mapper reads raw indices with it, a new map
//! takes effect at once, and a source captures a pad for the guided
//! mapping or watches it for the test screen.

use neptron_backend::InputSource;
use neptron_input::{
    Binding, Capture, DeviceIdentity, GAMEPAD_DEVICE_BASE, HatDirection, HatState, InputNotice,
    JoystickCounts, MapKind, Mapper, PadButton, PadFacts, PadInfo, PadMap, PadRoster, PlayerMap,
    PlayerMaps, PortRule, RawInput, Roster, ScriptedPads, UsbId, Watch,
};
use neptron_types::{Control, InputEvent};

fn pad(model: u8, n: u8) -> PadInfo {
    PadInfo {
        identity: DeviceIdentity::from_parts(&[b"model", &[model]]),
        path: DeviceIdentity::from_parts(&[b"path", &[n]]),
        name: format!("Pad {model}.{n}"),
    }
}

fn counts(buttons: u32, hats: u32, axes: u32) -> JoystickCounts {
    JoystickCounts {
        buttons,
        hats,
        axes,
    }
}

fn controls(events: &[InputEvent]) -> Vec<(u32, Control, i16)> {
    events
        .iter()
        .map(|e| (e.device, e.control, e.value))
        .collect()
}

fn poll(pads: &mut ScriptedPads) -> Vec<(u32, Control, i16)> {
    let mut out = Vec::new();
    pads.poll(&mut out);
    controls(&out)
}

fn map(pairs: &[(Control, Binding)]) -> PlayerMap {
    let mut map = PlayerMap::new();
    for (control, binding) in pairs {
        map.set(*control, Some(*binding)).unwrap();
    }
    map
}

/// The D-pad of a scripted gamepad (raw buttons 10 to 13), so a map
/// can drive the menus. A map with a menu gap is not used.
const PAD_DPAD: [(Control, Binding); 4] = [
    (Control::Up, Binding::Button(10)),
    (Control::Down, Binding::Button(11)),
    (Control::Left, Binding::Button(12)),
    (Control::Right, Binding::Button(13)),
];

/// The four directions of hat 0 of a joystick.
fn hat_dpad() -> [(Control, Binding); 4] {
    [
        (Control::Up, HatDirection::Up),
        (Control::Down, HatDirection::Down),
        (Control::Left, HatDirection::Left),
        (Control::Right, HatDirection::Right),
    ]
    .map(|(control, direction)| {
        (
            control,
            Binding::Hat {
                index: 0,
                direction,
            },
        )
    })
}

fn maps_of(identity: DeviceIdentity, map: PlayerMap) -> PlayerMaps {
    let mut maps = PlayerMaps::new();
    maps.insert(identity, map);
    maps
}

const PAD0: u32 = GAMEPAD_DEVICE_BASE;

#[test]
fn the_mapper_reads_each_kind_of_binding_of_a_player_map() {
    let player = map(&[
        (Control::A, Binding::Button(3)),
        (Control::B, Binding::Button(2)),
        (
            Control::Up,
            Binding::Hat {
                index: 1,
                direction: HatDirection::Up,
            },
        ),
        (
            Control::Left,
            Binding::HalfAxis {
                index: 0,
                positive: false,
                full: false,
            },
        ),
        (
            Control::L2,
            Binding::HalfAxis {
                index: 5,
                positive: true,
                full: true,
            },
        ),
        (
            Control::LeftX,
            Binding::Stick {
                index: 0,
                inverted: true,
            },
        ),
    ]);
    let mut mapper = Mapper::new();
    let id = mapper
        .connect_gamepad_with(pad(1, 1), PadMap::Player(player))
        .unwrap();
    assert_eq!(mapper.roster().get(0).map(|e| e.map), Some(MapKind::Player));
    let mut out = Vec::new();
    let inputs = [
        RawInput::JoyButton {
            index: 3,
            pressed: true,
        },
        RawInput::JoyButton {
            index: 2,
            pressed: true,
        },
        RawInput::JoyHat {
            index: 0,
            hat: HatState(HatState::UP),
        },
        RawInput::JoyHat {
            index: 1,
            hat: HatState(HatState::UP | HatState::RIGHT),
        },
        RawInput::JoyAxis {
            index: 0,
            value: -32_768,
        },
        RawInput::JoyAxis {
            index: 5,
            value: -32_768,
        },
        RawInput::JoyAxis {
            index: 5,
            value: 100,
        },
    ];
    for input in inputs {
        mapper.apply_gamepad(id, input, &mut out).unwrap();
    }
    assert_eq!(
        controls(&out),
        [
            (PAD0, Control::A, 1),
            (PAD0, Control::B, 1),
            (PAD0, Control::Up, 1),
            (PAD0, Control::Left, 1),
            (PAD0, Control::LeftX, 32_767),
            (PAD0, Control::L2, 1),
            (PAD0, Control::L2Analog, 16_434),
        ],
        "one raw input drives two controls, and a trigger counts past the middle"
    );
}

#[test]
fn a_known_pad_gets_the_map_of_the_player_at_once_and_back_on_reset() {
    let mut pads = ScriptedPads::new(PortRule::Menus, &Roster::new());
    let test = pads.clone();
    let one = test.plug(pad(1, 1));
    test.set(one, PadButton::South, true);
    assert_eq!(poll(&mut pads), [(PAD0, Control::B, 1)]);
    let changes = pads.roster_changes();

    // Raw button 0 of a scripted gamepad is South.
    let mut swap = map(&[
        (Control::A, Binding::Button(0)),
        (Control::B, Binding::Button(1)),
    ]);
    for (control, binding) in PAD_DPAD {
        swap.set(control, Some(binding)).unwrap();
    }
    pads.set_player_maps(&maps_of(pad(1, 1).identity, swap));
    assert_eq!(
        poll(&mut pads),
        [(PAD0, Control::B, 0), (PAD0, Control::A, 1)],
        "the held control goes up, and the next read uses the new map"
    );
    assert_ne!(pads.roster_changes(), changes);
    assert_eq!(pads.roster().get(0).map(|e| e.map), Some(MapKind::Player));

    assert_eq!(pads.pad_map(pad(1, 1).key()), Some(PadMap::Player(swap)));
    pads.set_player_maps(&PlayerMaps::new());
    assert_eq!(
        poll(&mut pads),
        [(PAD0, Control::A, 0), (PAD0, Control::B, 1)]
    );
    assert_eq!(pads.pad_map(pad(1, 1).key()), Some(PadMap::Known));
    assert_eq!(pads.pad_map(pad(1, 2).key()), None, "no such pad");
    assert_eq!(pads.roster().get(0).map(|e| e.map), Some(MapKind::Known));
    assert!(poll(&mut pads).is_empty(), "the same maps change nothing");
}

#[test]
fn a_generic_pad_with_a_map_of_the_player_gives_no_generic_notice() {
    let mut pads = ScriptedPads::new(PortRule::Menus, &Roster::new());
    let test = pads.clone();
    let stick = test.plug_joystick(pad(2, 1), counts(4, 1, 2));
    let mut mine = map(&[
        (Control::A, Binding::Button(0)),
        (Control::B, Binding::Button(1)),
    ]);
    for (control, binding) in hat_dpad() {
        mine.set(control, Some(binding)).unwrap();
    }
    pads.set_player_maps(&maps_of(pad(2, 1).identity, mine));
    assert!(poll(&mut pads).is_empty());
    let mut notices = Vec::new();
    pads.take_notices(&mut notices);
    assert!(
        !notices
            .iter()
            .any(|n| matches!(n, InputNotice::GenericLayout { .. })),
        "{notices:?}"
    );
    test.set_joy_button(stick, 0, true);
    test.set_joy_hat(stick, HatState(HatState::DOWN));
    assert_eq!(
        poll(&mut pads),
        [(PAD0, Control::A, 1), (PAD0, Control::Down, 1)]
    );
}

#[test]
fn two_pads_of_one_model_share_the_map() {
    let mut pads = ScriptedPads::new(PortRule::Menus, &Roster::new());
    let test = pads.clone();
    let first = test.plug(pad(3, 1));
    let second = test.plug(pad(3, 2));
    let other = test.plug(pad(4, 1));
    poll(&mut pads);
    let mut shared = map(&[
        (Control::X, Binding::Button(1)),
        (Control::A, Binding::Button(2)),
        (Control::B, Binding::Button(0)),
    ]);
    for (control, binding) in PAD_DPAD {
        shared.set(control, Some(binding)).unwrap();
    }
    pads.set_player_maps(&maps_of(pad(3, 1).identity, shared));
    poll(&mut pads);
    let kinds: Vec<_> = pads.roster().ports()[..3]
        .iter()
        .map(|e| e.as_ref().map(|e| e.map))
        .collect();
    assert_eq!(
        kinds,
        [
            Some(MapKind::Player),
            Some(MapKind::Player),
            Some(MapKind::Known)
        ]
    );
    for pad in [first, second, other] {
        test.set(pad, PadButton::East, true);
    }
    assert_eq!(
        poll(&mut pads),
        [
            (PAD0, Control::X, 1),
            (PAD0 + 1, Control::X, 1),
            (PAD0 + 2, Control::A, 1)
        ]
    );
}

#[test]
fn a_captured_pad_sends_no_event_and_gives_its_raw_state() {
    let mut pads = ScriptedPads::new(PortRule::Menus, &Roster::new());
    let test = pads.clone();
    let stick = test.plug_joystick(pad(5, 1), counts(12, 1, 6));
    let other = test.plug(pad(6, 1));
    assert_eq!(pads.captured(), Capture::Waiting);
    test.set_joy_button(stick, 1, true);
    assert_eq!(poll(&mut pads), [(PAD0, Control::B, 1)]);

    pads.capture(Some(pad(5, 1).key()));
    assert_eq!(pads.captured(), Capture::Waiting, "until the next poll");
    test.set(other, PadButton::South, true);
    assert_eq!(
        poll(&mut pads),
        [(PAD0, Control::B, 0), (PAD0 + 1, Control::B, 1)],
        "the captured pad goes up; another pad still plays"
    );
    test.set_joy_axis(stick, 5, -32_768);
    test.set_joy_hat(stick, HatState(HatState::LEFT));
    assert!(poll(&mut pads).is_empty());
    let Capture::Pad(state) = pads.captured() else {
        panic!("{:?}", pads.captured());
    };
    assert_eq!(state.counts().buttons, 12);
    assert_eq!(
        state.counts().axes,
        6,
        "every axis, not only the generic ones"
    );
    assert!(state.button(1));
    assert_eq!(state.hat(0), HatState(HatState::LEFT));
    assert_eq!(state.axis(5), -32_768);

    pads.capture(None);
    let events = poll(&mut pads);
    assert!(events.contains(&(PAD0, Control::B, 1)), "{events:?}");
    assert_eq!(pads.captured(), Capture::Waiting);

    pads.capture(Some(pad(5, 1).key()));
    poll(&mut pads);
    test.unplug(stick);
    poll(&mut pads);
    assert_eq!(pads.captured(), Capture::Gone, "the pad went away");
    pads.capture(Some(pad(9, 9).key()));
    poll(&mut pads);
    assert_eq!(pads.captured(), Capture::Gone, "no such pad");
}

#[test]
fn a_watched_joystick_keeps_its_events_and_gives_every_raw_index() {
    let mut pads = ScriptedPads::new(PortRule::Menus, &Roster::new());
    let test = pads.clone();
    let stick = test.plug_joystick(pad(5, 1), counts(13, 1, 6));
    assert_eq!(pads.watched(), Watch::Waiting);
    poll(&mut pads);

    pads.watch(Some(pad(5, 1).key()));
    assert_eq!(pads.watched(), Watch::Waiting, "until the next poll");
    test.set_joy_button(stick, 1, true);
    test.set_joy_button(stick, 12, true);
    test.set_joy_axis(stick, 5, -32_768);
    assert_eq!(
        poll(&mut pads),
        [(PAD0, Control::B, 1)],
        "the watched pad still plays"
    );
    let Watch::Pad(watched) = pads.watched() else {
        panic!("{:?}", pads.watched());
    };
    assert!(matches!(watched.map, PadMap::Generic(_)));
    assert_eq!(
        watched.layout,
        neptron_input::PadLayout::Joystick(counts(13, 1, 6))
    );
    assert_eq!(watched.state.counts().buttons, 13);
    assert_eq!(watched.state.counts().axes, 6, "every axis");
    assert!(watched.state.button(1));
    assert!(watched.state.button(12), "a button with no control");
    assert_eq!(watched.state.axis(5), -32_768);

    test.set_joy_button(stick, 1, false);
    assert_eq!(poll(&mut pads), [(PAD0, Control::B, 0)]);
    let Watch::Pad(watched) = pads.watched() else {
        panic!("no state");
    };
    assert!(!watched.state.button(1), "the state follows each poll");

    pads.watch(None);
    poll(&mut pads);
    assert_eq!(pads.watched(), Watch::Waiting);
}

#[test]
fn a_watched_gamepad_gives_its_standard_layout() {
    let mut pads = ScriptedPads::new(PortRule::Menus, &Roster::new());
    let test = pads.clone();
    let one = test.plug(pad(7, 1));
    poll(&mut pads);
    pads.watch(Some(pad(7, 1).key()));
    test.set(one, PadButton::East, true);
    test.set_axis(one, neptron_input::PadAxis::RightTrigger, 20_000);
    let events = poll(&mut pads);
    assert!(events.contains(&(PAD0, Control::A, 1)), "{events:?}");
    let Watch::Pad(watched) = pads.watched() else {
        panic!("{:?}", pads.watched());
    };
    assert_eq!(watched.map, PadMap::Known);
    assert_eq!(watched.state.counts().buttons, 14);
    assert_eq!(watched.state.counts().hats, 0);
    assert_eq!(watched.state.counts().axes, 6);
    assert!(
        watched.state.button(1),
        "East is button 1 of PAD_BUTTON_MAP"
    );
    assert!(!watched.state.button(0));
    assert_eq!(watched.state.axis(5), 20_000, "the right trigger is axis 5");

    pads.set_player_maps(&{
        let mut maps = PlayerMaps::new();
        let mut player = map(&PAD_DPAD);
        player.set(Control::A, Some(Binding::Button(0))).unwrap();
        player.set(Control::B, Some(Binding::Button(1))).unwrap();
        maps.insert(pad(7, 1).identity, player);
        maps
    });
    poll(&mut pads);
    let Watch::Pad(watched) = pads.watched() else {
        panic!("no state");
    };
    assert!(
        matches!(watched.map, PadMap::Player(_)),
        "the watch follows a new map"
    );
    assert!(watched.state.button(1));
    assert_eq!(watched.state.counts().axes, 0, "raw indices now");
}

#[test]
fn a_watch_of_a_pad_that_goes_away_gives_gone() {
    let mut pads = ScriptedPads::new(PortRule::Menus, &Roster::new());
    let test = pads.clone();
    let one = test.plug(pad(3, 1));
    poll(&mut pads);
    pads.watch(Some(pad(3, 1).key()));
    poll(&mut pads);
    assert!(matches!(pads.watched(), Watch::Pad(_)));
    test.unplug(one);
    poll(&mut pads);
    assert_eq!(pads.watched(), Watch::Gone, "the pad went away");
    test.replug(one);
    poll(&mut pads);
    assert_eq!(pads.watched(), Watch::Gone, "a replug needs a new watch");
    pads.watch(Some(pad(9, 9).key()));
    poll(&mut pads);
    assert_eq!(pads.watched(), Watch::Gone, "no such pad");
}

#[test]
fn a_watch_and_a_capture_of_one_pad_go_together() {
    let mut pads = ScriptedPads::new(PortRule::Menus, &Roster::new());
    let test = pads.clone();
    let stick = test.plug_joystick(pad(4, 1), counts(12, 1, 2));
    poll(&mut pads);
    pads.watch(Some(pad(4, 1).key()));
    pads.capture(Some(pad(4, 1).key()));
    test.set_joy_button(stick, 3, true);
    assert!(poll(&mut pads).is_empty(), "the capture stops the events");
    let Watch::Pad(watched) = pads.watched() else {
        panic!("no state");
    };
    assert!(watched.state.button(3));
}

#[test]
fn a_captured_pad_counts_as_heard_for_the_silent_pad_rule() {
    let mut pads = ScriptedPads::new(PortRule::Menus, &Roster::new());
    let test = pads.clone();
    test.plug(pad(9, 1));
    poll(&mut pads);
    let heard = |pads: &ScriptedPads| pads.activity().ports[0].map(|p| p.heard);
    assert_eq!(heard(&pads), Some(false));
    pads.capture(Some(pad(9, 1).key()));
    poll(&mut pads);
    assert_eq!(heard(&pads), Some(true), "a pad in a mapping is in a hand");
}

#[test]
fn a_captured_gamepad_gives_the_buttons_of_its_layout_as_raw_buttons() {
    let mut pads = ScriptedPads::new(PortRule::Menus, &Roster::new());
    let test = pads.clone();
    let one = test.plug(pad(7, 1));
    poll(&mut pads);
    pads.capture(Some(pad(7, 1).key()));
    test.set(one, PadButton::East, true);
    poll(&mut pads);
    let Capture::Pad(state) = pads.captured() else {
        panic!("no state");
    };
    assert_eq!(state.counts().buttons, 14);
    assert!(state.button(1), "East is raw button 1");
    assert!(!state.button(0));
}

#[test]
fn a_map_made_on_a_bigger_pad_drops_the_inputs_that_this_pad_lacks() {
    let mut pads = ScriptedPads::new(PortRule::Menus, &Roster::new());
    let test = pads.clone();
    let small = test.plug_joystick(pad(8, 1), counts(12, 1, 4));
    let mut made_elsewhere = map(&[
        (Control::A, Binding::Button(0)),
        (Control::B, Binding::Button(1)),
        (
            Control::L2,
            Binding::HalfAxis {
                index: 5,
                positive: true,
                full: true,
            },
        ),
        (Control::R2, Binding::Button(14)),
    ]);
    for (control, binding) in hat_dpad() {
        made_elsewhere.set(control, Some(binding)).unwrap();
    }
    pads.set_player_maps(&maps_of(pad(8, 1).identity, made_elsewhere));
    assert!(
        poll(&mut pads).is_empty(),
        "an axis the pad does not have is never down"
    );
    let Some(PadMap::Player(used)) = pads.pad_map(pad(8, 1).key()) else {
        panic!("a map of the player");
    };
    assert_eq!(used.get(Control::L2), None);
    assert_eq!(used.get(Control::R2), None);
    assert_eq!(used.get(Control::A), Some(Binding::Button(0)));
    let mut notices = Vec::new();
    pads.take_notices(&mut notices);
    let trimmed: Vec<_> = notices
        .iter()
        .filter(|n| matches!(n, InputNotice::LayoutTrimmed { dropped: 2, .. }))
        .collect();
    assert_eq!(trimmed.len(), 1, "one log line: {notices:?}");
    test.set_joy_button(small, 0, true);
    assert_eq!(poll(&mut pads), [(PAD0, Control::A, 1)]);
}

#[test]
fn a_map_with_no_b_is_not_used_and_the_pad_keeps_its_builtin_map() {
    let mut pads = ScriptedPads::new(PortRule::Menus, &Roster::new());
    let test = pads.clone();
    let one = test.plug(pad(10, 1));
    let mut no_b = map(&[(Control::A, Binding::Button(0))]);
    for (control, binding) in PAD_DPAD {
        no_b.set(control, Some(binding)).unwrap();
    }
    pads.set_player_maps(&maps_of(pad(10, 1).identity, no_b));
    poll(&mut pads);
    assert_eq!(pads.pad_map(pad(10, 1).key()), Some(PadMap::Known));
    assert_eq!(pads.roster().get(0).map(|e| e.map), Some(MapKind::Known));
    test.set(one, PadButton::South, true);
    assert_eq!(poll(&mut pads), [(PAD0, Control::B, 1)], "South is still B");
}

#[test]
fn a_map_of_the_player_with_no_trigger_lacks_triggers() {
    let mut mapper = Mapper::new();
    let none = mapper
        .connect_gamepad_with(pad(1, 1), PadMap::Player(map(&PAD_DPAD)))
        .unwrap();
    let mut with_r2 = map(&PAD_DPAD);
    with_r2.set(Control::R2, Some(Binding::Button(7))).unwrap();
    let one = mapper
        .connect_gamepad_with(pad(2, 2), PadMap::Player(with_r2))
        .unwrap();
    assert!(mapper.lacks_triggers(none));
    assert!(!mapper.lacks_triggers(one));
}

#[test]
fn two_digital_inputs_drive_an_axis_and_a_new_map_starts_from_the_centre() {
    let mut pads = ScriptedPads::new(PortRule::Menus, &Roster::new());
    let test = pads.clone();
    let one = test.plug_joystick(pad(3, 1), counts(12, 1, 0));
    let mut player = map(&hat_dpad());
    for (control, text) in [
        (Control::A, "b0"),
        (Control::B, "b1"),
        (Control::LeftX, "b4,b5"),
    ] {
        player.set(control, Binding::parse(text).ok()).unwrap();
    }
    pads.set_player_maps(&maps_of(pad(3, 1).identity, player));
    assert!(poll(&mut pads).is_empty());
    test.set_joy_button(one, 4, true);
    assert_eq!(poll(&mut pads), [(PAD0, Control::LeftX, -32_767)]);
    assert!(poll(&mut pads).is_empty(), "a hold is one event");
    test.set_joy_button(one, 5, true);
    assert_eq!(poll(&mut pads), [(PAD0, Control::LeftX, 0)]);
    test.set_joy_button(one, 4, false);
    assert_eq!(poll(&mut pads), [(PAD0, Control::LeftX, 32_767)]);

    // The capture releases the axis. After it the state is read again.
    pads.capture(Some(pad(3, 1).key()));
    assert_eq!(poll(&mut pads), [(PAD0, Control::LeftX, 0)]);
    test.set_joy_button(one, 5, false);
    test.set_joy_button(one, 4, true);
    pads.capture(None);
    assert_eq!(
        poll(&mut pads),
        [(PAD0, Control::LeftX, -32_767)],
        "no event of the input held before the capture"
    );
}

#[test]
fn a_source_gives_the_facts_of_a_connected_pad_only() {
    let mut pads = ScriptedPads::new(PortRule::Menus, &Roster::new());
    let test = pads.clone();
    let one = test.plug(pad(4, 1));
    assert_eq!(pads.pad_facts(pad(4, 1).key()), None, "not connected yet");
    poll(&mut pads);
    let new = pads.pad_facts(pad(4, 1).key()).expect("the facts");
    assert_eq!(
        (new.usb, new.labels),
        (None, [None; 4]),
        "absent, not guessed"
    );
    let raw = new.raw_map.expect("the buttons of a gamepad");
    assert_eq!(raw.get(Control::B), Some(Binding::Button(0)));
    let facts = PadFacts {
        usb: Some(UsbId {
            vendor: 0x0738,
            product: 0x8838,
        }),
        ..PadFacts::default()
    };
    test.set_facts(one, facts);
    assert_eq!(pads.pad_facts(pad(4, 1).key()), Some(facts));
    assert_eq!(pads.pad_facts(pad(4, 2).key()), None);
    test.unplug(one);
    poll(&mut pads);
    assert_eq!(pads.pad_facts(pad(4, 1).key()), None);
}
