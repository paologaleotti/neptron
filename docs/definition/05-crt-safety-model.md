## CRT safety model

The rule is structural: the only function that can program a display mode accepts a `ValidatedMode`, and only the safety crate can construct one. Bypassing validation is a compile error, not a code-review finding.

| Layer | What it does |
| --- | --- |
| 1. Type gate | `neptron-safety::validate(mode, profile, gpu_caps) -> Result<ValidatedMode, Rejection>`. `neptron-kms` takes `ValidatedMode` only. |
| 2. Range checks | Horizontal and vertical frequency, total lines, sync pulse width, minimum porches, pixel clock, interlace allowed. Checked again on the values after pixel-clock rounding, because the hardware rarely hits the requested clock exactly. |
| 3. Hard rails | Compiled-in absolute limits per profile class (15, 25, 31 kHz) that no user setting or custom profile can widen without an explicit expert switch. A build step generates them: a class is a line-rate band (15 kHz class under 19 kHz, 25 kHz class from 19 to 28 kHz, 31 kHz class from 28 to 40 kHz), and its limits are the widest values among the shipped Switchres presets in that band. Above 40 kHz the limits come from the monitor's EDID. |
| 4. Confirm or revert | Any user-initiated change to output, profile or geometry applies for 15 seconds, counted from the first settled frame of the change. No button press means automatic revert. A change that gives no valid picture reverts after 1 second, and a chain of unconfirmed changes reverts at most 30 seconds after the first one. On a confirmed monitor, a picture style, refresh policy or TV width change opens no dialog: the validator still accepts every mode it can give (ADR 0013). |
| 5. Last known good | The last confirmed configuration is stored separately from user settings. A boot is failed when the run ends abnormally before a settled picture held for 3 seconds, in the confirmed configuration or a safe state. Two failed boots in a row trigger safe mode. A planned relaunch never counts. A boot on an EDID flat panel on a digital link with `display.monitor` at `auto` or `flat`, on a TV output, or on the safe default needs no confirmation (ADR 0013). |
| 6. Blind recovery | Holding a fixed button combination (Select + Start) for 5 seconds, at boot or at any time, restores the safe default for the detected output. An audio cue confirms it. A hold in the start window (from power-on on a Raspberry Pi, from the first input poll on a PC) also sets the video output back to `auto`, removes the monitor answer of a GPIO board and restarts (ADR 0032). |
| 7. Supervisor | The init system restarts the launcher, and the launcher restarts the frontend on a crash, with a backoff. The frontend's first action is to re-apply the last validated mode. A small launcher process holds the DRM file descriptor and passes it to the frontend. The kernel removes the framebuffers when the last holder closes that descriptor, and some drivers (amdgpu) then switch the CRTC off; with the launcher holding it, the mode stays on the wire across a restart or a re-exec. |
| 8. Silent kernel | The kernel sets no mode of its own: framebuffer console and fbdev emulation are off. On Pi GPIO outputs the first signal is then NEPTRON's validated mode. On x86 the firmware's 31 kHz mode stays on the wire until NEPTRON's first commit, because i915 inherits it. |

**Unknown monitor on first boot.** When no display is named in `neptron.toml` and none reports EDID, NEPTRON runs the blind probe *(after 0.1)* described below, which starts at NTSC-timed 15.7 kHz, 240p. A multi-sync 31 kHz monitor shows "out of range" with this signal, while the opposite mistake can stress an old fixed-frequency chassis. No source proves that every fixed-frequency 25 or 31 kHz chassis takes 15 kHz with no stress. So when the user names a preset with no range under 19 kHz and the display gives no usable EDID, NEPTRON sends no signal and plays the recovery tone, not 15 kHz (ADR 0027). A PC CRT that reports EDID over its VGA cable gets a profile built from its stated frequency ranges. For TVs the wizard offers profiles in the order the Batocera CRT guide recommends: arcade\_15, generic\_15, ntsc, then pal.

**What software cannot fix.** On x86 the BIOS/UEFI POST screen is emitted by firmware at 31 kHz before any NEPTRON code runs. The documentation and first-boot wizard *(after 0.1)* must say this plainly for arcade-monitor owners. Raspberry Pi does not have this problem on GPIO outputs. Sync-protecting adapters such as the Ultimarc J-PAC block 31 kHz sync and belong in the hardware documentation.

**Shortening the 31 kHz window on x86.** NEPTRON cannot stop the firmware's boot screen, but it controls everything after it. When the active profile is a 15 kHz one, the launcher blanks the analog output (no sync at all) as its first action *(after 0.1)*, about a second after the kernel starts, and the frontend then commits the 15 kHz mode. An unknown display is treated the same way, so the probe's first 15 kHz step replaces the firmware's signal directly. With a zero-timeout bootloader, the tube sees 31 kHz only for the firmware's own seconds. This is on by default. The documentation also recommends enabling the firmware's fast-boot option and, for arcade monitors, a sync-protecting adapter.

**First boot when the display is unknown.** A VGA-to-SCART cable or an arcade monitor reports nothing, so NEPTRON cannot know what is attached. Two paths cover it:

1. **Tell it beforehand.** `neptron.toml` on the FAT32 boot partition is a short, commented text file. Plug the USB stick or SD card into any PC, edit a few lines, and the first boot comes up in the right mode. The same file is the recovery path if a setting ever leaves the screen black.
2. **Blind probe** *(after 0.1)*. With no file entry and no EDID display, NEPTRON shows a large "press any button if you can read this" screen at 15 kHz 240p for 15 seconds with a sound cue. If nobody presses, it shows the same screen at 31 kHz 480p for 10 seconds. A button press in either step makes that mode the profile, and the wizard continues there. The 31 kHz step adds no new exposure for a 15 kHz set, because the firmware has already sent the same on that connector.

The probe is the last resort. NEPTRON uses the first source that gives an answer: the `neptron.toml` file, then settings saved from an earlier boot, then EDID from any connector, then HDMI detection on a Pi. Only when all of those are silent does the probe run.

Three rules keep the probe safe:

- **31 kHz is never adopted without a button press.** Silence cannot tell an absent user from a 15 kHz set that cannot show the prompt, and parking 31 kHz on a 15 kHz tube for hours is the one outcome to avoid.
- **The resting state is no signal.** After three unanswered rounds the probe blanks the output and repeats only the sound cue. Any button press starts the rounds again. No signal is the one state that is safe for every display, including old monitors with no out-of-range protection.
- **Nothing unconfirmed is saved.** The next boot probes again. The probe restarts when a controller or keyboard is plugged in, and ends by itself when a display with EDID appears.

Owners of fixed-frequency arcade monitors should set `monitor` in the file and not rely on the probe, because even its short 31 kHz steps are unwelcome there.

On Raspberry Pi a GPIO board cannot be detected, except the Recalbox RGB Dual, which has an EEPROM. The user chooses a board in the `[video]` section of the file or in the row "Output" of the menu, which writes the same section. NEPTRON then writes a generated include of the boot configuration and restarts once (ADR 0032, `docs/spec/video-output.md`). With `output = "auto"`, a Pi uses HDMI when a display is detected there and composite otherwise.

**Composite on a Pi at first boot** needs no file and carries no signal risk, because composite timings are fixed broadcast standards.

- Pi 3: composite and HDMI both exist with no reboot, but HDMI and the composite encoder share one pixel valve, so only one of them is driven at a time. With no HDMI display detected NEPTRON uses composite.
- Pi 4 and Zero 2 W: composite needs `enable_tvout=1`, which the firmware reads before NEPTRON starts and which switches HDMI off. With no HDMI display detected and no file entry, NEPTRON writes that line and reboots once, then comes up on composite. Setting `output = "Composite-1"` in the file skips the extra reboot.
- Pi 5: composite comes from the RP1 encoder on the `J7` pad and does not switch HDMI off.
- The standard: with `tv = "auto"` NEPTRON starts in NTSC timing at 60 Hz with a sound cue, and the wizard's *(after 0.1)* first question is whether the picture is stable and in colour, with a one-button switch to PAL under confirm-or-revert. A wrong standard gives a black-and-white or rolling picture, never damage.
- Composite is off when a GPIO board is chosen. A board is never tried automatically, also not an RGB Dual that NEPTRON finds: driving GPIO pins with an unknown board or an unknown monitor attached is the one probe NEPTRON does not make. `auto` never drives the pins.

```toml
# NEPTRON first-boot settings. This partition is FAT32: edit it on any PC.
# Delete a line, or leave "auto", to let NEPTRON decide.

[video]
output  = "auto"       # auto | VGA-1 | HDMI-A-1 | DP-1 | Composite-1 | vga666 | pi2scart | rgb-pi | rgb-dual | custom
# monitor = "15khz"    # 15khz | 15-31khz | 31khz: which monitor a GPIO board drives (required with vga666, rgb-dual and custom)

[display]
monitor = "auto"       # auto | arcade_15 | generic_15 | ntsc | pal | pc_31_120 | vesa_480 | flat
style   = "auto"       # auto | native | 2x | 3x | 4x
tv      = "auto"       # auto | ntsc | ntsc_j | ntsc_443 | pal_60 | pal_m | pal | pal_n | secam | mono_60 | mono_50  (composite only)

[network]
wifi_ssid     = ""
wifi_password = ""
```

- The import of the file is built: `docs/spec/raspberry-pi.md`, "`neptron.toml` on the boot partition". The `[network]` keys, the blind probe and the diagnostics page come after 0.1; until then an ignored value or a parse error is a notice and a log line.
- Every value passes through the same validator as a menu choice. An unknown or unsafe value is ignored, the blind probe runs instead, and the reason appears on the diagnostics page.
- The `[display]` and `[network]` sections use the keys of the main settings file. The OS layer, "Configuration", says when their values reach the saved settings. The `[video]` section is not imported: the file is the one store of the video output, NEPTRON reads it at every start, and the menu writes it (ADR 0032). An error in `[video]` gives `auto` for that start, with a notice that names the line, the key and the allowed values.
- A file that cannot be parsed is ignored as a whole, with the line number of the error on the diagnostics page.
- Wi-Fi credentials are moved to the state partition on first use and blanked in the file, so a password does not stay readable on a FAT partition.

**Which output is used.** The output named in the `[video]` section of `neptron.toml` wins. With none named and one connector connected, that one is used. With several, an analog connector wins when the profile is a CRT, and the first digital one otherwise. A VGA connector that reports no EDID is used only when it is named, because the kernel cannot tell that a monitor is there. The blind probe is the one exception: with no other display found, it drives every analog connector without EDID, and any DisplayPort output that reports a VGA adapter but no monitor. When the display is unplugged the mode stays set; nothing is re-probed until the user opens the display panel.

**Burn-in protection.** A static menu left on a tube leaves a mark. After five minutes without input in any menu, in the quick menu or while paused, a screensaver shows: a black screen with a small moving `NEPTRON`, no colour channel above 75 %. Any input restores the menu. The screensaver (`display.screensaver`, on by default) and its delay (`display.screensaver_minutes`: 1, 5, 10 or 30) are settings. It never triggers during play. The video mode does not change, so the monitor stays in sync. `docs/spec/screensaver.md` defines it.

**Tests that guard the rule**

- Property tests: for random source geometry and every shipped profile, the solver output always passes the validator.
- Golden tests: a fixed list of well-known systems must keep producing the same modes when Switchres or the policy code changes.
- Fuzzing of profile parsing and of the settings that feed geometry offsets.
