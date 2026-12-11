//! Safe libretro core host: load a core, environment callbacks, save RAM,
//! core options. `docs/spec/libretro-host.md` is the specification.
//!
//! [`Host`] loads one core per process, loads content, runs one frame at a
//! time and returns what the frame produced. It owns no display, audio
//! device or clock: the session decides what to do with the output.

// Only `ffi` may contain `unsafe`. Every other module denies it.
#![deny(unsafe_code)]

mod audio;
mod content;
mod controller;
mod crc32;
mod descriptor;
mod error;
#[allow(unsafe_code)]
mod ffi;
mod foreign;
mod geometry;
mod host;
mod hw;
mod log;
mod options;
mod output;
mod pad;
mod save;
mod serial;
mod state;
pub mod trace;
mod video;
mod zip;

pub use content::{ContentRequest, MAX_CONTENT_BYTES};
pub use controller::{ControllerType, MAX_CONTROLLER_PORTS, MAX_CONTROLLER_TYPES};
pub use descriptor::{InputDescriptor, MAX_INPUT_DESCRIPTORS};
pub use error::{DiscError, LoadError, OpenError, RunError, StateError};
pub use ffi::MAX_CORE_STRING_BYTES;
pub use foreign::{
    FOREIGN_EVENT_CAPACITY, FOREIGN_NOTE_CAPACITY, FOREIGN_REFUSAL_COMMANDS, FOREIGN_TEXT_MAX_BYTES,
};
pub use geometry::{
    AvInfo, GameGeometry, GeometryError, MAX_ASPECT_MILLI, MAX_DIMENSION_PX, MAX_FPS_MHZ,
    MAX_SAMPLE_RATE_MHZ, MIN_FPS_MHZ, MIN_SAMPLE_RATE_MHZ, Timing,
};
pub use host::DiscState;
pub use host::{Host, HostConfig, SystemInfo};
pub use hw::{HwApi, HwRefusal, HwRefusalReason};
pub use log::{
    ERROR_LOG_CAPACITY, LOG_CAPACITY, LOG_TEXT_MAX_BYTES, LogLevel, LogRecord, LogSource,
};
pub use options::{CoreOption, MAX_OPTIONS, OptionError};
pub use output::{Dropped, Event, FrameFault, FrameOutput, Refusal, Video};
pub use pad::{ANALOG_BUTTON_DOWN, InputError, MAX_PORTS, Pad};
pub use save::{
    Backup, MAX_SAVE_RAM_BYTES, SaveFileError, SaveRamError, SaveRamLoad, back_up_save_file,
    read_save_file, save_file_path, save_folder, write_save_file,
};
pub use serial::{MAX_CORE_STATE_BYTES, SerializationQuirks};
pub use state::{EVENT_CAPACITY, MAX_CONTENT_OVERRIDES, MAX_LOGGED_COMMANDS, MESSAGE_MAX_BYTES};
pub use video::MAX_PITCH_BYTES;
pub use zip::{
    MAX_CENTRAL_DIRECTORY_BYTES, MAX_LISTING_DIRECTORY_BYTES, MAX_LISTING_NAME_BYTES,
    ZipDirectoryEntry, ZipEntry, ZipError, read_zip_entry, zip_entries,
};
