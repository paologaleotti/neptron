//! Integration tests of neptron-video: the engine on the fake display and
//! the simulated clock, timing check 5, and the scripted safety scenarios
//! of the guard.

#![forbid(unsafe_code)]

mod check5;
mod engine;
mod faults;
mod flicker;
mod guard_boot;
mod guard_confirm;
mod guard_no_signal;
mod guard_recovery;
mod guard_replug;
mod guard_rig;
mod guard_tv;
mod harness;
mod hold;
mod inputs;
mod menu_turned;
mod panel;
mod playstation;
mod scanlines;
mod stall;
mod tate;
mod unmatched_dpi;
