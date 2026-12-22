# Hardware check list

Emulation cannot verify these checks. Each one needs real hardware, and each one is labelled `needs-hardware` until a person runs it. A result is written here only when a person ran the check, with its date and its source (a document or a commit). A check that is done keeps one line with its result. The orchestrator adds the checks of each task when the task merges.

Sections 1 to 7 group the checks by machine and setup: the PC with the VGA CRT, the PC on a flat panel, the PC with any monitor, the PC with a 15 kHz display, the Raspberry Pi 3 on HDMI, the Raspberry Pi 3 on composite, and any machine. Each group starts with the results recorded so far. The sections after section 7 hold the checks of one feature on several machines; each check names its machine.

Two limits of the images decide where a check can run:

- Every PC GPU in `data/hardware/matrix.toml` has `interlace = false` (the bench PC is `intel_gen9`). The validator refuses an interlaced mode on the PC, so a check of an interlaced mode (480i, 576i, 448i, 768i) runs on the Pi 3 composite output, never on the PC. Only `kms-spike` with `--allow-interlace` commits an interlaced mode on the PC.
- The Pi image ships the display overlays `vc4-kms-v3d`, `vc4-kms-v3d-pi4` and `vc4-kms-v3d-pi5`, the DPI overlays of the GPIO video boards `vc4-kms-dpi-generic`, `neptron-dpi-pins` and `audremap`, and `disable-bt` in the development variant (`os/board/rpi/post-image.sh`).

## How to record a result

- Each check has three parts. **Do** is what you do. **Expect** is what a pass looks like. **Record** is what you write down.
- Tick the box only when the check passes. When it fails, leave the box empty, write what you saw under the check, and open a point for the orchestrator.
- Keep these files with each result: the JSON report of the tool, and the output of `dmesg | tail -50` after the run. A photo of the screen helps when the picture is wrong.
- Run every tool as root on a text console, with no X or Wayland. Stop the frontend and the launcher before a tool that opens the DRM device (`neptronctl selftest video`, `kms-spike`, `gles_compare`).

## 1. PC i3-6100T with the VGA CRT (SyncMaster 750s)

- Computer: Intel i3-6100T with Intel HD 530 (i915, capability table entry `intel_gen9`).
- Monitor: Samsung SyncMaster 750s, a 31 kHz PC CRT, through a DisplayPort to VGA bridge. Its preset is `pc_31_120`: 31.4 to 31.6 kHz, 100 to 130 Hz for 200 to 256 lines, 50 to 65 Hz for 400 to 512 lines, no interlace.
- Also needed for some checks: a USB gamepad, a USB keyboard, a second console (SSH or another virtual terminal).

Results recorded: none on the CRT.

### Safety rules for the 750s

The frontend falls back to its safe default when it has no settings, after two failed boots, and on blind recovery. The safe default is the EDID profile when the monitor gives EDID. With no usable EDID and no Screen type it is no signal (`docs/spec/tube-choice.md`); with `generic_15` or `arcade_15` named it is 15 kHz. A 15 kHz signal is out of range for the 750s: do not name a 15 kHz Screen type on this monitor. Through the bridge (a converter), the EDID profile opens the boot prompt at the first boot of the place, and its revert gives no signal.

- Do the check "Find the VGA connector" first. Its result decides the rest:
  - **EDID**: the `edid` file of the connector is not empty. The safe default is the EDID profile, and every check below can run.
  - **No EDID**: the file is empty. Before the frontend starts with the 750s connected, write the preset into `/state/config/global.toml` (`[display]` with `monitor = "pc_31_120"`), and confirm the boot prompt within 15 s (`CONFIRM_WINDOW_NS`); with no confirmation the guard reverts to the safe default. Skip each check marked "Needs EDID", and write "skipped: no EDID through the bridge" under it.
- Keep a hand on the power switch of the monitor. Switch the monitor off at once if it whines, clicks, or shows a rolling or folded picture, and write down what the tool or the frontend showed at that moment.
- A check marked "Needs EDID" can make the frontend fall back to the safe default.

### First boot and safety checks

Do these before the CRT gets a mode that nobody checked on it. First boot the image on a flat panel (section 3, the first check of "The PC image (T28)").

- [ ] `needs-hardware` **Find the VGA connector.**
  - Do: with the CRT connected through the bridge, run `ls /sys/class/drm/` and `cat /sys/class/drm/card0-*/status`, or `kms-spike --list-connectors`.
  - Expect: one connector of the bridge is connected. It is probably `DP-1`, not `VGA-1`.
  - Record: the connector name, its status, and the size of its `edid` file (0 means that the bridge passes no EDID).
- [ ] `needs-hardware` **Check the ranges before the first mode.**
  - Do: `neptronctl selftest video --profile pc_31_120 --connector <name> --report /tmp/dry-pc.json`. If the `edid` file is not empty, also `neptronctl selftest video --profile edid --connector <name> --report /tmp/dry-edid.json`.
  - Expect: the dry run sets no mode. It prints the ranges of the profile, the GPU values (table entry `intel_gen9`, pixel clock 25 to 165 MHz, no interlace) and the modes: 240p at 120 Hz (`240p_double_refresh`), 480p, 768x224 at 120 Hz (`super_width_dynamic`) and 1920x224 at 120 Hz (`super_width_fixed`).
  - Record: compare each range with the manual of the 750s. Write down the modes and the EDID profile id (`edid_...`) and its ranges.
- [ ] `needs-hardware` **The first start on the 750s.**
  - Do: with **EDID**, boot the image with only the CRT connected and no settings file. With **no EDID**, do not boot with no settings: write `pc_31_120` into the settings first (see "Safety rules for the 750s"), boot, and confirm the boot prompt.
  - Expect: with EDID, the frontend uses the EDID profile and shows the game list. With no EDID, it uses `pc_31_120` and shows the game list. No noise comes from the tube.
  - Record: which case it was, what the monitor shows, and which profile the frontend log names.
- [ ] `needs-hardware` **The output can be turned off.** (C07)
  - Do: in the self-test, or with the frontend, cause a `blank` (the end of `neptronctl selftest video` is a blank).
  - Expect: the CRTC goes inactive, the monitor shows no sync and goes to standby, with no damage.
  - Record: what the monitor shows, and the time to standby.
- [ ] `needs-hardware` **A stop signal restores the display.**
  - Do: start `neptronctl selftest video ... --i-have-checked-the-monitor pc_31_120` and press Ctrl-C during a mode. Do it again with `kill -TERM <pid>` from a second console, and once with `kill -HUP <pid>`.
  - Expect: the run stops within about 1 s, prints `Stopped: a stop signal came` and `Restore: the output is off`, and exits with 7. The report has `state` `stopped`.
  - Record: the time to the restore, and the `restore` field of the report.
- [ ] `needs-hardware` **A kill shows what the driver does with no restore.**
  - Do: `kill -KILL <pid>` of `neptronctl` during a mode.
  - Expect: no code of the tool runs. The tube shows the validated test mode with a black picture, or no signal. When the tool closes, the console comes back in its own mode, or the output stays off.
  - Record: what the tube shows, and whether the console came back or the output stayed off. Recover with a switch to another virtual terminal, or run the self-test again.
- [ ] `needs-hardware` **The self-test refuses while the frontend runs.**
  - Do: with the frontend running (with EDID, or with `pc_31_120` in the settings), run the self-test with the confirmation flag.
  - Expect: exit code 6 and an error that says the frontend answers on the control socket, or that `neptron` or `neptron-launch` runs. No mode changes.
  - Record: the error text.

### The self-test

`neptronctl selftest video` shows one test mode per mode family of the profile, each for 10 seconds, with the kernel's read back and the flip timing. `apps/neptronctl/README.md` describes the report.

- [ ] `needs-hardware` **The self-test on `pc_31_120`.**
  - Do: `neptronctl selftest video --profile pc_31_120 --connector <name> --report /tmp/selftest-pc.json --i-have-checked-the-monitor pc_31_120`
  - Expect: each mode shows for 10 s. The white border is visible on all four edges, the cross is at the centre, and the text names the family, the size, the rates and the pixel clock. The read back equals the request, and the monitor holds each mode with no roll, tear, flicker or offset. If the monitor shows its frequencies, 240p and the super widths read about 31.4 kHz at 120 Hz, and 480p about 31.4 kHz at 60 Hz. The tool prints `PASS` for each mode, `Restore: the output is off`, `Result: PASS`, and exits with 0.
  - Record: for each mode, from the report: `readback_equal`, `timing.period_error_ppm`, `timing.implied_pclock_hz` against `request.pclock_hz`, `timing.missed_vblanks` and `timing.flips_per_second_mhz`. For each mode, what the picture showed: how much of the border is hidden, and whether the picture sits off centre.
- [ ] `needs-hardware` **The self-test on the EDID profile.**
  - Do: if the bridge passes EDID, the same with `--profile edid --i-have-checked-the-monitor <edid id>`.
  - Expect: as for `pc_31_120`. The modes follow from the ranges of the EDID.
  - Record: the modes and the same fields as above.
- [ ] `needs-hardware` **The clock the hardware makes.**
  - Do: during the self-test, read `/sys/kernel/debug/dri/0/i915_display_info` from a second console.
  - Expect: the clock of the CRTC is near the requested clock.
  - Record: the clock i915 reports, `implied_pclock_hz` and `request.pclock_hz` for each mode.
- [ ] `needs-hardware` **480p and the 2x picture style are stable.** (MVP exit)
  - Do: watch the `480p` mode of the self-test. The `2x` family gives the same mode on this bench.
  - Expect: a stable picture for the full 10 s.
  - Record: stable or not.
- [ ] `needs-hardware` **240p at 120 Hz is stable.** (MVP exit)
  - Do: watch the `240p_double_refresh` mode.
  - Expect: a stable picture for the full 10 s.
  - Record: stable or not.
- [ ] `needs-hardware` **The super-width modes through the bridge.**
  - Do: watch `super_width_dynamic` (768x224) and `super_width_fixed` (1920x224, about 77 MHz).
  - Expect: the bridge passes both clocks, and the picture has the same width in both.
  - Record: stable or not, and any noise on vertical edges.

### kms-spike (T21)

Keep the JSON report and `dmesg | tail -50` of every run of the spike.

- [ ] `needs-hardware` **Build the spike.**
  - Do: build on Linux with `cargo build -p kms-spike --features kms` (dev profile).
  - Expect: it builds. The release profile aborts on a panic and skips the restore guard, so do not use it.
  - Record: the commit that was built.
- [ ] `needs-hardware` **Dry run of the spike.**
  - Do: `kms-spike pc_31_120 --connector <name>`.
  - Expect: the printed ranges match the manual of the 750s. The restore plan is "output off", because the console mode fails `pc_31_120`.
  - Record: the restore plan.
- [ ] `needs-hardware` **Confirmed run of the spike.**
  - Do: `kms-spike pc_31_120 --connector <name> --i-have-checked-the-monitor`.
  - Expect: for each mode, the border is visible on all four edges, the cross is centred, and the label matches the mode. The monitor's on-screen display shows about 31.4 kHz at 120 Hz for 240p, and 31.4 kHz at 60 Hz for 480p. 480i is refused: `pc_31_120` has no interlaced range. In the report, `test_commit` and `commit` are ok, and `readback.equals_request` is true. For a progressive mode, `vblank.rate_mhz` is within 1 % of the field rate. At the end, the console comes back in its own mode after the "output off" restore, and the summary shows `restore:` with no `RESTORE FAILED`.
  - Record: `flip_cadence` together with `flips.skipped_vblanks`. `implied_pclock_hz` against `requested.pclock_hz` and against `/sys/kernel/debug/dri/0/i915_display_info`.
- [ ] `needs-hardware` **A low clock through the bridge.**
  - Do: `kms-spike pc_31_120 --connector <name> --width 320 --allow-low-pclock 10000000 --i-have-checked-the-monitor` (about 12.8 MHz).
  - Expect: the test-only commit passes or fails with a clear error.
  - Record: whether the picture is stable, and what `implied_pclock_hz` reports.
- [ ] `needs-hardware` **Stop signals of the spike.**
  - Do: Ctrl-C during a mode. Then, from a second console, `kill -TERM <supervisor pid>` during a mode. Then `kill -KILL <worker pid>` during a mode.
  - Expect: Ctrl-C and SIGTERM restore the display within about 1 s.
  - Record: for SIGKILL, what the tube shows (the test mode with a black picture, no signal, or the console). Recover with a VT switch.
- [ ] `needs-hardware` **The vertical porches of 480p.**
  - Do: show 480p of `pc_31_120` with the spike.
  - Expect: the vertical porches are about 14, 3 and 27 lines (VGA is 10, 2 and 33).
  - Record: whether the picture sits off centre.

### KMS backend (T23) and blank (C07)

Run these with the real frontend path (`KmsDisplay::from_env` from the launcher) on the i3-6100T, unless the check names the self-test.

- [ ] `needs-hardware` **Open picks the VGA output.**
  - Do: start the frontend with no `display.output` setting (with EDID, or with `pc_31_120` in the settings).
  - Expect: the connector rule picks the VGA output: an analog connector with EDID, or the DP-to-VGA bridge as `DP-n`.
  - Record: the name, the driver, the scanout modifier (`display.scanout_modifier` in the self-test report), and whether the buffers are made by the modifier list or by the usage flag (`display.linear_by_modifier`).
- [ ] `needs-hardware` **No modeset before the first commit.**
  - Do: open the display and do not set a mode.
  - Expect: the firmware's mode is still on the wire (i915 inherits it) until the first `set_mode`.
  - Record: what the monitor shows.
- [ ] `needs-hardware` **Positive sync on the wire.**
  - Do: set a mode with positive horizontal and vertical sync.
  - Expect: the read back has both polarities positive, and a scope or the monitor's on-screen display shows positive sync.
  - Record: what the scope or the monitor shows.
- [ ] `needs-hardware` **Connector choice with several outputs.**
  - Do: connect VGA and a digital monitor, with no setting.
  - Expect: a CRT profile picks the analog output and a flat-panel profile the first digital one. A VGA output with no EDID is used only when named.
  - Record: the connector of each case.
- [ ] `needs-hardware` **The lowest pixel clock.**
  - Do: lower the pixel clock of a 240p mode step by step, with `--allow-low-pclock` in `kms-spike`, then through the backend.
  - Expect: below some clock the test-only commit fails or the monitor loses sync.
  - Record: the lowest clock the test-only commit takes and the lowest the monitor syncs to, against the 25 MHz of the capability table.
- [ ] `needs-hardware` **Flip timing.**
  - Do: 600 presents with `wait_flip` per progressive mode.
  - Expect: the mean time per vertical blank is within 0.1 % of the mode period.
  - Record: the jitter, the missed vertical blanks, and the pixel clock that the period implies against the requested clock.
- [ ] `needs-hardware` **A flip that never completes.**
  - Do: this cannot be caused by hand. Run the frontend for 30 minutes.
  - Expect: no `wait_flip` error in the log.
  - Record: the number of `wait_flip` errors.
- [ ] `needs-hardware` **A late flip.**
  - Do: watch for a flip whose wait times out at 500 ms on the real driver.
  - Expect: the event of the late flip comes on the next `wait_flip`, and `present` and `set_mode` stay busy until then.
  - Record: whether it happened, and the log lines.
- [ ] `needs-hardware` **Restore at a normal exit.**
  - Do: end the frontend normally.
  - Expect: the plane goes off and the last validated mode stays on the wire, or the output goes off if i915 refuses an active CRTC with no primary plane.
  - Record: which of the two.
- [ ] `needs-hardware` **Restore after a crash of the frontend.**
  - Do: in the release build, cause an abort, with the launcher holding the descriptor (over SSH: `kill -ABRT` of the frontend).
  - Expect: the launcher's descriptor survives, the mode and the last picture stay on the VGA output, and the launcher starts the frontend again. The respawned frontend sets the last validated mode again.
  - Record: what the monitor shows during the respawn.
- [ ] `needs-hardware` **Restore after a kill with no launcher.**
  - Do: kill a frontend that opened the device itself.
  - Expect: i915 keeps the CRTC on with no plane, or switches it off.
  - Record: which of the two.
- [ ] `needs-hardware` **Set a mode after a blank.** (C07)
  - Do: `blank`, then `set_mode`.
  - Expect: the picture comes back, and the read back equals the request.
  - Record: the read back.
- [ ] `needs-hardware` **Blank before the first mode.** (C07)
  - Do: `blank` before any `set_mode`.
  - Expect: the mode that i915 inherited from the firmware goes off.
  - Record: what the monitor shows.

### GLES renderer (T19) and scanlines (C04)

- [ ] `needs-hardware` **The renderer on Intel HD 530.**
  - Do: run the `gles_compare` program (built by `cargo xtask gles-compare`) on the target.
  - Expect: all nearest and UI scenes are byte-equal, sharp bilinear is within 1 per channel, and the program reports `GL renderer: Mesa Intel(R) HD Graphics 530`. The surfaceless platform finds the render node (`/dev/dri/renderD128`) and does not fall back to software.
  - Record: the program output.
- [ ] `needs-hardware` **Draw time on a real GPU.**
  - Do: with the KMS backend, draw a 1920x240 super-width frame with sharp bilinear and the UI at 120 Hz.
  - Expect: each frame draws and presents within one frame period.
  - Record: the missed vertical blanks over 600 frames.
- [ ] `needs-hardware` **Scanline strength.**
  - Do: show 2x black scanlines at 100, 75 and 50 percent on the 750s.
  - Expect: the lines read as gaps at a brightness that looks right.
  - Record: the value that looks right.
- [ ] `needs-hardware` **No moiré from the bridge.**
  - Do: scanlines on, through the DisplayPort to VGA bridge.
  - Expect: no moiré.
  - Record: what the picture shows.

### Policy (C02, C09)

- [ ] `needs-hardware` **Double refresh for `native` on 31 kHz.**
  - Do: play a 240-line game with the style `native` on the 750s (`pc_31_120`).
  - Expect: the mode runs at double refresh near 120 Hz, and the notice shows. The motion is smooth, at the right speed.
  - Record: the mode in the quick menu, and what the motion looks like.
- [ ] `needs-hardware` **A narrow mode with a whole-kHz clock.** (C09)
  - Do: on a 31 kHz monitor, play a Game Gear game on `arcade_31`. Check the ranges of `arcade_31` against the monitor first with the self-test dry run.
  - Expect: the picture is centred and stable.
  - Record: the mode in the quick menu, and the position of the picture.

### Engine and guard (T26)

- [ ] `needs-hardware` **A change with no button press reverts.** (MVP exit)
  - Do: on the 750s, change the monitor profile and press nothing. For the MVP exit, do it on the EDID profile of the 750s (Needs EDID).
  - Expect: the change reverts 15 s after its picture appears.
  - Record: the time to the revert.
- [ ] `needs-hardware` **A confirmed change stays.**
  - Do: confirm a change, then reboot.
  - Expect: the mode is the same after the reboot.
  - Record: the mode before and after.
- [ ] `needs-hardware` **Two failed boots give the safe default.** Needs EDID.
  - Do: kill the frontend with SIGKILL twice before 3 s of picture.
  - Expect: the third start comes up in the safe default.
  - Record: the profile of the third start.
- [ ] `needs-hardware` **Blind recovery.** (MVP exit) Needs EDID.
  - Do: hold Select and Start for 5 s with no picture (output off), and again during an open confirm dialog.
  - Expect: the safe default comes back with the audio cue.
  - Record: the time to the picture.
- [ ] `needs-hardware` **A monitor with no valid mode.**
  - Do: make a pending change to a monitor with no valid mode.
  - Expect: the output goes off, and the old mode comes back after about 1 s.
  - Record: the time to the old mode.

### Session and audio (T25, T17)

- [ ] `needs-hardware` **One modeset at launch.**
  - Do: launch a Genesis Plus GX game on KMS.
  - Expect: one modeset at launch, and no audio gap at launch or at a mode switch.
  - Record: the modesets in the log.
- [ ] `needs-hardware` **The quick menu over a frozen frame.**
  - Do: open the quick menu during a game on the CRT.
  - Expect: the menu shows over the frozen frame.
  - Record: what the picture shows.
- [ ] `needs-hardware` **Audio latency on the i3-6100T.**
  - Do: play a click on a frame, and measure the time from the flip to the sound.
  - Expect: about 64 ms.
  - Record: the measured time.
- [ ] `needs-hardware` **SDL queue allocation.**
  - Do: a 10-minute game with an allocation tracer.
  - Expect: `SDL_PutAudioStreamData` stops allocating after warm-up.
  - Record: any stall in the frame times.
- [ ] `needs-hardware` **Device buffer.**
  - Do: read `Sdl3Sink::device_buffer_frames()` and the device rate on each output.
  - Expect: the 1024-frame hint is honoured.
  - Record: the frames and the rate.

### Display guard (M01)

Each check is `needs-hardware`. `docs/spec/display-guard.md` describes the rules.

- [ ] With EDID through the bridge, no settings file. Do: boot. Expect: the EDID profile with no prompt and no notice. Record: the mode.
- [ ] No EDID, `pc_31_120` written in `global.toml`. Do: boot and press nothing. Expect: the boot prompt shows the preset; with no answer the output goes off (no signal, ADR 0027) with the tone, and `global.toml` still names `pc_31_120`. Record: what the monitor shows.
- [ ] No EDID, `pc_31_120` written. Do: boot, press Right, then Accept within the window. Expect: Keep is taken at once (no wait after the press), no "Display change undone" notice, and the next boot has no prompt. Record: the notices.
- [ ] Blind recovery on this monitor, with EDID only (with no EDID and `auto` the output stays off: skip it and write "skipped: no EDID"). Do: hold Select and Start for 5 s. Expect: the safe default with the tone; in Settings, Display, the row "Keep this picture" ends safe mode. Record: what the monitor shows.
- [ ] A named 15 kHz preset with an analog EDID of a PC monitor: `arcade_15` written in `global.toml`, and a VGA EDID emulator (or a KVM) that reports 30 to 70 kHz in front of a PC CRT, never in front of a 15 kHz tube. Do: boot and press nothing; then boot again; then hold Select and Start for 5 s. Expect: the boot prompt, then the 15 kHz safe start (out of range on the PC CRT); `global.toml` names `generic_15`, not `auto`; the next boot and the recovery send 15 kHz too. Record: the line rate of each mode in the log of the frontend.

### An unknown tube gets no signal (T152)

`docs/spec/tube-choice.md` describes the rules. Each check is `needs-hardware`. Keep a hand on the power switch of the monitor.

- [ ] A 31 kHz PC monitor with its DDC pins cut (or a VGA cable with no pin 12 and 15), `auto`. Do: boot. Expect: no signal, one beep, and the log line "display: no Screen type is set ..."; `neptronctl video state` names `auto@no_screen_type`. Then write `monitor = "pc_31_120"` under `[display]` in `neptron.toml` and boot. Expect: the boot prompt; Keep. Record: the log lines.
- [ ] A DP-to-VGA converter with a PC CRT (the bench SyncMaster 750s), `auto`. Do: boot twice. Expect: the first boot opens the prompt; Keep; the next boot opens none. Record: the `subconnector` value, the profile id and the lowest pixel clock (25 MHz or more) of the log.
- [ ] The same converter with no monitor EDID (an RTD2166 that sends its own EDID, or a monitor with no EDID). Do: boot with `auto`. Expect: the output stays off. Record: what `status`, `subconnector` and `edid` read.
- [ ] A KVM switch between the PC and the CRT, `auto`. Do: boot. Expect: the lowest line rate of the profile is 30 kHz or more. Record: the EDID that the KVM gives, the profile id and its ranges. A KVM can keep the EDID of a PC monitor on a native VGA port too: never put a 15 kHz tube behind a KVM with `auto`; name its Screen type.
- [ ] A KVM switch with a PC CRT that gives an EDID, `auto`, on the native VGA port. Do: boot on the PC CRT, switch the KVM to a second PC CRT with no EDID (never a 15 kHz tube), and hold Select and Start for 5 s. Expect: no signal and the tone, with no prompt; the log names the probe at the recovery. Record: the log lines.
- [ ] A 15 kHz tube with `generic_15` named. Do: boot. Expect: the same picture as before T152, with no new step. Record: the mode.
- [x] **A 31 kHz PC CRT with the Screen type named, through the DP-to-VGA bridge.** 2026-12-17, PC i3-6100T, SyncMaster 750s on the VGA port (connector `DP-3`), the CI image of commit `d3785a47`, `monitor = "pc_31_120"` under `[display]` in `neptron.toml`. Result by eye (the owner): the picture shows at 31 kHz, stable, and the timings are correct in the menus and in games. Not recorded: the mode lines of the log and the `subconnector` value, because this image has no SSH. Two faults found: a notice "The EDID of DP-3 gives no profile (EDID of edid_sam_1057 describes a digital input, not an analog CRT); the safe start is used." shows at each menu although the Screen type is named (T158), so the EDID that arrives through the bridge claims a digital input; and the colours look dull at brightness and contrast 100 with a true black (cause open: the tube, daylight, or a driver default; T158 reads the machine).
- [x] **The same monitor at 240p with the doubled refresh, and the values of the converter path.** 2026-12-18 to 2026-12-20, PC i3-6100T, SyncMaster 750s on the VGA port (connector `DP-3`), the development image of commit `cfc5f443`, `monitor = "pc_31_120"`, `refresh_policy = "exact_x2"`. Read on the machine with a game running: mode 768x224 at 119.180 Hz, line rate 31.464 kHz, pixel clock 30.677 MHz, no verdict of the guard; 8 bits per colour, no dither, no scaler; the driver names a DP branch device of type VGA. The EDID that arrives says version 1.4 with a digital DisplayPort input (the converter writes these bytes; the monitor is of week 44 of 2000), and its range limits are 30 to 70 kHz, 50 to 160 Hz and 110 MHz. Result by eye (the owner, one evening of play): at 240p and about 120 Hz the picture and the motion are correct, the scan lines are thin and sharp, and no fault shows; at 480p and 60 Hz with the scan line effect the picture is exact but dim; no notice of the EDID shows with the Screen type named. Not recorded: the value of the `Broadcast RGB` property and the gamma tables (T160).
- [ ] `needs-hardware` A monitor whose EDID arrives as digital through a DP-to-VGA converter (the bench SyncMaster 750s on `DP-3`), with `monitor = "pc_31_120"` in `neptron.toml` (T158). Do: boot, open several menus, start a game and open its quick menu, go back to the game list, and restart the launcher. Expect: no notice about the EDID at any step; the log has the line "display: the EDID of DP-3 gives no profile (...); the Screen type pc_31_120 is used" one time in the boot. Record: the `subconnector` value and the log line.

### The bridge is a CRT output (C08)

- [ ] The bench (DP-to-VGA bridge, SyncMaster 750s). Do: start with `display.monitor = "auto"` and read the display panel. Expect: the CRT path, never the panel path; the limits are 165 MHz and 1920x1200. Record: the `subconnector` value and the profile id.

### The picture of 480i and 480p systems (S07)

`docs/spec/interlaced-systems.md` describes the rules. The screen simulator shows each case; only a tube shows the lock and the black moment.

- [ ] `needs-hardware` **One mode for every width of a SNES game.** PC i3-6100T on a 15 kHz CRT, and on the SyncMaster 750s.
  - Do: play a SNES game that changes between 256 and 512 pixels (for example the menus of Seiken Densetsu 3, or the hires test of the 240p Test Suite).
  - Expect: 1536x224 at 15 kHz and 1024x448 at 31 kHz for both widths; no black moment and no lost sync at the change; the picture keeps its size. Snes9x sends the 512 frame at 512 pixels.
  - Record: the mode of the log at each width, and a photo of each width.
- [ ] `needs-hardware` **One mode for H32 and H40 of a Mega Drive game.** PC i3-6100T on a 15 kHz CRT.
  - Do: play a game that changes between 256 and 320 pixels (for example the 240p Test Suite).
  - Expect: 1280x224 for both widths, at a pixel clock above the floor of 25 MHz; the tube locks at once and shows no black moment at the change.
  - Record: the mode and the pixel clock of the log.
- [ ] `needs-hardware` **A 480i game on the PC at 15 kHz.** PC i3-6100T on a 15 kHz CRT.
  - Do: start a game that sends 640x480 interlaced frames (the 240p Test Suite of a system with 480i, or the test core at 640x480).
  - Expect: 1280x240p, every line pressed into 240, soft, and the notice "This game is interlaced. This machine cannot send an interlaced picture to a 15 kHz monitor, so the picture is soft."
  - Record: a photo and the notice.
- [ ] `needs-hardware` **One modeset in a second.** PC i3-6100T on a 15 kHz CRT.
  - Do: play a game that changes its line count often (a SNES game that switches 224 and 239 lines, or the test core in a mode that changes every half second).
  - Expect: at most one mode change in a second; the picture of the held frame stays centred.
  - Record: the times of the modesets in the switch trace.

## 2. PC i3-6100T on a flat panel

The first hardware session (2026-11-13) used the development image on a Dell U2724D (2560x1440, DisplayPort). OP-078 to OP-084 record its findings.

Results recorded:

- 2026-11-13: the development image boots on the Dell U2724D, and a Mario game plays (the owner's report).
- 2026-11-13: the menu runs at 2560x1440 and 120 Hz, and a 59.923 Hz game switches to the 59.951 Hz mode (OP-081).
- 2026-11-13: the frontend started three times with "no connected display found" before the DisplayPort monitor answered (OP-083, fixed by C11; the check is below).
- 2026-11-13: sound plays on the PC, and the network share takes files (the owner's report; the output and the client are not recorded).
- 2026-11-13: with the `powersave` governor (`intel_pstate`, `energy_performance_preference` `balance_performance`), FinalBurn Neo and Metal Slug X (59.18 Hz) on the 59.951 Hz mode presented about 42 frames per second and missed about 18 fields per second; with `performance` written by hand, 60.2 frames per second and none missed. The image now sets `performance` (`os/board/pc/system.config`).
- 2026-11-19, commit `c02ae52e` (the orchestrator, Killer Instinct in its attract mode, 40 s averages): late pacing presents 48.1 frames per second at 3.2 GHz with 0.45 underruns per second, and 49.8 at 2.7 GHz with 0.75, against 38.2 and 29.8 before late pacing; no dropped frame; light scenes 58 to 60 per second, heavy scenes 39.6 to 42 with 18 to 21 missed fields; about 3 pacing changes in 30 s. `audio_queued_frames` read 2000 to 5200 frames, and the underruns came in bursts at the entry into a heavy scene; the queue correction of later commits addresses both.

### C08 flat panels

Each check is `needs-hardware`.

- [ ] An HDMI 1080p panel on the HD 530. Do: first boot with no settings. Expect: 1920x1080 at 60 Hz with no prompt (ADR 0013), the menu at 4x and centred. A SNES game is 1194x896, centred, sharp, with black around it. Record: the mode line of the Video block.
- [ ] A 4K panel on DisplayPort. Expect: 3840x2160 at 60 Hz. Record: whether the start succeeds and the frame times.
- [ ] A 4K panel on HDMI. Expect: 1920x1080 at 60 Hz with the notice.
- [ ] A 720p TV. Expect: 1280x720, and 50 Hz for a PAL game.
- [ ] An HDMI-to-VGA adapter with its own digital EDID, with a PC monitor behind it, never a 15 kHz tube. Expect: the panel mode of the adapter's EDID with no prompt (ADR 0013 accepts this). With `display.monitor` set to the monitor's preset: the boot prompt, and with no answer the 15 kHz safe start. Record: what the monitor shows in each case.

### Display guard on a panel (M01)

Each check is `needs-hardware`.

- [ ] An HDMI panel on the first boot of a new image. Expect: its native mode with no prompt and no notice. Record: the mode.
- [ ] The same panel switched on 30 s after power-on. Expect: when the kernel read the EDID at boot, the native mode when the panel wakes, with no revert. With no EDID at boot the display is not trusted, and with `auto` the output stays off with the tone until the panel gives its EDID (a hot plug) or the Screen type is set. Record: which case, and what the panel shows.
- [ ] Blind recovery on the panel. Expect: the panel mode again, with the tone. Record: the mode.
- [ ] A hotplug within one run: boot on the trusted panel, then unplug it and plug a CRT (or an adapter with a CRT) into the same connector while the frontend runs. Expect: the panel mode stays on the wire, because the run handles no hot plug; then hold Select and Start for 5 s: the blind recovery reads the display again and sends the safe default of the CRT (no signal with no EDID and `auto`), not the panel mode. The next boot reads the new display. Record: the mode on the wire before and after the recovery, the `display:` line of the log, and what the CRT shows, with a hand on its power switch.

### C11 findings of the first hardware session

- [ ] `needs-hardware` Do: boot with the Dell U2724D on DP-1 in standby, `display.output` at `auto`. Expect: the log shows no "cannot open the display" line; it shows "a display answered after N ms" or nothing, and the first picture comes in one start of the frontend. Record: N, and the time from power-on to the first frame.
- [ ] `needs-hardware` Do: boot with no monitor connected, wait 2 minutes, then connect the DisplayPort monitor. Expect: each start logs "no connected display after 15000 ms"; the launcher line "the frontend found no display; it starts again every 1000 ms", with the hint about an analog connector with no EDID, comes at the first start and then at most once a minute; the wait between starts stays 1 s; the picture comes about 1.5 s after the connection (the next look of the wait, then the start); `/state/video/guard.toml` counts no failed boot. Record: the time from the connection to the first picture.
- [ ] `needs-hardware` Do: on the flat panel, open the quick menu in a game and the display panel. Expect: "Refresh rate" is grey with "Not used on a flat panel", and accept does nothing on it; "Picture style" opens its options; the scanline rows still change the picture. Record: a photo of the quick menu.
- [ ] `needs-hardware` Do: boot twice, then `ls /state/cache/mesa` and read the log of the frontend. Expect: the folder holds the Mesa cache files, and no line says that Mesa cannot create its shader cache. Record: `du -sh /state/cache/mesa`, and whether the second start is faster than the first.
- [ ] `needs-hardware` Do: in the development image, bring eth0 up on the Realtek port and read `dmesg | grep -i rtl`. Expect: no "unable to load firmware patch rtl_nic/rtl8168h-2.fw" line. Record: the dmesg lines of r8169.
- [ ] `needs-hardware` Do: read `dmesg | grep -i dmc`. Expect: the line about the missing i915 DMC firmware is still there: the file is not in the image until the owner decides the licence question of a firmware file inside the kernel image. Record: the line.

### CPU governor

The result of 2026-11-13 is at the top of this section.

- [ ] `needs-hardware` Do: over SSH, `cat /sys/devices/system/cpu/cpu*/cpufreq/scaling_governor /sys/devices/system/cpu/cpu*/cpufreq/energy_performance_preference /sys/devices/system/cpu/cpu0/cpufreq/scaling_driver`. Expect: `performance` for each CPU, in both files; the driver is `intel_pstate`. Record: the output.
- [ ] `needs-hardware` Do: play Metal Slug X (FinalBurn Neo) for 60 s on the flat panel, and read `neptronctl stats` before and after. Expect: `fields_missed` does not change, and `audio_underruns` does not change. Record: both values before and after, and the frames presented.

### Late pacing of a slow core

The session leaves the flip of a late core frame queued and runs the next core frame at once (`docs/spec/pacing-audio.md`, "A core slower than the field"). With no late pacing, Killer Instinct (FinalBurn Neo) on this PC presented 29.8 frames and missed 30.1 fields per second at 2.7 GHz, with about 13 audio underruns per second, and 38.2 frames, 21.7 missed fields and 9.2 underruns per second at 3.2 GHz. The result of 2026-11-19 is at the top of this section.

Read `neptronctl stats` twice, 60 s apart, for each check, and compute the rates per second. Run the pushed client: `cargo xtask os ssh --host A.B.C.D -- neptronctl stats`, or `/state/hot/bin/neptronctl stats` over a plain `ssh`. A plain `ssh root@A.B.C.D neptronctl stats` runs no login shell, gets the image's own `neptronctl`, and can speak an older protocol with no `late_frames` and `late_flips`.

- [ ] `needs-hardware` **Killer Instinct at the `performance` governor.**
  - Do: play Killer Instinct for 60 s on the flat panel (59.951 Hz mode), with the CPU at its full clock (3.2 GHz).
  - Expect: in light scenes `frames_presented` grows by 58 to 60 per second; in heavy scenes by `59.95 / x` (about 40 at 1.5 intervals), and never by about 30. `frames_presented` plus `fields_missed` per second is the field rate, 59.95. `frames_dropped` does not change. `audio_underruns` grows by at most 1 at each change into a heavy scene, never in bursts, and the sound has no crackle. `audio_queued_frames`, read each second, stays under about 3000 frames (62 ms) and is back near its usual 1100 to 2700 within 3 s of each change of scene. When the speed over 5 s is below 95 %, the session reports it (`Session::speed_reading`) and the player gets one notice.
  - Record: the four counters and `late_frames` and `late_flips` before and after, the CPU clock (`grep MHz /proc/cpuinfo`), the `late pacing` and `wait pacing` lines of the log, and what the sound is like.
- [ ] `needs-hardware` **Killer Instinct at 2.7 GHz.**
  - Do: limit the CPU to 2.7 GHz (`echo 2700000 > /sys/devices/system/cpu/cpu*/cpufreq/scaling_max_freq`), play 60 s, then write the old value back.
  - Expect: `frames_presented` grows by about `59.95 / x` per second, where `x` is the CPU time of a frame over a field (about 1.04 measured before: about 57.6 per second), not 29.8. The sound plays slower and a little lower with the game, with no crackle; `audio_underruns` grows by at most 1.
  - Record: the counters before and after, and what the sound is like.
- [ ] `needs-hardware` **A light game keeps its latency and smoothness.**
  - Do: play Metal Slug X for 60 s, and read `neptronctl stats` before and after; tap a button and read `input_to_frame_ns`.
  - Expect: 59.95 frames per second, `fields_missed`, `audio_underruns` and `late_frames` do not change, and `input_to_frame_ns` is one field, about 16.7 ms. Scrolling is smooth.
  - Record: the counters and three values of `input_to_frame_ns`.
- [ ] `needs-hardware` **A GPU that makes the flips late.**
  - Do: play Killer Instinct at the clock where its CPU time is just under one field (raise `scaling_max_freq` step by step from 2.7 GHz), for 60 s each, and read `neptronctl stats` before and after.
  - Expect: at no clock does `frames_presented` grow by about 30 per second. Where the CPU time fits but the flips are late, `late_flips` grows by about 3 when the game starts and then stays, `late_frames` grows with the frames, and the log has one `late pacing` line and no `wait pacing` line after it.
  - Record: for each clock, the counters and the log lines of the pacing.

## 3. PC i3-6100T with any monitor

### The PC image (T28)

Each check is `needs-hardware`. Use the development image first.

- [ ] Do: boot the stick with UEFI, then with legacy BIOS (CSM), first on a flat panel. Expect: GRUB shows no menu, no console appears, the KMS build of the frontend starts and shows the game list. Record: the time from power-on to the first frame, and the connector name in the log of the frontend.
- [ ] Do: read the address from the router or from the console line `neptron: address eth0 A.B.C.D`, then `cargo xtask os ssh --host <address> -- uptime`. Expect: a login with the key; a password login is refused.
- [ ] Do: (M02) cold boot the PC with the cable plugged in, then `cat /run/neptron/network.toml` over SSH. Expect: the file holds the address of `eth0`, the one the router shows. Record: the file and the uptime of the lease (`grep -e udhcpc -e neptron-address /var/log/messages`).
- [ ] Do: (M02) boot the PC with no cable and wait 2 minutes; then plug the cable in, wait for the lease, and `cat /run/neptron/network.toml` over SSH. Expect: syslog shows `neptron-address: addresses: none` first, then the address, with no reboot. Record: the syslog lines of `neptron-address`.
- [ ] Do: (M02) on the router, give the PC a new fixed address (or end its lease), then pull and plug in the cable. Expect: `/run/neptron/network.toml` holds the new address; a renew with the same address leaves the inode of the file alone (`ls -i`). Record: the file before and after.
- [ ] Do: `cargo xtask os logs --host <address>`. Expect: the binary paths, the guard events and each `mode set` line with its read back. Record: the driver line; it must name the Intel HD Graphics 530 (iris), not llvmpipe.
- [ ] Do: `ls /dev/dri` and read `/sys/class/drm` over SSH. Expect: card0 is i915; no simpledrm and no vkms device.
- [ ] Do: change one line of the code, then `cargo xtask os push --host <address>`. Expect: the log shows the frontend from `/state/hot/bin`. Record: the push time.
- [ ] Do: cut the power during play, after an in-game save, then boot. Expect: the state partition mounts, the guard record and the save are kept. Record: the save file and its `.bak`.
- [ ] Do: `poweroff` over SSH during a game. Expect: the log ends with the clean stop line, and the save is on the disk.
- [ ] Do: run the self-test with the launcher held (see `os/README.md`). Record: the JSON report.

- [ ] `needs-hardware` **Each core plays.**
  - Do: boot the USB image on any monitor. Play one game of each core (FCEUmm, Snes9x, Genesis Plus GX) with a gamepad.
  - Expect: each game plays with sound, and the quick menu quits to the game list.
  - Record: the game of each core.

### The 15 kHz patch set at its GPL-2.0-only pin (M12)

The pin is commit `d85a343379f7f54155f69ef56dc544b666635894` of `D0023R/linux_kernel_15khz` (ADR 0018, OP-070). The build and QEMU checks of a pin change are in `os/README.md`, section "The 15 kHz kernel patch set". These checks need the PC and an image built with this pin.

- [ ] `needs-hardware` **The stick boots on the PC with UEFI and with BIOS.**
  - Do: write the image to a stick and boot the PC with UEFI, then with legacy BIOS (CSM).
  - Expect: the frontend starts each time. `cat /proc/version` shows 6.18.63, and `LICENCES.txt` on the boot partition names commit `d85a3433...`.
  - Record: the boot time and the SHA-256 of the image.
- [ ] `needs-hardware` **A 15 kHz mode on the real CRT with the patched kernel.** The PC with a 15 kHz display (section 4).
  - Do: `neptronctl selftest video --profile generic_15 --connector <name> --i-have-checked-the-monitor generic_15` on the image with the set, then the same on an image built with `--no-kernel-15khz`.
  - Expect: with the set, the driver accepts 240p and 288p with their low pixel clocks, the read back equals the request, and the tube syncs.
  - Record: both self-test reports, and which modes only the patched kernel accepts.

### Audio settings (C12)

- [ ] `needs-hardware` **The mixer is set at boot.**
  - Do: boot the PC image, then read `/proc/asound/card0/codec#0` over SSH (`grep -A3 -e "Node 0x02" -e "Node 0x14" -e "Node 0x21"`) and the log line of `S08neptron-mixer` on the serial console.
  - Expect: the DAC amplifiers are near the top of their range (0 dB), the output pins no longer have the mute bit `0x80`, and the console says the mixer of each card is at 0 dB and unmuted.
  - Record: the `Amp-Out vals` of nodes `0x02`, `0x03`, `0x14` and `0x21`, and `amixer -c 0 scontents`.
- [ ] `needs-hardware` **Sound on the analog output at volume 100.**
  - Do: plug headphones or speakers into the green jack, start a game with `audio.volume` at 100 and `audio.output` at `auto`.
  - Expect: clear sound at a normal level, with no distortion on loud passages.
  - Record: what you hear, and the log line `audio: driver alsa; devices ...; opened default`.
- [ ] `needs-hardware` **The volume steps and the ramp.**
  - Do: in a game, open the quick menu and move Volume from 100 to 0 in steps of 5, then back.
  - Expect: each step is a little quieter, there is no click at a step, 0 is silent, and the game keeps its pitch and speed.
  - Record: the lowest step you still hear, and any click.
- [ ] `needs-hardware` **The device list on the bench.**
  - Do: open Audio at home, then Audio output; read the log line `audio: driver alsa; devices ...; auto: ...; opened ...` with `cargo xtask os logs`.
  - Expect: `auto`, `Analog (HDA Intel PCH)`, then `HDMI/DP 1 (HDA Intel PCH)`, `HDMI/DP 2 (...)` and `HDMI/DP 3 (...)` with no detail; the log lists `hw:CARD=PCH,DEV=0`, `DEV=3`, `DEV=7`, `DEV=8`, and says that `auto` took the first analog output, because `/proc` does not show which HDMI/DP output the monitor uses.
  - Record: the log line and the options.
- [ ] `needs-hardware` **DisplayPort audio on the bench monitor.**
  - Do: with the DELL U2724D on DisplayPort, choose `HDMI/DP 1 (HDA Intel PCH)` in Audio output, then start a game. If there is no sound, try `HDMI/DP 2` and `3`.
  - Expect: the game's sound comes from the monitor's speakers or its headphone jack, at the level of the volume setting. After a boot with the monitor connected, `HDMI/DP 1` (`DEV=3`) is the one.
  - Record: which option plays on the monitor, and `cat /proc/asound/card0/pcm3p/sub0/hw_params` while the game runs.
- [ ] `needs-hardware` **`auto` with and without a monitor that takes audio.**
  - Do: set Audio output to `auto`. Start a game with the DisplayPort monitor, then with the CRT behind the DP-to-VGA bridge (no ELD), then with a monitor that has no speakers.
  - Expect: the CRT and the monitor with no audio give the analog output. With the DELL the bench has three HDMI PCMs and one monitor, so `auto` also gives the first analog output, and the log says why. A card with one HDMI PCM (an AMD or NVIDIA GPU) and a monitor with audio gives that output.
  - Record: the `auto:` part of the log line for each case, and `cat /proc/asound/card0/eld#*`.
- [ ] `needs-hardware` **A monitor connected after the boot.**
  - Do: boot with no monitor on DisplayPort, then connect the DELL, then quit to the game list and start a game.
  - Expect: the list of the new run shows the HDMI/DP outputs again (the list is read at each start of the frontend), the chosen output plays on the monitor, and nothing stops while the monitor is connected.
  - Record: the ELD files and the log line before and after the connect.
- [ ] `needs-hardware` **A USB sound card by name, and its fallback.**
  - Do: plug a USB sound card, restart the frontend, choose it in Audio output, then start a game. Quit, unplug the card, and start the game again.
  - Expect: with the card, the sound comes from it. Without it, the notice "The audio output ... is not connected. The default output plays.", sound on the analog output, and `global.toml` still holds the name of the USB card. Plugged in again, the next run uses it with no change in the menu.
  - Record: the notices, the log lines and `audio.output` in `global.toml`.
- [ ] `needs-hardware` **A USB card unplugged during a game.**
  - Do: play a game with the USB card chosen, and unplug it.
  - Expect: the game goes on with no sound, no freeze and no crash. The next run falls back to the default output with the notice.
  - Record: what happened, and `dmesg | tail -20`.
- [ ] `needs-hardware` **The mixer of a USB card.**
  - Do: with a USB card plugged in at boot, read `amixer -c 1 scontents`.
  - Expect: its playback control (often `PCM` or `Speaker`) is at 0 dB and unmuted. A control with another name keeps its own state: write its name down for `S08neptron-mixer`.
  - Record: the control names and their state.

### Input (T18)

- [ ] `needs-hardware` **A USB gamepad.**
  - Do: on the x86_64 image, connect a gamepad before boot, then another one after boot, then disconnect one.
  - Expect: both are found, the buttons follow the gamepad map, and a disconnect releases its buttons.
  - Record: the gamepad model.
- [ ] `needs-hardware` **Hotplug with no libudev.**
  - Do: plug a gamepad in after start.
  - Expect: SDL3 finds it (inotify on `/dev/input`).
  - Record: the time to the first input.
- [ ] `needs-hardware` **A USB keyboard.**
  - Do: plug a keyboard in, use it, unplug it.
  - Expect: it is found, grabbed (no key reaches a console), mapped, and released when unplugged.
  - Record: the keyboard model.
- [ ] `needs-hardware` **Blind recovery from each device.** Needs EDID.
  - Do: hold the recovery combination on a gamepad, then on a keyboard, with no picture. Do it also from power-on.
  - Expect: the safe default comes back.
  - Record: the device and the time.
- [ ] `needs-hardware` **Recovery held at boot on a keyboard encoder.** Needs EDID.
  - Do: hold the combination on a keyboard encoder from power-on.
  - Expect: recovery triggers.
  - Record: the encoder model.
- [ ] `needs-hardware` **Start hold on a panel with no Select.**
  - Do: hold Start on an arcade panel encoder with no Select button.
  - Expect: the quick menu opens.
  - Record: the encoder model.

### Input (M04)

Use USB pads that SDL3 knows (an Xbox pad, a PlayStation pad, an 8BitDo pad). Use a game for two players and a game for four players on a core that reads four ports, for example a four-player NES game with the Four Score option of the core on. Open `Settings > Input` to read the ports.

- [ ] `needs-hardware` **Two pads in a game.**
  - Do: plug two pads before boot. Read `Settings > Input`. Start a two-player game and play a moment with each pad.
  - Expect: the panel shows the two pads as players 1 and 2, in the order the game uses. Each pad drives its own player.
  - Record: the pad models and the game.
- [ ] `needs-hardware` **Four pads in a game.**
  - Do: plug four pads. Start a four-player game.
  - Expect: each pad drives its player, in the order of the panel.
  - Record: the pad models, the core, and the core option for four players.
- [ ] `needs-hardware` **An unplug and a replug in a game.**
  - Do: in a two-player game, unplug player 1. Plug a third pad of another model. Plug player 1 again.
  - Expect: the third pad is not player 1 (the panel in the quick menu shows player 1 as away, then the third pad as player 3). Player 1 drives player 1 again after the replug, and no button stays down at the unplug.
  - Record: the pad models.
- [ ] `needs-hardware` **Two pads of one model across a launch.**
  - Do: plug two pads of the same model. Mark which is player 1 in the panel. Start a game, check which pad drives player 1, quit, and read the panel again.
  - Expect: the same pad is player 1 in the menus, in the game and after the quit.
  - Record: the model, and whether the event node of each pad stayed the same (`ls -l /dev/input/by-id` over SSH on a development image).
- [ ] `needs-hardware` **A fifth pad.**
  - Do: plug five pads, start a four-player game, press buttons on the fifth pad, then open the quick menu with it.
  - Expect: the fifth pad does not drive a player. Select and Start on it open the quick menu, and it drives the menu.
  - Record: the pad models.
- [ ] `needs-hardware` **The order after an unplug in the menus.**
  - Do: with two pads in the game list, unplug player 1 and plug it in again.
  - Expect: the panel shows the other pad as player 1 and the replugged pad as player 2 at once.
  - Record: the time until the panel changes.

### Input: every USB gamepad (M04b)

Use a USB pad that SDL3 has no mapping for: a cheap "USB Joystick" or "Generic USB Gamepad" with a PS3-type button order, and, when there is one, an arcade stick that reports its lever as axes. `docs/spec/input-generic-pads.md` has the layout.

- [ ] `needs-hardware` **An unmapped pad on the PC.**
  - Do: on the x86_64 image, plug the pad in the game list. Use the D-pad and every button in the menus. Start a game and press each button.
  - Expect: the pad gets a port. The D-pad (or the lever) moves in the menus, Cross is back (B) and Circle is accept (A). In the game every button of the PS3 order drives its RetroPad control, and Select with Start opens the quick menu.
  - Record: the pad name, its USB id (`lsusb`), its counts of buttons, hats and axes (the `input:` line of the log), and each button that is in another place.
- [ ] `needs-hardware` **An unmapped pad on the Pi.**
  - Do: the same on the Raspberry Pi image.
  - Expect: the same result as on the PC.
  - Record: the same as on the PC.
- [ ] `needs-hardware` **The notice of a new controller and its button.**
  - Do: plug the unmapped pad in the game list. Choose `Later` in the notice. Start a game, quit, and plug the pad again into another USB port. Then remove its `[[controller]]` table from `/state/config/input/pads.toml`, restart the machine, plug the pad during a game, and quit the game.
  - Expect: one notice `New controller` with the name of the pad. No notice after `Later`, on any port and after a restart. In the game no notice; it comes back in the game list. `Set up` opens the choice of the kind.
  - Record: the notice text as shown.
- [ ] `needs-hardware` **A pad that sends no input.**
  - Do: plug a pad that enumerates but sends only neutral reports (the PS3 arcade stick of the bench straight into the PC). Use the keyboard or another pad in the game list for more than 20 seconds.
  - Expect: one notice: `<name> is connected but sends no input. Try another USB port or a USB hub.` No second notice for that plug, and none in a game.
  - Record: the pad, the port, and whether the pad works behind a hub.
- [ ] `needs-hardware` **Two pads of one unknown model across a launch.**
  - Do: plug two pads of one model that SDL3 has no mapping for. Mark which is player 1 on `Settings > Input`. Start a game, check which pad drives player 1, quit, and read the panel again.
  - Expect: each pad keeps its port in the menus, in the game and after the quit. The two pads give one notice `New controller` together.
  - Record: the model, and the paths of the two pads (the `input:` lines of the log, or `ls -l /dev/input/by-path` over SSH on a development image).
- [ ] `needs-hardware` **A generic pad whose triggers rest at full travel.**
  - Do: plug a pad with no mapping whose axes 2 and 3 are analog triggers (many PS3-type pads report a released trigger at one end of the axis). Leave it untouched in the game list for a minute, then play a game.
  - Expect: the right stick of the generic layout reads the triggers. Record what a game sees with the triggers released: a right stick held to one side is a known limit of the generic layout, which a map of the player (M05) corrects. The menus must not scroll by themselves.
  - Record: the pad, and the value of axes 2 and 3 at rest and pressed.
- [ ] `needs-hardware` **The mapping files on the image.**
  - Do: read the log of a boot (`cargo xtask os logs`).
  - Expect: no `input:` line about `gamecontrollerdb.txt`: the NEPTRON file is in `/usr/share/neptron/input`, the community database in `/usr/share/sdl-gamecontrollerdb`, and neither has a damaged line.
  - Record: the lines about the mapping files, if any.
- [ ] `needs-hardware` **A pad that only the community database knows.**
  - Do: plug a pad that has a `platform:Linux` line in `/usr/share/sdl-gamecontrollerdb/gamecontrollerdb.txt` and no line in the built-in database of SDL 3.4 (compare the GUID of the `input:` line of the log with both). Use it in the game list and in a game.
  - Expect: no notice `New controller`. Its row on `Settings > Input` has no ` (generic)` suffix. Its face buttons, D-pad, Start and Select are where the standard layout puts them.
  - Record: the pad, its GUID, and any button in the wrong place.
- [ ] `needs-hardware` **Pads that work today keep their layout with the community database.**
  - Do: on an image with the community database, plug an Xbox 360 pad, then an 8BitDo pad. With each, use every button and the D-pad in the game list and in a game, and compare with an image with no community database (or with notes of such an image).
  - Expect: each pad opens with a known layout and no notice `New controller`. Every button and the D-pad work in the menus and in the game. The face buttons are in the same places as with no database: the same button accepts and the same button goes back in the menus, and each face button gives the same RetroPad button in the game.
  - Record: each pad, its GUID (the `input:` line of the log), and any button that moved.
- [ ] `needs-hardware` **The load time of the mapping files on the Pi 3.**
  - Do: build two development images of the Pi, one with `BR2_PACKAGE_SDL_GAMECONTROLLERDB` off. On each, read the time from the start of the frontend to its first frame in the log of a boot.
  - Expect: the image with the community file takes less than 50 ms more.
  - Record: both times.

### USB enumeration scheme

Every image has `usbcore.old_scheme_first=1` on the kernel command line (OP-112). With the default scheme, the Mad Catz PS3 FightStick TE (0738:8838) enumerates but sends only its neutral report until it loses power. Over SSH, `cat /sys/module/usbcore/parameters/old_scheme_first` shows `Y`.

Results recorded:

- 2026-11-18: on the PC, with the parameter set at run time, the stick gives input after a replug, and XInput pads work (the owner's report).

- [ ] `needs-hardware` **The stick at power-on on the PC.**
  - Do: plug the stick 0738:8838 into the PC, then power on. Use it in the game list and in a game.
  - Expect: the stick gives input after the boot, with no replug.
  - Record: the USB port, and the `input:` line of the log.
- [ ] `needs-hardware` **The stick replugged on the PC.**
  - Do: after the boot, unplug the stick and plug it in again, first into a port of the PC, then through a USB hub.
  - Expect: the stick gives input after each plug.
  - Record: the port, the hub model, and `dmesg | grep -i usb` for each plug.
- [ ] `needs-hardware` **The other USB devices of the bench on the PC.**
  - Do: plug in each USB device of the bench (keyboard, pads, the USB stick of the image, a hub), then read `dmesg`.
  - Expect: each device enumerates and works. No "device not accepting address" line in the kernel log.
  - Record: the devices, and any USB error line of `dmesg`.
- [ ] `needs-hardware` **The stick on the Raspberry Pi 3.**
  - Do: on the Pi image, plug the stick in before power-on, then replug it after the boot.
  - Expect: the stick gives input in both cases.
  - Record: the Pi model, and `cat /sys/module/usbcore/parameters/old_scheme_first`.
- [ ] `needs-hardware` **Every other controller of the owner.**
  - Do: on the PC and on the Pi, plug in each other controller of the owner, before power-on and after the boot.
  - Expect: each controller enumerates and gives input.
  - Record: each controller, its USB id (`lsusb`), and any controller that fails.

### Input remapping (M05)

`docs/spec/input-remapping.md` has the flow. Use a 240-line CRT picture (the 15 kHz safe start) for every check, so the texts of the mapping screen show at their real size. Use one pad that SDL3 has no mapping for and one known pad (an Xbox or 8BitDo pad). Keep a USB keyboard plugged.

- [ ] `needs-hardware` **An unknown pad mapped on the PC.**
  - Do: on the x86_64 image, plug the unknown pad in the game list. Choose `Set up` in its notice, then its kind. Answer each prompt on the pad; hold a button for 2 s on a control the pad lacks. Press A of the new map on `Keep`.
  - Expect: the mapping screen names the pad and each control, and every text is whole and sharp at 240 lines. A press moves to the next step at its release; a hold skips. After `Keep` the pad drives the menus with its new map at once, and `Settings > Input` shows `<name>` with its kind. In a game every mapped button drives its control.
  - Record: the pad, its counts (the `input:` lines of the log), and the content of `/state/config/input/pads.toml`.
- [ ] `needs-hardware` **An unknown pad mapped on the Pi.**
  - Do: the same on the Raspberry Pi image, on its composite output.
  - Expect: the same result as on the PC.
  - Record: the same as on the PC.
- [ ] `needs-hardware` **A known pad remapped.**
  - Do: open `Settings > Input`, the row of the known pad, `Map buttons`. Swap A and B in the answers, and keep.
  - Expect: the page shows `Layout: custom`, and A and B are swapped in the menus and in a game. The gamepad is read by the raw indices of its joystick: every other button stays where its answer put it. `Reset layout` brings the standard layout back at once.
  - Record: the pad, and the binding of each control on its page before and after.
- [ ] `needs-hardware` **No dialog takes the wrong button.**
  - Do: on a real pad with Accept and Back swapped (a remap of A and B), open each dialog with a choice: a confirm of `Restart`, the keep prompt of the quick menu, a notice with `Set up`, the trial `Keep this layout?`. Press the physical button that is now Back in each.
  - Expect: no dialog is cancelled or confirmed by the wrong button. Back does nothing in a dialog with two buttons or more; only Accept chooses, on the focused button, and the focus starts on the safe choice. A notice with `OK` alone closes on either button. The two trials differ: Back gives the old layout or the old picture back at once. The trial of a layout starts on `Keep`, and gives the old layout back after 15 s with no input.
  - Record: the pad, the dialogs tried, and what each press did.
- [ ] `needs-hardware` **A trigger that rests at full travel.**
  - Do: map a pad whose triggers report their rest at one end of an axis. Press each trigger at its prompt.
  - Expect: L2 and R2 read `Axis N +` on the page, a released trigger is never down, and no prompt moves on by itself.
  - Record: the pad and the axes of its triggers.
- [ ] `needs-hardware` **Cancel with no working button.**
  - Do: start `Map buttons`, then press the Back key of the keyboard (the Z key by position). Start it again and touch nothing for 15 s. Start it again, answer every prompt, and touch nothing in the trial.
  - Expect: each time the old layout comes back and nothing is written. The countdown of the prompt and of the trial counts down each second.
  - Record: what the screen showed at each end.
- [ ] `needs-hardware` **The layout after a reboot.**
  - Do: keep a layout, reboot the machine, and plug the pad into another USB port.
  - Expect: the pad has its layout at once, with no notice `New controller`. Two pads of the model both have it.
  - Record: the pad and the ports.

### Input: 3D pads (S03)

`docs/spec/pad-model.md` has the rules. Run `cargo run -p neptron-input --features sdl3 --example gamepads` for the read-outs, then the checks in the menus and in a game. The PlayStation and Dreamcast checks wait for S10 and S11.

- [ ] `needs-hardware` **A DualShock-class pad (DualShock 4, Xbox or 8BitDo Pro).**
  - Do: on the PC and on a Pi 4, move both sticks to each end, press L3 and R3, and press each trigger slowly to full travel.
  - Expect: LeftX, LeftY, RightX and RightY reach -32767 and 32767 and give 0 at rest. L2Analog and R2Analog rise from 0 to 32767 with the travel, L2 and R2 go down at half travel, and both read 0 at rest. In the game list the left stick moves the focus as the D-pad and repeats when held.
  - Record: the pad, the SDL3 name, and the value of each trigger at rest and at full travel.
- [ ] `needs-hardware` **A pad with digital triggers only (Switch Pro, or an 8BitDo pad in Switch mode).**
  - Do: press ZL and ZR.
  - Expect: L2Analog and R2Analog read 0 or 32767, never a value between, and L2 and R2 follow them.
  - Record: the pad and the values.
- [ ] `needs-hardware` **An arcade stick with 8 buttons.**
  - Do: move the lever and press each button, in the menus and in a 2D game.
  - Expect: the lever is the D-pad. The buttons of L2 and R2 give 0 or 32767 on their trigger axes. With a Dreamcast game (S11), L and R of a pad that has no L2 and no R2 press the triggers at full travel.
  - Record: the stick, its SDL3 mapping or generic layout, and which buttons are L2 and R2.
- [ ] `needs-hardware` **A worn stick at rest.**
  - Do: leave an old pad at rest in the game list for one minute.
  - Expect: the focus does not move, and the sticks read 0. A drift past the dead zone becomes an open point.
  - Record: the pad and the largest value at rest.

### App and launcher (T27)

The boot of the image, the crash of the frontend and the blind recovery from each device are in "The PC image (T28)", "KMS backend (T23) and blank (C07)" and "Input (T18)".

- [ ] `needs-hardware` **SIGTERM to the launcher.**
  - Do: `kill -TERM` the launcher.
  - Expect: it forwards SIGTERM, and the frontend leaves a validated mode on the wire.
  - Record: what the monitor shows.
- [ ] `needs-hardware` **A connector change.** Needs EDID.
  - Do: change the connector in `global.toml`, and boot.
  - Expect: a new connector is a new place of the guard. With `display.monitor = "auto"` the EDID profile is the safe default, so no boot prompt shows. With a named preset that is not the last known good of the new place, the boot prompt shows (`docs/spec/display-guard.md`, rule 3).
  - Record: the setting, and what the prompt says.

### Flow defects (C10)

Each check is `needs-hardware`.

- [ ] Do: on a PC with a DVI-I output, boot once with a flat panel on DVI-D pins and once with a CRT through a DVI-I to VGA adapter, with `display.output` = `auto`. Expect: the log line of the open names the DVI-I connector, a panel is chosen as a digital output and the CRT as an analog one, and a CRT profile prefers the DVI-I connector only for the CRT. Record: the `subconnector` value and the first 32 bytes of the EDID (`/sys/class/drm/card0-DVI-I-1/edid`) for both.
- [ ] Do: in a game, hold Select and Start for 5 s. Expect: the quick menu opens after 0.5 s, then at 5 s a short 880 Hz tone and the safe picture, with the game paused under the menu and the notice "Safe mode: the picture was reset. ..." over it. The game did not pause itself or reset during the hold. Record: whether the tone sounds whole and whether the game sound is late after the resume.
- [ ] Do: boot once with the state partition damaged (for example `dd if=/dev/zero` over its first MiB on a copy of the stick) and once on a stick with no free space after the state partition. Expect: `/run/neptron/storage.toml` names the RAM folder and its reason, the log has `neptron: storage: ...`, and a Warning notice shows until OK. Record: the file and the notice text.
- [ ] Do: in a game, tap Select and Start together, then hold them for 2 s and let go. Expect: the tap opens nothing; the hold opens the quick menu 0.5 s after both are down, before the release. The tap opens no menu, and the game gets both presses, late by at most the tap. With the hold, the game gets no press from the button that completed the combination, and no press of either when the menu closes. Record: how late the menu feels after 0.5 s.

### Library rescan (C14)

Each check is `needs-hardware`.

- [ ] Do: with the game list on screen, copy a ROM into `roms/nes` of the exFAT share over the network (SMB or `scp`), then open `Settings > Library` and accept `Rescan games`. Expect: the row is disabled with `Scanning...`, then a notice `1 game added.`, and the game is in the list with no restart. Record: the time from the press to the notice for the library on the stick, and the game count.
- [ ] Do: start a game, copy a ROM into the share over the network while it runs, then quit the game. Expect: the list that comes back holds the new game, and the notice says `1 game added.`. Then `stat -c '%y' /share/roms/nes` before and after one more copy. Expect: the folder time changes with each new file on the exFAT driver of the image. Record: both times.
- [ ] Do: on a Windows PC and on a Mac, add a ROM to the share partition of the stick, then read the time of its folder on the device (`stat -c '%y'`) and compare it with the time before. Record: whether each system changed the folder time. A new boot reads every folder, so the game shows in both cases; the record says whether a check after a game would also find such a change.

### Network share (C13)

Each check is `needs-hardware`. `docs/spec/network-share.md` is the spec. Use the release image unless a check says otherwise, with the PC on the router by an Ethernet cable. `<name>` is the name of the machine (`Settings > Network`, row `Name in use`, for example `neptron-7f3a`; `docs/spec/machine-name.md`), `<NAME>` the same in upper case.

- [ ] Do: boot with no cable, then boot with a cable. Expect: the time from power-on to the first frame is the same within 1 s; with no cable, no line on the console waits for DHCP. Record: both times.
- [ ] Do: boot with no cable, wait for the game list, then plug in the cable. Expect: within 30 s the router lists `<name>` with an address, and `\\<address>\share` opens from another computer. Record: the time from the plug to the address.
- [ ] Do: from Windows 11 (24H2 or later, note the edition), open `\\<NAME>\share`, then `\\<name>.local\share`, then `\\<address>\share`, with no change on Windows. Expect (from the spec): a refusal, because Windows 11 24H2 requires signing and refuses guest logons. Then turn on "Enable insecure guest logons" and turn off "Digitally sign communications (always)" (or `Set-SmbClientConfiguration -EnableInsecureGuestLogons $true -RequireSecuritySignature $false`) and try again. Expect: the share opens with `roms` and `bios`, with no password prompt. Record: the edition and build, the error text of the first try, which names resolve, and whether the machine shows as `<NAME>` in the "Network" view (expected: yes, through `wsdd2`).
- [ ] Do: on Windows 11 24H2 with no change on Windows and no stored credential for the machine (`cmdkey /list`), open `\\<NAME>\share` in Explorer. Expect (from the spec): an error and no prompt, because Windows sends its own account name, which becomes a guest. Record: the exact text of what Explorer shows, and whether a prompt for a name and password appears.
- [ ] Do: from Windows 11 24H2 with no change on Windows, `net use \\<NAME>\share /user:neptron neptron`, then copy a file in; then remove the connection (`net use \\<NAME>\share /delete`) and try "Map network drive" with "Connect using different credentials", and then a Windows credential for `<NAME>` in Credential Manager with a plain Explorer open. Expect: each way opens the share read-write, and the copy succeeds: the system user `neptron` cannot write `/share`, so a successful copy proves that the forced user `nobody` is in use. Record: which ways work. From a Mac: `smbutil view //neptron:neptron@<address>` lists `share` and `IPC$`, and `smbutil view -g //<address>` (guest) lists them too. Record: the edition and build, and the outputs.
- [ ] Do: on the development image, `grep neptron /etc/passwd /etc/shadow`, then `ssh neptron@<address>`. Expect: the shell is `/bin/false`, the shadow field is `*`, and SSH refuses the login. Record: the lines and the SSH error.
- [ ] Do: the same from Windows 10 (Home or Pro, note which). Expect: the share opens as guest with no change. Record: the edition, build and result.
- [ ] Do: on macOS, Finder, Go, Connect to Server, `smb://<name>.local/share`, Connect As Guest; also look under "Network" in the sidebar. Expect: the share opens read-write; `<name>` shows under "Network". Record: the macOS version, and whether a `._<name>` file appears next to a copied ROM.
- [ ] Do: on Linux (GNOME Files or KDE Dolphin), open "Other Locations" or "Network", then `smb://<name>.local/share` as anonymous. Expect: `<name>` shows in the list and the share opens read-write. Record: the desktop and version.
- [ ] Do: copy a 2 GB file and a folder of 500 small files into `roms/nes` from Windows, then from macOS. Expect: the copies finish; the SHA-256 of the large file on the PC (`sha256sum` over SSH on the development image, or on another computer after the stick is moved) equals the source; during the copy a game runs with no audio dropout. Record: the copy speed in MB/s and any dropout.
- [ ] Do: start a copy of a 2 GB file and pull the Ethernet cable in the middle. Expect: the client reports an error; the PC keeps running; after the cable is back the share opens again and the copy can be done again; the cut file is on the share with a smaller size. Record: what the client said, and the size of the cut file.
- [ ] Do: on the development image, start a copy of a 2 GB file and run `poweroff` over SSH during the copy (`Settings > Machine > Shut down` runs the same steps). Expect: the console shows `neptron-share` stop with no "still has sockets" line, and the share partition unmounts with no error; on the next boot `dmesg | grep -i exfat` shows no dirty-volume message. Record: the shutdown lines of the console.
- [ ] Do: start a copy of a 2 GB file and cut the power during the copy. Expect: the next boot mounts the share partition; the files copied before stay; the cut file may be short or missing. Record: `dmesg | grep -i exfat`, and whether `/run/neptron/storage.toml` says `share = "partition"`.
- [ ] Do: on the development image, `touch /state/network-share-off`, reboot, and try to open the share; then `netstat -ltnu`. Expect: no share and no `<name>.local`; nothing listens on 445, 5353, 3702 or 5355. Remove the file and run `/etc/init.d/S45neptron-share restart`. Expect: the share opens at once. Record: the `netstat` output of both states.
- [ ] Do: on the release image, from another computer, `nmap -sT -sU -p 1-65535 <address>` (or a TCP scan of all ports and a UDP scan of 53, 67, 68, 137, 138, 5353). Expect: TCP 445, UDP 5353, UDP and TCP 3702 and UDP and TCP 5355 open (the last four are `wsdd2`), UDP 68 open or filtered while the PC holds a lease, nothing else. Record: the scan output.
- [ ] Do: on the release image, on a network where the router gives IPv6 addresses, from a second computer: `ping6` the PC (its link-local address `fe80::...%<interface>` and any global address the router lists for it), and open the share over IPv6 (`smbclient -L //[<IPv6 address>] -N`, or `\\<address>.ipv6-literal.net\share` from Windows). Then from the same computer, over IPv4 on the LAN, open `\\<IPv4 address>\share`. Expect: `ping6` and the SMB connection over IPv6 fail; over IPv4 on the LAN it works. On the PC (development image) `ls /proc/net/if_inet6` gives "No such file" and `iptables-legacy -S neptron-lan` ends with `-A neptron-lan -j DROP`. Record: the outputs, on the PC and on a Raspberry Pi 3.
- [ ] Do: from Windows, try `\\<NAME>\state`, `\\<NAME>\root`, and in the share make a shortcut or a link that points to `/state` (from Linux: `smbclient //<name>.local/share -N -c 'symlink ../.. up'`). Expect: no other share; the link is refused or cannot be followed. Record: the error texts.

### Network panel (M03)

Each check is `needs-hardware`. `docs/spec/network-panel.md` is the spec. Use the release image, with the machine on the router by an Ethernet cable unless a check says otherwise.

- [ ] Do: on the PC, boot with the cable in, wait for the game list, open `Settings > Network`. Expect: `Address eth0` with the address that the router lists for `<name>`, `Name` `Automatic (<name>)`, `Name in use` `<name>`, `Local name` `<name>.local`, `Share` `On`, and the two share paths with that address; `\\<address>\share` from Windows and `smb://<address>/share` from a Mac open the share as the panel says. Record: the address, the router's address for `<name>`, and whether each path opened.
- [ ] Do: the same on the Raspberry Pi 3 (its USB Ethernet port appears after the boot). Expect: the port name of the Pi (`eth0`, or an `enx...` name) with the address the router lists; every row fits with no `...`. Record: the port name and the address.
- [ ] Do: boot with no cable, open `Settings > Network` and stay there. Expect: `Address` `None (no cable or no network)`. Plug in the cable. Expect: within about 2 s after the router gives the lease (the console line `neptron: address eth0 ...` on the development image), the row changes to `Address eth0` with the address, with no key press. Record: the time from the plug to the change on screen.
- [ ] Do: with the panel open and an address on screen, pull the cable, wait 30 s, then plug it in again. Expect: the address row goes back to `None (no cable or no network)` once `udhcpc` drops the lease (or stays, when the lease is kept: record which), and the address shows again after the replug. Nothing else on screen changes; the menu stays responsive. Record: what the row shows at each step and how long each change took.
- [ ] Do: on the PC, plug in a USB Ethernet adapter with a second cable after the boot, with the panel open. Expect: a second address row for the adapter's port, in the order of the port names; the share paths keep the first address. Record: both port names and addresses.
- [ ] Do: on the development image, `touch /state/network-share-off`, reboot, open the panel. Expect: `Share` `Off`, and no `Local name` row, no share path and no account rows. Remove the file and reboot. Expect: the rows are back. Record: what the panel shows in each state.
- [ ] Do: on a 15 kHz CRT (the PC with a 15 kHz display, or the Pi on a composite TV), open the panel. Expect: every row reads clearly, the dotted address and the `\\` and `/` of the paths included. Record: a photo of the screen.

### Two machines on one network (T110)

Each check is `needs-hardware`. `docs/spec/machine-name.md` is the spec. Two NEPTRON machines (a PC and a Raspberry Pi 3, or two of one kind) with the release image, both on one router by Ethernet. Clients: a Windows 10 or 11 PC, a Mac, an iPhone, and a Linux PC with GNOME Files or KDE Dolphin. Write both images new before the first check, so both start with the automatic name.

- [ ] Do: boot both. On each, `Settings > Network`. Expect: two different names `neptron-xxxx`, the same name after a reboot, and the same name again after a new write of the image on the same hardware (a Pi from its serial, a PC from its wired port or its board UUID). Record: both names, and the `source` of `/run/neptron/name.toml` on the development image.
- [ ] Do: on Windows, open "Network" in Explorer and wait 1 minute. Expect: both machines as `NEPTRON-XXXX`, each opening its own share; `\\neptron-xxxx\share` and `\\neptron-xxxx.local\share` open the right machine. Record: the Windows edition and build, what the Network view shows, and which names resolve (LLMNR, mDNS, router DNS).
- [ ] Do: on the Mac, Finder, "Network" in the sidebar, then Go, Connect to Server, `smb://neptron-xxxx.local/share` for each. Expect: two entries with the two names; each opens its own share. Record: the macOS version and the two entries.
- [ ] Do: on the iPhone, Files, Connect to Server, `neptron-xxxx.local` for each, as Guest. Expect: each opens its own share. Record: the iOS version and the results.
- [ ] Do: on Linux, GNOME Files "Other Locations" or Dolphin "Network". Expect: two entries with the two names (mDNS, and WS-Discovery where the desktop has it), each opening its own share. Record: the desktop, its version and the entries.
- [ ] Do: on the router, look at the list of DHCP clients. Expect: two clients with the two names. Record: the router model and the list.
- [ ] Do: pick the same name (`neptron-den`) on both under `Settings > Network > Machine name`. Expect: the row `Name at next start` `neptron-den` on both. Reboot the first machine, wait for its game list, then reboot the second. Expect: the second shows the notice `Another machine on the network has the name neptron-den...` within 10 s of its game list, and the row `Warning` `Another machine has this name` in its Network panel; the first shows nothing. Record: what each client of the checks above shows now (two entries with one name, `neptron-den-2` in Finder, or one entry), and which machine `\\neptron-den\share` opens.
- [ ] Do: on the second machine pick `Automatic` again and reboot it. Expect: no notice and no `Warning` row; both names show again in every client. Record: how long Windows and the Mac take to show the old name gone.
- [ ] Do: on one machine, write `network.name = "Living Room"` under `[network]` in `neptron.toml` on the boot partition (or in `/state/config/global.toml` on the development image) and boot twice. Expect: at the second boot the notice `The name "Living Room" in the settings file is not valid...`, and the machine keeps its automatic name. Record: the notice and the name.
- [ ] Do: update a machine that runs an image from before T110, with its state partition kept (on the development image: `cargo xtask os push`). Expect: at the first boot of the new image the notice `This machine has a new name on the network: neptron-xxxx...` once, and not at the next boot. Record: the notice and the name.

### Reboot and shut down (C17)

Each check is `needs-hardware`. `docs/spec/ui-navigation.md`, "The Machine panel", is the spec, and `docs/flows/01-power-on.md`, "Shutdown", the order of the steps. Use the release image unless a check says otherwise, with the serial console on `ttyS0` when one is at hand.

- [ ] Do: in the game list, `Settings > Machine > Shut down`, accept, then right and accept. Expect: the box `Shutting down...` (no buttons) replaces the question at once and stays, in the menu mode, until the launcher stops, then the screen goes dark and the PC turns off (fans and power light off) within 15 s. The CRT gets no mode outside its limits at any time: the last mode is the validated menu mode, then no signal. Record: the time from the accept to the power-off, and the console lines `neptron-launch: the frontend asks for a power-off; /sbin/poweroff`, `neptron-stop: ...`, `neptron-share` and the unmount.
- [ ] Do: on the development image, change the volume in `Settings > Audio`, then `Settings > Machine > Shut down`. Boot again. Expect: the volume is kept; `dmesg` shows no ext4 journal recovery for the state partition (`e2fsck -p` reports it clean) and no exFAT dirty-volume message for the share partition. Record: the `neptron-storage:` and `e2fsck` lines of the next boot, and `dmesg | grep -i -e exfat -e ext4`.
- [ ] Do: `Settings > Machine > Restart`, confirmed. Expect: the PC starts again and reaches the game list with the settings kept; the firmware POST mode is the only mode the monitor sees between the menu mode and the first NEPTRON picture. Record: the time from the accept to the first picture.
- [ ] Do: in a game, open the quick menu, `Settings > Machine`. Expect: both rows are dim with `Not during a game`, and accept does nothing. Quit the game, then shut down from the game list. Expect: the game's save RAM is on disk at the next boot. Record: the save file time.
- [ ] Do: open the confirm question and press accept at once. Expect: `Cancel` has the focus and the question closes with no shutdown. Record: nothing if it holds.
- [ ] Do: on a PC whose firmware has no ACPI power-off (if one is at hand), shut down. Expect: the file systems are unmounted and the kernel halts; the screen stays dark. Record: the last console line.

### The share partition on the first boot (C16)

Each check is `needs-hardware`. Before each one, read `/run/neptron/storage.toml`, `grep neptron-storage /var/log/messages` and `/state/log/storage.log` over SSH (or `cargo xtask os logs --host <address>`; on the release image, read `log/storage.log` of the state partition on a Linux computer), and keep them in the record. In QEMU, `cargo xtask os share-check` runs the case of a stick written again; a real stick on a real USB port can behave in another way.

- [ ] Do: write the new image with `dd` over a stick that has an older NEPTRON image with a share partition at the same start and files on it, then boot. Expect: `share = "partition"` on this first boot, with no notice; the syslog lines say that an old exFAT share starts at the planned sector, that the table holds partition 4 as planned, and that `/dev/sda4` is mounted at `/share`; no line says "formatting"; the files are there, and `\\NEPTRON\share` shows them. Record: the syslog lines, the exit status of sfdisk and of `blockdev --flushbufs` in them, every `sfdisk --dump try` and `addpart try` line, and `sfdisk --dump /dev/sda`.
- [ ] Do: the first boot of the new image on a new stick (larger than the image, never used). Expect: `share = "partition"`; the syslog lines say that partition 4 is made and formatted exFAT; a file put there from another computer is there after a second boot. Record: the syslog lines.
- [ ] Do: write the image to a stick that has other partitions after the end of the image (for example a stick that held another system, with a partition at the planned start of the share). Expect: no format of any space that holds a filesystem; when a partition 4 or a filesystem is in the way, `share = "ram"` with a reason that names it, and the notice shows the same reason. Record: `sfdisk --dump /dev/sda` before the boot, the syslog lines, and the notice text.
- [ ] Do: write the image to a new stick of 32 GB or more, boot it, and pull the power cord while the first boot formats the share (the console or the serial log shows `formatting it exFAT`). Boot again. Expect: no second format; either the share mounts (the format had ended), or `share = "ram"` with `share_first_format = "interrupted"` and the notice "The first format of the share partition did not finish...". Record: the storage lines of both boots, `/state/share-pending` or `/state/share-format-interrupted` after the first boot, and the time of `mkfs.exfat`.
- [ ] Do: on the stick of the first check, run `dmesg | grep -i -e sda -e 'sync cache' -e 'I/O error'` after the first boot. Record: the lines. They show whether the stick fails a cache flush, which makes sfdisk exit with an error after it wrote the table.

### The checks of the state and the share partition after a power cut

Each check is `needs-hardware`. Read `/run/neptron/storage.toml` and `/state/log/storage.log` after each boot, as for C16. The script tests run each branch against fakes; these checks prove the real tools on a real stick.

- [ ] Do: copy a large ROM set to `\\NEPTRON\share` from a PC and pull the power cord in the middle of the copy, then boot. Expect: the storage log has `fsck.exfat /dev/sda4: clean` or `fsck.exfat repaired /dev/sda4 (exit 1)`; `share = "partition"` with no `share_read_only`; the ROMs that were there before the copy are complete (compare a checksum). Record: the `fsck.exfat` lines and the time of the check (the `neptron-storage` lines before and after it in `/var/log/messages`).
- [ ] Do: on a stick of 32 GB or more with a full share (many small files), time the `fsck.exfat -n` of a boot. Expect: well under the 120 s limit (`SHARE_CHECK_SECONDS`). Record: the time and the file count.
- [ ] Do: damage the share on another computer so that `fsck.exfat -p` leaves errors (for example, overwrite part of the FAT with `dd`), then boot. Expect: `share_read_only = true` with the reason in `storage.toml`, the notice "The share partition is read-only...", the games still start, a copy of a new file over SMB fails, and nothing is formatted. Record: the notice, the `fsck.exfat` lines and its exit code.
- [ ] Do: on the development image, find the exit codes of the `fsck.exfat` of the image: `fsck.exfat -V`, then on a spare exFAT stick that is clean `fsck.exfat -n /dev/sdX1; echo $?` (expect 0), and after damage on a PC (for example a cleared bit of the allocation bitmap) `fsck.exfat -n` (expect 4) and `fsck.exfat -p` (expect 1). The storage script relies on these codes; they were not checked against the exfatprogs source. Record: the version and the three exit codes.
- [ ] Do: on the development image, `mount | grep /state`. Expect: `errors=remount-ro` in the options. Record: the line.
- [ ] Do: damage the state partition on a Linux computer so that `e2fsck -p` exits with 4 (for example, `debugfs -w -R "clri <inode of a file in /saves>"`), then boot. Expect: the storage log has `e2fsck -p ... left errors (exit 4); e2fsck -fy repairs it once`, the `e2fsck -fy:` lines, and the repair line; `state = "partition"`; the notice "The state partition had errors, and they were repaired..."; the other saves are there. Record: the lines and the notice.

### The format of the share partition that the user confirms (C18)

Each check is `needs-hardware`. Read `/run/neptron/storage.toml`, `grep neptron-storage /var/log/messages` and `/state/log/storage.log` before and after each boot, as for C16. In QEMU, `cargo xtask os share-check --case offer --case retype` runs these steps on a virtual disk; a real stick can behave in another way.

- [ ] Do: on a stick with the image, zero the head of the share partition on another computer (`dd if=/dev/zero of=/dev/sdX4 bs=1M count=16`; partition 4 stays in the table), then boot. Expect: `share = "ram"` and a notice that ends with `Settings > Machine can format it.`; `Settings > Machine` shows `Format share`; its question names the size of partition 4 in GB. Record: the notice text, the size in the question and `sfdisk --dump /dev/sdX` before the boot.
- [ ] Do: on a stick with the image and a share, run `wipefs -a /dev/sdX4` on another computer, then boot. `wipefs` clears the main exFAT boot sector only. Expect: `share = "ram"`, no `Format share` row, and the line `it holds an exFAT backup boot sector (sector 12), so it is a damaged share`. Record: the line.
- [ ] Do: confirm the format. Expect: the working box `Formatting at the next start...`, a reboot, then `share = "partition"`, the Info notice `The share partition is formatted.`, and no `share-format-request` on the state partition. Record: the storage lines of both boots, and the time from the confirm to the game list.
- [ ] Do: as above, but first change the type of partition 4 to 83 on another computer (`sfdisk --part-type /dev/sdX 4 83`). Expect: the offer, then after the confirm the line `sfdisk --part-type /dev/sda 4 7 exit 0` (or another exit with the table read back as type 7), the format and the mount. Record: the lines, and `sfdisk --part-type /dev/sdX 4` on another computer after the boot.
- [ ] Do: on a stick with a share that holds files, plant a request file by hand over SSH (`printf 'device=/dev/sda4\nstart=<start>\nsize=<size>\ntype=7\n' > /state/share-format-request; sync`) and reboot. Expect: the files stay; the Warning notice `The share partition was not formatted (...it holds a filesystem or a partition table).`; no request file after the boot. Record: the notice and the lines.
- [ ] Do: on a stick with an empty partition 4 of 32 GB or more, time the boot that offers the format. Record: the time of the storage script (the first and last `neptron-storage` lines of the boot in `/var/log/messages`), which includes the scan for an old share inside the partition.
- [ ] Do: on another computer, make an ext4 file system on partition 4 of a stick, then wipe only its first 1 MiB (`dd if=/dev/zero of=/dev/sdX4 bs=1M count=1`), and boot. Expect: `share = "ram"`, no `Format share` row, and the line `cannot be offered a format: it holds an ext2, ext3 or ext4 superblock at byte <n>`. Record: the line, and the block size of that file system (`dumpe2fs -h` before the wipe).
- [ ] Do: on a stick of 32 GB or more with an empty partition 4 at the planned start, time the boot that offers the format and the boot of the request. Record: the first and the last `neptron-storage` line of each boot in `/var/log/messages`, and the count of 1 MiB steps (4096 at most for a partition 4 at the planned start).
- [ ] Do: on a stick whose partition 4 starts 2 to 4 GiB after the planned start (made on another computer, empty), time the boot that offers the format. Expect: the offer, after up to 8192 steps. With a gap of more than 4 GiB, expect `it cannot be checked` and no offer. Record: the times and the lines.
- [ ] Do: write the image to an SD card or stick that held Raspberry Pi OS (or RetroPie, or Armbian) before, with no wipe, and boot. Expect: on the first boot the share partition is made, formatted and mounted (`share = "partition"`), with no offer and no notice. Record: the storage lines of the boot, and the old layout of the card (`sfdisk --dump` before the write).

## 4. PC with a 15 kHz display

These need a 15 kHz display (a SCART TV or an arcade monitor) on a PC output. They are not part of the MVP exit. The PC has no interlace (`intel_gen9`, `interlace = false`), so the interlaced checks are in section 6.

- [ ] `needs-hardware` **The self-test on a 15 kHz profile.**
  - Do: on a 15 kHz display, `neptronctl selftest video --profile generic_15 --connector <name> --i-have-checked-the-monitor generic_15`.
  - Expect: 240p, 288p and the super-width modes pass. On i915 the interlaced families are not tested, because the capability table has no interlace.
  - Record: the same fields as on the bench.
- [ ] `needs-hardware` **The spike with 480i on 15 kHz.** (T23, OP-030)
  - Do: `kms-spike ntsc --connector <name> --allow-low-pclock 6000000 --allow-interlace --modes 240p,480i --i-have-checked-the-monitor`. The spike has its own GPU values; `--allow-interlace` lets it commit 480i, which the product refuses on the PC.
  - Expect: the test-only commit of 480i with a linear dumb buffer passes or fails with a clear error.
  - Record: the result, and `flip_cadence`: i915 signals one flip per field (about 59.94 per second) or per frame (about 29.97).
- [ ] `needs-hardware` **A 15 kHz super-width mode on i915.** (T23)
  - Do: set 1920x240 at 60 Hz of `generic_15`, with the pixel clock floor of the capability table.
  - Expect: the test-only commit and the commit pass, the read back equals the request field by field, and the monitor syncs.
  - Record: the self-test report.
- [ ] `needs-hardware` **A Mega Drive game with a whole-kHz clock.** (C09)
  - Do: on a 15 kHz CRT, play a Mega Drive game at 320x224 on `generic_15` (horizontal total 411).
  - Expect: the picture is centred and has the right width.
  - Record: the position against a console or a test pattern.
- [ ] `needs-hardware` **Space Invaders on `arcade_15`.** (C02)
  - Do: play it on an arcade monitor.
  - Expect: the mode runs at 16.135 kHz, the picture locks, and the height is correct.
  - Record: the mode in the quick menu.
- [ ] `needs-hardware` **Donkey Kong unrotated on `arcade_15`.** (C02)
  - Do: play it on an arcade monitor.
  - Expect: the mode runs at 16.181 kHz and the picture locks.
  - Record: what the crop hides.
- [ ] `needs-hardware` **The quick menu over a 224-line game is soft and whole.** (L4, `docs/spec/ui-layout.md` section 6.4.1)
  - Do: on `generic_15`, play a SNES or Mega Drive game at 224 lines and open the quick menu, then a dialog of the quick menu.
  - Expect: every line of each glyph shows, a little soft (`SharpBilinear` on 240 canvas lines in 224 lines). No line of a glyph is missing, and the text is readable.
  - Record: a photo of the quick menu, and how soft the text looks at a normal distance.
- [ ] `needs-hardware` **The shape and the size of the screen simulator's 15 kHz tube.** (T101)
  - Do: on `generic_15` and on `arcade_15`, set the size controls once so that a 320x240 test card at 60 Hz fills the screen. Then show, with no new adjustment, the gate cases `snes_256-generic_15` (224 lines), `ps1_320-generic_15` and `ddonpach-generic_15-auto` (248 lines at 57.55 Hz). Measure with a ruler the width and the height of the circle and of the red border of each card.
  - Expect: the circle and the border have the shape that `cargo xtask screen gate` gives for the case (for example -0.7 % against the console for a 224-line SNES game), within 1 %. The simulator assumes that a 15 kHz tube is set up once for 240 lines at 60 Hz (`TUBE_15KHZ_FIELD_MHZ`).
  - Record: the two sizes of each card in millimetres, the monitor, and whether the assumption holds.
- [ ] `needs-hardware` **The width of a console picture against the real console.** (T104, `docs/spec/console-line-width.md`)
  - Do: connect a real Mega Drive (or SNES, or PlayStation) and the PC to one 15 kHz monitor on `generic_15`, through a switch, and do not touch the size controls between the two. Show the same H40 game (or a test card of 320 pixels) on both. Measure the width of the picture of each with a ruler.
  - Expect: the two widths agree within 1 %. Before T104 the PC picture was about 2.5 % wider.
  - Record: the two widths in millimetres, the monitor and the console.
- [ ] `needs-hardware` **The position of a console picture, for a later task.** (T104)
  - Do: in the setup of the check above, measure the distance from the left edge of the glass to the left edge of the picture, and from the right edge of the picture to the right edge of the glass, for the console and for the PC.
  - Expect: no expectation. T104 keeps the centre of the mode of Switchres; the position is a later task, and these numbers decide it.
  - Record: the four distances in millimetres.
- [ ] `needs-hardware` **The edges of a Neo Geo game on `generic_15`.** (T104)
  - Do: play a Neo Geo game (for example `mslug`) from the `neogeo` folder and then from the `arcade` folder, on `generic_15`, with the size controls set for 320x240 test cards. Look at the left and the right edge of the picture.
  - Expect: one mode for both folders (1520x224 at 59.17 Hz in the log). The picture is 50.07 microseconds wide, the longest time the porches allow at 90 % of the preset; the edges are straight, with no bend or fold at the left, and no picture shows in the blank.
  - Record: the mode line of the log for each folder, and a photo of each edge.

- [ ] `needs-hardware` **The overscan of a TV.** (T101)
  - Do: on an NTSC and a PAL TV on the composite output of the Pi, show the gate case `ps1_320-ntsc` (and `ps1_320-pal`) and read the first and the last line number of the card that show, and the columns of the red border.
  - Expect: about 5 % of the 4:3 picture hidden at each side (`TV_OVERSCAN_PERMILLE`): 12 lines at the top and the bottom of a 240-line field.
  - Record: the lines and the columns that each TV hides.
- [ ] `needs-hardware` **A SCART TV.** (MVP exit, not required for the MVP)
  - Do: with a 15 kHz profile, show 288p at 50 Hz and 240p at 60 Hz. 576i needs interlace: it is checked on the Pi composite output (section 6, "TV standard on Composite-1 (P05)").
  - Expect: each mode is stable.
  - Record: the TV model and the result.

## 5. Raspberry Pi 3 on HDMI (P04)

Each check is `needs-hardware`. The image is `images/rpi-arm64-dev/neptron-rpi-arm64.img` (development variant, built with `--dev-key`) unless the check says release. The setup: a Pi 3 B+ or 3 B, a 2.5 A power supply, an HDMI flat panel, a USB gamepad, Ethernet with DHCP, and a 3.3 V USB serial adapter on GPIO 14 (TX), 15 (RX) and ground at 115200 baud. QEMU does not boot this image.

With an HDMI display that answers within 3 s (`COMPOSITE_FALLBACK_WAIT_NS`), the frontend drives HDMI through the panel path. With none, it opens `Composite-1` (section 6).

Results recorded: none on HDMI.

- [ ] Do: write the image to an SD card (`os/README.md`, "Write the image to an SD card"), connect the serial adapter and the HDMI panel, and power on. Expect: no rainbow splash; the serial console shows the whole kernel log from the start (the development command line has no `quiet`), with `Machine model: Raspberry Pi 3 Model B Plus`; the root is `/dev/mmcblk0p2` (EROFS) and init starts. Record: the serial log up to the first line of the frontend.
- [ ] Do: watch the HDMI panel from power on. Expect: no text and no logo at any time; the first picture is the NEPTRON menu through the panel path in the native mode, with no boot prompt on the first boot (a trusted flat panel, `docs/spec/display-guard.md`, "Trust"). Record: the connector and the mode in the log (`cargo xtask os logs --host <address>`), and a photo.
- [ ] Do: the first boot on a new card. Expect: `share = "partition"` in `/run/neptron/storage.toml`; the storage log says that partition 4 is made, formatted exFAT and mounted as `/dev/mmcblk0p4`; after a second boot the share is mounted and not formatted. Record: `/state/log/storage.log`, `sfdisk --dump /dev/mmcblk0`, and the time of `mkfs.exfat` on the card.
- [ ] Do: (M02) 10 cold boots with the Ethernet cable plugged in: power off by unplugging the supply, wait 10 s, power on. For at least 2 of them, power on the Pi and the router at the same time, so the lease comes late. After each boot, `cat /run/neptron/network.toml` over SSH. Expect: the file holds the address of `eth0` at each boot, also when its USB chip appears after `S40neptron-network` ran (`mdev` and `net-hotplug` start its client) and when the lease came after 60 s; `ps` shows one `udhcpc` for `eth0`, never two; on the development image the serial console shows `neptron: address eth0 A.B.C.D`. Record: for each boot, the uptime of the lease (`grep -e udhcpc -e neptron-address /var/log/messages`), the line of `S40neptron-network`, and the file.
- [ ] Do: (M02) pull the Ethernet cable of the Pi for 30 s and plug it in again; then end the lease on the router, or give the Pi a new address, and pull and plug the cable again. Read `cat /run/neptron/network.toml` over SSH after each step. Expect: the file holds the old address while the lease runs, then the new address after the new lease. Record: the file and the syslog lines of `neptron-address` and `udhcpc`.
- [ ] Do: on a cold boot of the Pi, note when `eth0` gets its address (`grep -e udhcpc -e neptron-network /var/log/messages`), then, from another computer, open `\\NEPTRON\share` and `ping neptron.local`. Expect: both answer, also when `eth0` came up after `S40neptron-network` ran: the SMB server opens a listener on a port that comes up later, and `mdnsd` follows the new address. Record: the uptime of the address, and the time until the share and the name answer.
- [ ] Do: plug a USB Ethernet adapter with a cable into the Pi, wait for its address, unplug the adapter, wait 10 s, and plug it in again. Expect: syslog shows `the DHCP client of ethN stops` at the removal and a new `DHCP on ethN in the background` at the add; `ps` shows one `udhcpc` for the port; the port gets an address. Record: the syslog lines.
- [ ] Do: from another computer, open `\\NEPTRON\share` (or `smb://neptron.local/share`) and copy an NES ROM to `roms/nes`, then rescan the library. Expect: the game shows and runs with the gamepad. Record: the copy speed and the frame time in the log.
- [ ] Do: `cargo xtask os ssh --host <address> -- uptime`, then `cargo xtask os push --arch rpi-arm64 --host <address>`. Expect: SSH with the key only; the push builds with the toolchain of the `rpi-arm64-dev` output, and the log shows the binaries of `/state/hot/bin` after the restart. Record: the time of the push.
- [ ] Do: read the log of the frontend after the first start. Expect: one card, the `vc4` driver, the connectors `HDMI-A-1` and `Composite-1`; Mesa reports the vc4 driver for GLES 2. Record: the GL renderer string in the log.
- [ ] Do: play a game on the HDMI panel and listen on the 3.5 mm jack with headphones, then on the speakers of the HDMI panel if it has them. Expect: sound on the jack (the `snd_bcm2835` card "Headphones") at the volume of the frontend; the mixer script sets it to 0 dB. Record: the card names in `/proc/asound/cards` and the output of `amixer -c 0 scontrols`.
- [ ] Do: during a game on the HDMI panel, run `grep -i cma /proc/meminfo` over SSH, then once more after 10 minutes of play and after a return to the menu. Expect: `CmaTotal` is the default CMA area of the `vc4-kms-v3d` overlay, and `CmaFree` stays well above zero and does not shrink from one reading to the next; no `cma: cma_alloc` failure in `dmesg`. Record: the three readings of `CmaTotal` and `CmaFree`, and the HDMI mode.
- [ ] Do: Settings > Machine > Shut down. Expect: the picture goes off, the share and the state partition unmount clean (no `e2fsck` repair at the next boot), and the board halts: the green ACT LED stops, the red power LED stays on, and the board still draws power. Only a power cycle (unplug and plug in) starts it again. Record: the serial log of the shutdown and the time to the halt.
- [ ] Do: Settings > Machine > Restart. Expect: the board restarts through the watchdog and boots again. Record: the serial log.
- [ ] Do: the release image (`images/rpi-arm64/neptron-rpi-arm64.img`) on the same card. Expect: no SSH (port 22 closed), no serial console (no `enable_uart`), the network share on, the menu on HDMI. Record: a port scan of the Pi.
- [ ] Do: after 30 minutes of play, run `dmesg | grep -i voltage` over SSH (the image has no `vcgencmd`). Expect: no line. Record: the power supply used.

### Display guard on HDMI (M01)

Each check is `needs-hardware`.

- [ ] Do: keep a monitor preset on an HDMI TV, then power on with the TV off. Wait until the boot falls back to composite, then reboot with the TV on. Expect: the HDMI boot starts on the kept preset with no prompt: the composite boot did not delete the HDMI record. Record: `/state/video/guard.toml` after each boot.

## 6. Raspberry Pi 3 on composite

The setup: a Pi 3 with the development image, the frontend from `cargo xtask os push --arch rpi-arm64` where a check says so, a 15 kHz TV on composite through a TRRS cable with video on the sleeve, and SSH. `docs/spec/raspberry-pi.md`, section 6, holds the full checklist of the first bench session (task P09); the checks below are the ones that tasks added. The composite output is the only interlaced output of the images (`pi_vc4_composite`, `interlace = true`).

Results recorded (a Pi 3 B on a Samsung TV, 2026-11-14):

- The first composite picture: the picture locks in NTSC 240p, the menu is sharp, and the grid of the 240p test suite fills the tube with correct geometry. The game picture reaches the edges of the visible area. The menu is 640 of 720 samples wide by design, so the tube shows a black band at each side of it (OP-097, OP-102).
- `dtparam=audio=on` after the overlay line gave no jack card; the order is fixed (commit `fd713d9`, OP-102).
- With device periods of 512 frames the analog output ran short 14 times a second (838 ALSA underruns in 60 s); with 1024 frames none in 60 s (commit `dff9f44`).
- NES, SNES and Mega Drive games hold 60.054 frames per second with no missed field, with the `performance` governor; an SNES game held it for 155 s with no audio underrun (commit `d6f51ea`, OP-103).

### TV standard on Composite-1 (P05)

Each check is `needs-hardware`. The setup: a Pi 3 B+ with the development image, a 15 kHz TV on composite through a TRRS cable with video on the sleeve, and SSH. Stop the frontend and the launcher first (`touch /run/neptron/hold && kill $(pidof neptron-launch)`). Run `kms-check` and `modetest` as root over SSH. The four table modes are 720x240p and 720x480i (525 lines) and 720x288p and 720x576i (625 lines), all at 13 500 kHz.

- [ ] Do: `modetest -M vc4 -c`. Expect: the connector `Composite-1` has the property `TV mode` with its 8 values (`NTSC`, `NTSC-443`, `NTSC-J`, `PAL`, `PAL-M`, `PAL-N`, `SECAM`, `Mono`), the legacy `mode` property, and the four margins `left margin`, `right margin`, `top margin` and `bottom margin`. Record: the property lines of `Composite-1`.
- [ ] Do: commit each table mode with each standard of its line system: 240p and 480i with `ntsc`, `ntsc_j`, `ntsc_443`, `pal_60`, `pal_m` and `mono_60`; 288p and 576i with `pal`, `pal_n`, `secam` and `mono_50`. That is 20 commits. Expect: each commit passes, the mode and the `TV mode` value read back as asked, and the TV shows a locked, stable picture (in colour where the TV decodes the standard). Record: for each commit, the read back and what the TV shows.
- [ ] Do: with 240p on `ntsc`, change only the standard to `ntsc_j`. Expect: the commit is a modeset (the picture goes off for a moment), and `TV mode` reads back `NTSC-J`. Record: the log of the commit.
- [ ] Do: after any modeset on `Composite-1`, read the four margin properties. Expect: all four read 0. Record: the values.
- [ ] Do: try to commit 288p with the value `NTSC`. Expect: the commit is refused, nothing changes on the wire, and the earlier mode and standard stay on the TV and read back unchanged. Record: the error and the read back.
- [ ] Do: with an HDMI display connected, start the frontend with `display.output = "Composite-1"`. Expect: only composite is driven: `modetest -M vc4 -c` shows `HDMI-A-1` with no CRTC, and the HDMI display gets no signal. Record: the CRTC of each connector.
- [ ] Do: start the frontend on HDMI with the margins forced to 0 by the backend. Expect: the HDMI picture is correct, not cut and not shifted, and its margins read 0. Record: the mode and a photo.

### Display guard on composite (M01)

Each check is `needs-hardware`.

- [ ] Do: first boot of a new image on the composite TV, then wait 30 s. Expect: NTSC 240p with no prompt and no "Display change undone" notice. Record: the log lines that start with `guard:`.
- [ ] Do: start a game, quit it, and do it again 3 times. Expect: no prompt and no notice at any return to the game list. Record: the `guard:` log lines.
- [ ] Do: 5 power cuts, each 10 s or more after the menu shows. Expect: no safe mode at any boot; `failed_boots = 0` and `run_open = false` in `/state/video/guard.toml`. Record: the file after the last boot.
- [ ] Do: 2 power cuts, each within 2 s of the first picture, then power on. Expect: the third boot starts in safe mode with one Warning notice; a relaunch (a game, then the list) shows the notice no more. Then Settings, Display, "Keep this picture". Expect: safe mode ends, and the next boot has none. Record: the notices and the file.
- [ ] Do: change the TV standard to PAL, press Right, then Accept at once. Expect: PAL is kept, with no "undone" notice. Record: the notices.
- [ ] Do: the blind recovery. Expect: NTSC with the tone. Record: the time to the picture.

### 60 Hz games on a PAL TV (T103)

Each check is `needs-hardware`. The setup: the Pi 3 with the development image on a PAL TV on composite, `display.tv = "pal"`, no `tv_60hz_games` in `/state/config/global.toml`, an NES or SNES game (60 Hz) and a PAL game (50 Hz).

- [ ] Do: start the 60 Hz game. Expect: the "Keep this picture?" dialog over the game in 240p; the picture is in colour, locked, with no roll and no flicker of the colour, at 60 Hz; the game fills the height. Press Keep. Expect: `tv_60hz_games = "60hz"` in the global file. Start the game again. Expect: 240p with no dialog. Record: the TV model, a photo, and whether the colour is right.
- [ ] Do: on a TV that does not take 60 Hz (or remove the line and do not answer), start the 60 Hz game and wait 20 s. Expect: the picture goes back to 288p with "This TV did not show the 60 Hz picture. Games use 50 Hz.", and `tv_60hz_games = "50hz"` in the global file. Record: what the TV showed at 60 Hz.
- [ ] Do: start the PAL game. Expect: 288p at 50 Hz, as before, with no dialog. Record: the mode line of the Display panel.
- [ ] Do: quit each game. Expect: the game list in 288p at 50 Hz. Record: the mode line.

### The renderer, the frame budget and the audio (T17, T19, C07, P11)

Each check is `needs-hardware`. The setup: the Pi 3 with the development image, the frontend from `cargo xtask os push --arch rpi-arm64`, a 15 kHz TV on composite, SSH. The frame budget comes from ftrace (`/sys/kernel/debug/tracing`): `drm_vblank_event_delivered` (the flip event), `vc4_submit_cl_ioctl` (the GPU submit) and `vc4_rcl_end_irq` (the end of the render). Disable every event after the run.

- [x] **The renderer against the reference on vc4, and its precision.** (T19, P11) 2026-11-14, Pi 3 B, VC4 V3D 2.1, Mesa 26.1.8, commit `e03f6f7`: `gles_compare` passes every scene through the framebuffer object and through the window path, except `nearest_at_the_axis_product_limit` and `sharp_bilinear_at_the_axis_product_limit` (their 4096-pixel output is above the 2048 limit of vc4); highp passes (at least 23 bits).
- [ ] `needs-hardware` **The picture on the TV.**
  - Do: the 240p test suite on the SNES (sharp bilinear, 256 to 640 columns) and Sonic on the Mega Drive (nearest), on the TV.
  - Expect: the top line of the game is at the top of the picture, not one line lower; each source column edge shows at most one blended column; the colours of the colour bars match the suite.
  - Record: a photo of the grid and of the colour bars.
- [ ] `needs-hardware` **The frame budget of each system.**
  - Do: 3 minutes of play with scrolling scenes in the SNES 240p suite and in Super Mario World, 2 minutes of NES (nova) and of Sonic, with the trace on.
  - Expect: 60.054 frames per second over each 60 s, `fields_missed` 0 in steady play, `audio_underruns` steady, no `underrun occurred` line of ALSA in the log, and at least 2 ms left in the 16.65 ms field at the worst frame.
  - Record: the frames per second, `fields_missed`, the CPU time from the flip event to the submit and the GPU time (mean and worst), and the margin at the worst frame.
  - Result in part (2026-11-14, Pi 3 B, the development build of `os push`, no LTO): NES, SNES and Mega Drive games hold 60.054 frames per second with no missed field. Super Mario World leaves 1.66 ms at its worst frame, under the 2 ms of the expectation. The release image is not measured (OP-103).
- [x] **The CPU clock in play.** 2026-11-14, Pi 3 B, commit `d6f51ea`: with `ondemand` the clock fell to 600 MHz in a light scene, and an SNES game lost 24 to 30 fields in a burst; with `performance`, the governor of the image, the same game held 60.054 frames per second for 155 s with no missed field and no audio underrun.
- [ ] `needs-hardware` **PAL.**
  - Do: set `display.tv` to `pal` through the app (`neptronctl settings set display.tv global pal`, then Keep), run the SNES 240p suite for 60 s with the trace, then set the old value back and Keep.
  - Expect: 288p at 50.08 Hz, 50.08 frames per second, no missed field in steady play, then 240p at 60.054 Hz again.
  - Record: the video state of both modes and the frame budget.
- [x] **A dialog over a running game.** (P12) 2026-11-14, Pi 3 B, the development build of `os push`: no missed field while a dialog shows, in 36 NTSC dialogs over the SNES suite and in each Sonic run. A modeset adds 1 to 2 audio underruns and at most 1 missed field (OP-103 point 2). The quick menu adds no missed field, and the game list holds 60.06 frames per second. A dialog frame: GPU submit 6.2 ms and render end 8.35 ms after the flip event, GPU time 2.2 ms. A game frame alone: 6.45 ms, 9.87 ms and 3.41 ms (OP-103 point 1).
- [ ] `needs-hardware` **The vblank count and the flip cadence of an interlaced mode.** (OP-030)
  - Do: run a game in 480i on composite with the trace of `drm_vblank_event_delivered`, and compare the `seq` of the flip events with their times. Count the flip events per second.
  - Expect: to know whether the DRM vblank sequence of vc4 counts fields or frames in 480i, and whether vc4 signals one flip per field (about 59.94 per second) or per frame (about 29.97). The session counts a missed field when two flips are more than 2 sequence numbers apart in an interlaced mode on a driver that flips once per frame (`flip_per_field` false). If vc4 counts frames, two flips one frame apart differ by 1 and a late frame by 2, so the subtraction of 2 hides each late frame.
  - Record: the sequence step and the time step of steady flips, the flips per second, and set `flip_per_field` of `pi_vc4_composite` in `data/hardware/matrix.toml` from it.
- [ ] `needs-hardware` **The field order of a 480i mode in late pacing.** The fake display cannot show a swapped field, so only this check proves the field order in late pacing.
  - Do: on the composite TV, show a 480i mode with a game that has fine horizontal lines (a test pattern or a menu with thin text). Make the core slow on purpose: limit the CPU clock with `scaling_max_freq` until `late_frames` grows in `neptronctl stats`. Watch for 60 s, then read the stats again.
  - Expect: no swapped fields: no line pairs out of order, no picture that jumps up and down by one line, no comb on thin lines that was not there at full clock. `frames_presented` falls in proportion to the overrun and not to half, and the sound plays with no crackle.
  - Record: the counters, the mode, the clock, and a close photo of the thin lines at full clock and in late pacing.
- [ ] `needs-hardware` **Listening.**
  - Do: play each game above with headphones on the analog output.
  - Expect: no crackle and no gap in steady play.
  - Record: what is heard.
- [ ] `needs-hardware` **Blank on the Pi 3.** (C07)
  - Do: the three blank checks of the KMS section (blank, set a mode after a blank, blank before the first mode) on vc4.
  - Expect: as on i915.
  - Record: the results.
- [ ] `needs-hardware` **Audio latency on the Pi 3.** (T17)
  - Do: play a click on a frame, and measure the time from the flip to the sound.
  - Expect: about 64 ms.
  - Record: the measured time.
- [ ] `needs-hardware` **Resampler cost on the Pi 3.** (T17)
  - Do: a release build, and the CPU share of `AudioPipeline::end_frame` with Sinc.
  - Expect: 3 to 4 % of one core.
  - Record: the share. Use Polynomial if it is over budget.
- [ ] `needs-hardware` **A heavy core on the Pi 3 in late pacing.**
  - Do: play a game whose core cannot keep 60 frames per second on the Pi 3 (for example a CPS2 or Neo Geo game on FinalBurn Neo) for 60 s, and read `neptronctl stats` before and after.
  - Expect: `frames_presented` per second is the field rate over the overrun, not half of it; `frames_presented` plus `fields_missed` per second is the field rate; `frames_dropped` does not change; `audio_underruns` grows by at most 1; the sound slows with the game and does not crackle. A game below half speed plays no sound. The loop uses no code for vc4.
  - Record: the counters, the game, and what the sound is like.

### `neptron.toml` on the boot partition (P07)

Each check is `needs-hardware`. The setup: a Pi 3 with the image, a 15 kHz TV on composite, a PC that reads FAT32 cards, and SSH for the log.

- [ ] Do: boot a new image once with the file unchanged. Expect: `/state/config/global.toml` gets no `[display]` value from the file; the log says `neptron.toml has changed: no setting to copy`. Record: the log line.
- [ ] Do: write the image to the SD card. On the PC, open `neptron.toml` at the root of the `NEPTRONBOOT` partition, uncomment the `tv` line and set it to `"pal"`, save, and eject the card. Boot the Pi. Expect: the first picture is PAL 288p, with no prompt and no notice; `/state/config/global.toml` holds `tv = "pal"`; `mount` shows `/dev/mmcblk0p1 on /boot type vfat (ro,...)`. Record: the log lines that start with `neptron: neptron.toml` and the `mount` line.
- [ ] Do: in Settings, Display, set the TV standard to NTSC and keep it, then reboot. Expect: NTSC stays; the log says `neptron.toml has not changed since its import`. Record: the log line.
- [ ] Do: on the PC, add `wifi = "home"` under `[display]`, uncomment the `pi_dac` line and set it to `"vga666"`, boot. Expect: two notices, one that names `display.wifi` with its line and one with "GPIO DACs are not supported by this image; the value is ignored"; no GPIO pin is driven. Record: the notices.
- [ ] Do: on the PC, remove the `]` of `[display]`, boot twice. Expect: at each boot a notice "neptron.toml does not parse (...). No setting changes.", and the settings stay as they were. Record: the notice.
- [ ] Do: with an HDMI display connected, uncomment the `output` line in the file on the PC, set it to `"Composite-1"`, and boot. Expect: the first boot after the edit already drives composite, and the HDMI display gets no signal. Record: `modetest -M vc4 -c`.
- [ ] Do: on the PC image, uncomment the `monitor` line in the file on a stick, set it to `"generic_15"`, and boot a PC with a 15 kHz CRT on VGA. Expect: the boot uses `generic_15`. With no EDID or a PC-range EDID it opens no boot prompt, because `generic_15` is then its own safe default (`docs/spec/display-guard.md`, "A named preset bounds the safe default"). Record: the `guard:` log lines.

### The Raspberry Pi leftovers (M10)

- [ ] `needs-hardware` **The kind of each sound card on the Pi 3.** A Pi 3 B with the development image, on composite, then on HDMI.
  - Do: `cat /proc/asound/cards /proc/asound/pcm`, then open Audio, then Audio output, and read the log line `audio: driver alsa; devices ...`. Do it with `dtparam=audio=on`, then again with that line removed from `config.txt` (no jack card).
  - Expect: the cards are `Headphones` (driver `bcm2835_headpho`) and `vc4hdmi` (driver `vc4-hdmi`). The list shows `Analog (bcm2835 Headphones)` and `HDMI/DP 1 (vc4-hdmi)`, and `auto` takes the jack. With no jack card, `auto` opens the ALSA default device, which is then the `vc4hdmi` card. On composite with no jack card, expect that open to fail and the output to be "no sound": this is correct, because no audio output exists. On HDMI with no jack card, expect sound from the TV through the default device (alsa-lib's `cards/vc4-hdmi.conf` makes it convert to IEC958).
  - Record: the two files, the list, the log line of each run, and whether `/usr/share/alsa/cards/vc4-hdmi.conf` is in the image (`ls /usr/share/alsa/cards`).
- [ ] `needs-hardware` **The audio cover of a TV standard change on the Pi 3.** A Pi 3 B with the development image, on composite, headphones on the jack.
  - Do: run the SNES 240p suite on NTSC with a tone or music. Read `neptronctl stats`. Change `display.tv` to `pal` with Keep, then back to `auto` with Keep, 8 times (`neptronctl settings set display.tv global pal`, then `auto`). Read the stats again. Listen at each change.
  - Expect: `audio_underruns` does not grow at a change (it grew by 1 to 2 on 2026-11-14, before the 100 ms mute cover). No click, no gap of old sound, and no echo of the sound before the change: the sound fades out, stays silent through the change, and fades in. The delay of the sound after a change is the same as before it.
  - Record: `audio_underruns` and `fields_missed` before and after, and what is heard.

### The share partition on an SD card (C18)

- [ ] Do: on a Raspberry Pi 3 with an SD card, an empty partition 4 with no marker, time the first boot that offers the format and the second boot. Expect: the second boot scans nothing (no new `neptron-storage` lines of the scan; `/state/cache/share-scan` holds the key and `result=none`). Record: the time of the storage script at each boot (the first and the last `neptron-storage` line in `/var/log/messages`).

## 7. Any machine

- [ ] `needs-hardware` **Run rate in the window.**
  - Do: run a game in the window build on a real desktop.
  - Expect: the measured run rate is near the display rate.
  - Record: the measured run rate.
- [ ] `needs-hardware` **The tone is heard.**
  - Do: `cargo xtask test -p neptron-audio --features sdl3 --run-ignored only`.
  - Expect: a clean 440 Hz tone for one second, with no clicks.
  - Record: what you hear.
- [ ] `needs-hardware` **No sound device.**
  - Do: boot a box with no sound device.
  - Expect: it boots and shows the "No sound" notice.
  - Record: the notice text.
- [ ] `needs-hardware` **The window build.**
  - Do: run the window build on macOS.
  - Expect: the UI and a game show.
  - Record: the macOS version.

## Release images (M14)

The images of a GitHub Release, not the development variant. `os/README.md`, "Check a release", reads the files with no hardware.

- [ ] `needs-hardware` **The PC release image on Intel graphics.**
  - Do: write `neptron-pc-x86_64-<version>.img.xz` of the release to a USB stick and boot the i3-6100T with a 31 kHz monitor or a flat panel.
  - Expect: the NEPTRON menu shows; `LICENCES.txt` on the boot partition names the release, the commit of the tag and `Variant: release`; no SSH port answers.
  - Record: the release, the first lines of `LICENCES.txt`, a photo of the menu.
- [ ] `needs-hardware` **The Pi release image.**
  - Do: write `neptron-rpi-arm64-<version>.img.xz` to an SD card and boot a Pi 3 on composite.
  - Expect: the menu shows on the TV; `LICENCES.txt` names the release and `Variant: release`.
  - Record: the release and a photo of the menu.
- [ ] `needs-hardware` **The time of the firmware picture on a PC.**
  - Do: with a 31 kHz monitor, time from power-on until the NEPTRON menu replaces the picture of the firmware and of GRUB, three times.
  - Expect: a time of some seconds; the README warns that a 15 kHz-only monitor gets a 31 kHz signal for that time.
  - Record: the three times, and whether fast boot of the firmware was on.
- [ ] `needs-hardware` **A PC with AMD graphics.**
  - Do: boot the PC release image on a PC with an AMD graphics card.
  - Expect: release 0.1 does not promise a picture (the image has no AMD firmware); write down what happens.
  - Record: the card, the picture or its absence, and `dmesg | grep -i amdgpu` if a console answers.

## Video policy of the arcade rule (M08b)

These checks need a CRT. The policy tests prove each mode in emulation; only a tube shows the picture. An interlaced result needs the Pi composite output: on a PC tube, record the mode that the policy gives instead.

- [ ] `needs-hardware` **A turned game keeps its shape on a CRT.** Needs the rotation of M08a.
  - Do: start a vertical game (DoDonPachi, 240x320 upright) on the 31 kHz PC CRT, and on a multi-sync tube if one is at hand.
  - Expect: the picture stands upright, 3:4, with black bars left and right (pillarboxed): about 56 % of the screen width at full height on a multi-sync tube (2x, 427x640p), and the same shape in the bordered 1:1 mode on 31 kHz. A round object of the game looks round, not wide.
  - Record: a photo, the mode in the status, and the width of the picture against the height of the screen.
- [ ] `needs-hardware` **A mode moved onto a fixed line rate.** Needs a 25 kHz monitor (`arcade_25` or a 15, 25 and 31 kHz tube with its preset) on the PC.
  - Do: start the NES (60.099 Hz) and a 480x640 source on the `arcade_25` preset.
  - Expect: the NES shows 1:1 in 384 lines at 60.000 Hz. The 480x640 source shows interlaced 1:1 in 768i at about 24.93 kHz only with a GPU that has interlace, which no PC GPU of the matrix has: record the mode it gets. The monitor locks with no roll and no bend; the picture is centred.
  - Record: the line rate and field rate in the status, and whether the tube held sync.
- [ ] `needs-hardware` **Double refresh below every range.**
  - Do: start a Mega Drive PAL game (49.701 Hz) on a PC CRT whose EDID starts at 50 Hz; then Little Robin (30 Hz) on a 15 kHz tube.
  - Expect: the Mega Drive game shows at 99.40 Hz, each frame twice, at its own speed (the music has its pitch); Little Robin shows at 60 Hz, each frame twice, with the double-refresh notice.
  - Record: the field rate in the status, the notice, and whether the motion is smooth.
- [ ] `needs-hardware` **A tall console game is fitted into 480i on a composite TV.** The Pi 3 composite output.
  - Do: on the `ntsc` TV standard, start a PAL source of 576 lines (a PAL 576i game, or a PAL Amiga or PlayStation game in interlaced mode).
  - Expect: the game shows in 720x480i at 59.940 Hz, scaled to 480 lines with sharp bilinear, at the speed of NTSC (the speed notice shows). The lines are steady, with no line pairs missing and no roll.
  - Record: the mode and the notice in the status, and a photo of a fine horizontal detail.
- [ ] `needs-hardware` **A handheld keeps its borders on 15 kHz.**
  - Do: start a Game Boy game (160x144, 59.727 Hz) on a 15 kHz tube with the `generic_15` preset.
  - Expect: the game shows 1:1 in 299x224p at 59.728 Hz, centred, with black borders on all four sides, at its own shape (10:9). The tube locks with no roll.
  - Record: the mode in the status, a photo, and the width and height of the picture.
- [ ] `needs-hardware` **Scanlines on a flat panel draw at a whole multiple.** Needs a 1080p panel.
  - Do: start a SNES game on a 1080p panel with `display.panel_scale = auto`. Turn the scanlines on (strength 50 %), then off.
  - Expect: with scanlines on, the game shows at 4x (1194x896, centred), and every dark line has the same thickness across the height. With scanlines off, the game fills the height (1440x1080).
  - Record: a close photo of the scanlines at the top, the middle and the bottom of the picture.

## The quick menu hold on an arcade stick

The hotkey tests prove the 0.5 s hold and what the game gets in emulation, with a simulated clock. Only a real stick and a real arcade game show how a player presses the coin and Start.

- [ ] `needs-hardware` **Quick coin then Start presses do not open the quick menu; a hold of both for 0.5 s opens it.** An arcade stick with Select as the coin, FinalBurn Neo.
  - Do: start an arcade game. Press the coin (Select), then Start, in a quick sequence, ten times, also with the two overlapping for a moment. Then hold both for half a second.
  - Expect: the quick sequences never open the quick menu, and each gives the game one credit and one start. The hold of both for half a second opens the quick menu, before the release. When the menu closes, the game gets no extra credit and no extra start.
  - Record: the stick, the game, the credits counted, and whether any quick sequence opened the menu.

## Arcade set check (M07c)

Run each check twice: once on the Raspberry Pi 3 (composite or HDMI) and once on the PC. Use your own sets. Copy them to the share over the network or on the stick; never into the repository. Record which message showed for each case, and tick the box only when both machines pass.

- [ ] `needs-hardware` **The heaviest scenes.** Pi 3 and PC.
  - Do: play the late stages of DoDonPachi and the boss fights of Metal Slug X, on HDMI too.
  - Expect: `fields_missed` is 0. The 480i picture of DoDonPachi is right on the TV.
  - Record: the p50, the p99 and the maximum of the CPU time of `retro_run`, against the time of one field (OP-103).
- [ ] `needs-hardware` **The real title and a missing BIOS.** Pi 3 and PC.
  - Do: put `mslugx.zip` in `roms/neogeo`, with no `neogeo.zip` anywhere on the share. Rescan, open Neo Geo, start the game.
  - Expect: the list shows the title of the index, not `mslugx`. The launch stops with "This game needs the BIOS file neogeo.zip...". The screen mode does not change.
  - Record: the title in the list and the message.
- [ ] `needs-hardware` **A complete Neo Geo set starts.** Pi 3 and PC.
  - Do: add `neogeo.zip` to `bios/` (then try `bios/fbneo/` and `roms/neogeo/`). Rescan and start the game.
  - Expect: `neogeo` is not in the list. The game starts and runs.
  - Record: each place of `neogeo.zip` that worked.
- [ ] `needs-hardware` **A vertical game starts.** Pi 3 and PC.
  - Do: put `ddonpach.zip` in `roms/arcade` and start it.
  - Expect: the list shows its title with `V`; the check passes and the game starts.
  - Record: the mark and the result.
- [ ] `needs-hardware` **Damaged and wrong sets stop with their messages.** Pi 3 and PC.
  - Do: copy a set and cut the copy to half its size; make a copy with one ROM removed from the zip; rename a set to a name that is no set; put a set for another emulator (for example a MAME set of a different version) in `roms/arcade`. Start each one.
  - Expect: the cut copy gives "The file ... cannot be read"; the copy with one ROM removed gives "1 file of this game is missing or differs: <name>..."; the wrong name gives "... is not a set name of FinalBurn Neo"; the set for another emulator gives "Most files of this game do not match..." when more than half of its files differ. Each dialog fits the screen with no cut line.
  - Record: each message, and whether the text fits on composite.
- [ ] `needs-hardware` **The alias folder and the missing index.** Pi 3 and PC.
  - Do: put a set in `roms/fbneo`. Then, on a development image only, move `/usr/share/neptron/arcade/fbneo.idx` away (the root is read-only: use the hot folder of the development variant, or a test image), restart the frontend, and start an arcade game.
  - Expect: the set in `roms/fbneo` shows under Arcade. With no index the list shows set names, and the launch asks "Cancel" or "Start"; "Start" runs the game unchecked.
  - Record: the list and the dialog.

## Rotation of a vertical game (M08a)

The renderers turn the game picture in emulation, and `gles-compare` checks the GLES renderer against the reference on softpipe. Only the real core, the real GPU and a real screen show that a vertical board stands upright, the right way up, at its speed.

- [ ] `needs-hardware` **DoDonPachi stands upright on a flat panel.** PC with a 1080p panel.
  - Do: start `ddonpach` (FinalBurn Neo asks for `R90`).
  - Expect: the picture is upright, 3:4, 720x960 in the middle of the panel; the text of the attract mode reads from left to right, not from top to bottom; nothing is stretched. The status shows `1920x1080p ... panel`.
  - Record: a photo, and the core's rotation in the log (`rotation r90` in a core trace, or the source in the switch trace).
- [ ] `needs-hardware` **A flipped vertical board and a flipped horizontal board.** PC or Pi 3, with sets that FinalBurn Neo marks `BDF_ORIENTATION_FLIPPED` (for example Gunlock, `R270`).
  - Do: start each one.
  - Expect: each picture is upright and the right way up; text reads from left to right.
  - Record: the set, the turn in the log, and a photo.
- [ ] `needs-hardware` **A vertical game on a 15 kHz CRT and on composite.** A 15 kHz tube with `generic_15` on the PC, and the Pi 3 composite output on NTSC.
  - Do: start `ddonpach` with the picture style Auto; then set Picture style to Fit in the Picture page of the quick menu.
  - Expect: on composite, Auto shows 320 lines 1:1, interlaced (480i), upright and pillarboxed, and the one-time notice of a vertical game shows on the first start only. The interlaced picture has the flicker of 480i and no line pairs out of order. On the PC tube the policy has no interlace (448i is not possible): record the mode Auto gives. Fit shows a progressive picture that fills the height, soft, and right after the change the notice says "Soft picture: Picture style is set to Fit.".
  - Record: the mode in the status, photos of both, and whether the one-time notice came back after a restart.
- [ ] `needs-hardware` **Scanlines on a turned game.** A 31 kHz or multi-sync PC CRT.
  - Do: start `ddonpach` with `display.scanlines = on` on a mode with a whole vertical multiple of 2 or more (2x 640p on a multi-sync tube).
  - Expect: the dark lines are horizontal on the screen, one in each pair of lines of the upright picture, and not vertical.
  - Record: a close photo.
- [ ] `needs-hardware` **The GPU cost of a turn on the Pi 3.** Pi 3, with the bench build of `cargo xtask os push`.
  - Do: run `gles_compare` on the Pi as the GLES section of `crates/neptron-gfx/README.md` says, then a vertical game and a horizontal game of the same size on HDMI, and read the render time of each frame from the frame statistics.
  - Expect: every turned scene of `gles_compare` passes on `vc4` (the two axis product cases above 2048 pixels excepted, as for the scenes with no turn); the render time of the turned game is the time of the horizontal one within the noise.
  - Record: the `gles_compare` summary and both render times (ADR 0015 asks for this number).
- [ ] `needs-hardware` **A game that does not start returns to the list with a notice.** The PC, FinalBurn Neo, with an image whose arcade index has the disk lines.
  - Do: put `kinst.zip` with no disk image in `roms/arcade` and start it. Then put the disk image at `roms/arcade/kinst/kinst.chd` and start it again. Then, on an image or a `cargo xtask os push` with the current frontend but an arcade index with no disk lines, remove the disk image, start it again and hold the launch button.
  - Expect: with the index with disk lines and no disk image, message 8 ("This game needs the hard disk image kinst.chd. Put it in the folder kinst, next to kinst.zip.") shows in the game list and no game run starts. With the disk image, the game starts and plays; this is the first run of a board with a disk image, and it is not a tested board family. With the old index, the core error screen shows for a moment, then the game list with the notice "kinst did not start: the core stopped it at the start. The core says: "HDD: kinst.chd not found". Check that the game has all its files.", and the log has that line and the error lines of the core. Wait more than 10 s on the error screen before a press: the notice is then "kinst stopped: the core ended the game. The core says: ..." with the last message of the core. No case returns to the list with no notice. In both cases the frontend never stops and the list mode is the mode before the launch.
  - Record: photos of both notices, whether the game runs with the disk image, and the log lines.

## Picture style (M08e)

The policy tests, the goldens of `crates/neptron-modeline/tests/golden/policy_modes.toml` and the exhaustive run of `offer` prove the decision of each picture style and refresh choice in emulation, and tier 2 tests change them in a running game. Only a real screen shows the picture, the sync and the speed. Change the options in the Picture page of the quick menu while the game runs, and read the mode in the status of the Picture page after each change. A greyed option cannot be chosen: check that its help line gives the reason.

A 15 kHz tube with `generic_15` is on the PC in these images, and the PC has no interlace. Where an expectation below names an interlaced mode on such a tube, record the mode the policy gives instead.

- [ ] `needs-hardware` **Each picture style on a 15 kHz CRT.** A 15 kHz tube with `generic_15`.
  - Do: start a SNES game, DoDonPachi (`ddonpach`, vertical) and a DOS game in 640x400 at 70 Hz. For each, choose every option of Picture style that is not greyed.
  - Expect: 2x, 3x and 4x are greyed for all three ("Not possible with this screen and video output"); Native is greyed for DoDonPachi and the DOS game; Game speed is greyed for the DOS game ("This screen cannot hold the game's speed"). The SNES game shows 1:1 in 224 lines at 60.10 Hz in Auto, Sharp lines, Game speed, Fit and Native. DoDonPachi shows interlaced 1:1 (448i) in Auto, Sharp lines and Game speed, and a progressive soft picture of 252 lines in Fit, with the notice "Soft picture: Picture style is set to Fit.". The DOS game shows interlaced 1:1 at 64.29 Hz in Auto and Sharp lines, and a progressive soft picture of 221 lines at 65 Hz in Fit. The tube holds sync at each change, with no roll and no bend, and no confirm dialog opens. In Settings > Display, 2x, 3x, 4x and Double rate are greyed for every game, and every other option is plain.
  - Record: the mode in the status after each change, a photo of each different picture, and whether the tube lost sync at any change.
- [ ] `needs-hardware` **Each picture style on a 31 kHz CRT, with scanlines.** A 31 kHz tube with `arcade_31`.
  - Do: start a SNES game and a Game Boy game with Scanlines on Auto. For each, choose every option of Picture style that is not greyed. Then set Scanlines to On and choose Native.
  - Expect: the SNES game shows 2x (448 lines) at 60.10 Hz with scanlines in Auto, Sharp lines, Game speed and Fit, and 1:1 in a bordered mode of about 478 lines with no scanlines in Native; 3x and 4x are greyed. The Game Boy game shows 3x (432 lines) in Auto, Sharp lines, Game speed and Fit, 2x in 2x, and 1:1 with borders in Native. Every picture is sharp, with no flicker. With Scanlines On, Native shows the notice "No scanlines: they need each game line on two or more screen lines.".
  - Record: the mode in the status after each change, and a close photo of the 2x picture with its scanlines.
- [ ] `needs-hardware` **The refresh rate on a CRT that takes 50 Hz and 120 Hz.** A PC CRT with `pc_31_120`.
  - Do: start a SNES game. Choose each option of Refresh rate that is not greyed: Auto, Double rate, 50 Hz, 60 Hz.
  - Expect: Auto shows 2x at 60.10 Hz; Double rate shows the game's own 224 lines at 120.19 Hz, each frame twice, at the game's speed; 50 Hz runs the game slower, with the speed notice; 60 Hz runs it at 60 Hz. An option the monitor does not take is greyed with "This monitor does not take N Hz" (in the row "Not available" when the reason is long, and the full reason in the help line). In Settings > Display, Double rate is selectable with the tag "Not all games", and the notice after its pick says "Some games need 99.840 Hz, which this monitor does not take.".
  - Record: the mode and the result in the status after each change.
- [ ] `needs-hardware` **Each picture style on a flat panel.** A 1080p panel that lists a 50 Hz mode.
  - Do: start a SNES game, a Mega Drive PAL game and DoDonPachi. For each, choose every option of Picture style that is not greyed. Then set Scanlines to On with the SNES game in Auto.
  - Expect: the SNES game fills the height (1440x1080) in Auto, Game speed and Fit, shows 4x (1194x896) in 4x and Sharp lines, 3x (896x672) in 3x, 2x (597x448) in 2x and 1:1 (299x224) in Native, centred, with no stretch. The Mega Drive PAL game runs at 50 Hz in every mode, at its own speed. DoDonPachi shows 3x (720x960) in Auto, 3x and Sharp lines, the fill (810x1080) with the notice "Soft picture: Picture style is set to Fit." in Fit, 2x (480x640) in 2x and 1:1 (240x320) in Native; 4x is greyed ("Too large for this screen"). In Settings > Display, Game speed, 3x and 4x show the tag "Not all games", and the notice after a pick says why. Refresh rate is disabled ("Not used on a flat panel"). With Scanlines On, the SNES game shows 4x (1194x896) with scanlines and the notice "Whole steps, with borders: scanlines are on, and they need whole steps on a flat panel.".
  - Record: the mode and the size in the status after each change, and a close photo of the Sharp lines and the Fit pictures.
- [ ] `needs-hardware` **A picture style that also sets the refresh rate.** A 15 kHz tube with `generic_15`.
  - Do: start a SNES game, set Refresh rate to 50 Hz in the Picture page of the quick menu, then open Picture style.
  - Expect: Game speed is selectable with the tag "Rate to Auto too" in its row, and its help line keeps its own text. A pick shows the game at 60.10 Hz at its own speed, the notice "Refresh rate is set to Auto too." shows, and the Refresh rate row reads Auto. Then Resume and keep the change for the System: the keep moves the pair (Game speed, Auto) to the system with no notice, the system file holds both keys and the game file neither, and another game of the system starts in Game speed at its own rate. The tube holds sync.
  - Record: the mode in the status before and after the pick, and the mode of the second game.
- [ ] `needs-hardware` **The notice after a slow mode change.** A 15 kHz tube with `generic_15`, a game whose Fit picture needs a modeset (DoDonPachi).
  - Do: set Picture style to Fit in the quick menu and watch the screen until the new picture shows.
  - Expect: the notice "Soft picture: Picture style is set to Fit." shows once the new picture is on screen, also when the tube takes long to lock: the app waits for the picture, not for a count of frames.
  - Record: the time from the pick to the picture, and when the notice shows.
- [ ] `needs-hardware` **Settings > Display while its answers are made.** A Raspberry Pi 3 on DPI to a 15 kHz tube.
  - Do: open Settings > Display, then Picture style, at once and again after a scanline change.
  - Expect: the options show "..." for a moment, then their tags and reasons; the menu and the sound never stutter while they are made.
  - Record: how long the "..." shows.
- [ ] `needs-hardware` **The cost of the picture answers on a Pi.** A Raspberry Pi 3 with `pc_31_120` on DPI, and with `generic_15`.
  - Do: run `policy_cost` of `neptron-modeline` on the Pi (release build of the image), and open Settings > Display and the keep prompt of the quick menu while a game runs.
  - Expect: two decisions of the common case take less than 8 ms; the frame of the menus and the sound never stutter. The worst case (a stored mode and Auto with no picture, the Fit fallback) can pass 8 ms: record it.
  - Record: the numbers of `policy_cost`, and the time until the buttons of the keep prompt take a choice.
- [ ] `needs-hardware` **The speed alert.** A 15 kHz tube with `generic_15`, and a TV.
  - Do: start a NES game (60.099 Hz) on `ntsc`-rate modes (a TV, or the `ntsc` preset) and a WonderSwan game (75.47 Hz) on the 15 kHz tube.
  - Expect: the NES game at 59.94 Hz (0.26 % off) shows no `[!]` and no speed sentence in the notice; on a CRT the status still shows `speed (60.099 to 59.940 Hz)`. The WonderSwan game at 65 Hz (-13.9 %) shows `[!] speed (75.472 to 65.000 Hz)` and the speed sentence.
  - Record: the status line of each, and whether the sound of the NES game is right.
- [ ] `needs-hardware` **Picture style, refresh rate and scanlines on the Pi 3 with a flat panel.** Pi 3 B or B+ on HDMI to a 1080p panel.
  - Do: start a SNES game and DoDonPachi. Choose every option of Picture style that is not greyed; set Scanlines to On, then Off.
  - Expect: the same pictures as on the PC with a panel (the check above). Refresh rate is disabled ("Not used on a flat panel"). No option that is not greyed leaves the screen black; each change shows the picture at once.
  - Record: the mode and the size in the status after each change, and the render time of the frame statistics for the Fit picture.
- [ ] `needs-hardware` **Picture style, refresh rate and scanlines on the Pi 3 with a TV.** Pi 3 composite output on NTSC, then on PAL.
  - Do: open the options of Picture style in Settings > Display. Start a SNES game and DoDonPachi, and choose every option of Picture style that is not greyed. Set Scanlines to On.
  - Expect: Game speed, 2x, 3x and 4x are greyed; the help line of Game speed says "Not available. A TV has one rate.". Refresh rate is disabled ("Not used on a TV"). DoDonPachi shows interlaced 1:1 in Auto and Sharp lines, and a progressive soft picture in 240p (288p on PAL) in Fit, with no flicker. With Scanlines On, the notice says why no scanline shows. The SNES game on NTSC (60.054 Hz, 0.07 % off) shows no `[!]`.
  - Record: a photo of the options and of each picture, and the status lines.

## Screensaver (M15)

- [ ] `needs-hardware` **No missed field while the screensaver runs on the Pi 3.** Raspberry Pi 3 on composite (NTSC). The second setup of this check, DPI to a 15 kHz tube, is not possible in this image (no DPI overlay).
  - Do: set Screensaver time to 1 minute in Settings > Display. Leave the game list for 2 minutes, then pause a game with the quick menu and leave it for 2 minutes. Read the frame statistics of the control protocol before and after.
  - Expect: the screensaver starts after 1 minute in both places. The count of missed flips does not grow while it runs. The word moves smoothly, one pixel at a time, with no stutter.
  - Record: the missed flips before and after each wait, and the render time of the frame statistics.
- [ ] `needs-hardware` **The screensaver on a CRT.** A 15 kHz tube with `generic_15`, and the SyncMaster 750s with `pc_31_120`.
  - Do: let the screensaver start in the game list. Watch it for 1 minute, then press a button.
  - Expect: a black screen with the word NEPTRON, sharp, that bounces at each edge of the screen and takes a new colour at each wall. No colour looks white or bright. No part of the word leaves the visible area. The mode does not change (no resync). The button brings back the menu as it was, and does not open the focused row.
  - Record: a photo of the screensaver, and whether the word reaches the edges inside the visible area.
- [ ] `needs-hardware` **Even movement on a flat HD panel.** A 1080p panel at 60 Hz, and the same panel with Refresh rate at Double rate (a 120 Hz menu mode) when it offers one.
  - Do: let the screensaver start in the game list and watch it for 1 minute.
  - Expect: the word moves on a straight 45 degree line, one canvas pixel on each axis in each frame, with no wobble or staircase. At 120 Hz it moves at the same speed as at 60 Hz.
  - Record: the mode, and whether the movement is even.
- [ ] `needs-hardware` **Picture style Fit on a TV and a CRT.** A TV on composite (NTSC and PAL) with R-Type, the SNES and DoDonPachi, and the SyncMaster 750s with `pc_31_120` and DoDonPachi.
  - Do: set Picture style to Fit in the quick menu of each game.
  - Expect: the whole picture shows, no line cut, as large as the screen allows, with round circles (the shape kept). The lines are even and soft, with no line that looks thicker or missing. DoDonPachi fills the height of each screen. R-Type on NTSC shows the lines that Auto cuts at the top and the bottom.
  - Record: a photo of each picture, and any line that looks uneven.

## TATE: a screen turned on its side (N01)

The checks of `docs/spec/tate.md`, section 11.5. Each one needs a monitor that a person turns on its side. Set "Orientation" in Settings > Display (or `orientation` in `neptron.toml` on the boot partition) to the side the monitor is turned to.

- [ ] `needs-hardware` **The portrait menu and the games on a turned 15 kHz CRT.** A 15 kHz tube with `generic_15`, turned 90 degrees, with Orientation at Tate left (90) or Tate right (270).
  - Do: read the game list and Settings > Display. Start DoDonPachi, open the quick menu, then close it. Start a horizontal game (a Neo Geo or a CPS-2 game).
  - Expect: the menu is upright for the player, at 240p, with no flicker, and each line of up to 34 characters can be read. DoDonPachi fills the screen at 240p at its own rate (57.55 Hz), every pixel exact. The quick menu over DoDonPachi is 1:1 at 240p, with no mode change when it opens. The horizontal game is upright across the screen, small; the quick menu shows "This game is horizontal. It shows small on a turned screen."
  - Record: a photo of the menu and of each game, the status line of each game, and any line that cannot be read.
- [ ] `needs-hardware` **The portrait menu and a vertical game on a turned 31 kHz CRT.** The SyncMaster 750s with `pc_31_120`, or a 31 kHz arcade monitor with `arcade_31`, turned 90 degrees.
  - Do: read the game list. Start DoDonPachi with Scanlines at Auto.
  - Expect: the menu is upright at 2x, sharp. DoDonPachi shows at 2x with scanlines, upright.
  - Record: a photo of the menu and of the game, and the status line.
- [ ] `needs-hardware` **A flat panel turned on a pivot.** A 1080p panel on a pivot stand, at 90 and at 270.
  - Do: at each orientation, read the game list and start DoDonPachi.
  - Expect: the menu is upright at 4x, nearest, sharp. DoDonPachi fills the width of the turned panel, upright.
  - Record: a photo of the menu and of the game at each orientation.
- [ ] `needs-hardware` **A composite TV turned on its side.** Pi 3 composite output on NTSC, if the TV can be turned safely.
  - Do: read the game list and Settings > Display.
  - Expect: the menu is upright at 240p, with no flicker.
  - Record: a photo of the menu. If the TV cannot be turned, write that here.
- [ ] `needs-hardware` **The render time of a turned canvas on the Raspberry Pi 3.** Pi 3 B or B+ on HDMI, the existing bench build.
  - Do: set Orientation to Tate left (90). Read the frame statistics of the control protocol in the game list and in the quick menu over a game, then the same at Yoko (0).
  - Expect: the render time with the turned canvas stays inside the frame budget, near the time at 0.
  - Record: p50, p99 and the maximum of the render time at 90 and at 0, in the game list and in the quick menu.

## A core that draws with GL (S02)

The checks of `docs/spec/hw-render.md`, sections 7.3 and 8, that only hardware can prove. `gles-compare` and `kms-check` prove the path on softpipe and `vkms` in QEMU; the fake display proves the session. The GL test core of `neptron-testcore` (script version 5, `hw_render`) is the core of the first checks; the real cores come with S10 (PlayStation) and S11 (Dreamcast and Naomi). Each check names its machine.

### What the drivers give (W1)

- [ ] `needs-hardware` **The context types of `iris` on the PC.** PC i3-6100T, any monitor, the PC image.
  - Do: run `gles_compare` on the target. Read the line `core offer:` and the checks `core gles2`, `core gles3`, `core glcore`, `core gl`.
  - Expect: the offer holds OpenGL ES 3.2, the core profile 4.6 and the compatibility profile 4.6 (`docs/spec/hw-render.md`, section 1.1). Every core check passes: the picture, both origins, the crop, `hw_dirty`, `hw_fbo0`, the resize, the read back, the release after `core_end` for each type, and the refusals inside a core frame.
  - Record: the offer line, the `gles_compare` summary, and the EGL and GL strings. Write here whether the image has a desktop GL library with EGL and no GLX (section 11).
- [ ] `needs-hardware` **The context types of `vc4` on the Pi 3.** Pi 3 B or B+, HDMI, the Pi image.
  - Do: run `gles_compare` on the target and read the `core offer:` line and the core checks.
  - Expect: the offer holds OpenGL ES 2.0 only, and no desktop GL. The `gles2` checks pass. If the offer is empty, the log names the missing extension (`EGL_KHR_surfaceless_context`, `EGL_KHR_image_base`, `EGL_KHR_gl_texture_2D_image` or `GL_OES_EGL_image`).
  - Record: the offer line, the summary, and each missing extension.
- [ ] `needs-hardware` **The context types of `v3d` on the Pi 4 and the Pi 5, through `kmsro`.** Pi 4 and Pi 5, HDMI, the new Pi 4 and 5 images (not in S02).
  - Do: run `gles_compare` on each board.
  - Expect: the offer holds OpenGL ES 3.1; the EGL display on the card of `vc4` renders with `v3d`, and no check falls back to software.
  - Record: the offer line, the GL renderer string and the summary of each board.

### The picture of a GL core

- [ ] `needs-hardware` **The GL test core on a 15 kHz CRT at 1x.** PC or Pi 3 with a 15 kHz display (section 4 or section 6), `generic_15`.
  - Do: put a script `neptron-testcore 5`, `hw_render gles2 2 0`, `geometry 320 240 0` in a system folder of the test core and start it.
  - Expect: 320x240p at the rate of the core (the status line), every pixel exact: a white border, a blue top-left corner, a green staircase to the bottom-right corner, a yellow arrow that points up. No tear, no black frame.
  - Record: a photo and the status line.
- [ ] `needs-hardware` **The GL test core on a 1080p panel at 4x.** PC i3-6100T on a flat panel (section 2), the script above.
  - Do: start the game, then turn Scanlines On in the quick menu, and start the game again.
  - Expect: with scanlines Off the card fills the height, upright and sharp; the session draws it at 4x (1280x960), which the tier 2 test `a_pc_panel_takes_the_largest_whole_internal_resolution` proves on the fake display. With scanlines On the card shows at 4x of its 240 lines with a scanline on each line.
  - Record: a photo of each.

### Cost and real cores (W6)

Measure each with the bench build (`cargo xtask os push`) and the frame statistics of the control protocol.

- [ ] `needs-hardware` **The two context switches per frame.** PC i3-6100T and Pi 4.
  - Do: run the GL test core 60 s, then a software core of the same size 60 s, and read the frame time.
  - Expect: the GL core costs less than 0.5 ms more per frame.
  - Record: p50 and p99 of the frame time of each.
- [ ] `needs-hardware` **The fence wait against `glFinish`.** PC i3-6100T and Pi 4.
  - Do: read the log line that says whether EGL has `EGL_KHR_fence_sync` and `EGL_KHR_wait_sync`, and the GPU time per frame of the GL test core.
  - Expect: both extensions on `iris` and `v3d`; the GPU time of the composition of a GPU picture is the time of an uploaded frame of the same size, within the noise.
  - Record: the extensions and both GPU times.
- [ ] `needs-hardware` **Beetle PSX HW on the PC at 1x and 4x.** PC i3-6100T, a 15 kHz CRT and a 1080p panel (S10 packages the core).
  - Do: play a 3D game for 5 minutes on each display.
  - Expect: full speed (no slow-speed notice) at 1x on the CRT and at 4x on the panel; the picture is upright, the right way up, with no black border from the origin.
  - Record: the slow-speed counter, a photo of each, and the time to the first picture.
- [ ] `needs-hardware` **Flycast on the Pi 4 and the PC at 1x.** Pi 4 on HDMI and PC i3-6100T (S11 packages the core).
  - Do: play a Dreamcast game and a Naomi game for 5 minutes each.
  - Expect: full speed on the PC; the speed on the Pi 4 is a number for the owner. The first picture comes in less than 10 s, so no notice H3.
  - Record: the slow-speed counter and the time to the first picture of each.
- [ ] `needs-hardware` **A lost context on Intel.** PC i3-6100T, the GL test core.
  - Do: during the game, cause a GPU reset (`echo 1 > /sys/kernel/debug/dri/0/i915_wedged` as root, then wait for the recovery), once, then a second time.
  - Expect: after the first reset the game goes on with a new context; after the second the game ends with the notice "The game stopped: the graphics driver lost the picture of the game two times." The machine never freezes.
  - Record: the log lines of each reset and a photo of the notice.

### The watchdog of a hung game

- [ ] `needs-hardware` **A hung core ends after 15 s.** Any machine with the launcher, the development variant.
  - Do: start a game, then stop the frontend in the middle of a frame (`kill -STOP` of the frontend process from SSH).
  - Expect: after 15 s the launcher logs `the game sent no heartbeat for 15000 ms; SIGKILL`, the game list comes back with the notice "The game stopped: it did not answer for 15 seconds.", and the save file of the game is the last one written before the stop.
  - Record: the log lines, a photo of the notice, and the size and time of the save file before and after.
- [ ] `needs-hardware` **A slow first frame is not killed.** Pi 4, Flycast (S11).
  - Do: start a Dreamcast game with an empty shader cache.
  - Expect: the game starts; no kill and no notice.
  - Record: the time to the first picture.

## Picture position and width (S08)

The checks of `docs/spec/picture-position.md` that only a real screen can prove. The policy, the validator and the screen simulator prove the timing; a tube shows where the picture lands. Each check names its machine.

- [ ] `needs-hardware` **Position and width on a 15 kHz CRT.** PC with a 15 kHz display (section 4) or a Pi 3 on DPI where the image has it, `generic_15`, a SNES or Mega Drive game.
  - Do: open the quick menu, Picture position, This game. Press Left 3 times, Up 2 times, then R 5 times. Then press Right until the screen shows "Limit of this monitor". Press B.
  - Expect: each press moves the picture at once, with no keep prompt. Left moves it by about 0.5 % of the width a press, Up by one line, R makes it about 0.5 % wider a press. The columns of the game stay even at every width (no thin or thick columns on a checkerboard or a text). The monitor keeps its sync at the limit. B puts the picture back.
  - Record: a photo at 0, at Left 3, at R 5 and at the limit, and the number of Right presses to the limit.
- [ ] `needs-hardware` **Position and width on a 31 kHz CRT.** PC i3-6100T with the VGA CRT (section 1), `pc_31_120`.
  - Do: Settings, Display, Picture position. Press Left, Right, Up, Down, L and R, then A. Restart the frontend.
  - Expect: the menu picture moves and changes width at once; the tube keeps its sync at each limit. After the restart the menu keeps the stored position (the file `config/monitors/pc_31_120.toml`).
  - Record: a photo before and after, and the file.
- [ ] `needs-hardware` **Position on a composite TV.** Pi 3 on composite (section 6), NTSC and PAL.
  - Do: Settings, Display, Picture position. Press Right 3 times and Down 2 times, then L and R. Press A, then start a game.
  - Expect: the menu and the game move 4 samples a press across and one line a press down. L and R change nothing, and the screen shows no width. The TV keeps its picture.
  - Record: a photo of the menu and the game at 0 and after the presses.
- [ ] `needs-hardware` Picture position (OP-124): on each bench monitor, the room that NEPTRON gives in each direction against what the picture needs; on a Pi with ReplayOS, the range of its picture size and shift settings and whether it warns.

## Core options (S05)

- [ ] `needs-hardware` **The machine class of each board.** A Pi 3 B+, a Pi 4 B and a Pi 5, each with the image of `docs/spec/raspberry-pi.md`.
  - Do: start a game. Read the `OF_COMPATIBLE_*` lines of `/sys/class/drm/card*/device/uevent`, and the log line of the launch.
  - Expect: the Pi 3 GPU names `brcm,bcm2835-vc4`, the Pi 4 GPU `brcm,bcm2711-vc5`, the Pi 5 GPU `brcm,bcm2712-vc6` or an RP1 output with the driver `drm-rp1-dpi` or `drm-rp1-vec` (`apps/neptron/src/machine.rs`). The defaults of `[machine.pi3]`, `[machine.pi4]` and `[machine.pi5]` apply on each.
  - Record: the uevent lines of each board. A string that differs is an error in `machine.rs`.
- [ ] `needs-hardware` **A restart from the Game options page.** Any machine, a game whose core has an option with `apply = "restart"` (S10, S11).
  - Do: open the quick menu, Game options, change that option, choose Restart.
  - Expect: the game starts again within a few seconds, with the new value, and its save RAM of before the restart is in the save folder.
  - Record: the time from Restart to the first picture, and the save file time.

## PlayStation (S10)

The checks of `docs/spec/playstation.md` that only a real machine, a BIOS file and a real disc can prove. The trace of `cargo xtask core-trace` runs each core with a test program and no BIOS; it proves no game, no disc and no GL picture. Use the owner's own discs and BIOS files, outside the repository. Each check names its machine.

- [ ] `needs-hardware` **Speed on the Pi 3.** Pi 3 B+ on composite and on DPI, PCSX ReARMed at 1x, no frame skip (OP-127 point 8).
  - Do: play a 2D game and a 3D game for 5 minutes each, with "Dithering" On and Off.
  - Expect: a number for the owner, who decides whether PlayStation stays on the Pi 3. Full speed is not expected for every 3D game.
  - Record: the slow-speed counter of each, the CPU temperature, and the frame time p50 and p99 from the frame statistics.
- [ ] `needs-hardware` **The GLES 3 renderer of Beetle PSX HW on Intel.** PC i3-6100T (HD 530, `iris`), a 15 kHz CRT and a 1080p panel.
  - Do: start a 3D game. Read the log line `[rhi_gl_open] requesting hardware render context` and the log of the host.
  - Expect: the core gets an `OPENGLES3` context, not its software renderer; 1x on the CRT and 4x on the panel; the picture is upright with no black border.
  - Record: the log lines, a photo of each display, and the time to the first picture.
- [ ] `needs-hardware` **A 480i game.** PC i3-6100T and Pi 3, a 15 kHz CRT, a TV and a panel. A game that changes between 240p and 480i (a menu in 480i, play in 240p).
  - Do: play through the change of mode three times.
  - Expect: the rules of `docs/spec/interlaced-systems.md`: a mode change at each change on a 15 kHz CRT and a TV, the notice of decision 5 on Intel at 15 kHz, full frames with no comb on the panel (`docs/spec/playstation.md`, open point C).
  - Record: a photo of each mode and the log lines of each mode change.
- [ ] `needs-hardware` **A multi-disc game.** Any machine. A game of two discs as a group of files with "(Disc 1)" and "(Disc 2)" and no m3u file, and the same game with an m3u file.
  - Do: play to the change of disc, open the quick menu, Disc, pick Disc 2, resume.
  - Expect: the game sees the lid open and then the new disc, and goes on (`DISC_TRAY_OPEN_FRAMES` = 60, `docs/spec/disc-games.md`, section 9). The core takes the second disc with no m3u file (both cores give `replace_image_index`).
  - Record: whether the game asked to change the disc, and the frame count that worked.
- [ ] `needs-hardware` **The memory card.** Any machine.
  - Do: save in a game, quit, start the game again, load. Then copy a standard memory card file (`.mcd` or `.mcr`, 131072 bytes) of the same game into the saves folder with the name of the game and `.srm`, and start it.
  - Expect: the save loads both times; the save file is `<game>.srm` in the save folder of the game, with a `.bak` after a second session; no file is written in `bios` or in the system folder of the core.
  - Record: the file names and sizes in the save folder.
- [ ] `needs-hardware` **A PAL game.** PC with a 15 kHz CRT on `generic_15` and a Pi 3 on a PAL TV.
  - Do: start a PAL game.
  - Expect: its own 50 Hz mode, with every line of the frame; no 60 Hz prompt on the PAL TV.
  - Record: the mode of `neptronctl video state` and a photo.
- [ ] `needs-hardware` **A PAL game on a PAL TV, both cores (OP-128).** PC on a PAL TV (Beetle PSX HW, 320x288) and Pi 3 on a PAL TV on composite (PCSX ReARMed, 320x256). A PAL game with a picture to the bottom edge of the PAL frame (a status bar or a menu in the last lines).
  - Do: start the game on each machine, and look at the bottom of the picture and the status of the Picture page.
  - Expect: on the PC every line to line 288, as wide as the 240 lines of an NTSC game (about 640 of the 720 samples); on the Pi the 256 lines centred, with the lines 257 to 288 of the game not shown (the known limit of `docs/spec/playstation.md`, section 10). No speed alert and no speed notice on either (0.64 % fast, below 1 %); the sound has no crackle.
  - Record: a photo of each, what the Pi leaves out at the bottom, and the result line of the Picture page.
- [ ] `needs-hardware` **The BIOS of another region.** PC and Pi, only `scph1001.bin` in the `bios` folder, a PAL game.
  - Do: start the game.
  - Expect: the game starts with that USA BIOS (OP-119 point 11). On the PC the log of the core says "Firmware found but has invalid SHA1" for `scph5502.bin`, the copy that NEPTRON made, and no OpenBIOS runs.
  - Record: the log lines of the BIOS of the core, and whether the game runs.
- [ ] `needs-hardware` **A 50 Hz picture on a 15 kHz monitor.** PC with a 15 kHz display on `generic_15`, a PAL game of 288 lines (Beetle PSX HW).
  - Do: start the game on a monitor that switches its vertical size between 50 and 60 Hz, then on one with one fixed height set up for 60 Hz games.
  - Expect: the first shows the 288 lines at the height of a 60 Hz picture, as the screen simulator models it; the second shows the picture taller, with lines below the bottom edge (`docs/spec/screen-simulator.md`, the vertical size by line system).
  - Record: a photo of each, and the lines that the second hides.
- [ ] `needs-hardware` **The DualShock.** PC and Pi, a pad with two sticks.
  - Do: start a game that needs the analog mode and a game that is digital only, with the Controller row on "DualShock" and on "Digital pad".
  - Expect: the DualShock starts in digital mode, as the real pad; the analog game turns it to analog itself or with the button combination of the core; the digital pad has no sticks.
  - Record: which games worked in each mode.

## Save states (S06)

`docs/spec/save-states.md`, OP-131. The test core and `cargo xtask core-trace` check the round trip; these checks need the machines.

Results recorded: none.

- [ ] `needs-hardware` **The time to save and to load, each system.** Raspberry Pi 3 and the PC i3-6100T. A game of each system: NES (FCEUmm), SNES (Snes9x), Mega Drive (Genesis Plus GX), arcade (FinalBurn Neo), PlayStation (PCSX ReARMed on the Pi, Beetle PSX HW on the PC).
  - Do: in the quick menu, Save state, an empty slot; then Load state, that slot. Read the log lines `save state:` and their times, and time the save from the press to the date in the row.
  - Expect: the menu stays smooth while the slot shows "Saving..."; the date shows in less than 1 s for the 8-bit and 16-bit systems and in less than 3 s for PlayStation on the Pi 3; a load closes the menu in less than 1 s.
  - Record: the two times for each system and machine, and the size of each `.state` file.
- [ ] `needs-hardware` **No click in the sound at a load.** Pi 3 on composite and the PC on a CRT, a game with music.
  - Do: save a state, play on, load the state from the quick menu, and listen when the menu closes; then "Undo load".
  - Expect: the sound starts again with no click or pop, as after a plain resume (the mute of the quick menu and the prime of the pipeline, OP-042).
  - Record: what you hear, for each machine.
- [ ] `needs-hardware` **A state across a power cut on real storage.** Pi 3 with its SD card, and the PC with its SSD.
  - Do: save a state into a used slot, and cut the power about 1 s after the press of "Slot N"; start again and open Load state. Do it five times.
  - Expect: each time the slot holds the old state or the new state and loads; never a damaged slot. A `.tmp` file can stay in the folder; the next save of that slot removes it.
  - Record: for each cut, which state loaded.
- [ ] `needs-hardware` **The owner's own games.** Any machine, the owner's games of each system.
  - Do: save, load, undo, replace, and "Continue next time" across a quit, in each game.
  - Expect: the game goes on from the moment of each state; in-game saves come back from the `.bak` after a load, as the notice says.
  - Record: each game and core where a state did not load or the game went wrong after a load.
- [ ] `needs-hardware` **Beetle PSX HW with its GL renderer.** PC on a flat panel and on a CRT. `core-trace` runs this core with no GL context, so its software renderer.
  - Do: save a state in a 3D scene, play on, load it; quit with "Continue next time" on and start again.
  - Expect: the picture after the load is the picture of the state (the core uploads its VRAM in the context, `mednafen/psx/gpu.c`); the slot picture is the game picture.
  - Record: a photo before the save and after the load.
- [ ] `needs-hardware` **The click of a Mega Drive game after a load.** PC on a CRT and Pi 3 on composite, a Mega Drive game with music (Genesis Plus GX).
  - Do: save a state during the music, play on, load it, and listen as the menu closes; then the same in a silent scene.
  - Expect: no click: the core resets its sound chips at a load (a decaying step of 2.35 % of full scale, `docs/spec/save-states.md`, section 11.1), and the start rule keeps 6 frames silent and ramps up over 20 ms.
  - Record: what you hear on each machine.
- [ ] `needs-hardware` **The first frame after a load on the PC PlayStation core.** PC on a flat panel and on a CRT, Beetle PSX HW with its GL renderer, a game with an interlaced 480i screen and a game at 240 lines.
  - Do: save a state, play on, load it, and look at the first frame as the menu closes (a phone video at 240 frames per second helps).
  - Expect: no frame of two mixed fields and no black lines. The start rule hides the first frame for a core that draws in memory; for the GL renderer it is not built yet (section 6.7), so record what shows.
  - Record: what the first frame shows on each display.
- [ ] `needs-hardware` **The output screenshot on the Intel driver.** PC (i3-6100T, `i915`) with a development build (`os push`), on a CRT in a super-resolution mode and on a flat panel, in the menu, in a game of a software core and in a game of a GL core.
  - Do: `cargo xtask os shot --host A.B.C.D --out shot.png` in each case, with a photo of the screen at the same moment; watch `neptronctl stats` before and after a series of 10 shots.
  - Expect: the picture equals what the screen shows: the size of the mode on the wire, the game with its filter and scanlines, the UI over it, upright. `late_frames` goes up by at most 1 for each shot, and the game shows no other stall.
  - Record: each picture with its photo, and the `late_frames` count before and after.
- [ ] `needs-hardware` **The output screenshot on the Pi.** Pi 3 (`vc4`) with a development build, on composite and on the DPI DAC, in the menu, in a game of a software core and in a game of a GL core.
  - Do: as on the PC, with `--arch rpi-arm64` for the push.
  - Expect: as on the PC. The read of `glReadPixels` on `vc4` can be slower than on the PC, but one shot makes one frame late at most.
  - Record: each picture with its photo, the `late_frames` count before and after, and the time of one shot.

## Saves on the share (C19)

`docs/spec/saves-on-share.md`, OP-132. The tests stop the move and the write at every step on a disk in memory, and `cargo xtask os share-check --case saves` moves saves and writes a game save in QEMU. A real stick, a real power cut and a computer that changes a file need the machines.

Results recorded: none.

- [ ] `needs-hardware` **The first start with the new version moves the saves.** PC i3-6100T and Raspberry Pi 3, each with saves and states of an older version on the state partition.
  - Do: write the new image over the old one with the share kept (or update in place), start, and read the notice; open the share from a computer.
  - Expect: "Saves moved to the share." once; `saves/<system>` on the share holds every `.srm`, `.srm.bak` and `.states` folder; each game starts with its save and its states; a second start shows no notice.
  - Record: the number of files, the time of the start with the move, and any file that stayed (the log lines `saves:`).
- [ ] `needs-hardware` **A power cut during the move.** PC with a USB stick, saves of several games inside.
  - Do: cut the power about 1 s after the frontend starts its first start with the new version; start again. Do it five times, at other moments.
  - Expect: every save is on the share or still inside after each cut, and the next start finishes the move; no save is lost and no file has other bytes.
  - Record: for each cut, the files inside and on the share after the next start.
- [ ] `needs-hardware` **A power cut during a save of the game.** PC with a USB stick and Pi 3 with its SD card, a game that saves often (a NES or SNES RPG).
  - Do: save in the game, and cut the power within 1 s of the flush (open the quick menu, which flushes); start again. Do it ten times.
  - Expect: the game starts with the save of before the cut or the newest; never no save and never a damaged save. After a cut inside the write, the notice "The last save was not written whole. The save from before is used." shows, and the suspect file is on the share as `<name>.srm.kept-<n>`. `fsck.exfat` at the boot may log a repair.
  - Record: for each cut, which save loaded, whether the notice showed, the kept files, and the lines `neptron-storage` and `saves:` of the next boot.
- [ ] `needs-hardware` **A stick that ignores the cache flush.** A cheap USB stick on the PC.
  - Do: as above, twenty cuts.
  - Expect: as above. A readable save with other bytes (the case of section 5.1 of the spec) is a fault of the stick: write it down.
  - Record: the stick, and each cut whose save had other bytes.
- [ ] `needs-hardware` **A full share.** PC, a share filled to a few kilobytes with a large file.
  - Do: play a game that saves; then remove the large file over the network and start again.
  - Expect: the game goes on; "Saves are kept inside the machine until the share works." shows once in the game; the save is inside; the next start with room moves it, with a kept copy beside an older share file of the same name.
  - Record: the notices and the files after each start.
- [ ] `needs-hardware` **A share that the kernel makes read-only during play.** Not possible to cause on purpose on a healthy stick; record it when it happens.
  - Expect: the notice in the game; the save inside; the next start with the share repaired on a computer moves it.
- [ ] `needs-hardware` **A save changed from a computer during play.** PC on the network, a game with a save.
  - Do: play; copy another save over the game's `.srm` from a computer; play on until the game saves; quit.
  - Expect: the game's save is the `.srm`; the copied file is `<name>.srm.kept-1`. Copy a save while the game does not save, then quit and start again: the copied save loads.
  - Record: the files after each step.
- [ ] `needs-hardware` **A save of RetroArch dropped in.** Any machine, a save of RetroArch for one game of each system that section 10 of the spec marks "yes".
  - Do: copy it to `saves/<system>/<name>.srm` on the share (for a disc game, the name that NEPTRON shows), start the game.
  - Expect: the game finds its save.
  - Record: each system and core, and the result.

### The display guard follow-ups (N04)

Spec: `docs/spec/display-guard.md`, sections "Another display during a run", "A frontend that hangs with the dialog open" and "Sync polarity".

- [ ] `needs-hardware` **Another monitor on HDMI during a run.** PC i3-6100T or Pi 3, a flat panel and a second panel or a TV on HDMI, `display.monitor = auto`.
  - Do: start on the first panel; in the game list, unplug it and plug in the second display; do it again during a game.
  - Expect: within about 2 s the picture of the new display, in its native mode, with no notice; the game keeps running. The log has `display: another monitor on HDMI-A-1: edid-... to edid-...`.
  - Record: the time from the plug to the new picture, the log line, and whether the sysfs file `edid` of the connector changed without any other program (`cat /sys/class/drm/card*-HDMI-A-1/edid | md5sum` before and after).
- [ ] `needs-hardware` **Another monitor on VGA during a run.** PC i3-6100T with the SyncMaster 750s through the DisplayPort to VGA adapter, and a second VGA monitor or a VGA to SCART cable with no EDID; `display.monitor = pc_31_120`.
  - Do: keep the picture on the 750s; then swap the cable to the second monitor during the game list.
  - Expect: when the kernel reads the change and the connector read `disconnected` in between (the log line `display: ... reads disconnected`), about 5 s later "Another display: safe picture in use." and no signal with the tone (`pc_31_120` has no range under 19 kHz), never the 15 kHz safe start. Then put the cable back on the 750s: within about 2 s its 31 kHz picture again, never no signal. With no `disconnected` read, the log says `gives no EDID; the monitor stays` and the run keeps the picture of the 750s: write it down, and use Select + Start for 5 s. The log has `display: VGA-1 probed after a change: ...` about 1 s after each change of the status, and after it the sysfs `edid` file holds the EDID of the monitor on the cable.
  - Record: whether the run saw the swap, after how long, the log lines, and the sysfs `status` and `edid` of the connector before, during and after the swap.
- [ ] `needs-hardware` **The probe after a hot plug on Intel.** PC i3-6100T, a flat panel A and a second panel B with another EDID, both on the same HDMI or DisplayPort connector; `display.monitor = auto`. Spec: "The probe after a hot plug".
  - Do: before the test, `cat /sys/class/drm/card*-<connector>/edid | md5sum`. Start on A. In the game list, unplug A and plug in B within about 1 s. Do it again with 5 s between the unplug and the plug.
  - Expect: about 1 s after each change of the status the log has `display: <connector> probed after a change: connected` (or `disconnected`), and after the probe the md5sum of the `edid` file is the one of the monitor on the cable. Within about 3 s of the plug the native mode of B, with no notice. No `kernel: ... demoting to read-only probe` line in `dmesg` (with `drm.debug=0x4`).
  - Record: the log lines with their times, the md5sum before and after, the time from the plug to the picture, and `dmesg | grep -i probe`.
- [ ] `needs-hardware` **The probe after a hot plug on a Raspberry Pi 3, 4 and 5.** Each Pi on HDMI (the Pi 4 and 5 on HDMI-A-1), a flat panel A and a panel or a TV B with another EDID; `display.monitor = auto`.
  - Do: the steps of the check on Intel, on each Pi.
  - Expect: the same as on Intel. The `vc4` HDMI encoder reads the EDID at its own detect; write down whether the `edid` file changed before the probe line of the log.
  - Record: per Pi, the same as on Intel.
- [ ] `needs-hardware` **The probe behind a KVM switch.** PC i3-6100T and a KVM switch with two monitors, or a switch that keeps an EDID of its own.
  - Do: switch the KVM to the other port and back during the game list.
  - Expect: when the `status` file changes, one probe line in the log after it, and the guard decides for the EDID that the probe reads. A KVM that keeps its own EDID and its `connected` status gives no probe and no change: the run keeps its picture. Then, with the KVM on the other monitor and the `status` still `connected`, hold Select + Start for 5 s: the log has `display: <connector> probed at the recovery: connected`, and the safe picture is the one of the monitor on the KVM port now (for a 15 kHz tube behind the KVM, never a 31 kHz mode).
  - Record: the `status` and `edid` of the connector before and after each switch and after the recovery, the log lines, and the time from the end of the hold to the picture.
- [ ] `needs-hardware` **The probe of a monitor that is off.** PC i3-6100T and the Pi 3, each with a monitor that answers DDC only when it is on.
  - Do: with the picture kept, turn the monitor off with its switch for 10 s, then on again.
  - Expect: if the `status` file changes, at most one probe line per change, and the run takes the monitor back with its settings, with no notice, when it is on again. No modeset while the monitor is off (the `display: another monitor` line does not come for the same monitor). Write down the time of each probe line; a probe that takes more than 1 s shows as a late next read.
  - Record: the `status` and `edid` of the connector while the monitor is off, and the log lines.
- [ ] `needs-hardware` **A probe on an analog output with load detection.** A PC with an AMD card (`amdgpu` or `radeon`) with a VGA or DVI-I output, or an old Intel chip with a CRT port, and a CRT with a picture on it. Spec: "The probe after a hot plug".
  - Do: during the game list and during a game, make the status of the connector change without a change of the monitor (unplug the VGA cable for 2 s and plug it in again), so that the watch probes the connector with a picture on it. Do it 5 times.
  - Expect: the log has one `display: <connector> probed after a change: ...` line per change. Write down any visible glitch at the time of the probe line (a roll, a flash, a short loss of sync); there is no claim about it until this check runs.
  - Record: the card, the driver, the connector, and for each probe whether the picture showed a glitch and for how long.
- [ ] `needs-hardware` **A CRT with a late DDC after a plug.** PC i3-6100T with the SyncMaster 750s on VGA, `display.monitor = auto`, the 31 kHz picture kept. Spec: "The probe after a hot plug".
  - Do: during the game list, unplug the VGA cable, wait until the log has `display: VGA-1 reads disconnected`, and plug it in again slowly, so that the pins of the DDC lines make contact last. Do it 5 times.
  - Expect: one probe line at the plug, and when it reads no EDID, up to 2 more probe lines one second apart; then the log has no `display: another monitor` line, and the 31 kHz picture comes back with no notice. Never the 15 kHz safe start.
  - Record: for each plug, the probe lines with their times, the sysfs `status` and `edid` of the connector after each probe, and the picture.
- [ ] `needs-hardware` **A failed DDC read keeps a CRT with an EDID.** PC i3-6100T with the SyncMaster 750s, `display.monitor = pc_31_120`, the picture kept.
  - Do: during the game list, take out only the DDC lines of the VGA cable (pins 12 and 15), or use a VGA extension with no DDC, for 5 s; then put them back.
  - Expect: the 31 kHz picture stays with no notice; the log says `display: VGA-1 gives no EDID; the monitor stays until the connector reads disconnected` at most once.
  - Record: the sysfs `status` and `edid` of the connector while the DDC lines are out, and the log lines.
- [ ] `needs-hardware` **A frontend that hangs with the keep dialog open.** Any machine with the image, a debug build or a development image.
  - Do: open the keep dialog with a change of the monitor; stop the frontend with `kill -STOP <pid of neptron>`; wait.
  - Expect: about 10 s after the deadline of the dialog the launcher logs `sent no heartbeat ... SIGKILL`; the frontend starts again on the picture before the change, with "Display change undone: NEPTRON did not answer."; no safe mode at the next boots.
  - Record: the time from the stop to the old picture, and the log lines of the launcher.
- [ ] `needs-hardware` **No signal for a fixed 31 kHz preset with no EDID.** PC i3-6100T on a 31 kHz monitor with no EDID (a VGA cable with no DDC lines, or an arcade monitor behind a VGA adapter), `display.monitor = pc_31_120` or `arcade_31`. Do not use a 15 kHz tube.
  - Do: boot and do not press Keep; wait 30 s; hold Select + Start for 5 s; press Keep when the picture shows; reboot.
  - Expect: the preset shows for about 15 s, then the output goes off (the monitor shows its own no-signal state) and the tone plays. The recovery hold plays the tone and shows the preset again. After Keep, the next boot shows the preset with no dialog.
  - Record: what the monitor shows with no signal, the time to the no-signal state, `cat /sys/class/drm/card*-*/enabled` and `kms-check` while the output is off, and whether the tone is heard.
- [ ] `needs-hardware` **The sync polarity of the read back.** PC i3-6100T on the SyncMaster 750s with `display.monitor = pc_31_120`, and the PC on a 15 kHz display with `generic_15`. Do not use a preset with 24 or 31 kHz ranges on the 15 kHz display.
  - Do: start the frontend, keep the picture, and start a game.
  - Expect: a picture each time. The engine refuses no read back for its polarity.
  - Record: any log line with `sync is` and `the monitor profile wants it`, and the polarity flags that `kms-check` reports for the mode on the wire.

## Raspberry Pi 4 and 5 (S09)

The checks of `docs/spec/raspberry-pi.md`, section 10.13. The image builds with the files, the kernel options, the overlays and the `config.txt` sections of the Pi 4 and 5. `check-device-trees.sh` proves that each overlay applies to each tree with its parameter, and nothing more: no firmware and no Pi 4 or 5 ran the image. The checks marked "second run" need the launcher and frontend work of S09 (ADR 0028 and the rules of Q2 to Q10). That work is built and has its tier 1 and tier 2 tests, with fake devices and a fake boot partition; no Pi 4 or 5 ran it. The Pi 4 checks run on the owner's bench; the Pi 5 checks wait for a board.

**Every model**

- [ ] `needs-hardware` **The Pi 3 with the image of the Pi 4 and 5.** Pi 3 B on composite and on HDMI. Do: the checks of sections 5 and 6 that the last image passed. Expect: the same results; the `[pi3]` section gives the same overlay and audio lines as before. Record: the boot time and any change.
- [ ] `needs-hardware` **The serial console of the development image.** Pi 4 and Pi 5. Do: boot the development image with a 3.3 V adapter on GPIO 14 and 15. Expect: the kernel log at 115200 baud. Record: on a Pi 5, whether `enable_uart=1` alone gives the log on GPIO 14 and 15 (the image puts `disable-bt` in the Pi 3, Zero 2 W and Pi 4 sections only).

**Pi 4 B**

- [ ] `needs-hardware` **HDMI plug seen in the composite state.** Do: boot the Pi 4 on composite (Settings > Display > Video output set to `Composite-1`), connect an HDMI display, and read what the kernel and the firmware show: the connectors in `/sys/class/drm`, the hot-plug line in `dmesg`, and the firmware tools (`vcgencmd`, `tvservice` where it exists). Record: whether any of them sees the plug, and how. The result decides open point OP-135: the prompt on composite when an HDMI display is connected.
- [ ] `needs-hardware` **First boot on HDMI.** Expect: the firmware boots from `start4.elf`; the frontend finds `vc4`. Record: the card numbers of `vc4` and `v3d` (`/sys/class/drm`), the EDID, the time to the first frame, and the `NEPTRON_DRM_FD` line of the launcher log: it names only `vc4` (the card with connectors).
- [ ] `needs-hardware` **A 4K TV.** Expect: 1920x1080 at 60 Hz (Q7). Second run (the matrix entry `pi4_vc4_hdmi`).
- [ ] `needs-hardware` **Two HDMI ports.** A display on HDMI1 only: the menu on HDMI1. Displays on both: HDMI0 (Q10).
- [ ] `needs-hardware` **HDMI sound.** Expect: the TV plays it with `auto` (Q5), on HDMI0 and on HDMI1. Record: the card names and ids in `/proc/asound/cards`; the frontend expects the names `vc4-hdmi-0` and `vc4-hdmi-1` and logs "the HDMI output of the display in use". Second run.
- [ ] `needs-hardware` **No HDMI display at boot.** A TV on the jack. Expect: one reboot after about 15 s, then the menu in NTSC 240p (Q2). Record: the total time, and the log lines of the switch ("neptron-output.txt now gives Composite"). Check that `/boot` is mounted read-only again after the write (`/proc/mounts`), and that a second boot with no HDMI display does not reboot again. Second run.
- [ ] `needs-hardware` **Composite on a Pi 4.** Do: the checks of section 6 on the Pi 4: standards, 240p and 480i timing, the 240p test suite, PAL-60, the jack sound.
- [ ] `needs-hardware` **The Output row of a Pi 4.** Settings > Display > Video output, from `Composite-1` to `auto` and back: the confirm "The Pi restarts to change the video output.", one reboot each, the right output after it (Q3). Also `HDMI-A-1` to `HDMI-A-2` with a display on HDMI1: the confirm "NEPTRON restarts to change the video output.", no reboot, then the picture on HDMI1. Also with `neptron.toml` `[video] output = "Composite-1"` and `"HDMI-A-1"`: one reboot when the state must change, none when it is right. After each pick, `neptron.toml` keeps its comments, `neptron.toml.bak` holds the text before, and `global.toml` holds no `display.output`. Second run.
- [ ] `needs-hardware` **The recovery combination from power-on in composite state.** Do: hold Select and Start from power-on until the hold completes (in the first 15 s of the menu). Expect: a reboot; then HDMI with a display, composite again with none. A hold later in the run is the usual blind recovery. Second run.
- [ ] `needs-hardware` **A damaged output file.** Do: delete `neptron-output.txt` by hand; cut the power during its write (Settings > Display > Video output, then pull the power at the confirm). Expect: the Pi boots, on HDMI or on the new output; after the boot, `fsck.fat -n` on the boot partition finds no fault and no `neptron-output.txt.tmp`.
- [ ] `needs-hardware` **A damaged include file.** Do: fill `neptron-output.txt` with bytes that are not text (for example 512 bytes of `0xff`), and also make it empty, and reboot each time. Expect: the firmware ignores the lines it cannot read and boots on HDMI. Record: what the firmware does; if it does not boot, the boot is not safe and the write sequence must change.
- [ ] `needs-hardware` **The check of the boot partition.** Do: copy a file to `/boot/neptron-output.txt.tmp` on another computer and boot. Expect: the log of `S07neptron-boot` shows the unmount, `fsck.fat -a` with its exit, `fsck.fat -n` with no error, the removal of the leftover, and `/boot` read-only again (`/proc/mounts`). Record: the time that the check adds to the boot. A boot with no leftover runs no `fsck.fat` (no line in the log). Also cut the power ten times during a write from Settings > Display > Video output: each boot reaches a picture on HDMI or on the new output.
- [ ] `needs-hardware` **A named output that the boot cannot drive.** Do: with the boot file on HDMI, set `output = "Composite-1"` in `neptron.toml` and make `/boot` refuse the write (for example a launcher with no power control). Expect: the menu on HDMI, with the notice "The video output did not change. This start uses HDMI.", and no reboot loop. Second run.
- [ ] `needs-hardware` **A named HDMI output with no display.** Do: set `output = "HDMI-A-1"`, disconnect the display and boot. Expect: the frontend opens the connector with no error; with a display connected later, the menu shows or the recovery hold works. Record: the kernel log of the modeset on a disconnected HDMI port.
- [ ] `needs-hardware` **The launcher descriptors are close-on-exec.** Do: during the write from Settings > Display > Video output, and during the boot switch at the start of a run (`output = "Composite-1"` in the HDMI state), list `/proc/<pid of mount>/fd`. Expect: no `/dev/dri/card*` entry, also of the `v3d` card or of a card that the run does not take.
- [ ] `needs-hardware` **A name that is no output of a Pi 4.** Do: in the HDMI state with only a TV on the jack, set `[video] output = "VGA-1"` in `neptron.toml` and boot. Expect: the value counts as `auto`, with the notice `neptron.toml, line N: output = "VGA-1" is not an output of this machine. Allowed: auto, HDMI-A-1, HDMI-A-2, Composite-1. The video output is auto.`; one reboot after about 15 s, then the menu on the TV. In the composite state with `output = "HDMI-A-3"`: no reboot. Second run.
- [ ] `needs-hardware` **No restart loop for the include.** Do: set `[video] output = "Composite-1"` in the HDMI state, and make the firmware ignore the include (for example remove `include neptron-output.txt` from `config.txt` by hand). Expect: one reboot, then the menu on HDMI with the notice "The video output did not take effect after a restart. This start uses HDMI. See the log.", and no second reboot at the next boots. `/state/video-restarts` holds 1. Put the line back: one reboot, the menu on the TV, and `/state/video-restarts` holds 0 after the menu shows.
- [ ] `needs-hardware` **The other CRTCs of the card are off.** Do: on a Pi 4 with displays on HDMI0 and HDMI1, set `[video] output = "HDMI-A-2"`. Expect: the menu on HDMI1, and no signal on HDMI0 (the display goes to standby). The log has no line "cannot turn off CRTC". Also on the PC with two displays on one card.
- [ ] `needs-hardware` **The Output row of a PC.** Do: on the PC image, Settings > Display > Video output: the list shows every connector of the cards, "no display found" on each connector with no display; pick the connector of the CRT. Expect: the confirm "NEPTRON restarts to change the video output.", NEPTRON restarts with no reboot and opens that connector through the guard; `[video] output` in `neptron.toml` on the boot partition holds the name, and `/boot` is read-only again (`/proc/mounts`).
- [ ] `needs-hardware` **The power-on recovery on a PC.** Do: on the PC image, set `[video] output` to a connector with no display (for example `VGA-1` with the CRT unplugged and a panel on `HDMI-A-1`), turn the PC on, and hold Right Shift and Enter when the Caps Lock light of the keyboard turns on. Expect: the Caps Lock light turns on at the start of NEPTRON and goes off about 15 s later; at the fire it blinks three times; NEPTRON starts again on the output that the rule takes, and `[video] output` is `"auto"`. Also with a controller only (no keyboard): Select and Start held from power-on until the menu shows, then the same result. Record: the time from power-on to the light. Second run.
- [ ] `needs-hardware` **A power cut during each write of the video output.** Do: on a Pi 4, pick an output in Settings > Display > Video output, and cut the power at each point of the write order (the copy to `neptron.toml.bak`, `neptron.toml`, `neptron-output.txt`, the restart counter); also during the recovery hold at power-on. Expect: each boot reaches a picture on the old output or on the new one; `S07neptron-boot` removes each leftover `.tmp` after a clean `fsck.fat`; `neptron.toml` is the old text or the new text, never a mix; no boot restarts more than once for the include. Second run.
- [ ] `needs-hardware` **The power-on recovery with no display card.** Do: on a Pi 4, make `vc4` not bind (for example a board overlay with no driver), turn the Pi on and hold Select and Start from power-on until the activity LED blinks fast. Expect: the launcher log shows the frontend started with no card; the activity LED blinks every 100 ms; the Pi restarts with `[video] output = "auto"` and an empty `neptron-output.txt`. With no hold: the frontend exits with code 69 about every 1 s, and nothing is written. Record: the name of the activity LED under `/sys/class/leds` (OP-141). Second run.
- [ ] `needs-hardware` **The hold at power-on with a named HDMI output.** Do: `output = "HDMI-A-1"` in the HDMI state, the display on HDMI1 only, hold Select and Start from power-on. Expect: a reboot, then the menu on HDMI1 with `auto`. Second run.
- [ ] `needs-hardware` **Auto stays on composite.** Do: let a Pi 4 with `auto` switch to composite (no HDMI display), then connect an HDMI display and reboot. Expect: the menu stays on composite, and nothing writes the boot file; Settings > Display > Video output or the hold at power-on brings HDMI back (the owner's decision; OP-135 holds the planned prompt).
- [ ] `needs-hardware` **The included composite parameter.** Do: write `enable_tvout=1` and `dtparam=composite` into `neptron-output.txt` by hand and reboot. Expect: the VEC node is `okay` in `/proc/device-tree`, `Composite-1` exists, HDMI is off.
- [ ] `needs-hardware` **Experiment E1.** Do: `enable_tvout=1` with an HDMI display connected, and with none. Record: what the firmware does. No product path depends on it until it is recorded.
- [ ] `needs-hardware` **GLES 3.1 through `kmsro`.** Expect: the frontend renders on the `vc4` card through `v3d`; `gles_compare` passes.
- [ ] `needs-hardware` **USB boot.** A USB stick, no SD card. Expect: the image boots with no change.
- [ ] `needs-hardware` **30 minutes of a game.** Expect: no throttling and no under-voltage in `dmesg`.

**Pi 5 (no board on the bench)**

- [ ] `needs-hardware` **Boot on HDMI.** Record: the boot loader date, the device tree that the firmware loaded (`bcm2712-rpi-5-b`, `bcm2712d0-rpi-5-b` or `bcm2712-d-rpi-5-b`), the card numbers of `vc4`, `v3d` and `drm-rp1-vec`.
- [ ] `needs-hardware` **A 4K TV.** Expect: 1920x1080 at 60 Hz, and the HDMI sound of the driven port. Second run.
- [ ] `needs-hardware` **Composite on `J7` with no `enable_tvout`.** Expect: with no HDMI display, the menu on the TV after about 3 s, with no reboot; with an HDMI display, the menu on HDMI (Q4). If there is no picture, add `enable_tvout=1` and record the result. Record: the line "a card stays on beside the output" must not show. Second run for the output rule over two cards.
- [ ] `needs-hardware` **The other card goes dark when the Pi 5 drives composite.** Do: a display on HDMI and a TV on `J7`, with `output = "Composite-1"`. Expect: the menu on the TV, and no picture and no signal on HDMI. Also the reverse (`output = "HDMI-A-1"`): the TV shows no picture. Second run.
- [ ] `needs-hardware` **A late RP1 card.** Do: boot with no HDMI display and record the order of the cards in the kernel log and in the launcher log. Expect: if `drm-rp1-vec` binds after the launcher starts, the launcher logs "the display card ... is there now" before the next run, and the menu shows on composite. Second run.
- [ ] `needs-hardware` **The composite timing.** Expect: a 240p field of about 16.652 ms, a 288p field of about 19.968 ms; 480i flips once per field.
- [ ] `needs-hardware` **Each standard.** Expect: each works; `secam` is shown disabled (Q9, second run).
- [ ] `needs-hardware` **Composite with no USB audio.** Expect: the notice "No sound output on this board. Connect a USB audio adapter." once per boot; none with a USB audio adapter. Second run.
- [ ] `needs-hardware` **The power button and the fan.** Do: press the button in the game list and in a game with save RAM. Expect: the launcher logs the button, the frontend ends, the save RAM is on disk after the next start, the board powers off, and a press starts it again (Q8, second run). Record: the node of `pwr_button` in the launcher log. The fan runs under load (`pwm-fan` is built in).
- [ ] `needs-hardware` **GLES 3.1 through `kmsro`.** On the `vc4` card and on the `drm-rp1-vec` card.
- [ ] `needs-hardware` **USB boot with a 5 A supply.**

## Dreamcast, Naomi and Atomiswave (S11)

The checks of `docs/spec/dreamcast.md`, section 13, that only a real machine, a BIOS file and a real game can prove. `cargo xtask core-trace` runs two Flycast traces in QEMU. The case `flycast` loads a stub with no GL and expects the refusal. The case `flycast-gl` runs a small SH4 program that `xtask` writes, on the software GL of the guest, with an invented stand-in of the BIOS. Neither trace proves a game, a GD-ROM, the real BIOS or the picture of a real GPU. Use the owner's own discs, sets and BIOS files, outside the repository. Each check names its machine.

- [ ] `needs-hardware` **480i on a 15 kHz CRT on the RGB pins.** A Dreamcast game, `reicast_cable_type` set to the RGB cable by the monitor. Expect on a Pi 4: 480i at 1:1, with no flicker beyond the interlace of the game. Expect on a Pi 5: 480 lines fitted into 240, with the notice of an interlaced game on a GPU that sends no interlace. Record: a photo and the mode line of the log.
- [ ] `needs-hardware` **The same game on Intel at 15 kHz.** PC i3-6100T. Expect: the notice "interlace not sent" shows, and the picture is soft but stable.
- [ ] `needs-hardware` **480p on a 31 kHz monitor.** Any machine. Expect: 480p at 1:1. A game that refuses the VGA cable runs, with no notice.
- [ ] `needs-hardware` **A 240p Dreamcast game on 15 kHz.** Any machine with a 15 kHz output. Expect: 240p at 1:1.
- [ ] `needs-hardware` **A Naomi game on a multi-sync arcade monitor.** Expect: 480p at 1:1, with the arcade rules of the policy (OP-148).
- [ ] `needs-hardware` **A vertical Naomi game.** A `ROT270` set on a horizontal 31 kHz tube, and on a turned tube (`display.orientation`). Expect: upright and the right way round on both. The list marks the set as vertical before the launch.
- [ ] `needs-hardware` **Composite on a TV.** Pi composite out. Expect: a Dreamcast game in 480i.
- [ ] `needs-hardware` **A 1080p panel.** Expect: a Dreamcast game at Native by default. With the value 4x on the PC: 2x, in a destination of 960 lines. Native on a Pi 4 and a Pi 5.
- [ ] `needs-hardware` **Speed on the Pi 4 and the Pi 5.** Do: play a 3D Dreamcast game for 5 minutes at 1x. Expect: full speed. Record: the slow-speed counter, the frame time p50 and p99, and the machine values of `docs/spec/dreamcast.md`, section 3.4, from the bench.
- [ ] `needs-hardware` **The Pi 4 with 1 GB.** Expect: the core reserves its address space and loads a Naomi game.
- [ ] `needs-hardware` **A VMU save.** Do: save in a game, quit, start the game again. Expect: the card holds the save, and its `.bak` holds the card as it was before that session.
- [ ] `needs-hardware` **A save state and the card.** Do: save in a game, make a save state, save again in the game, load the state, then save in the game once more. Expect: the card holds the card of the state with the last save; the save from before the load is gone (`docs/spec/dreamcast.md`, section 5.2.1, a known limit). Record: what the card holds after each step.
- [ ] `needs-hardware` **A power cut during a card write.** Do: cut the power while the game writes the card, start again and launch the game. Expect: the game log names a kept copy `<card>.kept-<n>`, and the `.bak` holds the card from before the session.
- [ ] `needs-hardware` **The Naomi controls and the NVRAM.** Expect: coin on Select, test on L3, service on R3. The test menu writes the NVRAM in `reicast/`, and its `.bak` holds the NVRAM before the session.
- [ ] `needs-hardware` **The state size.** Record: the save state size of a Naomi game and of a Naomi 2 game. Expect: "not for this game" for a state over 64 MiB.
- [ ] `needs-hardware` **A GD-ROM Naomi game.** Expect: the first frame comes before the 15 s watchdog.
- [ ] `needs-hardware` **The folders of the core.** Do: play a Dreamcast game and a Naomi game, then list the share and the state area. Expect: no file of the core outside `state/system/<system>/dc/` and the save folder of the game; the content and BIOS folders do not change.
- [ ] `needs-hardware` **The GL version on the Pi 4 and the Pi 5.** `v3d`. Expect: Flycast sees `GL_VERSION` 3.0 or later and takes the GLES 3 path (OP-149). Record: the log line of the version.
- [ ] `needs-hardware` **The GL version on the PC.** PC i3-6100T (`iris`). Expect: as on the Pi (OP-149). Record: the log line of the version.

## The PC kernel line (T140)

- [ ] `needs-hardware` **The mitigations are off on a PC.** Do: start the PC image and read `/proc/cmdline` and the files of `/sys/devices/system/cpu/vulnerabilities/`. Expect: the line has `mitigations=off`, and `spectre_v2` and `retbleed` read "Vulnerable" on an affected CPU.
- [ ] `needs-hardware` **The speed of a 3D game on the bench PC.** PC i3-6100T. Do: play a busy scene of a Naomi game for 20 s. Expect: full speed, and the emulation thread of Flycast near 31 % of a core (ADR 0033). Record: the frame rate and the two thread loads.
- [ ] `needs-hardware` **Another CPU family.** Do: the same measure on an older Intel PC and on an AMD PC, with the line as shipped and with `mitigations=auto`. Record: the two thread loads of each case, for ADR 0033.

## The console line of the Dreamcast, Naomi and Atomiswave (T138)

- [ ] `needs-hardware` **A Dreamcast game on a 15 kHz CRT.** Do: show the same game on NEPTRON and on a real Dreamcast on an RGB cable, on the same CRT. Expect: the same picture width.
- [ ] `needs-hardware` **A Naomi game on a 15 kHz CRT.** Do: the same against a Naomi board set to 15 kHz. Expect: the same picture width.
- [ ] `needs-hardware` **A Dreamcast game on a 31 kHz CRT or a VGA monitor.** Do: show a 640x480p game on NEPTRON and on a real Dreamcast on its VGA cable. Expect: the same picture width (the 27 MHz line, 23.70 us of 640 clocks), narrower than a PC 640x480 picture.
- [ ] `needs-hardware` **A Naomi or Atomiswave game on 31 kHz.** Do: the same against a board set to 31 kHz. Expect: the same width. Record: whether the Atomiswave board has a 31 kHz output at all (not verified from a source).

## The internal resolution of a 3D game (T141)

- [ ] `needs-hardware` **The cost of 2x, 3x and 4x on a PC.** PC i3-6100T, a 1440p panel. Do: play a busy scene of a PlayStation game and of a Naomi game at each value of Internal resolution. Expect: full speed at Native. Record: the speed, the late flips and the frame times line at each value, and whether the speed notice shows.
- [ ] `needs-hardware` **Flycast at 2x on a Pi 4 and a Pi 5.** The row is not there on these machines (`machine_max` is 1). Do: with a test build that allows 2x, play a busy Dreamcast scene. Record: the speed. Expect: a decision to keep 1 or to allow 2x.
- [ ] `needs-hardware` **A live change in a game.** Do: on a panel, change Internal resolution in Game options from Native to 3x and back in a PlayStation game and in a Dreamcast game. Expect: the picture keeps its size and its position, with no mode change and no jump.
- [ ] `needs-hardware` **A CRT keeps Native.** Do: on a 15 kHz CRT and on a 31 kHz CRT, open the row. Expect: the values above Native are grey with "Native on a CRT or TV", and the picture is the native one.

## The scanout buffers on Intel graphics and the frame times (T145)

- [x] **A Naomi game at full speed on the bench PC.** 2026-12-10, PC i3-6100T, HD 530, a 2560x1440 panel at 59.951 Hz, Ikaruga on Flycast, the title and mode-select screens, 600 frames. At Native: 0 late gaps, `flip_gap` p50 16.68 ms and max 16.70 ms, `core_run` p50 3.0 ms. At 3x with X-tiled buffers: 2 late gaps (56 with linear buffers). The open line reads `scanout buffers X-tiled (0x100000000000001), asked for [X-tiled, linear]`. No fall back, no underrun in `dmesg`, FBC enabled and not compressing.
- [ ] `needs-hardware` **Every mode of `intel_gen9` with X-tiled buffers.** Do: on the PC, on the panel and on a CRT through VGA or a DP-to-VGA bridge, set 240p, a 15 kHz super-width mode and the panel modes. Expect: each test-only commit passes, the picture is correct, no mode falls back to linear, and `dmesg` has no "FIFO underrun" and no ADDFB2 error.
- [ ] `needs-hardware` **480i on i915 with X-tiled buffers.** A later interlace mode on i915 uses X-tiled buffers, not linear ones. Do: with the 480i items above, read the modifier in `/sys/kernel/debug/dri/0/framebuffer`. Expect: 0x100000000000001, a steady picture with no line pairs missing, or a fall back to linear with its reason in the log.
- [ ] `needs-hardware` **Frame buffer compression on a CRT.** Do: on gen9 with X-tiled buffers, read `/sys/kernel/debug/dri/0/i915_fbc_status` in the menu and in a game on a CRT. Expect: no flicker, no wrong pixels, no underrun. Record: whether FBC compresses.
- [ ] `needs-hardware` **Linear buffers and the fall back on the bench.** Do: run `kms_check --scanout linear` on the PC, and compare its flips with `--scanout auto`. Expect: both pass. Record: the open line of each.
- [ ] `needs-hardware` **Linear stays on other drivers.** Do: on a Pi 4 and a Pi 5, read `display.scanout_modifier` in the self-test report. Expect: 0x0.

## The speed notices of a slow game (T142)

- [ ] `needs-hardware` **One notice for a game that the machine cannot run.**
  - Do: on the bench PC, play Killer Instinct for 2 minutes with the CPU at 2.7 GHz or lower.
  - Expect: one notice, "This game runs at N% speed. This machine is too slow for it." N agrees with `frames_presented` per second against the rate of the game, within 2 points. No second notice unless the speed gets 15 points worse or the sound turns off. Never more than 3 notices in a game.
  - Record: each notice text with its time, and the `neptronctl stats` counters before and after.
- [ ] `needs-hardware` **The notice names the display when the flips are late.**
  - Do: play a GL game at 3x internal resolution on the flat panel of the bench PC with linear scanout buffers (`display.scanout` at Linear when it exists, else an older image).
  - Expect: the notice ends with "The display shows its frames late." and not with the machine or the internal resolution sentence. The sound stays on.
  - Record: the notice text, `late_flips` and the frame times line at the end of the game.
- [ ] `needs-hardware` **The sound turns off only below half speed.**
  - Do: play a game that runs between 55 % and 90 % speed for 2 minutes, then one that runs below 45 %.
  - Expect: in the first game the sound never turns off. In the second the sound turns off within a quarter of a second, with no crackle before it, and the notice has the sentence "The sound is off below half speed."
  - Record: what the sound is like, and the notice texts.

## The calls of a core from its own thread (T144)

- [ ] `needs-hardware` **Flycast with its emulator thread on and off.**
  - Do: on the bench PC, a Pi 4 and a Pi 5, play a Dreamcast game and a Naomi game for 60 s with `reicast_threaded_rendering` enabled, then disabled.
  - Expect: the game has controls in both cases, and the log has no line "outside a call of the host" for `input_state`. Record which case is faster: it decides OP-153.
  - Record: the frame times line at the end of each game, and `neptronctl stats`.
- [ ] `needs-hardware` **A change of the frame rate of the game reaches the display.**
  - Do: on a CRT, start a PAL Dreamcast game and choose 60 Hz in its menu when the game offers it. Then start a game that changes from 480i to 240p.
  - Expect: the mode follows each change within a second, with the right rate and line count, and the sound keeps its pitch. The log has one `av_info` line for each change.
  - Record: the mode lines of the log and what the picture does at each change.

## The BIOS sets of Naomi and Atomiswave (T143)

- [ ] `needs-hardware` **A Naomi game with its BIOS zip next to it.** Do: on the PC or a Pi, put a split Naomi set and `naomi.zip` in `roms/naomi`, open Settings > Machine > BIOS files, start the game. Then remove `naomi.zip` and do both again. Expect: with the zip, the row says "Found: naomi.zip" and the game starts. Without it, the row says "Missing: naomi.zip", the help names the folder, and the game does not start: a notice names `naomi.zip`.
- [ ] `needs-hardware` **A full non-merged set.** Do: start a Naomi set that holds its BIOS ROMs, with no `naomi.zip` in any place. Expect: the game starts. The page row says "Missing".
- [ ] `needs-hardware` **The BIOS in the system folder of the core, and as 7z.** Do: over SSH, put `naomi.zip` only in `state/system/naomi/dc/`. Then use `naomi.7z` next to the games. Expect: in both cases the row says "Found" and the game starts.
- [ ] `needs-hardware` **A set whose BIOS has a different archive name.** Do: start a game of the `naomidev` BIOS set with `naomi.zip` next to it. Expect: the game starts, and no notice asks for `naomidev.zip`.

## The GPU cost of a frame on every chip (T146)

- [ ] `needs-hardware` **The GPU times in the stats.** Do: on the bench PC, a Pi 4 and a Pi 5, play a GL game (Flycast or the test core) for 20 s, then run `neptronctl stats`. Expect: a `gpu` key with `samples` near 600 and a `compose_p50_ns` above 0; `core_p50_ns`, `gap_p50_ns` and `span_p50_ns` with a GL core. On a machine whose GL has no timestamps, no `gpu` key. Record: the values, and the end-of-game frame times line (`gpu_core`, `gpu_compose`, `gpu_gap`, `gpu_span`).
- [ ] `needs-hardware` **The clear of the bars only.** Do: on the bench PC and a Pi 4, show a turned (TATE) picture and a 4:3 picture on a landscape panel, then the menu, then a mode change, for 20 s each. Expect: black bars with no old picture in them, no flicker, a black frame at the mode change, and the same pictures as before T146. Record: `gpu_compose` p50 of the frame times line in each case, against the T145 numbers (a clear of 4.3 ms and 1.1 ms).
- [ ] `needs-hardware` **The scanout layout on the bench PC.** Do: start NEPTRON on the bench PC (i915 gen9) with `display.scanout` on Auto, and play case A for 10 minutes. Expect: the open line `scanout buffers intel:0x2 (0x100000000000002), asked for [intel:0x1, intel:0x2, linear]` (a one-plane tiled layout, Y-tiled expected), no CCS layout in the list. The list depends on the Mesa of the machine: iris gives Yf no plane count, so `intel:0x3` is not in it; a Mesa that counts Yf adds it. Also expect a steady picture, and no "FIFO underrun" and no corruption in `dmesg`. Record: the open line, `display.scanout_modifier` of `neptronctl self-test`, and the `dmesg` lines of i915.
- [ ] `needs-hardware` **480i on i915 after a walk.** Do: on the bench PC on a CRT with Y-tiled buffers, set a 480i mode (a 480i game or the TV table mode). Expect: the walk lines on stderr (`the test-only commit of the mode failed with the scanout buffers intel:0x2 ...; the next scanout buffers ask for [intel:0x1, linear]` (with a Mesa that counts Yf: `[intel:0x1, intel:0x3, linear]`, and a second step without Yf if GBM picks Yf), then the adopted `scanout buffers intel:0x1 ...`), X-tiled in `/sys/kernel/debug/dri/0/framebuffer`, a steady interlaced picture. Then a 240p mode: the buffers stay X-tiled, with no new walk. Record: the walk lines and the debugfs line.
- [ ] `needs-hardware` **A walk in a GL game.** Do: on the bench PC, start a GL game (Flycast or the GL test core) in a progressive mode, then go to a 480i mode in the game. Expect: the walk lines, the game picture after the mode change with no `context_reset` of the core, no crash and no black picture. Record: the walk lines and the frame times line.
- [ ] `needs-hardware` **The scanout layout on the Pi 4 and the Pi 5.** Do: start NEPTRON on each Pi with `display.scanout` on Auto, then set a 240p and a 480i mode. Expect: `asked for [broadcom:0x1, linear]` and the pick LINEAR, or on the Pi 5 a pick of T-tiled and then one walk to LINEAR at the first mode. A steady picture in each mode. Record: the open line, the walk lines and the pick of each Pi.
- [ ] `needs-hardware` **The Screen buffer row.** Do: on the bench PC, set Settings > Machine > Advanced > Screen buffer to Linear, then reboot. Expect: the open line `scanout buffers linear (0x0), asked for [linear] by the setting display.scanout`, a steady picture, and no walk line. Set it back to Auto and reboot: the tiled layout of the first line comes back. Record: both open lines.
- [ ] `needs-hardware` **A walk step whose GBM surface fails.** A list that GBM refuses does not fail a step: GBM then makes the surface with the linear usage flag. Only a failed `gbm_surface_create` (the usage-flag call too) or an EGL window surface that EGL refuses gives the line `the walk step failed: ...`. `vkms` makes every surface, and no hook forces such a failure. Do: on the bench PC, run a walk (480i after Y-tiled) under a GBM whose `gbm_surface_create` fails (for example `LD_PRELOAD` of a stub that returns null for it). Expect: the line `the walk step failed: ...`, the next step on the linear list, and the old buffers and mode unchanged when no step passes. Record: the walk lines.
- [ ] `needs-hardware` **A walk step whose real commit fails after its test passed.** `vkms` never fails a real commit that its test passed, and no hook forces it. The walk at open has no commit, so this path exists only in `set_mode`. Do: watch the walk lines of every walk on the bench PC and the Pis during the other checks. Expect: no such failure; when one comes, `set_mode` gives the error of the commit, the display keeps its old buffers, and the next mode works. Record: any such line.
- [ ] `needs-hardware` **A failed open with Screen buffer on Linear.** `vkms` opens with linear buffers, so the second open with Auto does not run there. Do: on a machine whose plane refuses linear scanout (none known; a Pi 5 with a kernel that refuses linear is a candidate), set Screen buffer to Linear and reboot. Expect: the line `the open with linear scanout buffers failed (...); the display opened again with the layouts of the plane`, a picture, and an open line that names no setting. Record: both lines.

- [ ] `needs-hardware` **The comparison with RetroArch.** Do: on the bench PC and a Pi 4 (and a Pi 5 when one is there), run cases A to C of `docs/spec/gpu-frame.md`, section 5.1, in NEPTRON and in RetroArch as section 5.2 says: the same core file, mode and scene, 600 frames, 3 runs each. Expect: NEPTRON misses no more fields than RetroArch, and none on the bench PC in case A; its GPU time per frame is at most 110 % of RetroArch's; `neptronctl stats` agrees with the external numbers within 10 %. Record: the median GPU time and the missed fields of each program, for each machine and case.

## The beep of the recovery hold (T139)

- [ ] `needs-hardware` **The PC speaker of the bench PC.** PC i3-6100T. Do: run `ls /sys/class/input/*/device/capabilities/snd` and `cat` each; then hold Select and Start from power-on on a controller with no keyboard, once with the monitor on and once with no monitor cable. Expect: one input device with `6` (the `pcspkr` device "PC Speaker"); at each fire two short rising tones from the speaker of the case, at the same time as the sound card; the log has no line "the beep has no tone device". Record: the `snd` text, the log lines of the beep, and whether the case has a speaker.
- [ ] `needs-hardware` **The time of the sound card before the run.** PC i3-6100T and a Pi 4. Do: with no display card (or with the hold from power-on), hold the combination, and read the log of the start. Expect: the time from the fire line to the exit (or to the start of the run) is the light and at most `EARLY_BEEP_LIMIT_NS` more. Record: the time of the SDL init and the open of the sound device, from the log times. A long open shows that the assumption of the spec (section 9.1) does not hold.
- [ ] `needs-hardware` **A tone that a kill leaves on.** PC i3-6100T. Do: over SSH, kill the frontend with `kill -9` during a beep (hold the combination at power-on, and kill it within 50 ms of the first tone), and let the launcher start it again. Expect: the tone stops when the frontend starts, and the log has no line "a tone device may still sound". Record: the time from the kill to the silence.
- [ ] `needs-hardware` **The level of the sound card in a room.** PC i3-6100T and a TV on HDMI. Do: set Settings > Audio > Volume to 0, then hold the combination at power-on in the menu, on the analog output and on HDMI. Repeat at volume 100. Expect: the beep at the same level in both cases, audible at 2 m in a quiet room and not loud at a normal TV volume. Record: what the beep sounds like, and a dB reading at 1 m if a meter is at hand (spec question Q2).
- [ ] `needs-hardware` **A fire before the mixer script.** PC i3-6100T. Do: hold the combination from power-on with no display card (no monitor driver, or a broken include on a Pi), so the hold fires about 5 s after the first poll. Read the time of `S08neptron-mixer` in the boot log. Expect: the analog beep sounds. Record: whether the mixer was set before the fire; an analog beep that is silent here is a known risk of the boot order.
- [ ] `needs-hardware` **The Pi 3, 4 and 5.** Do: on each Pi, hold the combination at power-on with HDMI, then with the jack (Pi 3 and 4). Expect: the beep on the sound card of the run, or on the card that `auto` takes with no display before the run; the log has one line "the beep has no tone device (no PC speaker)". Record: the device of the beep in each case.

## The start checks of a GPIO video board (T117)

The tests of the start checks use hand-made device trees and clock folders. The checks below compare them with a real Pi.

- [ ] `needs-hardware` **The device tree of each board on each Pi.** Pi 3 B+, Pi 4 and Pi 5. Do: choose each board entry in the Video output row (VGA666, PI2SCART, RGB-Pi, RGB Dual), restart, and read the start log. Expect: the line of the clock list (on a Pi 3 "list A and list B ... kHz from plld_per", on a Pi 4 "list A only"), no line "the DPI connector does not open", and a picture on the board. Record: the log lines, and `ls -R /proc/device-tree` of the DPI node, the pin group and the panel.
- [ ] `needs-hardware` **The bus format code of mode 6.** Pi 4 with RGB-Pi or RGB Dual. Do: run `xxd /proc/device-tree/panel/bus-format` (or the path of the `panel-dpi` node). Expect: `0000 1015`, the code that the check takes for `rgb666-padhi`. Record: the value. Another value makes the check refuse the board: report it.
- [ ] `needs-hardware` **The pin property of the Pi 5.** Pi 5 with VGA666. Do: list the properties of the pin group of the DPI node under `/proc/device-tree/axi/pcie@120000/rp1/`. Expect: a `pins` property with the strings `gpio2` to `gpio21`, and `function` = `dpi`. Record: the property names and values. A cell form in place of the strings makes the check refuse the board: report it.
- [ ] `needs-hardware` **The parent rates of the DPI clock of a Pi 3.** Pi 3 B+. Do: run `cat /sys/kernel/debug/clk/{osc,plla_per,pllc_per,plld_per,pllh_aux}/clk_rate /sys/kernel/debug/clk/dpi/clk_parent`. Expect: every file reads, `plld_per` at 500000000, and a parent of `dpi` in that list. Record: the values.
- [ ] `needs-hardware` **The parent rates of the DPI clock of a Pi 4.** Pi 4. Do: run `cat /sys/kernel/debug/clk/{osc,plla_per,pllc_per,plld_per}/clk_rate /sys/kernel/debug/clk/dpi/clk_parent; ls /sys/kernel/debug/clk | grep pllh`. Expect: every file reads, and no `pllh` clock (the BCM2711 registers none). Record: the values and the `pllh` lines.
- [ ] `needs-hardware` **A Pi 5 with the composite card.** Pi 5 with VGA666 and `dtoverlay=vc4-kms-v3d,composite`. Do: start. Expect: the notice "The video output did not change. This start uses ..." and the log line that names the composite card. Record: the notice and the log line.
- [ ] `needs-hardware` **The panel timing and the pin state in the live tree.** Pi 4 with VGA666 at 15 kHz, then at 31 kHz. Do: run `for p in clock-frequency hactive hfront-porch hsync-len hback-porch vactive vfront-porch vsync-len vback-porch hsync-active vsync-active; do printf "$p "; xxd -p /proc/device-tree/panel/panel-timing/$p; done`, and `cat -v /proc/device-tree/soc/dpi@7e208000/pinctrl-names; ls /proc/device-tree/soc/dpi@7e208000/`. Expect: the cells of the timing of the answer, `hsync-active` and `vsync-active` 0 after `hsync-invert` and `vsync-invert`, `pinctrl-names` = `default^@` alone, and no `pinctrl-1`. Record: the values. A polarity of 1 makes the check refuse the board: report it.
- [ ] `needs-hardware` **The crystal rate of each Pi.** Pi 3 B+ and Pi 4. Do: `cat /sys/kernel/debug/clk/osc/clk_rate; ls /sys/kernel/debug/clk | grep -x xosc`. Expect: 19200000 on the Pi 3, 54000000 on the Pi 4, the source rates of the table, and no `xosc` folder (the kernel names the crystal after the device tree). Record: the values.
- [ ] `needs-hardware` **The DPI pin group and the endpoint in the live tree.** Pi 3 B+, Pi 4 and Pi 5, with a board chosen. Do: list the properties of the node of the `phandle` of `pinctrl-0` of the DPI node, and read `remote-endpoint` of `port/endpoint` of the DPI node. Expect: only the properties of spec 8.4 item 2, no child node, and the phandle of `/panel/port/endpoint`. Record: the property list.
- [ ] `needs-hardware` **The HAT strings of the RGB Dual (D5).** Pi 4 with a Recalbox RGB Dual, and `dtoverlay=` first in `config.txt`. Do: `cat -v /proc/device-tree/hat/product /proc/device-tree/hat/uuid`, then open the Video output row. Expect: a product that starts with `Recalbox RGB Dual` (and not `Recalbox RGB Dual 2`), or the uuid `1c955808-681f-4bbc-a2ef-b7ea47cd388e`; the RGB-Dual entries marked "(found, untested)", every other board disabled with "This Pi has a Recalbox RGB Dual. Choose RGB-Dual.", and with `auto` the notice "This Pi has a Recalbox RGB Dual. To use it, choose RGB-Dual in Video output." Record: both strings. The product is matched at its start with ASCII case ignored, and `Recalbox RGB Dual 2` is checked first: a product such as `Recalbox RGB Dual 2021` is taken for an RGB Dual 2, and every board is refused. Report such a product.
- [ ] `needs-hardware` **The HAT strings of the RGB Dual 2 (D6).** Pi 4 or Pi 5 with a Recalbox RGB Dual 2. Do: `cat -v /proc/device-tree/hat/product /proc/device-tree/hat/uuid`, then open the Video output row. Expect: a product that starts with `Recalbox RGB Dual 2`; every board disabled with "This Pi has a Recalbox RGB Dual 2. NEPTRON does not support it yet.", and with `auto` the notice "This Pi has a Recalbox RGB Dual 2. NEPTRON does not support it yet." Record: both strings. A product that starts with `Recalbox RGB Dual` and not with `Recalbox RGB Dual 2` (such as `Recalbox RGB Dual2`, with no space) is taken for an RGB Dual: every board but RGB-Dual is disabled with "This Pi has a Recalbox RGB Dual. Choose RGB-Dual.", and the RGB-Dual entries are allowed. Report such a product.
- [ ] `needs-hardware` **The HAT node with `dtoverlay=` first (C3).** Pi 4 with a Recalbox RGB Dual, and `dtoverlay=` as the first directive line of `config.txt`. Do: `ls /proc/device-tree/hat/`. Expect: the folder exists and holds `product` and `uuid`: the firmware fills `/hat` from the EEPROM even when it loads no HAT overlay. Record: the list. With no `/hat`, NEPTRON does not find the RGB Dual: report it.
- [ ] `needs-hardware` **The GPIO map of the RGB Dual EEPROM (D4).** Pi 4 with a Recalbox RGB Dual. Do: read the EEPROM with `eepdump` of the Raspberry Pi HAT tools (`i2cdetect -y 0` finds it at 0x50), and read the GPIO map atom. Expect: no pin of the map set to an output, so the firmware drives no pin before the kernel. Record: the GPIO map atom. A pin set to an output: report it.
- [ ] `needs-hardware` **The pins of a board include with an RGB Dual fitted.** Pi 4 with a Recalbox RGB Dual, and the VGA666 include on the boot partition (move the card from a VGA666 machine). Do: start, and read the log and `cat /sys/kernel/debug/pinctrl/*/pinmux-pins | grep -E "pin (10|18|19) "`. Expect: the start log refuses the VGA666, writes the `auto` include and restarts; after the restart the RGB-Dual entries are allowed and GPIO 10, 18 and 19 are not in the DPI function. Before the restart the kernel drives GPIO 0 to 21 as DPI outputs (spec 10): record how long the start takes from power-on to the restart. Record: the log and the pin lines before and after the restart.
- [ ] `needs-hardware` **A stopped restart with a board include and an RGB Dual fitted.** Pi 4 with a Recalbox RGB Dual, the VGA666 include on the boot partition, and the restart counter spent (`echo 1 > /state/video-restarts`). Do: start, and read the notice, the log and `cat /boot/neptron-output.txt`. Then power the machine off and on, and read `pinmux-pins` for GPIO 10, 18 and 19. Expect: no restart; the picture on HDMI; the notice ends with "The RGB board pins turn off at the next restart."; the include holds the `auto` text and the counter is not changed. After the power-on, GPIO 10, 18 and 19 are not in the DPI function. Record: the notice, the log lines and the pin lines.
- [ ] `needs-hardware` **The clock read-back after each commit.** Pi 3 B+ and Pi 4 with VGA666, at 15 kHz and at 31 kHz. Do: start, open a game whose mode is another clock, and read the log; then run `cat /sys/kernel/debug/clk/dpi/clk_rate /sys/kernel/debug/clk/dpi/clk_parent`. Expect: no line "the board clock was not as expected", and a rate and a parent that equal the replay of the clock of the mode on the wire. Record: the values and the pixel clock of the mode.
- [ ] `needs-hardware` **A clock read-back that does not match cannot be made by hand.** Pi 3 B+ and Pi 4 with VGA666. A fault needs a parent rate that moves after the start, and none can be moved by hand: the `debugfs` rates are read only, and every clock of the Pi 4 grid is an exact divider of the crystal, which never moves. So this line checks no fault path. Do: in each mode change of the line above, check that the log has no line "the board clock was not as expected" and no line "no read-back of the board clock". Expect: none of the two lines. The fault path (the output off, the record at the fault, the relaunch, the power-off when the record cannot be written) is checked by the unit tests of `apps/neptron/src/clock_watch`. Record: the log of the run.
- [ ] `needs-hardware` **The parent of the DPI clock before the first commit.** Pi 3 B+ and Pi 4 with VGA666. Do: create `/run/neptron/hold`, stop the launcher, and run `cat /sys/kernel/debug/clk/dpi/clk_rate /sys/kernel/debug/clk/dpi/clk_parent` before NEPTRON opens the DPI. Expect: a rate, and a parent name or an empty line (a clock with no parent now). Record: both values per model.

## The GPIO video boards on each Pi (T117)

The lines of `docs/spec/rgb-boards.md` 12.3. Run a line on one model and record it as `<id>/<model>`, for example `V1/pi4`. A board's row is proven on a model when every line of its row and every common line passed on that model. The common lines run with any one board. `neptronctl output` gives the facts of a run as one JSON line (ADR 0036). C3, D4, D5 and D6 are the lines with those ids in the section above.

**Common lines, on the Pi 3, the Pi 4 and the Pi 5:**

- [ ] `needs-hardware` **C1, no sync before the first mode.** Any board. Do: power on with a monitor on the board, and with a scope on GPIO 2 and 3 if you have one. Expect: no edge on GPIO 2 and 3 before the first commit; with no scope, no picture and no "out of range" box before the NEPTRON picture. Record: `C1/<model>`, and the scope picture if any.
- [ ] `needs-hardware` **C2, the composite encoder is off.** Pi 3 and Pi 5, any board. Do: `ls /sys/class/drm`. Expect: no `Composite-1` connector, and on a Pi 5 no `drm-rp1-vec` card. Record: the list.
- [ ] `needs-hardware` **C4, GPIO 0 and 1 stay inputs.** Any board. Do: `cat /sys/kernel/debug/pinctrl/*/pinmux-pins | grep -E "pin (0|1) "`. Expect: GPIO 0 and 1 with no DPI function, and the start log has no line "the DPI connector does not open". Record: the two lines.
- [ ] `needs-hardware` **C5, the development image with a board.** The development image, any board. Do: read `pinmux-pins` for GPIO 14 and 15. Expect: the DPI function on 14 and 15; the PL011 binds with no pins. Record: the two lines and the `ttyAMA0` lines of `dmesg`.
- [ ] `needs-hardware` **C6, the clock after a commit.** Any board. Do: open the menu and two games of other clocks, and run `neptronctl output` after each. Expect: Pi 3 and 4: the parent rates are read; `osc` is 19200000 Hz (Pi 3) or 54000000 Hz (Pi 4); for each clock of list A the parent is the crystal and the rate equals the clock within 1 Hz; with list B, `plld_per` is 500000000 Hz within 100 Hz and the rate equals `plld_per / N` within 1 Hz. Pi 5: the "got" rate of the `rp1-dpi` line (`rp1_dpi` in the JSON) equals the mode clock within 0.1 %. Record: each JSON line.
- [ ] `needs-hardware` **C7, the power-on hold with a board.** Any board and no other display. Do: hold Select and Start at power-on. Expect: the LED blinks fast within 10 s, and the machine restarts on HDMI or composite. Record: the time to the blink and the output after the restart.
- [ ] `needs-hardware` **C8, a card moved to another model.** A card with a board include of a Pi 4. Do: start it on a Pi 5, then on a Pi 3. Expect: the first start shows a picture on the board or on HDMI, never a mode outside the answer. Record: the notice and the output of each start.

**Board lines, each on the Pi 3, the Pi 4 and the Pi 5:**

- [ ] `needs-hardware` **V1, VGA666 at 15 kHz.** A 15 kHz CRT. Do: choose "VGA666 15 kHz", open a 320x240 game and a 256x240 game, and run `neptronctl output` in each. Expect: a stable picture; a line rate from 15625 to 15750 Hz. Record: the JSON lines.
- [ ] `needs-hardware` **V2, VGA666 at 31 kHz.** A PC monitor. Do: choose "VGA666 31 kHz" and restart. Expect: the boot prompt, then the menu; the monitor's own display shows 31.4 to 31.6 kHz; the monitor never shows "out of range". On a Pi 3, the active width of spec 5.6 in `neptronctl output`. Record: the monitor's display and the JSON line.
- [ ] `needs-hardware` **V3, VGA666 at 15-31 kHz.** A multisync monitor. Do: choose "VGA666 15-31 kHz", open one 15 kHz game and one 31 kHz game. Expect: each mode stable. Record: the JSON line of each.
- [ ] `needs-hardware` **V4, the colours of the VGA666.** Do: show a colour bar picture. Expect: red, green and blue in their places, and black is black. On a Pi 5, the 12-bit picture as seen. Record: a photo.
- [ ] `needs-hardware` **P1, Pi2SCART on a SCART TV.** Do: choose "Pi2SCART 15 kHz" and open a game. Expect: a stable picture in RGB (not composite), colours in their places. Record: a photo and the TV input mode.
- [ ] `needs-hardware` **P2, the sound of the Pi2SCART.** Pi 3 and Pi 4, the jack cable of the board. Do: move in the menu. Expect: the menu sound on the TV. Record: the sound device in the start log.
- [ ] `needs-hardware` **R1, RGB-Pi on a SCART TV.** Do and Expect as P1. Record: a photo.
- [ ] `needs-hardware` **R2, the sound of the RGB-Pi.** Pi 3 and Pi 4. Do: move in the menu. Expect: the menu sound on the TV, from GPIO 18 and 19. Record: on a Pi 4, whether the jack is silent.
- [ ] `needs-hardware` **D1, the RGB Dual found with auto.** Do: start with `auto` and open the Video output row. Expect: the picture on HDMI, the mark "(found, untested)" on the RGB-Dual entries and the notice "This Pi has a Recalbox RGB Dual. To use it, choose RGB-Dual in Video output."; the three other boards disabled with "This Pi has a Recalbox RGB Dual. Choose RGB-Dual." Record: a photo of the row.
- [ ] `needs-hardware` **D2, the RGB Dual at 15 kHz.** SCART, with the 31 kHz switch off. Do: choose "RGB-Dual 15 kHz" and open a game. Expect: as P1, and on a Pi 3 and 4 the sound on GPIO 18 and 19. Record: a photo.
- [ ] `needs-hardware` **D3, the RGB Dual at 31 kHz.** VGA, with the 31 kHz switch on. Do: choose "RGB-Dual 31 kHz". Expect: as V2, and on a Pi 3 and 4 the sound on the jack. Record: the monitor's display.

**Sound line:**

- [ ] `needs-hardware` **S1, a board on a Pi 5 with USB sound.** Pi 5, any board, a USB sound adapter. Do: move in the menu. Expect: the menu sound from the adapter. Record: the sound device in the start log.

**Interlace lines, on the Pi 3 and the Pi 4 with one board of the 15 kHz class:**

- [ ] `needs-hardware` **I1, 480i and 576i on a 15 kHz tube.** Do: set the Interlace row to On. Start a game that draws 480 lines (an NTSC PlayStation game at its high-resolution screen, such as a 640x480 menu), then a game that draws more than 288 lines on PAL (a PAL PlayStation game at its high-resolution screen), and run `neptronctl output` in each. Look at small text and thin horizontal lines from 30 cm, still and while they move up or down. Expect: the mode in the JSON line is interlaced, with the line and field rates of the table of spec 8.5 within 1 Hz and 0.01 Hz; text and thin lines are steady, with no vertical jump. Two fields in the wrong order show as jagged, doubled edges on text and as edges that comb when the picture moves: report it. Record: the TV, its standard, the games, a photo of the text and the JSON lines.
- [ ] `needs-hardware` **I2, the way back from interlace.** Do: with interlace on, go to the menu and run `neptronctl output`; then set the Interlace row to Off and open the same game. Expect: the menu mode is progressive (no `interlace` in the mode), and the game gets a progressive mode with no restart. Record: the JSON lines.
- [ ] `needs-hardware` **I3, 480i through a scaler.** Only if a scaler or a line doubler is at hand. Do: the I1 picture through it. Expect: recorded only, not a pass condition. Record: the stair as seen.

## The grid pattern (T157)

The checks of the grid pattern (`crates/neptron-ui/src/screens/pattern.rs`) that only a real screen can prove. The goldens and the unit tests prove the pixels; a tube shows the shape and the overscan.

- [ ] `needs-hardware` **The grid pattern on a 15 kHz CRT.** PC with a 15 kHz display (section 4) or a Pi 3 on composite (section 6), at 0 degrees and, if the tube can turn, at 90 degrees.
  - Do: Settings, Display, Grid pattern. Set the geometry of the tube with its own controls until the large circle is round. Measure with a ruler the width and the height of the large circle and of each small circle.
  - Expect: the large circle is round: its width and its height differ by 2 % or less when the tube shows the canvas at 4:3. The four small circles are round and the same size. The grid is dim but visible on every cell. The plate shows `NEPTRON`, the mode on screen as the Display page shows it (for example `320x240p 60.00 Hz`) and the line rate (for example `15.73 kHz`), and the monitor's display, if it has one, gives the same line rate within 0.1 kHz. The cyan dashed frame (5 %) and the amber frame (10 %) are visible or not as the overscan of the tube decides.
  - Record: a photo of the pattern; the width and the height of the large circle; which of the white border, the cyan frame and the amber frame are visible on each side.
- [ ] `needs-hardware` **The grid pattern on a 31 kHz CRT.** PC i3-6100T with the VGA CRT (section 1), `pc_31_120`.
  - Do and Expect: as on a 15 kHz CRT, with the line rate of the mode (about `31.47 kHz`).
  - Record: as on a 15 kHz CRT.

## The test of a controller (T163)

The checks of the test screen (`apps/neptron/src/shell/pad_test.rs`, `apps/neptron/src/pad_test_view.rs`) that only a real controller can prove. The app tests prove the rules with scripted pads; a real pad and a real encoder show the raw numbers and the noise.

- [ ] `needs-hardware` **A real gamepad lights each place.** Any SDL3 gamepad with two sticks and analog triggers.
  - Do: `Settings > Input > Player 1 > Test controller`. Press each button, each D-pad direction, each trigger slowly, and move each stick to each edge.
  - Expect: the kind is `Gamepad`. Each press lights the part of its letter. The `Last:` line names the standard input (`South button = B, bottom button`). The trigger bar grows with the travel. The dot of each stick follows the stick, and the percent under the box reaches about 100 at each edge. The A, B and D-pad of the pad do not move the menu.
  - Record: the pad model, and any part that lights the wrong letter.
- [ ] `needs-hardware` **An arcade stick on a generic encoder shows its raw names.** A stick on a generic USB encoder (for example a zero delay board), with no SDL3 gamepad mapping.
  - Do: open the test of the stick. Press each button and move the lever in each direction.
  - Expect: the kind is `8-button stick` (or `6-button stick` for an encoder with 6 to 9 buttons). Each button lights its place, and the `Last:` line gives its raw name and place (`Button 0 = Y, top row 1`). A button with no letter shows `Button 13 = not set` (buttons 0 to 11 have a letter). The `Lever:` line names the hat or the axes of the lever. The counts of the encoder give the kind: record them, because the thresholds of the kinds need a check on the bench.
  - Record: the encoder, its button, hat and axis counts, the kind shown, and a photo of the screen.
- [ ] `needs-hardware` **A worn stick gets the drift note.** A gamepad whose stick does not come back to the centre.
  - Do: open the test, move the worn stick, release it, and touch nothing for 3 s.
  - Expect: when the stick rests past the dead zone, its box and its numbers turn to the warning colour, and the note says `Left stick X drifts: N %.` A stick that comes back inside the dead zone gets no note.
  - Record: the pad and the percent shown.
- [ ] `needs-hardware` **A and B leave the test.** Any pad.
  - Do: open the test with the pad. Hold A alone for 2 s, then A and B together.
  - Expect: A alone does not leave. A and B leave after 1 s. The release of A and B does nothing in the menu, and the next press of A on the page opens the test again. A stick held to one side at the leave does not move the menu until it comes back to the centre. With no input for 30 s the test leaves by itself, and the hint band counts down.
  - Record: pass or fail.

## The mapping of a controller (T164)

The checks of the mapping (`apps/neptron/src/shell/mapping.rs`, `docs/spec/controls.md`, sections 5 and 6) that only real controllers can prove. The app tests run the whole flow with scripted pads.

- [ ] `needs-hardware` **Two identical sticks are mapped one time.** Two arcade sticks on the same generic encoder, on a 15 kHz CRT at 240 lines.
  - Do: plug both in the game list. Choose `Set up`, take the proposed kind, and press each place as the drawing shows. Press A on `Keep`. Use the second stick in the menus and in a game.
  - Expect: one notice for both. The lit target is easy to see from the couch, and no text is cut. The lever takes 2 steps on a hat or on axes, 4 on buttons. Both sticks have the map at once and after a restart.
  - Record: the encoder, its counts, the kind proposed, the number of steps, and a photo of a step.
- [ ] `needs-hardware` **A 6-button pad.** A Mega Drive or Saturn style USB pad.
  - Do: open its page, set `Kind` to `6-button pad`, and look at the drawing. Then `Map buttons`, and skip the shoulders if the pad has none.
  - Expect: the change of the kind changes no button. The places are the places of the pad. The skipped shoulders show as outlines.
  - Record: the pad, the kind proposed, and any place with a wrong name.
- [ ] `needs-hardware` **A dance mat or an adapter as `Other`.**
  - Do: set `Kind` to `Other` and map it by letter. Press one input for two letters.
  - Expect: the second press of the input is not taken, and the note names its letter. The map is kept when the directions, A and B have an input, and the menus work with it.
  - Record: the device, its counts and its map.
- [ ] `needs-hardware` **The printed labels of known pads.** An Xbox pad, a PlayStation pad and a Nintendo style pad, each with an SDL3 mapping.
  - Do: open the page of each pad and its test. Press the four face buttons.
  - Expect: the row and the `Last:` line name the print where it is not the letter (`Marked A` for B on an Xbox pad, `Marked Cross` on a PlayStation pad), and no wrong print anywhere. A clone with a wrong print is a fault of the SDL3 type: record it.
  - Record: each pad, its USB id and the four prints shown.
- [ ] `needs-hardware` **One changed button of a known pad.** An Xbox or DualShock pad with analog triggers.
  - Do: on its page change X to another button, answer `Swap`, and choose `Keep`. Play a game that uses every button, the sticks and the triggers.
  - Expect: only the two buttons changed. The sticks, the D-pad and the travel of the triggers work as before. `Reset layout` brings the built-in layout back.
  - Record: the pad, and the raw input of each row before and after.
- [ ] `needs-hardware` **A known fight stick has its kind.** A stick with an SDL3 mapping (the list has the Mad Catz `0738:8838`).
  - Do: plug it and open its page.
  - Expect: no notice. The kind is `8-button stick`, and the drawing lights each button at its place.
  - Record: the stick, its name, its USB id (for an entry of `data/input/controllers.toml`), and the kind shown.

### The buttons of each system (T165)

- [ ] `needs-hardware` **Capcom on an 8-button stick.** Street Fighter III: 3rd Strike, with a stick of the kind `8-button stick`.
  - Do: start the game with no change of its settings. Press the six buttons of the first three columns, then the fourth column.
  - Expect: Weak, Medium and Strong Punch on the top row, the kicks under them. No question and no notice at the start. The picture of `Controls`, `Layout` shows the same places.
  - Record: the stick, and what the fourth column does.
- [ ] `needs-hardware` **Neo Geo on an 8-button stick.** The King of Fighters '98.
  - Do: press the bottom row from left to right. Then choose `Box` and `None` in `Controls`, `Layout`, and press again. Keep one choice for the system.
  - Expect: A, B, C, D in a row on the bottom. Each choice acts at the resume. The next Neo Geo game has the kept choice.
  - Record: what the four buttons of the top row do. The macros of FinalBurn Neo there are not checked.
- [ ] `needs-hardware` **A Mega Drive game with 6 buttons on an 8-button stick.**
  - Do: press the first three columns in the game.
  - Expect: X, Y, Z on the top row and A, B, C on the bottom row.
  - Record: the game, and whether it sees a 6-button pad.
- [ ] `needs-hardware` **The six buttons of Naomi and Atomiswave.** A fighting game with six buttons, with a stick that has L2 and R2 and with one that has none.
  - Do: start with no change, and read the letters on the picture of `None`. Then choose `Arcade panel` and press each button.
  - Expect: `None` is in use at the start. The layout puts 1 2 3 over 4 5 6. `None` has button 5 on R and button 6 on L (`docs/spec/dreamcast.md`, section 6). On a stick with no L2 and R2, a press of L or R also presses button 8 or 7 of the game, with both choices.
  - Record: the letter of each button in the picture of `None`, for `data/input/layouts.toml`, and any effect of buttons 7 and 8 in the game.
- [ ] `needs-hardware` **The quick menu with a layout.** Any game of the list above.
  - Do: hold Select and Start, and use Accept and Back in the menu.
  - Expect: the quick menu opens, and Accept and Back are the same buttons as in the game list.
  - Record: the stick and the layout.

### The controls of a game (T166)

- [ ] `needs-hardware` **Change the button of an action at each level.** A game with named actions on the CRT, with a stick or a pad.
  - Do: in `Controls`, give one action the button of another and answer `Swap`. Resume, answer `This game`, and press both buttons in the game. Do the same with a different action for `System` and for `All games`, then start another game of the system and a game of another system.
  - Expect: the change acts at the resume. The rows show `Game`, `System` and `All`. Each other game has only the changes of its levels. The texts are easy to read at 240 lines.
  - Record: the controller, the games, and each button that does not do what its row says.
- [ ] `needs-hardware` **A change for all games in a system with another layout.** An 8-button stick, a Capcom game and a Neo Geo game.
  - Do: swap two actions in the Capcom game and answer `All games`. Start the Neo Geo game, open `Controls`, and press each button in the game. Swap two other actions there and answer `All games`. Go back to the Capcom game and look at its rows. Then, in the Neo Geo game, press X on the row of one of the two letters of the first swap.
  - Expect: the change is on the same letters, which can be other places in the Neo Geo game. The rows show the buttons as they act. The second swap changes no other letter in the Capcom game. X takes the whole first swap back, in the Capcom game too.
  - Record: the two actions, the places that changed in the Neo Geo game, and whether that surprises.
- [ ] `needs-hardware` **Reset at each level.** The same game.
  - Do: press X on a changed action. Then use `Reset this game`, the reset of the system and `Reset all games`.
  - Expect: X brings both actions of a swap back. Each reset removes only its level, and then its row says `Nothing to reset`.
  - Record: the levels that stay after each reset.
- [ ] `needs-hardware` **An action with no button, and the menus.** The same game, with the buttons of A and B swapped.
  - Do: hold a button in the prompt until it closes. Then open the quick menu with Select and Start, and use Accept and Back.
  - Expect: the row shows `none`, and the action has no button in the game. The quick menu opens, and Accept and Back are the same buttons as in the game list.
  - Record: whether the hold is easy to find.
