# neptron-session

Game lifecycle: launch, the display-locked loop, pause, quick menu, exit and save RAM flush. It mediates between UI, core host and video.

`docs/spec/pacing-audio.md` defines the loop and the audio. `docs/spec/libretro-host.md` defines the core host and the order of its calls.

## Must never depend on

- `neptron-ui` (only the app binary depends on it)
- `neptron-kms`, `neptron-window`

## Public API

- `Session<D: Display, S: AudioSink, I: InputSource, C: Clock>`: one game, from launch to exit. The same type runs the real cores and the test core, on KMS, the window or the fakes.
  - `launch(&GameLaunch, VideoSetup<D>, Devices<S, I, C>, SessionOptions) -> Result<Session, LaunchError>`.
  - `run_frame(ui: Option<Frame>) -> Result<FrameReport, SessionError>`: one frame of the loop.
  - `resume()`, `reset()`, `hide_picture(hide)` (while paused, frames show the UI with no game picture, for the screensaver), `set_start_hold_ns(ns)`, `set_volume_percent(percent)`, `write_cue(samples)` (a tone mixed into the next core frames), `quit() -> ExitReport`.
  - `speed_reading() -> Option<SpeedReading>`: the speed of the game for its notice over the last 5 s of core frames, in wait and in late pacing, in permille of the mode's run rate, with the cause of the lost time (`SlowCause::Core` or `SlowCause::Display`) and whether the sound was off for most of it. A cycle above 250 ms (a hitch) clears the window as a modeset does. `None` for 3 s after the start, a modeset, the quick menu or a hitch, and until the window is full (`speed_watch.rs`, `NOTICE_*`, `docs/spec/speed-notices.md`). `sound_too_slow()`: the game runs below half speed and its sound is off.
  - Start failures: `start_errors()`, `start_dropped_logs()`, `last_message()`, `last_error()`.
  - Reads for the UI snapshot and the control API: `paused()`, `ended()`, `video_status(&mut VideoStatusText)`, `video()`, `last_frame()` (a frame in memory), `read_picture()` (the last picture, read back from the image of a GL core on a request), `picture_scale()`, `hw_request()`, `source()`, `input_events()`, `ports()`, `input()`, `message()`, `host()`, `core_logs()`, `audio_stats()`, `audio_sink()`, `volume_percent()`, `run_rate_mhz()`, `save_stats()`, `counters()`, `frame_times()`.
  - The letters of the game (ADR 0040): `set_controls(port, ControlTable)` turns the letters of the controller of a port into the letters of the game, after the menu mask and only for the core; `controls(port)` reads it. `ports()`, `input_events()` and the hotkeys keep the letters of the controller, so no table changes the menus or the quick menu combination. A trigger of the game takes the travel of the letter that feeds it. `input_descriptors()` gives the words of the core for its inputs.
  - The watch of a pad (ADR 0038), for an input source that is a `PadRoster`: `watch(Option<PadKey>)` starts or ends it, `watched()` gives the raw state of the pad (`Watch`). It only reads: the core and the hotkeys get the same input as without it.
  - Save states (`docs/spec/save-states.md`): `states()` (`StateSlots`: the `SlotView` of each of the 10 slots with its rank and picture, the job in flight, the undo flag), `states_off()` (`StatesOff::NotForThisGame`, `TrayOpen`), `save_state(slot)`, `load_state(slot)`, `undo_load()`, `take_state_event()` (`StateEvent`), `resume_outcome()` (`ResumeOutcome` of the launch), `set_resume_on_quit(on)`. `ExitReport::resume` holds the write of the resume state at `quit()`.
  - Discs (`docs/spec/disc-games.md`, section 9): `discs()` (`DiscState`: the count, the disc in the drive, the tray; `None` for a core with no disc control interface), `change_disc(index)` (opens the tray, sets the disc, and closes the tray after `DISC_TRAY_OPEN_FRAMES` (60) core frames of play), `disc_issues()` (an added disc that the core refused, a tray that did not close: lines for the log).
  - Live changes: `video_mut()` (`set_settings`, `set_monitor`, `retry` of the engine), `set_scanlines(ScanlineSettings)` (the engine's scanlines, and the internal resolution option of a GL core that they decide), `set_internal_resolution(wanted)` (the value of the player: the session picks `k` again and sets the core option when it changes), `internal_scale()` (the `k` that the session asks for), `take_scale_note()` (a `ScaleNote`, once, when a pick gave a `k` below the value of the player, with its `ScaleReason`, for the log), `set_flicker_filter(bool)` (the flicker filter of the engine), `host_mut()` (`set_option`).
- `GameLaunch`: the core, the content, the extensions, the BIOS folder, the save folders (`saves::SaveRoots`: the share folder, the internal folder, the last good copies, and whether the share works), the core option values, `always_progressive`, and `internal_scale` (`InternalScale`: the option of a GL core that sets its internal resolution, from the core data, with `machine_max`, the limit of the machine class, and `wanted`, the value of `display.internal_resolution`). The session picks `k` at the launch and again at a change of the value, the scanlines, the monitor or the game lines of the placement (`Current::game_lines`). For a disc game: `more_discs` (the discs after the first of a group of files, added with the disc control interface after the load; a core with no interface plays the first disc), `save_name` (the save file name in place of the content stem, so every disc of a game shares one save and its memory card), and `core_saves_in_game_folder` (the core's save directory is the save folder of the game). `pad` (`PadSetup`, ADR 0024): `device`, the analog pad that ports 0 to 3 get after the load (`Host::set_pad_device`; `None` or a device that the core does not list gives the joypad), and `stick_dpad`, for a core whose consoles have no stick: the left stick of each port also presses its D-pad (`neptron_input::StickDpad`), and the quick menu mask holds those directions back as buttons. The core gets the trigger travel (`L2Analog`, `R2Analog`); the mask holds a trigger back with its button. Launch gives the option values to `Host::hold_options` before the load, so a core that declares its options in `retro_load_game` (FinalBurn Neo) gets them too (ADR 0016). `Counters::refused_options` counts the held values that did not apply, and `host().held_option_report()` names them.
- `GameLaunch::states`: `StateSetup { game, resume, now_s }`, the game identity of the state files, "Resume on start", and the wall clock (Unix seconds, 0 when it is not known). `None` gives the game no states.
- Module `states`: the file format (`encode`, `parse`, `decode`, `StateHeader`, `StateFault`), the folder (`StateStore` over `StateFs`, `RealFs`, `StateFile`, `SlotInfo`) and `scale_picture`, with their limits.
- `VideoSetup<D>`: the display, the monitor, the policy settings and the scanline settings. The scanline settings are part of the launch because the engine draws none until it gets them.
- `Devices<S, I, C>`, `SessionOptions` (`Resampling`, `RunRateSource`, the Start hold, the volume in percent), `RunRateSource::{ReadBack, Measured}`.
- `FrameTimes`, `FrameTimesReport`, `Spread`, `FrameSample`, `FlipSample`, `FRAME_TIMES_WINDOW`: the times of the frame path. See "Frame times" below.
- `FrameReport`, `PacingChange`, `EndReason`, `Counters`, `ExitReport`, `Flush`, `SaveStats`, `SaveError`, `LaunchError`, `SessionError`, `StartFacts`, `end_reason`.
- `GlPicture`: what a GL core draws. `FrameReport::gl_picture` holds it in the first loop frame and in each frame in which a value changed: the value of the player (`wanted`, 1 for native), the `k` that the session picked and the core option asks for, the `ScaleReason` when `k` is lower (of the last pick, when the core took its option), the size of the last frame and the scale at which the session takes it, the base and the largest size of the geometry, and the size of the image. The app writes it to the log as `gl core picture: ...`. The core data files are part of the binary (`Catalog::builtin`), so an edit of a file below `--data` does not change the internal resolution of the core data; this line shows what the core got.
- `zip_entries`, `ZipDirectoryEntry`, `ZipError`: the zip listing of the core host, re-exported for the arcade set check of the app (`docs/spec/arcade.md`, section 10).
- `source_geometry(width, height, &GameGeometry, &Timing, FrameRules) -> SourceGeometry` with `FrameRules { rotation, always_progressive, cable }` (`FrameRules::CONSOLE` for no turn). `cable` is the cable signal of the launch for a system with `tall_frame_scan = "cable"`: a tall frame is progressive on VGA.
- `LaunchRules::decide(&[RuleOption], scan_by_cable, pal, CableSignal) -> LaunchRules`: the values of the rule options of a core and the cable of the scan, from one cable signal.
- `GameLaunch::own_core_folders`: for a core that writes next to its content when a folder is missing or is the content folder (Flycast). Before the core opens, `check_core_folder` holds the system and the save folder to an absolute folder that exists, is not the folder of the content or a folder above it, and is not a folder of `GameLaunch::player_folders` (`roms`, `bios`) or inside one. Folders compare by device and inode after every link is resolved. A content folder that cannot be resolved is a refusal too. Else `LaunchError::CoreFolder` (`CoreFolderFault`). The core gets each folder as the check returns it, with every link resolved.
- `GameLaunch::kept_files` (`saves::KeptFiles`): the patterns of the files that the core writes in place in its save and its system folder. `KeptFiles::clean_marker` names the clean-unload marker of these folders (`state/clean-unload/<system>`). The launch takes the marker before the core opens: it reads it, removes it and syncs its folder (`saves::LastEnd::Clean` when it names the same folders, else `Unknown`). A quit writes it again after `retro_unload_game` returns (temp file, sync, rename); a failed launch, a crash or a power cut writes none. Then `saves::keep_copies` writes a `.bak` of each regular file that a pattern names when the file has no `.bak`. When the `.bak` differs, only a `Clean` last end refreshes it (temp file, sync, rename). After an `Unknown` end the `.bak` stays, and its content is also stored as `<name>.kept-<n>` (`saves/kept.rs`, at most `KEPT_COPIES_MAX`, the oldest stay, the same content is not stored twice). A trusted file that is empty, or shorter than its `.bak`, also keeps the `.bak` and stores it under a kept name. It follows no link (a card, a `.bak` or a folder that is a link), copies no `.bak`, `.tmp` or `.kept-<n>`, never changes the file, names a file over `KEPT_FILE_MAX_BYTES` (16 MiB) as a failure with no copy, and names a file whose name is not UTF-8 as a failure. The system patterns run only with `own_core_folders`; else the system folder is the shared `bios` folder, and the launch names the skip. A pattern is a `neptron_types::InPlacePattern`, so a pattern that could leave the folder cannot reach the matcher. `save_notes()` names each copy and each failure; a failure does not stop the launch.
- `internal_scale(&ScaleInputs) -> ScalePick`, `value_reason` and `INTERNAL_SCALE_LIMIT`, re-exported from `neptron-video`, and `scale_value`: the rule of the internal resolution `k` of a GL core (`docs/spec/internal-resolution.md`, section 2).
- Constants: `INTERNAL_SCALE_LIMIT`, `CONTEXT_RECOVERIES_MAX`, `LAUNCH_STABLE_FRAMES`, `LAUNCH_SETTLE_MAX_FRAMES`, `INTERLACE_MIN_LINES`, `FLIPLESS_FRAMES_LIMIT`, `SAVE_RAM_FLUSH_INTERVAL_NS`, `CORE_PORTS`, `START_ERRORS_MAX`, `START_WINDOW_NS`, `LATE_PRESS_MIN_FRAMES`, `LATE_PRESS_MAX_FRAMES`, and the pacing and speed constants of `docs/spec/pacing-audio.md`.

## Rules

- `unsafe` is forbidden: the crate root and the test root carry `#![forbid(unsafe_code)]`. The tests set the test core's script variable on a child process of the test binary, because setting it in the running process is `unsafe`.
- No features.
- No allocation and no file I/O in a steady frame. The buffers (input events, hotkeys, the last frame, the message, the error line, the save RAM copies) are made at launch. A core timing change makes a new audio pipeline.

## One frame

```text
poll input once -> ports -> hotkeys      (Select+Start held 0.5 s or the Start hold opens the quick menu)
set_pad for each port, run_frame          (not while the quick menu is open)
engine.begin_frame(source)
mute the audio if the engine, the menu or a refused mode asks for it
present                                   (the GPU starts to draw)
end_frame of the audio                    (only when the core ran; else idle_frame)
wait_flip, then present + wait_flip again for double refresh
unmute after the flip in the new mode
run rate = read-back field rate (or measured flip rate) / flips per core frame
save RAM to the writer when the timer is due
```

- The display is the master clock. The core runs one frame per flip, or per two flips for double refresh, where the same frame is presented twice.
- Late pacing, the measured speed of a slow core, the sound mute below half speed, `Counters::missed_fields`, `Counters::input_to_flip_ns`, `Counters::flips` and the drained flips are in `docs/spec/pacing-audio.md`, "A core slower than the field". `pacing.rs` and `speed.rs` decide; both are pure. `speed_watch.rs`, also pure, measures the speed of the notices (`docs/spec/speed-notices.md`).
- `Counters::late_frames` counts the core frames of late pacing: the frames whose flip the loop did not wait for, not the frames that were late. A core that the display made late twice in a row stays in late pacing while its work stays steady, so this counter can grow with every frame of a game at full speed. `late_flips` counts the flips that the display made late.
- The audio of a frame goes out after the first present and before the first flip wait, so the resampler runs while the GPU draws. The mute comes before the present (`docs/spec/pacing-audio.md`, "Frame order").
- While the quick menu is open, the session presents the last frame under the UI and does not run the core. The audio is muted and `end_frame` is not called (the pipeline primes again on resume, OP-042).
- While `current_refused()` of the engine is on, the session mutes the audio and presents no game picture.
- The run rate is the field rate of the mode read back over the flips per core frame (`RunRateSource::ReadBack`, KMS), or the flip rate from `FlipRateMeter` (`RunRateSource::Measured`, the desktop window).
- The user volume (`audio.volume`, `docs/spec/audio-settings.md`) is a gain in the pipeline, apart from the mute. The pipeline starts at `SessionOptions::volume_percent` with no ramp; `set_volume_percent` changes it live with a 20 ms ramp; a new pipeline for a core timing change keeps it. A sink that stops taking data (a lost device) only costs the frames it does not take: the loop never waits on it.

## A GL core

`docs/spec/hw-render.md` defines it. `session/hw.rs` holds the code.

- Launch: the offer of `VideoSetup::core_offer` (the app keeps it per boot), or else of `Display::core_render`, goes to `Host::set_hw_offer` before the load, with the option value of `k` held with the core options. After a load whose core asked for a context: `CoreRender::create` with an image of the core's largest frame, `Host::set_hw_target`, then `context_reset` between `begin` and `end`, then the settle frames. A refused type gives `LaunchError::Refused` with `hw_refusal`; a failed `create` gives `LaunchError::Graphics`, and the core unloads.
- Each call into the core that can draw (`retro_run`, `retro_reset`, `context_reset`) runs between `CoreRender::begin` and `CoreRender::end`, before the present of its frame. A larger maximum of the core resizes the image before the next call. While the quick menu is open the core does not run, and the image keeps the last picture under the UI.
- `k`: the rule of `neptron_video::internal_scale` (`ScaleRule`): 1 on a CRT and a TV and with the scanlines on a panel; else the largest `k` of the core data up to the value of the player, up to 4, up to the machine limit, with `k * native_lines` at most the game lines of the placement. The policy sees the native size, the frame over `k`. A frame is taken at `k` only when the core's largest frame has at least `k` times the native lines and both sides are multiples of `k`; else it counts as native and `Counters::unscaled_frames` counts it. A live change of the scanlines, and a change of the monitor or of its class in a game (a guard revert, the blind recovery; one compare of the monitor id per frame), set the option again; the session also takes frames at the `k` before the last change, for a core that sends a frame or more at the old size after a change, and at the `k` of the launch, for a core that takes the option only at its next launch. Of these and 1, the scale that gives the native size of the last frame wins, so a change of the option never changes the source.
- A lost context, reported by `end` or found by `begin` (`CoreRenderError::NoContext` after the context was made): the session makes it again once (`CONTEXT_RECOVERIES_MAX`) and calls `context_reset` with no `context_destroy`; the next loss ends the game with `SessionError::ContextLost`. A failed `begin`, `end` or `resize` ends it with `SessionError::Graphics`.
- No picture: a GL core that sends no hardware frame in the core frames of `START_WINDOW_NS` (10 s) ends the game.
- End: `context_destroy` runs inside the context, and the context stays current for the unload and the deinit of the host, which drops first; the display destroys the context after.

## Launch: the first mode

Genesis Plus GX reports 256x192 at load and sends 320x224 from frame 4 (`tests/traces`, OP-055). The engine sets its first mode with no debounce, so the load geometry would give a wrong mode and a second modeset.

So the session runs the core with no display until the source has been the same for `LAUNCH_STABLE_FRAMES` (6) frames, at most `LAUNCH_SETTLE_MAX_FRAMES` (30). The audio of these frames is dropped and the core reads no input. The first `run_frame` then sets the game's mode, once. The cost is at most 100 ms more before the first picture.

## A game that does not start

- The session keeps the error-level log lines of the core from the load and the settle frames, at most `START_ERRORS_MAX` (8): `start_errors()`. It reads them from `Host::error_logs`, which keeps them also when a noisy call fills the log queue; `start_dropped_logs()` counts the records of the launch that the queue dropped. Only error lines of the core count.
- A `retro_load_game` that returns false gives `LaunchError::Refused`, and a `SHUTDOWN` during the load or the settle gives `LaunchError::CoreStopped`. Both carry those lines, and no mode was set.
- A `SHUTDOWN` in the loop ends the session with the reason of `end_reason` (`start.rs`, pure): `EndReason::FailedStart` or `EndReason::CoreShutdown`, by the rule of `docs/spec/arcade.md` section 10.1 (`START_WINDOW_NS`, 10 s). A picture that a refused mode hides, or the output off, counts as started.
- `last_message()` gives the last `SET_MESSAGE` text and `last_error()` the last error line of the core in the frames.

## The source

- The size comes from the last frame, because some cores send a new size without telling the frontend. The rate and the aspect come from the core's AV info and geometry events.
- A frame of more than 288 lines (`INTERLACE_MIN_LINES`) is interlaced, unless the system data sets `always_progressive` (`docs/spec/arcade.md` section 9).
- The rotation is the turn of `SET_ROTATION` (`Host::rotation`), read for each frame, so a turn is a new source that the engine debounces. For `R90` and `R270` the session inverts an aspect that the core reported (`round(1_000_000 / aspect)`). The host's fallback aspect (`GameGeometry::aspect_from_core` false) is already the shape of the frame as drawn and stays. `R180` keeps the aspect (ADR 0015, `docs/spec/arcade.md` section 11).

## The quick menu

- Select+Start held together for 0.5 s (`neptron_input::QUICK_MENU_HOLD_NS`), and the Start hold (`input.menu_hold_start_seconds`), open it. The hotkey pauses the core. A second hotkey while it is open does nothing: the menu is never a toggle (OP-051). The app closes it with `resume()`.
- On `resume()`, every button held at that moment reaches the core only after its release (OP-051).
- The combination mask (`PadMask`) holds back the button that completes Select and Start, and gives it to the core late when no menu opens (`docs/spec/arcade.md`, "13.1 The quick menu hold").
- `FrameReport::blind_recovery` reports the 5 s hold of the combination, also while the menu is open. The safety layer acts on it.
- `resume()` calls the engine's `retry()` when the engine has a source blocked after a device error of its `set_mode` (`VideoEngine::source_blocked`).
- Opening the menu flushes the save RAM.

## Display errors

- A present or wait error ends the frame's flips and is in `FrameReport::display_error`. The engine keeps a timed-out flip queued and drains it at the next present. Each frame makes at most one bounded wait per flip, so a failing display never hangs or spins the loop.
- After `FLIPLESS_FRAMES_LIMIT` (10) frames in a row with no completed flip, `run_frame` returns `SessionError::DisplayStalled`. With the 500 ms bounded wait of KMS this takes at most about 5 s. When the display fails at once, nothing paces the loop: the session ends after 10 unpaced frames.
- When no mode is valid, the engine turns the output off (`Display::blank`). The game is frozen, the audio muted, and `FrameReport::blanked` set. These frames are not a stall: `run_frame` returns at once, and the caller paces the loop until the engine sets a mode again.

## Save RAM

- Launch picks the place of the game's saves (`docs/spec/saves-on-share.md`, section 5): the share folder when the share works and no internal file of the game is left, else the internal folder. It reads `<place>/<save_folders>/<content stem>.srm` (`GameLaunch::save_folders`) by the launch rule of `saves::prepare` (a whole temp file of the last write is renamed in; a share file that does not read is kept aside and the last good copy loads), and makes the folders with no link followed. With `GameLaunch::adopt_flat_save`, a game in a folder with no save of its own gets a copy of the flat save `<place>/<content stem>.srm` first, once (`<save>.srm.adopted` records it); the flat save stays. The core's save directory is the system folder of the place. A save file that cannot be read, with no copy that reads, stops the launch, so the session never writes over a file it did not load. `save_notes()` says what the launch did on the share.
- A save file longer than the core's save RAM: every write keeps the rest after the save RAM (`SaveStats::kept_tail_bytes`), so the file never gets shorter. A shorter file grows to the save RAM size.
- A writer thread writes the file through `saves::SaveTarget`: temp file, fsync, rename, folder fsync. On the share it also writes the write record and then the last good copy on the internal partition, and keeps a share file that a computer changed as `<name>.srm.kept-<n>`. A failed write on the share goes to the internal folder at once, and every later write of the session goes there (`SaveStats::saves_inside`). The session owns the thread; `quit()` and the drop stop and join it.
- One `.bak` per game session: before its first write, the writer copies the save file to `<name>.bak` (`back_up_save_file`). Later writes of the session leave it, so a bad save written in play never reaches the backup within the session. A failed copy writes nothing, and the next flush tries again.
- Two buffers travel between the frame thread and the writer over two bounded one-direction channels. The frame thread sends a copy only when it changed. With no free buffer the flush waits for the next one. The frame thread never blocks.
- The flush runs every `SAVE_RAM_FLUSH_INTERVAL_NS` (30 s) while the game runs, when the quick menu opens, and at exit. A failed write makes the next flush write again.
- The writer starts only for a core with save RAM at launch. When such a core later gives zero bytes (at a reset or a disk change), the flush writes nothing and returns `NoSaveRam` (`SaveStats::no_save_ram`): an empty file never replaces a save. At exit, `NoSaveRam` after a failed write is `WriteFailed`.
- At exit, `quit()` waits for the writes in flight, sends the save RAM when it changed, joins the writer, and reports the last write in `ExitReport::save`: `Written`, `WriteFailed` (reason in `SaveStats::last_error`), `Unchanged`, `Failed` (the copy failed) or `NoSaveRam`.

## Save states

`docs/spec/save-states.md` defines them; `src/states/` and `src/session/states.rs` hold the code.

- The core calls (`retro_serialize`, `retro_unserialize`) run on the frame thread, in the core context of a GL core. The compression, the write, the read, the check and the inflate run on the thread `save-states`, which the session owns and joins. Two bounded channels; the frame thread never waits, and at most one save, one read and one list are in flight.
- A save moves its buffer, made at launch with the size of a state then, to the worker; the worker writes temp file, fsync, rename, folder fsync, after a check of the free space (1 MiB margin), and gives the buffer back.
- A load: the worker reads and checks the file and inflates it into the load buffer. The next frame runs the save RAM rule (the save RAM goes to the writer; then a backup job copies the save file to `.bak`, unless the save RAM is the one the last load left), keeps the moment before as the undo state, puts the disc of the state in the drive, and gives the core the state. A refused state puts the moment before back.
- The start after a load (`after_load.rs`, pure; spec section 6.7): after each load from a slot, an undo and the resume state, the session runs the first core frame at the load itself and never presents the pictures of the first `AFTER_LOAD_HIDDEN_FRAMES` (1) core frames (`Counters::after_load_hidden_pictures`): a software core keeps its picture in memory, and for a GL core, whose frame is in the image of the display, frames show no game picture until the next core frame, under the opaque quick menu of the app. The samples of the core are silent for `AFTER_LOAD_SILENT_FRAMES` (6) frames, the first of them at the load, then ramp linearly to full level over `AFTER_LOAD_RAMP_NS` (20 ms), shaped in a buffer of `AFTER_LOAD_CHUNK_SAMPLES` made at launch before they enter the pipeline, which gets every sample (`Counters::after_load_shaped_frames`). A load in that time starts the rule again.
- The resume state is read and loaded at launch, after the settle frames; `quit()` writes it and waits for the write when `set_resume_on_quit(true)`.

## What the app must do

1. Resolve the settings: `policy_settings` and `scanline_settings` of `neptron-video`, `input.menu_hold_start_seconds` times 10^9, the core option values. Pick `RunRateSource::ReadBack` for KMS and `Measured` for the window.
2. `Session::launch`. On `LaunchError`, go back to the game list with a notice. For `Refused` and `CoreStopped`, the notice quotes the core.
3. Each frame: build the UI snapshot from `paused()`, `video_status`, `message()`, `host().options()`, then let the UI update with the navigation of `input_events()`, draw the canvas, and call `run_frame(Some(canvas))` (or `None` when nothing is drawn).
4. `FrameReport::menu_opened`: show the quick menu. The UI intent `Resume` calls `resume()`, and `QuitGame` calls `quit()`. The UI has no reset intent, so the app does not call `reset()`. A second quick menu hotkey while it is open is ignored by the session.
5. `FrameReport::blind_recovery`, `FrameReport::blanked`, `video().current_refused()`: pass to the safety layer (the `Guard` of `neptron-video`). While `blanked`, pace the loop with the clock.
6. `FrameReport::ended`, `SessionError`: call `quit()` and re-execute for the game list. For `EndReason::FailedStart`, the game list shows a notice with `start_errors()` or `last_message()`; for `CoreShutdown`, a notice with `last_message()` or `last_error()`.
7. Make the save folder writable. The session makes it when it is missing.

## Tests

- Unit tests: the saves on the share (`src/saves/`: the probe, the move, the kept name, the launch rule and the guarded writes, on a disk in memory that stops at every change, is full, is read-only, refuses a name and compares names with no case), the source and the launch settle, the button mask, the frame copy, the save RAM writer, the message cut, the state file format (every cut, random bytes over 2,000 seeds, random changes), the store with a fake file system that stops at each write step or is full, the state worker, the picture scale.
- `tests/integration/`: `session.rs` (the scripted session with the test core through the real host), `launch.rs` (the first mode, and the two modesets without the settle), `start.rs` (every start failure), `arcade.rs` (held options, rotation, `always_progressive`, no save file without save RAM, the zip listing), `pacing.rs` and `pacing_edges.rs`, `speed.rs` and `slow_notice.rs`, `volume.rs`, `faults.rs`, `timing.rs` (timing check 6 at 50.00, 59.94 and 60.10 Hz, 30 simulated seconds each), `states.rs` (the round trip, undo, the bad files, the save RAM rule, the disc of a state, the resume state across two processes, and a random sequence of 30 steps for 4 seeds against a model).
- Two 100,000-frame runs (about 28 simulated minutes, about 67 s each in the dev profile) are ignored tests: with jitter only, and with one late flip in a thousand.

```sh
cargo xtask test -p neptron-session --run-ignored only -E 'test(hundred_thousand)'
```

A late flip takes one frame of audio (16.7 ms) from the 32 ms queue, and the law gives it back with a time constant of 6.4 s. So two late flips a few seconds apart run the queue dry. The long run with late flips asserts that every underrun follows two late flips in the 10 s before it, so the session adds no underrun of its own.

## Status

It runs the real cores on the i3-6100T and on a Pi 3 B. On composite NTSC on the Pi, NES, SNES and Mega Drive games hold 60.054 frames per second with no missed field (OP-103).

## Frame times

`Session::frame_times()` gives the median, the 99th percentile and the largest of each time of the frame path over the last `FRAME_TIMES_WINDOW` (600) loop frames and flips, in nanoseconds of the session clock (`CLOCK_MONOTONIC` on the device). `ExitReport::frame_times` holds the same at `quit()`, and the app writes it to the log at the end of each game. `frame_times.rs` keeps the samples in two rings made at launch and computes the spreads on a request only. Each sample is two clock reads around a call, so the counters are always on.

| Time | Start | End |
| --- | --- | --- |
| `core_run` | after `CoreRender::begin` | `retro_run` returns, before `CoreRender::end` |
| `core_begin` | before `CoreRender::begin` (make current, the GPU wait on the present fence) | it returns. A GL core only. |
| `core_end` | before `CoreRender::end` (the core fence, the release) | it returns. A GL core only. |
| `flip_wait` | each `wait_flip` of the frame starts | it returns. Added over the waits of the frame. |
| `present` | the first present of the frame starts (scene, draw, `eglSwapBuffers`, atomic commit) | it returns |
| `commit_phase` | the last flip event, on the session clock | the first present returns. No sample in a frame with a modeset. |
| `commit_to_flip` | a present returns | the flip it queued, on the session clock |
| `flip_gap` | a flip event | the next flip event, on the clock of the display. Only the flips of core frames after a flip in the same mode. |

`late_gaps` counts the flips of the window that missed at least one field (`Counters::missed_fields`): for a progressive mode, a gap of two fields or more. `late_core_run` and `late_commit_phase` are `core_run` and `commit_phase` of the frames that queued those flips.
