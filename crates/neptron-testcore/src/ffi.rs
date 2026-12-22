//! The exported libretro entry points, and the calls into the frontend.
//!
//! This is the only module with `unsafe` code. Every other module of the
//! crate forbids it.
//!
//! **Global state.** The libretro API has no instance handle, so the core
//! keeps its state in one static, [`GLOBAL`], behind a `Mutex`. libretro.h
//! says that the frontend calls a core from one thread; the mutex keeps the
//! state sound also when a frontend breaks that rule. No lock is held while
//! the core calls into the frontend, so a frontend callback can call back into
//! the core. A call that finds the lock taken (a second thread) does nothing
//! and returns the default value.
//!
//! **Callbacks.** The six `retro_set_*` functions are `unsafe`: their caller
//! promises that each callback conforms to libretro.h for as long as the core
//! is loaded. Every later call into a callback relies on that promise. The
//! other entry points need no promise beyond the types of their arguments,
//! except the two that write through a pointer, which say so.
//!
//! **Panics.** No panic crosses the `extern "C"` boundary. Every entry point
//! runs its body in `catch_unwind`. After a panic the core is dead for the
//! life of the process: [`FAILED`] is set, and every later call does nothing
//! and returns the default value. With `panic = "abort"` a panic ends the
//! process instead, which is also safe.

use std::ffi::{CStr, CString, c_char, c_uint, c_void};
use std::io::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use neptron_libretro_sys::*;

use crate::gl_card::{
    GL_BLEND, GL_COLOR_BUFFER_BIT, GL_FRAMEBUFFER, GL_FUNCTIONS, GL_NO_ERROR, GL_SCISSOR_TEST,
    gl_card,
};
use crate::model::{Core, Request, Step, UNKNOWN_ENVIRONMENT_COMMAND, Video};
use crate::options::{
    CORE_OPTIONS, RESTART_KEY, V2_OPTIONS, VALUE_NOT_LISTED, VALUE_NOT_SET, restart_visible,
    scale_of, value_code,
};
use crate::pads::{CONTROLLER_PORTS, CONTROLLER_TYPES, DESCRIPTORS, InputReport};
use crate::script::{
    AudioMode, AvInfo, Geometry, HwContext, HwRender, LoadOutcome, LogLevel, OptionTiming,
    PixelFormat, Script, Size,
};

/// `RETRO_HW_FRAME_BUFFER_VALID` of libretro.h, `(void *)-1`. bindgen does
/// not translate the pointer macro.
const RETRO_HW_FRAME_BUFFER_VALID: *const c_void = usize::MAX as *const c_void;

/// The callbacks that the frontend gives the core.
#[derive(Debug, Clone, Copy)]
struct Callbacks {
    environment: retro_environment_t,
    video_refresh: retro_video_refresh_t,
    audio_sample: retro_audio_sample_t,
    audio_sample_batch: retro_audio_sample_batch_t,
    input_poll: retro_input_poll_t,
    input_state: retro_input_state_t,
    log: retro_log_printf_t,
    /// The two callbacks of an accepted `SET_HW_RENDER`.
    hw: Option<HwFrontend>,
    /// The GL functions, from `context_reset` to `context_destroy`.
    gl: Option<Gl>,
}

impl Callbacks {
    const NONE: Self = Self {
        environment: None,
        video_refresh: None,
        audio_sample: None,
        audio_sample_batch: None,
        input_poll: None,
        input_state: None,
        log: None,
        hw: None,
        gl: None,
    };
}

/// The callbacks that the frontend writes into `retro_hw_render_callback`.
#[derive(Debug, Clone, Copy)]
struct HwFrontend {
    framebuffer: unsafe extern "C" fn() -> usize,
    proc_address: unsafe extern "C" fn(*const c_char) -> retro_proc_address_t,
}

/// The GL functions of the card, in the order of [`GL_FUNCTIONS`].
#[derive(Debug, Clone, Copy)]
struct Gl {
    bind_framebuffer: unsafe extern "C" fn(u32, u32),
    viewport: unsafe extern "C" fn(i32, i32, i32, i32),
    enable: unsafe extern "C" fn(u32),
    disable: unsafe extern "C" fn(u32),
    scissor: unsafe extern "C" fn(i32, i32, i32, i32),
    clear_color: unsafe extern "C" fn(f32, f32, f32, f32),
    clear: unsafe extern "C" fn(u32),
    get_error: unsafe extern "C" fn() -> u32,
}

/// `retro_hw_render_callback` with its `bool` fields as bytes, so that any
/// byte the frontend writes back is a valid value.
#[repr(C)]
#[derive(Clone, Copy)]
struct HwRenderBytes {
    context_type: retro_hw_context_type,
    context_reset: retro_hw_context_reset_t,
    get_current_framebuffer: retro_hw_get_current_framebuffer_t,
    get_proc_address: retro_hw_get_proc_address_t,
    depth: u8,
    stencil: u8,
    bottom_left_origin: u8,
    version_major: u32,
    version_minor: u32,
    cache_context: u8,
    context_destroy: retro_hw_context_reset_t,
    debug_context: u8,
}

const _: () = {
    use std::mem::offset_of;
    type C = retro_hw_render_callback;
    type B = HwRenderBytes;
    assert!(size_of::<B>() == size_of::<C>() && align_of::<B>() == align_of::<C>());
    assert!(offset_of!(B, get_current_framebuffer) == offset_of!(C, get_current_framebuffer));
    assert!(offset_of!(B, get_proc_address) == offset_of!(C, get_proc_address));
    assert!(offset_of!(B, depth) == offset_of!(C, depth));
    assert!(offset_of!(B, bottom_left_origin) == offset_of!(C, bottom_left_origin));
    assert!(offset_of!(B, version_major) == offset_of!(C, version_major));
    assert!(offset_of!(B, cache_context) == offset_of!(C, cache_context));
    assert!(offset_of!(B, context_destroy) == offset_of!(C, context_destroy));
    assert!(offset_of!(B, debug_context) == offset_of!(C, debug_context));
};

/// All state of the core.
struct Global {
    callbacks: Callbacks,
    core: Option<Core>,
    drive: Drive,
    /// The device of each port, from `retro_set_controller_port_device`.
    devices: [c_uint; CONTROLLER_PORTS],
    /// The last report of a script with `controllers`.
    report: Option<InputReport>,
}

/// The discs of the disc control interface: how many, the one in the
/// drive, and the tray.
#[derive(Debug, Clone, Copy)]
struct Drive {
    count: c_uint,
    index: c_uint,
    open: bool,
}

/// The most discs that the frontend can add.
const DRIVE_MAX_DISCS: c_uint = 64;

static GLOBAL: Mutex<Global> = Mutex::new(Global {
    callbacks: Callbacks::NONE,
    core: None,
    drive: Drive {
        count: 0,
        index: 0,
        open: false,
    },
    devices: [RETRO_DEVICE_JOYPAD; CONTROLLER_PORTS],
    report: None,
});

static FAILED: AtomicBool = AtomicBool::new(false);

const LIBRARY_NAME: &[u8] = b"neptron-testcore\0";
const LIBRARY_VERSION: &[u8] = concat!(env!("CARGO_PKG_VERSION"), "\0").as_bytes();
const VALID_EXTENSIONS: &[u8] = b"ntc\0";
const JOYPAD_BUTTONS: c_uint = 16;
// The C form of `CORE_OPTIONS`, `LOAD_OPTION` and `SCALE_OPTION`, in the
// order of `options::option`; a test checks that both say the same.
const OPTION_KEYS: [&CStr; 4] = [
    c"neptron_testcore_mode",
    c"neptron_testcore_level",
    c"neptron_testcore_dip",
    c"neptron_testcore_scale",
];
const OPTION_DECLARATIONS: [&CStr; 4] = [
    c"Test mode; alpha|beta|gamma",
    c"Test level; 1|2|3",
    c"Test DIP; off|on",
    c"Test internal resolution; 1|2|3|4",
];
/// The options of `options load`: all but `SCALE_OPTION`.
const LOAD_OPTIONS: usize = 3;
/// The index of `SCALE_OPTION`.
const SCALE_INDEX: usize = 3;

// Each export coerces to the function pointer type of the header only when
// its signature matches.
const _: RetroSetEnvironmentFn = retro_set_environment;
const _: RetroSetVideoRefreshFn = retro_set_video_refresh;
const _: RetroSetAudioSampleFn = retro_set_audio_sample;
const _: RetroSetAudioSampleBatchFn = retro_set_audio_sample_batch;
const _: RetroSetInputPollFn = retro_set_input_poll;
const _: RetroSetInputStateFn = retro_set_input_state;
const _: RetroInitFn = retro_init;
const _: RetroDeinitFn = retro_deinit;
const _: RetroApiVersionFn = retro_api_version;
const _: RetroGetSystemInfoFn = retro_get_system_info;
const _: RetroGetSystemAvInfoFn = retro_get_system_av_info;
const _: RetroSetControllerPortDeviceFn = retro_set_controller_port_device;
const _: RetroResetFn = retro_reset;
const _: RetroRunFn = retro_run;
const _: RetroSerializeSizeFn = retro_serialize_size;
const _: RetroSerializeFn = retro_serialize;
const _: RetroUnserializeFn = retro_unserialize;
const _: RetroCheatResetFn = retro_cheat_reset;
const _: RetroCheatSetFn = retro_cheat_set;
const _: RetroLoadGameFn = retro_load_game;
const _: RetroLoadGameSpecialFn = retro_load_game_special;
const _: RetroUnloadGameFn = retro_unload_game;
const _: RetroGetRegionFn = retro_get_region;
const _: RetroGetMemoryDataFn = retro_get_memory_data;
const _: RetroGetMemorySizeFn = retro_get_memory_size;

/// Stores the environment callback, declares that the core runs without
/// content, asks for the log interface, and declares the core options.
///
/// # Safety
///
/// `cb` is null, or a function that conforms to libretro.h for as long as
/// the core is loaded. The core stores it and calls it from later entry
/// points. The log interface that `cb` returns conforms to libretro.h for
/// as long as the core is loaded too.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn retro_set_environment(cb: retro_environment_t) {
    guarded((), || {
        let callbacks = with_global(|g| {
            g.callbacks.environment = cb;
            g.callbacks
        })
        .unwrap_or(Callbacks::NONE);
        let mut no_game = true;
        env(
            &callbacks,
            RETRO_ENVIRONMENT_SET_SUPPORT_NO_GAME,
            &raw mut no_game,
        );
        let mut log = retro_log_callback { log: None };
        if env(
            &callbacks,
            RETRO_ENVIRONMENT_GET_LOG_INTERFACE,
            &raw mut log,
        ) {
            with_global(|g| g.callbacks.log = log.log);
        }
        declare_options(&callbacks, CORE_OPTIONS.len());
    });
}

/// Stores the video callback.
///
/// # Safety
///
/// `cb` is null, or a function that conforms to libretro.h for as long as
/// the core is loaded. The core stores it and calls it from later entry
/// points.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn retro_set_video_refresh(cb: retro_video_refresh_t) {
    update(|g| g.callbacks.video_refresh = cb);
}

/// Stores the single-sample audio callback.
///
/// # Safety
///
/// `cb` is null, or a function that conforms to libretro.h for as long as
/// the core is loaded. The core stores it and calls it from later entry
/// points.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn retro_set_audio_sample(cb: retro_audio_sample_t) {
    update(|g| g.callbacks.audio_sample = cb);
}

/// Stores the batch audio callback.
///
/// # Safety
///
/// `cb` is null, or a function that conforms to libretro.h for as long as
/// the core is loaded. The core stores it and calls it from later entry
/// points.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn retro_set_audio_sample_batch(cb: retro_audio_sample_batch_t) {
    update(|g| g.callbacks.audio_sample_batch = cb);
}

/// Stores the input poll callback.
///
/// # Safety
///
/// `cb` is null, or a function that conforms to libretro.h for as long as
/// the core is loaded. The core stores it and calls it from later entry
/// points.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn retro_set_input_poll(cb: retro_input_poll_t) {
    update(|g| g.callbacks.input_poll = cb);
}

/// Stores the input state callback.
///
/// # Safety
///
/// `cb` is null, or a function that conforms to libretro.h for as long as
/// the core is loaded. The core stores it and calls it from later entry
/// points.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn retro_set_input_state(cb: retro_input_state_t) {
    update(|g| g.callbacks.input_state = cb);
}

/// Does nothing: the core loads its script in `retro_load_game`.
#[unsafe(no_mangle)]
pub extern "C" fn retro_init() {}

/// Drops a loaded script.
#[unsafe(no_mangle)]
pub extern "C" fn retro_deinit() {
    update(|g| g.core = None);
}

/// Returns `RETRO_API_VERSION`.
#[unsafe(no_mangle)]
pub extern "C" fn retro_api_version() -> c_uint {
    RETRO_API_VERSION
}

/// Writes the name, the version and the content rules of the core.
///
/// # Safety
///
/// `info` is null or points to a writable `retro_system_info`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn retro_get_system_info(info: *mut retro_system_info) {
    if info.is_null() {
        return;
    }
    let value = retro_system_info {
        library_name: LIBRARY_NAME.as_ptr().cast(),
        library_version: LIBRARY_VERSION.as_ptr().cast(),
        valid_extensions: VALID_EXTENSIONS.as_ptr().cast(),
        need_fullpath: true,
        block_extract: false,
    };
    // SAFETY: `info` is not null, and the caller guarantees that it points to
    // a writable `retro_system_info`. `write_unaligned` needs no alignment.
    // The strings are static and end in NUL.
    unsafe { info.write_unaligned(value) };
}

/// Writes the geometry and timing in force. Before a load it writes zeros.
///
/// # Safety
///
/// `info` is null or points to a writable `retro_system_av_info`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn retro_get_system_av_info(info: *mut retro_system_av_info) {
    if info.is_null() {
        return;
    }
    let av = guarded(None, || {
        with_global(|g| g.core.as_ref().map(Core::av)).flatten()
    });
    let value = av.map_or(
        retro_system_av_info {
            geometry: game_geometry(ZERO_GEOMETRY, ZERO_SIZE),
            timing: retro_system_timing {
                fps: 0.0,
                sample_rate: 0.0,
            },
        },
        system_av_info,
    );
    // SAFETY: `info` is not null, and the caller guarantees that it points to
    // a writable `retro_system_av_info`. `write_unaligned` needs no alignment.
    unsafe { info.write_unaligned(value) };
}

/// Keeps the device of each of the first ports, for the report of a
/// script with `controllers`. The frames read a joypad on port 0 whatever
/// the device.
#[unsafe(no_mangle)]
pub extern "C" fn retro_set_controller_port_device(port: c_uint, device: c_uint) {
    guarded((), || {
        update(|g| {
            if let Some(slot) = usize::try_from(port)
                .ok()
                .and_then(|p| g.devices.get_mut(p))
            {
                *slot = device;
            }
        });
    });
}

/// Starts the script again at frame 0.
#[unsafe(no_mangle)]
pub extern "C" fn retro_reset() {
    update(|g| {
        if let Some(core) = g.core.as_mut() {
            core.reset();
        }
    });
}

/// Runs one frame of the script: reads the joypad, makes the environment
/// calls of the frame, sends the frame, then the audio.
#[unsafe(no_mangle)]
pub extern "C" fn retro_run() {
    guarded((), || {
        let Some(Some(callbacks)) = with_global(|g| g.core.as_ref().map(|_| g.callbacks)) else {
            return;
        };
        let buttons = read_buttons(&callbacks);
        if with_global(|g| g.core.as_ref().is_some_and(Core::reports_input)) == Some(true) {
            report_input(&callbacks);
        }
        let (options, scale) = with_global(|g| {
            g.core.as_ref().map_or((false, false), |c| {
                (c.reports_options(), c.reads_scale_live())
            })
        })
        .unwrap_or((false, false));
        if options || scale {
            let mut updated = false;
            if env(
                &callbacks,
                RETRO_ENVIRONMENT_GET_VARIABLE_UPDATE,
                &raw mut updated,
            ) && updated
            {
                if options {
                    report_options(&callbacks, true);
                }
                if scale {
                    let value = variable_value(&callbacks, SCALE_INDEX).and_then(Result::ok);
                    let k = scale_of(value.as_deref());
                    log(&callbacks, RETRO_LOG_INFO, &format!("scale {k}"));
                    with_global(|g| g.core.as_mut().map(|core| core.set_scale(k)));
                }
            }
        }
        let Some(Some(step)) = with_global(|g| g.core.as_mut().map(|core| core.step(buttons)))
        else {
            return;
        };
        send(&callbacks, &step);
        with_global(|g| {
            if let Some(core) = g.core.as_mut() {
                core.finish(step);
            }
        });
    });
}

/// The size of a state of the loaded script: 0 with no game or no
/// `states` line.
#[unsafe(no_mangle)]
pub extern "C" fn retro_serialize_size() -> usize {
    guarded(0, || {
        with_global(|g| g.core.as_ref().map_or(0, Core::state_size)).unwrap_or(0)
    })
}

/// Writes the state into `data`, which must hold exactly
/// `retro_serialize_size` bytes. False with no game, no `states` line, a
/// null pointer or another length; `data` is then not touched.
///
/// # Safety
///
/// `data` is null or points to `len` writable bytes for the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn retro_serialize(data: *mut c_void, len: usize) -> bool {
    guarded(false, || {
        if data.is_null() {
            return false;
        }
        // SAFETY: the caller's guarantee: `len` writable bytes.
        let out = unsafe { std::slice::from_raw_parts_mut(data.cast::<u8>(), len) };
        with_global(|g| g.core.as_ref().is_some_and(|core| core.save_state(out))).unwrap_or(false)
    })
}

/// Takes a state that `retro_serialize` wrote. False with no game, no
/// `states` line, a null pointer, another length or a bad state; the core
/// then does not change.
///
/// # Safety
///
/// `data` is null or points to `len` readable bytes for the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn retro_unserialize(data: *const c_void, len: usize) -> bool {
    guarded(false, || {
        if data.is_null() {
            return false;
        }
        // SAFETY: the caller's guarantee: `len` readable bytes.
        let state = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), len) };
        with_global(|g| g.core.as_mut().is_some_and(|core| core.load_state(state))).unwrap_or(false)
    })
}

/// Does nothing: the core has no cheats.
#[unsafe(no_mangle)]
pub extern "C" fn retro_cheat_reset() {}

/// Does nothing: the core has no cheats. It does not touch `code`.
#[unsafe(no_mangle)]
pub extern "C" fn retro_cheat_set(_index: c_uint, _enabled: bool, _code: *const c_char) {}

/// Loads the script that `NEPTRON_TESTCORE_SCRIPT` names and sets the pixel
/// format. The content is not used, so `game` may be null and is not read.
/// Returns false and logs the reason when the script has an error or the
/// frontend refuses the pixel format. The setup lines `load_error` and
/// `load` of the script add a log line at error level, a refusal or a
/// `SHUTDOWN` request.
#[unsafe(no_mangle)]
pub extern "C" fn retro_load_game(_game: *const retro_game_info) -> bool {
    guarded(false, || {
        let Some(callbacks) = with_global(|g| g.callbacks) else {
            return false;
        };
        let script = match Script::from_env() {
            Ok(script) => script,
            Err(e) => {
                log(&callbacks, RETRO_LOG_ERROR, &e.to_string());
                return false;
            }
        };
        if let Some(format) = pixel_format_request(script.pixel_format) {
            let mut value = format;
            if !env(
                &callbacks,
                RETRO_ENVIRONMENT_SET_PIXEL_FORMAT,
                &raw mut value,
            ) {
                log(
                    &callbacks,
                    RETRO_LOG_ERROR,
                    &format!(
                        "the frontend refused pixel format {:?}",
                        script.pixel_format
                    ),
                );
                return false;
            }
        }
        let mut can_dupe = false;
        let can_dupe = env(
            &callbacks,
            RETRO_ENVIRONMENT_GET_CAN_DUPE,
            &raw mut can_dupe,
        ) && can_dupe;
        if script.options == OptionTiming::Load {
            declare_options(&callbacks, LOAD_OPTIONS);
            log_option_values(&callbacks);
        }
        let mut script = script;
        let mut scale = 1;
        if script.hw_render.is_some() {
            declare_options(&callbacks, OPTION_KEYS.len());
            let value = variable_value(&callbacks, SCALE_INDEX).and_then(Result::ok);
            scale = scale_of(value.as_deref());
            script = script.scaled(scale);
        }
        if let Some(mut rotation) = script.rotation {
            // The core sends its frames as drawn whatever the answer.
            let _accepted = env(
                &callbacks,
                RETRO_ENVIRONMENT_SET_ROTATION,
                &raw mut rotation,
            );
        }
        if let Some(hw) = script.hw_render
            && !set_hw_render(&callbacks, hw)
        {
            log(
                &callbacks,
                RETRO_LOG_ERROR,
                &format!("the frontend refused the hardware context {hw:?}"),
            );
            return false;
        }
        if let Some(count) = script.discs {
            with_global(|g| {
                g.drive = Drive {
                    count,
                    index: 0,
                    open: false,
                };
            });
            let mut interface = DISC_INTERFACE;
            if !env(
                &callbacks,
                RETRO_ENVIRONMENT_SET_DISK_CONTROL_EXT_INTERFACE,
                &raw mut interface,
            ) {
                log(
                    &callbacks,
                    RETRO_LOG_WARN,
                    "the frontend refused the disc control interface",
                );
            }
        }
        if script.controllers {
            announce_controllers(&callbacks);
        }
        if script.descriptors {
            describe_buttons(&callbacks);
        }
        if script.options_v2 {
            declare_v2_options(&callbacks);
            update_display(&callbacks);
            report_options(&callbacks, false);
        }
        if let Some(text) = &script.load_error {
            log(&callbacks, RETRO_LOG_ERROR, text);
        }
        match script.load {
            LoadOutcome::Ok => {}
            LoadOutcome::Refuse => return false,
            LoadOutcome::Shutdown => {
                // The core loads anyway, as a core that shows its own error
                // screen after the request does.
                let _asked = env::<c_void>(&callbacks, RETRO_ENVIRONMENT_SHUTDOWN, ptr::null_mut());
            }
        }
        let core = Core::new(script, can_dupe).at_scale(scale);
        with_global(|g| g.core = Some(core)).is_some()
    })
}

/// The disc control interface of a script with `discs`. The extended
/// callbacks are null: the frontend reads the plain ones.
const DISC_INTERFACE: retro_disk_control_ext_callback = retro_disk_control_ext_callback {
    set_eject_state: Some(disc_set_eject_state),
    get_eject_state: Some(disc_get_eject_state),
    get_image_index: Some(disc_get_image_index),
    set_image_index: Some(disc_set_image_index),
    get_num_images: Some(disc_get_num_images),
    replace_image_index: Some(disc_replace_image_index),
    add_image_index: Some(disc_add_image_index),
    set_initial_image: None,
    get_image_path: None,
    get_image_label: None,
};

/// Runs `f` on the drive and logs the line it returns, with no lock held
/// during the log.
fn drive_call<R: Copy>(default: R, f: impl FnOnce(&mut Drive) -> (R, Option<String>)) -> R {
    guarded(default, || {
        let Some((value, line, callbacks)) = with_global(|g| {
            let (value, line) = f(&mut g.drive);
            (value, line, g.callbacks)
        }) else {
            return default;
        };
        if let Some(line) = line {
            log(&callbacks, RETRO_LOG_INFO, &line);
        }
        value
    })
}

extern "C" fn disc_set_eject_state(open: bool) -> bool {
    drive_call(false, |d| {
        d.open = open;
        let state = if open { "open" } else { "closed" };
        (true, Some(format!("disc tray {state}")))
    })
}

extern "C" fn disc_get_eject_state() -> bool {
    drive_call(false, |d| (d.open, None))
}

extern "C" fn disc_get_image_index() -> c_uint {
    drive_call(0, |d| (d.index, None))
}

/// libretro.h: the tray must be open. `count` itself means no disc.
extern "C" fn disc_set_image_index(index: c_uint) -> bool {
    drive_call(false, |d| {
        if !d.open || index > d.count {
            return (false, None);
        }
        d.index = index;
        (true, Some(format!("disc {index} in the drive")))
    })
}

extern "C" fn disc_get_num_images() -> c_uint {
    drive_call(0, |d| (d.count, None))
}

/// Takes a disc at `index`. The core reads no content, so it does not read
/// `info`.
extern "C" fn disc_replace_image_index(index: c_uint, _info: *const retro_game_info) -> bool {
    drive_call(false, |d| {
        if index >= d.count {
            return (false, None);
        }
        (true, Some(format!("disc {index} replaced")))
    })
}

extern "C" fn disc_add_image_index() -> bool {
    drive_call(false, |d| {
        if d.count >= DRIVE_MAX_DISCS {
            return (false, None);
        }
        d.count += 1;
        (true, None)
    })
}

/// Asks for the context of `hw` with `SET_HW_RENDER` and keeps the two
/// callbacks that the frontend writes. False when the frontend refuses or
/// leaves a callback null.
fn set_hw_render(callbacks: &Callbacks, hw: HwRender) -> bool {
    let context_type = match hw.context {
        HwContext::Gles2 => RETRO_HW_CONTEXT_OPENGLES2,
        HwContext::Gles3 => RETRO_HW_CONTEXT_OPENGLES3,
        HwContext::Gles => RETRO_HW_CONTEXT_OPENGLES_VERSION,
        HwContext::Gl => RETRO_HW_CONTEXT_OPENGL,
        HwContext::GlCore => RETRO_HW_CONTEXT_OPENGL_CORE,
    };
    let mut request = HwRenderBytes {
        context_type,
        context_reset: Some(context_reset),
        get_current_framebuffer: None,
        get_proc_address: None,
        depth: u8::from(hw.depth),
        stencil: u8::from(hw.stencil),
        bottom_left_origin: u8::from(hw.bottom_left),
        version_major: hw.major,
        version_minor: hw.minor,
        cache_context: 0,
        context_destroy: Some(context_destroy),
        debug_context: 0,
    };
    if !env(callbacks, RETRO_ENVIRONMENT_SET_HW_RENDER, &raw mut request) {
        return false;
    }
    let (Some(framebuffer), Some(proc_address)) =
        (request.get_current_framebuffer, request.get_proc_address)
    else {
        return false;
    };
    with_global(|g| {
        g.callbacks.hw = Some(HwFrontend {
            framebuffer,
            proc_address,
        });
    })
    .is_some()
}

/// The `context_reset` of the core: looks up every GL function of the card
/// and logs an error for each one that the frontend does not have.
extern "C" fn context_reset() {
    guarded((), || {
        let Some(callbacks) = with_global(|g| g.callbacks) else {
            return;
        };
        let Some(hw) = callbacks.hw else {
            return;
        };
        let gl = resolve_gl(&callbacks, hw);
        with_global(|g| g.callbacks.gl = gl);
    });
}

/// The `context_destroy` of the core: the GL functions go with the
/// context.
extern "C" fn context_destroy() {
    update(|g| g.callbacks.gl = None);
}

fn resolve_gl(callbacks: &Callbacks, hw: HwFrontend) -> Option<Gl> {
    let mut found = [None; GL_FUNCTIONS.len()];
    for (slot, name) in found.iter_mut().zip(GL_FUNCTIONS) {
        // SAFETY: the frontend wrote `proc_address` in SET_HW_RENDER and
        // keeps it valid while the core is loaded; `name` is a static C
        // string.
        *slot = unsafe { (hw.proc_address)(name.as_ptr()) };
        if slot.is_none() {
            log(
                callbacks,
                RETRO_LOG_ERROR,
                &format!("the frontend has no {}", name.to_string_lossy()),
            );
        }
    }
    let [
        Some(bind_framebuffer),
        Some(viewport),
        Some(enable),
        Some(disable),
        Some(scissor),
        Some(clear_color),
        Some(clear),
        Some(get_error),
    ] = found
    else {
        return None;
    };
    type Any = unsafe extern "C" fn();
    // SAFETY: libretro.h: `get_proc_address` gives the GL function of the
    // name, and each GL function has the C signature that the GL
    // specification gives its name; each cast below is that signature.
    unsafe {
        Some(Gl {
            bind_framebuffer: std::mem::transmute::<Any, unsafe extern "C" fn(u32, u32)>(
                bind_framebuffer,
            ),
            viewport: std::mem::transmute::<Any, unsafe extern "C" fn(i32, i32, i32, i32)>(
                viewport,
            ),
            enable: std::mem::transmute::<Any, unsafe extern "C" fn(u32)>(enable),
            disable: std::mem::transmute::<Any, unsafe extern "C" fn(u32)>(disable),
            scissor: std::mem::transmute::<Any, unsafe extern "C" fn(i32, i32, i32, i32)>(scissor),
            clear_color: std::mem::transmute::<Any, unsafe extern "C" fn(f32, f32, f32, f32)>(
                clear_color,
            ),
            clear: std::mem::transmute::<Any, unsafe extern "C" fn(u32)>(clear),
            get_error: std::mem::transmute::<Any, unsafe extern "C" fn() -> u32>(get_error),
        })
    }
}

/// Draws the card with `gl` into the framebuffer of the frontend, or into
/// framebuffer 0, and leaves the GL state dirty when asked.
fn draw_card(callbacks: &Callbacks, gl: Gl, hw: HwFrontend, video: &Video) {
    let Video::Hardware {
        size,
        framebuffer_zero,
        dirty,
        rotation,
        bottom_left,
    } = *video
    else {
        return;
    };
    let side = |v: u32| i32::try_from(v).unwrap_or(i32::MAX);
    // SAFETY: each function came from `get_proc_address` in
    // `context_reset`, with its GL signature, and the frontend makes the
    // context current around `retro_run`, as libretro.h says. Every
    // argument is a plain value.
    unsafe {
        let framebuffer = if framebuffer_zero {
            0
        } else {
            u32::try_from((hw.framebuffer)()).unwrap_or(0)
        };
        (gl.bind_framebuffer)(GL_FRAMEBUFFER, framebuffer);
        (gl.viewport)(0, 0, side(size.width), side(size.height));
        (gl.enable)(GL_SCISSOR_TEST);
        for rect in gl_card(size, rotation, bottom_left) {
            let channel = |shift: u32| ((rect.rgb >> shift) & 0xFF) as f32 / 255.0;
            (gl.scissor)(
                side(rect.x),
                side(rect.y),
                side(rect.width),
                side(rect.height),
            );
            (gl.clear_color)(channel(16), channel(8), channel(0), 1.0);
            (gl.clear)(GL_COLOR_BUFFER_BIT);
        }
        if dirty {
            (gl.scissor)(1, 2, 3, 4);
            (gl.enable)(GL_BLEND);
            (gl.viewport)(5, 6, 7, 8);
            (gl.bind_framebuffer)(GL_FRAMEBUFFER, 0);
        } else {
            (gl.disable)(GL_SCISSOR_TEST);
        }
        let error = (gl.get_error)();
        if error != GL_NO_ERROR {
            log(
                callbacks,
                RETRO_LOG_WARN,
                &format!("GL error {error:#06x} in the card"),
            );
        }
    }
}

/// Returns false: the core has no special content types.
#[unsafe(no_mangle)]
pub extern "C" fn retro_load_game_special(
    _game_type: c_uint,
    _info: *const retro_game_info,
    _num_info: usize,
) -> bool {
    false
}

/// Drops the loaded script and its save RAM.
#[unsafe(no_mangle)]
pub extern "C" fn retro_unload_game() {
    update(|g| g.core = None);
}

/// Returns `RETRO_REGION_NTSC`.
#[unsafe(no_mangle)]
pub extern "C" fn retro_get_region() -> c_uint {
    RETRO_REGION_NTSC
}

/// Returns the save RAM for `RETRO_MEMORY_SAVE_RAM`, or null. The pointer
/// stays valid until `retro_unload_game` or `retro_deinit`.
#[unsafe(no_mangle)]
pub extern "C" fn retro_get_memory_data(id: c_uint) -> *mut c_void {
    if id != RETRO_MEMORY_SAVE_RAM {
        return ptr::null_mut();
    }
    guarded(ptr::null_mut(), || {
        with_global(|g| g.core.as_ref().map(|c| c.save_ram().as_ptr()))
            .flatten()
            .unwrap_or(ptr::null_mut())
            .cast()
    })
}

/// Returns the save RAM size for `RETRO_MEMORY_SAVE_RAM`, or 0.
#[unsafe(no_mangle)]
pub extern "C" fn retro_get_memory_size(id: c_uint) -> usize {
    if id != RETRO_MEMORY_SAVE_RAM {
        return 0;
    }
    guarded(0, || {
        with_global(|g| g.core.as_ref().map_or(0, |c| c.save_ram().len())).unwrap_or(0)
    })
}

/// Runs `f` and turns a panic into `default`. After a panic every later call
/// does nothing.
fn guarded<R>(default: R, f: impl FnOnce() -> R) -> R {
    if FAILED.load(Ordering::Acquire) {
        return default;
    }
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(value) => value,
        Err(_) => {
            FAILED.store(true, Ordering::Release);
            default
        }
    }
}

/// Runs `f` on the global state, with no result and no panic.
fn update(f: impl FnOnce(&mut Global)) {
    guarded((), || {
        // A busy or poisoned lock means a broken frontend or a dead core; the
        // call then has no effect, as documented at the top of the module.
        let _ = with_global(f);
    });
}

/// Runs `f` on the global state. Returns `None` when the lock is taken or a
/// panic poisoned it.
fn with_global<R>(f: impl FnOnce(&mut Global) -> R) -> Option<R> {
    let mut global = GLOBAL.try_lock().ok()?;
    Some(f(&mut global))
}

/// Calls the environment callback. Returns false when there is none.
///
/// `T` is the type that libretro.h names for `cmd`. Every caller passes a
/// constant `cmd` with a pointer to its matching type.
fn env<T>(callbacks: &Callbacks, cmd: c_uint, data: *mut T) -> bool {
    let Some(f) = callbacks.environment else {
        return false;
    };
    // SAFETY: `f` came through `retro_set_environment`, whose caller promises
    // that it conforms to libretro.h while the core is loaded. `data` is null or
    // points to a live value of the type that `cmd` names, for the length of
    // the call.
    unsafe { f(cmd, data.cast()) }
}

fn log(callbacks: &Callbacks, level: retro_log_level, message: &str) {
    let text = CString::new(message.replace('\0', " ")).unwrap_or_default();
    match callbacks.log {
        // SAFETY: `f` came through `GET_LOG_INTERFACE`, which the safety
        // contract of `retro_set_environment` covers. The format
        // `%s\n` takes one C string, and `text` is one, alive for the call.
        Some(f) => unsafe { f(level, c"%s\n".as_ptr(), text.as_ptr()) },
        None => {
            // Nothing else can report the error; a closed stderr loses it.
            let _ = writeln!(std::io::stderr(), "neptron-testcore: {message}");
        }
    }
}

/// Calls `SET_CONTROLLER_INFO` with [`CONTROLLER_TYPES`] for each of the
/// first [`CONTROLLER_PORTS`] ports.
fn announce_controllers(callbacks: &Callbacks) {
    let types = CONTROLLER_TYPES.map(|(name, id)| retro_controller_description {
        desc: name.as_ptr(),
        id,
    });
    let port = retro_controller_info {
        types: types.as_ptr(),
        num_types: c_uint::try_from(types.len()).unwrap_or(0),
    };
    let mut info = [port; CONTROLLER_PORTS + 1];
    info[CONTROLLER_PORTS] = retro_controller_info {
        types: ptr::null(),
        num_types: 0,
    };
    // The frontend may refuse; the core then plays on the joypad.
    let _accepted = env(
        callbacks,
        RETRO_ENVIRONMENT_SET_CONTROLLER_INFO,
        info.as_mut_ptr(),
    );
}

/// Calls `SET_INPUT_DESCRIPTORS` with [`DESCRIPTORS`] for the joypad of
/// port 0.
fn describe_buttons(callbacks: &Callbacks) {
    let entry = |(id, words): (u32, &CStr)| retro_input_descriptor {
        port: 0,
        device: RETRO_DEVICE_JOYPAD,
        index: 0,
        id,
        description: words.as_ptr(),
    };
    let mut list = [retro_input_descriptor {
        port: 0,
        device: 0,
        index: 0,
        id: 0,
        description: ptr::null(),
    }; DESCRIPTORS.len() + 1];
    for (slot, descriptor) in list.iter_mut().zip(DESCRIPTORS) {
        *slot = entry(descriptor);
    }
    // The frontend copies the words during the call. A refusal leaves the
    // core with no names, which a test of no names covers.
    let _accepted = env(
        callbacks,
        RETRO_ENVIRONMENT_SET_INPUT_DESCRIPTORS,
        list.as_mut_ptr(),
    );
}

/// Reads the device, the triggers and the left stick of port 0, and logs
/// them at info level when they differ from the last frame.
fn report_input(callbacks: &Callbacks) {
    let Some(state) = callbacks.input_state else {
        return;
    };
    // SAFETY: `state` came through `retro_set_input_state`, whose caller
    // promises that it conforms to libretro.h while the core is loaded.
    // The arguments are plain integers.
    let read = |index, id| unsafe { state(0, RETRO_DEVICE_ANALOG, index, id) };
    let device = with_global(|g| g.devices[0]).unwrap_or(RETRO_DEVICE_JOYPAD);
    let report = InputReport {
        device,
        l2: read(RETRO_DEVICE_INDEX_ANALOG_BUTTON, RETRO_DEVICE_ID_JOYPAD_L2),
        r2: read(RETRO_DEVICE_INDEX_ANALOG_BUTTON, RETRO_DEVICE_ID_JOYPAD_R2),
        left_x: read(RETRO_DEVICE_INDEX_ANALOG_LEFT, RETRO_DEVICE_ID_ANALOG_X),
        left_y: read(RETRO_DEVICE_INDEX_ANALOG_LEFT, RETRO_DEVICE_ID_ANALOG_Y),
    };
    let changed = with_global(|g| g.report.replace(report) != Some(report)) == Some(true);
    if changed {
        log(callbacks, RETRO_LOG_INFO, &report.to_string());
    }
}

fn read_buttons(callbacks: &Callbacks) -> u16 {
    if let Some(poll) = callbacks.input_poll {
        // SAFETY: `poll` came through `retro_set_input_poll`, whose caller
        // promises that it conforms to libretro.h while the core is loaded.
        unsafe { poll() };
    }
    let Some(state) = callbacks.input_state else {
        return 0;
    };
    (0..JOYPAD_BUTTONS).fold(0, |mask, id| {
        // SAFETY: `state` came through `retro_set_input_state`, whose caller
        // promises that it conforms to libretro.h while the core is loaded.
        // The arguments are plain integers.
        let pressed = unsafe { state(0, RETRO_DEVICE_JOYPAD, 0, id) } != 0;
        if pressed { mask | (1 << id) } else { mask }
    })
}

/// Makes the calls of one step into the frontend, in order.
fn send(callbacks: &Callbacks, step: &Step) {
    for request in &step.requests {
        // The script decides the frames whatever the frontend answers; a
        // frontend that refuses a change shows it in its own trace.
        let _accepted = match *request {
            Request::Geometry { geometry, max } => {
                let mut value = game_geometry(geometry, max);
                env(callbacks, RETRO_ENVIRONMENT_SET_GEOMETRY, &raw mut value)
            }
            Request::AvInfo(av) => {
                let mut value = system_av_info(av);
                env(
                    callbacks,
                    RETRO_ENVIRONMENT_SET_SYSTEM_AV_INFO,
                    &raw mut value,
                )
            }
            Request::Shutdown => {
                env::<c_void>(callbacks, RETRO_ENVIRONMENT_SHUTDOWN, ptr::null_mut())
            }
            Request::UnknownEnv => {
                env::<c_void>(callbacks, UNKNOWN_ENVIRONMENT_COMMAND, ptr::null_mut())
            }
            Request::GetVariable { option, offset } => {
                let code = get_variable(callbacks, option);
                update(|g| {
                    if let Some(core) = g.core.as_ref() {
                        core.save_ram()
                            .write(usize::try_from(offset).unwrap_or(usize::MAX), code);
                    }
                });
                code != VALUE_NOT_SET
            }
            Request::Rotation(value) => {
                let mut value: c_uint = value;
                env(callbacks, RETRO_ENVIRONMENT_SET_ROTATION, &raw mut value)
            }
            Request::Log { level, text } => {
                let level = match level {
                    LogLevel::Debug => RETRO_LOG_DEBUG,
                    LogLevel::Info => RETRO_LOG_INFO,
                    LogLevel::Warn => RETRO_LOG_WARN,
                    LogLevel::Error => RETRO_LOG_ERROR,
                };
                log(
                    callbacks,
                    level,
                    step.texts.get(text).map_or("", String::as_str),
                );
                true
            }
            Request::Message { frames, text } => {
                let text = step.texts.get(text).map_or("", String::as_str);
                let text = CString::new(text.replace('\0', " ")).unwrap_or_default();
                let mut value = retro_message {
                    msg: text.as_ptr(),
                    frames,
                };
                env(callbacks, RETRO_ENVIRONMENT_SET_MESSAGE, &raw mut value)
            }
        };
    }
    send_video(callbacks, step);
    send_audio(callbacks, step);
}

/// Declares the first `count` options of [`OPTION_KEYS`] with
/// `SET_VARIABLES`. libretro.h makes the frontend keep its own copy of the
/// array; the strings are static.
fn declare_options(callbacks: &Callbacks, count: usize) {
    let end = retro_variable {
        key: ptr::null(),
        value: ptr::null(),
    };
    let mut variables = [end; OPTION_KEYS.len() + 1];
    for (slot, (key, declaration)) in variables
        .iter_mut()
        .zip(OPTION_KEYS.iter().zip(OPTION_DECLARATIONS))
        .take(count)
    {
        *slot = variable(key, declaration);
    }
    // The core works with the defaults when the frontend has no options.
    let _declared = env(
        callbacks,
        RETRO_ENVIRONMENT_SET_VARIABLES,
        variables.as_mut_ptr(),
    );
}

fn variable(key: &'static CStr, value: &'static CStr) -> retro_variable {
    retro_variable {
        key: key.as_ptr(),
        value: value.as_ptr(),
    }
}

/// Asks for option `option` with `GET_VARIABLE` and returns its answer code.
fn get_variable(callbacks: &Callbacks, option: usize) -> u8 {
    match variable_value(callbacks, option) {
        None => VALUE_NOT_SET,
        Some(Ok(value)) => value_code(option, Some(&value)),
        Some(Err(())) => VALUE_NOT_LISTED,
    }
}

/// The value of option `option` from `GET_VARIABLE`: `None` for no value,
/// `Err` for a value that is not UTF-8.
fn variable_value(callbacks: &Callbacks, option: usize) -> Option<Result<String, ()>> {
    let key = OPTION_KEYS.get(option)?;
    let mut var = retro_variable {
        key: key.as_ptr(),
        value: ptr::null(),
    };
    if !env(callbacks, RETRO_ENVIRONMENT_GET_VARIABLE, &raw mut var) || var.value.is_null() {
        return None;
    }
    // SAFETY: the environment callback conforms to libretro.h (the contract
    // of `retro_set_environment`). On success it sets `value` to a
    // NUL-terminated string, valid until the next call into the frontend.
    // It is copied before the next call.
    let value = unsafe { CStr::from_ptr(var.value) };
    Some(value.to_str().map(str::to_owned).map_err(|_| ()))
}

/// Reads every option with `GET_VARIABLE` and logs `option <key> = <value>`
/// at info level, so a test sees what the core got at load.
fn log_option_values(callbacks: &Callbacks) {
    for (option, key) in OPTION_KEYS.iter().enumerate().take(LOAD_OPTIONS) {
        let key = key.to_string_lossy();
        let text = match variable_value(callbacks, option) {
            Some(Ok(value)) => format!("option {key} = {value}"),
            Some(Err(())) => format!("option {key} is not UTF-8"),
            None => format!("option {key} has no value"),
        };
        log(callbacks, RETRO_LOG_INFO, &text);
    }
}

/// Declares [`V2_OPTIONS`] with `SET_CORE_OPTIONS_V2` when the frontend
/// answers version 2 or more, else with `SET_VARIABLES` and the default
/// first, as the template of libretro-common does. Then gives the update
/// display callback. libretro.h makes the frontend copy what it keeps, so
/// the strings live only for the calls.
fn declare_v2_options(callbacks: &Callbacks) {
    let mut version: c_uint = 0;
    let has_v2 = env(
        callbacks,
        RETRO_ENVIRONMENT_GET_CORE_OPTIONS_VERSION,
        &raw mut version,
    ) && version >= 2;
    let text = |s: &str| CString::new(s).unwrap_or_default();
    if has_v2 {
        // The C strings of each option: key, description, info, default,
        // then each value and its label.
        let strings: Vec<Vec<CString>> = V2_OPTIONS
            .iter()
            .map(|o| {
                let mut s = vec![
                    text(o.key),
                    text(o.description),
                    text(o.info),
                    text(o.default),
                ];
                for (value, label) in o.values {
                    s.push(text(value));
                    s.push(text(label));
                }
                s
            })
            .collect();
        let empty = retro_core_option_value {
            value: ptr::null(),
            label: ptr::null(),
        };
        let mut definitions: Vec<retro_core_option_v2_definition> = strings
            .iter()
            .map(|s| {
                let mut values = [empty; RETRO_NUM_CORE_OPTION_VALUES_MAX as usize];
                for (slot, pair) in values.iter_mut().zip(s[4..].chunks(2)) {
                    *slot = retro_core_option_value {
                        value: pair[0].as_ptr(),
                        label: pair[1].as_ptr(),
                    };
                }
                retro_core_option_v2_definition {
                    key: s[0].as_ptr(),
                    desc: s[1].as_ptr(),
                    desc_categorized: ptr::null(),
                    info: s[2].as_ptr(),
                    info_categorized: ptr::null(),
                    category_key: ptr::null(),
                    values,
                    default_value: s[3].as_ptr(),
                }
            })
            .collect();
        definitions.push(retro_core_option_v2_definition {
            key: ptr::null(),
            desc: ptr::null(),
            desc_categorized: ptr::null(),
            info: ptr::null(),
            info_categorized: ptr::null(),
            category_key: ptr::null(),
            values: [empty; RETRO_NUM_CORE_OPTION_VALUES_MAX as usize],
            default_value: ptr::null(),
        });
        let mut options = retro_core_options_v2 {
            categories: ptr::null_mut(),
            definitions: definitions.as_mut_ptr(),
        };
        // The answer says whether the frontend shows categories; the core
        // has none.
        let _categories = env(
            callbacks,
            RETRO_ENVIRONMENT_SET_CORE_OPTIONS_V2,
            &raw mut options,
        );
    } else {
        let strings: Vec<(CString, CString)> = V2_OPTIONS
            .iter()
            .map(|o| {
                let rest = o.values.iter().map(|(v, _)| *v).filter(|v| *v != o.default);
                let list: Vec<&str> = std::iter::once(o.default).chain(rest).collect();
                (
                    text(o.key),
                    text(&format!("{}; {}", o.description, list.join("|"))),
                )
            })
            .collect();
        let mut variables: Vec<retro_variable> = strings
            .iter()
            .map(|(k, v)| retro_variable {
                key: k.as_ptr(),
                value: v.as_ptr(),
            })
            .collect();
        variables.push(retro_variable {
            key: ptr::null(),
            value: ptr::null(),
        });
        let _declared = env(
            callbacks,
            RETRO_ENVIRONMENT_SET_VARIABLES,
            variables.as_mut_ptr(),
        );
    }
    let mut callback = retro_core_options_update_display_callback {
        callback: Some(display_callback),
    };
    // A frontend that refuses the callback shows every option.
    let _given = env(
        callbacks,
        RETRO_ENVIRONMENT_SET_CORE_OPTIONS_UPDATE_DISPLAY_CALLBACK,
        &raw mut callback,
    );
}

/// The update display callback of the core: [`update_display`].
extern "C" fn display_callback() -> bool {
    guarded(false, || {
        let callbacks = with_global(|g| g.callbacks).unwrap_or(Callbacks::NONE);
        update_display(&callbacks);
        true
    })
}

/// Shows or hides [`RESTART_KEY`] by the rule of [`restart_visible`].
fn update_display(callbacks: &Callbacks) {
    let level = string_value(callbacks, "neptron_testcore_level");
    let key = text_c(RESTART_KEY);
    let mut display = retro_core_option_display {
        key: key.as_ptr(),
        visible: restart_visible(level.as_deref()),
    };
    // A frontend that refuses shows the option.
    let _shown = env(
        callbacks,
        RETRO_ENVIRONMENT_SET_CORE_OPTIONS_DISPLAY,
        &raw mut display,
    );
}

/// Logs `option <key> = <value>` at info level for each option of
/// [`V2_OPTIONS`]: all of them at load, the live ones after an update.
fn report_options(callbacks: &Callbacks, live_only: bool) {
    for option in V2_OPTIONS.iter().filter(|o| o.live || !live_only) {
        let text = match string_value(callbacks, option.key) {
            Some(value) => format!("option {} = {value}", option.key),
            None => format!("option {} has no value", option.key),
        };
        log(callbacks, RETRO_LOG_INFO, &text);
    }
}

/// The value of the option `key` from `GET_VARIABLE`, or `None`.
fn string_value(callbacks: &Callbacks, key: &str) -> Option<String> {
    let key = text_c(key);
    let mut var = retro_variable {
        key: key.as_ptr(),
        value: ptr::null(),
    };
    if !env(callbacks, RETRO_ENVIRONMENT_GET_VARIABLE, &raw mut var) || var.value.is_null() {
        return None;
    }
    // SAFETY: the environment callback conforms to libretro.h (the contract
    // of `retro_set_environment`). On success it sets `value` to a
    // NUL-terminated string, valid until the next call into the frontend.
    // It is copied before the next call.
    let value = unsafe { CStr::from_ptr(var.value) };
    value.to_str().ok().map(str::to_owned)
}

fn text_c(s: &str) -> CString {
    CString::new(s).unwrap_or_default()
}

fn send_video(callbacks: &Callbacks, step: &Step) {
    let Some(refresh) = callbacks.video_refresh else {
        return;
    };
    match step.video {
        Video::Frame { size, pitch } => {
            let needed = pitch.checked_mul(usize::try_from(size.height).unwrap_or(usize::MAX));
            if needed.is_none_or(|n| n > step.frame_buffer.len()) {
                return;
            }
            // SAFETY: `refresh` came through `retro_set_video_refresh`, whose
            // caller promises that it conforms to libretro.h while the core is
            // loaded. The buffer holds `height` rows of
            // `pitch` bytes (checked above) and lives until the call returns.
            unsafe {
                refresh(
                    step.frame_buffer.as_ptr().cast(),
                    size.width,
                    size.height,
                    pitch,
                );
            }
        }
        Video::Dupe { size, pitch } => {
            // SAFETY: as above. A null pointer is the libretro signal for a
            // duplicate frame, which the frontend allowed with `GET_CAN_DUPE`.
            unsafe { refresh(ptr::null(), size.width, size.height, pitch) };
        }
        Video::Hardware { size, .. } => {
            if let (Some(gl), Some(hw)) = (callbacks.gl, callbacks.hw) {
                draw_card(callbacks, gl, hw, &step.video);
            }
            // SAFETY: as above. The marker tells the frontend that the
            // frame is in its framebuffer; the frontend reads no bytes.
            unsafe { refresh(RETRO_HW_FRAME_BUFFER_VALID, size.width, size.height, 0) };
        }
        Video::Nothing => {}
    }
}

fn send_audio(callbacks: &Callbacks, step: &Step) {
    let samples = step.audio();
    match step.audio_mode {
        AudioMode::Batch => {
            let Some(batch) = callbacks.audio_sample_batch else {
                return;
            };
            let mut rest = samples;
            while !rest.is_empty() {
                // SAFETY: `batch` came through `retro_set_audio_sample_batch`,
                // whose caller promises that it conforms to libretro.h while
                // the core is loaded. `rest` holds `len / 2`
                // interleaved stereo frames and lives until the call returns.
                let taken = unsafe { batch(rest.as_ptr(), rest.len() / 2) };
                if taken == 0 {
                    break;
                }
                rest = rest.get(taken.saturating_mul(2)..).unwrap_or_default();
            }
        }
        AudioMode::Single => {
            let Some(single) = callbacks.audio_sample else {
                return;
            };
            for frame in samples.chunks_exact(2) {
                // SAFETY: `single` came through `retro_set_audio_sample`, whose
                // caller promises that it conforms to libretro.h while the core
                // is loaded. The arguments are plain integers.
                unsafe { single(frame[0], frame[1]) };
            }
        }
        AudioMode::Off => {}
    }
}

fn pixel_format_request(format: PixelFormat) -> Option<retro_pixel_format> {
    match format {
        PixelFormat::Xrgb8888 => Some(RETRO_PIXEL_FORMAT_XRGB8888),
        PixelFormat::Rgb565 => Some(RETRO_PIXEL_FORMAT_RGB565),
        PixelFormat::Rgb1555 => None,
    }
}

const ZERO_SIZE: Size = Size {
    width: 0,
    height: 0,
};
const ZERO_GEOMETRY: Geometry = Geometry {
    size: ZERO_SIZE,
    aspect_milli: 0,
};

fn game_geometry(geometry: Geometry, max: Size) -> retro_game_geometry {
    retro_game_geometry {
        base_width: geometry.size.width,
        base_height: geometry.size.height,
        max_width: max.width,
        max_height: max.height,
        aspect_ratio: geometry.aspect_milli as f32 / 1000.0,
    }
}

fn system_av_info(av: AvInfo) -> retro_system_av_info {
    retro_system_av_info {
        geometry: game_geometry(av.geometry, av.max),
        timing: retro_system_timing {
            fps: f64::from(av.timing.fps_mhz) / 1000.0,
            sample_rate: f64::from(av.timing.sample_rate_hz),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script::Timing;

    #[test]
    fn av_info_converts_millihertz_and_thousandths() {
        let av = AvInfo {
            geometry: Geometry {
                size: Size {
                    width: 256,
                    height: 224,
                },
                aspect_milli: 1333,
            },
            max: Size {
                width: 320,
                height: 240,
            },
            timing: Timing {
                fps_mhz: 59_940,
                sample_rate_hz: 44_100,
            },
        };
        let info = system_av_info(av);
        assert_eq!(info.geometry.base_width, 256);
        assert_eq!(info.geometry.base_height, 224);
        assert_eq!(info.geometry.max_width, 320);
        assert_eq!(info.geometry.max_height, 240);
        assert_eq!(info.geometry.aspect_ratio, 1.333);
        assert_eq!(info.timing.fps, 59.94);
        assert_eq!(info.timing.sample_rate, 44_100.0);
    }

    #[test]
    fn only_the_non_default_formats_are_requested() {
        assert_eq!(
            pixel_format_request(PixelFormat::Xrgb8888),
            Some(RETRO_PIXEL_FORMAT_XRGB8888)
        );
        assert_eq!(
            pixel_format_request(PixelFormat::Rgb565),
            Some(RETRO_PIXEL_FORMAT_RGB565)
        );
        assert_eq!(pixel_format_request(PixelFormat::Rgb1555), None);
    }

    #[test]
    fn a_panic_becomes_the_default_value() {
        assert_eq!(guarded(7, || 8), 8);
        assert!(!FAILED.load(Ordering::Acquire));
        let value = guarded(7, || -> i32 { panic!("inside the core") });
        assert_eq!(value, 7);
        assert!(FAILED.load(Ordering::Acquire));
        assert_eq!(guarded(7, || 8), 7, "a dead core does nothing");
        FAILED.store(false, Ordering::Release);
    }

    #[test]
    fn calls_without_a_loaded_script_return_defaults() {
        assert_eq!(retro_api_version(), RETRO_API_VERSION);
        assert!(retro_get_memory_data(RETRO_MEMORY_SAVE_RAM).is_null());
        assert_eq!(retro_get_memory_size(RETRO_MEMORY_SAVE_RAM), 0);
        assert_eq!(retro_serialize_size(), 0);
        // SAFETY: null pointers, which the core refuses without a read.
        unsafe {
            assert!(!retro_serialize(ptr::null_mut(), 0));
            assert!(!retro_unserialize(ptr::null(), 0));
        }
        retro_run();
        retro_reset();
    }

    #[test]
    fn c_option_strings_match_the_option_table() {
        for (i, key) in OPTION_KEYS.iter().enumerate() {
            let option = crate::options::option(i).unwrap();
            assert_eq!(key.to_str(), Ok(option.key));
            assert_eq!(
                OPTION_DECLARATIONS[i].to_str().map(str::to_owned),
                Ok(crate::options::declaration(option))
            );
        }
    }

    #[test]
    fn library_strings_end_in_nul() {
        for s in [LIBRARY_NAME, LIBRARY_VERSION, VALID_EXTENSIONS] {
            assert_eq!(s.last(), Some(&0));
            assert_eq!(s.iter().filter(|&&b| b == 0).count(), 1);
        }
    }
}
