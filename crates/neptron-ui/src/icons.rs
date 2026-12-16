//! The icons of the menu rows: masks of 9 by 9 pixels, drawn in the colour
//! of the text of their row (`docs/spec/menu-icons.md`).
//!
//! `cargo xtask icons` generates the table from the source grids in
//! `assets/icons/icons.txt`. Do not edit `icons/pack.rs`: a test in `xtask`
//! fails when it differs from the generator output.

mod pack;

pub use pack::Icon;

use crate::font;
use crate::geom::{Color, Rect};
use crate::scene::UiScene;

/// The side of an icon, in pixels.
pub const ICON_SIZE_PX: u32 = 9;
/// The character cells that an icon takes in a row: the label moves right
/// by this many cells.
pub const ICON_CHARS: u32 = 2;
/// The room of an icon in a row, in pixels: the label moves right by this.
pub const ICON_ADVANCE_PX: u32 = ICON_CHARS * font::ADVANCE;

/// The icon starts one pixel left of the text column, so the gap to the
/// label is 3 pixels and the icon sits 3 pixels in from the focus bar.
const ICON_LEFT_OF_TEXT_PX: i32 = 1;
/// The icon starts one pixel under the top of the glyph box: the 9 rows
/// cover the capitals and one row of descender.
const ICON_BELOW_GLYPH_TOP_PX: i32 = 1;

impl Icon {
    /// Every icon, in the order of the source file.
    pub fn all() -> &'static [Icon] {
        &pack::ALL
    }

    /// The name of the icon in the source file, such as `video_output`.
    pub fn name(self) -> &'static str {
        pack::NAMES.get(self as usize).copied().unwrap_or("")
    }

    /// The rows of the icon, top first. Bit 8 is the left column.
    pub fn rows(self) -> [u16; ICON_SIZE_PX as usize] {
        pack::ROWS
            .get(self as usize)
            .copied()
            .unwrap_or([0; ICON_SIZE_PX as usize])
    }
}

/// Draws `icon` in `color` for a line of text whose glyph box starts at
/// `text_x`, `glyph_top`: the column where the label of a row with no icon
/// starts. The label of the row starts [`ICON_ADVANCE_PX`] further right.
///
/// The mask is drawn as rectangles, one for each block of ink, so the
/// scene keeps its primitives and a fill renderer draws it as it is.
pub fn draw(scene: &mut UiScene, icon: Icon, text_x: i32, glyph_top: i32, color: Color) {
    let x = text_x.saturating_sub(ICON_LEFT_OF_TEXT_PX);
    let y = glyph_top.saturating_add(ICON_BELOW_GLYPH_TOP_PX);
    for (left, top, w, h) in blocks(icon.rows()) {
        let rect = Rect::new(
            x.saturating_add(left as i32),
            y.saturating_add(top as i32),
            w,
            h,
        );
        scene.rect(rect, color);
    }
}

/// The blocks of ink of a mask as (column, row, width, height), with no
/// overlap: each run of a row, grown down while the rows under it have the
/// same run.
fn blocks(rows: [u16; ICON_SIZE_PX as usize]) -> impl Iterator<Item = (u32, u32, u32, u32)> {
    let size = ICON_SIZE_PX as usize;
    let mut left = rows;
    let mut out = [(0, 0, 0, 0); ICON_SIZE_PX as usize * ICON_SIZE_PX as usize];
    let mut count = 0;
    for top in 0..size {
        let mut column = 0;
        while column < size {
            let bit = 1 << (size - 1 - column);
            if left[top] & bit == 0 {
                column += 1;
                continue;
            }
            let start = column;
            let mut run = 0_u16;
            while column < size && left[top] & (1 << (size - 1 - column)) != 0 {
                run |= 1 << (size - 1 - column);
                column += 1;
            }
            let mut height = 1;
            while top + height < size && left[top + height] & run == run {
                height += 1;
            }
            for row in &mut left[top..top + height] {
                *row &= !run;
            }
            // A run starts at a set bit and every block clears its bits, so
            // a mask of 81 bits has at most 81 blocks.
            if let Some(slot) = out.get_mut(count) {
                *slot = (
                    start as u32,
                    top as u32,
                    (column - start) as u32,
                    height as u32,
                );
                count += 1;
            }
        }
    }
    out.into_iter().take(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::CpuCanvas;

    #[test]
    fn every_icon_has_a_name_and_ink_and_the_names_differ() {
        let mut names: Vec<&str> = Icon::all().iter().map(|i| i.name()).collect();
        assert_eq!(names.len(), 65);
        assert!(names.iter().all(|n| !n.is_empty()));
        assert!(Icon::all().iter().all(|i| i.rows().iter().any(|r| *r != 0)));
        assert!(
            Icon::all()
                .iter()
                .all(|i| i.rows().iter().all(|r| *r < 1 << ICON_SIZE_PX))
        );
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), Icon::all().len());
        assert_eq!(Icon::Settings.name(), "settings");
        assert_eq!(Icon::VideoOutput.name(), "video_output");
    }

    #[test]
    fn the_blocks_cover_the_mask_exactly() {
        for &icon in Icon::all() {
            let mut covered = [0_u16; ICON_SIZE_PX as usize];
            for (x, y, w, h) in blocks(icon.rows()) {
                for row in &mut covered[y as usize..(y + h) as usize] {
                    for column in x..x + w {
                        let bit = 1 << (ICON_SIZE_PX - 1 - column);
                        assert_eq!(*row & bit, 0, "{icon:?}: two blocks overlap");
                        *row |= bit;
                    }
                }
            }
            assert_eq!(covered, icon.rows(), "{icon:?}");
        }
    }

    #[test]
    fn an_icon_draws_its_mask_one_pixel_left_of_the_text_and_one_down() {
        let mut scene = UiScene::new();
        let ink = Color::rgb(0xE8, 0xE8, 0xE8);
        draw(&mut scene, Icon::Resume, 22, 40, ink);
        let black = Color::rgb(0, 0, 0);
        let mut canvas = CpuCanvas::new();
        canvas.clear(black);
        scene.render(&mut canvas);
        for (r, bits) in Icon::Resume.rows().iter().enumerate() {
            for c in 0..ICON_SIZE_PX {
                let set = bits & (1 << (ICON_SIZE_PX - 1 - c)) != 0;
                let at = canvas.pixel(21 + c, 41 + r as u32);
                assert_eq!(at == Some(ink), set, "row {r} column {c}");
            }
        }
        assert_eq!(canvas.pixel(20, 41), Some(black));
    }
}
