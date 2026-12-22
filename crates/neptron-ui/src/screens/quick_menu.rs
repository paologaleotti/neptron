//! The quick menu over a paused game: the first page of the quick menu,
//! written at the game level, and the prompt that asks where to keep the
//! changes when the player leaves. The pages that open from it note their
//! changes here too.

use core::fmt::Write;

use crate::frame::UiFrame;
use crate::input::UiAction;
use crate::intent::{Intent, Value};
use crate::metrics::Metrics;
use crate::snapshot::{Level, MenuItem, PageId, Scopes, SettingKey, SettingValue, Snapshot};
use crate::text::StackText;
use crate::theme::Theme;
use crate::widgets::{Dialog, DialogContent, DialogEvent, DialogTone};

use super::chrome::{self, Layout};
use super::overlays::{choice_hints, draw_dialog};
use super::page::{Page, PageEvent};
use super::router::Nav;
use super::{KEEP_SCREEN, QUICK_MENU_PAGE, QUIT_GAME, RESUME};

/// The settings changed in one visit of the quick menu that the prompt can
/// move. A further setting stays at the game level.
pub const MAX_CHANGES: usize = 16;

/// The buttons of the prompt, from the narrowest level to the widest. The
/// first has the focus, so a quick press keeps a change for this game only.
const KEEP_BUTTONS: [&str; 3] = ["This game", "System", "All games"];
const KEEP_LEVELS: [Level; 3] = [Level::Game, Level::System, Level::Global];

/// The changes that the prompt names. It counts the others.
const NAMED_CHANGES: usize = 3;
/// The longest name of a change in the prompt, in bytes.
const CHANGE_NAME_BYTES: usize = 24;
/// The question of the prompt with its longest line of changes.
const MESSAGE_BYTES: usize = 256;

/// How the player leaves the quick menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Leave {
    Resume,
    Quit,
}

/// A change at the game level that the prompt can move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Change {
    key: SettingKey,
    value: Value,
    /// The levels the row of the change allows, read when it was made.
    scopes: Scopes,
    /// The change goes to the widest of its levels when the player answers
    /// a wider one.
    keep_widest: bool,
    /// The page in the snapshot when the change was made: the page of the
    /// change, which writes at the game level. Only its rows tell whether
    /// the app took the change back; a global panel holds the same key with
    /// a value that never comes from the game level. The router takes no
    /// more actions in the frame of a change, so the snapshot shows the
    /// change before anything checks it.
    page: Option<PageId>,
    /// The label of the row of the change, for the prompt.
    name: ChangeName,
}

type ChangeName = StackText<CHANGE_NAME_BYTES>;

pub(super) struct QuickMenu {
    page: Page,
    changes: [Option<Change>; MAX_CHANGES],
    prompt: Option<(Dialog, Leave)>,
    /// True after a quit request: the menu waits for the session to end
    /// and takes only back, which gives the menu back if the app did not
    /// stop the game.
    quitting: bool,
}

impl QuickMenu {
    pub(super) fn new(metrics: &Metrics, theme: &Theme) -> Self {
        let content = Layout::of(metrics).content;
        Self {
            page: Page::new(QUICK_MENU_PAGE, Level::Game, content, metrics, theme),
            changes: [None; MAX_CHANGES],
            prompt: None,
            quitting: false,
        }
    }

    /// Lays the menu out again for `metrics`. The cursor, the noted
    /// changes and an open prompt stay.
    pub(super) fn relayout(&mut self, metrics: &Metrics, theme: &Theme) {
        let content = Layout::of(metrics).content;
        self.page.relayout(content, metrics, theme);
    }

    /// Notes a change at the game level, made here or in a screen opened
    /// from here, so the prompt can move it on leaving. A reset removes the
    /// note: the value inherits again and there is nothing to move.
    ///
    /// The scopes come from the row of the change in `snap`: the page that
    /// made the change is in the snapshot of its frame, and the prompt may
    /// open later on a page that does not hold the row. A row that is not
    /// there allows no level, so its change stays at the game level.
    pub(super) fn record(&mut self, intent: &Intent, snap: &Snapshot) {
        match *intent {
            Intent::SetValue {
                key,
                level: Level::Game,
                value,
            } => {
                let row = snap.settings.rows.iter().find(|r| r.key == key);
                let scopes = row.map_or(Scopes::NONE, |r| r.scopes);
                let slot = self
                    .changes
                    .iter()
                    .position(|c| c.is_some_and(|c| c.key == key))
                    .or_else(|| self.changes.iter().position(Option::is_none));
                if let Some(entry) = slot.and_then(|i| self.changes.get_mut(i)) {
                    *entry = Some(Change {
                        key,
                        value,
                        scopes,
                        keep_widest: row.is_some_and(|r| r.keep_widest),
                        page: snap.settings.page,
                        name: change_name(row.map_or("", |r| &r.label)),
                    });
                }
            }
            Intent::ResetValue {
                key,
                level: Level::Game,
            } => {
                for entry in &mut self.changes {
                    if entry.is_some_and(|c| c.key == key) {
                        *entry = None;
                    }
                }
            }
            _ => {}
        }
    }

    pub(super) fn handle(
        &mut self,
        action: UiAction,
        snap: &Snapshot,
        out: &mut Vec<Intent>,
    ) -> Nav {
        if self.quitting {
            if action == UiAction::Back {
                self.quitting = false;
            }
            return Nav::Stay;
        }
        if let Some((dialog, leave)) = &mut self.prompt {
            let leave = *leave;
            return match dialog.handle(action, KEEP_BUTTONS.len()) {
                DialogEvent::Chosen(i) => {
                    let level = KEEP_LEVELS.get(i).copied().unwrap_or(Level::Game);
                    if waits(snap, level) {
                        return Nav::Stay;
                    }
                    self.keep_at(level, snap, out);
                    self.prompt = None;
                    self.leave(leave, out)
                }
                DialogEvent::None | DialogEvent::Moved | DialogEvent::Closed => Nav::Stay,
            };
        }
        match self.page.handle(action, snap) {
            PageEvent::Back | PageEvent::Reserved(RESUME) => self.ask(Leave::Resume, snap, out),
            PageEvent::Reserved(QUIT_GAME) => self.ask(Leave::Quit, snap, out),
            event => self.page.nav(event, out),
        }
    }

    /// Leaves as the Resume row does: the keep prompt first when changes
    /// are noted, else resume.
    pub(super) fn leave_resume(&mut self, snap: &Snapshot, out: &mut Vec<Intent>) -> Nav {
        if self.quitting || self.prompt.is_some() {
            return Nav::Stay;
        }
        self.ask(Leave::Resume, snap, out)
    }

    pub(super) fn request(&self, snap: &Snapshot) -> Option<Intent> {
        self.page.request(snap)
    }

    /// The root of the breadcrumb in a game: the title of the game.
    pub(super) fn label<'a>(&self, snap: &'a Snapshot) -> &'a str {
        snap.session
            .as_ref()
            .map_or("Quick menu", |s| s.title.as_str())
    }

    /// Draws the first page under the breadcrumb `path`.
    pub(super) fn draw(
        &self,
        snap: &Snapshot,
        theme: &Theme,
        metrics: &Metrics,
        path: &[&str],
        frame: &mut UiFrame,
    ) {
        chrome::frame_path(
            frame,
            theme,
            metrics,
            path,
            "Paused",
            self.page.hint(snap),
            "Back: resume",
        );
        self.page.draw(snap, theme, metrics, frame);
        if let Some((dialog, _)) = &self.prompt {
            frame.tree.clear();
            frame.tree.set_screen(KEEP_SCREEN);
            let message = self.message(snap);
            let content = DialogContent {
                title: "Keep the changes?",
                message: message.as_str(),
                buttons: &KEEP_BUTTONS,
                tone: DialogTone::Normal,
            };
            let waiting = KEEP_LEVELS.map(|level| waits(snap, level));
            draw_dialog(dialog, &content, &waiting, theme, metrics, frame);
            choice_hints(frame, theme, metrics);
        }
    }

    /// The question of the prompt, and the names of the changes under it:
    /// `Changed: Strong Punch, 3 Punches.`
    fn message(&self, snap: &Snapshot) -> StackText<MESSAGE_BYTES> {
        let settings = self.changes.iter().flatten().map(|c| c.name);
        let controls = changed_controls(snap).iter().map(|n| change_name(n));
        let names = settings.chain(controls).filter(|n| !n.as_str().is_empty());
        let mut message = StackText::new();
        message.push_cut(QUESTION);
        let count = names.clone().count();
        for (i, name) in names.take(NAMED_CHANGES).enumerate() {
            message.push_cut(if i == 0 { "\nChanged: " } else { ", " });
            message.push_cut(name.as_str());
        }
        if count > NAMED_CHANGES {
            // `StackText` never fails; it drops what does not fit.
            let _ = write!(message, " and {} more", count - NAMED_CHANGES);
        }
        if count > 0 {
            message.push_cut(".");
        }
        message
    }

    fn ask(&mut self, leave: Leave, snap: &Snapshot, out: &mut Vec<Intent>) -> Nav {
        self.forget_taken_back(snap);
        if self.changes.iter().any(Option::is_some) || !changed_controls(snap).is_empty() {
            self.prompt = Some((Dialog::new(), leave));
            return Nav::Stay;
        }
        self.leave(leave, out)
    }

    fn leave(&mut self, leave: Leave, out: &mut Vec<Intent>) -> Nav {
        match leave {
            Leave::Resume => {
                out.push(Intent::Resume);
                Nav::Back
            }
            Leave::Quit => {
                out.push(Intent::QuitGame);
                self.quitting = true;
                Nav::Stay
            }
        }
    }

    /// Forgets the noted changes that the app took back: the guard reverts
    /// a display change that the player did not keep, and the row then
    /// shows the value in effect. Only the page of a change tells: a change
    /// stays noted while the snapshot holds another page.
    pub(super) fn forget_taken_back(&mut self, snap: &Snapshot) {
        let rows = &snap.settings.rows;
        for entry in &mut self.changes {
            let gone = entry.is_some_and(|c| {
                snap.settings.page == c.page
                    && rows
                        .iter()
                        .find(|r| r.key == c.key)
                        .is_some_and(|row| !holds(row, c.value))
            });
            if gone {
                *entry = None;
            }
        }
    }

    /// Moves every noted change from the game level to `level`, when the
    /// row of the change allowed that level. A change whose row did not
    /// goes to its widest level when the row asks for it, and else stays at
    /// the game level, the narrowest one. The game level is where the
    /// changes are, so for it there is nothing to send.
    fn keep_at(&mut self, level: Level, snap: &Snapshot, out: &mut Vec<Intent>) {
        self.forget_taken_back(snap);
        if level != Level::Game && !changed_controls(snap).is_empty() {
            out.push(Intent::KeepControls(level));
        }
        for Change {
            key,
            value,
            scopes,
            keep_widest,
            ..
        } in self.changes.iter_mut().filter_map(Option::take)
        {
            let level = if level == Level::Global && keep_widest && !scopes.global {
                Level::System
            } else {
                level
            };
            if level == Level::Game || !scopes.allows(level) {
                continue;
            }
            out.push(Intent::SetValue { key, level, value });
            out.push(Intent::ResetValue {
                key,
                level: Level::Game,
            });
        }
    }
}

/// The question of the prompt.
const QUESTION: &str =
    "Keep the new settings for this game only, for all games of this system, or for all games?";

fn changed_controls(snap: &Snapshot) -> &[String] {
    snap.session.as_ref().map_or(&[], |s| &s.changed_controls)
}

fn change_name(label: &str) -> ChangeName {
    let mut name = ChangeName::new();
    name.push_cut(label);
    name
}

/// Whether the app still judges a keep at `level`: its button takes no
/// choice yet.
fn waits(snap: &Snapshot, level: Level) -> bool {
    let Some(session) = &snap.session else {
        return false;
    };
    match level {
        Level::System => session.keep_waits.system,
        Level::Global => session.keep_waits.global,
        Level::Game | Level::Default => false,
    }
}

/// Whether `row` shows `value`, set at the game level.
fn holds(row: &MenuItem, value: Value) -> bool {
    let same = match (&row.value, value) {
        (SettingValue::Toggle(on), Value::Toggle(set)) => *on == set,
        (SettingValue::Number { value: now, .. }, Value::Number(set)) => *now == set,
        (SettingValue::Choice { index, .. }, Value::Choice(set)) => *index == set,
        _ => false,
    };
    same && row.source == Level::Game
}
