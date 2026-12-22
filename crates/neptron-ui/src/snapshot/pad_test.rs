//! The test screen of a controller in the snapshot: fixed values that the
//! app updates in place, so a frame of the test allocates nothing.

use crate::text::StackText;

use super::PageId;

/// The longest name of a controller on the test screen, in bytes.
pub const PAD_TEST_NAME_BYTES: usize = 48;
/// The longest text of a line of the test screen, in bytes.
pub const PAD_TEST_LINE_BYTES: usize = 96;
/// The most raw inputs that the grid of the kind `Other` shows: every
/// button that the app reads of a controller.
pub const PAD_TEST_CELLS: usize = 32;
/// The lines of text under the drawing.
pub const PAD_TEST_LINES: usize = 4;

/// The number of a test, given by the app. Each test gets a new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct PadTestId(pub u32);

/// The drawing of a controller: one per kind of controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum DrawKind {
    /// A D-pad, four face buttons, shoulders, triggers and two sticks.
    #[default]
    Gamepad,
    /// A D-pad and two rows of three buttons, with Mode and Start.
    Pad6,
    /// A lever and two rows of three buttons.
    Stick6,
    /// A lever and two rows of four buttons.
    Stick8,
    /// No drawing: a grid of the raw inputs.
    Other,
}

/// Every drawing, in the order of a list.
pub const DRAW_KINDS: [DrawKind; 5] = [
    DrawKind::Gamepad,
    DrawKind::Pad6,
    DrawKind::Stick6,
    DrawKind::Stick8,
    DrawKind::Other,
];

/// A button of the RetroPad: a part of a drawing. The order is the order
/// of the libretro ids.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PadLetter {
    /// B.
    B,
    /// Y.
    Y,
    /// Select.
    Select,
    /// Start.
    Start,
    /// Up.
    Up,
    /// Down.
    Down,
    /// Left.
    Left,
    /// Right.
    Right,
    /// A.
    A,
    /// X.
    X,
    /// L.
    L,
    /// R.
    R,
    /// L2.
    L2,
    /// R2.
    R2,
    /// L3, the press of the left stick.
    L3,
    /// R3, the press of the right stick.
    R3,
}

/// Every letter, in the order of [`PadTest::parts`].
pub const PAD_LETTERS: [PadLetter; 16] = [
    PadLetter::B,
    PadLetter::Y,
    PadLetter::Select,
    PadLetter::Start,
    PadLetter::Up,
    PadLetter::Down,
    PadLetter::Left,
    PadLetter::Right,
    PadLetter::A,
    PadLetter::X,
    PadLetter::L,
    PadLetter::R,
    PadLetter::L2,
    PadLetter::R2,
    PadLetter::L3,
    PadLetter::R3,
];

/// How a part of a drawing looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum PartLook {
    /// At rest: a filled block in a dark tone with its letter.
    #[default]
    Rest,
    /// Held now: the focus colour.
    Held,
    /// Stuck or drifting: the warning colour.
    Warning,
    /// The letter has no input, or no input yet in a mapping: an outline
    /// with a dim letter.
    Unbound,
    /// The place that the prompt asks for: the accent colour.
    Target,
    /// A place that the mapping has done: a filled block in a mid tone.
    Done,
}

/// A stick of a gamepad drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct StickView {
    /// The horizontal value, -32768 to 32767. Negative is left.
    pub x: i16,
    /// The vertical value, -32768 to 32767. Negative is up.
    pub y: i16,
    /// `Held` while its press is down, `Warning` when it drifts, `Unbound`
    /// when the stick has no input.
    pub look: PartLook,
}

/// One raw input in the grid of the kind `Other`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct PadTestCell {
    /// The short raw name: `B8`.
    pub raw: StackText<4>,
    /// The letter: `Select`; empty for no letter, which the box shows as
    /// `none`.
    pub letter: StackText<8>,
    /// How the box looks.
    pub look: PartLook,
}

/// The colour of the text of a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum LineTone {
    /// The accent colour: the last input.
    Accent,
    /// The text colour: the words of the game.
    #[default]
    Text,
    /// The dim colour: a detail.
    Dim,
    /// The warning colour: a note to act on.
    Warning,
}

/// One line of text under the drawing: a label and its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct PadTestLine {
    /// The label, such as `Last:`. Empty for no line.
    pub label: &'static str,
    /// The text. It wraps under the label.
    pub text: StackText<PAD_TEST_LINE_BYTES>,
    /// The colour of the text.
    pub tone: LineTone,
}

/// The drawing of a controller and the look of each of its parts: the
/// picture that the test, the page of a controller and the mapping share.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PadDrawing {
    /// The shape.
    pub kind: DrawKind,
    /// The look of each letter, in the order of [`PAD_LETTERS`]. A letter
    /// that the drawing has no place for shows in a line under it.
    pub parts: [PartLook; PAD_LETTERS.len()],
    /// The left and the right stick.
    pub sticks: [StickView; 2],
    /// The dead zone of a stick, in axis units: the square in its box.
    pub stick_dead_zone: i16,
    /// The travel of L2 and R2 in percent, 0 to 100.
    pub triggers: [u8; 2],
    /// The raw inputs of the kind `Other`, from the first.
    pub cells: [PadTestCell; PAD_TEST_CELLS],
    /// The cells in use.
    pub cell_count: u8,
}

/// The test screen of a controller, as the app reads the pad. The UI draws
/// it and decides nothing about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PadTest {
    /// The test. Each test gets a new id.
    pub id: PadTestId,
    /// The player of the controller, from 1; 0 for a controller that
    /// plays on no player port.
    pub player: u8,
    /// The name of the controller.
    pub name: StackText<PAD_TEST_NAME_BYTES>,
    /// The drawing, lit by the inputs held now.
    pub drawing: PadDrawing,
    /// The lines under the drawing. A line with no label is not drawn.
    pub lines: [PadTestLine; PAD_TEST_LINES],
    /// Time left before the test leaves with no input, in nanoseconds.
    pub remaining_ns: u64,
}

/// The head of the page of a controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PadPage {
    /// The page that shows it.
    pub page: PageId,
    /// The name of the controller.
    pub name: StackText<PAD_TEST_NAME_BYTES>,
    /// Where the map comes from: `Layout: built-in`.
    pub layout: StackText<PAD_TEST_NAME_BYTES>,
    /// The drawing, lit by the inputs held now.
    pub drawing: PadDrawing,
}

/// The longest name of a game letter in a drawing, in bytes. A button of a
/// stick has room for 3 characters, a face button of a gamepad for 2.
pub const PAD_NAME_BYTES: usize = 8;

/// The letters of a game on the places of a controller: the text that each
/// part of a drawing shows in place of the letter of the controller. A part
/// that the game does not use has an empty text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct PadNames([StackText<PAD_NAME_BYTES>; PAD_LETTERS.len()]);

/// What an option of a layout choice gives: the drawing of the controller
/// with the letters of the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct LayoutPicture {
    /// The line under the drawing: `Player 1: Qanba Drone 2`.
    pub pad: StackText<PAD_TEST_NAME_BYTES>,
    /// The drawing. A part that the game does not use has no input.
    pub drawing: PadDrawing,
    /// The letters of the game by the letter of the controller that feeds
    /// them.
    pub names: PadNames,
}

/// A control in a row of the page of a controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PadControl {
    /// A button.
    Letter(PadLetter),
    /// An axis of the left stick.
    LeftStick,
    /// An axis of the right stick.
    RightStick,
}

/// The control of a row and its place on the controller.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PadRow {
    /// The control.
    pub control: PadControl,
    /// The place: `Top row 1`. Empty for a control with no place, or with
    /// a place that has the name of the letter.
    pub place: String,
}

/// The button of a row of an action of a game: the letter of the
/// controller that does it and its place.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ActionButton {
    /// The letter: `R2`. Empty for a control whose place says it, such as
    /// `Start`, and for an action with no button.
    pub letter: String,
    /// The place: `top row 3`, or `none`. Empty for a letter with no place.
    pub place: String,
}

impl DrawKind {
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
}

impl PadLetter {
    /// The letter as the drawing shows it.
    pub fn name(self) -> &'static str {
        match self {
            Self::B => "B",
            Self::Y => "Y",
            Self::Select => "Select",
            Self::Start => "Start",
            Self::Up => "Up",
            Self::Down => "Down",
            Self::Left => "Left",
            Self::Right => "Right",
            Self::A => "A",
            Self::X => "X",
            Self::L => "L",
            Self::R => "R",
            Self::L2 => "L2",
            Self::R2 => "R2",
            Self::L3 => "L3",
            Self::R3 => "R3",
        }
    }

    fn index(self) -> usize {
        PAD_LETTERS.iter().position(|l| *l == self).unwrap_or(0)
    }
}

impl PadTest {
    /// A test with its id, the player and the drawing, every part at rest
    /// and no line.
    pub fn new(id: PadTestId, player: u8, kind: DrawKind) -> Self {
        Self {
            id,
            player,
            name: StackText::new(),
            drawing: PadDrawing::new(kind),
            lines: [PadTestLine::default(); PAD_TEST_LINES],
            remaining_ns: 0,
        }
    }
}

impl PadPage {
    /// The head of `page` for the controller `name`.
    pub fn new(page: PageId, name: &str, layout: &str, drawing: PadDrawing) -> Self {
        let mut head = Self {
            page,
            name: StackText::new(),
            layout: StackText::new(),
            drawing,
        };
        head.name.push_cut(name);
        head.layout.push_cut(layout);
        head
    }
}

impl PadNames {
    /// The text on the part of `letter`.
    pub fn get(&self, letter: PadLetter) -> &str {
        self.0.get(letter.index()).map_or("", StackText::as_str)
    }

    /// Puts `name` on the part of `letter`.
    pub fn set(&mut self, letter: PadLetter, name: &str) {
        if let Some(slot) = self.0.get_mut(letter.index()) {
            slot.clear();
            slot.push_cut(name);
        }
    }
}

impl LayoutPicture {
    /// The picture of a layout for the controller of the line `pad`.
    pub fn new(pad: &str, drawing: PadDrawing, names: PadNames) -> Self {
        let mut picture = Self {
            pad: StackText::new(),
            drawing,
            names,
        };
        picture.pad.push_cut(pad);
        picture
    }
}

impl Default for PadDrawing {
    fn default() -> Self {
        Self::new(DrawKind::default())
    }
}

impl PadDrawing {
    /// The drawing of `kind` with every part at rest and no cell.
    pub fn new(kind: DrawKind) -> Self {
        Self {
            kind,
            parts: [PartLook::Rest; PAD_LETTERS.len()],
            sticks: [StickView::default(); 2],
            stick_dead_zone: 0,
            triggers: [0; 2],
            cells: [PadTestCell::default(); PAD_TEST_CELLS],
            cell_count: 0,
        }
    }

    /// The look of `letter`.
    pub fn part(&self, letter: PadLetter) -> PartLook {
        self.parts.get(letter.index()).copied().unwrap_or_default()
    }

    /// Sets the look of `letter`.
    pub fn set_part(&mut self, letter: PadLetter, look: PartLook) {
        if let Some(slot) = self.parts.get_mut(letter.index()) {
            *slot = look;
        }
    }

    /// True while an input of `control` is held.
    pub fn is_held(&self, control: PadControl) -> bool {
        let moved = |stick: StickView| {
            let dead = self.stick_dead_zone.max(0).unsigned_abs();
            stick.x.unsigned_abs() > dead || stick.y.unsigned_abs() > dead
        };
        let [left, right] = self.sticks;
        match control {
            PadControl::Letter(letter) => self.part(letter) == PartLook::Held,
            PadControl::LeftStick => moved(left),
            PadControl::RightStick => moved(right),
        }
    }

    /// The cells in use.
    pub fn cells(&self) -> &[PadTestCell] {
        let count = usize::from(self.cell_count).min(PAD_TEST_CELLS);
        self.cells.get(..count).unwrap_or(&[])
    }
}
