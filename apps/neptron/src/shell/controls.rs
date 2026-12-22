//! The controls of the running game: the table of each port, from the
//! layout of the settings, the kind of the controller on the port and the
//! buttons of the player, and the Controls page.

use neptron_backend::{AudioSink, Clock, Display, InputSource};
use neptron_input::{ControlTable, PadRoster, SystemLayouts};
use neptron_settings::{CONTROLS_LAYOUT, Level, Value};
use neptron_ui::Value as UiValue;
use neptron_ui::snapshot::{SettingKey, SettingsPage};

use super::{Shell, Stage};
use crate::controls_page::{self, CONTROLS_LABEL, CONTROLS_PAGE, LAYOUT_PORTS, PlayerPad};
use crate::pages;

impl<D: Display, S: AudioSink, I: InputSource + PadRoster, C: Clock + Clone> Shell<D, S, I, C> {
    /// Gives the session the table of each port. It runs when the game
    /// starts, when the layout or a button changes and when a controller
    /// comes, goes or moves, and never in a steady frame.
    pub(super) fn apply_controls(&mut self) {
        for port in 0..LAYOUT_PORTS {
            let table = self.control_table(port);
            if let Stage::Game(game) = &mut self.stage {
                game.session.set_controls(usize::from(port), table);
            }
        }
    }

    /// The table of `port` in the running game: the layout of the kind of
    /// the controller there, and the buttons of the player on top. A port
    /// with no controller keeps every letter: the keyboard of player 1 has
    /// no kind.
    pub(super) fn control_table(&self, port: u8) -> ControlTable {
        if self.roster().get(port).is_none_or(|e| !e.present) {
            return ControlTable::SAME;
        }
        let layout = self.layout_table(port);
        self.config.overrides().resolve(&layout).table()
    }

    /// The layouts of the system and the core of the running game.
    pub(super) fn game_layouts(&self) -> Option<&SystemLayouts> {
        let Stage::Game(game) = &self.stage else {
            return None;
        };
        crate::layouts::find(&self.layouts, &game.reference.system, &game.core)
    }

    /// The Controls page of the running game; an empty page in the game
    /// list.
    pub(super) fn controls_page(&self) -> SettingsPage {
        if !self.in_game() {
            return SettingsPage::new(CONTROLS_PAGE, CONTROLS_LABEL, Vec::new());
        }
        let roster = self.roster();
        let pad = roster.get(0).filter(|e| e.present).map(|e| PlayerPad {
            name: &e.pad.name,
            kind: self.kind_of_pad(&e.pad).0,
        });
        let words = self.game_words(0);
        let mut page =
            controls_page::controls_page(&self.config, self.game_layouts(), pad, words.as_deref());
        page.rows.extend(self.controls_rows());
        page
    }

    /// Stores a pick of the `Layout` row. Returns false for a key of
    /// another row.
    pub(super) fn layout_pick(
        &mut self,
        key: SettingKey,
        level: Level,
        value: UiValue,
        now_ns: u64,
    ) -> bool {
        if pages::entry(&self.config, key).is_none_or(|e| e.key != CONTROLS_LAYOUT) {
            return false;
        }
        // The keep prompt moves the stored choice. The place of an option
        // depends on the kind of the controller, which can change between
        // the pick and the prompt.
        let picked = if self.keep_batch.moves(key, pages::ui_level(level)) {
            self.config.get(Level::Game, CONTROLS_LAYOUT).cloned()
        } else {
            self.picked_layout(value).map(Value::Text)
        };
        if let Some(value) = picked {
            self.change_setting(CONTROLS_LAYOUT, level, Some(value), now_ns);
        }
        true
    }

    fn picked_layout(&self, value: UiValue) -> Option<String> {
        let UiValue::Choice(index) = value else {
            return None;
        };
        let roster = self.roster();
        let entry = roster.get(0).filter(|e| e.present)?;
        let (kind, _) = self.kind_of_pad(&entry.pad);
        controls_page::picked_layout(self.game_layouts()?, kind, index).map(str::to_owned)
    }
}
