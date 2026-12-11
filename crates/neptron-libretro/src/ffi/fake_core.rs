//! A fake core made of Rust `extern "C"` functions, for tests that need a
//! core to misbehave: a wrong API version, hostile frames and audio,
//! environment calls with bad data. The host drives it through the same
//! entry point table as a loaded library.
//!
//! The fake keeps its state in statics, so each test needs its own process,
//! which `cargo nextest` gives.

use std::ffi::{CStr, c_char, c_uint, c_void};
use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, MutexGuard};

use neptron_libretro_sys::*;
use neptron_types::{PixelFormat, Rotation};

use super::{Core, EntryPoints};

mod disc;
mod hw;
mod threads;
use crate::host::Host;
use crate::state::State;
use crate::{
    ContentRequest, Event, FrameFault, LoadError, LogLevel, LogSource, OpenError, Pad, Refusal,
    RunError, Video,
};

/// The callbacks that the host gave the fake.
#[derive(Clone, Copy)]
pub(crate) struct Callbacks {
    environment: retro_environment_t,
    video_refresh: retro_video_refresh_t,
    audio_sample: retro_audio_sample_t,
    audio_sample_batch: retro_audio_sample_batch_t,
    input_poll: retro_input_poll_t,
    input_state: retro_input_state_t,
}

type Hook = fn(&Callbacks);

/// What the fake does.
struct Script {
    api_version: c_uint,
    need_fullpath: bool,
    extensions: &'static CStr,
    load_result: bool,
    memory_size: usize,
    /// What `retro_serialize_size` gives.
    state_size: usize,
    /// What `retro_serialize` and `retro_unserialize` return.
    state_result: bool,
    av: retro_system_av_info,
    on_set_environment: Option<Hook>,
    on_init: Option<Hook>,
    on_load: Option<Hook>,
    on_run: Option<Hook>,
    on_reset: Option<Hook>,
}

/// What the fake saw.
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct Seen {
    pub calls: Vec<String>,
    pub game_was_null: bool,
    pub path: Option<String>,
    pub data: Option<Vec<u8>>,
    /// The length of each buffer that `retro_unserialize` got, and its
    /// first bytes.
    pub unserialized: Vec<(usize, Vec<u8>)>,
}

struct Fake {
    callbacks: Callbacks,
    script: Script,
    seen: Seen,
}

static FAKE: Mutex<Fake> = Mutex::new(Fake {
    callbacks: Callbacks {
        environment: None,
        video_refresh: None,
        audio_sample: None,
        audio_sample_batch: None,
        input_poll: None,
        input_state: None,
    },
    script: Script {
        api_version: RETRO_API_VERSION,
        need_fullpath: false,
        extensions: c"NES|fds",
        load_result: true,
        memory_size: SRAM_LEN,
        state_size: 0,
        state_result: true,
        av: retro_system_av_info {
            geometry: retro_game_geometry {
                base_width: 256,
                base_height: 224,
                max_width: 320,
                max_height: 240,
                aspect_ratio: 0.0,
            },
            timing: retro_system_timing {
                fps: 60.0,
                sample_rate: 48_000.0,
            },
        },
        on_set_environment: None,
        on_init: None,
        on_load: None,
        on_run: None,
        on_reset: None,
    },
    seen: Seen {
        calls: Vec::new(),
        game_was_null: false,
        path: None,
        data: None,
        unserialized: Vec::new(),
    },
});

fn fake() -> MutexGuard<'static, Fake> {
    FAKE.lock().unwrap_or_else(|e| e.into_inner())
}

fn seen() -> Seen {
    fake().seen.clone()
}

fn record(call: &str) {
    fake().seen.calls.push(call.to_owned());
}

/// Runs a hook with the lock released, so the callbacks can run.
fn run_hook(pick: fn(&Script) -> Option<Hook>) {
    let (hook, callbacks) = {
        let f = fake();
        (pick(&f.script), f.callbacks)
    };
    if let Some(hook) = hook {
        hook(&callbacks);
    }
}

impl Callbacks {
    pub(crate) fn env<T>(&self, cmd: u32, data: *mut T) -> bool {
        // SAFETY: the host's environment callback; each test passes the
        // type of `cmd` or null on purpose.
        unsafe { (self.environment.unwrap())(cmd, data.cast()) }
    }

    pub(crate) fn video(&self, data: Option<&[u8]>, width: u32, height: u32, pitch: usize) {
        let ptr = data.map_or(std::ptr::null(), |d| d.as_ptr().cast());
        // SAFETY: the host's video callback; `data` holds the frame.
        unsafe { (self.video_refresh.unwrap())(ptr, width, height, pitch) }
    }

    pub(crate) fn audio(&self, data: *const i16, frames: usize) -> usize {
        // SAFETY: the host's audio callback; `data` holds `frames` frames or
        // is a bad pointer that the host must refuse without reading.
        unsafe { (self.audio_sample_batch.unwrap())(data, frames) }
    }

    pub(crate) fn sample(&self, left: i16, right: i16) {
        // SAFETY: the host's single-sample callback.
        unsafe { (self.audio_sample.unwrap())(left, right) }
    }

    pub(crate) fn input(&self, port: u32, device: u32, index: u32, id: u32) -> i16 {
        // SAFETY: the host's input callbacks, with plain integers.
        unsafe {
            (self.input_poll.unwrap())();
            (self.input_state.unwrap())(port, device, index, id)
        }
    }
}

extern "C" fn set_environment(cb: retro_environment_t) {
    record("set_environment");
    fake().callbacks.environment = cb;
    run_hook(|s| s.on_set_environment);
}
extern "C" fn set_video_refresh(cb: retro_video_refresh_t) {
    record("set_video_refresh");
    fake().callbacks.video_refresh = cb;
}
extern "C" fn set_audio_sample(cb: retro_audio_sample_t) {
    fake().callbacks.audio_sample = cb;
}
extern "C" fn set_audio_sample_batch(cb: retro_audio_sample_batch_t) {
    fake().callbacks.audio_sample_batch = cb;
}
extern "C" fn set_input_poll(cb: retro_input_poll_t) {
    fake().callbacks.input_poll = cb;
}
extern "C" fn set_input_state(cb: retro_input_state_t) {
    fake().callbacks.input_state = cb;
}
extern "C" fn init() {
    record("init");
    run_hook(|s| s.on_init);
}
extern "C" fn deinit() {
    record("deinit");
}
extern "C" fn api_version() -> c_uint {
    fake().script.api_version
}
unsafe extern "C" fn get_system_info(info: *mut retro_system_info) {
    let script = &fake().script;
    let value = retro_system_info {
        library_name: c"fake".as_ptr(),
        library_version: c"1.0".as_ptr(),
        valid_extensions: script.extensions.as_ptr(),
        need_fullpath: script.need_fullpath,
        block_extract: false,
    };
    // SAFETY: the host passes a writable `retro_system_info`.
    unsafe { info.write(value) };
}
unsafe extern "C" fn get_system_av_info(info: *mut retro_system_av_info) {
    let av = fake().script.av;
    // SAFETY: the host passes a writable `retro_system_av_info`.
    unsafe { info.write(av) };
}
extern "C" fn set_controller_port_device(port: c_uint, device: c_uint) {
    record(&format!("port {port} device {device}"));
}
extern "C" fn reset() {
    record("reset");
    run_hook(|s| s.on_reset);
}
extern "C" fn run() {
    run_hook(|s| s.on_run);
}
unsafe extern "C" fn load_game(game: *const retro_game_info) -> bool {
    record("load_game");
    // SAFETY: the host passes null or a valid `retro_game_info` whose
    // strings and data are valid during the call.
    let (null, path, data) = unsafe {
        match game.as_ref() {
            None => (true, None, None),
            Some(g) => (
                false,
                (!g.path.is_null()).then(|| CStr::from_ptr(g.path).to_string_lossy().into_owned()),
                (!g.data.is_null())
                    .then(|| std::slice::from_raw_parts(g.data.cast::<u8>(), g.size).to_vec()),
            ),
        }
    };
    {
        let seen = &mut fake().seen;
        seen.game_was_null = null;
        seen.path = path;
        seen.data = data;
    }
    run_hook(|s| s.on_load);
    fake().script.load_result
}
extern "C" fn unload_game() {
    record("unload_game");
}

const SRAM_LEN: usize = 8;
/// The save RAM of the fake. Atomics, so the host can write through a raw
/// pointer while the test reads.
static SRAM: [AtomicU8; SRAM_LEN] = [const { AtomicU8::new(0) }; SRAM_LEN];

extern "C" fn get_memory_data(id: c_uint) -> *mut c_void {
    if id == RETRO_MEMORY_SAVE_RAM && fake().script.memory_size > 0 {
        SRAM.as_ptr().cast_mut().cast()
    } else {
        std::ptr::null_mut()
    }
}
extern "C" fn get_memory_size(id: c_uint) -> usize {
    if id == RETRO_MEMORY_SAVE_RAM {
        fake().script.memory_size
    } else {
        0
    }
}

extern "C" fn serialize_size() -> usize {
    record("serialize_size");
    fake().script.state_size
}

/// Writes the save RAM, then 0xA5 to the end.
unsafe extern "C" fn serialize(data: *mut c_void, len: usize) -> bool {
    record(&format!("serialize {len}"));
    let ok = fake().script.state_result;
    if ok && !data.is_null() {
        let ram = sram();
        // SAFETY: the host passes a writable buffer of `len` bytes.
        let out = unsafe { std::slice::from_raw_parts_mut(data.cast::<u8>(), len) };
        for (i, byte) in out.iter_mut().enumerate() {
            *byte = ram.get(i).copied().unwrap_or(0xA5);
        }
    }
    ok
}

/// Puts the first bytes of the state into the save RAM.
unsafe extern "C" fn unserialize(data: *const c_void, len: usize) -> bool {
    record(&format!("unserialize {len}"));
    // SAFETY: the host passes a readable buffer of `len` bytes.
    let bytes = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), len) };
    fake()
        .seen
        .unserialized
        .push((len, bytes.iter().take(16).copied().collect()));
    if !fake().script.state_result {
        return false;
    }
    for (cell, byte) in SRAM.iter().zip(bytes) {
        cell.store(*byte, Ordering::Relaxed);
    }
    true
}

fn sram() -> Vec<u8> {
    SRAM.iter().map(|b| b.load(Ordering::Relaxed)).collect()
}

fn entry_points() -> EntryPoints {
    EntryPoints {
        set_environment,
        set_video_refresh,
        set_audio_sample,
        set_audio_sample_batch,
        set_input_poll,
        set_input_state,
        init,
        deinit,
        api_version,
        get_system_info,
        get_system_av_info,
        set_controller_port_device,
        reset,
        run,
        load_game,
        unload_game,
        get_memory_data,
        get_memory_size,
        serialize_size,
        serialize,
        unserialize,
    }
}

fn script(f: impl FnOnce(&mut Script)) {
    f(&mut fake().script);
}

fn open() -> Result<Host, OpenError> {
    Host::start(
        Core::with_entry_points(None, entry_points()),
        State::new(c"/bios".to_owned(), c"/saves".to_owned()),
    )
}

fn loaded() -> Host {
    script(|s| {
        s.on_set_environment = Some(|cb| {
            let mut yes = true;
            assert!(cb.env(RETRO_ENVIRONMENT_SET_SUPPORT_NO_GAME, &raw mut yes));
        });
    });
    let mut host = open().unwrap();
    host.load_game(None).unwrap();
    host
}

#[test]
fn a_wrong_api_version_is_refused() {
    script(|s| s.api_version = RETRO_API_VERSION + 1);
    assert!(matches!(
        open(),
        Err(OpenError::ApiVersion { found, expected }) if found == RETRO_API_VERSION + 1 && expected == RETRO_API_VERSION
    ));
    assert!(seen().calls.is_empty(), "nothing is called after the check");
}

#[test]
fn open_and_drop_call_the_core_in_order() {
    let host = open().unwrap();
    let info = host.system_info();
    assert_eq!(info.name, "fake");
    assert_eq!(info.version, "1.0");
    assert_eq!(info.extensions, ["nes", "fds"]);
    drop(host);
    assert_eq!(
        seen().calls,
        ["set_environment", "set_video_refresh", "init", "deinit"]
    );
}

#[test]
fn load_and_drop_call_the_core_in_order() {
    let host = loaded();
    assert!(seen().game_was_null);
    drop(host);
    assert_eq!(
        seen().calls,
        [
            "set_environment",
            "set_video_refresh",
            "init",
            "load_game",
            "port 0 device 1",
            "port 1 device 1",
            "port 2 device 1",
            "port 3 device 1",
            "unload_game",
            "deinit"
        ]
    );
}

#[test]
fn no_content_needs_support_for_no_game() {
    let mut host = open().unwrap();
    assert!(matches!(host.load_game(None), Err(LoadError::NoContent)));
    assert!(!seen().calls.contains(&"load_game".to_owned()));
}

#[test]
fn plain_content_gives_the_core_path_and_data() {
    let dir = std::env::temp_dir().join(format!("neptron-libretro-fake-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let rom = dir.join("game.nes");
    std::fs::write(&rom, b"NES\x1a rom").unwrap();
    let mut host = open().unwrap();
    let exts = ["nes".to_owned()];
    let av = host
        .load_game(Some(ContentRequest {
            path: &rom,
            extensions: &exts,
        }))
        .unwrap();
    assert_eq!(av.geometry.base_width, 256);
    assert_eq!(av.timing.fps_mhz, 60_000);
    let seen = seen();
    assert_eq!(seen.path.as_deref(), rom.to_str());
    assert_eq!(seen.data.as_deref(), Some(&b"NES\x1a rom"[..]));
    assert!(matches!(
        host.load_game(None),
        Err(LoadError::GameAlreadyLoaded)
    ));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_refused_load_keeps_the_host_open_with_the_core_log() {
    script(|s| {
        s.load_result = false;
        s.need_fullpath = true;
        s.on_load = Some(|cb| {
            let mut log = retro_log_callback { log: None };
            assert!(cb.env(RETRO_ENVIRONMENT_GET_LOG_INTERFACE, &raw mut log));
            // SAFETY: the host's log function, with a format that takes one
            // C string and one int.
            unsafe {
                log.log.unwrap()(
                    RETRO_LOG_ERROR,
                    c"bad %s: %d\n".as_ptr(),
                    c"header".as_ptr(),
                    42,
                )
            };
        });
    });
    let mut host = open().unwrap();
    let exts = ["nes".to_owned()];
    let request = ContentRequest {
        path: Path::new("/no/such/rom.nes"),
        extensions: &exts,
    };
    assert!(matches!(
        host.load_game(Some(request)),
        Err(LoadError::Refused)
    ));
    let seen = seen();
    assert_eq!(seen.path.as_deref(), Some("/no/such/rom.nes"));
    assert_eq!(seen.data, None, "need_fullpath: no data");
    let logs = host.logs();
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0].source, LogSource::Core);
    assert_eq!(logs[0].level, LogLevel::Error);
    assert_eq!(logs[0].text, "bad header: 42");
    assert!(matches!(host.run_frame(), Err(RunError::NoGame)));
}

#[test]
fn the_error_line_of_a_noisy_load_survives_the_full_queue() {
    script(|s| {
        s.load_result = false;
        s.need_fullpath = true;
        s.on_load = Some(|cb| {
            let mut log = retro_log_callback { log: None };
            assert!(cb.env(RETRO_ENVIRONMENT_GET_LOG_INTERFACE, &raw mut log));
            let log = log.log.unwrap();
            for _ in 0..crate::LOG_CAPACITY + 10 {
                // SAFETY: the host's log function, with a format that takes
                // no argument.
                unsafe { log(RETRO_LOG_DEBUG, c"noise\n".as_ptr()) };
            }
            // SAFETY: as above.
            unsafe { log(RETRO_LOG_ERROR, c"HDD: game.chd not found\n".as_ptr()) };
        });
    });
    let mut host = open().unwrap();
    let exts = ["nes".to_owned()];
    let request = ContentRequest {
        path: Path::new("/no/such/rom.nes"),
        extensions: &exts,
    };
    assert!(matches!(
        host.load_game(Some(request)),
        Err(LoadError::Refused)
    ));
    assert_eq!(host.logs().len(), crate::LOG_CAPACITY);
    assert!(host.dropped_logs() >= 11, "{}", host.dropped_logs());
    let errors: Vec<_> = host.error_logs().iter().map(|l| l.text.clone()).collect();
    assert_eq!(errors, ["HDD: game.chd not found"]);
}

#[test]
fn invalid_av_info_unloads_the_game() {
    script(|s| {
        s.av.timing.fps = f64::NAN;
        s.on_set_environment = Some(|cb| {
            let mut yes = true;
            assert!(cb.env(RETRO_ENVIRONMENT_SET_SUPPORT_NO_GAME, &raw mut yes));
        });
    });
    let mut host = open().unwrap();
    assert!(matches!(
        host.load_game(None),
        Err(LoadError::InvalidAvInfo(
            crate::GeometryError::FrameRate { .. }
        ))
    ));
    assert!(seen().calls.contains(&"unload_game".to_owned()));
    assert!(matches!(host.run_frame(), Err(RunError::NoGame)));
}

#[test]
fn frames_are_copied_packed_and_checked() {
    script(|s| {
        s.on_run = Some(|cb| {
            let mut format = RETRO_PIXEL_FORMAT_XRGB8888;
            assert!(cb.env(RETRO_ENVIRONMENT_SET_PIXEL_FORMAT, &raw mut format));
            // Two rows of 2 pixels, 12 bytes apart: 4 bytes of padding.
            let mut frame = [0u8; 20];
            frame[..8].copy_from_slice(&[1; 8]);
            frame[8..12].copy_from_slice(&[0xEE; 4]);
            frame[12..20].copy_from_slice(&[2; 8]);
            cb.video(Some(&frame), 2, 2, 12);
        });
    });
    let mut host = loaded();
    let out = host.run_frame().unwrap();
    let Video::Frame(frame) = out.video else {
        panic!("no frame: {:?}", out.video)
    };
    assert_eq!(frame.format, PixelFormat::Xrgb8888);
    assert_eq!((frame.width, frame.height, frame.pitch), (2, 2, 8));
    assert_eq!(frame.data, [[1u8; 8], [2u8; 8]].concat());
    assert_eq!(
        out.events,
        [Event::PixelFormat(PixelFormat::Xrgb8888)],
        "the format changed during the frame"
    );
}

#[test]
fn hostile_frames_are_rejected_and_the_last_frame_stays() {
    script(|s| {
        s.on_run = Some(|cb| {
            let n = fake().seen.calls.len();
            fake().seen.calls.push("run".to_owned());
            let buf = [9u8; 2 * 320 * 241];
            match n % 6 {
                0 => cb.video(Some(&buf), 4, 4, 8),
                1 => cb.video(Some(&buf), 321, 1, 642),
                2 => cb.video(Some(&buf), 4, 4, 7),
                3 => cb.video(Some(&buf), 0, 4, 8),
                4 => cb.video(Some(&buf), 4, 4, usize::MAX),
                _ => cb.video(None, 4, 4, 8),
            }
        });
    });
    let mut host = loaded();
    fake().seen.calls.clear();
    let first = host.run_frame().unwrap().video;
    assert!(matches!(first, Video::Frame(f) if f.width == 4 && f.data == [9; 32]));
    let faults: Vec<Option<FrameFault>> = (0..4)
        .map(|_| match host.run_frame().unwrap().video {
            Video::Rejected(f) => Some(f),
            _ => None,
        })
        .collect();
    assert_eq!(
        faults,
        [
            Some(FrameFault::OverMaximum {
                width: 321,
                height: 1,
                max_width: 320,
                max_height: 240
            }),
            Some(FrameFault::PitchTooSmall {
                pitch: 7,
                row_bytes: 8
            }),
            Some(FrameFault::ZeroSize {
                width: 0,
                height: 4
            }),
            Some(FrameFault::PitchTooLarge {
                pitch: usize::MAX,
                limit: crate::MAX_PITCH_BYTES
            }),
        ]
    );
    let dupe = host.run_frame().unwrap().video;
    assert!(
        matches!(dupe, Video::Duplicate(Some(f)) if f.width == 4 && f.data == [9; 32]),
        "{dupe:?}"
    );
}

#[test]
fn audio_is_copied_and_bad_batches_are_dropped() {
    script(|s| {
        s.on_run = Some(|cb| {
            let samples: Vec<i16> = (0..8).collect();
            assert_eq!(cb.audio(samples.as_ptr(), 4), 4);
            cb.sample(100, -100);
            assert_eq!(cb.audio(std::ptr::null(), 5), 5);
            let bytes = [0u8; 9];
            let misaligned = bytes.as_ptr().wrapping_add(1).cast::<i16>();
            if !misaligned.is_aligned() {
                assert_eq!(cb.audio(misaligned, 2), 2);
            } else {
                assert_eq!(cb.audio(std::ptr::null(), 2), 2);
            }
            let many = vec![1i16; 2 * 5000];
            assert_eq!(cb.audio(many.as_ptr(), 5000), 5000);
        });
    });
    let mut host = loaded();
    let out = host.run_frame().unwrap();
    assert_eq!(out.audio[..10], [0, 1, 2, 3, 4, 5, 6, 7, 100, -100]);
    assert_eq!(out.audio.len(), 2 * 4096);
    assert_eq!(out.dropped.audio_frames, 5 + 2 + (5000 - (4096 - 5)));
}

#[test]
fn input_reads_the_pad_of_each_port() {
    script(|s| {
        s.on_run = Some(|cb| {
            let a = cb.input(0, RETRO_DEVICE_JOYPAD, 0, RETRO_DEVICE_ID_JOYPAD_A);
            let mask = cb.input(1, RETRO_DEVICE_JOYPAD, 0, RETRO_DEVICE_ID_JOYPAD_MASK);
            let x = cb.input(1, RETRO_DEVICE_ANALOG, 0, 0);
            let none = cb.input(7, RETRO_DEVICE_JOYPAD, 0, 0);
            fake().seen.calls.push(format!("{a} {mask} {x} {none}"));
        });
    });
    let mut host = loaded();
    let mut pad = Pad::default();
    pad.apply(neptron_types::Control::A, 1);
    host.set_pad(0, pad).unwrap();
    let pad1 = Pad {
        buttons: 0x0102,
        left: [-5, 0],
        right: [0, 0],
        triggers: [0, 0],
    };
    host.set_pad(1, pad1).unwrap();
    assert!(host.set_pad(crate::MAX_PORTS, pad).is_err());
    host.run_frame().unwrap();
    assert_eq!(seen().calls.last().unwrap(), "1 258 -5 0");
}

#[test]
fn events_of_load_and_reset_come_with_the_next_frame() {
    script(|s| {
        s.on_load = Some(|cb| {
            let mut msg = retro_message {
                msg: c"loaded".as_ptr(),
                frames: 1,
            };
            assert!(cb.env(RETRO_ENVIRONMENT_SET_MESSAGE, &raw mut msg));
        });
        s.on_reset = Some(|cb| {
            assert!(cb.env(RETRO_ENVIRONMENT_SHUTDOWN, std::ptr::null_mut::<u8>()));
        });
    });
    let mut host = loaded();
    let loaded_message = Event::Message {
        text: "loaded".to_owned(),
        frames: 1,
    };
    assert_eq!(host.run_frame().unwrap().events, [loaded_message]);
    assert!(host.run_frame().unwrap().events.is_empty());
    host.reset().unwrap();
    assert_eq!(host.run_frame().unwrap().events, [Event::Shutdown]);
    assert!(host.run_frame().unwrap().events.is_empty());
}

#[test]
fn environment_answers() {
    script(|s| {
        s.on_run = Some(|cb| {
            let mut out = Vec::new();
            let mut dupe = false;
            out.push(cb.env(RETRO_ENVIRONMENT_GET_CAN_DUPE, &raw mut dupe) && dupe);
            out.push(!cb.env(RETRO_ENVIRONMENT_GET_CAN_DUPE, std::ptr::null_mut::<bool>()));
            let mut dir: *const c_char = std::ptr::null();
            out.push(cb.env(RETRO_ENVIRONMENT_GET_SYSTEM_DIRECTORY, &raw mut dir));
            // SAFETY: the host gave a string that lives as long as it.
            out.push(unsafe { CStr::from_ptr(dir) } == c"/bios");
            out.push(cb.env(RETRO_ENVIRONMENT_GET_SAVE_DIRECTORY, &raw mut dir));
            // SAFETY: as above.
            out.push(unsafe { CStr::from_ptr(dir) } == c"/saves");
            let mut language = 99u32;
            out.push(cb.env(RETRO_ENVIRONMENT_GET_LANGUAGE, &raw mut language));
            out.push(language == RETRO_LANGUAGE_ENGLISH);
            let mut av = 0u32;
            out.push(cb.env(RETRO_ENVIRONMENT_GET_AUDIO_VIDEO_ENABLE, &raw mut av) && av == 3);
            out.push(cb.env(
                RETRO_ENVIRONMENT_GET_AUDIO_VIDEO_ENABLE,
                std::ptr::null_mut::<u32>(),
            ));
            out.push(cb.env(
                RETRO_ENVIRONMENT_GET_INPUT_BITMASKS,
                std::ptr::null_mut::<u8>(),
            ));
            let mut rotation = 1u32;
            out.push(cb.env(RETRO_ENVIRONMENT_SET_ROTATION, &raw mut rotation));
            let mut bad_rotation = 4u32;
            out.push(!cb.env(RETRO_ENVIRONMENT_SET_ROTATION, &raw mut bad_rotation));
            out.push(!cb.env(RETRO_ENVIRONMENT_SET_ROTATION, std::ptr::null_mut::<u32>()));
            out.push(!cb.env(0x24E54, std::ptr::null_mut::<u8>()));
            out.push(!cb.env(0x24E54, std::ptr::null_mut::<u8>()));
            let mut msg = retro_message {
                msg: c"Saved".as_ptr(),
                frames: 120,
            };
            out.push(cb.env(RETRO_ENVIRONMENT_SET_MESSAGE, &raw mut msg));
            let mut bad = retro_message {
                msg: std::ptr::null(),
                frames: 1,
            };
            out.push(!cb.env(RETRO_ENVIRONMENT_SET_MESSAGE, &raw mut bad));
            let mut format = 7u32;
            out.push(!cb.env(RETRO_ENVIRONMENT_SET_PIXEL_FORMAT, &raw mut format));
            let mut geometry = retro_game_geometry {
                base_width: 320,
                base_height: 240,
                max_width: 0,
                max_height: 0,
                aspect_ratio: f32::NAN,
            };
            out.push(cb.env(RETRO_ENVIRONMENT_SET_GEOMETRY, &raw mut geometry));
            out.push(!cb.env(RETRO_ENVIRONMENT_SET_GEOMETRY, std::ptr::null_mut::<u8>()));
            out.push(cb.env(RETRO_ENVIRONMENT_SHUTDOWN, std::ptr::null_mut::<u8>()));
            // A callback from another thread finds no host, and the host
            // notes the refusal for the log of the frame.
            let other = std::thread::scope(|s| {
                s.spawn(|| {
                    let mut d = false;
                    cb.env(RETRO_ENVIRONMENT_GET_CAN_DUPE, &raw mut d)
                })
                .join()
                .unwrap()
            });
            out.push(!other);
            let failed: Vec<usize> = (0..out.len()).filter(|&i| !out[i]).collect();
            fake().seen.calls.push(format!("failed {failed:?}"));
        });
    });
    let mut host = loaded();
    let out = host.run_frame().unwrap();
    assert_eq!(
        out.events,
        [
            Event::Rotation(Rotation::R90),
            Event::Refused(Refusal::Rotation { value: 4 }),
            Event::Message {
                text: "Saved".to_owned(),
                frames: 120
            },
            Event::Refused(Refusal::PixelFormat { value: 7 }),
            Event::Geometry(crate::GameGeometry {
                base_width: 320,
                base_height: 240,
                max_width: 320,
                max_height: 240,
                aspect_milli: 1333,
                aspect_from_core: false,
            }),
            Event::Shutdown,
        ]
    );
    let logs: Vec<_> = out.logs.iter().map(|l| (l.level, l.text.clone())).collect();
    assert_eq!(
        logs,
        [
            (
                LogLevel::Warn,
                "unknown environment call 0x24e54".to_owned()
            ),
            (
                LogLevel::Warn,
                "environment call 0x3 outside a call of the host refused".to_owned()
            ),
        ]
    );
    assert_eq!(seen().calls.last().unwrap(), "failed []");
    assert_eq!(host.rotation(), Rotation::R90);
}

#[test]
fn a_rotation_at_load_is_kept_with_no_event() {
    script(|s| {
        s.on_load = Some(|cb| {
            let mut rotation = 3u32;
            assert!(cb.env(RETRO_ENVIRONMENT_SET_ROTATION, &raw mut rotation));
            let mut bad = 9u32;
            assert!(!cb.env(RETRO_ENVIRONMENT_SET_ROTATION, &raw mut bad));
        });
    });
    let mut host = loaded();
    assert_eq!(host.rotation(), Rotation::R270);
    assert_eq!(
        host.run_frame().unwrap().events,
        [Event::Refused(Refusal::Rotation { value: 9 })],
        "the refusal of the load comes with the first frame"
    );
    assert_eq!(host.rotation(), Rotation::R270);
}

fn controller_type(desc: &'static std::ffi::CStr, id: u32) -> retro_controller_description {
    retro_controller_description {
        desc: desc.as_ptr(),
        id,
    }
}

/// The ports of the controller test: port 0 lists a pad and a subclass of
/// the analog device, port 1 only the pad, and the list ends after them.
static PORT0_TYPES: std::sync::LazyLock<SyncTypes<2>> = std::sync::LazyLock::new(|| {
    SyncTypes([
        controller_type(c"Pad", RETRO_DEVICE_JOYPAD),
        controller_type(c"Test DualShock", DUALSHOCK),
    ])
});
static PORT1_TYPES: std::sync::LazyLock<SyncTypes<1>> =
    std::sync::LazyLock::new(|| SyncTypes([controller_type(c"Pad", RETRO_DEVICE_JOYPAD)]));

/// `RETRO_DEVICE_SUBCLASS(RETRO_DEVICE_ANALOG, 0)`.
const DUALSHOCK: u32 = (1 << RETRO_DEVICE_TYPE_SHIFT) | RETRO_DEVICE_ANALOG;

/// Controller types that the hooks of the fake core share. The pointers
/// point to static strings, so the list can live in a static.
struct SyncTypes<const N: usize>([retro_controller_description; N]);
// SAFETY: the descriptions point only to static C strings, which never
// change, so a shared reference from any thread is sound.
unsafe impl<const N: usize> Sync for SyncTypes<N> {}
// SAFETY: as for `Sync`: the pointers are to static data.
unsafe impl<const N: usize> Send for SyncTypes<N> {}

fn give_controller_types(cb: &Callbacks) {
    let mut info = [
        retro_controller_info {
            types: PORT0_TYPES.0.as_ptr(),
            num_types: 2,
        },
        retro_controller_info {
            types: PORT1_TYPES.0.as_ptr(),
            num_types: 1,
        },
        retro_controller_info {
            types: std::ptr::null(),
            num_types: 0,
        },
    ];
    assert!(cb.env(RETRO_ENVIRONMENT_SET_CONTROLLER_INFO, info.as_mut_ptr()));
    assert!(!cb.env(
        RETRO_ENVIRONMENT_SET_CONTROLLER_INFO,
        std::ptr::null_mut::<retro_controller_info>()
    ));
}

#[test]
fn the_ports_get_the_wanted_device_where_the_core_lists_it() {
    script(|s| {
        s.on_set_environment = Some(|cb| {
            let mut yes = true;
            assert!(cb.env(RETRO_ENVIRONMENT_SET_SUPPORT_NO_GAME, &raw mut yes));
            give_controller_types(cb);
        });
    });
    let mut host = open().unwrap();
    let list: Vec<_> = host
        .controllers()
        .iter()
        .map(|c| (c.port, c.id, c.description.as_str()))
        .collect();
    assert_eq!(
        list,
        [
            (0, RETRO_DEVICE_JOYPAD, "Pad"),
            (0, DUALSHOCK, "Test DualShock"),
            (1, RETRO_DEVICE_JOYPAD, "Pad"),
        ]
    );
    host.set_pad_device(Some(DUALSHOCK));
    host.load_game(None).unwrap();
    let j = RETRO_DEVICE_JOYPAD;
    assert_eq!(host.port_devices(), [DUALSHOCK, j, j, j]);
    let calls = seen().calls;
    assert!(
        calls.contains(&format!("port 0 device {DUALSHOCK}")),
        "{calls:?}"
    );
    assert!(calls.contains(&"port 1 device 1".to_owned()), "{calls:?}");
    let warnings: Vec<_> = host
        .logs()
        .iter()
        .filter(|r| r.text.contains("lists no controller type"))
        .collect();
    assert_eq!(warnings.len(), 1, "{:?}", host.logs());
}

#[test]
fn with_no_wanted_device_every_port_gets_the_joypad() {
    script(|s| {
        s.on_set_environment = Some(|cb| {
            let mut yes = true;
            assert!(cb.env(RETRO_ENVIRONMENT_SET_SUPPORT_NO_GAME, &raw mut yes));
            give_controller_types(cb);
        });
    });
    let mut host = open().unwrap();
    host.load_game(None).unwrap();
    assert_eq!(host.port_devices(), [RETRO_DEVICE_JOYPAD; crate::MAX_PORTS]);
    assert!(host.logs().is_empty(), "{:?}", host.logs());
}

fn descriptor(id: u32, description: *const c_char) -> retro_input_descriptor {
    retro_input_descriptor {
        port: 0,
        device: RETRO_DEVICE_JOYPAD,
        index: 0,
        id,
        description,
    }
}

#[test]
fn input_descriptors_are_stored_and_bounded() {
    script(|s| {
        s.on_load = Some(|cb| {
            let mut list = [
                descriptor(RETRO_DEVICE_ID_JOYPAD_SELECT, c"Coin".as_ptr()),
                descriptor(RETRO_DEVICE_ID_JOYPAD_START, c"Start".as_ptr()),
                descriptor(0, std::ptr::null()),
                descriptor(RETRO_DEVICE_ID_JOYPAD_A, c"after the end".as_ptr()),
            ];
            assert!(cb.env(RETRO_ENVIRONMENT_SET_INPUT_DESCRIPTORS, list.as_mut_ptr()));
            assert!(!cb.env(
                RETRO_ENVIRONMENT_SET_INPUT_DESCRIPTORS,
                std::ptr::null_mut::<retro_input_descriptor>()
            ));
        });
        s.on_run = Some(|cb| {
            let mut long: Vec<_> = (0..crate::MAX_INPUT_DESCRIPTORS as u32 + 40)
                .map(|id| descriptor(id, c"Button".as_ptr()))
                .collect();
            long.push(descriptor(0, std::ptr::null()));
            assert!(cb.env(RETRO_ENVIRONMENT_SET_INPUT_DESCRIPTORS, long.as_mut_ptr()));
        });
    });
    let mut host = loaded();
    let list: Vec<_> = host
        .input_descriptors()
        .iter()
        .map(|d| (d.port, d.device, d.index, d.id, d.description.as_str()))
        .collect();
    assert_eq!(
        list,
        [
            (0, 1, 0, RETRO_DEVICE_ID_JOYPAD_SELECT, "Coin"),
            (0, 1, 0, RETRO_DEVICE_ID_JOYPAD_START, "Start"),
        ]
    );
    for _ in 0..2 {
        let out = host.run_frame().unwrap();
        assert!(out.events.is_empty(), "descriptors are not events");
    }
    assert_eq!(host.input_descriptors().len(), crate::MAX_INPUT_DESCRIPTORS);
    assert_eq!(host.input_descriptors()[255].id, 255);
}

#[test]
fn options_follow_the_version_0_api_too() {
    script(|s| {
        s.on_set_environment = Some(|cb| {
            let mut yes = true;
            assert!(cb.env(RETRO_ENVIRONMENT_SET_SUPPORT_NO_GAME, &raw mut yes));
            let mut version = 9u32;
            assert!(cb.env(RETRO_ENVIRONMENT_GET_CORE_OPTIONS_VERSION, &raw mut version));
            assert_eq!(version, 2);
            assert!(!cb.env(
                RETRO_ENVIRONMENT_SET_CORE_OPTIONS_V2,
                std::ptr::null_mut::<u8>()
            ));
            let mut vars = [
                retro_variable {
                    key: c"fake_region".as_ptr(),
                    value: c"Region; auto|ntsc|pal".as_ptr(),
                },
                retro_variable {
                    key: c"fake_broken".as_ptr(),
                    value: c"no separator".as_ptr(),
                },
                retro_variable {
                    key: std::ptr::null(),
                    value: std::ptr::null(),
                },
            ];
            assert!(cb.env(RETRO_ENVIRONMENT_SET_VARIABLES, vars.as_mut_ptr()));
            assert!(!cb.env(RETRO_ENVIRONMENT_SET_VARIABLES, std::ptr::null_mut::<u8>()));
        });
        s.on_run = Some(|cb| {
            let mut updated = false;
            assert!(cb.env(RETRO_ENVIRONMENT_GET_VARIABLE_UPDATE, &raw mut updated));
            let mut var = retro_variable {
                key: c"fake_region".as_ptr(),
                value: std::ptr::null(),
            };
            let found = cb.env(RETRO_ENVIRONMENT_GET_VARIABLE, &raw mut var);
            // SAFETY: the host gave a NUL-terminated value.
            let value = unsafe { CStr::from_ptr(var.value) }.to_string_lossy();
            let mut missing = retro_variable {
                key: c"fake_none".as_ptr(),
                value: c"stale".as_ptr(),
            };
            let none = cb.env(RETRO_ENVIRONMENT_GET_VARIABLE, &raw mut missing);
            let mut null_key = retro_variable {
                key: std::ptr::null(),
                value: std::ptr::null(),
            };
            let null = cb.env(RETRO_ENVIRONMENT_GET_VARIABLE, &raw mut null_key);
            fake().seen.calls.push(format!(
                "{updated} {found} {value} {none} {} {null}",
                missing.value.is_null()
            ));
        });
    });
    let mut host = open().unwrap();
    let logs: Vec<_> = host.logs().iter().map(|l| l.text.clone()).collect();
    assert_eq!(
        logs,
        ["core option fake_broken skipped: the declaration has no \"; \""]
    );
    let options = host.options();
    assert_eq!(options.len(), 1);
    assert_eq!(options[0].key(), "fake_region");
    assert_eq!(options[0].value(), "auto");
    host.set_option("fake_region", "pal").unwrap();
    assert!(matches!(
        host.set_option("fake_region", "secam"),
        Err(crate::OptionError::UnknownValue { .. })
    ));
    host.load_game(None).unwrap();
    host.run_frame().unwrap();
    assert_eq!(
        seen().calls.last().unwrap(),
        "true true pal false true false"
    );
    host.run_frame().unwrap();
    assert_eq!(
        seen().calls.last().unwrap(),
        "false true pal false true false"
    );
}

const NO_VALUE: retro_core_option_value = retro_core_option_value {
    value: std::ptr::null(),
    label: std::ptr::null(),
};

/// The values of a definition: `(value, label)` pairs, then null values.
fn option_values(
    list: &[(&'static CStr, Option<&'static CStr>)],
) -> [retro_core_option_value; 128] {
    let mut values = [NO_VALUE; 128];
    for (slot, (value, label)) in values.iter_mut().zip(list) {
        *slot = retro_core_option_value {
            value: value.as_ptr(),
            label: label.map_or(std::ptr::null(), |l| l.as_ptr()),
        };
    }
    values
}

fn v2_definition(
    key: &'static CStr,
    values: &[(&'static CStr, Option<&'static CStr>)],
    default: &'static CStr,
) -> retro_core_option_v2_definition {
    retro_core_option_v2_definition {
        key: key.as_ptr(),
        desc: c"Dithering".as_ptr(),
        desc_categorized: c"Dither".as_ptr(),
        info: c"The dot pattern.".as_ptr(),
        info_categorized: std::ptr::null(),
        category_key: c"video".as_ptr(),
        values: option_values(values),
        default_value: default.as_ptr(),
    }
}

/// The update display callback of the fake: it hides `fake_hidden` when
/// `fake_dither` is `off`, and shows it again otherwise.
unsafe extern "C" fn fake_display_callback() -> bool {
    record("display callback");
    let callbacks = fake().callbacks;
    let mut var = retro_variable {
        key: c"fake_dither".as_ptr(),
        value: std::ptr::null(),
    };
    assert!(callbacks.env(RETRO_ENVIRONMENT_GET_VARIABLE, &raw mut var));
    // SAFETY: the host gave a NUL-terminated value.
    let off = unsafe { CStr::from_ptr(var.value) } == c"off";
    let mut display = retro_core_option_display {
        key: c"fake_hidden".as_ptr(),
        visible: !off,
    };
    callbacks.env(RETRO_ENVIRONMENT_SET_CORE_OPTIONS_DISPLAY, &raw mut display)
}

#[test]
fn options_follow_the_version_2_api_with_labels_visibility_and_a_display_callback() {
    script(|s| {
        s.on_set_environment = Some(|cb| {
            let mut yes = true;
            assert!(cb.env(RETRO_ENVIRONMENT_SET_SUPPORT_NO_GAME, &raw mut yes));
            let mut definitions = [
                v2_definition(
                    c"fake_dither",
                    &[(c"off", Some(c"Off")), (c"on", None)],
                    c"on",
                ),
                v2_definition(c"fake_hidden", &[(c"a", None), (c"b", None)], c"a"),
                v2_definition(c"fake_empty", &[], c"a"),
                retro_core_option_v2_definition {
                    key: std::ptr::null(),
                    ..v2_definition(c"end", &[], c"a")
                },
            ];
            let mut options = retro_core_options_v2 {
                categories: std::ptr::null_mut(),
                definitions: definitions.as_mut_ptr(),
            };
            let mut intl = retro_core_options_v2_intl {
                us: &raw mut options,
                local: std::ptr::null_mut(),
            };
            assert!(
                !cb.env(RETRO_ENVIRONMENT_SET_CORE_OPTIONS_V2_INTL, &raw mut intl),
                "no categories"
            );
            let mut callback = retro_core_options_update_display_callback {
                callback: Some(fake_display_callback),
            };
            assert!(cb.env(
                RETRO_ENVIRONMENT_SET_CORE_OPTIONS_UPDATE_DISPLAY_CALLBACK,
                &raw mut callback
            ));
        });
    });
    let mut host = open().unwrap();
    let logs: Vec<_> = host.logs().iter().map(|l| l.text.clone()).collect();
    assert_eq!(
        logs,
        ["core option fake_empty skipped: the option has no value"]
    );
    let options = host.options();
    assert_eq!(options.len(), 2);
    assert_eq!(options[0].description(), "Dithering", "the plain text");
    assert_eq!(options[0].info(), "The dot pattern.");
    assert_eq!(options[0].value(), "on", "the default of the core");
    assert_eq!(options[0].label_of("off"), Some("Off"));
    assert!(options[1].is_visible());

    let callbacks = || {
        seen()
            .calls
            .iter()
            .filter(|c| *c == "display callback")
            .count()
    };
    host.set_option("fake_dither", "off").unwrap();
    assert_eq!(callbacks(), 1);
    assert!(!host.options()[1].is_visible(), "the core hid it");
    host.set_option("fake_dither", "off").unwrap();
    assert_eq!(callbacks(), 1, "no change, no callback");
    host.set_option("fake_dither", "on").unwrap();
    assert!(host.options()[1].is_visible());
}

#[test]
fn options_follow_the_version_1_api() {
    script(|s| {
        s.on_set_environment = Some(|cb| {
            let mut yes = true;
            assert!(cb.env(RETRO_ENVIRONMENT_SET_SUPPORT_NO_GAME, &raw mut yes));
            let mut definitions = [
                retro_core_option_definition {
                    key: c"fake_v1".as_ptr(),
                    desc: c"Version 1".as_ptr(),
                    info: std::ptr::null(),
                    values: option_values(&[(c"x", None), (c"y", Some(c"Why"))]),
                    default_value: c"y".as_ptr(),
                },
                retro_core_option_definition {
                    key: std::ptr::null(),
                    desc: std::ptr::null(),
                    info: std::ptr::null(),
                    values: [NO_VALUE; 128],
                    default_value: std::ptr::null(),
                },
            ];
            let mut intl = retro_core_options_intl {
                us: definitions.as_mut_ptr(),
                local: std::ptr::null_mut(),
            };
            assert!(cb.env(RETRO_ENVIRONMENT_SET_CORE_OPTIONS_INTL, &raw mut intl));
            assert!(cb.env(RETRO_ENVIRONMENT_SET_CORE_OPTIONS, definitions.as_mut_ptr()));
            assert!(!cb.env(
                RETRO_ENVIRONMENT_SET_CORE_OPTIONS,
                std::ptr::null_mut::<u8>()
            ));
            let mut display = retro_core_option_display {
                key: c"fake_v1".as_ptr(),
                visible: false,
            };
            assert!(cb.env(RETRO_ENVIRONMENT_SET_CORE_OPTIONS_DISPLAY, &raw mut display));
        });
    });
    let host = open().unwrap();
    assert!(host.logs().is_empty(), "{:?}", host.logs());
    let option = &host.options()[0];
    assert_eq!(option.value(), "y");
    assert_eq!(option.info(), "");
    assert_eq!(option.label_of("y"), Some("Why"));
    assert!(!option.is_visible());
}

/// Declares one option and reads it back, as FinalBurn Neo does inside
/// `retro_load_game`.
fn declare_and_read_dip(cb: &Callbacks) {
    let mut vars = [
        retro_variable {
            key: c"fake_dip".as_ptr(),
            value: c"DIP; off|on".as_ptr(),
        },
        retro_variable {
            key: std::ptr::null(),
            value: std::ptr::null(),
        },
    ];
    assert!(cb.env(RETRO_ENVIRONMENT_SET_VARIABLES, vars.as_mut_ptr()));
    let mut var = retro_variable {
        key: c"fake_dip".as_ptr(),
        value: std::ptr::null(),
    };
    assert!(cb.env(RETRO_ENVIRONMENT_GET_VARIABLE, &raw mut var));
    // SAFETY: the host gave a NUL-terminated value.
    let value = unsafe { CStr::from_ptr(var.value) }.to_string_lossy();
    fake().seen.calls.push(format!("dip {value}"));
}

/// PCSX ReARMed declares its options with the environment and reads some
/// of them only in `retro_init`: the values held at the open reach it.
#[test]
fn held_values_reach_a_core_that_reads_them_in_init() {
    script(|s| {
        s.on_set_environment = Some(|cb| {
            let mut vars = [
                retro_variable {
                    key: c"fake_logo".as_ptr(),
                    value: c"Logo; off|on".as_ptr(),
                },
                retro_variable {
                    key: std::ptr::null(),
                    value: std::ptr::null(),
                },
            ];
            assert!(cb.env(RETRO_ENVIRONMENT_SET_VARIABLES, vars.as_mut_ptr()));
        });
        s.on_init = Some(|cb| {
            let mut var = retro_variable {
                key: c"fake_logo".as_ptr(),
                value: std::ptr::null(),
            };
            assert!(cb.env(RETRO_ENVIRONMENT_GET_VARIABLE, &raw mut var));
            // SAFETY: the host gave a NUL-terminated value.
            let value = unsafe { CStr::from_ptr(var.value) }.to_string_lossy();
            fake().seen.calls.push(format!("init logo {value}"));
        });
    });
    let mut state = State::new(c"/bios".to_owned(), c"/saves".to_owned());
    state.hold_options(&[("fake_logo".to_owned(), "on".to_owned())]);
    let host = Host::start(Core::with_entry_points(None, entry_points()), state).unwrap();
    assert!(
        seen().calls.contains(&"init logo on".to_owned()),
        "{:?}",
        seen().calls
    );
    assert_eq!(host.options()[0].value(), "on");
}

#[test]
fn held_values_reach_a_core_that_declares_its_options_at_load() {
    script(|s| {
        s.on_set_environment = Some(|cb| {
            let mut yes = true;
            assert!(cb.env(RETRO_ENVIRONMENT_SET_SUPPORT_NO_GAME, &raw mut yes));
        });
        s.on_load = Some(declare_and_read_dip);
        s.on_run = Some(|cb| {
            let mut updated = true;
            assert!(cb.env(RETRO_ENVIRONMENT_GET_VARIABLE_UPDATE, &raw mut updated));
            fake().seen.calls.push(format!("updated {updated}"));
        });
    });
    let mut host = open().unwrap();
    assert!(host.options().is_empty());
    let held = [
        ("fake_dip".to_owned(), "on".to_owned()),
        ("fake_region".to_owned(), "pal".to_owned()),
    ];
    host.hold_options(&held);
    assert_eq!(host.held_option_report().len(), 2, "nothing declared yet");
    host.load_game(None).unwrap();
    assert!(seen().calls.contains(&"dip on".to_owned()));
    assert_eq!(host.options()[0].value(), "on");
    assert_eq!(
        host.held_option_report(),
        [crate::OptionError::UnknownKey {
            key: "fake_region".to_owned()
        }]
    );
    host.run_frame().unwrap();
    assert_eq!(seen().calls.last().unwrap(), "updated false");
}

fn write_zip(name: &str, entries: &[crate::zip::tests::TestEntry<'_>]) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("neptron-libretro-fake-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, crate::zip::tests::build(entries)).unwrap();
    path
}

/// Reads the extended content information as FCEUmm and Genesis Plus GX
/// do, and records it.
fn record_game_info_ext(cb: &Callbacks) {
    let mut info: *const retro_game_info_ext = std::ptr::null();
    let found = cb.env(RETRO_ENVIRONMENT_GET_GAME_INFO_EXT, &raw mut info);
    let text = if found {
        // SAFETY: the host gave a pointer to extended content information
        // whose strings and data live until `retro_unload_game`.
        unsafe {
            let i = &*info;
            let s = |p: *const c_char| {
                if p.is_null() {
                    "-".to_owned()
                } else {
                    CStr::from_ptr(p).to_string_lossy().into_owned()
                }
            };
            let data = std::slice::from_raw_parts(i.data.cast::<u8>(), i.size);
            format!(
                "{} | {} | {} | {} | {} | {} | {} {} {}",
                s(i.full_path),
                s(i.archive_path),
                s(i.archive_file),
                s(i.dir).rsplit('/').next().unwrap_or_default(),
                s(i.name),
                s(i.ext),
                String::from_utf8_lossy(data),
                i.file_in_archive,
                i.persistent_data
            )
        }
    } else {
        "no info".to_owned()
    };
    fake().seen.calls.push(text);
}

/// The record that `record_game_info_ext` made during the load.
fn info_record() -> String {
    seen()
        .calls
        .into_iter()
        .find(|c| c.contains(" | "))
        .unwrap_or_default()
}

#[test]
fn a_zip_entry_loads_for_a_core_that_takes_data() {
    use crate::zip::tests::TestEntry;
    script(|s| s.on_load = Some(record_game_info_ext));
    let zip = write_zip(
        "Game (USA).zip",
        &[
            TestEntry {
                name: "Game (USA).txt",
                data: b"notes",
                deflate: true,
            },
            TestEntry {
                name: "Game (USA).nes",
                data: b"NES\x1a from the archive",
                deflate: true,
            },
        ],
    );
    let mut host = open().unwrap();
    let exts = ["nes".to_owned()];
    host.load_game(Some(ContentRequest {
        path: &zip,
        extensions: &exts,
    }))
    .unwrap();
    let seen = seen();
    let text = zip.to_str().unwrap();
    assert_eq!(
        seen.path.as_deref(),
        Some(format!("{text}#Game (USA).nes").as_str())
    );
    assert_eq!(seen.data.as_deref(), Some(&b"NES\x1a from the archive"[..]));
    let dir = zip.parent().unwrap().file_name().unwrap().to_str().unwrap();
    assert_eq!(
        info_record(),
        format!(
            "{text}#Game (USA).nes | {text} | Game (USA).nes | {dir} | Game (USA) | nes | NES\x1a from the archive true true"
        )
    );
    std::fs::remove_file(zip).unwrap();
}

#[test]
fn a_content_override_lets_a_fullpath_core_take_a_zip() {
    use crate::zip::tests::TestEntry;
    script(|s| {
        s.need_fullpath = true;
        s.on_set_environment = Some(|cb| {
            let mut overrides = [
                retro_system_content_info_override {
                    extensions: c"fds|NES|unf".as_ptr(),
                    need_fullpath: false,
                    persistent_data: false,
                },
                retro_system_content_info_override {
                    extensions: std::ptr::null(),
                    need_fullpath: false,
                    persistent_data: false,
                },
            ];
            assert!(cb.env(
                RETRO_ENVIRONMENT_SET_CONTENT_INFO_OVERRIDE,
                overrides.as_mut_ptr()
            ));
            record_game_info_ext(cb);
        });
        s.on_load = Some(record_game_info_ext);
    });
    let zip = write_zip(
        "mario.zip",
        &[TestEntry {
            name: "mario.nes",
            data: b"mario",
            deflate: false,
        }],
    );
    let mut host = open().unwrap();
    assert!(
        seen().calls.contains(&"no info".to_owned()),
        "no content yet"
    );
    let exts = ["nes".to_owned()];
    host.load_game(Some(ContentRequest {
        path: &zip,
        extensions: &exts,
    }))
    .unwrap();
    assert_eq!(seen().data.as_deref(), Some(&b"mario"[..]));
    assert!(info_record().ends_with("| mario | nes | mario true true"));
    std::fs::remove_file(zip).unwrap();
}

#[test]
fn a_fullpath_core_without_an_override_cannot_take_a_zip() {
    use crate::zip::tests::TestEntry;
    script(|s| s.need_fullpath = true);
    let zip = write_zip(
        "game.zip",
        &[TestEntry {
            name: "game.nes",
            data: b"x",
            deflate: false,
        }],
    );
    let mut host = open().unwrap();
    let exts = ["nes".to_owned()];
    let result = host.load_game(Some(ContentRequest {
        path: &zip,
        extensions: &exts,
    }));
    assert!(matches!(
        result,
        Err(LoadError::ZipNeedsFullPath { entry, .. }) if entry == "game.nes"
    ));
    assert!(!seen().calls.contains(&"load_game".to_owned()));
    std::fs::remove_file(zip).unwrap();
}

#[test]
fn save_ram_round_trips_through_the_core() {
    let mut host = loaded();
    let loaded = host.load_save_ram(&[1, 2, 3, 4, 5, 6, 7, 8]).unwrap();
    assert_eq!(
        loaded,
        crate::SaveRamLoad {
            loaded: 8,
            file_len: 8,
            ram_len: 8
        }
    );
    assert_eq!(sram(), [1, 2, 3, 4, 5, 6, 7, 8]);
    SRAM[0].store(42, Ordering::Relaxed);
    let mut out = vec![99; 3];
    assert_eq!(host.copy_save_ram(&mut out).unwrap(), 8);
    assert_eq!(out, [42, 2, 3, 4, 5, 6, 7, 8]);
}

#[test]
fn a_save_file_of_another_size_loads_the_smaller_length() {
    let mut host = loaded();
    host.load_save_ram(&[9; 8]).unwrap();
    let short = host.load_save_ram(&[1, 2, 3]).unwrap();
    assert_eq!((short.loaded, short.file_len, short.ram_len), (3, 3, 8));
    assert_eq!(sram(), [1, 2, 3, 9, 9, 9, 9, 9], "the rest stays");
    let long = host.load_save_ram(&[7; 20]).unwrap();
    assert_eq!((long.loaded, long.file_len, long.ram_len), (8, 20, 8));
    assert_eq!(sram(), [7; 8]);
}

#[test]
fn save_ram_checks_the_core_values() {
    let mut host = open().unwrap();
    let mut out = Vec::new();
    assert_eq!(
        host.copy_save_ram(&mut out),
        Err(crate::SaveRamError::NoGame)
    );
    drop(host);
    let mut host = loaded();
    script(|s| s.memory_size = 0);
    assert_eq!(host.copy_save_ram(&mut out), Ok(0));
    assert_eq!(host.load_save_ram(&[1]).unwrap().loaded, 0);
    script(|s| s.memory_size = crate::MAX_SAVE_RAM_BYTES + 1);
    assert_eq!(
        host.copy_save_ram(&mut out),
        Err(crate::SaveRamError::TooLarge {
            size: crate::MAX_SAVE_RAM_BYTES + 1,
            limit: crate::MAX_SAVE_RAM_BYTES
        })
    );
    assert!(host.load_save_ram(&[1]).is_err(), "nothing is written");
    assert_eq!(sram(), [0; 8]);
}

#[test]
fn a_lost_state_still_unloads_and_deinits_the_core() {
    let mut host = loaded();
    host.lose_state();
    assert!(matches!(host.run_frame(), Err(RunError::HostPoisoned)));
    drop(host);
    let calls = seen().calls;
    let tail = &calls[calls.len() - 2..];
    assert_eq!(tail, ["unload_game", "deinit"]);
}

#[test]
fn a_hardware_frame_marker_is_rejected() {
    script(|s| {
        s.on_run = Some(|cb| {
            // SAFETY: the host must refuse the marker without reading it.
            unsafe {
                (cb.video_refresh.unwrap())(usize::MAX as *const c_void, 320, 240, 0);
            }
        });
    });
    let mut host = loaded();
    assert_eq!(
        host.run_frame().unwrap().video,
        Video::Rejected(FrameFault::HardwareFrame)
    );
}

#[test]
fn a_core_with_no_states_says_so() {
    let mut host = loaded();
    let mut out = Vec::new();
    assert_eq!(host.state_size(), Err(crate::StateError::NoStates));
    assert_eq!(host.save_state(&mut out), Err(crate::StateError::NoStates));
    assert_eq!(host.load_state(&mut out), Err(crate::StateError::NoStates));
    assert!(!seen().calls.iter().any(|c| c.starts_with("serialize ")));
}

#[test]
fn states_need_a_game() {
    script(|s| s.state_size = 32);
    let mut host = open().unwrap();
    assert_eq!(host.state_size(), Err(crate::StateError::NoGame));
}

#[test]
fn a_state_goes_round_through_the_core() {
    script(|s| s.state_size = 32);
    let mut host = loaded();
    host.load_save_ram(&[1, 2, 3, 4, 5, 6, 7, 8]).unwrap();
    let mut state = Vec::with_capacity(32);
    let before = state.as_ptr();
    assert_eq!(host.save_state(&mut state), Ok(32));
    assert_eq!(state.as_ptr(), before, "a buffer with room does not grow");
    assert_eq!(&state[..9], &[1, 2, 3, 4, 5, 6, 7, 8, 0xA5]);
    host.load_save_ram(&[0; 8]).unwrap();
    host.load_state(&mut state).unwrap();
    let mut ram = Vec::new();
    host.copy_save_ram(&mut ram).unwrap();
    assert_eq!(ram, [1, 2, 3, 4, 5, 6, 7, 8]);
    assert_eq!(seen().unserialized[0].0, 32);
}

/// A short state reaches the core padded to the size it reports, and the
/// caller gets its own length back. A long one goes as it is.
#[test]
fn a_short_state_is_padded_and_a_long_one_is_not_cut() {
    script(|s| s.state_size = 32);
    let mut host = loaded();
    let mut short = vec![9; 10];
    host.load_state(&mut short).unwrap();
    assert_eq!(short, [9; 10]);
    let mut long = vec![7; 40];
    host.load_state(&mut long).unwrap();
    let got = seen().unserialized;
    assert_eq!(got[0].0, 32);
    assert_eq!(&got[0].1[..12], &[9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 0, 0]);
    assert_eq!(got[1].0, 40);
}

#[test]
fn a_refused_state_is_an_error() {
    script(|s| {
        s.state_size = 16;
        s.state_result = false;
    });
    let mut host = loaded();
    let mut state = vec![1; 16];
    assert_eq!(host.load_state(&mut state), Err(crate::StateError::Refused));
    assert_eq!(host.save_state(&mut state), Err(crate::StateError::Refused));
    assert!(state.is_empty());
}

#[test]
fn a_huge_state_size_is_refused_before_any_buffer() {
    script(|s| s.state_size = crate::MAX_CORE_STATE_BYTES + 1);
    let mut host = loaded();
    let mut out = Vec::new();
    assert!(matches!(
        host.save_state(&mut out),
        Err(crate::StateError::TooLarge { .. })
    ));
    assert_eq!(out.capacity(), 0);
}

#[test]
fn the_host_answers_the_state_calls() {
    script(|s| {
        s.on_init = Some(|cb| {
            let mut quirks = u64::from(
                RETRO_SERIALIZATION_QUIRK_CORE_VARIABLE_SIZE
                    | RETRO_SERIALIZATION_QUIRK_FRONT_VARIABLE_SIZE
                    | RETRO_SERIALIZATION_QUIRK_PLATFORM_DEPENDENT,
            );
            assert!(cb.env(RETRO_ENVIRONMENT_SET_SERIALIZATION_QUIRKS, &raw mut quirks));
            assert_eq!(
                quirks,
                u64::from(
                    RETRO_SERIALIZATION_QUIRK_CORE_VARIABLE_SIZE
                        | RETRO_SERIALIZATION_QUIRK_PLATFORM_DEPENDENT
                ),
                "the host takes no front variable size"
            );
            assert!(!cb.env(
                RETRO_ENVIRONMENT_SET_SERIALIZATION_QUIRKS,
                std::ptr::null_mut::<u64>()
            ));
            let mut context: retro_savestate_context = RETRO_SAVESTATE_CONTEXT_UNKNOWN;
            assert!(cb.env(RETRO_ENVIRONMENT_GET_SAVESTATE_CONTEXT, &raw mut context));
            assert_eq!(context, RETRO_SAVESTATE_CONTEXT_NORMAL);
            assert!(cb.env(
                RETRO_ENVIRONMENT_GET_SAVESTATE_CONTEXT,
                std::ptr::null_mut::<c_void>()
            ));
        });
    });
    let host = open().unwrap();
    let quirks = host.serialization_quirks();
    assert!(quirks.platform_bound() && quirks.variable_size() && !quirks.unusable());
}
