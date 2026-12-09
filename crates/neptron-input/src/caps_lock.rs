//! The Caps Lock light of every keyboard, as a cue that NEPTRON can give
//! with no picture.

use std::io;
use std::path::{Path, PathBuf};

use evdev::{Device, EventType, InputEvent as EvdevEvent, LedCode};

/// Why no Caps Lock light was set.
#[derive(Debug, thiserror::Error)]
pub enum CapsLockError {
    /// The folder of the devices cannot be read.
    #[error("cannot read {}: {source}", dir.display())]
    Folder {
        /// The folder.
        dir: PathBuf,
        /// The error of the read.
        #[source]
        source: io::Error,
    },
    /// A device cannot be opened.
    #[error("cannot open {}: {source}", path.display())]
    Open {
        /// The device node.
        path: PathBuf,
        /// The error of the open.
        #[source]
        source: io::Error,
    },
    /// The light of a device cannot be set.
    #[error("cannot set the Caps Lock light of {}: {source}", path.display())]
    Set {
        /// The device node.
        path: PathBuf,
        /// The error of the write.
        #[source]
        source: io::Error,
    },
}

/// The Caps Lock light of every input device of a folder that has one.
///
/// Each device is opened again for each change: a keyboard plugged in
/// while the light is on gets the change that turns it off. The devices
/// are not grabbed, so a reader of the keys is not disturbed.
pub struct CapsLockLights {
    dir: PathBuf,
}

impl CapsLockLights {
    /// The lights of the devices of [`crate::INPUT_DIR`].
    pub fn new() -> Self {
        Self::in_dir(crate::INPUT_DIR)
    }

    /// The lights of the devices of `dir`.
    pub fn in_dir(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// Turns the Caps Lock light of every device that has one on or off,
    /// and gives the number of lights set.
    ///
    /// # Errors
    ///
    /// [`CapsLockError::Folder`] when the folder cannot be read, or the
    /// error of the first device that failed when no light was set.
    pub fn set(&self, on: bool) -> Result<usize, CapsLockError> {
        let entries = std::fs::read_dir(&self.dir).map_err(|source| CapsLockError::Folder {
            dir: self.dir.clone(),
            source,
        })?;
        let mut set = 0;
        let mut first_error = None;
        for entry in entries.flatten() {
            let path = entry.path();
            let event_node = path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("event"));
            if !event_node {
                continue;
            }
            match set_one(&path, on) {
                Ok(true) => set += 1,
                Ok(false) => {}
                Err(e) => {
                    first_error.get_or_insert(e);
                }
            }
        }
        match (set, first_error) {
            (0, Some(e)) => Err(e),
            (set, _) => Ok(set),
        }
    }
}

impl Default for CapsLockLights {
    fn default() -> Self {
        Self::new()
    }
}

/// Sets the light of the device at `path`. False when it has no Caps
/// Lock light.
fn set_one(path: &Path, on: bool) -> Result<bool, CapsLockError> {
    let mut device = Device::open(path).map_err(|source| CapsLockError::Open {
        path: path.to_owned(),
        source,
    })?;
    let has_light = device
        .supported_leds()
        .is_some_and(|leds| leds.contains(LedCode::LED_CAPSL));
    if !has_light {
        return Ok(false);
    }
    device
        .send_events(&[EvdevEvent::new(
            EventType::LED.0,
            LedCode::LED_CAPSL.0,
            i32::from(on),
        )])
        .map_err(|source| CapsLockError::Set {
            path: path.to_owned(),
            source,
        })?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_folder_is_an_error_and_no_device_is_no_light() {
        let missing = CapsLockLights::in_dir("/nonexistent/neptron/input");
        let error = missing.set(true).expect_err("no folder");
        assert!(
            matches!(&error, CapsLockError::Folder { dir, .. } if dir.ends_with("input")),
            "{error}"
        );
        let dir = std::env::temp_dir().join(format!("neptron-caps-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("folder");
        std::fs::write(dir.join("mice"), b"").expect("a node that is no event node");
        assert!(matches!(CapsLockLights::in_dir(&dir).set(true), Ok(0)));
        // The folder is the test's own; a failed removal leaves a temp folder.
        let _ = std::fs::remove_dir_all(&dir);
    }
}
