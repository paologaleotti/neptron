//! The tier T4 check of real cores: it loads one libretro core through
//! [`Host`], runs one content file for a fixed number of frames with a fixed
//! input script, and prints a trace of what the host saw.
//!
//! The cores are Linux libraries, so this runs in the QEMU guest:
//! `cargo xtask core-trace` builds it, runs one process per case, and
//! compares each trace with `tests/traces`. Every output line starts with
//! `TRACE <case> ` or `FRAME <case> `, so the host can find the lines in a
//! console that the kernel also writes to. The exit code is 0 when the core
//! loaded and ran every frame, and 1 otherwise; the trace is printed in both
//! cases.
//!
//! The trace text only grows, so the committed traces stay valid: a line
//! that a core of those traces never causes is the only kind of new line.
//! An `option` line follows the `load` logs for each option that the core
//! declared first during `load_game` (FinalBurn Neo declares all of its
//! options there). A `rotation r90` line (`r180`, `r270`) follows the `av`
//! line when the core asked for a turn during the load, and an
//! `event <frame> rotation r90` line when it asks in a frame.
//!
//! With `--state-save FILE` or `--state-load FILE` and `--state-at A` the
//! program runs the save state round trip of `docs/spec/save-states.md`,
//! section 12, in place of the trace. `--state-save` runs to frame `A`,
//! makes a state, writes it to `FILE`, prints `state` and `first <frame>
//! <picture hash> <sound hash>` for each frame from `A` to `--frames`,
//! gives the core the state, and prints `again` lines for the same frames.
//! `--state-load` gives a fresh core the state of `FILE` before its first
//! frame and prints `fresh` lines for the same frames. Each line holds the
//! picture hash, the sound hash, the stereo frames and the sample peak of
//! its frame; with `--state-stream-from F` the sound from frame `F` on is
//! also hashed as one stream in blocks. `xtask` compares them against the
//! declaration of the core.

#![forbid(unsafe_code)]

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use neptron_libretro::{
    Backup, ContentRequest, CoreOption, Event, Host, HostConfig, LogRecord, Pad, Video,
    read_save_file, save_file_path, write_save_file,
};
use neptron_types::{Control, Frame, Rotation};

/// The version of the trace text. A change to the lines adds a version.
const TRACE_FORMAT: u32 = 1;
/// Hex digits of a frame dump on one console line. Long lines survive the
/// serial console, but a short line limits the damage of a kernel message
/// in the middle of one.
const DUMP_HEX_PER_LINE: usize = 4096;

fn main() -> ExitCode {
    let args = match Args::parse(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(message) => {
            eprintln!("core_trace: {message}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let out = Out { case: &args.case };
    if run(&args, &out) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

const USAGE: &str = "\
usage: core_trace --case NAME --core FILE --content FILE --ext E[,E...]
                  --frames N --hash-every N --work DIR
                  [--press FRAME:BUTTON[+BUTTON...]:FRAMES]... [--dump FRAME]...
                  [--state-at A [--state-stream-from F] (--state-save FILE | --state-load FILE)]";

/// The command line.
#[derive(Debug)]
struct Args {
    case: String,
    core: PathBuf,
    content: PathBuf,
    extensions: Vec<String>,
    frames: u32,
    hash_every: u32,
    work: PathBuf,
    presses: Vec<Press>,
    dumps: Vec<u32>,
    /// Core options held from the open: for a run by hand with the values
    /// of a core file. The cases of `xtask` hold none.
    options: Vec<(String, String)>,
    /// The state round trip in place of the trace.
    state: Option<StateRun>,
}

/// The state round trip: the frame of the state, and the file.
#[derive(Debug)]
struct StateRun {
    at: u32,
    /// From this frame on the sound is also hashed as one stream.
    stream_from: u32,
    file: PathBuf,
    /// Save at `at` and run twice, or load a fresh core and run once.
    save: bool,
}

/// Buttons held from frame `start` for `frames` frames, on port 0.
#[derive(Debug, Clone)]
struct Press {
    start: u32,
    frames: u32,
    names: String,
    pad: Pad,
}

impl Args {
    fn parse(mut it: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut case = None;
        let mut core = None;
        let mut content = None;
        let mut extensions = Vec::new();
        let mut frames = None;
        let mut hash_every = None;
        let mut work = None;
        let mut presses = Vec::new();
        let mut dumps = Vec::new();
        let mut options = Vec::new();
        let mut state_at = None;
        let mut stream_from = None;
        let mut state_file = None;
        while let Some(flag) = it.next() {
            let value = it.next().ok_or_else(|| format!("{flag} needs a value"))?;
            match flag.as_str() {
                "--case" => case = Some(value),
                "--core" => core = Some(PathBuf::from(value)),
                "--content" => content = Some(PathBuf::from(value)),
                "--ext" => extensions = value.split(',').map(str::to_owned).collect(),
                "--frames" => frames = Some(number(&flag, &value)?),
                "--hash-every" => hash_every = Some(number(&flag, &value)?),
                "--work" => work = Some(PathBuf::from(value)),
                "--press" => presses.push(Press::parse(&value)?),
                "--dump" => dumps.push(number(&flag, &value)?),
                "--state-at" => state_at = Some(number(&flag, &value)?),
                "--state-stream-from" => stream_from = Some(number(&flag, &value)?),
                "--state-save" => state_file = Some((PathBuf::from(value), true)),
                "--state-load" => state_file = Some((PathBuf::from(value), false)),
                "--option" => {
                    let (key, value) = value
                        .split_once('=')
                        .ok_or_else(|| format!("--option {value:?} is not KEY=VALUE"))?;
                    options.push((key.to_owned(), value.to_owned()));
                }
                other => return Err(format!("unknown argument {other:?}")),
            }
        }
        let hash_every = hash_every.ok_or("--hash-every is missing")?;
        if hash_every == 0 {
            return Err("--hash-every must be 1 or more".to_owned());
        }
        let state = match (state_at, state_file) {
            (Some(at), Some((file, save))) => Some(StateRun {
                at,
                stream_from: stream_from.unwrap_or(at),
                file,
                save,
            }),
            (None, None) => None,
            _ => return Err("--state-at needs --state-save or --state-load".to_owned()),
        };
        Ok(Self {
            case: case.ok_or("--case is missing")?,
            core: core.ok_or("--core is missing")?,
            content: content.ok_or("--content is missing")?,
            extensions,
            frames: frames.ok_or("--frames is missing")?,
            hash_every,
            work: work.ok_or("--work is missing")?,
            presses,
            dumps,
            options,
            state,
        })
    }

    fn pad_at(&self, frame: u32) -> Pad {
        let mut pad = Pad::default();
        for press in &self.presses {
            if frame >= press.start && frame - press.start < press.frames {
                pad.buttons |= press.pad.buttons;
            }
        }
        pad
    }
}

impl Press {
    fn parse(text: &str) -> Result<Self, String> {
        let mut parts = text.split(':');
        let (Some(start), Some(names), Some(frames), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(format!("--press {text:?} is not FRAME:BUTTONS:FRAMES"));
        };
        let mut pad = Pad::default();
        for name in names.split('+') {
            pad.apply(control(name)?, 1);
        }
        Ok(Self {
            start: number("--press", start)?,
            frames: number("--press", frames)?,
            names: names.to_owned(),
            pad,
        })
    }
}

fn number(flag: &str, value: &str) -> Result<u32, String> {
    value
        .parse()
        .map_err(|_| format!("{flag} needs a number, got {value:?}"))
}

fn control(name: &str) -> Result<Control, String> {
    Ok(match name {
        "a" => Control::A,
        "b" => Control::B,
        "x" => Control::X,
        "y" => Control::Y,
        "l" => Control::L,
        "r" => Control::R,
        "start" => Control::Start,
        "select" => Control::Select,
        "up" => Control::Up,
        "down" => Control::Down,
        "left" => Control::Left,
        "right" => Control::Right,
        other => return Err(format!("unknown button {other:?}")),
    })
}

/// The output of one case.
struct Out<'a> {
    case: &'a str,
}

impl Out<'_> {
    fn line(&self, text: &str) {
        println!("TRACE {} {text}", self.case);
    }

    fn logs(&self, phase: &str, logs: &[LogRecord]) {
        for record in logs {
            self.line(&format!(
                "log {phase} {:?} {:?} {}",
                record.level,
                record.source,
                escape(&record.text)
            ));
        }
    }

    /// `option <key> = "<value>" [<values>] <description>`.
    fn option(&self, option: &CoreOption) {
        let values: Vec<&str> = option.values().collect();
        self.line(&format!(
            "option {} = {:?} [{}] {}",
            option.key(),
            option.value(),
            values.join("|"),
            escape(option.description())
        ));
    }

    fn dump(&self, frame_no: u32, frame: &Frame<'_>) {
        let mut hex = String::with_capacity(frame.data.len() * 2);
        for row in 0..usize::from(frame.height) {
            let start = row * frame.pitch;
            let bytes = usize::from(frame.width) * frame.format.bytes_per_pixel();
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

/// Runs the case. Returns whether the core loaded and ran every frame.
fn run(args: &Args, out: &Out<'_>) -> bool {
    out.line(&format!("format {TRACE_FORMAT}"));
    out.line(&format!("arch {}", std::env::consts::ARCH));
    out.line(&format!("core {}", file_name(&args.core)));
    out.line(&format!("content {}", file_name(&args.content)));
    out.line(&format!(
        "run frames={} hash_every={}",
        args.frames, args.hash_every
    ));
    for press in &args.presses {
        out.line(&format!(
            "press {} {} frames={}",
            press.start, press.names, press.frames
        ));
    }

    let system_dir = args.work.join("system");
    let save_dir = args.work.join("saves");
    for dir in [&system_dir, &save_dir] {
        if let Err(e) = std::fs::create_dir_all(dir) {
            out.line(&format!("error cannot make {}: {e}", dir.display()));
            return false;
        }
    }
    let config = HostConfig {
        system_dir,
        save_dir: save_dir.clone(),
    };
    // Held from the open, as the product holds them: a core can read an
    // option in `retro_init`.
    let mut host = match Host::open_holding(&args.core, config, &args.options) {
        Ok(host) => host,
        Err(e) => {
            out.line(&format!("open error {}", escape(&e.to_string())));
            return false;
        }
    };
    let info = host.system_info();
    out.line(&format!(
        "system name={:?} version={:?} need_fullpath={} block_extract={}",
        info.name, info.version, info.need_fullpath, info.block_extract
    ));
    out.line(&format!("extensions {}", info.extensions.join("|")));
    out.logs("open", host.logs());
    for option in host.options() {
        out.option(option);
    }
    let declared_at_open: Vec<String> = host.options().iter().map(|o| o.key().to_owned()).collect();

    let request = ContentRequest {
        path: &args.content,
        extensions: &args.extensions,
    };
    let loaded = host.load_game(Some(request));
    out.logs("load", host.logs());
    for option in host.options() {
        if !declared_at_open.iter().any(|k| k == option.key()) {
            out.option(option);
        }
    }
    for (key, _) in &args.options {
        if let Some(option) = host.options().iter().find(|o| o.key() == key) {
            out.line(&format!("option_after_load {key} = {:?}", option.value()));
        }
    }
    let av = match loaded {
        Ok(av) => av,
        Err(e) => {
            out.line(&format!("load error {}", escape(&e.to_string())));
            return false;
        }
    };
    let g = av.geometry;
    out.line(&format!(
        "av base={}x{} max={}x{} aspect_milli={} fps_mhz={} sample_rate_mhz={}",
        g.base_width,
        g.base_height,
        g.max_width,
        g.max_height,
        g.aspect_milli,
        av.timing.fps_mhz,
        av.timing.sample_rate_mhz
    ));
    if host.rotation() != Rotation::R0 {
        out.line(&format!("rotation {}", rotation_text(host.rotation())));
    }
    out.line(&format!("pixel_format {:?}", host.pixel_format()));
    let options_after_load: Vec<String> = host
        .options()
        .iter()
        .map(|o| format!("{}={}", o.key(), o.value()))
        .collect();
    out.line(&format!(
        "options_after_load count={}",
        options_after_load.len()
    ));

    if let Some(state) = &args.state {
        let ran = state_round_trip(args, state, out, &mut host);
        drop(host);
        out.line("end");
        return ran;
    }
    let ran = run_frames(args, out, &mut host);
    save_ram(out, &mut host, &save_dir, &args.content);
    drop(host);
    out.line("end");
    ran
}

/// What the video of a run of frames was.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Shown {
    Frame { width: u16, height: u16 },
    Duplicate,
    Missing,
    Rejected(String),
}

fn run_frames(args: &Args, out: &Out<'_>, host: &mut Host) -> bool {
    let mut audio = AudioWindow::default();
    let mut frames = Fnv::default();
    let mut shown: Option<(u32, Shown)> = None;
    for frame_no in 0..args.frames {
        if let Err(e) = host.set_pad(0, args.pad_at(frame_no)) {
            out.line(&format!("error set_pad {e}"));
            return false;
        }
        let output = match host.run_frame() {
            Ok(output) => output,
            Err(e) => {
                out.line(&format!("error run_frame {frame_no} {e}"));
                return false;
            }
        };
        for event in output.events {
            out.line(&format!("event {frame_no} {}", event_text(event)));
        }
        out.logs(&frame_no.to_string(), output.logs);
        let d = output.dropped;
        if d.audio_frames + d.events + d.log_records > 0 {
            out.line(&format!(
                "dropped {frame_no} audio_frames={} events={} log_records={}",
                d.audio_frames, d.events, d.log_records
            ));
        }
        audio.add(output.audio);
        let (now, picture) = match output.video {
            Video::Frame(f) => (
                Shown::Frame {
                    width: f.width,
                    height: f.height,
                },
                Some(f),
            ),
            Video::Duplicate(last) => (Shown::Duplicate, last),
            Video::Missing => (Shown::Missing, None),
            Video::Rejected(fault) => (Shown::Rejected(fault.to_string()), None),
            // The trace sets no offer, so no core gets a hardware context.
            Video::Hardware { width, height } => (
                Shown::Rejected(format!("hardware frame {width}x{height}")),
                None,
            ),
        };
        match &shown {
            Some((_, kind)) if *kind == now => {}
            _ => {
                if let Some((start, kind)) = shown.take() {
                    out.line(&video_text(start, frame_no - 1, &kind));
                }
                shown = Some((frame_no, now));
            }
        }
        // Every frame of the window goes into its hash, so a fault in a
        // frame between two hash lines still changes the trace. A frame
        // with no picture adds zeros.
        frames.bytes(&picture.as_ref().map_or(0, frame_hash).to_le_bytes());
        if args.dumps.contains(&frame_no)
            && let Some(f) = &picture
        {
            out.dump(frame_no, f);
        }
        if (frame_no + 1) % args.hash_every == 0 {
            match &picture {
                Some(f) => out.line(&format!(
                    "hash {frame_no} {}x{} {:?} {:016x}",
                    f.width, f.height, f.format, frames.0
                )),
                None => out.line(&format!("hash {frame_no} none {:016x}", frames.0)),
            }
            frames = Fnv::default();
            out.line(&audio.finish(frame_no));
        }
    }
    if let Some((start, kind)) = shown {
        out.line(&video_text(start, args.frames.saturating_sub(1), &kind));
    }
    true
}

fn video_text(start: u32, end: u32, kind: &Shown) -> String {
    let what = match kind {
        Shown::Frame { width, height } => format!("frame {width}x{height}"),
        Shown::Duplicate => "duplicate".to_owned(),
        Shown::Missing => "missing".to_owned(),
        Shown::Rejected(fault) => format!("rejected {}", escape(fault)),
    };
    format!("video {start}-{end} {what}")
}

fn event_text(event: &Event) -> String {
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

fn rotation_text(rotation: Rotation) -> &'static str {
    match rotation {
        Rotation::R0 => "r0",
        Rotation::R90 => "r90",
        Rotation::R180 => "r180",
        Rotation::R270 => "r270",
    }
}

/// The audio since the last hash point.
#[derive(Default)]
struct AudioWindow {
    start: u32,
    stereo_frames: usize,
    nonzero_samples: usize,
    hash: Fnv,
}

impl AudioWindow {
    fn add(&mut self, samples: &[i16]) {
        self.stereo_frames += samples.len() / 2;
        self.nonzero_samples += samples.iter().filter(|s| **s != 0).count();
        for sample in samples {
            self.hash.bytes(&sample.to_le_bytes());
        }
    }

    /// The count of samples that are not 0 shows silence in the trace,
    /// which the hash alone does not.
    fn finish(&mut self, end: u32) -> String {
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
struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Self {
        Self(0xCBF2_9CE4_8422_2325)
    }
}

impl Fnv {
    fn bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01B3);
        }
    }
}

/// The hash of the visible bytes of each row. Pixels are in the byte order
/// of the core, which is little-endian on every NEPTRON target.
fn frame_hash(frame: &Frame<'_>) -> u64 {
    let mut h = Fnv::default();
    let row_bytes = usize::from(frame.width) * frame.format.bytes_per_pixel();
    for row in 0..usize::from(frame.height) {
        let start = row * frame.pitch;
        h.bytes(frame.data.get(start..start + row_bytes).unwrap_or(&[]));
    }
    h.0
}

/// What one frame of the core gave: the picture hash, the sound hash, its
/// stereo frames and the peak of its samples.
struct FrameMeasure {
    picture: u64,
    sound: u64,
    stereo_frames: usize,
    peak: u32,
}

/// Runs one frame of the core with the input of that frame, measures it,
/// and adds its samples to `stream` when given. `None` when the frame
/// failed.
fn frame_hashes(
    args: &Args,
    host: &mut Host,
    frame_no: u32,
    stream: Option<&mut SoundStream>,
) -> Option<FrameMeasure> {
    host.set_pad(0, args.pad_at(frame_no)).ok()?;
    let output = host.run_frame().ok()?;
    let picture = match output.video {
        Video::Frame(f) => frame_hash(&f),
        Video::Duplicate(Some(f)) => frame_hash(&f),
        _ => 0,
    };
    let mut sound = Fnv::default();
    for sample in output.audio {
        sound.bytes(&sample.to_le_bytes());
    }
    if let Some(stream) = stream {
        stream.add(output.audio);
    }
    Some(FrameMeasure {
        picture,
        sound: sound.0,
        stereo_frames: output.audio.len() / 2,
        peak: output
            .audio
            .iter()
            .map(|s| i32::from(*s).unsigned_abs())
            .max()
            .unwrap_or(0),
    })
}

/// The stereo frames of one block of the sound stream.
const STREAM_BLOCK_FRAMES: usize = 1024;

/// The sound of a run as one stream, hashed in blocks of
/// [`STREAM_BLOCK_FRAMES`], so the frame boundaries do not count.
#[derive(Default)]
struct SoundStream {
    hash: Fnv,
    in_block: usize,
    blocks: Vec<u64>,
    frames: usize,
}

impl SoundStream {
    fn add(&mut self, samples: &[i16]) {
        for pair in samples.chunks_exact(2) {
            self.hash.bytes(&pair[0].to_le_bytes());
            self.hash.bytes(&pair[1].to_le_bytes());
            self.in_block += 1;
            self.frames += 1;
            if self.in_block == STREAM_BLOCK_FRAMES {
                self.blocks.push(std::mem::take(&mut self.hash).0);
                self.in_block = 0;
            }
        }
    }
}

/// Runs frames `from..args.frames` and prints `<what> <frame> <picture>
/// <sound> <stereo frames> <peak>` for each, then `<what>_stream <block>
/// <hash>` for each whole block of the sound from `stream_from` on. False
/// when a frame failed.
fn hash_frames(
    args: &Args,
    out: &Out<'_>,
    host: &mut Host,
    what: &str,
    (from, stream_from): (u32, u32),
) -> bool {
    let mut stream = SoundStream::default();
    for frame_no in from..args.frames {
        let streamed = (frame_no >= stream_from).then_some(&mut stream);
        let Some(m) = frame_hashes(args, host, frame_no, streamed) else {
            out.line(&format!("error {what} frame {frame_no}"));
            return false;
        };
        out.line(&format!(
            "{what} {frame_no} {:016x} {:016x} {} {}",
            m.picture, m.sound, m.stereo_frames, m.peak
        ));
    }
    for (i, block) in stream.blocks.iter().enumerate() {
        out.line(&format!("{what}_stream {i} {block:016x}"));
    }
    out.line(&format!("{what}_stream_frames {}", stream.frames));
    true
}

/// The state round trip of `docs/spec/save-states.md`, section 12.
fn state_round_trip(args: &Args, run: &StateRun, out: &Out<'_>, host: &mut Host) -> bool {
    out.line(&format!(
        "state_run at={} to={} mode={}",
        run.at,
        args.frames,
        if run.save { "save" } else { "load" }
    ));
    let mut state = Vec::new();
    if !run.save {
        let bytes = match std::fs::read(&run.file) {
            Ok(bytes) => bytes,
            Err(e) => {
                out.line(&format!("error read state {e}"));
                return false;
            }
        };
        state.extend_from_slice(&bytes);
        let mut ran = 0;
        loop {
            match host.load_state(&mut state) {
                Ok(()) => break,
                // A core may take a state only after a frame: one more
                // try after each frame, at most 10, and the trace says it.
                Err(e) if ran < 10 => {
                    out.line(&format!("state_load_retry {ran} {e}"));
                    if host.run_frame().is_err() {
                        out.line("error frame before the state");
                        return false;
                    }
                    ran += 1;
                }
                Err(e) => {
                    out.line(&format!("error load state {e}"));
                    return false;
                }
            }
        }
        return hash_frames(args, out, host, "fresh", (run.at, run.stream_from));
    }
    for frame_no in 0..run.at {
        if frame_hashes(args, host, frame_no, None).is_none() {
            out.line(&format!("error frame {frame_no}"));
            return false;
        }
    }
    let size = match host.save_state(&mut state) {
        Ok(size) => size,
        Err(e) => {
            out.line(&format!("error save state {e}"));
            return false;
        }
    };
    let deflated = miniz_oxide::deflate::compress_to_vec(&state, 1).len();
    out.line(&format!("state size={size} deflate={deflated}"));
    if let Err(e) = std::fs::write(&run.file, &state) {
        out.line(&format!("error write state {e}"));
        return false;
    }
    if !hash_frames(args, out, host, "first", (run.at, run.stream_from)) {
        return false;
    }
    if let Err(e) = host.load_state(&mut state) {
        out.line(&format!("error load state {e}"));
        return false;
    }
    hash_frames(args, out, host, "again", (run.at, run.stream_from))
}

/// Copies the save RAM out through a file and back in, and loads a pattern
/// to check the way in.
fn save_ram(out: &Out<'_>, host: &mut Host, save_dir: &Path, content: &Path) {
    let mut ram = Vec::new();
    let size = match host.copy_save_ram(&mut ram) {
        Ok(size) => size,
        Err(e) => {
            out.line(&format!("save_ram error copy {e}"));
            return;
        }
    };
    let mut h = Fnv::default();
    h.bytes(&ram);
    out.line(&format!("save_ram size={size} {:016x}", h.0));
    if size == 0 {
        return;
    }
    let Some(path) = save_file_path(save_dir, content) else {
        out.line("save_ram error no save file name");
        return;
    };
    if let Err(e) = write_save_file(&path, &ram, Backup::Refresh) {
        out.line(&format!("save_ram error write {e}"));
        return;
    }
    let read = match read_save_file(&path) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => {
            out.line("save_ram error the written file is missing");
            return;
        }
        Err(e) => {
            out.line(&format!("save_ram error read {e}"));
            return;
        }
    };
    out.line(&format!(
        "save_ram file {} bytes_equal={}",
        file_name(&path),
        read == ram
    ));
    let pattern: Vec<u8> = (0..size).map(|i| (i % 251) as u8).collect();
    match host.load_save_ram(&pattern) {
        Ok(load) => {
            let mut back = Vec::new();
            let equal = host.copy_save_ram(&mut back).is_ok() && back == pattern;
            out.line(&format!(
                "save_ram load loaded={} file_len={} ram_len={} read_back_equal={equal}",
                load.loaded, load.file_len, load.ram_len
            ));
        }
        Err(e) => out.line(&format!("save_ram error load {e}")),
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// One line of text: control characters become escapes, so a log record
/// with a newline stays one trace line.
fn escape(text: &str) -> String {
    text.trim_end().escape_debug().to_string()
}
