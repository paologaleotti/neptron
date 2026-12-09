use neptron_ui::snapshot::NoticeKind;

use super::choice::{AUTO, CHOICES, ChoiceValue, VideoChoice};
use super::facts::MachineFacts;
use super::include::{self, IncludeForms};
use super::refusal::{OUTPUT_KEY, Reason, Refusal};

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
/// other machine). The `DPI` connector is never a valid connector.
///
/// # Errors
///
/// A [`Refusal`] with the reason and the values that the machine allows.
pub fn validate(choice: &VideoChoice, facts: &MachineFacts) -> Result<Applied, Refusal> {
    let (open, notices) = match choice {
        VideoChoice::Auto => return Ok(applied_auto(facts)),
        VideoChoice::Connector { card, name } => connector(card.as_deref(), name, facts)?,
    };
    Ok(Applied {
        choice: choice.clone(),
        open,
        include: include::forms(facts.model, choice),
        notices,
    })
}

/// The applied form of `auto`, which needs no check: the result of every
/// error and of the recovery.
pub fn applied_auto(facts: &MachineFacts) -> Applied {
    Applied {
        choice: VideoChoice::Auto,
        open: Open::Rule,
        include: include::forms(facts.model, &VideoChoice::Auto),
        notices: Vec::new(),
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
            Reason::NotACard | Reason::DpiConnector => Vec::new(),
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
