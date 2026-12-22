//! The scenes of the controls of a game: the page of the quick menu and the
//! choice of its layout.

use crate::frame::UiFrame;
use crate::input::UiAction;
use crate::metrics::Form;
use crate::registry::{BOTH, LANDSCAPE, SceneDef};
use crate::snapshot::{
    ActionId, ChoiceOption, DrawKind, LayoutPicture, MenuItem, PAD_LETTERS, PadDrawing, PadLetter,
    PadNames, PartLook, Scopes, SessionInfo, SettingKey, SettingValue, Snapshot,
};
use crate::theme::Theme;

use super::Screens;
use super::scene_icons::scene_page;
use super::scenes::{CONTROLS_PAGE, in_game};

use PadLetter as L;

pub(super) const SCENES: &[SceneDef] = &[
    scene("screens/quick-menu-controls", controls, BOTH),
    scene("screens/quick-menu-controls-none", controls_none, LANDSCAPE),
    scene("screens/layout-neogeo", neogeo_stick8, BOTH),
    scene("screens/layout-neogeo-box", neogeo_box, LANDSCAPE),
    scene("screens/layout-neogeo-stick6", neogeo_stick6, BOTH),
    scene("screens/layout-capcom", capcom, LANDSCAPE),
    scene("screens/layout-capcom-none", capcom_none, LANDSCAPE),
    scene("screens/layout-megadrive", megadrive, LANDSCAPE),
    scene("screens/layout-megadrive-pad6", megadrive_pad6, LANDSCAPE),
    scene("screens/layout-gamepad", gamepad, BOTH),
    scene("screens/layout-naomi", naomi, BOTH),
];

const fn scene(
    name: &'static str,
    build: fn(&mut UiFrame, &Theme, Form),
    forms: &'static [Form],
) -> SceneDef {
    SceneDef { name, build, forms }
}

/// The Layout row of the page.
const LAYOUT: SettingKey = SettingKey(0x0007_0000);
/// The option that every list ends with.
const NONE: &str = "None: my buttons as they are";

/// An option: its name, its short name, and the letters of the game on the
/// letters of the controller.
pub(super) type Choice<'a> = (&'a str, &'a str, &'a [(L, &'a str)]);

/// The options of a layout row on a controller of `kind`, with the option
/// at `default` marked.
pub(super) fn options(
    kind: DrawKind,
    pad: &str,
    default: usize,
    choices: &[Choice<'_>],
) -> Vec<ChoiceOption> {
    let menu = [L::Up, L::Down, L::Left, L::Right, L::Start, L::Select];
    let line = format!("Player 1: {pad}");
    (0..)
        .zip(choices)
        .map(|(i, (label, short, letters))| {
            let mut names = PadNames::default();
            let mut drawing = PadDrawing::new(kind);
            for letter in PAD_LETTERS.into_iter().filter(|l| !menu.contains(l)) {
                drawing.set_part(letter, PartLook::Unbound);
            }
            for (letter, name) in *letters {
                names.set(*letter, name);
                drawing.set_part(*letter, PartLook::Rest);
            }
            for stick in &mut drawing.sticks {
                stick.look = PartLook::Unbound;
            }
            let option = ChoiceOption::new(*label)
                .with_short(*short)
                .with_layout(LayoutPicture::new(&line, drawing, names));
            if i == default {
                option.with_detail("Default")
            } else {
                option
            }
        })
        .collect()
}

/// The quick menu of the game `title`, opened on its Controls page with
/// `rows` and the controller `pad` in the head.
pub(super) fn open(
    frame: &mut UiFrame,
    theme: &Theme,
    form: Form,
    (title, pad): (&str, &str),
    rows: Vec<MenuItem>,
) -> (Screens, Snapshot) {
    let mut snap = in_game();
    snap.session = Some(SessionInfo::new(crate::snapshot::GameId(1), title));
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &[], frame);
    let to_controls = [
        UiAction::Menu,
        UiAction::Down,
        UiAction::Down,
        UiAction::Down,
        UiAction::Accept,
    ];
    screens.update(&snap, &to_controls, frame);
    snap.settings = scene_page(CONTROLS_PAGE, "Controls", rows).with_head("Player 1", pad);
    screens.update(&snap, &[], frame);
    (screens, snap)
}

/// The quick menu of the game `title`, opened on its Controls page. The
/// page has the options of the layout, or the reason of a system with none.
fn page(
    frame: &mut UiFrame,
    theme: &Theme,
    form: Form,
    (title, pad): (&str, &str),
    layout: Result<Vec<ChoiceOption>, &str>,
) -> (Screens, Snapshot) {
    open(frame, theme, form, (title, pad), layout_rows(layout))
}

/// The rows `Layout` and `Test controller`.
pub(super) fn layout_rows(layout: Result<Vec<ChoiceOption>, &str>) -> Vec<MenuItem> {
    let (options, reason) = match layout {
        Ok(options) => (options, None),
        Err(reason) => (Vec::new(), Some(reason)),
    };
    let index = options
        .iter()
        .position(|o| !o.detail.is_empty())
        .unwrap_or(0);
    let value = SettingValue::Choice { index, options };
    let mut layout = MenuItem::new(LAYOUT, "Layout", value);
    layout.live = true;
    layout.scopes = Scopes {
        global: false,
        ..Scopes::ALL
    };
    if let Some(reason) = reason {
        layout = layout.unavailable(reason);
    }
    let key = 0x0001_0071;
    let test = MenuItem::new(
        SettingKey(key),
        "Test controller",
        SettingValue::Action(ActionId(key)),
    );
    vec![layout, test]
}

/// The option list of the layout, with the focus `down` rows under the
/// option in use.
fn choice(
    frame: &mut UiFrame,
    theme: &Theme,
    form: Form,
    names: (&str, &str),
    options: Vec<ChoiceOption>,
    down: usize,
) {
    let (mut screens, snap) = page(frame, theme, form, names, Ok(options));
    screens.update(&snap, &[UiAction::Accept], frame);
    screens.update(&snap, &vec![UiAction::Down; down], frame);
}

pub(super) const KOF: &str = "The King of Fighters '98";
pub(super) const STREET: &str = "Street Fighter III: 3rd Strike";
pub(super) const STICK8: &str = "Qanba Drone 2";
const STICK6: &str = "USB Encoder";

pub(super) const CAPCOM_6: Choice<'_> = (
    "Capcom 6 buttons",
    "Capcom 6",
    &[
        (L::Y, "WP"),
        (L::X, "MP"),
        (L::R, "SP"),
        (L::L, "3P"),
        (L::B, "WK"),
        (L::A, "MK"),
        (L::R2, "SK"),
        (L::L2, "3K"),
    ],
);
pub(super) const CAPCOM_NONE: Choice<'_> = (
    NONE,
    "None",
    &[
        (L::Y, "WP"),
        (L::X, "MP"),
        (L::L, "SP"),
        (L::L2, "3P"),
        (L::B, "WK"),
        (L::A, "MK"),
        (L::R, "SK"),
        (L::R2, "3K"),
    ],
);
/// The Neo Geo letters as the core has them: A B on B A, C D on Y X.
const NEO_GEO: &[(L, &str)] = &[(L::B, "A"), (L::A, "B"), (L::Y, "C"), (L::X, "D")];
const NEO_GEO_ROW: Choice<'_> = (
    "A B C D in a row",
    "A B C D",
    &[(L::B, "A"), (L::A, "B"), (L::R2, "C"), (L::L2, "D")],
);
const NEO_GEO_BOX: Choice<'_> = (
    "Box: A C over B D",
    "Box",
    &[(L::Y, "A"), (L::B, "B"), (L::X, "C"), (L::A, "D")],
);
pub(super) const NEO_GEO_NONE: Choice<'_> = (NONE, "None", NEO_GEO);

fn neogeo_options() -> Vec<ChoiceOption> {
    let choices = [NEO_GEO_ROW, NEO_GEO_BOX, NEO_GEO_NONE];
    options(DrawKind::Stick8, STICK8, 0, &choices)
}

/// The page of a game on a system with layouts.
fn controls(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let choices = options(DrawKind::Stick8, STICK8, 0, &[CAPCOM_6, CAPCOM_NONE]);
    page(frame, theme, form, (STREET, STICK8), Ok(choices));
}

/// The page of a game on a system with no layout.
fn controls_none(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let reason = Err("None for this system");
    page(frame, theme, form, ("Astro Racer", STICK8), reason);
}

fn neogeo_stick8(frame: &mut UiFrame, theme: &Theme, form: Form) {
    choice(frame, theme, form, (KOF, STICK8), neogeo_options(), 0);
}

fn neogeo_box(frame: &mut UiFrame, theme: &Theme, form: Form) {
    choice(frame, theme, form, (KOF, STICK8), neogeo_options(), 1);
}

fn neogeo_stick6(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let rows = ("A B below, C D above", "C D over A B", NEO_GEO);
    let choices = [rows, NEO_GEO_BOX, NEO_GEO_NONE];
    let options = options(DrawKind::Stick6, STICK6, 0, &choices);
    choice(frame, theme, form, (KOF, STICK6), options, 0);
}

fn capcom(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let options = options(DrawKind::Stick8, STICK8, 0, &[CAPCOM_6, CAPCOM_NONE]);
    choice(frame, theme, form, (STREET, STICK8), options, 0);
}

fn capcom_none(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let options = options(DrawKind::Stick8, STICK8, 0, &[CAPCOM_6, CAPCOM_NONE]);
    choice(frame, theme, form, (STREET, STICK8), options, 1);
}

/// The Mega Drive letters as the core has them.
const MEGA_DRIVE_NONE: Choice<'_> = (
    NONE,
    "None",
    &[
        (L::Y, "A"),
        (L::B, "B"),
        (L::A, "C"),
        (L::L, "X"),
        (L::X, "Y"),
        (L::R, "Z"),
    ],
);

fn megadrive(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let six: Choice<'_> = (
        "Mega Drive 6 buttons",
        "Mega Drive 6",
        &[
            (L::Y, "X"),
            (L::X, "Y"),
            (L::R, "Z"),
            (L::B, "A"),
            (L::A, "B"),
            (L::R2, "C"),
        ],
    );
    let options = options(DrawKind::Stick8, STICK8, 0, &[six, MEGA_DRIVE_NONE]);
    choice(frame, theme, form, ("Astro Racer", STICK8), options, 0);
}

fn megadrive_pad6(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let six: Choice<'_> = (
        "Mega Drive 6 buttons",
        "Mega Drive 6",
        &[
            (L::Y, "X"),
            (L::X, "Y"),
            (L::L, "Z"),
            (L::B, "A"),
            (L::A, "B"),
            (L::R, "C"),
        ],
    );
    let pad = "USB Gamepad";
    let options = options(DrawKind::Pad6, pad, 0, &[six, MEGA_DRIVE_NONE]);
    choice(frame, theme, form, ("Astro Racer", pad), options, 0);
}

/// A gamepad has no layout: the list has `None` alone.
fn gamepad(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let pad = "8BitDo Pro 2";
    let options = options(DrawKind::Gamepad, pad, 0, &[NEO_GEO_NONE]);
    choice(frame, theme, form, (KOF, pad), options, 0);
}

/// A layout that waits for a check on the core is a choice, and `None` is
/// the default. The focus is on the layout.
fn naomi(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let panel: Choice<'_> = (
        "Arcade panel: 1 2 3 over 4 5 6",
        "Arcade panel",
        &[
            (L::Y, "1"),
            (L::X, "2"),
            (L::R, "3"),
            (L::B, "4"),
            (L::A, "5"),
            (L::R2, "6"),
        ],
    );
    let none: Choice<'_> = (
        NONE,
        "None",
        &[
            (L::B, "1"),
            (L::A, "2"),
            (L::Y, "3"),
            (L::X, "4"),
            (L::R, "5"),
            (L::L, "6"),
        ],
    );
    let options = options(DrawKind::Stick8, STICK8, 1, &[panel, none]);
    let (mut screens, snap) = page(
        frame,
        theme,
        form,
        ("Capcom vs. SNK 2", STICK8),
        Ok(options),
    );
    screens.update(&snap, &[UiAction::Accept], frame);
    screens.update(&snap, &[UiAction::Up], frame);
}
