# Speed notices

Task T142 of release 0.2. This spec gives one rule for the notices of a game that runs slower than its rate: when a speed notice shows, over how long NEPTRON measures the speed first, and when a notice can show again.

Status: decided. The owner answered the questions of section 7 on 2026-12-11, each with the recommended option (section 8).

Why a new file: `docs/spec/pacing-audio.md` owns the pacing, the audio measure and the mute, and its subsection "The speed notices" owns the notice rule of today. This spec replaces that subsection only. The pacing and the audio rules stay in `pacing-audio.md`. Work package P4 replaces the subsection with a pointer to this file, so one rule has one place.

## 1. The notices before this spec

| Notice | Text | Source | When it shows |
| --- | --- | --- | --- |
| Speed | `This game runs at {p}% speed. This machine is too slow for it.` | `Session::slow_speed_percent` (`crates/neptron-session/src/session.rs`, line 437) | `SpeedNotices::step` (`apps/neptron/src/speed_notice.rs`, line 76): the first frame with a value; again after a frame with no value and 60 s (`SLOW_NOTICE_GAP_NS`, line 8) after the one before |
| Speed, raised scale (T141) | `This game runs at {p}% speed. Lower Internal resolution in Game options.` | The same value, with `Session::picture_scale() > 1` (`apps/neptron/src/shell/frame.rs`, line 642) | As the speed notice |
| Sound off | `Sound off: the game runs at less than half speed.` (`SOUND_OFF_TEXT`, `speed_notice.rs`, line 11) | `Session::sound_too_slow` (`session.rs`, line 453), set by `update_run_rate` (`crates/neptron-session/src/session/frame.rs`, lines 622 to 640) | Each turn of the value from false to true (`speed_notice.rs`, lines 82 to 86), with no gap and no limit |

The app calls `notice_speed` each game frame (`shell/frame.rs`, line 226). A notice in a game waits for the quick menu. The list holds 8 notices (`NOTICES_MAX`, `apps/neptron/src/shell/view.rs`, line 35), so the player sees up to 8 queued notices one after the other when the quick menu opens. Each run is one game (`apps/neptron/README.md`, "Relaunch"), so `SpeedNotices` starts new with each game (`shell/boot.rs`, line 514).

The two values come from one measure, `Speed` (`crates/neptron-session/src/speed.rs`):

- Only frames of late pacing are measured. A frame of wait pacing clears the window (`session/frame.rs`, lines 123 to 127).
- The measure is "in use" after 2 cycles in a row of at least 1.2 intervals (`SPEED_CLEAR_SLOW_*`, `speed.rs`, lines 141 to 146 and 208), with the rate over whatever the window holds at that time: 2 cycles or more (`speed.rs`, line 209).
- After such a slow run, 2 cycles in a row of at most 1.05 intervals clear the window (`speed.rs`, lines 137 to 140).
- A change of 10 % between the last 30 cycles and the older cycles keeps only the last 30 (`speed.rs`, lines 179 to 196).
- The speed notice needs a full window of 120 late frames (`session.rs`, line 438) and a speed below 98 % of the mode's run rate (`SLOW_NOTICE_PERMILLE`).
- The mute compares the same measure with the core's frame rate, not the mode's run rate (`session/frame.rs`, line 628): below 500 permille it mutes, above 520 it comes back.

## 2. Why the notices repeated on the bench PC

The bench run: a Naomi game on the PC before T145, at 44 to 56 frames a second of 60. The loss was late page flips: flips that landed one field after their blank, about 12 a second, while the core work fit in the interval.

1. **The display made the flips late, and the loop went in and out of late pacing.** Two late flips in a row of frames whose work fit put the loop in late pacing (`LATE_FLIPS_TO_ENTER`, `pacing.rs`, line 9). A hold of fitting frames brings it back to wait pacing. Each change back to wait pacing clears the window (`session/frame.rs`, line 125).
2. **A late flip gives a cycle of about two intervals.** In late pacing the next frame waits for the flip of the frame before before it presents. A flip one field late moves the end of the next present by one field.
3. **Two such cycles in a row mute the sound.** About 12 late flips in 48 frames give runs of two late cycles several times a minute. Two cycles of at least 1.2 intervals put the measure in use at once (`speed.rs`, line 208), over a window that can hold only those 2 cycles after a clear (`speed.rs`, line 138). Two cycles of exactly two intervals of a 59.95 Hz mode give 29.975 Hz, which is below half of a 60 Hz core (`session/frame.rs`, line 634, against the core rate of line 628). Any jitter above two intervals gives less than half of the mode's rate too. So the session mutes for a few frames while the game runs at 75 to 93 %.
4. **Each mute is a new notice.** Two fast cycles clear the window (`speed.rs`, line 137), the mute ends, and the next pair of late cycles mutes again. The sound notice shows at each turn to true, with no gap (`speed_notice.rs`, lines 82 to 86). This is the repeated "Sound off".
5. **The speed value is high, from another window.** The speed notice needs a full window of 120 late frames. The window is cleared at each return to wait pacing, at each turn from a slow run to fast, and cut to 30 frames at each change of 10 %. Only the calm stretches fill it. So it reads 97 % while the frames over seconds give 73 to 93 %. Its 98 % limit is 2 points from that value.
6. **The speed notice is armed again at each clear.** A window that is not full gives `None` (`session.rs`, line 438), and `None` arms the notice again (`speed_notice.rs`, lines 87 to 89). With the 60 s gap, it shows again at most each minute while the game stays in this state.
7. **They queue.** The notices wait for the quick menu, up to 8. The player opens the menu and gets "Sound off", the speed, "Sound off" again, and so on.

In short: two measures over two very different windows (2 frames for the sound, 120 calm frames for the speed), a mute bound against the core's rate where the speed uses the mode's rate, no hysteresis on the notice itself, and no limit on the sound notice. Neither value was the speed of the game over a few seconds.

Two more faults of the same rule:

- **A loss in wait pacing is never measured.** Late flips that do not come two in a row keep the loop in wait pacing. Each costs a whole field, and the window is cleared at each such frame. A game at 80 % in that state gets no notice, and its audio run rate stays at the mode's rate.
- **The value is in percent of late frames only.** It does not count the frames of wait pacing between the stays.

### 2.1 The late frames counter on a 59.95 Hz panel mode

On 2026-12-10 the `late_frames` counter counted every frame at a steady 60 frames a second on a 59.95 Hz panel mode. `Counters::late_frames` counts each core frame whose flip the loop did not wait for (`session/frame.rs`, line 423): each frame of late pacing, not each frame that was late. After two flips that the display made late, the loop learns the work of those frames and leaves late pacing only after a hold of frames whose work is 3 % below it (`pacing.rs`, `below_late_work`, `TRY_MARGIN_PERMILLE`). A core with a steady work never gets 3 % below its own work, so the loop stays in late pacing and every frame counts. This is the designed steady state of `pacing-audio.md` ("A core that the GPU makes late stays in late pacing"). It is not by itself a notice: steady late frames that fit give a speed above 98 %. It is the state in which each later late flip enters the speed measure, so it can be a source. The counter name misleads. The stats field is part of the wire format and keeps its name; the README of `neptron-session` and the log line of the pacing say what it counts (P4). The cause of the late flips on that mode needs the frame times of T145 from the bench (hardware line H3).

## 3. The rule

### 3.1 The notice measure

A new pure part of the session, `SpeedWatch` (`crates/neptron-session/src/speed_watch.rs`), measures the speed for the notices. It does not replace `Speed`: the audio run rate keeps its fast measure, because the audio must follow a change within a few frames. The notices use the slow measure only.

- It counts the core frames and the cycle of each core frame (from the end of the frame before to its end, on the session clock), in wait pacing and in late pacing. The time of a cycle above one frame at the mode's run rate is lost. When the work of the frame (from the flip it follows to the end of its first present, as the pacing counts it) was below one flip interval, the display lost that time; else the core lost it.
- It sums them in blocks of 1 s (`NOTICE_BLOCK_NS`) and keeps the last `NOTICE_WINDOW_BLOCKS` (5) blocks: 5 s. The speed is the core frames of the window over the frames that the mode's run rate gives in the same time, in permille.
- A frame that is not a steady core frame of a running game clears the window: no core run (the quick menu, the output off), a modeset, a display error, a refused mode, no mode on screen. A state load and a change of disc come from the quick menu, so its frames clear the window for them. A cycle above `NOTICE_HITCH_NS` (250 ms) is a hitch (a disc read, a shader compile) and clears the window too, so one hitch never gives a notice of a slow machine. No frame counts in the first `NOTICE_SETTLE_NS` (3 s) after a clear or the start. A speed shows only from a full window. A game slower than 4 frames a second gets no reading.
- The cause of a window is the display when the display lost more than `CAUSE_DISPLAY_ABOVE_PERMILLE` (667, 2/3) of the lost time, the core when it lost less than `CAUSE_CORE_BELOW_PERMILLE` (333, 1/3), and else the cause of the reading before (the core at the start). So a share near one half does not flip the cause from one reading to the next.
- Each reading carries the numbers of the first and the last block of its window, counted from the start of the game. A clear does not reset the count. A reading whose first block comes after the last block of another reading holds none of its frames.
- It allocates nothing after launch. Its arrays are made at launch, as the window of `Speed`.
- `Session::speed_reading() -> Option<SpeedReading>` gives `{ permille, cause, sound_off, first_block, last_block }` (`SlowCause::Core` or `SlowCause::Display`) from the last full window, updated at the end of each block, else `None`. `sound_off` is true when the audio was muted for more than half of the window.

Why 5 s: a notice must tell the speed that the player feels, not a stretch of 2 frames. 5 s holds many late flips of a display that is late about 12 times a second, so their mean is steady to about 1 point. A shorter window (2 s) shows sooner but moves by several points with each late flip; a longer one (10 s) delays the notice for a game that is slow from its first scene.

### 3.2 Hysteresis

`SpeedNotices` keeps a state, `Full` or `Slow`:

- `Full` to `Slow`: a full window below `SLOW_ENTER_PERMILLE` (950, 95 %).
- `Slow` to `Full`: a full window at or above `SLOW_LEAVE_PERMILLE` (985, 98.5 %).
- A value between them changes nothing. So a game at 96 % to 97 % neither shows a notice nor ends one. The rate change of a picture mode (the policy notice, `SPEED_ALERT_MIN_PPM`, 1 %) is a different notice and does not change.

### 3.3 When a notice shows

- **Once per cause in a game.** The first turn to `Slow` shows a notice with the speed and the cause. A later turn to `Slow` with the same cause shows nothing.
- **Again only when clearly worse, and settled.** In `Slow`, a new notice shows only from a reading whose first block comes after the last block of the last notice: its whole window is after that notice. Then it shows when the speed is `WORSE_STEP_PERMILLE` (150, 15 points) or more below the speed of the last notice, or when `sound_off` is true and no notice told the sound yet. So a notice shows a settled value, not one from the middle of a change, and one change of speed cannot spend the limit. A notice that told the sound is off is not shown again for the sound.
- **At most `SPEED_NOTICES_MAX` (3) in a game.** After them the player gets no more.
- **One notice of each cause waits, not many.** When the speed notice of a cause still waits for the quick menu (the player has not seen it), a new notice of that cause replaces its text in place. It does not add a second one. It keeps the sound sentence of the notice it replaces. A notice of the other cause is a notice of its own, and the waiting notice of the first cause stays: each text names one cause and stays true. The log gets each text.
- **The value** is the speed of the window, rounded down to a whole percent.
- **The sound** is no separate notice. A reading with `sound_off` adds the sound sentence to the speed notice (3.4). The mute itself keeps its rule of `pacing-audio.md`, with one change (3.5).

### 3.4 Texts

| Case | Text | Characters (2 digits) |
| --- | --- | --- |
| Core, native scale | `This game runs at {p}% speed. This machine is too slow for it.` (approved by the owner on 2026-11-19) | 61 |
| Core, raised scale (T141) | `This game runs at {p}% speed. Lower Internal resolution in Game options.` | 71 |
| Display | `This game runs at {p}% speed. The display shows its frames late.` (new, Q2) | 63 |
| Any of the above with the sound off | the text, then ` The sound is off below half speed.` (Q3) | 96 to 106 |

The fit: a notice in a game is a dialog message. It wraps at `dialog_chars`, 35 characters in landscape and 34 in portrait, at most 14 and 20 lines (`docs/spec/ui-layout.md`, section 2). The limit of a speed notice is 140 characters, 5 lines in either form. The longest text (106 characters, the raised scale with the sound off, at 2 digits; 107 at 100 %) takes 4 lines. Each new text gets the fit check of the scene list: no last line of one short word.

### 3.5 The mute

The mute stays a rule of the audio, in `pacing-audio.md`. One change, decided by the owner, so that a late flip of the display cannot mute the sound: the mute needs the measure of `Speed` over at least `SOUND_MUTE_MIN_FRAMES` (30) cycles, or a run of `SOUND_MUTE_CLEAR_FRAMES` (8) cycles in a row that are each clearly below half speed. A cycle is clearly below half speed when it is at least `SOUND_MUTE_CLEAR_PERMILLE` (2100 permille, 2.1 frame times) of the frame time at the core's rate. A late flip of the display gives a cycle of exactly two flip intervals: two frame times on a mode at the core's rate, and 2.002 frame times on a 59.95 Hz mode under a 60 Hz core. It never counts. A core that is below half speed from its first late frame gives the run at once and mutes after 8 frames, before its audio queue runs dry many times. The sound comes back as today: above `SOUND_RESUME_PERMILLE` (520) of the core's rate, or when the measure stops. The pipeline bound (half the core's rate, `AudioError::RunRatio`) does not change, so the mute stays against the core's rate.

## 4. Alternatives

- **Keep the two notices and add a gap to the sound notice.** Small. It keeps two measures that disagree (half speed and 97 % for one state), so the texts still contradict each other.
- **Use the fast measure with a longer gap.** It hides the repeat and keeps the false value: a pair of late frames is not the speed of the game.
- **Show the speed live (a counter on screen) in place of a notice.** Tells the truth all the time. It is a new overlay and a new setting, outside this task.
- **Show no notice for a display cause, only a log line.** The player cannot act on it. But the game is slow and the sound may be low, and the player should know it is not the game. Q2 asks the owner.
- **One notice per game, never again.** Simplest. A game that is at 90 % in its menu and at 40 % in a later scene then tells 90 % only. The "clearly worse" rule covers it with at most 3 notices.

## 5. Work packages

| WP | What | Owns | Tests and scenes | Gate |
| --- | --- | --- | --- | --- |
| P1 | `SpeedWatch` (3.1): the blocks, the window, the clears, the cause split, `Session::speed_reading`; the mute rule (3.5); `Session::slow_speed_percent` and `SLOW_NOTICE_PERMILLE` removed | `crates/neptron-session` | Unit tests of `SpeedWatch` (`speed_watch.rs`): a steady core at 90 % reads 900 permille within 1; one frame in four a field late with work that fits reads 800 and the display; a small share of the display names the core; a share near one half keeps the cause, in both directions; a hitch clears the window and the next reading starts after it; a cycle at the hitch limit counts; the numbers of the blocks; a mute for most of the window and a short one; no reading before the settle and a full window; a clear; a change shows within the window. Unit tests of the mute (`speed.rs`): cycles of 2.0 and 1.1 intervals in turn mute only after 30; 8 cycles of 2.0 or 2.099 frame times do not mute, 8 of 2.1 do, 7 do not, a run cut by one cycle does not. Session tests on the fake display (`tests/integration/speed_watch.rs`, `slow_notice.rs`, `speed.rs`): the bench pattern (`DisplayOptions::late_flips`, one flip in four late by one blank) reads the true speed within 15 permille at the frame that closed the last block, below 950, with the display as cause and the sound on; the same pattern on the `ntsc` preset (59.94 Hz under a 60 Hz core) never mutes in 3 600 frames, which fails with the rule before this task; the quick menu, a modeset, a display error and a refused mode clear the window, and the next reading comes after the settle and a full window; a late flip in ten frames in wait pacing reads 909 within 10; cores of a fixed cost from 0.9 to 2.5 intervals read `1000 / x` within 10, with the sound off only below half speed; a jitter around one interval reads at least 960 and a single long frame at least 985; blanks at 59.95 Hz under a 60 Hz mode read full speed | T1 |
| P2 | `SpeedNotices` (3.2, 3.3) and the texts (3.4) in `speed_notice.rs`; the replace in place of a waiting notice in `shell/frame.rs` (`notice_speed`) | `apps/neptron` | Unit tests: the limits at 949 and 950 permille; no flip between 95 % and 98.5 %; once per cause; worse by 15 points (149 and 150); only a settled reading shows again; the sound sentence once; one notice for a game with no sound; at most 3; the scenes of Killer Instinct (100 % to 45 % through 89, 78, 67 with the sound off, 56 and 45) give 89, 67 with the sound and 45 that keeps the sound sentence while it waits, and 45 with no sound sentence when the player read the notice before; the sound sentence stays with its cause; each text and the 140 character limit. Tier 2 (`tests/app/audio.rs`), counting the speed notice lines of the log: `a_slow_game_tells_its_speed_and_its_sound_off` gives one line with the sound sentence; `a_waiting_speed_notice_takes_the_new_speed` leaves one speed notice in the list with the settled speed of the slower scene (31 to 34 %) and the sound sentence, and the log has the two texts; `late_flips_of_the_display_give_one_notice` gives one line that names the display over 2 minutes of the simulated clock | T2 |
| P3 | Scenes of the longest texts | `crates/neptron-ui` | `screens/notice-slow-speed-sound-off` (106 characters) and `screens/notice-display-late`, in landscape and portrait, with goldens that the orchestrator makes and checks at the build step; the fit check; the scene of T141 stays | T1 |
| P4 | Docs: `pacing-audio.md` "The speed notices" becomes a pointer to this file, and its mute and tests follow 3.5; the README of `neptron-session` (what `late_frames` counts, the speed reading); the README of `apps/neptron`. The hardware lines of section 6 and the line of `docs/hardware-checklist.md` that names `Session::slow_speed_percent` are for the orchestrator: the task does not own the file | `docs/spec`, `crates/neptron-session`, `apps/neptron` | none | T0 |

No new crate, no new dependency, no change to a dependency rule. `Session::slow_speed_percent` is replaced by `Session::speed_reading`; the app was its only caller. The stats reply does not change.

## 6. Hardware lines

- H1 `needs-hardware`. Bench PC, a Naomi game in a heavy scene at a raised scale. Expect: at most one speed notice in 5 minutes, its value within 3 points of the frames a second of `neptronctl stats` over the same 5 s, no "Sound off" above half speed.
- H2 `needs-hardware`. Raspberry Pi 3, Killer Instinct on FinalBurn Neo in its heavy scene. Expect: one notice with the sound sentence; the sound comes back when the scene ends, with no second notice.
- H3 `needs-hardware`. PC, a 59.95 Hz panel mode, a 60 Hz game. Expect: no speed notice. Record the frame times line at the end of the game (`late_gaps`, `commit_to_flip`) and whether `late_frames` grows with every frame.

## 7. Questions for the owner

Each question has options. The recommendation is marked.

**Q1. How long the speed is measured, and the limits.**
- (a) 5 s window, notice below 95 %, ends at 98.5 %. Recommended: a 95 % game is a clear loss, and 3.5 points of gap stop the flip at a value near the limit.
- (b) 3 s window, below 97 %, ends at 99 %. Sooner and finer, with more notices near the limit.
- (c) 10 s window, below 90 %. Only clear losses, later.

**Q2. The text when the display, not the game, makes the frames late.**
- (a) `This game runs at {p}% speed. The display shows its frames late.` Recommended: true, and the player knows the cause is not the machine's power.
- (b) The text of a slow machine for every cause. Simple, and not true for this case.
- (c) No notice for this cause, a log line only.

**Q3. What the player sees when the sound is off.**
- (a) No separate notice. The speed notice adds `The sound is off below half speed.` once. Recommended: one notice for one state.
- (b) A separate notice `Sound off: the game runs at less than half speed.`, at most once in a game.
- (c) As today: a notice at each turn of the sound to off.

When the sound comes back:
- (a) Above 52 % of the core's rate, measured over 30 frames or more, with no notice. Recommended (the rule of today, with the 30 frames).
- (b) The same, with a notice `The sound is back.`.

**Q4. When a notice shows again in the same game.**
- (a) Once per cause; again only when the speed is 15 points lower or the sound turns off; at most 3 in a game. Recommended.
- (b) Once per game, never again.
- (c) Once per cause, and again after each 5 minutes of a slow state.

**Q5. A notice that waits for the quick menu while a new one comes.**
- (a) The new text replaces the waiting one: the player sees one speed notice, with the last value. Recommended.
- (b) Both wait; the player sees each.

## 8. The owner's answers (2026-12-11)

- Q1 (a): a 5 s window; a game is slow below 95 % and no longer slow at 98.5 %.
- Q2 (a): the text of the display cause, `This game runs at {p}% speed. The display shows its frames late.`
- Q3 (a): no separate notice for the sound; the speed notice adds `The sound is off below half speed.` once.
- Q3b (a): the sound comes back above 52 % of the core's rate, with no notice.
- Q4 (a): once per cause; again only when 15 points worse or when the sound turns off; at most 3 in a game.
- Q5 (a): a new text replaces the text of the speed notice that still waits for the quick menu.
- The mute (2026-12-11): the sound turns off after 30 slow cycles in the window, or at once after 8 cycles in a row that are each clearly below half speed: at least 2.1 frame times of the core's rate. A late flip of the display, a cycle of exactly two flip intervals, also on a 59.95 Hz mode under a 60 Hz core, never counts.
