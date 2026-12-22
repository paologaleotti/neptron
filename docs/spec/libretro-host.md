# Libretro host

This spec defines `crates/neptron-libretro`: the safe host for one libretro core in the frontend process. It turns the C callbacks of `libretro.h` into a typed Rust API for the session.

The host loads a core, loads content, runs one frame and returns what that frame produced. It reads and writes save RAM and keeps the core options. It does not own the display, the audio device, the input devices or the clock. It produces data, and the session decides what to do with it.

## Scope

In scope:

- Software-rendered cores: FCEUmm, Snes9x, Genesis Plus GX, FinalBurn Neo (`docs/spec/arcade.md`) and `neptron-testcore`.
- The "Must" environment calls below, and the calls that the MVP cores need to load content, to declare options and to ask for a turn.
- Content from a plain file, or from one entry of a `.zip` file (stored or deflate).
- Save RAM in memory and in a `.srm` file.
- Core options with the version 0 API (`SET_VARIABLES`) and the version 1 and 2 calls (ADR 0025).
- Rotation (`SET_ROTATION`): the host stores the turn that the core asks for and reports it. The renderers turn the picture (ADR 0015).
- Hardware rendering with GL and GLES (`SET_HW_RENDER`): the answers to the core and the two callbacks of the frontend. `docs/spec/hw-render.md` is the design; section "Hardware rendering" below is the part of the host.

Out of scope for the MVP:

- Vulkan, the hardware render interfaces, context negotiation and shared contexts.
- Save states, disk control, VFS, rumble, the frame-time callback, audio buffer status, the software framebuffer, memory maps, achievements, subsystems.
- `.7z` content. Zip content for a core that needs a path on disk.

## Trust boundary

A core is native code in the frontend process. It can corrupt any memory, and no check in the host can see that. The host trusts one thing: the file is a libretro core that keeps the memory rules of `libretro.h` (a pointer that the core gives is valid for the extent that the header defines, for the time that the header defines).

The host checks every value that it can check, before use:

- A null pointer, where the header allows one or not.
- A size or a count against a named limit and against the maximum size that the core announced.
- A length calculation, with checked arithmetic.
- A C string: the host reads at most `MAX_CORE_STRING_BYTES` bytes and stops at the first NUL. A string with no NUL in that range is refused.
- A floating-point value from the core: finite, in range, then converted to an integer one time.

A value that fails a check gives a typed error, a refused environment call or a refused frame. It never gives undefined behaviour in the host's own code and never a panic.

`Host::open` is a safe function. Loading a library runs its initialisers, so `libloading` marks the load `unsafe`. The host accepts that risk for the caller, because in-process cores are the design (the risk table of `docs/product.md` names it). The session and the application stay free of `unsafe` code.

## Public API

```rust
pub struct HostConfig {
    pub system_dir: PathBuf,   // BIOS folder, for GET_SYSTEM_DIRECTORY
    pub save_dir: PathBuf,     // share/saves/<system>/, for GET_SAVE_DIRECTORY
}

pub struct Host { /* private; !Send and !Sync */ }

impl Host {
    pub fn open(core: &Path, config: HostConfig) -> Result<Host, OpenError>;
    pub fn system_info(&self) -> &SystemInfo;
    pub fn options(&self) -> &[CoreOption];
    pub fn set_option(&mut self, key: &str, value: &str) -> Result<(), OptionError>;
    pub fn hold_options(&mut self, values: &[(String, String)]);
    pub fn held_option_report(&self) -> Vec<OptionError>;
    pub fn load_game(&mut self, content: Option<ContentRequest<'_>>) -> Result<AvInfo, LoadError>;
    pub fn av_info(&self) -> Option<AvInfo>;
    pub fn pixel_format(&self) -> PixelFormat;
    pub fn rotation(&self) -> Rotation;
    pub fn input_descriptors(&self) -> &[InputDescriptor];
    pub fn set_pad(&mut self, port: usize, pad: Pad) -> Result<(), InputError>;
    pub fn run_frame(&mut self) -> Result<FrameOutput<'_>, RunError>;
    pub fn reset(&mut self) -> Result<(), RunError>;
    pub fn logs(&self) -> &[LogRecord];
    pub fn error_logs(&self) -> &[LogRecord];
    pub fn dropped_logs(&self) -> usize;
    pub fn copy_save_ram(&mut self, out: &mut Vec<u8>) -> Result<usize, SaveRamError>;
    pub fn load_save_ram(&mut self, bytes: &[u8]) -> Result<SaveRamLoad, SaveRamError>;
    pub fn set_hw_offer(&mut self, offer: ContextOffer);
    pub fn hw_request(&self) -> Option<ContextRequest>;
    pub fn hw_refusal(&self) -> Option<HwRefusal>;
    pub fn set_hw_target(&mut self, framebuffer: u32, lookup: fn(&CStr) -> usize);
    pub fn context_reset(&mut self) -> Result<(), RunError>;
    pub fn context_destroy(&mut self) -> Result<(), RunError>;
}

pub struct ContentRequest<'a> {
    pub path: &'a Path,           // a plain file or a .zip file
    pub extensions: &'a [String], // the extensions that the system accepts, without dots
}

pub struct FrameOutput<'a> {
    pub video: Video<'a>,
    pub audio: &'a [i16],        // interleaved stereo, left first
    pub events: &'a [Event],
    pub logs: &'a [LogRecord],
    pub dropped: Dropped,         // audio frames, events and log records that did not fit
}

pub enum Video<'a> {
    Frame(Frame<'a>),             // a new frame, packed rows
    Hardware { width: u16, height: u16 }, // a new frame in the hardware framebuffer
    Duplicate(Option<Frame<'a>>), // the core sent NULL; the last frame, if one exists
    Missing,                      // the core did not call video_refresh this frame
    Rejected(FrameFault),         // the core sent a frame that failed a check
}

pub enum Event {
    Geometry(GameGeometry),       // SET_GEOMETRY: new base size or aspect, same maximum
    AvInfo(AvInfo),               // SET_SYSTEM_AV_INFO: geometry and timing
    PixelFormat(PixelFormat),     // SET_PIXEL_FORMAT during a frame
    Rotation(Rotation),           // SET_ROTATION during a frame
    Shutdown,                     // the core asks to stop
    Message { text: String, frames: u32 }, // SET_MESSAGE: a notice for the UI
    Refused(Refusal),             // the host refused a request of the core, with the reason
}

pub struct GameGeometry { pub base_width: u16, pub base_height: u16,
                          pub max_width: u16, pub max_height: u16, pub aspect_milli: u32,
                          pub aspect_from_core: bool }
pub struct Timing { pub fps_mhz: u32, pub sample_rate_mhz: u32 }
pub struct AvInfo { pub geometry: GameGeometry, pub timing: Timing }

pub struct HwRefusal { pub context_type: u32, pub api: HwApi, pub major: u32, pub minor: u32,
                       pub reason: HwRefusalReason }
pub enum HwApi { OpenGl, OpenGles, Vulkan, Other }
pub enum HwRefusalReason { NotOffered, OutsideLoad }
```

`ContextOffer`, `ContextRequest`, `GlApi` and `GlVersion` are the plain types of `neptron-backend` (ADR 0022).

Free functions for save files (they do file I/O, so the session calls them off the frame thread):

```rust
pub fn save_folder(save_dir: &Path, folders: &[&str]) -> Result<PathBuf, SaveFileError>;
pub fn save_file_path(save_dir: &Path, content: &Path) -> Option<PathBuf>;
pub fn read_save_file(path: &Path) -> Result<Option<Vec<u8>>, SaveFileError>;
pub fn write_save_file(path: &Path, bytes: &[u8], backup: Backup) -> Result<(), SaveFileError>;
pub fn back_up_save_file(path: &Path) -> Result<(), SaveFileError>;
pub enum Backup { Refresh, Keep }
```

A free function for the arcade set check (it reads a file, so the caller runs it off the frame thread):

```rust
pub fn zip_entries<R: Read + Seek>(archive: &mut R) -> Result<Vec<ZipDirectoryEntry>, ZipError>;
pub struct ZipDirectoryEntry { pub name: String, pub crc32: u32, pub uncompressed_size: u32 }
```

`Pad` holds the 16 RetroPad buttons and the two analog sticks of one port. `Pad::apply(control, value)` takes one `Control` and value from an `InputEvent`. The session maps input devices to ports.

The session does not get a `SourceGeometry` from the host. The engine builds it from `AvInfo`, the frame sizes and its own settings (interlace, rotation).

### The order of calls

1. `Host::open`: claims the process, loads the library, checks the symbols and the API version, sets the six callbacks, calls `retro_init`, reads `retro_get_system_info`. The core declares its options here in most cases.
2. The session calls `hold_options` with the default values of `data/cores` and the stored values, the stored ones last (ADR 0016). The host applies each value when its key is declared: at once for the keys that `Host::open` declared, at the `SET_VARIABLES` call for a core that declares its options later.
3. `load_game`: prepares the content, calls `retro_load_game`, reads `retro_get_system_av_info`, makes the buffers, calls `retro_set_controller_port_device(port, device)` for ports 0 to 3, every port the host answers for (`MAX_PORTS`). The device is the one of `Host::set_pad_device` when the core lists it for the port in `SET_CONTROLLER_INFO`, else `RETRO_DEVICE_JOYPAD`, with one warning in the log of the load (ADR 0024). `Host::port_devices()` gives what each port got. Then the session reads `held_option_report()` and counts each entry in `Counters::refused_options`.
4. The session calls `read_save_file` and `load_save_ram`.
5. Each frame: `set_pad` for each port, then `run_frame`. The session uses the output before the next call.

For hardware rendering, `set_hw_offer` comes before step 3. After step 3, a core with `hw_request()` gets its context: the display makes it, then `set_hw_target` and `context_reset`, with the core context current (`docs/spec/hw-render.md`, section 3.1).
6. On a timer and on exit: `copy_save_ram`, then `write_save_file` on a worker thread or at exit.
7. Drop: `retro_unload_game` (if a game is loaded), `retro_deinit`.

## One core per process

libretro callbacks carry no user pointer, so the host keeps process-global state. The frontend ends between games and the launcher starts it again, because some cores do not unload cleanly. The host enforces this:

- A process-wide `AtomicBool` is set by the first `Host::open`, before the library is opened. It is never cleared. A second `Host::open` in the same process returns `OpenError::ProcessAlreadyUsed`, also after the first host is dropped or failed.
- The library is never closed. After `retro_deinit` the host keeps it mapped until the process exits. A core can leave atexit handlers, thread-local destructors or threads that point into its code; closing the library would make them crash at exit. The process re-executes for the next game, so the mapping costs nothing.
- Drop calls `retro_unload_game` and `retro_deinit` once each, in that order, and is safe to run after any failed step.

## Global state and the thread rule

`libretro.h` says that the frontend drives a core from one thread. The host makes that a type rule: `Host` is `!Send` and `!Sync`, so it stays on the thread that opened it.

The callback state (`State`) lives in a `Box` that the host owns. It holds the pixel format, the geometry and timing, the frame buffer, the audio buffer, the event and log queues, the options, the pads, the directory strings and the content strings.

For each call into the core, the host lends the box to a thread-local slot:

1. Move the box out of the host into the thread-local slot.
2. Call the core.
3. Move the box back.

Moving a box moves one pointer: no allocation, no lock. No lock is held across a call into the core.

A callback finds the state through the thread-local slot, with `try_with` and `RefCell::try_borrow_mut`, which do not panic. The invariants:

- The slot holds a state only during a call from the host into the core, on the host's thread.
- A callback on another thread, or a callback outside a call from the host (for example from a core thread after `retro_run` returned), finds no state. It never touches the state, and returns the default: `false` for the environment, `0` for input, the full count for audio (the samples are dropped, so a core that loops until its audio is taken does not hang).
- A callback that finds the slot borrowed (a nested callback) is treated the same way.
- Such a call that only reports a change (`SET_SYSTEM_AV_INFO`, `SET_GEOMETRY`, `SET_MESSAGE`, a log line) is copied and sent to the frame thread over a bounded channel. `run_frame` drains it before and after `retro_run`, with a sequence number that keeps a later call of the frame thread in force; the answer is then `true`. A full channel makes the host read the AV info again. Every other such call is refused, with one log line per kind. `docs/spec/core-threads.md` has the rules.
- Pointers that the host gives to the core (directory strings, option values, content data and strings, the log function) point into heap memory of the state. That memory does not move when the box moves. Each pointer stays valid as long as the header requires: directories for the life of the host, an option value until that option changes or the core declares the options again, content until `retro_unload_game`.

## Panics

No panic crosses an `extern "C"` callback. The callback code has no panic path: checked arithmetic, `get` instead of indexing, `try_with` and `try_borrow_mut`, `try_reserve` for the rare allocation. As a second line, each callback body runs in `catch_unwind` and returns the default on a panic. The dev profile unwinds, so this matters in tests. The release profile aborts, which is also safe.

## Unsafe code

`unsafe` is only in the module `ffi` and its child modules. The crate root carries `#![deny(unsafe_code)]` and allows it on `ffi` alone. `ffi` loads the library, calls the core, defines the callbacks, and reads the pointers that the core gives. It turns each raw value into a plain Rust value and passes it to safe code (`State` and the validators), which decides. Every `unsafe` block has a `// SAFETY:` comment that states the invariant.

## Frames

The video pointer is valid only during the callback. The host copies the frame into its own buffer during the callback, row by row, `width * bytes_per_pixel` bytes per row. The output frame is packed: its pitch is `width * bytes_per_pixel`.

`run_frame` returns `FrameOutput<'_>`, which borrows the host. The borrow checker ends the borrow before the next call into the core, so the data cannot change under the caller.

Why a copy, not a closure inside the callback: the session must present the frame, write audio and run the engine after `retro_run` returns. A closure inside the callback would run session code inside the core's call stack. The copy is one `memcpy` per row. A 320x240 XRGB8888 frame is 300 KiB, well under 0.1 ms on the target CPUs, against a frame budget of 16.6 ms.

The frame buffer holds `max_width * max_height * 4` bytes. The host makes it at `load_game` and makes it larger at a `SET_SYSTEM_AV_INFO` with a larger maximum (with `try_reserve`: a failed allocation refuses the change). It never allocates for a frame.

Checks on each frame, in order. A failed check gives `Video::Rejected(fault)` and the buffer keeps the last good frame:

| Check | Fault |
| --- | --- |
| `data` is null | not a fault: `Video::Duplicate(last frame)` |
| `data` is `RETRO_HW_FRAME_BUFFER_VALID` (`(void*)-1`) and no `SET_HW_RENDER` is accepted | `HardwareFrame` |
| no AV info yet (before `load_game` returned) | `NoGeometry` |
| `width` and `height` are 1 or more | `ZeroSize` |
| `width <= max_width`, `height <= max_height` (the current maximum) | `OverMaximum` |
| `pitch >= width * bytes_per_pixel` | `PitchTooSmall` |
| `pitch <= MAX_PITCH_BYTES` (32,768) | `PitchTooLarge` |

The last good frame stays in the buffer, so a duplicate gives the caller the pixels to show again. A core that calls `video_refresh` more than once in one `retro_run` gives the last call's result.

The host does not check the alignment of the video pointer, because it copies bytes.

A core with an accepted `SET_HW_RENDER` sends `RETRO_HW_FRAME_BUFFER_VALID` with the size of its picture. The host checks the size as for a frame in memory (`NoGeometry`, `ZeroSize`, `OverMaximum`; the pitch is not used) and gives `Video::Hardware { width, height }`. It copies nothing: the picture is in the framebuffer of the display. A null `data` stays a duplicate, with no last frame in memory.

## Audio

The host copies the samples of `audio_sample_batch` and `audio_sample` into one buffer of interleaved stereo `i16`. The buffer holds `max(4 * frames_per_run, 4096)` stereo frames, where `frames_per_run = ceil(sample_rate / fps)`. The host makes it at `load_game` and at a timing change. Samples beyond it are dropped and counted in `Dropped::audio_frames`. A null pointer with a count above zero is a dropped batch. A count whose sample total overflows is dropped.

`audio_sample_batch` returns the count that it got, also for dropped samples.

## Geometry and timing

The core gives floating-point values. The host converts each one time, with the stated rounding, and refuses what an integer contract type cannot hold.

| Value | Rule | Limit |
| --- | --- | --- |
| `base_width`, `base_height` | 1 or more | `MAX_DIMENSION_PX` (4,096) |
| `max_width`, `max_height` | at least the base size | `MAX_DIMENSION_PX` |
| `aspect_ratio` (`f32`) | `<= 0`, NaN or infinite means "width over height", as `libretro.h` says for `<= 0`. Otherwise `round(aspect * 1000)`, half away from zero | 1 to `MAX_ASPECT_MILLI` (100,000) thousandths |
| `fps` (`f64`) | finite, then `round(fps * 1000)` mHz | 1,000 to 1,000,000 mHz |
| `sample_rate` (`f64`) | finite, then `round(rate * 1000)` mHz | 1,000 to 384,000,000 mHz |

The derived aspect is `round(base_width * 1000 / base_height)`, in integers.

`GameGeometry::aspect_from_core` tells the two cases apart: `true` when the core reported an aspect above 0, `false` when the host used the derived aspect. The derived aspect is the shape of the frame as the core draws it. A reported aspect can be another shape: FinalBurn Neo reports the shape of the upright picture for a board that draws on its side. The session needs the difference for a turned source (`docs/spec/arcade.md`, section 11).

The sample rate is in millihertz, not hertz, because cores report fractions (32,040.5 Hz for some SNES cores).

- `retro_get_system_av_info` after `retro_load_game`: a value that fails a check fails the load with `LoadError::InvalidAvInfo`. The host unloads the game first.
- `SET_GEOMETRY`: `libretro.h` says the maximum does not change, so the host keeps the current maximum and checks the new base size against it. On success: `true` and `Event::Geometry`. On failure: `false` and `Event::Refused`.
- `SET_SYSTEM_AV_INFO`: the full check. On success the host grows the frame buffer if the maximum grew and the audio buffer if the frames per run grew, then answers `true` and adds `Event::AvInfo`. A value that fails a check gives `false` and `Event::Refused(Refusal::AvInfo)`. An allocation that fails gives `false` and `Event::Refused(Refusal::OutOfMemory)`.
- Either call before `load_game` has read the AV info: the host answers `true` and ignores it, because the AV info read after the load supersedes it. It logs this once.

The engine gets the event in the output of the frame where the core made the call. The frames after the call in the same `retro_run` use the new size.

## Pixel formats

| libretro | `PixelFormat` |
| --- | --- |
| `RETRO_PIXEL_FORMAT_0RGB1555` (0, the default) | `Xrgb1555` |
| `RETRO_PIXEL_FORMAT_XRGB8888` (1) | `Xrgb8888` |
| `RETRO_PIXEL_FORMAT_RGB565` (2) | `Rgb565` |

Another value: `false` and `Event::Refused`. A change during `run_frame` also adds `Event::PixelFormat`. A change during `load_game` is in `pixel_format()`.

## Rotation

`SET_ROTATION` takes a `const unsigned *`: the turn, counter-clockwise, that the picture needs to be upright, in quarter turns. The frame stays as the core draws it.

| Value | `Rotation` |
| --- | --- |
| 0 | `R0` |
| 1 | `R90` |
| 2 | `R180` |
| 3 | `R270` |

- 0 to 3: `true`. The host stores the value, and `Host::rotation()` gives it. It is `R0` until the core asks.
- A call during `run_frame` also adds `Event::Rotation` to the output of that frame. A call during `Host::open` or `load_game` only sets `Host::rotation()`.
- Another value: `false` and `Event::Refused(Refusal::Rotation { value })`. The stored value does not change.

FinalBurn Neo calls it in `retro_load_game` and when its vertical-mode option changes (`docs/spec/arcade.md`, section 8.2).

## Input

`set_pad(port, pad)` sets the state that the core reads in the next `run_frame`. `MAX_PORTS` is 4; a higher port is `InputError::NoSuchPort`.

`input_state(port, device, index, id)`:

- `RETRO_DEVICE_JOYPAD`, `id` 0 to 15: the button bit.
- `RETRO_DEVICE_JOYPAD`, `id == RETRO_DEVICE_ID_JOYPAD_MASK`: all 16 bits.
- `RETRO_DEVICE_ANALOG`, index 0 (left) or 1 (right), id 0 (x) or 1 (y): the axis.
- `RETRO_DEVICE_ANALOG`, index `RETRO_DEVICE_INDEX_ANALOG_BUTTON` (2): for id `L2` and `R2` the travel of the trigger (`Pad::triggers`, 0 to 32767); for every other button id 0 to 15, `ANALOG_BUTTON_DOWN` (32767) when the button is down, else 0 (ADR 0024).
- The device is read through `RETRO_DEVICE_MASK`, so a subclass (a DualShock) reads as its base device.
- Anything else, and any port at or above `MAX_PORTS`: 0.

`input_poll` does nothing: the state is already set.

### Input descriptors

`SET_INPUT_DESCRIPTORS` gives an array of `retro_input_descriptor` that ends with a null description. The host keeps `InputDescriptor { port, device, index, id, description }` for each entry, at most `MAX_INPUT_DESCRIPTORS` (256). A longer list is cut, and the cut is logged once (level warn). A description is a C string, read as every core string (at most `MAX_CORE_STRING_BYTES`); an entry whose description has no NUL in that range is skipped. A second call replaces the list. `Host::input_descriptors()` gives it. Nothing reads it in the MVP.

## Environment calls

An unknown call returns `false` and gets one log record (level warn) per command number. The host remembers up to 64 command numbers; after that it stops logging new ones. A known call that the host refuses also gets one log record per command number (level info).

| Call | Answer |
| --- | --- |
| `GET_CAN_DUPE` | `true`, writes `true` |
| `SET_PIXEL_FORMAT` | see Pixel formats |
| `GET_SYSTEM_DIRECTORY` | `true`, writes `HostConfig::system_dir` |
| `GET_SAVE_DIRECTORY` | `true`, writes `HostConfig::save_dir` |
| `SET_VARIABLES` | `true`, declares the options (see Core options) |
| `GET_VARIABLE` | `true` with the current value when the key is declared; otherwise `false` |
| `GET_VARIABLE_UPDATE` | `true`, writes whether a value changed since the last call |
| `GET_CORE_OPTIONS_VERSION` | `true`, writes 2 |
| `SET_CORE_OPTIONS`, `SET_CORE_OPTIONS_INTL` | `true`, declares the options from the definitions (the `us` part of the `_INTL` form) |
| `SET_CORE_OPTIONS_V2`, `SET_CORE_OPTIONS_V2_INTL` | `false`: the host shows no category. It declares the options from the definitions all the same |
| `SET_CORE_OPTIONS_DISPLAY` | `true`, shows or hides a declared option; an unknown key is ignored |
| `SET_CORE_OPTIONS_UPDATE_DISPLAY_CALLBACK` | `true`, keeps the callback; a null struct or callback removes it. The host calls it after each change of `set_option` |
| `GET_LOG_INTERFACE` | `true`, writes the log function (see Log) |
| `SET_INPUT_DESCRIPTORS` | `true`, stores the list (see Input descriptors) |
| `SET_CONTROLLER_INFO` | `true`; the host keeps the list (`ControllerType { port, id, description }`, at most `MAX_CONTROLLER_TYPES` (64) per port for `MAX_CONTROLLER_PORTS` (16) ports, a cut logged once). `Host::controllers()` gives it |
| `GET_INPUT_BITMASKS` | `true` |
| `SHUTDOWN` | `true`, `Event::Shutdown` |
| `SET_GEOMETRY`, `SET_SYSTEM_AV_INFO` | see Geometry and timing |
| `SET_SUPPORT_NO_GAME` | `true`, recorded: `load_game(None)` is then allowed |
| `SET_MEMORY_MAPS` | `false`, logged once. Nothing in the MVP reads core memory maps |
| `GET_LANGUAGE` | `true`, writes `RETRO_LANGUAGE_ENGLISH` |
| `SET_MESSAGE` | `true`, `Event::Message` with the text (at most 1,024 bytes) and the frame count |
| `GET_AUDIO_VIDEO_ENABLE` | `true`, writes video and audio enabled (3) |
| `SET_ROTATION` | see Rotation |
| `SET_HW_RENDER` | see Hardware rendering |
| `GET_PREFERRED_HW_RENDER` | `true` with the preferred type of the offer (see Hardware rendering); `false`, logged once, with an empty offer |
| `GET_HW_RENDER_INTERFACE` | `false`, logged once: a GL context has no interface |
| `SET_HW_RENDER_CONTEXT_NEGOTIATION_INTERFACE`, `GET_HW_RENDER_CONTEXT_NEGOTIATION_INTERFACE_SUPPORT` | `false`, logged once: Vulkan only |
| `SET_HW_SHARED_CONTEXT` | `false`, logged once: the core never shares the context of the frontend |
| `SET_CONTENT_INFO_OVERRIDE` | `true`, records `need_fullpath` per extension (see Content) |
| `GET_GAME_INFO_EXT` | `true` during and after `retro_load_game`, writes a pointer to the extended content information; `false` with no content |
| `GET_DISK_CONTROL_INTERFACE_VERSION` | `true`, writes 1 (see `docs/spec/disc-games.md`, section 7) |
| `SET_DISK_CONTROL_INTERFACE`, `SET_DISK_CONTROL_EXT_INTERFACE` | `true`, keeps the callbacks; a later call replaces them |
| any other | `false`, logged once |

A call whose data pointer is null where the header needs one returns `false`.

### Which option API the MVP cores need

All three cores use the `libretro_core_options.h` template of libretro-common (checked in the upstream sources of libretro-fceumm, snes9x and Genesis-Plus-GX). The template asks `GET_CORE_OPTIONS_VERSION`. With version 0 it builds the version 0 strings from its v2 definitions, with the default value first, and calls `SET_VARIABLES`. The template then calls `SET_CORE_OPTIONS_DISPLAY`, whose answer it ignores. The host answers version 2 since S05 (ADR 0025), so the template now calls `SET_CORE_OPTIONS_V2` with its labels and help texts.

### Calls that the MVP cores need for content

FCEUmm and Genesis Plus GX report `need_fullpath = true` in `retro_get_system_info`. They call `SET_CONTENT_INFO_OVERRIDE` with `need_fullpath = false` for their ROM extensions, and read the data through `GET_GAME_INFO_EXT`. Without these two calls they read the file from its path, and zip content would be impossible for NES and Mega Drive. The host supports both calls for this reason. Snes9x reports `need_fullpath = false`.

## Hardware rendering

A core that draws with GL or GLES asks for a context with `SET_HW_RENDER` in `retro_load_game`. The display makes the context (`CoreRender` of `neptron-backend`, ADR 0022); the host answers the core and gives it the two callbacks of the frontend. The host decides nothing about the GPU.

### The offer and the answer

The session gives the host the offer of the display with `set_hw_offer` before `load_game`. Until then the offer is empty, and the host answers every `SET_HW_RENDER` with `false`, as before hardware rendering.

The host reads `retro_hw_render_callback` with its `bool` fields as bytes, so any byte that the core wrote is a valid value. It turns the context type and the version into a `ContextRequest`:

| Context type | Request |
| --- | --- |
| `OPENGL` | `GlCompatibility` 2.0 |
| `OPENGLES2` | `Gles` 2.0 |
| `OPENGLES3` | `Gles` 3.0 |
| `OPENGLES_VERSION` | `Gles`, `version_major.version_minor` |
| `OPENGL_CORE` | `GlCore`, `version_major.version_minor` |
| `VULKAN`, Direct3D, RSX, any other value | no request |

libretro.h uses the version fields only for `OPENGL_CORE` and `OPENGLES_VERSION`. A version above 255 has no request. `stencil` counts only with `depth`, as the header says. `bottom_left_origin` gives the `FrameOrigin` of the request.

`SET_HW_RENDER` returns `true` when the call comes inside `retro_load_game` and the offer holds the API at the version or later (`ContextOffer::holds`). Then the host writes `get_current_framebuffer` and `get_proc_address` into the struct of the core, keeps the request and the two context callbacks, and `hw_request()` gives the request. Otherwise it returns `false`, writes nothing, and `hw_refusal()` gives what the core asked for (`HwApi`, major, minor) and why (`NotOffered`, `OutsideLoad`), for the notice of a game that does not start. The last call of the load wins: an accepted call replaces the earlier request and clears the refusal; a refused call drops the earlier request. A call outside the load never drops an accepted request: the core has its context already. Each call gets one log record (level info).

`GET_PREFERRED_HW_RENDER` writes the preferred type of the offer: `OPENGL_CORE` when the offer has desktop GL with the core profile, else `OPENGLES3` for GLES 3.0 or later, else `OPENGLES2` for GLES 2.0, else `OPENGL` for desktop GL with the compatibility profile. A core that picks its renderer by this call then picks GL.

### The callbacks of the frontend

`get_current_framebuffer` and `get_proc_address` read process globals, not the lent state: the framebuffer name in an `AtomicU32` and the lookup in a `OnceLock`. So a core that asks on its own thread still gets the answer. One core runs per process, so a process global is correct. `set_hw_target(framebuffer, lookup)` sets both after the display made the context. Until then, and after `context_destroy`, the framebuffer is 0; until then every lookup gives null. The first lookup stays for the process. The lookup gives 0 or the address of a C function with the signature of the GL function of the name, valid while the process runs; `get_proc_address` casts that address to a function pointer, so the contract sits in the docs of `set_hw_target`, and every display keeps it. `get_proc_address` reads the name as every core string (at most `MAX_CORE_STRING_BYTES`) and returns null for a lookup of 0.

### The context callbacks of the core

`context_reset()` calls the `context_reset` of the core, and `context_destroy()` calls its `context_destroy`, each with the state lent as for any call into the core. The caller makes the core context current first. A null callback gets no call. `context_destroy` runs only once after each `context_reset`, so a second call does nothing; after a lost context the session calls `context_reset` again with no `context_destroy`, as the header says. Both return `RunError::NoGame` before `load_game` and `RunError::NoHwRender` with no accepted request. The host never calls them on its own: the session calls `context_destroy` before it drops the host, with the core context current, so that `retro_unload_game` also finds it current. A host that drops after `context_reset` with no `context_destroy` writes one line to stderr, because nothing reads its log then.

## Log

The log callback of `libretro.h` is variadic (`printf` style). Stable Rust cannot define a variadic function. The host answers `GET_LOG_INTERFACE` with a function written in C, in `src/log_shim.c`, compiled with the `cc` crate:

```c
void neptron_libretro_log_printf(unsigned level, const char *fmt, ...);
```

It formats the message with `vsnprintf` into a stack buffer of 1,024 bytes (longer messages are cut) and calls one Rust function through a function pointer, which the host sets once in `Host::open`, before the core can get the log function. The Rust function finds the state through the thread-local slot, as the other callbacks do. A message from another thread goes to the frame thread over the bounded channel of `docs/spec/core-threads.md`, with the same limit of 1,024 bytes, and comes with the frame of the next drain.

Why not answer `false`: Snes9x calls its log pointer without a null check on some paths (an unknown controller port, a failed multi-cart load), so `false` can crash it. FCEUmm and Genesis Plus GX use their own logger when the call fails, and lose nothing. A core log is also the best way to see why a ROM does not load. The shim is a short C file with no state except the function pointer, and `cc` is already the build tool of the Switchres crate.

`LogRecord { level, source, text }`: the source is the core or the host. The log queue holds 64 records of at most 1,024 bytes each, made once at `Host::open`. A record beyond that is counted in `Dropped::log_records`. `run_frame` clears the queue at its start; `FrameOutput::logs` and `Host::logs` show the records of the last call. The error-level records also go to a store of their own, `ERROR_LOG_CAPACITY` (16) records made at `Host::open`, which keeps the first ones of a call: `Host::error_logs`. A noisy load fills the queue before its last lines (FinalBurn Neo logs 57 lines for one set), and the error lines at its end say why it failed. `Host::dropped_logs` gives the records of the last call that the full queue dropped. The host writes no log itself: the session forwards the records to its own log.

## Content

`load_game(Some(request))`:

1. A game is loaded already: `LoadError::GameAlreadyLoaded`.
2. The path must be UTF-8 (`libretro.h` says paths are UTF-8): otherwise `LoadError::InvalidPath`.
3. The path ends in `.zip` (any case) and the core did not set `block_extract`: zip content (below). Otherwise: plain content.
4. `need_fullpath` for the content is the override for its extension (from `SET_CONTENT_INFO_OVERRIDE`), else the value from `retro_system_info`.

Plain content: with `need_fullpath`, the core gets the path and no data. Without it, the host reads the file (at most `MAX_CONTENT_BYTES`, 64 MiB; more is `LoadError::ContentTooLarge`) and the core gets the path and the data. A file or a zip entry with no byte is `LoadError::EmptyContent`: the data pointer of empty content would point to nothing, and a core that reads a header before it checks the size would crash. The game list shows the start failure notice: `{name} did not start: the core cannot load the content: the game file {path} is empty.`

Zip content:

- The host opens the archive read-only and never changes it.
- It takes the first entry in central-directory order that is not a directory and whose extension is in `request.extensions` (compared without case).
- No such entry: `LoadError::Zip { path, source: ZipError::NoMatchingEntry { extensions } }`.
- `need_fullpath` for the entry's extension: `LoadError::ZipNeedsFullPath`. The MVP does not extract to a file.
- The entry is read into memory: stored or deflate only, at most `MAX_CONTENT_BYTES`, CRC-32 checked. A damaged archive, an encrypted entry, another method, ZIP64, a multi-disk archive or an entry above the limit is a typed `ZipError`.
- The core gets the data and the path `<archive path>#<entry name>`, as RetroArch names it.

`GET_GAME_INFO_EXT` gives: `full_path` (the plain path, or the archive path with the entry), `archive_path` and `archive_file` (zip only), `dir` (the folder of the file or archive), `name` (the file or entry name without folder and extension), `ext` (lower case), `data` and `size` (null and 0 with `need_fullpath`), `file_in_archive`, and `persistent_data = true`: the host keeps the data until `retro_unload_game`.

`load_game(None)`: allowed only after `SET_SUPPORT_NO_GAME` with `true`; otherwise `LoadError::NoContent`. The core gets a null `retro_game_info`.

`retro_load_game` returns false: `LoadError::Refused`. The game is not loaded, the host stays open, and `Host::logs` holds what the core logged.

ROMs and BIOS files are user data. The host opens content read-only and never writes, renames or deletes anything under a content folder or the system folder.

### The zip reader

The host reads zip files with `miniz_oxide` (raw deflate) and its own central-directory reader.

- `miniz_oxide` is pure Rust, licensed MIT, Zlib or Apache-2.0, and has one dependency (`adler2`, 0BSD, MIT or Apache-2.0). It compiles in about one second. It is the deflate code that `flate2` and the Rust standard library's backtrace code use.
- The `zip` crate with only deflate pulls in `flate2`, `crc32fast`, `indexmap` and more, and also writes archives. The host needs one read path.
- The reader works on `Read + Seek`, so the tests build archives in memory, damaged ones too. CRC-32 is a 256-entry table in the crate.

`zip_entries(archive)` lists the files of an archive with the same central-directory reader: name, CRC-32 and uncompressed size, in central-directory order, folder entries left out. It reads only the end record and the central directory, and no entry data, so it does not check a CRC-32, the method or the encryption flag. The listing runs in the menu process for a file of the share, so it has its own smaller limits: a central directory of at most `MAX_LISTING_DIRECTORY_BYTES` (1 MiB) and at most `MAX_LISTING_NAME_BYTES` (256 KiB) of returned names. A set over either limit is `ZipError::ListingTooLarge`. The count of the end record bounds no allocation: the list reserves at most one entry per 46-byte header in the directory read. A count that differs from the entries of the directory, high or low, is `ZipError::CentralDirectory`. A ZIP64 archive or entry, a multi-disk archive and a damaged directory are a typed `ZipError` too. The arcade set check (`docs/spec/arcade.md`, section 10) compares the list with the ROMs of a set; `neptron-session` re-exports the function, because the app reaches the host only through the session.

## Save RAM

`copy_save_ram` reads `retro_get_memory_data(RETRO_MEMORY_SAVE_RAM)` and `retro_get_memory_size` and copies the bytes into the caller's buffer. `load_save_ram` copies bytes into the core's memory. Both run between frames, never during a call into the core.

- Null data or size 0: the core has no save RAM. `copy_save_ram` gives 0 bytes; `load_save_ram` reports 0 bytes loaded.
- Size above `MAX_SAVE_RAM_BYTES` (16 MiB): `SaveRamError::TooLarge`.
- A file of a different size than the core's save RAM: the host loads the smaller of the two lengths, as RetroArch does, and leaves the rest of the core's memory as the core set it. `SaveRamLoad { loaded, file_len, ram_len }` reports this, so the session can log it. The next write has the core's size.

`save_file_path(save_dir, content)` is `<save_dir>/<content file stem>.srm`, the RetroArch name. For a zip it is the stem of the archive.

The save file follows the folders of the game below its system's ROM folder. The session passes `save_folder(save_dir, folders)` as the folder:

| ROM file | Save file |
| --- | --- |
| `roms/snes/Chrono Trigger.sfc` | `saves/snes/Chrono Trigger.srm` (the flat RetroArch name, as before) |
| `roms/snes/hacks/Chrono Trigger.sfc` | `saves/snes/hacks/Chrono Trigger.srm` |
| `roms/snes/a/b/Chrono Trigger.zip` | `saves/snes/a/b/Chrono Trigger.srm` |

So two games of one name in two folders keep two saves. A folder name longer than 255 bytes (the ext4 limit of the state partition; exFAT takes 255 UTF-16 units, up to 765 bytes) cannot be a save folder: the app gives such a game the flat save and settings paths, logs one line, and the game starts. Two files with the same stem in one folder (`Chrono Trigger.sfc` beside `Chrono Trigger.zip`) share one save, as in RetroArch. The core's save directory (`GET_SAVE_DIRECTORY`) stays `saves/<system>/`, so files that a core writes there itself keep their paths.

`save_folder` makes each missing folder with `create_dir` and syncs it into its parent. A folder name can hold any character that the share allows. A name that could leave the save folder (empty, `.`, `..`, a leading dot, `/`, `\` or NUL) is `SaveFileError::BadFolderName`. An entry on the way that is a symbolic link or not a folder is `SaveFileError::NotAFolder`: a link is never followed.

`write_save_file(path, bytes, backup)` writes atomically:

1. Remove a stale `<name>.srm.tmp` (a missing file is fine), then create it with `create_new`, so a symlink at that path is never followed. Write, `fsync`.
2. With `Backup::Refresh`, `back_up_save_file(path)`: if `<name>.srm` exists, copy it the same way to `<name>.srm.bak.tmp`, `fsync`, rename it to `<name>.srm.bak`. With `Backup::Keep`, the `.bak` stays as it is.
3. Rename `<name>.srm.tmp` to `<name>.srm`. `fsync` the folder.

At every moment `<name>.srm` is the old file or the new file. A crash leaves a `.tmp` file, which the next write removes.

The session keeps one `.bak` per save file, made once per game session: before its first write, the writer thread calls `back_up_save_file`, so the `.bak` is the save as it was when the game started. Every later write of the session uses `Backup::Keep`. A save that the game spoils in play (a new game on the wrong slot, a save it clears) never reaches the `.bak` in that session. A failed backup writes nothing, and the next flush tries again.

A core that gives zero bytes of save RAM after it had save RAM at launch (it drops its pointer for a moment) gets no write: an empty file never replaces a save. A core with no save RAM at launch gets no file.

### Saves of the earlier flat layout

Before the save followed the folders, every game of one name in a system used `saves/<system>/<stem>.srm`. The app sets `GameLaunch::adopt_flat_save` for a game in a folder when no game file of that stem, with an extension of the system, is at the top of a ROM folder of the system (its folder or an alias, in any ASCII case). Then the flat save is the one that the game used (with any other game of its name in another folder). At launch, when the game's own save file is missing and the flat save exists, the session copies the flat save to the game's own path (temp file, fsync, rename), and loads the copy. The question is settled once per game: the empty file `<save>.srm.adopted` beside the game's own save records it, also when nothing was copied, so a save that the player removes later to start again does not come back. Two games of one name in two folders each take one copy of the same flat save, as both used it before; each then keeps its own. A ROM or a folder that is moved or renamed later leaves its save behind, at the old path. The flat save is never moved, changed or removed. When a game of that stem is at the top, the flat save belongs to it, and the game in the folder starts with no save. A game at the top keeps the flat path, so nothing moves for it. The per-game settings file follows the same rule (`Storage::copy_game_file` of `neptron-settings`, with `<file>.toml.adopted`).

`read_save_file(path)`: a missing file is `Ok(None)`. A file above `MAX_SAVE_RAM_BYTES` is an error.

## Core options

`SET_VARIABLES` gives an array of `{ key, "Description; default|value2|value3" }` that ends with a null key. The host reads at most `MAX_OPTIONS` (1,024) entries. An entry with no `"; "`, an empty value list or an empty value is skipped and logged. A second declaration replaces the list. A key that is still declared keeps its value when the frontend chose it (a held value that applied, or `set_option`) and the new list has it; else it takes its new default.

The version 1 and 2 calls give the same list, with a label for each value, a help text (`info`) and a default value that need not be the first. A default that is not in the list makes the first value the default. A list of more than 128 values is cut. `SET_CORE_OPTIONS_DISPLAY` sets the visible flag of a key; a new declaration keeps the flag of a key that stays.

`CoreOption` holds the key, the description, the help text, the values with their labels, the default, the current value and the visible flag. The current value starts as the default. `set_option(key, value)`: an undeclared key is `OptionError::UnknownKey`, a value not in the list is `OptionError::UnknownValue`. A change sets the flag that `GET_VARIABLE_UPDATE` reads. The quick menu uses `set_option` after the load.

### Held values (ADR 0016)

Some cores declare their options only inside `retro_load_game`: FinalBurn Neo knows the DIP switches of a game only then. The core reads its values with `GET_VARIABLE` right after it declares them, inside the same call, so the session cannot call `set_option` between the two. The host holds the initial values for it:

1. `hold_options(values)` keeps a copy of the `(key, value)` pairs for the life of the host, in place of the ones held before. A later pair for the same key wins. At most `MAX_OPTIONS` keys are kept; more are cut, and the cut is logged once.
2. Each held value has an applied state. A held key that is declared already gets its held value at once, if the value is in its list, and the value is applied. This is a change as `set_option` makes it, and it sets the update flag.
3. At each later `SET_VARIABLES`, the host reads the new list. A held value that never applied gets applied when the new list has it, also for a key that was declared before. Every other key that was declared before keeps its current value if it is still valid (the rule above). A key whose held value was applied once, or that `set_option` changed, keeps its current value: a change from the quick menu is never undone by a second declaration. A held value applied at a declaration does not set the update flag, because the core reads its values after it declares them.
4. `held_option_report()` gives each held value that never applied: `OptionError::UnknownKey` for a key that the core has not declared, `OptionError::UnknownValue` for a value that the list of its key does not have. The session reads it after `load_game`.

The settings crate keeps option values as unknown keys under `[core.<name>]` until open point OP-022 is decided. The session gives them to `hold_options` before the load.

## Errors

Each module owns its error enum, made with `thiserror`. Each variant carries the value, the limit or the path.

- `OpenError`: `ProcessAlreadyUsed`, `InvalidPath` (a folder path that is not UTF-8), `Library` (the file is not a loadable library), `MissingSymbol { name }`, `ApiVersion { found, expected }`, `InvalidSystemInfo`, `HostPoisoned`.
- `LoadError`: `GameAlreadyLoaded`, `NoContent`, `InvalidPath`, `ReadContent`, `ContentTooLarge`, `EmptyContent`, `Zip { path, source: ZipError }`, `ZipNeedsFullPath`, `Refused`, `InvalidAvInfo`, `OutOfMemory`, `HostPoisoned`.
- `ZipError`: `Io`, `NoEndOfCentralDirectory`, `MultiDisk`, `Zip64`, `CentralDirectory`, `NoMatchingEntry`, `Encrypted`, `Method`, `ListingTooLarge`, `TooLarge`, `LocalHeader`, `Inflate`, `SizeMismatch`, `Crc`.
- `RunError`: `NoGame`, `HostPoisoned`.
- `SaveRamError`: `NoGame`, `TooLarge`, `OutOfMemory`, `HostPoisoned`.
- `SaveFileError`: `Read`, `Write`, `TooLarge`, `NoFileName`.
- `OptionError`: `UnknownKey`, `UnknownValue`. `InputError`: `NoSuchPort`.

`HostPoisoned` means the state box did not come back from a call into the core. The design makes this impossible; the error replaces an `expect`.

## Limits

| Constant | Value |
| --- | --- |
| `MAX_DIMENSION_PX` | 4,096 |
| `MAX_PITCH_BYTES` | 32,768 |
| `MAX_ASPECT_MILLI` | 100,000 |
| `MIN_FPS_MHZ`, `MAX_FPS_MHZ` | 1,000, 1,000,000 |
| `MIN_SAMPLE_RATE_MHZ`, `MAX_SAMPLE_RATE_MHZ` | 1,000, 384,000,000 |
| `MAX_CONTENT_BYTES` | 64 MiB |
| `MAX_CENTRAL_DIRECTORY_BYTES` | 16 MiB |
| `MAX_LISTING_DIRECTORY_BYTES`, `MAX_LISTING_NAME_BYTES` | 1 MiB, 256 KiB (the zip listing) |
| `MAX_SAVE_RAM_BYTES` | 16 MiB |
| `MAX_CORE_STRING_BYTES` | 16,384 |
| `MAX_OPTIONS` | 1,024 |
| `MAX_INPUT_DESCRIPTORS` | 256 |
| `MAX_CONTENT_OVERRIDES` | 64 |
| `MAX_PORTS` | 4 |
| `EVENT_CAPACITY` | 32 per frame |
| `LOG_CAPACITY`, `LOG_TEXT_MAX_BYTES` | 64 records, 1,024 bytes |
| `MAX_LOGGED_COMMANDS` | 64 |
| `MESSAGE_MAX_BYTES` | 1,024 |

## No allocation in the frame path

`run_frame` allocates nothing in the steady state. The frame buffer, the audio buffer, the event queue and the log queue (with the text buffer of each record) are made at `Host::open` or `load_game`, or at a timing change. The exceptions are rare and bounded: `Event::Message` allocates its text, a `SET_SYSTEM_AV_INFO` with a larger maximum grows the buffers, a `SET_VARIABLES` allocates the option list, a `SET_INPUT_DESCRIPTORS` allocates the descriptor list.

## Tests

`cargo nextest` runs each test in its own process. The host allows one core per process, so the tests depend on that; plain `cargo test` would fail the second test of a binary.

- Unit tests of each safe module: geometry conversion and every refusal, option parsing, the zip reader (stored, deflate, damaged archives of each kind, no entry, too large, ZIP64, encrypted, CRC), save files (round trip, backup, stale temp file, a symlink at the temp path, wrong size), pads, the log queue.
- Unit tests in `ffi` with a fake core made of Rust `extern "C"` functions: a wrong API version, zip content for a core without `need_fullpath`, `SET_CONTENT_INFO_OVERRIDE` with `GET_GAME_INFO_EXT`, hostile frames, audio and environment data, callbacks with no host active.
- Integration tests with `neptron-testcore` (the built `cdylib`, found next to the test binary as in the test core's own load test) and `neptron-testkit` (scripted input, fake audio, simulated clock): the frame hash of every frame equals `expected_hash`, audio counts and samples match, geometry and AV changes arrive at their frames, a duplicate frame, input read-back, save RAM through a file, core options, the unknown call logged once, a refused load with the core's log, a zip for a core that needs a path, a library that is not a core, a missing symbol and a second host.
- The arcade cases, with the test core: held values for options that the core declares and reads in `retro_load_game`, a 240x320 board drawn on its side (320x240 frames, aspect 750) with `R90` at load and `R180`, `R270`, a refused value and `R0` in frames, and an aspect of 0 with a turn. With the fake core: input descriptors (a cut list, a null pointer), the rotation at load and in a frame, held values that reach a late declaration with no update flag. Unit tests: the zip listing (folders left out, no entry data read, each refusal).
