//! The write record: the length and the CRC-32 of the share write in
//! progress, on the internal partition, so the next launch knows a whole
//! temp file of that write from a cut one.
//!
//! The file is 24 bytes, little-endian: the magic `NEPWRITE`, the version
//! (`u32`, 1), the CRC-32 of the bytes (`u32`), and their length (`u64`).
//! A later version adds fields after these and keeps them.

use crate::states::crc32;

/// The magic of a write record.
pub const RECORD_MAGIC: &[u8; 8] = b"NEPWRITE";
/// The version that this code writes.
pub const RECORD_VERSION: u32 = 1;
/// The bytes of a version 1 record.
pub const RECORD_BYTES: usize = 24;

/// What a write record says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WriteRecord {
    /// The CRC-32 of the bytes of the write.
    pub crc32: u32,
    /// Their length.
    pub len: u64,
}

impl WriteRecord {
    /// The record of a write of `bytes`.
    pub fn of(bytes: &[u8]) -> Self {
        Self {
            crc32: crc32(bytes),
            len: bytes.len() as u64,
        }
    }

    /// True when `bytes` are the bytes of the write.
    pub fn matches(&self, bytes: &[u8]) -> bool {
        bytes.len() as u64 == self.len && crc32(bytes) == self.crc32
    }

    /// The file.
    pub fn encode(&self) -> [u8; RECORD_BYTES] {
        let mut out = [0u8; RECORD_BYTES];
        out[..8].copy_from_slice(RECORD_MAGIC);
        out[8..12].copy_from_slice(&RECORD_VERSION.to_le_bytes());
        out[12..16].copy_from_slice(&self.crc32.to_le_bytes());
        out[16..24].copy_from_slice(&self.len.to_le_bytes());
        out
    }

    /// Reads a record file. `None` for a file that is not a record: a
    /// cut file or other bytes never match a temp file.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let magic = bytes.get(..8)?;
        let version = u32::from_le_bytes(bytes.get(8..12)?.try_into().ok()?);
        if magic != RECORD_MAGIC || version == 0 {
            return None;
        }
        Some(Self {
            crc32: u32::from_le_bytes(bytes.get(12..16)?.try_into().ok()?),
            len: u64::from_le_bytes(bytes.get(16..24)?.try_into().ok()?),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_round_trips_and_matches_only_its_bytes() {
        let record = WriteRecord::of(b"save");
        assert_eq!(WriteRecord::decode(&record.encode()), Some(record));
        assert!(record.matches(b"save"));
        assert!(!record.matches(b"sav"));
        assert!(!record.matches(b"savf"));
        let bytes = record.encode();
        assert_eq!(WriteRecord::decode(&bytes[..23]), None, "cut");
        assert_eq!(WriteRecord::decode(b"NEPWRITX0000000000000000"), None);
        let mut later = bytes.to_vec();
        later[8] = 2;
        later.extend_from_slice(b"more");
        assert_eq!(WriteRecord::decode(&later), Some(record), "a newer version");
    }
}
