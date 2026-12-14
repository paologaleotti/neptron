//! The beep of the recovery hold: two short tones at a fixed level, as
//! samples for the sound card and as steps for a device that plays one
//! tone at a time, such as the PC speaker.
//!
//! `docs/spec/recovery-beep.md` is the specification. Everything here is
//! pure: the waits of the steps are a function the caller gives.

use std::path::PathBuf;

/// One tone of the beep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tone {
    /// The pitch, in millihertz.
    pub freq_mhz: u32,
    /// The length, in nanoseconds.
    pub length_ns: u64,
}

/// The tones of the beep, in order, with no gap: B5 then E6, the two
/// notes of a coin sound that players know as "done".
pub const BEEP_TONES: [Tone; 2] = [
    Tone {
        freq_mhz: 987_767,
        length_ns: 50_000_000,
    },
    Tone {
        freq_mhz: 1_318_510,
        length_ns: 70_000_000,
    },
];

/// The length of the whole beep, in nanoseconds.
pub const BEEP_LENGTH_NS: u64 = BEEP_TONES[0].length_ns + BEEP_TONES[1].length_ns;

/// The time a sound card needs after its queue is empty to play the last
/// of the beep, in nanoseconds: SDL's device buffer of two periods of
/// `DEVICE_PERIOD_FRAMES` is 46.4 ms at 44.1 kHz and 42.7 ms at 48 kHz.
/// `sdl.rs` checks it at build time for 44.1 kHz and up. A device under
/// 44.1 kHz can have a longer buffer: there the wait before the run ends
/// at its limit instead, and can cut the end of the beep.
pub const BEEP_DEVICE_TAIL_NS: u64 = 50_000_000;

/// The peak of the beep on the sound card, as a sample value: 4096 of
/// 32767, -18 dBFS. The volume setting does not scale it: the beep is a
/// safety signal, also at volume 0.
pub const BEEP_PEAK_SAMPLE: i16 = 4_096;

/// The steps of the beep on a tone device: one for each tone and the stop.
pub const TONE_STEPS: usize = BEEP_TONES.len() + 1;

/// One change of a tone device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToneStep {
    /// The time of the change after the start of the beep, in nanoseconds.
    pub at_ns: u64,
    /// The tone from then on, in hertz; 0 stops it.
    pub freq_hz: u32,
}

/// A device that plays one tone at a time, such as the PC speaker.
pub trait ToneDevice {
    /// The name of the device for the log, such as its path.
    fn label(&self) -> String;

    /// Plays `freq_hz` until the next call; 0 stops the tone. It must not
    /// block.
    ///
    /// # Errors
    ///
    /// A [`BeepError`] when the device does not take the tone.
    fn set_tone(&mut self, freq_hz: u32) -> Result<(), BeepError>;
}

/// An error of a tone device.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum BeepError {
    /// The device file did not open.
    #[error("cannot open the tone device {}: {source}", path.display())]
    Open {
        /// The device file.
        path: PathBuf,
        /// The error of the system.
        source: std::io::Error,
    },
    /// The device did not take a tone.
    #[error("cannot play {freq_hz} Hz on the tone device {}: {source}", path.display())]
    Write {
        /// The device file.
        path: PathBuf,
        /// The tone, in hertz; 0 is the stop.
        freq_hz: u32,
        /// The error of the system.
        source: std::io::Error,
    },
}

/// Lets one beep play at a time.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BeepGate {
    end_ns: Option<u64>,
}

impl BeepGate {
    /// A gate with no beep yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// True when a beep can start at `now_ns`: no beep plays. The new beep
    /// then plays until [`BEEP_LENGTH_NS`] after `now_ns`. False while a
    /// beep plays, and that beep is not changed.
    pub fn start(&mut self, now_ns: u64) -> bool {
        if self.end_ns.is_some_and(|end| now_ns < end) {
            return false;
        }
        self.end_ns = Some(now_ns.saturating_add(BEEP_LENGTH_NS));
        true
    }

    /// The end of the last beep that started, in nanoseconds of the clock.
    pub fn end_ns(&self) -> Option<u64> {
        self.end_ns
    }
}

/// The stereo frames of the beep at `rate_hz`.
pub fn beep_frames(rate_hz: u32) -> usize {
    let frames: u64 = BEEP_TONES.iter().map(|t| tone_frames(*t, rate_hz)).sum();
    usize::try_from(frames).unwrap_or(usize::MAX)
}

/// The beep as interleaved stereo samples at `rate_hz`: a square wave of
/// each tone at [`BEEP_PEAK_SAMPLE`], the same on both sides. It allocates
/// once; a beep is rare, not a steady frame.
pub fn beep_samples(rate_hz: u32) -> Vec<i16> {
    let mut out = Vec::with_capacity(beep_frames(rate_hz).saturating_mul(2));
    let per_second = u64::from(rate_hz) * MHZ_PER_HZ;
    for tone in BEEP_TONES {
        // The level turns at each half period: frame `n` is in half period
        // `n * 2f / rate`, counted from the start of the tone, so each
        // tone starts high and the mean pitch is exact.
        let half_periods = 2 * u64::from(tone.freq_mhz);
        for n in 0..tone_frames(tone, rate_hz) {
            let level = if (n * half_periods / per_second).is_multiple_of(2) {
                BEEP_PEAK_SAMPLE
            } else {
                -BEEP_PEAK_SAMPLE
            };
            out.extend([level, level]);
        }
    }
    out
}

/// The steps of the beep on a tone device: each tone at its start, in
/// whole hertz (the PC speaker takes hertz), then the stop at the end.
pub fn tone_steps() -> [ToneStep; TONE_STEPS] {
    let mut steps = [ToneStep {
        at_ns: 0,
        freq_hz: 0,
    }; TONE_STEPS];
    let mut at_ns = 0;
    for (step, tone) in steps.iter_mut().zip(BEEP_TONES) {
        *step = ToneStep {
            at_ns,
            freq_hz: round_hz(tone.freq_mhz),
        };
        at_ns += tone.length_ns;
    }
    if let Some(stop) = steps.last_mut() {
        *stop = ToneStep { at_ns, freq_hz: 0 };
    }
    steps
}

/// Plays [`tone_steps`] on every device of `devices`. `pause` waits the
/// time between two steps, in nanoseconds; a test gives one that does not
/// wait. A device that fails at a step, the stop included, gets one more
/// try to stop its tone and leaves the beep; the others go on. Returns one log line for each
/// failure.
pub fn play_tones<D: ToneDevice>(devices: &mut [D], mut pause: impl FnMut(u64)) -> Vec<String> {
    let mut failed = vec![false; devices.len()];
    let mut log = Vec::new();
    let mut at_ns = 0;
    for step in tone_steps() {
        let wait_ns = step.at_ns.saturating_sub(at_ns);
        if wait_ns > 0 {
            pause(wait_ns);
        }
        at_ns = step.at_ns;
        for (device, gone) in devices.iter_mut().zip(failed.iter_mut()) {
            if *gone {
                continue;
            }
            if let Err(e) = device.set_tone(step.freq_hz) {
                *gone = true;
                log.push(format!("the beep stops on {}: {e}", device.label()));
                // `pcspkr` plays until it gets 0, so a tone must not go on
                // after the beep: one more stop, also after a failed stop.
                // A device that fails again has no other way to stop, so
                // its error adds nothing.
                let _ = device.set_tone(0);
            }
        }
    }
    log
}

/// Tone devices that stop their tone when dropped, unless the beep ended
/// ([`Self::disarm`]). A tone device such as `pcspkr` plays until it gets
/// 0, and closing its file does not stop it, so a beep thread that leaves
/// early (a panic that unwinds) must not leave a tone on.
#[derive(Debug)]
pub struct ToneGuard<D: ToneDevice> {
    devices: Vec<D>,
    armed: bool,
}

impl<D: ToneDevice> ToneGuard<D> {
    /// A guard on `devices`, armed.
    pub fn new(devices: Vec<D>) -> Self {
        Self {
            devices,
            armed: true,
        }
    }

    /// The devices, for [`play_tones`].
    pub fn devices_mut(&mut self) -> &mut [D] {
        &mut self.devices
    }

    /// The beep ended with its stop step: the drop writes nothing more.
    pub fn disarm(&mut self) {
        self.armed = false;
    }
}

impl<D: ToneDevice> Drop for ToneGuard<D> {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        for device in &mut self.devices {
            // A drop has no caller to report to, and a device that refuses
            // the stop has no other way to stop.
            let _ = device.set_tone(0);
        }
    }
}

/// Millihertz in one hertz.
const MHZ_PER_HZ: u64 = 1_000;
/// Nanoseconds in one second.
const NS_PER_S: u64 = 1_000_000_000;

/// The stereo frames of `tone` at `rate_hz`, rounded down.
fn tone_frames(tone: Tone, rate_hz: u32) -> u64 {
    u64::from(rate_hz) * tone.length_ns / NS_PER_S
}

/// `freq_mhz` in whole hertz, rounded to the nearest.
fn round_hz(freq_mhz: u32) -> u32 {
    let hz = (u64::from(freq_mhz) + MHZ_PER_HZ / 2) / MHZ_PER_HZ;
    u32::try_from(hz).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests;
