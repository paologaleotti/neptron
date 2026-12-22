# data/input

`gamecontrollerdb.txt`: the NEPTRON gamepad mappings, in the `gamecontrollerdb` format of SDL3. The image installs it as `/usr/share/neptron/input/gamecontrollerdb.txt`. The gamepad source reads it when it opens and gives each good line to SDL3, where it replaces the built-in mapping of the same GUID. `docs/spec/input-generic-pads.md` has the order of the mapping sources.

- Add an entry only with a source that can be cited, in a comment above the entry.
- The community `SDL_GameControllerDB` is not copied here. The images ship it, unchanged and under the zlib licence, from its own Buildroot package (`os/package/sdl-gamecontrollerdb`, ADR 0017), and the lines of this file win over its lines.
- A damaged line gives a line in the log and is skipped. The other lines still load.

`controllers.toml`: the kind (the shape) of controllers with a known map, by USB vendor and product. The image installs it beside the mappings, and the app reads it at the start. It chooses the drawing and the names of the places on the page and in the mapping of a controller. It limits nothing, and the player can change the kind. `docs/spec/controls.md`, section 5, has the order of the sources of a kind.

- Format 1: `[[controller]]` with `vendor` and `product` (4 hex digits), `name` (for the reader), `kind` (`gamepad`, `pad6`, `stick6`, `stick8`, `other`) and `source`. A new optional key keeps format 1.
- Add an entry only with a `source`. An entry with no source is skipped.
- A different button order of a known controller is a line in `gamecontrollerdb.txt`, not a key here.
- A damaged entry gives a line in the log and is skipped. A missing or damaged file gives an empty list.
