//! The text of a core trace (`tests/traces/README.md`): the lines that
//! the trace programs `core_trace` (no GL) and `core_trace_gl` (a GL
//! context on the display) print for one case, so both write one format.

use std::fmt::Write as _;
use std::path::Path;

use neptron_backend::ContextOffer;
use neptron_types::{Frame, Rotation};

use crate::{
    AvInfo, ControllerType, CoreOption, Event, LogLevel, LogRecord, LogSource, SystemInfo,
};

/// The version of the trace text. A change to the lines adds a version.
/// Version 2: the `offer` line names the APIs, and the facts of the GL
/// driver are `host offer` and `host log` lines.
pub const TRACE_FORMAT: u32 = 2;

/// The start of a line that holds a fact of the machine that runs the
/// trace: a time, or a fact of its GL driver. `cargo xtask core-trace`
/// does not compare these lines, so one trace holds on every architecture.
pub const HOST_PREFIX: &str = "host ";

/// Hex digits of a frame dump on one console line. Long lines survive the
/// serial console, but a short line limits the damage of a kernel message
/// in the middle of one.
pub const DUMP_HEX_PER_LINE: usize = 4096;

/// The output of one case. Every line starts with `TRACE <case> ` or
/// `FRAME <case> `, so the host finds the lines in a console that the
/// kernel also writes to.
#[derive(Debug, Clone, Copy)]
pub struct TraceOut<'a> {
    case: &'a str,
}

impl<'a> TraceOut<'a> {
    /// The output of the case `case`.
    pub fn new(case: &'a str) -> Self {
        Self { case }
    }

    /// The console line of the trace line `text`.
    pub fn text(&self, text: &str) -> String {
        format!("TRACE {} {text}", self.case)
    }

    /// Prints one trace line.
    pub fn line(&self, text: &str) {
        println!("{}", self.text(text));
    }

    /// `log <phase> <level> <source> <text>` for each record.
    pub fn logs(&self, phase: &str, logs: &[LogRecord]) {
        for record in logs {
            self.line(&log_text(phase, record));
        }
    }

    /// [`driver_log_lines`] for each record.
    pub fn driver_logs(&self, phase: &str, logs: &[LogRecord]) {
        for record in logs {
            for line in driver_log_lines(phase, record) {
                self.line(&line);
            }
        }
    }

    /// The two lines of [`offer_lines`].
    pub fn offer(&self, offer: &ContextOffer) {
        for line in offer_lines(offer) {
            self.line(&line);
        }
    }

    /// `option <key> = "<value>" [<values>] <description>`.
    pub fn option(&self, option: &CoreOption) {
        self.line(&option_text(option));
    }

    /// The `system` and `extensions` lines.
    pub fn system(&self, info: &SystemInfo) {
        self.line(&format!(
            "system name={:?} version={:?} need_fullpath={} block_extract={}",
            info.name, info.version, info.need_fullpath, info.block_extract
        ));
        self.line(&format!("extensions {}", info.extensions.join("|")));
    }

    /// The `av` line of the load.
    pub fn av(&self, av: &AvInfo) {
        self.line(&av_text(av));
    }

    /// `controller <port> <id> <name>` for each type of the last
    /// `SET_CONTROLLER_INFO`, then `port_devices <id> ...` for the device
    /// that each port got after the load.
    pub fn controllers(&self, types: &[ControllerType], devices: &[u32]) {
        for line in controller_lines(types, devices) {
            self.line(&line);
        }
    }

    /// The bytes of `frame`, as `FRAME` lines of hex.
    pub fn dump(&self, frame_no: u32, frame: &Frame<'_>) {
        let mut hex = String::with_capacity(frame.data.len() * 2);
        let bytes = usize::from(frame.width) * frame.format.bytes_per_pixel();
        for row in 0..usize::from(frame.height) {
            let start = row * frame.pitch;
            for byte in frame.data.get(start..start + bytes).unwrap_or(&[]) {
                // Writing to a String cannot fail.
                let _ = write!(hex, "{byte:02x}");
            }
        }
        let chunks: Vec<&str> = hex
            .as_bytes()
            .chunks(DUMP_HEX_PER_LINE)
            .map(|c| std::str::from_utf8(c).unwrap_or(""))
            .collect();
        for (index, chunk) in chunks.iter().enumerate() {
            println!(
                "FRAME {} {frame_no} {} {} {:?} {index}/{} {chunk}",
                self.case,
                frame.width,
                frame.height,
                frame.format,
                chunks.len()
            );
        }
    }
}

/// The text of one log record.
pub fn log_text(phase: &str, record: &LogRecord) -> String {
    format!(
        "log {phase} {:?} {:?} {}",
        record.level,
        record.source,
        escape(&record.text)
    )
}

/// Text of a log record of the core that names the GL version of its
/// context. The API and the major version are the kind of the context that
/// the core got; the minor version is a fact of the GL driver.
pub const GL_VERSION_MARKS: [&str; 2] = ["OpenGL ES version ", "OpenGL version "];

/// Text of a log record of the core that names only facts of the GL
/// driver: the names of the vendor, the renderer and the version (the
/// renderer name of software GL holds the vector width of the CPU), and a
/// capability that the driver lacks.
pub const GL_DRIVER_MARKS: [&str; 2] = ["Vendor '", "does not support 'Per-Pixel' Alpha Sorting"];

/// The lines of a log record of a phase where the core reads the GL driver
/// (`context_reset`).
///
/// An `Info` or `Debug` record of the core with a [`GL_DRIVER_MARKS`]
/// text is a [`HOST_PREFIX`] line. One with a [`GL_VERSION_MARKS`] text
/// and a digit after it gives two lines: the [`log_text`] line cut after
/// the major version, which is compared, and the whole record as a
/// [`HOST_PREFIX`] line. With no digit after the mark the record names no
/// version of the driver, and its whole line is compared.
/// Every other record is the [`log_text`] line: a record of the host, a
/// `Warn` or `Error` record, and any other text of the core.
pub fn driver_log_lines(phase: &str, record: &LogRecord) -> Vec<String> {
    let text = log_text(phase, record);
    let of_driver = record.source == LogSource::Core
        && matches!(record.level, LogLevel::Debug | LogLevel::Info);
    if !of_driver {
        return vec![text];
    }
    if GL_DRIVER_MARKS.iter().any(|m| record.text.contains(m)) {
        return vec![format!("{HOST_PREFIX}{text}")];
    }
    let major = GL_VERSION_MARKS.iter().find_map(|mark| {
        let at = text.find(mark)? + mark.len();
        let digits = text[at..].bytes().take_while(u8::is_ascii_digit).count();
        (digits > 0).then(|| &text[..at + digits])
    });
    match major {
        Some(compared) => vec![compared.to_owned(), format!("{HOST_PREFIX}{text}")],
        None => vec![text],
    }
}

/// The lines of the GL offer of the display: `offer <api>...`, the APIs
/// that it offers (or `offer none`), then the versions in a
/// [`HOST_PREFIX`] line, because each GL driver gives other versions.
pub fn offer_lines(offer: &ContextOffer) -> [String; 2] {
    let apis: Vec<&str> = [
        ("gles", offer.gles),
        ("gl_core", offer.gl_core),
        ("gl_compatibility", offer.gl_compatibility),
    ]
    .into_iter()
    .filter_map(|(name, version)| version.map(|_| name))
    .collect();
    let apis = if apis.is_empty() {
        "none".to_owned()
    } else {
        apis.join(" ")
    };
    [
        format!("offer {apis}"),
        format!("{HOST_PREFIX}offer {offer:?}"),
    ]
}

/// The text of one declared option.
pub fn option_text(option: &CoreOption) -> String {
    let values: Vec<&str> = option.values().collect();
    format!(
        "option {} = {:?} [{}] {}",
        option.key(),
        option.value(),
        values.join("|"),
        escape(option.description())
    )
}

/// The text of the `av` line.
pub fn av_text(av: &AvInfo) -> String {
    let g = av.geometry;
    format!(
        "av base={}x{} max={}x{} aspect_milli={} fps_mhz={} sample_rate_mhz={}",
        g.base_width,
        g.base_height,
        g.max_width,
        g.max_height,
        g.aspect_milli,
        av.timing.fps_mhz,
        av.timing.sample_rate_mhz
    )
}

/// The `controller` lines and the `port_devices` line.
pub fn controller_lines(types: &[ControllerType], devices: &[u32]) -> Vec<String> {
    let mut lines: Vec<String> = types
        .iter()
        .map(|t| format!("controller {} {} {}", t.port, t.id, escape(&t.description)))
        .collect();
    let ids: Vec<String> = devices.iter().map(u32::to_string).collect();
    lines.push(format!("port_devices {}", ids.join(" ")));
    lines
}

/// The file name of `path`, or an empty text.
pub fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// One line of text: control characters become escapes, so a log record
/// with a newline stays one trace line.
pub fn escape(text: &str) -> String {
    text.trim_end().escape_debug().to_string()
}

/// The text of one event of a frame.
pub fn event_text(event: &Event) -> String {
    match event {
        Event::Geometry(g) => format!(
            "geometry base={}x{} max={}x{} aspect_milli={}",
            g.base_width, g.base_height, g.max_width, g.max_height, g.aspect_milli
        ),
        Event::AvInfo(av) => format!(
            "av_info base={}x{} max={}x{} aspect_milli={} fps_mhz={} sample_rate_mhz={}",
            av.geometry.base_width,
            av.geometry.base_height,
            av.geometry.max_width,
            av.geometry.max_height,
            av.geometry.aspect_milli,
            av.timing.fps_mhz,
            av.timing.sample_rate_mhz
        ),
        Event::Message { text, frames } => format!("message frames={frames} {}", escape(text)),
        Event::Rotation(rotation) => format!("rotation {}", rotation_text(*rotation)),
        other => format!("{other:?}"),
    }
}

/// The text of a rotation.
pub fn rotation_text(rotation: Rotation) -> &'static str {
    match rotation {
        Rotation::R0 => "r0",
        Rotation::R90 => "r90",
        Rotation::R180 => "r180",
        Rotation::R270 => "r270",
    }
}

/// The audio since the last hash point.
#[derive(Debug, Default)]
pub struct AudioWindow {
    start: u32,
    stereo_frames: usize,
    nonzero_samples: usize,
    hash: Fnv,
}

impl AudioWindow {
    /// Adds the samples of one frame.
    pub fn add(&mut self, samples: &[i16]) {
        self.stereo_frames += samples.len() / 2;
        self.nonzero_samples += samples.iter().filter(|s| **s != 0).count();
        for sample in samples {
            self.hash.bytes(&sample.to_le_bytes());
        }
    }

    /// The `audio` line of the window that ends at frame `end`, and a new
    /// window from the next frame. The count of samples that are not 0
    /// shows silence in the trace, which the hash alone does not.
    pub fn finish(&mut self, end: u32) -> String {
        let text = format!(
            "audio {}-{end} stereo_frames={} nonzero_samples={} {:016x}",
            self.start, self.stereo_frames, self.nonzero_samples, self.hash.0
        );
        *self = Self {
            start: end + 1,
            ..Self::default()
        };
        text
    }
}

/// FNV-1a, 64 bits, the frame hash of `neptron-testcore`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fnv(pub u64);

impl Default for Fnv {
    fn default() -> Self {
        Self(0xCBF2_9CE4_8422_2325)
    }
}

impl Fnv {
    /// Adds `bytes` to the hash.
    pub fn bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01B3);
        }
    }
}

/// The hash of the visible bytes of each row. Pixels are in the byte order
/// of the core, which is little-endian on every NEPTRON target.
pub fn frame_hash(frame: &Frame<'_>) -> u64 {
    let mut h = Fnv::default();
    let row_bytes = usize::from(frame.width) * frame.format.bytes_per_pixel();
    for row in 0..usize::from(frame.height) {
        let start = row * frame.pitch;
        h.bytes(frame.data.get(start..start + row_bytes).unwrap_or(&[]));
    }
    h.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use neptron_backend::GlVersion;

    #[test]
    fn the_hash_is_fnv_1a() {
        let mut h = Fnv::default();
        h.bytes(b"a");
        assert_eq!(h.0, 0xAF63_DC4C_8601_EC8C);
        assert_eq!(Fnv::default().0, 0xCBF2_9CE4_8422_2325);
    }

    #[test]
    fn a_line_starts_with_the_case_and_a_newline_stays_escaped() {
        let out = TraceOut::new("flycast_gl");
        assert_eq!(out.text("exit 0"), "TRACE flycast_gl exit 0");
        assert_eq!(escape("two\nlines\n"), "two\\nlines");
        assert_eq!(file_name(Path::new("/a/b/c.elf")), "c.elf");
        assert_eq!(file_name(Path::new("/")), "");
    }

    #[test]
    fn the_controllers_and_the_port_devices_are_one_line_each() {
        let types = [
            ControllerType {
                port: 0,
                id: 1,
                description: "Controller".to_owned(),
            },
            ControllerType {
                port: 0,
                id: 513,
                description: "Arcade\tStick".to_owned(),
            },
        ];
        assert_eq!(
            controller_lines(&types, &[1, 1, 0, 0]),
            [
                "controller 0 1 Controller",
                "controller 0 513 Arcade\\tStick",
                "port_devices 1 1 0 0",
            ]
        );
        assert_eq!(controller_lines(&[], &[1]), ["port_devices 1"]);
    }

    #[test]
    fn the_offer_line_names_the_apis_and_the_versions_are_a_host_line() {
        let v = |major, minor| Some(GlVersion { major, minor });
        let softpipe = ContextOffer {
            gles: v(3, 1),
            gl_core: v(3, 3),
            gl_compatibility: v(3, 3),
        };
        let llvmpipe = ContextOffer {
            gles: v(3, 2),
            gl_core: v(4, 6),
            gl_compatibility: v(4, 6),
        };
        let [apis, versions] = offer_lines(&softpipe);
        assert_eq!(apis, "offer gles gl_core gl_compatibility");
        assert_eq!(offer_lines(&llvmpipe)[0], apis);
        assert!(versions.starts_with(HOST_PREFIX), "{versions}");
        assert!(versions.contains("minor: 1"), "{versions}");
        let gles_only = ContextOffer {
            gles: v(2, 0),
            ..ContextOffer::default()
        };
        assert_eq!(offer_lines(&gles_only)[0], "offer gles");
        assert_eq!(offer_lines(&ContextOffer::default())[0], "offer none");
    }

    fn core(level: LogLevel, text: &str) -> LogRecord {
        LogRecord {
            level,
            source: LogSource::Core,
            text: text.to_owned(),
        }
    }

    fn reset_lines(record: &LogRecord) -> Vec<String> {
        driver_log_lines("context_reset", record)
    }

    #[test]
    fn the_names_of_the_driver_are_host_lines() {
        for text in [
            "[RENDERER] Vendor 'Mesa' Renderer 'llvmpipe (LLVM 22.1.8, 256 bits)' Version 'x'",
            "[RENDERER] Current renderer does not support 'Per-Pixel' Alpha Sorting.",
        ] {
            for level in [LogLevel::Info, LogLevel::Debug] {
                let lines = reset_lines(&core(level, text));
                assert_eq!(lines.len(), 1, "{lines:?}");
                assert!(lines[0].starts_with("host log context_reset "), "{lines:?}");
            }
        }
        assert_eq!(
            reset_lines(&core(LogLevel::Info, "Vendor 'Mesa'")),
            ["host log context_reset Info Core Vendor \\'Mesa\\'"]
        );
    }

    #[test]
    fn the_api_and_the_major_gl_version_stay_compared() {
        let gles_3_1 = reset_lines(&core(LogLevel::Info, "[RENDERER] OpenGL ES version 3.1"));
        assert_eq!(
            gles_3_1,
            [
                "log context_reset Info Core [RENDERER] OpenGL ES version 3",
                "host log context_reset Info Core [RENDERER] OpenGL ES version 3.1",
            ]
        );
        let gles_3_2 = reset_lines(&core(LogLevel::Info, "[RENDERER] OpenGL ES version 3.2"));
        assert_eq!(
            gles_3_2[0], gles_3_1[0],
            "the minor version is a fact of the driver"
        );
        for other in [
            "[RENDERER] OpenGL ES version 2.0",
            "[RENDERER] OpenGL version 3.3",
            "[RENDERER] OpenGL version 4.6",
        ] {
            let lines = reset_lines(&core(LogLevel::Info, other));
            assert_ne!(lines[0], gles_3_1[0], "{other}");
            assert!(!lines[0].starts_with(HOST_PREFIX), "{lines:?}");
        }
    }

    #[test]
    fn a_version_mark_with_no_digit_stays_compared_whole() {
        for text in [
            "[RENDERER] OpenGL ES version ",
            "[RENDERER] OpenGL version unknown",
        ] {
            let record = core(LogLevel::Info, text);
            assert_eq!(reset_lines(&record), [log_text("context_reset", &record)]);
        }
    }

    #[test]
    fn other_records_of_the_core_and_every_host_record_are_compared() {
        let blit = core(
            LogLevel::Info,
            "[RENDERER] glBlitFramebuffer test successful",
        );
        assert_eq!(reset_lines(&blit), [log_text("context_reset", &blit)]);
        for level in [LogLevel::Warn, LogLevel::Error] {
            let vendor = core(level, "Vendor 'Mesa'");
            assert_eq!(reset_lines(&vendor), [log_text("context_reset", &vendor)]);
        }
        let host = LogRecord {
            level: LogLevel::Info,
            source: LogSource::Host,
            text: "Vendor 'Mesa' OpenGL ES version 3.1".to_owned(),
        };
        assert_eq!(reset_lines(&host), [log_text("context_reset", &host)]);
    }

    #[test]
    fn an_audio_window_counts_silence_and_starts_after_its_end() {
        let mut w = AudioWindow::default();
        w.add(&[0, 0, 3, -3]);
        let line = w.finish(29);
        assert!(
            line.starts_with("audio 0-29 stereo_frames=2 nonzero_samples=2 "),
            "{line}"
        );
        assert!(
            w.finish(59)
                .starts_with("audio 30-59 stereo_frames=0 nonzero_samples=0 ")
        );
        assert_eq!(rotation_text(Rotation::R270), "r270");
    }
}
