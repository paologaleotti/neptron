//! Integration tests of neptron-backend: the traits work as trait objects,
//! and the errors carry their context.

#![forbid(unsafe_code)]

use neptron_backend::{
    AudioSink, Clock, ContextRequest, CoreRenderError, Display, DisplayError, GlApi, GlVersion,
    GpuFrameTime, InputSource, ReadError,
};
use neptron_safety::ValidatedMode;
use neptron_types::{
    Control, Filter, FlipEvent, FrameOrigin, GpuCaps, InputEvent, Modeline, Rect, Rotation,
    Scanlines, Scene, VerticalBlend,
};

const CAPS: GpuCaps = GpuCaps {
    pclock_min_hz: 25_000_000,
    pclock_max_hz: 400_000_000,
    interlace: false,
    flip_per_field: false,
    pclock_grid: None,
    max_width: 3840,
    max_height: 2160,
};

/// A display with no mode, to show that the trait works as `dyn Display`.
struct Unset;

impl Display for Unset {
    fn caps(&self) -> &GpuCaps {
        &CAPS
    }
    fn set_mode(&mut self, mode: &ValidatedMode) -> Result<Modeline, DisplayError> {
        Ok(*mode.mode())
    }
    fn present(&mut self, _scene: &Scene) -> Result<(), DisplayError> {
        Err(DisplayError::NoMode)
    }
    fn wait_flip(&mut self) -> Result<FlipEvent, DisplayError> {
        Err(DisplayError::NoMode)
    }
    fn blank(&mut self) -> Result<(), DisplayError> {
        Ok(())
    }
}

/// A display that queues every flip and counts them.
struct Counting {
    presents: u32,
}

impl Display for Counting {
    fn caps(&self) -> &GpuCaps {
        &CAPS
    }
    fn set_mode(&mut self, mode: &ValidatedMode) -> Result<Modeline, DisplayError> {
        Ok(*mode.mode())
    }
    fn present(&mut self, _scene: &Scene) -> Result<(), DisplayError> {
        self.presents += 1;
        Ok(())
    }
    fn wait_flip(&mut self) -> Result<FlipEvent, DisplayError> {
        Err(DisplayError::NoMode)
    }
    fn blank(&mut self) -> Result<(), DisplayError> {
        Ok(())
    }
}

fn empty_scene() -> Scene<'static> {
    let none = Rect {
        x: 0,
        y: 0,
        w: 0,
        h: 0,
    };
    Scene {
        game: None,
        crop: none,
        dest: none,
        rotation: Rotation::R0,
        filter: Filter::Nearest,
        scanlines: Scanlines::NONE,
        vertical_blend: VerticalBlend::None,
        ui: None,
        ui_dest: none,
        ui_rotation: Rotation::R0,
        ui_filter: Filter::Nearest,
    }
}

/// A sink that takes at most four frames.
struct Small {
    queued: usize,
}

impl AudioSink for Small {
    fn rate_hz(&self) -> u32 {
        48_000
    }
    fn queued_frames(&self) -> usize {
        self.queued
    }
    fn write(&mut self, stereo: &[i16]) -> usize {
        let taken = (stereo.len() / 2).min(4 - self.queued);
        self.queued += taken;
        taken
    }
}

struct OnePress;

impl InputSource for OnePress {
    fn poll(&mut self, out: &mut Vec<InputEvent>) {
        out.push(InputEvent {
            device: 0,
            control: Control::Start,
            value: 1,
        });
    }
}

struct Fixed(u64);

impl Clock for Fixed {
    fn now_ns(&self) -> u64 {
        self.0
    }
}

#[test]
fn traits_work_as_trait_objects() {
    let mut display: Box<dyn Display> = Box::new(Unset);
    assert_eq!(display.caps(), &CAPS);
    assert_eq!(display.wait_flip(), Err(DisplayError::NoMode));
    assert_eq!(display.blank(), Ok(()));
    assert!(display.core_render().is_none(), "the default hosts no core");

    let mut audio: Box<dyn AudioSink> = Box::new(Small { queued: 0 });
    assert_eq!(audio.write(&[0; 7]), 3);
    assert_eq!(audio.write(&[0; 8]), 1);
    assert_eq!(audio.queued_frames(), 4);
    assert_eq!(audio.rate_hz(), 48_000);

    let mut input: Box<dyn InputSource> = Box::new(OnePress);
    let mut events = vec![InputEvent {
        device: 1,
        control: Control::A,
        value: 0,
    }];
    input.poll(&mut events);
    assert_eq!(events.len(), 2);
    assert_eq!(events[1].control, Control::Start);

    let clock: Box<dyn Clock> = Box::new(Fixed(16_683_333));
    assert_eq!(clock.now_ns(), 16_683_333);
}

/// The default `present_read` presents and reads nothing; an error of the
/// present is the outer error.
#[test]
fn the_default_present_read_presents_and_reads_nothing() {
    let mut counting = Counting { presents: 0 };
    let display: &mut dyn Display = &mut counting;
    assert_eq!(
        display.present_read(&empty_scene()),
        Ok(Err(ReadError::Unsupported))
    );
    assert_eq!(counting.presents, 1);
    assert_eq!(
        Unset.present_read(&empty_scene()),
        Err(DisplayError::NoMode)
    );
    let failed = ReadError::Failed {
        reason: "glReadPixels: GL_OUT_OF_MEMORY".to_owned(),
    };
    assert!(failed.to_string().contains("GL_OUT_OF_MEMORY"));
}

/// A display that measures no GPU time gives none, and the times of a
/// display that measures them gives the same frame until a newer one comes.
#[test]
fn the_default_gpu_time_is_none() {
    let counting = Counting { presents: 0 };
    let display: &dyn Display = &counting;
    assert_eq!(display.gpu_time(), None);
    assert_eq!(Unset.gpu_time(), None);
    let timed = Timed(GpuFrameTime {
        frame: 7,
        core_ns: Some(3_000_000),
        compose_ns: 1_100_000,
        gap_ns: Some(40_000),
        span_ns: Some(4_140_000),
    });
    let display: &dyn Display = &timed;
    assert_eq!(display.gpu_time().map(|t| t.compose_ns), Some(1_100_000));
    assert_eq!(
        display.gpu_time().map(|t| t.frame),
        Some(7),
        "the same frame"
    );
}

/// A display whose newest GPU time is always the same frame.
struct Timed(GpuFrameTime);

impl Display for Timed {
    fn caps(&self) -> &GpuCaps {
        &CAPS
    }
    fn set_mode(&mut self, _: &ValidatedMode) -> Result<Modeline, DisplayError> {
        Err(DisplayError::NoMode)
    }
    fn present(&mut self, _: &Scene) -> Result<(), DisplayError> {
        Err(DisplayError::NoMode)
    }
    fn wait_flip(&mut self) -> Result<FlipEvent, DisplayError> {
        Err(DisplayError::NoMode)
    }
    fn blank(&mut self) -> Result<(), DisplayError> {
        Ok(())
    }
    fn gpu_time(&self) -> Option<GpuFrameTime> {
        Some(self.0)
    }
}

#[test]
fn display_errors_carry_context() {
    let mode = Modeline {
        pclock_hz: 6_700_000,
        hactive: 320,
        hsync_start: 336,
        hsync_end: 368,
        htotal: 426,
        vactive: 240,
        vsync_start: 244,
        vsync_end: 247,
        vtotal: 262,
        interlace: false,
        doublescan: false,
        hsync_positive: false,
        vsync_positive: false,
    };
    let refused = DisplayError::ModeRefused {
        mode,
        reason: "EINVAL".to_owned(),
    };
    let text = refused.to_string();
    assert!(text.starts_with("the driver refused the mode Modeline { pclock_hz: 6700000,"));
    assert!(text.ends_with(": EINVAL"));

    let device = DisplayError::Device {
        operation: "atomic commit",
        reason: "EBUSY".to_owned(),
    };
    assert_eq!(
        device.to_string(),
        "the display device failed in atomic commit: EBUSY"
    );
    assert_eq!(
        DisplayError::SceneRefused {
            reason: "frame has 10 bytes, needs 1280".to_owned()
        }
        .to_string(),
        "the scene cannot be shown: frame has 10 bytes, needs 1280"
    );
}

#[test]
fn core_render_errors_carry_context() {
    let request = ContextRequest {
        api: GlApi::GlCore,
        version: GlVersion::new(3, 3),
        depth: true,
        stencil: false,
        origin: FrameOrigin::BottomLeft,
    };
    let text = CoreRenderError::NotOffered { request }.to_string();
    assert!(text.contains("GlCore"), "{text}");
    assert!(text.contains("major: 3, minor: 3"), "{text}");
    assert_eq!(
        CoreRenderError::Size {
            operation: "create",
            width: 0,
            height: 240,
            max_width: 4096,
            max_height: 4096,
        }
        .to_string(),
        "create cannot take 0x240: the limit is 4096x4096"
    );
    assert_eq!(
        CoreRenderError::BufferTooSmall { len: 3, min: 4 }.to_string(),
        "the read back needs 4 bytes, and the buffer holds 3"
    );
    assert_eq!(
        CoreRenderError::Driver {
            operation: "eglCreateContext",
            reason: "EGL_BAD_MATCH".to_owned(),
        }
        .to_string(),
        "the graphics driver failed in eglCreateContext: EGL_BAD_MATCH"
    );
}
