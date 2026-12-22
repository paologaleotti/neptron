//! The model of the test screen of a controller: the letter of each raw
//! input of a watched pad, the last input, the inputs held since the test
//! started, a stick that drifts, and the rules that end the test.
//!
//! It is pure: the app gives it the watched pad and the time of each
//! frame, and draws what it reads of it.

use neptron_types::Control;

use crate::generic_layout::{GENERIC_AXES, GENERIC_BUTTON_ORDER, GenericLayout};
use crate::pad_map::{PAD_BUTTON_MAP, STICK_DEAD_ZONE};
use crate::pad_maps::PadMap;
use crate::player_map::{Binding, HatDirection, PlayerMap};
use crate::raw_state::{MAX_RAW_AXES, MAX_RAW_HATS, RawState};
use crate::roster::Watched;
use crate::stick_dpad::STICK_DPAD_PRESS;

/// How long A and B are held together to leave the test, in nanoseconds.
pub const TEST_LEAVE_HOLD_NS: u64 = 1_000_000_000;

/// How long the test waits with no input of its controller before it
/// leaves, in nanoseconds.
pub const TEST_IDLE_TIMEOUT_NS: u64 = 30_000_000_000;

/// The longest time of one test, in nanoseconds. Past it the test leaves,
/// also while the controller gives input: with a dead B and an input that
/// chatters, no other rule would end it.
pub const TEST_TOTAL_TIMEOUT_NS: u64 = 300_000_000_000;

/// How long an input that was held when the test opened stays held before
/// the test calls it stuck, in nanoseconds. The time lets the player
/// release the Accept that opened the test.
pub const TEST_STUCK_NS: u64 = 2_000_000_000;

/// How long an axis rests past the dead zone, with no input of its
/// controller, before the test calls it a drift, in nanoseconds.
pub const TEST_DRIFT_NS: u64 = 3_000_000_000;

/// The move of an axis, in axis units, from where it was last counted, that
/// counts as an input. A smaller move is noise or a drift, and so is a
/// move that stays within the stick dead zone of where the axis rests.
pub const TEST_AXIS_MOVE: i16 = 4_096;

/// The magnitude of an axis value, in axis units, past which an axis rests
/// at its end: a trigger at rest, not a drift.
pub const TEST_DRIFT_END: i16 = 30_000;

/// The index of the axis of each trigger in the standard layout of a
/// watched gamepad (`STANDARD_AXES`).
const STANDARD_TRIGGER_AXES: [(Control, u8); 2] = [(Control::L2, 4), (Control::R2, 5)];

/// The index of the axis of each stick control in the standard layout.
const STANDARD_STICK_AXES: [(Control, u8); 4] = [
    (Control::LeftX, 0),
    (Control::LeftY, 1),
    (Control::RightX, 2),
    (Control::RightY, 3),
];

/// One raw input of a watched pad.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TestInput {
    /// A button, by index.
    Button(u8),
    /// One direction of a hat.
    Hat {
        /// The hat index.
        index: u8,
        /// The direction.
        direction: HatDirection,
    },
    /// One side of an axis.
    Axis {
        /// The axis index.
        index: u8,
        /// The side of its rest value that the axis is on: true for the
        /// higher values.
        positive: bool,
    },
}

/// What a frame of the test does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestStep {
    /// The test goes on.
    Stay,
    /// The test ends by one of its rules.
    Leave(TestLeave),
}

/// Why the test ends by a rule of the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestLeave {
    /// A and B were held together for [`TEST_LEAVE_HOLD_NS`].
    Held,
    /// The controller gave no input for [`TEST_IDLE_TIMEOUT_NS`].
    Idle,
    /// The test ran for [`TEST_TOTAL_TIMEOUT_NS`].
    TooLong,
}

/// The test of one controller, from the frame it opens.
///
/// The letters come from the map that reads the pad now, so a map that
/// changes while the test shows changes them. A and B leave only when
/// both went down after the test opened: an input held since the start is
/// stuck, and never counts. Every value is fixed, so a frame allocates
/// nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PadTest {
    opened_ns: u64,
    bindings: PlayerMap,
    standard: bool,
    state: RawState,
    seen: bool,
    /// The buttons down when the test opened, until their first release.
    held_buttons: u32,
    /// The directions of each hat set when the test opened, until their
    /// first release.
    held_hats: [u8; MAX_RAW_HATS as usize],
    /// The value of each axis when the test opened.
    axis_open: [i16; MAX_RAW_AXES as usize],
    /// The value of each axis when it last counted as an input.
    axis_mark: [i16; MAX_RAW_AXES as usize],
    last: Option<TestInput>,
    last_input_ns: u64,
    hold_since_ns: Option<u64>,
}

impl PadTest {
    /// A test that opens at `now_ns`. The first watched state it gets is
    /// the state at the opening.
    pub fn new(now_ns: u64) -> Self {
        Self {
            opened_ns: now_ns,
            bindings: PlayerMap::new(),
            standard: false,
            state: RawState::default(),
            seen: false,
            held_buttons: 0,
            held_hats: [0; MAX_RAW_HATS as usize],
            axis_open: [0; MAX_RAW_AXES as usize],
            axis_mark: [0; MAX_RAW_AXES as usize],
            last: None,
            last_input_ns: now_ns,
            hold_since_ns: None,
        }
    }

    /// Takes the pad of one frame at `now_ns`, and says whether the test
    /// goes on.
    pub fn update(&mut self, pad: &Watched, now_ns: u64) -> TestStep {
        self.bindings = test_bindings(&pad.map);
        self.standard = pad.map.raw_reads().is_none();
        let now = pad.state;
        if self.seen {
            if self.follow(&now) {
                self.last_input_ns = now_ns;
            }
        } else {
            self.seen = true;
            self.open_with(&now);
        }
        self.state = now;
        if self.leave_hold_down() {
            let since = *self.hold_since_ns.get_or_insert(now_ns);
            if now_ns.saturating_sub(since) >= TEST_LEAVE_HOLD_NS {
                return TestStep::Leave(TestLeave::Held);
            }
        } else {
            self.hold_since_ns = None;
        }
        if now_ns.saturating_sub(self.last_input_ns) >= TEST_IDLE_TIMEOUT_NS {
            return TestStep::Leave(TestLeave::Idle);
        }
        if now_ns.saturating_sub(self.opened_ns) >= TEST_TOTAL_TIMEOUT_NS {
            return TestStep::Leave(TestLeave::TooLong);
        }
        TestStep::Stay
    }

    /// The time left before the test leaves with no input, in nanoseconds.
    pub fn remaining_ns(&self, now_ns: u64) -> u64 {
        TEST_IDLE_TIMEOUT_NS.saturating_sub(self.idle_ns(now_ns))
    }

    /// The time since the last input, or since the opening, in
    /// nanoseconds.
    pub fn idle_ns(&self, now_ns: u64) -> u64 {
        now_ns.saturating_sub(self.last_input_ns)
    }

    /// True while the test reads the pad as the standard layout: button
    /// `i` is the button of `PAD_BUTTON_MAP[i]`, axis `i` the axis of
    /// `STANDARD_AXES[i]`.
    pub fn standard(&self) -> bool {
        self.standard
    }

    /// The state of the pad at the last frame.
    pub fn state(&self) -> &RawState {
        &self.state
    }

    /// The last input that went down, or moved an axis away from its rest
    /// value. A release keeps it, with the side that the axis was on.
    pub fn last(&self) -> Option<TestInput> {
        self.last
    }

    /// The letter that `input` drives now, or `None` for an input with no
    /// letter. An axis with a letter on each side gives the letter of the
    /// side of `input`.
    pub fn letter_of(&self, input: TestInput) -> Option<Control> {
        self.bindings
            .bindings()
            .find(|(_, binding)| drives(*binding, input))
            .map(|(control, _)| control)
    }

    /// The input of `letter`, or `None` for a letter with no input.
    pub fn input_of(&self, letter: Control) -> Option<TestInput> {
        self.bindings.get(letter).map(|binding| match binding {
            Binding::Pair { plus, .. } if Binding::from(plus).value(&self.state) != 0 => {
                self.input_of_part(plus.into())
            }
            other => self.input_of_part(other),
        })
    }

    /// The input of a binding that reads one raw input, or the minus input
    /// of a pair.
    fn input_of_part(&self, part: Binding) -> TestInput {
        match part {
            Binding::Button(index) => TestInput::Button(index),
            Binding::Hat { index, direction } => TestInput::Hat { index, direction },
            Binding::HalfAxis {
                index, positive, ..
            } => TestInput::Axis { index, positive },
            Binding::Stick { index, .. } => TestInput::Axis {
                index,
                positive: self.state.axis(index) >= 0,
            },
            Binding::Pair { minus, .. } => self.input_of_part(minus.into()),
        }
    }

    /// The input that holds `direction` (`Up` to `Right`) now: the input of
    /// that letter, or the left stick past [`STICK_DPAD_PRESS`], as the
    /// menus read it. A lever or a D-pad can send either.
    pub fn direction_input(&self, direction: Control) -> Option<TestInput> {
        if self.held(direction) {
            return self.input_of(direction);
        }
        let (stick, positive) = match direction {
            Control::Up => (Control::LeftY, false),
            Control::Down => (Control::LeftY, true),
            Control::Left => (Control::LeftX, false),
            Control::Right => (Control::LeftX, true),
            _ => return None,
        };
        let value = i32::from(self.stick(stick)?);
        let travel = if positive { value } else { -value };
        (travel >= i32::from(STICK_DPAD_PRESS))
            .then(|| self.input_of(stick))
            .flatten()
    }

    /// True when `letter` has an input.
    pub fn bound(&self, letter: Control) -> bool {
        self.bindings.get(letter).is_some()
    }

    /// True while the button letter `letter` is down.
    pub fn held(&self, letter: Control) -> bool {
        self.bindings
            .get(letter)
            .is_some_and(|binding| binding.value(&self.state) != 0)
    }

    /// The raw value of the stick control `letter` (`LeftX` to `RightY`),
    /// negated when its binding is, or `None` when it is no stick axis.
    pub fn stick(&self, letter: Control) -> Option<i16> {
        match self.bindings.get(letter)? {
            Binding::Stick { index, inverted } => {
                let value = self.state.axis(index);
                Some(if inverted {
                    value.saturating_neg().max(-i16::MAX)
                } else {
                    value
                })
            }
            pair @ Binding::Pair { .. } => Some(pair.value(&self.state)),
            _ => None,
        }
    }

    /// The travel of the letter `letter` in percent, 0 to 100: the travel
    /// of its half axis, or 0 and 100 for any other input.
    pub fn travel_percent(&self, letter: Control) -> u8 {
        match self.bindings.get(letter) {
            Some(Binding::HalfAxis {
                index,
                positive,
                full,
            }) => half_axis_percent(self.state.axis(index), positive, full),
            Some(binding) if binding.value(&self.state) != 0 => 100,
            _ => 0,
        }
    }

    /// The value of an axis input now in percent: the signed value of a
    /// stick, the travel of a trigger or of one side of an axis, and the
    /// signed raw value of an axis with no letter. `None` for a button or
    /// a hat.
    pub fn axis_percent(&self, input: TestInput) -> Option<i32> {
        let TestInput::Axis { index, .. } = input else {
            return None;
        };
        let signed = |value: i16| (i32::from(value) * 100 / i32::from(i16::MAX)).max(-100);
        let letter = self.letter_of(input);
        Some(match letter.map(|l| (l, self.stick(l))) {
            Some((_, Some(value))) => signed(value),
            Some((letter, None)) => i32::from(self.travel_percent(letter)),
            None => signed(self.state.axis(index)),
        })
    }

    /// True when `input` is down now.
    pub fn input_down(&self, input: TestInput) -> bool {
        match input {
            TestInput::Button(index) => self.state.button(index),
            TestInput::Hat { index, direction } => self.state.hat(index).has(direction.bit()),
            TestInput::Axis { index, positive } => {
                let moved = self.axis_moved(index, self.state.axis(index));
                moved.abs() > i32::from(STICK_DEAD_ZONE) && (moved > 0) == positive
            }
        }
    }

    /// The first input that is stuck at `now_ns`: held since the test
    /// opened, for [`TEST_STUCK_NS`] or more.
    pub fn stuck(&self, now_ns: u64) -> Option<TestInput> {
        if now_ns.saturating_sub(self.opened_ns) < TEST_STUCK_NS {
            return None;
        }
        let button = (0..self.state.counts().buttons)
            .find(|i| self.held_buttons & (1 << i) != 0)
            .map(TestInput::Button);
        button.or_else(|| {
            (0..self.state.counts().hats).find_map(|index| {
                let bits = self.held_hats.get(usize::from(index)).copied()?;
                HatDirection::ALL
                    .into_iter()
                    .find(|d| bits & d.bit() != 0)
                    .map(|direction| TestInput::Hat { index, direction })
            })
        })
    }

    /// True when `input` is stuck at `now_ns`.
    pub fn is_stuck(&self, input: TestInput, now_ns: u64) -> bool {
        now_ns.saturating_sub(self.opened_ns) >= TEST_STUCK_NS && self.held_since_open(input)
    }

    /// The first axis that drifts at `now_ns`: it rests past the dead zone
    /// and short of its end, and the controller gave no input for
    /// [`TEST_DRIFT_NS`]. A trigger axis is left out.
    pub fn drifting(&self, now_ns: u64) -> Option<u8> {
        if now_ns.saturating_sub(self.last_input_ns) < TEST_DRIFT_NS {
            return None;
        }
        (0..self.state.counts().axes).find(|index| {
            let magnitude = self.state.axis(*index).unsigned_abs();
            magnitude > STICK_DEAD_ZONE.unsigned_abs()
                && magnitude < TEST_DRIFT_END.unsigned_abs()
                && !self.is_trigger_axis(*index)
        })
    }

    /// Reads the state at the opening: what is held then can be stuck.
    fn open_with(&mut self, now: &RawState) {
        let counts = now.counts();
        self.held_buttons = (0..counts.buttons)
            .filter(|i| now.button(*i))
            .fold(0, |bits, i| bits | (1 << i));
        for (index, slot) in (0..counts.hats).zip(self.held_hats.iter_mut()) {
            *slot = now.hat(index).0;
        }
        for (index, slot) in (0..counts.axes).zip(self.axis_open.iter_mut()) {
            *slot = now.axis(index);
        }
        self.axis_mark = self.axis_open;
    }

    /// Follows the changes from the last state to `now`. True when the
    /// controller gave an input.
    fn follow(&mut self, now: &RawState) -> bool {
        let before = self.state;
        let counts = now.counts();
        let mut input = false;
        for index in 0..counts.buttons {
            let (was, is) = (before.button(index), now.button(index));
            if was != is {
                input = true;
            }
            if is && !was {
                self.last = Some(TestInput::Button(index));
            }
            if !is {
                self.held_buttons &= !(1 << index);
            }
        }
        for index in 0..counts.hats {
            let (was, is) = (before.hat(index), now.hat(index));
            if was != is {
                input = true;
            }
            for direction in HatDirection::ALL {
                if is.has(direction.bit()) && !was.has(direction.bit()) {
                    self.last = Some(TestInput::Hat { index, direction });
                }
            }
            if let Some(held) = self.held_hats.get_mut(usize::from(index)) {
                *held &= is.0;
            }
        }
        for index in 0..counts.axes {
            input |= self.follow_axis(index, now.axis(index));
        }
        input
    }

    /// Follows the axis `index` to `value`. True when the move counts as an
    /// input. It is the last input when the axis went further from its rest
    /// value or to its other side; a slow release only comes nearer.
    fn follow_axis(&mut self, index: u8, value: i16) -> bool {
        let Some(mark) = self.axis_mark.get(usize::from(index)).copied() else {
            return false;
        };
        let (was, is) = (self.axis_moved(index, mark), self.axis_moved(index, value));
        let dead = i32::from(STICK_DEAD_ZONE);
        let outside = was.abs() > dead || is.abs() > dead;
        if !outside || (is - was).abs() < i32::from(TEST_AXIS_MOVE) {
            return false;
        }
        let positive = is > 0;
        if is.abs() > dead && (is.abs() > was.abs() || positive != (was > 0)) {
            self.last = Some(TestInput::Axis { index, positive });
        }
        if let Some(slot) = self.axis_mark.get_mut(usize::from(index)) {
            *slot = value;
        }
        true
    }

    /// How far `value` of the axis `index` is from where the axis rests: the
    /// far end for a trigger that uses the full range, the centre for any
    /// other axis with a letter, and the value at the opening for an axis
    /// with no letter, whose shape is not known.
    fn axis_moved(&self, index: u8, value: i16) -> i32 {
        let mut rest = None;
        for part in self.bindings.bindings().flat_map(|(_, b)| b.parts()) {
            match part {
                Binding::HalfAxis {
                    index: i,
                    positive,
                    full: true,
                } if i == index => {
                    rest = Some(if positive { i16::MIN } else { i16::MAX });
                    break;
                }
                Binding::HalfAxis { index: i, .. } | Binding::Stick { index: i, .. }
                    if i == index =>
                {
                    rest = Some(0);
                }
                _ => {}
            }
        }
        let open = || {
            self.axis_open
                .get(usize::from(index))
                .copied()
                .unwrap_or_default()
        };
        i32::from(value) - i32::from(rest.unwrap_or_else(open))
    }

    /// True while A and B are both down, and neither was held since the
    /// test opened.
    fn leave_hold_down(&self) -> bool {
        [Control::A, Control::B].into_iter().all(|letter| {
            self.held(letter)
                && self
                    .input_of(letter)
                    .is_some_and(|input| !self.held_since_open(input))
        })
    }

    fn held_since_open(&self, input: TestInput) -> bool {
        match input {
            TestInput::Button(index) => index < 32 && self.held_buttons & (1 << index) != 0,
            TestInput::Hat { index, direction } => self
                .held_hats
                .get(usize::from(index))
                .is_some_and(|bits| bits & direction.bit() != 0),
            TestInput::Axis { .. } => false,
        }
    }

    fn is_trigger_axis(&self, index: u8) -> bool {
        if self.standard {
            return STANDARD_TRIGGER_AXES.iter().any(|(_, i)| *i == index);
        }
        self.bindings.bindings().flat_map(|(_, b)| b.parts()).any(
            |part| matches!(part, Binding::HalfAxis { index: i, full: true, .. } if i == index),
        )
    }
}

fn drives(binding: Binding, input: TestInput) -> bool {
    match (binding, input) {
        (Binding::Button(a), TestInput::Button(b)) => a == b,
        (
            Binding::Hat { index, direction },
            TestInput::Hat {
                index: i,
                direction: d,
            },
        ) => index == i && direction == d,
        (
            Binding::HalfAxis {
                index,
                positive,
                full,
            },
            TestInput::Axis {
                index: i,
                positive: side,
            },
        ) => index == i && (full || positive == side),
        (Binding::Stick { index, .. }, TestInput::Axis { index: i, .. }) => index == i,
        (Binding::Pair { minus, plus }, input) => {
            drives(minus.into(), input) || drives(plus.into(), input)
        }
        _ => false,
    }
}

/// The bindings that the test reads for `map`, as one table of raw
/// inputs: the standard layout of a known pad as its button and axis
/// indices, the generic layout as the inputs it reads, the map of the
/// player as it is.
pub fn test_bindings(map: &PadMap) -> PlayerMap {
    match map {
        PadMap::Known => standard_bindings(),
        PadMap::Generic(layout) => generic_bindings(layout),
        PadMap::Player(player) => *player,
    }
}

fn standard_bindings() -> PlayerMap {
    let mut map = PlayerMap::new();
    for ((_, control), index) in PAD_BUTTON_MAP.iter().zip(0..) {
        set(&mut map, *control, Binding::Button(index));
    }
    for (control, index) in STANDARD_TRIGGER_AXES {
        let half = Binding::HalfAxis {
            index,
            positive: true,
            full: false,
        };
        set(&mut map, control, half);
    }
    for (control, index) in STANDARD_STICK_AXES {
        let stick = Binding::Stick {
            index,
            inverted: false,
        };
        set(&mut map, control, stick);
    }
    map
}

fn generic_bindings(layout: &GenericLayout) -> PlayerMap {
    let mut map = PlayerMap::new();
    for index in (0..).take(GENERIC_BUTTON_ORDER.len()) {
        if let Some(control) = layout.button(index)
            && map.get(control).is_none()
        {
            set(&mut map, control, Binding::Button(index));
        }
    }
    if layout.hat_is_dpad(0) {
        let hat = |direction| Binding::Hat {
            index: 0,
            direction,
        };
        set(&mut map, Control::Up, hat(HatDirection::Up));
        set(&mut map, Control::Down, hat(HatDirection::Down));
        set(&mut map, Control::Left, hat(HatDirection::Left));
        set(&mut map, Control::Right, hat(HatDirection::Right));
    }
    for index in (0..).take(GENERIC_AXES) {
        let Some(role) = layout.axis(index) else {
            continue;
        };
        let stick = Binding::Stick {
            index,
            inverted: false,
        };
        set(&mut map, role.stick, stick);
        if let Some((negative, positive)) = role.dpad {
            for (control, positive) in [(negative, false), (positive, true)] {
                let half = Binding::HalfAxis {
                    index,
                    positive,
                    full: false,
                };
                if map.get(control).is_none() {
                    set(&mut map, control, half);
                }
            }
        }
    }
    map
}

fn set(map: &mut PlayerMap, control: Control, binding: Binding) {
    // Each binding here fits its control and has an index under the
    // limits of a raw state, so the map takes it.
    let _ = map.set(control, Some(binding));
}

/// The travel of a half axis in percent, 0 to 100.
fn half_axis_percent(value: i16, positive: bool, full: bool) -> u8 {
    let value = i32::from(value);
    let travel = match (full, positive) {
        (false, true) => value.max(0) * 100 / i32::from(i16::MAX),
        (false, false) => (-value).max(0) * 100 / 32_768,
        (true, true) => (value + 32_768) * 100 / 65_535,
        (true, false) => (i32::from(i16::MAX) - value) * 100 / 65_535,
    };
    u8::try_from(travel.clamp(0, 100)).unwrap_or(100)
}

#[cfg(test)]
mod tests;
