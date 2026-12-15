use neptron_types::{Modeline, Rect};
use serde::{Deserialize, Serialize};

use crate::command::{SessionState, SettingLevel, Stage};

/// The answer to a successful command.
///
/// On the wire the reply is two keys of the response object: `reply` holds
/// the name of the command it answers and `data` holds the result. A client
/// ignores keys in `data` that it does not know, so a later version can add
/// fields. A field that a later version adds is an `Option` or has a
/// `#[serde(default)]`, so that a reply of an older server still reads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "reply", content = "data", rename_all = "snake_case")]
pub enum Reply {
    /// Answers [`Command::Hello`](crate::Command::Hello).
    Hello(HelloReply),
    /// Answers [`Command::Screenshot`](crate::Command::Screenshot).
    Screenshot(Screenshot),
    /// Answers [`Command::UiTree`](crate::Command::UiTree).
    UiTree(UiTree),
    /// Answers [`Command::InputSend`](crate::Command::InputSend).
    InputSend(InputQueued),
    /// Answers [`Command::InputScript`](crate::Command::InputScript).
    InputScript(ScriptQueued),
    /// Answers [`Command::ClockStep`](crate::Command::ClockStep).
    ClockStep(FrameReached),
    /// Answers [`Command::Wait`](crate::Command::Wait).
    Wait(FrameReached),
    /// Answers [`Command::SessionLaunch`](crate::Command::SessionLaunch).
    SessionLaunch(SessionStatus),
    /// Answers [`Command::SessionState`](crate::Command::SessionState).
    SessionState(SessionStatus),
    /// Answers [`Command::VideoState`](crate::Command::VideoState).
    VideoState(VideoState),
    /// Answers [`Command::Stats`](crate::Command::Stats).
    Stats(Stats),
    /// Answers [`Command::SettingsGet`](crate::Command::SettingsGet).
    SettingsGet(SettingValue),
    /// Answers [`Command::SettingsSet`](crate::Command::SettingsSet).
    SettingsSet(SettingWritten),
    /// Answers [`Command::LogTail`](crate::Command::LogTail).
    LogTail(LogLines),
    /// Answers [`Command::Output`](crate::Command::Output).
    Output(Box<OutputReport>),
}

/// The data of [`Reply::Hello`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct HelloReply {
    /// The protocol version of the server.
    pub protocol: u32,
    /// The name and version of the server program.
    pub server: String,
}

/// The data of [`Reply::Screenshot`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Screenshot {
    /// The stage the picture comes from.
    pub stage: Stage,
    /// Width of the picture, in pixels.
    pub width: u32,
    /// Height of the picture, in pixels.
    pub height: u32,
    /// The PNG file. On the wire it is one base64 string.
    #[serde(rename = "png_base64", with = "crate::base64::serde_bytes")]
    pub png: Vec<u8>,
}

/// The data of [`Reply::UiTree`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct UiTree {
    /// The id of the screen on show.
    pub screen: String,
    /// The id of the focused row, if a row has the focus.
    pub focused: Option<String>,
    /// Every visible row, from top to bottom.
    pub rows: Vec<UiRow>,
    /// The size of the UI canvas that the row bounds are in. Added in
    /// protocol version [`CANVAS_SIZE_VERSION`]; `None` in a reply to an
    /// older request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canvas: Option<CanvasSize>,
}

/// The size of the UI canvas, in canvas pixels: 320x240 in the landscape
/// form, 240x320 in the portrait form.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CanvasSize {
    /// Width, in pixels.
    pub width: u32,
    /// Height, in pixels.
    pub height: u32,
}

/// One visible row of the UI.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct UiRow {
    /// The id of the row, unique on its screen.
    pub id: String,
    /// The label text.
    pub label: String,
    /// The value text, for a row that shows a value.
    pub value: Option<String>,
    /// The schema key, for a row that edits a setting.
    pub setting: Option<String>,
    /// The level the value comes from, for a row that edits a setting.
    pub source: Option<SettingLevel>,
    /// The layout cut some text of the row.
    pub clipped: bool,
    /// Where the row is on the canvas, in canvas pixels.
    pub bounds: Rect,
}

/// The data of [`Reply::InputSend`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct InputQueued {
    /// The frame at which the change takes effect.
    pub frame: u64,
}

/// The data of [`Reply::InputScript`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ScriptQueued {
    /// The frame at which the script starts: its frame 0.
    pub start_frame: u64,
    /// The number of events queued.
    pub events: u32,
}

/// The data of [`Reply::ClockStep`] and [`Reply::Wait`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FrameReached {
    /// The frame counter after the command.
    pub frame: u64,
}

/// The data of [`Reply::SessionLaunch`] and [`Reply::SessionState`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SessionStatus {
    /// The lifecycle state.
    pub state: SessionState,
    /// The loaded core, if any.
    pub core: Option<String>,
    /// The loaded game file, if any.
    pub rom: Option<String>,
    /// The frame counter.
    pub frame: u64,
}

/// The data of [`Reply::VideoState`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct VideoState {
    /// The mode on the display, as the driver read it back, if a mode is set.
    pub mode: Option<Modeline>,
    /// The line rate of `mode`, in millihertz. 0 with no mode.
    pub line_rate_mhz: u64,
    /// The field rate of `mode`, in millihertz. 0 with no mode.
    pub field_rate_mhz: u64,
    /// The id of the active monitor profile, if any.
    pub profile: Option<String>,
    /// The most recent validator verdicts, the oldest first.
    pub verdicts: Vec<Verdict>,
    /// The number of mode switches since the start.
    pub switch_count: u64,
}

/// One verdict of the safety validator.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Verdict {
    /// The mode the validator judged.
    pub mode: Modeline,
    /// The validator accepted the mode.
    pub accepted: bool,
    /// The rejection, as text with its value and limit, for a refused mode.
    pub rejection: Option<String>,
}

/// The data of [`Reply::Stats`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Stats {
    /// Frames shown on the display.
    pub frames_presented: u64,
    /// Frames the core made that the display never showed.
    pub frames_dropped: u64,
    /// Flips that showed the previous frame again.
    pub frames_repeated: u64,
    /// Times the audio buffer ran empty while the game ran. It counts from
    /// 0 again after a core timing change, which makes a new audio
    /// pipeline. A muted queue that ran dry, as at a mode change, counts.
    pub audio_underruns: u64,
    /// Audio frames in the output buffer now.
    pub audio_queued_frames: u64,
    /// The most recent delay from an input change to the first frame that
    /// shows it, in nanoseconds.
    pub input_to_frame_ns: u64,
    /// Fields in which no new frame reached the display while the core
    /// ran: a flip one field late counts 1. Added in protocol version
    /// [`FIELDS_MISSED_VERSION`]; `None` in a reply to an older request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fields_missed: Option<u64>,
    /// Core frames whose flip the loop did not wait for, because the core
    /// or the GPU did not fit in one flip interval (late pacing). Added in
    /// protocol version [`LATE_PACING_VERSION`]; `None` in a reply to an
    /// older request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub late_frames: Option<u64>,
    /// Flips that landed after the blank they aimed at although the work
    /// of their frame fit in the interval: the GPU or the display made
    /// them late. Added in protocol version [`LATE_PACING_VERSION`];
    /// `None` in a reply to an older request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub late_flips: Option<u64>,
    /// The GPU times of the frames of the window of the frame times, when
    /// the display measures them. Added in protocol version
    /// [`GPU_TIMES_VERSION`]; `None` in a reply to an older request, and
    /// when the display gave no GPU time in the window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gpu: Option<GpuStats>,
}

/// The GPU times of [`Stats::gpu`], in nanoseconds of the GPU clock: the
/// median and the 99th percentile of each time over the window of the
/// frame times. The times of the core are `None` when no frame of the
/// window had a GPU core.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GpuStats {
    /// Frames of the window with a GPU time.
    pub samples: u32,
    /// The median of the GPU work of the core.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub core_p50_ns: Option<u64>,
    /// The 99th percentile of the GPU work of the core.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub core_p99_ns: Option<u64>,
    /// The median of the clear and the draw of the display.
    pub compose_p50_ns: u64,
    /// The 99th percentile of the clear and the draw of the display.
    pub compose_p99_ns: u64,
    /// The median of the hand-over from the core to the display.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap_p50_ns: Option<u64>,
    /// The 99th percentile of the hand-over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap_p99_ns: Option<u64>,
    /// The median of the GPU time of the whole frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span_p50_ns: Option<u64>,
    /// The 99th percentile of the GPU time of the whole frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span_p99_ns: Option<u64>,
}

/// The protocol version that added [`Stats::fields_missed`].
pub const FIELDS_MISSED_VERSION: u32 = 2;

/// The protocol version that added [`Stats::late_frames`] and
/// [`Stats::late_flips`].
pub const LATE_PACING_VERSION: u32 = 3;

/// The protocol version that added [`UiTree::canvas`].
pub const CANVAS_SIZE_VERSION: u32 = 4;

/// The protocol version that added [`Stats::gpu`].
pub const GPU_TIMES_VERSION: u32 = 6;

/// The data of [`Reply::Output`]. A field that does not apply to the run
/// is `None`: the include on a PC, the board checks with no board choice,
/// the clock read-back on a model with no `debugfs` clock of the DPI. The
/// pins of refused board checks are an empty list.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct OutputReport {
    /// The model of the machine: `pi3`, `pi4`, `pi5`, `pc` or `other_arm`.
    pub model: String,
    /// The boot include of a Raspberry Pi as the start read it.
    pub include: Option<IncludeReport>,
    /// The start checks of a board choice; `None` for every other choice.
    pub board: Option<BoardChecks>,
    /// The card of the connector in use.
    pub card: Option<String>,
    /// The connector in use.
    pub connector: Option<String>,
    /// The mode on the wire, as the driver read it back.
    pub mode: Option<Modeline>,
    /// The line rate of `mode`, in millihertz.
    pub line_rate_mhz: Option<u64>,
    /// The field rate of `mode`, in millihertz.
    pub field_rate_mhz: Option<u64>,
    /// The pixel clock of the DPI read back from `debugfs` (Pi 3 and 4).
    pub clock: Option<ClockReadBack>,
    /// Why the clock was not read, on a Pi 3 or 4 board run.
    pub clock_error: Option<String>,
    /// The last kernel log line of `rp1-dpi` (Pi 5 board run).
    pub rp1_dpi: Option<String>,
    /// Why the kernel log was not read, on a Pi 5 board run.
    pub kernel_log_error: Option<String>,
}

/// The boot include in [`OutputReport`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct IncludeReport {
    /// The text of the file.
    pub text: String,
    /// The SHA-256 of the text, in lower-case hex.
    pub sha256: String,
}

/// The start checks of a board choice in [`OutputReport`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BoardChecks {
    /// The board of the choice, as the file names it.
    pub board: String,
    /// `None` when the checks passed, else the refusal.
    pub refusal: Option<String>,
    /// The entry of the capability table that the checks took.
    pub caps_entry: Option<String>,
    /// The DPI node of the live device tree.
    pub dpi_node: Option<String>,
    /// The GPIO pins of the pin group of the DPI node.
    pub pins: Vec<u32>,
    /// The media bus format code of the panel.
    pub bus_format: Option<u32>,
}

/// A pixel clock read back in [`OutputReport`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ClockReadBack {
    /// The rate of the clock, in hertz.
    pub rate_hz: u64,
    /// The parent of the clock; empty for a clock with no parent.
    pub parent: String,
}

/// The data of [`Reply::SettingsGet`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettingValue {
    /// The key of the setting.
    pub key: String,
    /// The value, or `None` when the level read has no value.
    pub value: Option<serde_json::Value>,
    /// The level the value comes from, or `None` with no value.
    pub source: Option<SettingLevel>,
}

/// The data of [`Reply::SettingsSet`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SettingWritten {
    /// The key of the setting.
    pub key: String,
    /// The level written.
    pub level: SettingLevel,
}

/// The data of [`Reply::LogTail`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LogLines {
    /// The lines, the oldest first.
    pub lines: Vec<String>,
}

impl Reply {
    /// The reply as a request of protocol `version` sees it: with no field
    /// that a later version added, so that an older client reads only names
    /// it knows.
    #[must_use]
    pub fn for_version(self, version: u32) -> Self {
        match self {
            Self::Stats(stats) => Self::Stats(Stats {
                fields_missed: stats
                    .fields_missed
                    .filter(|_| version >= FIELDS_MISSED_VERSION),
                late_frames: stats.late_frames.filter(|_| version >= LATE_PACING_VERSION),
                late_flips: stats.late_flips.filter(|_| version >= LATE_PACING_VERSION),
                gpu: stats.gpu.filter(|_| version >= GPU_TIMES_VERSION),
                ..stats
            }),
            Self::UiTree(tree) if version < CANVAS_SIZE_VERSION => Self::UiTree(UiTree {
                canvas: None,
                ..tree
            }),
            other => other,
        }
    }

    /// The wire name of the reply: the name of the command it answers.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Hello(_) => "hello",
            Self::Screenshot(_) => "screenshot",
            Self::UiTree(_) => "ui_tree",
            Self::InputSend(_) => "input_send",
            Self::InputScript(_) => "input_script",
            Self::ClockStep(_) => "clock_step",
            Self::Wait(_) => "wait",
            Self::SessionLaunch(_) => "session_launch",
            Self::SessionState(_) => "session_state",
            Self::VideoState(_) => "video_state",
            Self::Stats(_) => "stats",
            Self::SettingsGet(_) => "settings_get",
            Self::SettingsSet(_) => "settings_set",
            Self::LogTail(_) => "log_tail",
            Self::Output(_) => "output",
        }
    }
}
