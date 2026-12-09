use std::fmt;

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
}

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
                "{key} = \"{value}\" is the connector of a GPIO board. Name the board: vga666, pi2scart, rgb-pi, rgb-dual or custom."
            ),
        }
    }
}
