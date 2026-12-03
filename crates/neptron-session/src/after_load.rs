//! The start after a load (`docs/spec/save-states.md`, section 6.7): the
//! first frames of the core after a load are not shown, and its sound is
//! silent for some frames and then ramps up. Pure: the session feeds it
//! the samples of each core frame.

/// Core frames after a load whose picture is not shown, the first of
/// them at the load.
pub const AFTER_LOAD_HIDDEN_FRAMES: u32 = 1;
/// Core frames after a load whose sound is silent.
pub const AFTER_LOAD_SILENT_FRAMES: u32 = 6;
/// The time of the linear ramp to full level after the silent frames, in
/// nanoseconds of core samples.
pub const AFTER_LOAD_RAMP_NS: u64 = 20_000_000;
/// The samples (two for each stereo frame) that the rule shapes in one
/// piece, in the buffer that the session makes at launch.
pub const AFTER_LOAD_CHUNK_SAMPLES: usize = 2048;

/// The state of the rule after the last load.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct AfterLoad {
    hidden_frames: u32,
    silent_frames: u32,
    /// Stereo frames of the ramp done, and in all.
    ramp_done: u64,
    ramp_total: u64,
}

impl AfterLoad {
    /// Starts the rule: a load took place. A load during the rule starts
    /// it again.
    pub(crate) fn start(&mut self, sample_rate_mhz: u64) {
        let total = sample_rate_mhz.saturating_mul(AFTER_LOAD_RAMP_NS) / 1_000_000_000_000;
        *self = Self {
            hidden_frames: AFTER_LOAD_HIDDEN_FRAMES,
            silent_frames: AFTER_LOAD_SILENT_FRAMES,
            ramp_done: 0,
            ramp_total: total.max(1),
        };
    }

    /// True for each of the first [`AFTER_LOAD_HIDDEN_FRAMES`] core frames
    /// after a load: its picture is not shown.
    pub(crate) fn take_hide_picture(&mut self) -> bool {
        let hide = self.hidden_frames > 0;
        self.hidden_frames = self.hidden_frames.saturating_sub(1);
        hide
    }

    /// True while the rule changes the sound.
    pub(crate) fn shapes_sound(&self) -> bool {
        self.silent_frames > 0 || self.ramp_done < self.ramp_total
    }

    /// The sound of one core frame: `input` shaped by the rule, in pieces
    /// of at most `buffer.len()` samples, each given to `push`. Every
    /// sample goes out, so the queue of the audio sees no gap.
    pub(crate) fn shape(
        &mut self,
        input: &[i16],
        buffer: &mut [i16],
        mut push: impl FnMut(&[i16]),
    ) {
        let silent = self.silent_frames > 0;
        self.silent_frames = self.silent_frames.saturating_sub(1);
        // A buffer of an odd length would split a stereo frame.
        let room = buffer.len() & !1;
        if room == 0 {
            return;
        }
        for piece in input.chunks(room) {
            let out = &mut buffer[..piece.len()];
            if silent {
                out.fill(0);
            } else {
                for (to, from) in out.chunks_exact_mut(2).zip(piece.chunks_exact(2)) {
                    let gain = self.gain_q15();
                    to[0] = scale(from[0], gain);
                    to[1] = scale(from[1], gain);
                    self.ramp_done = self.ramp_done.saturating_add(1);
                }
            }
            push(out);
        }
    }

    /// The gain of the next stereo frame of the ramp, Q15: `i * 32768 /
    /// n`, then full level.
    fn gain_q15(&self) -> i64 {
        if self.ramp_done >= self.ramp_total {
            return 1 << 15;
        }
        i64::try_from(self.ramp_done * (1 << 15) / self.ramp_total).unwrap_or(1 << 15)
    }
}

fn scale(sample: i16, gain_q15: i64) -> i16 {
    // The gain is at most 1.0, so the product fits an i16.
    i16::try_from((i64::from(sample) * gain_q15) >> 15).unwrap_or(sample)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 48 kHz: the ramp is 960 stereo frames, 20 ms.
    const RATE_MHZ: u64 = 48_000_000;

    fn frame(n: usize, value: i16) -> Vec<i16> {
        vec![value; n * 2]
    }

    fn run(rule: &mut AfterLoad, input: &[i16], room: usize) -> Vec<i16> {
        let mut buffer = vec![0; room];
        let mut out = Vec::new();
        rule.shape(input, &mut buffer, |p| out.extend_from_slice(p));
        out
    }

    #[test]
    fn the_sound_is_silent_then_ramps_sample_for_sample() {
        let mut rule = AfterLoad::default();
        rule.start(RATE_MHZ);
        assert_eq!(rule.ramp_total, 960);
        let input = frame(800, 10_000);
        for _ in 0..AFTER_LOAD_SILENT_FRAMES {
            let out = run(&mut rule, &input, AFTER_LOAD_CHUNK_SAMPLES);
            assert_eq!(out.len(), input.len(), "every sample goes out");
            assert!(out.iter().all(|&s| s == 0));
        }
        let first = run(&mut rule, &input, AFTER_LOAD_CHUNK_SAMPLES);
        let second = run(&mut rule, &input, AFTER_LOAD_CHUNK_SAMPLES);
        let ramp: Vec<i16> = first.iter().chain(&second).copied().collect();
        for (i, pair) in ramp.chunks_exact(2).enumerate() {
            let want = if i < 960 {
                i16::try_from((10_000 * (i as i64 * 32768 / 960)) >> 15).unwrap()
            } else {
                10_000
            };
            assert_eq!(pair, [want, want], "stereo frame {i}");
        }
        assert!(!rule.shapes_sound());
        assert_eq!(run(&mut rule, &input, 64), input, "full level after");
    }

    #[test]
    fn negative_samples_ramp_to_their_value() {
        let mut rule = AfterLoad::default();
        rule.start(RATE_MHZ);
        rule.silent_frames = 0;
        let out = run(&mut rule, &frame(960, -32768), AFTER_LOAD_CHUNK_SAMPLES);
        assert_eq!(out[0], 0);
        assert_eq!(out[2 * 480], -16384);
        assert_eq!(*out.last().unwrap(), -32733);
        assert!(!rule.shapes_sound());
    }

    #[test]
    fn the_picture_is_hidden_once_and_a_new_load_starts_again() {
        let mut rule = AfterLoad::default();
        assert!(!rule.take_hide_picture());
        assert!(!rule.shapes_sound());
        rule.start(RATE_MHZ);
        for _ in 0..AFTER_LOAD_HIDDEN_FRAMES {
            assert!(rule.take_hide_picture());
        }
        assert!(!rule.take_hide_picture());
        let input = frame(100, 5);
        run(&mut rule, &input, 128);
        run(&mut rule, &input, 128);
        assert_eq!(rule.silent_frames, AFTER_LOAD_SILENT_FRAMES - 2);
        rule.start(RATE_MHZ);
        assert!(rule.take_hide_picture());
        assert_eq!(rule.silent_frames, AFTER_LOAD_SILENT_FRAMES);
    }

    #[test]
    fn pieces_of_the_buffer_give_the_same_samples() {
        let input: Vec<i16> = (0..1600).map(|i| (i * 7 % 2000) as i16 - 1000).collect();
        let mut a = AfterLoad::default();
        a.start(RATE_MHZ);
        a.silent_frames = 0;
        let mut b = a;
        assert_eq!(run(&mut a, &input, 2048), run(&mut b, &input, 6));
    }
}
