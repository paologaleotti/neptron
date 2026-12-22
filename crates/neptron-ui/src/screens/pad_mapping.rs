//! The screens of the mapping of a controller: its kind, the prompt of
//! each step, the change of one button, and the trial that keeps or
//! cancels the new map.

mod steps;

use core::fmt::Write;

use crate::frame::UiFrame;
use crate::input::UiAction;
use crate::intent::Intent;
use crate::metrics::Metrics;
use crate::snapshot::{DRAW_KINDS, MappingId, MappingStage, PadMapping};
use crate::text::StackText;
use crate::theme::Theme;
use crate::widgets::{Dialog, DialogContent, DialogEvent, DialogTone};

use super::chrome;
use super::overlays::draw_dialog;
use steps::{Prompt, TRIAL_BUTTONS};

const NANOS_PER_SECOND: u64 = 1_000_000_000;
/// The longest line of the prompt screen that the screen composes.
const LINE_BYTES: usize = 64;
/// Height of the progress bar, in pixels: two lines, so an interlaced mode
/// shows it in both fields.
const PROGRESS_H_PX: u32 = 6;

/// The mapping of a controller over every screen. Back from any device
/// cancels it: the pad of the mapping sends no action while it is read, so
/// the player with a pad that half works can always leave from the
/// keyboard or from another pad. The app also ends it when its time runs
/// out.
pub(super) struct PadMappingScreen {
    dialog: Dialog,
    /// The row of the kind picker.
    cursor: usize,
    answered: bool,
    /// The mapping of the last frame and its screen.
    shown: Option<(MappingId, &'static str)>,
}

impl PadMappingScreen {
    pub(super) fn new() -> Self {
        Self {
            dialog: Dialog::new(),
            cursor: 0,
            answered: false,
            shown: None,
        }
    }

    /// Starts again for a new mapping, or for another screen of the
    /// mapping.
    pub(super) fn follow(&mut self, mapping: Option<&PadMapping>) {
        let shown = mapping.map(|m| (m.id, Self::screen_id(m)));
        if shown == self.shown {
            return;
        }
        *self = Self::new();
        self.shown = shown;
        match mapping.map(|m| &m.stage) {
            Some(MappingStage::Trial) => self.dialog = Dialog::on_trial(TRIAL_KEEP),
            Some(MappingStage::Kind { focus, .. }) => {
                self.cursor = DRAW_KINDS.iter().position(|k| k == focus).unwrap_or(0);
            }
            _ => {}
        }
    }

    /// Takes an answer again: called once per frame, before its actions.
    pub(super) fn begin_frame(&mut self) {
        self.answered = false;
    }

    /// One action. After an answer the screen ignores the other actions of
    /// the frame.
    pub(super) fn handle(&mut self, action: UiAction, mapping: &PadMapping, out: &mut Vec<Intent>) {
        if self.answered {
            return;
        }
        let intent = match &mapping.stage {
            MappingStage::Kind { .. } => self.kind_action(action),
            MappingStage::Step { .. } | MappingStage::Change { .. } => None,
            MappingStage::Shared { .. } => match self.dialog.handle(action, SHARED_BUTTONS.len()) {
                DialogEvent::Chosen(SHARED_SWAP) => Some(Intent::SwapPadInput),
                event => cancel_of(event),
            },
            MappingStage::Incomplete { .. } => {
                match self.dialog.handle(action, INCOMPLETE_BUTTONS.len()) {
                    DialogEvent::Chosen(INCOMPLETE_MAP) => Some(Intent::MapMissingControls),
                    event => cancel_of(event),
                }
            }
            MappingStage::Trial => match self.dialog.handle(action, TRIAL_BUTTONS.len()) {
                DialogEvent::Chosen(TRIAL_KEEP) => Some(Intent::KeepPadMapping),
                DialogEvent::Chosen(TRIAL_REDO) => Some(Intent::RedoPadMapping),
                event => cancel_of(event),
            },
        };
        let leaves = action == UiAction::Back && !mapping.stage.is_question();
        let Some(intent) = intent.or(leaves.then_some(Intent::CancelPadMapping)) else {
            return;
        };
        out.push(intent);
        self.answered = true;
    }

    /// Moves the row of the kind picker, or chooses its kind.
    fn kind_action(&mut self, action: UiAction) -> Option<Intent> {
        match action {
            UiAction::Up => self.cursor = self.cursor.saturating_sub(1),
            UiAction::Down => self.cursor = (self.cursor + 1).min(DRAW_KINDS.len() - 1),
            UiAction::Accept => {
                return DRAW_KINDS
                    .get(self.cursor)
                    .copied()
                    .map(Intent::ChoosePadKind);
            }
            _ => {}
        }
        None
    }

    /// The screen id of the tree.
    pub(super) fn screen_id(mapping: &PadMapping) -> &'static str {
        match mapping.stage {
            MappingStage::Kind { .. } => "pad-mapping/kind",
            MappingStage::Step { .. } => "pad-mapping",
            MappingStage::Change { .. } => "pad-mapping/change",
            MappingStage::Shared { .. } => "pad-mapping/shared",
            MappingStage::Trial => "pad-mapping/trial",
            MappingStage::Incomplete { .. } => "pad-mapping/incomplete",
        }
    }

    pub(super) fn draw(
        &self,
        mapping: &PadMapping,
        theme: &Theme,
        metrics: &Metrics,
        frame: &mut UiFrame,
    ) {
        match &mapping.stage {
            MappingStage::Kind { focus, note } => {
                let marked = (*focus, *note);
                steps::draw_kinds(frame, theme, metrics, mapping, self.cursor, marked);
            }
            MappingStage::Step {
                prompt,
                step,
                steps,
                note,
            } => {
                let mut right = StackText::<LINE_BYTES>::new();
                // `StackText` never fails; it drops what does not fit.
                let _ = write!(right, "Step {step} of {steps}");
                let prompt = Prompt {
                    title: "Map buttons",
                    right: right.as_str(),
                    prompt,
                    progress: Some((step.saturating_sub(1), *steps)),
                    note,
                    alert: true,
                    hold: "Hold: skip",
                };
                steps::draw_step(frame, theme, metrics, mapping, &prompt);
            }
            MappingStage::Change { prompt, now } => {
                let mut right = StackText::<LINE_BYTES>::new();
                if mapping.player > 0 {
                    // `StackText` never fails; it drops what does not fit.
                    let _ = write!(right, "Player {}", mapping.player);
                }
                let prompt = Prompt {
                    title: "Change one button",
                    right: right.as_str(),
                    prompt,
                    progress: None,
                    note: now,
                    alert: false,
                    hold: "Hold: none",
                };
                steps::draw_step(frame, theme, metrics, mapping, &prompt);
            }
            MappingStage::Shared { title, message } => {
                let content = DialogContent {
                    title,
                    message,
                    buttons: &SHARED_BUTTONS,
                    tone: DialogTone::Normal,
                };
                self.draw_question(&content, mapping, theme, metrics, frame);
            }
            MappingStage::Incomplete { message } => {
                let content = DialogContent {
                    title: "Layout not complete",
                    message,
                    buttons: &INCOMPLETE_BUTTONS,
                    tone: DialogTone::Warning,
                };
                self.draw_question(&content, mapping, theme, metrics, frame);
            }
            MappingStage::Trial => {
                steps::draw_trial(frame, theme, metrics, mapping, &self.dialog);
            }
        }
    }
}

impl PadMappingScreen {
    /// Draws a question of the mapping over the screen under it.
    fn draw_question(
        &self,
        content: &DialogContent<'_>,
        mapping: &PadMapping,
        theme: &Theme,
        metrics: &Metrics,
        frame: &mut UiFrame,
    ) {
        draw_dialog(&self.dialog, content, &[], theme, metrics, frame);
        let left = steps::old_layout_in(mapping, metrics.form);
        chrome::hints(frame, theme, metrics, "Accept: choose", left.as_str());
    }
}

/// The answers when the new input has a letter already.
const SHARED_BUTTONS: [&str; 2] = ["Cancel", "Swap"];
const SHARED_SWAP: usize = 1;
/// The answers when the new map lacks what the menus need.
const INCOMPLETE_BUTTONS: [&str; 2] = ["Cancel", "Map them"];
const INCOMPLETE_MAP: usize = 1;
/// The places of the answers in [`TRIAL_BUTTONS`].
const TRIAL_REDO: usize = 1;
const TRIAL_KEEP: usize = 2;

/// The first button of every question of the mapping changes nothing.
fn cancel_of(event: DialogEvent) -> Option<Intent> {
    matches!(event, DialogEvent::Chosen(_)).then_some(Intent::CancelPadMapping)
}
