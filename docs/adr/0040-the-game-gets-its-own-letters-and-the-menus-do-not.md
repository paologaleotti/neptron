# 0040: The game gets its own letters, and the menus do not

- Status: accepted
- Date: 2026-12-22
- Task: T165

## Context

Each core gives its actions to the letters of the RetroPad in its own way. A stick that is mapped one time has the letters at the right places of the stick, but not the right actions in every system: Neo Geo A B C D is a square on an 8-button stick, and the Mega Drive buttons are mixed. NEPTRON translates the letters for each system and each kind of controller (`docs/spec/controls.md`, sections 3 and 8).

One pad drives two things: the game, and the menus with the hotkeys. A translation that reaches the menus can take Accept, Back or the quick menu combination away from the player. Then the player cannot open the screen that repairs it.

## Decision

1. `ControlTable` (`neptron-input`) says, for each of the 16 buttons of the RetroPad in the game, which letter of the controller feeds it, or none. It is `Copy`, has a fixed size and holds no axis.
2. `Session` gets `set_controls(port, table)` and `controls(port)`. A launch starts with `ControlTable::SAME` on each port. A table acts from the next core frame.
3. The session applies the table to the pad of a port as the last step before `Host::set_pad`, after the menu mask. The mask holds letters of the controller back, so a button that is held at resume stays held back with any table.
4. **Safety rule: the menus read the letters of the controller only.** The port states, the input events, the hotkeys, the quick menu combination and the blind recovery hold never go through a table. No layout and no later override can change them.
5. The travel of a trigger of the game follows its letter: the travel of the controller trigger that feeds it, or 0 and the full travel for a button. The sticks pass as they are.
6. `Session::input_descriptors()` gives the words of the core for its inputs to the app, which reaches the host only through the session.
7. The settings files get the table `[controls]` with the key `layout`, at the game and the system levels. The addition is append-only: an older build keeps the table and ignores it.

A table is always one-to-one: one button does one action of the game. `ControlTable::one_to_one` refuses a layout that puts two actions on one button, and `ControlTable::with` swaps two buttons. `[controls.letters]` holds the buttons of the player, at the game, the system and the global levels. `OverrideLayers::resolve` puts them on top of the layout, and only there can an action have no button (`docs/spec/controls.md`, section 8.3).

## Consequences

- The quick menu opens with the same two buttons in every game, with any layout and with a damaged layout file.
- The app decides which table a port gets. The session decides nothing.
- The frame thread copies nothing and allocates nothing for a table. The app sets the tables at launch, at a change of the layout or of a button, and when a controller comes, goes or moves.
- The table belongs to a port. The keyboard shares port 0 with the first pad, so in a game it goes through the table of that pad.

## Alternatives

- Translate in the mapper of `neptron-input`, as a map of the pad for each game. Rejected: the menus and the hotkeys read the mapper.
- Use the device types of the cores (FinalBurn Neo Modern). Rejected: each core has its own types or none, and the words of the descriptors change with the type.
- Use the remap files of RetroArch. Rejected: they belong to one core each, and NEPTRON has its own settings, levels and resets.
