use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use neptron_testkit::{FakeDisplay, SimClock};
use neptron_types::{Filter, Rect, Rotation, Scanlines, Scene, VerticalBlend};
use neptron_video::validate_mode;

use super::*;
use crate::presets::Presets;
use crate::video_output::{MonitorAnswer, PANEL_15_KHZ, PANEL_31_KHZ};

fn parent(name: &str, rate_hz: u64) -> ClockParent {
    ClockParent {
        name: name.to_owned(),
        rate_hz,
    }
}

/// The parents of a Pi 4 at the start: the crystal at 54 MHz, PLLA off,
/// PLLC and PLLD. A BCM2711 registers no PLLH.
fn pi4_read() -> ClockRead {
    ClockRead {
        parents: vec![
            parent("osc", 54_000_000),
            parent("plla_per", 0),
            parent("pllc_per", 1_000_000_000),
            parent("plld_per", 750_000_000),
        ],
        current: "osc".to_owned(),
        current_rate_hz: START_RATE_HZ,
    }
}

/// The rate of the DPI clock at the start in the Pi 4 read: the clock of
/// no mode of the tests.
const START_RATE_HZ: u64 = 1_000_000;

fn pi4_replay() -> ClockReplay {
    ClockReplay::of(Model::Pi4, &pi4_read()).expect("a Pi 4 has a replay")
}

fn read(parent: &str, rate_hz: u64) -> Result<DpiClock, DpiClockError> {
    Ok(DpiClock {
        rate_hz,
        parent: parent.to_owned(),
    })
}

/// 6.75 MHz is the crystal of a Pi 4 divided by 8.
const ASKED_HZ: u64 = 6_750_000;

/// The verdict of a commit on the Pi 4 replay, from the crystal, with no
/// clock kept.
fn verdict(asked_hz: u64, read: Result<DpiClock, DpiClockError>) -> ClockVerdict {
    clock_verdict(asked_hz, &pi4_replay(), "osc", None, read)
}

fn clock(parent: &str, rate_hz: u64) -> DpiClock {
    DpiClock {
        rate_hz,
        parent: parent.to_owned(),
    }
}

#[test]
fn the_clock_of_the_replay_matches() {
    assert_eq!(
        verdict(ASKED_HZ, read("osc", ASKED_HZ)),
        ClockVerdict::Match(clock("osc", ASKED_HZ))
    );
}

#[test]
fn another_parent_at_the_same_rate_is_a_mismatch() {
    assert_eq!(
        verdict(ASKED_HZ, read("plld_per", ASKED_HZ)),
        ClockVerdict::Mismatch(ClockFault {
            asked_hz: ASKED_HZ,
            expected: Some(("osc".to_owned(), ASKED_HZ)),
            read: clock("plld_per", ASKED_HZ),
        })
    );
}

#[test]
fn a_rate_one_hertz_off_is_a_mismatch() {
    let verdict = verdict(ASKED_HZ, read("osc", ASKED_HZ - 1));
    assert!(matches!(verdict, ClockVerdict::Mismatch(_)), "{verdict:?}");
}

#[test]
fn a_parent_rate_that_moved_after_the_start_is_a_mismatch() {
    // The crystal never moves; this replays a PLL parent that the start
    // read at one rate and that runs at another one now.
    let replay = ClockReplay {
        parents: vec![parent("plld_per", 500_000_000)],
        soc_skips_pllc: true,
        start: clock("plld_per", 0),
    };
    let asked = 50_000_000;
    assert_eq!(
        clock_verdict(asked, &replay, "plld_per", None, read("plld_per", asked)),
        ClockVerdict::Match(clock("plld_per", asked))
    );
    let verdict = clock_verdict(
        asked,
        &replay,
        "plld_per",
        None,
        read("plld_per", 54_000_000),
    );
    assert!(matches!(verdict, ClockVerdict::Mismatch(_)), "{verdict:?}");
}

#[test]
fn a_clock_that_no_parent_gives_is_a_mismatch() {
    let replay = ClockReplay {
        parents: vec![parent("osc", 0)],
        soc_skips_pllc: false,
        start: clock("osc", 0),
    };
    let verdict = clock_verdict(ASKED_HZ, &replay, "osc", None, read("osc", ASKED_HZ));
    assert_eq!(
        verdict,
        ClockVerdict::Mismatch(ClockFault {
            asked_hz: ASKED_HZ,
            expected: None,
            read: clock("osc", ASKED_HZ),
        })
    );
}

#[test]
fn a_read_that_fails_gives_no_verdict_and_names_the_error() {
    let error = DpiClockError::Read {
        path: PathBuf::from("/sys/kernel/debug/clk/dpi/clk_rate"),
        error: "no such file".to_owned(),
    };
    let ClockVerdict::NoRead(line) = verdict(ASKED_HZ, Err(error)) else {
        panic!("a failed read is no verdict");
    };
    assert!(
        line.contains("/sys/kernel/debug/clk/dpi/clk_rate"),
        "{line}"
    );
    assert!(line.contains("the validator is the only wall"), "{line}");
}

/// The parents of a Pi 3 at the start, with the clock on `plld_per`.
fn pi3_pllc_replay() -> ClockReplay {
    let read = ClockRead {
        parents: vec![
            parent("osc", 19_200_000),
            parent("plla_per", 0),
            parent("pllc_per", 1_000_000_000),
            parent("plld_per", 500_000_000),
            parent("pllh_aux", 0),
        ],
        current: "plld_per".to_owned(),
        current_rate_hz: 0,
    };
    ClockReplay::of(Model::Pi3, &read).expect("a Pi 3")
}

/// `bcm2835_clock_determine_rate` skips a `pllc` parent on a BCM2835 unless
/// the clock runs from a `pllc` parent before the commit; the BCM2711
/// skips none.
#[test]
fn the_replay_skips_pllc_by_the_parent_before_each_commit_on_a_pi_3_only() {
    let pi3 = pi3_pllc_replay();
    assert_eq!(pi3.start.parent, "plld_per");
    assert!(pi3.skips_pllc("plld_per"));
    assert!(
        pi3.skips_pllc(""),
        "a clock with no parent now is no pllc clock"
    );
    assert!(pi3.skips_pllc("osc"));
    assert!(!pi3.skips_pllc("pllc_per"));
    assert!(
        !pi3.skips_pllc("pllc_aux"),
        "any name that starts with pllc"
    );
    let pi4 = pi4_replay();
    assert!(!pi4.skips_pllc("osc"));
    assert!(!pi4.skips_pllc("plld_per"));

    // pllc_per / 10 and plld_per / 5 both give 100 MHz exactly; pllc_per
    // comes first in the mux, so it wins the tie when it is not skipped.
    let asked = 100_000_000;
    let from_pllc = clock("pllc_per", asked);
    assert_eq!(
        clock_verdict(asked, &pi3, "pllc_per", None, Ok(from_pllc.clone())),
        ClockVerdict::Match(from_pllc.clone()),
        "from pllc the kernel may stay on pllc"
    );
    assert_eq!(
        clock_verdict(asked, &pi3, "plld_per", None, Ok(clock("plld_per", asked))),
        ClockVerdict::Match(clock("plld_per", asked))
    );
    assert!(
        matches!(
            clock_verdict(asked, &pi3, "plld_per", None, Ok(from_pllc)),
            ClockVerdict::Mismatch(_)
        ),
        "from plld_per the kernel never takes pllc"
    );
}

#[test]
fn a_failed_mode_set_that_left_the_kept_clock_is_no_fault() {
    let kept = clock("osc", 13_500_000);
    assert_eq!(
        clock_verdict(
            ASKED_HZ,
            &pi4_replay(),
            "osc",
            Some(&kept),
            Ok(kept.clone())
        ),
        ClockVerdict::Match(kept.clone())
    );
    assert_eq!(
        clock_verdict(
            ASKED_HZ,
            &pi4_replay(),
            "osc",
            Some(&kept),
            read("osc", ASKED_HZ)
        ),
        ClockVerdict::Match(clock("osc", ASKED_HZ)),
        "or the commit reached the wire"
    );
    assert!(matches!(
        clock_verdict(
            ASKED_HZ,
            &pi4_replay(),
            "osc",
            Some(&kept),
            read("plld_per", 1)
        ),
        ClockVerdict::Mismatch(_)
    ));
}

#[test]
fn only_a_pi_3_and_a_pi_4_have_a_replay() {
    for model in [Model::Pi5, Model::Pc, Model::OtherArm] {
        assert_eq!(ClockReplay::of(model, &pi4_read()), None, "{model:?}");
    }
}

#[test]
fn the_line_of_a_fault_has_the_asked_the_expected_and_the_read_values() {
    let fault = ClockFault {
        asked_hz: ASKED_HZ,
        expected: Some(("osc".to_owned(), ASKED_HZ)),
        read: DpiClock {
            rate_hz: 6_696_428,
            parent: "plld_per".to_owned(),
        },
    };
    assert_eq!(
        fault.line(),
        "the board clock was not as expected: the mode asks 6750000 Hz, the replay gives osc \
         at 6750000 Hz, and the clock reads plld_per at 6696428 Hz"
    );
}

#[test]
fn the_notice_names_the_output_of_the_rule() {
    assert_eq!(
        clock_fault_notice(RuleOutput::Hdmi),
        "NEPTRON turned the RGB board off: its signal timing was wrong. Until you restart, the video output is HDMI."
    );
    assert_eq!(
        clock_fault_notice(RuleOutput::Composite),
        "NEPTRON turned the RGB board off: its signal timing was wrong. Until you restart, the video output is composite."
    );
}

/// A new empty folder for one test.
fn folder(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("neptron-clock-watch-{}-{name}", std::process::id()));
    // A leftover of an earlier run with the same process id; absence is fine.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the folder");
    dir
}

#[test]
fn the_record_holds_the_line_and_is_found_at_the_next_start() {
    let path = folder("record").join(CLOCK_FAULT_FILE);
    assert!(!fault_recorded(&path));
    let fault = ClockFault {
        asked_hz: ASKED_HZ,
        expected: None,
        read: DpiClock {
            rate_hz: 1,
            parent: "osc".to_owned(),
        },
    };
    record_fault(&path, &fault.line()).expect("the write");
    assert!(fault_recorded(&path));
    assert_eq!(
        std::fs::read_to_string(&path).expect("the record"),
        format!("{}\n", fault.line())
    );
}

/// A mode of the 15 kHz panel timing, validated on the DPI of a Pi 4.
fn panel_mode() -> ValidatedMode {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/monitors");
    let (presets, _) = Presets::load(&dir).expect("the monitor folder");
    let profile = presets
        .get(MonitorAnswer::Khz15.default_preset())
        .expect("generic_15");
    let caps = GpuCaps {
        pclock_grid: None,
        ..dpi_caps()
    };
    validate_mode(&PANEL_15_KHZ.modeline(), profile, &caps).expect("the panel timing")
}

fn dpi_caps() -> GpuCaps {
    neptron_platform::Matrix::builtin()
        .expect("the table")
        .entries()
        .iter()
        .find(|e| e.id == "pi4_vc4_dpi")
        .expect("the entry")
        .caps
}

/// The clock that the replay gives for the panel mode, as a read-back.
fn replayed(mode: &ValidatedMode) -> DpiClock {
    let replay = pi4_replay();
    let choice = dpi_clock_choice(&replay.parents, u64::from(mode.mode().pclock_hz), false)
        .expect("the crystal gives the panel clock");
    DpiClock {
        rate_hz: choice.rate_hz,
        parent: replay.parents[choice.parent].name.clone(),
    }
}

/// The fake display with faults to turn on: a mode set that fails before
/// its commit, one that commits and then fails, a number of blanks that
/// fail, and a blank that fails while a flip is queued. It counts the
/// commits that reached the wire, and `events` records the blanks.
#[derive(Clone)]
struct Faulty {
    inner: FakeDisplay,
    fail_before_wire: Rc<Cell<bool>>,
    fail_after_commit: Rc<Cell<bool>>,
    failing_blanks: Rc<Cell<u32>>,
    blank_waits_for_flip: Rc<Cell<bool>>,
    queued: Rc<Cell<bool>>,
    blanks: Rc<Cell<u32>>,
    commits: Rc<Cell<u64>>,
    events: Rc<RefCell<Vec<&'static str>>>,
}

impl Faulty {
    fn new(inner: FakeDisplay, events: Rc<RefCell<Vec<&'static str>>>) -> Self {
        Self {
            inner,
            fail_before_wire: Rc::new(Cell::new(false)),
            fail_after_commit: Rc::new(Cell::new(false)),
            failing_blanks: Rc::new(Cell::new(0)),
            blank_waits_for_flip: Rc::new(Cell::new(false)),
            queued: Rc::new(Cell::new(false)),
            blanks: Rc::new(Cell::new(0)),
            commits: Rc::new(Cell::new(0)),
            events,
        }
    }
}

impl ModeCommits for Faulty {
    fn mode_commits(&self) -> u64 {
        self.commits.get()
    }
}

impl Display for Faulty {
    fn caps(&self) -> &GpuCaps {
        self.inner.caps()
    }

    fn set_mode(&mut self, mode: &ValidatedMode) -> Result<Modeline, DisplayError> {
        if self.fail_before_wire.get() {
            return Err(DisplayError::Device {
                operation: "modeset commit",
                reason: "busy".to_owned(),
            });
        }
        let shown = self.inner.set_mode(mode)?;
        self.commits.set(self.commits.get() + 1);
        if self.fail_after_commit.get() {
            return Err(DisplayError::Device {
                operation: "mode read-back",
                reason: "the read after the commit failed".to_owned(),
            });
        }
        Ok(shown)
    }

    fn present(&mut self, scene: &Scene) -> Result<(), DisplayError> {
        self.inner.present(scene)?;
        self.queued.set(true);
        Ok(())
    }

    fn wait_flip(&mut self) -> Result<FlipEvent, DisplayError> {
        let flip = self.inner.wait_flip();
        self.queued.set(false);
        flip
    }

    fn blank(&mut self) -> Result<(), DisplayError> {
        self.blanks.set(self.blanks.get() + 1);
        self.events.borrow_mut().push("blank");
        let busy = self.blank_waits_for_flip.get() && self.queued.get();
        if busy || self.failing_blanks.get() > 0 {
            self.failing_blanks
                .set(self.failing_blanks.get().saturating_sub(1));
            return Err(DisplayError::Device {
                operation: "blank",
                reason: "the commit failed".to_owned(),
            });
        }
        self.inner.blank()
    }

    fn present_read(
        &mut self,
        scene: &Scene,
    ) -> Result<Result<OutputPicture, ReadError>, DisplayError> {
        self.inner.present_read(scene)
    }
}

struct Rig {
    display: FakeDisplay,
    faulty: Faulty,
    watch: ClockWatch<Faulty>,
    lines: Rc<RefCell<Vec<String>>>,
    stop: Arc<AtomicBool>,
    fault: Arc<OnceLock<FaultRecord>>,
    events: Rc<RefCell<Vec<&'static str>>>,
    record_fails: Rc<Cell<bool>>,
}

/// A watched fake display whose read-back gives `reads` in turn, then the
/// last one again.
fn rig(reads: Vec<Result<DpiClock, DpiClockError>>) -> Rig {
    let display = FakeDisplay::new(SimClock::new(), dpi_caps());
    let lines = Rc::new(RefCell::new(Vec::new()));
    let stop = Arc::new(AtomicBool::new(false));
    let fault = Arc::new(OnceLock::new());
    let log_lines = lines.clone();
    let events = Rc::new(RefCell::new(Vec::new()));
    let record_fails = Rc::new(Cell::new(false));
    let record_events = events.clone();
    let fails = record_fails.clone();
    let mut reads = reads.into_iter().peekable();
    let mut last = None;
    let watch = Watch {
        replay: pi4_replay(),
        read: Box::new(move || {
            if let Some(read) = reads.next() {
                last = Some(read);
            }
            last.clone().expect("a read")
        }),
        log: Box::new(move |line| log_lines.borrow_mut().push(line.to_owned())),
        record: Box::new(move |_| {
            record_events.borrow_mut().push("record");
            if fails.get() {
                return Err("/run/neptron/board-clock-fault: no space".to_owned());
            }
            Ok(())
        }),
        stop: stop.clone(),
        fault: fault.clone(),
    };
    let faulty = Faulty::new(display.clone(), events.clone());
    Rig {
        watch: ClockWatch::new(faulty.clone(), Some(watch)),
        faulty,
        display,
        lines,
        stop,
        fault,
        events,
        record_fails,
    }
}

/// A mode set that reaches the wire and then returns a device error is
/// read back too: its mode stays on the wire for the caller.
#[test]
fn a_mode_set_that_commits_and_then_fails_is_checked() {
    let mode = panel_mode();
    let wrong = clock("plld_per", 1);
    let mut rig = rig(vec![Ok(wrong.clone())]);
    rig.faulty.fail_after_commit.set(true);
    let err = rig.watch.set_mode(&mode).expect_err("a fault");
    assert!(
        matches!(
            &err,
            DisplayError::Device {
                operation: "clock read-back",
                ..
            }
        ),
        "{err:?}"
    );
    assert_eq!(rig.display.active_mode(), None, "the output is off");
    assert_eq!(rig.fault.get().map(|f| &f.fault.read), Some(&wrong));
    assert!(rig.stop.load(Ordering::Relaxed));
}

/// A mode set that reached the wire with the replayed clock, then failed,
/// is the error of the backend and no fault.
#[test]
fn a_mode_set_that_commits_on_the_replay_and_then_fails_is_no_fault() {
    let mode = panel_mode();
    let good = replayed(&mode);
    let mut rig = rig(vec![Ok(good.clone()), Ok(good.clone()), Ok(good)]);
    rig.watch.set_mode(&mode).expect("the mode");
    rig.faulty.fail_after_commit.set(true);
    let err = rig.watch.set_mode(&mode).expect_err("the backend error");
    assert!(
        matches!(
            &err,
            DisplayError::Device {
                operation: "mode read-back",
                ..
            }
        ),
        "{err:?}"
    );
    assert!(rig.fault.get().is_none());
    assert!(!rig.stop.load(Ordering::Relaxed));
}

#[test]
fn a_blank_that_fails_at_a_fault_is_tried_again_on_each_call_and_at_the_drop() {
    let mode = panel_mode();
    let mut rig = rig(vec![Ok(clock("osc", 1))]);
    rig.faulty.failing_blanks.set(2);
    rig.watch.set_mode(&mode).expect_err("a fault");
    assert_eq!(rig.faulty.blanks.get(), 1);
    assert_eq!(rig.display.active_mode(), Some(*mode.mode()), "still on");
    assert_eq!(rig.watch.present(&blank_scene()), Err(DisplayError::NoMode));
    assert_eq!(rig.faulty.blanks.get(), 2, "tried again");
    assert_eq!(rig.display.active_mode(), Some(*mode.mode()), "still on");
    assert_eq!(rig.watch.wait_flip(), Err(DisplayError::NoMode));
    assert_eq!(rig.faulty.blanks.get(), 3);
    assert_eq!(rig.display.active_mode(), None, "off at the third try");
    assert_eq!(rig.watch.wait_flip(), Err(DisplayError::NoMode));
    assert_eq!(rig.faulty.blanks.get(), 3, "no try once it is off");

    let rig = rig_with_failed_blank(&mode);
    let display = rig.display.clone();
    let blanks = rig.faulty.blanks.clone();
    assert_eq!(display.active_mode(), Some(*mode.mode()));
    rig.faulty.failing_blanks.set(0);
    drop(rig);
    assert_eq!(blanks.get(), 2, "the drop tries again");
    assert_eq!(
        display.active_mode(),
        None,
        "off before the inner display drops"
    );
}

/// A rig after a fault whose blank failed once.
fn rig_with_failed_blank(mode: &ValidatedMode) -> Rig {
    let mut rig = rig(vec![Ok(clock("osc", 1))]);
    rig.faulty.failing_blanks.set(1);
    rig.watch.set_mode(mode).expect_err("a fault");
    rig
}

#[test]
fn a_fault_ends_the_run_by_its_record() {
    assert_eq!(fault_end(None, RuleOutput::Hdmi), FaultEnd::Run);
    let written = |written| FaultRecord {
        fault: ClockFault {
            asked_hz: ASKED_HZ,
            expected: None,
            read: clock("osc", 1),
        },
        written,
    };
    assert_eq!(
        fault_end(Some(&written(Ok(()))), RuleOutput::Hdmi),
        FaultEnd::Relaunch {
            notice: "NEPTRON turned the RGB board off: its signal timing was wrong. Until you restart, the video output is HDMI.".to_owned()
        }
    );
    let FaultEnd::PowerOff { line } = fault_end(
        Some(&written(Err("disk full".to_owned()))),
        RuleOutput::Hdmi,
    ) else {
        panic!("a record that is not written turns the machine off");
    };
    assert!(line.contains("disk full"), "{line}");
    assert!(line.contains("the machine turns off"), "{line}");
}

/// The record is written at the fault, after the blank and before the call
/// returns, so a run that dies after the fault still leaves it.
#[test]
fn the_record_is_written_at_the_fault_after_the_blank() {
    let mode = panel_mode();
    let mut rig = rig(vec![Ok(clock("plld_per", 1))]);
    rig.watch.set_mode(&mode).expect_err("a fault");
    assert_eq!(rig.events.borrow().as_slice(), ["blank", "record"]);
    assert_eq!(rig.fault.get().map(|f| &f.written), Some(&Ok(())));
    let mut rig = self::rig(vec![Ok(clock("plld_per", 1))]);
    rig.record_fails.set(true);
    rig.watch.set_mode(&mode).expect_err("a fault");
    let record = rig.fault.get().expect("the fault");
    assert!(record.written.is_err());
    assert!(
        rig.lines
            .borrow()
            .iter()
            .any(|l| l.contains("the record of the fault is not written")),
        "{:?}",
        rig.lines.borrow()
    );
    assert!(matches!(
        fault_end(Some(record), RuleOutput::Hdmi),
        FaultEnd::PowerOff { .. }
    ));
}

/// The first mode set of a run can fail before its commit (a blob, a
/// front buffer, an interrupted call): the clock is still the start clock,
/// which is no fault.
#[test]
fn a_first_mode_set_that_fails_before_the_wire_keeps_the_start_clock() {
    let mode = panel_mode();
    let mut rig = rig(vec![Ok(clock("osc", START_RATE_HZ))]);
    rig.faulty.fail_before_wire.set(true);
    let err = rig.watch.set_mode(&mode).expect_err("the backend error");
    assert!(
        matches!(
            &err,
            DisplayError::Device {
                operation: "modeset commit",
                ..
            }
        ),
        "{err:?}"
    );
    assert!(rig.fault.get().is_none(), "{:?}", rig.fault.get());
    assert!(!rig.stop.load(Ordering::Relaxed));
}

/// After a commit with no read the clock is unknown, and it is no longer
/// the start clock: a mode set that then fails before the wire is no
/// fault, and one that reached the wire must give the replay.
#[test]
fn after_a_commit_with_no_read_only_a_failure_before_the_wire_is_no_fault() {
    let first = panel_mode();
    let second = second_mode();
    let on_wire = replayed(&first);
    assert_ne!(
        on_wire,
        clock("osc", START_RATE_HZ),
        "the commit moved the clock"
    );
    assert_ne!(on_wire, replayed(&second), "two clocks");
    let no_read = DpiClockError::Read {
        path: PathBuf::from("/sys/kernel/debug/clk/dpi/clk_rate"),
        error: "busy".to_owned(),
    };
    let mut rig = rig(vec![Err(no_read), Ok(on_wire)]);
    rig.watch.set_mode(&first).expect("the mode, with no read");
    rig.faulty.fail_before_wire.set(true);
    rig.watch.set_mode(&second).expect_err("the backend error");
    assert!(rig.fault.get().is_none(), "{:?}", rig.fault.get());
    rig.faulty.fail_before_wire.set(false);
    rig.faulty.fail_after_commit.set(true);
    let err = rig.watch.set_mode(&second).expect_err("a fault");
    assert!(
        matches!(
            &err,
            DisplayError::Device {
                operation: "clock read-back",
                ..
            }
        ),
        "{err:?}"
    );
}

/// A 31 kHz mode on the DPI of a Pi 4: another clock than the panel mode.
fn second_mode() -> ValidatedMode {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/monitors");
    let (presets, _) = Presets::load(&dir).expect("the monitor folder");
    let profile = presets
        .get(MonitorAnswer::Khz31.default_preset())
        .expect("pc_31_120");
    let caps = GpuCaps {
        pclock_grid: None,
        ..dpi_caps()
    };
    validate_mode(&PANEL_31_KHZ.modeline(), profile, &caps).expect("the 31 kHz timing")
}

/// A commit that reached the wire changed the clock, so the kept clock of
/// the mode before is a fault: only the replay of the new mode is good.
#[test]
fn a_mode_set_that_commits_and_then_fails_on_the_kept_clock_is_a_fault() {
    let first = panel_mode();
    let second = second_mode();
    let kept = replayed(&first);
    assert_ne!(kept, replayed(&second), "two clocks");
    let mut rig = rig(vec![Ok(kept.clone()), Ok(kept)]);
    rig.watch.set_mode(&first).expect("the first mode");
    rig.faulty.fail_after_commit.set(true);
    let err = rig.watch.set_mode(&second).expect_err("a fault");
    assert!(
        matches!(
            &err,
            DisplayError::Device {
                operation: "clock read-back",
                ..
            }
        ),
        "{err:?}"
    );
}

/// A mode set that failed before the wire on the kept clock is no fault.
#[test]
fn a_mode_set_that_fails_before_the_wire_on_the_kept_clock_is_no_fault() {
    let first = panel_mode();
    let kept = replayed(&first);
    let mut rig = rig(vec![Ok(kept.clone()), Ok(kept)]);
    rig.watch.set_mode(&first).expect("the first mode");
    rig.faulty.fail_before_wire.set(true);
    rig.watch
        .set_mode(&second_mode())
        .expect_err("the backend error");
    assert!(rig.fault.get().is_none());
}

/// A blank that a queued flip holds back goes through once the flip lands:
/// the watch lets the wait through after a fault.
#[test]
fn a_blank_held_back_by_a_queued_flip_goes_through_after_the_flip() {
    let mode = panel_mode();
    let good = replayed(&mode);
    let mut rig = rig(vec![Ok(good), Ok(clock("plld_per", 1))]);
    rig.watch.set_mode(&mode).expect("the mode");
    rig.watch.present(&blank_scene()).expect("a frame");
    rig.faulty.blank_waits_for_flip.set(true);
    rig.faulty.fail_before_wire.set(true);
    rig.watch.set_mode(&mode).expect_err("a fault");
    assert_eq!(rig.display.active_mode(), Some(*mode.mode()), "still on");
    assert_eq!(rig.watch.wait_flip(), Err(DisplayError::NoMode));
    assert_eq!(rig.display.active_mode(), None, "off once the flip landed");
}

#[test]
fn a_commit_whose_clock_matches_keeps_the_mode() {
    let mode = panel_mode();
    let mut rig = rig(vec![Ok(replayed(&mode))]);
    rig.watch.set_mode(&mode).expect("the mode");
    assert_eq!(rig.display.active_mode(), Some(*mode.mode()));
    assert!(!rig.stop.load(Ordering::Relaxed));
    assert!(rig.fault.get().is_none());
    assert!(rig.lines.borrow().is_empty());
}

#[test]
fn a_commit_whose_clock_differs_turns_the_output_off_and_ends_the_run() {
    let mode = panel_mode();
    let wrong = DpiClock {
        parent: "plld_per".to_owned(),
        ..replayed(&mode)
    };
    let mut rig = rig(vec![Ok(wrong.clone())]);
    let err = rig.watch.set_mode(&mode).expect_err("a fault");
    assert!(
        matches!(
            &err,
            DisplayError::Device {
                operation: "clock read-back",
                ..
            }
        ),
        "{err:?}"
    );
    assert_eq!(rig.display.active_mode(), None, "the output is off");
    assert!(rig.stop.load(Ordering::Relaxed));
    let fault = &rig.fault.get().expect("the fault").fault;
    assert_eq!(fault.read, wrong);
    assert_eq!(rig.lines.borrow().as_slice(), [fault.line()]);
}

#[test]
fn after_a_fault_no_mode_and_no_frame_reach_the_display() {
    let mode = panel_mode();
    let wrong = DpiClock {
        rate_hz: 1,
        parent: "osc".to_owned(),
    };
    let mut rig = rig(vec![Ok(wrong), Ok(replayed(&mode))]);
    rig.watch.set_mode(&mode).expect_err("a fault");
    let calls = rig.display.mode_calls().len();
    assert_eq!(rig.watch.set_mode(&mode), Err(DisplayError::NoMode));
    assert_eq!(
        rig.display.mode_calls().len(),
        calls,
        "no commit after a fault"
    );
    assert_eq!(rig.display.active_mode(), None);
    assert_eq!(rig.watch.present(&blank_scene()), Err(DisplayError::NoMode));
    assert_eq!(rig.watch.wait_flip(), Err(DisplayError::NoMode));
    assert!(rig.display.frames().is_empty());
    assert!(rig.watch.core_render().is_none());
}

#[test]
fn a_read_that_fails_keeps_the_mode_and_logs_once() {
    let mode = panel_mode();
    let error = DpiClockError::Read {
        path: PathBuf::from("/sys/kernel/debug/clk/dpi/clk_rate"),
        error: "no such file".to_owned(),
    };
    let mut rig = rig(vec![Err(error)]);
    rig.watch.set_mode(&mode).expect("the mode");
    rig.watch.blank().expect("the blank");
    rig.watch.set_mode(&mode).expect("the mode again");
    assert_eq!(rig.display.active_mode(), Some(*mode.mode()));
    assert_eq!(rig.lines.borrow().len(), 1, "{:?}", rig.lines.borrow());
    assert!(!rig.stop.load(Ordering::Relaxed));
}

#[test]
fn with_no_watch_every_call_passes_through() {
    let mode = panel_mode();
    let display = FakeDisplay::new(SimClock::new(), dpi_caps());
    let faulty = Faulty::new(display.clone(), Rc::new(RefCell::new(Vec::new())));
    let mut watch = ClockWatch::new(faulty, None);
    watch.set_mode(&mode).expect("the mode");
    assert_eq!(display.active_mode(), Some(*mode.mode()));
    assert_eq!(watch.caps(), &dpi_caps());
}

fn open() -> Result<DpiOpen, DpiRefusal> {
    Ok(DpiOpen {
        card: "card0".to_owned(),
        connector: "DPI-1".to_owned(),
        caps: dpi_caps(),
        entry: String::new(),
        tree: crate::dpi_start::TreeShown::default(),
        log: Vec::new(),
    })
}

#[test]
fn a_board_run_on_a_pi_3_or_4_has_the_replay_of_its_start() {
    let clocks = Ok(pi4_read());
    assert_eq!(
        run_replay(Model::Pi4, true, Some(&open()), Some(&clocks)),
        Ok(Some(pi4_replay()))
    );
    assert!(matches!(
        run_replay(Model::Pi3, true, Some(&open()), Some(&clocks)),
        Ok(Some(_))
    ));
}

#[test]
fn a_run_that_drives_no_board_or_whose_checks_refused_has_no_replay() {
    let clocks = Ok(pi4_read());
    assert_eq!(
        run_replay(Model::Pi4, false, Some(&open()), Some(&clocks)),
        Ok(None)
    );
    assert_eq!(
        run_replay(
            Model::Pi4,
            true,
            Some(&Err(DpiRefusal::NoConnector)),
            Some(&clocks)
        ),
        Ok(None)
    );
    assert_eq!(run_replay(Model::Pi4, true, None, None), Ok(None));
    assert_eq!(
        run_replay(Model::Pi5, true, Some(&open()), Some(&clocks)),
        Ok(None)
    );
}

#[test]
fn a_board_run_with_no_parent_rates_logs_why_it_has_no_read_back() {
    let clocks = Err(ClockReadError::Read {
        path: PathBuf::from("/sys/kernel/debug/clk/osc/clk_rate"),
        error: "no such file".to_owned(),
    });
    let line = run_replay(Model::Pi4, true, Some(&open()), Some(&clocks)).expect_err("a line");
    assert!(line.contains("osc/clk_rate"), "{line}");
    assert_eq!(
        run_replay(Model::Pi5, true, Some(&open()), Some(&clocks)),
        Ok(None)
    );
}

/// A scene with no game picture and no UI.
fn blank_scene() -> Scene<'static> {
    let empty = Rect {
        x: 0,
        y: 0,
        w: 0,
        h: 0,
    };
    Scene {
        game: None,
        crop: empty,
        dest: empty,
        filter: Filter::Nearest,
        scanlines: Scanlines::NONE,
        vertical_blend: VerticalBlend::None,
        ui: None,
        ui_dest: empty,
        rotation: Rotation::R0,
        ui_rotation: Rotation::R0,
        ui_filter: Filter::Nearest,
    }
}
