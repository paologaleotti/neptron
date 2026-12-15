use neptron_backend::Display;

use super::{
    CONFIRM_WINDOW_NS, DisplayConfig, GOOD_BOOT_PICTURE_NS, GuardRecord, Health,
    NO_PICTURE_LIMIT_NS, PENDING_LIMIT_NS, SAFE_MODE_FAILED_BOOTS,
};
use crate::{Monitor, PolicySettings, VideoEngine};

/// Confirm-or-revert, last known good, safe mode and blind recovery.
///
/// The app makes one guard per boot with [`Guard::boot`], calls
/// [`Guard::tick`] after each present, and passes the user's display
/// changes, the answers of the confirm dialog and the blind recovery
/// hotkey. Every method that changes the display gives the new inputs to
/// the engine; none calls the display. Each returns a [`GuardStep`]: an
/// event for the app, and a record to write when it changed.
#[derive(Debug, Clone)]
pub struct Guard {
    state: State,
    /// The configuration the engine has.
    active: DisplayConfig,
    /// The safe default for the detected output.
    safe: DisplayConfig,
    /// The configuration of the settings. When the safe default gives no
    /// signal, safe mode at a new boot and the blind recovery try it under
    /// a prompt.
    wanted: DisplayConfig,
    record: GuardRecord,
    /// The run reached a good picture, or the user kept a configuration.
    boot_good: bool,
    last_prompt: u32,
    /// The latest time any call gave. The guard never uses an earlier one.
    latest_ns: u64,
    /// Since when the engine shows a picture, with no break.
    picture_since_ns: Option<u64>,
    /// Since when the engine shows no valid picture, with no break.
    no_picture_since_ns: Option<u64>,
}

/// Where the guard is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// The configuration on the engine is the confirmed one.
    Confirmed,
    /// A change waits for the user's confirmation.
    Pending(Prompt),
    /// The safe default is on the engine.
    Safe(SafeReason),
}

/// A display change that waits for the user's confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Prompt {
    /// The confirmation. Each change gets a new id, also one that replaces
    /// a pending change.
    pub id: PromptId,
    /// The change reverts at this time, in nanoseconds.
    pub deadline_ns: u64,
}

/// The number of a confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PromptId(pub u32);

/// Why the safe default is on the engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SafeReason {
    /// [`SAFE_MODE_FAILED_BOOTS`] runs in a row ended abnormally before a
    /// good picture.
    FailedBoots,
    /// The user held the blind recovery combination, in this boot or in an
    /// earlier one that confirmed nothing since.
    Recovery,
    /// The confirmed configuration gave no valid picture for
    /// [`NO_PICTURE_LIMIT_NS`].
    NoValidMode,
    /// Nothing was ever confirmed, and the first change reverted.
    NothingConfirmed,
    /// Another monitor came on the connector during the run, and the
    /// settings name no monitor that is known for it.
    OtherDisplay,
}

/// Why a pending change went back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RevertReason {
    /// [`CONFIRM_WINDOW_NS`] passed with no confirmation.
    Timeout,
    /// The user chose to revert.
    Declined,
    /// The change gave no valid picture for [`NO_PICTURE_LIMIT_NS`].
    NoPicture,
    /// A settings change that needs no confirmation came while the change
    /// was pending, or the user chose the confirmed configuration again.
    Superseded,
    /// The time of a call was earlier than the time of a call before it,
    /// so the guard cannot measure the confirm window any more.
    ClockWentBack,
}

/// What the app must act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuardEvent {
    /// Show the confirm dialog for this prompt. Stop every key repeat, and
    /// send no action for a key that is held now.
    PromptOpened(Prompt),
    /// The user kept the change. Write the changed settings now: the
    /// settings files hold a display change only once it is confirmed.
    Confirmed,
    /// The pending change went back. Close the dialog.
    Reverted {
        /// Why.
        reason: RevertReason,
        /// The change came from the settings files at boot, and they still
        /// hold it: write this configuration, the revert target, to the
        /// global settings, or every boot shows the change again. It is
        /// captured at the revert, so a later `follow_settings` does not
        /// change it. `None`: write no setting; also for a revert target
        /// that gives no signal.
        rewrite: Option<DisplayConfig>,
        /// The restored configuration differs from the change. False when
        /// the change was the restored configuration itself: nothing on
        /// screen went back, so the app shows no notice.
        changed: bool,
    },
    /// The safe default is on the engine. Close any dialog. For
    /// [`SafeReason::Recovery`], play the audio cue.
    SafeMode(SafeReason),
    /// The run reached a good picture: a settled picture of the confirmed
    /// configuration or of the safe default for [`GOOD_BOOT_PICTURE_NS`].
    GoodBoot,
}

/// What one call of the guard asks of the app.
#[must_use = "the app must act on the event and write the record"]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuardStep {
    /// What happened, if anything.
    pub event: Option<GuardEvent>,
    /// The record changed: write it (temp file, fsync, rename) before the
    /// next boot can start. Not on the frame thread.
    pub save: Option<GuardRecord>,
}

/// Why the guard did not take a confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ConfirmError {
    /// No change waits for a confirmation.
    #[error("no change waits for a confirmation (asked for {asked:?})")]
    NoPrompt {
        /// The confirmation the app sent.
        asked: PromptId,
    },
    /// The confirmation is for another change.
    #[error("confirmation {asked:?} is not the open one, {open:?}")]
    WrongPrompt {
        /// The confirmation the app sent.
        asked: PromptId,
        /// The confirmation that waits.
        open: PromptId,
    },
    /// The confirmation came at or after the deadline. The next tick
    /// reverts.
    #[error("confirmation at {now_ns} ns, after the deadline of {deadline_ns} ns")]
    Expired {
        /// The deadline of the change.
        deadline_ns: u64,
        /// When the confirmation came.
        now_ns: u64,
    },
    /// The time of the confirmation is earlier than a time the guard has
    /// seen. The tick of the same frame reverts the change.
    #[error("confirmation at {now_ns} ns, earlier than {latest_ns} ns that the guard has seen")]
    ClockWentBack {
        /// When the confirmation came.
        now_ns: u64,
        /// The latest time the guard has seen.
        latest_ns: u64,
    },
    /// The engine shows no valid picture now, so the user cannot see what
    /// they keep.
    #[error("no valid picture is on the display: {health:?}")]
    NoPicture {
        /// What the engine shows.
        health: Health,
    },
    /// No tick has seen a valid picture of the change since it was given
    /// to the engine: the picture on the display can still be the old
    /// mode.
    #[error("no frame has shown the change yet")]
    NotShown,
    /// The picture on screen can be kept only in safe mode; outside it,
    /// the user keeps a change through its prompt.
    #[error("the guard is not in safe mode: {phase:?}")]
    NotSafe {
        /// Where the guard is.
        phase: Phase,
    },
}

#[derive(Debug, Clone)]
enum State {
    Confirmed,
    Pending {
        prompt: Prompt,
        fallback: Fallback,
        /// When the first of the changes with no confirmation came.
        since_ns: u64,
        /// The first of them came from the settings files at boot.
        from_settings: bool,
        /// A tick has seen the change settled, and the deadline counts
        /// from that tick.
        settled: bool,
    },
    Safe(SafeReason),
}

/// Changes with no confirmation, one after the other.
#[derive(Debug, Clone, Copy)]
struct Chain {
    since_ns: u64,
    from_settings: bool,
}

/// How a run starts the guard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Start {
    /// A new boot: it may open the boot prompt.
    Boot,
    /// A run that continues a boot: it never prompts.
    Continued,
}

/// What a revert restores.
#[derive(Debug, Clone)]
enum Fallback {
    Confirmed(DisplayConfig),
    Safe(SafeReason),
}

impl Guard {
    /// Starts the guard at boot, before the first frame, and gives the
    /// chosen configuration to `engine`.
    ///
    /// `record` is what the last boot saved. `wanted` is the configuration
    /// of the user settings. `safe` is the safe default for the detected
    /// output. `trusted` says that the app trusts the monitor of `wanted`
    /// by the class of the display. The boot sets the run marker
    /// ([`GuardRecord::run_open`]), and a marker that the run before left
    /// set counts one failed boot. The returned step always saves the
    /// record; the app writes it before it sets the first mode.
    ///
    /// - [`SAFE_MODE_FAILED_BOOTS`] failed boots, or a record in safe
    ///   mode: the safe default. When the safe default gives no signal
    ///   ([`Monitor::gives_no_signal`]), `wanted` waits for a confirmation
    ///   instead, and reverts to that safe state on no signal; the record
    ///   stays in safe mode until a Keep. A `wanted` that gives no signal
    ///   too has nothing to try: the safe state, with no prompt.
    /// - The monitor of `wanted` is known: the monitor of the safe
    ///   default, a trusted monitor, or the last known good. `wanted`,
    ///   confirmed, with no prompt.
    /// - Otherwise `wanted` waits for a confirmation, as a user change
    ///   does. It reverts to the last known good monitor, or to the safe
    ///   default when there is none.
    pub fn boot<D: Display>(
        record: GuardRecord,
        wanted: DisplayConfig,
        safe: DisplayConfig,
        trusted: bool,
        now_ns: u64,
        engine: &mut VideoEngine<D>,
    ) -> (Self, GuardStep) {
        Self::start(record, wanted, safe, trusted, now_ns, engine, Start::Boot)
    }

    /// Starts the guard for a run that continues a boot: the run of a
    /// game after the game list, or the game list after a game. It is
    /// [`Guard::boot`], except that it never opens a prompt: the run
    /// before it had the prompt, and the user did not keep `wanted` there.
    /// So a `wanted` that is not known gives the revert target at once,
    /// with no event: the last known good monitor with the wanted
    /// settings, confirmed, or the safe default (`Safe(NothingConfirmed)`).
    /// It counts no boot and leaves the run marker as it is; the step
    /// saves the record only when it changed.
    pub fn continue_boot<D: Display>(
        record: GuardRecord,
        wanted: DisplayConfig,
        safe: DisplayConfig,
        trusted: bool,
        now_ns: u64,
        engine: &mut VideoEngine<D>,
    ) -> (Self, GuardStep) {
        Self::start(
            record,
            wanted,
            safe,
            trusted,
            now_ns,
            engine,
            Start::Continued,
        )
    }

    fn start<D: Display>(
        record: GuardRecord,
        wanted: DisplayConfig,
        safe: DisplayConfig,
        trusted: bool,
        now_ns: u64,
        engine: &mut VideoEngine<D>,
        start: Start,
    ) -> (Self, GuardStep) {
        let new_boot = start == Start::Boot;
        let before = record.clone();
        let known = trusted
            || wanted.monitor == safe.monitor
            || record.last_known_good.as_ref() == Some(&wanted.monitor);
        let mut guard = Self {
            state: State::Confirmed,
            active: wanted.clone(),
            safe,
            wanted: wanted.clone(),
            record,
            boot_good: false,
            last_prompt: 0,
            latest_ns: now_ns,
            picture_since_ns: None,
            no_picture_since_ns: None,
        };
        if new_boot {
            if guard.record.run_open {
                guard.record.failed_boots = guard.record.failed_boots.saturating_add(1);
            }
            guard.record.run_open = true;
        }
        let safe_reason = if guard.record.failed_boots >= SAFE_MODE_FAILED_BOOTS {
            Some(SafeReason::FailedBoots)
        } else if guard.record.safe_mode {
            Some(SafeReason::Recovery)
        } else {
            None
        };
        let event = if let Some(reason) = safe_reason {
            if new_boot && guard.gives_no_signal() && !wanted.monitor.gives_no_signal() {
                // With no signal the user cannot keep a picture, so the
                // boot tries the settings under a prompt.
                guard.record.safe_mode = true;
                let chain = Chain {
                    since_ns: now_ns,
                    from_settings: true,
                };
                Some(guard.open_prompt(wanted, Fallback::Safe(reason), chain, now_ns, engine))
            } else {
                Some(guard.enter_safe(reason, engine))
            }
        } else if known {
            guard.apply(engine);
            None
        } else {
            let fallback = match guard.record.last_known_good.clone() {
                Some(monitor) => Fallback::Confirmed(DisplayConfig {
                    monitor,
                    settings: wanted.settings,
                }),
                None => Fallback::Safe(SafeReason::NothingConfirmed),
            };
            if new_boot {
                let chain = Chain {
                    since_ns: now_ns,
                    from_settings: true,
                };
                Some(guard.open_prompt(wanted, fallback, chain, now_ns, engine))
            } else {
                match fallback {
                    Fallback::Confirmed(config) => {
                        guard.active = config;
                        guard.apply(engine);
                    }
                    Fallback::Safe(reason) => {
                        guard.enter_safe(reason, engine);
                    }
                }
                None
            }
        };
        let save = (new_boot || guard.record != before).then(|| guard.record.clone());
        (guard, GuardStep { event, save })
    }

    /// Where the guard is.
    pub fn phase(&self) -> Phase {
        match &self.state {
            State::Confirmed => Phase::Confirmed,
            State::Pending { prompt, .. } => Phase::Pending(*prompt),
            State::Safe(reason) => Phase::Safe(*reason),
        }
    }

    /// The change that waits for a confirmation.
    pub fn pending(&self) -> Option<Prompt> {
        match &self.state {
            State::Pending { prompt, .. } => Some(*prompt),
            _ => None,
        }
    }

    /// The configuration on the engine.
    pub fn active(&self) -> &DisplayConfig {
        &self.active
    }

    /// The safe default for the detected output.
    pub fn safe(&self) -> &DisplayConfig {
        &self.safe
    }

    /// Replaces the safe default with `safe`, the safe default of the
    /// display as the app detects it now: another monitor on the connector
    /// has its own. Later reverts to the safe default, safe states and the
    /// blind recovery use it. The engine keeps its configuration until one
    /// of them.
    pub fn set_safe(&mut self, safe: DisplayConfig) {
        self.safe = safe;
    }

    /// Replaces the configuration of the settings with `wanted`, as the
    /// app makes it for the display that it detects now. The blind
    /// recovery and the safe states try it, so it must belong to the
    /// monitor on the wire, not to the monitor of the boot. The engine
    /// keeps its configuration until one of them.
    pub fn set_wanted(&mut self, wanted: DisplayConfig) {
        self.wanted = wanted;
    }

    /// The record as it is now.
    pub fn record(&self) -> &GuardRecord {
        &self.record
    }

    /// The run reached a good picture, or the user kept a configuration.
    pub fn boot_good(&self) -> bool {
        self.boot_good
    }

    /// A display change that the user asks for: a monitor profile, a
    /// picture style, a refresh policy. It applies at once and reverts
    /// [`CONFIRM_WINDOW_NS`] after the first tick that sees it settled
    /// unless the user confirms it. Until that tick the deadline is
    /// `now_ns` plus [`CONFIRM_WINDOW_NS`].
    ///
    /// A change while another one is pending replaces it with a new prompt
    /// and a new deadline, but no later than [`PENDING_LIMIT_NS`] after the
    /// first change with no confirmation; a revert still restores the
    /// configuration that was confirmed before both. A change at or after
    /// the deadline of the pending one reverts it and is not applied. The
    /// confirmed configuration itself ends the pending change with no
    /// prompt.
    pub fn propose<D: Display>(
        &mut self,
        config: DisplayConfig,
        now_ns: u64,
        engine: &mut VideoEngine<D>,
    ) -> GuardStep {
        let (now_ns, _) = self.clock(now_ns);
        // The deadline of a prompt is never after the chain limit, so this
        // also ends a chain at its limit when no tick came in between.
        if let State::Pending { prompt, .. } = &self.state
            && now_ns >= prompt.deadline_ns
        {
            return self.revert(RevertReason::Timeout, engine);
        }
        let new_chain = Chain {
            since_ns: now_ns,
            from_settings: false,
        };
        let (fallback, chain) = match &self.state {
            State::Confirmed => (Fallback::Confirmed(self.active.clone()), new_chain),
            State::Pending {
                fallback,
                since_ns,
                from_settings,
                ..
            } => (
                fallback.clone(),
                Chain {
                    since_ns: *since_ns,
                    from_settings: *from_settings,
                },
            ),
            State::Safe(reason) => (Fallback::Safe(*reason), new_chain),
        };
        if let Fallback::Confirmed(confirmed) = &fallback
            && *confirmed == config
        {
            if matches!(self.state, State::Confirmed) {
                return GuardStep::default();
            }
            return self.revert(RevertReason::Superseded, engine);
        }
        GuardStep::event(self.open_prompt(config, fallback, chain, now_ns, engine))
    }

    /// Another monitor is on the connector during the run. The guard
    /// decides again as [`Guard::continue_boot`] does for the new place,
    /// and never prompts. `last_known_good` is the one of the new place,
    /// `wanted` the configuration of the settings, `safe` the safe default
    /// of the new monitor, and `trusted` says that the app trusts the
    /// monitor of `wanted` by the class of the new display.
    ///
    /// A pending change ends with no revert event: the app takes back its
    /// waiting changes. The record keeps its counts and its run marker;
    /// the step saves it only when safe mode starts in it.
    ///
    /// - The record is in safe mode: the safe default, in
    ///   `Safe(FailedBoots)` or `Safe(Recovery)` as at a start.
    /// - The monitor of `wanted` is known: `wanted`, confirmed, with no
    ///   event.
    /// - Else the last known good monitor with the wanted settings,
    ///   confirmed, with no event.
    /// - Else the safe default, `Safe(OtherDisplay)`.
    ///
    /// Each case that ends on the safe default gives the event
    /// `SafeMode(OtherDisplay)`, also when the phase keeps the safe reason
    /// of the record: the app tells the user that the safe picture is on
    /// because of the new display.
    pub fn replug<D: Display>(
        &mut self,
        last_known_good: Option<Monitor>,
        wanted: DisplayConfig,
        safe: DisplayConfig,
        trusted: bool,
        engine: &mut VideoEngine<D>,
    ) -> GuardStep {
        let known = trusted
            || wanted.monitor == safe.monitor
            || last_known_good.as_ref() == Some(&wanted.monitor);
        self.safe = safe;
        self.wanted = wanted.clone();
        self.record.last_known_good = last_known_good;
        // The time with no picture belonged to the monitor before.
        self.no_picture_since_ns = None;
        let safe_reason = if self.record.failed_boots >= SAFE_MODE_FAILED_BOOTS {
            Some(SafeReason::FailedBoots)
        } else if self.record.safe_mode {
            Some(SafeReason::Recovery)
        } else if known {
            None
        } else if let Some(monitor) = self.record.last_known_good.clone() {
            self.state = State::Confirmed;
            self.active = DisplayConfig {
                monitor,
                settings: wanted.settings,
            };
            self.apply(engine);
            return GuardStep::default();
        } else {
            Some(SafeReason::OtherDisplay)
        };
        match safe_reason {
            Some(reason) => {
                let safe_mode = self.record.safe_mode;
                self.enter_safe(reason, engine);
                GuardStep {
                    event: Some(GuardEvent::SafeMode(SafeReason::OtherDisplay)),
                    save: (self.record.safe_mode != safe_mode).then(|| self.record.clone()),
                }
            }
            None => {
                self.state = State::Confirmed;
                self.active = wanted;
                self.apply(engine);
                GuardStep::default()
            }
        }
    }

    /// The user keeps the pending change `id`. Its monitor becomes the last
    /// known good, the boot counts as good, and safe mode ends.
    ///
    /// # Errors
    ///
    /// [`ConfirmError`] when no change waits, `id` is not the open one,
    /// `now_ns` is earlier than a time the guard has seen or at or after
    /// the deadline, the engine shows no valid
    /// picture, or no [`Guard::tick`] has seen a valid picture of the
    /// change since it was given to the engine. The guard does not change.
    pub fn confirm<D: Display>(
        &mut self,
        id: PromptId,
        now_ns: u64,
        engine: &VideoEngine<D>,
    ) -> Result<GuardStep, ConfirmError> {
        let prompt = self.open_prompt_id(id)?;
        if now_ns < self.latest_ns {
            return Err(ConfirmError::ClockWentBack {
                now_ns,
                latest_ns: self.latest_ns,
            });
        }
        if now_ns >= prompt.deadline_ns {
            return Err(ConfirmError::Expired {
                deadline_ns: prompt.deadline_ns,
                now_ns,
            });
        }
        let health = Health::of(engine);
        if !health.picture {
            return Err(ConfirmError::NoPicture { health });
        }
        if self.picture_since_ns.is_none() {
            return Err(ConfirmError::NotShown);
        }
        Ok(self.keep_active())
    }

    /// The configuration on the engine becomes the confirmed one and the
    /// last known good; the run is good and safe mode ends.
    fn keep_active(&mut self) -> GuardStep {
        self.state = State::Confirmed;
        self.wanted = self.active.clone();
        self.boot_good = true;
        self.record = GuardRecord {
            last_known_good: Some(self.active.monitor.clone()),
            failed_boots: 0,
            safe_mode: false,
            run_open: false,
        };
        GuardStep {
            event: Some(GuardEvent::Confirmed),
            save: Some(self.record.clone()),
        }
    }

    /// The user keeps the picture on screen in safe mode: the safe default
    /// becomes the confirmed configuration and the last known good, the
    /// run counts as good, and safe mode ends. The app writes the safe
    /// default to the settings, so the next boot starts on it.
    ///
    /// # Errors
    ///
    /// [`ConfirmError::NotSafe`] outside safe mode, and
    /// [`ConfirmError::NoPicture`] or [`ConfirmError::NotShown`] as for
    /// [`Guard::confirm`]. The guard does not change.
    pub fn keep_shown<D: Display>(
        &mut self,
        engine: &VideoEngine<D>,
    ) -> Result<GuardStep, ConfirmError> {
        if !matches!(self.state, State::Safe(_)) {
            return Err(ConfirmError::NotSafe {
                phase: self.phase(),
            });
        }
        let health = Health::of(engine);
        if !health.picture {
            return Err(ConfirmError::NoPicture { health });
        }
        if self.picture_since_ns.is_none() {
            return Err(ConfirmError::NotShown);
        }
        Ok(self.keep_active())
    }

    /// The user asks for the configuration of the settings again in safe
    /// mode, after failed boots. Safe mode ends and the failed boots go to
    /// 0. A known monitor of `wanted` (the safe default's, a trusted one
    /// as `trusted` says, or the last known good) applies with no prompt;
    /// any other opens a prompt as the boot prompt does, which reverts to
    /// the last known good monitor or to the safe default. The run counts
    /// again from here: the run marker is set and the run is not good, so
    /// a hang on the settings counts as a failed boot, and a good picture
    /// clears the marker. Outside `Safe(FailedBoots)` it does nothing.
    pub fn retry_settings<D: Display>(
        &mut self,
        wanted: DisplayConfig,
        trusted: bool,
        now_ns: u64,
        engine: &mut VideoEngine<D>,
    ) -> GuardStep {
        if !matches!(self.state, State::Safe(SafeReason::FailedBoots)) {
            return GuardStep::default();
        }
        let (now_ns, _) = self.clock(now_ns);
        let before = self.record.clone();
        self.record.safe_mode = false;
        self.record.failed_boots = 0;
        self.record.run_open = true;
        self.boot_good = false;
        let known = trusted
            || wanted.monitor == self.safe.monitor
            || self.record.last_known_good.as_ref() == Some(&wanted.monitor);
        self.wanted = wanted.clone();
        let event = if known {
            self.state = State::Confirmed;
            self.active = wanted;
            self.apply(engine);
            None
        } else {
            let fallback = match self.record.last_known_good.clone() {
                Some(monitor) => Fallback::Confirmed(DisplayConfig {
                    monitor,
                    settings: wanted.settings,
                }),
                None => Fallback::Safe(SafeReason::NothingConfirmed),
            };
            let chain = Chain {
                since_ns: now_ns,
                from_settings: true,
            };
            Some(self.open_prompt(wanted, fallback, chain, now_ns, engine))
        };
        GuardStep {
            event,
            save: (self.record != before).then(|| self.record.clone()),
        }
    }

    /// The user reverts the pending change `id` at once.
    ///
    /// # Errors
    ///
    /// [`ConfirmError::NoPrompt`] or [`ConfirmError::WrongPrompt`]. The
    /// guard does not change.
    pub fn decline<D: Display>(
        &mut self,
        id: PromptId,
        engine: &mut VideoEngine<D>,
    ) -> Result<GuardStep, ConfirmError> {
        self.open_prompt_id(id)?;
        Ok(self.revert(RevertReason::Declined, engine))
    }

    /// A settings change that needs no confirmation, such as the resolved
    /// settings of a game at launch. A pending change reverts first. In
    /// safe mode the safe default's settings stay.
    pub fn follow_settings<D: Display>(
        &mut self,
        settings: PolicySettings,
        engine: &mut VideoEngine<D>,
    ) -> GuardStep {
        let step = if matches!(self.state, State::Pending { .. }) {
            self.revert(RevertReason::Superseded, engine)
        } else {
            GuardStep::default()
        };
        self.wanted.settings = settings;
        if matches!(self.state, State::Confirmed) && self.active.settings != settings {
            self.active.settings = settings;
            engine.set_settings(settings);
            self.picture_since_ns = None;
        }
        step
    }

    /// The blind recovery: from any state, the safe default goes to the
    /// engine, a pending change ends with no revert, and the next boots
    /// start in safe mode until the user confirms a configuration.
    ///
    /// When the safe default gives no signal, the user could never see a
    /// picture to keep. So the configuration of the settings waits for a
    /// confirmation instead, as a user change does, and reverts to
    /// `Safe(Recovery)` on no signal. The record is in safe mode at once.
    /// When the settings give no signal too, or the safe default is the no
    /// signal of a display with no Screen type
    /// ([`Monitor::lacks_screen_type`]), the safe default goes to the
    /// engine with no prompt: nothing names a line rate for the display on
    /// the wire, and the settings can still hold the monitor of the boot.
    pub fn recover<D: Display>(&mut self, engine: &mut VideoEngine<D>) -> GuardStep {
        let before = self.record.clone();
        let nothing_to_try =
            self.wanted.monitor.gives_no_signal() || self.safe.monitor.lacks_screen_type();
        if !self.gives_no_signal() || nothing_to_try {
            let event = self.enter_safe(SafeReason::Recovery, engine);
            return self.finish(event, &before);
        }
        self.record.safe_mode = true;
        let now_ns = self.latest_ns;
        let chain = Chain {
            since_ns: now_ns,
            from_settings: false,
        };
        let event = self.open_prompt(
            self.wanted.clone(),
            Fallback::Safe(SafeReason::Recovery),
            chain,
            now_ns,
            engine,
        );
        self.finish(event, &before)
    }

    /// The safe default gives no signal ([`Monitor::gives_no_signal`]).
    pub fn gives_no_signal(&self) -> bool {
        self.safe.monitor.gives_no_signal()
    }

    /// Takes the state of the engine after the present of a frame, at
    /// `now_ns`. Call it once per frame, also when the present failed.
    ///
    /// - A pending change reverts at its deadline, when it gives no valid
    ///   picture for [`NO_PICTURE_LIMIT_NS`], or when `now_ns` is earlier
    ///   than a time the guard has seen.
    /// - The confirmed configuration that gives no valid picture for
    ///   [`NO_PICTURE_LIMIT_NS`] gives way to the safe default. The no
    ///   signal of a safe default that gives no signal is exempt: it shows
    ///   no picture on purpose, and the safe default has nothing else.
    /// - The confirmed configuration or the safe default that shows a
    ///   settled picture for [`GOOD_BOOT_PICTURE_NS`] makes the run good:
    ///   the run marker clears, and outside safe mode the failed boots go
    ///   to 0. In safe mode they stay, so the next boot is in safe mode
    ///   for the same reason.
    pub fn tick<D: Display>(&mut self, now_ns: u64, engine: &mut VideoEngine<D>) -> GuardStep {
        let (now_ns, went_back) = self.clock(now_ns);
        let health = Health::of(engine);
        let no_picture_ns = watch(&mut self.no_picture_since_ns, health.no_picture(), now_ns);
        // A picture counts only when the engine reports the mode on the
        // display as the winner of a decision on the inputs it has now
        // (`Odren::settled`). Every change of the guard ends in `retry`,
        // `set_monitor` or `set_settings`, and each raises the engine's
        // input generation or sets a decision due. The engine records the
        // generation that placed its mode only at a modeset whose read back
        // holds and at a scale-only change; a failed modeset, a decision
        // with no winner, a blocked source and a restore leave the old
        // generation, and a blank leaves no mode. So the old mode never
        // counts as a picture of the change, also when it still passes the
        // new inputs.
        let shown = health.picture && health.decided;
        let picture_ns = watch(&mut self.picture_since_ns, shown, now_ns);
        let no_picture = no_picture_ns.is_some_and(|ns| ns >= NO_PICTURE_LIMIT_NS);
        let off_on_purpose = self.gives_no_signal() && self.active.monitor.gives_no_signal();
        if shown
            && !went_back
            && let State::Pending {
                prompt,
                since_ns,
                settled: settled @ false,
                ..
            } = &mut self.state
            && now_ns < prompt.deadline_ns
        {
            *settled = true;
            prompt.deadline_ns = deadline(now_ns, *since_ns);
        }
        match &self.state {
            State::Pending { .. } if went_back => self.revert(RevertReason::ClockWentBack, engine),
            State::Pending { prompt, .. } if now_ns >= prompt.deadline_ns => {
                self.revert(RevertReason::Timeout, engine)
            }
            State::Pending { .. } if no_picture => self.revert(RevertReason::NoPicture, engine),
            State::Confirmed if no_picture && !off_on_purpose => {
                GuardStep::event(self.enter_safe(SafeReason::NoValidMode, engine))
            }
            State::Confirmed | State::Safe(_)
                if !self.boot_good && picture_ns.is_some_and(|ns| ns >= GOOD_BOOT_PICTURE_NS) =>
            {
                let before = self.record.clone();
                self.boot_good = true;
                self.record.run_open = false;
                if !self.record.safe_mode {
                    self.record.failed_boots = 0;
                }
                self.finish(GuardEvent::GoodBoot, &before)
            }
            _ => GuardStep::default(),
        }
    }

    /// The run ends cleanly: a relaunch, a quit, a reboot or a power-off.
    /// The run marker clears, so the next boot counts no failed boot. The
    /// step saves the record when it changed.
    pub fn close_run(&mut self) -> GuardStep {
        let before = self.record.clone();
        self.record.run_open = false;
        GuardStep {
            event: None,
            save: (self.record != before).then(|| self.record.clone()),
        }
    }

    /// The time to use for `now_ns`: never earlier than a time already
    /// seen, so a clock that goes back cannot stretch a deadline or start
    /// a watch again. Also says whether it went back.
    fn clock(&mut self, now_ns: u64) -> (u64, bool) {
        let went_back = now_ns < self.latest_ns;
        self.latest_ns = self.latest_ns.max(now_ns);
        (self.latest_ns, went_back)
    }

    fn open_prompt_id(&self, id: PromptId) -> Result<Prompt, ConfirmError> {
        let State::Pending { prompt, .. } = &self.state else {
            return Err(ConfirmError::NoPrompt { asked: id });
        };
        if prompt.id != id {
            return Err(ConfirmError::WrongPrompt {
                asked: id,
                open: prompt.id,
            });
        }
        Ok(*prompt)
    }

    fn open_prompt<D: Display>(
        &mut self,
        target: DisplayConfig,
        fallback: Fallback,
        chain: Chain,
        now_ns: u64,
        engine: &mut VideoEngine<D>,
    ) -> GuardEvent {
        self.last_prompt = self.last_prompt.wrapping_add(1);
        let prompt = Prompt {
            id: PromptId(self.last_prompt),
            deadline_ns: deadline(now_ns, chain.since_ns),
        };
        self.state = State::Pending {
            prompt,
            fallback,
            since_ns: chain.since_ns,
            from_settings: chain.from_settings,
            settled: false,
        };
        self.active = target;
        self.apply(engine);
        GuardEvent::PromptOpened(prompt)
    }

    /// Ends a pending change with what it replaced. Outside a pending
    /// change it does nothing.
    fn revert<D: Display>(
        &mut self,
        reason: RevertReason,
        engine: &mut VideoEngine<D>,
    ) -> GuardStep {
        let State::Pending {
            fallback,
            from_settings,
            ..
        } = &self.state
        else {
            return GuardStep::default();
        };
        let from_settings = *from_settings;
        let before = self.record.clone();
        let change = self.active.clone();
        // The restored configuration gets its own no-picture limit: the
        // time with no picture belonged to the change.
        self.no_picture_since_ns = None;
        match fallback.clone() {
            Fallback::Confirmed(config) => {
                self.state = State::Confirmed;
                self.active = config;
                self.apply(engine);
            }
            Fallback::Safe(safe_reason) => {
                self.enter_safe(safe_reason, engine);
            }
        }
        // No signal names no monitor and no picture to keep: the settings
        // keep the change, so the next boot asks again.
        let rewrite = from_settings && !self.active.monitor.gives_no_signal();
        let event = GuardEvent::Reverted {
            reason,
            rewrite: rewrite.then(|| self.active.clone()),
            changed: self.active != change,
        };
        self.finish(event, &before)
    }

    /// Gives the safe default to the engine, also when it is there
    /// already: `apply_to` retries, so a blocked or refused state gets a
    /// new set of attempts.
    fn enter_safe<D: Display>(
        &mut self,
        reason: SafeReason,
        engine: &mut VideoEngine<D>,
    ) -> GuardEvent {
        if matches!(reason, SafeReason::FailedBoots | SafeReason::Recovery) {
            self.record.safe_mode = true;
        }
        self.state = State::Safe(reason);
        self.active = self.safe.clone();
        self.apply(engine);
        GuardEvent::SafeMode(reason)
    }

    /// A picture must be seen again for the new inputs. The no-picture
    /// watch goes on: only a valid picture or a revert stops it, so a loop
    /// of changes with no picture cannot hold off the guard.
    fn apply<D: Display>(&mut self, engine: &mut VideoEngine<D>) {
        self.active.apply_to(engine);
        self.picture_since_ns = None;
    }

    fn finish(&self, event: GuardEvent, before: &GuardRecord) -> GuardStep {
        GuardStep {
            event: Some(event),
            save: (self.record != *before).then(|| self.record.clone()),
        }
    }
}

impl GuardStep {
    fn event(event: GuardEvent) -> Self {
        Self {
            event: Some(event),
            save: None,
        }
    }
}

/// The deadline of a change whose window starts at `start_ns`, in a chain
/// that began at `since_ns`.
fn deadline(start_ns: u64, since_ns: u64) -> u64 {
    start_ns
        .saturating_add(CONFIRM_WINDOW_NS)
        .min(since_ns.saturating_add(PENDING_LIMIT_NS))
}

/// How long `on` has held without a break at `now_ns`, or `None` when it
/// is off.
fn watch(since_ns: &mut Option<u64>, on: bool, now_ns: u64) -> Option<u64> {
    if !on {
        *since_ns = None;
        return None;
    }
    Some(now_ns.saturating_sub(*since_ns.get_or_insert(now_ns)))
}
