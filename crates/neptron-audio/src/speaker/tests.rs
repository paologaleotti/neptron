use std::path::{Path, PathBuf};

use super::*;
use crate::{play_tones, tone_steps};

/// A new empty folder for one test.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "neptron-audio-speaker-{}-{name}",
        std::process::id()
    ));
    // A leftover of an earlier run with the same process id; absence is fine.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the folder");
    dir
}

/// Adds the input device `event` with the sound capabilities `snd` to the
/// sysfs under `root`, and its event device as a plain file when `node`.
fn input_device(root: &Path, event: &str, snd: Option<&str>, node: bool) {
    let caps = root
        .join("sys/class/input")
        .join(event)
        .join("device/capabilities");
    std::fs::create_dir_all(&caps).expect("sysfs");
    if let Some(snd) = snd {
        std::fs::write(caps.join("snd"), snd).expect("snd");
    }
    if node {
        std::fs::create_dir_all(root.join("dev/input")).expect("dev");
        std::fs::write(root.join("dev/input").join(event), b"").expect("node");
    }
}

/// The events in a file that stands for an event device: (type, code,
/// value) of each.
fn events(path: &Path) -> Vec<(u16, u16, i32)> {
    let bytes = std::fs::read(path).expect("the events");
    assert_eq!(bytes.len() % INPUT_EVENT_BYTES, 0, "whole events");
    let at = 2 * size_of::<usize>();
    bytes
        .chunks_exact(INPUT_EVENT_BYTES)
        .map(|e| {
            assert!(e[..at].iter().all(|b| *b == 0), "no time");
            (
                u16::from_ne_bytes([e[at], e[at + 1]]),
                u16::from_ne_bytes([e[at + 2], e[at + 3]]),
                i32::from_ne_bytes([e[at + 4], e[at + 5], e[at + 6], e[at + 7]]),
            )
        })
        .collect()
}

/// The `snd` text of the kernel: the PC speaker has `SND_BELL` and
/// `SND_TONE` (6); a keyboard with a click has `SND_CLICK` only (1); a
/// device with a bell only has `SND_BELL` (2).
#[test]
fn the_tone_bit_of_the_capabilities() {
    assert!(has_tone("6\n"));
    assert!(has_tone("4"), "a tone only");
    assert!(!has_tone("2\n"), "a bell only");
    assert!(!has_tone("1\n"), "a click only");
    assert!(!has_tone("0\n"));
    assert!(!has_tone(""));
    assert!(!has_tone("zz"));
    assert!(has_tone("1 0 6\n"), "the last word holds bit 0");
    assert!(!has_tone("6 0\n"), "bit 1 of a higher word is another bit");
    assert!(has_tone("C\n"), "upper case: bits 2 and 3");
    assert!(!has_tone("B\n"), "upper case: bits 0, 1 and 3");
}

#[test]
fn an_event_is_a_sound_tone_with_its_value_and_no_time() {
    assert_eq!(INPUT_EVENT_BYTES, 2 * size_of::<usize>() + 8);
    let dir = folder("event");
    let path = dir.join("event0");
    std::fs::write(&path, b"").expect("the file");
    let mut speaker = PcSpeaker::open(&path).expect("open");
    assert_eq!(speaker.path(), path);
    speaker.set_tone(988).expect("tone");
    speaker.set_tone(0).expect("stop");
    speaker.set_tone(u32::MAX).expect("a tone out of range");
    assert_eq!(
        events(&path),
        [
            (EV_SND, SND_TONE, 988),
            (EV_SND, SND_TONE, 0),
            (EV_SND, SND_TONE, i32::MAX),
        ]
    );
}

/// Only the event devices whose input device plays a tone, in name
/// order; a keyboard, a pad with no sound capabilities and an `input`
/// folder are left out.
#[test]
fn the_search_takes_every_device_that_plays_a_tone() {
    let dir = folder("search");
    input_device(&dir, "event3", Some("6\n"), true);
    input_device(&dir, "event1", Some("1\n"), true);
    input_device(&dir, "event2", None, true);
    input_device(&dir, "event0", Some("4\n"), true);
    input_device(&dir, "input5", Some("6\n"), false);
    let dev = dir.join("dev");
    assert_eq!(
        tone_devices(&dir.join("sys"), &dev),
        [dev.join("input/event0"), dev.join("input/event3")]
    );
    assert!(tone_devices(&dir.join("no-sys"), &dev).is_empty());
}

/// The whole beep reaches the device, and a machine with no tone device
/// or with a node that does not open gives one log line each.
#[test]
fn the_beep_reaches_the_speaker_and_a_missing_one_is_logged() {
    let dir = folder("beep");
    let (none, log) = open_tone_devices(&dir.join("sys"), &dir.join("dev"));
    assert!(none.is_empty());
    assert_eq!(log, ["the beep has no tone device (no PC speaker)"]);

    input_device(&dir, "event4", Some("6\n"), true);
    input_device(&dir, "event9", Some("6\n"), false);
    let (mut speakers, log) = open_tone_devices(&dir.join("sys"), &dir.join("dev"));
    assert_eq!(speakers.len(), 1);
    assert_eq!(log.len(), 1, "{log:?}");
    assert!(
        log[0].starts_with("the beep skips a tone device: cannot open the tone device"),
        "{log:?}"
    );
    assert!(log[0].contains("event9"), "{log:?}");
    assert!(play_tones(&mut speakers, |_| {}).is_empty());
    let played: Vec<i32> = tone_steps()
        .iter()
        .map(|s| i32::try_from(s.freq_hz).expect("hertz"))
        .collect();
    assert_eq!(
        events(&dir.join("dev/input/event4")),
        played
            .iter()
            .map(|v| (EV_SND, SND_TONE, *v))
            .collect::<Vec<_>>()
    );
}

/// A device that refuses the write gives an error with its path and
/// the tone: a read-only file stands for it.
#[test]
fn a_write_that_fails_names_the_device() {
    let dir = folder("refused");
    let path = dir.join("event0");
    std::fs::write(&path, b"").expect("the file");
    let mut speaker = PcSpeaker::open(&path).expect("open");
    // A second handle opened for reading only, so the write fails.
    speaker.file = File::open(&path).expect("read only");
    let error = speaker.set_tone(988).expect_err("refused").to_string();
    assert!(
        error.starts_with("cannot play 988 Hz on the tone device"),
        "{error}"
    );
    assert!(error.contains("event0"), "{error}");
}

/// The start of the frontend stops every tone device once: a device that
/// takes it gets one stop event, a node that does not open gives a line,
/// and a machine with no tone device gives nothing.
#[test]
fn the_start_silences_every_tone_device() {
    let dir = folder("silence");
    assert!(silence_tone_devices(&dir.join("sys"), &dir.join("dev")).is_empty());
    input_device(&dir, "event2", Some("6\n"), true);
    input_device(&dir, "event7", Some("6\n"), false);
    input_device(&dir, "event3", Some("1\n"), true);
    let log = silence_tone_devices(&dir.join("sys"), &dir.join("dev"));
    assert_eq!(log.len(), 1, "{log:?}");
    assert!(
        log[0].starts_with("a tone device may still sound: cannot open"),
        "{log:?}"
    );
    assert!(log[0].contains("event7"), "{log:?}");
    assert_eq!(
        events(&dir.join("dev/input/event2")),
        [(EV_SND, SND_TONE, 0)]
    );
    assert!(
        events(&dir.join("dev/input/event3")).is_empty(),
        "not a tone device"
    );
}
