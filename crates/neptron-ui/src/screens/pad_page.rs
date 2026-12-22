//! The head of the page of a controller: its drawing, lit by the inputs
//! held now, its name and where its map comes from. The rows of the page
//! are the rows of a settings page under it.

use crate::font;
use crate::frame::UiFrame;
use crate::geom::Rect;
use crate::metrics::{Form, Metrics};
use crate::snapshot::{DrawKind, PadPage, PageId, Snapshot};
use crate::text::Align;
use crate::theme::Theme;

use super::chrome::{self, offset};
use super::pad_drawing::{self, Detail};

/// The space between the drawing and the texts beside it, in pixels.
const TEXT_GAP_PX: u32 = 12;
/// The space under the head, in pixels.
const HEAD_BOTTOM_PX: u32 = 4;
/// The space between the name line and a drawing under it, in pixels.
const DRAWING_TOP_PX: u32 = 2;
/// The fewest characters of the texts beside a drawing. A narrower box
/// puts them on a line above it.
const TEXT_CHARS_MIN: usize = 10;

/// The head of `page` in `snap`, or `None` for a page with no head.
pub(super) fn of(snap: &Snapshot, page: PageId) -> Option<&PadPage> {
    snap.pad_page.as_ref().filter(|head| head.page == page)
}

/// The height of `head` in the box `outer` of the page, in pixels.
pub(super) fn head_height(head: &PadPage, outer: Rect, theme: &Theme) -> u32 {
    let inner = inside(outer, theme);
    let row = theme.row_height_px();
    let (w, h) = pad_drawing::size(&head.drawing, inner.w, Detail::Letters);
    let height = match place(head.drawing.kind, inner.w, w) {
        Place::Beside => h,
        Place::Above => row + DRAWING_TOP_PX + h,
        Place::Alone => row,
    };
    height + HEAD_BOTTOM_PX
}

/// Draws `head` at the top of the box `outer`.
pub(super) fn draw_head(
    frame: &mut UiFrame,
    theme: &Theme,
    metrics: &Metrics,
    outer: Rect,
    head: &PadPage,
) {
    let inner = inside(outer, theme);
    let row = theme.row_height_px();
    let (name, layout) = (head.name.as_str(), head.layout.as_str());
    let (bright, dim) = (theme.colors.text, theme.colors.text_dim);
    let (w, h) = pad_drawing::size(&head.drawing, inner.w, Detail::Letters);
    let place = place(head.drawing.kind, inner.w, w);
    if place == Place::Beside {
        let at = (inner.x, inner.y);
        pad_drawing::draw(frame, theme, &head.drawing, at, inner.w, Detail::Letters);
        let left = w + TEXT_GAP_PX;
        let text = Rect::new(
            offset(inner.x, left),
            offset(inner.y, row),
            inner.w.saturating_sub(left),
            h.saturating_sub(row),
        );
        let used = chrome::paragraph(frame, theme, text, bright, name) * row;
        let rest = Rect::new(
            text.x,
            offset(text.y, used),
            text.w,
            text.h.saturating_sub(used),
        );
        chrome::paragraph(frame, theme, rest, dim, layout);
        return;
    }
    let line = Rect::new(inner.x, inner.y, inner.w, row);
    // A narrow line has no room for a long name and the layout: the name
    // says which controller the page is for, so it stays.
    let layout_w = font::text_width(layout) + 2 * font::ADVANCE;
    let both = font::text_width(name) + layout_w <= inner.w;
    if both || metrics.form == Form::Landscape {
        let room = Rect::new(line.x, line.y, line.w.saturating_sub(layout_w), line.h);
        chrome::label(frame, room, Align::Left, bright, name);
        chrome::label(frame, line, Align::Right, dim, layout);
    } else {
        chrome::label(frame, line, Align::Left, bright, name);
    }
    if place == Place::Above {
        let at = (
            offset(inner.x, inner.w.saturating_sub(w) / 2),
            offset(inner.y, row + DRAWING_TOP_PX),
        );
        pad_drawing::draw(frame, theme, &head.drawing, at, inner.w, Detail::Letters);
    }
}

/// Where the name stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    /// Right of the drawing.
    Beside,
    /// On a line above the drawing.
    Above,
    /// On a line with no drawing: the kind `Other`, whose rows show what
    /// is held.
    Alone,
}

fn place(kind: DrawKind, room: u32, drawing: u32) -> Place {
    let text = font::char_count_width(TEXT_CHARS_MIN);
    if kind == DrawKind::Other {
        Place::Alone
    } else if drawing + TEXT_GAP_PX + text <= room {
        Place::Beside
    } else {
        Place::Above
    }
}

/// The room of the head in the box of the page.
fn inside(outer: Rect, theme: &Theme) -> Rect {
    chrome::padded(outer.inset(3), theme)
}
