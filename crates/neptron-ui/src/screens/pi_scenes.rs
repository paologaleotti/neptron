//! The scenes of the video output: the option list of the Video output row of a
//! Pi 4, with the GPIO boards after the connectors, and of a PC, its questions,
//! the Interlace row of a board, the notices of the output and of the
//! sound, and the TV standards of the composite output of a Pi 5. The texts are those of the app; a test of the app keeps them
//! equal.

use crate::frame::UiFrame;
use crate::input::UiAction;
use crate::metrics::Form;
use crate::snapshot::{
    ChoiceOption, DisplayInfo, Level, MenuItem, Notice, NoticeId, NoticeKind, Scopes, SettingKey,
    SettingValue, Snapshot,
};
use crate::theme::Theme;

use super::picture_scenes::{SceneDisplay, settings_modes, settings_rates};
use super::scene_icons::scene_page;
use super::scenes::{
    MONITOR, OUTPUT, PAL_60_OPTION, REFRESH, STYLE, TO_DISPLAY, TV_STANDARD, choice,
    display_tv_rows, notice_over_list, setting, with_helps, with_systems,
};
use super::{DISPLAY_PAGE, GRID_PAGE, Screens};

/// The key of the Interlace row in the scenes.
const INTERLACE: SettingKey = SettingKey(40);

/// The texts of the video output of a Raspberry Pi, as the app gives them.
pub mod pi_texts {
    /// The options of the Video output row of a Pi 4, in both states: the
    /// connectors, then one entry for each board and monitor answer.
    pub const PI4_OUTPUTS: [&str; 11] = [
        "Auto",
        "HDMI-A-1",
        "HDMI-A-2",
        "Composite-1",
        "VGA666 15 kHz (untested)",
        "VGA666 15-31 kHz (untested)",
        "VGA666 31 kHz (untested)",
        "Pi2SCART (untested)",
        "RGB-Pi (untested)",
        "RGB-Dual 15 kHz (untested)",
        "RGB-Dual 31 kHz (untested)",
    ];
    /// The short value of each board entry of [`PI4_OUTPUTS`], in its
    /// order, for the value column of the row.
    pub const BOARD_SHORTS: [&str; 7] = [
        "VGA666 15k",
        "VGA666 15-31k",
        "VGA666 31k",
        "Pi2SCART",
        "RGB-Pi",
        "RGB-Dual 15k",
        "RGB-Dual 31k",
    ];
    /// The help line of a board entry.
    pub const UNTESTED_HELP: &str =
        "Untested on this Pi. No picture? Hold Select and Start while the Pi starts.";
    /// The message of the confirm of a board entry: the Pi restarts.
    pub const BOARD_RESTART_MESSAGE: &str = "The Pi restarts to change the video output. No picture? Hold Select and Start while the Pi starts.";
    /// The message of the confirm of the RGB Dual at 15 kHz, with the
    /// position of its 31 kHz switch.
    pub const RGB_DUAL_15_MESSAGE: &str = "The Pi restarts to change the video output. Set the 31 kHz switch of the board to off. No picture? Hold Select and Start while the Pi starts.";
    /// The message of the confirm of the RGB Dual at 31 kHz.
    pub const RGB_DUAL_31_MESSAGE: &str = "The Pi restarts to change the video output. Set the 31 kHz switch of the board to on. No picture? Hold Select and Start while the Pi starts.";
    /// The question of the confirm of a change of the output.
    pub const CHANGE_QUESTION: &str = "Change the video output?";
    /// The message of the confirm of a change of the output that restarts
    /// the machine.
    pub const CHANGE_MESSAGE: &str = "The Pi restarts to change the video output.";
    /// The message of the confirm of a change of the output that restarts
    /// NEPTRON only.
    pub const APP_RESTART_MESSAGE: &str = "NEPTRON restarts to change the video output.";
    /// The detail of a connector of a PC with no display on it.
    pub const NO_DISPLAY: &str = "no display found";
    /// The reason of an entry when `neptron.toml` does not parse, here at
    /// line 7. The option list adds the full stop.
    pub const FIX_FILE: &str = "Fix neptron.toml first (line 7)";
    /// The notice of a restart for the include that the counter stopped,
    /// on HDMI.
    pub const NO_EFFECT_HDMI: &str =
        "The video output did not take effect after a restart. This start uses HDMI. See the log.";
    /// The entries of the Video output row of a PC with two cards that both have
    /// `HDMI-A-1`.
    pub const PC_OUTPUTS: [&str; 5] = ["Auto", "card0/HDMI-A-1", "DP-1", "card1/HDMI-A-1", "VGA-1"];
    /// The text on the confirm while the Pi restarts.
    pub const RESTARTING: &str = "Restarting...";
    /// The notice of a named composite output that a Pi 4 in the HDMI
    /// state cannot switch to.
    pub const STAYS_ON_HDMI: &str = "The video output did not change. This start uses HDMI.";
    /// The notice of a named HDMI output that a Pi 4 in the composite
    /// state cannot switch to.
    pub const STAYS_ON_COMPOSITE: &str =
        "The video output did not change. This start uses composite.";
    /// The notice of a named output that no card shows, with the name
    /// `Composite-1`.
    pub const NOT_HERE_COMPOSITE: &str =
        "The video output Composite-1 is not on this machine. NEPTRON uses Auto.";
    /// The notice of a named output that no card shows, with the name
    /// `HDMI-A-2`.
    pub const NOT_HERE_HDMI: &str =
        "The video output HDMI-A-2 is not on this machine. NEPTRON uses Auto.";
    /// The notice when the boot file was not written.
    pub const NOT_CHANGED: &str =
        "The video output was not changed: the boot partition could not be written.";
    /// The notice when the boot file is written but the run takes no
    /// reboot now.
    pub const NEXT_START: &str = "The video output changes at the next start.";
    /// The notice of a Pi 5 on composite with no sound device for it.
    pub const NO_BOARD_SOUND: &str = "No audio output on this board. Connect a USB audio adapter.";
    /// The reason of SECAM on the composite output of a Pi 5.
    pub const NOT_ON_BOARD: &str = "Not on this board";
    /// The reason of a screen type outside the class of a board on a
    /// 15 kHz screen.
    pub const NOT_FOR_15_KHZ: &str = "Not for a 15 kHz screen";
    /// The reason of a screen type that the clock grid of the output
    /// cannot make.
    pub const NO_GRID_MODE: &str = "Not possible on this video output";
    /// The options of the Screen type row while a board on a 15 kHz
    /// screen drives the DPI of a Pi 4, in the order of the row, each with
    /// its short form and the reason that greys it: the grid reason first,
    /// then the class. No flat panel is detected on the DPI.
    pub const BOARD_15_SCREEN_TYPES: [(&str, Option<&str>, Option<&str>); 26] = [
        ("Auto", None, None),
        ("Arcade 15 kHz", None, None),
        (
            "Arcade 15/25 kHz",
            Some("Arc 15/25 kHz"),
            Some(NOT_FOR_15_KHZ),
        ),
        (
            "Arcade 15/25/31 kHz",
            Some("Arc 15/25/31"),
            Some(NOT_FOR_15_KHZ),
        ),
        (
            "Arcade 15/31 kHz",
            Some("Arc 15/31 kHz"),
            Some(NOT_FOR_15_KHZ),
        ),
        ("Arcade 15 kHz ext", Some("Arcade 15 ext"), None),
        ("Arcade 25 kHz", None, Some(NOT_FOR_15_KHZ)),
        ("Arcade 31 kHz", None, Some(NOT_FOR_15_KHZ)),
        ("d9200", None, Some(NOT_FOR_15_KHZ)),
        ("d9400", None, Some(NOT_FOR_15_KHZ)),
        ("d9800", None, Some(NOT_FOR_15_KHZ)),
        ("Generic 15 kHz", None, None),
        ("h9110", None, None),
        ("k7000", None, None),
        ("k7131", None, None),
        ("m2929", None, Some(NOT_FOR_15_KHZ)),
        ("m3129", None, Some(NOT_FOR_15_KHZ)),
        ("ms2930", None, Some(NOT_FOR_15_KHZ)),
        ("ms929", None, Some(NOT_FOR_15_KHZ)),
        ("15 kHz NTSC", None, Some(NO_GRID_MODE)),
        ("15 kHz PAL", None, Some(NO_GRID_MODE)),
        ("PC 31 kHz", None, Some(NOT_FOR_15_KHZ)),
        (
            "PC 31 to 70 kHz",
            Some("PC 31-70 kHz"),
            Some(NOT_FOR_15_KHZ),
        ),
        ("polo", None, None),
        ("pstar", None, Some(NOT_FOR_15_KHZ)),
        ("r666b", None, Some(NOT_FOR_15_KHZ)),
    ];
}

use pi_texts as texts;

/// The index of SECAM in the option list of the TV standard.
const SECAM_OPTION: usize = 8;

/// The index of `Composite-1` in the Output entries of a Pi 4.
const COMPOSITE_ENTRY: usize = 3;

/// The index of the first board entry in the Output entries of a Pi 4.
const FIRST_BOARD_ENTRY: usize = 4;

/// The index of `VGA666 15-31 kHz (untested)`, the longest entry, in the
/// Output entries of a Pi 4.
const LONGEST_ENTRY: usize = 5;

/// The index of `RGB-Dual 15 kHz (untested)` in the Output entries of a
/// Pi 4: the entry with the longest confirm message.
const RGB_DUAL_15_ENTRY: usize = 9;

/// The index of `RGB-Dual 31 kHz (untested)` in the Output entries of a
/// Pi 4.
const RGB_DUAL_31_ENTRY: usize = 10;

/// The index of `15 kHz PAL` in [`texts::BOARD_15_SCREEN_TYPES`].
const BOARD_PAL_OPTION: usize = 20;

/// The index of `HDMI-A-2` in the Output entries of a Pi 4.
const HDMI2_ENTRY: usize = 2;

/// The index of `DP-1` in the Output entries of the PC.
const PC_DP_ENTRY: usize = 2;

/// The option list of the Video output row of a Pi 4 in the HDMI state, with
/// `auto` in use: every other entry asks before it restarts the Pi.
pub(super) fn output_pi4_hdmi(frame: &mut UiFrame, theme: &Theme, form: Form) {
    open_output(frame, theme, form, Output::Hdmi);
}

/// The option list of the Video output row of a Pi 4 in the composite state,
/// with `Composite-1` in use.
pub(super) fn output_pi4_composite(frame: &mut UiFrame, theme: &Theme, form: Form) {
    open_output(frame, theme, form, Output::Composite);
}

/// The question of `Composite-1` over the option list, in the HDMI state.
pub(super) fn output_pi4_confirm(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let (mut screens, snap) = open_output(frame, theme, form, Output::Hdmi);
    screens.update(&snap, &[UiAction::Down; COMPOSITE_ENTRY], frame);
    screens.update(&snap, &[UiAction::Accept], frame);
}

/// The option list of the Video output row of a Pi 4 in the HDMI state,
/// with the focus on the longest board entry.
pub(super) fn output_pi4_boards(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let (mut screens, snap) = open_output(frame, theme, form, Output::Hdmi);
    screens.update(&snap, &[UiAction::Down; LONGEST_ENTRY], frame);
}

/// The question of the longest board entry over the option list, in the
/// HDMI state: the Pi restarts, with the way back in the message.
pub(super) fn output_pi4_board_confirm(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let (mut screens, snap) = open_output(frame, theme, form, Output::Hdmi);
    screens.update(&snap, &[UiAction::Down; LONGEST_ENTRY], frame);
    screens.update(&snap, &[UiAction::Accept], frame);
}

/// The question of the RGB Dual at 15 kHz over the option list, in the
/// HDMI state: the message names the position of the 31 kHz switch.
pub(super) fn output_pi4_rgb_dual_confirm(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let (mut screens, snap) = open_output(frame, theme, form, Output::Hdmi);
    screens.update(&snap, &[UiAction::Down; RGB_DUAL_15_ENTRY], frame);
    screens.update(&snap, &[UiAction::Accept], frame);
}

/// The Display panel of a Pi 4 whose video output is the longest board
/// entry, with the focus on its Interlace row.
pub(super) fn display_pi4_board_interlace(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut snap = with_display_pi4();
    if let Some(at) = snap.settings.rows.iter().position(|r| r.key == OUTPUT) {
        snap.settings.rows[at] = output_row(LONGEST_ENTRY);
        snap.settings.rows.insert(at + 1, interlace_row());
    }
    super::scene_icons::fill_icons(&mut snap.settings);
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_DISPLAY, frame);
    screens.update(&snap, &[UiAction::Down], frame);
}

/// The option list of the Screen type row of a Pi 4 whose video output
/// is the VGA666 on a 15 kHz screen, with the focus on `15 kHz PAL`: the
/// presets that the clock grid cannot make and those outside the class of
/// the board are greyed, each with its reason.
pub(super) fn display_pi4_board_screen_type(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut snap = with_display_pi4();
    snap.display = Some(DisplayInfo::new("DPI-1", "320x240p 60.03 Hz").monitor("Generic 15 kHz"));
    if let Some(at) = snap.settings.rows.iter().position(|r| r.key == OUTPUT) {
        snap.settings.rows[at] = output_row(FIRST_BOARD_ENTRY);
        snap.settings.rows.insert(at + 1, interlace_row());
    }
    super::scene_icons::fill_icons(&mut snap.settings);
    if let Some(row) = snap.settings.rows.iter_mut().find(|r| r.key == MONITOR) {
        let options = texts::BOARD_15_SCREEN_TYPES
            .iter()
            .map(|(name, short, reason)| {
                let option = ChoiceOption::new(*name);
                let option = match short {
                    Some(short) => option.with_short(*short),
                    None => option,
                };
                match reason {
                    Some(reason) => option.unavailable(*reason),
                    None => option,
                }
            })
            .collect();
        row.value = choice(0, options);
    }
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_DISPLAY, frame);
    screens.update(&snap, &[UiAction::Down; 2], frame);
    screens.update(&snap, &[UiAction::Accept], frame);
    screens.update(&snap, &[UiAction::Down; BOARD_PAL_OPTION], frame);
}

/// The question of `HDMI-A-2` over the option list, in the HDMI state: a
/// change on the side in use restarts NEPTRON only.
pub(super) fn output_pi4_confirm_app(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let (mut screens, snap) = open_output(frame, theme, form, Output::Hdmi);
    screens.update(&snap, &[UiAction::Down; HDMI2_ENTRY], frame);
    screens.update(&snap, &[UiAction::Accept], frame);
}

/// The option list of the Video output row of a PC with two cards, with the
/// focus on `DP-1`, which has no display on it.
pub(super) fn output_pc(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut snap = with_display_pi4();
    snap.display = Some(DisplayInfo::new("VGA-1", "640x480p 59.94 Hz").monitor("Auto"));
    if let Some(row) = snap.settings.rows.iter_mut().find(|r| r.key == OUTPUT) {
        *row = pc_output_row();
    }
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_DISPLAY, frame);
    screens.update(&snap, &[UiAction::Accept], frame);
    screens.update(&snap, &[UiAction::Down; PC_DP_ENTRY], frame);
}

/// The option list of the Video output row of a Pi 4 whose `neptron.toml` does
/// not parse, with the focus on `Composite-1`: no entry can be picked.
pub(super) fn output_pi4_blocked(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut snap = with_display_pi4();
    if let Some(row) = snap.settings.rows.iter_mut().find(|r| r.key == OUTPUT)
        && let SettingValue::Choice { index, options } = &mut row.value
    {
        for (i, option) in options.iter_mut().enumerate() {
            if i != *index {
                *option = ChoiceOption::new(option.label.clone()).unavailable(texts::FIX_FILE);
            }
        }
    }
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_DISPLAY, frame);
    screens.update(&snap, &[UiAction::Accept], frame);
    screens.update(&snap, &[UiAction::Down; COMPOSITE_ENTRY], frame);
}

/// The start whose restart for the include did not take effect.
pub(super) fn notice_output_no_effect(frame: &mut UiFrame, theme: &Theme, form: Form) {
    notice_over_list(
        frame,
        theme,
        form,
        texts::NO_EFFECT_HDMI,
        NoticeKind::Warning,
    );
}

/// The box after the accept of `Composite-1`, while the Pi restarts.
pub(super) fn output_pi4_restarting(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let (mut screens, snap) = open_output(frame, theme, form, Output::Hdmi);
    screens.update(&snap, &[UiAction::Down; COMPOSITE_ENTRY], frame);
    screens.update(
        &snap,
        &[UiAction::Accept, UiAction::Right, UiAction::Accept],
        frame,
    );
}

/// The start of a Pi 4 that cannot switch to a named composite output.
pub(super) fn notice_output_stays_hdmi(frame: &mut UiFrame, theme: &Theme, form: Form) {
    notice_over_list(
        frame,
        theme,
        form,
        texts::STAYS_ON_HDMI,
        NoticeKind::Warning,
    );
}

/// The start of a Pi 4 that cannot switch to a named HDMI output.
pub(super) fn notice_output_stays_composite(frame: &mut UiFrame, theme: &Theme, form: Form) {
    notice_over_list(
        frame,
        theme,
        form,
        texts::STAYS_ON_COMPOSITE,
        NoticeKind::Warning,
    );
}

/// The start with a named output that no card shows: `Composite-1`.
pub(super) fn notice_output_not_here(frame: &mut UiFrame, theme: &Theme, form: Form) {
    notice_over_list(
        frame,
        theme,
        form,
        texts::NOT_HERE_COMPOSITE,
        NoticeKind::Warning,
    );
}

/// The start with a named output that no card shows: `HDMI-A-2`.
pub(super) fn notice_output_not_here_hdmi(frame: &mut UiFrame, theme: &Theme, form: Form) {
    notice_over_list(
        frame,
        theme,
        form,
        texts::NOT_HERE_HDMI,
        NoticeKind::Warning,
    );
}

/// The pick of `Composite-1` in the HDMI state, whose boot file was not
/// written.
pub(super) fn notice_output_not_written(frame: &mut UiFrame, theme: &Theme, form: Form) {
    notice_over_output(frame, theme, form, texts::NOT_CHANGED, NoticeKind::Warning);
}

/// The pick of `Composite-1` in the HDMI state, written while a display
/// change held the restart: it takes effect at the next start.
pub(super) fn notice_output_next_start(frame: &mut UiFrame, theme: &Theme, form: Form) {
    notice_over_output(frame, theme, form, texts::NEXT_START, NoticeKind::Info);
}

/// A Pi 5 on composite with no USB audio adapter.
pub(super) fn notice_no_board_sound(frame: &mut UiFrame, theme: &Theme, form: Form) {
    notice_over_list(
        frame,
        theme,
        form,
        texts::NO_BOARD_SOUND,
        NoticeKind::Warning,
    );
}

/// The option list of the TV standard on the composite output of a Pi 5,
/// with the focus on SECAM, which the encoder does not have.
pub(super) fn display_tv_secam_pi5(frame: &mut UiFrame, theme: &Theme, form: Form) {
    let mut snap = with_systems();
    snap.display =
        Some(DisplayInfo::new("Composite-1", "PAL 60 240p 60.05 Hz").monitor("Composite TV"));
    let mut rows = display_tv_rows(PAL_60_OPTION);
    for row in &mut rows {
        if row.key == TV_STANDARD
            && let SettingValue::Choice { options, .. } = &mut row.value
            && let Some(secam) = options.get_mut(SECAM_OPTION)
        {
            *secam = secam.clone().unavailable(texts::NOT_ON_BOARD);
        }
    }
    snap.settings = scene_page(DISPLAY_PAGE, "Display", with_helps(rows));
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_DISPLAY, frame);
    screens.update(
        &snap,
        &[UiAction::Down, UiAction::Down, UiAction::Accept],
        frame,
    );
    screens.update(
        &snap,
        &[UiAction::Down; SECAM_OPTION - PAL_60_OPTION],
        frame,
    );
}

/// The output state of a Pi 4 in the scenes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Output {
    Hdmi,
    Composite,
}

/// The option list of the Video output row in the HDMI state with the focus on
/// `Composite-1`, and `text` as a notice of `kind` over it: the app shows
/// it after the box of the pick closes.
fn notice_over_output(
    frame: &mut UiFrame,
    theme: &Theme,
    form: Form,
    text: &str,
    kind: NoticeKind,
) {
    let (mut screens, mut snap) = open_output(frame, theme, form, Output::Hdmi);
    screens.update(&snap, &[UiAction::Down; COMPOSITE_ENTRY], frame);
    snap.notices = vec![Notice::new(NoticeId(1), text, kind)];
    screens.update(&snap, &[], frame);
}

/// The Display panel of a Pi 4 in `state`, then the option list of its
/// Video output row.
fn open_output(
    frame: &mut UiFrame,
    theme: &Theme,
    form: Form,
    state: Output,
) -> (Screens, Snapshot) {
    let snap = match state {
        Output::Hdmi => with_display_pi4(),
        Output::Composite => with_display_pi4_composite(),
    };
    let mut screens = Screens::with_form(theme.clone(), form);
    screens.update(&snap, &TO_DISPLAY, frame);
    screens.update(&snap, &[UiAction::Accept], frame);
    (screens, snap)
}

/// The Video output row of a Pi 4 as the app gives it with power control, out
/// of a game: the four entries, and a question on each entry not in use.
/// A change between HDMI and composite restarts the Pi; any other change
/// restarts NEPTRON.
fn output_row(in_use: usize) -> MenuItem {
    let composite = |i: usize| i == COMPOSITE_ENTRY;
    let options = texts::PI4_OUTPUTS
        .iter()
        .enumerate()
        .map(|(i, name)| {
            // Auto in use names the connector of `with_display_pi4`.
            let option = match (i, in_use) {
                (0, 0) => ChoiceOption::new(*name).with_detail("HDMI-A-1"),
                _ => ChoiceOption::new(*name),
            };
            let option = match texts::BOARD_SHORTS.get(i.wrapping_sub(FIRST_BOARD_ENTRY)) {
                Some(short) if i >= FIRST_BOARD_ENTRY => {
                    option.with_short(*short).with_help(texts::UNTESTED_HELP)
                }
                _ => option,
            };
            // `auto` takes the include in use, so it never restarts the Pi.
            let machine = i != 0 && composite(i) != composite(in_use);
            // A board changes the include, so a change to or from one
            // restarts the Pi.
            let message = if i == RGB_DUAL_15_ENTRY {
                texts::RGB_DUAL_15_MESSAGE
            } else if i == RGB_DUAL_31_ENTRY {
                texts::RGB_DUAL_31_MESSAGE
            } else if i >= FIRST_BOARD_ENTRY {
                texts::BOARD_RESTART_MESSAGE
            } else if machine || in_use >= FIRST_BOARD_ENTRY {
                texts::CHANGE_MESSAGE
            } else {
                texts::APP_RESTART_MESSAGE
            };
            if i == in_use {
                option
            } else {
                option.with_confirm(texts::CHANGE_QUESTION, message, texts::RESTARTING)
            }
        })
        .collect();
    setting(
        OUTPUT,
        "Video output",
        choice(in_use, options),
        Level::Global,
        Scopes {
            global: true,
            ..Scopes::NONE
        },
    )
    .with_help(super::row_help::VIDEO_OUTPUT)
}

/// The Interlace row of a board, with On in use.
fn interlace_row() -> MenuItem {
    let options = vec![
        ChoiceOption::new("On").with_help(super::row_help::INTERLACE_ON),
        ChoiceOption::new("Off").with_help(super::row_help::INTERLACE_OFF),
    ];
    setting(
        INTERLACE,
        "Interlace",
        choice(0, options),
        Level::Global,
        Scopes {
            global: true,
            ..Scopes::NONE
        },
    )
    .with_help(super::row_help::INTERLACE)
}

/// The Video output row of a PC with two cards: every connector, with the card
/// prefix on the name that both cards have, and the detail of a connector
/// with no display.
fn pc_output_row() -> MenuItem {
    let options = texts::PC_OUTPUTS
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let option = ChoiceOption::new(*name);
            if i == 0 {
                // Auto is in use: it names the connector of the info box.
                return option.with_detail("VGA-1");
            }
            let option = if *name == "VGA-1" {
                option
            } else {
                option.with_detail(texts::NO_DISPLAY)
            };
            option.with_confirm(
                texts::CHANGE_QUESTION,
                texts::APP_RESTART_MESSAGE,
                texts::RESTARTING,
            )
        })
        .collect();
    setting(
        OUTPUT,
        "Video output",
        choice(0, options),
        Level::Global,
        Scopes {
            global: true,
            ..Scopes::NONE
        },
    )
    .with_help(super::row_help::VIDEO_OUTPUT)
}

/// The Display panel of a Pi 4 on an HDMI panel at 1080p, with `auto`.
fn with_display_pi4() -> Snapshot {
    let global = Scopes {
        global: true,
        ..Scopes::NONE
    };
    let names = |names: &[&str]| names.iter().map(|n| ChoiceOption::new(*n)).collect();
    let mut snap = with_systems();
    snap.display = Some(DisplayInfo::new("HDMI-A-1", "1920x1080p 60.00 Hz").monitor("NPT FHD 24"));
    let rows = vec![
        output_row(0),
        setting(
            MONITOR,
            "Screen type",
            choice(0, names(&["Auto", "Generic 15 kHz", "PC 31 kHz"])),
            Level::Default,
            global,
        ),
        setting(
            STYLE,
            "Picture style",
            choice(0, settings_modes(SceneDisplay::Panel)),
            Level::Default,
            Scopes::ALL,
        ),
        setting(
            REFRESH,
            "Refresh rate",
            choice(0, settings_rates(SceneDisplay::Panel)),
            Level::Default,
            Scopes::ALL,
        ),
        MenuItem::new(SettingKey(5), "Grid pattern", SettingValue::Page(GRID_PAGE)),
    ];
    snap.settings = scene_page(DISPLAY_PAGE, "Display", with_helps(rows));
    snap
}

/// The Display panel of a Pi 4 in the composite state, with
/// `Composite-1`.
fn with_display_pi4_composite() -> Snapshot {
    let mut snap = with_systems();
    snap.display =
        Some(DisplayInfo::new("Composite-1", "NTSC 240p 59.94 Hz").monitor("Composite TV"));
    let mut rows = display_tv_rows(0);
    if let Some(row) = rows.iter_mut().find(|r| r.key == OUTPUT) {
        *row = output_row(COMPOSITE_ENTRY);
    }
    snap.settings = scene_page(DISPLAY_PAGE, "Display", with_helps(rows));
    snap
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The longest board entry, its short value, its help line, the
    /// confirm with its message and the confirm of the RGB Dual with the
    /// position of its switch show whole on the 15 kHz menu canvas in
    /// both forms, and so do the Interlace row and its help line.
    #[test]
    fn the_board_entries_and_their_confirm_fit_in_both_forms() {
        type Build = fn(&mut UiFrame, &Theme, Form);
        let scenes: [(&str, Build); 5] = [
            ("boards", output_pi4_boards),
            ("confirm", output_pi4_board_confirm),
            ("rgb-dual", output_pi4_rgb_dual_confirm),
            ("interlace", display_pi4_board_interlace),
            ("screen-type", display_pi4_board_screen_type),
        ];
        assert_eq!(
            texts::BOARD_15_SCREEN_TYPES[BOARD_PAL_OPTION].0,
            "15 kHz PAL"
        );
        for form in [Form::Landscape, Form::Portrait] {
            for (name, build) in scenes {
                let mut frame = UiFrame::new();
                build(&mut frame, &Theme::default(), form);
                let clipped: Vec<&str> = frame
                    .tree
                    .rows()
                    .filter(|r| r.clipped)
                    .map(|r| r.label)
                    .collect();
                assert!(clipped.is_empty(), "{form:?} {name}: {clipped:?}");
                let labels: Vec<&str> = frame.tree.rows().map(|r| r.label).collect();
                let shown = labels.join(" ");
                let want: &[&str] = match name {
                    "boards" => &[texts::PI4_OUTPUTS[LONGEST_ENTRY], texts::UNTESTED_HELP],
                    "confirm" => &[
                        texts::CHANGE_QUESTION,
                        texts::BOARD_RESTART_MESSAGE,
                        texts::BOARD_SHORTS[LONGEST_ENTRY - FIRST_BOARD_ENTRY],
                    ],
                    "rgb-dual" => &[
                        texts::CHANGE_QUESTION,
                        texts::RGB_DUAL_15_MESSAGE,
                        texts::BOARD_SHORTS[RGB_DUAL_15_ENTRY - FIRST_BOARD_ENTRY],
                    ],
                    "screen-type" => &["15 kHz PAL", texts::NO_GRID_MODE],
                    _ => &["Interlace", super::super::row_help::INTERLACE],
                };
                for text in want {
                    assert!(
                        shown.contains(text),
                        "{form:?} {name}: {text} in {labels:?}"
                    );
                }
            }
        }
    }
}
