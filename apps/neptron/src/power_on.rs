//! The power-on listener of the recovery hold: it reads the recovery
//! combination before the display opens, and in a run with no display
//! card, so the hold works with no picture.
//!
//! The window ([`PowerOnWindow`]) is [`POWER_ON_RECOVERY_WINDOW_NS`] long.
//! It opens at the later of the first poll of the first run of a boot and
//! the first cue that the user gets: the first picture (the NEPTRON logo),
//! the Caps Lock light of a PC, or, when no cue can come, the first poll.
//! A combination that is down at any time in the window and stays down for
//! [`BLIND_RECOVERY_HOLD_NS`] fires; a hold that started before the window
//! counts from the time the window opens. A hold that fires can end after
//! the window.
//!
//! The window is once per boot: the first run of a boot makes the mark
//! [`WINDOW_MARK_FILE`] in the run folder, and only a run that made it
//! listens before the picture ([`start_plan`]). A run after a relaunch or
//! a crash does not reset the output.
//!
//! The listener does not poll during the display wait: the events stay
//! queued in the devices, and the hotkeys of the run read them, so a hold
//! that starts in the wait counts from the first frame.
//!
//! [`PowerOnWindow`], [`start_plan`] and [`fire_exit`] are pure.
//! [`Listener`] reads the input sources, and the waits take the clock and
//! the pause as arguments, so the tests use a simulated clock. [`LedCue`]
//! owns the thread of the Caps Lock light.

use std::path::Path;

use neptron_backend::InputSource;
use neptron_input::{BLIND_RECOVERY_COMBO, BLIND_RECOVERY_HOLD_NS, MAX_PORTS, PortStates};
use neptron_types::InputEvent;

use crate::pi_output::POWER_ON_RECOVERY_WINDOW_NS;
use crate::video_output::{Applied, MachineFacts, VideoChoice};
use crate::video_restart::{Hold, HoldCheck, IncludeStep, RuleOutput};
use crate::video_start::{IncludeIo, IncludeOutcome, PowerOnHold, carry_out, power_on_hold};

/// The time between two polls of a wait of the listener, in nanoseconds.
pub const LISTEN_POLL_NS: u64 = 20_000_000;

/// The file in the run folder that marks the power-on window of this
/// boot. The run folder is a RAM folder, so a boot starts with no mark.
pub const WINDOW_MARK_FILE: &str = "power-on-window";

/// The power-on window of this boot, as the mark gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowMark {
    /// This run made the mark: its window is the window of the boot.
    Opened,
    /// A run before made it, or this run is a relaunch.
    Earlier,
    /// The mark cannot be made. With no mark a later run could reset the
    /// output again, so this run does not listen either.
    Failed(String),
}

/// Makes the mark at `path` for the first run of a boot, which is not a
/// `relaunch`. Only one run of a boot can make it: the file is created
/// only when it does not exist.
pub fn window_mark(relaunch: bool, path: &Path) -> WindowMark {
    if relaunch {
        return WindowMark::Earlier;
    }
    if let Some(dir) = path.parent()
        && let Err(e) = std::fs::create_dir_all(dir)
    {
        return WindowMark::Failed(format!("cannot make the run folder {}: {e}", dir.display()));
    }
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
    {
        Ok(_) => WindowMark::Opened,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => WindowMark::Earlier,
        Err(e) => WindowMark::Failed(format!(
            "cannot mark the power-on window in {}: {e}",
            path.display()
        )),
    }
}

/// What a start does about the power-on hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartPlan {
    /// No display card and no window: exit with the no-display code now.
    NoCardExit,
    /// No display card, in the window: listen for the whole window.
    NoCardListen,
    /// A display card, in the window: listen before the picture.
    Listen,
    /// A display card, no window: no hold before the picture.
    NoListen,
}

/// The plan of a start with `no_card`, for the window `mark`.
pub fn start_plan(no_card: bool, mark: &WindowMark) -> StartPlan {
    let window = *mark == WindowMark::Opened;
    match (no_card, window) {
        (true, false) => StartPlan::NoCardExit,
        (true, true) => StartPlan::NoCardListen,
        (false, true) => StartPlan::Listen,
        (false, false) => StartPlan::NoListen,
    }
}

/// The window of the recovery hold at power-on, and the hold in it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PowerOnWindow {
    first_poll_ns: Option<u64>,
    cue_ns: Option<u64>,
    down_since_ns: Option<u64>,
    fired: bool,
}

impl PowerOnWindow {
    /// A window with no poll and no cue yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// The first cue at `now_ns`: the first picture, or the Caps Lock
    /// light. A later cue changes nothing.
    pub fn cue(&mut self, now_ns: u64) {
        self.cue_ns.get_or_insert(now_ns);
    }

    /// Takes a poll at `now_ns` that found the combination `down` or not.
    /// True once: at the poll where the hold fires.
    pub fn poll(&mut self, now_ns: u64, down: bool) -> bool {
        self.first_poll_ns.get_or_insert(now_ns);
        if !down {
            self.down_since_ns = None;
            return false;
        }
        let since = *self.down_since_ns.get_or_insert(now_ns);
        if self.fired {
            return false;
        }
        let Some(start) = self.counted_start(since) else {
            return false;
        };
        if now_ns.saturating_sub(start) >= BLIND_RECOVERY_HOLD_NS {
            self.fired = true;
            return true;
        }
        false
    }

    /// When the window opens: the later of the first poll and the first
    /// cue. `None` before both.
    pub fn open_ns(&self) -> Option<u64> {
        Some(self.first_poll_ns?.max(self.cue_ns?))
    }

    /// True when the hold fired.
    pub fn fired(&self) -> bool {
        self.fired
    }

    /// True when no hold can fire any more: it fired, or the window is
    /// over and no hold that started in it is down.
    pub fn ended(&self, now_ns: u64) -> bool {
        if self.fired {
            return true;
        }
        let Some(open) = self.open_ns() else {
            return false;
        };
        let in_progress = self
            .down_since_ns
            .is_some_and(|since| self.counted_start(since).is_some());
        now_ns > open.saturating_add(POWER_ON_RECOVERY_WINDOW_NS) && !in_progress
    }

    /// The time from which a hold down since `since` counts: the later of
    /// `since` and the opening, when that is inside the window.
    fn counted_start(&self, since: u64) -> Option<u64> {
        let open = self.open_ns()?;
        let start = since.max(open);
        (start <= open.saturating_add(POWER_ON_RECOVERY_WINDOW_NS)).then_some(start)
    }
}

/// True when the recovery combination is down on one port of `ports`.
pub fn combination_down(ports: &PortStates) -> bool {
    (0..MAX_PORTS).any(|port| BLIND_RECOVERY_COMBO.iter().all(|c| ports.is_held(port, *c)))
}

/// Reads an input source for the recovery combination, and keeps the
/// window. Only the recovery recogniser is active: no event reaches a
/// menu or a game. The run then takes the source back with the controls
/// that are still down ([`Listener::into_parts`]), so a hold that goes on
/// is seen by the hotkeys of the run.
pub struct Listener<S: InputSource> {
    source: S,
    ports: PortStates,
    events: Vec<InputEvent>,
    latest: Vec<InputEvent>,
    window: PowerOnWindow,
}

impl<S: InputSource> Listener<S> {
    /// A listener on `source`, with a new window.
    pub fn new(source: S) -> Self {
        Self {
            source,
            ports: PortStates::new(),
            events: Vec::new(),
            latest: Vec::new(),
            window: PowerOnWindow::new(),
        }
    }

    /// Polls the source at `now_ns`. True once: when the hold fires.
    pub fn poll(&mut self, now_ns: u64) -> bool {
        self.events.clear();
        self.source.poll(&mut self.events);
        self.ports.apply(&self.events);
        for event in &self.events {
            match self
                .latest
                .iter_mut()
                .find(|e| e.device == event.device && e.control == event.control)
            {
                Some(kept) => kept.value = event.value,
                None => self.latest.push(*event),
            }
        }
        self.window.poll(now_ns, combination_down(&self.ports))
    }

    /// The window, for a cue and for the run that follows.
    pub fn window(&mut self) -> &mut PowerOnWindow {
        &mut self.window
    }

    /// The source, and an event for each control that is down now, for
    /// the first poll of the run.
    pub fn into_parts(self) -> (S, Vec<InputEvent>) {
        let held = self.latest.into_iter().filter(|e| e.value != 0).collect();
        (self.source, held)
    }
}

/// Waits, with `pause` between polls of `poll`, until the hold fires or
/// no hold can fire any more, and says which. `now` reads the clock.
/// `poll` takes the time and gives true when the hold fires. A stop
/// request (`stopped`) ends the wait with no hold.
pub fn wait_for_window(
    listener: &mut Listener<impl InputSource>,
    mut now: impl FnMut() -> u64,
    mut pause: impl FnMut(u64),
    stopped: impl Fn() -> bool,
) -> Hold {
    loop {
        let now_ns = now();
        if listener.poll(now_ns) {
            return Hold::Fired;
        }
        if listener.window.ended(now_ns) || stopped() {
            return Hold::NotSeen;
        }
        pause(LISTEN_POLL_NS);
    }
}

/// Waits for a hold that is down now: polls until it fires or is let go.
/// A combination that is not down at the first poll gives
/// [`Hold::NotSeen`] at once. No cue can come before a restart, so the
/// window opens at the first poll if no cue came: a hold from power-on
/// fires at most [`BLIND_RECOVERY_HOLD_NS`] after the first poll.
pub fn wait_for_hold(
    listener: &mut Listener<impl InputSource>,
    mut now: impl FnMut() -> u64,
    mut pause: impl FnMut(u64),
    stopped: impl Fn() -> bool,
) -> Hold {
    loop {
        let now_ns = now();
        if listener.poll(now_ns) {
            return Hold::Fired;
        }
        listener.window.cue(now_ns);
        let down = listener.window.down_since_ns.is_some();
        if !down || listener.window.ended(now_ns) || stopped() {
            return Hold::NotSeen;
        }
        pause(LISTEN_POLL_NS);
    }
}

/// The check of the recovery hold at the restart decision of the start:
/// [`wait_for_hold`] on a listener, with a clock and a pause.
pub struct ListenHold<'a, I: InputSource, N: FnMut() -> u64, P: FnMut(u64), S: Fn() -> bool> {
    /// The listener of the start.
    pub listener: &'a mut Listener<I>,
    /// The clock.
    pub now: N,
    /// The pause between polls.
    pub pause: P,
    /// A stop request.
    pub stopped: S,
}

impl<I: InputSource, N: FnMut() -> u64, P: FnMut(u64), S: Fn() -> bool> HoldCheck
    for ListenHold<'_, I, N, P, S>
{
    fn check(&mut self) -> Hold {
        wait_for_hold(self.listener, &mut self.now, &mut self.pause, &self.stopped)
    }
}

/// What the start does after a hold that fired before the display opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EarlyFire {
    /// The output is `auto` already, with the right include: no write, and
    /// the usual blind recovery of the run, which the hotkeys of the run
    /// see.
    Usual,
    /// `auto` and its include are written: the machine restarts.
    Reboot,
    /// The recovery changed `neptron.toml` or the old place, and the
    /// include is right: the start goes on with `applied`, which is
    /// `auto`.
    Recovered {
        /// The choice that the run opens.
        applied: Applied,
    },
    /// The start goes on with `applied`, which is `auto`. With no
    /// `notice`, the recovery found nothing to change. With a `notice`, a
    /// write failed: the start takes the output rule and shows the notice,
    /// and nothing restarts.
    Run {
        /// The choice that the run opens.
        applied: Applied,
        /// The notice of a write that failed.
        notice: Option<String>,
    },
}

impl EarlyFire {
    /// What the light shows after this fire: nothing when the recovery
    /// changed nothing or failed.
    pub fn light(&self) -> Option<LightEnd> {
        match self {
            Self::Reboot => Some(LightEnd::Reboot),
            Self::Recovered { .. } => Some(LightEnd::Restore),
            Self::Usual | Self::Run { .. } => None,
        }
    }
}

/// What the run does after the recovery at the restart decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AfterRecovery {
    /// The light to show: none when the recovery changed nothing.
    pub light: Option<LightEnd>,
    /// True when the choice of the run is `auto` now.
    pub auto: bool,
}

/// The light and the choice after the recovery that ended in `outcome`.
/// A light comes only after a change; a failed write leaves the choice
/// of the run as the rule gives it.
pub fn after_recovery(outcome: &IncludeOutcome) -> AfterRecovery {
    match outcome {
        IncludeOutcome::Restart => AfterRecovery {
            light: Some(LightEnd::Reboot),
            auto: false,
        },
        IncludeOutcome::Recovered { .. } => AfterRecovery {
            light: Some(LightEnd::Restore),
            auto: true,
        },
        IncludeOutcome::Run { notice, .. } => AfterRecovery {
            light: None,
            auto: notice.is_none(),
        },
    }
}

/// Acts on a hold that fired before the display opens, in the first run
/// of a boot whose `[video]` holds `current`, on the machine of `facts`:
/// the writes of the recovery ([`power_on_hold`], [`carry_out`]) when the
/// output or the include is not `auto`. Each step goes to `log`.
pub fn act_on_early_fire(
    current: &VideoChoice,
    applied: Applied,
    facts: &MachineFacts,
    rule: RuleOutput,
    io: &mut impl IncludeIo,
    log: &mut Vec<String>,
) -> EarlyFire {
    if power_on_hold(true, 0, current, facts) == PowerOnHold::Usual {
        log.push(
            "the recovery hold fired before the picture; the output is auto already".to_owned(),
        );
        return EarlyFire::Usual;
    }
    match carry_out(IncludeStep::Recover, applied, facts, rule, io, log) {
        IncludeOutcome::Restart => EarlyFire::Reboot,
        IncludeOutcome::Recovered { applied } => EarlyFire::Recovered { applied },
        IncludeOutcome::Run { applied, notice } => EarlyFire::Run { applied, notice },
    }
}

/// How the process goes on after an early fire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FireExit {
    /// Exit with the reboot code.
    Reboot,
    /// Exit with the no-display code: a run with no card.
    NoDisplay,
    /// The start goes on.
    GoOn,
}

/// The exit of a run with `no_card` after `fire`. Only a written include
/// restarts the machine; nothing makes a relaunch, so a write that fails
/// again at each start cannot make a loop.
pub fn fire_exit(fire: &EarlyFire, no_card: bool) -> FireExit {
    match fire {
        EarlyFire::Reboot => FireExit::Reboot,
        _ if no_card => FireExit::NoDisplay,
        _ => FireExit::GoOn,
    }
}

mod light;

pub use light::{
    ACT_BLINK_MS, ACT_LED_DIR, FIRE_BLINKS, FIRE_LIGHT_NS, LedCue, Light, LightEnd, LightError,
    blink, fire_act_led, selected_trigger,
};

#[cfg(test)]
mod tests;
