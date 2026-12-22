//! The navigation of the menus: RetroPad buttons to UI actions, with key
//! repeat for the directions.

use neptron_input::{GAMEPAD_DEVICE_BASE, KEYBOARD_DEVICE_BASE, StickDpad};
use neptron_types::{Control, InputEvent};
use neptron_ui::UiAction;

/// The time a direction is held before it repeats, in nanoseconds. It is
/// below the 60 quiet frames that the confirm dialog waits for at 120 Hz
/// (500 ms), as OP-048 asks.
pub const REPEAT_DELAY_NS: u64 = 400_000_000;

/// The time between two repeats of a held direction, in nanoseconds.
pub const REPEAT_INTERVAL_NS: u64 = 66_000_000;

/// The controls the navigator follows at once. A press beyond it is
/// ignored until a control is released.
const HELD_MAX: usize = 32;

/// The menu action of a RetroPad control: the D-pad moves, A accepts, B
/// goes back, X is the menu button, and L and R make the picture of the
/// picture position screen narrower and wider. Start and Select are left out:
/// together they are the quick menu and the blind recovery hold.
pub fn action_of(control: Control) -> Option<UiAction> {
    match control {
        Control::Up => Some(UiAction::Up),
        Control::Down => Some(UiAction::Down),
        Control::Left => Some(UiAction::Left),
        Control::Right => Some(UiAction::Right),
        Control::A => Some(UiAction::Accept),
        Control::B => Some(UiAction::Back),
        Control::X => Some(UiAction::Menu),
        Control::L => Some(UiAction::Narrower),
        Control::R => Some(UiAction::Wider),
        _ => None,
    }
}

/// Turns the input events of each frame into UI actions.
///
/// A press gives its action once. A held direction repeats after
/// [`REPEAT_DELAY_NS`], then every [`REPEAT_INTERVAL_NS`], at most once per
/// frame. [`Navigator::hold_back`] stops every repeat and ignores the
/// controls held at that moment until their release (OP-048): a key held
/// when a confirmation appears never reaches it.
///
/// The left stick of each device moves as the D-pad (OP-125): its
/// directions ([`StickDpad`]) are held as D-pad presses of their own, so a
/// stick and a D-pad held together do not release each other. One axis can
/// be both, so a direction that both hold gives one action and one repeat.
///
/// [`Navigator::mute`] takes the actions from one device: the controller
/// under test, whose buttons are test inputs. What it holds when the mute
/// ends gives no action until its release, control by control, so a button
/// that is stuck does not block the others.
#[derive(Debug, Clone, Default)]
pub struct Navigator {
    held: Vec<Held>,
    sticks: Vec<Stick>,
    muted: Option<u32>,
    /// The device whose mute ended or moved since the last update: the
    /// events of that frame still belong to the mute.
    was_muted: Option<u32>,
    /// The presses of the pads in the next update are inputs held since
    /// before.
    remapped: bool,
}

/// The bit that marks the directions of a left stick in [`Held`]: device
/// ids are far below it.
const STICK_DEVICE_BIT: u32 = 1 << 31;

/// The left stick of one device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stick {
    device: u32,
    x: i16,
    y: i16,
    dpad: StickDpad,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Held {
    device: u32,
    control: Control,
    next_repeat_ns: u64,
    ignored: bool,
}

impl Navigator {
    /// A navigator with no control held.
    pub fn new() -> Self {
        Self {
            held: Vec::with_capacity(HELD_MAX),
            sticks: Vec::with_capacity(HELD_MAX),
            muted: None,
            was_muted: None,
            remapped: false,
        }
    }

    /// Takes the events of one frame at `now_ns` and appends the actions.
    pub fn update(&mut self, events: &[InputEvent], now_ns: u64, out: &mut Vec<UiAction>) {
        for event in events {
            match event.control {
                Control::LeftX | Control::LeftY => self.stick(event, now_ns, out),
                _ => self.press(event, now_ns, out),
            }
        }
        self.was_muted = None;
        self.remapped = false;
        self.repeat(now_ns, out);
    }

    /// Takes the actions from `device` from now on, or from no device with
    /// `None`. The navigator still follows what the device holds: a control
    /// held now, or pressed while the mute lasts, gives no action until it
    /// is released and pressed again.
    pub fn mute(&mut self, device: Option<u32>) {
        self.was_muted = self.muted.filter(|old| Some(*old) != device);
        self.muted = device;
        for held in &mut self.held {
            held.ignored |= Some(held.device & !STICK_DEVICE_BIT) == device;
        }
    }

    /// The events of the next update come after a change of the map of a
    /// pad, or after the end of its capture: a button that the player holds
    /// through it comes as a new press, with another letter. The presses of
    /// the pads in that update give no action until their release. A
    /// keyboard has no map, so it is not affected.
    pub fn remapped(&mut self) {
        self.remapped = true;
    }

    /// Stops every repeat and ignores every control held now until it is
    /// released.
    pub fn hold_back(&mut self) {
        for held in &mut self.held {
            held.ignored = true;
        }
    }

    /// Follows a move of a left stick: each direction that changes is a
    /// press or a release of its own.
    fn stick(&mut self, event: &InputEvent, now_ns: u64, out: &mut Vec<UiAction>) {
        let at = self.sticks.iter().position(|s| s.device == event.device);
        let index = match at {
            Some(i) => i,
            None if event.value != 0 && self.sticks.len() < HELD_MAX => {
                self.sticks.push(Stick {
                    device: event.device,
                    x: 0,
                    y: 0,
                    dpad: StickDpad::new(),
                });
                self.sticks.len() - 1
            }
            None => return,
        };
        let stick = &mut self.sticks[index];
        if event.control == Control::LeftX {
            stick.x = event.value;
        } else {
            stick.y = event.value;
        }
        let before = stick.dpad.directions();
        let after = stick.dpad.update(stick.x, stick.y);
        let device = stick.device | STICK_DEVICE_BIT;
        if stick.x == 0 && stick.y == 0 && after.iter().all(|(_, down)| !down) {
            self.sticks.swap_remove(index);
        }
        for ((control, was), (_, down)) in before.into_iter().zip(after) {
            if was != down {
                let value = i16::from(down);
                self.press(
                    &InputEvent {
                        device,
                        control,
                        value,
                    },
                    now_ns,
                    out,
                );
            }
        }
    }

    /// Follows the press or the release of a button.
    fn press(&mut self, event: &InputEvent, now_ns: u64, out: &mut Vec<UiAction>) {
        let Some(action) = action_of(event.control) else {
            return;
        };
        let at = self
            .held
            .iter()
            .position(|h| h.device == event.device && h.control == event.control);
        match (event.value != 0, at) {
            (true, None) if self.held.len() < HELD_MAX => {
                let device = Some(event.device & !STICK_DEVICE_BIT);
                let pads = GAMEPAD_DEVICE_BASE..KEYBOARD_DEVICE_BASE;
                let muted = device == self.muted
                    || device == self.was_muted
                    || (self.remapped && device.is_some_and(|id| pads.contains(&id)));
                let held_too = self.moves_too(self.held.len(), event.device, event.control);
                self.held.push(Held {
                    device: event.device,
                    control: event.control,
                    next_repeat_ns: now_ns.saturating_add(REPEAT_DELAY_NS),
                    ignored: muted,
                });
                if !muted && !held_too {
                    out.push(action);
                }
            }
            (false, Some(i)) => {
                self.held.swap_remove(i);
            }
            _ => {}
        }
    }

    /// Repeats each direction held past its time.
    fn repeat(&mut self, now_ns: u64, out: &mut Vec<UiAction>) {
        for i in 0..self.held.len() {
            let Some(held) = self.held.get(i).copied() else {
                return;
            };
            if held.ignored || !is_direction(held.control) || now_ns < held.next_repeat_ns {
                continue;
            }
            let held_too = self.moves_too(i, held.device, held.control);
            if let Some(slot) = self.held.get_mut(i) {
                slot.next_repeat_ns = now_ns.saturating_add(REPEAT_INTERVAL_NS);
            }
            if let Some(action) = action_of(held.control).filter(|_| !held_too) {
                out.push(action);
            }
        }
    }

    /// True when one of the first `count` held controls moves the same way
    /// as `control` of `device`, from the same pad.
    fn moves_too(&self, count: usize, device: u32, control: Control) -> bool {
        let pad = device & !STICK_DEVICE_BIT;
        is_direction(control)
            && self
                .held
                .iter()
                .take(count)
                .any(|h| !h.ignored && h.control == control && h.device & !STICK_DEVICE_BIT == pad)
    }
}

fn is_direction(control: Control) -> bool {
    matches!(
        control,
        Control::Up | Control::Down | Control::Left | Control::Right
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: u64 = 1_000_000;

    fn event(control: Control, value: i16) -> InputEvent {
        InputEvent {
            device: 0,
            control,
            value,
        }
    }

    fn step(nav: &mut Navigator, events: &[InputEvent], now_ns: u64) -> Vec<UiAction> {
        let mut out = Vec::new();
        nav.update(events, now_ns, &mut out);
        out
    }

    fn of(device: u32, control: Control, value: i16) -> InputEvent {
        InputEvent {
            device,
            control,
            value,
        }
    }

    #[test]
    fn a_button_held_through_a_change_of_its_map_gives_no_action_until_its_release() {
        const PAD: u32 = GAMEPAD_DEVICE_BASE + 1;
        let mut nav = Navigator::new();
        assert_eq!(
            step(&mut nav, &[of(PAD, Control::B, 1)], 0),
            [UiAction::Back]
        );
        nav.remapped();
        let change = [
            of(PAD, Control::B, 0),
            of(PAD, Control::A, 1),
            of(3, Control::Up, 1),
        ];
        assert_eq!(step(&mut nav, &change, MS), [UiAction::Up]);
        assert_eq!(
            step(&mut nav, &[of(PAD, Control::Down, 1)], 2 * MS),
            [UiAction::Down]
        );
        assert_eq!(step(&mut nav, &[of(PAD, Control::A, 0)], 3 * MS), []);
        assert_eq!(
            step(&mut nav, &[of(PAD, Control::A, 1)], 4 * MS),
            [UiAction::Accept]
        );
    }

    #[test]
    fn a_muted_device_gives_no_action_and_another_device_does() {
        let mut nav = Navigator::new();
        nav.mute(Some(7));
        let presses = [
            of(7, Control::A, 1),
            of(7, Control::B, 1),
            of(7, Control::Down, 1),
            of(7, Control::LeftY, i16::MAX),
            of(3, Control::B, 1),
        ];
        assert_eq!(step(&mut nav, &presses, 0), [UiAction::Back]);
        assert!(step(&mut nav, &[], 2_000 * MS).is_empty(), "no repeat");
    }

    #[test]
    fn a_press_held_at_the_mute_gives_its_action_again_after_it() {
        let mut nav = Navigator::new();
        assert_eq!(
            step(&mut nav, &[of(7, Control::A, 1)], 0),
            [UiAction::Accept]
        );
        nav.mute(Some(7));
        assert!(step(&mut nav, &[of(7, Control::A, 0)], MS).is_empty());
        nav.mute(None);
        assert!(step(&mut nav, &[], 2 * MS).is_empty());
        assert_eq!(
            step(&mut nav, &[of(7, Control::A, 1)], 3 * MS),
            [UiAction::Accept]
        );
    }

    #[test]
    fn what_is_held_at_the_end_of_the_mute_acts_only_after_its_release() {
        let mut nav = Navigator::new();
        nav.mute(Some(7));
        let held = [
            of(7, Control::LeftY, i16::MAX),
            of(7, Control::Right, 1),
            of(7, Control::B, 1),
        ];
        assert!(step(&mut nav, &held, 0).is_empty());
        nav.mute(None);
        assert!(step(&mut nav, &[], MS).is_empty());
        // The stick moves on, and no repeat comes from any of them.
        assert!(step(&mut nav, &[of(7, Control::LeftY, 30_000)], 2 * MS).is_empty());
        assert!(step(&mut nav, &[], 5_000 * MS).is_empty(), "no repeat");

        // Another button acts at once: B, still down, blocks nothing.
        assert_eq!(
            step(&mut nav, &[of(7, Control::A, 1)], 5_001 * MS),
            [UiAction::Accept]
        );
        // The centre, then a new push.
        assert!(step(&mut nav, &[of(7, Control::LeftY, 0)], 5_002 * MS).is_empty());
        assert_eq!(
            step(&mut nav, &[of(7, Control::LeftY, i16::MAX)], 5_003 * MS),
            [UiAction::Down]
        );
        assert!(step(&mut nav, &[of(7, Control::B, 0)], 5_004 * MS).is_empty());
        assert_eq!(
            step(&mut nav, &[of(7, Control::B, 1)], 5_005 * MS),
            [UiAction::Back]
        );
    }

    #[test]
    fn the_events_of_the_frame_in_which_the_mute_moves_or_ends_give_no_action() {
        let mut nav = Navigator::new();
        nav.mute(Some(7));
        nav.mute(Some(6));
        let both = [of(7, Control::B, 1), of(6, Control::B, 1)];
        assert!(step(&mut nav, &both, 0).is_empty(), "the pad moved a port");
        let next = [of(7, Control::B, 0), of(7, Control::A, 1)];
        assert_eq!(
            step(&mut nav, &next, MS),
            [UiAction::Accept],
            "the old id is free from the next frame"
        );
        nav.mute(None);
        assert!(step(&mut nav, &[of(6, Control::A, 1)], 2 * MS).is_empty());
    }

    #[test]
    fn buttons_map_to_actions() {
        let mut nav = Navigator::new();
        let presses = [
            event(Control::A, 1),
            event(Control::B, 1),
            event(Control::X, 1),
            event(Control::Start, 1),
            event(Control::Select, 1),
        ];
        assert_eq!(
            step(&mut nav, &presses, 0),
            [UiAction::Accept, UiAction::Back, UiAction::Menu]
        );
        assert!(
            step(&mut nav, &[], 2_000 * MS).is_empty(),
            "buttons do not repeat"
        );
    }

    #[test]
    fn a_held_direction_repeats_after_the_delay() {
        let mut nav = Navigator::new();
        assert_eq!(
            step(&mut nav, &[event(Control::Down, 1)], 0),
            [UiAction::Down]
        );
        assert!(step(&mut nav, &[], 399 * MS).is_empty());
        assert_eq!(step(&mut nav, &[], 400 * MS), [UiAction::Down]);
        assert!(step(&mut nav, &[], 465 * MS).is_empty());
        assert_eq!(step(&mut nav, &[], 466 * MS), [UiAction::Down]);
        assert!(step(&mut nav, &[event(Control::Down, 0)], 600 * MS).is_empty());
        assert!(step(&mut nav, &[], 2_000 * MS).is_empty());
    }

    #[test]
    fn a_held_key_is_ignored_after_a_hold_back_until_its_release() {
        let mut nav = Navigator::new();
        let _ = step(&mut nav, &[event(Control::Right, 1)], 0);
        nav.hold_back();
        assert!(step(&mut nav, &[], 1_000 * MS).is_empty(), "no repeat");
        assert!(
            step(&mut nav, &[event(Control::Right, 1)], 1_100 * MS).is_empty(),
            "a press event of a held key gives nothing"
        );
        let _ = step(&mut nav, &[event(Control::Right, 0)], 1_200 * MS);
        assert_eq!(
            step(&mut nav, &[event(Control::Right, 1)], 1_300 * MS),
            [UiAction::Right],
            "a new press after the release counts"
        );
    }

    #[test]
    fn the_left_stick_moves_as_the_d_pad_and_repeats() {
        let mut nav = Navigator::new();
        assert!(step(&mut nav, &[event(Control::LeftX, 16_383)], 0).is_empty());
        assert_eq!(
            step(&mut nav, &[event(Control::LeftX, 20_000)], 10 * MS),
            [UiAction::Right]
        );
        assert!(
            step(&mut nav, &[event(Control::LeftX, 9_000)], 20 * MS).is_empty(),
            "held above the release limit"
        );
        assert_eq!(
            step(&mut nav, &[], 410 * MS),
            [UiAction::Right],
            "it repeats"
        );
        assert!(step(&mut nav, &[event(Control::LeftX, 0)], 420 * MS).is_empty());
        assert!(step(&mut nav, &[], 2_000 * MS).is_empty(), "released");
        assert_eq!(
            step(&mut nav, &[event(Control::LeftY, -30_000)], 2_100 * MS),
            [UiAction::Up]
        );
        assert!(
            step(&mut nav, &[event(Control::RightY, -30_000)], 2_200 * MS).is_empty(),
            "the right stick moves nothing"
        );
    }

    #[test]
    fn a_stick_and_a_d_pad_held_together_do_not_release_each_other() {
        let mut nav = Navigator::new();
        assert_eq!(
            step(
                &mut nav,
                &[event(Control::Down, 1), event(Control::LeftY, 30_000)],
                0
            ),
            [UiAction::Down],
            "one pad moves once"
        );
        assert_eq!(
            step(&mut nav, &[], 400 * MS),
            [UiAction::Down],
            "and repeats once"
        );
        let _ = step(&mut nav, &[event(Control::LeftY, 0)], 410 * MS);
        assert_eq!(
            step(&mut nav, &[], 470 * MS),
            [UiAction::Down],
            "the D-pad still repeats"
        );
        let _ = step(&mut nav, &[event(Control::LeftY, 30_000)], 480 * MS);
        let _ = step(&mut nav, &[event(Control::Down, 0)], 490 * MS);
        assert_eq!(
            step(&mut nav, &[], 880 * MS),
            [UiAction::Down],
            "the stick repeats when the D-pad is up"
        );
        assert!(step(&mut nav, &[event(Control::LeftY, 0)], 890 * MS).is_empty());
        let _ = step(&mut nav, &[event(Control::Down, 1)], 895 * MS);
        nav.hold_back();
        assert!(step(&mut nav, &[event(Control::LeftY, 30_000)], 900 * MS).len() == 1);
    }

    #[test]
    fn two_devices_hold_their_own_controls() {
        let mut nav = Navigator::new();
        let other = InputEvent {
            device: 1,
            ..event(Control::Up, 1)
        };
        assert_eq!(
            step(&mut nav, &[event(Control::Up, 1), other], 0),
            [UiAction::Up, UiAction::Up]
        );
        let _ = step(&mut nav, &[event(Control::Up, 0)], 10 * MS);
        assert_eq!(
            step(&mut nav, &[], 400 * MS),
            [UiAction::Up],
            "device 1 still holds"
        );
    }
}
