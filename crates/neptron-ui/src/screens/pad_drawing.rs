//! The drawings of the kinds of a controller: a fixed layout of named
//! parts for each kind, drawn as blocks of rectangles in the way of the
//! icons. Each part is at least 2 pixels on each side, and every outline
//! is 2 pixels, so an interlaced picture shows each part in both fields.

use core::fmt::Write;

use crate::frame::UiFrame;
use crate::geom::{Color, Rect};
use crate::snapshot::{
    DrawKind, PAD_LETTERS, PadDrawing, PadLetter, PadNames, PartLook, StickView,
};
use crate::text::{self, Align, StackText};
use crate::theme::Theme;
use crate::tree::{TreeRow, WidgetKind};

use super::chrome::offset;

/// What a drawing shows beyond its parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Detail {
    /// The values of a test: the dead zone and the percent of each stick,
    /// the travel and the threshold of each trigger.
    Values,
    /// The parts and their letters alone.
    Letters,
}

/// The size of a drawing in pixels: the room it takes on the screen.
pub(super) fn size(test: &PadDrawing, width: u32, detail: Detail) -> (u32, u32) {
    let cells = test.cells().len();
    match test.kind {
        DrawKind::Stick8 => (stick_width(4), STICK_H_PX),
        DrawKind::Stick6 => (stick_width(3), STICK_H_PX),
        DrawKind::Pad6 => (PAD6_W_PX, PAD6_H_PX),
        DrawKind::Gamepad if detail == Detail::Letters => (GAMEPAD_W_PX, GAMEPAD_PLAIN_H_PX),
        DrawKind::Gamepad => (GAMEPAD_W_PX, GAMEPAD_H_PX),
        DrawKind::Other => {
            let grid = Grid::of(cells, width);
            let rows = u32::try_from(cells)
                .unwrap_or(u32::MAX)
                .div_ceil(grid.columns);
            (
                width,
                rows.saturating_mul(grid.pitch)
                    .saturating_sub(grid.pitch - grid.cell_h),
            )
        }
    }
}

/// Draws the drawing of `test` with its top-left corner at `at`, in an
/// area `width` pixels wide for the grid.
pub(super) fn draw(
    frame: &mut UiFrame,
    theme: &Theme,
    test: &PadDrawing,
    (x, y): (i32, i32),
    width: u32,
    detail: Detail,
) {
    draw_parts(
        frame,
        test,
        (x, y),
        width,
        &Pen {
            theme,
            detail,
            names: None,
        },
    );
}

/// Draws the drawing of `test` as [`draw`] does, with the letters of a game
/// in place of the letters of the controller.
pub(super) fn draw_named(
    frame: &mut UiFrame,
    theme: &Theme,
    test: &PadDrawing,
    names: &PadNames,
    at: (i32, i32),
    width: u32,
) {
    let pen = Pen {
        theme,
        detail: Detail::Letters,
        names: Some(names),
    };
    draw_parts(frame, test, at, width, &pen);
}

fn draw_parts(
    frame: &mut UiFrame,
    test: &PadDrawing,
    (x, y): (i32, i32),
    width: u32,
    pen: &Pen<'_>,
) {
    match test.kind {
        DrawKind::Stick8 => stick(frame, pen, test, (x, y), 4),
        DrawKind::Stick6 => stick(frame, pen, test, (x, y), 3),
        DrawKind::Pad6 => pad6(frame, pen, test, (x, y)),
        DrawKind::Gamepad => gamepad(frame, pen, test, (x, y)),
        DrawKind::Other => grid(frame, pen, test, (x, y), width),
    }
}

/// True when the controller has an input that the drawing has no place for.
pub(super) fn has_also(test: &PadDrawing) -> bool {
    PAD_LETTERS.into_iter().any(|l| is_also(test, l)) || right_stick_look(test).is_some()
}

/// Draws the letters that the drawing has no place for, and the right stick
/// of a kind with no stick, as a row of small blocks `h` pixels high.
pub(super) fn also(
    frame: &mut UiFrame,
    theme: &Theme,
    test: &PadDrawing,
    (x, y): (i32, i32),
    h: u32,
) {
    let pen = Pen {
        theme,
        detail: Detail::Values,
        names: None,
    };
    let letters = PAD_LETTERS
        .into_iter()
        .filter(|l| is_also(test, *l))
        .map(|l| (l.name(), test.part(l)));
    let stick = right_stick_look(test).map(|look| ("Right stick", look));
    let mut x = x;
    for (name, look) in letters.chain(stick) {
        let w = crate::font::text_width(name) + 2 * ALSO_PAD_PX;
        let rect = Rect::new(x, y, w, h);
        let ink = part(frame, &pen, rect, PILL_CUT, look);
        text::draw_in(&mut frame.scene, rect, Align::Center, ink, name);
        tree_part(frame, rect, name, look);
        x = offset(x, w + ALSO_GAP_PX);
    }
}

/// True for a letter that has an input and no place in the drawing.
fn is_also(test: &PadDrawing, letter: PadLetter) -> bool {
    let placed = match letter {
        PadLetter::L3 | PadLetter::R3 => {
            matches!(test.kind, DrawKind::Gamepad | DrawKind::Other)
        }
        PadLetter::L2 | PadLetter::R2 => test.kind != DrawKind::Stick6,
        _ => true,
    };
    !placed && test.part(letter) != PartLook::Unbound
}

/// The look of the right stick for a kind whose drawing has no stick, or
/// `None` when it is drawn or has no input.
fn right_stick_look(test: &PadDrawing) -> Option<PartLook> {
    let [_, stick] = test.sticks;
    let drawn = matches!(test.kind, DrawKind::Gamepad | DrawKind::Other);
    match stick.look {
        PartLook::Unbound => None,
        _ if drawn => None,
        PartLook::Warning => Some(PartLook::Warning),
        _ if is_moved(test, stick) => Some(PartLook::Held),
        _ => Some(PartLook::Rest),
    }
}

/// The letters of the top and the bottom row of an 8-button stick.
const STICK8_ROWS: [[PadLetter; 4]; 2] = [
    [PadLetter::Y, PadLetter::X, PadLetter::R, PadLetter::L],
    [PadLetter::B, PadLetter::A, PadLetter::R2, PadLetter::L2],
];
/// The letters of the top and the bottom row of a 6-button stick or pad.
const SIX_ROWS: [[PadLetter; 3]; 2] = [
    [PadLetter::Y, PadLetter::X, PadLetter::L],
    [PadLetter::B, PadLetter::A, PadLetter::R],
];

/// The side of a button of a stick or a 6-button pad.
const KEY_PX: u32 = 20;
/// The space between two buttons of a stick.
const KEY_GAP_PX: u32 = 6;
/// The side of the gate of a lever.
const LEVER_PX: u32 = 34;
/// The side of the ball of a lever.
const BALL_PX: u32 = 12;
/// The space between the lever and the first column of buttons.
const LEVER_GAP_PX: u32 = 14;
/// The room above a stick for Select and Start.
const STICK_TOP_PX: u32 = 12;
const STICK_H_PX: u32 = STICK_TOP_PX + 6 + 2 * KEY_PX + KEY_GAP_PX;
/// The size of a pill: Select, Start, Mode.
const PILL_W_PX: u32 = 16;
const PILL_H_PX: u32 = 6;

const PAD6_W_PX: u32 = 196;
const PAD6_BODY_H_PX: u32 = 72;
/// The room above the body of a 6-button pad for its shoulders.
const PAD6_TOP_PX: u32 = 10;
const PAD6_H_PX: u32 = PAD6_TOP_PX + PAD6_BODY_H_PX;

const GAMEPAD_W_PX: u32 = 200;
const GAMEPAD_H_PX: u32 = 96;
/// The height with no values under the sticks.
const GAMEPAD_PLAIN_H_PX: u32 = 82;
/// The side of the box of a gamepad stick.
const STICK_BOX_PX: u32 = 32;
/// The side of the dot of a gamepad stick.
const DOT_PX: u32 = 6;
/// The side of a face button of a gamepad.
const FACE_PX: u32 = 14;
/// The size of a trigger bar.
const TRIGGER_W_PX: u32 = 40;
const TRIGGER_H_PX: u32 = 8;

/// The height of a cell of the grid, and the space under it.
const CELL_H_PX: u32 = 26;
const CELL_GAP_V_PX: u32 = 4;
const CELL_PITCH_PX: u32 = CELL_H_PX + CELL_GAP_V_PX;
const CELL_GAP_H_PX: u32 = 2;
/// The width from which the grid has its wide columns.
const GRID_WIDE_PX: u32 = 264;
/// The most cells drawn as boxes. More cells are lines of one row each:
/// boxes would leave no room for the lines under the grid.
const GRID_BOXES_MAX: usize = 18;
/// The height of a cell that is one line.
const CELL_LINE_PX: u32 = crate::font::GLYPH_HEIGHT;

/// The raw name column of such a cell (`B31 `), in characters, and the space
/// before it.
const CELL_RAW_CHARS: usize = 4;
const CELL_LINE_PAD_PX: u32 = 2;

/// The space at each side of a letter under the drawing, and between two
/// letters.
const ALSO_PAD_PX: u32 = 3;
const ALSO_GAP_PX: u32 = 4;

/// The stepped corners of a block, one inset per row from the edge: a
/// block of 20 pixels reads as round at 320x240.
const KEY_CUT: &[u32] = &[3, 1, 1];
const PILL_CUT: &[u32] = &[1];
const CELL_CUT: &[u32] = &[2, 1];

const AXIS_FULL: i32 = 32_767;

fn stick_width(columns: u32) -> u32 {
    LEVER_PX + LEVER_GAP_PX + columns * KEY_PX + (columns - 1) * KEY_GAP_PX
}

/// The shape of the grid for its number of cells and its width.
struct Grid {
    columns: u32,
    cell_h: u32,
    pitch: u32,
    /// A box of two lines per cell, else one line.
    boxes: bool,
}

impl Grid {
    fn of(cells: usize, width: u32) -> Self {
        let wide = width >= GRID_WIDE_PX;
        if cells <= GRID_BOXES_MAX {
            Self {
                columns: if wide { 6 } else { 4 },
                cell_h: CELL_H_PX,
                pitch: CELL_PITCH_PX,
                boxes: true,
            }
        } else {
            Self {
                columns: if wide { 4 } else { 3 },
                cell_h: CELL_LINE_PX,
                pitch: CELL_LINE_PX,
                boxes: false,
            }
        }
    }
}

/// True when `stick` is past its dead zone.
fn is_moved(test: &PadDrawing, stick: StickView) -> bool {
    let dead = i32::from(test.stick_dead_zone.max(0));
    i32::from(stick.x).abs() > dead || i32::from(stick.y).abs() > dead
}

/// A dark tone between the panel and the frame lines: a part at rest, and
/// the rule over the lines of the test.
pub(super) fn rest_color(theme: &Theme) -> Color {
    let (a, b) = (theme.colors.panel, theme.colors.border);
    let mid = |x: u8, y: u8| u8::try_from((u16::from(x) + u16::from(y)) / 2).unwrap_or(x);
    Color::rgb(mid(a.r(), b.r()), mid(a.g(), b.g()), mid(a.b(), b.b()))
}

/// The colours of the looks.
struct Pen<'a> {
    theme: &'a Theme,
    detail: Detail,
    /// The letters of a game, shown in place of the letters of the
    /// controller.
    names: Option<&'a PadNames>,
}

impl Pen<'_> {
    /// The text of the part of `letter`.
    fn name(&self, letter: PadLetter) -> &str {
        self.names.map_or(letter.name(), |names| names.get(letter))
    }

    /// Adds the part of `letter` to the tree: its look, or the letter of
    /// the game that it shows.
    fn tree(&self, frame: &mut UiFrame, rect: Rect, letter: PadLetter, look: PartLook) {
        let value = self.names.map(|names| names.get(letter));
        tree_text(frame, rect, letter.name(), value.unwrap_or(look_word(look)));
    }

    fn rest(&self) -> Color {
        rest_color(self.theme)
    }

    /// The fill and the text colour of a part with `look`.
    fn colors(&self, look: PartLook) -> (Color, Color) {
        let c = &self.theme.colors;
        match look {
            PartLook::Rest => (self.rest(), c.text),
            PartLook::Held => (c.focus, c.focus_text),
            PartLook::Warning => (c.warning, c.focus_text),
            PartLook::Unbound => (c.border, c.text_dim),
            PartLook::Target => (c.accent, c.focus_text),
            PartLook::Done => (c.border, c.text),
        }
    }
}

/// Draws a block with stepped corners: row `i` from the top and from the
/// bottom is cut by `cut[i]` pixels on each side.
fn block(frame: &mut UiFrame, rect: Rect, cut: &[u32], color: Color) {
    let rows = cut.len().min(usize::try_from(rect.h / 2).unwrap_or(0));
    let mut top = 0;
    for &inset in cut.iter().take(rows) {
        let w = rect.w.saturating_sub(2 * inset);
        let x = offset(rect.x, inset);
        frame
            .scene
            .rect(Rect::new(x, offset(rect.y, top), w, 1), color);
        let bottom = rect.h - 1 - top;
        frame
            .scene
            .rect(Rect::new(x, offset(rect.y, bottom), w, 1), color);
        top += 1;
    }
    let middle = rect.h.saturating_sub(2 * top);
    frame.scene.rect(
        Rect::new(rect.x, offset(rect.y, top), rect.w, middle),
        color,
    );
}

/// Draws a part as a block in its look: an outline of 2 pixels for a part
/// with no input. Returns the colour of its text.
fn part(frame: &mut UiFrame, pen: &Pen<'_>, rect: Rect, cut: &[u32], look: PartLook) -> Color {
    let (fill, ink) = pen.colors(look);
    block(frame, rect, cut, fill);
    if look == PartLook::Unbound {
        let inner = rect.inset(2);
        let inner_cut = cut.get(1..).unwrap_or(&[]);
        block(frame, inner, inner_cut, pen.theme.colors.panel);
    }
    ink
}

/// Adds a part to the tree: its letter and its look, so a test reads the
/// drawing with no pixels. A held part is not the focus of the screen.
fn tree_part(frame: &mut UiFrame, rect: Rect, label: &str, look: PartLook) {
    tree_text(frame, rect, label, look_word(look));
}

fn tree_text(frame: &mut UiFrame, rect: Rect, label: &str, value: &str) {
    frame.tree.push(TreeRow {
        widget: WidgetKind::Grid,
        kind: None,
        label,
        value: Some(value),
        source: None,
        rect,
        focused: false,
        clipped: false,
    });
}

fn look_word(look: PartLook) -> &'static str {
    match look {
        PartLook::Rest => "rest",
        PartLook::Held => "held",
        PartLook::Warning => "warning",
        PartLook::Unbound => "none",
        PartLook::Target => "target",
        PartLook::Done => "done",
    }
}

/// A square button with its letter.
fn key(frame: &mut UiFrame, pen: &Pen<'_>, test: &PadDrawing, letter: PadLetter, rect: Rect) {
    let look = test.part(letter);
    let ink = part(frame, pen, rect, KEY_CUT, look);
    text::draw_in(&mut frame.scene, rect, Align::Center, ink, pen.name(letter));
    pen.tree(frame, rect, letter, look);
}

/// A pill with no letter: Select, Start, Mode, a shoulder.
fn pill(frame: &mut UiFrame, pen: &Pen<'_>, test: &PadDrawing, letter: PadLetter, rect: Rect) {
    let look = test.part(letter);
    part(frame, pen, rect, PILL_CUT, look);
    pen.tree(frame, rect, letter, look);
}

fn dim_text(frame: &mut UiFrame, pen: &Pen<'_>, (x, y): (i32, i32), text: &str) {
    let width = crate::font::text_width(text);
    let rect = Rect::new(x, y, width, crate::font::GLYPH_HEIGHT);
    text::draw_in(
        &mut frame.scene,
        rect,
        Align::Left,
        pen.theme.colors.text_dim,
        text,
    );
}

/// [`dim_text`] that ends at `right`.
fn dim_text_to(frame: &mut UiFrame, pen: &Pen<'_>, (right, y): (i32, i32), text: &str) {
    let width = i32::try_from(crate::font::text_width(text)).unwrap_or(0);
    dim_text(frame, pen, (right - width, y), text);
}

/// The look of a lever or a D-pad as one part: held when a direction is
/// held, a warning when one is stuck, no input when no direction has one,
/// the target when the prompt asks for one.
fn directions_look(test: &PadDrawing) -> PartLook {
    let looks = [
        PadLetter::Up,
        PadLetter::Down,
        PadLetter::Left,
        PadLetter::Right,
    ]
    .map(|l| test.part(l));
    if looks.contains(&PartLook::Target) {
        PartLook::Target
    } else if looks.contains(&PartLook::Warning) {
        PartLook::Warning
    } else if looks.contains(&PartLook::Held) {
        PartLook::Held
    } else if looks.iter().all(|l| *l == PartLook::Unbound) {
        PartLook::Unbound
    } else if looks.contains(&PartLook::Done) {
        PartLook::Done
    } else {
        PartLook::Rest
    }
}

/// A lever and two rows of `columns` buttons, with Select and Start above
/// the right end.
fn stick(frame: &mut UiFrame, pen: &Pen<'_>, test: &PadDrawing, (x, y): (i32, i32), columns: u32) {
    let top = offset(y, STICK_TOP_PX);
    lever(
        frame,
        pen,
        test,
        Rect::new(x, offset(top, 10), LEVER_PX, LEVER_PX),
    );
    let first = offset(x, LEVER_PX + LEVER_GAP_PX);
    let pitch = KEY_PX + KEY_GAP_PX;
    let rows: [&[PadLetter]; 2] = if columns == 4 {
        [&STICK8_ROWS[0], &STICK8_ROWS[1]]
    } else {
        [&SIX_ROWS[0], &SIX_ROWS[1]]
    };
    for (row, letters) in (0..).zip(rows) {
        for (column, letter) in (0..).zip(letters) {
            let rect = Rect::new(
                offset(first, column * pitch),
                offset(top, 6 + row * pitch),
                KEY_PX,
                KEY_PX,
            );
            key(frame, pen, test, *letter, rect);
        }
    }
    let right = offset(first, columns * pitch - KEY_GAP_PX);
    let left = right - 110;
    dim_text(frame, pen, (left, y), "Select");
    pill(
        frame,
        pen,
        test,
        PadLetter::Select,
        Rect::new(left + 38, y + 3, PILL_W_PX, PILL_H_PX),
    );
    dim_text(frame, pen, (left + 60, y), "Start");
    pill(
        frame,
        pen,
        test,
        PadLetter::Start,
        Rect::new(left + 94, y + 3, PILL_W_PX, PILL_H_PX),
    );
}

/// The gate of a lever with its ball, moved to the directions held.
fn lever(frame: &mut UiFrame, pen: &Pen<'_>, test: &PadDrawing, gate: Rect) {
    let c = &pen.theme.colors;
    let look = directions_look(test);
    block(frame, gate, &[4, 2, 1], c.border);
    block(frame, gate.inset(2), &[3, 1], c.panel);
    let travel = i32::try_from((LEVER_PX - BALL_PX) / 2 - 4).unwrap_or(0);
    let way = |minus: PadLetter, plus: PadLetter| {
        let held = |l| match look {
            PartLook::Target => test.part(l) == PartLook::Target,
            _ => matches!(test.part(l), PartLook::Held | PartLook::Warning),
        };
        i32::from(held(plus)) - i32::from(held(minus))
    };
    let dx = way(PadLetter::Left, PadLetter::Right) * travel;
    let dy = way(PadLetter::Up, PadLetter::Down) * travel;
    let centre = (LEVER_PX - BALL_PX) / 2;
    let ball = Rect::new(
        offset(gate.x, centre) + dx,
        offset(gate.y, centre) + dy,
        BALL_PX,
        BALL_PX,
    );
    let color = match look {
        PartLook::Held => c.focus,
        PartLook::Warning => c.warning,
        PartLook::Target => c.accent,
        PartLook::Done => c.border,
        PartLook::Rest | PartLook::Unbound => c.text_dim,
    };
    block(frame, ball, KEY_CUT, color);
    tree_part(frame, gate, "Lever", look);
}

/// A D-pad cross with arms of `arm` pixels, each arm in the look of its
/// direction.
fn dpad(frame: &mut UiFrame, pen: &Pen<'_>, test: &PadDrawing, (x, y): (i32, i32), arm: u32) {
    let rest = pen.rest();
    frame
        .scene
        .rect(Rect::new(offset(x, arm), y, arm, 3 * arm), rest);
    frame
        .scene
        .rect(Rect::new(x, offset(y, arm), 3 * arm, arm), rest);
    let arms = [
        (PadLetter::Up, arm, 0),
        (PadLetter::Down, arm, 2 * arm),
        (PadLetter::Left, 0, arm),
        (PadLetter::Right, 2 * arm, arm),
    ];
    for (letter, dx, dy) in arms {
        let look = test.part(letter);
        let rect = Rect::new(offset(x, dx), offset(y, dy), arm, arm);
        let color = match look {
            PartLook::Rest => None,
            PartLook::Held => Some(pen.theme.colors.focus),
            PartLook::Warning => Some(pen.theme.colors.warning),
            PartLook::Unbound | PartLook::Done => Some(pen.theme.colors.border),
            PartLook::Target => Some(pen.theme.colors.accent),
        };
        if let Some(color) = color {
            frame.scene.rect(rect, color);
        }
        if look == PartLook::Unbound {
            frame.scene.rect(rect.inset(2), pen.theme.colors.panel);
        }
        tree_part(frame, rect, letter.name(), look);
    }
}

/// A Mega Drive or Saturn pad: a body with a D-pad, Mode and Start, two
/// rows of three buttons, and the shoulders on its top edge.
fn pad6(frame: &mut UiFrame, pen: &Pen<'_>, test: &PadDrawing, (x, y): (i32, i32)) {
    let body = Rect::new(x, offset(y, PAD6_TOP_PX), PAD6_W_PX, PAD6_BODY_H_PX);
    block(frame, body, &[8, 5, 3, 2, 1, 1], pen.rest());
    block(
        frame,
        body.inset(2),
        &[7, 4, 3, 2, 1, 1],
        pen.theme.colors.panel,
    );
    let shoulder = |dx: u32| Rect::new(offset(x, dx), y, 28, PILL_H_PX);
    pill(frame, pen, test, PadLetter::L2, shoulder(16));
    pill(frame, pen, test, PadLetter::R2, shoulder(PAD6_W_PX - 44));
    let (ox, oy) = (offset(body.x, 8), offset(body.y, 4));
    dpad(frame, pen, test, (offset(ox, 8), offset(oy, 18)), 10);
    dim_text(frame, pen, (offset(ox, 44), offset(oy, 18)), "Mode");
    let mode = Rect::new(offset(ox, 52), offset(oy, 30), PILL_W_PX, PILL_H_PX);
    pill(frame, pen, test, PadLetter::Select, mode);
    let start = Rect::new(offset(ox, 52), offset(oy, 44), PILL_W_PX, PILL_H_PX);
    pill(frame, pen, test, PadLetter::Start, start);
    dim_text(frame, pen, (offset(ox, 44), offset(oy, 52)), "Start");
    for (row, letters) in (0..).zip(SIX_ROWS) {
        for (column, letter) in (0..).zip(letters) {
            let rect = Rect::new(
                offset(ox, 96 + column * 24),
                offset(oy, 10 + row * 26),
                KEY_PX,
                KEY_PX,
            );
            key(frame, pen, test, letter, rect);
        }
    }
}

/// A modern gamepad: the triggers as bars, the shoulders, the D-pad,
/// Select and Start, the four face buttons, and the two sticks as boxes
/// with their dead zone, their dot and their values.
fn gamepad(frame: &mut UiFrame, pen: &Pen<'_>, test: &PadDrawing, (x, y): (i32, i32)) {
    let (ox, oy) = (x, offset(y, 2));
    trigger(frame, pen, test, PadLetter::L2, (ox, oy), test.triggers[0]);
    dim_text(
        frame,
        pen,
        (offset(ox, 42), oy - 2),
        pen.name(PadLetter::L2),
    );
    trigger(
        frame,
        pen,
        test,
        PadLetter::R2,
        (offset(ox, 160), oy),
        test.triggers[1],
    );
    dim_text_to(
        frame,
        pen,
        (offset(ox, 158), oy - 2),
        pen.name(PadLetter::R2),
    );
    let shoulder = |dx: u32| Rect::new(offset(ox, dx), offset(oy, 14), TRIGGER_W_PX, 8);
    for (letter, rect) in [(PadLetter::L, shoulder(0)), (PadLetter::R, shoulder(160))] {
        let look = test.part(letter);
        part(frame, pen, rect, &[2, 1], look);
        pen.tree(frame, rect, letter, look);
    }
    dim_text(
        frame,
        pen,
        (offset(ox, 42), offset(oy, 12)),
        pen.name(PadLetter::L),
    );
    dim_text_to(
        frame,
        pen,
        (offset(ox, 158), offset(oy, 12)),
        pen.name(PadLetter::R),
    );
    dpad(frame, pen, test, (offset(ox, 8), offset(oy, 30)), 8);
    let select = Rect::new(offset(ox, 72), offset(oy, 26), PILL_W_PX, PILL_H_PX);
    pill(frame, pen, test, PadLetter::Select, select);
    let start = Rect::new(offset(ox, 112), offset(oy, 26), PILL_W_PX, PILL_H_PX);
    pill(frame, pen, test, PadLetter::Start, start);
    dim_text(frame, pen, (offset(ox, 64), offset(oy, 33)), "Select");
    dim_text(frame, pen, (offset(ox, 110), offset(oy, 33)), "Start");
    let (fx, fy) = (offset(ox, 150), offset(oy, 28));
    let faces = [
        (PadLetter::X, 15, 0),
        (PadLetter::Y, 0, 14),
        (PadLetter::A, 30, 14),
        (PadLetter::B, 15, 28),
    ];
    for (letter, dx, dy) in faces {
        let rect = Rect::new(offset(fx, dx), offset(fy, dy), FACE_PX, FACE_PX);
        key(frame, pen, test, letter, rect);
    }
    let sticks = [
        (PadLetter::L3, test.sticks[0], 52),
        (PadLetter::R3, test.sticks[1], 116),
    ];
    for (press, view, dx) in sticks {
        let at = (offset(ox, dx), offset(oy, 47));
        stick_box(frame, pen, test, press, view, at);
    }
    if pen.detail == Detail::Letters {
        let y = offset(oy, 47 + (STICK_BOX_PX - crate::font::GLYPH_HEIGHT) / 2);
        dim_text(frame, pen, (offset(ox, 86), y), pen.name(PadLetter::L3));
        dim_text_to(frame, pen, (offset(ox, 114), y), pen.name(PadLetter::R3));
    }
}

/// A trigger bar with its travel and the mark of the threshold at half
/// travel.
fn trigger(
    frame: &mut UiFrame,
    pen: &Pen<'_>,
    test: &PadDrawing,
    letter: PadLetter,
    (x, y): (i32, i32),
    percent: u8,
) {
    let c = &pen.theme.colors;
    let look = test.part(letter);
    let bar = Rect::new(x, y, TRIGGER_W_PX, TRIGGER_H_PX);
    if pen.detail == Detail::Letters {
        part(frame, pen, bar, PILL_CUT, look);
        pen.tree(frame, bar, letter, look);
        return;
    }
    outline(frame, bar, c.border, c.panel);
    let inner_w = TRIGGER_W_PX - 4;
    let filled = inner_w * u32::from(percent.min(100)) / 100;
    if filled > 0 {
        let color = match look {
            PartLook::Held => c.focus,
            PartLook::Warning => c.warning,
            PartLook::Rest | PartLook::Unbound | PartLook::Target | PartLook::Done => c.accent,
        };
        frame
            .scene
            .rect(Rect::new(offset(x, 2), offset(y, 2), filled, 4), color);
    }
    let mark = offset(x, 2 + inner_w / 2) - 1;
    frame.scene.rect(Rect::new(mark, y - 2, 2, 12), c.text);
    tree_part(frame, bar, letter.name(), look);
}

/// A rectangle with a frame line of 2 pixels.
fn outline(frame: &mut UiFrame, rect: Rect, line: Color, fill: Color) {
    frame.scene.rect(rect, line);
    frame.scene.rect(rect.inset(2), fill);
}

/// The box of a gamepad stick: the frame, the square of the dead zone, the
/// dot at the value of the stick, and the two values in percent under it.
fn stick_box(
    frame: &mut UiFrame,
    pen: &Pen<'_>,
    test: &PadDrawing,
    press: PadLetter,
    view: StickView,
    (x, y): (i32, i32),
) {
    let c = &pen.theme.colors;
    let rect = Rect::new(x, y, STICK_BOX_PX, STICK_BOX_PX);
    let pressed = test.part(press);
    let line = match (view.look, pressed) {
        (PartLook::Warning, _) | (_, PartLook::Warning) => c.warning,
        (_, PartLook::Held) => c.focus,
        (PartLook::Target, _) | (_, PartLook::Target) => c.accent,
        _ => c.border,
    };
    let values = pen.detail == Detail::Values;
    // The box is full for the press, so the prompt of the press and the
    // prompt of a move do not look the same.
    let fill = match pressed {
        PartLook::Target => c.accent,
        PartLook::Held if !values => c.focus,
        PartLook::Done => c.border,
        _ => c.panel,
    };
    outline(frame, rect, line, fill);
    let reach = i32::try_from((STICK_BOX_PX - 4 - DOT_PX) / 2).unwrap_or(0);
    let dead = reach * i32::from(test.stick_dead_zone.max(0)) / AXIS_FULL;
    let half = u32::try_from(dead).unwrap_or(0) + DOT_PX / 2 + 2;
    let centre = |at: i32| offset(at, STICK_BOX_PX / 2);
    let zone = Rect::new(
        centre(x) - i32::try_from(half).unwrap_or(0),
        centre(y) - i32::try_from(half).unwrap_or(0),
        2 * half,
        2 * half,
    );
    if values {
        outline(frame, zone, pen.rest(), c.panel);
    }
    let moved = is_moved(test, view);
    if view.look != PartLook::Unbound {
        let dx = i32::from(view.x).clamp(-AXIS_FULL, AXIS_FULL) * reach / AXIS_FULL;
        let dy = i32::from(view.y).clamp(-AXIS_FULL, AXIS_FULL) * reach / AXIS_FULL;
        let dot = Rect::new(centre(x) - 3 + dx, centre(y) - 3 + dy, DOT_PX, DOT_PX);
        let color = match view.look {
            PartLook::Warning => c.warning,
            PartLook::Target => c.accent,
            _ if fill != c.panel => c.focus_text,
            _ if moved => c.focus,
            _ => c.text,
        };
        frame.scene.rect(dot, color);
    }
    let name = if press == PadLetter::L3 {
        "Left stick"
    } else {
        "Right stick"
    };
    tree_part(frame, rect, name, view.look);
    tree_part(frame, rect, press.name(), pressed);
    if !values {
        return;
    }
    let mut text = StackText::<24>::new();
    // `StackText` never fails; it drops what does not fit.
    let _ = write!(text, "{} % {} %", percent(view.x), percent(view.y));
    let color = if view.look == PartLook::Warning {
        c.warning
    } else {
        c.text_dim
    };
    let text_box = Rect::new(
        centre(x) - 36,
        offset(y, STICK_BOX_PX + 2),
        72,
        crate::font::GLYPH_HEIGHT,
    );
    text::draw_in(
        &mut frame.scene,
        text_box,
        Align::Center,
        color,
        text.as_str(),
    );
}

/// An axis value in whole percent, -100 to 100.
fn percent(value: i16) -> i32 {
    (i32::from(value) * 100 / AXIS_FULL).clamp(-100, 100)
}

/// The grid of the raw inputs of a controller of the kind `Other`: a box
/// per input with its short raw name over its letter, or one line per input
/// when the controller has many.
fn grid(frame: &mut UiFrame, pen: &Pen<'_>, test: &PadDrawing, (x, y): (i32, i32), width: u32) {
    let c = &pen.theme.colors;
    let Grid {
        columns,
        cell_h,
        pitch,
        boxes,
    } = Grid::of(test.cells().len(), width);
    let cell_w = width.saturating_sub((columns - 1) * CELL_GAP_H_PX) / columns;
    for (i, cell) in (0u32..).zip(test.cells()) {
        let rect = Rect::new(
            offset(x, (i % columns) * (cell_w + CELL_GAP_H_PX)),
            offset(y, (i / columns) * pitch),
            cell_w,
            cell_h,
        );
        let unset = cell.letter.as_str().is_empty();
        let look = if unset && cell.look == PartLook::Rest {
            PartLook::Unbound
        } else {
            cell.look
        };
        let letter = if unset && pen.detail == Detail::Letters {
            ""
        } else if unset {
            "none"
        } else {
            cell.letter.as_str()
        };
        // A cell of one line has no block at rest: blocks with no room
        // between them would read as one.
        let ink = if boxes || matches!(look, PartLook::Held | PartLook::Warning) {
            part(frame, pen, rect, CELL_CUT, look)
        } else {
            pen.colors(look).1
        };
        let (raw_ink, letter_ink) = match look {
            PartLook::Rest => (c.text, c.accent),
            _ => (ink, ink),
        };
        let (raw_box, letter_box, align) = if boxes {
            let line = |n: u32| Rect::new(rect.x, offset(rect.y, 1 + n * 12), rect.w, 12);
            (line(0), line(1), Align::Center)
        } else {
            let raw_w = crate::font::char_count_width(CELL_RAW_CHARS);
            let left = offset(rect.x, CELL_LINE_PAD_PX);
            let letter_w = rect.w.saturating_sub(raw_w + CELL_LINE_PAD_PX);
            (
                Rect::new(left, rect.y, raw_w, rect.h),
                Rect::new(offset(left, raw_w), rect.y, letter_w, rect.h),
                Align::Left,
            )
        };
        let raw = cell.raw.as_str();
        text::draw_in(&mut frame.scene, raw_box, align, raw_ink, raw);
        let clipped = text::draw_in(&mut frame.scene, letter_box, align, letter_ink, letter);
        frame.tree.push(TreeRow {
            widget: WidgetKind::Grid,
            kind: None,
            label: cell.raw.as_str(),
            value: Some(letter),
            source: None,
            rect,
            focused: false,
            clipped,
        });
    }
}
