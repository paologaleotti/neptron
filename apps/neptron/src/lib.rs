//! The frontend: the wiring of the crates, and no logic of its own.
//!
//! A run is one process. It shows the game list, or it runs one game,
//! because a process holds one core. [`Shell::boot`] starts a run from the
//! relaunch file of the run before; [`Shell::step`] runs one frame. The
//! binary picks the backend (the KMS display or the desktop window), and
//! the tier 2 tests run the same code on the fakes of `neptron-testkit`.

#![forbid(unsafe_code)]

mod action_names;
pub mod atomic;
pub mod beep;
pub mod bios_offers;
pub mod boot_file;
pub mod boot_output;
pub mod boot_write;
pub mod button_moves;
pub mod clock_watch;
pub mod config;
pub mod control;
pub mod controllers;
pub mod controls_page;
pub mod core_pages;
pub mod devices;
pub mod disc_launch;
pub mod display;
pub mod display_wait;
pub mod display_watch;
pub mod dpi_start;
pub mod game_controls;
pub mod game_files;
pub mod gl_offer;
pub mod heartbeat;
pub mod layouts;
pub mod library;
pub mod logbook;
pub mod machine;
pub mod menu_icons;
pub mod nav;
pub mod network;
pub mod notices;
pub mod options;
pub mod outbox;
pub mod output_report;
pub mod output_start;
pub mod pad_map_view;
pub mod pad_maps;
pub mod pad_notes;
pub mod pad_page;
pub mod pad_test_view;
pub mod pages;
pub mod paths;
pub mod pi_output;
pub mod power;
pub mod power_on;
pub mod presets;
pub mod prestart;
pub mod record;
pub mod relaunch;
pub mod row_help;
mod sha256;
pub mod share_saves;
pub mod shell;
pub mod speed_notice;
pub mod start_failure;
pub mod state_pages;
pub mod stop;
pub mod storage;
#[cfg(test)]
mod test_disc;
pub mod tv;
pub mod video_output;
pub mod video_restart;
pub mod video_start;

pub use paths::Paths;
pub use relaunch::{NextRun, RELAUNCH_EXIT_CODE};
pub use shell::{BootError, Booted, ControlInput, Devices, MENU_SOURCE, Outcome, Runtime, Shell};

use neptron_backend::{AudioSink, Clock, Display, InputSource};
use neptron_input::PadRoster;

/// The version of NEPTRON, as Cargo gives it (`0.2.0-dev` for a development
/// build): the backends give it to the run ([`Runtime::version`]).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Runs frames until the run ends, and serves the control protocol
/// between them.
pub fn run<D: Display, S: AudioSink, I: InputSource + PadRoster, C: Clock + Clone>(
    shell: &mut Shell<D, S, I, C>,
    mut control: Option<&mut control::ControlPort>,
) -> Outcome {
    loop {
        if let Some(port) = control.as_deref_mut() {
            port.serve(shell, shell.now_ns());
        }
        if let Some(outcome) = shell.step() {
            return outcome;
        }
    }
}
