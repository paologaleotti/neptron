//! The forced probe of the connector in use, behind a trait, so that the
//! caller decides when to probe and a test gives its own probe.
//!
//! A `DRM_IOCTL_MODE_GETCONNECTOR` call with `count_modes == 0` makes the
//! kernel run the driver's `fill_modes` (`drm_mode_getconnector` in
//! `drivers/gpu/drm/drm_connector.c`): it detects the connector again and
//! reads the EDID again, which updates the `status` and `edid` files of the
//! connector in sysfs. A call with a count reads the state of the last
//! probe only. The probe never changes the mode on the wire.

use std::io;

/// `ENOENT` on Linux: the kernel finds no connector of the id.
pub const ERRNO_NO_ENTRY: i32 = 2;

/// `ENODEV` on Linux: the device was unplugged (`drm_dev_unplug`), so
/// every call on its descriptor fails.
pub const ERRNO_NO_DEVICE: i32 = 19;

/// What a forced probe found on the connector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbedStatus {
    /// A display is connected.
    Connected,
    /// No display is connected.
    Disconnected,
    /// The driver cannot tell.
    Unknown,
}

/// Why a forced probe failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProbeError {
    /// The kernel has no connector of this id any more, such as a
    /// DisplayPort MST connector that went away.
    #[error("the probe of {connector} failed: the connector is gone (errno {errno})")]
    ConnectorGone {
        /// The connector name, such as `HDMI-A-1`.
        connector: String,
        /// The error number of the kernel.
        errno: i32,
    },
    /// The DRM device is gone.
    #[error("the probe of {connector} failed: the device is gone (errno {errno})")]
    DeviceGone {
        /// The connector name.
        connector: String,
        /// The error number of the kernel.
        errno: i32,
    },
    /// Any other failure of the call.
    #[error("the probe of {connector} failed: {reason}")]
    Failed {
        /// The connector name.
        connector: String,
        /// The error of the call.
        reason: String,
    },
}

impl ProbeError {
    /// The error for `error`, the failure of the probe call on
    /// `connector`.
    pub fn of_call(connector: &str, error: &io::Error) -> ProbeError {
        let connector = connector.to_owned();
        match error.raw_os_error() {
            Some(errno @ ERRNO_NO_ENTRY) => ProbeError::ConnectorGone { connector, errno },
            Some(errno @ ERRNO_NO_DEVICE) => ProbeError::DeviceGone { connector, errno },
            _ => ProbeError::Failed {
                connector,
                reason: error.to_string(),
            },
        }
    }

    /// True when no later probe of the same connector can work: the
    /// connector or the device is gone.
    pub fn is_final(&self) -> bool {
        matches!(
            self,
            ProbeError::ConnectorGone { .. } | ProbeError::DeviceGone { .. }
        )
    }
}

/// A forced probe of one connector. It can block for as long as the
/// driver needs to detect the display and read its EDID, so the caller
/// runs it off the frame thread.
pub trait ConnectorProbe: Send {
    /// The name of the connector, such as `VGA-1`.
    fn connector(&self) -> &str;

    /// Probes the connector once.
    ///
    /// # Errors
    ///
    /// [`ProbeError`] when the call fails.
    fn probe(&mut self) -> Result<ProbedStatus, ProbeError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_entry_is_a_connector_that_is_gone() {
        let error = ProbeError::of_call("DP-3", &io::Error::from_raw_os_error(ERRNO_NO_ENTRY));
        assert_eq!(
            error,
            ProbeError::ConnectorGone {
                connector: "DP-3".to_owned(),
                errno: ERRNO_NO_ENTRY
            }
        );
        assert!(error.is_final());
    }

    #[test]
    fn no_device_is_a_device_that_is_gone() {
        let error = ProbeError::of_call("VGA-1", &io::Error::from_raw_os_error(ERRNO_NO_DEVICE));
        assert_eq!(
            error,
            ProbeError::DeviceGone {
                connector: "VGA-1".to_owned(),
                errno: ERRNO_NO_DEVICE
            }
        );
        assert!(error.is_final());
    }

    #[test]
    fn another_error_can_pass_at_a_later_probe() {
        let error = ProbeError::of_call("VGA-1", &io::Error::from_raw_os_error(4));
        assert!(
            matches!(&error, ProbeError::Failed { connector, .. } if connector == "VGA-1"),
            "{error:?}"
        );
        assert!(!error.is_final());
        let error = ProbeError::of_call("VGA-1", &io::Error::other("no number"));
        assert!(!error.is_final());
    }
}
