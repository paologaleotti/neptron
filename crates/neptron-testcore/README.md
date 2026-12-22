# neptron-testcore

A libretro core that follows a script, for tests. It reads its script from the file that the environment variable `NEPTRON_TESTCORE_SCRIPT` names. The test core is never in the image.

## Must never depend on

- Any NEPTRON crate except `neptron-libretro-sys`

## Rules

- `unsafe` is allowed only in `src/ffi.rs`: the exported libretro functions and the calls into the frontend callbacks. Each block has a `// SAFETY:` comment. Every other module carries `#![forbid(unsafe_code)]`.
- No features.

## Script format

A script is a UTF-8 text file. A byte sequence that is not UTF-8 is an error, reported with its line. Each line holds one keyword and its arguments, separated by spaces. A `#` starts a comment to the end of the line. Blank lines do not count. Every number is an unsigned decimal integer, ASCII digits only (no sign, no separators): frequencies in millihertz or hertz, sizes in pixels, aspect ratios in thousandths.

The first line is the header `neptron-testcore <version>`, version 1 to 11. Version 2 adds the setup lines `load` and `load_error`. Version 3 adds the actions `log` and `message`. Version 4 adds the setup line `pattern`. Version 5 adds the setup line `hw_render` and the actions `hw_null`, `hw_none`, `hw_dirty` and `hw_fbo0`. Version 6 adds the setup line `discs`. Version 7 adds the setup line `controllers`. Version 8 adds the setup line `options_v2`. Version 9 adds the setup line `states`. Version 10 adds the setup line `scale_live`. Version 11 adds the setup line `descriptors`. A script of an older version that has one of them is an error.

The setup lines come next. Each one is optional and can appear once.

| Line | Meaning | Default |
| --- | --- | --- |
| `pixel_format <xrgb8888\|rgb565\|0rgb1555>` | The pixel format. For `0rgb1555`, the libretro default, the core does not call `SET_PIXEL_FORMAT` | `xrgb8888` |
| `geometry <width> <height> <aspect_milli>` | The base geometry at load. An aspect of 0 means width over height | `320 240 0` |
| `max_size <width> <height>` | The maximum frame size at load | the geometry size |
| `timing <fps_mhz> <sample_rate_hz>` | Frame rate and audio sample rate at load | `60000 48000` |
| `audio <batch\|single\|off>` | One `audio_sample_batch` call per frame, one `audio_sample` call per stereo frame, or no audio | `batch` |
| `save_ram <bytes>` | Size of the save RAM. 0 means none | `0` |
| `options <init\|load>` | When the core declares its options. `load`: it also declares them in `retro_load_game`, with `neptron_testcore_dip` added, then reads each one with `GET_VARIABLE` and logs `option <key> = <value>` at info level, as FinalBurn Neo declares its DIP switches | `init` |
| `rotation <value>` | The core calls `SET_ROTATION` with this value in `retro_load_game`, after the options. Any value up to 4294967295, so a test can send one that the frontend refuses | none |
| `load_error <text>` | Version 2. `retro_load_game` logs the text (the rest of the line) at error level, after the rotation, as a core logs why a game cannot run | none |
| `load <ok\|refuse\|shutdown>` | Version 2. What `retro_load_game` does last: return true; return false, as a core that refuses the content; or call `RETRO_ENVIRONMENT_SHUTDOWN` and return true, as a core that shows its own error screen | `ok` |
| `hw_render <type> <major> <minor> [depth] [stencil] [bottom_left]` | Version 5. The core draws with GL (see GL core). `<type>` is `gles2`, `gles3`, `gles` (`OPENGLES_VERSION`), `gl` (`OPENGL`) or `glcore` (`OPENGL_CORE`); the version is 0 to 255. Each flag at most once, in any order | none: the core draws in memory |
| `discs <count>` | Version 6. The core holds `<count>` discs (1 to 16) and gives the extended disc control interface in `retro_load_game` (see Discs) | none: no disc control interface |
| `controllers` | Version 7. The core announces its controller types in `retro_load_game` and reports what it reads (see Controllers) | none: no controller types, no report |
| `options_v2` | Version 8. In `retro_load_game` the core declares `neptron_testcore_mode` (`alpha`, `beta`, `gamma`; default `alpha`), `neptron_testcore_level` (`1`, `2`, `3` with the labels `One`, `Two`, `Three`; default `2`) and `neptron_testcore_restart` (`off`, `on`; default `off`) with `SET_CORE_OPTIONS_V2` when the frontend answers version 2 or more, else with `SET_VARIABLES`. It gives an update display callback that hides `neptron_testcore_restart` at level 3, and applies that rule once. It logs `option <key> = <value>` at info level for the three options at load, and for the mode and the level after each `GET_VARIABLE_UPDATE` that says a value changed: the restart option takes effect only at the next load | none |
| `states` | Version 9. The core makes save states. `retro_serialize_size` gives the size of a state: 86 bytes and the save RAM. A state holds every value that changes a later frame, its sound or its requests: the frame number, the next event, the AV info, the frame size, the audio clock, the last frame size, a pending AV announce and the save RAM. `retro_serialize` and `retro_unserialize` take exactly that size; `retro_unserialize` refuses a state with a wrong magic, a frame size beyond the maximum of the script or an event index past the script, and the core does not change | none: `retro_serialize_size` gives 0 |
| `scale_live` | Version 10. With `hw_render`: the core reads `neptron_testcore_scale` after each `GET_VARIABLE_UPDATE` that says a value changed, not only in `retro_load_game`, and logs `scale <k>` at info level. It sends the frame of the read at the old size. In the next frame it sends `SET_SYSTEM_AV_INFO` with every size at the new scale and draws at it, as a GL core that rebuilds its buffers. A save state does not hold the scale | none: the scale of the load holds until the next load |
| `descriptors` | Version 11. In `retro_load_game` the core calls `SET_INPUT_DESCRIPTORS` with the names of the joypad of port 0 (`DESCRIPTORS`): the four directions, `Weak Punch` (Y), `Medium Punch` (X), `Strong Punch` (L), `Weak Kick` (B), `Medium Kick` (A), `Strong Kick` (R), `Coin` (Select) and `Start` | none: no descriptors |
| `pattern <noise\|shape>` | Version 4. What the frames show. `noise`: a hash of the frame number, the buttons and the position (`pixel`), so every frame differs. `shape`: the same test card in every frame (`shape_pixel`), drawn on the upright picture: a white border, a green diagonal from the top-left to the bottom-right corner, a red circle that is round on the glass, a yellow arrow that points to the top and a blue top-left corner. The card takes the turn of the `rotation` setup line and the reported aspect as the shape of the upright picture (0: square pixels). A `rotation` action does not change it | `noise` |

Event lines follow: `at <frame> <action>`. Frame 0 is the first `retro_run` after `retro_load_game` or `retro_reset`. The frame numbers must not go down. Events of one frame run in file order, before the core sends that frame.

| Action | What the core does |
| --- | --- |
| `geometry <width> <height> <aspect_milli>` | Calls `SET_GEOMETRY`. Frames take the new size |
| `av_info <width> <height> <aspect_milli> <max_width> <max_height> <fps_mhz> <sample_rate_hz>` | Calls `SET_SYSTEM_AV_INFO`. Frames take the new size, audio the new rate |
| `size <width> <height>` | Sends frames of a new size and tells the frontend nothing, as some real cores do |
| `dupe` | Sends no frame data (`NULL`) for this frame, if the frontend allows duplicate frames |
| `sram_write <offset> <byte>` | Writes one byte of save RAM |
| `shutdown` | Calls `RETRO_ENVIRONMENT_SHUTDOWN` |
| `unknown_env` | Calls environment command `0x24E54` (`RETRO_ENVIRONMENT_PRIVATE \| 0x4E54`, `UNKNOWN_ENVIRONMENT_COMMAND`) with null data. No frontend knows it, so a host can test how it answers an unknown call |
| `get_variable <key> <offset>` | Calls `GET_VARIABLE` for a core option and writes the answer code to the save RAM byte at `offset` (see Core options) |
| `rotation <value>` | Calls `SET_ROTATION` with the value. The frames do not change: the core sends them as the board draws them |
| `log <debug\|info\|warn\|error> <text>` | Version 3. Writes the text (the rest of the line) to the log interface at that level |
| `message <frames> <text>` | Version 3. Calls `SET_MESSAGE` with the text (the rest of the line) for that many frames |
| `hw_null` | Version 5, GL core only. Sends `NULL` for this frame and draws nothing |
| `hw_none` | Version 5, GL core only. Draws nothing and makes no video call |
| `hw_dirty` | Version 5, GL core only. Draws the card, then leaves a scissor box with the scissor test on, blending on, another viewport and framebuffer 0 bound |
| `hw_fbo0` | Version 5, GL core only. Draws the card into framebuffer 0, not into the framebuffer of the frontend, and sends the frame |

The parser checks every value. A size must fit the maximum size in force at that line. A `hw_*` action in a script with no `hw_render` line is an error. Limits: sizes 1 to 4096 pixels, rotation 0 to 4294967295, frame rate 1,000 to 1,000,000 mHz, sample rate 1 to 384,000 Hz, aspect up to 100,000, save RAM up to 16 MiB (the constants in `src/script.rs`). An error names the line. A script with an error makes `retro_load_game` return false.

The format is append-only. A new keyword or action can come in a later version. A keyword never changes its meaning or its arguments.

Example:

```text
neptron-testcore 1
pixel_format rgb565
geometry 256 224 1333
max_size 320 240
timing 60099 48000
save_ram 8192

at 120 geometry 320 224 1333      # width change under the same maximum
at 300 av_info 320 240 1333 640 480 50000 48000
at 301 sram_write 0 42
at 600 shutdown
```

A board drawn on its side, as FinalBurn Neo sends DoDonPachi: the upright picture is 240x320 with an aspect of 3:4, the frames are 320x240, and the core asks for a turn of 90 degrees at load and declares its options there:

```text
neptron-testcore 1
geometry 320 240 750
options load
rotation 1

at 60 rotation 3                  # a turn in a frame: 270 degrees
```

## GL core

With `hw_render`, `retro_load_game` calls `SET_HW_RENDER` after the rotation, with the type, the version and the flags of the line, and with its own `context_reset` and `context_destroy`. When the frontend refuses, or leaves `get_current_framebuffer` or `get_proc_address` null, the core logs `the frontend refused the hardware context ...` at error level and returns false.

`context_reset` looks up the eight functions of the card with `get_proc_address` (`GL_FUNCTIONS`: `glBindFramebuffer`, `glViewport`, `glEnable`, `glDisable`, `glScissor`, `glClearColor`, `glClear`, `glGetError`) and logs an error for each one the frontend does not have. `context_destroy` drops them. These functions exist in every context type, need no shader, and show shape and direction.

Each frame draws the card into the framebuffer that `get_current_framebuffer` names, then sends `RETRO_HW_FRAME_BUFFER_VALID` with the frame size. The card is the `shape` card without its circle, drawn with scissored `glClear` calls only (`gl_card`): a white border, a blue top-left corner, a green staircase from the top-left to the bottom-right corner, and a yellow arrow of stacked rectangles that points to the top, on the upright picture after the turn of the `rotation` line. With `bottom_left` the core draws line 0 of the frame at GL row `height - 1`; without it at GL row 0. `gl_card_pixel(size, rotation, x, y)` gives the colour of each pixel of the frame, line 0 at the top, so a test checks the picture whatever the origin. The draw ends with the scissor test off, and a `glGetError` that is not `GL_NO_ERROR` gives a log line at warn level. A `dupe` sends `NULL` when the frontend allows it; the frame buffer in memory is not used.

## Controllers

With `controllers`, `retro_load_game` calls `SET_CONTROLLER_INFO` for ports 0 to 3 (`CONTROLLER_PORTS`), each with two types (`CONTROLLER_TYPES`): `Test pad` (`RETRO_DEVICE_JOYPAD`) and `Test DualShock` (`TEST_DUALSHOCK`, 261: `RETRO_DEVICE_SUBCLASS(RETRO_DEVICE_ANALOG, 0)`). `retro_set_controller_port_device` keeps the device of each port. Each frame the core reads port 0 through `RETRO_DEVICE_ANALOG`: the travel of L2 and R2 (`RETRO_DEVICE_INDEX_ANALOG_BUTTON`) and the left stick. When the device or a value differs from the last frame, it logs one line at info level (`InputReport`): `input device 261 l2 9000 r2 0 lx 0 ly -20000`. The first frame always logs. A test reads the line from the log of the frame. The frames do not change.

## Core options

The core declares two options with `SET_VARIABLES` in `retro_set_environment`. With `options load` it declares them again in `retro_load_game`, with a third one:

| Key | Declaration | Declared in |
| --- | --- | --- |
| `neptron_testcore_mode` | `Test mode; alpha\|beta\|gamma` | `retro_set_environment`, and `retro_load_game` with `options load` |
| `neptron_testcore_level` | `Test level; 1\|2\|3` | `retro_set_environment`, and `retro_load_game` with `options load` |
| `neptron_testcore_dip` | `Test DIP; off\|on` | `retro_load_game` with `options load` only |
| `neptron_testcore_scale` | `Test internal resolution; 1\|2\|3\|4` | `retro_load_game` with `hw_render` only, with the three others |

A script with `hw_render` declares all four options in `retro_load_game` and reads `neptron_testcore_scale` there, as a GL core with an upscale option does. Its value `k` (1 when unset or not listed) makes every size of the script `k` times larger: the base and maximum sizes, and the sizes of the `geometry`, `av_info` and `size` events (`Script::scaled`). The core then reports those sizes and draws the card at them.

A `get_variable` event writes one byte of save RAM: 0 when the frontend returns false or no value, the position of the value in the list plus 1 (1 to 3), or 255 for a value that the list does not have. A test reads the byte through `retro_get_memory_data`.

## Frames

Each pixel is a fixed function of the frame number, the joypad buttons of port 0 that the core read for that frame, and the pixel position: `pixel(format, frame, buttons, x, y)`. The core writes it in native byte order, as a `u32` for `xrgb8888` and a `u16` for the 16-bit formats. Only the colour bits of the format are set.

The frame hash is FNV-1a 64 over the visible bytes: `width` pixels of each row, rows `pitch` bytes apart. `expected_hash(size, format, frame, buttons)` gives the hash of the frame that the core sends. A test that injects a button state can check that the core read it, because the hash changes with each button.

## Audio

The stereo sample with index `n` (from 0 at load or reset) is `[n as i16, -(n as i16)]`, with wrapping. After `k` video frames at a constant timing, the core has sent `k * sample_rate_hz * 1000 / fps_mhz` stereo frames, rounded down (`frames_after`). Each frame sends the difference, so the count never drifts. An `av_info` event starts the count again from that frame, at the new rate.

## The core

The crate builds as a dynamic library (`cdylib`: `libneptron_testcore.so` on Linux, `libneptron_testcore.dylib` on macOS) that exports all 25 libretro entry points, and as a Rust library that exports the script parser and the frame and audio generators for tests.

| Call | What the core does |
| --- | --- |
| `retro_set_environment` | Calls `SET_SUPPORT_NO_GAME` (true), `GET_LOG_INTERFACE` and `SET_VARIABLES` |
| `retro_load_game` | Reads the script, calls `SET_PIXEL_FORMAT` (not for `0rgb1555`) and `GET_CAN_DUPE`, then with `options load` `SET_VARIABLES` and `GET_VARIABLE` for each option, then with `rotation` `SET_ROTATION`, then logs the `load_error` text and acts on `load`. The content is not used: `game` may be null. Returns false and logs the reason on a script error or a refused pixel format, and returns false for `load refuse` |
| `retro_get_system_av_info` | The geometry and timing in force |
| `retro_run` | Calls `input_poll`, reads the 16 joypad buttons of port 0, makes the environment calls of the frame's events, sends the frame (or `NULL` for `dupe`), then the audio |
| `retro_reset` | Starts the script again at frame 0 and keeps the save RAM. If the geometry or timing changed since load, the next frame calls `SET_SYSTEM_AV_INFO` with the load values |
| `retro_get_memory_data`, `retro_get_memory_size` | The save RAM for `RETRO_MEMORY_SAVE_RAM`, zeros at load |
| `retro_serialize_size` | 0: no save states |

The frame buffer has the largest maximum size of the script, and the pitch is its full row, so the pitch is larger than the width in most frames. `dupe` sends the previous frame again when the frontend does not allow duplicate frames. The core allocates no frame or audio buffer after load. A frame with a `log` or `message` action copies its text, so the calls into the frontend take no lock.

Global state: libretro has no instance handle, so the state is one static behind a mutex. The frontend calls the core from one thread, as libretro.h says. The core holds no lock while it calls into the frontend, so a callback can call back into the core. A call from a second thread while the lock is taken does nothing. One process holds one test core.

Panics: no panic crosses the C boundary. Each entry point runs in `catch_unwind`. After a panic the core does nothing for the rest of the process, and each call returns its default value.

## Tests

`cargo xtask test -p neptron-testcore`.

- Unit tests of the parser, the generators, the GL card, the core model and the FFI helpers.
- The GL core runs end to end in `crates/neptron-libretro/tests/test_core.rs`, with the reference core GL of `neptron-testkit`.
- `tests/load.rs` opens the built library with `libloading` (a dev-dependency), checks that all 25 entry points are exported, and runs scripts through the raw API with frontend callbacks: frame hashes, the order of the environment calls, audio, save RAM, reset, the load failures, and the `load refuse` and `load shutdown` lines. The test plays the frontend, so it uses `unsafe` to call the core. Each test needs its own process, which `cargo nextest` gives.

## Discs

With `discs`, `retro_load_game` gives `SET_DISK_CONTROL_EXT_INTERFACE` with the seven plain callbacks; the three extended ones are null. The core holds `<count>` discs, disc 0 in the drive and the tray closed. It reads no disc. Each change logs one line at info level, which a test reads in the core log:

| Call | What the core does | Log line |
| --- | --- | --- |
| `set_eject_state` | Opens or closes the tray | `disc tray open`, `disc tray closed` |
| `set_image_index` | With the tray open and an index up to the count (the count is "no disc"): puts the disc in the drive. Else returns false | `disc <index> in the drive` |
| `add_image_index` | Adds an empty disc, up to 64 | none |
| `replace_image_index` | With an index below the count: takes the disc. It does not read the path | `disc <index> replaced` |

When the frontend refuses the interface, the core logs `the frontend refused the disc control interface` at warn level and loads anyway.
