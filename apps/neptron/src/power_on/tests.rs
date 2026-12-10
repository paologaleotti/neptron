use std::cell::Cell;
use std::rc::Rc;

use neptron_types::Control;

use super::*;
use crate::video_output::FileChange;

const S: u64 = 1_000_000_000;

#[test]
fn a_hold_from_power_on_fires_five_seconds_after_the_logo() {
    let mut window = PowerOnWindow::new();
    // The buttons are down from the first poll; a display wait of 15 s
    // comes before the logo.
    for t in 0..=15 {
        assert!(!window.poll(t * S, true), "{t} s: no cue yet");
    }
    window.cue(15 * S);
    assert_eq!(window.open_ns(), Some(15 * S));
    assert!(!window.poll(19 * S, true));
    assert!(window.poll(20 * S, true), "5 s after the logo");
    assert!(!window.poll(21 * S, true), "once");
    assert!(window.fired());
    assert!(window.ended(21 * S));
}

#[test]
fn the_light_at_the_first_poll_opens_the_window_there() {
    let mut window = PowerOnWindow::new();
    window.poll(2 * S, false);
    window.cue(2 * S);
    assert_eq!(window.open_ns(), Some(2 * S));
    window.cue(9 * S);
    assert_eq!(
        window.open_ns(),
        Some(2 * S),
        "the logo after it changes nothing"
    );
    assert!(!window.ended(17 * S));
    assert!(window.ended(17 * S + 1));
}

#[test]
fn with_no_cue_the_window_waits_and_a_hold_counts_from_its_opening() {
    let mut window = PowerOnWindow::new();
    window.poll(0, true);
    assert_eq!(window.open_ns(), None);
    assert!(!window.ended(100 * S), "never ends before it opens");
    // A run with no card gives the first poll as its cue.
    window.cue(0);
    assert!(window.poll(5 * S, true));
}

#[test]
fn a_hold_that_starts_late_in_the_window_fires_after_it() {
    let mut window = PowerOnWindow::new();
    window.poll(0, false);
    window.cue(0);
    assert!(!window.poll(15 * S, true), "down at the last moment");
    assert!(!window.ended(16 * S), "a hold in progress");
    assert!(window.poll(20 * S, true), "it ends after the window");
}

#[test]
fn a_hold_that_starts_after_the_window_never_fires() {
    let mut window = PowerOnWindow::new();
    window.poll(0, false);
    window.cue(0);
    window.poll(15 * S + 1, true);
    assert!(window.ended(15 * S + 1));
    assert!(!window.poll(30 * S, true));
}

#[test]
fn a_release_starts_the_hold_again() {
    let mut window = PowerOnWindow::new();
    window.poll(0, true);
    window.cue(0);
    window.poll(4 * S, true);
    window.poll(4 * S + 1, false);
    assert!(!window.poll(5 * S, true));
    assert!(!window.poll(9 * S, true));
    assert!(window.poll(10 * S, true));
}

/// A source whose combination is down while its flag is set.
struct Pad {
    down: Rc<Cell<bool>>,
    sent: bool,
}

impl InputSource for Pad {
    fn poll(&mut self, out: &mut Vec<InputEvent>) {
        let down = self.down.get();
        if down != self.sent {
            for control in [Control::Select, Control::Start] {
                out.push(InputEvent {
                    device: 0,
                    control,
                    value: i16::from(down),
                });
            }
            self.sent = down;
        }
    }
}

fn listener(down: &Rc<Cell<bool>>) -> Listener<Pad> {
    Listener::new(Pad {
        down: Rc::clone(down),
        sent: false,
    })
}

#[test]
fn the_run_gets_the_controls_that_are_still_down() {
    let down = Rc::new(Cell::new(true));
    let mut held = listener(&down);
    held.poll(0);
    let (_, events) = held.into_parts();
    assert_eq!(events.len(), 2, "{events:?}");
    assert!(events.iter().all(|e| e.value == 1 && e.device == 0));

    let mut released = listener(&down);
    released.poll(0);
    down.set(false);
    released.poll(1);
    let (_, events) = released.into_parts();
    assert!(events.is_empty(), "{events:?}");
}

#[test]
fn the_wait_of_a_run_with_no_card_ends_with_the_window_or_the_hold() {
    let down = Rc::new(Cell::new(false));
    let clock = Cell::new(0);
    let mut idle = listener(&down);
    idle.window().cue(0);
    let hold = wait_for_window(
        &mut idle,
        || clock.get(),
        |ns| clock.set(clock.get() + ns),
        || false,
    );
    assert_eq!(hold, Hold::NotSeen);
    assert!(
        clock.get() > POWER_ON_RECOVERY_WINDOW_NS,
        "the whole window"
    );

    clock.set(0);
    down.set(true);
    let mut held = listener(&down);
    held.window().cue(0);
    let hold = wait_for_window(
        &mut held,
        || clock.get(),
        |ns| clock.set(clock.get() + ns),
        || false,
    );
    assert_eq!(hold, Hold::Fired);
    assert_eq!(clock.get(), BLIND_RECOVERY_HOLD_NS);
}

#[test]
fn a_stop_ends_the_wait_with_no_hold() {
    let down = Rc::new(Cell::new(true));
    let clock = Cell::new(0);
    let mut held = listener(&down);
    held.window().cue(0);
    let hold = wait_for_window(
        &mut held,
        || clock.get(),
        |ns| clock.set(clock.get() + ns),
        || clock.get() >= S,
    );
    assert_eq!(hold, Hold::NotSeen);
}

#[test]
fn the_check_before_a_restart_waits_only_for_a_combination_that_is_down() {
    let down = Rc::new(Cell::new(false));
    let clock = Cell::new(3 * S);
    let mut idle = listener(&down);
    let mut check = ListenHold {
        listener: &mut idle,
        now: || clock.get(),
        pause: |ns| clock.set(clock.get() + ns),
        stopped: || false,
    };
    assert_eq!(check.check(), Hold::NotSeen);
    assert_eq!(clock.get(), 3 * S, "no wait");

    down.set(true);
    let mut held = listener(&down);
    let mut check = ListenHold {
        listener: &mut held,
        now: || clock.get(),
        pause: |ns| clock.set(clock.get() + ns),
        stopped: || false,
    };
    assert_eq!(check.check(), Hold::Fired);
    assert_eq!(
        clock.get(),
        3 * S + BLIND_RECOVERY_HOLD_NS,
        "at most the hold"
    );
}

#[test]
fn a_combination_let_go_before_the_hold_lets_the_restart_go_on() {
    let down = Rc::new(Cell::new(true));
    let clock = Cell::new(0);
    let mut held = listener(&down);
    let mut check = ListenHold {
        listener: &mut held,
        now: || clock.get(),
        pause: |ns| {
            clock.set(clock.get() + ns);
            if clock.get() >= 2 * S {
                down.set(false);
            }
        },
        stopped: || false,
    };
    assert_eq!(check.check(), Hold::NotSeen);
}

#[test]
fn only_both_buttons_on_one_port_are_the_combination() {
    let mut ports = PortStates::new();
    let press = |device, control| InputEvent {
        device,
        control,
        value: 1,
    };
    ports.apply(&[press(0, Control::Select), press(1, Control::Start)]);
    assert!(!combination_down(&ports), "two ports");
    ports.apply(&[press(1, Control::Select)]);
    assert!(combination_down(&ports));
}

fn run_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("neptron-power-on-{name}-{}", std::process::id()));
    // A leftover of an earlier run with the same process id; absence is fine.
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn the_window_mark_is_made_once_per_boot_and_never_by_a_relaunch() {
    let root = run_dir("mark");
    let path = root.join("run").join(WINDOW_MARK_FILE);
    assert_eq!(window_mark(true, &path), WindowMark::Earlier, "a relaunch");
    assert!(!path.exists(), "a relaunch makes no mark");
    assert_eq!(window_mark(false, &path), WindowMark::Opened);
    assert_eq!(
        window_mark(false, &path),
        WindowMark::Earlier,
        "a run after a crash"
    );
    let blocked = path.join("below-a-file");
    let WindowMark::Failed(error) = window_mark(false, &blocked) else {
        panic!("a file in the place of the folder");
    };
    assert!(error.contains(WINDOW_MARK_FILE), "{error}");
    // The folder is the test's own; a failed removal leaves a temp folder.
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn only_the_run_that_made_the_mark_listens() {
    let failed = WindowMark::Failed("refused".to_owned());
    assert_eq!(
        start_plan(true, &WindowMark::Opened),
        StartPlan::NoCardListen
    );
    assert_eq!(
        start_plan(true, &WindowMark::Earlier),
        StartPlan::NoCardExit,
        "at once"
    );
    assert_eq!(start_plan(true, &failed), StartPlan::NoCardExit);
    assert_eq!(start_plan(false, &WindowMark::Opened), StartPlan::Listen);
    assert_eq!(start_plan(false, &WindowMark::Earlier), StartPlan::NoListen);
    assert_eq!(
        start_plan(false, &failed),
        StartPlan::NoListen,
        "no mark, no reset"
    );
}

/// Effects that are recorded, and refuse what the test says.
#[derive(Default)]
struct Records {
    calls: Vec<String>,
    refuse_auto: bool,
    refuse_include: bool,
    /// The file and the old place give `auto` already.
    nothing_to_change: bool,
}

fn refused(what: &str) -> crate::video_start::IncludeError {
    crate::video_start::IncludeError::Counter {
        path: std::path::PathBuf::from(what),
        source: std::io::Error::other("refused"),
    }
}

impl IncludeIo for Records {
    fn write_include(&mut self, text: &str) -> Result<(), crate::video_start::IncludeError> {
        if self.refuse_include {
            return Err(refused("include"));
        }
        self.calls.push(format!("include {text:?}"));
        Ok(())
    }

    fn write_counter(&mut self, value: u32) -> Result<(), crate::video_start::IncludeError> {
        self.calls.push(format!("counter {value}"));
        Ok(())
    }

    fn write_auto(&mut self) -> Result<FileChange, crate::video_start::IncludeError> {
        if self.refuse_auto {
            return Err(refused("neptron.toml"));
        }
        self.calls.push("auto".to_owned());
        Ok(if self.nothing_to_change {
            FileChange::Kept
        } else {
            FileChange::Written
        })
    }

    fn clear_old_output(&mut self) -> Result<bool, crate::video_start::IncludeError> {
        self.calls.push("clear".to_owned());
        Ok(!self.nothing_to_change)
    }
}

fn pi4() -> MachineFacts {
    MachineFacts::new(
        crate::video_output::Model::Pi4,
        vec![crate::video_output::Card::new(
            "card1",
            &["HDMI-A-1", "Composite-1"],
        )],
    )
}

fn composite_state() -> MachineFacts {
    let mut facts = pi4();
    facts.include = crate::pi_output::COMPOSITE_TEXT.to_owned();
    facts
}

fn fire(facts: &MachineFacts, choice: &VideoChoice, io: &mut Records) -> EarlyFire {
    let applied = crate::video_output::validate(choice, facts).expect("valid");
    act_on_early_fire(
        choice,
        applied,
        facts,
        RuleOutput::Hdmi,
        io,
        &mut Vec::new(),
    )
}

/// An early fire writes only toward `auto`, restarts the machine only
/// when the include changes, and writes nothing when all is `auto`.
#[test]
fn an_early_fire_moves_only_toward_auto() {
    let choice = VideoChoice::parse("Composite-1").expect("parse");
    let mut io = Records::default();
    let reboot = fire(&composite_state(), &choice, &mut io);
    assert_eq!(reboot, EarlyFire::Reboot);
    assert_eq!(io.calls[0], "auto");
    assert_eq!(
        io.calls.len(),
        3,
        "auto, the old place, then the include: {:?}",
        io.calls
    );
    assert_eq!(fire_exit(&reboot, false), FireExit::Reboot);
    assert_eq!(reboot.light(), Some(LightEnd::Reboot));

    let mut io = Records::default();
    let run = fire(&pi4(), &choice, &mut io);
    let EarlyFire::Recovered { applied } = &run else {
        panic!("the include is auto already: {run:?}");
    };
    assert_eq!(applied.choice, VideoChoice::Auto);
    assert_eq!(io.calls, ["auto", "clear"]);
    assert_eq!(fire_exit(&run, false), FireExit::GoOn, "no relaunch");
    assert_eq!(fire_exit(&run, true), FireExit::NoDisplay);
    assert_eq!(run.light(), Some(LightEnd::Restore));

    let mut io = Records::default();
    let usual = fire(&pi4(), &VideoChoice::Auto, &mut io);
    assert_eq!(usual, EarlyFire::Usual);
    assert!(io.calls.is_empty(), "no write");
    assert_eq!(fire_exit(&usual, false), FireExit::GoOn);
    assert_eq!(usual.light(), None, "no light for no write");
}

/// A recovery that finds the file and the old place on `auto` and the
/// include right changes nothing: no restart, and the start goes on.
#[test]
fn an_early_fire_with_nothing_to_change_restarts_nothing() {
    let choice = VideoChoice::parse("Composite-1").expect("parse");
    let mut io = Records {
        nothing_to_change: true,
        ..Records::default()
    };
    let run = fire(&pi4(), &choice, &mut io);
    let EarlyFire::Run {
        applied,
        notice: None,
    } = &run
    else {
        panic!("nothing changed: {run:?}");
    };
    assert_eq!(applied.choice, VideoChoice::Auto);
    assert_eq!(io.calls, ["auto", "clear"]);
    assert_eq!(run.light(), None, "no light when nothing changed");
    for no_card in [false, true] {
        assert_ne!(fire_exit(&run, no_card), FireExit::Reboot);
    }
}

/// The recovery at the restart decision shows a light only after a
/// change, and makes the choice of the run `auto` unless a write failed.
#[test]
fn a_recovery_outcome_gives_its_light_and_its_choice() {
    let auto = crate::video_output::applied_auto(&pi4());
    let cases = [
        (IncludeOutcome::Restart, Some(LightEnd::Reboot), false),
        (
            IncludeOutcome::Recovered {
                applied: auto.clone(),
            },
            Some(LightEnd::Restore),
            true,
        ),
        (
            IncludeOutcome::Run {
                applied: auto.clone(),
                notice: None,
            },
            None,
            true,
        ),
        (
            IncludeOutcome::Run {
                applied: auto,
                notice: Some("not written".to_owned()),
            },
            None,
            false,
        ),
    ];
    for (outcome, light, auto) in cases {
        assert_eq!(
            after_recovery(&outcome),
            AfterRecovery { light, auto },
            "{outcome:?}"
        );
    }
}

/// A recovery that cannot write never restarts anything: the start goes
/// on with the rule and the notice, so a write that fails at each start
/// makes no loop.
#[test]
fn a_recovery_that_cannot_write_restarts_nothing() {
    let choice = VideoChoice::parse("Composite-1").expect("parse");
    for (facts, refuse_auto, refuse_include) in [
        (pi4(), true, false),
        (composite_state(), true, false),
        (composite_state(), false, true),
    ] {
        let mut io = Records {
            refuse_auto,
            refuse_include,
            ..Records::default()
        };
        let result = fire(&facts, &choice, &mut io);
        let EarlyFire::Run {
            applied,
            notice: Some(_),
        } = &result
        else {
            panic!("a notice: {result:?}");
        };
        assert_eq!(applied.choice, VideoChoice::Auto, "the rule");
        for no_card in [false, true] {
            assert_ne!(fire_exit(&result, no_card), FireExit::Reboot);
        }
        assert_eq!(fire_exit(&result, false), FireExit::GoOn);
        assert_eq!(result.light(), None, "no light for no write");
    }
}

/// A pad that reports the combination at rest fires at most once in a
/// boot: only the run that made the mark listens, and every other run of
/// the boot, after a relaunch or a crash, does not.
#[test]
fn a_combination_at_rest_fires_at_most_once_in_a_boot() {
    let root = run_dir("at-rest");
    let path = root.join("run").join(WINDOW_MARK_FILE);
    let down = Rc::new(Cell::new(true));
    let choice = VideoChoice::parse("Composite-1").expect("parse");
    let mut fires = 0;
    for run in 0..6 {
        let relaunch = run % 2 == 1;
        let plan = start_plan(false, &window_mark(relaunch, &path));
        if plan != StartPlan::Listen {
            continue;
        }
        let clock = Cell::new(0);
        let mut pad = listener(&down);
        let hold = wait_for_hold(
            &mut pad,
            || clock.get(),
            |ns| clock.set(clock.get() + ns),
            || false,
        );
        if hold == Hold::Fired {
            fires += 1;
            let mut io = Records {
                refuse_auto: true,
                ..Records::default()
            };
            let result = fire(&pi4(), &choice, &mut io);
            assert_eq!(fire_exit(&result, false), FireExit::GoOn);
        }
    }
    assert_eq!(fires, 1);
    // The folder is the test's own; a failed removal leaves a temp folder.
    let _ = std::fs::remove_dir_all(&root);
}
