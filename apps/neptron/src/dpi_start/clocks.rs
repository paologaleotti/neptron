use std::path::{Path, PathBuf};

use neptron_types::{GpuCaps, PclockGrid};
use neptron_video::{ClockParent, PLLD_PER_RATE_HZ, PLLD_RATE_TOLERANCE_HZ, pi3_plld_clocks_khz};
use thiserror::Error;

use crate::video_output::Model;

/// The rates of the parents of the DPI clock and the parent in use, as
/// the start reads them once from `debugfs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClockRead {
    /// The parents, in the order of the clock mux ([`dpi_clock_parents`]).
    pub parents: Vec<ClockParent>,
    /// The parent of the DPI clock now (`clk_parent`). Empty for a clock
    /// with no parent now (an orphan): `debugfs` then prints nothing.
    pub current: String,
    /// The rate of the DPI clock now (`clk_rate`), in hertz.
    pub current_rate_hz: u64,
}

/// Why the read of the parent rates gives nothing.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ClockReadError {
    /// A file cannot be read: no `debugfs`, or a clock with another name.
    #[error("cannot read {path}: {error}")]
    Read {
        /// The file.
        path: PathBuf,
        /// The error of the read.
        error: String,
    },
    /// A rate is not a whole number of hertz.
    #[error("{path} holds {text:?}, not a rate in hertz")]
    Rate {
        /// The file.
        path: PathBuf,
        /// Its text, trimmed.
        text: String,
    },
}

/// The clock folder of `debugfs`.
pub const CLOCK_FOLDER: &str = "/sys/kernel/debug/clk";

/// The clock of the crystal in [`CLOCK_FOLDER`]. The cprman driver names
/// its first parent `xosc` and takes the real name from the device tree:
/// the `clock-output-names` of the crystal node, `osc` on a Pi 3 and 4.
pub const CRYSTAL_CLOCK: &str = "osc";

/// The parents of the DPI clock of a Pi 3 and 4 that have a rate, in the
/// order of the clock mux of the kernel. The order counts: on a tie the
/// kernel takes the first parent. The BCM2711 of a Pi 4 registers no PLLH,
/// so its DPI clock has no `pllh_aux`. Empty for a model with no DPI clock
/// of the cprman.
pub fn dpi_clock_parents(model: Model) -> &'static [&'static str] {
    match model {
        Model::Pi3 => &[
            CRYSTAL_CLOCK,
            "plla_per",
            "pllc_per",
            "plld_per",
            "pllh_aux",
        ],
        Model::Pi4 => &[CRYSTAL_CLOCK, "plla_per", "pllc_per", "plld_per"],
        Model::Pi5 | Model::Pc | Model::OtherArm => &[],
    }
}

/// The clock of the DPI in [`CLOCK_FOLDER`].
pub const DPI_CLOCK: &str = "dpi";

/// The caps of a board output on `model`: `caps` of the capability table,
/// with list B of a Pi 3 added to its grid when `read` allows it, and the
/// line for the log. Every other model, and a Pi 3 whose read does not
/// allow list B, keeps the grid of the table (list A).
pub fn board_grid(
    model: Model,
    caps: GpuCaps,
    read: &Result<ClockRead, ClockReadError>,
) -> (GpuCaps, String) {
    let Some(grid) = caps.pclock_grid else {
        return (caps, "the output has no clock grid".to_owned());
    };
    if model != Model::Pi3 {
        return (caps, "the grid of the table".to_owned());
    }
    let read = match read {
        Ok(read) => read,
        Err(e) => return (caps, format!("list A only: {e}")),
    };
    let list_b: Vec<u32> = pi3_plld_clocks_khz(&read.parents, &read.current)
        .into_iter()
        .filter(|khz| {
            let hz = u64::from(*khz) * 1_000;
            (u64::from(caps.pclock_min_hz)..=u64::from(caps.pclock_max_hz)).contains(&hz)
        })
        .collect();
    if list_b.is_empty() {
        return (caps, format!("list A only: {}", no_list_b(read)));
    }
    let mut clocks = grid.clocks_khz().to_vec();
    clocks.extend(&list_b);
    match PclockGrid::from_khz(&clocks) {
        Ok(merged) => (
            GpuCaps {
                pclock_grid: Some(merged),
                ..caps
            },
            format!("list A and list B {list_b:?} kHz from plld_per"),
        ),
        Err(e) => (
            caps,
            format!("list A only: the grid with list B is refused: {e:?}"),
        ),
    }
}

/// Reads the rates of the [`dpi_clock_parents`] of `model` and the parent
/// of the DPI clock from the clock folder `folder` of `debugfs`.
///
/// # Errors
///
/// [`ClockReadError`] for the first file that cannot be read or that
/// does not parse. A missing parent is an error: list B needs all of
/// them, because the kernel compares them all. An empty `clk_parent` of
/// the DPI clock is no error: it is a clock with no parent now, which is
/// no `pllc` parent.
pub fn read_clock_parents(folder: &Path, model: Model) -> Result<ClockRead, ClockReadError> {
    let names = dpi_clock_parents(model);
    let mut parents = Vec::with_capacity(names.len());
    for name in names {
        parents.push(ClockParent {
            name: (*name).to_owned(),
            rate_hz: read_rate(folder, name)?,
        });
    }
    let current = read_text(&folder.join(DPI_CLOCK).join("clk_parent"))?;
    let current_rate_hz = read_rate(folder, DPI_CLOCK)?;
    Ok(ClockRead {
        parents,
        current,
        current_rate_hz,
    })
}

/// Reads the rate of the crystal ([`CRYSTAL_CLOCK`]) alone from the clock
/// folder `folder` of `debugfs`, so a parent that cannot be read does not
/// hide it.
///
/// # Errors
///
/// [`ClockReadError`] for a file that cannot be read or does not parse.
pub fn read_crystal(folder: &Path) -> Result<u64, ClockReadError> {
    read_rate(folder, CRYSTAL_CLOCK)
}

fn read_rate(folder: &Path, clock: &str) -> Result<u64, ClockReadError> {
    let path = folder.join(clock).join("clk_rate");
    let text = read_text(&path)?;
    text.parse()
        .map_err(|_| ClockReadError::Rate { path, text })
}

/// Why list B of a Pi 3 is empty, for the log.
fn no_list_b(read: &ClockRead) -> String {
    if read.current.starts_with("pllc") {
        return format!(
            "the DPI clock runs from {}, which the firmware moves",
            read.current
        );
    }
    match read.parents.iter().find(|p| p.name == "plld_per") {
        Some(p) if p.rate_hz.abs_diff(PLLD_PER_RATE_HZ) > PLLD_RATE_TOLERANCE_HZ => {
            format!(
                "plld_per runs at {} Hz, not {PLLD_PER_RATE_HZ} Hz",
                p.rate_hz
            )
        }
        _ => "the kernel takes no whole divider of plld_per for any clock of list B".to_owned(),
    }
}

fn read_text(path: &Path) -> Result<String, ClockReadError> {
    std::fs::read_to_string(path)
        .map(|text| text.trim().to_owned())
        .map_err(|e| ClockReadError::Read {
            path: path.to_path_buf(),
            error: e.to_string(),
        })
}

#[cfg(test)]
mod tests;
