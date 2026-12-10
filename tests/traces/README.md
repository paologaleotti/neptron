# Core traces

Each `.trace` file is the golden trace of one case of the tier T4 check, `cargo xtask core-trace`. A case is one core, one ROM from `tests/roms` (a 240p Test Suite build or a free arcade set) or a test program that `xtask` writes, and one input script. The case table is `CASES` in `xtask/src/os/trace.rs`. A case has one trace for every architecture, `<case>.trace`, except a case with `per_arch` (see "Architectures"), which has `<case>.<arch>.trace` for each guest architecture. The program that prints the trace is `crates/neptron-libretro/examples/core_trace.rs`.

A trace is a golden (run rule 11). `cargo xtask core-trace --bless` writes new traces. Read every changed line before you commit them, and look at the frames with `--dump`.

## Cases

| Case | Core | ROM | Content |
| --- | --- | --- | --- |
| `fceumm` | FCEUmm | `nes/240pee.nes` | the plain file |
| `fceumm-zip` | FCEUmm | `nes/240pee.nes` | a zip file with one stored entry |
| `snes9x` | Snes9x | `snes/240pSuite.sfc` | the plain file |
| `snes9x-zip` | Snes9x | `snes/240pSuite.sfc` | a zip file |
| `genesis_plus_gx` | Genesis Plus GX | `megadrive/240pSuite-1.32.bin` | the plain file |
| `genesis_plus_gx-zip` | Genesis Plus GX | `megadrive/240pSuite-1.32.bin` | a zip file |
| `fbneo` | FinalBurn Neo | `arcade/robby.zip` | the set, a zip file that the core opens |
| `pcsx_rearmed` | PCSX ReARMed | `psx/neptron-bars.exe` | the PS-EXE that `xtask/src/os/psx_exe.rs` writes |
| `beetle_psx_hw` | Beetle PSX HW | `psx/neptron-bars.exe` | the same program |

Each case runs 900 frames. The input script on port 0 leaves the start screen, goes through the menus to the audio sync test, and starts it. The frames from about 450 on show the test: a dot that falls, and a beep when it lands. A zip case runs the same script as its plain case. The check makes sure that its frame, audio, video, event and save RAM lines are equal to those of the plain case.

The `fbneo` case runs a free arcade set (`tests/roms/README.md`). Its script puts a coin in at frame 300 (Select) and presses Start at frame 360; the coin gives the only sound of the run. An arcade set is already a zip, so the case has no zip twin. FinalBurn Neo declares its options in `retro_load_game`, so its `option` lines follow the `load` logs; the DIP switches of the set are options too (`fbneo-dipswitch-robby-...`).

## The PlayStation cases

No disc image with a clear free licence is known that the check can fetch, and a BIOS file is never used. So `xtask` writes a PS-EXE (`xtask/src/os/psx_exe.rs`): it sets a 320x240 NTSC display, draws four colour bars with the fill command of the GPU, and loops. A test pins the SHA-256 of its bytes, so a change of the program goes with new traces. The cases press no button.

With no BIOS file each core uses its own fall-back:

- PCSX ReARMed runs the program with its HLE BIOS. The trace shows one frame of 320x240 with the four bars, then duplicates.
- Beetle PSX HW loads its OpenBIOS image. It starts a PS-EXE by a patch at an address of the Sony BIOS (`LoadEXE` in `libretro.c`), which OpenBIOS does not run, so the program never starts: the trace shows the boot animation of OpenBIOS (a turning cube, 640x472, interlaced at 59.940 Hz). The trace still covers the start of the core, its options, the AV info, its software renderer and the save RAM. The trace host offers no GL context, so the core logs that the GLES 3 context was refused and falls back to software.

The traces run the defaults of each core, not the values of `data/cores`; the data test checks that every key and value of the core files is in the `option` lines. The product never starts a PlayStation game with no BIOS (OP-119). Two runs gave the same traces.

## The Flycast case

The `flycast` case is step A of the Dreamcast trace (`docs/spec/dreamcast.md`, section 9): the trace host offers no GL context. Flycast reads only the extension of the content, then asks for a GLES 2 context with depth, stencil and the bottom-left origin, and refuses the load when the host refuses the context. So the content is a stub that `xtask` writes (`dreamcast/neptron-stub.elf`, an ELF magic and no program), and the trace ends with the refusal, `load error` and `exit 1`: it has no frames, no AV info and no save state run. It covers the load of the library, the system info, every option that the core declares, and the context request, which the refusal line names.

The `flycast-gl` case is step B, with GL. The program is `core_trace_gl`, an example of `apps/neptron` that hosts the core as the session does: the offer of the display before the load, the context on `KmsDisplay` (software GL of Mesa on the `vkms` device of the guest), and each core call inside it. It runs 240 frames with the options of `data/cores/flycast.toml`, as the session holds them, and one more: `reicast_threaded_rendering = disabled` (`NO_EMULATOR_THREAD` in `xtask/src/os/trace.rs`, which the case holds in `Case::held`; `flycast-gl-2x` holds it too). With the default `enabled`, Flycast runs the emulator on a thread of its own from `retro_load_game` on, and `retro_run` takes the sound that the thread wrote up to then. The sound of each frame then depends on the speed of the guest and of its GL driver: the first 30 frames held 23868 stereo frames on aarch64 and 22659 on an x86\_64 guest with KVM. With `disabled`, `retro_run` runs the emulator to the next frame, and the run is the same at every speed. The product keeps the core default; no trace case covers the emulator thread (see T144 in "Findings for later work"). With the emulator on the frame thread, every call of the core comes on the frame thread: the `[REIOS]` boot lines at frame 0 and the `av_info` events of the timing changes (59.827 Hz at frame 18, then 29.970 Hz and 59.945 Hz at frame 36). The calls `0x800002` and `0x800004` (`SET_SAVE_STATE_IN_BACKGROUND` and `POLL_TYPE_OVERRIDE` of RetroArch) are not in the trace: Flycast makes them only for the emulator thread. The content is an SH4 ELF that `xtask` writes (`xtask/src/os/dc_elf.rs`): the core boots it with its own BIOS. The program sets a 640x480 interlaced frame buffer, fills it with blue, and changes to the 263-line progressive timing and back, so the trace shows a 640x240 window. The trace has the same lines as the others, with these changes:

- `offer <api>...`, the GL APIs that the display offers (`gles`, `gl_core`, `gl_compatibility`, or `none`), `hw_request` and `options held=<n>` after the load, and the `controller` and `port_devices` lines of `SET_CONTROLLER_INFO`.
- `picture <frame> <w>x<h> <fnv>` in place of `hash`: the GPU picture is read back only at a hash point, so the hash is that of the one frame, as XRGB8888.
- `gl_errors`, `state_size`, and a `file` line for each file and each folder of the content folder, of the system folder and of the save folder after the unload, with `kept`, `new`, `changed` or `removed`. The name of a folder ends with `/`, and its line has `bytes=0`.
- `folder content unchanged=<bool>` and `folder bios unchanged=<bool>`. The run fails when an entry of the content folder changes or goes, or a new file or folder appears there, or when a file of the system folder that was there before (`dc/dc_boot.bin`, an invented stand-in of the BIOS) changes or goes.
- `host timing ...`: the wall time of the frames. The comparison skips every line that starts with `host `.

### The facts of the GL driver

The GL driver of the guest is not part of NEPTRON or of the core, and it differs between the guests: Mesa gives `softpipe` (GLES 3.1, GL 3.3) on aarch64 and `llvmpipe` (GLES 3.2, GL 4.6) on x86\_64. One rule keeps these facts out of the comparison: the trace program writes each fact of the GL driver as a `host ` line, and the comparison skips every `host ` line. These are the facts:

- `host offer ContextOffer { ... }`: the versions of the offer. The `offer` line before it keeps the APIs, which NEPTRON decides.
- `host log context_reset ...`: a log record of the core at level `Info` or `Debug` in `context_reset` that names only facts of the driver (`GL_DRIVER_MARKS` in `crates/neptron-libretro/src/trace.rs`): the vendor, renderer and version names (the renderer name of `llvmpipe` holds the vector width of the CPU), and that the renderer does not support per-pixel alpha sorting (`check_per_pixel_opt` in `shell/libretro/libretro.cpp`). That capability only removes the value `per-pixel (accurate)` from the option `reicast_alpha_sorting`, whose value stays the default `per-triangle (normal)` on both drivers, so the run is the same.
- The GL version of the context (`GL_VERSION_MARKS`): the record gives a compared `log` line cut after the major version (`OpenGL ES version 3`), so the kind of the context that the core got stays checked, and the whole record as a `host log` line with the minor version.

Every other line is compared: the `glBlitFramebuffer` test, every `Warn` or `Error` record, and every record of the host. A fault of the context fails the check.

## The cases at an internal resolution

`cargo xtask core-trace --scale` also runs the cases at an internal resolution (`docs/spec/internal-resolution.md`). `flycast-gl-2x` has a trace for each architecture, as `flycast-gl` (see "Architectures"). The three Beetle cases have one trace, from aarch64. They are not in the plain run: the GL driver of the x86\_64 guest (llvmpipe) is not the one of the aarch64 guest (softpipe), so the two `[gl_caps]` log lines of the renderer and every picture hash of Beetle differ between the architectures, and the three Beetle cases take about seven minutes of software GL. On x86\_64 the scale proof of each case holds, but the comparison of the Beetle cases with their committed traces fails. An x86\_64 run with `GALLIUM_DRIVER=softpipe` gave the aarch64 trace of `beetle_psx_hw-gl` in every compared line, so the GL driver is the only cause. The cases:

| Case | Core | Option | Case at native | Proof |
| --- | --- | --- | --- | --- |
| `beetle_psx_hw-gl` | Beetle PSX HW with GL | none | (it is the case at native) | |
| `beetle_psx_hw-gl-2x` | Beetle PSX HW with GL | `beetle_psx_hw_internal_resolution=2x`, after the options of the core file | `beetle_psx_hw-gl` | frames |
| `beetle_psx_hw-gl-live` | Beetle PSX HW with GL | the same value, sent to the core before frame 120 (`--set-at`), as a live change of the Game options page | `beetle_psx_hw-gl` | frames, announce |
| `flycast-gl-2x` | Flycast with GL | `reicast_internal_resolution=1280x960`, after the options of the core file | `flycast-gl` | AV maximum |

Each case runs with GL and holds the options of its core file, as the product runs it. Beetle needs GL for this: its core file sets the renderer `hardware_gl`, and with no GL context the core falls back to software with the scale of the renderer choice at the load, which is native. The option and its value come from the `[internal_resolution]` table of the core file; a test holds that they agree. The check compares each case with its case at native, which must run in the same run (else the case fails).

- Proof "frames": the last `video` line of each has the same kind, and the size at 2x is twice the size at native. For a case at 2x from the open, it also starts at the same frame.
- Proof "announce": the live case writes a `set <frame> <key>=<value>` line, and it fails without an `event` line with `geometry` or `av_info` at that frame or later.
- Proof "AV maximum": the maximum size of the `av` line is twice the one at native. Flycast draws at its internal resolution only a 3D frame of the PowerVR. The test program writes the frame buffer directly, and Flycast shows such a frame at the size of the frame buffer registers at every scale. For the same reason Flycast has no live case: it announces a new size only at a 3D frame.

A case at 2x has no save state run, because the scale does not change the rule after a load. With `--scale` the guest deadline is 1500 s in place of 600 s.

## The SNES and Mega Drive ROMs

The SNES and Mega Drive ROMs are not in the repository (`tests/roms/README.md` says why and where to put them). Their traces are: a trace holds hashes and text, not the art of the ROM.

## Lines

The program writes the lines in this order. Text from the core or the host is escaped, so a record is always one line.

| Line | Meaning |
| --- | --- |
| `format 2` | The version of the trace text (`TRACE_FORMAT`) |
| `arch <arch>` | The guest architecture of the run. The comparison skips this line, because the traces must be equal on every architecture |
| `core`, `content` | The file names of the core library and of the content |
| `run frames=<n> hash_every=<n>` | The frame count, and the interval of the hashes |
| `press <frame> <buttons> frames=<n>` | The input script: buttons held from a frame, for a number of frames |
| `system ...` | `retro_get_system_info`: name, version, `need_fullpath`, `block_extract` |
| `extensions` | The extensions that the core declares |
| `log open|load|<frame> <level> <source> <text>` | A log record of the core (`Core`) or of the host (`Host`), in `Host::open`, in `load_game` or in a frame. The host writes one record for each environment call that it does not know (`unknown environment call 0x...`, level `Warn`) or refuses (level `Info`), once per call number. `cargo xtask core-trace` replaces a memory address in the text (`0x` and 9 or more hex digits) with `0x<address>`, because address space layout randomisation changes it in every run. A CRC-32 or a call number has at most 8 digits and stays |
| `option <key> = "<value>" [<values>] <description>` | A core option that the core declared, with its current value (the default) |
| `av ...` | The geometry and timing that `load_game` returned: base and maximum size, aspect in thousandths, frame rate and sample rate in millihertz |
| `pixel_format` | The pixel format after the load |
| `options_after_load count=<n>` | The number of options after the load |
| `event <frame> ...` | An event of the host: geometry, AV info, pixel format, message, shutdown, refusal |
| `dropped <frame> ...` | Audio frames, events or log records that did not fit the buffers of the host |
| `hash <frame> <w>x<h> <format> <fnv>` | The frames since the last hash: FNV-1a, 64 bits, over the frame hash of each frame in turn (a frame with no picture adds 0). The frame hash is FNV-1a of the visible bytes, row by row, as the host gives them. Size and format are those of the last frame. A fault in any frame of the window changes the line |
| `audio <first>-<last> stereo_frames=<n> nonzero_samples=<n> <fnv>` | The audio of the frames since the last hash: the count of stereo frames, the count of samples that are not 0, and FNV-1a of the samples as little-endian `i16` |
| `video <first>-<last> <kind>` | A run of frames with the same video result: `frame <w>x<h>`, `duplicate`, `missing` or `rejected <fault>` |
| `save_ram size=<n> <fnv>` | The save RAM after the last frame. With a size above 0, more lines follow: the round trip through a save file, and a pattern loaded and read back |
| `end` | The host was dropped: `retro_unload_game` and `retro_deinit` ran |
| `exit <code>` | The exit code of the program, from the guest script |

## Environment call numbers

The host logs the number of each call that it does not serve. These are the numbers in the traces, with their names from `libretro.h`. `0x10000` is `RETRO_ENVIRONMENT_EXPERIMENTAL`.

| Number | Name |
| --- | --- |
| `0x8` | `SET_PERFORMANCE_LEVEL` |
| `0xd` | `SET_DISK_CONTROL_INTERFACE` |
| `0x17` | `GET_RUMBLE_INTERFACE` |
| `0x22` | `SET_SUBSYSTEM_INFO` |
| `0x2c` | `SET_SERIALIZATION_QUIRKS` |
| `0x37` | `SET_CORE_OPTIONS_DISPLAY` (refused: only version 0 of the options API) |
| `0x3b` | `GET_MESSAGE_INTERFACE_VERSION` |
| `0x3e` | `SET_AUDIO_BUFFER_STATUS_CALLBACK` |
| `0x3f` | `SET_MINIMUM_AUDIO_LATENCY` |
| `0x45` | `SET_CORE_OPTIONS_UPDATE_DISPLAY_CALLBACK` (refused) |
| `0x46` | `SET_VARIABLE` |
| `0x57` | `SET_SERIALIZATION_QUIRKS_2` (the vendored `libretro.h`; FinalBurn Neo's own copy names 87 `SET_SERIALIZATION_QUIRKS`) |
| `0x10024` | `SET_MEMORY_MAPS` (refused) |
| `0x10028` | `GET_CURRENT_SOFTWARE_FRAMEBUFFER` |
| `0x1002a` | `SET_SUPPORT_ACHIEVEMENTS` |
| `0x1002d` | `GET_VFS_INTERFACE` |
| `0x1002e` | `GET_LED_INTERFACE` |
| `0x10048` | `GET_SAVESTATE_CONTEXT` |
| `0x10051` | `GET_TARGET_SAMPLE_RATE` |

## Findings for later work

- Beetle PSX HW at the pinned commit declares `msaa`, `super_sampling`, `adaptive_smoothing`, `mdec_yuv` and the texture dump and replacement options only in a build with Vulkan; the GLES 3 build of the images has none of them.
- PCSX ReARMed reports 60.000 Hz with its default `pcsx_rearmed_fractional_framerate = auto` for this program; the core file sets `enabled` for the true rate.

- Genesis Plus GX reports 256x192 at load and sends 4 frames at 256x192. At frame 4 it calls `SET_GEOMETRY` with 320x224. The first mode of a Mega Drive game must not come from the AV info of the load alone.
- Genesis Plus GX calls `SET_SERIALIZATION_QUIRKS` in `retro_init`, which the host does not serve. At the pinned commit it sets `PLATFORM_DEPENDENT` only: a state cannot be loaded on another architecture. When save states come, the host must serve this call and honour each quirk: `MUST_INITIALIZE` (`retro_serialize_size`, `retro_serialize` and `retro_unserialize` fail until the core has run for a time), `CORE_VARIABLE_SIZE` (the state size can change during a session: ask for it before each save), and `PLATFORM_DEPENDENT` (keep the architecture with the state).
- Snes9x writes `Map_LoROMMap` to standard output, past the log interface.
- FinalBurn Neo seeds its random number source (`BurnRandom` in `src/burn/burn.cpp`) with the time of day at each load, unless it records or plays back its own input. A game whose driver uses it gives other frames in each run. A replay of recorded input (`neptron-testkit`) of such a game is therefore not exact. The `fbneo` case uses a driver with no random source.
- FinalBurn Neo declares its options in `retro_load_game`, and the list depends on the game. For `robby` it does not declare `fbneo-diagnostic-input`.
- T144. Flycast with its default `reicast_threaded_rendering = enabled` calls `SET_SYSTEM_AV_INFO` (`retro_refresh_av_info`, at each change of the video timing) and writes log records on its emulator thread. The host takes these calls: the callback copies them into bounded queues, and the frame thread drains the queues before and after `retro_run` (`docs/spec/core-threads.md`). So the session gets the new frame rate. No trace case runs with the emulator thread, and the fake-core tests of `neptron-libretro` cover the calls of a core thread. A run of `flycast-gl` with the option enabled is not the same at every speed. Three aarch64 runs gave the same trace, with the `av_info` events at frames 16 and 34. One x86\_64 run (software emulation) differed in the frame of every event (`av_info` at 17 and 37, `geometry` at 1, 19 and 38 in place of 0, 18 and 36), in the `video` lines (a duplicate frame at 0 and at 37), and in the sound count of six windows. The `log` lines, the order and the values of the `av_info` events and the `picture` lines were equal. A case with the emulator thread can therefore compare only such lines, as a proof of properties (P3 of `docs/spec/core-threads.md`). That needs a run on each architecture more than once, CI included, before it holds.
- FinalBurn Neo has no save RAM (`save_ram size=0`). It writes NVRAM files itself, to its save folder.

## Architectures

The traces were recorded on aarch64 (QEMU `virt` with the hypervisor of an Apple Silicon Mac). The comparison skips the `arch` line, so an x86\_64 run of a shared case must give the same frames and audio. The comparison also skips the text after `Core build time: ` in a log line: PCSX ReARMed logs the time of its build, which changes at each build of the core from the same source. The rest of that line is compared, and the committed trace keeps the time of the run that wrote it. The cores of the shared cases emulate their systems with integer code, the frames are copied byte for byte, and both targets are little-endian, so the hashes are equal. `cargo xtask core-trace --arch x86_64` with no `--bless`, on a guest with software emulation on an Apple Silicon Mac, passed every case of the x86\_64 image with these traces (the x86\_64 image has no PCSX ReARMed). CI runs the same command with KVM in the job `images / image x86_64`. If an x86\_64 run differs, find the cause (for example floating-point code in a core, built with fused multiply-add on aarch64) before you change a trace.

There is no tolerance in the comparison. A case whose core runs the guest CPU with a recompiler for the host architecture can be exact on each architecture but not equal between them. Such a case has `per_arch: true` in `CASES` or `SCALE_CASES` and stores one trace for each architecture, for example `flycast-gl.aarch64.trace` and `flycast-gl.x86_64.trace`. `--bless` writes only the file of the architecture of the run. A missing file fails the case and names the file and the command that records it. Every other case keeps the one shared file and the rule that it is equal on every architecture.

`flycast-gl` and `flycast-gl-2x` are such cases. Both run Flycast with no emulator thread (`NO_EMULATOR_THREAD`). Two runs on each architecture gave the same traces. The two files of each case differ only in these lines: `arch`, the `host` lines (the driver and the time; softpipe also logs that it has no per-pixel alpha sorting), and three `audio` lines, which differ in the count of stereo frames and so in the hash of the silent samples. The counts are the same in both cases:

| Window | aarch64 | x86\_64 |
| --- | --- | --- |
| `audio 0-29` | 22393 | 22395 |
| `audio 30-59` | 22359 | 22361 |
| `audio 150-179` | 22071 | 22070 |

The pictures, the events, the files and every other line are equal. A unit test of `xtask` reads both files of each such case and fails on any other differing line. In an `audio` line it allows only the count of stereo frames, by at most 2 (`ARCH_STEREO_FRAMES_DIFF_MAX`, the largest measured difference), and the hash to differ, and only in the windows of this table (`ARCH_AUDIO_WINDOWS`). So a later `--bless` on one architecture cannot change more.

The AICA of Flycast makes one sample every 4535 SH4 cycles (`AICA_TICK` in `core/hw/aica/aica.cpp`), so the count of stereo frames of an `audio` window shows the SH4 cycle where `retro_run` ends. The GL driver is not the cause: an x86\_64 run with `GALLIUM_DRIVER=softpipe` in the guest script (a local change for the test, not committed) logged the `softpipe` renderer and gave the x86\_64 trace of `flycast-gl` in every compared line, with the same three counts. What differs is code of the host architecture in the core. The likely part is the SH4 recompiler (`core/rec-x64`, `core/rec-ARM64`), which can end a frame at another emulated cycle. Flycast has no option for its interpreter, so this is not proved.

The x86\_64 trace was recorded on a guest with software emulation on an Apple Silicon Mac; CI runs the same case with KVM. If a CI run differs from the stored file, that is new evidence against the explanation above: find the cause, and do not record the CI trace with `--bless`.
