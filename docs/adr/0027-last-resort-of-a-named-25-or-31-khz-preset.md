# 0027: The last resort of a named 25 or 31 kHz preset with no usable EDID

- Status: accepted (owner, 2026-12-03, OP-133 point 3)
- Status: extended by 0037 (2026-12-15): no signal is also the safe default of a display with no chosen Screen type and no usable EDID
- Date: 2026-12-03
- Task: N04

## Context

A named preset bounds the safe default (`docs/spec/display-guard.md`, "A named preset bounds the safe default", ADR 0013). When the preset has no range under 19 kHz and the display gives no usable EDID (no EDID, a panel EDID, or an analog EDID with no part in common), the safe default is `generic_15`. Examples: `arcade_25`, `arcade_31`, `pc_31_120` and `pc_70_120`. This safe default is the picture of:

- an unanswered boot prompt (the revert target, when the place has no last known good);
- `Safe(FailedBoots)` and `Safe(Recovery)` at each later boot;
- the blind recovery (Select + Start for 5 s);
- `Safe(NoValidMode)` and `Safe(OtherDisplay)`.

The spec gives the reason: "A 15 kHz signal on a PC monitor gives no picture and harms nothing. Harm ranks above no picture." `05-crt-safety-model.md` of the first definition (in the git history before 2026-12-22) says the same of the first boot of an unknown display: "A 31 kHz monitor shows "out of range" harmlessly." No document gives a source for this. OP-116 point 2 and OP-133 point 3 ask for the facts first.

The owner's bench CRT is a Samsung SyncMaster 750s, a 31 kHz PC CRT with an on-screen display (OP-117). It is not a fixed-frequency chassis.

### Facts

"Verified" means that the research step of task N04 opened the page and read the claim there. "Not verified" means a search result or a forum snippet that nobody opened. Nobody checked a claim on hardware.

**The line output stage at a lower line rate than its design**

| # | Fact | Source | Status |
| --- | --- | --- | --- |
| F1 | At a lower line frequency the horizontal output transistor (HOT) conducts longer, so its collector current reaches a higher peak. Multi-frequency monitors change the base drive for each frequency band. | Sencore Tech Tip TT223, "Understanding the HA2500's horizontal driver test", https://xdevs.com/doc/Sencore/Sencore_Tech_Tips/TT223%20-%20Understanding%20The%20HA2500s%20Horiz%20Driver%20Test.pdf | verified |
| F2 | A base drive that does not match the line frequency adds dissipation and heat in the HOT. | Same as F1 | verified |
| F3 | The B+ voltage, the inductance of the yoke and flyback, and the conduction time of the HOT set the current. The retrace capacitor limits the flyback pulse. | Sencore Tech Tip TT236, "Understanding horizontal output stages of computer monitors", https://xdevs.com/doc/Sencore/Sencore_Tech_Tips/TT236%20-%20Understanding%20Horizontal%20Output%20Stages%20of%20Computer%20Monitors.pdf | verified |
| F4 | The peak of the retrace pulse depends on the supply voltage and on the ratio of retrace time to trace time. | US patent 6222329 B1 (Sony), https://patents.google.com/patent/US6222329B1/en | verified |
| F5 | IBM XGA-2 monitors (39.4 kHz) that owners ran at 31.5 kHz blew their HOT, one after some time and one almost at once. The FAQ gives the causes: a slow failure is a bad base drive or, more rarely, a saturated flyback core; a fast failure is a too high collector pulse. | S. Goldwasser, "TV and monitor deflection systems" (repair FAQ), https://repairfaq.org/sam/deflfaq.htm | verified |
| F6 | The same FAQ says a too high line frequency is usually not harmful on such monitors, that one too long line can be enough to blow the HOT, and that the sync can lock to a submultiple of the line rate. It names the mode change as a large cause of failures of multi-frequency monitors of 1991 to 1994. | Same as F5, section on monitors driven at the wrong horizontal frequency | verified |
| F7 | Some monitors fail with too low a scan rate, or with an absent or corrupted signal. One monitor blew its deflection at a wrong timing of a fraction of a second at the power-on self-test of a PC. | S. Goldwasser, "Monitor repair FAQ", https://www.repairfaq.org/sam/monfaq.htm | verified |
| F8 | Fixed-frequency monitors can have no high-voltage regulation. A scan rate out of range can give more radiation, X-rays included. The text is about rates above the range. | XFree86 Video Timings HOWTO, "Overdriving your monitor", https://www.iitk.ac.in/LDP/HOWTO/XFree86-Video-Timings-HOWTO/overd.html | verified |
| F9 | An autosync deflection controller (Philips TDA4856) has a soft start of the horizontal drive, an X-ray protection input, and blanks while its PLL is not locked. | TDA4856 data sheet, https://manualmachine.com/philips/tda4856/5138021-datasheets | not verified |

From F1 to F4 the author of this ADR infers, with no source that says it in these words: in a fixed-frequency chassis the B+ and the retrace time are fixed, so a line about twice as long (15.7 kHz into a 31.5 kHz chassis) gives about twice the peak current in the HOT and the yoke, a higher flyback pulse and a higher EHT, and a base drive too small for that current. F5 is a measured case in that direction, at a smaller step (39.4 to 31.5 kHz).

**Fixed-frequency and tri-sync arcade monitors**

| # | Fact | Source | Status |
| --- | --- | --- | --- |
| F10 | The Wells-Gardner K7000 is a 15 kHz monitor (15.1 to 16.8 kHz), not a tri-sync. Its horizontal oscillator free-runs near its design rate. A hold-down circuit stops the oscillator when the high voltage rises too far, until the power is removed. | Wells-Gardner K7000 service manual, https://www.arcade-museum.com/manuals-videogames/W/Wells-Gardner-Service-Manual-For-K7000--163000103.pdf | verified |
| F11 | The Wells-Gardner D9200 data sheet gives a horizontal sync of 15.75 to 31.5 kHz and says nothing about protection. | D9200 data sheet, https://crucial-goat-dev.10web.cloud/wp-content/uploads/2016/08/D9200_27_33.pdf | verified |
| F12 | The D9200 shows a "No Signal" message, and its troubleshooting sheet has a "shut down" symptom, so it has a protection path. The sheet does not say what starts it. | D9200 troubleshooting sheet, https://www.arcade-museum.com/manuals-monitors/D9200-Troubleshooting.pdf | verified |
| F13 | The D9200 locks only near 15.75, 25 and 31.5 kHz and shows "OUT OF RANGE" between them. | BYOAC forum, https://forum.arcadecontrols.com/index.php/topic,168241.0.html, and Easy MAMECab, https://easymamecab.mameworld.info/html/d9200.htm | not verified |
| F14 | A forum user says that 15 kHz into a 31 kHz arcade monitor blew its HOT, and calls it common. No data. | BYOAC forum, https://forum.arcadecontrols.com/index.php/topic,68642.0.html | not verified |
| F15 | Forum users say that most arcade monitors have no sync protection. The claim is about 31 kHz into a 15 kHz monitor. | BYOAC forum, https://forum.arcadecontrols.com/index.php/topic,7996.0.html | not verified |
| F16 | No text was found for the Hantarex MTC 9110 and Polo, the Nanao MS-9, MS-2930 and MS-2931, or the Toshiba and Sega 24 kHz chassis about a signal out of range. | Research of task N04 | open |

**PC CRTs**

| # | Fact | Source | Status |
| --- | --- | --- | --- |
| F17 | A fixed-frequency VGA monitor (Compaq) had its horizontal circuit damaged, again after a repair; the author suspects the mode tests. An NCR monitor blew capacitors during frequent mode changes. | FreeVGA, "Hardware recommendations", https://www.scs.stanford.edu/09wi-cs140/pintos/specs/freevga/hardrec.htm | verified |
| F18 | A wrong scan rate can overstress a fixed-frequency monitor: some shut down, many fail. A contributor in the same document saw no damage on an IBM fixed-frequency monitor at rates out of range. | S. Goldwasser, "Fixed frequency monitors", https://www.repairfaq.org/sam/ffmon.htm | verified, contested inside the source |
| F19 | Some newer monitors have protection, but the text says not to rely on it. Older multisync monitors with one transformer have little protection. | XFree86 Video Timings HOWTO, as F8 | verified |
| F20 | A monitor with a deflection processor refuses to sync on a frequency it does not support. | S. Goldwasser, as F5 | verified |
| F21 | Some multisync monitors (NEC MultiSync 3D, 15.5 to 38 kHz) take 15 kHz as a designed mode. | https://crtdatabase.com/crts/nec/nec-jc-1404hma | not verified |
| F22 | No source was found for the IBM 8512 and 8513 at 15 kHz. | Research of task N04 | open |

**No signal**

| # | Fact | Source | Status |
| --- | --- | --- | --- |
| F23 | With no horizontal sync the deflection free-runs, and no standard says what each power-save state turns off. | Bob Myers, quoted in the Monitor repair FAQ, as F7 | verified |
| F24 | A free-running oscillator runs near the design rate of the chassis (F10). | K7000 service manual, as F10 | verified |
| F25 | An absent or corrupted signal has blown some poor designs (F7). The FAQ names no model; the cases it gives are transitions and glitches, not a steady absence of sync. | Monitor repair FAQ, as F7 | verified |

**What the facts say**

- No source supports "15 kHz harms nothing" for a fixed-frequency 25 or 31 kHz chassis or for an old fixed-frequency VGA monitor. The physics (F1 to F4) and one measured case (F5) point the other way: a longer line stresses the HOT of a chassis that cannot adapt its drive.
- The claim holds for a monitor with a deflection processor or out-of-range detection (F9, F12, F20): it blanks or shuts down. The SyncMaster 750s is such a monitor.
- No signal lets a chassis free-run near its own rate (F23, F24). It is the lowest-risk state that the sources describe, with the caveat of F25.
- The step from no signal to a mode, and from one mode to another, is a moment of risk of its own (F6, F7, F25).

## Options

### A. Keep 15 kHz (`generic_15`), as today

- A wrong preset on a 15 kHz tube (for example `arcade_31` named on a consumer TV) gets a picture after an unanswered prompt.
- A right preset on a fixed 25 or 31 kHz chassis with no EDID (most arcade monitors) gets 15 kHz for as long as the run stays in that state: after a missed Keep, in safe mode, and after the blind recovery. F1 to F5 say this can harm it. The user sees no picture, so nothing tells them.
- On a monitor with protection (the 750s) it gives "out of range", as the spec says.

### B. The lowest standard mode of the preset itself

- A right preset gets a picture in every fallback. The policy and the validator already make such modes.
- A wrong preset on a 15 kHz tube gets 31 kHz after an unanswered prompt, and in safe mode at every boot, with no end. This is the case the arcade sources call dangerous (F15), and it is the reason of ADR 0013 and of the bound of the named preset. The prompt already sends the preset for at most 30 s; option B makes that time unbounded.

### C. No signal, with the recovery tone

- The output is off (`Display::blank`, ADR 0007): no sync for any display. A fixed chassis free-runs near its own rate (F23, F24).
- The user hears the tone and sees nothing. A right preset gets no picture after a missed Keep, until the next boot prompt; a wrong preset gets no picture instead of a 15 kHz picture.
- It needs a way back with no picture. Today a record in safe mode starts every boot in the safe default; with option C that is no signal at every boot. So option C needs one of these:
  - each boot of a named fixed preset with no EDID opens the boot prompt for the preset again, also in safe mode, and goes back to no signal with no answer;
  - or the blind recovery hold, in that state, tries the preset under a prompt.
- On a monitor with protection, no signal and 15 kHz look the same: no picture.

## Recommendation of the proposal

Option C, for a named preset whose every range is at 19 kHz or more, when the display gives no usable EDID. The bound of the named preset and every other case stay as they are: a preset with a range under 19 kHz keeps that range as its safe default, and `auto` with no EDID keeps `generic_15`.

The way back: every boot with such a preset opens the boot prompt for the preset, also when the record is in safe mode. The boot prompt plays no tone; the tone plays when the output goes to no signal. Silence goes back to no signal. So a right preset gets its picture at each boot for the 15 s window and the user can keep it; a wrong preset gets at most the 30 s of the prompt at each boot, as today, and no signal after.

Reasons: the facts give no support to option A for a fixed chassis, and some evidence against it. Option B removes the time bound of the one case that all sources agree is dangerous. Option C is the only state that no source names as harmful in steady use. Its cost is usability, not safety.

## Decision

The owner accepted option C on 2026-12-03 and answered questions 1 to 5 of the proposal with yes:

1. For a named preset with no range under 19 kHz and no usable EDID (no EDID, a panel EDID, or an analog EDID with no part in common with the preset), the safe default is no signal with the recovery tone, not 15 kHz. A preset with a range under 19 kHz keeps the rule of the bound of the named preset.
2. In that state the boot prompt for the preset opens at every boot until the user keeps it, also in safe mode.
3. The blind recovery in that state opens the prompt of the preset again: 15 s from its first settled frame, then no signal.
4. The rule holds for the PC presets and the arcade presets: every preset with no range under 19 kHz.
5. The documents tell the owner of a fixed-frequency monitor to name the preset (`docs/spec/display-guard.md`, "Advice for a fixed-frequency monitor", and `apps/neptron/README.md`).

Question 6 (the words of the definition on "out of range") has no answer. The definition is not changed here.

The design (`docs/spec/display-guard.md`, "No signal for a fixed-frequency preset"):

- No signal is a monitor profile: a CRT profile with no range (`Monitor::no_signal`), id `<preset>@no_signal`. It goes through the one display path: the guard gives it to the engine as any configuration. The validator accepts no mode for it, so no mode reaches the hard rails, and the engine turns the output off with `Display::blank` (ADR 0007). The engine also blanks a decision with no winner when no mode of its own is on the wire, so the console mode of the kernel leaves the wire at the start of a run. No contract changes: `Display::blank` exists, and the KMS backend does not change.
- The app plays the recovery tone each time the guard puts no signal on the engine.
- The frame loop runs with no picture, paced by the clock. Keep needs a picture, so nothing can be kept with no signal.
- A revert to no signal writes no setting, so the settings keep the preset and the next boot asks again. A Keep makes the preset the last known good of the place and ends safe mode, so the next boots need no prompt.

## Consequences

- `Detected::safe` gives no signal for that case. The guard opens the prompt of the preset in safe mode and at the blind recovery when its safe default is no signal.
- The tests of "A named preset bounds the safe default" change for `arcade_31`, `arcade_25` and the PC presets with no usable EDID. A test checks that an EDID inside the preset never gives no signal: the owner's own 31 kHz monitor has such an EDID.
- The boot-check golden of tier 3 does not change: it runs with no named preset.
- A hardware check on a fixed 31 kHz arcade monitor is needed before a release says that it is supported (`docs/hardware-checklist.md`).

## Alternatives

The options A and B above. A probe of the monitor (the blind probe of the safety model) needs a person at the screen, so it does not help an unanswered prompt or safe mode.
