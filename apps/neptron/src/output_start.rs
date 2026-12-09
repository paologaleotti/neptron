//! The output of a KMS run, decided before the display opens: the plan of
//! [`crate::boot_output`], the switch of a Pi 4 ([`crate::pi_output`]),
//! the wait for a display, the composite fallback and the card.
//!
//! The KMS backend gives the steps that read the machine
//! ([`StartSteps`]); this module decides. A test gives the steps on a
//! made platform and a boot folder of its own.
//!
//! The run must always reach a picture or the recovery hold. A named
//! output that this boot cannot drive does not stop the run: the run
//! takes the rule for this boot, logs it and shows a notice. The setting
//! stays as it is.

use std::path::Path;

use neptron_library::MachineClass;
use neptron_platform::{Matrix, Platform};

use crate::boot_output::{self, KeptOutput, OutputPlan};
use crate::display_wait::auto_output;
use crate::pi_output::{self, PiOutput, Remount};

/// What the start reads from the machine, and the log.
pub trait StartSteps {
    /// How the boot partition is mounted again for a write.
    type Mount: Remount;

    /// The connectors of every card, as sysfs shows them now.
    fn platform(&mut self) -> Platform;

    /// Waits a bounded time for a display that answers: `Some(true)` when
    /// none answered in the longest wait, `Some(false)` when one is ready,
    /// `None` when a stop request ended the wait.
    fn wait(&mut self) -> Option<bool>;

    /// The mount of the boot partition.
    fn mount(&mut self) -> &mut Self::Mount;

    /// Writes one line to the log of the run.
    fn log(&mut self, line: String);
}

/// What the start knows before it reads the machine.
#[derive(Debug, Clone, Copy)]
pub struct StartFacts<'a> {
    /// The connector that the video choice names, already checked
    /// against the cards of this boot (`video_start::open_plan`).
    pub named: Option<&'a str>,
    /// The card of `named`. A named connector opens only on its card.
    pub named_card: Option<&'a str>,
    /// The output of this boot (`None` on the first run of a boot).
    pub kept: Option<&'a KeptOutput>,
    /// True for the first run of a boot: only it switches the output of a
    /// Pi 4 and shows the notice of a name that is not driven.
    pub first_run: bool,
    /// True on an ARM build ([`crate::machine::machine_class`]).
    pub arm: bool,
    /// The boot partition.
    pub boot: &'a Path,
    /// True when the launcher carries out a reboot.
    pub power: bool,
    /// The capability table, for the composite fallback.
    pub matrix: Option<&'a Matrix>,
    /// The names of the cards that the launcher holds (`NEPTRON_DRM_FD`).
    /// The start sees only their connectors. `None` when the launcher
    /// names no card: one card of no name, or no list.
    pub held: Option<&'a [String]>,
}

/// How the start ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Start {
    /// The boot file of a Pi 4 is written: the run ends with a reboot.
    Reboot,
    /// A stop request ended the wait.
    Stopped,
    /// The display opens.
    Open(Opening),
}

/// The output that the display opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opening {
    /// Where the output comes from.
    pub plan: OutputPlan,
    /// The connector to open by name; `None` lets the connector choice of
    /// the backend decide.
    pub output: Option<String>,
    /// The card to open, of the cards of the launcher; `None` for the
    /// first card.
    pub card: Option<String>,
    /// The class of the machine.
    pub machine: MachineClass,
    /// The notice of a named output that this boot does not drive.
    pub notice: Option<String>,
}

/// Decides the output of a KMS run.
pub fn start_output(steps: &mut impl StartSteps, facts: &StartFacts<'_>) -> Start {
    let platform = held_only(steps.platform(), facts.held);
    let machine = crate::machine::machine_class(&platform, facts.arm);
    let state = pi_output::boot_state(&platform, machine);
    let switch = state.filter(|_| facts.first_run);
    let mut plan = boot_output::plan(facts.named, facts.kept, &platform);
    let mut notice = None;
    if let OutputPlan::Named(name) = &plan {
        if let Some(state) = switch
            && switch_at_boot(steps, facts, state, Some(name), false)
        {
            return Start::Reboot;
        }
        if !drivable(&platform, state, name) {
            steps.log(format!(
                "the output {name} cannot be driven in this boot; the setting stays, and the \
                 output rule decides"
            ));
            if facts.first_run {
                notice = Some(not_driven_notice(state, name));
            }
            plan = boot_output::plan(None, facts.kept, &platform);
        }
    }
    let output = match &plan {
        OutputPlan::Named(name) | OutputPlan::Kept(name) => Some(name.clone()),
        OutputPlan::Rule => {
            if let Some(kept) = facts.kept {
                steps.log(format!(
                    "the output of this boot, {}, is gone; the output rule decides again",
                    kept.connector
                ));
            }
            let Some(no_display) = steps.wait() else {
                return Start::Stopped;
            };
            // A dropped name counts as `auto` here: with no display that
            // answers, a Pi 4 in the HDMI state tries composite.
            if let Some(state) = switch
                && switch_at_boot(steps, facts, state, None, no_display)
            {
                return Start::Reboot;
            }
            // A composite connector never reports a display, so the
            // connector choice never takes it: with no display that
            // answers, the composite connector of a TV encoder is opened
            // by name.
            let fallback = auto_output(&held_only(steps.platform(), facts.held), facts.matrix);
            if let Some(name) = &fallback {
                steps.log(format!("no display answers; the output is {name}"));
            }
            fallback
        }
    };
    let card = match (&plan, facts.kept) {
        (OutputPlan::Named(_), _) if facts.named_card.is_some() => {
            facts.named_card.map(str::to_owned)
        }
        (OutputPlan::Kept(_), Some(kept)) if kept.card.is_some() => kept.card.clone(),
        _ => boot_output::card_of(&held_only(steps.platform(), facts.held), output.as_deref()),
    };
    Start::Open(Opening {
        plan,
        output,
        card,
        machine,
        notice,
    })
}

/// True when this boot can drive the named output `name`: a card shows a
/// connector of that name, and on a Pi 4 in `state` the output of the
/// name is the output of the boot. On a Pi 4 the firmware turns the other
/// output off before Linux starts.
pub fn drivable(platform: &Platform, state: Option<PiOutput>, name: &str) -> bool {
    let other_state = state
        .is_some_and(|state| PiOutput::of_connector(name).is_some_and(|wanted| wanted != state));
    !other_state && platform.connector(None, name).is_some()
}

/// The notice of a named output that this boot does not drive.
pub fn not_driven_notice(state: Option<PiOutput>, name: &str) -> String {
    match state {
        Some(state) if PiOutput::of_connector(name).is_some() => {
            let used = match state {
                PiOutput::Hdmi => "HDMI",
                PiOutput::Composite => "composite",
            };
            format!("The video output did not change. This start uses {used}.")
        }
        _ => {
            format!("The output {name} is not on this machine. The output is chosen automatically.")
        }
    }
}

/// `platform` with only the connectors of the cards in `held`: a card that
/// sysfs shows but the launcher does not hold cannot be opened. `None`
/// keeps every connector.
pub fn held_only(mut platform: Platform, held: Option<&[String]>) -> Platform {
    if let Some(held) = held {
        platform.connectors.retain(|c| held.contains(&c.card));
    }
    platform
}

/// [`pi_output::switch_at_boot`] with the steps of the start.
fn switch_at_boot(
    steps: &mut impl StartSteps,
    facts: &StartFacts<'_>,
    state: PiOutput,
    named: Option<&str>,
    no_display: bool,
) -> bool {
    let mut lines = Vec::new();
    let reboot = pi_output::switch_at_boot(
        facts.boot,
        state,
        named,
        no_display,
        facts.power,
        steps.mount(),
        |line| lines.push(line),
    );
    for line in lines {
        steps.log(line);
    }
    reboot
}

#[cfg(test)]
mod tests;
