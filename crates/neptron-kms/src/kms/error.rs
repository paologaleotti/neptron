use std::io;

use neptron_backend::DisplayError;
use neptron_gfx::gles::GlesError;

use crate::{CardListError, CardPlanError, ChoiceError, OtherCrtcsError};

/// An error while the display opens.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum KmsError {
    /// `NEPTRON_DRM_FD` is not set or not a list of display cards.
    #[error("NEPTRON_DRM_FD {value:?}: {reason}")]
    Env {
        /// The value, or an empty text when the variable is not set.
        value: String,
        /// What is wrong with it.
        #[source]
        reason: CardListError,
    },
    /// The launcher does not hold the card of the chosen connector.
    #[error("NEPTRON_DRM_FD {value:?}: {reason}")]
    CardPlan {
        /// The value of the variable.
        value: String,
        /// Why no card of the list fits.
        #[source]
        reason: CardPlanError,
    },
    /// The descriptor is not open.
    #[error("descriptor {fd} is not open")]
    NotOpen {
        /// The descriptor number.
        fd: i32,
    },
    /// The number names standard input, output or error, which other code
    /// owns.
    #[error("descriptor {fd} is a standard stream, not a DRM device from the launcher")]
    StandardFd {
        /// The descriptor number.
        fd: i32,
    },
    /// The launcher's descriptor was taken before in this process.
    #[error("descriptor {fd} from NEPTRON_DRM_FD was taken before; it has one owner")]
    LauncherFdTaken {
        /// The descriptor number.
        fd: i32,
    },
    /// The descriptor is not a DRM device.
    #[error("the descriptor is not a DRM device: {reason}")]
    NotDrm {
        /// What is wrong with it.
        reason: String,
    },
    /// A DRM call failed.
    #[error("cannot {operation}: {source}")]
    Io {
        /// What the backend was doing.
        operation: &'static str,
        /// The kernel error.
        #[source]
        source: io::Error,
    },
    /// No connector can be chosen.
    #[error(transparent)]
    Choice(#[from] ChoiceError),
    /// No CRTC can drive the connector.
    #[error("no free CRTC can drive {connector}")]
    NoCrtc {
        /// The connector name.
        connector: String,
    },
    /// The CRTC of the connector drives another connector too, which would
    /// get the same modes.
    #[error("the CRTC of {connector} also drives {other}, which would get the same modes")]
    SharedCrtc {
        /// The chosen connector.
        connector: String,
        /// The other connector on the same CRTC.
        other: String,
    },
    /// Another CRTC of the chosen card stays on, so the first commit
    /// would drive a second connector beside the chosen one.
    #[error(transparent)]
    OtherCrtcs(#[from] OtherCrtcsError),
    /// No free primary plane can feed the CRTC.
    #[error("no free primary plane can feed CRTC {crtc}")]
    NoPrimaryPlane {
        /// The CRTC object id.
        crtc: u32,
    },
    /// A DRM object lacks an atomic property the backend needs.
    #[error("the {object} has no {name} property; atomic modesetting needs it")]
    MissingProperty {
        /// The kind of object.
        object: &'static str,
        /// The property name.
        name: &'static str,
    },
    /// Writeback is asked for and the device has no writeback connector.
    #[error("the device has no writeback connector")]
    NoWriteback,
    /// The buffer size is zero or above the GPU limits.
    #[error(
        "buffers of {width}x{height} are not possible: each side must be 1 to the GPU limit \
         of {max_width}x{max_height}"
    )]
    BufferSize {
        /// The asked width, in pixels.
        width: u16,
        /// The asked height, in lines.
        height: u16,
        /// `GpuCaps::max_width`.
        max_width: u16,
        /// `GpuCaps::max_height`.
        max_height: u16,
    },
    /// A GBM call failed.
    #[error("{operation} failed: {reason}")]
    Gbm {
        /// The GBM call.
        operation: &'static str,
        /// The error.
        reason: String,
    },
    /// The renderer cannot start on the GBM surface.
    #[error("the renderer cannot start on the GBM surface: {0}")]
    Renderer(#[from] GlesError),
    /// The first buffer of the surface cannot be drawn or cannot become a
    /// framebuffer.
    #[error("the first scanout framebuffer: {0}")]
    FirstFramebuffer(DisplayError),
    /// The open with linear buffers failed, and the second open with the
    /// layouts of the plane failed too.
    #[error("{second} (the open with linear scanout buffers failed first: {first})")]
    LinearRetry {
        /// The error of the open with linear buffers.
        first: Box<KmsError>,
        /// The error of the second open.
        #[source]
        second: Box<KmsError>,
    },
}

impl KmsError {
    /// The error of the last open: the second one of a
    /// [`LinearRetry`](KmsError::LinearRetry), else this one. The caller
    /// decides its exit from it.
    pub fn last_open(&self) -> &KmsError {
        match self {
            KmsError::LinearRetry { second, .. } => second.last_open(),
            other => other,
        }
    }

    pub(super) fn io(operation: &'static str) -> impl FnOnce(io::Error) -> KmsError {
        move |source| KmsError::Io { operation, source }
    }
}
