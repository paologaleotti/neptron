//! The texts and the drawing of the mapping of a controller: what each
//! step asks for, what the change of one button gives, and what a map
//! lacks. It decides, and does no I/O.

use core::fmt::Write;

use neptron_input::{
    AxisEnd, Binding, ControllerKind, GuidedNote, MAX_RAW_BUTTONS, PlayerMap, Prompt,
};
use neptron_types::Control;
use neptron_ui::snapshot::{
    PAD_LETTERS, PAD_TEST_CELLS, PadDrawing, PadLetter, PartLook, StickView,
};

use crate::pad_test_view::{JOYPAD_LETTERS, binding_text, draw_kind, letter_name};

/// The note of a prompt while the pad still holds an input before the
/// step can take one.
pub const RELEASE_NOTE: &str = "Release every control.";

/// The note of the trial of a map with no Start or no Select.
pub const NO_COMBO_NOTE: &str = "No Start and Select: no quick menu.";

/// What a step asks for: the place first and the letter second (`Press top
/// row 3  (R)`), or the letter alone when the kind has no place for it.
pub fn step_text(kind: ControllerKind, control: Control) -> String {
    let stick = match control {
        Control::LeftX => Some("Move the left stick right"),
        Control::LeftY => Some("Move the left stick down"),
        Control::RightX => Some("Move the right stick right"),
        Control::RightY => Some("Move the right stick down"),
        _ => None,
    };
    if let Some(text) = stick {
        return text.to_owned();
    }
    let letter = letter_name(control);
    match place_phrase(kind, control) {
        Some(place) => format!("Press {place}"),
        None => format!("Press {letter}"),
    }
}

/// What the change of one button asks for: `Press the button for top row
/// 3  (R)`, or one end of a stick.
pub fn change_text(kind: ControllerKind, control: Control, end: Option<AxisEnd>) -> String {
    if let Some(end) = end {
        let (stick, minus, plus) = match control {
            Control::LeftX => ("left", "left", "right"),
            Control::LeftY => ("left", "up", "down"),
            Control::RightX => ("right", "left", "right"),
            _ => ("right", "up", "down"),
        };
        let way = match end {
            AxisEnd::Minus => minus,
            AxisEnd::Plus => plus,
        };
        return format!("Press {way} for the {stick} stick");
    }
    if is_direction(control) {
        return step_text(kind, control);
    }
    let place = kind.place(control).filter(|place| in_a_row(place.name));
    match place {
        Some(place) => format!(
            "Press the button for {}  ({})",
            place.name,
            letter_name(control)
        ),
        None => format!("Press the button for {}", letter_name(control)),
    }
}

/// `the lever up`, `up on the D-pad`, `top row 3  (R)`, `the top button
/// (X)`: `None` when the kind has no place for the letter, or a place with
/// the name of the letter.
fn place_phrase(kind: ControllerKind, control: Control) -> Option<String> {
    let place = kind.place(control)?;
    let letter = letter_name(control);
    if place.name == letter {
        return None;
    }
    let way = letter.to_lowercase();
    Some(match control {
        _ if is_direction(control) && kind.is_stick() => format!("the lever {way}"),
        _ if is_direction(control) => format!("{way} on the D-pad"),
        Control::L3 => format!("the left stick  ({letter})"),
        Control::R3 => format!("the right stick  ({letter})"),
        _ if in_a_row(place.name) || place.name == "Mode" => {
            format!("{}  ({letter})", place.name)
        }
        _ => format!("the {}  ({letter})", place.name),
    })
}

/// True for a place that is a number in a row.
fn in_a_row(place: &str) -> bool {
    place.starts_with("top row") || place.starts_with("bottom row")
}

fn is_direction(control: Control) -> bool {
    matches!(
        control,
        Control::Up | Control::Down | Control::Left | Control::Right
    )
}

/// The note of a prompt: the release hint while the pad stays held before
/// a step, else what happened at the last input.
pub fn prompt_note(prompt: &Prompt) -> String {
    if prompt.release {
        return RELEASE_NOTE.to_owned();
    }
    match prompt.note {
        None => String::new(),
        Some(GuidedNote::Taken(control)) => format!("That is {}.", letter_name(control)),
        Some(GuidedNote::NeedsStick) => "Move a stick, or hold a button to skip.".to_owned(),
        Some(GuidedNote::Skipped(control)) => {
            format!("{} skipped. Hold: skip the rest.", letter_name(control))
        }
        Some(GuidedNote::SameInput) => "The same input. Press another one.".to_owned(),
    }
}

/// `Now: Button 5`, or `Now: none`.
pub fn now_text(input: Option<&str>) -> String {
    format!("Now: {}", input.unwrap_or("none"))
}

/// The question when the new input `binding` of `control` drives `others`
/// already: its title and what the swap gives. `swapped` is the map after
/// the swap. A title that names more than one letter does not fit a dialog,
/// so only the text names them then.
pub fn shared_text(
    control: Control,
    binding: Binding,
    others: &[Control],
    swapped: &PlayerMap,
) -> (String, String) {
    let is = |binding: &Binding, letter: &str| {
        let verb = match binding {
            Binding::Pair { .. } => "are",
            _ => "is",
        };
        format!("{} {verb} {letter}", binding_text(binding))
    };
    let mut message = format!("Swap: {}", is(&binding, letter_name(control)));
    for other in others {
        let name = letter_name(*other);
        let part = match swapped.get(*other) {
            Some(old) => is(&old, name),
            None => format!("{name} has no input"),
        };
        message.push_str(", ");
        message.push_str(&part);
    }
    message.push('.');
    let title = match (binding, others) {
        (Binding::Pair { .. }, _) => "Already in use".to_owned(),
        (_, [other]) => is(&binding, letter_name(*other)),
        _ => "Already in use".to_owned(),
    };
    (title, message)
}

/// What a map lacks for the menus, for the question that offers to map
/// it. Empty for a map with every one of them.
pub fn missing_text(map: &PlayerMap) -> String {
    missing_line(map).map_or_else(String::new, |missing| {
        format!("{missing}\n\nThe menus need the four directions, A and B.")
    })
}

/// `Missing: Left, B.`, or `None` for a map that can drive the menus.
pub fn missing_line(map: &PlayerMap) -> Option<String> {
    let gaps: Vec<&str> = map.menu_gaps().map(letter_name).collect();
    (!gaps.is_empty()).then(|| format!("Missing: {}.", gaps.join(", ")))
}

/// The drawing of a mapping: a letter of `map` is done, `control` is the
/// target, the letter whose input was pressed again is held, and every
/// other letter has no input yet. The kind `Other` shows the letters on
/// the raw buttons, `buttons` of them.
pub fn mapping_drawing(
    kind: ControllerKind,
    map: &PlayerMap,
    prompt: &Prompt,
    buttons: u8,
) -> PadDrawing {
    let mut drawing = map_drawing(kind, map, buttons);
    if let Some(GuidedNote::Taken(other)) = prompt.note
        && let Some(letter) = pad_letter(other)
    {
        drawing.set_part(letter, PartLook::Held);
    }
    let to = |minus: bool| if minus { i16::MIN } else { i16::MAX };
    let way = to(prompt.end == Some(AxisEnd::Minus));
    let target = |x, y| StickView {
        x,
        y,
        look: PartLook::Target,
    };
    let [left, right] = &mut drawing.sticks;
    match prompt.control {
        Control::LeftX => *left = target(way, 0),
        Control::LeftY => *left = target(0, way),
        Control::RightX => *right = target(way, 0),
        Control::RightY => *right = target(0, way),
        control => {
            if let Some(letter) = pad_letter(control) {
                drawing.set_part(letter, PartLook::Target);
            }
        }
    }
    drawing
}

/// The drawing of `map` with nothing held: the letters with an input are
/// done.
pub fn map_drawing(kind: ControllerKind, map: &PlayerMap, buttons: u8) -> PadDrawing {
    let mut drawing = PadDrawing::new(draw_kind(kind));
    let look = |control| {
        if map.get(control).is_some() {
            PartLook::Done
        } else {
            PartLook::Unbound
        }
    };
    for (letter, control) in PAD_LETTERS.into_iter().zip(JOYPAD_LETTERS) {
        drawing.set_part(letter, look(control));
    }
    for (stick, control) in drawing
        .sticks
        .iter_mut()
        .zip([Control::LeftX, Control::RightX])
    {
        stick.look = look(control);
    }
    if kind == ControllerKind::Other {
        let buttons = buttons.min(MAX_RAW_BUTTONS);
        for (index, cell) in (0..buttons).zip(drawing.cells.iter_mut()) {
            // `StackText` never fails; it drops what does not fit.
            let _ = write!(cell.raw, "B{index}");
            let used = |(_, binding): &(Control, Binding)| {
                binding.parts().any(|part| part == Binding::Button(index))
            };
            if let Some((control, _)) = map.bindings().find(used) {
                cell.letter.push_cut(letter_name(control));
            }
        }
        let count = buttons.min(u8::try_from(PAD_TEST_CELLS).unwrap_or(u8::MAX));
        drawing.cell_count = count;
    }
    drawing
}

/// The letter of the drawing for `control`, or `None` for an axis.
pub fn pad_letter(control: Control) -> Option<PadLetter> {
    PAD_LETTERS
        .into_iter()
        .zip(JOYPAD_LETTERS)
        .find(|(_, c)| *c == control)
        .map(|(letter, _)| letter)
}

#[cfg(test)]
mod tests {
    use neptron_input::{KINDS, guided_steps};
    use neptron_ui::metrics::Form;
    use neptron_ui::snapshot::{MappingId, MappingStage, PadMapping, Snapshot};

    use super::*;

    fn prompt(control: Control, note: Option<GuidedNote>) -> Prompt {
        Prompt {
            step: 5,
            steps: 12,
            control,
            end: None,
            note,
            remaining_ns: 15_000_000_000,
            holding: false,
            release: false,
        }
    }

    #[test]
    fn a_step_names_the_place_first_and_the_letter_second() {
        use ControllerKind::*;
        for (kind, control, text) in [
            (Stick8, Control::Up, "Press the lever up"),
            (Stick8, Control::R, "Press top row 3  (R)"),
            (Stick6, Control::R, "Press bottom row 3  (R)"),
            (Stick8, Control::Start, "Press Start"),
            (Pad6, Control::Right, "Press right on the D-pad"),
            (Pad6, Control::Select, "Press Mode  (Select)"),
            (Pad6, Control::L2, "Press the L shoulder  (L2)"),
            (Gamepad, Control::X, "Press the top button  (X)"),
            (Gamepad, Control::R2, "Press the R trigger  (R2)"),
            (Gamepad, Control::L3, "Press the left stick  (L3)"),
            (Gamepad, Control::LeftX, "Move the left stick right"),
            (Other, Control::Up, "Press Up"),
            (Other, Control::X, "Press X"),
        ] {
            assert_eq!(step_text(kind, control), text, "{kind:?}");
        }
    }

    #[test]
    fn a_change_asks_for_the_button_of_a_letter_or_an_end_of_a_stick() {
        use ControllerKind::*;
        for (kind, control, end, text) in [
            (
                Stick8,
                Control::R,
                None,
                "Press the button for top row 3  (R)",
            ),
            (Stick8, Control::L3, None, "Press the button for L3"),
            (Gamepad, Control::X, None, "Press the button for X"),
            (Stick8, Control::Down, None, "Press the lever down"),
            (
                Other,
                Control::LeftX,
                Some(AxisEnd::Minus),
                "Press left for the left stick",
            ),
            (
                Gamepad,
                Control::RightY,
                Some(AxisEnd::Plus),
                "Press down for the right stick",
            ),
        ] {
            assert_eq!(change_text(kind, control, end), text);
        }
    }

    #[test]
    fn the_question_of_an_input_with_a_letter_says_what_the_swap_gives() {
        let b = |text| Binding::parse(text).unwrap();
        let mut map = PlayerMap::new();
        for (control, text) in [(Control::L, "b4"), (Control::R, "b5"), (Control::A, "b2")] {
            map.set(control, Some(b(text))).unwrap();
        }
        for (control, text, title, message) in [
            (
                Control::R,
                "b4",
                "Button 4 is L",
                "Swap: Button 4 is R, Button 5 is L.",
            ),
            (
                Control::R3,
                "b2",
                "Button 2 is A",
                "Swap: Button 2 is R3, A has no input.",
            ),
            (
                Control::LeftX,
                "b4,b5",
                "Already in use",
                "Swap: Buttons 4 and 5 are Left stick X, L has no input, R has no input.",
            ),
        ] {
            let others: Vec<_> = map.shared_with(control, b(text)).collect();
            let swapped = map.swapped(control, b(text)).unwrap();
            assert_eq!(
                shared_text(control, b(text), &others, &swapped),
                (title.to_owned(), message.to_owned())
            );
        }
    }

    #[test]
    fn the_missing_controls_are_named_and_a_whole_map_lacks_nothing() {
        let mut map = PlayerMap::new();
        for (control, index) in [
            (Control::Up, 0),
            (Control::Down, 1),
            (Control::Right, 2),
            (Control::A, 3),
        ] {
            map.set(control, Some(Binding::Button(index))).unwrap();
        }
        assert_eq!(
            missing_text(&map),
            "Missing: Left, B.\n\nThe menus need the four directions, A and B."
        );
        map.set(Control::Left, Some(Binding::Button(4))).unwrap();
        map.set(Control::B, Some(Binding::Button(5))).unwrap();
        assert_eq!(missing_text(&map), "");
    }

    #[test]
    fn the_release_hint_takes_the_place_of_the_note_while_the_pad_is_held() {
        let mut held = prompt(Control::B, Some(GuidedNote::Taken(Control::A)));
        assert_eq!(prompt_note(&held), "That is A.");
        held.release = true;
        assert_eq!(prompt_note(&held), RELEASE_NOTE);
        assert_eq!(prompt_note(&prompt(Control::B, None)), "");
    }

    #[test]
    fn the_drawing_shows_the_target_the_done_places_and_the_places_to_come() {
        let mut map = PlayerMap::new();
        map.set(Control::Y, Some(Binding::Button(0))).unwrap();
        map.set(Control::X, Some(Binding::Button(3))).unwrap();
        let taken = prompt(Control::R, Some(GuidedNote::Taken(Control::Y)));
        let drawing = mapping_drawing(ControllerKind::Stick8, &map, &taken, 12);
        assert_eq!(drawing.part(PadLetter::Y), PartLook::Held);
        assert_eq!(drawing.part(PadLetter::X), PartLook::Done);
        assert_eq!(drawing.part(PadLetter::R), PartLook::Target);
        assert_eq!(drawing.part(PadLetter::L), PartLook::Unbound);
        assert_eq!(drawing.cells().len(), 0);

        let stick = Prompt {
            end: Some(AxisEnd::Minus),
            ..prompt(Control::LeftY, None)
        };
        let drawing = mapping_drawing(ControllerKind::Gamepad, &map, &stick, 12);
        assert_eq!(drawing.sticks[0].look, PartLook::Target);
        assert_eq!((drawing.sticks[0].x, drawing.sticks[0].y), (0, i16::MIN));

        let other = mapping_drawing(ControllerKind::Other, &map, &taken, 40);
        assert_eq!(other.cells().len(), 32, "the buttons that the app reads");
        assert_eq!(other.cells()[3].letter.as_str(), "X");
        assert_eq!(other.cells()[4].letter.as_str(), "");
    }

    /// The texts of `stage` on screen on both canvases are whole.
    fn fits(kind: ControllerKind, stage: MappingStage) {
        for form in [Form::Landscape, Form::Portrait] {
            let theme = neptron_ui::Theme::default();
            let mut screens = neptron_ui::screens::Screens::with_form(theme, form);
            let mut frame = neptron_ui::UiFrame::new();
            let mut snap = Snapshot::default();
            let mut view = PadMapping::new(MappingId(1), "USB Encoder", stage.clone(), 1);
            view.drawing = PadDrawing::new(draw_kind(kind));
            view.drawing.cell_count = 32;
            snap.pad_mapping = Some(view);
            screens.update(&snap, &[], &mut frame);
            let cut = frame.tree.rows().find(|r| r.clipped);
            assert!(cut.is_none(), "{kind:?} {form:?}: {cut:?} is cut");
        }
    }

    #[test]
    fn every_prompt_and_note_of_every_kind_fits_both_canvases() {
        for kind in KINDS {
            for control in guided_steps(ControllerKind::Other) {
                for note in [
                    GuidedNote::Taken(Control::RightX),
                    GuidedNote::NeedsStick,
                    GuidedNote::Skipped(Control::RightX),
                ] {
                    fits(
                        kind,
                        MappingStage::Step {
                            prompt: step_text(kind, *control),
                            step: 20,
                            steps: 20,
                            note: prompt_note(&prompt(*control, Some(note))),
                        },
                    );
                }
                let axis = neptron_input::is_axis(*control);
                fits(
                    kind,
                    MappingStage::Change {
                        prompt: change_text(kind, *control, axis.then_some(AxisEnd::Plus)),
                        now: now_text(Some("Hat 0 right, Hat 0 right")),
                    },
                );
            }
        }
        use Control::{Left, LeftX, Right, RightX, RightY, Up};
        let questions: [(&str, &[Control]); 3] = [
            ("h0left,h0right", &[Left, Right]),
            ("-a7", &[Left, Right, LeftX]),
            ("a6-,a7-", &[Up, Left, LeftX, RightY]),
        ];
        for (binding, others) in questions {
            let binding = Binding::parse(binding).unwrap();
            let (title, message) = shared_text(RightX, binding, others, &PlayerMap::new());
            fits(
                ControllerKind::Gamepad,
                MappingStage::Shared { title, message },
            );
        }
        let message = missing_text(&PlayerMap::new());
        fits(
            ControllerKind::Gamepad,
            MappingStage::Incomplete { message },
        );
    }
}
