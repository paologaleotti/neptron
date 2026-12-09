# neptron-launch

The launcher. It holds the DRM descriptor of every display card, starts the frontend, passes the cards in `NEPTRON_DRM_FD` and respawns the frontend with a backoff (ADR 0028).

## Must never depend on

- `neptron-ui`
- Any frontend logic

## Rules

- `unsafe` is forbidden: the crate root carries `#![forbid(unsafe_code)]`.
- No features.
- The exit codes 75, 69, 80 and 81, the names `NEPTRON_POWER` and `NEPTRON_POWER_FAILED`, and the values of the second are also in the frontend. A test of `xtask` holds them equal. The names `NEPTRON_HEARTBEAT`, `NEPTRON_HUNG` and `NEPTRON_PROMPT_HUNG`, the value `1` and the bytes `B`, `D`, `P` and `N` are also in the frontend (`neptron::heartbeat`).
- Dependencies: `neptron-kms` with default features for the DRM node check (no DRM code compiles), `rustix` (`process`) to clear close-on-exec and to forward a signal, `signal-hook` for the stop flag, `thiserror`.

## Usage

```text
neptron-launch [--device PATH | --no-device] [--power] -- PROGRAM [ARGS...]
```

- `--device PATH`: hold this DRM device only. The default is every display card: each card `cardN` that `/sys/class/drm` (`DRM_CLASS`) shows with at least one connector entry `cardN-<connector>`, opened from `/dev/dri` (`DRI_DIR`), in card order. A card with no connector, such as `v3d` on a Raspberry Pi 4 or 5, is not opened. A display card that does not open is left out, with a log line; the launcher stops only when cards have a connector and none opens. With no card that has a connector it does not stop (ADR 0032, which amends ADR 0028): the frontend gets `NEPTRON_DRM_FD` set and empty, a list of no cards, with a log line. Before each run of the frontend, the launcher lists the cards again and opens a card that came after its start (the RP1 card of a Pi 5 can bind late), with a log line.
- `--no-device`: hold no device. For the desktop window.
- `--power`: power control. The launcher carries out a reboot or a power-off that the frontend asks for, and gives the frontend `NEPTRON_POWER=1` (`POWER_ENV`), which enables `Reboot` and `Shut down`. `--power` with `--no-device` is a usage error, so a desktop run never turns off its computer.
- `PROGRAM [ARGS...]`: the frontend and its arguments.

The image starts it from BusyBox init: `neptron-launch --power -- /usr/bin/neptron --backend kms`.

## What it does

1. Opens each device for reading and writing. It refuses a path that is not a character device of the DRM major (226), and a descriptor number of 0, 1 or 2. It clears close-on-exec, so each child gets each descriptor under the same number.
2. Starts the frontend with `NEPTRON_DRM_FD` set to the cards: `card1:7,card2:8`, the card name and the descriptor for each card, the bare number for a device that `--device` names, or an empty value when no card has a connector. A missing variable (a tool started with no launcher) keeps its meaning: the frontend opens the device itself. `KmsDisplay::from_env_on` of `neptron-kms` takes them: the frontend drives the card of its chosen connector and turns every other card off before its first commit. The frontend and the launcher share one open file description for each card: DRM master, the framebuffers and the mode on the wire.
3. Waits for the frontend to end, then:

| Exit of the frontend | What the launcher does |
| --- | --- |
| Code 0 | Stops, with code 0 |
| Code 75 (`RELAUNCH_EXIT_CODE`, `EX_TEMPFAIL`) | Starts it again at once: a planned relaunch into a game or back to the game list |
| Code 69 (`NO_DISPLAY_EXIT_CODE`, `EX_UNAVAILABLE`) | No display answered. Starts it again after 1 s (`NO_DISPLAY_WAIT_NS`). It is no crash: the wait does not grow, the crash count stays, and it uses up no relaunch of the window |
| Code 80 (`REBOOT_EXIT_CODE`) or 81 (`POWER_OFF_EXIT_CODE`) | A clean end for a reboot or a power-off. No new run, no wait, no crash counted. With `--power` it runs `/sbin/reboot` or `/sbin/poweroff` once (see "Reboot and power-off"). Without `--power` it stops as after code 0 |
| Any other code, or a signal | A crash: starts it again after a wait |

- More than 10 relaunches in 10 s (`RELAUNCHES_MAX`, `RELAUNCH_WINDOW_NS`) is a loop: each further relaunch counts as a crash and waits.
- The wait after a crash is 250 ms and doubles with each crash in a row, up to 8 s (`BACKOFF_FIRST_NS`, `BACKOFF_MAX_NS`). A run of 30 s or more (`STABLE_RUN_NS`) ends the series.
- The launcher keeps each device open the whole time. The kernel removes the framebuffers, and some drivers switch the CRTC off, only when the last holder closes the descriptor. So the last validated mode stays on the wire across a crash, a relaunch and a restart (`docs/spec/kms.md`).
- SIGTERM or SIGINT stops the launcher: it forwards SIGTERM to the frontend once, waits for it, starts no new run and exits. A frontend still there 5 s after the SIGTERM (`STOP_WAIT_NS`) gets SIGKILL, with a log line, so no orphan frontend keeps DRM master. The launcher looks at its child and at the signal every 20 ms (`CHILD_POLL`). A signal ends a backoff wait at once.
- When no card has a connector (no display driver bound, or a GPIO board kept `vc4` from binding), the launcher starts the frontend with an empty `NEPTRON_DRM_FD`. The first run of a boot listens for the power-on recovery hold with no picture, then exits with code 69; each later run exits 69 at once. After each exit 69 the launcher waits 1 s, scans the cards again and starts the frontend again, for the whole boot. A card that binds late is passed at the next run.
- When cards have a connector and none opens, or the device that `--device` names does not open (for example the driver has not bound yet), the launcher logs one line, waits 2 s (`DEVICE_MISSING_WAIT_NS`; a stop signal ends the wait) and exits with code 1. Init starts it again.
- A frontend that cannot start stops the launcher with an error. Init restarts the launcher, which opens the device again.
- The watchdog of a hung game (`docs/spec/hw-render.md`, section 13a). The launcher binds a Unix datagram socket at `<temp dir>/neptron-launch-<pid>.heartbeat`, with mode 0600 (`SOCKET_MODE`), and gives each frontend its path in `NEPTRON_HEARTBEAT` (`HEARTBEAT_ENV`). The frontend sends `B` about once a second while the frames of a game advance, and `D` out of a game. At each look at its child the launcher reads them: `B` arms the watchdog, `D` disarms it, and each run starts disarmed. Armed with no `B` for 15 s (`HANG_WAIT_NS`), the launcher sends SIGKILL (no SIGTERM: the core holds the thread that reads the stop flag) and logs `neptron-launch: the game sent no heartbeat for 15000 ms; SIGKILL`. The run counts as a crash for the backoff, and the next start only gets `NEPTRON_HUNG=1` (`HUNG_ENV`), for its notice. With no socket (a bind that fails, with one log line) there is no watchdog. The launcher removes the socket file when it exits.
- The watch of a display change that waits for a Keep (`docs/spec/display-guard.md`, "A frontend that hangs with the dialog open"). On the same socket the frontend sends `P` and the time left until the deadline of the change (8 bytes, nanoseconds, little endian) while its frame loop advances, and `N` with no change that waits. A `P` sets the limit of the prompt watch to its arrival plus the time left plus 10 s (`PROMPT_GRACE_NS`): one long frame near the deadline (a slow state load) must not kill a healthy frontend; `N` disarms it. At the limit the launcher sends SIGKILL and logs `neptron-launch: the frontend sent no heartbeat 10000 ms after the deadline of its display change; SIGKILL`. The run counts as a crash for the backoff, and the next start only gets `NEPTRON_PROMPT_HUNG=1` (`PROMPT_HUNG_ENV`).

## Reboot and power-off

The launcher does not call the `reboot` system call. It runs the BusyBox command (`REBOOT_COMMAND` `/sbin/reboot`, `POWER_OFF_COMMAND` `/sbin/poweroff`) with no `-f`, which only signals init. Init then runs the shutdown entries of `inittab`: the stop script, `rcK` (the share server stops), `umount -a -r`, then the power-off or reboot. The stop script sends SIGTERM to the launcher, so the launcher waits for that stop, at most 30 s (`POWER_STOP_WAIT_NS`), with the device open and the last mode of the menus on the wire. On the stop it exits with code 0.

When the command does not start, fails, or no stop comes in 30 s, the launcher logs one line and starts the frontend again at once, with the same backoff. That start only gets `NEPTRON_POWER_FAILED=reboot` or `=power-off` (`POWER_FAILED_ENV`, `REBOOT_FAILED`, `POWER_OFF_FAILED`), and the frontend shows the Warning notice `The restart did not work.` or `The shut down did not work.`. Lines: `neptron-launch: the frontend asks for a power-off; /sbin/poweroff`, then `neptron-launch: init stops the launcher for a power-off`, or `neptron-launch: <error>; the frontend starts again and says so`.

A stop signal that comes before the end of the run, or before the command, wins: the launcher then runs no command.

## The power button

With `--power`, the launcher opens the input device whose `device/name` in `/sys/class/input/event*` is `pwr_button` (`power_button.rs`). Only a Raspberry Pi 5 has it: a `gpio-keys` device that sends `KEY_POWER`. With no such device, or one that does not open, it runs with no button, with a log line. It looks at the device at each look at its child, with a poll that does not wait, and no thread. A press stops the frontend as a stop signal does (SIGTERM, then SIGKILL after `STOP_WAIT_NS`), so the frontend writes the save RAM of the game at its end. Then the launcher powers off, as for code 81. A press while no frontend runs (in the wait of the backoff) stays in the device: before the next run starts, the launcher reads it, starts no run, and powers off. A stop signal from init wins over the button. A device that cannot be read is closed for the rest of the boot. The firmware starts the board at the next press.

## What it does not do

- It counts no failed boot and sets no safe mode. The guard of the frontend (`neptron-video`) does that, with its own record. The launcher counts crashes only for its backoff.
- It reads no input but the power button of a Pi 5 (see "The power button"). The frontend boots its guard before its first frame, and from that frame the hotkeys count the 5 s blind recovery hold, also for a combination held from power-on. The gap is the start time of the frontend, about one second.
- The frontend writes its guard record, with the start counted, before the first modeset and before every step that can fail for a reason other than the display. So a frontend that keeps failing after that write starts in safe mode at its third start. A start that fails before the write is not counted (the display does not open, or no safe monitor profile is installed); it sets no mode, and the launcher keeps the last mode on the wire while it restarts the frontend.
- A start with no connected display waits for one first (`neptron::display_wait`) and then exits with code 69, so a late monitor never makes a long backoff. The launcher logs the first such exit, then at most one line per minute (`NO_DISPLAY_LOG_INTERVAL_NS`), with the hint that a VGA CRT with no EDID needs a named output: on `auto` it never counts as a display.
- It sets no mode and makes no commit. Blanking an analog output before the first frontend commit (the safety model, "Shortening the 31 kHz window on x86") needs DRM code here and is not done in the MVP.

## Tests

- `backoff.rs`: the exit codes, the doubling wait and its limit, the reset after a stable run, the fixed wait and the log line after no display, a power request.
- `supervise.rs`: the loop with a fake frontend and a simulated clock: crashes, relaunches, a long run, a frontend that cannot start, power requests, a stop that wins. No test sleeps.
- `power.rs`: each command runs once and waits for the stop; a command that does not start or fails; no stop.
- `args.rs`: `--power` needs a device.
- `device.rs`: a regular file and `/dev/null` are refused, a missing device, close-on-exec cleared, no card with a connector gives an empty list that a later scan fills.
- `stopping.rs`: SIGTERM once, SIGKILL once after the wait, with simulated times.
- `watchdog.rs`: no beat never fires, a beat arms it and it fires once after the wait from the last beat, `D` disarms it, the socket takes the datagrams of a sender and removes its file; the prompt watch fires once after the deadline and the grace, a long frame at the deadline is not killed, follows a moved deadline, and `N`, a short `P` or another byte do not arm it.
- `power_button.rs`: only a press of `KEY_POWER` counts, the device is found by its name, a press is read once.
- `main.rs`: the power flow, a press of the power button that stops the child and asks for the power-off, a press before a run that starts no run, and `NEPTRON_POWER_FAILED`, `NEPTRON_POWER` only with power control, a real child process (exit code, signal, the descriptor under its number, SIGKILL after SIGTERM, SIGKILL of a game that beat once and then hung, `NEPTRON_HUNG` once on the next start, no kill with no beat), a stop signal in the backoff, a device that does not open.

## Status

It runs on the PC image and the Pi image.
