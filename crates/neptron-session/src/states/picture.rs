//! The picture of a state: the last picture of the game, scaled by nearest
//! pixel into the 64 by 48 box, as RGB565. Pure.

use neptron_types::{Frame, PixelFormat};

use super::format::{STATE_PICTURE_HEIGHT_PX, STATE_PICTURE_WIDTH_PX, StatePicture};

/// Scales `frame` into `out`, a picture of the size of a state picture.
/// A frame whose bytes are shorter than its size says gives black where
/// the bytes are missing.
pub fn scale_picture(frame: &Frame<'_>, out: &mut StatePicture) {
    let (w, h) = (STATE_PICTURE_WIDTH_PX, STATE_PICTURE_HEIGHT_PX);
    out.width = w;
    out.height = h;
    out.pixels.clear();
    let bytes = frame.format.bytes_per_pixel();
    for y in 0..usize::from(h) {
        let sy = y * usize::from(frame.height) / usize::from(h);
        for x in 0..usize::from(w) {
            let sx = x * usize::from(frame.width) / usize::from(w);
            let at = sy * frame.pitch + sx * bytes;
            let pixel = frame
                .data
                .get(at..at + bytes)
                .map_or(0, |p| rgb565(p, frame.format));
            out.pixels.push(pixel);
        }
    }
}

fn rgb565(p: &[u8], format: PixelFormat) -> u16 {
    match format {
        PixelFormat::Rgb565 => u16::from_le_bytes([p[0], p[1]]),
        PixelFormat::Xrgb1555 => {
            let v = u16::from_le_bytes([p[0], p[1]]);
            let (r, g, b) = ((v >> 10) & 0x1F, (v >> 5) & 0x1F, v & 0x1F);
            (r << 11) | (((g << 1) | (g >> 4)) << 5) | b
        }
        PixelFormat::Xrgb8888 => {
            let (b, g, r) = (u16::from(p[0]), u16::from(p[1]), u16::from(p[2]));
            ((r >> 3) << 11) | ((g >> 2) << 5) | (b >> 3)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_is_scaled_into_the_box_by_nearest_pixel() {
        // 128x96 XRGB8888: the left half red, the right half blue.
        let (w, h) = (128usize, 96usize);
        let mut data = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let px = if x < w / 2 {
                    [0, 0, 0xFF, 0]
                } else {
                    [0xFF, 0, 0, 0]
                };
                data[(y * w + x) * 4..][..4].copy_from_slice(&px);
            }
        }
        let frame = Frame {
            data: &data,
            width: 128,
            height: 96,
            pitch: w * 4,
            format: PixelFormat::Xrgb8888,
        };
        let mut picture = StatePicture::black();
        scale_picture(&frame, &mut picture);
        assert_eq!(picture.pixels.len(), 64 * 48);
        assert_eq!(picture.pixels[0], 0xF800);
        assert_eq!(picture.pixels[31], 0xF800);
        assert_eq!(picture.pixels[32], 0x001F);
        assert_eq!(picture.pixels[64 * 48 - 1], 0x001F);
    }

    #[test]
    fn every_format_gives_rgb565_and_a_short_frame_gives_black() {
        let white_1555 = 0x7FFFu16.to_le_bytes();
        let frame = Frame {
            data: &white_1555,
            width: 1,
            height: 1,
            pitch: 2,
            format: PixelFormat::Xrgb1555,
        };
        let mut picture = StatePicture::black();
        scale_picture(&frame, &mut picture);
        assert!(picture.pixels.iter().all(|&p| p == 0xFFFF));
        let short = Frame {
            data: &[1, 2],
            width: 4,
            height: 4,
            pitch: 8,
            format: PixelFormat::Rgb565,
        };
        scale_picture(&short, &mut picture);
        assert_eq!(picture.pixels[0], 0x0201);
        assert_eq!(picture.pixels[64 * 48 - 1], 0);
    }
}
