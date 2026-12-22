# Monitor safety

A wrong signal can damage a CRT. This page is the CRT safety model: it gives every layer that protects the monitor, as it is built, and says what no layer covers. The detail is in the specs that it names. Where this page and `docs/spec/tube-choice.md` or `docs/spec/display-guard.md` differ, the spec is right.

A change to a limit, a layer or the commit path is sensitive work: it needs two reviews (rule 7) and an ADR (rule 18). It is never weakened to get a green run (rule 11).

## The rule

Only a `ValidatedMode` can reach the display, and only `neptron-safety` can make one. So code that goes around the validator does not compile.

## The layers

| Layer | What it does | Where |
| --- | --- | --- |
| 1. The type | `Display::set_mode` takes a `ValidatedMode`. Its fields are private, and `validate` is its only constructor | `crates/neptron-safety`, `crates/neptron-backend` |
| 2. The range checks | The line rate, the field rate, the number of lines, the sync pulses and their polarity, the porches, the pixel clock, the size and the interlace against the monitor profile and the GPU. The engine checks the mode again after the driver gives it back | `crates/neptron-safety/README.md` |
| 3. The hard rails | Absolute limits for each class of line rate. No setting and no CRT profile can widen them | See "The hard rails" |
| 4. Keep or revert | A change of the monitor or of the TV standard shows "Keep this picture?" and goes back with no answer | Flow 03, ADR 0013 |
| 5. Last known good | The last kept monitor of each place (connector and monitor) is stored apart from the settings. Two failed boots in a row start safe mode | Flow 03, ADR 0013 |
| 6. Blind recovery | Select and Start, held for 5 s, give the safe picture with no need to see anything | See "Ways back" |
| 7. The launcher | It keeps the DRM descriptors open, so the last mode stays on the wire when the frontend ends. It ends a frontend that hangs in a game (no heartbeat for 15 s) or with the question open (10 s after its deadline). It does not end a hang in the menus with no question open | `apps/neptron-launch/README.md` |
| 8. The silent kernel | No framebuffer console, no fbdev emulation, no virtual terminal. The kernel sets no mode of its own | `os/board/pc/video.config`, `os/board/rpi/video.config` |

After a crash, the new frontend does not repeat the last mode. It decides again from its first frame, and the guard counts the start as a new boot.

## The hard rails

The build of `neptron-safety` makes them from the presets in `data/monitors`: for each class, the widest value among the presets of that class.

| Class | Line rates of the class |
| --- | --- |
| 15 kHz | under 19 kHz |
| 25 kHz | from 19 kHz to under 28 kHz |
| 31 kHz | from 28 kHz to under 40 kHz |

- From 40 kHz up there is no rail. The monitor profile, from the EDID or from the chosen preset, is the only limit (OP-017).
- A flat-panel profile has no rail: the mode must be one of its listed modes, field for field (OP-016).
- A TV profile takes only the two modes of its standard, and they must also pass the rails (ADR 0012).
- No switch turns the validator off (OP-066).

`crates/neptron-safety/README.md` has every value. A test pins each one, so a changed preset cannot move a rail unseen.

## Which signal a monitor gets first

NEPTRON never guesses the line rate of an unknown tube (ADR 0037).

| What NEPTRON knows | First signal |
| --- | --- |
| A Screen type that the user chose | The modes of that preset. The question opens until the user keeps the preset on this monitor, and the way back is a picture inside the preset or no signal. One case has **no question**: a preset that is its own safe default. With no usable EDID, or with an EDID that has no part in common with it, that is `generic_15`, and a preset with only 15 kHz ranges that does not hold `generic_15` |
| Nothing: no Screen type, and no usable EDID | **No signal**, and one tone when the output opens. The user sets `[display] monitor` in `neptron.toml`. A VGA CRT with no EDID also needs `[video] output`: with no named output no display opens, and no tone plays |
| A CRT with a usable EDID | The range of the EDID, never under 30 kHz. Only a Screen type can allow a lower line rate |
| A CRT behind a DP-to-VGA or HDMI-to-VGA converter, with a usable EDID | The same range, with the question at the first boot. No answer gives no signal |
| A flat panel on a digital link | A mode that the panel lists, with no question |
| Composite on a Pi | The TV standard of the settings, NTSC at first. These are broadcast timings: a wrong standard gives a rolling or grey picture, not damage |

`docs/spec/tube-choice.md` has the full table. A 25 or 31 kHz preset with no usable EDID never falls back to 15 kHz: its way back is no signal (ADR 0027).

**The output.** A connector that `neptron.toml` names wins. With no name, NEPTRON takes a connected display: an analog one first for a CRT, a digital one first for a panel. A VGA connector that gives no EDID is used only when it is named, because the kernel cannot tell that a monitor is there. On a Pi, composite is used when no HDMI display answers in 3 s, or when it is named. A GPIO board is never tried on its own: the user names the board and its monitor, because pins that drive an unknown board can do harm. See `docs/spec/kms.md`, `docs/spec/video-output.md` (ADR 0032) and `docs/spec/rgb-boards.md`.

**A new monitor during a run.** NEPTRON looks at the connector once a second. A monitor that it does not know gets its safe picture. A CRT with no EDID in place of another CRT with no EDID cannot be seen.

## Keep or revert

| Limit | Value | Constant |
| --- | --- | --- |
| Time to answer, from the first settled frame | 15 s | `CONFIRM_WINDOW_NS` |
| A change that gives no valid picture | 1 s | `NO_PICTURE_LIMIT_NS` |
| A chain of changes with no answer, from the first one | 30 s | `PENDING_LIMIT_NS` |
| A picture that makes a boot good | 3 s | `GOOD_BOOT_PICTURE_NS` |
| Failed boots before safe mode | 2 | `SAFE_MODE_FAILED_BOOTS` |

The constants are in `crates/neptron-video/src/guard.rs`. A failed boot is a run that ended abnormally before a good picture; a planned restart never counts. On a kept monitor, a change of the picture mode, the refresh rate or the TV width asks nothing, because every mode it can give is inside the limits of that monitor. The output is not under keep or revert: ADR 0032 gives the reason.

When the frontend hangs with the question open, the launcher ends it 10 s after the deadline, and the next start shows the picture from before.

## Ways back from a black screen

1. **Wait.** A change goes back with no answer.
2. **Hold Select and Start for 5 s.** The safe picture comes back with a tone. In a game the quick menu opens first, after 0.5 s. No button layout of a game changes these two buttons (ADR 0040). The next boots stay in safe mode until the user keeps a picture.
3. **Hold them from power-on.** This also sets the video output back to `auto`, removes the monitor answer of a GPIO board, and restarts. When the output is `auto` already, it is way 2: nothing is written and nothing restarts. On a PC, `docs/spec/video-output.md`, section 5, says when the hold must start.
4. **Edit `neptron.toml`** on the boot partition with another computer: `[display] monitor`, and also `[video] output` for a VGA CRT with no EDID.

Where the safe picture is "no signal", ways 1 and 2 end in no signal too. With a fixed-frequency preset (no range under 19 kHz), way 2 first shows the preset for 15 s, and the user can keep it in that time. Way 4 is then the way out.

## What software cannot fix

- **The firmware of a PC.** From power-on until the first mode of the frontend, the firmware and the boot loader send 31 kHz or more. A monitor that takes only 15 kHz must be off or disconnected in that time, or be behind an adapter that blocks a signal above 15 kHz, such as an Ultimarc J-PAC. The fast-boot option of the firmware makes the time shorter. The GPIO pins of a Pi are expected to send no sync before NEPTRON sets a mode. Nobody has measured this (`docs/hardware-checklist.md`, C1), and it says nothing about HDMI or composite.
- **A wrong Screen type.** The rails stop a bad profile, not the choice of the wrong preset (OP-019).
- **The wire.** NEPTRON checks what it asks for and what the driver says it set. Only a measurement shows what the DAC sends (`docs/hardware-checklist.md`).

## Not built

- **The launcher does not blank the output.** The plan was to stop the firmware signal about a second after the kernel starts, when the profile is a 15 kHz one or the display is unknown. Today that signal stays until the first mode of the frontend (OP-077).
- There is no probe that tries signals on an unknown display, and none is planned: it is against ADR 0037.

## Burn-in

A still picture can mark a tube. After five minutes with no input, in the menus or in a paused game, a screensaver shows: black, with a small moving `NEPTRON`, and no colour channel above 75 %. It never starts during play and it does not change the mode. Two settings control it: `display.screensaver` and `display.screensaver_minutes` (`docs/spec/screensaver.md`).

## Tests that guard the rule

- Random modes against every preset, and random sources through the policy: each result validates or is refused with a reason (`crates/neptron-safety/tests`, `crates/neptron-modeline/tests`).
- Goldens of known systems, so a new Switchres or a changed policy shows as a difference.
- Scripted scenes of the guard with a fake display and a simulated clock: no answer, no picture, failed boots, blind recovery (`crates/neptron-video/tests`, `apps/neptron/tests`).
- The real kernel path on a virtual display (timing check 7, `docs/testing.md`).
