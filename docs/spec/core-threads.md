# Calls of a core from its own threads

Task T144 of release 0.2. A Dreamcast or Naomi game that changes its video timing keeps the right picture and speed. Flycast runs its emulator on a thread of its own by default, and calls the host from that thread. This spec says which calls of the host can come from a thread that is not the thread of `retro_run`, what the host does with each one, and what the player gets.

A fact marked UNVERIFIED was not checked against the Flycast source (it is not on the machine outside the build image) or against a trace. A fact marked LIKELY rests on a trace but not on the source.

## 1. Facts

### 1.1 The libretro contract

- The frontend calls every entry point of the core (`retro_run`, `retro_load_game`, `retro_serialize` and the others) from one thread. The host makes this a type rule: `Host` is `!Send` and `!Sync` (`docs/spec/libretro-host.md`, "Global state and the thread rule").
- `libretro.h` does not say on which thread a core calls the callbacks of the frontend. A core with threads of its own can call them from any thread, at any time, also while `retro_run` runs on the frame thread. The callbacks carry no user pointer.
- `get_current_framebuffer` and `get_proc_address` of `SET_HW_RENDER` are already safe on any thread: they read process globals (`docs/spec/libretro-host.md`, the hardware section).

### 1.2 What Flycast does

From two runs of the `flycast-gl` trace: the trace on `main` (`tests/traces/flycast-gl.trace`, with the core default) and the run with the option disabled on the branch `mvp/trace-gl-arch` (commit `c4503c0e`, not merged when this spec was written; its message and its `tests/traces/README.md` record the differences):

| Seen | Emulator thread on (core default) | Emulator thread off |
| --- | --- | --- |
| Calls `0x800002` and `0x800004` in the load | yes | no |
| `SET_GEOMETRY` at frames 0, 18 and 36 | yes | yes |
| `SET_SYSTEM_AV_INFO`: 59.827 Hz at frame 18, then 29.970 Hz and 59.945 Hz at frame 36 | not seen | yes |
| `[REIOS]` log lines of the boot | not seen | yes |
| Hardware frames and audio | yes, on the frame thread | yes |

- LIKELY: with the thread on, Flycast calls `SET_SYSTEM_AV_INFO` and its log function from the emulator thread. The host serves a callback only on its own thread, so both are lost. The other explanation, that Flycast makes no such call with the thread on, is UNVERIFIED either way; the trace case of section 6 settles it.
- LIKELY: `SET_GEOMETRY` comes from the frame thread in both modes, because the renderer runs in `retro_run`.
- LIKELY: the audio goes through `audio_sample_batch` in `retro_run` on the frame thread. The emulator thread writes the sound into a buffer of the core, and `retro_run` takes what is there (commit `c4503c0e`). The trace on `main` holds sound counts in every window, so the samples reach the host.
- UNVERIFIED: the thread that calls `input_state`. If it is the emulator thread, the host answers 0, and the player has no control in a game. The rule of section 3 writes a log line for it, so the first run with the thread on shows it.
- UNVERIFIED: `SET_MESSAGE` from the emulator thread.
- `0x800002` and `0x800004` are `SET_SAVE_STATE_IN_BACKGROUND` and `POLL_TYPE_OVERRIDE` of RetroArch. The host does not know them and answers `false`. The host never calls `retro_serialize` from another thread, and it reads the pads before each frame, so neither answer changes what the host does.

### 1.3 What the session does with a timing change

`crates/neptron-session/src/session/frame.rs`, lines 176 to 199: for `Event::AvInfo` the session takes the new geometry, grows the picture and the GL target, and, for a new rate, makes the audio pipeline again for that rate (`retime`). The source of each frame takes the rate (`source_geometry`, line 264), and the video engine picks the mode from the source, with its own debounce for a change after the launch (`crates/neptron-session/src/source.rs`, `LAUNCH_SETTLE_MAX_FRAMES`). So the session needs no change: it must only get the event.

## 2. Findings: the callbacks today

The host lends its state to a thread-local slot for each call into the core (`crates/neptron-libretro/src/ffi.rs`, `lend`, lines 258 to 285). A callback finds the state with `with_state` (lines 289 to 297). On any other thread the slot of that thread is empty.

| Callback | File and line | From another thread today | Data race | Effect |
| --- | --- | --- | --- | --- |
| `environment` | `ffi.rs` 706 to 711 | `false`, nothing kept | no | `SET_SYSTEM_AV_INFO` is lost: the session keeps the rate of the load. Every other call gets `false`. |
| `log_sink` (the C log shim) | `ffi.rs` 848 to 856, `log_shim.c` | the text is dropped | no | the log lines of the emulator are lost |
| `video_refresh` | `ffi.rs` 720 to 761 | nothing | no | a frame from another thread is lost, silently |
| `audio_sample`, `audio_sample_batch` | `ffi.rs` 798 to 829 | the samples are dropped, the count is returned | no | sound is lost, silently |
| `input_state` | `ffi.rs` 836 to 840 | 0 | no | no control, silently |
| `input_poll` | `ffi.rs` 833 | nothing | no | none |
| `get_current_framebuffer`, `get_proc_address` | `ffi.rs` 765 to 795 | the right answer (process globals) | no | none |
| `context_reset`, `context_destroy`, the update display callback, the disc callbacks | `ffi.rs` 90 to 238 | not callbacks of the host: the host calls them on its own thread | no | none |

- No data race exists: the thread-local slot makes it impossible for two threads to reach the state.
- No GL call runs on a wrong thread: the host makes no GL call in a callback, and it calls `context_reset` and `context_destroy` on the frame thread with the context current.
- The fault is lost events: the new rate of a game, and every log line of the emulator. A call that the host drops leaves no trace, so the fault was found only by a trace with the thread off.

## 3. The rules

A callback that finds no lent state is a "foreign call": a call from a thread of the core, a call outside a call of the host, or a call nested in another callback. The rule for each:

| Call | Rule | Answer to the core |
| --- | --- | --- |
| `environment` `SET_SYSTEM_AV_INFO` | queued: the plain values are copied during the call and sent to the frame thread, with a sequence number | `true` when queued, `false` for null data or a full queue |
| `environment` `SET_GEOMETRY` | queued, as above | as above |
| `environment` `SET_MESSAGE` | queued, with the text cut at `FOREIGN_TEXT_MAX_BYTES` (1,024, the limit of a log record) on a character boundary | `true` when queued, `false` for null data, a null text or a full queue |
| `environment`, every other command | refused, and marked for one log line per command number | `false` |
| `log_sink` | queued, with the text cut as for `SET_MESSAGE` | none |
| `video_refresh` | refused: the frame is not copied, and marked for one log line | none |
| `audio_sample`, `audio_sample_batch` | refused: the samples are dropped, and marked for one log line | the full count, as today |
| `input_state` | refused, and marked for one log line | 0 |
| `input_poll` | nothing | none |
| `get_current_framebuffer`, `get_proc_address` | handled at once, as today | as today |

Why each rule:

- A queued call carries plain values that the frame thread checks with the same code as a call on the frame thread (`State::set_av_info`, `State::set_geometry`, `State::message`, `State::core_log`). One code path decides.
- `true` for a queued `SET_SYSTEM_AV_INFO` or `SET_GEOMETRY` whose value the frame thread refuses later is safe: the value in force does not change, the refusal is an `Event::Refused` of that frame, and the host checks each frame against the value in force, not against the answer. A core that relies on `false` to fall back to another value gets no fall-back. UNVERIFIED for Flycast: the trace shows no refused value.
- A call that answers a value from the state (`GET_VARIABLE`, the directories) cannot be served without the state, and the state never leaves the frame thread. A call that changes the state of a load (`SET_HW_RENDER`, the options) belongs to the load. So these are refused.
- A frame or samples from another thread would need a copy into a large buffer on that thread. No core in the product does it (section 1.2), so they are refused with a log line, not lost in silence.

### 3.1 The queues and the marks

- Two bounded, one-direction channels from the threads of the core to the frame thread (`std::sync::mpsc::sync_channel`): `FOREIGN_EVENT_CAPACITY` (16) events (AV info, geometry), and `FOREIGN_NOTE_CAPACITY` (64) notes (log lines, messages). Log lines never fill the queue of the events, so a noisy core does not lose a timing change.
- The channels are made once, when the host starts, before `retro_init`. Their buffers are made then; a send and a receive allocate nothing. A note holds its text in a fixed array of `FOREIGN_TEXT_MAX_BYTES`.
- The sender never blocks: `try_send`. A full queue drops the message and counts it in an atomic counter. The frame thread adds the counts to `Dropped::events` and `Dropped::log_records`: a dropped message, also a `SET_MESSAGE`, counts as a log record.
- A full event queue also sets an atomic resync flag. The AV info and the geometry are state, not a stream: the next drain reads `retro_get_system_av_info` on the frame thread. The read gives the timing and the maximum; the base size and the aspect in force stay when they fit the new maximum, because the frame thread may have set a later size with `SET_GEOMETRY`. So a dropped event never leaves a stale rate.
- A refusal is not a message. Each callback kind has an atomic mark, and each environment command takes a slot of an atomic table of `FOREIGN_REFUSAL_COMMANDS` (16) slots. A mark goes from "not seen" to "pending" in the callback, and from "pending" to "reported" in the drain, which writes the log line. A full note queue never loses a refusal line, and a core that calls a refused function in every frame writes one line.
- The sending ends sit in a process global, because the callbacks carry no user pointer and one core runs per process. The receiving ends belong to `Host`, which is `!Send`: only the frame thread receives, and no lock is taken. A second host in the same process (only a test can make one) gets no receiving ends and drains nothing.
- The refusal marks stay for the life of the process. One core runs per process, and a second `retro_load_game` of the same host follows only a refused load of the same game (after a load that succeeded the host refuses another one), so a refusal that the log already shows needs no second line.

### 3.2 The drain and the order

- `Host::run_frame` drains twice: after `begin_run` and before `retro_run` (the calls made between two frames), and after `retro_run` (the calls made during the frame). Each drain takes at most the capacity of each queue, so a thread that sends all the time cannot hold the frame thread.
- In a drain the events go first, then the refusal lines, then the notes. The drained events and log lines are part of that frame, in `FrameOutput::events` and `FrameOutput::logs`: a call between two frames comes before the calls of the frame thread, a call during the frame after them.
- One atomic counter gives a sequence number to each `SET_SYSTEM_AV_INFO` and `SET_GEOMETRY` of every thread, the frame thread too, and to each read of the AV info (after the load, after a resync). The state keeps the number of the last whole AV info and of the last geometry in force. A drained AV info older than the last whole AV info is skipped. A drained AV info older than the last geometry applies its timing and its maximum, and the later base size and aspect stay when they fit the new maximum. A drained geometry older than either is skipped. So an event of a core thread that the frame thread drains late never overwrites a later call of the frame thread.
- `load_game` drains once after `retro_load_game`, whether the core took the game or not. It discards the events: the AV info that the host reads after the load is newer, and a refused load has none. The refusal lines and the notes go to the log of the load.
- The AV info of a drained event goes through `State::set_av_info`: a value that fails a check is `Event::Refused`, and a larger maximum grows the buffers, as on the frame thread. That growth is a timing change, not a steady frame.
- What the order cannot fix: a core thread that grows the maximum during frame N, and a hardware frame of frame N at the larger size. The host checks the frame against the maximum in force, which the drain after `retro_run` changes only after the frame. The frame is `Video::Rejected`, and the session counts a frame fault and shows a dark frame for that one frame. From frame N+1 the larger maximum is in force. Flycast sends the same maximum in every AV info of the trace (853x853 at native), and its maximum changes with the internal resolution, an option of the frame thread. LIKELY: it does not happen with Flycast.

### 3.3 The safety rules

- No lock: the frame thread receives with `try_recv` on receiving ends that it owns, and a core thread sends with `try_send` and atomics. So no lock is held across a call into the core, and no lock guard sits over a channel receive.
- No panic path in an `extern "C"` callback: the foreign path uses `get`, `min`, `try_send` and atomic exchanges, and each callback body still runs in `guard`.
- No allocation on a foreign path and none in a steady frame: the drain of empty queues is two `try_recv` calls and a look at the marks.
- The state never leaves the frame thread. A foreign call reads only its own arguments and writes only to the queues and the atomics.
- A pointer of a foreign call (the AV info, the geometry, the message text, the log text) is read during the call only, with the checks of a call on the frame thread.

## 4. What the player gets

- A game that changes its video timing gets its new rate: the session makes the audio pipeline again for that rate, and the video engine picks the mode for the new source. The speed and the sound follow the rate of the console. Examples: a PAL game that asks for 50 or 60 Hz at its start (LIKELY: a timing change of the PVR, as in the trace), and a game that changes between 480i and 240p (59.94 Hz and 59.83 Hz).
- The rate is that of the newest call: a late drain does not put back an older rate or size (section 3.2), and a full queue makes the host read the rate of the core again.
- A step that lasts one frame (29.970 Hz in the trace, at once followed by 59.945 Hz) comes in the same frame in the trace with the thread off. With the thread on, it can fall on two frames. The engine's debounce keeps the mode, and the audio pipeline is made again twice. LIKELY: no picture or sound fault; the trace case and the bench (section 7) show it.
- One dark frame is possible when a core thread grows the maximum during a frame (section 3.2). LIKELY: not with Flycast.
- The log of the session shows the lines of the emulator, and one line for each kind of refused foreign call.

## 5. Work packages

### P1: the host takes foreign calls (no owner decision)

`crates/neptron-libretro`: the module `foreign` (the messages, the queues, the marks, the sequence, the drains), the foreign path of each callback in `ffi.rs` and `ffi/env.rs`, the sequence numbers of the frame thread in `ffi/env.rs`, the order rules in `State`, the drains and the resync in `Host::run_frame` and `Host::load_game`, the spec text of `docs/spec/libretro-host.md`, and the crate README.

Tests (`cargo xtask test -p neptron-libretro`):

- `foreign.rs` unit tests: the cut of a text on a character boundary and of a text that is not UTF-8; a command marked once, reported once, every command number, a full table; two threads that start together at a barrier mark a command once, in 200 rounds; the first caller of `install` gets the receiving ends and a second one none; a refusal reported once with no channel; a full event queue counts and asks for a resync once; the load drain discards the events and keeps the notes.
- Fake core, in a frame: a thread sends `SET_SYSTEM_AV_INFO`, `SET_GEOMETRY`, `SET_MESSAGE`, a log line, an unknown command twice, two frames, samples and an input read. The frame output has the events in order, one refusal line for each refused kind, then the log line; `Host::av_info` has the new rate.
- `State` unit tests of the order rules, with chosen sequence numbers: an AV info older than a whole AV info is skipped with no event; a geometry older than a later AV info, or than a later geometry, is skipped; an older AV info keeps a later base that fits the new maximum, and keeps its own base, with no extra event, when the later one does not fit; an event placed before the read of the load is skipped; a new read keeps the base in force, and an event older than the read is skipped.
- Fake core: an AV info of a thread between two frames, then a `SET_GEOMETRY` of the frame thread in the next frame: the geometry of the frame wins, the rate of the thread applies.
- Fake core: an AV info of a thread during a frame, then a later `SET_GEOMETRY` of the frame thread: the same result.
- Fake core: a bad AV info from a thread is `Event::Refused`; null data, a null message and a null text are `false`; a geometry outside the maximum is `true` and then `Event::Refused`.
- Fake core: a full event queue: the dropped calls are counted, and the host reads the AV info of the core again, so the final rate is the one of the core.
- Fake core: a full note queue counts its dropped records in `Dropped::log_records`; a refusal line comes also with a full note queue.
- Fake core: a thread in the load: its log line is in the log of the load, its AV info gives way to the read after the load; a refused load keeps the log line.
- The existing test of a call from another thread now also expects its refusal line.

### P2: the mode of the product (owner question Q1)

`data/cores/flycast.toml`: keep the core default of `reicast_threaded_rendering` (`enabled`), or set it per machine. No code. The bench measures the speed of both modes (section 7).

### P3: a trace case for the mode of the product (after Q1)

With Q1 = keep the thread (the recommendation): a case `flycast-gl-thread` in `xtask/src/os/trace.rs` that holds the options of the core file with no `NO_EMULATOR_THREAD` (`Case::held`). Its run is not the same at every speed (the audio counts and the frame of each event move), so it is not compared line by line. Its proof, in the way of the scale cases (`Proof`):

- the `av_info` events show the rates of the `flycast-gl` case in the same order (59.827, 29.970, 59.945 Hz), at any frame;
- the `[REIOS]` log lines are there;
- no log line of a refused foreign call for `input_state`, `video_refresh` or the audio;
- each `picture` line that both cases have at frame 59 and later is equal.

The `flycast-gl` case of `mvp/trace-gl-arch` (the option disabled) stays: it is the exact trace. P3 starts after that branch merges, because it changes the same case table. With Q1 = no thread, P3 is the `flycast-gl` case as it is, and the product file sets the option.

### P4: hardware lines

`docs/hardware-checklist.md` (orchestrator): the speed of a 3D game with the thread on and off on the PC, the Pi 4 and the Pi 5; a PAL game that asks for 50 or 60 Hz, on a CRT, with the rate in `neptronctl stats`; a game that changes between 480i and 240p, on a CRT.

## 6. What a guest trace proves

- That the emulator thread of Flycast calls `SET_SYSTEM_AV_INFO` and the log function (P3: the events and the `[REIOS]` lines show with the thread on).
- That it reads no input, draws no frame and sends no sound from that thread (P3: no refusal line for them).
- That the host takes the calls with no crash under real threads, in a run of 240 frames.

A trace cannot prove the speed on hardware, the picture of a mode change on a CRT, or the sound across a rate change. Those are P4.

## 7. Questions for the owner

**Q1. Does the product run Flycast with its emulator thread?**

- (a) Yes, the core default, on every machine. The emulation and the GL work run in parallel. On the bench PC (T145) the emulator thread used 37 to 48 % of a core and the frame thread 15 to 22 %: in one thread they would add up. The host takes the calls of the thread (P1). The trace of this mode is a proof of properties, not an exact trace (P3).
- (b) No, on every machine (`reicast_threaded_rendering = disabled`). Every call comes on the frame thread, and the trace is exact. The emulation and the GL work then run one after the other in each frame, which can cost full speed on a Pi 4.
- (c) Per machine, from the bench: (a) where it is faster.

Recommendation: (a), with the bench of P4 on the three machines.

**Open point** (the orchestrator gives it an id in `docs/open-points.md`). Question: does Flycast run with its emulator thread on every machine? Default: yes, the core default (`reicast_threaded_rendering = enabled`), with no value in `data/cores/flycast.toml`. Where: `data/cores/flycast.toml`, `[options]` or `[machine.<id>]`. How to change: the bench measures the speed of a 3D game with the thread on and off on the PC, the Pi 4 and the Pi 5, and a machine where the thread is slower gets `reicast_threaded_rendering = disabled` in its `[machine.<id>]` table. (c) only if the bench shows that (b) is faster on a machine. P1 is needed for (a) and (c), and it is harmless for (b). The answer does not block P1.

## 8. Unverified

- The Flycast source lines of each call from the emulator thread (section 1.2).
- The thread of `input_state` and `SET_MESSAGE` in Flycast.
- The effect of the thread on `retro_serialize` (save states). T144 does not change save states.
- UNVERIFIED for Flycast: `retro_get_system_av_info` gives the newest value after a `SET_SYSTEM_AV_INFO` or a `SET_GEOMETRY` of the core (the resync of section 3.1 relies on it). P3 checks it: the case logs the value of a read after each `av_info` event and compares the two.
- UNVERIFIED for Flycast: a call of `retro_get_system_av_info` on the frame thread is safe while the emulator thread runs. P3 checks it: the case forces one resync read in the run (a full event queue, or a read at a fixed frame) and runs on to the end with no crash and no change of the pictures.
