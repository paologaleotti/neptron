use std::io;
use std::path::Path;

use neptron_platform::Platform;

use super::hat::Hat;

/// The model of the machine, from the root `compatible` of its device
/// tree. The GPU alone is not enough: the Zero 2 W and the QEMU `virt`
/// board must never get a board output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Model {
    /// A machine with no device tree.
    Pc,
    /// A Raspberry Pi 3 B or 3 B+.
    Pi3,
    /// A Raspberry Pi 4 B.
    Pi4,
    /// A Raspberry Pi 5.
    Pi5,
    /// Any other machine with a device tree: the Zero 2 W, the QEMU `virt`
    /// board, an ARM board that is not known.
    OtherArm,
}

/// The root `compatible` strings of every device tree that the image
/// ships, and their model. The first row that equals any string of the
/// list gives the model. Whole strings only: `raspberrypi,3-model-b` must
/// not match `raspberrypi,3-model-b-plus`, and `brcm,bcm2837` is no model,
/// because the Zero 2 W has it too.
const MODEL_TABLE: [(&str, Model); 5] = [
    ("raspberrypi,3-model-b", Model::Pi3),
    ("raspberrypi,3-model-b-plus", Model::Pi3),
    ("raspberrypi,model-zero-2-w", Model::OtherArm),
    ("raspberrypi,4-model-b", Model::Pi4),
    ("raspberrypi,5-model-b", Model::Pi5),
];

/// The file of the root `compatible` property in a device tree folder.
pub const COMPATIBLE_FILE: &str = "compatible";

/// The device tree of the running kernel. A machine with no such folder
/// is a PC.
pub const DEVICE_TREE: &str = "/proc/device-tree";

/// The connector type of a writeback connector, which shows no picture.
const WRITEBACK_KIND: &str = "Writeback";

impl Model {
    /// Every model.
    pub const ALL: [Self; 5] = [Self::Pc, Self::Pi3, Self::Pi4, Self::Pi5, Self::OtherArm];

    /// The Raspberry Pi models, whose connector names are fixed.
    pub const PI: [Self; 3] = [Self::Pi3, Self::Pi4, Self::Pi5];

    /// The model of the bytes of a root `compatible` property: strings,
    /// each ended by a NUL byte. A last string with no NUL is cut, so it
    /// does not count. A list that no row of the table matches is
    /// [`Model::OtherArm`].
    pub fn of_compatible(bytes: &[u8]) -> Self {
        let mut strings: Vec<&[u8]> = bytes.split(|b| *b == 0).collect();
        // The part after the last NUL: empty for a whole property, and a
        // cut string otherwise.
        strings.pop();
        MODEL_TABLE
            .iter()
            .find(|(name, _)| strings.contains(&name.as_bytes()))
            .map_or(Self::OtherArm, |(_, model)| *model)
    }

    /// The model of the machine whose device tree is at `device_tree`
    /// (`/proc/device-tree`). No such folder is a PC. A folder whose
    /// `compatible` cannot be read is [`Model::OtherArm`], which offers no
    /// board.
    pub fn read(device_tree: &Path) -> Self {
        match std::fs::read(device_tree.join(COMPATIBLE_FILE)) {
            Ok(bytes) => Self::of_compatible(&bytes),
            // A wrong read errs to the safe side: a PC and another ARM
            // board never offer a GPIO board, so a Pi that reads as either
            // loses its boards and never drives a pin.
            Err(e) if e.kind() == io::ErrorKind::NotFound && !device_tree.exists() => Self::Pc,
            Err(_) => Self::OtherArm,
        }
    }

    /// True on a Raspberry Pi 3, 4 or 5.
    pub fn is_pi(self) -> bool {
        Self::PI.contains(&self)
    }

    /// The connector names of a Raspberry Pi, in the order of the menu.
    /// The firmware shows only the connectors of one state (a Pi 4 on
    /// composite shows no HDMI), so the names come from the model and not
    /// from the cards. Empty on every other machine.
    pub fn pi_connectors(self) -> &'static [&'static str] {
        match self {
            Self::Pi3 => &["HDMI-A-1", "Composite-1"],
            Self::Pi4 | Self::Pi5 => &["HDMI-A-1", "HDMI-A-2", "Composite-1"],
            Self::Pc | Self::OtherArm => &[],
        }
    }
}

/// A display card of the launcher, with its connector names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    /// The node name in `/dev/dri`, such as `card0`.
    pub name: String,
    /// The DRM names of its connectors, in the order of the card.
    pub connectors: Vec<String>,
}

impl Card {
    /// A card with its connector names.
    pub fn new(name: &str, connectors: &[&str]) -> Self {
        Self {
            name: name.to_owned(),
            connectors: connectors.iter().map(|c| (*c).to_owned()).collect(),
        }
    }

    /// True when the card has a connector of that name.
    pub fn has(&self, connector: &str) -> bool {
        self.connectors.iter().any(|c| c == connector)
    }
}

/// What the start knows about the machine before it decides. A test makes
/// it by hand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineFacts {
    /// The model.
    pub model: Model,
    /// The cards of the launcher, in card order (the order of
    /// `NEPTRON_DRM_FD`).
    pub cards: Vec<Card>,
    /// The text of the boot include `neptron-output.txt`. Empty when the
    /// file is missing or cannot be read, as the firmware sees it, and on
    /// a PC.
    pub include: String,
    /// True on the development image, whose `config.txt` turns the serial
    /// console on GPIO 14 and 15 on. A board uses those pins for colour,
    /// so its include turns the console off again.
    pub dev_variant: bool,
    /// The HAT that the firmware found. It decides which boards are
    /// allowed and marks the RGB Dual that it finds.
    pub hat: Hat,
}

impl MachineFacts {
    /// The facts of a machine with an empty include.
    pub fn new(model: Model, cards: Vec<Card>) -> Self {
        Self {
            model,
            cards,
            include: String::new(),
            dev_variant: false,
            hat: Hat::None,
        }
    }

    /// The facts of a machine of `model` whose cards show the connectors of
    /// `platform`, with `include` as the text of its boot include. The
    /// cards are those of the launcher, in the order of `held` (the order
    /// of `NEPTRON_DRM_FD`); with no list, every card of `platform` in its
    /// order. A writeback connector shows no picture and is left out.
    pub fn of_platform(
        model: Model,
        platform: &Platform,
        held: Option<&[String]>,
        include: String,
    ) -> Self {
        let mut names: Vec<String> = Vec::new();
        match held {
            Some(held) => names.extend(held.iter().cloned()),
            None => {
                for connector in &platform.connectors {
                    if !names.contains(&connector.card) {
                        names.push(connector.card.clone());
                    }
                }
            }
        }
        let cards = names
            .into_iter()
            .map(|name| Card {
                connectors: platform
                    .connectors
                    .iter()
                    .filter(|c| c.card == name && c.kind != WRITEBACK_KIND)
                    .map(|c| c.name.clone())
                    .collect(),
                name,
            })
            .collect();
        Self {
            model,
            cards,
            include,
            dev_variant: false,
            hat: Hat::None,
        }
    }

    /// The names of the cards that have a connector of that name, in card
    /// order.
    pub fn cards_with(&self, connector: &str) -> Vec<&str> {
        self.cards
            .iter()
            .filter(|c| c.has(connector))
            .map(|c| c.name.as_str())
            .collect()
    }
}

#[cfg(test)]
mod tests;
