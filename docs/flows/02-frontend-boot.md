# 2. Frontend boot

This flow covers one run of the frontend (`apps/neptron`) from the process start to the first frame. The run opens the display on the descriptor of the launcher, reads the settings and the monitor presets, finds out what display is on the wire (CRT, flat panel or TV), picks the safe default and the wanted configuration, and starts the [guard](03-guard.md). The guard record is written before the first modeset, so a run that crashes later still counts as a boot. [Power-on to first picture](01-power-on.md) has the launcher side (exit codes, backoff, relaunch). [ODREN](04-odren.md) and [The screens](07-screens.md) continue after the first frame.

## Diagrams

### The start of a run, in order

This is the order of `kms::run` and `Shell::boot` on the device (KMS backend).

```mermaid
flowchart TD
    A["Process starts<br/>main"] -->|"next.toml there"| B["Continued boot<br/>NextRun"]
    A -->|"no file, or file bad"| C["New boot<br/>next = None"]
    B --> D["Read display.output and display.monitor<br/>from global settings"]
    C --> D
    D --> E["Open the DRM device<br/>choose the connector"]
    E -->|"no connector qualifies"| X["Exit code 69<br/>launcher restarts in 1 s"]
    E -->|"opened"| F["Read class again with subconnector<br/>lower caps if analog"]
    F --> G["Open audio and gamepads<br/>a failure is a notice"]
    G --> H["Shell::boot: presets, settings,<br/>detection, fit to caps"]
    H --> I["Guard record: load,<br/>for_place (the entry of this place)"]
    I --> J["safe and wanted"]
    J -->|"game in NextRun"| K["Session::launch"]
    K -->|"launch fails"| R["Exit 75<br/>relaunch to list with notice"]
    K -->|"launched"| L2["Guard::continue_boot<br/>no prompt"]
    J -->|"no game"| L["Guard::boot"]
    L2 --> M
    L --> M["Write guard record<br/>then notices, first frame"]
```

### The class rule (`display_class`)

```mermaid
flowchart TD
    A["Connector has an EDID"] -->|"no EDID"| N["No profile<br/>output kind Analog"]
    A -->|"EDID"| B["EDID passes listed_modes checks"]
    B -->|"error"| N2["No profile, notice<br/>output kind Analog"]
    B -->|"ok"| C["Input bit is analog<br/>byte 0x14 bit 7 clear"]
    C -->|"yes"| CRT["Crt<br/>output kind Analog"]
    C -->|"no"| D["Subconnector is VGA or DVI-A"]
    D -->|"yes"| CRT
    D -->|"no"| E["Connector kind is analog only<br/>VGA DVI-A Composite SVIDEO<br/>Component DIN TV DPI"]
    E -->|"yes"| CRT
    E -->|"no"| P["FlatPanel<br/>output kind Digital"]
```

A `Crt` gets the profile of `profile_from_edid` (one range from the EDID range limits, id `edid_<manufacturer>_<product>`). A CRT whose EDID is digital (a DAC with its own EDID) gives no CRT profile, so the EDID is not usable: a chosen Screen type decides, and with `auto` a physical output gets no signal (`auto@no_screen_type`). A converter path (an analog subconnector, an analog EDID on a digital connector, or a `DP` that reads `unknown`) is a CRT whatever the EDID says. A `FlatPanel` gets the profile of `panel_profile_from_edid`: the progressive modes the EDID lists, preferred mode first, id `panel_<manufacturer>_<product>`.

### The monitor of `display.monitor` (`Detected::monitor`)

```mermaid
flowchart TD
    S["display.monitor"] -->|"auto"| A["EDID profile of the output"]
    A -->|"there"| AE["Monitor::Edid<br/>CRT range or panel modes"]
    A -->|"none"| G["No signal auto@no_screen_type<br/>generic_15 on a run with no wire"]
    S -->|"flat"| F["Panel profile of the EDID<br/>whatever its class"]
    F -->|"none"| FE["MonitorError::NoPanel<br/>safe default, notice once per boot"]
    F -->|"there"| FP["Monitor::Edid panel"]
    S -->|"preset id"| P["Preset of data/monitors"]
    P -->|"not installed"| PU["MonitorError::Unknown<br/>safe default, notice once per boot"]
    P -->|"found"| PP["Monitor::Profile"]
    G -->|"no generic_15 preset"| NS["MonitorError::NoSafeProfile"]
```

### The safe default (`Detected::safe`)

```mermaid
flowchart TD
    TV{"TV output?<br/>TV mode property"} -->|"yes"| T["TV profile of NTSC,<br/>or the first standard offered"]
    TV -->|"no"| P{"display.monitor names<br/>an installed preset?"}
    P -->|"yes"| B["A profile inside the preset:<br/>its part in the EDID, generic_15,<br/>its 15 kHz ranges, or no signal"]
    P -->|"no"| A{"EDID profile<br/>of the output?"}
    A -->|"CRT, no converter"| C["That CRT profile"]
    A -->|"trusted panel"| F["That panel, native mode"]
    A -->|"any other case"| N["No signal<br/>auto@no_screen_type"]
```

Every safe default has the style `auto` and the refresh `exact`. A run that drives no wire (a `Virtual` connector, the desktop window) takes `generic_15` in place of the no signal. A run with no wire or with a named preset reads `generic_15` for its safe default, so with no such preset it ends with `BootError::Monitor` and exit code 1. A named preset is never trusted, so on a flat panel it takes the branch of the preset.

### New boot or continued boot

```mermaid
flowchart TD
    A["Run starts"] --> B["relaunch::take run/next.toml"]
    B -->|"file there and valid"| C["Continued boot<br/>file removed"]
    B -->|"no file"| D["New boot"]
    B -->|"read error or bad file"| E["New boot<br/>file removed, log line"]
    C --> F["Guard::continue_boot<br/>no count, no run marker"]
    D --> G["Guard::boot: run marker set<br/>by the run before adds 1;<br/>then set the run marker"]
    E --> G
    F --> I["Record written only<br/>when it changed"]
    G --> J["Record written<br/>before the first modeset"]
```

## States and screens

The boot shows no screen of its own. These are the outcomes of the boot and what the user sees on the first frames.

| Outcome | What the user sees |
| --- | --- |
| `Booted::Ready`, guard `Confirmed` | The game list (or the game) in the wanted configuration. Any boot issue shows as a notice. |
| `Booted::Ready`, guard `Pending` (the boot prompt) | The wanted configuration and the confirm dialog "Keep this picture?" (see [The screens](07-screens.md)). |
| `Booted::Ready`, guard `Safe(reason)` | The safe default, and once per power cycle a warning notice, for example "Safe mode: the last starts gave no picture. Keep a picture in Settings, Display to leave it." The display panel shows "(safe mode)" after the mode and the row "Keep this picture". |
| `Booted::Ready` after a failed record write | The safe default and the warning "Safe mode: the guard record cannot be written ({e}). This start uses the safe picture." No tone. |
| `Booted::Relaunch` (a game did not start) | Nothing from this run. The next run shows the game list with an error notice, for example "{name} did not start: {e}." |
| `BootError` | No picture from this run. The log line "neptron: the frontend cannot start: {e}". Exit code 1, and the launcher starts the frontend again after its backoff. |
| The display does not open | No picture from this run. The log line "neptron: cannot open the display: {e}". Exit code 69 when no connector qualifies (`ChoiceError::NoneConnected`), else exit code 1. The first run of a boot with `display.output` = `auto` waits up to 15 s (`DISPLAY_WAIT_MAX_NS`) for a connector that qualifies, and looks every 250 ms (`DISPLAY_POLL_NS`). With a composite connector of a TV encoder the wait is 3 s (`COMPOSITE_FALLBACK_WAIT_NS`), and with no display that answers the composite connector opens by name. That run writes the connector to `run/output`, and a relaunch of the boot opens it with no wait (`boot_output.rs`). A TV connector whose `TV mode` property lists no known standard also gives exit code 69. |

## Transitions

| Step | Condition | Constant = value | Effect on the wire or on disk |
| --- | --- | --- | --- |
| Take the relaunch file | `run/next.toml` exists, parses, has `version` = `RELAUNCH_VERSION` = 1, and its game passes `GameRef::check` | `RELAUNCH_VERSION` = 1 | The file is removed in every case where it existed. A bad file gives the log line "neptron: {e}; this start is a new boot". |
| Choose the connector | `display.output` names one: that one, or `ChoiceError::NotFound`. A relaunch: the connector in `run/output` (`OutputPlan::Kept`). `auto`: the connected connectors, without analog connectors that report no EDID; an analog one first for a CRT monitor, a digital one first otherwise; else the first candidate | `ANALOG_TYPES` = DRM types 1, 2, 4, 5, 6, 8, 9, 13, 17 (VGA, DVI-I, DVI-A, composite, S-Video, component, 9-pin DIN, TV, DPI). DVI-I (`DVI_I_TYPE` = 2) carries both signals: it is digital only when its subconnector is not `DVI-A` and its EDID passes the structural checks and has the digital input bit (byte 0x14, bit 7), else analog, the rule of `display_class` (`ConnectorClass::of_connector`). A blob that the device cannot read makes it analog for this choice only; the app's class comes from the sysfs EDID | No modeset. The descriptor comes from the launcher. |
| Caps of the open | `Detected::backend_caps(display.monitor)`: digital caps only when the output is digital and the monitor is `auto` or `flat` | `CRT_BUFFER_WIDTH_PX` = 2560, `CRT_BUFFER_HEIGHT_PX` = 1200, `PANEL_WIDTH_MAX_PX` = 3840, `PANEL_HEIGHT_MAX_PX` = 2160, unknown GPU 165 MHz and 1920x1200 (`UNKNOWN_GPU_CAPS`) | Scanout buffers are made once at this size. |
| Lower the caps | After the open, the class of the driven connector with its `subconnector` is analog | Analog caps of the capability table | `KmsDisplay::lower_caps`: the policy and the validator get the analog pixel clock and mode size. The buffers stay. |
| Audio | `open_audio`: the device that `audio.output` names, else the default device; no backend or no device opens | none | Notice "No sound: the audio device did not open ({e})." The run goes on silent. |
| Gamepads | `SdlGamepads::open` fails | none | Notice "No gamepads: they did not open ({e})." Keyboards only. |
| Presets | `data/monitors/*.toml` | none | A bad file is left out with a warning notice. A folder that cannot be read gives no preset. |
| Settings | `state/config` global layer, and for a game its system and game layers | none | A file that cannot be read or parsed is an empty layer and a warning. The boot never stops on bad settings. |
| Fit the panel | A panel profile and the display caps | `PANEL_WIDTH_MAX_PX` = 3840, `PANEL_HEIGHT_MAX_PX` = 2160 | Native mode too large: notice "The panel's native mode {native} is above what this system sends ({limits}). It runs at {shown}." No mode fits: notice "The panel lists no mode that this system sends ({limits})." and no panel profile. |
| Load the record | `state/video/guard.toml` | `RECORD_VERSION` = 1 | Missing file: the default record, no notice. Bad file: the default record and the warning "{e}; the guard starts with no last known good". |
| The last known good of this place | The record's `[[places]]` entry whose `output` is the connector of this run and whose `monitor` is the identity of the monitor on it (`Detected::identity`: `edid-` and a hash of the EDID, or `none`). A file with no `places` gives one place from its top fields | `PLACES_MAX` = 8 | No entry: `last_known_good` = `None`. The counts stay, and the entries of the other places stay in the file. |
| Trust | `Detected::trusts(display.monitor)`: a TV output, or an EDID flat panel on a digital link with `auto` or `flat` | none | A trusted monitor boots with no prompt, and a trusted panel is the safe default of the run (ADR 0013). |
| `wanted` | `display.monitor` maps to a monitor, and the global picture mode and refresh rate map to the policy  On a TV output (a `TV mode` property): the TV profile of `display.tv` (`auto` is NTSC), and `display.monitor` has no effect; the safe default is the NTSC profile, or the first standard the output offers. | none | A monitor error: the safe monitor and the error as a notice. A policy error: the safe settings and the notice "{e}; the safe picture mode applies". |
| Launch a game | `NextRun.game` is set | none | Failure: `Booted::Relaunch` to the list with "{name} did not start: the system {system} is unknown." or "{name} did not start: {e}.". Exit 75. |
| `Guard::boot` | The game list run of a new boot (no relaunch file) | `SAFE_MODE_FAILED_BOOTS` = 2 | `failed_boots` plus 1 when the run before left the run marker set; the run marker is set. The engine gets the chosen inputs; no modeset yet. |
| `Guard::continue_boot` | Every run with a relaunch file: a game, or the game list after a game | `SAFE_MODE_FAILED_BOOTS` = 2 | As `Guard::boot`, but it never opens a prompt and counts nothing: the first run of the boot had the prompt. A `wanted` monitor that is not known gives the revert target at once, with no event and no notice: the last known good monitor with the wanted settings (`Confirmed`), or the safe default (`Safe(NothingConfirmed)`). So a display that was not kept never reaches the wire after a relaunch. |
| Write the record | After `Guard::boot` always; after `Guard::continue_boot` when it changed | none | `record::save` on the frame thread, before the first frame: temp file, fsync, rename. A failure starts this run in the safe default (`safe_for_this_run`). |
| Game settings | The run is a game | none | `Guard::follow_settings` with the game's resolved policy. No prompt is open, so nothing reverts. In safe mode the safe settings stay. |
| Library scan | The run is the game list | `MTIME_TRUST_WINDOW_NS` = 2 s | The index of the cache shows at once. A new boot (no relaunch file) starts a full scan of `share/roms` on the scan thread: every folder is read. A return to the list (a relaunch file) starts a refresh only when `/run/neptron/library-scanned` exists, that is when a scan of every folder reached the cache in this power cycle: one `stat` per known folder, and only the folders whose time changed are read. With no marker the return reads every folder too. When it ends, the list is updated in place, and a notice says what changed, for example "2 games added.", when the cache held games and something changed. A failure is the warning "the game scan did not start: {e}". |

### What counts as a failed boot

- A new boot (`Guard::boot`) sets the run marker `run_open` and writes it before the first mode. A boot that finds it set counts the run before as failed: `failed_boots` plus 1.
- The marker clears when the run shows a settled picture for `GOOD_BOOT_PICTURE_NS` = 3 s, in the confirmed configuration or in a safe state (`GoodBoot`), when the user keeps a configuration, and at every clean exit (`Shell::finish` calls `Guard::close_run`): a relaunch, a quit (SIGTERM, SIGINT, a closed window), a reboot and a power-off.
- `failed_boots` goes back to 0 when the user keeps a configuration, and at `GoodBoot` outside safe mode. In safe mode it stays, so the next boot is in safe mode for the same reason until the user keeps a configuration.
- A run that follows a relaunch file never sets the marker and never counts.
- A crash, a hang killed by the launcher, or a power cut before a good picture leaves the marker set, so the next start counts.
- After `SAFE_MODE_FAILED_BOOTS` = 2 failed boots in a row, the next boot starts in safe mode.

### When the boot prompt appears

`Guard::boot` opens the confirm dialog at boot when all hold:

- `failed_boots` before this boot is below `SAFE_MODE_FAILED_BOOTS` = 2;
- the record is not in safe mode;
- the monitor of `wanted` is not the safe default's, not trusted by its class, and not the last known good of this place.

So, for a display that is not trusted by its class, the prompt appears on the first boot, after the monitor moved to another connector, after a different monitor is plugged in on the same connector (its EDID hash differs from the record's `monitor`), after a preset changed in the settings files, and after a preset file of the last known good was removed. With no answer it reverts after `CONFIRM_WINDOW_NS` = 15 s from its first settled picture (see [the guard](03-guard.md)). A game run never opens it (`Guard::continue_boot`): it starts on the last known good, or in the safe default when nothing was kept, with no notice.

## What can go wrong

| Case | What the user sees | Way out |
| --- | --- | --- |
| A VGA (or other analog) connector with no EDID and `display.output` = `auto` | No picture from the frontend. The log line starts with "neptron: cannot open the display:" and carries the `ChoiceError` text "no connected display found; an analog connector that reports no EDID is used only when the settings name it; the connectors are: {available}". The frontend waits up to 15 s for a connector that qualifies, then exits with code 69. The run reaches no `Guard::boot`, so no boot is counted. The launcher restarts the frontend after 1 s, with no backoff. | In `neptron.toml` on the boot partition, set `[video] output` (for example `VGA-1`) and `[display] monitor`. With the output alone, the display opens and gets no signal. |
| `display.output` names a connector that does not exist | No picture. The log line carries "no connector is named {name}; the connectors are: {available}". | Fix `display.output` in `global.toml`. |
| A run that drives no wire, or a Screen type that names a preset, with no `generic_15` preset in `data/monitors` | No picture. Log: "neptron: the frontend cannot start: no safe monitor profile: no EDID and no generic_15 preset in the monitor folder". | Restore the preset (it is on the image). |
| The EDID of the named output is broken or gives no profile | With a chosen Screen type, `flat`, or a TV output: no notice; the log line "display: the EDID of {connector} gives no profile ({e}); the Screen type {setting} is used" (`flat` with no panel profile: "...; the Screen type flat is set, with no panel modes", and the notice of `flat` with no panel modes below). With `auto` or a name with no preset: that log line with no end, and the notice "The EDID of {connector} is not usable and no Screen type is set, so the output is off. Set the Screen type: [display] monitor in neptron.toml." (on a run with no wire: "... so the 15 kHz safe start is used. Set the Screen type in Settings > Display."). Each notice of the display shows one time per boot (`run/display-notices.toml`), not in each run. | Set the Screen type in `display.monitor`. |
| A DAC that shows its own digital EDID, with a CRT behind it, on a connected digital connector with no analog subconnector | It is taken for a flat panel. With `display.monitor` = `auto` it is trusted and driven as a panel with no prompt. A converter path (an analog subconnector, or a `DP` that reads `unknown`) is analog whatever its EDID says: its digital EDID builds no profile, and `auto` gives no signal. | Set a CRT preset in `display.monitor`. A preset always wins. |
| A panel above the GPU limits | Notice "The panel's native mode ... is above what this system sends (...). It runs at ...". | None needed. The panel scales. |
| The settings files are damaged | A warning notice per file. The setting falls back to the level below. | Fix or delete the file. |
| `display.monitor` names a preset that is not installed | Notice "The Screen type "{id}" is not installed, so ...", with what the run uses: the output is off, the 15 kHz safe start (no wire), or the profile of the EDID. One time per boot. | Pick another monitor in the display panel. |
| `display.monitor` = `flat` with no panel modes | Notice "The Screen type flat needs a display that lists its modes, so ...", with what the run uses, as above. One time per boot. | Pick another monitor. |
| The guard record cannot be written (full or read-only state partition) | The safe default and the warning "Safe mode: the guard record cannot be written ({e}). This start uses the safe picture." | Free or repair the state partition. |
| The guard record is damaged or has another version | Warning "{e}; the guard starts with no last known good". The boot prompt opens. | Keep the picture. The record is written again. |
| A game does not start | The game list with the error notice "{name} did not start: {e}.". | Choose another game. |
| No sound device | Notice "No sound: the audio device did not open ({e})." The run goes on silent. | Check the audio device. Restart. |

## Source

- [main.rs](../../apps/neptron/src/main.rs): `main`, `take_next`, `run_booted`, `end`, `relaunch`.
- [kms.rs](../../apps/neptron/src/kms.rs): `run` (settings read before the open, `KmsConfig`, `lower_caps`, audio and gamepads).
- [boot.rs](../../apps/neptron/src/shell/boot.rs): `Shell::boot`, `load_presets`, `load_record`, `launch`, `BootError`, `Booted`.
- [display.rs](../../apps/neptron/src/display.rs): `Detected::of`, `Detected::read`, `Detected::fit_to`, `Detected::safe`, `Detected::monitor`, `Detected::auto_is_panel`, `Detected::rebuild`, `Detected::output_for`, `Detected::policy_caps`, `Detected::backend_caps`, `Detected::is_crt`, `SAFE_START_PROFILE`, `AUTO`, `FLAT`, `MonitorError`.
- [record.rs](../../apps/neptron/src/record.rs): `load`, `save`, `decode`, `encode`, `for_place`, `merge`, `MonitorRef`, `PlaceEntry`, `RECORD_VERSION`, `PLACES_MAX`.
- [relaunch.rs](../../apps/neptron/src/relaunch.rs): `take`, `write`, `GameRef::check`, `RELAUNCH_EXIT_CODE`, `RELAUNCH_VERSION`.
- [config.rs](../../apps/neptron/src/config.rs): `Config::load`, `Config::policy`, `Config::global_policy`, `Config::monitor`.
- [presets.rs](../../apps/neptron/src/presets.rs): `Presets::load`, `PresetError`.
- [paths.rs](../../apps/neptron/src/paths.rs): `Paths::image`, `guard_record`, `relaunch`, `monitors`.
- [panel.rs](../../crates/neptron-platform/src/panel.rs): `display_class`, `profile_for_display`, `panel_profile_from_edid`, `ANALOG_CONNECTOR_KINDS`, `ANALOG_SUBCONNECTORS`.
- [connector.rs](../../crates/neptron-kms/src/connector.rs): `choose`, `ChoiceError`, `ANALOG_TYPES`.
- [ADR 0010](../adr/0010-output-kind-picks-the-gpu-limits.md): the output kind picks the GPU limits.

## Differences from docs/definition

- `05-crt-safety-model.md`, "First boot when the display is unknown": the definition describes `neptron.toml` on the boot partition and a blind probe (15 s at 15 kHz 240p, then 10 s at 31 kHz 480p, three rounds, then no signal). The code has no blind probe. The frontend imports `neptron.toml` into `global.toml` when the file has changed (`boot_file.rs`). With no usable EDID, `auto` gives no signal and one tone (ADR 0037).
- `05-crt-safety-model.md`, "Which output is used": the definition says that with none named and one connector connected, that one is used. The code (`choose`) never takes an analog connector that reports no EDID unless `display.output` names it, also when it is the only one. Then the display does not open and the run exits with code 69.
- `05-crt-safety-model.md`, row 7 "Supervisor": "the frontend's first action is to re-apply the last validated mode". The code does not re-apply a stored mode. It builds `wanted` from the settings and compares its monitor with the last known good monitor (`Guard::boot`); ODREN then decides a new mode for the source.
- `05-crt-safety-model.md`, row 5 "Last known good": the definition says the last confirmed configuration is stored. The record stores only the monitor (`MonitorRef`: a preset id or an EDID profile id) and the connector (`output`). It drops the last known good when the connector differs.
- `06-flat-panels-shaders-and-vertical-games.md`, "Flat-panel mode": "Starts in the panel's preferred EDID mode, up to 4K." In the code only a trusted panel (digital link, `display.monitor` `auto` or `flat`) does so with no prompt. A named preset on a panel EDID opens the boot prompt, with a safe default inside the preset. The preferred mode is also cut to the GPU caps; a GPU with no digital limits in the table (all but `intel_gen9`) gets 165 MHz and 1920x1200.
- `06-flat-panels-shaders-and-vertical-games.md`: "Another listed mode can be chosen in the Display panel". The monitor row offers `auto`, `flat` (when a panel profile exists) and the presets. No row picks one listed panel mode.
- `08-frontend-and-ux.md`, "First-boot wizard": no wizard exists in the code. The first boot is the boot prompt.
- `05-crt-safety-model.md`, row 4 "Confirm or revert" covers "output". In the code the output connector is not under the guard. The display panel shows it read only, and a new connector takes effect at the next start, where the boot prompt opens because the record's `output` differs.
