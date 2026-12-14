//! The changes of the core option pages: the user values in the settings
//! files, a live change sent to the core, and the restart notice
//! (`docs/spec/core-options.md`).

use neptron_backend::{AudioSink, Clock, Display, InputSource};
use neptron_input::PadRoster;
use neptron_library::{Apply, CoreDef, MachineClass};
use neptron_settings::{DISPLAY_INTERNAL_RESOLUTION, INPUT_PAD_TYPE, Level, Value};
use neptron_ui::Value as UiValue;
use neptron_ui::snapshot::{Notice, NoticeId, NoticeKind, SettingKey};

use super::{Outcome, Shell, Stage};
use crate::core_pages::{self, CoreRow};
use crate::outbox::{FileTarget, Job};
use crate::relaunch::{NextRun, PadRecord};

impl<D: Display, S: AudioSink, I: InputSource + PadRoster, C: Clock + Clone> Shell<D, S, I, C> {
    /// The machine class of the run, for the defaults of the core files
    /// and the scales of the Internal resolution row.
    pub fn machine(&self) -> MachineClass {
        self.runtime.machine.unwrap_or(MachineClass::Pc)
    }

    /// Each game frame: the line of the log when the session picked an
    /// internal resolution below the value of the player, with the reason.
    pub(super) fn poll_scale_note(&mut self) {
        let Stage::Game(game) = &mut self.stage else {
            return;
        };
        if let Some(note) = game.session.take_scale_note() {
            self.log(note.to_string());
        }
    }

    /// Carries out a set (`Some`) or a reset (`None`) of a row of the core
    /// option pages at `level`. Returns false for a key of another page.
    pub(super) fn core_option_change(
        &mut self,
        key: SettingKey,
        level: Level,
        value: Option<UiValue>,
    ) -> bool {
        let Some(row) = core_pages::core_row(key) else {
            return false;
        };
        let index = match value {
            Some(UiValue::Choice(i)) => Some(i),
            Some(_) => return true,
            None => None,
        };
        match row {
            CoreRow::GameOption(place) => self.game_option_change(place, level, index),
            CoreRow::SystemController(system) => self.system_controller_change(system, index),
            CoreRow::SystemOption { system, option } => {
                self.system_option_change(system, option, index);
            }
            CoreRow::GameResolution => self.resolution_change(None, level, index),
            CoreRow::SystemResolution(system) => {
                self.resolution_change(Some(system), Level::System, index);
            }
        }
        self.reload_page();
        true
    }

    /// A row of the Game options page: the option at `place` of the core of
    /// the game, at the game or the system level of the game.
    fn game_option_change(&mut self, place: usize, level: Level, index: Option<usize>) {
        let Some((system, core)) = self.game_core() else {
            return;
        };
        let Some((key, value)) = self.option_value(&core, &system, place, index) else {
            return;
        };
        let before = self.effective(&core, &system, &key);
        match self
            .config
            .set_core(level, &core.id, &key, value.as_deref())
        {
            Ok(_) => {
                if let Some(target) = self.config.file(level) {
                    self.send_core(target, &core.id, key.clone(), value);
                }
            }
            Err(e) => {
                self.log(format!("core option {key} not changed: {e}"));
                return;
            }
        }
        self.apply_change(&core, &system, place, &key, before);
    }

    /// The Controller of the page of the system at `system` of the catalog.
    fn system_controller_change(&mut self, system: usize, index: Option<usize>) {
        let Some(id) = self.system_id(system) else {
            return;
        };
        let value = index.map(|i| {
            let text = if i == 0 { "analog" } else { "digital" };
            Value::Text(text.to_owned())
        });
        match self.config.set_system(&id, INPUT_PAD_TYPE, value.clone()) {
            Ok(_) => self.outbox.send(Job::Settings {
                target: FileTarget::System(id),
                changes: vec![(INPUT_PAD_TYPE, value)],
            }),
            Err(e) => self.log(format!("{INPUT_PAD_TYPE} not changed: {e}")),
        }
    }

    /// A shown option of the page of the system at `system` of the catalog.
    /// When the game runs on that system, a change of its value applies as
    /// a change of the Game options page does.
    fn system_option_change(&mut self, system: usize, option: usize, index: Option<usize>) {
        let Some(id) = self.system_id(system) else {
            return;
        };
        let Some(core) = self.library.catalog().core_for(&id).cloned() else {
            return;
        };
        let Some((key, value)) = self.option_value(&core, &id, option, index) else {
            return;
        };
        let running = self
            .game_core()
            .is_some_and(|(system, c)| system == id && c.id == core.id);
        let before = running.then(|| self.effective(&core, &id, &key)).flatten();
        match self
            .config
            .set_system_core(&id, &core.id, &key, value.as_deref())
        {
            Ok(_) => self.send_core(FileTarget::System(id.clone()), &core.id, key.clone(), value),
            Err(e) => {
                self.log(format!("core option {key} not changed: {e}"));
                return;
            }
        }
        if running {
            self.apply_change(&core, &id, option, &key, before);
        }
    }

    /// The Internal resolution of the Game options page (`system` is
    /// `None`, at `level`) or of the page of the system at `system` of the
    /// catalog. A pick (`Some` index) sets the scale of that place of the
    /// row, a reset (`None`) removes the value. When the game runs on the
    /// system, the session picks its scale again at once.
    fn resolution_change(&mut self, system: Option<usize>, level: Level, index: Option<usize>) {
        let id = match system {
            Some(place) => self.system_id(place),
            None => self.game_core().map(|(id, _)| id),
        };
        let Some(id) = id else {
            return;
        };
        let Some(core) = self.library.catalog().core_for(&id) else {
            return;
        };
        let Some(scales) = core_pages::resolution_scales(core, self.machine()) else {
            return;
        };
        let value = match index {
            Some(i) => {
                let Some(text) = scales
                    .get(i)
                    .copied()
                    .and_then(core_pages::resolution_value)
                else {
                    return;
                };
                Some(Value::Text(text.to_owned()))
            }
            None => None,
        };
        let key = DISPLAY_INTERNAL_RESOLUTION;
        let written = match system {
            Some(_) => self
                .config
                .set_system(&id, key, value.clone())
                .map(|_| Some(FileTarget::System(id.clone()))),
            None => match value.clone() {
                Some(v) => self
                    .config
                    .set(level, key, v)
                    .map(|_| self.config.file(level)),
                None => {
                    self.config.unset(level, key);
                    Ok(self.config.file(level))
                }
            },
        };
        match written {
            Ok(Some(target)) => self.outbox.send(Job::Settings {
                target,
                changes: vec![(key, value)],
            }),
            Ok(None) => {}
            Err(e) => {
                self.log(format!("{key} not changed: {e}"));
                return;
            }
        }
        let wanted = self.config.internal_resolution();
        if let Stage::Game(game) = &mut self.stage
            && game.reference.system == id
        {
            game.session.set_internal_resolution(wanted);
        }
    }

    /// The key of the shown option at `place` and the value of a pick
    /// (`Some` index) or a reset (`None`).
    fn option_value(
        &self,
        core: &CoreDef,
        system: &str,
        place: usize,
        index: Option<usize>,
    ) -> Option<(String, Option<String>)> {
        match index {
            Some(i) => {
                let (key, value) = core_pages::picked(core, system, place, i, &self.offers)?;
                Some((key, Some(value)))
            }
            None => {
                let (key, _) = core.shown_options(system).nth(place)?;
                Some((key.to_owned(), None))
            }
        }
    }

    /// After a change of the value of `key` in the files: a new value of a
    /// live option goes to the core at once; a new value of a restart
    /// option asks whether to restart the game. A value that the files give
    /// as before changes nothing, as the keep prompt that moves a value to
    /// the system level.
    fn apply_change(
        &mut self,
        core: &CoreDef,
        system: &str,
        place: usize,
        key: &str,
        before: Option<String>,
    ) {
        let after = self.effective(core, system, key);
        if after == before {
            return;
        }
        let Some((_, shown)) = core.shown_options(system).nth(place) else {
            return;
        };
        match shown.apply {
            Apply::Live => {
                let Some(value) = after else { return };
                if let Stage::Game(game) = &mut self.stage
                    && let Err(e) = game.session.host_mut().set_option(key, &value)
                {
                    self.log(format!("core option {key} not sent to the core: {e}"));
                }
            }
            Apply::Restart => {
                let label = shown.label.clone();
                self.ask_restart(&label);
            }
        }
    }

    /// The value of `key` that the files and the defaults give the game
    /// now, as a launch would hold it.
    fn effective(&self, core: &CoreDef, system: &str, key: &str) -> Option<String> {
        let resolved = core.resolve_options(
            system,
            self.machine(),
            &self.config.core_values(Level::Game, &core.id),
            &self.config.core_values(Level::System, &core.id),
            &self.offers,
        );
        resolved
            .values
            .into_iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }

    fn send_core(&mut self, target: FileTarget, core: &str, key: String, value: Option<String>) {
        self.outbox.send(Job::CoreOptions {
            target,
            core: core.to_owned(),
            changes: vec![(key, value)],
        });
    }

    /// The system and the core of the running game.
    pub(super) fn game_core(&self) -> Option<(String, CoreDef)> {
        let Stage::Game(game) = &self.stage else {
            return None;
        };
        let system = game.reference.system.clone();
        let core = self.library.catalog().core_for(&system)?.clone();
        Some((system, core))
    }

    fn system_id(&self, place: usize) -> Option<String> {
        self.library
            .catalog()
            .systems()
            .get(place)
            .map(|s| s.folder.clone())
    }

    /// Shows the restart notice for the option `label`, unless one is open.
    fn ask_restart(&mut self, label: &str) {
        if !matches!(self.stage, Stage::Game(_)) {
            return;
        }
        if let Some(id) = self.restart_notice
            && self.snap.notices.iter().any(|n| n.id == id)
        {
            return;
        }
        let id = NoticeId(self.next_notice);
        self.next_notice = self.next_notice.wrapping_add(1);
        let notice = Notice::new(id, core_pages::restart_text(label), NoticeKind::Info)
            .with_title(core_pages::RESTART_TITLE)
            .with_cancel(core_pages::LATER_LABEL)
            .with_choice(core_pages::RESTART_LABEL);
        self.add_notice(notice);
        self.restart_notice = Some(id);
    }

    /// The answer `Restart` of the restart notice `id`: the game ends as
    /// `Quit game` ends it, so the session writes its save RAM, and the
    /// next run starts the same game. Returns false for another notice.
    pub(super) fn restart_answer(&mut self, id: NoticeId, restart: bool) -> bool {
        if self.restart_notice != Some(id) {
            return false;
        }
        self.restart_notice = None;
        if !restart {
            return true;
        }
        let pads = PadRecord::list(&self.roster());
        let Stage::Game(game) = std::mem::replace(&mut self.stage, Stage::Ended) else {
            return true;
        };
        // The last save RAM flush can take longer than the watchdog waits.
        self.runtime.pulse.leave_game();
        let reference = game.reference.clone();
        let report = game.session.quit();
        self.log(super::intents::frame_times_line(&report.frame_times));
        let lost = super::intents::lost_save(&report);
        if let Some(text) = &lost {
            self.log(format!("restart: {text}"));
        }
        self.log(format!("the game starts again: {}", reference.path));
        self.outcome = Some(Outcome::Relaunch(NextRun {
            pads,
            game: Some(reference),
            notice: lost,
        }));
        true
    }
}
