use neptron_ui::snapshot::NoticeKind;

use super::board::{Board, MonitorAnswer};
use super::choice::{AUTO, CHOICES, ChoiceValue, VideoChoice};
use super::facts::{MachineFacts, Model};
use super::hat::Hat;
use super::include::{self, IncludeForms};
use super::refusal::{OUTPUT_KEY, Reason, Refusal};
use super::section::MONITOR_KEY;

/// The connector type that only a GPIO board drives.
const DPI_KIND: &str = "DPI-";

/// What the run opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Open {
    /// The output rule of the machine.
    Rule,
    /// A connector by name.
    Named {
        /// The card that has it, or `None` on a Raspberry Pi whose cards
        /// do not show the name in this state: the include brings it.
        card: Option<String>,
        /// The DRM name.
        connector: String,
    },
    /// The `DPI` connector of a GPIO board. The output rule never opens
    /// it; only a board choice does, after the checks of the start.
    Dpi,
}

/// A notice of a valid choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    /// How the notice area shows it.
    pub kind: NoticeKind,
    /// The text.
    pub text: String,
}

/// The applied form of a valid choice: what the start and the menu use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applied {
    /// The choice.
    pub choice: VideoChoice,
    /// What the run opens.
    pub open: Open,
    /// The forms of the boot include, or `None` on a machine with no boot
    /// include.
    pub include: Option<IncludeForms>,
    /// The notices of the choice.
    pub notices: Vec<Notice>,
    /// The monitor answer of a board, which bounds every mode of the
    /// board to its class. `None` for every other choice.
    pub monitor: Option<MonitorAnswer>,
    /// False when the choice allows no interlaced mode: a board on a
    /// model that its preset does not list, or `interlace = false` in
    /// `[video]`. True for every other choice: the capability table and
    /// the profile decide.
    pub interlace: bool,
}

/// What a change of the output restarts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestartKind {
    /// NEPTRON alone.
    App,
    /// The machine: the boot include changes, which the firmware reads.
    Machine,
}

/// Checks `choice` against the facts of the machine.
///
/// `Auto` is valid on every machine with every fact, opens the output
/// rule, and its include has no overlay line, so it never drives a GPIO
/// pin. A connector is valid when it is an output of the model (a
/// Raspberry Pi, whose names are fixed) or a connector of a card (every
/// other machine). The `DPI` connector is never a valid connector. A
/// board is valid on a Raspberry Pi 3, 4 or 5 with a monitor answer that
/// it takes; its applied choice holds the answer that applies. The custom
/// layout is not in this release. The HAT decides which boards are
/// allowed: with an RGB Dual only the RGB Dual, with an RGB Dual 2 no
/// board.
///
/// # Errors
///
/// A [`Refusal`] with the reason and the values that the machine allows.
pub fn validate(choice: &VideoChoice, facts: &MachineFacts) -> Result<Applied, Refusal> {
    let (open, mut notices) = match choice {
        VideoChoice::Auto => return Ok(applied_auto(facts)),
        VideoChoice::Connector { card, name } => connector(card.as_deref(), name, facts)?,
        VideoChoice::Board { board, monitor } => return board_choice(*board, *monitor, facts),
        VideoChoice::Custom => {
            return Err(Refusal {
                key: OUTPUT_KEY,
                value: choice.file_value(),
                reason: Reason::NotInRelease,
                allowed: allowed(facts),
            });
        }
    };
    notices.extend(rgb_dual_unused(facts));
    Ok(Applied {
        choice: choice.clone(),
        open,
        include: include::forms(facts.model, choice, facts.dev_variant),
        notices,
        monitor: None,
        interlace: true,
    })
}

/// The help line of a board entry that no bench proved on the model of
/// the machine.
pub const UNTESTED_HELP: &str =
    "Untested on this Pi. No picture? Hold Select and Start while the Pi starts.";

/// The notice of a board on a Pi 5 that gives 12-bit colour.
pub const TWELVE_BIT_NOTICE: &str = "On a Pi 5, this RGB board shows fewer colours (12-bit).";

/// The notice of a board on the development image.
pub const SERIAL_OFF_NOTICE: &str =
    "The serial console is off while an RGB board is in use. Use SSH.";

/// The notice of an RGB Dual that the firmware found, with an output that
/// is not the RGB Dual.
pub const RGB_DUAL_FOUND_NOTICE: &str =
    "This Pi has a Recalbox RGB Dual. To use it, choose RGB-Dual in Video output.";

/// The notice of the RGB Dual choice with no RGB Dual found.
pub const RGB_DUAL_NOT_FOUND_NOTICE: &str =
    "NEPTRON did not find an RGB Dual. It uses RGB-Dual as you chose.";

/// The notice of `auto` with an RGB Dual 2 fitted.
pub const RGB_DUAL_2_NOTICE: &str =
    "This Pi has a Recalbox RGB Dual 2. NEPTRON does not support it yet.";

/// The applied form of `auto`, which needs no check: the result of every
/// error and of the recovery.
pub fn applied_auto(facts: &MachineFacts) -> Applied {
    let mut notices: Vec<Notice> = rgb_dual_unused(facts).into_iter().collect();
    if facts.hat == Hat::RgbDual2 {
        notices.push(Notice {
            kind: NoticeKind::Info,
            text: RGB_DUAL_2_NOTICE.to_owned(),
        });
    }
    Applied {
        choice: VideoChoice::Auto,
        open: Open::Rule,
        include: include::forms(facts.model, &VideoChoice::Auto, facts.dev_variant),
        notices,
        monitor: None,
        interlace: true,
    }
}

/// The notice of a board that no bench proved on the model of the
/// machine.
pub fn untested_notice(board: Board) -> String {
    format!(
        "{} is untested on this Pi. No picture? Hold Select and Start while the Pi starts.",
        board.preset().label
    )
}

impl Applied {
    /// The preset that `display.monitor = "auto"` gives: the default preset
    /// of the monitor answer of a board, `None` for every other choice.
    pub fn default_preset(&self) -> Option<&'static str> {
        self.monitor.map(MonitorAnswer::default_preset)
    }
}

/// What a change to `applied` restarts: the machine when the directive
/// lines of the include in `facts` are none of the accepted forms of
/// `applied`, else NEPTRON. Always NEPTRON on a machine with no include.
pub fn restart_kind(applied: &Applied, facts: &MachineFacts) -> RestartKind {
    match &applied.include {
        Some(forms) if !forms.accepts(&facts.include) => RestartKind::Machine,
        _ => RestartKind::App,
    }
}

/// The values of `output` that the machine allows, in the order of the
/// menu.
pub(super) fn allowed(facts: &MachineFacts) -> Vec<String> {
    let mut values = Vec::new();
    for row in CHOICES.iter().filter(|r| r.models.contains(&facts.model)) {
        match row.value {
            ChoiceValue::Auto => values.push(AUTO.to_owned()),
            ChoiceValue::Connector => values.extend(connector_values(facts)),
            ChoiceValue::Board(board) => values.push(board.preset().value.to_owned()),
        }
    }
    values
}

/// The connector values of the machine. A Raspberry Pi has the names of
/// its model. Every other machine has the names of its cards, in card
/// order, with the card prefix only for a name that two or more cards
/// have.
fn connector_values(facts: &MachineFacts) -> Vec<String> {
    if facts.model.is_pi() {
        return facts
            .model
            .pi_connectors()
            .iter()
            .map(|n| (*n).to_owned())
            .collect();
    }
    let mut values = Vec::new();
    for card in &facts.cards {
        for name in card.connectors.iter().filter(|n| !is_dpi(n)) {
            if facts.cards_with(name).len() > 1 {
                values.push(format!("{}/{name}", card.name));
            } else {
                values.push(name.clone());
            }
        }
    }
    values
}

/// The open and the notices of a connector choice.
fn connector(
    prefix: Option<&str>,
    name: &str,
    facts: &MachineFacts,
) -> Result<(Open, Vec<Notice>), Refusal> {
    let value = match prefix {
        Some(card) => format!("{card}/{name}"),
        None => name.to_owned(),
    };
    let refuse = |reason| Refusal {
        key: OUTPUT_KEY,
        value: value.clone(),
        reason,
        allowed: match reason {
            Reason::NotAnOutput | Reason::NotAConnector => allowed(facts),
            _ => Vec::new(),
        },
    };
    if is_dpi(name) {
        return Err(refuse(Reason::DpiConnector));
    }
    let having = facts.cards_with(name);
    let pi = facts.model.is_pi();
    if pi && !facts.model.pi_connectors().contains(&name) {
        return Err(refuse(if prefix.is_some() {
            Reason::NotAConnector
        } else {
            Reason::NotAnOutput
        }));
    }
    let card = match prefix {
        Some(card) if having.contains(&card) => Some(card.to_owned()),
        // On a Raspberry Pi a name of the other state is on no card: the
        // include brings it, and the run looks the name up when it opens.
        // The prefix then only has to name a card of the machine.
        Some(card) if pi && having.is_empty() && has_card(facts, card) => None,
        Some(_) => return Err(refuse(Reason::NotAConnector)),
        None if pi => having.first().map(|c| (*c).to_owned()),
        None => match having.first() {
            Some(card) => Some((*card).to_owned()),
            None => return Err(refuse(Reason::NotAConnector)),
        },
    };
    let mut notices = Vec::new();
    if prefix.is_none()
        && let [first, second, ..] = having.as_slice()
    {
        notices.push(Notice {
            kind: NoticeKind::Info,
            text: two_cards(name, &having, first, second),
        });
    }
    Ok((
        Open::Named {
            card,
            connector: name.to_owned(),
        },
        notices,
    ))
}

/// The applied form of `board` with the answer of the file, `monitor`.
fn board_choice(
    board: Board,
    monitor: Option<MonitorAnswer>,
    facts: &MachineFacts,
) -> Result<Applied, Refusal> {
    let preset = board.preset();
    let answers = || {
        preset
            .answers
            .iter()
            .map(|a| a.value().to_owned())
            .collect()
    };
    if !facts.model.is_pi() {
        return Err(Refusal {
            key: OUTPUT_KEY,
            value: preset.value.to_owned(),
            reason: Reason::NeedsPi,
            allowed: allowed(facts),
        });
    }
    if let Some(reason) = hat_refusal(board, &facts.hat) {
        return Err(Refusal {
            key: OUTPUT_KEY,
            value: preset.value.to_owned(),
            reason,
            allowed: Vec::new(),
        });
    }
    let answer = match monitor {
        Some(answer) if preset.answers.contains(&answer) => answer,
        Some(answer) => {
            return Err(Refusal {
                key: MONITOR_KEY,
                value: answer.value().to_owned(),
                reason: Reason::MonitorNotAllowed { board },
                allowed: answers(),
            });
        }
        None => board.default_answer().ok_or_else(|| Refusal {
            key: OUTPUT_KEY,
            value: preset.value.to_owned(),
            reason: Reason::NeedsMonitor,
            allowed: answers(),
        })?,
    };
    let choice = VideoChoice::Board {
        board,
        monitor: Some(answer),
    };
    Ok(Applied {
        include: include::forms(facts.model, &choice, facts.dev_variant),
        notices: board_notices(board, facts),
        choice,
        open: Open::Dpi,
        monitor: Some(answer),
        interlace: preset.interlace_models.contains(&facts.model),
    })
}

/// The notices of a valid board choice, in the order of their weight.
fn board_notices(board: Board, facts: &MachineFacts) -> Vec<Notice> {
    let preset = board.preset();
    let info = |text: String| Notice {
        kind: NoticeKind::Info,
        text,
    };
    let mut notices = Vec::new();
    if board == Board::RgbDual && matches!(facts.hat, Hat::None | Hat::Other(_)) {
        notices.push(Notice {
            kind: NoticeKind::Warning,
            text: RGB_DUAL_NOT_FOUND_NOTICE.to_owned(),
        });
    }
    if !tested_on(board, facts.model) {
        notices.push(info(untested_notice(board)));
    }
    if preset.twelve_bit_models.contains(&facts.model) {
        notices.push(info(TWELVE_BIT_NOTICE.to_owned()));
    }
    if facts.dev_variant {
        notices.push(info(SERIAL_OFF_NOTICE.to_owned()));
    }
    notices
}

/// Why the HAT `hat` refuses `board`, or `None` when it allows it. The
/// RGB Dual has inputs on pins that every other board drives as colour
/// (its 31 kHz switch on GPIO 10, its sound on GPIO 18 and 19), and the
/// RGB Dual 2 needs pins and a codec that no board here drives. A HAT
/// that cannot be read can be an RGB Dual, so it allows only the RGB Dual.
pub(super) fn hat_refusal(board: Board, hat: &Hat) -> Option<Reason> {
    match hat {
        Hat::RgbDual2 => Some(Reason::RgbDual2Fitted),
        Hat::RgbDual if board != Board::RgbDual => Some(Reason::RgbDualFitted),
        Hat::Unreadable(_) if board != Board::RgbDual => Some(Reason::HatUnreadable),
        Hat::RgbDual | Hat::Unreadable(_) | Hat::None | Hat::Other(_) => None,
    }
}

/// True when the HAT is an RGB Dual that the RGB Dual entry would mark
/// "(found)".
pub(super) fn rgb_dual_found(board: Board, facts: &MachineFacts) -> bool {
    board == Board::RgbDual && facts.hat == Hat::RgbDual
}

/// The notice of an RGB Dual found with an output that is not the RGB
/// Dual.
fn rgb_dual_unused(facts: &MachineFacts) -> Option<Notice> {
    // Only a Pi lists the boards: another model has no entry to choose.
    (facts.hat == Hat::RgbDual && Model::PI.contains(&facts.model)).then(|| Notice {
        kind: NoticeKind::Info,
        text: RGB_DUAL_FOUND_NOTICE.to_owned(),
    })
}

/// True when a bench proved `board` on `model`.
pub(super) fn tested_on(board: Board, model: Model) -> bool {
    board.preset().tested_models.contains(&model)
}

/// The notice of a bare name that two or more cards have.
fn two_cards(name: &str, having: &[&str], first: &str, second: &str) -> String {
    let (last, rest) = having.split_last().unwrap_or((&first, &[]));
    let cards = if rest.is_empty() {
        (*last).to_owned()
    } else {
        format!("{} and {last}", rest.join(", "))
    };
    let other = if having.len() == 2 {
        "the other one"
    } else {
        "another one"
    };
    format!(
        "{name} is on {cards}. NEPTRON uses {first}. Write {OUTPUT_KEY} = \"{second}/{name}\" to use {other}."
    )
}

fn has_card(facts: &MachineFacts, card: &str) -> bool {
    facts.cards.iter().any(|c| c.name == card)
}

/// A DPI name in any case and with spaces before it: a near miss of the
/// GPIO connector is refused as the connector itself.
fn is_dpi(name: &str) -> bool {
    name.trim_start()
        .get(..DPI_KIND.len())
        .is_some_and(|kind| kind.eq_ignore_ascii_case(DPI_KIND))
}

#[cfg(test)]
mod tests;
