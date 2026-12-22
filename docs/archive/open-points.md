# Settled open points

The entries that left `docs/open-points.md` because nothing in them is open: a task closed them, or the owner decided and the code follows the decision. Each entry is word for word as it was, with its id. The paths in an entry are those of its day, but the paths to the documents removed on 2026-12-22 were corrected in OP-096, OP-107 and OP-117. The spec or the ADR that an entry names is newer than the entry. The Status line of OP-018, OP-067, OP-107, OP-132, OP-133 and OP-162 was corrected at the move of 2026-12-22, because it said less than the code does.

An entry that opens again moves back to `docs/open-points.md` with the same id.

### OP-005: The CI workflow was never run.

- Status: closed by the CI task. The workflow runs on every push of `main`; the first green run is 43637921848 of 2026-11-14 (commit `4b9f3c9`). OP-104 holds what CI does not cover.
- Where: `.github/workflows/ci.yml`, `.github/workflows/images.yml`, `.github/image-targets.json`, `docs/ci.md` (jobs, caches, times)

### OP-007: Can preset data derived from Switchres stay in the permissively licensed tree?

- Raised by: T02
- Status: decided
- Default: the 25 files in `data/monitors` stay, and `data/monitors/README.md` states the origin (Switchres, GPL-2.0-or-later, commit 09272ac).
- Where: `data/monitors`
- How to change: move the presets to a directory with its own GPL licence file, or write the values again from the monitor specifications.
- Decision: the owner (2026-11-11): the presets stay in `data/monitors`, and that directory is licensed GPL-2.0-or-later with its own `LICENSE` file. The same holds for `vendor/switchres`.

### OP-011: How is the UI placed on a super-width mode?

- Status: closed by C01 (ADR 0005).
- Decision: `Scene::ui_dest` is a destination rectangle that the video side sets: the full active area on a CRT, a centred box with one scale for both axes on a flat panel. The renderer scales the canvas into it with nearest, each axis on its own.
- Where: `crates/neptron-types/src/scene.rs`, `docs/adr/0005-ui-destination-in-scene.md`

### OP-012: What the OpenGL ES renderer must do to match the reference renderer.

- Status: closed by T19; P10 and P11 changed the means on the Raspberry Pi 3. Limits: OP-043.
- Rule: exact for nearest and UI pixels, within 1 per channel for sharp bilinear, under Mesa software GL. Means now: one texel per pixel in BGRA bytes with the 16-bit formats expanded on the CPU (rounded, not bit replication), the destination index from a varying, the quad limited to the pixels inside the frame, the taps clamped to the crop.
- Where: `crates/neptron-gfx/src/gles`, `crates/neptron-gfx/src/reference.rs`

### OP-013: Nothing forces a caller to apply the pixel clock limit of an EDID profile.

- Status: closed by T22; no contract change.
- Decision: `Monitor::caps_for` applies `EdidProfile::limit_caps` for every EDID monitor, so the engine never calls the policy without the limit.
- Where: `crates/neptron-video/src/monitor.rs`, `crates/neptron-platform/src/profile.rs`

### OP-018: Sync polarity and the largest size of the GPU are not checked by `validate`.

- Raised by: T04
- Status: closed: `validate` rejects a wrong sync polarity (`Rejection::SyncPolarity`, task N04) and a mode larger than the GPU takes (ADR 0030, task T122)
- Default: not checked. The KMS test-only commit refuses a mode that is too large.
- Where: `crates/neptron-safety`
- How to change: add `Rejection` variants (a contract change).

### OP-022: Core options cannot be schema entries.

- Raised by: T08
- Status: closed by task S05 (see OP-126)
- Default: keys under `[core.<name>]` are kept in the file and reported as unknown keys.
- Where: `crates/neptron-settings/src/schema.rs` (`Entry` and `Kind` use `&'static str`)
- How to change: a namespace for options that a core declares at run time.

### OP-025: `cargo xtask clippy -p` does not check test code.

- Status: closed by T10: the command passes `--all-targets` (`xtask/src/main.rs`).

### OP-026: On a 31 kHz monitor, Switchres pads a 224-line source to 500 lines.

- Status: closed by T15 and C02.
- Decision: the policy ranks a padded mode after the exact results when the game fills less than `PADDED_FILL_MIN_PERCENT` (75 %) of its picture lines. A table row on a 30 kHz profile proves it.
- Where: `crates/neptron-modeline/README.md` ("Padding (OP-026)"), `tests/integration/safety.rs`, `tests/integration/policy_table.rs`

### OP-028: SDL has one event pump for each process, and the keyboard pad of the window owns it.

- Status: closed by T18.
- Decision: the SDL3 gamepad source reads the gamepads with no event pump (`SDL_UpdateGamepads`), so the window keeps the one pump of the process. Gamepads and keyboards have separate device id ranges.
- Where: `crates/neptron-input/src/sdl.rs`, `crates/neptron-input/src/device.rs`, `crates/neptron-window/src/keymap.rs`

### OP-031: The UI needs data per option and names for its pages.

- Status: closed by T20.
- Decision: an option has a label, a detail and a disabled reason (`is_enabled`); the display panel and the quick menu have named page ids; `Intent::DismissNotice` exists.
- Where: `crates/neptron-ui/src/snapshot.rs`, `intent.rs`

### OP-032: `present` or `set_mode` while a flip is pending.

- Status: closed by C07 (ADR 0007).
- Decision: the `Display` contract states the rule: `present`, `set_mode` and `blank` return `DisplayError::Device` as busy while a flip is queued, and a backend never drops a queued flip. The engine waits for the flip first.
- Where: `crates/neptron-backend/src/display.rs`; `crates/neptron-testkit/README.md`, section "What the real backend must match"

### OP-037: The x86_64 image was never built or booted.

- Status: closed by T28 and the first PC bench session (2026-11-13).
- Answer: the x86_64 PC image builds and boots in QEMU on BIOS and UEFI, and the development image ran on the owner's PC on 2026-11-13 (OP-078 to OP-084). OP-077 lists what is still not proven.
- Where: `os/README.md`, section "Not verified"

### OP-038: Which combination is the blind recovery, and the arcade quick-menu rule.

- Status: closed by C03.
- Decision: the owner (2026-11-11): Select+Start opens the quick menu, and the same combination held for 5 s is the blind recovery. "Hold Start for N seconds" is a setting, off by default, 2 s on an arcade panel: `input.menu_hold_start_seconds`.
- Where: `QUICK_MENU_COMBO`, `BLIND_RECOVERY_COMBO` and `BLIND_RECOVERY_HOLD_NS` in `crates/neptron-input/src/hotkeys.rs`

### OP-040: The zip path of the libretro host is not tested with a real core library.

- Status: closed by T24: all three real cores (FCEUmm, Snes9x, Genesis Plus GX) load a zipped ROM, with the same frame and audio hashes as the plain ROM.
- Where: `crates/neptron-libretro/tests`, `crates/neptron-testcore`

### OP-044: A binary that embeds the monitor presets carries their GPL licence.

- Status: closed by T27: `apps/neptron/src/presets.rs` loads the presets at run time.
- Decision: the owner (2026-11-11): the main binary loads the monitor presets from files on the image at run time and embeds no GPL data. `kms-spike` embeds `data/monitors`, states `(MIT OR Apache-2.0) AND GPL-2.0-or-later`, is a bench tool, is not shipped, and stays as it is.
- Where: `tools/kms-spike/Cargo.toml`, `data/monitors/LICENSE`

### OP-046: Readings of the Definition in the ODREN policy that the owner must confirm.

- Raised by: T15 and its reviews
- Status: decided; C02 built points 1 and 2
- Default: each reading is one named constant or function, listed in the README under "Readings".
  1. See the decision.
  2. See the decision.
  3. A mode is padded when the game fills less than 75 % of its picture lines (`PADDED_FILL_MIN_PERCENT`). The Definition gives no number.
  4. With `exact_x2`, a padded mode at the doubled rate ranks before an unpadded exact multiple at the game's rate (Game Boy on `pc_31_120`: 144 lines in a 224-line border mode at 119.456 Hz wins over 3x at 59.728 Hz).
  5. A medium-resolution source on 15 kHz is shown interlaced 1:1 before the fit.
  6. "Matches to two decimals" means a difference under 5 mHz (`REFRESH_MATCH_MHZ`). `force_60` is 60.000 Hz exactly.
  7. A flat panel gives no notice for its refresh rate.
- Where: `crates/neptron-modeline/README.md`, `crates/neptron-modeline/src/policy`
- How to change: edit the named constant or function, and update the table rows and the goldens.
- Decision: the owner (2026-11-11): (1) `native` means the lines of the game 1:1 and never a multiple; `auto` takes the best exact result for the monitor, which is native on 15 kHz and line doubled on 31 kHz. (2) Pixel exact has priority: a border mode can have any height that the monitor accepts, and a filtered fit is the last choice. Change C02 does both. Points 3 to 7 keep their defaults.

### OP-048: What the app must do for the confirm dialog and the screens.

- Status: closed by T27.
- Answer: `apps/neptron/src/nav.rs` stops every repeat on a prompt and ignores held keys until release, with a first repeat delay of 400 ms (`REPEAT_DELAY_NS`); the `ConfirmId` is the guard's prompt id; a late Keep gets `ConfirmError::Expired` and does nothing; `DismissNotice` removes the notice (`apps/neptron/src/shell/intents.rs`).

### OP-050: Black scanlines for line-doubled 480p.

- Status: closed by C04 (ADR 0006).
- Decision: the owner (2026-11-11): black scanlines are in the MVP for a whole vertical multiple, with a strength setting. They must look right, like other setups and hardware line doublers, and the `Scene` type lets more scanline kinds and their own settings follow with no second contract change.
- Where: `crates/neptron-types/src/scene.rs`, `crates/neptron-gfx`

### OP-052: Scanline defaults and what follows later.

- Raised by: C04 and its review
- Status: decided
- Default: the strength default is 75 percent. MiSTer offers 25, 50 and 75 for VGA monitors and no 100; users on PC CRTs mostly prefer 75; black lines on every second line halve the light. The dark line is the second of each pair. At 3x one line in three is dark, at 4x two in four: black lines stand in for the "shaped scanlines" of the Definition until that kind exists. `auto` is off on a flat panel and on 15 kHz. The 15/31 kHz boundary is 20 kHz by the line rate of the mode. The UI can offer presets (off, light 25, medium 50, strong 75, black 100). No test links the mode names in `neptron-settings` with `ScanlineMode` in `neptron-types`; a crate that uses both must add it.
- Where: `crates/neptron-types/src/scanline.rs`, `crates/neptron-settings/src/builtin.rs`, `docs/adr/0006-scanlines-in-scene.md`
- How to change: edit the named constants. A new scanline kind is a new variant of `ScanlineKind`. CRT shaders for flat panels (mask, glow, curvature) need one more field in `Scene`, a post-process stage in the GLES renderer, and a tolerance comparison in place of the byte-equal one.
- Decision: the owner (2026-11-11) asked for a researched default for VGA monitors; 75 percent. Shaders for flat panels come after the MVP.

### OP-053: Two test ROMs hold art of other owners, so they are outside the repository.

- Raised by: T24 review
- Status: decided
- Default: the SNES and Mega Drive builds of the 240p Test Suite contain backgrounds from Sonic (Sega) and Kiki Kaikai (Taito) and "Donna" art with no stated licence. They are in no commit. `cargo xtask core-trace` reads them from `~/.cache/neptron/test-roms` and checks their SHA-256. A missing file fails the run with a line that names it. The NES build (240p-test-mini v0.23, GPL-2.0-or-later, own art) is in the repository. A machine without the two files, a CI runner too, cannot pass tier T4.
- Where: `tests/roms/README.md`, `xtask/src/os/core_trace.rs`
- How to change: accept the two files in the repository with an ADR, or build the suite from its GPL source with that art removed or replaced (needs the SNES and Mega Drive toolchains and new traces).
- Decision: the owner (2026-11-12): a ROM with a clear open licence for all its content can be in the repository; any other ROM stays outside and is downloaded to the development machine for the tests. The NES build stays in. The SNES and Mega Drive builds stay outside.

### OP-054: Non-commercial cores in a distributed image.

- Raised by: T24
- Status: decided
- Default: the PC and Pi images hold Snes9x and Genesis Plus GX. Both licences forbid sale and commercial use. Genesis Plus GX also links LGPL code (Nuked OPN2). FCEUmm is GPL-2.0-or-later. FinalBurn Neo is ADR 0014.
- Where: `os/package/libretro-*`, `data/cores`
- How to change: download the cores at first boot, or use other cores (bsnes, BlastEm).
- Decision: the owner (2026-11-12): the product is open source and not commercial, so an image can hold Snes9x and Genesis Plus GX. The image must carry the licence texts and the `make legal-info` output, and must never be sold. T28 does this.

### OP-056: Policy choices of change C02 that the owner has not confirmed.

- Raised by: C02 and its review
- Status: decided
- Default: (1) on a 31 kHz monitor the `native` style takes double refresh on its own when the game's lines at the game's rate do not fill the range, and gives a notice. (2) The overscan crop bound is 8 lines per edge, the crop is symmetric, and an odd miss costs one extra line. (3) A padded exact mode is used only when the game fills at least 75 percent of the picture lines; a smaller fill ranks after it. (4) The standard border heights 224 and 240 come first, so a 192-line game gets 448 lines before 400. (5) Donkey Kong with `native` on `pc_31_120` shows at full height at 121.212 Hz with a crop of 8 lines per edge. (6) A double rate that the user asks for (`exact_x2`) ranks like a forced rate, before any fill comparison.
- Where: `crates/neptron-modeline/src/policy/crt.rs`, `crates/neptron-modeline/src/policy/choose.rs`, `crates/neptron-modeline/README.md` (Order, Known limits)
- How to change: the bounds are named constants (`OVERSCAN_CROP_MAX_LINES_PER_EDGE`, `PADDED_FILL_MIN_PERCENT`, `BORDER_LINES`). The order is in `native_key` and `entry`. Each rule has a table row in `tests/integration/policy_table.rs`.
- Decision: the owner (2026-11-12): accepted as built.

### OP-058: Layout and alert of the video status block.

- Status: closed by C06.
- Decision: the owner (2026-11-12): the layout stays (the result words on two lines under the mode line, five lines always, the block only when 2 rows of the page fit under it). An alert gets the text mark `[!] ` and the warning colour `#FF8020`; errors get `#FF6060`; the speed word is `speed (X to Y Hz)`. A version 2 skin file requires both colour keys. A warning notice uses the warning colour on its title bar.
- Where: `crates/neptron-ui/src/screens/video.rs`, `crates/neptron-ui/README.md` (the contract of the text)

### OP-059: The bounded flip wait is not in the `Display` contract or the fake.

- Status: closed by C07 (ADR 0007).
- Answer: `KmsDisplay::wait_flip` waits at most `FLIP_WAIT_LIMIT_MS` (500 ms) and a flip stays queued after any failed wait, in the fake too; `FlipFault::Slow` exists; `Display::blank()` is in the contract, the fake, the KMS backend, the window and the engine.
- Where: `crates/neptron-backend/src/display.rs`, `crates/neptron-testkit/src/display.rs`

### OP-061: Engine points for the session and the app.

- Status: closed by T27 and C07: the app calls `set_scanlines` with the settings (`apps/neptron/src/shell/boot.rs`, `shell/intents.rs`), and `Display::blank()` exists (ADR 0007).
- Labels as built: the status text comes from `Odren::video_status` (the read back); a status from a proposal is for the Display panel preview only. On the mode line an interlaced 1:1 mode shows `native`, the fitted rung `fit`, a flat panel `panel`, a multiple `Nx`. `exact` shows with no fit, crop, padding or speed change (a fractional horizontal scale under a fixed super width counts as exact). `double refresh` shows also when the user asked for it. A field rate of 100 Hz or more makes the mode line 38 characters, and the UI cuts it.
- Where: `rung_label` and `write_result` in `crates/neptron-video/src/odren.rs`, `status.rs`

### OP-067: Hardware-rendered (GPU) cores, and which emulators are supported.

- Raised by: the owner (2026-11-12), in a side session
- Status: closed by S02 (ADR 0022): the host takes GL and GLES cores. Vulkan is task R04
- Default: the MVP host takes software frames only. Direction: libretro cores only, and no standalone emulators, because they open the display themselves and go around the mode control and the safety path.
- Where: `crates/neptron-libretro`, `crates/neptron-gfx`, `data/cores`
- How to change: add the libretro hardware render interface to `neptron-libretro` (context create, reset, destroy; protect the GL state of the renderer), a desktop OpenGL context through EGL next to GLES in `neptron-gfx`, the internal resolution per core in the core files (1x for a CRT so nothing is filtered), and Vulkan later. Size: about one wave. The target is the cores that Batocera and RePlayOS offer, for example Dreamcast and GameCube.

### OP-070: Licence of the 15 kHz kernel patch set. Must be closed before any image with the set is distributed.

- Status: closed by M12 (ADR 0018). The author set the patches to GPL-2.0-only (commits `c57e6508`, `7abc1ed3`, LICENSE `e106247a`; issue 22). NEPTRON pins `d85a343379f7f54155f69ef56dc544b666635894` (the nine `linux-6.18` files are byte-identical to the old pin). Every PC image applies the set, `LICENCES.txt` names the set, its commit and its licence, and each image carries a written offer for its sources. The Pi image never takes a kernel patch (`os/board/rpi/check-kernel-patches.sh`). `--no-kernel-15khz` stays for the bench comparison.
- Decision: the owner (2026-11-12): include the patches, ask the author, and if the licence is not GPL-2.0, write NEPTRON's own patch from the kernel source and documentation, without the text of the set, under GPL-2.0 in `os/patches`, and remove the set (a copy or an adapted copy does not clear the licence); the bench records which modes the unpatched driver refuses. The owner (2026-11-13): every PC release image includes the 15 kHz patches. The owner (2026-11-19) accepted the remaining risk: the earlier contributors Ansa89, MaKoTo, substring, Calamity and amxcs did not state GPL-2.0 themselves; if one objects, the own-patch plan applies.
- Where: `os/patches/linux/linux.hash`, `os/README.md`, `os/board/pc/LICENCES.txt`, `docs/adr/0018-*`

### OP-071: Owner decisions on flat panels.

- Status: closed by C08 (ADR 0010, `OutputKind`). Limits as built: OP-075.
- Decision: the owner (2026-11-12): flat panels are in the MVP and must be usable: native mode, the game's shape with a whole vertical factor, centred, black around it. Pixel exactness matters only on a CRT; a sharp filter is accepted with no alert; a blurry picture is never accepted; CRT shaders for panels come after the MVP. A VGA output behind a DAC is a CRT (an analog EDID or an adapter that reports VGA selects the CRT path); an adapter with its own digital EDID cannot be detected, which the owner accepts: the user's preset wins over detection, and the first boot on a new output is under the confirm prompt. CRT limits apply to an analog output only, and the type system tells digital from analog.

### OP-076: The first boot shows a confirm prompt also when nothing would change.

- Status: closed by M01 (ADR 0013): a boot whose wanted monitor is the safe default, is trusted by its class, or is confirmed at this place opens no prompt and shows no notice.
- Where: `crates/neptron-video/src/guard/machine.rs` (`Guard::boot`)

### OP-079: No way to copy games over the network.

- Status: closed by C13 (`docs/spec/network-share.md`); the later steps are OP-092.
- Decision: Owner, 2026-11-13: an SMB share in every image, development and release, on by default, as Batocera does. Built: the in-kernel server `ksmbd`, one share of `/share`, guest read-write, plus the published account `neptron` with password `neptron` and the guest's rights (owner, 2026-11-13: Windows 11 24H2 refuses guest sessions); wired DHCP in the background in every image; mDNS name `neptron.local`; the off switch is the file `/state/network-share-off`. Any host on the local network can write files that the scan and the cores then read as root; the spec states the exposure.

### OP-082: The quick menu shows rows that a flat panel ignores.

- Status: closed by C11.
- Decision: each setting says on which display class it has an effect (`AppliesTo`); a row that a flat panel ignores is disabled with the reason "Not used on a flat panel". The scanline rows stay active, because scanlines work on a panel. Since M08e the picture mode acts on a flat panel, and the refresh rate row is disabled there.

### OP-083: The frontend starts before a monitor answers.

- Status: closed by C11; the hardware check is in `docs/hardware-checklist.md`.
- Decision: with output `auto` the frontend waits at most 15 s for a display that the connector rule accepts, then exits with code 69; the launcher restarts it after a fixed 1 s, counts no crash, and logs at most one line per minute. An analog connector with no EDID still needs a named output.

### OP-084: Small findings of the first hardware session.

- Status: closed by C11; the Intel display firmware continues in OP-086.
- Decision: (1) the Mesa shader cache is on the state partition, or off when that partition is in RAM or read-only. (2) A settings file with no value is not written, and is removed when its last value goes, unless it held a comment or a newer schema version. (3) The Realtek firmware (rtl8168h) is in the development image only.

### OP-085: Audio settings: volume and output device.

- Status: closed by C12 (ADR 0011, `docs/spec/audio-settings.md`); the later steps are OP-087 and OP-088.
- Decision: the owner asked for volume and output device in the MVP (2026-11-13). Built: `audio.volume` (percent, software, after the resampler; default 80, because the boot sets the hardware mixer to 0 dB; 100 is bit-exact; global, system and game levels) and `audio.output` (`auto` or a stored ALSA name such as `hw:CARD=PCH,DEV=3`; a new device takes effect at the next start; `auto` takes the one HDMI/DP output with a monitor, else the first analog output, else the default device; an absent named device falls back to the default with a notice).

### OP-086: The Intel display firmware (DMC) is not in the image.

- Raised by: C11, from the kernel log of the first hardware session (2026-11-13)
- Status: decided
- Default: not added. The display works without it; only the low-power states of the display are lost. The i915 driver is built into the kernel and asks for the file before the root file system mounts, so a file in `/lib/firmware` does not help.
- Where: `os/board/pc` (kernel config), `os/board/pc/LICENCES.txt`
- How to change: (a) put the file inside the kernel image with `CONFIG_EXTRA_FIRMWARE`, which places an Intel binary inside the GPL-2.0 kernel image and needs a licence check; (b) build i915 as a module, which changes a recorded design choice.
- Decision: Owner, 2026-11-13: leave it out.

### OP-089: The shared cross-build cache gives stale results between worktrees.

- Status: closed by M11 (2026-11-23).
- Answer: each checkout has its own target folder in the cross volume `neptron-cross-<arch>`; `os build` adds the rebuild targets of the NEPTRON packages itself, and the packages copy their source fresh. A warm image build from a task worktree proved it. M11 also pushes the arcade index and `input/` with `os push --data` (OP-113); that push has not run against the bench PC.
- Where: `xtask/src/os`

### OP-090: Settings under one home row, a submenu arrow and a breadcrumb.

- Status: closed by C15 (`docs/spec/ui-navigation.md`).
- Decision: the owner (2026-11-13): in the MVP. Built: one `Settings` row on home that opens a page with Display, Audio and the other panels; an arrow at the right of every row that opens a page; a breadcrumb in the title bar; the same rules in the quick menu of a game.

### OP-095: The first boot did not attach the new share partition on real hardware.

- Status: closed by C16 and C18; OP-101 continues the limits.
- Decision: the owner (2026-11-13): the share partition must always work. Built: the partition step is judged by its result, the partition attaches in the same boot, an existing share is adopted as it is, no silent exit, messages go to `/state/log/storage.log`, a tier 3 case has an old share on the disk, and C18 adds the user-confirmed format for the states the script does not fix. The root cause on the bench stick (likely a stick that rejects the cache flush) is not proven.
- Where: `os/board/common/rootfs-overlay/etc/init.d/S06neptron-storage`, `xtask/src/os/boot_check.rs`

### OP-096: The Raspberry Pi image: composite first, GPIO DACs later.

- Status: closed by P01 to P07 (`docs/spec/raspberry-pi.md`, ADR 0012, the TV policy, the `TV mode` property in `neptron-kms`, the `rpi-arm64` image, the app wiring, the import of `neptron.toml`). P09 (the bench session) is left. OP-097 to OP-103 hold the points of the first tests.
- Decision: the owner (2026-11-13): composite is the default output, NTSC at 60 Hz, and the user can change the standard (PAL at 50 Hz, PAL at 60 Hz and the others the hardware gives); the picture must be as sharp as composite allows and work on a 15 kHz tube. The GPIO DACs (VGA666, RGB-Pi, Pi2SCART) are not in the first image; they need a line in the boot configuration on the card (`docs/spec/video-output.md`, section 3). Owner, 2026-11-13: the test board is a Pi 3 B+ (the tests of 2026-11-14 ran on a Pi 3 B); HDMI on the Pi is in the first image as a flat panel; the default standard stays NTSC; the default width rule is `aspect`; the names NTSC and PAL are used only for composite, other outputs show lines and rates.

### OP-105: The keep or revert dialog of the display behaves wrongly.

- Status: closed by M01 (2026-11-16): `docs/spec/display-guard.md` and ADR 0013; the hardware checks are in `docs/hardware-checklist.md`.
- Decision: the owner accepted trust by display class (an EDID flat panel and a composite TV get no boot prompt), a 15 s window from the first settled picture, a failed boot only for a run that ends abnormally before its first picture, one record per place, and two rows to leave the safe mode. The causes found: the boot prompt asked to confirm the safe default itself, a return from a game was a new boot, and the record held one place only.

### OP-107: TATE mode: a monitor on its side, with the UI and the games turned.

- Raised by: the owner (2026-11-16); important to him, planned after the MVP
- Status: closed by N01 (`docs/spec/tate.md`, ADR 0020 and ADR 0021)
- Default: version 0.1 shows a vertical game upright on a horizontal display (rotation in the renderer, ADR 0015). It has no mode for a monitor that stands on its side: the menu is not turned, and a vertical game is not shown at its native lines on such a monitor.
- Where: `docs/spec/arcade.md` (the TATE section has the design notes), ADR 0015, `docs/spec/tate.md`
- How to change: a task of the first taskboard after the MVP. It covers a setting for the screen orientation with a direction (left or right), the UI drawn turned, a vertical game at its native lines with no rotation (240p at the game's own rate on 15 kHz), a horizontal game turned or refused on such a screen, the input directions turned in the menu, and the boot picture.
- Decision: Owner, 2026-11-19: TATE is the first task after version 0.1. One system setting gives the screen orientation: 0 (YOKO), 90, 180 or 270 degrees, and the UI follows it. In Auto a vertical game runs at its own lines, full screen; a horizontal game shows upright and small, with a notice. Each game has an orientation override (Auto, 0, 90, 180, 270) in its display settings.

### OP-117: Decisions of 2026-11-24.

- Raised by: the owner (2026-11-24)
- Status: decided
- Default: release 0.1.0 is an internal milestone: a tagged state of `main` with images that the release workflow built and checked. It need not be perfect. Versions 0.x are published and anyone can use them; the release for the public is 1.0. TATE mode is the first task after 0.1 (OP-107), and the points that wait until after 0.1 (OP-116, and the list in `docs/product.md`) are the work list toward 1.0. The bench monitor on VGA is a Samsung SyncMaster 750s, a 31 kHz PC CRT that never gets 15 kHz; the 15 kHz display is a consumer TV on RGB SCART or composite.
- Where: `.github/workflows/release.yml`, `docs/hardware-checklist.md`
- How to change: a release 0.x is a GitHub pre-release until 1.0.
- Decision: Owner, 2026-11-24: 0.1.0 is an internal milestone and the public release is 1.0; the notice texts of the review fixes of 2026-11-23 are approved. Task C19 changes: the saves move to the share partition, in a `saves` folder beside `roms` and `bios`, so one share holds all three and a stick in a computer shows the saves; there is no second network share. The owner chose this over a mount of the state partition's saves inside the share, and knows the cost: exFAT has no journal, so a power cut can damage a save, and a share that mounts read-only needs a fallback for the saves. It is one of the first tasks after 0.1, with TATE mode. On a turned screen the menu has its own portrait layout (240 wide, 320 high); it is never squeezed and never interlaced to fit. This is a hard requirement of the owner, and it settles questions T3 and T4 of `docs/spec/tate.md`. The UI becomes responsive: the layout follows the canvas size, because later versions add box art, themes and a high-definition UI. The owner also decided on 2026-11-24: orientation 90 and 270 get the portrait menu, and 180 keeps the landscape menu, turned; a flat panel mounted in portrait gets the portrait menu, scaled up sharp; the quick menu over a horizontal game on a turned screen is the portrait menu, with the small game behind it; a text that does not fit a line of the portrait menu wraps, and gets a shorter wording only where a wrap looks bad. Run rule 20 of `CLAUDE.md` (product questions first) comes from the owner's request of the same day. Picture mode (task N08): the option "Fill" is renamed "Fit". Fit shows the whole picture, as large as the screen allows, at its right shape, never stretched and never cut: a vertical game on a horizontal screen fills the height, a horizontal game on a turned screen fills the width, and a 256-line game on NTSC shows all its lines in 240. An uneven line scale exists only in Fit and is always smoothed and progressive; a whole-step option never gets one. Auto stays the default and keeps 240p with the 8-line crop on NTSC. Texts: help "The whole picture, as large as the screen allows. The picture can be soft."; notice "Fit picture: Auto has no picture for this game here." TATE settings (2026-11-25): the row "Screen orientation" names each value with the word and the degrees: "Yoko (0)", "Tate left (90)", "Yoko flipped (180)", "Tate right (270)". The row "Game orientation" has Auto, 0, 90, 180 and 270; Auto follows the screen, so each game shows upright to the viewer: a vertical game fills a turned screen and a horizontal game shows across it, small. A change of the screen orientation has no keep prompt, because the menu stays readable and usable in every orientation. A horizontal game on a turned screen gives the notice "This game is horizontal. It shows small on a turned screen." in the quick menu. The menu takes the portrait layout at once, with no restart. Milestone 0.2 (2026-11-25, wave 16 of the board): more systems through libretro cores only, no standalone emulator, up to the PlayStation 2 era in the end. Release 0.2 has GL and GLES cores, with the PlayStation and Dreamcast with Naomi as the first systems; Saturn and the others come later. Vulkan cores are for 0.3. Release 0.2 also has save states, images for the Raspberry Pi 4 and 5, the picture adjustment for a CRT (position and size) and the filter against interlace flicker.

### OP-119: Disc games, BIOS files and memory cards.

- Raised by: task S04 (2026-11-26)
- Status: decided
- Default: the answers below, written in full in the spec of task S04.
- Where: the spec of S04 in `docs/spec/`, `crates/neptron-library`, `crates/neptron-session`
- How to change: a new answer of the owner in the spec.
- Decision: Owner, 2026-11-27: (1) the disc formats of 0.2 are CHD, cue with its bin files, and m3u lists; (2) a cue shows as one entry and its bin files are hidden; (3) a game of several discs is one entry, from an m3u file or, with none, from the files that NEPTRON groups by "(Disc N)" in the name; (4) the quick menu has a row "Disc" to change the disc; (5) BIOS files go in the one `bios` folder of the share, and NEPTRON also finds one in a subfolder; (6) a BIOS is checked by its content, not by its name; (7) with a missing or wrong BIOS the game does not start, with a notice that names the file and the folder, and a replacement inside a core is used only where S10 or S11 finds it good; (8) a page Settings > Machine > "BIOS files" shows each system, found or missing, with the file wanted; (9) one memory card for each game, made automatically, kept and backed up as save RAM; (10) the cards live with the other saves and move with them in task C19; (11) a PAL game is a 50 Hz source for the picture policy, with the BIOS of its region if present and any region otherwise.
- Also decided, Owner, 2026-11-27: the notice of the watchdog of S02 is "The game stopped: it did not answer for 15 seconds."

### OP-121: The task board is by release.

- Raised by: the owner (2026-11-27)
- Status: decided
- Default: run rule 22 of `CLAUDE.md` and the header of `docs/taskboard.toml`.
- Where: `docs/taskboard.toml`, `CLAUDE.md`
- How to change: a new answer of the owner; the rule and the header change in one commit.
- Decision: Owner, 2026-11-27: the board groups tasks by release, not by the wave they were built in. Each task has a `release`; a released version holds no open task; only the open tasks of the current release have a priority; a viewer draws an icon from that number. At this change the open tasks of 0.1 and of "after 0.1" moved: the bench sessions (M13, with P09 folded into it), the saves on the share (C19), the display guard follow-ups (N04) and the tidy-up (N10) to 0.2; N03, N05, N06, N07 and M09 to `later`. A new task gets the id `T` and three digits from `T101`. The orchestrator's choice, to confirm: no existing id is renamed, because the ids are in commits, specs and open points.

### OP-123: Picture position and width on a CRT (task S08).

- Raised by: the questions before task S08 (2026-11-30)
- Status: decided
- Where: `crates/neptron-modeline`, `crates/neptron-video`, `crates/neptron-settings`, `apps/neptron`, the spec of S08 in `docs/spec`
- Decision: Owner, 2026-11-30: (1) the three levels add: the picture gets the sum of the global value (the monitor), the system value and the game value; (2) two places with the same controls: Settings > Display > "Picture position" on a grid pattern with a border for the global level, and "Picture position" in the quick menu on the live game picture for "this game" or "this system"; (3) the D-pad moves the picture, the shoulder buttons make it narrower or wider, Accept stores, Back restores, and "Reset" sets the level to zero; the screen shows plain numbers ("H +3  V -1  Width +2"); (4) the vertical step is one line, the horizontal step and the width step are fixed steps of time of about 0.5 % of the width, so a step looks the same in each game width; (5) each press applies at once; at the limit of the monitor profile the control stops with "Limit of this monitor"; no "Keep this picture?" prompt; (6) each CRT profile (15, 25 and 31 kHz) gets position and width, a composite TV gets position only, and on a flat panel the row is disabled with a short reason; (7) the global value applies to each mode on that monitor, the menu included; the system and game values apply only to their picture; (8) the global value is stored for each monitor profile, the system and game values with the other system and game settings. The width changes the timing of the line and never scales the picture. There is no vertical size. As built in S08: Reset is the X button; the game stays paused under the screen; on a TV one step is 4 samples or 1 line of placement; a value of these keys in `global.toml` is ignored, because the global value belongs to a monitor profile.

### OP-125: The pad model for 3D systems (task S03).

- Raised by: the design step of task S03 (2026-11-30), `docs/spec/pad-model.md`
- Status: decided
- Decision: Owner, 2026-11-30: (1) the left stick acts as the D-pad in the menus and in each game of a system that has no stick; (2) on PlayStation the pad is a DualShock by default, which starts in digital mode as the real pad does, with a setting for each system and each game to choose "DualShock" or "Digital pad"; (3) on Dreamcast a pad with no L2 and R2 uses L and R as the triggers at full travel; (4) the guided mapping keeps its 20 steps, and a hold of 5 seconds skips the controls that remain; (5) the quick menu stays on Select and Start; (6) one fixed dead zone and no setting.
- As built in S03 (ADR 0024): the Controller row shows in the quick menu of each game and is disabled with "Not for this system" where the core has no analog pad; the choice applies from the next start of the game; the keys `pad_device`, `stick` and `shoulder_triggers` are in the file of the core in `data/cores`; the dead zone is for each axis, not a circle.

### OP-126: Core options (task S05).

- Raised by: the design step of task S05 (2026-11-30), `docs/spec/core-options.md`
- Status: decided
- Decision: Owner, 2026-11-30: (1) a short page "Game options" that NEPTRON curates, in the quick menu in a game and under each system in Settings; (2) a user value has the game level and the system level; (3) no page with every option of a core in release 0.2; (4) an option that needs a restart asks "Restart the game now?" with "Restart" and "Later", and the save RAM is written before the restart; (5) an option that NEPTRON owns is hidden; (6) the first list: PlayStation "Dithering", "Steady 3D" (PC only, off by default because the real console does not do it) and "Console logo at start"; Dreamcast "Game language"; Neo Geo "BIOS". The data of each core arrives with its system task (S10, S11); S05 builds the mechanism.
- As built in S05 (ADR 0025): the host answers the core options API of version 2; the real cores (NES, SNES, Mega Drive, FBNeo) give the same picture, sound and save RAM as before in `cargo xtask core-trace`, and their stored traces now list the switches for advanced settings. OP-022 is closed by this task: a `[core.<id>]` table in a settings file now holds real user values at the game and system levels. A task that changes the host of the cores runs `cargo xtask core-trace` before its merge.

### OP-127: PlayStation (task S10).

- Raised by: the questions before task S10 (2026-12-01)
- Status: decided
- Decision: Owner, 2026-12-01: (1) the system shows as "PlayStation", its roms folder is `psx`, and the folders `ps1` and `playstation` are other names for it; (2) no crop: NEPTRON shows the full frame as the console sends it on a CRT, a TV and a panel, and owns and hides the crop options of the cores; (3) each enhancement is off and hidden (widescreen, texture filter, the enhanced resolution of the Pi core, CPU overclock), except the internal resolution by rule on a panel on the PC and the user option "Steady 3D", off by default; (4) "Dithering" and "Console logo at start" are on by default, as the console; (5) the disc runs at its real speed by default, with a user option "Fast disc loading" (Off, On) for each system and game; (6) two pads in release 0.2: no multitap, no light gun, no mouse (task T107, release `later`); (7) a PAL game runs at 50 Hz in its own mode on a CRT and a TV, with no option to force 60 Hz; (8) PlayStation shows on the Pi 3 with PCSX ReARMed in software at 1x, the bench decides whether it stays, and no frame skip is added without the owner; (9) a standard memory card file that the user copies into the saves folder with the name of the game is used; no card shared by games in release 0.2.
- As built in S10: PCSX ReARMed `921faa09` and Beetle PSX HW `b76bfc5f`, both GPL-2.0-or-later with no part of an unclear licence; 15 BIOS versions are accepted by content (6 Japan, 4 USA, 5 Europe) and the BIOS files page shows one row for each region; the PC core never uses its built-in BIOS; shown options: "Dithering" (On), "Console logo at start" (On), "Fast disc loading" (Off), "Steady 3D" (Off, PC only). Checked by hand, 2026-12-01, in the QEMU guest with the owner's own BIOS and game, read from outside the repository and removed after: the BIOS is found by content, the game starts and reaches its intro, the mode in the game equals the stored simulator case in its totals (1280 of 1714, 240 of 262, 59.817 Hz against 59.826 Hz), and the console logo shows. That run found a fault of the host: the launch options reached a core after `retro_init`, so a core that reads an option there used its own default; the host now gives them before. Not built: the release images of the PC and the Pi 3 (task M13).

### OP-128: PAL PlayStation games: the speed, the frame and two texts.

- Raised by: task S10 (2026-12-01)
- Status: decided and built (task T108)
- Default: the behaviour of `main` stays, and the screen gate stores three accepted values that name this point.
- What is known: (1) a PAL PlayStation game runs at 49.76 Hz; on a PAL TV the field rate of the fixed mode is 50.08 Hz, so the game runs 0.64 % fast, and on the PAL RGB preset at 50.00 Hz it runs 0.48 % fast; these values are for Beetle PSX HW on the PC (49.761 Hz); PCSX ReARMed on a Pi reports 49.747 Hz, so a PAL game runs 0.67 % fast on a PAL TV there (measured in T105); the speed alert shows; (2) the 288 lines of the PC core on a PAL TV read 8.5 % wide; (3) the two cores cannot give the same frame: Beetle PSX HW with `static` cuts the black border of 15 pixels at each side (320x240, 320x288), and with `disabled` it sends the whole raster (350 wide) and loses the wide mode and the console's width on a CRT; PCSX ReARMed with `auto` sends 320x240 and 320x256 and drops the PAL lines 257 to 288; (4) the notice of a GPU with no interlace says "This PC" on each machine (`apps/neptron/src/shell/picture.rs`); (5) the BIOS files page cannot say how many versions a region accepts, because a row of a page has no help line.
- The simulator: a mode of the 625-line family now gets the 288-line window of its standard on a 15 kHz tube. The assumption is a monitor that shows both standards at their own height; a monitor with one fixed height shows a 50 Hz picture taller (a bench line).
- Decision: Owner, 2026-12-01: (1) on a screen with a fixed field rate (a PAL TV, the PAL RGB preset) a PAL game runs at the rate of the screen, 0.5 to 0.6 % fast, with no repeated frame; (2) the speed notice does not show for a difference below 1 %; (3) the PC core sends the nominal picture of the console, 320 pixels, without the strip of 15 pixels at each side; the 256 PAL lines of the Pi core are accepted for release 0.2, with a bench line and a note in the known limits of the system; (4) the notice says "This machine" on each machine; (5) the BIOS files page gets a help line for the selected row, for example "5 versions of this BIOS work." The frame of 288 lines that reads 8.5 % wide on a PAL TV is a fault and is repaired in task T108: one line of the frame on one line of the TV, the width from the clock of the console.
- As built in T108: the frame of 288 lines on a PAL TV reads 1.5 % narrow, the value of each PAL composite case (whole samples for each game pixel on the 13.5 MHz clock, accepted in OP-122); the cause of the 8.5 % was the TV width rule, which took the larger of the console's width and the 4:3 width of the lines for a frame above 240 lines. The limit of the speed notice is `SPEED_ALERT_MIN_PPM`, 1 %. Defaults of the implementer: on a flat panel and in the `speed` picture mode the limit stays at 0.5 %, the range of the audio rate control; on the PAL RGB preset the status page still shows the two rates, with no notice.

### OP-130: Two NEPTRON machines on one network (task T110).

- Raised by: the owner (2026-12-01)
- Status: decided and built (task T110)
- Question: each machine shows with the same name on the network, so the names of the share collide. What name does a machine get with no setup, and how does the user change it?
- What the research found (`target/orchestrator/t110-research.md`): each name is one fixed string of the build (the host name, the name for the router, `neptron.local`, the name `NEPTRON` of the share); a second machine is renamed only by mDNS and only in memory; no service answers the discovery of Windows 10 and 11, so Windows does not list a machine; a new write of the image clears the state partition.
- Decision: Owner, 2026-12-01: (1) the default name has a short suffix, for example `neptron-7f3a`, and never changes by itself; (2) the suffix is a short hash of the serial number of the Pi, or of the address of the wired network port of a PC, so it is the same after a new write of the image; a random value is the last resort; (3) a row "Name" under Settings > Network with a pick list (automatic, `neptron`, a few room words such as `neptron-living`), and a key in the settings file for any other name; a bad name is ignored with a notice; a free keyboard comes with the UI rework; (4) a machine with the old name takes the new name at its first boot of the new image, with a notice one time (the owner has no preference; this is the default of the orchestrator); (5) two machines with the same name give a notice on the screen and in the Network panel; (6) lower case, at most 14 characters, letters, digits and the hyphen; (7) the machine shows in the Network view of Windows: the image gets the service for that discovery, after a licence check.
- As built in T110 (`docs/spec/machine-name.md`): the name is `neptron-` and 4 hex characters of a hash of, in this order, the serial number of the Pi, the address of the first wired port, the DMI UUID of the PC (a placeholder value is refused), a random value; it is stored on the state partition and made again from the same hardware after a new write of the image. One name goes to the host name, the DHCP client, mDNS, the share and the Windows discovery. A change takes effect at the next start. Only a collision on mDNS is detected. The service for the Windows discovery is `wsdd2` at commit `b676d8ac` from a fork, because its first repository is gone: GPL-3.0-or-later by its file headers, three C files, no maintainer. The owner can ask for its removal. The network share check passes (13 of 13 boots). Not checked: two real machines and real clients (bench lines).

### OP-131: Save states (task S06).

- Raised by: the questions before task S06 (2026-12-02)
- Status: decided
- Decision: Owner, 2026-12-02: (1) 10 slots for each game, each with a small picture of that moment; the date and time show only when the clock of the machine is known, else the order, newest first; (2) two rows in the quick menu, "Save state" and "Load state", each opens the slot list; (3) no hotkeys in release 0.2; (4) a save onto a used slot asks "Replace this state?"; a load asks nothing, NEPTRON keeps the moment before the load as a hidden state, and the menu then offers "Undo load"; (5) a setting "Resume on start" (Off, On), off by default, for each system and game: with On, "Quit game" saves a state and the next start continues from it; a start that fails from that state starts the game as usual and says so; (6) a state load never replaces the save file on the disk with no trace: the newer save stays as the backup copy, with the notice "Loading a state can replace in-game saves. The save from before is kept as a backup." one time; (7) a state that cannot load is kept, never deleted, with the notice "This state is from another version and cannot load."; (8) where a game or a core cannot make a state, the two rows are disabled with a short reason; (9) a state of a PlayStation game with more than one disc holds its disc, and a load puts that disc back; (10) the files are beside the save RAM, one folder for each game, compressed, with a notice when the space is low; they move to the share partition with the saves in task C19; (11) arcade games follow the same rules.
- The test plan, which the owner asked for (he expects many users of this function): the round trip on the test core with equal picture and sound hashes after a load; the same round trip on each real core in the guest as a permanent check; a load after a restart of NEPTRON; a stop of the write at each step (temp file, sync, rename) with the older state still good; bad files (cut off, random bytes, another game, another core version, a wrong size) with no crash and no hang; a full disk; each menu path through the app rig; a long random sequence of save, load, undo and frames against a model; the owner's own games in the guest by hand; bench lines for the time to save and load on the Pi 3 and for no click in the sound.

**As built (S06, merged).** The spec is `docs/spec/save-states.md`.

- **The start rule after a load, by owner decision.** No core is patched. After every load (also "Undo load" and "Resume on start") the first frame of the core is not shown, and the sound is silent for 6 frames and then ramps up in 20 ms. The rule is the same for every core.
- **What each real core does after a load**, declared in its file in `data/cores` (`states_after_load`) and checked by `cargo xtask core-trace` in both directions: a core that is worse or better than its declaration fails. Now (2026-12-04): T120 removed the table; `cargo xtask core-trace` checks every core against the one rule of the session.
  - FCEUmm, Snes9x, PCSX ReARMed: exact.
  - FinalBurn Neo: no picture on the first frame in a new process.
  - Beetle PSX HW: the first picture of an interlaced game has the lines of the other field stale.
  - Genesis Plus GX: a click in the first 6 frames (peak 2.35 % of full scale), then the same sound at another phase of its resampler (`sound = "phase"`). The stream after a load is stored and compared exactly. The owner accepted this.
- **Defaults taken.** A state of another core version is refused. The save RAM notice shows once per session. The clock counts as known from 2026-01-01, and dates are UTC. The undo state is in memory only. A load closes the menu; a save stays on the page. A load is allowed while the disc tray is open. "Resume on start" has no row of its own on the Systems page; the keep prompt moves it to the system level. To change one of them: the spec section of that rule.
- **Not verified.** The GL renderer of Beetle PSX HW on a real PC with a state, and every timing, click and power cut on real hardware: `docs/hardware-checklist.md`.

### OP-132: The saves on the share (task C19).

- Raised by: the owner's answers (2026-12-02)
- Status: decided and built (task C19)
- Default: the six answers below.
- Where: `crates/neptron-session`, `apps/neptron`, `os/`, `docs/spec`
- How to change: the spec of C19.
- Decision: Owner, 2026-12-02, yes to all six.
  1. **What moves.** The in-game saves, their backups and the save states with their pictures, in one tree `saves/<system>/...` on the share, beside `roms` and `bios`.
  2. **Saves inside the machine.** They move once, at the first start with the new version: copy, compare, then remove the old file. One notice: "Saves moved to the share." Nothing is overwritten: when a file of the same name is on the share, that one stays and the old one is kept beside it as a backup.
  3. **The share is missing or read-only.** The game still starts. The saves go to the internal folder, with the notice "Saves are kept inside the machine until the share works." At the next start with a share that works, they move by the rule of point 2.
  4. **A power cut.** The write stays as it is (temp file, sync, rename, one backup). One more guard: a last good copy of each in-game save on the internal partition, which has a journal. States get no second copy: a damaged state is refused by its checksum.
  5. **A save changed from a computer during play.** The running game wins. A changed file is read at the next start of the game.
  6. **Saves of other systems.** The file names of the cores stay, so a save of RetroArch or Recalbox can work when it is put in the folder. The design step checks each core before the documents promise it.
- NEPTRON still never writes into `roms` or `bios`.

**As built (C19, merged).** The spec is `docs/spec/saves-on-share.md`. The owner answered three more cases on 2026-12-02, yes to all:

- **A write that was cut.** Before each write of an in-game save to the share, NEPTRON records on the internal partition that the write is in progress, and clears the record after the write has ended whole. The last good copy inside is updated only after a clean write. A record that is still set at the start of the game means the write was cut: the game uses the last good copy, the suspect file is kept beside it, and the notice is "The last save was not written whole. The save from before is used." No rule by size, date or a guess of the content.
- **The share file is gone.** With no record set, somebody removed it: the game starts with no save, and the copy inside is kept.
- **The newer save wins when the share file is proven unchanged.** After saves were kept inside, the newer internal save moves to the share when the share file is byte for byte the one NEPTRON last wrote; the older file becomes the backup. A changed file, or one with no record, stays, by point 2.
- Default taken: when the record cannot be written, the save goes inside.
- Not verified: a real stick, a real power cut during a save, a stick that ignores the cache flush (`docs/hardware-checklist.md`). The exFAT facts come from the kernel source, not from a test.

### OP-133: The display guard follow-ups (task N04), and the boards of S09.

- Raised by: the owner's answers (2026-12-03)
- Status: decided and built (tasks N04, S09 and T117; point 3 is ADR 0027)
- Default: the answers below.
- Where: `docs/spec/display-guard.md`, `apps/neptron`, `crates/neptron-launch`, `crates/neptron-safety`, `os/`
- How to change: the spec of the display guard; a new ADR for point 3.
- Decision: Owner, 2026-12-03.
  1. **Another monitor during a run.** NEPTRON reads the monitor again at once, as at a new start. A known or trusted monitor gets the settings. Any other monitor gets its safe picture, with the notice "Another display: safe picture in use." A game keeps running, with the picture for the new monitor.
  2. **The frontend hangs with the keep prompt open.** The launcher sees no heartbeat past the deadline and starts the frontend again on the old picture, with the notice "Display change undone: NEPTRON did not answer." It does not count as a failed boot.
  3. **The last resort for a named 25 or 31 kHz preset with no usable EDID.** Research first: a design step collects the facts on a fixed-frequency chassis that gets a lower line rate, and writes the ADR with the options. No product code for this point before the owner answers. Owner, 2026-12-03, after the research of ADR 0027, yes to all five: (a) for a named preset with no range under 19 kHz and no usable EDID, the fallback is no signal with the recovery tone, not 15 kHz, because a lower line rate can overload the line stage of a fixed-frequency chassis; (b) the boot prompt for the preset opens at every boot in that state, also in safe mode; (c) the blind recovery there opens the prompt of the preset again, 15 s, then no signal; (d) the rule holds for the PC presets and the arcade presets; (e) the documents tell the owner of a fixed-frequency monitor to name the preset.
  4. **The sync polarity** of a CRT mode is checked against the profile. This is internal: the orchestrator's choice.
  5. **S09.** The images of the Raspberry Pi 4 and 5 are built together. The owner has a Pi 4. Composite and HDMI both need a complete setup. The GPIO boards for RGB are not in the images today; they are task T117 of release 0.2.

### OP-146: No check of a Naomi BIOS before launch.

- Raised by: the design of S11 (2026-12-09)
- Status: decided
- Question: does NEPTRON check that the BIOS set of a Naomi game is present before launch?
- Decision (the owner, 2026-12-11, T143): yes. A game whose BIOS archive is in no place that the core reads does not start, and a notice names the file. The check is never stricter than the core: a game archive or a parent archive that holds a ROM of the BIOS set passes, and so does an archive that the check cannot read.
- Where: sections 1.1 and 4 of `docs/spec/naomi-bios.md`.
- How to change: the rule is `bios::board_verdict` in `neptron-library`.

### OP-162: The NTSC and PAL screen types on a GPIO board.

- Raised by: the clock package of T117 (2026-12-14)
- Status: decided by the owner on 2026-12-15: no. The screen types `ntsc` and `pal` stay grey on a GPIO board.
- Question: the one-rate screen types `ntsc` and `pal` have no mode on the exact clocks of a Pi 3 or 4, so the Screen type row shows them grey with "Not possible on this video output". Does a board get a TV screen type made for these clocks?
- Default: no. The player takes `Generic 15 kHz`.
- Where: section 5.11 of `docs/spec/rgb-boards.md` (Q5), `apps/neptron/src/pages.rs`.
- How to change: add a preset whose line rate range holds a mode of each clock list.
