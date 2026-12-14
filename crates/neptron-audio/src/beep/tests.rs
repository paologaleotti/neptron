use super::*;

/// A tone device that keeps each tone with the time of the steps so far,
/// and fails at the tone `fail_at` when one is given.
struct Recorder {
    name: &'static str,
    now_ns: std::rc::Rc<std::cell::Cell<u64>>,
    tones: Vec<(u64, u32)>,
    fail_at: Option<u32>,
}

impl Recorder {
    fn new(name: &'static str, now_ns: &std::rc::Rc<std::cell::Cell<u64>>) -> Self {
        Self {
            name,
            now_ns: now_ns.clone(),
            tones: Vec::new(),
            fail_at: None,
        }
    }
}

impl ToneDevice for Recorder {
    fn label(&self) -> String {
        self.name.to_owned()
    }

    fn set_tone(&mut self, freq_hz: u32) -> Result<(), BeepError> {
        self.tones.push((self.now_ns.get(), freq_hz));
        if self.fail_at == Some(freq_hz) {
            return Err(BeepError::Write {
                path: PathBuf::from(self.name),
                freq_hz,
                source: std::io::Error::other("the device is gone"),
            });
        }
        Ok(())
    }
}

/// The level changes in `frames` of interleaved samples.
fn turns(samples: &[i16]) -> usize {
    samples
        .chunks_exact(2)
        .zip(samples.chunks_exact(2).skip(1))
        .filter(|(a, b)| a[0] != b[0])
        .count()
}

#[test]
fn the_beep_is_two_short_tones_b5_then_e6() {
    assert_eq!(BEEP_TONES.len(), 2);
    assert!(
        BEEP_TONES[0].freq_mhz < BEEP_TONES[1].freq_mhz,
        "it goes up"
    );
    assert_eq!(BEEP_TONES[0].freq_mhz / 1_000, 987);
    assert_eq!(BEEP_TONES[1].freq_mhz / 1_000, 1_318);
    assert_eq!(BEEP_LENGTH_NS, 120_000_000);
    assert_eq!(
        tone_steps(),
        [
            ToneStep {
                at_ns: 0,
                freq_hz: 988,
            },
            ToneStep {
                at_ns: 50_000_000,
                freq_hz: 1_319,
            },
            ToneStep {
                at_ns: 120_000_000,
                freq_hz: 0,
            },
        ]
    );
}

#[test]
fn the_samples_have_the_length_of_the_beep_at_each_rate() {
    for (rate_hz, frames) in [(48_000, 2_400 + 3_360), (44_100, 2_205 + 3_087)] {
        assert_eq!(beep_frames(rate_hz), frames, "{rate_hz} Hz");
        assert_eq!(beep_samples(rate_hz).len(), frames * 2, "{rate_hz} Hz");
    }
    assert!(
        beep_samples(0).is_empty(),
        "no rate, no samples and no panic"
    );
}

/// The level is fixed: every sample is at the peak, up or down, and both
/// sides are the same.
#[test]
fn the_samples_stay_at_the_fixed_level() {
    let samples = beep_samples(48_000);
    assert!(
        samples
            .iter()
            .all(|s| s.unsigned_abs() == BEEP_PEAK_SAMPLE.unsigned_abs())
    );
    assert!(samples.chunks_exact(2).all(|f| f[0] == f[1]));
    assert_eq!(samples[0], BEEP_PEAK_SAMPLE, "each tone starts high");
    assert_eq!(
        samples[2_400 * 2],
        BEEP_PEAK_SAMPLE,
        "each tone starts high"
    );
}

/// A square wave of `f` Hz turns `2 f` times a second: 50 ms of 988 Hz
/// turn about 99 times, 70 ms of 1319 Hz about 185 times.
#[test]
fn each_tone_has_its_pitch() {
    let samples = beep_samples(48_000);
    let (first, second) = samples.split_at(2_400 * 2);
    assert!((97..=99).contains(&turns(first)), "{}", turns(first));
    assert!((183..=185).contains(&turns(second)), "{}", turns(second));
}

#[test]
fn every_device_gets_the_steps_at_their_times() {
    let now = std::rc::Rc::new(std::cell::Cell::new(0));
    let mut devices = [Recorder::new("speaker", &now), Recorder::new("codec", &now)];
    let mut waits = Vec::new();
    let log = play_tones(&mut devices, |ns| {
        waits.push(ns);
        now.set(now.get() + ns);
    });
    assert!(log.is_empty(), "{log:?}");
    assert_eq!(waits, [50_000_000, 70_000_000]);
    for device in &devices {
        assert_eq!(
            device.tones,
            [(0, 988), (50_000_000, 1_319), (120_000_000, 0)],
            "{}",
            device.name
        );
    }
}

/// A device that fails leaves the beep with one try to stop its tone,
/// and the other device plays the whole beep.
#[test]
fn a_failing_device_is_logged_and_the_others_go_on() {
    let now = std::rc::Rc::new(std::cell::Cell::new(0));
    let mut broken = Recorder::new("broken", &now);
    broken.fail_at = Some(1_319);
    let mut devices = [broken, Recorder::new("speaker", &now)];
    let log = play_tones(&mut devices, |ns| now.set(now.get() + ns));
    assert_eq!(log.len(), 1, "{log:?}");
    assert!(
        log[0].starts_with("the beep stops on broken: cannot play 1319 Hz"),
        "{log:?}"
    );
    assert_eq!(
        devices[0].tones,
        [(0, 988), (50_000_000, 1_319), (50_000_000, 0)],
        "the stop comes at once"
    );
    assert_eq!(
        devices[1].tones,
        [(0, 988), (50_000_000, 1_319), (120_000_000, 0)]
    );
}

#[test]
fn no_device_plays_nothing_and_logs_nothing() {
    let mut devices: [Recorder; 0] = [];
    let mut waited = 0;
    assert!(play_tones(&mut devices, |ns| waited += ns).is_empty());
    assert_eq!(waited, BEEP_LENGTH_NS, "the plan keeps its time");
}

#[test]
fn no_second_beep_while_one_plays() {
    let mut gate = BeepGate::new();
    assert_eq!(gate.end_ns(), None);
    assert!(gate.start(1_000));
    assert_eq!(gate.end_ns(), Some(1_000 + BEEP_LENGTH_NS));
    assert!(!gate.start(1_000 + BEEP_LENGTH_NS - 1), "it still plays");
    assert_eq!(gate.end_ns(), Some(1_000 + BEEP_LENGTH_NS), "unchanged");
    assert!(gate.start(1_000 + BEEP_LENGTH_NS), "it ended");
    assert!(gate.start(u64::MAX - 1), "the end saturates");
    assert_eq!(gate.end_ns(), Some(u64::MAX));
}

/// A device that fails at the stop step gets a second stop at once, and
/// the log names it once.
#[test]
fn a_failed_stop_is_tried_once_more() {
    let now = std::rc::Rc::new(std::cell::Cell::new(0));
    let mut broken = Recorder::new("broken", &now);
    broken.fail_at = Some(0);
    let mut devices = [broken];
    let log = play_tones(&mut devices, |ns| now.set(now.get() + ns));
    assert_eq!(log.len(), 1, "{log:?}");
    assert!(
        log[0].starts_with("the beep stops on broken: cannot play 0 Hz"),
        "{log:?}"
    );
    assert_eq!(
        devices[0].tones,
        [
            (0, 988),
            (50_000_000, 1_319),
            (120_000_000, 0),
            (120_000_000, 0)
        ]
    );
}

/// A tone device whose tones a test reads after the device is gone.
struct Shared(std::rc::Rc<std::cell::RefCell<Vec<u32>>>);

impl ToneDevice for Shared {
    fn label(&self) -> String {
        "shared".to_owned()
    }

    fn set_tone(&mut self, freq_hz: u32) -> Result<(), BeepError> {
        self.0.borrow_mut().push(freq_hz);
        Ok(())
    }
}

/// Plays the first tone, then leaves early when `leave`, as a beep thread
/// that stops before its stop step.
fn first_tone(mut guard: ToneGuard<Shared>, leave: bool) -> Option<()> {
    for device in guard.devices_mut() {
        device.set_tone(988).ok()?;
    }
    if leave {
        return None;
    }
    guard.disarm();
    Some(())
}

#[test]
fn the_guard_stops_the_tone_on_an_early_return() {
    let tones = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    assert_eq!(
        first_tone(ToneGuard::new(vec![Shared(tones.clone())]), true),
        None
    );
    assert_eq!(*tones.borrow(), [988, 0], "the drop stops the tone");
}

#[test]
fn a_disarmed_guard_writes_nothing_more() {
    let tones = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let mut guard = ToneGuard::new(vec![Shared(tones.clone())]);
    assert!(play_tones(guard.devices_mut(), |_| {}).is_empty());
    guard.disarm();
    drop(guard);
    assert_eq!(*tones.borrow(), [988, 1_319, 0], "one stop only");
}
