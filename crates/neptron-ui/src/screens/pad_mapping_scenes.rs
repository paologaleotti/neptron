//! The scenes of the page of a controller and of its mapping.

use core::fmt::Write;

use crate::frame::UiFrame;
use crate::input::UiAction;
use crate::metrics::Form;
use crate::registry::{BOTH, LANDSCAPE, SceneDef};
use crate::snapshot::{
    ActionId, DrawKind, LineTone, MappingId, MappingStage, MenuItem, Notice, NoticeId, NoticeKind,
    PAD_LETTERS, PAD_TEST_LINES, PadControl, PadDrawing, PadLetter, PadMapping, PadPage, PadRow,
    PadTestLine, PageId, PartLook, SettingKey, SettingValue, Snapshot, StickView,
};
use crate::theme::Theme;

use super::scene_icons::scene_page;
use super::scenes::{PAD_PAGE_FIRST, TO_INPUT, input_rows, notice_over_list_with, with_systems};
use super::{INPUT_PAGE, Screens};

use PadLetter as L;

pub(super) const SCENES: &[SceneDef] = &[
    scene("screens/pad-page-stick8", page_stick8, BOTH),
    scene("screens/pad-page-gamepad", page_gamepad, BOTH),
    scene("screens/pad-page-other", page_other, LANDSCAPE),
    scene("screens/pad-kind", kind_proposed, BOTH),
    scene("screens/pad-kind-gamepad", kind_gamepad, LANDSCAPE),
    scene("screens/pad-kind-other", kind_other, LANDSCAPE),
    scene("screens/pad-mapping-lever", map_lever, LANDSCAPE),
    scene("screens/pad-mapping-stick8", map_stick8, BOTH),
    scene("screens/pad-mapping-gamepad", map_gamepad, BOTH),
    scene("screens/pad-mapping-stick-move", map_stick_move, LANDSCAPE),
    scene("screens/pad-mapping-other", map_other, LANDSCAPE),
    scene("screens/pad-mapping-skip", map_skip, BOTH),
    scene("screens/pad-mapping-taken", map_taken, LANDSCAPE),
    scene("screens/pad-change-one", change_one, LANDSCAPE),
    scene("screens/pad-change-shared", change_shared, LANDSCAPE),
    scene("screens/pad-trial", trial_stick8, BOTH),
    scene("screens/pad-trial-gamepad", trial_gamepad, BOTH),
    scene("screens/pad-incomplete", incomplete, BOTH),
    scene("screens/notice-new-controller", notice_new, LANDSCAPE),
];

const fn scene(
    name: &'static str,
    build: fn(&mut UiFrame, &Theme, Form),
    forms: &'static [Form],
) -> SceneDef {
    SceneDef { name, build, forms }
}

const STICK: &str = "USB Encoder";
const PAD: &str = "USB Gamepad";

/// The order in which a mapping of an 8-button stick asks for the letters.
const STICK8_ORDER: [L; 14] = [
    L::Up,
    L::Down,
    L::Right,
    L::Left,
    L::Y,
    L::X,
    L::R,
    L::L,
    L::B,
    L::A,
    L::R2,
    L::L2,
    L::Start,
    L::Select,
];
/// The same for the buttons of a gamepad.
const GAMEPAD_ORDER: [L; 14] = [
    L::Up,
    L::Down,
    L::Right,
    L::Left,
    L::B,
    L::A,
    L::Y,
    L::X,
    L::L,
    L::R,
    L::L2,
    L::R2,
    L::Start,
    L::Select,
];

/// A drawing in the middle of a mapping: `done` letters of `order` have an
/// input, and the next one is the target.
fn in_steps(kind: DrawKind, order: &[L], done: usize) -> PadDrawing {
    let mut drawing = PadDrawing::new(kind);
    for letter in PAD_LETTERS {
        drawing.set_part(letter, PartLook::Unbound);
    }
    for stick in &mut drawing.sticks {
        stick.look = PartLook::Unbound;
    }
    for (i, letter) in order.iter().enumerate() {
        match i.cmp(&done) {
            core::cmp::Ordering::Less => drawing.set_part(*letter, PartLook::Done),
            core::cmp::Ordering::Equal => drawing.set_part(*letter, PartLook::Target),
            core::cmp::Ordering::Greater => {}
        }
    }
    drawing
}

/// A row of a letter: its place and its input.
fn row(n: u32, label: &str, control: PadControl, place: &'static str, input: &str) -> MenuItem {
    let key = 64 + n;
    MenuItem::new(SettingKey(key), label, SettingValue::Action(ActionId(key)))
        .with_note(input)
        .with_pad(PadRow {
            control,
            place: place.to_owned(),
        })
}

/// The rows of the page of a controller of `kind`: the actions, then
/// `letters`.
fn page_rows(kind: DrawKind, mine: bool, letters: &[(L, &'static str, &str)]) -> Vec<MenuItem> {
    let action = |key: u32, label: &str| {
        MenuItem::new(SettingKey(key), label, SettingValue::Action(ActionId(key)))
    };
    let reset = action(63, "Reset layout");
    let mut rows = vec![
        action(59, "Test controller"),
        action(60, "Kind").with_note(kind.label()).with_arrow(),
        action(62, "Map buttons"),
        if mine {
            reset
        } else {
            reset.unavailable("Already default")
        },
    ];
    rows.extend((0..).zip(letters).map(|(n, (letter, place, input))| {
        row(n, letter.name(), PadControl::Letter(*letter), place, input)
    }));
    rows
}

/// The page of the controller of player 1, opened from the Input panel,
/// after `keys` on the page.
fn page(
    frame: &mut UiFrame,
    theme: &Theme,
    form: Form,
    (name, layout): (&str, &str),
    drawing: PadDrawing,
    rows: Vec<MenuItem>,
    keys: &[UiAction],
) -> (Screens, Snapshot) {
    let id = PageId(PAD_PAGE_FIRST + 41);
    let mut snap = with_systems();
    let players = input_rows([name, "None", "None", "None"], &[]);
    snap.settings = scene_page(INPUT_PAGE, "Input", players);
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_INPUT, frame);
    screens.update(&snap, &[UiAction::Accept], frame);
    snap.settings = scene_page(id, "Player 1", rows);
    snap.pad_page = Some(PadPage::new(id, name, layout, drawing));
    screens.update(&snap, keys, frame);
    screens.update(&snap, &[], frame);
    (screens, snap)
}

fn stick8_page(
    frame: &mut UiFrame,
    theme: &Theme,
    form: Form,
    lit: bool,
    keys: &[UiAction],
) -> (Screens, Snapshot) {
    let letters = [
        (L::Up, "Lever up", "Hat 0 up"),
        (L::Down, "Lever down", "Hat 0 down"),
        (L::Left, "Lever left", "Hat 0 left"),
        (L::Right, "Lever right", "Hat 0 right"),
        (L::Y, "Top row 1", "Button 0"),
        (L::X, "Top row 2", "Button 3"),
        (L::R, "Top row 3", "Button 5"),
        (L::L, "Top row 4", "Button 4"),
        (L::B, "Bottom row 1", "Button 1"),
        (L::A, "Bottom row 2", "Button 2"),
        (L::R2, "Bottom row 3", "Button 7"),
        (L::L2, "Bottom row 4", "Button 6"),
        (L::Start, "", "Button 9"),
        (L::Select, "", "Button 8"),
        (L::L3, "", "None"),
        (L::R3, "", "None"),
    ];
    let mut drawing = PadDrawing::new(DrawKind::Stick8);
    if lit {
        drawing.set_part(L::X, PartLook::Held);
    }
    let rows = page_rows(DrawKind::Stick8, true, &letters);
    let names = (STICK, "Layout: custom");
    page(frame, theme, form, names, drawing, rows, keys)
}

fn page_stick8(frame: &mut UiFrame, theme: &Theme, form: Form) {
    stick8_page(frame, theme, form, true, &[]);
}

/// A pad with a known map: the names of the standard layout.
fn page_gamepad(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let letters = [
        (L::Up, "D-pad up", ""),
        (L::Down, "D-pad down", ""),
        (L::Left, "D-pad left", ""),
        (L::Right, "D-pad right", ""),
        (L::B, "Bottom button", "South button"),
        (L::A, "Right button", "East button"),
        (L::Y, "Left button", "West button"),
        (L::X, "Top button", "North button"),
        (L::L, "L shoulder", ""),
        (L::R, "R shoulder", ""),
    ];
    let drawing = PadDrawing::new(DrawKind::Gamepad);
    let rows = page_rows(DrawKind::Gamepad, false, &letters);
    let names = ("8BitDo Pro 2", "Layout: built-in");
    let keys = [UiAction::Down; 8];
    page(frame, theme, form, names, drawing, rows, &keys);
}

/// A controller of the kind `Other`, with Down held.
fn page_other(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let letters = [
        (L::Up, "", "Button 12"),
        (L::Down, "", "Button 14"),
        (L::Left, "", "Button 15"),
        (L::Right, "", "Button 13"),
        (L::A, "", "Button 2"),
        (L::B, "", "Button 1"),
        (L::X, "", "Button 3"),
        (L::Y, "", "Button 0"),
        (L::L, "", "Button 4"),
        (L::R, "", "Button 5"),
        (L::L2, "", "None"),
    ];
    let mut drawing = PadDrawing::new(DrawKind::Other);
    drawing.set_part(L::Down, PartLook::Held);
    let rows = page_rows(DrawKind::Other, true, &letters);
    let names = ("Dance Mat Adapter", "Layout: custom");
    let keys = [UiAction::Down; 8];
    page(frame, theme, form, names, drawing, rows, &keys);
}

/// Draws the mapping of `pad` at `stage` over the page of the controller.
fn map(
    frame: &mut UiFrame,
    theme: &Theme,
    form: Form,
    pad: &str,
    drawing: PadDrawing,
    stage: MappingStage,
) {
    let none = [PadTestLine::default(); PAD_TEST_LINES];
    map_lines(frame, theme, form, pad, drawing, stage, none);
}

fn map_lines(
    frame: &mut UiFrame,
    theme: &Theme,
    form: Form,
    pad: &str,
    drawing: PadDrawing,
    stage: MappingStage,
    lines: [PadTestLine; PAD_TEST_LINES],
) {
    // The focus is on the row that opened the mapping: the kind, the letter
    // R of the change, or `Map buttons`.
    let row = match stage {
        MappingStage::Kind { .. } => 1,
        MappingStage::Change { .. } | MappingStage::Shared { .. } => 10,
        _ => 2,
    };
    let keys = vec![UiAction::Down; row];
    let (mut screens, mut snap) = stick8_page(frame, theme, form, false, &keys);
    let mut mapping = PadMapping::new(MappingId(1), pad, stage, 11_200_000_000);
    mapping.player = 1;
    mapping.drawing = drawing;
    mapping.lines = lines;
    snap.pad_mapping = Some(mapping);
    screens.update(&snap, &[], frame);
}

fn step(prompt: &str, (step, steps): (u32, u32), note: &str) -> MappingStage {
    MappingStage::Step {
        prompt: prompt.to_owned(),
        step,
        steps,
        note: note.to_owned(),
    }
}

/// The raw buttons of a controller of `count` buttons, the first ones with
/// `letters`.
fn cells(drawing: &mut PadDrawing, count: u8, letters: &[&str]) {
    let count_cells = usize::from(count);
    for (i, cell) in drawing.cells.iter_mut().take(count_cells).enumerate() {
        // `StackText` never fails; it drops what does not fit.
        let _ = write!(cell.raw, "B{i}");
        cell.letter.push_cut(letters.get(i).copied().unwrap_or(""));
    }
    drawing.cell_count = count;
}

fn kind(frame: &mut UiFrame, theme: &Theme, form: Form, focus: DrawKind, note: &'static str) {
    let mut drawing = PadDrawing::new(focus);
    cells(&mut drawing, 12, &[]);
    let stage = MappingStage::Kind { focus, note };
    map(frame, theme, form, STICK, drawing, stage);
}

fn kind_proposed(frame: &mut UiFrame, theme: &Theme, form: Form) {
    kind(frame, theme, form, DrawKind::Stick8, "Proposed");
}

fn kind_gamepad(frame: &mut UiFrame, theme: &Theme, form: Form) {
    kind(frame, theme, form, DrawKind::Gamepad, "In use");
}

fn kind_other(frame: &mut UiFrame, theme: &Theme, form: Form) {
    kind(frame, theme, form, DrawKind::Other, "In use");
}

fn map_lever(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let drawing = in_steps(DrawKind::Stick8, &STICK8_ORDER, 0);
    let stage = step("Press the lever up", (1, 12), "");
    map(frame, theme, form, STICK, drawing, stage);
}

fn map_stick8(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let drawing = in_steps(DrawKind::Stick8, &STICK8_ORDER, 6);
    let stage = step("Press top row 3  (R)", (5, 12), "");
    map(frame, theme, form, STICK, drawing, stage);
}

fn map_gamepad(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let drawing = in_steps(DrawKind::Gamepad, &GAMEPAD_ORDER, 7);
    let stage = step("Press the top button  (X)", (6, 18), "");
    map(frame, theme, form, PAD, drawing, stage);
}

/// The step of a stick axis: the dot shows the way.
fn map_stick_move(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut drawing = in_steps(DrawKind::Gamepad, &GAMEPAD_ORDER, GAMEPAD_ORDER.len());
    drawing.sticks[0] = StickView {
        x: i16::MAX,
        y: 0,
        look: PartLook::Target,
    };
    let stage = step("Move the left stick right", (13, 18), "");
    map(frame, theme, form, PAD, drawing, stage);
}

/// A controller of the kind `Other`: the boxes show what each input got.
fn map_other(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut drawing = PadDrawing::new(DrawKind::Other);
    let letters = [
        "", "B", "A", "", "", "", "", "", "", "", "", "", "Up", "Right", "Down", "Left",
    ];
    cells(&mut drawing, 16, &letters);
    let stage = step("Press X", (7, 20), "");
    map(frame, theme, form, "Dance Mat Adapter", drawing, stage);
}

/// L2 was skipped with a hold that is still down.
fn map_skip(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut drawing = in_steps(DrawKind::Gamepad, &GAMEPAD_ORDER, 11);
    drawing.set_part(L::L2, PartLook::Unbound);
    let note = "L2 skipped. Hold: skip the rest.";
    let stage = step("Press the R trigger  (R2)", (10, 18), note);
    map(frame, theme, form, PAD, drawing, stage);
}

/// The player pressed top row 1 again: that input has its letter.
fn map_taken(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut drawing = in_steps(DrawKind::Stick8, &STICK8_ORDER, 6);
    drawing.set_part(L::Y, PartLook::Held);
    let note = "That is Y.";
    let stage = step("Press top row 3  (R)", (5, 12), note);
    map(frame, theme, form, STICK, drawing, stage);
}

fn change_one(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut drawing = PadDrawing::new(DrawKind::Stick8);
    drawing.set_part(L::R, PartLook::Target);
    let stage = MappingStage::Change {
        prompt: "Press the button for top row 3  (R)".to_owned(),
        now: "Now: Button 5".to_owned(),
    };
    map(frame, theme, form, STICK, drawing, stage);
}

fn change_shared(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let stage = MappingStage::Shared {
        title: "Button 4 is L".to_owned(),
        message: "Swap: Button 4 is R, Button 5 is L.".to_owned(),
    };
    let drawing = PadDrawing::new(DrawKind::Stick8);
    map(frame, theme, form, STICK, drawing, stage);
}

/// Draws the trial of the map of `pad` with `lines` under the drawing.
fn trial(
    frame: &mut UiFrame,
    theme: &Theme,
    form: Form,
    pad: &str,
    drawing: PadDrawing,
    lines: &[(&'static str, &str, LineTone)],
) {
    let mut shown = [PadTestLine::default(); PAD_TEST_LINES];
    for (slot, (label, text, tone)) in shown.iter_mut().zip(lines) {
        slot.label = label;
        slot.text.push_cut(text);
        slot.tone = *tone;
    }
    map_lines(frame, theme, form, pad, drawing, MappingStage::Trial, shown);
}

fn trial_stick8(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut drawing = PadDrawing::new(DrawKind::Stick8);
    for letter in [L::L3, L::R3] {
        drawing.set_part(letter, PartLook::Unbound);
    }
    drawing.sticks[1].look = PartLook::Unbound;
    drawing.set_part(L::R, PartLook::Held);
    let lines = [("Last:", "Button 5 = R, top row 3", LineTone::Accent)];
    trial(frame, theme, form, STICK, drawing, &lines);
}

/// A map with no Start and no Select, on the largest drawing.
fn trial_gamepad(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut drawing = PadDrawing::new(DrawKind::Gamepad);
    drawing.stick_dead_zone = 4096;
    drawing.set_part(L::Start, PartLook::Unbound);
    drawing.set_part(L::Select, PartLook::Unbound);
    drawing.set_part(L::X, PartLook::Held);
    let lines = [
        ("Last:", "Button 3 = X, top button", LineTone::Accent),
        (
            "Note:",
            "No Start and Select: no quick menu.",
            LineTone::Warning,
        ),
    ];
    trial(frame, theme, form, PAD, drawing, &lines);
}

fn incomplete(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let stage = MappingStage::Incomplete {
        message: "Missing: Left, B.\n\nThe menus need the four directions, A and B.".to_owned(),
    };
    let drawing = PadDrawing::new(DrawKind::Stick8);
    map(frame, theme, form, STICK, drawing, stage);
}

fn notice_new(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let notice = Notice::new(
        NoticeId(1),
        "USB Encoder\n\nSet up its buttons now?",
        NoticeKind::Info,
    )
    .with_title("New controller")
    .with_cancel("Later")
    .with_choice("Set up");
    notice_over_list_with(frame, theme, form, notice);
}
