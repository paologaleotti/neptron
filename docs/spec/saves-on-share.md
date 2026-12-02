# Saves on the share

This spec defines where NEPTRON keeps the saves of the games from task C19 on: the folder on the share partition, the move of the saves from the state partition, the internal folder when the share does not work, the last good copy, the write path, the facts of exFAT, the save files of the shipped cores, the texts and the tests.

The owner decided the rules on 2026-12-02 (OP-132, six answers). This spec does not change them. A choice that OP-132 does not make is marked "default" and is listed in section 13. Section 14 holds the questions for the owner.

## 1. The words

| Word | Meaning |
| --- | --- |
| Save | Every file that holds the progress of a game: the save RAM file (`.srm`), its backup (`.srm.bak`), the files that a core writes itself into its save folder, and the save states with their pictures (`<save name>.states/`). |
| Share folder | `/share/saves/<system>/`, on the share partition (exFAT). |
| Internal folder | `/state/saves/<system>/`, on the state partition (ext4, with a journal). It is the place of every save before C19, and the place of the saves while the share does not work. |
| Last good copy | `/state/last-good/<system>/<folders>/<save name>.srm`: a copy of the save RAM file that NEPTRON last wrote to the share with no error (section 6). |
| Write record | `/state/last-good/<system>/<folders>/<save name>.srm.write`: the length and the CRC-32 of the share write in progress (section 6). |
| Kept copy | A file that NEPTRON keeps beside another one so that nothing is overwritten, with the name of section 4.3. |

## 2. The tree on the share

```text
/share/
    roms/<system>/...           never written by NEPTRON
    bios/...                    never written by NEPTRON
    saves/<system>/<folders>/
        <save name>.srm
        <save name>.srm.bak
        <save name>.states/
            slot-01.state ... slot-10.state
            resume.state
        <save name>.srm.tmp     only while a write runs, or after a stop in it
        fbneo/<driver>.fs ...   files that a core writes itself (section 10)
```

- `<system>` is the folder of the system (`nes`, `snes`, `megadrive`, `psx`, `arcade`, `neogeo`). `<folders>` and `<save name>` are those of the save RAM today (`GameLaunch::save_folders`, the save name of a disc game, or the stem of the content), so the tree on the share is the tree that `/state/saves` has now.
- What moves: every file of the internal folder, at the same relative path: the save RAM files, their `.bak` files, the `.adopted` records, the `.states` folders with every slot, the resume state and their pictures (the picture is inside each state file), and the files that a core wrote itself. A file whose name ends in `.tmp` does not move (section 4.4).
- NEPTRON still never writes into `roms` or `bios`, and never deletes a file of the share that it did not write in the same step (a temp file of its own).
- The core gets the share folder of the system (or the game folder of a disc game) as its save directory when the share works, and the internal folder when it does not.

## 3. When the share works

NEPTRON decides at each start of the frontend, before the game list or the game, in this order. The share works only when every step passes:

1. `storage.toml` (`os/REFERENCE.md`, "Logs and `storage.toml`"): `share` is `partition`, and `share_read_only` is false. A share in a RAM folder does not work: a save there is lost at power-off. With no `storage.toml` (a desktop run), this step passes.
2. `/share/saves` is a folder, or NEPTRON makes it. A link is not followed.
3. The write probe, in `/share/saves`: remove `.neptron-probe` when it is there; make it with `create_new`; write 64 bytes; `fsync` it; read it back and compare; remove it; `fsync` the folder. Any error, or other bytes, fails the probe. A full share fails at the write. A share that the kernel made read-only after an error (`errors=remount-ro`, section 9) fails at the create.

The mount flags alone do not decide: a share that mounted read-write can be full, or the kernel can make it read-only later. The probe writes one small file per start and removes it; the library scan skips a dot name.

During play, a failed write to the share is the share that fails (section 7).

## 4. The move

### 4.1 When

At each start of the frontend where the share works (section 3), before the first game launch or game list, NEPTRON moves every file of the internal folder to the share folder. With an empty internal folder the move does nothing, so it runs once in practice: at the first start of the new version, and at the first start with a working share after the share did not work. The move runs on the main thread before the frame loop starts, as the other reads of the boot; the frame thread does no file work.

### 4.2 The steps for one file

For each file `f` in the internal folder (a walk that follows no link; an entry that is a link or not a regular file or folder stays and is logged), with `t` the same relative path in the share folder:

1. Make the folders of `t` on the share (no link followed).
2. Choose the destination:
   1. `t` is missing: the destination is `t`.
   2. `t` is there and its content equals `f`: the copy is done (an earlier move stopped after it). Go to step 4.
   3. `t` is there with other content: the file of the share stays. For `n` = 1, 2, ...: when the kept name `k(t, n)` (section 4.3) is there with the content of `f`, go to step 4 with it; when it is there with other content, try `n + 1`; when it is missing, it is the destination.
3. Copy: remove `<destination>.tmp` when it is there, make it with `create_new`, write the bytes of `f`, `fsync` it, rename it to the destination with no replace (`RENAME_NOREPLACE`; a destination that appeared since step 2 makes the rename fail, and the next start tries again), `fsync` the folder.
4. Compare: read the destination back and compare it with `f`, byte for byte. Other bytes stop the move of this file: `f` stays.
5. Sync: `fsync` the destination and its folder (also when step 2 found it done: the earlier move can have stopped before its sync).
6. For a save RAM file moved to `t` (not a kept copy): write the last good copy and remove the write record (section 6), so the last good copy follows the share.
7. Remove `f`, and `fsync` the internal folder of `f`.

A failed step leaves `f` in the internal folder and goes to the next file. A full share (`ENOSPC`) or a share that went read-only (`EROFS`) stops the move: the files left stay inside. The internal folders are not removed; an empty folder costs nothing.

The crash points (a power cut or a stop of the process at any step):

| A stop after step | On the disks | The next start |
| --- | --- | --- |
| 1 or 2 | `f` inside. Maybe an empty folder on the share. | The move starts again. |
| 3, before the rename | `f` inside, a cut or a whole `.tmp` on the share. | Step 3 removes the `.tmp` and writes it again. A `.tmp` is never read as a save. |
| 3, after the rename | `f` inside, the destination with the content of `f` (or, after a power cut before the folder sync, no destination and the `.tmp`, section 9). | Step 2 finds the destination equal and goes on; or it copies again. |
| 4, 5 or 6 | `f` inside, the destination equal. | Step 2 finds it equal and goes on. |
| 7 | `f` gone or not yet gone (ext4 journal), the destination on the share. | Nothing to do, or step 2 finds it equal. |

At no point is `f` removed before its copy was read back equal and synced, and no file of the share is replaced: a rename with no replace never takes the place of a file.

### 4.3 The name of a kept copy

`k(t, n)` is the name of `t` followed by `.kept-<n>`, with `n` from 1: `Zelda.srm.kept-1`, `slot-03.state.kept-2`.

- It cannot take the place of a file of NEPTRON: every name that NEPTRON reads or writes ends in `.srm`, `.bak`, `.tmp`, `.state`, `.states`, `.adopted`, `.write` or is a core file of section 10, and none ends in `.kept-<n>`.
- It cannot take the place of a file of the user: step 2 reads a name before it uses it, the rename of step 3 has no replace, and exFAT compares names with no case (section 9), so `ZELDA.SRM.KEPT-1` is the same name.
- A name longer than 255 characters fails at the create (`ENAMETOOLONG`), and the file stays inside.

### 4.4 What stays inside

- A `.tmp` file: a write that a stop cut. It is never a save. It stays in the internal folder.
- A file that cannot be copied (a name that exFAT refuses, section 9, a read error, a full share): it stays, and the move tries again at the next start.
- A game whose internal save RAM file or whose internal `.states` folder still holds a file after the move plays from the internal folder (section 5). So a save that could not move is never split from its newer writes.

### 4.5 The notices

- "Saves moved to the share." (Info) when the move of this start moved at least one file.
- "Saves are kept inside the machine until the share works." (Warning) when the share does not work at this start, or when files stayed inside after the move (4.4, not counting `.tmp` files). Once per power cycle at a start (the marker `/run/neptron/saves-inside-told`), default.

The log of the frontend names each file that stayed and why.

## 5. The launch of a game

The app gives the session the share folder, the internal folder, the last-good folder of the system and whether the share works. The session decides the place of the game and the file it loads with one pure function (`saves::choose`), from these facts of the save RAM file:

- `share_works` (section 3);
- the internal file `F`: there or not;
- the internal `.states` folder: holds a file that is not a `.tmp`, or not;
- the share file `S`: reads, missing, or does not read (any read error but "not found": an I/O error, a link, not a regular file, longer than `MAX_SAVE_RAM_BYTES`);
- the temp file `S.tmp`: missing, equal to the write record (length and CRC-32), or other;
- the last good copy `L`: there or not;
- `S` equal to `L`.

The place is **inside** when the share does not work, or `F` is there, or the internal `.states` folder holds a file. Else it is **the share**.

Inside, the file to load is the first that reads of: `F`; `S` (a read-only share still reads); `S.tmp` when it equals the write record; `L`. NEPTRON changes nothing on the share.

On the share:

| `S` | `S.tmp` | Load | Then |
| --- | --- | --- | --- |
| reads | equal to the record, and `S` equals `L` or no `L` | `S.tmp` | Rename `S.tmp` over `S` (the newest write stopped before its rename). |
| reads | equal to the record, `S` not equal to `L` | `S` | `S.tmp` is kept as `k(S.tmp, n)`: the share file changed from a computer, and the newest write of the game is kept. |
| reads | missing or other | `S` | A cut `S.tmp` is removed by the next write. |
| missing | equal to the record | `S.tmp` | Rename `S.tmp` to `S`. |
| missing | missing or other | nothing: the game starts with no save | With `L` there: `L` is copied to the share as `k(S, n)`, so a save that is gone from the share is never lost (question Q1). |
| does not read | any | `L` | `S` is renamed to `k(S, n)` with no replace. When no `L` is there, or the rename fails, the place is inside for this session, and `S` stays. With no `L` and no other file, the launch fails as today ("cannot read"): NEPTRON never writes over a save it cannot read. |

The states folder follows the place: `<place>/<folders>/<save name>.states`. The core save directory follows the place too.

### 5.1 How "damaged" is known

Save RAM has no checksum, so NEPTRON cannot tell a damaged file from a file that a computer changed. The one sound rule: a share file that does not read is damaged. A file that reads is the save (OP-132, point 5: a changed file is read at the next start). NEPTRON's own writes on exFAT never leave a readable file with cut content when the stick obeys a cache flush (section 9): the data is synced before the rename, and the rename only changes directory entries. A stick that ignores the flush can; that is a hardware check.

A share file that is older than the last good copy comes only from such a stick, or from a stop inside the rename of section 6, which the write record covers. So "older" has no rule of its own. The options for more (question Q1 and Q3 in section 14) need the owner.

## 6. The write of save RAM

The writer thread (`save-ram`) owns every file step. The frame thread copies the save RAM into a buffer and sends it with `try_send`, as before (`SAVE_RAM_FLUSH_INTERVAL_NS`, 30 s). For each buffer `B`, on the share:

1. Changed from a computer: the writer reads `S`. When `S` is there and not equal to the bytes that the session last loaded or wrote, `S` is copied to `k(S, n)` (OP-132, point 5: the running game wins; the changed file is kept).
2. The write record: `{length of B, CRC-32 of B}` is written to the internal partition (temp file, `fsync`, rename, folder `fsync`). An error here is logged and the write goes on.
3. The first write of the session copies `S` to `S.bak` first (temp file, `fsync`, rename), as before.
4. `S.tmp`: remove a left one, make it with `create_new`, write `B`, `fsync`. Rename it over `S`. `fsync` the folder.
5. The last good copy: `B` to `L` (temp file, `fsync`, rename, folder `fsync`), on the internal partition.
6. Remove the write record, and `fsync` its folder.

A failed step 1, 3 or 4 on the share is the share that fails (section 7). A failed step 5 or 6 is logged; the save is on the share.

The crash points of a write on the share:

| A stop after step | On the disks | The next launch (section 5) |
| --- | --- | --- |
| 1 or 2 | `S` old. The record maybe. | `S` (old). No `S.tmp`. |
| 3 | `S` old, `S.bak`. | `S` (old). |
| 4, during the write | `S` old, `S.tmp` cut: not equal to the record. | `S` (old). |
| 4, after the `fsync` of `S.tmp`, before the rename | `S` old (equal to `L`), `S.tmp` equal to the record. | `S.tmp`, renamed in: the newest save. |
| 4, inside the rename (exFAT is not atomic, section 9) | `S` missing and `S.tmp` whole; or `S` twice. | `S.tmp` renamed in; or `S` after the check of the boot (old or new, both whole). |
| 4, after the rename | `S` new. | `S` (new). |
| 5 or 6 | `S` new, `L` old or new. | `S` (new). |

The backup job of a state load (`docs/spec/save-states.md`, section 8) copies the file of the place to its `.bak`, after the writes before it, as before.

Inside, the writer writes `F` as before (temp file, `fsync`, rename, one `.bak`), with no record and no last good copy: the internal partition has a journal.

## 7. The share that fails during play

When step 1, 3 or 4 of section 6 fails on the share (any error: `EROFS`, `ENOSPC`, `EIO`):

1. The writer writes the same buffer to `F` in the internal folder, at once, with the `.bak` rule of the first write.
2. Every later write of this session goes to `F`.
3. `SaveStats::saves_inside` becomes true. The app shows "Saves are kept inside the machine until the share works." once in this game session.
4. The next start moves `F` by the rule of section 4 (OP-132, point 3). Until then each launch of the game plays from `F` (section 5).

The game goes on with no stop. A write to `F` that fails is a failed save as before (`SaveStats::last_error`).

Save states keep the place of the launch for the session: a state write that fails on the share gives the notice of `docs/spec/save-states.md`, section 9.4 ("The state was not saved: <reason>."), and the next start plays from the internal folder only when the save RAM went there (default).

## 8. A save changed from a computer during play

- The running game wins: the next write of the game replaces `S`.
- The changed file is never lost: step 1 of section 6 keeps it as `k(S, n)` before the write.
- When the game writes no more in the session, the changed file stays `S` and is read at the next start (OP-132, point 5).
- A state slot that a computer changes is read at the next list of the slots (the list reads the files each time).

## 9. exFAT facts that matter

From the Linux source of the kernel of the images, 6.18.63 (`fs/exfat/`, read at the tag `v6.18.63`, not tested in the guest):

| Fact | Source | What NEPTRON does |
| --- | --- | --- |
| No journal. A change goes to the buffer cache and back to the disk in any order. | `misc.c` `exfat_update_bhs` | Data is synced before a rename; the record of section 6 covers the rename. |
| A rename over an existing file is not atomic: the source entries are written with the new name, then the target entries are marked deleted, in two writes with no order. A power cut can leave `S` missing with `S.tmp` there, or `S` twice. | `namei.c` `__exfat_rename`, `exfat_rename_file` | The launch rule of section 5 renames a whole `S.tmp` in. `fsck.exfat` at boot repairs a double name. |
| `fsync` of a file writes its data and its entry, then every dirty buffer of the volume (`sync_blockdev`), then sends a cache flush. `fsync` of a folder does the same. | `file.c` `exfat_file_fsync`, `dir.c` | Each write syncs its temp file and the folder after the rename. |
| The volume dirty bit is set by each change and cleared only at unmount. A dirty volume mounts with a warning. | `super.c` | The storage script checks the share at each boot (`fsck.exfat -n`, then `-p`). |
| `errors=remount-ro` is the default: an error found at run time makes the volume read-only. | `super.c`, `misc.c` | A write then fails (`EROFS`): section 7. |
| Names compare with no case (the upcase table); the case of a new name is kept. | `namei.c`, `nls.c` | A clash of case is a clash of name (section 4.3). |
| Names refuse the characters below `0x20` and `" * / : < > ? \ |`, at most 255 UTF-16 units; dots at the end are removed. | `nls.c`, `namei.c` | Save names come from ROM files on the same exFAT share, so they are valid. A name from the internal folder that exFAT refuses stays inside (section 4.4). |
| Times: modify time with 10 ms steps, written in UTC with the time zone field 0. | `misc.c` | NEPTRON uses no time of a file to decide. The clock of a Pi with no network starts in 1970. |
| A full volume: the allocation fails with `ENOSPC` before it takes a cluster; the file keeps the bytes written so far. | `fatent.c`, `inode.c` | A full share is a failed write: the temp file is cut and never read; section 7. |

## 10. The save files of the shipped cores

From the core sources at the commits that `os/package/<core>/<core>.mk` pins. "Drop-in" says whether a save that RetroArch makes with the same core loads when the player puts it in the share folder under the same name. NEPTRON names the save RAM file as RetroArch does: `<content stem>.srm`; a disc game uses its name with no disc tag (RetroArch uses the stem of the first disc or of the `.m3u` file, so a PlayStation save of RetroArch must be renamed to the name that NEPTRON shows).

| Core | Save RAM (`.srm`) | Files the core writes itself | Drop-in of a RetroArch save |
| --- | --- | --- | --- |
| FCEUmm `e0f3086` | Battery RAM of the cartridge, size per game; FDS: the disk image (`src/drivers/libretro/libretro.c:4403-4436`). 0 with no battery. | None. | Yes: raw bytes of the same region. |
| Snes9x `fae2fea` | `Memory.SRAM`, size from the header, at most 128 KiB (`libretro/libretro.cpp:2329-2364`). | None (`S9xAutoSaveSRAM` is empty, `:2662`). | Yes: raw bytes. The real-time clock of S-RTC and SPC7110 games (RetroArch's `.rtc` file) is not saved by NEPTRON. |
| Genesis Plus GX `b9c2316` (cartridges) | `sram.sram`; size 64 KiB before the first frame, then up to the last byte that is not `0xFF` (`libretro/libretro.c:3738-3771`). | None for a cartridge (`scd_*.brm` only for the Mega-CD, `:3662`). | Yes. A RetroArch file is often shorter than 64 KiB; NEPTRON loads it as it is and keeps the `0xFF` rest. |
| FinalBurn Neo `d7450cf` | Not used: the size is 0 (`src/burner/libretro/retro_memory.cpp:207-215`). | `<save>/fbneo/<driver>.fs` (NVRAM), `.nv` (EEPROM), `.hi` (high scores), `<driver>.memcard` (Neo Geo card, only with the card option on), `pgm2_memcards/` (`libretro.cpp:2142`, `2424-2433`; `eeprom.cpp:97`; `hiscore.cpp:429`). | Yes for these files, which the core reads itself: put the `fbneo` folder of RetroArch in `saves/arcade` or `saves/neogeo`. No `.srm`. |
| PCSX ReARMed `921faa0` | Memory card 1, 128 KiB raw (`frontend/libretro.c:2249-2264`), with `memcard1 = libretro`. | None (`memcard2 = none`). | Yes: raw 128 KiB. Renamed to the NEPTRON name of a disc game. |
| Beetle PSX HW `b76bfc5` | Memory card of port 0, 128 KiB raw (`libretro.c:5836`, `7798-7820`), with `memcard0 = libretro`. | `<content stem>.<n>.mcr` for ports 1 to 7, only for a card that is on; card 1 is off, so none in practice (`libretro.c:3490-3502`). | Yes: raw 128 KiB. Not checked: a card of PCSX ReARMed in Beetle PSX (both are raw 128 KiB cards). |

The documents promise a drop-in only where this table says yes. "Not checked" stays out of the user documents.

## 11. Threads

- The frame thread does no file work. The save RAM writer and the state worker own every write; the launch and the boot do their reads before the frame loop, as before.
- The move and the probe run at the start of the frontend, before the frame loop.
- No new thread. The writer keeps a copy of the bytes it last wrote, made at launch with the room of the save file, so the comparison of section 6 allocates nothing in the frame loop.

## 12. Tests

Pure code is tested on a fake file system (`saves::fake`, test only) that can stop at any step, be full, be read-only, refuse one path, and compare names with no case as exFAT does. A stop is a stop of the process; the states that a power cut leaves on exFAT (section 9) are made by hand in the tests of section 5.

| Item | Test | Where |
| --- | --- | --- |
| The move stopped at every step and run again | `the_move_stopped_at_every_step_and_run_again_loses_nothing` | `neptron-session`, `src/saves/moving.rs` |
| A name clash | `a_name_clash_keeps_both_files`, `a_case_clash_is_a_name_clash`; `a_kept_name_never_replaces_a_file`, `a_rename_with_no_replace_never_takes_a_place` | `src/saves/moving.rs`; `src/saves/kept.rs` |
| The move on a full share | `a_full_share_stops_the_move_and_keeps_the_rest_inside` | `src/saves/moving.rs` |
| The move on a read-only share | `a_read_only_share_moves_nothing` | `src/saves/moving.rs` |
| What stays | `temp_files_stay_inside`, `a_refused_name_stays_inside`, `the_states_folders_move_with_the_saves` | `src/saves/moving.rs` |
| The probe | `the_probe_passes_on_a_share_that_works`, `the_probe_fails_on_a_read_only_share`, `the_probe_fails_on_a_full_share`, `a_ram_share_or_a_read_only_mount_does_not_work` | `src/saves/probe.rs` |
| The launch rule | `a_share_copy_that_reads_wins`, `a_whole_temp_file_of_the_last_write_is_renamed_in`, `a_cut_temp_file_is_never_read`, `a_temp_file_after_a_change_from_a_computer_is_kept`, `a_missing_share_copy_keeps_the_last_good_copy`, `a_share_copy_that_does_not_read_loads_the_last_good_copy`, `a_share_that_does_not_work_reads_the_internal_copy_first`, `a_game_with_an_internal_file_stays_inside` | `src/saves/choice.rs` |
| The launch on the disk | `a_whole_temp_file_is_renamed_in_at_launch`, `a_damaged_share_file_is_set_aside_and_the_last_good_copy_loads`, `a_failed_action_keeps_the_game_inside`, `a_save_that_does_not_read_and_has_no_copy_stops_the_launch`, `the_place_follows_the_internal_files_of_the_game` | `src/saves/prepare.rs` |
| The write stopped at every step | `a_share_write_stopped_at_every_step_loses_nothing` | `src/saves/guarded.rs` |
| The share lost during play, a full share | `the_share_lost_during_play_moves_the_writes_inside`, `a_full_share_during_play_moves_the_writes_inside` | `src/saves/guarded.rs` |
| A change from a computer | `a_save_changed_from_a_computer_during_play_is_kept_beside`, `a_session_inside_from_the_start_never_writes_the_share` | `src/saves/guarded.rs` |
| The write record | `a_record_round_trips_and_matches_only_its_bytes` | `src/saves/record.rs` |
| The last good copy | `the_last_good_copy_follows_each_share_write`, and on a real disk `the_last_good_copy_loads_after_a_damaged_share_copy` | `src/saves/guarded.rs`, `tests/integration/saves.rs` |
| The session on a real disk | `saves_go_to_the_share_folder`, `a_share_that_does_not_work_keeps_the_saves_inside`, `the_share_lost_during_play_keeps_the_game_running` | `tests/integration/saves.rs` |
| States at the new place | Every test of `tests/integration/states.rs`, the model-based test included, runs with the share folder as the place (the harness puts the share folder at `<dir>/saves`); `states_go_to_the_internal_folder_when_the_share_does_not_work` | `tests/integration/states.rs` |
| The notices in the app | `saves_move_to_the_share_with_one_notice`, `saves_stay_inside_with_a_notice_when_the_share_is_read_only`; `the_saves_move_once_with_one_notice`, `a_share_that_does_not_work_keeps_the_saves_inside_with_one_notice` | `apps/neptron/tests/app/saves.rs`; `apps/neptron/src/share_saves.rs` |
| In the guest | `cargo xtask os share-check --case saves`: boot 1 leaves saves of an older version in the internal folder, a clash, and a NES game with a battery; boot 2 runs the frontend, whose start moves the saves, and a game session that writes its save RAM; boot 3 finds the save on the share partition after the reboot. Test of the scripts: `the_saves_case_moves_the_saves_and_keeps_the_save_of_a_game`. | `xtask/src/os/share_check.rs` |
| Hardware | A real stick and a real power cut | `docs/hardware-checklist.md`, "Saves on the share (C19)" |

## 13. Defaults

| Question | Default | Where | How to change |
| --- | --- | --- | --- |
| How often is "Saves are kept inside the machine until the share works." shown at a start? | Once per power cycle; in a game, once per session at the failed write. | Section 4.5 | The marker in `/run/neptron`. |
| Do save states switch to the internal folder during play? | No: they keep the place of the launch; a failed state save gives its own notice. | Section 7 | The state worker. |
| What happens to a `.tmp` file in the internal folder? | It stays. | Section 4.4 | `saves::moving`. |
| Is the write probe one file per start? | Yes, 64 bytes, removed at once. | Section 3 | `saves::probe`. |
| Where is the last good copy? | `/state/last-good/<system>/...` | Section 1 | `Paths::last_good`. |

## 14. Questions for the owner

These points have no sound rule from the facts. NEPTRON takes the safe default (nothing lost, nothing guessed) until the owner answers.

**Q1. The share file is missing and a last good copy is there.** NEPTRON cannot tell a save that the player removed on a computer (to start again) from a save that is gone for another reason (a stick that lost a write; a case of exFAT that is not proven). Options:

- A. Load the last good copy and write it back. A save that the player removed comes back at each start; the player cannot remove it.
- B. (Default.) Start with no save, and put the last good copy on the share as `<name>.srm.kept-<n>`. Nothing is lost; the player sees the copy and renames it to use it.
- C. Start with no save, and keep the last good copy only inside. The player cannot reach it.

**Q2. A save that went inside while the share did not work, and the share file of the same name.** OP-132, points 2 and 3, say that the share file stays and the internal file is kept beside it. After a share that failed (full, read-only, not mounted), the internal file is the newer progress, and the share file is the one from before: the game then starts from the older save, and the newer one is `<name>.srm.kept-<n>`. NEPTRON can prove that the share file did not change since its last good write (it equals the last good copy). Options:

- A. (Default, the rule as written.) The share file stays; the internal file is kept beside it.
- B. When the share file equals the last good copy, the internal file takes its place, and the share file is kept beside it as `<name>.srm.kept-<n>`. When it does not, A.

**Q3. More ways to find a damaged save.** Only a read error says "damaged" now. Options: a checksum file beside each save on the share (a file that a computer or RetroArch changes then looks damaged, against points 5 and 6); a check of the size against the core's save RAM size (RetroArch files of Genesis Plus GX are shorter by design); time stamps (no clock on a Pi with no network). Default: none of these.
