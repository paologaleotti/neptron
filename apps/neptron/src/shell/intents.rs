//! The intents of the UI, and the settings changes they ask for.

use neptron_backend::{AudioSink, Clock, Display, InputSource};
use neptron_input::{PadKey, PadRoster};
use neptron_session::{ExitReport, Flush, FrameTimesReport};
use neptron_settings::{
    AUDIO_VOLUME, CONTROLS_LAYOUT, DISPLAY_INTERLACE, DISPLAY_MONITOR, DISPLAY_ORIENTATION,
    DISPLAY_OUTPUT, DISPLAY_REFRESH_POLICY, DISPLAY_STYLE, DISPLAY_TV_60HZ_GAMES,
    INPUT_MENU_HOLD_START_SECONDS, Level, Safety, Value,
};
use neptron_ui::Intent;
use neptron_ui::screens::INPUT_PAGE;
use neptron_ui::snapshot::ActionId;
use neptron_ui::snapshot::NoticeKind;
use neptron_video::{DisplayConfig, Phase};

use super::{Outcome, PendingChange, PictureNotice, Shell, Stage, proposal_hash};
use crate::library::{CheckStart, ScanKind, ScanStart};
use crate::outbox::Job;
use crate::pad_notes::NoteKind;
use crate::pad_page::MAPPING_NAME_MAX_CHARS;
use crate::pages::{self, Gate, Names, ORIENTATION_KEYS, fit_name};
use crate::power::{self, PowerRequest};
use crate::relaunch::{NextRun, PadRecord};

/// The button of the notice that starts an arcade game with no set check.
pub const START_UNCHECKED: &str = "Start";

impl<D: Display, S: AudioSink, I: InputSource + PadRoster, C: Clock + Clone> Shell<D, S, I, C> {
    /// Carries out the intents of the last UI frame, in order.
    pub(super) fn carry_out(&mut self, now_ns: u64) {
        let mut intents = std::mem::take(&mut self.ui.intents);
        self.keep_batch.start(&intents);
        for intent in intents.drain(..) {
            self.intent(intent, now_ns);
        }
        self.ui.intents = intents;
    }

    /// Tells the UI in its next frame that the action `id` ended and the
    /// run goes on, so the box after its confirm closes.
    pub(super) fn answer_action(&mut self, id: ActionId) {
        self.snap.action_done.push(id);
    }

    fn intent(&mut self, intent: Intent, now_ns: u64) {
        match intent {
            Intent::LoadGames {
                source,
                first,
                count,
            } => {
                if !self.snap.games.covers(source, first, count) {
                    self.snap.games = self.library.window(source, first, count);
                }
            }
            Intent::LoadSettings { page } => {
                if !self.snap.settings.is_for(page) {
                    self.load_page(page);
                }
            }
            Intent::Launch { game } => self.launch(game),
            // Favourites are not kept in the MVP; the list stays empty.
            Intent::ToggleFavourite { .. } => {}
            Intent::SetValue { key, level, value } => {
                let level_of = pages::settings_level(level);
                if level_of.is_some_and(|l| self.core_option_change(key, l, Some(value))) {
                    return;
                }
                if level_of.is_some_and(|l| self.layout_pick(key, l, value, now_ns)) {
                    return;
                }
                let names = Names {
                    presets: &self.presets,
                    detected: &self.detected,
                    choices: None,
                    judging: false,
                    scope: pages::Scope::of_level(Level::Game),
                    class: self.display_class(),
                    outputs: &self.runtime.audio_outputs,
                    video: self.video_menu.as_ref(),
                };
                let keep = self.keep_batch.moves(key, level);
                let found = pages::entry(&self.config, key)
                    .and_then(|e| Some((e.key, pages::value_of(e, value, names, &self.config)?)));
                let Some(((key, value), level)) = found.zip(pages::settings_level(level)) else {
                    return;
                };
                if key == DISPLAY_OUTPUT {
                    if let Value::Text(name) = &value {
                        self.choose_output(name);
                    }
                    return;
                }
                if key == DISPLAY_INTERLACE {
                    if let Value::Text(choice) = &value {
                        self.change_interlace(choice == "on");
                    }
                    return;
                }
                match pages::other_row(key) {
                    Some(_) if keep => self.keep_pair(level, now_ns),
                    Some(_) => {
                        let gate = self.gate(key, level, &value);
                        self.store_pick(key, level, value, gate, now_ns);
                    }
                    None => self.change_setting(key, level, Some(value), now_ns),
                }
            }
            Intent::KeepControls(level) => {
                if let Some(level) = pages::settings_level(level) {
                    self.keep_controls(level);
                }
            }
            Intent::ResetValue { key: ui_key, level } => {
                if self.reset_button(ui_key) {
                    return;
                }
                let level_of = pages::settings_level(level);
                if level_of.is_some_and(|l| self.core_option_change(ui_key, l, None)) {
                    return;
                }
                let key = pages::entry(&self.config, ui_key).map(|e| e.key);
                let Some((key, level)) = key.zip(pages::settings_level(level)) else {
                    return;
                };
                match pages::other_row(key) {
                    Some(_) if level == Level::Game && self.keep_batch.stays(ui_key) => {}
                    Some(_) => self.reset_pair(level, now_ns),
                    None => self.change_setting(key, level, None, now_ns),
                }
            }
            Intent::Action(pages::RESCAN_GAMES) => self.rescan_games(),
            Intent::Action(id @ (pages::REBOOT | pages::POWER_OFF)) => {
                let request = if id == pages::REBOOT {
                    PowerRequest::Reboot
                } else {
                    PowerRequest::PowerOff
                };
                self.request_power(request);
                if self.outcome.is_none() {
                    self.answer_action(id);
                }
            }
            Intent::Action(pages::FORMAT_SHARE) => {
                self.request_share_format();
                // A request in flight answers when the writer ends it.
                if self.format_request != super::FormatRequest::Waiting {
                    self.answer_action(pages::FORMAT_SHARE);
                }
            }
            Intent::Action(pages::KEEP_PICTURE) => self.keep_picture(now_ns),
            Intent::Action(pages::TRY_SETTINGS) => self.try_settings(now_ns),
            Intent::Action(id) if crate::state_pages::state_action(id).is_some() => {
                if let Some(action) = crate::state_pages::state_action(id) {
                    self.state_action(action);
                }
            }
            Intent::Action(id) if pages::disc_of_action(id).is_some() => {
                if let Some(index) = pages::disc_of_action(id) {
                    self.change_disc(index);
                }
            }
            Intent::Action(id) if self.controls_action(id, now_ns) => {}
            Intent::Action(id) => match crate::pad_page::pad_action(id) {
                Some(crate::pad_page::PadAction::MapButtons(port)) => {
                    self.map_port(port, Self::start_mapping);
                }
                Some(crate::pad_page::PadAction::Kind(port)) => {
                    self.map_port(port, |shell, key| shell.start_kind(key, false));
                }
                Some(crate::pad_page::PadAction::Change(port, control)) => {
                    self.map_port(port, |shell, key| shell.start_change(key, control));
                }
                Some(crate::pad_page::PadAction::Test(port)) => {
                    if !self.start_pad_test(port, now_ns) {
                        self.log(format!("no test for port {port}"));
                    }
                }
                Some(crate::pad_page::PadAction::Reset(port)) => {
                    self.reset_layout(port);
                    self.answer_action(id);
                }
                None => {}
            },
            Intent::SelectProfile(id) => {
                let profile = self.presets.profiles().get(id.0 as usize);
                if let Some(profile) = profile.map(|p| p.id.clone()) {
                    self.change_setting(
                        DISPLAY_MONITOR,
                        Level::Global,
                        Some(Value::Text(profile)),
                        now_ns,
                    );
                }
            }
            Intent::KeepMode => self.keep(now_ns),
            Intent::RevertMode => {
                let prompt = self.guard.pending();
                let step = prompt
                    .and_then(|p| self.with_engine(|guard, engine| guard.decline(p.id, engine)));
                if let Some(Ok(step)) = step {
                    self.on_guard(step, now_ns);
                }
            }
            Intent::Resume => {
                // The page of the menu leaves with it: its answers wait for
                // no one now.
                self.page_ask = None;
                if let Stage::Game(game) = &mut self.stage {
                    game.session.resume();
                }
            }
            Intent::QuitGame => {
                let resume = self.config.resume_on_start();
                if let Stage::Game(game) = &mut self.stage {
                    game.session.set_resume_on_quit(resume);
                }
                self.end_game(EndNotice::None);
            }
            Intent::DismissNotice(id) => {
                self.snap.notices.retain(|n| n.id != id);
                let told = self.pad_notes.answered(id);
                self.pad_told(told, false);
                self.unchecked_launch.take_if(|(notice, _)| *notice == id);
                self.restart_answer(id, false);
            }
            Intent::Picture(intent) => self.picture_intent(intent, now_ns),
            Intent::KeepPadMapping => self.keep_mapping(),
            Intent::RedoPadMapping => self.redo_mapping(),
            Intent::ChoosePadKind(kind) => self.choose_kind(kind),
            Intent::SwapPadInput => {
                if !self.swap_buttons() {
                    self.swap_inputs(now_ns);
                }
            }
            Intent::MapMissingControls => self.map_missing(),
            Intent::LeavePadTest => self.end_pad_test(),
            Intent::CancelPadMapping => {
                if self.end_button_choice() {
                    return;
                }
                if self.mapping.is_some() {
                    self.log("the mapping is cancelled; nothing changed".to_owned());
                }
                self.end_mapping();
            }
            Intent::AcceptNotice(id) => {
                self.snap.notices.retain(|n| n.id != id);
                if self.restart_answer(id, true) {
                    return;
                }
                let told = self.pad_notes.answered(id);
                self.pad_told(told, true);
                if let Some((_, game)) = self.unchecked_launch.take_if(|(notice, _)| *notice == id)
                {
                    self.log("an arcade game starts with no set check".to_owned());
                    self.relaunch_into(game);
                }
            }
        }
    }

    /// Starts a mapping of the pad on `port` with `start`.
    fn map_port(&mut self, port: u8, start: impl FnOnce(&mut Self, PadKey) -> bool) {
        let key = self.roster().get(port).map(|e| e.pad.key());
        if !key.is_some_and(|key| start(self, key)) {
            self.log(format!("no mapping for port {port}"));
        }
    }

    /// The answer of the notice of a pad, `Set up` or `Later`. Both keep
    /// that the player answered for a new controller, so its notice does
    /// not come back.
    fn pad_told(&mut self, told: Option<(NoteKind, crate::pad_notes::PadKey)>, set_up: bool) {
        let Some((kind, (identity, path))) = told else {
            return;
        };
        let key = PadKey { identity, path };
        if kind == NoteKind::Generic && self.pad_maps.locked().is_none() {
            let roster = self.roster();
            let mut pads = roster.ports().iter().flatten().map(|entry| &entry.pad);
            if let Some(pad) = pads.find(|pad| pad.key() == key) {
                self.store_asked(key, &fit_name(&pad.name, MAPPING_NAME_MAX_CHARS));
            }
        }
        let started = !set_up
            || match kind {
                NoteKind::Generic => self.start_kind(key, true),
                NoteKind::Incomplete => self.start_missing(key),
                NoteKind::Ignored | NoteKind::Checked => true,
            };
        if !started {
            self.open_pad_row(key);
        }
    }

    /// Opens the Input panel with the focus on the row of the pad `key`,
    /// or on its first row when the pad has no port now.
    fn open_pad_row(&mut self, PadKey { identity, path }: PadKey) {
        let roster = self.roster();
        let port = (0u8..).zip(roster.ports()).find_map(|(port, entry)| {
            entry
                .as_ref()
                .filter(|e| e.present && e.pad.identity == identity && e.pad.path == path)
                .map(|_| port)
        });
        let key = port.and_then(|port| pages::input_row_key(&roster, port));
        if !self.screens.open_panel(INPUT_PAGE, key) {
            self.log("the Input panel cannot open over the screen on show".to_owned());
        }
    }

    /// Starts a game. An arcade game first gets its set check on its own
    /// thread, which [`Self::poll_set_check`] takes; any other game ends
    /// the run with a relaunch into it. A launch while a game runs or a
    /// check runs is ignored.
    pub(super) fn launch(&mut self, game: neptron_ui::snapshot::GameId) {
        if !matches!(self.stage, Stage::List(_)) || self.outcome.is_some() {
            return;
        }
        let started = self
            .library
            .start_check(game, &self.paths.roms(), &self.paths.bios());
        match started {
            Ok(CheckStart::NotArcade) => self.relaunch_into(game),
            Ok(CheckStart::Started) => self.log("set check of an arcade game".to_owned()),
            Ok(CheckStart::Running) => {}
            Err(e) => self.notice(NoticeKind::Warning, format!("The game did not start: {e}.")),
        }
    }

    /// Takes a finished set check: the game starts, or a notice says why
    /// not. With no arcade index, the notice asks the player whether to
    /// start the game unchecked. The details of the check go to the log.
    pub(super) fn poll_set_check(&mut self) {
        let Some((game, result)) = self.library.poll_check() else {
            return;
        };
        let verdict = match result {
            Ok(verdict) => verdict,
            Err(e) => {
                self.notice(
                    NoticeKind::Warning,
                    format!("The files of the game could not be checked: {e}."),
                );
                return;
            }
        };
        for line in verdict.details() {
            self.log(format!("set check: {line}"));
        }
        let core = self
            .library
            .game(game)
            .map_or_else(String::new, |f| f.core.name.clone());
        match verdict.message(&core) {
            None => self.relaunch_into(game),
            Some(text) if verdict.stops() => self.notice(NoticeKind::Warning, text),
            Some(text) => {
                let id = self.notice_with_choice(NoticeKind::Warning, text, START_UNCHECKED);
                self.unchecked_launch = Some((id, game));
            }
        }
    }

    /// Takes a finished survey of the BIOS files, and loads the BIOS files
    /// page again when it shows an older one. It never waits.
    pub(super) fn poll_bios(&mut self) {
        self.library.poll_bios();
        if self.library.bios_changes() != self.bios_seen
            && self.snap.settings.is_for(pages::BIOS_PAGE)
        {
            self.reload_page();
        }
    }

    /// Puts disc `index` in the drive of the running game, from the Disc
    /// page, and shows the page again with the new disc.
    fn change_disc(&mut self, index: u32) {
        let Stage::Game(game) = &mut self.stage else {
            return;
        };
        let line = match game.session.change_disc(index) {
            Ok(()) => format!("disc {index} put in the drive"),
            Err(e) => format!("disc {index} not put in the drive: {e}"),
        };
        self.log(line);
        self.reload_page();
    }

    /// Ends the run with a relaunch into `game`, from the game list.
    fn relaunch_into(&mut self, game: neptron_ui::snapshot::GameId) {
        if !matches!(self.stage, Stage::List(_)) || self.outcome.is_some() {
            return;
        }
        if let Some(reference) = self.library.reference(game) {
            self.outcome = Some(Outcome::Relaunch(NextRun {
                pads: PadRecord::list(&self.roster()),
                game: Some(reference),
                notice: None,
            }));
        }
    }

    /// Scans the games folder again, reading every folder, on the scan
    /// thread. The game list stays usable, and the rescan row says that a
    /// scan runs. Ignored during a game and while a scan runs.
    ///
    /// The `Rescan games` row calls it through its intent. It is public for
    /// the tier 2 tests, and for a later `library rescan` command of the
    /// control protocol.
    pub fn rescan_games(&mut self) {
        if !matches!(self.stage, Stage::List(_)) {
            return;
        }
        let started = self.library.start_scan(
            self.paths.roms(),
            ScanKind::Rescan,
            std::time::SystemTime::now(),
        );
        match started {
            Ok(ScanStart::Started) => self.log("rescan of the games folder".to_owned()),
            Ok(ScanStart::Running) => self.log("rescan asked while a scan runs".to_owned()),
            Err(e) => self.notice(
                NoticeKind::Warning,
                format!("The game scan did not start: {e}."),
            ),
        }
        self.reload_page();
    }

    /// Ends the run for a reboot or a power-off, as a quit: the caller
    /// writes the settings and joins the threads, and the launcher asks
    /// init. Ignored when [`power::takes_request`] says no: during a game,
    /// with no power control, while a display change waits for its
    /// confirmation, and after the run has an outcome. The end of the run
    /// is clean, so it counts no failed boot.
    ///
    /// The rows of the Machine panel call it through their intents. It is
    /// public for the tier 2 tests.
    pub fn request_power(&mut self, request: PowerRequest) {
        if !power::takes_request(self.run_state()) {
            return;
        }
        let outcome = request.outcome();
        self.log(format!("{outcome:?} from the Machine panel"));
        self.outcome = Some(outcome);
    }

    /// Asks the storage script for the format of the share partition that
    /// it offered at this boot: the request file goes to the writer thread,
    /// and the run ends with a reboot, as for [`Self::request_power`], only
    /// once the writer has written it ([`Self::poll_format_request`]). The
    /// frontend never formats; the script checks the disk again at the next
    /// boot. Ignored with no offer, while a request waits or after one
    /// failed, and when the run takes no reboot.
    ///
    /// The `Format share` row calls it through its intent. It is
    /// public for the tier 2 tests.
    pub fn request_share_format(&mut self) {
        let Some(offer) = self.share_offer.clone() else {
            return;
        };
        if self.format_request != super::FormatRequest::None
            || !power::takes_request(self.run_state())
        {
            return;
        }
        self.log(format!(
            "format of the share partition {} asked from the Machine panel",
            offer.device
        ));
        self.outbox.send(Job::ShareFormatRequest {
            text: offer.request_text(),
        });
        self.format_request = super::FormatRequest::Waiting;
    }

    /// Takes the result of a waiting format request: a written request file
    /// ends the run with a reboot; a failed write ends nothing, shows a
    /// Warning notice, and disables the row for this run. It never waits.
    pub(super) fn poll_format_request(&mut self) {
        if self.format_request != super::FormatRequest::Waiting {
            return;
        }
        match self.outbox.request_result() {
            None => {}
            Some(Ok(())) => {
                self.log("the format request is written".to_owned());
                self.request_power(PowerRequest::Reboot);
                if self.outcome.is_some() {
                    self.format_request = super::FormatRequest::None;
                } else {
                    // A display change opened its confirmation while the
                    // writer wrote: the run takes no reboot now, and the
                    // request waits on the state partition.
                    self.format_request = super::FormatRequest::Written;
                    self.log("the format request waits for the next start".to_owned());
                    self.notice(
                        NoticeKind::Info,
                        pages::FORMAT_NEXT_RESTART_NOTICE.to_owned(),
                    );
                    self.answer_action(pages::FORMAT_SHARE);
                    self.reload_page();
                }
            }
            Some(Err(e)) => {
                self.format_request = super::FormatRequest::Failed;
                self.log(format!("the format request was not written: {e}"));
                self.notice(
                    NoticeKind::Warning,
                    pages::FORMAT_NOT_SAVED_NOTICE.to_owned(),
                );
                self.answer_action(pages::FORMAT_SHARE);
                self.reload_page();
            }
        }
    }

    /// What the run is doing, for a power request.
    pub(super) fn run_state(&self) -> power::RunState {
        power::RunState {
            in_list: matches!(self.stage, Stage::List(_)),
            control: self.runtime.power,
            pending: self.guard.pending().is_some(),
            ended: self.outcome.is_some(),
        }
    }

    /// Ends the game and the run, with a relaunch to the game list and the
    /// notice that [`pick_notice`] takes.
    pub(super) fn end_game(&mut self, notice: EndNotice) {
        let pads = PadRecord::list(&self.roster());
        let Stage::Game(game) = std::mem::replace(&mut self.stage, Stage::Ended) else {
            return;
        };
        // The last save RAM flush can take longer than the watchdog waits.
        self.runtime.pulse.leave_game();
        let report = game.session.quit();
        self.log(frame_times_line(&report.frame_times));
        let mut picked = pick_notice(notice, lost_save(&report));
        if let Some(Err(reason)) = &report.resume {
            let text = format!("The game could not keep its place: {reason}.");
            self.log(text.clone());
            picked.shown.get_or_insert(text);
        }
        if let Some(text) = picked.logged {
            self.log(format!("a notice the game list does not show: {text}"));
        }
        self.outcome = Some(Outcome::Relaunch(NextRun {
            game: None,
            notice: picked.shown,
            pads,
        }));
    }

    /// The answer Keep of the confirm dialog. Every confirmation that the
    /// guard refuses goes to the log, and the dialog stays: for example a
    /// Keep while the change shows no valid picture. The UI shows no Keep
    /// at 0 s, so a refusal for the deadline only comes from a fault.
    fn keep(&mut self, now_ns: u64) {
        let Some(prompt) = self.guard.pending() else {
            return;
        };
        let result = match &self.stage {
            Stage::List(list) => self.guard.confirm(prompt.id, now_ns, &list.engine),
            Stage::Game(game) => self.guard.confirm(prompt.id, now_ns, game.session.video()),
            Stage::Ended => return,
        };
        match result {
            Ok(step) => self.on_guard(step, now_ns),
            Err(e) => self.log(format!("keep refused: {e}")),
        }
    }

    /// The row `Keep this picture` in safe mode: the picture on screen
    /// becomes the kept configuration, and the global settings name it, so
    /// the next boot starts on it with no prompt.
    fn keep_picture(&mut self, now_ns: u64) {
        let result = match &self.stage {
            Stage::List(list) => self.guard.keep_shown(&list.engine),
            Stage::Game(game) => self.guard.keep_shown(game.session.video()),
            Stage::Ended => return,
        };
        match result {
            Ok(step) => {
                self.on_guard(step, now_ns);
                let kept = self.guard.active().clone();
                self.rewrite_global(&kept);
                self.follow_stored_monitor();
                self.reload_page();
            }
            Err(e) => self.log(format!("keep refused: {e}")),
        }
    }

    /// The row `Try my settings again` after failed boots: safe mode ends,
    /// and the configuration of the settings applies, under a prompt when
    /// its monitor is not known.
    fn try_settings(&mut self, now_ns: u64) {
        let Some(config) = self.display_config() else {
            self.notice(
                NoticeKind::Error,
                "The display setting does not map to a picture.".to_owned(),
            );
            return;
        };
        let trusted = self.detected.trusts(&self.monitor_setting());
        if let Some(step) =
            self.with_engine(|guard, engine| guard.retry_settings(config, trusted, now_ns, engine))
        {
            self.on_guard(step, now_ns);
        }
        self.reload_page();
    }

    /// Sets (`Some`) or unsets (`None`) a setting at a level. A setting with
    /// no effect on the signal is written at once and applied live. A TV
    /// width on a confirmed monitor is written at once and goes to the
    /// guard with no prompt: it only changes which modes the validator gave
    /// for that monitor the policy picks. Any other display setting goes to
    /// the guard under a prompt: it is on screen at once and reaches its
    /// file only when the player keeps it. The picture mode and the refresh
    /// rate do not come here: they are one pair ([`Self::store_pick`]).
    pub(super) fn change_setting(
        &mut self,
        key: &'static str,
        level: Level,
        value: Option<Value>,
        now_ns: u64,
    ) {
        let Some(entry) = self.config.schema().get(key).copied() else {
            return;
        };
        // The store of both rows is `[video]` of `neptron.toml`.
        if key == DISPLAY_OUTPUT || key == DISPLAY_INTERLACE || self.config.file(level).is_none() {
            return;
        }
        // A turn of the screen in a game would plan the game and the menu
        // again at once; its row is disabled there.
        if key == DISPLAY_ORIENTATION && self.in_game() {
            return;
        }
        // A pick of 60 Hz removes the stored answer, so the next 60 Hz game
        // asks the TV again under the keep prompt: only a Keep stores it.
        let value = match value {
            Some(Value::Text(text)) if key == DISPLAY_TV_60HZ_GAMES && text == "60hz" => None,
            other => other,
        };
        let old = self.config.get(level, key).cloned();
        let changed = match value.clone() {
            Some(v) => self.config.set(level, key, v).map(drop),
            None => {
                self.config.unset(level, key);
                Ok(())
            }
        };
        if let Err(e) = changed {
            self.notice(
                NoticeKind::Error,
                format!("The setting was not changed: {e}."),
            );
            return;
        }
        // An orientation applies at once and is stored, with no prompt: the
        // menu stays usable in every orientation, and every mode it gives
        // still goes through the validator of the engine.
        if ORIENTATION_KEYS.contains(&key) {
            self.write_setting(level, key, value);
            self.apply_orientation();
            self.reload_page();
            return;
        }
        match entry.safety {
            Safety::None => {
                self.write_setting(level, key, value);
                self.apply_live(key);
            }
            Safety::Validated if self.guard.phase() == Phase::Confirmed => {
                self.write_settings(level, vec![(key, value)]);
                self.follow(now_ns);
            }
            Safety::Validated | Safety::ConfirmOrRevert => {
                self.pending.push(PendingChange {
                    level,
                    key,
                    old,
                    new: value,
                });
                self.propose(now_ns);
            }
        }
        self.reload_page();
    }

    /// What a pick of `value` for `key` at `level` in a menu does, by the
    /// rule that builds its option in the menu of that level
    /// (`pages::gate`), from the answers of the loaded page. The frame
    /// makes no answer at once for a pick: with no settled answers the
    /// pick is refused.
    pub(super) fn gate(&self, key: &str, level: Level, value: &Value) -> Gate {
        if pages::other_row(key).is_none() {
            return Gate::Set { note: None };
        }
        let choices = self.picture_answers(level).flatten();
        pages::gate(
            key,
            &value.to_string(),
            choices.as_ref(),
            self.scope_of(level),
        )
    }

    /// [`Self::gate`] for the control protocol, which is no player path:
    /// the answers are made at once when they are not there.
    pub(super) fn gate_now(&self, key: &str, level: Level, value: &Value) -> Gate {
        if pages::other_row(key).is_none() {
            return Gate::Set { note: None };
        }
        let choices = self.picture_choices(level);
        pages::gate(
            key,
            &value.to_string(),
            choices.as_ref(),
            self.scope_of(level),
        )
    }

    /// A short notice for a value that the display does not give, and the
    /// line in the log.
    pub(super) fn refuse_value(&mut self, key: &str, value: &Value, reason: &str) {
        self.log(format!("{key} = {value}: not offered: {reason}"));
        self.notice(
            NoticeKind::Info,
            format!("Not changed: {}.", pages::lower_first(reason)),
        );
    }

    /// A change of the picture mode or the refresh choice in a game: the
    /// picture notice shows again for the first new picture.
    pub(super) fn note_picture_change(&mut self, key: &str) {
        if key != DISPLAY_STYLE && key != DISPLAY_REFRESH_POLICY {
            return;
        }
        if let Stage::Game(game) = &self.stage
            && let Some(current) = game.session.video().current()
        {
            self.picture_notice =
                PictureNotice::after_change(proposal_hash(&current.chosen.proposal));
        }
    }

    /// Gives the display configuration of the settings in memory to the
    /// guard. The same configuration as on the engine needs no prompt: the
    /// waiting changes are written at once.
    pub(super) fn propose(&mut self, now_ns: u64) {
        let Some(config) = self.display_config() else {
            self.notice(
                NoticeKind::Error,
                "The display setting does not map to a picture.".to_owned(),
            );
            return;
        };
        // In safe mode the configuration on screen still waits for a Keep:
        // keeping it ends safe mode.
        if self.guard.phase() == Phase::Confirmed && &config == self.guard.active() {
            let changes = std::mem::take(&mut self.pending);
            self.write_pending(changes);
            return;
        }
        if let Some(step) = self.with_engine(|guard, engine| guard.propose(config, now_ns, engine))
        {
            self.on_guard(step, now_ns);
        }
    }

    /// Gives the policy settings of the settings in memory to the guard,
    /// with no prompt.
    pub(super) fn follow(&mut self, now_ns: u64) {
        self.sync_monitor_profile();
        let Some(config) = self.display_config() else {
            self.notice(
                NoticeKind::Error,
                "The display setting does not map to a picture.".to_owned(),
            );
            return;
        };
        if let Some(step) =
            self.with_engine(|guard, engine| guard.follow_settings(config.settings, engine))
        {
            self.on_guard(step, now_ns);
        }
    }

    /// The screen type that the run uses for `display.monitor`: on a board
    /// run only a screen type inside the class of its answer
    /// ([`crate::video_start::RunVideo::screen_type`]).
    pub(super) fn monitor_setting(&self) -> String {
        match self.runtime.video.as_ref() {
            Some(video) => video.screen_type(&self.config.monitor(), &self.presets).0,
            None => self.config.monitor(),
        }
    }

    /// The identity of the guard place that the run names in place of the
    /// EDID ([`crate::video_start::RunVideo::place_identity`]).
    pub(super) fn place_identity(&self) -> Option<String> {
        self.runtime
            .video
            .as_ref()
            .and_then(crate::video_start::RunVideo::place_identity)
    }

    /// Gives the settings the id of the monitor profile that the settings
    /// ask for, before the 60 Hz standard of a game: its file holds the
    /// global picture position.
    pub(super) fn sync_monitor_profile(&mut self) {
        let wanted = self
            .detected
            .wanted(&self.monitor_setting(), &self.config.tv(), &self.presets)
            .unwrap_or_else(|_| self.safe.monitor.clone());
        self.config.set_monitor_profile(&wanted.profile().id);
    }

    /// The display configuration that the settings in memory ask for: the
    /// global monitor (on a TV, the profile of the global standard, or in
    /// a game the standard of the game), and the policy of the game, or
    /// the global policy in the game list.
    pub(super) fn display_config(&self) -> Option<DisplayConfig> {
        let wanted = self
            .detected
            .wanted(&self.monitor_setting(), &self.config.tv(), &self.presets)
            .unwrap_or_else(|_| self.safe.monitor.clone());
        let monitor = self.game_monitor(wanted);
        let settings = if self.in_game() {
            self.config.policy()
        } else {
            self.config.global_policy()
        };
        Some(DisplayConfig {
            monitor,
            settings: settings.ok()?,
        })
    }

    /// Applies a setting that does not change the signal.
    fn apply_live(&mut self, key: &str) {
        if key == CONTROLS_LAYOUT {
            self.apply_controls();
            return;
        }
        self.screensaver
            .set_timeout(self.config.screensaver_timeout_ns());
        let scanlines = self.config.scanlines();
        let flicker_filter = self.config.flicker_filter();
        let hold_ns = self.config.start_hold_ns();
        let volume = self.config.volume_percent();
        match &mut self.stage {
            // The game list plays no game audio: the next game resolves
            // the volume at its launch.
            Stage::List(_) if key == AUDIO_VOLUME => {}
            Stage::Game(game) if key == AUDIO_VOLUME => game.session.set_volume_percent(volume),
            Stage::List(list) if key == INPUT_MENU_HOLD_START_SECONDS => {
                list.hotkeys.set_start_hold_ns(hold_ns);
            }
            Stage::Game(game) if key == INPUT_MENU_HOLD_START_SECONDS => {
                game.session.set_start_hold_ns(hold_ns);
            }
            Stage::List(list) => {
                if let Ok(scanlines) = scanlines {
                    list.engine.set_scanlines(scanlines);
                }
                if let Ok(on) = flicker_filter {
                    list.engine.set_flicker_filter(on);
                }
            }
            Stage::Game(game) => {
                if let Ok(scanlines) = scanlines {
                    game.session.set_scanlines(scanlines);
                }
                if let Ok(on) = flicker_filter {
                    game.session.set_flicker_filter(on);
                }
            }
            Stage::Ended => {}
        }
    }
}

/// The notice of the end of a game, before the notice of a lost save is
/// weighed against it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum EndNotice {
    /// The player quit: no notice of its own.
    None,
    /// A notice that comes before a lost save: the game did not start
    /// (S2), so it had no play to save.
    First(String),
    /// A notice that comes after a lost save: the core ended a game that
    /// ran (S3), or the session failed (a stalled display, for example
    /// after an hour of play). The lost save is worth more to the player.
    AfterSave(String),
}

/// The notices after a game: the one the game list shows, and the one
/// that lost, which goes to the log only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Picked {
    /// The notice of the game list.
    pub(super) shown: Option<String>,
    /// The notice that lost to it, for the log.
    pub(super) logged: Option<String>,
}

/// The one notice of the game list after a game, the end notice or the
/// notice of a lost save in the order of [`EndNotice`], and the other one
/// for the log, so no notice is lost in silence.
pub(super) fn pick_notice(end: EndNotice, lost_save: Option<String>) -> Picked {
    match end {
        EndNotice::None => Picked {
            shown: lost_save,
            logged: None,
        },
        EndNotice::First(text) => Picked {
            shown: Some(text),
            logged: lost_save,
        },
        EndNotice::AfterSave(text) => match lost_save {
            Some(lost) => Picked {
                shown: Some(lost),
                logged: Some(text),
            },
            None => Picked {
                shown: Some(text),
                logged: None,
            },
        },
    }
}

/// The log line of the frame times of a game at its end, so that a run
/// with no control tool keeps them.
pub(super) fn frame_times_line(times: &FrameTimesReport) -> String {
    format!("frame times at the end of the game: {times}")
}

/// The notice of a save RAM that the save file does not hold at the end of
/// the game. Only the last flush decides: a failed write in the game that a
/// later write repaired lost nothing.
pub(super) fn lost_save(report: &ExitReport) -> Option<String> {
    if !matches!(report.save, Flush::Failed | Flush::WriteFailed) {
        return None;
    }
    Some(match &report.save_stats.last_error {
        Some(e) => format!("The game was not saved: {e}."),
        None => "The game was not saved: the last write did not finish.".to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use neptron_session::{Counters, Flush, SaveError, SaveStats};

    use super::*;

    fn report(save: Flush, last_error: Option<SaveError>) -> ExitReport {
        ExitReport {
            save,
            save_stats: SaveStats {
                last_error,
                ..SaveStats::default()
            },
            counters: Counters::default(),
            frame_times: neptron_session::FrameTimesReport::default(),
            resume: None,
        }
    }

    fn copy_error() -> Option<SaveError> {
        Some(SaveError::WriterStopped {
            path: "game.srm".into(),
        })
    }

    #[test]
    fn a_failure_that_a_later_write_repaired_is_not_a_lost_save() {
        assert_eq!(lost_save(&report(Flush::Written, copy_error())), None);
        assert_eq!(lost_save(&report(Flush::Unchanged, copy_error())), None);
        assert_eq!(lost_save(&report(Flush::NoSaveRam, None)), None);
    }

    fn picked(shown: Option<&str>, logged: Option<&str>) -> Picked {
        Picked {
            shown: shown.map(str::to_owned),
            logged: logged.map(str::to_owned),
        }
    }

    const LOST: &str = "The game was not saved: disk full.";

    #[test]
    fn a_failed_start_is_shown_and_a_lost_save_goes_to_the_log() {
        assert_eq!(
            pick_notice(EndNotice::First("S2".to_owned()), Some(LOST.to_owned())),
            picked(Some("S2"), Some(LOST))
        );
        assert_eq!(
            pick_notice(EndNotice::First("S2".to_owned()), None),
            picked(Some("S2"), None)
        );
    }

    #[test]
    fn a_lost_save_is_shown_before_a_stop_and_the_stop_goes_to_the_log() {
        assert_eq!(
            pick_notice(EndNotice::AfterSave("S3".to_owned()), Some(LOST.to_owned())),
            picked(Some(LOST), Some("S3"))
        );
        assert_eq!(
            pick_notice(EndNotice::AfterSave("S3".to_owned()), None),
            picked(Some("S3"), None)
        );
    }

    #[test]
    fn a_lost_save_is_shown_before_a_session_error_after_play() {
        let stalled = "The game stopped: no flip completed for 10 frames.";
        assert_eq!(
            pick_notice(
                EndNotice::AfterSave(stalled.to_owned()),
                Some(LOST.to_owned())
            ),
            picked(Some(LOST), Some(stalled))
        );
        assert_eq!(
            pick_notice(EndNotice::AfterSave(stalled.to_owned()), None),
            picked(Some(stalled), None)
        );
    }

    #[test]
    fn a_gl_core_with_no_picture_is_shown_and_a_lost_save_goes_to_the_log() {
        let h3 = crate::start_failure::no_picture_notice("Crazy Taxi");
        assert_eq!(
            pick_notice(EndNotice::First(h3.clone()), Some(LOST.to_owned())),
            picked(Some(&h3), Some(LOST))
        );
    }

    #[test]
    fn a_lost_save_is_shown_before_a_lost_gl_context() {
        let h4 = crate::start_failure::CONTEXT_LOST_NOTICE;
        assert_eq!(
            pick_notice(EndNotice::AfterSave(h4.to_owned()), Some(LOST.to_owned())),
            picked(Some(LOST), Some(h4))
        );
        assert_eq!(
            pick_notice(EndNotice::AfterSave(h4.to_owned()), None),
            picked(Some(h4), None)
        );
    }

    #[test]
    fn a_quit_shows_only_a_lost_save() {
        assert_eq!(
            pick_notice(EndNotice::None, Some(LOST.to_owned())),
            picked(Some(LOST), None)
        );
        assert_eq!(pick_notice(EndNotice::None, None), picked(None, None));
    }

    #[test]
    fn a_failed_last_flush_is_a_lost_save() {
        for flush in [Flush::Failed, Flush::WriteFailed] {
            let text = lost_save(&report(flush, copy_error())).expect("a notice");
            assert!(text.starts_with("The game was not saved: "), "{text}");
        }
    }

    #[test]
    fn the_end_of_a_game_logs_its_frame_times() {
        let times = FrameTimesReport {
            late_gaps: 3,
            ..FrameTimesReport::default()
        };
        let line = frame_times_line(&times);
        assert!(
            line.starts_with("frame times at the end of the game: core_run [n=0 "),
            "{line}"
        );
        assert!(line.contains(" late_gaps 3 "), "{line}");
    }
}
