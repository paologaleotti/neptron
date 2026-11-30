//! The picture position screen (OP-123): each press applies at once through
//! the guard, a press that the mode cannot give stops with the limit text,
//! Accept writes the level, Back restores it.

use neptron_backend::{AudioSink, Clock, Display, InputSource};
use neptron_input::PadRoster;
use neptron_settings::Level;
use neptron_types::{MonitorKind, SourceGeometry};
use neptron_ui::snapshot::{PicturePosition, PictureScope};
use neptron_ui::{PictureIntent, PictureStep};
use neptron_video::{PICTURE_STEPS_MAX, PictureAdjust, PictureAxis, press_stops};

use super::{MENU_SOURCE, Shell, Stage};
use crate::outbox::Job;

/// The picture position screen on show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct PictureEdit {
    scope: PictureScope,
    limit: bool,
}

/// The settings level of a screen level.
fn level_of(scope: PictureScope) -> Level {
    match scope {
        PictureScope::Monitor => Level::Global,
        PictureScope::System => Level::System,
        PictureScope::Game => Level::Game,
    }
}

fn axis_of(step: PictureStep) -> PictureAxis {
    match step {
        PictureStep::H => PictureAxis::H,
        PictureStep::V => PictureAxis::V,
        PictureStep::Width => PictureAxis::Width,
    }
}

impl<D: Display, S: AudioSink, I: InputSource + PadRoster, C: Clock + Clone> Shell<D, S, I, C> {
    /// Carries out one intent of the picture position screen.
    pub(super) fn picture_intent(&mut self, intent: PictureIntent, now_ns: u64) {
        match intent {
            PictureIntent::Open(scope) => self.open_picture(scope),
            PictureIntent::Step { axis, delta } => self.picture_step(axis, delta, now_ns),
            PictureIntent::Reset => {
                let Some(edit) = self.picture_edit.as_mut() else {
                    return;
                };
                edit.limit = false;
                let level = level_of(edit.scope);
                self.config
                    .set_picture_preview(Some((level, PictureAdjust::ZERO)));
                self.follow(now_ns);
            }
            PictureIntent::Store => {
                let Some(edit) = self.picture_edit.take() else {
                    return;
                };
                let level = level_of(edit.scope);
                let values = self.config.picture_at(level);
                let changes = self.config.store_picture(level, values);
                if let Some(target) = self.config.picture_file(level) {
                    self.outbox.send(Job::Settings { target, changes });
                }
                self.log(format!(
                    "picture position stored at the {level} level: h {} v {} width {}",
                    values.h, values.v, values.width
                ));
                self.follow(now_ns);
            }
            PictureIntent::Restore => {
                self.picture_edit = None;
                self.config.set_picture_preview(None);
                self.follow(now_ns);
            }
        }
        self.show_picture();
    }

    /// Opens the screen at `scope`. A level of a game needs a game, and a
    /// flat panel has no picture position: the screen then stays empty
    /// until Back.
    fn open_picture(&mut self, scope: PictureScope) {
        let level = level_of(scope);
        if level != Level::Global && self.config.context().is_none() {
            return;
        }
        if self.is_panel() {
            return;
        }
        self.sync_monitor_profile();
        self.config.set_picture_preview(None);
        self.picture_edit = Some(PictureEdit {
            scope,
            limit: false,
        });
    }

    /// One press: the next value of the level, applied when the mode of the
    /// new sum gives it, else the limit text and no change.
    fn picture_step(&mut self, step: PictureStep, delta: i8, now_ns: u64) {
        let Some(edit) = self.picture_edit else {
            return;
        };
        let axis = axis_of(step);
        let level = level_of(edit.scope);
        if axis == PictureAxis::Width && self.is_tv() {
            return;
        }
        let before = self.config.picture_at(level);
        let value = i32::from(before.get(axis)) + i32::from(delta);
        let stops = match i16::try_from(value) {
            Ok(value) if value.unsigned_abs() <= PICTURE_STEPS_MAX.unsigned_abs() => {
                let shown = self.shown_level();
                let before_sum = self.config.picture_up_to(shown);
                self.config
                    .set_picture_preview(Some((level, before.with(axis, value))));
                let stops = self
                    .picture_outcome(shown)
                    .is_none_or(|outcome| press_stops(before_sum, &outcome, axis));
                if stops {
                    self.config.set_picture_preview(Some((level, before)));
                }
                stops
            }
            _ => true,
        };
        if let Some(edit) = self.picture_edit.as_mut() {
            edit.limit = stops;
        }
        if !stops {
            self.follow(now_ns);
        }
    }

    /// The level whose sum the screen shows: the game in a game, the
    /// monitor in the game list.
    fn shown_level(&self) -> Level {
        if self.in_game() {
            Level::Game
        } else {
            Level::Global
        }
    }

    /// What the mode of the settings in memory gives for the picture on
    /// the screen, with no change to the engine.
    fn picture_outcome(&self, shown: Level) -> Option<neptron_video::PictureOutcome> {
        let settings = self.config.policy_up_to(shown).ok()?;
        let source: SourceGeometry = match &self.stage {
            Stage::Game(game) => game.session.source(),
            Stage::List(_) | Stage::Ended => MENU_SOURCE,
        };
        let engine = self.engine_ref()?;
        engine
            .winner_with(&source, &settings)
            .map(|proposal| proposal.picture)
    }

    /// Puts the values of the screen in the snapshot.
    pub(super) fn show_picture(&mut self) {
        let tv = self.is_tv();
        self.snap.picture = self.picture_edit.map(|edit| {
            let values = self.config.picture_at(level_of(edit.scope));
            PicturePosition {
                scope: edit.scope,
                h: values.h,
                v: values.v,
                width: (!tv).then_some(values.width),
                limit: edit.limit,
            }
        });
    }

    fn is_tv(&self) -> bool {
        matches!(
            self.guard.active().monitor.profile().kind,
            MonitorKind::Tv { .. }
        )
    }

    fn is_panel(&self) -> bool {
        matches!(
            self.guard.active().monitor.profile().kind,
            MonitorKind::FlatPanel { .. }
        )
    }
}
