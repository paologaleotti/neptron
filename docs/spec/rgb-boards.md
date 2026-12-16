# GPIO RGB boards

This spec is the build design of task T117: a CRT on the RGB pins of a Raspberry Pi 3, 4 or 5, through the VGA666, the Pi2SCART, the RGB-Pi cable or the Recalbox RGB Dual, with no file edited by hand. It is the "spec first" file of the task. It holds no product code.

`docs/spec/video-output.md` and ADR 0032 stay the contract of the output choice: the `[video]` section of `neptron.toml`, `validate`, the include `neptron-output.txt`, the boot writer, the restart and the recovery. This spec does not repeat them. It gives what the research (`docs/spec/rgb-boards-research.md`) adds or changes, the per-board and per-model rules, the tests, the hardware checklist and the work packages. Where this spec and `video-output.md` differ, this spec is the newer design, and section 13 lists each difference.

This version takes in the review of 2026-12-14 and the owner's answers of the same day, the last ones given after research sections 10 and 11. No question of the design stays open (section 15).

The marks VERIFIED, REPORTED, LIKELY, UNVERIFIED and COMPUTED have the meaning of the research file. A reference such as "research 2.2" is a section of that file.

## 1. The owner's decisions

From the board entry of T117 (2026-12-09 and 2026-12-10):

1. All four boards on the Pi 3, 4 and 5. A board that no bench has proven is marked "untested" in the UI.
2. A board is an entry of the row Output (shown as "Video output"), with the confirm and the restart.
3. A chosen board wins over HDMI, and composite is off.
4. A VGA666 asks which monitor it drives, with no default. The RGB Dual asks too (15 kHz or 31 kHz).
5. The RGB Dual is found by its HAT EEPROM. `auto` never drives a board. A found RGB Dual shows as "found", with a notice.
6. The interlace patch of the Pi 3 and 4 is carried, and interlace stays off until a bench proves it. Replaced by decision 13 on 2026-12-14.
7. VGA666 and Pi2SCART on a Pi 5 show a notice about the colour depth.
8. The output is set in one place of `neptron.toml`, with the same choices as the menu, checked with clear errors, and well tested. The shipped Pi `neptron.toml` lists the board values and the `monitor` example, in the same change as the code that accepts them.

From the owner on 2026-12-14:

9. The owner cannot test every board. So the design must be reliable, must use the path with the fewest unproven parts, and must fail safe.
10. **The pixel clock on a Pi 3 and 4: exact clocks only, with the validator wall.** Decided. An exact clock is a whole divider of a parent whose rate is known (section 5).
11. **The custom board entry: later, not in release 0.2.** `output = "custom"` gives a clear refusal (4.2). The composite sync capability, which only custom uses, leaves this release too.
12. The owner asked for more research on 31 kHz on a Pi 3 ("we should double check and research this better") and on interlace ("how do others do interlace on pis??"). Research sections 10 and 11 answer the two questions. Then:
13. **Interlace: option C (Q1).** The patch is in the image, and interlace is on now on the Pi 3 and the Pi 4 for each board, with the untested mark per board and model. Pi 5 interlace stays off, and GPIO 0 and 1 stay free. This is the owner's choice against the safer default, so section 8.5 makes it as solid as it can be with no bench: the modes offered, the field order with its proof, the walls, and the way back.
14. **The Pi 3 at 31 kHz: option B (Q2).** A whole divider of `plld_per` (50 MHz, 1 280 active pixels) when the rate read at the start gives 500 MHz, else list A (19.2 MHz, 480 active pixels). The firmware sets PLLD at each boot; the read is a guard (section 5.6, research 10.2).
15. **The RGB Dual 2: (a) (Q3).** It is detected, every board is refused, and a notice says why (4.3, 7.3).
16. **The RGB Dual at 31 kHz: the jack (Q4, option (a)).** Section 9.

## 2. The design in ten lines

1. One stock kernel overlay for every board on every model: `vc4-kms-dpi-generic`, with the format and a safe panel timing from the include. No out-of-tree driver, no fixed mode list.
2. One small NEPTRON overlay, `neptron-dpi-pins`, selects a pin group that leaves GPIO 0 and 1 free, on every board and every model in this release.
3. The include `neptron-output.txt` is generated from `[video]` by a pure function and written with temp file, `fsync`, rename (video-output 3.3 to 3.7). `config.txt` never changes.
4. Before the DPI card opens, the start checks the live device tree: the pin group, the bus format, a progressive panel timing, and on a Pi 5 no composite card. A mismatch counts as "no DPI connector", so the loop guard gives HDMI.
5. NEPTRON commits its own modes through `ValidatedMode`. The panel timing of the overlay is never committed.
6. On a Pi 3 and 4 every DPI pixel clock is exact: a whole divider of a parent whose rate is known. The caps carry the closed list of these clocks, the policy picks from it, and the validator refuses every other clock. With no list, a board does not open on these models. On a Pi 3, 31 kHz uses 50 MHz from `plld_per` when its rate is read as 500 MHz, else 19.2 MHz.
7. The monitor answer bounds the profile (video-output 4.3). On a Pi 3 and 4, interlace is on for each board from the commit that adds the kernel patch (W2): only 525-line (480i) and 625-line (576i) modes, only where the profile declares those lines, with the pixel valve rules of 8.5 in the policy and in the validator. A setting turns it off. On a Pi 5 interlace is off.
8. The RGB Dual is found by its HAT `/hat/product` or `/hat/uuid`. With an RGB Dual fitted, every other board is refused; with an RGB Dual 2 fitted, every board is refused.
9. Sound: the jack for VGA666, Pi2SCART and the RGB Dual at 31 kHz; GPIO 18 and 19 for RGB-Pi and the RGB Dual at 15 kHz on a Pi 3 and 4; USB only on a Pi 5.
10. Every failure ends on HDMI or composite, or in a state that the power-on hold (Select and Start) brings back to `auto`.

## 3. How the design keeps the unproven parts few

| Part | Proven by | Unproven, and what a failure gives |
| --- | --- | --- |
| The overlay `vc4-kms-dpi-generic` | Stock kernel file, used on a Pi 5 by P2 (REPORTED) and by RGB-Pi OS 4 on a Pi 4 (REPORTED) | Only its use with a `pinctrl-0` change after it. A failure gives no `DPI` connector or a live tree mismatch, and the loop guard falls back to HDMI or composite |
| `neptron-dpi-pins` | `dtc` compile and `dtmerge` checks of every include in the image build (8.3) | The pin functions on hardware. The live tree check (8.4) reads the result at each start |
| The include and the writer | Tier 1 tests with cut writes (video-output 7.1) | The FAT behaviour at a power cut (section 10) |
| The exact clock list | A replay of the kernel clock choice, written from the arithmetic, in a tier 1 test (5.3) | The parent rates on hardware. The start reads them; the `xosc` clocks need none of them |
| The clock on the wire | The read-back of the clock after each commit (5.8) | Only a scope sees the wire. The read-back sees the divider and the parent |
| The interlace patch and 480i and 576i on a Pi 3 and 4 | Image build, patch check; the field timing that the pixel valve sends, computed from the kernel source and checked by the validator (8.5); Recalbox ships the same change since 2022 (REPORTED) | The picture of an interlaced mode on a tube (checklist I1). A wrong picture shows only in a game with 480 or 576 lines: the menu stays progressive, and the setting `interlace = false` or the power-on hold takes it away (8.5) |
| RGB Dual detection | Tier 1 tests on fixture `/hat` folders | The product string on a real board. A wrong detection changes a mark and a refusal, never a mode: `auto` never drives a board |

No NEPTRON code runs in the kernel. Every new kernel-side part is data: an overlay, config options, one 3-line patch.

## 4. The boards

### 4.1 The presets

| File value | `vga666` | `pi2scart` | `rgb-pi` | `rgb-dual` |
| --- | --- | --- | --- | --- |
| Menu label | VGA666 | Pi2SCART | RGB-Pi | RGB-Dual |
| Bus format | `0x1009` (`RGB666_1X18`, mode 5) | `0x1009` | `0x1015` (`RGB666_1X24_CPADHI`, mode 6) | `0x1015` |
| Pin group (`neptron-dpi-pins` parameter) | `rgb666-gpio2`: GPIO 2 to 21 | `rgb666-gpio2` | `rgb666-padhi-gpio2`: GPIO 2 to 9, 12 to 17, 20 to 25 | `rgb666-padhi-gpio2` |
| GPIO 0 and 1 | Free | Free | Free | Free (EEPROM pins) |
| `monitor` | Required: `15khz`, `15-31khz`, `31khz` | Only `15khz`, or no line | Only `15khz`, or no line | Required: `15khz` or `31khz` |
| Sound, Pi 3 and 4 | Jack | Jack | GPIO 18 and 19 | `15khz`: GPIO 18 and 19. `31khz`: jack (section 9) |
| Sound, Pi 5 | USB only | USB only | USB only | USB only |
| Colour, Pi 5 | 12-bit, notice | 12-bit, notice | 18-bit | 18-bit |
| Interlace, Pi 3 and 4 | On with `15khz` and `15-31khz` (untested) | On (untested) | On (untested) | On with `15khz` (untested) |
| Interlace, Pi 5 | Off | Off | Off | Off |
| Detection | None | None | None | HAT EEPROM (section 7) |

The format and pin facts are in research 2.4, 3.1 and 5. A board is named by the board, never by `DPI-1` (video-output 1.3).

**Sync polarity.** Every preset of the 15 kHz class has negative H and V syncs, which is what the SCART boards need (research 5.3, 5.4). A tier 1 test holds this for every shipped preset of the class, so a new preset with a positive sync fails the test. `m3129`, the one preset with a positive 15 kHz range, has ranges at 24 and 31 kHz too, so it is not in the 15 kHz class and a SCART board never gets it. No filter is needed.

**Why `vc4-kms-dpi-generic` and not `vc4-kms-vga666` for the VGA666.** The VGA overlay makes a `VGA-1` connector with no panel timing (research 5.1), so the capability table (`connectors = ["DPI"]`) would not match it, and the VGA666 would differ from the three other boards. One overlay for four boards is fewer unproven parts.

**The overlay and the connector of each board.** Every board (`vga666`, `pi2scart`, `rgb-pi`, `rgb-dual`) on a Pi 3 and a Pi 4 uses `vc4-kms-dpi-generic` and gives the connector `DPI-1`, of kind `DPI`. The two entries `pi_vc4_dpi` and `pi4_vc4_dpi` match only the kind `DPI`. A `VGA-1` connector on a `vc4-drm` card comes from an overlay that NEPTRON does not use (`vc4-kms-vga666`, a `dumb-vga-dac` bridge on the DPI). It matches no entry, and every kind of a `vc4-drm` card except `HDMI-A` and `Composite` gets the no-mode caps (`UNMATCHED_VC4_DPI_CAPS`, `caps_without_entry`), so the policy and the validator give no mode on it. A `DPI` or `VGA` connector whose driver cannot be read and whose GPU is not on PCI gets the same caps, because it can be the DPI of a Pi. The table check also refuses a `vc4-drm` entry with no grid that can match such a kind. `kms-spike` refuses a `DPI-` connector on any card and every connector but `HDMI-A-` and `Composite-` on a `vc4` card.

**A wrong board.** The sync pins are GPIO 2 and 3 in every format (research 2.4). A user who picks the wrong board gets wrong colours or no colour, never a pixel signal on a sync line. The monitor answer still bounds the line rate. The one wrong pick that can harm a board is a mode 5 board on an RGB Dual, and 4.3 refuses it.

### 4.2 The custom choice: not in this release

`output = "custom"` is refused by `validate`, in the menu and in the file:

`neptron.toml, line 3: output = "custom" is not in this release. Allowed: auto, HDMI-A-1, Composite-1, vga666, pi2scart, rgb-pi, rgb-dual. The video output is auto.`

The Video output row has no Custom entry. A `[video.custom]` table stays in the file and is not read, so the user keeps the values for a later release. The parser of `[video.custom]` and the composite sync capability (video-output 2.3 and 4.2) are not built in T117. A task with release `later` holds them.

### 4.3 The HAT decides which boards are allowed

The RGB Dual has inputs and outputs of its own on header pins that other boards drive as colour (research 5.4): GPIO 10 is the 31 kHz switch, GPIO 18 and 19 are its sound inputs. A mode 5 board drives GPIO 10, 18 and 19 as colour outputs, against a closed switch and into the sound filter. So `validate` uses the HAT facts (section 7) for every board:

| `hat` | `rgb-dual` | `vga666`, `pi2scart`, `rgb-pi` |
| --- | --- | --- |
| `None`, `Other(..)` | Allowed, "untested" mark as 11.2 | Allowed |
| `RgbDual` | Allowed, mark "(found)" | Refused: `This Pi has a Recalbox RGB Dual. Choose RGB-Dual.` |
| `RgbDual2` | Refused: `This Pi has a Recalbox RGB Dual 2. NEPTRON does not support it yet.` | Refused with the same text |
| `Unreadable(..)` | Allowed, with no mark and no "not found" notice | Refused: `NEPTRON cannot read which board is fitted. Only RGB-Dual is allowed.` |

The refused menu entries are disabled with the same text as their help line. A file value that is refused gives the error line of video-output 2.5 with this text, and the output is `auto`. With `RgbDual2` and `auto`, the first run shows the Info notice `This Pi has a Recalbox RGB Dual 2. NEPTRON does not support it yet.`

`rgb-pi` on an RGB Dual uses the same pins, so it is not a fault of the wiring. It is refused all the same: one rule, and the RGB Dual entry has the right sound rule for the board.

Tier 1 tests: every row of the table for each model, by the menu and by the file.

## 5. The pixel clock of the Pi 3 and the Pi 4

### 5.1 The fact

The DPI pixel clock of a Pi 3 and 4 is a divider of one of a few parents, with 4 integer bits and 8 fractional bits (research 2.2). The kernel takes, for each parent, the divider `parent / clock` cut to 8 fractional bits and kept from 1.0 to 15.996, and keeps the parent whose result is nearest to the asked clock. The first parent in the list wins a tie.

- A whole divider gives an exact clock with no jitter.
- A fractional divider drops one parent pulse now and then, so the clock jitters by one parent period (VERIFIED: research 2.2, the BCM2835 document).
- On a Pi 3, a clock between 19.2 MHz and 31.26 MHz comes from no parent with a known rate. The kernel takes the nearest parent rate, which can put a line rate far outside the monitor range on the wire. Example: 25.175 MHz gives 19.2 MHz and a line rate of 24.0 kHz (COMPUTED, research 10.2). The DRM mode keeps the asked clock, so nothing reports the difference.

So the clock is a monitor-safety rule, not only a picture rule. The owner decided exact clocks only (decision 10).

### 5.2 The exact clock list

An exact clock is a clock that the kernel makes from a whole divider of a parent whose rate is known. The list has two parts:

- **List A, always.** `xosc` divided by a whole number N from 1 to 15, when the result is a whole number of kHz. `xosc` is the first PLL-free parent of the mux, so with an error of zero it wins over every later parent, whatever their rates (VERIFIED: research 2.2, the strict comparison). So list A needs no fact read at run time. Pi 3: 19 200, 9 600, 6 400, 4 800, 3 840, 3 200, 2 400, 1 920, 1 600, 1 280 kHz. Pi 4: 54 000, 27 000, 18 000, 13 500, 10 800, 9 000, 6 750, 6 000, 5 400, 4 500, 3 600 kHz (COMPUTED).
- **List B, only on a Pi 3 (decision 14).** A whole divider N of `plld_per`, asked as `parent / N` rounded down to a whole kHz, for N from 10 to 15. It is in the list only when the start has read the rate of every parent of the mux (5.4), the rate of `plld_per` is 500 MHz within `PLLD_RATE_TOLERANCE_HZ` = 1 000 Hz, and the replay of 5.3 gives `plld_per` with the whole divider N for that asked clock. With `plld_per` at 500 MHz: 33 333 kHz (N = 15), 35 714, 38 461, 41 666, 45 454, 50 000 kHz (N = 10) (COMPUTED, research 10.2). The rule of 5.5 takes the highest clock whose picture fits 1 920 pixels, so the Pi 3 at 31.47 kHz takes 50 000 kHz, and at 15 kHz 38 461 kHz for a console picture.

The data:

- The capability table gets two optional fields (append-only, `data/hardware/README.md`): `pclock_grid_source_hz` (the `xosc` rate) and `pclock_grid_divider_max` (15).

  | Entry | Match | `pclock_grid_source_hz` | `pclock_min_hz` | `pclock_max_hz` |
  | --- | --- | --- | --- | --- |
  | `pi_vc4_dpi` (kept for the Pi 3; the Zero 2 W matches it too and gets no board) | `brcm,bcm2835-vc4`, `DPI` | 19 200 000 | 1 280 000 | 50 000 000 |
  | `pi4_vc4_dpi` (new) | `brcm,bcm2711-vc5`, `DPI` | 54 000 000 | 3 600 000 | 54 000 000 |
  | `pi5_rp1_dpi` | unchanged | none | 1 000 000 (`rp1dpi_pipe_mode_valid`) | 165 000 000 (the conservative value of the table) |

  `pi_vc4_dpi` keeps its id, because an id is stable. Its `of_compatible` loses `brcm,bcm2711-vc5`, which moves to `pi4_vc4_dpi`. The Pi 3 maximum is 50 MHz so that list B fits in it; list A stops at 19.2 MHz.
- `GpuCaps` gets `pclock_grid: Option<PclockGrid>`. `PclockGrid` holds the closed, sorted list of exact clocks in kHz, at most `PCLOCK_GRID_LEN_MAX` = 24, in a fixed array, so that `GpuCaps` stays `Copy`. Its constructor refuses an empty list, a zero clock and a list that is too long. The start builds it from the table fields (list A) and, when 5.6 allows it, from the parent rates read (list B). It is `None` for every other output. This is a contract change of `neptron-types`, `neptron-platform`, `neptron-modeline` and `neptron-safety`, on its own branch with every caller fixed and an ADR (run rule 4). It is safety work: two reviews.

### 5.3 The replay

A pure function in `neptron-safety`, `dpi_clock_choice(parents, asked_hz) -> (parent index, divider)`, follows the kernel rules as research 2.2 states them in words: the divider is `parent x 4096 / asked`, rounded down, with the 4 low bits cleared, kept from 1.0 to 15.996; the parent with the smallest error wins, and the first one wins a tie; on a Pi 3 `pllc_per` is skipped unless it is the parent now; a parent with a rate of zero is skipped. It is written from this description and from the BCM2835 document, not as a copy of the kernel source, so no licence question comes with it. Its tests use the values of research 10.2 and 10.4 as fixed vectors, which a reviewer can check by hand.

The start uses the replay to build list B. A tier 1 test uses it to prove list A: every clock of list A gives `xosc` and a whole divider with any rates of the other parents, including a rate of the same value.

### 5.4 Reading the parent rates

The start reads, once, before the DPI card opens: `/sys/kernel/debug/clk/<name>/clk_rate` for each parent of the DPI clock of the model, and `/sys/kernel/debug/clk/dpi/clk_parent` (checklist line C6). The names are those of the pinned kernel:

- The cprman driver (`drivers/clk/bcm/clk-bcm2835.c`) lists the crystal as `xosc` in its parent arrays, and replaces that name with the `clock-output-names` of the first clock of the cprman node (`of_clk_parent_fill`). That clock is `clk_osc` of `bcm283x.dtsi`, with `clock-output-names = "osc"`: 19.2 MHz on a Pi 3, 54 MHz on a Pi 4 (`bcm2711.dtsi` sets the rate). So the crystal is `osc` in `debugfs`. The built trees `bcm2710-rpi-3-b.dtb` and `bcm2711-rpi-4-b.dtb` show the same.
- The PLLH clocks (`pllh`, `pllh_aux`) are registered for `SOC_BCM2835` only. A Pi 4 (BCM2711) has no `pllh_aux`, so its DPI clock has four parents with a rate: `osc`, `plla_per`, `pllc_per`, `plld_per`. A Pi 3 has five: these and `pllh_aux`.
- The kernel skips a `pllc` parent on a BCM2835 only, and only when the clock does not run from one now. A BCM2711 can take `pllc_per`.

The reads and the decision are separate; the decision is pure.

- A missing file, a value that does not parse, or a missing parent of the model makes the parent read fail. Then list B is empty, and list A stays.
- The start reads the crystal (`osc`) alone. When its rate is not the source rate of the grid of the table entry (19.2 MHz on a Pi 3, 54 MHz on a Pi 4), the DPI does not open: every clock of the grid would be wrong. A crystal read that fails refuses the DPI too (fail closed): every image mounts `debugfs` at boot (`S05neptron-mounts`), and `osc` is a registered clock on both SoCs. Each counts as "no DPI connector" (8.4). A Pi 5 has no grid, and its crystal is not read.
- `debugfs` needs `CONFIG_DEBUG_FS=y` and a mount. The image sets the option (8.2) and the launcher mounts `debugfs` read-only for the read. The frontend does not keep it open.
- The rates are read once per boot. `pllh_aux` follows the HDMI mode (research 10.2), so with list B the HDMI output is off while a board is chosen (it is already: decision 3), and the read-back of 5.8 checks each commit.
- **Can a rate change after the read?** (research 10.6) `xosc` is the crystal and never moves (CONFIRMED). The firmware moves PLLC with the core clock scaling and at the temperature and voltage limits (CONFIRMED, kernel `clk-bcm2835.c`), and NEPTRON never uses a `pllc` parent. No source says that the firmware changes PLLD after the start, the firmware clock driver names no PLLD clock, and the `dpi` clock cannot change its parent's rate (LIKELY stable). So list B can go stale only if PLLD moves, and the read-back of 5.8 detects it. The include of every board, on every model, also sets `core_freq_fixed=1` (8.1): it keeps the core clock, and so PLLC, at one rate, which takes away the parent that is known to move. `force_turbo=1` is not used: throttling still lowers the clocks with it.

### 5.5 The rule in the policy

The clock is fixed to the grid, but the count of active pixels and the split of the porches are free. So the picture keeps the width of the real console, and the picture settings work as on a PC. When the caps have a grid, the mode of a game is made in this order (`crates/neptron-modeline/src/policy/grid.rs`):

1. The policy asks Switchres for the mode of the game width (for a wide strategy, the first width of the system, so that every width shares one mode), at most the widest mode of the GPU. It keeps the active lines, the vertical sync and the line of that mode. An interlaced mode first takes the form of 8.5.
2. **The active time.** The console active time of the game where the console width applies (`docs/spec/console-line-width.md`), else the nominal picture time of the range: the line less the nominal front porch, sync and back porch.
3. **The clock.** The highest clock of the grid whose active pixels for that time (step 4) are at most the widest mode of the GPU (1 920). The clock follows the picture, not the line rate, so there is no step: a Pi 4 keeps 27 MHz on `arcade_15` at 15.25 kHz as at 15.73 kHz, and a 320 game never falls to 18 MHz.
4. **The lines, the total and the active pixels.** A progressive mode tries the lines of Switchres and up to 2 more or fewer (`VTOTAL_TRIES`); an interlaced mode keeps 525 or 625 lines. A line added or taken comes from the vertical blank: half of them, rounded toward zero, from the front porch, and the rest from the back porch, so the sync and the active lines keep their place in the frame to half a line and the picture stays centred. Each vertical porch of such a mode keeps its floor (90 % of its nominal time, as in the validator). For each number of lines the total is the one nearest the field rate of Switchres (the nearest even total for an interlaced mode), up to 4 steps away, with the line rate and the field rate inside the range. The pair of lines and total nearest the field rate of Switchres wins; on a tie, the lines of Switchres. One line moves the field rate by about 0.4 %, so the search finds rates between two totals. The active pixels are the active time at the clock, to the nearest pixel, at most what the line holds with each porch at 90 % of its nominal time and the sync of Switchres, and at most the widest mode of the GPU. Example: 47.68 µs is 915 pixels at 19.2 MHz and 1 287 pixels at 27 MHz.
5. **The porches.** The sync keeps its time in Switchres, and the centre of the picture keeps its place in the line. Each porch keeps at least 90 % of its nominal time; when the centre asks for less, the picture moves to keep the floor. A mode with no room for one active pixel, or with no total in the range, is dropped.
6. **The scale.** The game is scaled across into the active pixels as in a super-width mode (`HorizontalScale::Fixed`, the path of the fixed and dynamic super width), by a factor that need not be whole, with the sharp bilinear filter. Every horizontal strategy gives this mode on a grid: the strategies pick a width for a free clock, and the grid has none. Down, the scale is the one of every CRT: whole lines.
7. **The picture settings.** The position moves whole pixels between the front and the back porch. The width changes the active pixels. The clock, the total, the line rate and the field rate do not move, and the width never passes the widest mode of the GPU. Each step is one step of `h_step_ps`, rounded to whole pixels, and stops where a porch reaches its floor, with the same limits and reasons as on a PC (`docs/spec/picture-position.md`). The vertical position works as on every CRT.
8. **The refresh match** is 5 mHz plus half a step of the total on a grid output (below), not 5 mHz alone, because the total moves the rate in steps. The same value decides when the game runs at another speed (`Timing::speed_match_mhz`), so the speed alert shows only when the rate is more than half a step from the game. The timing line still shows the two rates from 5 mHz. The threshold is a default of the orchestrator (an open point).
   **At the edge of the line band.** The line band of the profile never moves. When the total nearest the game rate gives a line rate outside the band, the nearest total inside the band is the best the output can do. Its match is then 5 mHz plus one full step of the total, not half a step (`grid::edge_match_mhz`). The speed alert uses the same value. The largest speed error this allows is 5 mHz plus one step, that is 10^6 / htotal ppm for one pixel of total (two for interlace), plus 5 mHz (83 ppm at 60 Hz). At 15 kHz (COMPUTED, htotal 1 219 to 1 229 at 19 200 kHz, 1 715 to 1 728 at 27 000 kHz):

   **The worst silent speed error.** The speed alert shows only above the match, so the match is the largest speed error that the player is not told of: 5 mHz (83 ppm at 60 Hz) plus half a step inside the band, plus a full step at the edge. One step is 10^6 / htotal ppm for one pixel of total, two pixels for interlace (COMPUTED, from the totals of the table of main cases below):

   | Model, clock, class | Form | Inside the band | At the edge of the band |
   | --- | --- | --- | --- |
   | Pi 3, 19 200 kHz, 15 kHz (total 1 220 to 1 229) | progressive | 410 + 83 = 493 ppm | 820 + 83 = 903 ppm |
   | Pi 3, 19 200 kHz, 15 kHz | interlaced | 820 + 83 = 903 ppm | 1 641 + 83 = 1 724 ppm |
   | Pi 4, 27 000 kHz, 15 kHz (total 1 715 to 1 728) | progressive | 292 + 83 = 375 ppm | 583 + 83 = 666 ppm |
   | Pi 4, 27 000 kHz, 15 kHz | interlaced | 583 + 83 = 666 ppm | 1 166 + 83 = 1 249 ppm |
   | Pi 3, list A, 19 200 kHz, 31 kHz (total 609) | progressive | 821 + 83 = 904 ppm | 1 642 + 83 = 1 725 ppm |
   | Pi 3, list B, 50 000 kHz, 31 kHz (total 1 592) | progressive | 314 + 83 = 397 ppm | 628 + 83 = 711 ppm |
   | Pi 4, 54 000 kHz, 31 kHz (total 1 716) | progressive | 292 + 83 = 375 ppm | 583 + 83 = 666 ppm |

   There is no interlace at 31 kHz. These are bounds: the search over the lines (step 4) gives a smaller error in most cases, as the table of main cases shows. An interlaced frame that cannot reach the game rate (step 11) is not silent: the speed alert shows.

   Example: with the lines of Switchres alone, NES at 60.099 Hz on a Pi 3 with `generic_15` has its nearest total, 1 229, at 15.622 kHz, under the band, and 1 228 gives 60.135 Hz, inside one step. The search over the lines (step 4) now gives a nearer pair, so the edge rule is the fallback where no number of lines brings the nearest total inside the band. Little Robin (30 Hz) on `arcade_25` (24.960 kHz) on a Pi 3 takes 415 lines and a total of 771: 60.007 Hz, within half a step.
9. **The aim of an interlaced mode** is the field rate of Switchres. The form of 8.5 changes the number of lines and not the clock, so the rate of the form is not the aim.
10. **The sync** is never shorter than 90 % of its nominal time, as for a porch, also when the sync of Switchres at the pixel of the grid clock is shorter. The validator refuses a shorter sync.
11. **An interlaced frame that cannot reach the game rate.** The frame of 8.5 has 525 or 625 lines, and the line band of the range bounds its field rate: on `generic_15`, a 625-line frame gives 50.000 to 50.400 Hz. When the game rate is inside the field rates of the range, lies outside what the frame reaches (a PAL PlayStation game at 49.761 Hz), and the rate the frame reaches is at most 1 % away (`FRAME_RATE_CHANGE_MAX_PPM`, 10 000 ppm), the interlaced rung takes the rate the frame reaches (`grid::frame_cannot_reach`): 576i at 50.000 Hz on a Pi 4, 50.033 Hz on a Pi 3. Interlace beats a picture of half the lines with a wrong shape. The game runs at the rate of the mode, and the speed alert shows, on the same path as a 57.55 Hz game at 59.94 Hz. Outside these limits (a 30 Hz or a 75 Hz game, or a change above 1 %) the refresh check refuses the mode as on any output. The rule of 8.5 stays: 525 or 625 lines only.
12. **No frame of the pixel valve.** When interlace is on, Switchres makes an interlaced mode where the lines of the game need it. The pixel valve sends only the frames of 8.5, which have 525 or 625 lines and reach few field rates at 15 kHz and none at 25 or 31 kHz. When no mode of Switchres asked with interlace gives a grid mode that passes the checks of the rung, the policy asks Switchres again with interlace off, as on an output with no interlace, and takes the first progressive mode that passes (`Ask::on_grid`). An interlaced mode is offered only in a frame of 8.5 and only where the profile has interlaced lines; a game gets a progressive picture wherever the grid has one. An interlaced game that shows progressive this way has the soft reason `InterlaceFramesOnly`, and the quick menu says: "Soft picture: this video output cannot show this game in interlace." Examples: an Amiga 512i game on `arcade_25` (768 to 800 interlaced lines at 24.96 kHz, no frame of 8.5) shows progressive in every picture mode; a 384-line game at 57.524 Hz on `generic_15` (the 525-line frame reaches 59.5 to 60.0 Hz) fills progressive in `auto`. `pal` on a Pi 4 has no progressive grid mode, so the Screen type row does not offer it (5.11).

**What the player sees.** The picture of a console game has the width of the real console on the tube, as on a PC. The pixels across are finer than the game's (for example 915 or 1 287 for 320), and the sharp filter keeps each game pixel the same width to a fraction of a grid pixel. A game with no console timing fills the nominal picture of the range. The menu at 31 kHz on a Pi 3 with list A has about 480 pixels across, so its 640 pixels are scaled down; with list B it has 1 254. The position and width settings move the picture in steps of whole pixels, as on a PC.

Main cases (MEASURED: the output of `onto_grid` in the unit tests of `grid.rs`, with `generic_15` and `pc_31`, and the Switchres modes of those tests; the error is to the field rate of Switchres):

| Case | Model | Clock | Lines | Total | Active | Line rate | Field rate | Error |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 320x240 at 59.940 Hz, 47.68 µs | Pi 3 | 19 200 kHz | 261 | 1 227 | 915 px | 15.648 kHz | 59.954 Hz | +14 mHz |
| 320x240 at 59.940 Hz, 47.68 µs | Pi 3, list B | 38 461 kHz | 262 | 2 449 | 1 834 px | 15.705 kHz | 59.942 Hz | +2 mHz |
| 320x240 at 59.940 Hz, 47.68 µs | Pi 4 | 27 000 kHz | 261 | 1 726 | 1 287 px | 15.643 kHz | 59.935 Hz | -5 mHz |
| 256x224 at 60.098 Hz, 47.68 µs | Pi 3 | 19 200 kHz | 261 | 1 224 | 915 px | 15.686 kHz | 60.101 Hz | +3 mHz |
| 256x224 at 60.098 Hz, 47.68 µs | Pi 4 | 27 000 kHz | 260 | 1 728 | 1 287 px | 15.625 kHz | 60.096 Hz | -2 mHz |
| 640x480i at 59.940 Hz, 47.68 µs | Pi 3 | 19 200 kHz | 525 | 1 220 | 915 px | 15.738 kHz | 59.953 Hz | +13 mHz |
| 640x480i at 59.940 Hz, 47.68 µs | Pi 4 | 27 000 kHz | 525 | 1 716 | 1 287 px | 15.734 kHz | 59.940 Hz | 0 |
| 720x576i at 50 Hz, no timing | Pi 3 | 19 200 kHz | 625 | 1 228 | 947 px | 15.635 kHz | 50.033 Hz | +33 mHz |
| 720x576i at 50 Hz, no timing | Pi 4 | 27 000 kHz | 625 | 1 728 | 1 331 px | 15.625 kHz | 50.000 Hz | 0 |
| 640x480 menu, 15 kHz, no timing | Pi 3 | 19 200 kHz | 261 | 1 227 | 940 px | 15.648 kHz | 59.954 Hz | +14 mHz |
| 640x480 menu, 15 kHz, no timing | Pi 4 | 27 000 kHz | 261 | 1 726 | 1 322 px | 15.643 kHz | 59.935 Hz | -5 mHz |
| 640x480 menu, 31 kHz | Pi 3, list A | 19 200 kHz | 526 | 609 | 481 px | 31.527 kHz | 59.937 Hz | -3 mHz |
| 640x480 menu, 31 kHz | Pi 3, list B | 50 000 kHz | 524 | 1 592 | 1 254 px | 31.407 kHz | 59.937 Hz | -3 mHz |
| 640x480 menu, 31 kHz | Pi 4 | 54 000 kHz | 525 | 1 716 | 1 354 px | 31.469 kHz | 59.940 Hz | 0 |

The game rates of the policy goldens (`crates/neptron-modeline/tests/golden/policy_gpus.toml`, the rows `pi_vc4_dpi` and `pi4_vc4_dpi`) come from the same code with the rates of the systems. The goldens that the search over the lines changes are listed in the report of T117 and are stored only after the owner's side looks at them.

On a Pi 3 with list B, a 15 kHz mode takes a clock of list B (38 461 kHz for 47.68 µs), the highest whose picture fits 1 920 pixels. The grid has only exact clocks, so this is safe; it adds detail that a tube cannot show.

**The refresh rate moves in steps.** The clock is fixed, so the field rate is `clock / (htotal x vtotal)`, and `htotal` moves in whole pixels. One pixel of total is one step (COMPUTED, at 60 Hz):

| Model, clock, total | Step of the field rate |
| --- | --- |
| Pi 3, 6 400 kHz, 407 | 0.25 %, 0.15 Hz |
| Pi 3, 19 200 kHz, 1 220 | 0.082 %, 0.049 Hz |
| Pi 3, 19 200 kHz, 610 (31 kHz) | 0.16 %, 0.098 Hz |
| Pi 3, 50 000 kHz, 1 589 (31 kHz, list B) | 0.063 %, 0.038 Hz |
| Pi 4, 27 000 kHz, 1 716 | 0.058 %, 0.035 Hz |
| Pi 4, 54 000 kHz, 1 716 (31 kHz) | 0.058 %, 0.035 Hz |

The policy takes the pair of lines and total nearest to the native field rate of the game, so the error is at most half a step as long as the line rate stays inside the profile range, and at most one step where the band cuts off the nearest total (step 8). The frame pacing and the audio resampler take the real rate of the `ValidatedMode` (`clock x 1000 / (htotal x vtotal)`, in millihertz), never the native rate of the game. Tier 1 tests: for every system of `crates/neptron-modeline/tests/golden/systems.toml`, on each grid model, the real rate is within half a step of the native rate or inside the existing tolerance of the policy, and the rate that pacing and the resampler get is the real rate.

### 5.6 The Pi 3 at 31 kHz: option B

The owner chose option B (decision 14). Research 10 has the sources and the numbers. In short:

- 640x480 at 25.175 MHz **cannot** be made on a Pi 3 from a parent with a known rate. It comes out at 19.2 MHz, a line rate of 24.0 kHz (COMPUTED). Recalbox's own 640x480 mode at 25.452 MHz comes out at 31.26 MHz, 38.7 kHz (COMPUTED).
- An exact 31 kHz mode **can** be made on a Pi 3: 19.2 MHz from `xosc` (480 active pixels), or 50 MHz from a whole divider of `plld_per` (1 280 active pixels) when the start reads the rates.
- The firmware sets PLLD at each boot, and the kernel only reads it (research 10.2). Three independent sources give 500 MHz on a Pi 0 to 3: the kernel's view of the clocks on a real Pi 3, pigpio, which paces its PWM and PCM from PLLD on every model, and Recalbox's 31 kHz modes. No Raspberry Pi document states it, so the read is a guard, not the source of the value.

The rule:

1. The start reads the parent rates (5.4).
2. When the read gives every parent, `plld_per` is 500 MHz within `PLLD_RATE_TOLERANCE_HZ`, and the replay (5.3) gives `plld_per` with a whole divider for a clock of list B, that clock joins the grid.
3. Else the grid is list A only. The Pi 3 at 31 kHz then takes 19.2 MHz and about 480 active pixels (481 for the menu, 5.5): a 640 menu and every game are scaled across into them. The log names the reason (no `debugfs`, a missing parent, another rate, another parent in the replay). The UI shows no notice: the picture is still exact and inside the answer.
4. The read-back of 5.8 checks each commit, so a rate that changes after the start turns the signal off.

Option C (76.46 MHz like Recalbox) stays out: it is fractional, against decision 10.

### 5.7 The wall in the validator, and the fail-closed rule

- `neptron_safety::validate` refuses a mode on an output with a grid when its clock is not in `clocks_khz`, with a new rejection reason that names the clock and the nearest clocks of the list. So a bug in the policy, a hand-made mode or a tool that commits through the validator can never put an inexact clock on a Pi 3 or 4 DPI output.
- **Fail closed.** On a Pi 3 or 4 (`MachineFacts.model`), a board opens the DPI card only when the caps entry is `pi_vc4_dpi` or `pi4_vc4_dpi` and it has a grid. Else the start does not open DPI, treats it as "no DPI connector" (the loop guard gives HDMI), and shows `NEPTRON cannot use the RGB board on this Pi model. This start uses HDMI.` A test per model: Pi 3, Pi 4, a Pi 4 with the Pi 3 entry, an unknown Pi with a DPI connector.
- **Fail closed in the data (W3).** The capability table refuses a `vc4-drm` entry that can match a `DPI` connector and has no grid, with its own message when interlace is on. A `vc4-drm` GPU on a `DPI` connector that matches no entry gets `UNMATCHED_VC4_DPI_CAPS`: every limit is 0, so the validator refuses every mode. Any other output with no entry keeps the unknown-GPU caps. `kms-spike` refuses a DPI connector, and `kms_check` stops before its first commit on a driver that is not `vkms`: their own caps do not know the grid. `neptronctl selftest video` refuses a `DPI` connector (named, detected or opened), with a text that says why: the self-test does not run the start checks, so it does not drive a GPIO board.
- **The menu grid of a Pi 3.** The Screen type row and the other menu rows judge a mode with the grid of the table (list A). A board run of a Pi 3 can add list B (5.6). So the menu can grey a preset that the run could show. It is more restrictive, never less, and stays.

### 5.8 The read-back after each commit

After each mode set on a Pi 3 or 4 DPI connector, the app wrapper of the display (`ClockWatch`) reads `/sys/kernel/debug/clk/dpi/clk_rate` and `clk_parent` through `neptron_kms::read_dpi_clock`, and compares them with the replay of the committed clock. A mode set that returns a device error is read back too: the commit can reach the wire before the error. The backend counts the commits that reached the wire (`KmsDisplay::mode_commits`), so the wrapper tells the two cases apart:

- The commit reached the wire, then a later step failed: the clock must be the replay of the asked mode.
- No commit reached the wire (a property blob, a buffer, an interrupted call): the clock is what it was, so the kept clock is no fault either. The kept clock is the `dpi` clock of the start read (`clk_rate` and `clk_parent`), then the clock of each read that matched. After a commit whose read gave nothing, the kept clock is unknown, and such a failure is no fault and needs no read.

The start read takes an empty `clk_parent` as a clock with no parent now (an orphan): `current_parent_show` of `clk.c` prints the name only when the clock has a parent. That is no `pllc` parent, so a Pi 3 skips the `pllc` parents at the first commit. The replay of each commit skips the `pllc` parents by the rule of the kernel (`bcm2835_clock_determine_rate`): on a Pi 3 (`brcm,bcm2835-cprman`) a `pllc` parent is skipped unless the clock runs from a `pllc` parent before the commit, as the last read gave it; on a Pi 4 (`brcm,bcm2711-cprman`) no parent is skipped. The rate of `clk_rate` comes from the divider register, so it shows a wrong parent or a wrong divider; it does not measure the wire.

- A match: nothing.
- A mismatch: the app turns the CRTC off (no signal), logs the asked and the read values, and at once writes a record so the next start uses the output rule (HDMI). A crash, a hang or a kill of the run after the fault still leaves the record. The run ends with a restart that keeps the pads and shows the notice `NEPTRON turned the RGB board off: its signal timing was wrong. Until you restart, the video output is HDMI.`. When the turn-off fails, each later call of the run tries it again, a wait for a flip goes through to the backend so a queued flip can land first, and the end of the run tries again, before the backend restores the mode it found.
- A mismatch whose record in the run folder cannot be written: the app writes a second record to the state partition, `state/video/board-clock-fault`, as temp file, fsync, rename. It holds the boot id of `/proc/sys/kernel/random/boot_id`. The run then ends as for a written record.
- A mismatch whose two records cannot be written: a restart would open the board again, so the run ends with the power-off exit code, and the launcher asks init to turn the machine off. The output stays off until then.
- No `debugfs`: the read gives nothing, the app logs it once, and the validator wall of 5.7 stays the only wall.

The record is the file `board-clock-fault` in the run folder. The run folder is a RAM file system, so the next boot reads the parent rates again and tries the board again; nothing else removes the record.

The start reads both records. The record of the state partition counts only in the boot that wrote it:

| State record | Boot id of this boot | The start |
| --- | --- | --- |
| None | any | no fault |
| The boot id of this boot | read | refuses the board |
| The boot id of another boot | read | ignores the record; a later fault writes over it |
| Any record | cannot be read | refuses the board (fail closed) |
| Damaged: unreadable, larger than 4096 bytes, or no boot id on its first line | read | refuses the board, and writes a valid record of this boot in its place, so the next boot ignores it. When that write fails, the record stays damaged and the next start refuses the board again. |

When the power-off fails, the launcher starts the frontend again with `NEPTRON_POWER_FAILED=power-off`. A board start with that value refuses the `DPI` connector with the notice `The RGB board had a fault and the Pi could not turn off. The board stays off until you restart. This start uses HDMI.`, and tries to write both records again. The start cannot tell that power-off from a power-off that the player asked for in the menu: a failed menu power-off also refuses the board for that start, and the records it writes refuse the board for the rest of the boot.

A limit remains: a fault, both writes fail, the power-off fails, and the writes of the next start fail too. That start refuses the board, but the start after it finds no record and no failed power-off, and opens the board again. The machine then has no writable run folder, no writable state partition and no working power-off, and NEPTRON has no further place to keep the fact. After a fault the output stays off: every later mode, frame and render of the run is refused, and the run ends with the relaunch. The fault decides the end, whatever the run asked for (quit, reboot, power off).

The read is file I/O on the frame thread, an exception to the rule of the code standards. Its bound: two files of at most 65 bytes each, read only after a mode set, which blocks on its commit already and never comes in a steady frame. The write of the records at a fault is the same exception: at most two small files, once per run.

The read-back is a detector for a fault that the replay should exclude (a parent rate that changed after the start). The wall is the list.

### 5.9 The panel timing of the include

The panel timing is the one mode that the `DPI` connector lists. NEPTRON never commits it, and no other program of the image opens the card (video-output 4.2). So the clock rule of 5.7 does not apply to it: it is never on the wire under NEPTRON. It must still be safe for the monitor answer, and it is exact on every model:

| Monitor answer | Panel timing | Line rate, field rate (COMPUTED) | Fits |
| --- | --- | --- | --- |
| `15khz`, `15-31khz` | 320x240p, 6 400 kHz; h 320 332 360 407; v 240 243 246 262; negative syncs | 15.725 kHz, 60.02 Hz | `generic_15`, `arcade_15_31` |
| `31khz` | 480x480p, 19 200 kHz; h 480 492 540 610; v 480 490 493 525; negative syncs | 31.475 kHz, 59.95 Hz | `pc_31_120` |

Each porch and each sync pulse is at least 90 % of the nominal time of the profile, the minimum of the validator (`crates/neptron-safety/src/tolerance.rs`), and each sync pulse is at most 150 % (COMPUTED: at 6 400 kHz, 1.875 µs, 4.375 µs and 7.344 µs against 2.0, 4.7 and 8.0 µs; at 19 200 kHz, 0.625 µs, 2.5 µs and 3.646 µs against 0.671, 2.683 and 3.353 µs; three lines of 31.77 µs of vertical sync against 101 µs).

6 400 kHz is 19.2 MHz / 3 on a Pi 3 and 54 MHz / 8.4375 on a Pi 4; 19 200 kHz is 54 MHz / 2.8125 on a Pi 4. These Pi 4 dividers have fractions that fit 8 bits exactly, so the mean rate is exact (COMPUTED). The Pi 5 PLL makes both.

**A DPI connector never gets a flat panel profile.** The connector lists the panel timing as its preferred mode, as a panel does. The monitor profile of a `DPI` connector comes only from the monitor answer (video-output 4.3), never from the connector's mode list and never from the panel rule of `neptron-platform`. Tier 1 test: a `DPI` connector with the panel timing as its only mode gets the preset of the answer, on each model, and never a flat panel profile.

Tier 1 tests: each panel timing through `neptron_safety::validate` against the default preset of its answer, and its mean rate on each model through the replay.

### 5.10 The Pi 5

The RP1 sets its video PLL for each mode (research 3.2), so it has no grid. `pclock_min_hz` becomes 1 000 000 (the driver's limit). The driver logs the obtained rate; checklist line C6 reads it.

The DPI and the composite output of the RP1 share the video PLL, and they cannot run together (research 3.2). So on a Pi 5 a board opens the DPI card only when no card of the driver `drm-rp1-vec` exists. If one exists, the include did not apply (`dtparam=composite=off` is in it), and the start treats it as "no DPI connector". Tier 1 test with fixture card lists.

### 5.11 One-rate presets on a grid

`ntsc` and `pal` have one line rate and one field rate. The validator takes a line rate from one field rate under `h_min_mhz` up to `h_max_mhz`, and the field rate exactly. On a grid few clocks and totals fall in that band. `grid_has_progressive_mode` (`policy/grid.rs`) tells whether a grid clock, a whole total and a whole number of lines give a progressive mode with a line rate and a field rate inside a range of the profile. A frame of the pixel valve does not count. The policy puts a progressive game in such a frame only on the interlaced rung, for a game taller than the progressive lines of the profile (a turned game in `fit` gets 576i on `pal`). A game that fits those lines gets no picture there. So a preset whose only mode is that frame is not offered, with interlace on or off. The Screen type row and the offer test use this one function. On an output with a grid, the Screen type row greys a preset for which it is false, with the reason `Not possible on this video output` (the wording of `docs/spec/setting-names.md`: short, what the player sees). An output with no grid offers every preset. Tier 1 tests: the function per preset and model, the row on a Pi 3 and on a Pi 4 with interlace, and the offer test on each model and list, in which every offered preset gives a picture for every source.

The result (COMPUTED by the rule of the code over every clock of each grid):

| Preset | Model | Progressive (240p, 288p) | Interlaced, with the patch | Offered (interlace on or off) |
| --- | --- | --- | --- | --- |
| `ntsc` (15 734 260 mHz) | Pi 3, list A | None | None | No |
| `ntsc` | Pi 3, list A and B | None | None | No |
| `ntsc` | Pi 4 | None | None | No |
| `pal` (15 625 000 mHz) | Pi 3, list A | None | None | No |
| `pal` | Pi 3, list A and B | None | 576i at 50 000 kHz, total 3 200 | No |
| `pal` | Pi 4 | None | 576i at 27 000 kHz, total 1 728 (and 54 000, 18 000, 13 500, 9 000, 6 750, 6 000, 4 500 kHz) | No |

**The NTSC line rate of the preset is cut, not rounded.** The standard line rate is 4.5 MHz / 286 = 15 734.265 734 Hz, which is 15 734 266 mHz to the nearest millihertz. The preset holds 15 734 260 mHz. 27 MHz / 1 716 is 15 734 266 mHz, 6 mHz above `h_max_mhz`, so the Pi 4 480i of 8.5 is refused on `ntsc`. With `h_min_mhz` and `h_max_mhz` at 15 734 266, `ntsc` gets 480i on a Pi 4 with the patch (27 000 kHz at 1 716, also 54 000, 18 000, 13 500, 9 000 and 4 500 kHz), and still no 240p on any model and nothing on a Pi 3. This spec does not change the preset; it is question Q5 for the owner (section 15).

So no model offers `ntsc` or `pal` on a board, with interlace on or off. 576i on a `pal` screen type (a Pi 4, and a Pi 3 with list B, with interlace on) is a question for the owner (Q5, OP-162): it would show every progressive game in the 625-line frame. A user with a TV on a board takes `generic_15`, which every model offers.

## 6. The mode path and its walls

The path is the one of every output: `Applied` gives the caps and the bound, the policy makes a mode, `neptron_safety::validate` makes the `ValidatedMode`, and the KMS backend commits it with no flag of its own (video-output 4.2). Before it, the start checks the board (4.3), the live tree (8.4), the caps entry (5.7) and the Pi 5 composite card (5.10). The walls of a mode, in order:

1. **The monitor class.** `monitor` bounds the preset (video-output 4.3). A 31 kHz answer never gets a 15 kHz mode, and the reverse. The Screen type row lists only the presets inside the class.
2. **The exact clock.** Section 5, in the policy and in the validator.
3. **Interlace.** On a Pi 3 and 4, `pi_vc4_dpi` and `pi4_vc4_dpi` have `interlace = false` with the quirk `interlace_needs_kernel_patch` in W3. The commit of W2 that adds the patch to the image also sets `interlace = true` and takes the quirk away, so the data never says interlace is on in an image that has no patch. The validator takes an interlaced mode there only in the form that the pixel valve sends as a true 2:1 interlace (8.5), and only where the profile has an interlaced range. `Applied.interlace` is true for each board on these models, unless the setting `interlace = false` (8.5). On a Pi 5, `pi5_rp1_dpi` changes to `interlace = false` with the quirk `interlace_unproven`, and the kernel also refuses it, because `CONFIG_RP1_PIO` is not set (8.2).
4. **Composite sync.** Not in this release. The DPI connector keeps the separate syncs of the profile.

Tier 1 tests: each wall alone, with the other walls open; each board with each answer and each model; the panel timings; the negative syncs of every preset of the 15 kHz class (4.1).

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
| `Unreadable(why)` | A `product` or a `uuid` is there and cannot be read, and the property that was read does not give `RgbDual2` or `RgbDual` by the rows above. `why` holds the path and the error, for the log. The HAT can be an RGB Dual, so 4.3 allows only the RGB Dual |

Reasons: Recalbox finds the board by the product string, the firmware map uses the UUID, and the HAT rule says that a UUID is unique per board (research 4). Either fact is enough.

**Unverified strings.** Neither product string was read from a real EEPROM. "Recalbox RGB Dual" is the pattern of the Recalbox script (research 4). "Recalbox RGB Dual 2" is UNVERIFIED: it is the name of the product, and Recalbox tells the two boards apart by their drivers, not by the string. So the rule checks the longer name first, and checklist lines D5 and D6 record both strings. If the RGB Dual 2 string is different and does not start with "Recalbox RGB Dual", the RGB Dual 2 gives `Other` and the boards are not refused for it: a fault that D6 must find before the RGB Dual 2 row of 4.3 counts as proven.

A wrong detection is not a mode fault: `found` only sets the mark, the notice and the refusals of 4.3, and `auto` never drives a board (video-output 1.4, rule 1).

### 7.3 The RGB Dual 2

The RGB Dual 2 needs GPIO 0, 1 and 26 and an I2S codec (research 5.5). Driven as an RGB Dual it would not work. So every board is refused with it (4.3). This replaces the default of OP-138 (owner question Q3).

### 7.4 `dtoverlay=` and the EEPROM

`config.txt` keeps `dtoverlay=` as its first directive line (video-output 3.2), so the firmware loads no HAT overlay. Two facts need the bench: that `/hat` is still filled (checklist C3), and that the GPIO map atom of the EEPROM sets no pin to an output (checklist D4, research 4).

## 8. The boot path

### 8.1 The include

Unchanged from video-output 3.2 to 3.9. The include of a board, for example a VGA666 at 15 kHz (the same text on every model):

```text
# Written by NEPTRON from [video] in neptron.toml at each change.
# Do not edit: NEPTRON writes it again at the next start.
# output = "vga666", monitor = "15khz"
dtparam=composite=off
core_freq_fixed=1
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

The timing lines follow 5.9. `core_freq_fixed=1` keeps the core clock and PLLC at one rate (5.4, research 10.6); a Pi 5 ignores it for the DPI, whose clock is the RP1 PLL. The other forms differ in the format line (`dtparam=rgb666-padhi` for mode 6), the timing of the answer, the pin parameter, and the sound line of section 9. Only a Pi 3 and a Pi 4 get a sound line: a board on a Pi 5 gives no sound (9), so its include has no `audremap` line. The development image adds `enable_uart=0` (video-output 3.5). No form sets the overlay parameter `interlaced`.

**`neptron-dpi-pins`.** Source `os/board/rpi/overlays/neptron-dpi-pins-overlay.dts`, built with the `dtc` of Buildroot's `host-dtc` in `post-image.sh`, with `-@` so that its labels resolve. One fragment sets `pinctrl-0` of the `dpi` node. One parameter for each `gpio2` group: `rgb666-gpio2`, `rgb666-padhi-gpio2`, `rgb565-gpio2`, `rgb565-padhi-gpio2`. The labels exist on the Pi 3, 4 and 5 (research 2.4, 3.1). Its licence is GPL-2.0, as the kernel overlays it targets, with an SPDX line in the source and a line in `os/board/rpi/LICENCES.txt`.

**The boot partition.** `post-image.sh` copies `vc4-kms-dpi-generic.dtbo`, `audremap.dtbo` and `neptron-dpi-pins.dtbo` to `overlays/`, and `BR2_LINUX_KERNEL_INTREE_DTSO_NAMES` gets `overlays/vc4-kms-dpi-generic` and `overlays/audremap`.

### 8.2 The kernel options

| Option | Value | Reason |
| --- | --- | --- |
| `CONFIG_DRM_PANEL_SIMPLE` | `y` | The `panel-dpi` panel of the overlay; built in, so the DPI connector exists before the frontend starts |
| `CONFIG_DRM_RP1_DPI` | `y` | The Pi 5 DPI; built in for the same reason |
| `CONFIG_RP1_PIO` | not set | With it unreachable, `rp1dpi_pipe_mode_valid` refuses every interlaced mode (VERIFIED: research 3.3). A second wall on the Pi 5, under the validator |
| `CONFIG_DEBUG_FS` | `y` | The parent rate read of 5.4, the read-back of 5.8 and the diagnostics of 12.3 |

`check-kernel-config.sh` requires the three `y` values and fails when `CONFIG_RP1_PIO` is `y` or `m` (the pinned `bcm2711_defconfig` has `CONFIG_RP1_PIO=m`, VERIFIED). The image check also fails when `cmdline.txt` holds `force_csync` or `default_bus_fmt`, the two module parameters of the RP1 DPI driver (VERIFIED: `rp1_dpi.c` lines 63 and 72 to 73).

### 8.3 The image check of the includes

`fdtoverlay` applies an overlay but not its parameters (`__overrides__`). The include sets every timing and the format by parameters, so an `fdtoverlay` check would test the overlay defaults, not the include. So the check uses `dtmerge` from `raspberrypi/utils` (BSD-3-Clause), the tool that applies overlays with their parameters the way the firmware does (LIKELY: the firmware is closed, `dtmerge` is the published reference).

- `dtmerge` comes as a Buildroot host package. It is a new external dependency, in its own `build(deps)` commit with the reason and the licence line, and in the task report.
- `check-device-trees.sh`: each include fixture, applied line by line with `dtmerge` to each base tree (Pi 3, Pi 4, Pi 5), in the release order and the development order. Then `fdtget` checks the panel timing, `bus-format`, the pin group, that `pinctrl-0` names no group with GPIO 0 or 1, that `pinctrl-names` is the one string `default` with no `pinctrl-1` or later (the rule of 8.4 item 2), that the timing node has no `interlaced`, `rp1_vec` disabled on a Pi 5, fragment 11 disabled on a Pi 3, and the root `compatible` (video-output 3.4).
- The merged trees are written as files of the image build. The fixture trees of 8.4 are made from them.
- The fallback, if the owner refuses a new host dependency: an extension of the shell script that applies the `__overrides__` of the two overlays it uses, with its own tests against the overlay sources. This is more code to trust, so it is not the recommendation.

### 8.4 The live tree check

Before the DPI card opens, the start reads `/proc/device-tree` and checks, by a pure function on a tree view:

1. The DPI node (compatible `brcm,bcm2835-dpi` on a Pi 3 and 4, `raspberrypi,rp1dpi` on a Pi 5) has `status = "okay"`.
2. It has one pin state: `pinctrl-names` is exactly the one string `default`, and the node has no `pinctrl-1` or later (a second state lets the kernel select other pins). Its `pinctrl-0` holds one phandle, and exactly one node has that `phandle` or `linux,phandle`. That pin group has the form of the DPI groups of the kernel: no child node, and only the properties of that form. On a Pi 3 and 4 (`bcm270x.dtsi`): `brcm,pins` and `brcm,function`, which is 6 (`BCM2835_FSEL_ALT2`) in one cell or in one cell per pin. On a Pi 5 (the RP1 tree): `pins`, `function = "dpi"` and `bias-disable`. Both take `phandle`, `linux,phandle` and `name`. Any other property, such as another mux or pull setting, is a mismatch. The pins are the pin set of the board's group, with no GPIO 0 and no GPIO 1.
3. The panel node (compatible `panel-dpi`) has the `bus-format` of the board, and the endpoint of the DPI node (`port/endpoint`, `remote-endpoint`) leads to the endpoint of that panel (`vc4-kms-dpi.dtsi`).
4. The panel timing node has the cells of the timing of the monitor answer (`clock-frequency`, `hactive`, `hfront-porch`, `hsync-len`, `hback-porch`, `vactive`, `vfront-porch`, `vsync-len`, `vback-porch`), both syncs active low (`hsync-active` and `vsync-active` 0, the polarity of the mode that the app commits), and no `interlaced` property. The patch changes the driver, not the tree: with the patch the tree is the same, and the panel timing stays progressive (5.9). An `interlaced` property means the include is not NEPTRON's, so it is a mismatch.

A mismatch counts as "no DPI connector": the loop guard takes the output rule and shows `The video output did not change. This start uses HDMI.` (video-output 3.7). The log names the property and the two values. Tier 1 tests on fixture trees made from the merged trees of 8.3: each board on each model passes; a `gpio0` group, a wrong format, an `interlaced` flag, a disabled node, and a missing node each fail with their reason.

The tree that the start reads is the tree of the boot: nothing in the image applies an overlay at run time. The overlays are lines of `config.txt` that the firmware applies (8.1), no init script or app uses `configfs` or `/sys/kernel/config`, and the image has no target `dtoverlay` tool. So the image needs no `CONFIG_OF_CONFIGFS`. The rule: the image turns `CONFIG_OF_CONFIGFS` off, and `check-kernel-config.sh` fails when it is on. With it on, a process with root could change the tree after this check.

### 8.5 Interlace on the Pi 3 and the Pi 4

The owner chose option C (decision 13): the patch is in the image, and interlace is on now on a Pi 3 and a Pi 4, for each board, marked untested per board and model. Research 11 has what others do. The other options (A: patch, interlace off; B: no patch; D: the Pi 5 PIO path) are not built.

**The patch.** `os/board/rpi/patches/linux/0001-drm-vc4-dpi-accept-interlaced-modes.patch` deletes the interlace refusal of `vc4_dpi_encoder_mode_valid` (research 2.3). NEPTRON writes it from the kernel source; it copies no Recalbox file. Licence GPL-2.0-only, the licence of `vc4_dpi.c`. `check-kernel-patches.sh` changes from "no patch" to "exactly this patch, with its SHA-256 in `linux.hash`" (W2).

**The modes offered.** An interlaced mode reaches the pins of a Pi 3 or 4 only when all of these hold. The policy makes only such modes; the validator refuses any other (the wall below).

1. The output has a grid (`pi_vc4_dpi` or `pi4_vc4_dpi`), and `Applied.interlace` is true.
2. The line rate is in the 15 kHz class (`CRT_15KHZ_CLASS_MAX_LINE_RATE_MHZ`).
3. The frame has 525 lines (the 480i family) or 625 lines (the 576i family): the two totals of the broadcast standards that a 15 kHz set takes. A frame of 525 lines has at most 480 active lines, one of 625 at most 576.
4. The active lines are inside the interlaced range of the profile (`interlaced_lines_min` to `interlaced_lines_max`). A profile with no interlaced range gets no interlaced mode (the validator does this already: `InterlaceLimit::Profile`). So the monitor answer decides: `generic_15` and the other presets of the class declare 448 to 576 interlaced lines; no 31 kHz preset gets an interlaced mode on a grid.
5. The clock is a grid clock, with the policy rule of 5.5, as for a progressive mode. No new clock list is needed (COMPUTED):

| Model | Frame | Clock | Total | Line rate | Field rate |
| --- | --- | --- | --- | --- | --- |
| Pi 3 | 525 | 19 200 kHz | 1 220 | 15.738 kHz | 59.953 Hz |
| Pi 3 | 625 | 19 200 kHz | 1 228 | 15.635 kHz | 50.033 Hz |
| Pi 4 | 525 | 27 000 kHz | 1 716 | 15.734 kHz | 59.940 Hz |
| Pi 4 | 625 | 27 000 kHz | 1 728 | 15.625 kHz | 50.000 Hz |

The field rate moves in steps of the total, as in 5.5. A game at another rate gets the nearest even total.

**The interlace form in the policy.** After Switchres, for an interlaced mode on a grid, the policy sets the frame to 525 lines when the field rate is 55 Hz or more, else to 625 lines, and adds the lines to or takes them from the vertical back porch. It moves `vsync_start` up to the even line above, and at least 2 lines (one line per field) after the active lines. The sync keeps the length of the mode of Switchres, rounded up to an even number of lines, so each field keeps at least the sync of the mode: a sync of 5 lines becomes 6, never 4. Then the clock and the even total of 5.5. A mode that cannot take this form (an odd number of active lines, more active lines than the frame allows, a sync that leaves less than 2 lines of back porch) is dropped, and the ladder goes on to its next rung. Examples: v 480 489 495 525 becomes 480 490 496 525; v 576 581 586 625 becomes 576 582 588 625.

**What the pixel valve sends** (VERIFIED in the source; the timing is COMPUTED from it):

- A mode from user space is converted with `drm_mode_set_crtcinfo(..., CRTC_INTERLACE_HALVE_V)`, which halves `vdisplay`, `vsync_start`, `vsync_end` and `vtotal` by integer division (kernel `drivers/gpu/drm/drm_modes.c`, lines 1364 to 1370 and 2698).
- `vc4_crtc_config_pv` takes the field values from these halves: front porch `vsync_start/2 - vdisplay/2`, sync `vsync_end/2 - vsync_start/2`, back porch `vtotal/2 - vsync_end/2`. For the DPI (not the VEC), the even field gets this back porch, the odd field one line more, and the vertical sync of the odd field starts `htotal/2` pixels late (research K2, lines 400 to 441).
- Example: v 480 488 494 525 gives, per field, 240 active lines, a front porch of 4, a sync of 3 and a back porch of 15 (even field) or 16 (odd field). The even field is 262 lines and the odd field 263, and from the leading edge of one vertical sync to the next there are 262.5 lines each way. That is a true 2:1 interlace of 525 lines.
- This holds only when the halving is exact and the half line is whole. So the wall requires: `htotal` even, `vtotal` odd, and `vactive`, `vsync_start` and `vsync_end` even. With an even `vtotal` the valve sends `2 x (vtotal / 2) + 1` lines, one more than the mode says, and the real rates differ from the rates that the validator checked. With an odd `vsync_start` a porch moves by half a line from what the mode says.

**The field order, with the proof.**

- A tube places each line by its time after the leading edge of the vertical sync. It has no notion of a first or a second field.
- In the even field the vertical sync starts on a line edge, and the first active line starts sync + back porch = 3 + 15 = 18 lines after it. In the odd field the sync starts half a line late, and the first active line starts 3 + 16 = 19 lines after the start of the sync line, so 18.5 lines after the edge. So each line of the odd field is drawn half a line below the same line of the even field. The difference is the one back porch line less the half line of delay, so it is the same for every mode that passes the wall, 525 or 625 lines (COMPUTED).
- The scaler (HVS) sends the frame buffer lines 0, 2, 4, ... in one field and 1, 3, 5, ... in the other. The same pixel valve code drives the interlaced HDMI modes (the HDMI encoder takes the same branch, K2), and the field 1 of CEA-861 1080i has the same shape as the even field: sync on a line edge, its lines on top. So the even field gets lines 0, 2, 4 (LIKELY: 1080i over HDMI shows correctly on a Pi 4 under KMS, REPORTED by use; no source states the scaler rule).
- Result: on a tube, buffer line 0 is the top line, and the lines are in order. **No correction is needed, and the first version applies none.**
- What differs from NTSC is only the time order: NTSC sends the lower field first, the pixel valve the upper one (research 11.1). A still picture and the place of each line do not change. NEPTRON shows a whole frame in both fields, so the time order has no effect on the picture of a frame.
- The correction named in research 11.3, a one-line shift of the plane, is wrong: the arithmetic shows that a shift moves both fields together and cannot undo a swap of the two lines of a pair. The research file is corrected. If the bench (I1) shows the pairs swapped, the only cause left is the scaler rule above, and the fix is to draw the two lines of each pair in the other order in the frame buffer. That is a code change with its own review, not a setting.
- A device between the Pi and the tube that names the fields by the standard (a scaler, a line doubler, a flat TV with a digital comb filter) can take the even field as the lower one on a 525-line signal and swap the pairs. That is a picture fault, not a monitor-safety fault. Checklist I3 records it.

**The walls.**

1. The capability table: `interlace = true` on `pi_vc4_dpi` and `pi4_vc4_dpi` only, from W2 (`interlace = false` with `interlace_needs_kernel_patch` before it); `pi5_rp1_dpi` has `interlace = false` with `interlace_unproven`, and the kernel refuses it there too (8.2).
2. The validator, new rule for an output with a grid (`Rejection::PixelValveInterlace`, which names the broken rule and the value): an interlaced mode must be in the 15 kHz class, have a `vtotal` of 525 or 625, at most 480 or 576 active lines for that total, an even `htotal`, an odd `vtotal`, and even `vactive`, `vsync_start` and `vsync_end`. The clock rule of 5.7 and the profile rules apply as for every mode.
3. The profile: an interlaced range must exist and hold the active lines (existing rule).
4. The live tree check of 8.4 is unchanged: the patch changes the driver, not the tree.
5. The image: `check-kernel-patches.sh` requires the patch and its hash, so every NEPTRON image has it. A kernel with no patch refuses the interlaced mode in its atomic check, and the KMS backend reports a refused commit (LIKELY; W7 adds a test with the fake backend).

**The way back for a user with a wrong interlaced picture.**

- The menu and the boot prompt stay progressive: an interlaced mode is only the `Interlaced` rung of the ladder, for a game with more lines than the progressive range of the profile. So a user who sees a wrong picture in a game can still use the menu (LIKELY; W5 adds a test that the menu mode on each board is progressive).
- **The setting.** `[video]` gets `interlace = true | false`, default `true`. The Output page shows a row "Interlace" (On, Off) when a board is chosen on a Pi 3 or 4. Off sets `Applied.interlace` to false, so the policy makes no interlaced mode and a 480-line game gets a progressive mode (480 lines fitted into 240). No restart: it is a policy input. It is a schema entry, and the crawler finds it. A file value that is not a boolean gives the error line of video-output 2.5, and the value is `true`.
- **The data line.** The board presets of 4.1 hold, per board, the list of models on which the board offers interlace (`interlace_models`). In this release it is the Pi 3 and the Pi 4 for each board. A release can take one pair (board, model) out with a one-line change, with no other code change.
- **The hold.** The power-on hold brings the output back to `auto`, as for every board fault.

NEPTRON does not carry the Recalbox clock patch: it rounds every divider up and turns each exact clock into a fractional one (research 10.4).

## 9. Sound

As video-output 6, with these changes:

- **The RGB Dual at 31 kHz.** The VGA plug of the board carries no sound, and Recalbox moves the sound to the jack when the 31 kHz switch is on (research 5.4). So `rgb-dual` with `31khz` writes no `audremap` line, and the sound stays on the jack (LIKELY; checklist D3).
- **The switches of the RGB Dual.** NEPTRON does not read them (OP-136). They are inputs of the Pi (research 5.4), so their position changes nothing in NEPTRON: the monitor answer decides the modes and the sound. The confirm of each RGB Dual entry says the position of the 31 kHz switch for its answer (11.3).
- **The jack with `audremap` on a Pi 4.** `enable_jack` does nothing on the BCM2711 (research 2.5), so with RGB-Pi or the RGB Dual at 15 kHz the jack of a Pi 4 is silent. The include does not set `enable_jack` on any model, so the behaviour is the same on a Pi 3 and a Pi 4.
- **`audremap` is one line.** `dtoverlay=audremap,pins_18_19` is one line of the include, so the firmware applies it whole or not at all.
- **The Pi 5.** No board gives sound (research 3.4). `audio.output = "auto"` takes a USB device, else the notice of S09 Q6.

## 10. Failure and recovery

Every row ends in a picture on HDMI or composite, or in a state that the power-on hold brings back (video-output 5). No row needs a file edited by hand.

| Failure | What happens | Way back |
| --- | --- | --- |
| An overlay file is missing or does not apply | No `DPI` connector, or a live tree mismatch (8.4). The loop guard takes the output rule and shows `The video output did not change. This start uses HDMI.` (video-output 3.7) | Automatic |
| The include does not reach the overlay (a firmware that ignores it) | Same as above | Automatic |
| The include is cut or damaged (a power cut, a bad sector) | The firmware applies the lines it can read and skips the others. A missing pin or format line gives a live tree mismatch; a missing `dtoverlay=vc4-kms-dpi-generic` gives no `DPI` connector; a missing `include` file gives no board at all. In each case HDMI, and the next start writes the include again | Automatic, at most one more restart |
| The include never matches after a write | The restart counter allows one restart, then the safe rule with a notice (video-output 3.7) | Automatic |
| A HAT overlay loads (a user removed `dtoverlay=` from `config.txt`) | On an RGB Dual the firmware loads the overlay `recalboxrgbdual` from its map (research 4), which sets the `dpi` node for a driver that the image does not have. The live tree check sees a pin group or format that is not the board's, and HDMI follows | Automatic. The image check of `config.txt` and the boot check keep `dtoverlay=` first |
| An unknown Pi model, or a known model with no caps entry | The board is not offered (video-output 1.4, rule 3). An include from another machine (a moved card) gives a DPI connector, but the caps rule of 5.7 does not open it: HDMI with the notice of 5.7 | Automatic |
| A board is chosen but none is fitted | `DPI-1` is connected (no detection), NEPTRON drives the pins, HDMI is off | The power-on hold |
| The wrong board is chosen | Wrong colours, valid sync (4.1); a mode 5 board on an RGB Dual is refused (4.3) | The menu on the board's own picture, or the hold |
| A wrong monitor answer | The monitor gets the class of the answer | The hold. The VGA666 and the RGB Dual ask with no default, and the confirm names the answer |
| `vc4` does not bind (a missing panel driver) | No card on a Pi 3 or 4. The launcher starts the frontend with no card, and the first run listens for the hold (video-output 5.3) | The hold |
| The clock read-back does not match | No signal, a record, a restart on HDMI with the notice of 5.8 | Automatic |
| A composite card on a Pi 5 with a board | DPI not opened (5.10), HDMI | Automatic |
| A power cut during a write | One of the states of video-output 3.7; at worst one more restart | Automatic |
| The rename on FAT is not atomic | FAT has no atomic rename: a cut during the rename can leave the old file, the new file, or both names (one as a lost chain that `fsck` repairs). The firmware reads only the name `neptron-output.txt`; the temp file has another name and no `include` names it. So the firmware reads the old complete text or the new complete text. The rare damaged case is the "cut or damaged" row above | Automatic |
| An RGB Dual 2 is fitted | Every board refused; `auto` gives HDMI with a notice | Not needed |
| A board include with an RGB Dual fitted (a card moved from a VGA666 machine, or a board that was swapped) | The firmware applies the include, and the kernel sets the pins of `pinctrl-0` (GPIO 0 to 21) to the DPI function when the `vc4` DPI device binds: `really_probe` in `drivers/base/dd.c` calls `pinctrl_bind_pins` before the probe of the driver, and `pinctrl_bind_pins` selects the `default` state (`drivers/base/pinctrl.c`). Nothing selects another state until the machine restarts, so from the probe to the restart GPIO 10, 18 and 19 of the RGB Dual are driven as outputs. The start refuses the board (4.3), writes the `auto` include and restarts. When the start makes no restart (the restart counter is spent or damaged, or the launcher carries out no reboot) and the include on disk drives pins that the applied choice does not drive, the start still writes the `auto` include, with no restart and no change of the counter. `auto` drives no pin and no restart follows, so no loop. The run takes the output rule with the notice of video-output 3.7 and the sentence `The RGB board pins turn off at the next restart.`, and does not open the DPI. The pins stay in the DPI function for that boot only. When the write of `auto` fails, the notice has no such sentence, and the pins are driven at each boot until a write succeeds | Automatic. The power-on hold if the restart fails each time |
| An interlaced game shows a wrong picture (lines out of order, a jump) on a Pi 3 or 4 | Only games with more lines than the progressive range get an interlaced mode; the menu stays progressive (8.5) | The row Interlace set to Off, or `interlace = false` in `[video]`; the hold as the last step |
| The kernel has no interlace patch (a kernel not built by the image) | The atomic check refuses the interlaced mode; the backend reports a refused commit | Automatic (8.5, wall 5) |

The hold works with no picture: Select and Start (or Right Shift and Enter) from power-on, until the green LED blinks fast. The confirm of a board says it (video-output 3.8).

## 11. What the user sees

### 11.1 The entries

The Video output row on a Pi lists, after the connectors, one entry for each board and monitor answer, seven in all: `VGA666 15 kHz`, `VGA666 15-31 kHz`, `VGA666 31 kHz`, `Pi2SCART`, `RGB-Pi`, `RGB-Dual 15 kHz`, `RGB-Dual 31 kHz`. A pick names the answer, so no monitor question follows (owner to confirm: these entries replace the questions of 11.3). The value column of the row and the accept button of the confirm show a short form of at most 14 characters, for example `VGA666 15-31k`. On a PC, a Zero 2 W or an unknown ARM board they are not listed (video-output 1.4, rule 3). There is no Custom entry in this release (4.2).

### 11.2 The untested mark

The mark is per pair (board, model): the clock, the colour depth and the sound differ per model, so a pass on a Pi 4 says nothing about a Pi 3. `BoardPreset.tested_models` holds, for each board, the list of models on which every line of its row passed (12.4); today the list is empty for every board.

| State | Entry label | Help line and first-run notice (Info) |
| --- | --- | --- |
| Untested on this model | `VGA666 15 kHz (untested)` | Help line: `Untested on this Pi. No picture? Hold Select and Start while the Pi starts.` Notice: `VGA666 is untested on this Pi. No picture? Hold Select and Start while the Pi starts.` |
| Tested on this model | `VGA666 15 kHz` | none |
| RGB Dual found | `RGB-Dual (found)`, or `RGB-Dual (found, untested)` | as video-output 4.6 |
| Refused by the HAT (4.3) | the label, disabled | the refusal text of 4.3 |

The other notices of video-output 4.6 stay, with the RGB Dual 2 texts of 4.3 and 7.3, and the notices of 5.7, 5.8 and 8.4.

### 11.3 The questions

The monitor questions of video-output 3.8 are not built: the seven entries of 11.1 name the answer (owner to confirm). A pick of a board entry shows the confirm of video-output 3.8: `Change the video output?`, then `The Pi restarts to change the video output. No picture? Hold Select and Start while the Pi starts.` The confirm of an RGB Dual entry puts the position of the 31 kHz switch after the restart text: `Set the 31 kHz switch of the board to off.` for `RGB-Dual 15 kHz`, and `Set the 31 kHz switch of the board to on.` for `RGB-Dual 31 kHz`. The focus starts on Cancel.

### 11.4 A user with only a CRT

The board is chosen in the Video output row, which needs a picture, or in `neptron.toml`. A user with only a CRT does one of these once:

- **An HDMI display once.** Choose the entry of the board and its monitor in the Video output row, confirm. The machine restarts on the board. The HDMI display is then off (decision 3).
- **Composite once (Pi 3 and 4).** A CRT with a composite input shows the menu with no board; then as above.
- **One line from a PC.** Put the card in a PC and add to `neptron.toml` on the boot partition, under `[video]`: `output = "rgb-pi"` (or `"pi2scart"`), or `output = "vga666"` with `monitor = "15khz"` (or `"31khz"`, `"15-31khz"`), or `output = "rgb-dual"` with `monitor = "15khz"` or `"31khz"`. The shipped file has these lines as comments (11.5).
- **The RGB Dual.** Set the 31 kHz switch the same way as the `monitor` answer (9).
- **The Pi 5.** Plug a USB sound adapter for sound (9).

The confirm and the first-run notice say how to get back: "No picture? Hold Select and Start while the Pi starts."

### 11.5 The shipped Pi `neptron.toml`

The `[video]` comment lists the board values in the order of the menu, and a `monitor` example that says it goes only with `vga666` or `rgb-dual`, and as `15khz` with `pi2scart` and `rgb-pi`. The `[display]` comment explains the Screen type (`tube-choice.md` 11.1): with a board, the `monitor` line of `[video]` gives its class. A test holds the file byte for byte to the text of the spec of the work package that changes it.

The text of the Pi with the boards (W5). It replaces the text of the Pi in `video-output.md` 2.7, which has no board:

```toml
# NEPTRON settings on the boot partition. This partition is FAT32: edit it
# on any PC.
#
# [video] is the video output. NEPTRON reads it at every start, and the
# Video output row of the Display page writes it. Use the same values as
# the menu.
#
# No picture? Hold Select and Start on a controller (or Right Shift and
# Enter on a keyboard) while you turn the machine on. Keep them held
# until the green LED blinks fast, at most 20 s after the start. The
# output is auto again. The machine starts again when that is necessary.

[video]
# output = "auto"
#   auto        HDMI when a display answers, else composite (Pi)
#   HDMI-A-1    HDMI0. HDMI-A-2 is HDMI1 (Pi 4 and Pi 5)
#   Composite-1 the composite output
#   vga666      a VGA666 board. It needs a monitor line
#   pi2scart    a Pi2SCART board, 15 kHz
#   rgb-pi      the RGB-Pi cable on the GPIO pins, 15 kHz
#   rgb-dual    a Recalbox RGB Dual. It needs a monitor line
# monitor = "15khz"
#   15khz       a 15 kHz TV or arcade monitor
#   15-31khz    a monitor for 15 and 31 kHz (vga666 only)
#   31khz       a 31 kHz PC monitor (vga666 and rgb-dual)
# A monitor line goes only with output = "vga666" or "rgb-dual", or as
# "15khz" with "pi2scart" and "rgb-pi".
# interlace = true   # false: no 480i or 576i on a board of a Pi 3 or 4

[display]
# tv       = "auto"     # auto (NTSC) | ntsc | ntsc_j | ntsc_443 | pal_60 | pal_m | pal | pal_n | secam | mono_60 | mono_50
# tv_width = "aspect"   # aspect | integer | fill
# monitor  = "auto"
#   The Screen type: the kind of monitor on the video output. Set it when
#   the monitor gives no EDID: most TVs, arcade monitors and old monitors
#   give none, and many adapters, cables and KVM switches lose it.
#   With "auto" and no EDID, NEPTRON sends no signal and beeps once at
#   each start, so that a wrong line rate cannot harm the monitor.
#   generic_15       a 15 kHz TV or arcade monitor (RGB, SCART)
#   arcade_15        a 15 kHz arcade monitor
#   arcade_25        a 25 kHz arcade monitor
#   arcade_31        a 31 kHz arcade monitor
#   arcade_15_31     a 15 and 31 kHz arcade monitor
#   arcade_15_25_31  a 15, 25 and 31 kHz arcade monitor (tri-sync)
#   pc_31_120        a 31 kHz PC monitor (VGA, 640x480)
#   pc_70_120        a PC monitor of 30 to 70 kHz
#   ntsc             a TV with the NTSC standard (15 kHz)
#   pal              a TV with the PAL standard (15 kHz)
#   flat             an LCD in the modes that its EDID lists
#   auto             the EDID decides. With no EDID: no signal
#   A KVM switch can keep the EDID of a PC monitor: with a 15 kHz tube,
#   always set the Screen type. "auto" is for a monitor wired straight
#   to the machine.
#   The composite output is a TV: it uses tv, not the Screen type.
#   With a board, the monitor line of [video] gives the class. A
#   Screen type of another class is not used.
# orientation = "0"     # 0 | 90 | 180 | 270
```

## 12. Tests and the hardware checklist

### 12.1 What runs with no hardware

Tier 1 (`cargo xtask test -p` of each crate):

- The include generator: for each board, each answer, each model, each image variant (release, development), the text against a stored fixture in `apps/neptron/tests/fixtures/include/`. Each fixture is also an input of the device tree check of 8.3.
- `validate` for every board, answer, model and HAT state (video-output 7.1), with every row of 4.3 and the `custom` refusal of 4.2.
- The HAT rule of 7.2 on fixture folders: no `/hat`; the RGB Dual by product; by UUID; the RGB Dual 2; another HAT; a property with no final NUL; an empty property.
- The clock: the replay of 5.3 against the vectors of research 10.2 and 10.4; list A of each model, and the proof that each of its clocks gives `xosc` and a whole divider whatever the other parent rates; list B from fixture parent rates (500 MHz, a missing parent, a `pllh_aux` that ties); the policy rows of 5.5 and the refresh steps; the validator refusal of 5.7 with its reason; the fail-closed rule of 5.7 per model; the read-back decision of 5.8 (match, mismatch, nothing read).
- The panel timings of 5.9 through `neptron_safety::validate`, their mean rate on each model, and the "never a flat panel profile" test.
- The negative syncs of every preset of the 15 kHz class (4.1).
- The capability table: the new fields, the split of `pi_vc4_dpi`, interlace off with `interlace_needs_kernel_patch` for `pi_vc4_dpi` and `pi4_vc4_dpi` in W3 (on from W2), `pi5_rp1_dpi` with interlace off, the rule that a `vc4-drm` DPI entry has a grid, and `UNMATCHED_VC4_DPI_CAPS` for a `vc4-drm` DPI output with no entry (5.7).
- The policy on a grid (5.5): the main modes of the table of 5.5 per model, the no-mode paths (no total in the range, no room, an interlaced mode that cannot take the form), no step of the clock at a low line rate, the clamp of a long active time, the picture settings inside the mode, and, over every system of `systems.toml` on each grid model with interlace off and on, every proposal is a grid mode that the validator takes and a winner at the game's rate is within half a step. The one-rate presets of 5.11.
- Interlace on a grid (8.5): the policy makes the four modes of the table of 8.5 for `generic_15` at 59.94 and 50 Hz; the validator refuses each broken rule of wall 2 alone (an odd `htotal`, an even `vtotal`, a `vtotal` of 527, 482 active lines at 525, an odd `vsync_start`, a 31 kHz interlaced mode) with its reason; the field timing of the example of 8.5 computed by a test helper from the rules of the pixel valve; the setting `interlace = false` gives no interlaced proposal; the menu mode of each board is progressive.
- The live tree check of 8.4 on fixture trees; the Pi 5 composite card rule of 5.10.

Image and boot checks (run by the image build, `cargo xtask os build`):

- `check-device-trees.sh` with `dtmerge` (8.3).
- `neptron-dpi-pins-overlay.dts` compiles with `dtc -@` with no warning.
- `check-kernel-config.sh` with the options of 8.2; the `cmdline.txt` check of 8.2; `check-kernel-patches.sh` with the one patch and its hash; the patch applies to the pinned kernel with no offset.
- `.github/check-pi-image.sh`: the overlays on the boot partition, `dtoverlay=` first, the empty shipped include.
- `cargo xtask os app-check` on the aarch64 QEMU image: a `[video]` with a board is refused there (`OtherArm`), with the notice.

The screen simulator (`cargo xtask screen`): the cases of video-output 7.2, with the grid width of 5.5 for each model, the Pi 3 at 31 kHz with list A (about 480 active) and with list B (about 1 254 active), 480i and 576i on the Pi 3 and the Pi 4 (the field split and the line order of 8.5), and the 12-bit wire picture of mode 5 on a Pi 5. These cases come in W3 (section 14), except the 12-bit picture, which needs the board presets of W5.

### 12.2 How to check with no scope

A board owner can run every line below with the board, a monitor and a keyboard. The scope is optional, for C1 only.

- `neptronctl output` (new, W12): one JSON line with the model, the caps entry, the include text and its hash, the live tree result of 8.4 (the DPI node, its pin set, the bus format), the connector, the committed mode (clock, totals, line rate in Hz, field rate in mHz), the clock read-back (rate and parent), and on a Pi 5 the last `rp1-dpi` log line.
- Raw reads, as root, for a second look: `/sys/kernel/debug/clk/clk_summary` (the `dpi` line and its parent), `/sys/kernel/debug/dri/0/dpi_regs` and `crtc*_regs` on a Pi 3 and 4 (the DPI and pixel valve registers, VERIFIED: `vc4_dpi.c` line 275), `/sys/kernel/debug/pinctrl/*/pinmux-pins` (the function of each GPIO), `dmesg | grep rp1-dpi` on a Pi 5.

### 12.3 What needs hardware

Each line goes to `docs/hardware-checklist.md` as `needs-hardware`. A line is run on one model and recorded as `<id>/<model>`, for example `V1/pi4`. A board's row is proven on a model when every line of its row and every common line passed on that model. The common lines run with any one board, so one board owner can prove one row.

**Common lines, per model (Pi 3, Pi 4, Pi 5):**

| Id | Check | Pass |
| --- | --- | --- |
| C1 | From power-on to the first NEPTRON mode, no sync on GPIO 2 and 3 | Scope: no edge on GPIO 2 and 3 before the first commit. With no scope: the monitor shows no picture and no "out of range" box before the NEPTRON picture |
| C2 | `dtparam=composite=off` turns the VEC off (Pi 3, Pi 5) | No `Composite-1` connector and, on a Pi 5, no `drm-rp1-vec` card |
| C3 | With `dtoverlay=` first, `/proc/device-tree/hat/product` and `uuid` are still there (any HAT) | Both files exist and are not empty |
| C4 | `neptron-dpi-pins` leaves GPIO 0 and 1 as inputs | `pinmux-pins` shows GPIO 0 and 1 with no DPI function; the live tree check passes |
| C5 | The development image with a board: GPIO 14 and 15 carry the DPI function, the PL011 binds with no pins (video-output 3.5) | `pinmux-pins` shows the DPI function on 14 and 15 |
| C6 | Pi 3 and 4: the parent rates and the clock after a commit at each clock that the policy used | `neptronctl output`: the parent rates are read; `xosc` is 19 200 000 Hz (Pi 3) or 54 000 000 Hz (Pi 4); for each clock of list A the parent is `xosc` and the rate equals the clock within 1 Hz; with list B, `plld_per` is 500 000 000 Hz within 100 Hz and the rate equals `plld_per / N` within 1 Hz. Pi 5: the `rp1-dpi` line "got" equals the mode clock within 0.1 % |
| C7 | The power-on hold with a board and no other display | The LED blinks fast within 10 s, and the machine restarts on HDMI or composite |
| C8 | A card moved from a Pi 4 with a board include to a Pi 5, and to a Pi 3 (video-output 7.5, line 15) | The first start shows a picture on the board or on HDMI, never a mode outside the answer |

**Board lines, each on the Pi 3, the Pi 4 and the Pi 5:**

| Id | Board | Check | Pass |
| --- | --- | --- | --- |
| V1 | VGA666 | `15khz` on a 15 kHz CRT: 320x240p and 256x240p | A stable picture; `neptronctl output` line rate from 15 625 to 15 750 Hz |
| V2 | VGA666 | `31khz` on a PC monitor | The boot prompt, then the menu; the monitor's own display shows 31.4 to 31.6 kHz; no 15 kHz signal at any time (the monitor never shows "out of range"). On a Pi 3: the active width of 5.6 as `neptronctl output` gives it |
| V3 | VGA666 | `15-31khz` on a multisync monitor | One 15 kHz and one 31 kHz mode, each stable |
| V4 | VGA666 | Colour order and black level | A colour bar picture with red, green and blue in their places; black is black. Pi 5: the 12-bit picture as seen, recorded |
| P1 | Pi2SCART | `15khz` on a SCART TV | A stable picture in RGB (not composite), colours in their places |
| P2 | Pi2SCART | Sound through the jack cable (Pi 3, 4) | A menu sound on the TV |
| R1 | RGB-Pi | `15khz` on a SCART TV | As P1 |
| R2 | RGB-Pi | Sound on GPIO 18 and 19 (Pi 3, 4) | A menu sound on the TV; on a Pi 4 the jack is silent (recorded) |
| D1 | RGB-Dual | `found` with `auto` | HDMI, the mark "(found)" and the notice; the three other boards disabled with the text of 4.3 |
| D2 | RGB-Dual | `15khz` on SCART with the 31 kHz switch off | As P1, and sound on GPIO 18 and 19 (Pi 3, 4) |
| D3 | RGB-Dual | `31khz` on VGA with the switch on | As V2, and sound on the jack (Pi 3, 4) |
| D4 | RGB-Dual | The GPIO map atom of the EEPROM | `pinmux-pins` before NEPTRON starts: no pin set to an output by the EEPROM |
| D5 | RGB-Dual | The product string | `/proc/device-tree/hat/product` and `uuid` recorded; the product starts with "Recalbox RGB Dual" |
| D6 | RGB Dual 2 (Pi 5) | The product string and the refusal | The string recorded; it starts with "Recalbox RGB Dual 2"; every board refused |

**Sound line:** S1, the Pi 5 with a board and a USB adapter: a menu sound from the adapter.

**Interlace lines (8.5).** I1 and I3 run on the Pi 3 and the Pi 4 with any one board of the 15 kHz class; their pass removes the untested mark for interlace only together with the board's own row:

| Id | Check | Pass |
| --- | --- | --- |
| I1 | 480i and 576i on a 15 kHz tube, with the test picture "interlace lines": each buffer line numbered by a one-pixel white mark at a place that moves one step right per line, so a stair from top left to bottom right | The stair is straight (a swapped pair shows as a tooth); no vertical jump; `neptronctl output` gives the line and field rates of the table of 8.5 within 1 Hz and 0.01 Hz. Recorded: the TV and its standard |
| I2 | The way back | With interlace on, the menu is progressive (`neptronctl output` shows no `interlace`); the row Interlace set to Off gives a progressive mode for the same game with no restart |
| I3 | 480i through a scaler or a line doubler, if the owner has one | Recorded only: the stair of I1 as seen. Not a pass condition |

The Pi 5 line for a later task: I4, a Pi 5 with GPIO 1 driven and `CONFIG_RP1_PIO` set, 480i and 576i: the "Using PIO" log line, the checks of I1, and the bootloader date recorded.

## 13. Facts that the research shows to be wrong

In documents that a task does not edit (`docs/definition/`), the orchestrator decides the correction. The others change in the work packages of section 14.

| Where | Text | What the source says |
| --- | --- | --- |
| `docs/spec/video-output.md` 4.2 | "On a Pi 5, interlace needs GPIO 1, 2 and 3 in the pin map, else the commit fails with 'DPI needs GPIOs 1-3 for Interlace or CSync'" | The commit succeeds. `rp1dpi_pipe_update` ignores the error of `rp1dpi_pio_start`, and the pins carry a wrong VSYNC (research 3.3). The conclusion of 4.2 stays right: `Applied.interlace` must be false |
| `data/hardware/matrix.toml`, `pi5_rp1_dpi` | `interlace = true` | No bench proof, no GPIO 1 with any preset, and a commit that does not fail (research 3.3). Must be `false` with `interlace_unproven` until line I4 passes |
| `docs/definition/07-hardware-support-matrix.md`, the Pi 4 and 3 row | "15 kHz progressive: Native, any timing" | Exact only at a whole divider of a known parent; other clocks are fractional, and on a Pi 3 some clocks are far from the mode (research 2.2, 10.2) |
| `data/hardware/README.md`, source of `pi_vc4_dpi` | "GPIO DPI with any timing" | Same as above |
| `docs/definition/07-hardware-support-matrix.md`, last note | "RePlayOS supports GPIO DPI on Pi 5 only, so there is no reference implementation for the older boards" | Recalbox has carried the vc4 DPI interlace change since 2022-02-18 and ships 480i and 576i modes for the Pi 3 and 4 (research 2.3, 11.1) |
| `docs/spec/video-output.md` 4.2 | The panel timings 6 560 kHz (15 kHz) and 25 175 kHz (31 kHz) | 6 560 kHz is a fractional divider on a Pi 3 and 4; 25 175 kHz cannot be made on a Pi 3 and comes out at 19.2 MHz, 24.0 kHz (research 10.2). Replaced by 5.9 |
| `docs/spec/video-output.md` 4.6 | "a custom format of mode 2 or 5 on a Pi 5" gives "12-bit colour" | Mode 2 (`RGB565_1X16`) is "effectively RGB535", 13 bits (research 3.1). Moot in this release (4.2); it applies to the later custom task |
| `docs/spec/video-output.md` 2.1 to 2.5, 4.2 | The custom choice and composite sync in T117 | Not in this release (decision 11, section 4.2) |
| `docs/spec/video-output.md` 10.2, OP-138 default | The RGB Dual 2 "is offered as `rgb-dual` with the 'not found' notice" | The RGB Dual 2 needs GPIO 0, 1 and 26 and an I2S codec, and its product string starts with the RGB Dual one (research 4, 5.5). Driving it as an RGB Dual does not work. Replaced by 4.3 and 7.3 |
| `docs/spec/video-output.md` 3.4 and 10.3 | The RGB Dual "found by its HAT EEPROM" through the UUID | The HAT rule makes a UUID unique per board; Recalbox matches the product string (research 4). Section 7.2 reads both |
| `docs/spec/video-output.md` 3.4 | `CONFIG_RP1_PIO=y` | Not set in this release (8.2) |
| `docs/spec/video-output.md` 3.4 | The image check with `fdtoverlay` | `fdtoverlay` does not apply overlay parameters; the check uses `dtmerge` (8.3) |
| `docs/spec/video-output.md` 6 | "Whether the jack still plays when `audremap` moves the PWM to the header is UNVERIFIED" | The overlay README says `enable_jack` "Does nothing on BCM2711" (research 2.5): on a Pi 4 the jack is off (LIKELY). Still a checklist line (R2) |
| `docs/spec/video-output.md` 3.4, RGB-Dual sound | "PWM on GPIO 18 and 19" for every answer | At 31 kHz the sound goes to the jack (research 5.4, section 9) |
| `data/monitors/ntsc.toml` | `h_min_mhz = h_max_mhz = 15734260` | The NTSC line rate 4.5 MHz / 286 is 15 734 265.7 mHz, 15 734 266 to the nearest millihertz. The value is cut. A question for the owner (5.11, Q5) |
| `os/board/rpi/check-kernel-patches.sh`, its comment | "the Raspberry Pi kernel gets no kernel patch" | Correct today; work package W2 changes it to "one patch" (8.5) |

The board entry of T117 holds no wrong fact. Its name lists three boards; the owner's decisions in it add the fourth.

## 14. The work packages, in merge order

Each package is one commit or a short series. Each commit builds and passes T0; the head passes T1. No package needs hardware to build or to merge: every hardware result is a checklist line of 12.3. "Two reviews" means two reviewers that do not see each other's report (run rule 7).

| # | Package | Owned paths | Tests | Gate | Reviews |
| --- | --- | --- | --- | --- | --- |
| W3 | Contract change on its own branch, with an ADR: the exact clock list (5.2 to 5.7) and interlace on a grid (8.5): the matrix fields and the split of `pi_vc4_dpi`, interlace off with `interlace_needs_kernel_patch` for the two vc4 entries (W2 turns it on with the patch), the fail-closed rules of 5.7, the one-rate presets of 5.11, `pi5_rp1_dpi` with interlace off and `pclock_min_hz` 1 MHz, `GpuCaps.pclock_grid`, the replay and list B, the policy rule, the refresh steps and the interlace form, the validator refusals of 5.7 and 8.5; every caller fixed; the screen simulator cases of 12.1 in the same package | `data/hardware`, `crates/neptron-types`, `crates/neptron-platform`, `crates/neptron-modeline`, `crates/neptron-safety`, `crates/neptron-testkit`, `apps/neptron` (the callers and app tests), `docs/adr` | the clock tests of 12.1; the policy goldens below; every shipped preset unchanged on every other output | `cargo xtask test` of the crates, `kms-check`, `cargo xtask screen gate`, T1 | two: monitor safety; and the orchestrator's look (run rule 21) |
| W1 | `build(os)`: the kernel options of 8.2; `check-kernel-config.sh`; the `cmdline.txt` check | `os/board/rpi/video.config`, `os/board/rpi/check-kernel-config.sh`, `.github/check-pi-image.sh` | the config check on the image | image builds | one |
| W2 | `build(os)`: the NEPTRON vc4 DPI interlace patch, alone; `check-kernel-patches.sh` allows exactly it; `LICENCES.txt` line (8.5); in the same commit `interlace = true` for `pi_vc4_dpi` and `pi4_vc4_dpi` with no `interlace_needs_kernel_patch` | `os/board/rpi/patches/linux`, `os/board/rpi/check-kernel-patches.sh`, `os/board/rpi/LICENCES.txt`, `data/hardware` | the patch check; the patch applies with no offset; the matrix tests with interlace on | image builds | two: monitor safety |
| W4a | `build(deps)`: the `dtmerge` host package, with the reason and the licence line | `os/package`, `os/board/rpi/LICENCES.txt` | the host build | image builds | one |
| W4 | `build(os)`: `dtoverlay=` first in `config.txt`; `neptron-dpi-pins` source, SPDX line and its build; the overlays on the boot partition; `check-device-trees.sh` with `dtmerge` and the include fixtures in both orders; the merged trees kept for 8.4 | `os/board/rpi`, `.github/check-pi-image.sh` | the device tree checks of 8.3 | image builds (both variants), boot checks | two: monitor safety |
| W5 | `feat(app)`: `Board`, `MonitorAnswer`, the presets of 4.1 with `interlace_models`, the setting `interlace` and its row (8.5), the `custom` refusal of 4.2, the include forms and their fixtures, the panel timings of 5.9, the monitor bound, the sound lines of 9, the notices, the per-model untested marks of 11.2; the shipped Pi `neptron.toml` (11.5) | `apps/neptron`, `os/board/rpi/neptron.toml` | `validate` table, include fixtures, panel timings, the negative sync test, the shipped file | `cargo xtask test -p neptron` | two: monitor safety |
| W6 | `feat(app)`: the start checks before DPI opens: the live tree check (8.4), the fail-closed caps rule (5.7), the Pi 5 composite card rule (5.10), the parent rate read (5.4) and list B on a Pi 3 (5.6) | `apps/neptron`, `crates/neptron-platform` | the fixture tree tests, the per-model tests, the parent rate fixtures | `cargo xtask test -p neptron`, `-p neptron-platform` | two: monitor safety |
| W7 | `feat(kms)`, `feat(app)`: the clock read-back of 5.8 | `crates/neptron-kms`, `apps/neptron` | the decision tests of 5.8 | `cargo xtask test` of both, `kms-check` | two: monitor safety |
| W8 | `feat(app)`: the DPI guard place and the bound on every guard path (video-output 4.3) | `apps/neptron` | the guard path tests of video-output 4.3 | `cargo xtask test -p neptron` | two: monitor safety |
| W9 | `docs(spec)`: `docs/spec/display-guard.md` gets the DPI place and the bound | `docs/spec/display-guard.md` | none | T0 | one |
| W10 | `feat(app)`: the HAT facts and the rule of 7.2, the refusals of 4.3, the RGB Dual found mark | `apps/neptron` | the HAT fixture tests, every row of 4.3 | `cargo xtask test -p neptron` | two: monitor safety |
| W11 | `feat(app)`: the sound rule of section 9 and video-output 6 | `apps/neptron` | the route of each board, answer and model | T2 | one |
| W12 | `feat(ctl)`: `neptronctl output` and its control API request (12.2) | `apps/neptronctl`, `crates/neptron-ipc`, `apps/neptron` | the reply shape; a test with the fake display | `cargo xtask test` of the three | one |
| W13 | `docs`: the checklist lines of 12.3; `os/README.md`, `xtask/README.md`, `data/hardware/README.md` | `docs/hardware-checklist.md`, `os/README.md`, `xtask/README.md`, `data/hardware/README.md` | none | T0 | one |

**W3 first.** Every later package tests against its capabilities. The policy goldens and test data that W3 changes, each to be read by the reviewers, not blessed:

- `crates/neptron-modeline/tests/golden/policy_gpus.toml`: the 16 rows of `pi_vc4_dpi` (each clock moves to list A, with the grid width of 5.5; no interlaced row in W3), the rows `pi5_rp1_dpi generic_15 ntsc_480i` and `pi5_rp1_dpi generic_15 vga_640x480` (interlace off: the progressive fit), and 16 new rows of `pi4_vc4_dpi`.
- The policy tests that name these entries: `policy_offer.rs`, `policy_console.rs`, `policy_property.rs`, `policy_interlaced.rs`, `policy_cost.rs` in `crates/neptron-modeline/tests/integration/`.
- `crates/neptron-platform/tests/integration/matrix.rs` and `panel.rs`.
- The screen simulator cases that name the entries: `crates/neptron-testkit/src/screen/gate.rs`, `sequence.rs`, `cli.rs`.
- The app tests that use `pi_vc4_dpi` as the simulator GPU: `apps/neptron/tests/app/console_width.rs`, `picture_walk.rs`, and the unit tests of `apps/neptron/src/pi_output`, `output_start` and `display`.

**Owned paths.** The "Owns" column of T117 lists every path above except `apps/neptronctl` and `crates/neptron-ipc`; the orchestrator added `crates/neptron-platform` and `crates/neptron-modeline` for W3. W12 needs the other two. W3 adds a field to `GpuCaps`, so its "every caller fixed" commit also touches the struct literals in `apps/neptronctl`, `crates/neptron-backend`, `crates/neptron-session`, `crates/neptron-video`, `crates/neptron-window` and `tools/kms-spike` (one line each, `pclock_grid: None`). The orchestrator adds them, or runs W3 as its own task and W12 as a small task of its own. `docs/spec/display-guard.md` is inside `docs/spec`.

**Left out of this release, for tasks with release `later`:** the custom choice and composite sync (decision 11), the fan of the RGB Dual (OP-137), the RGB Dual 2 driver (Q3), and Pi 5 interlace (I4).

The gate of T117 stays: T2, the image builds, the boot checks, the checklist lines written.

## 15. Questions for the owner

The owner answered every question on 2026-12-14 (decisions 13 to 16):

- **Q1. Interlace:** option C (8.5).
- **Q2. The Pi 3 at 31 kHz:** option B (5.6).
- **Q3. The RGB Dual 2:** (a), detected and every board refused, with a notice (4.3, 7.3). Driving it is a task with release `later`.
- **Q4. The RGB Dual at 31 kHz, the sound:** (a), the jack (9).

Open:

- **Q5. The NTSC and PAL presets on a board (5.11).** No board offers `ntsc` or `pal` on a Pi 3 or 4, with interlace on or off: the grid has no progressive mode for them, and `pal` has only the 576i frame of the pixel valve on a Pi 4 and on a Pi 3 with list B. Whether a `pal` screen type shows every game in that 576i frame is open. Options: (a) keep the presets as they are, and a TV on a board uses `generic_15` (the default of this spec); (b) set the `ntsc` line rate to the rounded standard value, 15 734 266 mHz, which gives 480i on a Pi 4 with the patch and changes no other output by more than 6 mHz; (c) a later task with TV presets for a grid, with a band wide enough for the grid steps. No 240p or 288p on `ntsc` or `pal` is possible on a grid with any of these.

Answered earlier by the owner or by the review, and kept here as a record: the clock (decision 10), the custom choice and composite sync (decision 11), the untested mark per pair (11.2), the fan (not driven, OP-137), the polarity filter (replaced by the test of 4.1), Pi 5 GPIO 0 and 1 (free on every board in this release), the Pi 5 bootloader check (not needed while Pi 5 interlace is off).

## 16. Open points

The ids are for the orchestrator. Changes against video-output 10.2:

| Id | Change |
| --- | --- |
| OP-136 | No change: the switches are not read |
| OP-137 | No change: the fan is not driven |
| OP-138 | Answered (Q3): detected, and every board refused (4.3, 7.3) |
| OP-140 | No change |
| OP-139 | Answered (Q1): interlace on for the Pi 3 and 4, untested per pair (8.5); no interlace on a Pi 5; GPIO 0 and 1 free on every board in this release |
| New | The Pi 3 at 31 kHz answered (Q2): list B when `plld_per` reads 500 MHz, else list A (5.6) |
| New | The speed alert on a grid output: the threshold is 5 mHz plus half a step of the total (5.5, step 8). Default of the orchestrator. Change: `grid::match_mhz` |
| New | The NTSC and PAL presets on a board (5.11, Q5): default (a), not offered where the grid has no progressive mode |
| New | The read of the parent rates needs `debugfs` (5.4): default "mount read-only at start, list A only when it fails" |
