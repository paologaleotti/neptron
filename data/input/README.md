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

`layouts.toml`: the buttons of the games of each system on each kind of controller. The image installs it beside the mappings, and the app reads it at the start. `docs/spec/controls.md`, section 8, has the tables, the defaults and their sources.

- Format 1: `[[system]]` with `system`, `core` and `[[system.layout]]` entries: `id`, `name`, `short` (optional, for a narrow column), `source`, `needs_check` (optional) and one table for each kind that has the layout (`gamepad`, `pad6`, `stick6`, `stick8`, `other`). A new optional key keeps format 1.
- A table has `letter of the game = "letter of the controller"` for the letters that change. It must be one-to-one. An empty table changes nothing.
- The first layout with a table for a kind and no `needs_check = true` is the default of the kind.
- The settings of the player store the `id`: never change one.
- A damaged layout gives a line in the log, and the whole entry of its system is skipped. The other systems still load.
