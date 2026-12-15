//! The machine restarts that the start makes for the boot include, and
//! the guards that stop a restart loop.
//!
//! The start restarts the machine only when the include does not match
//! the choice. Two guards stop a loop:
//!
//! - The loop guard: an include that matches but that the boot does not
//!   show (a connector of the other state of a Pi 4 that the firmware did
//!   not bring) writes nothing and restarts nothing. The run takes the
//!   output rule with [`did_not_change_notice`].
//! - The restart counter ([`RESTARTS_FILE`]): the restarts that the start
//!   made in a row with no run that reached its frame loop. At
//!   [`PRESTART_RESTARTS_MAX`] the start restarts no more and takes the
//!   output rule with [`no_effect_notice`]. It covers an include that never
//!   comes to match: a write that reads back different, a firmware that
//!   rewrites the file, a fault not yet known.
//!
//! Before a restart the start checks for the recovery hold
//! ([`HoldCheck`]): a hold that fires there acts in place of the restart,
//! so a hold works also when every start restarts at once.
//!
//! Everything here is pure but [`read_counter`] and [`write_counter`].

use std::io;
use std::path::Path;

use crate::video_output::{IncludeForms, Model};

/// The file of the restart counter in the state folder.
pub const RESTARTS_FILE: &str = "video-restarts";

/// The machine restarts that the start makes in a row, with no run that
/// reaches its frame loop, before it stops restarting.
pub const PRESTART_RESTARTS_MAX: u32 = 1;

/// The value of a counter file that does not parse: the guard holds, so a
/// damaged counter never makes a loop.
const DAMAGED_COUNTER: u32 = PRESTART_RESTARTS_MAX;

/// What the start read of the counter file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CounterRead {
    /// No file: no restart was made.
    Missing,
    /// The text of the file.
    Text(String),
    /// The file is there but cannot be read.
    Unreadable,
}

/// The value of the counter: 0 with no file, the number of the file, and
/// [`PRESTART_RESTARTS_MAX`] for a file that does not parse or cannot be
/// read.
pub fn counter_value(read: &CounterRead) -> u32 {
    match read {
        CounterRead::Missing => 0,
        CounterRead::Text(text) => text.trim().parse().unwrap_or(DAMAGED_COUNTER),
        CounterRead::Unreadable => DAMAGED_COUNTER,
    }
}

/// Reads the counter file at `path`.
pub fn read_counter(path: &Path) -> CounterRead {
    match std::fs::read_to_string(path) {
        Ok(text) => CounterRead::Text(text),
        Err(e) if e.kind() == io::ErrorKind::NotFound => CounterRead::Missing,
        Err(_) => CounterRead::Unreadable,
    }
}

/// Writes `value` to the counter file at `path`: temp file, `fsync`,
/// rename.
///
/// # Errors
///
/// The error of the write.
pub fn write_counter(path: &Path, value: u32) -> io::Result<()> {
    crate::atomic::write(path, format!("{value}\n").as_bytes())
}

/// The value to store when a run reaches its frame loop: 0 when the
/// include of the boot matches the choice and the counter is not 0 yet,
/// else nothing. A run on the safe rule after a stopped restart has an
/// include that does not match, so it leaves the counter as it is, and
/// the next boot does not restart either.
pub fn reset_after_frame_loop(counter: u32, include_matches: bool) -> Option<u32> {
    (include_matches && counter != 0).then_some(0)
}

/// The value to store when a run reaches its frame loop, for the choice
/// of the file whose include forms are `forms` (`None` on a machine with
/// no include), when the include of the boot is `include`: the choice of
/// the file, not the rule that a stopped restart takes, so the safe run
/// leaves the counter ([`reset_after_frame_loop`]).
pub fn counter_after_ready(
    counter: u32,
    forms: Option<&IncludeForms>,
    include: &str,
) -> Option<u32> {
    reset_after_frame_loop(counter, forms.is_none_or(|f| f.accepts(include)))
}

/// What a check of the recovery hold found at the restart decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    /// The recovery combination is not down, or was let go before the
    /// hold fired.
    NotSeen,
    /// The combination was held for the whole hold time.
    Fired,
}

/// Reads the keys and pads that are down and, when the recovery
/// combination is down, waits for the hold (at most the hold time from
/// the first poll).
pub trait HoldCheck {
    /// The result of the check.
    fn check(&mut self) -> Hold;
}

/// The check of a start that reads no input before the display opens: it
/// sees no hold, and the restart goes on.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoInputYet;

impl HoldCheck for NoInputYet {
    fn check(&mut self) -> Hold {
        Hold::NotSeen
    }
}

/// What the first run of a boot does about the boot include.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IncludeStep {
    /// The include matches the choice, or the machine has none: nothing
    /// to write.
    Matches,
    /// Write `text`, read it back, store `counter`, then restart the
    /// machine. A failure of any of these takes the safe rule instead.
    Restart {
        /// The text of the include.
        text: String,
        /// The value of the counter to store before the restart.
        counter: u32,
    },
    /// The include does not match and the start makes no restart: the run
    /// takes the output rule, as `auto`, with the include left as it is.
    SafeRule(Stopped),
    /// The recovery hold fired at the restart decision: the start writes
    /// `auto` in place of the restart, and the restart that follows does
    /// not count.
    Recover,
}

/// Why the start makes no restart for an include that does not match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stopped {
    /// The counter is at [`PRESTART_RESTARTS_MAX`].
    Counter,
    /// The launcher carries out no reboot.
    NoPower,
}

/// Decides what the first run of a boot does about the include of the
/// choice, whose accepted forms are `forms` (`None` on a machine with no
/// include), when the boot read `include`. `counter` is the value of the
/// restart counter, and `power` says whether the launcher carries out a
/// reboot. The hold is checked only right before a restart.
pub fn include_step(
    forms: Option<&IncludeForms>,
    include: &str,
    counter: u32,
    power: bool,
    hold: &mut impl HoldCheck,
) -> IncludeStep {
    let Some(forms) = forms else {
        return IncludeStep::Matches;
    };
    if forms.accepts(include) {
        return IncludeStep::Matches;
    }
    if !power {
        return IncludeStep::SafeRule(Stopped::NoPower);
    }
    if counter >= PRESTART_RESTARTS_MAX {
        return IncludeStep::SafeRule(Stopped::Counter);
    }
    match hold.check() {
        Hold::Fired => IncludeStep::Recover,
        Hold::NotSeen => IncludeStep::Restart {
            text: forms.text.clone(),
            counter: counter + 1,
        },
    }
}

/// The output that the rule of the machine gives, as the notices name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleOutput {
    /// HDMI.
    Hdmi,
    /// Composite.
    Composite,
    /// The output rule decides after the wait.
    Automatic,
}

impl RuleOutput {
    /// The output of the rule of a boot of `model` that shows a composite
    /// connector when `composite` is true. Only a Pi 4 is in one state at
    /// a boot: the firmware turns HDMI off when composite is on.
    pub fn of_boot(model: Model, composite: bool) -> Self {
        match (model, composite) {
            (Model::Pi4, true) => Self::Composite,
            (Model::Pi4, false) => Self::Hdmi,
            _ => Self::Automatic,
        }
    }

    /// The words of the notices. The rule of the machine is the value
    /// `Auto` of the Video output row, written as the row writes it.
    pub fn words(self) -> &'static str {
        match self {
            Self::Hdmi => "HDMI",
            Self::Composite => "composite",
            Self::Automatic => "Auto",
        }
    }
}

/// The notice of the loop guard: the include matches, but the boot does
/// not show the output.
pub fn did_not_change_notice(rule: RuleOutput) -> String {
    format!(
        "The video output did not change. This start uses {}.",
        rule.words()
    )
}

/// The sentence that a notice of a stopped restart ends with when the
/// start wrote the `auto` include in place of an include that drives
/// board pins: the kernel of this boot set the pins already, so only the
/// next start of the machine leaves them off.
pub const PINS_OFF_SENTENCE: &str = "The RGB board pins turn off at the next restart.";

/// `notice` with [`PINS_OFF_SENTENCE`] at its end.
pub fn pins_off_notice(notice: &str) -> String {
    format!("{notice} {PINS_OFF_SENTENCE}")
}

/// The notice of a restart that the counter stopped.
pub fn no_effect_notice(rule: RuleOutput) -> String {
    format!(
        "The video output did not take effect after a restart. This start uses {}. See the log.",
        rule.words()
    )
}

#[cfg(test)]
mod tests;
