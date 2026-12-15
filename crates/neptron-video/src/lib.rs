//! The ODREN engine: core geometry to policy to safety to display.
//! Debounce, commit, mute and the switch trace.
//!
//! [`Odren`] decides and does no I/O: it takes the source of each core
//! frame and the results of the display calls. [`VideoEngine`] applies its
//! directives to a [`neptron_backend::Display`]. Only a `ValidatedMode`
//! reaches `Display::set_mode`, and the engine sets only the token that
//! `neptron_safety::validate` returned for the winner. `Display::blank`
//! carries no mode; the engine calls it only when no valid mode exists.

#![forbid(unsafe_code)]

mod answers;
mod cache;
mod decision;
mod engine;
mod guard;
mod internal;
mod menu;
mod monitor;
mod odren;
mod scene;
mod settings;
mod status;
mod trace;

pub use answers::AnswerRequest;
pub use cache::CACHE_ENTRIES;
pub use decision::{Chosen, Refusal, Unshowable, Veto, picture_choices_on};
pub use engine::{Presented, VideoEngine, VideoError, limited_caps};
pub use guard::{
    CONFIRM_WINDOW_NS, ConfirmError, DisplayConfig, GOOD_BOOT_PICTURE_NS, Guard, GuardEvent,
    GuardRecord, GuardStep, Health, NO_PICTURE_LIMIT_NS, PENDING_LIMIT_NS, Phase, Prompt, PromptId,
    RevertReason, SAFE_MODE_FAILED_BOOTS, SafeReason,
};
pub use internal::{
    INTERNAL_SCALE_LIMIT, ScaleInputs, ScalePick, ScaleReason, ScreenLines, internal_scale,
    panel_lines, value_reason,
};
pub use menu::{Content, form_of, menu_source, turned_canvas};
pub use monitor::{Monitor, NO_SCREEN_TYPE_SUFFIX};
pub use odren::{
    Current, DEBOUNCE_FRAMES, Directive, MODESET_ATTEMPTS, MODESET_MIN_INTERVAL_NS, Odren,
};
pub use scene::{SceneInputs, UiBand, build_scene};
pub use settings::{
    ScanlineSettings, SettingsError, flicker_filter, policy_settings, scanline_settings,
    tv_60hz_games, wide_strategy, with_display_choices,
};
pub use status::{
    PANEL_SPEED_SILENT_PPM, STATUS_COLUMN_CHARS, StatusInputs, VideoStatusText, tv_standard_name,
    write_video_status,
};
pub use trace::{
    Outcome, READ_BACK_RATE_NOTICE_MHZ, SwitchRecord, SwitchTrace, TRACE_CAPACITY, Trigger,
};

/// The shape of a screen face, which the solver settings and the scene
/// inputs carry.
pub use neptron_modeline::Aspect;
/// The policy types that the engine's callers name. Only this crate may
/// depend on `neptron-modeline`.
pub use neptron_modeline::policy::{
    CableSignal, DeclineReason, Declined, Dropped, GameWidths, HorizontalStrategy, Notice,
    NoticeReason, Offer, Offered, PICTURE_STEPS_MAX, PanelScale, PictureAdjust, PictureAxis,
    PictureChoices, PictureOutcome, PictureStyle, Placement, PolicyError, PolicySettings, Proposal,
    REFERENCE_SOURCES, RefreshKind, RefreshPolicy, RefreshTarget, Refused, RowAnswer, RowChoice,
    Rung, ScanlineOutcome, SixtyHzGames, SoftReason, SomeGames, TV_60HZ_GAME_MIN_MHZ,
    TV_525_CONSOLE_WIDTH_SAMPLES, TV_525_PICTURE_LINES, TV_625_CONSOLE_WIDTH_SAMPLES,
    TV_625_PICTURE_LINES, TV_CONSOLE_LINES_MIN, TV_SAFE_WIDTH_SAMPLES, TV_SPEED_SILENT_PPM, Timing,
    TvWidth, VerticalMode, WholeReason, cable_signal, for_every_game, grid_has_progressive_mode,
    press_stops, standard_for_game,
};
/// The line-rate bounds of the classes of the hard rails, for a choice
/// that the app bounds to a class before any mode exists: the monitor
/// answer of a GPIO board.
pub use neptron_safety::{
    CLASS_25_KHZ_MIN_LINE_RATE_MHZ, CLASS_31_KHZ_MIN_LINE_RATE_MHZ, EDID_MIN_LINE_RATE_MHZ,
};
/// The validator and the replay of the DPI clock choice, for a mode that
/// the app writes to a boot file and never commits: the panel timing of a
/// GPIO board. A `ValidatedMode` still comes only from the validator.
pub use neptron_safety::{
    ClockChoice, ClockParent, PLLD_PER_RATE_HZ, PLLD_RATE_TOLERANCE_HZ, Rejection, ValidatedMode,
    dpi_clock_choice, pi3_plld_clocks_khz, validate as validate_mode,
};
