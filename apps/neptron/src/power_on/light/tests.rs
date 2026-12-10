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

#[test]
fn a_fire_blinks_the_light_and_leaves_it_off() {
    let mut light = Recorded::default();
    let mut paused = 0;
    assert_eq!(blink(&mut light, |ns| paused += ns), None);
    assert_eq!(light.states(), [true, false, true, false, true, false]);
    assert_eq!(paused, 6 * 100_000_000);
    assert_eq!(
        blink(&mut Broken, |_| {}),
        Some(
            "the Caps Lock light does not blink: cannot turn the test light on: no LED".to_owned()
        )
    );
}

fn sysfs(name: &str, trigger: Option<&str>) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("neptron-act-{name}-{}", std::process::id()));
    // A leftover of an earlier run with the same process id; absence is fine.
    let _ = std::fs::remove_dir_all(&dir);
    if let Some(text) = trigger {
        let led = dir.join(ACT_LED_DIR);
        std::fs::create_dir_all(&led).expect("the LED folder");
        std::fs::write(led.join("trigger"), text).expect("trigger");
    }
    dir
}

fn read(root: &std::path::Path, file: &str) -> String {
    std::fs::read_to_string(root.join(ACT_LED_DIR).join(file)).expect(file)
}

#[test]
fn the_selected_trigger_is_the_name_in_brackets() {
    assert_eq!(
        selected_trigger("none [mmc0] timer heartbeat\n"),
        Some("mmc0")
    );
    assert_eq!(selected_trigger("[none] timer"), Some("none"));
    assert_eq!(selected_trigger("none timer"), None);
}

#[test]
fn before_a_reboot_the_activity_led_blinks_until_the_restart() {
    let root = sysfs("reboot", Some("none [mmc0] timer"));
    let mut paused = 0;
    let log = fire_act_led(&root, LightEnd::Reboot, |ns| paused += ns);
    assert!(log[0].contains("until the restart"), "{log:?}");
    assert_eq!(read(&root, "trigger"), "timer");
    assert_eq!(read(&root, "delay_on"), "100");
    assert_eq!(read(&root, "delay_off"), "100");
    assert_eq!(paused, 0, "no wait before a reboot");
    // The folder is the test's own; a failed removal leaves a temp folder.
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn with_no_machine_restart_the_activity_led_gets_its_trigger_back() {
    let root = sysfs("restore", Some("none [mmc0] timer"));
    let mut seen = None;
    let log = fire_act_led(&root, LightEnd::Restore, |ns| {
        seen = Some(read(&root, "trigger"));
        assert_eq!(ns, FIRE_LIGHT_NS);
    });
    assert_eq!(seen.as_deref(), Some("timer"), "it blinks during the wait");
    assert_eq!(read(&root, "trigger"), "mmc0");
    assert!(log[0].contains("trigger mmc0 again"), "{log:?}");
    // The folder is the test's own; a failed removal leaves a temp folder.
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn with_no_activity_led_the_light_is_skipped_and_logged() {
    let root = sysfs("none", None);
    let log = fire_act_led(&root, LightEnd::Reboot, |_| {});
    assert!(log[0].starts_with("no activity LED at"), "{log:?}");
    assert!(!root.exists(), "nothing is made");
}

#[test]
fn a_trigger_that_cannot_be_written_is_logged() {
    let root = sysfs("refused", None);
    let led = root.join(ACT_LED_DIR);
    std::fs::create_dir_all(led.join("delay_on")).expect("a folder in the place of a file");
    std::fs::write(led.join("trigger"), "[mmc0]").expect("trigger");
    let log = fire_act_led(&root, LightEnd::Reboot, |_| {});
    assert!(
        log[0].starts_with("the activity LED does not blink"),
        "{log:?}"
    );
    // The folder is the test's own; a failed removal leaves a temp folder.
    let _ = std::fs::remove_dir_all(&root);
}

/// A failed write of a delay after the trigger is `timer` gives the old
/// trigger back, so the LED does not stay on a timer with no delays.
#[test]
fn a_delay_that_cannot_be_written_gives_the_old_trigger_back() {
    let root = sysfs("delay-refused", None);
    let led = root.join(ACT_LED_DIR);
    std::fs::create_dir_all(led.join("delay_on")).expect("a folder in the place of a file");
    std::fs::write(led.join("trigger"), "none [mmc0] timer").expect("trigger");
    let log = fire_act_led(&root, LightEnd::Restore, |_| {});
    assert_eq!(read(&root, "trigger"), "mmc0", "{log:?}");
    assert!(
        log[0].starts_with("the activity LED does not blink"),
        "{log:?}"
    );
    // The folder is the test's own; a failed removal leaves a temp folder.
    let _ = std::fs::remove_dir_all(&root);
}
