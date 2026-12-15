//! The guard's events: the confirm dialog, the settings writes that wait
//! for a confirmation, the notices, the record and the blind recovery.

use neptron_backend::{AudioSink, Clock, Display, InputSource};
use neptron_input::PadRoster;
use neptron_settings::{
    DISPLAY_MONITOR, DISPLAY_REFRESH_POLICY, DISPLAY_STYLE, DISPLAY_TV, Level, Value,
};
use neptron_ui::snapshot::NoticeKind;
use neptron_video::{
    DisplayConfig, Guard, GuardEvent, GuardRecord, GuardStep, RevertReason, SafeReason, VideoEngine,
};

use super::video_output::PowerOnFire;
use super::{PendingChange, Shell, Stage};
use crate::display::{Detected, tv_setting, tv_standard};
use crate::display_watch::{Fallback, RecoveryView};
use crate::outbox::Job;
use crate::record;

/// The length of the audio cue of the blind recovery, in milliseconds.
const CUE_MS: u32 = 200;
/// The pitch of the cue, in hertz.
const CUE_HZ: u32 = 880;
/// The amplitude of the cue: a quarter of full scale.
const CUE_LEVEL: i16 = 8_192;

/// The notice when another monitor during the run gets the safe picture.
pub const OTHER_DISPLAY_TEXT: &str = "Another display: safe picture in use.";

impl<D: Display, S: AudioSink, I: InputSource + PadRoster, C: Clock + Clone> Shell<D, S, I, C> {
    /// Calls `f` with the guard and the engine of the stage. `None` after
    /// the game ended.
    pub(super) fn with_engine<R>(
        &mut self,
        f: impl FnOnce(&mut Guard, &mut VideoEngine<D>) -> R,
    ) -> Option<R> {
        let engine = match &mut self.stage {
            Stage::List(list) => &mut list.engine,
            Stage::Game(game) => game.session.video_mut(),
            Stage::Ended => return None,
        };
        Some(f(&mut self.guard, engine))
    }

    /// Sends `record` to the writer thread, with its last known good as
    /// the entry of this place and the entries of the other places as
    /// they are.
    pub(super) fn save_record(&mut self, record: GuardRecord) {
        self.places = record::merge(&self.places, &self.here, record.last_known_good.as_ref());
        self.outbox.send(Job::Record {
            record,
            places: self.places.clone(),
        });
    }

    /// Acts on one step of the guard.
    pub(super) fn on_guard(&mut self, step: GuardStep, now_ns: u64) {
        // The engine sets the mode of a change at the next present, which
        // can block; the launcher must know the deadline before it.
        let left = self
            .guard
            .pending()
            .map(|prompt| prompt.deadline_ns.saturating_sub(now_ns));
        if step.event == Some(GuardEvent::Confirmed) {
            self.runtime.pulse.kept();
        } else {
            self.runtime.pulse.prompt(left);
        }
        if let Some(record) = step.save {
            self.save_record(record);
        }
        let Some(event) = step.event else {
            return;
        };
        self.log(format!("guard: {event:?}"));
        match event {
            GuardEvent::PromptOpened(_) => {
                self.nav.hold_back();
                self.refresh_view(now_ns);
            }
            GuardEvent::Confirmed => {
                let changes = std::mem::take(&mut self.pending);
                self.write_pending(changes);
                self.snap.confirm = None;
                self.sixty_hz_ended(None);
                self.follow_stored_monitor();
            }
            GuardEvent::Reverted {
                reason,
                rewrite,
                changed,
            } => {
                self.roll_back();
                if let Some(config) = rewrite {
                    self.rewrite_global(&config);
                }
                self.snap.confirm = None;
                let replaced = self.sixty_hz_ended(Some(reason));
                if let Some(text) = reverted_text(reason).filter(|_| changed && !replaced) {
                    self.notice(NoticeKind::Info, text.to_owned());
                }
                self.cue_if_no_signal();
            }
            GuardEvent::SafeMode(reason) => {
                self.roll_back();
                self.sixty_hz_ended(None);
                self.snap.confirm = None;
                if reason == SafeReason::Recovery {
                    self.play_cue();
                } else {
                    self.cue_if_no_signal();
                }
                self.notice(NoticeKind::Warning, safe_text(reason).to_owned());
            }
            GuardEvent::GoodBoot => {}
        }
        self.refresh_profile();
        self.reload_page();
    }

    /// The blind recovery hotkey: the safe default, in every screen and
    /// state, also with a dialog open. With a safe default that gives no
    /// signal, the guard tries the settings under a prompt instead: the
    /// tone and the notice of the recovery come with it.
    pub(super) fn recover(&mut self, now_ns: u64) {
        let fire = self.power_on_recovery(now_ns);
        if fire == PowerOnFire::Done {
            return;
        }
        // One sound for one fire: a hold at power-on beeped, so its usual
        // recovery plays no cue on top.
        self.cue_muted = fire == PowerOnFire::UsualBeeped;
        self.recover_usual(now_ns);
        self.cue_muted = false;
    }

    /// The usual blind recovery: the safe default, or the settings under a
    /// prompt, with the cue and the notice.
    fn recover_usual(&mut self, now_ns: u64) {
        self.detect_again(now_ns);
        if let Some(step) = self.with_engine(|guard, engine| guard.recover(engine)) {
            let prompt = matches!(step.event, Some(GuardEvent::PromptOpened(_)));
            self.on_guard(step, now_ns);
            if prompt {
                self.play_cue();
                self.notice(
                    NoticeKind::Warning,
                    safe_text(SafeReason::Recovery).to_owned(),
                );
            }
        }
    }

    /// The tone of the blind recovery when the guard has put no signal on
    /// the engine: the user sees nothing, so the tone tells that the
    /// output is off on purpose.
    fn cue_if_no_signal(&mut self) {
        if self.guard.active().monitor.gives_no_signal() {
            self.play_cue();
        }
    }

    /// Reads the display on the driven connector again, then decides the
    /// safe default again ([`Self::follow_stored_monitor`]). The display
    /// watch reads once per second and cannot see every monitor (a CRT
    /// with no EDID, a monitor behind a KVM switch whose status stays
    /// `connected`), so the monitor on the connector can differ from the
    /// one the run knows, and the safe default it knows can be unsafe for
    /// it. So the watch probes the connector and reads it at once
    /// ([`Self::recovery_view`]). A read that fails drops the EDID of the
    /// detection, so the safe default is that of a display with no EDID.
    fn detect_again(&mut self, now_ns: u64) {
        let Some(caps) = self.with_engine(|_, engine| *engine.display().caps()) else {
            return;
        };
        // The safe default follows the stored setting, not a change that
        // waits for a Keep: the recovery ends that change.
        self.roll_back();
        let read = match self.recovery_view(now_ns) {
            RecoveryView::Watch { platform, probe } => {
                if let Some(probe) = probe {
                    self.log_probe(&probe, "at the recovery");
                }
                Ok(platform)
            }
            RecoveryView::ReadHere(fallback) => self.read_here(fallback),
        };
        match read {
            Ok(platform) => {
                let mut detected = Detected::of_on(
                    &platform,
                    self.runtime.card.as_deref(),
                    &self.runtime.output,
                    self.runtime.subconnector.as_deref(),
                )
                .with_tv(self.runtime.tv_standards.clone())
                .with_place(self.place_identity())
                .with_wire(self.runtime.drives_wire);
                detected.fit_to(&caps);
                let identity = detected.identity();
                if identity != self.here.monitor {
                    self.log(format!(
                        "display: the monitor on {} changed from {} to {identity}",
                        self.runtime.output, self.here.monitor
                    ));
                    self.here.monitor = identity;
                }
                self.detected = detected;
            }
            Err(e) => {
                self.log(format!(
                    "display: cannot read the display again ({e}); the safe default takes no EDID"
                ));
                // The monitor can have changed during the run, so the EDID
                // of the boot no longer counts. The identity of the place
                // stays: nothing says that it changed.
                self.detected = Detected {
                    edid: None,
                    panel: None,
                    ..self.detected.clone()
                };
            }
        }
        self.follow_display_caps();
        self.follow_stored_monitor();
        // The recovery tries the settings under a prompt when the safe
        // default gives no signal: they must be those of the display read
        // now, not those of the monitor of the boot.
        let wanted = self.display_config().unwrap_or_else(|| self.safe.clone());
        self.guard.set_wanted(wanted);
    }

    /// The view of the display for the blind recovery at `now_ns`: the
    /// probe and the read of the watch, when it answers in
    /// [`crate::display_watch::RECOVERY_PROBE_WAIT_NS`] of real time.
    ///
    /// The frame thread waits for the answer here, an exception to the
    /// rule that it never blocks on a channel, only in the blind recovery,
    /// a rare action that the user holds for 5 s because the picture is
    /// lost. The probe can hang for seconds on a DDC bus, so it runs on
    /// the watch thread. The bound of the wait on the channel is 1 s of
    /// real time. A probe that still runs after it holds its kernel locks,
    /// so the fallback read of the `edid` file and the modeset of the
    /// recovery can wait in the kernel for the rest of that probe.
    fn recovery_view(&mut self, now_ns: u64) -> RecoveryView {
        let Some(watch) = &self.display_watch else {
            return RecoveryView::ReadHere(Fallback::NoWatch);
        };
        let ask = match watch.ask_recovery(now_ns) {
            Ok(ask) => ask,
            Err(fallback) => return RecoveryView::ReadHere(fallback),
        };
        ask.take(watch.wait_recovery(&ask))
    }

    /// Reads the connectors on the frame thread, when the watch gave no
    /// read for the recovery. This is an exception to the rule that the
    /// frame thread does no file I/O. Its bound: one read of the small
    /// sysfs files of the DRM connectors, only in the blind recovery.
    fn read_here(&mut self, fallback: Fallback) -> Result<neptron_platform::Platform, String> {
        if let Fallback::ReadFailed { probe: Some(probe) } = &fallback {
            self.log_probe(probe, "at the recovery");
        }
        if fallback != Fallback::NoWatch {
            self.log(format!(
                "display: {fallback}; the recovery reads the display itself"
            ));
        }
        neptron_platform::detect(&self.paths.sysfs).map_err(|e| e.to_string())
    }

    /// Decides the safe default again from the detection and the stored
    /// `display.monitor`, and gives it to the guard: after a kept change of
    /// the monitor, at the blind recovery, and for another monitor during
    /// the run. When no safe default can be made, it is no signal: the one
    /// before can belong to another monitor. It reads no file.
    pub(super) fn follow_stored_monitor(&mut self) {
        let (safe, error) = self
            .detected
            .safe_or_no_signal(&self.presets, &self.monitor_setting());
        if let Some(e) = error {
            self.log(format!("display: {e}; the safe default is no signal"));
        }
        if safe != self.safe {
            self.log(format!(
                "display: the safe default is now {}",
                safe.monitor.profile().id
            ));
        }
        self.safe = safe.clone();
        self.guard.set_safe(safe);
    }

    /// Puts the safe default on the engine for this run, with `notice`.
    /// The guard records safe mode, so the next start that can write its
    /// record starts in it too, until the user confirms a configuration.
    pub(super) fn safe_for_this_run(&mut self, notice: String) {
        if let Some(step) = self.with_engine(|guard, engine| guard.recover(engine)) {
            if let Some(record) = step.save {
                self.save_record(record);
            }
            self.roll_back();
            self.snap.confirm = None;
            self.notice(NoticeKind::Warning, notice);
            // The settings in memory changed: the page and the requests of
            // the keep prompt follow them.
            self.reload_page();
        }
    }

    /// Takes back every display change that waited for a confirmation, the
    /// newest first.
    pub(super) fn roll_back(&mut self) {
        while let Some(change) = self.pending.pop() {
            self.config.restore(change.level, change.key, change.old);
        }
    }

    /// Writes the configuration of a reverted boot prompt to the global
    /// settings, so the next boot does not show the change again. It is the
    /// revert target the guard gives, never the active configuration.
    ///
    /// A TV profile is written as `display.tv`, and `display.monitor`
    /// stays: the monitor setting has no effect on a TV, and the next
    /// output may be no TV. A value of `display.tv` that already gives the
    /// standard, such as `auto` for NTSC, stays too.
    pub(super) fn rewrite_global(&mut self, config: &DisplayConfig) {
        let tv = tv_setting(&config.monitor);
        if let Some(key) = tv {
            let current = tv_standard(&self.config.tv()).map(|s| s.key());
            if current != Some(key) {
                let value = Value::Text(key.to_owned());
                if self
                    .config
                    .set(Level::Global, DISPLAY_TV, value.clone())
                    .is_ok()
                {
                    self.write_setting(Level::Global, DISPLAY_TV, Some(value));
                }
            }
        }
        let values = [
            (
                DISPLAY_MONITOR,
                self.detected.monitor_setting(&config.monitor),
            ),
            (DISPLAY_STYLE, config.settings.style.key().to_owned()),
            (
                DISPLAY_REFRESH_POLICY,
                config.settings.refresh.key().to_owned(),
            ),
        ];
        for (key, value) in values {
            // A TV names its monitor in `display.tv`, and a configuration
            // with no signal names no monitor: the stored one stays.
            if key == DISPLAY_MONITOR && (tv.is_some() || config.monitor.gives_no_signal()) {
                continue;
            }
            let value = match (key, self.runtime.video.as_ref()) {
                (DISPLAY_MONITOR, Some(video)) => {
                    match video.monitor_to_store(&value, &self.config.monitor(), &self.presets) {
                        Some(value) => value,
                        None => continue,
                    }
                }
                _ => value,
            };
            let value = Value::Text(value);
            if self.config.set(Level::Global, key, value.clone()).is_ok() {
                self.write_setting(Level::Global, key, Some(value));
            }
        }
    }

    /// Sends one setting to its file.
    pub(super) fn write_setting(&mut self, level: Level, key: &'static str, value: Option<Value>) {
        self.write_settings(level, vec![(key, value)]);
    }

    /// Writes the waiting changes: one write per level, so a picture mode
    /// and the expert keys it removes reach their file together.
    pub(super) fn write_pending(&mut self, changes: Vec<PendingChange>) {
        for (level, changes) in by_level(changes) {
            self.write_settings(level, changes);
        }
    }

    /// Writes `changes` to the file of `level` in one write.
    pub(super) fn write_settings(
        &mut self,
        level: Level,
        changes: Vec<(&'static str, Option<Value>)>,
    ) {
        if let Some(target) = self.config.file(level) {
            self.outbox.send(Job::Settings { target, changes });
        }
    }

    /// The audio cue of the blind recovery. In the game list the app owns
    /// the sink; in a game the session writes the cue to its sink. No cue
    /// while the beep of the same fire plays ([`Shell::recover`]).
    pub(super) fn play_cue(&mut self) {
        if self.cue_muted {
            return;
        }
        let rate = match &self.stage {
            Stage::List(list) => list.audio.rate_hz(),
            Stage::Game(game) => match game.session.audio_sink() {
                Some(sink) => sink.rate_hz(),
                None => return,
            },
            Stage::Ended => return,
        };
        let frames = rate * CUE_MS / 1_000;
        let half_period = (rate / CUE_HZ / 2).max(1);
        let cue: Vec<i16> = (0..frames)
            .flat_map(|n| {
                let level = if (n / half_period).is_multiple_of(2) {
                    CUE_LEVEL
                } else {
                    -CUE_LEVEL
                };
                [level, level]
            })
            .collect();
        // The sink takes what fits; a cue cut short by a full queue still
        // sounds.
        let _ = match &mut self.stage {
            Stage::List(list) => list.audio.write(&cue),
            Stage::Game(game) => game.session.write_cue(&cue),
            Stage::Ended => 0,
        };
    }

    /// The beep of the recovery hold at power-on, at `now_ns`: on the sound
    /// card at its fixed level, which no volume scales and the mute of a
    /// game does not stop, and on the tone devices. No second beep while
    /// one plays.
    pub(super) fn play_beep(&mut self, now_ns: u64) {
        let mut lines = Vec::new();
        if self.beeper.start(now_ns, &mut lines) {
            let rate = match &self.stage {
                Stage::List(list) => Some(list.audio.rate_hz()),
                Stage::Game(game) => game.session.audio_sink().map(AudioSink::rate_hz),
                Stage::Ended => None,
            };
            match rate {
                Some(rate) => {
                    let beep = neptron_audio::beep_samples(rate);
                    let frames = beep.len() / 2;
                    let taken = match &mut self.stage {
                        Stage::List(list) => list.audio.write(&beep),
                        Stage::Game(game) => game.session.write_cue(&beep),
                        Stage::Ended => 0,
                    };
                    if taken < frames {
                        lines.push(format!(
                            "the sound card took {taken} of the {frames} frames of the beep"
                        ));
                    }
                }
                None => lines.push("the beep has no sound card".to_owned()),
            }
        } else {
            lines.push("a beep plays already: no second beep".to_owned());
        }
        for line in lines {
            self.log(line);
        }
    }
}

/// The notice of a revert. A superseded change has none: the setting that
/// replaced it is what the user asked for.
fn reverted_text(reason: RevertReason) -> Option<&'static str> {
    match reason {
        RevertReason::Timeout => Some("Display change undone: not kept in time."),
        RevertReason::Declined => Some("Display change undone."),
        RevertReason::NoPicture => Some("Display change undone: no picture."),
        RevertReason::Superseded => None,
        RevertReason::ClockWentBack => Some("Display change undone: the clock went back."),
    }
}

/// The notice of safe mode for `reason`.
pub(super) fn safe_text(reason: SafeReason) -> &'static str {
    match reason {
        SafeReason::FailedBoots => {
            "Safe mode: the last starts gave no picture. Keep a picture in Settings, Display to leave it."
        }
        SafeReason::Recovery => {
            "Safe mode: the picture was reset. Keep a picture in Settings, Display to leave it."
        }
        SafeReason::NoValidMode => "Safe mode: the display settings gave no picture.",
        SafeReason::NothingConfirmed => "Safe mode: no display setting was kept.",
        SafeReason::OtherDisplay => OTHER_DISPLAY_TEXT,
    }
}

/// The changes of one settings file: each key with its new value, `None`
/// to remove it.
type FileChanges = Vec<(&'static str, Option<Value>)>;

/// The changes of `pending` for each level, in the order of their first
/// change, each in its own order.
fn by_level(pending: Vec<PendingChange>) -> Vec<(Level, FileChanges)> {
    let mut levels: Vec<(Level, FileChanges)> = Vec::new();
    for change in pending {
        match levels.iter_mut().find(|(level, _)| *level == change.level) {
            Some((_, changes)) => changes.push((change.key, change.new)),
            None => levels.push((change.level, vec![(change.key, change.new)])),
        }
    }
    levels
}

#[cfg(test)]
mod tests {
    use neptron_settings::{DISPLAY_PANEL_SCALE, DISPLAY_VERTICAL};

    use super::*;

    /// A picture mode and the expert keys it removes, waiting under a
    /// prompt, reach each file in one write.
    #[test]
    fn the_waiting_changes_make_one_write_per_level() {
        let change = |level, key, new| PendingChange {
            level,
            key,
            old: None,
            new,
        };
        let pending = vec![
            change(
                Level::Game,
                DISPLAY_STYLE,
                Some(Value::Text("sharp".into())),
            ),
            change(
                Level::Global,
                DISPLAY_MONITOR,
                Some(Value::Text("pal".into())),
            ),
            change(Level::Game, DISPLAY_VERTICAL, None),
            change(Level::Game, DISPLAY_PANEL_SCALE, None),
        ];
        let grouped = by_level(pending);
        assert_eq!(grouped.len(), 2);
        assert_eq!(grouped[0].0, Level::Game);
        let keys: Vec<_> = grouped[0].1.iter().map(|(k, _)| *k).collect();
        assert_eq!(keys, [DISPLAY_STYLE, DISPLAY_VERTICAL, DISPLAY_PANEL_SCALE]);
        assert_eq!(grouped[1].0, Level::Global);
    }
}
