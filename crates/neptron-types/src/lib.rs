//! Shared plain data: modeline, CRT range, monitor profile, GPU capabilities,
//! output kind, TV standard, source geometry, console timing, frame, game picture, scene, backend events and the pattern of a file that a core writes in place. Plain data with serde,
//! no I/O.
//!
//! Every contract value is an integer: frequencies in millihertz (or hertz
//! where the name says `_hz`), times in nanoseconds.

#![forbid(unsafe_code)]

mod event;
mod form;
mod gpu;
mod in_place;
mod modeline;
mod monitor;
mod orientation;
mod output;
mod picture;
mod rotation;
mod scanline;
mod scene;
mod source;
mod timing;
mod tv;

pub use event::{Control, FlipEvent, InputEvent};
pub use form::Form;
pub use gpu::{
    GpuCaps, PCLOCK_GRID_DIVIDER_MAX, PCLOCK_GRID_LEN_MAX, PIXEL_VALVE_INTERLACED_FRAMES_LINES,
    PclockGrid, PclockGridError,
};
pub use in_place::{InPlacePattern, InPlacePatternError};
pub use modeline::Modeline;
pub use monitor::{CrtRange, MonitorKind, MonitorProfile};
pub use orientation::{Orientation, PictureSize, Turns};
pub use output::OutputKind;
pub use picture::{FrameOrigin, GamePicture, GpuFrame, GpuImageId};
pub use rotation::Rotation;
pub use scanline::{
    CRT_15KHZ_CLASS_MAX_LINE_RATE_MHZ, ScanlineKind, ScanlineMode, Scanlines, ScreenClass,
    scanlines_for,
};
pub use scene::{
    Filter, Frame, PixelFormat, Rect, Scene, VerticalBlend, ui_dest_fill, ui_dest_uniform,
};
pub use source::SourceGeometry;
pub use timing::{
    ActiveTime, CONSOLE_ROWS_MAX, ConsoleTiming, PAL_GAME_MAX_MHZ, TimingRegion, TimingRow,
    TimingRowsError,
};
pub use tv::{TV_525_240P, TV_525_480I, TV_625_288P, TV_625_576I, TV_PCLOCK_HZ, TvStandard};
