use neptron_types::{Filter, Rotation, ScanlineKind, Scanlines, Scene, VerticalBlend};

use super::{BLACK, frame, rect, render, scene, xrgb};

fn grey(v: u32) -> u32 {
    BLACK | v << 16 | v << 8 | v
}

/// A frame one pixel wide with the grey levels `levels`, one per line.
fn column(levels: &[u32]) -> Vec<u8> {
    xrgb(&levels.iter().map(|&v| grey(v)).collect::<Vec<_>>())
}

fn flicker(s: Scene<'_>) -> Scene<'_> {
    Scene {
        vertical_blend: VerticalBlend::Flicker,
        ..s
    }
}

fn channel(px: u32, shift: u32) -> u32 {
    (px >> shift) & 0xFF
}

/// The blend of the spec, applied to the lines `y0..y1` of a picture of
/// `width` columns that the renderer drew with no blend.
fn blended_by_hand(plain: &[u32], width: usize, (y0, y1): (usize, usize)) -> Vec<u32> {
    let mut out = plain.to_vec();
    for y in y0..y1 {
        let up = if y == y0 { y } else { y - 1 };
        let down = if y + 1 == y1 { y } else { y + 1 };
        for x in 0..width {
            let (a, b, c) = (
                plain[up * width + x],
                plain[y * width + x],
                plain[down * width + x],
            );
            let mix =
                |shift| (channel(a, shift) + 2 * channel(b, shift) + channel(c, shift) + 2) / 4;
            out[y * width + x] = BLACK | mix(16) << 16 | mix(8) << 8 | mix(0);
        }
    }
    out
}

/// One white line on black: a quarter above, a half on it, a quarter
/// below, with the rounding of the spec.
#[test]
fn a_thin_line_spreads_over_three_lines() {
    let data = column(&[0, 0, 255, 0, 0]);
    let s = scene(
        Some(frame(&data, 1, 5)),
        rect(0, 0, 1, 5),
        rect(0, 0, 1, 5),
        Filter::Nearest,
    );
    assert_eq!(
        render(&flicker(s), 1, 5),
        [grey(0), grey(64), grey(128), grey(64), grey(0)]
    );
}

/// The edge lines of dest repeat outside it: the top line blends with
/// itself above, the bottom line with itself below.
#[test]
fn the_edge_lines_of_dest_repeat() {
    let data = column(&[200, 0, 0, 100]);
    let s = scene(
        Some(frame(&data, 1, 4)),
        rect(0, 0, 1, 4),
        rect(0, 1, 1, 4),
        Filter::Nearest,
    );
    assert_eq!(
        render(&flicker(s), 1, 6),
        [BLACK, grey(150), grey(50), grey(25), grey(75), BLACK]
    );
}

#[test]
fn a_flat_picture_and_no_blend_do_not_change() {
    let data = column(&[90; 6]);
    let s = scene(
        Some(frame(&data, 1, 6)),
        rect(0, 0, 1, 6),
        rect(0, 0, 2, 6),
        Filter::Nearest,
    );
    assert_eq!(render(&flicker(s), 2, 6), [grey(90); 12]);
    let data = column(&[0, 255, 0]);
    let s = scene(
        Some(frame(&data, 1, 3)),
        rect(0, 0, 1, 3),
        rect(0, 0, 1, 3),
        Filter::Nearest,
    );
    assert_eq!(render(&s, 1, 3), [grey(0), grey(255), grey(0)]);
}

/// The blend works on the lines of dest after the scale: a source line
/// drawn on two lines blends with the lines around the pair.
#[test]
fn the_blend_follows_the_lines_of_dest_after_the_scale() {
    let data = column(&[0, 255, 0]);
    let s = scene(
        Some(frame(&data, 1, 3)),
        rect(0, 0, 1, 3),
        rect(0, 0, 1, 6),
        Filter::Nearest,
    );
    assert_eq!(
        render(&flicker(s), 1, 6),
        [grey(0), grey(64), grey(191), grey(191), grey(64), grey(0)]
    );
}

/// The blend equals the rule of the spec applied to the picture with no
/// blend, for nearest and sharp bilinear, a turn and a crop outside the
/// frame (whose black lines take part).
#[test]
fn the_blend_is_the_rule_of_the_spec_on_the_scaled_picture() {
    let pixels: Vec<u32> = (0..35_u32)
        .map(|i| BLACK | (i * 7) << 16 | (255 - i * 5) << 8 | ((i * 13) % 256))
        .collect();
    let data = xrgb(&pixels);
    let g = frame(&data, 5, 7);
    let cases = [
        (
            rect(0, 0, 5, 7),
            rect(0, 0, 13, 17),
            Filter::Nearest,
            Rotation::R0,
        ),
        (
            rect(0, 0, 5, 7),
            rect(0, 0, 13, 17),
            Filter::SharpBilinear,
            Rotation::R0,
        ),
        (
            rect(0, 0, 5, 7),
            rect(0, 0, 14, 10),
            Filter::SharpBilinear,
            Rotation::R90,
        ),
        (
            rect(-1, -2, 5, 7),
            rect(0, 0, 10, 14),
            Filter::Nearest,
            Rotation::R0,
        ),
        (
            rect(0, 3, 5, 7),
            rect(0, 0, 10, 14),
            Filter::SharpBilinear,
            Rotation::R180,
        ),
    ];
    for (crop, dest, filter, rotation) in cases {
        let s = Scene {
            rotation,
            ..scene(Some(g), crop, dest, filter)
        };
        let (w, h) = (dest.w, dest.h);
        let plain = render(&s, w, h);
        let expected = blended_by_hand(&plain, w as usize, (0, h as usize));
        assert_eq!(
            render(&flicker(s), w, h),
            expected,
            "{crop:?} {dest:?} {filter:?} {rotation:?}"
        );
    }
}

/// A dest that reaches outside the output: the visible lines blend with
/// the lines of dest above and below the output, as with no clip.
#[test]
fn a_clipped_dest_blends_with_its_lines_outside_the_output() {
    let data = column(&[10, 200, 30, 250, 0, 120, 60]);
    let g = frame(&data, 1, 7);
    let whole = flicker(scene(
        Some(g),
        rect(0, 0, 1, 7),
        rect(0, 0, 1, 7),
        Filter::Nearest,
    ));
    let full = render(&whole, 1, 7);
    let clipped = flicker(scene(
        Some(g),
        rect(0, 0, 1, 7),
        rect(0, -2, 1, 7),
        Filter::Nearest,
    ));
    assert_eq!(render(&clipped, 1, 3), full[2..5]);
}

/// The scanlines darken the blended value with the integer rule.
#[test]
fn the_scanlines_darken_the_blended_lines() {
    let data = column(&[0, 255, 0]);
    let s = Scene {
        scanlines: Scanlines {
            kind: ScanlineKind::Black,
            strength_percent: 50,
        },
        ..scene(
            Some(frame(&data, 1, 3)),
            rect(0, 0, 1, 3),
            rect(0, 0, 1, 6),
            Filter::Nearest,
        )
    };
    // Lines 64, 191, 191, 64 before the scanlines; lines 1, 3 and 5 are
    // dark: (191 * 50 + 50) / 100 = 96, (64 * 50 + 50) / 100 = 32.
    assert_eq!(
        render(&flicker(s), 1, 6),
        [grey(0), grey(32), grey(191), grey(96), grey(64), grey(0)]
    );
}

/// The UI canvas is drawn over the blended game and is not blended.
#[test]
fn the_ui_canvas_is_not_blended() {
    let game = column(&[0; 4]);
    let ui = column(&[0, 255, 0, 0]);
    let s = Scene {
        ui: Some(frame(&ui, 1, 4)),
        ui_dest: rect(0, 0, 1, 4),
        ..scene(
            Some(frame(&game, 1, 4)),
            rect(0, 0, 1, 4),
            rect(0, 0, 1, 4),
            Filter::Nearest,
        )
    };
    assert_eq!(
        render(&flicker(s), 1, 4),
        [grey(0), grey(255), grey(0), grey(0)]
    );
}

/// One renderer draws a blended scene, then a larger one and a plain one:
/// the rows of the blend hold nothing from the last call.
#[test]
fn the_same_renderer_blends_many_scenes() {
    let data = column(&[0, 255, 0, 40]);
    let g = frame(&data, 1, 4);
    let small = flicker(scene(
        Some(g),
        rect(0, 0, 1, 4),
        rect(0, 0, 1, 4),
        Filter::Nearest,
    ));
    let large = flicker(scene(
        Some(g),
        rect(0, 0, 1, 4),
        rect(0, 0, 3, 8),
        Filter::Nearest,
    ));
    let mut renderer = super::ReferenceRenderer::new();
    for (s, w, h) in [(small, 1, 4), (large, 3, 8), (small, 1, 4)] {
        let mut data = vec![0_u8; (w * h * 4) as usize];
        let mut out = super::OutputBuffer {
            data: &mut data,
            width: w,
            height: h,
            pitch: w as usize * 4,
        };
        renderer.render(&s, &mut out).unwrap();
        let got: Vec<u32> = data
            .chunks_exact(4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect();
        assert_eq!(got, render(&s, w, h));
    }
}
