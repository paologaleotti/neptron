//! The buttons of the actions of the running game: the change of one, the
//! way back on a row, the resets, and the move of the changes to a wider
//! level by the keep prompt.
//!
//! A change waits for a press of the controller of player 1. The session
//! owns the input source in a game, so the source watches that pad, as for
//! its test: the navigator ignores its device while the prompt shows, and
//! the core is paused. No override reaches the navigator or the hotkeys:
//! the session applies the table on the way to the core only.

use neptron_backend::{AudioSink, Clock, Display, InputSource};
use neptron_input::{
    ControlTable, ControlsLevel, GAMEPAD_DEVICE_BASE, LETTERS, LetterOverrides, LetterPrompt,
    LetterStep, PadKey, PadRoster, Watch, control_of_key,
};
use neptron_settings::{CONTROLS_LAYOUT, Level};
use neptron_types::Control;
use neptron_ui::snapshot::{
    ActionId, MappingId, MappingStage, MenuItem, NoticeKind, PadDrawing, PadMapping, SettingKey,
};

use super::mapping::{MAP_REVIEW_TIMEOUT_NS, raw_buttons, whole_seconds};
use super::{Shell, Stage};
use crate::controls_page::table_of;
use crate::game_controls::{self as controls, ControlsAction};
use crate::outbox::{Job, LettersMove, LettersWrite};
use crate::pad_map_view::RELEASE_NOTE;
use crate::pad_page::{MAPPING_NAME_MAX_CHARS, base_map};
use crate::pages::fit_name;

const NANOS_PER_SECOND: u64 = 1_000_000_000;

/// The port of the controller whose buttons the page shows. Its changes act
/// for every player.
const FIRST_PORT: u8 = 0;

/// The notice of a controller that goes away while its button is awaited.
const GONE_NOTICE: &str = "The controller went away. The button did not change.";

/// The change of the button of an action that runs.
#[derive(Debug)]
pub(super) struct ButtonChoice {
    id: MappingId,
    pad: PadKey,
    /// The letter of the game.
    letter: Control,
    /// The words of the action.
    words: String,
    /// The button of the action before the change, as a line.
    now: String,
    name: String,
    drawing: PadDrawing,
    stage: ChoiceStage,
    /// The seconds and the release note on screen, so a frame that changes
    /// nothing builds no text.
    shown: Option<(u64, bool)>,
}

#[derive(Debug)]
enum ChoiceStage {
    /// The source watches the pad.
    Press(LetterPrompt),
    /// The pressed button does another action already. The pad drives the
    /// menus again.
    Swap { button: Control, deadline_ns: u64 },
}

impl<D: Display, S: AudioSink, I: InputSource + PadRoster, C: Clock + Clone> Shell<D, S, I, C> {
    /// Carries out the action of a row of the Controls page. False for an
    /// action of another row.
    pub(super) fn controls_action(&mut self, id: ActionId, now_ns: u64) -> bool {
        match controls::controls_action(id) {
            Some(ControlsAction::Change(letter)) => {
                if !self.start_button_choice(letter, now_ns) {
                    self.log(format!("no change of the button of {letter:?}"));
                }
            }
            Some(ControlsAction::Reset(level)) => {
                self.clear_overrides(settings_level(level));
                self.answer_action(id);
            }
            None => return false,
        }
        true
    }

    /// The rows of the actions and of the resets for the page of the
    /// running game. With no controller there is no place to show, so only
    /// the resets are there.
    pub(super) fn controls_rows(&self) -> Vec<MenuItem> {
        let Stage::Game(game) = &self.stage else {
            return Vec::new();
        };
        let layers = self.config.overrides();
        let mut rows = Vec::new();
        let roster = self.roster();
        if let Some(entry) = roster.get(FIRST_PORT).filter(|e| e.present) {
            let (kind, _) = self.kind_of_pad(&entry.pad);
            let resolved = layers.resolve(&self.layout_table(FIRST_PORT));
            let actions = controls::actions(self.game_words(FIRST_PORT).as_deref());
            rows = controls::action_rows(&actions, &resolved, kind);
        }
        let folder = &game.reference.system;
        let systems = self.library.catalog().systems();
        let name = systems.iter().find(|s| &s.folder == folder);
        let name = name.map_or(folder.as_str(), |s| s.name.as_str());
        let held = controls::RESET_LEVELS.map(|l| self.config.holds_letters(settings_level(l)));
        rows.extend(controls::reset_rows(held, name, folder));
        rows
    }

    /// The table of the layout of the controller on `port`, with no button
    /// of the player.
    pub(super) fn layout_table(&self, port: u8) -> ControlTable {
        let roster = self.roster();
        let Some(entry) = roster.get(port).filter(|e| e.present) else {
            return ControlTable::SAME;
        };
        let (kind, _) = self.kind_of_pad(&entry.pad);
        table_of(
            self.game_layouts(),
            kind,
            &self.config.text(CONTROLS_LAYOUT),
        )
    }

    /// Opens the prompt for the button of the letter `letter` of the game.
    fn start_button_choice(&mut self, letter: Control, now_ns: u64) -> bool {
        let taken = self.button_choice.is_some() || self.pad_test.is_some();
        if taken || !self.in_game() {
            return false;
        }
        let actions = controls::actions(self.game_words(FIRST_PORT).as_deref());
        let Some((_, words)) = actions.into_iter().find(|(l, _)| *l == letter) else {
            return false;
        };
        let roster = self.roster();
        let Some(entry) = roster.get(FIRST_PORT).filter(|e| e.present) else {
            return false;
        };
        let key = entry.pad.key();
        let (kind, _) = self.kind_of_pad(&entry.pad);
        let facts = self.pad_facts_of(key).unwrap_or_default();
        let map = self.pad_map_of(key).unwrap_or_default();
        let map = base_map(&map, &facts).unwrap_or_else(|| neptron_input::test_bindings(&map));
        let resolved = self
            .config
            .overrides()
            .resolve(&self.layout_table(FIRST_PORT));
        let button = resolved.table().source(letter);
        self.next_mapping = self.next_mapping.wrapping_add(1);
        let choice = ButtonChoice {
            id: MappingId(self.next_mapping),
            pad: key,
            letter,
            now: controls::now_line(&resolved, kind, letter),
            words,
            name: fit_name(&entry.pad.name, MAPPING_NAME_MAX_CHARS),
            drawing: controls::prompt_drawing(kind, &map, raw_buttons(&facts), button),
            stage: ChoiceStage::Press(LetterPrompt::new(now_ns)),
            shown: None,
        };
        if !self.watch_pad(Some(key)) {
            return false;
        }
        self.nav
            .mute(Some(GAMEPAD_DEVICE_BASE + u32::from(FIRST_PORT)));
        self.button_choice = Some(choice);
        true
    }

    /// Follows the change for one frame, after the poll of the source.
    pub(super) fn poll_button_choice(&mut self, now_ns: u64) {
        let (Some(choice), Stage::Game(game)) = (&mut self.button_choice, &self.stage) else {
            return;
        };
        let (left, release) = match &mut choice.stage {
            ChoiceStage::Press(prompt) => match game.session.watched() {
                Watch::Waiting => return,
                Watch::Gone => return self.button_choice_gone(),
                Watch::Pad(pad) => match prompt.update(&pad, now_ns) {
                    LetterStep::Wait {
                        remaining_ns,
                        release,
                    } => (remaining_ns, release),
                    LetterStep::Pressed(button) => return self.button_pressed(button, now_ns),
                    LetterStep::Held => {
                        let letter = choice.letter;
                        self.end_button_choice();
                        self.change_button(letter, None);
                        return;
                    }
                    LetterStep::TimedOut => return self.button_choice_timed_out(),
                },
            },
            ChoiceStage::Swap { deadline_ns, .. } => {
                let left = deadline_ns.saturating_sub(now_ns);
                if game.session.input().pad_map(choice.pad).is_none() {
                    return self.button_choice_gone();
                }
                if left == 0 {
                    return self.button_choice_timed_out();
                }
                (left, false)
            }
        };
        self.show_button_choice(whole_seconds(left), release);
    }

    fn button_choice_gone(&mut self) {
        self.end_button_choice();
        self.notice(NoticeKind::Info, GONE_NOTICE.to_owned());
    }

    fn button_choice_timed_out(&mut self) {
        self.log("the change of a button timed out; nothing changed".to_owned());
        self.end_button_choice();
    }

    /// Takes the pressed button: at once, or after a question when it does
    /// another action that the game names.
    fn button_pressed(&mut self, button: Control, now_ns: u64) {
        let Some(choice) = &mut self.button_choice else {
            return;
        };
        let letter = choice.letter;
        choice.stage = ChoiceStage::Swap {
            button,
            deadline_ns: now_ns.saturating_add(MAP_REVIEW_TIMEOUT_NS),
        };
        choice.shown = None;
        let words = choice.words.clone();
        // The question is a dialog that the pad answers.
        self.release_watch();
        let table = self.control_table(FIRST_PORT);
        let other = table.fed_by(button).filter(|other| *other != letter);
        let actions = controls::actions(self.game_words(FIRST_PORT).as_deref());
        let other = actions.iter().find(|(l, _)| Some(*l) == other);
        let Some((_, other)) = other else {
            self.end_button_choice();
            self.change_button(letter, Some(button));
            return;
        };
        let roster = self.roster();
        let Some(entry) = roster.get(FIRST_PORT) else {
            self.end_button_choice();
            return;
        };
        let (kind, _) = self.kind_of_pad(&entry.pad);
        let (title, message) =
            controls::swap_text(kind, (&words, table.source(letter)), (other, button));
        self.put_choice_view(
            MappingStage::Shared { title, message },
            MAP_REVIEW_TIMEOUT_NS,
        );
    }

    /// The answer `Swap`. False when no change of an action waits for it.
    pub(super) fn swap_buttons(&mut self) -> bool {
        let Some(choice) = &self.button_choice else {
            return false;
        };
        let letter = choice.letter;
        if let ChoiceStage::Swap { button, .. } = choice.stage {
            self.end_button_choice();
            self.change_button(letter, Some(button));
        }
        true
    }

    /// Ends the change with nothing changed. False when none runs.
    pub(super) fn end_button_choice(&mut self) -> bool {
        let Some(choice) = self.button_choice.take() else {
            return false;
        };
        self.snap.pad_mapping = None;
        if matches!(choice.stage, ChoiceStage::Press(_)) {
            self.release_watch();
        }
        true
    }

    /// The pad drives the menus again. What it holds now acts only after
    /// its release.
    fn release_watch(&mut self) {
        self.watch_pad(None);
        self.nav.mute(None);
    }

    fn show_button_choice(&mut self, seconds: u64, release: bool) {
        let Some(choice) = &mut self.button_choice else {
            return;
        };
        if choice.shown == Some((seconds, release)) {
            return;
        }
        choice.shown = Some((seconds, release));
        let left_ns = seconds.saturating_mul(NANOS_PER_SECOND);
        if let ChoiceStage::Swap { .. } = choice.stage {
            if let Some(view) = &mut self.snap.pad_mapping {
                view.remaining_ns = left_ns;
            }
            return;
        }
        let stage = MappingStage::Change {
            prompt: controls::change_prompt(&choice.words),
            now: if release {
                RELEASE_NOTE.to_owned()
            } else {
                choice.now.clone()
            },
        };
        self.put_choice_view(stage, left_ns);
    }

    fn put_choice_view(&mut self, stage: MappingStage, left_ns: u64) {
        let Some(choice) = &self.button_choice else {
            return;
        };
        let mut view = PadMapping::new(choice.id, choice.name.clone(), stage, left_ns);
        view.player = FIRST_PORT + 1;
        view.drawing = choice.drawing;
        self.snap.pad_mapping = Some(view);
    }

    /// Gives the letter `letter` of the game the button `button`, or none,
    /// for this game. It acts at once.
    fn change_button(&mut self, letter: Control, button: Option<Control>) {
        let layout = self.layout_table(FIRST_PORT);
        let new = self.config.overrides().change(&layout, letter, button);
        self.store_overrides(Level::Game, &new);
        self.controls_changed();
    }

    /// The Menu button on the row `key`: its action goes back to what the
    /// wider levels give. False for a row of no action.
    pub(super) fn reset_button(&mut self, key: SettingKey) -> bool {
        let Some(letter) = controls::letter_of_row(key) else {
            return false;
        };
        let layout = self.layout_table(FIRST_PORT);
        if let Some((level, left)) = self.config.overrides().without(&layout, letter) {
            self.store_overrides(settings_level(level), &left);
            self.controls_changed();
        }
        true
    }

    /// Removes every button of `level`.
    fn clear_overrides(&mut self, level: Level) {
        self.config.clear_letters(level);
        self.button_moves.written(controls_level(level), &LETTERS);
        if let Some(target) = self.config.file(level) {
            self.outbox.send(Job::Letters {
                target,
                write: LettersWrite::Clear,
            });
        }
        self.controls_changed();
    }

    /// The answer of the keep prompt: the buttons that changed in this
    /// visit of the quick menu move from the game to `level`.
    pub(super) fn keep_controls(&mut self, level: Level) {
        let wide = match level {
            Level::Game => return,
            Level::System => ControlsLevel::System,
            Level::Global => ControlsLevel::All,
        };
        let layout = self.layout_table(FIRST_PORT);
        let letters = self.changed_letters();
        let before = self.config.overrides();
        let after = before.kept_at(&layout, wide, &letters);
        let wide = self.config.set_overrides(level, after.at(wide));
        let game = self.config.set_overrides(Level::Game, &after.game);
        if let Some((wide_file, game_file)) =
            self.config.file(level).zip(self.config.file(Level::Game))
        {
            let id = self.button_moves.start(layout, before, after);
            self.outbox.send(Job::MoveLetters(Box::new(LettersMove {
                id,
                wide: (wide_file, wide),
                game: (game_file, game),
            })));
        }
        self.controls_changed();
    }

    /// Takes the results of the moves. After a write that failed, the memory
    /// gets back the buttons that the files hold. The player has the notice
    /// of the failed write.
    pub(super) fn poll_button_moves(&mut self) {
        while let Some((id, result)) = self.outbox.move_result() {
            let now = self.config.overrides();
            let Some(back) = self.button_moves.finish(id, result, &now) else {
                continue;
            };
            let layers = back.layers;
            self.config.set_overrides(Level::Global, &layers.all);
            self.config.set_overrides(Level::System, &layers.system);
            self.config.set_overrides(Level::Game, &layers.game);
            if back.write_game
                && let Some(target) = self.config.file(Level::Game)
            {
                let write = LettersWrite::Change(self.config.every_letter(Level::Game));
                self.button_moves.written(ControlsLevel::Game, &LETTERS);
                self.outbox.send(Job::Letters { target, write });
            }
            self.controls_changed();
        }
    }

    fn store_overrides(&mut self, level: Level, new: &LetterOverrides) {
        let changes = self.config.set_overrides(level, new);
        let Some(target) = self.config.file(level).filter(|_| !changes.is_empty()) else {
            return;
        };
        let letters: Vec<Control> = changes
            .iter()
            .filter_map(|(key, _)| control_of_key(key))
            .collect();
        self.button_moves.written(controls_level(level), &letters);
        self.outbox.send(Job::Letters {
            target,
            write: LettersWrite::Change(changes),
        });
    }

    fn controls_changed(&mut self) {
        self.apply_controls();
        self.name_changed_controls();
        self.reload_page();
    }

    /// Follows the visit of the quick menu, once per frame: the buttons at
    /// its start are what the keep prompt compares with.
    pub(super) fn follow_menu_visit(&mut self) {
        let paused = matches!(&self.stage, Stage::Game(game) if game.session.paused());
        if paused == self.visit_overrides.is_some() {
            return;
        }
        self.visit_overrides = paused.then(|| self.config.overrides_at(Level::Game));
        self.name_changed_controls();
    }

    /// The letters of the game with a button of this game that is new in
    /// this visit.
    fn changed_letters(&self) -> Vec<Control> {
        let Some(before) = &self.visit_overrides else {
            return Vec::new();
        };
        let now = self.config.overrides_at(Level::Game);
        let changed = |l: &Control| now.get(*l).is_some() && now.get(*l) != before.get(*l);
        LETTERS.into_iter().filter(changed).collect()
    }

    /// Names the changes for the keep prompt.
    fn name_changed_controls(&mut self) {
        let letters = self.changed_letters();
        let names = if letters.is_empty() {
            Vec::new()
        } else {
            let mut actions = controls::actions(self.game_words(FIRST_PORT).as_deref());
            actions.retain(|(letter, _)| letters.contains(letter));
            actions.into_iter().map(|(_, words)| words).collect()
        };
        if let Some(session) = &mut self.snap.session {
            session.changed_controls = names;
        }
    }
}

fn settings_level(level: ControlsLevel) -> Level {
    match level {
        ControlsLevel::Game => Level::Game,
        ControlsLevel::System => Level::System,
        ControlsLevel::All => Level::Global,
    }
}

fn controls_level(level: Level) -> ControlsLevel {
    match level {
        Level::Game => ControlsLevel::Game,
        Level::System => ControlsLevel::System,
        Level::Global => ControlsLevel::All,
    }
}
