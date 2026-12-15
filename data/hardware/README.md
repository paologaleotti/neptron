# Hardware capability table

`matrix.toml` lists, per GPU and output, what NEPTRON may drive: the pixel clock range, interlace, page flips per field, the largest mode, the support tier and the known quirks. `neptron-platform` compiles the file in, checks it, and looks up a detected GPU in it.

## Format

The format is versioned and append-only. `version = 1` is the only version. A new field or a new quirk is an addition. A field is never renamed or removed: a change of meaning needs a new version.

Each `[[gpu]]` table is one entry:

| Field | Type | Meaning |
| --- | --- | --- |
| `id` | string | Stable id: lower-case letters, digits and `_` |
| `name` | string | Name for people |
| `tier` | 1, 2 or 3 | Support tier of the hardware support matrix |
| `driver` | string | Kernel driver, as `DRIVER=` in the device's uevent gives it |
| `pci_vendor`, `pci_devices` | integers | Optional, together: the PCI ids the entry matches |
| `of_compatible` | strings | Optional: device tree compatible strings, any one matches |
| `connectors` | strings | Optional: connector types, such as `DPI` or `Composite` |
| `pclock_min_hz`, `pclock_max_hz` | integers | Pixel clock range, in hertz |
| `interlace` | bool | The output can send an interlaced mode |
| `flip_per_field` | bool | The driver signals a page flip per field |
| `max_width`, `max_height` | integers | Largest mode, in pixels and lines |
| `quirks` | strings | Known limits and fixes; see `Quirk` in `neptron-platform` |
| `pclock_grid_source_hz`, `pclock_grid_divider_max` | integers | Optional, together, added after version 1: the output makes a pixel clock exactly only at a whole divider of this source, from 1 to the maximum (at most 15). The caps get the grid of each such clock that is a whole number of kHz inside `pclock_min_hz` to `pclock_max_hz` (`GpuCaps::pclock_grid`, ADR 0035). The validator refuses every other clock, and an interlaced mode must take the form of the pixel valve. An entry with a grid has no digital limits |
| `[[gpu.digital]]` | tables | Optional, added after version 1: the limits of a digital link to a flat panel. Each has `connectors` (never an analog type), `pclock_max_hz`, `max_width` and `max_height`. They apply only to an output of kind `Digital` (`Matrix::caps_for_output`, ADR 0010); an analog output, also a DAC on the same connector, keeps the values of the entry. The other values of the entry stay |

## Match rules

- An entry matches a GPU when the driver is equal and each optional field it names matches.
- An entry that names PCI ids or compatible strings beats one that names only a driver. At the same level, an entry that names connectors beats one that does not.
- Two entries at the same level that can match the same GPU and connector are an error, so the order of the file never decides.
- A GPU that matches no entry gets the unknown-GPU values, which are constants in the code, not data: 25 MHz lowest pixel clock, no interlace, no flip per field, 165 MHz highest pixel clock, 1920 by 1200.
- A `vc4-drm` GPU on a `DPI` connector that matches no entry gets no mode (`UNMATCHED_VC4_DPI_CAPS`: every limit is 0). The vc4 DPI clock is exact only on the grid of a known board. A clock off the grid reaches the tube at another line rate.

## Rules for values

- Values come from the hardware support matrix of the Definition.
- Where the matrix says a capability is not proven, the entry leaves it off and names it in a quirk. The parser refuses an entry with `interlace_unproven` or `interlace_needs_kernel_patch` and interlace on, and an entry with `low_pixel_clock_unproven` and a lowest pixel clock below 25 MHz. A `vc4-drm` entry that can match a `DPI` connector must have a pixel clock grid.
- `flip_per_field` is true only for `pi5_rp1_composite`: its driver flips the buffers once per field from its interrupt (`rp1vec_hw_update` in `rp1_vec_hw.c`). The source says so; a board has not shown it yet. Every other entry has no proof and keeps it false.
- The highest pixel clock (165 MHz) and the largest mode (1920 by 1200) are the unknown-GPU values everywhere except composite. The matrix gives no value for them. They are a conservative default, not a measured limit. They stay the limits of the CRT path on every connector.
- Digital limits are given only where a source states them. A GPU with none gives a digital output its entry's values, so a 1440p or 4K panel there runs in its largest listed mode that fits.

## Sources

| Entry | Source of the values |
| --- | --- |
| `intel_gen9` digital limits | HDMI-A: 300 MHz, the TMDS clock limit that i915 sets below display version 10 (`intel_hdmi_source_max_tmds_clock`). DVI-D: 165 MHz, the limit i915 sets for a sink that is not HDMI (`hdmi_port_clock_limit`), single-link DVI. DP: 533.25 MHz, 3840x2160 at 60 Hz with CVT reduced blanking, within DisplayPort 1.2 (HBR2, 4 lanes). Size 4096x2160: Intel ARK for HD Graphics 530 gives 4096x2304 on both (24 Hz on HDMI, 60 Hz on DP); the DCI 4K size is the cap here. Not checked on the bench |
| `intel_gen9` | Matrix: super resolution default, native low clock to be measured, interlace only with linear or X-tiled scanout and not yet proven. PCI ids of Skylake, Kaby Lake, Amber Lake and Coffee Lake from the Linux file `include/drm/intel/pciids.h`. Whiskey Lake and Comet Lake ids are not listed: those GPUs match `intel_i915` and get its conservative values |
| `intel_i915` | Matrix: older Intel with native VGA, super resolution only, interlace varies, tier 2. Gen12 and newer on i915 also match it; its values are as conservative as the gen12 row |
| `intel_xe` | Matrix: gen12 and newer, super resolution, no interlace, tier 3 |
| `amd_amdgpu`, `amd_radeon` | Matrix: low pixel clock and interlace with the 15 kHz patch set, tier 2 until a card is tested |
| `nvidia_nouveau` | Matrix: super resolution, interlace unreliable, 25 MHz floor for older cards |
| `pi_vc4_dpi`, `pi4_vc4_dpi` | `docs/spec/rgb-boards.md`, section 5, and `rgb-boards-research.md`, sections 2.2 and 10: the DPI clock is a divider with 4 integer and 8 fraction bits of a few parents, exact only at a whole divider of a parent whose rate is known; the crystal is 19.2 MHz on the Pi 3 (and the Zero 2 W) and 54 MHz on the Pi 4 (`bcm283x.dtsi`, `bcm2711.dtsi`). The Pi 3 top is 50 MHz, the highest clock of list B; the Pi 4 top is its crystal. Interlace is on: it needs the vc4 DPI patch (section 8.5), which the Pi image carries (`os/board/rpi/patches/linux`), and the pixel valve then sends a 2:1 interlace only for the form that the validator checks. Not checked on a board |
| `pi_vc4_composite` | Matrix: 240p, 288p, 480i and 576i at a fixed pixel clock. The 13.5 MHz clock and the 720 by 576 size are the modes of the Linux `vc4_vec.c` driver. `tv_encoder`: the encoder has fixed broadcast standards, set with the connector property `TV mode` (`docs/spec/raspberry-pi.md`). `shared_pixel_valve`: on the Pi 3 and the Zero 2 W, HDMI and the encoder share pixel valve 2 (`bcm2835_pv2_data` in `vc4_crtc.c`), so only one of them is driven at a time; on the Pi 4 the firmware turns HDMI off when composite is on. `progressive_listed_only_by_pi_kernel`: the Raspberry Pi kernel lists `720x240` and `720x288`; mainline accepts progressive modes from Linux 6.3 (commit `71c541ebe82b`) but lists only 480i and 576i |
| `pi5_rp1_dpi` | Matrix: GPIO DPI with any timing. 1 MHz is the lowest clock of `rp1dpi_pipe_mode_valid`. Interlace runs through the RP1 PIO block, which needs GPIO 1 driven as DE, `CONFIG_RP1_PIO` and a recent bootloader; no board preset drives GPIO 1 and the image leaves the option off, so interlace is off with `interlace_unproven` (`docs/spec/rgb-boards.md`, section 6) |
| `pi4_vc4_hdmi`, `pi5_vc4_hdmi` | `docs/spec/raspberry-pi.md`, section 10.3. The analog values are the unknown-GPU values, for an HDMI-to-VGA adapter. Digital limits: 1920 by 1080 on a panel, the owner's decision Q7 (OP-134) until the bench measures the GPU cost of a 4K frame; 340 MHz, the HDMI 1.4 TMDS limit of `vc4_hdmi.c` with no `hdmi_enable_4kp60`. Compatible strings: `brcm,bcm2711-vc5` and `brcm,bcm2712-vc6` from `bcm2711.dtsi` and `bcm2712.dtsi` |
| `pi5_rp1_composite` | `docs/spec/raspberry-pi.md`, section 10.4: the RP1 VEC on its own DRM device, driver `drm-rp1-vec`, compatible `raspberrypi,rp1vec`. The driver builds the signal from fixed tables at 108 MHz; 13.5 MHz is NEPTRON's choice, the clock of the four modes of the Pi 3, and gives an oversampling of 8. 720 by 576 and interlace from `rp1vec_mode_valid`. No `shared_pixel_valve`: HDMI runs beside it |

The DPI entries are proven on a model by the lines of `docs/hardware-checklist.md`, "The GPIO video boards on each Pi (T117)": C6 for the clock and its parent, V1 to V3 for the line rates, I1 and I2 for interlace. `neptronctl output` gives the clock that the kernel set and its parent, so these lines need no scope.

The driver names and compatible strings of the Raspberry Pi entries are not yet checked on a board. A wrong one makes the GPU unknown, which gives the conservative values.

## Licence

This directory is `MIT OR Apache-2.0`, as the rest of the source.
