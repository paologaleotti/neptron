# 0030: The validator refuses a mode larger than the GPU limits

- Status: accepted
- Date: 2026-12-09
- Task: T122

## Context

ADR 0010 kept `validate` as it was: it checked the pixel clock and interlace of a mode against `GpuCaps`, but not the size. The kernel's test-only commit was the last word on a mode that the output cannot send.

So only the cut of the panel mode list in the app (`EdidProfile::fit_panel`) kept a mode larger than the GPU away. S09 found 3840x2160 at 30 Hz on a Pi 4 HDMI output: 297 MHz is inside its pixel clock range (25 to 340 MHz), and the mode is above its size limits (1920x1080). A path that does not pass through the cut (a computed modeline, the safe mode, the selftest, the preview) had no check of the size before the kernel.

The caps that the policy and the validator get from the app also carry the scanout buffer size as the largest mode (`Detected::backend_caps`).

## Decision

- `validate` refuses a mode whose `hactive` is above `GpuCaps::max_width`, or whose `vactive` is above `GpuCaps::max_height`, with `Rejection::ActiveSize { axis, value_px, max_px }`. The limits are inclusive. The horizontal axis is checked first.
- The check is in the GPU step, after the pixel clock and before interlace, for every monitor kind. So no `ValidatedMode` exists for a mode over the limits, on every path.
- `vactive` counts both fields of an interlaced mode. A doublescan line counts once, as in DRM.
- A limit of 0 refuses every mode. The structure check runs first and makes each active size at least 1. `GpuCaps` has no value for "no limit".
- The kernel's test-only commit stays as the second check.
- The cut of the panel list stays. It applies the panel buffer limits of the app and picks the start mode of a panel whose preferred mode does not fit. It only chooses among modes that the validator takes.

This amends the point of ADR 0010 that says `validate` does not change. The rest of ADR 0010 stays.

## Consequences

- A mode over the limits gets a refusal with the axis, the value and the limit, and the engine tries the next proposal, as for a pixel clock out of range.
- A wrong size limit in the capability table now refuses modes in the validator, not only in the kernel. The table refuses a zero limit at load, and a machine with no entry gets the unknown-GPU caps (1920x1200).
- The rejection text is new: "active width 3840 px is above the GPU maximum 1920 px", or "active height ..." for the vertical axis.

## Alternatives

- Keep the cut as the only check: every path that does not pass the cut can reach the kernel with a mode that the GPU cannot send.
- Treat a limit of 0 as no limit: a missing value would widen the validator, which the safety rules forbid.
