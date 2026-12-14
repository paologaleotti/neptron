//! The beep of the recovery hold at power-on, on the sound card and on
//! the tone devices (the PC speaker). `docs/spec/recovery-beep.md` is the
//! specification.
//!
//! The beep never holds the recovery back: the writes go on while it
//! plays, and a device that is absent or fails gives a log line only. The
//! tone devices play on a beep thread, because their steps need waits and
//! the frame thread does no file I/O. The owner of the thread joins it.
//! The beep is at most [`BEEP_LENGTH_NS`] long, and the open and the
//! write of an event device do not block in the kernel, so a join waits
//! about the rest of the beep. That last part is an assumption: no
//! `O_NONBLOCK` makes it sure.
//!
//! A tone device plays until it gets 0. The beep thread holds its devices
//! in a [`ToneGuard`], whose drop stops them if the thread leaves early,
//! and the start of the frontend stops every tone device once
//! (`neptron_audio::silence_tone_devices`) after an abort or a kill.

use std::path::PathBuf;
use std::sync::Arc;
use std::thread::JoinHandle;

use neptron_audio::{
    BEEP_DEVICE_TAIL_NS, BEEP_LENGTH_NS, BeepGate, ToneGuard, beep_samples, open_tone_devices,
    play_tones,
};
use neptron_backend::AudioSink;

/// The time a sound card that opened can take before it plays its first
/// frame, in nanoseconds.
pub const CARD_START_SLACK_NS: u64 = 300_000_000;

/// The longest wait of [`EarlyBeep::finish`], from the start of the beep,
/// in nanoseconds.
pub const EARLY_BEEP_LIMIT_NS: u64 = BEEP_LENGTH_NS + CARD_START_SLACK_NS;

/// The time between two looks of [`EarlyBeep::finish`] at the queue of
/// the sound card, in nanoseconds.
pub const EARLY_BEEP_STEP_NS: u64 = 10_000_000;

/// Where the beep thread finds the tone devices, and how it waits.
#[derive(Clone)]
pub struct ToneSource {
    /// The sysfs root, where the input devices are listed.
    pub sysfs: PathBuf,
    /// The root of the device files: `/dev` on the machine.
    pub dev: PathBuf,
    /// Waits a time in nanoseconds on the beep thread. A test gives one
    /// that does not wait.
    pub pause: Arc<dyn Fn(u64) + Send + Sync>,
}

/// Why the beep thread did not start.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum BeepThreadError {
    /// The system refused the new thread.
    #[error("the beep thread did not start: {0}")]
    Spawn(#[source] std::io::Error),
}

/// The thread that plays one beep on the tone devices. [`Self::finish`] or
/// the drop joins it. A tone device that does not block makes the join
/// wait about the rest of the beep.
#[derive(Debug)]
pub struct ToneThread {
    handle: Option<JoinHandle<Vec<String>>>,
}

impl ToneThread {
    /// Starts the beep on the tone devices of `source`. The new thread
    /// finds and opens them, so the caller does no file I/O.
    ///
    /// # Errors
    ///
    /// [`BeepThreadError::Spawn`] when the thread did not start.
    pub fn start(source: &ToneSource) -> Result<Self, BeepThreadError> {
        let source = source.clone();
        let handle = std::thread::Builder::new()
            .name("neptron-beep".to_owned())
            .spawn(move || {
                let (devices, mut log) = open_tone_devices(&source.sysfs, &source.dev);
                let mut guard = ToneGuard::new(devices);
                log.extend(play_tones(guard.devices_mut(), |ns| (source.pause)(ns)));
                // `play_tones` ended with its stop step on every device.
                guard.disarm();
                log
            })
            .map_err(BeepThreadError::Spawn)?;
        Ok(Self {
            handle: Some(handle),
        })
    }

    /// True when the beep on the tone devices has ended.
    pub fn is_finished(&self) -> bool {
        self.handle.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// Joins the thread, and gives its log lines.
    pub fn finish(mut self) -> Vec<String> {
        match self.handle.take().map(JoinHandle::join) {
            Some(Ok(log)) => log,
            Some(Err(_)) => vec!["the beep thread panicked".to_owned()],
            None => Vec::new(),
        }
    }
}

impl Drop for ToneThread {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            // Drop has no caller to report to; `finish` reports.
            let _ = handle.join();
        }
    }
}

/// Writes the beep to the sound card `sink` at its fixed level, in one
/// write: the beep is shorter than the queue of the sink. Gives a log line
/// when the sink takes less than the whole beep.
pub fn card_beep(sink: &mut impl AudioSink) -> Option<String> {
    let samples = beep_samples(sink.rate_hz());
    let frames = samples.len() / 2;
    let taken = sink.write(&samples);
    (taken < frames)
        .then(|| format!("the sound card took {taken} of the {frames} frames of the beep"))
}

/// The beep of a run: one at a time. The run writes the samples to its
/// own sink; this starts the tone thread and keeps it.
pub struct Beeper {
    gate: BeepGate,
    tones: Option<ToneSource>,
    thread: Option<ToneThread>,
}

impl Beeper {
    /// A beeper on the tone devices of `tones`; `None` plays on the sound
    /// card only.
    pub fn new(tones: Option<ToneSource>) -> Self {
        Self {
            gate: BeepGate::new(),
            tones,
            thread: None,
        }
    }

    /// Decides a beep at `now_ns`: true when no beep plays, and then the
    /// tone thread starts. False while a beep plays: no second beep. The
    /// log lines of the beep before and of a thread that did not start go
    /// to `log`.
    pub fn start(&mut self, now_ns: u64, log: &mut Vec<String>) -> bool {
        if self.thread.as_ref().is_some_and(|t| !t.is_finished()) || !self.gate.start(now_ns) {
            return false;
        }
        if let Some(before) = self.thread.take() {
            log.extend(before.finish());
        }
        if let Some(source) = &self.tones {
            match ToneThread::start(source) {
                Ok(thread) => self.thread = Some(thread),
                Err(e) => log.push(e.to_string()),
            }
        }
        true
    }

    /// Joins the tone thread, and gives its log lines. For the end of a
    /// run, off the frame loop.
    pub fn finish(mut self) -> Vec<String> {
        self.thread
            .take()
            .map(ToneThread::finish)
            .unwrap_or_default()
    }
}

/// The beep of a hold that fires before the run opens its sound: the
/// sound card opened for the beep alone, and the tone thread.
/// [`Self::finish`] waits for its end and closes the card, before the run
/// opens it again.
pub struct EarlyBeep<S: AudioSink> {
    card: Option<S>,
    thread: Option<ToneThread>,
    start_ns: u64,
}

impl<S: AudioSink> EarlyBeep<S> {
    /// Starts the beep at `now_ns` on `card`, the sink opened for it
    /// (`None`: no sound card opened), and on the tone devices of `tones`.
    /// Each problem goes to `log`.
    pub fn start(
        mut card: Option<S>,
        tones: Option<&ToneSource>,
        now_ns: u64,
        log: &mut Vec<String>,
    ) -> Self {
        match &mut card {
            Some(sink) => log.extend(card_beep(sink)),
            None => log.push("the beep has no sound card".to_owned()),
        }
        let thread = tones.and_then(|source| {
            ToneThread::start(source)
                .inspect_err(|e| log.push(e.to_string()))
                .ok()
        });
        Self {
            card,
            thread,
            start_ns: now_ns,
        }
    }

    /// Waits for the end of the beep, with `now` for the clock and `pause`
    /// between two looks: until the queue of the sound card is empty and
    /// the device had the time to play it, and at most
    /// [`EARLY_BEEP_LIMIT_NS`] after the start. Then closes the sound card,
    /// joins the tone thread and gives its log lines.
    pub fn finish(
        mut self,
        mut now: impl FnMut() -> u64,
        mut pause: impl FnMut(u64),
    ) -> Vec<String> {
        if let Some(card) = &self.card {
            let played_ns = self
                .start_ns
                .saturating_add(BEEP_LENGTH_NS + BEEP_DEVICE_TAIL_NS);
            let limit_ns = self.start_ns.saturating_add(EARLY_BEEP_LIMIT_NS);
            loop {
                let now_ns = now();
                if now_ns >= limit_ns || (now_ns >= played_ns && card.queued_frames() == 0) {
                    break;
                }
                pause(EARLY_BEEP_STEP_NS.min(limit_ns - now_ns));
            }
        }
        self.card = None;
        self.thread
            .take()
            .map(ToneThread::finish)
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests;
