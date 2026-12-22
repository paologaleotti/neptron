# Testing

How NEPTRON proves its work with no monitor, and what only real hardware shows. `xtask/README.md` describes every command. `docs/ci.md` describes the CI.

## The tiers

The code and older documents call them the verification ladder.

`cargo xtask verify --tier N` runs tier N and every tier under it, writes `target/verify/report.json` and fails when a step fails.

| Tier | What runs | What it proves | Budget |
| --- | --- | --- | --- |
| T0 | Format, clippy with warnings denied, the dependency rules, the `unsafe` list, the task board, the licences. On Linux also a check of the code that only the images build | The code is clean and the crate borders hold | 1 min |
| T1 | T0, every unit, property and golden test, the doctests | All pure logic, with the whole mode calculation | 2 min |
| T2 | T1, the real frontend with a fake display, a scripted core and a simulated clock, and the UI crawler | The menu, a full game session, the mode decisions, the pacing and the sound logic | 5 min |
| T3 | The image in QEMU, each check with its own command | The kernel configuration, the start scripts, the real DRM path, the OpenGL ES renderer, the share, a cut of the power | none |
| T4 | Real cores with test ROMs: `cargo xtask core-trace` | The core host with real cores | none |
| T5 | Real machines: `docs/hardware-checklist.md`, `neptronctl selftest video` | The signal on the wire and the picture on the tube | none |

- T0 to T2 run on macOS and Linux. The budgets are in `xtask/src/verify.rs`. `verify` reports a run over its budget and does not fail (OP-004). T1 is over its budget today.
- The task names its tier. T3 is needed for a change to `neptron-kms`, the input or sound of a device, or a file under `os/`. A task never claims a T5 result (rule 10).
- One gate for one tree: `docs/orchestrator.md`.

T3 commands: `os boot-check`, `os app-check`, `os share-check`, `os selftest-check`, `kms-check`, `gles-compare`. One QEMU guest runs at a time.

## Why a green run means something

- **The same result each time.** A simulated clock drives the frames. No test sleeps, so a long session runs in seconds.
- **The same result on each host.** T0 to T2 use no graphics, sound or input of the computer. The CPU reference renderer draws the scene with integer rules, so the goldens are equal bit for bit on macOS and Linux.
- **The product draws the same scene.** On the machine the OpenGL ES renderer draws it. `gles-compare` holds both renderers together in QEMU, under Mesa software GL, with a small tolerance for filtered pixels.
- **Everything can be asked.** The control protocol gives the widget tree, the mode, the counters and the picture (flow 09, `crates/neptron-ipc/README.md`).

**Goldens.** A change of the picture changes a golden. Open the picture before you bless it (rule 21). `cargo xtask shot` draws one screen, `gallery` draws all of them on one sheet, and `golden` compares them.

**The UI crawler** walks every path of the menu with a D-pad and two buttons. It fails on a dead end, a cut text, a row outside the safe area, and a setting with no row.

**The screen simulator** (`cargo xtask screen`, `docs/spec/screen-simulator.md`) shows a mode as the glass of a tube or a panel shows it. It is the first gate of a picture change.

## The seven timing checks

A mode is numbers, and arithmetic says whether a monitor takes it. So most of the video engine needs no display. The code names these checks by number.

| # | Check | How | Tier |
| --- | --- | --- | --- |
| 1 | Modes stay the same | A golden list of 30 systems in 61 cases through Switchres (`crates/neptron-modeline/tests/golden/systems.toml`) | T1 |
| 2 | Nothing unsafe gets through | Random modes for every preset and several GPU entries: each one validates or is refused with a reason, and nothing panics (`crates/neptron-safety/tests/integration/property.rs`) | T1 |
| 3 | The policy follows its rules | One table row for each case: source, settings, monitor and GPU in, mode out (`policy_table.rs`) | T1 |
| 4 | Each GPU gets its own answer | The suite runs again for each entry of `data/hardware/matrix.toml` (`policy_golden.rs`) | T1 |
| 5 | Mode changes in a game | A scripted core changes size, rate and interlace. The list of mode changes equals a golden trace: no change for a new width under a fixed super width, a wait for a stable source, no sound during the change (`crates/neptron-video/tests/integration/check5.rs`) | T1 |
| 6 | Frame pacing and sound | Displays at 50.00, 59.94 and 60.10 Hz, with jitter and late flips: no dropped or repeated frame, the sound queue inside its limits, a pitch error under 0.5 %. The runs of 100,000 frames are ignored tests, run by hand; OP-063 gives the limit with late flips (`crates/neptron-session/tests/integration/timing.rs`, `crates/neptron-audio/tests`) | T1 |
| 7 | The real kernel path | `neptron-kms` on `vkms` in QEMU: each mode is read back field by field, the CRC of the frame is checked, and no mode is set before the first commit (`cargo xtask kms-check`) | T3 |

`core-trace` records what each real core reports about its picture. The traces are in `tests/traces`, and tests in T1 play them again with no core.

## The guest in QEMU

Two images boot in QEMU: the aarch64 test image and the PC image. The Pi image does not, because QEMU has no `vc4` display; the CI reads its card layout and its files. The guest has these stand-ins:

| Need | Stand-in | Limit |
| --- | --- | --- |
| A display | `vkms`, with a CRC for each frame and a writeback picture | It gives twice the vblank events for an interlaced mode (OP-030). It has one connector |
| Sound | `snd-dummy`, `snd-aloop` | No real clock of a sound card |
| Disks | virtio disks, which a check can cut or fill | |

QEMU runs on the host, and Buildroot runs in a container. A guest of the other processor type is emulated and slow, so its time results mean nothing. `os/README.md` and `docs/ci.md` say which check runs where.

## What only hardware shows

| Question | Why a test cannot answer | What helps |
| --- | --- | --- |
| Does the driver set the mode that NEPTRON asked for? | QEMU has no i915, vc4, RP1 or amdgpu | `neptronctl selftest video` shows each kind of mode, reads it back and writes a report. `neptronctl output` gives the clock that the kernel set on a Pi |
| Does the wire carry it? | It needs a measurement | A sync probe (not built, `docs/product.md`) |
| Is the picture stable and right? | It needs eyes | The checklist, and the grid of the menu |
| Does a flat panel show it? | It needs the real link | The checklist |
| Do real pads work? | They are devices | The checklist |
| Is it fast enough on a Pi? | The time of QEMU means nothing | The counters of the control protocol on the bench |
| The firmware picture, the shape of a tube | Outside the software | `docs/safety.md` |

A check that needs hardware is a line in `docs/hardware-checklist.md` with the label `needs-hardware` (rule 10). A fault that a real screen shows and the simulator did not becomes a case of the simulator (rule 21).
