//! The lights of the power-on hold: the cue of the window on a PC, and
//! the light at the fire on a Pi and on a PC.

use std::path::Path;
use std::sync::mpsc::{self, SyncSender};
use std::thread::JoinHandle;
use std::time::Duration;

/// A light that NEPTRON can turn on and off: the Caps Lock light of every
/// keyboard of a PC.
pub trait Light: Send + 'static {
    /// Turns the light on or off. Gives false when there is no light to
    /// set, such as a PC with no keyboard.
    ///
    /// # Errors
    ///
    /// [`LightError::Device`] with the error of the device.
    fn set(&mut self, on: bool) -> Result<bool, LightError>;
}

/// Why a light was not set.
#[derive(Debug, thiserror::Error)]
pub enum LightError {
    /// The device of the light refused the change.
    #[error("cannot turn {light} {}: {source}", if *on { "on" } else { "off" })]
    Device {
        /// The light, for the log, such as "the Caps Lock light".
        light: &'static str,
        /// The state that was asked: true for on.
        on: bool,
        /// The error of the device.
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
}

/// What the thread of a [`LedCue`] is told: turn the light off now.
struct LedOrder;

/// The cue of the window on a PC: the Caps Lock light, on from the first
/// poll until the window closes. A thread owns the light, so the light
/// goes off on time while the start waits for a display. The cue owns the
/// thread: dropping it turns the light off and joins the thread.
pub struct LedCue {
    orders: SyncSender<LedOrder>,
    thread: Option<JoinHandle<Vec<String>>>,
}

impl LedCue {
    /// Starts the thread that turns `light` on, and off after `on_ns` or
    /// at the drop of the cue. Only the thread sets the light, so a thread
    /// that does not start leaves it off. Gives the cue when the light went
    /// on, and the log lines.
    pub fn start(mut light: impl Light, on_ns: u64) -> (Option<Self>, Vec<String>) {
        let (orders, inbox) = mpsc::sync_channel(1);
        let (ready_tx, ready) = mpsc::sync_channel(1);
        let spawned = std::thread::Builder::new()
            .name("neptron-led-cue".to_owned())
            .spawn(move || {
                let mut log = Vec::new();
                let on = light.set(true);
                let lit = matches!(on, Ok(true));
                // The receiver waits for this one answer; a dropped
                // receiver needs no answer.
                let _ = ready_tx.send(on);
                if !lit {
                    return log;
                }
                // A stop, the end of the time and a dropped cue all mean
                // the same: the light goes off now.
                let _ = inbox.recv_timeout(Duration::from_nanos(on_ns));
                if let Err(e) = light.set(false) {
                    log.push(format!("the Caps Lock light does not turn off: {e}"));
                }
                log
            });
        let thread = match spawned {
            Ok(thread) => thread,
            Err(e) => {
                return (
                    None,
                    vec![format!(
                        "no thread for the Caps Lock light ({e}); no cue before the picture"
                    )],
                );
            }
        };
        let mut cue = Self {
            orders,
            thread: Some(thread),
        };
        match ready.recv() {
            Ok(Ok(true)) => (Some(cue), Vec::new()),
            Ok(Ok(false)) => {
                let mut log = cue.stop();
                log.push(
                    "no keyboard with a Caps Lock light; no cue before the picture".to_owned(),
                );
                (None, log)
            }
            Ok(Err(e)) => {
                let mut log = cue.stop();
                log.push(format!("the Caps Lock light does not turn on: {e}"));
                (None, log)
            }
            Err(_) => (None, cue.stop()),
        }
    }

    /// Turns the light off now, joins the thread, and gives its log lines.
    pub fn finish(mut self) -> Vec<String> {
        self.stop()
    }

    fn stop(&mut self) -> Vec<String> {
        // A full channel holds a stop already, and a closed one has a
        // thread that ended: both are fine.
        let _ = self.orders.try_send(LedOrder);
        self.thread
            .take()
            .map(|thread| thread.join().unwrap_or_default())
            .unwrap_or_default()
    }
}

impl Drop for LedCue {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The number of blinks of a light at the fire of the hold.
pub const FIRE_BLINKS: u32 = 3;

/// The time on and the time off of a blink at the fire, in milliseconds.
pub const ACT_BLINK_MS: u32 = 100;

/// How long the activity LED blinks before NEPTRON gives it back its
/// trigger, when no machine restart follows, in nanoseconds.
pub const FIRE_LIGHT_NS: u64 = 1_000_000_000;

/// Blinks `light` [`FIRE_BLINKS`] times, [`ACT_BLINK_MS`] on and off, with
/// `pause` (nanoseconds) between the changes, and leaves it off. Gives the
/// log line of a light that cannot be set.
pub fn blink(light: &mut impl Light, mut pause: impl FnMut(u64)) -> Option<String> {
    let step_ns = u64::from(ACT_BLINK_MS) * 1_000_000;
    for _ in 0..FIRE_BLINKS {
        for on in [true, false] {
            if let Err(e) = light.set(on) {
                return Some(format!("the Caps Lock light does not blink: {e}"));
            }
            pause(step_ns);
        }
    }
    None
}

/// The folder of the activity LED of a Raspberry Pi, below the sysfs
/// root. The name is not verified on every model (OP-141).
pub const ACT_LED_DIR: &str = "class/leds/ACT";

/// What comes after the light of a recovery that wrote its files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LightEnd {
    /// The machine restarts: the LED blinks until the restart.
    Reboot,
    /// NEPTRON restarts or the start goes on: the LED blinks for
    /// [`FIRE_LIGHT_NS`] and then gets its trigger back.
    Restore,
}

/// The trigger that the sysfs file `trigger` of a LED selects: the name
/// in brackets.
pub fn selected_trigger(text: &str) -> Option<&str> {
    text.split_whitespace()
        .find_map(|word| word.strip_prefix('[')?.strip_suffix(']'))
}

/// Makes the activity LED of a Pi below the sysfs root `sysfs` blink fast:
/// the `timer` trigger, [`ACT_BLINK_MS`] on and off. With
/// [`LightEnd::Restore`] it waits [`FIRE_LIGHT_NS`] with `pause`, then
/// writes the trigger it read first back. Gives the log lines: what it
/// did, or why it skipped the light.
pub fn fire_act_led(sysfs: &Path, end: LightEnd, mut pause: impl FnMut(u64)) -> Vec<String> {
    let dir = sysfs.join(ACT_LED_DIR);
    let trigger = dir.join("trigger");
    let old = match std::fs::read_to_string(&trigger) {
        Ok(text) => selected_trigger(&text).map(str::to_owned),
        Err(e) => {
            return vec![format!(
                "no activity LED at {} ({e}); the recovery shows no light",
                dir.display()
            )];
        }
    };
    let ms = ACT_BLINK_MS.to_string();
    // The kernel makes delay_on and delay_off only when the trigger is
    // timer, so the trigger goes first.
    for (file, value) in [
        ("trigger", "timer"),
        ("delay_on", ms.as_str()),
        ("delay_off", ms.as_str()),
    ] {
        let path = dir.join(file);
        if let Err(e) = std::fs::write(&path, value) {
            let mut log = vec![format!(
                "the activity LED does not blink: cannot write {value} to {}: {e}",
                path.display()
            )];
            // A timer with no delays of ours is not the light of the
            // recovery: the LED gets the trigger it had.
            if file != "trigger"
                && let Some(old) = &old
                && let Err(e) = std::fs::write(&trigger, old)
            {
                log.push(format!("cannot write {old} to {}: {e}", trigger.display()));
            }
            return log;
        }
    }
    if end == LightEnd::Reboot {
        return vec![format!(
            "the activity LED blinks every {ACT_BLINK_MS} ms until the restart"
        )];
    }
    pause(FIRE_LIGHT_NS);
    let Some(old) = old else {
        return vec!["the activity LED had no trigger to give back; it keeps blinking".to_owned()];
    };
    match std::fs::write(&trigger, &old) {
        Ok(()) => vec![format!(
            "the activity LED blinked every {ACT_BLINK_MS} ms, and has its trigger {old} again"
        )],
        Err(e) => vec![format!(
            "the activity LED keeps blinking: cannot write {old} to {}: {e}",
            trigger.display()
        )],
    }
}

#[cfg(test)]
mod tests;
