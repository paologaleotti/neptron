use super::*;
use crate::DrawCommand;
use crate::canvas::CpuCanvas;
use crate::metrics::Form;

const UI_WIDTH: u32 = Form::Landscape.size().width();
const UI_HEIGHT: u32 = Form::Landscape.size().height();

fn live_mode() -> DisplayInfo {
    DisplayInfo::new("DPI-1", "320x240p 60.00 Hz").line_rate("15.73 kHz")
}

fn metrics(form: Form) -> Metrics {
    Metrics::of(form, &crate::Theme::default())
}

fn render(frame: &UiFrame, form: Form) -> CpuCanvas {
    let mut canvas = CpuCanvas::with_size(form.size());
    frame.render(&mut canvas);
    canvas
}

fn frame_of(form: Form, display: Option<&DisplayInfo>) -> UiFrame {
    let mut frame = UiFrame::new();
    draw(&mut frame, &metrics(form), display);
    frame
}

fn canvas_of(form: Form) -> CpuCanvas {
    render(&frame_of(form, Some(&live_mode())), form)
}

fn canvas() -> CpuCanvas {
    canvas_of(Form::Landscape)
}

fn at(canvas: &CpuCanvas, x: u32, y: u32) -> Color {
    canvas.pixel(x, y).unwrap_or(Color::BLACK)
}

/// The text runs of a frame, with their place and colour.
fn texts(frame: &UiFrame) -> Vec<(String, i32, i32, Color)> {
    frame
        .scene
        .commands()
        .iter()
        .filter_map(|c| match *c {
            DrawCommand::Text { x, y, color, span } => {
                Some((frame.scene.text(span).to_owned(), x, y, color))
            }
            _ => None,
        })
        .collect()
}

/// Whether the centre of the pixel at offset `i`, `j` from a point between
/// pixels lies at a distance `d` with `outer - thickness < d <= outer`,
/// tested directly on each pixel.
fn in_band(i: i64, j: i64, outer: i64, thickness: i64) -> bool {
    let d2 = (2 * i + 1).pow(2) + (2 * j + 1).pow(2);
    let inner = outer - thickness;
    d2 <= 4 * outer * outer && d2 > 4 * inner * inner
}

fn ring_canvas(centre: (i32, i32), outer: u32, thickness: u32) -> CpuCanvas {
    let mut frame = UiFrame::new();
    draw_ring(&mut frame, centre, outer, thickness);
    render(&frame, Form::Landscape)
}

/// Checks a ring drawn about `centre` pixel by pixel against the band
/// test, and returns its lit pixels.
fn check_ring(centre: (i32, i32), outer: u32, thickness: u32) -> Vec<(u32, u32)> {
    let c = ring_canvas(centre, outer, thickness);
    let mut lit = Vec::new();
    for y in 0..UI_HEIGHT {
        for x in 0..UI_WIDTH {
            let i = if x as i32 >= centre.0 {
                i64::from(x as i32 - centre.0)
            } else {
                i64::from(centre.0 - 1 - x as i32)
            };
            let j = if y as i32 >= centre.1 {
                i64::from(y as i32 - centre.1)
            } else {
                i64::from(centre.1 - 1 - y as i32)
            };
            let expected = in_band(i, j, i64::from(outer), i64::from(thickness));
            let on = at(&c, x, y) == CIRCLE;
            assert_eq!(on, expected, "pixel {x},{y}");
            if on {
                lit.push((x, y));
            }
        }
    }
    lit
}

#[test]
fn the_border_is_on_the_exact_edge() {
    let c = canvas();
    for x in 0..UI_WIDTH {
        assert_eq!(at(&c, x, 0), BORDER, "{x}");
        assert_eq!(at(&c, x, UI_HEIGHT - 1), BORDER, "{x}");
    }
    for y in 0..UI_HEIGHT {
        assert_eq!(at(&c, 0, y), BORDER, "{y}");
        assert_eq!(at(&c, UI_WIDTH - 1, y), BORDER, "{y}");
    }
    assert_ne!(at(&c, 1, 3), BORDER);
}

#[test]
fn the_pattern_is_symmetric_about_the_centre_outside_the_texts() {
    let frame = frame_of(Form::Landscape, Some(&live_mode()));
    let c = render(&frame, Form::Landscape);
    let plate = plate_rect((160, 120), &plate_lines(Some(&live_mode())));
    let caption = Rect::new(120, 215, 80, 13);
    let outside = |x: u32, y: u32| {
        let pixel = Rect::new(x as i32, y as i32, 1, 1);
        plate.intersect(&pixel).is_none() && caption.intersect(&pixel).is_none()
    };
    for y in 0..UI_HEIGHT {
        for x in 0..UI_WIDTH {
            let (mx, my) = (UI_WIDTH - 1 - x, UI_HEIGHT - 1 - y);
            if outside(x, y) && outside(mx, y) {
                assert_eq!(at(&c, x, y), at(&c, mx, y), "{x},{y} across");
            }
            if outside(x, y) && outside(x, my) {
                assert_eq!(at(&c, x, y), at(&c, x, my), "{x},{y} down");
            }
        }
    }
}

#[test]
fn the_grid_lines_are_where_the_doc_says() {
    let c = canvas();
    assert_eq!(at(&c, 15, 60), GRID);
    assert_eq!(at(&c, 17, 60), Color::BLACK);
    assert_eq!(at(&c, 304, 60), GRID);
    assert_eq!(at(&c, 159, 60), GRID);
    assert_eq!(at(&c, 160, 60), GRID);
    assert_eq!(at(&c, 72, 7), GRID);
    assert_eq!(at(&c, 72, 8), GRID);
    assert_eq!(at(&c, 72, 232), GRID);
    assert_eq!(at(&c, 72, 233), Color::BLACK);
    assert_eq!(at(&c, 72, 119), GRID);
    assert_eq!(at(&c, 72, 120), GRID);
}

#[test]
fn the_grid_is_dimmer_than_the_frames_and_still_lit() {
    let sum = |c: Color| u32::from(c.r()) + u32::from(c.g()) + u32::from(c.b());
    assert!(sum(GRID) < sum(SAFE_FRAME) && sum(GRID) < sum(INNER_FRAME));
    assert_eq!(GRID, Color::rgb(0x50, 0x50, 0x50));
}

#[test]
fn the_safe_area_is_the_five_per_cent_frame_on_both_forms() {
    for form in [Form::Landscape, Form::Portrait] {
        let m = metrics(form);
        let (w, h) = (m.canvas.width(), m.canvas.height());
        let five = Rect::new((w / 20) as i32, (h / 20) as i32, w - w / 10, h - h / 10);
        assert_eq!(m.safe, five, "{form:?}");
    }
}

#[test]
fn the_frames_are_at_five_and_ten_per_cent_in_landscape() {
    let c = canvas();
    for (x, y) in [
        (32, 24),
        (287, 24),
        (32, 215),
        (287, 215),
        (32, 120),
        (160, 24),
    ] {
        assert_eq!(at(&c, x, y), INNER_FRAME, "{x},{y}");
    }
    for (x, y) in [(31, 120), (33, 120), (160, 23), (160, 25), (288, 120)] {
        assert_ne!(at(&c, x, y), INNER_FRAME, "{x},{y}");
    }
    for (x, y) in [
        (16, 12),
        (19, 12),
        (16, 15),
        (303, 12),
        (300, 12),
        (16, 227),
        (303, 227),
        (303, 224),
        (155, 12),
        (164, 12),
        (16, 116),
        (16, 123),
        (303, 116),
    ] {
        assert_eq!(at(&c, x, y), SAFE_FRAME, "{x},{y}");
    }
    for (x, y) in [
        (20, 12),
        (23, 12),
        (16, 16),
        (156, 12),
        (163, 12),
        (16, 115),
        (16, 124),
        (15, 12),
        (16, 11),
    ] {
        assert_ne!(at(&c, x, y), SAFE_FRAME, "{x},{y}");
    }
}

#[test]
fn the_frames_are_at_five_and_ten_per_cent_in_portrait() {
    let c = canvas_of(Form::Portrait);
    for (x, y) in [(24, 32), (215, 32), (24, 287), (215, 287), (24, 100)] {
        assert_eq!(at(&c, x, y), INNER_FRAME, "{x},{y}");
    }
    assert_ne!(at(&c, 23, 100), INNER_FRAME);
    assert_ne!(at(&c, 25, 100), INNER_FRAME);
    for (x, y) in [
        (12, 16),
        (227, 16),
        (12, 303),
        (227, 303),
        (15, 16),
        (12, 19),
    ] {
        assert_eq!(at(&c, x, y), SAFE_FRAME, "{x},{y}");
    }
    assert_ne!(at(&c, 16, 16), SAFE_FRAME);
    assert_ne!(at(&c, 11, 100), SAFE_FRAME);
}

#[test]
fn dashes_run_from_both_ends_of_a_side() {
    let lit = |length: u32| {
        let mut on = vec![false; length as usize];
        for (start, len) in dashes(length) {
            for p in start..start + len {
                on[p as usize] = true;
            }
        }
        on
    };
    for length in [216, 288, 296, 13] {
        let on = lit(length);
        for p in 0..length {
            let d = p.min(length - 1 - p);
            assert_eq!(on[p as usize], d % 8 < 4, "length {length}, pixel {p}");
        }
    }
}

#[test]
fn the_large_circle_is_a_band_about_the_canvas_centre() {
    let lit = check_ring((160, 120), 104, CIRCLE_THICKNESS_PX);
    let xs = lit.iter().map(|p| p.0);
    let ys = lit.iter().map(|p| p.1);
    assert_eq!(xs.clone().min(), Some(56));
    assert_eq!(xs.max(), Some(263));
    assert_eq!(ys.clone().min(), Some(16));
    assert_eq!(ys.max(), Some(223));
    assert_eq!(circle_radius(&metrics(Form::Landscape)), 104);
    assert_eq!(circle_radius(&metrics(Form::Portrait)), 104);
}

#[test]
fn a_ring_is_symmetric_in_eight_ways() {
    for (outer, thickness) in [(104, 2), (24, 1), (7, 1), (5, 5)] {
        let centre = (160, 120);
        let lit = check_ring(centre, outer, thickness);
        let set: std::collections::HashSet<_> = lit.iter().copied().collect();
        for &(x, y) in &lit {
            let (dx, dy) = (x as i32 - centre.0, y as i32 - centre.1);
            let mirror = |dx: i32, dy: i32| ((centre.0 + dx) as u32, (centre.1 + dy) as u32);
            for (mx, my) in [
                (-dx - 1, dy),
                (dx, -dy - 1),
                (-dx - 1, -dy - 1),
                (dy, dx),
                (-dy - 1, dx),
                (dy, -dx - 1),
                (-dy - 1, -dx - 1),
            ] {
                assert!(set.contains(&mirror(mx, my)), "{outer}: {x},{y}");
            }
        }
        assert!(!lit.is_empty());
    }
}

#[test]
fn a_thin_ring_has_no_gap() {
    let lit = check_ring((48, 40), SMALL_CIRCLE_RADIUS_PX, SMALL_CIRCLE_THICKNESS_PX);
    let set: std::collections::HashSet<_> = lit.iter().copied().collect();
    for &(x, y) in &lit {
        let neighbours = [
            (x - 1, y - 1),
            (x, y - 1),
            (x + 1, y - 1),
            (x - 1, y),
            (x + 1, y),
            (x - 1, y + 1),
            (x, y + 1),
            (x + 1, y + 1),
        ]
        .iter()
        .filter(|p| set.contains(p))
        .count();
        assert!(neighbours >= 2, "{x},{y} has {neighbours} lit neighbours");
    }
}

#[test]
fn the_small_circles_sit_on_grid_crossings_inside_the_safe_area() {
    assert_eq!(
        small_circle_centres(&metrics(Form::Landscape)),
        [(48, 40), (272, 40), (48, 200), (272, 200)]
    );
    assert_eq!(
        small_circle_centres(&metrics(Form::Portrait)),
        [(40, 48), (200, 48), (40, 272), (200, 272)]
    );
    let c = canvas();
    // The top-left circle: its leftmost, rightmost, top and bottom pixels.
    for (x, y) in [(24, 39), (71, 40), (47, 16), (48, 63)] {
        assert_eq!(at(&c, x, y), CIRCLE, "{x},{y}");
    }
    assert_ne!(at(&c, 23, 39), CIRCLE);
    assert_ne!(at(&c, 47, 15), CIRCLE);
}

#[test]
fn the_plate_shows_the_name_the_mode_and_the_line_rate() {
    let frame = frame_of(Form::Landscape, Some(&live_mode()));
    let texts = texts(&frame);
    let plate: Vec<_> = texts.iter().filter(|t| t.0 != CAPTION).collect();
    assert_eq!(
        plate,
        [
            &("NEPTRON".to_owned(), 139, 100, TITLE),
            &("320x240p 60.00 Hz".to_owned(), 109, 114, MODE),
            &("15.73 kHz".to_owned(), 133, 128, LINE_RATE),
        ]
    );
    let c = render(&frame, Form::Landscape);
    for (x, y) in [(100, 95), (219, 95), (100, 144), (219, 144), (160, 95)] {
        assert_eq!(at(&c, x, y), PLATE_FRAME, "{x},{y}");
    }
    assert_eq!(at(&c, 101, 96), Color::BLACK);
    assert_eq!(at(&c, 218, 143), Color::BLACK);
    assert_ne!(at(&c, 99, 100), PLATE_FRAME);
}

#[test]
fn with_no_mode_known_the_plate_shows_the_name_alone() {
    for display in [None, Some(DisplayInfo::new("VGA-1", ""))] {
        let frame = frame_of(Form::Landscape, display.as_ref());
        let plate: Vec<_> = texts(&frame)
            .into_iter()
            .filter(|t| t.0 != CAPTION)
            .collect();
        assert_eq!(plate, [("NEPTRON".to_owned(), 139, 114, TITLE)]);
        assert_eq!(
            plate_rect((160, 120), &plate_lines(display.as_ref())),
            Rect::new(130, 109, 60, 22)
        );
    }
    let mode_only = DisplayInfo::new("VGA-1", "640x480 59.94 Hz");
    let lines = plate_lines(Some(&mode_only));
    assert_eq!(lines.iter().flatten().count(), 2);
}

#[test]
fn a_long_mode_is_cut_at_the_widest_plate() {
    let long = DisplayInfo::new("VGA-1", "x".repeat(40)).line_rate("15.73 kHz");
    let plate = plate_rect((160, 120), &plate_lines(Some(&long)));
    assert_eq!(plate.w, PLATE_TEXT_CHARS_MAX * crate::font::ADVANCE + 18);
    assert!(Rect::new(0, 0, UI_WIDTH, UI_HEIGHT).contains(&plate));
}

#[test]
fn the_ticks_mark_the_centre_lines_outside_the_plate() {
    let c = canvas();
    for (x, y) in [
        (159, 85),
        (160, 94),
        (159, 145),
        (160, 154),
        (90, 119),
        (99, 120),
        (220, 119),
        (229, 120),
    ] {
        assert_eq!(at(&c, x, y), TICK, "{x},{y}");
    }
    for (x, y) in [(159, 84), (160, 155), (89, 119), (230, 120)] {
        assert_eq!(at(&c, x, y), GRID, "{x},{y}");
    }
}

#[test]
fn the_plate_and_its_ticks_give_way_to_a_box_over_them() {
    let m = metrics(Form::Landscape);
    let display = live_mode();
    let mut frame = UiFrame::new();
    draw_pattern(
        &mut frame,
        &m,
        Some(&display),
        Some(Rect::new(16, 140, 288, 40)),
    );
    assert!(texts(&frame).is_empty());
    let c = render(&frame, Form::Landscape);
    assert_eq!(at(&c, 159, 85), GRID);
    assert_eq!(at(&c, 100, 95), Color::BLACK);

    let mut frame = UiFrame::new();
    draw_pattern(
        &mut frame,
        &m,
        Some(&display),
        Some(Rect::new(16, 156, 288, 56)),
    );
    assert_eq!(texts(&frame).len(), 3);
}

#[test]
fn the_caption_box_is_where_the_doc_says() {
    let frame = frame_of(Form::Landscape, None);
    let boxes: Vec<_> = frame
        .scene
        .commands()
        .iter()
        .filter_map(|c| match *c {
            DrawCommand::Rect { rect, color } if color == Color::BLACK => Some(rect),
            _ => None,
        })
        .collect();
    assert_eq!(boxes.last(), Some(&Rect::new(120, 215, 80, 13)));
    assert!(
        Form::Landscape
            .safe_area()
            .contains(&Rect::new(120, 215, 80, 13))
    );
}

#[test]
fn the_portrait_pattern_covers_the_portrait_canvas() {
    let c = canvas_of(Form::Portrait);
    for (x, y) in [(0, 0), (239, 0), (0, 319), (239, 319)] {
        assert_eq!(at(&c, x, y), BORDER, "{x},{y}");
    }
    assert_eq!(at(&c, 7, 60), GRID);
    assert_eq!(at(&c, 119, 60), GRID);
    assert_eq!(at(&c, 120, 60), GRID);
    assert_eq!(at(&c, 72, 15), GRID);
    assert_eq!(at(&c, 40, 159), GRID);
    // The large circle: leftmost, rightmost, top and bottom pixels.
    for (x, y) in [(16, 159), (223, 160), (119, 56), (120, 263)] {
        assert_eq!(at(&c, x, y), CIRCLE, "{x},{y}");
    }
    // The plate and its ticks, about (120, 160).
    for (x, y) in [
        (60, 135),
        (179, 184),
        (119, 125),
        (120, 194),
        (50, 159),
        (189, 160),
    ] {
        assert_eq!(at(&c, x, y), Color::WHITE, "{x},{y}");
    }
}

#[test]
fn only_accept_and_back_close_the_pattern() {
    assert!(matches!(handle(UiAction::Back), Nav::Back));
    assert!(matches!(handle(UiAction::Accept), Nav::Back));
    for action in [UiAction::Up, UiAction::Left, UiAction::Menu] {
        assert!(matches!(handle(action), Nav::Stay));
    }
}
