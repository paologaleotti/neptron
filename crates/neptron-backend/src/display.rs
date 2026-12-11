use neptron_safety::ValidatedMode;
use neptron_types::{FlipEvent, GpuCaps, Modeline, Scene};

use crate::CoreRender;

/// A display output: KMS, a desktop window or a test fake.
///
/// The only way to change the mode is [`Display::set_mode`], and it takes a
/// [`ValidatedMode`] only. [`Display::blank`] turns the output off and sets
/// no mode.
pub trait Display {
    /// What the output can drive.
    fn caps(&self) -> &GpuCaps;

    /// Programs `mode` and returns the mode the driver reports back, which
    /// can differ from `mode`, for example in the pixel clock. After a
    /// [`Display::blank`] it is always a real modeset, also for the mode
    /// that was set before the blank.
    ///
    /// The pixel clock of `mode` must be a whole number of kHz
    /// ([`Modeline::pclock_is_whole_khz`]): the kernel's mode record holds
    /// the clock in kHz. A backend refuses any other mode with
    /// [`DisplayError::ModeRefused`], changes nothing, and never rounds the
    /// clock, because a rounded mode is not the mode that passed
    /// validation. The caller makes whole-kHz modes.
    ///
    /// For a mode with a TV standard ([`ValidatedMode::tv_standard`]), a
    /// backend that drives a connector sets the standard (the connector
    /// property `TV mode`, by the name
    /// [`TvStandard::kms_name`](neptron_types::TvStandard::kms_name)) in
    /// the same atomic commit as the mode. A backend that drives a
    /// connector refuses the mode with [`DisplayError::ModeRefused`] and
    /// changes nothing when the mode has a standard and the connector has
    /// no such property or no value of that name, and when the mode has no
    /// standard and the connector has the property: the standard on the
    /// wire must be the standard that was validated with the mode. So on a
    /// connector with the property every mode, recovery and safe mode
    /// included, comes from a TV profile. A request whose mode and
    /// standard both equal what is on the wire changes nothing; a change of
    /// either one is a modeset. A window backend sends no signal and
    /// ignores the standard.
    ///
    /// # Errors
    ///
    /// [`DisplayError::ModeRefused`] when the pixel clock is not a whole
    /// number of kHz, when the backend cannot set the TV standard of the
    /// mode, when the mode has no standard on a connector with a `TV mode`
    /// property, or when the driver refuses the mode,
    /// [`DisplayError::Device`] while a flip is queued (busy) or when the
    /// device fails. On an error the mode that was active stays.
    fn set_mode(&mut self, mode: &ValidatedMode) -> Result<Modeline, DisplayError>;

    /// Queues one flip that shows `scene`, and returns without waiting for
    /// it.
    ///
    /// # Errors
    ///
    /// [`DisplayError::NoMode`] before the first `set_mode` and after a
    /// `blank`, [`DisplayError::SceneRefused`] when the scene does not fit the mode
    /// or its frames, [`DisplayError::Device`] while a flip is queued
    /// (busy) or when the device fails.
    fn present(&mut self, scene: &Scene) -> Result<(), DisplayError>;

    /// Blocks until the next flip completes, but no longer than a limit of
    /// the backend, and returns when the flip took effect.
    ///
    /// When the limit passes first, it returns [`DisplayError::Device`]
    /// and the flip stays queued: it can still complete, a later
    /// `wait_flip` returns its event, and until then `present`,
    /// `set_mode` and `blank` return [`DisplayError::Device`] as busy. Any other error
    /// of the wait also keeps the flip queued. A backend never drops a
    /// queued flip.
    ///
    /// # Errors
    ///
    /// [`DisplayError::NoMode`] before the first `set_mode` and after a
    /// `blank`, [`DisplayError::Device`] with no flip queued, when the
    /// limit passes, or when the device fails.
    fn wait_flip(&mut self) -> Result<FlipEvent, DisplayError>;

    /// Turns the output off: no sync and no picture, until the next
    /// [`Display::set_mode`]. It is the one call that changes the display
    /// without a [`ValidatedMode`], and it carries no mode.
    ///
    /// While the output is off, `present` and `wait_flip` return
    /// [`DisplayError::NoMode`], as before the first `set_mode`, and no
    /// mode is read back. The next `set_mode` is a real modeset with its
    /// read back. A blank of an output that is off, or that never had a
    /// mode, turns it off again and succeeds.
    ///
    /// With a flip queued, `blank` follows the busy rule of `set_mode`: it
    /// returns [`DisplayError::Device`] and changes nothing. The caller
    /// waits for the flip first.
    ///
    /// # Errors
    ///
    /// [`DisplayError::Device`] while a flip is queued, or when the device
    /// fails. On an error the output keeps its state.
    fn blank(&mut self) -> Result<(), DisplayError>;

    /// Queues one flip that shows `scene`, as [`Display::present`] does,
    /// and reads the picture of that flip: what the renderer composed for
    /// the mode on the wire, the game with its filter and the UI over it,
    /// at `hactive` by `vactive` pixels.
    ///
    /// The outer result is the result of the present, with its errors and
    /// its rules. The inner result is the read: a failed read never stops
    /// the flip, and a display that cannot read its picture returns
    /// [`ReadError::Unsupported`]. The read stalls the GPU and allocates
    /// the picture, so it runs only on a request, never in a steady frame.
    ///
    /// # Errors
    ///
    /// The errors of [`Display::present`]. Nothing is read after one.
    fn present_read(
        &mut self,
        scene: &Scene,
    ) -> Result<Result<OutputPicture, ReadError>, DisplayError> {
        self.present(scene).map(|()| Err(ReadError::Unsupported))
    }

    /// The host of a GL context for a core that draws with the GPU, or
    /// `None` for a display that cannot host one. A
    /// [`GamePicture::Gpu`](neptron_types::GamePicture::Gpu) picture in a
    /// scene names an image that this host made; `present` refuses an
    /// image it does not know with [`DisplayError::SceneRefused`].
    fn core_render(&mut self) -> Option<&mut dyn CoreRender> {
        None
    }

    /// The GPU times of the newest frame whose times arrived, or `None`:
    /// no frame arrived yet, or this display measures nothing. The times of
    /// a frame arrive some frames after its present, and the same frame
    /// comes back until a newer one arrives; [`GpuFrameTime::frame`] tells
    /// them apart. The call reads nothing from the GPU, so the frame thread
    /// can call it each frame.
    fn gpu_time(&self) -> Option<GpuFrameTime> {
        None
    }
}

/// The GPU times of one frame, in nanoseconds of the GPU clock, as
/// [`Display::gpu_time`] gives them. The times of the core are `None` for a
/// frame with no GPU core, or a core context that cannot measure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuFrameTime {
    /// The number of the frame among the frames of this display: a newer
    /// frame has a larger number, and the same number is the same frame.
    pub frame: u64,
    /// The GPU work of the core: from the start of its first command to the
    /// end of its last one.
    pub core_ns: Option<u64>,
    /// The GPU work of the display: the clear and the draw of the picture.
    pub compose_ns: u64,
    /// The GPU time from the end of the core's work to the start of the
    /// display's work: the hand-over between the two.
    pub gap_ns: Option<u64>,
    /// The GPU time of the whole frame: from the start of the core's work
    /// to the end of the display's work.
    pub span_ns: Option<u64>,
}

/// A picture that [`Display::present_read`] read: XRGB8888 pixels as DRM
/// defines them (one little-endian `u32` each, `0xXXRRGGBB`), rows from the
/// top, `width * 4` bytes a row with no padding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputPicture {
    /// Width, in pixels: `hactive` of the mode on the wire.
    pub width: u32,
    /// Height, in lines: `vactive` of the mode on the wire.
    pub height: u32,
    /// The pixels, `width * height * 4` bytes.
    pub pixels: Vec<u8>,
}

/// Why [`Display::present_read`] has no picture. The flip is queued in
/// both cases.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReadError {
    /// This display cannot read the picture it shows.
    #[error("this display cannot read the picture it shows")]
    Unsupported,
    /// The read failed.
    #[error("the read of the picture failed: {reason}")]
    Failed {
        /// What the renderer or the device reported.
        reason: String,
    },
}

/// An error of a [`Display`] backend.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum DisplayError {
    /// The driver refused a mode that passed validation.
    #[error("the driver refused the mode {mode:?}: {reason}")]
    ModeRefused {
        /// The mode that was refused.
        mode: Modeline,
        /// What the driver reported.
        reason: String,
    },
    /// The scene cannot be shown, for example because a frame holds fewer
    /// bytes than its size and pitch need.
    #[error("the scene cannot be shown: {reason}")]
    SceneRefused {
        /// What is wrong with the scene.
        reason: String,
    },
    /// No mode is set yet.
    #[error("no mode is set")]
    NoMode,
    /// The device failed.
    #[error("the display device failed in {operation}: {reason}")]
    Device {
        /// The operation that failed, for example `atomic commit`.
        operation: &'static str,
        /// What the device or the driver reported.
        reason: String,
    },
}
