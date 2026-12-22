//! The map of the player: the raw input of a joystick that drives each
//! RetroPad control, as the guided mapping records it and the settings
//! folder keeps it.

use std::fmt;

use neptron_types::Control;

use crate::generic_layout::JoystickCounts;
use crate::pad_map::{TRIGGER_DEAD_ZONE, stick_value};
use crate::raw::HatState;
use crate::raw_state::{MAX_RAW_AXES, MAX_RAW_BUTTONS, MAX_RAW_HATS, RawReads, RawState};
use crate::state::{MAPPED_CONTROLS, MAPPED_COUNT, index};

/// The travel of an axis from its centre, in axis units, at which a half
/// axis counts as a press: half travel.
pub const MAP_AXIS_THRESHOLD: i16 = 16_384;

/// The controls that a map needs to drive the menus: the four directions,
/// accept (A) and back (B).
pub const MENU_CONTROLS: [Control; 6] = [
    Control::Up,
    Control::Down,
    Control::Left,
    Control::Right,
    Control::A,
    Control::B,
];

/// Each control and its key in the file of the maps, in the order of the
/// libretro ids.
pub const CONTROL_KEYS: [(Control, &str); MAPPED_COUNT] = [
    (Control::B, "b"),
    (Control::Y, "y"),
    (Control::Select, "select"),
    (Control::Start, "start"),
    (Control::Up, "up"),
    (Control::Down, "down"),
    (Control::Left, "left"),
    (Control::Right, "right"),
    (Control::A, "a"),
    (Control::X, "x"),
    (Control::L, "l"),
    (Control::R, "r"),
    (Control::L2, "l2"),
    (Control::R2, "r2"),
    (Control::L3, "l3"),
    (Control::R3, "r3"),
    (Control::LeftX, "left_x"),
    (Control::LeftY, "left_y"),
    (Control::RightX, "right_x"),
    (Control::RightY, "right_y"),
];

/// One direction of a hat switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HatDirection {
    /// Up.
    Up,
    /// Right.
    Right,
    /// Down.
    Down,
    /// Left.
    Left,
}

/// The raw input that drives one RetroPad control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Binding {
    /// A button: the control is down while it is down.
    Button(u8),
    /// One direction of a hat: the control is down while the hat points
    /// there. A diagonal sets two directions.
    Hat {
        /// The hat index.
        index: u8,
        /// The direction.
        direction: HatDirection,
    },
    /// One side of an axis, as a button.
    HalfAxis {
        /// The axis index.
        index: u8,
        /// True for the positive side.
        positive: bool,
        /// False: the axis rests at the centre, and the control is down at
        /// [`MAP_AXIS_THRESHOLD`] or past it on that side. True: the axis
        /// rests at the other end (a trigger), and the control is down
        /// from the middle (0) to the end of that side.
        full: bool,
    },
    /// An axis as a RetroPad axis, through the stick dead zone.
    Stick {
        /// The axis index.
        index: u8,
        /// True when the value is negated.
        inverted: bool,
    },
    /// Two digital inputs as a RetroPad axis: at an end while one is down,
    /// at the centre while none or both are.
    Pair {
        /// The input of the left or the upper end.
        minus: Digital,
        /// The input of the right or the lower end.
        plus: Digital,
    },
}

/// A raw input that is down or not: one half of [`Binding::Pair`]. Each
/// variant reads as the variant of [`Binding`] with the same name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Digital {
    /// A button.
    Button(u8),
    /// One direction of a hat.
    Hat {
        /// The hat index.
        index: u8,
        /// The direction.
        direction: HatDirection,
    },
    /// One side of an axis.
    HalfAxis {
        /// The axis index.
        index: u8,
        /// True for the positive side.
        positive: bool,
        /// True for an axis that rests at the other end.
        full: bool,
    },
}

/// The bindings of every RetroPad control of one controller model. A fixed
/// value, so the mapper keeps one per pad with no allocation. A control
/// with no binding is never down.
///
/// One raw input has one letter: [`PlayerMap::set`] refuses an input that
/// drives another control. The one case beside it is a pad with its D-pad
/// on the axis of its left stick: that axis can drive the stick and the
/// two directions along it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct PlayerMap {
    bindings: [Option<Binding>; MAPPED_COUNT],
}

/// Why a binding is not used.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum BindingError {
    /// The text is no binding.
    #[error("\"{text}\" is not a binding (b3, h0up, a2+, a4+full, a0, -a0 or b4,b5)")]
    BadText {
        /// The text.
        text: String,
    },
    /// The index is past the limit of a raw state.
    #[error("{what} {index} is past the last one that is read ({max})")]
    IndexTooHigh {
        /// `button`, `hat` or `axis`.
        what: &'static str,
        /// The index.
        index: u8,
        /// The highest index that is read.
        max: u8,
    },
    /// A stick binding for a button control, or a button binding for an
    /// axis control.
    #[error("{binding} cannot drive {control:?}")]
    WrongKind {
        /// The control.
        control: Control,
        /// The binding, as text.
        binding: String,
    },
    /// The raw input of the binding drives another control already.
    #[error("{binding} drives {other:?} already, so it cannot drive {control:?} too")]
    InputTaken {
        /// The control that asks for the input.
        control: Control,
        /// The control that has it.
        other: Control,
        /// The binding, as text.
        binding: String,
    },
}

impl HatDirection {
    /// The bit of the direction in a [`HatState`].
    pub fn bit(self) -> u8 {
        match self {
            Self::Up => HatState::UP,
            Self::Right => HatState::RIGHT,
            Self::Down => HatState::DOWN,
            Self::Left => HatState::LEFT,
        }
    }

    /// The four directions, in the order of their bits.
    pub const ALL: [Self; 4] = [Self::Up, Self::Right, Self::Down, Self::Left];

    fn word(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Right => "right",
            Self::Down => "down",
            Self::Left => "left",
        }
    }
}

impl From<Digital> for Binding {
    fn from(digital: Digital) -> Self {
        match digital {
            Digital::Button(index) => Self::Button(index),
            Digital::Hat { index, direction } => Self::Hat { index, direction },
            Digital::HalfAxis {
                index,
                positive,
                full,
            } => Self::HalfAxis {
                index,
                positive,
                full,
            },
        }
    }
}

impl Binding {
    /// Reads the text of a binding: `b3`, `h0up`, `h0right`, `h0down`,
    /// `h0left`, `a2+`, `a2-`, `a4+full`, `a4-full`, `a0`, `-a0`, or two
    /// digital inputs for an axis, the minus end first: `b4,b5`,
    /// `h0left,h0right`.
    ///
    /// # Errors
    ///
    /// [`BindingError::BadText`] for any other text, and
    /// [`BindingError::IndexTooHigh`] for an index past the limits of a
    /// raw state.
    pub fn parse(text: &str) -> Result<Self, BindingError> {
        let bad = || BindingError::BadText {
            text: text.to_owned(),
        };
        if let Some((minus, plus)) = text.split_once(',') {
            // The error names the whole text of the pair.
            let half = |part: &str| match Self::parse(part) {
                Ok(half) => half.digital().ok_or_else(bad),
                Err(BindingError::BadText { .. }) => Err(bad()),
                Err(other) => Err(other),
            };
            return Ok(Self::Pair {
                minus: half(minus)?,
                plus: half(plus)?,
            });
        }
        let binding = if let Some(rest) = text.strip_prefix('b') {
            Self::Button(number(rest).ok_or_else(bad)?)
        } else if let Some(rest) = text.strip_prefix('h') {
            let split = rest.find(|c: char| !c.is_ascii_digit()).ok_or_else(bad)?;
            let (digits, word) = rest.split_at(split);
            let direction = HatDirection::ALL
                .into_iter()
                .find(|d| d.word() == word)
                .ok_or_else(bad)?;
            Self::Hat {
                index: number(digits).ok_or_else(bad)?,
                direction,
            }
        } else if let Some(rest) = text.strip_prefix("-a") {
            Self::Stick {
                index: number(rest).ok_or_else(bad)?,
                inverted: true,
            }
        } else if let Some(rest) = text.strip_prefix('a') {
            let split = rest.find(|c: char| !c.is_ascii_digit());
            match split.map(|at| rest.split_at(at)) {
                None => Self::Stick {
                    index: number(rest).ok_or_else(bad)?,
                    inverted: false,
                },
                Some((digits, side)) => {
                    let (positive, full) = match side {
                        "+" => (true, false),
                        "-" => (false, false),
                        "+full" => (true, true),
                        "-full" => (false, true),
                        _ => return Err(bad()),
                    };
                    Self::HalfAxis {
                        index: number(digits).ok_or_else(bad)?,
                        positive,
                        full,
                    }
                }
            }
        } else {
            return Err(bad());
        };
        binding.check_index()?;
        Ok(binding)
    }

    /// True when the binding can drive `control`: a stick or a pair drives
    /// an axis control, every other binding a button control.
    pub fn fits(&self, control: Control) -> bool {
        matches!(self, Self::Stick { .. } | Self::Pair { .. }) == is_axis(control)
    }

    /// The binding as a digital input, or `None` for one that drives an
    /// axis control.
    pub fn digital(&self) -> Option<Digital> {
        match *self {
            Self::Button(index) => Some(Digital::Button(index)),
            Self::Hat { index, direction } => Some(Digital::Hat { index, direction }),
            Self::HalfAxis {
                index,
                positive,
                full,
            } => Some(Digital::HalfAxis {
                index,
                positive,
                full,
            }),
            Self::Stick { .. } | Self::Pair { .. } => None,
        }
    }

    /// The bindings that read one raw input each: the two halves of a
    /// pair, or the binding itself.
    pub fn parts(&self) -> impl Iterator<Item = Self> + use<> {
        let (first, second) = match *self {
            Self::Pair { minus, plus } => (minus.into(), Some(plus.into())),
            single => (single, None),
        };
        core::iter::once(first).chain(second)
    }

    /// True when one raw input drives both bindings: a stick overlaps with
    /// each side of its axis, and a pair with each of its halves.
    pub fn overlaps(&self, other: &Self) -> bool {
        self.parts().any(|a| other.parts().any(|b| one_input(a, b)))
    }

    /// The value of the control that the binding drives, in the raw state
    /// `state`: 0 or 1 for a button control, the stick value for an axis.
    /// An index that the state does not hold is never down.
    pub fn value(&self, state: &RawState) -> i16 {
        let counts = state.counts();
        let held = match *self {
            Self::Button(index) => index < counts.buttons,
            Self::Hat { index, .. } => index < counts.hats,
            Self::HalfAxis { index, .. } | Self::Stick { index, .. } => index < counts.axes,
            Self::Pair { .. } => true,
        };
        if !held {
            return 0;
        }
        match *self {
            Self::Pair { minus, plus } => {
                let down = |half: Digital| Self::from(half).value(state) != 0;
                match (down(minus), down(plus)) {
                    (true, false) => -i16::MAX,
                    (false, true) => i16::MAX,
                    _ => 0,
                }
            }
            Self::Button(index) => i16::from(state.button(index)),
            Self::Hat { index, direction } => i16::from(state.hat(index).has(direction.bit())),
            Self::HalfAxis {
                index,
                positive,
                full,
            } => half_axis_value(state.axis(index), positive, full),
            Self::Stick { index, inverted } => stick(state.axis(index), inverted),
        }
    }

    fn check_index(&self) -> Result<(), BindingError> {
        let (what, index, max) = match *self {
            Self::Pair { minus, plus } => {
                Self::from(minus).check_index()?;
                return Self::from(plus).check_index();
            }
            Self::Button(index) => ("button", index, MAX_RAW_BUTTONS),
            Self::Hat { index, .. } => ("hat", index, MAX_RAW_HATS),
            Self::HalfAxis { index, .. } | Self::Stick { index, .. } => {
                ("axis", index, MAX_RAW_AXES)
            }
        };
        if index < max {
            Ok(())
        } else {
            Err(BindingError::IndexTooHigh {
                what,
                index,
                max: max - 1,
            })
        }
    }
}

impl fmt::Display for Binding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Button(index) => write!(f, "b{index}"),
            Self::Hat { index, direction } => write!(f, "h{index}{}", direction.word()),
            Self::HalfAxis {
                index,
                positive,
                full,
            } => {
                let side = if positive { '+' } else { '-' };
                let end = if full { "full" } else { "" };
                write!(f, "a{index}{side}{end}")
            }
            Self::Stick { index, inverted } => {
                let sign = if inverted { "-" } else { "" };
                write!(f, "{sign}a{index}")
            }
            Self::Pair { minus, plus } => {
                write!(f, "{},{}", Self::from(minus), Self::from(plus))
            }
        }
    }
}

impl PlayerMap {
    /// A map with no binding.
    pub fn new() -> Self {
        Self::default()
    }

    /// The binding of `control`.
    pub fn get(&self, control: Control) -> Option<Binding> {
        self.bindings.get(index(control)).copied().flatten()
    }

    /// Sets the binding of `control`, or removes it with `None`.
    ///
    /// # Errors
    ///
    /// [`BindingError::WrongKind`] when the binding cannot drive the
    /// control, [`BindingError::IndexTooHigh`] for an index past the
    /// limits, and [`BindingError::InputTaken`] when its input drives
    /// another control. The map does not change.
    pub fn set(&mut self, control: Control, binding: Option<Binding>) -> Result<(), BindingError> {
        if let Some(binding) = binding {
            binding.check_index()?;
            if !binding.fits(control) || index(control) >= MAPPED_COUNT {
                return Err(BindingError::WrongKind {
                    control,
                    binding: binding.to_string(),
                });
            }
            if let Some(other) = self.shared_with(control, binding).next() {
                return Err(BindingError::InputTaken {
                    control,
                    other,
                    binding: binding.to_string(),
                });
            }
        }
        if let Some(slot) = self.bindings.get_mut(index(control)) {
            *slot = binding;
        }
        Ok(())
    }

    /// Each control with a binding, in the order of the libretro ids.
    pub fn bindings(&self) -> impl Iterator<Item = (Control, Binding)> + '_ {
        MAPPED_CONTROLS
            .iter()
            .zip(&self.bindings)
            .filter_map(|(control, binding)| binding.map(|b| (*control, b)))
    }

    /// True when no control has a binding.
    pub fn is_empty(&self) -> bool {
        self.bindings.iter().all(Option::is_none)
    }

    /// The indices that the backend reads: one past the highest of each
    /// kind in use.
    pub fn reads(&self) -> RawReads {
        let mut reads = RawReads::default();
        for part in self.bindings().flat_map(|(_, binding)| binding.parts()) {
            let (slot, index) = match part {
                Binding::Button(index) => (&mut reads.buttons, index),
                Binding::Hat { index, .. } => (&mut reads.hats, index),
                Binding::HalfAxis { index, .. } | Binding::Stick { index, .. } => {
                    (&mut reads.axes, index)
                }
                // The halves of a pair are never a pair.
                Binding::Pair { .. } => continue,
            };
            *slot = (*slot).max(index.saturating_add(1));
        }
        reads
    }

    /// The map with only the bindings that a joystick with `counts` has,
    /// and the number of bindings it dropped: a button, hat or axis index
    /// past the count of the joystick.
    pub fn fitted(&self, counts: JoystickCounts) -> (Self, u32) {
        let mut fitted = *self;
        let mut dropped = 0;
        for (slot, binding) in fitted.bindings.iter_mut().zip(self.bindings) {
            let Some(binding) = binding else {
                continue;
            };
            let missing = binding.parts().any(|part| {
                let (index, count) = match part {
                    Binding::Button(index) => (index, counts.buttons),
                    Binding::Hat { index, .. } => (index, counts.hats),
                    Binding::HalfAxis { index, .. } | Binding::Stick { index, .. } => {
                        (index, counts.axes)
                    }
                    // The halves of a pair are never a pair.
                    Binding::Pair { .. } => return false,
                };
                u32::from(index) >= count
            });
            if missing {
                *slot = None;
                dropped += 1;
            }
        }
        (fitted, dropped)
    }

    /// The controls that lose their input when `binding` goes to
    /// `control`, in the order of the libretro ids: one input has one
    /// letter. A direction on the axis of the left stick loses nothing.
    pub fn shared_with(
        &self,
        control: Control,
        binding: Binding,
    ) -> impl Iterator<Item = Control> + '_ {
        self.bindings()
            .filter(move |(other, existing)| {
                *other != control
                    && existing.overlaps(&binding)
                    && !may_share((*other, *existing), (control, binding))
            })
            .map(|(other, _)| other)
    }

    /// The map with `binding` on `control`, taken from the controls that
    /// have its input. The first of them that the old input of `control`
    /// can drive gets it, and any other one has no input then.
    ///
    /// # Errors
    ///
    /// As [`PlayerMap::set`], but for an input that is taken.
    pub fn swapped(&self, control: Control, binding: Binding) -> Result<Self, BindingError> {
        let old = self.get(control);
        let mut map = *self;
        for other in self.shared_with(control, binding) {
            map.set(other, None)?;
        }
        map.set(control, Some(binding))?;
        for other in self.shared_with(control, binding) {
            // A refusal leaves the control with no input: a stick cannot
            // take a button, and the old input has one letter too.
            let _ = map.set(other, old);
        }
        Ok(map)
    }

    /// The controls of [`MENU_CONTROLS`] that cannot do their work in the
    /// menus: with one of them the pad alone cannot drive them. Such a
    /// control has no input, or it is a direction on the axis of the left
    /// stick and the stick reads that axis the other way round: the menus
    /// read both, and one push would give two opposite moves.
    pub fn menu_gaps(&self) -> impl Iterator<Item = Control> + '_ {
        MENU_CONTROLS
            .into_iter()
            .filter(|control| self.get(*control).is_none() || self.stick_opposes(*control))
    }

    /// True when the left stick moves against `direction` on one axis.
    fn stick_opposes(&self, direction: Control) -> bool {
        let Some((stick, plus)) = stick_of(direction) else {
            return false;
        };
        match (self.get(direction), self.get(stick)) {
            (
                Some(Binding::HalfAxis {
                    index, positive, ..
                }),
                Some(Binding::Stick {
                    index: axis,
                    inverted,
                }),
            ) => index == axis && (positive != inverted) != plus,
            _ => false,
        }
    }

    /// True when Select and Start both have a binding, so the quick menu
    /// combination and the blind recovery work on the pad.
    pub fn has_menu_combo(&self) -> bool {
        self.get(Control::Select).is_some() && self.get(Control::Start).is_some()
    }
}

/// The axis of the left stick that moves as `direction`, and true for its
/// positive end.
fn stick_of(direction: Control) -> Option<(Control, bool)> {
    match direction {
        Control::Up => Some((Control::LeftY, false)),
        Control::Down => Some((Control::LeftY, true)),
        Control::Left => Some((Control::LeftX, false)),
        Control::Right => Some((Control::LeftX, true)),
        _ => None,
    }
}

/// True for a direction and the left stick on one axis that rests at the
/// centre. It is the only input with two letters: a pad with no hat has its
/// D-pad there.
fn may_share(a: (Control, Binding), b: (Control, Binding)) -> bool {
    let along = |(direction, half): (Control, Binding), (stick, axis): (Control, Binding)| {
        matches!(half, Binding::HalfAxis { full: false, .. })
            && matches!(axis, Binding::Stick { .. })
            && stick_of(direction).is_some_and(|(of, _)| of == stick)
    };
    along(a, b) || along(b, a)
}

/// True when one raw input drives both `a` and `b`, neither of them a pair.
fn one_input(a: Binding, b: Binding) -> bool {
    // The axis, and the side for a binding that reads that side alone: an
    // axis over its full travel reads both.
    let axis = |binding| match binding {
        Binding::HalfAxis {
            index,
            positive,
            full,
        } => Some((index, (!full).then_some(positive))),
        Binding::Stick { index, .. } => Some((index, None)),
        _ => None,
    };
    match (axis(a), axis(b)) {
        (Some((i, side)), Some((j, other))) => {
            i == j && (side.is_none() || other.is_none() || side == other)
        }
        _ => a == b,
    }
}

/// The key of `control` in the file of the maps.
pub fn control_key(control: Control) -> &'static str {
    CONTROL_KEYS
        .iter()
        .find(|(c, _)| *c == control)
        .map_or("", |(_, key)| key)
}

/// The control of a key of the file of the maps.
pub fn control_of_key(key: &str) -> Option<Control> {
    CONTROL_KEYS
        .iter()
        .find(|(_, k)| *k == key)
        .map(|(control, _)| *control)
}

/// True for the four RetroPad axes.
pub fn is_axis(control: Control) -> bool {
    matches!(
        control,
        Control::LeftX | Control::LeftY | Control::RightX | Control::RightY
    )
}

/// The travel (0 to 32767) of one side of an axis, as a trigger axis reads
/// it: from an end rest over the whole range, from the centre over half of
/// it. Up to [`TRIGGER_DEAD_ZONE`] it is 0. The travel is at
/// [`TRIGGER_THRESHOLD`](crate::TRIGGER_THRESHOLD) or more exactly when
/// [`half_axis_value`] gives 1.
pub(crate) fn half_axis_travel(raw: i16, positive: bool, full: bool) -> i16 {
    let raw = i32::from(raw);
    let travel = match (positive, full) {
        (true, false) => raw,
        (false, false) => -raw,
        (true, true) => (raw + 32_768) / 2,
        (false, true) => (32_768 - raw) / 2,
    };
    let travel = travel.clamp(0, i32::from(i16::MAX));
    // The clamp keeps it in the range of `i16`.
    let travel = i16::try_from(travel).unwrap_or(0);
    if travel <= TRIGGER_DEAD_ZONE {
        0
    } else {
        travel
    }
}

/// The button value (0 or 1) of one side of an axis.
pub(crate) fn half_axis_value(raw: i16, positive: bool, full: bool) -> i16 {
    let down = match (positive, full) {
        (true, false) => raw >= MAP_AXIS_THRESHOLD,
        (false, false) => raw <= -MAP_AXIS_THRESHOLD,
        (true, true) => raw >= 0,
        (false, true) => raw <= 0,
    };
    i16::from(down)
}

/// The RetroPad axis value of a raw axis value, negated when `inverted`.
pub(crate) fn stick(raw: i16, inverted: bool) -> i16 {
    let value = stick_value(raw);
    if inverted {
        value.saturating_neg()
    } else {
        value
    }
}

/// A decimal index with no sign and no leading `+`.
fn number(text: &str) -> Option<u8> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_binding_text_reads_back_as_it_was_written() {
        let texts = [
            "b0",
            "b31",
            "h0up",
            "h1right",
            "h3down",
            "h0left",
            "a2+",
            "a2-",
            "a4+full",
            "a4-full",
            "a0",
            "-a7",
            "b4,b5",
            "h0left,h0right",
            "a4+full,b2",
        ];
        for text in texts {
            let binding = Binding::parse(text).expect(text);
            assert_eq!(binding.to_string(), text);
        }
        assert_eq!(
            Binding::parse("a4+full"),
            Ok(Binding::HalfAxis {
                index: 4,
                positive: true,
                full: true
            })
        );
        assert_eq!(
            Binding::parse("-a1"),
            Ok(Binding::Stick {
                index: 1,
                inverted: true
            })
        );
    }

    #[test]
    fn a_damaged_binding_text_is_refused() {
        for text in [
            "", "b", "bx", "b+1", "b-1", "h0", "hup", "h0north", "a", "a2*", "a2+half", "-a",
            "--a1", "x3", "b 3", "b300", "b4,", ",b5", "b4,a0", "a0,a1", "b4,b5,b6", "b4, b5",
        ] {
            assert!(
                matches!(Binding::parse(text), Err(BindingError::BadText { .. })),
                "{text:?}"
            );
        }
        assert_eq!(
            Binding::parse("b32"),
            Err(BindingError::IndexTooHigh {
                what: "button",
                index: 32,
                max: 31
            })
        );
        assert!(matches!(
            Binding::parse("h4up"),
            Err(BindingError::IndexTooHigh { what: "hat", .. })
        ));
        assert!(matches!(
            Binding::parse("a8+"),
            Err(BindingError::IndexTooHigh { what: "axis", .. })
        ));
    }

    #[test]
    fn a_stick_drives_only_an_axis_and_a_button_only_a_button() {
        let mut map = PlayerMap::new();
        let stick = Binding::Stick {
            index: 0,
            inverted: false,
        };
        assert!(matches!(
            map.set(Control::A, Some(stick)),
            Err(BindingError::WrongKind { .. })
        ));
        assert!(matches!(
            map.set(Control::LeftX, Some(Binding::Button(1))),
            Err(BindingError::WrongKind { .. })
        ));
        assert!(matches!(
            map.set(Control::L2Analog, Some(Binding::Button(1))),
            Err(BindingError::WrongKind { .. })
        ));
        assert!(map.is_empty());
        assert_eq!(map.get(Control::R2Analog), None);
        map.set(Control::LeftX, Some(stick)).unwrap();
        map.set(Control::A, Some(Binding::Button(2))).unwrap();
        assert_eq!(map.get(Control::A), Some(Binding::Button(2)));
        map.set(Control::A, None).unwrap();
        assert_eq!(map.get(Control::A), None);
        assert!(map.set(Control::B, Some(Binding::Button(40))).is_err());
    }

    #[test]
    fn the_reads_are_one_past_the_highest_index_of_each_kind() {
        let mut map = PlayerMap::new();
        assert_eq!(map.reads(), RawReads::default());
        map.set(Control::A, Some(Binding::Button(9))).unwrap();
        map.set(Control::B, Some(Binding::Button(2))).unwrap();
        let up = Binding::Hat {
            index: 1,
            direction: HatDirection::Up,
        };
        map.set(Control::Up, Some(up)).unwrap();
        let l2 = Binding::HalfAxis {
            index: 5,
            positive: true,
            full: true,
        };
        map.set(Control::L2, Some(l2)).unwrap();
        let stick = Binding::Stick {
            index: 1,
            inverted: true,
        };
        map.set(Control::LeftY, Some(stick)).unwrap();
        assert_eq!(
            map.reads(),
            RawReads {
                buttons: 10,
                hats: 2,
                axes: 6
            }
        );
    }

    #[test]
    fn the_menu_needs_the_directions_a_and_b_and_the_combo_needs_select_and_start() {
        let mut map = PlayerMap::new();
        assert_eq!(map.menu_gaps().collect::<Vec<_>>(), MENU_CONTROLS);
        for (control, i) in MENU_CONTROLS.into_iter().zip(0..) {
            map.set(control, Some(Binding::Button(i))).unwrap();
        }
        assert_eq!(map.menu_gaps().count(), 0);
        assert!(!map.has_menu_combo());
        map.set(Control::Start, Some(Binding::Button(9))).unwrap();
        assert!(!map.has_menu_combo());
        map.set(Control::Select, Some(Binding::Button(8))).unwrap();
        assert!(map.has_menu_combo());
    }

    #[test]
    fn each_binding_gives_its_value_from_a_raw_state() {
        let mut state = RawState::new(RawReads {
            buttons: 4,
            hats: 1,
            axes: 3,
        });
        state.apply(crate::RawInput::JoyButton {
            index: 2,
            pressed: true,
        });
        state.apply(crate::RawInput::JoyHat {
            index: 0,
            hat: HatState(HatState::UP | HatState::LEFT),
        });
        state.apply(crate::RawInput::JoyAxis {
            index: 0,
            value: -32_768,
        });
        state.apply(crate::RawInput::JoyAxis { index: 2, value: 1 });
        assert_eq!(Binding::Button(2).value(&state), 1);
        assert_eq!(Binding::Button(1).value(&state), 0);
        let hat = |direction| Binding::Hat {
            index: 0,
            direction,
        };
        assert_eq!(hat(HatDirection::Up).value(&state), 1);
        assert_eq!(hat(HatDirection::Left).value(&state), 1);
        assert_eq!(hat(HatDirection::Down).value(&state), 0);
        let half = |index, positive, full| Binding::HalfAxis {
            index,
            positive,
            full,
        };
        assert_eq!(half(0, false, false).value(&state), 1);
        assert_eq!(half(0, true, false).value(&state), 0);
        assert_eq!(half(2, true, true).value(&state), 1, "past the middle");
        assert_eq!(half(2, true, false).value(&state), 0);
        let stick = |inverted| Binding::Stick { index: 0, inverted };
        assert_eq!(stick(false).value(&state), -32_767);
        assert_eq!(stick(true).value(&state), 32_767);
        assert_eq!(
            half(5, true, true).value(&state),
            0,
            "an axis the state does not hold is not down"
        );
    }

    #[test]
    fn a_pair_is_an_axis_of_two_digital_inputs() {
        let pair = Binding::parse("b1,b3").unwrap();
        let mut map = PlayerMap::new();
        assert!(map.set(Control::A, Some(pair)).is_err());
        map.set(Control::LeftX, Some(pair)).unwrap();
        assert_eq!(map.reads().buttons, 4);
        let mut state = RawState::new(map.reads());
        let mut value = |index, pressed| {
            state.apply(crate::RawInput::JoyButton { index, pressed });
            pair.value(&state)
        };
        assert_eq!(value(1, true), -i16::MAX);
        assert_eq!(value(3, true), 0, "both ends are the centre");
        assert_eq!(value(1, false), i16::MAX);
        assert_eq!(value(3, false), 0);
        let counts = |buttons| JoystickCounts {
            buttons,
            hats: 0,
            axes: 0,
        };
        assert_eq!(map.fitted(counts(4)), (map, 0));
        assert_eq!(
            map.fitted(counts(3)),
            (PlayerMap::new(), 1),
            "half a pair is no axis"
        );
        assert!(matches!(
            Binding::parse("b1,b32"),
            Err(BindingError::IndexTooHigh { index: 32, .. })
        ));
    }

    fn b(text: &str) -> Binding {
        Binding::parse(text).unwrap()
    }

    fn map(pairs: &[(Control, &str)]) -> PlayerMap {
        let mut map = PlayerMap::new();
        for (control, text) in pairs {
            map.set(*control, Some(b(text))).unwrap();
        }
        map
    }

    #[test]
    fn an_input_that_has_a_letter_is_refused_for_a_second_one() {
        use Control::*;
        let map = map(&[
            (A, "b2"),
            (Up, "a1-"),
            (Left, "h0left"),
            (LeftY, "a1"),
            (L2, "a4+full"),
            (RightX, "b6,b7"),
        ]);
        let rows: [(Control, &str, &[Control]); 15] = [
            (B, "b2", &[A]),
            (A, "b2", &[]),
            (B, "b9", &[]),
            (B, "a1-", &[Up, LeftY]),
            (B, "a1+", &[LeftY]),
            (Down, "a1+", &[]),
            (Down, "a1-", &[Up]),
            (RightY, "-a1", &[Up, LeftY]),
            (LeftX, "a1", &[Up, LeftY]),
            (RightY, "a2", &[]),
            (B, "h0left", &[Left]),
            (LeftX, "h0left,h0right", &[Left]),
            (R2, "a4-", &[L2]),
            (B, "b7", &[RightX]),
            (RightY, "b2,b7", &[A, RightX]),
        ];
        for (control, text, taken) in rows {
            let shared: Vec<_> = map.shared_with(control, b(text)).collect();
            assert_eq!(shared, taken, "{control:?} {text}");
            let mut changed = map;
            let result = changed.set(control, Some(b(text)));
            match taken.first() {
                None => assert_eq!(result, Ok(()), "{control:?} {text}"),
                Some(other) => {
                    let taken = BindingError::InputTaken {
                        control,
                        other: *other,
                        binding: text.to_owned(),
                    };
                    assert_eq!(result, Err(taken));
                    assert_eq!(changed, map, "nothing changed");
                }
            }
        }
        let error = map.clone().set(B, Some(b("b2"))).unwrap_err();
        assert_eq!(
            error.to_string(),
            "b2 drives A already, so it cannot drive B too"
        );
    }

    #[test]
    fn a_swap_gives_the_old_input_to_the_control_that_loses_its_own() {
        use Control::*;
        let map = map(&[
            (A, "b2"),
            (R, "b5"),
            (L, "b4"),
            (Up, "a1-"),
            (Down, "a1+"),
            (LeftX, "a0"),
            (RightX, "b6,b7"),
        ]);
        type Row<'a> = (Control, &'a str, &'a [(Control, Option<&'a str>)]);
        let rows: [Row<'_>; 7] = [
            (R, "b4", &[(R, Some("b4")), (L, Some("b5"))]),
            (R, "b9", &[(R, Some("b9")), (L, Some("b4"))]),
            (X, "b2", &[(X, Some("b2")), (A, None)]),
            // A stick and a button cannot trade.
            (R, "b6", &[(R, Some("b6")), (RightX, None)]),
            (
                LeftX,
                "a1",
                &[(LeftX, Some("a1")), (Up, None), (Down, None)],
            ),
            // One old input goes to one control.
            (Y, "b5", &[(Y, Some("b5")), (R, None)]),
            (
                RightX,
                "b4,b5",
                &[(RightX, Some("b4,b5")), (L, None), (R, None)],
            ),
        ];
        for (control, text, expected) in rows {
            let swapped = map.swapped(control, b(text)).unwrap();
            for (control, text) in expected {
                assert_eq!(swapped.get(*control), text.map(b), "{control:?}");
            }
        }
        assert!(map.swapped(A, b("a0")).is_err(), "a stick is no button");
    }

    #[test]
    fn a_left_stick_that_moves_against_the_d_pad_is_a_menu_gap() {
        use Control::*;
        let whole = [
            (Up, "a1-"),
            (Down, "a1+"),
            (Left, "a0-"),
            (Right, "a0+"),
            (A, "b1"),
            (B, "b0"),
            (X, "b2"),
        ];
        type Row<'a> = (&'a [(Control, &'a str)], &'a [Control]);
        let rows: [Row<'_>; 6] = [
            (&[], &[]),
            (&[(LeftX, "a0"), (LeftY, "a1")], &[]),
            (&[(LeftY, "-a1")], &[Up, Down]),
            (&[(LeftX, "-a0"), (LeftY, "a1")], &[Left, Right]),
            (&[(LeftX, "a2"), (LeftY, "-a3")], &[]),
            (&[(LeftX, "b4,b5")], &[]),
        ];
        for (sticks, gaps) in rows {
            let mut map = map(&whole);
            for (control, text) in sticks {
                map.set(*control, Some(b(text))).unwrap();
            }
            assert_eq!(map.menu_gaps().collect::<Vec<_>>(), gaps, "{sticks:?}");
        }
        // A lever that reads the other way round, and a stick with it.
        let turned = map(&[(Up, "a1+"), (Down, "a1-"), (LeftY, "-a1")]);
        assert!(!turned.menu_gaps().any(|c| c == Up || c == Down));
    }

    #[test]
    fn the_half_axis_boundaries_are_inclusive() {
        assert_eq!(half_axis_value(MAP_AXIS_THRESHOLD, true, false), 1);
        assert_eq!(half_axis_value(MAP_AXIS_THRESHOLD - 1, true, false), 0);
        assert_eq!(half_axis_value(-MAP_AXIS_THRESHOLD, false, false), 1);
        assert_eq!(half_axis_value(-MAP_AXIS_THRESHOLD + 1, false, false), 0);
        assert_eq!(half_axis_value(-32_768, true, true), 0, "a trigger at rest");
        assert_eq!(half_axis_value(0, true, true), 1);
        assert_eq!(half_axis_value(32_767, false, true), 0);
        assert_eq!(half_axis_value(0, false, true), 1);
    }

    #[test]
    fn the_travel_of_a_half_axis_agrees_with_its_button() {
        for (positive, full) in [(true, false), (false, false), (true, true), (false, true)] {
            for raw in (i16::MIN..=i16::MAX).step_by(7).chain([0, -1, 1, i16::MAX]) {
                let travel = half_axis_travel(raw, positive, full);
                assert!((0..=i16::MAX).contains(&travel), "{raw}");
                assert_eq!(
                    i16::from(travel >= crate::TRIGGER_THRESHOLD),
                    half_axis_value(raw, positive, full),
                    "{raw} {positive} {full}"
                );
            }
        }
        assert_eq!(
            half_axis_travel(-32_768, true, true),
            0,
            "a trigger at rest"
        );
        assert_eq!(half_axis_travel(32_767, true, true), i16::MAX);
        assert_eq!(half_axis_travel(32_767, false, true), 0);
        assert_eq!(half_axis_travel(-32_768, false, true), i16::MAX);
        assert_eq!(half_axis_travel(-32_768, false, false), i16::MAX);
        assert_eq!(half_axis_travel(-20_000, true, false), 0);
        assert_eq!(half_axis_travel(TRIGGER_DEAD_ZONE, true, false), 0);
        assert_eq!(half_axis_travel(TRIGGER_DEAD_ZONE + 1, true, false), 1_025);
    }

    #[test]
    fn every_control_has_one_key_and_reads_back() {
        for control in MAPPED_CONTROLS {
            let key = control_key(control);
            assert!(!key.is_empty(), "{control:?}");
            assert_eq!(control_of_key(key), Some(control));
        }
        assert_eq!(control_of_key("turbo"), None);
    }
}
