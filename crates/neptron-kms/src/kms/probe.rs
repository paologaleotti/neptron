//! The forced probe of the connector in use, on a second descriptor of the
//! display's open file, so that another thread can own it.

use drm::control::{Device as ControlDevice, connector};

use super::KmsError;
use super::device::Card;
use super::display::KmsDisplay;
use crate::{ConnectorProbe, ProbeError, ProbedStatus};

/// The forced probe of the connector that a [`KmsDisplay`] drives. It is
/// `Send`, so the thread that watches the display can own it.
///
/// The descriptor shares the open file of the display, so it is the DRM
/// master while the display is. The kernel turns a forced probe of a
/// client that is not the master into a plain read of the state of the
/// last probe, with no error.
pub struct KmsConnectorProbe {
    card: Card,
    handle: connector::Handle,
    name: String,
}

impl KmsDisplay {
    /// A forced probe of the connector in use, for another thread.
    ///
    /// # Errors
    ///
    /// [`KmsError::Io`] when the descriptor cannot be duplicated.
    pub fn connector_probe(&self) -> Result<KmsConnectorProbe, KmsError> {
        let handle = drm::control::from_u32(self.objects.connector).ok_or(KmsError::Io {
            operation: "name the connector for its probe",
            source: std::io::Error::from(std::io::ErrorKind::InvalidData),
        })?;
        Ok(KmsConnectorProbe {
            card: Card::shared(self.card.duplicate()?),
            handle,
            name: self.objects.connector_name.clone(),
        })
    }
}

impl ConnectorProbe for KmsConnectorProbe {
    fn connector(&self) -> &str {
        &self.name
    }

    fn probe(&mut self) -> Result<ProbedStatus, ProbeError> {
        let info = self
            .card
            .get_connector(self.handle, true)
            .map_err(|e| ProbeError::of_call(&self.name, &e))?;
        Ok(match info.state() {
            connector::State::Connected => ProbedStatus::Connected,
            connector::State::Disconnected => ProbedStatus::Disconnected,
            connector::State::Unknown => ProbedStatus::Unknown,
        })
    }
}

impl std::fmt::Debug for KmsConnectorProbe {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KmsConnectorProbe")
            .field("connector", &self.name)
            .finish_non_exhaustive()
    }
}
