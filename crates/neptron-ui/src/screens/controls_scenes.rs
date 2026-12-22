//! The scenes of the actions of a game: their rows on the Controls page,
//! the change of a button, the resets, and the keep prompt that names the
//! changes.

use crate::frame::UiFrame;
use crate::icons::Icon;
use crate::input::UiAction;
use crate::metrics::Form;
use crate::registry::{BOTH, LANDSCAPE, SceneDef};
use crate::snapshot::{
    ActionButton, ActionId, DrawKind, Level, MappingId, MappingStage, MenuItem, PadDrawing,
    PadLetter as L, PadMapping, PartLook, SettingKey, SettingValue, Snapshot,
};
use crate::theme::Theme;

use super::Screens;
use super::layout_scenes::{
    CAPCOM_6, CAPCOM_NONE, KOF, NEO_GEO_NONE, STICK8, STREET, layout_rows, open, options,
};
use super::scenes::in_game;

pub(super) const SCENES: &[SceneDef] = &[
    scene("screens/game-controls", stick8, BOTH),
    scene("screens/game-controls-override", overrides, BOTH),
    scene("screens/game-controls-no-button", no_button, BOTH),
    scene("screens/game-controls-no-names", no_names, BOTH),
    scene("screens/game-controls-gamepad", gamepad, BOTH),
    scene("screens/game-controls-resets", resets, BOTH),
    scene("screens/game-controls-no-resets", nothing_to_reset, BOTH),
    scene("screens/controls-change", change, BOTH),
    scene("screens/controls-swap", swap, BOTH),
    scene("screens/controls-swap-no-button", swap_none, LANDSCAPE),
    scene("screens/controls-reset-game", reset_game, BOTH),
    scene("screens/controls-reset-system", reset_system, BOTH),
    scene("screens/controls-reset-all", reset_all, BOTH),
    scene("screens/quick-menu-keep-controls", keep, BOTH),
];

const fn scene(
    name: &'static str,
    build: fn(&mut UiFrame, &Theme, Form),
    forms: &'static [Form],
) -> SceneDef {
    SceneDef { name, build, forms }
}

/// An action: its words, the letter, the place and the level of its button.
type Action = (&'static str, &'static str, &'static str, Level);

const DEFAULT: Level = Level::Default;
const ACTION_KEY: u32 = 0x0001_0200;
/// The rows over the actions: `Layout` and `Test controller`.
const ROWS_ABOVE: usize = 2;

/// A Capcom game with six buttons on an 8-button stick.
const FIGHTER: [Action; 14] = [
    ("Weak Punch", "Y", "top row 1", DEFAULT),
    ("Medium Punch", "X", "top row 2", DEFAULT),
    ("Strong Punch", "R", "top row 3", DEFAULT),
    ("Weak Kick", "B", "bottom row 1", DEFAULT),
    ("Medium Kick", "A", "bottom row 2", DEFAULT),
    ("Strong Kick", "R2", "bottom row 3", DEFAULT),
    ("3x Punch", "L", "top row 4", DEFAULT),
    ("3x Kick", "L2", "bottom row 4", DEFAULT),
    ("Start", "", "Start", DEFAULT),
    ("Coin", "", "Select", DEFAULT),
    ("Up", "", "lever up", DEFAULT),
    ("Down", "", "lever down", DEFAULT),
    ("Left", "", "lever left", DEFAULT),
    ("Right", "", "lever right", DEFAULT),
];

/// [`FIGHTER`] with a swap in this game and a swap in the system.
fn changed() -> [Action; 14] {
    let mut actions = FIGHTER;
    actions[2] = ("Strong Punch", "L", "top row 4", Level::Game);
    actions[6] = ("3x Punch", "R", "top row 3", Level::Game);
    actions[0] = ("Weak Punch", "B", "bottom row 1", Level::System);
    actions[3] = ("Weak Kick", "Y", "top row 1", Level::System);
    actions
}

fn action_rows(actions: &[Action]) -> impl Iterator<Item = MenuItem> + '_ {
    (ACTION_KEY..)
        .zip(actions)
        .map(|(key, (words, letter, place, level))| {
            let button = ActionButton {
                letter: (*letter).to_owned(),
                place: (*place).to_owned(),
            };
            MenuItem::new(SettingKey(key), *words, SettingValue::Action(ActionId(key)))
                .with_button(button, *level)
        })
}

/// The three resets of a game of `system`, disabled for a level that sets
/// no button of `actions`. `short` is the name of the system in its row.
fn reset_rows((system, short): (&str, &str), actions: &[Action]) -> [MenuItem; 3] {
    let row = |key: u32, label: String, question: &str, message: String, level| {
        let row = MenuItem::new(SettingKey(key), label, SettingValue::Action(ActionId(key)))
            .with_icon(Icon::Undo)
            .with_confirm(question, message, "Resetting...")
            .with_go("Reset");
        if actions.iter().any(|a| a.3 == level) {
            row
        } else {
            row.unavailable("Nothing to reset")
        }
    };
    [
        row(
            0x0001_0300,
            "Reset this game".to_owned(),
            "Reset the controls of this game?",
            format!("Your buttons for this game are removed. The {system} controls come back."),
            Level::Game,
        ),
        row(
            0x0001_0301,
            format!("Reset {short}"),
            "Reset the controls of this system?",
            format!("Your buttons for all {system} games are removed. Buttons of one game stay."),
            Level::System,
        ),
        row(
            0x0001_0302,
            "Reset all games".to_owned(),
            "Reset the controls of all games?",
            "Your buttons for all games are removed. Buttons of one system or one game stay."
                .to_owned(),
            Level::Global,
        ),
    ]
}

/// The Controls page of a fighter on an 8-button stick with `actions`, the
/// cursor `down` rows under the first row.
fn fighter(
    frame: &mut UiFrame,
    theme: &Theme,
    form: Form,
    actions: &[Action],
    down: usize,
) -> (Screens, Snapshot) {
    let choices = options(DrawKind::Stick8, STICK8, 0, &[CAPCOM_6, CAPCOM_NONE]);
    let mut rows = layout_rows(Ok(choices));
    rows.extend(action_rows(actions));
    rows.extend(reset_rows(("Arcade", "Arcade"), actions));
    page(frame, theme, form, (STREET, STICK8), rows, down)
}

fn page(
    frame: &mut UiFrame,
    theme: &Theme,
    form: Form,
    names: (&str, &str),
    rows: Vec<MenuItem>,
    down: usize,
) -> (Screens, Snapshot) {
    let (mut screens, snap) = open(frame, theme, form, names, rows);
    screens.update(&snap, &vec![UiAction::Down; down], frame);
    screens.update(&snap, &[], frame);
    (screens, snap)
}

fn stick8(frame: &mut UiFrame, theme: &Theme, form: Form) {
    fighter(frame, theme, form, &FIGHTER, ROWS_ABOVE + 2);
}

fn overrides(frame: &mut UiFrame, theme: &Theme, form: Form) {
    fighter(frame, theme, form, &changed(), ROWS_ABOVE + 2);
}

fn no_button(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut actions = FIGHTER;
    actions[6] = ("3x Punch", "", "none", Level::Game);
    fighter(frame, theme, form, &actions, ROWS_ABOVE + 5);
}

/// The last rows, with nothing changed at the level of all games.
fn resets(frame: &mut UiFrame, theme: &Theme, form: Form) {
    fighter(
        frame,
        theme,
        form,
        &changed(),
        ROWS_ABOVE + FIGHTER.len() + 2,
    );
}

fn no_names(frame: &mut UiFrame, theme: &Theme, form: Form) {
    nameless(frame, theme, form, ROWS_ABOVE);
}

/// The resets of a system with a long name, with nothing changed.
fn nothing_to_reset(frame: &mut UiFrame, theme: &Theme, form: Form) {
    nameless(frame, theme, form, ROWS_ABOVE + 16 + 1);
}

/// A game whose core gives no words, on a system with a long name: the
/// letters of the game are the labels.
fn nameless(frame: &mut UiFrame, theme: &Theme, form: Form, down: usize) {
    let actions = [
        ("A", "A", "right button", DEFAULT),
        ("B", "B", "bottom button", DEFAULT),
        ("X", "X", "top button", DEFAULT),
        ("Y", "Y", "left button", DEFAULT),
        ("L", "L", "L shoulder", DEFAULT),
        ("R", "R", "R shoulder", DEFAULT),
        ("L2", "L2", "L trigger", DEFAULT),
        ("R2", "R2", "R trigger", DEFAULT),
        ("L3", "L3", "left stick", DEFAULT),
        ("R3", "R3", "right stick", DEFAULT),
        ("Start", "", "Start", DEFAULT),
        ("Select", "", "Select", DEFAULT),
        ("Up", "", "D-pad up", DEFAULT),
        ("Down", "", "D-pad down", DEFAULT),
        ("Left", "", "D-pad left", DEFAULT),
        ("Right", "", "D-pad right", DEFAULT),
    ];
    let mut rows = layout_rows(Err("None for this system"));
    rows.extend(action_rows(&actions));
    rows.extend(reset_rows(
        ("Nintendo Entertainment System", "NES"),
        &actions,
    ));
    let names = ("Astro Racer", "8BitDo Pro 2");
    page(frame, theme, form, names, rows, down);
}

fn gamepad(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let actions = [
        ("Button A", "B", "bottom button", DEFAULT),
        ("Button B", "A", "right button", DEFAULT),
        ("Button C", "R", "R shoulder", Level::Global),
        ("Button D", "X", "top button", DEFAULT),
        ("Buttons AB", "L", "L shoulder", DEFAULT),
        ("Buttons ABC", "Y", "left button", Level::Global),
        ("Start", "", "Start", DEFAULT),
        ("Coin", "", "Select", DEFAULT),
        ("Up", "", "D-pad up", DEFAULT),
        ("Down", "", "D-pad down", DEFAULT),
        ("Left", "", "D-pad left", DEFAULT),
        ("Right", "", "D-pad right", DEFAULT),
    ];
    let pad = "8BitDo Pro 2";
    let mut rows = layout_rows(Ok(options(DrawKind::Gamepad, pad, 0, &[NEO_GEO_NONE])));
    rows.extend(action_rows(&actions));
    rows.extend(reset_rows(("Neo Geo", "Neo Geo"), &actions));
    page(frame, theme, form, (KOF, pad), rows, ROWS_ABOVE + 1);
}

/// `stage` of the change of Strong Punch over the page of `actions`.
fn changing(
    frame: &mut UiFrame,
    theme: &Theme,
    form: Form,
    actions: &[Action],
    stage: MappingStage,
) {
    let (mut screens, mut snap) = fighter(frame, theme, form, actions, ROWS_ABOVE + 2);
    let mut mapping = PadMapping::new(MappingId(1), STICK8, stage, 12_000_000_000);
    mapping.player = 1;
    mapping.drawing = PadDrawing::new(DrawKind::Stick8);
    mapping.drawing.set_part(L::R, PartLook::Target);
    snap.pad_mapping = Some(mapping);
    screens.update(&snap, &[], frame);
}

fn change(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let stage = MappingStage::Change {
        prompt: "Press the button for Strong Punch".to_owned(),
        now: "Now: R, top row 3".to_owned(),
    };
    changing(frame, theme, form, &FIGHTER, stage);
}

fn swap(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let stage = MappingStage::Shared {
        title: "Top row 4 does 3x Punch".to_owned(),
        message: "Swap: top row 4 does Strong Punch, top row 3 does 3x Punch.".to_owned(),
    };
    changing(frame, theme, form, &FIGHTER, stage);
}

/// The swap for an action that had no button.
fn swap_none(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let stage = MappingStage::Shared {
        title: "Top row 4 does 3x Punch".to_owned(),
        message: "Swap: top row 4 does Strong Punch, 3x Punch has no button.".to_owned(),
    };
    let mut actions = FIGHTER;
    actions[2] = ("Strong Punch", "", "none", Level::Game);
    changing(frame, theme, form, &actions, stage);
}

/// The question of the reset `place` of the three.
fn reset(frame: &mut UiFrame, theme: &Theme, form: Form, place: usize) {
    let mut actions = changed();
    actions[5].3 = Level::Global;
    let down = ROWS_ABOVE + actions.len() + place;
    let (mut screens, snap) = fighter(frame, theme, form, &actions, down);
    screens.update(&snap, &[UiAction::Accept], frame);
}

fn reset_game(frame: &mut UiFrame, theme: &Theme, form: Form) {
    reset(frame, theme, form, 0);
}

fn reset_system(frame: &mut UiFrame, theme: &Theme, form: Form) {
    reset(frame, theme, form, 1);
}

fn reset_all(frame: &mut UiFrame, theme: &Theme, form: Form) {
    reset(frame, theme, form, 2);
}

/// The keep prompt after two swaps.
fn keep(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let (mut screens, mut snap) = fighter(frame, theme, form, &changed(), ROWS_ABOVE + 2);
    if let Some(session) = &mut snap.session {
        session.changed_controls = ["Strong Punch", "3x Punch"].map(str::to_owned).to_vec();
    }
    screens.update(&snap, &[UiAction::Back], frame);
    snap.settings = in_game().settings;
    screens.update(&snap, &[], frame);
    screens.update(&snap, &[UiAction::Back], frame);
}
