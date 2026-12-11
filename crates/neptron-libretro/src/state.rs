//! The state that the callbacks of the core read and write. The `ffi`
//! module turns each raw callback argument into a plain value and calls a
//! method here, which decides.

use std::ffi::{CStr, CString};

use neptron_backend::{ContextOffer, ContextRequest};
use neptron_libretro_sys::{
    RETRO_ENVIRONMENT_SET_GEOMETRY, RETRO_ENVIRONMENT_SET_SYSTEM_AV_INFO, retro_game_info_ext,
};
use neptron_types::{PixelFormat, Rotation};

use crate::audio::AudioBuffer;
use crate::content::{ContentOverride, overrides_of};
use crate::controller::{ControllerType, RawController};
use crate::descriptor::{InputDescriptor, MAX_INPUT_DESCRIPTORS, RawDescriptor};
use crate::ffi::{DiscCallbacks, DisplayCallback, HwCallback};
use crate::geometry::{AvInfo, GameGeometry, Timing};
use crate::hw::{self, HwRefusal, HwRefusalReason, RawHwRender};
use crate::log::{LogLevel, LogQueue, LogRecord, LogSource};
use crate::options::{CoreOption, MAX_OPTIONS, OptionError, OptionStore, RawOption};
use crate::output::{Dropped, Event, FrameFault, FrameOutput, Refusal};
use crate::pad::{MAX_PORTS, Pad};
use crate::video::{FramePlan, VideoBuffer, check_size, pixel_format_from_core};

/// The most events kept in one frame.
pub const EVENT_CAPACITY: usize = 32;
/// The most environment command numbers that get their one log record.
pub const MAX_LOGGED_COMMANDS: usize = 64;

/// The key of the once-only log of a wanted device that the core does not
/// list, among the command numbers of `first_time`. No environment command
/// has this number.
const UNLISTED_DEVICE_LOG: u32 = u32::MAX;
/// The longest `SET_MESSAGE` text kept, in bytes.
pub const MESSAGE_MAX_BYTES: usize = 1024;
/// The most `SET_CONTENT_INFO_OVERRIDE` entries that the host reads.
pub const MAX_CONTENT_OVERRIDES: usize = 64;

/// The fields of a `retro_system_av_info`, as plain values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CoreAvInfo {
    pub base_width: u32,
    pub base_height: u32,
    pub max_width: u32,
    pub max_height: u32,
    pub aspect: f32,
    pub fps: f64,
    pub sample_rate: f64,
}

impl CoreAvInfo {
    pub(crate) fn convert(&self) -> Result<AvInfo, crate::GeometryError> {
        Ok(AvInfo {
            geometry: GameGeometry::from_core(
                self.base_width,
                self.base_height,
                self.max_width,
                self.max_height,
                self.aspect,
            )?,
            timing: Timing::from_core(self.fps, self.sample_rate)?,
        })
    }
}

/// An accepted `SET_HW_RENDER`: the request and the callbacks of the core.
#[derive(Debug, Clone, Copy)]
pub(crate) struct HwRender {
    pub request: ContextRequest,
    pub context_reset: Option<HwCallback>,
    pub context_destroy: Option<HwCallback>,
}

#[derive(Debug)]
pub(crate) struct State {
    pixel_format: PixelFormat,
    rotation: Rotation,
    av: Option<AvInfo>,
    supports_no_game: bool,
    system_dir: CString,
    save_dir: CString,
    pads: [Pad; MAX_PORTS],
    video: VideoBuffer,
    audio: AudioBuffer,
    events: Vec<Event>,
    dropped_events: usize,
    /// The queued events went out with a frame; the next call clears them.
    events_delivered: bool,
    logs: LogQueue,
    logged_commands: Vec<u32>,
    in_run: bool,
    /// Inside `retro_load_game`, the one call where `SET_HW_RENDER` can
    /// succeed.
    in_load: bool,
    hw_offer: ContextOffer,
    hw: Option<HwRender>,
    hw_refusal: Option<HwRefusal>,
    options: OptionStore,
    held_cut_logged: bool,
    /// The update display callback of the core options, if the core gave
    /// one.
    display_callback: Option<DisplayCallback>,
    descriptors: Vec<InputDescriptor>,
    controllers: Vec<ControllerType>,
    overrides: Vec<ContentOverride>,
    /// The content of the loaded game for `GET_GAME_INFO_EXT`, or null. The
    /// host owns the pointee and clears this before it drops it.
    game_info_ext: *const retro_game_info_ext,
    /// The disc control interface of the core, if it gave one.
    disc: Option<DiscCallbacks>,
    /// The answer to the last `SET_SERIALIZATION_QUIRKS`.
    quirks: crate::SerializationQuirks,
    /// The place, in the order of `foreign::next_sequence`, of the last
    /// whole AV info that applied: the read after the load, a new read, or
    /// `SET_SYSTEM_AV_INFO` of any thread.
    av_sequence: u64,
    /// The place of the last `SET_GEOMETRY` that applied, of any thread.
    geometry_sequence: u64,
}

impl State {
    pub(crate) fn new(system_dir: CString, save_dir: CString) -> Self {
        Self {
            pixel_format: PixelFormat::Xrgb1555,
            rotation: Rotation::R0,
            av: None,
            supports_no_game: false,
            system_dir,
            save_dir,
            pads: [Pad::default(); MAX_PORTS],
            video: VideoBuffer::new(),
            audio: AudioBuffer::new(),
            events: Vec::with_capacity(EVENT_CAPACITY),
            dropped_events: 0,
            events_delivered: false,
            logs: LogQueue::new(),
            logged_commands: Vec::with_capacity(MAX_LOGGED_COMMANDS),
            in_run: false,
            in_load: false,
            hw_offer: ContextOffer::NONE,
            hw: None,
            hw_refusal: None,
            options: OptionStore::default(),
            held_cut_logged: false,
            display_callback: None,
            descriptors: Vec::new(),
            controllers: Vec::new(),
            overrides: Vec::new(),
            game_info_ext: std::ptr::null(),
            disc: None,
            quirks: crate::SerializationQuirks(0),
            av_sequence: 0,
            geometry_sequence: 0,
        }
    }

    /// Starts a public call of the host: the log shows that call only.
    pub(crate) fn begin_call(&mut self) {
        self.logs.clear();
    }

    /// Starts a call that is not a frame (open, `load_game`, `reset`): its
    /// events wait for the next frame.
    pub(crate) fn begin_outside_run(&mut self) {
        self.clear_delivered_events();
    }

    pub(crate) fn begin_run(&mut self) {
        self.clear_delivered_events();
        self.audio.clear();
        self.video.begin();
        self.in_run = true;
    }

    pub(crate) fn end_run(&mut self) {
        self.in_run = false;
        self.events_delivered = true;
    }

    /// Starts `retro_load_game`. A request or a refusal of an earlier load
    /// that the core refused belongs to that load, so it goes.
    pub(crate) fn begin_load(&mut self) {
        self.in_load = true;
        self.hw = None;
        self.hw_refusal = None;
    }

    pub(crate) fn end_load(&mut self) {
        self.in_load = false;
    }

    pub(crate) fn set_hw_offer(&mut self, offer: ContextOffer) {
        self.hw_offer = offer;
    }

    pub(crate) fn hw(&self) -> Option<&HwRender> {
        self.hw.as_ref()
    }

    pub(crate) fn hw_refusal(&self) -> Option<HwRefusal> {
        self.hw_refusal
    }

    /// `SET_HW_RENDER`: true when the call comes inside `retro_load_game`
    /// and the offer holds the request. The last call of the load wins: an
    /// accepted call replaces the earlier request and refusal, and a
    /// refused call drops the earlier request and is kept for the notice.
    /// A call outside the load is refused and never drops an accepted
    /// request: the core already has its context. A refusal is logged once
    /// for the command, as every refused call is, so a core that asks in
    /// each frame does not fill the log.
    pub(crate) fn set_hw_render(
        &mut self,
        cmd: u32,
        raw: &RawHwRender,
        context_reset: Option<HwCallback>,
        context_destroy: Option<HwCallback>,
    ) -> bool {
        let decision = match hw::request_of(raw) {
            Ok(request) if !self.in_load => {
                Err((hw::describe(&request), HwRefusalReason::OutsideLoad))
            }
            Ok(request) if self.hw_offer.holds(&request) => Ok(request),
            Ok(request) => Err((hw::describe(&request), HwRefusalReason::NotOffered)),
            Err(found) if !self.in_load => Err((found, HwRefusalReason::OutsideLoad)),
            Err(found) => Err((found, HwRefusalReason::NotOffered)),
        };
        match decision {
            Ok(request) => {
                self.logs.push_fmt(
                    LogLevel::Info,
                    LogSource::Host,
                    format_args!("hardware context accepted: {request:?}"),
                );
                self.hw = Some(HwRender {
                    request,
                    context_reset,
                    context_destroy,
                });
                self.hw_refusal = None;
                true
            }
            Err(((api, major, minor), reason)) => {
                let refusal = HwRefusal {
                    context_type: raw.context_type,
                    api,
                    major,
                    minor,
                    reason,
                    depth: raw.depth,
                    stencil: raw.stencil,
                    bottom_left_origin: raw.bottom_left_origin,
                };
                if self.first_time(cmd) {
                    self.logs.push_fmt(
                        LogLevel::Info,
                        LogSource::Host,
                        format_args!("hardware context refused: {refusal:?}"),
                    );
                }
                if reason == HwRefusalReason::NotOffered || self.hw.is_none() {
                    self.hw = None;
                    self.hw_refusal = Some(refusal);
                }
                false
            }
        }
    }

    /// `GET_PREFERRED_HW_RENDER`: the context type to write, or `None`
    /// when the display offers no context.
    pub(crate) fn preferred_hw_render(&self) -> Option<u32> {
        hw::preferred(&self.hw_offer)
    }

    /// A frame in the hardware framebuffer: checked as the size of a frame
    /// in memory, and a fault for a core with no accepted request.
    pub(crate) fn hardware_frame(&mut self, width: u32, height: u32) {
        if self.hw.is_none() {
            self.video.reject(FrameFault::HardwareFrame);
            return;
        }
        match check_size(width, height, self.av.as_ref().map(|av| &av.geometry)) {
            Ok((w, h)) => self.video.hardware(w, h),
            Err(fault) => self.video.reject(fault),
        }
    }

    fn clear_delivered_events(&mut self) {
        if self.events_delivered {
            self.events.clear();
            self.dropped_events = 0;
            self.events_delivered = false;
        }
    }

    /// Takes the AV info read after `retro_load_game` and makes the buffers.
    /// The error is the number of bytes that could not be allocated.
    pub(crate) fn set_loaded_av(&mut self, av: AvInfo) -> Result<(), usize> {
        self.video.reserve_for(&av.geometry)?;
        self.audio.reserve_for(&av.timing)?;
        self.av = Some(av);
        Ok(())
    }

    pub(crate) fn output(&self) -> FrameOutput<'_> {
        FrameOutput {
            video: self.video.video(),
            audio: self.audio.samples(),
            events: &self.events,
            logs: self.logs.records(),
            dropped: Dropped {
                audio_frames: self.audio.dropped_frames(),
                events: self.dropped_events,
                log_records: self.logs.dropped(),
            },
        }
    }

    pub(crate) fn set_pad(&mut self, port: usize, pad: Pad) -> bool {
        match self.pads.get_mut(port) {
            Some(slot) => {
                *slot = pad;
                true
            }
            None => false,
        }
    }

    pub(crate) fn av(&self) -> Option<AvInfo> {
        self.av
    }

    pub(crate) fn pixel_format(&self) -> PixelFormat {
        self.pixel_format
    }

    pub(crate) fn rotation(&self) -> Rotation {
        self.rotation
    }

    pub(crate) fn supports_no_game(&self) -> bool {
        self.supports_no_game
    }

    pub(crate) fn logs(&self) -> &[LogRecord] {
        self.logs.records()
    }

    pub(crate) fn error_logs(&self) -> &[LogRecord] {
        self.logs.errors()
    }

    pub(crate) fn dropped_logs(&self) -> usize {
        self.logs.dropped()
    }

    pub(crate) fn options(&self) -> &[CoreOption] {
        self.options.options()
    }

    /// Sets `key` to `value`. Returns true when the value changed.
    pub(crate) fn set_option(&mut self, key: &str, value: &str) -> Result<bool, OptionError> {
        self.options.set(key, value)
    }

    /// `SET_CORE_OPTIONS_DISPLAY`: shows or hides a declared option. An
    /// unknown key is ignored, as libretro.h allows.
    pub(crate) fn set_option_visible(&mut self, key: &[u8], visible: bool) {
        self.options.set_visible(key, visible);
    }

    /// `SET_CORE_OPTIONS_UPDATE_DISPLAY_CALLBACK`: `None` removes it.
    pub(crate) fn set_display_callback(&mut self, callback: Option<DisplayCallback>) {
        self.display_callback = callback;
    }

    pub(crate) fn display_callback(&self) -> Option<DisplayCallback> {
        self.display_callback
    }

    /// Keeps the initial option values and applies them to the declared
    /// keys. A cut list is logged once.
    pub(crate) fn hold_options(&mut self, values: &[(String, String)]) {
        if self.options.hold(values) && !self.held_cut_logged {
            self.held_cut_logged = true;
            self.logs.push_fmt(
                LogLevel::Warn,
                LogSource::Host,
                format_args!(
                    "more than {MAX_OPTIONS} held core option values; the host keeps the first {MAX_OPTIONS} keys"
                ),
            );
        }
    }

    pub(crate) fn held_option_report(&self) -> Vec<OptionError> {
        self.options.held_report()
    }

    /// `SET_VARIABLES`: replaces the declared options and logs each entry
    /// that was skipped.
    pub(crate) fn declare_options(&mut self, entries: &[(&[u8], &[u8])]) {
        let skipped = self.options.declare(entries);
        self.log_skipped_options(&skipped);
    }

    /// `SET_CORE_OPTIONS` and `SET_CORE_OPTIONS_V2`, in any form: replaces
    /// the declared options and logs each entry that was skipped.
    pub(crate) fn declare_raw_options(&mut self, entries: &[RawOption<'_>]) {
        let skipped = self.options.declare_raw(entries);
        self.log_skipped_options(&skipped);
    }

    fn log_skipped_options(&mut self, skipped: &[(&[u8], &'static str)]) {
        for (key, reason) in skipped {
            self.logs.push_fmt(
                LogLevel::Warn,
                LogSource::Host,
                format_args!(
                    "core option {} skipped: {reason}",
                    String::from_utf8_lossy(key)
                ),
            );
        }
    }

    /// `GET_VARIABLE`: the current value of a declared option.
    pub(crate) fn option_value(&self, key: &[u8]) -> Option<&CStr> {
        self.options.value(key)
    }

    /// `GET_VARIABLE_UPDATE`: true once after a value changed.
    pub(crate) fn take_option_update(&mut self) -> bool {
        self.options.take_update()
    }

    pub(crate) fn input_descriptors(&self) -> &[InputDescriptor] {
        &self.descriptors
    }

    /// `SET_INPUT_DESCRIPTORS`: replaces the list with the first
    /// [`MAX_INPUT_DESCRIPTORS`] entries. `cut` says that the core gave more;
    /// that is logged once.
    pub(crate) fn set_input_descriptors(
        &mut self,
        cmd: u32,
        entries: &[RawDescriptor<'_>],
        cut: bool,
    ) {
        self.descriptors = entries
            .iter()
            .take(MAX_INPUT_DESCRIPTORS)
            .map(InputDescriptor::from_raw)
            .collect();
        if (cut || entries.len() > MAX_INPUT_DESCRIPTORS) && self.first_time(cmd) {
            self.logs.push_fmt(
                LogLevel::Warn,
                LogSource::Host,
                format_args!(
                    "the core declares more than {MAX_INPUT_DESCRIPTORS} input descriptors; the host keeps the first {MAX_INPUT_DESCRIPTORS}"
                ),
            );
        }
    }

    pub(crate) fn controllers(&self) -> &[ControllerType] {
        &self.controllers
    }

    /// `SET_CONTROLLER_INFO`: replaces the list. `cut` says that the core
    /// gave more ports or types than the host keeps; that is logged once.
    pub(crate) fn set_controllers(&mut self, cmd: u32, entries: &[RawController<'_>], cut: bool) {
        self.controllers = entries.iter().map(ControllerType::from_raw).collect();
        if cut && self.first_time(cmd) {
            self.logs.push_fmt(
                LogLevel::Warn,
                LogSource::Host,
                format_args!(
                    "the core declares more controller types than the host keeps; the host keeps {MAX_CONTROLLER_TYPES} for each of {MAX_CONTROLLER_PORTS} ports",
                    MAX_CONTROLLER_TYPES = crate::MAX_CONTROLLER_TYPES,
                    MAX_CONTROLLER_PORTS = crate::MAX_CONTROLLER_PORTS,
                ),
            );
        }
    }

    /// The device for `port` after the load: `wanted` when the core lists
    /// it for the port, else `RETRO_DEVICE_JOYPAD`. A wanted device that the
    /// core does not list is logged once.
    pub(crate) fn port_device(&mut self, port: u32, wanted: Option<u32>) -> u32 {
        let joypad = neptron_libretro_sys::RETRO_DEVICE_JOYPAD;
        let Some(id) = wanted else {
            return joypad;
        };
        if self
            .controllers
            .iter()
            .any(|c| c.port == port && c.id == id)
        {
            return id;
        }
        if self.first_time(UNLISTED_DEVICE_LOG) {
            self.logs.push_fmt(
                LogLevel::Warn,
                LogSource::Host,
                format_args!(
                    "the core lists no controller type {id} for port {port}; the port gets the joypad"
                ),
            );
        }
        joypad
    }

    pub(crate) fn content_overrides(&self) -> &[ContentOverride] {
        &self.overrides
    }

    pub(crate) fn set_game_info_ext(&mut self, info: *const retro_game_info_ext) {
        self.game_info_ext = info;
    }

    pub(crate) fn game_info_ext(&self) -> *const retro_game_info_ext {
        self.game_info_ext
    }

    /// `SET_CONTENT_INFO_OVERRIDE`: replaces the overrides with the given
    /// entries of `(extensions, need_fullpath)`.
    pub(crate) fn set_content_overrides(&mut self, entries: &[(&[u8], bool)]) {
        self.overrides = entries
            .iter()
            .flat_map(|&(extensions, need_fullpath)| overrides_of(extensions, need_fullpath))
            .collect();
    }

    /// `SET_DISK_CONTROL_INTERFACE` or its extended form: the callbacks
    /// replace any earlier ones.
    pub(crate) fn set_disc(&mut self, callbacks: DiscCallbacks) {
        self.disc = Some(callbacks);
    }

    pub(crate) fn disc(&self) -> Option<DiscCallbacks> {
        self.disc
    }

    pub(crate) fn system_dir(&self) -> &CStr {
        &self.system_dir
    }

    pub(crate) fn save_dir(&self) -> &CStr {
        &self.save_dir
    }

    /// Keeps the quirks of the core and returns the answer of the host.
    pub(crate) fn set_serialization_quirks(&mut self, core: u64) -> u64 {
        self.quirks = crate::SerializationQuirks::answer(core);
        self.quirks.0
    }

    pub(crate) fn serialization_quirks(&self) -> crate::SerializationQuirks {
        self.quirks
    }

    pub(crate) fn set_support_no_game(&mut self, supported: bool) {
        self.supports_no_game = supported;
    }

    pub(crate) fn set_pixel_format(&mut self, value: u32) -> bool {
        let Some(format) = pixel_format_from_core(value) else {
            self.push_event(Event::Refused(Refusal::PixelFormat { value }));
            return false;
        };
        if self.in_run && format != self.pixel_format {
            self.push_event(Event::PixelFormat(format));
        }
        self.pixel_format = format;
        true
    }

    /// `SET_ROTATION`: 0 to 3 quarter turns, counter-clockwise. A call in a
    /// frame is also an event of that frame.
    pub(crate) fn set_rotation(&mut self, value: u32) -> bool {
        let rotation = match value {
            0 => Rotation::R0,
            1 => Rotation::R90,
            2 => Rotation::R180,
            3 => Rotation::R270,
            _ => {
                self.push_event(Event::Refused(Refusal::Rotation { value }));
                return false;
            }
        };
        self.rotation = rotation;
        if self.in_run {
            self.push_event(Event::Rotation(rotation));
        }
        true
    }

    /// `SET_GEOMETRY`: a new base size and aspect inside the maximum.
    pub(crate) fn set_geometry(&mut self, cmd: u32, width: u32, height: u32, aspect: f32) -> bool {
        let Some(av) = self.av.as_mut() else {
            self.before_load(cmd);
            return true;
        };
        match av.geometry.resized(width, height, aspect) {
            Ok(geometry) => {
                av.geometry = geometry;
                self.push_event(Event::Geometry(geometry));
                true
            }
            Err(e) => {
                self.push_event(Event::Refused(Refusal::Geometry(e)));
                false
            }
        }
    }

    /// `SET_SYSTEM_AV_INFO`: new geometry and timing, with larger buffers
    /// when the maximum or the rate grew.
    pub(crate) fn set_av_info(&mut self, cmd: u32, raw: &CoreAvInfo) -> bool {
        if self.av.is_none() {
            self.before_load(cmd);
            return true;
        }
        let av = match raw.convert() {
            Ok(av) => av,
            Err(e) => {
                self.push_event(Event::Refused(Refusal::AvInfo(e)));
                return false;
            }
        };
        let grown = self
            .video
            .reserve_for(&av.geometry)
            .and_then(|()| self.audio.reserve_for(&av.timing));
        if let Err(bytes) = grown {
            self.push_event(Event::Refused(Refusal::OutOfMemory { bytes }));
            return false;
        }
        self.av = Some(av);
        self.push_event(Event::AvInfo(av));
        true
    }

    /// Places the AV info in force at `sequence`.
    pub(crate) fn mark_av(&mut self, sequence: u64) {
        self.av_sequence = self.av_sequence.max(sequence);
    }

    /// Places the geometry in force at `sequence`.
    pub(crate) fn mark_geometry(&mut self, sequence: u64) {
        self.geometry_sequence = self.geometry_sequence.max(sequence);
    }

    /// `SET_SYSTEM_AV_INFO` of another thread, made at `sequence`. A later
    /// whole AV info makes it stale: it is skipped. A later `SET_GEOMETRY`
    /// keeps its base size and aspect over the one of this call, inside the
    /// new maximum; the timing and the maximum of this call apply.
    pub(crate) fn foreign_av_info(&mut self, sequence: u64, raw: &CoreAvInfo) {
        if sequence < self.av_sequence {
            return;
        }
        let later_base = if sequence < self.geometry_sequence {
            self.av.map(|av| av.geometry)
        } else {
            None
        };
        if !self.set_av_info(RETRO_ENVIRONMENT_SET_SYSTEM_AV_INFO, raw) {
            return;
        }
        self.mark_av(sequence);
        if let Some(later) = later_base {
            self.keep_base(later);
        }
    }

    /// A new read of `retro_get_system_av_info`, taken at `sequence`, after
    /// a full event queue dropped a call. The timing and the maximum apply;
    /// the base size and the aspect in force stay when they fit the new
    /// maximum, since a dropped call may hold the last rate but the frame
    /// thread may have set a later size.
    pub(crate) fn resync_av_info(&mut self, sequence: u64, raw: &CoreAvInfo) {
        let current = self.av.map(|av| av.geometry);
        if !self.set_av_info(RETRO_ENVIRONMENT_SET_SYSTEM_AV_INFO, raw) {
            return;
        }
        self.mark_av(sequence);
        if let Some(current) = current {
            self.keep_base(current);
        }
    }

    /// `SET_GEOMETRY` of another thread, made at `sequence`. A later AV
    /// info or geometry makes it stale: it is skipped.
    pub(crate) fn foreign_geometry(&mut self, sequence: u64, width: u32, height: u32, aspect: f32) {
        if sequence < self.av_sequence.max(self.geometry_sequence) {
            return;
        }
        if self.set_geometry(RETRO_ENVIRONMENT_SET_GEOMETRY, width, height, aspect) {
            self.mark_geometry(sequence);
        }
    }

    /// Puts the base size and the aspect of `later` back, when they fit the
    /// maximum in force and differ from the ones in force.
    fn keep_base(&mut self, later: GameGeometry) {
        let Some(av) = self.av.as_mut() else {
            return;
        };
        let max = (av.geometry.max_width, av.geometry.max_height);
        if later.base_width > max.0 || later.base_height > max.1 {
            return;
        }
        let kept = GameGeometry {
            max_width: max.0,
            max_height: max.1,
            ..later
        };
        if kept == av.geometry {
            return;
        }
        av.geometry = kept;
        self.push_event(Event::Geometry(kept));
    }

    pub(crate) fn shutdown(&mut self) {
        self.push_event(Event::Shutdown);
    }

    pub(crate) fn message(&mut self, text: &[u8], frames: u32) {
        let mut cut = text.len().min(MESSAGE_MAX_BYTES);
        let text = loop {
            match std::str::from_utf8(text.get(..cut).unwrap_or_default()) {
                Ok(s) => break s.to_owned(),
                // Cut inside a character: step back to its start.
                Err(e) if e.error_len().is_none() => cut = e.valid_up_to(),
                Err(_) => {
                    break String::from_utf8_lossy(text.get(..cut).unwrap_or_default())
                        .into_owned();
                }
            }
        };
        self.push_event(Event::Message { text, frames });
    }

    /// A known call that the host does not support: `false`, logged once.
    pub(crate) fn refuse(&mut self, cmd: u32, reason: &str) -> bool {
        if self.first_time(cmd) {
            self.logs.push_fmt(
                LogLevel::Info,
                LogSource::Host,
                format_args!("environment call {cmd:#x} refused: {reason}"),
            );
        }
        false
    }

    /// A call that the host does not know: `false`, logged once.
    pub(crate) fn unknown(&mut self, cmd: u32) -> bool {
        if self.first_time(cmd) {
            self.logs.push_fmt(
                LogLevel::Warn,
                LogSource::Host,
                format_args!("unknown environment call {cmd:#x}"),
            );
        }
        false
    }

    pub(crate) fn input(&self, port: u32, device: u32, index: u32, id: u32) -> i16 {
        usize::try_from(port)
            .ok()
            .and_then(|p| self.pads.get(p))
            .map_or(0, |pad| pad.state(device, index, id))
    }

    /// A warning of the host about the core, such as a call that it
    /// refused outside its own calls.
    pub(crate) fn host_warning(&mut self, args: std::fmt::Arguments<'_>) {
        self.logs.push_fmt(LogLevel::Warn, LogSource::Host, args);
    }

    /// Adds the events and the log records that the queues of other
    /// threads dropped to the drop counts of the frame.
    pub(crate) fn count_dropped(&mut self, events: usize, log_records: usize) {
        self.dropped_events = self.dropped_events.saturating_add(events);
        self.logs.count_dropped(log_records);
    }

    pub(crate) fn core_log(&mut self, level: u32, text: &[u8]) {
        self.logs
            .push_bytes(LogLevel::from_core(level), LogSource::Core, text);
    }

    pub(crate) fn frame_plan(
        &self,
        width: u32,
        height: u32,
        pitch: usize,
    ) -> Result<FramePlan, FrameFault> {
        FramePlan::check(
            width,
            height,
            pitch,
            self.pixel_format,
            self.av.as_ref().map(|av| &av.geometry),
        )
    }

    pub(crate) fn video_mut(&mut self) -> &mut VideoBuffer {
        &mut self.video
    }

    pub(crate) fn audio_mut(&mut self) -> &mut AudioBuffer {
        &mut self.audio
    }

    fn before_load(&mut self, cmd: u32) {
        if self.first_time(cmd) {
            self.logs.push_fmt(
                LogLevel::Debug,
                LogSource::Host,
                format_args!(
                    "environment call {cmd:#x} before the AV info is read: ignored, the load reads it"
                ),
            );
        }
    }

    fn push_event(&mut self, event: Event) {
        if self.events.len() < EVENT_CAPACITY {
            self.events.push(event);
        } else {
            self.dropped_events = self.dropped_events.saturating_add(1);
        }
    }

    /// True the first time `cmd` comes here, for up to
    /// [`MAX_LOGGED_COMMANDS`] numbers.
    fn first_time(&mut self, cmd: u32) -> bool {
        if self.logged_commands.contains(&cmd) || self.logged_commands.len() >= MAX_LOGGED_COMMANDS
        {
            return false;
        }
        self.logged_commands.push(cmd);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::GeometryError;
    use crate::output::Video;

    fn state() -> State {
        State::new(c"/bios".to_owned(), c"/saves".to_owned())
    }

    const AV: CoreAvInfo = CoreAvInfo {
        base_width: 256,
        base_height: 224,
        max_width: 320,
        max_height: 240,
        aspect: 0.0,
        fps: 60.0,
        sample_rate: 48_000.0,
    };

    fn loaded() -> State {
        let mut s = state();
        s.set_loaded_av(AV.convert().unwrap()).unwrap();
        s
    }

    #[test]
    fn geometry_before_the_load_is_ignored_and_logged_once() {
        let mut s = state();
        s.begin_call();
        assert!(s.set_geometry(37, 320, 240, 0.0));
        assert!(s.set_geometry(37, 320, 240, 0.0));
        assert!(s.set_av_info(32, &AV));
        assert_eq!(s.av(), None);
        assert_eq!(s.logs().len(), 2, "one record per command");
        assert!(s.output().events.is_empty());
    }

    #[test]
    fn geometry_changes_become_events() {
        let mut s = loaded();
        s.begin_run();
        assert!(s.set_geometry(37, 320, 240, 4.0 / 3.0));
        assert!(!s.set_geometry(37, 321, 240, 0.0));
        let bigger = CoreAvInfo {
            max_width: 640,
            max_height: 480,
            base_width: 640,
            base_height: 480,
            fps: 50.0,
            ..AV
        };
        assert!(s.set_av_info(32, &bigger));
        let bad = CoreAvInfo {
            fps: f64::NAN,
            ..AV
        };
        assert!(!s.set_av_info(32, &bad));
        let geometry = GameGeometry {
            base_width: 320,
            base_height: 240,
            max_width: 320,
            max_height: 240,
            aspect_milli: 1333,
            aspect_from_core: true,
        };
        let out = s.output();
        assert_eq!(out.events.len(), 4);
        assert_eq!(out.events[0], Event::Geometry(geometry));
        assert!(matches!(
            out.events[1],
            Event::Refused(Refusal::Geometry(GeometryError::BaseOverMax { .. }))
        ));
        assert_eq!(out.events[2], Event::AvInfo(bigger.convert().unwrap()));
        assert!(matches!(
            out.events[3],
            Event::Refused(Refusal::AvInfo(GeometryError::FrameRate { .. }))
        ));
        assert_eq!(s.av(), Some(bigger.convert().unwrap()));
    }

    #[test]
    fn pixel_format_changes_in_a_run_are_events() {
        let mut s = loaded();
        assert!(s.set_pixel_format(1));
        assert_eq!(s.pixel_format(), PixelFormat::Xrgb8888);
        s.begin_run();
        assert!(s.set_pixel_format(1), "no change, no event");
        assert!(s.set_pixel_format(2));
        assert!(!s.set_pixel_format(9));
        assert_eq!(
            s.output().events,
            [
                Event::PixelFormat(PixelFormat::Rgb565),
                Event::Refused(Refusal::PixelFormat { value: 9 })
            ]
        );
        assert_eq!(s.pixel_format(), PixelFormat::Rgb565);
    }

    #[test]
    fn rotation_is_kept_and_a_call_in_a_frame_is_an_event() {
        let mut s = state();
        assert_eq!(s.rotation(), Rotation::R0);
        s.begin_outside_run();
        assert!(s.set_rotation(1), "during the load");
        assert_eq!(s.rotation(), Rotation::R90);
        assert!(!s.set_rotation(4));
        assert_eq!(
            s.rotation(),
            Rotation::R90,
            "a refused value changes nothing"
        );
        s.begin_run();
        assert!(s.set_rotation(2));
        assert!(s.set_rotation(3));
        assert!(s.set_rotation(0));
        assert!(!s.set_rotation(u32::MAX));
        assert_eq!(s.rotation(), Rotation::R0);
        assert_eq!(
            s.output().events,
            [
                Event::Refused(Refusal::Rotation { value: 4 }),
                Event::Rotation(Rotation::R180),
                Event::Rotation(Rotation::R270),
                Event::Rotation(Rotation::R0),
                Event::Refused(Refusal::Rotation { value: u32::MAX }),
            ]
        );
    }

    fn raw(id: u32, description: &[u8]) -> RawDescriptor<'_> {
        RawDescriptor {
            port: 1,
            device: 1,
            index: 0,
            id,
            description,
        }
    }

    #[test]
    fn input_descriptors_are_kept_and_cut_at_the_limit() {
        let mut s = state();
        s.begin_call();
        s.set_input_descriptors(11, &[raw(0, b"Coin"), raw(3, b"Bad \xFF")], false);
        assert_eq!(
            s.input_descriptors(),
            [
                InputDescriptor {
                    port: 1,
                    device: 1,
                    index: 0,
                    id: 0,
                    description: "Coin".to_owned()
                },
                InputDescriptor {
                    port: 1,
                    device: 1,
                    index: 0,
                    id: 3,
                    description: "Bad \u{FFFD}".to_owned()
                },
            ]
        );
        assert!(s.logs().is_empty());
        let many: Vec<_> = (0..MAX_INPUT_DESCRIPTORS as u32)
            .map(|id| raw(id, b"Button"))
            .collect();
        for _ in 0..2 {
            s.set_input_descriptors(11, &many, true);
        }
        assert_eq!(s.input_descriptors().len(), MAX_INPUT_DESCRIPTORS);
        assert_eq!(s.logs().len(), 1, "the cut is logged once");
        assert_eq!(s.logs()[0].level, LogLevel::Warn);
        s.set_input_descriptors(11, &[], false);
        assert!(
            s.input_descriptors().is_empty(),
            "a new list replaces the old"
        );
    }

    fn controller(port: u32, id: u32, description: &[u8]) -> RawController<'_> {
        RawController {
            port,
            id,
            description,
        }
    }

    #[test]
    fn controller_types_are_kept_and_a_cut_is_logged_once() {
        let mut s = state();
        s.begin_call();
        s.set_controllers(
            35,
            &[controller(0, 1, b"Pad"), controller(0, 261, b"DualShock")],
            false,
        );
        assert_eq!(
            s.controllers()[1],
            ControllerType {
                port: 0,
                id: 261,
                description: "DualShock".to_owned()
            }
        );
        assert!(s.logs().is_empty());
        for _ in 0..2 {
            s.set_controllers(35, &[controller(2, 1, b"Pad")], true);
        }
        assert_eq!(s.controllers().len(), 1, "a new list replaces the old");
        assert_eq!(s.logs().len(), 1);
        assert_eq!(s.logs()[0].level, LogLevel::Warn);
    }

    #[test]
    fn a_port_gets_the_wanted_device_only_when_the_core_lists_it() {
        let joypad = neptron_libretro_sys::RETRO_DEVICE_JOYPAD;
        let mut s = state();
        s.begin_call();
        s.set_controllers(
            35,
            &[controller(0, 261, b"DualShock"), controller(1, 1, b"Pad")],
            false,
        );
        assert_eq!(s.port_device(0, None), joypad);
        assert_eq!(s.port_device(0, Some(261)), 261);
        assert!(s.logs().is_empty());
        assert_eq!(s.port_device(1, Some(261)), joypad);
        assert_eq!(s.port_device(2, Some(261)), joypad);
        assert_eq!(s.logs().len(), 1, "one warning for the load");
        assert!(s.logs()[0].text.contains("261"), "{:?}", s.logs()[0]);
    }

    #[test]
    fn unknown_and_refused_calls_are_logged_once_each() {
        let mut s = loaded();
        s.begin_call();
        for _ in 0..3 {
            assert!(!s.unknown(0x24E54));
            assert!(!s.refuse(1, "memory maps are not used"));
        }
        let logs = s.logs();
        assert_eq!(logs.len(), 2);
        assert_eq!(logs[0].level, LogLevel::Warn);
        assert_eq!(logs[0].text, "unknown environment call 0x24e54");
        assert_eq!(logs[1].level, LogLevel::Info);
        assert_eq!(
            logs[1].text,
            "environment call 0x1 refused: memory maps are not used"
        );
    }

    #[test]
    fn logging_stops_after_the_command_limit() {
        let mut s = loaded();
        s.begin_call();
        for cmd in 0..(MAX_LOGGED_COMMANDS as u32 + 10) {
            s.unknown(1000 + cmd);
        }
        assert_eq!(s.logs().len(), MAX_LOGGED_COMMANDS);
    }

    #[test]
    fn events_beyond_the_capacity_are_counted() {
        let mut s = loaded();
        s.begin_run();
        for _ in 0..EVENT_CAPACITY + 2 {
            s.shutdown();
        }
        let out = s.output();
        assert_eq!(out.events.len(), EVENT_CAPACITY);
        assert_eq!(out.dropped.events, 2);
        s.end_run();
        s.begin_run();
        assert_eq!(s.output().dropped.events, 0);
    }

    #[test]
    fn messages_are_cut_at_a_character_boundary() {
        let mut s = loaded();
        s.begin_run();
        s.message(b"Saved", 180);
        let long = "é".repeat(MESSAGE_MAX_BYTES);
        let mut odd = vec![b'a'];
        odd.extend_from_slice(long.as_bytes());
        s.message(&odd, 1);
        s.message(b"bad \xFF byte", 2);
        let out = s.output();
        assert_eq!(
            out.events[0],
            Event::Message {
                text: "Saved".to_owned(),
                frames: 180
            }
        );
        let Event::Message { text, .. } = &out.events[1] else {
            panic!("not a message")
        };
        assert_eq!(text.len(), MESSAGE_MAX_BYTES - 1);
        assert_eq!(
            out.events[2],
            Event::Message {
                text: "bad \u{FFFD} byte".to_owned(),
                frames: 2
            }
        );
    }

    #[test]
    fn input_reads_the_pads_and_nothing_beyond() {
        let mut s = loaded();
        let pad = Pad {
            buttons: 1 << 3,
            ..Pad::default()
        };
        assert!(s.set_pad(1, pad));
        assert!(!s.set_pad(MAX_PORTS, pad));
        assert_eq!(s.input(1, 1, 0, 3), 1);
        assert_eq!(s.input(0, 1, 0, 3), 0);
        assert_eq!(s.input(MAX_PORTS as u32, 1, 0, 3), 0);
        assert_eq!(s.input(u32::MAX, 1, 0, 3), 0);
    }

    #[test]
    fn a_run_starts_empty() {
        let mut s = loaded();
        s.begin_run();
        s.audio_mut().push(&[1, 2]);
        s.video_mut().duplicate();
        s.begin_run();
        let out = s.output();
        assert!(out.audio.is_empty());
        assert_eq!(out.video, Video::Missing);
    }

    #[test]
    fn events_outside_a_frame_wait_for_the_next_frame() {
        let mut s = loaded();
        s.begin_outside_run();
        s.shutdown();
        s.begin_run();
        s.message(b"in the frame", 1);
        s.end_run();
        assert_eq!(s.output().events.len(), 2, "the load's event comes first");
        s.begin_outside_run();
        assert!(s.output().events.is_empty(), "delivered events go");
        s.shutdown();
        s.begin_run();
        s.end_run();
        assert_eq!(s.output().events, [Event::Shutdown]);
    }

    fn at(fps: f64, base: (u32, u32), max: (u32, u32)) -> CoreAvInfo {
        CoreAvInfo {
            base_width: base.0,
            base_height: base.1,
            max_width: max.0,
            max_height: max.1,
            fps,
            ..AV
        }
    }

    fn base(s: &State) -> (u16, u16) {
        let g = s.av().unwrap().geometry;
        (g.base_width, g.base_height)
    }

    #[test]
    fn an_av_info_older_than_a_whole_av_info_is_skipped() {
        let mut s = loaded();
        s.begin_run();
        s.mark_av(10);
        s.foreign_av_info(5, &at(50.0, (320, 240), (320, 240)));
        assert!(s.output().events.is_empty());
        assert_eq!(s.av().unwrap().timing.fps_mhz, 60_000);
        s.foreign_av_info(11, &at(50.0, (320, 240), (320, 240)));
        assert_eq!(
            s.av().unwrap().timing.fps_mhz,
            50_000,
            "a newer one applies"
        );
    }

    #[test]
    fn a_geometry_older_than_a_later_av_info_is_skipped() {
        let mut s = loaded();
        s.begin_run();
        s.mark_av(10);
        s.foreign_geometry(5, 320, 240, 0.0);
        assert!(s.output().events.is_empty());
        assert_eq!(base(&s), (256, 224));
    }

    #[test]
    fn a_geometry_older_than_a_later_geometry_is_skipped() {
        let mut s = loaded();
        s.begin_run();
        s.mark_geometry(10);
        s.foreign_geometry(5, 320, 240, 0.0);
        assert!(s.output().events.is_empty());
        assert_eq!(base(&s), (256, 224));
        s.foreign_geometry(11, 320, 240, 0.0);
        assert_eq!(base(&s), (320, 240), "a newer one applies");
    }

    #[test]
    fn an_older_av_info_keeps_a_later_base_that_fits() {
        let mut s = loaded();
        s.begin_run();
        s.mark_av(1);
        s.mark_geometry(10);
        s.foreign_av_info(5, &at(50.0, (320, 240), (640, 480)));
        assert_eq!(base(&s), (256, 224), "the later base stays");
        assert_eq!(s.av().unwrap().geometry.max_width, 640);
        assert_eq!(s.av().unwrap().timing.fps_mhz, 50_000);
        assert!(matches!(
            s.output().events,
            [Event::AvInfo(_), Event::Geometry(g)] if g.base_width == 256
        ));
    }

    #[test]
    fn an_older_av_info_keeps_its_base_when_the_later_one_does_not_fit() {
        let mut s = state();
        s.set_loaded_av(at(60.0, (320, 240), (320, 240)).convert().unwrap())
            .unwrap();
        s.begin_run();
        s.mark_geometry(10);
        s.foreign_av_info(5, &at(50.0, (200, 150), (256, 224)));
        assert_eq!(base(&s), (200, 150), "the base of the AV info stays");
        assert!(
            matches!(s.output().events, [Event::AvInfo(_)]),
            "no extra event"
        );
    }

    #[test]
    fn an_event_made_before_the_read_of_the_load_is_skipped() {
        let mut s = loaded();
        // The host takes the number of the read after `drain_load`; a core
        // thread placed its call between the two.
        let read_sequence = 7;
        s.mark_av(read_sequence);
        s.begin_run();
        s.foreign_av_info(6, &at(50.0, (320, 240), (320, 240)));
        s.foreign_geometry(6, 320, 240, 0.0);
        assert!(s.output().events.is_empty());
        assert_eq!(s.av().unwrap().timing.fps_mhz, 60_000);
    }

    #[test]
    fn a_resync_keeps_the_base_in_force() {
        let mut s = loaded();
        s.begin_run();
        s.resync_av_info(5, &at(50.0, (320, 240), (640, 480)));
        assert_eq!(base(&s), (256, 224));
        assert_eq!(s.av().unwrap().geometry.max_width, 640);
        assert_eq!(s.av().unwrap().timing.fps_mhz, 50_000);
        s.foreign_av_info(4, &at(30.0, (320, 240), (640, 480)));
        assert_eq!(
            s.av().unwrap().timing.fps_mhz,
            50_000,
            "an event older than the read is skipped"
        );
    }
}
