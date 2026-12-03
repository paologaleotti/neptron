# neptron-shader

A placeholder with no code. It is reserved for the load of Slang shader presets through librashader (milestone M4). Today it has no public item, no librashader dependency and no dependent: NEPTRON has no shader support.

## Must never depend on

- `neptron-kms`, `neptron-video`, `neptron-ui`

`unsafe` is forbidden (`#![forbid(unsafe_code)]`). No features.

## Public API sketch

- Planned, not in the code: `struct ShaderChain` with `load(preset)` and `apply(...)`
