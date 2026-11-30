//! The CPU reference renderer. Its output is the definition of the correct
//! pixels for every other renderer.

mod axis;
mod error;
mod overlay;
mod pixel;
mod scanline;
mod turn;

pub(crate) use axis::AxisMap;
pub use error::{Image, MAX_RECT_SIDE_PX, RectKind, RenderError};
pub(crate) use error::{check_frame, check_output, check_rect, check_scanlines};
pub(crate) use pixel::Rgb;
#[cfg(test)]
pub(crate) use pixel::{from_rgb565, from_xrgb1555};
pub(crate) use scanline::Pattern;
pub(crate) use turn::{Turn, TurnedAxis};

use neptron_types::{Frame, GamePicture, Scene, VerticalBlend};

use axis::Tap;
use scanline::FULL_PERCENT;

/// The buffer that [`ReferenceRenderer::render`] writes, owned by the
/// caller.
#[derive(Debug)]
pub struct OutputBuffer<'a> {
    /// The pixel bytes, XRGB8888 little-endian.
    pub data: &'a mut [u8],
    /// Width, in pixels.
    pub width: u32,
    /// Height, in lines.
    pub height: u32,
    /// Distance from the start of one row to the start of the next, in
    /// bytes. At least `width * 4`.
    pub pitch: usize,
}

/// The CPU renderer that defines the correct pixels of a [`Scene`].
///
/// # Output
///
/// The output is XRGB8888 as DRM defines it: one little-endian `u32` per
/// pixel, `0xXXRRGGBB`. The renderer writes every pixel of the `width` by
/// `height` area, with the X byte set to `0xFF`. It does not write the bytes
/// between the end of a row and the next pitch. A pixel that shows nothing
/// is black.
///
/// # Source pixels
///
/// A source pixel is one native-endian integer, as libretro defines it.
/// The renderer expands each channel to 8 bits as a GPU does for a
/// normalised channel: a 5-bit value `v` becomes `round(v * 255 / 31)` and
/// a 6-bit value becomes `round(v * 255 / 63)`. This is not bit
/// replication, which differs by 1 for some values. The X bits of `Xrgb8888` and `Xrgb1555` are
/// ignored. Filtering uses the expanded 8-bit values.
///
/// # Scale and crop
///
/// The crop rectangle, in game frame pixels, scales to the destination
/// rectangle, in output pixels. Each axis scales on its own, by
/// `dest.w / crop.w` and `dest.h / crop.h`. A crop or destination
/// rectangle with a zero side shows no game picture. A part of the
/// destination outside the output is clipped; the scale does not change.
///
/// Pixel `i` of the destination, counted from `dest.x`, has its centre at
/// `i + 1/2`. That centre maps to the source coordinate
/// `u = crop.x + (i + 1/2) * crop.w / dest.w`. The renderer computes `u` as
/// an exact fraction. The same holds for lines, with `y`, `h` and `v`.
///
/// - When the source pixel `(floor(u), floor(v))` is outside the game
///   frame, the destination pixel is black. A crop can extend past the
///   frame, and that part shows black.
/// - Nearest: the destination pixel is the source pixel
///   `(floor(u), floor(v))`. A centre exactly on a source pixel edge takes
///   the pixel on the right, or the pixel below.
/// - Sharp bilinear: see below.
///
/// # Turn
///
/// `scene.rotation` turns the cropped picture before the scale, with the
/// pixel rule of [`Scene::rotation`](neptron_types::Scene::rotation). The
/// rules of this section and the next ones then apply to the turned
/// picture `T` in place of the crop: for `R90` and `R270` the columns of
/// `dest` sample the lines of the crop, and `crop.w` and `crop.h` change
/// places. A turn is a permutation of pixels, so it adds no rounding.
///
/// # Sharp bilinear
///
/// This is the filter of the libretro `sharp-bilinear` shader, with a
/// prescale per axis. For one axis, with `n = crop.w` and `m = dest.w`:
///
/// - `p = max(1, floor(m / n))`, the integer prescale.
/// - `f = u - floor(u)`, and `d = f - 1/2`, the distance from the centre of
///   the source pixel.
/// - `w = max(0, |d| * p - (p - 1) / 2)`. `w` is between 0 and 1/2.
/// - The near pixel is `floor(u)`. The far pixel is `floor(u) - 1` when
///   `d < 0` and `floor(u) + 1` otherwise, clamped to the part of the crop
///   that is inside the frame. The axis value is
///   `near * (1 - w) + far * w`.
///
/// The two axes combine as a bilinear blend of four source pixels, with the
/// weights `(1 - wx) * (1 - wy)`, `wx * (1 - wy)`, `(1 - wx) * wy` and
/// `wx * wy`. Each channel is the exact rational value of that sum, rounded
/// to the nearest integer, with a half rounded up.
///
/// At an integer scale `w` is always 0, so sharp bilinear equals nearest.
/// Below a scale of 1, `p` is 1 and the filter is a plain bilinear blend at
/// the pixel centre.
///
/// # Scanlines
///
/// `scene.scanlines` darkens lines of the game picture, with the rule that
/// the doc comment of [`Scanlines`](neptron_types::Scanlines) states. In
/// short: only at a whole vertical scale `k = dest.h / T.h` of at least
/// 2, where `T.h` is `crop.w` for `R90` and `R270`, so the dark lines stay
/// horizontal on the screen; destination line `j` (counted from `dest.y`) is dark when
/// `j mod k >= k - d`, with `d` from
/// [`ScanlineKind::dark_lines`](neptron_types::ScanlineKind::dark_lines);
/// a channel of a dark line is the exact value times
/// `(100 - strength) / 100`, rounded half up, so nearest gives
/// `(c * (100 - strength) + 50) / 100` and sharp bilinear scales the exact
/// blend before its one rounding. Borders, pixels outside the frame and the
/// UI canvas do not change.
///
/// # Vertical blend
///
/// `scene.vertical_blend` blends the lines of the game picture in `dest`,
/// with the rule that the doc comment of
/// [`VerticalBlend`](neptron_types::VerticalBlend) states. With `Flicker`,
/// the renderer first computes each line of `dest` that a visible line
/// needs, with the rules above and no scanlines, each channel rounded once;
/// then line `j` becomes `(in(j - 1) + 2 * in(j) + in(j + 1) + 2) / 4` per
/// channel, the edge lines of `dest` repeated; then a dark scanline keeps
/// `(c * (100 - strength) + 50) / 100` of the blended channel `c`. A line
/// of `dest` above or below the output takes part in the blend. The UI
/// canvas is not blended.
///
/// # UI canvas
///
/// The UI canvas is drawn after the game, over it, and is opaque: every
/// output pixel it covers shows the canvas pixel, whatever the game shows
/// there. The X bits of the canvas are ignored, as for the game. The whole
/// canvas is turned by `scene.ui_rotation`, with the pixel rule of the
/// game picture and the crop equal to the whole canvas, and the turned
/// canvas `T` scales to `ui_dest`, in output pixels, with
/// `scene.ui_filter` and the sample rules of the game. With nearest, pixel
/// `i` of `ui_dest` shows column `floor((i + 1/2) * T.w / ui_dest.w)` of
/// `T`, and the same holds for lines. Sharp bilinear is the rule of the
/// game, with the whole canvas as the crop. Each axis scales on its own.
/// The canvas has no scanlines. A part of `ui_dest` outside the output is
/// clipped; the scale does not change. A `ui_dest` with a zero side shows
/// no UI. The renderer chooses neither `ui_dest`, nor the turn, nor the
/// filter.
///
/// # Integers
///
/// The pixel path uses integer maths only, so the output is the same on
/// every host. With rectangle sides up to [`MAX_RECT_SIDE_PX`], no value
/// overflows a `u64`: a blend sum times 200 stays below `2^52`.
///
/// # Allocation
///
/// It keeps two tables of sample positions, one entry per output column and
/// one per output line (two more lines with a vertical blend), and with a
/// vertical blend three scaled lines of the visible width. The first call
/// to [`render`](Self::render) grows them, and so does a call with a
/// larger output. Other calls allocate nothing.
#[derive(Debug, Default)]
pub struct ReferenceRenderer {
    columns: Vec<Tap>,
    lines: Vec<Tap>,
    /// Three scaled lines of the visible width, one after the other, for
    /// the vertical blend.
    blend_rows: Vec<Rgb>,
}

impl ReferenceRenderer {
    /// A renderer with empty tables.
    pub fn new() -> Self {
        Self::default()
    }

    /// Draws `scene` into `out`, with the rules of [`ReferenceRenderer`].
    ///
    /// # Errors
    ///
    /// [`RenderError`] when a frame or the output buffer is smaller than
    /// its size and pitch need, when a side of a rectangle that the
    /// scene uses is above [`MAX_RECT_SIDE_PX`] (the crop and the
    /// destination with a game frame, the UI destination with a canvas),
    /// when the scanline strength of a scene with a game frame is above
    /// 100 %, or when the game picture is a [`GamePicture::Gpu`] image,
    /// which has no pixels in memory ([`RenderError::NoPixels`]). The renderer checks everything before it writes, so `out` is
    /// unchanged after an error.
    pub fn render(
        &mut self,
        scene: &Scene<'_>,
        out: &mut OutputBuffer<'_>,
    ) -> Result<(), RenderError> {
        check_output(out)?;
        let game = match &scene.game {
            Some(GamePicture::Memory(frame)) => Some(frame),
            Some(GamePicture::Gpu(_)) => return Err(RenderError::NoPixels),
            None => None,
        };
        if let Some(game) = game {
            check_frame(game, Image::Game)?;
            check_rect(&scene.crop, RectKind::Crop)?;
            check_rect(&scene.dest, RectKind::Dest)?;
            check_scanlines(&scene.scanlines)?;
        }
        if let Some(ui) = &scene.ui {
            check_frame(ui, Image::Ui)?;
            check_rect(&scene.ui_dest, RectKind::UiDest)?;
        }
        fill_black(out);
        if let Some(game) = game {
            self.draw_game(game, scene, out);
        }
        if let Some(ui) = &scene.ui {
            self.draw_ui(ui, scene, out);
        }
        Ok(())
    }

    fn draw_game(&mut self, game: &Frame<'_>, scene: &Scene<'_>, out: &mut OutputBuffer<'_>) {
        let (crop, dest) = (scene.crop, scene.dest);
        if crop.w == 0 || crop.h == 0 || dest.w == 0 || dest.h == 0 {
            return;
        }
        let turn = Turn::of(crop, (game.width, game.height), scene.rotation);
        let x_map = turn.columns.map(dest.w, scene.filter);
        let y_map = turn.lines.map(dest.h, scene.filter);
        let (x0, x1) = visible(dest.x, dest.w, out.width);
        let (y0, y1) = visible(dest.y, dest.h, out.height);
        // The visible lines of dest, counted from dest.y.
        let first = (i64::from(y0) - i64::from(dest.y)) as u32;
        let end = (i64::from(y1) - i64::from(dest.y)) as u32;
        let lines = match scene.vertical_blend {
            VerticalBlend::None => (first, end),
            // A visible line blends the line above and the line below,
            // which can be outside the output.
            VerticalBlend::Flicker if first < end => {
                (first.saturating_sub(1), end.saturating_add(1).min(dest.h))
            }
            VerticalBlend::Flicker => (first, end),
        };
        fill_taps(&mut self.columns, &x_map, x0, x1, dest.x);
        self.lines.clear();
        self.lines.extend((lines.0..lines.1).map(|j| y_map.tap(j)));
        to_frame(&mut self.columns, &turn.columns);
        to_frame(&mut self.lines, &turn.lines);

        let source = Source {
            frame: game,
            swap: turn.swap,
            den: (x_map.denominator(), y_map.denominator()),
        };
        let pattern = Pattern::of(scene.scanlines, turn.lines.crop_len, dest.h);
        let target = Target {
            dest_y: dest.y,
            columns: (x0, x1),
            pattern,
        };
        match scene.vertical_blend {
            VerticalBlend::None => {
                for (j, line) in (first..end).zip(&self.lines) {
                    let keep = pattern.map_or(FULL_PERCENT, |p| p.keep(j));
                    let Some(row) = target.row(out, j) else {
                        continue;
                    };
                    for (px, column) in row.chunks_exact_mut(4).zip(&self.columns) {
                        let rgb = source.sample((*column, *line), keep);
                        px.copy_from_slice(&rgb.to_xrgb8888_le());
                    }
                }
            }
            VerticalBlend::Flicker => {
                let visible_lines = (first, end);
                self.draw_blended(&source, &target, lines, visible_lines, dest.h, out);
            }
        }
    }

    /// Draws the visible lines `visible` of `dest` with the flicker blend,
    /// from the scaled lines `lines` (the visible lines and their
    /// neighbours inside `dest`), whose taps are in `self.lines`.
    fn draw_blended(
        &mut self,
        source: &Source<'_, '_>,
        target: &Target,
        (start, end): (u32, u32),
        (first, last_end): (u32, u32),
        dest_h: u32,
        out: &mut OutputBuffer<'_>,
    ) {
        let width = self.columns.len();
        let Self {
            columns,
            lines,
            blend_rows,
        } = self;
        blend_rows.clear();
        blend_rows.resize(3 * width, Rgb::BLACK);
        let slot = |r: u32| ((r - start) % 3) as usize * width;
        let rows: &mut [Rgb] = blend_rows;
        let mut emit = |rows: &[Rgb], j: u32, below: u32| {
            if j < first || j >= last_end {
                return;
            }
            let above = if j == 0 { j } else { j - 1 };
            let keep = target.pattern.map_or(FULL_PERCENT, |p| p.keep(j));
            let Some(row) = target.row(out, j) else {
                return;
            };
            let (a, b, c) = (slot(above), slot(j), slot(below));
            for (i, px) in row.chunks_exact_mut(4).enumerate() {
                let rgb = flicker(rows[a + i], rows[b + i], rows[c + i]);
                px.copy_from_slice(&darken(rgb, keep).to_xrgb8888_le());
            }
        };
        for (r, line) in (start..end).zip(lines.iter()) {
            let s = slot(r);
            for (px, column) in rows[s..s + width].iter_mut().zip(columns.iter()) {
                *px = source.sample((*column, *line), FULL_PERCENT);
            }
            if r > start {
                emit(rows, r - 1, r);
            }
        }
        // The last line of dest repeats below itself.
        if end == dest_h && end > start {
            emit(rows, end - 1, end - 1);
        }
    }
}

/// The game frame of a draw, and how its taps read it.
struct Source<'f, 'a> {
    frame: &'f Frame<'a>,
    /// The column tap reads the lines of the frame and the line tap its
    /// columns.
    swap: bool,
    /// The denominators of the column and the line taps.
    den: (u64, u64),
}

impl Source<'_, '_> {
    fn sample(&self, taps: (Tap, Tap), keep_percent: u32) -> Rgb {
        sample(self.frame, taps, self.swap, self.den, keep_percent)
    }
}

/// Where the lines of `dest` go in the output.
struct Target {
    dest_y: i32,
    /// The visible output columns `[start, end)`.
    columns: (u32, u32),
    pattern: Option<Pattern>,
}

impl Target {
    /// The visible bytes of line `j` of `dest`. The caller gives a visible
    /// line, so `None` never happens.
    fn row<'b>(&self, out: &'b mut OutputBuffer<'_>, j: u32) -> Option<&'b mut [u8]> {
        let y = u32::try_from(i64::from(self.dest_y) + i64::from(j)).ok()?;
        output_row(out, y, self.columns.0, self.columns.1)
    }
}

/// The flicker blend of a line `b` with the line above `a` and the line
/// below `c`, per channel: `(a + 2b + c + 2) / 4`.
fn flicker(a: Rgb, b: Rgb, c: Rgb) -> Rgb {
    // At most 4 * 255 + 2 before the division, so the quotient fits a u8.
    let blend =
        |x: u8, y: u8, z: u8| ((u16::from(x) + 2 * u16::from(y) + u16::from(z) + 2) / 4) as u8;
    Rgb {
        r: blend(a.r, b.r, c.r),
        g: blend(a.g, b.g, c.g),
        b: blend(a.b, b.b, c.b),
    }
}

/// `c` with each channel times `keep_percent / 100`, rounded half up.
fn darken(c: Rgb, keep_percent: u32) -> Rgb {
    if keep_percent == FULL_PERCENT {
        return c;
    }
    // keep is at most 100, so the quotient is at most 255.
    let scale = |v: u8| ((u32::from(v) * keep_percent + 50) / 100) as u8;
    Rgb {
        r: scale(c.r),
        g: scale(c.g),
        b: scale(c.b),
    }
}

/// The output pixels `[start, end)` of an axis that a rectangle at `pos`
/// with length `len` covers.
pub(crate) fn visible(pos: i32, len: u32, out_len: u32) -> (u32, u32) {
    let start = i64::from(pos).clamp(0, i64::from(out_len));
    let end = (i64::from(pos) + i64::from(len)).clamp(start, i64::from(out_len));
    (start as u32, end as u32)
}

fn fill_taps(taps: &mut Vec<Tap>, map: &AxisMap, start: u32, end: u32, dest_pos: i32) {
    taps.clear();
    taps.extend((start..end).map(|o| map.tap((i64::from(o) - i64::from(dest_pos)) as u32)));
}

fn to_frame(taps: &mut [Tap], axis: &TurnedAxis) {
    if axis.reversed {
        for tap in taps {
            *tap = axis.tap_in_frame(*tap);
        }
    }
}

/// The bytes of output pixels `[x0, x1)` on line `y`. The output check
/// proves that they exist, so `None` never happens.
fn output_row<'b>(out: &'b mut OutputBuffer<'_>, y: u32, x0: u32, x1: u32) -> Option<&'b mut [u8]> {
    let start = (y as usize).checked_mul(out.pitch)?;
    out.data
        .get_mut(start + x0 as usize * 4..start + x1 as usize * 4)
}

fn fill_black(out: &mut OutputBuffer<'_>) {
    let black = Rgb::BLACK.to_xrgb8888_le();
    for y in 0..out.height {
        if let Some(row) = output_row(out, y, 0, out.width) {
            for px in row.chunks_exact_mut(4) {
                px.copy_from_slice(&black);
            }
        }
    }
}

/// The colour at `column` and `line`, with each channel scaled by
/// `keep_percent / 100` before its one rounding. The taps hold frame
/// coordinates. With `swap`, the column tap reads the lines of the frame
/// and the line tap its columns.
fn sample(
    frame: &Frame<'_>,
    (column, line): (Tap, Tap),
    swap: bool,
    (den_x, den_y): (u64, u64),
    keep_percent: u32,
) -> Rgb {
    let read = |c: u32, l: u32| {
        if swap {
            pixel::read(frame, l, c)
        } else {
            pixel::read(frame, c, l)
        }
    };
    let (
        Tap::Inside {
            near: x_near,
            far: x_far,
            weight: wx,
        },
        Tap::Inside {
            near: y_near,
            far: y_far,
            weight: wy,
        },
    ) = (column, line)
    else {
        return Rgb::BLACK;
    };
    let keep = u64::from(keep_percent);
    if wx == 0 && wy == 0 {
        let c = read(x_near, y_near);
        if keep_percent == FULL_PERCENT {
            return c;
        }
        // keep is at most 100, so the quotient is at most 255.
        let scale = |v: u8| ((u64::from(v) * keep + 50) / 100) as u8;
        return Rgb {
            r: scale(c.r),
            g: scale(c.g),
            b: scale(c.b),
        };
    }
    let taps = [
        (read(x_near, y_near), (den_x - wx) * (den_y - wy)),
        (read(x_far, y_near), wx * (den_y - wy)),
        (read(x_near, y_far), (den_x - wx) * wy),
        (read(x_far, y_far), wx * wy),
    ];
    let total = den_x * den_y * u64::from(FULL_PERCENT);
    let channel = |get: fn(&Rgb) -> u8| {
        let sum: u64 = taps.iter().map(|(c, w)| u64::from(get(c)) * w).sum();
        // The weights sum to `total / 100` and keep is at most 100, so the
        // rounded quotient is at most 255.
        ((2 * sum * keep + total) / (2 * total)) as u8
    };
    Rgb {
        r: channel(|c| c.r),
        g: channel(|c| c.g),
        b: channel(|c| c.b),
    }
}

#[cfg(test)]
mod tests;
