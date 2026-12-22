//! The pictures of the mapping of a controller: the kind picker, the step
//! that shows where to press, the change of one button and the trial.

use core::fmt::Write;

use crate::frame::UiFrame;
use crate::geom::Rect;
use crate::metrics::{Form, Metrics, RULE_PX};
use crate::snapshot::{DRAW_KINDS, DrawKind, PadDrawing, PadMapping};
use crate::text::{self, Align, StackText};
use crate::theme::Theme;
use crate::tree::RowKind;
use crate::widgets::{Dialog, List, ListItem};

use super::super::chrome::{self, offset};
use super::super::pad_drawing::{self, Detail};
use super::super::pad_test;
use super::{LINE_BYTES, NANOS_PER_SECOND, PROGRESS_H_PX};

/// The choices of the trial, with the focus on `Keep` (see
/// [`Dialog::on_trial`]).
pub(super) const TRIAL_BUTTONS: [&str; 3] = ["Cancel", "Redo", "Keep"];
/// The way out of a step for a player whose controller is being mapped:
/// that controller sends no action.
const CANCEL_HINT: &str = "Keyboard Back: cancel";

/// What a step asks for, and the texts around it.
pub(super) struct Prompt<'a> {
    pub(super) title: &'a str,
    pub(super) right: &'a str,
    pub(super) prompt: &'a str,
    /// The part done of the whole, or `None` for a single change.
    pub(super) progress: Option<(u32, u32)>,
    pub(super) note: &'a str,
    /// The note asks the player to act: the warning colour.
    pub(super) alert: bool,
    /// What a hold does, for the hint band.
    pub(super) hold: &'a str,
}

/// Draws a step: the drawing with the target, the prompt in a bar, the
/// progress, the note and the time left.
pub(super) fn draw_step(
    frame: &mut UiFrame,
    theme: &Theme,
    metrics: &Metrics,
    mapping: &PadMapping,
    step: &Prompt<'_>,
) {
    let layout = chrome::frame(
        frame,
        theme,
        metrics,
        step.title,
        step.right,
        step.hold,
        CANCEL_HINT,
    );
    let colors = &theme.colors;
    let row = theme.row_height_px();
    let rows = chrome::box_rows(layout.content, theme);
    let (outer, inner) = chrome::rows_box(layout.content, theme, rows);
    chrome::boxed(frame, theme, outer);
    let inner = chrome::padded(inner, theme);
    let head = Rect::new(inner.x, inner.y, inner.w, row);
    chrome::label(frame, head, Align::Left, colors.text, &mapping.pad);
    let kind = mapping.drawing.kind.label();
    chrome::label(frame, head, Align::Right, colors.text_dim, kind);
    let end = draw_centred(
        frame,
        theme,
        &mapping.drawing,
        offset(inner.y, row + 4),
        inner,
    );

    let bar_w = outer.w - 4;
    // A long prompt takes two lines in portrait.
    let lines = text::wrap(step.prompt, bar_w).count();
    let bar_h = row * u32::try_from(lines).unwrap_or(1) + 2;
    let bar = Rect::new(offset(outer.x, 2), offset(end, 6), bar_w, bar_h);
    frame.scene.rect(bar, colors.accent);
    if lines <= 1 {
        chrome::label(frame, bar, Align::Center, colors.focus_text, step.prompt);
    } else {
        let mut top = offset(bar.y, 1);
        for line in text::wrap(step.prompt, bar_w) {
            let rect = Rect::new(bar.x, top, bar.w, row);
            chrome::label(frame, rect, Align::Center, colors.focus_text, line);
            top = offset(top, row);
        }
    }
    let mut y = offset(bar.y, bar.h + 4);
    if let Some((done, all)) = step.progress {
        let track = Rect::new(inner.x, y, inner.w, PROGRESS_H_PX);
        frame.scene.rect(track, colors.border);
        let trough = track.inset(2);
        frame.scene.rect(trough, colors.background);
        let part = u64::from(done) * u64::from(trough.w) / u64::from(all.max(1));
        let filled = u32::try_from(part).unwrap_or(trough.w).min(trough.w);
        let filled = Rect::new(trough.x, trough.y, filled, trough.h);
        frame.scene.rect(filled, colors.accent);
        y = offset(y, PROGRESS_H_PX + 2);
    }
    if !step.note.is_empty() {
        let room = u32::try_from(inner.bottom() - i64::from(y)).unwrap_or(0);
        let rect = Rect::new(inner.x, y, inner.w, room.saturating_sub(row));
        let color = if step.alert {
            colors.warning
        } else {
            colors.text_dim
        };
        chrome::paragraph(frame, theme, rect, color, step.note);
    }
    let mut left = StackText::<LINE_BYTES>::new();
    let seconds = mapping.remaining_ns.div_ceil(NANOS_PER_SECOND);
    // `StackText` never fails; it drops what does not fit.
    let _ = write!(left, "No input: cancel in {seconds} s");
    let last = Rect::new(inner.x, offset(inner.y, inner.h - row), inner.w, row);
    chrome::label(frame, last, Align::Left, colors.text_dim, left.as_str());
}

/// Draws the list of the kinds with the drawing of the focused one.
pub(super) fn draw_kinds(
    frame: &mut UiFrame,
    theme: &Theme,
    metrics: &Metrics,
    mapping: &PadMapping,
    cursor: usize,
    (marked, note): (DrawKind, &str),
) {
    let layout = chrome::frame(
        frame,
        theme,
        metrics,
        "Kind of controller",
        &mapping.pad,
        "Accept: choose",
        "Back: cancel",
    );
    let row = theme.row_height_px();
    let rows = chrome::box_rows(layout.content, theme);
    let (outer, inner) = chrome::rows_box(layout.content, theme, rows);
    chrome::boxed(frame, theme, outer);
    let count = DRAW_KINDS.len();
    let list_h = row * u32::try_from(count).unwrap_or(0);
    let mut list = List::new(Rect::new(inner.x, inner.y, inner.w, list_h), row);
    list.select(cursor, count);
    list.draw(frame, theme, count, |i| {
        let kind = DRAW_KINDS.get(i).copied().unwrap_or_default();
        ListItem {
            detail: (kind == marked && !note.is_empty()).then_some(note),
            kind: RowKind::Action,
            ..ListItem::new(kind.label())
        }
    });
    let rule_y = offset(inner.y, list_h + 2);
    let rule = Rect::new(offset(outer.x, 2), rule_y, outer.w - 4, RULE_PX);
    frame.scene.rect(rule, pad_drawing::rest_color(theme));
    let inner = chrome::padded(inner, theme);
    let focused = DRAW_KINDS.get(cursor).copied().unwrap_or_default();
    let mut shown = PadDrawing::new(focused);
    if focused == DrawKind::Other {
        shown.cells = mapping.drawing.cells;
        shown.cell_count = mapping.drawing.cell_count;
    }
    let top = offset(rule_y, RULE_PX + 6);
    draw_centred(frame, theme, &shown, top, inner);
}

/// Draws the trial: the test of the new map with its three choices.
pub(super) fn draw_trial(
    frame: &mut UiFrame,
    theme: &Theme,
    metrics: &Metrics,
    mapping: &PadMapping,
    dialog: &Dialog,
) {
    let mut player = StackText::<LINE_BYTES>::new();
    let mut left = StackText::<LINE_BYTES>::new();
    let seconds = mapping.remaining_ns.div_ceil(NANOS_PER_SECOND);
    if mapping.player > 0 {
        // `StackText` never fails; it drops what does not fit.
        let _ = write!(player, "Player {}", mapping.player);
    }
    // `StackText` never fails; it drops what does not fit.
    let _ = write!(left, "No input: old layout in {seconds} s");
    let layout = chrome::frame(
        frame,
        theme,
        metrics,
        "Keep this layout?",
        player.as_str(),
        "Accept: choose",
        left.as_str(),
    );
    let row = theme.row_height_px();
    let reserve = row + 6;
    let inner = pad_test::draw_board(
        frame,
        theme,
        layout.content,
        &mapping.pad,
        &mapping.drawing,
        &mapping.lines,
        reserve,
    );
    dialog.draw_buttons(frame, theme, &TRIAL_BUTTONS, &[], inner);
}

/// Draws `shown` centred in `inner` with its top at `top`. Returns the y
/// of its end.
fn draw_centred(
    frame: &mut UiFrame,
    theme: &Theme,
    shown: &PadDrawing,
    top: i32,
    inner: Rect,
) -> i32 {
    let (w, h) = pad_drawing::size(shown, inner.w, Detail::Letters);
    let left = offset(inner.x, inner.w.saturating_sub(w) / 2);
    pad_drawing::draw(frame, theme, shown, (left, top), inner.w, Detail::Letters);
    offset(top, h)
}

/// The time left before a question gives the old map back, for the hint
/// band.
pub(super) fn old_layout_in(mapping: &PadMapping, form: Form) -> StackText<LINE_BYTES> {
    let mut text = StackText::new();
    let seconds = mapping.remaining_ns.div_ceil(NANOS_PER_SECOND);
    // `StackText` never fails; it drops what does not fit.
    let _ = match form {
        Form::Landscape => write!(text, "No input: cancel in {seconds} s"),
        Form::Portrait => write!(text, "No input: {seconds} s"),
    };
    text
}
