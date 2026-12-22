//! The options of a layout: the drawing of the controller under the list,
//! with the letters of the game on the places that the focused option gives
//! them.

use crate::frame::UiFrame;
use crate::geom::Rect;
use crate::metrics::RULE_PX;
use crate::snapshot::{ChoiceOption, LayoutPicture};
use crate::text::{self, Align};
use crate::theme::Theme;
use crate::tree::{TreeRow, WidgetKind};

use super::chrome::{self, offset};
use super::pad_drawing::{self, Detail};

/// The space between the last row and the rule under it, in pixels.
const RULE_TOP_PX: u32 = 2;
/// The space between the rule and the drawing, in pixels.
const DRAWING_TOP_PX: u32 = 6;
/// The space between the drawing and the name of the controller, in pixels.
const NAME_TOP_PX: u32 = 4;

/// Where the parts of the choice stand.
pub(super) struct Places {
    /// The box of the whole choice.
    pub(super) outer: Rect,
    /// The rows of the options.
    pub(super) rows: Rect,
    /// The area under the rows: the rule, the drawing and the name of the
    /// controller.
    pub(super) picture: Rect,
}

/// The places in `area` for `options`, whose rows need `lines` lines. The
/// drawing keeps its room, and rows with no room scroll.
pub(super) fn places(area: Rect, options: &[ChoiceOption], lines: u32, theme: &Theme) -> Places {
    let row = theme.row_height_px();
    let (outer, inner) = chrome::rows_box(area, theme, chrome::box_rows(area, theme));
    let width = chrome::padded(inner, theme).w;
    let drawing_h = options
        .iter()
        .filter_map(|o| o.layout.as_deref())
        .map(|l| pad_drawing::size(&l.drawing, width, Detail::Letters).1)
        .max()
        .unwrap_or(0);
    let under = RULE_TOP_PX + RULE_PX + DRAWING_TOP_PX + drawing_h + NAME_TOP_PX + row;
    let most = (inner.h.saturating_sub(under) / row).max(1);
    let rows_h = lines.min(most) * row;
    Places {
        outer,
        rows: Rect::new(inner.x, inner.y, inner.w, rows_h),
        picture: Rect::new(
            inner.x,
            offset(inner.y, rows_h),
            inner.w,
            inner.h.saturating_sub(rows_h),
        ),
    }
}

/// Draws the rule and the picture of `layout` in the area under the rows.
pub(super) fn draw(frame: &mut UiFrame, theme: &Theme, area: Rect, layout: Option<&LayoutPicture>) {
    let rule = Rect::new(area.x, offset(area.y, RULE_TOP_PX), area.w, RULE_PX);
    frame.scene.rect(rule, pad_drawing::rest_color(theme));
    let Some(layout) = layout else {
        return;
    };
    let inner = chrome::padded(area, theme);
    let (w, h) = pad_drawing::size(&layout.drawing, inner.w, Detail::Letters);
    let top = offset(rule.y, RULE_PX + DRAWING_TOP_PX);
    let at = (offset(inner.x, inner.w.saturating_sub(w) / 2), top);
    pad_drawing::draw_named(frame, theme, &layout.drawing, &layout.names, at, inner.w);
    let name = Rect::new(
        inner.x,
        offset(top, h + NAME_TOP_PX),
        inner.w,
        theme.row_height_px(),
    );
    let (color, pad) = (theme.colors.text_dim, layout.pad.as_str());
    text::draw_short(&mut frame.scene, name, Align::Center, color, pad);
    frame.tree.push(TreeRow {
        widget: WidgetKind::Label,
        kind: None,
        label: pad,
        value: None,
        source: None,
        rect: name,
        focused: false,
        clipped: false,
    });
}
