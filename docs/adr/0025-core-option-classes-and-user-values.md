# 0025: Core option classes and user values

- Status: accepted
- Date: 2026-11-30
- Task: S05

## Context

Release 0.2 adds cores with many options (`docs/spec/core-options.md`). The owner decided the behaviour (OP-126).

The contracts of today:

- `neptron-libretro` answers `GET_CORE_OPTIONS_VERSION` with 0 and refuses `SET_CORE_OPTIONS`, `SET_CORE_OPTIONS_INTL`, `SET_CORE_OPTIONS_V2`, `SET_CORE_OPTIONS_V2_INTL`, `SET_CORE_OPTIONS_DISPLAY` and `SET_CORE_OPTIONS_UPDATE_DISPLAY_CALLBACK`. A core then falls back to `SET_VARIABLES`, and loses its value labels, its help texts and its visibility.
- A core file in `data/cores` has `[options]`: one value per key for every machine. Nothing says which option a player may see, and no value depends on the machine.
- A settings file keeps a `[core.<name>]` table as unknown keys (OP-022). No user value reaches a core.
- The session holds a list of `(key, value)` pairs before the load (ADR 0016). A later pair for a key wins.

## Decision

1. The host answers `GET_CORE_OPTIONS_VERSION` with 2 and accepts the version 1 and 2 calls and their `_INTL` forms (it reads the `us` part). `CoreOption` keeps the value labels, the help text, the default value of the core and a visible flag. `SET_CORE_OPTIONS_DISPLAY` sets the flag. The host calls the update display callback of the core after each change from `Host::set_option`. `SET_VARIABLES` stays as it is.
2. Each option of a core is in one class: `owned` (NEPTRON sets it and the player never sees it), `default` (the core file sets it for each machine), `shown` (the player sets it on the Game options page) or `core` (the core's own default).
3. The core file gets two optional keys, with no new `format`: `[machine.<class>]`, a table of defaults for one machine class (`pc`, `pi3`, `pi4`, `pi5`), and `[[option]]`, the class, the texts and the values of each owned or shown option. A key in `[options]` with no entry is `default`.
4. The value of a key, in order: the owned value; the user value at the game level, then at the system level; the default of the machine class; the default of every machine; the core's own default. The value of the internal resolution rule stays last and wins.
5. A settings file holds the user values of a core in the table `[core.<core id>]`, at the game and the system levels only. The settings crate checks the form of the key and the value. The app checks them against the core file: a value that is not one of the shown values, or a key that is not shown, is ignored with one log line. This closes OP-022.
6. The machine class comes from the GPU that `neptron-platform` detects: the device tree compatible strings of a Raspberry Pi GPU name the board. Any other machine is a `pc`.

## Consequences

- A core that reads its options with version 2 sees labels and categories in its own calls, and its default value need not be the first of its list. The trace lines of `xtask core-trace` keep their form: the default first, then the list in the order of the core.
- A user value never stops a launch. A key that a new core version removes is kept in the file and logged once at the launch.
- The page needs no loaded core: the core file holds the labels and the values of each shown option. So the Settings menu shows the options of a system before a game starts.
- The texts on the page are NEPTRON's, checked for length by a data test. The core's own texts are not shown.
- An owned key that a user file sets is ignored: the owned value wins, and the log names the key once.

## Alternatives

- Stay on the version 0 API: rejected. The core's visibility and its default value are lost, and a later page with every option would need the change anyway.
- User values as schema entries: rejected. The schema is static, and the keys of a core are known only from its file.
- A `core` level between system and global: rejected by the owner (OP-126, answer 2). Each system has one core, so the system level is the level of the core.
