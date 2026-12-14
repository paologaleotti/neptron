use std::path::Path;

use neptron_audio::{BEEP_PEAK_SAMPLE, INPUT_EVENT_BYTES, beep_frames};
use neptron_backend::Clock;
use neptron_testkit::{AudioOptions, FakeAudio, SimClock};

use super::*;

/// The rate of the fake sound card, in hertz.
const RATE_HZ: u32 = 48_000;
/// The queue of the fake sound card: 128 ms at 48 kHz, as the SDL sink.
const CAPACITY_FRAMES: usize = 6_144;

/// A new empty folder for one test.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("neptron-beep-{}-{name}", std::process::id()));
    // A leftover of an earlier run with the same process id; absence is fine.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the folder");
    dir
}

/// A tone source under `dir` that does not wait. With `speaker`, sysfs
/// lists a PC speaker as `event5`; with `node` too, its event device is a
/// plain file.
fn tones(dir: &Path, speaker: bool, node: bool) -> ToneSource {
    if speaker {
        let caps = dir.join("sys/class/input/event5/device/capabilities");
        std::fs::create_dir_all(&caps).expect("sysfs");
        std::fs::write(caps.join("snd"), "6\n").expect("snd");
    }
    if node {
        std::fs::create_dir_all(dir.join("dev/input")).expect("dev");
        std::fs::write(dir.join("dev/input/event5"), b"").expect("node");
    }
    ToneSource {
        sysfs: dir.join("sys"),
        dev: dir.join("dev"),
        pause: Arc::new(|_: u64| {}),
    }
}

/// The tones written to the event device of [`tones`], in hertz.
fn played(dir: &Path) -> Vec<i32> {
    let bytes = std::fs::read(dir.join("dev/input/event5")).expect("the events");
    let at = INPUT_EVENT_BYTES - 4;
    bytes
        .chunks_exact(INPUT_EVENT_BYTES)
        .map(|e| i32::from_ne_bytes([e[at], e[at + 1], e[at + 2], e[at + 3]]))
        .collect()
}

fn card(clock: &SimClock, capacity_frames: usize) -> FakeAudio {
    FakeAudio::with_options(
        clock.clone(),
        RATE_HZ,
        AudioOptions {
            capacity_frames,
            device_rate_mhz: None,
            keep_samples: true,
        },
    )
}

/// The hold fires one beep plan: the sound card gets the whole beep in
/// one write at the fixed level, the PC speaker gets its three steps, and
/// the end waits only until the card has played it.
#[test]
fn a_fire_beeps_once_on_both_devices() {
    let dir = folder("both");
    let clock = SimClock::starting_at(1_000);
    let audio = card(&clock, CAPACITY_FRAMES);
    let source = tones(&dir, true, true);
    let mut log = Vec::new();
    let beep = EarlyBeep::start(Some(audio.clone()), Some(&source), clock.now_ns(), &mut log);
    assert!(log.is_empty(), "{log:?}");
    let writes = audio.writes();
    assert_eq!(writes.len(), 1, "one write");
    assert_eq!(
        writes[0].taken_frames,
        beep_frames(RATE_HZ),
        "the whole beep"
    );
    let log = beep.finish(
        || clock.now_ns(),
        |ns| {
            clock.advance(ns);
        },
    );
    assert!(log.is_empty(), "{log:?}");
    assert_eq!(
        clock.now_ns() - 1_000,
        BEEP_LENGTH_NS + BEEP_DEVICE_TAIL_NS,
        "the end waits for the card only"
    );
    assert_eq!(audio.played_frames(), beep_frames(RATE_HZ) as u64);
    assert_eq!(played(&dir), [988, 1_319, 0]);
}

/// The beep has no volume: every sample is at the fixed peak, whatever
/// the volume setting is.
#[test]
fn the_sound_card_gets_the_fixed_level() {
    let clock = SimClock::new();
    let mut audio = card(&clock, CAPACITY_FRAMES);
    assert_eq!(card_beep(&mut audio), None);
    let samples = audio.samples();
    assert_eq!(samples.len(), beep_frames(RATE_HZ) * 2);
    assert!(
        samples
            .iter()
            .all(|s| s.unsigned_abs() == BEEP_PEAK_SAMPLE.unsigned_abs())
    );
}

/// No sound card and no tone device: the beep logs both, and the end
/// does not wait.
#[test]
fn no_device_answers_and_the_end_does_not_wait() {
    let dir = folder("none");
    let clock = SimClock::new();
    let source = tones(&dir, false, false);
    let mut log = Vec::new();
    let beep = EarlyBeep::<FakeAudio>::start(None, Some(&source), clock.now_ns(), &mut log);
    assert_eq!(log, ["the beep has no sound card"]);
    let log = beep.finish(
        || clock.now_ns(),
        |ns| {
            clock.advance(ns);
        },
    );
    assert_eq!(log, ["the beep has no tone device (no PC speaker)"]);
    assert_eq!(clock.now_ns(), 0, "no wait");
}

/// Both devices fail: a card that takes nothing and a speaker whose node
/// does not open. Both are logged, and the end comes at once after the
/// time of the beep.
#[test]
fn failing_devices_are_logged_and_the_end_is_bounded() {
    let dir = folder("failing");
    let clock = SimClock::new();
    let audio = card(&clock, 0);
    let source = tones(&dir, true, false);
    let mut log = Vec::new();
    let beep = EarlyBeep::start(Some(audio), Some(&source), clock.now_ns(), &mut log);
    assert_eq!(
        log,
        [format!(
            "the sound card took 0 of the {} frames of the beep",
            beep_frames(RATE_HZ)
        )]
    );
    let log = beep.finish(
        || clock.now_ns(),
        |ns| {
            clock.advance(ns);
        },
    );
    assert_eq!(log.len(), 1, "{log:?}");
    assert!(
        log[0].starts_with("the beep skips a tone device: cannot open the tone device"),
        "{log:?}"
    );
    assert!(clock.now_ns() <= EARLY_BEEP_LIMIT_NS);
}

/// A sound card that never plays its queue ends the wait at the limit.
#[test]
fn a_card_that_does_not_play_ends_the_wait_at_the_limit() {
    let clock = SimClock::new();
    let audio = FakeAudio::with_options(
        clock.clone(),
        RATE_HZ,
        AudioOptions {
            capacity_frames: CAPACITY_FRAMES,
            device_rate_mhz: Some(1),
            keep_samples: false,
        },
    );
    let mut log = Vec::new();
    let beep = EarlyBeep::start(Some(audio), None, clock.now_ns(), &mut log);
    assert!(log.is_empty(), "{log:?}");
    assert!(
        beep.finish(
            || clock.now_ns(),
            |ns| {
                clock.advance(ns);
            }
        )
        .is_empty()
    );
    assert_eq!(clock.now_ns(), EARLY_BEEP_LIMIT_NS);
}

/// One beep at a time in a run: a second fire while the first plays is
/// refused, a fire after its end beeps again, and the log of the first
/// comes with the second.
#[test]
fn no_second_beep_while_one_plays() {
    let dir = folder("gate");
    let mut beeper = Beeper::new(Some(tones(&dir, true, true)));
    let mut log = Vec::new();
    assert!(beeper.start(0, &mut log));
    assert!(!beeper.start(BEEP_LENGTH_NS - 1, &mut log), "it plays");
    let first = beeper.thread.take().expect("the tone thread");
    let mut lines = first.finish();
    assert!(lines.is_empty(), "{lines:?}");
    assert_eq!(played(&dir), [988, 1_319, 0]);
    assert!(beeper.start(BEEP_LENGTH_NS, &mut log), "it ended");
    lines.extend(beeper.finish());
    assert!(lines.is_empty(), "{lines:?}");
    assert!(log.is_empty(), "{log:?}");
    assert_eq!(played(&dir), [988, 1_319, 0, 988, 1_319, 0]);
}

/// A run with no tone device beeps on its sound card only; the gate
/// still holds.
#[test]
fn a_run_with_no_tone_source_has_the_gate_only() {
    let mut beeper = Beeper::new(None);
    let mut log = Vec::new();
    assert!(beeper.start(10, &mut log));
    assert!(!beeper.start(11, &mut log));
    assert!(beeper.start(10 + BEEP_LENGTH_NS, &mut log));
    assert!(log.is_empty());
    assert!(beeper.finish().is_empty());
}

/// While the tone thread of a beep still plays, a second beep is refused
/// even after the time of the gate: the thread holds each wait until the
/// test releases it.
#[test]
fn a_beep_whose_thread_still_plays_refuses_a_second_one() {
    let dir = folder("held");
    let (release, waits) = std::sync::mpsc::sync_channel::<()>(0);
    let waits = std::sync::Mutex::new(waits);
    let mut source = tones(&dir, true, true);
    source.pause = Arc::new(move |_: u64| {
        // The pause must be `Sync` and a receiver is not, so it sits in a
        // lock. Only the beep thread takes it, and the second beep starts
        // after the first is joined, so the guard held across the receive
        // never blocks another thread.
        let waits = waits
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // A bound against a hang of the test only: each wait is released.
        let _ = waits.recv_timeout(std::time::Duration::from_secs(10));
    });
    let mut beeper = Beeper::new(Some(source));
    let mut log = Vec::new();
    assert!(beeper.start(0, &mut log));
    assert!(
        !beeper.start(2 * BEEP_LENGTH_NS, &mut log),
        "the thread still plays"
    );
    for _ in 0..2 {
        release.send(()).expect("a wait of the first beep");
    }
    let first = beeper.thread.take().expect("the tone thread");
    assert!(first.finish().is_empty());
    assert_eq!(played(&dir), [988, 1_319, 0]);
    assert!(beeper.start(2 * BEEP_LENGTH_NS, &mut log), "it ended");
    for _ in 0..2 {
        release.send(()).expect("a wait of the second beep");
    }
    assert!(beeper.finish().is_empty());
    assert!(log.is_empty(), "{log:?}");
    assert_eq!(played(&dir), [988, 1_319, 0, 988, 1_319, 0]);
}
