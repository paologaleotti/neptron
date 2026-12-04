use crate::{ImageError, RgbImage};

/// Why a file is not a PNG image that [`decode_png`] reads.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum PngError {
    /// The file does not start with the PNG signature.
    #[error("the file does not start with the PNG signature")]
    Signature,
    /// A chunk runs past the end of the file.
    #[error("the PNG chunk at byte {offset} runs past the end of the file")]
    Truncated {
        /// The offset of the chunk in the file.
        offset: usize,
    },
    /// The checksum of a chunk is wrong.
    #[error("the PNG chunk {kind:?} at byte {offset} has a wrong CRC")]
    Crc {
        /// The type of the chunk.
        kind: String,
        /// The offset of the chunk in the file.
        offset: usize,
    },
    /// The first chunk is not a valid IHDR, a side is 0, or a second
    /// IHDR comes.
    #[error("the PNG header chunk is missing or not valid")]
    Header,
    /// The image is not 8-bit RGB, non-interlaced.
    #[error(
        "not an 8-bit RGB PNG with no interlace: bit depth {bit_depth}, colour type {color_type}, interlace {interlace}"
    )]
    Format {
        /// The bit depth of the header.
        bit_depth: u8,
        /// The colour type of the header.
        color_type: u8,
        /// The interlace method of the header.
        interlace: u8,
    },
    /// A critical chunk that this reader does not know.
    #[error("the PNG has the critical chunk {kind:?}, which this reader does not read")]
    Critical {
        /// The type of the chunk.
        kind: String,
    },
    /// The file ends with no IEND chunk, or has no IDAT chunk.
    #[error("the PNG has no image data or no end chunk")]
    Incomplete,
    /// The compressed data does not inflate to the size of the image.
    #[error("the PNG image data does not inflate to {need} bytes: {reason}")]
    Inflate {
        /// The byte count that the size needs, filter bytes included.
        need: usize,
        /// What went wrong.
        reason: String,
    },
    /// A row has a filter type above 4.
    #[error("row {row} of the PNG has the filter type {filter}")]
    Filter {
        /// The row, from 0.
        row: u32,
        /// The filter type byte.
        filter: u8,
    },
    /// The compressed data of a picture is more than one chunk holds.
    #[error("{bytes} bytes do not fit in one PNG chunk, which holds at most {MAX_CHUNK_BYTES}")]
    ChunkTooLarge {
        /// The byte count of the chunk body.
        bytes: usize,
    },
    /// The byte count of the size does not fit in a `usize`.
    #[error("a {width}x{height} PNG is too large")]
    TooLarge {
        /// Width, in pixels.
        width: u32,
        /// Height, in lines.
        height: u32,
    },
}

/// The PNG file of `image`: 8-bit RGB, no interlace, one IDAT chunk, no
/// filter on any row. Deflate alone finds the repeats of a test picture.
/// PNG has no empty picture: for a side of 0, [`decode_png`] refuses the
/// file.
///
/// # Errors
///
/// [`PngError::ChunkTooLarge`] when the compressed pixels are more than
/// [`MAX_CHUNK_BYTES`].
pub fn encode_png(image: &RgbImage) -> Result<Vec<u8>, PngError> {
    let row = image.width() as usize * 3;
    let mut raw = Vec::with_capacity((row + 1) * image.height() as usize);
    if row > 0 {
        for line in image.bytes().chunks_exact(row) {
            raw.push(0);
            raw.extend_from_slice(line);
        }
    } else {
        raw.resize(image.height() as usize, 0);
    }
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&image.width().to_be_bytes());
    header.extend_from_slice(&image.height().to_be_bytes());
    header.extend_from_slice(&[8, COLOR_RGB, 0, 0, 0]);
    let mut out = SIGNATURE.to_vec();
    push_chunk(&mut out, *b"IHDR", &header)?;
    push_chunk(
        &mut out,
        *b"IDAT",
        &miniz_oxide::deflate::compress_to_vec_zlib(&raw, DEFLATE_LEVEL),
    )?;
    push_chunk(&mut out, *b"IEND", &[])?;
    Ok(out)
}

/// The most bytes of one chunk body: the length field of a PNG chunk is
/// at most 2^31 - 1.
pub const MAX_CHUNK_BYTES: usize = 0x7FFF_FFFF;

/// Reads an 8-bit RGB PNG with no interlace, as [`encode_png`] writes and
/// as other tools save it: any of the five row filters, IDAT in one or
/// more chunks, ancillary chunks skipped. Every chunk CRC is checked.
///
/// # Errors
///
/// [`PngError`] when the file has another form, is damaged, or its data
/// does not match its size.
pub fn decode_png(file: &[u8]) -> Result<RgbImage, PngError> {
    let rest = file.strip_prefix(&SIGNATURE).ok_or(PngError::Signature)?;
    let mut offset = SIGNATURE.len();
    let mut rest = rest;
    let mut size = None;
    let mut data = Vec::new();
    let mut ended = false;
    while !rest.is_empty() && !ended {
        let (kind, body, len) = read_chunk(rest, offset)?;
        match &kind {
            b"IHDR" if size.is_none() => size = Some(read_header(body)?),
            b"IDAT" if size.is_some() => data.extend_from_slice(body),
            b"IEND" if size.is_some() => ended = true,
            b"IHDR" | b"IDAT" | b"IEND" => return Err(PngError::Header),
            _ if kind[0].is_ascii_lowercase() => {}
            _ => {
                return Err(PngError::Critical {
                    kind: String::from_utf8_lossy(&kind).into_owned(),
                });
            }
        }
        rest = &rest[len..];
        offset += len;
    }
    let (width, height) = size.ok_or(PngError::Header)?;
    if !ended || data.is_empty() {
        return Err(PngError::Incomplete);
    }
    let too_large = || PngError::TooLarge { width, height };
    let row = (width as usize).checked_mul(3).ok_or_else(too_large)?;
    let need = (row + 1)
        .checked_mul(height as usize)
        .ok_or_else(too_large)?;
    let raw =
        miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&data, need).map_err(|e| {
            PngError::Inflate {
                need,
                reason: e.to_string(),
            }
        })?;
    if raw.len() != need {
        return Err(PngError::Inflate {
            need,
            reason: format!("{} bytes", raw.len()),
        });
    }
    let pixels = unfilter(&raw, row, height)?;
    RgbImage::from_rgb(width, height, pixels).map_err(|e| match e {
        ImageError::WrongLength { len, .. } => PngError::Inflate {
            need,
            reason: format!("{len} pixel bytes"),
        },
        _ => too_large(),
    })
}

const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];
const COLOR_RGB: u8 = 2;
/// The best deflate level: a golden is written once and read in every run.
const DEFLATE_LEVEL: u8 = 9;
/// Length, type and CRC around the body of a chunk.
const CHUNK_FRAME_BYTES: usize = 12;

fn push_chunk(out: &mut Vec<u8>, kind: [u8; 4], body: &[u8]) -> Result<(), PngError> {
    out.extend_from_slice(&chunk_length(body.len())?.to_be_bytes());
    out.extend_from_slice(&kind);
    out.extend_from_slice(body);
    out.extend_from_slice(&crc32(&kind, body).to_be_bytes());
    Ok(())
}

/// The length field of a chunk with `bytes` bytes of body.
fn chunk_length(bytes: usize) -> Result<u32, PngError> {
    u32::try_from(bytes)
        .ok()
        .filter(|&len| len as usize <= MAX_CHUNK_BYTES)
        .ok_or(PngError::ChunkTooLarge { bytes })
}

/// The type, the body and the full length of the chunk at the start of
/// `rest`, after a check of its CRC.
fn read_chunk(rest: &[u8], offset: usize) -> Result<([u8; 4], &[u8], usize), PngError> {
    let truncated = PngError::Truncated { offset };
    let len_bytes: [u8; 4] = rest
        .get(..4)
        .and_then(|b| b.try_into().ok())
        .ok_or_else(|| truncated.clone())?;
    let body_len = u32::from_be_bytes(len_bytes) as usize;
    let total = body_len
        .checked_add(CHUNK_FRAME_BYTES)
        .ok_or_else(|| truncated.clone())?;
    let chunk = rest.get(..total).ok_or(truncated)?;
    let mut kind = [0; 4];
    kind.copy_from_slice(&chunk[4..8]);
    let body = &chunk[8..8 + body_len];
    let mut crc = [0; 4];
    crc.copy_from_slice(&chunk[8 + body_len..]);
    if u32::from_be_bytes(crc) != crc32(&kind, body) {
        return Err(PngError::Crc {
            kind: String::from_utf8_lossy(&kind).into_owned(),
            offset,
        });
    }
    Ok((kind, body, total))
}

fn read_header(body: &[u8]) -> Result<(u32, u32), PngError> {
    let [
        w0,
        w1,
        w2,
        w3,
        h0,
        h1,
        h2,
        h3,
        bit_depth,
        color_type,
        compression,
        filter,
        interlace,
    ] = *body
    else {
        return Err(PngError::Header);
    };
    let width = u32::from_be_bytes([w0, w1, w2, w3]);
    let height = u32::from_be_bytes([h0, h1, h2, h3]);
    if compression != 0 || filter != 0 || width == 0 || height == 0 {
        return Err(PngError::Header);
    }
    if bit_depth != 8 || color_type != COLOR_RGB || interlace != 0 {
        return Err(PngError::Format {
            bit_depth,
            color_type,
            interlace,
        });
    }
    Ok((width, height))
}

/// The pixel bytes of `raw`: each row is one filter type byte, then `row`
/// filtered bytes. The filters use the byte one pixel (3 bytes) to the
/// left and the byte above, as the PNG standard defines them.
fn unfilter(raw: &[u8], row: usize, height: u32) -> Result<Vec<u8>, PngError> {
    let mut out = vec![0_u8; row * height as usize];
    for y in 0..height as usize {
        let line = &raw[y * (row + 1)..(y + 1) * (row + 1)];
        let filter = line[0];
        let (done, current) = out.split_at_mut(y * row);
        let above = done.get(done.len().saturating_sub(row)..).filter(|_| y > 0);
        let current = &mut current[..row];
        for x in 0..row {
            let a = if x >= 3 { current[x - 3] } else { 0 };
            let b = above.map_or(0, |p| p[x]);
            let c = if x >= 3 {
                above.map_or(0, |p| p[x - 3])
            } else {
                0
            };
            let predicted = match filter {
                0 => 0,
                1 => a,
                2 => b,
                3 => ((u16::from(a) + u16::from(b)) / 2) as u8,
                4 => paeth(a, b, c),
                _ => {
                    return Err(PngError::Filter {
                        row: y as u32,
                        filter,
                    });
                }
            };
            current[x] = line[x + 1].wrapping_add(predicted);
        }
    }
    Ok(out)
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = i16::from(a) + i16::from(b) - i16::from(c);
    let pa = (p - i16::from(a)).abs();
    let pb = (p - i16::from(b)).abs();
    let pc = (p - i16::from(c)).abs();
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

/// The CRC-32 of PNG (ISO 3309, reflected polynomial 0xEDB88320) over the
/// chunk type and the body.
fn crc32(kind: &[u8; 4], body: &[u8]) -> u32 {
    let mut crc = !0_u32;
    for &byte in kind.iter().chain(body) {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(width: u32, height: u32) -> RgbImage {
        let bytes = (0..width * height * 3)
            .map(|i| (i * 7 % 251) as u8)
            .collect();
        RgbImage::from_rgb(width, height, bytes).unwrap()
    }

    #[test]
    fn round_trip() {
        for (w, h) in [(1, 1), (2, 1), (7, 5), (64, 3)] {
            let image = gradient(w, h);
            assert_eq!(
                decode_png(&encode_png(&image).unwrap()),
                Ok(image),
                "{w}x{h}"
            );
        }
    }

    /// The CRC of the IEND chunk is a fixed value of the standard.
    #[test]
    fn the_crc_is_the_one_of_the_standard() {
        assert_eq!(crc32(b"IEND", &[]), 0xAE42_6082);
        let file = encode_png(&gradient(1, 1)).unwrap();
        assert_eq!(
            &file[file.len() - 12..],
            &[0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82]
        );
    }

    /// A file that another tool saves with each row filter, in two IDAT
    /// chunks and with an ancillary chunk, reads as the same pixels.
    #[test]
    fn every_filter_and_split_data_decode() {
        let image = gradient(5, 5);
        let row = 15;
        let pixels = image.bytes();
        let mut raw = Vec::new();
        for y in 0..5 {
            let filter = y as u8;
            raw.push(filter);
            for x in 0..row {
                let at = |yy: usize, xx: usize| pixels[yy * row + xx];
                let a = if x >= 3 { at(y, x - 3) } else { 0 };
                let b = if y > 0 { at(y - 1, x) } else { 0 };
                let c = if x >= 3 && y > 0 { at(y - 1, x - 3) } else { 0 };
                let predicted = match filter {
                    0 => 0,
                    1 => a,
                    2 => b,
                    3 => ((u16::from(a) + u16::from(b)) / 2) as u8,
                    _ => paeth(a, b, c),
                };
                raw.push(at(y, x).wrapping_sub(predicted));
            }
        }
        let data = miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6);
        let (first, second) = data.split_at(data.len() / 2);
        let mut file = SIGNATURE.to_vec();
        let mut header = Vec::new();
        header.extend_from_slice(&5_u32.to_be_bytes());
        header.extend_from_slice(&5_u32.to_be_bytes());
        header.extend_from_slice(&[8, COLOR_RGB, 0, 0, 0]);
        push_chunk(&mut file, *b"IHDR", &header).unwrap();
        push_chunk(&mut file, *b"tEXt", b"Comment\0any").unwrap();
        push_chunk(&mut file, *b"IDAT", first).unwrap();
        push_chunk(&mut file, *b"IDAT", second).unwrap();
        push_chunk(&mut file, *b"IEND", &[]).unwrap();
        assert_eq!(decode_png(&file), Ok(image));
    }

    #[test]
    fn errors_name_the_fault() {
        let good = encode_png(&gradient(2, 2)).unwrap();
        assert_eq!(decode_png(b"P6\n1 1\n255\n"), Err(PngError::Signature));
        assert_eq!(
            decode_png(&good[..good.len() - 3]),
            Err(PngError::Truncated {
                offset: good.len() - 12
            })
        );
        let mut bad_crc = good.clone();
        let last = bad_crc.len() - 1;
        bad_crc[last] ^= 1;
        assert!(matches!(
            decode_png(&bad_crc),
            Err(PngError::Crc { ref kind, .. }) if kind == "IEND"
        ));
        let mut no_end = good.clone();
        no_end.truncate(good.len() - 12);
        assert_eq!(decode_png(&no_end), Err(PngError::Incomplete));

        let header = |depth: u8, color: u8| {
            let mut h = Vec::new();
            h.extend_from_slice(&1_u32.to_be_bytes());
            h.extend_from_slice(&1_u32.to_be_bytes());
            h.extend_from_slice(&[depth, color, 0, 0, 0]);
            let mut f = SIGNATURE.to_vec();
            push_chunk(&mut f, *b"IHDR", &h).unwrap();
            f
        };
        let mut empty = encode_png(&gradient(0, 4)).unwrap();
        assert_eq!(decode_png(&empty), Err(PngError::Header));
        empty = encode_png(&gradient(4, 0)).unwrap();
        assert_eq!(decode_png(&empty), Err(PngError::Header));
        assert_eq!(
            decode_png(&header(16, COLOR_RGB)),
            Err(PngError::Format {
                bit_depth: 16,
                color_type: COLOR_RGB,
                interlace: 0
            })
        );
        let mut palette = header(8, COLOR_RGB);
        push_chunk(&mut palette, *b"PLTE", &[0, 0, 0]).unwrap();
        assert_eq!(
            decode_png(&palette),
            Err(PngError::Critical {
                kind: "PLTE".to_owned()
            })
        );

        let mut short = header(8, COLOR_RGB);
        push_chunk(
            &mut short,
            *b"IDAT",
            &miniz_oxide::deflate::compress_to_vec_zlib(&[0, 1, 2], 6),
        )
        .unwrap();
        push_chunk(&mut short, *b"IEND", &[]).unwrap();
        assert!(matches!(
            decode_png(&short),
            Err(PngError::Inflate { need: 4, .. })
        ));

        let mut filter = header(8, COLOR_RGB);
        push_chunk(
            &mut filter,
            *b"IDAT",
            &miniz_oxide::deflate::compress_to_vec_zlib(&[5, 1, 2, 3], 6),
        )
        .unwrap();
        push_chunk(&mut filter, *b"IEND", &[]).unwrap();
        assert_eq!(
            decode_png(&filter),
            Err(PngError::Filter { row: 0, filter: 5 })
        );
    }

    #[test]
    fn a_chunk_longer_than_the_standard_allows_is_an_error() {
        assert_eq!(chunk_length(0), Ok(0));
        assert_eq!(chunk_length(MAX_CHUNK_BYTES), Ok(0x7FFF_FFFF));
        assert_eq!(
            chunk_length(MAX_CHUNK_BYTES + 1),
            Err(PngError::ChunkTooLarge {
                bytes: MAX_CHUNK_BYTES + 1
            })
        );
    }
}
