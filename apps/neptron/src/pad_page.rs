//! The page of a controller: its actions, and a row for each letter with
//! its place and its input, from the map that the input source reads.

use neptron_input::{
    CONTROL_KEYS, ControllerKind, MapKind, PadFacts, PadLayout, PadMap, PadTest, RawReads,
    RawState, RosterEntry, Watched,
};
use neptron_types::Control;
use neptron_ui::icons::Icon;
use neptron_ui::snapshot::{
    ActionId, MenuItem, PadControl, PadDrawing, PadPage, PadRow, PageId, SettingKey, SettingValue,
    SettingsPage,
};

use crate::pad_map_view::pad_letter;
use crate::pad_test_view::{input_text, letter_name, live_drawing};
use crate::pages::{ACTION_KEY_BASE, fit_name, pad_note};

/// The page of the controller on port 0. The ports that follow have the
/// next ids.
pub const PAD_PAGE_FIRST: u32 = 0x0100;

/// The action of `Map buttons` on the page of port 0. The ports that
/// follow have the next ids.
pub const MAP_BUTTONS_FIRST: u32 = 0x0100;

/// The action of `Reset layout` on the page of port 0. The ports that
/// follow have the next ids.
pub const RESET_LAYOUT_FIRST: u32 = 0x0110;

/// The action id of `Test controller` on the page of the controller on
/// port 0; port `n` adds `n`.
pub const TEST_FIRST: u32 = 0x0120;

/// The action of `Kind` on the page of port 0. The ports that follow have
/// the next ids.
pub const KIND_FIRST: u32 = 0x0130;

/// The action of the row of the first control of [`CONTROL_KEYS`] on the
/// page of port 0. The controls that follow have the next ids, and each
/// port adds [`CHANGES_PER_PORT`].
pub const CHANGE_FIRST: u32 = 0x1000;

/// The action ids of the control rows of one port.
const CHANGES_PER_PORT: u32 = 0x20;

/// The label of the row that opens the test of the controller.
pub const TEST_LABEL: &str = "Test controller";

/// The label of the row that opens the kind picker.
pub const KIND_LABEL: &str = "Kind";

/// Where the layout of a pad comes from when NEPTRON knows it.
pub const BUILT_IN: &str = "built-in";

/// The label of the row that starts the guided mapping.
pub const MAP_BUTTONS_LABEL: &str = "Map buttons";

/// The label of the row that removes the map of the player.
pub const RESET_LAYOUT_LABEL: &str = "Reset layout";

/// Why the actions of the page are disabled in a game: the mapping runs
/// only in the game list.
pub const NOT_IN_GAME: &str = "Not during a game";

/// Why the actions of the page are disabled when the port has no pad.
pub const NO_CONTROLLER: &str = "No controller";

/// Why the actions of the page are disabled when the file of the layouts
/// is damaged: a new layout could not be kept.
pub const FILE_LOCKED: &str = "File cannot be written";

/// Why `Reset layout` is disabled for a pad with no map of the player.
pub const ALREADY_DEFAULT: &str = "Already default";

/// The input of a letter with none.
const NO_INPUT: &str = "None";

/// The most characters of the name of a pad on the page and in its
/// mapping.
pub const MAPPING_NAME_MAX_CHARS: usize = 28;

/// What a row of the page of a controller asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadAction {
    /// Start the guided mapping of the pad on this port.
    MapButtons(u8),
    /// Remove the map of the player of the pad on this port.
    Reset(u8),
    /// Open the test of the pad on this port.
    Test(u8),
    /// Open the kind picker of the pad on this port.
    Kind(u8),
    /// Change the input of this control of the pad on this port.
    Change(u8, Control),
}

/// A present pad and what the app knows of it, for its page.
#[derive(Debug, Clone, Copy)]
pub struct PageOf<'a> {
    /// Its entry in the roster.
    pub entry: &'a RosterEntry,
    /// The map that reads it now.
    pub map: PadMap,
    /// Its kind.
    pub kind: ControllerKind,
    /// What the backend knows of it.
    pub facts: PadFacts,
}

/// The page of the controller on `port`.
pub fn pad_page(port: u8) -> PageId {
    PageId(PAD_PAGE_FIRST + u32::from(port))
}

/// The port of the page of a controller, or `None` for another page.
pub fn port_of_page(page: PageId) -> Option<u8> {
    let port = page.0.checked_sub(PAD_PAGE_FIRST)?;
    u8::try_from(port)
        .ok()
        .filter(|p| *p < neptron_input::MAX_PORTS)
}

/// The action of a row of the page of a controller, or `None` for another
/// action.
pub fn pad_action(id: ActionId) -> Option<PadAction> {
    let port = |first: u32| {
        id.0.checked_sub(first)
            .and_then(|p| u8::try_from(p).ok())
            .filter(|p| *p < neptron_input::MAX_PORTS)
    };
    port(MAP_BUTTONS_FIRST)
        .map(PadAction::MapButtons)
        .or_else(|| port(RESET_LAYOUT_FIRST).map(PadAction::Reset))
        .or_else(|| port(TEST_FIRST).map(PadAction::Test))
        .or_else(|| port(KIND_FIRST).map(PadAction::Kind))
        .or_else(|| change_of(id))
}

fn change_of(id: ActionId) -> Option<PadAction> {
    let n = id.0.checked_sub(CHANGE_FIRST)?;
    let port = u8::try_from(n / CHANGES_PER_PORT).ok()?;
    let index = usize::try_from(n % CHANGES_PER_PORT).ok()?;
    let (control, _) = CONTROL_KEYS.get(index)?;
    (port < neptron_input::MAX_PORTS).then_some(PadAction::Change(port, *control))
}

fn change_id(port: u8, control: Control) -> Option<ActionId> {
    let index = CONTROL_KEYS.iter().position(|(c, _)| *c == control)?;
    let index = u32::try_from(index).ok()?;
    Some(ActionId(
        CHANGE_FIRST + u32::from(port) * CHANGES_PER_PORT + index,
    ))
}

/// The page of the controller on a port, titled `label` (`Player 1`):
/// `Test controller`, `Kind`, `Map buttons`, `Reset layout`, and a row for
/// each control with its place and its input, an action that changes it.
/// `pad` is the present pad of the port, `None` for no pad. The test needs
/// only a pad. In a game, and when the file of the layouts cannot be
/// written (`writable` false), the other actions are disabled and the rows
/// of the controls only inform.
pub fn pad_page_rows(
    page: PageId,
    label: &str,
    pad: Option<&PageOf<'_>>,
    (in_game, writable): (bool, bool),
) -> SettingsPage {
    let port = port_of_page(page).unwrap_or_default();
    let id = |first: u32| ActionId(first + u32::from(port));
    let disabled = |row: MenuItem, reason: Option<&str>| match reason {
        Some(reason) => row.unavailable(reason),
        None => row,
    };
    let reason = match (pad, in_game, writable) {
        (None, _, _) => Some(NO_CONTROLLER),
        (Some(_), true, _) => Some(NOT_IN_GAME),
        (Some(_), false, false) => Some(FILE_LOCKED),
        (Some(_), false, true) => None,
    };
    let mut kind = action(60, KIND_LABEL, id(KIND_FIRST))
        .with_icon(Icon::Layout)
        .with_arrow();
    if let Some(pad) = pad {
        kind = kind.with_note(pad.kind.label());
    }
    let map_buttons =
        action(62, MAP_BUTTONS_LABEL, id(MAP_BUTTONS_FIRST)).with_icon(Icon::MapButtons);
    let reset = action(63, RESET_LAYOUT_LABEL, id(RESET_LAYOUT_FIRST))
        .with_icon(Icon::Undo)
        .with_confirm(
            "Reset the layout?",
            "Your layout of this model is removed. The default layout comes back.",
            "Resetting...",
        );
    let mine = pad.is_some_and(|p| p.entry.map == MapKind::Player);
    let mut rows = vec![
        test_row(port, pad.is_some()),
        disabled(kind, reason),
        disabled(map_buttons, reason),
        disabled(reset, reason.or((!mine).then_some(ALREADY_DEFAULT))),
    ];
    if let Some(pad) = pad {
        let changes = reason.is_none() && base_map(&pad.map, &pad.facts).is_some();
        for (control, n) in page_controls(pad.kind).into_iter().zip(64..) {
            rows.push(control_row(n, port, control, pad, changes));
        }
    }
    SettingsPage::new(page, label, rows)
}

/// The row that opens the test of the pad on `port`. It needs only a pad:
/// with none (`present` false) it is disabled.
pub fn test_row(port: u8, present: bool) -> MenuItem {
    let id = ActionId(TEST_FIRST + u32::from(port));
    let row = action(59, TEST_LABEL, id).with_icon(Icon::Joystick);
    if present {
        row
    } else {
        row.unavailable(NO_CONTROLLER)
    }
}

/// The head of the page: the name of the pad, where its layout comes from,
/// and its drawing with nothing held.
pub fn pad_page_head(page: PageId, pad: &PageOf<'_>) -> PadPage {
    let name = fit_name(&pad.entry.pad.name, MAPPING_NAME_MAX_CHARS);
    let layout = format!("Layout: {}", layout_text(pad.entry.map));
    PadPage::new(page, &name, &layout, rest_drawing(pad))
}

/// The map that a change of one control starts from: the raw inputs that
/// read the pad now. `None` for a pad with a known map whose raw inputs the
/// backend does not give.
pub fn base_map(map: &PadMap, facts: &PadFacts) -> Option<neptron_input::PlayerMap> {
    match map {
        PadMap::Known => facts.raw_map,
        _ => Some(neptron_input::test_bindings(map)),
    }
}

/// The controls of the page of a pad of `kind`, in order: the places of
/// the kind, then the letters with no place, then the sticks. The kind
/// `Other` has the order of the guided mapping.
fn page_controls(kind: ControllerKind) -> Vec<Control> {
    let mut controls: Vec<Control> = kind.places().iter().map(|p| p.letter).collect();
    for control in neptron_input::guided_steps(ControllerKind::Other) {
        if !controls.contains(control) {
            controls.push(*control);
        }
    }
    controls
}

fn control_row(n: u32, port: u8, control: Control, pad: &PageOf<'_>, changes: bool) -> MenuItem {
    let name = letter_name(control);
    let place = place_title(pad.kind, control);
    let mut input =
        input_text(control, &pad.map, &pad.facts).unwrap_or_else(|| NO_INPUT.to_owned());
    if says_the_same(&input, &place) || says_the_same(&input, name) {
        input.clear();
    }
    let row = match change_id(port, control).filter(|_| changes) {
        Some(id) => action(n, name, id).with_note(input),
        None => MenuItem::new(
            SettingKey(ACTION_KEY_BASE + n),
            name,
            SettingValue::Text(input),
        ),
    };
    row.with_pad(PadRow {
        control: match pad_letter(control) {
            Some(letter) => PadControl::Letter(letter),
            None if matches!(control, Control::LeftX | Control::LeftY) => PadControl::LeftStick,
            None => PadControl::RightStick,
        },
        place,
    })
}

/// The place of `control` with a capital first letter. Empty with no
/// place, and for a place with the name of the letter.
fn place_title(kind: ControllerKind, control: Control) -> String {
    let Some(place) = kind.place(control) else {
        return String::new();
    };
    if place.name == letter_name(control) {
        return String::new();
    }
    let mut chars = place.name.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// True when the name of an input says what `text` says: `Left shoulder`
/// and `L shoulder`, `Start button` and `Start`.
fn says_the_same(input: &str, text: &str) -> bool {
    let short = input
        .replace("Left shoulder", "L shoulder")
        .replace("Right shoulder", "R shoulder");
    let short = short.strip_suffix(" button").unwrap_or(&short);
    short.eq_ignore_ascii_case(text)
}

/// The drawing of the pad with nothing held, until its first live state.
fn rest_drawing(pad: &PageOf<'_>) -> PadDrawing {
    let layout = pad
        .facts
        .layout
        .unwrap_or(PadLayout::Joystick(neptron_input::JoystickCounts::default()));
    let counts = layout.counts();
    let watched = Watched {
        layout,
        map: pad.map,
        state: RawState::new(RawReads::clamped(counts.buttons, counts.hats, counts.axes)),
    };
    let mut model = PadTest::new(0);
    // The first state never ends a test.
    let _ = model.update(&watched, 0);
    live_drawing(&model, pad.kind, 0)
}

/// `built-in` for a layout that NEPTRON knows, else the [`pad_note`] of
/// the Input panel.
fn layout_text(map: MapKind) -> &'static str {
    pad_note(map).unwrap_or(BUILT_IN)
}

fn action(n: u32, label: &str, id: ActionId) -> MenuItem {
    MenuItem::new(
        SettingKey(ACTION_KEY_BASE + n),
        label,
        SettingValue::Action(id),
    )
}

#[cfg(test)]
mod tests {
    use neptron_input::{Binding, DeviceIdentity, PadInfo, PlayerMap};
    use neptron_ui::snapshot::PadLetter;

    use super::*;

    fn entry(map: MapKind) -> RosterEntry {
        RosterEntry {
            pad: PadInfo {
                identity: DeviceIdentity(1),
                path: DeviceIdentity(2),
                name: "USB Joystick".to_owned(),
            },
            present: true,
            map,
        }
    }

    fn mine() -> PlayerMap {
        let mut map = PlayerMap::new();
        for (control, text) in [
            (Control::Up, "h0up"),
            (Control::Down, "h0down"),
            (Control::Left, "h0left"),
            (Control::Right, "h0right"),
            (Control::A, "b2"),
            (Control::B, "b1"),
        ] {
            map.set(control, Binding::parse(text).ok()).unwrap();
        }
        map
    }

    fn of(entry: &RosterEntry, kind: ControllerKind) -> PageOf<'_> {
        PageOf {
            entry,
            map: match entry.map {
                MapKind::Known => PadMap::Known,
                _ => PadMap::Player(mine()),
            },
            kind,
            facts: PadFacts {
                raw_map: Some(mine()),
                ..PadFacts::default()
            },
        }
    }

    /// The label, the place, the input and the reason of each row.
    fn rows(page: &SettingsPage) -> Vec<(String, String, String, Option<String>)> {
        page.rows
            .iter()
            .map(|r| {
                let input = match (&r.value, &r.note) {
                    (SettingValue::Text(text), _) => text.clone(),
                    (_, note) => note.clone().unwrap_or_default(),
                };
                let place = r.pad.as_ref().map(|p| p.place.clone()).unwrap_or_default();
                (r.label.clone(), place, input, r.unavailable.clone())
            })
            .collect()
    }

    fn row(label: &str, place: &str, input: &str) -> (String, String, String, Option<String>) {
        (label.to_owned(), place.to_owned(), input.to_owned(), None)
    }

    #[test]
    fn page_ids_and_action_ids_hold_the_port_and_the_control() {
        for port in 0..neptron_input::MAX_PORTS {
            assert_eq!(port_of_page(pad_page(port)), Some(port));
            let at = |first| pad_action(ActionId(first + u32::from(port)));
            assert_eq!(at(MAP_BUTTONS_FIRST), Some(PadAction::MapButtons(port)));
            assert_eq!(at(RESET_LAYOUT_FIRST), Some(PadAction::Reset(port)));
            assert_eq!(at(TEST_FIRST), Some(PadAction::Test(port)));
            assert_eq!(at(KIND_FIRST), Some(PadAction::Kind(port)));
            for (control, _) in CONTROL_KEYS {
                let id = change_id(port, control).expect("an id");
                assert_eq!(pad_action(id), Some(PadAction::Change(port, control)));
            }
        }
        assert_eq!(port_of_page(PageId(PAD_PAGE_FIRST + 8)), None);
        assert_eq!(port_of_page(PageId(3)), None);
        assert_eq!(pad_action(ActionId(1)), None);
        assert_eq!(pad_action(ActionId(MAP_BUTTONS_FIRST + 8)), None);
        assert_eq!(
            pad_action(ActionId(CHANGE_FIRST + CHANGES_PER_PORT - 1)),
            None
        );
        assert_eq!(
            pad_action(ActionId(CHANGE_FIRST + 8 * CHANGES_PER_PORT)),
            None
        );
    }

    #[test]
    fn the_page_has_the_actions_then_each_letter_by_its_place() {
        let entry = entry(MapKind::Player);
        let pad = of(&entry, ControllerKind::Stick8);
        let page = pad_page_rows(pad_page(0), "Player 1", Some(&pad), (false, true));
        assert_eq!(page.title, "Player 1");
        let rows = rows(&page);
        assert_eq!(
            rows[..7],
            [
                row("Test controller", "", ""),
                row("Kind", "", "8-button stick"),
                row("Map buttons", "", ""),
                row("Reset layout", "", ""),
                row("Up", "Lever up", "Hat 0 up"),
                row("Down", "Lever down", "Hat 0 down"),
                row("Left", "Lever left", "Hat 0 left"),
            ]
        );
        assert_eq!(rows.len(), 4 + 20, "every control has a row");
        assert_eq!(rows[8], row("Y", "Top row 1", "None"));
        assert_eq!(rows[13], row("A", "Bottom row 2", "Button 2"));
        assert_eq!(rows[16], row("Start", "", "None"));
        assert_eq!(rows[18], row("L3", "", "None"), "a letter with no place");
        assert_eq!(rows[20], row("Left stick X", "", "None"));
        assert!(page.rows[3].confirm.is_some(), "reset asks first");
        assert!(page.rows[1].opens);
        assert_eq!(
            page.rows[8].value,
            SettingValue::Action(change_id(0, Control::Y).expect("an id"))
        );
        assert_eq!(
            page.rows[20].pad.as_ref().map(|p| p.control),
            Some(PadControl::LeftStick)
        );
    }

    #[test]
    fn a_known_pad_leaves_out_an_input_that_repeats_its_place() {
        let entry = entry(MapKind::Known);
        let pad = of(&entry, ControllerKind::Gamepad);
        let page = pad_page_rows(pad_page(0), "Player 1", Some(&pad), (false, true));
        let rows = rows(&page);
        for want in [
            row("Up", "D-pad up", ""),
            row("B", "Bottom button", "South button"),
            row("L", "L shoulder", ""),
            row("L2", "L trigger", ""),
            row("L3", "Left stick press", ""),
            row("Start", "", ""),
            row("Select", "", "Back button"),
            row("Left stick X", "", ""),
        ] {
            assert!(rows.contains(&want), "{want:?} in {rows:?}");
        }
        assert_eq!(rows[3].3.as_deref(), Some(ALREADY_DEFAULT));
    }

    #[test]
    fn a_page_that_can_change_nothing_only_informs() {
        let entry = entry(MapKind::Player);
        let pad = of(&entry, ControllerKind::Other);
        for (state, reason) in [((true, true), NOT_IN_GAME), ((false, false), FILE_LOCKED)] {
            let page = pad_page_rows(pad_page(1), "Player 2", Some(&pad), state);
            let reasons: Vec<_> = page.rows[..4]
                .iter()
                .map(|r| r.unavailable.as_deref())
                .collect();
            let reason = Some(reason);
            assert_eq!(reasons, [None, reason, reason, reason], "the test opens");
            assert!(
                page.rows[4..]
                    .iter()
                    .all(|r| matches!(r.value, SettingValue::Text(_)))
            );
        }
        let mut unread = pad;
        unread.map = PadMap::Known;
        unread.facts.raw_map = None;
        let page = pad_page_rows(pad_page(1), "Player 2", Some(&unread), (false, true));
        assert!(page.rows[2].is_enabled(), "the guided mapping still works");
        assert!(matches!(page.rows[4].value, SettingValue::Text(_)));

        let none = pad_page_rows(pad_page(2), "Player 3", None, (false, true));
        assert_eq!(none.rows.len(), 4, "no letters with no pad");
        assert!(
            none.rows
                .iter()
                .all(|r| r.unavailable.as_deref() == Some(NO_CONTROLLER))
        );
    }

    #[test]
    fn the_head_says_where_the_layout_comes_from_with_the_words_of_the_input_panel() {
        for (map, text) in [
            (MapKind::Known, "Layout: built-in"),
            (MapKind::Generic, "Layout: generic"),
            (MapKind::Player, "Layout: custom"),
        ] {
            let entry = entry(map);
            let head = pad_page_head(pad_page(0), &of(&entry, ControllerKind::Stick6));
            assert_eq!(head.layout.as_str(), text);
            assert_eq!(head.name.as_str(), "USB Joystick");
            if map == MapKind::Player {
                use neptron_ui::snapshot::PartLook;
                assert_eq!(head.drawing.part(PadLetter::A), PartLook::Rest);
                assert_eq!(head.drawing.part(PadLetter::Y), PartLook::Unbound);
            }
        }
    }

    #[test]
    fn every_kind_has_a_row_for_every_control() {
        for kind in neptron_input::KINDS {
            let controls = page_controls(kind);
            assert_eq!(controls.len(), 20, "{kind:?}");
            assert_eq!(
                controls
                    .iter()
                    .filter(|c| neptron_input::is_axis(**c))
                    .count(),
                4
            );
        }
    }
}
