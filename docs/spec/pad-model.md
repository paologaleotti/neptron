# Pad model for 3D systems

This spec defines the pad for PlayStation (S10) and for Dreamcast and Naomi (S11). It is the design step of task S03. Section 8 holds the questions for the owner, each with a default.

A statement about libretro comes from `libretro.h`. A statement about a core is a fact that S10 or S11 checks (section 6.3).

## 1. Today

Most of the pad is built.

| Part | As built | File |
| --- | --- | --- |
| Controls | 16 buttons (L2, R2, L3, R3 included) and 4 stick axes | `crates/neptron-types/src/event.rs` (`Control`) |
| Known pad (SDL3) | Sticks through `STICK_DEAD_ZONE` (4096), per axis. Triggers become the buttons L2 and R2 at `TRIGGER_THRESHOLD` (16384). The analog travel is lost | `crates/neptron-input/src/pad_map.rs` |
| Generic layout | Buttons 6 and 7 are L2 and R2, buttons 10 and 11 are L3 and R3, axes 0 to 3 are the sticks | `crates/neptron-input/src/generic_layout.rs` |
| Map of the player | One binding per control. `a4+full` binds a trigger that rests at one end, as a button | `crates/neptron-input/src/player_map.rs`, `docs/spec/input-remapping.md` |
| Guided mapping | 20 steps, the sticks and L2 to R3 included. A hold of 2 s skips a step | `crates/neptron-input/src/guided.rs` |
| Port state | 20 values per device, merged per port | `crates/neptron-input/src/state.rs`, `ports.rs` |
| Core side | `Pad` answers `RETRO_DEVICE_JOYPAD` (bits and the bitmask) and `RETRO_DEVICE_ANALOG` for the left and right stick. `RETRO_DEVICE_INDEX_ANALOG_BUTTON` gives 0 | `crates/neptron-libretro/src/pad.rs` |
| Controller device | Every port gets `RETRO_DEVICE_JOYPAD` after the load. `SET_CONTROLLER_INFO` is accepted and its list is dropped | `crates/neptron-libretro/src/host.rs`, `ffi/env.rs` |
| Menus | Only the D-pad, A, B, X, L and R give menu actions. A stick moves nothing | `apps/neptron/src/nav.rs` |
| Control protocol | `input_send` and `input_script` take a `Control`; version 4 | `crates/neptron-ipc` |

What is missing for a 3D system:

1. The travel of an analog trigger. Dreamcast games read it (the accelerator of a racing game).
2. The analog value of a button for `RETRO_DEVICE_INDEX_ANALOG_BUTTON`.
3. A controller device other than the digital pad: a PlayStation core shows the sticks only to a DualShock.
4. The sticks in the menus.

## 2. The model

### 2.1 The controls

| Control | Kind | Range | New |
| --- | --- | --- | --- |
| B, Y, Select, Start, D-pad, A, X, L, R, L2, R2, L3, R3 | button | 0 or 1 | no |
| LeftX, LeftY, RightX, RightY | stick axis | -32767 to 32767, negative is left and up | no |
| L2Analog, R2Analog | trigger axis | 0 (rest) to 32767 (full travel) | yes |

- L2 and R2 stay buttons, so every reader of L2 sees what it sees today.
- L2Analog and R2Analog carry the travel. The mapper sets both from one input: L2 is down when L2Analog is at `TRIGGER_THRESHOLD` or more.
- A trigger with no analog input (a button, a hat, a digital trigger) gives 32767 when down, else 0.

### 2.2 Range and dead zone

All values are `i16`. All limits are named constants in axis units.

| Constant | Value | Rule |
| --- | --- | --- |
| `STICK_DEAD_ZONE` | 4096 | Radial: the two axes of a stick are read as one point. A point inside the circle gives 0 on both axes. Out of it, the length is scaled from 0 to 32767 and the direction is kept. Integer math in `i64` |
| `TRIGGER_DEAD_ZONE` | 1024 | Travel up to it gives 0. Above it the travel is scaled to 0 to 32767 |
| `TRIGGER_THRESHOLD` | 16384 | No change |

Today the dead zone works per axis, so a small diagonal snaps to an axis. The radial rule is an internal choice and changes no value on one axis alone.

### 2.3 Pads with fewer controls

A control that the map does not bind is always neutral (one exception: Q3).

| Pad | Sticks | L2, R2 | L3, R3 | What a 3D game gets |
| --- | --- | --- | --- | --- |
| DualShock 4, Xbox, 8BitDo Pro | 2 | analog | yes | everything |
| Switch Pro, some 8BitDo | 2 | digital (0 or 32767) | yes | full trigger when down |
| Pad with no right stick | 1 | as the pad | as the pad | right stick centred |
| SNES-style USB pad | 0 | none | none | sticks centred, no trigger (Q3) |
| Six-button pad (Saturn, Mega Drive style) | 0 | none, or the 2 extra buttons by SDL3 | none | as the row above |
| Arcade stick, 8 buttons | 0 (the lever is a hat or a D-pad) | buttons 7 and 8, digital | none | D-pad, full trigger when down |

### 2.4 The libretro side

`Pad` gets one new field, `triggers: [i16; 2]`, set from L2Analog and R2Analog. `Pad::state` answers:

| Request | Answer |
| --- | --- |
| `JOYPAD`, id 0 to 15, and the bitmask | as today |
| `ANALOG`, index `LEFT` or `RIGHT` | as today |
| `ANALOG`, index `ANALOG_BUTTON`, id `JOYPAD_L2` or `JOYPAD_R2` | the trigger value |
| `ANALOG`, index `ANALOG_BUTTON`, any other button id | 32767 when the button is down, else 0 |
| anything else | 0 |

The controller device of a port:

- The host keeps the list of each `SET_CONTROLLER_INFO` (at most `MAX_CONTROLLER_TYPES` (64) per port, the rest cut with one log line).
- A core file in `data/cores` can name a device with the new optional key `pad_device`, for example `pad_device = { id = 517, desc = "DualShock" }` (the id is illustrative: a `RETRO_DEVICE_SUBCLASS` of `RETRO_DEVICE_ANALOG`). A test holds the description to the core trace in `tests/traces`.
- After the load, each of ports 0 to 3 gets that device when the core lists it for the port, else `RETRO_DEVICE_JOYPAD` with one log line.
- **Who decides**: the core file gives the default. The setting of Q2 (b) changes it per system and per game, as `analog` or `digital`; the UI never sends an id.
- The `ANALOG` answers do not depend on the device.

| System | Core | Device to set | Reads |
| --- | --- | --- | --- |
| PlayStation | Beetle PSX HW (PC), PCSX ReARMed (Pi) | DualShock (default of Q2) or the digital pad | DualShock: sticks, L3, R3. L2 and R2 are digital on the real pad |
| Dreamcast, Naomi | Flycast | its default (`JOYPAD`); no key | left stick, L2Analog and R2Analog through `ANALOG_BUTTON` |

### 2.5 Hot plug

- A disconnect releases every control of the device, the trigger axes included (`ControlState::release_all` covers the new values).
- The device of a port is set once, after the load. A pad that joins later plays on it. A digital pad on a DualShock port gives centred sticks.
- The quick menu mask of `neptron-session` holds back L2Analog with L2 and R2Analog with R2.

## 3. Contracts that change

All changes are additions. **An ADR is needed** (rule 18: a contract change): one ADR for the trigger axes and the controller device.

| Contract | Change | Version |
| --- | --- | --- |
| `Control` in `neptron-types` | Append `L2Analog` and `R2Analog` (`l2_analog`, `r2_analog` on the wire) | The enum is appended. A wire test holds the old names |
| `InputEvent.value` doc | Add the range of a trigger axis | none |
| Control protocol (`neptron-ipc`) | `input_send` and `input_script` take the new controls | `PROTOCOL_VERSION` 4 to 5. A request of version 4 or lower with a new name is refused, as the envelope rule says |
| `neptron-libretro::Pad` | New field `triggers` | API of a crate, not a format |
| `data/cores/*.toml` | New optional key `pad_device` | `format` stays 1 (a new key with a default) |
| `config/input/pads.toml` | none: `a4+full` already binds an analog trigger | stays 1 |
| Settings schema | One entry if the owner takes Q2 (b) | append |

## 4. The guided mapping

The 20 steps stay. The L2 and R2 steps already take a half axis, so a trigger mapped by the player is analog with no new step.

- A half axis binding gives its travel to L2Analog or R2Analog (from an end rest over the whole travel, from the centre over half). A button or hat gives 0 or 32767.
- **Skip**: a 2 s hold skips one step, as today. New (Q4): a hold of `MAP_SKIP_REST_HOLD_NS` (5 s) skips every step that is left.
- New texts:
  - From step 13 (L2) on: `Hold a button to skip it. Hold longer to skip the rest.` The bar fills a second time for the rest.
  - The review names a run of skipped controls by its ends: `12 of 20 controls are set. Skipped: L2 to Right stick Y.`
  - The page of a controller: `Axis 4 + (from its end) (analog)` for a half axis on L2 or R2.

## 5. Menus

- The left stick moves the menus as the D-pad (Q1): a direction starts past `MENU_STICK_THRESHOLD` (16384), ends below `MENU_STICK_RELEASE` (8192), and repeats as the D-pad. On a diagonal the larger axis wins.
- The right stick and the trigger axes give no menu action.
- The quick menu stays Select and Start held for 0.5 s, on every pad (Q5). L3 and R3 open nothing.

## 6. Tests and bench

### 6.1 Tests

- `neptron-input`, pure: the radial dead zone (inside, on the circle, the corner, symmetry, monotonic); the trigger scale; L2 and L2Analog agree at every value; digital inputs give 0 or 32767; `release_all` zeroes the trigger axes.
- Scripted pads through the SDL3 mapper, one per row of 2.3: `dualshock4`, `digital_triggers`, `no_right_stick`, `snes_usb`, `six_button`, `arcade_8`.
- `neptron-libretro`: every row of the table in 2.4; the controller list kept and cut; the device set or `JOYPAD` with a log line.
- `neptron-testcore`: a controller list with `Test DualShock`, the device of each port and the `ANALOG_BUTTON` reads in its trace. A tier 2 case drives a trigger ramp through the control protocol.
- The guided mapping (rest skip, review text, analog binding), the left stick in the menus, the quick menu mask, the wire test of `Control` and a refused version 4 request.

### 6.2 Bench lines

New section "Input: 3D pads (S03)" in `docs/hardware-checklist.md` (`needs-hardware`): a DualShock 4 and an Xbox pad on the PC and a Pi 4 (sticks, trigger travel, L3, R3, with `examples/gamepads.rs`); a Switch Pro pad (ZL, ZR give 0 and 32767); a worn stick at rest; the menus with the left stick; a DualShock and a digital game on PlayStation (S10); partial throttle on Dreamcast (S11).

### 6.3 Facts for S10 and S11

1. The `SET_CONTROLLER_INFO` list of Beetle PSX HW and of PCSX ReARMed, and the id of the DualShock in each.
2. In which mode a DualShock starts in each core, and the core option for its analog toggle.
3. That Flycast reads the triggers through `ANALOG_BUTTON` and falls back to L2 and R2.
4. Which RetroPad controls Flycast gives to the Dreamcast L and R triggers, from its input descriptors.

## 7. Work breakdown

The work also touches `neptron-ipc`, `neptron-session`, `neptron-library`, `neptron-testcore` and, for Q2 (b), `neptron-settings`, which are not in the "Owns" column of S03. The orchestrator widens it before the task starts.

| # | Commit | Size |
| --- | --- | --- |
| 1 | `docs(adr): trigger axes and the controller device of a port` | S |
| 2 | `feat(types): the trigger axes L2Analog and R2Analog` | S, 40 lines |
| 3 | `feat(ipc): protocol 5 takes the trigger axes` | S, 60 |
| 4 | `feat(input): the travel of a trigger, from SDL3, the generic layout and the map of the player` | M, 250 |
| 5 | `feat(input): a radial dead zone for the sticks` | S, 120 |
| 6 | `feat(input): scripted pads of the 3D cases` | M, 200 |
| 7 | `feat(libretro): the analog value of a button` | S, 100 |
| 8 | `feat(libretro): keep the controller list and set the device of the core file` | M, 220 |
| 9 | `feat(library): the pad_device key of a core file` | S, 80 |
| 10 | `feat(session): the trigger axes to the core and in the quick menu mask` | S, 80 |
| 11 | `feat(testcore): a controller list and the trigger reads in the trace` | M, 150 |
| 12 | `feat(input): skip the rest of a guided mapping` | S, 120 |
| 13 | `feat(app): the left stick moves the menus` | S, 100 |
| 14 | `feat(app): the review and binding texts of analog triggers` | S, 80 |
| 15 | `feat(settings): the PlayStation pad setting` (only for Q2 (b)) | M, 150 |
| 16 | `docs: the 3D pad in the READMEs and the bench lines` | S |

About 1700 lines with tests. Commit 15 and the shoulder rule of Q3 (b) (about 80 lines) depend on the answers.

## 8. Questions for the owner

**Q1. Does the left stick also act as the D-pad?**
- (a) In the menus only. A game gets the stick as a stick and the D-pad as a D-pad, as on the real console. Recommended.
- (b) In the menus and in 2D games (a core that reads no analog input).
- (c) Nowhere.
- Default: (a).

**Q2. Which PlayStation pad, and can the player change it?**
- (a) The DualShock on every port, fixed. It starts in digital mode, as the real pad does, and a DualShock game switches it to analog itself.
- (b) The DualShock by default, and a setting `Controller type` (`DualShock`, `Digital pad`) per system and per game, applied at the next launch. Recommended: plug and play, with a fix for the rare game that refuses an analog pad.
- (c) The digital pad by default, the DualShock by setting.
- Default: (b).

**Q3. A pad with no L2 and R2 on Dreamcast.**
- (a) The triggers stay at rest. The player maps them with `Map buttons`.
- (b) When the pad has no L2 and no R2, L and R act as the triggers at full travel on Dreamcast and Naomi. Recommended: an SNES-style pad plays with no setup.
- Default: (b).

**Q4. The guided mapping on a pad with few controls.**
- (a) The 20 steps always, a 2 s hold per skip: about 16 s more on a 6-button pad.
- (b) The 20 steps, and a 5 s hold skips the rest. Recommended: one rule, quick on a small pad.
- (c) The 3D controls only when a 3D system has games in the library.
- Default: (b).

**Q5. The quick menu on a 3D pad.**
- (a) As today: Select and Start held 0.5 s on every pad. Recommended: one rule, and a game uses L3 and R3.
- (b) Also the Guide (PS, Xbox, Home) button.
- (c) Also L3 and R3 held together.
- Default: (a).

**Q6. A dead zone setting.**
- (a) A fixed value. Recommended: nothing to set up.
- (b) A setting `Stick dead zone` (Small, Normal, Large).
- Default: (a). Drift found on the bench becomes an open point.
