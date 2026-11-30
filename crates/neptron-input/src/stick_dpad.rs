//! The left stick read as the four directions of the D-pad.

use neptron_types::Control;

/// The stick value, in axis units, from which a direction is down.
pub const STICK_DPAD_PRESS: i16 = 16_384;

/// The stick value, in axis units, below which a direction that is down
/// goes up. The gap to [`STICK_DPAD_PRESS`] keeps a stick that shakes at
/// the limit from giving a press in each frame.
pub const STICK_DPAD_RELEASE: i16 = 8_192;

/// The four directions of one stick, with the memory that the gap between
/// [`STICK_DPAD_PRESS`] and [`STICK_DPAD_RELEASE`] needs. Each axis is its
/// own, so a diagonal gives two directions, as a hat does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StickDpad {
    x: Side,
    y: Side,
}

/// The side of one axis whose direction is down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Side {
    #[default]
    None,
    Negative,
    Positive,
}

impl StickDpad {
    /// A stick at rest.
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes the stick at `x` and `y` and gives each direction:
    /// Up, Down, Left and Right, in that order, and whether it is down.
    /// Negative y is up, as in libretro.
    pub fn update(&mut self, x: i16, y: i16) -> [(Control, bool); 4] {
        self.x = self.x.next(x);
        self.y = self.y.next(y);
        self.directions()
    }

    /// Each direction now, in the order of [`StickDpad::update`].
    pub fn directions(&self) -> [(Control, bool); 4] {
        [
            (Control::Up, self.y == Side::Negative),
            (Control::Down, self.y == Side::Positive),
            (Control::Left, self.x == Side::Negative),
            (Control::Right, self.x == Side::Positive),
        ]
    }
}

impl Side {
    fn next(self, value: i16) -> Self {
        let held = match self {
            Self::Positive => value >= STICK_DPAD_RELEASE,
            Self::Negative => value <= -STICK_DPAD_RELEASE,
            Self::None => false,
        };
        if held {
            self
        } else if value >= STICK_DPAD_PRESS {
            Self::Positive
        } else if value <= -STICK_DPAD_PRESS {
            Self::Negative
        } else {
            Self::None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn down(directions: [(Control, bool); 4]) -> Vec<Control> {
        directions
            .iter()
            .filter(|(_, down)| *down)
            .map(|(c, _)| *c)
            .collect()
    }

    #[test]
    fn a_direction_starts_at_the_press_limit_and_ends_below_the_release_limit() {
        let mut stick = StickDpad::new();
        assert!(down(stick.update(STICK_DPAD_PRESS - 1, 0)).is_empty());
        assert_eq!(down(stick.update(STICK_DPAD_PRESS, 0)), [Control::Right]);
        assert_eq!(
            down(stick.update(STICK_DPAD_RELEASE, 0)),
            [Control::Right],
            "held inside the gap"
        );
        assert!(down(stick.update(STICK_DPAD_RELEASE - 1, 0)).is_empty());
        assert!(down(stick.update(STICK_DPAD_RELEASE, 0)).is_empty());
        assert_eq!(down(stick.update(0, -STICK_DPAD_PRESS)), [Control::Up]);
        assert_eq!(down(stick.update(0, -STICK_DPAD_RELEASE)), [Control::Up]);
        assert!(down(stick.update(0, -STICK_DPAD_RELEASE + 1)).is_empty());
    }

    #[test]
    fn a_diagonal_gives_two_directions_and_a_flip_gives_the_other_side() {
        let mut stick = StickDpad::new();
        assert_eq!(
            down(stick.update(-i16::MAX, i16::MAX)),
            [Control::Down, Control::Left]
        );
        assert_eq!(
            down(stick.update(i16::MAX, i16::MIN)),
            [Control::Up, Control::Right]
        );
        assert!(down(stick.update(0, 0)).is_empty());
        assert_eq!(stick, StickDpad::new());
    }
}
