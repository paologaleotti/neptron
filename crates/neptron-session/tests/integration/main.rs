//! Integration tests of neptron-session: scripted sessions of the test core
//! through the real host, on the fake display, the fake audio, scripted
//! input and the simulated clock, and timing check 6.

#![forbid(unsafe_code)]

mod arcade;
mod core_folders;
mod discs;
mod faults;
mod frame_times;
mod gl;
mod harness;
mod launch;
mod pacing;
mod pacing_edges;
mod pads;
mod saves;
mod session;
mod slow_notice;
mod speed;
mod speed_watch;
mod start;
mod states;
mod timing;
mod volume;
