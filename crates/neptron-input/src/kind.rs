//! The kinds of a controller: the shape that chooses the drawing, the
//! names of the places and the order of a mapping. A kind is a helper. It
//! never limits a binding: on every kind, any input can be any letter.

use neptron_types::Control;

use crate::facts::UsbId;
use crate::generic_layout::{JoystickCounts, MIN_GENERIC_BUTTONS};
use crate::pad_maps::PadLayout;

/// The shape of a controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ControllerKind {
    /// The SNES shape and every modern pad: a D-pad, four face buttons,
    /// shoulders, triggers and two sticks.
    #[default]
    Gamepad,
    /// A Mega Drive or Saturn pad: a D-pad and two rows of three buttons.
    Pad6,
    /// A lever and two rows of three buttons.
    Stick6,
    /// A lever and two rows of four buttons: a modern fight stick.
    Stick8,
    /// Any other shape. It has no places.
    Other,
}

/// Every kind, in the order of a list.
pub const KINDS: [ControllerKind; 5] = [
    ControllerKind::Gamepad,
    ControllerKind::Pad6,
    ControllerKind::Stick6,
    ControllerKind::Stick8,
    ControllerKind::Other,
];

/// Where a letter is on a controller of a kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Place {
    /// The RetroPad letter of the place by default.
    pub letter: Control,
    /// The name of the place, as a row shows it: `top row 3`, `lever up`.
    pub name: &'static str,
    /// The part of the controller: the name for a button, `lever` or
    /// `D-pad` for a direction, whose letter already names the way.
    pub area: &'static str,
}

/// A controller whose kind NEPTRON knows, by its USB vendor and product.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ListedController {
    /// The vendor and the product.
    pub usb: UsbId,
    /// The kind.
    pub kind: ControllerKind,
}

/// Where the kind of a controller comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KindSource {
    /// The player chose it.
    Player,
    /// The list of NEPTRON has it.
    List,
    /// A proposal, from the map, the name and the counts.
    Proposed,
}

/// The words in the name of a controller with a known map that make it a
/// stick (`docs/spec/controls.md`, section 5). Each is matched as a whole
/// word, so `joystick` is not one.
pub const STICK_WORDS: [&str; 6] = ["arcade", "fight", "fighting", "stick", "hitbox", "panel"];

/// The fewest axes of a joystick with no map that make it a gamepad: two
/// sticks.
pub const KIND_PAD_MIN_AXES: u32 = 4;

/// The most axes of a joystick with no map that can be a stick: the lever
/// of most encoder boards is two axes or a hat.
pub const KIND_STICK_MAX_AXES: u32 = 2;

/// The fewest buttons of a joystick with no map that make it an 8-button
/// stick: most encoder boards report 12, whatever is wired.
pub const KIND_STICK8_MIN_BUTTONS: u32 = 12;

/// The fewest buttons of a joystick with no map that make it a 6-button
/// stick.
pub const KIND_STICK6_MIN_BUTTONS: u32 = 6;

/// The most buttons of a joystick with no map that make it a 6-button
/// stick. A USB SNES pad reports 10 buttons and 2 axes, so 10 stays a
/// gamepad.
pub const KIND_STICK6_MAX_BUTTONS: u32 = 9;

impl ControllerKind {
    /// The key of the kind in a file: `gamepad`, `pad6`, `stick6`,
    /// `stick8`, `other`.
    pub fn key(self) -> &'static str {
        match self {
            Self::Gamepad => "gamepad",
            Self::Pad6 => "pad6",
            Self::Stick6 => "stick6",
            Self::Stick8 => "stick8",
            Self::Other => "other",
        }
    }

    /// The kind of a key of [`ControllerKind::key`], or `None`.
    pub fn from_key(key: &str) -> Option<Self> {
        KINDS.into_iter().find(|kind| kind.key() == key)
    }

    /// The name of the kind on screen.
    pub fn label(self) -> &'static str {
        match self {
            Self::Gamepad => "Gamepad",
            Self::Pad6 => "6-button pad",
            Self::Stick6 => "6-button stick",
            Self::Stick8 => "8-button stick",
            Self::Other => "Other",
        }
    }

    /// The places of the kind, in the order of its drawing and its rows.
    /// `Other` has none.
    pub fn places(self) -> &'static [Place] {
        match self {
            Self::Gamepad => &GAMEPAD,
            Self::Pad6 => &PAD6,
            Self::Stick6 => &STICK6,
            Self::Stick8 => &STICK8,
            Self::Other => &[],
        }
    }

    /// The place of `letter` on the kind, or `None` when the kind has no
    /// place for it.
    pub fn place(self, letter: Control) -> Option<Place> {
        self.places().iter().find(|p| p.letter == letter).copied()
    }

    /// True when the kind has a lever, not a D-pad.
    pub fn is_stick(self) -> bool {
        matches!(self, Self::Stick6 | Self::Stick8)
    }
}

/// The kind of a controller and its source: the choice of the player,
/// else, for a pad with a known map, the entry of `list` for its vendor
/// and product, else the proposal of [`propose_kind`]. A pad with no known
/// map takes nothing from the list: its wiring can be any.
pub fn kind_of(
    chosen: Option<ControllerKind>,
    list: &[ListedController],
    usb: Option<UsbId>,
    layout: PadLayout,
    name: &str,
) -> (ControllerKind, KindSource) {
    if let Some(kind) = chosen {
        return (kind, KindSource::Player);
    }
    let known = matches!(layout, PadLayout::Gamepad(_));
    let listed = list.iter().find(|entry| known && Some(entry.usb) == usb);
    match listed {
        Some(entry) => (entry.kind, KindSource::List),
        None => (propose_kind(layout, name), KindSource::Proposed),
    }
}

/// The kind that NEPTRON proposes for a controller, from what the backend
/// found (`layout`) and its name, by rows 3 to 6 of the detection table
/// of `docs/spec/controls.md`, section 5:
///
/// - A pad with a known map is a [`ControllerKind::Stick8`] when its name
///   has a word of [`STICK_WORDS`], else a [`ControllerKind::Gamepad`]. A
///   known map is by position, so a branded stick already sends Y X R L
///   on its top row and B A R2 L2 on its bottom row.
/// - A joystick with no map and no direction or fewer than 2 buttons is
///   [`ControllerKind::Other`]: it cannot drive the menus.
/// - Any other joystick with no map gets a kind by its counts.
///
/// The thresholds need a check on the bench.
pub fn propose_kind(layout: PadLayout, name: &str) -> ControllerKind {
    match layout {
        PadLayout::Gamepad(_) if has_stick_word(name) => ControllerKind::Stick8,
        PadLayout::Gamepad(_) => ControllerKind::Gamepad,
        PadLayout::Joystick(counts) => kind_of_counts(counts),
    }
}

/// The kind of a joystick with no map, by its counts.
fn kind_of_counts(counts: JoystickCounts) -> ControllerKind {
    let JoystickCounts {
        buttons,
        hats,
        axes,
    } = counts;
    if buttons < MIN_GENERIC_BUTTONS || (hats == 0 && axes == 0) {
        return ControllerKind::Other;
    }
    if axes >= KIND_PAD_MIN_AXES {
        return ControllerKind::Gamepad;
    }
    if axes <= KIND_STICK_MAX_AXES {
        if buttons >= KIND_STICK8_MIN_BUTTONS {
            return ControllerKind::Stick8;
        }
        if (KIND_STICK6_MIN_BUTTONS..=KIND_STICK6_MAX_BUTTONS).contains(&buttons) {
            return ControllerKind::Stick6;
        }
    }
    ControllerKind::Gamepad
}

/// True when `name` has a word of [`STICK_WORDS`], in any case, as a
/// whole word.
fn has_stick_word(name: &str) -> bool {
    name.split(|c: char| !c.is_alphanumeric())
        .any(|word| STICK_WORDS.iter().any(|w| word.eq_ignore_ascii_case(w)))
}

const fn place(letter: Control, name: &'static str, area: &'static str) -> Place {
    Place { letter, name, area }
}

const GAMEPAD: [Place; 16] = [
    place(Control::Up, "D-pad up", "D-pad"),
    place(Control::Down, "D-pad down", "D-pad"),
    place(Control::Left, "D-pad left", "D-pad"),
    place(Control::Right, "D-pad right", "D-pad"),
    place(Control::B, "bottom button", "bottom"),
    place(Control::A, "right button", "right"),
    place(Control::Y, "left button", "left"),
    place(Control::X, "top button", "top"),
    place(Control::L, "L shoulder", "L shoulder"),
    place(Control::R, "R shoulder", "R shoulder"),
    place(Control::L2, "L trigger", "L trigger"),
    place(Control::R2, "R trigger", "R trigger"),
    place(Control::L3, "left stick press", "left stick press"),
    place(Control::R3, "right stick press", "right stick press"),
    place(Control::Start, "Start", "Start"),
    place(Control::Select, "Select", "Select"),
];

const PAD6: [Place; 14] = [
    place(Control::Up, "D-pad up", "D-pad"),
    place(Control::Down, "D-pad down", "D-pad"),
    place(Control::Left, "D-pad left", "D-pad"),
    place(Control::Right, "D-pad right", "D-pad"),
    place(Control::Y, "top row 1", "top row 1"),
    place(Control::X, "top row 2", "top row 2"),
    place(Control::L, "top row 3", "top row 3"),
    place(Control::B, "bottom row 1", "bottom row 1"),
    place(Control::A, "bottom row 2", "bottom row 2"),
    place(Control::R, "bottom row 3", "bottom row 3"),
    place(Control::L2, "L shoulder", "L shoulder"),
    place(Control::R2, "R shoulder", "R shoulder"),
    place(Control::Start, "Start", "Start"),
    place(Control::Select, "Mode", "Mode"),
];

const STICK6: [Place; 12] = [
    place(Control::Up, "lever up", "lever"),
    place(Control::Down, "lever down", "lever"),
    place(Control::Left, "lever left", "lever"),
    place(Control::Right, "lever right", "lever"),
    place(Control::Y, "top row 1", "top row 1"),
    place(Control::X, "top row 2", "top row 2"),
    place(Control::L, "top row 3", "top row 3"),
    place(Control::B, "bottom row 1", "bottom row 1"),
    place(Control::A, "bottom row 2", "bottom row 2"),
    place(Control::R, "bottom row 3", "bottom row 3"),
    place(Control::Start, "Start", "Start"),
    place(Control::Select, "Select", "Select"),
];

const STICK8: [Place; 14] = [
    place(Control::Up, "lever up", "lever"),
    place(Control::Down, "lever down", "lever"),
    place(Control::Left, "lever left", "lever"),
    place(Control::Right, "lever right", "lever"),
    place(Control::Y, "top row 1", "top row 1"),
    place(Control::X, "top row 2", "top row 2"),
    place(Control::R, "top row 3", "top row 3"),
    place(Control::L, "top row 4", "top row 4"),
    place(Control::B, "bottom row 1", "bottom row 1"),
    place(Control::A, "bottom row 2", "bottom row 2"),
    place(Control::R2, "bottom row 3", "bottom row 3"),
    place(Control::L2, "bottom row 4", "bottom row 4"),
    place(Control::Start, "Start", "Start"),
    place(Control::Select, "Select", "Select"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player_map::MENU_CONTROLS;

    fn joystick(buttons: u32, hats: u32, axes: u32) -> PadLayout {
        PadLayout::Joystick(JoystickCounts {
            buttons,
            hats,
            axes,
        })
    }

    fn known() -> PadLayout {
        PadLayout::Gamepad(JoystickCounts {
            buttons: 15,
            hats: 1,
            axes: 6,
        })
    }

    #[test]
    fn a_key_names_one_kind_and_reads_back() {
        for kind in KINDS {
            assert_eq!(ControllerKind::from_key(kind.key()), Some(kind));
        }
        assert_eq!(
            ControllerKind::from_key("Stick8"),
            None,
            "keys are lower case"
        );
        assert_eq!(ControllerKind::from_key(""), None);
        let labels: Vec<_> = KINDS.iter().map(|k| k.label()).collect();
        assert_eq!(
            labels,
            [
                "Gamepad",
                "6-button pad",
                "6-button stick",
                "8-button stick",
                "Other"
            ]
        );
    }

    #[test]
    fn the_sticks_have_the_letters_of_the_owner_by_place() {
        let names = |kind: ControllerKind, letters: &[Control]| -> Vec<&str> {
            letters
                .iter()
                .map(|l| kind.place(*l).map_or("", |p| p.name))
                .collect()
        };
        use Control::*;
        assert_eq!(
            names(ControllerKind::Stick8, &[Y, X, R, L, B, A, R2, L2]),
            [
                "top row 1",
                "top row 2",
                "top row 3",
                "top row 4",
                "bottom row 1",
                "bottom row 2",
                "bottom row 3",
                "bottom row 4"
            ]
        );
        assert_eq!(
            names(ControllerKind::Stick6, &[Y, X, L, B, A, R]),
            [
                "top row 1",
                "top row 2",
                "top row 3",
                "bottom row 1",
                "bottom row 2",
                "bottom row 3"
            ]
        );
        assert_eq!(
            names(ControllerKind::Pad6, &[Y, X, L, B, A, R, Select]),
            [
                "top row 1",
                "top row 2",
                "top row 3",
                "bottom row 1",
                "bottom row 2",
                "bottom row 3",
                "Mode"
            ]
        );
        assert_eq!(
            names(ControllerKind::Gamepad, &[B, A, Y, X, L2]),
            [
                "bottom button",
                "right button",
                "left button",
                "top button",
                "L trigger"
            ]
        );
        assert_eq!(ControllerKind::Stick6.place(R2), None, "no place: no limit");
    }

    #[test]
    fn every_kind_with_places_has_the_minimum_and_no_letter_twice() {
        for kind in KINDS {
            let places = kind.places();
            if kind == ControllerKind::Other {
                assert!(places.is_empty());
                continue;
            }
            for control in MENU_CONTROLS {
                assert!(kind.place(control).is_some(), "{kind:?} lacks {control:?}");
            }
            for (i, p) in places.iter().enumerate() {
                assert!(!p.name.is_empty() && !p.area.is_empty());
                assert!(
                    places[i + 1..]
                        .iter()
                        .all(|q| q.letter != p.letter && q.name != p.name),
                    "{kind:?}: {p:?} twice"
                );
            }
        }
    }

    #[test]
    fn a_direction_has_its_area_and_a_button_its_name() {
        let up = ControllerKind::Stick8.place(Control::Up).unwrap();
        assert_eq!((up.name, up.area), ("lever up", "lever"));
        let left = ControllerKind::Pad6.place(Control::Left).unwrap();
        assert_eq!((left.name, left.area), ("D-pad left", "D-pad"));
        let b = ControllerKind::Gamepad.place(Control::B).unwrap();
        assert_eq!(b.area, "bottom");
        assert!(ControllerKind::Stick8.is_stick());
        assert!(!ControllerKind::Pad6.is_stick());
    }

    #[test]
    fn a_known_map_is_a_stick_only_by_a_whole_word_of_its_name() {
        for name in [
            "Qanba Drone 2 Arcade Joystick",
            "HORI Fighting Stick mini",
            "Victrix Pro FS fight stick",
            "Snack Box HitBox",
            "X-Arcade panel",
            "8BitDo Arcade Stick",
        ] {
            assert_eq!(
                propose_kind(known(), name),
                ControllerKind::Stick8,
                "{name}"
            );
        }
        for name in [
            "Xbox Wireless Controller",
            "USB Joystick",
            "Joystick of fighters",
            "Sticker pad",
            "",
        ] {
            assert_eq!(
                propose_kind(known(), name),
                ControllerKind::Gamepad,
                "{name}"
            );
        }
    }

    #[test]
    fn the_player_comes_before_the_list_and_the_list_before_the_proposal() {
        let id = |product| UsbId {
            vendor: 0x0738,
            product,
        };
        let list = [
            ListedController {
                usb: id(0x8838),
                kind: ControllerKind::Stick8,
            },
            ListedController {
                usb: id(0x0001),
                kind: ControllerKind::Pad6,
            },
        ];
        let encoder = joystick(8, 0, 2);
        use ControllerKind::*;
        let cases = [
            (
                Some(Other),
                Some(id(0x8838)),
                known(),
                "Pad",
                (Other, KindSource::Player),
            ),
            (
                None,
                Some(id(0x8838)),
                known(),
                "Pad",
                (Stick8, KindSource::List),
            ),
            (
                None,
                Some(id(0x0001)),
                known(),
                "Arcade Stick",
                (Pad6, KindSource::List),
            ),
            (
                None,
                Some(id(0x0002)),
                known(),
                "Pad",
                (Gamepad, KindSource::Proposed),
            ),
            (
                None,
                None,
                known(),
                "Arcade Stick",
                (Stick8, KindSource::Proposed),
            ),
            (
                None,
                Some(id(0x8838)),
                encoder,
                "Pad",
                (Stick6, KindSource::Proposed),
            ),
            (Some(Pad6), None, encoder, "Pad", (Pad6, KindSource::Player)),
        ];
        for (chosen, usb, layout, name, want) in cases {
            assert_eq!(
                kind_of(chosen, &list, usb, layout, name),
                want,
                "{chosen:?} {usb:?}"
            );
            if chosen.is_none() {
                let (_, source) = kind_of(None, &[], usb, layout, name);
                assert_eq!(source, KindSource::Proposed, "an empty list");
            }
        }
    }

    #[test]
    fn a_joystick_with_no_map_gets_a_kind_by_its_counts() {
        let cases = [
            ((12, 0, 2), ControllerKind::Stick8, "an encoder board"),
            ((16, 1, 0), ControllerKind::Stick8, "a lever on a hat"),
            ((8, 0, 2), ControllerKind::Stick6, "a 6-button panel"),
            ((6, 1, 0), ControllerKind::Stick6, "six buttons and a hat"),
            (
                (9, 0, 2),
                ControllerKind::Stick6,
                "the last count of a 6-button stick",
            ),
            ((10, 0, 2), ControllerKind::Gamepad, "a USB SNES pad"),
            ((4, 0, 2), ControllerKind::Gamepad, "a small pad"),
            ((12, 1, 4), ControllerKind::Gamepad, "two sticks"),
            ((13, 0, 3), ControllerKind::Gamepad, "three axes"),
            ((2, 1, 0), ControllerKind::Gamepad, "the fewest buttons"),
            ((1, 1, 2), ControllerKind::Other, "one button"),
            ((12, 0, 0), ControllerKind::Other, "no direction"),
            ((0, 0, 0), ControllerKind::Other, "nothing"),
        ];
        for ((buttons, hats, axes), kind, why) in cases {
            assert_eq!(
                propose_kind(joystick(buttons, hats, axes), "USB Encoder"),
                kind,
                "{why}"
            );
        }
        assert_eq!(
            propose_kind(joystick(12, 0, 4), "Arcade Stick"),
            ControllerKind::Gamepad,
            "a name counts only with a known map"
        );
    }
}
