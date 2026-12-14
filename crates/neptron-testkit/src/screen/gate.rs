//! The gate: every stored case of the simulator, one verdict each. A case
//! fails when the shape of the test card on the glass is off by more than
//! 1 % from its reference (the width of the real console where the table
//! has its clock, else the aspect of the core), unless it names an
//! accepted value with its reason; when its lines cut, its fill, the
//! centre of its picture on the glass or its speed differ from the values
//! stored for it; when it drops a line; when it does not stand upright;
//! when the two fields of an interlaced mode do not carry their own source
//! lines; or when two measures of the simulator disagree.
//! `docs/spec/screen-simulator.md` states the rules.

use neptron_types::CRT_15KHZ_CLASS_MAX_LINE_RATE_MHZ;

use super::cli::{GOLDEN_COUNT, GoldenCase, golden_case};
use super::fields::{FilterCheck, field_picture};
use super::glass::DMT_640X480;
use super::image::{Rgb, Turn};
use super::measure::{Edges, Measures, Picture, milli_text, scan_letter};
use super::run::{
    Case, GlassOptions, Outcome, RunError, Tables, glass_of, measure_card,
    simulate_with_reference_card,
};
use super::sheet::{Cell, card_legend, sheet};
use super::survey::{LABEL_COLOR, LOOK_COLOR, Label, NOTE_COLOR};

/// The largest error of the glass shape against the reference of the
/// case, in per mille: 1 %.
pub const SHAPE_MAX_PERMILLE: i64 = 10;
/// An accepted value holds while the measure is within this of it, in per
/// mille: the reading of the circle on the glass is good to about 0.2 %.
pub const ACCEPTED_MATCH_PERMILLE: i64 = 3;
/// Field 2 lies half a line of a field below field 1, in thousandths of
/// that line, within [`FIELD_OFFSET_TOLERANCE_MILLI`].
pub const FIELD_OFFSET_MILLI: i64 = 500;
/// The tolerance of [`FIELD_OFFSET_MILLI`].
pub const FIELD_OFFSET_TOLERANCE_MILLI: i64 = 10;
/// The speed of the mode read back and the speed of the timing of the
/// policy agree within this, in parts per million.
pub const SPEED_AGREE_PPM: i64 = 500;
/// The shape read from the light and the shape worked out from the
/// geometry of the glass model agree within this, in per mille, where the
/// lines scale by a whole step.
pub const MODEL_AGREE_PERMILLE: i64 = 3;
/// The circle spans at least this part of the lines of `dest`, in per
/// mille: 0.8 of the frame upright, 0.6 turned (192 of 320 lines).
const CIRCLE_LINES_MIN_PERMILLE: u64 = 600;
/// The lowest line rate of a 31 kHz class, in millihertz: a CRT mode
/// between the 15 kHz class and this is a 25 kHz mode.
pub const CRT_31KHZ_MIN_LINE_RATE_MHZ: u64 = 28_000_000;
/// The fill of a case holds while it is within this of its stored value,
/// on each axis, in per mille of the glass.
pub const FILL_MATCH_PERMILLE: u32 = 3;
/// The centre of the picture holds while it is within this of its stored
/// place, on each axis, in per mille of the glass.
pub const CENTRE_MATCH_PERMILLE: u32 = 3;
/// The speed of a case holds while it is within this of its stored value,
/// in parts per million: 0.1 %.
pub const SPEED_MATCH_PPM: i64 = 1_000;
/// The speed of a case on a pixel clock grid holds while it is within this
/// of its stored value, in parts per million. One step of the total on a
/// grid moves the speed by 400 to 1 800 ppm, so the bound of other cases
/// does not see a step; the speed of a grid mode is exact, and this bound
/// is three millihertz at 60 Hz.
pub const SPEED_MATCH_GRID_PPM: i64 = 50;

/// The GPU parts of a case name whose output has a pixel clock grid: `pi`
/// is the Pi 3 DPI of the console width cases.
const GRID_GPUS: [&str; 4] = ["pi", "pi3", "pi3_plld", "pi4"];

/// The cases of the gate that have no golden picture: the 25 kHz class;
/// the flicker filter on an interlaced mode of a CRT and of a TV, on a
/// progressive mode and on a flat panel; the 60 Hz games of the PAL golden
/// cases with the answer 50 Hz, the picture of a PAL TV that did not keep
/// the 60 Hz picture; a 50 Hz game on a PAL TV; and a PAL PlayStation game
/// of a Pi, with the full frame of 256 lines of PCSX ReARMed at 50 Hz, on a
/// PAL TV (OP-127, points 2 and 7); and the Dreamcast and Naomi frames of
/// Flycast on each display class (`docs/spec/dreamcast.md`, section 4.5):
/// 480i at 1:1 where the GPU sends interlace, 480p at 1:1 on a VGA tube,
/// 240 lines at 1:1 and at 2x, the TV rules, a panel, and a turned Naomi
/// set on a horizontal and on a turned tube; two arcade frames of
/// FinalBurn Neo on a 15 kHz CRT: a Neo Geo game 320 pixels wide, and
/// Killer Instinct, a board with a disk image and no console timing; and
/// the Pi 3 and 4 DPI on their clock grids (`docs/spec/rgb-boards.md`):
/// the grid width of each model, a Pi 3 at 31 kHz with list A and with
/// list B, and 480i and 576i in the frames of the pixel valve.
pub const GATE_CASES: [GoldenCase; 71] = [
    ("snes_256-arcade_25", "arcade_25", None, "snes_256", &[]),
    ("ps1_320-arcade_25", "arcade_25", None, "ps1_320", &[]),
    ("ps1_480i-arcade_25", "arcade_25", None, "ps1_480i", &[]),
    ("rtype-arcade_25", "arcade_25", None, "rtype", &[]),
    (
        "ps1_480i_pcsx-generic_15-pi4-flicker",
        "generic_15",
        Some(PI4),
        "ps1_480i_pcsx",
        &[FLICKER_ON],
    ),
    (
        "ps1_480i-ntsc-flicker",
        "ntsc",
        None,
        "ps1_480i",
        &[FLICKER_ON],
    ),
    (
        "ps1_320-generic_15-flicker",
        "generic_15",
        None,
        "ps1_320",
        &[FLICKER_ON],
    ),
    (
        "ps1_480i-panel_1080-flicker",
        "1920x1080@60",
        None,
        "ps1_480i",
        &[FLICKER_ON],
    ),
    ("ps1_320-pal-50hz", "pal", None, "ps1_320", &[FIFTY_HZ]),
    ("ps1_480i-pal-50hz", "pal", None, "ps1_480i", &[FIFTY_HZ]),
    ("snes_256-pal-50hz", "pal", None, "snes_256", &[FIFTY_HZ]),
    ("snes_512-pal-50hz", "pal", None, "snes_512", &[FIFTY_HZ]),
    ("md_320-pal-50hz", "pal", None, "md_320", &[FIFTY_HZ]),
    ("md_256-pal-50hz", "pal", None, "md_256", &[FIFTY_HZ]),
    ("nes_pal-pal", "pal", None, "nes_pal", &[]),
    ("neogeo-generic_15", "generic_15", None, "neogeo", &[]),
    (
        "neogeo_in_arcade-generic_15",
        "generic_15",
        None,
        "neogeo_in_arcade",
        &[],
    ),
    ("neogeo-preset_ntsc", "preset:ntsc", None, "neogeo", &[]),
    ("cps2-generic_15", "generic_15", None, "cps2", &[]),
    ("md_320-preset_ntsc", "preset:ntsc", None, "md_320", &[]),
    ("md_320-preset_pal", "preset:pal", None, "md_320", &[]),
    ("nes_pal-preset_pal", "preset:pal", None, "nes_pal", &[]),
    (
        "md_320-generic_15-pi",
        "generic_15",
        Some("pi_vc4_dpi"),
        "md_320",
        &[],
    ),
    ("rtype-generic_15", "generic_15", None, "rtype", &[]),
    (
        "snes_256-generic_15-left3",
        "generic_15",
        None,
        "snes_256",
        &["picture_h=-3"],
    ),
    (
        "snes_256-generic_15-up2",
        "generic_15",
        None,
        "snes_256",
        &["picture_v=-2"],
    ),
    (
        "snes_256-generic_15-wider5",
        "generic_15",
        None,
        "snes_256",
        &["picture_width=5"],
    ),
    (
        "snes_256-generic_15-right-limit",
        "generic_15",
        None,
        "snes_256",
        &["picture_h=20"],
    ),
    (
        "gb-ntsc-right2-down3",
        "ntsc",
        None,
        "gb",
        &["picture_h=2", "picture_v=3"],
    ),
    ("ps1_320_pal_pi-pal", "pal", None, "ps1_320_pal_pi", &[]),
    // The game of the guest run of `cargo xtask os game-mode-check`: PCSX
    // ReARMed on the GPU limits of an unknown GPU.
    (
        "ps1_320_pcsx-generic_15",
        "generic_15",
        None,
        "ps1_320_pcsx",
        &[],
    ),
    (
        "ps1_320_pal-preset_pal",
        "preset:pal",
        None,
        "ps1_320_pal",
        &[],
    ),
    ("ps1_320_pal-pal", "pal", None, "ps1_320_pal", &[]),
    // A PAL frame on a 15 kHz tube that shows both standards at their own
    // height.
    (
        "ps1_320_pal-generic_15",
        "generic_15",
        None,
        "ps1_320_pal",
        &[],
    ),
    (
        "ps1_320_pal_pi-generic_15-pi",
        "generic_15",
        Some("pi_vc4_dpi"),
        "ps1_320_pal_pi",
        &[],
    ),
    (
        "dc_480i-generic_15-pi4",
        "generic_15",
        Some(PI4),
        "dc_480i",
        &[],
    ),
    ("dc_480i-generic_15", "generic_15", None, "dc_480i", &[]),
    ("dc_480i-arcade_15", "arcade_15", None, "dc_480i", &[]),
    ("dc_240p-generic_15", "generic_15", None, "dc_240p", &[]),
    (
        "naomi_480i-generic_15-pi4",
        "generic_15",
        Some(PI4),
        "naomi_480i",
        &[],
    ),
    (
        "naomi_480i-generic_15",
        "generic_15",
        None,
        "naomi_480i",
        &[],
    ),
    ("dc_480p-pc_31_120", "pc_31_120", None, "dc_480p", &[]),
    ("dc_480p-arcade_31", "arcade_31", None, "dc_480p", &[]),
    ("naomi_480p-arcade_31", "arcade_31", None, "naomi_480p", &[]),
    ("dc_240p-arcade_31", "arcade_31", None, "dc_240p", &[]),
    (
        "dc_480p-arcade_15_25_31",
        "arcade_15_25_31",
        None,
        "dc_480p",
        &[],
    ),
    ("dc_480p-d9800", "d9800", None, "dc_480p", &[]),
    (
        "naomi_480p-arcade_15_25_31",
        "arcade_15_25_31",
        None,
        "naomi_480p",
        &[],
    ),
    ("naomi_480p-pc_31_120", "pc_31_120", None, "naomi_480p", &[]),
    ("naomi_480p-d9800", "d9800", None, "naomi_480p", &[]),
    ("dc_480i-ntsc", "ntsc", None, "dc_480i", &[]),
    ("dc_480i-pal", "pal", None, "dc_480i", &[]),
    ("dc_240p-ntsc", "ntsc", None, "dc_240p", &[]),
    ("dc_480p-panel_1080", "1920x1080@60", None, "dc_480p", &[]),
    (
        "naomi_480p-panel_1080",
        "1920x1080@60",
        None,
        "naomi_480p",
        &[],
    ),
    ("dc_240p-panel_1080", "1920x1080@60", None, "dc_240p", &[]),
    (
        "naomi_480p_r270-arcade_31",
        "arcade_31",
        None,
        "naomi_480p_r270",
        &[],
    ),
    (
        "naomi_480p_r270-arcade_31-o90",
        "arcade_31",
        None,
        "naomi_480p_r270",
        &["orientation=90"],
    ),
    (
        "naomi_480p_r270-generic_15-pi4-o90",
        "generic_15",
        Some(PI4),
        "naomi_480p_r270",
        &["orientation=90"],
    ),
    (
        "neogeo_320-generic_15",
        "generic_15",
        None,
        "neogeo_320",
        &[],
    ),
    ("kinst-generic_15", "generic_15", None, "kinst", &[]),
    // The width of the clock grid of each model: the console time at the
    // fastest clock that fits, the game scaled across into it.
    (
        "ps1_320-generic_15-pi3",
        "generic_15",
        Some("pi_vc4_dpi"),
        "ps1_320",
        &[],
    ),
    (
        "ps1_320-generic_15-pi4",
        "generic_15",
        Some("pi4_vc4_dpi"),
        "ps1_320",
        &[],
    ),
    (
        "snes_256-generic_15-pi4",
        "generic_15",
        Some("pi4_vc4_dpi"),
        "snes_256",
        &[],
    ),
    // A Pi 3 at 31 kHz: about 480 pixels across with list A, 1 254 at
    // 50 MHz with list B.
    (
        "vga_480p-pc_31_120-pi3",
        "pc_31_120",
        Some("pi_vc4_dpi"),
        "vga_480p",
        &[],
    ),
    (
        "vga_480p-pc_31_120-pi3_plld",
        "pc_31_120",
        Some("pi_vc4_dpi+plld"),
        "vga_480p",
        &[],
    ),
    // 480i and 576i in the frames of the pixel valve.
    (
        "ps1_480i-generic_15-pi3",
        "generic_15",
        Some(PI3_INTERLACE),
        "ps1_480i",
        &[],
    ),
    (
        "ps1_480i-generic_15-pi4",
        "generic_15",
        Some(PI4),
        "ps1_480i",
        &[],
    ),
    (
        "ps1_512i_pal-generic_15-pi3",
        "generic_15",
        Some(PI3_INTERLACE),
        "ps1_512i_pal",
        &[],
    ),
    (
        "ps1_512i_pal-generic_15-pi4",
        "generic_15",
        Some(PI4),
        "ps1_512i_pal",
        &[],
    ),
    // The menu on a Pi 3 at 31 kHz with list A.
    (
        "vga_480p-arcade_31-pi3",
        "arcade_31",
        Some("pi_vc4_dpi"),
        "vga_480p",
        &[],
    ),
];

/// The stored cases on a PC or multisync CRT that the user has set up for
/// the VGA picture ([`DMT_640X480`]): a Dreamcast or Naomi frame on its
/// 31 kHz line shows in that window, so the line of the console is judged
/// against the standard mode of the monitor. Every other case has a tube
/// sized to its mode.
pub const SET_UP_FOR_VGA: [&str; 10] = [
    "dc_480p-pc_31_120",
    "dc_480p-arcade_31",
    "naomi_480p-arcade_31",
    "dc_240p-arcade_31",
    "dc_480p-arcade_15_25_31",
    "dc_480p-d9800",
    "naomi_480p-arcade_15_25_31",
    "naomi_480p-pc_31_120",
    "naomi_480p-d9800",
    "naomi_480p_r270-arcade_31-o90",
];

/// The stored case `case`, with the set-up of its tube.
///
/// # Errors
///
/// [`RunError`] when the case does not resolve.
pub fn stored_case(tables: &Tables, case: &GoldenCase) -> Result<Case, RunError> {
    let &(name, display, gpu, source, sets) = case;
    let mut case = tables.named_case_on(display, gpu, source, sets)?;
    if SET_UP_FOR_VGA.contains(&name) {
        case.tube_setup = Some(DMT_640X480);
    }
    Ok(case)
}

/// The GPU of a Raspberry Pi 4 on its DPI output, with the kernel patch
/// that sends interlace in the form of its pixel valve.
const PI4: &str = "pi4_vc4_dpi+interlace";
/// The GPU of a Raspberry Pi 3 on its DPI output, with that patch.
const PI3_INTERLACE: &str = "pi_vc4_dpi+interlace";

/// The setting of a case on a PAL TV that did not keep the 60 Hz picture.
const FIFTY_HZ: &str = "tv_60hz_games=50hz";

/// The setting of a case with the flicker filter on.
const FLICKER_ON: &str = "flicker_filter=on";

/// A shape that the product gives today and that a case accepts: the
/// error against the reference of the case, why, and the open point that
/// holds the question, if one does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Accepted {
    /// The case name.
    pub case: &'static str,
    /// The glass shape error against the reference of the case, in per
    /// mille.
    pub error_permille: i64,
    /// Why the product gives this shape today.
    pub reason: &'static str,
    /// The open point that holds the question, or `None` when it is a
    /// limit of the hardware or of the model.
    pub open_point: Option<&'static str>,
}

/// The values of a stored case that the gate holds it to: what a person
/// looked at, so a change fails until a person looks again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pinned {
    /// The case name.
    pub case: &'static str,
    /// The source lines and columns cut: top, bottom, left, right.
    pub cut: [u32; 4],
    /// The fill of the glass, across and down, in per mille.
    pub fill: (u32, u32),
    /// The centre of the lit picture on the glass, across and down, in per
    /// mille.
    pub centre: (u32, u32),
    /// The speed of the game on the mode, in parts per million.
    pub speed_ppm: i64,
    /// The status line shows the speed alert.
    pub speed_alert: bool,
}

const PAL_SAMPLES: &str =
    "whole samples for each game pixel on the fixed 13.5 MHz clock of a composite output";
const TUBE_MODEL: &str = "tube model, to measure on the bench";
const TV_CLAMP: &str =
    "NTSC TV, Auto: a 384-pixel board is clamped to 704 samples and 16 of its 256 lines are cut";
const PLAYER_WIDTH: &str =
    "the player made the picture 5 width steps wider by the timing of the line (OP-123)";
const PORCH_FLOOR: &str = "the floors of the porches (1.8 + 7.2 us) and the 4.7 us sync leave 50.05 us of the 63.76 us line; 320 pixels at 6 MHz need 53.33 us";
const CORE_ASPECT: &str = "on a CRT of 25 kHz or more and on a panel the policy gives the 4:3 of the core, not the width of the real console";

/// An accepted value with no open point.
const fn limit(case: &'static str, error_permille: i64, reason: &'static str) -> Accepted {
    Accepted {
        case,
        error_permille,
        reason,
        open_point: None,
    }
}

/// An accepted value under OP-122: a question of the product.
const fn open(case: &'static str, error_permille: i64, reason: &'static str) -> Accepted {
    Accepted {
        case,
        error_permille,
        reason,
        open_point: Some("OP-122"),
    }
}

/// The accepted values of the gate. They name what the product or the
/// model gives today and do not say that the shape is right.
pub const ACCEPTED: &[Accepted] = &[
    open("rtype-ntsc-auto", -63, TV_CLAMP),
    open("psx-pc_31_120-auto", 94, CORE_ASPECT),
    limit("ddonpach-generic_15-auto", -25, TUBE_MODEL),
    open("snes-panel_1080-auto", 21, CORE_ASPECT),
    limit("ddonpach-arcade_15-o0", -49, TUBE_MODEL),
    limit("pwrinst2-arcade_15-o90", -49, TUBE_MODEL),
    open("ps1_320-pc_31_120", 94, CORE_ASPECT),
    open("ps1_480i-pc_31_120", 94, CORE_ASPECT),
    open("ps1_480i-panel_1080", 94, CORE_ASPECT),
    open("snes_256-arcade_25", 21, CORE_ASPECT),
    open("ps1_320-arcade_25", 95, CORE_ASPECT),
    open("ps1_480i-arcade_25", 92, CORE_ASPECT),
    open("ps1_480i-panel_1080-flicker", 94, CORE_ASPECT),
    limit("rtype-generic_15", -58, TUBE_MODEL),
    limit("ps1_320-pal-50hz", -15, PAL_SAMPLES),
    limit("ps1_480i-pal-50hz", -15, PAL_SAMPLES),
    limit("snes_256-pal-50hz", -15, PAL_SAMPLES),
    limit("md_320-pal-50hz", -15, PAL_SAMPLES),
    limit("md_256-pal-50hz", -15, PAL_SAMPLES),
    limit("nes_pal-pal", -15, PAL_SAMPLES),
    limit("ps1_320_pal_pi-pal", -15, PAL_SAMPLES),
    limit("ps1_320_pal-pal", -15, PAL_SAMPLES),
    Accepted {
        case: "snes_256-generic_15-wider5",
        error_permille: 17,
        reason: PLAYER_WIDTH,
        open_point: Some("OP-123"),
    },
    open("ps1_320-panel_1080-1x", 94, CORE_ASPECT),
    open("ps1_320-panel_1080-3x", 94, CORE_ASPECT),
    open("ps1_320-panel_1440-1x", 94, CORE_ASPECT),
    open("ps1_320-panel_1440-3x", 94, CORE_ASPECT),
    open("ps1_320-panel_2160-1x", 94, CORE_ASPECT),
    open("ps1_320-panel_2160-3x", 94, CORE_ASPECT),
    limit("neogeo_320-generic_15", -59, PORCH_FLOOR),
];

/// A stored case.
#[allow(clippy::too_many_arguments)]
const fn pin(
    case: &'static str,
    cut: [u32; 4],
    fill: (u32, u32),
    centre: (u32, u32),
    speed_ppm: i64,
    speed_alert: bool,
) -> Pinned {
    Pinned {
        case,
        cut,
        fill,
        centre,
        speed_ppm,
        speed_alert,
    }
}

/// The values of every stored case, read from the run that a person
/// looked at.
pub const PINNED: &[Pinned] = &[
    // The picture position of the player, against `snes_256-generic_15`
    // at (967, 932) and (500, 499): one step is 5 per mille of the glass
    // across, one line 1/240 down, a width step 5 per mille wider. The
    // limit stops at 4 steps right and the glass cuts the right edge.
    pin(
        "snes_256-generic_15-left3",
        [0, 0, 0, 0],
        (967, 932),
        (485, 499),
        0,
        false,
    ),
    pin(
        "snes_256-generic_15-up2",
        [0, 0, 0, 0],
        (967, 932),
        (500, 491),
        0,
        false,
    ),
    pin(
        "snes_256-generic_15-wider5",
        [0, 0, 0, 0],
        (991, 932),
        (501, 499),
        0,
        false,
    ),
    pin(
        "snes_256-generic_15-right-limit",
        [0, 0, 0, 0],
        (963, 932),
        (518, 499),
        0,
        false,
    ),
    // 8 samples right and 3 lines down on a TV, against (500, 500). The
    // Game Boy runs 0.55 % fast, below the alert threshold of 1 %.
    pin(
        "gb-ntsc-right2-down3",
        [0, 0, 0, 0],
        (556, 667),
        (513, 514),
        5458,
        false,
    ),
    pin(
        "snes-generic_15-auto",
        [0, 0, 0, 0],
        (967, 932),
        (500, 499),
        0,
        false,
    ),
    pin(
        "rtype-ntsc-auto",
        [8, 8, 0, 0],
        (1000, 1000),
        (500, 500),
        91890,
        true,
    ),
    pin(
        "psx-pc_31_120-auto",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        0,
        false,
    ),
    pin(
        "psx_480i-ntsc-auto",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        0,
        false,
    ),
    pin(
        "ddonpach-generic_15-auto",
        [0, 0, 0, 0],
        (562, 992),
        (500, 505),
        0,
        false,
    ),
    pin(
        "snes-panel_1080-auto",
        [0, 0, 0, 0],
        (750, 1000),
        (500, 500),
        -1647,
        true,
    ),
    pin(
        "snes-ntsc-fit",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        -748,
        false,
    ),
    pin(
        "ddonpach-pc_31_120-fit",
        [0, 0, 0, 0],
        (562, 1000),
        (500, 500),
        0,
        false,
    ),
    pin(
        "rtype-ntsc-fit",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        91890,
        true,
    ),
    pin(
        "rtype-pal-fit",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        -89454,
        true,
    ),
    pin(
        "ddonpach-arcade_15-o0",
        [0, 0, 0, 0],
        (563, 1000),
        (500, 500),
        0,
        false,
    ),
    pin(
        "ddonpach-arcade_15-o90",
        [0, 0, 0, 0],
        (999, 975),
        (500, 513),
        0,
        false,
    ),
    pin(
        "pwrinst2-arcade_15-o0",
        [0, 0, 0, 0],
        (999, 975),
        (500, 513),
        0,
        false,
    ),
    pin(
        "pwrinst2-arcade_15-o90",
        [0, 0, 0, 0],
        (563, 1000),
        (500, 500),
        0,
        false,
    ),
    pin(
        "ddonpach-pc_31_120-o0",
        [0, 0, 0, 0],
        (351, 625),
        (499, 500),
        0,
        false,
    ),
    pin(
        "ddonpach-pc_31_120-o90",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        0,
        false,
    ),
    pin(
        "pwrinst2-pc_31_120-o0",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        0,
        false,
    ),
    pin(
        "pwrinst2-pc_31_120-o90",
        [0, 0, 0, 0],
        (351, 625),
        (499, 500),
        0,
        false,
    ),
    pin(
        "ddonpach-ntsc-o0",
        [0, 0, 0, 0],
        (417, 741),
        (497, 502),
        41529,
        true,
    ),
    pin(
        "ddonpach-ntsc-o90",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        43509,
        true,
    ),
    pin(
        "pwrinst2-ntsc-o0",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        43509,
        true,
    ),
    pin(
        "pwrinst2-ntsc-o90",
        [0, 0, 0, 0],
        (417, 741),
        (497, 502),
        41529,
        true,
    ),
    pin(
        "ddonpach-panel_1080-o0",
        [0, 0, 0, 0],
        (375, 889),
        (500, 500),
        42571,
        true,
    ),
    pin(
        "ddonpach-panel_1080-o90",
        [0, 0, 0, 0],
        (750, 1000),
        (500, 500),
        42571,
        true,
    ),
    pin(
        "pwrinst2-panel_1080-o0",
        [0, 0, 0, 0],
        (750, 1000),
        (500, 500),
        42571,
        true,
    ),
    pin(
        "pwrinst2-panel_1080-o90",
        [0, 0, 0, 0],
        (375, 889),
        (500, 500),
        42571,
        true,
    ),
    pin(
        "ps1_320-generic_15",
        [0, 0, 0, 0],
        (971, 995),
        (500, 501),
        0,
        false,
    ),
    pin(
        "ps1_512-generic_15",
        [0, 0, 0, 0],
        (971, 995),
        (500, 501),
        0,
        false,
    ),
    pin(
        "ps1_480i-generic_15",
        [0, 0, 0, 0],
        (969, 997),
        (500, 499),
        0,
        false,
    ),
    pin(
        "ps1_320-arcade_15",
        [0, 0, 0, 0],
        (971, 995),
        (500, 501),
        0,
        false,
    ),
    pin(
        "ps1_480i-arcade_15",
        [0, 0, 0, 0],
        (1000, 998),
        (500, 501),
        0,
        false,
    ),
    pin(
        "ps1_320-pc_31_120",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        0,
        false,
    ),
    pin(
        "ps1_480i-pc_31_120",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        0,
        false,
    ),
    pin(
        "vga_480p-pc_31_120",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        0,
        false,
    ),
    pin(
        "ps1_320-ntsc",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        3811,
        false,
    ),
    pin(
        "ps1_480i-ntsc",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        0,
        false,
    ),
    pin(
        "ps1_320-pal",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        3811,
        false,
    ),
    pin(
        "ps1_480i-pal",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        0,
        false,
    ),
    pin(
        "ps1_480i-panel_1080",
        [0, 0, 0, 0],
        (667, 889),
        (500, 500),
        1001,
        true,
    ),
    pin(
        "snes_256-generic_15",
        [0, 0, 0, 0],
        (967, 932),
        (500, 499),
        0,
        false,
    ),
    pin(
        "snes_512-generic_15",
        [0, 0, 0, 0],
        (967, 932),
        (500, 499),
        0,
        false,
    ),
    pin(
        "md_320-generic_15",
        [0, 0, 0, 0],
        (968, 931),
        (500, 499),
        0,
        false,
    ),
    pin(
        "md_256-generic_15",
        [0, 0, 0, 0],
        (968, 931),
        (500, 499),
        0,
        false,
    ),
    pin(
        "snes_256-arcade_15",
        [0, 0, 0, 0],
        (967, 932),
        (500, 499),
        0,
        false,
    ),
    pin(
        "snes_512-arcade_15",
        [0, 0, 0, 0],
        (967, 932),
        (500, 499),
        0,
        false,
    ),
    pin(
        "md_320-arcade_15",
        [0, 0, 0, 0],
        (968, 931),
        (500, 499),
        0,
        false,
    ),
    pin(
        "md_256-arcade_15",
        [0, 0, 0, 0],
        (968, 931),
        (500, 499),
        0,
        false,
    ),
    pin(
        "snes_256-ntsc",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        -748,
        false,
    ),
    pin(
        "snes_512-ntsc",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        -748,
        false,
    ),
    pin(
        "md_320-ntsc",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        2202,
        false,
    ),
    pin(
        "md_256-ntsc",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        2202,
        false,
    ),
    pin(
        "snes_256-pal",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        -748,
        false,
    ),
    pin(
        "snes_512-pal",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        -748,
        false,
    ),
    pin(
        "md_320-pal",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        2202,
        false,
    ),
    pin(
        "md_256-pal",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        2202,
        false,
    ),
    pin(
        "snes_256-arcade_25",
        [0, 0, 0, 0],
        (583, 583),
        (500, 500),
        -1647,
        true,
    ),
    pin(
        "ps1_320-arcade_25",
        [0, 0, 0, 0],
        (624, 623),
        (500, 499),
        0,
        false,
    ),
    pin(
        "ps1_480i-arcade_25",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        0,
        false,
    ),
    pin(
        "rtype-arcade_25",
        [0, 0, 0, 0],
        (640, 640),
        (500, 500),
        0,
        false,
    ),
    pin(
        "ps1_480i-ntsc-flicker",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        0,
        false,
    ),
    pin(
        "ps1_320-generic_15-flicker",
        [0, 0, 0, 0],
        (971, 995),
        (500, 501),
        0,
        false,
    ),
    pin(
        "ps1_480i-panel_1080-flicker",
        [0, 0, 0, 0],
        (667, 889),
        (500, 500),
        1001,
        true,
    ),
    pin(
        "ps1_320-pal-50hz",
        [0, 0, 0, 0],
        (1000, 926),
        (500, 500),
        -162905,
        true,
    ),
    pin(
        "ps1_480i-pal-50hz",
        [0, 0, 0, 0],
        (992, 926),
        (503, 500),
        -165832,
        true,
    ),
    pin(
        "snes_256-pal-50hz",
        [0, 0, 0, 0],
        (1000, 864),
        (500, 500),
        -166708,
        true,
    ),
    pin(
        "snes_512-pal-50hz",
        [0, 0, 0, 0],
        (1000, 864),
        (500, 500),
        -166708,
        true,
    ),
    pin(
        "md_320-pal-50hz",
        [0, 0, 0, 0],
        (1000, 864),
        (500, 500),
        -164246,
        true,
    ),
    pin(
        "md_256-pal-50hz",
        [0, 0, 0, 0],
        (1000, 864),
        (500, 500),
        -164246,
        true,
    ),
    pin(
        "nes_pal-pal",
        [0, 0, 0, 0],
        (1000, 926),
        (500, 500),
        1459,
        false,
    ),
    pin(
        "neogeo-generic_15",
        [0, 0, 0, 0],
        (1000, 928),
        (500, 505),
        -16,
        false,
    ),
    pin(
        "neogeo_in_arcade-generic_15",
        [0, 0, 0, 0],
        (1000, 928),
        (500, 505),
        -16,
        false,
    ),
    pin(
        "neogeo-preset_ntsc",
        [0, 0, 0, 0],
        (960, 929),
        (500, 502),
        12842,
        true,
    ),
    pin(
        "cps2-generic_15",
        [0, 0, 0, 0],
        (979, 928),
        (499, 501),
        16,
        false,
    ),
    pin(
        "md_320-preset_ntsc",
        [0, 0, 0, 0],
        (903, 929),
        (500, 502),
        300,
        true,
    ),
    pin(
        "md_320-preset_pal",
        [0, 0, 0, 0],
        (916, 767),
        (500, 502),
        -165581,
        true,
    ),
    pin(
        "nes_pal-preset_pal",
        [0, 0, 0, 0],
        (924, 822),
        (500, 502),
        -139,
        true,
    ),
    pin(
        "md_320-generic_15-pi",
        [0, 0, 0, 0],
        (973, 927),
        (500, 499),
        -16,
        false,
    ),
    pin(
        "rtype-generic_15",
        [0, 0, 0, 0],
        (999, 984),
        (500, 507),
        0,
        false,
    ),
    // A PAL PlayStation game on a Pi: the 256 lines of PCSX ReARMed at
    // 49.747 Hz in the 50.08 Hz mode of the composite output. Accepted
    // (OP-128): a TV has a fixed field rate, so the game runs at the rate
    // of the screen, 0.67 % fast, and below 1 % the player is not told.
    pin(
        "ps1_320_pal_pi-pal",
        [0, 0, 0, 0],
        (1000, 988),
        (500, 500),
        6693,
        false,
    ),
    pin(
        "ps1_320_pcsx-generic_15",
        [0, 0, 0, 0],
        (970, 995),
        (500, 501),
        0,
        false,
    ),
    // Accepted (OP-128): the PAL RGB preset has a fixed field rate of
    // 50.00 Hz, so a 49.761 Hz game runs at the rate of the screen, 0.48 %
    // fast. A CRT shows the two rates in the status, with no alert and no
    // notice below 1 %. The shape is the console's within 0.1 %.
    pin(
        "ps1_320_pal-preset_pal",
        [0, 0, 0, 0],
        (924, 986),
        (500, 502),
        4802,
        true,
    ),
    // The 288 lines of Beetle PSX HW, one on each line of the PAL field, at
    // the width of the console's dot clock. Accepted (OP-128): a TV has a
    // fixed field rate, so the game runs at the rate of the screen, 0.64 %
    // fast, and below 1 % the player is not told.
    pin(
        "ps1_320_pal-pal",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        6410,
        false,
    ),
    // 288 lines at 49.761 Hz (Beetle PSX HW) and 256 lines at 49.747 Hz
    // (PCSX ReARMed) on a 15 kHz tube that shows the 288 lines of the
    // 625-line standard: the 256 lines leave a border above and below, as on
    // a console.
    pin(
        "ps1_320_pal-generic_15",
        [0, 0, 0, 0],
        (980, 990),
        (501, 504),
        0,
        false,
    ),
    pin(
        "ps1_320_pal_pi-generic_15-pi",
        [0, 0, 0, 0],
        (979, 889),
        (500, 510),
        201,
        false,
    ),
    // The Dreamcast and Naomi cases: 480i at 1:1 where the GPU sends
    // interlace, 480p at 1:1 on the console's VGA line on 31 kHz, 240
    // lines doubled on 31 kHz, the TV rules, a 1080p panel, and a turned
    // Naomi game.
    // The Dreamcast and the Naomi draw 640 clocks of 13.5 MHz, 47.41 us:
    // about 3.5 % of the visible line of a 15 kHz tube stays black.
    pin(
        "dc_480i-generic_15",
        [0, 0, 0, 0],
        (963, 997),
        (500, 499),
        0,
        false,
    ),
    pin(
        "dc_480i-arcade_15",
        [0, 0, 0, 0],
        (998, 998),
        (501, 501),
        0,
        false,
    ),
    pin(
        "dc_240p-generic_15",
        [0, 0, 0, 0],
        (966, 995),
        (500, 501),
        0,
        false,
    ),
    pin(
        "naomi_480i-generic_15",
        [0, 0, 0, 0],
        (963, 997),
        (500, 499),
        0,
        false,
    ),
    // On 31 kHz the console's VGA line: 640 clocks of 27 MHz, 23.70 us,
    // on a monitor set up for the 640x480 of a PC (25.42 us), so the
    // picture is 93.2 % of the width, centred, as a real Dreamcast.
    pin(
        "dc_480p-pc_31_120",
        [0, 0, 0, 0],
        (932, 1000),
        (500, 500),
        0,
        false,
    ),
    pin(
        "dc_480p-arcade_31",
        [0, 0, 0, 0],
        (932, 1000),
        (500, 500),
        0,
        false,
    ),
    pin(
        "naomi_480p-arcade_31",
        [0, 0, 0, 0],
        (932, 1000),
        (500, 500),
        0,
        false,
    ),
    pin(
        "dc_240p-arcade_31",
        [0, 0, 0, 0],
        (933, 1000),
        (500, 500),
        0,
        false,
    ),
    pin(
        "dc_480p-arcade_15_25_31",
        [0, 0, 0, 0],
        (932, 1000),
        (500, 500),
        0,
        false,
    ),
    pin(
        "dc_480p-d9800",
        [0, 0, 0, 0],
        (932, 1000),
        (500, 500),
        0,
        false,
    ),
    pin(
        "naomi_480p-arcade_15_25_31",
        [0, 0, 0, 0],
        (932, 1000),
        (500, 500),
        0,
        false,
    ),
    pin(
        "naomi_480p-pc_31_120",
        [0, 0, 0, 0],
        (932, 1000),
        (500, 500),
        0,
        false,
    ),
    pin(
        "naomi_480p-d9800",
        [0, 0, 0, 0],
        (932, 1000),
        (500, 500),
        0,
        false,
    ),
    pin(
        "dc_480i-ntsc",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        -66,
        false,
    ),
    pin(
        "dc_480i-pal",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        -66,
        false,
    ),
    pin(
        "dc_240p-ntsc",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        3743,
        false,
    ),
    pin(
        "dc_480p-panel_1080",
        [0, 0, 0, 0],
        (667, 889),
        (500, 500),
        934,
        true,
    ),
    pin(
        "naomi_480p-panel_1080",
        [0, 0, 0, 0],
        (667, 889),
        (500, 500),
        934,
        true,
    ),
    pin(
        "dc_240p-panel_1080",
        [0, 0, 0, 0],
        (750, 1000),
        (500, 500),
        2841,
        true,
    ),
    pin(
        "naomi_480p_r270-arcade_31",
        [0, 0, 0, 0],
        (563, 1000),
        (500, 500),
        0,
        false,
    ),
    // The turned Naomi game on a turned 31 kHz tube: the board line is the
    // mode line, so it gets the console's VGA line, 93.2 % of the line.
    pin(
        "naomi_480p_r270-arcade_31-o90",
        [0, 0, 0, 0],
        (932, 1000),
        (500, 500),
        0,
        false,
    ),
    pin(
        "ps1_320-panel_1080-1x",
        [0, 0, 0, 0],
        (667, 889),
        (500, 500),
        2908,
        true,
    ),
    pin(
        "ps1_320-panel_1080-3x",
        [0, 0, 0, 0],
        (667, 889),
        (500, 500),
        2908,
        true,
    ),
    pin(
        "ps1_320-panel_1440-1x",
        [0, 0, 0, 0],
        (750, 1000),
        (500, 500),
        2908,
        true,
    ),
    pin(
        "ps1_320-panel_1440-3x",
        [0, 0, 0, 0],
        (750, 1000),
        (500, 500),
        2908,
        true,
    ),
    pin(
        "ps1_320-panel_2160-1x",
        [0, 0, 0, 0],
        (750, 1000),
        (500, 500),
        2908,
        true,
    ),
    pin(
        "ps1_320-panel_2160-3x",
        [0, 0, 0, 0],
        (750, 1000),
        (500, 500),
        2908,
        true,
    ), // The Pi 3 and Pi 4 DPI on their clock grids. The PAL 512i game runs
    // at the rate of its 625-line frame, 50.000 Hz on a Pi 4 and
    // 50.033 Hz on a Pi 3, so its speed changes.
    pin(
        "ps1_480i_pcsx-generic_15-pi4",
        [0, 0, 0, 0],
        (973, 994),
        (499, 498),
        -267,
        false,
    ),
    pin(
        "ps1_480i_pcsx-generic_15-pi4-flicker",
        [0, 0, 0, 0],
        (973, 994),
        (499, 498),
        -267,
        false,
    ),
    pin(
        "dc_480i-generic_15-pi4",
        [0, 0, 0, 0],
        (970, 991),
        (503, 501),
        -66,
        false,
    ),
    pin(
        "naomi_480i-generic_15-pi4",
        [0, 0, 0, 0],
        (970, 991),
        (503, 501),
        -66,
        false,
    ),
    pin(
        "naomi_480p_r270-generic_15-pi4-o90",
        [0, 0, 0, 0],
        (970, 991),
        (503, 501),
        -66,
        false,
    ),
    pin(
        "ps1_320-generic_15-pi3",
        [0, 0, 0, 0],
        (971, 995),
        (500, 501),
        -66,
        false,
    ),
    pin(
        "ps1_320-generic_15-pi4",
        [0, 0, 0, 0],
        (976, 991),
        (499, 502),
        0,
        false,
    ),
    pin(
        "snes_256-generic_15-pi4",
        [0, 0, 0, 0],
        (967, 932),
        (501, 499),
        -49,
        false,
    ),
    pin(
        "vga_480p-pc_31_120-pi3",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        -516,
        false,
    ),
    pin(
        "vga_480p-pc_31_120-pi3_plld",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        200,
        false,
    ),
    pin(
        "ps1_480i-generic_15-pi3",
        [0, 0, 0, 0],
        (976, 991),
        (502, 501),
        216,
        false,
    ),
    pin(
        "ps1_480i-generic_15-pi4",
        [0, 0, 0, 0],
        (976, 991),
        (501, 501),
        0,
        false,
    ),
    pin(
        "ps1_512i_pal-generic_15-pi3",
        [0, 0, 0, 0],
        (977, 889),
        (497, 501),
        5466,
        true,
    ),
    pin(
        "ps1_512i_pal-generic_15-pi4",
        [0, 0, 0, 0],
        (976, 889),
        (496, 501),
        4802,
        true,
    ),
    pin(
        "vga_480p-arcade_31-pi3",
        [0, 0, 0, 0],
        (1000, 1000),
        (500, 500),
        -516,
        false,
    ),
    pin(
        "neogeo_320-generic_15",
        [0, 0, 0, 0],
        (1000, 928),
        (500, 505),
        0,
        false,
    ),
    pin(
        "kinst-generic_15",
        [0, 0, 0, 0],
        (999, 992),
        (500, 505),
        0,
        false,
    ),
];

/// The screen types of the gate, one contact sheet each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ScreenType {
    /// A CRT in a mode below 20 kHz.
    Crt15,
    /// A CRT in a mode from 20 kHz to 28 kHz.
    Crt25,
    /// A CRT in a mode at 28 kHz or more.
    Crt31,
    /// An NTSC TV.
    Ntsc,
    /// A PAL TV.
    Pal,
    /// A flat panel.
    Panel,
}

/// The verdict of a case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Every rule holds.
    Pass,
    /// Every rule holds but the shape, which is the accepted value.
    Accepted(Accepted),
    /// The reasons the case fails.
    Fail(Vec<String>),
}

/// One case of the gate.
#[derive(Debug, Clone)]
pub struct GateRow {
    /// The case name.
    pub name: String,
    /// The screen type of its sheet.
    pub screen: ScreenType,
    /// Its measures.
    pub measures: Measures,
    /// Its verdict.
    pub verdict: Verdict,
}

/// The pictures of the two fields of an interlaced case, as the product
/// renders them: field 1, field 2, and the two fields as the eye sees
/// them. A case with the flicker filter on shows the filtered fields.
#[derive(Debug, Clone)]
pub struct FieldPictures {
    /// The case name.
    pub name: String,
    /// The pictures, in that order.
    pub pictures: [Rgb; 3],
}

/// The result of the gate: the rows, the glass of each row, and the field
/// pictures of the interlaced cases.
#[derive(Debug)]
pub struct GateRun {
    /// One row per case.
    pub rows: Vec<GateRow>,
    /// The glass of each row at the tile size, as the player sees it.
    pub tiles: Vec<Option<Rgb>>,
    /// The fields of each interlaced case.
    pub fields: Vec<FieldPictures>,
}

/// The size of each field picture, in pixels.
pub const FIELD_PICTURE_SIZE: (u32, u32) = (720, 540);

/// Every stored case: the golden cases, then [`GATE_CASES`].
pub fn gate_cases() -> Vec<GoldenCase> {
    (0..GOLDEN_COUNT)
        .map(golden_case)
        .chain(GATE_CASES)
        .collect()
}

/// Runs every stored case, measures the card on the glass, and gives each
/// its verdict. The glass of each row is `tile` pixels.
///
/// # Errors
///
/// [`RunError`] when a case does not run.
pub fn run_gate(tables: &Tables, tile: (u32, u32)) -> Result<GateRun, RunError> {
    run_cases(tables, &gate_cases(), tile)
}

/// [`run_gate`] for the cases `cases`.
///
/// # Errors
///
/// [`RunError`] when a case does not run.
pub fn run_cases(
    tables: &Tables,
    cases: &[GoldenCase],
    tile: (u32, u32),
) -> Result<GateRun, RunError> {
    let options = GlassOptions {
        overscan_permille: None,
        size: tile,
        turn: Turn::R0,
    };
    let mut run = GateRun {
        rows: Vec::new(),
        tiles: Vec::new(),
        fields: Vec::new(),
    };
    for stored in cases {
        let name = stored.0;
        let mut case = stored_case(tables, stored)?;
        // The glass turns after it is drawn: a screen on its side draws
        // into the box turned, so the picture fits the tile once turned.
        let size = if case.settings.orientation()?.screen.across() {
            (tile.1, tile.1 * tile.1 / tile.0.max(1))
        } else {
            tile
        };
        let glass_options = GlassOptions { size, ..options };
        let (mut outcome, frame) = simulate_with_reference_card(&mut case, &glass_options)?;
        measure_card(&case, &frame, None, &mut outcome);
        if case.settings.flicker_filter()? {
            let check = filter_check(&case, &glass_options, &outcome)?;
            if let Some(p) = outcome.measures.picture.as_mut() {
                p.filter_check = check;
            }
        }
        if let Some(shown) = outcome.wire.shown.as_ref().filter(|s| s.mode.interlace) {
            let glass = glass_of(&case, &shown.mode, None);
            let size = glass.picture_size(FIELD_PICTURE_SIZE);
            let fb = &shown.frame_buffer;
            run.fields.push(FieldPictures {
                name: name.to_owned(),
                pictures: [
                    field_picture(&glass, &shown.mode, fb, size, 1),
                    field_picture(&glass, &shown.mode, fb, size, 2),
                    glass.render(&shown.mode, fb, size),
                ],
            });
        }
        let measures = outcome.measures;
        run.rows.push(GateRow {
            name: name.to_owned(),
            screen: screen_type(&measures),
            verdict: verdict(name, &measures, ACCEPTED, PINNED),
            measures,
        });
        run.tiles.push(outcome.glass_image);
    }
    Ok(run)
}

/// What the flicker filter of `case`, which has it on, changes in
/// `outcome`: the same case runs again with the filter off. `None` when
/// either run shows no picture.
///
/// # Errors
///
/// [`RunError`] when the case with the filter off does not run.
fn filter_check(
    case: &Case,
    options: &GlassOptions,
    outcome: &Outcome,
) -> Result<Option<FilterCheck>, RunError> {
    let mut off = case.clone();
    off.settings.set("flicker_filter=off")?;
    let (off_outcome, _) = simulate_with_reference_card(&mut off, options)?;
    let (Some(on), Some(off)) = (&outcome.wire.shown, &off_outcome.wire.shown) else {
        return Ok(None);
    };
    let off_flicker = off_outcome
        .measures
        .picture
        .as_ref()
        .and_then(|p| p.fields)
        .map(|f| f.flicker_permille);
    Ok(Some(FilterCheck {
        off_flicker_permille: off_flicker,
        same_frame_buffer: on.frame_buffer == off.frame_buffer,
    }))
}

/// The screen type of the case of `m`.
pub fn screen_type(m: &Measures) -> ScreenType {
    match m.class.as_str() {
        "panel" => ScreenType::Panel,
        "tv" if m.display == "pal" => ScreenType::Pal,
        "tv" => ScreenType::Ntsc,
        _ => match m.picture.as_ref().map(|p| p.mode.line_rate_mhz) {
            Some(rate) if rate >= CRT_31KHZ_MIN_LINE_RATE_MHZ => ScreenType::Crt31,
            Some(rate) if rate >= CRT_15KHZ_CLASS_MAX_LINE_RATE_MHZ => ScreenType::Crt25,
            _ => ScreenType::Crt15,
        },
    }
}

/// The verdict of case `name` with measures `m`, the accepted values
/// `accepted` and the stored values `pinned`.
pub fn verdict(name: &str, m: &Measures, accepted: &[Accepted], pinned: &[Pinned]) -> Verdict {
    let Some(p) = &m.picture else {
        return Verdict::Fail(vec!["no picture".into()]);
    };
    let mut why = Vec::new();
    let accept = accepted.iter().find(|a| a.case == name);
    match (p.glass_shape, accept) {
        (None, _) => why.push("no test card on the glass".to_owned()),
        (Some(shape), Some(a)) => {
            let error = shape.verdict_error_permille();
            if (error - a.error_permille).abs() > ACCEPTED_MATCH_PERMILLE {
                why.push(format!(
                    "shape {} is not the accepted {}",
                    signed(error),
                    signed(a.error_permille)
                ));
            }
        }
        (Some(shape), None) => {
            let error = shape.verdict_error_permille();
            if error.abs() > SHAPE_MAX_PERMILLE {
                why.push(format!(
                    "shape {} ({})",
                    signed(error),
                    shape.verdict_reference()
                ));
            }
        }
    }
    match pinned.iter().find(|v| v.case == name) {
        Some(v) => why.extend(differences(p, v)),
        None => why.push(format!("no stored values; measured {}", pin_text(name, p))),
    }
    if p.dropped_lines > 0 {
        why.push(format!("{} lines dropped", p.dropped_lines));
    }
    // A CRT shows each game pixel at a whole number of mode pixels with the
    // nearest filter: a width from the timing keeps it, a scale does not.
    if let Some(c) = p
        .columns
        .filter(|c| m.class == "crt" && p.filter == "nearest" && !c.even)
    {
        why.push(format!(
            "uneven columns: {} to {} mode pixels a source column",
            c.narrowest, c.widest
        ));
    }
    if p.player.upright == Some(false) {
        why.push("not upright".into());
    }
    if let Some(f) = p.fields {
        let off = (f.field_offset_milli - FIELD_OFFSET_MILLI).abs();
        if !f.own_lines || off > FIELD_OFFSET_TOLERANCE_MILLI {
            why.push(format!(
                "fields do not pair: offset {} of a line",
                milli_text(u64::try_from(f.field_offset_milli).unwrap_or(0))
            ));
        }
        match f.source_lines {
            Some(lines) if lines.own => {}
            Some(lines) => why.push(format!(
                "the fields do not carry their own source lines: {} lines in both",
                lines.shared
            )),
            None => why.push("the source lines of the fields are not read".into()),
        }
    }
    why.extend(filter_faults(m, p));
    why.extend(disagreements(p));
    match (why.is_empty(), accept) {
        (true, Some(a)) => Verdict::Accepted(*a),
        (true, None) => Verdict::Pass,
        (false, _) => Verdict::Fail(why),
    }
}

/// The faults of the flicker filter of a case with it on: on an
/// interlaced mode of a CRT or a TV the flicker must drop below the
/// flicker of the same case with the filter off, and anywhere else the
/// frame buffer must not change.
fn filter_faults(m: &Measures, p: &Picture) -> Vec<String> {
    let Some(check) = p.filter_check else {
        return Vec::new();
    };
    let tube = m.class != "panel";
    match (p.fields, tube) {
        (Some(f), true) => match check.off_flicker_permille {
            Some(off) if f.flicker_permille < off => Vec::new(),
            Some(off) => vec![format!(
                "the flicker filter is on and the flicker does not drop: {} against {} with it off",
                permille(f.flicker_permille),
                permille(off)
            )],
            None => vec!["the flicker with the filter off is not read".into()],
        },
        _ if check.same_frame_buffer => Vec::new(),
        _ => vec!["the flicker filter changes a picture with no interlaced mode on a tube".into()],
    }
}

/// The bound of the speed of the stored case `case`: tighter on a pixel
/// clock grid.
fn speed_match_ppm(case: &str) -> i64 {
    if case.split('-').any(|part| GRID_GPUS.contains(&part)) {
        SPEED_MATCH_GRID_PPM
    } else {
        SPEED_MATCH_PPM
    }
}

/// Where the picture `p` differs from the stored values `v`.
fn differences(p: &Picture, v: &Pinned) -> Vec<String> {
    let mut out = Vec::new();
    let cut = [
        p.cropped.top,
        p.cropped.bottom,
        p.cropped.left,
        p.cropped.right,
    ];
    if cut != v.cut {
        out.push(format!("lines cut {cut:?}, stored {:?}", v.cut));
    }
    let fill = (p.fill_w_permille, p.fill_h_permille);
    if fill.0.abs_diff(v.fill.0) > FILL_MATCH_PERMILLE
        || fill.1.abs_diff(v.fill.1) > FILL_MATCH_PERMILLE
    {
        out.push(format!("fill {fill:?}, stored {:?}", v.fill));
    }
    match p.glass_centre_permille {
        Some(c)
            if c.0.abs_diff(v.centre.0) <= CENTRE_MATCH_PERMILLE
                && c.1.abs_diff(v.centre.1) <= CENTRE_MATCH_PERMILLE => {}
        Some(c) => out.push(format!("centre {c:?}, stored {:?}", v.centre)),
        None => out.push("no lit picture on the glass".into()),
    }
    if (p.mode_speed_ppm - v.speed_ppm).abs() > speed_match_ppm(v.case)
        || p.speed_alert != v.speed_alert
    {
        out.push(format!(
            "speed {} ppm (alert {}), stored {} ppm (alert {})",
            p.mode_speed_ppm, p.speed_alert, v.speed_ppm, v.speed_alert
        ));
    }
    out
}

/// The values of `p` as the source text of a [`Pinned`] entry for `name`,
/// so a new case can be stored after a person has looked at it.
pub fn pin_text(name: &str, p: &Picture) -> String {
    let c = &p.cropped;
    let centre = p.glass_centre_permille.unwrap_or_default();
    format!(
        "pin(\"{name}\", [{}, {}, {}, {}], ({}, {}), ({}, {}), {}, {})",
        c.top,
        c.bottom,
        c.left,
        c.right,
        p.fill_w_permille,
        p.fill_h_permille,
        centre.0,
        centre.1,
        p.mode_speed_ppm,
        p.speed_alert
    )
}

/// The places where two measures of the simulator disagree: the crop of
/// the scene against the sides of the border in the frame buffer, the
/// part the glass model hides against the sides of the border on the
/// glass, and the speed of the timing against the speed of the mode.
fn disagreements(p: &Picture) -> Vec<String> {
    let mut out = Vec::new();
    let sides = |e: &Edges<u32>| [e.top, e.bottom, e.left, e.right];
    let seen = |e: &Edges<bool>| [e.top, e.bottom, e.left, e.right];
    let names = ["top", "bottom", "left", "right"];
    if let Some(wire) = &p.border_on_wire {
        for ((cut, shows), side) in sides(&p.cropped).into_iter().zip(seen(wire)).zip(names) {
            if (cut == 0) != shows {
                out.push(format!("crop {cut} at the {side}, border shows: {shows}"));
            }
        }
    }
    if let Some(glass) = &p.border_on_glass {
        let cut = sides(&p.cropped);
        let hidden = sides(&p.glass_hidden);
        for (((cut, hidden), shows), side) in
            cut.into_iter().zip(hidden).zip(seen(glass)).zip(names)
        {
            let wrong = cut == 0 && ((hidden == 0 && !shows) || (hidden >= 2 && shows));
            if wrong {
                out.push(format!(
                    "glass hides {hidden} at the {side}, border shows: {shows}"
                ));
            }
        }
    }
    if let Some(shape) = p.glass_shape {
        let off = (shape.core_error_permille - p.model_aspect_error_permille).abs();
        // With lines scaled by a fraction, the edge of the circle shows on
        // the nearest mode line, so the light can differ from the geometry
        // by one mode line over the height of the circle.
        let circle_lines = u64::from(p.dest.h) * CIRCLE_LINES_MIN_PERMILLE / 1000;
        let quantum = if p.scale_y_whole {
            0
        } else {
            i64::try_from(1000_u64.div_ceil(circle_lines.max(1))).unwrap_or(i64::MAX)
        };
        if off > MODEL_AGREE_PERMILLE + quantum {
            out.push(format!(
                "shape from the light {}, from the model {}",
                signed(shape.core_error_permille),
                signed(p.model_aspect_error_permille)
            ));
        }
    }
    if (p.mode_speed_ppm - p.speed_ppm).abs() > SPEED_AGREE_PPM {
        out.push(format!(
            "speed of the mode {} ppm, of the timing {} ppm",
            p.mode_speed_ppm, p.speed_ppm
        ));
    }
    out
}

fn signed(permille: i64) -> String {
    let sign = if permille < 0 { "-" } else { "+" };
    let a = permille.abs();
    format!("{sign}{}.{}%", a / 10, a % 10)
}

impl ScreenType {
    /// Every type, in sheet order.
    pub const ALL: [Self; 6] = [
        Self::Crt15,
        Self::Crt25,
        Self::Crt31,
        Self::Ntsc,
        Self::Pal,
        Self::Panel,
    ];

    /// The file name of its sheet.
    pub fn file_stem(self) -> &'static str {
        match self {
            Self::Crt15 => "crt_15khz",
            Self::Crt25 => "crt_25khz",
            Self::Crt31 => "crt_31khz",
            Self::Ntsc => "ntsc",
            Self::Pal => "pal",
            Self::Panel => "panel",
        }
    }
}

impl Verdict {
    /// `PASS`, `ACCEPTED` or `FAIL`.
    pub fn word(&self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::Accepted(_) => "ACCEPTED",
            Self::Fail(_) => "FAIL",
        }
    }

    /// The verdict with its reason.
    pub fn text(&self) -> String {
        match self {
            Self::Pass => "PASS".into(),
            Self::Accepted(a) => match a.open_point {
                Some(op) => format!("ACCEPTED {} ({op}): {}", signed(a.error_permille), a.reason),
                None => format!("ACCEPTED {}: {}", signed(a.error_permille), a.reason),
            },
            Self::Fail(why) => format!("FAIL: {}", why.join("; ")),
        }
    }
}

/// The header of [`row_text`].
pub const HEADER: &str = "| case | display | mode | ref | shape (a) core | shape (b) console | fill w/h | lines cut t/b/l/r | dropped | flicker (filter off) | verdict |\n| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |";

/// One row of the gate table.
pub fn row_text(row: &GateRow) -> String {
    let m = &row.measures;
    let Some(p) = &m.picture else {
        return format!(
            "| {} | {} | no picture | | | | | | | | {} |",
            row.name,
            m.display,
            row.verdict.text()
        );
    };
    let (core, console) = shape_texts(p);
    let flicker = flicker_text(p).unwrap_or_else(|| "-".to_owned());
    format!(
        "| {} | {} | {} | {} | {core} | {console} | {} / {} | {}/{}/{}/{} | {} | {flicker} | {} |",
        row.name,
        m.display,
        mode_text(p),
        reference_text(p),
        permille(p.fill_w_permille),
        permille(p.fill_h_permille),
        p.cropped.top,
        p.cropped.bottom,
        p.cropped.left,
        p.cropped.right,
        p.dropped_lines,
        row.verdict.text()
    )
}

/// The flicker of an interlaced picture, with the flicker of the same case
/// with the filter off after it for a case with the filter on; `None` for
/// a progressive picture.
fn flicker_text(p: &Picture) -> Option<String> {
    let f = p.fields?;
    let on = permille(f.flicker_permille);
    Some(match p.filter_check.and_then(|c| c.off_flicker_permille) {
        Some(off) => format!("{on} ({})", permille(off)),
        None => on,
    })
}

/// The glass shape error against reference (a) and against reference
/// (b), as text.
fn shape_texts(p: &Picture) -> (String, String) {
    match p.glass_shape {
        None => ("-".into(), "-".into()),
        Some(s) => (
            signed(s.core_error_permille),
            s.console.map_or("-".into(), |c| {
                format!("{} ({})", signed(c.error_permille), c.name)
            }),
        ),
    }
}

/// The reference of the card and the verdict of `p`.
fn reference_text(p: &Picture) -> &'static str {
    p.glass_shape.map_or("-", |s| s.verdict_reference())
}

fn permille(p: u32) -> String {
    format!("{}.{}%", p / 10, p % 10)
}

fn mode_text(p: &Picture) -> String {
    let rate = milli_text(p.mode.field_rate_mhz);
    format!(
        "{}x{}{} {}Hz",
        p.mode.hactive,
        p.mode.vactive,
        scan_letter(p.mode.interlace, p.mode.doublescan),
        &rate[..rate.len() - 1]
    )
}

/// The whole table of the gate, with a count line at the end.
pub fn table(rows: &[GateRow]) -> String {
    let mut out = String::from(HEADER);
    out.push('\n');
    for row in rows {
        out.push_str(&row_text(row));
        out.push('\n');
    }
    let count = |word: &str| rows.iter().filter(|r| r.verdict.word() == word).count();
    out.push_str(&format!(
        "\n{} cases: {} pass, {} accepted, {} fail\n",
        rows.len(),
        count("PASS"),
        count("ACCEPTED"),
        count("FAIL")
    ));
    out
}

/// The colour of a verdict on a sheet.
const PASS_COLOR: [u8; 3] = [0x80, 0xE0, 0x80];

/// The contact sheet of screen type `screen`: the glass of each of its
/// rows with the case name, the mode, the shape against both references
/// and the verdict under it. `None` when no case has that type.
pub fn gate_sheet(
    run: &GateRun,
    screen: ScreenType,
    tile: (u32, u32),
) -> Option<(Rgb, Vec<Label>)> {
    let cells: Vec<Cell<'_>> = run
        .rows
        .iter()
        .zip(&run.tiles)
        .filter(|(row, _)| row.screen == screen)
        .map(|(row, glass)| gate_cell(row, glass.as_ref()))
        .collect();
    if cells.is_empty() {
        return None;
    }
    Some(sheet(&cells, 4, tile, 4, &card_legend()))
}

fn gate_cell<'a>(row: &GateRow, glass: Option<&'a Rgb>) -> Cell<'a> {
    let (color, mark) = match row.verdict {
        Verdict::Pass => (PASS_COLOR, None),
        Verdict::Accepted(_) => (NOTE_COLOR, Some(NOTE_COLOR)),
        Verdict::Fail(_) => (LOOK_COLOR, Some(LOOK_COLOR)),
    };
    let m = &row.measures;
    let (mode, shape, extra) = match &m.picture {
        Some(p) => {
            let (core, console) = shape_texts(p);
            let flicker = flicker_text(p).map_or(String::new(), |t| format!(" flicker {t}"));
            let shape = match p.glass_shape {
                Some(g) if g.console.is_some() => {
                    format!("ref: console {console}  (core 4:3 {core})")
                }
                Some(_) => format!("ref: core 4:3 {core}"),
                None => "ref: no card read".to_owned(),
            };
            (
                format!("{} {}", m.display, mode_text(p)),
                shape,
                format!(
                    "cut {} drop {}{flicker}",
                    p.cropped.top + p.cropped.bottom + p.cropped.left + p.cropped.right,
                    p.dropped_lines
                ),
            )
        }
        None => (m.display.clone(), "no picture".into(), String::new()),
    };
    Cell {
        picture: glass,
        lines: vec![
            (format!("{} {}", row.verdict.word(), row.name), color),
            (mode, LABEL_COLOR),
            (shape, LABEL_COLOR),
            (extra, LABEL_COLOR),
        ],
        mark,
    }
}

#[cfg(test)]
mod tests {
    use neptron_types::{Filter, Orientation, Rect, Rotation, TvStandard};

    use super::super::card::GlassShape;
    use super::super::measure::Measures;
    use super::super::redraw;
    use super::super::run::finish;
    use super::super::wire::Shown;
    use super::*;
    use crate::golden::workspace_root;

    /// Runs the stored cases `range` of [`gate_cases`] and checks that none
    /// fails and that a case is accepted exactly when it has a value in
    /// [`ACCEPTED`].
    fn assert_cases(range: std::ops::Range<usize>) -> GateRun {
        let tables = Tables::load(&workspace_root()).unwrap();
        let cases = gate_cases();
        let run = run_cases(&tables, &cases[range], (64, 48)).unwrap();
        for row in &run.rows {
            assert!(
                !matches!(row.verdict, Verdict::Fail(_)),
                "{}: {}",
                row.name,
                row.verdict.text()
            );
            let named = ACCEPTED.iter().any(|a| a.case == row.name);
            assert_eq!(
                matches!(row.verdict, Verdict::Accepted(_)),
                named,
                "{}",
                row.name
            );
        }
        run
    }

    use super::super::cli::{
        GOLDEN_CASES, INTERLACED_CASES, INTERNAL_CASES, TATE_CASES, WIDTH_CASES,
    };

    #[test]
    fn the_reference_cases_pass_the_gate() {
        assert_cases(0..GOLDEN_CASES.len());
    }

    #[test]
    fn the_tate_cases_pass_the_gate() {
        let first = GOLDEN_CASES.len();
        assert_cases(first..first + TATE_CASES.len());
    }

    /// The interlaced cases pass, and their fields pair: field 2 half a
    /// line below field 1, and each carries its own source lines. The
    /// flicker of the card is 3.4 % to 3.5 % of white on a 480i mode with
    /// the filter off.
    #[test]
    fn the_interlaced_cases_pass_the_gate_and_their_fields_pair() {
        let first = GOLDEN_CASES.len() + TATE_CASES.len();
        let run = assert_cases(first..first + INTERLACED_CASES.len());
        let interlaced: Vec<_> = run
            .rows
            .iter()
            .filter_map(|r| {
                r.measures
                    .picture
                    .as_ref()?
                    .fields
                    .map(|f| (r.name.as_str(), f))
            })
            .collect();
        let names: Vec<&str> = interlaced.iter().map(|(n, _)| *n).collect();
        assert_eq!(
            names,
            [
                "ps1_480i_pcsx-generic_15-pi4",
                "ps1_480i-ntsc",
                "ps1_480i-pal"
            ]
        );
        let flicker = [34, 35, 35];
        for ((name, f), flicker) in interlaced.into_iter().zip(flicker) {
            assert_eq!(f.field_offset_milli, FIELD_OFFSET_MILLI, "{name}");
            assert!(f.own_lines, "{name}");
            assert_eq!(f.source_lines.map(|l| (l.own, l.shared)), Some((true, 0)));
            assert_eq!(f.flicker_permille, flicker, "{name}");
        }
    }

    #[test]
    fn the_width_cases_pass_the_gate() {
        let first = GOLDEN_CASES.len() + TATE_CASES.len() + INTERLACED_CASES.len();
        assert_cases(first..first + WIDTH_CASES.len());
    }

    /// The cases of the internal resolution pass, and each pair at 1x and
    /// 3x has the same mode, destination, fill and centre; the 3x case
    /// draws its source at 3 times the size, and the scene keeps the crop
    /// of the native picture.
    #[test]
    fn a_gl_source_at_3x_has_the_mode_and_the_place_of_native() {
        let first =
            GOLDEN_CASES.len() + TATE_CASES.len() + INTERLACED_CASES.len() + WIDTH_CASES.len();
        assert_cases(first..first + INTERNAL_CASES.len());
        let tables = Tables::load(&workspace_root()).unwrap();
        let options = GlassOptions {
            overscan_permille: None,
            size: (64, 48),
            turn: Turn::R0,
        };
        let mut dests = Vec::new();
        for pair in INTERNAL_CASES.chunks(2) {
            let mut seen = Vec::new();
            for stored in pair {
                let mut case = stored_case(&tables, stored).unwrap();
                let (mut outcome, frame) =
                    simulate_with_reference_card(&mut case, &options).unwrap();
                measure_card(&case, &frame, None, &mut outcome);
                let shown = outcome.wire.shown.expect("a picture");
                let picture = outcome.measures.picture.expect("measures");
                seen.push((
                    shown.mode,
                    shown.scene.dest,
                    shown.scene.crop,
                    (picture.fill_w_permille, picture.fill_h_permille),
                    picture.glass_centre_permille,
                    shown.picture_scale,
                ));
            }
            let (native, scaled) = (seen[0], seen[1]);
            assert_eq!(native.5, 1, "{}", pair[0].0);
            assert_eq!(scaled.5, 3, "{}", pair[1].0);
            assert_eq!(
                (native.0, native.1, native.2, native.3, native.4),
                (scaled.0, scaled.1, scaled.2, scaled.3, scaled.4),
                "{} and {}",
                pair[0].0,
                pair[1].0
            );
            dests.push(native.1);
        }
        let rect = |x, y, w, h| Rect { x, y, w, h };
        assert_eq!(
            dests,
            [
                rect(320, 60, 1_280, 960),
                rect(320, 0, 1_920, 1_440),
                rect(480, 0, 2_879, 2_160),
            ],
            "the destinations of docs/spec/internal-resolution.md, 4.1"
        );
    }

    /// A GL source at 3x takes native on a CRT and with the scanlines on a
    /// panel, as the rule of the app gives.
    #[test]
    fn a_gl_source_takes_native_on_a_crt_and_with_scanlines() {
        let tables = Tables::load(&workspace_root()).unwrap();
        let options = GlassOptions {
            overscan_permille: None,
            size: (64, 48),
            turn: Turn::R0,
        };
        for (display, sets) in [
            ("generic_15", &["internal_resolution=3x"][..]),
            (
                "1920x1080@60",
                &["internal_resolution=3x", "scanlines=on"][..],
            ),
        ] {
            let mut case = tables.named_case(display, "ps1_320", sets).unwrap();
            let (outcome, _) = simulate_with_reference_card(&mut case, &options).unwrap();
            let shown = outcome.wire.shown.expect("a picture");
            assert_eq!(shown.picture_scale, 1, "{display}");
        }
    }

    /// The first gate cases that are not flicker cases.
    const KHZ_25_CASES: usize = 4;
    /// The flicker cases, after the 25 kHz cases.
    const FLICKER_CASES: usize = 4;
    const PAL_CASES: usize = 7;

    #[test]
    fn the_25_khz_cases_pass_the_gate() {
        assert_cases(GOLDEN_COUNT..GOLDEN_COUNT + KHZ_25_CASES);
    }

    /// The flicker cases pass with the product's own filter: on an
    /// interlaced mode of a CRT and a TV the scene blends and the flicker
    /// of the fields drops; on a progressive mode and a flat panel the
    /// scene does not blend and the frame buffer is the one with the
    /// filter off.
    #[test]
    fn the_flicker_cases_pass_and_the_filter_lowers_the_flicker() {
        let first = GOLDEN_COUNT + KHZ_25_CASES;
        let run = assert_cases(first..first + FLICKER_CASES);
        let facts: Vec<_> = run
            .rows
            .iter()
            .map(|r| {
                let p = picture(&r.measures);
                let check = p.filter_check.expect("the filter is checked");
                (
                    r.name.as_str(),
                    p.vertical_blend.as_str(),
                    p.fields.map(|f| f.flicker_permille),
                    check.off_flicker_permille,
                    check.same_frame_buffer,
                )
            })
            .collect();
        const PI4_ON: u32 = 17;
        const NTSC_ON: u32 = 18;
        assert_eq!(
            facts,
            [
                (
                    "ps1_480i_pcsx-generic_15-pi4-flicker",
                    "flicker",
                    Some(PI4_ON),
                    Some(34),
                    false
                ),
                (
                    "ps1_480i-ntsc-flicker",
                    "flicker",
                    Some(NTSC_ON),
                    Some(35),
                    false
                ),
                ("ps1_320-generic_15-flicker", "none", None, None, true),
                ("ps1_480i-panel_1080-flicker", "none", None, None, true),
            ]
        );
    }

    /// On a PAL TV with the answer 50 Hz a 60 Hz game has the 50 Hz picture
    /// of before the 60 Hz rule, with the bars and the speed alert, and its
    /// 60 Hz twin has the 525-line mode at the game's speed. A 50 Hz game
    /// keeps the 50 Hz mode.
    #[test]
    fn the_pal_cases_at_50_hz_keep_the_picture_of_the_625_line_system() {
        let first = GOLDEN_COUNT + KHZ_25_CASES + FLICKER_CASES;
        let run = assert_cases(first..first + PAL_CASES);
        let facts: Vec<_> = run
            .rows
            .iter()
            .map(|r| {
                let p = picture(&r.measures);
                (
                    r.name.as_str(),
                    p.mode.vactive,
                    p.mode.field_rate_mhz,
                    p.speed_alert,
                )
            })
            .collect();
        assert_eq!(
            facts,
            [
                ("ps1_320-pal-50hz", 288, 50_080, true),
                ("ps1_480i-pal-50hz", 576, 50_000, true),
                ("snes_256-pal-50hz", 288, 50_080, true),
                ("snes_512-pal-50hz", 288, 50_080, true),
                ("md_320-pal-50hz", 288, 50_080, true),
                ("md_256-pal-50hz", 288, 50_080, true),
                ("nes_pal-pal", 288, 50_080, false),
            ]
        );
        let tables = Tables::load(&workspace_root()).unwrap();
        for (name, ..) in &facts[..6] {
            let twin = name.trim_end_matches("-50hz");
            let (_, display, gpu, source, sets) =
                gate_cases().into_iter().find(|c| c.0 == twin).unwrap();
            let case = tables.named_case_on(display, gpu, source, sets).unwrap();
            assert_eq!(case.screen.profile, TvStandard::Pal60.profile(), "{twin}");
        }
    }

    /// The cases of the console's width on a 15 kHz CRT
    /// (`docs/spec/console-line-width.md`) pass, and the Neo Geo set gets
    /// one mode from the `neogeo` and the `arcade` folder.
    #[test]
    fn the_console_width_cases_pass_and_a_board_has_one_mode_in_both_folders() {
        let first = GOLDEN_COUNT + KHZ_25_CASES + FLICKER_CASES + PAL_CASES;
        let run = assert_cases(first..GOLDEN_COUNT + GATE_CASES.len());
        let mode = |name: &str| {
            let row = run.rows.iter().find(|r| r.name == name).unwrap();
            picture(&row.measures).mode
        };
        assert_eq!(
            mode("neogeo-generic_15"),
            mode("neogeo_in_arcade-generic_15")
        );
        let console = |name: &str| {
            let row = run.rows.iter().find(|r| r.name == name).unwrap();
            picture(&row.measures)
                .glass_shape
                .as_ref()
                .and_then(|s| s.console.map(|c| c.name))
        };
        assert_eq!(console("neogeo-generic_15"), Some("Neo Geo"));
        assert_eq!(console("cps2-generic_15"), Some("CPS"));
        assert_eq!(console("rtype-generic_15"), None, "a board with no timing");
    }

    /// A Dreamcast or Naomi frame on a 31 kHz monitor set up for the VGA
    /// picture gets the line of the console's VGA output: 640 clocks of
    /// 27 MHz (320 of 13.5 MHz) within 0.1 % at about the VGA line, the
    /// console's shape, and 23.70 us of the 25.42 us window, so it is
    /// about 932 per mille wide.
    #[test]
    fn a_dreamcast_on_a_monitor_set_up_for_vga_gets_its_vga_line() {
        let tables = Tables::load(&workspace_root()).unwrap();
        let cases: Vec<GoldenCase> = gate_cases()
            .into_iter()
            .filter(|c| SET_UP_FOR_VGA.contains(&c.0))
            .collect();
        assert_eq!(cases.len(), SET_UP_FOR_VGA.len());
        let run = run_cases(&tables, &cases, (64, 48)).unwrap();
        for row in &run.rows {
            let p = picture(&row.measures);
            let m = p.mode;
            let active_ps = u64::from(m.hactive) * 1_000_000_000_000 / u64::from(m.pclock_hz);
            assert!(
                active_ps.abs_diff(23_703_703) <= 23_704,
                "{}: {} active clocks of {} Hz, {active_ps} ps",
                row.name,
                m.hactive,
                m.pclock_hz
            );
            // The line of Switchres stays: the field rate of the core over
            // the lines of the mode, within 0.5 % of the VGA line.
            assert!(
                m.line_rate_mhz.abs_diff(31_468_531) < 157_000,
                "{}: {} mHz",
                row.name,
                m.line_rate_mhz
            );
            let shape = p.glass_shape.expect("the card on the glass");
            assert_eq!(shape.verdict_reference(), "console", "{}", row.name);
            assert!(
                shape.verdict_error_permille().abs() <= SHAPE_MAX_PERMILLE,
                "{}: {}",
                row.name,
                shape.verdict_error_permille()
            );
            assert!(
                (925..=940).contains(&p.fill_w_permille),
                "{}: {}",
                row.name,
                p.fill_w_permille
            );
        }
    }

    /// Every stored case whose source has a console timing finds a row
    /// for the width and the rate of its frame, so no case that the gate
    /// judges against the console falls to the reference of the core for
    /// a missing row. A source with no key has no timing.
    #[test]
    fn every_case_of_a_console_source_finds_its_timing_row() {
        let tables = Tables::load(&workspace_root()).unwrap();
        let mut judged = 0;
        for (name, display, gpu, source, sets) in gate_cases() {
            let case = tables.named_case_on(display, gpu, source, sets).unwrap();
            let g = case.source.geometry;
            match super::super::consoles::key_of(source) {
                Some(_) if source != "rtype" => {
                    let console = super::super::consoles::console_of(source, g.refresh_mhz)
                        .unwrap_or_else(|| panic!("{name}: no timing for {source}"));
                    let width = g.width;
                    assert!(
                        console.dot_clock_hz(width, false).is_some(),
                        "{name}: no row for {width}"
                    );
                    judged += 1;
                }
                _ => assert!(
                    super::super::consoles::timing_of(source).is_none(),
                    "{name}: {source} has a timing but no key"
                ),
            }
        }
        assert!(judged > 40, "{judged}");
    }

    /// Every accepted value names one stored case, once, and every stored
    /// case has its stored values, once.
    #[test]
    fn every_accepted_value_names_one_stored_case() {
        let cases = gate_cases();
        for case in &cases {
            assert_eq!(
                PINNED.iter().filter(|v| v.case == case.0).count(),
                1,
                "{}",
                case.0
            );
        }
        assert_eq!(PINNED.len(), cases.len());
        for a in ACCEPTED {
            assert_eq!(
                cases.iter().filter(|c| c.0 == a.case).count(),
                1,
                "{}",
                a.case
            );
            assert_eq!(
                ACCEPTED.iter().filter(|b| b.case == a.case).count(),
                1,
                "{}",
                a.case
            );
            assert!(a.error_permille.abs() > SHAPE_MAX_PERMILLE, "{}", a.case);
        }
    }

    /// The measures of the stored case `name` after `change` makes the
    /// placement of the engine wrong on purpose, with the card of its
    /// reference. With `redraw_fb` the frame buffer is drawn again for the
    /// changed scene, as a renderer would; without it, the scene and the
    /// picture disagree.
    fn mutated(name: &str, redraw_fb: bool, change: impl FnOnce(&mut Shown, &Rgb)) -> Measures {
        let tables = Tables::load(&workspace_root()).unwrap();
        let stored = gate_cases().into_iter().find(|c| c.0 == name).unwrap();
        let mut case = stored_case(&tables, &stored).unwrap();
        let options = GlassOptions {
            overscan_permille: None,
            size: (64, 48),
            turn: Turn::R0,
        };
        let (outcome, frame) = simulate_with_reference_card(&mut case, &options).unwrap();
        let mut wire = outcome.wire;
        let shown = wire.shown.as_mut().unwrap();
        change(shown, &frame);
        if redraw_fb {
            shown.frame_buffer = redraw::draw(&shown.mode, &frame, &shown.scene).unwrap();
        }
        let mut outcome = finish(&case, &frame, &options, Orientation::NORMAL, wire);
        measure_card(&case, &frame, None, &mut outcome);
        outcome.measures
    }

    fn picture(m: &Measures) -> &Picture {
        m.picture.as_ref().unwrap()
    }

    /// The verdict of the gate for the stored case `name`.
    fn judged(name: &str, m: &Measures) -> Verdict {
        verdict(name, m, ACCEPTED, PINNED)
    }

    /// A stored case judged on the console reference; the mutations below
    /// change its placement.
    const CASE: &str = "ps1_320-ntsc";

    fn fails(m: &Measures) -> Vec<String> {
        match judged(CASE, m) {
            Verdict::Fail(why) => why,
            other => panic!("the gate does not fail: {other:?}"),
        }
    }

    #[test]
    fn the_case_as_the_engine_places_it_passes() {
        let m = mutated(CASE, true, |_, _| {});
        assert_eq!(judged(CASE, &m), Verdict::Pass);
        let shape = picture(&m).glass_shape.unwrap();
        assert_eq!(shape.verdict_reference(), "console");
    }

    /// A picture squeezed by 5 % across, on the card of the console: the
    /// shape fails.
    /// The measures of the flicker case `name` as the gate gives them,
    /// with the check of its filter.
    fn flicker_case(name: &str) -> Measures {
        let tables = Tables::load(&workspace_root()).unwrap();
        let case = gate_cases().into_iter().find(|c| c.0 == name).unwrap();
        let run = run_cases(&tables, &[case], (64, 48)).unwrap();
        run.rows[0].measures.clone()
    }

    /// A filter that does not lower the flicker of an interlaced mode
    /// fails: the same flicker as with the filter off, or more.
    #[test]
    fn a_filter_that_does_not_lower_the_flicker_fails_the_gate() {
        let name = "ps1_480i_pcsx-generic_15-pi4-flicker";
        let mut m = flicker_case(name);
        assert!(!matches!(judged(name, &m), Verdict::Fail(_)));
        let on = picture(&m).fields.unwrap().flicker_permille;
        for off in [on, on.saturating_sub(1)] {
            m.picture.as_mut().unwrap().filter_check = Some(FilterCheck {
                off_flicker_permille: Some(off),
                same_frame_buffer: false,
            });
            let Verdict::Fail(why) = judged(name, &m) else {
                panic!("the gate does not fail with {off} off and {on} on");
            };
            assert!(why.iter().any(|w| w.contains("does not drop")), "{why:?}");
        }
    }

    /// A filter that changes a progressive picture or a picture on a flat
    /// panel fails.
    #[test]
    fn a_filter_that_changes_a_progressive_mode_or_a_panel_fails_the_gate() {
        for name in ["ps1_320-generic_15-flicker", "ps1_480i-panel_1080-flicker"] {
            let mut m = flicker_case(name);
            let before = judged(name, &m);
            assert!(!matches!(before, Verdict::Fail(_)), "{name}: {before:?}");
            m.picture.as_mut().unwrap().filter_check = Some(FilterCheck {
                off_flicker_permille: None,
                same_frame_buffer: false,
            });
            let Verdict::Fail(why) = judged(name, &m) else {
                panic!("{name}: the gate does not fail");
            };
            assert!(
                why.iter().any(|w| w.contains("changes a picture")),
                "{name}: {why:?}"
            );
        }
    }

    /// A width made by a scale of the picture, not by the timing of the
    /// line: 2.5 % wider with the nearest filter on a 15 kHz CRT. Some
    /// source columns get one mode pixel more, and the gate fails.
    #[test]
    fn a_width_that_scales_the_pixels_fails_the_gate() {
        let name = "snes_256-generic_15";
        let m = mutated(name, true, |s, _| {
            let d = s.scene.dest;
            let w = d.w * 1025 / 1000;
            s.scene.dest.x -= i32::try_from((w - d.w) / 2).unwrap();
            s.scene.dest.w = w;
            s.scene.filter = Filter::Nearest;
        });
        let columns = picture(&m).columns.unwrap();
        assert!(!columns.even, "{columns:?}");
        let Verdict::Fail(why) = judged(name, &m) else {
            panic!("passes");
        };
        assert!(
            why.iter().any(|w| w.starts_with("uneven columns")),
            "{why:?}"
        );
        // The same case as the engine places it has even columns.
        let m = mutated(name, true, |_, _| {});
        assert!(picture(&m).columns.unwrap().even);
        assert_eq!(judged(name, &m), Verdict::Pass);
    }

    /// A position step that also changes the width: the clock 3 % faster
    /// at the same totals makes the picture 3 % narrower, and the fill of
    /// the stored position case fails.
    #[test]
    fn a_position_step_that_changes_the_width_fails_the_gate() {
        let name = "snes_256-generic_15-left3";
        assert_eq!(judged(name, &mutated(name, true, |_, _| {})), Verdict::Pass);
        let m = mutated(name, true, |s, _| {
            s.mode.pclock_hz = s.mode.pclock_hz / 1000 * 1030;
        });
        let Verdict::Fail(why) = judged(name, &m) else {
            panic!("passes");
        };
        assert!(why.iter().any(|w| w.starts_with("fill")), "{why:?}");
    }

    #[test]
    fn a_squeeze_of_5_percent_fails_the_gate() {
        let m = mutated(CASE, true, |s, _| {
            let w = s.scene.dest.w * 95 / 100;
            s.scene.dest.x += i32::try_from((s.scene.dest.w - w) / 2).unwrap();
            s.scene.dest.w = w;
            s.scene.filter = Filter::SharpBilinear;
        });
        let why = fails(&m);
        assert!(why.iter().any(|w| w.starts_with("shape")), "{why:?}");
    }

    /// A picture shrunk by 5 % on both axes, near its shape: the fill
    /// fails.
    #[test]
    fn a_shrink_of_5_percent_fails_the_gate() {
        let m = mutated(CASE, true, |s, _| {
            let d = s.scene.dest;
            let (w, h) = (d.w * 95 / 100, d.h * 95 / 100);
            s.scene.dest = Rect {
                x: d.x + i32::try_from((d.w - w) / 2).unwrap(),
                y: d.y + i32::try_from((d.h - h) / 2).unwrap(),
                w,
                h,
            };
            s.scene.filter = Filter::SharpBilinear;
        });
        let why = fails(&m);
        assert!(why.iter().any(|w| w.starts_with("fill")), "{why:?}");
    }

    /// A new crop of 8 lines at the top and the bottom that the border of
    /// the frame buffer agrees with: the lines cut fail.
    #[test]
    fn a_new_crop_of_8_lines_fails_the_gate() {
        let m = mutated(CASE, true, |s, _| cut_scene(s));
        let p = picture(&m);
        assert!(disagreements(p).is_empty(), "{:?}", disagreements(p));
        let why = fails(&m);
        assert!(why.iter().any(|w| w.starts_with("lines cut")), "{why:?}");
    }

    /// The picture moved 8 lines down. On NTSC it leaves the mode at the
    /// bottom, so the lines cut fail; in the 288-line field of a PAL TV at
    /// 50 Hz it stays in the field, so the centre of the picture on the
    /// glass fails.
    #[test]
    fn a_shift_of_8_lines_fails_the_gate() {
        let m = mutated(CASE, true, |s, _| s.scene.dest.y += 8);
        let why = fails(&m);
        assert!(why.iter().any(|w| w.starts_with("lines cut")), "{why:?}");
        let pal = "ps1_320-pal-50hz";
        let m = mutated(pal, true, |s, _| s.scene.dest.y += 8);
        let Verdict::Fail(why) = judged(pal, &m) else {
            panic!("passes");
        };
        assert!(why.iter().any(|w| w.starts_with("centre")), "{why:?}");
        assert!(!why.iter().any(|w| w.starts_with("lines cut")), "{why:?}");
    }

    /// A picture turned upside down fails.
    #[test]
    fn a_turned_picture_fails_the_gate() {
        let m = mutated(CASE, true, |s, _| s.scene.rotation = Rotation::R180);
        assert_eq!(picture(&m).player.upright, Some(false));
        assert!(fails(&m).iter().any(|w| w == "not upright"));
    }

    /// 240 lines pressed into 224 with nearest drop 16 lines and fail.
    #[test]
    fn a_dropped_line_fails_the_gate() {
        let m = mutated(CASE, true, |s, _| {
            s.scene.dest.h = 224;
            s.scene.filter = Filter::Nearest;
        });
        assert_eq!(picture(&m).dropped_lines, 16);
        assert!(fails(&m).iter().any(|w| w == "16 lines dropped"));
    }

    /// A 240-line picture doubled into the 480i mode: both fields carry
    /// the same source lines, and the case fails.
    #[test]
    fn a_240p_frame_doubled_into_480i_fails_the_pairing() {
        let name = "ps1_480i-ntsc";
        let m = mutated(name, true, |s, _| {
            s.scene.crop = Rect {
                h: s.scene.crop.h / 2,
                ..s.scene.crop
            };
        });
        let lines = picture(&m).fields.unwrap().source_lines.unwrap();
        assert!(!lines.own);
        assert_eq!(lines.shared, 240);
        let Verdict::Fail(why) = judged(name, &m) else {
            panic!("passes");
        };
        assert!(
            why.iter().any(|w| w.contains("own source lines")),
            "{why:?}"
        );
    }

    /// The crop drawn but not said by the scene: the crop and the border
    /// of the frame buffer disagree, and the case fails.
    #[test]
    fn a_scene_that_hides_its_crop_fails_the_gate() {
        let m = mutated(CASE, false, |s, card| {
            let mut wrong = s.scene;
            cut_scene_facts(&mut wrong);
            s.frame_buffer = redraw::draw(&s.mode, card, &wrong).unwrap();
        });
        assert!(fails(&m).iter().any(|w| w.contains("border shows")));
    }

    fn cut_scene(s: &mut Shown) {
        cut_scene_facts(&mut s.scene);
    }

    fn cut_scene_facts(s: &mut super::super::wire::SceneFacts) {
        s.crop = Rect {
            y: 8,
            h: s.crop.h - 16,
            ..s.crop
        };
    }

    /// A mode read back at another rate than the timing of the policy
    /// says: the two speeds disagree, and the speed differs from the stored
    /// one.
    #[test]
    fn a_mode_at_another_rate_fails_the_gate() {
        let m = mutated(CASE, false, |s, _| {
            s.mode.pclock_hz = s.mode.pclock_hz * 5 / 6;
        });
        let why = fails(&m);
        assert!(
            why.iter().any(|w| w.starts_with("speed of the mode")),
            "{why:?}"
        );
        assert!(why.iter().any(|w| w.starts_with("speed ")), "{why:?}");
    }

    fn measures(shape: i64) -> Measures {
        let mut p = super::super::survey::tests::picture();
        p.model_aspect_error_permille = shape;
        p.glass_centre_permille = Some((500, 500));
        p.glass_shape = Some(GlassShape {
            shown_milli: 1_333,
            core_milli: 1_333,
            core_error_permille: shape,
            console: None,
            border_error_permille: None,
        });
        Measures {
            display: "ntsc".into(),
            class: "tv".into(),
            gpu: "g".into(),
            source: "s".into(),
            settings: "auto/exact".into(),
            offer: "offered".into(),
            picture: Some(p),
            no_picture: None,
        }
    }

    const ACCEPT: Accepted = Accepted {
        case: "c",
        error_permille: -91,
        reason: "r",
        open_point: Some("OP-122"),
    };

    /// The stored values of the case "c" of [`measures`].
    const PIN: [Pinned; 1] = [pin("c", [0; 4], (1000, 1000), (500, 500), 0, false)];

    #[test]
    fn a_shape_off_by_more_than_one_percent_fails() {
        assert_eq!(verdict("c", &measures(10), &[], &PIN), Verdict::Pass);
        assert_eq!(verdict("c", &measures(-10), &[], &PIN), Verdict::Pass);
        assert!(matches!(
            verdict("c", &measures(11), &[], &PIN),
            Verdict::Fail(_)
        ));
    }

    #[test]
    fn an_accepted_value_holds_only_while_the_shape_is_that_value() {
        assert_eq!(
            verdict("c", &measures(-90), &[ACCEPT], &PIN),
            Verdict::Accepted(ACCEPT)
        );
        assert!(matches!(
            verdict("c", &measures(-60), &[ACCEPT], &PIN),
            Verdict::Fail(_)
        ));
        assert!(
            matches!(
                verdict("c", &measures(0), &[ACCEPT], &PIN),
                Verdict::Fail(_)
            ),
            "a fixed shape makes the acceptance stale"
        );
        assert!(matches!(
            verdict("d", &measures(-90), &[ACCEPT], &PIN),
            Verdict::Fail(_)
        ));
    }

    #[test]
    fn a_dropped_line_a_wrong_turn_and_no_card_fail() {
        let mut m = measures(0);
        m.picture.as_mut().unwrap().dropped_lines = 2;
        assert!(matches!(verdict("c", &m, &[], &PIN), Verdict::Fail(_)));
        let mut m = measures(0);
        m.picture.as_mut().unwrap().player.upright = Some(false);
        assert!(matches!(verdict("c", &m, &[], &PIN), Verdict::Fail(_)));
        let mut m = measures(0);
        m.picture.as_mut().unwrap().glass_shape = None;
        assert!(matches!(verdict("c", &m, &[], &PIN), Verdict::Fail(_)));
    }

    /// A scene that says nothing is cut while the border does not show in
    /// the frame buffer: the simulator disagrees with itself, and the case
    /// fails.
    #[test]
    fn two_measures_that_disagree_fail() {
        let mut m = measures(0);
        m.picture.as_mut().unwrap().border_on_wire = Some(Edges {
            top: false,
            bottom: true,
            left: true,
            right: true,
        });
        let Verdict::Fail(why) = verdict("c", &m, &[], &PIN) else {
            panic!("passes");
        };
        assert!(why[0].contains("top"), "{why:?}");
        let mut m = measures(0);
        m.picture.as_mut().unwrap().mode_speed_ppm = -166_000;
        assert!(matches!(verdict("c", &m, &[], &PIN), Verdict::Fail(_)));
    }

    #[test]
    fn a_grid_case_takes_the_tighter_speed_bound() {
        for case in [
            "snes_256-generic_15-pi4",
            "vga_480p-pc_31_120-pi3_plld",
            "ps1_480i-generic_15-pi3",
            "md_320-generic_15-pi",
        ] {
            assert_eq!(speed_match_ppm(case), SPEED_MATCH_GRID_PPM, "{case}");
        }
        for case in ["snes_256-generic_15", "ps1_480i_pcsx-generic_15-pi5"] {
            assert_eq!(speed_match_ppm(case), SPEED_MATCH_PPM, "{case}");
        }
    }
}
