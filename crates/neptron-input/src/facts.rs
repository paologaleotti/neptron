//! The facts of a pad: what the backend knows of it beyond its events and
//! its map. They help the player to find a button and limit nothing.

use neptron_types::Control;

use crate::pad_maps::PadLayout;
use crate::player_map::{Binding, Digital, HatDirection, PlayerMap};

/// The USB vendor and product of a controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UsbId {
    /// The vendor.
    pub vendor: u16,
    /// The product.
    pub product: u16,
}

/// What is printed on a face button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PrintedLabel {
    /// A.
    A,
    /// B.
    B,
    /// X.
    X,
    /// Y.
    Y,
    /// The cross of a PlayStation controller.
    Cross,
    /// The circle.
    Circle,
    /// The square.
    Square,
    /// The triangle.
    Triangle,
}

/// The facts of one connected pad. The backend reads them when the pad
/// connects. A fact that the backend does not know is absent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PadFacts {
    /// What the pad is and the counts of its joystick.
    pub layout: Option<PadLayout>,
    /// The USB vendor and product.
    pub usb: Option<UsbId>,
    /// The labels of the face buttons of a pad with a gamepad mapping:
    /// bottom, right, left, top.
    pub labels: [Option<PrintedLabel>; 4],
    /// The gamepad mapping of the pad as raw inputs of its joystick, the
    /// start of a change of one control. `None` for a plain joystick.
    pub raw_map: Option<PlayerMap>,
}

impl PrintedLabel {
    /// The label as a text shows it.
    pub fn name(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
            Self::X => "X",
            Self::Y => "Y",
            Self::Cross => "Cross",
            Self::Circle => "Circle",
            Self::Square => "Square",
            Self::Triangle => "Triangle",
        }
    }
}

impl PadFacts {
    /// The printed label of the button that the standard layout gives
    /// `letter`, when it differs from the letter. `None` for a letter that
    /// is no face button.
    pub fn other_label(&self, letter: Control) -> Option<PrintedLabel> {
        let (at, name) = match letter {
            Control::B => (0, PrintedLabel::B),
            Control::A => (1, PrintedLabel::A),
            Control::Y => (2, PrintedLabel::Y),
            Control::X => (3, PrintedLabel::X),
            _ => return None,
        };
        self.labels
            .get(at)
            .copied()
            .flatten()
            .filter(|label| *label != name)
    }
}

/// The gamepad mapping `text` of SDL (`guid,name,a:b0,dpup:h0.1,...`) as
/// raw inputs. A field that this build does not read is left out: it
/// gives its control no input. `None` when no field gives one.
pub fn raw_map_of_mapping(text: &str) -> Option<PlayerMap> {
    let mut map = PlayerMap::new();
    let mut halves: [(Option<Digital>, Option<Digital>); AXES.len()] = Default::default();
    for (field, value) in text
        .split(',')
        .filter_map(|pair| pair.trim().split_once(':'))
    {
        if let Some((_, control)) = BUTTONS.iter().find(|(name, _)| *name == field) {
            let trigger = matches!(control, Control::L2 | Control::R2);
            set(
                &mut map,
                *control,
                digital(value, trigger).map(Binding::from),
            );
            continue;
        }
        let (side, name) = match field.split_at_checked(1) {
            Some((side @ ("+" | "-"), name)) => (Some(side == "+"), name),
            _ => (None, field),
        };
        let axes = AXES.iter().zip(&mut halves);
        for ((_, control), half) in axes.filter(|((axis, _), _)| *axis == name) {
            match side {
                None => set(&mut map, *control, stick(value)),
                Some(false) => half.0 = digital(value, false),
                Some(true) => half.1 = digital(value, false),
            }
        }
    }
    for ((_, control), half) in AXES.iter().zip(halves) {
        if let (Some(minus), Some(plus)) = half {
            set(&mut map, *control, Some(Binding::Pair { minus, plus }));
        }
    }
    (!map.is_empty()).then_some(map)
}

/// The button fields of a mapping. SDL names the face buttons by their
/// place on an Xbox pad: `a` is the bottom one.
const BUTTONS: [(&str, Control); 16] = [
    ("a", Control::B),
    ("b", Control::A),
    ("x", Control::Y),
    ("y", Control::X),
    ("back", Control::Select),
    ("start", Control::Start),
    ("leftshoulder", Control::L),
    ("rightshoulder", Control::R),
    ("lefttrigger", Control::L2),
    ("righttrigger", Control::R2),
    ("leftstick", Control::L3),
    ("rightstick", Control::R3),
    ("dpup", Control::Up),
    ("dpdown", Control::Down),
    ("dpleft", Control::Left),
    ("dpright", Control::Right),
];

const AXES: [(&str, Control); 4] = [
    ("leftx", Control::LeftX),
    ("lefty", Control::LeftY),
    ("rightx", Control::RightX),
    ("righty", Control::RightY),
];

fn set(map: &mut PlayerMap, control: Control, binding: Option<Binding>) {
    if let Some(binding) = binding {
        // An index past the limits of a raw state is not read, so its
        // control stays with no input.
        let _ = map.set(control, Some(binding));
    }
}

/// `b3`, `h0.1`, `+a2`, `-a2`, `a2` or `a2~`. A whole axis is the travel
/// of a trigger from one end; as a button it is the positive side.
fn digital(value: &str, trigger: bool) -> Option<Digital> {
    if let Some(index) = value.strip_prefix('b') {
        return Some(Digital::Button(index.parse().ok()?));
    }
    if let Some(hat) = value.strip_prefix('h') {
        let (index, bit) = hat.split_once('.')?;
        let bit: u8 = bit.parse().ok()?;
        return Some(Digital::Hat {
            index: index.parse().ok()?,
            direction: HatDirection::ALL.into_iter().find(|d| d.bit() == bit)?,
        });
    }
    let (sign, axis) = match value.split_at_checked(1) {
        Some((sign @ ("+" | "-"), axis)) => (Some(sign == "+"), axis),
        _ => (None, value),
    };
    let axis = axis.strip_prefix('a')?;
    let (index, inverted) = match axis.strip_suffix('~') {
        Some(index) => (index, true),
        None => (axis, false),
    };
    Some(Digital::HalfAxis {
        index: index.parse().ok()?,
        positive: sign.unwrap_or(true) != inverted,
        full: trigger && sign.is_none(),
    })
}

/// `a0`, or `a0~` for an axis that reads the other way.
fn stick(value: &str) -> Option<Binding> {
    let axis = value.strip_prefix('a')?;
    let (index, inverted) = match axis.strip_suffix('~') {
        Some(index) => (index, true),
        None => (axis, false),
    };
    Some(Binding::Stick {
        index: index.parse().ok()?,
        inverted,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(text: &str) -> PlayerMap {
        raw_map_of_mapping(text).expect("a map")
    }

    fn text(map: &PlayerMap, control: Control) -> Option<String> {
        map.get(control).map(|b| b.to_string())
    }

    #[test]
    fn a_mapping_line_gives_the_raw_input_of_each_control() {
        let map = map(
            "030000005e0400008e02000010010000,Xbox 360,a:b0,b:b1,x:b2,y:b3,back:b6,start:b7,\
             guide:b8,leftshoulder:b4,rightshoulder:b5,lefttrigger:a2,righttrigger:a5~,\
             leftstick:b9,rightstick:b10,dpup:h0.1,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,\
             leftx:a0,lefty:a1~,rightx:a3,righty:a4,platform:Linux,",
        );
        let want = [
            (Control::B, "b0"),
            (Control::A, "b1"),
            (Control::Y, "b2"),
            (Control::X, "b3"),
            (Control::Select, "b6"),
            (Control::Start, "b7"),
            (Control::L, "b4"),
            (Control::R, "b5"),
            (Control::L2, "a2+full"),
            (Control::R2, "a5-full"),
            (Control::L3, "b9"),
            (Control::R3, "b10"),
            (Control::Up, "h0up"),
            (Control::Down, "h0down"),
            (Control::Left, "h0left"),
            (Control::Right, "h0right"),
            (Control::LeftX, "a0"),
            (Control::LeftY, "-a1"),
            (Control::RightX, "a3"),
            (Control::RightY, "a4"),
        ];
        assert_eq!(map.bindings().count(), want.len());
        for (control, binding) in want {
            assert_eq!(text(&map, control).as_deref(), Some(binding), "{control:?}");
        }
    }

    #[test]
    fn sides_of_an_axis_and_axes_of_buttons_are_read() {
        let map = map("g,Pad,dpup:-a1,dpdown:+a1,lefttrigger:+a4,b:a6,-leftx:b4,+leftx:h0.2");
        assert_eq!(text(&map, Control::Up).as_deref(), Some("a1-"));
        assert_eq!(text(&map, Control::Down).as_deref(), Some("a1+"));
        assert_eq!(text(&map, Control::L2).as_deref(), Some("a4+"));
        assert_eq!(text(&map, Control::A).as_deref(), Some("a6+"));
        assert_eq!(text(&map, Control::LeftX).as_deref(), Some("b4,h0right"));
    }

    #[test]
    fn a_field_that_is_not_read_leaves_its_control_with_no_input() {
        let map = map("g,Pad,a:b0,b:b99,x:q1,y:,dpup:h0.3,-leftx:b1,leftshoulder:b,righttrigger:a");
        assert_eq!(map.bindings().count(), 1);
        for nothing in [
            "",
            "guid,name",
            "guid,name,guide:b8,platform:Linux",
            "a",
            ":",
        ] {
            assert_eq!(raw_map_of_mapping(nothing), None, "{nothing:?}");
        }
    }

    #[test]
    fn a_label_counts_only_when_it_differs_from_the_letter() {
        let xbox = PadFacts {
            labels: [
                PrintedLabel::A,
                PrintedLabel::B,
                PrintedLabel::X,
                PrintedLabel::Y,
            ]
            .map(Some),
            ..PadFacts::default()
        };
        assert_eq!(xbox.other_label(Control::B), Some(PrintedLabel::A));
        assert_eq!(xbox.other_label(Control::X), Some(PrintedLabel::Y));
        assert_eq!(xbox.other_label(Control::L), None);
        let snes = PadFacts {
            labels: [
                PrintedLabel::B,
                PrintedLabel::A,
                PrintedLabel::Y,
                PrintedLabel::X,
            ]
            .map(Some),
            ..PadFacts::default()
        };
        for letter in [Control::A, Control::B, Control::X, Control::Y] {
            assert_eq!(snes.other_label(letter), None);
            assert_eq!(PadFacts::default().other_label(letter), None, "not known");
        }
    }
}
