//! Game lifecycle: launch, the display-locked loop, pause, quick menu, exit
//! and save RAM flush. It mediates between UI, core host and video.
//!
//! [`Session`] runs one game. The display is the master clock: each
//! [`Session::run_frame`] runs one core frame and presents it on one flip,
//! or on two flips for double refresh. The audio follows the run rate of
//! the mode on screen with dynamic rate control. The save RAM goes to a
//! writer thread on a timer, when the quick menu opens, and at exit.

#![forbid(unsafe_code)]

mod after_load;
mod config;
mod core_folders;
mod error;
mod frame_times;
mod gl_picture;
mod pacing;
mod pads;
mod picture;
mod report;
mod rules;
mod save;
pub mod saves;
mod scale;
mod session;
mod source;
mod speed;
mod speed_watch;
mod start;
pub mod states;

pub use after_load::{
    AFTER_LOAD_CHUNK_SAMPLES, AFTER_LOAD_HIDDEN_FRAMES, AFTER_LOAD_RAMP_NS,
    AFTER_LOAD_SILENT_FRAMES,
};
pub use config::{
    Devices, GameLaunch, PadSetup, RunRateSource, SessionOptions, StateSetup, VideoSetup,
};
pub use core_folders::{CoreFolder, CoreFolderFault, check_core_folder};
pub use error::{LaunchError, SessionError};
pub use frame_times::{
    FRAME_TIMES_WINDOW, FlipSample, FrameSample, FrameTimes, FrameTimesReport, Spread,
};
pub use gl_picture::GlPicture;
/// What an input of the core does, for the screens that name the buttons
/// of a game.
pub use neptron_libretro::InputDescriptor;
/// The error of a state call of the core host.
pub use neptron_libretro::StateError;
/// The options of the core and the log of its last call, for the Game
/// options page and the launch lines of the app, which reaches the host
/// only through the session.
pub use neptron_libretro::{CoreOption, LogLevel, LogSource, OptionError};
/// The discs of a disc game, which the app reaches only through the
/// session.
pub use neptron_libretro::{DiscError, DiscState};
/// The hardware context that a core asked for and the host refused, for
/// the notice of the app, which reaches the host only through the session.
pub use neptron_libretro::{HwApi, HwRefusal, HwRefusalReason};
/// The zip listing of the core host, for the arcade set check of the app,
/// which reaches the host only through the session.
pub use neptron_libretro::{ZipDirectoryEntry, ZipError, zip_entries};
pub use neptron_video::{
    INTERNAL_SCALE_LIMIT, ScaleInputs, ScalePick, ScaleReason, ScreenLines, internal_scale,
    value_reason,
};
pub use pacing::{
    HOLD_DECAY_FRAMES, LATE_FLIPS_TO_ENTER, LATE_HOLD_FRAMES, LATE_HOLD_MAX_FRAMES,
    TRY_MARGIN_PERMILLE,
};
pub use pads::{CORE_PORTS, LATE_PRESS_MAX_FRAMES, LATE_PRESS_MIN_FRAMES};
pub use report::{Counters, EndReason, ExitReport, FrameReport, PacingChange};
pub use rules::{LaunchRules, RuleOption};
pub use save::{Flush, SAVE_RAM_FLUSH_INTERVAL_NS, SaveError, SaveStats};
pub use scale::{InternalScale, ScaleNote, scale_value};
pub use session::{CONTEXT_RECOVERIES_MAX, DISC_TRAY_OPEN_FRAMES, FLIPLESS_FRAMES_LIMIT, Session};
pub use source::{
    FrameRules, INTERLACE_MIN_LINES, LAUNCH_SETTLE_MAX_FRAMES, LAUNCH_STABLE_FRAMES,
    source_geometry,
};
pub use speed::{
    QUEUE_BAND_PERMILLE, QUEUE_SMOOTH_FRAMES, QUEUE_TRIM_PERMILLE, RUN_RATE_SLEW_PERMILLE_PER_S,
    SOUND_MUTE_CLEAR_FRAMES, SOUND_MUTE_CLEAR_PERMILLE, SOUND_MUTE_MIN_FRAMES, SOUND_MUTE_PERMILLE,
    SOUND_RESUME_PERMILLE, SPEED_CHANGE_PERMILLE, SPEED_CLEAR_FAST_PERMILLE,
    SPEED_CLEAR_SLOW_FRAMES, SPEED_CLEAR_SLOW_PERMILLE, SPEED_MIN_FRAMES, SPEED_RECENT_FRAMES,
    SPEED_SLOW_MARGIN_PERMILLE, SPEED_WINDOW_FRAMES,
};
pub use speed_watch::{
    CAUSE_CORE_BELOW_PERMILLE, CAUSE_DISPLAY_ABOVE_PERMILLE, NOTICE_BLOCK_NS, NOTICE_HITCH_NS,
    NOTICE_SETTLE_NS, NOTICE_WINDOW_BLOCKS, SlowCause, SpeedReading,
};
pub use start::{START_ERRORS_MAX, START_WINDOW_NS, StartFacts, end_reason};
pub use states::{
    LoadFault, ResumeOutcome, SlotView, StateBusy, StateEvent, StateRequestError, StateSlots,
    StatesOff,
};
