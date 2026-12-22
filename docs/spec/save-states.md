# Save states

This spec defines save states in NEPTRON 0.2: the file of a state, the folder of a game, the write path, the load path, the rules of the frame thread, the save RAM rule, the quirks of the shipped cores, the texts of the quick menu and the tests.

The owner decided the main points on 2026-12-02 (OP-131). This spec does not change them. A choice that OP-131 does not make is marked "default" and is listed in section 14.

A statement about libretro comes from `libretro.h` as `neptron-libretro-sys` holds it. A statement about a core comes from its source at the commit that `os/package/<core>/<core>.mk` pins.

## 1. Scope

### In this task

- 10 slots for each game, each with a small picture (OP-131, point 1).
- Two quick menu rows, "Save state" and "Load state", each with the slot list (point 2). No hotkey (point 3).
- "Replace this state?" before a save onto a used slot. A load asks nothing; the moment before the load is the undo state, and the quick menu then offers "Undo load" (point 4).
- The setting "Resume on start" for each system and each game (point 5).
- The save RAM rule of point 6, the kept bad state of point 7, the disabled rows of point 8, the disc of a state (point 9), the folder and the low space notice (point 10), arcade games (point 11).

### Not in this task

- Hotkeys, a state of a run ahead or of a rewind.
- A move of the state files to the share partition (task C19 moves them with the saves).
- A delete of a state from the menu. The player removes a file over the share or the network.

## 2. The folder of a game

The states of a game are in one folder beside its save RAM:

```text
<place>/<folders>/<save name>.states/
    slot-01.state ... slot-10.state
    resume.state
    <one of these>.tmp        only while a write runs, or after a crash in it
```

- `<place>` is the save folder of the system: `share/saves/<system>`, or `state/saves/<system>` while the share does not work (`docs/spec/saves-on-share.md`, section 5).
- `<folders>` and `<save name>` are those of the save RAM (`GameLaunch::save_folders`, `GameLaunch::save_name` or the stem of the content). So the discs of a disc game share one folder, and two games of one name in two folders keep two folders.
- The session makes the folder at the first write, with no link followed (`neptron_libretro::save_folder`). A game whose content has no save name has no state folder, and both rows are disabled.
- The undo state is not a file. It is held in memory for the rest of the session (section 6.3).
- NEPTRON never deletes a `.state` file. It replaces a slot file only after "Replace this state?" and the resume file only at "Quit game" with "Resume on start" on. It removes a `.tmp` file before it writes the same file again.

## 3. The file of a state

All integers are little-endian. Version 1:

| Offset | Bytes | Field |
| --- | --- | --- |
| 0 | 8 | Magic `NEPSTATE` (ASCII). |
| 8 | 2 | Format version: 1. |
| 10 | 2 | `H`: the bytes of the header, from offset 0 to the end of the header checksum. |
| 12 | 4 | Flags. Bit 0: the file holds a picture. The other bits are 0. |
| 16 | 8 | Time of the save, Unix seconds (UTC). 0 when the clock was not known (section 9.3). |
| 24 | 8 | Sequence: one more than the highest sequence in the folder at the save. The order of the states. |
| 32 | 4 | Disc index of the state. `0xFFFF_FFFF` for a game with no disc control interface. |
| 36 | 4 | CRC-32 (IEEE 802.3) of the uncompressed state. |
| 40 | 8 | Uncompressed size of the state, in bytes. |
| 48 | 8 | Compressed size of the payload, in bytes. |
| 56 | 2 | Picture width in pixels (0 with no picture). |
| 58 | 2 | Picture height in pixels (0 with no picture). |
| 60 | 2 + n | Core id: the `library_name` of the core, a length and UTF-8 bytes. |
| | 2 + n | Core version: the `library_version` of the core. |
| | 2 + n | Platform: the target architecture of NEPTRON (`aarch64`, `x86_64`). |
| | 2 + n | Game identity: the system folder, `/`, and the game key of the settings file (folders and save name). |
| `H - 4` | 4 | CRC-32 of the header bytes `0 .. H - 4`. |
| `H` | `w * h * 2` | The picture: RGB565, rows first, no padding. |
| | compressed size | The payload: the state of the core, raw deflate (`miniz_oxide`, level 1). |

Limits: a string has at most 255 bytes; `H` is at most 4096; the picture is at most 128 by 128 pixels; the uncompressed state is at most `MAX_STATE_BYTES` (64 MiB); the compressed payload is at most `MAX_STATE_BYTES` plus 1 MiB. The picture is `STATE_PICTURE_WIDTH_PX` (64) by `STATE_PICTURE_HEIGHT_PX` (48) pixels: the last picture of the game, scaled to that box by nearest pixel, with no turn.

**Append-only rules.** A new field goes after the game identity and before the header checksum, and `H` grows. A reader of version 1 reads the fields it knows and skips to `H`. A field never changes its offset, size or meaning, and is never removed. The version goes up only for a change that a reader of the old version must not read: a different payload coding, for example. A reader refuses a file of a higher version as "another version" (section 7).

**The size of a file.** The file is exactly `H + w * h * 2 + compressed size` bytes. A longer or a shorter file is damaged.

## 4. The write path

The write runs on the state worker thread (section 6), never on the frame thread.

1. Compress the state (raw deflate, level 1).
2. Free space: when the file system of the folder has less free space than the file plus `STATE_SPACE_MARGIN_BYTES` (1 MiB), stop with "full". Nothing is written.
3. Make the folder when it is missing (no link followed).
4. Remove `<file>.tmp` when it is there. Open `<file>.tmp` with `create_new`, so a link put there after the remove makes the open fail.
5. Write the header, the picture and the payload. `fsync` the file.
6. Rename `<file>.tmp` to `<file>`.
7. `fsync` the folder.
8. Read the free space again. Below `LOW_SPACE_BYTES` (64 MiB) the result says "low" (section 10.4).

The crash points:

| A stop after step | On the disk | The next start |
| --- | --- | --- |
| 1, 2 or 3 | The old file, or no file. | The slot shows the old state, or empty. |
| 4 or 5 | The old file, and a cut `.tmp`. | The slot shows the old state. A `.tmp` is never read. The next write of that slot removes it. |
| 6 | The new file. The rename is atomic on ext4. Before the folder `fsync` a power cut can still give the old file. | The new state, or the old state after a power cut. Never a mix. |
| 7 or 8 | The new file. | The new state. |

A write error at any step leaves the old file, removes the `.tmp` when it can, and gives the error with the path. A full disk at step 5 (`ENOSPC`) is "full" too.

## 5. The read path

For the slot list, the worker reads at most `H` bytes and the picture of each slot file. For a load, it reads the whole file, at most the limits of section 3. A read never follows a link at the file name and never reads a `.tmp` file. The checks, in order, and their result:

| Check | Result when it fails |
| --- | --- |
| The file is there. | Empty slot. |
| The file is a regular file, and its size is at least the smallest header (72 bytes) and at most the limits. | Damaged. |
| The magic. | Damaged. |
| The version is 1 or less. | Another version. |
| `H` is in range, and the header CRC-32 is right. | Damaged. |
| The strings, the picture size and the sizes are in their limits. | Damaged. |
| The core id, the core version and, for a core with the quirk `PLATFORM_DEPENDENT` or `ENDIAN_DEPENDENT`, the platform are the ones of the running core. | Another version. |
| The game identity is the one of the running game. | Another game. |
| For a load: the file size is `H` plus the picture plus the compressed size. | Damaged. |
| For a load: the payload inflates to exactly the uncompressed size, with a limit of that size. | Damaged. |
| For a load: the CRC-32 of the state. | Damaged. |
| For a load: the core takes the state (`retro_unserialize` returns true). | The core refused it. |

The core version is compared as a whole string (default, section 14). Each shipped core is built with its `GIT_VERSION` from the `.mk` file, so two builds of one commit give one string, and a new pinned commit gives a new string.

A state that fails a check is kept on the disk as it is. The session never writes over it except after "Replace this state?".

## 6. The session

### 6.1 The state worker

The session owns one thread, `save-states`, from launch to exit, for a game whose core can make states and whose content has a save name. It owns no lock. Two bounded channels, one in each direction, each with room for 3 messages: one save, one read and one list can be in flight.

- To the worker: `Save { slot, state, picture, header fields }`, `Read { slot, buffer }`, `List`.
- From the worker: `Saved { slot, buffer, result }`, `Read { slot, buffer, result }`, `Listed { slots }`.

The frame thread sends with `try_send` and reads with `try_recv`; it never waits. A full channel never happens: the frame thread keeps at most one job in flight for each kind, and the rows of section 10 are disabled while one is in flight. `quit()` and the drop close the channel and join the thread.

### 6.2 Save

The save is an event of the paused quick menu.

1. On the frame thread, in the core context of a GL core (`CoreRender::begin` and `end`, as `retro_run`): `retro_serialize_size`, then `retro_serialize` into the state buffer. The buffer is made at launch with room for the size at launch. A larger size later grows it once, at this event.
2. On the frame thread: the picture, scaled from the last picture into a buffer of 64 by 48 pixels made at launch, and a copy of it with the header of the job. For a GL core, the picture is read back from the image of the core (`read_picture`).
3. The buffer moves to the worker (no copy). The slot shows "Saving...".
4. The worker writes it (section 4) and gives the buffer back with the result. The frame thread takes it at the next frame.

### 6.3 Load and undo

1. The frame thread sends `Read` with the load buffer. The slot shows "Loading...".
2. The worker reads, checks and inflates the state into the buffer (section 5).
3. The frame thread takes the result. With a good state, in the same frame:
   1. The save RAM rule (section 8).
   2. The undo state: `retro_serialize` into the undo buffer, with the disc index.
   3. The disc (section 6.5).
   4. `retro_unserialize` with the state.
   5. When the core refuses the state, the session gives it the undo state back at once, so the game stays where it was, and the notice says so.
4. The game resumes (section 10.2).

"Undo load" gives the core the undo state: steps 3.3 and 3.4 with the undo buffer, and the undo state is then gone. A save does not change the undo state. A second load makes a new undo state. The undo state ends with the session.

The size given to `retro_unserialize`: the length of the state when it is at least `retro_serialize_size`; else the state padded with zeros to `retro_serialize_size`. PCSX ReARMed reads the size it expects whatever the length (`frontend/libretro.c:1364-1390`), so a short buffer would be read past its end.

### 6.4 Resume on start

- "Quit game" with "Resume on start" on: the session makes a state as in 6.2 and writes it to `resume.state`, then the save RAM flush runs and the threads stop. The quit waits for the write: the game has ended, so the wait stops no frame.
- The next start with "Resume on start" on and `resume.state` there: the launch reads and checks it (section 5) before the first mode, after the settle frames of the launch, and gives it to the core with the disc and the save RAM rule. The audio of the settle frames is dropped, so the sound starts after the load.
- A start that fails from that state (any result of section 5 but a good load): the game starts as usual, from its own start, and the notice of section 10.4 says so. The file stays.
- With the setting off, the launch reads no resume file, and "Quit game" writes none. An old file stays.

### 6.5 The disc of a state

For a game with a disc control interface, a state holds the index of the disc in the drive at the save. Before `retro_unserialize`, when the index in the drive is another, the session opens the tray, sets the index of the state and closes the tray, with no frames between. A state whose index is not below the disc count of the game is "another game". Both PlayStation cores also keep the index in the state and set it at the load (PCSX ReARMed `libpcsxcore/misc.c:810`; Beetle PSX `libretro.c:3976-3979`), so the two agree.

### 6.6 What the core context needs

| Call | Thread | Context |
| --- | --- | --- |
| `retro_serialize_size`, `retro_serialize`, `retro_unserialize` | The frame thread (the host thread) | Inside `CoreRender::begin` and `end` for a GL core: Beetle PSX HW reads its VRAM back from the GPU at a save and uploads it at a load (`mednafen/psx/gpu.c:3277-3305`, `3578-3588`). |

### 6.7 The start after a load

The owner decided one rule for every load, the same for every core (2026-12-02). A load from a slot, "Undo load" and the resume state at launch all follow it. A load in the time of the rule starts the rule again.

- **Picture.** The first frame that the core gives after a load is never presented (`AFTER_LOAD_HIDDEN_FRAMES`, 1). The session runs it at the load itself, in the core context, with no present for it: a load comes from the quick menu, whose opaque canvas the app draws over every present, or from the launch, before the first picture. The next frame of the loop presents the second frame of the core. A software core keeps its last picture in memory. A GL core draws into the image of the display, so until its next frame the session presents no game picture under the menu; the opaque menu covers it, so the screen does not change. This holds at "Resume on start" and for a repeated frame with no earlier picture.
- **Sound.** The samples of the core are silent for `AFTER_LOAD_SILENT_FRAMES` (6) core frames after the load. Then a linear ramp takes them to full level over `AFTER_LOAD_RAMP_NS` (20 ms) of core samples: the gain of stereo frame `i` of the ramp is `i * 32768 / n` in Q15, with `n` the stereo frames of the ramp at the core's sample rate. About 0.12 s in total.
- The session decides and applies the rule to the samples of the core before they enter the audio pipeline, in a buffer made at launch. The pipeline gets the same number of samples as with no rule, so its rate control sees no underrun. No allocation and no lock.
- The first frame is the first silent frame of the sound rule; the pipeline does not run at that time (the menu, or the launch).

## 7. The bad file cases

| Case | Found at | Row in "Load state" | Notice at a load |
| --- | --- | --- | --- |
| Cut off (short file) | the list (size) or the load | "Damaged", disabled | "This state is damaged and cannot load." |
| Random bytes | the list | "Damaged", disabled | as above |
| A bad payload (CRC-32, inflate) | the load | enabled | as above |
| Another game | the list | "Another game", disabled | "This state is from another game and cannot load." |
| Another core version, another core, a newer format | the list | "Another version", disabled | "This state is from another version and cannot load." (OP-131, point 7) |
| A wrong size, a state that the core refuses | the load | enabled | "This state cannot load. The game goes on from where it was." |

In "Save state" every slot is enabled: a save onto a bad file asks "Replace this state?" like any used slot. No case crashes or hangs: every read is bounded by the limits of section 3, and the inflate has the stated size as its limit.

## 8. The save RAM rule (OP-131, point 6)

A state of most cores holds the save RAM of the game (FCEUmm, Snes9x, FinalBurn Neo, Beetle PSX; section 11). After a load, the next flush would write the save RAM of the state over the save file. So before each load, in the same frame and before `retro_unserialize`:

1. The session flushes the save RAM as it is now to the save RAM writer, when it changed. With no free buffer, the load waits for the next frame and tries again (the menu shows "Loading...").
2. It asks the writer for a backup: the writer, after the writes before it in its queue, copies the save file to `<save>.bak` (`back_up_save_file`). The newer save is then the backup copy.
3. When the save RAM is still the one that the last load of the session left, it is no newer save: the backup of that load stays, and step 2 does not run. So two loads in a row keep the save of the game from before the first one.

The writer runs its jobs in order, so the backup holds the save as it was just before the load. At the first load from the quick menu in a session of a game with save RAM, the app shows the notice "Loading a state can replace in-game saves. The save from before is kept as a backup." once (default: once per game session, section 14). A game with no save RAM gets no backup and no notice. The backup of the resume load at start is made the same way, with no notice: the player chose "Resume on start".

## 9. The texts

### 9.1 The quick menu

The rows, after "Picture position" and the Disc row, before "Settings":

| Row | Kind | Disabled reason (at most 24 characters) |
| --- | --- | --- |
| Save state | page | "Not for this game": the core makes no state (`retro_serialize_size` is 0), or it has the quirk `SINGLE_SESSION` or `INCOMPLETE`, or the content has no save name. "Disc tray is open": a disc change waits for its frames (`DISC_TRAY_OPEN_FRAMES`). |
| Load state | page | "Not for this game", and "No states yet" when no slot holds a file. A load while the tray is open ends the change of disc with the disc of the state. |
| Undo load | action | Shown only while an undo state is held. |
| Continue next time | toggle, game level | none. Help: "Quit game keeps your place. The next start continues from there." |

The help of "Save state": "Keep this moment of the game in a slot." The help of "Load state": "Go back to a moment kept in a slot." The help of "Undo load": "Go back to the moment before the last load."

### 9.2 The slot list

The pages "Save state" and "Load state" list "Slot 1" to "Slot 10". Each row shows, in the value column:

- an empty slot: "Empty" (disabled in "Load state" with the reason "Empty");
- a used slot: its date and time, `02 Dec 14:30` (UTC), when the save had a known clock; else its place in the order, newest first: "Newest", "2nd newest" ... "10th newest";
- a bad slot: the reason of section 7;
- a slot in a write or a read: "Saving..." or "Loading...", disabled.

The help box shows the picture of the focused slot at its left and two lines of text at its right:

| Slot | Help |
| --- | --- |
| Used, page "Save state" | "Saved on 2 Dec 2026 at 14:30. A save here replaces it." (or "The newest state. A save here replaces it.") |
| Used, page "Load state" | "Saved on 2 Dec 2026 at 14:30." (or "The newest state.", "The 2nd newest state.") |
| Empty | "No state in this slot." |
| Damaged | "The file of this state is damaged. It is kept." |
| Another version | "This state is from another version. It is kept." |
| Another game | "This state is from another game. It is kept." |

A used slot in "Save state" asks first: the question "Replace this state?", the message "The state in slot 3 goes, and this moment takes its place.", the button "Slot 3", the working text "Saving...".

### 9.3 The clock

The clock is known when the time of the machine is at or after `CLOCK_KNOWN_AFTER_S` (2026-01-01 00:00 UTC) (default, section 14). A Raspberry Pi with no network starts in 1970, so its states show the order.

### 9.4 Notices

| When | Text |
| --- | --- |
| A save failed for a full disk, or a full share or drive (system error 28 or 122) | "The state was not saved. The disk is full." |
| A save failed on a read-only share or drive (system error 30) | "The state was not saved. The drive is read-only." |
| A save failed on a share or drive that is gone (system error 2, 6 or 19) | "The state was not saved. The drive is not there." |
| Any other failed save | "The state was not saved." The log keeps the error. |
| A save that the game refuses | "The state was not saved." and the reason in the words of the player: "This game cannot save states.", "The disc tray is open.", "Another save or load is not finished yet. Try again.", "Slot <n> does not exist.", "The emulator could not make the state." or "The game has ended." The log keeps the error. |
| Free space below 64 MiB after a save | "Space for saves is low: <n> MB free." |
| A load: section 7 | the texts of section 7 |
| The first load of a session with save RAM | "Loading a state can replace in-game saves. The save from before is kept as a backup." |
| A failed resume at start | "The game could not continue from where you left it. It starts from its beginning." |
| A failed resume state at quit | "The game could not keep its place: <reason>." |

## 10. The app

### 10.1 Save

Accept on a slot in "Save state" (after the question for a used slot) sends the action of the slot. The page stays; the row shows "Saving..." and then the new state. A failure gives a notice.

### 10.2 Load

Accept on an enabled slot in "Load state" sends its action. The row shows "Loading...". After a good load the menu closes as "Resume" closes it (with the keep prompt when the player changed a setting), and the game goes on from the state. After a failed load the page stays with the notice. "Undo load" closes the menu the same way.

### 10.3 Resume on start

The setting `game.resume_on_start` (Off, On; off by default) has the game and the system levels. The quick menu shows it at the game level. Its keep prompt ("This game", "System") moves a change to the system level, as for every setting of the quick menu; the setting has no global level, so "All games" keeps it for this game.

### 10.4 Low space

After each save the worker reads the free space of the file system of the folder. Below `LOW_SPACE_BYTES` (64 MiB) the app shows the notice of section 9.4, at most once per game session. A save that does not fit (section 4, step 2) writes nothing and gives the full notice.

## 11. The quirks of the shipped cores

From the source at the pinned commit. Paths are in the core repository.

| Core | Size | Needs | Save RAM in the state | Quirks and context calls |
| --- | --- | --- | --- | --- |
| FCEUmm `e0f3086` | Measured once per game, cached; reset in `retro_load_game` (`src/drivers/libretro/libretro.c:3425-3438`, `4079`). | Serialize needs the exact size, and fails while the Game Genie screen is open (`3441-3452`). Unserialize takes 16 bytes to 4 times the size (`3472`). | Yes: mapper WRAM, FDS disk (`src/boards/mmc1.c:336`, `mmc3.c:311`, `fds.c:764`). | None. The state version is not refused (`src/state.c:502-575`). |
| Snes9x `fae2fea` | 0 with no game, else a sizing pass at each call; depends on the game (`libretro/libretro.cpp:2417-2420`). | Serialize does not check the size (`2422`). Unserialize reads a stream: a longer buffer is fine, a short one fails (`snapshot.cpp:1148-1153`). | Yes, block `SRA` (`snapshot.cpp:1061`). | Asks `GET_SAVESTATE_CONTEXT` (`libretro.cpp:2403-2415`); the host answers `NORMAL`. |
| Genesis Plus GX `b9c2316` | Fixed, `STATE_SIZE` 0xfd000 (`libretro/libretro.c:3303`, `core/state.h:42`). | Both need exactly that size (`3322-3345`). A load resets the system first (`core/state.c:65`). | No: cartridge SRAM is not in the state (`core/state.c:200-290`). | `PLATFORM_DEPENDENT` (`libretro.c:3816`, `3829`). |
| FinalBurn Neo `d7450cf` | A scan of the driver at each call; per game (`src/burner/libretro/retro_memory.cpp:327-345`). | Unserialize fails on a buffer shorter than the scan, takes a longer one (`379-412`). No frames needed first. | Yes: NVRAM and memory card with `ACB_FULLSCAN` (`src/burn/state.h:47`). | `ENDIAN_DEPENDENT` (`libretro.cpp:1280`); asks `GET_SAVESTATE_CONTEXT` (`1316`). No header and no version in the state. |
| PCSX ReARMed `921faa0` | Fixed, 0x440000 (`frontend/libretro.c:1272-1276`). | Both ignore the size; unserialize reads the size it expects (`1300-1320`, `1364-1390`): the host pads (section 6.3). The state version must be exact (`libpcsxcore/misc.c:913-920`). | No: the memory card is not in the state; the load marks the card changed (`libpcsxcore/sio.c:791-794`). | None. Holds and sets the disc index (`misc.c:810`). |
| Beetle PSX HW `b76bfc5` | Fixed 16 MiB, unless the frontend accepts `FRONT_VARIABLE_SIZE` (`libretro.c:4612`, `7640-7662`). The host does not, so the size stays fixed. | The GL context at both (section 6.6). Serialize fails when the state does not fit (`7675-7734`). Unserialize takes a longer buffer (`mednafen/state.c:850-890`). | Yes: the memory card, which a load marks dirty, so the card of the state goes to the card file (`libretro.c:7781`, `frontio.c:5364`). | `CORE_VARIABLE_SIZE` (answered without `FRONT_VARIABLE_SIZE`). Holds the tray, the disc index and the disc serial (`3976-3979`). |

### 11.1 Why three cores are not exact after a load

Measured with `core-trace` on aarch64 (state at frame 450):

| Core | What differs | Cause in the source |
|---|---|---|
| Genesis Plus GX | Sound only, both runs. The reference is silent; after a load frame 450 has a peak of 770 (2.35 % of 32767), then 185, 44, 10, 2, 1, then 0 from frame 456. The 735 and 736 sample counts of the frames shift. | `state_load` calls `system_reset()` (`core/state.c:63-66`), which runs `sound_reset()` and `audio_reset()` (`core/system.c:344-352`): the blip buffers and the low-pass history `llp`, `rrp` are cleared (`system.c:165-176`), and so is the FM output `fm_last` (`core/sound/sound.c:381-395`). With AV bit 4 the core keeps its sound buffer, but only in the memory of the process, not in the state (`libretro/libretro.c:3307-3343`, `sound.c:647-680`). |
| FinalBurn Neo | The fresh run only: frame 450 is `video_cb(NULL, 352, 240, pitch)`, a repeated frame, and no earlier frame exists. | `retro_get_system_av_info` sets `bVidImageNeedRealloc` (`src/burner/libretro/libretro.cpp:1574`); the next `retro_run` then sends `NULL` (`1525-1533`). |
| Beetle PSX HW | Frame 450 in both runs, interlaced 640x472: the 236 lines of the field of the frame are right; the 236 lines of the other field come from before the load (the same process) or are black (a fresh process). | Each field writes only its own lines (`mednafen/psx/gpu.c:2761-2766`) into the surface `surf` (`libretro.c:435`, made at `4309`), which the state does not hold. |

### 11.2 Each core against the rule

Every core gets the one rule of section 6.7: the picture of the first `AFTER_LOAD_HIDDEN_FRAMES` (1) core frames after a load is not shown, and the sound of the first `AFTER_LOAD_SILENT_FRAMES` (6) is silent, then ramps up over `AFTER_LOAD_RAMP_NS` (20 ms). The constants are in `neptron-session`; no core file declares its own values. The measures of section 11.1 fit inside the rule:

| Core | Frames whose picture differs | Frames whose sound differs | Sound after them |
|---|---|---|---|
| FCEUmm, Snes9x, PCSX ReARMed | none | none | the reference |
| Genesis Plus GX | none | 6 | a fixed stream of its own |
| FinalBurn Neo | 1 | none | the reference |
| Beetle PSX HW | 1 | none | the reference |

The sound of Genesis Plus GX after the silent frames is not the sound of the reference: its load clears the blip buffers and the low-pass history (`core/system.c:165-176`), so the sound synthesis starts at another phase. The same sound then comes with other sample values and with one stereo frame more over 174 frames (128,055 against 128,054); in the window of `core-trace` the 5 blocks of its one sound (frames 513 to 519, peaks 4186 and 2722 against 4192 and 2705) differ from the reference. The stream after a load is the same in the same process and in a fresh core, block for block, and the same from run to run. The ramp after the silent frames hides the step into that stream.

The host answers:

| Call | Answer |
| --- | --- |
| `GET_SAVESTATE_CONTEXT` | `true`, writes `RETRO_SAVESTATE_CONTEXT_NORMAL`. A null pointer: `true` (the core asks whether the call exists). |
| `SET_SERIALIZATION_QUIRKS` | `true`. The host keeps the flags and clears `FRONT_VARIABLE_SIZE` in the answer: it gives the core a buffer of the size of `retro_serialize_size` at each call. A null pointer is refused. |
| `GET_AUDIO_VIDEO_ENABLE` | as today: video and audio, never the bits 4 (fast save) or 8 (no audio). |

`SINGLE_SESSION` and `INCOMPLETE` disable the rows (section 9.1). `MUST_INITIALIZE` needs no rule: a state is made only from the quick menu, after the core ran, and the resume load comes after the settle frames. `PLATFORM_DEPENDENT` and `ENDIAN_DEPENDENT` add the platform check of section 5.

## 12. The real-core check

`cargo xtask core-trace` runs, after the trace cases, a state round trip for each plain case, in the same guest with the same content and input:

1. Process 1 runs the case to frame `A` (450), makes a state and writes it to the work folder, runs to frame `B` (630) and prints the hash of the picture and of the sound of each frame (`first`). It gives the core the state, runs from `A` to `B` again and prints the hashes (`again`).
2. Process 2 opens the core again with the same content, gives it the state of process 1 before the first frame, runs from `A` to `B` with the input of those frames, and prints the hashes (`fresh`).
3. `xtask` checks both runs against the rule of the session (section 11.2), with the constants of `neptron-session`:
   - The picture hash of every frame from `A + AFTER_LOAD_HIDDEN_FRAMES` on equals the first run.
   - The sound hash of every frame from `A + AFTER_LOAD_SILENT_FRAMES` on equals the first run, or the sound is a fixed stream of its own. The program hashes the samples from that frame to the end as one stream, in blocks of 1024 stereo frames. When a sound hash after the silent frames differs, the stream of the same-process run and the stream of the fresh run must be equal block for block, and must differ from the reference; `tests/traces/<case>.state` stores them, with the blocks that differ from the reference and the stereo frames of both streams.
   - The frames that differ inside the rule, with the sound peak of each, go to `tests/traces/<case>.state`, which the run compares as a trace; `--bless` writes it. A core update that changes them fails, also when the core becomes better.
4. It prints the size of the state, raw and compressed.

The trace program draws with no GL context, so Beetle PSX HW runs its software renderer there. The state path of its GL renderer is a hardware check (`docs/hardware-checklist.md`).

## 13. Tests

| Plan item (OP-131) | Where |
| --- | --- |
| The format: every field, the append-only rule, each bad file case, random bytes over many seeds | `neptron-session`, `src/states/format.rs` |
| The atomic write: a stop at each step with the older state still good, a full disk, a link at the temp path | `src/states/store.rs`, with a fake file system that stops at a step or is full |
| A long random sequence of save, load, undo, replace and frames against a model, with a fixed seed list and a printed failing sequence | `tests/integration/states.rs` |
| The round trip on the test core with equal picture and sound hashes frame for frame | `tests/integration/states.rs` |
| A load after a restart of the process | `tests/integration/states.rs` (two processes) and the app rig |
| Each menu path through the app rig | `apps/neptron/tests/app/states.rs` |
| The host: serialize, unserialize, the size and pointer checks, the quirk and context answers | `neptron-libretro`, the fake core and `tests/test_core.rs` |
| The real cores | `cargo xtask core-trace` (section 12) |
| The owner's games by hand, the time to save and to load, no click | `docs/hardware-checklist.md` |

## 14. Defaults

| Question | Default | Where | How to change |
| --- | --- | --- | --- |
| Can a state of another core version load? | No: refused as "another version", kept. | Section 5 | Compare a version prefix in `states/format.rs`. |
| When does the save RAM notice show? | Once per game session, at the first load. | Section 8 | `Session` state flag. |
| When is the clock known? | At or after 2026-01-01 UTC. | Section 9.3 | `CLOCK_KNOWN_AFTER_S`. |
| The time zone of the date | UTC: the image has no time zone setting. | Section 9.2 | A time zone setting. |
| Is the undo state kept across a restart? | No: in memory for the session. | Section 6.3 | A hidden `undo.state` file. |
| The ramp after a load | 20 ms, linear, after 6 silent frames. | Section 6.7 | `AFTER_LOAD_RAMP_NS`, `AFTER_LOAD_SILENT_FRAMES`. |
| What does the menu do after a save and after a load? | A save stays on the page; a load and an undo close the menu. | Section 10 | `shell/states.rs` of the app. |
| The picture size | 64 by 48 pixels, RGB565. | Section 3 | A new field, with the size in the header. |
| The low space limit | 64 MiB free, and 1 MiB margin over the file. | Sections 4 and 10.4 | `LOW_SPACE_BYTES`, `STATE_SPACE_MARGIN_BYTES`. |
