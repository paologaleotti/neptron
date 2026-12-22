//! The options of one choice row, each with its detail, before one
//! applies. An option the player cannot choose is dim, with its reason.
//! The help line shows the help of the focused option, or its detail. An
//! option with a confirm question asks it before it applies, in the dialog
//! of an action row that asks one.

use core::fmt::Write;

use crate::frame::UiFrame;
use crate::geom::Rect;
use crate::input::UiAction;
use crate::intent::{Intent, Value};
use crate::metrics::Metrics;
use crate::snapshot::{
    ChoiceOption, Confirmation, IN_WORK, Level, MenuItem, NoticeId, PageId, SettingKey,
    SettingValue, Snapshot,
};
use crate::text::StackText;
use crate::theme::Theme;
use crate::tree::{RowKind, TreeRow, WidgetKind};
use crate::widgets::{
    Dialog, DialogContent, DialogEvent, DialogTone, LabelRule, List, ListEvent, ListItem,
};

use super::chrome::{self, Layout};
use super::layout_choice;
use super::overlays::{choice_hints, draw_dialog};
use super::page::{CONFIRM_ACTION_SCREEN, Crumb, GO, WORKING_SCREEN};
use super::router::Nav;

/// The row text of an option the player cannot choose when its reason does
/// not fit half the row; the help line shows the reason in full.
const NOT_AVAILABLE: &str = "Not available";

/// The longest help text, in bytes: more than the lines of the largest
/// help box hold.
const HELP_BYTES: usize = 256;
/// Space between the boxes, in pixels.
const GAP_PX: u32 = 4;
/// Width of the column that marks the option in use, in pixels.
const MARK_COLUMN_PX: u32 = 8;
/// Size of the mark of the option in use, in pixels.
const MARK_PX: u32 = 4;

pub(super) struct Options {
    label: Crumb,
    page: PageId,
    key: SettingKey,
    level: Level,
    list: List,
    list_box: Rect,
    help_box: Rect,
    help: Rect,
    /// The area of the drawing of the focused option, under the rows in
    /// their box, for the options of a layout. It takes the place of the
    /// help box.
    picture: Option<Rect>,
    /// True once the cursor was put on the option in use.
    placed: bool,
    /// The confirm question of an option while it shows.
    asking: Option<Asking>,
}

/// An open confirm question: the dialog, and the option it applies.
struct Asking {
    dialog: Dialog,
    option: usize,
    /// The option was sent: the box with the text of what happens shows in
    /// place of the question.
    sent: bool,
    /// The notices on show when the option was sent. A new notice is the
    /// answer of a change that failed, and the box closes: the run goes on.
    notices: Vec<NoticeId>,
}

impl Options {
    /// The options of the row `key` of `page`, whose label is `label`,
    /// written at `level`.
    pub(super) fn new(
        page: PageId,
        key: SettingKey,
        level: Level,
        label: Crumb,
        metrics: &Metrics,
        theme: &Theme,
    ) -> Self {
        let content = Layout::of(metrics).content;
        let (help_box, help) = chrome::rows_box_bottom(content, theme, metrics.help_lines);
        let above = Rect::new(
            content.x,
            content.y,
            content.w,
            content.h.saturating_sub(help_box.h + GAP_PX),
        );
        let (list_box, rows) = chrome::rows_box(above, theme, chrome::box_rows(above, theme));
        let list = Rect::new(
            chrome::offset(rows.x, MARK_COLUMN_PX),
            rows.y,
            rows.w.saturating_sub(MARK_COLUMN_PX),
            rows.h,
        );
        Self {
            label,
            page,
            key,
            level,
            list: List::new(list, theme.row_height_px()).with_labels(LabelRule::Wrap),
            list_box,
            help_box,
            help,
            picture: None,
            placed: false,
            asking: None,
        }
    }

    /// Lays the screen out again for `metrics`, with the cursor kept.
    pub(super) fn relayout(&mut self, metrics: &Metrics, theme: &Theme) {
        let fresh = Self::new(self.page, self.key, self.level, self.label, metrics, theme);
        self.list.set_rect(fresh.list.rect());
        self.list_box = fresh.list_box;
        self.help_box = fresh.help_box;
        self.help = fresh.help;
    }

    /// Puts the cursor on the option in use the first time the snapshot
    /// holds the row. Closes the confirm question when its option is gone,
    /// disabled, in use or has no question in `snap`, so an option that
    /// comes back later does not show an old question.
    pub(super) fn sync(&mut self, snap: &Snapshot, metrics: &Metrics, theme: &Theme) {
        if let Some((_, _, options)) = self.choice(snap)
            && options.iter().any(|o| o.layout.is_some())
        {
            let content = Layout::of(metrics).content;
            let row_w = self.list.rect().w;
            let lines = self.list.lines(theme, options.len(), |i| {
                option_row(options.get(i), row_w, theme)
            });
            let places = layout_choice::places(content, options, lines, theme);
            let rows = places.rows;
            let mark = MARK_COLUMN_PX;
            self.list.set_rect(Rect::new(
                chrome::offset(rows.x, mark),
                rows.y,
                rows.w.saturating_sub(mark),
                rows.h,
            ));
            self.list_box = places.outer;
            self.picture = Some(places.picture);
        }
        let choice = self.choice(snap);
        if self.asking.as_ref().is_some_and(|a| {
            choice
                .and_then(|(_, index, options)| asked(options, index, a.option))
                .is_none()
                || (a.sent && snap.notices.iter().any(|n| !a.notices.contains(&n.id)))
        }) {
            self.asking = None;
        }
        if let Some((_, index, options)) = choice {
            let cursor = if self.placed {
                self.list.cursor()
            } else {
                index
            };
            self.list.select(cursor, options.len());
            self.placed = true;
        }
    }

    pub(super) fn handle(
        &mut self,
        action: UiAction,
        snap: &Snapshot,
        out: &mut Vec<Intent>,
    ) -> Nav {
        if self.asking.is_some() {
            return self.answer(action, snap, out);
        }
        if action == UiAction::Back {
            return Nav::Back;
        }
        let Some((item, index, options)) = self.choice(snap) else {
            return Nav::Stay;
        };
        let ListEvent::Activated(i) = self.list.handle(action, options.len()) else {
            return Nav::Stay;
        };
        if !options.get(i).is_some_and(ChoiceOption::is_enabled) {
            return Nav::Stay;
        }
        if (i != index || item.waiting.is_some()) && item.scopes.allows(self.level) {
            if asked(options, index, i).is_some() {
                self.asking = Some(Asking {
                    dialog: Dialog::new(),
                    option: i,
                    sent: false,
                    notices: Vec::new(),
                });
                return Nav::Stay;
            }
            out.push(self.set(i));
        }
        Nav::Back
    }

    /// Applies one action to the open confirm question. Only the second
    /// button sends the option; the box after it takes only back, which
    /// closes it, so a run that does not end leaves no box the player
    /// cannot close. An option that is gone, disabled, in use or has no
    /// question any more closes the question and sends nothing.
    fn answer(&mut self, action: UiAction, snap: &Snapshot, out: &mut Vec<Intent>) -> Nav {
        let choice = self.choice(snap);
        let Some(asking) = &mut self.asking else {
            return Nav::Stay;
        };
        let option = asking.option;
        let open = choice.and_then(|(_, index, options)| asked(options, index, option));
        let closed = asking.sent && asking.dialog.handle(action, 0) == DialogEvent::Closed;
        if open.is_none() || closed {
            self.asking = None;
            return Nav::Stay;
        }
        if asking.sent {
            return Nav::Stay;
        }
        match asking.dialog.handle(action, GO + 1) {
            DialogEvent::Chosen(GO) => {
                asking.sent = true;
                asking.notices = snap.notices.iter().map(|n| n.id).collect();
                out.push(self.set(option));
                Nav::Stay
            }
            DialogEvent::Chosen(_) => {
                self.asking = None;
                Nav::Stay
            }
            DialogEvent::None | DialogEvent::Moved | DialogEvent::Closed => Nav::Stay,
        }
    }

    /// The change of the row to option `i`.
    fn set(&self, i: usize) -> Intent {
        Intent::SetValue {
            key: self.key,
            level: self.level,
            value: Value::Choice(i),
        }
    }

    /// The part of this screen in the breadcrumb: the label of the row
    /// that opened it.
    pub(super) fn label(&self) -> &str {
        self.label.as_str()
    }

    pub(super) fn request(&self, snap: &Snapshot) -> Option<Intent> {
        (!snap.settings.is_for(self.page)).then_some(Intent::LoadSettings { page: self.page })
    }

    /// Draws the list under the breadcrumb `path`.
    pub(super) fn draw(
        &self,
        snap: &Snapshot,
        theme: &Theme,
        metrics: &Metrics,
        path: &[&str],
        frame: &mut UiFrame,
    ) {
        let choice = self.choice(snap);
        chrome::frame_path(
            frame,
            theme,
            metrics,
            path,
            "",
            "Accept: use",
            "Back: cancel",
        );
        chrome::boxed(frame, theme, self.list_box);
        if self.picture.is_none() {
            chrome::boxed(frame, theme, self.help_box);
        }
        let Some((_, index, options)) = choice else {
            return;
        };
        let row_w = self.list.rect().w;
        self.list.draw(frame, theme, options.len(), |i| {
            option_row(options.get(i), row_w, theme)
        });
        self.draw_mark(frame, theme, index, options);
        match self.picture {
            Some(area) => {
                let focused = options.get(self.list.cursor());
                let layout = focused.and_then(|o| o.layout.as_deref());
                layout_choice::draw(frame, theme, area, layout);
            }
            None => self.draw_help(frame, theme, options),
        }
        if let Some(asking) = &self.asking {
            draw_question(asking, index, options, theme, metrics, frame);
        }
    }

    /// The help line of the focused option.
    fn draw_help(&self, frame: &mut UiFrame, theme: &Theme, options: &[ChoiceOption]) {
        let Some(option) = options.get(self.list.cursor()) else {
            return;
        };
        let help = chrome::padded(self.help, theme);
        match &option.unavailable {
            // An option whose answer is in work is not refused: the help
            // line says only that the answer is not there yet.
            Some(reason) if reason == IN_WORK => {
                chrome::paragraph(frame, theme, help, theme.colors.text_dim, IN_WORK);
            }
            Some(reason) => {
                let mut text = StackText::<HELP_BYTES>::new();
                // `StackText` never fails; it drops what does not fit.
                let _ = write!(text, "Not available. {reason}.");
                chrome::paragraph(frame, theme, help, theme.colors.text, text.as_str());
            }
            None if option.help.is_empty() => {
                chrome::paragraph(frame, theme, help, theme.colors.accent, &option.detail);
            }
            None => {
                chrome::paragraph(frame, theme, help, theme.colors.accent, &option.help);
            }
        }
    }

    fn draw_mark(
        &self,
        frame: &mut UiFrame,
        theme: &Theme,
        index: usize,
        options: &[ChoiceOption],
    ) {
        let Some(option) = options.get(index) else {
            return;
        };
        let Some(slot) = index.checked_sub(self.list.top()) else {
            return;
        };
        // The rows of the list are the only list rows of the screen, from
        // the top of its window, and a row can have two lines.
        let Some(at) = frame
            .tree
            .rows()
            .filter(|r| r.widget == WidgetKind::List)
            .nth(slot)
            .map(|r| r.rect.y)
        else {
            return;
        };
        let row = theme.row_height_px();
        let y = chrome::offset(at, (row - MARK_PX) / 2);
        let x = self
            .list
            .rect()
            .x
            .saturating_sub(((MARK_COLUMN_PX + MARK_PX) / 2) as i32);
        let mark = Rect::new(x, y, MARK_PX, MARK_PX);
        frame.scene.rect(mark, theme.colors.accent);
        frame.tree.push(TreeRow {
            widget: WidgetKind::Label,
            kind: None,
            label: "In use",
            value: Some(&option.label),
            source: None,
            rect: mark,
            focused: false,
            clipped: false,
        });
    }

    fn choice<'a>(&self, snap: &'a Snapshot) -> Option<(&'a MenuItem, usize, &'a [ChoiceOption])> {
        if !snap.settings.is_for(self.page) {
            return None;
        }
        let item = snap.settings.rows.iter().find(|r| r.key == self.key)?;
        match &item.value {
            SettingValue::Choice { index, options } => Some((item, *index, options)),
            _ => None,
        }
    }
}

/// The row of `option` in a list `row_w` pixels wide.
fn option_row<'a>(option: Option<&'a ChoiceOption>, row_w: u32, theme: &Theme) -> ListItem<'a> {
    // A row gives at most half its width to the detail, so the label never
    // clips; a reason too long for that half shows in full in the help line
    // only.
    let half = row_w.saturating_sub(2 * theme.padding_px()) / 2;
    let detail = option.map(|o| match o.unavailable.as_deref() {
        Some(reason) if crate::font::text_width(reason) > half => NOT_AVAILABLE,
        Some(reason) => reason,
        None => o.detail.as_str(),
    });
    ListItem {
        accent_detail: true,
        label: option.map_or("", |o| o.label.as_str()),
        detail: detail.filter(|d| !d.is_empty()),
        enabled: option.is_some_and(ChoiceOption::is_enabled),
        kind: RowKind::Action,
        icon: None,
    }
}

/// The confirm question of option `i` of `options`, whose option in use is
/// `index`: `None` when the option is gone, disabled, in use or asks
/// nothing.
fn asked(options: &[ChoiceOption], index: usize, i: usize) -> Option<&Confirmation> {
    options
        .get(i)
        .filter(|o| i != index && o.is_enabled())
        .and_then(|o| o.confirm.as_ref())
}

/// The open confirm question over the option list: the question with
/// `Cancel` and the label of the option, or the box with the text of what
/// happens once the option was sent.
fn draw_question(
    asking: &Asking,
    index: usize,
    options: &[ChoiceOption],
    theme: &Theme,
    metrics: &Metrics,
    frame: &mut UiFrame,
) {
    let Some((option, confirmation)) =
        options
            .get(asking.option)
            .zip(asked(options, index, asking.option))
    else {
        return;
    };
    frame.tree.clear();
    if asking.sent {
        frame.tree.set_screen(WORKING_SCREEN);
        let content = DialogContent {
            title: &option.label,
            message: &confirmation.working,
            buttons: &[],
            tone: DialogTone::Normal,
        };
        draw_dialog(&asking.dialog, &content, &[], theme, metrics, frame);
        chrome::hints(frame, theme, metrics, "", "");
        return;
    }
    frame.tree.set_screen(CONFIRM_ACTION_SCREEN);
    let content = DialogContent {
        title: &confirmation.question,
        message: &confirmation.message,
        // A button has room for the short value of a long option only.
        buttons: &["Cancel", option.short.as_deref().unwrap_or(&option.label)],
        tone: DialogTone::Normal,
    };
    draw_dialog(&asking.dialog, &content, &[], theme, metrics, frame);
    choice_hints(frame, theme, metrics);
}
