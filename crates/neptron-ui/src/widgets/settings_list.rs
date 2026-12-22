use crate::font;
use crate::frame::UiFrame;
use crate::geom::Rect;
use crate::icons::{self, ICON_ADVANCE_PX, ICON_CHARS};
use crate::input::UiAction;
use crate::intent::{Intent, Value};
use crate::metrics::RowShape;
use crate::snapshot::{
    ActionButton, ChoiceOption, Level, MenuItem, PadDrawing, PadRow, SettingValue,
};
use crate::text::{self, Align, StackText};
use crate::theme::Theme;
use crate::tree::{RowKind, TreeRow, WidgetKind};

use super::list::{LabelRule, List, ListEvent, MAX_ROW_LINES};
use super::{ARROW_COLUMN_PX, add, draw_arrow, step_value};

/// What one action did to a [`SettingsList`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsEvent {
    /// Nothing changed.
    None,
    /// The cursor moved.
    Moved,
    /// The player pressed back.
    Back,
    /// The player asked for a change; the app carries it out.
    Intent(Intent),
    /// The player accepted the choice row at this index, in a list made
    /// with [`SettingsList::with_pickers`]: the screen opens the options.
    Pick(usize),
    /// The player accepted the [`SettingValue::Page`] row at this index:
    /// the screen opens its page.
    Open(usize),
}

/// The footer hint of a row that opens a page.
pub const HINT_OPEN: &str = "Accept: open";
/// The footer hint of a row that accept changes in place.
pub const HINT_CHANGE: &str = "Accept: change";
/// The footer hint of a number row.
pub const HINT_STEP: &str = "Left/Right: change";
/// The footer hint of an action row.
pub const HINT_CHOOSE: &str = "Accept: choose";

/// A list of settings rows: label, value and the level the value comes from.
///
/// Up and down move. Left and right step the value. Accept toggles a switch,
/// moves a choice to the next option, runs an action, or opens a page. Menu
/// resets the value at the edit level, so the row inherits again.
///
/// Every row keeps a column at its right edge free for the arrow of a row
/// that opens a page (see [`RowKind`]), so the value and source columns of
/// all rows line up.
///
/// A list made with [`SettingsList::with_pickers`] never changes a choice
/// in place: accept on a choice row gives [`SettingsEvent::Pick`], so the
/// screen can show every option with its detail before one applies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsList {
    list: List,
    pickers: bool,
    shape: RowShape,
    labels: LabelRule,
}

/// The short name of a level, as the source column shows it. The global
/// level is `All`, as the keep prompt says "All games".
pub fn source_label(level: Level) -> &'static str {
    match level {
        Level::Default => "Default",
        Level::Global => "All",
        Level::System => "System",
        Level::Game => "Game",
    }
}

/// Width of the value column of a row of one line, in characters.
pub(crate) const VALUE_CHARS: usize = 14;
/// Width of the source column, in characters.
pub(crate) const SOURCE_CHARS: usize = 7;
/// The characters of a row of one line right of its label: the source, a
/// space, the value between its two arrows, and a space before them.
pub(crate) const COLUMNS_CHARS: usize = SOURCE_CHARS + 1 + VALUE_CHARS + 2 + 1;
/// The characters of a row of one line other than its label: the room of
/// an icon and [`COLUMNS_CHARS`].
pub(crate) const FIXED_CHARS: usize = ICON_CHARS as usize + COLUMNS_CHARS;
/// The indent of the source on the second line of a stacked row, in
/// characters.
const STACKED_INDENT_CHARS: usize = 2;

impl SettingsList {
    /// A settings list in `rect` with rows of `row_height_px`.
    pub fn new(rect: Rect, row_height_px: u32) -> Self {
        Self {
            list: List::new(rect, row_height_px).with_tall_rows(),
            pickers: false,
            shape: RowShape::OneLine,
            labels: LabelRule::Cut,
        }
    }

    /// The same list with the rule `labels` for a label wider than its
    /// column on a row of one line. [`LabelRule::Wrap`] acts as
    /// [`LabelRule::Cut`] there: a row of one line has no second line.
    pub fn with_labels(mut self, labels: LabelRule) -> Self {
        self.labels = labels;
        self
    }

    /// The same list with rows of `shape`.
    pub fn with_shape(mut self, shape: RowShape) -> Self {
        self.shape = shape;
        self
    }

    /// The same list, in which accept on a choice row gives
    /// [`SettingsEvent::Pick`] and left and right do not change it.
    pub fn with_pickers(mut self) -> Self {
        self.pickers = true;
        self
    }

    /// The focused row.
    pub fn cursor(&self) -> usize {
        self.list.cursor()
    }

    /// Moves the cursor to `index`.
    pub fn select(&mut self, index: usize, len: usize) {
        self.list.select(index, len);
    }

    /// Moves the list into `rect` with rows of `shape`, and keeps its
    /// cursor and its first visible row. The next draw computes the window
    /// of visible rows again.
    pub fn relayout(&mut self, rect: Rect, shape: RowShape) {
        self.list.set_rect(rect);
        self.shape = shape;
    }

    /// What accept does on `item` in this list.
    pub fn kind(&self, item: &MenuItem) -> RowKind {
        if !item.is_enabled() {
            return RowKind::Disabled;
        }
        match item.value {
            SettingValue::Page(_) | SettingValue::Link { .. } => RowKind::Page,
            SettingValue::Choice { .. } if self.pickers => RowKind::Page,
            SettingValue::Action(_) if item.opens => RowKind::Page,
            SettingValue::Action(_) => RowKind::Action,
            SettingValue::Text(_) => RowKind::Info,
            SettingValue::Toggle(_) | SettingValue::Number { .. } | SettingValue::Choice { .. } => {
                RowKind::Value
            }
        }
    }

    /// The footer hint for the focused row of `items`: what accept or the
    /// arrows do there. Empty for a disabled row, an information row and
    /// for no rows.
    pub fn hint(&self, items: &[MenuItem]) -> &'static str {
        let Some(item) = items.get(self.list.cursor().min(items.len().saturating_sub(1))) else {
            return "";
        };
        match (self.kind(item), &item.value) {
            (RowKind::Disabled | RowKind::Info, _) => "",
            (RowKind::Page, _) => HINT_OPEN,
            (RowKind::Action, _) if item.pad.is_some() || item.button.is_some() => HINT_CHANGE,
            (RowKind::Action, _) => HINT_CHOOSE,
            (RowKind::Value, SettingValue::Number { .. }) => HINT_STEP,
            (RowKind::Value, _) => HINT_CHANGE,
        }
    }

    /// Applies one action. A change writes at `level`; a row whose scopes do
    /// not allow `level` does not change.
    pub fn handle(&mut self, action: UiAction, items: &[MenuItem], level: Level) -> SettingsEvent {
        match action {
            UiAction::Up | UiAction::Down => {
                return match self.list.handle(action, items.len()) {
                    ListEvent::Moved => SettingsEvent::Moved,
                    _ => SettingsEvent::None,
                };
            }
            UiAction::Back => return SettingsEvent::Back,
            _ => {}
        }
        self.list.select(self.list.cursor(), items.len());
        let Some(item) = items.get(self.list.cursor()) else {
            return SettingsEvent::None;
        };
        if !item.is_enabled() || matches!(item.value, SettingValue::Text(_)) {
            return SettingsEvent::None;
        }
        if let SettingValue::Page(_) | SettingValue::Link { .. } = item.value {
            return match action {
                UiAction::Accept => SettingsEvent::Open(self.list.cursor()),
                _ => SettingsEvent::None,
            };
        }
        if self.picks(item) {
            match action {
                UiAction::Accept => return SettingsEvent::Pick(self.list.cursor()),
                UiAction::Left | UiAction::Right => return SettingsEvent::None,
                _ => {}
            }
        }
        intent_for(action, item, level).map_or(SettingsEvent::None, SettingsEvent::Intent)
    }

    /// Draws the visible rows.
    pub fn draw(&self, frame: &mut UiFrame, theme: &Theme, items: &[MenuItem]) {
        self.draw_live(frame, theme, items, None);
    }

    /// Draws the visible rows, with a mark on each row whose control is
    /// held in `live`.
    pub fn draw_live(
        &self,
        frame: &mut UiFrame,
        theme: &Theme,
        items: &[MenuItem],
        live: Option<&PadDrawing>,
    ) {
        let len = items.len();
        let icons = items.iter().any(|item| item.icon.is_some());
        let lines = |i: usize, scrolls: bool| {
            items
                .get(i)
                .map_or(1, |item| self.item_lines(theme, item, scrolls, icons))
        };
        let view = self.list.view(len, &lines);
        let line_px = self.list.line_px();
        let mut shown = 0;
        for (index, row, row_lines) in self.list.rows(len, view, &lines) {
            if let Some(item) = items.get(index) {
                let focused = index == view.cursor;
                let kind = self.kind(item);
                let look = Look {
                    kind,
                    focused,
                    labels: self.labels,
                    icons,
                };
                if let Some(pad) = &item.pad {
                    draw_pad_row(frame, theme, row, (item, pad), look, live);
                    shown += 1;
                    continue;
                }
                if let Some(button) = &item.button {
                    draw_action_row(frame, theme, row, line_px, (item, button), look);
                    shown += 1;
                    continue;
                }
                let beside = self.shape == RowShape::OneLine && keeps_columns(item);
                if row_lines > 1 && !beside {
                    draw_tall_row(frame, theme, row, line_px, item, look);
                } else {
                    draw_row(frame, theme, row, line_px, item, look);
                }
            }
            shown += 1;
        }
        self.list.finish(frame, theme, len, view, shown);
    }

    /// The lines of `item`: two for a stacked row, for a row whose label,
    /// or label and text, do not fit one line, and for a row with columns
    /// whose label is wider than its column, unless such a label is
    /// shortened by its rule.
    fn item_lines(&self, theme: &Theme, item: &MenuItem, scrolls: bool, icons: bool) -> u32 {
        let row = self.list.row_rect(0, 1, scrolls);
        let (padded, inner) = columns(row, theme, icons);
        let fits = |text: &str, room: Rect| {
            let need = if text.is_empty() {
                font::text_width(&item.label)
            } else {
                font::text_width(&item.label)
                    .saturating_add(font::ADVANCE)
                    .saturating_add(font::text_width(text))
            };
            need <= room.w
        };
        if item.pad.is_some() {
            return 1;
        }
        if item.button.is_some() {
            return match self.shape {
                RowShape::OneLine => 1,
                RowShape::Stacked => MAX_ROW_LINES,
            };
        }
        let one_line = match (&item.value, &item.unavailable) {
            (SettingValue::Text(text), None) => fits(text, padded),
            (SettingValue::Link { text, .. }, None) => fits(text, inner),
            (SettingValue::Action(_), None) if item.note.is_some() => {
                fits(item.note.as_deref().unwrap_or(""), inner)
            }
            (SettingValue::Action(_) | SettingValue::Page(_), None) => fits("", inner),
            _ => {
                self.shape == RowShape::OneLine
                    && (self.labels == LabelRule::Shorten
                        || font::text_width(&item.label) <= label_column(inner).w)
            }
        };
        if one_line { 1 } else { MAX_ROW_LINES }
    }

    fn picks(&self, item: &MenuItem) -> bool {
        self.pickers && matches!(item.value, SettingValue::Choice { .. })
    }
}

/// How one row is drawn: what accept does on it, its focus, the rule of
/// its label, and whether the rows of its list keep the room of an icon.
#[derive(Clone, Copy)]
struct Look {
    kind: RowKind,
    focused: bool,
    labels: LabelRule,
    icons: bool,
}

/// A row without its padding, and that less the arrow column. With
/// `icons` both start after the room of an icon.
fn columns(row: Rect, theme: &Theme, icons: bool) -> (Rect, Rect) {
    let icon_w = if icons { ICON_ADVANCE_PX } else { 0 };
    let padded = Rect::new(
        add(row.x, theme.padding_px() + icon_w),
        row.y,
        row.w.saturating_sub(2 * theme.padding_px() + icon_w),
        row.h,
    );
    let inner = Rect::new(
        padded.x,
        padded.y,
        padded.w.saturating_sub(ARROW_COLUMN_PX),
        padded.h,
    );
    (padded, inner)
}

/// The label column of a row of one line with a value or a reason: the
/// room left of the source, the value and their arrows in `inner`.
fn label_column(inner: Rect) -> Rect {
    let columns_w = font::char_count_width(COLUMNS_CHARS);
    Rect::new(inner.x, inner.y, inner.w.saturating_sub(columns_w), inner.h)
}

/// Draws a row of two lines. A row with a value, and a row that is not
/// available, is stacked: the label on the first line, then the source
/// and the value, or the reason, on the second. An information row or a
/// link puts its text on the second line. Any other row wraps its label.
fn draw_tall_row(
    frame: &mut UiFrame,
    theme: &Theme,
    row: Rect,
    line_px: u32,
    item: &MenuItem,
    look: Look,
) {
    let Look {
        kind,
        focused,
        labels,
        ..
    } = look;
    let (color, dim) = row_colors(frame, theme, row, item, kind, focused);
    let first = Rect::new(row.x, row.y, row.w, line_px);
    let second = Rect::new(row.x, add(row.y, line_px), row.w, line_px);
    let (_, inner1) = columns(first, theme, look.icons);
    let (padded2, inner2) = columns(second, theme, false);
    draw_icon(frame, theme, first, item, label_color(item, color, dim));
    let indent = font::char_count_width(STACKED_INDENT_CHARS);
    let after_indent = |r: Rect| Rect::new(add(r.x, indent), r.y, r.w.saturating_sub(indent), r.h);
    let label = |frame: &mut UiFrame, color| {
        draw_label(&mut frame.scene, inner1, color, &item.label, labels)
    };
    let arrow = |frame: &mut UiFrame, line: Rect| {
        if kind == RowKind::Page {
            let (padded, _) = columns(line, theme, false);
            draw_arrow(&mut frame.scene, padded, if focused { color } else { dim });
        }
    };
    if let Some(reason) = &item.unavailable {
        let label_clipped = label(frame, dim);
        let reason_box = after_indent(padded2);
        let reason_clipped = text::draw_in(&mut frame.scene, reason_box, Align::Right, dim, reason);
        let clipped = label_clipped || reason_clipped;
        push(frame, item, kind, row, Some(reason), focused, clipped);
        return;
    }
    let note = match (&item.value, &item.note) {
        (SettingValue::Action(_), Some(note)) => Some(note.as_str()),
        _ => None,
    };
    if let Some(text) = note {
        let label_clipped = label(frame, color);
        let text_clipped = draw_text(&mut frame.scene, after_indent(inner2), color, text, true);
        push(
            frame,
            item,
            kind,
            row,
            Some(text),
            focused,
            label_clipped || text_clipped,
        );
        return;
    }
    match &item.value {
        SettingValue::Text(text) | SettingValue::Link { text, .. } => {
            let label_clipped = label(frame, color);
            let room = if kind == RowKind::Info {
                padded2
            } else {
                inner2
            };
            arrow(frame, second);
            let text_clipped = draw_text(&mut frame.scene, after_indent(room), color, text, true);
            push(
                frame,
                item,
                kind,
                row,
                Some(text),
                focused,
                label_clipped || text_clipped,
            );
        }
        SettingValue::Action(_) | SettingValue::Page(_) => {
            arrow(frame, first);
            let clipped = text::draw_lines(
                &mut frame.scene,
                inner1,
                MAX_ROW_LINES,
                line_px,
                color,
                &item.label,
            );
            push(frame, item, kind, row, None, focused, clipped);
        }
        SettingValue::Toggle(_) | SettingValue::Number { .. } | SettingValue::Choice { .. } => {
            let label_clipped = label(frame, color);
            arrow(frame, second);
            let source_w = font::char_count_width(SOURCE_CHARS);
            let source_box = Rect::new(add(inner2.x, indent), second.y, source_w, line_px);
            text::draw_in(
                &mut frame.scene,
                source_box,
                Align::Left,
                source_color(theme, item, focused, color, dim),
                source_label(item.source),
            );
            let advance = font::ADVANCE;
            let arrows = focused && kind == RowKind::Value;
            let arrow_w = if arrows { advance } else { 0 };
            let value_x = indent + source_w + advance;
            let value_box = Rect::new(
                add(inner2.x, value_x),
                second.y,
                inner2.w.saturating_sub(value_x + arrow_w),
                line_px,
            );
            let mut buf = StackText::<32>::new();
            let value = text::value_text(&item.value, &mut buf);
            let value_clipped =
                text::draw_in(&mut frame.scene, value_box, Align::Right, color, value);
            if arrows {
                let value_w = font::text_width(value).min(value_box.w);
                let right = Rect::new(add(value_box.x, value_box.w), second.y, advance, line_px);
                let left = Rect::new(
                    add(value_box.x, value_box.w.saturating_sub(value_w + advance)),
                    second.y,
                    advance,
                    line_px,
                );
                text::draw_in(&mut frame.scene, left, Align::Left, color, "<");
                text::draw_in(&mut frame.scene, right, Align::Left, color, ">");
            }
            push(
                frame,
                item,
                kind,
                row,
                Some(value),
                focused,
                label_clipped || value_clipped,
            );
        }
    }
}

/// The characters of the letter column of a row of a controller: the
/// longest letter, `Select`.
const LETTER_CHARS: usize = 6;
/// The space between the letter and the place of such a row, in pixels:
/// less than a character, so the longest place and input fit a portrait
/// row.
const PAD_COLUMN_GAP_PX: u32 = 3;
/// The side of the mark of a held control, in pixels.
const HELD_MARK_PX: u32 = 7;

/// Draws a row of the page of a controller: the letter, its place and its
/// input, which ends at the edge of the row: such a row has no arrow. A
/// row with no place starts after the room of an icon, which holds a mark
/// while the control is held.
fn draw_pad_row(
    frame: &mut UiFrame,
    theme: &Theme,
    row: Rect,
    (item, pad): (&MenuItem, &PadRow),
    look: Look,
    live: Option<&PadDrawing>,
) {
    let (color, dim) = row_colors(frame, theme, row, item, look.kind, look.focused);
    let drawn = live.is_some_and(|d| d.kind != crate::snapshot::DrawKind::Other);
    let (inner, _) = columns(row, theme, !drawn);
    let letter_color = match (look.focused, drawn) {
        (false, true) => theme.colors.accent,
        _ => color,
    };
    if !drawn && live.is_some_and(|d| d.is_held(pad.control)) {
        let (padded, _) = columns(row, theme, false);
        let y = add(row.y, row.h.saturating_sub(HELD_MARK_PX) / 2);
        let mark = Rect::new(add(padded.x, 1), y, HELD_MARK_PX, HELD_MARK_PX);
        let mark_color = if look.focused {
            color
        } else {
            theme.colors.accent
        };
        frame.scene.rect(mark, mark_color);
    }
    let letter_clipped = text::draw_in(
        &mut frame.scene,
        inner,
        Align::Left,
        letter_color,
        &item.label,
    );
    let place_x = font::char_count_width(LETTER_CHARS) + PAD_COLUMN_GAP_PX;
    let mut used = font::text_width(&item.label);
    let mut clipped = letter_clipped;
    if !pad.place.is_empty() {
        let room = inner.w.saturating_sub(place_x);
        let place = Rect::new(add(inner.x, place_x), row.y, room, row.h);
        clipped |= text::draw_in(&mut frame.scene, place, Align::Left, color, &pad.place);
        used = place_x + font::text_width(&pad.place);
    }
    let input = match (&item.value, &item.note) {
        (_, Some(note)) => note.as_str(),
        (SettingValue::Text(text), None) => text.as_str(),
        _ => "",
    };
    let gap = used + font::ADVANCE;
    let input_box = Rect::new(add(inner.x, gap), row.y, inner.w.saturating_sub(gap), row.h);
    text::draw_short(&mut frame.scene, input_box, Align::Right, dim, input);
    push(
        frame,
        item,
        look.kind,
        row,
        Some(input),
        look.focused,
        clipped,
    );
}

/// The most characters of the words of an action in its row. Longer words
/// are shortened there; the prompt of a change shows them whole.
const ACTION_CHARS: usize = 18;
/// The letter column of an action row with the space after it, in
/// characters: the longest letter with a place, `R2`.
const ACTION_LETTER_CHARS: usize = 3;

/// Draws a row of an action of a game: its words, the letter and the place
/// of its button, and the level that set it. A stacked row has the button
/// on its second line. The words start at the edge of the row, also on a
/// page with icons: the row needs the room.
fn draw_action_row(
    frame: &mut UiFrame,
    theme: &Theme,
    row: Rect,
    line_px: u32,
    (item, button): (&MenuItem, &ActionButton),
    look: Look,
) {
    let (color, dim) = row_colors(frame, theme, row, item, look.kind, look.focused);
    let line = Rect::new(row.x, row.y, row.w, line_px.min(row.h));
    let (_, inner) = columns(line, theme, false);
    let source_w = font::char_count_width(SOURCE_CHARS);
    let source_box = Rect::new(
        add(inner.x, inner.w.saturating_sub(source_w)),
        inner.y,
        source_w.min(inner.w),
        inner.h,
    );
    text::draw_in(
        &mut frame.scene,
        source_box,
        Align::Right,
        source_color(theme, item, look.focused, color, dim),
        source_label(item.source),
    );
    let label_w = font::char_count_width(ACTION_CHARS);
    let label = Rect::new(inner.x, inner.y, label_w.min(inner.w), inner.h);
    text::draw_short(&mut frame.scene, label, Align::Left, color, &item.label);

    let gap = font::ADVANCE;
    let (x, y, right) = if row.h > line.h {
        let indent = font::char_count_width(STACKED_INDENT_CHARS);
        (indent, add(line.y, line_px), inner.w)
    } else {
        let right = inner.w.saturating_sub(source_w + gap);
        (label_w + gap, line.y, right)
    };
    let room = Rect::new(add(inner.x, x), y, right.saturating_sub(x), line.h);
    let letter_color = if look.focused {
        color
    } else {
        theme.colors.accent
    };
    let mut clipped = text::draw_in(
        &mut frame.scene,
        room,
        Align::Left,
        letter_color,
        &button.letter,
    );
    let place_x = font::char_count_width(ACTION_LETTER_CHARS);
    let place = Rect::new(
        add(room.x, place_x),
        y,
        room.w.saturating_sub(place_x),
        line.h,
    );
    clipped |= text::draw_in(&mut frame.scene, place, Align::Left, color, &button.place);
    let value = if button.place.is_empty() {
        &button.letter
    } else {
        &button.place
    };
    push(
        frame,
        item,
        look.kind,
        row,
        Some(value),
        look.focused,
        clipped,
    );
}

/// Fills the bar of a focused row and gives the colours of its text and
/// of its dim text.
fn row_colors(
    frame: &mut UiFrame,
    theme: &Theme,
    row: Rect,
    item: &MenuItem,
    kind: RowKind,
    focused: bool,
) -> (crate::geom::Color, crate::geom::Color) {
    if focused && (!item.is_enabled() || kind == RowKind::Info) {
        // The look of a focused option that cannot be chosen (`List`): a
        // solid bar, which a scanline cannot hide as it can a thin edge.
        frame.scene.rect(row, theme.colors.border);
        (theme.colors.text, theme.colors.text)
    } else if focused {
        frame.scene.rect(row, theme.colors.focus);
        (theme.colors.focus_text, theme.colors.focus_text)
    } else {
        (theme.colors.text, theme.colors.text_dim)
    }
}

/// The colour of the source: dim for a default, else the accent colour,
/// or the text colour of a focused row.
fn source_color(
    theme: &Theme,
    item: &MenuItem,
    focused: bool,
    color: crate::geom::Color,
    dim: crate::geom::Color,
) -> crate::geom::Color {
    if item.source == Level::Default {
        dim
    } else if focused {
        color
    } else {
        theme.colors.accent
    }
}

fn draw_row(
    frame: &mut UiFrame,
    theme: &Theme,
    row: Rect,
    line_px: u32,
    item: &MenuItem,
    look: Look,
) {
    let Look {
        kind,
        focused,
        labels,
        icons,
    } = look;
    let arrows = focused && kind == RowKind::Value;
    let (color, dim) = row_colors(frame, theme, row, item, kind, focused);
    let line = Rect::new(row.x, row.y, row.w, line_px.min(row.h));
    let (padded, inner) = columns(line, theme, icons);
    draw_icon(frame, theme, line, item, label_color(item, color, dim));
    let label = |frame: &mut UiFrame, color| {
        if row.h > line.h {
            text::draw_lines(
                &mut frame.scene,
                label_column(inner),
                MAX_ROW_LINES,
                line.h,
                color,
                &item.label,
            )
        } else {
            draw_label(
                &mut frame.scene,
                label_column(inner),
                color,
                &item.label,
                labels,
            )
        }
    };
    if kind == RowKind::Page {
        let arrow_color = if focused { color } else { dim };
        draw_arrow(&mut frame.scene, padded, arrow_color);
    }
    if let (SettingValue::Text(text), None) = (&item.value, &item.unavailable) {
        draw_info(frame, row, padded, item, text, color, focused);
        return;
    }
    if let (SettingValue::Link { text, .. }, None) = (&item.value, &item.unavailable) {
        draw_link(
            frame,
            row,
            inner,
            item,
            (text, RowKind::Page),
            color,
            focused,
        );
        return;
    }
    if let (SettingValue::Action(_), Some(note), None) =
        (&item.value, &item.note, &item.unavailable)
    {
        draw_link(frame, row, inner, item, (note, kind), color, focused);
        return;
    }
    if let (SettingValue::Action(_) | SettingValue::Page(_), None) =
        (&item.value, &item.unavailable)
    {
        let clipped = draw_label(&mut frame.scene, inner, color, &item.label, labels);
        push(frame, item, kind, row, None, focused, clipped);
        return;
    }
    let advance = font::ADVANCE;
    let source_w = font::char_count_width(SOURCE_CHARS);
    let value_w = font::char_count_width(VALUE_CHARS);
    let arrows_w = 2 * advance;
    let columns_w = source_w + advance + value_w + arrows_w + advance;
    if let Some(reason) = &item.unavailable {
        let reason_box = Rect::new(
            add(inner.x, inner.w.saturating_sub(columns_w - advance)),
            line.y,
            columns_w - advance,
            line.h,
        );
        let reason_clipped = text::draw_in(&mut frame.scene, reason_box, Align::Right, dim, reason);
        let label_clipped = label(frame, dim);
        push(
            frame,
            item,
            kind,
            row,
            Some(reason),
            focused,
            label_clipped || reason_clipped,
        );
        return;
    }
    let source_x = add(inner.x, inner.w.saturating_sub(source_w));
    let source_box = Rect::new(source_x, line.y, source_w, line.h);
    text::draw_in(
        &mut frame.scene,
        source_box,
        Align::Right,
        source_color(theme, item, focused, color, dim),
        source_label(item.source),
    );

    let value_x = add(inner.x, inner.w.saturating_sub(columns_w - advance));
    let value_box = Rect::new(add(value_x, advance), line.y, value_w, line.h);
    let mut buf = StackText::<32>::new();
    let value = text::value_text(&item.value, &mut buf);
    let value_clipped = text::draw_in(&mut frame.scene, value_box, Align::Center, color, value);
    if arrows {
        let left = Rect::new(value_x, line.y, advance, line.h);
        let right = Rect::new(add(value_x, advance + value_w), line.y, advance, line.h);
        text::draw_in(&mut frame.scene, left, Align::Left, color, "<");
        text::draw_in(&mut frame.scene, right, Align::Left, color, ">");
    }

    let label_clipped = label(frame, color);
    push(
        frame,
        item,
        kind,
        row,
        Some(value),
        focused,
        label_clipped || value_clipped,
    );
}

/// True for a row whose label wraps on a row of one line while its value
/// or its reason keeps its columns on the first line: a row with a value,
/// and a row that is not available.
fn keeps_columns(item: &MenuItem) -> bool {
    item.unavailable.is_some()
        || matches!(
            item.value,
            SettingValue::Toggle(_) | SettingValue::Number { .. } | SettingValue::Choice { .. }
        )
}

/// The colour of the label of `item`: dim on a row that is not available,
/// as the reason in its value column.
fn label_color(
    item: &MenuItem,
    color: crate::geom::Color,
    dim: crate::geom::Color,
) -> crate::geom::Color {
    if item.is_enabled() { color } else { dim }
}

/// Draws the icon of `item`, if it has one, before the label on the first
/// line `line` of its row, in the colour of the label.
fn draw_icon(
    frame: &mut UiFrame,
    theme: &Theme,
    line: Rect,
    item: &MenuItem,
    color: crate::geom::Color,
) {
    let Some(icon) = item.icon else {
        return;
    };
    let (padded, _) = columns(line, theme, false);
    let glyph_top = add(line.y, line.h.saturating_sub(font::GLYPH_HEIGHT) / 2);
    icons::draw(&mut frame.scene, icon, padded.x, glyph_top, color);
}

/// Draws the label of a row of one line in `rect` by the rule `labels`.
/// Returns true when it was cut as a fault.
fn draw_label(
    scene: &mut crate::scene::UiScene,
    rect: Rect,
    color: crate::geom::Color,
    label: &str,
    labels: LabelRule,
) -> bool {
    if labels == LabelRule::Shorten {
        text::draw_short(scene, rect, Align::Left, color, label);
        return false;
    }
    text::draw_in(scene, rect, Align::Left, color, label)
}

/// Draws the text of an information row or a link, right-aligned. With
/// `short`, a text that does not fit is shortened, and that is no fault:
/// the text of a link names a device or a file and has no bound, and so
/// does the text on the second line of an information row, which the app
/// shortens for the line of a landscape row. Returns true when the text
/// was cut as a fault.
fn draw_text(
    scene: &mut crate::scene::UiScene,
    rect: Rect,
    color: crate::geom::Color,
    text: &str,
    short: bool,
) -> bool {
    if short {
        text::draw_short(scene, rect, Align::Right, color, text);
        return false;
    }
    text::draw_in(scene, rect, Align::Right, color, text)
}

/// A row with a text: a link that opens a page, or an action row with a
/// note. The label is at the left in its own width, and the text
/// right-aligned in the rest of the row after one character of space,
/// before the arrow column.
fn draw_link(
    frame: &mut UiFrame,
    row: Rect,
    inner: Rect,
    item: &MenuItem,
    (text, kind): (&str, RowKind),
    color: crate::geom::Color,
    focused: bool,
) {
    let label_w = font::text_width(&item.label).min(inner.w);
    let label_box = Rect::new(inner.x, row.y, label_w, row.h);
    let label_clipped = text::draw_in(&mut frame.scene, label_box, Align::Left, color, &item.label);
    let gap = label_w.saturating_add(font::ADVANCE);
    let text_box = Rect::new(add(inner.x, gap), row.y, inner.w.saturating_sub(gap), row.h);
    let text_clipped = draw_text(&mut frame.scene, text_box, color, text, true);
    push(
        frame,
        item,
        kind,
        row,
        Some(text),
        focused,
        label_clipped || text_clipped,
    );
}

/// An information row: the label at the left in its own width, and the
/// text right-aligned in the rest of the row after one character of space.
/// The text takes the arrow column too: the row has no arrow.
fn draw_info(
    frame: &mut UiFrame,
    row: Rect,
    padded: Rect,
    item: &MenuItem,
    text: &str,
    color: crate::geom::Color,
    focused: bool,
) {
    let label_w = font::text_width(&item.label).min(padded.w);
    let label_box = Rect::new(padded.x, row.y, label_w, row.h);
    let label_clipped = text::draw_in(&mut frame.scene, label_box, Align::Left, color, &item.label);
    let gap = label_w.saturating_add(font::ADVANCE);
    let text_box = Rect::new(
        add(padded.x, gap),
        row.y,
        padded.w.saturating_sub(gap),
        row.h,
    );
    let text_clipped = text::draw_in(&mut frame.scene, text_box, Align::Right, color, text);
    push(
        frame,
        item,
        RowKind::Info,
        row,
        Some(text),
        focused,
        label_clipped || text_clipped,
    );
}

fn push(
    frame: &mut UiFrame,
    item: &MenuItem,
    kind: RowKind,
    rect: Rect,
    value: Option<&str>,
    focused: bool,
    clipped: bool,
) {
    let no_source = matches!(
        item.value,
        SettingValue::Action(_)
            | SettingValue::Page(_)
            | SettingValue::Text(_)
            | SettingValue::Link { .. }
    ) && item.button.is_none();
    frame.tree.push(TreeRow {
        widget: WidgetKind::SettingsList,
        kind: Some(kind),
        label: &item.label,
        value,
        source: (!no_source).then_some(item.source),
        rect,
        focused,
        clipped,
    });
}

fn intent_for(action: UiAction, item: &MenuItem, level: Level) -> Option<Intent> {
    if let SettingValue::Action(id) = item.value {
        let set = item.button.is_some() && item.source != Level::Default;
        return match action {
            UiAction::Accept => Some(Intent::Action(id)),
            UiAction::Menu if set => Some(Intent::ResetValue {
                key: item.key,
                level: item.source,
            }),
            _ => None,
        };
    }
    if !item.scopes.allows(level) {
        return None;
    }
    if action == UiAction::Menu {
        let stored = item.source == level || item.waiting == Some(level);
        return stored.then_some(Intent::ResetValue {
            key: item.key,
            level,
        });
    }
    let value = next_value(action, &item.value)?;
    Some(Intent::SetValue {
        key: item.key,
        level,
        value,
    })
}

fn next_value(action: UiAction, value: &SettingValue) -> Option<Value> {
    let direction = match action {
        UiAction::Left => -1,
        UiAction::Right => 1,
        UiAction::Accept => 0,
        _ => return None,
    };
    match value {
        SettingValue::Toggle(on) => Some(Value::Toggle(!on)),
        SettingValue::Number {
            value,
            min,
            max,
            step,
            ..
        } => {
            if direction == 0 {
                return None;
            }
            let next = step_value(*value, *min, *max, *step, direction);
            (next != *value).then_some(Value::Number(next))
        }
        SettingValue::Choice { index, options } => {
            next_choice(*index, options, direction).map(Value::Choice)
        }
        SettingValue::Action(_)
        | SettingValue::Page(_)
        | SettingValue::Text(_)
        | SettingValue::Link { .. } => None,
    }
}

/// The next option that the player can choose: the one before or after
/// `index` for a `direction` of `-1` or `1`, or the one after it with a wrap
/// to the start for `0`. Options that are not available are skipped.
fn next_choice(index: usize, options: &[ChoiceOption], direction: i64) -> Option<usize> {
    let len = options.len();
    let enabled = |i: &usize| options.get(*i).is_some_and(ChoiceOption::is_enabled);
    let next = match direction {
        -1 if index < len => (0..index).rev().find(enabled),
        1 if index < len => (index + 1..len).find(enabled),
        0 => {
            let start = index.saturating_add(1).min(len);
            (start..len).chain(0..start).find(enabled)
        }
        _ => None,
    }?;
    (next != index).then_some(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_index_at_the_limit_does_not_overflow() {
        let mut l = SettingsList::new(Rect::new(0, 0, 288, 48), 12);
        let mut items = items();
        items[2].value = SettingValue::Choice {
            index: usize::MAX,
            options: vec!["A".into(), "B".into()],
        };
        at(&mut l, 2);
        assert_eq!(
            l.handle(UiAction::Right, &items, Level::Game),
            SettingsEvent::None
        );
        assert_eq!(
            l.handle(UiAction::Left, &items, Level::Game),
            SettingsEvent::None
        );
        assert_eq!(
            l.handle(UiAction::Accept, &items, Level::Game),
            set(3, Value::Choice(0))
        );
    }
    use crate::snapshot::{ActionId, Scopes, SettingKey};

    const ALL: Scopes = Scopes {
        global: true,
        system: true,
        game: true,
    };

    fn item(key: u32, value: SettingValue, source: Level) -> MenuItem {
        MenuItem {
            waiting: None,
            keep_widest: false,
            key: SettingKey(key),
            label: format!("Setting {key}"),
            value,
            source,
            scopes: ALL,
            live: true,
            unavailable: None,
            confirm: None,
            opens_at: None,
            help: String::new(),
            picture: None,
            note: None,
            icon: None,
            pad: None,
            button: None,
            opens: false,
        }
    }

    fn items() -> Vec<MenuItem> {
        vec![
            item(1, SettingValue::Toggle(false), Level::Default),
            item(
                2,
                SettingValue::Number {
                    value: 4,
                    min: 0,
                    max: 5,
                    step: 2,
                    unit: "px".into(),
                },
                Level::Game,
            ),
            item(
                3,
                SettingValue::Choice {
                    index: 1,
                    options: vec!["A".into(), "B".into()],
                },
                Level::System,
            ),
            item(4, SettingValue::Action(ActionId(9)), Level::Default),
        ]
    }

    fn at(list: &mut SettingsList, index: usize) {
        list.select(index, 4);
    }

    fn set(key: u32, value: Value) -> SettingsEvent {
        SettingsEvent::Intent(Intent::SetValue {
            key: SettingKey(key),
            level: Level::Game,
            value,
        })
    }

    #[test]
    fn a_toggle_flips_on_every_press() {
        let mut l = SettingsList::new(Rect::new(0, 0, 288, 48), 12);
        let items = items();
        for action in [UiAction::Left, UiAction::Right, UiAction::Accept] {
            assert_eq!(
                l.handle(action, &items, Level::Game),
                set(1, Value::Toggle(true))
            );
        }
    }

    #[test]
    fn a_number_steps_and_stops_at_the_limits() {
        let mut l = SettingsList::new(Rect::new(0, 0, 288, 48), 12);
        at(&mut l, 1);
        let items = items();
        assert_eq!(
            l.handle(UiAction::Right, &items, Level::Game),
            set(2, Value::Number(5))
        );
        assert_eq!(
            l.handle(UiAction::Left, &items, Level::Game),
            set(2, Value::Number(2))
        );
        assert_eq!(
            l.handle(UiAction::Accept, &items, Level::Game),
            SettingsEvent::None
        );
        let mut at_max = items.clone();
        at_max[1].value = SettingValue::Number {
            value: 5,
            min: 0,
            max: 5,
            step: 2,
            unit: String::new(),
        };
        assert_eq!(
            l.handle(UiAction::Right, &at_max, Level::Game),
            SettingsEvent::None
        );
    }

    #[test]
    fn a_choice_steps_and_accept_wraps() {
        let mut l = SettingsList::new(Rect::new(0, 0, 288, 48), 12);
        at(&mut l, 2);
        let items = items();
        assert_eq!(
            l.handle(UiAction::Right, &items, Level::Game),
            SettingsEvent::None
        );
        assert_eq!(
            l.handle(UiAction::Left, &items, Level::Game),
            set(3, Value::Choice(0))
        );
        assert_eq!(
            l.handle(UiAction::Accept, &items, Level::Game),
            set(3, Value::Choice(0))
        );
    }

    #[test]
    fn a_choice_skips_the_options_that_are_not_available() {
        let mut l = SettingsList::new(Rect::new(0, 0, 288, 48), 12);
        at(&mut l, 2);
        let mut items = items();
        let style = |index| SettingValue::Choice {
            index,
            options: vec![
                ChoiceOption::new("Auto"),
                ChoiceOption::new("Native")
                    .unavailable("Not possible with this screen and video output"),
                ChoiceOption::new("2x"),
                ChoiceOption::new("3x")
                    .unavailable("Not possible with this screen and video output"),
            ],
        };
        items[2].value = style(0);
        assert_eq!(
            l.handle(UiAction::Right, &items, Level::Game),
            set(3, Value::Choice(2))
        );
        items[2].value = style(2);
        assert_eq!(
            l.handle(UiAction::Right, &items, Level::Game),
            SettingsEvent::None
        );
        assert_eq!(
            l.handle(UiAction::Left, &items, Level::Game),
            set(3, Value::Choice(0))
        );
        assert_eq!(
            l.handle(UiAction::Accept, &items, Level::Game),
            set(3, Value::Choice(0))
        );
        items[2].value = SettingValue::Choice {
            index: 0,
            options: vec![
                ChoiceOption::new("Auto"),
                ChoiceOption::new("Native")
                    .unavailable("Not possible with this screen and video output"),
            ],
        };
        assert_eq!(
            l.handle(UiAction::Accept, &items, Level::Game),
            SettingsEvent::None
        );
    }

    #[test]
    fn with_pickers_a_choice_opens_its_options_and_never_steps() {
        let mut l = SettingsList::new(Rect::new(16, 12, 288, 48), 12).with_pickers();
        let items = items();
        at(&mut l, 2);
        assert_eq!(
            l.handle(UiAction::Accept, &items, Level::Game),
            SettingsEvent::Pick(2)
        );
        for action in [UiAction::Left, UiAction::Right] {
            assert_eq!(l.handle(action, &items, Level::Game), SettingsEvent::None);
        }
        assert_eq!(
            l.handle(UiAction::Menu, &items, Level::System),
            SettingsEvent::Intent(Intent::ResetValue {
                key: SettingKey(3),
                level: Level::System
            })
        );
        at(&mut l, 0);
        assert_eq!(
            l.handle(UiAction::Accept, &items, Level::Game),
            set(1, Value::Toggle(true))
        );
        let texts = |list: &SettingsList| {
            let mut frame = UiFrame::new();
            list.draw(&mut frame, &Theme::default(), &items);
            frame
                .scene
                .commands()
                .iter()
                .filter_map(|c| match *c {
                    crate::DrawCommand::Text { span, .. } => {
                        Some(frame.scene.text(span).to_owned())
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        at(&mut l, 2);
        assert!(!texts(&l).iter().any(|t| t == "<" || t == ">"));
        at(&mut l, 1);
        assert!(texts(&l).iter().any(|t| t == "<"));
    }

    #[test]
    fn an_action_runs_on_accept_only() {
        let mut l = SettingsList::new(Rect::new(0, 0, 288, 48), 12);
        at(&mut l, 3);
        let items = items();
        assert_eq!(
            l.handle(UiAction::Accept, &items, Level::Game),
            SettingsEvent::Intent(Intent::Action(ActionId(9)))
        );
        assert_eq!(
            l.handle(UiAction::Right, &items, Level::Game),
            SettingsEvent::None
        );
    }

    #[test]
    fn menu_resets_a_value_set_at_the_edit_level() {
        let mut l = SettingsList::new(Rect::new(0, 0, 288, 48), 12);
        let items = items();
        at(&mut l, 1);
        assert_eq!(
            l.handle(UiAction::Menu, &items, Level::Game),
            SettingsEvent::Intent(Intent::ResetValue {
                key: SettingKey(2),
                level: Level::Game
            })
        );
        assert_eq!(
            l.handle(UiAction::Menu, &items, Level::System),
            SettingsEvent::None
        );
    }

    #[test]
    fn a_level_outside_the_scopes_changes_nothing() {
        let mut l = SettingsList::new(Rect::new(0, 0, 288, 48), 12);
        let mut items = items();
        items[0].scopes = Scopes {
            global: true,
            ..Scopes::default()
        };
        assert_eq!(
            l.handle(UiAction::Accept, &items, Level::Game),
            SettingsEvent::None
        );
        assert_eq!(
            l.handle(UiAction::Accept, &items, Level::Global),
            SettingsEvent::Intent(Intent::SetValue {
                key: SettingKey(1),
                level: Level::Global,
                value: Value::Toggle(true)
            })
        );
    }

    #[test]
    fn navigation_and_back() {
        let mut l = SettingsList::new(Rect::new(0, 0, 288, 48), 12);
        let items = items();
        assert_eq!(
            l.handle(UiAction::Down, &items, Level::Game),
            SettingsEvent::Moved
        );
        assert_eq!(
            l.handle(UiAction::Up, &items, Level::Game),
            SettingsEvent::Moved
        );
        assert_eq!(
            l.handle(UiAction::Up, &items, Level::Game),
            SettingsEvent::None
        );
        assert_eq!(
            l.handle(UiAction::Back, &items, Level::Game),
            SettingsEvent::Back
        );
        assert_eq!(
            l.handle(UiAction::Accept, &[], Level::Game),
            SettingsEvent::None
        );
    }

    #[test]
    fn an_unavailable_row_changes_nothing_and_shows_its_reason() {
        let reason = "Not used on a flat panel";
        let mut items = items();
        for item in &mut items[..3] {
            *item = item.clone().unavailable(reason);
        }
        for pickers in [false, true] {
            let mut l = SettingsList::new(Rect::new(16, 12, 288, 48), 12);
            if pickers {
                l = l.with_pickers();
            }
            for index in 0..3 {
                at(&mut l, index);
                for action in [
                    UiAction::Accept,
                    UiAction::Left,
                    UiAction::Right,
                    UiAction::Menu,
                ] {
                    assert_eq!(
                        l.handle(action, &items, Level::Game),
                        SettingsEvent::None,
                        "{index} {action:?}"
                    );
                }
            }
            assert_eq!(
                l.handle(UiAction::Down, &items, Level::Game),
                SettingsEvent::Moved
            );
            let mut frame = UiFrame::new();
            at(&mut l, 2);
            l.draw(&mut frame, &Theme::default(), &items);
            let rows: Vec<_> = frame
                .tree
                .rows()
                .map(|r| (r.label, r.value, r.clipped))
                .collect();
            assert_eq!(rows[0], ("Setting 1", Some(reason), false));
            assert_eq!(rows[2], ("Setting 3", Some(reason), false));
            let texts: Vec<_> = frame
                .scene
                .commands()
                .iter()
                .filter_map(|c| match *c {
                    crate::DrawCommand::Text { span, .. } => Some(frame.scene.text(span)),
                    _ => None,
                })
                .collect();
            assert!(!texts.contains(&"<"), "no arrows on a disabled row");
            for source in ["Default", "Game", "System"] {
                assert!(!texts.contains(&source), "no source on a disabled row");
            }
        }
    }

    #[test]
    fn a_focused_disabled_row_has_the_look_of_a_focused_disabled_option() {
        let theme = Theme::default();
        let mut items = items();
        items[1] = items[1].clone().unavailable("Not used on a flat panel");
        let mut l = SettingsList::new(Rect::new(16, 12, 288, 48), 12);
        at(&mut l, 1);
        let mut frame = UiFrame::new();
        l.draw(&mut frame, &theme, &items);
        let row = l.list.row_rect(1, 1, false);
        let fills: Vec<_> = frame
            .scene
            .commands()
            .iter()
            .filter_map(|c| match *c {
                crate::DrawCommand::Rect { rect, color } => Some((rect, color)),
                _ => None,
            })
            .collect();
        // One solid bar in the colour of a focused option that cannot be
        // chosen (`List`), and no one-pixel edge: a scanline can hide it.
        assert_eq!(fills, [(row, theme.colors.border)]);
        let mut texts = 0;
        for c in frame.scene.commands() {
            if let crate::DrawCommand::Text { y, color, .. } = *c
                && y >= row.y
                && y < row.y + row.h as i32
            {
                assert_eq!(color, theme.colors.text, "as in the option list");
                texts += 1;
            }
        }
        assert_eq!(texts, 2, "the label and the reason");
        let mut option = UiFrame::new();
        List::new(Rect::new(16, 12, 288, 12), 12).draw(&mut option, &theme, 1, |_| {
            super::super::ListItem {
                accent_detail: false,
                enabled: false,
                ..super::super::ListItem::new("Native")
            }
        });
        assert!(option.scene.commands().iter().any(|c| matches!(
            *c,
            crate::DrawCommand::Rect { color, .. } if color == theme.colors.border
        )));
    }

    #[test]
    fn each_row_has_its_kind_its_hint_and_an_arrow_only_to_open_a_page() {
        let mut items = items();
        items.push(item(
            5,
            SettingValue::Page(crate::snapshot::PageId(3)),
            Level::Default,
        ));
        items.push(items[2].clone().unavailable("Not used on a flat panel"));
        let theme = Theme::default();
        let mut l = SettingsList::new(Rect::new(16, 12, 288, 72), 12).with_pickers();
        let mut frame = UiFrame::new();
        l.draw(&mut frame, &theme, &items);
        let kinds: Vec<_> = frame.tree.rows().map(|r| r.kind).collect();
        assert_eq!(
            kinds,
            [
                Some(RowKind::Value),
                Some(RowKind::Value),
                Some(RowKind::Page),
                Some(RowKind::Action),
                Some(RowKind::Page),
                Some(RowKind::Disabled),
            ]
        );
        // One arrow of four one-pixel columns for each enabled page row, at
        // the right edge of the row inside its padding.
        let arrow_x = 16 + 288 - 4 - 4;
        let arrow_rows: Vec<_> = frame
            .scene
            .commands()
            .iter()
            .filter_map(|c| match *c {
                crate::DrawCommand::Rect { rect, .. } if rect.x == arrow_x && rect.w == 1 => {
                    Some(rect.y)
                }
                _ => None,
            })
            .collect();
        assert_eq!(arrow_rows, [12 + 24 + 2, 12 + 48 + 2]);
        let hints: Vec<_> = (0..items.len())
            .map(|i| {
                l.select(i, items.len());
                l.hint(&items)
            })
            .collect();
        assert_eq!(
            hints,
            [
                HINT_CHANGE,
                HINT_STEP,
                HINT_OPEN,
                HINT_CHOOSE,
                HINT_OPEN,
                ""
            ]
        );
        assert_eq!(l.hint(&[]), "");
        l.select(4, items.len());
        assert_eq!(
            l.handle(UiAction::Accept, &items, Level::Game),
            SettingsEvent::Open(4)
        );
        for action in [UiAction::Left, UiAction::Right, UiAction::Menu] {
            assert_eq!(l.handle(action, &items, Level::Game), SettingsEvent::None);
        }
    }

    #[test]
    fn a_disabled_page_or_action_row_is_dim_with_its_reason_and_no_arrow() {
        let reason = "Scanning...";
        let items = vec![
            item(
                1,
                SettingValue::Page(crate::snapshot::PageId(3)),
                Level::Default,
            )
            .unavailable(reason),
            item(2, SettingValue::Action(ActionId(9)), Level::Default).unavailable(reason),
        ];
        let theme = Theme::default();
        let mut l = SettingsList::new(Rect::new(16, 12, 288, 48), 12).with_pickers();
        let mut frame = UiFrame::new();
        l.draw(&mut frame, &theme, &items);
        let rows: Vec<_> = frame
            .tree
            .rows()
            .map(|r| (r.label, r.value, r.kind))
            .collect();
        assert_eq!(
            rows,
            [
                ("Setting 1", Some(reason), Some(RowKind::Disabled)),
                ("Setting 2", Some(reason), Some(RowKind::Disabled)),
            ]
        );
        let commands = frame.scene.commands();
        assert!(
            !commands.iter().any(
                |c| matches!(*c, crate::DrawCommand::Rect { rect, .. } if rect.x == 16 + 288 - 4 - 4)
            ),
            "no arrow"
        );
        for c in commands {
            if let crate::DrawCommand::Text { y, color, .. } = *c
                && y >= 24
            {
                assert_eq!(color, theme.colors.text_dim, "the unfocused row is dim");
            }
        }
        for index in 0..2 {
            l.select(index, items.len());
            assert_eq!(l.hint(&items), "");
            assert_eq!(
                l.handle(UiAction::Accept, &items, Level::Game),
                SettingsEvent::None
            );
        }
    }

    #[test]
    fn the_value_and_source_columns_line_up_with_the_arrow_column() {
        let mut l = SettingsList::new(Rect::new(16, 12, 288, 48), 12);
        at(&mut l, 1);
        let mut frame = UiFrame::new();
        l.draw(&mut frame, &Theme::default(), &items());
        let right_end = |text: &str| {
            frame
                .scene
                .commands()
                .iter()
                .find_map(|c| match *c {
                    crate::DrawCommand::Text { x, span, .. } if frame.scene.text(span) == text => {
                        Some(x + font::text_width(text) as i32)
                    }
                    _ => None,
                })
                .expect("the text")
        };
        let edge = 16 + 288 - 4 - ARROW_COLUMN_PX as i32;
        for source in ["Default", "Game", "System"] {
            assert_eq!(right_end(source), edge, "{source}");
        }
    }

    #[test]
    fn the_tree_shows_value_and_source() {
        let mut l = SettingsList::new(Rect::new(16, 12, 288, 48), 12);
        at(&mut l, 1);
        let mut frame = UiFrame::new();
        l.draw(&mut frame, &Theme::default(), &items());
        let rows: Vec<_> = frame
            .tree
            .rows()
            .map(|r| (r.label, r.value, r.source, r.focused))
            .collect();
        assert_eq!(
            rows,
            [
                ("Setting 1", Some("Off"), Some(Level::Default), false),
                ("Setting 2", Some("4 px"), Some(Level::Game), true),
                ("Setting 3", Some("B"), Some(Level::System), false),
                ("Setting 4", None, None, false),
            ]
        );
    }

    fn info(key: u32, label: &str, text: &str) -> MenuItem {
        MenuItem::new(SettingKey(key), label, SettingValue::Text(text.to_owned()))
    }

    #[test]
    fn a_link_row_shows_its_text_and_opens_its_page() {
        let theme = Theme::default();
        let page = crate::snapshot::PageId(7);
        let mut items = vec![MenuItem::new(
            SettingKey(1),
            "Player 1",
            SettingValue::Link {
                page,
                text: "USB Joystick (custom)".to_owned(),
            },
        )];
        items[0].scopes = ALL;
        let mut l = SettingsList::new(Rect::new(16, 12, 288, 48), 12);
        assert_eq!(l.kind(&items[0]), RowKind::Page);
        assert_eq!(l.hint(&items), HINT_OPEN);
        assert_eq!(
            l.handle(UiAction::Accept, &items, Level::Global),
            SettingsEvent::Open(0)
        );
        for action in [UiAction::Left, UiAction::Right, UiAction::Menu] {
            assert_eq!(l.handle(action, &items, Level::Global), SettingsEvent::None);
        }
        let mut frame = UiFrame::new();
        l.draw(&mut frame, &theme, &items);
        let rows: Vec<_> = frame
            .tree
            .rows()
            .map(|r| (r.label, r.value, r.source, r.kind, r.clipped))
            .collect();
        assert_eq!(
            rows,
            [(
                "Player 1",
                Some("USB Joystick (custom)"),
                None,
                Some(RowKind::Page),
                false
            )]
        );
        let disabled = items[0].clone().unavailable("Not now");
        assert_eq!(l.kind(&disabled), RowKind::Disabled);
    }

    #[test]
    fn an_information_row_takes_no_input_and_has_no_hint() {
        let mut items = vec![info(1, "Address eth0", "192.168.0.112")];
        // Scopes that would let a value row change or reset.
        items[0].scopes = ALL;
        items[0].source = Level::Game;
        let mut l = SettingsList::new(Rect::new(16, 12, 288, 48), 12).with_pickers();
        assert_eq!(l.kind(&items[0]), RowKind::Info);
        assert_eq!(l.hint(&items), "");
        for action in [
            UiAction::Accept,
            UiAction::Left,
            UiAction::Right,
            UiAction::Menu,
        ] {
            assert_eq!(l.handle(action, &items, Level::Game), SettingsEvent::None);
        }
        let disabled = items[0].clone().unavailable("Not now");
        assert_eq!(l.kind(&disabled), RowKind::Disabled);
    }

    #[test]
    fn an_information_row_shows_its_label_and_its_text_right_aligned() {
        let theme = Theme::default();
        let items = vec![
            info(1, "Address eth0", "192.168.0.112"),
            info(2, "macOS, Linux", "smb://255.255.255.255/share"),
        ];
        let mut l = SettingsList::new(Rect::new(16, 12, 288, 48), 12);
        at(&mut l, 1);
        let mut frame = UiFrame::new();
        l.draw(&mut frame, &theme, &items);
        let rows: Vec<_> = frame
            .tree
            .rows()
            .map(|r| (r.label, r.value, r.source, r.kind, r.focused, r.clipped))
            .collect();
        assert_eq!(
            rows,
            [
                (
                    "Address eth0",
                    Some("192.168.0.112"),
                    None,
                    Some(RowKind::Info),
                    false,
                    false
                ),
                (
                    "macOS, Linux",
                    Some("smb://255.255.255.255/share"),
                    None,
                    Some(RowKind::Info),
                    true,
                    false
                ),
            ]
        );
        // The text ends at the right edge of the padding: the arrow column
        // is free on a row with no arrow.
        let edge = 16 + 288 - 4;
        let mut ends = Vec::new();
        for c in frame.scene.commands() {
            if let crate::DrawCommand::Text { x, span, color, .. } = *c {
                let text = frame.scene.text(span);
                if text.contains('.') {
                    ends.push(x + font::text_width(text) as i32);
                }
                assert_eq!(color, theme.colors.text, "full brightness: {text}");
            }
        }
        assert_eq!(ends, [edge, edge]);
        let fills: Vec<_> = frame
            .scene
            .commands()
            .iter()
            .filter_map(|c| match *c {
                crate::DrawCommand::Rect { rect, color } => Some((rect, color)),
                _ => None,
            })
            .collect();
        assert_eq!(
            fills,
            [(l.list.row_rect(1, 1, false), theme.colors.border)],
            "the focus bar of a row that cannot act, and no arrow"
        );
    }

    #[test]
    fn an_information_row_that_does_not_fit_takes_two_lines_and_shortens_its_text() {
        let long = "smb://a-very-long-host-name-for-this-row.local/share";
        let items = vec![info(1, "macOS, Linux", long)];
        let l = SettingsList::new(Rect::new(16, 12, 288, 48), 12);
        let mut frame = UiFrame::new();
        l.draw(&mut frame, &Theme::default(), &items);
        let row = frame.tree.rows().next().expect("a row");
        assert_eq!(row.rect.h, 24);
        assert!(!row.clipped, "a text with no bound is shortened by rule");
        assert_eq!(row.value, Some(long), "the tree has the whole text");
        let texts: Vec<_> = frame
            .scene
            .commands()
            .iter()
            .filter_map(|c| match *c {
                crate::DrawCommand::Text { span, .. } => Some(frame.scene.text(span)),
                _ => None,
            })
            .collect();
        assert!(texts.contains(&crate::text::ELLIPSIS), "{texts:?}");
    }

    fn texts(frame: &UiFrame) -> Vec<(i32, i32, &str)> {
        frame
            .scene
            .commands()
            .iter()
            .filter_map(|c| match *c {
                crate::DrawCommand::Text { x, y, span, .. } => Some((x, y, frame.scene.text(span))),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_stacked_row_puts_the_source_and_the_value_under_the_label() {
        let l = SettingsList::new(Rect::new(12, 0, 212, 120), 12).with_shape(RowShape::Stacked);
        let mut frame = UiFrame::new();
        l.draw(&mut frame, &Theme::default(), &items());
        let rows: Vec<_> = frame.tree.rows().map(|r| (r.label, r.rect.h)).collect();
        assert_eq!(
            rows,
            [
                ("Setting 1", 24),
                ("Setting 2", 24),
                ("Setting 3", 24),
                ("Setting 4", 12)
            ]
        );
        let t = texts(&frame);
        let line = |text: &str| {
            t.iter()
                .find(|(_, _, s)| *s == text)
                .map(|&(x, y, _)| (x, y))
        };
        assert_eq!(line("Setting 1"), Some((16, 0)));
        assert_eq!(line("Default"), Some((16 + 12, 12)), "the source, indented");
        let (x, y) = line("Off").expect("the value");
        assert_eq!(y, 12);
        assert_eq!(
            x + 18,
            12 + 212 - 4 - ARROW_COLUMN_PX as i32 - 6,
            "right of it: >"
        );
        assert!(
            t.contains(&(x - 6, 12, "<")) && t.contains(&(x + 18, 12, ">")),
            "{t:?}"
        );
        assert!(frame.tree.rows().all(|r| !r.clipped));
    }

    #[test]
    fn a_label_wider_than_its_column_wraps_beside_its_value_on_a_list_of_one_line_rows() {
        let mut items = items();
        items[1].label = "60 Hz games on a PAL TV".into();
        items[2].label = "60 Hz games on a PAL TV".into();
        items[2].unavailable = Some("Only with PAL".into());
        let l = SettingsList::new(Rect::new(16, 0, 288, 120), 12);
        let mut frame = UiFrame::new();
        l.draw(&mut frame, &Theme::default(), &items);
        let rows: Vec<_> = frame.tree.rows().map(|r| (r.label, r.rect.h)).collect();
        assert_eq!(
            rows,
            [
                ("Setting 1", 12),
                ("60 Hz games on a PAL TV", 24),
                ("60 Hz games on a PAL TV", 24),
                ("Setting 4", 12)
            ]
        );
        assert!(frame.tree.rows().all(|r| !r.clipped));
        let t = texts(&frame);
        assert!(
            t.iter().any(|&(_, y, s)| s == "4 px" && y == 12),
            "the value on the first line: {t:?}"
        );
        assert!(
            t.iter().any(|&(_, y, s)| s == "Only with PAL" && y == 36),
            "the reason on the first line: {t:?}"
        );
        for (first, second) in [(12, 24), (36, 48)] {
            let head = t
                .iter()
                .find(|&&(x, y, _)| x == 20 && y == first)
                .expect("the first line of the label");
            let tail = t
                .iter()
                .find(|&&(x, y, _)| x == 20 && y == second)
                .expect("the second line of the label, under the first");
            assert_eq!(format!("{} {}", head.2, tail.2), "60 Hz games on a PAL TV");
        }
    }

    #[test]
    fn a_wrapped_label_starts_both_lines_after_the_icon() {
        let mut items = items();
        for item in &mut items {
            item.icon = Some(crate::icons::Icon::Options);
        }
        items[0].label = "Screen orientation of the cabinet".into();
        let l = SettingsList::new(Rect::new(16, 0, 288, 120), 12).with_labels(LabelRule::Wrap);
        let mut frame = UiFrame::new();
        l.draw(&mut frame, &Theme::default(), &items);
        let t = texts(&frame);
        let x = 20 + ICON_ADVANCE_PX as i32;
        assert!(t.iter().any(|&(tx, y, _)| tx == x && y == 0), "{t:?}");
        assert!(t.iter().any(|&(tx, y, _)| tx == x && y == 12), "{t:?}");
        assert!(t.iter().any(|&(_, y, s)| s == "Off" && y == 0), "{t:?}");
        assert!(frame.tree.rows().all(|r| !r.clipped));
    }

    #[test]
    fn a_stacked_row_that_is_not_available_shows_its_reason_under_the_label() {
        let mut items = items();
        items[0].unavailable = Some("Not used on a flat panel".into());
        let l = SettingsList::new(Rect::new(12, 0, 212, 120), 12).with_shape(RowShape::Stacked);
        let mut frame = UiFrame::new();
        l.draw(&mut frame, &Theme::default(), &items);
        let t = texts(&frame);
        let reason = t
            .iter()
            .find(|(_, _, s)| *s == "Not used on a flat panel")
            .expect("the reason");
        assert_eq!(reason.1, 12);
        assert_eq!(
            reason.0 + 24 * 6,
            12 + 212 - 4,
            "right-aligned to the padding"
        );
        assert!(!frame.tree.rows().any(|r| r.clipped));
    }

    #[test]
    fn an_information_row_too_long_for_one_line_takes_two() {
        let mut row = item(
            1,
            SettingValue::Text("None (no cable or no network)".into()),
            Level::Default,
        );
        row.label = "Address".into();
        let one = SettingsList::new(Rect::new(16, 0, 284, 48), 12);
        let narrow = SettingsList::new(Rect::new(12, 0, 212, 48), 12);
        for (list, height) in [(one, 12), (narrow, 24)] {
            let mut frame = UiFrame::new();
            list.draw(&mut frame, &Theme::default(), std::slice::from_ref(&row));
            let drawn = frame.tree.focused().expect("one row");
            assert_eq!((drawn.rect.h, drawn.clipped), (height, false));
        }
    }

    /// The longest rows of the BIOS sets of Naomi and Atomiswave keep one
    /// line on a list as wide as a landscape page, and on a list narrower
    /// than a portrait page.
    #[test]
    fn a_row_of_a_bios_set_takes_one_line_in_both_forms() {
        for (label, text) in [
            ("Atomiswave", "Missing: awbios.zip"),
            ("Naomi", "Missing: hod2bios.zip"),
        ] {
            let mut row = item(1, SettingValue::Text(text.into()), Level::Default);
            row.label = label.into();
            let wide = SettingsList::new(Rect::new(16, 0, 284, 48), 12);
            let narrow =
                SettingsList::new(Rect::new(12, 0, 200, 48), 12).with_shape(RowShape::Stacked);
            for list in [wide, narrow] {
                let mut frame = UiFrame::new();
                list.draw(&mut frame, &Theme::default(), std::slice::from_ref(&row));
                let drawn = frame.tree.focused().expect("one row");
                assert_eq!((drawn.rect.h, drawn.clipped), (12, false), "{label} {text}");
            }
        }
    }
}
