use super::board::{Board, BoardSound, BusFormat, MonitorAnswer};
use super::choice::{AUTO, VideoChoice};
use super::facts::Model;

/// The directive lines of the composite output of a Pi 4. The `dtparam`
/// line sets a parameter of the display overlay that comes before the
/// include in `config.txt`.
const PI4_COMPOSITE_LINES: [&str; 2] = ["enable_tvout=1", "dtparam=composite"];

/// The connector name of the composite output of a Raspberry Pi.
const COMPOSITE: &str = "Composite-1";

/// The first lines of every board form. The composite encoder is off, so
/// that it never runs beside the board, and the core clock stays at one
/// rate, so that the PLL the firmware moves with it never feeds a DPI
/// clock.
const BOARD_HEAD: [&str; 2] = ["dtparam=composite=off", "core_freq_fixed=1"];

/// The line of the development image: its `config.txt` turns the serial
/// console on GPIO 14 and 15 on, and every board uses those pins for
/// colour. The firmware reads the include after the common part.
const SERIAL_OFF: &str = "enable_uart=0";

/// The stock overlay that every board uses on every model.
const DPI_OVERLAY: &str = "dtoverlay=vc4-kms-dpi-generic";

/// The start of every DPI overlay of the firmware, the stock
/// `vc4-kms-dpi-generic` and the panel overlays alike.
const DPI_OVERLAY_PREFIX: &str = "dtoverlay=vc4-kms-dpi";

/// The GPIO pins of the 40-pin header.
const HEADER_GPIO: std::ops::RangeInclusive<u32> = 0..=27;

/// Every bus format, for the read of a pin group.
const BUS_FORMATS: [BusFormat; 2] = [BusFormat::Rgb666, BusFormat::Rgb666Padhi];

/// The NEPTRON overlay that sets a pin group with GPIO 0 and 1 free.
const PIN_OVERLAY: &str = "dtoverlay=neptron-dpi-pins";

/// The line that moves the PWM sound of a Pi 3 and 4 to GPIO 18 and 19.
/// One line, so the firmware applies it whole or not at all.
const SOUND_GPIO_18_19: &str = "dtoverlay=audremap,pins_18_19";

/// The first lines of every include that NEPTRON writes. Only directive
/// lines count, so the comments change no comparison.
const HEADER: &str = "# Written by NEPTRON from [video] in neptron.toml at each change.\n\
                      # Do not edit: NEPTRON writes it again at the next start.\n";

/// The accepted forms of the boot include `neptron-output.txt` for one
/// choice on one model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncludeForms {
    /// The exact text to write when no accepted form matches.
    pub text: String,
    /// The directive line lists that count as "already right", the lines
    /// of [`IncludeForms::text`] first.
    pub accepted: Vec<Vec<String>>,
}

impl IncludeForms {
    /// True when the directive lines of `text` are one of the accepted
    /// forms.
    pub fn accepts(&self, text: &str) -> bool {
        let lines = directive_lines(text);
        self.accepted.contains(&lines)
    }
}

/// The GPIO pins that the directive lines of the include `text` drive,
/// sorted: the pin group of `neptron-dpi-pins`, and GPIO 18 and 19 for
/// the sound line. A DPI overlay with no pin group that NEPTRON writes can
/// drive any pin of the header, so it gives every GPIO of the header.
pub fn include_pins(text: &str) -> Vec<u32> {
    let mut pins = Vec::new();
    let mut dpi = false;
    let mut unknown_group = false;
    let mut groups = Vec::new();
    for line in directive_lines(text) {
        if line == SOUND_GPIO_18_19 {
            pins.extend([18, 19]);
        } else if let Some(rest) = line.strip_prefix(PIN_OVERLAY) {
            dpi = true;
            let group = rest.strip_prefix(',');
            match BUS_FORMATS
                .into_iter()
                .find(|b| Some(b.pin_group()) == group)
            {
                Some(bus) => groups.push(bus),
                None => unknown_group = true,
            }
        } else if line.starts_with(DPI_OVERLAY_PREFIX) {
            dpi = true;
        }
    }
    if dpi && (unknown_group || groups.is_empty()) {
        pins.extend(HEADER_GPIO);
    } else {
        for bus in groups {
            pins.extend(bus.pins());
        }
    }
    pins.sort_unstable();
    pins.dedup();
    pins
}

/// The directive lines of an include: every line that is not blank and
/// not a comment, with its spaces at both ends removed. The firmware reads
/// only these, so a change of a comment needs no restart.
pub fn directive_lines(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

/// The include forms of `choice` on `model`, or `None` on a machine with
/// no boot include (every machine that is not a Raspberry Pi 3, 4 or 5).
/// `dev_variant` is true on the development image.
///
/// On a Pi 3 and a Pi 5 the output rule chooses between HDMI and composite
/// with no restart, so every connector has the empty form. On a Pi 4 the
/// firmware turns HDMI off when composite is on: `Composite-1` needs the
/// composite form, a named HDMI port the empty form, and `auto` accepts
/// both, because its rule can choose composite at a boot with no display.
///
/// A board with its monitor answer has one form: the same text on every
/// model but for the sound line, so a card moved to another model never
/// boots the board with the composite encoder on. A board with no answer
/// and the custom layout get the empty form: `validate` refuses them, and
/// a form that is not checked never drives a pin.
pub(super) fn forms(model: Model, choice: &VideoChoice, dev_variant: bool) -> Option<IncludeForms> {
    if !model.is_pi() {
        return None;
    }
    let empty: Vec<String> = Vec::new();
    let composite: Vec<String> = PI4_COMPOSITE_LINES.map(str::to_owned).to_vec();
    let (lines, accepted) = match (model, choice) {
        (Model::Pi4, VideoChoice::Auto) => (empty.clone(), vec![empty, composite]),
        (Model::Pi4, VideoChoice::Connector { name, .. }) if name == COMPOSITE => {
            (composite.clone(), vec![composite])
        }
        (
            _,
            VideoChoice::Board {
                board,
                monitor: Some(answer),
            },
        ) => {
            let lines = board_lines(model, *board, *answer, dev_variant);
            (lines.clone(), vec![lines])
        }
        (
            _,
            VideoChoice::Auto
            | VideoChoice::Connector { .. }
            | VideoChoice::Board { monitor: None, .. }
            | VideoChoice::Custom,
        ) => (empty.clone(), vec![empty]),
    };
    let mut text = HEADER.to_owned();
    // The firmware reads this file: only text of the model table goes in,
    // never text of the user. The card prefix is left out.
    if let Some(value) = comment_value(model, choice) {
        text.push_str("# output = \"");
        text.push_str(value);
        text.push('"');
        if let VideoChoice::Board {
            monitor: Some(answer),
            ..
        } = choice
        {
            text.push_str(", monitor = \"");
            text.push_str(answer.value());
            text.push('"');
        }
        text.push('\n');
    }
    for line in &lines {
        text.push_str(line);
        text.push('\n');
    }
    Some(IncludeForms { text, accepted })
}

/// The directive lines of `board` with `answer` on `model`, in the order
/// the firmware must read them: the composite encoder off before the board
/// overlay, so the parameter reaches `vc4-kms-v3d`; the format and the
/// timing after the overlay they set; the pin overlay last of the video
/// lines, so its pin group replaces the group of the format.
fn board_lines(
    model: Model,
    board: Board,
    answer: MonitorAnswer,
    dev_variant: bool,
) -> Vec<String> {
    let preset = board.preset();
    let mut lines: Vec<String> = BOARD_HEAD.map(str::to_owned).to_vec();
    if dev_variant {
        lines.push(SERIAL_OFF.to_owned());
    }
    lines.push(DPI_OVERLAY.to_owned());
    lines.push(preset.bus.directive_line().to_owned());
    lines.extend(answer.panel_timing().directive_lines());
    lines.push(format!("{PIN_OVERLAY},{}", preset.bus.pin_group()));
    if board.sound(model, answer) == BoardSound::Gpio18And19 {
        lines.push(SOUND_GPIO_18_19.to_owned());
    }
    lines
}

/// The value for the comment line of the include, from the connector
/// table of `model` or the board table, or `None` for a name that is in
/// neither.
fn comment_value(model: Model, choice: &VideoChoice) -> Option<&'static str> {
    match choice {
        VideoChoice::Auto => Some(AUTO),
        VideoChoice::Board { board, .. } => Some(board.preset().value),
        VideoChoice::Custom => None,
        VideoChoice::Connector { name, .. } => model
            .pi_connectors()
            .iter()
            .copied()
            .find(|known| *known == name),
    }
}

#[cfg(test)]
mod tests;
