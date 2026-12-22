# Pad model for 3D systems

This spec defines the pad for PlayStation (S10) and for Dreamcast and Naomi (S11). Task S03 builds it. The owner answered the questions of section 8 on 2026-11-30 (OP-125).

A statement about libretro comes from `libretro.h`. A statement about a core is a fact that S10 or S11 checks (section 6.3).

## 0. The owner's decisions

- Q1 (b): the left stick acts as the D-pad in the menus, and in each game of a system that has no stick. The core file says it (key `stick`).
- Q2 (b): on PlayStation the pad is a DualShock by default. It starts in digital mode, as the real pad does. A setting for each system and each game chooses "DualShock" or "Digital".
- Q3 (b): on Dreamcast and Naomi, a pad with no L2 and no R2 uses L and R as the triggers at full travel. The core file says it (key `shoulder_triggers`).
- Q4 (b): a hold of 5 s skips the controls that remain. The steps follow the kind of the controller since T164 (`docs/spec/controls.md`, 6.3): a gamepad and the kind `Other` have a step for every control.
- Q5 (a): the quick menu stays on Select and Start.
- Q6 (a): one fixed dead zone, no setting.

## 1. Today

Most of the pad is built.

| Part | As built | File |
| --- | --- | --- |
| Controls | 16 buttons (L2, R2, L3, R3 included) and 4 stick axes | `crates/neptron-types/src/event.rs` (`Control`) |
| Known pad (SDL3) | Sticks through `STICK_DEAD_ZONE` (4096), per axis. Triggers become the buttons L2 and R2 at `TRIGGER_THRESHOLD` (16384). The analog travel is lost | `crates/neptron-input/src/pad_map.rs` |
| Generic layout | Buttons 6 and 7 are L2 and R2, buttons 10 and 11 are L3 and R3, axes 0 to 3 are the sticks | `crates/neptron-input/src/generic_layout.rs` |
| Map of the player | One binding per control. `a4+full` binds a trigger that rests at one end, as a button | `crates/neptron-input/src/player_map.rs`, `docs/spec/input-remapping.md` |
| Guided mapping | The steps of the kind of the controller; for a gamepad the sticks and L2 to R3 included. A hold of 2 s skips a step | `crates/neptron-input/src/guided.rs` |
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
| `STICK_DEAD_ZONE` | 4096 | No change: per axis, scaled from 0 to 32767 past it |
| `TRIGGER_DEAD_ZONE` | 1024 | Travel up to it gives 0. Above it the axis is the raw travel, so L2 and L2Analog agree at the threshold |
| `TRIGGER_THRESHOLD` | 16384 | No change |

The stick keeps the dead zone of today (Q6). A radial dead zone is a later choice of the code, if the bench asks for it.

### 2.3 Pads with fewer controls

A control that the map does not bind is always neutral, with one exception: on a core with `shoulder_triggers`, a pad with no L2 and no R2 binding presses L2 and R2 at full travel with L and R (Q3). L and R still give L and R, so the menus keep them.

| Pad | Sticks | L2, R2 | L3, R3 | What a 3D game gets |
| --- | --- | --- | --- | --- |
| DualShock 4, Xbox, 8BitDo Pro | 2 | analog | yes | everything |
| Switch Pro, some 8BitDo | 2 | digital (0 or 32767) | yes | full trigger when down |
| Pad with no right stick | 1 | as the pad | as the pad | right stick centred |
| SNES-style USB pad | 0 | none | none | sticks centred; L and R as the triggers on Dreamcast (Q3) |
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
- A core file in `data/cores` can name its analog pad with the new optional key `pad_device`, for example `pad_device = { id = 517, name = "DualShock" }`. The id is the one that the core announces, a `RETRO_DEVICE_SUBCLASS` of `RETRO_DEVICE_ANALOG` or `RETRO_DEVICE_JOYPAD` (S10 reads the real one). The name is the text of the menus.
- The setting `input.pad_type` (`analog`, `digital`; levels game and system; default `analog`) chooses it. `analog` gives the device of `pad_device`, `digital` gives `RETRO_DEVICE_JOYPAD`. A core with no `pad_device` always gets `RETRO_DEVICE_JOYPAD`.
- After the load, each of ports 0 to 3 gets that device when the core lists its id for the port, else `RETRO_DEVICE_JOYPAD` with one warning in the log.
- `input_state` masks the device with `RETRO_DEVICE_MASK`, so a subclass reads as its base device. The `ANALOG` answers do not depend on the device of the port.

| System | Core | Device to set | Reads |
| --- | --- | --- | --- |
| PlayStation | Beetle PSX HW (PC), PCSX ReARMed (Pi) | DualShock (default) or the digital pad (setting) | DualShock: sticks, L3, R3. L2 and R2 are digital on the real pad |
| Dreamcast, Naomi | Flycast | `JOYPAD`; no key | left stick, L2Analog and R2Analog through `ANALOG_BUTTON` |

### 2.5 Hot plug

- A disconnect releases every control of the device, the trigger axes included (`ControlState::release_all` covers the new values).
- The device of a port is set once, after the load. A pad that joins later plays on it. A digital pad on a DualShock port gives centred sticks.
- The quick menu mask of `neptron-session` holds back L2Analog with L2 and R2Analog with R2.
- A pad that connects in a game of a core with `shoulder_triggers` gets the rule at its connect, as every other pad.

## 3. Contracts that change

All changes are additions. **An ADR is needed** (rule 18: a contract change): one ADR for the trigger axes and the controller device.

| Contract | Change | Version |
| --- | --- | --- |
| `Control` in `neptron-types` | Append `L2Analog` and `R2Analog` (`l2_analog`, `r2_analog` on the wire) | The enum is appended. A wire test holds the old names |
| `InputEvent.value` doc | Add the range of a trigger axis | none |
| Control protocol (`neptron-ipc`) | `input_send` and `input_script` take the new controls | `PROTOCOL_VERSION` 4 to 5. A request of version 4 or lower with a new name is refused, as the envelope rule says |
| `neptron-libretro::Pad` | New field `triggers` | API of a crate, not a format |
| `data/cores/*.toml` | New optional keys `pad_device` (`id`, `name`), `stick` and `shoulder_triggers` (default `false`) | `format` stays 1 (a new key with a default) |
| `config/input/pads.toml` | none: `a4+full` already binds an analog trigger | stays 1 |
| Settings schema | New key `input.pad_type` | append; the schema version stays 1 |
| `neptron-testcore` script | Version 7, setup line `controllers` | append |

## 4. The guided mapping

The kind of the controller gives the steps (`docs/spec/controls.md`, 6.3). The L2 and R2 steps take a half axis, so a trigger mapped by the player is analog with no new step.

- A half axis binding gives its travel to L2Analog or R2Analog (from an end rest over the whole travel, from the centre over half). A button or hat gives 0 or 32767.
- **Skip**: a 2 s hold skips one step, as today. New (Q4): a hold of `MAP_SKIP_REST_HOLD_NS` (5 s) skips the step and every step that is left. The trial follows at the release.
- The note of a skipped step: `L2 skipped. Hold: skip the rest.` The hint band says `Hold: skip`.
- After a rest skip the trial follows, or `Layout not complete` when a direction, A or B has no input.

## 5. The left stick as the D-pad, menus and settings

- `StickDpad` in `neptron-input` turns the left stick into the four directions. Each axis is its own: a direction starts at `STICK_DPAD_PRESS` (16384) and ends below `STICK_DPAD_RELEASE` (8192). A diagonal gives two directions, as a hat.
- **Menus**: the navigator reads the left stick of each device with it. A direction repeats as the D-pad.
- **Games**: with a core whose file has no `stick` key, the session adds the directions of the left stick of each port to its D-pad. The core still gets the stick values. With `stick` the core gets the stick only.
- The right stick and the trigger axes give no menu action.
- The quick menu stays Select and Start held for 0.5 s, on every pad (Q5). L3 and R3 open nothing.
- **The Controller type row**: the first page of the quick menu shows `Controller type` after the volume, at the game level. Its options are the `name` of `pad_device` (`DualShock`) and `Digital`. The help of each option:
  - DualShock: `Two sticks; it starts in digital mode. From the next start.`
  - Digital: `The plain controller of the console, no sticks. From the next start.`
  A change takes effect at the next start of the game, so each help says it. In a game whose core has no `pad_device` the row is disabled with `Not for this system`. The system level has no row yet: the settings file sets it, and the system page of task S05 can show it.

## 6. Tests and bench

### 6.1 Tests

- `neptron-input`, pure: the trigger scale and its dead zone; L2 and L2Analog agree at every value; digital inputs give 0 or 32767; `release_all` zeroes the trigger axes; the shoulder rule; `StickDpad` at its limits.
- Scripted pads through the mapper, one per row of 2.3: a DualShock-class pad, digital triggers, a pad with no right stick, an SNES-style pad, an arcade stick.
- `neptron-libretro`: every row of the table in 2.4; the controller list kept and cut; the device set, or `JOYPAD` with a log line.
- `neptron-testcore` (script version 7, line `controllers`): it announces a controller list with `Test DualShock`, and logs at info level the device of each port and the values that it reads on port 0 (`ANALOG_BUTTON` L2 and R2, the left stick), each frame they change. The session tests read the log.
- The guided mapping (rest skip), the left stick in the menus and in a game, the quick menu mask, the Controller row, the wire test of `Control` and a refused version 4 request.

### 6.2 Bench lines

New section "Input: 3D pads (S03)" in `docs/hardware-checklist.md` (`needs-hardware`): a DualShock 4 and an Xbox pad on the PC and a Pi 4 (sticks, trigger travel, L3, R3, with `examples/gamepads.rs`); a Switch Pro pad (ZL, ZR give 0 and 32767); a worn stick at rest; the menus with the left stick; a DualShock and a digital game on PlayStation (S10); partial throttle on Dreamcast (S11).

### 6.3 Facts for S10 and S11

1. The `SET_CONTROLLER_INFO` list of Beetle PSX HW and of PCSX ReARMed, and the id of the DualShock in each.
2. In which mode a DualShock starts in each core, and the core option for its analog toggle. The owner's rule: it starts in digital mode.
3. That Flycast reads the triggers through `ANALOG_BUTTON` and falls back to L2 and R2.
4. Which RetroPad controls Flycast gives to the Dreamcast L and R triggers, from its input descriptors.

## 7. Work breakdown

As built, the commits follow this order with two more: `feat(input): the left stick as the D-pad` and `feat(app): the pad of a game and the Controller row` carry the stick rule and the Controller row. The Controller row shows in the quick menu of every game, and is disabled with `Not for this system` for a core with no `pad_device`: so the UI crawler finds it in a game of any system.

| # | Commit | Size |
| --- | --- | --- |
| 1 | `docs(adr): trigger axes and the controller device of a port` | S |
| 2 | `feat(types): the trigger axes L2Analog and R2Analog` | S |
| 3 | `feat(ipc): protocol 5 takes the trigger axes` | S |
| 4 | `feat(input): the travel of a trigger` | M |
| 5 | `feat(input): L and R as the triggers of a pad with none` | M |
| 6 | `feat(input): the left stick as the D-pad` (`StickDpad`) | S |
| 7 | `feat(input): skip the rest of a guided mapping` | S |
| 8 | `feat(libretro): the analog value of a button` | S |
| 9 | `feat(libretro): keep the controller list and set the pad device` | M |
| 10 | `feat(testcore): a controller list and the report of its reads` | M |
| 11 | `feat(library): the pad keys of a core file` | S |
| 12 | `feat(settings): the controller type` | S |
| 13 | `feat(session): the pad of a game` | M |
| 14 | `feat(app): the pad of a game and the Controller row` | M |
| 15 | `feat(app): the left stick moves the menus` | S |
| 16 | `docs: the 3D pad in the READMEs and the bench lines` | S |

## 8. Questions for the owner

The owner's answers are in section 0. The questions as they were asked:

**Q1. Does the left stick also act as the D-pad?**
- (a) In the menus only. A game gets the stick as a stick and the D-pad as a D-pad, as on the real console. Recommended.
- (b) In the menus and in 2D games (a core that reads no analog input).
- (c) Nowhere.
- Default: (a).

**Q2. Which PlayStation pad, and can the player change it?**
- (a) The DualShock on every port, fixed. It starts in digital mode, as the real pad does, and a DualShock game switches it to analog itself.
- (b) The DualShock by default, and a setting `Controller type` (`DualShock`, `Digital`) per system and per game, applied at the next launch. Recommended: plug and play, with a fix for the rare game that refuses an analog pad.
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
