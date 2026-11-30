//! The controller types of a core (`SET_CONTROLLER_INFO`): the devices
//! that each port can take, and the one the frontend gives it.

/// The most controller types that the host keeps for one port.
pub const MAX_CONTROLLER_TYPES: usize = 64;

/// The most ports whose controller types the host reads. A core lists one
/// entry per port; the host plays on [`MAX_PORTS`](crate::MAX_PORTS) of
/// them.
pub const MAX_CONTROLLER_PORTS: usize = 16;

/// One device that a port of the core can take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControllerType {
    /// The port, from 0.
    pub port: u32,
    /// The device id, a `RETRO_DEVICE_*` value or a subclass of one.
    pub id: u32,
    /// The name of the device, as the core gives it.
    pub description: String,
}

/// The fields of one `retro_controller_description`, with its port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RawController<'a> {
    pub port: u32,
    pub id: u32,
    pub description: &'a [u8],
}

impl ControllerType {
    pub(crate) fn from_raw(raw: &RawController<'_>) -> Self {
        Self {
            port: raw.port,
            id: raw.id,
            description: String::from_utf8_lossy(raw.description).into_owned(),
        }
    }
}
