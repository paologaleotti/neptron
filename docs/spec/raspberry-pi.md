# Raspberry Pi image and composite video

This spec describes the Raspberry Pi image of NEPTRON and its composite video output: the boards, what the composite encoder of the kernel gives, how a fixed broadcast standard fits the ODREN video model, how sharp a composite picture can be, how the SD card image is built, and how it is verified (OP-096). Everything in it is built; the bench session (P09) is left (section 7).

## The owner's decisions

- Composite is the default output of the Pi image: NTSC at 60 Hz. The user can change the standard to PAL at 50 Hz, PAL at 60 Hz and every other combination that the hardware gives.
- The picture must be as sharp as composite allows and must work perfectly. A soft image is part of the charm of composite, but the result must be better than RetroPie, which "looked pretty OK".
- The test is a 15 kHz tube on composite.
- The first image targets the Raspberry Pi 3 B and 3 B+. The checklist names a 3 B+; the measurements of 2026-11-14 come from a Pi 3 B. The Zero 2 W is in the same image only if it costs nothing extra; it is not a goal.
- HDMI is in the first image, as a flat panel through the existing panel path.
- The GPIO DACs (VGA666, RGB-Pi, Pi2SCART) are not in the first image. They stay an open point, or the user edits a configuration file on the SD card before the boot.

## How to read the marks

Every technical statement carries one mark:

- **VERIFIED**: read in the named source, at the named version, on 2026-11-13. A statement about the code of the kernel is about the source text. It is not a hardware result.
- **UNVERIFIED**: from a secondary source, from reasoning, or not yet seen on a Pi. Each one is a line of the hardware checklist or an item of a build task.
- **COMPUTED**: arithmetic on verified values. The task that writes the code proves it with a test.

The kernel versions named below are these:

| Name | Version | Where it comes from |
| --- | --- | --- |
| Mainline 6.18 | `torvalds/linux` tag `v6.18` | kernel.org tree |
| Pi fork 6.12 | `raspberrypi/linux` commit `21b41014`, Linux 6.12.61 | The kernel that Buildroot 2026.08.1 pins for every Pi defconfig (VERIFIED: `configs/raspberrypi3_64_defconfig` in `/opt/buildroot` of the dev image, and the `Makefile` of that commit) |
| Pi fork 6.18 | `raspberrypi/linux` branch `rpi-6.18.y`, Linux 6.18.62 on 2026-11-13 | The default branch of the Pi fork (VERIFIED: GitHub repository metadata and the branch `Makefile`) |

The file `drivers/gpu/drm/vc4/vc4_vec.c` is the same in the Pi fork 6.12 and the Pi fork 6.18, except one line of the platform driver structure (VERIFIED: `diff` of the two files).

## Summary

1. One 64-bit image, `rpi-arm64`, for the Pi 3 B and 3 B+. It holds the Zero 2 W files too, untested. Section 10 is the design of the Pi 4 and Pi 5 in the same image (task S09).
2. The kernel is the Raspberry Pi fork, branch `rpi-6.18.y`, at the pinned commit `ea17ae02ca28`. The definition already decides this tree (`15-decisions-and-open-points.md`). No 15 kHz patch is in the Pi kernel.
3. Composite is a new kind of monitor profile: a TV standard. `MonitorKind::Tv { standard }` holds one of ten standards. Each standard has a fixed table of two modes: 240p and 480i for the 525-line standards, 288p and 576i for the 625-line standards. Switchres is not used for it.
4. The validator accepts a mode on a TV profile only when it is one of the two modes of the table, field for field, and when it also passes the 15 kHz hard rails. `ValidatedMode` carries the standard. The KMS backend sets the connector property `TV mode` in the same atomic commit as the mode.
5. A change of standard is a change of the monitor. The guard puts it under confirm-or-revert with the 15 s timed revert (`CONFIRM_WINDOW_NS`), keeps it as last known good, and the blind recovery goes back to NTSC.
6. The policy has a small planner for a TV profile: progressive 240p or 288p for every game up to 240 or 288 lines (centred with black lines, or with the existing crop of at most 8 lines per edge), interlaced 480i or 576i for taller games, and the filtered fit last. The game runs at the encoder's field rate, and the audio run rate is the field rate that the driver reads back. A difference up to 10000 ppm (1 %) gives no alert; a larger one shows the speed alert.
7. Horizontally every mode has 720 samples at 13.5 MHz. The game gets the width of its display aspect (640 samples for a 256-wide or 320-wide console), snapped to a whole or half factor of its width when one is within 3 %, with nearest at a whole factor and the existing sharp bilinear filter otherwise. No line is ever scaled vertically.
8. The settings are `display.tv` (the standard, default NTSC) and `display.tv_width` (`aspect`, `integer`, `fill`). Monochrome (colour burst off) is one of the standards: it gives the sharpest luma.
9. The output rule: an HDMI display that answers wins; with none, the composite connector is used; a named output wins over both. The choice itself is in `docs/spec/video-output.md`. The first run of a boot chooses the output, and every relaunch of that boot keeps it (`run/output`). On a Pi 3 the two outputs share one pixel valve, so only one is driven at a time.
10. The SD card has the PC layout: FAT32 boot (firmware, kernel, `config.txt`, `neptron.toml`), EROFS root, ext4 state, and the exFAT share that the first boot makes as `mmcblk0p4` with the same storage script.
11. CI builds the image without a QEMU boot and uploads it. The aarch64 QEMU image keeps testing the frontend. The hardware checklist holds the checks of the board.

## 1. Boards

### Facts per board

| Board | SoC, CPU, GPU | 64-bit | KMS display driver | Composite connector | Composite turned on by | HDMI and composite at once |
| --- | --- | --- | --- | --- | --- | --- |
| Pi 3 B, 3 B+ | BCM2837, Cortex-A53, VideoCore IV | Yes, `bcm2711_defconfig` and `kernel8.img` (VERIFIED: [Pi kernel docs](https://www.raspberrypi.com/documentation/computers/linux_kernel.html)) | `vc4` (HVS, pixel valves, VEC) | 3.5 mm 4-pole AV jack (VERIFIED: [`config_txt/video.adoc`](https://github.com/raspberrypi/documentation/blob/master/documentation/asciidoc/computers/config_txt/video.adoc), "All other models") | `dtoverlay=vc4-kms-v3d,composite` (VERIFIED: same file, and the overlay README of the Pi fork 6.12). `enable_tvout` defaults to 1 on these boards (VERIFIED: same file) | No. Both connectors exist, but HDMI and the VEC share pixel valve 2 (VERIFIED: `bcm2835_pv2_data` in `vc4_crtc.c`, Pi fork 6.12). One of the two is driven at a time |
| Zero 2 W | BCM2710A1, Cortex-A53, VideoCore IV | Yes, the same kernel | `vc4` | Test pads on the underside (VERIFIED: `config_txt/video.adoc`) | `enable_tvout=1`, which turns HDMI off (VERIFIED: same file, "Zero models") | No |
| Pi 4 B | BCM2711, Cortex-A72, VideoCore VI | Yes, `kernel8.img` | `vc4` for display, `v3d` for 3D | 3.5 mm AV jack | `enable_tvout=1`, which turns HDMI off (VERIFIED: same file). The overlay parameter `composite` "Disables all other outputs on a Pi 4" (VERIFIED: overlay README, Pi fork 6.12) | No |
| Pi 5 | BCM2712 with RP1, Cortex-A76, VideoCore VII | Yes; the firmware loads `kernel_2712.img` and falls back to `kernel8.img` (VERIFIED: Pi kernel docs) | `vc4` for HDMI, `v3d` for 3D, `drm-rp1-vec` for composite | `J7` pad next to the HDMI socket (VERIFIED: `config_txt/video.adoc`) | `dtoverlay=vc4-kms-v3d-pi5,composite`, which only sets the RP1 VEC node to `okay` (VERIFIED: section 10.4) | Yes: the Pi docs say that composite turns HDMI off "for all models except Raspberry Pi 5" (VERIFIED: [`configuration/audio-display.adoc`](https://github.com/raspberrypi/documentation/blob/master/documentation/asciidoc/computers/configuration/audio-display.adoc)) |

**The jack.** The Pi 3 jack is a 4-pole (TRRS) jack. The common pinout is: tip left audio, first ring right audio, second ring ground, sleeve composite video (UNVERIFIED: two vendor pages, [pinouts.ru](https://pinouts.ru/HeadsetsHeadphones/Raspberry_pi_composite_vi.shtml) and the [Pi Hut cable](https://thepihut.com/products/adafruit-a-v-and-rca-composite-video-audio-cable-for-raspberry-pi); the Pi documentation does not give the pinout). Camcorder and other TRRS-to-RCA cables put ground or video on other rings, so the yellow plug of such a cable often carries no video. Use a cable sold for the Raspberry Pi, or check the sleeve with a meter.

**The kernel driver of the VEC.** The VEC is a part of `vc4` on the Pi 3, Zero 2 W and Pi 4 (VERIFIED: `vc4_vec.c` has a BCM2835 and a BCM2711 variant, mainline 6.18). The Pi 5 has a different encoder in RP1, with its own driver `drivers/gpu/drm/rp1/rp1-vec` that exists only in the Pi fork (VERIFIED: Pi fork 6.18). That driver accepts pixel clocks from 6.75 MHz to 21.6 MHz and any mode whose frame time fits the 525-line or 625-line system (VERIFIED: `rp1vec_mode_valid` in `rp1_vec.c`, Pi fork 6.18). But the line and field timing on the wire come from fixed hardware tables in the driver: the pixel clock only selects the sample rate, 108 MHz divided by a whole number. So the Pi 5 encoder is a fixed-table encoder too, and the four modes below pass it (section 10.4).

### Recommendation

| Board | First image | Why |
| --- | --- | --- |
| Pi 3 B, 3 B+ | Yes, tested on a Pi 3 B | The owner's board. Composite needs no reboot and no firmware switch. HDMI and composite live on one card with no change to `config.txt`. vc4 GLES 2 and its limits are already in the hardware checklist |
| Zero 2 W | Files in the image, not tested, no checklist | Same SoC family and the same kernel and `vc4` driver. The cost is one device tree file and a `[pi02]` section in `config.txt` with `enable_tvout=1`. But it has no Ethernet (the network share needs a USB adapter or Wi-Fi), its composite is on test pads, it has 512 MB, and its audio needs HDMI, USB or a GPIO remap (see "Audio"). It is never a target until someone tests it |
| Pi 4 | Next image step | Same `vc4` VEC and the same fixed table. It needs the "write `enable_tvout=1` and reboot once" path of the definition, `start4.elf`, and `v3d` in Mesa |
| Pi 5 | After the Pi 4 | A different encoder and driver (RP1), a pad instead of a jack, and a variable pixel clock that needs its own policy work |

One 64-bit image serves all four boards in the end: the kernel `bcm2711_defconfig` runs on the Pi 3, 3 B+, Zero 2 W, 4 and 5 (VERIFIED: Pi kernel docs), and the firmware picks the device tree by model. The Cortex-A53 userland of the definition runs on all of them.

## 2. The composite encoder in the kernel

### Mainline against the Pi fork

| Feature | Mainline 6.18 | Pi fork 6.18 | Source |
| --- | --- | --- | --- |
| Connector type and name | `DRM_MODE_CONNECTOR_Composite`, `Composite-1` | The same | VERIFIED: `vc4_vec_connector_init`; the name `Composite-1` in [`audio-display.adoc`](https://github.com/raspberrypi/documentation/blob/master/documentation/asciidoc/computers/configuration/audio-display.adoc) |
| Hot plug detection | Always `unknown` | The same | VERIFIED: `vc4_vec_connector_detect` returns `connector_status_unknown` |
| Listed modes | 480i and 576i from `drm_connector_helper_tv_get_modes` | The same, plus `720x240` and `720x288` progressive | VERIFIED: `vc4_vec_connector_get_modes`, Pi fork only |
| Progressive scan | Yes, since v6.3 (commit `71c541ebe82b`, "drm/vc4: vec: Support progressive modes"); a mode without the interlace flag sets `VEC_CONFIG2_PROG_SCAN` | The same | VERIFIED: v6.2 has no `PROG_SCAN` use in the encoder, v6.3 has it |
| Generic `TV mode` property | Yes, since v6.3 (commit `91112a6fc12c`) | The same | VERIFIED: v6.3 source |
| PAL-60 | Yes, since v6.3 | The same | VERIFIED |
| `Mono` (burst and chroma off) | Yes, in v6.12 (commit `53c5da8573ba`); v6.10 has none | The same | VERIFIED: v6.10 and v6.12 sources |
| Margin properties | Attached in v6.12 (commit `fbe675b3696e`) | The same | VERIFIED |
| Default standard from the command line | `tv_mode=` of `video=` only | Also `vc4.tv_norm=`, and PAL when the `video=` mode looks like PAL | VERIFIED: `vc4_vec_get_default_mode`, Pi fork only |

**Which tree.** The project uses the Pi fork, branch `rpi-6.18.y`, pinned to a commit. Reasons:

- The definition decides it (`15-decisions-and-open-points.md`, "Kernel").
- Mainline has `vc4` and the VEC, but the Pi boards need more of the fork: the firmware overlays (`vc4-kms-v3d`) are written against the fork's device trees, the analog audio driver of the jack is in the fork, and the RP1 drivers of the Pi 5 are only in the fork.
- 6.18 is the line of the PC kernel (6.18.63). One line keeps the kernel headers, the DRM uAPI and the known behaviour the same on both images.
- Buildroot 2026.08.1 pins the Pi fork 6.12.61 in its own Pi defconfigs. NEPTRON does not use that pin. Nothing that this spec needs from the VEC differs between 6.12 and 6.18.

The progressive modes do not depend on the fork's listed `720x240` and `720x288`: NEPTRON commits its own mode blob, and the encoder's atomic check is the same in both trees.

### The TV standards

The encoder has one table of standards. Each row is a value of the generic `TV mode` property and a horizontal total. The horizontal total selects the line system: 858 is the 525-line system, 864 is the 625-line system (VERIFIED: `vc4_vec_tv_modes` and `vc4_vec_tv_mode_lookup`, mainline 6.18).

| NEPTRON name | `TV mode` value | Lines | Encoder standard and subcarrier | Notes |
| --- | --- | --- | --- | --- |
| `ntsc` | `NTSC` | 525 | NTSC, pedestal on (`VEC_CONFIG0_PDEN`) | 7.5 IRE setup, the US standard |
| `ntsc_j` | `NTSC-J` | 525 | NTSC, no pedestal | 0 IRE setup, the Japanese standard |
| `ntsc_443` | `NTSC-443` | 525 | NTSC with a custom 4.43 MHz subcarrier | For PAL sets and VCRs that decode NTSC 4.43 |
| `pal_60` | `PAL` | 525 | PAL-M timing with a custom 4.43 MHz subcarrier | The row is marked `/* PAL-60 */` in the source |
| `pal_m` | `PAL-M` | 525 | PAL-M (Brazil) | |
| `pal` | `PAL` | 625 | PAL B, D, G, H, I | |
| `pal_n` | `PAL-N` | 625 | PAL-N (Argentina, Uruguay, Paraguay) | |
| `secam` | `SECAM` | 625 | SECAM | |
| `mono_60` | `Mono` | 525 | PAL-M timing, burst and chroma off | Black and white |
| `mono_50` | `Mono` | 625 | PAL timing, burst and chroma off | Black and white |

All rows are VERIFIED in `vc4_vec.c`, mainline 6.18. No other combination exists: there is no 625-line NTSC and no 525-line SECAM row, and `vc4_vec_tv_mode_lookup` refuses any other pair (`-EINVAL`). PAL-60 is the generic value `PAL` with a 525-line mode: the property alone does not tell PAL from PAL-60. The kernel names of the property values are `NTSC`, `NTSC-443`, `NTSC-J`, `PAL`, `PAL-M`, `PAL-N`, `SECAM` and `Mono`, and the property is named `TV mode` (VERIFIED: `drm_tv_mode_enum_list` and `drm_mode_create_tv_properties` in `drm_connector.c`, mainline 6.18; the [DRM documentation of analog TV properties](https://docs.kernel.org/gpu/drm-kms.html#analog-tv-connector-properties)).

### What a mode must be

The encoder's atomic check (`vc4_vec_encoder_atomic_check`, VERIFIED, mainline 6.18):

| Rule | 525 lines (`htotal` 858) | 625 lines (`htotal` 864) |
| --- | --- | --- |
| Horizontal total | Exactly 858 | Exactly 864 |
| Active width | A multiple of 4 | A multiple of 4 |
| Horizontal sync | Not empty | Not empty |
| Vertical total per field (`crtc_vtotal`) | At most 262 | At most 312 |
| Active lines per field | 1 to 253 | 1 to 305 |
| Vertical sync | Exactly 3 lines, after at least 1 line of front porch | The same |
| Lines after the sync | At least 4 | At least 2 |

- **The pixel clock is fixed.** The check does not read the clock. The enable path sets the VEC clock to 108 MHz, 8 times 13.5 MHz (VERIFIED: `clk_set_rate(vec->clock, 108000000)` in `vc4_vec_encoder_enable`). Every listed mode is 13 500 kHz. So the line rate is 15 734.266 Hz on 525 lines and 15 625 Hz on 625 lines (COMPUTED). A mode with another clock passes the check, but the pixel valve then reads at a rate that the encoder does not use (UNVERIFIED: what the TV gets). NEPTRON sends 13 500 kHz only, a whole number of kHz (ADR 0009 holds).
- **Custom modes.** Any mode that passes the check is accepted, also one that is not listed (VERIFIED: the check is the only gate). So the active width and lines can vary inside the total. What the encoder makes of an active width other than 720 is not documented: `VEC_CONFIG3_HORIZ_LEN_STD` is set for every mode (VERIFIED), which suggests a standard horizontal timing (UNVERIFIED). NEPTRON uses only the four modes of its table, with 720 active samples.
- **Interlace.** An interlaced mode is accepted. For it, `crtc_vtotal` is the field total (262 for 525 lines), so 480i passes the same row as 240p (VERIFIED: the check uses the `crtc_` values, which DRM halves for interlace).
- **The highest progressive line count** is 262 lines per field at 525 and 312 at 625. So the progressive rates are fixed too: 60.054 Hz and 50.080 Hz (COMPUTED). A 263-line field, which would give 59.826 Hz, is refused.

### The four modes NEPTRON uses

| Mode | Timing (clock in kHz; h: active, sync start, sync end, total; v: the same) | Field rate | Source of the values |
| --- | --- | --- | --- |
| 525, 240p | 13 500; 720 734 798 858; 240 243 246 262 | 60.054 Hz (13 500 000 / 224 796) | VERIFIED: `drm_mode_240p` of the Pi fork 6.18 |
| 625, 288p | 13 500; 720 740 804 864; 288 290 293 312 | 50.080 Hz (13 500 000 / 269 568) | VERIFIED: `drm_mode_288p` of the Pi fork 6.18 |
| 525, 480i | 13 500; 720 736 ... 858; 480 ... 525, interlaced | 59.940 Hz | VERIFIED in part: `drm_test_modes_analog_tv_ntsc_480i` in `drivers/gpu/drm/tests/drm_modes_test.c` (mainline 6.18) checks 720, 736, 858, 480, 525. The rest comes from `drm_analog_tv_mode()` |
| 625, 576i | 13 500; 720 732 ... 864; 576 ... 625, interlaced | 50.000 Hz | VERIFIED in part: `drm_test_modes_analog_tv_pal_576i`, the same way |

The task that writes the table takes the full 480i and 576i values from `drm_analog_tv_mode()` of the pinned kernel, and checks them against the mode list that `modetest` prints on the Pi (UNVERIFIED until then). The rates are COMPUTED from the totals. Each of the four modes lies inside the 15 kHz hard rails of `neptron-safety` by these numbers: horizontal sync 4.74 us, horizontal back porch 4.44 us (the rail is 90 % of 4.7 us, 4.23 us), vertical sync 3 lines (191 us at 525, 192 us at 625), vertical back porch 16 or 19 lines (COMPUTED; the task's test proves it).

### How a standard change applies

- The standard is a connector property. A change of it alone sets `mode_changed` on the CRTC (VERIFIED: `drm_atomic_helper_connector_tv_check`, mainline 6.18), so it is a full modeset: the commit needs `DRM_MODE_ATOMIC_ALLOW_MODESET`, and the picture goes off for a moment.
- No reboot is needed on the Pi 3. A reboot is needed only to turn the VEC itself on or off on the boards where the firmware does that (`enable_tvout` on the Zero 2 W and the Pi 4).
- A change of a margin property sets `connectors_changed` (VERIFIED: the same helper).

### Margins and overscan

- `drm_connector_attach_tv_margin_properties` adds `left margin`, `right margin`, `top margin` and `bottom margin`, each 0 to 100 (VERIFIED: `drm_mode_create_tv_margin_properties`, mainline 6.18). In `vc4` the margins shrink the plane in the HVS scaler (UNVERIFIED: read in `vc4_plane.c` is still to do). A scaled plane resamples the lines, which breaks one game line per scan line. NEPTRON sets every margin to 0 in each modeset and does any overscan work in its own placement.
- The encoder has no overscan setting of its own. The 720 samples are wider than the visible line of a TV: about 704 samples hold the 4:3 picture in the ITU-R BT.601 practice (UNVERIFIED for a given TV).

### What the encoder does not offer

- No luma notch or chroma filter control. The register fields `YCDELAY`, `CYDELAY`, `PBPR_FIL` and `CBURST_GAIN` are defined in the driver, but no table row uses them (VERIFIED: mainline 6.18). A kernel patch could expose them; this spec does not ask for one.
- No brightness, contrast, saturation or hue: the driver attaches none of the generic TV properties for them (VERIFIED: only `TV mode`, the legacy `mode` and the margins are attached).
- The colour subcarrier phase is fixed at `0x28` (VERIFIED: `VEC_SCHPH`).

### Known defects and risks

- A composite connector never reports a display (`unknown`), so nothing can detect a TV. The output rule below handles it.
- On the Pi 3 the VEC and HDMI share pixel valve 2 (VERIFIED). A commit that drives both fails its test-only step; NEPTRON drives one connector only.
- The page flip events of an interlaced mode on `vc4` (one per field or one per frame) are not known (UNVERIFIED; OP-030). The matrix entry says `flip_per_field = false`, and the session reads it to count missed fields in an interlaced mode (`crates/neptron-session/src/session/frame.rs`). This touches 480i and 576i only, not 240p and 288p.
- The firmware drives composite with its own standard before Linux starts (`enable_tvout` defaults to 1 on the Pi 3). That is harmless: it is a broadcast standard (UNVERIFIED: what it shows with `disable_splash=1`).

## 3. A TV standard in the NEPTRON video model

### The problem

ODREN asks Switchres for a modeline from the ranges of a monitor profile, with a free pixel clock in whole kHz (ADR 0009). The composite encoder has a fixed clock, a fixed horizontal total, and two line totals per standard. Switchres cannot calculate for it: a CRT profile on `pi_vc4_composite` gets no mode (OP-047; `crates/neptron-modeline/tests/golden/policy_gpus.toml`).

### Design

ADR 0012 records the design. A TV is a **monitor kind**, not an output kind. `OutputKind` (ADR 0010) picks the GPU limits, and composite keeps `Analog`. The set of modes a display accepts is the business of the monitor profile, and the guard and the last known good already work on the monitor. So a standard change rides on everything that exists.

**`neptron-types`**

- `TvStandard`: `Ntsc`, `NtscJ`, `Ntsc443`, `Pal60`, `PalM`, `Pal`, `PalN`, `Secam`, `Mono60`, `Mono50`. Methods: `lines()` (525 or 625), `kms_name()` (the `TV mode` value of the table above), `key()` (the settings value), `modes()` (the progressive and the interlaced `Modeline` of its line system).
- Four constants: `TV_525_240P`, `TV_525_480I`, `TV_625_288P`, `TV_625_576I`.
- `MonitorKind::Tv { standard: TvStandard }`, a third variant. In TOML it is `kind.tv.standard = "ntsc"`. The format is append-only: a new variant, no field renamed or removed.

**`neptron-safety`**

- `validate` has one arm: for `MonitorKind::Tv { standard }`, the mode must equal one of `standard.modes()` field for field (new rejection `NotATvMode { mode, standard }`), and must then pass `check_rails` as a second opinion. The GPU check (`check_gpu`) runs first as for every kind. This is stricter than the CRT path, never wider.
- `ValidatedMode` has a private field `tv: Option<TvStandard>` and the reader `tv_standard()`. `validate` sets it from the profile. So the standard that reaches the wire is the one that was validated with the mode, and nothing else can set it.

**`neptron-backend`**

- The `Display::set_mode` doc has one rule: for a mode with a TV standard, the backend sets the connector's standard in the same atomic commit. A backend refuses with `ModeRefused` and changes nothing in three cases: a standard and no `TV mode` property; a standard and no value of that name; no standard on a connector that has the `TV mode` property. The third case keeps the standard on the wire equal to the standard that was validated with the mode: the encoder would keep the standard that is on the connector. So on such a connector every mode, recovery and safe mode included, comes from a TV profile. A request whose mode and standard both equal what is on the wire changes nothing; a change of either one is a modeset.

**`neptron-kms`**

- At open, the backend reads the `TV mode` property of the chosen connector and the values of its enum. It decides nothing: `TvStandard::kms_name()` names the value, and the backend finds its number.
- `set_mode` adds the `TV mode` property, and each margin property set to 0, to the test-only and the real commit, with `ALLOW_MODESET`. It reads the property back after the commit. A connector with no `TV mode` property, or with no value of that name, gives `ModeRefused` for a mode with a standard. A connector with the `TV mode` property gives `ModeRefused` for a mode with no standard.
- `WireMode` holds the standard beside the mode, so a standard change alone commits.

**`neptron-testkit`**

- `FakeDisplay` records the standard of each `set_mode` and follows the same rule as KMS.

**`neptron-modeline`**

- `decide` dispatches a `MonitorKind::Tv` profile to `policy/tv.rs`. It does not call Switchres. It returns the same `Plan`, `Considered`, `Proposal`, `Placement`, `Timing` and `Notice` types, so `choose`, `switch_for`, the engine and the status block need no change for it.
- The rungs, in order:
  1. **Native progressive.** The game's lines fit the progressive mode (240 at 525, 288 at 625): the game is centred with black lines. One game line is one scan line.
  2. **Native progressive with the overscan crop.** The game has up to 16 lines more: the existing crop rule hides at most `OVERSCAN_CROP_MAX_LINES_PER_EDGE` (8) lines per edge.
  3. **Interlaced 1:1.** An interlaced game, or a game with more lines than rung 2 holds, up to 480 or 576 lines: the interlaced mode, centred.
  4. **Fitted.** The last resort, as on every profile: the game scaled into the progressive mode, with the notice `fitted`.
- **Refresh.** The only target is the mode's own rate. `exact_x2`, `force_50` and `force_60` are skipped with the reason "the TV standard fixes the rate" (`Plan::skipped`), as for a target no range covers.
- **Picture style.** `auto` and `native` both walk the rungs above. `2x`, `3x` and `4x` have no mode on a TV, and a TV has one rate for `speed`: the menus grey them with the reason ("Not possible with this screen and video output", "A TV has one rate"; `docs/spec/video-policy-cases.md`, section 8.7).
- **Width.** See "Sharpness". The field `PolicySettings::tv_width` (`aspect`, `integer`, `fill`) feeds it.
- **Speed notice.** On a TV profile the notice `game_mhz` and `shown_mhz` appears only when the game rate and the field rate differ by more than `TV_SPEED_SILENT_PPM` (10000 ppm, 1 %, OP-128). `TV_SPEED_SILENT_PPM` is `SPEED_ALERT_MIN_PPM`, the one alert threshold of every display class (`docs/spec/video-policy-cases.md`, section 9). Below it the game is called exact: the user cannot choose another rate. The bound is only the threshold of the alert: the game and its sound always run at the field rate (see "The audio rate").

**`neptron-video`**

- The engine needs no change for the rungs. `Monitor::Profile` holds the TV profile.
- On a TV the mode line of the video status names the standard first and leaves out the rung word: `NTSC 240p 15.73 kHz 60.054 Hz`, or `NTSC 4.43 480i 15.73 kHz 59.940 Hz` (`write_tv_mode` in `crates/neptron-video/src/status.rs`). The Display panel shows the short form `NTSC 240p 60.05 Hz`. The status uses `TV_SPEED_SILENT_PPM` for the `speed` result on a TV profile.
- The guard needs no change. A standard change is a new monitor: `propose` opens the prompt, `decline` or no press in `CONFIRM_WINDOW_NS` (15 s) reverts, `confirm` makes it the last known good.

**`neptron-platform` and `data/hardware/matrix.toml`**

- The entry `pi_vc4_composite` (13.5 MHz fixed, interlace, 720x576) has the quirk `tv_encoder`. The quirk drives only the composite fallback of the output rule and its shorter display wait (`tv_fallback` and `wait_max_ns` in `apps/neptron/src/display_wait.rs`). A composite connector of a GPU without the quirk (an old PC TV-out) is used only when named.
- The app detects a TV from the connector, not from the quirk: after the open, the KMS backend reads the `TV mode` property of the connector in use, and a connector with that property is a TV output (`is_tv` in `apps/neptron/src/display.rs`).

**`neptron-settings` and the app**

- `display.tv`: `auto` (the default, which is `ntsc`), `ntsc`, `ntsc_j`, `ntsc_443`, `pal_60`, `pal_m`, `pal`, `pal_n`, `secam`, `mono_60`, `mono_50`. Global level only, like `display.monitor`: the guard keeps the monitor of the boot for every game (`Guard::continue_boot`), so a per-game standard would revert at once.
- `display.tv_width`: `aspect` (default), `integer`, `fill`. System and game levels allowed: it changes only the placement.
- On a connector with the `TV mode` property, the app builds the monitor from `display.tv` with `TvStandard::profile()`: `MonitorProfile { id: "tv_<key>", kind: Tv { standard } }`, for example `tv_ntsc` (ADR 0012). The id carries the standard, because the guard record stores a monitor by its id. `display.monitor` has no effect there, and a value other than `auto` gives a notice that says so.
- The safe default of a TV output is `ntsc`, for the boot prompt and for the blind recovery (the definition's "safe default for the detected output").

### Choosing the mode for a game

| Game | Source | On NTSC (525) | On PAL (625) |
| --- | --- | --- | --- |
| NES | 256x240, 60.099 Hz | 240p, 240 of 240 lines, 60.054 Hz, silent (-749 ppm) | 288p, 240 of 288 lines centred, 50.080 Hz, speed alert (-16.7 %) |
| SNES | 256x224, 60.099 Hz | 240p, 224 lines centred (8 black lines above and below, as on the console), silent | 288p, speed alert |
| SNES, PAL game | 256x239, 50.007 Hz | 240p, 239 lines, 60.054 Hz, speed alert (+20.1 %) | 288p, 239 lines centred, silent (+1462 ppm) |
| Mega Drive | 320x224, 59.923 Hz | 240p, silent (+2199 ppm) | 288p, speed alert |
| Mega Drive, PAL game | 320x240, 49.701 Hz | 240p, speed alert | 288p, speed alert (+7628 ppm, 0.76 % fast). The alert shows; the sound is 13 cents high |
| PC Engine | 256x240, 59.826 Hz | 240p, silent (+3819 ppm) | 288p, speed alert |
| CPS1 | 384x224, 59.637 Hz | 240p, speed alert (+7000 ppm) | 288p, speed alert |
| Neo Geo | 320x224, 59.186 Hz | 240p, speed alert (+1.5 %) | 288p, speed alert |
| A 256-line board | 384x256, 55.018 Hz | 240p with 8 lines hidden per edge, speed alert | 288p, centred, speed alert |
| SNES interlaced high resolution | 512x448i, 60.099 Hz | 480i, 448 lines centred | 576i, speed alert |
| A 480i source | 640x480i, 59.940 Hz | 480i, exact | 576i, speed alert |

The ppm values are COMPUTED from the console rates in `crates/neptron-modeline/tests/golden/systems.toml` and the NES rates of the [nesdev cycle reference](https://www.nesdev.org/wiki/Cycle_reference_chart) (60.0988 Hz, 50.0070 Hz).

The column "On PAL (625)" is the picture of a game with the row "60 Hz games on a PAL TV" at "50 Hz". At "60 Hz" (the default), a 60 Hz game on PAL gets the column "On NTSC (525)" in PAL colour: see the next section.

### 60 Hz games on a PAL TV

Decision: Owner, 2026-11-30 (OP-122, task T103). Most PAL TVs of the 1990s and later show a 525-line signal at 60 Hz with PAL colour (PAL-60). A game made for 60 Hz then runs at its own speed and fills the height of the picture, as on NTSC.

**Feasible at run time (VERIFIED in the code).** The standard is not a boot setting. `ValidatedMode` carries it, and the KMS backend sets the connector property `TV mode` in the same atomic commit as the mode (`crates/neptron-kms/src/request.rs`, `modeset`). PAL and PAL-60 have the same `TV mode` value, `PAL`: the encoder takes the line system from the mode (`vc4_vec_tv_modes`, the table above). So a change from the 288p mode of `pal` to the 240p mode of `pal_60` is one modeset with the same property value, through the path of every mode change. The read back tells the two apart by the horizontal total (`standard_of` in `crates/neptron-kms/src/tv.rs`). The command line and `config.txt` set no standard. The composite output of the Pi is the only TV output of the product.

**The rule.** It is pure code: `standard_for_game` in `crates/neptron-modeline/src/policy/tv.rs`.

1. It applies only when `display.tv` is `pal`. Every other standard (`auto`, `ntsc`, `pal_60`, `pal_n`, `secam`, the others) gives every game its own standard, as before. So a 50 Hz game on an NTSC TV stays as before.
2. A game of 60 Hz is a game whose rate is nearer, in hertz, to the field rate of the 240p mode (60.054 Hz) than to that of the 288p mode (50.080 Hz): more than 55.067 Hz (`TV_60HZ_GAME_MIN_MHZ`). The game runs at the field rate, so this is the line system that changes its speed less. A tie stays at 50 Hz. Examples: NES, SNES, Mega Drive, PC Engine, PlayStation, Neo Geo (59.186 Hz) and a 480i source are 60 Hz games. A PAL game (50.007 Hz, 49.701 Hz) and a 256-line board at 55.018 Hz are not.
3. With the row at "60 Hz" and a 60 Hz game, the game gets the standard `pal_60`: the modes of the 525-line system (240p, 480i), the same modes and placement as on NTSC, with PAL colour. With the row at "50 Hz", or for a game that is not a 60 Hz game, the game gets `pal`, the picture of today, unchanged.
4. The menu and the game list stay in the 50 Hz mode of `pal`. The start of a 60 Hz game is a mode change, as every game start can be.
5. The game rate is the rate that the core gives at the launch of the game. A core that changes its rate later in the game keeps the standard of the launch for that run.

**The setting.** `display.tv_60hz_games`, global only, values `60hz` (the default) and `50hz`. Safety class none: it changes no mode of the menu, and it applies at the next start of a game (`live = false`). Its row is in Settings, Display, after "TV standard":

| What | Text |
| --- | --- |
| Row label | "60 Hz games on a PAL TV" |
| Value `60hz` | "60 Hz", help "Games made for 60 Hz run at full speed and full height. The TV must show 60 Hz." |
| Value `50hz` | "50 Hz", help "Every game uses 50 Hz. A 60 Hz game runs slower, with black bars." |
| Reason when `display.tv` is not `pal` | "Only with PAL" |

The row shows only on a TV output, as the other TV rows. On a TV with another standard it is disabled with the reason, so the player sees that the choice exists. The stored value stays.

**The prompt, one time.** A 60 Hz picture that the TV cannot show (no colour, a rolling picture) must not stay. The keep prompt of the display guard ("Keep this picture?", `docs/spec/display-guard.md`) asks for it, with the same dialog, buttons, window of 15 s and revert:

1. The global settings file holds no value of `display.tv_60hz_games`: the question was not answered on this machine. The menu row shows "60 Hz" with the source "default".
2. At the start of a 60 Hz game in this state, the game starts in `pal` (the guard is `Confirmed` on it), and the app proposes the same configuration with the monitor of `pal_60` at once, before the first frame. The guard opens the prompt over the game. The value `60hz` waits on the list of waiting changes, as every change under a prompt does.
3. Keep: the guard confirms `pal_60`. The waiting change writes `tv_60hz_games = "60hz"` to the global file. Every later 60 Hz game starts in `pal_60` with no prompt.
4. No Keep in the window, Revert, Back, or no picture: the guard reverts to `pal`, the picture of today. The app writes `tv_60hz_games = "50hz"` to the global file and shows the notice "This TV did not show the 60 Hz picture. Games use 50 Hz." (kind Info) in place of the revert notice. Every later game starts in `pal`.
5. A revert for another cause asks again at the next 60 Hz game, and writes nothing: a superseded change (a pick of a setting that replaces the prompt), the end of the game before an answer, and the blind recovery.
6. Until the question has an answer, a 60 Hz game in that run uses `pal` for every other proposal of the run (for example a change of the TV standard in the game), so nothing shows 60 Hz without the prompt.
7. A pick of "50 Hz" in the menu writes `50hz`. A pick of "60 Hz" in the menu removes the value from the global file: the next 60 Hz game asks again. So `60hz` is in the file only after a Keep, or after a hand edit.

"That TV": a composite output reports no display, so NEPTRON cannot tell one TV from another. The answer belongs to the machine, as `display.tv` does. A player who moves the machine to another TV picks "60 Hz" in the menu to ask again.

**The guard.** The guard state machine does not change. A Keep makes `tv_pal_60` the last known good of the place, as for a kept change of the standard. A TV output is trusted, so a boot on `pal` with that last known good opens no prompt.

**The screen simulator.** A case on the display `pal` takes the rule with `display.tv_60hz_games` of the case (default `60hz`): a case at the default shows the TV that kept the 60 Hz picture. `--set display.tv_60hz_games=50hz` shows the fall-back, the picture of today (`docs/spec/screen-simulator.md`).

**Tests.** The rule (`neptron-modeline`, every standard, rates at both sides of the limit). The setting and its row (`neptron-settings`, the app pages, the crawler on a TV). In the app, tier 2 (`apps/neptron/tests/app/tv.rs`): the prompt at the first 60 Hz game and the stored `60hz` after a Keep; the revert with no answer, the notice and the stored `50hz`; no prompt at the next game in both cases; a 50 Hz game on PAL unchanged; NTSC unchanged; the menu in 288p. A real PAL TV at 60 Hz is a line of `docs/hardware-checklist.md`.

### Rates against real consoles

| | Rate | Comment |
| --- | --- | --- |
| NTSC broadcast, interlaced | 59.940 Hz | The encoder's 480i: 13.5 MHz / 858 / 262.5 (COMPUTED) |
| Encoder 240p | 60.054 Hz | 262 lines. Real 240p consoles also draw 262 lines, but with their own clocks: NES and SNES 60.0988 Hz, Mega Drive 59.92 Hz, PC Engine 59.83 Hz |
| Encoder 288p | 50.080 Hz | 312 lines. NES and SNES PAL 50.007 Hz, Mega Drive PAL 49.70 Hz |
| Encoder 576i | 50.000 Hz | |

**The audio rate.** The core runs one frame per flip, so the game runs at the encoder's field rate. The session sets the audio run rate to the field rate that the driver reads back (`RunRateSource::ReadBack`, `crates/neptron-session`), at every difference. So the sound plays faster or slower by the ratio of the field rate to the game's rate, and the pitch moves with it: by 1.3 cents for an NES on NTSC, by 8.6 cents at 5000 ppm (COMPUTED). The dynamic rate control of the audio pipeline (at most `MAX_RATE_DEVIATION_PPM`, 5000 ppm, `crates/neptron-audio/src/control.rs`) corrects only the drift between the read-back rate and the real rate of the display and the sound card. `TV_SPEED_SILENT_PPM` decides only whether the speed alert shows (`Timing::changes_speed`). Every 60 Hz console of the MVP is within 10000 ppm on NTSC, so none shows the alert, and so are the 50 Hz consoles on PAL (the Mega Drive PAL 0.76 %, a PAL PlayStation game 0.67 %).

### The safety rails for a fixed standard

The definition says composite carries no signal risk, because the timings are broadcast standards (`05-crt-safety-model.md`). What stays, and why:

| Layer | On a TV output |
| --- | --- |
| Type gate | Unchanged: only `validate` makes a `ValidatedMode`, and only a table mode passes |
| Range checks and hard rails | The table check, then the 15 kHz rails as a second opinion. A table typo cannot reach the wire |
| Confirm or revert | Kept for every standard change. A wrong standard gives no colour, a rolling picture or no lock. The timed revert brings back the standard that worked, also when the user cannot read the prompt |
| Last known good | The confirmed standard is kept, with the connector, as for every monitor |
| Blind recovery | Holding the combination for 5 s goes back to NTSC |
| Silent kernel | Unchanged: no fbdev, no console, no `video=` on the command line |

### Contracts, and the ADR

ADR 0012, "A TV standard is a monitor kind with a fixed mode table", records:

1. `TvStandard` and `MonitorKind::Tv` in `neptron-types` (a profile format addition).
2. The TV arm of `validate`, the field of `ValidatedMode`, and `Rejection::NotATvMode` in `neptron-safety` (a contract change of the safety crate).
3. The `Display::set_mode` rule for the standard (a contract change of `neptron-backend`), with `KmsDisplay`, `FakeDisplay` and `WindowDisplay` (which ignores it).
4. The output rule for a composite connector of a TV encoder (below).
5. The speed notice bound of a TV profile (`TV_SPEED_SILENT_PPM`).

### What the TV path does not touch

The Switchres wrapper and every CRT and panel path of the policy, every golden of them, the guard state machine, the engine's directive machine, `Scene` and the renderer, the audio pipeline, the input stack and the launcher.

### The output rule

`docs/spec/video-output.md` is the one source for the output choice: the Video output row, the `[video]` section of `neptron.toml`, `neptron-output.txt` and the recovery. It replaces `display.output` in `global.toml` with that section. This section keeps the rule of `auto` for a composite connector, which that spec uses.

The definition: "a Pi uses HDMI when a display is detected there and composite otherwise" (`05-crt-safety-model.md`). `choose` in `neptron-kms` never takes an analog connector without EDID unless it is named, and composite reports nothing (`crates/neptron-kms/src/connector.rs`). So the app holds the Pi rule (`apps/neptron/src/display_wait.rs` and `boot_output.rs`, where the platform and the matrix are known), with `choose` unchanged:

1. `display.output` names a connector (in `global.toml`, or in `neptron.toml` through its import): that connector. `Composite-1` gives composite also with an HDMI display connected.
2. `auto`: `choose`. An HDMI display that reports its EDID is a candidate, so HDMI wins, through the flat-panel path.
3. `auto` and `choose` finds no candidate, and a `Composite` connector exists whose GPU entry has the `tv_encoder` quirk: the app opens that connector by name.
4. The display wait: with `auto`, the app waits for an HDMI display at most `COMPOSITE_FALLBACK_WAIT_NS` (3 s as a first value), not the full `DISPLAY_WAIT_MAX_NS` (15 s), before it takes composite. The value is UNVERIFIED: the time `vc4` needs to report a connected HDMI display after the driver loads is a hardware check.
5. The output is chosen once per boot. The first run of a boot removes `run/output`, runs the rule, and writes the connector it drives to `run/output` (a RAM folder). Each relaunch of that boot (a game launch, the return to the game list) opens that connector by name, with no wait. So a composite-only Pi waits once per boot, and an HDMI display that answers late cannot take a game away from the TV.
6. When a display is unplugged, the mode stays (the definition's rule). Nothing switches between HDMI and composite while the frontend runs.

This rule is safe: the composite fallback can only produce the four broadcast modes. It applies only to a GPU that the matrix marks as a TV encoder.

## 4. Sharpness

### Horizontal sampling

Every mode has 720 active samples at 13.5 MHz, 74.1 ns each (COMPUTED). A TV shows about 704 of them as the 4:3 width (UNVERIFIED for a given TV). Real consoles drew their picture with their own dot clock:

| Console | Width | Dot clock | Width in 13.5 MHz samples |
| --- | --- | --- | --- |
| NES, SNES, Mega Drive H32 (NTSC) | 256 | 5.369 MHz (21.477 MHz / 4) | 643.7 |
| Mega Drive H40 (NTSC) | 320 | 6.712 MHz (53.693 MHz / 8) | 643.7 |
| NES PAL | 256 | 5.320 MHz (26.602 MHz / 5) | 649.6 |
| SNES high resolution | 512 | 10.739 MHz | 643.7 |

The master clocks are VERIFIED for the NES ([nesdev](https://www.nesdev.org/wiki/Cycle_reference_chart)); the others are UNVERIFIED (community values); the sample counts are COMPUTED. So a console picture is about 640 to 650 samples wide on a TV, centred, with black at the sides. The Pi can match the shape of a real console within 1 %.

**The width rule** (`display.tv_width`):

- `aspect` (default), in `crates/neptron-modeline/src/policy/tv/width.rs`:
  1. The aspect width: `aspect x field_lines x 704 x 3 / (4 x picture_lines)`, rounded to the nearest sample. `aspect` is the game's display aspect (`SourceGeometry::aspect_milli`; the frame's own shape when the core gives 0), `field_lines` the lines of one field that the frame spans as placed, and `picture_lines` 240 on the 525-line system and 288 on the 625-line system. So a line of aspect 1 is 2.2 samples wide at 525 lines and 1.8333 at 625 lines (704 samples for 4:3 over 240 or 288 lines, COMPUTED).
  2. The console case: a 4:3 source (1333 or 1334 thousandths) of 224 to 240 lines per field takes the console width instead, 644 samples at 525 lines and 650 at 625 lines (`TV_525_CONSOLE_WIDTH_SAMPLES`, `TV_625_CONSOLE_WIDTH_SAMPLES`, from the dot clocks below). A taller 4:3 source takes the larger of the console width and the aspect width, so the width never falls as the lines rise. A console picture with its lines 1:1 and a row in `data/timing` takes the active time of that row in samples instead, at every height: a PAL PlayStation frame of 288 lines is as wide as its 240 lines (OP-128).
  3. The snap: when a whole or half factor of the game width is within 3 % of that width (`TV_WHOLE_FACTOR_TOLERANCE_PERCENT`) and inside 704 samples, it wins.
  4. The result is at least 1 and at most 704 samples (`TV_SAFE_WIDTH_SAMPLES`).

  Results on 525 lines: 256 wide gives 640 (factor 2.5, sharp bilinear), 320 gives 640 (factor 2, nearest), 512 gives 644 (no factor near, sharp bilinear), 640 gives 640 (factor 1, nearest), 160x144 (Game Boy, 10:9) gives 352 (factor 2.2, sharp bilinear). On 625 lines 256 and 320 also give 640, and 512 gives 650.
- `integer`: the largest whole factor whose width is at most 704. 256 gives 512 (narrow: tall pixels), 320 gives 640, 512 gives 512, 640 gives 640. Every pixel has the same width.
- `fill`: 704 samples, the full 4:3 width. Wider than any console, and the edges may sit in the TV's overscan.

**Nearest against sharp bilinear.** The rule of every profile holds: nearest when the factor is whole, sharp bilinear otherwise (`Placement` and `ScaleClaim`). At 2.5 samples per pixel, nearest makes pixels of 2 and 3 samples in turn (148 and 222 ns), which shows as columns of uneven width on a sharp set. Sharp bilinear makes every pixel 2.5 samples wide with one blended sample at some edges. A composite channel with 4.2 MHz of luma bandwidth (NTSC) has a rise time of about 100 ns (UNVERIFIED for a given TV), longer than one sample, so the blended sample is not visible, and the even widths are. This is why 256-wide games get sharp bilinear and not nearest.

**Borders against fill.** Black side borders are what a console made. They are not lost picture: the TV's overscan eats the edges of 720 samples anyway.

### Vertically: 240p against 480i

- One game line is always one scan line. No mode scales lines.
- 240p and 288p have no interlace flicker and show the dark gaps between lines that a console showed. They are the default for every game up to 240 or 288 lines.
- 480i and 576i are used only when the game has more lines. A 240-line game is never doubled into 480i.

### Chroma artefacts

- **Dot crawl and rainbow** come from the TV, not from the encoder alone. Luma detail near the colour subcarrier (3.58 MHz NTSC, 4.43 MHz PAL) passes the TV's notch or comb filter and is decoded as colour (rainbow), and the subcarrier left in the luma shows as dots along colour edges (dot crawl).
- **Fine detail at 320 wide sits close to the subcarrier.** One-pixel stripes at 320 wide have a fundamental of 3.36 MHz (COMPUTED), near NTSC's 3.58 MHz. This is why Mega Drive dithering blends into colours and rainbows on a real console through composite. The Pi gives the same effect for the same picture. It is part of the look, not a fault.
- **The pattern in 240p.** At 525 lines the subcarrier makes 227.5 cycles per line, so a 262-line field holds a whole number of cycles (59 605) and the dot pattern stands still from field to field, as on 240p consoles; in 480i (262.5 lines per field) it crawls (COMPUTED from the standard; UNVERIFIED that the VEC keeps the subcarrier phase continuous across a progressive field).
- **What the encoder offers:** nothing to tune (no notch, no chroma filter, no burst gain; see section 2), except burst and chroma off.
- **Monochrome** (`mono_60`, `mono_50`): no colour burst, so a TV turns its colour decoder and, on most sets, its luma notch off. This gives the sharpest luma the cable can carry, in black and white. The firmware documentation says the same of its own option: monochrome, "but it might appear sharper" (VERIFIED: `sdtv_disable_colourburst` in [`legacy_config_txt/video.adoc`](https://github.com/raspberrypi/documentation/blob/master/documentation/asciidoc/computers/legacy_config_txt/video.adoc)).
- **A pre-filter** (later, optional): a small horizontal low-pass in the renderer before the encoder, for example a three-tap [1 2 1]/4 filter on the 720-sample line, lowers luma near 3.58 MHz by about 7 dB (COMPUTED) and so reduces rainbow on fine detail, at the cost of sharpness. It would be a built-in shader and a setting with `off` as the default. It is not in the first image.

### Overscan and the safe area

- A TV hides part of the 720 samples and a few lines at the top and the bottom. Console games kept their content inside that area. The default does nothing for overscan: the picture is placed as a console placed it. The menu is 640 of the 720 samples wide by design (`ui_dest` in `policy/tv.rs`: the largest whole factor inside 704 samples), so a TV shows a black band at each side of it (OP-097, OP-102).
- The kernel margin properties stay 0 (see section 2).
- Picture position (a shift in samples and in lines, in software, with no modeset) is the definition's "image position". It is a later setting (OP-097); the first image has none.

### Black level and setup

- NTSC has a 7.5 IRE pedestal (the `PDEN` bit); NTSC-J has none (VERIFIED: the table). A US set fed NTSC-J shows darker shadows; a Japanese set fed NTSC shows grey blacks. PAL has no pedestal.
- Whether the VEC maps RGB 0 to the blanking or the setup level as the standard asks is UNVERIFIED. The 240p test suite's PLUGE pattern checks it on the bench.

### What RetroPie-class systems did

- With the old firmware video driver, `sdtv_mode=0` and `2` gave interlaced NTSC and PAL, and `sdtv_mode=16` and `18` gave progressive NTSC and PAL (VERIFIED: [`legacy_config_txt/video.adoc`](https://github.com/raspberrypi/documentation/blob/master/documentation/asciidoc/computers/legacy_config_txt/video.adoc)). Users set one mode for everything in `config.txt`, often 240p through `sdtv_mode=16`, and RetroArch scaled each game into a fixed framebuffer (UNVERIFIED: RetroPie forum threads, for example [240p on composite](https://retropie.org.uk/forum/post/91393) and [custom configs for composite](https://retropie.org.uk/forum/post/165865)).
- With the KMS driver the `sdtv_mode` options have no effect, and users set a mode on the kernel command line, for example `video=Composite-1:720x240@60e` (UNVERIFIED: the same forum).

**Where NEPTRON does better:**

1. The mode is chosen per game: 240p or 288p for progressive games, 480i or 576i only for interlaced ones. No reboot and no file edit.
2. The width is computed per game to the console's own shape, with nearest at whole factors and sharp bilinear elsewhere. No firmware scaler with its bilinear smear, no fixed framebuffer.
3. No vertical resampling ever.
4. Every standard of the encoder, PAL-60 and monochrome included, is a menu choice under confirm-or-revert.
5. Frame pacing and the audio run rate follow the encoder's real field rate, read back from the driver: no tearing and no drift.

**What composite cannot do**, and the spec does not promise: RGB sharpness, clean colour edges, a picture without dot crawl on detailed colour content, or a 263-line 240p mode at a console's exact rate.

### Recommended defaults and settings

| Setting | Default | Values | Reason |
| --- | --- | --- | --- |
| `display.tv` | `auto` (NTSC) | The ten standards | The owner's decision. Changeable from the Display panel under confirm-or-revert |
| `display.tv_width` | `aspect` | `aspect`, `integer`, `fill` | The console's own shape, sharp at whole factors |
| Picture style | `auto` | `auto`, `sharp`, `fit`, `native` (`speed`, `2x`, `3x`, `4x` greyed) | 240p or 288p for every progressive game |
| Pre-filter | none in the first image | later: `off`, `soft` | Composite blur is already there; the filter only helps rainbow |

## 5. The image

### Buildroot board

- **Base.** Buildroot 2026.08.1 (pinned in `os/README.md`). Its Pi defconfigs are a reference, not a base: they use an external Bootlin toolchain and an ext4 root (VERIFIED: `configs/raspberrypi3_64_defconfig`). The NEPTRON defconfig `os/configs/neptron_rpi_arm64_defconfig` follows the PC defconfig: the Buildroot glibc toolchain, BusyBox init, EROFS root, the NEPTRON packages, and a Cortex-A53 target (`BR2_cortex_a53`).
- **Board files** in `os/board/rpi`: `config.txt`, `cmdline.txt`, `genimage.cfg`, `post-build.sh`, `post-image.sh`, `LICENCES.txt`, kernel fragments (`video.config`, `sound.config`, `storage.config`, `input.config`, `network.config`, `console.config`), and a rootfs overlay for the Pi parts. The scripts and overlay of `os/board/common` are shared.
- **Firmware.** The Buildroot package `rpi-firmware` at its pinned commit `063bcab6` (2025-12-08), with `BR2_PACKAGE_RPI_FIRMWARE_BOOTCODE_BIN` and `BR2_PACKAGE_RPI_FIRMWARE_VARIANT_PI` (`start.elf`, `fixup.dat`). The variants are separate options, so the Pi 4 files (`VARIANT_PI4`) can be added later beside them (VERIFIED: `package/rpi-firmware/Config.in` and `.mk`). The Pi 5 needs no `start*.elf`: its firmware is in its EEPROM.
- **Device trees and overlays** come from the kernel build of the pinned commit (`bcm2710-rpi-3-b`, `bcm2710-rpi-3-b-plus`, `bcm2710-rpi-zero-2-w`, and the overlay `vc4-kms-v3d`), not from the firmware tarball. Buildroot's package copies the overlays of the firmware tarball (VERIFIED: `RPI_FIRMWARE_INSTALL_DTB_OVERLAYS`), which are built for another kernel. The board task makes the overlays and the base trees come from one kernel commit.

### `config.txt`

```ini
# Written by the NEPTRON image. Hand edits are lost at the next update.
arm_64bit=1
kernel=Image
disable_splash=1
disable_fw_kms_setup=1
dtparam=audio=on
dtoverlay=vc4-kms-v3d,composite
core_freq_fixed=1

[pi02]
enable_tvout=1

[all]
```

- `dtoverlay=vc4-kms-v3d,composite` turns on the KMS driver and the VEC (VERIFIED: fragment 11 of `vc4-kms-v3d-overlay.dts` is enabled by `composite`, Pi fork 6.12). It does not turn HDMI off on a Pi 3: only `nohdmi` does (VERIFIED: the same overrides).
- `disable_fw_kms_setup=1` stops the firmware passing a `video=` mode on the command line (VERIFIED: `config_txt/video.adoc`). With no fbdev the kernel would set no mode anyway; this keeps the command line plain.
- `dtparam=audio=on` turns on the analog audio driver of the jack (VERIFIED: overlay README, base parameter `audio`, default off). It comes before every `dtoverlay` line: after an overlay it sets the `audio` parameter of `vc4-kms-v3d`, and the jack gets no sound card (seen on a Pi 3 B, 2026-11-14).
- `core_freq_fixed=1` is the definition's choice (`07-hardware-support-matrix.md`) and keeps the core clock constant (VERIFIED: [`config_txt/overclocking.adoc`](https://github.com/raspberrypi/documentation/blob/master/documentation/asciidoc/computers/config_txt/overclocking.adoc)).
- `[pi02]` with `enable_tvout=1` is the Zero 2 W cost: composite on, HDMI off (VERIFIED: model filters in `config_txt/conditional.adoc`, and `enable_tvout`).
- The GPIO boards use the include `neptron-output.txt` in every model section (`docs/spec/video-output.md`, section 3). Before that design, a later `include neptron-display.txt` line was planned to carry a GPIO DAC overlay (VERIFIED: `include` exists in `config.txt`; settings that the bootloader handles must stay in `config.txt` itself, per `what_is_config_txt.adoc`). Not in the first image.
- The definition says that `config.txt` is generated from the settings (`10-os-layer.md`). In the first image it is a fixed file: no setting needs it yet.
- The values of `gpu_mem` and the CMA size stay at their defaults until the bench measures them (UNVERIFIED).

### Kernel

- Tree: `raspberrypi/linux`, branch `rpi-6.18.y`, commit `ea17ae02ca28483e508b05c7c44190c01a1ef8eb`, the tarball's SHA-256 in `os/board/rpi/patches/linux/linux.hash`.
- Configuration: `bcm2711_defconfig` (VERIFIED: the Pi docs give it for 64-bit Pi 3, Zero 2 W, 4 and 5; Buildroot uses it for its Pi 3 and Zero 2 W 64-bit defconfigs), 4K pages, plus the NEPTRON fragments: `vc4` and `v3d` built in, the SD host and EROFS, ext4, exFAT and FAT built in (no initramfs), no `CONFIG_VT`, no `CONFIG_FB`, no fbdev emulation, no framebuffer console, no `simpledrm`, no DRM panic screen, the USB HID and Ethernet drivers, `ksmbd`.
- The PC's post-build check of the silent kernel (layer 8) runs on the Pi kernel too (`os/board/rpi/check-kernel-config.sh`).
- The CPU governor is `performance` (`CONFIG_CPU_FREQ_DEFAULT_GOV_PERFORMANCE` in `os/board/rpi/system.config`). With `ondemand` the clock fell to 600 MHz in a light scene, and an SNES game on a Pi 3 B lost 24 to 30 fields in a burst; with `performance` it lost none in 155 s (2026-11-14, commit `d6f51ea`). The firmware still lowers the clock when the board is too hot.
- **No 15 kHz patch.** The 15 kHz patch set enters the PC build only through `BR2_LINUX_KERNEL_PATCH` in `os/configs/neptron_pc_x86_64_defconfig`. `os/patches/linux` holds only `linux.hash`, no patch file (VERIFIED: the tree on 2026-11-13). The Pi defconfig sets no `BR2_LINUX_KERNEL_PATCH` and uses its own global patch directory `os/board/rpi/patches` (with the hash of the Pi kernel tarball), so no file of the PC kernel setup is in its path. A post-build check fails the Pi build when `BR2_LINUX_KERNEL_PATCH` is not empty. The reason for the rule is that the Pi kernel needs no patch; the licence of the set (GPL-2.0-only since ADR 0018) is not the reason. The VEC needs nothing from the set: NEPTRON sets its modes through atomic KMS, and the set patches the console mode and AMD and Intel drivers.

### Mesa and the GPU

| Board | GPU | Mesa driver | API |
| --- | --- | --- | --- |
| Pi 3, Zero 2 W | VideoCore IV | Gallium `vc4` | OpenGL ES 2 |
| Pi 4, Pi 5 | VideoCore VI, VII | Gallium `v3d` (needs `vc4` for the display) | OpenGL ES 3.1 |

VERIFIED: `package/mesa3d/Config.in` of Buildroot 2026.08.1 (Mesa 26.1.8), which says "Driver for Broadcom VC4 (rpi0/1/2/3) GPUs" and "Driver for Broadcom VC6/7 (rpi4/5) GPUs (needs vc4)". Neither needs LLVM, so the Pi image builds without the host and target LLVM that take most of the PC build time. The image selects `vc4`, and softpipe for tests. A composite buffer is 720x576, well under the 2048 texture limit of `vc4` (`apps/neptron/src/kms.rs` sizes the buffers from the caps).

### The renderer on vc4

The Pi 3 runs the GLES 2 path of `crates/neptron-gfx/src/gles`. vc4 differs from Mesa's softpipe in three ways that change the picture, so the renderer does not depend on them:

- **One texel per pixel, BGRA bytes.** Every source texture holds `BGRA_EXT` bytes, one texel per source pixel. XRGB8888 goes to GL as it is. RGB565 and XRGB1555 are expanded on the CPU before the upload, with the expansion of the reference renderer (`round(v x 255 / 31)` and `round(v x 255 / 63)`, as integer steps). The texture unit of vc4 expands 5-bit and 6-bit channels by bit replication, which is 1 off for about a third of the values. The expansion of a 256x224 RGB565 frame takes about 0.5 ms on a Pi 3, and the upload about 0.5 ms (commit `ab90f9a`).
- **The destination index from a varying.** The vertex stage gives the destination index of each corner as a varying, and the fragment stage takes the floor of it. vc4 gives `gl_FragCoord` at the pixel corner, and Mesa turns its y upside down for a window-system framebuffer and not for a framebuffer object, so the renderer does not read `gl_FragCoord`.
- **Four programs, by blending axes.** The renderer compiles one program for each pair of axes that blend (`BLEND_X`, `BLEND_Y`) at setup and picks one per quad. An axis blends only with sharp bilinear at a scale that is not whole. The vc4 compiler turns a branch on a uniform into a select, so one program with branches ran every path for every pixel. Each tap of sharp bilinear is one `NEAREST` read; the blend is in the shader, because the `LINEAR` filter of vc4 works in fixed point and is up to 5 off. The quad covers only the output pixels whose near source pixel is inside the frame.

A source texture grows on each side and never shrinks, so a game that switches between sizes allocates GL storage only at the first frame of its largest size (OP-103 point 4).

`gles_compare` on a Pi 3 (VC4 V3D 2.1, Mesa 26.1.8) passes every scene through the framebuffer object and through the window path, except the two axis product cases: their 4096-pixel output is above the 2048 limit of vc4 (2026-11-14, commit `e03f6f7`).

### The frame loop on the Pi 3

The session runs each frame in this order: flip event, input, core, mute when asked, present, `end_frame` (the audio resampling, 1.3 to 1.4 ms on the Pi 3), wait for the flip (`docs/spec/pacing-audio.md`, "Frame order"). The CPU resamples while the GPU draws, and the atomic commit waits for the render fence.

The stats reply of the control protocol (version 2) gives `fields_missed`: the fields in which no new frame reached the display while the core ran. A late flip shows the frame before for one more field, and no other counter sees it. `audio_underruns` counts the times the pipeline queue ran empty in play.

Measured on a Pi 3 B on composite, NTSC 240p, with the development build of `os push` (no LTO), on 2026-11-14 (OP-103):

- NES, SNES and Mega Drive games hold 60.054 frames per second with no missed field.
- Super Mario World leaves 1.66 ms in its worst frame. The release image is not measured.
- A keep or revert dialog over a running game misses no field (P12: 36 NTSC dialogs over the SNES 240p suite). A dialog frame ends 8.35 ms after the flip event; a game frame alone, 9.87 ms.
- A change of the TV standard takes about 75 ms from the last flip of the old mode to the first flip of the new one. A mute fills the queue up to 100 ms (`MUTE_COVER_MS`), which covers the change; with the earlier 32 ms cover the underrun count went up by one. The check on the Pi is in `docs/hardware-checklist.md`.
- With the vc4 vblank sequence in 480i not checked, `fields_missed` can hide real misses in interlace (UNVERIFIED).

### SD card layout

| Partition | Filesystem | Size | Contents |
| --- | --- | --- | --- |
| 1 boot | FAT32, label `NEPTRONBOOT`, type `0x0c` | 128 MiB | `bootcode.bin`, `start.elf`, `fixup.dat`, `config.txt`, `cmdline.txt`, `Image`, the device trees, `overlays/`, `neptron.toml`, `LICENCES.txt`, `legal/` |
| 2 root | EROFS (LZ4HC), read-only | 384 MiB | As on the PC |
| 3 state | ext4, label `neptron-state` | 256 MiB | As on the PC |
| 4 share | exFAT, label `NEPTRON` | The rest of the card, made at the first boot | As on the PC |

- The firmware reads only the FAT partition 1 (VERIFIED: Buildroot's Pi `genimage.cfg.in` puts the firmware and `config.txt` there). The boot partition is twice the PC's, because the kernel `Image` is not compressed and the overlays and device trees add files (UNVERIFIED: the sizes; the build reports them).
- `cmdline.txt`: `root=PARTUUID=<signature>-02 rootfstype=erofs ro rootwait quiet console=serial0,115200 panic=10 usbcore.old_scheme_first=1`. The development variant drops `quiet` (`os/board/rpi/cmdline.sh`). The disk signature is fixed per variant, as on the PC, with new values for the Pi variants.
- **`mmcblk0p4`.** `S06neptron-storage` finds partitions by the `partition` number in sysfs and the disk from the device of `/`, never by building a name (VERIFIED: the function `partition` in `os/board/common/rootfs-overlay/etc/init.d/S06neptron-storage`). So `mmcblk0p4` needs no change in the script. `sfdisk --append` and `partx` work on `/dev/mmcblk0` the same way (UNVERIFIED on a card). An SD card is slower than a USB stick, so the first `mkfs.exfat` takes longer (UNVERIFIED).
- A/B root and RAUC with `tryboot` stay later, as on the PC.

### Licences

- **Broadcom firmware.** `boot/LICENCE.broadcom` allows redistribution "in binary form, without modification", only for "developing for, running or using a Raspberry Pi device", and redistributions "must reproduce the above copyright notice and the following disclaimer" (VERIFIED: the file at firmware commit `063bcab6`). It is not an open source licence. Buildroot labels the package `BSD-3-Clause` (VERIFIED: `RPI_FIRMWARE_LICENSE` in `rpi-firmware.mk`), which is wrong for these terms. `os/board/rpi/LICENCES.txt` names the firmware files, gives the real terms, and reproduces the notice and the disclaimer; `legal/` carries `LICENCE.broadcom`.
- The Pi kernel is GPL-2.0; its source is in `legal-info` as for the PC.
- Mesa, SDL3, the cores, the network share packages: as in `os/board/pc/LICENCES.txt`. The non-commercial cores need the same note (OP-054).
- No Wi-Fi or Bluetooth firmware is in the first image.

### Audio

| Output | Board | ALSA device | Notes |
| --- | --- | --- | --- |
| Analog jack | Pi 3 B, 3 B+, Pi 4 | The `snd_bcm2835` driver of the Pi fork, card "Headphones" (UNVERIFIED: the card name) | PWM. 11 bits by default (`pwm_sample_bits`), with the "advanced modulation scheme" of `audio_pwm_mode=2` as the default and a dither of 1 LSB (VERIFIED: [`config_txt/audio.adoc`](https://github.com/raspberrypi/documentation/blob/master/documentation/asciidoc/computers/config_txt/audio.adoc)). It shares the jack with the video |
| HDMI | Pi 3 B, 3 B+ | `vc4-hdmi` (UNVERIFIED: the card name) | Only while HDMI is the driven output. The overlay sets `snd_bcm2835.enable_hdmi=0`, so HDMI audio comes from `vc4` (VERIFIED: fragment 14 of the overlay) |
| None on the board | Zero 2 W | | No jack. HDMI audio is off when composite is on. USB audio, or PWM on GPIO through the `audremap` overlay (VERIFIED: the overlay exists in the README; UNVERIFIED: that it works with composite on) |
| USB audio | All | `snd-usb-audio` | A USB DAC is the way to better sound than PWM |

- The output list (`docs/spec/audio-settings.md`, ADR 0011) takes the analog jack under `auto`, which is right on composite. `S08neptron-mixer` (from the PC overlay, which the Pi image also uses) sets `PCM` and the other controls to 0 dB; the `snd_bcm2835` control name `PCM` is UNVERIFIED.
- The PCM of the `vc4-hdmi` card is HDMI by its card (card id `vc4hdmi`, driver `vc4-hdmi`), because its name `MAI PCM i2s-hifi-0` has no HDMI word. The list labels it `HDMI/DP 1 (vc4-hdmi)`. The card has no ELD file in `/proc`, so its monitor is unknown, and `auto` never takes it: `auto` takes the jack card, or the default device when there is no jack card (OP-102 point 2).
- SDL gets device periods of 1024 frames (`DEVICE_PERIOD_FRAMES` in `crates/neptron-audio/src/sdl.rs`). With 512 the analog output of the Pi 3 (44100 Hz) ran short of data 14 times a second; with 1024 ALSA logged no underrun in 60 s (commit `dff9f44`). The mean output latency is about 64 ms (`docs/spec/pacing-audio.md`).
- The jack carries video on its sleeve, so audio and video leave on one cable.
- Expect hiss and limited dynamic range from the 11-bit PWM (VERIFIED in principle: the bit depth; UNVERIFIED: how it sounds).

### Network

- Pi 3 B: 100 Mbit/s Ethernet on USB; Pi 3 B+: gigabit Ethernet on USB 2.0. The kernel drivers need no firmware file (UNVERIFIED for the B+ chip). The network share and DHCP work as on the PC.
- Zero 2 W: no Ethernet. With no USB adapter there is no network, so no SMB share, no SSH and no network time. Wi-Fi needs the `brcmfmac` firmware files and `iwd`, which the first image does not have. The definition's Wi-Fi keys in `neptron.toml` do nothing yet.

### Input

USB, as on the PC: SDL3 for gamepads, evdev for keyboards. The Pi 3 has four USB 2.0 ports. GPIO input modules are later (`09-input.md`).

### Boot time

The definition gives 3 s from kernel start to the first UI frame for the Pi 4 and 5 (`10-os-layer.md`). For the Pi 3 the spec proposes 3.5 s for the part NEPTRON owns (1.5 s kernel to PID 1, 2 s PID 1 to the first frame), because the Cortex-A53 at 1.4 GHz is slower. The firmware stage before the kernel (`bootcode.bin`, `start.elf`) is outside our control. All of it is UNVERIFIED until measured on the bench.

### The development variant

- `cargo xtask os build --arch rpi-arm64 --dev-key KEY` builds it in its own output, as on the PC: Dropbear with the key only, the hot folder `/state/hot`, the log, and the `control` feature. The address is in `/run/neptron/network.toml`, as on every image, and on the serial console at each change.
- `cargo xtask os push --arch rpi-arm64 --host A.B.C.D` builds the frontend, the launcher and `neptronctl` for the Pi and sends them. It must link against the glibc of the Pi output, not of the QEMU aarch64 output, because the two outputs can hold different glibc builds. The cross build uses the Buildroot toolchain of the `rpi-arm64` output.
- A serial console on GPIO 14 and 15 helps the first boot: `console=serial0,115200` on the command line, and `enable_uart=1` and `dtoverlay=disable-bt` in the development `config.txt` only (`os/board/rpi/config-dev.txt`). `disable-bt` puts the PL011 UART on GPIO 14 and 15, and the clock of the PL011 does not follow the core clock.

### `neptron.toml` on the boot partition

The definition describes the file and its keys (`05-crt-safety-model.md`, `10-os-layer.md`). It is how a user picks composite with an HDMI display connected, or PAL, before the first boot. `S07neptron-boot` mounts the partition, `apps/neptron/src/boot_file.rs` imports the file, and `apps/neptron/src/prestart.rs` runs the import before the backend reads a setting (`apps/neptron/README.md`, "Boot, before the first frame"). Both images ship the file (`os/board/rpi/neptron.toml`, `os/board/pc/neptron.toml`).

- **Place.** `/neptron.toml` at the root of the FAT32 boot partition. On the Pi the firmware's files are beside it.
- **Mount.** `S07neptron-boot` mounts partition 1 of the boot disk read-only at `/boot` (`vfat`, `ro,noatime,nodev,nosuid,noexec`) before the launcher starts. A failed mount never stops the boot. A read-write remount is only for the later writes (the Wi-Fi blanking of the definition, not built).
- **When it is read.** At each start of the frontend, before the backend reads a setting, so the first start after a change already opens the output that the file names. When its SHA-256 differs from the one stored on the state partition, its values are copied into `config/global.toml` once, through `Storage::apply` (`crates/neptron-settings/README.md`), and the new hash is stored. Otherwise the menus' settings stand. This is the definition's rule.
- **Format.** The keys of `global.toml`. For the Pi: `display.output`, `display.tv`, `display.tv_width`, `display.pi_dac`. A key the schema does not know is ignored and listed with its line, as is a value the schema refuses. There is no diagnostics page yet, so the list is notices at a new boot and log lines. A file that cannot be read or parsed changes nothing, keeps the stored hash, and is listed at each new boot until it is fixed. The hash is in `/state/neptron.toml.sha256`. The image ships a file with every key commented out, so a new image copies nothing: only a line that the user uncomments is copied. The Pi file:

```toml
# NEPTRON first-boot settings. This partition is FAT32: edit it on any PC.
# Remove the # at the start of a line and set its value. A value here is
# copied into the settings once, when this file changes.

[display]
# output   = "auto"     # auto | HDMI-A-1 | Composite-1
# tv       = "auto"     # auto (NTSC) | ntsc | ntsc_j | ntsc_443 | pal_60 | pal_m | pal | pal_n | secam | mono_60 | mono_50
# tv_width = "aspect"   # aspect | integer | fill
# pi_dac   = "none"     # none. GPIO DACs are not supported by this image.
```

- **The video output** moves to the `[video]` section of the file, which NEPTRON reads at every start and the menu writes (`docs/spec/video-output.md`, section 2). The text below describes the image before that change.
- **The GPIO DAC stays off.** The image has no DAC overlay in `config.txt` and installs none of the DPI overlays (`os/board/rpi/post-image.sh` copies `vc4-kms-v3d`, and `disable-bt` in the development variant, nothing for DPI). So GPIO pins are never driven as a video bus, whatever the file says. A `pi_dac` value other than `none` gives a notice: "GPIO DACs are not supported by this image; the value is ignored". When DACs come, the rule of the definition holds: a DAC is used only when the file or a setting names it, NEPTRON then writes its overlay line into an included file and reboots once, and it is never tried automatically.

## 6. Verification

### Without hardware

| What | Where | What it proves |
| --- | --- | --- |
| The table modes, the standards, the profile format | Tier 1, `neptron-types` | The four modes and the line systems; the round trip of `kind.tv` |
| The validator | Tier 1, `neptron-safety` | Each standard accepts its two modes and refuses the other system's modes, a clock other than 13 500 kHz and every changed field; each table mode passes the 15 kHz rails; `tv_standard()` carries the standard |
| The policy | Tier 1, `neptron-modeline` | Goldens for the games of the table in section 3 on `ntsc`, `pal` and `pal_60`; property test: every TV proposal validates; the speed notice bound |
| The fake display | Tier 1, `neptron-testkit` | A standard change alone is a modeset; a display with no standard support refuses |
| The guard | Tier 1, `neptron-video` | A standard change opens the prompt, a timeout reverts, a confirm makes it the last known good, the recovery gives NTSC |
| The app | Tier 2 | The output rule (HDMI wins, composite fallback, a name wins), the settings rows, the crawler finds `display.tv` and `display.tv_width`, a scene golden of the Display panel on composite |
| The KMS backend | Tier 3, `kms-check` on `vkms` in the aarch64 QEMU image | The four table modes commit and read back as plain modes, with no standard; a mode with a standard on a connector without `TV mode` (vkms has none) is refused and changes nothing. No virtual driver has a `TV mode` property, so setting a standard is a hardware check |
| The aarch64 image | Tier 3, the existing checks | The frontend, the launcher, the cores and the boot check, unchanged |
| The Pi image | Build only, in CI and locally | The defconfig builds; the image assembles; the silent kernel check passes; the no-15-kHz check passes; `legal-info` and `LICENCES.txt` are on the boot partition; the sizes |

QEMU cannot test the Pi display: its Pi machines model the firmware framebuffer but no `vc4` display pipeline and no VEC (VERIFIED: the implemented and missing devices of [QEMU's raspi machines](https://www.qemu.org/docs/master/system/arm/raspi.html)). The Pi image is not booted in QEMU.

### The CI entry

The `rpi-arm64` entry of `.github/image-targets.json` is enabled. `docs/ci.md` describes the workflow.

- `defconfig`: `neptron_rpi_arm64_defconfig`; `fragments`: none; `build_args`: `--arch rpi-arm64`; `images_dir`: `rpi-arm64`; `image_files`: `neptron-rpi-arm64.img`; `artifact`: `neptron-rpi-arm64`; `upload_image`: true; `rebuild`: `neptron`, `neptron-launch`, `neptronctl`; `checks`: `pi-layout`; `build_minutes`: 300.
- The upload carries the image, `SHA256SUMS`, `legal/`, `LICENCES.txt` and the `README.txt` that says the image must not be sold, and the `legal-info` sources as a second artifact, as for the PC.
- The Pi image holds no 15 kHz patch, so it needs no `--no-kernel-15khz`. The build's own check (above) keeps it so.
- The runner is `ubuntu-24.04-arm`.

### Hardware checklist: first boot of a Pi 3 B+ on a 15 kHz TV

The bench session (P09) runs these checks, each `needs-hardware`, and writes the results into `docs/hardware-checklist.md`, section 6. The setup: a Pi 3 B+, a 2.5 A power supply, a TRRS-to-RCA cable with video on the sleeve, a 15 kHz TV with a composite input, a USB gamepad, Ethernet, no HDMI cable unless the line says so.

| # | Check | Expect |
| --- | --- | --- |
| 1 | The cable: a meter between the sleeve and the yellow plug | Continuity; the sleeve is video |
| 2 | Power on with no HDMI cable; watch the TV from power on | No rainbow splash, no text at any time; the first picture is NEPTRON's menu in 240p NTSC, locked, in colour on an NTSC-capable set |
| 3 | The time from power on to the first frame, and the log's kernel and frontend times | Recorded; the target is 3.5 s from kernel start to the first frame |
| 4 | The boot prompt on the first boot | None: a boot on a TV output never prompts (`docs/spec/display-guard.md`, "Trust") |
| 5 | `neptronctl selftest video` timing on 240p | Field period about 16.652 ms (60.054 Hz); line rate 15.734 kHz |
| 6 | The Display panel: switch to `pal_60`, `pal`, `ntsc_j`, `ntsc_443`, `secam`, `mono_60`, `mono_50`, `pal_m`, `pal_n` in turn | Each is a full modeset; a standard the TV shows can be kept; a standard it cannot show (no colour, roll) reverts by itself after 15 s; record what the TV does for each |
| 7 | 288p timing on `pal` | Field period about 19.968 ms (50.080 Hz) |
| 8 | The 240p test suite on the NES core: grid, overscan, colour bars, PLUGE, grey ramp, sharpness, horizontal stripes, the drop shadow | Grid squares even; the left and right edges in the overscan area as on a console; black at the setup level of the standard; record the photos |
| 9 | An NES game, `tv_width` `aspect` | 240 lines, no flicker, visible scan lines, width about that of a real NES on the same TV; columns of even width |
| 10 | A SNES game (224 lines) | Centred, 8 black lines above and below |
| 11 | A Mega Drive game that switches between H32 and H40 | No modeset at the switch (the mode stays 720x240p), only the scale changes |
| 12 | Mega Drive dithering (for example a waterfall) on NTSC | Blends as on a real console through composite |
| 13 | The same game on `mono_60` | Sharper luma, no colour; compare the stripes of the sharpness pattern |
| 14 | `tv_width` `integer` and `fill` | Narrower and wider pictures as specified |
| 15 | A PAL game on NTSC | The speed alert; the game runs about 20 % fast |
| 16 | A 480i source (SNES high-resolution interlaced, or a 480i test pattern from `neptronctl`) | 480i, stable; record the flip rate (OP-030) |
| 17 | Sound on the jack | Plays; no crackle in 30 minutes; the mixer at 0 dB; record the noise floor with the volume at 0 |
| 18 | Audio latency and pacing | 30 minutes of play with no dropped or repeated frames in the log; latency recorded (the T17 checks of the Pi 3 section) |
| 19 | HDMI display connected at boot | HDMI is the output, through the panel path; composite off |
| 20 | HDMI connected and `display.output = "Composite-1"` in `neptron.toml` | Composite is the output |
| 21 | Blind recovery on `pal` | Holding the combination 5 s gives NTSC and the sound cue |
| 22 | First boot on a new card | Partition 4 made and formatted exFAT as `mmcblk0p4`; the second boot mounts it unchanged; the SMB share over Ethernet |
| 23 | `neptron.toml` with `tv = "pal"` before the first boot | The first boot comes up on PAL |
| 24 | The time `vc4` needs to report an HDMI display after boot | Recorded; it sets `COMPOSITE_FALLBACK_WAIT_NS` |
| 25 | `dmesg \| grep -i voltage` after 30 minutes (the image has no `vcgencmd`) | No under-voltage, no throttling |

## 7. Build plan

`docs/taskboard.toml` holds the status. Merged: P01 to P08 and P10 to P12. Left: P09, the bench session.

| Task | Scope |
| --- | --- |
| P01 | This spec |
| P02 TV standard contract | ADR 0012; `TvStandard`, the four modes, `MonitorKind::Tv`; the TV arm of `validate`, `ValidatedMode::tv_standard`, `Rejection::NotATvMode`; the `set_mode` doc; `FakeDisplay` |
| P03 TV policy | `policy/tv.rs`, `PolicySettings::tv_width`, the width rule, `TV_SPEED_SILENT_PPM`, goldens |
| P04 Pi board and image | `os/board/rpi`, the defconfig, the kernel pin and fragments, `config.txt`, `cmdline.txt`, `genimage.cfg`, `LICENCES.txt`, the no-15-kHz and silent-kernel checks, the `xtask` target `rpi-arm64` (build, dev variant, push), the checklist lines |
| P05 KMS TV mode | The `TV mode` and margin properties in `set_mode`, `WireMode` with the standard, read back, `kms-check` cases |
| P06 App and settings | `display.tv` and `display.tv_width`; the TV profile on a `tv_encoder` connector; the output rule and `COMPOSITE_FALLBACK_WAIT_NS`; the safe default; the status line; the Display panel rows; the `tv_encoder` quirk in the matrix; scene goldens |
| P07 `neptron.toml` reader | The read-only mount of `/boot`; the read, hash and import of `neptron.toml`; the notices and log lines; the commented file in both images |
| P08 CI | The `rpi-arm64` entry of `.github/image-targets.json`, the upload, `docs/ci.md` |
| P09 Bench session | The checklist of section 6 on the owner's Pi 3; results in `docs/hardware-checklist.md` |
| P10, P11 | The frame budget and the renderer on vc4: the programs by blending axes, one texel per pixel with the CPU expansion, the destination index from a varying, the window path in `gles_compare`, the texture that only grows, the audio frame after the present, the underrun count and `fields_missed`, the 1024-frame audio period, the `performance` governor |
| P12 | A UI over a running game holds the field rate |

**The first composite picture** (2026-11-14, a Pi 3 B on a Samsung tube, the development image of P04 with the frontend of P06 and later through `os push`): the picture locks in NTSC 240p, the menu is sharp, and the grid of the 240p test suite fills the tube with correct geometry; the game picture reaches the edges of the visible area. NES, SNES and Mega Drive games hold the field rate after P10 and P11. OP-102 and OP-103 hold the open points of these tests. P09 runs the rest of the checklist.

Later steps, not in this plan: the pre-filter shader; picture position; a second standard for 50 Hz games; the GPIO DACs with `include` in `config.txt`; Wi-Fi. The Pi 4 and the Pi 5 are section 10.

## 8. Open questions for the owner

Each has a default that the build tasks took. The owner decided 1 (the default), 4 (`aspect`), 5 (later, OP-098) and 7 (the ten standards) on 2026-11-13 (OP-096, OP-098).

1. **The Zero 2 W in the first image.** Default: its device tree and the `[pi02]` lines are in the image at no extra cost, it is not tested, and the documentation calls it untested (no network share without an adapter, no analog audio).
2. **What a PAL-only TV shows on the default NTSC.** A set with no NTSC decoder shows black and white if it locks to 60 Hz, or a rolling picture if it does not (UNVERIFIED per set). The ways out: `tv = "pal"` (or `pal_60`) in `neptron.toml` on any PC before the boot, or the Display panel when the picture locks. The owner's bench TV is a European SCART set (`15-decisions-and-open-points.md`), so check 6 tells which standards it decodes. Default: NTSC, as decided. Option for later: a first-boot standard probe that shows NTSC, PAL-60 and PAL for 15 s each with a sound cue, until a button press, like the blind probe.
3. **The speed notice on composite.** Default: silent up to 5000 ppm (the audio bound), as on a flat panel. OP-128 moves the bound to 10000 ppm (1 %). The alternative, the CRT rule (5 mHz), would show the alert for every console game, because no game matches 60.054 Hz.
4. **The width default.** Default: `aspect`, with the whole factor when it is within 3 %. Alternative: `integer` (exact pixels, but a 256-wide game is narrow).
5. **A second standard for 50 Hz games** (`display.tv_50`, for TVs that show both NTSC and PAL). Default: later. It needs a guard rule, because a game run never changes the monitor.
6. **The GPIO DAC configuration file.** Default: later, with the definition's `pi_dac` key and an `include` file in `config.txt`; the first image ignores the key with a notice.
7. **The key name and values.** Default: `display.tv`, as in the definition's `neptron.toml` sample, with the ten standards plus `auto`. The definition lists only `auto | pal | ntsc`.
8. **The Pi kernel.** Default: `rpi-6.18.y` at a pinned commit, not the 6.12.61 that Buildroot pins. The definition already decides 6.18.

## 9. Gaps against other documents

- The definition's output rule for a Pi needs the app: `choose` in `neptron-kms` never takes composite under `auto`, so the app falls back to the composite connector of a TV encoder (section 3, "The output rule").
- `data/hardware/matrix.toml` gives `pi_vc4_composite` `flip_per_field = false`, which the session reads to count missed fields; the flip cadence of 480i on `vc4` is unknown (OP-030).
- Buildroot 2026.08.1 labels `rpi-firmware` as `BSD-3-Clause`. `LICENCE.broadcom` limits use to Raspberry Pi devices and forbids modification. `os/board/rpi/LICENCES.txt` gives the real terms.

## 10. The Raspberry Pi 4 and 5 (S09)

This section is the design step of task S09. It holds no product code. The owner's words: both boards must get a perfect setup for composite and for HD video. The owner has a Pi 4 for the bench and no Pi 5. The mission: as plug and play as possible, and an accurate, sharp picture on a CRT. OP-133 point 5: the two images are built together, and the GPIO RGB boards are task T117.

The marks are those of "How to read the marks", read on 2026-12-03. Section 10.17 lists the sources and their versions. In short: "the kernel" is the source tree of the pinned commit `ea17ae02ca28` (Linux 6.18.62) in the Buildroot output `rpi-arm64-dev`; "Mesa" is the Mesa 26.1.8 source in the same output; "Buildroot" is Buildroot 2026.08.1 in `/opt/buildroot` of the `neptron-dev` container; "the docs" are the Raspberry Pi documentation at commit `dca9d9ce`.

### 10.1 The recommendations and decisions

| Point | Recommendation |
| --- | --- |
| Images | One image, `neptron-rpi-arm64.img`, for the Pi 3, 4 and 5: one 4K-page kernel (`bcm2711_defconfig`), the Cortex-A53 userland, every device tree, a `config.txt` with one section per model |
| HDMI | Both ports work. NEPTRON drives one: the first connected port, so HDMI0 when both have a display. A 4K panel gets at most 1920x1080 at 60 Hz until the cost is measured (Q7) |
| Composite, Pi 4 | The jack, with the vc4 VEC and the four modes of the Pi 3. Composite and HDMI exclude each other at boot, so a change is one reboot. NEPTRON writes one small included file on the boot partition and reboots: automatically when no HDMI display answers at boot, or from a menu row (Q2, Q3) |
| Composite, Pi 5 | The `J7` pads, with the RP1 VEC. It runs beside HDMI, so the Pi 3 rule applies with no reboot (Q4). The same four modes pass the RP1 driver. No SECAM |
| Audio | Pi 4: the jack on composite; HDMI audio of the driven port on HDMI (Q5). Pi 5: HDMI audio of the driven port, or a USB audio adapter; nothing on the board for composite (Q6) |
| GPU | Add the Mesa `v3d` driver. GLES 3.1 through `kmsro` on the display card. No desktop GL and no Vulkan in 0.2 |
| Boot | SD card and USB, through the EEPROM boot loader, with no change to the EEPROM. The Pi 5 power button shuts down cleanly (Q8). The Pi 5 RTC driver is in; it has no effect with no time source |
| Display card | The launcher stops assuming `card0`. On a Pi 4 and 5 `v3d` is a DRM card with no connector, and on a Pi 5 composite is on its own card. A small ADR changes the launcher contract (10.8) |
| Checks | Static checks of the image (files, `config.txt`, the device trees with the overlays applied, the kernel options); a QEMU `raspi4b` boot to the launcher, if the first try works; the rest on the bench |
| Cores | The per-machine core lists of today stay. The image carries every core; the frontend hides a system with no core on its class |

### 10.2 One image or one per board

**Facts.**

- One kernel runs on all three. `bcm2711_defconfig` builds `kernel8.img`, which runs on the BCM2712 boards with 4K pages. On a Pi 5 the firmware loads `kernel_2712.img` when it exists, else `kernel8.img`. An explicit `kernel=` line wins (VERIFIED: the docs, `linux_kernel/building.adoc` and `config_txt/boot.adoc`). The image already sets `kernel=Image`.
- `bcm2712_defconfig` differs from `bcm2711_defconfig` in five lines only: the version suffix `-v8-16k`, `CONFIG_ARM64_16K_PAGES`, 47-bit virtual addresses, two mmap randomisation values, and no `SERIAL_RPI_FW` (VERIFIED: `diff` of the two files in the kernel). Every RP1 driver of the Pi 5 is in `bcm2711_defconfig` too (VERIFIED: `MFD_RP1`, `DRM_RP1_VEC`, `PWM_RP1`, `PINCTRL_BCM2712`, `BCM2712_IOMMU`, `MMC_SDHCI_BRCMSTB` in the `.config` of the current Pi build).
- Buildroot's own `raspberrypi5_defconfig` builds `bcm2712_defconfig` with the fragment `linux-4k-page-size.fragment`, which sets `CONFIG_ARM64_4K_PAGES=y` (VERIFIED: Buildroot). So Buildroot also runs the Pi 5 on 4K pages.
- The Buildroot `linux` package builds one kernel per output (VERIFIED in principle: one `BR2_LINUX_KERNEL_DEFCONFIG`). A second kernel in one image needs a package of our own.
- The firmware picks the device tree by model, and `config.txt` has the model filters `[pi3]`, `[pi02]`, `[pi4]` and `[pi5]` (VERIFIED: `config_txt/conditional.adoc`). The Pi 5 has its firmware in the EEPROM and ignores `start*.elf` (VERIFIED: `config_txt/boot.adoc`). The Pi 4 needs `start4.elf` and `fixup4.dat` (VERIFIED: Buildroot `rpi-firmware/Config.in`, option `VARIANT_PI4`; the files are in the firmware tarball at `063bcab6`).
- The userland targets the Cortex-A53 (`BR2_cortex_a53`). That is ARMv8.0 and runs on the A72 and the A76 (VERIFIED in principle: the architecture levels). The A76 extensions (ARMv8.2) are then unused.
- The root partition is 384 MiB and the root file system of today is 73.8 MiB; the boot partition is 128 MiB and holds 34 MiB (VERIFIED: the files of the last local build). So space is not a constraint.

**The cost of each choice.**

| Choice | For the user | For the build and CI |
| --- | --- | --- |
| A. One image, one 4K-page kernel (recommended) | One file to download for every Pi. A card moves from one board to another and keeps its saves | One Buildroot output and one CI job, as today. Added: the Mesa `v3d` driver, the Pi 4 firmware files, five device trees, two overlays. Cold build about 90 to 100 min against 83 to 90 min today (UNVERIFIED: an estimate); warm builds unchanged |
| B. A, plus a 16K-page kernel for the Pi 5 | The same, and maybe a faster Pi 5. Software that assumes 4K pages can fail on 16K (UNVERIFIED for each core) | A second kernel build from a package of our own: about +15 to 25 min cold (UNVERIFIED), about +27 MiB on the boot partition (the size of `Image` today) |
| C. One image per board | Three files; the user must pick the right one, and a card does not move between boards. Each image can tune the userland for its CPU | Three Buildroot outputs: three CI jobs of about 85 min cold, three bases of about 17 GB, three uploads and three source archives |

**Recommendation: A.** The gain of B and C is not measured, and the cost is certain. B can come later as a measured step: the first measurements of the Pi 5 decide it. The owner took A (Q1, section 10.14).

### 10.3 HDMI

**Facts.**

- The Pi 4 and the Pi 5 each have two micro HDMI ports. `HDMI-A-1` is the port marked HDMI0, and `HDMI-A-2` is HDMI1 (VERIFIED: `configuration/audio-display.adoc`).
- Pi 4: HDMI0 has a pixel clock limit of 600 MHz and HDMI1 340 MHz in `vc4_hdmi.c`, but over 340 MHz only with `hdmi_enable_4kp60=1` (VERIFIED: the kernel, `bcm2711_hdmi0_variant`, `bcm2711_hdmi1_variant`, and the check against `HDMI_14_MAX_TMDS_CLK`). So with no such line a 4K panel gets 3840x2160 at 30 Hz at most (COMPUTED: 4K at 60 Hz needs 594 MHz). The docs say the same (VERIFIED: `audio-display.adoc`).
- Pi 5: both ports have the 600 MHz limit, so 4K at 60 Hz on both with no configuration (VERIFIED: the kernel, `bcm2712_hdmi0_variant`, `bcm2712_hdmi1_variant`; the docs).
- The HDMI DDC bus (the EDID path) uses the driver `i2c-brcmstb` on both boards: compatible `brcm,bcm2711-hdmi-i2c` on the Pi 4 and `brcm,brcmstb-i2c` on the Pi 5 (VERIFIED: `bcm2711.dtsi`, `bcm2712.dtsi`, `i2c-brcmstb.c`). The current Pi kernel has `CONFIG_I2C_BRCMSTB=m` (VERIFIED: `.config`). The Pi 3 DDC driver is built in for the reason that applies here: `vc4` reads the EDID at boot with no module to load first.
- The overlays `vc4-kms-v3d-pi4` and `vc4-kms-v3d-pi5` turn on both ports, the HVS, the pixel valves and `v3d` (VERIFIED: the two overlay sources). `vc4-kms-v3d` is mapped to them by `overlay_map.dtb` (VERIFIED: `overlay_map.dts`). The image names the overlay of each model directly, so it needs no map.
- The Pi 4 has a writeback connector (`txp`, fragment 13 of the Pi 4 overlay, VERIFIED). `choose` never takes a writeback connector (VERIFIED: `crates/neptron-kms/src/connector.rs`).
- On a Pi 5 the firmware passes no `video=` mode by default (`disable_fw_kms_setup` defaults to 1 on the Pi 5, VERIFIED: `config_txt/video.adoc`).

**Design.**

- **The port.** `choose` takes the first connected digital connector in the order of the kernel. So one display on either port works, and with two displays HDMI0 wins (Q10). The other port stays off: NEPTRON drives one output.
- **4K.** The game picture uses at most 1920x1080 at 60 Hz on both boards until the bench measures the GPU cost of a 4K frame (Q7). Reasons: a Pi 4 with no `hdmi_enable_4kp60` has no 4K mode at 60 Hz, and `hdmi_enable_4kp60` conflicts with composite (raspi-config comments it out when it turns composite on, VERIFIED: `do_composite` in `raspi-config` at `aabbd962`). A 60 Hz game on a 30 Hz mode would lose every other frame. The limit is the `max_width` and `max_height` of new matrix entries `pi4_vc4_hdmi` and `pi5_vc4_hdmi` (the entries of today have no Pi HDMI GPU; OP-114). The panel policy lists modes in the order "whole factor, preferred size, rate" (`crates/neptron-modeline/src/policy/panel.rs`). With 4K modes removed, a 4K TV gets 1080p60, and the TV scales it. The build task adds a policy test: a 4K30 preferred mode with a 1080p60 mode listed gives 1080p60 (UNVERIFIED: what the policy does today with a 30 Hz preferred mode).
- **The EDID path.** `I2C_BRCMSTB=y`, so the EDID is there when the frontend starts.
- **Audio over HDMI.** Section 10.5.

### 10.4 Composite

#### The Pi 4

**Facts.**

- The connector is the 3.5 mm AV jack, as on the Pi 3 (VERIFIED: `config_txt/video.adoc`, "All other models"). The pinout of the Pi 3 jack is UNVERIFIED (section 1), and the Pi 4 pinout too.
- The encoder is the `vc4` VEC, BCM2711 variant (`brcm,bcm2711-vec`, VERIFIED: `bcm2711.dtsi`), with the code and the mode rules of section 2. So the four modes, the ten standards, `TV mode`, the 13.5 MHz clock, PAL-60 and the margins are the same as on the Pi 3 (VERIFIED: one driver file with a BCM2711 variant).
- The firmware: `enable_tvout` defaults to 0 on the Pi 4, and composite is "only available if you set this to 1, which also disables HDMI output" (VERIFIED: `config_txt/video.adoc`). The same page also says: "HDMI output is disabled when no HDMI display is detected. Set `enable_tvout=0` to prevent composite being enabled when HDMI is disabled." What the firmware does with `enable_tvout=1` and an HDMI display connected is UNVERIFIED (bench experiment E1, section 10.13).
- The overlay: the `composite` parameter of `vc4-kms-v3d-pi4` sets the VEC and pixel valve 3 to `okay` and disables both DDC buses, both HDMI ports and pixel valves 0, 1, 2 and 4 (VERIFIED: the `composite` override in `vc4-kms-v3d-pi4-overlay.dts`; the README says "Disables all other outputs on a Pi 4"). So on a Pi 4 Linux sees `Composite-1` or the HDMI ports, never both.
- raspi-config turns composite on with three edits: `dtoverlay=vc4-kms-v3d,composite`, `enable_tvout=1`, and `hdmi_enable_4kp60` commented out; then it asks for a reboot (VERIFIED: `do_composite`, raspi-config `aabbd962`). The docs give no reason why composite turns HDMI off on the Pi 4. A clock conflict between the VEC and HDMI is a likely reason (UNVERIFIED).
- A `dtparam=` line after a `dtoverlay=` line sets a parameter of that overlay (VERIFIED: the overlay README, and seen on a Pi 3 B for `audio`, section 5). An `include` file can hold such lines (VERIFIED: `include` in `config.txt`; only boot loader settings must stay in `config.txt` itself). That an included `dtparam=composite` reaches the overlay is UNVERIFIED (checklist).

**What enabling composite costs on a Pi 4.** HDMI is off in the firmware and in Linux; both HDMI audio cards go away; `hdmi_enable_4kp60` cannot be used; and each change between HDMI and composite is one reboot. The firmware decides it before Linux starts, so no code in NEPTRON can switch it in a running boot.

**Design: the output of a Pi 4.** `docs/spec/video-output.md` makes this design general for every machine and the GPIO boards: one include for every model, the writer for both boot files, the restart rule and the recovery. The bullets below are the Pi 4 design of S09 as built, and that spec cites them.

- `config.txt`, section `[pi4]`: `dtoverlay=vc4-kms-v3d-pi4`, then `include neptron-output.txt`. The image ships `neptron-output.txt` empty: HDMI. NEPTRON writes it with two lines for composite: `enable_tvout=1` and `dtparam=composite`. A missing, empty or damaged file gives HDMI, which is the safe state.
- The write: `/boot` is mounted read-only (section 5). NEPTRON remounts it read-write, writes the temp file `neptron-output.txt.tmp` with `create_new`, syncs it, renames it over `neptron-output.txt`, syncs the folder, and remounts read-only on every path after the first remount, a panic included (a guard that remounts on drop). Then the frontend ends with the reboot code, and the launcher reboots through the power path it already has (`--power`). With no power control, nothing is written. The write refuses a folder with no `config.txt` (the partition is not mounted), and writes nothing when the file gives the wanted output already; no file gives HDMI. A mount table that cannot be read is an error of its own. In a run, the write is on the writer thread; the reboot waits for its result, and a failed write changes nothing and shows a notice. A folder sync that fails after the rename is no failed write: the file holds the new content, and the log says so.
- FAT and a leftover temp file. A rename over a file on FAT is not one step on the disk: Linux writes the cluster of the temp file into the entry of the file, then removes the entry of the temp name. A cut between the two leaves both names on the same clusters, so a removal of the temp file would free the clusters of the live file. So the frontend never removes a temp file that it did not make in the same write: with a leftover there, the write is refused (`PiOutputError::Leftover`) and the notice says that the output did not change. A temp file of the same write that fails before or in the rename is removed: no rename moved it, so it shares no cluster. At the next start `S07neptron-boot` mounts the partition read-only. Only when the leftover is there does it check the partition: it unmounts it, repairs it with `fsck.fat -a`, checks it again with `fsck.fat -n`, and mounts it read-only again. The repair runs with no mount, because the kernel keeps its own copy of the FAT and the folders, and a repair under a mount, also a read-only one, makes that copy wrong. Exit 1 of `fsck.fat` means "errors found and repaired" and also an error of `fsck.fat` itself, so only exit 0 of the second check lets the script remove the leftover, with a short read-write mount. On any other result the leftover stays, with a log line. With no leftover, no check runs, so a normal boot does not write the partition. An image with no `fsck.fat` (the PC image) never removes it. The Pi image has `fsck.fat` of dosfstools (GPL-3.0-or-later, as the image).
- What a power cut leaves, step by step. Each state boots (UNVERIFIED: the FAT behaviour of the kernel at a cut, and the firmware with a damaged include; checklist):
  1. During the remount read-write: the old file. FAT marks the volume dirty; the firmware and Linux read a dirty volume.
  2. During the write and the sync of the temp file: the old file, and a temp file, whole or in part, on clusters of its own. The firmware does not read it. The next start removes it after a clean check.
  3. During the rename: the old file and the temp file; or the new file and the temp name on the same clusters, with the clusters of the old file lost; or the new file. The new content is on the disk before the rename, so the file never holds part of each. The check repairs the shared clusters; it can cut `neptron-output.txt` to nothing, which gives HDMI.
  4. During the sync of the folder and the remount read-only: the new file.
  A missing, empty or damaged file gives HDMI: the firmware skips a missing include, and only a line `dtparam=composite` turns composite on. A cut that tears a sector of the FAT or of the root folder can damage another entry. That depends on how the card writes a sector, so only hardware can show it (checklist).
- No reboot loop: a boot whose state differs from what the file names already (a switch that did not take effect) does not write and reboot again.
- **The rule** (the owner's decisions Q2 and Q3, section 10.14):
  1. `display.output = "auto"`, a boot in HDMI state, and no HDMI display answers within `DISPLAY_WAIT_MAX_NS` (15 s, not the 3 s composite wait of the Pi 3, because a wrong guess costs a reboot): NEPTRON writes the composite file and reboots once. The TV shows the menu after the second boot.
  2. A boot in composite state: the Pi 3 TV path, unchanged. No HDMI display can be seen. So with `auto`, a Pi 4 that switched to composite stays on composite at every later boot: it never writes HDMI back by itself, also when an HDMI display is connected later (the owner's decision). The way back is the Video output row (rule 3) or the recovery hold at power-on (rule 4). A planned rule is not switched on: when an HDMI display is seen in the composite state with `auto`, the composite picture asks "An HDMI display is connected. Stay on this screen?" with a countdown; an answer keeps composite for this boot, and no answer writes HDMI and reboots once. It waits for a check on hardware that a Pi 4 in the composite state can see an HDMI plug at all (OP-135, checklist). In the code the input enters at one place: the arm of `pi_output::boot_switch` for `auto` in the composite state.
  3. On a Pi 4 the Video output row of the Display panel is writable (global level). It lists `auto`, `HDMI-A-1`, `HDMI-A-2` and `Composite-1` in both states, because the firmware shows only the connectors of one state. A pick of an entry other than the value in use asks a confirm ("Change the video output?", "The Pi restarts to change the video output.", the focus on Cancel, the accept button named after the entry), writes the file, stores `display.output` after a good write, and reboots. This includes a change on the same side (`HDMI-A-1` to `HDMI-A-2`, `auto` to `HDMI-A-1`), because the run opens its connector only at a start. A pick of the value in use does nothing. With no power control or in a game, the other entries are disabled. On a PC, a Pi 3 and a Pi 5 the row stays read-only, and the protocol refuses `display.output` on every machine. A named HDMI output is never sent back to composite by rule 1, so there is no reboot loop.
  4. The recovery combination held from power-on, on a Pi 4 in composite state, sets `display.output = "auto"`, writes the HDMI file and reboots. "From power-on" is a hold that ends in the first 15 s of the first run of a boot. The same hold on a Pi 4 in the HDMI state with a named output does the same and always reboots, also when the file gives HDMI already, so a named HDMI output with no display has a way back: the boot rule then finds the display. With an HDMI display connected the Pi comes up on HDMI. With none, rule 1 brings composite back. The blind recovery during a run keeps its meaning (NTSC).
  5. `neptron.toml` with `output = "Composite-1"` or `"HDMI-A-1"` works as on the Pi 3, with the one reboot when the state must change.
  6. A named output that this boot cannot drive never stops the run. On a Pi 4 that is a name of the other state when no reboot follows: the boot file gives that state already (the loop guard), the launcher has no power control, the folder is not the boot partition, or the write fails. On every machine it is also a name that no card of the launcher shows. A name that is no output of a Pi 4 (only `HDMI-A-1`, `HDMI-A-2` and `Composite-1` are) counts as `auto` for the switch of rule 1: so a Pi 4 in the HDMI state with only a TV on the jack and `display.output = "VGA-1"` switches to composite, and such a name in the composite state does not reboot. The run then drops the name for this boot and takes the rule (or, in a relaunch, the output of the boot), logs it, and shows a notice in the first run of the boot: "The video output did not change. This start uses HDMI." (or "composite") on a Pi 4, else "The video output NAME is not on this machine. NEPTRON uses Auto." The setting is not rewritten. The pure part is `output_start` of the app; tier 2 tests run each of the four Pi 4 cases. A named connector that exists but has no display is still opened by name, so the menu runs and the recovery hold of rule 4 works.
- The display guard needs no change: the composite modes are trusted, and a reboot is a new boot.

#### The Pi 5

**Facts.**

- The connector is the pad `J7` next to the HDMI sockets. There is no jack; the user solders a wire (VERIFIED: `config_txt/video.adoc`; the pad layout is UNVERIFIED).
- The encoder is the RP1 VEC, driver `drm-rp1-vec`, a DRM device of its own (VERIFIED: `rp1_vec.c`, `drm_dev_register` on its own `drm_device`). `vec` is a label for `rp1_vec` in `bcm2712-rpi-5-b.dts`, and the `composite` parameter of `vc4-kms-v3d-pi5` only sets that node to `okay` (VERIFIED: the overlay, `__overrides__`). The parameter touches no HDMI node, so HDMI and composite run together (VERIFIED: the overlay; the docs say the same, `audio-display.adoc`).
- The docs disagree on `enable_tvout` for the Pi 5: `video.adoc` puts the Pi 5 with the boards where composite needs it, and `audio-display.adoc` says composite does not turn HDMI off on the Pi 5. The RP1 VEC is a Linux driver with its own clock (VERIFIED: `devm_clk_get` in `rp1_vec.c`), so the image sets no `enable_tvout` on the Pi 5 (UNVERIFIED: that this is enough; a checklist line, with `enable_tvout=1` as the fallback).
- The driver is a module today (`CONFIG_DRM_RP1_VEC=m`, VERIFIED: `.config`).
- **Modes.** `rp1vec_mode_valid` accepts a clock of 6.75 to 21.6 MHz and a mode whose two-field time is 32 to 34 ms with 524 to 526 lines (525-line system), or 39 to 41 ms with 624 to 626 lines (625-line system), with at most 486 or 576 active lines (VERIFIED). The four NEPTRON modes pass: 240p gives 858 x 524 = 449 592 against 432 000 to 459 000, and 288p gives 864 x 624 = 539 136 against 526 500 to 553 500 (COMPUTED).
- **The timing on the wire.** The driver builds the signal from fixed hardware tables at 108 MHz, one per family (NTSC, PAL, PAL-M), progressive or interlaced (VERIFIED: `rp1vec_hwmodes` in `rp1_vec_hw.c`). The DRM clock only selects the oversampling factor `rate`, from 4 to 16: 108 MHz / 13.5 MHz gives 8 (VERIFIED: the code; COMPUTED: the value). The active window is (`de_end` - `de_bgn`) / `rate` = 5824 / 8 = 728 samples on both line systems, and NEPTRON's 720 samples fit (COMPUTED from the table). A progressive NTSC field is 262 lines, or 263 when the mode has 263 lines; a progressive PAL field is 312 lines (VERIFIED: `half_lines_per_field` and the `+2` case). So the 525-line 240p of NEPTRON runs at the same 262 lines as on the Pi 3 (VERIFIED), and its rate is 60.054 Hz if the hardware line is 858 samples at 13.5 MHz (UNVERIFIED: the timing registers are not decoded; a checklist line).
- **Standards.** `NTSC`, `NTSC-443`, `NTSC-J`, `PAL`, `PAL-M`, `PAL-N` and `Mono`. No `SECAM` (VERIFIED: `RP1VEC_SUPPORTED_TV_MODES`). `PAL` on a 525-line mode is PAL-60: PAL-M timing with the 4.43 MHz carrier, as on the Pi 3 (VERIFIED: the code in `rp1vec_hw_setup`). `Mono` on 525 lines uses the NTSC family, with the 7.5 IRE pedestal, where the Pi 3 uses PAL-M timing with none (VERIFIED: the code). NTSC-J lowers the pedestal (VERIFIED).
- **Properties.** The connector has `TV mode` and no margin properties (VERIFIED: only `tv_mode_property` is attached). The KMS backend sets only the margins that a connector has (VERIFIED: `crates/neptron-kms/src/request.rs`, test `only_the_margins_the_connector_has_are_set`).
- **Interlace.** The driver sends each field alone and flips buffers per field from its interrupt, "to support 60fps update in interlaced modes" (VERIFIED: the comments and `rp1vec_hw_update`). So its vblank events come once per field (UNVERIFIED on hardware).
- **The plane.** One primary plane through `drm_simple_display_pipe`, formats XRGB8888, XBGR8888, ARGB8888, ABGR8888, RGB888, BGR888 and RGB565, no scaler (VERIFIED).

**How the TV path of the Pi 3 maps.**

| Part | Pi 4 | Pi 5 |
| --- | --- | --- |
| `TvStandard`, the four modes, the validator | Unchanged | Unchanged: the modes pass the driver (COMPUTED) |
| `TV mode` in the commit | Unchanged | Unchanged. `secam` is refused by the backend (no value of that name), so the menu shows it disabled (Q9) |
| The margins | Set to 0 | Not present, nothing to set |
| PAL-60 for 60 Hz games | Unchanged | Unchanged: `PAL` on a 525-line mode (VERIFIED) |
| The matrix entry | `pi_vc4_composite`, unchanged | New entry `pi5_rp1_composite`: driver `drm-rp1-vec`, compatible `raspberrypi,rp1vec`, connector `Composite`, 13 500 000 Hz fixed (NEPTRON's choice), interlace, `flip_per_field = true`, 720x576, quirks `tv_encoder` and `fixed_pixel_clock` |
| Picture position on a TV | Unchanged: it moves the placement in software (`docs/spec/picture-position.md`) | The same |
| The output rule | Section "The Pi 4" above: one reboot | The Pi 3 rule with the 3 s wait, no reboot, across two DRM cards (10.8) |

**Later, not in S09.** The RP1 VEC can give a 263-line NTSC 240p (59.826 Hz, the PC Engine rate) and other sample rates of 108 MHz / n, for example 6.75 MHz, close to the 6.712 MHz dot clock of a 320-wide Mega Drive game (COMPUTED). Both need a change of the mode table and of ADR 0012. They are not in S09.

**How the user selects composite.**

- Pi 3: with no file edited (section 3).
- Pi 4: with no file edited. With no HDMI display at the first boot, the Pi switches to composite with one reboot. From HDMI, the menu row switches. What stops a switch with no reboot is the firmware and the overlay: they turn HDMI off before Linux starts.
- Pi 5: with no file edited, as on the Pi 3. What the user must do is solder a wire to `J7` and ground.

### 10.5 Audio

**Facts.**

- Pi 4: a 3.5 mm jack with analog audio, the `snd_bcm2835` driver through the firmware (`dtparam=audio=on`), as on the Pi 3. The Pi 4 overlay sets `snd_bcm2835.enable_hdmi=0`, so HDMI audio comes from `vc4` (VERIFIED: fragment 19 of `vc4-kms-v3d-pi4-overlay.dts`). On composite the jack carries video and sound (VERIFIED in principle: the AV jack).
- Pi 5: no analog audio on the board. The RP1 has a PWM audio output that `audremap-pi5` routes to GPIO 12 and 13 (VERIFIED: overlay README); it needs a filter circuit (UNVERIFIED: the circuit).
- HDMI audio: one ALSA card per port, named `vc4-hdmi-0` and `vc4-hdmi-1` on both boards (VERIFIED: `card_name` of the BCM2711 and BCM2712 variants in `vc4_hdmi.c`). The card ids are UNVERIFIED. On a Pi 4 in composite state the HDMI nodes are disabled, so these cards do not exist (VERIFIED in principle: the overlay disables them).
- NEPTRON's `auto` of today never takes a `vc4-hdmi` card: the card has no ELD file, so its monitor is unknown (`docs/spec/audio-settings.md`, OP-102 point 2). On a Pi 4 on HDMI, `auto` takes the jack, so the TV is silent. On a Pi 5 on HDMI, `auto` takes the system default device, which can be the card of the other port (UNVERIFIED: the card order).

**Design.**

- On a Pi, when the driven connector is `HDMI-A-n` of `vc4`, `auto` takes the card `vc4-hdmi-(n-1)`. The monitor is known in this case: it is the display that answered with its EDID. The owner's decision Q5.
- Pi 5 on composite with no USB audio: no sound device but the HDMI cards. NEPTRON shows the notice of Q6 in the first run of a boot, and logs it in each run.
- `audremap-pi5` is not in S09. T117 may need it for the audio of an RGB board.

### 10.6 GPU

**Facts.**

- `v3d` gives OpenGL ES 3.1 on both boards: `essl_feature_level = 310`, `glsl_feature_level = 330` (VERIFIED: `v3d_screen.c` in Mesa). Mesa builds the V3D versions 4.2 (Pi 4) and 7.1 (Pi 5) (VERIFIED: `v3d_versions = ['42', '71']`).
- Buildroot's option `BR2_PACKAGE_MESA3D_GALLIUM_DRIVER_V3D` selects `vc4` at run time and EGL, and needs no LLVM (VERIFIED: Buildroot `mesa3d/Config.in`). The image has `vc4` and `softpipe` today.
- `kmsro`: on a Pi 4 and 5 the `vc4` card has no 3D engine. Mesa's `vc4_drm_screen_create` asks the card for V3D, gets no answer, and calls `kmsro_drm_screen_create`, which finds a render node on the platform bus and makes a `v3d` screen that allocates its scanout buffers as dumb buffers of the display card (VERIFIED: `vc4_drm_winsys.c`, `kmsro_drm_winsys.c`, `pipe_loader_drm.c` in Mesa). A display card with no Mesa driver of its name, such as `drm-rp1-vec`, gets `kmsro` as the fallback (VERIFIED: `pipe_loader_drm.c`, "kmsro supports lots of drivers, try as a fallback"). `kmsro` is built whenever a Gallium DRM driver is (VERIFIED: `with_gallium_kmsro` in Mesa's `meson.build`). That the RP1 device counts as a platform device for this search is UNVERIFIED.
- The GL cores of 0.2: Flycast needs GLES 3 (S11, `docs/spec/hw-render.md` section 9). PCSX ReARMed draws in software. Beetle PSX HW is for the PC only. So GLES 3.1 covers every core of 0.2 on these boards. Desktop GL stays out of 0.2 on the Pi (`hw-render.md` section 1.2).
- `hw-render.md` already has the checklist line for the context types of `v3d` through `kmsro`.

**Design.** Add `BR2_PACKAGE_MESA3D_GALLIUM_DRIVER_V3D=y`. Keep `vc4` (the Pi 3 and the display side of the Pi 4 and 5) and `softpipe`. No `v3dv` (Vulkan) in 0.2. The renderer is the GLES 2 path of the Pi 3. The `vc4` texture limit of 2048 does not apply on `v3d`; the renderer reads the limit from the caps. `gles_compare` on the Pi 4 is a checklist line.

### 10.7 Boot

**Facts.**

- The Pi 4 and the Pi 5 boot from an EEPROM boot loader. With an empty `BOOT_ORDER` the order is `0xf41`: SD card, then USB mass storage, then again (VERIFIED: `eeprom-bootloader.adoc`). The order that a new board ships with is UNVERIFIED. An early Pi 4 can need a boot loader update to boot from USB (VERIFIED: `boot-msd.adoc`).
- The Pi 5 boots USB only with a 5 A supply or with `usb_max_current_enable=1` in `config.txt`; a press of the power button on a failed USB boot allows it once (VERIFIED: `bootflow-eeprom.adoc`).
- The image finds its root by `PARTUUID`, and the storage script finds the disk of `/` in sysfs (section 5). So an image written to a USB stick boots with no change (UNVERIFIED on a Pi 4 or 5). `USB_STORAGE`, `USB_UAS`, `PCIE_BRCMSTB`, `USB_XHCI_HCD` and `RESET_RASPBERRYPI` are built in (VERIFIED: `.config`).
- The Pi 5 power button is a `gpio-keys` device named `pwr_button` that sends `KEY_POWER` (116) (VERIFIED: `bcm2712-rpi-5-b.dts`). `CONFIG_KEYBOARD_GPIO=m` today (VERIFIED). NEPTRON's input stack does not take a power button as a keyboard (VERIFIED: `looks_like_keyboard` and its test in `crates/neptron-input/src/key_map.rs`), so today the button does nothing in NEPTRON. A press on a board that is off, but connected to power, starts it (VERIFIED: `power-button.adoc`).
- The Pi 5 RTC: driver `rtc-rpi`, built in (`CONFIG_RTC_DRV_RPI=y`), with `RTC_HCTOSYS` and `RTC_SYSTOHC` (VERIFIED: `.config`). It keeps time with a battery on `J5`, or while the board has power (VERIFIED: `rtc.adoc`). The image has no network time client, so nothing sets the RTC (VERIFIED: no NTP in the init scripts or the BusyBox options).
- The Pi 5 fan is `pwm-fan` with cooling levels in the device tree (VERIFIED: `bcm2712-rpi-5-b.dts`). `CONFIG_SENSORS_PWM_FAN=m` today (VERIFIED). Modules load at boot through the coldplug of `S10mdev` (VERIFIED: the init script and the `$MODALIAS` line of `mdev.conf` in the target).
- The device trees of the Pi 5: `bcm2712-rpi-5-b`, `bcm2712d0-rpi-5-b` and `bcm2712-d-rpi-5-b` exist in the kernel and in the firmware tarball (VERIFIED). Which one the firmware loads on a D0 board is UNVERIFIED, so the image carries all three.
- The Pi 5 serial console of the development variant: the boot loader UART of the Pi 5 is `UART10` on the debug connector by default (VERIFIED: `eeprom-bootloader.adoc`). `disable-bt` is the overlay of the older boards (VERIFIED: README); the Pi 5 setting is UNVERIFIED.

**Design.**

- No EEPROM update in the image, and no `rpi-eeprom`. The user updates the boot loader with Raspberry Pi Imager when needed. The diagnostics page shows the boot loader date later (UNVERIFIED: where the device tree gives it).
- No `usb_max_current_enable`: it allows more USB current than the supply may give. The documentation of the image says: use the official 5 A supply on a Pi 5 for USB boot.
- Built in: `KEYBOARD_GPIO` (the button), `SENSORS_PWM_FAN` (the fan must run before any module loads under load), `DRM_RP1_VEC`, `I2C_BRCMSTB`.
- The power button: a press shuts down cleanly (Q8). With power control, the launcher opens the input device named `pwr_button` and reads it in the loop that watches the frontend. A press stops the frontend as a stop signal does, so the save RAM of the game is written, and then the launcher powers off. The firmware starts the board at the next press.
- The RTC: nothing to do in S09. A later network time task sets it.

### 10.8 The display card

**Facts.**

- Before ADR 0028, the launcher opened `/dev/dri/card0` unless the command line named a device, and the launch script names none (VERIFIED: `os/board/common/rootfs-overlay/usr/libexec/neptron/launch`). The launcher now opens every card that has a connector (`Held::every_display_card` in `apps/neptron-launch/src/device.rs`).
- On a Pi 4 and 5, `v3d` (`brcm,2711-v3d`, and the `v3d` node of the Pi 5) is a DRM device of its own with no connector, and `vc4` (`brcm,bcm2711-vc5`, `brcm,bcm2712-vc6`) is the display device (VERIFIED: the device trees). The Pi docs show HDMI on `card1` in an example (VERIFIED: `/sys/class/drm/card1-HDMI-A-1` in `conditional.adoc`). The order of the cards on the NEPTRON kernel is UNVERIFIED. So `card0` can be a card with no connector, and the frontend would find no output.
- On a Pi 5, HDMI is on the `vc4` card and composite on the `drm-rp1-vec` card. The output rule must see the connectors of both.

**Design (ADR 0028, accepted, because it changes the contract between the launcher and the frontend).** The launcher opens every DRM card that has at least one connector, keeps each one open for its life, and passes all of them to the frontend. The frontend runs the output rule over the connectors of all cards and uses the card of the chosen connector for KMS and for GBM. A Pi 3 and a PC have one such card, so nothing changes for them. T117 needs the same for `drm-rp1-dpi` on the Pi 5.

The forms, as built:

- `NEPTRON_DRM_FD` holds the cards in the order of their numbers, each as name and descriptor, for example `card1:7,card2:8`. A bare number is a list of one card with no name: `--device` and the KMS check give that form.
- The connector query is sysfs: the card `cardN` has a connector when a folder `/sys/class/drm/cardN-*` exists. A card whose query fails counts as a card with no connector.
- `run/output` holds the connector and its card, for example `Composite-1 card2`.
- Before its first commit on the chosen card, the frontend turns off the CRTC of every other card. A card that refuses the off commit is logged, and the output still opens.
- A card that the launcher cannot open is left out with a log line; the launcher stops only when no card opens. Before each run of the frontend the launcher lists the cards again and opens a card that came after its start, such as the RP1 card of a Pi 5 that binds late.
- The frontend looks up a connector by its card and its name, never by its name alone: a PC with two GPUs can have `HDMI-A-1` on each. The EDID, the capabilities, the class and the display watch come from the connector of the driven card. With no card, a connected connector of the name comes first. A card name that the launcher does not hold is an error of the open (`KmsError::CardPlan`), never the first card in its place; the next run gets the card after the launcher lists the cards again. `run/output` holds the card that opened.
- At the start of a KMS run, before any child starts, the frontend marks every descriptor of `NEPTRON_DRM_FD` close-on-exec (`KmsDisplay::launcher_cards`), also of a card that the run never takes. So a child such as `/bin/mount` of the boot switch of a Pi 4 does not get a DRM master. The start sees only the connectors of the cards in that list: a card that sysfs shows but the launcher does not hold is never the card of the run, and a relaunch whose kept card is not held takes the rule.

### 10.9 Checks with no hardware

**What QEMU can do.** QEMU 11.1.3 on this Mac has `raspi4b` and no Pi 5 machine (VERIFIED: `qemu-system-aarch64 -M help`). `raspi4b` has the CPU, the interrupt controller, DMA, the clocks, timers, GPIO, the UARTs, a frame buffer, SD/MMC, USB 2 (DWC2), the mailbox and the firmware properties, and lacks PCIe and the GENET Ethernet (VERIFIED: `docs/system/arm/raspi.rst` at `v11.1.3`). It has no `vc4` display, no HVS, no VEC and no `v3d` (VERIFIED: not in the list). QEMU starts the kernel directly, so the firmware, `config.txt` and the overlays play no part.

**Proposed checks.**

| Check | What it proves | Where |
| --- | --- | --- |
| The boot partition (extends `.github/check-pi-image.sh`) | `start4.elf`, `fixup4.dat`, the five new device trees, the two overlays, `neptron-output.txt` (empty), and the model sections of `config.txt` | CI and local, every build |
| The device trees with the overlays applied | For each model and state, the overlay of `config.txt` applied to the base tree with its parameters: Pi 4 HDMI (HDMI and DDC `okay`, VEC `disabled`), Pi 4 composite (VEC and pixel valve 3 `okay`, HDMI `disabled`), Pi 5 (HDMI and `rp1_vec` `okay`), Pi 3 unchanged. `os/board/rpi/check-device-trees.sh` with `fdtoverlay` and `fdtget` of the Buildroot `host-dtc` package; the script applies the parameter itself (see below) | Every build (`post-image.sh`) |
| The kernel options | `check-kernel-config.sh` also requires `I2C_BRCMSTB=y`, `DRM_RP1_VEC=y`, `KEYBOARD_GPIO=y`, `SENSORS_PWM_FAN=y`, `DRM_V3D=y` | Every build |
| Mesa | The target has the `v3d` driver. Not a check of the build: see below | Every build |
| QEMU `raspi4b` boot | The kernel boots on BCM2711, finds its root on the SD card, runs the init scripts, makes the share partition, and the launcher starts and reports no display. The first try in the build task decides if it stays; UNVERIFIED: that the SD controller of the model works with the Pi 4 device tree | Local, `cargo xtask os pi-boot`, one guest, 2 GiB (the fixed memory of `raspi4b`); not in CI at first (TCG on the arm runner) |
| Tier 1 and 2 | The matrix entries, the machine class (exists), the output rule of the Pi 4 with its reboot and its file, the rule over two cards on a Pi 5, the audio rule, the power button, with the fake display and a fake boot partition | `cargo xtask verify` |

**The result of the build (2026-12-03).** The device tree check runs in `post-image.sh` with `fdtoverlay` and `fdtget` of the Buildroot `host-dtc` package, not `dtmerge`: the script applies the two parameter forms that the image uses (a fragment list, and a `status` property) as `configuration/reference.adoc` of the docs describes them, and fails on any other form. The QEMU `raspi4b` boot is not kept: the first try, with the image's `Image`, `bcm2711-rpi-4-b.dtb`, its `cmdline.txt` without `quiet`, and the card grown to 1 GiB (QEMU takes only a power-of-two SD card), showed no line on either serial port in 900 s. A likely cause is `console=serial0`, a name that the Pi firmware rewrites and QEMU does not (UNVERIFIED). A fix would make QEMU do the work of the firmware, so the check stays out.

**The Mesa check is a gap.** Mesa 26 builds every Gallium driver into one `libgallium-<version>.so` and installs no file per driver, so no file name proves `v3d`. The library of this build holds the string `V3D_DEBUG` and the Pi 3 build before it did not (seen on 2026-12-03 with `grep -a`), but a debug string is no sure proof across Mesa versions. So the build has no Mesa check: the xtask test `mesa_gives_gles_on_vc4_and_v3d_without_llvm` pins `BR2_PACKAGE_MESA3D_GALLIUM_DRIVER_V3D=y`, and the GLES lines of the hardware checklist prove the driver on a Pi 4.

**What only hardware can check.** The firmware with each `config.txt`, the HDMI and composite pictures, the EDID, the audio, `kmsro` and GLES 3.1, the card order, USB boot, the power button, the fan. Section 10.13.

### 10.10 Cores on each board

- `data/cores` today: `fceumm`, `snes9x`, `genesis_plus_gx` and `fbneo` have no `machines` key, so they run on every class; `pcsx_rearmed` has `["pi3", "pi4", "pi5"]`; `beetle_psx_hw` has `["pc"]` (VERIFIED: the files). S11 adds Flycast for `pi4`, `pi5` and `pc` (`hw-render.md`, OP-118: Dreamcast and Naomi hidden on a Pi 3).
- The machine class comes from the GPU compatible string: `brcm,bcm2711-vc5` is a Pi 4, `brcm,bcm2712-vc6` or a `drm-rp1-*` driver is a Pi 5 (VERIFIED: `apps/neptron/src/machine.rs`; the strings match `bcm2711.dtsi` and `bcm2712.dtsi`).
- What changes: nothing in the lists. One image carries every core of the Pi; the Pi 3 hides what it cannot run. The Flycast library is on a Pi 3 card but never loads there.

### 10.11 What S09 leaves ready for T117

`docs/spec/video-output.md` is the design of T117 and T123. It changes two points of this list: the `[pi5]` line keeps `composite`, and a board include turns it off with `dtparam=composite=off`; the audio of a board is in its section 6.

- The launcher with several cards (10.8): the Pi 5 DPI is on the `drm-rp1-dpi` card.
- The model sections of `config.txt` and the remount-write-reboot path of `neptron-output.txt`: T117 adds its DPI overlay line in a file of the same kind.
- On a Pi 5, DPI and the VEC share clock resources (definition, `07-hardware-support-matrix.md`). The DPI file of T117 must turn the VEC off (`dtparam=composite=off` or no `composite`), and the output rule must not offer `Composite-1` then.
- The audio of an RGB board: `audremap` and `audremap-pi5` are T117's.
- The matrix entries of the Pi 4 and 5, and `pi5_rp1_dpi`, which exists.

### 10.12 The build plan

Commits, in order. Each builds and passes T0; the image builds after each `os` commit.

1. `docs(spec)`: this section (this commit).
2. `docs(adr)`: the launcher passes every display card (10.8).
3. `feat(launch)`: open every card that has a connector; the frontend takes the card of the chosen connector; `run/output` with the driver; tests with fake device nodes.
4. `feat(platform)`: the matrix entries `pi4_vc4_hdmi`, `pi5_vc4_hdmi` (1920x1080 at most, Q7) and `pi5_rp1_composite`; tests of detection and limits.
5. `build(os)`: the kernel options of 10.3 and 10.7 in the fragments by concern (`video.config`, `input.config`, `system.config`), and `check-kernel-config.sh`.
6. `build(os)`: the device trees `bcm2711-rpi-4-b`, `bcm2712-rpi-5-b`, `bcm2712d0-rpi-5-b`, `bcm2712-d-rpi-5-b`; the overlays `vc4-kms-v3d-pi4`, `vc4-kms-v3d-pi5`; `BR2_PACKAGE_RPI_FIRMWARE_VARIANT_PI4`; `genimage.cfg` and `post-image.sh`.
7. `build(os)`: `config.txt` with the model sections and `include neptron-output.txt`; the empty file; the development lines per model.
8. `build(os)`: Mesa `v3d`.
9. `feat(app)`: the Pi 4 output: the file writer, the reboot, the Video output row of a Pi 4, the recovery at power-on; tier 2 tests.
10. `feat(app)`: the Pi 5 rule over two cards; tier 2 tests.
11. `feat(audio)`: `auto` takes the HDMI card of the driven port on a Pi; tests.
12. `feat(app)`: the power button (Q8); tests.
13. `feat(app)`: SECAM disabled on a connector that has no such value (Q9); the crawler.
14. `build(os)` and `ci`: the device tree check with `fdtoverlay` and `fdtget` of `host-dtc`; the boot partition check in `.github/check-pi-image.sh`; the description of the target in `.github/image-targets.json`.
15. `feat(xtask)`: `os pi-boot` on `raspi4b`, if the first try reaches the launcher.
16. `docs`: `os/README.md`, `xtask/README.md`, `docs/ci.md`, and the lines of section 10.13 in `docs/hardware-checklist.md`.

**Paths beyond `os`:** `apps/neptron-launch`, `apps/neptron`, `crates/neptron-kms` (open by card), `crates/neptron-platform` and `data/hardware/matrix.toml`, `crates/neptron-audio`, `crates/neptron-settings` (the row), `crates/neptron-ui` (the confirm dialog, if it needs a new text), `xtask`, `.github/check-pi-image.sh`, `.github/image-targets.json`, `docs/adr`, `docs/ci.md`, `xtask/README.md`, `docs/hardware-checklist.md`. The task's "Owns" column has `os`, `docs/spec` and the checklist only, so the orchestrator widens it or splits the app work into a task of its own.

**Build time.** CI: the defconfig changes, so the first run builds cold, about 90 to 100 minutes against 83 to 90 today (UNVERIFIED: an estimate; the new parts are one Mesa driver, the kernel with a few options, and the files of the boot partition). Warm builds stay at about 2 to 3 minutes for the build step (`docs/ci.md`). Locally: one kernel and Mesa rebuild after the defconfig change (UNVERIFIED: the time on this Mac). The 16K kernel (choice B) would add a second kernel build.

### 10.13 Lines for the hardware checklist

All `needs-hardware`. The Pi 4 lines run on the owner's bench. The Pi 5 lines wait for a board.

**Pi 4 B**

1. First boot with an HDMI display: the menu on HDMI; record the card number of `vc4` and of `v3d`, the EDID, and the time to the first frame.
2. First boot on a 4K TV: 1920x1080 at 60 Hz.
3. A display on HDMI1 only: the menu on HDMI1. Displays on both ports: HDMI0.
4. HDMI sound: the TV plays it with `auto` (Q5); the card names and ids.
5. First boot with no HDMI display, a TV on the jack: one reboot after about 15 s, then the menu in NTSC 240p; record the total time.
6. The checks of section 6 for the Pi 3 on composite, on the Pi 4: standards, 240p and 480i timing, the 240p test suite, PAL-60, the jack sound.
7. The Video output row of a Pi 4 from composite to HDMI and back: one reboot each, the right output after it.
8. The recovery combination held from power-on in composite state: back to HDMI with a display, back to composite with none.
9. `neptron-output.txt` deleted by hand, and a power cut during its write: the Pi boots on HDMI.
10. That the included `dtparam=composite` reaches the overlay (the VEC is `okay` in `/proc/device-tree`).
11. Experiment E1, no product path until it works: `enable_tvout=1` with an HDMI display connected, and with none; record what the firmware does.
12. GLES 3.1 through `kmsro` on the `vc4` card (the line of S02); `gles_compare` passes.
13. USB boot from a stick, with no SD card.
14. 30 minutes of a game: no throttling in `dmesg`, no under-voltage.

**Pi 5 (no board on the bench)**

15. Boot on HDMI; record the boot loader date, the device tree that the firmware loaded, the card numbers.
16. 4K TV: 1920x1080 at 60 Hz. HDMI sound of the driven port.
17. Composite on `J7` with no `enable_tvout`: the menu on the TV, HDMI still works. If no picture, `enable_tvout=1`.
18. The composite timing: 240p field period about 16.652 ms, 288p about 19.968 ms, 480i flips once per field.
19. Each standard; `secam` shown disabled.
20. Composite with no USB audio: the notice of Q6.
21. The power button: a press shuts down, a press starts it (Q8). The fan runs under load.
22. GLES 3.1 through `kmsro` on the `vc4` card and on the `drm-rp1-vec` card.
23. USB boot with a 5 A supply.

### 10.14 The owner's decisions

Owner, 2026-12-03 (OP-134): option (a) for each of the ten questions of the design step. "Q1" to "Q10" elsewhere in this section name these decisions.

1. **Q1. The download.** One image for the Pi 3, 4 and 5. (Not taken: one image per board.)
2. **Q2. A Pi 4 with no HDMI display at boot.** At each boot with `output = auto`, after 15 s with no HDMI display, the Pi switches to composite with one reboot. (Not taken: only at the first boot of a new card; never automatic.) Experiment E1 on the owner's Pi 4 comes first: if the firmware itself chooses composite when no HDMI display answers, the build uses that and needs no reboot.
3. **Q3. A Pi 4 on composite, back to HDMI.** The Video output row of the Display panel on a Pi 4 (`auto`, `HDMI-A-1`, `HDMI-A-2`, `Composite-1`), with a confirm and a reboot. The recovery combination held from power-on sets Auto again. (Not taken: the row only; `neptron.toml` only.)
4. **Q4. The Pi 5 output rule.** As on the Pi 3: HDMI when a display answers, else composite, no reboot. (Not taken: composite only when named.)
5. **Q5. The sound of a Pi 4 on HDMI.** The TV on HDMI plays it: `auto` takes the HDMI port in use. The Pi 5 gets the same. (Not taken: the jack.)
6. **Q6. A Pi 5 on composite with no sound output on the board.** A notice when no sound device exists: "No sound output on this board. Connect a USB audio adapter." (Not taken: GPIO PWM audio; nothing.)
7. **Q7. A 4K panel.** At most 1920x1080 at 60 Hz on both boards until the bench measures 4K; the TV scales it. (Not taken: 4K at 60 Hz on the Pi 5 now; the preferred mode of the panel.)
8. **Q8. The Pi 5 power button.** A press shuts down cleanly (the game's save RAM is written), and a press starts the board again. (Not taken: the power dialog; nothing.)
9. **Q9. SECAM on the Pi 5 composite.** Shown disabled with the reason "Not on this board". (Not taken: hidden.)
10. **Q10. Two HDMI ports.** Either port works; with displays on both, HDMI0. (Not taken: HDMI0 only.)

### 10.15 Internal choices

The orchestrator's, recorded here and in the commit bodies:

- One kernel, `bcm2711_defconfig`, 4K pages, and the Cortex-A53 userland for all boards (10.2).
- Explicit overlay names per model section (`vc4-kms-v3d-pi4`, `vc4-kms-v3d-pi5`); no `overlay_map.dtb`. The Pi 3 and Zero 2 W keep `vc4-kms-v3d,composite` in their own sections, because the same line in `[all]` would turn HDMI off on a Pi 4.
- `dtparam=audio=on` only in the sections of the boards with a jack.
- `core_freq_fixed=1` only in `[pi3]` and `[pi02]`: their VEC and serial clock follow the core clock. The Pi 4 and 5 keep the firmware default until the bench shows a need.
- The Pi 4 composite state in an included file, empty for HDMI (10.4).
- Built-in drivers: `i2c-brcmstb`, `drm-rp1-vec`, `gpio-keys`, `pwm-fan`.
- The launcher passes every display card, with an ADR (10.8).
- The new matrix entries, and 13.5 MHz fixed on the RP1 VEC.
- No device trees for the Pi 400, Pi 500, CM4 or CM5: they are not targets. They can come as untested files later, as the Zero 2 W did.
- No EEPROM update, no `usb_max_current_enable`, no `hdmi_enable_4kp60`.
- No Vulkan (`v3dv`), no desktop GL, no 16K kernel in 0.2.
- The device tree check uses `fdtoverlay` and `fdtget` of the Buildroot `host-dtc` package and applies the overlay parameters itself; no `dtmerge` and no new external dependency.
- The QEMU `raspi4b` check, kept only if the first try reaches the launcher.

### 10.16 Errors and gaps in other documents

- `docs/definition/07-hardware-support-matrix.md`: "the Pi 5 composite output is the RP1 encoder: it takes pixel clocks from 6.75 to 21.6 MHz". True, but the line and field timing come from fixed tables, and the clock selects only the sample rate (10.4). Section 1 of this spec had the same reading and is corrected.
- `docs/spec/audio-settings.md` names one HDMI card id, `vc4hdmi`, which is the Pi 3 case. A Pi 4 or 5 has two cards, `vc4-hdmi-0` and `vc4-hdmi-1` (VERIFIED: the names; the ids are UNVERIFIED).
- The task brief names `~/.cache/neptron/buildroot` as the Buildroot tree. It holds only the images; the Buildroot tree is in `/opt/buildroot` of the `neptron-dev` container, and the kernel and Mesa sources are in the output volume.
- `data/hardware/matrix.toml` has no Pi HDMI entry (OP-114); 10.3 adds the Pi 4 and 5 ones.

### 10.17 Sources of this section

Read on 2026-12-03.

- The kernel: `raspberrypi/linux` commit `ea17ae02ca28483e508b05c7c44190c01a1ef8eb` (Linux 6.18.62), the source tree in `build/linux-custom` of the Docker volume `neptron-br-out-rpi-arm64-dev`: `arch/arm/boot/dts/overlays/README`, `vc4-kms-v3d-pi4-overlay.dts`, `vc4-kms-v3d-pi5-overlay.dts`, `overlay_map.dts`, `vec-gpio-pi5-overlay.dts`; `arch/arm64/boot/dts/broadcom/bcm2712-rpi-5-b.dts`, `bcm2712d0-rpi-5-b.dts`, `bcm2712-d-rpi-5-b.dts`, `bcm2712.dtsi`, `bcm2712-rpi.dtsi`, `rp1.dtsi`; `arch/arm/boot/dts/broadcom/bcm2711.dtsi`, `bcm2711-rpi-ds.dtsi`; `drivers/gpu/drm/rp1/rp1-vec/rp1_vec.c`, `rp1_vec_hw.c`, `rp1_vec.h`; `drivers/gpu/drm/vc4/vc4_hdmi.c`; `drivers/i2c/busses/i2c-brcmstb.c`; `drivers/rtc/rtc-rpi.c` and `Kconfig`; `arch/arm64/configs/bcm2711_defconfig`, `bcm2712_defconfig`; and `.config` of that build. The target folder of that output: `etc/init.d/S10mdev`, `etc/mdev.conf`, `lib/modules`.
- Mesa 26.1.8, `build/mesa3d-26.1.8` of the same volume: `meson.build`, `src/gallium/auxiliary/pipe-loader/pipe_loader_drm.c`, `src/gallium/winsys/kmsro/drm/kmsro_drm_winsys.c`, `src/gallium/winsys/vc4/drm/vc4_drm_winsys.c`, `src/gallium/drivers/v3d/v3d_screen.c`, `src/gallium/drivers/v3d/meson.build`.
- The firmware: `raspberrypi/firmware` commit `063bcab6c8a90efb0d19f69d88cbbc7ec79cab68`, the list of `boot/` in `build/rpi-firmware-063bcab6...` of the same volume.
- Buildroot 2026.08.1 in `/opt/buildroot` of `neptron-dev:17352d2811a96473`: `configs/raspberrypi4_64_defconfig`, `configs/raspberrypi5_defconfig`, `board/raspberrypi/linux-4k-page-size.fragment`, `config_4_64bit.txt`, `config_5.txt`, `package/rpi-firmware/Config.in` and `.mk`, `package/mesa3d/Config.in` and `.mk`.
- The Raspberry Pi documentation, `raspberrypi/documentation` commit `dca9d9cedacc285d6376b89a3079dfea04a304d2` (2026-12-02), under `documentation/asciidoc/computers/`: `config_txt/video.adoc`, `config_txt/audio.adoc`, `config_txt/boot.adoc`, `config_txt/conditional.adoc`, `configuration/audio-display.adoc`, `linux_kernel/building.adoc`, `raspberry-pi/eeprom-bootloader.adoc`, `raspberry-pi/boot-eeprom.adoc`, `raspberry-pi/bootflow-eeprom.adoc`, `raspberry-pi/boot-usb.adoc`, `raspberry-pi/boot-msd.adoc`, `raspberry-pi/power-button.adoc`, `raspberry-pi/rtc.adoc`.
- `RPi-Distro/raspi-config` commit `aabbd96212484856e324eff82d519a5ff243cd9b`, `raspi-config`: `do_composite` and `do_display_menu`.
- QEMU: `qemu/qemu` tag `v11.1.3`, `docs/system/arm/raspi.rst`; `qemu-system-aarch64 -M help` of QEMU 11.1.3 (Homebrew) on the development Mac.
- This repository: `apps/neptron-launch/src/device.rs`, `apps/neptron/src/machine.rs`, `crates/neptron-kms/src/connector.rs` and `request.rs`, `crates/neptron-input/src/key_map.rs`, `crates/neptron-modeline/src/policy/panel.rs`, `data/cores/*.toml`, `data/hardware/matrix.toml`, `docs/spec/audio-settings.md`, `docs/spec/hw-render.md`, `docs/spec/picture-position.md`, `docs/ci.md`, `.github/image-targets.json`, `os/configs/neptron_rpi_arm64_defconfig`, `os/board/rpi/*`.

## Sources

All fetched on 2026-11-13.

- Linux mainline `v6.18`: [`drivers/gpu/drm/vc4/vc4_vec.c`](https://github.com/torvalds/linux/blob/v6.18/drivers/gpu/drm/vc4/vc4_vec.c), [`drivers/gpu/drm/drm_atomic_state_helper.c`](https://github.com/torvalds/linux/blob/v6.18/drivers/gpu/drm/drm_atomic_state_helper.c), [`drivers/gpu/drm/drm_connector.c`](https://github.com/torvalds/linux/blob/v6.18/drivers/gpu/drm/drm_connector.c), [`drivers/gpu/drm/tests/drm_modes_test.c`](https://github.com/torvalds/linux/blob/v6.18/drivers/gpu/drm/tests/drm_modes_test.c); the file at `v6.1`, `v6.2`, `v6.3`, `v6.10` and `v6.12` for the version of each feature; the [commit list of `vc4_vec.c`](https://github.com/torvalds/linux/commits/master/drivers/gpu/drm/vc4/vc4_vec.c).
- The [DRM documentation](https://docs.kernel.org/gpu/drm-kms.html#analog-tv-connector-properties), analog TV connector properties.
- Raspberry Pi fork: [`rpi-6.18.y` `vc4_vec.c`](https://github.com/raspberrypi/linux/blob/rpi-6.18.y/drivers/gpu/drm/vc4/vc4_vec.c), [`rpi-6.18.y` `rp1_vec.c`](https://github.com/raspberrypi/linux/blob/rpi-6.18.y/drivers/gpu/drm/rp1/rp1-vec/rp1_vec.c), [`rpi-6.12.y` `vc4_crtc.c`](https://github.com/raspberrypi/linux/blob/rpi-6.12.y/drivers/gpu/drm/vc4/vc4_crtc.c), [`rpi-6.12.y` overlay README](https://github.com/raspberrypi/linux/blob/rpi-6.12.y/arch/arm/boot/dts/overlays/README) and [`vc4-kms-v3d-overlay.dts`](https://github.com/raspberrypi/linux/blob/rpi-6.12.y/arch/arm/boot/dts/overlays/vc4-kms-v3d-overlay.dts); commit `21b410140c47` (`Makefile`, 6.12.61).
- Raspberry Pi documentation sources, branch `master` of [raspberrypi/documentation](https://github.com/raspberrypi/documentation): `config_txt/video.adoc`, `config_txt/audio.adoc`, `config_txt/conditional.adoc`, `config_txt/overclocking.adoc`, `config_txt/what_is_config_txt.adoc`, `legacy_config_txt/video.adoc`, `configuration/audio-display.adoc`; and the [Linux kernel page](https://www.raspberrypi.com/documentation/computers/linux_kernel.html).
- [raspberrypi/firmware](https://github.com/raspberrypi/firmware) commit `063bcab6c8a9`, `boot/LICENCE.broadcom`.
- Buildroot 2026.08.1 in `/opt/buildroot` of the `neptron-dev` image: `configs/raspberrypi*_defconfig`, `board/raspberrypi/*`, `package/rpi-firmware/*`, `package/mesa3d/Config.in`.
- [QEMU Raspberry Pi boards](https://www.qemu.org/docs/master/system/arm/raspi.html).
- [nesdev cycle reference chart](https://www.nesdev.org/wiki/Cycle_reference_chart).
- Community, UNVERIFIED: [pinouts.ru, Pi AV jack](https://pinouts.ru/HeadsetsHeadphones/Raspberry_pi_composite_vi.shtml), [The Pi Hut AV cable](https://thepihut.com/products/adafruit-a-v-and-rca-composite-video-audio-cable-for-raspberry-pi), RetroPie forum threads [91393](https://retropie.org.uk/forum/post/91393) and [165865](https://retropie.org.uk/forum/post/165865).
- This repository: `docs/definition/`, ADRs 0007, 0009, 0010, 0011, OP-030, OP-047, OP-054, OP-070, OP-096, `os/README.md` and `os/`, `crates/neptron-modeline`, `crates/neptron-safety`, `crates/neptron-kms`, `crates/neptron-video`, `crates/neptron-audio`, `apps/neptron`, `data/hardware/matrix.toml`, `docs/hardware-checklist.md`, and `.github/image-targets.json` and `docs/ci.md` on the branch `ci/setup`.
