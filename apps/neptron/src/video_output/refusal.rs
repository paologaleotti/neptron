use std::fmt;

use super::board::{BOARDS, Board};

/// The key of the output in the `[video]` section.
pub const OUTPUT_KEY: &str = "output";

/// Why a value is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// A name that is not an output of a Raspberry Pi, whose names are a
    /// closed list.
    NotAnOutput,
    /// A name that no card of the machine has, or a card prefix that names
    /// no card or a card without the name.
    NotAConnector,
    /// The part before `/` is not a card node name.
    NotACard,
    /// The `DPI` connector, which only a GPIO board drives. A board is
    /// named by the board.
    DpiConnector,
    /// A GPIO board on a machine that is not a Raspberry Pi 3, 4 or 5.
    NeedsPi,
    /// A board that must be told its monitor, with no `monitor` line.
    NeedsMonitor,
    /// A `monitor` value that the board does not take. The key of the
    /// refusal is `monitor`.
    MonitorNotAllowed {
        /// The board of `output`.
        board: Board,
    },
    /// The custom pin layout, which this release does not offer.
    NotInRelease,
    /// A board other than the RGB Dual on a machine with an RGB Dual
    /// fitted, whose own pins the board would drive as colour.
    RgbDualFitted,
    /// Any board on a machine with an RGB Dual 2 fitted, which NEPTRON
    /// cannot drive.
    RgbDual2Fitted,
    /// A board other than the RGB Dual on a machine whose HAT cannot be
    /// read: the HAT can be an RGB Dual.
    HatUnreadable,
}

/// The refusal of a board other than the RGB Dual when an RGB Dual is
/// fitted.
pub const RGB_DUAL_FITTED: &str = "This Pi has a Recalbox RGB Dual. Choose RGB-Dual.";

/// The refusal of a board other than the RGB Dual when the HAT cannot be
/// read.
pub const HAT_UNREADABLE: &str =
    "NEPTRON cannot read which board is fitted. Only RGB-Dual is allowed.";

/// The refusal of every board when an RGB Dual 2 is fitted.
pub const RGB_DUAL_2_FITTED: &str =
    "This Pi has a Recalbox RGB Dual 2. NEPTRON does not support it yet.";

/// A refused choice: the key, the value, the reason and the allowed
/// values. The notice of the file and the disabled entry of the menu use
/// the same text.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub struct Refusal {
    /// The key, such as [`OUTPUT_KEY`].
    pub key: &'static str,
    /// The value as written.
    pub value: String,
    /// Why it is refused.
    pub reason: Reason,
    /// The values that the machine allows, in the order of the menu. Empty
    /// when the text names none.
    pub allowed: Vec<String>,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            key, value, reason, ..
        } = self;
        // A notice is one line: a line end in the value must not start a
        // second one.
        let value = value.escape_debug();
        let allowed = self.allowed.join(", ");
        match reason {
            Reason::NotAnOutput => write!(
                f,
                "{key} = \"{value}\" is not an output of this machine. Allowed: {allowed}."
            ),
            Reason::NotAConnector => write!(
                f,
                "{key} = \"{value}\" is not a connector of this machine. Allowed: {allowed}."
            ),
            Reason::NotACard => write!(
                f,
                "{key} = \"{value}\": the part before \"/\" must be a card, such as card0."
            ),
            Reason::DpiConnector => write!(
                f,
                "{key} = \"{value}\" is the connector of an RGB board. Name the board: {}.",
                board_values()
            ),
            Reason::NeedsPi => write!(
                f,
                "{key} = \"{value}\" needs a Raspberry Pi 3, 4 or 5. Allowed here: {allowed}."
            ),
            Reason::NeedsMonitor => write!(
                f,
                "{key} = \"{value}\" needs a monitor line. Allowed: {allowed}."
            ),
            Reason::MonitorNotAllowed { board } => {
                let preset = board.preset();
                let or_none = if preset.needs_monitor {
                    ""
                } else {
                    ", or no monitor line"
                };
                write!(
                    f,
                    "{key} = \"{value}\" is not allowed with {OUTPUT_KEY} = \"{}\". Allowed: {allowed}{or_none}.",
                    preset.value
                )
            }
            Reason::NotInRelease => write!(
                f,
                "{key} = \"{value}\" is not in this release. Allowed: {allowed}."
            ),
            Reason::RgbDualFitted => f.write_str(RGB_DUAL_FITTED),
            Reason::RgbDual2Fitted => f.write_str(RGB_DUAL_2_FITTED),
            Reason::HatUnreadable => f.write_str(HAT_UNREADABLE),
        }
    }
}

/// The board values in the order of the menu: `vga666, pi2scart, rgb-pi
/// or rgb-dual`.
fn board_values() -> String {
    let values: Vec<&str> = BOARDS.iter().map(|p| p.value).collect();
    match values.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
        _ => values.join(""),
    }
}
