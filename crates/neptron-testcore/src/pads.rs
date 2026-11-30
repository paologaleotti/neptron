//! The controllers of a script with the setup line `controllers`: the
//! types that the core announces, and the report of what it reads.

#![forbid(unsafe_code)]

use std::ffi::CStr;
use std::fmt;

use neptron_libretro_sys::{RETRO_DEVICE_ANALOG, RETRO_DEVICE_JOYPAD, RETRO_DEVICE_TYPE_SHIFT};

/// The device id of the analog pad of the test core:
/// `RETRO_DEVICE_SUBCLASS(RETRO_DEVICE_ANALOG, 0)`, as a core numbers its
/// DualShock.
pub const TEST_DUALSHOCK: u32 = (1 << RETRO_DEVICE_TYPE_SHIFT) | RETRO_DEVICE_ANALOG;

/// The ports that the core announces types for.
pub const CONTROLLER_PORTS: usize = 4;

/// The types that each announced port lists, in order: the plain pad and
/// the analog pad.
pub const CONTROLLER_TYPES: [(&CStr, u32); 2] = [
    (c"Test pad", RETRO_DEVICE_JOYPAD),
    (c"Test DualShock", TEST_DUALSHOCK),
];

/// What the core read on port 0 in one frame: the device the port got,
/// the travel of the two triggers through
/// `RETRO_DEVICE_INDEX_ANALOG_BUTTON`, and the left stick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InputReport {
    /// The device of `retro_set_controller_port_device` for port 0.
    pub device: u32,
    /// The travel of L2.
    pub l2: i16,
    /// The travel of R2.
    pub r2: i16,
    /// The left stick, x.
    pub left_x: i16,
    /// The left stick, y.
    pub left_y: i16,
}

impl fmt::Display for InputReport {
    /// The log line of the report, for example
    /// `input device 261 l2 9000 r2 0 lx 0 ly -20000`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "input device {} l2 {} r2 {} lx {} ly {}",
            self.device, self.l2, self.r2, self.left_x, self.left_y
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_line_names_each_value() {
        let report = InputReport {
            device: TEST_DUALSHOCK,
            l2: 9_000,
            r2: 0,
            left_x: 0,
            left_y: -20_000,
        };
        assert_eq!(
            report.to_string(),
            "input device 261 l2 9000 r2 0 lx 0 ly -20000"
        );
    }
}
