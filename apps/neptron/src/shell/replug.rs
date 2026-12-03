//! Another monitor during a run: the display watch reads the connectors,
//! and the guard decides again for the new monitor, as at a start that
//! never prompts.

use neptron_backend::{AudioSink, Clock, Display, InputSource};
use neptron_input::PadRoster;
use neptron_video::DisplayConfig;

use super::Shell;
use crate::display::Detected;
use crate::display_watch::{DISPLAY_WATCH_PERIOD_NS, Seen};
use crate::record;

impl<D: Display, S: AudioSink, I: InputSource + PadRoster, C: Clock + Clone> Shell<D, S, I, C> {
    /// Asks the display watch for a read once per
    /// [`DISPLAY_WATCH_PERIOD_NS`], and acts on the reads that show
    /// another monitor on the driven connector
    /// ([`crate::display_watch::ReplugFilter`]). It never waits.
    pub(super) fn poll_display(&mut self, now_ns: u64) {
        let Some(watch) = &self.display_watch else {
            return;
        };
        if now_ns >= self.display_next_ns {
            watch.request();
            self.display_next_ns = now_ns.saturating_add(DISPLAY_WATCH_PERIOD_NS);
        }
        let Some(read) = watch.poll() else {
            return;
        };
        let seen = self.replug.take(
            &read,
            self.runtime.card.as_deref(),
            &self.runtime.output,
            self.runtime.subconnector.as_deref(),
            &self.here.monitor,
        );
        match seen {
            Seen::Nothing => {}
            Seen::Disconnected => {
                self.log(format!(
                    "display: {} reads disconnected",
                    self.runtime.output
                ));
            }
            Seen::EdidLost => {
                self.log(format!(
                    "display: {} gives no EDID; the monitor stays until the connector reads disconnected",
                    self.runtime.output
                ));
            }
            Seen::Another(detected) => self.another_display(*detected, now_ns),
        }
    }

    /// The run continues on `detected`, the display that the watch read:
    /// the new place, the safe default of the new monitor, and the guard's
    /// decision for it. A change that waits for a Keep ends with no
    /// notice.
    fn another_display(&mut self, mut detected: Detected, now_ns: u64) {
        let Some(caps) = self.with_engine(|_, engine| *engine.display().caps()) else {
            return;
        };
        detected = detected.with_tv(self.runtime.tv_standards.clone());
        detected.fit_to(&caps);
        let identity = detected.identity();
        self.log(format!(
            "display: another monitor on {}: {} to {identity}",
            self.runtime.output, self.here.monitor
        ));
        self.here.monitor = identity;
        self.detected = detected;
        // The waiting changes belong to the monitor before; the settings
        // in memory go back to the stored ones before the decision.
        self.roll_back();
        self.snap.confirm = None;
        self.sixty_hz_ended(None);
        self.follow_stored_monitor();
        let last_known_good = record::last_known_good(&self.places, &self.here, |r| {
            self.detected.rebuild(&self.presets, r)
        });
        let last_known_good = self.detected.usable_last_known_good(
            &self.presets,
            &self.config.monitor(),
            last_known_good,
        );
        let wanted = self.display_config().unwrap_or_else(|| DisplayConfig {
            monitor: self.safe.monitor.clone(),
            settings: self.safe.settings,
        });
        let trusted = self.detected.trusts(&self.config.monitor());
        let safe = self.safe.clone();
        let step = self.with_engine(|guard, engine| {
            guard.replug(last_known_good, wanted, safe, trusted, engine)
        });
        if let Some(step) = step {
            self.on_guard(step, now_ns);
        }
        self.refresh_profile();
        self.reload_page();
    }
}
