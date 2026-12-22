//! The view of the test of a controller: what the test screen shows of the
//! model of the test (`neptron_input::PadTest`), its kind and the words of
//! the game. It decides the texts and the looks, and does no I/O. Every
//! text goes into fixed buffers, so a frame allocates nothing.

use core::fmt::Write;

use neptron_input::{
    Binding, ControllerKind, HatDirection, PAD_BUTTON_MAP, PadButton, PadFacts, PadMap,
    PadTest as Model, STICK_DEAD_ZONE, TestInput, test_bindings,
};
use neptron_types::Control;
use neptron_ui::snapshot::{
    DrawKind, LineTone, PAD_LETTERS, PAD_TEST_CELLS, PadDrawing, PadLetter, PadTest, PadTestId,
    PadTestLine, PartLook, StickView,
};
use neptron_ui::text::StackText;

/// What the core calls one RetroPad letter of the tested port, from its
/// input descriptors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameWord {
    /// The letter.
    pub letter: Control,
    /// The words of the game, as the core gives them.
    pub words: String,
}

/// The words of the game for the test of a controller: `None` when the
/// core gave no descriptor for the port, so the screen shows no `Game:`
/// line.
pub type GameWords = Option<Vec<GameWord>>;

/// What the screen needs beyond the model.
#[derive(Debug, Clone, Copy)]
pub struct TestFacts<'a> {
    /// The number of the test.
    pub id: u32,
    /// The player, from 1.
    pub player: u8,
    /// The name of the controller.
    pub name: &'a str,
    /// The kind of the controller.
    pub kind: ControllerKind,
    /// What the backend knows of it.
    pub pad: PadFacts,
    /// The words of the game, in a game.
    pub game: Option<&'a [GameWord]>,
}

/// The labels of the lines, in the order of the screen.
pub const LAST_LABEL: &str = "Last:";
/// The label of the words of the game.
pub const GAME_LABEL: &str = "Game:";
/// The label of the direction of a lever.
pub const LEVER_LABEL: &str = "Lever:";
/// The label of a note to act on.
pub const NOTE_LABEL: &str = "Note:";
/// The label of the axes of the kind `Other`.
pub const AXES_LABEL: &str = "Axes:";
/// The text of the words of a letter that the game does not use.
pub const NOT_USED: &str = "not used";
/// The text of an input with no letter.
pub const NOT_SET: &str = "not set";
/// The start of the name of a face button by the label on it.
const PRINTED: &str = "Marked ";
/// The notice when the tested controller goes away.
pub const TEST_GONE_NOTICE: &str = "The controller went away. The test ended.";

/// The letters in the order of their libretro joypad id, which is also
/// the order of [`PAD_LETTERS`].
pub const JOYPAD_LETTERS: [Control; 16] = [
    Control::B,
    Control::Y,
    Control::Select,
    Control::Start,
    Control::Up,
    Control::Down,
    Control::Left,
    Control::Right,
    Control::A,
    Control::X,
    Control::L,
    Control::R,
    Control::L2,
    Control::R2,
    Control::L3,
    Control::R3,
];

/// The names of the axes of the standard layout, in the order of the
/// state of a watched gamepad.
const STANDARD_AXIS_NAMES: [&str; 6] = [
    "Left stick X",
    "Left stick Y",
    "Right stick X",
    "Right stick Y",
    "L trigger",
    "R trigger",
];

/// The stick axes of a gamepad drawing: the letters of the x and the y
/// axis of each stick.
const STICK_LETTERS: [(Control, Control); 2] = [
    (Control::LeftX, Control::LeftY),
    (Control::RightX, Control::RightY),
];

type Line = StackText<{ neptron_ui::snapshot::PAD_TEST_LINE_BYTES }>;

/// The libretro joypad id of `letter`, or `None` for an axis.
pub fn joypad_id(letter: Control) -> Option<u32> {
    JOYPAD_LETTERS
        .iter()
        .position(|c| *c == letter)
        .and_then(|i| u32::try_from(i).ok())
}

/// The drawing of a kind.
pub fn draw_kind(kind: ControllerKind) -> DrawKind {
    match kind {
        ControllerKind::Gamepad => DrawKind::Gamepad,
        ControllerKind::Pad6 => DrawKind::Pad6,
        ControllerKind::Stick6 => DrawKind::Stick6,
        ControllerKind::Stick8 => DrawKind::Stick8,
        ControllerKind::Other => DrawKind::Other,
    }
}

/// The kind of a drawing.
pub fn kind_of_draw(kind: DrawKind) -> ControllerKind {
    match kind {
        DrawKind::Gamepad => ControllerKind::Gamepad,
        DrawKind::Pad6 => ControllerKind::Pad6,
        DrawKind::Stick6 => ControllerKind::Stick6,
        DrawKind::Stick8 => ControllerKind::Stick8,
        DrawKind::Other => ControllerKind::Other,
    }
}

/// The test screen of `model` at `now_ns`.
pub fn test_view(model: &Model, facts: &TestFacts<'_>, now_ns: u64) -> PadTest {
    let mut view = PadTest::new(PadTestId(facts.id), facts.player, draw_kind(facts.kind));
    view.name.push_cut(facts.name);
    view.drawing = live_drawing(model, facts.kind, now_ns);
    view.remaining_ns = model.remaining_ns(now_ns);
    let stuck = model.stuck(now_ns);
    let drift = model.drifting(now_ns);
    let mut lines = view.lines.iter_mut();
    let mut push = |label: &'static str, text: Line, tone: LineTone| {
        if let Some(slot) = lines.next() {
            *slot = PadTestLine { label, text, tone };
        }
    };
    let last = last_line(model, facts.kind, &facts.pad);
    push(LAST_LABEL, last, LineTone::Accent);
    if let Some(words) = game_line(model, facts.game) {
        push(GAME_LABEL, words, LineTone::Text);
    }
    if facts.kind.is_stick() {
        push(LEVER_LABEL, lever_line(model), LineTone::Dim);
    }
    if let Some(input) = stuck {
        push(
            NOTE_LABEL,
            stuck_line(model, input, &facts.pad),
            LineTone::Warning,
        );
    } else if let Some(axis) = drift {
        push(NOTE_LABEL, drift_line(model, axis), LineTone::Warning);
    }
    // The axes come last: they are the line that can go when there is no
    // room.
    if facts.kind == ControllerKind::Other {
        push(AXES_LABEL, axes_line(model), LineTone::Dim);
    }
    view
}

/// The drawing of a controller of `kind`, lit by the inputs that `model`
/// has now.
pub fn live_drawing(model: &Model, kind: ControllerKind, now_ns: u64) -> PadDrawing {
    let mut drawing = PadDrawing::new(draw_kind(kind));
    drawing.stick_dead_zone = STICK_DEAD_ZONE;
    let drift = model.drifting(now_ns);
    for (letter, control) in PAD_LETTERS.into_iter().zip(JOYPAD_LETTERS) {
        drawing.set_part(letter, part_look(model, kind, control, now_ns));
    }
    for (stick, (x, y)) in drawing.sticks.iter_mut().zip(STICK_LETTERS) {
        *stick = stick_view(model, (x, y), drift);
    }
    drawing.triggers = [
        model.travel_percent(Control::L2),
        model.travel_percent(Control::R2),
    ];
    if kind == ControllerKind::Other {
        fill_cells(&mut drawing, model, now_ns);
    }
    drawing
}

/// The look of the part of `letter`. A kind with no stick shows the left
/// stick on its lever or its D-pad, which sends it on some controllers.
fn part_look(model: &Model, kind: ControllerKind, letter: Control, now_ns: u64) -> PartLook {
    let input = model.input_of(letter);
    if input.is_some_and(|input| model.is_stuck(input, now_ns)) {
        return PartLook::Warning;
    }
    let stick = match letter {
        Control::Up | Control::Down => Control::LeftY,
        _ => Control::LeftX,
    };
    let by_stick = is_direction(letter) && has_no_stick(kind) && model.bound(stick);
    if model.held(letter) || (by_stick && model.direction_input(letter).is_some()) {
        PartLook::Held
    } else if input.is_some() || by_stick {
        PartLook::Rest
    } else {
        PartLook::Unbound
    }
}

/// True for a kind whose drawing has a lever or a D-pad and no stick.
fn has_no_stick(kind: ControllerKind) -> bool {
    kind.is_stick() || kind == ControllerKind::Pad6
}

fn stick_view(model: &Model, (x, y): (Control, Control), drift: Option<u8>) -> StickView {
    let (Some(vx), Some(vy)) = (model.stick(x), model.stick(y)) else {
        return StickView {
            x: 0,
            y: 0,
            look: PartLook::Unbound,
        };
    };
    let drifts = drift.is_some_and(|axis| {
        [x, y]
            .into_iter()
            .filter_map(|c| model.input_of(c))
            .any(|input| matches!(input, TestInput::Axis { index, .. } if index == axis))
    });
    StickView {
        x: vx,
        y: vy,
        look: if drifts {
            PartLook::Warning
        } else {
            PartLook::Rest
        },
    }
}

/// The boxes of the raw buttons of a controller of the kind `Other`.
fn fill_cells(drawing: &mut PadDrawing, model: &Model, now_ns: u64) {
    let buttons = model.state().counts().buttons;
    let mut count = 0u8;
    for (index, cell) in (0..buttons).zip(drawing.cells.iter_mut()) {
        let input = TestInput::Button(index);
        // `StackText` never fails; it drops what does not fit.
        let _ = write!(cell.raw, "B{index}");
        if let Some(letter) = model.letter_of(input) {
            cell.letter.push_cut(letter_name(letter));
        }
        cell.look = if model.is_stuck(input, now_ns) {
            PartLook::Warning
        } else if model.input_down(input) {
            PartLook::Held
        } else {
            PartLook::Rest
        };
        count += 1;
    }
    drawing.cell_count = count.min(u8::try_from(PAD_TEST_CELLS).unwrap_or(u8::MAX));
}

/// `Button 0 = Y, top row 1`; `Hat 0 left = Left, D-pad`; `Axis 5 = R2,
/// R trigger, 62 %`; `Left stick Y, -40 %`; `Button 13 = not set`. Empty
/// before the first input. A name that says the same as the one before it
/// is left out.
pub(crate) fn last_line(model: &Model, kind: ControllerKind, pad: &PadFacts) -> Line {
    let mut line = Line::new();
    let Some(input) = model.last() else {
        return line;
    };
    raw_name(model, input, pad, &mut line);
    let Some(letter) = model.letter_of(input) else {
        line.push_cut(" = ");
        line.push_cut(NOT_SET);
        return line;
    };
    let raw = line;
    let name = letter_name(letter);
    if !raw.as_str().eq_ignore_ascii_case(name) {
        line.push_cut(" = ");
        line.push_cut(name);
    }
    if let Some(place) = kind.place(letter) {
        let place = if is_direction(letter) {
            place.area
        } else {
            place.name
        };
        let said = [raw.as_str(), name]
            .into_iter()
            .any(|s| s.eq_ignore_ascii_case(place));
        if !said {
            line.push_cut(", ");
            line.push_cut(place);
        }
    }
    if let Some(percent) = model.axis_percent(input) {
        // `StackText` never fails; it drops what does not fit.
        let _ = write!(line, ", {percent} %");
    }
    line
}

/// The words of the game for the letter of the last input: `None` with no
/// descriptor for the port, or before an input with a letter.
fn game_line(model: &Model, game: Option<&[GameWord]>) -> Option<Line> {
    let words = game?;
    let letter = model.last().and_then(|input| model.letter_of(input))?;
    let mut line = Line::new();
    let said = words.iter().find(|w| w.letter == letter);
    line.push_cut(said.map_or(NOT_USED, |w| w.words.as_str()));
    Some(line)
}

/// `Hat 0, up` for the direction of the lever held now, whatever input
/// gives it, or `centre`.
fn lever_line(model: &Model) -> Line {
    let mut line = Line::new();
    let ways = [
        (Control::Up, "up"),
        (Control::Down, "down"),
        (Control::Left, "left"),
        (Control::Right, "right"),
    ];
    let mut first = true;
    for (letter, way) in ways {
        let Some(input) = model.direction_input(letter) else {
            continue;
        };
        if first {
            match input {
                // `StackText` never fails; it drops what does not fit.
                TestInput::Hat { index, .. } => {
                    let _ = write!(line, "Hat {index}");
                }
                TestInput::Button(_) if model.standard() => {
                    line.push_cut("D-pad");
                }
                _ => raw_name(model, input, &PadFacts::default(), &mut line),
            }
            line.push_cut(",");
            first = false;
        }
        line.push_cut(" ");
        line.push_cut(way);
    }
    if first {
        line.push_cut("centre");
    }
    line
}

/// The axes and the hats of a controller of the kind `Other`:
/// `-100, 28 %. Hats: up.`
fn axes_line(model: &Model) -> Line {
    let mut line = Line::new();
    let counts = model.state().counts();
    for index in 0..counts.axes {
        let value = i32::from(model.state().axis(index));
        let percent = (value * 100 / i32::from(i16::MAX)).max(-100);
        let sep = if index == 0 { "" } else { ", " };
        // `StackText` never fails; it drops what does not fit.
        let _ = write!(line, "{sep}{percent}");
    }
    line.push_cut(if counts.axes == 0 { "none." } else { " %." });
    line.push_cut(" Hats: ");
    for index in 0..counts.hats {
        let hat = model.state().hat(index);
        let way = HatDirection::ALL
            .into_iter()
            .find(|d| hat.has(d.bit()))
            .map_or("centre", direction_word);
        line.push_cut(if index == 0 { "" } else { ", " });
        line.push_cut(way);
    }
    line.push_cut(if counts.hats == 0 { "none." } else { "." });
    line
}

/// `South button (B) is stuck. Check the wire.`
fn stuck_line(model: &Model, input: TestInput, pad: &PadFacts) -> Line {
    let mut line = Line::new();
    raw_name(model, input, pad, &mut line);
    if let Some(letter) = model.letter_of(input) {
        line.push_cut(" (");
        line.push_cut(letter_name(letter));
        line.push_cut(")");
    }
    line.push_cut(" is stuck. Check the wire.");
    line
}

/// `Left stick Y drifts: 28 %.`
fn drift_line(model: &Model, axis: u8) -> Line {
    let mut line = Line::new();
    let value = model.state().axis(axis);
    let input = TestInput::Axis {
        index: axis,
        positive: value >= 0,
    };
    raw_name(model, input, &PadFacts::default(), &mut line);
    let percent = i32::from(value) * 100 / i32::from(i16::MAX);
    // `StackText` never fails; it drops what does not fit.
    let _ = write!(line, " drifts: {percent} %.");
    line
}

/// The raw name of `input`: the standard names for a pad that SDL knows
/// (`South button`, `Left stick Y`), the indices for any other.
fn raw_name(model: &Model, input: TestInput, pad: &PadFacts, out: &mut Line) {
    // `StackText` never fails; it drops what does not fit.
    let _ = match input {
        TestInput::Button(index) if model.standard() => {
            let button = PAD_BUTTON_MAP.get(usize::from(index));
            match button.and_then(|(_, letter)| pad.other_label(*letter)) {
                Some(label) => write!(out, "{PRINTED}{}", label.name()),
                None => {
                    let name = button.map_or("Button", |(button, _)| button_name(*button));
                    write!(out, "{name}")
                }
            }
        }
        TestInput::Axis { index, .. } if model.standard() => {
            let name = STANDARD_AXIS_NAMES
                .get(usize::from(index))
                .copied()
                .unwrap_or("Axis");
            write!(out, "{name}")
        }
        TestInput::Button(index) => write!(out, "Button {index}"),
        TestInput::Hat { index, direction } => {
            write!(out, "Hat {index} {}", direction_word(direction))
        }
        TestInput::Axis { index, .. } => write!(out, "Axis {index}"),
    };
}

/// The input of `letter` in `map`, as a row or a prompt names it, by the
/// names of the last input line. `None` for a letter with no input.
pub fn input_text(letter: Control, map: &PadMap, pad: &PadFacts) -> Option<String> {
    let binding = test_bindings(map).get(letter)?;
    if map.raw_reads().is_some() {
        return Some(binding_text(&binding));
    }
    if let Some(label) = pad.other_label(letter) {
        return Some(format!("{PRINTED}{}", label.name()));
    }
    let name = match binding {
        Binding::Button(index) => PAD_BUTTON_MAP
            .get(usize::from(index))
            .map(|(button, _)| button_name(*button)),
        Binding::HalfAxis { index, .. } | Binding::Stick { index, .. } => {
            STANDARD_AXIS_NAMES.get(usize::from(index)).copied()
        }
        Binding::Hat { .. } | Binding::Pair { .. } => None,
    };
    Some(name.map_or_else(|| binding_text(&binding), str::to_owned))
}

/// `binding` by its raw indices: `Button 4`, `Hat 0 up`, `Axis 2 +`,
/// `Buttons 4 and 5`.
pub fn binding_text(binding: &Binding) -> String {
    match *binding {
        Binding::Button(index) => format!("Button {index}"),
        Binding::Hat { index, direction } => {
            format!("Hat {index} {}", direction_word(direction))
        }
        Binding::HalfAxis {
            index, positive, ..
        } => format!("Axis {index} {}", if positive { '+' } else { '-' }),
        Binding::Stick { index, inverted } => {
            format!("Axis {index}{}", if inverted { " inverted" } else { "" })
        }
        Binding::Pair { minus, plus } => match (Binding::from(minus), Binding::from(plus)) {
            (Binding::Button(a), Binding::Button(b)) => format!("Buttons {a} and {b}"),
            (a, b) => format!("{}, {}", binding_text(&a), binding_text(&b)),
        },
    }
}

fn button_name(button: PadButton) -> &'static str {
    match button {
        PadButton::South => "South button",
        PadButton::East => "East button",
        PadButton::West => "West button",
        PadButton::North => "North button",
        PadButton::Back => "Back button",
        PadButton::Start => "Start button",
        PadButton::LeftShoulder => "Left shoulder",
        PadButton::RightShoulder => "Right shoulder",
        PadButton::LeftStick => "Left stick press",
        PadButton::RightStick => "Right stick press",
        PadButton::DPadUp => "D-pad up",
        PadButton::DPadDown => "D-pad down",
        PadButton::DPadLeft => "D-pad left",
        PadButton::DPadRight => "D-pad right",
        _ => "Button",
    }
}

fn direction_word(direction: HatDirection) -> &'static str {
    match direction {
        HatDirection::Up => "up",
        HatDirection::Right => "right",
        HatDirection::Down => "down",
        HatDirection::Left => "left",
    }
}

fn is_direction(letter: Control) -> bool {
    matches!(
        letter,
        Control::Up | Control::Down | Control::Left | Control::Right
    )
}

/// The RetroPad letter as the screen names it.
pub fn letter_name(letter: Control) -> &'static str {
    PAD_LETTERS
        .into_iter()
        .zip(JOYPAD_LETTERS)
        .find(|(_, c)| *c == letter)
        .map_or_else(|| axis_letter(letter), |(l, _)| PadLetter::name(l))
}

fn axis_letter(letter: Control) -> &'static str {
    match letter {
        Control::LeftX => "Left stick X",
        Control::LeftY => "Left stick Y",
        Control::RightX => "Right stick X",
        Control::RightY => "Right stick Y",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use neptron_input::{
        GenericLayout, HatState, JoystickCounts, PadLayout, PadMap, RawInput, RawReads, RawState,
        TEST_DRIFT_NS, TEST_STUCK_NS, Watched,
    };

    use super::*;

    const S: u64 = 1_000_000_000;
    const T0: u64 = 5 * S;

    fn encoder() -> Watched {
        let counts = JoystickCounts {
            buttons: 14,
            hats: 1,
            axes: 2,
        };
        Watched {
            layout: PadLayout::Joystick(counts),
            map: PadMap::Generic(GenericLayout::for_counts(counts).expect("a layout")),
            state: RawState::new(RawReads::clamped(14, 1, 2)),
        }
    }

    fn gamepad() -> Watched {
        Watched {
            layout: PadLayout::Gamepad(JoystickCounts {
                buttons: 15,
                hats: 1,
                axes: 6,
            }),
            map: PadMap::Known,
            state: RawState::new(RawReads {
                buttons: 14,
                hats: 0,
                axes: 6,
            }),
        }
    }

    fn facts(kind: ControllerKind, game: Option<&[GameWord]>) -> TestFacts<'_> {
        TestFacts {
            id: 3,
            player: 2,
            name: "Stick",
            kind,
            pad: PadFacts::default(),
            game,
        }
    }

    /// Opens a test of `pad` at [`T0`], applies `inputs` one frame later,
    /// and gives the view at `at`.
    fn view_after(
        mut pad: Watched,
        inputs: &[RawInput],
        kind: ControllerKind,
        game: Option<&[GameWord]>,
        at: u64,
    ) -> PadTest {
        let mut model = Model::new(T0);
        model.update(&pad, T0);
        for input in inputs {
            pad.state.apply(*input);
        }
        model.update(&pad, T0 + 1);
        model.update(&pad, at);
        test_view(&model, &facts(kind, game), at)
    }

    fn text(view: &PadTest, label: &str) -> Option<String> {
        view.lines
            .iter()
            .find(|l| l.label == label)
            .map(|l| l.text.as_str().to_owned())
    }

    fn button(index: u8) -> RawInput {
        RawInput::JoyButton {
            index,
            pressed: true,
        }
    }

    #[test]
    fn the_last_line_names_the_raw_input_the_letter_and_the_place() {
        let stick = ControllerKind::Stick8;
        let view = view_after(encoder(), &[button(0)], stick, None, T0 + 2);
        assert_eq!(
            text(&view, LAST_LABEL).as_deref(),
            Some("Button 0 = Y, top row 1")
        );
        assert_eq!(view.drawing.part(PadLetter::Y), PartLook::Held);
        assert_eq!(view.drawing.part(PadLetter::X), PartLook::Rest);
        assert_eq!(view.drawing.kind, DrawKind::Stick8);
        assert_eq!((view.id, view.player), (PadTestId(3), 2));

        let view = view_after(encoder(), &[button(13)], stick, None, T0 + 2);
        assert_eq!(
            text(&view, LAST_LABEL).as_deref(),
            Some("Button 13 = not set")
        );

        let hat = RawInput::JoyHat {
            index: 0,
            hat: HatState(HatState::LEFT),
        };
        let view = view_after(encoder(), &[hat], stick, None, T0 + 2);
        assert_eq!(
            text(&view, LAST_LABEL).as_deref(),
            Some("Hat 0 left = Left, lever")
        );
        assert_eq!(text(&view, LEVER_LABEL).as_deref(), Some("Hat 0, left"));

        let view = view_after(encoder(), &[], stick, None, T0 + 2);
        assert_eq!(text(&view, LAST_LABEL).as_deref(), Some(""));
        assert_eq!(text(&view, LEVER_LABEL).as_deref(), Some("centre"));
    }

    #[test]
    fn a_known_pad_has_the_names_of_the_standard_layout() {
        let pad = ControllerKind::Gamepad;
        let view = view_after(gamepad(), &[button(0)], pad, None, T0 + 2);
        assert_eq!(
            text(&view, LAST_LABEL).as_deref(),
            Some("South button = B, bottom button")
        );
        let trigger = RawInput::JoyAxis {
            index: 5,
            value: 20_316,
        };
        let view = view_after(gamepad(), &[trigger], pad, None, T0 + 2);
        assert_eq!(
            text(&view, LAST_LABEL).as_deref(),
            Some("R trigger = R2, 62 %")
        );
        assert_eq!(view.drawing.triggers, [0, 62]);
        assert_eq!(view.drawing.part(PadLetter::R2), PartLook::Held);
        let stick = RawInput::JoyAxis {
            index: 1,
            value: -13_107,
        };
        let view = view_after(gamepad(), &[stick], pad, None, T0 + 2);
        assert_eq!(view.drawing.sticks[0].y, -13_107);
        assert_eq!(view.drawing.sticks[0].look, PartLook::Rest);
        assert_eq!(
            text(&view, LAST_LABEL).as_deref(),
            Some("Left stick Y, -40 %")
        );
    }

    #[test]
    fn a_button_has_the_name_printed_on_it_when_it_is_not_the_letter() {
        use neptron_input::PrintedLabel as P;
        let xbox = PadFacts {
            labels: [P::A, P::B, P::X, P::Y].map(Some),
            ..PadFacts::default()
        };
        let mut pad = gamepad();
        let mut model = Model::new(T0);
        model.update(&pad, T0);
        pad.state.apply(button(0));
        model.update(&pad, T0 + 1);
        let line = last_line(&model, ControllerKind::Gamepad, &xbox);
        assert_eq!(line.as_str(), "Marked A = B, bottom button");
        let text = |letter, map: &PadMap| input_text(letter, map, &xbox);
        assert_eq!(
            text(Control::X, &PadMap::Known).as_deref(),
            Some("Marked Y")
        );
        assert_eq!(
            text(Control::L, &PadMap::Known).as_deref(),
            Some("Left shoulder")
        );
        assert_eq!(
            text(Control::L2, &PadMap::Known).as_deref(),
            Some("L trigger")
        );
        assert_eq!(
            input_text(Control::B, &PadMap::Known, &PadFacts::default()).as_deref(),
            Some("South button"),
            "no label that is known"
        );
    }

    #[test]
    fn each_binding_reads_as_words() {
        for (binding, words) in [
            ("b3", "Button 3"),
            ("h1left", "Hat 1 left"),
            ("a2-", "Axis 2 -"),
            ("a4+full", "Axis 4 +"),
            ("a0", "Axis 0"),
            ("-a1", "Axis 1 inverted"),
            ("b4,b5", "Buttons 4 and 5"),
            ("h0left,b5", "Hat 0 left, Button 5"),
        ] {
            let binding = Binding::parse(binding).expect("a binding");
            assert_eq!(binding_text(&binding), words);
        }
    }

    #[test]
    fn a_generic_layout_names_the_indices_of_its_pad() {
        let map = |buttons, hats, axes| {
            let counts = JoystickCounts {
                buttons,
                hats,
                axes,
            };
            PadMap::Generic(GenericLayout::for_counts(counts).expect("a layout"))
        };
        let text = |letter, map: &PadMap| input_text(letter, map, &PadFacts::default());
        let full = map(13, 1, 4);
        assert_eq!(text(Control::A, &full).as_deref(), Some("Button 2"));
        assert_eq!(text(Control::Up, &full).as_deref(), Some("Hat 0 up"));
        assert_eq!(text(Control::RightY, &full).as_deref(), Some("Axis 3"));
        let few = map(4, 0, 2);
        assert_eq!(text(Control::Start, &few), None);
        assert_eq!(text(Control::Left, &few).as_deref(), Some("Axis 0 -"));
        assert_eq!(text(Control::Down, &few).as_deref(), Some("Axis 1 +"));
        assert_eq!(text(Control::LeftX, &few).as_deref(), Some("Axis 0"));
    }

    #[test]
    fn a_letter_with_no_input_is_drawn_as_such() {
        let view = view_after(encoder(), &[], ControllerKind::Stick8, None, T0 + 2);
        // The two axes of the encoder are the left stick: it has no right
        // stick.
        assert_eq!(view.drawing.sticks[1].look, PartLook::Unbound);
        let joystick = JoystickCounts {
            buttons: 4,
            hats: 1,
            axes: 0,
        };
        let pad = Watched {
            layout: PadLayout::Joystick(joystick),
            map: PadMap::Generic(GenericLayout::for_counts(joystick).expect("a layout")),
            state: RawState::new(RawReads::clamped(4, 1, 0)),
        };
        let view = view_after(pad, &[], ControllerKind::Stick6, None, T0 + 2);
        assert_eq!(view.drawing.part(PadLetter::Start), PartLook::Unbound);
        assert_eq!(view.drawing.part(PadLetter::Y), PartLook::Rest);
    }

    #[test]
    fn a_stuck_button_and_a_drifting_stick_get_their_note() {
        let mut pad = encoder();
        pad.state.apply(button(2));
        let mut model = Model::new(T0);
        model.update(&pad, T0);
        let at = T0 + TEST_STUCK_NS;
        model.update(&pad, at);
        let view = test_view(&model, &facts(ControllerKind::Stick8, None), at);
        assert_eq!(view.drawing.part(PadLetter::A), PartLook::Warning);
        assert_eq!(
            text(&view, NOTE_LABEL).as_deref(),
            Some("Button 2 (A) is stuck. Check the wire.")
        );
        let early = test_view(&model, &facts(ControllerKind::Stick8, None), at - 1);
        assert_eq!(text(&early, NOTE_LABEL), None);

        let drift = RawInput::JoyAxis {
            index: 1,
            value: 9_200,
        };
        let view = view_after(
            gamepad(),
            &[drift],
            ControllerKind::Gamepad,
            None,
            T0 + 1 + TEST_DRIFT_NS,
        );
        assert_eq!(
            text(&view, NOTE_LABEL).as_deref(),
            Some("Left stick Y drifts: 28 %.")
        );
        assert_eq!(view.drawing.sticks[0].look, PartLook::Warning);
    }

    #[test]
    fn the_game_line_gives_the_words_of_the_core_or_is_absent() {
        let words = [GameWord {
            letter: Control::Y,
            words: "Weak Punch".to_owned(),
        }];
        let stick = ControllerKind::Stick8;
        let view = view_after(encoder(), &[button(0)], stick, Some(&words), T0 + 2);
        assert_eq!(text(&view, GAME_LABEL).as_deref(), Some("Weak Punch"));
        assert_eq!(view.lines[1].label, GAME_LABEL, "it follows the last line");
        let view = view_after(encoder(), &[button(1)], stick, Some(&words), T0 + 2);
        assert_eq!(text(&view, GAME_LABEL).as_deref(), Some(NOT_USED));
        let view = view_after(encoder(), &[button(0)], stick, None, T0 + 2);
        assert_eq!(text(&view, GAME_LABEL), None);
        let view = view_after(encoder(), &[], stick, Some(&words), T0 + 2);
        assert_eq!(text(&view, GAME_LABEL), None, "no letter yet");
    }

    #[test]
    fn the_kind_other_lists_each_raw_button_with_its_letter() {
        let counts = JoystickCounts {
            buttons: 16,
            hats: 0,
            axes: 0,
        };
        let pad = Watched {
            layout: PadLayout::Joystick(counts),
            map: PadMap::Player(neptron_input::PlayerMap::new()),
            state: RawState::new(RawReads::clamped(16, 0, 0)),
        };
        let view = view_after(pad, &[button(14)], ControllerKind::Other, None, T0 + 2);
        assert_eq!(view.drawing.cells().len(), 16);
        assert_eq!(view.drawing.cells()[14].raw.as_str(), "B14");
        assert_eq!(view.drawing.cells()[14].look, PartLook::Held);
        assert_eq!(view.drawing.cells()[3].letter.as_str(), "");
        assert_eq!(
            text(&view, AXES_LABEL).as_deref(),
            Some("none. Hats: none.")
        );
        assert_eq!(
            text(&view, LAST_LABEL).as_deref(),
            Some("Button 14 = not set")
        );
    }

    fn joystick(buttons: u8, hats: u8, axes: u8) -> Watched {
        let counts = JoystickCounts {
            buttons: u32::from(buttons),
            hats: u32::from(hats),
            axes: u32::from(axes),
        };
        Watched {
            layout: PadLayout::Joystick(counts),
            map: PadMap::Generic(GenericLayout::for_counts(counts).expect("a layout")),
            state: RawState::new(RawReads {
                buttons,
                hats,
                axes,
            }),
        }
    }

    fn axis(index: u8, value: i16) -> RawInput {
        RawInput::JoyAxis { index, value }
    }

    #[test]
    fn the_release_of_a_lever_on_axes_keeps_its_direction() {
        let mut pad = joystick(12, 0, 2);
        let mut model = Model::new(T0);
        model.update(&pad, T0);
        pad.state.apply(axis(1, -32_768));
        model.update(&pad, T0 + 1);
        let facts = facts(ControllerKind::Stick8, None);
        let view = test_view(&model, &facts, T0 + 1);
        assert_eq!(
            text(&view, LAST_LABEL).as_deref(),
            Some("Axis 1 = Up, lever, 100 %")
        );
        assert_eq!(text(&view, LEVER_LABEL).as_deref(), Some("Axis 1, up"));
        pad.state.apply(axis(1, 0));
        model.update(&pad, T0 + 2);
        let view = test_view(&model, &facts, T0 + 2);
        assert_eq!(
            text(&view, LAST_LABEL).as_deref(),
            Some("Axis 1 = Up, lever, 0 %")
        );
        assert_eq!(text(&view, LEVER_LABEL).as_deref(), Some("centre"));
    }

    #[test]
    fn a_lever_that_sends_the_left_stick_or_the_d_pad_shows_its_direction() {
        for kind in [
            ControllerKind::Stick6,
            ControllerKind::Stick8,
            ControllerKind::Pad6,
        ] {
            let ways = [axis(0, 32_767), axis(1, -32_768)];
            let view = view_after(gamepad(), &ways, kind, None, T0 + 2);
            assert_eq!(view.drawing.part(PadLetter::Up), PartLook::Held, "{kind:?}");
            assert_eq!(view.drawing.part(PadLetter::Right), PartLook::Held);
            assert_eq!(view.drawing.part(PadLetter::Down), PartLook::Rest);
            if kind.is_stick() {
                assert_eq!(
                    text(&view, LEVER_LABEL).as_deref(),
                    Some("Left stick Y, up right")
                );
            }
        }
        let stick = ControllerKind::Stick8;
        let view = view_after(gamepad(), &[button(10)], stick, None, T0 + 2);
        assert_eq!(text(&view, LEVER_LABEL).as_deref(), Some("D-pad, up"));

        let way = [axis(1, -32_768)];
        let view = view_after(gamepad(), &way, ControllerKind::Gamepad, None, T0 + 2);
        assert_eq!(
            view.drawing.part(PadLetter::Up),
            PartLook::Rest,
            "a gamepad draws its stick apart from its D-pad"
        );
    }

    #[test]
    fn the_grid_has_every_button_that_the_model_reads() {
        let pad = joystick(neptron_input::MAX_RAW_BUTTONS, 1, 2);
        let view = view_after(pad, &[button(31)], ControllerKind::Other, None, T0 + 2);
        assert_eq!(view.drawing.cells().len(), 32);
        assert_eq!(view.drawing.cells()[31].raw.as_str(), "B31");
        assert_eq!(view.drawing.cells()[31].look, PartLook::Held);
    }

    #[test]
    fn the_axes_line_holds_the_most_axes_and_hats_of_a_pad() {
        let ends: Vec<_> = (0..8).map(|i| axis(i, -32_768)).collect();
        let view = view_after(
            joystick(32, 4, 8),
            &ends,
            ControllerKind::Other,
            None,
            T0 + 2,
        );
        assert_eq!(
            text(&view, AXES_LABEL).as_deref(),
            Some(
                "-100, -100, -100, -100, -100, -100, -100, -100 %. Hats: centre, centre, centre, centre."
            )
        );
    }

    /// Every note and every last line of each kind, for the inputs of a
    /// known pad and of a joystick with the most inputs under a map that
    /// gives button 31 each letter.
    fn every_text(kind: ControllerKind) -> Vec<PadTest> {
        let mut pads = vec![gamepad(), joystick(32, 4, 8)];
        for letter in JOYPAD_LETTERS {
            let mut player = neptron_input::PlayerMap::new();
            player
                .set(letter, Some(neptron_input::Binding::Button(31)))
                .expect("a button for a letter");
            pads.push(Watched {
                map: PadMap::Player(player),
                ..joystick(32, 4, 8)
            });
        }
        let game = [GameWord {
            letter: Control::Y,
            words: "Weak Punch".to_owned(),
        }];
        let mut views = Vec::new();
        for pad in pads {
            let counts = pad.state.counts();
            let buttons = (0..counts.buttons).map(button);
            let hats = (0..counts.hats).flat_map(|index| {
                HatDirection::ALL.map(|d| RawInput::JoyHat {
                    index,
                    hat: HatState(d.bit()),
                })
            });
            for input in buttons.chain(hats) {
                let mut stuck = pad;
                stuck.state.apply(input);
                let mut model = Model::new(T0);
                model.update(&pad, T0 - 1);
                model.update(&stuck, T0);
                let last = test_view(&model, &facts(kind, Some(&game)), T0);
                let at = T0 + TEST_STUCK_NS;
                let mut model = Model::new(T0);
                model.update(&stuck, T0);
                let mut view = test_view(&model, &facts(kind, Some(&game)), at);
                assert!(text(&view, NOTE_LABEL).is_some(), "{input:?}");
                if let Some(line) = view.lines.iter_mut().find(|l| l.label == LAST_LABEL) {
                    line.text = last.lines[0].text;
                }
                views.push(view);
            }
            for index in 0..counts.axes {
                let at = T0 + 1 + TEST_DRIFT_NS;
                let view = view_after(pad, &[axis(index, -29_900)], kind, Some(&game), at);
                views.push(view);
            }
        }
        views
    }

    #[test]
    fn no_line_of_any_place_of_any_kind_is_cut_on_either_canvas() {
        use neptron_ui::metrics::Form;
        use neptron_ui::snapshot::Snapshot;

        for kind in neptron_input::KINDS {
            for form in [Form::Landscape, Form::Portrait] {
                let mut screens =
                    neptron_ui::screens::Screens::with_form(neptron_ui::Theme::default(), form);
                let mut frame = neptron_ui::UiFrame::new();
                let mut snap = Snapshot::default();
                for mut view in every_text(kind) {
                    if text(&view, GAME_LABEL).is_none() {
                        let free = view.lines.last().map(|l| l.label);
                        assert_eq!(free, Some(""), "{kind:?} has a line too many");
                        view.lines[1..].rotate_right(1);
                        view.lines[1] = PadTestLine {
                            label: GAME_LABEL,
                            text: Line::new(),
                            tone: LineTone::Text,
                        };
                        view.lines[1].text.push_cut(NOT_USED);
                    }
                    snap.pad_test = Some(view);
                    screens.update(&snap, &[], &mut frame);
                    let shown: Vec<_> = frame.tree.rows().collect();
                    let axes = text(&view, AXES_LABEL).unwrap_or_default();
                    let cut = shown.iter().find(|r| r.clipped && !axes.contains(r.label));
                    assert!(cut.is_none(), "{kind:?} {form:?}: {cut:?} is cut");
                    for line in view.lines.iter().filter(|l| !l.label.is_empty()) {
                        if line.label == AXES_LABEL {
                            continue;
                        }
                        let said = line.text.as_str();
                        assert!(!said.contains('…') && !said.ends_with("..."), "{said}");
                        assert!(
                            said.len() < neptron_ui::snapshot::PAD_TEST_LINE_BYTES,
                            "{said} fills its buffer"
                        );
                        assert!(
                            shown.iter().any(|r| r.label == line.label),
                            "{kind:?} {form:?}: no room for {} {said}",
                            line.label
                        );
                        for word in said.split(' ').filter(|w| !w.is_empty()) {
                            assert!(
                                shown.iter().any(|r| r.label.contains(word) && !r.clipped),
                                "{kind:?} {form:?}: {word} of {said} is cut"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_libretro_ids_follow_the_order_of_the_letters() {
        assert_eq!(joypad_id(Control::B), Some(0));
        assert_eq!(joypad_id(Control::A), Some(8));
        assert_eq!(joypad_id(Control::R3), Some(15));
        assert_eq!(joypad_id(Control::LeftX), None);
        for (letter, control) in PAD_LETTERS.into_iter().zip(JOYPAD_LETTERS) {
            assert_eq!(letter.name(), letter_name(control));
        }
    }
}
