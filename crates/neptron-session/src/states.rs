//! Save states (`docs/spec/save-states.md`): the file format, the folder
//! of a game with its atomic write, the picture of a state, and the worker
//! thread that does the file work off the frame thread.

mod crc;
mod format;
mod live;
mod picture;
#[cfg(test)]
mod rng;
mod store;
mod worker;

pub use format::{
    MAX_FILE_BYTES, MAX_HEADER_BYTES, MAX_HEADER_STRING_BYTES, MAX_PAYLOAD_BYTES,
    MAX_PICTURE_SIDE_PX, MAX_PREFIX_BYTES, MAX_STATE_BYTES, MIN_HEADER_BYTES, ParsedState,
    STATE_FORMAT_VERSION, STATE_MAGIC, STATE_PICTURE_HEIGHT_PX, STATE_PICTURE_WIDTH_PX, StateFault,
    StateHeader, StateIdentity, StatePicture, decode, encode, parse,
};
pub use live::{
    LoadFault, ResumeOutcome, SlotView, StateBusy, StateEvent, StateRequestError, StateSlots,
    StatesOff,
};
pub use picture::scale_picture;
pub use store::{
    LOW_SPACE_BYTES, RealFs, STATE_SLOTS, STATE_SPACE_MARGIN_BYTES, SlotInfo, StateFile, StateFs,
    StateStore, StoreError, WriteStep, Written,
};

pub(crate) use crc::crc32;
pub(crate) use live::{LiveStates, PendingLoad};
pub(crate) use worker::{Done, Job, ReadFailure, StateWorker, WorkerSetup, read as read_state};

const _: () = assert!(MAX_STATE_BYTES == neptron_libretro::MAX_CORE_STATE_BYTES);
