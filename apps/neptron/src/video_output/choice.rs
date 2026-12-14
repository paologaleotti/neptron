use std::fmt;

use super::board::{BOARDS, Board, MonitorAnswer};
use super::facts::Model;
use super::refusal::{OUTPUT_KEY, Reason, Refusal};

/// The file value and the menu label of the automatic output.
pub const AUTO: &str = "auto";

/// The start of a card node name of `/dev/dri`, such as `card1`.
pub const CARD_PREFIX: &str = "card";

/// The file value of the custom pin layout, which this release refuses.
pub const CUSTOM: &str = "custom";

/// Where the picture goes. Pure data: it does no I/O.
///
/// The type is append-only. A new kind of output is a new variant, a new
/// file value and a new row of [`CHOICES`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum VideoChoice {
    /// The output rule of the machine. Valid on every machine; it never
    /// drives a GPIO pin.
    Auto,
    /// A connector by its DRM name, such as `HDMI-A-1`.
    Connector {
        /// The card node name when the value has a prefix (`card1` of
        /// `card1/HDMI-A-1`). `None` takes the first card, in card order,
        /// that has the name.
        card: Option<String>,
        /// The DRM name. It is matched exactly, with its case.
        name: String,
    },
    /// A GPIO board on the DPI pins of a Raspberry Pi.
    Board {
        /// The board.
        board: Board,
        /// The monitor answer of the file, or `None` with no `monitor`
        /// line. `validate` gives the answer that applies.
        monitor: Option<MonitorAnswer>,
    },
    /// The custom pin layout. This release refuses it, so a file that
    /// names it gets `auto` and a notice that says why.
    Custom,
}

/// The kind of value of a row of [`CHOICES`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChoiceValue {
    /// [`AUTO`].
    Auto,
    /// The connector names of the machine.
    Connector,
    /// A GPIO board.
    Board(Board),
}

/// One row of the list of choices: the menu, the file parser and the
/// error texts all read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChoiceRow {
    /// The kind of value.
    pub value: ChoiceValue,
    /// The models that offer the row.
    pub models: &'static [Model],
    /// True when the row needs a `monitor` line.
    pub needs_monitor: bool,
}

/// Every kind of choice, in the order of the menu. The custom pin layout
/// is not a row: this release does not offer it.
pub const CHOICES: [ChoiceRow; 6] = [
    ChoiceRow {
        value: ChoiceValue::Auto,
        models: &Model::ALL,
        needs_monitor: false,
    },
    ChoiceRow {
        value: ChoiceValue::Connector,
        models: &Model::ALL,
        needs_monitor: false,
    },
    board_row(Board::Vga666),
    board_row(Board::Pi2Scart),
    board_row(Board::RgbPi),
    board_row(Board::RgbDual),
];

impl VideoChoice {
    /// The choice of a value of `output`, before any fact of the machine
    /// counts. [`AUTO`], the board values and [`CUSTOM`] ignore ASCII
    /// case, as every closed list does. A board has no monitor answer
    /// yet: the `monitor` line is a key of its own. A connector name keeps
    /// its case: DRM names are case-sensitive, and the names of a PC are
    /// no closed list.
    ///
    /// # Errors
    ///
    /// A [`Refusal`] with [`Reason::NotACard`] for a prefix that is not a
    /// card node name.
    pub fn parse(value: &str) -> Result<Self, Refusal> {
        if value.eq_ignore_ascii_case(AUTO) {
            return Ok(Self::Auto);
        }
        if let Some(board) = Board::parse(value) {
            return Ok(Self::Board {
                board,
                monitor: None,
            });
        }
        if value.eq_ignore_ascii_case(CUSTOM) {
            return Ok(Self::Custom);
        }
        match value.split_once('/') {
            Some((card, name)) => {
                if !is_card_node(card) {
                    return Err(Refusal {
                        key: OUTPUT_KEY,
                        value: value.to_owned(),
                        reason: Reason::NotACard,
                        allowed: Vec::new(),
                    });
                }
                Ok(Self::Connector {
                    card: Some(card.to_owned()),
                    name: name.to_owned(),
                })
            }
            None => Ok(Self::Connector {
                card: None,
                name: value.to_owned(),
            }),
        }
    }

    /// The value of `output` in the file: `auto`, `HDMI-A-1`,
    /// `card1/HDMI-A-1`, a board such as `vga666`, or `custom`.
    pub fn file_value(&self) -> String {
        self.to_string()
    }
}

impl fmt::Display for VideoChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Auto => f.write_str(AUTO),
            Self::Connector {
                card: Some(card),
                name,
            } => write!(f, "{card}/{name}"),
            Self::Connector { card: None, name } => f.write_str(name),
            Self::Board { board, .. } => f.write_str(board.preset().value),
            Self::Custom => f.write_str(CUSTOM),
        }
    }
}

/// The row of a board: offered on a Raspberry Pi 3, 4 and 5. The models
/// that a bench proved are in [`super::BoardPreset::tested_models`].
const fn board_row(board: Board) -> ChoiceRow {
    let preset = &BOARDS[board as usize];
    ChoiceRow {
        value: ChoiceValue::Board(board),
        models: &Model::PI,
        needs_monitor: preset.needs_monitor,
    }
}

/// True for a card node name of `/dev/dri`: [`CARD_PREFIX`] and a number.
pub(super) fn is_card_node(text: &str) -> bool {
    text.strip_prefix(CARD_PREFIX)
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests;
