# NEPTRON

> [!WARNING]
> **Early development.** NEPTRON works and you can use it, but it is not complete. Settings, file formats and behaviour can change between versions. The first release for the public is 1.0.

NEPTRON is an open-source retro-gaming OS for CRT monitors, TVs and flat panels. It starts from a USB drive or an SD card on a PC or a Raspberry Pi, and it shows each game in its native resolution and at its true refresh rate.

![The list of systems and the test pattern](docs/images/screens.png)

![NEPTRON on a Samsung SyncMaster 750s, and the scan lines of its picture from close up](docs/images/crt.jpg)

*A photo of NEPTRON on a Samsung SyncMaster 750s at 240p and 120 Hz. NEPTRON ships no games, no ROMs and no BIOS files: you use your own. The game on the screen is Street Fighter III: 3rd Strike, © Capcom, shown only to demonstrate the picture. NEPTRON is not affiliated with Capcom and is not endorsed by it.*


## Features

- **The right signal for each game.** NEPTRON calculates a video mode for each game from the monitor profile: 15 kHz, 25 kHz and 31 kHz CRTs, PAL and NTSC TVs on composite, and flat panels with integer scaling.
- **240p on a PC monitor.** A 31 kHz monitor that reaches 120 Hz shows a game at 240p with a doubled refresh rate. A scan line effect at 480p is the alternative.
- **Safe for the monitor.** No video mode reaches the hardware unless it is inside the limits of the monitor profile. A new picture asks "Keep this picture?" and goes back if there is no answer.
- **Vertical games.** The picture turns for a turned screen, and a vertical game fills it.
- **A menu for a CRT.** A 320x240 interface that is sharp at 15 kHz, with every setting reachable from a controller.
- **Games over the network.** The machine shares a folder (SMB). Copy games and BIOS files to it from another computer.
- **Save states.** Ten slots for each game, and a game can continue where you left it. A picture test with a grid and a position setting. Controller mapping for unknown pads and arcade sticks.

## Systems

Arcade (FinalBurn Neo), Neo Geo, NES, Super Nintendo, Mega Drive, PlayStation, Dreamcast, Naomi and Atomiswave. NEPTRON contains no game and no BIOS file.

## How it is built

NEPTRON is one Rust monorepo and a Buildroot image. A single Rust process hosts the libretro cores, owns the display through DRM/KMS and draws its own interface. Switchres calculates the modelines.

## Status

Release 0.1.1 is the first version, an early milestone: its images for a 64-bit PC and for the Raspberry Pi 3 are on the releases page, with the notes in `docs/release-notes/0.1.1.md`. Release 0.2 is in work.

## Hardware

NEPTRON is tested on Intel graphics (PC) and on the Raspberry Pi 3. AMD and other graphics cards are not tested and can show no picture: the PC image holds no firmware file, and the AMD driver needs its firmware. `docs/hardware-checklist.md` lists the checks on real hardware and the checks that still need hardware.

## Safety

NEPTRON checks every video mode that it sets against the limits of the monitor profile (`docs/safety.md`). It cannot control what the computer shows before NEPTRON starts:

- **PC.** From power-on until the NEPTRON menu appears, the firmware of the PC (BIOS or UEFI) and the boot loader drive the output in their own mode, at 31 kHz or more. That lasts many seconds; the time on a real PC is not measured. NEPTRON does not blank the output in that time. A monitor that takes 15 kHz only (an arcade monitor, or a TV on a VGA-to-SCART cable) gets a signal out of its range for all of that time. Switch such a monitor on, or connect it, only after the NEPTRON menu appears, or connect it through an adapter that blocks a signal above 15 kHz (a sync-protecting adapter), unless you know that the output of your PC at power-on is safe for it.
- **Raspberry Pi.** The composite output carries a TV standard (NTSC or PAL) from the start, which a TV takes.
- **The first boot of NEPTRON.** An analog output with no Screen type set and no usable EDID from the monitor gets no signal: NEPTRON does not guess the line rate of an unknown tube. Set `monitor` in `neptron.toml` on the boot partition before the first boot (`os/README.md`).

## Build and verify

You need `rustup`, `cargo-nextest` and `cargo-deny`. The toolchain is pinned in `rust-toolchain.toml`.

```sh
cargo xtask verify --tier 1
```

This runs formatting, clippy, the dependency rules, the licence check and all tests. It writes `target/verify/report.json`. Run `cargo xtask help` for the other commands.

## Continuous integration

GitHub Actions runs the same `cargo xtask verify` on Linux and macOS. It builds three OS images on `main`, every night, and for a pull request that changes the OS or the device crates: the PC image and the aarch64 test image, which it boots in QEMU for the tier 3 checks, and the Raspberry Pi image, whose SD card layout it checks. Make the check `ci-ok` required. The PC image that CI uploads applies the 15 kHz kernel patch set, which is GPL-2.0-only (ADR 0018); CI uploads the sources archive of each image beside it. A version tag makes a draft GitHub Release with the checked images and their sources archives. [docs/ci.md](docs/ci.md) describes the jobs, the caches, the times and the artifacts.

## Repository layout

- `crates/`: libraries (types, safety validator, modeline solver, backends, UI, session).
- `apps/`: binaries (`neptron`, `neptron-launch`, `neptronctl`, `neptron-update`).
- `tools/`: standalone hardware tools.
- `data/`: monitor presets, cores, systems, input mappings, skins and hardware data.
- `os/`: the Buildroot tree of the OS images ([os/README.md](os/README.md)).
- `vendor/`: vendored third-party source (Switchres).
- `xtask/`: build, verification and worktree automation ([xtask/README.md](xtask/README.md)).
- `docs/`: the product, the architecture, monitor safety, testing, the specs, the flows, the ADRs and the task board.

## Documents

Start at [docs/README.md](docs/README.md).

## Licence

The NEPTRON source is licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option. These parts are the exceptions, and each holds its licence text:

- `vendor/switchres` (Switchres) and `data/monitors` (monitor presets derived from Switchres): GPL-2.0-or-later.
- `crates/neptron-ui/assets/fonts/spleen` (the Spleen font) and the glyph table generated from it, `crates/neptron-ui/src/font/spleen_6x12.rs`: BSD-2-Clause (ADR 0004).
- `tests/roms`: the NES test ROM `240pee.nes`, GPL-2.0-or-later. `tests/roms/README.md` names its source. No image contains it.
- `tools/kms-spike`: `(MIT OR Apache-2.0) AND GPL-2.0-or-later`.
- `os/board/rpi/patches/linux` (the patch of the Raspberry Pi kernel) and `os/board/rpi/overlays` (the device tree overlay for the pins of an RGB board): GPL-2.0-only, the licence of the Linux kernel that they change or build on. The text of the GNU General Public License, version 2, is in `data/monitors/LICENSE`.

The `neptron` and `neptronctl` binaries link Switchres, so they are distributed under GPL-3.0-or-later ([LICENSE-GPL-3.0](LICENSE-GPL-3.0), ADR 0002). `neptron-launch` links no Switchres code and stays `MIT OR Apache-2.0`.

An OS image is an aggregate of programs under different licences: the Linux kernel (GPL-2.0-only), GRUB (GPL-3.0-or-later, PC), BusyBox, the NEPTRON programs, the cores and others. Each program keeps its own licence. FinalBurn Neo, Snes9x and Genesis Plus GX may not be sold or used commercially under their own licences, so an image that contains them may not be sold. Every other program keeps the rights of its own licence; remove those three cores to redistribute the rest under its own terms (ADR 0019).

Where to find the licences of an image: `LICENCES.txt` on the boot partition (a FAT partition that any computer can read), with the folder `legal/` beside it (the licence manifest, the licence texts, and the notices of the Rust crates in `legal/neptron-rust/`). Inside the image the same files are in `/usr/share/licenses`. The head of `LICENCES.txt` names the NEPTRON commit of the image. NEPTRON has no About screen yet. The source code of each released image is its `-sources.tar` file on the same release page.
