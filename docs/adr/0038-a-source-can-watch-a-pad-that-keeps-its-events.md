# 0038: A source can watch a pad that keeps its events

- Status: accepted
- Date: 2026-12-21
- Task: T163

## Context

The test screen of a controller (`docs/spec/controls.md`, section 7.2) shows each raw input of one pad live: `Button 8`, `Hat 0 up`, `Axis 1 drifts: 28 %`. The trait `PadRoster` gives the raw state of a pad only through `capture`. A capture releases every control of the pad and stops its events, because the guided mapping must not let the pad drive the menus while it records a new map.

The test needs the opposite. The pad stays a normal pad: it keeps its port, its hotkeys (the blind recovery) and its place in the silent pad rule, and the app decides which of its events reach the menus. In a game the session owns the input source, and the app reaches it only through `Session::input` (a shared reference).

A known pad is read by the gamepad API of SDL3 in the standard layout, not by raw index. Its raw joystick indices mean nothing to the player, and its map does not read them.

## Decision

1. `PadRoster` gets two methods with defaults: `watch(&mut self, Option<PadKey>)` and `watched(&self) -> Watch`. A source with no pad ignores `watch` and gives `Watch::Gone`.
2. `Watch` is `Waiting` (no watch, or no poll since the request), `Pad(Watched)` or `Gone` (the pad is not connected). `Watched` is a `Copy` value: the `PadLayout` that the backend found, the `PadMap` that reads the pad now, and a `RawState`.
3. The state follows the map. A map that reads raw indices gets every raw index of the joystick, also the indices that the map does not read. The standard layout gets its buttons in the order of `PAD_BUTTON_MAP` and its axes in the order of the new `STANDARD_AXES`, with no hat.
4. A watched pad keeps every event. The watch and the capture are independent. A source has one watch: a second `watch` replaces the first.
5. The SDL3 source and the scripted pads implement it. Every wrapper of a source in the app forwards it.
6. `Session` gets `watch(&mut self, Option<PadKey>)` and `watched(&self)`, for an input source that is a `PadRoster`. They only read the pad: nothing the core gets changes.

## Consequences

- The test screen reads a pad live in the game list and in a game, with no capture, and the pad still drives the hotkeys.
- The app must hold back the UI actions of the tested pad itself. The navigator ignores the events of one device while the test shows.
- The sources fill one more fixed value per poll for one pad. The frame allocates nothing for it.
- A future source (another backend) implements `watch`, or gives `Gone`, which shows the test as a pad that went away.

- The watch ends when its pad goes away: it gives `Watch::Gone`, also after the pad is plugged in again. A replugged pad needs a new `watch`.
- The watch is of a pad, not of a port. In the menus the ports move down when a pad goes away, so a watched pad can change its port and its device id. The caller finds the port again in the roster when `roster_changes` changes.

## Alternatives

- Read the port state only (`PortStates`). Rejected: it has no raw names, mixes the keyboards of port 0 into the pad, and cannot show an input with no letter.
- Use the capture for the test. Rejected: the pad would stop playing, and in a game the session owns the source.
- Give the raw joystick state of a known pad too. Rejected: its indices are not what its map reads, so the names would not match the letters.
