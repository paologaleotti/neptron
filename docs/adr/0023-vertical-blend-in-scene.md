# 0023: The scene carries the vertical blend of the game picture

- Status: accepted
- Date: 2026-11-30
- Task: T102

## Context

On an interlaced mode, the two fields of a frame show in turn, each at half the frame rate. A detail one line high is in one field only, so it flashes at 30 Hz on a 60 Hz mode (25 Hz on a 50 Hz mode). The owner decided a setting "Flicker filter" for interlaced modes on a CRT and a TV, off by default (`docs/spec/interlaced-systems.md`, section 5). The filter blends each line of the game picture with its neighbours, so a thin detail shows in both fields at half its strength.

The contracts of today:

- The renderers (`neptron-gfx`) read only the `Scene`. They do not know the mode, the monitor or the settings. The video side decides each effect and puts it in the scene: the scanlines (ADR 0006), the turn (ADR 0015), the UI destination and filter (ADR 0005, ADR 0020).
- `Scene` has no field that asks for a blend across lines. `Scanlines` darkens lines and never mixes them.
- The run and the preview of the Display panel build their scenes with one function, `build_scene` in `neptron-video`.
- `Scene` has no serde and no stored form (ADR 0001). The fake display of `neptron-testkit` hashes a scene into a value that tests compare.

## Decision

1. `neptron-types` gets `enum VerticalBlend { None, Flicker }`, with serde, snake_case on the wire, exhaustive and append-only. A later blend (a softer kernel, a blend for a deinterlace on a panel) is a new variant.
2. `Scene` gets the field `vertical_blend: VerticalBlend`.
3. The pixel rule of `Flicker`, in the doc comment of `VerticalBlend`:
   - It applies to the game picture after the scale into `dest` and before the scanlines and the UI canvas. The lines are the lines of `dest`, in output pixels, counted from `dest.y`, so the lines of both fields.
   - Line `j` of `dest` becomes `(in(j - 1) + 2 x in(j) + in(j + 1) + 2) / 4` in integer division, per 8-bit channel, where `in` is the scaled picture with its own rounding. Line `-1` is line 0 and line `dest.h` is line `dest.h - 1`: the edge lines of `dest` repeat outside it.
   - A pixel of `dest` whose sample is outside the frame is black in `in`, and it takes part in the blend as black. A line of `dest` outside the output takes part in the blend; only the visible lines are written.
   - The scanlines then apply to the blended 8-bit value, with the integer rule of the nearest path: `(c x keep + 50) / 100`.
   - The UI canvas is never blended. `VerticalBlend::None` gives the same output, byte for byte, as a renderer with no blend.
4. `build_scene` sets `Flicker` only when the setting `display.flicker_filter` is `on`, the mode of the scene is interlaced, and the monitor is a CRT or a TV. Everywhere else it sets `None`. The engine holds the setting as it holds the scanline settings: a change takes the next scene, with no modeset.
5. The scene hash of the fake display adds one byte for the blend after the bytes of today, only when the blend is not `None`. So every stored hash of a scene with no blend stays the same.

## Consequences

- Every code that builds a `Scene` sets the field. `Scene` has no `Default`, so a missed caller is a build error. The callers are the list of ADR 0022, and the screen simulator (`neptron-testkit/src/screen/redraw.rs`). Every caller of today sets `None`, so every golden stays unchanged.
- The reference renderer keeps three scaled lines of the visible width, made on the first call with a blend and grown with the output: no allocation in a steady frame.
- The GLES renderer gets a program for each pair of blend axes with and without the vertical blend: eight programs in place of four. The blend is a constant of the source, not a uniform, for the reason of the `vc4` compiler that the shader module gives. With the blend, the game quad covers one more line above and below the lines whose sample is inside the frame, inside `dest`, because a black line next to the picture takes a quarter of its neighbour. The fragment shader reads two more lines of taps.
- The blend costs two more reads of the picture per pixel of `dest`. A 1280x480 picture is 0.6 million pixels a frame.
- `gles-compare` compares both renderers on scenes with the blend: nearest, sharp bilinear, a crop outside the frame, a `dest` outside the output, a turn and scanlines.
- The screen simulator measures the flicker of the product's own fields, in place of its model of the filter.
- Nothing on disk or on the wire changes.

## Alternatives

- A call on the `Display` trait, `Display::set_flicker_filter(bool)`, with the state held in the display: no change to `Scene`. Rejected: it adds a state outside the one value that a flip shows. The preview and the run could then differ, the scene hash and the goldens could not see the filter, and the code standards ask for one code path for preview and run.
- A boolean field `flicker_filter: bool` in `Scene`: rejected. A later blend would need a second field, and two fields can ask for two blends at once. An enum keeps one blend per scene.
- A new `ScanlineKind` that blends: rejected. Scanlines darken lines only at a whole vertical multiple of 2 or more, and `scanlines_for` gives none on an interlaced mode. The blend applies at every scale, on interlaced modes only.
- A blend of the source lines before the scale: rejected. On a 480i picture scaled 1:1 it is the same, but at a fractional or a whole scale it blends lines that land in the same field, and the flicker does not drop. The fields are lines of `dest`.
