# The beep of the recovery hold

Task T139 of release 0.2. This spec gives the beep that sounds when the recovery hold at power-on fires: which process makes it, the tone, the level, the two devices, the rule when no device answers, and the tests. The hold itself is in `docs/spec/video-output.md`, section 5. This spec changes only the feedback of section 5.4.

Status: decided. The owner gave the two product answers on 2026-12-14. The choices of section 11 are internal to the code, or they wait for an answer with a safe default.

## 1. The owner's decisions

T139, 2026-12-14:

1. Both devices make the beep: the sound card and the PC speaker. One of them answers on almost every machine.
2. The beep sounds also when the volume setting is 0. It plays at its own fixed low level, whatever the setting is. It is a safety signal.

From the task: the beep tells a player with no picture and no light (a PC with only a controller) that the output is `auto` again. The beep must never delay or stop the recovery.

## 2. Where the beep is made

The frontend process (`apps/neptron`) is the only process that sees the hold. The launcher (`apps/neptron-launch`) reads no input, so it makes no beep.

The hold fires at one of four places. The beep comes from the same place:

| State of the machine | Where the hold fires | Sound card | Tone device |
| --- | --- | --- | --- |
| No display card (a broken overlay, a PC with no GPU driver) | `kms::run`, the run with no card, after `wait_for_window` | Opened for the beep only | Beep thread |
| A card, a hold from power-on, before the display wait | `kms::run`, after `wait_for_hold` | Opened for the beep only | Beep thread |
| A card, the hold seen at the restart decision of the include | `kms::run`, after `include_step` gives `Recover` | Opened for the beep only | Beep thread |
| The run: the menus or a game, also with a named connector that has no display | `Shell::power_on_recovery` | The sink of the run | Beep thread |

Before the run, the sound device of the run is not open yet: it opens after the display (`kms::run`, `open_audio`), because the HDMI sound card of a Pi follows the connector in use. So the three early places open the sound card for the beep alone, and close it again before the run opens it.

A display that opens and shows nothing (a named connector with no monitor) is the fourth row: the run reaches its frame loop, and the beep comes from the run.

## 3. When the beep sounds

- Every fire of the power-on hold beeps once. In the run (`Shell::power_on_recovery`) that is each of these fires, each with its log line:
  - a fire that writes the recovery;
  - a fire that finds the output `auto` already (the usual blind recovery follows);
  - a fire that needs a restart of the machine while the run cannot take one (the usual blind recovery follows);
  - a fire while a change of the video output waits already (nothing more follows).
- One sound for one fire. When a fire at power-on beeps and the usual blind recovery follows, that recovery plays no cue: the beep is its sound.
- The usual blind recovery outside the power-on window (after 15 s, or in a relaunch) keeps its own cue of today: 200 ms at 880 Hz, at a quarter of full scale. It is a different event, and a player knows it already.
- An early fire (before the display) that finds the output `auto` already does not beep when a run follows. The hold goes on to the run (the held controls are replayed), and the run beeps at its own fire. So the same action gives the same sound in both places: one beep, at the fire that starts the usual recovery. A player who hears the beep can let go, and the recovery is done. With no display card no run follows, so that fire beeps at once.
- In the run, the frame of the fire first queues the recovery write for the writer thread, then starts the beep. The beep and the writes go on at the same time.
- In a game the power-on path is not reachable today: only the first run of a boot has the power-on window (`first_run_ns`), and a game always runs in a relaunch. The code still beeps through `write_cue` in a game, also under the quick menu, so a later change of the window needs nothing more.
- Before the run, the beep starts after the writes of the recovery (`early_fire`, `carry_out`) and before the light. The open of a sound card can take a tenth of a second, and the writes must not wait for it.
- A recovery whose write fails still beeps: the beep says that the hold fired. The light still shows only a write that changed a file (`video-output.md`, 5.4). Question Q1 asks whether the owner wants this.

## 4. The tone

Two short tones with no gap, B5 then E6: the two notes of the coin sound of a well-known platform game. A player knows it as "done".

| Constant | Value | Unit | Reason |
| --- | --- | --- | --- |
| `BEEP_TONES[0].freq_mhz` | 987 767 | millihertz | B5 |
| `BEEP_TONES[0].length_ns` | 50 000 000 | nanoseconds | A short first note |
| `BEEP_TONES[1].freq_mhz` | 1 318 510 | millihertz | E6, a fourth higher |
| `BEEP_TONES[1].length_ns` | 70 000 000 | nanoseconds | A longer second note |
| `BEEP_LENGTH_NS` | 120 000 000 | nanoseconds | The sum. It is shorter than the queue of the SDL sink (`SINK_CAPACITY_MS`, 128 ms), so one write puts the whole beep in the queue, at 44.1 kHz and at 48 kHz |

The sound card plays a square wave: the sound of the game, and clear on a small speaker of a TV. The PC speaker can play only a square wave.

The tone device takes whole hertz, so it gets each pitch rounded: 988 Hz and 1319 Hz.

## 5. The level

`BEEP_PEAK_SAMPLE` is 4096 of 32767: -18 dBFS, a square wave of an eighth of full scale. It is half the level of the cue of the blind recovery (8192), which plays in a menu that the player looks at. The image sets the mixer of each card to 0 dB at boot (`audio-settings.md`, "The image"), so 4096 is a known level at the output: a soft beep at a normal TV volume, and audible in a quiet room. Question Q2 asks for a check in a room.

The level is fixed:

- In a game the beep goes through `AudioPipeline::write_cue`, which mixes it after the gain and through the mute. The volume setting does not scale it.
- In the game list the beep goes to the sink of the run with no gain stage.
- Before the run there is no pipeline: the beep goes to the sink.

So the volume setting 0 still gives the beep at `BEEP_PEAK_SAMPLE`. The frontend does not change the mixer, so a volume of 0 never mutes the card.

In a game the pipeline adds the beep to the game audio with saturation. A game that plays near full scale can clip for the 120 ms of the beep. The clip is short and only at a fire, so no headroom is taken from the game for it.

The PC speaker has no level: the kernel drives the speaker on and off. Its loudness is that of the machine.

## 6. The sound card

**In the run.** The frame thread renders the beep at the rate of the sink (`beep_samples`) and writes it once: in the game list to the sink, in a game through `write_cue`. The render allocates once, at the fire, which is not a steady frame. The pipeline already plays a cue in a game, also under the quick menu (`idle_frame`).

**Before the run.** `open_audio` opens the device that `audio.output` names, with its fallback chain, as the run does, but with no display card (the HDMI card of the display is not known yet). The beep is written once to that sink. The sink stays open while the light shows. Then `EarlyBeep::finish` waits until the queue of the sink is empty and `BEEP_LENGTH_NS` plus `BEEP_DEVICE_TAIL_NS` (50 ms, two device periods of 1024 frames at 48 kHz) have passed since the start, at most `EARLY_BEEP_LIMIT_NS` (420 ms: the beep and `CARD_START_SLACK_NS`, 300 ms for a card that is slow to start) after the start, and closes it. The light of a PC (3 blinks, 600 ms) and of a Pi (1 s) is longer than the beep, so the wait is normally zero.

**No device opened.** `open_audio` gives the silent sink and its log line. The beep logs "the beep has no sound card" and goes on with the tone device.

**A device that takes less.** The write takes what fits. The beep logs how many frames the card took.

## 7. The tone device (the PC speaker)

The plain kernel interface: an input device with the capability `EV_SND`/`SND_TONE` plays a tone when its event device gets the event `EV_SND`, `SND_TONE`, value in hertz; the value 0 stops it. The `pcspkr` driver makes such a device ("PC Speaker"). NEPTRON uses every device with the capability, not only the one of that name. On the PC image only `pcspkr` has it: the HDA beep device of a codec (`CONFIG_SND_HDA_INPUT_BEEP`) is off. If a later image turns it on, the search takes it too.

- **Find.** Read `/sys/class/input/event*/device/capabilities/snd`. The file is a bitmap in hex words; the last word holds bit 0. A device with bit `SND_TONE` (2) set plays tones: `pcspkr` gives `6` (`SND_BELL` and `SND_TONE`). Its event device is `/dev/input/eventN`.
- **Write.** Write one `struct input_event` to the event device: the time (two `long` values, zero: the kernel takes its own time for an event from user space), the type, the code, the value. It is 24 bytes on the 64-bit images. No `ioctl` and no `unsafe`: plain file I/O of `std`.
- **No block (an assumption).** The kernel does not block the open or the write of an event device (`evdev_open`, `evdev_write`). `neptron-audio` has no dependency that gives `O_NONBLOCK`, so the code does not force it, and the bounds of the joins below rest on this assumption.
- **Play.** The steps of the beep: 988 Hz at 0, 1319 Hz at 50 ms, 0 at 120 ms. A device that fails at a step, the stop step included, gets one more stop and leaves the beep.
- **A tone that stays on.** `pcspkr` plays until it gets 0, and closing its file does not stop it. Three parts make sure that a tone ends:
  1. `play_tones` ends with the stop step, and tries the stop once more on a device that fails.
  2. The beep thread holds its devices in a `ToneGuard`. The guard writes 0 to each device when it drops, unless the beep ended with its stop step. This covers a thread that leaves early (a panic that unwinds).
  3. `kms::run` writes 0 once to every tone device at its start (`silence_tone_devices`), on the main thread, before the listener and before anything that can beep, also in a run that exits at once with no display card. This covers an abort (the release profile has `panic = "abort"`), a kill by the watchdog or SIGKILL, and a crash and relaunch. It reads the input class of sysfs once and writes one event to each tone device, with no wait, so it adds no time to the start that a reader can see. A device that does not take the stop gives one log line. The desktop window plays no tone device, so it needs nothing.
- **Thread.** The steps need waits, and the frame thread does no file I/O and never waits. So a beep thread (`ToneThread`) finds the devices, opens them, plays the steps and ends. Its owner joins it: `Shell::finish` (the run, after the writer thread) or `EarlyBeep::finish` (before the run), or the drop of either. The beep is at most `BEEP_LENGTH_NS` long, so with the assumption above a join waits about the rest of the beep.

### 7.1 The kernel

The PC image needs, in `os/board/pc/input.config`:

- `CONFIG_INPUT_MISC=y` and `CONFIG_INPUT_PCSPKR=y`: the `pcspkr` input device, built in, so it is there with no module load, whatever the `x86_64` defconfig gives.
- `# CONFIG_SND_PCSP is not set`: the ALSA driver of the speaker takes the same platform device, so `pcspkr` would not bind. It also adds a sound card, which the audio output row would list and which `auto` could take.

`os/board/pc/check-kernel-config.sh` fails the build when `CONFIG_INPUT_PCSPKR` is not built in or `CONFIG_SND_PCSP` is on.

The device node needs nothing new: the image makes `/dev/input/event*` for every input device already (the keyboards and the uinput devices of the tests use them). The frontend runs as root, so it can write to the node.

The Raspberry Pi images have no PC speaker: `PCSPKR_PLATFORM` is an x86 option, and no Pi device tree has a buzzer. So the search finds no device. That is not an error: the beep logs "the beep has no tone device" and plays on the sound card only.

Before the run on a Pi, no display card is known, so `auto` opens the analog jack, not the HDMI sound. A player with an HDMI TV hears no beep from an early fire. The Pi has the light for it. Question Q3 asks whether this is enough.

## 8. When no device answers

- Each device that is absent or fails gives one log line. Nothing else: no notice, no retry, no error code.
- The recovery never waits for the beep and never reads its result. A beep that fails on both devices changes nothing in the writes, the light, the restart or the exit code.

## 9. The rules of the code

- **Decide in pure code.** `neptron-audio` holds the tone plan (`BEEP_TONES`, `beep_samples`, `tone_steps`), the gate of one beep at a time (`BeepGate`) and the player of the steps (`play_tones`), all pure and with the clock as an argument. The app decides when the hold fires (unchanged).
- **Execute in a backend behind a trait.** The trait `ToneDevice` has one method, `set_tone(freq_hz)`. `PcSpeaker` is the backend. The tests use fakes of the trait and a plain file in a temp folder.
- **One beep at a time.** `BeepGate::start` refuses a beep while one plays (`BEEP_LENGTH_NS` from its start), and the run refuses a new beep while its beep thread runs. A refused beep logs one line.
- **The frame thread.** It renders the samples and writes them to the sink once, and it starts the beep thread. It does no file I/O, takes no lock and never waits. The render and the thread start allocate, at a fire only.
- **Threads.** The beep thread has an owner that joins it. It holds no lock and uses no channel.
- **Types of external libraries** stay in their crate: SDL in `neptron-audio` behind `AudioOutputs` and `AudioSink`. The tone device needs no library.
- **No `unsafe`.** `neptron-audio` keeps `#![forbid(unsafe_code)]`.
- **No new crate and no new dependency.** `neptron-audio` gets two files (`beep.rs`, `speaker.rs`); `apps/neptron` gets one (`beep.rs`).

### 9.1 The waits

| Wait | Where | At most | Why it does not delay the recovery |
| --- | --- | --- | --- |
| The beep thread waits between its steps | The beep thread | `BEEP_LENGTH_NS` | It is not the thread of the recovery |
| The SDL init and the open of the sound device before the run | `kms::run`, after the writes, before the light | Not bounded by NEPTRON code: an assumption (below) | The writes are done |
| `EarlyBeep::finish` | `kms::run`, after the writes and the light | `EARLY_BEEP_LIMIT_NS` after the start of the beep | The writes are done; the light is normally longer |
| The join of the beep thread | `Shell::finish` after the writer thread, `EarlyBeep::finish` | The rest of the beep, with the assumption of section 7 | The writer thread is joined first, so the writes are done |
| The stop of the tone devices | `kms::run`, at its start | One read of sysfs and one write to each device, with no wait, with the assumption of section 7 | No recovery runs yet |

The open of the sound card before the run comes after the writes. Two assumptions bound the rest:

- The open and the write of an event device do not block (section 7).
- The SDL init of its audio subsystem and the open of the sound device end in a short time. NEPTRON code does not bound them: SDL and the ALSA driver decide. A sound card that does not open fails at once in SDL. A driver that hangs in the open would hold the light and the exit. The hardware checklist measures the time from the fire to the exit in the log.

## 10. Tests

Pure tests in `neptron-audio` (tier 1):

- The plan: two tones, B5 then E6, 120 ms in all; the steps round to whole hertz and end with 0.
- The samples: the length at 44.1 kHz and 48 kHz, the peak at `BEEP_PEAK_SAMPLE` and never above, left equals right, and the number of level changes of each tone gives its pitch.
- The beep fits the sink queue, and `BEEP_DEVICE_TAIL_NS` covers two device periods of `DEVICE_PERIOD_FRAMES` at 44.1 kHz and up: compile-time checks in `sdl.rs` with the `sdl3` feature.
- In a game at volume 0, the whole beep reaches the device through `write_cue` (a pipeline test). Also after `mute()`, in the idle frames of the quick menu.
- `play_tones`: every device gets the steps with the waits of the plan; a device that fails is tried once more with 0 and leaves the beep, the others go on, and the log names it; a device that fails at the stop gets a second stop.
- `ToneGuard`: an early return stops the tone; a guard that the end of the beep disarmed writes nothing more.
- `BeepGate`: a second beep while one plays is refused; one after the end is allowed.
- The speaker: `has_tone` on the sysfs texts of a speaker, a keyboard, a bell, a multi-word bitmap and upper-case hex; the bytes of the event; the search in a temp sysfs; the events in a temp file; an absent device and a write that fails give an error with the path; the stop at the start reaches every tone device of a temp sysfs once and logs a node that does not open.

Tests in `apps/neptron` (tier 1, simulated clock, no sleep):

- The hold fires one beep plan: `EarlyBeep` writes the whole beep to a fake sink once, and the tone file gets the three steps.
- Both devices get it, at volume 0 too: the fake sink has samples at `BEEP_PEAK_SAMPLE`.
- An absent or failing device is tolerated and logged: no tone device, a tone device that does not open, a sink that takes nothing. `finish` ends at the limit at most, with the log lines.
- No second beep while one plays: `Beeper::start` refuses at once and allows after the beep, and it refuses while the tone thread still plays after the time of the gate (a pause that the test holds on a channel, with no sleep).

Tests of the run in `apps/neptron/tests/app` (tier 2):

- The hold at power-on in the game list on a PC with volume 0: the fake sink gets the whole beep at `BEEP_PEAK_SAMPLE`, the tone file of the fake sysfs gets the three steps, and the run restarts as before.
- The same with no tone device (an empty sysfs) and with a tone device that does not open: the recovery writes `auto` and restarts as before, the sound card still beeps, and the end of the run gives the line ("the beep has no tone device (no PC speaker)", or the skipped device).
- The hold at power-on in the game list with `[video] output = "auto"`: the usual blind recovery runs with no write and no restart, and the fake sink gets exactly one whole beep, with no cue on top.

These tests prove the wiring of a run: which fire beeps, on which device, and once. They run in the game list, where the beep goes to the sink with no gain stage. The level rule in a game (after the gain and through the mute) is proved by the pipeline tests of `neptron-audio` above.

The early places in `kms::run` need the `kms` feature and a device; their parts (`EarlyBeep`, `ToneThread`) are tested above, and the bench checks the whole (section 12).

## 11. Questions and choices

| Id | Question | Default in the code | How to change |
| --- | --- | --- | --- |
| Q1 | Does a recovery whose write fails beep? | Yes: the beep says that the hold fired; the light says that the write is done | Beep in the run only after the result of the write, and before the run only for `EarlyFire` other than `Run` with a notice |
| Q2 | Is -18 dBFS right in a room? | `BEEP_PEAK_SAMPLE` 4096 | Change the constant after the bench check |
| Q3 | Does the early beep need the HDMI card of the display? | No: the display is not known before the run, and with no picture HDMI has no listener; the PC speaker covers a PC | Open the device after the display wait for the third place only |
| Q4 | Can the end of a run or a start wait for the rest of the beep? | Yes, at most 120 ms after the writes, so the player hears the whole beep before a restart | Cut the beep at the end: drop the sink and stop the thread at once |

Choices made (no question):

- The tone device is every input device with `SND_TONE`, not only the one named "PC Speaker". The image has the HDA beep device off, so today this is `pcspkr` alone.
- The console bell cannot sound: the PC kernel has no virtual terminal (`CONFIG_VT` is off), the image has no getty, and only the VT driver rings `pcspkr` for a BEL. The serial console does not.
- The early sound card uses the setting `audio.output` and its fallback chain, as the run does, so a player who chose a device hears the beep on it.
- The cue of the blind recovery of the run is not changed (section 3).

## 12. Lines for `docs/hardware-checklist.md`

- The PC speaker of the bench PC: the beep at a fire in the menu, with no display card, and before the picture.
- The level of the sound card in a room, at volume 0 and at 100, on the analog output of the bench PC and on a TV over HDMI.
- A fire before the mixer script set 0 dB: the analog output of the PC can be silent then.
- A Pi 3, 4 and 5: the sound card beep on the jack or HDMI, and one log line for no tone device.
