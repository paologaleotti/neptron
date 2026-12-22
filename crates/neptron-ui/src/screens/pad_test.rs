//! The test screen of a controller: the drawing of its kind, lit by the
//! inputs held now, and the lines of the app under it. The app reads the
//! pad and decides everything; the screen draws the snapshot.

use core::fmt::Write;

use crate::font;
use crate::frame::UiFrame;
use crate::geom::Rect;
use crate::input::UiAction;
use crate::intent::Intent;
use crate::metrics::{Form, Metrics, RULE_PX};
use crate::snapshot::{LineTone, PadDrawing, PadTest, PadTestLine};
use crate::text::{Align, StackText};
use crate::theme::Theme;

use super::chrome::{self, offset};
use super::pad_drawing::{self as drawing, Detail};

/// The screen id of the test in the tree.
pub const PAD_TEST_SCREEN: &str = "pad-test";

/// The title of the screen.
const TITLE: &str = "Test controller";
/// The rule to leave, always in the hint band.
const LEAVE_HINT: &str = "Hold A+B: leave";
/// The label of the letters that the drawing has no place for.
const ALSO_LABEL: &str = "Also:";
/// The space over the line of those letters, in pixels.
const ALSO_TOP_PX: u32 = 2;
/// The characters of the label column of a line: `Lever: ` and a space.
const LABEL_CHARS: usize = 7;
/// The space above the drawing, under the name, in pixels.
const DRAWING_TOP_PX: u32 = 4;
/// The space between the drawing and the rule over the lines, in pixels.
const DRAWING_BOTTOM_PX: u32 = 4;
const NANOS_PER_SECOND: u64 = 1_000_000_000;
/// The longest line that the screen composes.
const LINE_BYTES: usize = 48;

/// What an action does on the test. Back comes only from a keyboard or
/// another controller: the app gives the UI no action of the controller
/// under test, whose buttons are test inputs. Every other action does
/// nothing.
pub(super) fn handle(action: UiAction, out: &mut Vec<Intent>) {
    if action == UiAction::Back && !out.contains(&Intent::LeavePadTest) {
        out.push(Intent::LeavePadTest);
    }
}

/// Draws the test over the whole canvas.
pub(super) fn draw(test: &PadTest, theme: &Theme, metrics: &Metrics, frame: &mut UiFrame) {
    let seconds = test.remaining_ns.div_ceil(NANOS_PER_SECOND);
    let mut player = StackText::<LINE_BYTES>::new();
    let mut countdown = StackText::<LINE_BYTES>::new();
    // `StackText` never fails; it drops what does not fit.
    let _ = if test.player > 0 {
        write!(player, "Player {}", test.player)
    } else {
        Ok(())
    };
    let _ = match metrics.form {
        Form::Landscape => write!(countdown, "No input: leave in {seconds} s"),
        Form::Portrait => write!(countdown, "No input: {seconds} s"),
    };
    let layout = chrome::frame(
        frame,
        theme,
        metrics,
        TITLE,
        player.as_str(),
        LEAVE_HINT,
        countdown.as_str(),
    );
    let name = test.name.as_str();
    draw_board(
        frame,
        theme,
        layout.content,
        name,
        &test.drawing,
        &test.lines,
        0,
    );
}

/// Draws the box of a test in `content`: the name and the kind, the
/// drawing with its values, the letters with no place, and `lines` under
/// it. The lines leave `reserve` pixels free at the end of the box.
/// Returns the inside of the box.
pub(super) fn draw_board(
    frame: &mut UiFrame,
    theme: &Theme,
    content: Rect,
    name: &str,
    shown: &PadDrawing,
    lines: &[PadTestLine],
    reserve: u32,
) -> Rect {
    let rows = chrome::box_rows(content, theme);
    let (outer, inner) = chrome::rows_box(content, theme, rows);
    chrome::boxed(frame, theme, outer);
    let inner = chrome::padded(inner, theme);
    let row = theme.row_height_px();
    let colors = &theme.colors;
    let head = Rect::new(inner.x, inner.y, inner.w, row);
    chrome::label(frame, head, Align::Left, colors.text, name);
    chrome::label(
        frame,
        head,
        Align::Right,
        colors.text_dim,
        shown.kind.label(),
    );

    let (w, h) = drawing::size(shown, inner.w, Detail::Values);
    let top = offset(inner.y, row + DRAWING_TOP_PX);
    let left = offset(inner.x, inner.w.saturating_sub(w) / 2);
    drawing::draw(frame, theme, shown, (left, top), inner.w, Detail::Values);

    let label_w = font::char_count_width(LABEL_CHARS);
    let mut end = offset(top, h);
    if drawing::has_also(shown) {
        let line = Rect::new(inner.x, offset(end, ALSO_TOP_PX), inner.w, row);
        chrome::label(frame, line, Align::Left, colors.text_dim, ALSO_LABEL);
        drawing::also(frame, theme, shown, (offset(line.x, label_w), line.y), row);
        end = offset(line.y, row);
    }
    let rule_y = offset(end, DRAWING_BOTTOM_PX);
    let rule = Rect::new(
        offset(outer.x, 2),
        rule_y,
        outer.w.saturating_sub(4),
        RULE_PX,
    );
    frame.scene.rect(rule, drawing::rest_color(theme));
    let first = offset(rule_y, RULE_PX + 2);
    let bottom = inner.bottom() - i64::from(reserve);
    let room = |y: i32| u32::try_from(bottom - i64::from(y)).unwrap_or(0);
    let mut y = first;
    for line in lines.iter().filter(|l| !l.label.is_empty()) {
        if room(y) < row {
            break;
        }
        let label = Rect::new(inner.x, y, label_w, row);
        chrome::label(frame, label, Align::Left, colors.text_dim, line.label);
        let color = match line.tone {
            LineTone::Accent => colors.accent,
            LineTone::Text => colors.text,
            LineTone::Dim => colors.text_dim,
            LineTone::Warning => colors.warning,
        };
        // The words of the game have any length: one row, so they leave
        // the room of the note.
        let rows = if line.tone == LineTone::Text {
            1
        } else {
            room(y) / row
        };
        let text = Rect::new(
            offset(inner.x, label_w),
            y,
            inner.w.saturating_sub(label_w),
            rows * row,
        );
        let lines = chrome::paragraph(frame, theme, text, color, line.text.as_str()).max(1);
        y = offset(y, lines * row);
    }
    inner
}

#[cfg(test)]
mod tests {
    use core::fmt::Write;

    use crate::frame::UiFrame;
    use crate::geom::Rect;
    use crate::input::UiAction;
    use crate::intent::Intent;
    use crate::metrics::{Form, Metrics};
    use crate::snapshot::{
        DRAW_KINDS, DrawKind, LineTone, PAD_LETTERS, PAD_TEST_CELLS, PAD_TEST_LINES, PadLetter,
        PadTest, PartLook, Snapshot,
    };
    use crate::theme::Theme;
    use crate::tree::WidgetKind;

    use super::super::Screens;
    use super::super::pad_test_scenes::{fixture, line};
    use super::{ALSO_LABEL, PAD_TEST_SCREEN, TITLE};

    use PadLetter as L;

    /// The letters that the drawing of `kind` shows as parts.
    fn letters_of(kind: DrawKind) -> &'static [PadLetter] {
        match kind {
            DrawKind::Gamepad => &[
                L::B,
                L::Y,
                L::Select,
                L::Start,
                L::Up,
                L::Down,
                L::Left,
                L::Right,
                L::A,
                L::X,
                L::L,
                L::R,
                L::L2,
                L::R2,
                L::L3,
                L::R3,
            ],
            DrawKind::Pad6 => &[
                L::B,
                L::Y,
                L::Select,
                L::Start,
                L::Up,
                L::Down,
                L::Left,
                L::Right,
                L::A,
                L::X,
                L::L,
                L::R,
                L::L2,
                L::R2,
            ],
            DrawKind::Stick6 => &[L::B, L::Y, L::Select, L::Start, L::A, L::X, L::L, L::R],
            DrawKind::Stick8 => &[
                L::B,
                L::Y,
                L::Select,
                L::Start,
                L::A,
                L::X,
                L::L,
                L::R,
                L::L2,
                L::R2,
            ],
            DrawKind::Other => &[],
        }
    }

    /// The fullest test of `kind`: a long name, every line used with a
    /// long text, and every cell of the grid.
    fn fullest(kind: DrawKind) -> PadTest {
        let mut test = fixture(
            kind,
            8,
            "Arcade Fighting Stick With A Very Long Product Name",
        );
        let long =
            "Button 31 (Select, the button in the middle of the panel) is stuck. Check the wire.";
        for n in 0..PAD_TEST_LINES {
            line(&mut test, n, "Note:", long, LineTone::Warning);
        }
        for (i, cell) in test.drawing.cells.iter_mut().enumerate() {
            // `StackText` never fails; it drops what does not fit.
            let _ = write!(cell.raw, "B{i}");
            cell.letter.push_cut("Select");
        }
        test.drawing.cell_count = u8::try_from(PAD_TEST_CELLS).unwrap_or(0);
        test
    }

    fn draw(test: PadTest, form: Form) -> UiFrame {
        let mut frame = UiFrame::new();
        let mut screens = Screens::with_form(Theme::default(), form);
        let snap = Snapshot {
            pad_test: Some(test),
            ..Snapshot::default()
        };
        screens.update(&snap, &[], &mut frame);
        frame
    }

    fn bottom(rect: Rect) -> i64 {
        rect.bottom()
    }

    #[test]
    fn every_drawing_shows_its_letters_and_fits_both_canvases() {
        let theme = Theme::default();
        for form in [Form::Landscape, Form::Portrait] {
            let content = Metrics::of(form, &theme).content;
            for kind in DRAW_KINDS {
                let frame = draw(fullest(kind), form);
                assert_eq!(frame.tree.screen(), PAD_TEST_SCREEN);
                let parts: Vec<_> = frame
                    .tree
                    .rows()
                    .filter(|r| r.widget == WidgetKind::Grid)
                    .collect();
                for letter in letters_of(kind) {
                    assert!(
                        parts.iter().any(|p| p.label == letter.name()),
                        "{form:?} {kind:?}: no part {letter:?}"
                    );
                }
                if kind == DrawKind::Other {
                    assert!(!parts.is_empty(), "{form:?}: the grid is empty");
                }
                for part in &parts {
                    assert!(
                        content.contains(&part.rect),
                        "{form:?} {kind:?}: {} at {:?} is out of {content:?}",
                        part.label,
                        part.rect
                    );
                }
                let end = parts.iter().map(|p| bottom(p.rect)).max().unwrap_or(0);
                let first = frame
                    .tree
                    .rows()
                    .find(|r| r.label == "Note:")
                    .map(|r| r.rect);
                let Some(first) = first else {
                    panic!("{form:?} {kind:?}: no line under the drawing");
                };
                assert!(
                    i64::from(first.y) >= end,
                    "{form:?} {kind:?}: the first line at {} is over the drawing to {end}",
                    first.y
                );
                assert!(content.contains(&first), "{form:?} {kind:?}: {first:?}");
            }
        }
    }

    #[test]
    fn the_screen_shows_the_title_the_player_and_the_rule_to_leave() {
        let mut test = fixture(DrawKind::Stick8, 3, "Pad");
        test.remaining_ns = 12_300_000_000;
        let frame = draw(test, Form::Landscape);
        let labels: Vec<&str> = frame.tree.rows().map(|r| r.label).collect();
        for want in [
            TITLE,
            "Player 3",
            "Hold A+B: leave",
            "No input: leave in 13 s",
        ] {
            assert!(labels.contains(&want), "{want} in {labels:?}");
        }
        let frame = draw(test, Form::Portrait);
        let labels: Vec<&str> = frame.tree.rows().map(|r| r.label).collect();
        assert!(labels.contains(&"No input: 13 s"), "{labels:?}");
    }

    #[test]
    fn a_letter_with_no_place_shows_under_the_drawing_and_lights() {
        let look = |frame: &UiFrame, name: &str| {
            frame
                .tree
                .rows()
                .find(|r| r.widget == WidgetKind::Grid && r.label == name)
                .and_then(|r| r.value.map(str::to_owned))
        };
        for form in [Form::Landscape, Form::Portrait] {
            for kind in DRAW_KINDS {
                let mut test = fixture(kind, 1, "Pad");
                test.drawing.set_part(L::L2, PartLook::Held);
                test.drawing.set_part(L::R3, PartLook::Held);
                test.drawing.sticks[1].x = i16::MAX;
                let frame = draw(test, form);
                if kind != DrawKind::Other {
                    for letter in PAD_LETTERS {
                        let lever = matches!(letter, L::Up | L::Down | L::Left | L::Right)
                            && matches!(kind, DrawKind::Stick6 | DrawKind::Stick8);
                        let shown = look(&frame, if lever { "Lever" } else { letter.name() });
                        assert!(shown.is_some(), "{form:?} {kind:?}: {letter:?} is dark");
                    }
                    assert_eq!(look(&frame, "L2").as_deref(), Some("held"), "{kind:?}");
                    assert_eq!(look(&frame, "R3").as_deref(), Some("held"), "{kind:?}");
                    assert!(look(&frame, "Right stick").is_some(), "{kind:?}");
                }
                let also = frame.tree.rows().any(|r| r.label == ALSO_LABEL);
                let whole = matches!(kind, DrawKind::Gamepad | DrawKind::Other);
                assert_eq!(also, !whole, "{form:?} {kind:?}");
            }
        }
        let mut test = fixture(DrawKind::Stick6, 1, "Pad");
        for letter in [L::L2, L::R2, L::L3, L::R3] {
            test.drawing.set_part(letter, PartLook::Unbound);
        }
        test.drawing.sticks[1].look = PartLook::Unbound;
        let frame = draw(test, Form::Landscape);
        assert!(!frame.tree.rows().any(|r| r.label == ALSO_LABEL));
        assert_eq!(look(&frame, "L2"), None, "no input: nothing to show");
    }

    #[test]
    fn a_part_shows_its_look() {
        let mut test = fixture(DrawKind::Pad6, 1, "Pad");
        test.drawing.set_part(L::A, PartLook::Held);
        test.drawing.set_part(L::B, PartLook::Warning);
        test.drawing.set_part(L::Start, PartLook::Unbound);
        let frame = draw(test, Form::Landscape);
        let look = |name: &str| {
            frame
                .tree
                .rows()
                .find(|r| r.widget == WidgetKind::Grid && r.label == name)
                .and_then(|r| r.value.map(str::to_owned))
        };
        assert_eq!(look("A").as_deref(), Some("held"));
        assert_eq!(look("B").as_deref(), Some("warning"));
        assert_eq!(look("Start").as_deref(), Some("none"));
        assert_eq!(look("X").as_deref(), Some("rest"));
    }

    #[test]
    fn back_leaves_and_no_other_action_does_anything() {
        let snap = Snapshot {
            pad_test: Some(fixture(DrawKind::Gamepad, 1, "Pad")),
            ..Snapshot::default()
        };
        let mut screens = Screens::with_form(Theme::default(), Form::Landscape);
        let mut frame = UiFrame::new();
        let others = [
            UiAction::Accept,
            UiAction::Up,
            UiAction::Down,
            UiAction::Left,
            UiAction::Right,
            UiAction::Menu,
        ];
        screens.update(&snap, &[], &mut frame);
        let before = frame.intents.clone();
        screens.update(&snap, &others, &mut frame);
        assert_eq!(frame.intents, before);
        screens.update(&snap, &[UiAction::Back, UiAction::Back], &mut frame);
        let leaves = frame.intents.iter().filter(|i| **i == Intent::LeavePadTest);
        assert_eq!(leaves.count(), 1, "{:?}", frame.intents);
    }
}
