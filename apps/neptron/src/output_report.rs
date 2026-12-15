//! The reply of the control request `output`: the video output of the run.
//!
//! The start keeps what it read ([`StartOutput`]). The frame thread adds
//! the mode on the wire ([`report`]). The I/O thread of the control socket
//! then reads the clock of the DPI or the kernel log of a board run
//! ([`complete`]), so the frame thread does no file I/O for the request.

use neptron_ipc::{BoardChecks, ClockReadBack, IncludeReport, OutputReport};
use neptron_kms::DpiClock;
use neptron_types::Modeline;

use crate::dpi_start::TreeShown;
use crate::video_output::{Board, Model};

/// Every model, for the read of a model name in the reply.
const MODELS: [Model; 5] = [
    Model::Pc,
    Model::Pi3,
    Model::Pi4,
    Model::Pi5,
    Model::OtherArm,
];

/// The text that names the driver of the DPI of a Pi 5 in the kernel log.
pub const RP1_DPI_LOG_NAME: &str = "rp1-dpi";

/// What the start of a run read about its video output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartOutput {
    /// The model of the machine.
    pub model: Model,
    /// The text of the boot include as the start read it; `None` on a
    /// machine with no include.
    pub include: Option<String>,
    /// The start checks of a board choice; `None` for every other choice.
    pub board: Option<BoardStart>,
    /// The card that opened.
    pub card: Option<String>,
    /// The connector that opened.
    pub connector: String,
}

/// The start checks of a board choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardStart {
    /// The board of the choice.
    pub board: Board,
    /// The table entry and the tree that the checks found, or the text of
    /// their refusal.
    pub checked: Result<(String, TreeShown), String>,
}

/// The reply for `start` with `mode` on the wire. The clock and the
/// kernel log are left for [`complete`].
pub fn report(start: &StartOutput, mode: Option<Modeline>) -> OutputReport {
    OutputReport {
        model: model_name(start.model).to_owned(),
        include: start.include.as_ref().map(|text| IncludeReport {
            sha256: crate::sha256::hex(text.as_bytes()),
            text: text.clone(),
        }),
        board: start.board.as_ref().map(board_checks),
        card: start.card.clone(),
        connector: Some(start.connector.clone()),
        mode,
        line_rate_mhz: mode.map(|m| m.line_rate_mhz()),
        field_rate_mhz: mode.map(|m| m.field_rate_mhz()),
        clock: None,
        clock_error: None,
        rp1_dpi: None,
        kernel_log_error: None,
    }
}

/// What the I/O thread reads for `report`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalRead {
    /// Nothing: no board passed its checks, or the model has no read.
    Nothing,
    /// The DPI clock in `debugfs` (Pi 3 and 4).
    DpiClock,
    /// The kernel log, for the last line of [`RP1_DPI_LOG_NAME`] (Pi 5).
    KernelLog,
}

/// The read that `report` needs: only a board whose checks passed has a
/// DPI on the wire. The model comes back from its name in the reply,
/// which [`model_name`] gives.
pub fn local_read(report: &OutputReport) -> LocalRead {
    let passed = report.board.as_ref().is_some_and(|b| b.refusal.is_none());
    let model = MODELS
        .into_iter()
        .find(|model| model_name(*model) == report.model);
    match model {
        _ if !passed => LocalRead::Nothing,
        Some(Model::Pi3 | Model::Pi4) => LocalRead::DpiClock,
        Some(Model::Pi5) => LocalRead::KernelLog,
        Some(Model::Pc | Model::OtherArm) | None => LocalRead::Nothing,
    }
}

/// Adds to `report` the read that [`local_read`] names: `read_clock` for
/// the DPI clock, or `read_log` for the kernel log. A clock read that
/// fails goes to `clock_error`, a log read that fails to
/// `kernel_log_error`.
pub fn complete(
    report: &mut OutputReport,
    read_clock: impl FnOnce() -> Result<DpiClock, String>,
    read_log: impl FnOnce() -> Result<String, String>,
) {
    match local_read(report) {
        LocalRead::Nothing => {}
        LocalRead::DpiClock => match read_clock() {
            Ok(clock) => {
                report.clock = Some(ClockReadBack {
                    rate_hz: clock.rate_hz,
                    parent: clock.parent,
                });
            }
            Err(e) => report.clock_error = Some(e),
        },
        LocalRead::KernelLog => match read_log() {
            Ok(log) => report.rp1_dpi = last_rp1_line(&log),
            Err(e) => report.kernel_log_error = Some(e),
        },
    }
}

/// The last line of `log` that names [`RP1_DPI_LOG_NAME`], trimmed.
pub fn last_rp1_line(log: &str) -> Option<String> {
    log.lines()
        .rev()
        .find(|line| line.contains(RP1_DPI_LOG_NAME))
        .map(|line| line.trim().to_owned())
}

/// The name of `model` in the reply.
pub fn model_name(model: Model) -> &'static str {
    match model {
        Model::Pc => "pc",
        Model::Pi3 => "pi3",
        Model::Pi4 => "pi4",
        Model::Pi5 => "pi5",
        Model::OtherArm => "other_arm",
    }
}

fn board_checks(board: &BoardStart) -> BoardChecks {
    let value = board.board.preset().value.to_owned();
    match &board.checked {
        Ok((entry, tree)) => BoardChecks {
            board: value,
            refusal: None,
            caps_entry: Some(entry.clone()),
            dpi_node: Some(tree.dpi_node.clone()),
            pins: tree.pins.clone(),
            bus_format: Some(tree.bus_format),
        },
        Err(refusal) => BoardChecks {
            board: value,
            refusal: Some(refusal.clone()),
            caps_entry: None,
            dpi_node: None,
            pins: Vec::new(),
            bus_format: None,
        },
    }
}

#[cfg(test)]
mod tests;
