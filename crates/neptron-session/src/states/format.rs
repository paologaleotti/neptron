//! The file of a state (`docs/spec/save-states.md`, section 3): the header,
//! the picture and the compressed payload. Pure: no I/O.

use super::crc::crc32;

/// The first bytes of every state file.
pub const STATE_MAGIC: [u8; 8] = *b"NEPSTATE";
/// The format version that this code writes and the highest it reads.
pub const STATE_FORMAT_VERSION: u16 = 1;
/// The largest state of a core, uncompressed, in bytes.
pub const MAX_STATE_BYTES: usize = 64 * 1024 * 1024;
/// The largest compressed payload, in bytes: deflate can grow data that
/// does not compress a little.
pub const MAX_PAYLOAD_BYTES: usize = MAX_STATE_BYTES + 1024 * 1024;
/// The largest header, in bytes.
pub const MAX_HEADER_BYTES: usize = 4096;
/// The longest string of the header, in bytes.
pub const MAX_HEADER_STRING_BYTES: usize = 255;
/// The longest side of a picture, in pixels.
pub const MAX_PICTURE_SIDE_PX: u16 = 128;
/// The width of the picture of a state, in pixels.
pub const STATE_PICTURE_WIDTH_PX: u16 = 64;
/// The height of the picture of a state, in pixels.
pub const STATE_PICTURE_HEIGHT_PX: u16 = 48;
/// The smallest header: the fixed fields, four empty strings and the
/// header checksum.
pub const MIN_HEADER_BYTES: usize = FIXED_BYTES + 4 * 2 + 4;
/// The most bytes of a file that the list of the slots reads: the largest
/// header and the largest picture.
pub const MAX_PREFIX_BYTES: usize =
    MAX_HEADER_BYTES + (MAX_PICTURE_SIDE_PX as usize) * (MAX_PICTURE_SIDE_PX as usize) * 2;
/// The largest state file, in bytes.
pub const MAX_FILE_BYTES: usize = MAX_PREFIX_BYTES + MAX_PAYLOAD_BYTES;

/// The deflate level of the payload: the fastest, since a Raspberry Pi 3
/// compresses a 16 MiB state of a PlayStation core.
const DEFLATE_LEVEL: u8 = 1;
/// The bytes of the fixed fields, from the magic to the picture height.
const FIXED_BYTES: usize = 60;
/// The disc index of a game with no disc control interface.
const NO_DISC: u32 = u32::MAX;
/// Flag bit 0: the file holds a picture.
const FLAG_PICTURE: u32 = 1;

/// The fields of a state file, apart from the payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateHeader {
    /// The time of the save in Unix seconds, 0 when the clock was not
    /// known.
    pub saved_at_s: u64,
    /// One more than the highest sequence in the folder at the save.
    pub sequence: u64,
    /// The disc in the drive at the save; `None` for a game with no disc
    /// control interface.
    pub disc: Option<u32>,
    /// The `library_name` of the core.
    pub core_id: String,
    /// The `library_version` of the core.
    pub core_version: String,
    /// The target architecture of NEPTRON.
    pub platform: String,
    /// The system folder, `/`, and the game key.
    pub game: String,
    /// The picture of the moment.
    pub picture: Option<StatePicture>,
}

/// A small picture, RGB565, rows first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatePicture {
    /// Width in pixels.
    pub width: u16,
    /// Height in pixels.
    pub height: u16,
    /// `width * height` pixels.
    pub pixels: Vec<u16>,
}

/// What the running game is, for the checks of a state file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateIdentity {
    /// The `library_name` of the core.
    pub core_id: String,
    /// The `library_version` of the core.
    pub core_version: String,
    /// The target architecture of NEPTRON.
    pub platform: String,
    /// The system folder, `/`, and the game key.
    pub game: String,
    /// The core has the quirk `PLATFORM_DEPENDENT` or `ENDIAN_DEPENDENT`:
    /// a state of another platform cannot load.
    pub platform_bound: bool,
}

/// Why a state file cannot load. The file is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum StateFault {
    /// The file is cut, has random bytes or a wrong checksum.
    #[error("the file is damaged: {0}")]
    Damaged(&'static str),
    /// Another format version, another core, another core version, or a
    /// state of another platform for a core that names one.
    #[error("the state is from another version")]
    OtherVersion,
    /// The state of another game, or of a disc the game does not have.
    #[error("the state is from another game")]
    OtherGame,
}

/// The parts of a state file whose header is good.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedState {
    /// The header.
    pub header: StateHeader,
    /// The bytes of the header.
    pub header_bytes: usize,
    /// The uncompressed size of the state.
    pub state_bytes: usize,
    /// The CRC-32 of the uncompressed state.
    pub state_crc: u32,
    /// The size of the compressed payload.
    pub payload_bytes: usize,
}

impl StatePicture {
    /// A black picture of the size of a state picture.
    pub fn black() -> Self {
        let pixels = usize::from(STATE_PICTURE_WIDTH_PX) * usize::from(STATE_PICTURE_HEIGHT_PX);
        Self {
            width: STATE_PICTURE_WIDTH_PX,
            height: STATE_PICTURE_HEIGHT_PX,
            pixels: vec![0; pixels],
        }
    }

    fn bytes(&self) -> usize {
        usize::from(self.width) * usize::from(self.height) * 2
    }
}

impl ParsedState {
    /// The offset of the payload in the file.
    pub fn payload_offset(&self) -> usize {
        self.header_bytes + self.header.picture.as_ref().map_or(0, StatePicture::bytes)
    }

    /// The size of the whole file.
    pub fn file_bytes(&self) -> usize {
        self.payload_offset() + self.payload_bytes
    }

    /// Checks the state against the running game and core: the core, its
    /// version, the platform when the core is bound to one, the game, and
    /// the disc against `discs`, the disc count of the game.
    pub fn check(&self, identity: &StateIdentity, discs: Option<u32>) -> Result<(), StateFault> {
        let h = &self.header;
        if h.core_id != identity.core_id || h.core_version != identity.core_version {
            return Err(StateFault::OtherVersion);
        }
        if identity.platform_bound && h.platform != identity.platform {
            return Err(StateFault::OtherVersion);
        }
        if h.game != identity.game {
            return Err(StateFault::OtherGame);
        }
        match (h.disc, discs) {
            (None, _) => Ok(()),
            (Some(disc), Some(count)) if disc < count => Ok(()),
            (Some(_), _) => Err(StateFault::OtherGame),
        }
    }
}

/// Writes the file of `state` with `header` into `out`: the header, the
/// picture and the compressed payload.
///
/// # Errors
///
/// A string longer than [`MAX_HEADER_STRING_BYTES`], a picture larger than
/// [`MAX_PICTURE_SIDE_PX`] or with the wrong pixel count, or a state larger
/// than [`MAX_STATE_BYTES`]: [`StateFault::Damaged`] with the reason, since
/// such a file could not be read back.
pub fn encode(header: &StateHeader, state: &[u8], out: &mut Vec<u8>) -> Result<(), StateFault> {
    if state.len() > MAX_STATE_BYTES {
        return Err(StateFault::Damaged("the state is larger than the limit"));
    }
    let payload = miniz_oxide::deflate::compress_to_vec(state, DEFLATE_LEVEL);
    if payload.len() > MAX_PAYLOAD_BYTES {
        return Err(StateFault::Damaged("the payload is larger than the limit"));
    }
    let strings = [
        &header.core_id,
        &header.core_version,
        &header.platform,
        &header.game,
    ];
    if strings.iter().any(|s| s.len() > MAX_HEADER_STRING_BYTES) {
        return Err(StateFault::Damaged("a header string is too long"));
    }
    let (width, height, flags) = match &header.picture {
        Some(p) => {
            if p.width > MAX_PICTURE_SIDE_PX
                || p.height > MAX_PICTURE_SIDE_PX
                || p.pixels.len() != usize::from(p.width) * usize::from(p.height)
            {
                return Err(StateFault::Damaged("the picture has a wrong size"));
            }
            (p.width, p.height, FLAG_PICTURE)
        }
        None => (0, 0, 0),
    };
    let header_bytes = FIXED_BYTES + strings.iter().map(|s| 2 + s.len()).sum::<usize>() + 4;
    out.clear();
    out.extend_from_slice(&STATE_MAGIC);
    out.extend_from_slice(&STATE_FORMAT_VERSION.to_le_bytes());
    out.extend_from_slice(
        &u16::try_from(header_bytes)
            .unwrap_or(u16::MAX)
            .to_le_bytes(),
    );
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&header.saved_at_s.to_le_bytes());
    out.extend_from_slice(&header.sequence.to_le_bytes());
    out.extend_from_slice(&header.disc.unwrap_or(NO_DISC).to_le_bytes());
    out.extend_from_slice(&crc32(state).to_le_bytes());
    out.extend_from_slice(&(state.len() as u64).to_le_bytes());
    out.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    for s in strings {
        // The length is at most 255, checked above.
        out.extend_from_slice(&(s.len() as u16).to_le_bytes());
        out.extend_from_slice(s.as_bytes());
    }
    let crc = crc32(out);
    out.extend_from_slice(&crc.to_le_bytes());
    if let Some(p) = &header.picture {
        for pixel in &p.pixels {
            out.extend_from_slice(&pixel.to_le_bytes());
        }
    }
    out.extend_from_slice(&payload);
    Ok(())
}

/// Reads the header and the picture from the first bytes of a file.
/// `prefix` holds the start of the file, at least the header and the
/// picture (at most [`MAX_PREFIX_BYTES`] are needed); `file_len` is the
/// length of the whole file.
///
/// # Errors
///
/// [`StateFault::Damaged`] for a short or random file, a wrong header
/// checksum or a size that does not add up; [`StateFault::OtherVersion`]
/// for a newer format.
pub fn parse(prefix: &[u8], file_len: u64) -> Result<ParsedState, StateFault> {
    if prefix.len() < MIN_HEADER_BYTES || file_len < MIN_HEADER_BYTES as u64 {
        return Err(StateFault::Damaged("the file is too short"));
    }
    if file_len > MAX_FILE_BYTES as u64 {
        return Err(StateFault::Damaged("the file is too long"));
    }
    let mut r = Reader {
        bytes: prefix,
        at: 0,
    };
    if r.take(8) != Some(&STATE_MAGIC[..]) {
        return Err(StateFault::Damaged("the file is not a state"));
    }
    let version = r.u16()?;
    if version > STATE_FORMAT_VERSION {
        return Err(StateFault::OtherVersion);
    }
    if version == 0 {
        return Err(StateFault::Damaged("the format version is 0"));
    }
    let header_bytes = usize::from(r.u16()?);
    if !(MIN_HEADER_BYTES..=MAX_HEADER_BYTES).contains(&header_bytes) {
        return Err(StateFault::Damaged("the header size is out of range"));
    }
    let Some(head) = prefix.get(..header_bytes) else {
        return Err(StateFault::Damaged("the file is cut in its header"));
    };
    let (body, stored) = head.split_at(header_bytes - 4);
    let stored = u32::from_le_bytes([stored[0], stored[1], stored[2], stored[3]]);
    if crc32(body) != stored {
        return Err(StateFault::Damaged("the header checksum is wrong"));
    }
    let mut r = Reader {
        bytes: body,
        at: 12,
    };
    let flags = r.u32()?;
    let saved_at_s = r.u64()?;
    let sequence = r.u64()?;
    let disc = r.u32()?;
    let state_crc = r.u32()?;
    let state_bytes = r.u64()?;
    let payload_bytes = r.u64()?;
    let width = r.u16()?;
    let height = r.u16()?;
    let core_id = r.string()?;
    let core_version = r.string()?;
    let platform = r.string()?;
    let game = r.string()?;
    if state_bytes > MAX_STATE_BYTES as u64 || payload_bytes > MAX_PAYLOAD_BYTES as u64 {
        return Err(StateFault::Damaged("a size is larger than the limit"));
    }
    let has_picture = flags & FLAG_PICTURE != 0;
    if width > MAX_PICTURE_SIDE_PX
        || height > MAX_PICTURE_SIDE_PX
        || has_picture != (width > 0 && height > 0)
        || (!has_picture && (width, height) != (0, 0))
    {
        return Err(StateFault::Damaged("the picture size is wrong"));
    }
    let picture = if has_picture {
        let count = usize::from(width) * usize::from(height);
        let Some(raw) = prefix.get(header_bytes..header_bytes + count * 2) else {
            return Err(StateFault::Damaged("the file is cut in its picture"));
        };
        Some(StatePicture {
            width,
            height,
            pixels: raw
                .chunks_exact(2)
                .map(|p| u16::from_le_bytes([p[0], p[1]]))
                .collect(),
        })
    } else {
        None
    };
    let parsed = ParsedState {
        header: StateHeader {
            saved_at_s,
            sequence,
            disc: (disc != NO_DISC).then_some(disc),
            core_id,
            core_version,
            platform,
            game,
            picture,
        },
        header_bytes,
        // Both are at most the limits, checked above, which fit in usize.
        state_bytes: usize::try_from(state_bytes).unwrap_or(usize::MAX),
        state_crc,
        payload_bytes: usize::try_from(payload_bytes).unwrap_or(usize::MAX),
    };
    if parsed.file_bytes() as u64 != file_len {
        return Err(StateFault::Damaged(
            "the file size does not match its header",
        ));
    }
    Ok(parsed)
}

/// Inflates the payload of `file`, the whole file of `parsed`, into `out`,
/// and checks its size and its checksum.
///
/// # Errors
///
/// [`StateFault::Damaged`] for a cut file, a payload that does not inflate
/// to the stated size, or a wrong checksum.
pub fn decode(file: &[u8], parsed: &ParsedState, out: &mut Vec<u8>) -> Result<(), StateFault> {
    if file.len() != parsed.file_bytes() {
        return Err(StateFault::Damaged(
            "the file size does not match its header",
        ));
    }
    let payload = file
        .get(parsed.payload_offset()..)
        .ok_or(StateFault::Damaged("the file is cut in its payload"))?;
    let inflated = miniz_oxide::inflate::decompress_to_vec_with_limit(payload, parsed.state_bytes)
        .map_err(|_| StateFault::Damaged("the payload does not inflate"))?;
    if inflated.len() != parsed.state_bytes {
        return Err(StateFault::Damaged("the payload has a wrong size"));
    }
    if crc32(&inflated) != parsed.state_crc {
        return Err(StateFault::Damaged("the state checksum is wrong"));
    }
    out.clear();
    out.extend_from_slice(&inflated);
    Ok(())
}

/// A bounded little-endian reader. Every short read is a damaged file.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(n)?;
        let out = self.bytes.get(self.at..end)?;
        self.at = end;
        Some(out)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], StateFault> {
        self.take(N)
            .and_then(|b| b.try_into().ok())
            .ok_or(StateFault::Damaged("the header is cut"))
    }

    fn u16(&mut self) -> Result<u16, StateFault> {
        self.array().map(u16::from_le_bytes)
    }

    fn u32(&mut self) -> Result<u32, StateFault> {
        self.array().map(u32::from_le_bytes)
    }

    fn u64(&mut self) -> Result<u64, StateFault> {
        self.array().map(u64::from_le_bytes)
    }

    fn string(&mut self) -> Result<String, StateFault> {
        let len = usize::from(self.u16()?);
        if len > MAX_HEADER_STRING_BYTES {
            return Err(StateFault::Damaged("a header string is too long"));
        }
        let bytes = self
            .take(len)
            .ok_or(StateFault::Damaged("the header is cut"))?;
        String::from_utf8(bytes.to_vec())
            .map_err(|_| StateFault::Damaged("a header string is not UTF-8"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::states::rng::Rng;

    fn header() -> StateHeader {
        StateHeader {
            saved_at_s: 1_796_000_000,
            sequence: 7,
            disc: Some(1),
            core_id: "Test Core".to_owned(),
            core_version: "1.0 abc".to_owned(),
            platform: "aarch64".to_owned(),
            game: "snes/RPG/Game".to_owned(),
            picture: Some(StatePicture::black()),
        }
    }

    fn identity() -> StateIdentity {
        StateIdentity {
            core_id: "Test Core".to_owned(),
            core_version: "1.0 abc".to_owned(),
            platform: "aarch64".to_owned(),
            game: "snes/RPG/Game".to_owned(),
            platform_bound: false,
        }
    }

    fn state() -> Vec<u8> {
        (0..10_000u32).map(|i| (i * 7 % 13) as u8).collect()
    }

    fn file() -> Vec<u8> {
        let mut out = Vec::new();
        encode(&header(), &state(), &mut out).unwrap();
        out
    }

    #[test]
    fn a_state_goes_round_with_every_field() {
        let file = file();
        let parsed = parse(&file, file.len() as u64).unwrap();
        assert_eq!(parsed.header, header());
        assert_eq!(parsed.state_bytes, 10_000);
        assert_eq!(parsed.file_bytes(), file.len());
        assert_eq!(parsed.check(&identity(), Some(2)), Ok(()));
        let mut out = Vec::new();
        decode(&file, &parsed, &mut out).unwrap();
        assert_eq!(out, state());
    }

    #[test]
    fn the_fixed_fields_are_at_their_offsets() {
        let file = file();
        assert_eq!(&file[..8], b"NEPSTATE");
        assert_eq!(u16::from_le_bytes([file[8], file[9]]), 1);
        let h = usize::from(u16::from_le_bytes([file[10], file[11]]));
        assert_eq!(
            h,
            MIN_HEADER_BYTES + "Test Core1.0 abcaarch64snes/RPG/Game".len()
        );
        assert_eq!(u32::from_le_bytes(file[12..16].try_into().unwrap()), 1);
        assert_eq!(
            u64::from_le_bytes(file[16..24].try_into().unwrap()),
            1_796_000_000
        );
        assert_eq!(u64::from_le_bytes(file[24..32].try_into().unwrap()), 7);
        assert_eq!(u32::from_le_bytes(file[32..36].try_into().unwrap()), 1);
        assert_eq!(
            u32::from_le_bytes(file[36..40].try_into().unwrap()),
            crc32(&state())
        );
        assert_eq!(u64::from_le_bytes(file[40..48].try_into().unwrap()), 10_000);
        assert_eq!(u16::from_le_bytes([file[56], file[57]]), 64);
        assert_eq!(u16::from_le_bytes([file[58], file[59]]), 48);
        assert_eq!(&file[60..62], &9u16.to_le_bytes());
        assert_eq!(&file[62..71], b"Test Core");
    }

    #[test]
    fn a_state_with_no_picture_and_no_disc_goes_round() {
        let header = StateHeader {
            picture: None,
            disc: None,
            ..header()
        };
        let mut file = Vec::new();
        encode(&header, &[], &mut file).unwrap();
        let parsed = parse(&file, file.len() as u64).unwrap();
        assert_eq!(parsed.header, header);
        let mut out = vec![1];
        decode(&file, &parsed, &mut out).unwrap();
        assert!(out.is_empty());
    }

    /// A later version adds a field before the header checksum. A reader
    /// of version 1 skips it.
    #[test]
    fn a_longer_header_of_version_1_is_read() {
        let file = file();
        let h = usize::from(u16::from_le_bytes([file[10], file[11]]));
        let mut longer = file[..h - 4].to_vec();
        longer.extend_from_slice(b"new field");
        let new_h = (longer.len() + 4) as u16;
        longer[10..12].copy_from_slice(&new_h.to_le_bytes());
        let crc = crc32(&longer);
        longer.extend_from_slice(&crc.to_le_bytes());
        longer.extend_from_slice(&file[h..]);
        let parsed = parse(&longer, longer.len() as u64).unwrap();
        assert_eq!(parsed.header, header());
        let mut out = Vec::new();
        decode(&longer, &parsed, &mut out).unwrap();
        assert_eq!(out, state());
    }

    #[test]
    fn a_newer_version_is_another_version() {
        let mut file = file();
        file[8] = 2;
        assert_eq!(
            parse(&file, file.len() as u64),
            Err(StateFault::OtherVersion)
        );
    }

    #[test]
    fn another_core_version_or_platform_is_another_version() {
        let parsed = parse(&file(), file().len() as u64).unwrap();
        let other = StateIdentity {
            core_version: "1.0 abd".to_owned(),
            ..identity()
        };
        assert_eq!(parsed.check(&other, Some(2)), Err(StateFault::OtherVersion));
        let core = StateIdentity {
            core_id: "Other".to_owned(),
            ..identity()
        };
        assert_eq!(parsed.check(&core, Some(2)), Err(StateFault::OtherVersion));
        let pc = StateIdentity {
            platform: "x86_64".to_owned(),
            ..identity()
        };
        assert_eq!(parsed.check(&pc, Some(2)), Ok(()), "not bound");
        let bound = StateIdentity {
            platform_bound: true,
            ..pc
        };
        assert_eq!(parsed.check(&bound, Some(2)), Err(StateFault::OtherVersion));
    }

    #[test]
    fn another_game_or_a_missing_disc_is_another_game() {
        let parsed = parse(&file(), file().len() as u64).unwrap();
        let other = StateIdentity {
            game: "snes/Other".to_owned(),
            ..identity()
        };
        assert_eq!(parsed.check(&other, Some(2)), Err(StateFault::OtherGame));
        assert_eq!(
            parsed.check(&identity(), Some(1)),
            Err(StateFault::OtherGame)
        );
        assert_eq!(parsed.check(&identity(), None), Err(StateFault::OtherGame));
    }

    #[test]
    fn every_cut_is_damaged() {
        let file = file();
        for len in 0..file.len() {
            let cut = &file[..len];
            let result = parse(cut, len as u64);
            assert!(
                matches!(result, Err(StateFault::Damaged(_))),
                "cut at {len}: {result:?}"
            );
        }
    }

    #[test]
    fn a_file_whose_payload_is_cut_but_whose_prefix_is_whole_is_damaged() {
        let file = file();
        let parsed = parse(&file, file.len() as u64).unwrap();
        let mut out = Vec::new();
        assert!(matches!(
            decode(&file[..file.len() - 1], &parsed, &mut out),
            Err(StateFault::Damaged(_))
        ));
    }

    #[test]
    fn a_changed_payload_byte_is_damaged() {
        let file = file();
        let parsed = parse(&file, file.len() as u64).unwrap();
        for at in parsed.payload_offset()..file.len() {
            let mut bad = file.clone();
            bad[at] ^= 0x41;
            let mut out = Vec::new();
            let result = parse(&bad, bad.len() as u64).and_then(|p| decode(&bad, &p, &mut out));
            // The padding bits of the last deflate byte carry nothing: a
            // change there gives the same state.
            match result {
                Err(StateFault::Damaged(_)) => {}
                Ok(()) => assert_eq!(out, state(), "byte {at}"),
                Err(other) => panic!("byte {at}: {other:?}"),
            }
        }
    }

    #[test]
    fn a_changed_header_byte_is_found() {
        let file = file();
        let h = usize::from(u16::from_le_bytes([file[10], file[11]]));
        for at in 0..h {
            let mut bad = file.clone();
            bad[at] ^= 0x10;
            let result = parse(&bad, bad.len() as u64);
            assert!(result.is_err(), "byte {at} was not found");
        }
    }

    #[test]
    fn a_wrong_size_payload_is_damaged() {
        let state = state();
        let mut file = Vec::new();
        encode(&header(), &state[..9_000], &mut file).unwrap();
        // The header claims 10,000 bytes: patch the size and the checksum.
        let h = usize::from(u16::from_le_bytes([file[10], file[11]]));
        file[40..48].copy_from_slice(&10_000u64.to_le_bytes());
        let crc = crc32(&file[..h - 4]);
        file[h - 4..h].copy_from_slice(&crc.to_le_bytes());
        let parsed = parse(&file, file.len() as u64).unwrap();
        let mut out = Vec::new();
        assert!(matches!(
            decode(&file, &parsed, &mut out),
            Err(StateFault::Damaged(_))
        ));
    }

    /// Random bytes of every length, and random bytes after a good magic
    /// and version: never a panic, never a good state.
    #[test]
    fn random_bytes_never_parse_and_never_panic() {
        for seed in 0..2_000u64 {
            let mut rng = Rng::new(seed);
            let len = rng.below(600) as usize;
            let mut bytes: Vec<u8> = (0..len).map(|_| rng.byte()).collect();
            if seed % 2 == 0 && len >= 12 {
                bytes[..8].copy_from_slice(&STATE_MAGIC);
                bytes[8..10].copy_from_slice(&1u16.to_le_bytes());
            }
            let result = parse(&bytes, len as u64);
            assert!(result.is_err(), "seed {seed} parsed");
        }
    }

    /// Random changes to a good file: a parse and a decode never panic,
    /// and a file that still decodes gives the same state.
    #[test]
    fn random_changes_to_a_good_file_are_found_or_harmless() {
        let good = file();
        for seed in 0..500u64 {
            let mut rng = Rng::new(seed);
            let mut bad = good.clone();
            for _ in 0..=rng.below(4) {
                let at = rng.below(bad.len() as u64) as usize;
                bad[at] = rng.byte();
            }
            if rng.below(4) == 0 {
                bad.truncate(rng.below(bad.len() as u64) as usize);
            }
            let mut out = Vec::new();
            if let Ok(parsed) = parse(&bad, bad.len() as u64)
                && decode(&bad, &parsed, &mut out).is_ok()
            {
                assert_eq!(out, state(), "seed {seed}");
            }
        }
    }

    #[test]
    fn the_writer_refuses_what_a_reader_could_not_read() {
        let mut out = Vec::new();
        let long = StateHeader {
            game: "x".repeat(256),
            ..header()
        };
        assert!(encode(&long, &[], &mut out).is_err());
        let big = StateHeader {
            picture: Some(StatePicture {
                width: 129,
                height: 1,
                pixels: vec![0; 129],
            }),
            ..header()
        };
        assert!(encode(&big, &[], &mut out).is_err());
        let wrong = StateHeader {
            picture: Some(StatePicture {
                width: 2,
                height: 2,
                pixels: vec![0; 3],
            }),
            ..header()
        };
        assert!(encode(&wrong, &[], &mut out).is_err());
    }
}
