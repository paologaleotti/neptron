# neptronctl

Command-line client of the control API, and the video self-test. It talks to the frontend on the control socket.

Each command sends one request of the control API (`crates/neptron-ipc/README.md`) and prints the `data` of the reply as one JSON line on stdout. The client asks at its own protocol version. When the server is older, it answers `unsupported_version`, and the client asks again once at the newest version of the server (`Client::call`). It prints the fields of the version in use, so `stats` of a version 1 server has no `fields_missed`.

## Must never depend on

- `neptron-ui`
- Any async runtime

## Rules

- `unsafe` is forbidden: the crate root carries `#![forbid(unsafe_code)]`.
- Features: `kms`, off by default. With it, on Linux, `selftest video` shows its modes through `neptron-kms` (`KmsDisplay`), with `signal-hook` for the stop signals. Without it, the run on a display ends with exit code 6, and the dry run works.
- The parser is written by hand: the grammar is a few fixed words, and a parser crate costs more compile time than it saves.

## Dependencies

`neptron-ipc` for the control API. For the self-test: `neptron-modeline` (the policy), `neptron-safety`, `neptron-types`, `neptron-backend` (the `Display` and `Clock` traits), `neptron-platform` (detection, capability table, EDID profile) and `toml` (the preset files). With `kms`: `neptron-kms` and `signal-hook`. For the tests: `neptron-testkit`. `neptron-modeline` links Switchres, so the binary is a combined work under GPL-3.0-or-later, as the frontend is (ADR 0002). The presets stay files on the image and are not embedded (OP-044).

## Usage

```text
neptronctl [--socket PATH] [--timeout-ms N] COMMAND

  hello
  screenshot ui|output|scanout --out FILE
  ui tree
  input send PORT CONTROL VALUE
  input script FILE
  clock step FRAMES
  wait screen ID|state STATE|frame N [--within-ms N]
  session launch CORE ROM
  session state
  video state
  output
  stats
  settings get KEY [--level LEVEL]
  settings set KEY LEVEL VALUE
  log tail [LINES]
  machine-name [--root DIR]
  selftest video --profile ID|edid [--monitors DIR] [--sysfs DIR]
                 [--connector NAME] [--report FILE] [--device PATH]
                 [--seconds-per-mode N]
                 [--i-have-checked-the-monitor ID]
  help
```

- The socket is `--socket`, else `$NEPTRON_CONTROL_SOCKET`, else `/run/neptron/control.sock`.
- The client waits 10 s for a reply, or `--timeout-ms` (above 0). A `wait` waits 10 s for its condition, or `--within-ms`, and the client then waits 5 s more for the server's `timeout` answer.
- A `wait` holds across a relaunch of the frontend. A relaunch (into a game, back to the game list) ends the process of the run, and its socket goes away until the next run binds it after its boot. Within its time (10 s, or `--within-ms`), a `wait` connects again every 100 ms (`RETRY_PAUSE_MS`) while the socket is missing or refuses the connection, and asks again when the run closes the connection or answers `unavailable` (the run has ended, or it is busy). Each new request asks only for the time that is left. When the time ends, the client exits with the last error: 3 (`connect`) when no run came. So `session launch`, then `wait state running`, is the ready condition of a game start. Every other command connects once.
- Names (stage, control, state, level) are the wire names: `ui`, `left_x`, `quick_menu`, `global`.
- `screenshot` writes the PNG to `FILE` and prints `{"stage","width","height","path","bytes"}`.
- `output` prints the video output of the run (protocol version 7): the model, the boot include and its SHA-256, the start checks of a GPIO board, the connector, the mode on the wire with its rates, and the pixel clock of the DPI. A board owner checks a board with it (`docs/spec/rgb-boards.md`, 12.2).
- `input script` reads a JSON array of events, each `{"frame","port","control","value"}`.
- `machine-name` uses no socket. It runs at boot (`S39neptron-name`): it decides the name of the machine on the network with `neptron-platform` (`docs/spec/machine-name.md`), writes `state/machine-name.toml` when it is missing or damaged, writes `run/neptron/name.toml` and `run/neptron/machine-id`, and prints the name. `--root` puts every path under another folder, for a test. A run file that cannot be written gives exit code 5, after the name is printed.
- `settings set` reads `VALUE` as JSON. A text that is not JSON is a string, so `native` and `"native"` are the same value.

## Exit codes

Scripts and tests depend on these codes. A new code can be added; a code never changes its meaning.

| Code | Meaning | `error.code` on stderr |
| --- | --- | --- |
| 0 | The command succeeded | none |
| 1 | The server answered with an error | the server code, for example `unavailable` or `timeout` |
| 2 | The command line does not follow the usage | `usage` |
| 3 | The client cannot connect to the socket | `connect` |
| 4 | No reply in time, the connection broke, or the reply is not valid | `no_response`, `transport` or `protocol` |
| 5 | A local file cannot be read or written | `file` or `stdout` |
| 6 | The self-test cannot start: the preset cannot be read, there is no EDID profile, the run is refused, the build has no KMS backend, or the DRM device cannot be used | `selftest_setup` or `selftest_device` |
| 7 | The self-test ran and a check failed; the report says which | `selftest_failed` |

An error prints one JSON line on stderr: `{"error":{"code":"...","message":"..."}}`.

## The video self-test

`selftest video` plans one test mode for each mode family that the monitor profile supports, prints the plan and writes a JSON report. A dry run is the default: it opens no device and sets no mode. With `--i-have-checked-the-monitor ID` it shows each mode on the DRM device with its read back, and turns the output off at the end.

- `--profile ID`: a preset of the monitor folder, read at run time (`--monitors`, default `/usr/share/neptron/monitors`). `--profile edid`: the profile from the EDID of the connector. `--profile tv_<standard>` (`tv_ntsc`, `tv_pal`, `tv_pal_60` and the other keys of `display.tv`): the built-in TV profile of that standard. There is no default profile.
- `--sysfs DIR` (default `/sys`): the GPU, its capability table entry and the connector come from sysfs, as in the frontend. With nothing detected, `validate` gets the values of an unknown GPU. The EDID profile also lowers the highest pixel clock to the EDID limit.
- `--connector NAME`: for example `DP-1`. Default: the first connected connector.
- `--report FILE` (default `neptron-selftest-video.json` in the current folder). The dry run writes it too, with `dry_run` true.
- `--device PATH` (default `/dev/dri/card0`): the DRM device of the run on a display.
- `--seconds-per-mode N` (1 to 10, default 10). The check on `vkms` uses 2 s; a person needs 10 s to read the pattern and see that the monitor holds the mode.
- `--i-have-checked-the-monitor ID`: the run on a display. `ID` must be the profile id that the dry run prints (for EDID, `edid_<manufacturer>_<product>`), so the person names the monitor whose ranges they checked. Another id is refused.

### Safety of the tool

- Every mode is a `ValidatedMode` from the policy and `validate`. No flag widens the GPU values or skips the validator. The display gets nothing else, except `blank()`, which turns the output off.
- The run is refused when the frontend holds the display: the control socket accepts a connection, a process named `neptron` or `neptron-launch` runs (`/proc/*/comm`), or `NEPTRON_DRM_FD` is set. The tool runs with the frontend and the launcher stopped and opens the device itself, read and write. It does not run under the launcher, because the launcher would start it again after a failure. The device must be a DRM character device (major 226).
- The report is written before the device opens, so a report that cannot be written stops the run before any modeset.
- The GPU values and the EDID profile come from the card and the connector that sysfs detection chose. The run is refused before any modeset when `--device` (links followed) is the node of another card, or when the backend chooses another connector.
- SIGINT, SIGTERM and SIGHUP set a stop flag (`signal-hook`, no `unsafe`). The run reads it before each mode and each flip, stops within one flip wait (at most 500 ms on KMS), and turns the output off. SIGKILL runs no code: the kernel closes the descriptor, and the validated test mode can stay on the wire with no picture, or the driver turns the CRTC off.
- A panic in the dev profile unwinds into the drop of `KmsDisplay`, which turns the plane off with the validated mode kept, or the output off. A release build aborts on a panic; the last mode on the wire is then a validated mode.
- Limits, each a named constant with its unit: `SECONDS_PER_MODE_MAX_S` (10), `SECONDS_PER_MODE_MIN_S` (1), `FLIP_WAIT_RETRIES` (2), `FLIPS_PER_MODE_MAX` (2000), `FLIPS_MIN` (2), `VBLANK_PERIOD_TOLERANCE_PPM` (10 000), `PATTERN_WIDTH_MAX_PX` (512), `TEXTURE_SIDE_MAX_TEXELS` (2048), `TEXELS_PER_PIXEL` (4).

### The families

In the order they show: `240p`, `288p`, `240p_double_refresh`, `480i`, `576i`, `480p`, `2x`, `super_width_dynamic`, `super_width_fixed` (`src/selftest/family.rs`). Each family is a game source and the policy settings that ask for it. The policy decides the mode (`decide`, then `choose` with `neptron_safety::validate`), and the family takes the winner only when it belongs to the family. A family with no such winner is "not tested", with the policy's mode and reason. A family whose mode equals the mode of an earlier family is "the same mode as" that family, so no mode shows twice.

On `pc_31_120` with the values of an Intel gen9 GPU the plan is 240p at 120 Hz (`240p_double_refresh`), 480p (`2x` gives the same mode), 768x224 at 120 Hz (`super_width_dynamic`) and 1920x224 at 120 Hz (`super_width_fixed`).

On a TV output (a composite connector with the `TV mode` property) the profile `tv_<standard>` gives only the two table modes of its standard: the progressive mode in `240p` or `288p` and the interlaced mode in `480i` or `576i`. Every other family is "not tested". After the open, and before any modeset, `preflight::tv_refusal` refuses the run when the connector has the property and the profile is no TV profile, when the connector does not offer the standard of the TV profile, and when a TV profile meets a connector with no property. The kernel would refuse such a mode too (ADR 0012).

### One mode on the display

`src/selftest/show.rs` runs on any `Display` and `Clock`: the KMS backend in the real run, the fake display of `neptron-testkit` in the tests.

1. `set_mode` with the mode's `ValidatedMode`. On KMS this is a test-only commit, then the real one. `ModeRefused` (a refused test-only commit) and a device error of the operation `modeset commit` (`KMS_COMMIT_OPERATION`, a refused real commit) leave the mode before, because a commit is all or nothing, and the run goes on with the next mode. Any other error of `set_mode` leaves the display state unknown: the run stops and turns the output off.
2. The read back is compared field by field with the request and validated again. A read back that fails `validate` stops the run at once and turns the output off. A read back that differs but passes fails the mode, without the pattern, and the run goes on.
3. The pattern shows for `seconds_per_mode` (`present`, then `wait_flip`): a white border on the outermost pixels, a centre cross, eight colour bars at 75 %, and four lines of text (family, size and scan, line and field rates, pixel clock) in a 5x7 font of the tool. The frame is at most `PATTERN_WIDTH_MAX_PX` wide: the GLES renderer uploads each byte of a row as one texel, so a pixel takes 4 texels, and 2048 texels is the `GL_MAX_TEXTURE_SIZE` of vc4, the smallest supported GPU. A wider mode gets a frame narrower by a whole factor (`width_factor`), which the renderer scales back with nearest sampling. A failed flip wait is tried `FLIP_WAIT_RETRIES` more times; then the flip stays queued and the run stops.
4. The timing comes from the kernel's vblank counter and the time stamps of the flip events: the mean vertical blank period, the expected period of the mode, the error in ppm, the pixel clock that the period implies, the flips per second and the vertical blanks with no flip. For an interlaced mode the expected period is a field when the capability table gives `flip_per_field`, else a frame; for a GPU that the table does not know, the nearer of the two, with `unit_assumed` true. `vblank_unit` says which.

At the end, on a stop, and on an error with the display state unknown, the run calls `blank()`. The state before the run cannot be read back and validated through `KmsDisplay`, so no signal is the restore, as the safety model allows. With a flip still queued, the backend refuses the blank as busy and the report says so; the drop of the backend then turns the plane off with the validated mode kept, or the output off.

A mode passes (`src/selftest/verdict.rs`) when both commits passed, the read back equals the request in every field and is valid, the pattern showed for the whole time, at least `FLIPS_MIN` flips completed, the vertical blank period is within `VBLANK_PERIOD_TOLERANCE_PPM` (1 %) of the mode's period, and no display error came. Missed vertical blanks do not fail a mode: they show how fast the tool draws (software GL in the QEMU guest misses most), and the period does not depend on them. The run passes when it finished with at least one mode, every mode passed, the restore succeeded, and no other error came.

### The report

One JSON file, written as a temporary file in the same folder, fsync, rename, and fsync of the folder, so a reader sees a whole report or the one before. `report_version` is 3; version 2 adds `timing.unit_assumed`, and a version 1 report reads it as false; version 3 adds `display.scanout_modifier`, and a version 2 report reads it as `null`. The format is append-only: a new field gets a new version, and no field is renamed or removed. Every value is an integer or a text: rates in millihertz, times in nanoseconds, clocks in hertz. A value that the run did not measure is `null`.

| Field | Meaning |
| --- | --- |
| `report_version` | 3 |
| `tool` | `name` and `version` of the program |
| `dry_run` | True when no mode was set |
| `state` | `planned` (dry run), `running` (written before the first mode and after each mode), `finished`, `stopped` |
| `pass` | True when every mode passed and the restore succeeded; `null` in a dry run and while running |
| `seconds_per_mode` | The display time of each mode |
| `profile` | `id`, `source` (`preset` or `edid`), `edid_pclock_max_hz`, and the whole `profile` with its ranges |
| `caps` | The GPU values that `validate` got |
| `gpu` | From sysfs: `card`, `driver`, `pci_id`, the capability table `table_entry` and `table_name` (`null` for an unknown GPU), the `connector` and its `connector_status` |
| `display` | From the KMS backend: `device`, `driver`, `connector`, `linear_by_modifier` (the surface was made with a modifier list), `scanout_modifier` (the modifier of the buffers as hexadecimal text: `0x0` linear, `0x100000000000001` X-tiled on i915, `0xffffffffffffff` linear by the usage flag) |
| `families[]` | Each family: `family`, `result` (`planned`, `same_as`, `unsupported`), `same_as`, `reason` |
| `modes[].family`, `.title`, `.policy` | The family, the text on the pattern, and the policy facts: `source`, `style`, `refresh_policy`, `horizontal`, `rung`, `refresh_kind`, `repeat`, `width_rule` |
| `modes[].request`, `.request_rates` | The mode that `validate` approved, with `line_rate_mhz` and `field_rate_mhz` |
| `modes[].test_only_commit`, `.commit` | `result` (`passed`, `refused`, `failed`, `not_sent`, `unknown`) and `detail` |
| `modes[].readback` | The mode the kernel reports after the commit |
| `modes[].readback_equal`, `.readback_differences[]` | Equal in every field, and each field that differs: `field`, `requested`, `read_back` (a flag is 0 or 1) |
| `modes[].readback_valid`, `.readback_rejection` | The read back passes `validate`, or why not |
| `modes[].shown_ns` | How long the pattern showed |
| `modes[].timing` | `flips`, `vblanks`, `missed_vblanks`, `flips_per_second_mhz`, `vblank_period_ns`, `expected_period_ns`, `vblank_unit` (`field` or `frame`), `period_error_ppm`, `implied_pclock_hz`, `unit_assumed` (version 2) |
| `modes[].errors`, `.pass`, `.failures` | Display errors in the mode, the verdict, and each check that failed |
| `restore` | `method` (`blank`), `ok`, `error`; `null` when no mode was set |
| `stopped`, `errors` | Why the run stopped early, and errors outside one mode |

### On the bench

Build `neptronctl` for Linux with the `kms` feature (the image installs it from `os/package/neptronctl`; `cargo xtask os selftest-check` builds it for the QEMU guest). On the target, as root, with the frontend and the launcher stopped:

```sh
neptronctl selftest video --profile pc_31_120 --connector DP-1 --report /tmp/dry.json
neptronctl selftest video --profile pc_31_120 --connector DP-1 --report /tmp/selftest.json \
    --i-have-checked-the-monitor pc_31_120
```

The first command is the dry run: it prints the ranges, the GPU values and the modes. The second shows each mode for 10 s. For a TV: `neptronctl selftest video --profile tv_ntsc --connector Composite-1`; the line rate of 240p is 15.734 kHz and its field period 16.652 ms. `docs/hardware-checklist.md` says what to check and what to write down.

## Status

`selftest video` runs in the QEMU guest on `vkms` (`cargo xtask os selftest-check`). The policy gives every CRT mode a pixel clock in whole kHz (ADR 0009), which the KMS backend takes as it is. No run on real hardware is recorded. There is no `modeline` command and no mode test command.

## The copy of the mode conversion in `tools/kms-spike` (OP-060)

The self-test uses `KmsDisplay`, so it has no mode conversion of its own. `tools/kms-spike` keeps its own copy, because its dependency rule allows only `drm`, `neptron-types` and `neptron-safety`. Until the owner runs the hardware checklist with both tools and compares the two reports for the same modes, the spike stays, and a change to `ModeRecord` must be made in both places. Then `tools/kms-spike` and its rule in `xtask/src/rules.rs` go in one change.

## How to test

`cargo xtask test -p neptronctl`: the parser, the plan and the run on the fake display of `neptron-testkit`. `cargo xtask os selftest-check` runs the self-test in the QEMU guest on `vkms` (tier 3).
