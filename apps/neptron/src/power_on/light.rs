//! The light of the power-on hold: the cue of the window on a PC.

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

#[cfg(test)]
mod tests;
