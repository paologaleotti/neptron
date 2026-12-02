//! Save states (`docs/spec/save-states.md`): the file format, the folder
//! of a game with its atomic write, and the worker thread that does the
//! file work off the frame thread.

mod crc;
mod format;
#[cfg(test)]
mod rng;
mod store;

pub use format::{
    MAX_FILE_BYTES, MAX_HEADER_BYTES, MAX_HEADER_STRING_BYTES, MAX_PAYLOAD_BYTES,
    MAX_PICTURE_SIDE_PX, MAX_PREFIX_BYTES, MAX_STATE_BYTES, MIN_HEADER_BYTES, ParsedState,
    STATE_FORMAT_VERSION, STATE_MAGIC, STATE_PICTURE_HEIGHT_PX, STATE_PICTURE_WIDTH_PX, StateFault,
    StateHeader, StateIdentity, StatePicture, decode, encode, parse,
};
pub use store::{
    LOW_SPACE_BYTES, RealFs, STATE_SLOTS, STATE_SPACE_MARGIN_BYTES, SlotInfo, StateFile, StateFs,
    StateStore, StoreError, WriteStep, Written,
};
