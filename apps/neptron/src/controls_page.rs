//! The Controls page of the quick menu and the options of its `Layout` row:
//! which layout a controller gets in a game, and the letters of the game on
//! its places. Pure: the shell gives it the layouts, the controller and the
//! words of the game, and the game gets its table from the same functions.

use neptron_input::{
    ControlTable, ControllerKind, LETTERS, NO_LAYOUT, Offered, PLAYER_PORTS, SystemLayouts,
};
use neptron_settings::{CONTROLS_LAYOUT, Resolved, Source, Value};
use neptron_types::Control;
use neptron_ui::icons::Icon;
use neptron_ui::snapshot::{
    ChoiceOption, LayoutPicture, Level as UiLevel, MenuItem, PadDrawing, PadNames, PageId,
    PartLook, Scopes, SettingKey, SettingValue, SettingsPage,
};

use crate::action_names::{action_names, room};
use crate::config::Config;
use crate::core_pages::NONE_FOR_SYSTEM;
use crate::pad_map_view::pad_letter;
use crate::pad_page::{MAPPING_NAME_MAX_CHARS, NO_CONTROLLER, test_row};
use crate::pad_test_view::{GameWord, draw_kind, letter_name};
use crate::pages::{ACTION_KEY_BASE, fit_name, port_label};

/// The Controls page of the quick menu.
pub const CONTROLS_PAGE: PageId = PageId(0x0206);

/// The label of the row of the quick menu that opens the Controls page, and
/// the title of that page.
pub const CONTROLS_LABEL: &str = "Controls";

/// The label of the row of the layout of a game.
pub const LAYOUT_LABEL: &str = "Layout";

/// The option that every list of layouts ends with.
pub const NONE_OPTION: &str = "None: my buttons as they are";

/// [`NONE_OPTION`] in the value column of the page.
pub const NONE_SHORT: &str = "None";

/// The mark of the option that the controller gets with no choice.
pub const DEFAULT_MARK: &str = "Default";

/// The row number of the Controls row of the quick menu.
const CONTROLS_ROW: u32 = 100;

/// The controller of player 1, whose layouts the page offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerPad<'a> {
    /// Its name.
    pub name: &'a str,
    /// Its kind.
    pub kind: ControllerKind,
}

/// The table of a controller of `kind` in a game of `layouts` with the
/// stored choice `chosen`. A system with no layout keeps every letter.
pub fn table_of(
    layouts: Option<&SystemLayouts>,
    kind: ControllerKind,
    chosen: &str,
) -> ControlTable {
    layouts
        .and_then(|l| l.resolve(kind, chosen))
        .map_or(ControlTable::SAME, |offered| offered.table)
}

/// The value that a pick of option `index` of the `Layout` row stores for a
/// controller of `kind`: the options of [`controls_page`], in order. `None`
/// for a place with no option.
pub fn picked_layout(layouts: &SystemLayouts, kind: ControllerKind, index: usize) -> Option<&str> {
    layouts
        .offered(kind)
        .map(|offered| offered.layout.id.as_str())
        .chain([NO_LAYOUT])
        .nth(index)
}

/// The row of the quick menu that opens the Controls page.
pub fn controls_row() -> MenuItem {
    MenuItem::new(
        SettingKey(ACTION_KEY_BASE + CONTROLS_ROW),
        CONTROLS_LABEL,
        SettingValue::Page(CONTROLS_PAGE),
    )
    .with_icon(Icon::MapButtons)
}

/// The Controls page of a game: the controller of player 1 in its head, the
/// layout of that controller, and its test. `layouts` are the layouts of
/// the system of the game, `None` for a system with none. `words` is what
/// the core calls the letters of the game, `None` when it says nothing.
pub fn controls_page(
    config: &Config,
    layouts: Option<&SystemLayouts>,
    pad: Option<PlayerPad<'_>>,
    words: Option<&[GameWord]>,
) -> SettingsPage {
    let name = pad.map_or_else(
        || NO_CONTROLLER.to_owned(),
        |pad| fit_name(pad.name, MAPPING_NAME_MAX_CHARS),
    );
    let mut rows = Vec::new();
    rows.extend(layout_row(config, layouts, pad, words));
    rows.push(test_row(0, pad.is_some()));
    SettingsPage::new(CONTROLS_PAGE, CONTROLS_LABEL, rows).with_head(port_label(0), name)
}

fn layout_row(
    config: &Config,
    layouts: Option<&SystemLayouts>,
    pad: Option<PlayerPad<'_>>,
    words: Option<&[GameWord]>,
) -> Option<MenuItem> {
    let place = config
        .schema()
        .entries()
        .iter()
        .position(|e| e.key == CONTROLS_LAYOUT)?;
    let key = SettingKey(u32::try_from(place).ok()?);
    let row = |value| MenuItem::new(key, LAYOUT_LABEL, value).with_icon(Icon::Layout);
    let empty = || {
        row(SettingValue::Choice {
            index: 0,
            options: Vec::new(),
        })
    };
    let Some(pad) = pad else {
        return Some(empty().unavailable(NO_CONTROLLER));
    };
    let Some(layouts) = layouts else {
        return Some(empty().unavailable(NONE_FOR_SYSTEM));
    };
    let stored = config.resolved(CONTROLS_LAYOUT);
    let chosen = stored
        .as_ref()
        .map(|r| r.value.to_string())
        .unwrap_or_default();
    let in_use = layouts.resolve(pad.kind, &chosen);
    let default = layouts.default_for(pad.kind);
    let id = |offered: Option<Offered<'_>>| {
        offered.map_or(NO_LAYOUT.to_owned(), |o| o.layout.id.clone())
    };
    let (in_use, default) = (id(in_use), id(default));
    let line = format!(
        "{}: {}",
        port_label(0),
        fit_name(pad.name, MAPPING_NAME_MAX_CHARS)
    );
    let picture = |table| picture(&line, pad.kind, &table, words);
    let mark = |option: ChoiceOption, id: &str| {
        if id == default {
            option.with_detail(DEFAULT_MARK)
        } else {
            option
        }
    };
    let mut ids = Vec::new();
    let mut options = Vec::new();
    for Offered { layout, table } in layouts.offered(pad.kind) {
        let mut option = ChoiceOption::new(&layout.name).with_layout(picture(table));
        if let Some(short) = &layout.short {
            option = option.with_short(short);
        }
        options.push(mark(option, &layout.id));
        ids.push(layout.id.as_str());
    }
    let none = ChoiceOption::new(NONE_OPTION)
        .with_short(NONE_SHORT)
        .with_layout(picture(ControlTable::SAME));
    options.push(mark(none, NO_LAYOUT));
    ids.push(NO_LAYOUT);
    let index = ids.iter().position(|id| *id == in_use).unwrap_or(0);
    let mut item = row(SettingValue::Choice { index, options });
    (item.source, item.waiting) = levels(stored, &in_use);
    item.keep_widest = true;
    item.scopes = Scopes {
        system: true,
        game: true,
        global: false,
    };
    item.live = true;
    Some(item)
}

/// The level that the layout in use comes from, and the level of a stored
/// layout that is not in use: with one that the kind of the controller does
/// not have, its default is in use.
fn levels(stored: Option<Resolved>, in_use: &str) -> (UiLevel, Option<UiLevel>) {
    let Some(stored) = stored else {
        return (UiLevel::Default, None);
    };
    let level = match stored.source {
        Source::Game => UiLevel::Game,
        Source::System => UiLevel::System,
        Source::Global => UiLevel::Global,
        Source::Default => return (UiLevel::Default, None),
    };
    if stored.value == Value::Text(in_use.to_owned()) {
        (level, None)
    } else {
        (UiLevel::Default, Some(level))
    }
}

/// The drawing of a controller of `kind` with the letters that the game
/// gets through `table`.
fn picture(
    line: &str,
    kind: ControllerKind,
    table: &ControlTable,
    words: Option<&[GameWord]>,
) -> LayoutPicture {
    let mut drawing = PadDrawing::new(draw_kind(kind));
    let mut names = PadNames::default();
    // The core says which letters the game uses; with no words from it, each
    // button has its letter.
    let actions = match words {
        Some(words) => action_names(words, room(kind)),
        None => LETTERS
            .into_iter()
            .map(|l| (l, letter_name(l).to_owned()))
            .collect(),
    };
    for control in LETTERS {
        let Some(letter) = pad_letter(control) else {
            continue;
        };
        let game = table.fed_by(control).next();
        if game == Some(control) && drives_menus(control) {
            continue;
        }
        let name = actions
            .iter()
            .find(|(action, _)| Some(*action) == game)
            .map_or("", |(_, name)| name);
        names.set(letter, name);
        if name.is_empty() {
            drawing.set_part(letter, PartLook::Unbound);
        }
    }
    // The sticks pass through each layout as they are.
    for stick in &mut drawing.sticks {
        stick.look = PartLook::Unbound;
    }
    LayoutPicture::new(line, drawing, names)
}

/// The directions, Start and Select: they keep their own names in a
/// picture, as every game uses them for what they say.
fn drives_menus(control: Control) -> bool {
    use Control::{Down, Left, Right, Select, Start, Up};
    matches!(control, Up | Down | Left | Right | Start | Select)
}

/// The words of the game by the letter of the controller that `table` feeds
/// them from, for the test of that controller. A letter of the game with no
/// button is not in the list.
pub fn words_on_pad(words: Vec<GameWord>, table: &ControlTable) -> Vec<GameWord> {
    words
        .into_iter()
        .filter_map(|w| {
            Some(GameWord {
                letter: table.source(w.letter)?,
                words: w.words,
            })
        })
        .collect()
}

/// The ports whose controllers a layout translates: the players. A
/// controller past them drives only the menus.
pub const LAYOUT_PORTS: u8 = PLAYER_PORTS;

#[cfg(test)]
mod tests {
    use neptron_input::ControllerKind::{Gamepad, Other, Pad6, Stick6, Stick8};
    use neptron_settings::{Level, Storage};
    use neptron_types::Control::*;
    use neptron_ui::snapshot::{DrawKind, PadLetter};

    use super::*;
    use crate::config::GameContext;

    fn shipped() -> Vec<SystemLayouts> {
        crate::layouts::parse(include_str!("../../../data/input/layouts.toml")).0
    }

    /// The settings of a game of `system`.
    fn config(system: &str) -> Config {
        let game = GameContext {
            system: system.to_owned(),
            game: "a_game".to_owned(),
            arcade: false,
            widths: Vec::new(),
            console: None,
            console_31khz: None,
        };
        Config::load(&Storage::new("/nonexistent/config"), Some(game)).0
    }

    fn pad(kind: ControllerKind) -> Option<PlayerPad<'static>> {
        Some(PlayerPad {
            name: "Qanba Drone 2",
            kind,
        })
    }

    fn page(system: &str, core: &str, kind: ControllerKind, config: &Config) -> SettingsPage {
        let list = shipped();
        let layouts = crate::layouts::find(&list, system, core);
        controls_page(config, layouts, pad(kind), None)
    }

    fn options(page: &SettingsPage) -> (usize, &[ChoiceOption]) {
        match &page.rows[0].value {
            SettingValue::Choice { index, options } => (*index, options),
            other => panic!("no choice: {other:?}"),
        }
    }

    fn labels(page: &SettingsPage) -> Vec<&str> {
        options(page).1.iter().map(|o| o.label.as_str()).collect()
    }

    fn store(config: &mut Config, level: Level, id: &str) {
        config
            .set(level, CONTROLS_LAYOUT, Value::Text(id.to_owned()))
            .expect("a level of the key");
    }

    #[test]
    fn a_neo_geo_game_on_an_eight_button_stick_has_a_row_a_box_and_none() {
        let page = page("neogeo", "fbneo", Stick8, &config("neogeo"));
        assert_eq!(
            labels(&page),
            ["A B C D in a row", "Box: A C over B D", NONE_OPTION]
        );
        let (index, options) = options(&page);
        assert_eq!(index, 0);
        let marks: Vec<_> = options.iter().map(|o| o.detail.as_str()).collect();
        assert_eq!(marks, [DEFAULT_MARK, "", ""]);
        let row = &page.rows[0];
        assert_eq!(
            (row.label.as_str(), row.source),
            (LAYOUT_LABEL, UiLevel::Default)
        );
        assert!(row.scopes.game && row.scopes.system && !row.scopes.global);
        assert!(row.live && row.is_enabled());
        let head = page.head.expect("the player");
        assert_eq!(
            (head.label.as_str(), head.text.as_str()),
            ("Player 1", "Qanba Drone 2")
        );
        assert_eq!(page.rows[1].label, crate::pad_page::TEST_LABEL);
    }

    #[test]
    fn every_option_of_the_list_is_the_value_that_a_pick_stores() {
        for system in shipped() {
            for kind in neptron_input::KINDS {
                let mut config = config(&system.system);
                let count = labels(&controls_page(&config, Some(&system), pad(kind), None)).len();
                for i in 0..count {
                    let id = picked_layout(&system, kind, i)
                        .expect("an option")
                        .to_owned();
                    store(&mut config, Level::Game, &id);
                    let page = controls_page(&config, Some(&system), pad(kind), None);
                    assert_eq!(options(&page).0, i, "{} {kind:?} {id}", system.system);
                    assert_eq!(page.rows[0].source, UiLevel::Game);
                }
                assert_eq!(picked_layout(&system, kind, count), None);
            }
        }
    }

    #[test]
    fn a_kind_with_no_layout_has_the_one_option_none_and_it_is_the_default() {
        for kind in [Gamepad, Other] {
            let page = page("neogeo", "fbneo", kind, &config("neogeo"));
            assert_eq!(labels(&page), [NONE_OPTION]);
            assert_eq!(options(&page).1[0].detail, DEFAULT_MARK);
            assert!(page.rows[0].is_enabled());
        }
        let naomi = page("naomi", "flycast", Stick8, &config("naomi"));
        assert_eq!(
            labels(&naomi),
            ["Arcade panel: 1 2 3 over 4 5 6", NONE_OPTION]
        );
        let (index, options) = options(&naomi);
        assert_eq!((index, options[1].detail.as_str()), (1, DEFAULT_MARK));
    }

    #[test]
    fn the_row_is_disabled_with_no_controller_and_for_a_system_with_no_layout() {
        let reason = |page: &SettingsPage| page.rows[0].unavailable.clone();
        let list = shipped();
        let config = config("neogeo");
        let none = controls_page(&config, list.first(), None, None);
        assert_eq!(reason(&none).as_deref(), Some(NO_CONTROLLER));
        assert_eq!(none.rows[1].unavailable.as_deref(), Some(NO_CONTROLLER));
        assert_eq!(none.head.expect("the player").text, NO_CONTROLLER);
        let snes = controls_page(&config, None, pad(Stick8), None);
        assert_eq!(reason(&snes).as_deref(), Some(NONE_FOR_SYSTEM));
        assert!(snes.rows[1].is_enabled(), "the test works");
    }

    #[test]
    fn two_players_of_different_kinds_each_get_a_layout_of_their_kind() {
        let list = shipped();
        let neogeo = crate::layouts::find(&list, "neogeo", "fbneo");
        let first = |kind, chosen| table_of(neogeo, kind, chosen);
        // The stick chose a layout that a 6-button pad does not have.
        assert_eq!(first(Stick8, "row").source(Y), Some(R2));
        assert_eq!(first(Pad6, "row"), first(Pad6, "auto"));
        // Both have the box.
        for kind in [Stick8, Pad6] {
            assert_eq!(first(kind, "box").source(B), Some(Y), "{kind:?}");
            assert_eq!(first(kind, NO_LAYOUT), ControlTable::SAME, "{kind:?}");
        }
        assert_eq!(first(Gamepad, "box"), ControlTable::SAME);
        assert_eq!(table_of(None, Stick8, "box"), ControlTable::SAME);
    }

    #[test]
    fn a_choice_of_another_kind_stays_stored_and_the_row_shows_the_default() {
        let mut config = config("neogeo");
        store(&mut config, Level::System, "row");
        let pad6 = page("neogeo", "fbneo", Pad6, &config);
        assert_eq!(options(&pad6).0, 0);
        assert_eq!(labels(&pad6)[0], "A B below, C D above");
        assert_eq!(pad6.rows[0].source, UiLevel::Default);
        assert_eq!(pad6.rows[0].waiting, Some(UiLevel::System));
        let stick8 = page("neogeo", "fbneo", Stick8, &config);
        assert_eq!(options(&stick8).0, 0);
        assert_eq!(stick8.rows[0].source, UiLevel::System);
        assert_eq!(stick8.rows[0].waiting, None);
        store(&mut config, Level::Game, NO_LAYOUT);
        for kind in [Stick8, Stick6, Pad6] {
            let page = page("neogeo", "fbneo", kind, &config);
            assert_eq!(options(&page).0 + 1, options(&page).1.len(), "{kind:?}");
        }
    }

    fn words(list: &[(Control, &str)]) -> Vec<GameWord> {
        list.iter()
            .map(|(letter, words)| GameWord {
                letter: *letter,
                words: (*words).to_owned(),
            })
            .collect()
    }

    #[test]
    fn the_picture_has_the_words_of_the_game_on_the_places_of_the_layout() {
        let list = shipped();
        let neogeo = crate::layouts::find(&list, "neogeo", "fbneo");
        let words = words(&[
            (B, "Button A"),
            (A, "Button B"),
            (Y, "Button C"),
            (X, "Button D"),
            (Start, "Start"),
        ]);
        let page = controls_page(&config("neogeo"), neogeo, pad(Stick8), Some(&words));
        let row = options(&page).1[0].layout.as_deref().expect("a picture");
        assert_eq!(row.drawing.kind, DrawKind::Stick8);
        assert_eq!(row.pad.as_str(), "Player 1: Qanba Drone 2");
        let shown = |l| (row.names.get(l), row.drawing.part(l));
        let at = [PadLetter::B, PadLetter::A, PadLetter::R2, PadLetter::L2];
        assert_eq!(
            at.map(shown),
            ["A", "B", "C", "D"].map(|n| (n, PartLook::Rest))
        );
        assert_eq!(shown(PadLetter::Y), ("", PartLook::Unbound));
        assert_eq!(shown(PadLetter::Start), ("", PartLook::Rest));
        // A core that says nothing: the letters of the RetroPad.
        let silent = controls_page(&config("neogeo"), neogeo, pad(Stick8), None);
        let row = options(&silent).1[0].layout.as_deref().expect("a picture");
        assert_eq!(row.names.get(PadLetter::R2), "Y");
        assert_eq!(row.names.get(PadLetter::Y), "R2");
    }

    #[test]
    fn the_macros_of_a_game_have_different_names_on_every_kind() {
        let list = shipped();
        let neogeo = crate::layouts::find(&list, "neogeo", "fbneo");
        let words = words(&[
            (B, "Button A"),
            (A, "Button B"),
            (Y, "Button C"),
            (X, "Button D"),
            (L, "Buttons AB"),
            (R, "Buttons ABC"),
        ]);
        for (kind, macros) in [(Stick8, ["AB", "ABC"]), (Gamepad, ["A1", "A2"])] {
            let page = controls_page(&config("neogeo"), neogeo, pad(kind), Some(&words));
            let none = options(&page).1.last().and_then(|o| o.layout.as_deref());
            let names = none.expect("a picture").names;
            let shown = [PadLetter::L, PadLetter::R].map(|l| names.get(l).to_owned());
            assert_eq!(shown, macros, "{kind:?}");
        }
    }

    #[test]
    fn the_test_gives_the_words_of_the_letter_that_the_layout_feeds() {
        let table = ControlTable::one_to_one(&[(L, R), (R, L)])
            .expect("a table")
            .with(X, None);
        let words = words(&[(L, "Strong Punch"), (X, "Medium Punch"), (Y, "Weak Punch")]);
        let on_pad = words_on_pad(words, &table);
        let said: Vec<_> = on_pad
            .iter()
            .map(|w| (w.letter, w.words.as_str()))
            .collect();
        assert_eq!(said, [(R, "Strong Punch"), (Y, "Weak Punch")]);
    }
}
