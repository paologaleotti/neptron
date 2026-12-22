# RGB boards on the GPIO pins: research

This file is the research of task T117 (a CRT on the RGB pins of a Raspberry Pi). It reads the public sources of the kernel, the firmware documents and the projects that drive the GPIO boards VGA666, RGB-Pi, Pi2SCART and the Recalbox RGB Dual. `docs/spec/rgb-boards.md` is the design that uses it. `docs/spec/video-output.md` is the contract of the output choice, and section 9 of this file lists what the research changes in it.

The research holds no product code. It copies no code. It quotes a few lines of source only where the exact text is the fact.

## How to read the marks

- **VERIFIED**: read in the named source on 2026-12-14, at the named file and line. A statement about kernel code is a statement about the source text, not a hardware result.
- **REPORTED**: a user or a project says it works on hardware. One report, not a NEPTRON bench result.
- **LIKELY**: an inference from verified code or from a reported practice. The text gives the reason.
- **UNVERIFIED**: no source settles it. It is a line of the hardware checklist in `docs/spec/rgb-boards.md`.
- **COMPUTED**: arithmetic on verified values.

"The kernel" is `raspberrypi/linux` at commit `ea17ae02ca28483e508b05c7c44190c01a1ef8eb` (branch `rpi-6.18.y`, Linux 6.18.62), the commit that the Pi image pins (`os/configs/neptron_rpi_arm64_defconfig`, line 35). Line numbers are at that commit.

## 1. Sources

| Id | Source | Licence | Read |
| --- | --- | --- | --- |
| K1 | Kernel `drivers/gpu/drm/vc4/vc4_dpi.c` | GPL-2.0-only (SPDX line 1) | whole file |
| K2 | Kernel `drivers/gpu/drm/vc4/vc4_crtc.c` | GPL-2.0-only | lines 350 to 460, 700 to 720 |
| K3 | Kernel `drivers/clk/bcm/clk-bcm2835.c` | GPL-2.0+ (SPDX line 1) | lines 940 to 1320, 1630 to 1660, 1890 to 1945, 2100 to 2160 |
| K4 | Kernel `arch/arm/boot/dts/broadcom/bcm283x.dtsi`, `bcm270x.dtsi`, `bcm2711.dtsi` | GPL-2.0 (device trees of the kernel) | pin groups, clocks, the `dpi` node |
| K5 | Kernel `drivers/gpu/drm/rp1/rp1-dpi/rp1_dpi.c` | GPL-2.0-or-later | whole file |
| K6 | Kernel `drivers/gpu/drm/rp1/rp1-dpi/rp1_dpi_hw.c` | GPL-2.0-or-later | lines 300 to 520 |
| K7 | Kernel `drivers/gpu/drm/rp1/rp1-dpi/rp1_dpi_pio.c` | GPL-2.0-only | lines 1 to 120, 530 to 614 |
| K8 | Kernel `arch/arm64/boot/dts/broadcom/rp1.dtsi`, `bcm2712-rpi-5-b.dts` | GPL-2.0 | the `rp1_dpi` node, pin groups, labels |
| K9 | Kernel overlays `vc4-kms-dpi-generic-overlay.dts`, `vc4-kms-dpi.dtsi`, `vc4-kms-vga666-overlay.dts`, `audremap-overlay.dts`, `vc4-kms-v3d-pi5-overlay.dts`, `hat_map.dts`, and the overlay `README` | GPL-2.0 | whole files; README lines 865 to 890, 1179 to 1200, 5977 to 6030, 6345 to 6404, 6476 to 6483 |
| K10 | Kernel `drivers/staging/vc04_services/bcm2835-audio/bcm2835.c` | GPL-2.0 | lines 14 to 21 |
| D1 | Raspberry Pi documentation, `config_txt/video.adoc` and `legacy_config_txt/video.adoc` ([repository](https://github.com/raspberrypi/documentation)) | CC-BY-SA-4.0 | the DPI keys, `disable_fw_kms_setup` |
| D2 | Raspberry Pi HAT documents, `eeprom-format.md` and `devicetree-guide.md` ([repository](https://github.com/raspberrypi/hats)) | no licence file stated | the UUID rule, the `/hat` node, the GPIO map |
| D3 | Raspberry Pi news, ["How we added interlaced video to Raspberry Pi 5"](https://www.raspberrypi.com/news/how-we-added-interlaced-video-to-raspberry-pi-5/), 5 March 2025 | blog text, all rights reserved | the PIO rules |
| R1 | Recalbox, [`projects/recalbox-rgb-dual`](https://gitlab.com/recalbox/recalbox/-/tree/master/projects/recalbox-rgb-dual): `recalboxrgbdual.c`, `mode_logic.h`, the overlays, `hat_map.dtb` | the C file: GPL-2.0-or-later (its header); the rest: the Recalbox licence (see below) | read 2026-12-14 |
| R2 | Recalbox, [`package/recalbox-crt/S13crt`](https://gitlab.com/recalbox/recalbox/-/blob/master/package/recalbox-crt/S13crt) and `board/recalbox/fsoverlay/recalbox/scripts/recalbox-utils.sh` | Recalbox licence | read 2026-12-14 |
| R3 | Recalbox, `board/recalbox/rpi/kernel_patches/6.12/` (`0004-linux-vc4-dpi-enable-interlace.patch`, `0005-linux-bcm-clk-add-roundup-ability-to-the-clock-divis.patch`, `0010-Move.Composite.Sync.generation.into.the.kernel.patch`) | patches to GPL-2.0 kernel files, in a repository under the Recalbox licence | read 2026-12-14 |
| P1 | RGB-Pi, [`mortaca/RGB-Pi`](https://github.com/mortaca/RGB-Pi): `README.md`, `FAQ.md`, `overlays/rgb-pi.dtbo` (decompiled with `dtc`) | no licence stated | read 2026-12-14 |
| P2 | [`zfleeman/lakka-rgb-pi-pi5`](https://github.com/zfleeman/lakka-rgb-pi-pi5): `README.md`, `rgb-pi-crt.txt`, `switchres.ini` | MIT | read 2026-12-14 |
| P3 | [`Vykyan/retroTINK-setup`](https://github.com/Vykyan/retroTINK-setup): `config.txt`, `README.md` (last change 2018) | no licence stated | read 2026-12-14 |
| P4 | [`Wachi7/crt-for-retropie`](https://github.com/Wachi7/crt-for-retropie), a fork of the krahsdevil project (the original repository `krahsdevil/crt-for-retropie` gives "Not Found" on 2026-12-14): `boot/config.txt` | GPL-3.0 | read 2026-12-14 |
| P5 | [`D0023R/linux_kernel_15khz`](https://github.com/D0023R/linux_kernel_15khz), tree at its head of 2026-12-12 | GPL-2.0 | the file list |
| P6 | Pi2SCART: a shop page ([Arcade Express](https://www.arcadexpress.com/en/video-converters/259-tarjeta-pi2scart.html)) and RetroPie forum posts found by search; no maker document was found | not applicable | 2026-12-14 |
| P7 | Batocera wiki [`batocera-and-crt-rpi`](https://wiki.batocera.org/batocera-and-crt-rpi) | not reached: the server answered 503 on 2026-12-14 | search summary only |
| P9 | pigpio, [`joan2937/pigpio`](https://github.com/joan2937/pigpio) `pigpio.c` at `master` | public domain (the Unlicense text in the file header, lines 1 to 25) | 2026-12-14: lines 510 to 520, 7895 to 7910, 12960 to 12975, 13810 to 13825 |
| P8 | Batocera, [`batocera-linux/batocera.linux`](https://github.com/batocera-linux/batocera.linux), the whole file tree of `master` (10 771 paths, through the GitHub tree API) | GPL-2.0 and others | 2026-12-14 |
| K11 | `torvalds/linux` `drivers/gpu/drm/vc4/vc4_dpi.c` at `master`, and `raspberrypi/linux` `vc4_dpi.c` at the heads of `rpi-6.12.y`, `rpi-6.18.y`, `rpi-6.19.y`, `rpi-7.0.y`, `rpi-7.1.y` | GPL-2.0-only | 2026-12-14: the interlace refusal only |
| K12 | `torvalds/linux` `drivers/clk/bcm/clk-bcm2835.c` at tag `v4.19` | GPL-2.0+ | lines 916 to 935, 1065, 1116 |
| D4 | Broadcom, "BCM2835 ARM Peripherals", 6 February 2012, [`RP-008249-DS-bcm2835-peripherals.pdf`](https://pip.raspberrypi.com/documents/RP-008249-DS-bcm2835-peripherals.pdf), section 6.3 "General Purpose GPIO Clocks", pages 105 and 107 | © Broadcom, all rights reserved | 2026-12-14 |
| D5 | Raspberry Pi, "Using a DPI display", RP-003471-WP, version 1.1, 27 April 2022 | © Raspberry Pi Ltd | 2026-12-14: the visible part only |
| G1 | `raspberrypi/linux` issue [#2668](https://github.com/raspberrypi/linux/issues/2668) "Why is the interlaced mode disabled in the DPI?", 2018-08-30 to 2021-11-18 | GitHub text | 2026-12-14 |
| G2 | `raspberrypi/linux` pull request [#4710](https://github.com/raspberrypi/linux/pull/4710) "Enable interlaced video mode", 2021-11-18, closed without merge | GitHub text | 2026-12-14, with its four comments |
| G3 | `raspberrypi/linux` pull requests [#6529](https://github.com/raspberrypi/linux/pull/6529) "RP1 DPI: Add interlaced modes" (merged 2024-12-11), [#6535](https://github.com/raspberrypi/linux/pull/6535), [#6695](https://github.com/raspberrypi/linux/pull/6695), [#6826](https://github.com/raspberrypi/linux/pull/6826), [#7010](https://github.com/raspberrypi/linux/pull/7010) | GitHub text | 2026-12-14 |
| F1 | Raspberry Pi forum, ["DPI Specifics"](https://forums.raspberrypi.com/viewtopic.php?t=261665), posts of 2020-01-13 and 2021-03-10 | forum text | 2026-12-14 |
| F2 | Raspberry Pi forum, ["PI2SCART settings for 480p / 480i"](https://forums.raspberrypi.com/viewtopic.php?t=187586), July and August 2017 | forum text | 2026-12-14 |
| F3 | Eric Anholt, reply to "clk: bcm2835: Limit PCM clock to OSC and PLLD_PER", linux-kernel, 2017-05-31 ([archive](https://lkml.rescloud.iu.edu/1705.3/05828.html)) | mailing list text | 2026-12-14 |
| R4 | Recalbox, `package/recalbox-crt/crt-config/modes.txt` and `timings.txt` | Recalbox licence | 2026-12-14 |
| R5 | Recalbox, [merge request !1325](https://gitlab.com/recalbox/recalbox/-/merge_requests/1325) "rpi4: add rpi-dpidac + kernel patch for dpi interlace mode", 2020-12-03 | GitLab text | 2026-12-14 |

**The Recalbox licence.** `LICENSE.md` at the root of the Recalbox repository forbids sale and any "commercial product or activity" without authorization, and asks for the complete source of a modified redistribution. This is not an open source licence, and it is not compatible with the licences of NEPTRON. NEPTRON copies no Recalbox file: no overlay, no script, no table. `recalboxrgbdual.c` itself carries a GPL-2.0-or-later header, but NEPTRON does not need it (section 3.4). The facts below are facts about the hardware and the behaviour, read from the files; facts are not copyrightable, and NEPTRON writes its own text and code.

**The patches that NEPTRON would carry.** Only one: the change that lets `vc4_dpi.c` accept an interlaced mode (section 2.3). It deletes three lines of a GPL-2.0-only file. NEPTRON writes this patch itself, from the kernel source, as a GPL-2.0-only change to the kernel, and does not copy the Recalbox file R3. The 15 kHz patch set P5 has no Raspberry Pi patch (VERIFIED: its `linux-6.18` folder has nine patches for the DRM core, amdgpu, radeon and i915 only), so the Pi needs nothing from it.

## 2. The Pi 3 and the Pi 4 (vc4)

### 2.1 The DPI block and its formats

- The DPI block is `dpi@7e208000`, compatible `brcm,bcm2835-dpi`, with the clocks `core` (VPU) and `pixel` (`BCM2835_CLOCK_DPI`), disabled by default (VERIFIED: K4 `bcm283x.dtsi` lines 349 to 355). The Pi 4 tree does not change these clocks (VERIFIED: no `dpi` line in `bcm2711.dtsi`).
- The bus format comes from the first bus format of the connector. `RGB666_1X18` is "18BIT_666_RGB_1" (mode 5), `RGB666_1X24_CPADHI` is "18BIT_666_RGB_2" (mode 6), `RGB565_1X16` and `RGB565_1X24_CPADHI` are modes 2 and 3, `RGB888_1X24` is 24-bit; the BGR variants set `DPI_ORDER_BGR`. An unknown format logs "Unknown media bus format" and keeps 18-bit mode 1 (VERIFIED: K1 lines 161 to 207).
- `rgb_order` (`rgb`, `bgr`, `grb`, `brg`) overrides the order (VERIFIED: K1 lines 210 to 213, 372 to 384).
- Sync: with `DRM_MODE_FLAG_CSYNC` the DE pin carries composite sync, inverted with `NCSYNC`. Else DE is data enable, and each sync is negative with `NHSYNC`/`NVSYNC`, positive with `PHSYNC`/`PVSYNC`, and off with neither flag (VERIFIED: K1 lines 222 to 237). So composite sync on a Pi 3 and 4 is on GPIO 1, the DE pin.
- `vc4_dpi_encoder_disable` only stops the pixel clock (VERIFIED: K1 lines 122 to 134). It does not write `DPI_C`.
- The CRTC accepts any mode except double scan (VERIFIED: K2 lines 706 to 717). The panel bridge of `panel-dpi` adds no mode check. So NEPTRON can commit a mode that is not the panel timing of the overlay (LIKELY: no `mode_valid` in the chain other than K1 and K2; Recalbox and RGB-Pi OS change modes at run time on the same driver, REPORTED by P2).

### 2.2 The pixel clock: a fractional divider of fixed parents

This is the most important finding of the research for the Pi 3 and 4.

- The DPI pixel clock is a "per" clock of the clock manager with 4 integer bits and 8 fractional bits of divider, `tcnt_mux = 17`, no MASH flag and no `low_jitter` flag (VERIFIED: K3 lines 2140 to 2147).
- Its parents are `gnd`, `xosc`, `testdebug0`, `testdebug1`, `plla_per`, `pllc_per`, `plld_per`, `pllh_aux` (VERIFIED: K3 lines 1634 to 1643). DPI does not set `set_rate_parent`, so a rate change never changes a PLL.
- `clk_set_rate` takes, for each parent, the divider `parent / rate` truncated to 8 fractional bits and clamped to 1.0 to 15.996, and keeps the parent whose result is nearest to the asked rate (VERIFIED: K3 `bcm2835_clock_choose_div` lines 948 to 981, `bcm2835_clock_determine_rate` lines 1273 to 1320). On a Pi 3 a PLLC parent is skipped (VERIFIED: K3 lines 1286 to 1297).
- `xosc` is 19.2 MHz on a Pi 3 and 54 MHz on a Pi 4 (VERIFIED: K4 `bcm283x.dtsi` line 514, `bcm2711.dtsi` lines 627 to 628). The PLL rates are set by the firmware and are not in the kernel tree. `plld_per` is 500 MHz on a Pi 0 to 3 and 750 MHz on a Pi 4 (LIKELY: three independent sources agree, section 10.2; no Raspberry Pi document states it).
- So the reachable clocks are:
  - From `xosc`: 19.2 / D MHz on a Pi 3 and 54 / D MHz on a Pi 4, D from 1 to 15.996 in steps of 1/256. On a Pi 3 the highest clock from `xosc` is 19.2 MHz (COMPUTED).
  - From `plld_per`: from about 31.3 MHz up on a Pi 3 and from about 46.9 MHz up on a Pi 4, with the LIKELY PLL rates above (COMPUTED: rate / 15.996).
  - Between 19.2 MHz and about 31.3 MHz a Pi 3 has no parent with a fixed, known rate that reaches the rate. `pllc_per` is skipped (above), `plla_per` is "off and unused" (F3), and `pllh_aux` is a divider of the HDMI PLL, which "may change rate or be disabled behind Linux's back" (F3). The nearest result can then be far from the asked rate. Section 10.2 settles the example 25.175 MHz with numbers: it gives 19.2 MHz, a line rate of 24.0 kHz. The DRM mode keeps the asked clock, so no program sees the difference. **This is a monitor-safety fault on the DPI path of a Pi 3 at 31 kHz.**
- A divider with a fractional part gives a clock whose periods alternate between two lengths. The divider "operates by periodically dropping source clock pulses", and the output "will periodically switch between" source / DIVI and source / (DIVI + 1); a non-MASH divider is "equivalent" to the 1-stage MASH (VERIFIED: D4 section 6.3, page 105, and the MASH field table, page 107). So the jitter is one parent period: 52.1 ns on a Pi 3 from `xosc`, 18.5 ns on a Pi 4 from `xosc`, 2.0 ns from a 500 MHz `plld_per` (COMPUTED). At 6.4 MHz a pixel is 156 ns, so a Pi 3 pixel edge from a fractional `xosc` divider can move by a third of a pixel. Section 10.3 says what this means on a tube.
- The practice of every project agrees: the RGB-Pi cable uses 6.4 MHz (P1 `README.md`, `hdmi_timings=... 6400000`), Recalbox uses 6.4 MHz for its 320x240 mode (R1 `recalboxrgbdual.c` lines 214 to 216), crt-for-retropie and the RetroTINK setup use 9.6 MHz (P4 `boot/config.txt`, P3 `config.txt` line 29). 6.4 and 9.6 MHz are 19.2 MHz divided by 3 and by 2 (COMPUTED). For wide modes Recalbox uses about 39 MHz super resolutions (1920 pixels, `38937600`, R1 line 229), from a PLL parent. Recalbox also carries a clock patch, "add roundup ability to the clock divisor", whose message says that the stock rounding "made clocks for low definitions having bad calculation" (R3 `0005`). Section 10.4 shows what that patch does to the grid clocks.
- **Consequence.** A clock that is `xosc` divided by a whole number, and that is a whole number of kHz, is exact and has no fractional part. Then the parent choice is fixed too: `xosc` gives an error of zero, and the comparison keeps the first parent with the smallest error, so a later parent cannot replace it (VERIFIED: the strict `<` at K3 line 1302, `xosc` is parent 1). The whole-kHz clocks of this grid are (COMPUTED):
  - Pi 3: 19 200, 9 600, 6 400, 4 800, 3 840, 3 200, 2 400, 1 920, 1 600, 1 280 kHz (D = 1, 2, 3, 4, 5, 6, 8, 10, 12, 15).
  - Pi 4: 54 000, 27 000, 18 000, 13 500, 10 800, 9 000, 6 750, 6 000, 5 400, 4 500, 3 600 kHz (D = 1, 2, 3, 4, 5, 6, 8, 9, 10, 12, 15).
- Line rates on the grid (COMPUTED): a Pi 3 at 6 400 kHz with a total of 407 gives 15.725 kHz; at 19 200 kHz with 1 220, 15.738 kHz; at 19 200 kHz with 610, 31.475 kHz. A Pi 4 at 6 750 kHz with 429 gives 15.734 kHz; at 27 000 kHz with 1 716, 15.734 kHz; at 27 000 kHz with 858, 31.469 kHz. All are inside `generic_15` (15.625 to 15.750 kHz) or `pc_31_120` (31.4 to 31.6 kHz).
- A Pi 3 cannot make 640 active pixels at 31 kHz on the `xosc` grid: 19.2 MHz over 31.47 kHz is a total of 610 pixels, and the porches of `pc_31_120` at 90 % of their nominal time take 117 of them, so at most 493 active pixels (COMPUTED). A whole divider of `plld_per` can (section 10). Recalbox's `p640x480` mode uses 25.452 MHz (R1 line 322); on a Pi 3 that clock gives 31.26 MHz and a line rate of 38.7 kHz (COMPUTED, section 10.2).

### 2.3 Interlace

- `vc4_dpi_encoder_mode_valid` refuses every interlaced mode with `MODE_NO_INTERLACE` (VERIFIED: K1 lines 255 to 262). This is the only interlace check on the DPI path.
- The pixel valve already has an interlace path for every encoder: for an encoder that is not the VEC it delays the vertical sync of the odd field by half a line and gives the odd field one back porch line more than the even field (VERIFIED: K2 lines 400 to 440).
- Recalbox deletes the three lines of the check (R3 `0004`, dated 2022-02-18, carried for kernels 5.10, 5.15, 6.1, 6.6 and 6.12) and ships 480i and 576i modes in its RGB Dual driver on the Pi 3 and 4 (VERIFIED: R1 lines 290 to 318, modes `i768x576` and `i640x480` with `DISPLAY_FLAGS_INTERLACED`). So the patch is in use since 2022 (REPORTED by its use; no NEPTRON bench result).
- The author of the Pi 5 interlace work says that the interlace restriction of the Pi 0 to 4 is in the vc4 driver and came from upstream (D3, a comment reply).
- Page flips: the vc4 driver signals one flip per frame (LIKELY: `flip_per_field = false` today; no source read says otherwise).

### 2.4 Pins

- Every DPI pin group uses ALT2, with GPIO 0 the pixel clock, GPIO 1 data enable (or composite sync), GPIO 2 vertical sync, GPIO 3 horizontal sync, colour from GPIO 4 (VERIFIED: K4 `bcm270x.dtsi` lines 190 to 235; the function of each pin is fixed by the SoC). So **the sync pins are the same in every format**: a wrong format choice gives wrong colours, never a pixel signal on a sync pin (LIKELY from the fixed functions; the colour pins differ by format).
- The groups that leave GPIO 0 and 1 free are the `gpio2` groups: `dpi_18bit_gpio2` (2 to 21), `dpi_18bit_cpadhi_gpio2` (2 to 9, 12 to 17, 20 to 25), `dpi_16bit_gpio2`, `dpi_16bit_cpadhi_gpio2` (VERIFIED: K4 lines 190 to 235). There is no 24-bit `gpio2` group on the Pi 3 and 4.
- The stock overlay `vc4-kms-dpi-generic` uses the `gpio0` groups for every format (VERIFIED: K9, `pinctrl-0 = <&dpi_18bit_gpio0>` and the format parameters).

### 2.5 Sound

- The analog jack of the Pi 3 and 4 is the PWM of the SoC, routed by the `audio_pins` node (VERIFIED: K9 `audremap-overlay.dts`).
- `audremap,pins_18_19` moves the PWM to GPIO 18 and 19 with function ALT5 (VERIFIED: K9 `audremap-overlay.dts` lines 28 to 30). Its `enable_jack` parameter "Does nothing on BCM2711" (VERIFIED: K9 README line 870). So on a Pi 4 the jack is silent when the PWM goes to GPIO 18 and 19 (LIKELY), and on a Pi 3 the jack is silent unless `enable_jack` is set (LIKELY from the README text).
- `snd_bcm2835` turns on the headphone device by default (VERIFIED: K10 line 15, `enable_headphones = true`), so the `bootargs` line of `audremap` is not needed for the default.

## 3. The Pi 5 (RP1)

### 3.1 The DPI block and its formats

- The DPI is `rp1_dpi`, compatible `raspberrypi,rp1dpi`, on its own DRM device `drm-rp1-dpi` (VERIFIED: K8 `rp1.dtsi` lines 1215 to 1230; K5 line 283). The Pi 5 tree maps the vc4 labels `dpi`, `dpi_18bit_gpio0`, `dpi_18bit_gpio2` and the others to the RP1 node and groups (VERIFIED: K8 `bcm2712-rpi-5-b.dts` lines 228 to 239). So the overlay `vc4-kms-dpi-generic` and a pin overlay that names the vc4 labels work on a Pi 5 too (LIKELY; REPORTED by P2 with `vc4-kms-dpi-generic,rgb666-padhi`).
- The probe waits (`-EPROBE_DEFER`) until a panel or a bridge is found (VERIFIED: K5 lines 313 to 318).
- **Colour depth.** With `RGB666_1X18` (mode 5, the VGA666 wiring) the comment says "due to a HW limitation, bit-depth is effectively RGB444" (VERIFIED: K6 line 352). With `RGB565_1X16` (mode 2) it is "effectively RGB535" (K6 line 344), so 13 bits, not 12. Mode 6 (`RGB666_1X24_CPADHI`, the RGB-Pi and RGB Dual wiring) and 24-bit keep full depth (VERIFIED: K6 lines 356 to 374). The default bus format of the driver is `RGB666_1X18` "for compatibility with vc4 and VGA666-style boards, even though RP1 hardware cannot achieve the full 18-bit depth" (VERIFIED: K5 lines 55 to 62).
- The pin groups for modes 2 and 5 carry the comment "not fully supported by RP1" (VERIFIED: K8 `rp1.dtsi` lines 757 and 787).

### 3.2 The pixel clock

- The driver takes the video PLL: it sets the VCO between 1 and 1.33 GHz and the PLL output between 100 and 200 MHz, then divides by a whole number to the pixel clock. The comment says: "NB: this prevents concurrent use of DPI and VEC!" (VERIFIED: K5 lines 157 to 177). So composite must be off on a Pi 5 with a board.
- `mode_valid` takes 1 MHz to 200 MHz (VERIFIED: K5 lines 239 to 242). The driver logs the asked and the obtained rates (K5 lines 184 to 188).
- So the Pi 5 has no grid problem: the PLL is set for each mode (LIKELY that the obtained rate is within a few ppm; the log line shows it on the bench).

### 3.3 Interlace and composite sync

- With `CONFIG_RP1_PIO` not reachable, `mode_valid` refuses interlace (VERIFIED: K5 lines 235 to 238).
- The DPI block cannot make a correct vertical sync in interlace. The driver calls it "Experimental interlace support" and needs PIO to regenerate VSYNC from HSYNC and DE, "which *must* both be mapped to GPIOs 1, 3" (VERIFIED: K6 lines 489 to 500). PIO can make either composite sync or the interlaced VSYNC, not both (VERIFIED: K7 lines 9 to 18). PIO sync can jitter up to 5 ns (K7 line 17; D3).
- The probe sets `sync_gpios_mapped` only when GPIO 1, 2 and 3 are all in a `dpi` pin group (VERIFIED: K5 lines 385 to 415).
- **A failed PIO start does not fail the commit.** `rp1dpi_pio_start` returns `-EINVAL` and logs "DPI needs GPIOs 1-3 for Interlace or CSync" when the pins are missing (VERIFIED: K7 lines 547 to 550), but `rp1dpi_pipe_update` ignores its return value (VERIFIED: K5 lines 103 to 104). So the atomic commit of an interlaced mode succeeds, and the pins carry the DPI's own VSYNC, which in interlace is the "helper signal" and not a valid vertical sync (K6 lines 489 to 500). The same holds for a composite sync mode with no GPIO 1. **The validator is the only wall.**
- D3 says DE "*must* be output on GPIO1, whether it's used or not", and that the DPI driver does not "bob" the picture over two fields.
- The RP1 firmware that PIO needs comes with the bootloader: P2 says 480i needs a bootloader from 2024-11-12 or later, else `dmesg` shows "rp1-pio ... failed to contact RP1 firmware" (REPORTED). RePlayOS reports unstable DPI interlace with a bootloader older than 2025-11-05 (the definition, `07-hardware-support-matrix.md`, quoting its changelog; REPORTED).
- P2 reports 480i on a Pi 5 with the RGB-Pi cable and `vc4-kms-dpi-generic,rgb666-padhi`. That overlay uses the `gpio0` group, so GPIO 0 and 1 carry the clock and DE (REPORTED; the pin group is VERIFIED from K9). The RGB-Pi cable does not use GPIO 0 and 1 (P1 `rgb-pi.dtbo` sets only 2 to 9, 12 to 17, 20 to 25).
- Recalbox sets `avoid_interlaced = <1>` in its Pi 5 overlay of the first RGB Dual, whose pins leave GPIO 1 out (VERIFIED: R1 `recalboxrgbdual-pi5-overlay.dts` line 27, pins at lines 82 to 83). Its RGB Dual 2 overlay, made for the Pi 5, adds GPIO 1 to the DPI pins (R1 `recalboxrgbdual2-overlay.dts` line 87). Recalbox also patches the RP1 driver to make composite sync from a device tree flag (R3 `0010`).

### 3.4 Sound

- The Pi 5 has no jack. Its PWM audio goes only to GPIO 12 and 13: `audremap-pi5` lists `pins_18_19` as "Not available; this will not enable audio out" (VERIFIED: K9 README lines 882 to 890). GPIO 12 and 13 carry colour in every 18-bit and 16-bit group (VERIFIED: K8 `rp1.dtsi` lines 757 to 815). So no board gives sound on a Pi 5; P2 uses a USB sound card (REPORTED).

## 4. The HAT EEPROM and the firmware

- The bootloader reads the HAT EEPROM and fills the `/hat` node with `vendor`, `product`, `product_id`, `product_ver`, `uuid` and the custom blobs. "If there is no HAT present then the `/hat` node is deleted just before boot" (VERIFIED: D2 `devicetree-guide.md`, "HAT identification").
- The UUID is "unique for every single board ever made" (VERIFIED: D2 `eeprom-format.md` line 63). So a UUID is a board serial by the rule, not a product id.
- The GPIO map atom of the EEPROM "is parsed by the Videocore bootloader prior to ARM boot and **not** Linux" (VERIFIED: D2 `devicetree-guide.md`, "Pinctrl nodes vs GPIO map"). The documents do not say whether `dtoverlay=` with no value stops it (UNVERIFIED).
- `dtoverlay=` with no value before any other `dtoverlay` or `dtparam` "prevents the loading of any HAT overlay" (VERIFIED in `video-output.md` 3.2 from the `config.txt` documentation).
- The kernel `hat_map.dts` maps the UUID `1c955808-681f-4bbc-a2ef-b7ea47cd388e` to the overlay `recalboxrgbdual` (VERIFIED: K9 `hat_map.dts` lines 106 to 109). The Recalbox `hat_map.dtb` holds the same pair (VERIFIED: R1, decompiled). So every RGB Dual shares one UUID, against the rule of D2 (LIKELY: the firmware maps by UUID, and the map works only if the boards share it).
- Recalbox finds the RGB Dual by the product string: `grep -q "Recalbox RGB Dual"` on `/sys/firmware/devicetree/base/hat/product` (VERIFIED: R2 `recalbox-utils.sh` lines 138 to 145). That pattern also matches a longer string such as "Recalbox RGB Dual 2"; Recalbox tells the RGB Dual 2 apart by its loaded driver first (VERIFIED: R2 `S13crt` lines 433 to 445, `recalbox-utils.sh` line 446).
- The legacy firmware DPI keys (`enable_dpi_lcd`, `dpi_group`, `dpi_mode`, `dpi_output_format`, `dpi_timings`) are in the document of the legacy (pre-KMS) `config.txt` (VERIFIED: D1 `legacy_config_txt/video.adoc` lines 1557 to 1580). Under KMS the firmware does not drive DPI on a Pi 5 (REPORTED: P2), and `disable_fw_kms_setup=1` stops the firmware from passing a video mode to the kernel (VERIFIED: D1 `config_txt/video.adoc` lines 106 to 108).

## 5. The boards

### 5.1 VGA666 (Fen Logic, and copies)

| Item | Fact |
| --- | --- |
| Pins and depth | GPIO 2 to 21, mode 5, `RGB666_1X18`, 6 bits per colour. GPIO 0 and 1 not used (VERIFIED: K9 `vc4-kms-vga666-overlay.dts` line 66, `dpi_18bit_gpio2`; README line 6478 "uses GPIOs 2-21") |
| Overlay | `vc4-kms-dpi-generic` with `bus-format=0x1009` and a `gpio2` pin group, or the stock `vc4-kms-vga666`. The latter makes a `dumb-vga-dac` bridge and a `vga-connector`, so the connector is `VGA-1`, not `DPI-1`, with no panel timing (VERIFIED: K9). Its `ddc` parameter reads an EDID over GPIO 0 and 1 only with an added level shifter (VERIFIED: K9 lines 5 to 7, README line 6401) |
| Sync | Separate H and V to the VGA plug |
| Sound | None on the board. The jack of a Pi 3 and 4. None on a Pi 5 |
| EEPROM | None |
| Clock | Any clock of the grid of 2.2; on a Pi 5 any clock from 1 to 200 MHz |
| Interlace | Pi 3 and 4: with the patch of 2.3. Pi 5: only with GPIO 1 driven (3.3), which this board does not use, so a pin group with GPIO 1 is safe for it (LIKELY: the board connects GPIO 2 to 21 only) |
| Pi 5 | 12-bit colour (3.1) |

### 5.2 Pi2SCART (Arcadeforge)

| Item | Fact |
| --- | --- |
| Pins and depth | The VGA666 wiring, mode 5 (LIKELY: Recalbox maps `pi2scart` to its third-party overlay in mode 5 with the `headphones` overlay, R2 `S13crt` line 57; forum posts use `dtoverlay=vga666`, P6) |
| Sync | Separate H and V from the Pi; the board makes composite sync for SCART (LIKELY; no maker document found) |
| Sound | The jack of the Pi by a short cable to the board, which has an amplifier (LIKELY: P6 shop page; Recalbox loads `headphones`, which keeps the PWM on GPIO 40 and 41, R1 `headphones-overlay.dts`) |
| EEPROM | None known |
| Pi 5 | The shop page lists the Pi 3, 3 B+ and 4 only (P6). With mode 5 a Pi 5 gives 12-bit colour |

### 5.3 RGB-Pi (the original GPIO cable)

| Item | Fact |
| --- | --- |
| Pins and depth | GPIO 2 to 9, 12 to 17, 20 to 25, ALT2, mode 6, 6 bits per colour. GPIO 0 and 1 not set (VERIFIED: P1 `rgb-pi.dtbo`, decompiled; `dpi_output_format=6` in P1 `README.md`) |
| Sync | Negative H and V from the Pi; the cable merges them into composite sync (VERIFIED: P2 `rgb-pi-crt.txt`, `hsync-invert,vsync-invert`; "the cable merges them" is P2's text, REPORTED) |
| Sound | PWM on GPIO 18 and 19 (VERIFIED: P1 `README.md`, `pwm-2chan,pin=18,...,pin2=19`; Recalbox uses `audremap,pins_18_19`, R2 `S13crt` line 59). None on a Pi 5 (3.4) |
| EEPROM | None |
| Timing of the maker | 320x240 at 6.4 MHz, h 320 16 30 34 (P1 `README.md`); RGB-Pi OS 4 on a Pi 4: 6.4 MHz, h 320 17 30 34, v 240 1 3 22, negative syncs, 15.96 kHz (REPORTED by P2). 15.96 kHz is above `generic_15` (15.75 kHz) (COMPUTED) |
| Pi 5 | Full 18-bit colour (3.1); 240p and 480i REPORTED by P2 with GPIO 0 and 1 driven |
| Firmware legacy | "Check that you don't have anything connected to the HDMI port. This disables the GPIO output." (P1 `FAQ.md`, legacy firmware DPI) |

### 5.4 Recalbox RGB Dual

| Item | Fact |
| --- | --- |
| Pins and depth | GPIO 2 to 9, 12 to 17, 20 to 25, mode 6 (VERIFIED: R1 `recalboxrgbdual-overlay.dts`, `vc4-vga666-mode = <6>` and the pin list; the driver maps mode 6 to `RGB666_1X24_CPADHI`, R1 `recalboxrgbdual.c` lines 935 to 958) |
| Other pins | GPIO 10 and 27: two switches (31 kHz, 50 Hz), inputs with pull-up. GPIO 26: a fan, driven by the kernel `gpio-fan` driver with a trip at 60 °C. GPIO 18 and 19: PWM sound (VERIFIED: R1 overlay fragments 0, 6, 8, 9) |
| Sync | Separate from the Pi; the board makes composite sync for SCART and has a VGA plug for 31 kHz (LIKELY: R1 mode table uses negative H and V for every mode) |
| Sound | PWM on GPIO 18 and 19 on a Pi 3 and 4. With the 31 kHz switch on, Recalbox forces the jack (R2 `S13crt` lines 516 to 530). The Pi 5 overlay has no sound (VERIFIED: R1 `recalboxrgbdual-pi5-overlay.dts`) |
| EEPROM | Yes. Product string contains "Recalbox RGB Dual"; UUID `1c955808-681f-4bbc-a2ef-b7ea47cd388e` (section 4) |
| Modes of Recalbox | A fixed list of 13 modes in the kernel driver: 320x240 at 6.4 MHz, 1920x240, 1920x224, 384x288, 1920x288, 1920x240 at 120 Hz, 768x576i, 640x480i, 640x480p and others (VERIFIED: R1 lines 149 to 330). The mode logic hides 31 kHz modes unless the 31 kHz switch is on (VERIFIED: R1 `mode_logic.h`, `ml_supports31kHz`) |
| Pi 5 | A Pi 5 overlay exists for the first RGB Dual, with `avoid_interlaced` (3.3) |

### 5.5 Recalbox RGB Dual 2 (not one of the four boards)

The RGB Dual 2 is a different board for the Pi 5 (VERIFIED: R1 `recalboxrgbdual2-overlay.dts`, `compatible = "brcm,bcm2712"`): GPIO 0 and 26 are outputs that the Recalbox driver drives (lines 10 to 33), GPIO 1 is in the DPI pins (line 87), and the sound is I2S on GPIO 18, 19 and 27 with a codec card (lines 102 to 124). Driven as an RGB Dual, it would get no sound and none of its control lines (LIKELY: no picture or a wrong picture). So NEPTRON must not drive it as an RGB Dual.

### 5.6 Other boards seen

- RetroTINK Ultimate: 24-bit, `dtoverlay=dpi24`, `dpi_output_format=519` (VERIFIED: P3 `config.txt` lines 20 to 23). It uses GPIO 0 to 27. Only a custom choice with `rgb888` and `id_pins = "video"` can serve it.

## 6. What each project does, and what it does wrong or by hand

| Project | How it works | By hand, or wrong | What NEPTRON does better |
| --- | --- | --- | --- |
| RGB-Pi, maker instructions (P1) | Legacy firmware DPI: `enable_dpi_lcd`, `dpi_output_format=6`, one `hdmi_timings` line | The user edits `config.txt`. "This mode only supports a single resolution." Any HDMI display turns the GPIO output off. Does not work under KMS or on a Pi 5 (P2) | One menu entry; KMS; every mode through the validator; HDMI does not win when a board is chosen |
| RGB-Pi OS 4 (REPORTED by P2) | KMS with a DPI overlay of its own, 6.4 MHz boot mode | Closed image; a 15.96 kHz boot mode that is outside a 15.75 kHz range | The boot mode of the overlay is never committed; every mode comes from the monitor profile |
| Lakka on a Pi 5 (P2) | `include rgb-pi-crt.txt` in `config.txt`, `vc4-kms-dpi-generic,rgb666-padhi`, Switchres in RetroArch | The user edits `config.txt` over SSH, writes `switchres.ini` and `retroarch.cfg` by hand, and updates the bootloader by hand for 480i | No file by hand; the include is generated and atomic |
| crt-for-retropie (P4), RetroTINK setup (P3) | Legacy firmware DPI, `hdmi_timings`, `vcgencmd` at run time | `config.txt` edited by an installer script; the legacy firmware path does not exist under KMS | KMS on every model |
| Recalbox (R1, R2) | Its own bridge driver (out of tree) with a fixed list of 13 modes; overlays per board in `/boot/crt/recalbox-crt-config.txt`; `S13crt` at boot | Fixed mode list. Writes boot files with `sed -i` and `echo` after `mount -o remount,rw /boot`, with no temp file and no `fsync` (R2 lines 152 to 185). Reboots on many changes (R2 lines 406 to 564: an HDMI or CRT switch, the 31 kHz switch). "Force HDMI" logic that checks an HDMI display at each boot and switches. An out-of-tree driver that must follow each kernel. Non-free licence | No out-of-tree driver: the stock overlay and NEPTRON's own modes. Atomic writes with a temp file, `fsync`, rename (video-output 3.6). A reboot only when the include text changes. No HDMI check that fights the choice. The modes come from the monitor profile, not a fixed list |
| Batocera (P7) | Not reached. A search summary says that its Pi CRT page covers version 32 and composite only | | |
| D0023R 15 kHz patch set (P5) | PC drivers only | Nothing for the Pi | NEPTRON carries one small Pi patch of its own |

Common faults in the field: a user who sets a parameter that the overlay does not have (for example `vc4-kms-dpi-generic,rgb666`, in a Libretro forum post found by search; the overlay has no `rgb666` parameter, VERIFIED: K9), firmware modes that fight KMS, and a boot mode at the edge of the TV's range.

## 7. Facts per Pi model

| | Pi 3 | Pi 4 | Pi 5 |
| --- | --- | --- | --- |
| DPI driver | `vc4` (`brcm,bcm2835-dpi`) | `vc4` | `drm-rp1-dpi`, its own card |
| Pixel clock | Fractional divider; exact (no jitter) only at a whole divider of a parent: 19.2 MHz / N, or 500 MHz / N from `plld_per` when its rate is known (33.3 MHz and up); no clock from a known parent between 19.2 and 31.26 MHz | Fractional divider; exact at 54 MHz / N, and at a whole divider of `pllc_per` or `plld_per` when their rates are known | Video PLL per mode, 1 to 200 MHz |
| Mode 5 depth (VGA666, Pi2SCART) | 18-bit | 18-bit | 12-bit |
| Mode 6 depth (RGB-Pi, RGB Dual) | 18-bit | 18-bit | 18-bit |
| Interlace | Refused by `vc4_dpi.c` in every kernel branch read (K11); works with a 3-line patch (REPORTED by use in Recalbox); fields in the PAL order (section 11.1) | Same; also REPORTED by the RGB-Pi developer (G1) | With PIO and GPIO 1, 2, 3 in the pin group; no commit error without them |
| Composite sync from the Pi | On GPIO 1 (DE pin) | Same | By PIO on GPIO 1 |
| PWM sound on GPIO 18, 19 | Yes (`audremap`) | Yes; jack then silent | No |
| Jack | Yes | Yes | No |
| Composite at the same time | Separate pixel valve; NEPTRON drives one output | Same | No: DPI takes the video PLL of the VEC |

## 8. Risks found

1. A Pi 3 or 4 mode with a clock that is not on the grid gets a fractional divider (LIKELY jitter) or, on a Pi 3 between 19.2 and about 31 MHz, a clock far from the mode (COMPUTED). The second case is a monitor-safety fault.
2. A Pi 5 interlaced or composite sync mode with no GPIO 1 commits with no error and a wrong sync (VERIFIED).
3. The RGB Dual 2 looks like an RGB Dual to a substring match of the product string (VERIFIED).
4. A HAT UUID is per board by the rule (VERIFIED), so a match on one UUID alone can miss a board (LIKELY low: the firmware map uses the one UUID).
5. The GPIO map atom of the EEPROM can set pin functions before Linux, also with `dtoverlay=` (UNVERIFIED).
6. On a Pi 5, an RGB-Pi or VGA666 with GPIO 0 and 1 driven is REPORTED to work in 480i; on an RGB Dual, GPIO 0 and 1 are its EEPROM lines and must stay free.

## 9. What this research changes in the existing documents

`docs/spec/rgb-boards.md`, section 13, lists each fact of the existing documents that this research shows to be wrong, with its source.

## 10. Follow-up: 31 kHz on a Pi 3

The owner asked on 2026-12-14 whether a Pi 3 really cannot give 31 kHz, and noted that the RGB Dual and the VGA666 have a VGA plug. This section answers with the sources and with numbers.

### 10.1 What each project does at 31 kHz on a Pi 3

| Project | 31 kHz mode on a Pi 3 | Clock source (COMPUTED from the clock algorithm of 2.2) | Status |
| --- | --- | --- | --- |
| Recalbox, RGB Dual, 31 kHz switch on | `default@31kHz:all:480@60`: 1920x480p, 76 462 080 Hz, h 1920 + 48 + 208 + 256 = 2 432, v 480 + 15 + 3 + 26 = 524, negative syncs (VERIFIED: R4 `modes.txt` line 8; the same timing is mode `p1920x480` of the driver, R1 lines 367 to 379). The same file is used for every Pi model: `S13crt` has no Pi 3 case for the modes (VERIFIED: R2 `S13crt`, the only `isBcm2837` test, line 307, is for the sound card name) | `plld_per` / 6.539: 76.464 MHz, 31.441 kHz, a fractional divider, jitter 2.0 ns | REPORTED by use: the RGB Dual lists the Pi 3 as a host (its manual, found by search) and the 31 kHz switch is a feature of the board. No bench report read |
| Recalbox, mode `p640x480` | 640x480p at 25 452 000 Hz, total 808 (VERIFIED: R1 lines 320 to 332). A comment says it is the default 480p for programs that do not drive Switchres (R1 lines 333 to 339) | No known parent: the kernel takes `plld_per` / 15.996 = 31.258 MHz, a line rate of **38.7 kHz** (COMPUTED) | No report read. On a Pi 3 this mode puts a signal outside every 31 kHz monitor range on the wire, if the parent rates are as in 10.2 |
| Recalbox, 240p at 120 Hz | `320@31KHz-double`: 320 wide at 12 576 000 Hz (R4 line 15) | `xosc` / 1.523: fractional, jitter 52 ns, 66 % of a pixel | No report read |
| VGA666 with the legacy firmware (`dpi_group=2`, `dpi_mode=87`, `hdmi_timings`) | The user writes a timing line (P3, P4 use 9.6 MHz at 15 kHz) | The firmware owns the PLLs; no source says which one it takes for DPI | One forum post: "Pi3 only supports a few specific pixel clocks below 32mhz" (F1, 2021-03-10, unsourced). A Recalbox wiki page, found by search and not reached, lists "4800000 - 6400000 - 9600000 - 19200000 and anything over 38400000" as the usable clocks. Both agree with 10.2: `xosc` / N below 19.2 MHz, a PLL well above it |
| `vc4-kms-vga666` and `vc4-kms-dpi-generic` under KMS | The VGA overlay has no mode of its own; the generic one gives the panel timing of its parameters (K9) | The kernel clock algorithm of 2.2, the same for every caller | No report read of 640x480 at 31 kHz under KMS on a Pi 3 |
| RetroPie forum thread "640x480 at 31 kHz on a VGA666 with a Pi 3" | Found by search; the forum answered with a browser check, so it was not read | | Not read |

No project was found that gives 640 active pixels at 31 kHz on a Pi 3 with an exact clock. Recalbox gives 1920 active pixels from a fractional `plld_per` divider.

### 10.2 The numbers

The parent rates on a Pi 3 are not in the kernel. The values used here:

- `xosc` 19.2 MHz (VERIFIED: K4).
- `plld_per` 500 MHz on a Pi 0 to 3, 750 MHz on a Pi 4 (LIKELY). The evidence:
  - The kernel does not set the rate. It reads the PLL registers that the firmware wrote at boot. `plld` has a VCO range of 600 MHz to 2.4 GHz, and `plld_per` is a divider of it with `fixed_divider = 1` (VERIFIED: K3 lines 1896 to 1915 and 1931 to 1942). The driver marks `plld_per` critical because "VPU firmware assumes that PLLD_PER isn't disabled by the ARM core" (VERIFIED: K3 lines 1927 to 1929). It limits the PCM clock to `xosc` and `plld_per` "because other source may have varying rates or be switched off" (VERIFIED: K3 lines 1652 to 1654). So the firmware owns `plld_per`, keeps it on, and keeps its rate fixed while Linux runs. The kernel source does not give the value.
  - pigpio, a GPIO library that runs on every Pi model and paces its PWM and PCM DMA from PLLD, defines `CLK_PLLD_FREQ` as 500 000 000 and `CLK_PLLD_FREQ_2711` as 750 000 000, and `CLK_OSC_FREQ` as 19 200 000 and `CLK_OSC_FREQ_2711` as 54 000 000 (VERIFIED: P9 lines 515 to 518). It takes the 2711 values when it finds a BCM2711, else the others (VERIFIED: P9 around line 13819), and it uses PLLD as the clock source of its pacing (VERIFIED: P9 line 7902 and lines 12969 to 12970). A wrong rate would make every pigpio servo pulse and sample rate wrong by the same ratio; the library is in wide use on every model since the first Pi (REPORTED by use).
  - A `clk_summary` line of a Pi 3 quoted in a forum post found by search gives `plld_per 500000006` (REPORTED). A Pi 400 (BCM2711) in F1 gives `plld_per 750000023` (REPORTED). Recalbox depends on the same Pi 3 value for its 1920-wide modes (10.1).
  - Not confirmed: no Raspberry Pi document and no firmware source states the PLLD rate. The overlay README entry for `gpclk` gives no rate (K9). The firmware is closed. A future firmware can change the rate; nothing in the kernel stops it. So NEPTRON reads the rate at each start (design 5.4) and uses list B only when the read gives 500 MHz with a whole divider. A Pi 3 whose firmware sets another rate gets list A.
- `pllc_per`: skipped on a Pi 3 unless it is already the parent (VERIFIED: K3 lines 1286 to 1297).
- `plla_per`: "PLLA is off and unused" (F3, 2017, REPORTED).
- `pllh_aux`: the HDMI PLL. Its rate follows the HDMI mode (F3). Not known.

A replay of `bcm2835_clock_choose_div` and `bcm2835_clock_determine_rate` (K3), written from the arithmetic, gives these results with `xosc` and `plld_per` as the only parents (COMPUTED). "Jitter" is one parent period, and the share is of one pixel of the asked clock.

| Asked clock | Use | Parent and divider | Clock out | Line rate (total) | Jitter |
| --- | --- | --- | --- | --- | --- |
| 25 175 kHz | VGA 640x480 | `xosc` / 1 (the divider clamps at 1.0) | 19 200 kHz, **-23.7 %** | **24.0 kHz** (800) | none |
| 25 200 kHz | 640x480 at 31.5 kHz | `xosc` / 1 | 19 200 kHz | **24.0 kHz** (800) | none |
| 24 000 kHz | 640 active, short blanking | `xosc` / 1 | 19 200 kHz | **25.2 kHz** (762) | none |
| 25 600 kHz | 19.2 x 4/3 | `plld_per` / 15.996 (the divider clamps at its top) | 31 258 kHz, +22.1 % | **38.4 kHz** (814) | 2.0 ns |
| 25 452 kHz | Recalbox `p640x480` | `plld_per` / 15.996 | 31 258 kHz | **38.7 kHz** (808) | 2.0 ns |
| 19 200 kHz | 480 active | `xosc` / 1 | 19 200 kHz, exact | 31.475 kHz (610) | none |
| 33 333 kHz | 640 active (k = 2 of 320) | `plld_per` / 15, a whole divider | 33 333.3 kHz | 31.476 kHz (1 059) | none |
| 50 000 kHz | 1 280 active (k = 4 of 320) | `plld_per` / 10, a whole divider | 50 000.0 kHz | 31.466 kHz (1 589) | none |
| 50 350 kHz | 1 280 active, VGA x 2 | `plld_per` / 9.930 | 50 354 kHz, +0.008 % | 31.471 kHz (1 600) | 2.0 ns, 10 % |
| 76 462 kHz | Recalbox 1920x480 | `plld_per` / 6.539 | 76 464 kHz, +0.002 % | 31.441 kHz (2 432) | 2.0 ns, 15 % |

So:

- **25.175 MHz cannot be made on a Pi 3 from a parent with a known, fixed rate** (COMPUTED). `xosc` stops at 19.2 MHz, because the divider is at least 1.0 (K3 line 971). `plld_per` starts at 500 / 15.996 = 31.26 MHz, because the divider is at most 15.996 (K3 lines 973 to 974). The gap from 19.2 to 31.26 MHz is reachable only from `pllh_aux` or `plla_per`, whose rates are not known and can change (F3). Each clock in the gap lands on 19.2 MHz or 31.26 MHz, whichever is nearer. Both put a line rate outside a 31 kHz monitor range on the wire.
- **A whole divider of `plld_per` gives an exact 31 kHz mode with 640 or 1 280 active pixels** (COMPUTED). The kernel takes `plld_per` for 33 333 kHz and 50 000 kHz, because no other known parent comes nearer, and the divider has no fractional part, so there is no jitter. This holds only while `plld_per` is 500 MHz and no other parent is nearer. Neither fact is in the kernel source: the start must read them (`/sys/kernel/debug/clk/<name>/clk_rate`), and the replay must use the values read.
- To ask a whole-divider clock, the mode asks the clock rounded down to a whole kHz. The kernel truncates the divider, so the divider stays whole when the asked clock is at most 1/(256 N^2) of the parent below parent / N (COMPUTED from K3 lines 956 to 961). For `plld_per` / 15 the margin is 8.7 kHz, and the rounding loses less than 1 kHz.

The picture of each option, at 31 kHz on a Pi 3 (LIKELY: what the scaler does with each width):

| Active width | What a 640x480 menu gets | What a 320-wide game gets |
| --- | --- | --- |
| 480 (`xosc` / 1) | Drawn at 640, scaled to 480 across: thin vertical lines and small text lose detail | 1.5 pixels for each game pixel: uneven widths with nearest scaling, soft edges with a filter |
| 640 (`plld_per` / 15) | 1 to 1 | 2 pixels each, even |
| 1 280 (`plld_per` / 10) | 2 to 1 | 4 pixels each, even. 256-wide games get 5 each |
| 1 920 (Recalbox, fractional) | 3 to 1 | 6 pixels each |

A tube has no pixel grid across a line, so more active pixels only give finer steps in the place of each edge. A 480x480 mode is a valid 31 kHz mode; its cost is in the scaling of content made for 640.

### 10.3 Is the jitter of a fractional divider visible?

No source read measures it, and no report read names it. The arithmetic (COMPUTED, with a visible width of 40 cm for a 15 kHz TV and 28 cm for a 31 kHz monitor, about 52.6 µs and 25.4 µs of active line):

| Parent | Jitter | Shift of an edge, 15 kHz TV | Shift of an edge, 31 kHz monitor |
| --- | --- | --- | --- |
| `plld_per`, 500 MHz | 2.0 ns | 0.015 mm | 0.02 mm |
| `xosc`, Pi 4 | 18.5 ns | 0.14 mm | 0.20 mm |
| `xosc`, Pi 3 | 52.1 ns | 0.40 mm | 0.57 mm |

- A first-order divider never lets the error add up: each output edge is within one parent period of its ideal place (LIKELY from D4: the divider drops one source pulse at a time). So the line rate and the sync edges have the same small jitter, not a drift.
- 2 ns is far below the spot size of a tube and the rise time of a TV RGB input (tens of ns, LIKELY). It is not visible (LIKELY).
- 18.5 ns is below the spot size. RGB-Pi OS 4 drives a Pi 4 at 6.4 MHz (REPORTED by P2), which is `xosc` / 8.4375, a fractional divider with this jitter; no complaint about it was found.
- 52 ns is close to the rise time of a TV input and to the width of a 31 kHz monitor pixel. It can show as uneven or soft vertical edges (LIKELY, not seen in a report). Recalbox puts it on the wire on a Pi 3 at 15 kHz without knowing it (10.4), and no complaint about it was found either.

### 10.4 The Recalbox clock patch

R3 `0005` adds a `round_up` flag to `bcm2835_clock_choose_div` and sets it in the parent choice. The kernel had this flag before (VERIFIED: K12 lines 916 to 935): it rounded the divider up when the division had a remainder, so a clock never came out above the asked rate. The Recalbox text differs: it tests `do_div(temp, rate)` after `temp` already holds the quotient, so the test divides the quotient again, its remainder is the quotient itself, and the round-up happens for every clock (VERIFIED: the patch text; the effect is COMPUTED). Then `set_rate` keeps the rounded divider. The results of a replay (COMPUTED):

| Asked | Stock kernel | With R3 `0005` |
| --- | --- | --- |
| 6 400 kHz, Pi 3 | `xosc` / 3.000: 6 400.0 kHz, 15.725 kHz with 407 | `xosc` / 3.004: 6 391.7 kHz, 15.704 kHz, fractional, 52 ns jitter |
| 19 200 kHz, Pi 3 | `xosc` / 1.000: exact | `xosc` / 1.004: 19 125 kHz, 31.35 kHz with 610 |
| 13 500 kHz, Pi 4 | `xosc` / 4.000: exact | `xosc` / 4.004: 13 486.8 kHz |
| 76 462 kHz, Pi 3 | 76 463.6 kHz | 76 417.9 kHz (-0.06 %) |

So the patch turns every exact clock into a fractional one, 1/256 of the divider lower. NEPTRON must not carry it. The rates still stay within 0.5 % of the asked rate on these examples, which is why the fault does not show as a wrong line rate.

### 10.5 The options for the owner

| Option | Pi 3 at 31 kHz | Exact (owner's rule) | Proven in the field | Never seen |
| --- | --- | --- | --- | --- |
| A | 19.2 MHz from `xosc`, 480 active | Yes, with no fact read at run time | `xosc` grid clocks at 15 kHz: RGB-Pi, crt-for-retropie, RetroTINK (6.4 and 9.6 MHz) | A 480-wide mode at 31 kHz from any project |
| B | 33.3 MHz or 50 MHz, a whole divider of `plld_per`, 640 or 1 280 active; falls back to A when the rate of `plld_per` is not read or not 500 MHz | Yes, when the start reads the parent rates | `plld_per` as the DPI parent on a Pi 3 at 31 kHz: Recalbox (with a fractional divider) | A whole divider of `plld_per` for DPI; the read of the rates by a program at start |
| C | 76.46 MHz like Recalbox, 1 920 active | No: fractional, 2 ns jitter | Recalbox RGB Dual on a Pi 3 (REPORTED by use) | |
| D | 25.175 MHz, native 640 | Cannot be made (10.2) | | |
| E | No 31 kHz on a Pi 3 | | | |

### 10.6 Can frequency scaling move a parent of the DPI clock after the start?

The question: RePlayOS changed `force_turbo=1` to `core_freq_fixed=1` in `config.txt` and reports that this fixed a wrong pixel clock and CRT modes out of sync on a Pi 3 (REPORTED by the project, through the owner). Can the firmware change the rate of `xosc`, `plld` or `plld_per` after the start, so that list B (5.6 of the spec) goes stale?

What the primary sources say:

- **PLLC moves.** The kernel clock driver skips a `pllc` parent for a peripheral clock unless the clock runs from it already, because "PLLC's frequency gets adjusted by the firmware due to over-temp or under-voltage conditions, without prior notification to our clock consumer" (`drivers/clk/bcm/clk-bcm2835.c`, `bcm2835_clock_determine_rate`, rpi-6.6.y). CONFIRMED. The core clock (`core_freq`) runs from PLLC, and the `config.txt` documentation says that `core_freq_fixed=1` "disables active scaling of the core clock frequency and ensures that any peripherals that use the core clock will maintain a consistent speed", at the turbo frequency of the model. CONFIRMED. `force_turbo=1` keeps the turbo frequencies while the Arm cores are idle, but the documentation says throttling at the temperature or voltage limit still lowers the clocks. CONFIRMED.
- **PLLB moves.** It is the Arm clock, owned by the firmware (`clk-raspberrypi.c`, header comment). CONFIRMED. It is not a parent of the DPI mux.
- **`xosc` does not move.** It is the crystal, a fixed-rate clock in the device tree, with no PLL. CONFIRMED.
- **PLLD.** The kernel calls PLLD "the display PLL" and marks `plld_per` `CLK_IS_CRITICAL`, because "VPU firmware assumes that PLLD_PER isn't disabled by the ARM core" (`clk-bcm2835.c`). The firmware clock driver lists the clocks that the firmware owns or sets (`clk-raspberrypi.c`: ARM, CORE, V3D, H264, ISP, SDRAM, PIXEL, PWM, HEVC, EMMC, EMMC2, M2MC, PIXEL_BVB, VEC, DISP, UART), and no PLLD clock is among them. The `config.txt` documentation names no PLLD option, and its frequency scaling text names the Arm, core, SDRAM and GPU clocks only. The `dpi` clock has no `CLK_SET_RATE_PARENT`, so a DPI rate request never changes `plld_per`. No source says that the firmware changes PLLD after the start, and none says that it never does. LIKELY stable.

So:

- The fault that RePlayOS reports fits a pixel clock that runs from `pllc_per`: a clock that the kernel gave PLLC once keeps it (the kernel then allows PLLC), and the core clock scaling moves it. NEPTRON never asks a clock that the kernel gives to PLLC: list A wins with `xosc` at a zero error, and list B is empty when the DPI clock runs from a `pllc` parent at the start (spec 5.6). So the fault cannot happen in the design. LIKELY, since it rests on the replay of 5.3 and the reading of the report.
- List B rests on PLLD, which LIKELY does not move. The read-back of the clock after each commit (spec 5.8) is the detector if it does: a `plld_per` rate that is not the one read at the start turns the signal off and gives HDMI at the next start.
- `core_freq_fixed=1` in the include costs nothing on a board (the core clock stays at its turbo value, a small power cost) and takes away the one parent that is known to move, also for a clock that a program before NEPTRON parented to PLLC. The spec adds it to every board include. `force_turbo=1` is not needed and does not stop throttling.

## 11. Follow-up: how others do interlace on a Pi

### 11.1 The Pi 3 and the Pi 4 (vc4)

- **The kernel.** `vc4_dpi_encoder_mode_valid` refuses every interlaced mode in mainline and in every Raspberry Pi branch read, up to `rpi-7.1.y` (VERIFIED: K11). The commit "drm/vc4: Disallow interlaced modes on DPI" is by Mario Kleiner and Eric Anholt; its message says "We already don't expose such modes to userspace, but make sure userspace can't sneak some interlaced mode in" (F2, quoted in a post of 2017-08-01).
- **The field order.** With the check removed, the pixel valve runs the DPI in the PAL order for every mode: the even field first, the half-line delay of VSYNC, and one more line in the back porch of the odd field. Only the VEC with a total of 858 gets the NTSC order (VERIFIED: K2 lines 400 to 441). A Raspberry Pi engineer gave this as the reason not to merge the change: "As it stands the CRTC will follow the PAL paradigm of even field first", and asked whether that "fit[s] with absolutely all interlaced displays" (G2, 2021-11-22). The author of the change, the developer of RGB-Pi, closed the pull request: "I cannot guarantee that all modes work as PAL" (G2, 2021-11-23).
- **Reports that it works.** "interlaced works perfectly fine via DPI in KMS mode in Rasberry Pi 4 when removing the 2 lines" (G1, 2021-11-18, by the RGB-Pi developer; REPORTED). Recalbox carries the change since 2022-02-18 (R3 `0004`) and ships 480i and 576i: `i768x576` at 14 875 000 Hz and `i640x480` at 13 054 080 Hz (R1 lines 292 to 319), and 1920x480i at 39 312 000 Hz and 1920x576i at 39 124 800 Hz in its mode file (R4 lines 13 and 14). Its EmulationStation menu runs at 480i (R4 `timings.txt`, "ES 480i"). An earlier Recalbox change of 2020-12-03 added the same kernel change with a DPI bridge for the Pi 4 and Pi 3 (R5; the page does not say whether it was merged).
- **Known faults.** No report of a wrong field order, a jump or a flicker fault on the Pi 3 or 4 DPI was found. Forum threads about Pi 3 and Pi 4 "jitter" at 480i end with the answer that it is the normal flicker of interlace (search results, RetroPie forum, not read in full). No source says which field a 525-line TV takes as the first one from a PAL-ordered signal. A tube does not need to know: it places each line by its time after the vertical sync, and in the pixel valve timing the odd field is always drawn half a line below the even field (COMPUTED in the design, section 8.5). So the time order cannot swap the lines on a tube. A device that names the fields by the standard (a scaler, a line doubler) can swap them (LIKELY; UNVERIFIED in the field).
- **The flips.** The RP1 engineer wrote that the vc4 composite output "was always 60fps" in interlace (G3, #7010, 2025-08-22). The DPI uses the same pixel valve path (LIKELY), so a new picture can come at each field.
- **The legacy firmware.** No working DPI interlace with the legacy firmware was found. In 2017, Pi2SCART users tried `hdmi_timings` lines with the interlace flag at 6.4 and 12.7 MHz and got "the sync is obviously not working" (F2). In 2018 a Raspberry Pi engineer wrote "I don't believe anyone has ever tried to drive a DPI display in interlaced mode" (G1). The legacy path does not exist under KMS and on a Pi 5 (D5: the firmware DPI keys "are no longer relevant").
- **Batocera.** Its tree has no Raspberry Pi kernel patch (VERIFIED: P8, no path under `board/batocera/broadcom` with a Linux patch). Its Pi CRT page covers composite only (P7, search summary).

### 11.2 The Pi 5 (RP1)

- Interlace came to the RP1 DPI on 2024-12-11 (G3, #6529, merged into `rpi-6.6.y`), with fixes of the H and V sync alignment (G3, #6695, 2025-02-28) and the composite sync moved into the kernel (G3, #6826, 2025). The engineer's notes: "DPI's DE output must be enabled on GPIO1 (whether used or not). PIO can then snoop on DE and HSYNC signals to generate a fixed-up VSYNC on GPIO2" (G3, #6529).
- It needs the RP1 firmware of a bootloader from 2024-11-12 or later (P2, REPORTED) and `CONFIG_RP1_PIO` reachable from the DPI driver (K5 line 235).
- Field reports: 480i with the RGB-Pi cable on a Pi 5, with GPIO 0 and 1 driven (P2, REPORTED). A blog reader found Pi 5 interlace "flickering more" than the Pi 4, and the engineer asked for an issue with proof (D3, comments). RetroPie users with a VGA666 on a Pi 5 found 480p "way less flickery" than 480i (search result, not read in full).
- Recalbox turns interlace off for the first RGB Dual on a Pi 5 (`avoid_interlaced`, research 3.3), because its GPIO 1 is an EEPROM line. Its RGB Dual 2 puts GPIO 1 in the DPI pins (R1).
- The commit does not fail when PIO cannot start (research 3.3).

### 11.3 What NEPTRON would need, per model

| | Pi 3 and Pi 4 | Pi 5 |
| --- | --- | --- |
| Kernel | The 3-line patch (W2 of the design), already planned | `CONFIG_RP1_PIO` reachable (built in with the DPI driver), and a bootloader from 2024-11-12 or later |
| Pins | No change | GPIO 1 driven as DE, so a `gpio0` pin group: GPIO 0 and 1 become outputs. Not with an RGB Dual (EEPROM pins) |
| Modes | 480i and 576i on the grid. Pi 4: 13.5 MHz, totals 858 and 864, the BT.601 values exactly (15.734 and 15.625 kHz, COMPUTED). Pi 3: 19.2 MHz, total 1 220 (15.738 kHz) for 525 lines, and 19.2 MHz, total 1 228 (15.635 kHz) for 625 lines (COMPUTED) | Any clock; the 576i example of D3 is 13.5 MHz |
| Field order | PAL order for every mode (11.1). On a tube the lines are in order when the scaler sends the even buffer lines in the even field (design 8.5). A one-line shift of the plane does not undo a swap: it moves both fields together (COMPUTED, design 8.5) | Set by the PIO program (D3) |
| What the guest and the tests can prove | The patch applies; the validator accepts the interlaced modes of the grid and refuses others; the policy places the picture; the screen simulator shows the field split and the line order. Not the sync on the wire | The same, plus the image check of the kernel options. Not the PIO start, not the bootloader |
| Risk with no bench | Low for "no picture" (shipped by Recalbox since 2022); medium for the quality: field order on a 525-line TV, the half line | Higher: more parts (PIO firmware, bootloader date, GPIO 0 and 1 driven), and a commit that does not fail when one part is missing |
