use super::board::{Board, MonitorAnswer};
use super::choice::VideoChoice;
use super::facts::MachineFacts;
use super::validate::{
    Applied, Open, RestartKind, UNTESTED_HELP, allowed, restart_kind, rgb_dual_found, tested_on,
    validate,
};

/// The question of the confirm of a change of the video output.
pub const CHANGE_QUESTION: &str = "Change the video output?";

/// The confirm text of a change that restarts NEPTRON.
pub const APP_RESTART_MESSAGE: &str = "NEPTRON restarts to change the video output.";

/// The confirm text of a change that restarts the machine.
pub const MACHINE_RESTART_MESSAGE: &str = "The Pi restarts to change the video output.";

/// The confirm text of a change to a GPIO board: the machine restarts, and
/// the board may show no picture.
pub const BOARD_RESTART_MESSAGE: &str = "The Pi restarts to change the video output. No picture? Hold Select and Start while the Pi starts.";

/// The confirm text of a change to the RGB Dual at 15 kHz. The 31 kHz
/// switch of the board is an input that NEPTRON does not read, so the
/// player sets it by hand to match the answer.
pub const RGB_DUAL_15_MESSAGE: &str = "The Pi restarts to change the video output. Set the 31 kHz switch of the board to off. No picture? Hold Select and Start while the Pi starts.";

/// The confirm text of a change to the RGB Dual at 31 kHz.
pub const RGB_DUAL_31_MESSAGE: &str = "The Pi restarts to change the video output. Set the 31 kHz switch of the board to on. No picture? Hold Select and Start while the Pi starts.";

/// The mark after the label of a board that no bench proved on the model.
pub const UNTESTED_MARK: &str = " (untested)";

/// The mark after the label of the RGB Dual when the firmware found one.
pub const FOUND_MARK: &str = " (found)";

/// The mark after the label of the RGB Dual when the firmware found one
/// and no bench proved it on the model.
pub const FOUND_UNTESTED_MARK: &str = " (found, untested)";

/// The help of a connector of a PC with no display on it.
pub const NO_DISPLAY_HELP: &str = "no display found";

/// One entry of the Video output row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuEntry {
    /// The choice of the entry.
    pub choice: VideoChoice,
    /// The label: the value that the file holds for it, or for a board
    /// its menu label with its answer and its mark.
    pub label: String,
    /// The text of the value column of the row, when the label is too
    /// long for it.
    pub short: Option<String>,
    /// What a pick of the entry restarts; `None` for the entry in use,
    /// which a pick does not change.
    pub restart: Option<RestartKind>,
    /// Why `validate` refuses the entry, as the file notice says it.
    pub refused: Option<String>,
    /// The detail of the entry.
    pub help: Option<&'static str>,
    /// The help line of the option list for the entry.
    pub help_line: Option<&'static str>,
}

/// The entries of the Video output row on the machine of `facts`, in the order
/// of the menu: `auto`, then the connectors, then on a Raspberry Pi the
/// boards. A Raspberry Pi lists the names of its model; a PC lists every
/// connector of the cards, with the card prefix only for a name that two
/// or more cards have. A board that asks for its monitor has one entry for
/// each answer, so a pick names the answer; a board that no bench proved
/// on the model is marked untested, and the RGB Dual that the firmware
/// found is marked found. A board that the HAT refuses stays in the list,
/// disabled with the text of its refusal.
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
    let in_use = validate(current, facts).ok();
    let mut entries: Vec<MenuEntry> = allowed(facts)
        .into_iter()
        .filter_map(|value| VideoChoice::parse(&value).ok().map(|c| (value, c)))
        .flat_map(|(value, choice)| labelled(facts, value, choice))
        .map(|(label, short, choice)| {
            let applied = validate(&choice, facts);
            let same = applied
                .as_ref()
                .is_ok_and(|a| in_use.as_ref().is_some_and(|u| opens_same(a, u)));
            let help = match (&applied, facts.model.is_pi()) {
                (Ok(a), false) => no_display(&a.open, displays),
                _ => None,
            };
            let help_line = match &choice {
                VideoChoice::Board { board, .. }
                    if applied.is_ok() && !tested_on(*board, facts.model) =>
                {
                    Some(UNTESTED_HELP)
                }
                _ => None,
            };
            MenuEntry {
                restart: match &applied {
                    Ok(a) if !same => Some(restart_kind(a, facts)),
                    _ => None,
                },
                refused: applied.err().map(|r| r.to_string()),
                help,
                help_line,
                choice,
                label,
                short,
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
            short: None,
            restart: None,
            refused: None,
            help: None,
            help_line: None,
        });
    }
    entries
}

/// The text of the confirm of a pick of `entry` that restarts `kind`.
pub fn confirm_message(entry: &MenuEntry, kind: RestartKind) -> &'static str {
    match (kind, &entry.choice) {
        (RestartKind::App, _) => APP_RESTART_MESSAGE,
        (
            RestartKind::Machine,
            VideoChoice::Board {
                board: Board::RgbDual,
                monitor: Some(MonitorAnswer::Khz31),
            },
        ) => RGB_DUAL_31_MESSAGE,
        (
            RestartKind::Machine,
            VideoChoice::Board {
                board: Board::RgbDual,
                ..
            },
        ) => RGB_DUAL_15_MESSAGE,
        (RestartKind::Machine, VideoChoice::Board { .. }) => BOARD_RESTART_MESSAGE,
        (RestartKind::Machine, _) => MACHINE_RESTART_MESSAGE,
    }
}

/// The index of the entry in use: the first entry that a pick does not
/// change.
pub fn in_use(entries: &[MenuEntry]) -> usize {
    entries
        .iter()
        .position(|e| e.restart.is_none() && e.refused.is_none())
        .unwrap_or(0)
}

/// The entries of one allowed value: the value itself, or for a board one
/// entry for each answer when it asks, with the label, the short text and
/// the choice.
fn labelled(
    facts: &MachineFacts,
    value: String,
    choice: VideoChoice,
) -> Vec<(String, Option<String>, VideoChoice)> {
    let VideoChoice::Board { board, .. } = choice else {
        return vec![(value, None, choice)];
    };
    let preset = board.preset();
    let mark = match (rgb_dual_found(board, facts), tested_on(board, facts.model)) {
        (true, true) => FOUND_MARK,
        (true, false) => FOUND_UNTESTED_MARK,
        (false, true) => "",
        (false, false) => UNTESTED_MARK,
    };
    if !preset.needs_monitor {
        let short = (!mark.is_empty()).then(|| preset.label.to_owned());
        return vec![(format!("{}{mark}", preset.label), short, choice)];
    }
    preset
        .answers
        .iter()
        .map(|answer| {
            (
                format!("{} {}{mark}", preset.label, answer.label()),
                Some(format!("{} {}", preset.label, compact(*answer))),
                board_with(board, *answer),
            )
        })
        .collect()
}

/// The answer in the value column of the row, where 14 characters hold
/// the board and the answer.
fn compact(answer: MonitorAnswer) -> &'static str {
    match answer {
        MonitorAnswer::Khz15 => "15k",
        MonitorAnswer::Khz15And31 => "15-31k",
        MonitorAnswer::Khz31 => "31k",
    }
}

fn board_with(board: Board, answer: MonitorAnswer) -> VideoChoice {
    VideoChoice::Board {
        board,
        monitor: Some(answer),
    }
}

/// True when `a` and `b` open the same output: the same connector, or
/// the same board with the same answer.
fn opens_same(a: &Applied, b: &Applied) -> bool {
    a.open == b.open && (a.open != Open::Dpi || a.choice == b.choice)
}

/// [`NO_DISPLAY_HELP`] for a named connector with no display on it.
fn no_display(open: &Open, displays: &[(String, String)]) -> Option<&'static str> {
    match open {
        Open::Named {
            card: Some(card),
            connector,
        } if !displays.iter().any(|(c, n)| c == card && n == connector) => Some(NO_DISPLAY_HELP),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
