//! Scripted gamepads: pads that a test plugs, presses and unplugs, read
//! through the same mapper, port rules, maps and notices as the SDL3
//! source.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use neptron_backend::InputSource;
use neptron_types::InputEvent;

use crate::facts::PadFacts;
use crate::generic_layout::JoystickCounts;
use crate::mapper::Mapper;
use crate::notice::{InputNotice, NoticeQueue};
use crate::pad_map::{PAD_BUTTON_MAP, STANDARD_AXES};
use crate::pad_maps::{PadLayout, PadMap, PadMaps, PlayerMaps};
use crate::player_map::{Binding, PlayerMap};
use crate::port_table::PadId;
use crate::raw::{HatState, PadAxis, PadButton, RawInput};
use crate::raw_state::{MAX_RAW_AXES, RawReads, RawState};
use crate::roster::{Capture, PadInfo, PadKey, PadRoster, PortRule, Roster, Watch, Watched};
use crate::scan::{Found, connect_found};
use crate::silent::PadActivity;

/// The joystick of a scripted gamepad: the buttons of `PAD_BUTTON_MAP`.
const GAMEPAD_COUNTS: JoystickCounts = JoystickCounts {
    buttons: PAD_BUTTON_MAP.len() as u32,
    hats: 0,
    axes: 0,
};

/// The raw buttons that a scripted joystick holds.
const JOY_BUTTONS: usize = 16;

/// The axes of the standard layout, in the order that a scripted gamepad
/// keeps them.
const PAD_AXES: [PadAxis; 6] = STANDARD_AXES;

/// Gamepads with no hardware, for tests of the frontend.
///
/// A plug or an unplug takes effect at the next `poll`, as a hotplug of
/// the SDL3 source does: first the unplugs, then the plugs of the poll as
/// one scan ([`Mapper::connect_scan`]), so the first `poll` settles the
/// ports. Each `poll` feeds the mapper the whole state of each pad, so
/// the events are those of a real pad with the same buttons down.
///
/// A pad is a gamepad with the standard layout ([`ScriptedPads::plug`])
/// or a plain joystick with no mapping
/// ([`ScriptedPads::plug_joystick`]), which gets the generic layout, or no
/// port when it is not a gamepad. The source gives the notices of the
/// SDL3 source for both. A map of the player
/// ([`PadRoster::set_player_maps`]) comes first, and reads the raw
/// indices of the pad: a scripted gamepad has the buttons of
/// [`PAD_BUTTON_MAP`] as raw buttons 0 to 13, in that order.
///
/// Clones share the pads, so a test keeps one clone and gives the other
/// to the code under test.
#[derive(Debug, Clone)]
pub struct ScriptedPads {
    state: Arc<Mutex<State>>,
}

/// One pad of a [`ScriptedPads`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScriptedPad(usize);

impl ScriptedPads {
    /// No pad, with the port rule of the run and the roster of the run
    /// before.
    pub fn new(rule: PortRule, earlier: &Roster) -> Self {
        Self {
            state: Arc::new(Mutex::new(State {
                mapper: Mapper::with_rule(rule, earlier),
                pads: Vec::new(),
                notices: NoticeQueue::default(),
                maps: PlayerMaps::new(),
                remap: false,
                capture: None,
                capturing: None,
                captured: Capture::Waiting,
                watch: None,
                watching: None,
                watched: Watch::Waiting,
            })),
        }
    }

    /// Adds a gamepad with the standard layout, plugged in at the next
    /// `poll`.
    pub fn plug(&self, info: PadInfo) -> ScriptedPad {
        self.add(info, PadLayout::Gamepad(GAMEPAD_COUNTS))
    }

    /// Adds a gamepad with the standard layout whose mapping has no L2 and
    /// no R2, as an SNES-style pad, plugged in at the next `poll`. Its
    /// triggers read nothing.
    pub fn plug_without_triggers(&self, info: PadInfo) -> ScriptedPad {
        let pad = self.add(info, PadLayout::Gamepad(GAMEPAD_COUNTS));
        if let Some(fake) = self.lock().pads.get_mut(pad.0) {
            fake.no_triggers = true;
        }
        pad
    }

    /// Adds a plain joystick with `counts` and no gamepad mapping, plugged
    /// in at the next `poll`.
    pub fn plug_joystick(&self, info: PadInfo, counts: JoystickCounts) -> ScriptedPad {
        self.add(info, PadLayout::Joystick(counts))
    }

    /// Plugs `pad` in again: the next `poll` sees it go away, when it was
    /// there, and come back as a new connection.
    pub fn replug(&self, pad: ScriptedPad) {
        if let Some(fake) = self.lock().pads.get_mut(pad.0) {
            fake.plugged = true;
            fake.cycle = true;
        }
    }

    /// Unplugs `pad` at the next `poll`. Its controls go neutral.
    pub fn unplug(&self, pad: ScriptedPad) {
        if let Some(fake) = self.lock().pads.get_mut(pad.0) {
            fake.plugged = false;
            fake.joy = Joy::default();
        }
    }

    /// Sets a button of the standard layout of `pad`. The next `poll`
    /// reads it.
    pub fn set(&self, pad: ScriptedPad, button: PadButton, pressed: bool) {
        if let Some(fake) = self.lock().pads.get_mut(pad.0) {
            let at = PAD_BUTTON_MAP.iter().position(|(b, _)| *b == button);
            if let Some(slot) = at.and_then(|i| fake.joy.buttons.get_mut(i)) {
                *slot = pressed;
            }
        }
    }

    /// Sets an axis of the standard layout of `pad`: a stick from -32768
    /// to 32767, a trigger from 0 to 32767. The next `poll` reads it.
    pub fn set_axis(&self, pad: ScriptedPad, axis: PadAxis, value: i16) {
        if let Some(fake) = self.lock().pads.get_mut(pad.0)
            && let Some(slot) = PAD_AXES
                .iter()
                .position(|a| *a == axis)
                .and_then(|i| fake.joy.pad_axes.get_mut(i))
        {
            *slot = value;
        }
    }

    /// Sets raw button `index` of the joystick `pad`.
    pub fn set_joy_button(&self, pad: ScriptedPad, index: u8, pressed: bool) {
        if let Some(fake) = self.lock().pads.get_mut(pad.0)
            && let Some(slot) = fake.joy.buttons.get_mut(usize::from(index))
        {
            *slot = pressed;
        }
    }

    /// Sets hat 0 of the joystick `pad`.
    pub fn set_joy_hat(&self, pad: ScriptedPad, hat: HatState) {
        if let Some(fake) = self.lock().pads.get_mut(pad.0) {
            fake.joy.hat = hat;
        }
    }

    /// Sets raw axis `index` of the joystick `pad`.
    pub fn set_joy_axis(&self, pad: ScriptedPad, index: u8, value: i16) {
        if let Some(fake) = self.lock().pads.get_mut(pad.0)
            && let Some(slot) = fake.joy.axes.get_mut(usize::from(index))
        {
            *slot = value;
        }
    }

    /// Sets the facts that the source gives for `pad`. A new pad has its
    /// layout, and a gamepad its buttons as raw inputs.
    pub fn set_facts(&self, pad: ScriptedPad, facts: PadFacts) {
        if let Some(fake) = self.lock().pads.get_mut(pad.0) {
            fake.facts = facts;
        }
    }

    /// The device id of `pad` now, or `None` when it has no port.
    pub fn device(&self, pad: ScriptedPad) -> Option<u32> {
        let state = self.lock();
        match state.pads.get(pad.0)?.link {
            Link::Open(id, _) => state.mapper.device_of(id),
            Link::Waiting | Link::Refused => None,
        }
    }

    fn add(&self, info: PadInfo, layout: PadLayout) -> ScriptedPad {
        let mut state = self.lock();
        state.pads.push(Fake {
            info,
            layout,
            plugged: true,
            link: Link::Waiting,
            cycle: false,
            joy: Joy::default(),
            no_triggers: false,
            facts: facts_of(layout),
        });
        ScriptedPad(state.pads.len() - 1)
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // A poisoned lock means a test thread panicked; the pads are still
        // usable.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl InputSource for ScriptedPads {
    fn poll(&mut self, out: &mut Vec<InputEvent>) {
        let mut state = self.lock();
        state.unplug(out);
        state.scan(out);
        if std::mem::take(&mut state.remap) {
            state.remap(out);
        }
        if let Some(want) = state.capture.take() {
            state.start_capture(want, out);
        }
        if let Some(want) = state.watch.take() {
            state.start_watch(want);
        }
        state.feed(out);
    }
}

impl PadRoster for ScriptedPads {
    fn roster(&self) -> Roster {
        self.lock().mapper.roster()
    }

    fn roster_changes(&self) -> u64 {
        self.lock().mapper.roster_changes()
    }

    fn take_notices(&self, out: &mut Vec<InputNotice>) {
        self.lock().notices.drain_into(out);
    }

    fn activity(&self) -> PadActivity {
        self.lock().mapper.activity()
    }

    fn set_player_maps(&mut self, maps: &PlayerMaps) {
        let mut state = self.lock();
        state.maps = maps.clone();
        state.remap = true;
    }

    fn capture(&mut self, pad: Option<PadKey>) {
        self.lock().capture = Some(pad);
    }

    fn captured(&self) -> Capture {
        self.lock().captured
    }

    fn watch(&mut self, pad: Option<PadKey>) {
        self.lock().watch = Some(pad);
    }

    fn watched(&self) -> Watch {
        self.lock().watched
    }

    fn pad_map(&self, pad: PadKey) -> Option<PadMap> {
        self.lock().mapper.map_by_key(pad)
    }

    fn pad_facts(&self, pad: PadKey) -> Option<PadFacts> {
        let state = self.lock();
        let open = |fake: &&Fake| matches!(fake.link, Link::Open(..)) && fake.info.key() == pad;
        state.pads.iter().find(open).map(|fake| fake.facts)
    }

    fn set_shoulder_triggers(&mut self, on: bool) {
        self.lock().mapper.set_shoulder_triggers(on);
    }
}

#[derive(Debug)]
struct State {
    mapper: Mapper,
    pads: Vec<Fake>,
    notices: NoticeQueue,
    maps: PlayerMaps,
    /// Set by new maps: the next poll gives each open pad its map again.
    remap: bool,
    /// A capture asked for since the last poll: a pad, or the end.
    capture: Option<Option<PadKey>>,
    /// The pad of the capture, by its index in `pads`.
    capturing: Option<usize>,
    captured: Capture,
    /// A watch asked for since the last poll: a pad, or the end.
    watch: Option<Option<PadKey>>,
    /// The pad of the watch, by its index in `pads`.
    watching: Option<usize>,
    watched: Watch,
}

#[derive(Debug)]
struct Fake {
    info: PadInfo,
    layout: PadLayout,
    plugged: bool,
    link: Link,
    /// Set by a replug: the next poll disconnects the pad first.
    cycle: bool,
    joy: Joy,
    /// A gamepad whose standard layout has no L2 and no R2.
    no_triggers: bool,
    facts: PadFacts,
}

/// The raw state of a scripted pad. A gamepad keeps the buttons of
/// `PAD_BUTTON_MAP` here, in that order.
#[derive(Debug, Clone, Copy, Default)]
struct Joy {
    buttons: [bool; JOY_BUTTONS],
    hat: HatState,
    axes: [i16; MAX_RAW_AXES as usize],
    /// The axes of the standard layout of a gamepad, in the order of
    /// `PAD_AXES`.
    pad_axes: [i16; PAD_AXES.len()],
}

impl State {
    fn unplug(&mut self, out: &mut Vec<InputEvent>) {
        let Self {
            mapper,
            pads,
            notices,
            capturing,
            captured,
            watching,
            watched,
            ..
        } = self;
        for (i, fake) in pads.iter_mut().enumerate() {
            if fake.plugged && !fake.cycle {
                continue;
            }
            if let Link::Open(id, _) = fake.link {
                let device = mapper.device_of(id);
                if let (Some(device), Ok(())) = (device, mapper.disconnect_gamepad(id, out)) {
                    notices.push(InputNotice::Disconnected { device });
                }
            }
            if *capturing == Some(i) {
                *capturing = None;
                *captured = Capture::Gone;
            }
            if *watching == Some(i) {
                *watching = None;
                *watched = Watch::Gone;
            }
            fake.link = Link::Waiting;
            fake.cycle = false;
        }
    }

    fn scan(&mut self, out: &mut Vec<InputEvent>) {
        let Self {
            mapper,
            pads,
            notices,
            maps,
            ..
        } = self;
        let found = (0..pads.len())
            .filter(|i| pads[*i].plugged && pads[*i].link == Link::Waiting)
            .map(|i| Found {
                handle: i,
                info: pads[i].info.clone(),
                layout: pads[i].layout,
                what: format!("scripted pad {i}"),
            })
            .collect();
        let scan = connect_found(mapper, &*maps, found, out, notices);
        for opened in scan.opened {
            if let Some(fake) = pads.get_mut(opened.handle) {
                fake.link = Link::Open(opened.id, opened.map);
                if fake.no_triggers {
                    mapper.mark_no_triggers(opened.id);
                }
            }
        }
        for refused in scan.refused {
            if let Some(fake) = pads.get_mut(refused) {
                fake.link = Link::Refused;
            }
        }
    }

    /// Gives each open pad the map of the maps now. A pad that only the
    /// map of the player could read is dropped, as a pad that is not a
    /// gamepad.
    fn remap(&mut self, out: &mut Vec<InputEvent>) {
        let Self {
            mapper,
            pads,
            notices,
            maps,
            ..
        } = self;
        for fake in pads.iter_mut() {
            let Link::Open(id, old) = fake.link else {
                continue;
            };
            match maps.map(fake.info.identity, fake.layout) {
                Ok(map) if map == old => {}
                Ok(map) => {
                    let dropped = maps.dropped(fake.info.identity, fake.layout);
                    if dropped > 0 {
                        notices.push(InputNotice::LayoutTrimmed {
                            pad: fake.info.clone(),
                            dropped,
                        });
                    }
                    // The pad is open, so the mapper has it.
                    let _ = mapper.set_map(id, map, out);
                    fake.link = Link::Open(id, map);
                }
                Err(reason) => {
                    // The pad is open, so the mapper has it.
                    let _ = mapper.disconnect_gamepad(id, out);
                    notices.push(InputNotice::NotAGamepad {
                        pad: fake.info.clone(),
                        reason,
                    });
                    fake.link = Link::Refused;
                }
            }
        }
    }

    fn start_capture(&mut self, want: Option<PadKey>, out: &mut Vec<InputEvent>) {
        self.capturing = None;
        self.captured = Capture::Waiting;
        let Some(key) = want else {
            return;
        };
        let found = self
            .pads
            .iter()
            .enumerate()
            .find_map(|(i, fake)| match fake.link {
                Link::Open(id, _) if fake.info.key() == key => Some((i, id)),
                _ => None,
            });
        match found {
            Some((i, id)) => {
                // The pad is open, so the mapper has it.
                let _ = self.mapper.release(id, out);
                self.mapper.mark_heard(id);
                self.capturing = Some(i);
            }
            None => self.captured = Capture::Gone,
        }
    }

    fn start_watch(&mut self, want: Option<PadKey>) {
        self.watching = None;
        self.watched = Watch::Waiting;
        let Some(key) = want else {
            return;
        };
        let found = self
            .pads
            .iter()
            .position(|fake| matches!(fake.link, Link::Open(..)) && fake.info.key() == key);
        match found {
            Some(i) => self.watching = Some(i),
            None => self.watched = Watch::Gone,
        }
    }

    fn feed(&mut self, out: &mut Vec<InputEvent>) {
        for (i, fake) in self.pads.iter().enumerate() {
            let Link::Open(id, map) = fake.link else {
                continue;
            };
            if self.watching == Some(i) {
                self.watched = Watch::Pad(fake.watched(map));
            }
            if self.capturing == Some(i) {
                self.captured = Capture::Pad(fake.raw_state());
                continue;
            }
            let mapper = &mut self.mapper;
            fake.feed(&map, &mut |input| {
                // The pad is open, so the mapper has it.
                let _ = mapper.apply_gamepad(id, input, out);
            });
        }
    }
}

impl Fake {
    /// Gives `apply` the whole state of the pad as raw input, read as its
    /// backend reads it: the standard layout, or the indices of a map that
    /// reads raw indices.
    fn feed(&self, map: &PadMap, apply: &mut dyn FnMut(RawInput)) {
        match map.raw_reads() {
            Some(reads) => self.feed_raw(reads, apply),
            None => {
                for ((button, _), pressed) in PAD_BUTTON_MAP.iter().zip(self.joy.buttons) {
                    apply(RawInput::Button {
                        button: *button,
                        pressed,
                    });
                }
                for (axis, value) in PAD_AXES.iter().zip(self.joy.pad_axes) {
                    let trigger = matches!(axis, PadAxis::LeftTrigger | PadAxis::RightTrigger);
                    let value = if trigger && self.no_triggers {
                        0
                    } else {
                        value
                    };
                    apply(RawInput::Axis { axis: *axis, value });
                }
            }
        }
    }

    fn feed_raw(&self, reads: RawReads, apply: &mut dyn FnMut(RawInput)) {
        for index in 0..reads.buttons {
            let pressed = self.joy.buttons.get(usize::from(index));
            apply(RawInput::JoyButton {
                index,
                pressed: pressed.copied().unwrap_or_default(),
            });
        }
        for index in 0..reads.hats {
            let hat = if index == 0 {
                self.joy.hat
            } else {
                HatState::default()
            };
            apply(RawInput::JoyHat { index, hat });
        }
        for index in 0..reads.axes {
            let value = self.joy.axes.get(usize::from(index));
            apply(RawInput::JoyAxis {
                index,
                value: value.copied().unwrap_or_default(),
            });
        }
    }

    /// The raw indices that the pad has: the buttons of `PAD_BUTTON_MAP`
    /// for a gamepad, its counts for a joystick, cut to what a scripted
    /// pad holds.
    fn counts(&self) -> RawReads {
        match self.layout {
            PadLayout::Gamepad(counts) => RawReads::clamped(counts.buttons, 0, 0),
            PadLayout::Joystick(counts) => {
                let joy = RawReads::clamped(counts.buttons, counts.hats, counts.axes);
                RawReads {
                    buttons: joy
                        .buttons
                        .min(u8::try_from(JOY_BUTTONS).unwrap_or(u8::MAX)),
                    hats: joy.hats.min(1),
                    axes: joy.axes,
                }
            }
        }
    }

    /// The pad as a watch reads it: by raw index for a map that reads raw
    /// indices, else the standard layout.
    fn watched(&self, map: PadMap) -> Watched {
        let state = match map.raw_reads() {
            Some(_) => self.raw_state(),
            None => {
                let buttons = u8::try_from(PAD_BUTTON_MAP.len()).unwrap_or(u8::MAX);
                let axes = u8::try_from(PAD_AXES.len()).unwrap_or(u8::MAX);
                let mut state = RawState::new(RawReads {
                    buttons,
                    hats: 0,
                    axes,
                });
                for (index, pressed) in (0..buttons).zip(self.joy.buttons) {
                    state.apply(RawInput::JoyButton { index, pressed });
                }
                for ((index, axis), value) in (0..axes).zip(PAD_AXES).zip(self.joy.pad_axes) {
                    let trigger = matches!(axis, PadAxis::LeftTrigger | PadAxis::RightTrigger);
                    let value = if trigger && self.no_triggers {
                        0
                    } else {
                        value
                    };
                    state.apply(RawInput::JoyAxis { index, value });
                }
                state
            }
        };
        Watched {
            layout: self.layout,
            map,
            state,
        }
    }

    fn raw_state(&self) -> RawState {
        let mut state = RawState::new(self.counts());
        self.feed_raw(self.counts(), &mut |input| state.apply(input));
        state
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Link {
    /// Not connected: unplugged, or plugged and not yet polled.
    Waiting,
    Open(PadId, PadMap),
    /// No port was free, or it is not a gamepad. Only an unplug and a plug
    /// try again, as with the SDL3 source.
    Refused,
}

/// The facts of a new pad: its layout, and the raw inputs of a gamepad.
fn facts_of(layout: PadLayout) -> PadFacts {
    let mut buttons = PlayerMap::new();
    for ((_, control), index) in PAD_BUTTON_MAP.iter().zip(0..) {
        // A button of the table always fits its control.
        let _ = buttons.set(*control, Some(Binding::Button(index)));
    }
    PadFacts {
        layout: Some(layout),
        raw_map: matches!(layout, PadLayout::Gamepad(_)).then_some(buttons),
        ..PadFacts::default()
    }
}
