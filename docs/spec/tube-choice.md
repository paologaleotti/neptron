# The Screen type of an unknown tube

Task T152. This spec says what NEPTRON sends to a display on a physical output when nothing names the line rate of the monitor: no Screen type that the user chose, and no EDID that NEPTRON can use. It also gives the rules for an EDID that comes through a converter, for an old EDID, and for the lowest line rate that an EDID can allow. ADR 0037 records the change of the safety rule. `docs/spec/display-guard.md` keeps the guard; this spec is the one home of the new rules, and the guard spec points here where a rule changed.

## 1. Why

With `display.monitor = auto` and no usable EDID, the safe default was the 15 kHz profile `generic_15`. A 31 kHz PC monitor behind a bad cable, a KVM switch or a converter then got 15 kHz with no prompt. A repair FAQ says that one scan line that is too long can destroy the horizontal output transistor of a monitor, so a timed revert does not protect a tube that nobody named (ADR 0027, facts F1 to F7).

The research of T152 (`EDID through VGA converters`) found:

- The firmware of a DP-to-VGA bridge answers the EDID read, and it can change or replace the EDID. The RTD2166 sends a built-in EDID when the monitor has none.
- A KVM switch keeps the EDID of a monitor that it saw before.
- A real CRT EDID gives the rated range of the monitor: 611 of 632 CRT EDIDs give a lowest line rate of 30 kHz, and none gives less than 27 kHz. Every analog EDID with a lowest line rate of 15 or 16 kHz is a projector, a plasma, a KVM switch or a converter.
- Many CRT EDIDs are version 1.0 to 1.2 and have a valid range limits descriptor (237 of 274). The owner's Samsung class is EDID 1.2, 30 to 70 kHz, 50 to 160 Hz.
- i915 gives a DP connector the `subconnector` property `VGA` only while the connector is `connected`, and the status `unknown` for a VGA bridge with a monitor that gives no EDID.

## 2. The owner's decisions

T152, 2026-12-15:

1. **An unknown tube gets no signal.** An output on a wire with no usable EDID, and with no Screen type that the user chose, gets no signal and the tone of no signal. It stays there until the user sets the Screen type in `neptron.toml` on the FAT partition before a boot (`[display] monitor = "..."`). SSH with `neptronctl` is a second way. There is no choice with a pad or a keyboard: a pad can have a wrong mapping. No mode goes on the wire before the Screen type is set. After that, the normal guard applies: the named preset with the Keep prompt, as before.
2. **An EDID never allows a line rate under 30 kHz.** Only a Screen type that the user chose does. An EDID range that goes under 30 kHz (a projector, a plasma, a KVM switch, the EDID of a converter) is cut at 30 kHz.
3. **Old EDIDs count.** A valid EDID 1.0 to 1.2 with a range limits descriptor is used when it passes the rules of section 5.
4. **The EDID of a converter: use it, confirm once.** With `auto`, an EDID that comes through a converter is used, cut to the limits of the converter, and the dialog "Keep this picture?" opens at the first boot of that place. A revert or a timeout goes to no signal, never to 15 kHz.
5. **A DP connector that ends in a VGA converter is analog** in every rule that protects an analog connector: the `auto` output rule, the display wait and the output kind. Section 6 says how the status `unknown` is handled.

Revert, timeout, the blind recovery and safe mode at such a place also end in no signal, never 15 kHz. A user who chose a 15 kHz Screen type keeps the behaviour of before exactly.

## 3. Terms

- **Screen type.** The value of `display.monitor` (the row "Screen type" of the Display page). On a GPIO video board, the screen type of the board answer (`RunVideo::screen_type`), which the user declares with the board.
- **A chosen Screen type.** `display.monitor` names a preset that is installed (`Presets::get`). `auto`, `flat` and a name that no preset has are not a chosen line rate: `flat` chooses the panel path, not a line rate; a name with no preset is a typing error. The screen type of a declared board is a chosen Screen type.
- **A physical output.** The connector that the backend drives is in sysfs, and its type is not `Virtual`. A `Virtual` connector (`vkms`, `virtio-gpu`, the other drivers of a virtual machine) has no wire, so no tube can be on it. A run that opened no DRM display (`Runtime::drives_wire` is false: the desktop window, a test backend with no display hardware) has no wire either. The decision comes from the backend of the run, never from a missing fact: on a KMS run, a missing card (the launcher can pass the device as a bare number), a connector that sysfs does not show and a sysfs that cannot be read all count as physical. That is the safe reading.
- **A usable EDID.** The driven connector gives an EDID that builds a profile of its class (`profile_for_display`, with the rules of section 5): an analog EDID with a range at or above 30 kHz, or a digital EDID of a flat panel on a digital link. A digital EDID on an analog connector or behind an analog subconnector builds no profile, so it is not usable. On a converter path the EDID builds only a CRT profile (`profile_from_edid`), whatever its input bit says. A connector whose EDID builds no profile, or that gives none, has no usable EDID.
- **A converter path.** The driven connector is a digital type (not one of `ANALOG_CONNECTOR_KINDS`, not `DVI-I`), and one of these holds:
  - its `subconnector` is `VGA` or `DVI-A`;
  - its display gives an analog EDID (byte 0x14, bit 7 clear): an HDMI-to-VGA or DP-to-VGA adapter that passes the EDID of the monitor;
  - it is a `DP` connector whose status is `unknown` (section 6).

  `DVI-I` with an analog EDID, `DVI-A` and `VGA` are native analog outputs, not converters: the DAC is in the GPU and the DDC lines go to the monitor.

  A converter path is an analog path in every rule, whatever the EDID says: a digital EDID on it builds no CRT profile and is not usable (row 31), its output kind is analog, and its flat-panel profile for `flat` keeps only the modes at 30 kHz or more.

## 4. The rules

1. **No Screen type, no usable EDID: no signal.** On a physical output that is no TV, with no chosen Screen type and no usable EDID, the safe default and the wanted monitor are no signal: a CRT profile with no range (`Monitor::no_signal`) with the id `<setting>@no_screen_type`, for example `auto@no_screen_type`. The setting part keeps the value of `display.monitor` when the guard writes a revert (`Detected::monitor_setting`), so a revert never writes a line rate that the user did not choose. The cases:
   - `auto` with no usable EDID;
   - `flat` with no EDID that lists a mode;
   - a name that no preset has, with no usable EDID;
   - a digital connector (`HDMI-A`, `DP`, `DVI-D`) with no EDID. Such an output can be an HDMI-to-VGA adapter with no EDID, so it is not known to be digital.
2. **One display path.** No signal goes to the engine through the guard and `DisplayConfig::apply_to`, as in ADR 0027: the validator accepts no mode, and the engine turns the output off with `Display::blank`. The console mode of the kernel leaves the wire at the start of the run.
3. **The tone.** The tone of no signal is the cue of the blind recovery (880 Hz, 200 ms, `CUE_HZ`, `CUE_MS`). It plays each time an event of the guard puts no signal on the engine, as before, and once at each new boot that starts on no signal. A relaunch plays no tone. A boot whose guard record cannot be written starts in the safe default of the run and also plays one tone. The no signal of a safe default that gives no signal is the state that the run wants: the guard does not count it as a fault of the picture (`NO_PICTURE_LIMIT_NS`, `Guard::tick`), so no safe-mode event and no second tone follow. No new sound is added: the cue already means "the output is off on purpose", and a second sound for the same state would teach the user nothing more. A beep at each power-on, and the light of the monitor in power save, tell the user to set the Screen type.
4. **The log and the control socket say why.** The boot logs one line: `display: no Screen type is set and the display gives no usable EDID, so the output is off. Set [display] monitor in neptron.toml on the boot partition, for example generic_15 (a 15 kHz TV or arcade monitor) or pc_31_120 (a 31 kHz PC monitor).` `neptronctl video state` gives the profile id `auto@no_screen_type` (or `flat@...`, `<name>@...`), and `neptronctl log tail` gives the line. The Display page shows "No signal: set a Screen type" as the text of `auto` (`Detected::auto_text`).
5. **An EDID allows no line rate under 30 kHz.** `profile_from_edid` cuts the lowest line rate of the range to 30 kHz (`EDID_LINE_RATE_MIN_KHZ`). A range whose highest line rate is under 30 kHz builds no profile (`ProfileError::BelowLineRateFloor`). A flat-panel profile on an analog wire drops every listed mode under 30 kHz, whatever the input bit of its EDID says (`panel_profile_on_wire`): a VGA pin, an analog subconnector and a converter path are analog wires. When no mode stays, there is no flat-panel profile, and `flat` gives no signal. A chosen Screen type keeps its own ranges: the bound of a named preset (`display-guard.md`, "A named preset bounds the safe default") still takes the preset's 15 kHz ranges when the EDID has no part in common with them.
6. **A last known good needs a chosen Screen type for a line rate under 30 kHz.** With no chosen Screen type, the guard uses a last known good of the place only when every CRT range of it is at 30 kHz or more (`Detected::usable_last_known_good`). A 15 kHz entry stays in the record, unused. This covers the revert target of a prompt, a relaunch, the start after a hung prompt and another monitor during a run.
7. **A converter path with `auto` or `flat`.** The wanted monitor is the profile of the EDID (rule 5 applies). The safe default is no signal (`auto@no_screen_type`). So the boot opens the dialog "Keep this picture?" at the first boot of the place, and a Keep makes the profile the last known good of the place: the next boots open no prompt. A revert, a timeout, safe mode and the blind recovery go to no signal. The caps of the converter path have a lowest pixel clock of 25 MHz (`CONVERTER_PCLOCK_MIN_HZ`), the floor of an unknown converter (section 7).
8. **Safe mode and the blind recovery with no signal.** The guard opens the prompt of the wanted configuration in safe mode and at the blind recovery when the safe default is no signal (ADR 0027). When the wanted configuration is no signal too, there is nothing to try: the guard goes to the safe state on no signal with no prompt (`Guard::boot`, `Guard::recover`). The blind recovery reads the display again, and the app gives the guard the safe default and the wanted configuration of the display read now (`Guard::set_safe`, `Guard::set_wanted`), so a prompt never shows the monitor of the boot on another monitor. As a second guard, the blind recovery opens no prompt when the safe default is the no signal of rule 4.1 (`Monitor::lacks_screen_type`): the EDID can be gone with no hot plug event (a KVM switch, a read that fails), and nothing then names a line rate for the display on the wire. A converter path therefore gets no signal at the blind recovery, and the next boot, in safe mode, opens its prompt again (row 22). A converter EDID that appears during a run, on another monitor of the connector, also gives no signal with the tone: the replug opens no prompt (`Guard::replug`). The prompt comes at the next boot (row 12).
9. **Unchanged cases.** A chosen Screen type keeps every rule of `display-guard.md`: `generic_15` and `arcade_15` give 15 kHz with no new step; a fixed-frequency preset with no usable EDID gives no signal and the boot prompt (ADR 0027). A trusted flat panel on a digital link, a TV output, a GPIO video board and a `Virtual` connector keep their rules.
10. **A lost EDID.** One failed read of the EDID changes nothing: the picture and the detection stay. When the reads of the display watch agree that the EDID is gone with no disconnect in between (`Seen::EdidLost`, at `AGREEING_READS` reads in a row), the picture on the wire and the safe default stay, but the detection of the run drops the EDID. So a later change of a display setting proposes a monitor with no EDID, and no mode comes from the EDID that is gone. When the EDID of the same monitor reads again (`Seen::EdidBack`), the detection takes it again.

## 5. The EDID rules

`neptron-platform` parses the EDID. The parser stays strict: every block checksum, the header, the manufacturer id, the layout of the descriptors. The changes:

1. **Versions.** Version 1, revisions 0 to 4. A revision 0 to 2 takes the rules of 1.3 for the range limits descriptor: no rate offset flags, the timing formula byte 0x00 (default GTF) or 0x02 (secondary GTF) only.
2. **The first descriptor** is still a detailed timing in every revision (`EdidError::NoPreferredTiming`). EDID 1.0 to 1.2 did not require this. The rule stays, because the check of rule 4 needs the timings that the display gives, and a display that gives none has nothing to check its range against. Open question Q3.
3. **The bit "default GTF" (byte 0x18, bit 0)** must still be set for a CRT profile in every revision (`ProfileError::NotContinuous`).
4. **The range agrees with the detailed timings of the base block.** Each detailed timing of the base block that is not junk must lie inside the range, with a tolerance of 1 kHz on the line rate and 1 Hz on the field rate: the range holds whole units. A timing is junk when its active size is under 256x192 or its line rate is under 10 kHz (filler bytes give a "1x1, 9.96 kHz" timing). A timing outside the range makes the EDID give no CRT profile (`ProfileError::RangeDisagrees`): the EDID is wrong in some part, and NEPTRON cannot know which part. Example: the CTX EX951F gives 30 to 48 kHz and a preferred timing of 91 kHz.
5. **The pixel clock byte 0 or 0xFF** (byte 9 of the descriptor) means "not known", not a limit. The profile then has no pixel clock limit of its own (`u32::MAX`), and the caps of the GPU and the output bound the clock. A pixel clock above the video bandwidth of a CRT gives a soft picture; it does not stress the deflection.
6. **A false 1.4.** An analog EDID that claims revision 4 with a year of manufacture before 2006 (byte 0x11 plus 1990) gives no profile (`EdidError::FalseRevision`). EDID 1.4 came out in 2006, so the claim is false, and the meaning of the bits of 1.4 (rate offsets, the formula byte) cannot be trusted. Example: a ViewSonic A75f of 2000.
7. **The lowest line rate is cut at 30 kHz** (rule 4.5).
8. **Interlaced detailed timings are not checked** against the range in rule 4. The parser does not decode them: an interlaced descriptor gives its vertical values per field, and no profile uses them. This is safe: a check can only refuse an EDID, so a timing that is not checked leaves every other rule in place, the cut at 30 kHz included. An interlaced timing in the base block of an analog EDID is rare: it is the 1080i of a TV, which has a digital EDID.
9. **On a digital wire, the listed modes of a digital EDID are not cut at 30 kHz.** A digital EDID describes a flat panel or a TV on a digital link. Its scaler takes the mode; no deflection follows the line rate, so a wrong line rate gives "no signal" on the screen and no stress. A 480i or 576i mode of a TV (15.7 kHz) is a mode that the TV itself lists. On an analog wire the cut of rule 4.5 applies to every EDID: a digital EDID on an analog path (a converter with its own EDID, a VGA pin) builds no CRT profile, and its flat-panel profile for `flat` keeps only the modes at 30 kHz or more (row 30). So this rule never sends a 15 kHz mode of an EDID to a tube.

The parser of `neptron-kms` (`edid_base`, used for the class of a connector) takes the same revisions.

## 6. The connector class

`ConnectorClass::of_connector` (`crates/neptron-kms/src/connector.rs`) and `display_ready` (`apps/neptron/src/display_wait.rs`):

- A `DisplayPort` connector whose `subconnector` is `VGA` or `DVI-A` is analog. The open reads the subconnector of every `DisplayPort` and `DVI-I` connector.
- A digital connector whose display gives an analog EDID is analog.
- A `DP` connector with the status `unknown` is a converter path for `Detected`, whatever its EDID. Before the open no probe has run, so every `DP` reads `unknown`: the read before the open (`Detected::read_before_probe`, for the buffers and the caps of the open) gives such a connector the 25 MHz floor of a converter but classes its display by its EDID, as for a connector that is probed. The read after the open, with the probe done, applies the whole rule: a `DP` that still reads `unknown` is analog, and its digital EDID builds no profile (row 31). The caps of the open are then narrowed to the policy caps of that read before any mode is set. The kernel has no fbdev emulation, so no probe runs before the frontend, and every connector reads `unknown` until the forced probe of the display open. So the display wait counts a digital connector that reads `unknown` as a display, `DP` included: a DP panel must not wait 15 s (`DISPLAY_WAIT_MAX_NS`) at each boot. The open then takes only a connector that reads `connected` after its probe (`neptron_kms::choose`). i915 keeps `unknown` for a VGA bridge whose monitor gives no EDID; the `subconnector` is `Unknown` then, because the kernel sets it only while the connector is `connected`. So the `auto` output never takes it. A user who drives such an output names it in `[video] output`. It then has no usable EDID and no Screen type, so rule 4.1 gives no signal until the Screen type is set. With a Screen type, the converter path applies, with its 25 MHz floor.
- An `HDMI-A` connector with the status `unknown` keeps the rule of before: it counts as connected in the display wait, and the forced probe of the open decides. HDMI has a hot plug pin, and a converter on it gives `connected` or an analog EDID.

The output kind (`Detected::output`) is analog for every converter path, whatever the EDID says. On every other output the class of the display decides: CRT for an analog EDID or an analog subconnector, and an output with no EDID is analog.

## 7. The limits of a converter

- The lowest pixel clock of a converter path is 25 MHz (`CONVERTER_PCLOCK_MIN_HZ`), in `Detected::policy_caps` and `Detected::backend_caps`. The caps of the display after the open are narrowed to the policy caps (`neptron_kms::lowered_caps`), and the narrowing raises the lowest clock too, so the floor holds after the open for a converter that only the subconnector shows. At another monitor during a run and at the blind recovery, the run detects the display again, and the caps of the engine follow it by the same rule: `Detected::policy_caps` on the caps of the open, as a limit that only narrows them (`VideoEngine::limit_caps`, `neptron_video::limited_caps`). A converter that comes during a run so gets the floor at once. A converter that goes keeps the floor of the open until the next boot, because a limit never raises the caps of the open. It is the floor of HDMI and of the i915 native DAC, and the community finds that most active DP-to-VGA adapters refuse a lower clock. The policy reaches 15 kHz above it with super resolutions, as on the Intel DAC.
- The highest pixel clock is the lower of the GPU caps and the EDID limit. The DPCD of a DP branch can give a VGA maximum dot clock (offset 0x81). NEPTRON does not read the DPCD in this release, so every converter is an unknown converter. Open question Q4.

## 8. The decision table

Classes: **analog** is a native analog output (`VGA`, `DVI-A`, `DVI-I` with an analog EDID or none, a `DPI` with no board); **converter** is a converter path (section 3); **digital** is a digital connector with a digital EDID and no analog subconnector; **digital, no EDID** is `HDMI-A`, `DP` or `DVI-D` with no EDID that NEPTRON can use; **virtual** is a `Virtual` connector or a run that opened no DRM display.

"No usable" in the EDID column: no EDID, a broken EDID, a digital EDID on an analog path, a range under 30 kHz, a range that disagrees with its timings, a false 1.4. "PC EDID": an analog EDID of 30 to 70 kHz. "Low EDID": an analog EDID of 15 to 100 kHz (a projector or a KVM switch). "LKG": the last known good of the place in the record.

| # | Class | EDID | Screen type | Record | First mode on the wire | Prompt | Revert target |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | analog | no usable | `auto` | none | no signal, tone | no | (no signal) |
| 2 | analog | no usable | `auto` | LKG `generic_15` | no signal, tone; the LKG is not used | no | (no signal) |
| 3 | analog | no usable | `flat` | any | no signal, tone | no | (no signal) |
| 4 | analog | no usable | a name with no preset | any | no signal, tone | no | (no signal) |
| 5 | analog | no usable | `generic_15` | any | `generic_15` | no | `generic_15` |
| 6 | analog | no usable | `arcade_15` | none | `arcade_15` | yes | `generic_15` |
| 7 | analog | no usable | `pc_31_120`, `arcade_31`, `arcade_25` | none | the preset | yes, at every boot until kept | no signal, tone |
| 8 | analog | PC EDID 1.0 to 1.4 | `auto` | any | the EDID profile, 30 to 70 kHz | no | the EDID profile |
| 9 | analog | low EDID | `auto` | none | the EDID profile cut to 30 to 100 kHz | no | the cut profile |
| 10 | analog | PC EDID | `generic_15` | any | `generic_15` | no | `generic_15` |
| 11 | analog | PC EDID | `pc_31_120` | none | `pc_31_120` | yes | `pc_31_120` with the EDID clock limit |
| 12 | converter | PC EDID | `auto` | none | the EDID profile, floor 25 MHz | yes, at the first boot of the place | no signal, tone |
| 13 | converter | PC EDID | `auto` | LKG the EDID profile | the EDID profile | no | the EDID profile |
| 14 | converter | PC EDID | `auto` | LKG `generic_15` | the EDID profile; the LKG is not used | yes | no signal, tone |
| 15 | converter | no usable (`DP`, `unknown`, named) | `auto` | any | no signal, tone | no | (no signal) |
| 16 | converter | any | `generic_15` | any | `generic_15`, floor 25 MHz | no | `generic_15` |
| 17 | converter | PC EDID | `flat` | none | the panel modes of the EDID at 30 kHz or more | yes | no signal, tone |
| 18 | digital | panel EDID | `auto` or `flat` | any | the panel native mode | no | the panel native mode |
| 19 | digital, no EDID | none | `auto` | any | no signal, tone | no | (no signal) |
| 20 | digital, no EDID | none | `generic_15` | any | `generic_15` | no | `generic_15` |
| 21 | analog or digital, no EDID | no usable | `auto` | safe mode or 2 failed boots | no signal, tone | no | (no signal) |
| 22 | converter | PC EDID | `auto` | safe mode | the EDID profile | yes, at every boot until kept | no signal, tone |
| 23 | analog | no usable | `auto` | blind recovery | no signal, tone | no | (no signal) |
| 24 | converter | PC EDID | `auto` | blind recovery | no signal, tone (rule 4.8) | no | (no signal) |
| 25 | analog | PC EDID, then the EDID is lost (5 reads after a disconnect) | `auto` | any | no signal, tone (`Safe(OtherDisplay)`) | no | (no signal) |
| 26 | TV (`TV mode`) | none | any | any | the TV profile of `display.tv` | no | NTSC, or the first standard |
| 27 | board (`DPI`) | none | the board answer `15khz` | any | `generic_15` | no | `generic_15` |
| 28 | board (`DPI`) | none | the board answer `31khz` | none | the screen type of the board | yes, at every boot until kept | no signal, tone |
| 29 | virtual | none | `auto` | any | `generic_15` | no | `generic_15` |
| 30 | converter | a digital EDID that lists 720x240 and 1440x240 (15 kHz) | `flat` | none | the panel modes of the EDID at 30 kHz or more | yes | no signal, tone |
| 31 | converter (`DP`, `unknown`) | a digital EDID | `auto` | none | no signal, tone | no | (no signal) |
| 32 | converter (`DP`, subconnector `VGA`) | a digital EDID (the converter claims a digital input) | `pc_31_120` | none | `pc_31_120`, floor 25 MHz | yes, at every boot until kept | no signal, tone |

Rows 5, 6, 10, 16, 20 and 27 put a mode under 30 kHz on the wire. Each has a Screen type that the user chose (row 27: the user declares the board and its monitor answer). Row 29 has no wire. No other row sends a mode under 30 kHz. The table is the test `the_decision_table_of_the_tube_choice` in `apps/neptron/src/display/tests.rs`. It asserts the rule of this paragraph for every row.

## 9. Existing installs

An install of 0.1 or 0.2 with `display.monitor = auto` on a 15 kHz tube with no EDID got `generic_15` with no step. After the update it gets no signal and the tone until the user sets the Screen type.

A record can hold a 15 kHz last known good at the place of such a tube. Is that evidence that the user chose 15 kHz? The rule of this spec reads it as no evidence (rule 4.6):

- With `auto` and no EDID, `generic_15` was the safe default, so the boot confirmed it with no prompt, and no person checked the picture.
- A Keep needs a settled picture of the engine, not a person who sees it. A Keep pressed with no picture on the tube is possible.
- The record cannot say which monitor was on the wire when the entry was kept: the place of a display with no EDID is `none` for every such monitor.

So the update asks the owner of a 15 kHz tube with `auto` to set the Screen type once. Open question Q1 asks the owner to confirm this. The release notes and the website must say it.

## 10. TV outputs and GPIO boards

- **A TV output** (a connector with the `TV mode` property: composite on a Pi, the TV-out of an old PC) is classed by its property, before every rule of this spec. Its modes are the fixed modes of its standards; it never gets no signal for a missing Screen type. No change.
- **A GPIO video board** (`DPI` with a declared board) names its screen type from the board answer (`RunVideo::screen_type`), so it always has a chosen Screen type. Its place is `dpi-<board>-<answer>`. The `15khz` answer keeps `generic_15`; the `31khz` answer keeps no signal with the prompt (ADR 0027). No change.
- **A `DPI` connector with no declared board** (an overlay written by hand in `config.txt`) is an analog output with no EDID. With `auto` it gets no signal (rule 4.1). Before, it got `generic_15`.

## 11. Text for the user

### 11.1 The comment of `[display]` in the shipped `neptron.toml`

The files are `os/board/pc/neptron.toml` and `os/board/rpi/neptron.toml`. Each file has one source text, and a test holds the file byte for byte to it: the PC text is in `video-output.md` 2.7 ("The text of the PC"), and the Pi text is in `rgb-boards.md` 11.5 ("The text of the Pi with the boards"). This section gives no second copy.

The `monitor` line of `[display]` in both files:

- It says what the Screen type is, and when to set it: when the monitor gives no EDID.
- It says that with `auto` and no usable EDID, NEPTRON sends no signal and beeps once at each start.
- It lists the values, one row each: `generic_15`, `arcade_15`, `arcade_25`, `arcade_31`, `arcade_15_31`, `arcade_15_25_31`, `pc_31_120`, `pc_70_120`, `ntsc`, `pal`, `flat` and `auto`. Each value other than `flat` and `auto` is a preset in `data/monitors`.
- It gives the KVM note: a KVM switch can keep the EDID of a PC monitor, so a 15 kHz tube always needs the Screen type.
- The Pi file also says that the composite output uses `tv`, and that with a board the `monitor` line of `[video]` gives the class (rows 27 and 28 of the table, `screen_type_for`). The Pi file keeps its lines of `tv` and `tv_width`.

The test `each_commented_key_and_its_choices_are_accepted_by_the_schema` reads each value row and checks it against the schema and the presets. The prose lines between the key and its rows name no value.

### 11.2 Text for the manual and the website

**No picture and one beep at each start.** NEPTRON does not know the line rate of your monitor. The monitor gives no EDID, or the EDID is not usable, and no Screen type is set. A wrong line rate can harm a CRT, so NEPTRON sends no signal. To set the Screen type:

1. Turn the machine off. Put the boot card or the USB disk in a PC.
2. Open `neptron.toml` on the boot partition (FAT32).
3. Under `[display]`, write the line `monitor = "generic_15"` for a 15 kHz TV or arcade monitor, or `monitor = "pc_31_120"` for a 31 kHz PC monitor. The comment in the file lists the other values.
4. Put the card or the disk back and start the machine.

With SSH: `neptronctl settings set display.monitor global generic_15`. The dialog "Keep this picture?" then opens on the monitor: press Keep within 15 s.

**A KVM switch.** A KVM switch can keep the EDID of the monitor that it saw first, also on a native VGA port. A 15 kHz tube behind it then gets the EDID of a PC monitor. With a 15 kHz tube, always set the Screen type. `auto` is for a monitor that is wired straight to the machine.

**A monitor behind an adapter.** A monitor on a DP-to-VGA or HDMI-to-VGA adapter can give its EDID through the adapter. NEPTRON uses it, but the adapter can change it, so the first start at that place asks "Keep this picture?". Press Keep when the picture is good. With no answer, NEPTRON sends no signal.

### 11.3 The log

The line of rule 4.4. The text comes from `MonitorError::NoScreenType`.

### 11.4 An EDID that gives no profile

The driven connector gives an EDID that builds no profile (`ProfileError`): a digital EDID on an analog path, an EDID that does not parse, a range under 30 kHz, a range that disagrees with its timings, a false 1.4.

- **A chosen Screen type, `flat`, or a TV output.** No notice. The preset is the authority, and the EDID only narrows it (`bound::safe_for_preset`): an EDID with no profile narrows nothing, and the preset decides the modes. `flat` uses the panel modes of the EDID (rule 4.5); with no panel modes, the notice of 11.5 says so, and a second notice about the EDID would say that no Screen type is set, which is false. A TV output uses `display.tv`. The log gets one line with the reason, for support: `display: the EDID of DP-3 gives no profile (EDID of edid_sam_1057 describes a digital input, not an analog CRT); the Screen type pc_31_120 is used`.
- **`auto` or a name that no preset has.** The log line with the reason, and one notice. Its text says what happens and what to do:
  - on a physical output (rule 4.1, the output is off): "The EDID of DP-3 is not usable and no Screen type is set, so the output is off. Set the Screen type: [display] monitor in neptron.toml."
  - on a run with no wire (rule 4.1, the 15 kHz safe start): "The EDID of DP-3 is not usable and no Screen type is set, so the 15 kHz safe start is used. Set the Screen type in Settings > Display."

Each text has at most 200 characters (`NOTICE_MAX_CHARS`) for a connector name of up to 20 characters.

### 11.5 A Screen type that the run cannot use

The notice of a Screen type that gives no monitor (`MonitorError`, `GuardStart::wanted_error`) says what the run uses in its place, the safe default, and what to do:

- `display.monitor` names no installed preset: "The Screen type "{id}" is not installed, so ..."
- `flat` with no EDID that lists a mode: "The Screen type flat needs a display that lists its modes, so ..."

The end of the text is one of:

- the safe default gives no signal: "the output is off. Set the Screen type: [display] monitor in neptron.toml."
- the 15 kHz safe start: "the 15 kHz safe start is used. Set the Screen type in Settings > Display."
- the profile of the EDID: "the profile of the EDID is used. Set the Screen type in Settings > Display."

A text over 200 characters (a long id) is cut by `fit_notice`: the notice ends in "See the log.", and the log gets the whole text, one time per boot. A TV standard that the output does not offer keeps its text: the TV safe default is a standard of the output.

### 11.6 One time per boot

The display gives its notices with a cause: the notice or the log line of 11.4 (the connector, the hash of its EDID, and `notice` or `log`), the notice of 11.5 (the setting and the error), and the notices of a flat panel that the system cannot drive at its native mode (the text of the notice). Each run of a boot detects the display again: the first run, each game launch, each return to the game list and a restart of the launcher. Only a run of the game list shows the notices of the display and writes their log lines, and only for a cause that no earlier run of this boot showed. A game run shows none and records none: the player can play a whole game with no quick menu, so a notice in it can go unseen, and the next list run shows it. The record of the causes is `run/display-notices.toml`, in the RAM run folder, so a new boot shows each notice again. Another monitor gives another EDID and so another cause: a later run of the boot shows its notice. A change of the Screen type in the boot, from a preset to `auto`, changes the cause of 11.4 from `log` to `notice`, so the notice shows.

The list run records the causes only at the end of its boot, after the notices are in the run. A boot that stops before (an error after the detection) records nothing, so the next run shows the notices.

## 12. The code

- **Decide in pure code.** `neptron-platform`: the EDID rules (section 5). `apps/neptron/src/display.rs`: `Detected` gets `no_wire` (a `Virtual` connector, or `Runtime::drives_wire` false through `Detected::with_wire`) and `converter`; `safe`, `monitor`, `usable_last_known_good`, `auto_text`, `policy_caps` and `backend_caps` take them. `Detected::guard_start` makes what the boot gives the guard. The blind recovery gives the guard the wanted configuration of the display read again. `neptron-video`: `Monitor::no_screen_type` and `Monitor::lacks_screen_type`; the guard opens no prompt for a wanted configuration that gives no signal, and none at the blind recovery on the no signal of rule 4.1; `Guard::set_wanted`. `neptron-kms`: the connector class, and `lowered_caps` keeps the floor.
- **Execute in the backend.** No backend change: no signal is a blank, as in ADR 0027.
- **The hard rails do not change.** The validator does not change. The rules only choose the profile that the validator gets.
- No new crate, no new dependency, no `unsafe`.

## 13. Tests

- `neptron-platform`: an EDID 1.2 with a range descriptor builds a profile; an EDID 1.0 and 1.1 too; a revision 5 is refused; a range under 30 kHz is cut; a range whose top is under 30 kHz builds none; a detailed timing outside the range refuses the profile; a junk timing is skipped; the clock byte 0 and 0xFF give no limit; a false 1.4 of 2000 is refused, a true 1.4 of 2008 is taken; an analog panel list drops a mode under 30 kHz.
- `neptron-kms`: a DP with the subconnector `VGA` is analog; a digital connector with an analog EDID is analog; `edid_base` takes revisions 0 to 4.
- `apps/neptron` display wait: a digital connector with `unknown`, `DP` included, is a display, and the open decides; a digital connector with an analog EDID is analog.
- `neptron-video` guard: safe mode and the blind recovery with no signal in both the safe default and the wanted configuration open no prompt; the blind recovery on the no signal of rule 4.1 never tries the monitor of the boot; it tries the wanted configuration that the app gave last.
- `apps/neptron` `Detected`: the decision table (section 8) as a table test; `auto`, `flat` and an unknown name with no EDID give no signal with the id `<setting>@no_screen_type`, and a revert writes the setting back; a `Virtual` connector and a run with no DRM display keep `generic_15`, and a KMS run with no card or no sysfs entry is physical; the decision table runs through the real guard (`Guard::boot`, `Guard::recover`, `Guard::replug`); a last known good with a flat-panel mode under 30 kHz or a TV profile is not used with no chosen Screen type; a converter path has the floor of 25 MHz; a 15 kHz last known good is not used with no chosen Screen type.
- `neptron-kms`: `lowered_caps` raises the lowest clock to that of the limit.
- `apps/neptron` app tests: a boot on a VGA output with no EDID and `auto` blanks the output, plays the tone once (200 ms of the 880 Hz square wave) and logs the line; a relaunch and a start after a hung prompt play no tone; the EDID lost behind a KVM switch with no hot plug event gives no signal at the blind recovery; with `generic_15` it shows the 15 kHz picture as before; a converter EDID opens the boot prompt and its revert blanks the output.
- `apps/neptron` notices (11.4 to 11.6): a `DP` connector with the subconnector `VGA` or `Unknown` and a digital EDID, with `pc_31_120`, shows no notice in the first run, after several pages, in a game and after a return to the list; a change to `auto` in the boot shows the notice; with `auto` and an EDID that gives no profile, exactly one notice per boot, however many runs and pages; a new boot shows it again; a cause that first comes in a game run shows in the next list run; the notice of a panel that does not fit and the notice of a Screen type that is not installed show once per boot too; a boot that stops after the detection records no cause; a `DP` that reads `unknown` with a digital EDID and `auto` gives no signal and one notice (row 31). `Detected`: a DP panel that reads `unknown` before the open and `connected` after keeps its digital caps, its buffers and its native mode, with no panel-fit notice; a DP that reads `unknown` before and after the open stays row 31.

## 14. Lines for `docs/hardware-checklist.md`

- A 31 kHz PC monitor with its DDC pins cut (or a VGA cable with no pin 12 and 15), `auto`: no signal, one beep, the log line; then `pc_31_120` in `neptron.toml`: the boot prompt, Keep.
- A DP-to-VGA converter with a PC CRT (the bench SyncMaster 750s): the first boot opens the prompt; Keep; the next boot opens none; the log has the subconnector and a lowest clock of 25 MHz.
- The same converter with no monitor EDID (an RTD2166 that sends its own EDID, or an EDID-less monitor): what `status`, `subconnector` and `edid` read; the output stays off with `auto`.
- A KVM switch between the PC and the CRT, with `auto`: the EDID that the KVM gives, the profile id, and the lowest line rate (30 kHz or more).
- A 15 kHz tube with `generic_15` named: the same picture as before T152, with no new step.
- A monitor whose EDID arrives as digital through a DP-to-VGA converter (the bench SyncMaster 750s), with `pc_31_120`: no notice in the menus, after a game or after a restart; the log has the line of 11.4 one time per boot.

## 15. Questions for the owner

| Id | Question | Default in the code | How to change |
| --- | --- | --- | --- |
| Q1 | Does a 15 kHz last known good of an install with `auto` count as a chosen Screen type? | No (section 9): such an install gets no signal until the Screen type is set | Let `Detected::usable_last_known_good` take any entry with `auto`, and give the safe default of the entry at boot |
| Q2 | Does a digital connector with no EDID (HDMI with a failed EDID read) get no signal? | Yes (rule 4.1, row 19): it can be an adapter to a tube | Give it the 15 kHz safe start, as before |
| Q3 | Does an EDID 1.0 to 1.2 with no detailed timing first count? | No (section 5.2): with no timing the range cannot be checked | Allow it for revisions 0 to 2 and skip the check of 5.4 |
| Q4 | Does NEPTRON read the DPCD of a DP branch for the VGA maximum clock and the chip? | No: every converter is unknown, floor 25 MHz, the EDID maximum | A later task: read `/dev/drm_dp_aux*`, offsets 0x80 to 0x8F and the branch OUI |
| Q5 | Does a `DPI` connector with no declared board get no signal with `auto`? | Yes (section 10) | Give it `generic_15` |
