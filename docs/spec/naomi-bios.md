# The BIOS sets of Naomi and Atomiswave

Task T143 of release 0.2. The BIOS files page tells the player which BIOS zip a Naomi or Atomiswave game needs, where it must be, and whether it is there. A check before launch stops a game whose BIOS zip is not there, with a clear text. This spec records the facts, the design, the questions for the owner and the work packages. Section 6 lists the questions and the answers of the owner (2026-12-11).

## 1. What happens today

| Fact | File and line |
| --- | --- |
| The page has one row for each BIOS entry of each system that has `bios` entries in its system file. | `apps/neptron/src/pages.rs`, `bios_page`, line 1286 |
| The survey keeps only the systems with `bios` entries, and reads only `share/bios`. | `crates/neptron-library/src/bios.rs`, `survey_systems`, line 135 |
| `naomi` and `atomiswave` have no `bios` entries. Their BIOS is a zip, not a file of a known size and CRC-32. | `data/systems/naomi.toml`, `data/systems/atomiswave.toml`; `docs/spec/dreamcast.md`, section 1.3 |
| The ten BIOS sets of Flycast are known to the catalog: `airlbios`, `awbios`, `f355bios`, `f355dlx`, `hod2bios`, `naomi`, `naomi2`, `naomidev`, `naomigd`, `segasp`. | `crates/neptron-library/src/catalog.rs`, `BIOS_SETS`, line 344; `Catalog::bios_sets`, line 524 |
| The scan hides a BIOS zip in a game folder and only counts it. It keeps no path. | `crates/neptron-library/src/scan.rs`, line 461 (`ScanReport::bios_sets`) |
| The index of Flycast gives each game its BIOS set: `board` is the `bios` field of the table, or `naomi` for a game with none. `romof` is the parent, else the BIOS set. | `xtask/src/naomi.rs`, `game_set`, lines 490 to 492; `bios_set`, line 464 |
| The core looks for the BIOS archive in `<system>/dc/`, then in the folder of the game, and not in `share/bios`. Section 1.1 gives the full rules. | section 1.1; OP-145 |
| The set check before launch runs only for the FinalBurn Neo core. A Flycast game gets `NotArcade` and starts at once. With no BIOS zip the core fails, and the player sees only "the game did not start". | `apps/neptron/src/library.rs`, `start_check`, line 496; `apps/neptron/src/shell/intents.rs`, `launch`, line 256; OP-146 |
| The places of the set check are the FinalBurn Neo places: the game folder, `share/bios/fbneo`, `share/bios`. They are wrong for Flycast. | `apps/neptron/src/library/set_check.rs`, `places`, line 136 |

So the page cannot list a Naomi BIOS: the data of the page holds only files of `share/bios`, and the place where the core looks (the folder of each game) is not in it.

### 1.1 How Flycast finds a BIOS

The source is Flycast at the pin of the image (tag v2.7, commit `5aa091fd`), read in `build/libretro-flycast-5aa091fde632fb332c8d8c34e280d62dc951954c` of the Buildroot output. The libretro build compiles `shell/libretro/oslib.cpp` (`CMakeLists.txt`, line 971), not the `findNaomiBios` of `core/oslib/oslib.cpp`, line 169, which reads the paths of the standalone emulator.

| # | Fact | File, function, lines |
| --- | --- | --- |
| F1 | The game folder is the folder of the content path. The system folder of the core is `<system dir>/dc`. | `shell/libretro/libretro.cpp`, `retro_load_game`, lines 2224 to 2227 (`g_roms_dir`) and 2242 to 2246 (`game_dir_no_slash`) |
| F2 | `findNaomiBios(name)` gives `<system dir>/dc/<name>` when that file exists, else `<game folder>/<name>` when that file exists, else nothing. | `shell/libretro/oslib.cpp`, `findNaomiBios`, lines 118 to 130 |
| F3 | The BIOS archive name is the `filename` of the `BIOS_t` entry when it has one, else the BIOS set name. The core asks `findNaomiBios` for `<archive>.zip`, then for `<archive>.7z`. | `core/hw/naomi/naomi_cart.cpp`, `loadBios`, lines 75 to 78 |
| F4 | Three BIOS sets have the archive name `naomi`: `naomidev`, `naomi-jp-d` (for `marstv`) and `naomi-ko-h` (for `mushik2k`). The other sets use their own name. | `core/hw/naomi/naomi_roms.cpp`, `BIOS`, lines 145 to 156 and 219 to 241 |
| F5 | For each ROM of the BIOS set of the region, the core looks by CRC in the game archive, then the parent archive, then the BIOS archive; then by file name in the same order. A ROM that it does not find is skipped with a warning. | `naomi_cart.cpp`, `loadBios`, lines 86 to 108 |
| F6 | `loadBios` succeeds when it found one ROM of the region of type `Normal` (the BIOS program). The `EepromBE16` ROMs are optional. | `naomi_cart.cpp`, `loadBios`, lines 110 to 122 and 150 |
| F7 | The game archive is the content file. The parent archive is `<game folder>/<parent>`. When no ROM of the configured region is found, the core tries again with any region. When that fails too, the game does not start ("cannot load BIOS"). | `naomi_cart.cpp`, `naomi_cart_LoadBios`, lines 176 to 201 |
| F8 | `OpenArchive(path)` tries `path`, `path.7z` and `path.7Z` as a 7z archive, then `path`, `path.zip` and `path.ZIP` as a zip. So a game or parent archive can be a 7z file. | `core/archive/archive.cpp`, `OpenArchive`, lines 28 to 70 |
| F9 | NEPTRON gives Flycast the system directory `state/system/<system>` (`own_system_folder = true`, `bios_subfolder = "dc"`). So `<system dir>/dc` is `state/system/<system>/dc`. NEPTRON puts no BIOS zip there. | `data/cores/flycast.toml`, lines 18 and 21; `apps/neptron/src/disc_launch.rs`, `prepare`, line 134 |

So a full non-merged set, which holds the BIOS ROMs in the game zip, starts with no BIOS archive at all (F5, F6). A split set needs the BIOS archive in one of the four places: `state/system/<system>/dc/<archive>.zip`, `<game folder>/<archive>.zip`, `state/system/<system>/dc/<archive>.7z`, `<game folder>/<archive>.7z`.

## 2. Where a BIOS zip counts

The check must agree with the core and never be stricter: a false stop is worse than no check.

- A game needs one BIOS set: the `board` of its set in the Flycast index when that board is a BIOS set of the index, else the first BIOS set along `romof`. A set that the index does not have needs nothing here (the list marks it as an unknown set).
- The archive name of the set follows F4: `naomi` for `naomidev`, `naomi-jp-d` and `naomi-ko-h`, else the set name. The index does not record the `filename` of a `BIOS_t` entry, so `crates/neptron-library/src/bios/boards.rs` holds these three names (`BIOS_ARCHIVES`). The page and the notice name `<archive>.zip`.
- The BIOS archive counts when one of the four places of section 1.1 is a file, by the exact name, as the core opens it. On exFAT the case of the file name does not matter. On a file system with case, `NAOMI.ZIP` does not count, and the core does not find it either.
- `state/system/<system>/dc/` is in `state/`, and NEPTRON puts no file there. The page and the check look there anyway, because the core does.
- The page reads metadata only: four `stat` calls for each pair of folder and set. It opens no zip and writes nothing in `roms` or `bios`.

## 3. The page

### 3.1 Rows

The rows of BIOS files come first, then the rows of BIOS sets, each in catalog order. In the catalog every system with BIOS files (`psx`, `dreamcast`) comes before `naomi` and `atomiswave`, so the page is in catalog order: "Dreamcast" (the `dc_boot.bin` row), then the Naomi rows, then the Atomiswave rows.

- One row for each BIOS set that a game of the list needs (answer to Q1). The sets of one system are in the order of their names.
- The label is the system name: `Naomi`, `Atomiswave`. A game in an alias folder (`naomi2`, `naomigd`, `aw`) belongs to its system.
- The value is `Found: <archive>.zip` when the archive is in one of the places of section 1.1 for every folder that holds a game that needs it, else `Missing: <archive>.zip` (answer to Q2). A `.7z` archive counts as found; the row still names the `.zip`.
- The page does not read the game zips. A full non-merged set with no BIOS archive shows `Missing`, and the game starts (section 4). The row then names a file that the player can add; it never says `Found` for a game that the check stops.
- The help line:

| State | Help |
| --- | --- |
| Found, 1 game | `1 game uses it. It is next to the game.` |
| Found, n games | `<n> games use it. It is next to the games.` |
| Missing, 1 game | `Put it in roms/<folder>, next to the game.` |
| Missing, n games | `Put it in roms/<folder>, next to the games.` |

`<folder>` is the first folder, in path order, that needs the archive and does not have it, relative to `share/roms`, with `/`. When the zip is in some folders and not in others, the value is `Missing` and the help names the first folder without it.

- With no Naomi or Atomiswave game, no row of these systems shows. With no row at all on the page, the page keeps its row `BIOS files: None needed`.
- When the Flycast index cannot be read, the page shows no row of these systems, and the survey records why in `BiosSurvey::unreadable`. With no Naomi or Atomiswave game in the list, the survey does not read the index and records nothing. The game list then shows file names with no titles already (`ArcadeState::Failed`).

### 3.2 Text lengths

The font is 6 pixels wide. The rows sit in a framed box, and each row has a padding of 4 pixels on each side. A text row (`SettingValue::Text`) stays on one line when the label, one space and the value fit the row: about 44 characters in landscape (320x240) and about 32 in portrait (240x320). Else the value goes to a second line, indented by 2 characters. WP 3 measures the fit with the widget in a test, not with these counts.

| Text | Characters | Landscape | Portrait |
| --- | --- | --- | --- |
| `Atomiswave Missing: awbios.zip` | 30 | one line | one line |
| `Naomi Missing: hod2bios.zip` (longest set name: 8) | 27 | one line | one line |
| `Naomi Found: naomi.zip` | 22 | one line | one line |

The help box of a page shows 2 lines in both forms (`HELP_LINES` of `crates/neptron-ui/src/screens/page.rs`), of about 44 characters in landscape and about 32 in portrait. So the help of a missing set gives the place only, with no count of games. `Put it in roms/<folder>, next to the games.` is 35 characters plus the folder. The wrap breaks at spaces, and `roms/<folder>,` is one word. The help stays whole on 2 lines in portrait for a folder of 14 characters (`naomi/vertical`, the scene `screens/bios-files-board-missing`); the test `the_help_of_a_missing_bios_set_fits_in_portrait` of `crates/neptron-ui/src/screens/scenes.rs` draws the page and reads its texts. With a longer folder, the path goes to the second line when it does not fit after `Put it in`, and the help box cuts the text after the second line with `...`. When `roms/<folder>,` is longer than one line, the wrap breaks inside it, and the end of the path is cut with `...`. The test `a_long_folder_shows_the_start_of_its_path_in_portrait` shows this for a folder of 40 characters: `Put it in` on the first line, the start of the path and `...` on the second, and not the end of the path.

### 3.3 Scenes

Goldens are made at the build step, not in this spec. The scenes go in `crates/neptron-ui/src/screens/scenes.rs`, with rows as the app gives them:

- `screens/bios-files-boards`, both forms: Dreamcast found, `Naomi Found: naomi.zip`, `Naomi Missing: naomi2.zip`, `Atomiswave Missing: awbios.zip`. Cursor on the first row.
- `screens/bios-files-board-missing`, both forms: the same page, cursor on the Naomi row that is missing in the subfolder `naomi/vertical`.
- `screens/notice-board-bios-missing`, both forms: the notice of section 4.

## 4. The check before launch

A Naomi or Atomiswave game gets a check before launch, on the thread of the set check (answer to Q4):

1. With no Flycast index, the game starts. Find the BIOS set of the game (section 2). No set: the game starts.
2. One of the four places of section 1.1 holds the BIOS archive: the game starts.
3. The game archive or the parent archive (`<game folder>/<parent>.zip`, `.ZIP`, `.7z` or `.7Z`, F8) holds one ROM of the BIOS set, by CRC or by file name: the game starts. This is the rule of F5 and F6: the core needs one ROM of the set, so the check asks for one, not for all. It is looser than the core when the ROM found is an EEPROM ROM, and that is safe: it never stops a game that the core starts.
4. The index has no ROM of the BIOS set: the game starts. The check cannot prove that the ROMs are missing.
5. An archive of the game or the parent that the check cannot read (a 7z file, a damaged zip, an error of the file system): the game starts. The check cannot prove that the ROMs are missing.
6. A place of step 2 gave an error other than "not found": the game does not start, with message 6 (`The file <archive>.zip cannot be read: <reason>.`).
7. Else the game does not start, with message 9: `This game needs the BIOS file <archive>.zip. Put it in the folder of the game.` (77 characters with `hod2bios`; the scene `screens/notice-board-bios-missing` shows it in both forms).

Message 9 is `Verdict::MissingBoardBios` of `crates/neptron-library/src/arcade/check.rs`. The table of messages in `docs/spec/arcade.md`, section 10, has its row.

The decision is the pure function `board_verdict` of `crates/neptron-library/src/bios/boards.rs`: it takes the results of the `stat` calls and of the zip reads. The thread `neptron-set-check` does the I/O, never the frame thread, and stops when it is cancelled (a drop of the check): it reads the Flycast index (the library holds it after a scan, else the thread reads it and the library keeps it), makes the four `stat` calls, and lists the central directory of the game zip and of the parent zip only when step 2 found nothing. It checks for cancellation before each read. It reads no file content and opens no BIOS archive (answer to Q6). The rules of `docs/spec/dreamcast.md`, section 1.3, and OP-146 change with this package: "NEPTRON does not check a Naomi BIOS before launch" becomes this section.

## 5. Work packages

| WP | What | Where | Tests | Answers it uses |
| --- | --- | --- | --- | --- |
| 1 | The data: the BIOS set of a game and its archive name, the sets that the games of the list need by system and folder (pure), the places of section 1.1, and the `stat` of each place. | `crates/neptron-library/src/bios/boards.rs` | `bios/boards/tests.rs`: a set with a BIOS field, a set with none (`naomi`), a clone, an unknown set, an alias folder, games in two folders, a system of another core, a zip found in one folder only, a link to a zip, a `.7z` archive, an archive in `dc`, the archive name of `naomidev`, a cancelled survey. | nothing |
| 2 | The library holds the result beside the `BiosSurvey`: made on the scan thread after the games, and on the thread of `request_bios`, with the Flycast index read there when no scan read it. A new result moves `bios_changes`. | `apps/neptron/src/library.rs` | a scan of a test folder with `naomi.zip` in one of two folders; `request_bios` with no scan. | Q1 |
| 3 | The rows and the help lines of section 3, and the three scenes. | `apps/neptron/src/pages.rs`, `crates/neptron-ui/src/screens/scenes.rs` | `bios_page` with found, missing, partly found, one game, alias folder, no Flycast index, no game; the text lengths of section 3.2 for both forms; goldens. | Q1, Q2, Q3 |
| 4 | The check before launch and its notice: message 9 and `board_verdict` in the library, the I/O on the thread of the set check. | `apps/neptron/src/library.rs`, `apps/neptron/src/library/set_check.rs`, `crates/neptron-library/src/arcade/check.rs` (a new `Verdict` variant), `crates/neptron-library/src/bios/boards.rs`, `apps/neptron/tests/app/arcade.rs`, `docs/spec/dreamcast.md`, `docs/spec/arcade.md` | each step of section 4; the check with and without the zip; a full non-merged set; a parent zip with the BIOS ROMs; a 7z game; a game folder that is a regular file; the notice text; a game of the arcade folder keeps the FinalBurn Neo check. | Q4, Q6 |

The gate is T2. WP 3 changes what the screen shows, so the orchestrator looks at the pictures of the three scenes before the merge (rule 21).

## 6. Questions for the owner

The owner answered on 2026-12-11: (a) for every question. The text of each question stays for the record.

**Q1. Which sets the page lists.**
- (a) Only the sets that a game of the list needs. Recommended: the page stays short, and each row asks for a file that the player can use.
- (b) All ten sets of Flycast on every machine with the core, found or missing.
- (c) The sets that a game needs, plus each BIOS zip found in a game folder that no game needs.
Answer: (a).

**Q2. Games in more than one folder.** The core looks only in the folder of the game, so `roms/naomi/shmups/ikaruga.zip` needs `roms/naomi/shmups/naomi.zip`.
- (a) One row for each set. `Found` only when every folder has the zip. The help names the first folder without it. Recommended: one row is enough for the usual case of one folder.
- (b) One row for each set and each folder.
Answer: (a).

**Q3. The words for the place.**
- (a) Name the folder: `Put it in roms/naomi, next to the games.` Recommended: the player sees where to copy it, and that it is not `bios`.
- (b) `Put it in the folder of the game.`
- (c) `Put it next to the games.`
Answer: (a). The labels stay the system names, and the values follow the other rows (`Found: <file>`, `Missing: <file>`).

**Q4. A missing BIOS zip at launch.**
- (a) The game does not start, and the notice of section 4 names the zip. Recommended: the same as a missing PlayStation BIOS and a missing FinalBurn Neo BIOS.
- (b) The notice offers to start the game anyway.
- (c) No check: the core fails, as today.
Answer: (a).

**Q5. The FinalBurn Neo BIOS sets (`neogeo.zip`, `pgm.zip` and others).**
- (a) Not on the page in this task. Recommended: the FinalBurn Neo set check already names them at launch, and they have more places (`share/bios/fbneo`, `share/bios`).
- (b) Also on the page, with the places of the FinalBurn Neo core.
Answer: (a).

**Q6. The content of the zip.**
- (a) Only that the file is there. Recommended: no zip is opened, and the check is fast on a share.
- (b) Also the CRC-32 of the ROMs of the BIOS set from the index, with a state `Wrong file` as for the other rows.
Answer: (a).
