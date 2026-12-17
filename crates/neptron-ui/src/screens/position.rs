//! The picture position screen (OP-123): the D-pad moves the picture, the
//! shoulder buttons change its width, Accept stores, Back restores and the
//! menu button resets the level. The app applies each step at once and
//! sends the values back in the snapshot.
//!
//! For the monitor it shows the grid pattern under one caption box. Over a
//! game it draws the caption box alone: the app sends only its rows
//! ([`Position::band`]), so the rest of the screen shows the game.

use std::fmt::Write;

use crate::frame::UiFrame;
use crate::geom::{Color, Rect};
use crate::input::UiAction;
use crate::intent::{Intent, PictureIntent, PictureStep};
use crate::metrics::Metrics;
use crate::snapshot::{PicturePosition, PictureScope, Snapshot};
use crate::text::Align;

use super::LIMIT_TEXT;
use super::chrome;
use super::pattern;
use super::router::Nav;

/// The lines of the caption box.
const CAPTION_LINES: u32 = 4;
/// Space around the text of the caption box, in pixels.
const CAPTION_PAD_PX: u32 = 2;
/// The room between the caption box and the bottom of the safe area, in
/// pixels. On the grid pattern the dashed frame of the safe area shows in
/// it, so the player sees the bottom edge of the safe area while moving
/// the picture.
const CAPTION_LIFT_PX: u32 = 16;

const HELP_MOVE_WIDTH: &str = "D-pad: move  L/R: width";
const HELP_MOVE: &str = "D-pad: move";
const HELP_BUTTONS: &str = "A: store  B: back  X: reset";

/// The picture position screen of one level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Position {
    scope: PictureScope,
}

impl Position {
    pub(super) fn new(scope: PictureScope) -> Self {
        Self { scope }
    }

    /// The values of the screen, once the app has opened it.
    fn values(self, snap: &Snapshot) -> Option<PicturePosition> {
        snap.picture.filter(|p| p.scope == self.scope)
    }

    pub(super) fn handle(self, action: UiAction, snap: &Snapshot, out: &mut Vec<Intent>) -> Nav {
        let Some(values) = self.values(snap) else {
            return if action == UiAction::Back {
                Nav::Back
            } else {
                Nav::Stay
            };
        };
        let mut send = |intent| out.push(Intent::Picture(intent));
        let step = |axis, delta| PictureIntent::Step { axis, delta };
        match action {
            UiAction::Left => send(step(PictureStep::H, -1)),
            UiAction::Right => send(step(PictureStep::H, 1)),
            UiAction::Up => send(step(PictureStep::V, -1)),
            UiAction::Down => send(step(PictureStep::V, 1)),
            UiAction::Narrower if values.width.is_some() => send(step(PictureStep::Width, -1)),
            UiAction::Wider if values.width.is_some() => send(step(PictureStep::Width, 1)),
            UiAction::Narrower | UiAction::Wider => {}
            UiAction::Menu => send(PictureIntent::Reset),
            UiAction::Accept => {
                send(PictureIntent::Store);
                return Nav::Back;
            }
            UiAction::Back => {
                send(PictureIntent::Restore);
                return Nav::Back;
            }
        }
        Nav::Stay
    }

    /// Asks the app to open the level until the snapshot shows it.
    pub(super) fn request(self, snap: &Snapshot) -> Option<Intent> {
        self.values(snap)
            .is_none()
            .then_some(Intent::Picture(PictureIntent::Open(self.scope)))
    }

    /// The rows of the canvas that the screen draws over a game: the
    /// caption box. `None` for the monitor, which covers the canvas.
    pub(super) fn band(self, metrics: &Metrics) -> Option<(u32, u32)> {
        if self.scope == PictureScope::Monitor {
            return None;
        }
        let rect = caption_rect(metrics);
        Some((u32::try_from(rect.y).unwrap_or(0), rect.h))
    }

    pub(super) fn draw(self, snap: &Snapshot, metrics: &Metrics, frame: &mut UiFrame) {
        let rect = caption_rect(metrics);
        if self.scope == PictureScope::Monitor {
            pattern::draw_pattern(frame, metrics, snap.display.as_ref(), Some(rect));
        }
        frame.scene.rect(rect, Color::BLACK);
        let mut values = String::new();
        let help = match self.values(snap) {
            Some(p) => {
                write_values(&mut values, &p);
                match (p.limit, p.width) {
                    (true, _) => LIMIT_TEXT,
                    (false, Some(_)) => HELP_MOVE_WIDTH,
                    (false, None) => HELP_MOVE,
                }
            }
            None => HELP_MOVE_WIDTH,
        };
        let line_h = crate::font::GLYPH_HEIGHT + 1;
        let lines = [title(self.scope), values.as_str(), help, HELP_BUTTONS];
        for (i, text) in (0u32..).zip(lines) {
            let y = rect.y + i32::try_from(CAPTION_PAD_PX + i * line_h).unwrap_or(0);
            let line = Rect::new(rect.x, y, rect.w, line_h);
            chrome::label(frame, line, Align::Center, Color::WHITE, text);
        }
    }
}

/// The caption box: the width of the safe area, its bottom
/// [`CAPTION_LIFT_PX`] above the bottom of the safe area.
fn caption_rect(metrics: &Metrics) -> Rect {
    let safe = metrics.safe;
    let height = CAPTION_LINES * (crate::font::GLYPH_HEIGHT + 1) + 2 * CAPTION_PAD_PX;
    let bottom = safe.bottom() - i64::from(CAPTION_LIFT_PX);
    let y = (bottom - i64::from(height)) as i32;
    Rect::new(safe.x, y, safe.w, height)
}

fn title(scope: PictureScope) -> &'static str {
    match scope {
        PictureScope::Monitor => "Picture position: this screen",
        PictureScope::System => "Picture position: this system",
        PictureScope::Game => "Picture position: this game",
    }
}

/// `H +3  V -1  Width +2`, or `H +3  V -1` with no width.
pub(super) fn write_values(out: &mut String, p: &PicturePosition) {
    out.clear();
    // A write to a `String` cannot fail.
    let _ = write!(out, "H {}  V {}", signed(p.h), signed(p.v));
    if let Some(width) = p.width {
        let _ = write!(out, "  Width {}", signed(width));
    }
}

/// A value with its sign: `+3`, `-1`, `0`.
fn signed(v: i16) -> String {
    if v > 0 {
        format!("+{v}")
    } else {
        v.to_string()
    }
}

#[cfg(test)]
mod tests;
