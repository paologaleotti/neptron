//! The state of a loaded test core and what it does in one frame.
//!
//! `Core::step` decides everything a `retro_run` does and returns it as a
//! [`Step`]. The FFI layer then makes the calls into the frontend. The step
//! owns the frame and audio buffers while the frontend reads them, and
//! [`Core::finish`] takes them back, so the core allocates no buffer after
//! load.

#![forbid(unsafe_code)]

use std::cell::Cell;
use std::mem;

use crate::audio::{frames_after, max_frames_per_run, sample};
use crate::frame::{render, render_shape};
use crate::script::{
    Action, AudioMode, AvInfo, Geometry, LogLevel, Pattern, PixelFormat, Script, Size,
};

/// The byte that fills the frame buffer at load. The bytes of a row beyond
/// the frame width keep it until a wider frame covers them.
pub const PADDING_BYTE: u8 = 0xA5;

/// The command number of the `unknown_env` event. It is in the range that
/// libretro.h reserves for private use, so no frontend knows it.
pub const UNKNOWN_ENVIRONMENT_COMMAND: u32 =
    neptron_libretro_sys::RETRO_ENVIRONMENT_PRIVATE | 0x4E54;

/// A call that the core makes into the frontend environment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// `RETRO_ENVIRONMENT_SET_GEOMETRY`
    Geometry {
        /// The new geometry.
        geometry: Geometry,
        /// The maximum size in force. The frontend ignores it, but the
        /// struct carries it.
        max: Size,
    },
    /// `RETRO_ENVIRONMENT_SET_SYSTEM_AV_INFO`
    AvInfo(AvInfo),
    /// `RETRO_ENVIRONMENT_SHUTDOWN`
    Shutdown,
    /// [`UNKNOWN_ENVIRONMENT_COMMAND`], with null data.
    UnknownEnv,
    /// `RETRO_ENVIRONMENT_GET_VARIABLE`. The answer code goes to the save
    /// RAM byte at `offset`.
    GetVariable {
        /// The index of the option, as `option` numbers them.
        option: usize,
        /// The save RAM offset in bytes.
        offset: u32,
    },
    /// `RETRO_ENVIRONMENT_SET_ROTATION` with this value.
    Rotation(u32),
    /// A line of the log interface, with the text at index `text` of
    /// [`Step::texts`].
    Log {
        /// The level.
        level: LogLevel,
        /// The index of the text.
        text: usize,
    },
    /// `RETRO_ENVIRONMENT_SET_MESSAGE`, with the text at index `text` of
    /// [`Step::texts`].
    Message {
        /// The frames the frontend shows it.
        frames: u32,
        /// The index of the text.
        text: usize,
    },
}

/// What the core sends to `video_refresh` in one frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Video {
    /// The visible part of [`Step::frame_buffer`].
    Frame {
        /// The frame size.
        size: Size,
        /// Bytes from one row to the next.
        pitch: usize,
    },
    /// No data: the frontend shows the previous frame again.
    Dupe {
        /// The size of the previous frame.
        size: Size,
        /// Bytes from one row to the next.
        pitch: usize,
    },
    /// No call at all: a `hw_none` action, or a call of `retro_run` from
    /// inside a frontend callback, because the buffers are then in use.
    Nothing,
    /// A GL core draws the card of [`gl_card`](crate::gl_card) and sends
    /// `RETRO_HW_FRAME_BUFFER_VALID`.
    Hardware {
        /// The frame size.
        size: Size,
        /// The card goes into framebuffer 0 (`hw_fbo0`), not into the
        /// framebuffer of the frontend.
        framebuffer_zero: bool,
        /// After the card the core leaves its GL state dirty (`hw_dirty`).
        dirty: bool,
        /// The turn at load, which the card takes, as the shape card does.
        rotation: u32,
        /// The core draws with line 0 at the bottom.
        bottom_left: bool,
    },
}

/// Everything one `retro_run` does, in this order: the requests, the video,
/// the audio.
#[derive(Debug)]
pub struct Step {
    /// The frame number of this step.
    pub frame: u64,
    /// The joypad buttons that the frame shows.
    pub buttons: u16,
    /// Environment calls, in order.
    pub requests: Vec<Request>,
    /// The texts of the log and message requests: a copy of the script
    /// texts of this frame, so the frontend calls need no lock.
    pub texts: Vec<String>,
    /// The video call.
    pub video: Video,
    /// The frame buffer.
    pub frame_buffer: Vec<u8>,
    /// How the audio goes out.
    pub audio_mode: AudioMode,
    /// Interleaved stereo samples. Only the first `audio_frames` frames count.
    pub audio_buffer: Vec<i16>,
    /// Stereo frames to send.
    pub audio_frames: usize,
}

impl Step {
    /// The interleaved stereo samples to send.
    pub fn audio(&self) -> &[i16] {
        let len = self.audio_frames.saturating_mul(2);
        self.audio_buffer.get(..len).unwrap_or_default()
    }
}

/// The save RAM of the core.
///
/// The frontend reads and writes it through a raw pointer between calls into
/// the core. The bytes are `Cell`s, so the core changes them through a shared
/// reference only and never asserts unique access that the pointer would
/// break.
#[derive(Debug)]
pub struct SaveRam(Vec<Cell<u8>>);

impl SaveRam {
    /// Size in bytes.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// True when there is no save RAM.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Writes one byte. Returns false when `offset` is outside.
    pub fn write(&self, offset: usize, value: u8) -> bool {
        self.0.get(offset).map(|cell| cell.set(value)).is_some()
    }

    /// A copy of the bytes.
    pub fn to_vec(&self) -> Vec<u8> {
        self.0.iter().map(Cell::get).collect()
    }

    /// A pointer to the first byte for the frontend, or null when empty. It
    /// stays valid while the `SaveRam` lives, because the vector never grows.
    /// It comes from a shared reference: the bytes are `Cell`s, so writes
    /// through it are allowed, and taking it again does not invalidate a
    /// pointer handed out before.
    pub fn as_ptr(&self) -> *mut u8 {
        if self.0.is_empty() {
            std::ptr::null_mut()
        } else {
            self.0.as_ptr().cast_mut().cast()
        }
    }
}

/// A loaded test core.
#[derive(Debug)]
pub struct Core {
    script: Script,
    can_dupe: bool,
    frame: u64,
    next_event: usize,
    av: AvInfo,
    size: Size,
    timing_start_frame: u64,
    next_sample: u64,
    last_frame_size: Option<Size>,
    announce_av: bool,
    pitch: usize,
    frame_buffer: Vec<u8>,
    audio_buffer: Vec<i16>,
    requests: Vec<Request>,
    save_ram: SaveRam,
    /// The internal resolution that the core draws at.
    scale: u32,
    /// A new internal resolution and the frame in which the core read it:
    /// the core sends that frame at the old size, as a GL core finishes
    /// the frame it drew, and draws at the new one from the next frame.
    pending_scale: Option<(u32, u64)>,
}

impl Core {
    /// True when the script asks the core to report what it reads on
    /// port 0 (`controllers`).
    pub fn reports_input(&self) -> bool {
        self.script.controllers
    }

    /// True when the script asks the core for the version 2 options and
    /// the report of their values (`options_v2`).
    pub fn reports_options(&self) -> bool {
        self.script.options_v2
    }

    /// Makes the core for a script and allocates every buffer. `can_dupe` is
    /// the answer of the frontend to `GET_CAN_DUPE`.
    pub fn new(script: Script, can_dupe: bool) -> Self {
        let buffer = script.buffer_size();
        let pitch = to_usize(buffer.width) * script.pixel_format.bytes_per_pixel();
        let frame_buffer = vec![PADDING_BYTE; pitch * to_usize(buffer.height)];
        let audio_frames = script
            .events
            .iter()
            .filter_map(|e| match e.action {
                Action::AvInfo(av) => Some(av.timing),
                _ => None,
            })
            .chain([script.av.timing])
            .map(max_frames_per_run)
            .max()
            .unwrap_or(0);
        let requests = Vec::with_capacity(script.events.len() + 1);
        let save_ram = SaveRam(vec![Cell::new(0); to_usize(script.save_ram_bytes)]);
        Self {
            can_dupe,
            frame: 0,
            next_event: 0,
            av: script.av,
            size: script.av.geometry.size,
            timing_start_frame: 0,
            next_sample: 0,
            last_frame_size: None,
            announce_av: false,
            pitch,
            frame_buffer,
            audio_buffer: vec![0; audio_frames * 2],
            requests,
            save_ram,
            script,
            scale: 1,
            pending_scale: None,
        }
    }

    /// The core with a script already [`Script::scaled`] by `k`.
    pub fn at_scale(mut self, k: u32) -> Self {
        self.scale = k.max(1);
        self
    }

    /// True when the core reads its internal resolution after each
    /// `GET_VARIABLE_UPDATE` (`scale_live`).
    pub fn reads_scale_live(&self) -> bool {
        self.script.scale_live
    }

    /// The internal resolution `k` that the core read in this frame. The
    /// core sends this frame at the old size and announces the sizes of
    /// `k` with `SET_SYSTEM_AV_INFO` in the next frame, which it draws at
    /// `k`.
    pub fn set_scale(&mut self, k: u32) {
        let k = k.max(1);
        self.pending_scale = (k != self.scale).then_some((k, self.frame));
    }

    /// The pixel format of the script.
    pub fn pixel_format(&self) -> PixelFormat {
        self.script.pixel_format
    }

    /// Geometry, maximum size and timing as the core reports them now.
    pub fn av(&self) -> AvInfo {
        self.av
    }

    /// The number of the next frame.
    pub fn frame(&self) -> u64 {
        self.frame
    }

    /// The save RAM.
    pub fn save_ram(&self) -> &SaveRam {
        &self.save_ram
    }

    /// Runs the script for one frame with the buttons the core read, and
    /// returns what the FFI layer must send. Hand the step back with
    /// [`Core::finish`].
    pub fn step(&mut self, buttons: u16) -> Step {
        let mut requests = mem::take(&mut self.requests);
        requests.clear();
        if mem::take(&mut self.announce_av) {
            requests.push(Request::AvInfo(self.av));
        }
        self.apply_scale(&mut requests);
        let mut texts = Vec::new();
        let flags = self.run_events(&mut requests, &mut texts);
        let mut frame_buffer = mem::take(&mut self.frame_buffer);
        let video = if self.script.hw_render.is_some() {
            self.hardware_video(flags)
        } else {
            self.video(&mut frame_buffer, buttons, flags.dupe)
        };
        let mut audio_buffer = mem::take(&mut self.audio_buffer);
        let audio_frames = self.audio(&mut audio_buffer);
        let step = Step {
            frame: self.frame,
            buttons,
            requests,
            texts,
            video,
            frame_buffer,
            audio_mode: self.script.audio,
            audio_buffer,
            audio_frames,
        };
        self.frame = self.frame.saturating_add(1);
        step
    }

    /// Takes the buffers of a step back.
    pub fn finish(&mut self, step: Step) {
        if self.frame_buffer.is_empty() {
            self.frame_buffer = step.frame_buffer;
        }
        if self.audio_buffer.is_empty() {
            self.audio_buffer = step.audio_buffer;
        }
        if self.requests.capacity() == 0 {
            self.requests = step.requests;
        }
    }

    /// The size of a state: 0 for a script with no `states` line.
    pub fn state_size(&self) -> usize {
        if self.script.states {
            STATE_FIXED_BYTES + self.save_ram.len()
        } else {
            0
        }
    }

    /// Writes the state into `out`, which must have [`Core::state_size`]
    /// bytes. The state holds every value that changes a later frame, its
    /// sound or its requests: the frame number, the next event, the AV
    /// info, the frame size, the audio clock, the last frame size, a
    /// pending AV announce and the save RAM.
    pub fn save_state(&self, out: &mut [u8]) -> bool {
        if self.state_size() == 0 || out.len() != self.state_size() {
            return false;
        }
        let mut w = Vec::with_capacity(out.len());
        w.extend_from_slice(&STATE_MAGIC);
        w.extend_from_slice(&self.frame.to_le_bytes());
        w.extend_from_slice(&(self.next_event as u64).to_le_bytes());
        for v in av_words(self.av) {
            w.extend_from_slice(&v.to_le_bytes());
        }
        w.extend_from_slice(&self.size.width.to_le_bytes());
        w.extend_from_slice(&self.size.height.to_le_bytes());
        w.extend_from_slice(&self.timing_start_frame.to_le_bytes());
        w.extend_from_slice(&self.next_sample.to_le_bytes());
        let last = self.last_frame_size.unwrap_or(Size {
            width: 0,
            height: 0,
        });
        w.push(u8::from(self.last_frame_size.is_some()));
        w.extend_from_slice(&last.width.to_le_bytes());
        w.extend_from_slice(&last.height.to_le_bytes());
        w.push(u8::from(self.announce_av));
        w.extend(self.save_ram.to_vec());
        if w.len() != out.len() {
            return false;
        }
        out.copy_from_slice(&w);
        true
    }

    /// Takes a state that [`Core::save_state`] wrote. A state of another
    /// size, with a wrong magic, with a size the script cannot have, or
    /// with an event index past the script is refused, and the core does
    /// not change.
    pub fn load_state(&mut self, data: &[u8]) -> bool {
        if self.state_size() == 0 || data.len() != self.state_size() {
            return false;
        }
        let mut r = StateReader { data, at: 0 };
        if r.take(STATE_MAGIC.len()) != Some(&STATE_MAGIC[..]) {
            return false;
        }
        let Some(frame) = r.u64() else { return false };
        let Some(next_event) = r.u64().and_then(|n| usize::try_from(n).ok()) else {
            return false;
        };
        let mut words = [0u32; 7];
        for word in &mut words {
            let Some(v) = r.u32() else { return false };
            *word = v;
        }
        let av = av_of(words);
        let (Some(width), Some(height)) = (r.u32(), r.u32()) else {
            return false;
        };
        let (Some(timing_start_frame), Some(next_sample)) = (r.u64(), r.u64()) else {
            return false;
        };
        let (Some(has_last), Some(last_w), Some(last_h), Some(announce)) =
            (r.u8(), r.u32(), r.u32(), r.u8())
        else {
            return false;
        };
        let size = Size { width, height };
        let buffer = self.script.buffer_size();
        if next_event > self.script.events.len()
            || !size.fits(buffer)
            || !av.max.fits(buffer)
            || has_last > 1
            || announce > 1
            || av.timing.fps_mhz == 0
        {
            return false;
        }
        let ram = data.get(r.at..).unwrap_or_default();
        if ram.len() != self.save_ram.len() {
            return false;
        }
        self.frame = frame;
        self.next_event = next_event;
        self.av = av;
        self.size = size;
        self.timing_start_frame = timing_start_frame;
        self.next_sample = next_sample;
        self.last_frame_size = (has_last == 1).then_some(Size {
            width: last_w,
            height: last_h,
        });
        self.announce_av = announce == 1;
        for (offset, byte) in ram.iter().enumerate() {
            self.save_ram.write(offset, *byte);
        }
        true
    }

    /// Starts the script again at frame 0. The save RAM stays. If the
    /// geometry or timing differ from the load values, the next step sends
    /// the load values with `SET_SYSTEM_AV_INFO`.
    pub fn reset(&mut self) {
        self.frame = 0;
        self.next_event = 0;
        self.timing_start_frame = 0;
        self.next_sample = 0;
        self.last_frame_size = None;
        self.size = self.script.av.geometry.size;
        if self.av != self.script.av {
            self.av = self.script.av;
            self.announce_av = true;
        }
    }

    /// Takes a new internal resolution read in an earlier frame: every
    /// size of the script and the reported sizes at the new scale, and an
    /// AV announce. It allocates, as a core that rebuilds its buffers.
    fn apply_scale(&mut self, requests: &mut Vec<Request>) {
        let Some((k, read_at)) = self.pending_scale else {
            return;
        };
        if self.frame <= read_at {
            return;
        }
        self.pending_scale = None;
        let from = self.scale;
        let resize = |size: Size| Size {
            width: size.width / from * k,
            height: size.height / from * k,
        };
        self.script = self.script.clone().rescaled(from, k);
        self.av.geometry.size = resize(self.av.geometry.size);
        self.av.max = resize(self.av.max);
        self.size = resize(self.size);
        self.scale = k;
        requests.push(Request::AvInfo(self.av));
    }

    /// Applies the events of this frame and returns the video actions
    /// among them.
    fn run_events(&mut self, requests: &mut Vec<Request>, texts: &mut Vec<String>) -> Flags {
        let mut flags = Flags::default();
        while let Some(event) = self.script.events.get(self.next_event)
            && event.frame == self.frame
        {
            match event.action {
                Action::Geometry(g) => {
                    self.av.geometry = g;
                    self.size = g.size;
                    requests.push(Request::Geometry {
                        geometry: g,
                        max: self.av.max,
                    });
                }
                Action::AvInfo(av) => {
                    self.av = av;
                    self.size = av.geometry.size;
                    self.timing_start_frame = self.frame;
                    requests.push(Request::AvInfo(av));
                }
                Action::Size(size) => self.size = size,
                Action::Dupe => flags.dupe = true,
                Action::HwNull => flags.null = true,
                Action::HwNone => flags.none = true,
                Action::HwDirty => flags.dirty = true,
                Action::HwFbo0 => flags.framebuffer_zero = true,
                Action::SramWrite { offset, value } => {
                    // The parser checks the offset against the save RAM size.
                    self.save_ram.write(to_usize(offset), value);
                }
                Action::Shutdown => requests.push(Request::Shutdown),
                Action::UnknownEnv => requests.push(Request::UnknownEnv),
                Action::GetVariable { option, offset } => {
                    requests.push(Request::GetVariable { option, offset });
                }
                Action::Rotation(value) => requests.push(Request::Rotation(value)),
                Action::Log { level, text } => {
                    texts.push(self.script.texts.get(text).cloned().unwrap_or_default());
                    requests.push(Request::Log {
                        level,
                        text: texts.len() - 1,
                    });
                }
                Action::Message { frames, text } => {
                    texts.push(self.script.texts.get(text).cloned().unwrap_or_default());
                    requests.push(Request::Message {
                        frames,
                        text: texts.len() - 1,
                    });
                }
            }
            self.next_event += 1;
        }
        flags
    }

    /// The video of a GL core: the card, or `NULL` for `hw_null` and for a
    /// `dupe` that the frontend allows, or no call for `hw_none`.
    fn hardware_video(&mut self, flags: Flags) -> Video {
        if flags.none {
            return Video::Nothing;
        }
        if flags.null || (flags.dupe && self.can_dupe && self.last_frame_size.is_some()) {
            return Video::Dupe {
                size: self.last_frame_size.unwrap_or(self.size),
                pitch: 0,
            };
        }
        self.last_frame_size = Some(self.size);
        Video::Hardware {
            size: self.size,
            framebuffer_zero: flags.framebuffer_zero,
            dirty: flags.dirty,
            rotation: self.script.rotation.unwrap_or(0),
            bottom_left: self.script.hw_render.is_some_and(|h| h.bottom_left),
        }
    }

    fn video(&mut self, buffer: &mut [u8], buttons: u16, dupe: bool) -> Video {
        if dupe && let Some(size) = self.last_frame_size {
            if self.can_dupe {
                return Video::Dupe {
                    size,
                    pitch: self.pitch,
                };
            }
            // The frontend cannot show a frame again: send the last one again.
            return Video::Frame {
                size,
                pitch: self.pitch,
            };
        }
        let format = self.script.pixel_format;
        let drawn = match self.script.pattern {
            Pattern::Noise => render(buffer, self.pitch, self.size, format, self.frame, buttons),
            // The card follows the turn at load: a later `rotation` action
            // leaves the frames as the board draws them.
            Pattern::Shape => render_shape(
                buffer,
                self.pitch,
                self.size,
                format,
                self.av.geometry.aspect_milli,
                self.script.rotation.unwrap_or(0),
            ),
        };
        match drawn {
            Some(()) => {
                self.last_frame_size = Some(self.size);
                Video::Frame {
                    size: self.size,
                    pitch: self.pitch,
                }
            }
            None => Video::Nothing,
        }
    }

    fn audio(&mut self, buffer: &mut [i16]) -> usize {
        if self.script.audio == AudioMode::Off {
            return 0;
        }
        let n = self.frame.saturating_sub(self.timing_start_frame);
        let due = frames_after(n.saturating_add(1), self.av.timing)
            .saturating_sub(frames_after(n, self.av.timing));
        let mut count: u64 = 0;
        for out in buffer.chunks_exact_mut(2).take(to_usize_u64(due)) {
            out.copy_from_slice(&sample(self.next_sample.wrapping_add(count)));
            count += 1;
        }
        self.next_sample = self.next_sample.wrapping_add(count);
        to_usize_u64(count)
    }
}

/// The first bytes of a state of the test core.
const STATE_MAGIC: [u8; 8] = *b"NTCSTAT1";
/// The bytes of a state before the save RAM: the magic, the frame, the
/// next event, seven AV words, the size, the audio clock, the last frame
/// size with its flag, and the announce flag.
const STATE_FIXED_BYTES: usize = 8 + 8 + 8 + 7 * 4 + 8 + 8 + 8 + 1 + 8 + 1;

fn av_words(av: AvInfo) -> [u32; 7] {
    [
        av.geometry.size.width,
        av.geometry.size.height,
        av.geometry.aspect_milli,
        av.max.width,
        av.max.height,
        av.timing.fps_mhz,
        av.timing.sample_rate_hz,
    ]
}

fn av_of(w: [u32; 7]) -> AvInfo {
    AvInfo {
        geometry: Geometry {
            size: Size {
                width: w[0],
                height: w[1],
            },
            aspect_milli: w[2],
        },
        max: Size {
            width: w[3],
            height: w[4],
        },
        timing: crate::script::Timing {
            fps_mhz: w[5],
            sample_rate_hz: w[6],
        },
    }
}

/// A bounded little-endian reader of a state.
struct StateReader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> StateReader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let out = self.data.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(out)
    }

    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }

    fn u32(&mut self) -> Option<u32> {
        self.take(4)?.try_into().ok().map(u32::from_le_bytes)
    }

    fn u64(&mut self) -> Option<u64> {
        self.take(8)?.try_into().ok().map(u64::from_le_bytes)
    }
}

/// The video actions of one frame.
#[derive(Debug, Clone, Copy, Default)]
struct Flags {
    dupe: bool,
    null: bool,
    none: bool,
    dirty: bool,
    framebuffer_zero: bool,
}

fn to_usize(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

fn to_usize_u64(value: u64) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::{expected_hash, hash};

    fn core(body: &str) -> Core {
        Core::new(
            Script::parse(&format!("neptron-testcore 1\n{body}")).unwrap(),
            true,
        )
    }

    #[test]
    fn log_and_message_events_carry_their_texts() {
        let mut core = Core::new(
            Script::parse("neptron-testcore 3\nat 1 log warn slow\nat 1 message 30 hello\n")
                .unwrap(),
            true,
        );
        assert!(run(&mut core, 0).requests.is_empty());
        let step = run(&mut core, 0);
        assert_eq!(
            step.requests,
            [
                Request::Log {
                    level: LogLevel::Warn,
                    text: 0
                },
                Request::Message {
                    frames: 30,
                    text: 1
                }
            ]
        );
        assert_eq!(step.texts, ["slow", "hello"]);
    }

    fn run(core: &mut Core, buttons: u16) -> Step {
        let step = core.step(buttons);
        let copy = Step {
            frame: step.frame,
            buttons: step.buttons,
            requests: step.requests.clone(),
            texts: step.texts.clone(),
            video: step.video,
            frame_buffer: step.frame_buffer.clone(),
            audio_mode: step.audio_mode,
            audio_buffer: step.audio_buffer.clone(),
            audio_frames: step.audio_frames,
        };
        core.finish(step);
        copy
    }

    fn frame_hash(step: &Step, format: PixelFormat) -> Option<u64> {
        match step.video {
            Video::Frame { size, pitch } => hash(&step.frame_buffer, pitch, size, format),
            _ => None,
        }
    }

    const QVGA: Size = Size {
        width: 320,
        height: 240,
    };

    #[test]
    fn frames_have_the_expected_hash() {
        let mut c = core("max_size 400 240\n");
        for (frame, buttons) in [(0, 0), (1, 0b1001), (2, 0xFFFF)] {
            let step = run(&mut c, buttons);
            assert_eq!(step.frame, frame);
            assert_eq!(
                step.video,
                Video::Frame {
                    size: QVGA,
                    pitch: 1600
                }
            );
            assert_eq!(
                frame_hash(&step, PixelFormat::Xrgb8888),
                expected_hash(QVGA, PixelFormat::Xrgb8888, frame, buttons)
            );
        }
        assert_eq!(c.frame(), 3);
    }

    /// A core with `scale_live` sends the frame in which it reads a new
    /// scale at the old size, then announces the new sizes and draws at
    /// them; a read of the scale in use changes nothing.
    #[test]
    fn a_live_scale_takes_effect_in_the_frame_after_the_read() {
        let script = Script::parse(
            "neptron-testcore 10\nhw_render gles2 2 0\nmax_size 640 480\nscale_live\n",
        )
        .unwrap();
        let mut c = Core::new(script.scaled(1), true).at_scale(1);
        assert!(c.reads_scale_live());
        let size = |step: &Step| match step.video {
            Video::Hardware { size, .. } => size,
            _ => Size {
                width: 0,
                height: 0,
            },
        };
        let first = run(&mut c, 0);
        assert_eq!(size(&first), QVGA);
        c.set_scale(3);
        let read = run(&mut c, 0);
        assert_eq!(size(&read), QVGA, "the frame of the read keeps its size");
        assert!(read.requests.is_empty());
        let next = run(&mut c, 0);
        let tripled = Size {
            width: 960,
            height: 720,
        };
        assert_eq!(size(&next), tripled);
        let announced = next.requests.iter().find_map(|r| match r {
            Request::AvInfo(av) => Some((av.geometry.size, av.max)),
            _ => None,
        });
        assert_eq!(
            announced,
            Some((
                tripled,
                Size {
                    width: 1_920,
                    height: 1_440
                }
            ))
        );
        c.set_scale(3);
        assert!(run(&mut c, 0).requests.is_empty(), "the same scale");
        c.set_scale(1);
        let _ = run(&mut c, 0);
        assert_eq!(size(&run(&mut c, 0)), QVGA);
    }

    #[test]
    fn a_gl_core_sends_hardware_frames_and_its_actions() {
        let mut c = Core::new(
            Script::parse(
                "neptron-testcore 5\nhw_render gles2 2 0 bottom_left\nrotation 1\n\
                 at 0 hw_null\nat 1 hw_none\nat 2 hw_dirty\nat 3 hw_fbo0\nat 4 dupe\n",
            )
            .unwrap(),
            true,
        );
        let card = |framebuffer_zero, dirty| Video::Hardware {
            size: QVGA,
            framebuffer_zero,
            dirty,
            rotation: 1,
            bottom_left: true,
        };
        let null = Video::Dupe {
            size: QVGA,
            pitch: 0,
        };
        assert_eq!(run(&mut c, 0).video, null, "NULL before any frame");
        assert_eq!(run(&mut c, 0).video, Video::Nothing);
        assert_eq!(run(&mut c, 0).video, card(false, true));
        assert_eq!(run(&mut c, 0).video, card(true, false));
        assert_eq!(run(&mut c, 0).video, null, "a dupe after a frame");
        assert_eq!(run(&mut c, 0).video, card(false, false));
    }

    #[test]
    fn the_shape_pattern_sends_the_card_at_the_turn_at_load() {
        let mut c = Core::new(
            Script::parse(
                "neptron-testcore 4\npattern shape\ngeometry 320 240 750\nrotation 1\nat 1 rotation 3\n",
            )
            .unwrap(),
            true,
        );
        let format = PixelFormat::Xrgb8888;
        let mut card = vec![0; 1280 * 240];
        crate::frame::render_shape(&mut card, 1280, QVGA, format, 750, 1).unwrap();
        let want = hash(&card, 1280, QVGA, format);
        for buttons in [0, 0xFFFF] {
            assert_eq!(frame_hash(&run(&mut c, buttons), format), want);
        }
    }

    #[test]
    fn geometry_events_make_requests_and_resize() {
        let mut c = core(
            "geometry 256 224 0\nmax_size 320 240\n\
             at 1 geometry 320 240 1333\n\
             at 2 size 256 240\n\
             at 3 av_info 640 480 0 640 480 50000 48000\nat 3 shutdown\n",
        );
        let s0 = run(&mut c, 0);
        assert!(s0.requests.is_empty());
        let s1 = run(&mut c, 0);
        let g = Geometry {
            size: QVGA,
            aspect_milli: 1333,
        };
        assert_eq!(
            s1.requests,
            [Request::Geometry {
                geometry: g,
                max: QVGA
            }]
        );
        assert!(matches!(s1.video, Video::Frame { size: QVGA, .. }));
        assert_eq!(c.av().geometry, g);
        let s2 = run(&mut c, 0);
        assert!(
            s2.requests.is_empty(),
            "a size change tells the frontend nothing"
        );
        assert!(matches!(
            s2.video,
            Video::Frame {
                size: Size {
                    width: 256,
                    height: 240
                },
                ..
            }
        ));
        let s3 = run(&mut c, 0);
        let av = c.av();
        assert_eq!(s3.requests, [Request::AvInfo(av), Request::Shutdown]);
        assert_eq!(av.timing.fps_mhz, 50_000);
        assert!(matches!(
            s3.video,
            Video::Frame {
                size: Size {
                    width: 640,
                    height: 480
                },
                pitch: 2560
            }
        ));
        assert_eq!(
            frame_hash(&s3, PixelFormat::Xrgb8888),
            expected_hash(av.geometry.size, PixelFormat::Xrgb8888, 3, 0)
        );
    }

    #[test]
    fn dupe_sends_no_data_or_the_last_frame() {
        let mut c = core("at 0 dupe\nat 2 dupe\n");
        assert_eq!(
            run(&mut c, 0).video,
            Video::Frame {
                size: QVGA,
                pitch: 1280
            },
            "nothing to repeat yet"
        );
        assert!(matches!(run(&mut c, 0).video, Video::Frame { .. }));
        assert_eq!(
            run(&mut c, 0).video,
            Video::Dupe {
                size: QVGA,
                pitch: 1280
            }
        );

        let mut no_dupe = Core::new(
            Script::parse("neptron-testcore 1\nat 1 dupe\n").unwrap(),
            false,
        );
        let first = run(&mut no_dupe, 7);
        let second = run(&mut no_dupe, 0);
        assert_eq!(second.video, first.video);
        assert_eq!(
            frame_hash(&second, PixelFormat::Xrgb8888),
            expected_hash(QVGA, PixelFormat::Xrgb8888, 0, 7),
            "the frontend gets frame 0 again"
        );
    }

    #[test]
    fn audio_follows_the_rate_and_the_pattern() {
        let mut c = core(
            "timing 59940 44100\n\
             at 2 av_info 320 240 0 320 240 50000 48000\n",
        );
        let a = run(&mut c, 0);
        assert_eq!(a.audio_frames, 735);
        assert_eq!(&a.audio()[..4], [0, 0, 1, -1]);
        let b = run(&mut c, 0);
        assert_eq!(b.audio_frames, 736);
        assert_eq!(b.audio()[..2], sample(735));
        let c2 = run(&mut c, 0);
        assert_eq!(c2.audio_frames, 960, "the new rate starts at the event");
        assert_eq!(c2.audio()[..2], sample(735 + 736));
    }

    #[test]
    fn audio_off_sends_nothing() {
        let mut c = core("audio off\n");
        let s = run(&mut c, 0);
        assert_eq!(s.audio_frames, 0);
        assert!(s.audio().is_empty());
        assert_eq!(s.audio_mode, AudioMode::Off);
    }

    #[test]
    fn audio_buffer_fits_the_fastest_rate() {
        let c = core("timing 60000 22050\nat 5 av_info 320 240 0 320 240 50000 96000\n");
        assert_eq!(c.audio_buffer.len(), 2 * 1920);
    }

    #[test]
    fn get_variable_becomes_a_request_at_its_frame() {
        let mut c = core("save_ram 2\nat 1 get_variable neptron_testcore_mode 1\n");
        assert!(run(&mut c, 0).requests.is_empty());
        assert_eq!(
            run(&mut c, 0).requests,
            [Request::GetVariable {
                option: 0,
                offset: 1
            }]
        );
    }

    /// A board drawn on its side: the frames stay 320x240 whatever turn
    /// the core asks for.
    #[test]
    fn rotation_becomes_a_request_and_leaves_the_frames_alone() {
        let mut c = core(
            "geometry 320 240 750
at 1 rotation 1
at 2 rotation 9
",
        );
        let first = run(&mut c, 0);
        assert!(first.requests.is_empty());
        let s = run(&mut c, 0);
        assert_eq!(s.requests, [Request::Rotation(1)]);
        assert!(matches!(s.video, Video::Frame { size: QVGA, .. }));
        assert_eq!(run(&mut c, 0).requests, [Request::Rotation(9)]);
    }

    #[test]
    fn unknown_env_becomes_a_request_at_its_frame() {
        let mut c = core("at 0 unknown_env\nat 0 unknown_env\n");
        assert_eq!(
            run(&mut c, 0).requests,
            [Request::UnknownEnv, Request::UnknownEnv]
        );
        assert!(run(&mut c, 0).requests.is_empty());
        assert_eq!(UNKNOWN_ENVIRONMENT_COMMAND, 0x2_4E54);
    }

    #[test]
    fn save_ram_writes_happen_at_their_frame() {
        let mut c = core("save_ram 4\nat 1 sram_write 3 42\n");
        assert_eq!(c.save_ram().len(), 4);
        run(&mut c, 0);
        assert_eq!(c.save_ram().to_vec(), [0, 0, 0, 0]);
        run(&mut c, 0);
        assert_eq!(c.save_ram().to_vec(), [0, 0, 0, 42]);
        assert!(!c.save_ram().write(4, 1));
        assert!(!c.save_ram().as_ptr().is_null());
        assert_eq!(c.save_ram().as_ptr(), c.save_ram().as_ptr());
        assert!(core("").save_ram().as_ptr().is_null());
    }

    #[test]
    fn reset_restarts_the_script_and_announces_the_load_values() {
        let mut c =
            core("save_ram 1\nat 1 av_info 320 240 0 320 240 50000 48000\nat 1 sram_write 0 9\n");
        let load_av = c.av();
        run(&mut c, 0);
        run(&mut c, 0);
        assert_ne!(c.av(), load_av);
        c.reset();
        assert_eq!(c.av(), load_av);
        assert_eq!(c.frame(), 0);
        let s = run(&mut c, 0);
        assert_eq!(s.requests, [Request::AvInfo(load_av)]);
        assert_eq!(s.frame, 0);
        assert_eq!(&s.audio()[..2], sample(0));
        assert_eq!(c.save_ram().to_vec(), [9], "reset keeps the save RAM");
        let s = run(&mut c, 0);
        assert_eq!(s.requests.len(), 1, "the script runs again");

        let mut plain = core("");
        run(&mut plain, 0);
        plain.reset();
        assert!(run(&mut plain, 0).requests.is_empty());
    }

    #[test]
    fn a_step_without_buffers_sends_nothing() {
        let mut c = core("");
        let outer = c.step(0);
        let inner = c.step(0);
        assert_eq!(inner.video, Video::Nothing);
        assert_eq!(inner.audio_frames, 0);
        c.finish(inner);
        c.finish(outer);
        assert!(matches!(run(&mut c, 0).video, Video::Frame { .. }));
    }

    #[test]
    fn sixteen_bit_formats_use_a_two_byte_pitch() {
        let mut c = core("pixel_format 0rgb1555\ngeometry 256 224 0\n");
        assert_eq!(c.pixel_format(), PixelFormat::Rgb1555);
        let s = run(&mut c, 0);
        assert_eq!(
            s.video,
            Video::Frame {
                size: Size {
                    width: 256,
                    height: 224
                },
                pitch: 512
            }
        );
    }

    fn with_states(body: &str) -> Core {
        Core::new(
            Script::parse(&format!("neptron-testcore 9\nstates\nsave_ram 16\n{body}")).unwrap(),
            true,
        )
    }

    /// A state at a frame, then the same frames again after the load:
    /// every frame hash, every sound sample and every request are equal,
    /// also across an AV change, a size change and a save RAM write.
    #[test]
    fn a_loaded_state_gives_the_same_frames_sound_and_requests() {
        let script = "at 5 geometry 256 224 1333\nat 7 size 256 200\nat 8 sram_write 3 9\n\
                      at 9 av_info 320 240 0 320 240 50000 32000\nat 12 dupe\n";
        let mut core = with_states(script);
        for _ in 0..4 {
            run(&mut core, 1);
        }
        let mut state = vec![0; core.state_size()];
        assert!(core.save_state(&mut state));
        let first: Vec<_> = (4..20u16)
            .map(|b| {
                let s = run(&mut core, b);
                (
                    frame_hash(&s, PixelFormat::Xrgb8888),
                    s.audio().to_vec(),
                    s.requests,
                    s.video,
                )
            })
            .collect();
        let ram = core.save_ram().to_vec();
        assert!(core.load_state(&state));
        assert_eq!(core.frame(), 4);
        assert_ne!(
            core.save_ram().to_vec(),
            ram,
            "the state holds the save RAM"
        );
        let again: Vec<_> = (4..20u16)
            .map(|b| {
                let s = run(&mut core, b);
                (
                    frame_hash(&s, PixelFormat::Xrgb8888),
                    s.audio().to_vec(),
                    s.requests,
                    s.video,
                )
            })
            .collect();
        assert_eq!(first, again);
        assert_eq!(core.save_ram().to_vec(), ram);
    }

    /// A fresh core of the same script takes the state of another one.
    #[test]
    fn a_state_loads_in_a_new_core() {
        let mut core = with_states("at 3 av_info 320 240 0 320 240 50000 32000\n");
        for _ in 0..6 {
            run(&mut core, 0);
        }
        let mut state = vec![0; core.state_size()];
        assert!(core.save_state(&mut state));
        let want = run(&mut core, 2);
        let mut fresh = with_states("at 3 av_info 320 240 0 320 240 50000 32000\n");
        assert!(fresh.load_state(&state));
        let got = run(&mut fresh, 2);
        assert_eq!(fresh.av(), core.av());
        assert_eq!(got.audio(), want.audio());
        assert_eq!(
            frame_hash(&got, PixelFormat::Xrgb8888),
            frame_hash(&want, PixelFormat::Xrgb8888)
        );
    }

    #[test]
    fn a_bad_state_is_refused_and_changes_nothing() {
        let mut core = with_states("");
        run(&mut core, 0);
        let mut state = vec![0; core.state_size()];
        assert!(core.save_state(&mut state));
        let short = &state[..state.len() - 1];
        assert!(!core.load_state(short));
        let mut magic = state.clone();
        magic[0] ^= 1;
        assert!(!core.load_state(&magic));
        let mut big = state.clone();
        // The frame width beyond the buffer.
        big[52..56].copy_from_slice(&5000u32.to_le_bytes());
        assert!(!core.load_state(&big));
        assert_eq!(core.frame(), 1);
        let no_states = core_without_states();
        assert_eq!(no_states.state_size(), 0);
    }

    fn core_without_states() -> Core {
        core("")
    }
}
