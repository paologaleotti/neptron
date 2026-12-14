# Game mode check in the guest

`cargo xtask os game-mode-check` starts real games with the real cores in the QEMU guest of the development image, reads the mode on the wire, and compares it with the stored case of the screen simulator. It makes the runs by hand of OP-122 (Neo Geo and an arcade fall-back, 2026-11-30) and OP-127 (PlayStation, 2026-12-01) one command. Task T105.

The game sets are the owner's own files. They are not in the repository, and the command keeps them out of it (section 3).

## 1. Command line

```text
cargo xtask os game-mode-check [--sets DIR] [--arch aarch64|x86_64] [--timeout SECS] [--case ID]...
```

- `--sets DIR`: the folder that holds the game sets. Without it, the command reads `NEPTRON_GAME_SETS`. With neither, no set is present and every case is skipped (section 7).
- `--arch`: the guest. The default is the guest of the host (`aarch64` on an Apple Silicon Mac, the fast guest). The `rpi-arm64` images do not boot in QEMU.
- `--timeout`: the guest deadline of each boot, in seconds. Default 600.
- `--case ID`: run only this case. It can repeat. An unknown id is a usage error that lists the ids.

The command uses the image in `~/.cache/neptron/buildroot/images/<arch>` (or `NEPTRON_OS_IMAGES`). It never builds an image. It prints the folder and the date of the image, because the guest runs the frontend of the image and the simulator runs the code of the checkout: an image older than a change of the policy gives a difference that is not a fault of the checkout.

## 2. The case table

The table is in `xtask/src/os/game_mode.rs`, a pure module. Each case has:

| Field | What it is |
| --- | --- |
| `id` | The name of the case, for example `neogeo-mslugx`. |
| `system` | The system id and ROM folder, for example `neogeo`, `arcade`, `psx`. |
| `game` | The file name of the game, as the frontend starts it: `<system>/<game>` under the ROM folder. |
| `files` | Every file the case needs, each with its place: the ROM folder of the system (the game, a parent set such as `neogeo.zip`, the `.bin` of a `.cue`), a folder inside it (the disk image of an arcade set, `kinst/kinst.chd`), or the BIOS folder. |
| `frame` | The frame of the game at which the command reads the mode: 120 for an arcade set, 300 for a disc game. A core can change its geometry in its first frames, and a disc game shows the console logo first. In the `aarch64` guest a disc game runs at about 4 frames a second, so frame 300 comes after about 80 s. |
| `screens` | For each guest (`aarch64`, `x86_64`), the name of the stored case of the screen simulator, for example `neogeo-generic_15`. The two guests can run different cores, so each guest has its own screen case. A guest with no entry has no screen case. |

A case names its set by file name only. It holds no checksum and no other value of the file.

The first cases:

| Id | System | Game | Other files | Screen case, `aarch64` | Screen case, `x86_64` |
| --- | --- | --- | --- | --- | --- |
| `neogeo-mslugx` | `neogeo` | `mslugx.zip` | `neogeo.zip` (ROM folder) | `neogeo-generic_15` | `neogeo-generic_15` |
| `arcade-mslugx` | `arcade` | `mslugx.zip` | `neogeo.zip` (ROM folder) | `neogeo_in_arcade-generic_15` | `neogeo_in_arcade-generic_15` |
| `arcade-ddonpach` | `arcade` | `ddonpach.zip` | none | `ddonpach-generic_15-auto` | `ddonpach-generic_15-auto` |
| `psx-rtype-delta` | `psx` | `R-Type Delta (USA).cue` | `R-Type Delta (USA).bin` (ROM folder), `SCPH1001.BIN` (BIOS folder) | `ps1_320_pcsx-generic_15` | `ps1_320-generic_15` |
| `neogeo-shocktro` | `neogeo` | `shocktro.zip` | `neogeo.zip` (ROM folder) | `neogeo-generic_15` | `neogeo-generic_15` |
| `neogeo-320` | `neogeo` | `garou.zip`, else `samsho.zip`, `lastblad.zip`, `pulstar.zip` | `neogeo.zip` (ROM folder) | `neogeo_320-generic_15` | `neogeo_320-generic_15` |
| `arcade-kinst` | `arcade` | `kinst.zip` | `kinst.chd` (folder `kinst` in the ROM folder) | `kinst-generic_15` | `kinst-generic_15` |

The first two prove that a Neo Geo set gets one mode from both folders (OP-122, T104). The third is an arcade board with no timing, the fall-back of Switchres. The fourth is the PlayStation run of OP-127. The `aarch64` guest runs PCSX ReARMed, so its screen case has the source of that core, with the rate it reports (59.817 Hz). The `x86_64` guest runs Beetle PSX HW, so its screen case has the source of the PC (59.826 Hz). The last three are the widths of a Neo Geo game and a board with a disk image. FinalBurn Neo takes the width of a Neo Geo set from its driver (`src/burn/drv/neogeo/d_neogeo.cpp`), unless the `Overscan` switch of the set is not at Auto (`neo_run.cpp`, `NeoInitCommon`; the values are in `d_neogeo.cpp`, lines 205 to 209). At Cropped every set is 304 pixels wide, and at Visible every set is 320 pixels wide and takes the screen case `neogeo_320-generic_15`. The switch is a DIP switch option of the core (`fbneo-dipswitch-<set>-Overscan`), which `data/cores/fbneo.toml` does not show, so the switch stays at Auto in the product and in each case. `shocktro` is declared 304 pixels wide (line 13673), so its screen case is the one of `mslugx`. `garou` (line 7957), `samsho` (line 4475), `lastblad` (line 6640) and `pulstar` (line 12561) are declared 320 pixels wide, so their screen case is `neogeo_320-generic_15`. The case runs the first of them that is in the sets folder, in that order. When none is there, the case is skipped, and the reason names all four as one need: `missing neogeo.zip and one game of garou.zip, samsho.zip, lastblad.zip, pulstar.zip`. `kinst` is Killer Instinct, 320x240 at 58.980 Hz (`src/burn/drv/midway/d_kinst.cpp`), a board with no timing. The core opens its disk image as `<set>/<disk>.chd` (or `.img`) in the folder of the set (`src/burn/burn_hdd.cpp`), so the stage puts it in `roms/arcade/kinst/`. A new case is a new row and, if the simulator has no case for it, a new stored case of the simulator first.

## 3. Where the sets come from, and where they never go

1. The command reads each file of a case from the sets folder: first the folder itself, then each folder directly inside it, in the order of their names. The first file with the exact name wins. The command does not look deeper.
2. A sets folder inside the repository is refused, with an error that names it.
3. For each case the command makes a stage folder in the temporary folder of the system (`std::env::temp_dir()`), outside the repository: `roms/<system>/` (with a folder inside it for a disk image) and `bios/` with copies of the files of the case, and the relaunch file. On APFS the copy is a clone and costs no space. A stage folder inside the repository is refused.
4. The stage folder is removed after the boot of its case, also when the boot fails or the command stops on an error.
5. The command never writes a set file anywhere else, and never changes or removes a file in the sets folder.
6. The output names files by name only. It prints no bytes, no checksum and no picture of a game. The console log of the guest is in `target/qemu/`, which git ignores; it holds file names and the log of the frontend.
7. The tests of tier 1 use no real set. They test the pure parts and the skip path with empty folders and files of a few bytes in a temporary folder.

## 4. The guest run

Each case boots its own guest, one after the other, with `cargo xtask qemu`: the `run` entry, the stage folder as the read-only share at `/mnt/host`, 2 GB of memory, one guest at a time (the QEMU lock). One boot per case keeps the cases apart: no quit of a game and no notice of an earlier case can change the next.

The guest script:

1. Binds `/mnt/host/roms` over `/share/roms` and `/mnt/host/bios` over `/share/bios`. The share is read-only, so the guest cannot change a set.
2. Copies the relaunch file of the stage to `/run/neptron/next.toml`: version 1 with `[game]`, `system` and `path` (`<system>/<game>`). The host writes it with the `toml` crate, so a file name needs no shell quoting.
3. Starts the launcher with `/usr/libexec/neptron/launch`, as init does on a PC. The first run of the frontend takes the relaunch file and starts the game. The launcher and the frontend are those of the image.
4. `neptronctl wait state running`, then `neptronctl wait frame <frame>`. The control server cuts one wait to 60 s (`WAIT_TIMEOUT_MAX_MS`), so the script asks again in slices of 60 s until the deadline of the boot less 30 s.
5. Prints `neptronctl session state`, `neptronctl video state`, and the lines of `neptronctl log tail` that start with `mode set:`, each after a marker word.

The mode on the wire is `mode` of `video state`: the mode that the display backend read back from the driver (`vkms`) after the commit. `profile` of `video state` is the monitor profile. `vkms` gives no EDID, so `display.monitor = auto` gives `generic_15`. This is the read-back path that the app and `os boot-check` already use; the check adds no second path.

## 5. The expected mode

`cargo xtask screen modeline CASE...` prints one JSON line for each stored case of the simulator (`gate_cases`: the goldens and the gate cases): `case`, `display`, and `mode`, the mode that the display of the simulator read back (stage A, the wire), with the field names of `neptron_types::Modeline`. `mode` is `null` when the case shows no picture. An unknown case name is an error. The command runs the example `screen` of `neptron-testkit` under the build slot, as `cargo xtask screen` does, so xtask does not depend on the crates of the product.

## 6. Equal

A case passes when all of these hold:

1. `session state` is `running`, with the ROM `<system>/<game>`, at the frame of the case or later.
2. `profile` equals `display` of the screen case.
3. The mode on the wire equals the mode of the screen case in every field of `Modeline`: `pclock_hz`, `hactive`, `hsync_start`, `hsync_end`, `htotal`, `vactive`, `vsync_start`, `vsync_end`, `vtotal`, `interlace`, `doublescan`, `hsync_positive`, `vsync_positive`. The values are integers and booleans. There is no tolerance. A field that is missing on either side fails.

A failure prints each field that differs with both values, both modelines in full, the `mode set:` lines of the frontend, and each reply line of `neptronctl` as the guest printed it (`game-mode-session`, `game-mode-video`, `game-mode-log`), also a reply that is not valid JSON or has an unexpected shape. The verdict alone can say only that a value is null; the raw reply shows what the frontend said. A failure is a finding: the fix is in the product, the simulator or the case table, after a person looks at it. The command never writes a stored case.

## 7. Skip, summary and exit status

- A case with no screen case for the guest of the run is skipped, with a line that names the guest. It needs no set.
- A case whose files are not all in the sets folder is skipped. The line names the case and each missing file. A sets folder that does not exist skips every case, with one line that names it.
- A case that fails to boot, to start its game or to reach its frame fails, with the reason and the end of the console log. A guest that gives no exit code fails.
- A skip is printed and never counts as a pass.
- With `--case`, the other cases are not counted.

The command prints one line per case (`PASS`, `FAIL` or `SKIP`, the id, the game file name and the screen case of the guest, or `none`) and one summary line: `game-mode-check on <arch>: <n> cases, <p> passed, <f> failed, <s> skipped`. When every case is skipped, the command boots no guest and builds nothing.

The exit status is 0 when no case failed, also when every case was skipped. It is 1 when a case failed. An error of the command line, of the stage or of the simulator is an error of xtask, with exit status 1 and its message.

## 8. Tests

Tier 1, with no guest and no real set:

- the case table: ids unique, every file name a plain name, a frame for each case (a screen case that is not stored stops the run before the first boot, with the error of the simulator);
- the search of files: the folder first, then one level of folders in name order, no deeper, a missing file;
- the plan of a run: each guest gets the screen case of its core, a guest with no screen case skips the case with the reason, a missing set skips its case, `--case` selects, an unknown id is refused;
- the stage: the layout, the relaunch file, a stage or a sets folder inside the repository is refused, and the stage is removed when it drops;
- the guest script: the bind mounts before the launcher, the waits, the markers;
- the parse of the guest output and of the simulator lines;
- the comparison: equal, each field that differs, a field missing on either side, a wrong profile, a game that does not run, a game before the frame of the case, no mode;
- the summary and the exit status, with every case skipped;
- in `neptron-testkit`: `screen modeline` gives the mode of a stored case and refuses an unknown name.

## 9. Not covered

- The command does not check the content of a set. Another version of a set can give another frame and so another mode; the case then fails and a person looks.
- The Neo Geo BIOS option of the game options (S05, OP-126) waits for a trace of a Neo Geo set that lists the values the core declares for `fbneo-neogeo-mode`. This command reads the mode only.
- The `x86_64` guest runs the PC image, with Beetle PSX HW for the PlayStation. The case table is the same; a difference between the cores of the two images shows as a failure of that case.
