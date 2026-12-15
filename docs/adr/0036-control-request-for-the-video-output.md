# 0036: The control protocol gives the video output of the run

- Status: accepted
- Date: 2026-12-15
- Task: T117

## Context

A board owner checks a GPIO video board with no scope (`docs/spec/rgb-boards.md`, 12.2). The checks need the facts that the start used and the state of the wire: the model, the boot include, the start checks of the board (the table entry, the live device tree), the connector, the mode on the wire with its rates, and the pixel clock of the DPI as the kernel set it. Today these facts are in the start log only, or in `debugfs` files that need root and a second tool.

The protocol is append-only: a new command needs a new version.

## Decision

1. Protocol version 7 (`OUTPUT_VERSION`) adds the command `output`, with no arguments. Its reply `OutputReport` holds `model`, `include` (`text`, `sha256`), `board` (`board`, `refusal`, `caps_entry`, `dpi_node`, `pins`, `bus_format`), `card`, `connector`, `mode`, `line_rate_mhz`, `field_rate_mhz`, `clock` (`rate_hz`, `parent`), `clock_error`, `rp1_dpi` and `kernel_log_error`. A field that does not apply to the run is `null`; `board.pins` is then an empty list. `clock_error` says why the clock read failed (Pi 3 and 4), `kernel_log_error` why the kernel log read failed (Pi 5).
2. A request of version 1 to 6 that names `output` is refused with `unknown_command`, as for a server of that version. `decode_request` checks the first version of a command (`Command::first_version`) after the name.
3. The rates are in millihertz, as in `video_state`: the integer rule of the contracts takes millihertz for every frequency. Spec 12.2 asks for the line rate in hertz; millihertz holds it with no loss.
4. The frame thread answers the facts of the start and the mode on the wire, which it holds. The I/O thread of the control socket reads the clock of the DPI from `debugfs` (Pi 3 and 4) and the last `rp1-dpi` line of the kernel log (Pi 5) for a board run, and adds them to the reply. The frame thread does no file I/O for the request.
5. `neptronctl output` sends the request and prints the reply as one JSON line.

## Consequences

- One command gives the facts of every line of the checklist that names `neptronctl output`. The raw reads of 12.2 stay a second look.
- The clock is read at the request, not at the last commit. With no commit after the last read-back of the watch, both are the same register.
- The window backend has no start facts of a connector: it answers `unavailable`.
- A client of version 7 that sends `output` to a server of version 6 gets `unsupported_version`. A client that asks again at version 6 gets `unknown_command`.

## Alternatives

- New fields in `video_state`: rejected. `video_state` answers only while a game or the list has an engine, and the start facts are not a state of the video engine.
- `neptronctl` reads `debugfs` and the kernel log itself: rejected. `neptronctl` also runs on a host against a QEMU guest over TCP, where those files are the host's.
- The reads of `debugfs` on the frame thread at the request: rejected. A request can come at any time, also in a steady frame.
