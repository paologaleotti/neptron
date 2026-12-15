# The display guard: when it asks, when it reverts, what it keeps

This spec settles OP-105 and OP-076. `docs/spec/tube-choice.md` (T152, ADR 0037) changes the safe default of a display with no usable EDID and no chosen Screen type: it is no signal, not `generic_15`. Where this spec says `generic_15` for such a display, that spec wins. It describes when the guard opens the keep or revert dialog, how a boot counts as failed, what the record keeps, and which notices the user sees. ADR 0013 records the changes to the safety rules (rows 4 and 5 of `docs/definition/05-crt-safety-model.md`, and the flat panel first-boot rule). `docs/flows/03-guard.md` describes the guard as built.

## Facts that drive the design

- The validator is the only gate for signal safety. Every mode that the guard causes is a winner that the validator accepted for the current monitor profile and caps (`neptron_safety::validate`, `ValidatedMode`). The dialog adds one thing: a person checks that the profile matches the real monitor. A wrong preset (for example `pc_31_120` on a 15 kHz tube) passes the validator.
- On a Raspberry Pi 3 with a composite TV, the safe default is `tv_ntsc`, and `display.tv = auto` also gives `tv_ntsc`. The first boot opened a prompt for the safe default itself, and its timeout "reverted" to the same mode with a notice.
- A return from a game to the game list called `Guard::boot`, so each return opened the boot prompt again until the user pressed Keep.
- The record held one place. A boot at another place (a monitor that is off at boot, the composite fallback of a Pi) erased the confirmation of the first place.
- A safe state never made a boot good. On a TV that nobody kept, each power cut added one failed boot, and the third power-on was sticky safe mode.
- The picture on screen in safe mode could not be kept: a `propose` of the active configuration wrote it with no prompt.
- The dialog ignored Left and Right until it saw 60 frames with no direction. A quick "Right, then Accept" was a Revert. The app (`Navigator::hold_back`) drops key repeats and keys held when the dialog opens, so the UI needs no such rule.

## Rules

1. Signal safety stays with the validator. The guard never sends a mode that the validator did not accept. The hard rails do not change.
2. Each boot classifies the display at its place as Trusted, Confirmed or Unknown. A place is the pair (connector name, monitor identity). The monitor identity is `edid-` and the FNV-1a 64 hash of the EDID in 16 hex digits, or `none` with no EDID (`Detected::identity`). The `DPI` connector of a GPIO video board gives no EDID, so its identity is `dpi-<board>-<answer>`, for example `dpi-vga666-15khz` (`RunVideo::place_identity`, given to `Detected::with_place`). The boot, the blind recovery and the display watch (`ReplugFilter::for_place`) take this identity, so each monitor answer is its own place: the last known good of one answer is never looked up after the answer changes, and the entry of the old answer stays in the record. No read of the `DPI` connector is another monitor.
3. At boot the guard applies the wanted configuration with no prompt when one of these holds:
   - its monitor is the monitor of the safe default;
   - its monitor is trusted (see "Trust");
   - its monitor is the last known good of this place.

   Otherwise it opens the boot prompt. The boot prompt reverts to the last known good monitor with the wanted settings, or else to the safe default.
4. A user change of the output, the monitor profile or the TV standard opens the dialog. The window is 15 s (`CONFIRM_WINDOW_NS`), counted from the first settled frame of the change. Until that frame, the deadline is the time of the change plus 15 s. A chain of changes with no Keep ends at the latest 30 s after the first (`PENDING_LIMIT_NS`). The default action is Revert. The focus starts on Revert, and a fresh press of Right moves it at once.
5. A change of the picture mode, the refresh rate or the picture shape applies with no prompt when the guard is in `Confirmed` (the monitor is trusted, confirmed or the safe default). In a pending change or in safe mode it follows rule 4.
6. A run that follows a relaunch file (into a game, or back to the game list) calls `Guard::continue_boot`. It never prompts and never counts a boot. A wanted monitor that is not known starts on the revert target with no event. One case proposes a change at the start of a game run, after `continue_boot`: the first 60 Hz game on a PAL TV (`docs/spec/raspberry-pi.md`, "60 Hz games on a PAL TV"). It opens the dialog of rule 4 over the game; its revert writes `display.tv_60hz_games = "50hz"` and shows its own notice in place of the notice of rule 8.
7. A revert whose target equals the configuration on the engine changes nothing that the user can see. It shows no notice.
8. Notices:
   - `Timeout`: "Display change undone: not kept in time."
   - `Declined`: "Display change undone."
   - `NoPicture`: "Display change undone: no picture."
   - `ClockWentBack`: "Display change undone: the clock went back."
   - `Superseded`: no notice.
   - The safe-mode notice of a start (`FailedBoots`, `Recovery`) shows once per power cycle. A blind recovery hold during a run always shows its notice and plays its tone.
9. A failed boot is a new boot that ended with no clean exit before its first settled picture held for 3 s (`GOOD_BOOT_PICTURE_NS`). Each new boot sets the run marker (`run_open`). A settled picture for 3 s in `Confirmed` or in a safe state clears it. A clean exit clears it. A new boot that finds the marker set counts one failed boot. After 2 failed boots in a row (`SAFE_MODE_FAILED_BOOTS`) the boot starts in `Safe(FailedBoots)`.
10. Safe mode ends when the user keeps a configuration: a change kept in the dialog, the picture on screen kept with the row "Keep this picture", or the row "Try my settings again" after `FailedBoots`. The blind recovery does not change.
11. The record keeps one last known good per place. A boot at another place never deletes the last known good of a different place.
12. Another monitor during a run: the run reads the display again at once and continues as at a start that never prompts (rule 6). See "Another display during a run" (OP-133, point 1).
13. A frontend that hangs while a change waits for a Keep: the launcher stops it after the deadline and starts it again on the revert target. It is not a failed boot. See "A frontend that hangs with the dialog open" (OP-133, point 2).
14. The validator accepts a CRT mode only when its sync polarities are those of a range of the profile that accepts the mode. See "Sync polarity" (OP-133, point 4).
15. A named preset with no range under 19 kHz on a display with no usable EDID has no signal as its safe default, with the recovery tone. Its boot prompt opens at every boot until the user keeps it, also in safe mode, and the blind recovery opens it again. See "No signal for a fixed-frequency preset" (OP-133, point 3, ADR 0027).

Rule 12 of the analysis (the import of `neptron.toml`) is out of scope (D9).

## Trust

A display is trusted at boot by its class. The function is `Detected::trusts(setting)` in `apps/neptron/src/display.rs`, where `setting` is the value of `display.monitor`.

- A TV output: the connector has the `TV mode` property (`Detected::is_tv`). Every TV profile has fixed timings from a table, and the validator accepts only those modes. A boot on a TV never prompts, whatever `display.tv` holds. A user change of the TV standard still opens the dialog (rule 4).
- A trusted flat panel: all of these hold.
  - The output kind of the driven connector is `OutputKind::Digital`. `display_class` gives it only for a digital connector kind with no analog subconnector (`VGA`, `DVI-A`) and an EDID with a digital input and no analog listing.
  - The driven connector itself reports the EDID (`Detected::edid_hash` is set), the EDID parses with a good checksum on every block, and its profile is a flat panel (`Detected::auto_is_panel`).
  - `display.monitor` is `auto` or `flat`.
- Any other display is not trusted: no EDID; an analog connector or subconnector; a CRT EDID; a named preset, also on a trusted panel. A CRT EDID with `auto` needs no trust: its profile is the safe default.

A trusted flat panel is also the safe default of the run, in its native mode as fitted to the caps. So a revert, safe mode and the blind recovery on such a display give the panel mode. The boot decides the safe default from the setting at boot. The app decides it again, and gives it to the guard (`Guard::set_safe`), in two cases:

- After a kept change (a Keep in the dialog, or "Keep this picture"): from the detection of the run and the stored `display.monitor`. It reads no file. So a monitor preset kept in the run bounds the safe default of a later safe state of the same run, as it bounds that of the next boot.
- At another display during the run (see "Another display during a run"), from the detection that the display watch read.
- At the blind recovery, before the safe default goes to the engine. The display watch can miss another monitor (see "What the watch cannot see"), so another monitor can be on the connector. The recovery asks the display watch for a forced probe of the driven connector and a read after it (see "The probe at the blind recovery"), so a stale `edid` file does not give the safe default of the monitor before. When the watch gives no read in time, the recovery reads the display from sysfs on the frame thread: one small read, only in this rare action that the user holds for 5 s. A read that fails drops the EDID of the detection: the monitor can have changed, so the safe default is that of a display with no EDID (no signal with no chosen Screen type, `docs/spec/tube-choice.md`; or the bound of a named preset). The identity of the place stays, and the log says that the read failed.

A named preset on a panel tells the frontend that a CRT can be behind an adapter, so its safe default stays the 15 kHz safe start, or no signal for a preset with no range under 19 kHz (rule 15). On every other display the safe default does not change: the CRT EDID profile (no signal on a converter path), or no signal with no usable EDID (`docs/spec/tube-choice.md`), or the TV profile of NTSC (or of the first standard the output offers).

## A named preset bounds the safe default

A named preset (`display.monitor` is not `auto` or `flat`) says which monitor is on the wire. The EDID can come from another device: an EDID dongle, a VGA KVM, or a splitter whose DDC comes from a PC monitor on its other port. So a 15 kHz CRT can show an analog EDID of 30 to 70 kHz. A 31 kHz signal can harm such a tube. A 15 kHz signal on a PC monitor gives no picture and harms nothing. Harm ranks above no picture.

The rule: every mode of the safe default is a mode of the named CRT preset. `Detected::safe` decides it in `apps/neptron/src/display/bound.rs`. "Inside" compares the line rates, the field rates and the line counts (progressive and interlaced), range by range: a preset with several ranges is inside when each of its ranges lies inside one range of the other profile.

| Named preset P and analog EDID E | Safe default | Boot prompt for P |
| --- | --- | --- |
| E inside P | the ranges of E, each with the sync polarities of the range of P that holds it, and the pixel clock limit of E. Its id is `<P>@<E id>` | yes; its revert writes P's id, never `auto` |
| P inside E | the ranges of P, with the pixel clock limit of E. Its id is `<P>@<E id>` | yes; its revert writes P's id |
| P and E have a part in common | P cut to E: the common line rates, field rates and line counts of each pair of ranges, the porches, sync and polarities of P, the pixel clock limit of E. Its id is `<P>@<E id>` | yes; its revert writes P's id |
| No part in common, a panel EDID, or no EDID | `generic_15` when it lies inside P; else the ranges of P under 19 kHz (the 15 kHz class of the hard rails), with the id `<P>@15khz`, or P itself when all its ranges are under 19 kHz; else no signal, with the id `<P>@no_signal` (P has no range under 19 kHz) | yes, unless the safe default is P itself; with no signal, at every boot until kept, also in safe mode |

The mark `@` is reserved: no preset file may hold it in its id (`PresetError::Reserved`). A revert to a safe default made from P writes P's id to `display.monitor` (`Detected::monitor_setting`), never `auto` and never an id that no preset has. So while a preset is named, a new EDID (a KVM, a dongle, another monitor) gives a new safe default inside the preset, never the unbounded EDID profile. The guard record keeps such a profile by its id, and `Detected::rebuild` makes it again only from the EDID detected now: another EDID drops the entry, and it never comes back wider than the preset and that EDID.

Examples with the shipped presets:

| Named preset | EDID 30 to 71 kHz, 50 to 160 Hz | No EDID |
| --- | --- | --- |
| `arcade_15`, `generic_15` | `generic_15` | `generic_15` |
| `arcade_25` | no signal (no part in common) | no signal |
| `pc_31_120`, `pc_70_120` | the ranges of the preset (inside the EDID), with the pixel clock limit of the EDID | no signal |
| `arcade_31` | its 31 kHz range with field rates from 50 Hz | no signal |
| `arcade_15_31` | its 31 kHz range | `generic_15` |
| `pstar` | its 31.5 to 31.6 kHz range | its two ranges under 19 kHz |
| `ntsc`, `pal` | the preset itself | the preset itself |
| `d9200` on an EDID of 31 to 38 kHz | its ranges 31 to 32 kHz and 37 to 38 kHz, no mode from 32 to 37 kHz | `generic_15` |

With `auto` or `flat` the rules of "Trust" apply as before: the CRT EDID profile is the safe default. A name that no preset has gives no bound: the EDID profile, as with `auto`, or no signal with no usable EDID (`docs/spec/tube-choice.md`). A named preset with no CRT range (a custom panel or TV profile) bounds no line rate: the safe default is `generic_15`.

So the revert target of a boot prompt, safe mode, the blind recovery and the next boots stay inside the named preset:

- An unanswered boot prompt for `arcade_15` on a display with a PC-range analog EDID reverts to `generic_15`, and the global settings name `generic_15`, never `auto`. The next boot starts on `generic_15` with no prompt, because it is the safe default.
- An unanswered boot prompt for `arcade_31` or `pc_31_120` with no EDID reverts to no signal, and the global settings keep the preset. The next boot opens the boot prompt again.
- `generic_15` named on such a display is its own safe default, so it opens no boot prompt. `pc_31_120` on a PC CRT whose EDID holds it opens the boot prompt, and its revert keeps its ranges with the pixel clock limit of the EDID.
- `Safe(FailedBoots)`, `Safe(Recovery)` and the blind recovery give the same safe default.
- A GPIO video board names its preset: on its `DPI` connector the named setting of every guard path is the screen type inside the class of its monitor answer (`RunVideo::screen_type`), the default preset of the answer or the `display.monitor` preset when it is inside the class, never `auto`. `Detected::usable_last_known_good`, `Detected::safe`, `Detected::trusts` and the setting that a revert writes all take it. So a last known good of the other class is dropped even when it is at the place of the answer (a hand edit or a fault of the record), the safe default is inside the class (no signal for `31khz`, as the connector gives no EDID; `generic_15` for `15khz`), and the connector is never trusted. The place keeps the entries of the answers apart; the bound is the second wall. The blind recovery of a board run takes the output back to HDMI and restarts (`docs/spec/video-output.md` 5.5), so `Safe(Recovery)` reaches a `DPI` place only at a boot whose record is in safe mode.
- While a preset is named, the guard uses a last known good of the place only when it lies inside the preset, with the same "inside" (`Detected::usable_last_known_good`): the preset itself or a safe default made from it. A monitor kept there before under another setting (for example `generic_15` before `pc_31_120` was named) is not used: not as the revert target of the boot prompt, not at a relaunch or at the start after a hung prompt, and not for another monitor during a run. The safe default of the preset takes its place, and a revert to no signal writes no setting. The record keeps the entry of the place.

The validator does not change. The rule only chooses which monitor profile the validator gets for a fallback.

## No signal for a fixed-frequency preset

Owner decision of 2026-12-03 (OP-133, point 3, ADR 0027): a lower line rate can overload the line stage of a fixed-frequency chassis, so a named preset with no range under 19 kHz never falls back to 15 kHz. With no usable EDID its safe default is no signal.

### When

- `display.monitor` names a preset whose every range is at 19 kHz or more (the PC presets `pc_31_120` and `pc_70_120`, the arcade presets `arcade_25` and `arcade_31`, and every other such preset), and
- the display gives no usable EDID: no EDID, a panel EDID, or an analog EDID with no part in common with the preset.

A preset with a range under 19 kHz keeps the rule of the table above. `auto` and `flat` with no EDID give no signal too (`docs/spec/tube-choice.md`, ADR 0037). An analog EDID with a part in common with the preset always gives a picture: the owner's 31 kHz monitor has an EDID inside `pc_31_120`, so its safe default is the ranges of its EDID, never no signal. A TV output keeps its TV profile.

### What the wire carries

The safe default is a CRT profile with no range (`Monitor::no_signal`), with the id `<P>@no_signal`. It goes to the engine through `Guard` and `DisplayConfig::apply_to`, as every other configuration, so there is one display path:

- The validator accepts no mode for a profile with no range (`Rejection::LineRate` with the limits 0 and 0), so no `ValidatedMode` exists, and no mode reaches the hard rails or the backend.
- With no valid mode the engine turns the output off with `Display::blank` (ADR 0007). A mode on the wire that the new profile refuses leaves the wire at the next present. With a monitor that takes no mode and no mode of the engine on the wire (the start of a run, when the console mode of the kernel can still be on it), the engine blanks too, once. The KMS backend detaches the connector and turns the CRTC off: no sync, no picture. A fixed chassis free-runs near its own rate.
- A failed blank is tried again, up to `MODESET_ATTEMPTS`, as before.

### What the user hears and sees

- Each time an event of the guard puts no signal on the engine (a revert to it, a safe state on it, the end of the blind recovery prompt), the app plays the tone of the blind recovery (880 Hz, 200 ms). The blind recovery hold plays it too, when its prompt opens. A relaunch that starts on no signal has no event and plays no tone. The notice of the state is in the snapshot as usual; nobody can see it.
- The monitor shows its own no-signal state: a black screen, a power-save light, or "no signal".

### How the run works with no picture

- The frame loop runs as with a picture. A present with no mode fails, so the frame waits `UNPACED_FRAME_NS` on the clock instead of a flip. The input, the hotkeys and the blind recovery work. The settings files and the record are written as usual.
- Keep needs a settled picture (`ConfirmError::NoPicture`), so nothing can be kept while there is no signal. "Keep this picture" is refused too.
- A relaunch (rule 6) and another monitor during the run never prompt: in this state they give no signal.

### The way back: the boot prompt at every boot

- Every new boot opens the boot prompt for the preset while the preset is not the last known good of the place, as for any monitor that is not known. Its revert target is the last known good of the place when it lies inside the preset, or else no signal. It writes no setting: the settings keep the preset, so the next boot asks again.
- In safe mode (`FailedBoots` or `Recovery`) a new boot with this safe default opens the boot prompt for the preset too, also when the preset is the last known good. Its revert target is the safe state of the record, on no signal. The record stays in safe mode until a Keep.
- The blind recovery in this state opens the prompt for the preset of the settings, not the safe default: the record goes to safe mode (as for any recovery), the tone plays, and the preset waits for a Keep for 15 s from its first settled frame. With no Keep it reverts to `Safe(Recovery)` on no signal, with the tone again.
- A Keep in the prompt makes the preset the last known good of the place, ends safe mode and clears the failed boots (`Guard::confirm`). The next boots know the preset and open no prompt.

So a right preset gets its picture for at least 15 s at each boot and at each recovery, and the user can keep it. A wrong preset (for example `arcade_31` on a 15 kHz tube) gets at most 30 s per boot, as any boot prompt, and no signal after.

### Advice for a fixed-frequency monitor

The owner of a fixed-frequency monitor (a 25 or 31 kHz arcade monitor, or an old fixed-frequency VGA monitor) names its preset in `neptron.toml` (`display.monitor`), for example `arcade_31` or `pc_31_120`, and keeps it at the first boot. A monitor with no EDID and no named preset gets no signal until its Screen type is set (`docs/spec/tube-choice.md`). A sync-protecting adapter is still advised, as the safety model says for the PC boot screen.

## States

| State | Event | Next | Notice |
| --- | --- | --- | --- |
| Boot | the record is in safe mode, or 2 failed boots | `Safe(FailedBoots)` or `Safe(Recovery)` | once per power cycle |
| Boot | the record is in safe mode, or 2 failed boots, and the safe default is no signal | `Pending` (boot prompt for the preset); its revert target is the safe state on no signal | dialog |
| Boot | wanted monitor is the safe default, trusted, or the last known good here | `Confirmed` | none |
| Boot | otherwise | `Pending` (boot prompt) | dialog |
| Relaunch | any | as Boot, but never `Pending`: the last known good with the wanted settings, or the safe default | none |
| `Confirmed` or `Safe` | user change of profile, output or standard | `Pending` | dialog |
| `Confirmed` | style, refresh or TV width change | `Confirmed` (`follow_settings`) | none |
| `Safe` or `Pending` | style, refresh or TV width change | `Pending` | dialog |
| `Pending` | Keep, with a settled picture before the deadline | `Confirmed`. Last known good here = the monitor. Failed boots 0. Safe mode off | none |
| `Pending` | timeout, Revert, no picture, clock went back | revert target | rule 8; none when the target equals the active configuration |
| `Pending` | superseded | revert target | none |
| `Safe` | "Keep this picture" | `Confirmed` on the safe default. Last known good here = its monitor. The global settings name it | none |
| `Safe(FailedBoots)` | "Try my settings again" | safe mode off, failed boots 0, run marker set, then as Boot for the settings | dialog only when the monitor is not known |
| `Confirmed` or `Safe` | settled picture for 3 s | same; run marker cleared; failed boots 0 unless the record is in safe mode | none |
| any | clean exit | run marker cleared | none |
| any | another monitor on the driven connector, record in safe mode | `Safe(FailedBoots)` or `Safe(Recovery)`, on the safe default of the new monitor | "Another display: safe picture in use." |
| any | another monitor, its wanted monitor is known (safe default, trusted, or the last known good of the new place) | `Confirmed` with the wanted configuration | none |
| any | another monitor, not known, the new place has a last known good | `Confirmed` with that monitor and the wanted settings | none |
| any | another monitor, not known, no last known good | `Safe(OtherDisplay)` | "Another display: safe picture in use." |
| any | blind recovery, the safe default is no signal | `Pending` (the preset of the settings); its revert target is `Safe(Recovery)` on no signal. The record is in safe mode | tone; dialog |
| any | the guard puts no signal on the engine | the same | tone |
| `Pending` | the frontend hangs past the deadline | the launcher starts the frontend again; it starts as a relaunch (rule 6) | "Display change undone: NEPTRON did not answer." |

A clean exit is every end of the frame loop: a relaunch (exit 75), a quit by SIGTERM, SIGINT or a closed window (exit 0), a reboot (80) and a power-off (81). The app calls `Guard::close_run` in `Shell::finish`. A crash, a SIGKILL, a power cut and a start that fails after the record write are not clean.

While the record is in safe mode, the failed boots stay as they are after a good picture. So a start in `Safe(FailedBoots)` stays in it until the user keeps a configuration.

## The dialog

- Title "Keep this picture?". Buttons "Revert" (focus) and "Keep".
- A fresh press of Right moves the focus at once. The app ignores a key that is held when the dialog opens, and it stops every key repeat (`Navigator::hold_back`). The UI keeps no quiet-frame rule.
- The time left counts from the deadline of the prompt, which moves once, at the first settled frame of the change.
- At 0 s the dialog shows "The old picture comes back now." with the Revert button only. Keep is hidden, because the guard refuses it at the deadline.
- Every Keep that the guard refuses is logged: `keep refused: <reason>`, and the dialog stays open. A reachable case is a Keep while the change shows no valid picture (`ConfirmError::NoPicture`) or no settled frame yet (`NotShown`). The UI cannot send a Keep at 0 s, so `ConfirmError::Expired` only guards against a fault in the app. A Keep on a frame whose time is earlier than one the guard saw is refused too (`ClockWentBack`), and that frame reverts the change.

## The safe-mode rows

In safe mode the Display panel shows action rows at its end:

- "Keep this picture", in every safe state. It keeps the configuration on screen (`Guard::keep_shown`). The guard refuses it with no settled picture. The app then writes the safe default's monitor, picture mode and refresh rate to the global settings, as for a reverted boot prompt.
- "Try my settings again", in `Safe(FailedBoots)` only. It ends safe mode and applies the configuration of the settings (`Guard::retry_settings`). The run counts again from there: the run marker is set and the run is not good, so a hang on those settings counts as a failed boot, and a good picture clears the marker. A monitor that is not known opens the dialog; its revert goes to the safe default, outside safe mode. In any other state the guard ignores the call.

## The record

The file is `state/video/guard.toml`, written as temp file, fsync, rename. The format stays version 1 and is append-only. An older build ignores `run_open` and `places` and reads the other fields.

```toml
version = 1
failed_boots = 0
safe_mode = false
run_open = false
output = "HDMI-A-1"
monitor = "edid-0123456789abcdef"

[last_known_good]
kind = "edid"
id = "panel_npt_1080"

[[places]]
output = "Composite-1"
monitor = "none"

[places.last_known_good]
kind = "profile"
id = "tv_ntsc"

[[places]]
output = "DPI-1"
monitor = "dpi-vga666-15khz"

[places.last_known_good]
kind = "profile"
id = "generic_15"

[[places]]
output = "HDMI-A-1"
monitor = "edid-0123456789abcdef"

[places.last_known_good]
kind = "edid"
id = "panel_npt_1080"
```

- `run_open` (optional, default `false`): the run marker of rule 9.
- `places` (optional): one entry per place with a last known good, oldest first, at most 8 (`PLACES_MAX`). A confirmation or a boot that uses a place moves it to the end. When a ninth place comes, the first entry goes.
- `output`, `monitor` and `last_known_good` at the top: the last entry of `places`, so an older build finds the place that was used last.
- A file with no `places` gives one place from the top fields when all three are there. A file with `places` ignores the top fields.
- `monitor` is a string, so the identity `dpi-<board>-<answer>` is a new value, not a new field: the format does not change. A record of 0.1 has no `DPI` place, so nothing migrates.
- The boot reads the last known good of its place only. It keeps the other entries as they are and writes them back with every save. An entry that no longer builds (a preset that was removed) stays in the file.

## Another display during a run

Owner decision of 2026-12-03 (OP-133, point 1): when another monitor is connected during a run, NEPTRON reads the display again at once, as at a new start. A known or trusted monitor gets the settings. Any other monitor gets its safe picture, with a notice. A game keeps running, with the picture for the new monitor.

### How the run sees it

- A display watch thread (`apps/neptron/src/display_watch.rs`) reads the DRM connectors under sysfs (`neptron_platform::detect`) when the frame thread asks. After a change of the status of the driven connector, it first makes the kernel probe the connector (see "The probe after a hot plug"). The frame thread asks once per `DISPLAY_WATCH_PERIOD_NS` (1 s of the frame clock). The thread compares the driven connector only, so another connector that changes does not start the count again. It sends a read when the driven connector differs from the read before it, with the count 1, and each next read that agrees, with the counts 2 to 5 (`AGREEING_READS_NO_EDID`). It sends no sixth read that agrees. When the frame thread has not taken the read before, the channel is full: the read is dropped, and the next read counts from 1 again. The result of a probe in a dropped read goes with the next read, so its log line stays. The frame thread takes a read with a `try_recv` and never waits.
- The frame thread does no file I/O for the watch. It only runs pure code on a read that the thread sent: `ReplugFilter::take` decides whether the monitor on the driven connector changed, and `Detected::of` builds the new detection. The blind recovery does not take the last read of the watch: it can be one period late. It asks the watch for a probe and a read at once, and waits for them for a bounded time (see "The probe at the blind recovery").
- A DDC read can fail once and give no EDID. A CRT with an EDID would then read as a CRT with none, and a 31 kHz CRT would drop to the safe default of a display with no EDID. So another monitor is a read where all of these hold:
  - the driven connector (`Runtime::output`) is in the read;
  - its status is not `disconnected`;
  - its monitor identity (rule 2) differs from the identity of the place of the run;
  - 2 reads in a row found it (`AGREEING_READS`);
  - a change from an EDID identity to `none` also needs a read of the connector as `disconnected` after the monitor of the run was last read. Without it, the run keeps its monitor, and the log says once "display: <connector> gives no EDID; the monitor stays until the connector reads disconnected".
  - after that disconnect, a change from an EDID identity to `none` needs 5 reads in a row (`AGREEING_READS_NO_EDID`). The first DDC reads after a plug often fail, so a 31 kHz CRT with an EDID that is plugged in again can read as a monitor with none for a few reads. A change to an EDID identity keeps 2 reads.
- A disconnected connector changes nothing. The mode stays on the wire, as the safety model says for an unplugged display. The log says "display: <connector> reads disconnected", once. A monitor that comes back with the same identity changes nothing either, and a later loss of its EDID needs a new disconnect.
- A read that fails changes nothing. The watch logs nothing for it, because a desktop or a test has no DRM class in sysfs.

### The probe after a hot plug

The kernel updates the `status` file of a connector at a hot plug interrupt and at its own poll of the connectors, but these only detect the display: they do not read the EDID again (`drm_helper_hpd_irq_event` and `output_poll_execute` in `drivers/gpu/drm/drm_probe_helper.c` call `drm_helper_probe_detect` only). The `edid` file shows the EDID property of the connector, which only a full probe (`drm_helper_probe_single_connector_modes`, the `fill_modes` of most drivers) sets again. So after a monitor change the `edid` file can hold the EDID of the monitor before. The run then keeps the settings of the monitor before, and a `disconnected` read in between is forgotten when the old EDID reads again.

The watch makes the kernel probe the driven connector after its status changed:

- The ioctl: `DRM_IOCTL_MODE_GETCONNECTOR` with `count_modes == 0` (the `drm` crate's `get_connector` with `force_probe` set). `drm_mode_getconnector` in `drivers/gpu/drm/drm_connector.c` (Linux 6.18, the kernel of the guest) calls the driver's `fill_modes` only in that case, and only for the DRM master; for another client it logs "demoting to read-only probe" and reads the state of the last probe, with no error. A call with a count reads the state of the last probe. `fill_modes` detects the display, reads its EDID and sets the EDID property, or clears it for a disconnected connector. The open of the display makes this call for every connector already (`neptron-kms`, the connector choice), so the first read of the watch is fresh.
- The backend: `KmsDisplay::connector_probe` gives a `KmsConnectorProbe` (`crates/neptron-kms/src/kms/probe.rs`) on a second descriptor of the open file of the display. It shares the DRM master of the display. It is `Send`, and it implements the trait `ConnectorProbe` (`crates/neptron-kms/src/probe.rs`), so no `drm` type leaves the crate. It needs no `unsafe` code. The app passes it to the watch through `Runtime::probe`. The window backend has none.
- The decision is pure code (`ProbeRule` in `apps/neptron/src/display_watch/probe_rule.rs`). A request of the frame thread carries the time of the frame clock. A read whose status of the driven connector differs from the read before it starts or continues a burst. The watch probes once when the status then holds for `PROBE_SETTLE_NS` (1 s, so the next read that agrees), or at the latest `PROBE_BURST_LIMIT_NS` (5 s) after the first change of the burst. A plug gives several interrupts while the pins make contact; the rule probes once, after them. The first read needs no probe. A read with no driven connector ends the burst, and its return is a change. The status that the probe gives is the new base (after a probe that fails, the status that the read after it finds), so a change that the probe itself shows starts no new burst. So the watch probes at most once per two reads, and a connector that keeps changing gets one probe per 5 s.
- A probe that works and leaves the driven connector `connected` with no EDID gets up to `PROBE_EDID_RETRIES` (2) probes again, one per `PROBE_SETTLE_NS` (so at the next reads), while the status holds. The DDC lines of a plug make contact after the pins that give the status, so the first probe after a plug can find the monitor and fail its EDID read. The probe at the disconnect cleared the EDID property, so with no new probe the `edid` file stays empty, the 5 reads with no EDID make the change count, and a 31 kHz CRT with an EDID gets the safe default of a display with none (`generic_15` with `display.monitor = auto` on VGA). The first probe comes at the second read that agrees and each retry at the next read, so the last retry comes at the fourth read, before the fifth read that makes a monitor with no EDID count (`AGREEING_READS_NO_EDID`; a compile-time check holds this). A retry that finds the EDID ends the retries, and the monitor reads as before the plug. A monitor that never gives an EDID gets its 2 retries, then no more probes, and counts at the fifth read as with no probe. A change of the status ends the retries; the new change has its own probe. A probe that fails asks for no retry.
- The thread: the probe runs on the display watch thread, before the read of the same request, and the thread reads sysfs again after it. The read after a probe always goes to the frame thread (also after 5 reads that agree) with the result of the probe, and the frame thread logs it: "display: <connector> probed after a change: <status>", or the error.
- A probe never changes the mode. It sets no property and makes no commit. The new EDID reaches the guard only through the reads and the rules of this section, as for any other change. When the status changes at a probe, the kernel sends a hot plug event to its clients; the fbdev emulation of the kernel does not take the display while NEPTRON is the DRM master. A forced probe makes the kernel run the `detect` of the connector with `force` set (`drm_helper_probe_single_connector_modes` calls `drm_helper_probe_detect` with `force` true). On an analog output with DAC load detection (the VGA and DVI-I outputs of `amdgpu` and `radeon`, the CRT port of old Intel chips), a forced detect can put a test load on the DAC, and this can make a short glitch on a running picture. The rule limits the rate: one probe per change of the status, and at most one per `PROBE_BURST_LIMIT_NS` (5 s) for a status that keeps changing. Only a probe that leaves the connector `connected` with no EDID adds probes while the status holds: at most `PROBE_EDID_RETRIES` (2), one per second, so at most 3 probes for one change, and never more than one per read. After them, no probe runs while the status holds. The blind recovery adds one probe per hold of 5 s. `docs/hardware-checklist.md` has the check on such an output.
- Errors (`ProbeError`): `ENOENT` (the connector is gone, for example a DisplayPort MST connector) and `ENODEV` (the device is gone) end the probes for the run: a later probe of the same connector cannot work. Any other error leaves the read before it, the view of the last probe, as with no probe; the next change probes again. A sysfs read after a probe that works can also fail: the read before the probe goes with the result of the probe, the burst ends, and the same change gets no second probe. The watch keeps reading sysfs in every case.

Worst case and threads:

- A probe blocks its thread for as long as the driver needs to detect the display and read its EDID: tens of milliseconds for a normal monitor (each EDID block of 128 bytes over DDC at 100 kHz, with the retries of `drm_do_get_edid`), and seconds on a DDC bus that hangs, bound only by the I2C timeouts of the driver. NEPTRON sets no limit on it, and none is possible from user space.
- The frame thread never waits for a probe after a change through NEPTRON code: the requests merge in a channel of one, a read comes with a `try_recv`, and the probe holds no lock of NEPTRON. The blind recovery is the one exception: it waits for at most `RECOVERY_PROBE_WAIT_NS` (see "The probe at the blind recovery").
- The kernel holds `mode_config.mutex` and the connection lock (`connection_mutex`) for the whole probe. A page flip takes neither: the atomic helpers lock the connection only for a commit that holds a connector or needs a modeset (`drm_atomic_helper_check_modeset`). A modeset or a blank of the frame thread takes the connection lock and can wait in the kernel until the probe ends; so can the read of the `TV mode` property after a modeset. The read of the `edid` file takes `mode_config.mutex` too (`drm_edid_connector_property_show` in `drivers/gpu/drm/drm_edid.c`), so the read of the blind recovery on the frame thread, when the watch gives no read in time, can also wait. The kernel's own poll and every other DRM client already take these locks in the same way. A modeset during a probe is rare: a hot plug is rare, and the guard changes the mode only after the reads that follow the probe.
- The drop of the watch at the end of a run joins the thread, so it can wait for one probe. The probe holds a second descriptor of the open file of the display, and with it the DRM master, so the shell stops and joins the watch before the display goes: `Shell::finish` drops the watch first, and in a `Shell` the field of the watch comes before the stage that holds the display, so a drop with no `finish` keeps the same order. No test shows the order: the fake display of the tests is shared by its clones, so its drop is not seen.

### The probe at the blind recovery

The blind recovery (Select + Start for 5 s) asks the watch for a probe and a read at once:

- The frame thread sends the request with a `try_send` on a channel of one for the recovery (`DisplayWatch::ask_recovery`), and wakes the thread with a request of a read. The thread takes the request of the recovery before the read: it probes the driven connector, whatever `ProbeRule` says, reads sysfs, and sends the answer, named by the time of the request on the frame clock. The request also carries its real time. A request older than `RECOVERY_PROBE_WAIT_NS` of real time when the thread takes it (the thread was in a long probe, and the frame thread has given up) gets no probe and no answer: a probe then would only load the DDC bus and the kernel locks again.
- The frame thread then waits for the answer for at most `RECOVERY_PROBE_WAIT_NS` (1 s of real time, `DisplayWatch::wait_recovery`). This is the one wait of the frame thread on a channel. It comes only in the recovery, when the picture counts as lost already; a probe of a normal monitor takes tens of milliseconds, and the watchdog of a game waits 15 s. The bound of 1 s is for the wait on the channel only. A probe that still runs at the end of the wait holds the kernel locks (`mode_config.mutex`, the connection lock) until it ends, so the fallback read of the `edid` file and the modeset of the recovery can wait in the kernel for the rest of that probe (see "Worst case and threads").
- The decision is pure code (`RecoveryAsk::take`). The wait gives an answer only when it came in the time limit, and only the answer to its own request: it skips an answer to an older request. An answer with a read gives that read, and the log has "display: <connector> probed at the recovery: <status>", or the error of the probe. After a probe error the read is the view of the last probe, as the frame thread would read it. The recovery reads sysfs on the frame thread, as with no watch, and the log says why, when: an earlier request of the recovery waits still (the thread is in a probe that does not end), the thread has ended, no answer came in the time limit, or the read of the thread failed.
- The recovery overrides the burst rule: in a burst that has not settled, it probes at once. The rule limits the rate of probes that a connector itself causes; the recovery is a rare action of the user, who holds it for 5 s because the picture is lost, so a wait of up to `PROBE_BURST_LIMIT_NS` for the burst would only delay the safe picture. A probe at the recovery that works ends the burst, as any probe, so the same change gets no second probe. A probe that fails leaves the burst, and the change gets its probe when it settles.

### What the run does

All decisions are pure code in the guard and in `Detected`. The backend only sets the mode that the engine gives it.

1. The place of the run becomes the new place (connector, new identity). The log says "display: another monitor on <connector>: <old identity> to <new identity>".
2. The app takes back every change that waits for a Keep, and the dialog closes. A pending change ends with no revert notice: the new monitor makes the change meaningless.
3. The app decides the safe default again from the new detection and the stored `display.monitor` (the rules of "Trust" and "A named preset bounds the safe default"). When no safe default can be made (`Detected::safe` fails: no EDID and no `generic_15` preset, or a TV output that offers no standard), the safe default is no signal (`Detected::safe_or_no_signal`, id `no_signal`), never the safe default of the monitor before. The same holds after a kept change and at the blind recovery.
4. The app calls `Guard::replug` with the last known good of the new place (from the record in memory), the wanted configuration (the settings of the game list, or of the game in a game), the new safe default and the trust of the new display. The guard decides as `Guard::continue_boot` does, and it never prompts:
   - The record is in safe mode: the safe default of the new monitor, in `Safe(FailedBoots)` or `Safe(Recovery)` as at a start. Notice "Another display: safe picture in use."
   - The wanted monitor is known (the safe default's, trusted, or the last known good of the new place): the wanted configuration, `Confirmed`. No notice.
   - Else, with a last known good at the new place: that monitor with the wanted settings, `Confirmed`. No notice: the user kept this monitor at this place.
   - Else: the safe default, `Safe(OtherDisplay)`. Notice "Another display: safe picture in use."
5. The guard gives the configuration to the engine (`set_monitor`, `set_settings`). The engine decides the mode again through the policy and the validator. Every mode is a `ValidatedMode` of the new monitor profile. A game keeps running: the session engine gets the new monitor, as at a change of the monitor in the quick menu.
6. The step changes no field of the record. The places in the file do not change until the user keeps a configuration at the new place.

`Safe(OtherDisplay)` is a safe state like `Safe(NothingConfirmed)`: the display panel shows "(safe mode)" and the row "Keep this picture". It does not set `safe_mode` in the record, so the next boot decides again by the rules of a boot.

### What the watch cannot see

- A VGA CRT with no EDID on a connector with no hot plug signal. Its identity is `none` before and after, and the kernel may report `unknown` or `connected` all the time. Another such monitor looks the same. The blind recovery (Select + Start for 5 s) is the way out.
- A monitor with an EDID that is swapped for a monitor with none on a connector that never reads `disconnected` (many VGA outputs have no hot plug signal). The run keeps the monitor before and its settings, as for a failed DDC read. This is the cost of the rule above: one failed read must not drop a 31 kHz CRT to 15 kHz. The blind recovery probes and reads the display again and is the way out.
- A change that does not hold for 2 reads in a row (about 2 s), or for 5 reads in a row for a tube with no EDID after a monitor with an EDID. So such a tube keeps the old mode for about 5 s after the disconnect reads, as for any unplugged display.
- A swap of two monitors between two reads that leaves the `status` file as it was (`connected` before and after). No read sees a change of the status, so no probe runs, and the `edid` file can keep the EDID of the monitor before (see "The probe after a hot plug"). The run keeps the monitor before and its settings. The blind recovery is the way out: the watch probes the connector at once, so the recovery reads the EDID of the monitor on the connector now and gives its safe default. When the watch gives no read in `RECOVERY_PROBE_WAIT_NS` (a probe that hangs on the DDC bus), the recovery reads the stale `edid` file and gives the safe default of the monitor before; with a named preset the safe default stays inside its bound in any case. Two monitors with the same EDID are one monitor for the guard in any case.
- A connector that the kernel never detects again: no hot plug signal and no poll of the kernel, so its `status` never changes and the watch never probes it.
- A TV output: its connector reports no EDID, so the identity never changes. Its modes are the fixed modes of the TV standards in every case.

## A frontend that hangs with the dialog open

Owner decision of 2026-12-03 (OP-133, point 2): when the frontend hangs while the keep dialog is open, the launcher sees no heartbeat past the deadline and starts the frontend again on the old picture, with the notice "Display change undone: NEPTRON did not answer." This does not count as a failed boot.

### The heartbeat of a pending change

The hung core watchdog (`docs/spec/hw-render.md`, section 13a) has a heartbeat thread in the frontend and a socket in the launcher. The thread looks once per second at atomics that the frame thread writes. The same thread carries the prompt beat:

- The frame thread writes the time left until the deadline of the pending change (`Guard::pending`), or no prompt (`Pulse::prompt`), after each step of the guard: also when a change opens, before the engine sets its mode. The boot prompt opens before the first frame, and its first present is a modeset; the commit or the first flip of the unkept mode can block the frame thread. So the launcher learns the deadline before that present. At the end of each frame the frame thread writes the time left again and counts the frame (`Pulse::loop_end`). These are atomic stores. It does no I/O and takes no lock.
- At each look of the heartbeat thread:
  - A prompt is open and the frame count moved since the last prompt datagram, or the last one was `N` (a change opened in a frame that has not ended): the datagram `P` followed by the time left in nanoseconds (8 bytes, little endian).
  - A prompt is open and the count did not move: nothing. The frame thread does not run.
  - No prompt and the frame count moved: the datagram `N`. The frame thread can hang right after it stored "no prompt", in the modeset that a revert asked for, so only a loop that moves disarms the launcher. A Keep is the exception (`Pulse::kept`): it counts as a loop that moved, so the next look sends `N` also when the loop hangs before its end. The kept mode is on the wire and good, and a Keep sets no new mode. A decline, a timeout and a change that stays open keep the launcher armed.
  - No prompt and the count did not move: nothing.
- An older launcher takes the first byte of a datagram only, and it ignores a byte that it does not know. So the new datagrams do not change the game watchdog of an older launcher.

### The launcher

- A `P` with the time left `t` at the time `now` arms the prompt watch with the limit `now + t + PROMPT_GRACE_NS`. Each new `P` replaces the limit, so a deadline that moves at the first settled frame moves the limit too. An `N` disarms it.
- `PROMPT_GRACE_NS` is 10 s. A frontend that runs reverts the change at its deadline, and its next look sends `N`. But one long frame near the deadline (a slow state load, a reset of the GL context) holds the loop for seconds, and a short grace would kill a healthy frontend. With the confirm window of 15 s one unkept change lives at most 25 s. A chain of changes ends at most 30 s after its first change (`PENDING_LIMIT_NS`), so its last unkept mode lives at most 40 s.
- At the limit the launcher sends SIGKILL to the frontend, as the game watchdog does. A frontend that does not run reads no SIGTERM. The next start gets `NEPTRON_PROMPT_HUNG=1`.
- The run ended with a signal, so the backoff counts it as a crash: the first restart waits 250 ms (`BACKOFF_FIRST_NS`). The launcher holds the DRM descriptor, so the mode of the change stays on the wire until the new frontend sets its first mode. In the worst case the change stays on the tube for its window (at most 30 s from the first change of the chain), the grace, the restart wait and the start of the frontend.

### The start after the kill

- With `NEPTRON_PROMPT_HUNG=1` the start is a relaunch for the guard: `Guard::continue_boot`, never a prompt and never a count. The run marker that the hung run left set stays as it is: a good picture of this run clears it, and a clean exit clears it. So the hang is not a failed boot.
- The configuration of the start is the revert target of the change:
  - A change from the menu: the settings files never held it, so the settings give the configuration that was on screen before the change.
  - The boot prompt: the settings hold the unkept monitor, and `continue_boot` gives the last known good monitor with the wanted settings, or the safe default. The settings files do not change. The next new boot opens the boot prompt again, as after a boot prompt that a game launch ended (rule 6).
  - The 60 Hz question on a PAL TV in a game: the start is the game list, which uses the standard of the settings.
- The game list shows the notice "Display change undone: NEPTRON did not answer." (kind Info), once, at this start.
- With both watchdogs armed (a core that hangs in a game while the dialog is open), the watchdog whose limit passes first kills the run, and the next start gets its variable and its notice only. Both come only when both limits pass at the same look of the launcher.
- A run with no launcher (the window backend) has no heartbeat, so no prompt watch.

## Sync polarity

OP-116 point 2 and OP-133 point 4: the validator did not check the sync polarity of a CRT mode against the profile. A monitor with a polarity detection circuit (many PC CRTs and multisync arcade chassis) can take a wrong polarity as another mode and choose the wrong deflection setup, so the polarity is part of the signal that the profile names.

- `neptron_safety::validate` accepts a CRT mode only when one range of the profile accepts all its timings and has the same horizontal and the same vertical polarity as the mode.
- A mode whose timings fit a range but whose polarity does not gets `Rejection::SyncPolarity { axis, positive }`: the axis and the polarity of the mode. When no range accepts the timings, the rejection is the one of the closest range, as before.
- An EDID range carries the polarity of its timing formula: GTF gives a negative horizontal and a positive vertical pulse. Most presets carry negative on both axes, `m3129` positive on both. So a safe default made from a named preset and an EDID takes the polarities of the preset: the common part of two ranges does, and so does an EDID that lies inside the preset. Without that, every mode of such a safe default fails the check.
- A flat-panel mode and a TV mode already match field for field, polarities included. The hard rails do not name a polarity.
- The policy makes CRT modes with the polarity of the range it uses: Switchres gets the range with its polarities and gives them to the mode, and the steps of the policy after it keep them. The tests of the policy over every shipped preset (`policy_sweep`, the safety property tests) check that every mode still passes.
- The read back of a mode after a modeset passes through the validator too. A driver that reports other polarity flags than the mode it set now fails that check, and the engine treats it as a refused mode. This is not verified on hardware (`docs/hardware-checklist.md`).

## The size limits of the GPU

T122: the validator did not check the size of a mode against the GPU. Only the cut of the panel mode list in the app (`EdidProfile::fit_panel`) kept a mode larger than the GPU away. S09 found 3840x2160 at 30 Hz, inside the pixel clock range of a Pi 4 HDMI output (25 to 340 MHz) and above its size limits (1920x1080).

- `neptron_safety::validate` refuses a mode whose `hactive` is above `GpuCaps::max_width`, or whose `vactive` is above `GpuCaps::max_height`. The limits are inclusive: a mode of exactly the limit passes. `vactive` counts both fields of an interlaced mode. A doublescan line counts once, as in DRM.
- The rejection is `Rejection::ActiveSize { axis, value_px, max_px }`: the axis, the active size of the mode and the limit. When both axes are too large, the horizontal axis is named.
- The check is in the GPU step, after the pixel clock and before interlace. It runs for every monitor kind: a CRT, a flat panel and a TV. So it holds on every path that makes a `ValidatedMode`: the mode list, a computed modeline, the safe mode, the selftest, the preview and the read back.
- A limit of 0 refuses every mode, as a pixel clock range of 0 to 0 does. The structure check runs first and makes sure that each active size is at least 1. `GpuCaps` has no "no limit" value. The capability table (`neptron-platform`) refuses an entry with a zero limit at load, and a machine with no entry gets the unknown-GPU caps, which have limits.
- The cut of the panel list stays. It does more than the validator: it also applies the panel buffer limits of the app, and it chooses the mode that a panel starts in when its preferred mode does not fit, with the notice. The validator is the one rule for safety. The cut only chooses among modes that the validator takes.
- The text of the rejection goes where the text of every other rejection goes (`Refusal::Validator` and the logs), for example "active width 3840 px is above the GPU maximum 1920 px".

## Notices of a start

| Case | Notice |
| --- | --- |
| `Safe(FailedBoots)` at a start | Warning "Safe mode: the last starts gave no picture. Keep a picture in Settings, Display to leave it." Once per power cycle. |
| `Safe(Recovery)` at a start | Warning "Safe mode: the picture was reset. Keep a picture in Settings, Display to leave it." Once per power cycle. No tone. |
| The blind recovery hold | The same Recovery text, with the tone. Always. With a no-signal safe default: the tone and the dialog for the preset. |
| No signal on the engine | The tone. |

The run folder (`/run/neptron`) is a RAM folder. The marker `run/safe-notice-shown` says that this power cycle has shown the notice of a start.

## Tests

The tests of the rules:

- `a_tv_first_boot_opens_no_prompt_and_no_reverted_notice` (app, tier 2)
- `a_return_to_the_list_after_an_unanswered_prompt_opens_no_prompt` (app, tier 2)
- `a_boot_at_another_place_keeps_the_confirmation_of_the_first` (app record unit test, and app tier 2)
- `power_cuts_on_a_kept_or_trusted_tv_never_reach_safe_mode` (guard)
- `clean_restarts_count_no_failed_boot` (guard)
- `a_fresh_right_then_accept_keeps` (UI)
- `a_refused_keep_is_logged_and_the_dialog_stays` (app, tier 2), and `an_accept_on_keep_at_the_deadline_reverts` (app, tier 2)
- `a_revert_to_the_same_configuration_shows_no_notice` (guard)
- `safe_mode_ends_when_the_picture_on_screen_is_kept` (guard, and app tier 2)
- `a_trusted_panel_boots_native_with_no_prompt` (app, tier 2)
- `a_change_window_starts_at_the_first_settled_frame` (guard)
- `a_named_15_khz_preset_never_falls_back_to_a_pc_range_edid`, `an_analog_edid_inside_the_named_preset_stays_the_safe_default`, `a_preset_under_the_safe_start_is_its_own_safe_default`, `a_preset_inside_the_edid_keeps_the_pixel_clock_limit_of_the_edid`, `a_revert_on_an_edid_inside_the_preset_keeps_the_preset_named`, `a_record_entry_of_a_cut_is_dropped_or_narrowed_after_a_change_of_edid`, `a_part_in_common_is_the_safe_default`, `with_nothing_in_common_the_safe_default_is_15_khz` and `every_shipped_preset_bounds_its_safe_default` (app unit tests)
- `recovery_uses_the_safe_default_of_the_monitor_detected_now`, `a_revert_to_the_safe_default_uses_the_one_given_last` and `no_valid_mode_uses_the_safe_default_given_last` (guard), and `the_blind_recovery_after_a_hot_plug_is_safe_for_the_new_monitor`, `a_failed_read_at_the_blind_recovery_takes_no_edid` and `a_kept_preset_bounds_the_safe_default_of_the_run` (app, tier 2)
- `an_unanswered_boot_prompt_stays_inside_the_named_preset`, `a_reverted_menu_change_stays_inside_the_named_preset`, `safe_mode_after_failed_boots_stays_inside_the_named_preset` and `the_blind_recovery_stays_inside_the_named_preset` (app, tier 2): `arcade_15`, `generic_15`, `pc_31_120` and `arcade_31` on a VGA output with an analog EDID of 30 to 71 kHz. Every mode that reaches the fake display passes the validator for the named preset, and the safe default is the one of the table.

- `a_stale_edid_shows_the_new_monitor_only_after_a_probe`, `the_read_after_a_probe_carries_its_result`, `a_failed_probe_keeps_the_read_and_tries_again_at_the_next_change`, `a_connector_that_is_gone_gets_no_more_probes`, `a_device_that_is_gone_gets_no_more_probes`, `a_failed_read_after_a_probe_keeps_the_read_and_probes_once`, `a_replugged_crt_whose_first_probe_has_no_edid_keeps_its_monitor`, `the_probes_for_a_missing_edid_stop_at_the_limit`, `a_read_after_a_probe_always_goes`, `the_result_of_a_probe_in_a_dropped_read_goes_with_the_next_read`, `a_dropped_read_with_no_probe_keeps_the_waiting_result`, `the_thread_probes_at_the_time_of_the_request`, `the_first_read_needs_no_probe`, `one_probe_after_a_change_holds_for_the_settle_time`, `a_burst_of_changes_gives_one_probe_after_the_last`, `a_status_that_keeps_changing_gets_a_probe_at_the_burst_limit`, `the_status_after_a_probe_is_the_new_base` and `a_missing_edid_gets_retries_up_to_the_limit`, `a_retry_waits_for_the_settle_time_and_ends_at_an_edid`, `retries_only_for_connected_and_until_a_change` and `a_missing_connector_ends_the_burst_and_its_return_is_a_change` (app unit tests), `no_entry_is_a_connector_that_is_gone`, `no_device_is_a_device_that_is_gone` and `another_error_can_pass_at_a_later_probe` (`neptron-kms`), `an_answer_in_time_gives_the_read_after_the_probe`, `no_answer_reads_here`, `the_answer_to_an_older_request_is_not_taken`, `a_probe_error_gives_the_read_with_the_error`, `a_failed_read_of_the_watch_reads_here`, `the_recovery_probes_with_no_change_of_the_status`, `the_recovery_does_not_wait_for_a_burst`, `a_failed_probe_at_the_recovery_keeps_the_burst`, `the_thread_answers_the_recovery_after_the_read_in_work`, `a_request_given_up_on_gets_no_probe`, `the_wait_takes_the_answer_to_its_own_request` and `a_watch_that_has_ended_gives_no_answer` (app unit tests), `a_monitor_behind_a_stale_edid_is_seen_after_the_probe`, `the_blind_recovery_probes_a_monitor_behind_a_kvm_switch` and `the_blind_recovery_behind_a_kvm_switch_never_gives_a_tube_31_khz` (app, tier 2), and the probe checks of `kms-check` (tier 3)
- `another_known_monitor_gets_the_settings`, `another_unknown_monitor_gets_the_safe_default`, `another_monitor_with_a_last_known_good_gets_it`, `another_monitor_in_safe_mode_stays_in_safe_mode` and `another_monitor_ends_a_pending_change_with_no_revert` (guard)
- `another_identity_counts_when_two_reads_agree`, `a_lost_edid_counts_only_after_a_disconnected_read`, `the_monitor_of_the_run_back_needs_a_new_disconnect`, `an_edid_that_comes_needs_no_disconnect`, `a_missing_connector_tells_nothing`, `a_replugged_monitor_whose_first_ddc_reads_fail_keeps_its_edid`, `a_lost_edid_is_said_once`, `the_thread_sends_a_read_until_the_longest_count_and_again_after_a_drop`, `another_connector_does_not_reset_the_count`, `the_watch_loop_resends_after_a_full_channel_and_joins_on_drop` and `with_no_safe_default_to_make_the_safe_default_is_no_signal` (app unit tests), and `a_hot_plug_in_the_list_gives_the_safe_picture_of_the_new_monitor`, `a_lost_edid_with_no_disconnect_keeps_the_monitor`, `another_monitor_with_the_keep_dialog_open_takes_the_change_back`, `a_hot_plug_to_a_trusted_panel_gives_the_settings` and `a_game_keeps_running_after_a_hot_plug` (app, tier 2)
- `a_prompt_beats_while_its_frames_advance`, `a_change_shows_before_the_first_present_of_its_mode` and `a_keep_disarms_with_no_loop_end` (app heartbeat), `the_prompt_watch_fires_after_the_deadline_and_the_grace` and `a_long_frame_at_the_deadline_is_not_killed` (launcher), `a_frontend_that_hangs_with_the_dialog_open_is_killed_and_the_next_start_learns_of_it` (launcher, real processes), and `the_pulse_shows_the_boot_prompt_before_its_first_present` and `a_start_after_a_hung_prompt_continues_the_boot_with_the_notice` (app, tier 2)
- `a_mode_larger_than_the_gpu_is_refused_on_a_listed_panel`, `the_size_limits_of_the_gpu_are_inclusive`, `a_zero_size_limit_refuses_every_mode`, `the_size_limits_hold_for_every_monitor_kind` and `the_pixel_clock_is_checked_before_the_size` (safety), and `a_native_mode_larger_than_the_gpu_never_reaches_the_display` (video)
- `a_wrong_sync_polarity_is_refused` and `a_range_with_the_polarity_of_the_mode_accepts_it` (safety), and `an_edid_inside_the_preset_takes_the_sync_polarity_of_the_preset` (app unit test)

- `a_fixed_preset_with_no_usable_edid_gives_no_signal`, `an_edid_inside_the_preset_never_gives_no_signal` (app unit tests), `the_safe_default_with_no_signal_takes_no_mode` (safety), `a_monitor_with_no_signal_blanks_at_launch_and_after_a_mode` (video), `safe_mode_with_no_signal_opens_the_prompt_of_the_preset`, `a_kept_preset_ends_safe_mode_and_the_next_boot_needs_no_prompt`, `the_recovery_with_no_signal_opens_the_prompt_of_the_preset` and `a_revert_to_no_signal_writes_no_setting` (guard), and `an_unanswered_fixed_preset_gives_no_signal_and_asks_again`, `a_kept_fixed_preset_needs_no_prompt` and `the_recovery_with_a_fixed_preset_tries_it_again` (app, tier 2)
- `a_named_preset_uses_no_last_known_good_outside_its_ranges` (app unit test), and `the_boot_prompt_of_a_fixed_preset_never_reverts_to_a_15_khz_last_known_good`, `a_game_run_of_a_fixed_preset_never_takes_a_15_khz_last_known_good`, `the_start_after_a_hung_prompt_of_a_fixed_preset_never_takes_a_15_khz_last_known_good` and `a_hot_plug_with_a_fixed_preset_never_takes_a_15_khz_last_known_good` (app, tier 2)

These stay green:

- An unknown VGA display with a hand-set 31 kHz preset still prompts at boot and reverts with no input.
- A panel EDID with a named CRT preset prompts at boot.
- The guard rig checks after every frame that the mode on the wire passes the validator.
