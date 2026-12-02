//! The tier T3 check of `GlesRenderer`: it renders every scene with the
//! GLES renderer and with the reference renderer, and compares the bytes.
//!
//! It needs EGL with the Mesa surfaceless platform, so it runs in the QEMU
//! guest: `cargo xtask gles-compare`. A pixel drawn with nearest scaling
//! must be equal. A game pixel or a UI pixel drawn with sharp bilinear may
//! differ by 1 per channel. The exit code is the number of failed checks.
//!
//! The checks of the context of a GL core come first (`core.rs`). They
//! print the GPU pictures of the main cases on the console, because the
//! guest cannot write to the shared folder.

// Only the core stand-in calls C through an address, as a GL core does.
#![deny(unsafe_code)]

use std::process::ExitCode;
use std::time::{Duration, Instant};

use neptron_gfx::gles::{GlesError, GlesRenderer};
use neptron_gfx::{Image, OutputBuffer, RectKind, ReferenceRenderer, RenderError};
use neptron_types::{
    Filter, GamePicture, PixelFormat, Rect, Rotation, ScanlineKind, Scanlines, Scene,
    VerticalBlend, ui_dest_fill, ui_dest_uniform,
};

mod core;
#[allow(unsafe_code)]
#[path = "../../tests/common/core_card.rs"]
mod core_card;
// The card of the GL test core, as its source, so the check needs no new
// dependency. Only a part of it is used here.
#[allow(dead_code)]
#[path = "../../../neptron-testcore/src/gl_card.rs"]
mod gl_card;
#[path = "../../tests/common/scenes.rs"]
mod scenes;

use scenes::{Case, Source, rect};

/// Extra bytes at the end of each output row. The renderers must not write
/// them.
const OUTPUT_PADDING_BYTES: usize = 12;
const PADDING: u8 = 0xAA;
/// The largest channel difference of a sharp bilinear pixel.
const SHARP_TOLERANCE: u8 = 1;
/// The side of the pbuffer of the window checks: every scene up to 1080p.
const WINDOW_SIDE: u32 = 1920;

/// The size type that `gl_card` takes, as `neptron-testcore` names it.
mod script {
    /// A picture size.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Size {
        /// Width in pixels.
        pub width: u32,
        /// Height in pixels.
        pub height: u32,
    }
}

fn main() -> ExitCode {
    let mut gles = match GlesRenderer::headless() {
        Ok(r) => r,
        Err(e) => {
            println!("FAIL cannot make the GLES renderer: {e}");
            return ExitCode::FAILURE;
        }
    };
    match gles.gl_strings() {
        Ok((renderer, version)) => println!("GL renderer: {renderer}; version: {version}"),
        Err(e) => println!("GL strings: {e}"),
    }
    println!("EGL extensions: {}", gles.egl_strings().extensions);
    let mut reference = ReferenceRenderer::new();
    let mut failed = 0_u8;
    let mut count = 0;
    for (name, ok) in core::core_checks(&mut gles, &mut reference) {
        count += 1;
        println!("{} core {name}", if ok { "ok  " } else { "FAIL" });
        if !ok {
            failed = failed.saturating_add(1);
        }
    }
    let cases: Vec<Case> = scenes::golden_cases()
        .into_iter()
        .chain(extra_cases())
        .chain(turned_cases())
        .chain(turned_ui_cases())
        .chain(portrait_ui_cases())
        .collect();
    // Each scene also goes through the window path: a pbuffer is a
    // window-system framebuffer, which a driver can treat apart from a
    // framebuffer object (Mesa turns gl_FragCoord upside down for it).
    let side = WINDOW_SIDE.min(gles.max_output_side());
    let mut window = match GlesRenderer::pbuffer(side, side) {
        Ok(window) => Some(window),
        Err(e) => {
            count += 1;
            failed = failed.saturating_add(1);
            println!("FAIL cannot make the pbuffer renderer: {e}");
            None
        }
    };
    for case in &cases {
        let window = window
            .as_mut()
            .filter(|_| case.width <= side && case.height <= side);
        count += 1 + usize::from(window.is_some());
        let Some(expected) = expected(&mut reference, case, "") else {
            failed = failed.saturating_add(1 + u8::from(window.is_some()));
            continue;
        };
        if !compare_to(&mut gles, &expected, case) {
            failed = failed.saturating_add(1);
        }
        if let Some(window) = window
            && !compare_window_to(window, &expected, case)
        {
            failed = failed.saturating_add(1);
        }
    }
    drop(window);
    // The first scene again: the renderer keeps no state from earlier sizes.
    count += 1;
    if !compare(&mut gles, &mut reference, &cases[0]) {
        failed = failed.saturating_add(1);
    }
    count += 1;
    if !every_scanline_strength(&mut gles, &mut reference) {
        failed = failed.saturating_add(1);
    }
    count += 1;
    if !second_renderer(&mut gles, &mut reference, &cases[..2]) {
        failed = failed.saturating_add(1);
    }
    for turn in [None, Some(Rotation::R90)] {
        count += 1;
        if !ui_uploads(&mut reference, turn) {
            failed = failed.saturating_add(1);
        }
    }
    count += 1;
    if !ui_size_change(&mut reference) {
        failed = failed.saturating_add(1);
    }
    count += 1;
    if !game_under_the_ui(&mut reference) {
        failed = failed.saturating_add(1);
    }
    for (name, ok) in error_checks(&mut gles) {
        count += 1;
        println!("{} {name}", if ok { "ok  " } else { "FAIL" });
        if !ok {
            failed = failed.saturating_add(1);
        }
    }
    println!("gles-compare: {count} checks, {failed} failed");
    ExitCode::from(failed)
}

/// A second renderer shares the EGL display of the first. It draws, goes
/// away, and the first one must still draw. True when all of it holds.
fn second_renderer(
    gles: &mut GlesRenderer,
    reference: &mut ReferenceRenderer,
    cases: &[Case],
) -> bool {
    let mut second = match GlesRenderer::headless() {
        Ok(r) => r,
        Err(e) => {
            println!("FAIL a second renderer: {e}");
            return false;
        }
    };
    let ok = cases
        .first()
        .is_some_and(|c| compare(&mut second, reference, c));
    drop(second);
    let still = cases.get(1).is_some_and(|c| compare(gles, reference, c));
    println!(
        "{} the first renderer still draws after a second one is dropped",
        if ok && still { "ok  " } else { "FAIL" }
    );
    ok && still
}

/// A UI canvas over a game on the composite 240p output, drawn in turn as
/// it changes: each step must equal the reference, and send to the GPU
/// only the rows from the first to the last that changed. With `turn`, the
/// canvas is turned by it onto the 240 lines with sharp bilinear, as on a
/// turned screen, and the rows are still canvas rows; a last step draws the
/// same canvas with no turn and must send no row. Prints one line per step.
/// True when every step holds.
fn ui_uploads(reference: &mut ReferenceRenderer, turn: Option<Rotation>) -> bool {
    let name = if turn.is_some() {
        "ui_uploads_turned"
    } else {
        "ui_uploads"
    };
    // The canvas, with the pixels of `rows` changed by `change`.
    let canvas = |rows: std::ops::Range<u16>, change: u32| {
        Source::from_fn(320, 240, PixelFormat::Xrgb8888, move |x, y| {
            let base = u32::from(x) << 16 | u32::from(y) << 8 | 0x40;
            if rows.contains(&y) {
                base ^ change
            } else {
                base
            }
        })
    };
    let case = |ui: Source, turn: Option<Rotation>| {
        let base = Case::game(
            name,
            Source::pattern(256, 224, PixelFormat::Rgb565),
            rect(0, 0, 256, 224),
            rect(8, 8, 704, 224),
            Filter::SharpBilinear,
            (720, 240),
        );
        match turn {
            None => base.with_ui(ui, rect(40, 0, 640, 240)),
            Some(t) => base
                .with_ui(ui, rect(240, 0, 240, 240))
                .with_ui_turned(t, Filter::SharpBilinear),
        }
    };
    // Rows 20 and 200 of `ui` changed: the band 20 to 200 goes.
    let two_rows = |mut ui: Source| {
        for row in [20, 200] {
            let at = row * ui.pitch;
            ui.data[at] ^= 0xFF;
        }
        ui
    };
    // A byte of the row padding changed, which no pixel shows.
    let padding = |mut ui: Source| {
        let at = 30 * ui.pitch - 1;
        ui.data[at] ^= 0xFF;
        ui
    };
    let changed = || canvas(100..110, 0x00FF_00FF);
    let steps = [
        ("a new canvas goes whole", canvas(0..0, 0), 240),
        ("the same canvas sends no row", canvas(0..0, 0), 0),
        ("ten changed rows send ten rows", changed(), 10),
        (
            "two changed rows send the rows between them",
            two_rows(changed()),
            181,
        ),
        (
            "the row padding sends no row",
            padding(two_rows(changed())),
            0,
        ),
        (
            "the first canvas again sends the changed band",
            padding(canvas(0..0, 0)),
            181,
        ),
    ];
    let mut steps: Vec<_> = steps
        .into_iter()
        .map(|(w, ui, r)| (w, ui, r, turn))
        .collect();
    if turn.is_some() {
        steps.push((
            "the same canvas with no turn sends no row",
            padding(canvas(0..0, 0)),
            0,
            None,
        ));
    }
    // A new renderer, so that no canvas of the other checks is held.
    let mut gles = match GlesRenderer::headless() {
        Ok(r) => r,
        Err(e) => {
            println!("FAIL {name}: a new renderer: {e}");
            return false;
        }
    };
    let gles = &mut gles;
    let mut ok = true;
    for (what, ui, rows, turn) in steps {
        let before = gles.ui_rows_uploaded();
        let same = compare(gles, reference, &case(ui, turn));
        let sent = gles.ui_rows_uploaded() - before;
        let step = same && sent == rows;
        println!(
            "{} {name}: {what}: {sent} rows sent, {rows} expected",
            if step { "ok  " } else { "FAIL" }
        );
        ok &= step;
    }
    ok
}

/// A change of the canvas size between two scenes: the landscape and the
/// portrait canvas in turn, each turned so that it fills a 240p mode. Each
/// step must equal the reference, and a canvas of a new size goes whole:
/// the rows of a canvas of the old size are not compared with it. Prints
/// one line per step. True when every step holds.
fn ui_size_change(reference: &mut ReferenceRenderer) -> bool {
    let name = "ui_size_change";
    let canvas = |w, h| Source::pattern(w, h, PixelFormat::Xrgb8888);
    let case = |ui: Source, turn: Rotation| {
        Case::game(
            name,
            Source::pattern(256, 224, PixelFormat::Rgb565),
            rect(0, 0, 256, 224),
            rect(32, 8, 256, 224),
            Filter::Nearest,
            (320, 240),
        )
        .with_ui(ui, rect(0, 0, 320, 240))
        .with_ui_turned(turn, Filter::Nearest)
    };
    let steps = [
        (
            "a landscape canvas goes whole",
            canvas(320, 240),
            Rotation::R0,
            240,
        ),
        (
            "a portrait canvas goes whole",
            canvas(240, 320),
            Rotation::R270,
            320,
        ),
        (
            "the same portrait canvas sends no row",
            canvas(240, 320),
            Rotation::R90,
            0,
        ),
        (
            "the landscape canvas again goes whole",
            canvas(320, 240),
            Rotation::R180,
            240,
        ),
    ];
    let mut gles = match GlesRenderer::headless() {
        Ok(r) => r,
        Err(e) => {
            println!("FAIL {name}: a new renderer: {e}");
            return false;
        }
    };
    let mut ok = true;
    for (what, ui, turn, rows) in steps {
        let before = gles.ui_rows_uploaded();
        let same = compare(&mut gles, reference, &case(ui, turn));
        let sent = gles.ui_rows_uploaded() - before;
        let step = same && sent == rows;
        println!(
            "{} {name}: {what}: {sent} rows sent, {rows} expected",
            if step { "ok  " } else { "FAIL" }
        );
        ok &= step;
    }
    ok
}

/// A UI over the bottom right corner of a game: the game shows above it
/// and left of it, in two parts that differ in size. A scissor that counts
/// rows from the wrong edge shows the wrong part.
fn ui_in_a_corner() -> Case {
    Case::game(
        "ui_in_a_corner",
        Source::pattern(16, 12, PixelFormat::Rgb565),
        rect(0, 0, 16, 12),
        rect(0, 0, 64, 48),
        Filter::Nearest,
        (64, 48),
    )
    .with_ui(
        Source::pattern(8, 6, PixelFormat::Xrgb8888),
        rect(40, 30, 24, 18),
    )
}

/// The UI of `ui_in_a_corner`, turned by `R90`: the 8x6 canvas is 6x8,
/// to 24x18 at 4x and 2.25x. The game shows in the same two parts.
fn ui_turned_in_a_corner() -> Case {
    Case {
        name: "ui_turned_in_a_corner",
        ..ui_in_a_corner()
    }
    .with_ui_turned(Rotation::R90, Filter::Nearest)
}

/// A UI at lines 40 to 199 of a 300-line output, over a game at lines 0 to
/// 239: the game shows in 40 lines above the UI, 40 lines below it, and
/// in the columns at its sides. The output has 60 lines below the game.
fn ui_in_the_middle_rows() -> Case {
    Case::game(
        "ui_in_the_middle_rows",
        Source::pattern(32, 24, PixelFormat::Xrgb1555),
        rect(0, 0, 32, 24),
        rect(0, 0, 320, 240),
        Filter::Nearest,
        (320, 300),
    )
    .with_ui(
        Source::pattern(16, 16, PixelFormat::Xrgb8888),
        rect(40, 40, 160, 160),
    )
}

/// The game under the UI, through a new offscreen renderer and a new
/// pbuffer renderer: each scene equals the reference, and the game goes
/// to the GPU and is drawn in the parts that the UI leaves, and not at all
/// when the UI covers it. Prints one line per scene and path. True when
/// every check holds.
fn game_under_the_ui(reference: &mut ReferenceRenderer) -> bool {
    let covered = Case::game(
        "game_covered_by_the_ui",
        Source::pattern(8, 6, PixelFormat::Rgb565),
        rect(0, 0, 8, 6),
        rect(8, 6, 32, 24),
        Filter::Nearest,
        (48, 36),
    )
    .with_ui(
        Source::pattern(16, 12, PixelFormat::Xrgb8888),
        rect(0, 0, 48, 36),
    );
    let no_ui = Case::game(
        "game_with_no_ui",
        Source::pattern(8, 6, PixelFormat::Rgb565),
        rect(0, 0, 8, 6),
        rect(8, 6, 32, 24),
        Filter::Nearest,
        (48, 36),
    );
    // (case, uploads, parts): the corner leaves the band above the UI and
    // the columns left of it; the middle rows leave four parts.
    let steps = [
        (covered, 0, 0),
        (no_ui, 1, 1),
        (ui_in_a_corner(), 1, 2),
        (ui_in_the_middle_rows(), 1, 4),
        (ui_turned_in_a_corner(), 1, 2),
    ];
    let mut offscreen = match GlesRenderer::headless() {
        Ok(r) => r,
        Err(e) => {
            println!("FAIL game_under_the_ui: a new renderer: {e}");
            return false;
        }
    };
    let mut window = match GlesRenderer::pbuffer(320, 300) {
        Ok(r) => r,
        Err(e) => {
            println!("FAIL game_under_the_ui: a new pbuffer renderer: {e}");
            return false;
        }
    };
    let mut ok = true;
    for (case, uploads, parts) in &steps {
        for path in ["offscreen", "window"] {
            let gles = if path == "window" {
                &mut window
            } else {
                &mut offscreen
            };
            let before = (gles.game_uploads(), gles.game_parts_drawn());
            let same = if path == "window" {
                compare_window(gles, reference, case)
            } else {
                compare(gles, reference, case)
            };
            let sent = gles.game_uploads() - before.0;
            let drawn = gles.game_parts_drawn() - before.1;
            let step = same && sent == *uploads && drawn == *parts;
            println!(
                "{} game_under_the_ui: {} ({path}): {sent} uploads and {drawn} parts, {uploads} and {parts} expected",
                if step { "ok  " } else { "FAIL" },
                case.name
            );
            ok &= step;
        }
    }
    ok
}

/// Every strength from 0 to 100 % on every 8-bit channel value, at 2x with
/// black scanlines. Prints one line. True when every strength is equal.
fn every_scanline_strength(gles: &mut GlesRenderer, reference: &mut ReferenceRenderer) -> bool {
    let mut failed = Vec::new();
    for strength in 0..=100 {
        let case = Case::game(
            "scanlines_every_strength",
            Source::from_fn(256, 1, PixelFormat::Xrgb8888, |x, _| {
                let x = u32::from(x);
                (x << 16) | ((255 - x) << 8) | ((x * 7) & 0xFF)
            }),
            rect(0, 0, 256, 1),
            rect(0, 0, 256, 2),
            Filter::Nearest,
            (256, 2),
        )
        .with_black_lines(strength);
        let scene = case.scene();
        let expected = render(&case, |out| {
            reference.render(&scene, out).map_err(|e| e.to_string())
        });
        let actual = render(&case, |out| {
            gles.render(&scene, out).map_err(|e| e.to_string())
        });
        let ok = match (expected, actual) {
            (Ok(e), Ok(a)) => Diff::of(&case, &e, &a).pixels == 0,
            _ => false,
        };
        if !ok {
            failed.push(strength);
        }
    }
    let ok = failed.is_empty();
    println!(
        "{} scanlines_every_strength: 101 strengths, failed at {failed:?}",
        if ok { "ok  " } else { "FAIL" }
    );
    ok
}

/// Renders `case` with both renderers and prints one line with the time of
/// each renderer. True when the output is inside the tolerance.
fn compare(gles: &mut GlesRenderer, reference: &mut ReferenceRenderer, case: &Case) -> bool {
    expected(reference, case, "").is_some_and(|e| compare_to(gles, &e, case))
}

/// Draws `case` through the window path of a pbuffer renderer, reads it
/// back, and compares it with the reference as [`compare`] does.
fn compare_window(
    window: &mut GlesRenderer,
    reference: &mut ReferenceRenderer,
    case: &Case,
) -> bool {
    expected(reference, case, "window ").is_some_and(|e| compare_window_to(window, &e, case))
}

/// The reference output of a case and the time it took. Each scene is
/// drawn once by the reference and compared with every GLES path.
struct Expected {
    bytes: Vec<u8>,
    time: Duration,
}

/// The reference output of `case`, or `None` after a printed failure line
/// that starts with `prefix`.
fn expected(reference: &mut ReferenceRenderer, case: &Case, prefix: &str) -> Option<Expected> {
    let start = Instant::now();
    match render(case, |out| {
        reference
            .render(&case.scene(), out)
            .map_err(|e| e.to_string())
    }) {
        Ok(bytes) => Some(Expected {
            bytes,
            time: start.elapsed(),
        }),
        Err(e) => {
            println!(
                "FAIL {prefix}{}: the reference refuses the scene: {e}",
                case.name
            );
            None
        }
    }
}

/// Renders `case` with the GLES renderer, compares it with `expected` and
/// prints one line. True when the output is inside the tolerance.
fn compare_to(gles: &mut GlesRenderer, expected: &Expected, case: &Case) -> bool {
    let start = Instant::now();
    let actual = render(case, |out| {
        gles.render(&case.scene(), out).map_err(|e| e.to_string())
    });
    report("", case, expected, actual, start.elapsed())
}

/// Draws `case` through the window path of a pbuffer renderer, reads it
/// back before the swap as a screenshot of the KMS backend does, compares
/// it with `expected` and prints one line. True when the
/// output is inside the tolerance.
fn compare_window_to(window: &mut GlesRenderer, expected: &Expected, case: &Case) -> bool {
    let scene = case.scene();
    let start = Instant::now();
    let actual = render(case, |out| match window.draw_to_window_read(&scene, out) {
        Ok(read) => read.map_err(|e| format!("the read before the swap: {e}")),
        Err(e) => Err(e.to_string()),
    });
    report("window ", case, expected, actual, start.elapsed())
}

/// Prints the line of one comparison, with the time of each renderer and
/// of the comparison. True when the output is inside the tolerance.
fn report(
    prefix: &str,
    case: &Case,
    expected: &Expected,
    actual: Result<Vec<u8>, String>,
    gles_time: Duration,
) -> bool {
    let actual = match actual {
        Ok(bytes) => bytes,
        Err(e) => {
            println!("FAIL {prefix}{}: {e}", case.name);
            return false;
        }
    };
    let start = Instant::now();
    let report = Diff::of(case, &expected.bytes, &actual);
    let times = Times(expected.time, gles_time, start.elapsed());
    let ok = report.within_tolerance();
    println!(
        "{} {prefix}{}: {report}; {times}",
        if ok { "ok  " } else { "FAIL" },
        case.name,
    );
    ok
}

/// The time of the reference renderer, of the GLES renderer and of the
/// comparison for one case, so that the log of a slow run shows where the time goes.
struct Times(Duration, Duration, Duration);

impl std::fmt::Display for Times {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "reference {} ms, GLES {} ms, comparison {} ms",
            self.0.as_millis(),
            self.1.as_millis(),
            self.2.as_millis()
        )
    }
}

fn render(
    case: &Case,
    draw: impl FnOnce(&mut OutputBuffer<'_>) -> Result<(), String>,
) -> Result<Vec<u8>, String> {
    let pitch = case.width as usize * 4 + OUTPUT_PADDING_BYTES;
    let mut data = vec![PADDING; pitch * case.height as usize];
    let mut out = OutputBuffer {
        data: &mut data,
        width: case.width,
        height: case.height,
        pitch,
    };
    draw(&mut out)?;
    Ok(data)
}

/// The differences between two outputs of a case.
#[derive(Default)]
struct Diff {
    /// Pixels that differ.
    pixels: usize,
    /// Largest channel difference of a pixel that must be equal.
    exact_max: u8,
    /// Largest channel difference of a sharp bilinear pixel.
    sharp_max: u8,
    /// Bytes outside the pixels (row padding, X bytes) that are wrong.
    bad_bytes: usize,
    first: Option<(u32, u32, [u8; 4], [u8; 4])>,
}

impl Diff {
    fn of(case: &Case, expected: &[u8], actual: &[u8]) -> Self {
        let pitch = case.width as usize * 4 + OUTPUT_PADDING_BYTES;
        let mut d = Diff::default();
        for y in 0..case.height {
            for x in 0..case.width {
                let at = y as usize * pitch + x as usize * 4;
                let (e, a) = (&expected[at..at + 4], &actual[at..at + 4]);
                if a[3] != 0xFF {
                    d.bad_bytes += 1;
                }
                let diff = (0..3).map(|c| e[c].abs_diff(a[c])).max().unwrap_or(0);
                if diff == 0 {
                    continue;
                }
                d.pixels += 1;
                if d.first.is_none() {
                    let px = |s: &[u8]| [s[0], s[1], s[2], s[3]];
                    d.first = Some((x, y, px(e), px(a)));
                }
                if is_sharp_pixel(case, x, y) {
                    d.sharp_max = d.sharp_max.max(diff);
                } else {
                    d.exact_max = d.exact_max.max(diff);
                }
            }
            let row_end = y as usize * pitch + case.width as usize * 4;
            let padding = &actual[row_end..row_end + OUTPUT_PADDING_BYTES];
            d.bad_bytes += padding.iter().filter(|&&b| b != PADDING).count();
        }
        d
    }

    fn within_tolerance(&self) -> bool {
        self.exact_max == 0 && self.sharp_max <= SHARP_TOLERANCE && self.bad_bytes == 0
    }
}

impl std::fmt::Display for Diff {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.pixels == 0 {
            write!(f, "equal")?;
        } else {
            write!(
                f,
                "{} pixels differ; max channel difference {} (exact pixels), {} (sharp bilinear)",
                self.pixels, self.exact_max, self.sharp_max
            )?;
        }
        if let Some((x, y, e, a)) = self.first {
            write!(
                f,
                "; first at ({x}, {y}): reference BGRX {e:02X?}, GLES {a:02X?}"
            )?;
        }
        if self.bad_bytes > 0 {
            write!(f, "; {} padding or X bytes are wrong", self.bad_bytes)?;
        }
        Ok(())
    }
}

/// True when output pixel `(x, y)` is drawn with sharp bilinear: a UI
/// pixel when the UI filter is sharp bilinear, or a game pixel, not under
/// the UI, when the game filter is.
fn is_sharp_pixel(case: &Case, x: u32, y: u32) -> bool {
    let inside = |r: Rect| {
        let (x, y) = (i64::from(x), i64::from(y));
        let (rx, ry) = (i64::from(r.x), i64::from(r.y));
        x >= rx && y >= ry && x < rx + i64::from(r.w) && y < ry + i64::from(r.h)
    };
    let under_ui = case.ui.is_some() && inside(case.ui_dest);
    if under_ui {
        return case.ui_filter == Filter::SharpBilinear;
    }
    case.filter == Filter::SharpBilinear && case.game.is_some() && inside(case.dest)
}

/// Scenes beyond the goldens: every value of each pixel format, both
/// filters on every format, the crop, and full-size modes.
fn extra_cases() -> Vec<Case> {
    use Filter::{Nearest, SharpBilinear};
    use PixelFormat::{Rgb565, Xrgb1555, Xrgb8888};
    let pattern = Source::pattern;
    let every_value =
        |format| Source::from_fn(256, 256, format, |x, y| u32::from(y) * 256 + u32::from(x));
    let full = rect(0, 0, 256, 256);
    vec![
        Case::game(
            "xrgb8888_every_byte",
            Source::from_fn(256, 256, Xrgb8888, |x, y| {
                let (x, y) = (u32::from(x), u32::from(y));
                ((x + y) & 0xFF) << 24 | x << 16 | y << 8 | (x ^ y)
            }),
            full,
            full,
            Nearest,
            (256, 256),
        ),
        Case::game(
            "rgb565_every_value",
            every_value(Rgb565),
            full,
            full,
            Nearest,
            (256, 256),
        ),
        Case::game(
            "xrgb1555_every_value",
            every_value(Xrgb1555),
            full,
            full,
            Nearest,
            (256, 256),
        ),
        Case::game(
            "rgb565_sharp_bilinear_fractional_scale",
            pattern(10, 7, Rgb565),
            rect(0, 0, 10, 7),
            rect(1, 2, 29, 19),
            SharpBilinear,
            (32, 24),
        ),
        Case::game(
            "xrgb1555_sharp_bilinear_fractional_scale",
            pattern(10, 7, Xrgb1555),
            rect(0, 0, 10, 7),
            rect(1, 2, 29, 19),
            SharpBilinear,
            (32, 24),
        ),
        Case::game(
            "xrgb1555_nearest_downscale",
            pattern(16, 12, Xrgb1555),
            rect(0, 0, 16, 12),
            rect(3, 2, 11, 9),
            Nearest,
            (16, 12),
        ),
        Case::game(
            "sharp_bilinear_taps_clamp_to_the_crop",
            pattern(16, 12, Xrgb8888),
            rect(3, 2, 9, 7),
            rect(1, 1, 22, 17),
            SharpBilinear,
            (24, 20),
        ),
        Case::game(
            "rgb565_240p_on_a_super_width_mode",
            pattern(320, 240, Rgb565),
            rect(0, 0, 320, 240),
            rect(0, 0, 1920, 240),
            SharpBilinear,
            (1920, 240),
        ),
        Case::game(
            "xrgb8888_crop_on_a_super_width_mode",
            pattern(320, 240, Xrgb8888),
            rect(8, 8, 304, 224),
            rect(0, 0, 1920, 240),
            SharpBilinear,
            (1920, 240),
        ),
        Case::game(
            "ui_fills_a_1920x240_mode",
            pattern(320, 240, Rgb565),
            rect(0, 0, 320, 240),
            rect(0, 0, 1920, 240),
            Nearest,
            (1920, 240),
        )
        .with_ui(pattern(320, 240, Xrgb8888), ui_dest_fill(1920, 240)),
        Case::game(
            "xrgb1555_on_a_flat_panel_with_ui",
            pattern(256, 224, Xrgb1555),
            rect(0, 0, 256, 224),
            rect(23, 0, 653, 500),
            SharpBilinear,
            (700, 500),
        )
        .with_ui(
            pattern(320, 240, Rgb565),
            ui_dest_uniform(700, 500, 320, 240),
        ),
        Case::game(
            "rgb565_1080p_sharp_bilinear",
            pattern(320, 240, Rgb565),
            rect(0, 0, 320, 240),
            rect(240, 0, 1440, 1080),
            SharpBilinear,
            (1920, 1080),
        ),
        Case::game(
            "sharp_bilinear_downscale_of_240p",
            pattern(320, 240, Xrgb8888),
            rect(0, 0, 320, 240),
            rect(1, 1, 213, 161),
            SharpBilinear,
            (215, 163),
        ),
        Case::game(
            "nearest_at_the_axis_product_limit",
            pattern(2047, 4, Xrgb8888),
            rect(0, 0, 2047, 4),
            rect(0, 0, 4096, 4),
            Nearest,
            (4096, 4),
        ),
        Case::game(
            "sharp_bilinear_at_the_axis_product_limit",
            pattern(2047, 4, Xrgb8888),
            rect(0, 0, 2047, 4),
            rect(0, 0, 4096, 4),
            SharpBilinear,
            (4096, 4),
        ),
        Case {
            game: None,
            ..Case::game(
                "ui_larger_than_the_mode",
                pattern(1, 1, Xrgb8888),
                rect(0, 0, 0, 0),
                rect(0, 0, 0, 0),
                Nearest,
                (300, 200),
            )
        }
        .with_ui(
            pattern(320, 240, Xrgb1555),
            ui_dest_uniform(300, 200, 320, 240),
        ),
        Case {
            game: None,
            ..Case::game(
                "empty_scene",
                pattern(1, 1, Xrgb8888),
                rect(0, 0, 0, 0),
                rect(0, 0, 0, 0),
                Nearest,
                (8, 8),
            )
        },
        Case::game(
            "game_frame_of_zero_width",
            empty(0, 240, 640, Rgb565),
            rect(0, 0, 320, 240),
            rect(0, 0, 32, 24),
            Nearest,
            (32, 24),
        ),
        Case::game(
            "game_frame_of_zero_height",
            empty(320, 0, 0, Xrgb8888),
            rect(0, 0, 320, 240),
            rect(2, 2, 28, 20),
            SharpBilinear,
            (32, 24),
        ),
        ui_in_a_corner(),
        ui_in_the_middle_rows(),
        Case::game(
            "ui_canvas_of_zero_width",
            pattern(8, 6, Xrgb8888),
            rect(0, 0, 8, 6),
            rect(0, 0, 32, 24),
            Nearest,
            (32, 24),
        )
        .with_ui(empty(0, 240, 640, Xrgb1555), rect(0, 0, 32, 24)),
        Case::game(
            "ui_canvas_of_zero_height",
            pattern(8, 6, Xrgb8888),
            rect(0, 0, 8, 6),
            rect(0, 0, 32, 24),
            Nearest,
            (32, 24),
        )
        .with_ui(empty(320, 0, 0, Rgb565), rect(0, 0, 32, 24)),
        Case::game(
            "nearest_crop_wholly_outside_the_frame",
            pattern(8, 6, Xrgb8888),
            rect(20, 10, 8, 6),
            rect(2, 2, 24, 18),
            Nearest,
            (32, 24),
        ),
        Case::game(
            "sharp_bilinear_crop_wholly_outside_the_frame",
            pattern(8, 6, Rgb565),
            rect(-30, -20, 8, 6),
            rect(2, 2, 25, 17),
            SharpBilinear,
            (32, 24),
        ),
        Case::game(
            "one_pixel_source",
            pattern(1, 1, Rgb565),
            rect(0, 0, 1, 1),
            rect(3, 2, 7, 5),
            SharpBilinear,
            (16, 12),
        ),
        Case::game(
            "nearest_one_pixel_dest",
            pattern(16, 12, Xrgb8888),
            rect(0, 0, 16, 12),
            rect(5, 5, 1, 1),
            Nearest,
            (16, 12),
        ),
        Case::game(
            "sharp_bilinear_one_pixel_dest",
            pattern(16, 12, Xrgb1555),
            rect(0, 0, 15, 11),
            rect(5, 5, 1, 1),
            SharpBilinear,
            (16, 12),
        ),
        Case::game(
            "dest_wholly_right_of_the_mode",
            pattern(8, 6, Xrgb8888),
            rect(0, 0, 8, 6),
            rect(40, 0, 16, 12),
            SharpBilinear,
            (32, 24),
        ),
        Case::game(
            "scanlines_240p_line_doubled_to_480p",
            pattern(320, 240, Rgb565),
            rect(0, 0, 320, 240),
            rect(0, 0, 640, 480),
            Nearest,
            (640, 480),
        )
        .with_black_lines(100),
        Case::game(
            "scanlines_224_lines_in_480p_sharp_bilinear",
            pattern(256, 224, Xrgb1555),
            rect(0, 0, 256, 224),
            rect(0, 16, 640, 448),
            SharpBilinear,
            (640, 480),
        )
        .with_black_lines(50),
        Case::game(
            "scanlines_3x_720_lines",
            pattern(320, 240, Xrgb8888),
            rect(0, 0, 320, 240),
            rect(0, 0, 960, 720),
            Nearest,
            (960, 720),
        )
        .with_black_lines(100),
        Case::game(
            "scanlines_4x_960_lines_sharp_bilinear",
            pattern(320, 240, Rgb565),
            rect(0, 0, 320, 240),
            rect(0, 0, 1280, 960),
            SharpBilinear,
            (1280, 960),
        )
        .with_black_lines(75),
        Case::game(
            "scanlines_rgb565_every_value",
            every_value(Rgb565),
            full,
            rect(0, 0, 256, 512),
            Nearest,
            (256, 512),
        )
        .with_black_lines(37),
        Case::game(
            "scanlines_crop_above_the_mode",
            pattern(16, 12, Xrgb8888),
            rect(2, 1, 12, 9),
            rect(3, -3, 24, 18),
            Nearest,
            (32, 20),
        )
        .with_black_lines(100),
        Case::game(
            "scanlines_fractional_sharp_bilinear",
            pattern(320, 240, Xrgb8888),
            rect(0, 0, 320, 240),
            rect(0, 0, 640, 456),
            SharpBilinear,
            (640, 480),
        )
        .with_black_lines(100),
        Case::game(
            "scanlines_2x_with_the_ui",
            pattern(320, 240, Rgb565),
            rect(0, 0, 320, 240),
            rect(0, 0, 640, 480),
            Nearest,
            (640, 480),
        )
        .with_black_lines(100)
        .with_ui(pattern(320, 240, Xrgb8888), rect(160, 120, 320, 240)),
        Case::game(
            "dest_wholly_above_the_mode",
            pattern(8, 6, Xrgb8888),
            rect(0, 0, 8, 6),
            rect(-20, -20, 16, 12),
            Nearest,
            (32, 24),
        ),
        // The flicker filter on the pictures of an interlaced mode: a
        // 320x480 frame 2x across, as on 640x480i; a 240-line frame pressed
        // into 448 lines with sharp bilinear; a turned picture with a crop
        // outside the frame; 3x scanlines; a dest with lines below the
        // mode; and every 8-bit value next to its neighbours.
        Case::game(
            "flicker_480i_2x_across",
            pattern(320, 480, Xrgb8888),
            rect(0, 0, 320, 480),
            rect(0, 0, 640, 480),
            Nearest,
            (640, 480),
        )
        .with_flicker(),
        Case::game(
            "flicker_sharp_bilinear_240_to_448",
            pattern(256, 240, Rgb565),
            rect(0, 0, 256, 240),
            rect(64, 16, 1280, 448),
            SharpBilinear,
            (1408, 480),
        )
        .with_flicker(),
        Case::game(
            "flicker_r270_crop_outside_the_frame",
            pattern(12, 9, Xrgb1555),
            rect(-3, -2, 15, 11),
            rect(1, 0, 22, 31),
            SharpBilinear,
            (24, 32),
        )
        .turned(Rotation::R270)
        .with_flicker(),
        Case::game(
            "flicker_scanlines_3x",
            pattern(8, 6, Xrgb8888),
            rect(0, 0, 8, 6),
            rect(0, 0, 24, 18),
            Nearest,
            (24, 18),
        )
        .with_black_lines(70)
        .with_flicker(),
        Case::game(
            "flicker_dest_below_the_mode",
            pattern(8, 6, Xrgb8888),
            rect(0, 0, 8, 6),
            rect(2, 10, 16, 12),
            Nearest,
            (20, 16),
        )
        .with_flicker(),
        Case::game(
            "flicker_xrgb8888_every_byte",
            Source::from_fn(256, 256, Xrgb8888, |x, y| {
                let (x, y) = (u32::from(x), u32::from(y));
                (x << 16) | (((y * 37) & 0xFF) << 8) | ((x * y) & 0xFF)
            }),
            full,
            full,
            Nearest,
            (256, 256),
        )
        .with_flicker(),
    ]
}

/// Scenes with the game picture turned: each turn with each pixel format
/// and filter, with scanlines, with a crop, with the UI over it, and a
/// vertical game of 320x240 on its side, upright at 3x on a 1080p panel.
fn turned_cases() -> Vec<Case> {
    use Filter::{Nearest, SharpBilinear};
    use PixelFormat::{Rgb565, Xrgb1555, Xrgb8888};
    let pattern = Source::pattern;
    let mut cases = Vec::new();
    for (rotation, names) in [
        (
            Rotation::R90,
            [
                "r90_nearest_2x",
                "r90_sharp_bilinear",
                "r90_scanlines_2x",
                "r90_crop",
            ],
        ),
        (
            Rotation::R180,
            [
                "r180_nearest_2x",
                "r180_sharp_bilinear",
                "r180_scanlines_2x",
                "r180_crop",
            ],
        ),
        (
            Rotation::R270,
            [
                "r270_nearest_2x",
                "r270_sharp_bilinear",
                "r270_scanlines_2x",
                "r270_crop",
            ],
        ),
    ] {
        let quarter = rotation != Rotation::R180;
        // The turned picture of a 40x30 frame: 30x40 for a quarter turn.
        let (tw, th) = if quarter { (30, 40) } else { (40, 30) };
        cases.push(
            Case::game(
                names[0],
                pattern(40, 30, Xrgb8888),
                rect(0, 0, 40, 30),
                rect(4, 2, 2 * tw, 2 * th),
                Nearest,
                (2 * tw + 8, 2 * th + 4),
            )
            .turned(rotation),
        );
        cases.push(
            Case::game(
                names[1],
                pattern(40, 30, Rgb565),
                rect(0, 0, 40, 30),
                rect(3, 1, 3 * tw - 7, 3 * th + 5),
                SharpBilinear,
                (3 * tw, 3 * th + 7),
            )
            .turned(rotation),
        );
        cases.push(
            Case::game(
                names[2],
                pattern(40, 30, Xrgb1555),
                rect(0, 0, 40, 30),
                rect(0, 0, 2 * tw + 5, 2 * th),
                SharpBilinear,
                (2 * tw + 5, 2 * th),
            )
            .turned(rotation)
            .with_black_lines(60),
        );
        cases.push(
            Case::game(
                names[3],
                pattern(40, 30, Xrgb8888),
                rect(-3, 2, 41, 25),
                rect(-2, 3, 3 * tw, 2 * th),
                SharpBilinear,
                (3 * tw, 2 * th + 4),
            )
            .turned(rotation),
        );
    }
    cases.push(
        Case::game(
            "r90_320x240_upright_on_1080p_with_the_ui",
            pattern(320, 240, Rgb565),
            rect(0, 0, 320, 240),
            rect(600, 60, 720, 960),
            Nearest,
            (1920, 1080),
        )
        .turned(Rotation::R90)
        .with_ui(
            pattern(320, 240, Xrgb8888),
            ui_dest_uniform(1920, 1080, 320, 240),
        ),
    );
    cases.push(
        Case::game(
            "r270_320x240_interlaced_1to1_with_scanlines",
            pattern(320, 240, Xrgb8888),
            rect(0, 0, 320, 240),
            rect(200, 80, 240, 320),
            Nearest,
            (640, 480),
        )
        .turned(Rotation::R270)
        .with_black_lines(100),
    );
    cases.push(
        Case::game(
            "r90_320x240_2x_with_scanlines",
            pattern(320, 240, Xrgb1555),
            rect(0, 0, 320, 240),
            rect(0, 0, 480, 640),
            Nearest,
            (480, 640),
        )
        .turned(Rotation::R90)
        .with_black_lines(50),
    );
    cases
}

/// Scenes with the UI canvas turned: each turn at a whole scale with
/// nearest over an upright game, at a scale of 0.75 with sharp bilinear
/// over a game turned by `R270`, and clipped at the edges of the output
/// with each filter; then the 320x240 canvas on the 240 lines of a turned
/// 15 kHz screen over a game, and at 3x on a turned 1080p panel.
fn turned_ui_cases() -> Vec<Case> {
    use Filter::{Nearest, SharpBilinear};
    use PixelFormat::{Rgb565, Xrgb1555, Xrgb8888};
    let pattern = Source::pattern;
    let mut cases = Vec::new();
    for (rotation, names) in [
        (
            Rotation::R90,
            [
                "ui_r90_nearest_2x_over_a_game",
                "ui_r90_sharp_bilinear_0_75_over_a_turned_game",
                "ui_r90_nearest_clipped",
                "ui_r90_sharp_bilinear_clipped",
            ],
        ),
        (
            Rotation::R180,
            [
                "ui_r180_nearest_2x_over_a_game",
                "ui_r180_sharp_bilinear_0_75_over_a_turned_game",
                "ui_r180_nearest_clipped",
                "ui_r180_sharp_bilinear_clipped",
            ],
        ),
        (
            Rotation::R270,
            [
                "ui_r270_nearest_2x_over_a_game",
                "ui_r270_sharp_bilinear_0_75_over_a_turned_game",
                "ui_r270_nearest_clipped",
                "ui_r270_sharp_bilinear_clipped",
            ],
        ),
    ] {
        let quarter = rotation != Rotation::R180;
        // The turned 40x30 canvas: 30x40 for a quarter turn.
        let (tw, th) = if quarter { (30, 40) } else { (40, 30) };
        cases.push(
            Case::game(
                names[0],
                pattern(40, 30, Xrgb8888),
                rect(0, 0, 40, 30),
                rect(0, 0, 80, 60),
                Nearest,
                (100, 100),
            )
            .with_ui(pattern(40, 30, Xrgb1555), rect(20, 10, 2 * tw, 2 * th))
            .with_ui_turned(rotation, Nearest),
        );
        // The turned 320x240 canvas: 240x320 for a quarter turn, to 0.75.
        let (cw, ch) = if quarter { (180, 240) } else { (240, 180) };
        cases.push(
            Case::game(
                names[1],
                pattern(40, 30, Rgb565),
                rect(0, 0, 40, 30),
                rect(0, 0, 75, 100),
                SharpBilinear,
                (240, 240),
            )
            .turned(Rotation::R270)
            .with_ui(pattern(320, 240, Xrgb8888), rect(30, 0, cw, ch))
            .with_ui_turned(rotation, SharpBilinear),
        );
        // 3x: the left and the bottom edges cut the canvas.
        cases.push(
            Case {
                game: None,
                ..Case::game(
                    names[2],
                    pattern(1, 1, Xrgb8888),
                    rect(0, 0, 0, 0),
                    rect(0, 0, 0, 0),
                    Nearest,
                    (60, 60),
                )
            }
            .with_ui(pattern(16, 12, Rgb565), {
                let (w, h) = if quarter { (36, 48) } else { (48, 36) };
                rect(-5, 60 - 20, w, h)
            })
            .with_ui_turned(rotation, Nearest),
        );
        // 0.8 on each axis: the top and the right edges cut the canvas.
        cases.push(
            Case::game(
                names[3],
                pattern(16, 12, Xrgb1555),
                rect(0, 0, 16, 12),
                rect(0, 0, 60, 45),
                SharpBilinear,
                (60, 60),
            )
            .with_ui(pattern(40, 30, Xrgb8888), {
                let (w, h) = if quarter { (24, 32) } else { (32, 24) };
                rect(60 - 13, -9, w, h)
            })
            .with_ui_turned(rotation, SharpBilinear),
        );
    }
    // A turned 15 kHz screen at 240 lines: the quick menu over a game. The
    // 320 canvas columns go to 240 lines; the 240 canvas lines stay 1:1.
    cases.push(
        Case::game(
            "ui_r90_320x240_on_240_lines_over_a_game",
            pattern(320, 240, Rgb565),
            rect(0, 0, 320, 240),
            rect(0, 0, 720, 240),
            SharpBilinear,
            (720, 240),
        )
        .with_ui(pattern(320, 240, Xrgb8888), rect(240, 0, 240, 240))
        .with_ui_turned(Rotation::R90, SharpBilinear),
    );
    // A panel turned right: the canvas at 3x, 720x960, over a vertical
    // game at its own lines.
    cases.push(
        Case::game(
            "ui_r270_320x240_3x_on_1080p_over_a_vertical_game",
            pattern(320, 240, Xrgb1555),
            rect(0, 0, 320, 240),
            rect(0, 0, 1920, 1080),
            SharpBilinear,
            (1920, 1080),
        )
        .turned(Rotation::R180)
        .with_ui(pattern(320, 240, Xrgb8888), rect(600, 60, 720, 960))
        .with_ui_turned(Rotation::R270, Nearest),
    );
    cases
}

/// The 240x320 portrait canvas at each `ui_rotation`, as the engine places
/// it: upright or upside down on a portrait panel, and turned across the
/// lines of a 240p mode, where it is 320x240 in scan-out and fills the
/// active area 1:1, or of a 224-line game mode, where its lines scale
/// below 1 with sharp bilinear.
fn portrait_ui_cases() -> Vec<Case> {
    use Filter::{Nearest, SharpBilinear};
    use PixelFormat::{Rgb565, Xrgb1555, Xrgb8888};
    let pattern = Source::pattern;
    let game = |name, format| {
        Case::game(
            name,
            pattern(256, 224, format),
            rect(0, 0, 256, 224),
            rect(32, 8, 256, 224),
            Nearest,
            (320, 240),
        )
    };
    vec![
        Case::game(
            "ui_portrait_r0_nearest_2x_on_a_portrait_panel",
            pattern(240, 320, Rgb565),
            rect(0, 0, 240, 320),
            rect(20, 0, 480, 640),
            Nearest,
            (520, 640),
        )
        .with_ui(pattern(240, 320, Xrgb8888), rect(20, 0, 480, 640))
        .with_ui_turned(Rotation::R0, Nearest),
        Case::game(
            "ui_portrait_r180_sharp_bilinear_0_75",
            pattern(40, 30, Xrgb1555),
            rect(0, 0, 40, 30),
            rect(0, 0, 240, 240),
            Nearest,
            (240, 240),
        )
        .with_ui(pattern(240, 320, Rgb565), rect(30, 0, 180, 240))
        .with_ui_turned(Rotation::R180, SharpBilinear),
        game("ui_portrait_r90_fills_240_lines_one_to_one", Rgb565)
            .with_ui(pattern(240, 320, Xrgb8888), rect(0, 0, 320, 240))
            .with_ui_turned(Rotation::R90, Nearest),
        game("ui_portrait_r270_fills_240_lines_one_to_one", Xrgb1555)
            .with_ui(pattern(240, 320, Xrgb1555), rect(0, 0, 320, 240))
            .with_ui_turned(Rotation::R270, Nearest),
        Case::game(
            "ui_portrait_r90_sharp_bilinear_on_224_lines",
            pattern(256, 224, Rgb565),
            rect(0, 0, 256, 224),
            rect(0, 0, 1280, 224),
            Nearest,
            (1280, 224),
        )
        .with_ui(pattern(240, 320, Xrgb8888), rect(0, 0, 1280, 224))
        .with_ui_turned(Rotation::R90, SharpBilinear),
    ]
}

/// An image with no pixel bytes and the given size and pitch.
fn empty(width: u16, height: u16, pitch: usize, format: PixelFormat) -> Source {
    Source {
        data: Vec::new(),
        width,
        height,
        pitch,
        format,
    }
}

/// Scenes that the GLES renderer must refuse, with the error it must give.
fn error_checks(gles: &mut GlesRenderer) -> Vec<(&'static str, bool)> {
    let game = Source::pattern(8, 6, PixelFormat::Rgb565);
    let mut frame = game.frame();
    frame.pitch = 4;
    let short_pitch = Scene {
        game: Some(GamePicture::Memory(frame)),
        crop: rect(0, 0, 8, 6),
        dest: rect(0, 0, 8, 6),
        filter: Filter::Nearest,
        scanlines: Scanlines::NONE,
        vertical_blend: VerticalBlend::None,
        ui: None,
        ui_dest: rect(0, 0, 0, 0),
        rotation: Rotation::R0,
        ui_rotation: Rotation::R0,
        ui_filter: Filter::Nearest,
    };
    let too_large = Scene {
        game: Some(GamePicture::Memory(game.frame())),
        crop: rect(0, 0, 4097, 6),
        dest: rect(0, 0, 2048, 6),
        ..short_pitch
    };
    let mut data = vec![PADDING; 8 * 6 * 4];
    let mut out = OutputBuffer {
        data: &mut data,
        width: 8,
        height: 6,
        pitch: 32,
    };
    let refused = gles.render(&short_pitch, &mut out);
    let pitch_ok = refused
        == Err(GlesError::Scene(RenderError::PitchTooSmall {
            image: Image::Game,
            width: 8,
            pitch: 4,
            min: 16,
        }));
    let scale = gles.render(&too_large, &mut out);
    let scale_ok = scale
        == Err(GlesError::ScaleTooLarge {
            rect: RectKind::Dest,
            source_len: 4097,
            dest_len: 2048,
            limit: neptron_gfx::gles::MAX_AXIS_PRODUCT,
        });
    // Unturned, both axis products are below the limit. Turned, the 2048
    // lines of the crop are the columns of the picture, to 4097. The frame
    // stays inside the texture limit of vc4.
    let tall = Source::pattern(4, 2048, PixelFormat::Rgb565);
    let turned_too_large = Scene {
        game: Some(GamePicture::Memory(tall.frame())),
        crop: rect(0, 0, 4, 2048),
        dest: rect(0, 0, 4097, 6),
        ..short_pitch
    };
    let unturned_ok = gles.render(&turned_too_large, &mut out).is_ok();
    let turned = gles.render(
        &Scene {
            rotation: Rotation::R90,
            ..turned_too_large
        },
        &mut out,
    );
    let turned_scale_ok = unturned_ok
        && turned
            == Err(GlesError::ScaleTooLarge {
                rect: RectKind::Dest,
                source_len: 2048,
                dest_len: 4097,
                limit: neptron_gfx::gles::MAX_AXIS_PRODUCT,
            });
    out.data.fill(PADDING);
    let strong = Scene {
        scanlines: Scanlines {
            kind: ScanlineKind::Black,
            strength_percent: 101,
        },
        ..too_large
    };
    let strength = gles.render(
        &Scene {
            crop: rect(0, 0, 8, 6),
            dest: rect(0, 0, 8, 12),
            ..strong
        },
        &mut out,
    );
    let strength_ok = strength
        == Err(GlesError::Scene(RenderError::ScanlineStrengthTooHigh {
            strength_percent: 101,
            limit: 100,
        }));
    let ui_turned_scale_ok = ui_turned_scale(gles, &mut out);
    let mut untouched = data.iter().all(|&b| b == PADDING);
    let texture_ok = texture_limit(gles, &mut untouched);
    let ui_texture_ok = ui_texture_limit(gles, &mut untouched);
    let output_ok = output_limit(gles, &mut untouched);
    vec![
        (
            "a pitch below one row is refused as the reference refuses it",
            pitch_ok,
        ),
        ("an axis product above the limit is refused", scale_ok),
        (
            "the axis product limit applies to the axes of the turned picture",
            turned_scale_ok,
        ),
        (
            "a scanline strength above 100 % is refused as the reference refuses it",
            strength_ok,
        ),
        (
            "the axis product limit applies to the axes of the turned canvas",
            ui_turned_scale_ok,
        ),
        (
            "a row above GL_MAX_TEXTURE_SIZE pixels is refused",
            texture_ok,
        ),
        (
            "a turned canvas with a row above GL_MAX_TEXTURE_SIZE pixels is refused",
            ui_texture_ok,
        ),
        ("an output above the GL limits is refused", output_ok),
        ("a refused scene leaves the output unchanged", untouched),
    ]
}

/// A game frame one pixel wider than the texture limit allows, shown as
/// one pixel. True when the renderer refuses it with `TextureTooLarge`.
/// Clears `untouched` when the output changes.
fn texture_limit(gles: &mut GlesRenderer, untouched: &mut bool) -> bool {
    let limit = gles.max_texture_side();
    let Ok(width) = u16::try_from(limit + 1) else {
        println!("FAIL GL_MAX_TEXTURE_SIZE {limit} is too large for a frame wider than it");
        return false;
    };
    let game = Source::from_fn(width, 1, PixelFormat::Xrgb8888, |_, _| 0);
    let scene = Scene {
        game: Some(GamePicture::Memory(game.frame())),
        crop: rect(0, 0, 1, 1),
        dest: rect(0, 0, 1, 1),
        filter: Filter::Nearest,
        scanlines: Scanlines::NONE,
        vertical_blend: VerticalBlend::None,
        ui: None,
        ui_dest: rect(0, 0, 0, 0),
        rotation: Rotation::R0,
        ui_rotation: Rotation::R0,
        ui_filter: Filter::Nearest,
    };
    let mut data = vec![PADDING; 8 * 6 * 4];
    let mut out = OutputBuffer {
        data: &mut data,
        width: 8,
        height: 6,
        pitch: 32,
    };
    let result = gles.render(&scene, &mut out);
    *untouched &= data.iter().all(|&b| b == PADDING);
    result
        == Err(GlesError::TextureTooLarge {
            image: Image::Game,
            width: u64::from(width),
            height: 1,
            limit,
        })
}

/// A canvas of 4x2048 into a UI destination 4097 wide. Upright, both
/// axis products are below the limit. Turned by `R90`, the 2048 canvas
/// lines are the columns of the turned canvas, to 4097. True when the
/// upright scene draws and the turned one is refused with `ScaleTooLarge`
/// for the UI destination.
fn ui_turned_scale(gles: &mut GlesRenderer, out: &mut OutputBuffer<'_>) -> bool {
    let canvas = Source::pattern(4, 2048, PixelFormat::Xrgb8888);
    let upright = Scene {
        game: None,
        crop: rect(0, 0, 0, 0),
        dest: rect(0, 0, 0, 0),
        filter: Filter::Nearest,
        scanlines: Scanlines::NONE,
        vertical_blend: VerticalBlend::None,
        ui: Some(canvas.frame()),
        ui_dest: rect(0, 0, 4097, 6),
        rotation: Rotation::R0,
        ui_rotation: Rotation::R0,
        ui_filter: Filter::Nearest,
    };
    let upright_ok = gles.render(&upright, out).is_ok();
    out.data.fill(PADDING);
    let turned = gles.render(
        &Scene {
            ui_rotation: Rotation::R90,
            ..upright
        },
        out,
    );
    let untouched = out.data.iter().all(|&b| b == PADDING);
    upright_ok
        && untouched
        && turned
            == Err(GlesError::ScaleTooLarge {
                rect: RectKind::UiDest,
                source_len: 2048,
                dest_len: 4097,
                limit: neptron_gfx::gles::MAX_AXIS_PRODUCT,
            })
}

/// A canvas one pixel wider than the texture limit, turned by `R90` so
/// that its long side is one column of the output. The texture holds the
/// canvas upright, so the limit applies to the canvas as it is. True when
/// the renderer refuses it with `TextureTooLarge` for the UI. Clears
/// `untouched` when the output changes.
fn ui_texture_limit(gles: &mut GlesRenderer, untouched: &mut bool) -> bool {
    let limit = gles.max_texture_side();
    let Ok(width) = u16::try_from(limit + 1) else {
        println!("FAIL GL_MAX_TEXTURE_SIZE {limit} is too large for a canvas wider than it");
        return false;
    };
    let canvas = Source::from_fn(width, 1, PixelFormat::Xrgb8888, |_, _| 0);
    let scene = Scene {
        game: None,
        crop: rect(0, 0, 0, 0),
        dest: rect(0, 0, 0, 0),
        filter: Filter::Nearest,
        scanlines: Scanlines::NONE,
        vertical_blend: VerticalBlend::None,
        ui: Some(canvas.frame()),
        ui_dest: rect(0, 0, 1, 6),
        rotation: Rotation::R0,
        ui_rotation: Rotation::R90,
        ui_filter: Filter::SharpBilinear,
    };
    let mut data = vec![PADDING; 8 * 6 * 4];
    let mut out = OutputBuffer {
        data: &mut data,
        width: 8,
        height: 6,
        pitch: 32,
    };
    let result = gles.render(&scene, &mut out);
    *untouched &= data.iter().all(|&b| b == PADDING);
    result
        == Err(GlesError::TextureTooLarge {
            image: Image::Ui,
            width: u64::from(width),
            height: 1,
            limit,
        })
}

/// An output one pixel wider than the GL limit. True when the renderer
/// refuses it with `OutputTooLarge`. Clears `untouched` when the output
/// changes.
fn output_limit(gles: &mut GlesRenderer, untouched: &mut bool) -> bool {
    let limit = gles.max_output_side();
    let width = limit + 1;
    let scene = Scene {
        game: None,
        crop: rect(0, 0, 0, 0),
        dest: rect(0, 0, 0, 0),
        filter: Filter::Nearest,
        scanlines: Scanlines::NONE,
        vertical_blend: VerticalBlend::None,
        ui: None,
        ui_dest: rect(0, 0, 0, 0),
        rotation: Rotation::R0,
        ui_rotation: Rotation::R0,
        ui_filter: Filter::Nearest,
    };
    let mut data = vec![PADDING; width as usize * 4];
    let mut out = OutputBuffer {
        data: &mut data,
        width,
        height: 1,
        pitch: width as usize * 4,
    };
    let result = gles.render(&scene, &mut out);
    *untouched &= data.iter().all(|&b| b == PADDING);
    result
        == Err(GlesError::OutputTooLarge {
            width,
            height: 1,
            limit,
        })
}
