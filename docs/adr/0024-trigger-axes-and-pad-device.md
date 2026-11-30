# 0024: Trigger axes on the RetroPad, and the controller device of a port

- Status: accepted
- Date: 2026-11-30
- Task: S03

## Context

PlayStation and Dreamcast come in release 0.2 (`docs/spec/pad-model.md`). The owner decided the behaviour (OP-125).

The contracts of today:

- `Control` in `neptron-types` has 16 buttons and 4 stick axes. L2 and R2 are buttons: the mapper turns the travel of a trigger into 0 or 1 at half travel. `InputEvent.value` is 0 or 1 for a button.
- The control protocol (`neptron-ipc`, version 4) carries a `Control` in `input_send` and `input_script`. A response holds only names that exist in the version of its request.
- `neptron-libretro` answers `RETRO_DEVICE_ANALOG` for the two sticks only, and gives every port `RETRO_DEVICE_JOYPAD` after the load. It drops the list of `SET_CONTROLLER_INFO`.
- A Dreamcast game reads the travel of a trigger through `RETRO_DEVICE_INDEX_ANALOG_BUTTON`. A PlayStation core shows the sticks only to a port with its DualShock device, an id that the core announces in `SET_CONTROLLER_INFO`.

## Decision

1. `Control` gets two variants at its end: `L2Analog` and `R2Analog` (`l2_analog`, `r2_analog` on the wire). Their value is the travel of the trigger, 0 (rest) to 32767 (full travel). L2 and R2 stay buttons. The mapper sets a trigger and its button from one input, so L2 is down when L2Analog is at `TRIGGER_THRESHOLD` or more. A trigger with no analog input gives 0 or 32767.
2. The control protocol goes to version 5 (`TRIGGER_AXES_VERSION`). A request of version 4 or lower that names `l2_analog` or `r2_analog` is refused with `invalid_arguments`. Versions 1 to 4 stay served as they are.
3. `neptron-libretro::Pad` gets the field `triggers: [i16; 2]`. `RETRO_DEVICE_ANALOG` with `RETRO_DEVICE_INDEX_ANALOG_BUTTON` gives the trigger travel for L2 and R2, and 32767 or 0 for every other button. `input_state` reads the device through `RETRO_DEVICE_MASK`.
4. The host keeps the controller list of the core (`ControllerType`: port, id, description), at most `MAX_CONTROLLER_TYPES` per port. Before the load the frontend names the device it wants (`Host::set_pad_device`). After the load each of ports 0 to 3 gets that device when the core lists its id for the port, else `RETRO_DEVICE_JOYPAD` with one warning.
5. A core file in `data/cores` gets optional keys, with no new `format`: `pad_device = { id, name }`, the analog pad of the core and its name in the menus; `stick` (the pads of its consoles have an analog stick); `shoulder_triggers` (a pad with no L2 and no R2 presses them with L and R). The core file holds them, not the system file: a system plays on the pad of its core, and the keys stay with the other facts of the core.
6. The settings schema gets the key `input.pad_type` (`analog`, `digital`; levels game and system; default `analog`). It picks the device of rule 4: `analog` the `pad_device` of the core, `digital` `RETRO_DEVICE_JOYPAD`.

## Consequences

- Every exhaustive `match` on `Control` names the two new variants. A missed one is a build error.
- `pads.toml` does not change: the binding `a4+full` already reads an analog trigger, and now it gives its travel too.
- The port state holds 22 values per device. A disconnect and the quick menu mask release the trigger axes with their buttons.
- A core that reads `ANALOG_BUTTON` for a face button now gets 32767 for a pressed button, where it got 0. This is what RetroArch answers.
- A core that announces no controller list, or no `pad_device` in its file, gets `RETRO_DEVICE_JOYPAD` as today. So the cores of today see no change.
- The UI never sends a device id: the setting holds `analog` or `digital`, and the core file gives the id.
- S10 checks the real id and name of the DualShock in Beetle PSX HW and PCSX ReARMed, and fills `pad_device`.

## Alternatives

- L2 and R2 as axes, with a value from 0 to 32767: rejected. It changes the meaning of an existing value. Every reader of L2 (the menus, the hotkeys, a core through `JOYPAD`) would need a threshold, and an older client of the control protocol would send 1 for a full press.
- A device id in the settings file: rejected. An id belongs to one core build, and a new core would make the stored value wrong.
- The device of the port from a fixed table in the code, per system: rejected. The data files name what a system and a core have, so a new system needs no code.
