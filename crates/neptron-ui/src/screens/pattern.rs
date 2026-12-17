//! The grid test pattern, to adjust the geometry of the picture and to see
//! how much of the canvas the monitor shows.
//!
//! The pattern does not follow the skin: its pixels are fixed, so one
//! photo of a monitor compares with another. It covers the canvas of the
//! form. A point "between" two pixels is the line where they meet: the
//! canvas centre is between columns 159 and 160 and between rows 119 and
//! 120. On the 320x240 canvas it draws, in this order:
//!
//! 1. Black on every pixel.
//! 2. The grid, grey `#505050`, lines two pixels wide, centred on the
//!    canvas on both axes: columns `160 + 16k - 1` and `160 + 16k` for `k`
//!    = -9 to 9 (15 and 16 up to 303 and 304), rows `120 + 16j - 1` and
//!    `120 + 16j` for `j` = -7 to 7 (7 and 8 up to 231 and 232). The canvas
//!    centre lies on grid lines.
//! 3. The 10 % frame, amber `#F0C030`, one pixel, solid: the outline of
//!    columns 32 to 287 and rows 24 to 215 (a tenth of each axis in from
//!    each side).
//! 4. The 5 % frame, cyan `#50C8F0`, one pixel, dashed: the outline of the
//!    safe area of the menus ([`Metrics::safe`], a twentieth of each axis),
//!    columns 16 to 303 and rows 12 to 227. A pixel of a side at distance
//!    `d` from the nearer end of that side is lit when `d mod 8 < 4`: dashes
//!    of 4 with gaps of 4, laid from both corners to the middle. So each
//!    corner is lit, the top and bottom sides have a gap of 8 at columns
//!    156 to 163, and the left and right sides a dash of 8 at rows 116 to
//!    123.
//! 5. The border, white, one pixel on the exact edge: column 0, column
//!    319, row 0 and row 239, each the full length.
//! 6. The ticks, white, two pixels wide on the centre lines, 10 pixels
//!    long, just outside the plate (step 9): columns 159 and 160 above and
//!    below it, rows 119 and 120 left and right of it. With the plate of
//!    three lines and a 17-character mode: rows 85 to 94 and 145 to 154,
//!    columns 90 to 99 and 220 to 229.
//! 7. Four small circles, white, one pixel. A pixel is lit when its centre
//!    lies at a distance `d` from the centre of the circle with
//!    `23 < d <= 24`. Each centre is a grid crossing: the one nearest the
//!    corner whose circle keeps 2 pixels or more inside the 5 % frame. The
//!    centres are (48, 40), (272, 40), (48, 200) and (272, 200), each
//!    between pixels; the top-left circle covers columns 24 to 71 and rows
//!    16 to 63.
//! 8. The large circle, white, two pixels thick, on the canvas centre: a
//!    pixel is lit when `102 < d <= 104`. The outer radius is half the
//!    short side less 16. It covers columns 56 to 263 and rows 16 to 223.
//!    The canvas pixels are square on a 4:3 screen, so a circle that is
//!    round on the glass shows the geometry is right.
//! 9. The plate, centred on the canvas: a white frame of one pixel, black
//!    inside, and one line of text for each of `NEPTRON` (amber `#F0C030`),
//!    the mode on screen (white, for example `320x240p 60.00 Hz`) and its
//!    line rate (grey `#A0A0A0`, for example `15.73 kHz`). A line with no
//!    text is left out, so with no mode known the plate shows `NEPTRON`
//!    alone. The plate is `6c + 18` pixels wide, with `c` the characters
//!    of the longest line (32 at most; a longer text ends in `...`), and
//!    `14n + 8` pixels high for `n` lines. Each line is 12 pixels high, 2
//!    pixels under the line before it, centred in the width; the first
//!    starts 5 pixels under the top edge. With a 17-character mode: columns
//!    100 to 219, rows 95 to 144, text at rows 100, 114 and 128.
//! 10. The text `Back: return`, white, on a black box of columns 120 to
//!     199 and rows 215 to 227, at the bottom of the safe area.
//!
//! The picture position screen draws steps 1 to 9 under its caption box.
//! It leaves out the plate and the ticks when the plate overlaps that box.
//!
//! A monitor that shows the white border shows the whole canvas. A monitor
//! that cuts the border but shows the whole cyan frame shows the safe
//! area, so every menu is visible. The amber frame shows a heavier
//! overscan. The portrait canvas (240x320) follows the same rules with
//! its own sizes.

use crate::frame::UiFrame;
use crate::geom::{Color, Rect};
use crate::input::UiAction;
use crate::metrics::Metrics;
use crate::snapshot::DisplayInfo;
use crate::text::Align;

use super::chrome;
use super::router::Nav;

/// The pitch of the grid, in pixels.
pub const GRID_PITCH_PX: u32 = 16;
/// The width of a grid line and of a tick, in pixels.
const LINE_PX: u32 = 2;
/// The inset of the amber frame from each side, in per cent of the axis.
const INNER_FRAME_PERCENT: u32 = 10;
/// The length of a dash of the cyan frame, in pixels.
const DASH_PX: u32 = 4;
/// The length of a gap of the cyan frame, in pixels.
const DASH_GAP_PX: u32 = 4;
/// Half the short side of the canvas less the outer radius of the large
/// circle, in pixels.
const CIRCLE_EDGE_GAP_PX: u32 = 16;
/// The thickness of the large circle, in pixels.
const CIRCLE_THICKNESS_PX: u32 = 2;
/// The outer radius of a small circle, in pixels.
const SMALL_CIRCLE_RADIUS_PX: u32 = 24;
/// The thickness of a small circle, in pixels.
const SMALL_CIRCLE_THICKNESS_PX: u32 = 1;
/// The least room between a small circle and the cyan frame, in pixels.
const SMALL_CIRCLE_ROOM_PX: u32 = 2;
/// The length of a tick, in pixels.
const TICK_PX: u32 = 10;
/// The longest line of the plate, in characters.
const PLATE_TEXT_CHARS_MAX: u32 = 32;
/// The frame line of the plate, in pixels.
const PLATE_BORDER_PX: u32 = 1;
/// The space between the frame of the plate and the text, left and right,
/// in pixels.
const PLATE_PAD_X_PX: u32 = 8;
/// The space between the frame of the plate and the text, above and
/// below, in pixels.
const PLATE_PAD_Y_PX: u32 = 4;
/// The height of a line of the plate, in pixels.
const PLATE_LINE_PX: u32 = crate::font::GLYPH_HEIGHT;
/// The space between two lines of the plate, in pixels. With it a plate
/// has an even height, so it centres on the canvas to the pixel.
const PLATE_LINE_GAP_PX: u32 = 2;
/// Space on each side of the caption text, in pixels.
const CAPTION_PAD_PX: u32 = 4;

const GRID: Color = Color::rgb(0x50, 0x50, 0x50);
const INNER_FRAME: Color = Color::rgb(0xF0, 0xC0, 0x30);
const SAFE_FRAME: Color = Color::rgb(0x50, 0xC8, 0xF0);
const BORDER: Color = Color::WHITE;
const CIRCLE: Color = Color::WHITE;
const TICK: Color = Color::WHITE;
const PLATE_FRAME: Color = Color::WHITE;
const TITLE: Color = Color::rgb(0xF0, 0xC0, 0x30);
const MODE: Color = Color::WHITE;
const LINE_RATE: Color = Color::rgb(0xA0, 0xA0, 0xA0);
const TITLE_TEXT: &str = "NEPTRON";
const CAPTION: &str = "Back: return";

/// Accept or back closes the pattern. The other actions do nothing, so a
/// player can touch the pad while adjusting the monitor.
pub(super) fn handle(action: UiAction) -> Nav {
    match action {
        UiAction::Accept | UiAction::Back => Nav::Back,
        _ => Nav::Stay,
    }
}

pub(super) fn draw(frame: &mut UiFrame, metrics: &Metrics, display: Option<&DisplayInfo>) {
    draw_pattern(frame, metrics, display, None);
    let centre_x = (metrics.canvas.width() / 2) as i32;
    draw_caption(frame, metrics.safe, centre_x);
}

/// The pattern with no caption: steps 1 to 9. The plate and its ticks are
/// left out when the plate overlaps `keep_clear`, the box that a screen
/// draws over the pattern.
pub(super) fn draw_pattern(
    frame: &mut UiFrame,
    metrics: &Metrics,
    display: Option<&DisplayInfo>,
    keep_clear: Option<Rect>,
) {
    let (width, height) = (metrics.canvas.width(), metrics.canvas.height());
    let centre = (width as i32 / 2, height as i32 / 2);
    frame.scene.rect(metrics.canvas.rect(), Color::BLACK);
    draw_grid(frame, metrics);
    outline(frame, inner_frame(metrics), INNER_FRAME);
    dashed_outline(frame, metrics.safe);
    outline(frame, metrics.canvas.rect(), BORDER);
    let lines = plate_lines(display);
    let plate = plate_rect(centre, &lines);
    let show_plate = keep_clear.is_none_or(|k| k.intersect(&plate).is_none());
    if show_plate {
        draw_ticks(frame, centre, plate);
    }
    for corner in small_circle_centres(metrics) {
        draw_ring(
            frame,
            corner,
            SMALL_CIRCLE_RADIUS_PX,
            SMALL_CIRCLE_THICKNESS_PX,
        );
    }
    draw_ring(frame, centre, circle_radius(metrics), CIRCLE_THICKNESS_PX);
    if show_plate {
        draw_plate(frame, plate, &lines);
    }
}

/// Step 2: grid lines at the canvas centre and every pitch from it, up to
/// one pixel inside the edge.
fn draw_grid(frame: &mut UiFrame, metrics: &Metrics) {
    let (width, height) = (metrics.canvas.width(), metrics.canvas.height());
    let (centre_x, centre_y) = ((width / 2) as i32, (height / 2) as i32);
    let pitch = GRID_PITCH_PX as i32;
    let columns = (centre_x - 1) / pitch;
    for k in -columns..=columns {
        let x = centre_x + k * pitch - 1;
        frame.scene.rect(Rect::new(x, 0, LINE_PX, height), GRID);
    }
    let rows = (centre_y - 1) / pitch;
    for j in -rows..=rows {
        let y = centre_y + j * pitch - 1;
        frame.scene.rect(Rect::new(0, y, width, LINE_PX), GRID);
    }
}

/// The area inside the amber frame, its outline included.
fn inner_frame(metrics: &Metrics) -> Rect {
    let (width, height) = (metrics.canvas.width(), metrics.canvas.height());
    let inset_x = width * INNER_FRAME_PERCENT / 100;
    let inset_y = height * INNER_FRAME_PERCENT / 100;
    Rect::new(
        inset_x as i32,
        inset_y as i32,
        width - 2 * inset_x,
        height - 2 * inset_y,
    )
}

/// A one-pixel outline on the outer pixels of `rect`.
fn outline(frame: &mut UiFrame, rect: Rect, color: Color) {
    let right = (rect.right() - 1) as i32;
    let bottom = (rect.bottom() - 1) as i32;
    for side in [
        Rect::new(rect.x, rect.y, rect.w, 1),
        Rect::new(rect.x, bottom, rect.w, 1),
        Rect::new(rect.x, rect.y, 1, rect.h),
        Rect::new(right, rect.y, 1, rect.h),
    ] {
        frame.scene.rect(side, color);
    }
}

/// Step 4: the dashed outline of `rect`.
fn dashed_outline(frame: &mut UiFrame, rect: Rect) {
    let right = (rect.right() - 1) as i32;
    let bottom = (rect.bottom() - 1) as i32;
    for (start, length) in dashes(rect.w) {
        let x = rect.x + start as i32;
        frame
            .scene
            .rect(Rect::new(x, rect.y, length, 1), SAFE_FRAME);
        frame
            .scene
            .rect(Rect::new(x, bottom, length, 1), SAFE_FRAME);
    }
    for (start, length) in dashes(rect.h) {
        let y = rect.y + start as i32;
        frame
            .scene
            .rect(Rect::new(rect.x, y, 1, length), SAFE_FRAME);
        frame.scene.rect(Rect::new(right, y, 1, length), SAFE_FRAME);
    }
}

/// The dashes of a side of `length` pixels, as start and length: those of
/// the first half from the start, and their mirror images from the end.
fn dashes(length: u32) -> impl Iterator<Item = (u32, u32)> {
    let half = length.div_ceil(2);
    (0..half)
        .step_by((DASH_PX + DASH_GAP_PX) as usize)
        .flat_map(move |start| {
            let end = (start + DASH_PX).min(half);
            [(start, end - start), (length - end, end - start)]
        })
}

/// The outer radius of the large circle, in pixels.
fn circle_radius(metrics: &Metrics) -> u32 {
    let short = metrics.canvas.width().min(metrics.canvas.height());
    short / 2 - CIRCLE_EDGE_GAP_PX
}

/// Step 7: the centres of the small circles, as points between pixels.
fn small_circle_centres(metrics: &Metrics) -> [(i32, i32); 4] {
    let (width, height) = (
        metrics.canvas.width() as i32,
        metrics.canvas.height() as i32,
    );
    let reach = (SMALL_CIRCLE_RADIUS_PX + SMALL_CIRCLE_ROOM_PX) as i32;
    let left = crossing_from(width / 2, metrics.safe.x + reach);
    let top = crossing_from(height / 2, metrics.safe.y + reach);
    let (right, bottom) = (width - left, height - top);
    [(left, top), (right, top), (left, bottom), (right, bottom)]
}

/// The first grid line at or after `least`, on an axis whose grid lines
/// lie every pitch from `centre`.
fn crossing_from(centre: i32, least: i32) -> i32 {
    let pitch = GRID_PITCH_PX as i32;
    centre - (centre - least).div_euclid(pitch) * pitch
}

/// Steps 7 and 8: the pixels whose centres lie at a distance `d` from
/// `centre` with `outer - thickness < d <= outer`. `centre` is a point
/// between pixels, so the ring has an even diameter.
///
/// All in integers: with the pixel at offset `i`, `j` from the centre
/// (0 is the first pixel on each side), its centre lies at `i + 1/2`,
/// `j + 1/2`, so it is inside a circle of radius `r` when
/// `(2i + 1)^2 + (2j + 1)^2 <= 4r^2`. For each `j` an [`Edge`] walks the
/// last `i` inside each circle. The ring is symmetric in 8 ways, so the
/// rows of one octant (`i <= j`) give 8 runs each: their mirror images in
/// the four quadrants, and the same turned into columns.
fn draw_ring(frame: &mut UiFrame, centre: (i32, i32), outer_px: u32, thickness_px: u32) {
    let mut outer = Edge::new(outer_px);
    let mut inner = Edge::new(outer_px.saturating_sub(thickness_px));
    for j in 0..outer_px {
        let Some(last) = outer.last_inside(j) else {
            break;
        };
        let first = inner.last_inside(j).map_or(0, |i| i + 1);
        let last = last.min(j);
        if first > last {
            continue;
        }
        let run = last - first + 1;
        for (x, y) in octant_runs(centre, j, first, last) {
            frame.scene.rect(Rect::new(x, y, run, 1), CIRCLE);
        }
        for (y, x) in octant_runs((centre.1, centre.0), j, first, last) {
            frame.scene.rect(Rect::new(x, y, 1, run), CIRCLE);
        }
    }
}

/// The start of the run of pixels `first` to `last` from `centre` along
/// one axis, at offset `j` along the other, in each of the four quadrants.
fn octant_runs(centre: (i32, i32), j: u32, first: u32, last: u32) -> [(i32, i32); 4] {
    let (cx, cy) = centre;
    let (first, last, j) = (first as i32, last as i32, j as i32);
    let ahead = cx + first;
    let behind = cx - 1 - last;
    let (below, above) = (cy + j, cy - 1 - j);
    [
        (ahead, below),
        (behind, below),
        (ahead, above),
        (behind, above),
    ]
}

/// The edge of a circle about a point between pixels, walked one row at a
/// time from the centre outwards.
struct Edge {
    /// `4r^2`.
    limit: i64,
    /// The last offset inside the circle on the row asked last; -1 when
    /// none.
    last: i64,
}

impl Edge {
    fn new(radius_px: u32) -> Self {
        Self {
            limit: 4 * i64::from(radius_px) * i64::from(radius_px),
            last: i64::from(radius_px),
        }
    }

    /// The last offset inside the circle on row `j`. The rows must come in
    /// rising order: the edge only moves inwards.
    fn last_inside(&mut self, j: u32) -> Option<u32> {
        let row = (2 * i64::from(j) + 1).pow(2);
        while self.last >= 0 && (2 * self.last + 1).pow(2) + row > self.limit {
            self.last -= 1;
        }
        u32::try_from(self.last).ok()
    }
}

/// The lines of the plate that have text, with their colours.
fn plate_lines(display: Option<&DisplayInfo>) -> [Option<(&str, Color)>; 3] {
    let mode = display.map_or("", |d| d.mode.as_str());
    let rate = display.map_or("", |d| d.line_rate.as_str());
    [
        Some((TITLE_TEXT, TITLE)),
        (!mode.is_empty()).then_some((mode, MODE)),
        (!rate.is_empty()).then_some((rate, LINE_RATE)),
    ]
}

/// Step 9: the plate of `lines`, centred on `centre`.
fn plate_rect(centre: (i32, i32), lines: &[Option<(&str, Color)>]) -> Rect {
    let shown = lines.iter().flatten();
    let chars = shown
        .clone()
        .map(|(text, _)| text.chars().count() as u32)
        .max()
        .unwrap_or(0)
        .min(PLATE_TEXT_CHARS_MAX);
    let count = shown.count() as u32;
    let text_h = count * (PLATE_LINE_PX + PLATE_LINE_GAP_PX) - PLATE_LINE_GAP_PX;
    let width = chars * crate::font::ADVANCE + 2 * (PLATE_PAD_X_PX + PLATE_BORDER_PX);
    let height = text_h + 2 * (PLATE_PAD_Y_PX + PLATE_BORDER_PX);
    Rect::new(
        centre.0 - (width / 2) as i32,
        centre.1 - (height / 2) as i32,
        width,
        height,
    )
}

fn draw_plate(frame: &mut UiFrame, plate: Rect, lines: &[Option<(&str, Color)>]) {
    frame.scene.rect(plate, PLATE_FRAME);
    frame.scene.rect(plate.inset(PLATE_BORDER_PX), Color::BLACK);
    let inside = PLATE_BORDER_PX + PLATE_PAD_X_PX;
    let x = plate.x + inside as i32;
    let mut y = plate.y + (PLATE_BORDER_PX + PLATE_PAD_Y_PX) as i32;
    for (text, color) in lines.iter().flatten() {
        let line = Rect::new(x, y, plate.w - 2 * inside, PLATE_LINE_PX);
        chrome::label(frame, line, Align::Center, *color, text);
        y += (PLATE_LINE_PX + PLATE_LINE_GAP_PX) as i32;
    }
}

/// Step 6: the ticks on the centre lines, outside `plate`.
fn draw_ticks(frame: &mut UiFrame, centre: (i32, i32), plate: Rect) {
    let (cx, cy) = centre;
    let tick = TICK_PX as i32;
    let (right, bottom) = (plate.right() as i32, plate.bottom() as i32);
    for rect in [
        Rect::new(cx - 1, plate.y - tick, LINE_PX, TICK_PX),
        Rect::new(cx - 1, bottom, LINE_PX, TICK_PX),
        Rect::new(plate.x - tick, cy - 1, TICK_PX, LINE_PX),
        Rect::new(right, cy - 1, TICK_PX, LINE_PX),
    ] {
        frame.scene.rect(rect, TICK);
    }
}

fn draw_caption(frame: &mut UiFrame, safe: Rect, centre_x: i32) {
    let width = crate::font::text_width(CAPTION) + 2 * CAPTION_PAD_PX;
    let height = crate::font::GLYPH_HEIGHT + 1;
    let x = centre_x - (width / 2) as i32;
    let y = (safe.bottom() - i64::from(height)) as i32;
    let caption = Rect::new(x, y, width, height);
    frame.scene.rect(caption, Color::BLACK);
    let text = Rect::new(x, y + 1, width, height - 1);
    chrome::label(frame, text, Align::Center, Color::WHITE, CAPTION);
}

#[cfg(test)]
mod tests;
