//! The save states of the running game: the actions of the slot pages,
//! the events of the session as notices, and the pages that follow the
//! slots (`docs/spec/save-states.md`, section 10).

use neptron_backend::{AudioSink, Clock, Display, InputSource};
use neptron_input::PadRoster;
use neptron_session::{ResumeOutcome, StateEvent};

use super::{Shell, Stage};
use crate::state_pages::{self, LOAD_STATE_PAGE, SAVE_STATE_PAGE, StateAction};

impl<D: Display, S: AudioSink, I: InputSource + PadRoster, C: Clock + Clone> Shell<D, S, I, C> {
    /// Carries out a state action of the slot pages or the quick menu. A
    /// request the session does not take goes to the log, ends the action
    /// for the UI, and for a save shows the notice of a save that failed.
    pub(super) fn state_action(&mut self, action: StateAction) {
        let Stage::Game(game) = &mut self.stage else {
            self.answer_action(action.id());
            return;
        };
        let result = match action {
            StateAction::Save(slot) => game.session.save_state(slot),
            StateAction::Load(slot) => game.session.load_state(slot),
            StateAction::Undo => game.session.undo_load(),
        };
        if let Err(e) = result {
            let reason = e.to_string();
            self.log(format!(
                "the state action {action:?} was not taken: {reason}"
            ));
            if let Some((kind, text)) = state_pages::refused_notice(action, &reason) {
                self.notice(kind, text);
            }
            self.answer_action(action.id());
        }
        self.follow_states();
    }

    /// Each game frame: the resume notice of the launch once, the events
    /// of the state jobs as notices, the menu that closes after a load,
    /// and the pages of the slots that follow the slots.
    pub(super) fn poll_states(&mut self) {
        let Stage::Game(game) = &mut self.stage else {
            return;
        };
        if !game.resume_told {
            game.resume_told = true;
            let told = game
                .session
                .resume_outcome()
                .filter(|o| **o != ResumeOutcome::NoState)
                .map(|o| {
                    (
                        format!("resume on start: {o:?}"),
                        state_pages::resume_notice(o),
                    )
                });
            if let Some((line, notice)) = told {
                self.log(line);
                if let Some(text) = notice {
                    self.notice(neptron_ui::snapshot::NoticeKind::Warning, text);
                }
            }
        }
        loop {
            let Stage::Game(game) = &mut self.stage else {
                return;
            };
            let Some(event) = game.session.take_state_event() else {
                break;
            };
            let notice = state_pages::event_notice(&event, game.low_space_said);
            if matches!(event, StateEvent::Saved { free_bytes: Some(free), .. }
                if free < state_pages::LOW_SPACE_NOTICE_BYTES)
            {
                game.low_space_said = true;
            }
            let loaded = matches!(event, StateEvent::Loaded { .. });
            self.log(format!("save state: {event:?}"));
            if let Some((kind, text)) = notice {
                self.notice(kind, text);
            }
            if let Some(id) = state_pages::ended_action(&event) {
                self.answer_action(id);
            }
            if loaded && !self.screens.leave_menu() {
                self.log("a state loaded with no quick menu open".to_owned());
            }
        }
        self.follow_states();
    }

    /// Each game frame: the notice of a restored save once, and the
    /// notice when the share failed during play and the save RAM went to
    /// the internal folder, once in a game.
    pub(super) fn poll_saves(&mut self) {
        let Stage::Game(game) = &mut self.stage else {
            return;
        };
        if !game.restored_said {
            game.restored_said = true;
            if game.session.save_restored() {
                self.log("saves: the last good copy of the save loads".to_owned());
                self.notice(
                    neptron_ui::snapshot::NoticeKind::Warning,
                    crate::share_saves::RESTORED_NOTICE.to_owned(),
                );
            }
        }
        let Stage::Game(game) = &mut self.stage else {
            return;
        };
        if game.saves_inside_said {
            return;
        }
        let Some(reason) = game
            .session
            .save_stats()
            .and_then(|s| s.saves_inside.clone())
        else {
            return;
        };
        game.saves_inside_said = true;
        self.log(format!("saves: the share failed in the game: {reason}"));
        self.notice(
            neptron_ui::snapshot::NoticeKind::Warning,
            crate::share_saves::INSIDE_NOTICE.to_owned(),
        );
    }

    /// Loads the page on show again when the slots changed since it was
    /// made: a quick menu or a slot page.
    fn follow_states(&mut self) {
        let Stage::Game(game) = &mut self.stage else {
            return;
        };
        let now = game.session.states();
        if game.states_seen.as_ref() == now {
            return;
        }
        game.states_seen = now.cloned();
        let shown = [
            neptron_ui::screens::QUICK_MENU_PAGE,
            SAVE_STATE_PAGE,
            LOAD_STATE_PAGE,
        ]
        .iter()
        .any(|page| self.snap.settings.is_for(*page));
        if shown {
            self.reload_page();
        }
    }
}
