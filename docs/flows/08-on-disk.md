# 8. Settings and files on disk

This page says where NEPTRON keeps each file, who writes it, when, and how: the four partitions of the PC stick, the RAM folders, the settings files and their three levels, the guard record, the relaunch file, the saves on the share with their `.bak` and their last good copy, the save states, the library cache, and the log and the hot folder of the development image. [Power-on to first picture](01-power-on.md) has the mounts at boot and the first-boot share partition. [The screens](07-screens.md) has the menu changes and the keep prompt.

## Diagrams

### The stick and the RAM folders

```mermaid
flowchart LR
    DISK["USB stick, MBR"] --> P1["1: boot, FAT, 64 MiB<br/>label NEPTRONBOOT"]
    DISK --> P2["2: root, EROFS, 384 MiB<br/>read-only"]
    DISK --> P3["3: state, ext4, 256 MiB in the image<br/>label neptron-state, at /state"]
    DISK -->|"made at the first boot"| P4["4: share, exFAT, rest of the disk<br/>label NEPTRON, at /share"]
    RAM["RAM file system"] --> RUN["/run/neptron<br/>next.toml, storage.toml, network.toml, hold, control.sock"]
```

### The state partition

```mermaid
flowchart TD
    S["/state"] --> C["config"]
    C --> G["global.toml"]
    C --> SY["systems/system.toml"]
    C --> GA["games/system/game.toml"]
    C --> IN["input/pads.toml"]
    C --> NO["notices.toml"]
    S --> SV["saves/system<br/>only while the share does not work"]
    S --> LG["last-good/system<br/>game.srm, game.srm.write"]
    S --> V["video/guard.toml"]
    S --> CA["cache/library.cache"]
    S --> SP["share-pending<br/>first boot only"]
    S --> FR["share-format-request<br/>until the next boot"]
    S --> H["hot<br/>development image"]
    S --> L["log/neptron<br/>development image"]
    S --> D["dropbear<br/>development image"]
```

### The share partition and the image data

```mermaid
flowchart TD
    SH["/share"] --> R["roms"]
    R --> RS["one folder per system file<br/>made at every boot"]
    SH --> B["bios<br/>system folder of the cores"]
    SH --> SV["saves/system<br/>game.srm, game.srm.bak"]
    SV --> ST["game.states<br/>slot-01 to slot-10, resume"]
    DATA["/usr/share/neptron<br/>read-only"] --> M["monitors<br/>presets"]
    DATA --> SK["skins/default/skin.toml"]
    DATA --> SYS["systems"]
    DATA --> AR["arcade/core.idx"]
    CORES["/usr/lib/libretro<br/>read-only"] --> CO["the core libraries"]
```

### Who writes what

No file write runs on the frame thread. Each write goes to a thread of its own over a bounded channel.

```mermaid
flowchart LR
    FT["Frame thread"] -->|"Job, channel of 16"| W["neptron-writer thread"]
    W -->|"Storage::apply"| SET["config/*.toml"]
    W -->|"record::save"| GR["video/guard.toml"]
    W -->|"write_cache"| LC["cache/library.cache"]
    FT -->|"save RAM copy, 2 buffers"| SR["save-ram thread"]
    SR -->|"SaveTarget::write"| SRM["share/saves/system/game.srm<br/>and .bak"]
    SR -->|"SaveTarget::write"| LG["state/last-good/system<br/>note, then copy"]
    FT -->|"state buffer"| SS["save-states thread"]
    SS --> STF["share/saves/system/game.states"]
    FT -->|"log line, queue of 256"| LW["log writer thread"]
    LW -->|"standard error"| OUT["ttyS0, or svlogd<br/>on the development image"]
    BOOT["Shell::boot, before the first frame"] -->|"record::save"| GR
    END["End of the run"] -->|"relaunch::write"| NX["/run/neptron/next.toml"]
```

## States and screens

### Every file

| Path | What it holds | Written by | Write rule | Lost when deleted |
| --- | --- | --- | --- | --- |
| `/state/config/global.toml` | Settings at the global level | The writer thread, on a menu change | `Storage::apply`: read the file again, edit in place, temp file, fsync, rename, fsync of the folder | The settings go back to the built-in defaults |
| `/state/config/systems/<system>.toml` | Settings for one system | As above | As above | The system inherits the global values |
| `/state/config/games/<system>/<game>.toml` | Settings for one game. `<game>` is the path of the ROM file below its system folder, with no extension: `Chrono Trigger` for `roms/snes/Chrono Trigger.sfc`, `hacks/Chrono Trigger` for `roms/snes/hacks/Chrono Trigger.sfc`. Two files with the same name in one folder (`.sfc` and `.zip`) share one file. A game in a folder with no file yet gets a copy of the flat file `games/<system>/<name>.toml` at its first launch, when no game of that name is at the top of the system folder; the flat file stays. The copy is made once (`<name>.toml.adopted` records it), and two games of one name in two folders each take one copy. A moved or renamed ROM or folder leaves its file behind | As above | As above | The game inherits the system values |
| `/state/config/input/pads.toml` | The controller layouts the player made: `version`, one `[[pad]]` per identity with its bindings. Not a schema key | The writer thread, at `Keep` of a guided mapping and at `Reset layout` | `atomic::write` | The pads go back to their known or generic layout. `docs/spec/input-remapping.md`, "Where the map is stored", has the format |
| `/state/config/notices.toml` | The one-time notices shown already (`format`, `shown`) | The writer thread (`Job::Notices`) | `atomic::write` | The one-time notices show again |
| `/state/video/guard.toml` | The guard record: `version`, `failed_boots`, `safe_mode`, `last_known_good` (`kind` = `profile` or `edid`, `id`), `output`, `monitor` (the identity of the monitor of the confirmation: `edid-` and the FNV-1a 64 hash of its EDID in hex, or `none`) | `Shell::boot` before the first modeset; later the writer thread | `atomic::write`: temp file, fsync, rename, fsync of the folder | No last known good, no failed boots: the next boot opens the boot prompt (see [the guard](03-guard.md)) |
| `/share/saves/<system>/<game>.srm` | The save RAM of a game. `<system>` is the `folder` of the system file. `<game>` is the path of the ROM file below its system folder with no extension (for a zip, the archive name): `Chrono Trigger.srm` for a game at the top, as RetroArch names it, `hacks/Chrono Trigger.srm` for a game in the folder `hacks`. Two files with the same name in one folder (`.sfc` and `.zip`) share one save, as in RetroArch. A game in a folder with no save yet gets a copy of the flat save `<name>.srm` at its first launch, when no game of that name is at the top of the system folder; the flat save stays. The copy is made once (`<name>.srm.adopted` records it), so a save removed later does not come back; two games of one name in two folders each take one copy. A moved or renamed ROM or folder leaves its save behind | The `save-ram` thread | The note is set, then a temp file, fsync, rename and fsync of the folder on the share, then the last good copy, then the note is removed. Before the first write of a game session the old `.srm` is copied to `.srm.bak`. A file that a computer changed during play is kept as `.srm.kept-<n>` first | The game starts with no save. NEPTRON puts the last good copy on the share as `<game>.srm.kept-<n>`; the `.bak` holds the save from the start of the last session |
| `/share/saves/<system>/<game>.srm.bak` | The save RAM as it was when the last game session started, or just before the last load of a save state | As above | As above | Only the backup |
| `/share/saves/<system>/<game>.states/` | The save states: `slot-01.state` to `slot-10.state` and `resume.state`, each with its picture. `docs/spec/save-states.md` has the format | The `save-states` thread | Temp file, fsync, rename, fsync of the folder | Only the states |
| `/share/saves/<system>/` (other files) | The files that a core writes itself, for example `fbneo/<driver>.fs` | The core | The core's own | What the core kept there |
| `/state/last-good/<system>/<game>.srm` | The last save RAM that NEPTRON wrote to the share with no error | The `save-ram` thread | Temp file, fsync, rename, fsync of the folder | The next write makes it again. Until then a cut write on the share has no copy to restore |
| `/state/last-good/<system>/<game>.srm.write` | The note "a write to the share is in progress", with the length and the CRC-32 of the bytes | The `save-ram` thread | As above, and removed after the last good copy | A cut write on the share is not seen |
| `/state/saves/<system>/` | The internal folder: the same files as on the share, while the share does not work. See "The place of the saves" | As on the share | Temp file, fsync, rename, one `.bak`; no note and no last good copy | The saves that did not move to the share yet |
| `/state/cache/library.cache` | The game index: games with their size, and the time of each folder the scan read (format version 2) | The writer thread, after a scan | Temp file, sync, rename, sync of the folder. At most `MAX_CACHE_BYTES` = 16 MiB | Nothing: the list is empty until the scan ends, then the scan fills it, and the next refresh reads every folder |
| `/state/share-pending` | The first-boot marker: `partition 4 made at <date>`, then `start=<sector>` and `size=<sectors>` of the planned partition 4 | `S06neptron-storage`, before `sfdisk`. Removed when partition 4 holds a filesystem signature, after the first mount, or when the table read back has no partition 4 as planned. Kept when the table cannot be read back, and after any other failed boot | `echo` and `sync` | Partition 4 is not formatted while it is empty. See [Power-on](01-power-on.md) |
| `/state/log/storage.log` | The lines of `S06neptron-storage` of the last boots, each boot after a line `== boot <date>` | `S06neptron-storage`, at the end of each boot with `/state` on disk | Old lines and the new ones through `tail -n 300` to `storage.log.new`, then rename and sync. At most `STORAGE_LOG_LINES` = 300 lines | Nothing: a log only |
| `/state/share-format-request` | The format request of the user: `device=`, `start=`, `size=`, `type=`, one line each, the numbers of the offer in `storage.toml` | The frontend, on the confirm of `Settings > Machine > Format share`, through its writer thread | Temp file, fsync, rename | `S06neptron-storage` reads it at the next boot, removes it and syncs before anything else for the share, then formats only when the disk still matches it and every rule holds. See [Power-on](01-power-on.md) |
| `/run/neptron/storage.toml` | What `S06neptron-storage` mounted at `/state` and `/share`: `state`, `share` (`partition` or `ram`), `state_reason`, `share_reason`; with a format offer `share_fix = "format"`, `share_fix_device`, `share_fix_start`, `share_fix_size`, `share_fix_type`; after a format request `share_format` (`done`, `refused`, `failed`) and `share_format_reason` | `S06neptron-storage` at boot | A plain write before the frontend starts | RAM only. No file: no notice. The same lines, and every other line of the script, are in `/var/log/messages` with the tag `neptron-storage` |
| `/run/neptron/library-scanned` | An empty marker: a scan of every folder reached the library cache in this power cycle, so a return to the list may trust the folder times of the cache | The writer thread, after the cache write of a full scan | A plain write | RAM only. No file: the next return to the list reads every folder |
| `/run/neptron/next.toml` | The relaunch file: `version` = 1, the game (`system`, `path`) or none, a `notice` | The frontend at the end of a run, before exit 75 | `atomic::write` | RAM only. A start with no file is a new boot |
| `/run/neptron/safe-notice-shown` | Present: a start of this power cycle showed the safe-mode notice | The frontend | | RAM only. The notice shows again |
| `/run/neptron/pad-notes.toml` | The pads whose notices this power cycle showed, and the pads the silent pad rule checked | The writer thread (`Job::PadNotes`) | `atomic::write` | RAM only |
| `/run/neptron/output` | The connector of this boot | The first run of a boot, when the output rule chose it (`boot_output.rs`) | `atomic::write` | RAM only. The first run of a boot removes it before it chooses |
| `/state/cache/mesa/` | The Mesa shader cache, at most 64 MiB | Mesa, with `MESA_SHADER_CACHE_DIR` from the `mesa-cache` script | Mesa's own | Nothing: a cache |
| `/state/cache/share-scan` | The result of the last old-share scan of the format offer | `S06neptron-storage` | | Nothing: the next boot scans again |
| `/state/network-share-off` | Present: the SMB share and mDNS do not start | The user, over SSH | | The share is on |
| `/run/neptron/network.toml` | `version` = 1, `host_name`, one `[[address]]` table (`port`, `ipv4`) for each wired port with a lease | `net-address`, from the hook of `udhcpc` and from `S40neptron-network` | A temp file of its own (`.network.toml.<pid>.new`) and a rename, only when the content changes; a `flock` on `address.lock` | RAM only. The next lease event or boot writes it again |
| `/run/neptron/hold` | Present: the launch script does not start the launcher | The `stop` script, the bench tools | `touch` | RAM only |
| `/run/neptron/control.sock` | The control socket (`DEFAULT_SOCKET_PATH`) | The frontend | | See [Control and bench](09-control-and-bench.md) |
| `/share/roms/<system>/` | The ROMs. The image makes one folder per file of `data/systems` (`arcade`, `megadrive`, `neogeo`, `nes`, `snes`) | The user; `S06neptron-storage` makes the folders | NEPTRON never writes or deletes a ROM | |
| `/share/bios/` | BIOS files. The cores get it as their system folder | The user | Never written by NEPTRON | |
| `/usr/share/neptron/` | Monitor presets, the skin, the system definitions, the arcade index of each core (`arcade/<core>.idx`) | The image | Read-only | |
| `/state/hot/` | Development image: `bin/neptron`, `bin/neptron-launch`, `bin/neptronctl`, `share/neptron` | `cargo xtask os push` | `.new` files moved in place, then `sync` | The image's own binaries run again |
| `/state/hot/DISABLED` | Development image: present, the hot folder is not used | The user | | |
| `/state/log/neptron/current` | Development image: the output of the launcher and the frontend | `svlogd` | A new file at 4 MiB (`s4194304`), 2 old files kept (`n2`) | Only the log |
| `/state/dropbear/` | Development image: the SSH host keys | Dropbear, at its first start | | A new host key at the next start |

### The place of the saves

The saves of the games are on the share, so a computer can copy them over the network or from the stick. `docs/spec/saves-on-share.md` has the full rules.

- At each start, before the game list or the game, the frontend checks that the share works: it is a mounted partition, it is not read-only, and a small test file in `/share/saves` writes and reads back.
- When the share works, every file of `/state/saves` moves to `/share/saves`, at the same relative path. A file is removed inside only after its copy was read back and synced. Two files of one name with different content are both kept: one gets the suffix `.kept-<n>`. The notice is "Saves moved to the share."
- When the share does not work, or a file did not move, the saves stay in `/state/saves`, and the notice "Saves are kept inside the machine until the share works." shows once per power cycle. A game with a file left in `/state/saves` plays from there.
- When a write to the share fails during play, the same bytes go to `/state/saves` at once, and so do all later writes of the session. The next start with a working share moves them.

### The three settings levels

| Level | File | Keys that the level allows |
| --- | --- | --- |
| Game | `games/<system>/<game>.toml` | `display.style`, `display.refresh_policy`, `display.scanlines`, `display.scanline_strength`, `display.tv_width`, `display.vertical`, `display.panel_scale`, `audio.volume` |
| System | `systems/<system>.toml` | The same eight keys |
| Global | `global.toml` | Every key: also `display.output`, `display.monitor`, `display.tv`, `display.screensaver`, `display.screensaver_minutes`, `audio.output`, `input.menu_hold_start_seconds` |

A value resolves in this order: game, then system, then global, then the built-in default. The built-in defaults are `display.output` = `auto`, `display.monitor` = `auto`, `display.style` = `auto`, `display.refresh_policy` = `exact`, `input.menu_hold_start_seconds` = 0, `display.scanlines` = `auto`, `display.scanline_strength` = 75, `display.tv` = `auto`, `display.tv_width` = `aspect`, `display.vertical` = `exact`, `display.panel_scale` = `auto`, `display.screensaver` = `true`, `display.screensaver_minutes` = `5`, `audio.volume` = 80, `audio.output` = `auto`. `keys.txt` (see Source) lists every key with its levels and type. The key `display.style` is the key `style` in the table `[display]`. Each write adds `schema_version` = 1 at the top level. A new file gets mode `NEW_FILE_MODE` = `0o644`.

## Transitions

When each file is read and written.

| File | Read | Written | Constant = value |
| --- | --- | --- | --- |
| `global.toml` | Twice at each start: `kms::run` reads `display.output` and `display.monitor` before the display opens, then `Config::load` reads the whole layer | On a change in the menus, through the writer thread. See [The screens](07-screens.md) for which change writes at once and which waits for the keep prompt | `CHANNEL_JOBS` = 16 |
| `systems/<system>.toml`, `games/<system>/<game>.toml` | At the start of a game run only. The game list run reads the global layer only | As above | |
| `guard.toml` | At each start (`record::load`). The start uses the `[[places]]` entry of its connector and monitor identity only (`record::for_place`); a file with no `places` is one place from its top `output`, `monitor` and `last_known_good`. The entries of other places stay in the file | At each new boot, before the first modeset; at a relaunch only when the record changed. Later, through the writer thread, each time the guard step has a record to save, and at the clean end of a run (the run marker `run_open`). Each write keeps every place (`record::merge`); the top fields repeat the place used last, so an older build reads the file | `RECORD_VERSION` = 1, `PLACES_MAX` = 8 |
| `next.toml` | At each start, then removed (`relaunch::take`). A file that does not parse, has another version, or names a game path outside the ROM folder is removed and the start is a new boot | At the end of a run that relaunches: a game launch, the end of a game, a game that did not start | `RELAUNCH_VERSION` = 1, `RELAUNCH_EXIT_CODE` = 75 |
| `<game>.srm` | At game launch, before the first frame, from the share folder or the internal folder (see "The place of the saves"). A file longer than the core's save RAM loads only the first part; the rest (the tail) is kept and written after the save RAM at each write | When the save RAM changed: every 30 s while the game runs, when the quick menu opens, and when the game ends (also on SIGTERM) | `SAVE_RAM_FLUSH_INTERVAL_NS` = 30 s, `MAX_SAVE_RAM_BYTES` = 16 MiB |
| `<game>.states/*.state` | When the player opens a list of the slots or loads a slot, and at the launch of a game with "Resume on start" | On `Save state`, and at `Quit game` with "Resume on start" | |
| `library.cache` | At each start (`Library::load`). A return to the list compares its folder times with the folders (`refresh`) | After a scan of `/share/roms`: at each start of the game list, and after `Rescan games` | `MAX_CACHE_BYTES` = 16 MiB, `CACHE_VERSION` = 2 |
| `/state/hot/*` | By the development launch script, at each launcher start | By `cargo xtask os push` | |

Hand edits: the files are plain TOML. A hand edit takes effect at the next start of the frontend. Each launch of a game and each return to the list is a new start. `Storage::apply` reads the file again before it writes, so a menu change to one key keeps a hand edit to another.

## What can go wrong

| Case | What the user sees | Way out |
| --- | --- | --- |
| A settings file does not parse, is not UTF-8 or cannot be read | A warning notice with the file and the error. The file reads as empty, so the level below applies. `Storage::apply` refuses to write the file, so the user's text stays | Fix the file by hand |
| An unknown key, a wrong type or a value out of range | A warning notice per issue, as `<path>: <issue>`. An unknown key is kept in the file. A bad value is skipped and the level below applies | Fix the key by hand |
| The guard record cannot be read or does not parse | Warning: `<error>; the guard starts with no last known good` | None needed. The next save writes a good file |
| The guard record has another version | Warning: `the guard record has version <n>; this build reads version 1; the guard starts with no last known good` | None needed |
| The guard record cannot be written at boot (full or read-only state) | `Safe mode: the guard record cannot be written (<error>). This start uses the safe picture.` | Free space on the state partition, or repair it |
| A later write fails (settings, record, cache) | An error notice with the writer's text, for example `cannot write the guard record: <error>` or `cannot write the library cache: <error>`. At most `FAILURE_MESSAGES` = 16 wait; more are dropped | Free space on the state partition |
| The writer thread stops | Error notice: `the writer thread stopped; changes are not saved` | Restart the machine |
| The save folder cannot be made or used | The game does not start. The list shows `<game> did not start: <reason>`, for example `cannot use the save folder of the game: ...`. | Free space, or repair the partition of the folder |
| The save file on the share cannot be read or is over 16 MiB, or the last write to it was cut | The last good copy loads, with the notice "The last save was not written whole. The save from before is used." The suspect file stays beside it as `.srm.kept-<n>`. | None needed |
| The first write of a save to the share was cut, so there is no last good copy yet (for example, a save that came from a computer) | The game starts with no save, and only the log says why. The `.srm` that was there is kept as `.srm.kept-<n>`, and so is a new write that was whole. | Copy the `.srm.bak` and `.srm.kept-<n>` files to a computer first. Start the game, save in it and leave it: this ends the state of the cut write. Then copy the right file over the `.srm`. A file that you copy before that write is set aside again |
| A save file cannot be read, and there is no last good copy, or the file is in `/state/saves` | The game does not start: `<game> did not start: cannot use the save of the game: cannot read the save file <path>: <error>.` The core never writes over a save it did not load. | Move the file away on a computer or over SSH |
| A save RAM write to the share fails during play | The save goes to `/state/saves`, with the notice "Saves are kept inside the machine until the share works." The game goes on. When the write inside fails too, and also the last one at the end of the game, the list shows `The game was not saved: <error>.` On a stop by SIGTERM, the log gets `neptron: The game was not saved: <error>.` A failure that a later write repaired gives no notice. | Free space on the share or repair it, then start again. The `.bak` holds the save from the start of the session |
| A power cut during play | The save RAM since the last flush is lost, at most 30 s of play. exFAT has no journal, so a cut inside a write can damage the `.srm` on the share: the note is then still set, and the next launch loads the last good copy, or no save when there is no such copy yet (see the rows above). `next.toml` is gone, so the next start is a new boot | None needed, except after a cut first write (see the row above) |
| The library cache is damaged or of a newer version | Warning: `library cache: <error>`. The list fills when the scan ends | None needed |
| The library cache is of an older version (the first start after an update) | No notice. The list fills when the scan ends | None needed |
| Games copied to the share while the list is on screen | The list does not change by itself (no file watch) | `Settings > Library`, `Rescan games`; or play a game and return: the return checks the folders |
| The games folder is gone or cannot be read at a scan | Warning: `The game scan failed: cannot read the ROM folder <path>: <error>.` The list keeps the games it had | Mount or repair the share, then `Rescan games` |
| A game file that a network copy still writes | The scan lists it with the size it has. A launch reads the part that is there: a zip that is cut does not open and the list shows why; a plain ROM that is cut runs badly or makes the core fail | Wait for the copy to end |
| `/state` is a RAM folder (e2fsck failed, no partition 3) | A Warning notice with the reason, until OK. The guard record in RAM still counts the failed boots of this power cycle, so the guard boots as usual: the boot prompt, then the safe default with nothing kept. Settings, the guard record, the cache and the last good copies work in RAM and are lost at power off. The saves on a share that works are kept | Repair the ext4 partition on a Linux PC |
| `/share` is a RAM folder | A Warning notice with the reason, until OK. The game list is empty. Saves stay in `/state/saves` | See [Power-on](01-power-on.md), "What can go wrong" |
| A re-flash with `dd` | The state partition is new: the settings, the guard record, the last good copies and every save that is still in `/state/saves` are gone. The share, with its saves, is kept when it starts at the planned place (see [Power-on](01-power-on.md)) | Copy `saves` and `roms` off the share before a re-flash. When NEPTRON says that saves are kept inside the machine, first start it with a share that works, so that they move |

## Source

- [paths.rs](../../apps/neptron/src/paths.rs): `Paths::image`, `config`, `saves`, `internal_saves`, `last_good`, `guard_record`, `library_cache`, `relaunch`, `skin`, `monitors`.
- [config.rs](../../apps/neptron/src/config.rs): `Config::load`.
- [kms.rs](../../apps/neptron/src/kms.rs): `run` (the early read of `display.output` and `display.monitor`).
- [record.rs](../../apps/neptron/src/record.rs): `load`, `decode`, `save`, `for_place`, `merge`.
- [relaunch.rs](../../apps/neptron/src/relaunch.rs): `write`, `take`, `GameRef::check`.
- [atomic.rs](../../apps/neptron/src/atomic.rs): `write`.
- [outbox.rs](../../apps/neptron/src/outbox.rs): `Outbox::start`, `send`, `flush`, `failure`, `finish`, `write_jobs`, `write_cache`.
- [boot.rs](../../apps/neptron/src/shell/boot.rs): `Shell::boot`, `load_record`, `launch`.
- [logbook.rs](../../apps/neptron/src/logbook.rs): `LogLines::send`, `LogWriter`.
- [storage.rs](../../crates/neptron-settings/src/storage.rs): `Storage::path`, `Storage::load`, `Storage::apply`.
- [keys.txt](../../crates/neptron-settings/tests/fixtures/keys.txt): every key with its levels.
- [save.rs (session)](../../crates/neptron-session/src/save.rs): `SaveRamWriter`, `Flush`.
- [saves/](../../crates/neptron-session/src/saves/): `share_works`, `move_saves`, `prepare`, `SaveTarget`; [share_saves.rs](../../apps/neptron/src/share_saves.rs): the notices.
- [states/](../../crates/neptron-session/src/states/): the files of the save states.
- [save.rs (libretro)](../../crates/neptron-libretro/src/save.rs): `save_file_path`, `read_save_file`, `write_save_file`.
- [cache.rs](../../crates/neptron-library/src/cache.rs): `write`.
- [launch (development)](../../os/board/pc/dev-overlay/usr/libexec/neptron/launch), [neptron-hot.sh](../../os/board/pc/dev-overlay/etc/profile.d/neptron-hot.sh), [S49neptron-ssh-keys](../../os/board/pc/dev-overlay/etc/init.d/S49neptron-ssh-keys).
- [net-address](../../os/board/common/rootfs-overlay/usr/libexec/neptron/net-address), [S40neptron-network](../../os/board/common/rootfs-overlay/etc/init.d/S40neptron-network).
- [S06neptron-storage](../../os/board/common/rootfs-overlay/etc/init.d/S06neptron-storage), [genimage.cfg](../../os/board/pc/genimage.cfg), [post-image.sh](../../os/board/pc/post-image.sh).

## Differences from docs/definition

1. `10-os-layer.md`, "Configuration": `config/` also holds `input/<controller>.toml`, `monitors/custom.toml` and `reference.toml`. Code: `global.toml`, `systems/<system>.toml`, `games/<system>/<game>.toml`, `input/pads.toml` (the layouts the player made) and `notices.toml`. No `monitors/custom.toml` and no `reference.toml`.
2. `10-os-layer.md`, "How it behaves": core options are keys under `[core.<name>]` in the three levels. Code: the schema has fifteen keys and no core keys. Core options come from `data/cores` in the image.
3. `10-os-layer.md`, "How it behaves": a hand edit takes effect at start and on "Reload settings" or `neptronctl settings reload`. Code: there is no reload. A hand edit takes effect at the next start of the frontend, which is also each game launch and each return to the list.
4. `10-os-layer.md`, "How it behaves": `neptron.toml` is copied into `global.toml` when it changed. Code: the frontend imports it at each start, before the backend reads a setting, when its SHA-256 differs from `/state/neptron.toml.sha256`. The shipped file has every key commented out.
5. `10-os-layer.md`, "Folder layout": `state/states/<system>/` holds save states. Code: `share/saves/<system>/<game>.states/`.
6. `10-os-layer.md`, "Folder layout": `share/skins/<name>/` and `share/screenshots/`. Code: the skin comes from the image (`/usr/share/neptron/skins/default/skin.toml`); the share has `roms/`, `bios/` and `saves/`.
7. `10-os-layer.md`, "Configuration" table: the last known good video lives in an internal part of the state partition, not shared. Code: it is `/state/video/guard.toml`. No part of the state partition is shared: the SMB share serves `/share` only.
8. `10-os-layer.md`, "Folder layout": `state/saves/<system>/<game>.srm`. Code: `share/saves/<system>/<game>.srm`, plus `<game>.srm.bak`, and the cache `state/cache/library.cache`, which the definition does not list.
9. `10-os-layer.md`, "Folder layout": `gamelist.xml` in a ROM folder is imported. Code: no code reads it.
10. `12-technology-choices.md`, "Logging": no constant writes to the card. Code: the development image writes the log to `/state/log/neptron` on the state partition, at most three files of 4 MiB.
