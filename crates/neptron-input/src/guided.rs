//! The guided mapping: the player presses the controls of a pad in turn,
//! by its kind, or the new input of one control, and the result is a map
//! of the player.
//!
//! The rules are pure. The input is the whole raw state of the pad in each
//! frame and the time of the frame; the output is the prompt and, at the
//! end, the map.

use neptron_types::Control;

use crate::kind::ControllerKind;
use crate::player_map::{Binding, Digital, HatDirection, MAP_AXIS_THRESHOLD, PlayerMap, is_axis};
use crate::raw_state::{MAX_RAW_AXES, MAX_RAW_HATS, RawState};

/// How long an input of the pad must stay down to skip a step, in
/// nanoseconds. A shorter press records the input.
pub const MAP_SKIP_HOLD_NS: u64 = 2_000_000_000;

/// How long an input of the pad must stay down to skip the step and every
/// step after it, in nanoseconds, counted from its press. Past
/// [`MAP_SKIP_HOLD_NS`] the step is skipped; a hold to this time skips
/// the rest too, for a pad with few controls.
pub const MAP_SKIP_REST_HOLD_NS: u64 = 5_000_000_000;

/// How long the pad may give no press and no release before the mapping
/// ends with no change, in nanoseconds.
pub const MAP_IDLE_TIMEOUT_NS: u64 = 15_000_000_000;

/// The longest time of one guided mapping, in nanoseconds. Past it the
/// mapping ends with no change, also while the pad gives input, so the
/// flow always ends. Twenty steps take far less.
pub const MAP_TOTAL_TIMEOUT_NS: u64 = 300_000_000_000;

/// How long the pad may stay pressed between two steps, in nanoseconds,
/// before the prompt asks the player to release every control.
pub const MAP_RELEASE_HINT_NS: u64 = 1_000_000_000;

/// The travel from the centre, in axis units, under which an axis that
/// counts as a press is released: below [`MAP_AXIS_THRESHOLD`], so an
/// axis that shakes around the threshold gives one press, not many. An
/// axis that rests at one end is released when it is back in the quarter
/// of its travel next to its rest.
pub const MAP_AXIS_RELEASE: i16 = 8_192;

/// The steps of the kind [`ControllerKind::Other`]: every control, with no
/// place to follow.
const OTHER_STEPS: [Control; 20] = [
    Control::Up,
    Control::Down,
    Control::Left,
    Control::Right,
    Control::A,
    Control::B,
    Control::X,
    Control::Y,
    Control::L,
    Control::R,
    Control::L2,
    Control::R2,
    Control::L3,
    Control::R3,
    Control::Start,
    Control::Select,
    Control::LeftX,
    Control::LeftY,
    Control::RightX,
    Control::RightY,
];

const GAMEPAD_STEPS: [Control; 18] = [
    Control::Up,
    Control::Right,
    Control::B,
    Control::A,
    Control::Y,
    Control::X,
    Control::L,
    Control::R,
    Control::L2,
    Control::R2,
    Control::Start,
    Control::Select,
    Control::LeftX,
    Control::LeftY,
    Control::L3,
    Control::RightX,
    Control::RightY,
    Control::R3,
];

const PAD6_STEPS: [Control; 12] = [
    Control::Up,
    Control::Right,
    Control::Y,
    Control::X,
    Control::L,
    Control::B,
    Control::A,
    Control::R,
    Control::Start,
    Control::Select,
    Control::L2,
    Control::R2,
];

const STICK6_STEPS: [Control; 10] = [
    Control::Up,
    Control::Right,
    Control::Y,
    Control::X,
    Control::L,
    Control::B,
    Control::A,
    Control::R,
    Control::Start,
    Control::Select,
];

const STICK8_STEPS: [Control; 12] = [
    Control::Up,
    Control::Right,
    Control::Y,
    Control::X,
    Control::R,
    Control::L,
    Control::B,
    Control::A,
    Control::R2,
    Control::L2,
    Control::Start,
    Control::Select,
];

/// The controls that a guided mapping of `kind` asks for, in order. A
/// stick step asks for a move right (X) or down (Y). A kind with a lever
/// or a D-pad asks for Up and Right alone: Down and Left follow from them,
/// or get a step when Up or Right is no hat and no half axis.
pub fn guided_steps(kind: ControllerKind) -> &'static [Control] {
    match kind {
        ControllerKind::Gamepad => &GAMEPAD_STEPS,
        ControllerKind::Pad6 => &PAD6_STEPS,
        ControllerKind::Stick6 => &STICK6_STEPS,
        ControllerKind::Stick8 => &STICK8_STEPS,
        ControllerKind::Other => &OTHER_STEPS,
    }
}

/// A guided mapping of one pad: every control of its kind, the controls
/// that a map lacks for the menus, or one control.
#[derive(Debug, Clone)]
pub struct GuidedMapping {
    steps: Vec<Control>,
    step: usize,
    map: PlayerMap,
    /// Down and Left follow from Up and Right.
    derives: bool,
    /// The change of one control: any input is taken, and a hold leaves
    /// the control with no input.
    single: bool,
    /// The first half of an axis control that gets two digital inputs.
    minus: Option<Digital>,
    /// The rest of each axis, from the first raw state.
    rests: Option<[Rest; MAX_RAW_AXES as usize]>,
    phase: Phase,
    /// The presses of the last frame, to tell a press or a release.
    last: Option<Presses>,
    /// The time of the last press or release, or of the start.
    last_change_ns: Option<u64>,
    /// The time of the first raw state.
    started_ns: Option<u64>,
    /// Since when the mapping waits for a neutral pad.
    waiting_since_ns: Option<u64>,
    note: Option<GuidedNote>,
}

/// What the guided mapping shows now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Guided {
    /// The prompt of a step.
    Prompt(Prompt),
    /// Every step is done: the map, with no binding for a skipped step.
    Done(PlayerMap),
    /// The pad gave no press and no release for [`MAP_IDLE_TIMEOUT_NS`].
    TimedOut,
}

/// The prompt of one step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Prompt {
    /// The step, from 0.
    pub step: usize,
    /// The number of steps. It grows when Up or Right is a button, which
    /// gives no opposite direction.
    pub steps: usize,
    /// The control to press. In a guided mapping an axis control asks for
    /// a move of a stick right (X) or down (Y).
    pub control: Control,
    /// The end of an axis control that the change of one control asks for,
    /// else `None`.
    pub end: Option<AxisEnd>,
    /// What happened at the last input, if it needs saying.
    pub note: Option<GuidedNote>,
    /// The time left before the timeout, in nanoseconds.
    pub remaining_ns: u64,
    /// True while an input is held: past [`MAP_SKIP_HOLD_NS`] the step is
    /// skipped.
    pub holding: bool,
    /// True when the step waits for a neutral pad for
    /// [`MAP_RELEASE_HINT_NS`] or more: an input of the pad is still held.
    pub release: bool,
}

/// One end of an axis control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxisEnd {
    /// Left or up.
    Minus,
    /// Right or down.
    Plus,
}

/// What the screen says about the last input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuidedNote {
    /// The input drives this other control already, so the step does not
    /// take it.
    Taken(Control),
    /// A button in a stick step: only a stick move counts there.
    NeedsStick,
    /// The step before was skipped by a hold.
    Skipped(Control),
    /// The input is the other end of the same axis control already.
    SameInput,
}

/// The rest of an axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Rest {
    #[default]
    Centre,
    Low,
    High,
}

/// One input of a pad that can be active.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Press {
    Button(u8),
    Hat(u8, HatDirection),
    Axis { index: u8, positive: bool },
}

/// The active inputs of one raw state, as bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Presses {
    buttons: u32,
    hats: [u8; MAX_RAW_HATS as usize],
    /// Two bits per axis: the negative and the positive side.
    axes: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// The pad must be neutral before the step takes an input.
    Neutral,
    Ready,
    Held {
        press: Press,
        since_ns: u64,
    },
    /// The press that skipped the step before is still down: held to
    /// [`MAP_SKIP_REST_HOLD_NS`], it skips the rest.
    Skipped {
        press: Press,
        since_ns: u64,
    },
    Done,
    TimedOut,
}

impl GuidedMapping {
    /// A mapping of every control of `kind`, from an empty map. The first
    /// raw state that it reads gives the rest of each axis, and the pad
    /// must be neutral before the first step takes an input.
    pub fn new(kind: ControllerKind) -> Self {
        Self::with(guided_steps(kind).to_vec(), PlayerMap::new(), kind)
    }

    /// A mapping of only the controls that `map` lacks to drive the menus
    /// ([`PlayerMap::menu_gaps`]), in the order of `kind`. Every other
    /// control keeps its input. With nothing missing it is done at once.
    pub fn missing(kind: ControllerKind, map: PlayerMap) -> Self {
        let mut steps = guided_steps(kind).to_vec();
        if let Some(right) = steps.iter().position(|c| *c == Control::Right)
            && kind != ControllerKind::Other
        {
            steps.splice(right + 1..right + 1, [Control::Down, Control::Left]);
        }
        let gaps: Vec<Control> = map.menu_gaps().collect();
        steps.retain(|c| gaps.contains(c));
        let mut kept = map;
        for control in gaps {
            // Every control takes no binding, so `set` cannot refuse it.
            let _ = kept.set(control, None);
        }
        Self::with(steps, kept, kind)
    }

    /// The change of the input of `control` in `map`. Any input is taken,
    /// also one that drives another control: the map at the end is
    /// [`PlayerMap::swapped`]. A hold of [`MAP_SKIP_HOLD_NS`] leaves the control with no
    /// input. An axis control takes the move of an axis, or two digital
    /// inputs one after the other.
    pub fn single(control: Control, map: PlayerMap) -> Self {
        Self {
            single: true,
            ..Self::with(vec![control], map, ControllerKind::Other)
        }
    }

    fn with(steps: Vec<Control>, map: PlayerMap, kind: ControllerKind) -> Self {
        let done = steps.is_empty();
        Self {
            steps,
            step: 0,
            map,
            derives: kind != ControllerKind::Other,
            single: false,
            minus: None,
            rests: None,
            phase: if done { Phase::Done } else { Phase::Neutral },
            last: None,
            last_change_ns: None,
            started_ns: None,
            waiting_since_ns: None,
            note: None,
        }
    }

    /// Reads the raw state of the pad at `now_ns`, and gives what to show.
    pub fn update(&mut self, state: &RawState, now_ns: u64) -> Guided {
        let rests = *self.rests.get_or_insert_with(|| rests_of(state));
        let started = *self.started_ns.get_or_insert(now_ns);
        let presses = presses(state, &rests, &self.last.unwrap_or_default());
        if self.last != Some(presses) {
            self.last = Some(presses);
            self.last_change_ns = Some(now_ns);
        }
        let since = now_ns.saturating_sub(self.last_change_ns.unwrap_or(now_ns));
        let left = MAP_IDLE_TIMEOUT_NS
            .saturating_sub(since)
            .min(MAP_TOTAL_TIMEOUT_NS.saturating_sub(now_ns.saturating_sub(started)));
        if matches!(
            self.phase,
            Phase::Neutral | Phase::Ready | Phase::Held { .. } | Phase::Skipped { .. }
        ) && left == 0
        {
            self.phase = Phase::TimedOut;
        }
        match self.phase {
            Phase::Neutral => {
                if presses == Presses::default() {
                    self.phase = Phase::Ready;
                }
            }
            Phase::Ready => {
                if let Some(press) = first_press(&presses, state) {
                    self.phase = Phase::Held {
                        press,
                        since_ns: now_ns,
                    };
                }
            }
            Phase::Held { press, since_ns } => {
                if presses.has(press) {
                    if now_ns.saturating_sub(since_ns) >= MAP_SKIP_HOLD_NS {
                        self.skip(press, since_ns);
                    }
                } else {
                    self.take(press, &rests);
                }
            }
            Phase::Skipped { press, since_ns } => {
                if !presses.has(press) {
                    self.phase = Phase::Neutral;
                } else if now_ns.saturating_sub(since_ns) >= MAP_SKIP_REST_HOLD_NS {
                    self.step = self.steps.len();
                    self.phase = Phase::Done;
                }
            }
            Phase::Done | Phase::TimedOut => {}
        }
        // A step that ends on a release can be neutral in the same frame.
        if self.phase == Phase::Neutral && presses == Presses::default() {
            self.phase = Phase::Ready;
        }
        if self.phase == Phase::Neutral {
            self.waiting_since_ns.get_or_insert(now_ns);
        } else {
            self.waiting_since_ns = None;
        }
        let release = self
            .waiting_since_ns
            .is_some_and(|since| now_ns.saturating_sub(since) >= MAP_RELEASE_HINT_NS);
        self.view(left, release)
    }

    /// The map so far.
    pub fn map(&self) -> &PlayerMap {
        &self.map
    }

    /// True when the last raw state read had no input active: no button,
    /// no hat direction and every axis at its rest. It stays current
    /// after the mapping is done, so the caller can wait for a neutral
    /// pad before the new map reads it.
    pub fn neutral(&self) -> bool {
        self.last == Some(Presses::default())
    }

    /// What to show, with `left` nanoseconds before the timeout.
    fn view(&self, left: u64, release: bool) -> Guided {
        match (self.phase, self.steps.get(self.step)) {
            (Phase::TimedOut, _) => Guided::TimedOut,
            (Phase::Done, _) | (_, None) => Guided::Done(self.map),
            (phase, Some(control)) => Guided::Prompt(Prompt {
                step: self.step,
                steps: self.steps.len(),
                control: *control,
                end: self.end(*control),
                note: self.note,
                remaining_ns: left,
                holding: matches!(phase, Phase::Held { .. } | Phase::Skipped { .. }),
                release,
            }),
        }
    }

    /// The end of the axis `control` that the change of one control asks
    /// for.
    fn end(&self, control: Control) -> Option<AxisEnd> {
        (self.single && is_axis(control)).then_some(match self.minus {
            None => AxisEnd::Minus,
            Some(_) => AxisEnd::Plus,
        })
    }

    /// Skips the step of `press`, held since `since_ns`. The next step
    /// waits for its release, or for the hold that skips the rest.
    fn skip(&mut self, press: Press, since_ns: u64) {
        let Some(control) = self.steps.get(self.step).copied() else {
            return;
        };
        if self.single {
            // Every control takes no binding, so `set` cannot refuse it.
            let _ = self.map.set(control, None);
        }
        self.note = Some(GuidedNote::Skipped(control));
        self.follow_direction(control);
        self.next();
        if self.phase == Phase::Neutral {
            self.phase = Phase::Skipped { press, since_ns };
        }
    }

    /// Records the press that was released before the skip hold, or
    /// refuses it with a note.
    fn take(&mut self, press: Press, rests: &[Rest; MAX_RAW_AXES as usize]) {
        self.phase = Phase::Neutral;
        let Some(control) = self.steps.get(self.step).copied() else {
            return;
        };
        let binding = match self.end(control) {
            Some(end) => match self.end_binding(end, press, rests) {
                Some(binding) => binding,
                None => return,
            },
            None => match binding_for(control, press, rests) {
                Some(binding) => binding,
                None => {
                    self.note = Some(GuidedNote::NeedsStick);
                    return;
                }
            },
        };
        if self.single {
            // The binding fits the control and has an index of a raw
            // state, so the swap cannot refuse it.
            if let Ok(map) = self.map.swapped(control, binding) {
                self.map = map;
                self.note = None;
                self.next();
            }
            return;
        }
        if let Some(map) = self.with_input(control, binding) {
            self.map = map;
            self.note = None;
            self.follow_direction(control);
            self.next();
        } else {
            let pressed = digital_of(press, rests).into();
            let other = self.holder(control, pressed, binding);
            self.note = other.map(GuidedNote::Taken);
        }
    }

    /// The map with `binding` on `control`, or `None` when its input has a
    /// letter, or when it moves the left stick against the D-pad.
    fn with_input(&self, control: Control, binding: Binding) -> Option<PlayerMap> {
        let opposed = |map: &PlayerMap| map.menu_gaps().filter(|c| map.get(*c).is_some()).count();
        let mut map = self.map;
        map.set(control, Some(binding)).ok()?;
        (opposed(&map) <= opposed(&self.map)).then_some(map)
    }

    /// The control that has the input `pressed`. `binding`, what the input
    /// gives `control`, can also read the other side of its axis.
    fn holder(&self, control: Control, pressed: Binding, binding: Binding) -> Option<Control> {
        [pressed, binding].into_iter().find_map(|input| {
            self.map
                .bindings()
                .find(|(other, existing)| *other != control && existing.overlaps(&input))
                .map(|(other, _)| other)
        })
    }

    /// The binding of an axis control from the press for `end`: an axis
    /// that rests at the centre is the whole control. A digital input is
    /// one end: `None` until both are known.
    fn end_binding(
        &mut self,
        end: AxisEnd,
        press: Press,
        rests: &[Rest; MAX_RAW_AXES as usize],
    ) -> Option<Binding> {
        if let Press::Axis { index, positive } = press
            && rest_of(rests, index) == Rest::Centre
        {
            return Some(Binding::Stick {
                index,
                inverted: positive == (end == AxisEnd::Minus),
            });
        }
        let digital = digital_of(press, rests);
        let Some(minus) = self.minus else {
            self.minus = Some(digital);
            self.note = None;
            return None;
        };
        if minus == digital {
            self.note = Some(GuidedNote::SameInput);
            return None;
        }
        Some(Binding::Pair {
            minus,
            plus: digital,
        })
    }

    /// After the step of Up or Right: gives the opposite direction the
    /// other side of the same hat or axis, or asks for it.
    fn follow_direction(&mut self, control: Control) {
        let opposite = match control {
            Control::Up => Control::Down,
            Control::Right => Control::Left,
            _ => return,
        };
        if !self.derives || self.map.get(opposite).is_some() {
            return;
        }
        let pending = self
            .steps
            .iter()
            .skip(self.step + 1)
            .position(|c| *c == opposite)
            .map(|at| self.step + 1 + at);
        // The other side of the hat or the axis can have a letter: then
        // the step asks.
        let derived = self
            .map
            .get(control)
            .and_then(opposite_of)
            .and_then(|binding| self.with_input(opposite, binding));
        match (derived, pending) {
            (Some(map), _) => {
                self.map = map;
                if let Some(at) = pending {
                    self.steps.remove(at);
                }
            }
            (None, Some(_)) => {}
            (None, None) => {
                let directions = [Control::Right, Control::Down];
                let at = (self.step + 1..self.steps.len())
                    .find(|i| self.steps.get(*i).is_none_or(|c| !directions.contains(c)))
                    .unwrap_or(self.steps.len());
                self.steps.insert(at, opposite);
            }
        }
    }

    fn next(&mut self) {
        self.step += 1;
        self.phase = if self.step >= self.steps.len() {
            Phase::Done
        } else {
            Phase::Neutral
        };
    }
}

/// The other side of the hat or the axis of a direction, or `None` for a
/// button and for an axis that rests at one end.
fn opposite_of(binding: Binding) -> Option<Binding> {
    match binding {
        Binding::Hat { index, direction } => Some(Binding::Hat {
            index,
            direction: match direction {
                HatDirection::Up => HatDirection::Down,
                HatDirection::Down => HatDirection::Up,
                HatDirection::Left => HatDirection::Right,
                HatDirection::Right => HatDirection::Left,
            },
        }),
        Binding::HalfAxis {
            index,
            positive,
            full: false,
        } => Some(Binding::HalfAxis {
            index,
            positive: !positive,
            full: false,
        }),
        _ => None,
    }
}

impl Presses {
    fn has(&self, press: Press) -> bool {
        match press {
            Press::Button(index) => self.buttons & (1 << index) != 0,
            Press::Hat(index, direction) => self
                .hats
                .get(usize::from(index))
                .is_some_and(|bits| bits & direction.bit() != 0),
            Press::Axis { index, positive } => self.axes & axis_bit(index, positive) != 0,
        }
    }
}

fn axis_bit(index: u8, positive: bool) -> u16 {
    1 << (2 * u16::from(index) + u16::from(positive))
}

fn rests_of(state: &RawState) -> [Rest; MAX_RAW_AXES as usize] {
    let mut rests = [Rest::Centre; MAX_RAW_AXES as usize];
    for (index, rest) in (0..).zip(&mut rests) {
        let value = state.axis(index);
        *rest = if value <= -MAP_AXIS_THRESHOLD {
            Rest::Low
        } else if value >= MAP_AXIS_THRESHOLD {
            Rest::High
        } else {
            Rest::Centre
        };
    }
    rests
}

/// The active inputs of `state`. An axis that was active in `last` stays
/// active until it is back past [`MAP_AXIS_RELEASE`].
fn presses(state: &RawState, rests: &[Rest; MAX_RAW_AXES as usize], last: &Presses) -> Presses {
    let counts = state.counts();
    let mut presses = Presses::default();
    for index in 0..counts.buttons {
        if state.button(index) {
            presses.buttons |= 1 << index;
        }
    }
    for (index, slot) in (0..counts.hats).zip(&mut presses.hats) {
        *slot = state.hat(index).0;
    }
    for (index, rest) in (0..counts.axes).zip(rests) {
        let value = state.axis(index);
        let held = |positive| last.axes & axis_bit(index, positive) != 0;
        let (negative, positive) = match rest {
            Rest::Centre => (
                value <= -MAP_AXIS_THRESHOLD || (held(false) && value < -MAP_AXIS_RELEASE),
                value >= MAP_AXIS_THRESHOLD || (held(true) && value > MAP_AXIS_RELEASE),
            ),
            Rest::Low => (
                false,
                value >= 0 || (held(true) && value > -MAP_AXIS_THRESHOLD),
            ),
            Rest::High => (
                value <= 0 || (held(false) && value < MAP_AXIS_THRESHOLD),
                false,
            ),
        };
        if negative {
            presses.axes |= axis_bit(index, false);
        }
        if positive {
            presses.axes |= axis_bit(index, true);
        }
    }
    presses
}

/// The first active input, in this order: buttons, hats, axes, each by
/// index.
fn first_press(presses: &Presses, state: &RawState) -> Option<Press> {
    let counts = state.counts();
    let buttons = (0..counts.buttons).map(Press::Button);
    let hats = (0..counts.hats)
        .flat_map(|index| HatDirection::ALL.map(|direction| Press::Hat(index, direction)));
    let axes = (0..counts.axes)
        .flat_map(|index| [false, true].map(|positive| Press::Axis { index, positive }));
    buttons
        .chain(hats)
        .chain(axes)
        .find(|press| presses.has(*press))
}

/// The binding that `press` gives `control`, or `None` when it cannot
/// drive it: a stick step takes only an axis that rests at the centre.
fn binding_for(
    control: Control,
    press: Press,
    rests: &[Rest; MAX_RAW_AXES as usize],
) -> Option<Binding> {
    if is_axis(control) {
        return match press {
            Press::Axis { index, positive } if rest_of(rests, index) == Rest::Centre => {
                Some(Binding::Stick {
                    index,
                    inverted: !positive,
                })
            }
            _ => None,
        };
    }
    Some(digital_of(press, rests).into())
}

fn rest_of(rests: &[Rest; MAX_RAW_AXES as usize], index: u8) -> Rest {
    rests.get(usize::from(index)).copied().unwrap_or_default()
}

/// `press` as a digital input.
fn digital_of(press: Press, rests: &[Rest; MAX_RAW_AXES as usize]) -> Digital {
    match press {
        Press::Button(index) => Digital::Button(index),
        Press::Hat(index, direction) => Digital::Hat { index, direction },
        Press::Axis { index, positive } => Digital::HalfAxis {
            index,
            positive,
            full: rest_of(rests, index) != Rest::Centre,
        },
    }
}

#[cfg(test)]
mod tests;
