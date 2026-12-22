# 0039: A source gives the facts of a pad

- Status: accepted
- Date: 2026-12-22
- Task: T164

## Context

The page and the mapping of a controller (`docs/spec/controls.md`, sections 5 to 7) need three things that no contract of `neptron-input` gives:

1. **The USB vendor and product.** The list of known sticks (`data/input/controllers.toml`) names a controller by them. The identity of a pad (`DeviceIdentity`) is a hash, so the two numbers cannot be read back from it.
2. **The printed label of a face button.** The RetroPad letters go by position, so the button A of the RetroPad has `B` printed on it on an Xbox pad and a circle on a PlayStation pad. The player looks for what is printed.
3. **The raw inputs of a known map.** A change of one button makes a map of the player, which reads raw indices. For a pad with a known map the other buttons must stay where they are, so the change starts from the mapping of SDL3 as raw inputs.

SDL3 knows all three. Only the SDL3 source may use its types.

## Decision

1. `PadRoster` gets one method with a default: `pad_facts(&self, pad: PadKey) -> Option<PadFacts>`. The default is `None`.
2. `PadFacts` is a `Copy` value of plain types of `neptron-input`: the `PadLayout` that the backend found, the `UsbId` (two `u16`), the labels of the four face buttons (`[Option<PrintedLabel>; 4]`) and the known map as a `PlayerMap` of raw inputs. It holds no type of `sdl3` and makes no allocation.
3. A fact that the backend does not know is absent. It is never guessed. A label that SDL3 reports as unknown, a mapping that does not parse, or a vendor and product of 0 give no value.
4. The SDL3 source reads the facts one time, when the pad connects, and keeps them with the pad. The steady frame reads nothing for them.
5. `None` means that the pad is not connected, or that the source does not know facts. A caller must work with `None` and with each absent fact.
6. The scripted pads implement it, and a test sets the facts of a pad. Every wrapper of a source of pads in the app forwards it.

The kind and the labels are helpers. No binding, no map and no event depends on them. With no facts the kind comes from the counts and the name, the texts show the letters alone, and the rows of a pad with a known map cannot be changed one by one: `Map buttons` still maps all of them.

## Consequences

- The app finds the kind of a known stick with no action of the player.
- One changed button of a known pad keeps the other buttons.
- A future source (another backend) implements `pad_facts`, or leaves the default and loses only the helpers.
- The facts are of a pad, not of a port. A pad that is plugged in again gives them again.

## Alternatives

- More fields in `PadInfo`. Rejected: `PadInfo` is cloned into the roster and the relaunch file, and carries only what the port rules need.
- Let the app ask SDL3. Rejected: the types of an external library stay in the backend.
- Ask for every button again when one button of a known pad changes. Rejected: it is the full mapping, which the player did not ask for.
