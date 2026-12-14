//! One case of the screen simulator: a display, a source and the display
//! settings, parsed from the command line. Pure: the callers read the
//! files.

use std::collections::BTreeMap;
use std::fmt;

use neptron_platform::Matrix;
use neptron_settings::{PICTURE_STEPS_MAX, Schema, internal_resolution_scale};
use neptron_types::{
    GpuCaps, Modeline, MonitorKind, MonitorProfile, Orientation, PclockGrid, Rotation,
    SourceGeometry, TvStandard,
};
use neptron_video::{
    PictureAdjust, PolicySettings, REFERENCE_SOURCES, ScanlineSettings, SettingsError,
    flicker_filter, policy_settings, scanline_settings, standard_for_game, tv_60hz_games,
    with_display_choices,
};

/// The GPU entry of `data/hardware/matrix.toml` for a CRT and a panel:
/// the bench PC.
pub const DEFAULT_GPU: &str = "intel_gen9";
/// The GPU entry for a TV: the composite output of the Raspberry Pi.
pub const DEFAULT_TV_GPU: &str = "pi_vc4_composite";

/// The names of [`REFERENCE_SOURCES`], in its order.
pub const REFERENCE_NAMES: [&str; 10] = [
    "gb",
    "snes",
    "psx",
    "nes_pal",
    "amiga_pal",
    "psx_480i",
    "neogeo",
    "mk",
    "ddonpach",
    "dos_vga",
];

/// The widths of the SNES in play: the key `widths` of
/// `data/systems/snes.toml`.
pub const SNES_WIDTHS: [u16; 2] = [256, 512];
/// The widths of the Mega Drive in play: the key `widths` of
/// `data/systems/megadrive.toml`.
pub const MEGA_DRIVE_WIDTHS: [u16; 2] = [320, 256];
/// The widths of a PlayStation game, the most used first: the key `widths`
/// of `data/systems/psx.toml`.
pub const PLAYSTATION_WIDTHS: [u16; 5] = [320, 256, 640, 512, 368];

/// The sources of a system with the widths that its system data names, as
/// the app runs a game of that system: the SNES and the Mega Drive at each
/// width they draw in play; the PlayStation with the frame and the rate
/// that each core reports (`docs/spec/playstation.md`, section 5): Beetle
/// PSX HW on the PC at its five widths in 240p at 59.826 Hz, in 480i at
/// 59.940 Hz and a PAL game of 288 lines at 49.761 Hz, and PCSX ReARMed on
/// a Pi (`_pcsx`, `_pi`) at 59.817 Hz in 240p and 480i and a PAL game of
/// 256 lines at 49.747 Hz; and a 640x480 progressive VGA frame at 60 Hz
/// with no widths (DOS, the Dreamcast VGA cable); and the Dreamcast as
/// Flycast sends it (`docs/spec/dreamcast.md`, section 4.5): one full
/// 640x480 frame at 59.944 Hz, which the cable rule makes interlaced on an
/// interlaced cable (`dc_480i`) and progressive on VGA (`dc_480p`), and a
/// 240-line game at 59.830 Hz. The rates are worked from the registers
/// of the video chip (OP-150) until the GL trace gives the real ones.
pub const SYSTEM_SOURCES: [(&str, &[u16], SourceGeometry); 19] = [
    (
        "snes_256",
        &SNES_WIDTHS,
        system_source(256, 224, 60_099, false),
    ),
    (
        "snes_512",
        &SNES_WIDTHS,
        system_source(512, 224, 60_099, false),
    ),
    (
        "md_320",
        &MEGA_DRIVE_WIDTHS,
        system_source(320, 224, 59_922, false),
    ),
    (
        "md_256",
        &MEGA_DRIVE_WIDTHS,
        system_source(256, 224, 59_922, false),
    ),
    (
        "ps1_320",
        &PLAYSTATION_WIDTHS,
        system_source(320, 240, 59_826, false),
    ),
    (
        "ps1_256",
        &PLAYSTATION_WIDTHS,
        system_source(256, 240, 59_826, false),
    ),
    (
        "ps1_368",
        &PLAYSTATION_WIDTHS,
        system_source(368, 240, 59_826, false),
    ),
    (
        "ps1_512",
        &PLAYSTATION_WIDTHS,
        system_source(512, 240, 59_826, false),
    ),
    (
        "ps1_640",
        &PLAYSTATION_WIDTHS,
        system_source(640, 240, 59_826, false),
    ),
    (
        "ps1_480i",
        &PLAYSTATION_WIDTHS,
        system_source(640, 480, 59_940, true),
    ),
    (
        "ps1_320_pcsx",
        &PLAYSTATION_WIDTHS,
        system_source(320, 240, PCSX_NTSC_MHZ, false),
    ),
    (
        "ps1_480i_pcsx",
        &PLAYSTATION_WIDTHS,
        system_source(640, 480, PCSX_NTSC_MHZ, true),
    ),
    (
        "ps1_320_pal",
        &PLAYSTATION_WIDTHS,
        system_source(320, 288, 49_761, false),
    ),
    (
        "ps1_320_pal_pi",
        &PLAYSTATION_WIDTHS,
        system_source(320, 256, PCSX_PAL_MHZ, false),
    ),
    (
        "ps1_512i_pal",
        &PLAYSTATION_WIDTHS,
        system_source(640, 512, 49_761, true),
    ),
    ("vga_480p", &[], system_source(640, 480, 60_000, false)),
    (
        "dc_480i",
        &[],
        system_source(640, 480, DREAMCAST_480_MHZ, true),
    ),
    (
        "dc_480p",
        &[],
        system_source(640, 480, DREAMCAST_480_MHZ, false),
    ),
    (
        "dc_240p",
        &[],
        system_source(320, 240, DREAMCAST_240_MHZ, false),
    ),
];

/// The rate of a 480-line Dreamcast or Naomi frame, in millihertz: 525
/// lines of 858 pixels at the pixel clock of the video chip. LIKELY.
pub const DREAMCAST_480_MHZ: u32 = 59_944;
/// The rate of a 240-line Dreamcast frame, in millihertz: 263 lines of
/// 858 pixels, rounded. LIKELY.
pub const DREAMCAST_240_MHZ: u32 = 59_830;

/// The Naomi sources: the frames of the Dreamcast, with the arcade rules
/// of the policy (`PolicySettings::arcade`, OP-148). A Naomi game on a 15
/// kHz case takes `naomi_480i` by the cable rule; on 31 kHz and on a panel
/// it takes `naomi_480p`. `naomi_480p_r270` is a ROT270 set, which the
/// core turns by asking for a turn of 90 degrees.
///
/// Two frames of FinalBurn Neo follow. `neogeo_320` is a Neo Geo game 320
/// pixels wide at the board rate: the core reports 320 columns for a set
/// whose driver has 320, and for any set with its `Overscan` switch on
/// (`neo_run.cpp`). It has the timing key of the Neo Geo. `kinst` is
/// Killer Instinct, a Midway board with a disk image, 320x240
/// (`d_kinst.cpp`). It has no timing key, like every board with no console
/// timing.
pub const ARCADE_SYSTEM_SOURCES: [(&str, SourceGeometry); 5] = [
    (
        "naomi_480i",
        system_source(640, 480, DREAMCAST_480_MHZ, true),
    ),
    (
        "naomi_480p",
        system_source(640, 480, DREAMCAST_480_MHZ, false),
    ),
    (
        "naomi_480p_r270",
        SourceGeometry {
            rotation: Rotation::R90,
            ..system_source(640, 480, DREAMCAST_480_MHZ, false)
        },
    ),
    ("neogeo_320", system_source(320, 224, NEO_GEO_MHZ, false)),
    ("kinst", system_source(320, 240, KILLER_INSTINCT_MHZ, false)),
];

/// The rate of a Neo Geo board as FinalBurn Neo reports it, in millihertz,
/// as the `neogeo` reference source: 15625 / 264 Hz, which the core keeps
/// in hundredths of a hertz, cut down (`BurnSetRefreshRate`).
const NEO_GEO_MHZ: u32 = 59_180;

/// The rate of Killer Instinct as FinalBurn Neo reports it, in
/// millihertz: 6250000 / (406 x 261) Hz, in hundredths, cut down.
const KILLER_INSTINCT_MHZ: u32 = 58_980;

/// The rate that PCSX ReARMed reports for an NTSC game, in millihertz,
/// with `pcsx_rearmed_fractional_framerate = "enabled"` of
/// `data/cores/pcsx_rearmed.toml`: `53693175 / 263 / 3413` Hz
/// (`FPS_FRACTIONAL_NTSC`, `libpcsxcore/psxcounters.c` of the pinned
/// commit), 59.8173 Hz, progressive and interlaced alike.
pub const PCSX_NTSC_MHZ: u32 = 59_817;
/// The rate that PCSX ReARMed reports for a PAL game, in millihertz:
/// `53203425 / 314 / 3406` Hz (`FPS_FRACTIONAL_PAL`), 49.7468 Hz.
pub const PCSX_PAL_MHZ: u32 = 49_747;

const fn system_source(
    width: u16,
    height: u16,
    refresh_mhz: u32,
    interlaced: bool,
) -> SourceGeometry {
    SourceGeometry {
        width,
        height,
        refresh_mhz,
        aspect_milli: 1_333,
        interlaced,
        rotation: Rotation::R0,
    }
}

/// The reference sources that are arcade boards: the policy gives them
/// the arcade rules, as the app does for the systems `arcade` and
/// `neogeo`.
const REFERENCE_BOARDS: [&str; 3] = ["neogeo", "mk", "ddonpach"];

/// The display settings the tool reads, by their key in the settings
/// schema: the settings of the policy, then the screen orientation and the
/// game orientation, which the engine reads, and the picture position, one
/// value for the sum of the levels.
pub const SETTING_KEYS: [&str; 15] = [
    "display.style",
    "display.refresh_policy",
    "display.tv_width",
    "display.vertical",
    "display.panel_scale",
    "display.scanlines",
    "display.scanline_strength",
    "display.orientation",
    "display.rotation",
    "display.flicker_filter",
    "display.tv_60hz_games",
    "display.picture_h",
    "display.picture_v",
    "display.picture_width",
    "display.internal_resolution",
];

/// The horizontal blank of a panel mode, in pixels: the 80 pixels of CVT
/// reduced blanking version 2 (front porch 8, sync 32).
const PANEL_HBLANK_PX: u16 = 80;
/// The shortest vertical blank of a panel mode, in microseconds: the 460
/// us of CVT reduced blanking.
const PANEL_VBLANK_MIN_US: u64 = 460;

/// What the screen is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DisplaySpec {
    /// A preset of `data/monitors`.
    Preset(String),
    /// A TV on a composite encoder with this standard.
    Tv(TvStandard),
    /// A flat panel with one mode at its native size and rate.
    Panel {
        /// Width, in pixels.
        width: u16,
        /// Height, in lines.
        height: u16,
        /// Refresh rate, in millihertz.
        rate_mhz: u32,
    },
}

/// A display ready for the engine: its profile, its GPU caps and its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    /// The name in the output: the preset id, the standard or `WxH@R`.
    pub name: String,
    /// What it is.
    pub spec: DisplaySpec,
    /// The monitor profile the engine drives.
    pub profile: MonitorProfile,
    /// The GPU entry id.
    pub gpu: String,
    /// The caps of that entry for this output.
    pub caps: GpuCaps,
}

/// A source with its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// The name in the output.
    pub name: String,
    /// What the core draws.
    pub geometry: SourceGeometry,
    /// An arcade board: the policy takes the arcade rules.
    pub arcade: bool,
    /// The widths that the system of the source draws in play, from which
    /// the policy takes its horizontal strategy
    /// (`neptron_video::wide_strategy`). Empty for no system.
    pub widths: &'static [u16],
}

/// An arcade board of the arcade table of the repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    /// The set name, for example `rtype`.
    pub name: String,
    /// The frame as drawn, and its rate and turn.
    pub geometry: SourceGeometry,
}

/// The display settings of a case, by key, with the schema defaults for
/// the keys that are not given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    values: BTreeMap<&'static str, String>,
}

/// Why a case cannot be made.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CaseError {
    /// The size and rate text is not `WxH@RATE`.
    #[error("{text:?} is not WIDTHxHEIGHT@RATE, for example 1920x1080@60")]
    BadSize {
        /// The text that was given.
        text: String,
    },
    /// No GPU entry has this id.
    #[error("no GPU entry {id:?} in data/hardware/matrix.toml; the entries are: {known}")]
    UnknownGpu {
        /// The id that was given.
        id: String,
        /// Every id.
        known: String,
    },
    /// The capability table does not load.
    #[error("data/hardware/matrix.toml: {0}")]
    Matrix(String),
    /// A modifier of the GPU id is not one of [`GPU_MODIFIERS`], or does
    /// not apply to the entry.
    #[error("GPU {gpu:?}: {why}; the modifiers are: +interlace, +plld")]
    BadGpuModifier {
        /// The GPU text that was given.
        gpu: String,
        /// What is wrong.
        why: String,
    },
    /// The source name is no reference source and no arcade set.
    #[error(
        "no source {name:?}: not a reference source ({references}) and not a set of docs/spec/arcade-table.md ({boards})"
    )]
    UnknownSource {
        /// The name that was given.
        name: String,
        /// The reference names.
        references: String,
        /// The arcade set names.
        boards: String,
    },
    /// A setting key is not one the policy reads.
    #[error("no display setting {key:?}; the settings are: {known}")]
    UnknownSetting {
        /// The key that was given.
        key: String,
        /// Every key.
        known: String,
    },
    /// A setting is not `key=value`.
    #[error("{text:?} is not key=value")]
    BadSetting {
        /// The text that was given.
        text: String,
    },
    /// A setting value is not a choice of the schema.
    #[error(transparent)]
    Value(#[from] SettingsError),
    /// The aspect text is not `W:H`, a decimal or `par:W:H`.
    #[error("{text:?} is not an aspect: W:H, a decimal such as 1.333, or par:W:H")]
    BadAspect {
        /// The text that was given.
        text: String,
    },
    /// The internal resolution is not a value of the schema.
    #[error("{text:?} is not an internal resolution: native, 2x, 3x or 4x")]
    BadInternalResolution {
        /// The text that was given.
        text: String,
    },
    /// The turn is not 0, 90, 180 or 270.
    #[error("{text:?} is not a turn: 0, 90, 180 or 270")]
    BadRotation {
        /// The text that was given.
        text: String,
    },
    /// A picture position value is not a whole number of steps of the
    /// schema.
    #[error("{key} {text:?} is not a whole number of steps from -{max} to {max}")]
    BadStep {
        /// The key.
        key: &'static str,
        /// The text that was given.
        text: String,
        /// The most steps either way.
        max: i64,
    },
}

impl DisplaySpec {
    /// The display that `text` names: `WxH@RATE` is a flat panel; the key
    /// of a TV standard (`ntsc`, `pal`, ...) is a TV on the composite
    /// output; `preset:ID` or any other id is a preset of `data/monitors`.
    /// `ntsc` and `pal` are also presets of `data/monitors`: write
    /// `preset:ntsc` for the CRT preset.
    ///
    /// # Errors
    ///
    /// [`CaseError::BadSize`] for a panel size that does not parse.
    pub fn parse(text: &str) -> Result<Self, CaseError> {
        if let Some(id) = text.strip_prefix("preset:") {
            return Ok(Self::Preset(id.to_owned()));
        }
        if let Some(standard) = TvStandard::from_key(text) {
            return Ok(Self::Tv(standard));
        }
        if text.contains('x') && text.contains('@') {
            let (width, height, rate_mhz) = size_at_rate(text)?;
            return Ok(Self::Panel {
                width,
                height,
                rate_mhz,
            });
        }
        Ok(Self::Preset(text.to_owned()))
    }

    /// The name in the output.
    pub fn name(&self) -> String {
        match self {
            Self::Preset(id) => id.clone(),
            Self::Tv(standard) => standard.key().to_owned(),
            Self::Panel {
                width,
                height,
                rate_mhz,
            } => format!("{width}x{height}@{}", rate_text(*rate_mhz)),
        }
    }

    /// The GPU entry of this display when none is given.
    pub fn default_gpu(&self) -> &'static str {
        match self {
            Self::Tv(_) => DEFAULT_TV_GPU,
            Self::Preset(_) | Self::Panel { .. } => DEFAULT_GPU,
        }
    }
}

/// The modifiers that a GPU text can add to an entry id, each after a
/// `+`: `interlace` turns interlace on, the Pi 3 and 4 DPI with the vc4
/// DPI patch of the image; `plld` adds the clocks of `plld_per` at
/// 500 MHz to the grid, list B of a Pi 3 whose start reads that rate.
pub const GPU_MODIFIERS: [&str; 2] = ["interlace", "plld"];

/// The screen for `spec` with the GPU entry `gpu` of `matrix`, an id with
/// its [`GPU_MODIFIERS`]. A preset
/// profile comes from `load_preset`. A panel gets the widest digital
/// limits of the entry, the limits of its DisplayPort link on the bench
/// PC; a CRT and a TV get the analog caps.
///
/// # Errors
///
/// [`CaseError::UnknownGpu`] for an id that is not in the table,
/// [`CaseError::BadGpuModifier`] for a modifier that is not known or does
/// not apply, and the error of `load_preset`.
pub fn screen<E>(
    spec: &DisplaySpec,
    gpu: &str,
    matrix: &Matrix,
    load_preset: impl FnOnce(&str) -> Result<MonitorProfile, E>,
) -> Result<Screen, E>
where
    E: From<CaseError>,
{
    let mut parts = gpu.split('+');
    let id = parts.next().unwrap_or_default();
    let modifiers: Vec<&str> = parts.collect();
    let entry = matrix
        .entries()
        .iter()
        .find(|e| e.id == id)
        .ok_or_else(|| CaseError::UnknownGpu {
            id: id.to_owned(),
            known: matrix
                .entries()
                .iter()
                .map(|e| e.id.as_str())
                .collect::<Vec<_>>()
                .join(", "),
        })?;
    let (profile, digital) = match spec {
        DisplaySpec::Preset(id) => (load_preset(id)?, false),
        DisplaySpec::Tv(standard) => (standard.profile(), false),
        DisplaySpec::Panel {
            width,
            height,
            rate_mhz,
        } => (
            MonitorProfile {
                id: format!("panel_{width}x{height}"),
                kind: MonitorKind::FlatPanel {
                    modes: vec![panel_mode(*width, *height, *rate_mhz)],
                },
            },
            true,
        ),
    };
    let mut caps = entry.caps;
    if digital && let Some(link) = entry.digital.iter().max_by_key(|d| d.pclock_max_hz) {
        caps.pclock_max_hz = link.pclock_max_hz;
        caps.max_width = link.max_width;
        caps.max_height = link.max_height;
    }
    for modifier in modifiers {
        caps = modified(caps, modifier).map_err(|why| CaseError::BadGpuModifier {
            gpu: gpu.to_owned(),
            why,
        })?;
    }
    Ok(Screen {
        name: spec.name(),
        spec: spec.clone(),
        profile,
        gpu: gpu.to_owned(),
        caps,
    })
}

/// `caps` with one of [`GPU_MODIFIERS`], or what is wrong.
fn modified(caps: GpuCaps, modifier: &str) -> Result<GpuCaps, String> {
    match modifier {
        "interlace" => Ok(GpuCaps {
            interlace: true,
            ..caps
        }),
        "plld" => {
            let grid = caps
                .pclock_grid
                .ok_or_else(|| "+plld needs an entry with a pixel clock grid".to_owned())?;
            let plld_per = neptron_safety::ClockParent {
                name: "plld_per".to_owned(),
                rate_hz: neptron_safety::PLLD_PER_RATE_HZ,
            };
            let mut clocks = grid.clocks_khz().to_vec();
            clocks.extend(neptron_safety::pi3_plld_clocks_khz(&[plld_per], "plld_per"));
            clocks.sort_unstable();
            clocks.dedup();
            let grid = PclockGrid::from_khz(&clocks).map_err(|e| format!("+plld: {e}"))?;
            let top_hz = clocks.last().map_or(0, |&khz| khz.saturating_mul(1_000));
            Ok(GpuCaps {
                pclock_grid: Some(grid),
                pclock_max_hz: caps.pclock_max_hz.max(top_hz),
                ..caps
            })
        }
        other => Err(format!(
            "{other:?} is not a modifier: {}",
            GPU_MODIFIERS.join(", ")
        )),
    }
}

/// The screen that a game of `source` gets on `screen` with `settings`,
/// by the rule of the app (`standard_for_game`): on a TV of the standard
/// `pal`, a 60 Hz game gets the profile of `pal_60` with
/// `display.tv_60hz_games = 60hz`, the default, which is a TV that kept the
/// 60 Hz picture. The name stays the name of the display.
///
/// # Errors
///
/// [`CaseError::Value`] for a value of `display.tv_60hz_games` that the
/// schema refuses.
pub fn game_screen(
    screen: Screen,
    source: &Source,
    settings: &Settings,
) -> Result<Screen, CaseError> {
    let MonitorKind::Tv { standard } = screen.profile.kind else {
        return Ok(screen);
    };
    let games = tv_60hz_games(settings.get("display.tv_60hz_games"))?;
    let game = standard_for_game(standard, games, source.geometry.refresh_mhz);
    Ok(Screen {
        profile: game.profile(),
        ..screen
    })
}

/// The one mode of a panel: CVT reduced blanking v2, 80 pixels of horizontal
/// blank and at least 460 us of vertical blank, the pixel clock rounded
/// to whole kHz as a driver keeps it.
pub fn panel_mode(width: u16, height: u16, rate_mhz: u32) -> Modeline {
    let rate = u64::from(rate_mhz.max(1));
    // Lines of the whole frame: active / (1 - blank time x rate).
    let blank_parts = PANEL_VBLANK_MIN_US * rate;
    let whole = 1_000_000_000_u64.saturating_sub(blank_parts).max(1);
    let vtotal = (u64::from(height) * 1_000_000_000).div_ceil(whole);
    let vtotal = u16::try_from(vtotal.max(u64::from(height) + 6)).unwrap_or(u16::MAX);
    let htotal = width.saturating_add(PANEL_HBLANK_PX);
    let pclock_hz = u64::from(htotal) * u64::from(vtotal) * rate / 1_000;
    let pclock_hz = u32::try_from(pclock_hz.div_ceil(1_000) * 1_000).unwrap_or(u32::MAX);
    Modeline {
        pclock_hz,
        hactive: width,
        hsync_start: width.saturating_add(8),
        hsync_end: width.saturating_add(40),
        htotal,
        vactive: height,
        vsync_start: height.saturating_add(3),
        vsync_end: height.saturating_add(9),
        vtotal,
        interlace: false,
        doublescan: false,
        hsync_positive: true,
        vsync_positive: false,
    }
}

impl Source {
    /// The source `name`: a reference source, or an arcade set of
    /// `boards`.
    ///
    /// # Errors
    ///
    /// [`CaseError::UnknownSource`] when neither has the name.
    pub fn named(name: &str, boards: &[Board]) -> Result<Self, CaseError> {
        // The same set in the `arcade` folder: only its timing lookup
        // changes, by the folder.
        if let Some(bare) = name.strip_suffix(super::consoles::IN_ARCADE_SUFFIX) {
            let set = Self::named(bare, boards)?;
            if set.arcade {
                return Ok(Self {
                    name: name.to_owned(),
                    ..set
                });
            }
        }
        if let Some(i) = REFERENCE_NAMES.iter().position(|n| *n == name) {
            return Ok(Self {
                name: REFERENCE_NAMES[i].to_owned(),
                geometry: REFERENCE_SOURCES[i],
                arcade: REFERENCE_BOARDS.contains(&name),
                widths: &[],
            });
        }
        if let Some((name, widths, geometry)) = SYSTEM_SOURCES.iter().find(|s| s.0 == name) {
            return Ok(Self {
                name: (*name).to_owned(),
                geometry: *geometry,
                arcade: false,
                widths,
            });
        }
        if let Some((name, geometry)) = ARCADE_SYSTEM_SOURCES.iter().find(|s| s.0 == name) {
            return Ok(Self {
                name: (*name).to_owned(),
                geometry: *geometry,
                arcade: true,
                widths: &[],
            });
        }
        if let Some(board) = boards.iter().find(|b| b.name == name) {
            return Ok(Self {
                name: board.name.clone(),
                geometry: board.geometry,
                arcade: true,
                widths: &[],
            });
        }
        Err(CaseError::UnknownSource {
            name: name.to_owned(),
            references: REFERENCE_NAMES
                .iter()
                .chain(SYSTEM_SOURCES.iter().map(|s| &s.0))
                .chain(ARCADE_SYSTEM_SOURCES.iter().map(|s| &s.0))
                .copied()
                .collect::<Vec<_>>()
                .join(", "),
            boards: boards
                .iter()
                .map(|b| b.name.as_str())
                .collect::<Vec<_>>()
                .join(", "),
        })
    }

    /// A source given by hand: `WxH@RATE`, a display aspect (`W:H`, a
    /// decimal or the pixel aspect `par:W:H`), a turn and the interlace
    /// flag.
    ///
    /// # Errors
    ///
    /// [`CaseError`] for a size, an aspect or a turn that does not parse.
    pub fn by_hand(
        size: &str,
        aspect: Option<&str>,
        rotation: Option<&str>,
        interlaced: bool,
        arcade: bool,
    ) -> Result<Self, CaseError> {
        let (width, height, refresh_mhz) = size_at_rate(size)?;
        let aspect_milli = match aspect {
            None => 1_333,
            Some(text) => aspect_milli(text, width, height)?,
        };
        let rotation = match rotation {
            None => Rotation::R0,
            Some(text) => rotation_of(text)?,
        };
        Ok(Self {
            name: size.to_owned(),
            geometry: SourceGeometry {
                width,
                height,
                refresh_mhz,
                aspect_milli,
                interlaced,
                rotation,
            },
            arcade,
            widths: &[],
        })
    }
}

/// The boards of the arcade table: every heading
/// `` ### `name`: WxH frame, Rnn, R.RRR Hz `` of `docs/spec/arcade-table.md`.
/// FinalBurn Neo reports the 4:3 aspect of the frame as drawn for every
/// board, and no board is interlaced.
pub fn parse_arcade_table(text: &str) -> Vec<Board> {
    text.lines().filter_map(board_heading).collect()
}

fn board_heading(line: &str) -> Option<Board> {
    let rest = line.strip_prefix("### `")?;
    let (name, rest) = rest.split_once("`: ")?;
    let mut parts = rest.split(", ");
    let size = parts.next()?.strip_suffix(" frame")?;
    let rotation = rotation_of(parts.next()?.strip_prefix('R')?).ok()?;
    let rate = parts.next()?.strip_suffix(" Hz")?;
    let (w, h) = size.split_once('x')?;
    Some(Board {
        name: name.to_owned(),
        geometry: SourceGeometry {
            width: w.parse().ok()?,
            height: h.parse().ok()?,
            refresh_mhz: millis(rate)?,
            aspect_milli: 1_333,
            interlaced: false,
            rotation,
        },
    })
}

impl Settings {
    /// The schema defaults.
    pub fn defaults(schema: &Schema) -> Self {
        let values = SETTING_KEYS
            .iter()
            .map(|&key| {
                let value = schema
                    .get(key)
                    .map(|e| e.kind.default_value().to_string())
                    .unwrap_or_default();
                (key, value)
            })
            .collect();
        Self { values }
    }

    /// Sets `key=value`; the key can leave out `display.`.
    ///
    /// # Errors
    ///
    /// [`CaseError::BadSetting`] or [`CaseError::UnknownSetting`].
    pub fn set(&mut self, text: &str) -> Result<(), CaseError> {
        let (key, value) = text.split_once('=').ok_or_else(|| CaseError::BadSetting {
            text: text.to_owned(),
        })?;
        let full = if key.starts_with("display.") {
            key.to_owned()
        } else {
            format!("display.{key}")
        };
        let key =
            SETTING_KEYS
                .iter()
                .find(|k| **k == full)
                .ok_or_else(|| CaseError::UnknownSetting {
                    key: key.to_owned(),
                    known: SETTING_KEYS.join(", "),
                })?;
        self.values.insert(key, value.to_owned());
        Ok(())
    }

    /// The value of `key`.
    pub fn get(&self, key: &str) -> &str {
        self.values.get(key).map_or("", String::as_str)
    }

    /// The policy settings, by the functions the app uses.
    ///
    /// # Errors
    ///
    /// [`CaseError::Value`] for a value that is not a choice.
    pub fn policy(&self, arcade: bool) -> Result<PolicySettings, CaseError> {
        let settings = policy_settings(
            self.get("display.style"),
            self.get("display.refresh_policy"),
            None,
            self.get("display.tv_width"),
        )?;
        let settings = with_display_choices(
            settings,
            self.get("display.vertical"),
            self.get("display.panel_scale"),
        )?;
        Ok(PolicySettings {
            arcade,
            picture: self.picture()?,
            ..settings
        })
    }

    /// The picture position of the case, by the range of the schema.
    ///
    /// # Errors
    ///
    /// [`CaseError::BadStep`] for a value that is not a whole number of
    /// steps of the schema.
    pub fn picture(&self) -> Result<PictureAdjust, CaseError> {
        let step = |key: &'static str| {
            let text = self.get(key);
            text.parse::<i64>()
                .ok()
                .filter(|v| v.abs() <= PICTURE_STEPS_MAX)
                .and_then(|v| i16::try_from(v).ok())
                .ok_or_else(|| CaseError::BadStep {
                    key,
                    text: text.to_owned(),
                    max: PICTURE_STEPS_MAX,
                })
        };
        Ok(PictureAdjust {
            h: step("display.picture_h")?,
            v: step("display.picture_v")?,
            width: step("display.picture_width")?,
        })
    }

    /// The scanline settings.
    ///
    /// # Errors
    ///
    /// [`CaseError::Value`] for a mode or a strength that the schema
    /// refuses.
    pub fn scanlines(&self) -> Result<ScanlineSettings, CaseError> {
        let strength = self
            .get("display.scanline_strength")
            .parse()
            .unwrap_or(i64::MIN);
        Ok(scanline_settings(self.get("display.scanlines"), strength)?)
    }

    /// The flicker filter, by the function the app uses: true for `on`.
    ///
    /// # Errors
    ///
    /// [`CaseError::Value`] for a value that the schema refuses.
    pub fn flicker_filter(&self) -> Result<bool, CaseError> {
        Ok(flicker_filter(self.get("display.flicker_filter"))?)
    }

    /// The internal resolution that the player asks for: 1 for `native`,
    /// 2 to 4 for `2x` to `4x`. A GL source draws at the scale that the
    /// rule of the app gives for it.
    ///
    /// # Errors
    ///
    /// [`CaseError::BadInternalResolution`] for another value.
    pub fn internal_resolution(&self) -> Result<u8, CaseError> {
        let text = self.get("display.internal_resolution");
        internal_resolution_scale(text).ok_or_else(|| CaseError::BadInternalResolution {
            text: text.to_owned(),
        })
    }

    /// The screen orientation and the game orientation, as the app makes
    /// them from the same two settings: the screen at `display.orientation`
    /// degrees counter-clockwise, the game at Auto for
    /// `display.rotation = auto`, else at that turn.
    ///
    /// # Errors
    ///
    /// [`CaseError::BadRotation`] for a value that is not a turn.
    pub fn orientation(&self) -> Result<Orientation, CaseError> {
        let screen = rotation_of(self.get("display.orientation"))?;
        let game_override = match self.get("display.rotation") {
            "auto" => None,
            text => Some(rotation_of(text)?),
        };
        Ok(Orientation {
            screen,
            game_override,
        })
    }

    /// The settings that differ from `defaults`, as `key=value` without
    /// `display.`, joined by spaces; the style and refresh rate always.
    pub fn label(&self, defaults: &Self) -> String {
        let mut parts = vec![format!(
            "{}/{}",
            self.get("display.style"),
            self.get("display.refresh_policy")
        )];
        for key in SETTING_KEYS.iter().skip(2) {
            if self.get(key) != defaults.get(key) {
                let short = key.trim_start_matches("display.");
                parts.push(format!("{short}={}", self.get(key)));
            }
        }
        parts.join(" ")
    }
}

impl fmt::Display for Board {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let g = &self.geometry;
        write!(
            f,
            "{} {}x{} {:?} {} Hz",
            self.name,
            g.width,
            g.height,
            g.rotation,
            rate_text(g.refresh_mhz)
        )
    }
}

/// `WxH@RATE`, the rate in Hz with up to three decimals.
fn size_at_rate(text: &str) -> Result<(u16, u16, u32), CaseError> {
    let bad = || CaseError::BadSize {
        text: text.to_owned(),
    };
    let (size, rate) = text.split_once('@').ok_or_else(bad)?;
    let (w, h) = size.split_once('x').ok_or_else(bad)?;
    let width: u16 = w.parse().map_err(|_| bad())?;
    let height: u16 = h.parse().map_err(|_| bad())?;
    let rate = millis(rate).ok_or_else(bad)?;
    if width == 0 || height == 0 || rate == 0 {
        return Err(bad());
    }
    Ok((width, height, rate))
}

/// A decimal with up to three decimals, in thousandths.
fn millis(text: &str) -> Option<u32> {
    let (whole, frac) = text.split_once('.').unwrap_or((text, ""));
    if frac.len() > 3 || !frac.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let whole: u32 = whole.parse().ok()?;
    let frac: u32 = format!("{frac:0<3}").parse().ok()?;
    whole.checked_mul(1_000)?.checked_add(frac)
}

/// The display aspect in thousandths: `W:H`, a decimal, or the pixel
/// aspect `par:W:H` of a `width` by `height` frame.
fn aspect_milli(text: &str, width: u16, height: u16) -> Result<u32, CaseError> {
    let bad = || CaseError::BadAspect {
        text: text.to_owned(),
    };
    let ratio = |t: &str| -> Option<(u64, u64)> {
        let (a, b) = t.split_once(':')?;
        let (a, b): (u64, u64) = (a.parse().ok()?, b.parse().ok()?);
        (a > 0 && b > 0).then_some((a, b))
    };
    let milli = if let Some(par) = text.strip_prefix("par:") {
        let (a, b) = ratio(par).ok_or_else(bad)?;
        (u64::from(width) * a * 1_000 + u64::from(height) * b / 2) / (u64::from(height) * b)
    } else if text.contains(':') {
        let (a, b) = ratio(text).ok_or_else(bad)?;
        a * 1_000 / b
    } else {
        u64::from(millis(text).ok_or_else(bad)?)
    };
    u32::try_from(milli).ok().filter(|m| *m > 0).ok_or_else(bad)
}

fn rotation_of(text: &str) -> Result<Rotation, CaseError> {
    match text {
        "0" => Ok(Rotation::R0),
        "90" => Ok(Rotation::R90),
        "180" => Ok(Rotation::R180),
        "270" => Ok(Rotation::R270),
        _ => Err(CaseError::BadRotation {
            text: text.to_owned(),
        }),
    }
}

/// A rate in millihertz as Hz, with the decimals it has.
pub fn rate_text(mhz: u32) -> String {
    let (whole, frac) = (mhz / 1_000, mhz % 1_000);
    if frac == 0 {
        whole.to_string()
    } else {
        format!("{whole}.{frac:03}")
            .trim_end_matches('0')
            .to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The widths of the simulator are the widths of the system data.
    #[test]
    fn the_internal_resolution_is_a_scale_from_1_to_4() {
        let schema = Schema::builtin();
        let mut settings = Settings::defaults(&schema);
        assert_eq!(settings.internal_resolution(), Ok(1), "native by default");
        for (text, k) in [("2x", 2), ("3x", 3), ("4x", 4), ("native", 1)] {
            settings
                .set(&format!("internal_resolution={text}"))
                .unwrap();
            assert_eq!(settings.internal_resolution(), Ok(k), "{text}");
        }
        settings.set("internal_resolution=8x").unwrap();
        assert_eq!(
            settings.internal_resolution(),
            Err(CaseError::BadInternalResolution {
                text: "8x".to_owned()
            })
        );
    }

    #[test]
    fn the_system_widths_are_those_of_the_system_files() {
        let root = crate::golden::workspace_root();
        for (system, widths) in [
            ("snes", &SNES_WIDTHS[..]),
            ("megadrive", &MEGA_DRIVE_WIDTHS),
            ("psx", &PLAYSTATION_WIDTHS),
        ] {
            let path = root.join("data/systems").join(format!("{system}.toml"));
            let text = std::fs::read_to_string(&path).unwrap();
            let file: toml::Table = toml::from_str(&text).unwrap();
            let listed: Vec<u16> = file["widths"]
                .as_array()
                .unwrap()
                .iter()
                .map(|w| u16::try_from(w.as_integer().unwrap()).unwrap())
                .collect();
            assert_eq!(listed, widths, "{system}");
        }
    }

    #[test]
    fn the_names_follow_the_reference_sources() {
        let snes = Source::named("snes", &[]).unwrap();
        assert_eq!(
            (snes.geometry.width, snes.geometry.height, snes.arcade),
            (256, 224, false)
        );
        let ddp = Source::named("ddonpach", &[]).unwrap();
        assert_eq!(ddp.geometry.rotation, Rotation::R90);
        assert!(ddp.arcade);
        assert!(Source::named("psx_480i", &[]).unwrap().geometry.interlaced);
    }

    #[test]
    fn the_arcade_table_gives_rtype() {
        let text = "x\n### `rtype`: 384x256 frame, R0, 55.000 Hz\n\n\
                    ### `pacman`: 288x224 frame, R270, 60.000 Hz\n### bad";
        let boards = parse_arcade_table(text);
        assert_eq!(boards.len(), 2);
        let rtype = Source::named("rtype", &boards).unwrap();
        assert_eq!(
            rtype.geometry,
            SourceGeometry {
                width: 384,
                height: 256,
                refresh_mhz: 55_000,
                aspect_milli: 1_333,
                interlaced: false,
                rotation: Rotation::R0,
            }
        );
        assert!(rtype.arcade);
        assert_eq!(boards[1].geometry.rotation, Rotation::R270);
        let err = Source::named("xmen", &boards).unwrap_err().to_string();
        assert!(err.contains("rtype") && err.contains("snes"), "{err}");
    }

    #[test]
    fn a_display_is_a_panel_a_tv_or_a_preset() {
        assert_eq!(
            DisplaySpec::parse("2560x1440@120").unwrap(),
            DisplaySpec::Panel {
                width: 2560,
                height: 1440,
                rate_mhz: 120_000
            }
        );
        assert_eq!(
            DisplaySpec::parse("ntsc").unwrap(),
            DisplaySpec::Tv(TvStandard::Ntsc)
        );
        assert_eq!(
            DisplaySpec::parse("preset:ntsc").unwrap(),
            DisplaySpec::Preset("ntsc".into())
        );
        assert_eq!(
            DisplaySpec::parse("arcade_15").unwrap(),
            DisplaySpec::Preset("arcade_15".into())
        );
        assert!(DisplaySpec::parse("1920x1080@x").is_err());
        assert_eq!(
            DisplaySpec::parse("1920x1080@59.94").unwrap().name(),
            "1920x1080@59.94"
        );
    }

    #[test]
    fn a_panel_mode_runs_at_its_rate_with_a_whole_khz_clock() {
        for (w, h, rate) in [(1920, 1080, 60_000), (2560, 1440, 120_000)] {
            let mode = panel_mode(w, h, rate);
            assert!(mode.pclock_is_whole_khz());
            let off = mode.field_rate_mhz().abs_diff(u64::from(rate));
            assert!(off <= 100, "{w}x{h}: {} mHz", mode.field_rate_mhz());
            let blank_us =
                u64::from(mode.vtotal - mode.vactive) * 1_000_000_000 / mode.line_rate_mhz();
            assert!(blank_us >= PANEL_VBLANK_MIN_US, "{blank_us}");
        }
    }

    #[test]
    fn the_screen_takes_the_caps_of_its_output() {
        let matrix = Matrix::builtin().unwrap();
        let none = |_: &str| -> Result<MonitorProfile, CaseError> { unreachable!() };
        let tv = DisplaySpec::Tv(TvStandard::Ntsc);
        let s = screen(&tv, tv.default_gpu(), &matrix, none).unwrap();
        assert_eq!(s.caps.pclock_min_hz, 13_500_000);
        assert!(s.caps.interlace);
        let panel = DisplaySpec::parse("2560x1440@120").unwrap();
        let s = screen(&panel, panel.default_gpu(), &matrix, none).unwrap();
        assert_eq!(s.caps.pclock_max_hz, 533_250_000, "DisplayPort");
        let err = screen(&panel, "voodoo", &matrix, none).unwrap_err();
        assert!(matches!(err, CaseError::UnknownGpu { .. }));
    }

    #[test]
    fn the_picture_position_is_whole_steps_of_the_schema() {
        let schema = Schema::builtin();
        let defaults = Settings::defaults(&schema);
        assert_eq!(defaults.picture().unwrap(), PictureAdjust::ZERO);
        let mut s = defaults.clone();
        s.set("picture_h=-3").unwrap();
        s.set("display.picture_width=20").unwrap();
        assert_eq!(
            s.policy(false).unwrap().picture,
            PictureAdjust {
                h: -3,
                v: 0,
                width: 20
            }
        );
        for bad in ["picture_v=21", "picture_v=1.5", "picture_v=up"] {
            let mut s = defaults.clone();
            s.set(bad).unwrap();
            assert!(
                matches!(s.policy(false), Err(CaseError::BadStep { .. })),
                "{bad}"
            );
        }
    }

    #[test]
    fn settings_start_at_the_schema_defaults_and_take_short_keys() {
        let schema = Schema::builtin();
        let defaults = Settings::defaults(&schema);
        assert_eq!(defaults.get("display.style"), "auto");
        assert_eq!(defaults.get("display.scanline_strength"), "75");
        let mut s = defaults.clone();
        s.set("style=fit").unwrap();
        s.set("display.tv_width=fill").unwrap();
        assert_eq!(s.label(&defaults), "fit/exact tv_width=fill");
        assert!(s.policy(true).unwrap().arcade);
        assert!(matches!(s.set("style"), Err(CaseError::BadSetting { .. })));
        assert!(matches!(
            s.set("volume=3"),
            Err(CaseError::UnknownSetting { .. })
        ));
        s.set("style=5x").unwrap();
        assert!(matches!(s.policy(false), Err(CaseError::Value(_))));
        s.set("scanline_strength=x").unwrap();
        assert!(s.scanlines().is_err());
    }

    #[test]
    fn the_orientation_settings_make_an_orientation() {
        let schema = Schema::builtin();
        let defaults = Settings::defaults(&schema);
        assert_eq!(defaults.orientation(), Ok(Orientation::NORMAL));
        let mut s = defaults.clone();
        s.set("orientation=90").unwrap();
        s.set("display.rotation=270").unwrap();
        assert_eq!(
            s.orientation(),
            Ok(Orientation {
                screen: Rotation::R90,
                game_override: Some(Rotation::R270),
            })
        );
        assert_eq!(s.label(&defaults), "auto/exact orientation=90 rotation=270");
        s.set("orientation=45").unwrap();
        assert!(matches!(
            s.orientation(),
            Err(CaseError::BadRotation { .. })
        ));
        let mut s = defaults;
        s.set("rotation=up").unwrap();
        assert!(matches!(
            s.orientation(),
            Err(CaseError::BadRotation { .. })
        ));
    }

    #[test]
    fn a_source_by_hand_takes_its_aspect() {
        let s = Source::by_hand("256x224@60.099", Some("par:8:7"), None, false, false).unwrap();
        assert_eq!(s.geometry.aspect_milli, 1_306, "256 x 8 / (224 x 7)");
        assert_eq!(s.geometry.refresh_mhz, 60_099);
        let s = Source::by_hand("320x240@60", Some("4:3"), Some("90"), false, true).unwrap();
        assert_eq!(
            (s.geometry.aspect_milli, s.geometry.rotation),
            (1_333, Rotation::R90)
        );
        assert!(Source::by_hand("320x240@60", Some("0:3"), None, false, false).is_err());
        assert!(Source::by_hand("320x240@60", None, Some("45"), false, false).is_err());
        assert_eq!(rate_text(55_000), "55");
        assert_eq!(rate_text(59_940), "59.94");
    }
}
