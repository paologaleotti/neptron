# neptron-update

A placeholder with no code. It is reserved for the A/B updates through RAUC (milestone M4). Today `main` does nothing, the images do not install the binary, and they have no RAUC: an image has one root partition.

## Must never depend on

- `neptron-ui`, `neptron-kms`

## Public API sketch

- `main`, which does nothing

## Rules

- `unsafe` is forbidden: the crate root carries `#![forbid(unsafe_code)]`.
- No features.
