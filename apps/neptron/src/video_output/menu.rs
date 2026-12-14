use super::choice::VideoChoice;
use super::facts::MachineFacts;
use super::validate::{RestartKind, allowed, restart_kind, validate};

/// The question of the confirm of a change of the video output.
pub const CHANGE_QUESTION: &str = "Change the video output?";

/// The confirm text of a change that restarts NEPTRON.
pub const APP_RESTART_MESSAGE: &str = "NEPTRON restarts to change the video output.";

/// The confirm text of a change that restarts the machine.
pub const MACHINE_RESTART_MESSAGE: &str = "The Pi restarts to change the video output.";

/// The help of a connector of a PC with no display on it.
pub const NO_DISPLAY_HELP: &str = "no display found";

/// One entry of the Video output row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuEntry {
    /// The choice of the entry.
    pub choice: VideoChoice,
    /// The label: the value that the file holds for it.
    pub label: String,
    /// What a pick of the entry restarts; `None` for the entry in use,
    /// which a pick does not change.
    pub restart: Option<RestartKind>,
    /// Why `validate` refuses the entry, as the file notice says it.
    pub refused: Option<String>,
    /// The help line of the entry.
    pub help: Option<&'static str>,
}

/// The entries of the Video output row on the machine of `facts`, in the order
/// of the menu: `auto`, then the connectors. A Raspberry Pi lists the
/// names of its model; a PC lists every connector of the cards, with the
/// card prefix only for a name that two or more cards have.
///
/// `current` is the choice of this start: the entry that opens the same
/// output is the entry in use, also when the file names it with no
/// prefix. A choice that no entry opens is added at the end, so the row
/// shows it. `displays` lists the connectors with a display on them, as
/// `(card, name)`; on a PC another connector gets [`NO_DISPLAY_HELP`].
pub fn menu_entries(
    facts: &MachineFacts,
    current: &VideoChoice,
    displays: &[(String, String)],
) -> Vec<MenuEntry> {
    let in_use = validate(current, facts).ok().map(|a| a.open);
    let mut entries: Vec<MenuEntry> = allowed(facts)
        .into_iter()
        .filter_map(|value| VideoChoice::parse(&value).ok().map(|c| (value, c)))
        .map(|(label, choice)| {
            let applied = validate(&choice, facts);
            let same = applied
                .as_ref()
                .is_ok_and(|a| in_use.as_ref() == Some(&a.open));
            let help = match (&applied, facts.model.is_pi()) {
                (Ok(a), false) => no_display(&a.open, displays),
                _ => None,
            };
            MenuEntry {
                restart: match &applied {
                    Ok(a) if !same => Some(restart_kind(a, facts)),
                    _ => None,
                },
                refused: applied.err().map(|r| r.to_string()),
                help,
                choice,
                label,
            }
        })
        .collect();
    let shown = entries
        .iter()
        .any(|e| e.restart.is_none() && e.refused.is_none());
    if !shown {
        entries.push(MenuEntry {
            choice: current.clone(),
            label: current.file_value(),
            restart: None,
            refused: None,
            help: None,
        });
    }
    entries
}

/// The index of the entry in use: the first entry that a pick does not
/// change.
pub fn in_use(entries: &[MenuEntry]) -> usize {
    entries
        .iter()
        .position(|e| e.restart.is_none() && e.refused.is_none())
        .unwrap_or(0)
}

/// [`NO_DISPLAY_HELP`] for a named connector with no display on it.
fn no_display(open: &super::validate::Open, displays: &[(String, String)]) -> Option<&'static str> {
    match open {
        super::validate::Open::Named {
            card: Some(card),
            connector,
        } if !displays.iter().any(|(c, n)| c == card && n == connector) => Some(NO_DISPLAY_HELP),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
