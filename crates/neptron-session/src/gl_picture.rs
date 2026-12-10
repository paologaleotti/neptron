//! What a GL core draws: the internal resolution that the player asks for
//! and the one that the session picks, with the reason when it is lower,
//! the frame that the core gives, and the sizes it reported. The app
//! writes them to the log at launch and at each change, so a slow GPU
//! frame can be read against the picture that the GPU draws.

use std::fmt;

use neptron_video::ScaleReason;

/// The facts of the picture of a GL core.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GlPicture {
    /// The internal resolution that the player asks for
    /// (`display.internal_resolution`): 1 for native, and for a core with
    /// no such option.
    pub wanted: u8,
    /// The internal resolution `k` that the session picked and the core
    /// option asks for.
    pub scale: u8,
    /// Why `scale` is below `wanted`; `None` when it is not.
    pub reason: Option<ScaleReason>,
    /// The size of the last frame of the core, `(0, 0)` before the first.
    pub frame: (u16, u16),
    /// The scale at which the session takes that frame: `k`, or 1 for a
    /// frame that it takes as native.
    pub taken_scale: u16,
    /// The base size of the last geometry of the core
    /// (`SET_GEOMETRY` or the AV info).
    pub base: (u16, u16),
    /// The largest frame of the last AV info of the core.
    pub max: (u16, u16),
    /// The size of the image that the core draws into.
    pub image: (u16, u16),
}

impl fmt::Display for GlPicture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            wanted,
            scale,
            reason,
            frame,
            taken_scale,
            base,
            max,
            image,
        } = self;
        write!(f, "internal resolution {scale}x")?;
        match reason {
            Some(reason) => write!(f, " in place of {wanted}x ({reason})")?,
            None if wanted != scale => write!(f, " in place of {wanted}x")?,
            None => f.write_str(" as asked")?,
        }
        write!(
            f,
            ", frame {}x{} taken at {taken_scale}x, \
             base {}x{}, max {}x{}, image {}x{}",
            frame.0, frame.1, base.0, base.1, max.0, max.1, image.0, image.1,
        )
    }
}

/// The facts of the picture that the log last got.
#[derive(Debug, Default)]
pub(crate) struct GlPictureNote {
    told: Option<GlPicture>,
}

impl GlPictureNote {
    /// `now` when it differs from what the log last got, and keeps it.
    pub(crate) fn changed(&mut self, now: GlPicture) -> Option<GlPicture> {
        if self.told == Some(now) {
            return None;
        }
        self.told = Some(now);
        Some(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(frame: (u16, u16), taken_scale: u16) -> GlPicture {
        GlPicture {
            wanted: 3,
            scale: 3,
            reason: None,
            frame,
            taken_scale,
            base: (640, 480),
            max: (1_920, 1_440),
            image: (1_920, 1_440),
        }
    }

    #[test]
    fn the_first_facts_and_each_change_are_told_once() {
        let mut note = GlPictureNote::default();
        let first = picture((1_920, 1_440), 3);
        assert_eq!(note.changed(first), Some(first));
        assert_eq!(note.changed(first), None, "the same facts again");
        let native = picture((640, 480), 1);
        assert_eq!(note.changed(native), Some(native));
        assert_eq!(note.changed(native), None);
        assert_eq!(note.changed(first), Some(first), "a change back");
    }

    #[test]
    fn the_line_names_each_size() {
        assert_eq!(
            picture((1_920, 1_440), 3).to_string(),
            "internal resolution 3x as asked, frame 1920x1440 taken at 3x, \
             base 640x480, max 1920x1440, image 1920x1440"
        );
    }

    #[test]
    fn a_lower_scale_names_the_value_of_the_player_and_the_reason() {
        let lower = GlPicture {
            scale: 1,
            reason: Some(ScaleReason::Scanlines),
            ..picture((640, 480), 1)
        };
        assert_eq!(
            lower.to_string(),
            "internal resolution 1x in place of 3x (the scanlines are on), \
             frame 640x480 taken at 1x, base 640x480, max 1920x1440, image 1920x1440"
        );
        let refused = GlPicture {
            scale: 1,
            ..picture((640, 480), 1)
        };
        assert!(
            refused
                .to_string()
                .starts_with("internal resolution 1x in place of 3x, frame")
        );
    }

    #[test]
    fn native_is_as_asked() {
        let native = GlPicture {
            wanted: 1,
            scale: 1,
            ..picture((640, 480), 1)
        };
        assert!(
            native
                .to_string()
                .starts_with("internal resolution 1x as asked, frame 640x480 taken at 1x")
        );
    }
}
