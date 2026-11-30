//! The columns of the game picture in the frame buffer: whether each
//! source column has the same whole number of mode pixels. A picture that
//! the timing of the mode makes wider keeps its columns even; a picture
//! that the renderer scales by a fraction with the nearest filter does
//! not. Pure.

use neptron_types::{Rect, Rotation};

use super::image::Rgb;

/// The blue of every pixel of the column card: a pixel with another blue
/// is a blend of columns or no picture.
const COLUMN_MARK: u8 = 0xA5;

/// The source columns along the middle row of the game area, read from the
/// light of the column card ([`column_card`]) drawn with the scene of the
/// case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceColumns {
    /// Every source column inside the game area has the same number of
    /// mode pixels, the columns follow in order with none left out, and no
    /// pixel is a blend. The first and the last column may be cut by the
    /// edge of the mode, so they do not count.
    pub even: bool,
    /// The fewest mode pixels of one source column.
    pub narrowest: u32,
    /// The most mode pixels of one source column.
    pub widest: u32,
}

/// A frame of `width` by `height` whose pixels have the colour of the
/// column of the upright picture they land on after the turn `rotation`:
/// red the low byte, green the high byte, blue [`COLUMN_MARK`].
pub fn column_card(width: u16, height: u16, rotation: Rotation) -> Rgb {
    let (w, h) = (u32::from(width), u32::from(height));
    let mut img = Rgb::new(w, h, [0; 3]);
    for y in 0..h {
        for x in 0..w {
            let column = match rotation {
                Rotation::R0 => x,
                Rotation::R180 => w - 1 - x,
                Rotation::R90 => y,
                Rotation::R270 => h - 1 - y,
            };
            img.put(
                x,
                y,
                [
                    (column & 0xFF) as u8,
                    ((column >> 8) & 0xFF) as u8,
                    COLUMN_MARK,
                ],
            );
        }
    }
    img
}

/// The source columns of `fb` along the middle row of the game area
/// `dest`, when `fb` shows the column card. A turned picture has its
/// columns down the game area, so `across` is false then and the middle
/// column is read.
pub fn source_columns(fb: &Rgb, dest: Rect, across: bool) -> SourceColumns {
    let clamp = |v: i64, max: u32| v.clamp(0, i64::from(max)) as u32;
    let (x0, x1) = (
        clamp(i64::from(dest.x), fb.width),
        clamp(i64::from(dest.x) + i64::from(dest.w), fb.width),
    );
    let (y0, y1) = (
        clamp(i64::from(dest.y), fb.height),
        clamp(i64::from(dest.y) + i64::from(dest.h), fb.height),
    );
    let pixels: Vec<[u8; 3]> = if across {
        let y = (y0 + y1) / 2;
        (x0..x1)
            .map(|x| fb.get(x, y.min(fb.height.saturating_sub(1))))
            .collect()
    } else {
        let x = (x0 + x1) / 2;
        (y0..y1)
            .map(|y| fb.get(x.min(fb.width.saturating_sub(1)), y))
            .collect()
    };
    runs(&pixels)
}

/// The runs of one colour along `pixels`, judged as in [`SourceColumns`].
fn runs(pixels: &[[u8; 3]]) -> SourceColumns {
    let mut runs: Vec<(u32, u32)> = Vec::new();
    let mut marked = true;
    for px in pixels {
        if px[2] != COLUMN_MARK {
            marked = false;
            continue;
        }
        let column = u32::from(px[0]) | u32::from(px[1]) << 8;
        match runs.last_mut() {
            Some((last, len)) if *last == column => *len += 1,
            _ => runs.push((column, 1)),
        }
    }
    let inner = runs.get(1..runs.len().saturating_sub(1)).unwrap_or(&[]);
    let narrowest = inner.iter().map(|r| r.1).min().unwrap_or(0);
    let widest = inner.iter().map(|r| r.1).max().unwrap_or(0);
    let in_order = runs.windows(2).all(|w| w[0].0.abs_diff(w[1].0) == 1)
        && runs
            .windows(3)
            .all(|w| (w[0].0 < w[1].0) == (w[1].0 < w[2].0));
    SourceColumns {
        even: marked && in_order && narrowest == widest,
        narrowest,
        widest,
    }
}

#[cfg(test)]
mod tests {
    use neptron_types::{Filter, Modeline, Scanlines, VerticalBlend};

    use super::super::redraw;
    use super::super::wire::SceneFacts;
    use super::*;

    fn mode(width: u16, height: u16) -> Modeline {
        Modeline {
            pclock_hz: 25_000_000,
            hactive: width,
            hsync_start: width + 16,
            hsync_end: width + 64,
            htotal: width + 160,
            vactive: height,
            vsync_start: height + 4,
            vsync_end: height + 8,
            vtotal: height + 20,
            interlace: false,
            doublescan: false,
            hsync_positive: false,
            vsync_positive: false,
        }
    }

    fn drawn(dest_w: u32, filter: Filter) -> SourceColumns {
        let card = column_card(64, 8, Rotation::R0);
        let facts = SceneFacts {
            crop: Rect {
                x: 0,
                y: 0,
                w: 64,
                h: 8,
            },
            dest: Rect {
                x: 4,
                y: 0,
                w: dest_w,
                h: 8,
            },
            rotation: Rotation::R0,
            filter,
            scanlines: Scanlines::NONE,
            vertical_blend: VerticalBlend::None,
        };
        let fb = redraw::draw(&mode(400, 8), &card, &facts).expect("drawn");
        source_columns(&fb, facts.dest, true)
    }

    #[test]
    fn a_whole_scale_keeps_every_column_even() {
        for k in 1..=5 {
            let c = drawn(64 * k, Filter::Nearest);
            assert!(c.even, "{k}: {c:?}");
            assert_eq!((c.narrowest, c.widest), (k, k));
        }
    }

    /// 2.5 % wider with the nearest filter: most columns are two pixels
    /// and some three.
    #[test]
    fn a_scale_by_a_fraction_gives_uneven_columns() {
        let c = drawn(64 * 2 * 1025 / 1000, Filter::Nearest);
        assert!(!c.even, "{c:?}");
        assert_eq!((c.narrowest, c.widest), (2, 3));
    }

    #[test]
    fn a_blend_of_columns_is_not_even() {
        let c = drawn(64 * 2 + 3, Filter::SharpBilinear);
        assert!(!c.even, "{c:?}");
    }

    #[test]
    fn a_turned_card_numbers_the_rows_and_a_reversed_order_counts() {
        let card = column_card(3, 4, Rotation::R90);
        assert_eq!(card.get(0, 2)[0], 2);
        assert_eq!(column_card(3, 4, Rotation::R270).get(0, 0)[0], 3);
        let reversed: Vec<[u8; 3]> = (0..12)
            .rev()
            .map(|c: u32| [(c / 2) as u8, 0, COLUMN_MARK])
            .collect();
        assert!(runs(&reversed).even);
        let gap = [
            [0, 0, COLUMN_MARK],
            [1, 0, COLUMN_MARK],
            [3, 0, COLUMN_MARK],
        ];
        assert!(!runs(&gap).even);
    }
}
