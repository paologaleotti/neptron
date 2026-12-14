//! What the control protocol reads from and asks of a run.

use neptron_backend::{AudioSink, Clock, Display, InputSource};
use neptron_input::PadRoster;
use neptron_ipc::{GpuStats, Stats};
use neptron_session::{FrameTimesReport, Spread};
use neptron_settings::{DISPLAY_INTERLACE, DISPLAY_ORIENTATION, DISPLAY_OUTPUT, Level};
use neptron_types::{Control, InputEvent};

use super::{Shell, Stage};
use crate::control::value_of_json;
use crate::pages::{self, Gate};
use crate::relaunch::GameRef;

impl<D: Display, S: AudioSink, I: InputSource + PadRoster, C: Clock + Clone> Shell<D, S, I, C> {
    /// Asks the video engine of the stage on show to read the picture of
    /// its next present. False when the run has no engine: it has ended.
    #[cfg(feature = "control")]
    pub fn ask_output_read(&mut self) -> bool {
        self.with_engine(|_, engine| engine.ask_read()).is_some()
    }

    /// The read that [`Shell::ask_output_read`] asked for, once its
    /// present has run.
    #[cfg(feature = "control")]
    pub fn take_output_read(
        &mut self,
    ) -> Option<Result<neptron_backend::OutputPicture, neptron_backend::ReadError>> {
        self.with_engine(|_, engine| engine.take_read()).flatten()
    }

    /// The game of the run and its core id.
    pub fn game_reference(&self) -> Option<(&GameRef, &str)> {
        match &self.stage {
            Stage::Game(game) => Some((&game.reference, game.core.as_str())),
            _ => None,
        }
    }

    /// The schema key of the settings row with this label.
    pub fn setting_key_of(&self, label: &str) -> Option<&'static str> {
        self.config
            .schema()
            .entries()
            .iter()
            .find(|e| e.label == label)
            .map(|e| e.key)
    }

    /// The counters of the run for `stats`.
    pub fn stats_now(&self) -> Stats {
        let mut stats = Stats {
            frames_presented: 0,
            frames_dropped: 0,
            frames_repeated: 0,
            audio_underruns: 0,
            audio_queued_frames: 0,
            input_to_frame_ns: 0,
            fields_missed: Some(0),
            late_frames: Some(0),
            late_flips: Some(0),
            gpu: None,
        };
        if let Stage::Game(game) = &self.stage {
            let counters = game.session.counters();
            stats.frames_presented = counters.flips;
            stats.frames_repeated = counters.repeated_pictures;
            stats.frames_dropped = counters.flipless_frames;
            stats.fields_missed = Some(counters.missed_fields);
            stats.input_to_frame_ns = counters.input_to_flip_ns;
            stats.late_frames = Some(counters.late_frames);
            stats.late_flips = Some(counters.late_flips);
            stats.gpu = gpu_stats(&game.session.frame_times());
            if let Some(sink) = game.session.audio_sink() {
                stats.audio_queued_frames = sink.queued_frames() as u64;
            }
            if let Some(audio) = game.session.audio_stats() {
                stats.audio_underruns = audio.underruns;
            }
        }
        stats
    }

    /// The last `lines` lines of the log, the oldest first.
    pub fn log_lines(&self, lines: usize) -> Vec<String> {
        let skip = self.log.len().saturating_sub(lines);
        self.log.iter().skip(skip).cloned().collect()
    }

    /// Queues input events of the protocol: each `(frame, port, control,
    /// value)` reaches the input at the next frame plus its frame. Port N
    /// is device N, a direct id. Returns the frame of the first event.
    pub fn queue_input(&mut self, events: &[(u64, u8, Control, i16)]) -> u64 {
        let start = self.frame.get() + 1;
        let mut queue = self.control_queue.borrow_mut();
        let mut sorted: Vec<_> = events.to_vec();
        sorted.sort_by_key(|e| e.0);
        for (frame, port, control, value) in sorted {
            queue.push_back((
                start.saturating_add(frame),
                InputEvent {
                    device: u32::from(port),
                    control,
                    value,
                },
            ));
        }
        start
    }

    /// Launches a game of the ROM folder from the protocol: `rom` is its
    /// path under the ROM folder, and `core` must be the core id of its
    /// system. The run ends with a relaunch into the game, as from the
    /// menu.
    ///
    /// # Errors
    ///
    /// The reason as text.
    pub fn launch_path(&mut self, core: &str, rom: &str) -> Result<(), String> {
        if !matches!(self.stage, Stage::List(_)) {
            return Err("a game runs; quit it first".to_owned());
        }
        let system = rom
            .split('/')
            .next()
            .and_then(|folder| self.library.catalog().system_for_folder(folder))
            .map(|i| self.library.catalog().systems()[i].folder.clone())
            .ok_or_else(|| format!("{rom} is not in the folder of a system"))?;
        let (_, def) = self
            .library
            .resolve(&system)
            .ok_or_else(|| format!("the system {system} has no core"))?;
        if def.id != core {
            return Err(format!("the core of {system} is {}, not {core}", def.id));
        }
        let reference = GameRef {
            system,
            path: rom.to_owned(),
        };
        let id = self
            .library
            .find(&reference)
            .ok_or_else(|| format!("{rom} is not in the game list"))?;
        self.launch(id);
        Ok(())
    }

    /// Sets a setting from the protocol. A display setting goes through the
    /// guard, as a menu choice does, and a picture mode or refresh choice
    /// passes the rule that greys it in the menu of that level.
    ///
    /// # Errors
    ///
    /// The reason as text.
    pub fn set_from_protocol(
        &mut self,
        key: &str,
        level: Level,
        json: &serde_json::Value,
    ) -> Result<(), String> {
        let entry = *self
            .config
            .schema()
            .get(key)
            .ok_or_else(|| format!("no setting {key:?}"))?;
        if entry.key == DISPLAY_OUTPUT {
            return Err(format!(
                "{key} changes at the next start, in the settings file; the guard does not cover it"
            ));
        }
        if entry.key == DISPLAY_INTERLACE {
            return Err(format!(
                "{key} is in [video] of neptron.toml; the Interlace row writes it"
            ));
        }
        let value = value_of_json(json).ok_or_else(|| format!("{json} is not a setting value"))?;
        entry.kind.check(&value).map_err(|e| e.to_string())?;
        if !entry.levels.allows(level) {
            return Err(format!("{key} cannot be set at the {} level", level.name()));
        }
        if entry.key == DISPLAY_ORIENTATION && self.in_game() {
            return Err(format!("{key} cannot change during a game"));
        }
        // The rule of the menu of that level: a picture mode or refresh
        // choice that the display does not give is refused. The protocol
        // sets one key: a value that needs the other row at Auto is refused
        // too, and says so.
        let gate = self.gate_now(entry.key, level, &value);
        match &gate {
            Gate::Set { .. } => {}
            Gate::SetWithReset { other, .. } => {
                return Err(format!(
                    "{key} = {value} is only possible with {other} = {}: set it first",
                    pages::other_row(entry.key).map_or("auto", |(_, auto)| auto)
                ));
            }
            Gate::Refused(reason) => {
                return Err(format!(
                    "{key} = {value} is refused: {}",
                    pages::lower_first(reason)
                ));
            }
        }
        // The time of the last frame: every guard call gets a frame time.
        let now_ns = self.now_ns;
        if pages::other_row(entry.key).is_some() {
            self.store_pick(entry.key, level, value, gate, now_ns);
        } else {
            self.change_setting(entry.key, level, Some(value), now_ns);
        }
        Ok(())
    }
}

/// The GPU times of `times` for [`Stats::gpu`], or `None` when no frame of
/// the window had one: the display measures nothing.
fn gpu_stats(times: &FrameTimesReport) -> Option<GpuStats> {
    let compose = times.gpu_compose;
    if compose.samples == 0 {
        return None;
    }
    let p50 = |s: Spread| (s.samples > 0).then_some(s.p50_ns);
    let p99 = |s: Spread| (s.samples > 0).then_some(s.p99_ns);
    Some(GpuStats {
        samples: compose.samples,
        core_p50_ns: p50(times.gpu_core),
        core_p99_ns: p99(times.gpu_core),
        compose_p50_ns: compose.p50_ns,
        compose_p99_ns: compose.p99_ns,
        gap_p50_ns: p50(times.gpu_gap),
        gap_p99_ns: p99(times.gpu_gap),
        span_p50_ns: p50(times.gpu_span),
        span_p99_ns: p99(times.gpu_span),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spread(samples: u32, p50_ns: u64, p99_ns: u64) -> Spread {
        Spread {
            samples,
            p50_ns,
            p99_ns,
            max_ns: p99_ns,
        }
    }

    #[test]
    fn a_window_with_no_gpu_time_gives_no_gpu_stats() {
        assert_eq!(gpu_stats(&FrameTimesReport::default()), None);
    }

    #[test]
    fn the_gpu_stats_take_the_median_and_the_99th_percentile() {
        let times = FrameTimesReport {
            gpu_core: spread(590, 3_000_000, 3_400_000),
            gpu_compose: spread(600, 1_100_000, 1_300_000),
            gpu_gap: spread(590, 40_000, 90_000),
            gpu_span: spread(590, 4_150_000, 4_700_000),
            ..FrameTimesReport::default()
        };
        let gpu = gpu_stats(&times).expect("a composite time");
        assert_eq!(gpu.samples, 600);
        assert_eq!(
            (gpu.core_p50_ns, gpu.core_p99_ns),
            (Some(3_000_000), Some(3_400_000))
        );
        assert_eq!(
            (gpu.compose_p50_ns, gpu.compose_p99_ns),
            (1_100_000, 1_300_000)
        );
        assert_eq!(
            (gpu.gap_p50_ns, gpu.gap_p99_ns),
            (Some(40_000), Some(90_000))
        );
        assert_eq!(
            (gpu.span_p50_ns, gpu.span_p99_ns),
            (Some(4_150_000), Some(4_700_000))
        );
    }

    #[test]
    fn a_game_with_no_gpu_core_has_no_core_times() {
        let times = FrameTimesReport {
            gpu_compose: spread(600, 800_000, 900_000),
            ..FrameTimesReport::default()
        };
        let gpu = gpu_stats(&times).expect("a composite time");
        assert_eq!(
            (gpu.core_p50_ns, gpu.gap_p99_ns, gpu.span_p50_ns),
            (None, None, None)
        );
        assert_eq!(gpu.compose_p99_ns, 900_000);
    }
}
