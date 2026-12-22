# Architecture decision records

An ADR is a short, numbered file in this directory. It records a decision that changes the design (run rule 18):

- a change to a contract,
- a new crate,
- a change to a dependency rule,
- a licence decision,
- a change to a safety rule.

A routine choice goes in the commit body or in the crate README, not in an ADR.

To write one, copy `0000-template.md` to the next free number. A later change that amends a decision adds a line to the Status of the ADR; it does not rewrite the decision.

An old ADR names "the Definition" or "the plan". These are the first design documents. They are not in the tree any more; `docs/README.md` says where each part went.

## Index

| Number | Decision | Status | Task |
| --- | --- | --- | --- |
| [0001](0001-contract-corrections-in-code.md) | Corrections to the contracts block when it became code | accepted | T02 |
| [0002](0002-switchres-link-licence.md) | Licence of the link with Switchres | accepted | T05 |
| [0003](0003-line-rate-tolerance-follows-switchres.md) | The lowest line rate of a range follows Switchres | accepted | T04 |
| [0004](0004-font-licence.md) | The UI font is Spleen under BSD-2-Clause | accepted | T07 |
| [0005](0005-ui-destination-in-scene.md) | The scene carries the UI destination rectangle | accepted, amended by 0012, P03, 0020 and 0021 | C01 |
| [0006](0006-scanlines-in-scene.md) | The scene carries the scanlines of the game picture | accepted | C04 |
| [0007](0007-bounded-flip-wait-and-blank.md) | The flip wait is bounded, and a display can turn its output off | accepted | C07 |
| 0008 | Not used | | |
| [0009](0009-pixel-clock-in-whole-khz.md) | A mode for a display has a pixel clock in whole kHz | accepted | C09 |
| [0010](0010-output-kind-picks-the-gpu-limits.md) | The output kind picks the GPU limits | accepted, amended by 0030 | C08 |
| [0011](0011-audio-outputs-trait-and-text-setting.md) | An audio outputs trait, and a text kind of setting | accepted | C12 |
| [0012](0012-tv-standard-is-a-monitor-kind.md) | A TV standard is a monitor kind with a fixed mode table | accepted, amended by P03, P05, P06 | P02 |
| [0013](0013-display-guard-trust-and-failed-boots.md) | The display guard trusts a display by its class, and counts only runs that end abnormally | accepted, amended by 0037 | M01 |
| [0014](0014-fbneo-arcade-core-and-licence.md) | FinalBurn Neo is the arcade core, under its non-commercial licence | accepted | M06 |
| [0015](0015-rotation-in-scene.md) | The scene carries the rotation of the game picture | accepted, amended by 0020 | M06, M08a |
| [0016](0016-initial-core-option-values.md) | The host holds initial core option values and applies them when the core declares its options | accepted | M06, M07a |
| [0017](0017-community-gamepad-database.md) | The images ship the community gamepad database under the zlib licence | accepted | controller-db |
| [0018](0018-15khz-kernel-patches-gpl-2-0-only.md) | The PC images carry the 15 kHz kernel patch set under GPL-2.0-only | accepted | M12 |
| [0019](0019-gpl-frontend-loads-non-commercial-cores.md) | The GPL frontend loads the non-commercial cores in its own process | accepted | M14 |
| [0020](0020-turned-ui-canvas-in-scene.md) | The scene carries the turn and the filter of the UI canvas | accepted, amended by 0021 | N01 |
| [0021](0021-ui-canvas-size-and-portrait-menu.md) | The UI canvas has a size of its own, and a turned screen gets a portrait canvas | accepted | N01 |
| [0022](0022-gpu-game-picture-in-scene.md) | The scene carries a game picture that lives on the GPU, and a display can host a core context | accepted | S01 |
| [0023](0023-vertical-blend-in-scene.md) | The scene carries the vertical blend of the game picture | accepted | T102 |
| [0024](0024-trigger-axes-and-pad-device.md) | Trigger axes on the RetroPad, and the controller device of a port | accepted | S03 |
| [0025](0025-core-option-classes-and-user-values.md) | Core option classes, user values at the game and system levels, and the version 2 option API | accepted | S05 |
| [0026](0026-display-reads-its-output-picture.md) | A display can read the picture it presents | accepted | T115 |
| [0027](0027-last-resort-of-a-named-25-or-31-khz-preset.md) | The last resort of a named 25 or 31 kHz preset with no usable EDID | accepted, extended by 0037 | N04 |
| [0028](0028-launcher-passes-every-display-card.md) | The launcher passes every display card to the frontend | accepted | S09 |
| [0029](0029-the-app-answers-a-confirmed-action.md) | The app answers a confirmed action that ends while the run goes on | accepted | T134 |
| [0030](0030-validator-refuses-a-mode-larger-than-the-gpu.md) | The validator refuses a mode larger than the GPU limits | accepted | T122 |
| [0031](0031-flycast-core-and-licence.md) | Flycast is the Dreamcast, Naomi and Atomiswave core, shipped as built under GPL-3.0-only | accepted | S11 |
| [0032](0032-video-output-choice-in-neptron-toml.md) | The video output is one choice in neptron.toml, validated against the machine, with a generated boot include | accepted | T123, T117 |
| [0033](0033-pc-kernel-starts-with-mitigations-off.md) | The PC kernel starts with mitigations=off | accepted | T140 |
| [0034](0034-display-gives-the-gpu-time-of-a-frame.md) | A display gives the GPU time of a frame | accepted | T146 |
| [0035](0035-exact-pixel-clock-grid-and-pixel-valve-interlace.md) | An output can carry a closed list of exact pixel clocks, and interlace on that output takes the form of the pixel valve | accepted | T117 |
| [0036](0036-control-request-for-the-video-output.md) | The control protocol gives the video output of the run | accepted | T117 |
| [0037](0037-an-unknown-tube-gets-no-signal.md) | An unknown tube gets no signal, and an EDID allows no line rate under 30 kHz | accepted | T152 |
| [0038](0038-a-source-can-watch-a-pad-that-keeps-its-events.md) | A source can watch a pad that keeps its events | accepted | T163 |
| [0039](0039-a-source-gives-the-facts-of-a-pad.md) | A source gives the facts of a pad | accepted | T164 |
| [0040](0040-the-game-gets-its-own-letters-and-the-menus-do-not.md) | The game gets its own letters, and the menus do not | accepted | T165 |
