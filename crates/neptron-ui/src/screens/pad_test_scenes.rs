//! The scenes of the test screen of a controller: one per kind, with the
//! states of the pictures of the design (`docs/spec/controls.md`, section
//! 12).

use core::fmt::Write;

use crate::frame::UiFrame;
use crate::input::UiAction;
use crate::metrics::Form;
use crate::snapshot::{
    DrawKind, LineTone, PadLetter, PadTest, PadTestId, PadTestLine, PartLook, Snapshot, StickView,
};
use crate::theme::Theme;

use super::Screens;
use super::scenes::{in_game, with_systems};

/// The dead zone of a stick in the scenes, in axis units: the value of
/// the input crate, which the UI does not depend on.
const DEAD_ZONE: i16 = 4096;

/// A test of `kind` for `name` and the player, with an input for every
/// letter and both sticks.
pub(super) fn fixture(kind: DrawKind, player: u8, name: &str) -> PadTest {
    let mut test = PadTest::new(PadTestId(1), player, kind);
    test.name.push_cut(name);
    test.drawing.stick_dead_zone = DEAD_ZONE;
    test.remaining_ns = 30_000_000_000;
    test
}

/// Sets line `n` of `test`.
pub(super) fn line(test: &mut PadTest, n: usize, label: &'static str, text: &str, tone: LineTone) {
    if let Some(slot) = test.lines.get_mut(n) {
        *slot = PadTestLine {
            label,
            tone,
            ..PadTestLine::default()
        };
        slot.text.push_cut(text);
    }
}

/// Takes the input from `letters`, and from the right stick: a joystick
/// with two axes has none.
fn unbind(test: &mut PadTest, letters: &[PadLetter]) {
    for letter in letters {
        test.drawing.set_part(*letter, PartLook::Unbound);
    }
    test.drawing.sticks[1].look = PartLook::Unbound;
}

/// Draws `test` over the game list, or over the quick menu of a game.
fn show(frame: &mut UiFrame, theme: &Theme, form: Form, test: PadTest, game: bool) {
    let mut snap: Snapshot = if game { in_game() } else { with_systems() };
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &[], frame);
    if game {
        screens.update(&snap, &[UiAction::Menu], frame);
    }
    snap.pad_test = Some(test);
    screens.update(&snap, &[], frame);
}

/// An 8-button stick on an encoder of 12 buttons, top row 1 held and the
/// lever up (picture 02).
fn stick8_test() -> PadTest {
    let mut test = fixture(DrawKind::Stick8, 1, "USB Encoder");
    unbind(&mut test, &[]);
    test.drawing.set_part(PadLetter::Y, PartLook::Held);
    test.drawing.set_part(PadLetter::Up, PartLook::Held);
    test.remaining_ns = 23_400_000_000;
    line(
        &mut test,
        0,
        "Last:",
        "Button 0 = Y, top row 1",
        LineTone::Accent,
    );
    test
}

/// An 8-button stick in the game list.
pub(super) fn stick8(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut test = stick8_test();
    line(&mut test, 1, "Lever:", "Hat 0, up", LineTone::Dim);
    show(frame, theme, form, test, false);
}

/// The same stick in a game, with the words of the game (picture 02).
pub(super) fn in_game_stick8(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut test = stick8_test();
    line(&mut test, 1, "Game:", "Weak Punch", LineTone::Text);
    line(&mut test, 2, "Lever:", "Hat 0, up", LineTone::Dim);
    show(frame, theme, form, test, true);
}

/// A 6-button stick on an encoder of 8 buttons: no Start and no Select,
/// and two buttons with no place in the drawing. One of them is held.
pub(super) fn stick6(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut test = fixture(DrawKind::Stick6, 2, "USB Encoder");
    test.drawing.set_part(PadLetter::R2, PartLook::Held);
    let none = [
        PadLetter::Start,
        PadLetter::Select,
        PadLetter::L3,
        PadLetter::R3,
    ];
    unbind(&mut test, &none);
    line(&mut test, 0, "Last:", "Button 7 = R2", LineTone::Accent);
    line(&mut test, 1, "Lever:", "centre", LineTone::Dim);
    show(frame, theme, form, test, false);
}

/// A 6-button pad with 10 buttons, a stuck button and the D-pad left
/// (picture 04).
pub(super) fn pad6(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut test = fixture(DrawKind::Pad6, 1, "USB Gamepad");
    test.drawing.set_part(PadLetter::Left, PartLook::Held);
    test.drawing.set_part(PadLetter::A, PartLook::Warning);
    unbind(&mut test, &[PadLetter::L3, PadLetter::R3]);
    line(
        &mut test,
        0,
        "Last:",
        "Hat 0 left = Left, D-pad",
        LineTone::Accent,
    );
    line(
        &mut test,
        1,
        "Note:",
        "Button 2 (A) is stuck. Check the wire.",
        LineTone::Warning,
    );
    show(frame, theme, form, test, false);
}

/// A gamepad with a drifting left stick, the right stick moved and R2
/// half pressed (picture 03).
pub(super) fn gamepad(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut test = fixture(DrawKind::Gamepad, 2, "8BitDo Pro 2");
    test.remaining_ns = 25_600_000_000;
    test.drawing.set_part(PadLetter::B, PartLook::Held);
    test.drawing.sticks = [
        StickView {
            x: -1_000,
            y: 9_200,
            look: PartLook::Warning,
        },
        StickView {
            x: 22_900,
            y: -20_000,
            look: PartLook::Rest,
        },
    ];
    test.drawing.triggers = [0, 62];
    test.drawing.set_part(PadLetter::R2, PartLook::Held);
    line(
        &mut test,
        0,
        "Last:",
        "South button = B, bottom button",
        LineTone::Accent,
    );
    line(
        &mut test,
        1,
        "Note:",
        "Left stick Y drifts: 28 %.",
        LineTone::Warning,
    );
    show(frame, theme, form, test, false);
}

/// A gamepad with a stuck button in a game: the drawing with the least room
/// under it and the most lines.
pub(super) fn stuck_in_game(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut test = fixture(DrawKind::Gamepad, 1, "8BitDo Pro 2");
    test.drawing.set_part(PadLetter::R3, PartLook::Warning);
    test.drawing.set_part(PadLetter::Y, PartLook::Held);
    test.remaining_ns = 28_300_000_000;
    let last = "West button = Y, left button";
    line(&mut test, 0, "Last:", last, LineTone::Accent);
    line(&mut test, 1, "Game:", "Weak Punch", LineTone::Text);
    line(
        &mut test,
        2,
        "Note:",
        "Right stick press (R3) is stuck. Check the wire.",
        LineTone::Warning,
    );
    show(frame, theme, form, test, true);
}

/// A panel of the kind `Other` with every raw button that the app reads,
/// buttons 5 and 30 held.
pub(super) fn other_full(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut test = fixture(DrawKind::Other, 1, "USB Button Panel");
    let letters = [
        "Up", "Down", "Left", "Right", "A", "B", "X", "Y", "Select", "Start",
    ];
    for (i, cell) in test.drawing.cells.iter_mut().enumerate() {
        // `StackText` never fails; it drops what does not fit.
        let _ = write!(cell.raw, "B{i}");
        cell.letter.push_cut(letters.get(i).copied().unwrap_or(""));
        if i == 5 || i == 30 {
            cell.look = PartLook::Held;
        }
    }
    test.drawing.cell_count = u8::try_from(test.drawing.cells.len()).unwrap_or(0);
    let last = "Button 30 = not set";
    line(&mut test, 0, "Last:", last, LineTone::Accent);
    line(&mut test, 1, "Axes:", "none. Hats: none.", LineTone::Dim);
    show(frame, theme, form, test, false);
}

/// A dance mat adapter of the kind `Other`, button 14 held (picture
/// 11b).
pub(super) fn other(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut test = fixture(DrawKind::Other, 2, "Dance Mat Adapter");
    let letters = [
        "Y", "B", "A", "X", "L", "R", "", "", "Select", "Start", "", "", "Up", "Right", "Down",
        "Left",
    ];
    for (i, (cell, letter)) in test.drawing.cells.iter_mut().zip(letters).enumerate() {
        // `StackText` never fails; it drops what does not fit.
        let _ = write!(cell.raw, "B{i}");
        cell.letter.push_cut(letter);
        if i == 14 {
            cell.look = PartLook::Held;
        }
    }
    test.drawing.cell_count = u8::try_from(letters.len()).unwrap_or(0);
    line(&mut test, 0, "Last:", "Button 14 = Down", LineTone::Accent);
    line(&mut test, 1, "Axes:", "none. Hats: none.", LineTone::Dim);
    show(frame, theme, form, test, false);
}
