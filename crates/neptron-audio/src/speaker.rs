//! The PC speaker, or any input device that plays a tone: the event
//! `EV_SND`, `SND_TONE` of the Linux input layer, written to the event
//! device of the input device. The value is the tone in hertz; 0 stops it.
//!
//! The devices are found in sysfs by their capability, not by name. On
//! the PC image only `pcspkr` has it: the HDA beep device of a codec
//! (`CONFIG_SND_HDA_INPUT_BEEP`) is off. The interface is plain file I/O:
//! no `ioctl`, no library, no `unsafe`. The open and the write of an event
//! device do not block in the kernel (`evdev_write`); the crate has no
//! `O_NONBLOCK` constant to make that sure, so it is an assumption.
//!
//! `pcspkr` plays until it gets 0, and closing its file does not stop it.
//! So a process that ends in a beep (an abort, a kill) leaves the tone
//! on: the start of the frontend stops every tone device once
//! ([`silence_tone_devices`]).

use std::fs::File;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use crate::{BeepError, ToneDevice};

/// The event type of a sound event (`EV_SND`, `linux/input-event-codes.h`).
pub const EV_SND: u16 = 0x12;

/// The sound code of a tone in hertz (`SND_TONE`), and its bit in the
/// `capabilities/snd` bitmap of sysfs.
pub const SND_TONE: u16 = 0x02;

/// The bytes of one `struct input_event`: the time as two `long` values,
/// then the type, the code and the value. A `long` of Linux has the size
/// of a pointer: 24 bytes on the 64-bit images.
pub const INPUT_EVENT_BYTES: usize = 2 * size_of::<usize>() + 8;

/// A tone device open for writing: the PC speaker, or another input
/// device with the capability [`SND_TONE`].
#[derive(Debug)]
pub struct PcSpeaker {
    path: PathBuf,
    file: File,
}

impl PcSpeaker {
    /// Opens the event device at `path` for writing.
    ///
    /// # Errors
    ///
    /// [`BeepError::Open`] with the path.
    pub fn open(path: &Path) -> Result<Self, BeepError> {
        // Append keeps every event when a test gives a plain file; an event
        // device ignores it. No create: a missing device stays missing.
        let file = std::fs::OpenOptions::new()
            .append(true)
            .open(path)
            .map_err(|source| BeepError::Open {
                path: path.to_owned(),
                source,
            })?;
        Ok(Self {
            path: path.to_owned(),
            file,
        })
    }

    /// The event device.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl ToneDevice for PcSpeaker {
    fn label(&self) -> String {
        self.path.display().to_string()
    }

    fn set_tone(&mut self, freq_hz: u32) -> Result<(), BeepError> {
        // The event device takes a whole event in one write, and its write
        // does not block.
        self.file
            .write_all(&tone_event(freq_hz))
            .map_err(|source| BeepError::Write {
                path: self.path.clone(),
                freq_hz,
                source,
            })
    }
}

/// True when `snd`, the text of a `capabilities/snd` file of sysfs, has
/// the bit of [`SND_TONE`]. The file is a bitmap in hex words, the last
/// word holding bit 0.
pub fn has_tone(snd: &str) -> bool {
    snd.split_whitespace()
        .last()
        .and_then(|word| u64::from_str_radix(word, 16).ok())
        .is_some_and(|bits| bits & (1 << SND_TONE) != 0)
}

/// The event that plays `freq_hz`, or stops the tone at 0. The time is
/// zero: the kernel takes its own time for an event that user space
/// writes. A tone above `i32::MAX` hertz is sent as `i32::MAX`, which the
/// driver takes as a stop.
pub fn tone_event(freq_hz: u32) -> [u8; INPUT_EVENT_BYTES] {
    let value = i32::try_from(freq_hz).unwrap_or(i32::MAX);
    let mut event = [0; INPUT_EVENT_BYTES];
    let (_time, rest) = event.split_at_mut(2 * size_of::<usize>());
    let (kind, rest) = rest.split_at_mut(2);
    let (code, value_bytes) = rest.split_at_mut(2);
    kind.copy_from_slice(&EV_SND.to_ne_bytes());
    code.copy_from_slice(&SND_TONE.to_ne_bytes());
    value_bytes.copy_from_slice(&value.to_ne_bytes());
    event
}

/// The event devices under `dev` whose input device plays a tone, from
/// the input class of sysfs under `sysfs`, in name order. A folder that
/// does not read gives none.
pub fn tone_devices(sysfs: &Path, dev: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(sysfs.join(INPUT_CLASS)) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            if !name.starts_with(EVENT_PREFIX) {
                return None;
            }
            let snd = std::fs::read_to_string(entry.path().join(SND_CAPABILITIES)).ok()?;
            has_tone(&snd).then(|| dev.join(INPUT_DEV).join(&name))
        })
        .collect();
    found.sort();
    found
}

/// Finds and opens the tone devices ([`tone_devices`]). Returns the
/// devices that opened, and one log line for each that did not, or one
/// line when there is none: a machine with no PC speaker, such as a
/// Raspberry Pi, is not an error.
pub fn open_tone_devices(sysfs: &Path, dev: &Path) -> (Vec<PcSpeaker>, Vec<String>) {
    let paths = tone_devices(sysfs, dev);
    if paths.is_empty() {
        return (
            Vec::new(),
            vec!["the beep has no tone device (no PC speaker)".to_owned()],
        );
    }
    let mut opened = Vec::with_capacity(paths.len());
    let mut log = Vec::new();
    for path in paths {
        match PcSpeaker::open(&path) {
            Ok(speaker) => opened.push(speaker),
            Err(e) => log.push(format!("the beep skips a tone device: {e}")),
        }
    }
    (opened, log)
}

/// Writes the stop (0) once to every tone device ([`tone_devices`]), for
/// a tone that an earlier process left on. Gives one log line for each
/// device that does not take it; a machine with no tone device gives none.
/// It reads the input class of sysfs once and writes one event to each
/// tone device, with no wait.
pub fn silence_tone_devices(sysfs: &Path, dev: &Path) -> Vec<String> {
    tone_devices(sysfs, dev)
        .iter()
        .filter_map(|path| {
            PcSpeaker::open(path)
                .and_then(|mut speaker| speaker.set_tone(0))
                .err()
                .map(|e| format!("a tone device may still sound: {e}"))
        })
        .collect()
}

/// Where sysfs lists the input devices, under its root.
const INPUT_CLASS: &str = "class/input";
/// The event devices, under the root of the device files.
const INPUT_DEV: &str = "input";
/// The names of the event devices in sysfs and in the device files.
const EVENT_PREFIX: &str = "event";
/// The sound capabilities of an event device, under its sysfs folder.
const SND_CAPABILITIES: &str = "device/capabilities/snd";

#[cfg(test)]
mod tests;
