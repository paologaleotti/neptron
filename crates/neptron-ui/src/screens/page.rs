//! A settings page of the app in a framed box: the rows of the display
//! panel, of the quick menu and of every other page.

use crate::font;
use crate::frame::UiFrame;
use crate::geom::Rect;
use crate::input::UiAction;
use crate::intent::Intent;
use crate::metrics::{Metrics, RowShape};
use crate::snapshot::{
    ActionId, Confirmation, Level, MenuItem, PageHead, PageId, ROW_PICTURE_MAX_PX, RowPicture,
    SettingKey, SettingValue, Snapshot,
};
use crate::text::{self, Align, StackText};
use crate::theme::Theme;
use crate::tree::{TreeRow, WidgetKind};
use crate::widgets::{Dialog, DialogContent, DialogEvent, DialogTone, SettingsEvent, SettingsList};

use super::RESERVED_ID_MIN;
use super::chrome;
use super::overlays::{choice_hints, draw_dialog};
use super::pad_page;
use super::router::{Nav, Target};

/// The longest part of a breadcrumb that a screen keeps, in bytes. A row
/// label is shorter: the label column holds 19 characters.
const CRUMB_BYTES: usize = 64;

/// The label of the row that opened a screen: its part of the breadcrumb.
/// It lives on the stack, so opening a screen allocates nothing for it.
pub(super) type Crumb = StackText<CRUMB_BYTES>;

/// `text` as a [`Crumb`]. A longer text is cut at a character boundary and
/// ends with an ellipsis.
pub(super) fn crumb(text: &str) -> Crumb {
    let mut crumb = Crumb::new();
    crumb.push_cut(text);
    crumb
}

/// The screen id of the confirm question of an action row in the tree.
pub(super) const CONFIRM_ACTION_SCREEN: &str = "confirm-action";
/// The screen id of the box after the confirm.
pub(super) const WORKING_SCREEN: &str = "confirm-action/working";

/// The lines of the help box of a page whose rows have a help line.
const HELP_LINES: u32 = 2;
/// The frame of the picture of a row in the help box: the largest
/// picture, 4:3, in pixels.
const PICTURE_W_PX: u32 = ROW_PICTURE_MAX_PX;
const PICTURE_H_PX: u32 = ROW_PICTURE_MAX_PX * 3 / 4;
/// Space between the box of the rows and the help box, in pixels.
const HELP_GAP_PX: u32 = 4;
/// Space between the head line of a page and its first row, in pixels.
const HEAD_BOTTOM_PX: u32 = 4;

/// The button that sends the action: the label of the row.
pub(super) const GO: usize = 1;

/// What one action did to a [`Page`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PageEvent {
    Stay,
    Back,
    /// A change or an action of the app.
    Intent(Intent),
    /// The player wants to see the options of this choice row.
    Pick(SettingKey, Crumb),
    /// A menu action that the UI carries out itself.
    Reserved(ActionId),
    /// The player wants to see this page, from the row with this label, at
    /// the level that the row names, or else at the level of this page.
    Open(PageId, Crumb, Option<Level>),
}

pub(super) struct Page {
    id: PageId,
    level: Level,
    shape: RowShape,
    list: SettingsList,
    list_box: Rect,
    /// The area of the page: the box of the rows, and the help box under
    /// it when the rows have help.
    area: Rect,
    /// The help box and the rectangle of its lines, while a row of the
    /// page has a help line or a picture and the page is not bare.
    help: Option<(Rect, Rect)>,
    /// A row of the page has a help line or a picture.
    asks_help: bool,
    /// The page sits under the video block: it shows no help box, so the
    /// rows keep the room.
    bare: bool,
    /// A row of the page has a picture: the help box holds the picture of
    /// the focused row at its left.
    pictured: bool,
    /// The height of the head of the page, in the box above the rows; 0
    /// for a page with no head.
    head_px: u32,
    /// The confirm question of an action row while it shows.
    asking: Option<Asking>,
}

/// An open confirm question: the dialog, and the action of its row.
struct Asking {
    dialog: Dialog,
    action: ActionId,
    /// The action was sent: the box with the label of the row and the
    /// text of what happens shows in place of the question, until the app
    /// answers. The row can change or lose its question while the action
    /// works, so the box keeps its own copy of the texts.
    sent: Option<Working>,
}

/// The texts of the box after the confirm.
struct Working {
    title: String,
    text: String,
}

impl Page {
    /// The page `id` in a box at the top of `area`, writing at `level`,
    /// with the rows of the shape of `metrics`.
    pub(super) fn new(
        id: PageId,
        level: Level,
        area: Rect,
        metrics: &Metrics,
        theme: &Theme,
    ) -> Self {
        let (list_box, list, _) = layout(area, theme, false, false);
        let shape = metrics.settings_row;
        Self {
            id,
            level,
            shape,
            list: SettingsList::new(list, theme.row_height_px())
                .with_pickers()
                .with_shape(shape),
            list_box,
            area,
            help: None,
            asks_help: false,
            bare: false,
            pictured: false,
            head_px: 0,
            asking: None,
        }
    }

    /// Moves the page into a box at the top of `area` and keeps the cursor.
    /// A `bare` page shows no help box: it sits under the video block.
    pub(super) fn place(&mut self, area: Rect, bare: bool, theme: &Theme) {
        self.bare = bare;
        let (list_box, list, help) = layout(area, theme, self.asks_help && !bare, self.pictured);
        let cursor = self.list.cursor();
        self.list = SettingsList::new(list, theme.row_height_px())
            .with_pickers()
            .with_shape(self.shape);
        // The rows may not be loaded now; the next action clamps the cursor
        // to the rows it sees, as without a move.
        self.list.select(cursor, usize::MAX);
        self.list_box = list_box;
        self.area = area;
        self.help = help;
    }

    /// Lays the page out again in a box at the top of `area`, with the
    /// rows of the shape of `metrics` and with no video block above it.
    /// The cursor and the first visible row stay.
    pub(super) fn relayout(&mut self, area: Rect, metrics: &Metrics, theme: &Theme) {
        self.shape = metrics.settings_row;
        self.area = area;
        self.bare = false;
        self.lay_out(theme, self.asks_help, self.pictured);
    }

    /// Lays the rows out in the area of the page, with the help box under
    /// them when `helped`, tall enough for a picture when `pictured`. The
    /// cursor and the first visible row stay.
    fn lay_out(&mut self, theme: &Theme, helped: bool, pictured: bool) {
        self.asks_help = helped;
        self.pictured = pictured;
        let (list_box, list, help) = layout(self.area, theme, helped && !self.bare, pictured);
        let list = Rect::new(
            list.x,
            chrome::offset(list.y, self.head_px),
            list.w,
            list.h.saturating_sub(self.head_px),
        );
        self.list.relayout(list, self.shape);
        self.list_box = list_box;
        self.help = help;
    }

    pub(super) fn id(&self) -> PageId {
        self.id
    }

    /// Puts the cursor on row `index` of `len` rows, in view.
    pub(super) fn select(&mut self, index: usize, len: usize) {
        self.list.select(index, len);
    }

    /// The rows of the page, or none while the snapshot holds a different
    /// page.
    pub(super) fn rows<'a>(&self, snap: &'a Snapshot) -> &'a [MenuItem] {
        if snap.settings.is_for(self.id) {
            &snap.settings.rows
        } else {
            &[]
        }
    }

    fn head<'a>(&self, snap: &'a Snapshot) -> Option<&'a PageHead> {
        let page = Some(&snap.settings).filter(|page| page.is_for(self.id))?;
        page.head.as_ref()
    }

    /// The footer hint of the focused row: what accept or the arrows do
    /// there. Empty for a disabled row and while the rows are not loaded.
    pub(super) fn hint(&self, snap: &Snapshot) -> &'static str {
        self.list.hint(self.rows(snap))
    }

    /// Applies one action. While the snapshot holds a different page the
    /// page takes only back: any other action would clamp the cursor to no
    /// rows and lose the row the player came back to.
    pub(super) fn handle(&mut self, action: UiAction, snap: &Snapshot) -> PageEvent {
        let rows = self.rows(snap);
        if self.asking.is_some() {
            return self.answer(action, rows);
        }
        if rows.is_empty() && action != UiAction::Back {
            return PageEvent::Stay;
        }
        match self.list.handle(action, rows, self.level) {
            SettingsEvent::Back => PageEvent::Back,
            SettingsEvent::Intent(Intent::Action(id)) if id.0 >= RESERVED_ID_MIN => {
                PageEvent::Reserved(id)
            }
            SettingsEvent::Intent(Intent::Action(id)) if asked_row(rows, id).is_some() => {
                self.asking = Some(Asking {
                    dialog: Dialog::new(),
                    action: id,
                    sent: None,
                });
                PageEvent::Stay
            }
            SettingsEvent::Intent(intent) => PageEvent::Intent(intent),
            SettingsEvent::Pick(i) => rows.get(i).map_or(PageEvent::Stay, |row| {
                PageEvent::Pick(row.key, crumb(&row.label))
            }),
            SettingsEvent::Open(i) => match rows.get(i) {
                Some(row) => match row.value {
                    SettingValue::Page(page) | SettingValue::Link { page, .. } => {
                        PageEvent::Open(page, crumb(&row.label), row.opens_at)
                    }
                    _ => PageEvent::Stay,
                },
                None => PageEvent::Stay,
            },
            SettingsEvent::None | SettingsEvent::Moved => PageEvent::Stay,
        }
    }

    /// Where `event` takes the player: back, a change of the app in `out`,
    /// the options of a row or a page at the level of this page. A
    /// reserved action is for the screen to carry out, and stays here.
    pub(super) fn nav(&self, event: PageEvent, out: &mut Vec<Intent>) -> Nav {
        match event {
            PageEvent::Back => Nav::Back,
            PageEvent::Intent(intent) => {
                out.push(intent);
                Nav::Stay
            }
            PageEvent::Pick(key, label) => Nav::Open(Target::Options {
                page: self.id,
                key,
                level: self.level,
                label,
            }),
            PageEvent::Open(page, label, opens_at) => Nav::Open(Target::Page {
                page,
                level: opens_at.unwrap_or(self.level),
                label,
            }),
            PageEvent::Reserved(_) | PageEvent::Stay => Nav::Stay,
        }
    }

    /// The request for the rows of the page, or `None` when the snapshot
    /// holds them.
    pub(super) fn request(&self, snap: &Snapshot) -> Option<Intent> {
        (!snap.settings.is_for(self.id)).then_some(Intent::LoadSettings { page: self.id })
    }

    pub(super) fn draw(
        &self,
        snap: &Snapshot,
        theme: &Theme,
        metrics: &Metrics,
        frame: &mut UiFrame,
    ) {
        let rows = self.rows(snap);
        chrome::boxed(frame, theme, self.list_box);
        let head = pad_page::of(snap, self.id);
        if let Some(head) = head {
            pad_page::draw_head(frame, theme, metrics, self.list_box, head);
        } else if let Some(head) = self.head(snap) {
            draw_head(frame, theme, self.list_box, head);
        }
        self.list
            .draw_live(frame, theme, rows, head.map(|h| &h.drawing));
        if let Some((help_box, help)) = self.help {
            chrome::boxed(frame, theme, help_box);
            let focused = rows.get(self.list.cursor());
            let text = focused.map_or("", |r| r.help.as_str());
            let mut help = chrome::padded(help, theme);
            if self.pictured {
                let picture = focused.and_then(|r| r.picture.as_ref());
                help = draw_picture(frame, theme, help, picture);
            }
            chrome::paragraph(frame, theme, help, theme.colors.text, text);
        }
        let Some(asking) = &self.asking else {
            return;
        };
        if let Some(working) = &asking.sent {
            frame.tree.clear();
            frame.tree.set_screen(WORKING_SCREEN);
            let content = DialogContent {
                title: &working.title,
                message: &working.text,
                buttons: &[],
                tone: DialogTone::Normal,
            };
            draw_dialog(&asking.dialog, &content, &[], theme, metrics, frame);
            chrome::hints(frame, theme, metrics, "", "");
            return;
        }
        let Some((row, confirmation)) = asked_row(rows, asking.action) else {
            return;
        };
        frame.tree.clear();
        frame.tree.set_screen(CONFIRM_ACTION_SCREEN);
        let content = DialogContent {
            title: &confirmation.question,
            message: &confirmation.message,
            buttons: &["Cancel", confirmation.go.as_deref().unwrap_or(&row.label)],
            tone: DialogTone::Normal,
        };
        draw_dialog(&asking.dialog, &content, &[], theme, metrics, frame);
        choice_hints(frame, theme, metrics);
    }

    /// Shows the help box while a row of the page in `snap` has a help
    /// line. Closes the confirm question when its row is gone, disabled or
    /// has no question in `snap`, so a row that comes back later does not
    /// show an old question. Closes the box after the confirm when
    /// `answers` holds its action.
    pub(super) fn follow(&mut self, snap: &Snapshot, answers: &[ActionId], theme: &Theme) {
        let rows = self.rows(snap);
        let pictured = rows.iter().any(|r| r.picture.is_some());
        let helped = pictured || rows.iter().any(|r| !r.help.is_empty());
        let head_px = match (pad_page::of(snap, self.id), self.head(snap)) {
            (Some(pad), _) => pad_page::head_height(pad, self.list_box, theme),
            (None, Some(_)) => theme.row_height_px() + HEAD_BOTTOM_PX,
            (None, None) => 0,
        };
        if helped != self.asks_help || pictured != self.pictured || head_px != self.head_px {
            self.head_px = head_px;
            self.lay_out(theme, helped, pictured);
        }
        let closes = self.asking.as_ref().is_some_and(|a| match a.sent {
            Some(_) => answers.contains(&a.action),
            None => asked_row(rows, a.action).is_none(),
        });
        if closes {
            self.asking = None;
        }
    }

    /// Applies one action to the open confirm question. Only the second
    /// button sends the action; the box after it takes only back, which
    /// closes it, so a run that does not end leaves no box the player
    /// cannot close. A row that is gone, disabled or has no question any
    /// more closes the question and sends nothing.
    fn answer(&mut self, action: UiAction, rows: &[MenuItem]) -> PageEvent {
        let Some(asking) = &mut self.asking else {
            return PageEvent::Stay;
        };
        if asking.sent.is_some() {
            if asking.dialog.handle(action, 0) == DialogEvent::Closed {
                self.asking = None;
            }
            return PageEvent::Stay;
        }
        let id = asking.action;
        let Some((row, confirmation)) = asked_row(rows, id) else {
            self.asking = None;
            return PageEvent::Stay;
        };
        match asking.dialog.handle(action, GO + 1) {
            DialogEvent::Chosen(GO) => {
                asking.sent = Some(Working {
                    title: row.label.clone(),
                    text: confirmation.working.clone(),
                });
                PageEvent::Intent(Intent::Action(id))
            }
            DialogEvent::Chosen(_) => {
                self.asking = None;
                PageEvent::Stay
            }
            DialogEvent::None | DialogEvent::Moved | DialogEvent::Closed => PageEvent::Stay,
        }
    }
}

/// The width in pixels and the lines of the text of the help box of a page
/// in the content area of `metrics`, with no picture.
#[cfg(test)]
pub(super) fn help_room(metrics: &Metrics, theme: &Theme) -> (u32, usize) {
    let area = chrome::Layout::of(metrics).content;
    let help = help_layout(area, theme).3;
    (chrome::padded(help, theme).w, HELP_LINES as usize)
}

/// The box of the rows of `area` and its rows, then the help box at the
/// bottom of `area` and its lines, with no picture.
pub(super) fn help_layout(area: Rect, theme: &Theme) -> (Rect, Rect, Rect, Rect) {
    let (list_box, list, help) = layout(area, theme, true, false);
    let (help_box, help) = help.unwrap_or_default();
    (list_box, list, help_box, help)
}

/// The box of the rows at the top of `area`, the rectangle of the rows in
/// it, and, when `helped`, the help box of [`HELP_LINES`] lines at the
/// bottom of `area` with the rectangle of its lines. With `pictured` the
/// help box has the lines that a picture needs, if that is more.
fn layout(
    area: Rect,
    theme: &Theme,
    helped: bool,
    pictured: bool,
) -> (Rect, Rect, Option<(Rect, Rect)>) {
    if !helped {
        let (list_box, list) = chrome::rows_box(area, theme, chrome::box_rows(area, theme));
        return (list_box, list, None);
    }
    let lines = if pictured {
        HELP_LINES.max((PICTURE_H_PX + 2).div_ceil(theme.row_height_px()))
    } else {
        HELP_LINES
    };
    let (help_box, help) = chrome::rows_box_bottom(area, theme, lines);
    let above = Rect::new(
        area.x,
        area.y,
        area.w,
        area.h.saturating_sub(help_box.h + HELP_GAP_PX),
    );
    // The list draws the focused row even in a box of no rows, so a help
    // box that leaves no row would lie under it: the rows come first.
    if chrome::box_rows(above, theme) == 0 {
        return layout(area, theme, false, false);
    }
    let (list_box, list) = chrome::rows_box(above, theme, chrome::box_rows(above, theme));
    (list_box, list, Some((help_box, help)))
}

/// Draws the frame of a row picture at the left of `help`, and the
/// picture in it, centred; [`RowPicture::none`] or no picture leaves the
/// frame empty. Gives the rectangle right of the frame for the text.
fn draw_picture(
    frame: &mut UiFrame,
    theme: &Theme,
    help: Rect,
    picture: Option<&RowPicture>,
) -> Rect {
    let frame_rect = Rect::new(help.x, help.y + 1, PICTURE_W_PX + 2, PICTURE_H_PX + 2);
    frame.scene.rect(frame_rect, theme.colors.border);
    let inner = Rect::new(help.x + 1, help.y + 2, PICTURE_W_PX, PICTURE_H_PX);
    frame.scene.rect(inner, theme.colors.background);
    if let Some(p) = picture.filter(|p| p.width() > 0 && p.height() > 0) {
        let x = inner.x + i32::try_from((PICTURE_W_PX.saturating_sub(p.width())) / 2).unwrap_or(0);
        let y = inner.y + i32::try_from((PICTURE_H_PX.saturating_sub(p.height())) / 2).unwrap_or(0);
        frame
            .scene
            .image(Rect::new(x, y, p.width(), p.height()), p.pixels());
    }
    let used = PICTURE_W_PX + 2 + theme.padding_px();
    Rect::new(
        chrome::offset(help.x, used),
        help.y,
        help.w.saturating_sub(used),
        help.h,
    )
}

/// Draws `head` on one line at the top of the box `outer`: its name dim at
/// the left, its text at the right, cut to the room that the name leaves.
fn draw_head(frame: &mut UiFrame, theme: &Theme, outer: Rect, head: &PageHead) {
    let inner = chrome::padded(outer.inset(3), theme);
    let line = Rect::new(inner.x, inner.y, inner.w, theme.row_height_px());
    let used = font::text_width(&head.label) + 2 * font::ADVANCE;
    let room = Rect::new(
        chrome::offset(line.x, used),
        line.y,
        line.w.saturating_sub(used),
        line.h,
    );
    let (dim, bright) = (theme.colors.text_dim, theme.colors.text);
    text::draw_in(&mut frame.scene, line, Align::Left, dim, &head.label);
    text::draw_short(&mut frame.scene, room, Align::Right, bright, &head.text);
    frame.tree.push(TreeRow {
        widget: WidgetKind::Label,
        kind: None,
        label: &head.label,
        value: Some(&head.text),
        source: None,
        rect: line,
        focused: false,
        clipped: false,
    });
}

/// The enabled row of `rows` with the action `id` and a confirm question.
fn asked_row(rows: &[MenuItem], id: ActionId) -> Option<(&MenuItem, &Confirmation)> {
    rows.iter()
        .filter(|r| r.value == SettingValue::Action(id) && r.is_enabled())
        .find_map(|r| r.confirm.as_ref().map(|c| (r, c)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_label_is_cut_with_an_ellipsis_on_a_character_boundary() {
        let label = "\u{c9}t\u{e9} \u{e0} la plage ".repeat(8);
        assert!(label.len() > CRUMB_BYTES);
        let cut = crumb(&label);
        let text = cut.as_str();
        assert!(text.ends_with("..."), "{text:?}");
        assert!(text.len() <= CRUMB_BYTES);
        let head = text.trim_end_matches("...");
        assert!(label.starts_with(head));
        assert!(head.len() + 4 > CRUMB_BYTES - 3, "the head fills the room");
        assert_eq!(crumb("Audio").as_str(), "Audio");
    }
}
