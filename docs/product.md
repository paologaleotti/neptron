# What NEPTRON is

NEPTRON is an open-source retro-gaming OS, built with Buildroot and Rust. Its first job is to drive a CRT correctly: each game in its own resolution and at its own refresh rate. On a flat panel it keeps a mode that the panel lists and scales the game to it.

This page says what NEPTRON is, what it has today, and what is planned but has no task. `docs/taskboard.toml` holds the planned work that has a task. `docs/architecture.md` says how the parts fit, and `docs/safety.md` says how a monitor stays safe.

## Principles

- **CRT first.** A timing decision is judged on a 15 kHz tube first. Flat panels are a full second mode.
- **Never an unsafe signal.** No mode reaches the hardware before it passes the validator against the monitor profile.
- **An appliance, not a desktop.** The root is read-only, and the machine starts to the game list.
- **Everything from the couch.** This is the goal. Today the owner of a monitor with no usable EDID sets `[display] monitor` in `neptron.toml` before the first boot, and also `[video] output` for a VGA monitor with no EDID.
- **Small and deterministic.** Few programs run, so the cores get the CPU.
- **Plug and play.** A default must be right with no setting (OP-118).
- **Open and modular.** One crate for each concern, with checked dependency rules.

## What NEPTRON is not

- No standalone emulator. Every game runs in a libretro core, because a standalone emulator opens the display itself and goes around the safety path (OP-067). No Steam, no Kodi, no media playback.
- No online function: no netplay, no achievements, no cloud saves, no accounts. Two exceptions are planned: box art, only when the user asks, and the clock from network time.
- No bezel art for now.
- No ARM board other than the Raspberry Pi. No 32-bit machine (old PCs, the Pi 2, the first Zero).
- No rewind, no run-ahead and no cheats until after the public release.

## What is built

| Area | Today | Where it is described |
| --- | --- | --- |
| Machines | 64-bit PCs with BIOS or UEFI, tested on Intel graphics. Raspberry Pi 3 tested; the Pi 4 and 5 are in the image and not tested | `README.md`, `os/README.md`, `data/hardware/README.md` |
| Outputs | VGA and DVI-I, HDMI, DisplayPort, a DP-to-VGA converter, composite on a Pi, four RGB boards on the GPIO pins of a Pi | `docs/spec/video-output.md`, `docs/spec/rgb-boards.md`, `docs/spec/raspberry-pi.md` |
| Video | A mode for each game (ODREN), picture modes, 50 and 60 Hz, interlace, scanlines, the flicker filter, picture position and width, flat-panel scaling, internal resolution for 3D cores | flows 04 and 05, `docs/spec/video-policy-cases.md`, `docs/spec/picture-position.md`, `docs/spec/internal-resolution.md` |
| Turned screens | The menus and the games turn for a screen on its side. A vertical game shows upright on a horizontal screen | `docs/spec/tate.md` |
| Monitor safety | The validator, the hard rails, keep or revert, safe mode, blind recovery, no signal for an unknown tube | `docs/safety.md` |
| Systems | Arcade and Neo Geo (FinalBurn Neo), NES, SNES, Mega Drive, PlayStation, Dreamcast, Naomi, Atomiswave | `data/systems/README.md`, `data/cores/README.md` |
| Cores | Software and OpenGL cores, disc images, ROMs in `.zip`, a check of the BIOS files | `docs/spec/libretro-host.md`, `docs/spec/hw-render.md`, `docs/spec/disc-games.md` |
| Saves | Save RAM with a backup, ten state slots for each game, a resume state | `docs/spec/saves-on-share.md`, `docs/spec/save-states.md` |
| Menu | The list of systems, the game lists, the settings, the quick menu in a game, the screensaver | flow 07, `docs/spec/ui-layout.md` |
| Settings | A value for one game, one system or everything, over the default. A short page of core options for each core | `crates/neptron-settings/README.md`, `docs/spec/core-options.md` |
| Input | USB gamepads and arcade sticks, keyboards and keyboard encoders, mapping of an unknown pad, up to four players | `docs/spec/input-players.md`, `docs/spec/input-generic-pads.md`, `docs/spec/controls.md` |
| Network | DHCP on a wired port, one SMB share for ROMs, BIOS files and saves, a name for each machine | `docs/spec/network-share.md`, `docs/spec/machine-name.md` |
| Development | The control protocol, tests with no hardware, the screen simulator, the bench commands | `docs/testing.md`, flow 09, `xtask/README.md` |

## Decisions that shape the product

The owner made the first ones on 2026-11-10. Later decisions are in `docs/adr/`, in the specs, in `docs/open-points.md` and in `docs/archive/open-points.md`.

| Topic | Decision |
| --- | --- |
| Licence | The source is `MIT OR Apache-2.0`. `neptron` and `neptronctl` link Switchres, so these binaries are distributed under GPL-3.0-or-later (ADR 0002). `README.md` lists the exceptions |
| Non-commercial cores | Accepted: FinalBurn Neo, Snes9x, Genesis Plus GX (ADR 0014, ADR 0019). An image that holds them may not be sold. No image holds a BIOS file or a game |
| Kernel | Linux 6.18 LTS on a PC, with the 15 kHz patch set, and the Raspberry Pi tree `rpi-6.18.y` on a Pi. The move to the next LTS comes when the analog outputs of AMD cards need it |
| Safety limits | Generated from the Switchres presets that NEPTRON ships, not typed by hand (`docs/safety.md`) |
| Rendering | OpenGL ES on GBM buffers. A CPU reference renderer draws the same scene in the tests and in the desktop window |
| Saves | Save RAM takes the file names of RetroArch (`<game>.srm`). A save state has a format of its own and is not compatible with RetroArch |
| Languages | English, with one Latin pixel font (ADR 0004) |
| Releases | Versions 0.x are published and are pre-releases. The release for the public is 1.0 (OP-117) |
| Test bench | A PC with an i3-6100T and a Samsung SyncMaster 750s (a 31 kHz CRT that never gets 15 kHz), a Raspberry Pi 3 B on composite, a European 15 kHz SCART TV |

## Planned, no task

Each line is wanted and not built. No line has a task on the board; a line that names a task says which part the task holds. Before work starts, the line becomes a task (rule 22) and the owner answers its questions (rule 20).

### System

- **Install to an internal disk** from the USB stick, on a PC.
- **Updates with a way back.** Two root partitions (A and B) and signed bundles through RAUC. A new system stays only when the frontend reaches a confirmed picture; else the old one starts again. On a PC the GRUB backend of RAUC does this with a flag for one boot. RAUC had no backend for the Pi firmware on 2026-11-10, so a Pi needs a script around `autoboot.txt` and `tryboot`, tested on a Pi 3 first, with U-Boot as the fallback. Defaults: the owner holds one offline release key and CI signs development builds with another key; an update comes as a signed download or as a file on a USB stick. The tests: a good update boots and stays, a damaged one is refused, and a power cut or a bad new system ends in the old one. `apps/neptron-update` is the reserved place.
- **Boot files from the settings.** `grub.cfg` and `config.txt` are fixed files today. Only the video output of a Pi goes into a generated include (ADR 0032).
- **Wi-Fi** through `iwd` and its network files, with the keys `wifi_ssid` and `wifi_password` in `[network]` of `neptron.toml`. The password moves to the state partition at the first use and is blanked in the file.
- **Network setup, the language and the clock in the menu.** The clock is set from network time once at the start when a network is there, and by hand otherwise.
- **Bluetooth pads**, with a pairing page over BlueZ.
- **A first-boot wizard**: the output and the Screen type under keep or revert, the picture position, the controller, the network. For a TV it offers `arcade_15`, `generic_15`, `ntsc` and `pal` in this order. It says that the firmware sends 31 kHz before NEPTRON starts, and that the network services are for a home network only.
- **A diagnostics page** with the ignored keys of the settings files and their lines, the unknown ROM folders, and an export of the log with one button. The log then goes to a ring buffer in memory, not to the disk.
- **A settings reload** from the menu or from `neptronctl`. Today a hand edit counts at the next start of the frontend.
- **A reference file** in the settings folder: each key, its default and its allowed values.
- **SFTP.** SSH and the developer mode are task T109, off by default (OP-129).
- **More certain play.** The emulation thread on a CPU core of its own, a real-time priority for the sound thread, 1000 Hz polling of HID pads (`usbhid.jspoll=1`), a test with 512 MB of memory, and a record of the boot time and the memory for each CI run.
- **PC builds for `x86-64-v2`.** The image is generic x86-64 today.
- **More machines.** The Zero 2 W has files in the image and is no target yet.
- **A performance table** of each system on each board, measured by a command such as `neptronctl bench`.
- **A web page of the machine** for a phone: control and upload of ROMs.
- **Two screens**, a CRT and an LCD.
- **An About page** with the licences.
- **A user guide**, and a table of the hardware that users have tested.

### Video

- **The launcher blanks a 15 kHz output at power-on.** On a PC the firmware signal stays on the wire until the first mode of the frontend (OP-077, `docs/safety.md`).
- **Built-in shaders** in OpenGL ES 2: aperture grille, shadow mask, a CRT preset with light curvature and bloom, an LCD grid for handhelds, an analog filter that blends dither patterns, and scanlines for a scale that is not whole. Aim: full speed at 1080p on a Pi 4. Only scanlines and the flicker filter exist. The choice is for one game, one system or everything.
- **RetroArch slang presets** through librashader, on a PC first. A Pi 4 or 5 needs Vulkan or the OpenGL ES 3 path of librashader, which nobody has tested here. Never on a Pi 3 or a Zero 2 W. `crates/neptron-shader` is the reserved place.
- **Upscaling of 2D games** on a flat panel, with xBR or ScaleFX presets.
- **More for a flat panel**: variable refresh (OP-080), stretch, a scale that crops the overscan, square pixels, a forced 4:3, the choice of one listed mode.
- **A fixed picture mode** that the user picks (such as 1024x768) and in which the game is scaled.
- **Black frames** in place of a repeated frame at the doubled refresh rate.
- **Signal options**: composite sync with its polarity, full or limited RGB range, gain and gamma for each colour (OP-169), dithering for an 18-bit RGB board, the vertical size of the picture.
- **The first mode before the core starts**, from the system, the region of the ROM and recorded core traces. A core with a region option also gets the region that a forced 50 or 60 Hz needs.
- **More test pictures**: overscan, colour bars, a grey ramp, convergence, geometry, scrolling, a 50 and 60 Hz flash. The 240p Test Suite as an entry of the menu; it is GPL-2.0, so an image that holds it needs its source. Only the grid exists. Task T151 holds one interlace picture.
- **A preferred width strategy for each system**, named in its system file. Today NEPTRON decides from the GPU and the widths of the system.
- **Own monitor profiles** in a file such as `monitors/custom.toml`, inside the hard rails, with no editor at first (OP-066, OP-016).

### Games and cores

- **Fast-forward**, and a **reset** of the running game in the quick menu.
- **`.7z` ROMs**, and a `.zip` unpacked to a file for a core that needs a path.
- **More systems.** The board has MAME, Model 3 and the Vulkan cores (R01 to R04).
- **More of the libretro interface**: rumble, VFS, the frame-time callback, the audio buffer status, the software framebuffer, memory maps. Later: MIDI, netpacket, camera, location.

### Menu and library

- **Favourites and recent games.** The menu shows both rows; the app does not keep them, so the lists are empty.
- **A game page** with box art, the launch, the resume, the settings and the state slots of the game.
- **Sort, filter and search** in a game list; an arcade list by orientation and number of players.
- **An on-screen keyboard**, a grid widget, for a search and a Wi-Fi password.
- **Box art** on request, from the libretro thumbnails set, by file name, with no account and nothing in the background.
- **Import of `gamelist.xml`** from RetroPie, Batocera or Recalbox: names, favourites and pictures (OP-023).
- **More skins**, with a stable skin format and sharper art for a flat panel, and a folder `skins/` on the share. A folder `screenshots/` for pictures of games.

### Input

- **Light guns.** GunCon 2 and GunCon 3 with their kernel modules (both have no maintainer) or a driver of our own, and HID guns (Gun4IR, OpenFIRE, AimTrak, Blamcon). They need a calibration page for each mode family and a white flash at the trigger. GunCon 2 works only on a 15 kHz CRT. A Sinden gun needs a border on the screen and a closed driver; default: left out. Task T107 holds the light gun of the PlayStation core.
- **Steering wheels and pedals**: an axis with range, dead zone and sensitivity for each game, and rumble to the motor. libretro has no steering force feedback. Some wheels need kernel modules from outside (`new-lg4ff`, `hid-tmff2`, `hid-fanatecff`).
- **Mice, spinners and trackballs**, each device read alone, so two players can have two. Task T107 holds the PlayStation mouse.
- **A keyboard encoder for each player.** Today every keyboard plays as player 1.
- **Turbo buttons.**
- **GPIO and JAMMA joystick modules** on a Pi.

### Tools for development

- **`neptronctl` prints the mode of a game and tests one mode**, with no game running.
- **A fuzz test** of the parser of the monitor presets.
- **A sync probe**: a small board on HSYNC and VSYNC that measures the line rate, the field rate, the pulse widths and the polarity.
- **CI runners with real hardware**: the PC and a Pi, each with a sync probe, and an HDMI capture dongle for the panel path.
- **A fast QEMU loop** that puts new binaries on a cached image, and the control socket of a guest on the host.
- **Recorded events** of real guns, wheels and odd pads, played again through `uinput`.

## Risks

| Risk | What NEPTRON does |
| --- | --- |
| The firmware of a PC sends 31 kHz or more before NEPTRON starts, which a 15 kHz monitor must not get | `README.md` and `docs/safety.md` say it. A sync-protecting adapter blocks it. The GPIO pins of a Pi are expected to send no sync in that time, which is not measured (`docs/hardware-checklist.md`, C1) |
| Kernel patches from outside: the 15 kHz set and one Pi patch must follow each kernel | An LTS kernel, pinned commits, as few patches as possible |
| Licences of the cores: some are non-commercial | The licence is in the file of each core; an image can be built without them |
| Tests with no hardware do not show what a driver, a DAC or a tube does | `docs/hardware-checklist.md`, the video self-test, and the bench |
| DP-to-VGA converters differ. Some may refuse a low pixel clock or sync slowly | A fixed floor of 25 MHz for a converter. Task T154 reads its real limits |
| A core runs in the process of the frontend, so a crash of a core ends the frontend | The launcher starts it again; save RAM is written at least every 30 s; each game gets a new process |
| Switchres can give other modes in a new version or on another host | A pinned copy in `vendor/switchres`, goldens, and a validator that shares no code with it |
| GPUs need firmware files that are not open source | `LICENCES.txt` of each image. The PC image holds none |
