//! GPU and board detection from sysfs, the capability table, a monitor
//! profile built from an EDID (a CRT profile from its range limits, or a
//! flat-panel profile from its listed modes), the network status file of
//! the image, the name of the machine on the network, and the console
//! timing of `data/timing`.
//!
//! The parsers and the table lookup are pure functions over bytes and
//! strings. Only [`detect`] reads files, from a root path that tests point
//! at a fixture tree.

#![forbid(unsafe_code)]

mod edid;
mod gpu;
mod gtf;
mod machine_name;
mod matrix;
mod modes;
mod network;
mod panel;
mod profile;
mod sysfs;
mod timing;

pub use edid::{
    EDID_BLOCK_LEN, Edid, EdidError, FIRST_YEAR_OF_1_4, PCLOCK_NOT_GIVEN_HZ, RangeLimits,
    TimingFormula, parse_edid,
};
pub use gpu::{
    Connector, ConnectorName, ConnectorStatus, Gpu, ParseError, PciId, Platform, Uevent,
    parse_card_name, parse_connector_name, parse_status, parse_uevent,
};
pub use machine_name::{
    AUTO_SETTING, AUTOMATIC_PREFIX, Automatic, MACHINE_NAME_FILE_VERSION, MACHINE_NAME_MAX_CHARS,
    MachineName, NameError, NameFileError, NameInputs, NameRecord, NameSetting, NameSource,
    PICK_LIST, PLACEHOLDER_BOARD_TEXTS, PLACEHOLDER_BOARD_UUID, SUFFIX_HEX_DIGITS, StoredName,
    automatic_name, check_name, fnv1a_64, had_old_name, name_in_use, name_setting,
    parse_name_record, parse_stored_name, setting_from_global, usable_board_uuid, usable_mac,
    usable_pi_serial,
};
pub use matrix::{
    DPI_CONNECTOR_KIND, DigitalLimits, GpuEntry, MATRIX_VERSION, Matrix, MatrixError, Quirk,
    UNKNOWN_GPU_CAPS, UNKNOWN_GPU_PCLOCK_MIN_HZ, UNMATCHED_VC4_DPI_CAPS,
    VC4_DIGITAL_CONNECTOR_KINDS, VC4_DRIVER, VGA_CONNECTOR_KIND, caps_without_entry,
};
pub use modes::{CTA_MODES, DMT_MODES, ListedModes, listed_modes};
pub use network::{
    ADDRESSES_MAX, HOST_LABEL_MAX_CHARS, HOST_NAME_MAX_CHARS, NETWORK_FILE_MAX_BYTES,
    NETWORK_FILE_VERSION, NetworkError, NetworkStatus, PORT_NAME_MAX_CHARS, PortAddress,
    parse_network,
};
pub use panel::{
    ANALOG_CONNECTOR_KINDS, ANALOG_SUBCONNECTORS, DisplayClass, PanelFit, display_class,
    panel_profile_from_edid, panel_profile_on_wire, profile_for_display,
};
pub use profile::{
    EDID_LINE_RATE_MIN_KHZ, EDID_LINE_RATE_MIN_MHZ, EdidProfile, ProfileError, profile_from_edid,
};
pub use sysfs::{SysfsError, detect};
pub use timing::{TIMING_FORMAT, TimingError, TimingFile, TimingOutput, Timings};
