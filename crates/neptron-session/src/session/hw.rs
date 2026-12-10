//! A core that draws with GL: its context on the display, the core calls
//! inside it, the picture in its image, the loss of the context and the
//! end of a core that shows no picture (`docs/spec/hw-render.md`).

use neptron_backend::{
    AudioSink, Clock, ContextRequest, CoreRender, CoreRenderError, CoreTarget, Display, InputSource,
};
use neptron_libretro::{Host, RunError};
use std::mem::Discriminant;

use neptron_types::{Frame, GamePicture, GpuFrame, MonitorKind, MonitorProfile, ScanlineMode};
use neptron_video::VideoEngine;

use super::{Session, State};
use crate::picture::Picture;
use crate::scale::{InternalScale, frame_scale, scale_value};
use crate::{Counters, GlPicture, LaunchError, START_WINDOW_NS, ScaleNote, SessionError};
use neptron_video::{ScaleInputs, ScalePick, ScreenLines, internal_scale, panel_lines};

/// The times the session makes the context of a GL core again after the
/// GPU lost it. The next loss ends the game.
pub const CONTEXT_RECOVERIES_MAX: u32 = 1;

/// The GL context of the core and what the session knows of it.
#[derive(Debug)]
pub(crate) struct Hw {
    request: ContextRequest,
    target: CoreTarget,
    /// The size of the image: the largest frame of the core.
    storage: (u16, u16),
    /// A larger maximum that the core reported: the image takes it before
    /// the next core call.
    grow_to: Option<(u16, u16)>,
    /// The internal resolution that the core option asks for.
    scale: u8,
    /// The internal resolution before the last change of the option: a
    /// core sends a frame or more at it after the change.
    previous_scale: u8,
    /// The internal resolution of the launch: a core that takes a new
    /// value of the option only at its next launch still draws at it.
    launch_scale: u8,
    /// The native size of the last GL frame, `None` before the first.
    last_native: Option<(u16, u16)>,
    /// The lines of the native picture, from the core data.
    native_lines: u16,
    losses: u32,
    /// Core frames with no picture since the launch; `None` after the
    /// first picture.
    dark_frames: Option<u32>,
    /// The core frames of [`START_WINDOW_NS`] at the rate of the core.
    dark_limit: u32,
    /// What went wrong in the last core call, for the frame to act on.
    fault: Option<Fault>,
}

/// A failure of the GL context in a core call.
#[derive(Debug)]
enum Fault {
    Lost,
    Driver(CoreRenderError),
}

/// The rule of the internal resolution for a game, kept for a live change
/// of the value of the player, the scanlines, the monitor or the
/// placement, and what it last picked for.
#[derive(Debug, Clone)]
pub(crate) struct ScaleRule {
    option: String,
    native_lines: u16,
    values: Vec<(u8, String)>,
    /// The scales of `values`, for the rule.
    offered: Vec<u8>,
    machine_max: Option<u8>,
    /// The scale that the player asks for.
    wanted: u8,
    /// The id and the class of the monitor of the last pick.
    monitor: (String, Discriminant<MonitorKind>),
    /// The scanline mode of the last pick.
    scanlines: ScanlineMode,
    /// The game lines on the screen and the native lines of the last pick;
    /// `None` before the first placement.
    placed: Option<ScreenLines>,
    /// The last pick, for the report of the GL picture.
    last: Option<ScalePick>,
}

impl ScaleRule {
    /// The rule of `scale`.
    pub(crate) fn new(scale: &InternalScale<'_>) -> Self {
        Self {
            option: scale.option.to_owned(),
            native_lines: scale.native_lines,
            values: scale.values.to_vec(),
            offered: scale.values.iter().map(|(k, _)| *k).collect(),
            machine_max: scale.machine_max,
            wanted: scale.wanted,
            monitor: (
                String::new(),
                std::mem::discriminant(&MonitorKind::Tv {
                    standard: neptron_types::TvStandard::Ntsc,
                }),
            ),
            scanlines: ScanlineMode::Off,
            placed: None,
            last: None,
        }
    }

    /// True when `monitor` is not the monitor of the last pick: another
    /// id or another class.
    fn new_monitor(&self, monitor: &MonitorProfile) -> bool {
        self.monitor.0 != monitor.id || self.monitor.1 != std::mem::discriminant(&monitor.kind)
    }

    /// The scale for `monitor` with the scanlines `mode` and the game lines
    /// `placed` of the placement on the screen (`None` before the first
    /// placement: the lines of the largest mode and the native lines of the
    /// core data). It keeps the three for the next look.
    pub(crate) fn pick(
        &mut self,
        monitor: &MonitorProfile,
        mode: ScanlineMode,
        placed: Option<ScreenLines>,
    ) -> ScalePick {
        if self.new_monitor(monitor) {
            self.monitor = (monitor.id.clone(), std::mem::discriminant(&monitor.kind));
        }
        self.scanlines = mode;
        self.placed = placed;
        let lines = placed.unwrap_or(ScreenLines {
            screen: panel_lines(&monitor.kind),
            native: self.native_lines,
        });
        let pick = internal_scale(&ScaleInputs {
            monitor: &monitor.kind,
            scanlines: mode,
            wanted: self.wanted,
            machine_max: self.machine_max,
            lines,
            offered: &self.offered,
        });
        self.last = Some(pick);
        pick
    }

    /// The option pair that sets the scale `k`; `None` for a scale that
    /// the core data does not list.
    pub(crate) fn option_pair(&self, k: u8) -> Option<(String, String)> {
        let scale = InternalScale {
            option: &self.option,
            native_lines: self.native_lines,
            values: &self.values,
            machine_max: self.machine_max,
            wanted: self.wanted,
        };
        scale_value(&scale, k).map(|v| (self.option.clone(), v.to_owned()))
    }

    /// The note of `pick` for the log, when it is below the wanted scale.
    pub(crate) fn note(&self, pick: ScalePick) -> Option<ScaleNote> {
        pick.reason.map(|reason| ScaleNote {
            k: pick.k,
            wanted: self.wanted,
            reason,
        })
    }
}

impl Hw {
    fn new(
        request: ContextRequest,
        target: CoreTarget,
        storage: (u16, u16),
        (scale, native_lines): (u8, u16),
        fps_mhz: u32,
    ) -> Self {
        Self {
            request,
            target,
            storage,
            grow_to: None,
            scale,
            previous_scale: scale,
            launch_scale: scale,
            last_native: None,
            native_lines,
            losses: 0,
            dark_frames: Some(0),
            dark_limit: dark_limit(fps_mhz),
            fault: None,
        }
    }

    /// The scale of a GL frame of `size` when the core's largest frame is
    /// `max`, and keeps the native size for the next frame. The candidates
    /// are the scale that the option asks for, the scale before the last
    /// change (a core sends a frame or more at it after a change), the
    /// scale of the launch (a core can take a new value only at its next
    /// launch) and 1, each when the frame is that many times a native
    /// size. The candidate that gives the native size of the last frame
    /// wins, so a change of the option does not change the source; with
    /// none, the first of the three above 1, else 1.
    pub(crate) fn frame_scale(&mut self, size: (u16, u16), max: (u16, u16)) -> u16 {
        let candidates = [self.scale, self.previous_scale, self.launch_scale, 1];
        let fits = |k: u8| k == 1 || frame_scale(size, k, max, self.native_lines) > 1;
        let native = |k: u8| (size.0 / u16::from(k), size.1 / u16::from(k));
        let same = self.last_native.and_then(|last| {
            candidates
                .into_iter()
                .find(|&k| fits(k) && native(k) == last)
        });
        let k = same.unwrap_or_else(|| {
            candidates[..3]
                .iter()
                .copied()
                .find(|&k| k > 1 && fits(k))
                .unwrap_or(1)
        });
        self.last_native = Some(native(k));
        u16::from(k)
    }

    /// The internal resolution that the core option asks for.
    pub(crate) fn scale(&self) -> u8 {
        self.scale
    }

    /// Takes a larger maximum of the core.
    pub(crate) fn grow(&mut self, max: (u16, u16)) {
        if max.0 > self.storage.0 || max.1 > self.storage.1 {
            self.grow_to = Some((max.0.max(self.storage.0), max.1.max(self.storage.1)));
        }
    }

    /// The core sent a picture.
    pub(crate) fn saw_picture(&mut self) {
        self.dark_frames = None;
    }

    /// Counts a core frame. True when the core has sent no picture in
    /// [`START_WINDOW_NS`] of core frames.
    fn count_dark(&mut self) -> bool {
        match &mut self.dark_frames {
            Some(frames) => {
                *frames = frames.saturating_add(1);
                *frames >= self.dark_limit
            }
            None => false,
        }
    }

    /// The scene picture of a GL picture of `width` by `height`.
    fn gpu_frame(&self, (width, height): (u16, u16)) -> GpuFrame {
        GpuFrame {
            image: self.target.image,
            width,
            height,
            storage_width: self.storage.0,
            storage_height: self.storage.1,
            origin: self.request.origin,
        }
    }
}

/// The core frames in [`START_WINDOW_NS`] at `fps_mhz`, at least 1.
fn dark_limit(fps_mhz: u32) -> u32 {
    let frames = START_WINDOW_NS.saturating_mul(u64::from(fps_mhz)) / 1_000_000_000_000;
    u32::try_from(frames).unwrap_or(u32::MAX).max(1)
}

/// The game picture of the scene: the frame in memory, or the image of
/// the GL core.
pub(super) fn game_picture<'a>(picture: &'a Picture, hw: Option<&Hw>) -> Option<GamePicture<'a>> {
    match (picture.gpu_size(), hw) {
        (Some(size), Some(hw)) => Some(GamePicture::Gpu(hw.gpu_frame(size))),
        (Some(_), None) => None,
        (None, _) => picture.frame().map(GamePicture::Memory),
    }
}

/// Makes the core context current for a core call, after the image took a
/// larger size that the core asked for. False when the core must not run:
/// the fault is kept for the frame.
fn begin<D: Display>(engine: &mut VideoEngine<D>, hw: &mut Hw) -> bool {
    let Some(render) = engine.core_render() else {
        hw.fault = Some(Fault::Driver(no_display()));
        return false;
    };
    if let Some((width, height)) = hw.grow_to.take() {
        match render.resize(width, height) {
            Ok(()) => hw.storage = (width, height),
            Err(e) => {
                hw.fault = Some(Fault::Driver(e));
                return false;
            }
        }
    }
    match render.begin() {
        Ok(()) => true,
        // The context was made, so a begin that finds none means the GPU
        // lost it: the same loss as one that `end` reports.
        Err(CoreRenderError::NoContext { .. }) => {
            hw.fault = Some(Fault::Lost);
            false
        }
        Err(e) => {
            hw.fault = Some(Fault::Driver(e));
            false
        }
    }
}

/// Ends the core call: counts the GL errors and keeps a loss or a failure
/// for the frame.
pub(super) fn end<D: Display>(engine: &mut VideoEngine<D>, hw: &mut Hw, counters: &mut Counters) {
    let Some(render) = engine.core_render() else {
        hw.fault = Some(Fault::Driver(no_display()));
        return;
    };
    match render.end() {
        Ok(status) => {
            counters.gl_errors = counters
                .gl_errors
                .saturating_add(u64::from(status.gl_errors));
            if status.context_lost {
                hw.fault = Some(Fault::Lost);
            }
        }
        Err(e) => hw.fault = Some(Fault::Driver(e)),
    }
}

fn no_display() -> CoreRenderError {
    CoreRenderError::NoContext {
        operation: "a display with no core context",
    }
}

impl<D: Display, S: AudioSink, I: InputSource, C: Clock> Session<D, S, I, C> {
    /// Makes the context that the core asked for at load, with an image of
    /// the core's largest frame, gives the core its framebuffer and lookup,
    /// and calls `context_reset` inside the context.
    pub(super) fn start_hw(
        &mut self,
        request: ContextRequest,
        scale: (u8, u16),
    ) -> Result<(), LaunchError> {
        let storage = (self.geometry.max_width, self.geometry.max_height);
        let graphics = |error| LaunchError::Graphics { request, error };
        let render = self
            .engine
            .core_render()
            .ok_or_else(|| graphics(CoreRenderError::NotOffered { request }))?;
        let target = render
            .create(&request, storage.0, storage.1)
            .map_err(graphics)?;
        self.host.set_hw_target(target.framebuffer, target.lookup);
        self.hw = Some(Hw::new(
            request,
            target,
            storage,
            scale,
            self.timing.fps_mhz,
        ));
        self.in_core_context(Host::context_reset)
            .map_err(LaunchError::Run)?;
        self.hw_fault().map_err(|e| match e {
            SessionError::Graphics(error) => graphics(error),
            other => graphics(CoreRenderError::Driver {
                operation: "context_reset",
                reason: other.to_string(),
            }),
        })
    }

    /// Runs `call` on the host inside the core context: begin, the call,
    /// end. With no GL core it is the call alone. A failure of the context
    /// is kept for [`Session::hw_fault`]; the call does not run when the
    /// context could not begin.
    pub(super) fn in_core_context(
        &mut self,
        call: impl FnOnce(&mut Host) -> Result<(), RunError>,
    ) -> Result<(), RunError> {
        let Some(hw) = self.hw.as_mut() else {
            return call(&mut self.host);
        };
        if !begin(&mut self.engine, hw) {
            return Ok(());
        }
        let result = call(&mut self.host);
        end(&mut self.engine, hw, &mut self.counters);
        result
    }

    /// Runs `call` on the host inside the core context, as
    /// [`Session::in_core_context`] does, and gives its result. `None` when
    /// the context could not begin and the call did not run.
    pub(super) fn with_core_context<R>(&mut self, call: impl FnOnce(&mut Host) -> R) -> Option<R> {
        let Some(hw) = self.hw.as_mut() else {
            return Some(call(&mut self.host));
        };
        if !begin(&mut self.engine, hw) {
            return None;
        }
        let result = call(&mut self.host);
        end(&mut self.engine, hw, &mut self.counters);
        Some(result)
    }

    /// Makes the core context current for the core frame. False when the
    /// core must not run.
    pub(super) fn begin_core_frame(&mut self) -> bool {
        match self.hw.as_mut() {
            Some(hw) => begin(&mut self.engine, hw),
            None => true,
        }
    }

    /// Counts a core frame of a GL core with no picture, and ends the game
    /// once [`START_WINDOW_NS`] of core frames passed with none.
    pub(super) fn count_dark_frame(&mut self) {
        if self.hw.as_mut().is_some_and(Hw::count_dark) {
            self.no_picture = true;
            self.state = State::Ended;
        }
    }

    /// Acts on a fault of the last core call: makes the context again
    /// after the first loss, and ends the game at a later loss or at a
    /// failure of the driver.
    ///
    /// # Errors
    ///
    /// [`SessionError::ContextLost`] and [`SessionError::Graphics`].
    pub(super) fn hw_fault(&mut self) -> Result<(), SessionError> {
        let Some(hw) = self.hw.as_mut() else {
            return Ok(());
        };
        match hw.fault.take() {
            None => Ok(()),
            Some(Fault::Driver(e)) => Err(SessionError::Graphics(e)),
            Some(Fault::Lost) => {
                hw.losses = hw.losses.saturating_add(1);
                self.counters.context_losses = self.counters.context_losses.saturating_add(1);
                if hw.losses > CONTEXT_RECOVERIES_MAX {
                    return Err(SessionError::ContextLost { losses: hw.losses });
                }
                self.recover()
            }
        }
    }

    /// Makes the context of the core again after a loss and calls
    /// `context_reset` in it, with no `context_destroy`: the old context
    /// and every object of the core are gone.
    fn recover(&mut self) -> Result<(), SessionError> {
        let Some(hw) = self.hw.as_mut() else {
            return Ok(());
        };
        let render = self
            .engine
            .core_render()
            .ok_or_else(|| SessionError::Graphics(no_display()))?;
        let target = render
            .create(&hw.request, hw.storage.0, hw.storage.1)
            .map_err(SessionError::Graphics)?;
        hw.target = target;
        hw.grow_to = None;
        self.host.set_hw_target(target.framebuffer, target.lookup);
        self.in_core_context(Host::context_reset)?;
        match self.hw.as_mut().and_then(|hw| hw.fault.take()) {
            None => Ok(()),
            Some(Fault::Driver(e)) => Err(SessionError::Graphics(e)),
            Some(Fault::Lost) => Err(SessionError::ContextLost {
                losses: CONTEXT_RECOVERIES_MAX.saturating_add(1),
            }),
        }
    }

    /// The last game frame, as the session presents it, for a screenshot or
    /// the control API. The picture of a GL core is read back from its
    /// image, which stalls the GPU: call it on a request, never each frame.
    /// `None` before the first picture, or when the read back fails.
    pub fn read_picture(&mut self) -> Option<Frame<'_>> {
        let Some((width, height)) = self.picture.gpu_size() else {
            return self.picture.frame();
        };
        let origin = self.hw.as_ref()?.request.origin;
        let render: &mut dyn CoreRender = self.engine.core_render()?;
        let out = self.picture.read_back_buffer()?;
        render.read_back(out, width, height, origin).ok()?;
        self.picture.read_back_frame()
    }

    /// The context of a GL core goes at the end of the game:
    /// `context_destroy` runs with the context current, and the context
    /// stays current for the unload and the deinit of the host, whose drop
    /// comes next. The display destroys the context when it drops.
    pub(super) fn end_hw(&mut self) {
        if self.hw.take().is_none() {
            return;
        }
        let Some(render) = self.engine.core_render() else {
            return;
        };
        if render.begin().is_ok() {
            // The game ends; a core that fails here still unloads next.
            let _ = self.host.context_destroy();
        }
    }

    /// Sets the flicker filter of the engine. The next scene takes it,
    /// with no modeset.
    pub fn set_flicker_filter(&mut self, on: bool) {
        self.engine.set_flicker_filter(on);
    }

    /// Sets the scanline settings, and the internal resolution of a GL
    /// core that they decide: scanlines on a flat panel take 1x. The core
    /// takes the new option value when it reads its options.
    pub fn set_scanlines(&mut self, scanlines: neptron_video::ScanlineSettings) {
        self.engine.set_scanlines(scanlines);
        self.pick_scale(scanlines.mode);
    }

    /// Sets the internal resolution that the player asks for
    /// (`display.internal_resolution`, 1 for native) and picks the scale of
    /// a GL core again: the core takes the new option value when it reads
    /// its options. Nothing changes for a core with no such option.
    pub fn set_internal_resolution(&mut self, wanted: u8) {
        let Some(rule) = self.scale_rule.as_mut() else {
            return;
        };
        rule.wanted = wanted;
        let mode = rule.scanlines;
        self.pick_scale(mode);
    }

    /// The scale that the session asks the GL core to draw at: 1 for a core
    /// with no internal resolution option. The frames show it only once
    /// the core takes the option ([`Session::picture_scale`]).
    pub fn internal_scale(&self) -> u8 {
        self.hw.as_ref().map_or(1, Hw::scale)
    }

    /// Why the last pick of the internal resolution gave a scale below the
    /// value of the player, once, for the log of the game.
    pub fn take_scale_note(&mut self) -> Option<ScaleNote> {
        self.scale_note.take()
    }

    /// The facts of the GL picture when they differ from what the last
    /// frame report gave; `None` for a core that draws in memory.
    pub(super) fn gl_picture_change(&mut self) -> Option<GlPicture> {
        let hw = self.hw.as_ref()?;
        let rule = self.scale_rule.as_ref();
        // A pick whose option the core refused leaves the scale before it,
        // and its reason is not the reason of that scale.
        let reason = rule
            .and_then(|r| r.last)
            .filter(|pick| pick.k == hw.scale)
            .and_then(|pick| pick.reason);
        let now = GlPicture {
            wanted: rule.map_or(1, |r| r.wanted),
            scale: hw.scale,
            reason,
            frame: self.picture.gpu_size().unwrap_or((0, 0)),
            taken_scale: self.picture_scale,
            base: (self.geometry.base_width, self.geometry.base_height),
            max: (self.geometry.max_width, self.geometry.max_height),
            image: hw.storage,
        };
        self.gl_picture.changed(now)
    }

    /// Picks the internal resolution of a GL core again when the monitor
    /// of the engine or the game lines of the placement changed since the
    /// last pick: a guard revert or the blind recovery can turn a panel
    /// into a CRT in a game, and a CRT takes 1x; a new mode, picture mode
    /// or turn gives the game another number of lines. A look compares the
    /// monitor id and two numbers, with no allocation.
    pub(super) fn follow_screen(&mut self) {
        let Some(rule) = self.scale_rule.as_ref() else {
            return;
        };
        if self.hw.is_none() {
            return;
        }
        let placed = self.placed_lines();
        if rule.new_monitor(self.engine.odren().monitor().profile()) || rule.placed != placed {
            let mode = rule.scanlines;
            self.pick_scale(mode);
        }
    }

    /// The game lines of the placement on the screen and the lines of the
    /// native picture, or `None` before the first placement.
    fn placed_lines(&self) -> Option<ScreenLines> {
        self.engine.current().map(|current| ScreenLines {
            screen: current.game_lines(),
            native: self.source.height,
        })
    }

    /// Picks the internal resolution for the monitor of the engine, the
    /// scanline `mode` and the placement, sets the core option when the
    /// scale changes, and keeps the note of a scale below the value of the
    /// player.
    fn pick_scale(&mut self, mode: ScanlineMode) {
        let placed = self.placed_lines();
        let (Some(rule), Some(hw)) = (self.scale_rule.as_mut(), self.hw.as_mut()) else {
            return;
        };
        let pick = rule.pick(self.engine.odren().monitor().profile(), mode, placed);
        if let Some(note) = rule.note(pick) {
            self.scale_note = Some(note);
        }
        if pick.k == hw.scale {
            return;
        }
        if let Some((key, value)) = rule.option_pair(pick.k)
            && self.host.set_option(&key, &value).is_ok()
        {
            hw.previous_scale = hw.scale;
            hw.scale = pick.k;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dark_window_is_ten_seconds_of_core_frames() {
        assert_eq!(dark_limit(60_000), 600);
        assert_eq!(dark_limit(59_940), 599);
        assert_eq!(dark_limit(50_000), 500);
        assert_eq!(dark_limit(0), 1);
    }
}
