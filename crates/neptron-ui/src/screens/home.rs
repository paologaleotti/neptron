//! The home screen: the systems that contain games, the favourites, the
//! recent games and the Settings page.

use core::fmt::Write;

use crate::font;
use crate::frame::UiFrame;
use crate::geom::Rect;
use crate::icons::Icon;
use crate::input::UiAction;
use crate::metrics::Metrics;
use crate::snapshot::{GameSource, Level, Snapshot};
use crate::text::{self, Align, StackText};
use crate::theme::Theme;
use crate::widgets::{LabelRule, List, ListEvent, ListItem};

use super::SETTINGS_PAGE;
use super::chrome::{self, Layout};
use super::page::crumb;
use super::router::{Nav, Target};

/// The text of the home screen when no system has games: what a new user
/// sees first. It names two folders as examples, a console and arcade,
/// and not every system: the first boot makes the folder of each system,
/// so the share lists them all, and the text does not grow with each new
/// system. The folder names are those of the system definitions.
pub(super) const NO_GAMES: &str = "No games yet.\n\nCopy your games into the roms folder of the share partition. It has a folder for each system, for example roms/snes for SNES games and roms/arcade for arcade sets.\n\nPlain files and .zip files both work. The games show here when the scan finds them.";

/// The title of the home screen, before the version.
const TITLE: &str = "NEPTRON";
/// The mark before the version in the title: `NEPTRON v0.2.0`.
const VERSION_PREFIX: &str = "v";

/// The rows whose game count is formatted in one frame. The content area
/// shows at most 15 rows of the smallest row height.
const COUNTED_ROWS: usize = 16;

/// One row of the home screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    System(usize),
    Favourites,
    Recents,
    Settings,
}

/// The home screen. With no systems it shows the empty-state text and one
/// row, Settings, at the bottom: a new user can fix the picture and the
/// sound before any game is there.
pub(super) struct Home {
    list: List,
    list_box: Rect,
    alone: List,
    alone_box: Rect,
}

impl Home {
    pub(super) fn new(metrics: &Metrics, theme: &Theme) -> Self {
        let row = theme.row_height_px();
        let content = Layout::of(metrics).content;
        let (list_box, list) = chrome::rows_box(content, theme, chrome::box_rows(content, theme));
        let (alone_box, alone) = chrome::rows_box_bottom(content, theme, 1);
        Self {
            list: List::new(list, row)
                .with_labels(LabelRule::Wrap)
                .with_icons(),
            list_box,
            alone: List::new(alone, row).with_icons(),
            alone_box,
        }
    }

    /// Lays the screen out again for `metrics`, with the cursors kept.
    pub(super) fn relayout(&mut self, metrics: &Metrics, theme: &Theme) {
        let fresh = Self::new(metrics, theme);
        self.list.set_rect(fresh.list.rect());
        self.list_box = fresh.list_box;
        self.alone.set_rect(fresh.alone.rect());
        self.alone_box = fresh.alone_box;
    }

    pub(super) fn handle(&mut self, action: UiAction, snap: &Snapshot) -> Nav {
        let list = if snap.systems.is_empty() {
            &mut self.alone
        } else {
            &mut self.list
        };
        let ListEvent::Activated(i) = list.handle(action, row_count(snap)) else {
            return Nav::Stay;
        };
        match row(snap, i) {
            Some(Row::System(s)) => snap.systems.get(s).map_or(Nav::Stay, |system| {
                Nav::Open(Target::Games(GameSource::System(system.id)))
            }),
            Some(Row::Favourites) => Nav::Open(Target::Games(GameSource::Favourites)),
            Some(Row::Recents) => Nav::Open(Target::Games(GameSource::Recents)),
            Some(Row::Settings) => Nav::Open(Target::Page {
                page: SETTINGS_PAGE,
                level: Level::Global,
                label: crumb(label(snap, Row::Settings)),
            }),
            None => Nav::Stay,
        }
    }

    pub(super) fn draw(
        &self,
        snap: &Snapshot,
        theme: &Theme,
        metrics: &Metrics,
        frame: &mut UiFrame,
    ) {
        let layout = chrome::frame(frame, theme, metrics, TITLE, "", "Accept: open", "");
        draw_version(frame, theme, &layout, snap.version);
        if snap.systems.is_empty() {
            let text = Rect::new(
                metrics.content.x,
                metrics.content.y,
                metrics.content.w,
                (self.alone_box.y - metrics.content.y).max(0) as u32,
            );
            chrome::paragraph(
                frame,
                theme,
                chrome::padded(text, theme),
                theme.colors.text,
                NO_GAMES,
            );
            chrome::boxed(frame, theme, self.alone_box);
            self.alone.draw(frame, theme, 1, |_| {
                ListItem::page(label(snap, Row::Settings)).with_icon(Icon::Settings)
            });
            return;
        }
        chrome::boxed(frame, theme, self.list_box);
        let top = self.list.top();
        let mut counts = [StackText::<16>::new(); COUNTED_ROWS];
        for (slot, buf) in counts.iter_mut().enumerate() {
            if let Some(Row::System(s)) = row(snap, top + slot) {
                let n = snap.systems.get(s).map_or(0, |s| s.game_count);
                let unit = if n == 1 { "game" } else { "games" };
                // `StackText` never fails; it drops what does not fit.
                let _ = write!(buf, "{n} {unit}");
            }
        }
        self.list.draw(frame, theme, row_count(snap), |i| {
            let detail = i
                .checked_sub(top)
                .and_then(|slot| counts.get(slot))
                .map(StackText::as_str)
                .filter(|s| !s.is_empty());
            let row = row(snap, i);
            ListItem {
                accent_detail: false,
                detail,
                icon: row.map(icon),
                ..ListItem::page(row.map_or("", |r| label(snap, r)))
            }
        });
    }
}

/// Draws `version` in the dim colour after the title, one space apart.
/// It is no fault when a version is too long for the band: it is
/// shortened.
fn draw_version(frame: &mut UiFrame, theme: &Theme, layout: &Layout, version: &str) {
    if version.is_empty() {
        return;
    }
    let title = chrome::padded(layout.title, theme);
    let mut skip = font::text_width(TITLE).saturating_add(font::ADVANCE);
    // The prefix and the version are two draws, so the frame makes no
    // string of its own.
    for part in [VERSION_PREFIX, version] {
        let x = i32::try_from(i64::from(title.x) + i64::from(skip)).unwrap_or(i32::MAX);
        let rect = Rect::new(x, title.y, title.w.saturating_sub(skip), title.h);
        text::draw_short(
            &mut frame.scene,
            rect,
            Align::Left,
            theme.colors.text_dim,
            part,
        );
        skip = skip.saturating_add(font::text_width(part));
    }
}

fn row_count(snap: &Snapshot) -> usize {
    match snap.systems.len() {
        0 => 1,
        systems => systems.saturating_add(3),
    }
}

fn row(snap: &Snapshot, index: usize) -> Option<Row> {
    let systems = snap.systems.len();
    if systems == 0 {
        return (index == 0).then_some(Row::Settings);
    }
    match index.checked_sub(systems) {
        None => Some(Row::System(index)),
        Some(0) => Some(Row::Favourites),
        Some(1) => Some(Row::Recents),
        Some(2) => Some(Row::Settings),
        Some(_) => None,
    }
}

/// The icon of a row: one shared icon for every system.
fn icon(row: Row) -> Icon {
    match row {
        Row::System(_) => Icon::System,
        Row::Favourites => Icon::Favourite,
        Row::Recents => Icon::Recent,
        Row::Settings => Icon::Settings,
    }
}

fn label(snap: &Snapshot, row: Row) -> &str {
    match row {
        Row::System(s) => snap.systems.get(s).map_or("", |s| s.name.as_str()),
        Row::Favourites => "Favourites",
        Row::Recents => "Recent games",
        Row::Settings => "Settings",
    }
}
