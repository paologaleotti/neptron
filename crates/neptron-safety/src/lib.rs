//! The CRT safety validator. `validate` is the only way to make a
//! `ValidatedMode`. Range checks and hard rails, integer maths only.

#![forbid(unsafe_code)]

mod check;
mod class;
mod dpi_clock;
mod limits;
mod measure;
mod pixel_valve;
mod rails;
mod range;
mod rejection;
mod structure;
mod tolerance;
mod validated;

pub use class::{
    CLASS_25_KHZ_MIN_LINE_RATE_MHZ, CLASS_31_KHZ_MIN_LINE_RATE_MHZ, EDID_MIN_LINE_RATE_MHZ,
};
pub use dpi_clock::{
    ClockChoice, ClockParent, DIVIDER_ONE, DPI_DIVIDER_MAX, DPI_DIVIDER_MIN, PLLD_DIVIDERS,
    PLLD_PER_RATE_HZ, PLLD_RATE_TOLERANCE_HZ, dpi_clock_choice, pi3_plld_clocks_khz,
    whole_divider_clocks_khz,
};
pub use pixel_valve::PixelValveRule;
pub use rejection::{Axis, InterlaceLimit, PorchEdge, Rejection};
pub use validated::{ValidatedMode, validate};
