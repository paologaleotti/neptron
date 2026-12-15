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
            watch.request(now_ns);
            self.display_next_ns = now_ns.saturating_add(DISPLAY_WATCH_PERIOD_NS);
        }
        let Some(read) = watch.poll() else {
            return;
        };
        if let Some(probe) = &read.probe {
            self.log_probe(probe, "after a change");
        }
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
                // The picture on the wire and the safe default stay, but a
                // new proposal must not come from an EDID that is gone.
                self.detected = Detected {
                    edid: None,
                    panel: None,
                    ..self.detected.clone()
                };
            }
            Seen::EdidBack(detected) => {
                self.log(format!(
                    "display: {} gives its EDID again",
                    self.runtime.output
                ));
                self.take_detection(*detected);
            }
            Seen::Another(detected) => self.another_display(*detected, now_ns),
        }
    }

    /// Logs the result of a forced probe of the driven connector, which
    /// ran `when`.
    pub(super) fn log_probe(
        &mut self,
        probe: &Result<neptron_kms::ProbedStatus, neptron_kms::ProbeError>,
        when: &str,
    ) {
        let line = match probe {
            Ok(status) => format!(
                "display: {} probed {when}: {}",
                self.runtime.output,
                match status {
                    neptron_kms::ProbedStatus::Connected => "connected",
                    neptron_kms::ProbedStatus::Disconnected => "disconnected",
                    neptron_kms::ProbedStatus::Unknown => "unknown",
                }
            ),
            Err(e) if e.is_final() => format!("display: {e}; no more probes in this run"),
            Err(e) => format!("display: {e}; the next change probes again"),
        };
        self.log(line);
    }

    /// The run takes `detected`, a read of the watch, as its detection:
    /// with the TV standards and the wire of the run, fitted to the caps of
    /// the display, and with the caps of the engine that follow it.
    fn take_detection(&mut self, mut detected: Detected) {
        let Some(caps) = self.with_engine(|_, engine| *engine.display().caps()) else {
            return;
        };
        detected = detected
            .with_tv(self.runtime.tv_standards.clone())
            .with_wire(self.runtime.drives_wire);
        detected.fit_to(&caps);
        self.detected = detected;
        self.follow_display_caps();
    }

    /// The caps of the engine follow the display that the run detects now,
    /// by the rule of the open: [`Detected::policy_caps`] on the caps that
    /// the display opened with, as a limit that only cuts them
    /// ([`neptron_video::VideoEngine::limit_caps`]). So a VGA converter
    /// that comes during a run gets the floor of
    /// [`crate::display::CONVERTER_PCLOCK_MIN_HZ`] as at a boot on it. A run
    /// that drives no wire keeps the caps of its window, as at the open.
    pub(super) fn follow_display_caps(&mut self) {
        if !self.runtime.drives_wire {
            return;
        }
        let Some(opened) = self.with_engine(|_, engine| *engine.display().caps()) else {
            return;
        };
        let limit = self.detected.policy_caps(&opened);
        self.with_engine(|_, engine| engine.limit_caps(limit));
    }

    /// The run continues on `detected`, the display that the watch read:
    /// the new place, the safe default of the new monitor, and the guard's
    /// decision for it. A change that waits for a Keep ends with no
    /// notice.
    fn another_display(&mut self, detected: Detected, now_ns: u64) {
        if self.with_engine(|_, _| ()).is_none() {
            return;
        }
        let identity = detected.identity();
        self.log(format!(
            "display: another monitor on {}: {} to {identity}",
            self.runtime.output, self.here.monitor
        ));
        self.here.monitor = identity;
        self.take_detection(detected);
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
            &self.monitor_setting(),
            last_known_good,
        );
        let wanted = self.display_config().unwrap_or_else(|| DisplayConfig {
            monitor: self.safe.monitor.clone(),
            settings: self.safe.settings,
        });
        let trusted = self.detected.trusts(&self.monitor_setting());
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
