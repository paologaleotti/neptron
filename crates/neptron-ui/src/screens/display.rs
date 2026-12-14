//! The display panel: what is on screen now, and the rows of the display
//! page. The panel never changes the display itself: a change is an
//! intent, the app validates it and switches, and the snapshot then holds
//! a confirmation that the confirm dialog shows.

use crate::frame::UiFrame;
use crate::geom::Rect;
use crate::input::UiAction;
use crate::intent::Intent;
use crate::metrics::Metrics;
use crate::snapshot::{ActionId, Level, Snapshot};
use crate::theme::Theme;

use super::DISPLAY_PAGE;
use super::chrome::{self, Layout};
use super::page::{Crumb, Page};
use super::router::Nav;
use super::video;

/// The lines of the box that shows the output, the mode and the monitor.
const INFO_LINES: u32 = 3;
/// The lines of that box while the video block shows the mode instead.
const INFO_LINES_WITH_VIDEO: u32 = 2;
/// Space between the boxes, in pixels.
const GAP_PX: u32 = 4;

/// The display panel. It writes at the global level: the output and the
/// monitor are global, and the picture mode of one game is changed from
/// the quick menu.
///
/// While a game runs with a video status, the info box shows the output
/// and the monitor, and the video block under it shows the mode as the
/// kernel reports it. A skin with rows too tall for the block keeps the
/// panel without it.
pub(super) struct DisplayPanel {
    page: Page,
    label: Crumb,
    content: Rect,
    places: Places,
}

/// Where the boxes of the panel are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Places {
    info_box: Rect,
    info: Rect,
    /// The area of the video block, `None` without it.
    video: Option<Rect>,
    page: Rect,
}

impl Places {
    /// The places with the video block when `video` is true and the block
    /// leaves room for the rows, else the places without it.
    /// `extra` gives the lines that the facts need over one line each, with
    /// the video block and without it.
    fn new(
        content: Rect,
        metrics: &Metrics,
        theme: &Theme,
        video: bool,
        extra: impl Fn(bool) -> u32,
    ) -> Self {
        if video {
            let lines = INFO_LINES_WITH_VIDEO + extra(true);
            let (info_box, info, rest) = Self::info(content, theme, lines);
            if video::fits(rest, metrics, theme) {
                return Self {
                    info_box,
                    info,
                    video: Some(rest),
                    page: video::below(rest, metrics),
                };
            }
        }
        let (info_box, info, rest) = Self::info(content, theme, INFO_LINES + extra(false));
        Self {
            info_box,
            info,
            video: None,
            page: rest,
        }
    }

    /// The info box of `lines` lines at the top of `content`, its lines,
    /// and the area under it.
    fn info(content: Rect, theme: &Theme, lines: u32) -> (Rect, Rect, Rect) {
        let (info_box, info) = chrome::rows_box(content, theme, lines);
        let below = info_box.h.saturating_add(GAP_PX).min(content.h);
        let rest = Rect::new(
            content.x,
            chrome::offset(content.y, below),
            content.w,
            content.h.saturating_sub(below),
        );
        (info_box, info, rest)
    }
}

impl DisplayPanel {
    /// The display panel, opened from the row `label`.
    pub(super) fn new(label: Crumb, metrics: &Metrics, theme: &Theme) -> Self {
        let content = Layout::of(metrics).content;
        let places = Places::new(content, metrics, theme, false, |_| 0);
        Self {
            page: Page::new(DISPLAY_PAGE, Level::Global, places.page, metrics, theme),
            label,
            content,
            places,
        }
    }

    /// Lays the panel out again for `metrics`, with no video block, and
    /// keeps the cursor. The next sync puts the video block back when it
    /// fits.
    pub(super) fn relayout(&mut self, metrics: &Metrics, theme: &Theme) {
        self.content = Layout::of(metrics).content;
        self.places = Places::new(self.content, metrics, theme, false, |_| 0);
        self.page.relayout(self.places.page, metrics, theme);
    }

    /// Shows the video block while the snapshot has a video status and the
    /// block leaves room for the rows, and removes it otherwise. The help
    /// box shows while a row has a help line and the block does not show. `answers` are
    /// the actions that ended, for the box after a confirm.
    pub(super) fn sync(
        &mut self,
        snap: &Snapshot,
        answers: &[ActionId],
        metrics: &Metrics,
        theme: &Theme,
    ) {
        self.page.follow(snap, answers, theme);
        let width = chrome::padded(chrome::rows_box(self.content, theme, 1).1, theme).w;
        let extra = |video: bool| {
            facts(snap, video)
                .iter()
                .flatten()
                .map(|(_, value)| chrome::field_lines(width, value) - 1)
                .sum()
        };
        let video = video::status(snap).is_some();
        let places = Places::new(self.content, metrics, theme, video, extra);
        if places == self.places {
            return;
        }
        self.places = places;
        self.page.place(places.page, places.video.is_some(), theme);
    }

    pub(super) fn handle(
        &mut self,
        action: UiAction,
        snap: &Snapshot,
        out: &mut Vec<Intent>,
    ) -> Nav {
        let event = self.page.handle(action, snap);
        self.page.nav(event, out)
    }

    /// The part of this screen in the breadcrumb: the label of the row
    /// that opened it.
    pub(super) fn label(&self) -> &str {
        self.label.as_str()
    }

    pub(super) fn request(&self, snap: &Snapshot) -> Option<Intent> {
        self.page.request(snap)
    }

    /// Draws the panel under the breadcrumb `path`.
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
            "",
            self.page.hint(snap),
            "Back: return",
        );
        let places = &self.places;
        chrome::boxed(frame, theme, places.info_box);
        let row = theme.row_height_px();
        let line = |i: u32| {
            chrome::padded(
                Rect::new(
                    places.info.x,
                    chrome::offset(places.info.y, i * row),
                    places.info.w,
                    row,
                ),
                theme,
            )
        };
        let shown = places.video.zip(video::status(snap));
        let mut next = 0;
        for (name, value) in facts(snap, shown.is_some()).into_iter().flatten() {
            let lines = chrome::field_lines(line(next).w, value)
                .min((places.info.h / row.max(1)).saturating_sub(next).max(1));
            chrome::field_lines_in(frame, theme, line(next), lines, name, value);
            next += lines;
        }
        if let Some((area, status)) = shown {
            video::draw(frame, theme, metrics, area, status);
        }
        self.page.draw(snap, theme, metrics, frame);
    }
}

/// The facts of the info box: the output, the mode and the monitor. With
/// the video block, which shows the mode, only the output and the monitor.
fn facts(snap: &Snapshot, video: bool) -> [Option<(&'static str, &str)>; 3] {
    let (output, mode) = snap
        .display
        .as_ref()
        .map_or(("none", "none"), |d| (d.output.as_str(), d.mode.as_str()));
    let monitor = snap
        .active_profile
        .and_then(|id| snap.profiles.iter().find(|p| p.id == id))
        .map(|p| p.name.as_str())
        .or_else(|| {
            snap.display
                .as_ref()
                .map(|d| d.monitor.as_str())
                .filter(|m| !m.is_empty())
        })
        .unwrap_or("not set");
    let mode = (!video).then_some(("Mode", mode));
    [
        Some(("Video output", output)),
        mode,
        Some(("Screen", monitor)),
    ]
}
