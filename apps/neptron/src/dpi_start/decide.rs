use neptron_platform::{Matrix, Platform};
use neptron_types::GpuCaps;
use thiserror::Error;

use super::clocks::{ClockRead, ClockReadError, board_grid};
use super::tree::{DeviceTree, TreeMismatch, TreeShown, check_tree};
use crate::clock_watch::clock_fault_notice;
use crate::presets::Presets;
use crate::video_output::{Board, Model, MonitorAnswer, NoScreenType, default_screen_type};
use crate::video_restart::{RuleOutput, did_not_change_notice};

/// What the start read before the `DPI` connector of a board opens.
#[derive(Debug, Clone, Copy)]
pub struct DpiFacts<'a> {
    /// The model of the machine.
    pub model: Model,
    /// The board of the choice.
    pub board: Board,
    /// The monitor answer of the choice, whose panel timing the include
    /// sets. A board choice always has one; `None` is refused.
    pub answer: Option<MonitorAnswer>,
    /// The cards of this boot that the launcher holds.
    pub platform: &'a Platform,
    /// The capability table; `None` when it does not load.
    pub matrix: Option<&'a Matrix>,
    /// The live device tree, or why it cannot be read.
    pub tree: &'a Result<DeviceTree, String>,
    /// The rates of the parents of the DPI clock, or why they cannot be
    /// read.
    pub clocks: &'a Result<ClockRead, ClockReadError>,
    /// The rate of the crystal, read alone, or why it cannot be read.
    pub crystal: &'a Result<u64, ClockReadError>,
    /// The monitor presets of the run.
    pub presets: &'a Presets,
    /// An earlier run of this boot opened another output than its checked
    /// `DPI` connector, or a `DPI` connector with no check, and stopped
    /// ([`BOARD_STOP_FILE`]).
    pub stopped_before: bool,
    /// An earlier run of this boot found the board clock not as expected
    /// after a commit: the record in the run folder, or the record of
    /// this boot on the state partition.
    pub clock_fault: bool,
    /// The launcher tells this start that the power-off of the run before
    /// failed. A run turns the machine off when it cannot write a record of
    /// a board clock fault, so the start cannot tell that power-off from a
    /// power-off of the menu, and refuses the board for both.
    pub power_failed: bool,
}

/// The record file in the run folder of a run that stopped because the
/// display opened another output than the start checks allowed. It lives
/// on a RAM file system: each boot starts with none, and nothing else
/// removes it, so every later start of the boot takes the output rule.
pub const BOARD_STOP_FILE: &str = "board-stop";

/// The `DPI` connector that the run opens, with the caps of the policy
/// and the validator before the choice applies its own limits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DpiOpen {
    /// The card of the connector.
    pub card: String,
    /// The connector, such as `DPI-1`.
    pub connector: String,
    /// The caps of the table entry, with the clock grid of this boot.
    pub caps: GpuCaps,
    /// The id of the table entry.
    pub entry: String,
    /// What the live tree check found.
    pub tree: TreeShown,
    /// The lines for the log.
    pub log: Vec<String>,
}

/// Why the run does not open the `DPI` connector. Each reason counts as
/// "no DPI connector": the run takes the output rule.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DpiRefusal {
    /// An earlier run of this boot stopped on an output that the checks
    /// did not allow.
    #[error("an earlier run of this boot stopped on an output that the start checks did not allow")]
    StoppedBefore,
    /// An earlier run of this boot read back a board clock that was not
    /// the clock of the replay.
    #[error("an earlier run of this boot found the board clock not as expected")]
    ClockFault,
    /// The power-off of the run before failed. That power-off can be the
    /// end of a board clock fault whose records were not written.
    #[error("the power-off of the run before failed, and it can be the end of a board clock fault")]
    PowerOffFailed,
    /// The machine is not a Raspberry Pi 3, 4 or 5.
    #[error("a GPIO board needs a Raspberry Pi 3, 4 or 5, and this is {model:?}")]
    NotAPi {
        /// The model.
        model: Model,
    },
    /// No card that the launcher holds shows a `DPI` connector.
    #[error("no card shows a DPI connector")]
    NoConnector,
    /// A Pi 5 has a card of the composite output, which shares the video
    /// clock with the DPI: the include did not apply.
    #[error("{card} is a card of the composite output, which cannot run beside the DPI")]
    CompositeCard {
        /// The card of the composite output.
        card: String,
    },
    /// The capability table has no checked entry with a clock grid for
    /// the DPI of this model.
    #[error("the DPI of {model:?} has the table entry {entry:?}, not {wanted:?} with a clock grid")]
    NoClockTable {
        /// The model.
        model: Model,
        /// The entry that matched, if any.
        entry: Option<String>,
        /// The entry that this model needs.
        wanted: &'static str,
    },
    /// The board choice has no monitor answer, so no panel timing to
    /// check.
    #[error("the board choice has no monitor answer")]
    NoAnswer,
    /// The presets have no screen type inside the class of the answer.
    #[error("{0}")]
    ScreenType(NoScreenType),
    /// The crystal that the start reads is not the source of the clock
    /// grid of the table: every clock of the grid would be wrong.
    #[error("osc runs at {read_hz} Hz, and the clock grid of the table is of {table_hz} Hz")]
    Crystal {
        /// The rate of the crystal that the start reads.
        read_hz: u64,
        /// The source rate of the grid of the table entry.
        table_hz: u32,
    },
    /// The rate of the crystal of a grid cannot be read, so the grid
    /// cannot be checked. `debugfs` is mounted at each boot of the image.
    #[error("the crystal rate cannot be read: {0}")]
    CrystalUnread(String),
    /// The live device tree cannot be read.
    #[error("the device tree cannot be read: {0}")]
    TreeUnread(String),
    /// The live device tree does not show the board.
    #[error("the device tree does not show the board: {0}")]
    Tree(TreeMismatch),
}

/// The driver of the composite output of a Pi 5.
pub const PI5_COMPOSITE_DRIVER: &str = "drm-rp1-vec";

/// The connector type of the DPI.
pub const DPI_KIND: &str = "DPI";

impl DpiRefusal {
    /// The notice of the refusal for a boot whose output rule is `rule`.
    pub fn notice(&self, rule: RuleOutput) -> String {
        match self {
            Self::NoClockTable { .. } => format!(
                "NEPTRON cannot use the RGB board on this Pi model. This start uses {}.",
                rule.words()
            ),
            Self::ScreenType(missing) => format!(
                "NEPTRON has no screen type for {}, so it cannot use the RGB board. This start uses {}.",
                missing.answer.screen(),
                rule.words()
            ),
            Self::ClockFault => clock_fault_notice(rule),
            Self::PowerOffFailed => format!(
                "The RGB board had a fault and the Pi could not turn off. The board stays off until you restart. This start uses {}.",
                rule.words()
            ),
            _ => did_not_change_notice(rule),
        }
    }
}

/// The checks of the start before the `DPI` connector of a board opens,
/// in this order: no stop and no board clock fault of an earlier run of
/// this boot, no failed power-off of the run before, a Pi, a monitor answer whose default preset the presets
/// have inside its class, a `DPI` connector on a held
/// card, on a Pi 5 no card of the composite output, the table entry of
/// the model with a clock grid on a Pi 3 and 4 (the entry of the Pi 5 on
/// a Pi 5), a crystal that its own read finds at the source rate of that
/// grid (a crystal read that fails refuses), and the live device tree of
/// the board with the panel timing of the answer. The clock grid of a Pi 3
/// takes list B when the read of the parent rates allows it; a parent read
/// that fails keeps list A.
///
/// # Errors
///
/// The first [`DpiRefusal`].
pub fn check(facts: &DpiFacts<'_>) -> Result<DpiOpen, DpiRefusal> {
    if facts.stopped_before {
        return Err(DpiRefusal::StoppedBefore);
    }
    if facts.clock_fault {
        return Err(DpiRefusal::ClockFault);
    }
    if facts.power_failed {
        return Err(DpiRefusal::PowerOffFailed);
    }
    let wanted = match facts.model {
        Model::Pi3 => PI3_ENTRY,
        Model::Pi4 => PI4_ENTRY,
        Model::Pi5 => PI5_ENTRY,
        model @ (Model::Pc | Model::OtherArm) => return Err(DpiRefusal::NotAPi { model }),
    };
    let answer = facts.answer.ok_or(DpiRefusal::NoAnswer)?;
    default_screen_type(answer, facts.presets).map_err(DpiRefusal::ScreenType)?;
    let connector = facts
        .platform
        .connectors
        .iter()
        .find(|c| c.kind == DPI_KIND)
        .ok_or(DpiRefusal::NoConnector)?;
    if facts.model == Model::Pi5
        && let Some(gpu) = facts
            .platform
            .gpus
            .iter()
            .find(|g| g.driver.as_deref() == Some(PI5_COMPOSITE_DRIVER))
    {
        return Err(DpiRefusal::CompositeCard {
            card: gpu.card.clone(),
        });
    }
    let entry = facts.matrix.and_then(|matrix| {
        let gpu = facts
            .platform
            .gpus
            .iter()
            .find(|g| g.card == connector.card)?;
        matrix.lookup(gpu, DPI_KIND)
    });
    let (caps, source_hz) = match entry {
        Some(entry)
            if entry.id == wanted
                && (facts.model == Model::Pi5 || entry.caps.pclock_grid.is_some()) =>
        {
            (entry.caps, entry.pclock_grid_source_hz)
        }
        _ => {
            return Err(DpiRefusal::NoClockTable {
                model: facts.model,
                entry: entry.map(|e| e.id.clone()),
                wanted,
            });
        }
    };
    if let Some(table_hz) = source_hz {
        let read_hz = facts
            .crystal
            .as_ref()
            .map_err(|e| DpiRefusal::CrystalUnread(e.to_string()))?;
        if *read_hz != u64::from(table_hz) {
            return Err(DpiRefusal::Crystal {
                read_hz: *read_hz,
                table_hz,
            });
        }
    }
    let tree = facts
        .tree
        .as_ref()
        .map_err(|e| DpiRefusal::TreeUnread(e.clone()))?;
    let shown = check_tree(
        tree,
        facts.model,
        facts.board.preset().bus,
        &answer.panel_timing(),
    )
    .map_err(DpiRefusal::Tree)?;
    let (caps, grid_line) = board_grid(facts.model, caps, facts.clocks);
    Ok(DpiOpen {
        card: connector.card.clone(),
        connector: connector.name.clone(),
        caps,
        entry: wanted.to_owned(),
        tree: shown,
        log: vec![
            format!("the device tree shows {}", facts.board.preset().label),
            format!("the clock grid of {}: {grid_line}", connector.name),
        ],
    })
}

/// The caps of the display of a board run: the caps of the checked table
/// entry with the clock grid of this boot, cut to the buffer size of
/// `backend` (the caps that the backend gets for the connector). The
/// clock limits, the interlace flag and the grid come only from the
/// check, so a lookup of the backend that finds another entry cannot
/// widen them.
pub fn board_caps(backend: &GpuCaps, open: &DpiOpen) -> GpuCaps {
    GpuCaps {
        max_width: open.caps.max_width.min(backend.max_width),
        max_height: open.caps.max_height.min(backend.max_height),
        ..open.caps
    }
}

/// The table entry of the DPI of a Pi 3, with the grid of its crystal.
const PI3_ENTRY: &str = "pi_vc4_dpi";

/// The table entry of the DPI of a Pi 4.
const PI4_ENTRY: &str = "pi4_vc4_dpi";

/// The table entry of the DPI of a Pi 5, which has no grid: the RP1 sets
/// its video clock for each mode.
const PI5_ENTRY: &str = "pi5_rp1_dpi";

#[cfg(test)]
mod tests;
