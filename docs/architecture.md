# Architecture

How the parts of NEPTRON fit together, and the rules between them. The detail is in the README of each crate and in `docs/spec/`; the flows in `docs/flows/` show the parts at work.

## The processes

- **BusyBox init** runs the start scripts, then starts the launcher and starts it again when it ends.
- **`neptron-launch`**, the launcher, holds the DRM descriptor of every display card and starts the frontend. It starts the frontend again after a crash, with a growing wait. It sets no mode (`apps/neptron-launch/README.md`, ADR 0028).
- **`neptron`**, the frontend, is one process: it hosts the libretro core, owns the display, plays the sound, reads the input and draws the menu. It shows the menus or runs one game. The start and the end of a game end the process, and the launcher starts the next one at once. So each game gets a clean address space, because some cores do not unload cleanly.
- **`neptronctl`** is a client of the control socket of the frontend. Its video self-test opens the DRM device itself and runs only when the frontend is stopped.

There is no X11, no Wayland, no systemd, no udev daemon, no PulseAudio and no PipeWire.

The frontend talks to the kernel in three ways: DRM/KMS for the picture, used directly; ALSA for the sound, through SDL3; evdev for the input, through SDL3 for gamepads and directly for keyboards.

## The video path

1. The core says what it draws: size, rate, interlace, rotation. NEPTRON also looks at the real size of each frame, because many cores change it with no word.
2. The policy (`neptron-modeline`) makes a list of candidates for the monitor profile, the settings and the GPU. Switchres calculates the modelines.
3. The validator (`neptron-safety`) accepts or refuses each one. It shares no code with Switchres, so it is a second opinion.
4. The engine (`neptron-video`), named ODREN (Open Dynamic Resolution Engine), commits the first good candidate through the `Display` trait and reads the mode back.
5. The rate that the display really reached drives the frame pacing and the sound.

The aims behind it:

- **One line of the game is one scanline of the tube** when the monitor allows it. The width is less strict, because a tube has no horizontal pixel grid. That is why a mode can be many times wider than the game.
- **The display is the master clock.** The core runs one frame for each page flip, or one for two flips at a doubled refresh. The sound is resampled to the real rate.
- **A mode change changes only timings.** The buffers are made once, at the largest size, and each mode shows a part of them.
- **A preview is the truth.** The menu shows a mode from the same policy function that the engine uses.

Flows 04 and 05 give the rules, and `docs/spec/video-policy-cases.md`, `docs/spec/kms.md` and `docs/spec/pacing-audio.md` hold the detail.

## The repository

| Folder | Contents |
| --- | --- |
| `crates/` | The libraries |
| `apps/` | The binaries |
| `tools/kms-spike` | A hardware test tool that stands alone |
| `data/` | Monitor presets, systems, cores, the GPU table, console timings, the gamepad database, the skin |
| `os/` | The Buildroot tree of the images |
| `vendor/` | Switchres |
| `tests/` | Test ROMs and core traces |
| `xtask/` | Every build, check and test command |

### The crates

| Crate | Job |
| --- | --- |
| `neptron-types` | Shared plain data, no I/O |
| `neptron-backend` | The traits for display, sound, input, clock and the context of a GPU core |
| `neptron-safety` | The validator and the hard rails |
| `neptron-switchres-sys` | The C++ build of Switchres and its raw calls |
| `neptron-modeline` | The safe Switchres wrapper, the monitor presets, the policy |
| `neptron-video` | The ODREN engine and the display guard |
| `neptron-kms` | The display on DRM/KMS |
| `neptron-window` | The display in a desktop window, for development |
| `neptron-gfx` | The CPU reference renderer and the OpenGL ES renderer |
| `neptron-shader` | Reserved, no code |
| `neptron-libretro-sys` | Raw bindings of `libretro.h` |
| `neptron-libretro` | The core host |
| `neptron-testcore` | A core that follows a script, for tests. Never in an image |
| `neptron-audio` | The sound output, the resampler, the rate control |
| `neptron-input` | Gamepads, keyboards, the mapping |
| `neptron-settings` | The settings schema, the levels, the files |
| `neptron-library` | The scan of the ROMs, the index, the data of cores and systems |
| `neptron-ui` | The menu, sealed |
| `neptron-session` | The life of one game |
| `neptron-platform` | Detection of the GPU, the board and the monitor |
| `neptron-ipc` | The control protocol |
| `neptron-testkit` | The fakes and the screen simulator |
| `neptron` (app) | The frontend: only wiring |
| `neptron-launch` (app) | The launcher |
| `neptronctl` (app) | The client of the control protocol, the video self-test |
| `neptron-update` (app) | Reserved, no code |

## Dependency rules

`cargo xtask rules` checks these rules, and `xtask/src/rules.rs` is the truth. A change to one is a stop point (rule 9) and needs an ADR.

| Rule | Reason |
| --- | --- |
| `neptron-types` depends on no NEPTRON crate | It is the bottom of the graph |
| `neptron-safety` depends on `neptron-types` only | The validator stays small, and it builds and tests on any computer |
| `neptron-modeline` depends on `neptron-types` and `neptron-switchres-sys` only, and nothing else uses `neptron-switchres-sys` | The solver is pure, and the C++ code has one safe wrapper |
| `neptron-video` is the only library that uses `neptron-modeline`, and it never uses `neptron-kms` | One crate joins solver, validator and display, through the `Display` trait |
| `neptron-ui` depends on no NEPTRON crate; only the app and `xtask` use it | The menu changes most. It can change with no effect on another crate, and no other crate can break a screen |
| `neptron-libretro-sys` and `neptron-switchres-sys` depend on no NEPTRON crate | Raw bindings only, and the C++ build of Switchres |
| `kms-spike` depends on `drm`, `neptron-types` and `neptron-safety` only | The tool stays apart from the product |
| No async runtime outside `xtask` | One frame loop on the main thread, and a few threads with bounded channels |
| The default build has no hardware feature and no hardware crate | Every test up to tier 2 runs on a laptop with no display |
| `unsafe` only in the crates of the allow-list | `CLAUDE.md`, "Unsafe", names them |
| Each crate has a `README.md` | It says what the crate must never depend on, also where no check exists |

The hardware features are off by default. `xtask/README.md`, "Rule checker", lists them for each crate.

## The contracts

A contract is a type or a trait that more than one crate uses. The code is the only full text. A change needs an ADR (rules 4 and 18).

| Contract | Where | Decisions |
| --- | --- | --- |
| Modes, monitor profiles, GPU limits, sources, events | `crates/neptron-types` | ADR 0001, 0003, 0009, 0010, 0012, 0024, 0035 |
| `ValidatedMode`, `validate`, `Rejection` | `crates/neptron-safety` | ADR 0001, 0030, 0035 |
| `Display`, `AudioSink`, `InputSource`, `Clock`, `CoreRender` | `crates/neptron-backend` | ADR 0007, 0011, 0022, 0026, 0034, 0038 |
| The scene: what a renderer draws | `crates/neptron-types/src/scene.rs` | ADR 0005, 0006, 0015, 0020 to 0023 |
| The menu: snapshot in; picture, intents and widget tree out | `crates/neptron-ui` | ADR 0021, 0029 |
| The control protocol | `crates/neptron-ipc` | ADR 0036 |
| The settings keys and files | `crates/neptron-settings` | ADR 0011, 0025 |
| The launcher and the frontend: exit codes, environment | `apps/neptron-launch` | ADR 0028, 0032 |

Frequencies are integers in millihertz, and times are integers in nanoseconds.

## The menu is a sealed box

- The app gives the UI a snapshot and the user's actions. The UI gives back its picture, a list of intents and the widget tree. It never acts: it loads no core, writes no setting and touches no display.
- The picture is a short list of draw commands (`UiScene`), drawn into a small canvas (320x240, or 240x320 on a turned screen). The renderer puts the canvas over the game.
- Two renderers draw the scene of the display (`Scene` in `neptron-types`). The CPU renderer defines the right pixels, and the OpenGL ES renderer must match it.
- Screens come from a few templates. A skin changes colours, fonts and images, not behaviour, and holds no script.
- Everything works with a D-pad and two buttons. Text stays inside the safe area of a tube. Opening the quick menu never changes the mode.
- A list never waits for the disk.

`crates/neptron-ui/README.md`, `docs/spec/ui-layout.md` and `docs/spec/ui-navigation.md` hold the rules.

## Settings

- Each setting is one entry of a typed schema: key, kind, choices, levels. A setting with no row in the menu fails the crawler, so every setting is reachable.
- The order is game, system, global, default. A file holds only what the user changed, so a removed key gives the inherited value back.
- The files are plain TOML. NEPTRON keeps comments, order and unknown keys, and reads a file again before it writes, so a hand edit stays.
- A bad key is ignored alone and never stops the boot. A display value still goes through the guard and the validator, whoever wrote it.
- `neptron.toml` on the boot partition is an inbox: NEPTRON copies its values into the global file when it changed. The one exception is `[video]`, which stays in that file and is read at every start (ADR 0032).
- The network share holds no settings and no secret: it serves the share partition only.

`crates/neptron-settings/README.md` and flow 08 hold the detail.

## Build profiles

| Profile | Settings | Why |
| --- | --- | --- |
| `dev`, also the tests | `opt-level = 0`, line tables, incremental. Seven packages with hot loops have `opt-level = 1` (the list is in the root `Cargo.toml`) | Compile time comes first. The seven took most of the test time at level 0 |
| `release` | `opt-level = 3`, fat LTO, one codegen unit, `panic = "abort"`, no symbols | Speed on the machine. An abort is also the safe end at the C border of a core |
| `profiling` | `release` with debug information | Measurements |

- Generated code is committed: `cargo xtask bindgen` makes the libretro bindings, so no build needs libclang.
- No linker is set: the default of each host is fast.
- A new dependency gives the reason for its compile time in its commit.

## Technology choices

NEPTRON writes what makes it NEPTRON: the display layer, the core host, the policy, the validator and the menu. It takes a proven library for the rest.

| Part | Choice | Not taken, and why |
| --- | --- | --- |
| Base OS | Buildroot, pinned to one stable release. The LTS 2025.02 has no SDL3, and its Rust is too old | Yocto (heavier), Debian (large, slow to start) |
| Display | DRM/KMS atomic calls through `drm` and `drm-ffi`, buffers through `gbm-sys` | SDL3 for video (hides the mode change), X11, Wayland |
| Rendering | OpenGL ES 2 on EGL (`glow`, `khronos-egl`) and Mesa | `wgpu` (heavier; look again with Vulkan cores) |
| Cores | In the process, through `libloading` | RetroArch as a second process (two menus, no control of the mode change) |
| Modelines | Switchres, linked as a library | A port to Rust, which would have to earn the trust of real monitors again |
| Sound | SDL3, `rubato`, our own rate control | Our own ALSA code |
| Input | SDL3 with the community gamepad database (ADR 0017); `evdev` for keyboards, because SDL3 reads them only through its own video driver | Our own gamepad layer |
| Menu | Our own code | Slint, egui, iced (made for desktops with many pixels) |
| Data | TOML with `serde`, one binary cache for the library | SQLite (more than needed) |
| Init | BusyBox init | Our own PID 1, systemd |
| Network share | `ksmbd` in the kernel (`docs/spec/network-share.md`) | Samba (larger) |
