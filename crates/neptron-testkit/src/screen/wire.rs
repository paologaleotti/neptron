//! Stage A, the wire: the engine of the app decides the mode and the scene
//! for the source on the display, and the reference renderer draws the
//! frame buffer of the mode, as a fake display of `neptron-testkit` does
//! in the tests of the engine.

use crate::{DisplayOptions, FakeDisplay, Render, SimClock};
use neptron_types::{
    Filter, Frame, GamePicture, Modeline, MonitorKind, Orientation, PixelFormat, Rect, Rotation,
    Scanlines, SourceGeometry, VerticalBlend,
};
use neptron_video::{
    Monitor, Notice, Offer, PolicySettings, Proposal, Rung, ScaleInputs, ScanlineSettings,
    ScreenLines, VideoEngine, VideoError, internal_scale,
};

use super::case::Screen;
use super::image::Rgb;

/// What the engine shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// The mode the display read back.
    pub mode: Modeline,
    /// The winner's rung.
    pub rung: Rung,
    /// The winner: its mode, its placement and its timing.
    pub proposal: Proposal,
    /// The notice of the winner.
    pub notice: Option<Notice>,
    /// The scene of the frame: the part of the frame shown, where, turned
    /// and filtered how, with which scanlines.
    pub scene: SceneFacts,
    /// The frame buffer of the mode, as the reference renderer draws it.
    pub frame_buffer: Rgb,
    /// The internal resolution of the source: the frame is this many times
    /// the native size on each axis. 1 for a source at native.
    pub picture_scale: u8,
}

/// The values of the scene that the measures read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SceneFacts {
    /// The part of the game frame shown, in pixels of the native frame: a
    /// frame at an internal resolution shows `picture_scale` times as many.
    pub crop: Rect,
    /// Where the turned picture goes, in mode pixels.
    pub dest: Rect,
    /// The turn of the picture.
    pub rotation: Rotation,
    /// The filter.
    pub filter: Filter,
    /// The scanlines the renderer draws.
    pub scanlines: Scanlines,
    /// The blend across the lines that the renderer draws.
    pub vertical_blend: VerticalBlend,
}

/// The result of stage A.
#[derive(Debug, Clone, PartialEq)]
pub struct Wire {
    /// What shows, or `None` when the engine has no mode.
    pub shown: Option<Shown>,
    /// The answer of the menus for these settings: offered, or declined
    /// with its reason.
    pub offer: Result<Offer, String>,
    /// Why nothing shows, when nothing does.
    pub no_picture: Option<String>,
}

/// Why stage A failed: an error of the engine or the renderer that a
/// correct case never gives.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WireError {
    /// The frame does not have the size of the source.
    #[error("the frame is {frame_w}x{frame_h}, the source {source_w}x{source_h}")]
    FrameSize {
        /// Frame width.
        frame_w: u32,
        /// Frame height.
        frame_h: u32,
        /// Source width.
        source_w: u16,
        /// Source height.
        source_h: u16,
    },
    /// The engine refused the frame after it set a mode.
    #[error("the engine refused the frame: {0}")]
    Engine(String),
    /// The fake display kept no picture.
    #[error("the display shows no frame after the flip")]
    NoScreen,
}

/// The scales that a GL source of the simulator offers, as the test core.
const GL_SCALES: [u8; 4] = [1, 2, 3, 4];

/// Runs the engine of the app for one core frame of `source` with the
/// picture `frame` on `screen` at `orientation`, and returns the frame
/// buffer of the mode and what the engine decided. `source` is the source
/// as the core sends it: the engine plans with the display source of the
/// orientation, as in the app.
///
/// # Errors
///
/// [`WireError`] for a frame of another size than the source, or a
/// present that fails after the engine set a mode.
pub fn run(
    screen: &Screen,
    source: &SourceGeometry,
    settings: PolicySettings,
    scanlines: ScanlineSettings,
    flicker_filter: bool,
    orientation: Orientation,
    frame: &Rgb,
) -> Result<Wire, WireError> {
    run_at(
        screen,
        source,
        settings,
        (scanlines, flicker_filter),
        orientation,
        frame,
        1,
    )
}

/// [`run`] for a GL source whose player asks for the internal resolution
/// `wanted` (1 for native). The engine places the native picture first;
/// then the rule of the app picks the scale `k` for the monitor, the
/// scanlines and the lines of the placement, and the source draws its
/// next frame at `k` times the size, as a GL core reads its option.
///
/// # Errors
///
/// As [`run`].
pub fn run_at(
    screen: &Screen,
    source: &SourceGeometry,
    settings: PolicySettings,
    (scanlines, flicker_filter): (ScanlineSettings, bool),
    orientation: Orientation,
    frame: &Rgb,
    wanted: u8,
) -> Result<Wire, WireError> {
    if frame.width != u32::from(source.width) || frame.height != u32::from(source.height) {
        return Err(WireError::FrameSize {
            frame_w: frame.width,
            frame_h: frame.height,
            source_w: source.width,
            source_h: source.height,
        });
    }
    let tv_standards = match &screen.profile.kind {
        MonitorKind::Tv { standard } => Some(vec![*standard]),
        MonitorKind::Crt { .. } | MonitorKind::FlatPanel { .. } => None,
    };
    let options = DisplayOptions {
        render: Render::Scene,
        tv_standards,
        ..DisplayOptions::default()
    };
    let display = FakeDisplay::with_options(SimClock::new(), screen.caps, options);
    let monitor = Monitor::Profile(screen.profile.clone());
    let mut engine = VideoEngine::new(display, monitor, settings, true);
    engine.set_scanlines(scanlines);
    engine.set_flicker_filter(flicker_filter);
    engine.set_orientation(orientation);
    let offer = engine.offer(source).map_err(|e| e.to_string());
    let data = frame.to_xrgb8888();
    let game = Frame {
        data: &data,
        width: source.width,
        height: source.height,
        pitch: usize::from(source.width) * 4,
        format: PixelFormat::Xrgb8888,
    };
    engine.begin_frame(*source);
    let current = match engine.present(Some(game), None) {
        Ok(_) => {
            engine
                .wait_flip()
                .map_err(|e| WireError::Engine(e.to_string()))?;
            engine.current().cloned()
        }
        Err(VideoError::NoMode) => None,
        Err(e) => return Err(WireError::Engine(e.to_string())),
    };
    let Some(current) = current else {
        let reason = no_picture_reason(&offer);
        return Ok(Wire {
            shown: None,
            offer,
            no_picture: Some(reason),
        });
    };
    let k = internal_scale(&ScaleInputs {
        monitor: &screen.profile.kind,
        scanlines: scanlines.mode,
        wanted,
        machine_max: None,
        lines: ScreenLines {
            screen: current.game_lines(),
            native: source.height,
        },
        offered: &GL_SCALES,
    })
    .k;
    let scaled = (k > 1).then(|| scaled_xrgb(&data, frame.width, frame.height, k));
    let picture = match &scaled {
        Some(scaled) => {
            let picture = GamePicture::Memory(Frame {
                data: scaled,
                width: source.width * u16::from(k),
                height: source.height * u16::from(k),
                pitch: usize::from(source.width) * usize::from(k) * 4,
                format: PixelFormat::Xrgb8888,
            });
            engine.begin_frame(*source);
            engine
                .present_picture(Some(picture), u16::from(k), None)
                .map_err(|e| WireError::Engine(e.to_string()))?;
            engine
                .wait_flip()
                .map_err(|e| WireError::Engine(e.to_string()))?;
            picture
        }
        None => GamePicture::Memory(game),
    };
    let screen_image = engine.display().screen().ok_or(WireError::NoScreen)?;
    let scene = engine
        .odren()
        .picture_scene(Some(picture), u16::from(k), None)
        .ok_or_else(|| WireError::Engine("no scene after the modeset".into()))?;
    let k32 = u32::from(k);
    let frame_buffer = Rgb::from_rgb(
        screen_image.width(),
        screen_image.height(),
        screen_image.bytes().to_vec(),
    )
    .ok_or(WireError::NoScreen)?;
    Ok(Wire {
        shown: Some(Shown {
            mode: current.read_back,
            rung: current.chosen.rung,
            proposal: current.chosen.proposal,
            notice: current.chosen.notice,
            scene: SceneFacts {
                crop: Rect {
                    x: scene.crop.x / i32::from(k),
                    y: scene.crop.y / i32::from(k),
                    w: scene.crop.w / k32,
                    h: scene.crop.h / k32,
                },
                dest: scene.dest,
                rotation: scene.rotation,
                filter: scene.filter,
                scanlines: scene.scanlines,
                vertical_blend: scene.vertical_blend,
            },
            frame_buffer,
            picture_scale: k,
        }),
        offer,
        no_picture: None,
    })
}

/// The XRGB8888 picture `data` of `width` by `height` pixels at `k` times
/// the size, each pixel a `k` by `k` block: the shape card that a GL core
/// draws at an internal resolution, with the same shapes.
fn scaled_xrgb(data: &[u8], width: u32, height: u32, k: u8) -> Vec<u8> {
    let k = usize::from(k);
    let (w, h) = (width as usize, height as usize);
    let mut out = Vec::with_capacity(w * h * k * k * 4);
    for row in data.chunks_exact(w * 4).take(h) {
        let mut line = Vec::with_capacity(w * k * 4);
        for pixel in row.chunks_exact(4) {
            for _ in 0..k {
                line.extend_from_slice(pixel);
            }
        }
        for _ in 0..k {
            out.extend_from_slice(&line);
        }
    }
    out
}

fn no_picture_reason(offer: &Result<Offer, String>) -> String {
    match offer {
        Ok(Ok(_)) => "the menus offer it, but the engine set no mode".to_owned(),
        Ok(Err(declined)) => format!("declined: {:?}", declined.reason),
        Err(error) => error.clone(),
    }
}
