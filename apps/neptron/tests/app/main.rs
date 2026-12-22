//! Tier 2 of the frontend: the real frontend on the fakes of
//! `neptron-testkit` (display, audio, input, simulated clock), the built
//! test core through the real host, and the UI crawler.
//!
//! The runs are long, so each test is ignored in tier 1 and runs in tier 2:
//! `cargo xtask verify --tier 2`, or alone with
//! `cargo xtask test -p neptron --run-ignored only`.

#![forbid(unsafe_code)]

mod arcade;
mod audio;
mod board_run;
mod boot;
mod boot_file;
mod console_width;
mod continued;
mod control;
mod controls;
mod core_options;
mod crawler;
mod discs;
mod dpi_guard;
mod edid_notice;
mod end_to_end;
mod faults;
mod game_controls;
mod generic_pads;
mod grid_pattern;
mod hot_plug;
mod hung_prompt;
mod internal_resolution;
mod machines;
mod named_crt;
mod network;
mod no_signal;
mod output;
mod pad_test;
mod pads;
mod panel;
mod pause;
mod picture_pair;
mod picture_position;
mod picture_walk;
mod players;
mod recovery;
mod recovery_beep;
mod remapping;
mod rescan;
mod rig;
mod saves;
mod screensaver;
mod start;
mod states;
mod system;
mod tate;
mod turned_output;
mod tv;
mod vertical;
mod video_output;
