use std::sync::{Arc, Mutex};
use std::thread::ThreadId;

use super::*;

/// A light that records its states and the thread that set each.
#[derive(Clone, Default)]
struct Recorded(Arc<Mutex<Vec<(bool, ThreadId)>>>);

impl Recorded {
    fn states(&self) -> Vec<bool> {
        self.0
            .lock()
            .expect("states")
            .iter()
            .map(|(on, _)| *on)
            .collect()
    }
}

impl Light for Recorded {
    fn set(&mut self, on: bool) -> Result<bool, LightError> {
        self.0
            .lock()
            .expect("states")
            .push((on, std::thread::current().id()));
        Ok(true)
    }
}

/// A light that cannot be set.
struct Broken;

impl Light for Broken {
    fn set(&mut self, on: bool) -> Result<bool, LightError> {
        Err(LightError::Device {
            light: "the test light",
            on,
            source: "no LED".into(),
        })
    }
}

/// No device has the light.
struct Missing;

impl Light for Missing {
    fn set(&mut self, _: bool) -> Result<bool, LightError> {
        Ok(false)
    }
}

#[test]
fn only_the_thread_of_the_cue_sets_the_light_and_its_drop_turns_it_off() {
    let light = Recorded::default();
    let (cue, log) = LedCue::start(light.clone(), u64::MAX);
    assert!(log.is_empty(), "{log:?}");
    assert!(cue.is_some());
    drop(cue);
    assert_eq!(light.states(), [true, false]);
    let here = std::thread::current().id();
    assert!(
        light
            .0
            .lock()
            .expect("states")
            .iter()
            .all(|(_, id)| *id != here),
        "a thread that cannot start leaves the light off"
    );
}

#[test]
fn the_light_goes_off_at_the_end_of_its_time() {
    let light = Recorded::default();
    let (cue, _) = LedCue::start(light.clone(), 0);
    assert!(cue.expect("a cue").finish().is_empty());
    assert_eq!(light.states(), [true, false]);
}

#[test]
fn a_light_that_does_not_turn_on_gives_no_cue() {
    let (cue, log) = LedCue::start(Broken, u64::MAX);
    assert!(cue.is_none());
    assert_eq!(
        log,
        ["the Caps Lock light does not turn on: cannot turn the test light on: no LED"]
    );
    let (cue, log) = LedCue::start(Missing, u64::MAX);
    assert!(cue.is_none());
    assert_eq!(
        log,
        ["no keyboard with a Caps Lock light; no cue before the picture"]
    );
}

/// The error of a light names the light and the state, and keeps the
/// error of the device as its source.
#[test]
fn the_error_of_a_light_has_its_context() {
    let error = Broken.set(false).expect_err("refused");
    assert_eq!(error.to_string(), "cannot turn the test light off: no LED");
    let source = std::error::Error::source(&error).expect("the device error");
    assert_eq!(source.to_string(), "no LED");
}
