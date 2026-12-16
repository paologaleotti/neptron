# Video output

This spec is the design of one choice: where the picture goes. It covers task T123 (choose the output from the menu on every machine) and task T117 (a CRT on the RGB pins of a Raspberry Pi). It is the one source for the Video output row, the `[video]` section of `neptron.toml`, the boot file `neptron-output.txt`, and the recovery of an output that shows nothing. `docs/spec/raspberry-pi.md` keeps the facts of the composite encoders and points here for the choice. ADR 0032 records the contract.

The spec holds no product code. The research of T117 (2026-12-09) gives most of the facts about the boards. Section 11 lists the sources.

## How to read the marks

- **VERIFIED**: read in the named source on 2026-12-09. A statement about kernel code is about the source text, not a hardware result. "The kernel" is `raspberrypi/linux`, branch `rpi-6.18.y`; the image pins commit `ea17ae02ca28` (Linux 6.18.62).
- **LIKELY**: from a secondary source, or from reasoning on verified code.
- **UNVERIFIED**: no source proves it. Each one is a line of section 7.5 or a step of a build task.
- **COMPUTED**: arithmetic on verified values. The task that writes the code proves it with a test.

## The owner's decisions

T123 and T117, 2026-12-09:

1. One row, "Video output", on the Display page decides where the picture goes, on every machine: a PC, a Pi 3, a Pi 4, a Pi 5. Every change of its value asks for a confirm and restarts. Connector names stay as the kernel gives them (`HDMI-A-1`, `Composite-1`).
2. On a Pi the row also lists the GPIO boards: VGA666, Pi2SCART, RGB-Pi (the old GPIO cable), and the Recalbox RGB Dual, which is found by its HAT EEPROM. A board that the owner has not tested ships marked as untested. The owner has no board now and gets a VGA666 later, so every board is untested until a bench line proves it.
3. A chosen board wins over HDMI, and composite is off. The way back is the Video output row, or the recovery.
4. A VGA666 asks which monitor it drives (15 kHz; 15 and 31 kHz; 31 kHz PC), with no default. A SCART board gets a 15 kHz profile with no question. NEPTRON never sends a monitor a mode that its profile does not declare.
5. The interlace patch of the Pi 3 and 4 DPI driver is carried, but interlace stays off in the capability table until the bench proves it.
6. VGA666 and Pi2SCART on a Pi 5 show a notice about the lower colour depth.
7. A "custom" choice in `neptron.toml` serves home-made and unknown boards. It exposes what the kernel overlay can vary, each value from a closed list, checked before any restart.
8. The output is easy to set in the file: one place in `neptron.toml` holds the whole choice, with the same names and choices as the menu. It is well tested.
9. Recovery (answer of 2026-12-09): a button combination held at power-on sets the output back to `auto`. There is no automatic keep-or-revert of an output choice.

The decisions of the review of this spec (2026-12-09):

10. `auto` never drives a board and never drives GPIO pins. A found RGB Dual is marked "found" in the row, and a notice on HDMI or composite says to choose it (question Q1, answer b).
11. `rgb-dual` needs a monitor answer, `15khz` or `31khz`, with no default. A later task may read the 31 kHz switch of the board only to refuse `15khz`, never to allow a 31 kHz mode (question Q3).
12. `rgb-dual` with no HAT found is valid, with the notice "board not found".
13. A connector value can have a card prefix, `card1/HDMI-A-1`. A bare name takes the first card, in card order, that has it.
14. A `neptron.toml` that does not parse during the migration gives `auto` for that start. The migration writes nothing until the file parses.
15. A menu pick with no `neptron.toml` creates the file from the shipped template.
16. On a PC the power-on hold starts when a cue shows that NEPTRON started. There is no start tone in this work. Until T136, the cue is the first picture (the NEPTRON logo) when there is one, and with no picture the Caps Lock LED. T136 adds a boot splash screen with a startup sound, and that sound then becomes the cue.

## Summary

1. One pure type, `VideoChoice`, holds the choice: `auto`, a connector by name, a board with its monitor answer, or custom values with their monitor answer. One list of choices serves the menu and the file. One pure function, `video_output::validate`, checks a choice against the facts of the machine (the model, the connectors, the HAT EEPROM) and gives either the applied form or a reason. The menu and the file both go through it.
2. The choice lives in one place: the `[video]` section of `neptron.toml` on the boot partition. NEPTRON reads it at every start, and the menu writes it. `global.toml` holds no output. So the file and the menu cannot disagree: the last write wins, whoever made it.
3. On a Pi the applied form gives the text of `neptron-output.txt`, a small file that `config.txt` includes in every model section. A change of that text restarts the machine. Any other change restarts NEPTRON only. On a PC there is no boot file.
4. Every board uses the kernel overlay `vc4-kms-dpi-generic` with a timing of the monitor answer, and a small NEPTRON overlay that keeps GPIO 0 and 1 (the HAT EEPROM pins) free. `config.txt` stops the firmware from loading the overlay of a HAT EEPROM, so the row alone decides.
5. Any error in `[video]` gives `auto` for that start and a notice that names the line, the key and the allowed values. `auto` never drives a board, so an error never puts a signal on the GPIO pins.
6. Recovery: hold Select and Start (or Right Shift and Enter) from power-on. After 5 s NEPTRON writes `output = "auto"`, beeps, blinks a LED, and restarts. The beep is in `docs/spec/recovery-beep.md` (T139).

## 1. The model

### 1.1 The type

`VideoChoice` is pure data in the app (`apps/neptron/src/video_output/choice.rs`). It does no I/O.

| Variant | File form | Menu entry | Machines |
| --- | --- | --- | --- |
| `Auto` | `output = "auto"` | `auto` | All |
| `Connector { card, name }` | `output = "HDMI-A-1"`, or `output = "card1/HDMI-A-1"` | the name; the card prefix only when two cards have the name | All. On a Pi the names of its model (1.3); on a PC every connector of the launcher's cards |
| `Board { board, monitor }` | `output = "vga666"`, `monitor = "15khz"` | `VGA666`, then the monitor question | Pi 3, 4, 5 |
| `Custom { values, monitor }` | `output = "custom"`, `monitor = ...`, `[video.custom]` | `Custom` | Pi 3, 4, 5 |

`Board` is one of `Vga666`, `Pi2Scart`, `RgbPi`, `RgbDual`. `MonitorAnswer` is one of `Khz15`, `Khz15And31`, `Khz31`. The variants of T117 (`Board`, `Custom`) join the type in T117. The type is append-only: a new board is a new variant, a new file value, and a new menu entry.

### 1.2 The one list of choices

`video_output::CHOICES` is one table. Each row has the file value, the menu label, the machines that offer it, whether it needs a monitor answer, and whether a bench test proved it (`tested`). The menu reads the labels; the file parser reads the values; the error texts list the values. The file values and the menu labels differ only in letter case, and the parser ignores ASCII case for every closed list, so the label is also a valid file value.

| File value | Menu label | Needs `monitor` | Tested |
| --- | --- | --- | --- |
| `auto` | auto | no | yes |
| a connector name | the name | no | yes |
| `vga666` | VGA666 | yes, no default | no |
| `pi2scart` | Pi2SCART | no: always `15khz` | no |
| `rgb-pi` | RGB-Pi | no: always `15khz` | no |
| `rgb-dual` | RGB-Dual | yes, no default: `15khz` or `31khz` | no |
| `custom` | Custom | yes, no default | no |

| `monitor` value | Menu label | Monitor class (4.3) |
| --- | --- | --- |
| `15khz` | 15 kHz (TV, arcade) | every range in the 15 kHz class |
| `15-31khz` | 15 and 31 kHz | every range in the 15 kHz class or the 31 kHz class |
| `31khz` | 31 kHz PC monitor | no range below the 31 kHz class |

A connector name is matched exactly, with its case: DRM names are case-sensitive, and the names of a PC are not a closed list.

**The card prefix.** A connector value is `NAME` or `CARD/NAME`, where `CARD` is a node name of `/dev/dri` (`card0`, `card1`) and `NAME` is the DRM name. A DRM name never has a `/` (it is the kind name, a dash and a number). With a prefix, only that card counts. With a bare name, the first card in card order (the order of `NEPTRON_DRM_FD`, ADR 0028) that has a connector of that name is used. When two or more cards have it, `Applied.notices` gets `HDMI-A-1 is on card0 and card1. NEPTRON uses card0. Write output = "card1/HDMI-A-1" to use the other one.` With three or more cards the notice lists them all (`HDMI-A-1 is on card2, card0 and card1. NEPTRON uses card2. Write output = "card0/HDMI-A-1" to use another one.`). The menu writes the bare name when one card has the name, and the prefixed form when two or more cards have it.

**The cards of a Pi.** On a Pi 3 and a Pi 4 one card (`vc4`) has every connector. On a Pi 5 the HDMI ports are on the `vc4` card, and composite is on a card of the RP1 (`drm-rp1-vec`) (LIKELY: the RP1 has its own DRM drivers, and `machine.rs` already tells a Pi 5 by them). The names of a Pi come from the model (1.3), so the menu writes the bare name. A prefix on a Pi is valid when it names a card that has the name; then the run opens that card. When no card has the name (a name of the other state, which the include brings), a prefix is valid when it names a card of the machine, and `Applied.open` is `Named` with no card: the run looks the name up when it opens. A card number can change when a GPU is added or removed: a prefix that names no card is the refusal "not a connector of this machine" (2.4).

### 1.3 The facts of the machine

`MachineFacts` is what the start reads before it decides. A test makes it by hand.

| Fact | Source | Values |
| --- | --- | --- |
| `model` | `/proc/device-tree/compatible`, the model table below | `Pc`, `Pi3`, `Pi4`, `Pi5`, `OtherArm` (the Zero 2 W, the QEMU `virt` board, any other ARM board) |
| `connectors` | the connectors of the launcher's cards (ADR 0028), in card order | the card name, then the connector names, with their kind and status |
| `hat` | `/proc/device-tree/hat/uuid` and `product` (VERIFIED: the HAT device tree guide says that the firmware fills `/hat`) | `None`, `RgbDual`, `RgbDual2`, `Other(uuid)`, `Unreadable(why)` (rgb-boards 7.2) |
| `include` | the directive lines of `neptron-output.txt` | text |
| `dev_variant` | a build flag of the development image | bool |

`MachineClass` (`Pi3` for every ARM board that is not known) is not enough: the QEMU aarch64 image and the Zero 2 W are `Pi3` and must never get a board. So the model comes from the device tree.

**The model table.** `compatible` is a list of strings, each ended by a NUL byte. The model is the first entry of the table that equals any string of the list. The table holds the root `compatible` of every device tree that `post-image.sh` ships (VERIFIED: the seven `.dts` files at the pinned kernel):

| Device tree | Root `compatible` | Model |
| --- | --- | --- |
| `bcm2710-rpi-3-b` | `raspberrypi,3-model-b`, `brcm,bcm2837` | `Pi3` |
| `bcm2710-rpi-3-b-plus` | `raspberrypi,3-model-b-plus`, `brcm,bcm2837` | `Pi3` |
| `bcm2710-rpi-zero-2-w` | `raspberrypi,model-zero-2-w`, `brcm,bcm2837` | `OtherArm` |
| `bcm2711-rpi-4-b` | `raspberrypi,4-model-b`, `brcm,bcm2711` | `Pi4` |
| `bcm2712-rpi-5-b` | `raspberrypi,5-model-b`, `brcm,bcm2712` | `Pi5` |
| `bcm2712d0-rpi-5-b` | `raspberrypi,5-model-b`, `brcm,bcm2712` (it includes `bcm2712-rpi-5-b.dts` and sets no root `compatible`) | `Pi5` |
| `bcm2712-d-rpi-5-b` | `raspberrypi,5-model-b`, `brcm,bcm2712` (it includes `bcm2712-rpi-5-b.dts` and sets no root `compatible`) | `Pi5` |

The table matches whole strings, never a prefix: `raspberrypi,3-model-b` does not match `raspberrypi,3-model-b-plus`, so each has its own row. `brcm,bcm2837` alone is not a model: the Zero 2 W has it too. A machine with no `/proc/device-tree` is a `Pc`. Any other list is `OtherArm`.

Tests (tier 1): each row with a fixture file in `apps/neptron/tests/fixtures/compatible/`, the exact bytes of the property (the strings and their NUL bytes), one file for each shipped tree; a list with the strings in another order; an empty file; a file with no final NUL; the QEMU `virt` list (`linux,dummy-virt`). `check-device-trees.sh` already loops over the three Pi 3 trees (3 B, 3 B+, Zero 2 W) and the three Pi 5 trees. T117 adds to it one check: the root `compatible` of each shipped `.dtb`, read with `fdtget`, equals its fixture. A kernel update that changes a string then fails the image check, not a user's boot.

The connector names of a Pi are fixed per model, because the firmware shows only the connectors of one state (a Pi 4 on composite shows no HDMI): Pi 3: `HDMI-A-1`, `Composite-1`. Pi 4 and Pi 5: `HDMI-A-1`, `HDMI-A-2`, `Composite-1`. `DPI-1` is never a value: a board is named by the board.

### 1.4 `validate`

```text
validate(choice: &VideoChoice, facts: &MachineFacts) -> Result<Applied, Refusal>
```

`Applied` is the form that the start and the menu use:

| Field | Meaning |
| --- | --- |
| `open` | `Rule` (the output rule of the machine), or `Named { card, connector }`, or `Dpi { card }` (the `DPI` connector of the board) |
| `include` | the accepted forms of `neptron-output.txt` for this choice on this model (3.3): one exact text to write, and the list of the directive line sets that count as "already right" (the Pi 4 `auto` accepts the empty form and the composite form). None on a PC |
| `monitor_class` | `None`, or the class of the monitor answer (4.3) |
| `default_preset` | the preset that `display.monitor = "auto"` gives with a board: `generic_15`, `arcade_15_31` or `pc_31_120` |
| `interlace` | false when the pins of the board do not allow it (4.2), else the value of the capability table |
| `sync` | `Separate`, or `Composite` (custom only). It becomes a capability of the `DPI` connector for `neptron_safety::validate` (4.2) |
| `audio` | the sound route of section 6 |
| `notices` | the notices of a valid choice (4.6): untested board, 12-bit colour on a Pi 5, the serial console of the development image, an RGB Dual found or not found, a connector name on two cards |

`Refusal` carries the key, the value, the reason and the allowed values, so the notice (2.4) and the disabled menu entry use the same text.

The rules, in order:

1. `Auto`: always valid, on every machine, with every fact. `open` is `Rule`, and the include is the `auto` form, which drives no GPIO pin (3.3). `auto` never gives a board, also with an RGB Dual found. With `hat = RgbDual`, `notices` gets `This Pi has a Recalbox RGB Dual. To use it, choose RGB-Dual in Video output.` (decision 10).
2. `Connector { card, name }`: valid when the name is a connector of the model (Pi) or of a card (PC), with the card rule of 1.2. A name that no card shows on a PC is refused, with the names that exist. On a Pi a name of the other state is valid: the include brings that state.
3. `Board` or `Custom` on a `Pc` or `OtherArm`: refused, "needs a Raspberry Pi 3, 4 or 5".
4. The monitor answer. `Vga666` or `Custom` with no answer: refused. `RgbDual` with no answer, or with `15-31khz`: refused; it takes `15khz` or `31khz` (decision 11). `Pi2Scart` and `RgbPi` with an answer other than `15khz`: refused.
5. `RgbDual` with `hat` `None` or `Other`: valid, with the notice `NEPTRON did not find an RGB Dual. It uses RGB-Dual as you chose.` (decision 12). The pins and the timing are the same as with the board found. With `hat = Unreadable` (a `product` or `uuid` of `/hat` that is there and cannot be read), the RGB Dual is valid with no such notice, and every other board is refused with `NEPTRON cannot read which board is fitted. Only RGB-Dual is allowed.`: the HAT can be an RGB Dual. The start logs the path and the error.
6. `Custom`: each value in its list (2.3), then the cross checks of 2.3.
7. The restart kind is not part of `validate`. `restart_kind(applied, facts)` gives `Machine` when the directive lines of `facts.include` are not one of the accepted forms of `applied.include`, else `App`. On a PC it is always `App`.

So the only ways to drive the GPIO pins are a board or custom value in `[video] output`, written by the user or by a confirmed pick. Every error, every recovery and every missing file gives `auto`, and `auto` drives no pin. A test asserts that `validate(Auto, facts)` gives an include with no `dtoverlay` line for every model and every HAT state.

### 1.5 One code path

| Caller | What it does with `validate` |
| --- | --- |
| The start (`prestart`, before the display opens) | Reads `[video]`, validates, writes the include and restarts the machine when its text differs, else opens `applied.open` |
| The Video output row | Validates each entry to enable or disable it, with the refusal as the reason. A pick validates again, asks the confirm, writes `[video]`, writes the include, restarts with `restart_kind` |
| The power-on recovery | Validates `Auto`, then the same write and restart |
| The screen simulator and the tests | Call `validate` with made facts |

## 2. The file

### 2.1 Where

`neptron.toml` at the root of the FAT boot partition, on the PC image and on the Pi image. Today the file is an inbox: its values are copied into `global.toml` once, when its hash changes (`docs/spec/raspberry-pi.md`, "`neptron.toml` on the boot partition"). The `[video]` section is not an inbox. It is the setting itself: NEPTRON reads it at every start and writes it from the menu. The other sections stay an inbox.

### 2.2 The keys

```toml
[video]
output  = "auto"     # see the values below
monitor = "15khz"    # only with output = "vga666", "rgb-dual" or "custom"

[video.custom]       # only read with output = "custom"
format  = "rgb666"
# the other keys of 2.3
```

| Key | Values | Default | When |
| --- | --- | --- | --- |
| `output` | `auto`, a connector name of the machine with an optional card prefix (1.2), `vga666`, `pi2scart`, `rgb-pi`, `rgb-dual`, `custom` | `auto` | Always |
| `monitor` | `15khz`, `15-31khz`, `31khz` | none | Required with `vga666` and `custom`. Required with `rgb-dual`, as `15khz` or `31khz`. Allowed as `15khz` with `pi2scart` and `rgb-pi`. An error with any other output |
| `[video.custom]` | the keys of 2.3 | | Checked only with `output = "custom"`. With another output the table can stay, so the user keeps the values for later |

Every value is a quoted string. A file with no `[video]` section, or no `output` key, means `auto`.

### 2.3 The custom values

The DPI pins have a fixed function on each SoC (GPIO 0 pixel clock, GPIO 1 data enable or composite sync, GPIO 2 vertical sync, GPIO 3 horizontal sync, colour from GPIO 4; VERIFIED: `bcm270x.dtsi`, `rp1.dtsi`, `rp1_dpi_pio.c`). So the custom choice can vary only what the overlay `vc4-kms-dpi-generic` and the drivers vary (VERIFIED: the overlay source and README; `vc4_dpi.c`; `rp1_dpi.c`). The timing is not a custom value: it comes from the monitor answer (4.2). Backlight, rotation and the panel size of the overlay have no use on a CRT.

| Key | Values | Default | What it sets |
| --- | --- | --- | --- |
| `format` | `rgb666`, `rgb666-padhi`, `bgr666`, `bgr666-padhi`, `rgb565`, `rgb565-padhi`, `rgb888`, `bgr888` | none: required | The bus format and the pin group of the overlay. `rgb666` is "mode 5" (VGA666 wiring), `rgb666-padhi` is "mode 6" (RGB-Pi wiring) |
| `rgb_order` | `rgb`, `bgr`, `grb`, `brg` | `rgb` | The overlay parameter `rgb-order` (the four values that both drivers read; VERIFIED: `vc4_dpi.c`, `rp1_dpi.c`) |
| `sync` | `separate`, `composite` | `separate` | `separate`: horizontal sync on GPIO 3, vertical sync on GPIO 2. `composite`: negative composite sync on GPIO 1 (the `CSYNC` and `NCSYNC` flags of each mode; VERIFIED: `vc4_dpi.c`, `rp1_dpi_pio.c`) |
| `sync_polarity` | `monitor`, `negative`, `positive` | `monitor` | `monitor`: the pins carry the polarities of the monitor profile, as on every analog output. `negative` or `positive`: the board needs this polarity on its pins, so only profiles whose ranges all have it are allowed |
| `id_pins` | `free`, `video` | `free` | `free`: GPIO 0 and 1 are not driven (the NEPTRON pin overlay, 3.4). `video`: GPIO 0 carries the pixel clock and GPIO 1 the data enable or the composite sync |
| `clock_edge` | `rising`, `falling` | `rising` | The overlay parameter `pixclk-invert`. It matters only with `id_pins = "video"` |
| `data_enable` | `high`, `low` | `high` | The overlay parameter `de-invert`. It matters only with `id_pins = "video"` and `sync = "separate"` |
| `audio` | `jack`, `gpio18-19`, `gpio12-13`, `none` | `jack` on a Pi 3 and 4, `none` on a Pi 5 | Section 6 |

The cross checks, each a refusal with its own text:

- `format = "rgb888"` or `"bgr888"` with `id_pins = "free"`: the 24-bit pin group uses GPIO 0 to 27, and no group leaves GPIO 0 and 1 free on a Pi 3 or 4 (VERIFIED: `bcm270x.dtsi` has no 24-bit `gpio2` group).
- `sync = "composite"` with `id_pins = "free"`: composite sync is on GPIO 1.
- `sync = "composite"` with a monitor answer other than `15khz`.
- `sync_polarity` that no profile of the monitor class has.
- `audio` on pins that the format uses: `gpio18-19` with `rgb666`, `bgr666`, `rgb565`, `rgb888`, `bgr888`; `gpio12-13` with every format.
- `audio = "jack"`, `"gpio18-19"` or `"gpio12-13"` on a Pi 5: the Pi 5 has no jack, and its only PWM pins (GPIO 12 and 13) carry colour in every format (VERIFIED: the `audremap-pi5` README entry, the `rp1.dtsi` groups).

A valid custom choice on a Pi 5 with `rgb666`, `bgr666`, `rgb565` or `rgb565-padhi` adds the 12-bit colour notice (4.6). The pin set of each format is a table of the code, from `bcm270x.dtsi` and `rp1.dtsi`; a test holds it to those files.

### 2.4 Errors

The rule: an error never guesses. Any error in the `[video]` section makes that start use `auto`. NEPTRON writes nothing to the file. A notice in the first run of the boot says what is wrong, at which line, for which key, and which values are allowed, and the log has the same line. The next start reads the file again, so a fixed file works at once.

`auto` and not "the last good choice": the user who edits the file has changed something, often the monitor. The last good choice can send a 31 kHz board timing to a 15 kHz tube that the user has just connected. `auto` never drives the GPIO pins (1.4, rule 1), also with an RGB Dual fitted.

| Case | Notice (one line, kind Warning) |
| --- | --- |
| The file does not parse | `neptron.toml does not parse (line 7: expected "="). The video output is auto.` (The inbox already says "No setting changes.") |
| An unknown key in `[video]` | `neptron.toml, line 4: [video] monitr is not a key. Allowed: output, monitor, custom. The video output is auto.` |
| An unknown key in `[video.custom]` | `neptron.toml, line 9: [video.custom] colour is not a key. Allowed: format, rgb_order, sync, sync_polarity, id_pins, clock_edge, data_enable, audio. The video output is auto.` |
| A value that is not a string | `neptron.toml, line 3: [video] output must be text in quotes, such as "auto". The video output is auto.` |
| An unknown value | `neptron.toml, line 3: output = "vga66" is not an output of this machine. Allowed: auto, HDMI-A-1, Composite-1, vga666, pi2scart, rgb-pi, rgb-dual, custom. The video output is auto.` |
| A board on a PC | `neptron.toml, line 3: output = "vga666" needs a Raspberry Pi 3, 4 or 5. Allowed here: auto, VGA-1, HDMI-A-1. The video output is auto.` |
| A board on another ARM board | The same text, with the values of that machine |
| A connector that is not on this PC | `neptron.toml, line 3: output = "DP-2" is not a connector of this machine. Allowed: auto, VGA-1, HDMI-A-1. The video output is auto.` |
| A card prefix that names no card, or a card that does not have the name | `neptron.toml, line 3: output = "card2/HDMI-A-1" is not a connector of this machine. Allowed: auto, card0/HDMI-A-1, card1/HDMI-A-1, DP-1. The video output is auto.` (The list gives the prefixed form only of a name that is on two or more cards) |
| A card prefix that is not a card node name | `neptron.toml, line 3: output = "gpu1/HDMI-A-1": the part before "/" must be a card, such as card0. The video output is auto.` |
| `DPI-1` | `neptron.toml, line 3: output = "DPI-1" is the connector of an RGB board. Name the board: vga666, pi2scart, rgb-pi, rgb-dual or custom. The video output is auto.` |
| No monitor for a VGA666 or custom | `neptron.toml, line 3: output = "vga666" needs a monitor line. Allowed: 15khz, 15-31khz, 31khz. The video output is auto.` |
| No monitor for an RGB Dual | `neptron.toml, line 3: output = "rgb-dual" needs a monitor line. Allowed: 15khz, 31khz. The video output is auto.` |
| A monitor that the output does not take | `neptron.toml, line 4: monitor = "31khz" is not allowed with output = "pi2scart". Allowed: 15khz, or no monitor line. The video output is auto.` With `rgb-dual`: `... monitor = "15-31khz" is not allowed with output = "rgb-dual". Allowed: 15khz, 31khz. ...` With a connector or `auto`: `neptron.toml, line 4: monitor = "15khz" is not allowed with output = "HDMI-A-1". The video output is auto.` (T117 adds the sentence `monitor is only for vga666, rgb-dual and custom.` before the last one) |
| `video` is a value or a list, not a section | `neptron.toml, line 1: video must be a section, written [video]. The video output is auto.` |
| A custom value out of its list | `neptron.toml, line 10: [video.custom] format = "rgb555" is not allowed. Allowed: rgb666, rgb666-padhi, bgr666, bgr666-padhi, rgb565, rgb565-padhi, rgb888, bgr888. The video output is auto.` |
| A custom key missing | `neptron.toml: [video.custom] needs format. Allowed: ... The video output is auto.` |
| A custom cross check | `neptron.toml, line 12: [video.custom] audio = "gpio18-19" uses pins of format = "rgb666". Allowed: jack, none. The video output is auto.` |
| Both `[display] output` and `[video] output` | Info, no change of choice: `neptron.toml, line 2: [display] output is the old place of this key. [video] output is used.` |

**The texts before T117.** T123 has no board. Until T117: the allowed values of an unknown value and of a connector that is not on this machine are `auto` and the connector names (on a Pi 3: `Allowed: auto, HDMI-A-1, Composite-1.`); a board value such as `vga666` is "not an output of this machine" on a Pi and "not a connector of this machine" on any other machine; every `monitor` line is the error of a connector or `auto` above. T117 adds the board values to the allowed lists (in the order of the menu), the texts of "A board on a PC", "No monitor" and "A monitor that the output does not take" with a board, and the custom rows. The `DPI-1` text names the boards already, in T123 too.

A notice is at most one line in the notice area; a longer text goes to the log in full and the notice ends with "See the log." The order of the allowed values is the order of the menu.

A file that the start cannot read (missing, too large, not UTF-8) gives `auto` with the existing notice of the inbox. A missing file needs no notice: `auto` is its meaning.

### 2.5 The file and the menu

There is one store: `[video]` in `neptron.toml`. The menu writes it; a hand edit writes it; the start reads it. So:

- The last write wins, by whoever. A user who edits the file on another computer after the menu wrote a value gets the edit at the next start. Nothing compares times, and nothing merges.
- The menu writes only the keys it changes, with `toml_edit`, so comments, order, other sections and the `[video.custom]` table stay as the user wrote them. A pick of a connector or `auto` removes `monitor`. A pick of a board writes `output` and `monitor`. A value that is there keeps its spaces and its comment; a missing `[video]` section is added at the end of the file; a key that is new in a section comes right after its header. A byte order mark stays. A file with any `\r\n` line end gets `\r\n` on every line. A file whose keys already have the values of the pick (`'auto'` and `"auto"` are the same value) is not written, and its `.bak` does not change.
- The writer refuses, with nothing written: a file that does not parse (`Fix neptron.toml first (line 7).`), `video` that is not a section (`Fix neptron.toml first: video must be a section, written [video].`), and a table under `output` or `monitor` (`Fix neptron.toml first: [video] output must be text in quotes.`).
- The menu writes nothing when the file does not parse: the pick is disabled with "Fix neptron.toml first (line 7)." `toml_edit` cannot keep a file that it cannot read, and NEPTRON does not replace a user's file.
- A pick with no `neptron.toml` on the partition (the user deleted it) creates the file from the shipped template of 2.7, which the image keeps as `/usr/share/neptron/neptron.toml` (the Pi text or the PC text), and then sets the keys of the pick in it. The recovery does not create a file (5.5): a missing file means `auto` already.
- Before each NEPTRON write of an existing `neptron.toml`, the writer copies the file as it is to `neptron.toml.bak`, through `neptron.toml.bak.tmp`, `fsync` and rename. There is one `.bak`; each write replaces it. A user who does not like a menu write finds the old text there. A failed copy stops the write, with the notice of 3.6.
- An empty `neptron.toml`, or one that holds only white space, is a missing file. A cut in the rename can leave one (3.7). A pick creates it from the template with no copy to the `.bak`, the recovery leaves it as it is, and the migration writes nothing. As its own guard, the copy never replaces `neptron.toml.bak` with an empty text: the `.bak` keeps the last text of the user.
- The inbox hash must not see a menu write, or the next start would copy the inbox values of the file again over newer menu values. So the inbox keeps a fingerprint of its own values only: the SHA-256 of the sorted lines `key=value` of the global keys that the file sets, except `display.output`, in `/state/neptron-inbox.sha256`. A write of `[video]` does not change it. `display.output` is left out because the migration (2.6) removes `[display] output` from the file: with the key in the fingerprint, that removal would start a new import, and a cut between the write of the file and a new fingerprint would copy the file again over newer menu values. The inbox still copies `display.output` into `global.toml` as before. The old `/state/neptron.toml.sha256` stays as it is and is read once (2.6).
- `display.output` stays in the schema (formats are append-only) as the key of the Video output row. The crawler finds the row by it. Its value is read from `[video]`, not from `global.toml`, and the protocol keeps refusing it.

### 2.6 Migration from 0.1, with no break

0.1 has three places for the output: `display.output` in `global.toml`, the inbox key `[display] output` of `neptron.toml`, and on a Pi 4 the content of `neptron-output.txt`. The definition also names `pi_dac`. The first start of the new version, in `prestart`, before the display opens, runs the steps below.

A file that does not parse stops the migration before step 1 (decision 14). That start uses `auto` with the notice of 2.4, and NEPTRON writes nothing: no fingerprint, no `[video]`, no unset in `global.toml`. `display.output` of `global.toml` is not used for that start either, so the file error and the result are the same as after the migration. Each later start tries again, and the first start that finds a file that parses runs every step. A missing file is a file with no keys: the migration runs, and step 5 writes nothing to the file (it does not create one); `display.output` of `global.toml` then stays the choice until the user picks an output, which creates the file (2.5).

1. **The inbox fingerprint.** No `/state/neptron-inbox.sha256`, and the old `/state/neptron.toml.sha256` equals the SHA-256 of the file now: the file is imported already. Write the new fingerprint, copy nothing. Else the inbox runs as today and writes the new fingerprint.
2. **The output.** When `[video] output` is in the file, it wins, and the old places are not read.
3. Else, when `[display] output` is in the file: it is newer than `global.toml` when the step 1 found the file not imported yet; then its value is the choice. Else `display.output` of `global.toml` is newer, and its value is the choice.
4. Else `display.output` of `global.toml`, when it is not `auto`.
5. NEPTRON writes the choice of step 3 or 4 to `[video] output` (2.5), removes `[display] output` from the file, and only after that unsets `display.output` in `global.toml`. A cut between the two writes leaves both; the next start finds `[video] output` and finishes the unset. A write that fails keeps the old places, uses the value for this start, and tries again at the next start.

The rules as built, in the order of the code:

- R1. A file that does not parse, cannot be read, is too large or is not UTF-8 stops the migration: nothing is written, and the start uses `auto` through the file. An error in `[video]` (2.4) also moves nothing: the start uses `auto`, and the old places stay. The migration uses the same check as the start (`choose`), so a `monitor` line with no `output` is an error here too. A write of the migration never changes `monitor`. A `[display] output` that is not text counts as absent.
- R2. `[video] output` in the file: it wins. `display.output` in `global.toml` is unset when it is there, or when the inbox of this start copies it from `[display] output` (a fresh file with both places).
- R3. Else `[display] output` in the file: the file value is the choice when the inbox found the file not imported yet, or when `display.output` of `global.toml` is unset; else the value of `global.toml` is the choice, `auto` too. It is written to `[video] output`, `[display] output` is removed, then `display.output` is unset.
- R4. Else `display.output` of `global.toml` other than `auto`: it is written to `[video] output`, then unset. An explicit `auto` is unset with no write.
- R5. A missing file: nothing is written and nothing is unset; `display.output` of `global.toml` stays the choice (`auto` when unset).

The order of the effects is fixed: the inbox copy, the inbox fingerprint, the write of the file, the unset of `display.output`. The file is written only when the inbox marks are current (the fingerprint is stored, or was equal already), so the changed file never starts a new import. The inbox copies `display.output` into `global.toml` with the other values, so a cut after the fingerprint reads correctly: at the next start the file is not new, and `global.toml` holds the value of the file. A test cuts every start state after each effect and checks the next start.

A side effect: after the migration, a hand edit of only `[display] output` starts no import, because the fingerprint leaves the key out. It still wins when `[video] output` is absent and `display.output` of `global.toml` is unset (R3), which is the state after a migration.
6. **`[display] pi_dac`.** `none` needs nothing. Any other value gives the Info notice `neptron.toml, line 5: [display] pi_dac is replaced by [video] output. It is ignored.` NEPTRON does not move it: 0.1 accepted only `none`, and a VGA666 needs a monitor answer that `pi_dac` never had.
7. **`neptron-output.txt` of a Pi 4.** Its old content (`enable_tvout=1` and `dtparam=composite`) has the same directive lines as the new composite include (3.3). The comparison of 1.4 reads only directive lines, so a 0.1 Pi 4 on composite needs no restart.

The migration is a pure function with a test for each row. A downgrade to 0.1 reads `display.output` from `global.toml` again, where it is unset (`auto`), and imports the file once (its old hash file no longer matches after a menu write).

### 2.7 Examples

The shipped file (T123 writes it). The Pi file and the PC file differ in the list of values, in the "No picture?" paragraph (5.2), and in the inbox keys of `[display]`. The image has one source for each text: `os/board/rpi/neptron.toml` and `os/board/pc/neptron.toml`. The image build copies that file to the boot partition of the new image and to `/usr/share/neptron/neptron.toml`, the template of 2.5. A test of the app holds each file byte for byte to the text below.

**An existing file.** No step of the image writes `neptron.toml` on a machine. The file of the template goes only into the boot partition of a new image, which `genimage` makes from nothing; a user who writes a new image to the card chose to replace the whole card. No init script and no tool of the image writes `neptron.toml`: `S07neptron-boot` only checks the partition and removes a leftover temporary file (3.6). Only the frontend writes the file (3.6), and it makes a file from the template only when there is no `neptron.toml` or the file is empty (2.5). An xtask test holds the scripts of the image to this rule. An update of the image in place (A/B, after 0.1) writes the root partition only, so a user's `neptron.toml` stays as it is; the new template reaches only a file that a pick creates.

The text of the PC:

```toml
# NEPTRON settings on the boot partition. This partition is FAT32: edit it
# on any PC.
#
# [video] is the video output. NEPTRON reads it at every start, and the
# Video output row of the Display page writes it. Use the same values as
# the menu.
#
# No picture? Turn the PC on. When the Caps Lock light of the keyboard
# comes on, hold Right Shift and Enter (or Select and Start on a
# controller) for 5 s, until the Caps Lock light blinks. The output is
# auto again. NEPTRON starts again when that is necessary.
# With a controller only: hold Select and Start from power-on until a
# picture comes. On a slow PC this can take a minute. Or start
# the hold about 30 s after power-on: this works when NEPTRON starts
# between 15 s and 30 s after power-on, which is not sure on every PC.

[video]
# output = "auto"
#   auto        the first connector with a display, by the output rule
#   VGA-1       a connector by its name, such as VGA-1, DVI-I-1, HDMI-A-1
#               or DP-1. The Video output row lists the connectors.
#   card1/VGA-1 a connector of one card, when two cards have the name

[display]
# monitor = "auto"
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
# orientation = "0"   # 0 | 90 | 180 | 270
```

The text of the Pi:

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

[display]
# tv       = "auto"     # auto (NTSC) | ntsc | ntsc_j | ntsc_443 | pal_60 | pal_m | pal | pal_n | secam | mono_60 | mono_50
# tv_width = "aspect"   # aspect | integer | fill
# orientation = "0"     # 0 | 90 | 180 | 270
```

The Pi text offers no value that this version refuses. Until T117 every board value and every `monitor` line is an error (the texts before T117, 2.4), so the Pi text has no board line and no `monitor` example. T117 adds them in the same change as its code: the board values in the order of the menu, and the `monitor` example with a comment that says it goes only together with a board value of `output`.

One example for each machine and board:

| Machine | `[video]` | Result |
| --- | --- | --- |
| PC | `output = "VGA-1"` | VGA-1, NEPTRON restart from the menu |
| PC | `output = "auto"` | The PC output rule |
| PC, two GPUs | `output = "card1/HDMI-A-1"` | HDMI-A-1 of the second card; `HDMI-A-1` alone takes the first card, with a notice |
| Pi 3 | `output = "Composite-1"` | Composite also with an HDMI display; no machine restart (the include is empty) |
| Pi 4 | `output = "Composite-1"` | The Pi 4 composite include; one machine restart when the include was empty |
| Pi 5 | `output = "HDMI-A-2"` | HDMI1; no machine restart |
| Pi 4 | `output = "vga666"`, `monitor = "15khz"` | VGA666 at 15 kHz, `generic_15` |
| Pi 3 | `output = "vga666"`, `monitor = "31khz"` | VGA666 to a PC monitor, `pc_31_120` |
| Pi 5 | `output = "vga666"`, `monitor = "15-31khz"` | `arcade_15_31`, with the 12-bit colour notice |
| Pi 4 | `output = "pi2scart"` | 15 kHz, `generic_15`, sound on the jack |
| Pi 3 | `output = "rgb-pi"` | 15 kHz, `generic_15`, sound on GPIO 18 and 19 |
| Pi 5 | `output = "rgb-pi"` | 15 kHz, full 18-bit colour, no sound from the board |
| Pi 4 | `output = "rgb-dual"`, `monitor = "15khz"` | 15 kHz, `generic_15`, sound on GPIO 18 and 19 |
| Pi 4 | `output = "rgb-dual"`, `monitor = "31khz"` | 31 kHz on its VGA plug, `pc_31_120` |
| Pi 4, RGB Dual fitted | `output = "auto"` | HDMI or composite by the rule, never the board; the row marks the RGB Dual "found", with a notice |

A full custom example, a home-made SCART board wired as an RGB-Pi, with composite sync from the Pi on GPIO 1:

```toml
[video]
output  = "custom"
monitor = "15khz"

[video.custom]
format        = "rgb666-padhi"
rgb_order     = "rgb"
sync          = "composite"
sync_polarity = "negative"
id_pins       = "video"
clock_edge    = "rising"
data_enable   = "high"
audio         = "gpio18-19"
```

## 3. How a choice becomes real

### 3.1 The PC

No boot file. The applied form opens the named connector, or runs the rule. A change from the menu restarts NEPTRON: the frontend removes `run/output`, so the next run chooses as the first run of a boot does, and exits with the relaunch code 75. The launcher holds every card (ADR 0028), so any connector of any card can open in the next run.

### 3.2 `config.txt`

`config.txt` is a fixed file of the image. NEPTRON never edits it. Three changes, all in T123 except the first:

1. **No HAT overlay (T117).** The first directive line of `config.txt`, before any other `dtoverlay` or `dtparam`, is `dtoverlay=` with no value. The firmware then loads no overlay from a HAT EEPROM (VERIFIED: `config_txt` documentation, `dtoverlay`: "If used before any other dtoverlay or dtparam setting, it prevents the loading of any HAT overlay"). Reason: the RGB Dual EEPROM names the overlay `recalboxrgbdual` (VERIFIED: `hat_map.dtb` of the Recalbox project maps its UUID to that overlay; its README says the overlay "is automatically loaded from the eeprom"). That overlay needs an out-of-tree bridge driver. With no driver, the `vc4` DPI component waits for a bridge that never comes, and `vc4` binds only when all its components bind, so HDMI goes too (LIKELY: `vc4` component binding). And it would drive the pins whatever the row says. The firmware still fills `/proc/device-tree/hat` (UNVERIFIED with `dtoverlay=`; checklist).
2. **The include in every model.** `[pi3]` and `[pi5]` get `include neptron-output.txt` right after their `dtoverlay=vc4-kms-v3d...` line, as `[pi4]` has it today. The rule: in each of `[pi3]`, `[pi4]` and `[pi5]`, the `include` line is the last directive line of the section, and the line before it is the `dtoverlay=vc4-kms-v3d...` line. A `dtparam` of the include then sets a parameter of `vc4-kms-v3d`, and a later line of the section cannot undo the include. `.github/check-pi-image.sh` checks the rule on the image (both variants): for each of the three sections, the last directive line is `include neptron-output.txt`, and the directive line before it starts with `dtoverlay=vc4-kms-v3d`. The fixed lines keep `,composite` on the Pi 3 and the Pi 5. A board turns composite off with `dtparam=composite=off` in the include: on the Pi 3 the override `composite = <0>, "=11"` disables fragment 11 with a false value, and on the Pi 5 `composite = <&frag13>, "status"` sets the node to `disabled` (VERIFIED: the two overlay sources, and the fragment rules of `configuration/reference.adoc`: "`=<n>` Enable fragment `<n>` if the assigned parameter value is true, otherwise disable it"). On the Pi 4 the override is `"!1"` to `"!4"` plus the VEC fragments, so a false value gives the HDMI state, which is its default (VERIFIED: `vc4-kms-v3d-pi4-overlay.dts`). So `dtparam=composite=off` is safe on every model. That an included `dtparam` reaches the overlay is UNVERIFIED on a Pi 3 and 5 (the Pi 4 line of S09 is the same check).
3. **The development variant.** `post-image.sh` no longer appends `config-dev.txt` at the end. It puts `enable_uart=1` in the common part, and `dtoverlay=disable-bt` in each model section after `dtparam=audio=on` and before the `vc4-kms-v3d` line. So the include stays the last directive of its section, and its `enable_uart=0` (3.5) comes after `enable_uart=1`.

The exact order of the directive lines of the development image (comments left out; the release image is the same with no `enable_uart=1` and no `disable-bt` lines):

```text
dtoverlay=
arm_64bit=1
kernel=Image
disable_splash=1
disable_fw_kms_setup=1
enable_uart=1
[pi3]
core_freq_fixed=1
dtparam=audio=on
dtoverlay=disable-bt
dtoverlay=vc4-kms-v3d,composite
include neptron-output.txt
[pi02]
core_freq_fixed=1
dtoverlay=disable-bt
dtoverlay=vc4-kms-v3d,composite
enable_tvout=1
[pi4]
dtparam=audio=on
dtoverlay=disable-bt
dtoverlay=vc4-kms-v3d-pi4
include neptron-output.txt
[pi5]
dtoverlay=vc4-kms-v3d-pi5,composite
include neptron-output.txt
[all]
```

`dtoverlay=` is first. `dtparam=audio=on` comes before every overlay of its section, so it sets the parameter of the base tree. `dtoverlay=disable-bt` comes after it and before `vc4-kms-v3d`, so the `dtparam` lines of the include reach `vc4-kms-v3d` and not `disable-bt`. The Pi 5 gets no `disable-bt`: it is an overlay of the older boards (the comment of `config-dev.txt` today). `check-device-trees.sh` applies the development order too: for each model, the base tree, then `disable-bt` where the section has it, then `vc4-kms-v3d`, then each include form. `.github/check-pi-image.sh` checks this order on the development image, line by line.

`disable-bt` claims no pin for the PL011 in the kernel, and a board form takes GPIO 14 and 15 with `enable_uart=0` and its DPI pin group: see 3.5.

The Zero 2 W (`[pi02]`) gets no include: it is no target, and `validate` offers it no board.

### 3.3 `neptron-output.txt`

The include. One file for every model, written by NEPTRON. Its first lines are comments; only the directive lines count (1.4). The include holds no text of the user: the comment line takes the value from the connector table of the model (`auto` or a connector name, with no card prefix), and the directive lines come from the presets. The image ships it empty. A missing, empty or damaged file gives the state of today: HDMI on a Pi 4, HDMI and composite on a Pi 3 and 5, never a board.

| Choice | Pi 3 | Pi 4 | Pi 5 |
| --- | --- | --- | --- |
| `auto`, `HDMI-A-n` | empty | empty (the Pi 4 `auto` rule of S09 can write the composite form) | empty |
| `Composite-1` | empty | `enable_tvout=1`, `dtparam=composite` | empty |
| a board, custom | `dtparam=composite=off`, then the board lines | `dtparam=composite=off`, then the board lines | `dtparam=composite=off`, then the board lines |

On a Pi 4, `auto` accepts the empty form and the composite form, so `auto` needs no restart in either state; a board form under `auto` goes back to empty (the recovery case). On a Pi 3 and 5 the output rule chooses between HDMI and composite with no restart, so every connector choice has the empty form. So `Applied.include` is "this exact text, or one of these accepted forms": the start compares the directive lines of the file with each accepted form, and writes the exact text only when none matches.

Every board form starts with `dtparam=composite=off` on every model, the Pi 4 too, where it gives the HDMI state that is already its default. So the board forms are the same text on every model, and a card moved between models never boots a board with the VEC on.

The board lines, from the presets of 3.4 and the timing of the monitor answer (4.2). The stored text for a VGA666 at 15 kHz, the same on a Pi 3, 4 and 5:

```text
# Written by NEPTRON from [video] in neptron.toml at each change.
# Do not edit: NEPTRON writes it again at the next start.
# output = "vga666", monitor = "15khz"
dtparam=composite=off
dtoverlay=vc4-kms-dpi-generic
dtparam=bus-format=0x1009
dtparam=clock-frequency=6560000
dtparam=hactive=320
dtparam=hfp=14
dtparam=hsync=31
dtparam=hbp=52
dtparam=vactive=240
dtparam=vfp=3
dtparam=vsync=3
dtparam=vbp=16
dtparam=hsync-invert
dtparam=vsync-invert
dtoverlay=neptron-dpi-pins,rgb666-gpio2
```

`dtparam=bus-format=0x1009` is the format line: `MEDIA_BUS_FMT_RGB666_1X18`, the "mode 5" wiring of the VGA666 and the Pi2SCART. It is also the default of the overlay (VERIFIED: `bus-format = <0x1009>` in `vc4-kms-dpi-generic-overlay.dts`), and the overlay has no `rgb666` parameter. The include writes it so that each form names its format, and a default that changes in a later kernel does not change the board. The other presets write their overlay parameter: `dtparam=rgb666-padhi` (bus format `0x1015`). That parameter also sets a `gpio0` pin group; `neptron-dpi-pins` after it sets the group again.

One parameter per `dtparam` line keeps each line short; a `dtparam` after a `dtoverlay` line sets a parameter of that overlay (VERIFIED: `configuration/reference.adoc`, "they can be specified either on subsequent lines"). The order matters: `dtparam=composite=off` comes before the board overlay, so it reaches `vc4-kms-v3d`; the pin overlay comes after `vc4-kms-dpi-generic`, so its pin group replaces the group of the format.

A card that moves to another model boots one time with the include of the old model. Every form is safe on every model for that boot: the board lines are the same on every model, `dtparam=composite=off` is safe on a Pi 4 (3.2), and `enable_tvout=1` on a Pi 3 is its default (VERIFIED: `config_txt/video.adoc`). On a Pi 5 the effect of `enable_tvout=1` is UNVERIFIED (OP-142, checklist). The first run on the new model validates the choice again and writes the form of the new model.

### 3.4 The board presets

All boards use the overlay `vc4-kms-dpi-generic` on the Pi 3, 4 and 5 (VERIFIED: the research, section 1; the Pi 5 trees map the same pin labels to the RP1). No board needs a driver of its own: NEPTRON commits its own mode, and the panel timing of the overlay is the only listed mode of the `DPI` connector.

| Board | `format` | Pins driven (with `id_pins = "free"`) | Free pins | Sync | Sound, Pi 3 and 4 | Sources |
| --- | --- | --- | --- | --- | --- | --- |
| VGA666 | `rgb666` | GPIO 2 to 21 | 0, 1, 22 to 27 | Separate, to the VGA plug | The jack (PWM on GPIO 40 and 41) | VERIFIED: `vga666` overlays; LIKELY: Recalbox `mode5` |
| Pi2SCART | `rgb666` | GPIO 2 to 21 | 0, 1, 22 to 27 | Separate; the board makes composite sync | The jack, by a short cable to the board | LIKELY: Recalbox `S13crt` maps it to `mode5` |
| RGB-Pi (GPIO cable) | `rgb666-padhi` | GPIO 2 to 9, 12 to 17, 20 to 25 | 0, 1, 10, 11, 18, 19, 26, 27 | Separate; the cable merges it | PWM on GPIO 18 and 19 (`dtoverlay=audremap,pins_18_19`) | VERIFIED: maker README `dpi_output_format=6`; LIKELY: Lakka Pi 5 project |
| RGB-Dual | `rgb666-padhi` | GPIO 2 to 9, 12 to 17, 20 to 25 | 0, 1 (its EEPROM), 10 and 27 (its two switches), 11, 18, 19, 26 (its fan) | Separate; the board makes composite sync for SCART | PWM on GPIO 18 and 19 | VERIFIED: `recalboxrgbdual-overlay.dts` (`vc4-vga666-mode = <6>`, pins 2 to 9, 12 to 17, 20 to 25, audio pins 18 and 19, switches on 10 and 27, fan on 26) |

The research said that the RGB Dual uses mode 5. The Recalbox overlay and driver say mode 6 (`MEDIA_BUS_FMT_RGB666_1X24_CPADHI` when `vc4-vga666-mode` is 6). This spec takes mode 6. The research also named the RGB Dual 2 as the Pi 5 board; Recalbox has a Pi 5 overlay for the first RGB Dual too (`recalboxrgbdual-pi5-overlay.dts`, VERIFIED), so the RGB Dual is offered on the Pi 5. The RGB Dual 2 has another EEPROM and is not found (OP-138). NEPTRON does not read the two switches of the RGB Dual (OP-136) and does not drive its fan (OP-137): GPIO 10, 26 and 27 stay inputs with their default pulls.

**GPIO 0 and 1.** The stock overlay drives GPIO 0 (pixel clock) and GPIO 1 (data enable) with every format: its pin groups are the `gpio0` groups (VERIFIED: the overlay source). These are the HAT EEPROM pins `ID_SD` and `ID_SC`. The firmware reads the EEPROM before Linux, so the pins are free after that, but a board with an EEPROM (the RGB Dual) still has it on those pins. No board of the table needs them. So NEPTRON ships its own overlay `neptron-dpi-pins` (source `os/board/rpi/overlays/neptron-dpi-pins-overlay.dts`, built with `dtc` in the image build). It has one fragment that sets `pinctrl-0` of the `dpi` node, and one parameter for each `gpio2` group: `rgb666-gpio2`, `rgb666-padhi-gpio2`, `rgb565-gpio2`, `rgb565-padhi-gpio2`. The labels exist on the Pi 3 and 4 (`bcm270x.dtsi`) and on the Pi 5 (`bcm2712-rpi-5-b.dts` maps them to the RP1 groups) (VERIFIED). Every preset sets `id_pins = "free"`. Only a custom choice with `id_pins = "video"` uses the stock groups.

**The kernel.** `CONFIG_DRM_PANEL_SIMPLE=y`: the `panel-dpi` connector is a part of `panel-simple`, and `vc4` binds only when the DPI component finds its panel, so a module would hold HDMI back until it loads (LIKELY). `CONFIG_DRM_RP1_DPI=y` and `CONFIG_RP1_PIO=y` together: with the DPI driver built in and PIO a module, `IS_REACHABLE` is false and interlace and composite sync are gone with no message (VERIFIED: `rp1_dpi.c`). `check-kernel-config.sh` requires all three. The vc4 DPI interlace patch (Recalbox `0004-linux-vc4-dpi-enable-interlace.patch`, three deleted lines) is carried as its own commit with `check-kernel-patches.sh`; `interlace` stays `false` on `pi_vc4_dpi` and `pi4_vc4_dpi` (owner decision 5); `docs/spec/rgb-boards.md`, section 8.5, turns it on in the commit that adds the patch.

**The boot partition.** `post-image.sh` adds `overlays/vc4-kms-dpi-generic.dtbo`, `overlays/audremap.dtbo` and `overlays/neptron-dpi-pins.dtbo`. A missing overlay makes the firmware skip the line, so the board gives no picture and nothing is driven (LIKELY: the firmware logs a failed overlay and goes on). `check-device-trees.sh` applies each include form to each base tree, in the release order and in the development order (3.2), and checks: the panel timing, the bus format, the pin group, `rp1_vec` disabled with a board on a Pi 5, fragment 11 disabled on a Pi 3, pixel valve 0 not disabled on a Pi 4, and the root `compatible` of each tree against its fixture (1.3).

### 3.5 The serial console of the development image

The development image turns on the PL011 on GPIO 14 and 15 (`enable_uart=1`, `dtoverlay=disable-bt`). Every board format uses GPIO 14 and 15 for colour (VERIFIED: the pin groups). So in the development image a board form of the include also writes `enable_uart=0`, after the `enable_uart=1` of the common part (3.2), and `validate` adds the notice "The serial console is off while an RGB board is in use. Use SSH."

What `disable-bt` leaves (VERIFIED: `disable-bt-overlay.dts`): it sets `uart0` to `okay`, points its `pinctrl-0` to `uart0_pins`, and empties `uart0_pins` and `bt_pins`, and it points the alias `serial0` to the PL011. So the kernel pin control claims no pin for the PL011; GPIO 14 and 15 get their UART function from the firmware, when `enable_uart=1` (LIKELY: the firmware sets the pin function for the serial console). With `enable_uart=0` read last, the firmware does not set GPIO 14 and 15 (UNVERIFIED), the PL011 still binds with no pins, `console=serial0` writes to no pin, and the DPI pin group takes GPIO 14 and 15. The two facts that need hardware are checklist lines: that `enable_uart=0` after `enable_uart=1` leaves GPIO 14 and 15 to the DPI group, and that the PL011 with no pins does no harm. On a Pi 5 the development image has no `disable-bt`, and `enable_uart=0` keeps the RP1 UART of GPIO 14 and 15 off (UNVERIFIED, same line).

The release image does not turn the UART on, so it has no conflict (VERIFIED: the research, section 5).

### 3.6 Who writes, and when

Only the frontend writes `neptron.toml` and `neptron-output.txt`, in three cases: a pick in the Video output row, the power-on recovery, and the start when the include does not match the choice (a hand edit, a migration, a card on another model). The writer is `pi_output::write` of S09, made general (`boot_write`): the same remount guard, `create_new` temp file, `fsync`, rename, folder sync, remount read-only, and the same leftover rule. Each file has its own temp name: `neptron.toml.tmp`, `neptron.toml.bak.tmp` (2.5) and `neptron-output.txt.tmp`. `S07neptron-boot` checks the partition when any leftover is there, as it does today for the one name.

**The boot partition marker.** Today the writer refuses a folder with no `config.txt` (`FIRMWARE_CONFIG` in `pi_output.rs`): a folder with no marker is the empty mount point, not the partition, and a write there would go to the root file system and be lost. The general writer takes the marker from the platform:

| Platform | Marker file at the root of the boot partition | Source |
| --- | --- | --- |
| Pi | `config.txt` | `os/board/rpi/genimage.cfg`, `FIRMWARE_CONFIG` |
| PC | `bzImage` | `os/board/pc/genimage.cfg`: the kernel file of the partition labelled `NEPTRONBOOT` |

`neptron.toml` is not a marker: the user can delete it, and a pick then creates it (2.5). A test for each platform (tier 1, in a temporary folder): a folder with the marker takes the write; a folder with no marker refuses it with the error that names the marker, and nothing is written; a PC folder that has `config.txt` but no `bzImage` refuses it, and the reverse on a Pi. The PC image gets `fsck.fat` (dosfstools, GPL-3.0-or-later, as on the Pi), because the PC now writes `neptron.toml` too; with no `fsck.fat` a leftover would block every later write.

The order of a change is fixed: first `neptron.toml`, then `neptron-output.txt`, then the restart. The file is the source and the include follows it. The reverse order is wrong: a cut after the include would boot the new include, and the start would read the old file and write the old include back.

The steps of a write in a run are on the writer thread; the restart waits for its result. A failed write changes nothing that the next start reads, and shows `The video output was not changed: the boot partition could not be written.` When `neptron.toml` is written and the include is not, the file holds the new choice: the run makes no restart and shows `The video output changes at the next start.` The first start of the next boot writes the include itself (3.7, 3.9 rule 2).

A leftover temporary file refuses every write of the partition (3.7). The run shows the notice of a failed write, and the log gets one line: `/boot/neptron.toml.tmp is a leftover of a power cut. The check at the next start removes it when the boot partition has no errors. If this line shows again, delete neptron.toml.tmp from the boot partition on another computer.` The check of `S07neptron-boot` removes the leftover only when the partition has no errors after its repair; a partition that keeps an error keeps the leftover, so the user removes it.

### 3.7 What a power cut leaves

A change from `auto` (include empty) to a VGA666 on a Pi, cut at each point. Each state boots (UNVERIFIED: the FAT behaviour at a cut; checklist):

| Cut during | `neptron.toml` | Include | Next start |
| --- | --- | --- | --- |
| The remount or the temp file of `neptron.toml` | old | old | `auto`, as before. A leftover `neptron.toml.tmp` is checked and removed by `S07neptron-boot`; until then a write is refused |
| The rename of `neptron.toml` | old, or new, or new with lost clusters of the old | old | Old: as before. New: the start finds the include different, writes it and restarts once (no confirm: the user confirmed already). A file that the repair cuts to nothing means `auto`; the inbox values are in `global.toml` already, so only the comments are lost |
| The temp file or the rename of the include | new | old, or new, or empty after the repair | The start writes the include of the file and restarts once. An empty include is the state of today |
| After both, before the restart | new | new | The new output |

So a cut never leaves a board in the include that the file does not name. The worst case is one more restart.

The start never reads `neptron.toml.bak`. It is the user's copy of the text before the last NEPTRON write, for a user who does not like a menu write. What a cut can lose: a cut in the rename of `neptron.toml` can leave a file that the repair of the partition cuts to nothing. The start then reads no file (`auto`, and the inbox has nothing to copy), and the text of the user before that write is in `neptron.toml.bak`: the copy to the `.bak` is whole before the write of the file starts. The user copies it back by hand. The empty file counts as a missing file (2.5), so no later write copies it over the `.bak`: the next pick creates the file from the template and leaves the `.bak` as it is, the recovery and the migration do not write it, and the copy never writes an empty `.bak`. A cut while the `.bak` itself is renamed can lose the older copy; the file is not touched yet then. A temporary file left by a cut (`neptron.toml.tmp`, `neptron.toml.bak.tmp`) blocks every later write until `S07neptron-boot` checks the partition; NEPTRON removes its own temporary file only when its write fails before the rename.

The loop guard of S09 stays, made general: when the start finds the include equal to the choice already, but the boot does not show it (no `DPI` connector with a board; no composite on a Pi 4 with the composite form), it writes nothing and does not restart. It takes the rule for this start, logs it, and shows `The video output did not change. This start uses HDMI.` (or composite, or "Auto"). Causes: a missing overlay file, a kernel that lacks a driver, a firmware that ignored the include.

**The restart counter.** The loop guard needs an include that matches. A second guard covers an include that never comes to match (a write that "succeeds" but reads back different, a firmware that rewrites the file, a fault not yet known). The file `/state/video-restarts` holds one number: the machine restarts that `prestart` made in a row with no run reaching its frame loop. It is written with temp file, `fsync`, rename.

- `prestart` reads it before it decides to restart the machine. With a value of 0 or a missing file, it writes 1 and restarts. With a value of 1 or more (`PRESTART_RESTARTS_MAX` = 1), it does not restart: it takes the safe rule for this start (the output rule of the machine, as `auto`, with the include left as it is; the output rule never opens a `DPI` connector, so the pins get no mode), logs it, and shows `The video output did not take effect after a restart. This start uses HDMI. See the log.` (or composite).
- The counter goes back to 0 only when a run reaches its frame loop with the include equal to the wanted text (the directive lines match an accepted form of `Applied.include`). That run writes 0, only when the value is not 0, so a normal start writes nothing.
- The safe run that follows a stopped restart leaves the counter as it is, also when it reaches its frame loop: its include does not match. So a boot with an include that never matches does not restart at every boot: the counter stays at 1, and every later start takes the safe rule with the notice, until the include matches (a fixed file, a new pick, or the recovery).
- A file that does not parse counts as 1: the guard holds, and a bad counter never makes a loop.
- A restart from the menu or the recovery is not a `prestart` restart: it does not count, and the counter stays 0 after it. The `prestart` restart after it, if any, counts.
- Before it restarts, `prestart` checks for the recovery hold (5.2): it reads the keys and pads that are down, and when the recovery combination is down it waits for the hold (at most `BLIND_RECOVERY_HOLD_NS` from the first poll) and acts on it (5.5) instead of the restart. So a hold works also when every start restarts at once.

Tier 1 tests, in the step of the writer (8.1, step 5): 0 then restart, 1 then no restart and the notice; the reset by a frame loop with a matching include; the safe run that leaves the counter at 1, and the next boot that does not restart; a damaged counter; the menu restart that does not count; the recovery combination down at the restart decision, which writes `auto` and does not count.

### 3.8 The restart: which case needs which

The rule the user reads: "A change to or from a GPIO board, and on a Pi 4 to or from composite, restarts the machine. Every other change restarts NEPTRON." The code does not hold this as a table: it is `restart_kind` (1.4), the include text before and after.

| From, to | PC | Pi 3, Pi 5 | Pi 4 |
| --- | --- | --- | --- |
| A connector or `auto` to another connector or `auto` | NEPTRON | NEPTRON | NEPTRON, except HDMI to composite and back: machine |
| Anything to a board or custom, or back | not offered | machine | machine |
| A board to another board, or another monitor answer | not offered | machine (the timing or the pins change) | machine |

The confirm says which: "Change the video output?", then "NEPTRON restarts to change the video output." or "The Pi restarts to change the video output." With a board, a second line: "No picture? Hold Select and Start while the Pi starts." The focus starts on Cancel; the accept button is named after the entry. A pick of `rgb-dual` or `vga666` asks the monitor question before the confirm; the RGB Dual question has two entries, "15 kHz (TV, arcade)" and "31 kHz PC monitor", with the help line "Set the 31 kHz switch of the board the same."

### 3.9 Rules for the start wiring

The first steps (8.1, steps 2 to 3c) build the parts; the start uses them from steps 5 and 8. The wiring keeps these rules, each with its test:

1. A value from `global.toml` or from `[display] output` (the migration, 2.6) goes through `VideoChoice::parse` and `validate`, the same path as a value of `[video]` in `choose`. No value reaches the include or the open of a connector by another path. Test: `an_old_place_value_is_validated_as_the_file_value` (a `DPI-1` and a board name in `display.output` give `auto` and the notice of 2.4). A value of an old place has no line in `[video]`, so its notice names the file with no line: `neptron.toml: output = "DPI-1" is the connector of an RGB board. Name the board: vga666, pi2scart, rgb-pi, rgb-dual or custom. The video output is auto.`
2. A machine restart is asked only after the include is written, synced and read back with directive lines equal to the wanted text. The restart counter of 3.7 is read and written in the same step, before the restart. So an include that cannot be written never restarts the machine at every boot. Tests: `an_include_that_reads_back_different_does_not_restart` and `a_failed_include_write_does_not_restart`.
3. `Open::Named { card: None }`, and a named card that is gone when the run opens it, fall back to the output rule of the machine with a notice. They never take a connector of the same name on another card, and never a `DPI` connector. Tests: `a_missing_card_falls_back_to_the_rule_with_a_notice` and `a_name_on_no_card_never_opens_a_dpi_connector`.
4. Until the wiring lands, the start does not read `[video]`: a hand edit of `[video]` has no effect and gives no notice. The `[display] output` of 0.1 and `display.output` in `global.toml` still decide the output, as in 0.1.

## 4. Safety

### 4.1 From power-on to the first NEPTRON mode

| Phase | What the pins of a board carry | Why |
| --- | --- | --- |
| Power-on to the firmware | Inputs with the default pulls (GPIO 0 to 8 up, 9 to 27 down). No sync | LIKELY: BCM283x defaults. No sync is the safe state of the definition |
| The firmware | Nothing. It drives DPI only with the legacy keys (`enable_dpi_lcd`, `dpi_group`, `dpi_mode`, `dpi_timings`), which the image never writes. `dtoverlay=` stops a HAT overlay. `disable_fw_kms_setup=1` passes no `video=` | LIKELY: the Pi documentation; VERIFIED: `config.txt` |
| The kernel | The DPI driver binds and moves the pins to their DPI function. No mode: the DPI block is off | VERIFIED: no fbdev, no console, no `simpledrm`, no DRM client in `video.config`. UNVERIFIED: the pin level with the block off (checklist) |
| The frontend | Its first commit: a `ValidatedMode` for the monitor profile of the choice, through the guard (safe default, last known good, or the boot prompt) | The validator is the only gate |

So the first signal on the pins is a mode that the validator accepted for the profile of the monitor answer. No 31 kHz signal can come from the firmware or the kernel (the research, section 6).

### 4.2 The overlay timing

The panel timing of the overlay is the one mode that the `DPI` connector lists. NEPTRON never takes it from the list: it commits its own mode. It matters only for a program that takes the preferred mode of the connector, so it must be safe for the monitor answer:

| Monitor answer | Panel timing | Line rate, field rate | Fits |
| --- | --- | --- | --- |
| `15khz`, `15-31khz` | 320x240p, 6 560 kHz; h 320 334 365 417; v 240 243 246 262; negative syncs | 15.731 kHz, 60.04 Hz (COMPUTED) | `generic_15` (15.625 to 15.750 kHz, 49.5 to 65 Hz) and `arcade_15_31` |
| `31khz` | 640x480p, 25 175 kHz; h 640 656 752 800; v 480 490 492 525; negative syncs | 31.469 kHz, 59.94 Hz (COMPUTED) | `pc_31_120` (31.4 to 31.6 kHz, 50 to 65 Hz for 400 to 512 lines) |

A VGA666 with a 31 kHz PC monitor never gets a 15 kHz timing, and a 15 kHz CRT never gets a 31 kHz timing: the timing follows the answer, and a 15 and 31 kHz monitor gets the 15 kHz timing. A test passes each panel timing through `neptron_safety::validate` against the default preset of its answer.

Every DPI mode carries one polarity flag for each sync: a sync with neither flag is off on `vc4` (VERIFIED: `vc4_dpi.c`). The validator already gives each mode the polarities of its profile range (display guard rule 14).

**Composite sync is a capability, checked by the validator.** `neptron_safety::validate(mode, profile, caps)` judges the modeline it gets and changes nothing (`crates/neptron-safety/src/validated.rs`). So composite sync is data of both inputs:

- `GpuCaps` (`crates/neptron-types/src/gpu.rs`) gets a field `sync_kind`, with the values `Separate` (the default, and the value of every connector that is not a `DPI` connector of a custom choice) and `CompositeNegative`, from `Applied.sync`. The app sets it when it builds the caps of the open connector.
- `Modeline` (`crates/neptron-types/src/modeline.rs`) gets a field `composite_sync: bool`, beside `hsync_positive` and `vsync_positive`. The policy sets it from the caps when it makes a mode.
- `validate` rejects a mode whose `composite_sync` differs from the caps (a mode with it on caps `Separate`, a mode without it on caps `CompositeNegative`), and a mode with composite sync whose line rate is at or above `CLASS_25_KHZ_MIN_LINE_RATE_MHZ` (composite sync is for 15 kHz only; 2.3 refuses it already, and the validator holds it as a second wall).

So the `ValidatedMode` has every flag that goes on the wire, and the KMS backend adds nothing after validation: it maps `composite_sync` to `CSYNC` and `NCSYNC`, as it maps the two polarities, and sets no flag of its own. This is a contract change of `neptron-types` and `neptron-safety` (ADR 0032, decision 7). The fields are append-only, with defaults that give the modes of today. Tier 1 tests in `neptron-safety`: every mode of every shipped preset with `Separate` caps is valid as today; a mode with `composite_sync` on `Separate` caps is a rejection, and the reverse; a composite sync mode at 31 kHz is a rejection. A test in `neptron-kms`: the DRM flags of a committed mode come from the `ValidatedMode` only, with `CSYNC` and `NCSYNC` set exactly when `composite_sync` is true.

The pins with `id_pins = "free"` leave GPIO 1 out. On a Pi 5, interlace needs GPIO 1, 2 and 3 in the pin map, else the commit fails with "DPI needs GPIOs 1-3 for Interlace or CSync" (VERIFIED: `rp1_dpi_pio.c`, `rp1_dpi.c`). So `Applied.interlace` is false for every preset, and the policy never proposes an interlaced mode there; a tall game gets the progressive fit (OP-139). On a Pi 3 and 4 interlace is off in the table anyway.

A custom choice on a Pi 5 with `id_pins = "video"` has the pins for interlace, but `Applied.interlace` stays false for it too, until the checklist line of Pi 5 interlace on DPI passes: the field order and whether the RP1 flips per field or per frame are not known (OP-140). Only then does a data change of `pi5_rp1_dpi` turn it on.

### 4.3 The profile of each answer, and the bound

| Choice | `display.monitor = "auto"` gives | `display.monitor` may name |
| --- | --- | --- |
| Pi2SCART, RGB-Pi, `monitor = "15khz"` (any board) | `generic_15` | a preset of the 15 kHz class: every range below 19 kHz (`CLASS_25_KHZ_MIN_LINE_RATE_MHZ`) |
| `monitor = "15-31khz"` | `arcade_15_31` | a preset whose ranges are each in the 15 kHz class or the 31 kHz class (28 to 40 kHz) |
| `monitor = "31khz"` | `pc_31_120` | a preset with no range below 28 kHz (`CLASS_31_KHZ_MIN_LINE_RATE_MHZ`) |
| A connector, `auto` | the rules of today | any preset |

The class bounds are the classes of the hard rails (`crates/neptron-safety/src/class.rs`), so there is no new limit. The Screen type row lists only the presets inside the class, and the others are disabled with "Not for this screen". A `display.monitor` outside the class (a hand edit of `global.toml`) is not used: the start takes the default preset of the answer and shows `The screen type NAME is not for a 15 kHz screen. This start uses generic_15.` The value stays in the file. With the board, the default preset counts as a named preset for the guard, so the rules of "A named preset bounds the safe default" (`docs/spec/display-guard.md`) apply: with `31khz` and no EDID the safe default is no signal (ADR 0027), and the boot prompt opens until the user keeps the picture.

A `DPI` connector has no EDID and is analog, so the guard never trusts it (display guard, "Trust"). With `generic_15` it is its own safe default and opens no prompt.

**The code path of the bound.** The guard machine (`crates/neptron-video/src/guard/machine.rs`) takes its inputs from the app; it does not change. The app makes two changes, both in `apps/neptron`:

1. **The place.** A guard place is (connector name, identity) (`Place` in `apps/neptron/src/record.rs`). For a `DPI` connector of a board or custom choice, the identity is `dpi-<output>-<monitor>`, for example `dpi-vga666-15khz` or `dpi-custom-31khz`, in place of `none`. `Detected::identity` (`apps/neptron/src/display.rs`) and the identity of the display watch (`apps/neptron/src/display_watch.rs`) take it from `Applied`. So a new monitor answer is a new place: the last known good of `DPI-1` at `dpi-vga666-15khz` is never looked up after the answer becomes `31khz`, and the place `dpi-vga666-31khz` starts with no last known good. The old entry stays in the record and comes back if the user sets `15khz` again. `Place.monitor` is a string already, so this is a new value, not a new field: the record format does not change. A record of 0.1 has no `DPI` place, so nothing migrates.
2. **The bound.** For a `DPI` connector, the app passes the default preset of the answer (or the `display.monitor` preset when it is inside the class) as the named setting to `Detected::usable_last_known_good`, `Detected::safe`, `Detected::trusts` and `Detected::monitor_setting`, never `auto`. So a last known good outside the preset is dropped (`bound::within_preset`), the safe default is inside the class, and the display is never trusted.

The place alone already keeps a 15 kHz last known good away from a 31 kHz answer; the bound is the second wall, for a record entry that a bug or a hand edit put in the wrong place. Tier 1 tests in `apps/neptron` (with a fake record and the guard machine as it is): a 15 kHz last known good stored at `DPI-1`, `dpi-vga666-15khz`; the answer becomes `31khz`; on each guard path (`Guard::boot`, `Guard::continue_boot` after the boot prompt, `Guard::replug` of the display watch, and the safe mode entry `Safe(FailedBoots)` and `Safe(Recovery)`) the mode on the engine is never the 15 kHz mode, and the safe default is no signal (the rule of a 31 kHz preset with no EDID). The same test with the 15 kHz entry copied by hand to `dpi-vga666-31khz` checks the bound alone. The same pair for `15khz` after `31khz`.

`docs/spec/display-guard.md` gets these two rules in its sections "A named preset bounds the safe default" and "Places" (8.2, step 7).

### 4.4 The confirm and the guard

- Before the change: the confirm of 3.8. Nothing is written before Accept.
- After the restart: the guard of the new run decides as at any boot. An untrusted display that is not on its safe default or last known good gets the boot prompt with its 15 s revert (`CONFIRM_WINDOW_NS`). The revert goes to the safe default on the same output. It never brings the old output back: the owner chose no automatic keep-or-revert of the output (decision 9, ADR 0032).

### 4.5 What the boards never get

- A 31 kHz mode with a `15khz` answer, and a 15 kHz mode with a `31khz` answer: the bound of 4.3 and the validator.
- A mode with an interlace that the pins do not allow: `Applied.interlace`.
- A board that NEPTRON tries by itself: no probe of GPIO pins. Only the RGB Dual is found, by the data that the firmware reads from its EEPROM, and found only marks it in the row (1.4, rule 1).
- The blind probe (after 0.1) never runs on a `DPI` connector of a board or custom choice: the monitor answer is the answer that the probe looks for. The probe runs only when no display is named and none reports EDID; a board choice names the display, so the probe never starts there. The step that builds the probe gets a test of this rule.

### 4.6 The notices of a valid choice

| Case | Notice, in the first run of a boot and as the help line of the entry |
| --- | --- |
| An untested board | `VGA666 is untested on this Pi. No picture? Hold Select and Start while the Pi starts.` (with the board's name) (Info) |
| VGA666 or Pi2SCART on a Pi 5, or a custom format of mode 2 or 5 on a Pi 5 | `On a Pi 5, this RGB board shows fewer colours (12-bit).` (Info). VERIFIED: `rp1_dpi_hw.c`, "due to a HW limitation, bit-depth is effectively RGB444" |
| A board in the development image | `The serial console is off while an RGB board is in use. Use SSH.` (Info) |
| A board on a Pi 5 with no USB sound | The notice of S09 Q6 (section 6) |
| An RGB Dual found, with any output that is not `rgb-dual` | `This Pi has a Recalbox RGB Dual. To use it, choose RGB-Dual in Video output.` (Info). The row shows the entry as "RGB-Dual (found)" |
| `rgb-dual` with no RGB Dual found | `NEPTRON did not find an RGB Dual. It uses RGB-Dual as you chose.` (Warning) |
| A bare connector name on two cards | `HDMI-A-1 is on card0 and card1. NEPTRON uses card0. ...` (Info, 1.2) |

### 4.7 The other CRTCs of the chosen card

ADR 0028 turns off every other card before the first commit on the chosen card (`crates/neptron-kms/src/launcher_cards.rs`, `off_commit`; test `other_cards_are_off_before_the_commit_on_the_chosen_card`). No code turns off another CRTC of the chosen card itself (searched: `crates/neptron-kms/src/kms/others.rs` turns off whole cards only). On a Pi the firmware or an earlier run can leave a CRTC active on the card (the VEC of a Pi 3 or 5 with composite on, or HDMI) while the run opens `DPI-1`, and on a PC an earlier program can leave a second head on. So a new rule, in T123: before the first commit on the chosen connector, the KMS backend turns off every other active CRTC of the chosen card, with one atomic commit that sets `ACTIVE` to 0 and detaches its connectors and planes. NEPTRON drives one connector at a time. A tier 1 test with a fake card of three CRTCs, `other_crtcs_of_the_chosen_card_are_off_before_the_first_commit`, checks the order and that the chosen CRTC is not in the off commit. A failed off commit stops the open with an error that names the CRTC, and the run takes the no-display path; it never commits a mode beside a CRTC it could not turn off.

## 5. Recovery

The owner chose a button at power-on (decision 9). There is no automatic keep-or-revert of an output: ADR 0032 records why.

### 5.1 The facts

- A GPIO board cannot report a display. The `panel-dpi` connector is always `connected` (LIKELY: the panel bridge has no detect function). So NEPTRON cannot see that a board shows nothing.
- HDMI reports a display by its EDID and hot plug. Composite never reports one (`unknown`). A named connector with no display is still opened by name (S09 rule 6), so the run reaches its frame loop.
- A board whose overlay breaks `vc4` (a missing driver) leaves a Pi 3 or 4 with no display card at all (LIKELY). Today the launcher stops when no card opens, so no frontend runs and no input is read.

### 5.2 The combination

The blind recovery combination of `neptron-input`, unchanged: Select and Start on any pad, or Right Shift and Enter on a keyboard, held for `BLIND_RECOVERY_HOLD_NS` (5 s). Both work with no picture: a keyboard key held before the keyboard opens is reported as down (`mapped_keys_down`), and SDL reads the state of a gamepad at its open (VERIFIED: `crates/neptron-input/README.md`).

**The window.** The power-on window is `POWER_ON_RECOVERY_WINDOW_NS` (15 s) long. It opens at the later of two times: the first input poll of the first run of a boot, and the first cue that the user can get (below). A hold that is down at any time in the window, and stays down for 5 s, fires; it can end after the window. Plainly: the user has 15 s from the first cue to start the hold. The firmware, the kernel and a long display wait (15 s on a Pi 4) do not use the window up: they come before it opens. A hold that started earlier (the buttons held from power-on) counts from the time the window opens.

**The cue (decision 16).** On a PC the firmware and the boot loader take a time that NEPTRON cannot know, so "hold from power-on" can mean a long hold. This work adds no start tone. Until T136, the cue is:

- with a picture: the first picture of the run, the NEPTRON logo. The window opens when it is on the screen;
- with no picture: the Caps Lock LED. NEPTRON turns it on, on every grabbed keyboard, at the first input poll of the first run of a boot, and turns it off when the window closes. The LED is already the feedback device of a PC (5.4). With no picture the window opens at the first poll, at the same time as the LED;
- with no picture and no keyboard (a controller only): no cue. The window opens at the first poll. The buttons held from power-on count from then, so a hold from power-on until a picture comes always works; a hold that starts later works only inside the window.

So on a PC with a keyboard the window can open at the Caps Lock light, before the first picture: the light comes at the first poll, and the picture after the display wait. A hold that is down at the first poll fires 5 s after it, before the display wait.

The fire of a hold beeps on the sound card and the PC speaker (T139, `docs/spec/recovery-beep.md`). The light stays the feedback of a write (5.4). On a Pi the hold from power-on stays valid, with or without a cue. T136 adds a boot splash screen with a startup sound; that sound then becomes the cue.

The user instruction on a Pi: hold the buttons while you turn the machine on, and keep them held until the green LED blinks fast, at most 20 s after the start.

### 5.3 Input before the picture

- The first run of a boot polls input from the start of `prestart`, with only the recovery recogniser active. Only the run that makes the mark `power-on-window` in the run folder listens: one run per boot. A run after a relaunch or a crash does not reset the output.
- The listener does not poll during the display wait. The events stay queued in the devices (the kernel buffer of a keyboard, the SDL queue of a pad), and the hotkeys of the run read them at its first frame. So a hold that starts during the wait counts from the first frame, inside the window of the run.
- **With no display card.** Today the launcher with no card logs, waits `DEVICE_MISSING_WAIT_NS` (2 s) and exits 1, and init starts it again (ADR 0028, decision 7). So no frontend runs. The change (an amendment of ADR 0028 decisions 1 and 7, in ADR 0032):
  1. With no card that has a connector, the launcher starts the frontend with `NEPTRON_DRM_FD` set and empty (the variable is there, with the value `""`). An empty value is a list of no cards. A missing variable keeps its meaning of today (the frontend opens the device itself, for the tools).
  2. The first run of a boot with no card runs only the input and the sound for the power-on window, acts on a hold (5.5), and else exits with the no-display code 69. A later run of that boot with no card exits 69 at once.
  3. After exit 69 the launcher waits `NO_DISPLAY_WAIT_NS` (1 s), scans the cards again, and starts the frontend again, for the whole boot. A card that comes (a slow driver) is then used at the next run. The launcher never exits for "no card"; a power-off or reboot code ends it as today.
  4. The launcher and every caller of `NEPTRON_DRM_FD` change in one small branch before T123 step 7b (run rule 4): the launcher, the frontend parser of the list, `kms_check` and the other tools that read the variable, `apps/neptron-launch/README.md`, and the tests of the empty form (the parser: empty is no card; the launcher: exit 69 then a respawn after 1 s, with a fake clock; a card that appears at the third scan is opened).

### 5.4 What the user gets with no picture

At the fire (5 s into the hold), after the writes of 5.5:

1. The beep of `docs/spec/recovery-beep.md` (T139): two short tones on the sound card and the PC speaker, at a fixed level, also at volume 0. It comes at every fire of the hold, in every state, also with no display card.
2. A light, only when the recovery wrote a file: on a Pi the activity LED blinks fast (the `timer` trigger of `/sys/class/leds/ACT`, 100 ms on and off); on a PC every keyboard blinks its Caps Lock LED three times. On a Pi, when no machine restart follows, the LED blinks for 1 s and then gets the trigger back that NEPTRON read before. A recovery from the menus of a run on a PC blinks no Caps Lock light in this release: the writer thread does not own the keyboards, and the frame side has no call to set a light. The LED names are UNVERIFIED per model (OP-141, checklist); with no LED of the expected name, NEPTRON skips the light and logs it.
3. The restart. On a Pi a machine restart is seen and heard: the LED pattern of the boot, a TV that loses and finds the sync.

With no light (no LED of the expected name, a PC with no keyboard), the restart is the feedback. The documentation says: "keep holding until the light blinks".

A recovery that cannot write (the file or the include) restarts nothing: the start goes on with the output rule and the notice of a failed write, and shows no light. So a write that fails at each start cannot make a restart loop.

### 5.5 What is written

When the choice is `auto` already and the include has an `auto` form, the hold is the blind recovery of today (the safe default, safe mode `Recovery`), with no write and no restart. Else:

1. `neptron.toml`: `[video] output = "auto"`, `monitor` removed, `[display] output` removed; every other line kept (`toml_edit`, 2.5), after the copy to `neptron.toml.bak`. A file that does not parse is not touched: it gives `auto` already (2.4). A missing or empty file is not created: it holds no choice, and the choice comes from the old place (R5, 2.6).
2. The old place: when `global.toml` has `display.output`, the recovery unsets it, with the normal atomic write of the settings store. So a machine moved from 0.1 with no `neptron.toml` is `auto` at the next start too. A `global.toml` that does not parse is not touched: the start does not read an old place from it.
3. `neptron-output.txt`: the `auto` form of the model (empty on every model), with the writer of 3.6.
4. The restart: `restart_kind` gives the machine on a Pi with a board or composite include, else NEPTRON.

A recovery that finds nothing to change (the file, the old place and the include give `auto` already) restarts nothing and shows no light (5.4): the start goes on with `auto`. A light or a restart comes only after a write that changed one of the three.

Each write uses temp file, `fsync`, rename, folder sync. The order is the order of 3.6, so a cut never brings the board back. A write that fails is logged, the run shows the notice of a failed write (3.6), and the run goes on with no restart and no change; the user can try again. The beep of the fire still sounds (`docs/spec/recovery-beep.md`, question Q1); the light does not show.

So the hold works:

- with a GPIO board chosen: the board run reaches its frame loop (the `DPI` connector is connected), and a broken board run has no card and still listens (5.3);
- with an error in `neptron.toml`: the choice is `auto` already, so the hold only makes sure that the include is `auto` and restarts if it was not;
- with an RGB Dual on the pins: `auto` never takes the board (1.4, rule 1), so the hold gives HDMI or composite;
- with a start that restarts the machine at once (3.7): `prestart` checks for the hold before each restart, and the restart counter stops a loop after one restart.

### 5.6 What the user reads

- The shipped `neptron.toml` (2.7): the paragraph "No picture?".
- The confirm of a board (3.8) and the notice of an untested board (4.6).
- The release notes of the version that brings T123 and T117.
- The help line of the Video output row: "Where the picture goes. With no picture, hold Select and Start at power-on."

### 5.7 Parts that the automatic keep-or-revert would have added

None is built. ADR 0032 keeps one paragraph on it.

## 6. Sound

No board makes sound by itself. The analog sound of a Pi 3 and 4 is the PWM of the SoC; a board only takes it to its plug.

| Choice | Pi 3, Pi 4 | Pi 5 |
| --- | --- | --- |
| VGA666 | The jack (PWM on GPIO 40 and 41, not on the header) | No analog sound |
| Pi2SCART | The jack, by the short cable of the board | No analog sound |
| RGB-Pi, RGB-Dual | PWM on GPIO 18 and 19, by `dtoverlay=audremap,pins_18_19` in the include | No analog sound: the Pi 5 PWM is only on GPIO 12 and 13, which carry colour |
| Custom | `audio` (2.3) | `none` |

- `audio.output = "auto"` takes the `snd_bcm2835` card on a Pi 3 and 4 with every board, as today; the include routes its PWM. Whether the jack still plays when `audremap` moves the PWM to the header is UNVERIFIED (checklist).
- On a Pi 5 with a board, `auto` takes a USB audio device when one exists. With none, the run shows the notice of S09 Q6, "No audio output on this board. Connect a USB audio adapter.", and `auto` takes nothing. It never takes a `vc4-hdmi` card on a board: HDMI is not the output, and there is no EDID to tell that a display listens.
- A named `audio.output` keeps its meaning: the named device, or the default device with a notice when it is absent (`docs/spec/audio-settings.md`).

## 7. Tests

### 7.1 Pure tests (tier 1, `apps/neptron`)

- `validate`: every choice of `CHOICES` against every model (`Pc`, `Pi3`, `Pi4`, `Pi5`, `OtherArm`), with and without an RGB Dual, with every monitor answer and none. A table test asserts the result or the refusal text of each pair (5 models, 2 HAT states, 7 outputs, 4 monitor states).
- The custom values: each key at each value; each cross check of 2.3 on and off; the pin set of each format held to the pin groups of `bcm270x.dtsi` and `rp1.dtsi` (a fixture copied from the pinned kernel).
- The file: each row of 2.4 gives its exact notice and `auto`; letter case of closed lists; connector names exact; a file with no `[video]`; a byte order mark; the inbox ignores `[video]`.
- The edit: a menu write keeps comments, order, other sections and `[video.custom]`; a connector removes `monitor`; a file that does not parse is refused.
- The migration: each step of 2.6, with the old hash equal and not equal; a cut between the file write and the unset.
- The include: for each choice and model, the text compared with a stored text in `apps/neptron/tests/fixtures/include/`. The directive line comparison (comments, blank lines, the 0.1 Pi 4 composite file).
- `restart_kind`: every pair of the table of 3.8.
- The writer: each cut point of 3.7, with a fake mount and a folder that stops at each step; the order file then include; both leftover names; the loop guard.
- The panel timings of 4.2 through `neptron_safety::validate` against `generic_15`, `arcade_15_31` and `pc_31_120`.
- The monitor bound of 4.3: every shipped preset against every class.
- The recovery: the decision (write or plain blind recovery) for each choice; the window from the later of the first poll and the first cue (the logo after a long display wait, the LED at the first poll, no cue); the writes and their order.
- The model table of 1.3 with the `compatible` fixtures.
- `auto` drives no pin: `validate(Auto, facts)` for every model and HAT state gives an include with no `dtoverlay` line (1.4).
- The card prefix: a bare name on one card; a bare name on two cards (the first in card order, and the notice); a prefix that names the second card; a prefix that names no card; a prefix that is not a card node name; the menu writes the prefixed form only with two cards.
- `rgb-dual`: no answer, `15-31khz`, `15khz` and `31khz`; with and without the HAT found, and the notices.
- The migration with a file that does not parse: no write at all, `auto`, and the full migration at the first start that parses.
- The `.bak` copy before each write; a failed copy stops the write; the template file when `neptron.toml` is missing.
- The boot partition marker for each platform (3.6).
- The restart counter of 3.7.
- The DPI place and the bound on every guard path (4.3).
- In `neptron-safety` and `neptron-kms`: the composite sync tests of 4.2. In `neptron-kms`: `other_crtcs_of_the_chosen_card_are_off_before_the_first_commit` (4.7).
- In `neptron-launch`: the empty `NEPTRON_DRM_FD`, exit 69 and the respawn every 1 s (5.3).

### 7.2 The screen simulator (rule 21)

A new option `--output BOARD[:ANSWER]` applies the applied form to a case: the capability entry (`pi_vc4_dpi`, `pi4_vc4_dpi` or `pi5_rp1_dpi`; the first two carry the clock grid of `docs/spec/rgb-boards.md`, section 5), interlace off by the pins, the default preset of the answer, and the colour depth of the bus on the wire picture (6 bits per channel, or 4 bits for mode 5 on a Pi 5). Stored cases:

- `vga666:15khz` on `pi_vc4_dpi`: the SNES at 256 and the Mega Drive at 320 on `generic_15`; the PlayStation at 480i (progressive fit).
- `vga666:31khz` on `pi_vc4_dpi`: the SNES and a VGA frame on `pc_31_120`.
- `vga666:15-31khz` on `pi5_rp1_dpi`: the SNES with the 12-bit wire picture, and its 18-bit twin on `rgb-pi`.
- `pi2scart` and `rgb-dual:15khz` on `pi_vc4_dpi`: the SNES.
- `rgb-dual:31khz` on `pi_vc4_dpi`: a VGA frame on `pc_31_120`.

The orchestrator opens the glass of each case before the merge of T117.

### 7.3 App tests (tier 2, `apps/neptron/tests/app/video_output.rs`)

- The Video output row on a PC, a Pi 3, a Pi 4 and a Pi 5 (fake platform and boot folder): its entries, the disabled entries and their reasons, the untested marks.
- A pick on a PC: the confirm, the file written, exit 75, `run/output` removed, the next run on the new connector.
- A pick of a board on a Pi: the monitor question (VGA666 and RGB Dual, focus on Cancel), the confirm text, the file and the include written in that order, exit 80.
- A pick with no `neptron.toml`: the file is created from the template.
- A start with an RGB Dual found and `auto`: HDMI, the "found" mark and the notice.
- The cue: the window opens with the logo when there is a picture; the Caps Lock LED goes on at the first poll and off when the window closes; with a controller only the window opens at the first poll.
- Cancel at the question and at the confirm: nothing written.
- A file with each error of 2.4 at start: `auto` and the notice.
- A file changed "on another computer": the next start writes the include and restarts once, then runs the board.
- The loop guard: an include that does not take effect.
- The power-on recovery: with a board, with a file error, with `auto` (plain blind recovery), with no card (the listener).
- The Screen type row with each answer.
- The notices of 4.6 and the sound notice of section 6.

### 7.4 Boot checks with no hardware

- `check-device-trees.sh`: each include form on each base tree, in the release order and the development order, and the root `compatible` of each tree (1.3, 3.4).
- `check-kernel-config.sh` and `check-kernel-patches.sh`.
- `.github/check-pi-image.sh`: the overlays, the first line `dtoverlay=`, the include as the last directive of `[pi3]`, `[pi4]` and `[pi5]` with the `vc4-kms-v3d` line before it, the order of 3.2 in the development image, the empty shipped include.
- `cargo xtask os app-check` on the aarch64 QEMU image: the start with a `[video]` section that names a board (`OtherArm`: refused, `auto`, the notice), and with each error of the file.
- QEMU has no `vc4`, no DPI and no firmware (`docs/spec/raspberry-pi.md`, 10.9), so no board runs there.

### 7.5 Lines for `docs/hardware-checklist.md`

All `needs-hardware`. Boards are untested until their line passes.

1. VGA666 on a Pi 4, 15 kHz CRT: `DPI-1` is there and connected; 320x240p, 256x240p and a 2560x240 super resolution give a stable picture; the line rate on a scope; no jitter from the fractional divider.
2. VGA666 on a Pi 4 and a Pi 3, 31 kHz PC monitor: the boot prompt, the picture of `pc_31_120`, no 15 kHz signal at any time (scope on HSYNC from power-on).
3. The pins from power-on to the first NEPTRON mode: no sync on a scope, with each board form.
4. `dtparam=composite=off` from the include turns the VEC off on a Pi 3 and a Pi 5; `dtparam=composite` from the include turns it on (Pi 3 and 5, the include form).
5. `dtoverlay=` as the first line: an RGB Dual gets no Recalbox overlay, and `/proc/device-tree/hat/uuid` and `product` are still there. The GPIO map atom of the HAT EEPROM (atom type 0x0002, the bank drive, slew and the function of each GPIO 0 to 27) is still applied by the firmware with `dtoverlay=`: read the pin functions with `pinctrl` before Linux sets any, and check that the atom of the RGB Dual sets no pin to an output.
6. The RGB Dual UUID `1c955808-681f-4bbc-a2ef-b7ea47cd388e` in `/proc/device-tree/hat/uuid` (from the Recalbox `hat_map.dtb`).
7. `neptron-dpi-pins` leaves GPIO 0 and 1 as inputs (`pinctrl`), on a Pi 3, 4 and 5.
8. Each board: colour order, sync polarity, black level; Pi2SCART sound through the jack cable; RGB-Pi and RGB Dual sound on GPIO 18 and 19 with `audremap`, and whether the jack still plays.
9. Pi 5 with VGA666: the 12-bit colour as seen; the RGB-Pi at 18 bits.
10. The interlace patch on a Pi 3 and 4: 480i and 576i, field order, no vertical jump, flips per field or frame (OP-030); only then `interlace = true`.
11. The development image with a board, in the order of 3.2: `enable_uart=0` after `enable_uart=1` leaves GPIO 14 and 15 to the DPI group (`pinctrl get 14,15` shows the DPI function), and the board shows its picture; on a Pi 5 too.
12. The power-on recovery with a VGA666 and no other display: the activity LED blinks, the Pi restarts on HDMI or composite.
13. The power-on recovery on a PC with a named connector that has no display: the Caps Lock LED, NEPTRON restarts on the output that the rule takes.
14. A power cut during each write of 3.7: the card boots, and the state of the table holds.
15. A card that moves from a Pi 4 with a VGA666 include to a Pi 5, and to a Pi 3: one boot with the old include, then the include of the new model.
16. The RGB Dual: the "found" mark with `auto`, `rgb-dual` with `15khz` and with `31khz` and the switch set the same, and the RGB Dual 2 not found (OP-138).
17. The development image with a board: `disable-bt` still enables the PL011 and points `serial0` to it, with no pins (3.5). The PL011 binds with no pins, the kernel log shows no pin conflict, and `console=serial0` does no harm.
18. The activity LED names of the Pi 3 B, 3 B+, 4 and 5 under `/sys/class/leds` (OP-141).
19. Interlace on a Pi 5 with a custom choice and `id_pins = "video"`: 480i and 576i, field order, and whether the RP1 flips per field or per frame (OP-140); only then interlace on `pi5_rp1_dpi`.
20. A Pi 4 composite include (`enable_tvout=1`) on a Pi 5 (OP-142): the boot, and which outputs the first run finds.

## 8. The tasks

T123 comes first. Each step is one commit or a short series; each commit builds and passes T0, and the head passes T1.

### 8.1 T123: the output from the menu on every machine

| Step | Commit | Gate | Reviews |
| --- | --- | --- | --- |
| 1 | `docs(spec)`, `docs(adr)`: this spec, ADR 0032 | T0 | one |
| 2 | `feat(app)`: `VideoChoice` with `Auto` and `Connector` (with the card prefix), `MachineFacts` (the model table and its fixtures), `validate`, `Applied`, `restart_kind`, the include forms of connectors; pure tests | `cargo xtask test -p neptron` | two: monitor safety |
| 3a | `feat(app)`: the `[video]` section read, and the errors of 2.4 | `cargo xtask test -p neptron` | two: user data |
| 3b | `feat(app)`: the writes with `toml_edit` (2.5): the keys of a pick, the `.bak`, the template when the file is missing | `cargo xtask test -p neptron` | two: user data |
| 3c | `feat(app)`: the inbox fingerprint and the migration of 2.6, with the file that does not parse | `cargo xtask test -p neptron` | two: user data |
| 4 | `feat(kms)`: every other CRTC of the chosen card off before the first commit (4.7) | `cargo xtask test -p neptron-kms`, `kms-check` | two: monitor safety |
| 5 | `feat(app)`: the general boot writer (3.6) for both files, the marker of each platform, the leftover names, the loop guard, the restart counter and the recovery check before a restart (3.7) | `cargo xtask test -p neptron` | two: user data |
| 6 | `build(os)`: the include as the last directive of `[pi3]`, `[pi4]`, `[pi5]`; the development lines in the order of 3.2; `.github/check-pi-image.sh` for both; `S07neptron-boot` checks every leftover; `fsck.fat` on the PC image; the shipped `neptron.toml` of 2.7 and its copy as the template | image builds (both), `os app-check` | one |
| 7a | `feat(launch)`, on its own branch before 7b (run rule 4): the launcher with no card (5.3), the empty `NEPTRON_DRM_FD`, the respawn after exit 69 every 1 s, every caller of the variable, ADR 0028 amended in ADR 0032 | `cargo xtask test -p neptron-launch`, T1 | two: monitor safety |
| 7b | `feat(app)`: the power-on listener: input during the wait, the run with no card, the cue (the logo, the Caps Lock LED), the window from the later of the first poll and the first cue | T2 | two: monitor safety |
| 7c | `feat(app)`: the recovery feedback and writes: the LEDs, the writes of 5.5 | T2 | two: monitor safety, user data |
| 8 | `feat(app)`: the Video output row writable everywhere (every connector of the cards, the card prefix, the confirm of 3.8, the writes, exit 75 or 80); tier 2 tests | T2 | two: monitor safety |
| 9 | `docs`: the hardware checklist lines 13 and 14, the release notes text, `apps/neptron/README.md`, `apps/neptron-launch/README.md`, `crates/neptron-settings/README.md` (the line of `display.output`), `docs/flows` | T0 | one |

The "Owns" column of T123: `apps/neptron`, `apps/neptron-launch`, `crates/neptron-kms` (step 4), `os`, `.github/check-pi-image.sh`, `crates/neptron-settings` (the README line of `display.output`; no schema change), `crates/neptron-input` (only if the listener of 7b needs a public item that it does not have; the recogniser is there already), `crates/neptron-video` (only if a guard path needs a change; 4.3 needs none), `docs/hardware-checklist.md`, `docs/flows`. Today T123 lists `apps/neptron-launch` but not the others.

### 8.2 T117: the GPIO boards

| Step | Commit | Gate | Reviews |
| --- | --- | --- | --- |
| 1 | `build(os)`: `DRM_PANEL_SIMPLE`, `DRM_RP1_DPI`, `RP1_PIO` built in; `check-kernel-config.sh` | image builds | one |
| 2 | `build(os)`: the vc4 DPI interlace patch, alone; `check-kernel-patches.sh` | image builds | two: monitor safety |
| 3 | `feat(data)`: the matrix fixes (replaced by `docs/spec/rgb-boards.md`, section 5.2: the clock grid on `pi_vc4_dpi` and `pi4_vc4_dpi`, and 1 000 000 on `pi5_rp1_dpi`; a quirk for 12-bit colour of mode 5 on the RP1). Before step 5, so the board steps test against the right capabilities | T1 | one |
| 4 | `build(os)`: `dtoverlay=` first; the overlays on the boot partition; `neptron-dpi-pins` source and build; `check-device-trees.sh`: the board forms in both orders and the `compatible` check | image builds, boot checks | two: monitor safety |
| 5 | `feat(app)`: `Board`, `MonitorAnswer`, the presets, the board include forms with their format line, the panel timings, the monitor bound of 4.3, the notices of 4.6, the untested marks; pure tests | `cargo xtask test -p neptron` | two: monitor safety |
| 6 | `feat(app)`: the DPI place `dpi-<output>-<monitor>` and the default preset as the named setting on every guard path (4.3); the tests of every path | `cargo xtask test -p neptron` | two: monitor safety |
| 7 | `docs(spec)`: `docs/spec/display-guard.md` gets the place of a DPI connector and the bound by the monitor answer (4.3) | T0 | one |
| 8 | `feat(app)`: the HAT facts, the RGB Dual "found" mark and its notices, `rgb-dual` with its required answer | `cargo xtask test -p neptron` | two: monitor safety |
| 9 | `feat(types)`, `feat(safety)`, `feat(kms)`: composite sync as a capability (4.2): `GpuCaps.sync_kind`, `Modeline.composite_sync`, the checks of `validate`, the flag mapping of the commit path; the tests of each crate | `cargo xtask test` for the three crates, `kms-check` | two: monitor safety |
| 10 | `feat(app)`: `Custom`: the keys, the lists, the pin sets, the cross checks, the include form | `cargo xtask test -p neptron` | two: monitor safety |
| 11 | `feat(app)`: the sound rule of section 6 | T2 | one |
| 12 | `test(testkit)`: the screen simulator option and cases of 7.2 | `cargo xtask screen gate` | one, and the orchestrator's look |
| 13 | `docs`: checklist lines 1 to 12 and 15 to 20; `os/README.md`; `xtask/README.md` | T0 | one |

Step 9 changes the contract of `neptron-types` and `neptron-safety`. It goes on its own small branch with every caller fixed (run rule 4); ADR 0032 is its ADR.

Gate of T117: T2; image builds; boot checks; the checklist lines. The "Owns" column of T117: `apps/neptron`, `os`, `crates/neptron-types`, `crates/neptron-safety`, `crates/neptron-kms` (step 9), `data/hardware` (step 3), `crates/neptron-testkit` (step 12), `xtask` (the simulator option), `docs/spec/display-guard.md` (step 7), `docs/hardware-checklist.md`. Today T117 does not own `data/hardware`, `crates/neptron-testkit`, `xtask` or `docs/hardware-checklist.md`.

## 9. The ADR

ADR 0032, "The video output is one choice in neptron.toml, validated against the machine, with a generated boot include", records: the type and `validate`, with `auto` that never drives a board; the `[video]` section as the one store and its migration; the inbox fingerprint; the include file and its forms; `dtoverlay=` against HAT overlays; the NEPTRON pin overlay; composite sync as a capability that the validator checks; the launcher with no card (an amendment of ADR 0028); the power-on hold that writes `auto` (an amendment of layer 6 of the safety model); and the choice of the button over an automatic revert.

## 10. Decisions and open points

### 10.1 The answers to the questions of this spec

**Q1. An RGB Dual on the pins and `output = "auto"`.** Answer (b), decision 10: `auto` never takes a board. The row marks the RGB Dual "found", and a notice on HDMI or composite says to choose it. A user with only a CRT sets it once from a second screen or in the file. So `auto` is always safe: it never drives a GPIO pin.

**Q2. Interlace on a Pi 5 with a board.** No answer yet. Default (a): no interlace with a preset on a Pi 5; a 480i game gets the progressive fit. Open point OP-139.

**Q3. The 31 kHz switch of the RGB Dual.** Decision 11: NEPTRON does not read the switches in T117 (OP-136). `rgb-dual` needs a monitor answer, `15khz` or `31khz`, with no default, and the menu tells the user to set the switch the same. A later task may read the 31 kHz switch only to refuse `15khz` when the switch is on, never to allow a 31 kHz mode.

### 10.2 Open points

The ids are reserved for `docs/open-points.md`; the orchestrator writes the entries.

| Id | Question | Safe default | Where |
| --- | --- | --- | --- |
| OP-136 | Does NEPTRON read the 31 kHz and 50 Hz switches of the RGB Dual (GPIO 10 and 27)? | No. The monitor answer decides. A later read may only refuse `15khz` | 1.4, 3.4 |
| OP-137 | Does NEPTRON drive the fan of the RGB Dual (GPIO 26)? | No. GPIO 26 stays an input | 3.4 |
| OP-138 | Is the RGB Dual 2 (another EEPROM) found? | No. It is offered as `rgb-dual` with the "not found" notice, untested | 1.4, 3.4 |
| OP-139 | Interlace on a Pi 5 with a board preset (GPIO 1 to 3)? | No interlace with a preset; GPIO 0 and 1 stay free | 4.2 |
| OP-140 | Does the RP1 DPI flip per field or per frame in interlace (`flip_per_field` of `pi5_rp1_dpi`)? | Interlace off on `pi5_rp1_dpi`, also for custom with `id_pins = "video"` | 4.2 |
| OP-141 | What are the activity LED names of each Pi model? | `ACT`; skip the light and log when it is not there | 5.4 |
| OP-142 | What does `enable_tvout=1` of a moved Pi 4 card do on a Pi 5 for one boot? | Accept it; the first run writes the Pi 5 form | 3.3 |

### 10.3 Choices made (no question)

- The file values and the menu labels differ only in letter case, and the parser ignores case for the closed lists (1.2).
- Any error in `[video]` gives `auto`, not the last good choice (2.4).
- The menu writes `neptron.toml` with `toml_edit`, keeps one `.bak`, and refuses a file that does not parse (2.5).
- One include file for every model, compared by directive lines; the include is the last directive of its section; the fixed lines of `config.txt` keep `,composite`, and every board form turns it off with `dtparam=composite=off` on every model (3.2, 3.3).
- `dtoverlay=` blocks every HAT overlay. The image ships no HAT overlay today, so no supported HAT loses anything.
- Every preset leaves GPIO 0 and 1 free, through a NEPTRON overlay (3.4).
- The monitor answer bounds the Screen type row by the classes of the hard rails, and it is a part of the guard place of a DPI connector (4.3).
- The overlay timing follows the monitor answer (4.2).
- The development image turns the serial console off with a board (3.5).
- On a Pi 5 a board gives no sound; `auto` never takes HDMI audio for a board (section 6).
- The Zero 2 W and unknown ARM boards get no board.
- The recovery feedback is a LED and the beep of T139; with neither, the restart (5.4).
- One `prestart` machine restart in a row at most (3.7).
- The Video output row on a PC lists every connector of the cards, with "no display found" as the help of one with no display.

## 11. Sources

Kernel, `raspberrypi/linux` branch `rpi-6.18.y`, read 2026-12-09:

- [`vc4-kms-dpi-generic-overlay.dts`](https://github.com/raspberrypi/linux/blob/rpi-6.18.y/arch/arm/boot/dts/overlays/vc4-kms-dpi-generic-overlay.dts), [`vc4-kms-dpi.dtsi`](https://github.com/raspberrypi/linux/blob/rpi-6.18.y/arch/arm/boot/dts/overlays/vc4-kms-dpi.dtsi), [overlay README](https://github.com/raspberrypi/linux/blob/rpi-6.18.y/arch/arm/boot/dts/overlays/README)
- [`vc4-kms-v3d-overlay.dts`](https://github.com/raspberrypi/linux/blob/rpi-6.18.y/arch/arm/boot/dts/overlays/vc4-kms-v3d-overlay.dts), [`vc4-kms-v3d-pi4-overlay.dts`](https://github.com/raspberrypi/linux/blob/rpi-6.18.y/arch/arm/boot/dts/overlays/vc4-kms-v3d-pi4-overlay.dts), [`vc4-kms-v3d-pi5-overlay.dts`](https://github.com/raspberrypi/linux/blob/rpi-6.18.y/arch/arm/boot/dts/overlays/vc4-kms-v3d-pi5-overlay.dts), [`hat_map.dts`](https://github.com/raspberrypi/linux/blob/rpi-6.18.y/arch/arm/boot/dts/overlays/hat_map.dts)
- [`bcm270x.dtsi`](https://github.com/raspberrypi/linux/blob/rpi-6.18.y/arch/arm/boot/dts/broadcom/bcm270x.dtsi), [`rp1.dtsi`](https://github.com/raspberrypi/linux/blob/rpi-6.18.y/arch/arm64/boot/dts/broadcom/rp1.dtsi), [`bcm2712-rpi-5-b.dts`](https://github.com/raspberrypi/linux/blob/rpi-6.18.y/arch/arm64/boot/dts/broadcom/bcm2712-rpi-5-b.dts)
- [`vc4_dpi.c`](https://github.com/raspberrypi/linux/blob/rpi-6.18.y/drivers/gpu/drm/vc4/vc4_dpi.c), [`rp1_dpi.c`](https://github.com/raspberrypi/linux/blob/rpi-6.18.y/drivers/gpu/drm/rp1/rp1-dpi/rp1_dpi.c), [`rp1_dpi_hw.c`](https://github.com/raspberrypi/linux/blob/rpi-6.18.y/drivers/gpu/drm/rp1/rp1-dpi/rp1_dpi_hw.c), [`rp1_dpi_pio.c`](https://github.com/raspberrypi/linux/blob/rpi-6.18.y/drivers/gpu/drm/rp1/rp1-dpi/rp1_dpi_pio.c), [`panel-simple.c`](https://github.com/raspberrypi/linux/blob/rpi-6.18.y/drivers/gpu/drm/panel/panel-simple.c)

Raspberry Pi:

- [`config.txt` documentation](https://www.raspberrypi.com/documentation/computers/config_txt.html): `dtoverlay=` with no value, `force_eeprom_read`, `include`
- [Device tree reference, `configuration/reference.adoc`](https://github.com/raspberrypi/documentation/blob/master/documentation/asciidoc/computers/configuration/reference.adoc): fragment overrides, parameters on later lines
- [HAT device tree guide](https://github.com/raspberrypi/hats/blob/master/devicetree-guide.md): the overlay in the EEPROM or by name, the `/hat` node

Recalbox (read 2026-12-09):

- [`projects/recalbox-rgb-dual`](https://gitlab.com/recalbox/recalbox/-/tree/master/projects/recalbox-rgb-dual): `hat_map.dtb`, `recalboxrgbdual-overlay.dts`, `recalboxrgbdual-pi5-overlay.dts`, `recalboxrgbdual.c`, `README.md`
- [`S13crt`](https://gitlab.com/recalbox/recalbox/-/blob/master/package/recalbox-crt/S13crt)

Other projects: [Lakka with the RGB-Pi cable on a Pi 5](https://github.com/zfleeman/lakka-rgb-pi-pi5); [RGB-Pi README of the maker](https://github.com/mortaca/RGB-Pi/blob/master/README.md).

This repository: `docs/spec/raspberry-pi.md`, `docs/spec/display-guard.md`, `apps/neptron/src/pi_output.rs`, `apps/neptron/src/boot_file.rs`, `apps/neptron/src/output_start.rs`, `os/board/rpi/config.txt`, `config-dev.txt`, `neptron.toml`, `post-image.sh`, `video.config`, `crates/neptron-settings/src/builtin.rs` and `README.md`, `crates/neptron-input/README.md`, `crates/neptron-safety/src/class.rs`, `data/monitors`, `data/hardware/matrix.toml`, ADR 0012, 0027, 0028.
