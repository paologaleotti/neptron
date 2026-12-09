use super::choice::{AUTO, VideoChoice};
use super::facts::Model;

/// The directive lines of the composite output of a Pi 4. The `dtparam`
/// line sets a parameter of the display overlay that comes before the
/// include in `config.txt`.
const PI4_COMPOSITE_LINES: [&str; 2] = ["enable_tvout=1", "dtparam=composite"];

/// The connector name of the composite output of a Raspberry Pi.
const COMPOSITE: &str = "Composite-1";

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
///
/// On a Pi 3 and a Pi 5 the output rule chooses between HDMI and composite
/// with no restart, so every connector has the empty form. On a Pi 4 the
/// firmware turns HDMI off when composite is on: `Composite-1` needs the
/// composite form, a named HDMI port the empty form, and `auto` accepts
/// both, because its rule can choose composite at a boot with no display.
pub(super) fn forms(model: Model, choice: &VideoChoice) -> Option<IncludeForms> {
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
        (_, VideoChoice::Auto | VideoChoice::Connector { .. }) => (empty.clone(), vec![empty]),
    };
    let mut text = HEADER.to_owned();
    // The firmware reads this file: only text of the model table goes in,
    // never text of the user. The card prefix is left out.
    if let Some(value) = comment_value(model, choice) {
        text.push_str("# output = \"");
        text.push_str(value);
        text.push_str("\"\n");
    }
    for line in &lines {
        text.push_str(line);
        text.push('\n');
    }
    Some(IncludeForms { text, accepted })
}

/// The value for the comment line of the include, from the connector
/// table of `model`, or `None` for a name that is not in it.
fn comment_value(model: Model, choice: &VideoChoice) -> Option<&'static str> {
    match choice {
        VideoChoice::Auto => Some(AUTO),
        VideoChoice::Connector { name, .. } => model
            .pi_connectors()
            .iter()
            .copied()
            .find(|known| *known == name),
    }
}

#[cfg(test)]
mod tests;
