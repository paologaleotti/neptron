//! The power button of a Raspberry Pi 5: a `gpio-keys` input device named
//! `pwr_button` that sends `KEY_POWER`. A press stops the frontend as a
//! stop signal does, so the game's save RAM is written, and the launcher
//! then powers the machine off through its power path. The firmware
//! starts the board again at the next press.
//!
//! The launcher reads the device in the loop that watches the frontend,
//! with no thread: a poll with no wait, then one read of the events that
//! wait.

use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use rustix::event::{PollFd, PollFlags, Timespec, poll};

/// The input class folder of sysfs.
pub const INPUT_CLASS: &str = "/sys/class/input";

/// The folder of the input device nodes.
pub const INPUT_DIR: &str = "/dev/input";

/// The name of the power button device of a Raspberry Pi 5 in its device
/// tree.
pub const BUTTON_NAME: &str = "pwr_button";

/// The event type of a key.
const EV_KEY: u16 = 1;
/// The key code of the power button.
const KEY_POWER: u16 = 116;
/// The value of a key event for a press; 0 is a release, 2 a repeat.
const KEY_PRESSED: i32 = 1;

/// The events one read takes at most. More wait for the next look.
const EVENTS_PER_READ: usize = 16;

/// The size of one `struct input_event` on this machine: a `timeval` of
/// two words, the type and the code (two bytes each) and the value (four
/// bytes).
const EVENT_BYTES: usize = 2 * std::mem::size_of::<usize>() + 8;

/// The node of the power button: the `eventN` folder of `class` whose
/// `device/name` is [`BUTTON_NAME`], under `dev`. `None` when no device
/// has that name: the machine is no Pi 5.
pub fn find(class: &Path, dev: &Path) -> Option<PathBuf> {
    let mut names: Vec<String> = std::fs::read_dir(class)
        .ok()?
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.starts_with("event"))
        .collect();
    names.sort();
    names.into_iter().find_map(|name| {
        let device = std::fs::read_to_string(class.join(&name).join("device/name")).ok()?;
        (device.trim_end() == BUTTON_NAME).then(|| dev.join(name))
    })
}

/// True when `bytes`, whole input events of `event_bytes` each, hold a
/// press of `KEY_POWER`. A part of an event at the end is ignored.
pub fn has_power_press(bytes: &[u8], event_bytes: usize) -> bool {
    let Some(words) = event_bytes.checked_sub(8) else {
        return false;
    };
    bytes.chunks_exact(event_bytes).any(|event| {
        let field = &event[words..];
        let kind = u16::from_ne_bytes([field[0], field[1]]);
        let code = u16::from_ne_bytes([field[2], field[3]]);
        let value = i32::from_ne_bytes([field[4], field[5], field[6], field[7]]);
        kind == EV_KEY && code == KEY_POWER && value == KEY_PRESSED
    })
}

/// The open power button.
#[derive(Debug)]
pub struct PowerButton {
    file: File,
    path: PathBuf,
}

impl PowerButton {
    /// Opens the device at `path` for reading.
    ///
    /// # Errors
    ///
    /// The open of the node failed.
    pub fn open(path: PathBuf) -> io::Result<Self> {
        let file = File::open(&path)?;
        Ok(Self { file, path })
    }

    /// The node of the device.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// True when a press waits on the device. It never blocks: with no
    /// event it returns at once.
    ///
    /// # Errors
    ///
    /// The poll or the read failed.
    pub fn pressed(&mut self) -> io::Result<bool> {
        let mut fds = [PollFd::new(&self.file, PollFlags::IN)];
        let no_wait = Timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        if poll(&mut fds, Some(&no_wait))? == 0 {
            return Ok(false);
        }
        let mut buffer = [0u8; EVENTS_PER_READ * EVENT_BYTES];
        let read = self.file.read(&mut buffer)?;
        Ok(has_power_press(&buffer[..read], EVENT_BYTES))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(kind: u16, code: u16, value: i32) -> Vec<u8> {
        let mut bytes = vec![0u8; EVENT_BYTES - 8];
        bytes.extend(kind.to_ne_bytes());
        bytes.extend(code.to_ne_bytes());
        bytes.extend(value.to_ne_bytes());
        bytes
    }

    #[test]
    fn only_a_press_of_key_power_counts() {
        let press = event(EV_KEY, KEY_POWER, KEY_PRESSED);
        let release = event(EV_KEY, KEY_POWER, 0);
        let sync = event(0, 0, 0);
        assert!(has_power_press(&press, EVENT_BYTES));
        assert!(!has_power_press(&release, EVENT_BYTES));
        assert!(!has_power_press(&event(EV_KEY, KEY_POWER, 2), EVENT_BYTES));
        assert!(!has_power_press(
            &event(EV_KEY, 28, KEY_PRESSED),
            EVENT_BYTES
        ));
        assert!(!has_power_press(
            &event(4, KEY_POWER, KEY_PRESSED),
            EVENT_BYTES
        ));
        let mut both = [sync.clone(), release, press.clone(), sync].concat();
        assert!(has_power_press(&both, EVENT_BYTES));
        both.truncate(EVENT_BYTES * 2 + 3);
        assert!(!has_power_press(&both, EVENT_BYTES), "a part of a press");
        assert!(!has_power_press(&[], EVENT_BYTES));
    }

    #[test]
    fn the_button_is_the_event_device_with_its_name() {
        let root = std::env::temp_dir().join(format!("neptron-button-{}", std::process::id()));
        // A folder of an earlier run with the same id; absence is fine.
        let _ = std::fs::remove_dir_all(&root);
        let class = root.join("class");
        for (event, name) in [
            ("event0", "Logitech USB Keyboard"),
            ("event3", "pwr_button"),
        ] {
            std::fs::create_dir_all(class.join(event).join("device")).expect("device");
            std::fs::write(class.join(event).join("device/name"), format!("{name}\n"))
                .expect("name");
        }
        std::fs::create_dir_all(class.join("input5")).expect("not an event node");
        let dev = Path::new("/dev/input");
        assert_eq!(find(&class, dev), Some(dev.join("event3")));
        std::fs::write(class.join("event3/device/name"), "gpio-keys\n").expect("other");
        assert_eq!(find(&class, dev), None);
        assert_eq!(find(&root.join("missing"), dev), None);
        std::fs::remove_dir_all(&root).expect("clean");
    }

    #[test]
    fn a_press_written_to_the_device_is_read_once() {
        let path = std::env::temp_dir().join(format!("neptron-button-node-{}", std::process::id()));
        std::fs::write(&path, event(EV_KEY, KEY_POWER, KEY_PRESSED)).expect("node");
        let mut button = PowerButton::open(path.clone()).expect("open");
        assert_eq!(button.path(), path);
        assert!(button.pressed().expect("read"));
        assert!(
            !button.pressed().expect("read again"),
            "the end of the file"
        );
        std::fs::remove_file(&path).expect("clean");
    }
}
