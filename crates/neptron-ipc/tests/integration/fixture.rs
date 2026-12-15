//! A handler that serves every command from fixed data, for the server and
//! socket tests.

use neptron_ipc::{CanvasSize, GpuStats};
use neptron_ipc::{
    ClockStepArgs, ErrorBody, ErrorCode, FrameReached, Handler, InputQueued, InputScriptArgs,
    InputSendArgs, LogLines, LogTailArgs, OutputReport, Screenshot, ScreenshotArgs, ScriptQueued,
    SessionLaunchArgs, SessionState, SessionStatus, SettingValue, SettingWritten, SettingsGetArgs,
    SettingsSetArgs, Stats, UiTree, VideoState, WaitArgs, WaitCondition,
};

/// Serves every command. The clock is a frame counter that `clock_step`
/// advances.
#[derive(Debug, Default)]
pub struct FixedHandler {
    /// The frame counter.
    pub frame: u64,
}

impl Handler for FixedHandler {
    fn server_name(&self) -> &str {
        "fixture 1.0"
    }

    fn screenshot(&mut self, args: ScreenshotArgs) -> Result<Screenshot, ErrorBody> {
        Ok(Screenshot {
            stage: args.stage,
            width: 2,
            height: 1,
            png: vec![0x89, b'P', b'N', b'G', 0, 255],
        })
    }

    fn ui_tree(&mut self) -> Result<UiTree, ErrorBody> {
        Ok(UiTree {
            screen: "home".into(),
            focused: None,
            rows: Vec::new(),
            canvas: Some(CanvasSize {
                width: 240,
                height: 320,
            }),
        })
    }

    fn input_send(&mut self, _args: InputSendArgs) -> Result<InputQueued, ErrorBody> {
        Ok(InputQueued {
            frame: self.frame + 1,
        })
    }

    fn input_script(&mut self, args: InputScriptArgs) -> Result<ScriptQueued, ErrorBody> {
        Ok(ScriptQueued {
            start_frame: self.frame + 1,
            events: u32::try_from(args.events.len()).unwrap_or(u32::MAX),
        })
    }

    fn clock_step(&mut self, args: ClockStepArgs) -> Result<FrameReached, ErrorBody> {
        self.frame += u64::from(args.frames);
        Ok(FrameReached { frame: self.frame })
    }

    fn wait(&mut self, args: WaitArgs) -> Result<FrameReached, ErrorBody> {
        match args.until {
            WaitCondition::Frame(n) if n > self.frame => Err(ErrorBody::new(
                ErrorCode::Timeout,
                format!("frame {n} not reached in {} ms", args.timeout_ms),
            )),
            _ => Ok(FrameReached { frame: self.frame }),
        }
    }

    fn session_launch(&mut self, args: SessionLaunchArgs) -> Result<SessionStatus, ErrorBody> {
        Ok(SessionStatus {
            state: SessionState::Loading,
            core: Some(args.core),
            rom: Some(args.rom),
            frame: self.frame,
        })
    }

    fn session_state(&mut self) -> Result<SessionStatus, ErrorBody> {
        Ok(SessionStatus {
            state: SessionState::Idle,
            core: None,
            rom: None,
            frame: self.frame,
        })
    }

    fn video_state(&mut self) -> Result<VideoState, ErrorBody> {
        Ok(VideoState {
            mode: None,
            line_rate_mhz: 0,
            field_rate_mhz: 0,
            profile: None,
            verdicts: Vec::new(),
            switch_count: 0,
        })
    }

    fn stats(&mut self) -> Result<Stats, ErrorBody> {
        Ok(Stats {
            frames_presented: self.frame,
            frames_dropped: 0,
            frames_repeated: 0,
            audio_underruns: 0,
            audio_queued_frames: 0,
            input_to_frame_ns: 0,
            fields_missed: Some(3),
            late_frames: Some(5),
            late_flips: Some(2),
            gpu: Some(GpuStats {
                samples: 600,
                core_p50_ns: Some(3_000_000),
                core_p99_ns: Some(3_400_000),
                compose_p50_ns: 1_100_000,
                compose_p99_ns: 1_300_000,
                gap_p50_ns: Some(40_000),
                gap_p99_ns: Some(90_000),
                span_p50_ns: Some(4_150_000),
                span_p99_ns: Some(4_700_000),
            }),
        })
    }

    fn settings_get(&mut self, args: SettingsGetArgs) -> Result<SettingValue, ErrorBody> {
        Ok(SettingValue {
            key: args.key,
            value: None,
            source: None,
        })
    }

    fn settings_set(&mut self, args: SettingsSetArgs) -> Result<SettingWritten, ErrorBody> {
        Ok(SettingWritten {
            key: args.key,
            level: args.level,
        })
    }

    fn output(&mut self) -> Result<OutputReport, ErrorBody> {
        Ok(OutputReport {
            model: "pi4".into(),
            include: None,
            board: None,
            card: Some("card1".into()),
            connector: Some("HDMI-A-1".into()),
            mode: None,
            line_rate_mhz: None,
            field_rate_mhz: None,
            clock: None,
            clock_error: None,
            rp1_dpi: None,
            kernel_log_error: None,
        })
    }

    fn log_tail(&mut self, args: LogTailArgs) -> Result<LogLines, ErrorBody> {
        Ok(LogLines {
            lines: (0..args.lines).map(|i| format!("line {i}")).collect(),
        })
    }
}

/// Serves only `hello`, from the defaults of the trait.
#[derive(Debug, Default)]
pub struct EmptyHandler;

impl Handler for EmptyHandler {
    fn server_name(&self) -> &str {
        "empty"
    }
}
