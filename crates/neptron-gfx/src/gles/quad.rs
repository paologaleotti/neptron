use neptron_types::{Filter, Rect, Rotation, VerticalBlend};

use super::GlesError;
use super::shader::Variant;
use crate::RectKind;
use crate::reference::{Pattern, Turn, TurnedAxis, visible};

/// The largest product of the source side and the destination side on one
/// axis. The shader computes `(2 * i + 1) * source` for destination pixel
/// `i`, which stays below `2^24`, where every integer is exact in a 32-bit
/// float.
pub const MAX_AXIS_PRODUCT: u64 = 1 << 23;

/// The uniforms of one draw of the renderer program, and the part of the
/// output it covers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Quad {
    /// The output pixels that show a source pixel, from the top left: x, y,
    /// width, height. The x axis is the columns of the turned picture, and
    /// the y axis its lines. Every other pixel of the destination samples outside
    /// the frame and stays black.
    pub(super) visible: [f32; 4],
    /// The destination index of the first visible column and line, then
    /// the destination width and height.
    pub(super) dest: [f32; 4],
    /// The crop on the axes of the turned picture: x, y, width, height, in
    /// source pixels, with the start of a backward axis mirrored.
    pub(super) crop: [f32; 4],
    /// The source width and height in pixels, then 0 and 0: the renderer
    /// sets the inverse size of the texture storage, which can be larger
    /// than the frame.
    pub(super) frame: [f32; 4],
    /// `1 / (2 * dest.w)` and `1 / (2 * dest.h)`, for the exact quotients,
    /// then the prescale `p` of each axis.
    pub(super) axis: [f32; 4],
    /// The first and the last pixel of the crop inside the frame, x and y,
    /// then x and y, mirrored on a backward axis. The far tap of a blend
    /// clamps to them, as in the reference.
    pub(super) bounds: [f32; 4],
    /// The frame coordinate of a tap on each axis is `offset + sign * c`:
    /// the offset and the sign of the columns, then of the lines. A
    /// backward axis has the offset `frame_len - 1` and the sign -1.
    pub(super) turn: [f32; 4],
    /// 1 when the columns read the lines of the frame and the lines its
    /// columns (`R90` and `R270`), else 0; then 0, 0 and 0.
    pub(super) swap: [f32; 4],
    /// The program that draws it: the axes that blend.
    pub(super) variant: Variant,
    /// The scanline pattern: the period in destination lines (0 for no
    /// scanlines), the first dark line of a period, the percent that a dark
    /// line keeps, then the inverse of the period.
    pub(super) scan: [f32; 4],
    /// The destination lines whose sample is inside the frame, `[start,
    /// end)`, then 0 and 0. With the vertical blend the quad covers one
    /// more line on each side, inside `dest`, and the shader reads a line
    /// outside this range as black.
    pub(super) lines: [f32; 4],
}

/// The draw that maps `crop` of a frame of `frame` pixels (width, height),
/// turned by `rotation`, to `dest` on an output of `out_width` by
/// `out_height`, with the scanline `pattern` of the destination lines and
/// the vertical `blend`, or `None` when it shows nothing.
pub(super) fn quad(
    frame: (u16, u16),
    (crop, dest): (Rect, Rect),
    rotation: Rotation,
    filter: Filter,
    (pattern, blend): (Option<Pattern>, VerticalBlend),
    kind: RectKind,
    (out_width, out_height): (u32, u32),
) -> Result<Option<Quad>, GlesError> {
    // A frame with a zero side has no pixel to sample, so every sample is
    // outside it and the destination stays black, as in the reference.
    let (frame_width, frame_height) = frame;
    if frame_width == 0 || frame_height == 0 {
        return Ok(None);
    }
    if crop.w == 0 || crop.h == 0 || dest.w == 0 || dest.h == 0 {
        return Ok(None);
    }
    let turn = Turn::of(crop, frame, rotation);
    let (columns, lines) = (turn.columns, turn.lines);
    for (source_len, dest_len) in [(columns.crop_len, dest.w), (lines.crop_len, dest.h)] {
        if u64::from(source_len) * u64::from(dest_len) > MAX_AXIS_PRODUCT {
            return Err(GlesError::ScaleTooLarge {
                rect: kind,
                source_len,
                dest_len,
                limit: MAX_AXIS_PRODUCT,
            });
        }
    }
    let vblend = blend == VerticalBlend::Flicker;
    let x = Axis::of(&columns, dest.x, dest.w, filter, out_width, false);
    let y = Axis::of(&lines, dest.y, dest.h, filter, out_height, vblend);
    let (Some(x), Some(y)) = (x, y) else {
        return Ok(None);
    };
    Ok(Some(Quad {
        visible: [x.first_out, y.first_out, x.len, y.len],
        dest: [x.first_index, y.first_index, dest.w as f32, dest.h as f32],
        crop: [
            x.crop_start,
            y.crop_start,
            columns.crop_len as f32,
            lines.crop_len as f32,
        ],
        frame: [f32::from(frame_width), f32::from(frame_height), 0.0, 0.0],
        axis: [x.recip, y.recip, x.prescale, y.prescale],
        bounds: [x.bounds.0, y.bounds.0, x.bounds.1, y.bounds.1],
        turn: [x.offset, x.sign, y.offset, y.sign],
        swap: [if turn.swap { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0],
        variant: Variant {
            blend_x: x.blends,
            blend_y: y.blends,
            vblend,
        },
        // A period is at most dest.h and the percent at most 100, so the
        // floats are exact.
        scan: pattern.map_or([0.0; 4], |p| {
            [
                p.period as f32,
                p.first_dark as f32,
                p.keep_percent as f32,
                1.0 / p.period as f32,
            ]
        }),
        lines: [y.inside.0, y.inside.1, 0.0, 0.0],
    }))
}

impl Quad {
    /// Turns the rows of the frame upside down before the turn: frame line
    /// `y` reads texel row `height - 1 - y`, as a GPU picture with a
    /// bottom-left origin stores it. The axis of the turn that reads the
    /// frame lines gets the offset `height - 1 - offset` and the opposite
    /// sign. Every value is an integer below 2^16, so the result is exact,
    /// and it costs no extra pass.
    pub(super) fn flip_rows(&mut self) {
        let at = if self.swap[0] == 1.0 { 0 } else { 2 };
        let last_row = self.frame[1] - 1.0;
        self.turn[at] = last_row - self.turn[at];
        self.turn[at + 1] = -self.turn[at + 1];
    }
}

/// The values of one axis of a [`Quad`].
struct Axis {
    first_out: f32,
    len: f32,
    first_index: f32,
    crop_start: f32,
    recip: f32,
    prescale: f32,
    bounds: (f32, f32),
    offset: f32,
    sign: f32,
    blends: bool,
    /// The destination indices `[start, end)` whose sample is inside the
    /// frame.
    inside: (f32, f32),
}

impl Axis {
    /// One axis of the draw, or `None` when no output pixel of it shows a
    /// source pixel. With `spread`, the axis also covers one pixel of
    /// `dest` before and after the pixels that sample inside the frame,
    /// for the vertical blend. The caller checked that both lengths are not
    /// 0.
    fn of(
        turned: &TurnedAxis,
        dest_pos: i32,
        dest_len: u32,
        filter: Filter,
        out_len: u32,
        spread: bool,
    ) -> Option<Self> {
        let map = turned.map(dest_len, filter);
        let (inside_start, inside_end) = map.inside();
        if inside_start >= inside_end {
            return None;
        }
        let (out_start, out_end) = visible(dest_pos, dest_len, out_len);
        let dest_pos = i64::from(dest_pos);
        let margin = i64::from(spread);
        let start = i64::from(out_start).max(dest_pos + i64::from(inside_start) - margin);
        let end = i64::from(out_end).min(dest_pos + i64::from(inside_end) + margin);
        if start >= end {
            return None;
        }
        // A source pixel is inside the frame, so the crop starts less than
        // its length before the frame and inside 2^16 after it: every
        // value below is an integer below 2^24, exact in an f32.
        let (crop_start, crop_len) = (turned.crop_start, turned.crop_len);
        let frame_len = i64::from(turned.frame_len);
        let first = crop_start.max(0);
        let last = (crop_start + i64::from(crop_len)).min(frame_len) - 1;
        Some(Self {
            first_out: start as f32,
            len: (end - start) as f32,
            first_index: (start - dest_pos) as f32,
            crop_start: crop_start as f32,
            recip: (1.0 / (2.0 * f64::from(dest_len))) as f32,
            prescale: (dest_len / crop_len).max(1) as f32,
            bounds: (first as f32, last as f32),
            offset: if turned.reversed {
                (frame_len - 1) as f32
            } else {
                0.0
            },
            sign: if turned.reversed { -1.0 } else { 1.0 },
            // At a whole scale every weight of the axis is 0.
            blends: filter == Filter::SharpBilinear && !dest_len.is_multiple_of(crop_len),
            inside: (inside_start as f32, inside_end as f32),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OUT: (u32, u32) = (320, 240);

    fn rect(x: i32, y: i32, w: u32, h: u32) -> Rect {
        Rect { x, y, w, h }
    }

    /// The size of the test frame.
    const FRAME: (u16, u16) = (10, 8);

    fn game(crop: Rect, dest: Rect) -> Result<Option<Quad>, GlesError> {
        let filter = Filter::SharpBilinear;
        quad(
            FRAME,
            (crop, dest),
            Rotation::R0,
            filter,
            (None, VerticalBlend::None),
            RectKind::Dest,
            OUT,
        )
    }

    #[test]
    fn a_full_destination_maps_every_value() {
        let q = game(rect(1, 2, 8, 6), rect(4, 3, 24, 18)).unwrap().unwrap();
        assert_eq!(q.visible, [4.0, 3.0, 24.0, 18.0]);
        assert_eq!(q.dest, [0.0, 0.0, 24.0, 18.0]);
        assert_eq!(q.crop, [1.0, 2.0, 8.0, 6.0]);
        assert_eq!(q.frame, [10.0, 8.0, 0.0, 0.0]);
        assert_eq!(q.axis, [1.0 / 48.0, 1.0 / 36.0, 3.0, 3.0]);
        assert_eq!(q.bounds, [1.0, 2.0, 8.0, 7.0]);
        assert_eq!(q.variant, Variant::ALL[0], "a whole scale blends nothing");
        assert_eq!(q.scan, [0.0; 4]);
    }

    #[test]
    fn an_unturned_quad_reads_the_frame_as_it_is() {
        let q = game(rect(1, 2, 8, 6), rect(4, 3, 24, 18)).unwrap().unwrap();
        assert_eq!(q.turn, [0.0, 1.0, 0.0, 1.0]);
        assert_eq!(q.swap, [0.0; 4]);
    }

    fn turned(rotation: Rotation, dest: Rect) -> Quad {
        let rects = (rect(1, 2, 8, 6), dest);
        quad(
            FRAME,
            rects,
            rotation,
            Filter::SharpBilinear,
            (None, VerticalBlend::None),
            RectKind::Dest,
            OUT,
        )
        .unwrap()
        .unwrap()
    }

    /// For `R90` the columns are the lines 2 to 7 of the 10x8 frame, and
    /// the lines run from frame column 8 back to column 1: the mirrored
    /// crop starts at 10 - (1 + 8) = 1.
    #[test]
    fn r90_swaps_the_axes_and_runs_the_lines_backward() {
        let q = turned(Rotation::R90, rect(4, 3, 18, 24));
        assert_eq!(q.crop, [2.0, 1.0, 6.0, 8.0]);
        assert_eq!(q.bounds, [2.0, 1.0, 7.0, 8.0]);
        assert_eq!(q.turn, [0.0, 1.0, 9.0, -1.0]);
        assert_eq!(q.swap, [1.0, 0.0, 0.0, 0.0]);
        assert_eq!(q.axis, [1.0 / 36.0, 1.0 / 48.0, 3.0, 3.0]);
        assert_eq!(q.frame, [10.0, 8.0, 0.0, 0.0], "the texture is not turned");
    }

    #[test]
    fn r180_runs_both_axes_backward() {
        let q = turned(Rotation::R180, rect(4, 3, 24, 18));
        assert_eq!(q.crop, [1.0, 0.0, 8.0, 6.0]);
        assert_eq!(q.turn, [9.0, -1.0, 7.0, -1.0]);
        assert_eq!(q.swap, [0.0; 4]);
    }

    #[test]
    fn r270_swaps_the_axes_and_runs_the_columns_backward() {
        let q = turned(Rotation::R270, rect(4, 3, 18, 24));
        assert_eq!(q.crop, [0.0, 1.0, 6.0, 8.0]);
        assert_eq!(q.turn, [7.0, -1.0, 0.0, 1.0]);
        assert_eq!(q.swap, [1.0, 0.0, 0.0, 0.0]);
    }

    /// The part of the crop outside the frame stays black on the side
    /// where the turn puts it: for `R90` the columns left of the frame are
    /// the last lines.
    #[test]
    fn a_turned_quad_covers_only_pixels_inside_the_frame() {
        let rects = (rect(-2, 0, 8, 6), rect(0, 0, 6, 8));
        let q = quad(
            FRAME,
            rects,
            Rotation::R90,
            Filter::Nearest,
            (None, VerticalBlend::None),
            RectKind::Dest,
            OUT,
        )
        .unwrap()
        .unwrap();
        assert_eq!(q.visible, [0.0, 0.0, 6.0, 6.0]);
    }

    #[test]
    fn the_scanline_pattern_goes_to_its_uniform() {
        let pattern = Pattern {
            period: 4,
            first_dark: 2,
            keep_percent: 25,
        };
        let rects = (rect(0, 0, 8, 6), rect(0, 0, 8, 24));
        let q = quad(
            FRAME,
            rects,
            Rotation::R0,
            Filter::Nearest,
            (Some(pattern), VerticalBlend::None),
            RectKind::Dest,
            OUT,
        )
        .unwrap()
        .unwrap();
        assert_eq!(q.scan, [4.0, 2.0, 25.0, 0.25]);
    }

    #[test]
    fn a_clipped_destination_starts_inside() {
        let q = game(rect(0, 0, 8, 6), rect(-5, 230, 40, 30))
            .unwrap()
            .unwrap();
        assert_eq!(q.visible, [0.0, 230.0, 35.0, 10.0]);
        assert_eq!(q.dest, [5.0, 0.0, 40.0, 30.0]);
    }

    #[test]
    fn nothing_to_draw_is_none() {
        assert_eq!(game(rect(0, 0, 0, 6), rect(0, 0, 8, 8)), Ok(None));
        assert_eq!(game(rect(0, 0, 8, 6), rect(0, 0, 8, 0)), Ok(None));
        assert_eq!(game(rect(0, 0, 8, 6), rect(320, 0, 8, 8)), Ok(None));
        assert_eq!(game(rect(0, 0, 8, 6), rect(-8, 0, 8, 8)), Ok(None));
    }

    #[test]
    fn a_frame_with_a_zero_side_draws_nothing() {
        for (width, height) in [(0, 240), (320, 0)] {
            let q = quad(
                (width, height),
                (rect(0, 0, 8, 6), rect(0, 0, 8, 6)),
                Rotation::R0,
                Filter::Nearest,
                (None, VerticalBlend::None),
                RectKind::Dest,
                OUT,
            );
            assert_eq!(q, Ok(None), "{width}x{height}");
        }
    }

    #[test]
    fn a_crop_wholly_outside_the_frame_draws_nothing() {
        for crop in [
            rect(i32::MIN, 0, 8, 6),
            rect(0, i32::MAX, 8, 6),
            rect(10, 0, 8, 6),
        ] {
            assert_eq!(game(crop, rect(0, 0, 8, 6)), Ok(None), "{crop:?}");
        }
    }

    /// Only the output pixels that sample inside the frame are drawn; the
    /// clear leaves the others black, as in the reference.
    #[test]
    fn the_quad_covers_only_pixels_inside_the_frame() {
        let q = game(rect(-2, 0, 8, 6), rect(0, 0, 8, 6)).unwrap().unwrap();
        assert_eq!(q.visible, [2.0, 0.0, 6.0, 6.0]);
        assert_eq!(q.dest[..2], [2.0, 0.0]);
        assert_eq!(q.bounds, [0.0, 0.0, 5.0, 5.0]);
        let q = game(rect(6, 3, 8, 6), rect(0, 0, 8, 6)).unwrap().unwrap();
        assert_eq!(q.visible, [0.0, 0.0, 4.0, 5.0]);
        assert_eq!(q.bounds, [6.0, 3.0, 9.0, 7.0]);
    }

    fn flicker(crop: Rect, dest: Rect, blend: VerticalBlend) -> Quad {
        quad(
            FRAME,
            (crop, dest),
            Rotation::R0,
            Filter::Nearest,
            (None, blend),
            RectKind::Dest,
            OUT,
        )
        .unwrap()
        .unwrap()
    }

    /// Two lines of the crop are above the frame: with the flicker filter
    /// the quad covers the last black line above the picture too, and the
    /// shader reads lines 0 and 1 as black.
    #[test]
    fn the_flicker_filter_covers_one_more_line_inside_dest() {
        let (crop, dest) = (rect(0, -2, 8, 8), rect(0, 0, 8, 8));
        let plain = flicker(crop, dest, VerticalBlend::None);
        assert_eq!(plain.visible, [0.0, 2.0, 8.0, 6.0]);
        assert_eq!(plain.lines, [2.0, 8.0, 0.0, 0.0]);
        assert!(!plain.variant.vblend);
        let blended = flicker(crop, dest, VerticalBlend::Flicker);
        assert_eq!(blended.visible, [0.0, 1.0, 8.0, 7.0]);
        assert_eq!(blended.dest[..2], [0.0, 1.0]);
        assert_eq!(blended.lines, [2.0, 8.0, 0.0, 0.0]);
        assert!(blended.variant.vblend);
        assert_eq!(blended.variant.index(), 4);
    }

    /// The spread stays inside dest and inside the output, and the columns
    /// do not spread.
    #[test]
    fn the_flicker_spread_stays_inside_dest_and_the_output() {
        let whole = flicker(rect(0, 0, 8, 6), rect(4, 3, 8, 6), VerticalBlend::Flicker);
        assert_eq!(whole.visible, [4.0, 3.0, 8.0, 6.0]);
        let clipped = flicker(
            rect(0, 0, 8, 6),
            rect(-2, -3, 16, 12),
            VerticalBlend::Flicker,
        );
        assert_eq!(clipped.visible, [0.0, 0.0, 14.0, 9.0]);
        assert_eq!(clipped.dest[..2], [2.0, 3.0]);
        let left = flicker(rect(-2, 0, 8, 6), rect(0, 0, 8, 6), VerticalBlend::Flicker);
        assert_eq!(left.visible, [2.0, 0.0, 6.0, 6.0]);
    }

    /// A flip of the rows maps frame line `y` to row `height - 1 - y` on
    /// the axis that reads the frame lines, for every turn.
    #[test]
    fn a_flip_of_the_rows_turns_the_axis_of_the_frame_lines() {
        let frame_line = |q: &Quad, c: f32, l: f32| {
            let (tc, tl) = (q.turn[0] + q.turn[1] * c, q.turn[2] + q.turn[3] * l);
            if q.swap[0] == 1.0 { tc } else { tl }
        };
        for rotation in [Rotation::R0, Rotation::R90, Rotation::R180, Rotation::R270] {
            let dest = rect(0, 0, 24, 24);
            let upright = turned(rotation, dest);
            let mut flipped = upright;
            flipped.flip_rows();
            for (c, l) in [(0.0, 0.0), (1.0, 3.0), (5.0, 2.0), (7.0, 7.0)] {
                assert_eq!(
                    frame_line(&flipped, c, l),
                    7.0 - frame_line(&upright, c, l),
                    "{rotation:?} ({c}, {l})"
                );
            }
            let mut back = flipped;
            back.flip_rows();
            assert_eq!(back, upright, "{rotation:?}");
        }
    }

    #[test]
    fn the_axis_product_limit_is_inclusive() {
        assert!(game(rect(0, 0, 2048, 6), rect(0, 0, 4096, 6)).is_ok());
        assert_eq!(
            game(rect(0, 0, 8, 2049), rect(0, 0, 8, 4096)),
            Err(GlesError::ScaleTooLarge {
                rect: RectKind::Dest,
                source_len: 2049,
                dest_len: 4096,
                limit: MAX_AXIS_PRODUCT
            })
        );
    }

    /// The quad of the whole 320x240 UI canvas turned by `rotation` into
    /// `dest`, with sharp bilinear, on a 720x480 output.
    fn canvas_quad(rotation: Rotation, dest: Rect) -> Result<Option<Quad>, GlesError> {
        let whole = rect(0, 0, 320, 240);
        let kind = RectKind::UiDest;
        let filter = Filter::SharpBilinear;
        quad(
            (320, 240),
            (whole, dest),
            rotation,
            filter,
            (None, VerticalBlend::None),
            kind,
            (720, 480),
        )
    }

    #[test]
    fn a_turned_canvas_on_240_lines_blends_only_its_lines() {
        let q = canvas_quad(Rotation::R90, rect(240, 0, 240, 240))
            .unwrap()
            .unwrap();
        assert_eq!(q.visible, [240.0, 0.0, 240.0, 240.0]);
        assert_eq!(q.crop, [0.0, 0.0, 240.0, 320.0]);
        assert_eq!(q.bounds, [0.0, 0.0, 239.0, 319.0]);
        assert_eq!(q.turn, [0.0, 1.0, 319.0, -1.0]);
        assert_eq!(q.swap, [1.0, 0.0, 0.0, 0.0]);
        assert_eq!(q.axis, [1.0 / 480.0, 1.0 / 480.0, 1.0, 1.0]);
        assert_eq!(
            q.variant,
            Variant {
                blend_x: false,
                blend_y: true,
                vblend: false,
            }
        );
        assert_eq!(q.scan, [0.0; 4], "the canvas has no scanlines");
    }

    #[test]
    fn a_turned_canvas_at_a_whole_scale_blends_nothing() {
        for rotation in [Rotation::R90, Rotation::R270] {
            let q = canvas_quad(rotation, rect(0, 0, 480, 640))
                .unwrap()
                .unwrap();
            assert_eq!(q.variant, Variant::ALL[0], "{rotation:?}");
            assert_eq!(q.axis[2..], [2.0, 2.0], "{rotation:?}");
        }
        let q = canvas_quad(Rotation::R180, rect(0, 0, 640, 480))
            .unwrap()
            .unwrap();
        assert_eq!(q.turn, [319.0, -1.0, 239.0, -1.0]);
        assert_eq!(q.variant, Variant::ALL[0]);
    }

    /// The axis product limit holds on the axes of the turned canvas.
    #[test]
    fn the_axis_product_limit_names_the_ui_destination() {
        assert_eq!(
            canvas_quad(Rotation::R90, rect(0, 0, 240, 30_000)),
            Err(GlesError::ScaleTooLarge {
                rect: RectKind::UiDest,
                source_len: 320,
                dest_len: 30_000,
                limit: MAX_AXIS_PRODUCT
            })
        );
        assert!(canvas_quad(Rotation::R0, rect(0, 0, 240, 30_000)).is_ok());
    }

    /// Only sharp bilinear at a scale that is not whole blends an axis.
    #[test]
    fn the_axes_that_blend_pick_the_program() {
        let cases = [
            (Filter::Nearest, rect(0, 0, 5, 6), (false, false)),
            (Filter::SharpBilinear, rect(0, 0, 16, 12), (false, false)),
            (Filter::SharpBilinear, rect(0, 0, 20, 6), (true, false)),
            (Filter::SharpBilinear, rect(0, 0, 8, 9), (false, true)),
            (Filter::SharpBilinear, rect(0, 0, 4, 3), (true, true)),
        ];
        for (filter, dest, (blend_x, blend_y)) in cases {
            let rects = (rect(0, 0, 8, 6), dest);
            let q = quad(
                FRAME,
                rects,
                Rotation::R0,
                filter,
                (None, VerticalBlend::None),
                RectKind::Dest,
                OUT,
            )
            .unwrap()
            .unwrap();
            assert_eq!(
                q.variant,
                Variant {
                    blend_x,
                    blend_y,
                    vblend: false
                },
                "{filter:?} {dest:?}"
            );
        }
    }
}
