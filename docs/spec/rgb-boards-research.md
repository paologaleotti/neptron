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
| K3 | Kernel `drivers/clk/bcm/clk-bcm2835.c` | GPL-2.0+ (SPDX line 1) | lines 940 to 1320, 1630 to 1650, 2100 to 2160 |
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
- `xosc` is 19.2 MHz on a Pi 3 and 54 MHz on a Pi 4 (VERIFIED: K4 `bcm283x.dtsi` line 514, `bcm2711.dtsi` lines 627 to 628). The PLL rates are set by the firmware and are not in the kernel tree. `plld_per` is commonly 500 MHz on a Pi 3 and 750 MHz on a Pi 4 (LIKELY, not read in a source).
- So the reachable clocks are:
  - From `xosc`: 19.2 / D MHz on a Pi 3 and 54 / D MHz on a Pi 4, D from 1 to 15.996 in steps of 1/256. On a Pi 3 the highest clock from `xosc` is 19.2 MHz (COMPUTED).
  - From `plld_per`: from about 31.3 MHz up on a Pi 3 and from about 46.9 MHz up on a Pi 4, with the LIKELY PLL rates above (COMPUTED: rate / 15.996).
  - Between 19.2 MHz and about 31.3 MHz a Pi 3 has no parent that reaches the rate, except `plla_per` or `pllh_aux`, whose rates the kernel does not fix (`pllh` is the HDMI PLL). The nearest result can then be far from the asked rate. Example: 25.175 MHz (640x480 at 31.5 kHz) asked on a Pi 3 can give 19.2 MHz or about 31.3 MHz, a line rate of 24 kHz or 39 kHz with a total of 800 (COMPUTED from the algorithm, LIKELY with the PLL rates). The DRM mode keeps the asked clock, so no program sees the difference. **This is a monitor-safety fault on the DPI path of a Pi 3 at 31 kHz.**
- A divider with a fractional part gives a clock whose periods alternate between two lengths (LIKELY: the divider has no MASH filter, and the BCM2835 peripheral document describes a non-MASH fractional divider as a first-order divider; the jitter is one parent period, 52 ns on a Pi 3 from `xosc`, 18.5 ns on a Pi 4). At 6.5 MHz a pixel is about 154 ns, so a Pi 3 pixel edge can move by a third of a pixel.
- The practice of every project agrees: the RGB-Pi cable uses 6.4 MHz (P1 `README.md`, `hdmi_timings=... 6400000`), Recalbox uses 6.4 MHz for its 320x240 mode (R1 `recalboxrgbdual.c` lines 214 to 216), crt-for-retropie and the RetroTINK setup use 9.6 MHz (P4 `boot/config.txt`, P3 `config.txt` line 29). 6.4 and 9.6 MHz are 19.2 MHz divided by 3 and by 2 (COMPUTED). For wide modes Recalbox uses about 39 MHz super resolutions (1920 pixels, `38937600`, R1 line 229), from a PLL parent. Recalbox also carries a clock patch, "add roundup ability to the clock divisor", whose message says that the stock rounding "made clocks for low definitions having bad calculation" (R3 `0005`).
- **Consequence.** A clock that is `xosc` divided by a whole number, and that is a whole number of kHz, is exact and has no fractional part. Then the parent choice is fixed too: `xosc` gives an error of zero, and the comparison keeps the first parent with the smallest error, so a later parent cannot replace it (VERIFIED: the strict `<` at K3 line 1302, `xosc` is parent 1). The whole-kHz clocks of this grid are (COMPUTED):
  - Pi 3: 19 200, 9 600, 6 400, 4 800, 3 840, 3 200, 2 400, 1 920, 1 600, 1 280 kHz (D = 1, 2, 3, 4, 5, 6, 8, 10, 12, 15).
  - Pi 4: 54 000, 27 000, 18 000, 13 500, 10 800, 9 000, 6 750, 6 000, 5 400, 4 500, 3 600 kHz (D = 1, 2, 3, 4, 5, 6, 8, 9, 10, 12, 15).
- Line rates on the grid (COMPUTED): a Pi 3 at 6 400 kHz with a total of 407 gives 15.725 kHz; at 19 200 kHz with 1 220, 15.738 kHz; at 19 200 kHz with 610, 31.475 kHz. A Pi 4 at 6 750 kHz with 429 gives 15.734 kHz; at 27 000 kHz with 1 716, 15.734 kHz; at 27 000 kHz with 858, 31.469 kHz. All are inside `generic_15` (15.625 to 15.750 kHz) or `pc_31_120` (31.4 to 31.6 kHz).
- A Pi 3 cannot make 640 active pixels at 31 kHz on the grid: 19.2 MHz over 31.47 kHz is a total of 610 pixels, and the porches of `pc_31_120` at 90 % of their nominal time take 117 of them, so at most 493 active pixels (COMPUTED). Recalbox's `p640x480` mode uses 25.452 MHz (R1 line 320), which a Pi 3 reaches only from a PLL parent.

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
| Pixel clock | Fractional divider; exact only on the `xosc` grid (19.2 MHz / D); no exact clock between 19.2 and about 31 MHz | Fractional divider; exact on the `xosc` grid (54 MHz / D) | Video PLL per mode, 1 to 200 MHz |
| Mode 5 depth (VGA666, Pi2SCART) | 18-bit | 18-bit | 12-bit |
| Mode 6 depth (RGB-Pi, RGB Dual) | 18-bit | 18-bit | 18-bit |
| Interlace | Refused by `vc4_dpi.c`; works with a 3-line patch (REPORTED by use in Recalbox) | Same | With PIO and GPIO 1, 2, 3 in the pin group; no commit error without them |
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
