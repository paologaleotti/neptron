# GPIO RGB boards

This spec is the build design of task T117: a CRT on the RGB pins of a Raspberry Pi 3, 4 or 5, through the VGA666, the Pi2SCART, the RGB-Pi cable or the Recalbox RGB Dual, with no file edited by hand. It is the "spec first" file of the task. It holds no product code.

`docs/spec/video-output.md` and ADR 0032 stay the contract of the output choice: the `[video]` section of `neptron.toml`, `validate`, the include `neptron-output.txt`, the boot writer, the restart and the recovery. This spec does not repeat them. It gives what the research of 2026-12-14 (`docs/spec/rgb-boards-research.md`) adds or changes, the per-board and per-model rules, the tests, the hardware checklist and the work packages. Where this spec and `video-output.md` differ, this spec is the newer design, and section 13 lists each difference.

The marks VERIFIED, REPORTED, LIKELY, UNVERIFIED and COMPUTED have the meaning of the research file. A reference such as "research 2.2" is a section of that file.

## 1. The owner's decisions

From the board entry of T117 (2026-12-09 and 2026-12-10):

1. All four boards on the Pi 3, 4 and 5. A board that no bench has proven is marked "untested" in the UI.
2. A board is an entry of the row Output (shown as "Video output"), with the confirm and the restart.
3. A chosen board wins over HDMI, and composite is off.
4. A VGA666 asks which monitor it drives, with no default. The RGB Dual asks too (15 kHz or 31 kHz).
5. The RGB Dual is found by its HAT EEPROM. `auto` never drives a board. A found RGB Dual shows as "found", with a notice.
6. The interlace patch of the Pi 3 and 4 is carried, and interlace stays off until a bench proves it.
7. VGA666 and Pi2SCART on a Pi 5 show a notice about the colour depth.
8. A custom pin layout is possible in `neptron.toml`.
9. The output is set in one place of `neptron.toml`, with the same choices as the menu, checked with clear errors, and well tested. The shipped Pi `neptron.toml` lists the board values and the `monitor` example, in the same change as the code that accepts them.

The owner's word of 2026-12-14: the owner cannot test every board. So the design must be reliable, must use the path with the fewest unproven parts, and must fail safe.

## 2. The design in ten lines

1. One stock kernel overlay for every board on every model: `vc4-kms-dpi-generic`, with the format and a safe panel timing from the include. No out-of-tree driver, no fixed mode list.
2. One small NEPTRON overlay, `neptron-dpi-pins`, selects a pin group that leaves GPIO 0 and 1 free. It is a `pinctrl-0` change only.
3. The include `neptron-output.txt` is generated from `[video]` by a pure function, written with temp file, `fsync`, rename (video-output 3.3 to 3.7). `config.txt` never changes.
4. NEPTRON commits its own modes through `ValidatedMode`. The panel timing of the overlay is never committed.
5. New: on a Pi 3 and 4 every DPI pixel clock is on the `xosc` grid (19.2 MHz or 54 MHz divided by a whole number). Off the grid the clock tree can give a clock far from the mode. The policy picks grid clocks, and the validator refuses any other clock on these outputs.
6. The monitor answer bounds the profile (video-output 4.3). New: a SCART board also bounds the sync polarity to negative.
7. Interlace is off on every board and every model until the bench line of that pair passes. The Pi 5 entry of the capability table is set to no interlace, because the RP1 commits an interlaced mode with a wrong VSYNC when GPIO 1 is free.
8. The RGB Dual is found by its HAT `/hat/product` or `/hat/uuid`. Found only marks the entry. The RGB Dual 2 is told apart and is refused.
9. Sound: the jack for VGA666, Pi2SCART and the RGB Dual at 31 kHz; GPIO 18 and 19 for RGB-Pi and the RGB Dual at 15 kHz on a Pi 3 and 4; USB only on a Pi 5.
10. Every failure ends on HDMI or composite, or in a state that the power-on hold (Select and Start) brings back to `auto`.

## 3. How the design keeps the unproven parts few

| Part | Proven by | Unproven, and what a failure gives |
| --- | --- | --- |
| The overlay `vc4-kms-dpi-generic` | Stock kernel file, used on a Pi 5 by P2 (REPORTED) and by RGB-Pi OS 4 on a Pi 4 (REPORTED) | Only its use with a `pinctrl-0` change after it. A failure gives no `DPI` connector, and the loop guard falls back to HDMI or composite |
| `neptron-dpi-pins` | `dtc` compile and `fdtoverlay` checks in the image build | The pin functions on hardware. A failure gives a wrong pin state, never a mode outside the validator |
| The include and the writer | Tier 1 tests with cut writes (video-output 7.1) | The FAT behaviour at a power cut |
| The pixel clock grid | The kernel clock algorithm, replayed in a tier 1 test | The jitter and the rate on a scope |
| The interlace patch | Image build, patch check | Off in the capability table, so no interlaced mode reaches the pins |
| RGB Dual detection | Tier 1 tests on fixture `/hat` folders | The product string on a real board. A wrong detection only changes a mark and a notice: `auto` never drives a board |

No NEPTRON code runs in the kernel. Every new kernel-side part is data (an overlay, a config option, one 3-line patch).

## 4. The boards

### 4.1 The presets

| File value | `vga666` | `pi2scart` | `rgb-pi` | `rgb-dual` |
| --- | --- | --- | --- | --- |
| Menu label | VGA666 | Pi2SCART | RGB-Pi | RGB-Dual |
| Bus format | `0x1009` (`RGB666_1X18`, mode 5) | `0x1009` | `0x1015` (`RGB666_1X24_CPADHI`, mode 6) | `0x1015` |
| Pin group (`neptron-dpi-pins` parameter) | `rgb666-gpio2`: GPIO 2 to 21 | `rgb666-gpio2` | `rgb666-padhi-gpio2`: GPIO 2 to 9, 12 to 17, 20 to 25 | `rgb666-padhi-gpio2` |
| GPIO 0 and 1 | Free | Free | Free | Free (EEPROM pins) |
| `monitor` | Required: `15khz`, `15-31khz`, `31khz` | Only `15khz`, or no line | Only `15khz`, or no line | Required: `15khz` or `31khz` |
| Sync polarity bound | None (the VGA plug carries each sync as the profile says) | Negative (6.2) | Negative | Negative with `15khz`; none with `31khz` |
| Sound, Pi 3 and 4 | Jack | Jack | GPIO 18 and 19 | `15khz`: GPIO 18 and 19. `31khz`: jack (section 9) |
| Sound, Pi 5 | USB only | USB only | USB only | USB only |
| Colour, Pi 5 | 12-bit, notice | 12-bit, notice | 18-bit | 18-bit |
| Interlace now | Off | Off | Off | Off |
| Detection | None | None | None | HAT EEPROM (section 7) |

The format and pin facts are in research 2.4, 3.1 and 5. A board is named by the board, never by `DPI-1` (video-output 1.3).

**Why `vc4-kms-dpi-generic` and not `vc4-kms-vga666` for the VGA666.** The VGA overlay makes a `VGA-1` connector with no panel timing (research 5.1), so the capability table (`connectors = ["DPI"]`) would not match it, and the VGA666 would differ from the three other boards. One overlay for four boards is fewer unproven parts.

**A wrong board.** The sync pins are GPIO 2 and 3 in every format (research 2.4). A user who picks the wrong board gets wrong colours or no colour, never a pixel signal on a sync line. The monitor answer still bounds the line rate.

### 4.2 The custom choice

Unchanged from video-output 2.3, with three additions:

- `format = "rgb565"` on a Pi 5 gives the notice "This board gives 13-bit colour on a Pi 5." (research 3.1: mode 2 is RGB535). `rgb666` and `bgr666` on a Pi 5 keep the 12-bit notice.
- The pixel clock grid of section 5 applies to custom too: it is a fact of the output, not of the board.
- `sync_polarity` keeps its meaning. The presets of 4.1 set it to the value of the "Sync polarity bound" row.

## 5. The pixel clock of the Pi 3 and the Pi 4

### 5.1 The fact

The DPI pixel clock of a Pi 3 and 4 is a fractional divider of one of a few fixed parents (research 2.2). A clock that is the crystal `xosc` divided by a whole number is exact, with no fractional part, and the kernel always takes `xosc` for it. Any other clock gets a fractional divider (LIKELY jitter of one parent period on each pixel), or, on a Pi 3 between 19.2 MHz and about 31 MHz, the nearest parent rate, which can be 20 % or more away from the mode. The DRM mode keeps the asked clock, so nothing reports the difference. Every project that drives these boards uses grid clocks (6.4 MHz, 9.6 MHz) for its native modes (research 2.2).

So the grid is a monitor-safety rule, not only a picture-quality rule: an off-grid clock can put a line rate on the wire that the validator never saw.

### 5.2 The data

The capability table gets a new optional field (the format is append-only, `data/hardware/README.md`):

| Field | Type | Meaning |
| --- | --- | --- |
| `pclock_grid_source_hz` | integer | The output makes exact pixel clocks only at this rate divided by a whole number from 1 to `pclock_grid_divider_max`. A clock is on the grid when it is that quotient and a whole number of kHz |
| `pclock_grid_divider_max` | integer | The largest whole divider (15 for the vc4 DPI clock: 4 integer bits) |

The entries:

| Entry | Match | Grid | `pclock_min_hz` | `pclock_max_hz` |
| --- | --- | --- | --- | --- |
| `pi_vc4_dpi` (kept for the Pi 3; the Zero 2 W matches it too and gets no board) | `brcm,bcm2835-vc4`, `DPI` | 19 200 000 Hz, divider max 15 | 1 280 000 | 19 200 000 |
| `pi4_vc4_dpi` (new) | `brcm,bcm2711-vc5`, `DPI` | 54 000 000 Hz, divider max 15 | 3 600 000 | 54 000 000 |
| `pi5_rp1_dpi` | unchanged | none | 1 000 000 (`rp1dpi_pipe_mode_valid`) | 165 000 000 (the conservative value of the table) |

`pi_vc4_dpi` keeps its id, because an id is stable. Its `of_compatible` loses `brcm,bcm2711-vc5`, which moves to `pi4_vc4_dpi`. The grid clocks are listed in research 2.2 (COMPUTED).

`GpuCaps` gets the field `pclock_grid: Option<PclockGrid>` (append-only, `None` for every other output). This is a contract change of `neptron-types`, `neptron-platform`, `neptron-modeline` and `neptron-safety`, on its own branch with every caller fixed and an ADR (run rule 4). It is safety work: two reviews.

### 5.3 The rule in the policy

When the caps have a grid, the mode of a game is made in this order:

1. The policy makes the mode of Switchres as today.
2. It picks the grid clock and a whole width factor `k` (1, 2, 3, ...) so that `k` times the game width fits the active time of the profile range, with the porch and sync rules of `policy/clock.rs` (each porch and the sync pulse at least 90 % of the nominal time). It takes the largest `k` that fits at the highest grid clock that the total allows, then the next lower grid clock when none fits.
3. It sets the horizontal total from the clock and the line rate of Switchres, and lays out the porches as `whole_khz` does today.
4. The picture placement scales the game by `k` across, as with a super width today (`HorizontalStrategy`).

Examples (COMPUTED, 15.73 kHz, each porch and the sync pulse at 90 % of the `generic_15` nominal time):

| Game width | Pi 3 at 19 200 kHz (total 1 220, at most 964 active pixels) | Pi 4 at 27 000 kHz (total 1 716, at most 1 357 active pixels) |
| --- | --- | --- |
| 256 | 768 (k = 3) | 1 280 (k = 5) |
| 320 | 960 (k = 3) | 1 280 (k = 4) |
| 384 | 768 (k = 2) | 1 152 (k = 3) |
| 512 | 512 (k = 1) | 1 024 (k = 2) |
| 640 | 640 (k = 1) | 1 280 (k = 2) |

The exact layout is the job of the implementer, with a test for each row. The menu of NEPTRON draws at its own width and is placed the same way.

### 5.4 The wall in the validator

`neptron_safety::validate` refuses a mode whose clock is not on the grid of the caps, with a new rejection reason that names the clock and the grid source. So a bug in the policy, a hand-made mode or a tool that commits through the validator can never put an off-grid clock on a Pi 3 or 4 DPI output.

### 5.5 The Pi 3 at 31 kHz

The highest grid clock of a Pi 3 is 19.2 MHz: 610 pixels per line at 31.47 kHz. The porches of `pc_31_120` take at least 117 of them, so at most 493 are active (COMPUTED). A 640-wide menu is drawn at 640 and scaled to 480 across, as the composite output does with its fixed clock. This is owner question Q2. The panel timing of the include for `31khz` is 480x480 at 19.2 MHz (5.6), which is exact on a Pi 3 and on a Pi 4 (54 / 19.2 = 2.8125, a divider with exact 8-bit fractional bits, COMPUTED), and the Pi 5 PLL makes it exactly.

### 5.6 The panel timing of the include

The panel timing is the one mode that the `DPI` connector lists. NEPTRON never commits it, and no other program of the image opens the card (video-output 4.2). It must still be safe for the monitor answer. The values change from video-output 4.2:

| Monitor answer | Panel timing | Line rate, field rate (COMPUTED) | Fits |
| --- | --- | --- | --- |
| `15khz`, `15-31khz` | 320x240p, 6 400 kHz; h 320 332 360 407; v 240 243 246 262; negative syncs | 15.725 kHz, 60.02 Hz | `generic_15`, `arcade_15_31` |
| `31khz` | 480x480p, 19 200 kHz; h 480 492 540 610; v 480 490 493 525; negative syncs | 31.475 kHz, 59.95 Hz | `pc_31_120` |

Each porch and each sync pulse is at least 90 % of the nominal time of the profile, the minimum of the validator (`crates/neptron-safety/src/tolerance.rs`), and each sync pulse is at most 150 % (COMPUTED: at 6 400 kHz, 1.875 µs, 4.375 µs and 7.344 µs against 2.0, 4.7 and 8.0 µs; at 19 200 kHz, 0.625 µs, 2.5 µs and 3.646 µs against 0.671, 2.683 and 3.353 µs; three lines of 31.77 µs of vertical sync against 101 µs).

6 400 kHz is 19.2 MHz / 3 on a Pi 3, and 54 MHz / 8.4375 on a Pi 4, a divider whose fraction fits 8 bits exactly (COMPUTED), so its mean rate is exact on every model. A tier 1 test passes each panel timing through `neptron_safety::validate` against the default preset of its answer, and checks the mean rate that the kernel algorithm gives on each model.

### 5.7 The Pi 5

The RP1 sets its video PLL for each mode (research 3.2), so it has no grid. `pclock_min_hz` becomes 1 000 000 (the driver's limit). The driver logs the obtained rate; a checklist line reads it.

## 6. The mode path and its walls

The path is the one of every output: `Applied` gives the caps and the bound, the policy makes a mode, `neptron_safety::validate` makes the `ValidatedMode`, and the KMS backend commits it with no flag of its own (video-output 4.2). The walls of a board, in order:

1. **The monitor class.** `monitor` bounds the preset (video-output 4.3). A 31 kHz answer never gets a 15 kHz mode, and the reverse. The Monitor profile row lists only the presets inside the class.
2. **The sync polarity.** New. A board with "Negative" in the bound row of 4.1 merges the two syncs into composite sync for SCART, and every project drives it with negative syncs (research 5.3, 5.4). A positive sync can give a wrong composite sync (LIKELY). So with such a board the Monitor profile row also hides every preset that has a range with a positive sync (today `m3129`, whose 15 kHz range is positive), with the reason "Not for this board". A hand-set preset of that kind is not used: the start takes the default preset of the answer and shows `The monitor profile m3129 is not for this board. This start uses generic_15.` This is a filter on the presets that `Applied` passes; the validator gets the polarity from the profile as today.
3. **The pixel clock grid.** Section 5, in the policy and in the validator.
4. **Interlace.** `Applied.interlace` is false for every board and every model (video-output 4.2). The capability table agrees: `pi_vc4_dpi` and `pi4_vc4_dpi` keep `interlace = false` with the quirk `interlace_needs_kernel_patch`, and `pi5_rp1_dpi` changes to `interlace = false` with the quirk `interlace_unproven`. Reason for the Pi 5: with no GPIO 1 in the pin group, the RP1 driver commits an interlaced mode with no error and a wrong VSYNC (research 3.3). So the validator is the only wall, and it must hold. A later data change turns interlace on for one pair (board, model) only after its checklist line passes.
5. **Composite sync.** Only for a custom choice with `id_pins = "video"`, as a capability that the validator checks (video-output 4.2). On a Pi 5 a composite sync mode with no GPIO 1 commits with no sync (research 3.3), so the custom cross check "`sync = "composite"` with `id_pins = "free"`" is a refusal, as video-output 2.3 has it.

Tier 1 tests: each wall alone, with the other walls open; each board with each answer and each model; the panel timings; every shipped preset against the polarity filter.

## 7. Finding the RGB Dual

### 7.1 The facts read

`MachineFacts.hat` reads `/proc/device-tree/hat/product` and `/proc/device-tree/hat/uuid` (video-output 1.3). The firmware fills `/hat` from the EEPROM and deletes it with no HAT (research 4). Each property is a string with a final NUL byte.

### 7.2 The rule

| `hat` value | When |
| --- | --- |
| `RgbDual2` (new) | `product` starts with `Recalbox RGB Dual 2` (ASCII case ignored) |
| `RgbDual` | Not `RgbDual2`, and `product` starts with `Recalbox RGB Dual`, or `uuid` equals `1c955808-681f-4bbc-a2ef-b7ea47cd388e` |
| `Other(uuid)` | A `/hat` node with other values |
| `None` | No `/hat` node, or no `product` and no `uuid` |

Reasons: Recalbox finds the board by the product string, the firmware map uses the UUID, and the HAT rule says that a UUID is unique per board (research 4). Either fact is enough. The exact product string is UNVERIFIED (checklist line H4), so the rule matches the prefix that Recalbox matches and checks the longer RGB Dual 2 name first.

A wrong detection is not a safety fault: `found` only sets the mark "(found)" and the notice, and `auto` never drives a board (video-output 1.4, rule 1).

### 7.3 The RGB Dual 2

The RGB Dual 2 needs GPIO 0, 1 and 26 and an I2S codec (research 5.5). Driven as an RGB Dual it would not work. So:

- `validate(Board(RgbDual), facts)` with `hat = RgbDual2` is refused: `This is a Recalbox RGB Dual 2. NEPTRON cannot drive it yet.` The menu entry is disabled with the same text.
- With `auto`, `hat = RgbDual2` gives the Info notice `A Recalbox RGB Dual 2 is fitted. NEPTRON cannot drive it yet.`

This replaces the default of OP-138 (owner question Q4).

### 7.4 `dtoverlay=` and the EEPROM

`config.txt` keeps `dtoverlay=` as its first directive line (video-output 3.2), so the firmware loads no HAT overlay. Two facts need the bench: that `/hat` is still filled (checklist H3), and that the GPIO map atom of the EEPROM sets no pin to an output (checklist H5, research 4).

## 8. The boot path

Unchanged from video-output 3.2 to 3.9. The include of a board, for example a VGA666 at 15 kHz (the same text on every model):

```text
# Written by NEPTRON from [video] in neptron.toml at each change.
# Do not edit: NEPTRON writes it again at the next start.
# output = "vga666", monitor = "15khz"
dtparam=composite=off
dtoverlay=vc4-kms-dpi-generic
dtparam=bus-format=0x1009
dtparam=clock-frequency=6400000
dtparam=hactive=320
dtparam=hfp=12
dtparam=hsync=28
dtparam=hbp=47
dtparam=vactive=240
dtparam=vfp=3
dtparam=vsync=3
dtparam=vbp=16
dtparam=hsync-invert
dtparam=vsync-invert
dtoverlay=neptron-dpi-pins,rgb666-gpio2
```

The timing lines follow 5.6. The other forms differ in the format line (`dtparam=rgb666-padhi` for mode 6), the timing of the answer, the pin parameter, and the sound line of section 9. The development image adds `enable_uart=0` (video-output 3.5).

**`neptron-dpi-pins`.** Source `os/board/rpi/overlays/neptron-dpi-pins-overlay.dts`, built with the `dtc` of Buildroot's `host-dtc` in `post-image.sh`, with `-@` so that its labels resolve. One fragment sets `pinctrl-0` of the `dpi` node. One parameter for each `gpio2` group: `rgb666-gpio2`, `rgb666-padhi-gpio2`, `rgb565-gpio2`, `rgb565-padhi-gpio2`. The labels exist on the Pi 3, 4 and 5 (research 2.4, 3.1). Its licence is GPL-2.0, as the kernel overlays it targets.

**The boot partition.** `post-image.sh` copies `vc4-kms-dpi-generic.dtbo`, `audremap.dtbo` and `neptron-dpi-pins.dtbo` to `overlays/`, and `BR2_LINUX_KERNEL_INTREE_DTSO_NAMES` gets `overlays/vc4-kms-dpi-generic` and `overlays/audremap`.

**The kernel options.** `CONFIG_DRM_PANEL_SIMPLE=y`, `CONFIG_DRM_RP1_DPI=y`, `CONFIG_RP1_PIO=y` (video-output 3.4). `check-kernel-config.sh` requires them.

**The patch.** One NEPTRON patch, `os/board/rpi/patches/linux/0001-drm-vc4-dpi-accept-interlaced-modes.patch`: it deletes the interlace refusal of `vc4_dpi_encoder_mode_valid` (research 2.3). NEPTRON writes it from the kernel source; it copies no Recalbox file. Licence GPL-2.0-only, the licence of `vc4_dpi.c`. `check-kernel-patches.sh` changes from "no patch" to "exactly this patch, with its SHA-256 in `linux.hash`". The patch changes no behaviour while the capability table refuses interlace, because the validator never asks for an interlaced mode there.

## 9. Sound

As video-output 6, with these changes:

- **The RGB Dual at 31 kHz.** The VGA plug of the board carries no sound, and Recalbox moves the sound to the jack when the 31 kHz switch is on (research 5.4). So `rgb-dual` with `31khz` writes no `audremap` line, and the sound stays on the jack (LIKELY; checklist S2).
- **The jack with `audremap` on a Pi 4.** `enable_jack` does nothing on the BCM2711 (research 2.5), so with RGB-Pi or the RGB Dual at 15 kHz the jack of a Pi 4 is silent. The include does not set `enable_jack` on any model, so the behaviour is the same on a Pi 3 and a Pi 4.
- **The Pi 5.** No board gives sound (research 3.4). `audio.output = "auto"` takes a USB device, else the notice of S09 Q6.

## 10. Failure and recovery

Every row ends in a picture on HDMI or composite, or in a state that the power-on hold brings back (video-output 5). No row needs a file edited by hand.

| Failure | What happens | Way back |
| --- | --- | --- |
| An overlay file is missing or does not apply | No `DPI` connector. The loop guard takes the output rule and shows `The video output did not change. This start uses HDMI.` (video-output 3.7) | Automatic |
| The include does not reach the overlay (a firmware that ignores it) | Same as above | Automatic |
| The include never matches after a write | The restart counter allows one restart, then the safe rule with a notice (video-output 3.7) | Automatic |
| A board is chosen but none is fitted | `DPI-1` is connected (no detection), NEPTRON drives the pins, HDMI is off | The power-on hold |
| The wrong board is chosen | Wrong colours, valid sync (4.1) | The menu on the board's own picture, or the hold |
| A wrong monitor answer | The monitor gets the class of the answer | The hold. The VGA666 and the RGB Dual ask with no default, and the confirm names the answer |
| `vc4` does not bind (a missing panel driver) | No card on a Pi 3 or 4. The launcher starts the frontend with no card, and the first run listens for the hold (video-output 5.3) | The hold |
| A power cut during a write | One of the states of video-output 3.7; at worst one more restart | Automatic |
| An RGB Dual 2 is fitted | `rgb-dual` refused; `auto` gives HDMI with a notice | Not needed |

The hold works with no picture: Select and Start (or Right Shift and Enter) from power-on, until the green LED blinks fast. The confirm of a board says it (video-output 3.8).

## 11. What the user sees

### 11.1 The entries

The Output row on a Pi lists, after the connectors: `VGA666`, `Pi2SCART`, `RGB-Pi`, `RGB-Dual`. On a PC, a Zero 2 W or an unknown ARM board they are not listed (video-output 1.4, rule 3).

### 11.2 The untested mark

The owner decided that an untested board is marked. The research shows that the facts differ per model (the clock, the colour depth, the sound), so the mark is per pair (board, model). `CHOICES` gets, for each board, the list of models on which a bench line passed; today the list is empty for every board.

| State | Entry label | Help line and first-run notice (Info) |
| --- | --- | --- |
| Untested on this model | `VGA666 (untested)` | `VGA666 is untested on this Pi. With no picture, hold Select and Start at power-on.` |
| Tested on this model | `VGA666` | none |
| RGB Dual found | `RGB-Dual (found)`, or `RGB-Dual (found, untested)` | as video-output 4.6 |

The other notices of video-output 4.6 stay, with the 13-bit text of 4.2 and the RGB Dual 2 texts of 7.3.

### 11.3 The questions

The VGA666 question (three entries, no default) and the RGB Dual question (two entries, the help line about the switch) are those of video-output 3.8. The focus starts on Cancel.

### 11.4 The shipped Pi `neptron.toml`

The `[video]` comment lists the board values in the order of the menu, and a `monitor` example that says it goes only with `vga666`, `rgb-dual` or `custom` (owner decision of 2026-12-10). A test holds the file byte for byte to the text of the spec of the work package that changes it.

## 12. Tests and the hardware checklist

### 12.1 What runs with no hardware

Tier 1 (`cargo xtask test -p` of each crate):

- The include generator: for each board, each answer, each model, each image variant (release, development), the text against a stored fixture in `apps/neptron/tests/fixtures/include/`. Each fixture is also an input of the device tree check below.
- `validate` for every board, answer, model and HAT state (video-output 7.1), with the RGB Dual 2 rows.
- The HAT rule of 7.2 on fixture folders: no `/hat`; the RGB Dual by product; by UUID; the RGB Dual 2; another HAT; a property with no final NUL; an empty property.
- The pixel clock grid: the grid of each entry; a replay of `bcm2835_clock_choose_div` and of the parent choice of `bcm2835_clock_determine_rate` (research 2.2) that proves each grid clock gives the `xosc` parent and a divider with no fractional part, and that a chosen off-grid clock (25 175 kHz on a Pi 3) does not; the policy rows of 5.3; the validator refusal of 5.4 with its reason.
- The panel timings of 5.6 through `neptron_safety::validate` against the default preset of each answer, and their mean rate on each model.
- The polarity filter of 6.2 against every shipped preset.
- The capability table: the new fields, the split of `pi_vc4_dpi`, and `pi5_rp1_dpi` with interlace off.
- The custom checks of video-output 2.3 and the 13-bit notice.

Image and boot checks (run by the image build, `cargo xtask os build`):

- `check-device-trees.sh`: each include fixture applied with `fdtoverlay` to each base tree, in the release order and the development order; then `fdtget` checks the panel timing, `bus-format`, the pin group, that `pinctrl-0` names no group with GPIO 0 or 1, `rp1_vec` disabled on a Pi 5, fragment 11 disabled on a Pi 3, and the root `compatible` (video-output 3.4).
- `neptron-dpi-pins-overlay.dts` compiles with `dtc -@` with no warning.
- `check-kernel-config.sh` with the three options; `check-kernel-patches.sh` with the one patch and its hash; the patch applies to the pinned kernel with no offset.
- `.github/check-pi-image.sh`: the overlays on the boot partition, `dtoverlay=` first, the empty shipped include.
- `cargo xtask os app-check` on the aarch64 QEMU image: a `[video]` with a board is refused there (`OtherArm`), with the notice.

The screen simulator (`cargo xtask screen`): the cases of video-output 7.2, with the grid width of 5.3 for each model and the 12-bit wire picture of mode 5 on a Pi 5.

### 12.2 What needs hardware

Each line goes to `docs/hardware-checklist.md` as `needs-hardware`. A board stays "untested" on a model until all lines of its row pass on that model. "Common" lines run once per model with any board.

**Common lines, per model (Pi 3, Pi 4, Pi 5):**

| Id | Check |
| --- | --- |
| H1 | From power-on to the first NEPTRON mode, no sync on GPIO 2 and 3 (scope), with each board form |
| H2 | `dtparam=composite=off` from the include turns the VEC off (Pi 3, Pi 5) |
| H3 | With `dtoverlay=` first, `/proc/device-tree/hat/product` and `uuid` are still there (any HAT) |
| H4 | `neptron-dpi-pins` leaves GPIO 0 and 1 as inputs (`pinctrl get 0,1`) |
| H5 | The development image with a board: GPIO 14 and 15 carry the DPI function, the PL011 binds with no pins (video-output 3.5) |
| H6 | Pi 3 and 4: `cat /sys/kernel/debug/clk/dpi/clk_rate` and `clk_parent` after a commit at 6 400 kHz (Pi 3) or 6 750 kHz (Pi 4): the parent is `xosc` and the rate is exact; then a scope on the pixel clock pin shows no period jitter. Pi 5: the `rp1-dpi` log line "got ... DPI=" equals the mode clock |
| H7 | The power-on hold with a board and no other display: the LED blinks, the machine restarts on HDMI or composite |
| H8 | A card moved from a Pi 4 with a board include to a Pi 5, and to a Pi 3 (video-output 7.5, line 15) |

**Board lines, each on the Pi 3, the Pi 4 and the Pi 5 (twelve pairs):**

| Id | Board | Check |
| --- | --- | --- |
| V1 | VGA666 | `15khz` on a 15 kHz CRT: 320x240p and 256x240p, stable, line rate on a scope inside `generic_15` |
| V2 | VGA666 | `31khz` on a PC monitor: the boot prompt, the picture of `pc_31_120`, no 15 kHz signal at any time (scope on HSYNC from power-on). On a Pi 3: the scaled 640 menu of 5.5 |
| V3 | VGA666 | `15-31khz` on a multisync monitor: one 15 kHz and one 31 kHz mode |
| V4 | VGA666 | Colour order and black level; Pi 5: the 12-bit picture as seen |
| P1 | Pi2SCART | `15khz` on a SCART TV: picture, colour order, composite sync made by the board |
| P2 | Pi2SCART | Sound through the jack cable (Pi 3, 4) |
| R1 | RGB-Pi | `15khz` on a SCART TV: picture, colour order, the cable's composite sync |
| R2 | RGB-Pi | Sound on GPIO 18 and 19 (Pi 3, 4); the jack silent on a Pi 4 |
| D1 | RGB-Dual | `found` with `auto`: HDMI, the mark and the notice |
| D2 | RGB-Dual | `15khz` on SCART with the 31 kHz switch off: picture and sound on GPIO 18 and 19 (Pi 3, 4) |
| D3 | RGB-Dual | `31khz` on VGA with the switch on: picture, sound on the jack (Pi 3, 4) |
| D4 | RGB-Dual | The GPIO map atom: pin functions before Linux (`pinctrl`) set no pin to an output; `product` string recorded |

**Lines for later work (interlace):**

| Id | Check | Then |
| --- | --- | --- |
| I1 | Pi 3 and 4 with the patch: 480i and 576i on a 15 kHz CRT, field order, no vertical jump, one flip per frame | `interlace = true` on that entry, by a data change with its own review |
| I2 | Pi 5 with GPIO 1 driven (owner question Q3): 480i and 576i, the "Using PIO" log line, field order, bootloader date | `interlace = true` on `pi5_rp1_dpi` for the boards that allow GPIO 1 |

**Sound lines:** S1 the Pi 5 with a board and a USB adapter; S2 the RGB Dual at 31 kHz on the jack (D3).

## 13. Facts that the research shows to be wrong

In documents that a task does not edit (`docs/definition/`), the orchestrator decides the correction. The others change in the work packages of section 14.

| Where | Text | What the source says |
| --- | --- | --- |
| `docs/spec/video-output.md` 4.2 | "On a Pi 5, interlace needs GPIO 1, 2 and 3 in the pin map, else the commit fails with 'DPI needs GPIOs 1-3 for Interlace or CSync'" | The commit succeeds. `rp1dpi_pipe_update` ignores the error of `rp1dpi_pio_start`, and the pins carry a wrong VSYNC (research 3.3). The conclusion of 4.2 stays right: `Applied.interlace` must be false |
| `data/hardware/matrix.toml`, `pi5_rp1_dpi` | `interlace = true` | No bench proof, no GPIO 1 with any preset, and a commit that does not fail (research 3.3). Must be `false` with `interlace_unproven` until line I2 passes |
| `docs/definition/07-hardware-support-matrix.md`, the Pi 4 and 3 row | "15 kHz progressive: Native, any timing" | Exact only on the `xosc` grid; other clocks are fractional, and on a Pi 3 some clocks are far from the mode (research 2.2) |
| `data/hardware/README.md`, source of `pi_vc4_dpi` | "GPIO DPI with any timing" | Same as above |
| `docs/definition/07-hardware-support-matrix.md`, last note | "RePlayOS supports GPIO DPI on Pi 5 only, so there is no reference implementation for the older boards" | Recalbox has carried the vc4 DPI interlace change since 2022-02-18 and ships 480i and 576i modes for the Pi 3 and 4 (research 2.3) |
| `docs/spec/video-output.md` 4.2 | The panel timings 6 560 kHz (15 kHz) and 25 175 kHz (31 kHz) | 6 560 kHz is off the grid on a Pi 3 and 4; 25 175 kHz cannot be made on a Pi 3 and can come out near 19.2 or 31 MHz (research 2.2). Replaced by 5.6 |
| `docs/spec/video-output.md` 4.6 | "a custom format of mode 2 or 5 on a Pi 5" gives "12-bit colour" | Mode 2 (`RGB565_1X16`) is "effectively RGB535", 13 bits (research 3.1) |
| `docs/spec/video-output.md` 10.2, OP-138 default | The RGB Dual 2 "is offered as `rgb-dual` with the 'not found' notice" | The RGB Dual 2 needs GPIO 0, 1 and 26 and an I2S codec, and its product string starts with the RGB Dual one (research 4, 5.5). Driving it as an RGB Dual does not work. Replaced by 7.3 |
| `docs/spec/video-output.md` 3.4 and 10.3 | The RGB Dual "found by its HAT EEPROM" through the UUID | The HAT rule makes a UUID unique per board; Recalbox matches the product string (research 4). Section 7.2 reads both |
| `docs/spec/video-output.md` 6 | "Whether the jack still plays when `audremap` moves the PWM to the header is UNVERIFIED" | The overlay README says `enable_jack` "Does nothing on BCM2711" (research 2.5): on a Pi 4 the jack is off (LIKELY). Still a checklist line (R2) |
| `docs/spec/video-output.md` 3.4, RGB-Dual sound | "PWM on GPIO 18 and 19" for every answer | At 31 kHz the sound goes to the jack (research 5.4, section 9) |
| `os/board/rpi/check-kernel-patches.sh`, its comment | "the Raspberry Pi kernel gets no kernel patch" | Correct today; work package W2 changes it to "one patch" |

The board entry of T117 holds no wrong fact. Its name lists three boards; the owner's decisions in it add the fourth.

## 14. The work packages, in merge order

Each package is one commit or a short series. Each commit builds and passes T0; the head passes T1. No package needs hardware to build or to merge: every hardware result is a checklist line of 12.2. "Two reviews" means two reviewers that do not see each other's report (run rule 7).

| # | Package | Owned paths | Tests | Gate | Reviews |
| --- | --- | --- | --- | --- | --- |
| W1 | `build(os)`: `DRM_PANEL_SIMPLE`, `DRM_RP1_DPI`, `RP1_PIO` built in; `check-kernel-config.sh` | `os/board/rpi/video.config`, `os/board/rpi/check-kernel-config.sh` | the config check on the image | image builds | one |
| W2 | `build(os)`: the NEPTRON vc4 DPI interlace patch, alone; `check-kernel-patches.sh` allows exactly it; `LICENCES.txt` line | `os/board/rpi/patches/linux`, `os/board/rpi/check-kernel-patches.sh`, `os/board/rpi/LICENCES.txt` | the patch check; the patch applies with no offset | image builds | two: monitor safety |
| W3 | Contract change on its own branch, with an ADR: the pixel clock grid (5.2 to 5.4): the matrix fields and the split of `pi_vc4_dpi`, `pi5_rp1_dpi` with interlace off and `pclock_min_hz` 1 MHz, `GpuCaps.pclock_grid`, the policy rule, the validator refusal; every caller fixed | `data/hardware`, `crates/neptron-platform`, `crates/neptron-types`, `crates/neptron-modeline`, `crates/neptron-safety`, `docs/adr` | the grid and replay tests of 12.1; the policy rows of 5.3; the validator refusal; every shipped preset unchanged on every other output | `cargo xtask test` of the five crates, `kms-check`, T1 | two: monitor safety |
| W4 | `build(os)`: `dtoverlay=` first in `config.txt`; `neptron-dpi-pins` source and its build; the overlays on the boot partition; `check-device-trees.sh` with the include fixtures in both orders | `os/board/rpi`, `.github/check-pi-image.sh` | the device tree checks of 12.1 | image builds (both variants), boot checks | two: monitor safety |
| W5 | `feat(app)`: `Board`, `MonitorAnswer`, the presets of 4.1, the include forms and their fixtures, the panel timings of 5.6, the monitor bound, the polarity filter of 6.2, the sound lines of 9, the notices, the per-model untested marks of 11.2; the shipped Pi `neptron.toml` with the board values (11.4) | `apps/neptron`, `os/board/rpi/neptron.toml` | `validate` table, include fixtures, panel timings, polarity filter, the shipped file | `cargo xtask test -p neptron` | two: monitor safety |
| W6 | `feat(app)`: the DPI guard place and the bound on every guard path (video-output 4.3) | `apps/neptron` | the guard path tests of video-output 4.3 | `cargo xtask test -p neptron` | two: monitor safety |
| W7 | `docs(spec)`: `docs/spec/display-guard.md` gets the DPI place and the bound | `docs/spec/display-guard.md` | none | T0 | one |
| W8 | `feat(app)`: the HAT facts and the rule of 7.2, the RGB Dual found mark, the RGB Dual 2 refusal | `apps/neptron` | the HAT fixture tests | `cargo xtask test -p neptron` | two: monitor safety |
| W9 | Contract change on its own branch: composite sync as a capability (video-output 4.2) | `crates/neptron-types`, `crates/neptron-safety`, `crates/neptron-kms`, `docs/adr` | the tests of video-output 4.2 | the three crates, `kms-check`, T1 | two: monitor safety |
| W10 | `feat(app)`: the custom choice (video-output 2.3, with 4.2 here) | `apps/neptron` | each key, each cross check, the pin sets against the kernel groups | `cargo xtask test -p neptron` | two: monitor safety |
| W11 | `feat(app)`: the sound rule of section 9 and video-output 6 | `apps/neptron` | the route of each board, answer and model | T2 | one |
| W12 | `test(testkit)`, `feat(xtask)`: the screen simulator option and cases | `crates/neptron-testkit`, `xtask` | `cargo xtask screen gate` | screen gate | one, and the orchestrator's look (run rule 21) |
| W13 | `docs`: the checklist lines of 12.2; `os/README.md`, `xtask/README.md`, `data/hardware/README.md` | `docs/hardware-checklist.md`, `os/README.md`, `xtask/README.md`, `data/hardware/README.md` | none | T0 | one |

W3 comes before W5, so the board steps test against the right capabilities. W9 and W10 can move after the merge of the four boards: no preset uses them. The gate of T117 stays: T2, the image builds, the boot checks, the checklist lines written.

The "Owns" column of T117 lists every path above except `crates/neptron-platform` and `crates/neptron-modeline`, which W3 needs, and `docs/spec/display-guard.md` is inside `docs/spec`. The orchestrator adds the two crates, or runs W3 as its own task.

## 15. Questions for the owner

Each question has options and a recommendation. Until the answer, the build uses the recommendation as the safe default.

**Q1. The pixel clock of the Pi 3 and 4.** The DPI clock is exact only on the crystal grid (section 5).
- (a) Grid clocks only, with a whole width factor (a "super width" of 2 to 5 times the game width), and a validator wall. Fewest unproven parts; a sharp picture with no jitter (LIKELY).
- (b) Any whole-kHz clock, as on the PC. Native widths, but a fractional divider (LIKELY jitter) and, on a Pi 3 near 25 MHz, a clock far from the mode.
- (c) Grid clocks with native widths only (6.4 MHz or 6.75 MHz), and a picture scaled across for other widths.
- Recommendation: (a). It is also a safety rule.

**Q2. A VGA666 at 31 kHz on a Pi 3.** The grid gives at most 493 active pixels at 31 kHz (5.5).
- (a) Draw at 640 and scale to 480 across (as composite does).
- (b) Allow a PLL clock (33.3 MHz from a 500 MHz PLL) after a bench line reads the PLL rate.
- (c) Refuse `31khz` and `15-31khz` on a Pi 3.
- Recommendation: (a) now, and (b) as a later task if the bench shows the PLL rate.

**Q3. Interlace on a Pi 5 with the VGA666, the Pi2SCART and the RGB-Pi.** RP1 interlace needs GPIO 1. These three boards do not use GPIO 0 and 1 (research 5), and P2 reports 480i with the RGB-Pi and GPIO 0 and 1 driven. The RGB Dual has its EEPROM on them.
- (a) Keep GPIO 0 and 1 free on every board; no interlace on a Pi 5 (OP-139 today).
- (b) Drive GPIO 0 and 1 for the three boards with no EEPROM, on a Pi 5 only, so that interlace can come with a data change after line I2.
- Recommendation: (b), with interlace still off until I2 passes. The Pi2SCART is LIKELY free on GPIO 0 and 1 too, but no maker document says so; it can stay with (a) until a bench reads its pins.

**Q4. The RGB Dual 2.**
- (a) Detect it and refuse it, with a notice (7.3).
- (b) Offer it as an RGB Dual with the "not found" notice (OP-138 today).
- (c) A later task drives it (its control pins and its codec).
- Recommendation: (a) now, (c) as a task with release `later`.

**Q5. The fan of the RGB Dual (GPIO 26).**
- (a) Not driven (OP-137 today).
- (b) Driven by the in-kernel `gpio-fan` driver with a trip at 60 °C, from the NEPTRON pin overlay, with the RGB Dual only.
- Recommendation: (a) in T117 (fewer unproven parts), (b) as a small later task.

**Q6. Presets with a positive sync on a SCART board.**
- (a) Hidden from the Monitor profile row with such a board (6.2).
- (b) Allowed.
- Recommendation: (a).

**Q7. The untested mark.**
- (a) Per pair (board, model), as 11.2.
- (b) Per board only.
- Recommendation: (a): the clock, the colour and the sound differ per model, so a pass on a Pi 4 says nothing about a Pi 3.

**Q8. The RGB Dual at 31 kHz: the sound.**
- (a) The jack, as Recalbox does (section 9).
- (b) GPIO 18 and 19 as at 15 kHz.
- Recommendation: (a).

**Q9. An old Pi 5 bootloader.** RP1 interlace needs a recent bootloader (research 3.3). Interlace is off now.
- (a) No check in T117.
- (b) Read the bootloader date and show a notice.
- Recommendation: (a); (b) belongs to the task that turns Pi 5 interlace on.

## 16. Open points

The ids are for the orchestrator. Changes against video-output 10.2:

| Id | Change |
| --- | --- |
| OP-136 | No change: the switches are not read |
| OP-137 | No change in T117; question Q5 |
| OP-138 | Default changes to "detected and refused" (7.3); question Q4 |
| OP-139 | Default stays (no interlace with a preset on a Pi 5); question Q3 |
| OP-140 | No change |
| New | The pixel clock grid of the Pi 3 and 4 (Q1): default (a) |
| New | The Pi 3 at 31 kHz (Q2): default (a) |
| New | The polarity filter of a SCART board (Q6): default (a) |
