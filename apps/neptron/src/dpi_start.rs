//! The checks of the start before the `DPI` connector of a GPIO board
//! opens: the model and its table entry with a clock grid, no composite
//! card beside it on a Pi 5, the crystal of the clock grid, and the live
//! device tree of the board. Any failed check counts as a boot that shows
//! no `DPI` connector: the run takes the output rule with a notice, and
//! the signal stays off.
//!
//! The decisions are pure. The reads of `/proc/device-tree` and of the
//! clock folder of `debugfs` are the only I/O, and the start does them
//! once.

mod clocks;
mod decide;
#[cfg(test)]
mod fixtures;
mod tree;

pub use clocks::{
    CLOCK_FOLDER, CRYSTAL_CLOCK, ClockRead, ClockReadError, DPI_CLOCK, board_grid,
    dpi_clock_parents, read_clock_parents, read_crystal,
};
pub use decide::{
    BOARD_STOP_FILE, DPI_KIND, DpiFacts, DpiOpen, DpiRefusal, PI5_COMPOSITE_DRIVER, board_caps,
    check,
};
pub use tree::{
    DeviceTree, PANEL_COMPATIBLE, TREE_NODES_MAX, TREE_PROPERTY_BYTES_MAX, TreeMismatch, TreeShown,
    check_tree, read_device_tree,
};
