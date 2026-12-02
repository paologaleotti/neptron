//! The screenshot of a development build: the frame thread copies or reads
//! the pixels at a frame boundary, and the socket thread encodes the PNG
//! file. The frame thread never encodes and never writes a file.

use std::sync::mpsc::SyncSender;

use neptron_backend::{OutputPicture, ReadError};
use neptron_ipc::{ErrorBody, ErrorCode, Screenshot, Stage};

use super::Answer;

/// The frames that a screenshot of the output waits for a present that
/// reaches the display. The menu and a running game present every frame,
/// so only a run with no output (no mode, a blanked display) waits this
/// long.
pub const SHOT_FRAMES_MAX: u32 = 120;

/// Pixels that the frame thread took, before the PNG encoding.
#[derive(Debug)]
pub struct Picture {
    stage: Stage,
    width: u32,
    height: u32,
    /// XRGB8888, little-endian, rows from the top, no padding.
    xrgb: Vec<u8>,
}

/// A screenshot of the output that waits for the next present.
pub(super) struct PendingShot {
    pub(super) answer: SyncSender<Answer>,
    pub(super) frames_left: u32,
}

impl Picture {
    /// The UI canvas: `pitch` bytes a row in `bytes`, XRGB8888. Copies
    /// the rows, so the canvas can change after the call.
    pub fn of_canvas(width: u32, height: u32, pitch: usize, bytes: &[u8]) -> Self {
        let row = width as usize * 4;
        let mut xrgb = Vec::with_capacity(row * height as usize);
        for line in bytes.chunks(pitch).take(height as usize) {
            xrgb.extend_from_slice(line.get(..row).unwrap_or(line));
        }
        Self {
            stage: Stage::Ui,
            width,
            height,
            xrgb,
        }
    }

    /// The picture that the display read.
    pub fn of_output(picture: OutputPicture) -> Self {
        Self {
            stage: Stage::Output,
            width: picture.width,
            height: picture.height,
            xrgb: picture.pixels,
        }
    }

    /// The reply: the pixels as a PNG file. It runs on the socket thread.
    ///
    /// # Errors
    ///
    /// `failed` when the picture cannot be a PNG file.
    pub fn encode(&self) -> Result<Screenshot, ErrorBody> {
        let rgb: Vec<u8> = self
            .xrgb
            .chunks_exact(4)
            .flat_map(|p| [p[2], p[1], p[0]])
            .collect();
        let png = neptron_ui::png::encode(self.width, self.height, &rgb)
            .map_err(|e| ErrorBody::new(ErrorCode::Failed, e.to_string()))?;
        Ok(Screenshot {
            stage: self.stage,
            width: self.width,
            height: self.height,
            png,
        })
    }
}

/// The error of a read that gave no picture.
pub fn read_error(error: &ReadError) -> ErrorBody {
    match error {
        ReadError::Unsupported => ErrorBody::new(ErrorCode::Unavailable, error.to_string()),
        ReadError::Failed { .. } => ErrorBody::new(ErrorCode::Failed, error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_canvas_copy_drops_the_row_padding_and_encodes_rgb() {
        // Two rows of one pixel, 8 bytes a row: red, then blue.
        let bytes = [0, 0, 0xFF, 0xFF, 9, 9, 9, 9, 0xFF, 0, 0, 0xFF, 9, 9, 9, 9];
        let picture = Picture::of_canvas(1, 2, 8, &bytes);
        assert_eq!(picture.xrgb, [0, 0, 0xFF, 0xFF, 0xFF, 0, 0, 0xFF]);
        let shot = picture.encode().unwrap();
        assert_eq!((shot.stage, shot.width, shot.height), (Stage::Ui, 1, 2));
        assert_eq!(&shot.png[1..4], b"PNG");
    }

    #[test]
    fn an_empty_picture_is_a_failure_and_a_read_error_keeps_its_kind() {
        let empty = Picture::of_output(OutputPicture {
            width: 0,
            height: 0,
            pixels: Vec::new(),
        });
        assert_eq!(empty.encode().unwrap_err().code, ErrorCode::Failed);
        assert_eq!(
            read_error(&ReadError::Unsupported).code,
            ErrorCode::Unavailable
        );
        let failed = read_error(&ReadError::Failed {
            reason: "GL_OUT_OF_MEMORY".to_owned(),
        });
        assert_eq!(failed.code, ErrorCode::Failed);
        assert!(failed.message.contains("GL_OUT_OF_MEMORY"));
    }
}
