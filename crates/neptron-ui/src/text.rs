//! Text layout with the built-in font: fitting into a box, alignment and
//! word wrap. Nothing here allocates.

use core::fmt;

use crate::font;
use crate::geom::{Color, Rect};
use crate::scene::UiScene;
use crate::snapshot::{ChoiceOption, SettingValue};

/// The text drawn after text that the layout cut.
pub const ELLIPSIS: &str = "...";

/// Horizontal alignment in a box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Align {
    /// Against the left edge.
    #[default]
    Left,
    /// In the middle. An odd spare pixel goes to the right.
    Center,
    /// Against the right edge.
    Right,
}

/// The part of a text that fits into a width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fit<'a> {
    /// The characters to draw.
    pub shown: &'a str,
    /// True when [`ELLIPSIS`] follows `shown`.
    pub ellipsis: bool,
    /// True when `shown` is not the whole text.
    pub clipped: bool,
}

/// Cuts `text` to fit `width_px`. A cut text ends with [`ELLIPSIS`] when
/// the width has room for it; spaces and full stops before the ellipsis
/// are dropped, so a text that already holds an ellipsis never shows two.
pub fn fit(text: &str, width_px: u32) -> Fit<'_> {
    let room = font::chars_in(width_px);
    let count = text.chars().count();
    if count <= room {
        return Fit {
            shown: text,
            ellipsis: false,
            clipped: false,
        };
    }
    let dots = ELLIPSIS.len();
    let (keep, ellipsis) = if room >= dots {
        (room - dots, true)
    } else {
        (room, false)
    };
    let shown = prefix(text, keep);
    Fit {
        shown: if ellipsis {
            shown.trim_end_matches([' ', '.'])
        } else {
            shown
        },
        ellipsis,
        clipped: true,
    }
}

/// Draws `text` in `rect`, cut to fit, aligned, and centred vertically.
/// Returns true when the text was cut.
pub fn draw_in(scene: &mut UiScene, rect: Rect, align: Align, color: Color, text: &str) -> bool {
    let fitted = fit(text, rect.w);
    let dots = if fitted.ellipsis {
        font::text_width(ELLIPSIS)
    } else {
        0
    };
    let width = font::text_width(fitted.shown).saturating_add(dots);
    let spare = rect.w.saturating_sub(width);
    let dx = match align {
        Align::Left => 0,
        Align::Center => spare / 2,
        Align::Right => spare,
    };
    let x = offset(rect.x, dx);
    let y = offset(rect.y, rect.h.saturating_sub(font::GLYPH_HEIGHT) / 2);
    scene.text_run(x, y, color, fitted.shown);
    if fitted.ellipsis {
        let after = offset(x, font::text_width(fitted.shown));
        scene.text_run(after, y, color, ELLIPSIS);
    }
    fitted.clipped
}

/// Draws `text` in `rect` as [`draw_in`] does, shortened with
/// [`ELLIPSIS`] when it does not fit. The shortening is the rule for a text
/// that shows whole in another place, or that has no bound, so it is not a
/// fault: the result says nothing about it.
pub fn draw_short(scene: &mut UiScene, rect: Rect, align: Align, color: Color, text: &str) {
    draw_in(scene, rect, align, color, text);
}

/// Draws `text` wrapped on up to `lines` lines, `line_px` apart, from
/// `first`, the box of the first line. Text left after the last line is
/// cut there with [`ELLIPSIS`]. Returns true when text was cut.
pub fn draw_lines(
    scene: &mut UiScene,
    first: Rect,
    lines: u32,
    line_px: u32,
    color: Color,
    text: &str,
) -> bool {
    let last = lines.max(1) - 1;
    let mut parts = wrap(text, first.w);
    for line in 0..=last {
        let rect = Rect::new(
            first.x,
            offset(first.y, line.saturating_mul(line_px)),
            first.w,
            first.h,
        );
        let Some(part) = parts.next() else {
            return false;
        };
        if line == last {
            let rest = text.get(offset_in(text, part)..).unwrap_or(part);
            return draw_in(scene, rect, Align::Left, color, rest.trim_end());
        }
        draw_in(scene, rect, Align::Left, color, part);
    }
    false
}

/// The byte offset of `part`, a slice of `text`, in `text`.
fn offset_in(text: &str, part: &str) -> usize {
    (part.as_ptr() as usize)
        .saturating_sub(text.as_ptr() as usize)
        .min(text.len())
}

/// Splits `text` into lines of at most `width_px`, at spaces where it can
/// and inside a word where it must. A `\n` always ends a line. Each line is
/// a slice of `text` without the spaces at its end. A line that starts
/// after a `\n` keeps its leading spaces, so a message can indent a line;
/// a line that starts after a break at a space does not.
pub fn wrap(text: &str, width_px: u32) -> Wrap<'_> {
    Wrap {
        rest: text,
        room: font::chars_in(width_px).max(1),
        after_space: false,
    }
}

/// The lines of [`wrap`].
#[derive(Clone, Debug)]
pub struct Wrap<'a> {
    rest: &'a str,
    room: usize,
    after_space: bool,
}

impl<'a> Iterator for Wrap<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<&'a str> {
        if self.rest.trim_start_matches(' ').is_empty() {
            return None;
        }
        let rest = if self.after_space {
            self.rest.trim_start_matches(' ')
        } else {
            self.rest
        };
        let (line, next, at_newline) = take_line(rest, self.room);
        self.rest = next;
        self.after_space = !at_newline;
        Some(line.trim_end_matches(' '))
    }
}

/// A short text in a fixed buffer, for formatted values that must not
/// allocate. Text past the capacity is dropped at a character boundary.
#[derive(Clone, Copy, Debug)]
pub struct StackText<const N: usize> {
    bytes: [u8; N],
    len: usize,
    /// True once [`StackText::push_cut`] cut a text: it ends with an
    /// ellipsis and takes nothing more.
    cut: bool,
}

impl<const N: usize> StackText<N> {
    /// An empty text.
    pub const fn new() -> Self {
        Self {
            bytes: [0; N],
            len: 0,
            cut: false,
        }
    }

    /// The text.
    pub fn as_str(&self) -> &str {
        // Only whole characters are copied in, so the bytes are UTF-8.
        core::str::from_utf8(self.bytes.get(..self.len).unwrap_or(&[])).unwrap_or("")
    }

    /// Removes the text.
    pub fn clear(&mut self) {
        self.len = 0;
        self.cut = false;
    }

    /// Appends `text` and returns true when it fits. Else returns false and
    /// ends the text with [`ELLIPSIS`], so a text that lost anything always
    /// ends with it: the text keeps the longest head of itself and `text`
    /// that leaves room for the ellipsis, cut at a character boundary, and
    /// replaces its own tail when that is needed. A text that is cut takes
    /// nothing more. With room for less than the ellipsis it is emptied.
    pub fn push_cut(&mut self, text: &str) -> bool {
        if self.cut {
            return false;
        }
        if text.len() <= N.saturating_sub(self.len) {
            // `StackText` never fails; the text fits.
            let _ = fmt::Write::write_str(self, text);
            return true;
        }
        self.cut = true;
        let Some(keep) = N.checked_sub(ELLIPSIS.len()) else {
            self.len = 0;
            return false;
        };
        if self.len > keep {
            let mut end = keep;
            while !self.as_str().is_char_boundary(end) {
                end -= 1;
            }
            self.len = end;
        } else {
            let mut end = (keep - self.len).min(text.len());
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            // The head fits in `keep`; `StackText` never fails.
            let _ = fmt::Write::write_str(self, text.get(..end).unwrap_or(""));
        }
        // The ellipsis fits in the room that `keep` leaves.
        let _ = fmt::Write::write_str(self, ELLIPSIS);
        false
    }
}

impl<const N: usize> PartialEq for StackText<N> {
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

impl<const N: usize> Eq for StackText<N> {}

impl<const N: usize> Default for StackText<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> fmt::Write for StackText<N> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for c in s.chars() {
            let mut utf8 = [0; 4];
            let encoded = c.encode_utf8(&mut utf8).as_bytes();
            let end = self.len + encoded.len();
            let Some(slot) = self.bytes.get_mut(self.len..end) else {
                return Ok(());
            };
            slot.copy_from_slice(encoded);
            self.len = end;
        }
        Ok(())
    }
}

/// The text that shows a setting value. A number goes into `buf`.
pub fn value_text<'a, const N: usize>(
    value: &'a SettingValue,
    buf: &'a mut StackText<N>,
) -> &'a str {
    match value {
        SettingValue::Toggle(true) => "On",
        SettingValue::Toggle(false) => "Off",
        SettingValue::Number { value, unit, .. } => {
            buf.clear();
            // `StackText` never returns an error; it drops what does not fit.
            let _ = if unit.is_empty() {
                fmt::Write::write_fmt(buf, format_args!("{value}"))
            } else {
                fmt::Write::write_fmt(buf, format_args!("{value} {unit}"))
            };
            buf.as_str()
        }
        SettingValue::Choice { index, options } => {
            options.get(*index).map_or("?", ChoiceOption::value_text)
        }
        SettingValue::Text(text) | SettingValue::Link { text, .. } => text,
        SettingValue::Action(_) | SettingValue::Page(_) => "",
    }
}

fn prefix(text: &str, chars: usize) -> &str {
    match text.char_indices().nth(chars) {
        Some((at, _)) => text.get(..at).unwrap_or(text),
        None => text,
    }
}

/// The first line of `text` that fits `room` characters, the text after
/// it, and true when a `\n` ended the line. A space that [`binds`] a
/// number to its unit is no place for a break.
fn take_line(text: &str, room: usize) -> (&str, &str, bool) {
    let mut last_space = None;
    for (count, (at, c)) in text.char_indices().enumerate() {
        if c == '\n' {
            return (&text[..at], &text[at + 1..], true);
        }
        let breaks = c == ' ' && !binds(text, at);
        if count == room {
            if breaks {
                return (&text[..at], &text[at..], false);
            }
            return match last_space {
                Some(space) => (&text[..space], &text[space..], false),
                None => (&text[..at], &text[at..], false),
            };
        }
        if breaks {
            last_space = Some(at);
        }
    }
    (text, "", false)
}

/// The unit words that stay on the line of their number.
const UNITS: [&str; 6] = ["s", "Hz", "kHz", "%", "px", "ms"];

/// The words that stay on the line of the number after them: the place of
/// an error in a file, `(line 7)`.
const BEFORE_NUMBER: [&str; 1] = ["(line"];

/// True when the space at byte `at` of `text` stands between a digit and
/// a unit of [`UNITS`] (`10 s`, `59.94 Hz`), or between a word of
/// [`BEFORE_NUMBER`] and a digit (`(line 7)`). A unit ends at the end of
/// the text or before a character that is not a letter or a digit; a word
/// starts at the start of the text or after a space.
fn binds(text: &str, at: usize) -> bool {
    let head = text.get(..at).unwrap_or("");
    let after = text.get(at + 1..).unwrap_or("");
    let digit_before = head.chars().next_back().is_some_and(|c| c.is_ascii_digit());
    let unit_after = UNITS.iter().any(|unit| {
        after
            .strip_prefix(unit)
            .is_some_and(|rest| rest.chars().next().is_none_or(|c| !c.is_alphanumeric()))
    });
    let word_before = BEFORE_NUMBER.iter().any(|word| {
        head.strip_suffix(word)
            .is_some_and(|rest| rest.is_empty() || rest.ends_with(' '))
    });
    let digit_after = after.chars().next().is_some_and(|c| c.is_ascii_digit());
    (digit_before && unit_after) || (word_before && digit_after)
}

fn offset(x: i32, by: u32) -> i32 {
    i32::try_from(i64::from(x) + i64::from(by)).unwrap_or(i32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_after_an_ellipsis_shows_one_ellipsis() {
        let cut = fit("Pro Contr... (away)", font::text_width("Pro Contr......"));
        assert_eq!((cut.shown, cut.ellipsis), ("Pro Contr", true));
    }

    #[test]
    fn push_cut_replaces_the_tail_when_a_full_text_drops_more() {
        let mut text = StackText::<9>::new();
        assert!(text.push_cut("abcdefgh"));
        assert!(!text.push_cut(" > "));
        assert_eq!(text.as_str(), "abcdef...");
        let mut exact = StackText::<9>::new();
        assert!(exact.push_cut("abcdefghi"), "a text that fills it exactly");
        assert!(!exact.push_cut("j"));
        assert_eq!(exact.as_str(), "abcdef...");
        let mut wide = StackText::<9>::new();
        assert!(wide.push_cut("abcd\u{e9}\u{e9}"));
        assert!(!wide.push_cut("xy"));
        assert_eq!(
            wide.as_str(),
            "abcd\u{e9}...",
            "a cut on a character boundary"
        );
    }

    #[test]
    fn push_cut_ends_a_text_that_does_not_fit_with_an_ellipsis() {
        let mut text = StackText::<9>::new();
        assert!(text.push_cut("abc"));
        assert!(!text.push_cut("\u{e9}\u{e9}\u{e9}\u{e9}"));
        // 6 bytes are free: 3 for the ellipsis, and the second 2-byte
        // character does not fit in the 3 before it.
        assert_eq!(text.as_str(), "abc\u{e9}...");
        assert!(!text.push_cut("x"), "a full text takes nothing");
        assert_eq!(text.as_str(), "abc\u{e9}...");
        let mut tiny = StackText::<2>::new();
        assert!(!tiny.push_cut("abc"));
        assert_eq!(tiny.as_str(), "");
    }
    use core::fmt::Write;

    #[test]
    fn short_text_is_not_cut() {
        let f = fit("Home", 24);
        assert_eq!((f.shown, f.ellipsis, f.clipped), ("Home", false, false));
    }

    #[test]
    fn long_text_ends_with_an_ellipsis() {
        let f = fit("Super Mario World", 60);
        assert_eq!((f.shown, f.ellipsis, f.clipped), ("Super M", true, true));
    }

    #[test]
    fn no_space_comes_before_the_ellipsis() {
        let f = fit("Ganbare Goemon", 66);
        assert_eq!((f.shown, f.ellipsis, f.clipped), ("Ganbare", true, true));
        assert_eq!(fit("a          b", 36).shown, "a");
    }

    #[test]
    fn a_tiny_box_cuts_without_an_ellipsis() {
        let f = fit("Hello", 12);
        assert_eq!((f.shown, f.ellipsis, f.clipped), ("He", false, true));
        assert_eq!(fit("Hello", 0).shown, "");
    }

    #[test]
    fn cutting_respects_character_boundaries() {
        let f = fit("\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}", 24);
        assert_eq!(f.shown, "\u{e9}");
    }

    #[test]
    fn alignment_moves_the_run() {
        let rect = Rect::new(10, 20, 60, 16);
        for (align, x) in [
            (Align::Left, 10),
            (Align::Center, 10 + 21),
            (Align::Right, 10 + 42),
        ] {
            let mut scene = UiScene::new();
            assert!(!draw_in(&mut scene, rect, align, Color::WHITE, "abc"));
            let Some(crate::DrawCommand::Text { x: got, y, .. }) =
                scene.commands().first().copied()
            else {
                panic!("no text");
            };
            assert_eq!((got, y), (x, 22), "{align:?}");
        }
    }

    #[test]
    fn a_cut_text_draws_the_ellipsis_after_it() {
        let mut scene = UiScene::new();
        assert!(draw_in(
            &mut scene,
            Rect::new(0, 0, 36, 10),
            Align::Left,
            Color::WHITE,
            "abcdefgh"
        ));
        let texts: Vec<_> = scene
            .commands()
            .iter()
            .filter_map(|c| match *c {
                crate::DrawCommand::Text { x, span, .. } => Some((x, scene.text(span))),
                _ => None,
            })
            .collect();
        assert_eq!(texts, [(0, "abc"), (18, "...")]);
    }

    #[test]
    fn wrap_breaks_at_spaces() {
        let lines: Vec<_> = wrap("Keep this video mode? It reverts soon.", 60).collect();
        assert_eq!(
            lines,
            ["Keep this", "video", "mode? It", "reverts", "soon."]
        );
    }

    #[test]
    fn wrap_breaks_long_words_and_newlines() {
        let lines: Vec<_> = wrap("abcdefghijkl\nxy", 30).collect();
        assert_eq!(lines, ["abcde", "fghij", "kl", "xy"]);
        assert_eq!(wrap("", 30).count(), 0);
        assert_eq!(wrap("a\n\nb", 30).collect::<Vec<_>>(), ["a", "", "b"]);
    }

    #[test]
    fn a_number_and_its_unit_stay_on_one_line() {
        for (text, width, lines) in [
            ("back in 10 s.", 54, ["back in", "10 s."].as_slice()),
            ("rate 59.94 Hz now", 66, &["rate", "59.94 Hz", "now"]),
            ("line 15.73 kHz", 60, &["line", "15.73 kHz"]),
            ("speed 16 % less", 48, &["speed", "16 %", "less"]),
            ("move 12 px", 48, &["move", "12 px"]),
            ("wait 40 ms", 48, &["wait", "40 ms"]),
        ] {
            assert_eq!(wrap(text, width).collect::<Vec<_>>(), lines, "{text:?}");
        }
        assert_eq!(
            wrap("over 10 sets", 42).collect::<Vec<_>>(),
            ["over 10", "sets"]
        );
    }

    #[test]
    fn the_line_of_an_error_stays_with_its_number() {
        assert_eq!(
            wrap("Fix it first (line 7).", 114).collect::<Vec<_>>(),
            ["Fix it first", "(line 7)."]
        );
        assert_eq!(
            wrap("a line 7 here", 36).collect::<Vec<_>>(),
            ["a line", "7 here"],
            "only the form in brackets binds"
        );
    }

    #[test]
    fn draw_short_draws_as_draw_in() {
        let rect = Rect::new(0, 0, 36, 12);
        let mut short = UiScene::new();
        draw_short(&mut short, rect, Align::Left, Color::WHITE, "abcdefgh");
        let mut cut = UiScene::new();
        assert!(draw_in(
            &mut cut,
            rect,
            Align::Left,
            Color::WHITE,
            "abcdefgh"
        ));
        assert_eq!(short, cut);
    }

    #[test]
    fn a_line_after_a_newline_keeps_its_indent() {
        let lines: Vec<_> = wrap("Folders:\n  roms/nes  roms/snes", 300).collect();
        assert_eq!(lines, ["Folders:", "  roms/nes  roms/snes"]);
        let lines: Vec<_> = wrap("  one two three", 60).collect();
        assert_eq!(lines, ["  one two", "three"]);
        assert_eq!(wrap("a\n   ", 60).collect::<Vec<_>>(), ["a"]);
    }

    #[test]
    fn stack_text_drops_what_does_not_fit() {
        let mut t = StackText::<5>::new();
        write!(t, "ab\u{e9}cd").expect("never fails");
        assert_eq!(t.as_str(), "ab\u{e9}c");
        t.clear();
        assert_eq!(t.as_str(), "");
    }

    #[test]
    fn values_as_text() {
        let mut buf = StackText::<32>::new();
        assert_eq!(value_text(&SettingValue::Toggle(true), &mut buf), "On");
        let number = SettingValue::Number {
            value: -3,
            min: -10,
            max: 10,
            step: 1,
            unit: "px".into(),
        };
        assert_eq!(value_text(&number, &mut buf), "-3 px");
        let choice = SettingValue::Choice {
            index: 1,
            options: vec!["Auto".into(), "60 Hz".into()],
        };
        assert_eq!(value_text(&choice, &mut buf), "60 Hz");
        let broken = SettingValue::Choice {
            index: 7,
            options: Vec::new(),
        };
        assert_eq!(value_text(&broken, &mut buf), "?");
    }
}
