# Speed notices

Task T142 of release 0.2. This spec gives one rule for the notices of a game that runs slower than its rate: when a speed notice shows, over how long NEPTRON measures the speed first, and when a notice can show again.

Status: design. The owner answers the questions of section 7 before any product code (rule 20).

Why a new file: `docs/spec/pacing-audio.md` owns the pacing, the audio measure and the mute, and its subsection "The speed notices" owns the notice rule of today. This spec replaces that subsection only. The pacing and the audio rules stay in `pacing-audio.md`. Work package P4 replaces the subsection with a pointer to this file, so one rule has one place.

## 1. The notices of today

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

- It counts the core frames and the session time of each core frame, in wait pacing and in late pacing. For a core frame it also counts the fields lost and their cause: a late flip of a frame whose work fit is a loss of the display (`Counters::late_flips`); a frame whose work was above the interval is a loss of the core.
- It sums them in blocks of 1 s (`NOTICE_BLOCK_NS`) and keeps the last `NOTICE_WINDOW_BLOCKS` (5) blocks: 5 s. The speed is the core frames of the window over the frames that the mode's run rate gives in the same time, in permille.
- A frame with no core run (the quick menu, the output off), a modeset, a state load, a disc change, a refused mode and the first `NOTICE_SETTLE_NS` (3 s) after the start of a game, a modeset or a return from the quick menu clear the window. A speed shows only from a full window.
- The cause of a window is the display when its display losses are more than half of its lost fields, else the core.
- It allocates nothing after launch. Its arrays are made at launch, as the window of `Speed`.
- `Session::speed_watch() -> Option<SpeedReading>` gives `{ permille, cause, sound_off }` when the window is full, else `None`. `sound_off` is true when the audio was muted for more than half of the window.

Why 5 s: a notice must tell the speed that the player feels, not a stretch of 2 frames. 5 s holds many late flips of a display that is late about 12 times a second, so their mean is steady to about 1 point. A shorter window (2 s) shows sooner but moves by several points with each late flip; a longer one (10 s) delays the notice for a game that is slow from its first scene.

### 3.2 Hysteresis

`SpeedNotices` keeps a state, `Full` or `Slow`:

- `Full` to `Slow`: a full window below `SLOW_ENTER_PERMILLE` (950, 95 %).
- `Slow` to `Full`: a full window at or above `SLOW_LEAVE_PERMILLE` (985, 98.5 %).
- A value between them changes nothing. So a game at 96 % to 97 % neither shows a notice nor ends one. The rate change of a picture mode (the policy notice, `SPEED_ALERT_MIN_PPM`, 1 %) is a different notice and does not change.

### 3.3 When a notice shows

- **Once per cause in a game.** The first turn to `Slow` shows a notice with the speed and the cause. A later turn to `Slow` with the same cause shows nothing.
- **Again only when clearly worse.** In `Slow`, a new notice shows when the speed is `WORSE_STEP_PERMILLE` (150, 15 points) or more below the speed of the last notice for a full window, or when `sound_off` turns true and the last notice did not say so. A notice that tells the sound is off is not shown again for the sound.
- **At most `SPEED_NOTICES_MAX` (3) in a game.** After them the log keeps a line for each change of state; the player gets no more.
- **One notice waits, not many.** When a speed notice of this game still waits for the quick menu (the player has not seen it), a new speed notice replaces its text in place. It does not add a second one. The log gets each.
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

The mute stays a rule of the audio, in `pacing-audio.md`. One change, so a pair of late frames cannot mute the sound: the mute needs the measure of `Speed` over at least `SPEED_RECENT_FRAMES` (30) cycles. A clearly slow core (a run of cycles of 2.4 intervals, the tier 2 test) still mutes within 0.5 s. The sound comes back as today: above `SOUND_RESUME_PERMILLE` (520) of the core's rate, or when the measure stops. The pipeline bound (half the core's rate, `AudioError::RunRatio`) does not change, so the mute stays against the core's rate.

## 4. Alternatives

- **Keep the two notices and add a gap to the sound notice.** Small. It keeps two measures that disagree (half speed and 97 % for one state), so the texts still contradict each other.
- **Use the fast measure with a longer gap.** It hides the repeat and keeps the false value: a pair of late frames is not the speed of the game.
- **Show the speed live (a counter on screen) in place of a notice.** Tells the truth all the time. It is a new overlay and a new setting, outside this task.
- **Show no notice for a display cause, only a log line.** The player cannot act on it. But the game is slow and the sound may be low, and the player should know it is not the game. Q2 asks the owner.
- **One notice per game, never again.** Simplest. A game that is at 90 % in its menu and at 40 % in a later scene then tells 90 % only. The "clearly worse" rule covers it with at most 3 notices.

## 5. Work packages

| WP | What | Owns | Tests and scenes | Gate |
| --- | --- | --- | --- | --- |
| P1 | `SpeedWatch` (3.1): the blocks, the window, the clears, the cause split, `Session::speed_watch`; the mute needs 30 cycles (3.5) | `crates/neptron-session` | Unit tests of `SpeedWatch`: a steady core at 90 % reads 900 permille within 1; late flips at random at 12 a second read the true frames over the window within 1 point and give cause display; a core over the interval gives cause core; each clear; no speed before the window is full. Session tests on the fake display: the bench pattern (`DisplayOptions::gpu_ns` with late flips at about 12 a second) gives no mute and one steady reading; a 40 ms core mutes within 0.5 s; a 60 Hz core on a 59.95 Hz mode gives no `Slow` reading; a loss in wait pacing is measured | T1 |
| P2 | `SpeedNotices` (3.2, 3.3), the texts (3.4), the replace in place of an unseen notice in `shell/view.rs` | `apps/neptron` | Unit tests: the hysteresis at 949, 950, 984 and 985 permille; once per cause; worse by 15 points; the sound sentence once; at most 3; each text and its length. Tier 2: `a_slow_game_tells_its_speed_and_its_sound_off` becomes one notice with the sound sentence; a new test with late flips at 12 a second for 5 minutes of the simulated clock gives at most one notice; a game that turns between 94 % and 96 % gives one notice; the replace in place leaves one speed notice in the list | T2 |
| P3 | Scenes of the longest texts | `crates/neptron-ui` | `screens/notice-slow-speed-sound-off` (106 characters) and `screens/notice-display-late`, in landscape and portrait, with goldens; the fit check; the scene of T141 stays | T1 |
| P4 | Docs: `pacing-audio.md` "The speed notices" becomes a pointer to this file; the README of `neptron-session` (what `late_frames` counts, `SpeedWatch`); the README of `apps/neptron`; the hardware lines | `docs/spec`, `crates/neptron-session`, `apps/neptron`, `docs/hardware-checklist.md` (orchestrator) | none | T0 |

No new crate, no new dependency, no change to a dependency rule. `Session::slow_speed_percent` is replaced by `Session::speed_watch`; the app is its only caller. The stats reply does not change.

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
