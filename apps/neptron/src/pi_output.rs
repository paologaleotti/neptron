//! The video output of a Raspberry Pi 4: HDMI or the composite jack.
//!
//! On a Pi 4 the firmware turns HDMI off when composite is on, before Linux
//! starts, so a change of the output is a change of a file on the boot
//! partition and a reboot. `config.txt` includes [`OUTPUT_FILE`]: empty
//! for HDMI, or [`COMPOSITE_TEXT`] for the jack. A missing, empty or
//! damaged file gives HDMI.
//!
//! The rules are pure: [`boot_state`], [`boot_switch`],
//! [`power_on_recovery`], and for the Output row [`listed_outputs`] and
//! [`output_change`]. The one boot writer ([`crate::boot_write`]) writes
//! the file.

use std::path::Path;

use neptron_library::MachineClass;
use neptron_platform::Platform;

pub use crate::boot_write::{
    INCLUDE_FILE as OUTPUT_FILE, INCLUDE_TEMP as TEMP_FILE, PI_MARKER as FIRMWARE_CONFIG, Remount,
    SystemMount, Writable, mounted_read_only,
};

/// The content of [`OUTPUT_FILE`] for composite. The `dtparam` line sets a
/// parameter of the display overlay that comes before the include.
pub const COMPOSITE_TEXT: &str = "enable_tvout=1\ndtparam=composite\n";

/// The time after the start of the first run of a boot in which the blind
/// recovery hold also resets the output of a Pi 4, in nanoseconds. The
/// hold takes 5 s, so a hold from power-on ends well inside it.
pub const POWER_ON_RECOVERY_WINDOW_NS: u64 = 15_000_000_000;

/// The confirm question of a change of the video output.
pub const CHANGE_QUESTION: &str = "Change the video output?";

/// The confirm text of a change of the video output.
pub const CHANGE_MESSAGE: &str = "The Pi restarts to change the video output.";

/// The notice when the boot file was not written: nothing changed.
pub const NOT_CHANGED_NOTICE: &str =
    "The video output was not changed: the boot partition could not be written.";

/// The notice when the file is written but the run takes no reboot now.
pub const NEXT_START_NOTICE: &str = "The video output changes at the next start.";

/// The text on the confirm while the Pi restarts.
pub const RESTARTING: &str = "Restarting...";

/// The connectors of the two HDMI ports of a Pi 4.
pub const PI4_HDMI_PORTS: [&str; 2] = ["HDMI-A-1", "HDMI-A-2"];

/// The connector of the composite output of a Pi 4.
pub const PI4_COMPOSITE: &str = "Composite-1";

/// The output that the firmware of a Pi 4 turns on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PiOutput {
    /// Both HDMI ports. The jack has no video.
    Hdmi,
    /// The composite video of the jack. HDMI is off.
    Composite,
}

impl PiOutput {
    /// The content of [`OUTPUT_FILE`] for this output.
    pub fn file_text(self) -> &'static str {
        match self {
            Self::Hdmi => "",
            Self::Composite => COMPOSITE_TEXT,
        }
    }

    /// The output that the firmware takes from the content of
    /// [`OUTPUT_FILE`]: composite only with a `dtparam=composite` line.
    pub fn of_file(text: &str) -> Self {
        if text.lines().any(|line| line.trim() == "dtparam=composite") {
            Self::Composite
        } else {
            Self::Hdmi
        }
    }

    /// The output that a connector name of `display.output` needs, or
    /// `None` for a name that is no output of a Pi 4 ([`PI4_HDMI_PORTS`],
    /// [`PI4_COMPOSITE`]).
    pub fn of_connector(name: &str) -> Option<Self> {
        if PI4_HDMI_PORTS.contains(&name) {
            Some(Self::Hdmi)
        } else if name == PI4_COMPOSITE {
            Some(Self::Composite)
        } else {
            None
        }
    }
}

/// A value of `display.output` on a Pi 4: `auto` or one of its
/// connectors, in the order of the Output row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoChoice {
    /// `display.output = "auto"`: HDMI, and composite when no HDMI display
    /// answers at a boot.
    Auto,
    /// `display.output = "HDMI-A-1"`: HDMI0, never switched to composite.
    Hdmi0,
    /// `display.output = "HDMI-A-2"`: HDMI1, never switched to composite.
    Hdmi1,
    /// `display.output = "Composite-1"`.
    Composite,
}

impl VideoChoice {
    /// The four values, in the order of the Output row.
    pub const ALL: [Self; 4] = [Self::Auto, Self::Hdmi0, Self::Hdmi1, Self::Composite];

    /// The value of `display.output`.
    pub fn setting(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Hdmi0 => PI4_HDMI_PORTS[0],
            Self::Hdmi1 => PI4_HDMI_PORTS[1],
            Self::Composite => PI4_COMPOSITE,
        }
    }

    /// The output that the boot file gives for this value. `Auto` starts
    /// on HDMI: the boot rule switches to composite when no display
    /// answers.
    pub fn output(self) -> PiOutput {
        match self {
            Self::Auto | Self::Hdmi0 | Self::Hdmi1 => PiOutput::Hdmi,
            Self::Composite => PiOutput::Composite,
        }
    }

    /// The value that `display.output` holds: `None` for a name that is no
    /// connector of a Pi 4, such as `VGA-1`.
    pub fn of_setting(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.setting() == value)
    }
}

/// The state of a boot of a Pi 4: composite when the platform shows a
/// composite connector, which it does only in that state. `None` on every
/// other machine.
pub fn boot_state(platform: &Platform, machine: MachineClass) -> Option<PiOutput> {
    if machine != MachineClass::Pi4 {
        return None;
    }
    let composite = platform.connectors.iter().any(|c| c.kind == "Composite");
    Some(if composite {
        PiOutput::Composite
    } else {
        PiOutput::Hdmi
    })
}

/// The state of a run of a Pi 4 from the connector it drives: composite
/// on a composite connector, else HDMI. `None` on every other machine.
pub fn run_state(machine: MachineClass, output: &str) -> Option<PiOutput> {
    (machine == MachineClass::Pi4).then(|| {
        if PiOutput::of_connector(output) == Some(PiOutput::Composite) {
            PiOutput::Composite
        } else {
            PiOutput::Hdmi
        }
    })
}

/// The connectors that the Output row lists after `auto`. A Pi 4 (`state`
/// is `Some`) lists its three connectors always: the firmware shows only
/// the connectors of one state, and the row must offer the other one.
/// Every other machine lists the connected outputs that the run found.
pub fn listed_outputs(state: Option<PiOutput>, detected: &[String]) -> Vec<String> {
    match state {
        Some(_) => VideoChoice::ALL
            .iter()
            .filter(|c| **c != VideoChoice::Auto)
            .map(|c| c.setting().to_owned())
            .collect(),
        None => detected.to_vec(),
    }
}

/// The value that a pick of `chosen` on the Output row writes, with a
/// restart, when `display.output` holds `current`. Every change restarts
/// a Pi 4, also one on the side in use: the connector opens only at a
/// start. `None` changes nothing: no Pi 4 (`state` is `None`), the value
/// already set, or a name that is no value of a Pi 4.
pub fn output_change(state: Option<PiOutput>, current: &str, chosen: &str) -> Option<VideoChoice> {
    state?;
    if chosen == current {
        return None;
    }
    VideoChoice::of_setting(chosen)
}

/// The output the first run of a boot switches to, with one reboot, or
/// `None` to stay. `named` is `display.output` when it names a connector.
/// `no_display` says that the wait ended with no display that answers.
///
/// - A named HDMI or composite connector of a Pi 4 needs its state.
/// - Any other name counts as `auto`: no connector of a Pi 4 has it, so
///   the run drops it and the rule decides.
/// - `auto` in the HDMI state with no display: composite.
/// - `auto` in the composite state: stay, also when an HDMI display is
///   connected later. A sign of an HDMI display in the composite state
///   would enter in this arm only; no such sign is read, because no check
///   shows yet that a Pi 4 in that state sees the plug (OP-135).
/// - `file` is the output that the boot file holds now. When it names the
///   wanted output already, the last switch did not take effect: a new
///   write and reboot would loop, so the run stays.
pub fn boot_switch(
    state: PiOutput,
    named: Option<&str>,
    no_display: bool,
    file: PiOutput,
) -> Option<PiOutput> {
    let wanted = match named.and_then(PiOutput::of_connector) {
        Some(wanted) => wanted,
        None if state == PiOutput::Hdmi && no_display => PiOutput::Composite,
        None => return None,
    };
    (wanted != state && wanted != file).then_some(wanted)
}

/// True when the blind recovery hold at `since_start_ns` after the start
/// of the run resets the output of a Pi 4 to `auto`: in the first run of
/// a boot, inside [`POWER_ON_RECOVERY_WINDOW_NS`], in the composite state
/// or with a named output. With `auto` in the HDMI state the menu is on an
/// HDMI display already, and the hold is the usual recovery.
pub fn power_on_recovery(
    state: Option<PiOutput>,
    first_run: bool,
    since_start_ns: u64,
    named: bool,
) -> bool {
    let Some(state) = state else {
        return false;
    };
    first_run
        && since_start_ns <= POWER_ON_RECOVERY_WINDOW_NS
        && (state == PiOutput::Composite || named)
}

/// Carries out [`boot_switch`] for the first run of a boot in `state`:
/// writes the boot file in `boot` and returns true when the run must end
/// with a reboot. With no power control (`power`) the launcher cannot
/// reboot, so nothing is written. A write that fails keeps the state of
/// this boot. Each step goes to `log`.
pub fn switch_at_boot(
    boot: &Path,
    state: PiOutput,
    named: Option<&str>,
    no_display: bool,
    power: bool,
    mount: &mut impl Remount,
    mut log: impl FnMut(String),
) -> bool {
    let file = file_output(boot);
    let Some(wanted) = boot_switch(state, named, no_display, file) else {
        if named
            .and_then(PiOutput::of_connector)
            .is_some_and(|w| w != state)
        {
            log(format!(
                "{OUTPUT_FILE} gives {file:?} already, and the boot is on {state:?}; no second reboot"
            ));
        }
        return false;
    };
    if !power {
        log(format!(
            "the Pi 4 needs {wanted:?}, and the launcher carries out no reboot; the output stays"
        ));
        return false;
    }
    match crate::boot_write::write_include(boot, FIRMWARE_CONFIG, wanted.file_text(), mount) {
        Ok(written) => {
            for note in written.log {
                log(note);
            }
            log(format!(
                "{OUTPUT_FILE} now gives {wanted:?}; the Pi restarts"
            ));
            true
        }
        Err(e) => {
            log(format!("{e}; the output stays {state:?}"));
            false
        }
    }
}

/// The output that the boot file in `boot` gives: HDMI for a missing or
/// unreadable file, as for the firmware.
pub fn file_output(boot: &Path) -> PiOutput {
    read_output(&boot.join(OUTPUT_FILE)).unwrap_or(PiOutput::Hdmi)
}

/// The output of the file at `path`, or `None` when it cannot be read.
fn read_output(path: &Path) -> Option<PiOutput> {
    let text = std::fs::read(path).ok()?;
    Some(PiOutput::of_file(&String::from_utf8_lossy(&text)))
}

#[cfg(test)]
mod tests;
