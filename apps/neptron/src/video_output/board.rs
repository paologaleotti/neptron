use neptron_types::{CrtRange, Modeline, MonitorKind, MonitorProfile};
use neptron_video::{
    CLASS_25_KHZ_MIN_LINE_RATE_MHZ, CLASS_31_KHZ_MIN_LINE_RATE_MHZ, EDID_MIN_LINE_RATE_MHZ,
};

use super::choice::AUTO;
use super::facts::Model;
use crate::presets::{Presets, screen_type_name};

/// A GPIO board on the DPI pins of a Raspberry Pi 3, 4 or 5.
///
/// The type is append-only: a new board is a new variant, a new row of
/// [`BOARDS`], a new file value and a new menu entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Board {
    /// The VGA666: a VGA plug, mode 5 wiring.
    Vga666,
    /// The Pi2SCART: a SCART plug, mode 5 wiring.
    Pi2Scart,
    /// The RGB-Pi GPIO cable: a SCART plug, mode 6 wiring.
    RgbPi,
    /// The Recalbox RGB Dual: SCART and VGA plugs, mode 6 wiring.
    RgbDual,
}

/// The monitor that a board drives, as the user answers it. It bounds
/// every mode of the board to one class of line rates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MonitorAnswer {
    /// A 15 kHz screen: a TV or an arcade monitor.
    Khz15,
    /// A screen that takes 15 kHz and 31 kHz.
    Khz15And31,
    /// A 31 kHz PC monitor.
    Khz31,
}

/// The format of the colour bus, which fixes the pins a board drives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BusFormat {
    /// `MEDIA_BUS_FMT_RGB666_1X18`, "mode 5": GPIO 2 to 21.
    Rgb666,
    /// `MEDIA_BUS_FMT_RGB666_1X24_CPADHI`, "mode 6": GPIO 2 to 9, 12 to
    /// 17, 20 to 25.
    Rgb666Padhi,
}

/// Where the sound of a board goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoardSound {
    /// The 3.5 mm jack of the Pi: the PWM stays on its own pins.
    Jack,
    /// The PWM moved to GPIO 18 and 19, where the board takes it.
    Gpio18And19,
    /// No analog sound: a Pi 5 has no jack, and its PWM pins carry colour.
    UsbOnly,
}

/// The fixed facts of one board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoardPreset {
    /// The board.
    pub board: Board,
    /// The value of `output` in the file.
    pub value: &'static str,
    /// The label of the menu.
    pub label: &'static str,
    /// The format of the colour bus.
    pub bus: BusFormat,
    /// The monitor answers the board takes, in the order of the menu.
    pub answers: &'static [MonitorAnswer],
    /// True when the file must name the answer: there is no default.
    pub needs_monitor: bool,
    /// The models on which the board offers interlaced modes. The profile
    /// and the capability table still decide each mode.
    pub interlace_models: &'static [Model],
    /// The models on which the board gives 12-bit colour.
    pub twelve_bit_models: &'static [Model],
    /// The models on which every bench line of the board passed.
    pub tested_models: &'static [Model],
}

/// One panel timing of the boot include: the one mode that the `DPI`
/// connector lists. NEPTRON never commits it; it must still fit the
/// default preset of its answer, at an exact clock on every model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelTiming {
    /// The pixel clock, in kHz.
    pub pclock_khz: u32,
    /// Active, sync start, sync end and total, in pixels.
    pub h: [u16; 4],
    /// Active, sync start, sync end and total, in lines.
    pub v: [u16; 4],
}

/// Every board, in the order of the menu.
pub const BOARDS: [BoardPreset; 4] = [
    BoardPreset {
        board: Board::Vga666,
        value: "vga666",
        label: "VGA666",
        bus: BusFormat::Rgb666,
        answers: &MonitorAnswer::ALL,
        needs_monitor: true,
        interlace_models: &VC4_MODELS,
        twelve_bit_models: &[Model::Pi5],
        tested_models: &[],
    },
    BoardPreset {
        board: Board::Pi2Scart,
        value: "pi2scart",
        label: "Pi2SCART",
        bus: BusFormat::Rgb666,
        answers: &[MonitorAnswer::Khz15],
        needs_monitor: false,
        interlace_models: &VC4_MODELS,
        twelve_bit_models: &[Model::Pi5],
        tested_models: &[],
    },
    BoardPreset {
        board: Board::RgbPi,
        value: "rgb-pi",
        label: "RGB-Pi",
        bus: BusFormat::Rgb666Padhi,
        answers: &[MonitorAnswer::Khz15],
        needs_monitor: false,
        interlace_models: &VC4_MODELS,
        twelve_bit_models: &[],
        tested_models: &[],
    },
    BoardPreset {
        board: Board::RgbDual,
        value: "rgb-dual",
        label: "RGB-Dual",
        bus: BusFormat::Rgb666Padhi,
        answers: &[MonitorAnswer::Khz15, MonitorAnswer::Khz31],
        needs_monitor: true,
        interlace_models: &VC4_MODELS,
        twelve_bit_models: &[],
        tested_models: &[],
    },
];

/// 320x240 at 6 400 kHz: 15.725 kHz, 60.02 Hz. 6 400 kHz is the crystal
/// of a Pi 3 divided by 3, and an exact divider of the crystal of a Pi 4
/// (8.4375, which the 8 fraction bits hold).
pub const PANEL_15_KHZ: PanelTiming = PanelTiming {
    pclock_khz: 6_400,
    h: [320, 332, 360, 407],
    v: [240, 243, 246, 262],
};

/// 480x480 at 19 200 kHz: 31.475 kHz, 59.95 Hz. 19 200 kHz is the crystal
/// of a Pi 3, and an exact divider of the crystal of a Pi 4 (2.8125).
pub const PANEL_31_KHZ: PanelTiming = PanelTiming {
    pclock_khz: 19_200,
    h: [480, 492, 540, 610],
    v: [480, 490, 493, 525],
};

/// `MEDIA_BUS_FMT_RGB666_1X18` of the kernel, mode 5.
const MEDIA_BUS_FMT_RGB666_1X18: u32 = 0x1009;

/// `MEDIA_BUS_FMT_RGB666_1X24_CPADHI` of the kernel, mode 6.
const MEDIA_BUS_FMT_RGB666_1X24_CPADHI: u32 = 0x1015;

/// The models whose DPI clock has a known parent rate and a pixel valve
/// that takes the interlace patch.
const VC4_MODELS: [Model; 2] = [Model::Pi3, Model::Pi4];

impl Board {
    /// Every board, in the order of the menu.
    pub const ALL: [Self; 4] = [Self::Vga666, Self::Pi2Scart, Self::RgbPi, Self::RgbDual];

    /// The board of a file value, with ASCII case ignored, as every closed
    /// list of the file.
    pub fn parse(value: &str) -> Option<Self> {
        BOARDS
            .iter()
            .find(|p| p.value.eq_ignore_ascii_case(value))
            .map(|p| p.board)
    }

    /// The fixed facts of the board.
    pub fn preset(self) -> &'static BoardPreset {
        match self {
            Self::Vga666 => &BOARDS[0],
            Self::Pi2Scart => &BOARDS[1],
            Self::RgbPi => &BOARDS[2],
            Self::RgbDual => &BOARDS[3],
        }
    }

    /// The answer of a choice with no `monitor` line: the one answer of a
    /// board that takes one, `None` for a board that must be told.
    pub fn default_answer(self) -> Option<MonitorAnswer> {
        let preset = self.preset();
        match preset.answers {
            [only] if !preset.needs_monitor => Some(*only),
            _ => None,
        }
    }

    /// Where the sound goes on `model` with `answer`. The RGB Dual has no
    /// sound on its VGA plug, so at 31 kHz its sound stays on the jack.
    pub fn sound(self, model: Model, answer: MonitorAnswer) -> BoardSound {
        if !VC4_MODELS.contains(&model) {
            return BoardSound::UsbOnly;
        }
        match (self, answer) {
            (Self::Vga666 | Self::Pi2Scart, _) | (Self::RgbDual, MonitorAnswer::Khz31) => {
                BoardSound::Jack
            }
            (Self::RgbPi | Self::RgbDual, _) => BoardSound::Gpio18And19,
        }
    }
}

impl MonitorAnswer {
    /// Every answer, in the order of the menu.
    pub const ALL: [Self; 3] = [Self::Khz15, Self::Khz15And31, Self::Khz31];

    /// The answer of a value of `monitor`, with ASCII case ignored.
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|a| a.value().eq_ignore_ascii_case(value))
    }

    /// The value of `monitor` in the file.
    pub fn value(self) -> &'static str {
        match self {
            Self::Khz15 => "15khz",
            Self::Khz15And31 => "15-31khz",
            Self::Khz31 => "31khz",
        }
    }

    /// The short name of the answer, after the board in a menu entry.
    pub fn label(self) -> &'static str {
        match self {
            Self::Khz15 => "15 kHz",
            Self::Khz15And31 => "15-31 kHz",
            Self::Khz31 => "31 kHz",
        }
    }

    /// The screen of the answer, in the notice of a screen type that is
    /// not for it.
    pub fn screen(self) -> &'static str {
        match self {
            Self::Khz15 => "a 15 kHz screen",
            Self::Khz15And31 => "a 15-31 kHz screen",
            Self::Khz31 => "a 31 kHz screen",
        }
    }

    /// The preset that `display.monitor = "auto"` gives with this answer.
    pub fn default_preset(self) -> &'static str {
        match self {
            Self::Khz15 => "generic_15",
            Self::Khz15And31 => "arcade_15_31",
            Self::Khz31 => "pc_31_120",
        }
    }

    /// True when every range of `profile` is inside the class of the
    /// answer: below 19 kHz for `15khz`; below 19 kHz or from 28 to
    /// 40 kHz for `15-31khz`; from 28 kHz up for `31khz`. A profile with
    /// no CRT range bounds no line rate, so it is never inside.
    pub fn admits(self, profile: &MonitorProfile) -> bool {
        let MonitorKind::Crt { ranges } = &profile.kind else {
            return false;
        };
        !ranges.is_empty() && ranges.iter().all(|r| self.admits_range(r))
    }

    /// The panel timing of the boot include for this answer. A
    /// `15-31khz` screen takes 15 kHz too, so it gets the 15 kHz timing.
    pub fn panel_timing(self) -> PanelTiming {
        match self {
            Self::Khz15 | Self::Khz15And31 => PANEL_15_KHZ,
            Self::Khz31 => PANEL_31_KHZ,
        }
    }

    fn admits_range(self, range: &CrtRange) -> bool {
        let low = range.h_max_mhz < CLASS_25_KHZ_MIN_LINE_RATE_MHZ;
        let high = range.h_min_mhz >= CLASS_31_KHZ_MIN_LINE_RATE_MHZ;
        match self {
            Self::Khz15 => low,
            Self::Khz15And31 => low || (high && range.h_max_mhz < EDID_MIN_LINE_RATE_MHZ),
            Self::Khz31 => high,
        }
    }
}

/// The default preset of a monitor answer is missing from the presets,
/// or is not inside the class of the answer: a board run would have no
/// screen type of its class.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the screen type {preset} of {} is missing or not inside its class", .answer.screen())]
pub struct NoScreenType {
    /// The monitor answer.
    pub answer: MonitorAnswer,
    /// Its default preset.
    pub preset: &'static str,
}

/// The default preset of `answer` when `presets` has it and it is inside
/// the class of the answer.
///
/// # Errors
///
/// [`NoScreenType`] for a missing preset or one of another class.
pub fn default_screen_type(
    answer: MonitorAnswer,
    presets: &Presets,
) -> Result<&'static str, NoScreenType> {
    let preset = answer.default_preset();
    if presets.get(preset).is_some_and(|p| answer.admits(p)) {
        Ok(preset)
    } else {
        Err(NoScreenType { answer, preset })
    }
}

/// The screen type that a board with `answer` uses for the setting
/// `display.monitor`, and the notice when the setting is not used. A
/// setting that names a preset inside the class of the answer is used.
/// `auto` gives the default preset of the answer with no notice. Any
/// other setting (a preset of another class, a flat panel, a name that is
/// not a preset) gives the default preset and a notice that names both.
/// The setting stays in the file. A board run exists only when
/// [`default_screen_type`] passed for the presets of the run, so the
/// default is inside the class too.
pub fn screen_type_for(
    answer: MonitorAnswer,
    setting: &str,
    presets: &Presets,
) -> (String, Option<String>) {
    let default = answer.default_preset();
    if setting == AUTO {
        return (default.to_owned(), None);
    }
    if presets.get(setting).is_some_and(|p| answer.admits(p)) {
        return (setting.to_owned(), None);
    }
    let notice = format!(
        "The screen type {} is not for {}. This start uses {}.",
        shown_screen_type(setting),
        answer.screen(),
        shown_screen_type(default)
    );
    (default.to_owned(), Some(notice))
}

impl PanelTiming {
    /// The timing as a progressive mode with negative syncs, the
    /// polarity of every SCART board.
    pub fn modeline(&self) -> Modeline {
        let [hactive, hsync_start, hsync_end, htotal] = self.h;
        let [vactive, vsync_start, vsync_end, vtotal] = self.v;
        Modeline {
            pclock_hz: self.pclock_khz * 1_000,
            hactive,
            hsync_start,
            hsync_end,
            htotal,
            vactive,
            vsync_start,
            vsync_end,
            vtotal,
            interlace: false,
            doublescan: false,
            hsync_positive: false,
            vsync_positive: false,
        }
    }

    /// The cells of the `panel-timing` node that the include gives the
    /// panel of `vc4-kms-dpi-generic`, by property name: the clock in Hz,
    /// the active size, the porches and the sync lengths, and both syncs
    /// active low (0), the polarity of [`Self::modeline`].
    pub fn tree_cells(&self) -> [(&'static str, u32); 11] {
        let [ha, hs, he, ht] = self.h.map(u32::from);
        let [va, vs, ve, vt] = self.v.map(u32::from);
        [
            ("clock-frequency", self.pclock_khz * 1_000),
            ("hactive", ha),
            ("hfront-porch", hs - ha),
            ("hsync-len", he - hs),
            ("hback-porch", ht - he),
            ("vactive", va),
            ("vfront-porch", vs - va),
            ("vsync-len", ve - vs),
            ("vback-porch", vt - ve),
            ("hsync-active", 0),
            ("vsync-active", 0),
        ]
    }

    /// The `dtparam` lines of the timing for `vc4-kms-dpi-generic`, in the
    /// order of the overlay README.
    pub fn directive_lines(&self) -> Vec<String> {
        let [ha, hs, he, ht] = self.h;
        let [va, vs, ve, vt] = self.v;
        vec![
            format!(
                "dtparam=clock-frequency={}",
                u64::from(self.pclock_khz) * 1_000
            ),
            format!("dtparam=hactive={ha}"),
            format!("dtparam=hfp={}", hs - ha),
            format!("dtparam=hsync={}", he - hs),
            format!("dtparam=hbp={}", ht - he),
            format!("dtparam=vactive={va}"),
            format!("dtparam=vfp={}", vs - va),
            format!("dtparam=vsync={}", ve - vs),
            format!("dtparam=vbp={}", vt - ve),
            "dtparam=hsync-invert".to_owned(),
            "dtparam=vsync-invert".to_owned(),
        ]
    }
}

impl BusFormat {
    /// The `MEDIA_BUS_FMT` code that the panel of the DPI overlay carries
    /// for this format.
    pub fn media_bus_code(self) -> u32 {
        match self {
            Self::Rgb666 => MEDIA_BUS_FMT_RGB666_1X18,
            Self::Rgb666Padhi => MEDIA_BUS_FMT_RGB666_1X24_CPADHI,
        }
    }

    /// The GPIO pins of the `gpio2` pin group of this format, sorted. No
    /// group of a board has GPIO 0 or 1.
    pub fn pins(self) -> Vec<u32> {
        match self {
            Self::Rgb666 => (2..=21).collect(),
            Self::Rgb666Padhi => (2..=9).chain(12..=17).chain(20..=25).collect(),
        }
    }

    /// The line that sets the format in `vc4-kms-dpi-generic`. Mode 5 is
    /// the default of the overlay, and the line names it all the same, so
    /// that a later kernel with another default does not change the board.
    pub fn directive_line(self) -> &'static str {
        match self {
            Self::Rgb666 => "dtparam=bus-format=0x1009",
            Self::Rgb666Padhi => "dtparam=rgb666-padhi",
        }
    }

    /// The parameter of `neptron-dpi-pins`: the pin group that leaves
    /// GPIO 0 and 1 free.
    pub fn pin_group(self) -> &'static str {
        match self {
            Self::Rgb666 => "rgb666-gpio2",
            Self::Rgb666Padhi => "rgb666-padhi-gpio2",
        }
    }
}

/// The name of a screen type as the Screen type row shows it, or the id
/// when the row has no name for it.
pub fn shown_screen_type(id: &str) -> &str {
    screen_type_name(id).map_or(id, |(name, _)| name)
}

#[cfg(test)]
mod tests;
