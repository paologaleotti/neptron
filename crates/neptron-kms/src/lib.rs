//! `Display` on DRM/KMS: connector choice, atomic modeset, GBM buffers, flip
//! events. It accepts a `ValidatedMode` only.
//!
//! The pure parts (the connector rule, the kernel mode record, the plane
//! rectangles, the vblank counter and the order rules of the calls) build
//! and test on every host. The backend itself needs Linux and the `kms`
//! feature; `docs/spec/kms.md` defines it.

#[forbid(unsafe_code)]
mod caps;
#[forbid(unsafe_code)]
mod clock_read;
#[forbid(unsafe_code)]
mod connector;
#[forbid(unsafe_code)]
mod device_node;
#[forbid(unsafe_code)]
mod flip_state;
#[cfg(all(feature = "kms", target_os = "linux"))]
mod kms;
#[forbid(unsafe_code)]
mod launcher_cards;
#[forbid(unsafe_code)]
mod layout;
#[forbid(unsafe_code)]
mod mode_record;
#[forbid(unsafe_code)]
mod other_crtcs;
#[forbid(unsafe_code)]
mod probe;
// Only the Linux backend sends a request; the tests run on every host.
#[cfg_attr(not(all(feature = "kms", target_os = "linux")), allow(dead_code))]
#[forbid(unsafe_code)]
mod request;
#[forbid(unsafe_code)]
mod scanout;
#[forbid(unsafe_code)]
mod sequence;
// Only the Linux backend sets a TV standard; the tests run on every host.
#[cfg_attr(not(all(feature = "kms", target_os = "linux")), allow(dead_code))]
#[forbid(unsafe_code)]
mod tv;
#[forbid(unsafe_code)]
mod wire_mode;

pub use caps::lowered_caps;
pub use clock_read::{
    CLOCK_FILE_LIMIT_BYTES, DPI_CLOCK_FOLDER, DpiClock, DpiClockError, read_dpi_clock,
};
pub use connector::{
    ANALOG_SUBCONNECTORS, ChoiceError, ConnectorClass, ConnectorFacts, DISPLAYPORT_TYPE,
    DVI_I_TYPE, choose,
};
pub use device_node::{DRM_MAJOR, STANDARD_FD_MAX, is_drm_node, major};
pub use flip_state::FlipState;
#[cfg(all(feature = "kms", target_os = "linux"))]
pub use kms::{
    Capture, DRM_FD_ENV, FLIP_WAIT_LIMIT_MS, ForcedWalk, KmsConfig, KmsConnectorProbe, KmsDisplay,
    KmsError, WRITEBACK_WAIT_LIMIT_MS,
};
pub use launcher_cards::{
    CardListError, CardPlan, CardPlanError, CardSteps, LauncherCard, ObjectState, Opened,
    card_plan, format_launcher_cards, is_card_name, off_commit, open_in_order,
    parse_launcher_cards,
};
pub use layout::{PlaneRect, TooLarge};
pub use mode_record::{ModeRecord, ModeRecordError};
pub use other_crtcs::{
    ChosenCardSteps, OtherCrtcsError, crtcs_in, other_crtcs_off_commit, turn_off_other_crtcs,
};
pub use probe::{ConnectorProbe, ERRNO_NO_DEVICE, ERRNO_NO_ENTRY, ProbeError, ProbedStatus};
pub use scanout::{
    FORMAT_XRGB8888, FramebufferLayout, InFormatsError, LAYOUT_SURFACES_MAX, LINEAR_REFUSED_LINE,
    MOD_INVALID, MOD_LINEAR, ScanoutLayout, ScanoutStep, WALK_LINES_MAX, WALK_SURFACES_MAX,
    WalkStep, accepted_modifiers, forced_step, framebuffer_layout, is_linear, linear_modifiers,
    modifier_name, offered_modifiers, open_retry_layout, open_retry_line, push_walk_line,
    scanout_line, setting_walk_step, walk_line, walk_step,
};
pub use sequence::VblankCounter;
pub use wire_mode::{NextStep, WireMode};
