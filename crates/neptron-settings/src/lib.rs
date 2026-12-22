//! Typed settings schema, three-level resolution (game, system, global, default) and TOML persistence.
//!
//! Schema, resolution, parsing and editing are pure. Only [`Storage`] reads and writes files.
//!
//! ```
//! use neptron_settings::{Layers, Level, Schema, Source, Value, parse_layer, resolve_key};
//!
//! let schema = Schema::builtin();
//! let global = parse_layer(&schema, Level::Global, "[display]\nstyle = \"2x\"\n");
//! let game = parse_layer(&schema, Level::Game, "[display]\nstyle = \"9x\"\n");
//! assert_eq!(game.issues.len(), 1);
//!
//! let layers = Layers::try_new(Some(&global.layer), None, Some(&game.layer)).unwrap();
//! let style = resolve_key(&schema, &layers, "display.style").unwrap();
//! assert_eq!(style.value, Value::Text("2x".into()));
//! assert_eq!(style.source, Source::Global);
//! ```

#![forbid(unsafe_code)]

mod builtin;
mod edit;
mod layer;
mod parse;
mod resolve;
mod schema;
mod storage;

pub use builtin::{
    AUDIO_OUTPUT, AUDIO_OUTPUT_MAX_LEN, AUDIO_VOLUME, AUDIO_VOLUME_DEFAULT_PERCENT,
    AUDIO_VOLUME_MAX_PERCENT, CONTROLS_LAYOUT, CONTROLS_LAYOUT_MAX_LEN, DISPLAY_FLICKER_FILTER,
    DISPLAY_INTERLACE, DISPLAY_INTERNAL_RESOLUTION, DISPLAY_MONITOR, DISPLAY_ORIENTATION,
    DISPLAY_OUTPUT, DISPLAY_PANEL_SCALE, DISPLAY_PICTURE_H, DISPLAY_PICTURE_V,
    DISPLAY_PICTURE_WIDTH, DISPLAY_REFRESH_POLICY, DISPLAY_ROTATION, DISPLAY_SCANLINE_STRENGTH,
    DISPLAY_SCANLINES, DISPLAY_SCANOUT, DISPLAY_SCREENSAVER, DISPLAY_SCREENSAVER_MINUTES,
    DISPLAY_STYLE, DISPLAY_TV, DISPLAY_TV_60HZ_GAMES, DISPLAY_TV_WIDTH, DISPLAY_VERTICAL,
    FLICKER_FILTERS, GAME_ORIENTATIONS, GAME_RESUME_ON_START, INPUT_MENU_HOLD_START_SECONDS,
    INPUT_PAD_TYPE, INTERLACE_CHOICES, INTERNAL_RESOLUTIONS, MENU_HOLD_START_MAX_SECONDS,
    NAME_MAX_LEN, NETWORK_NAME, NETWORK_NAME_MAX_LEN, PAD_TYPES, PANEL_SCALES, PICTURE_KEYS,
    PICTURE_MODE_COVERS, PICTURE_STEPS_MAX, PICTURE_STYLES, REFRESH_POLICIES, SCANLINE_MODES,
    SCANLINE_STRENGTH_DEFAULT_PERCENT, SCANLINE_STRENGTH_MAX_PERCENT, SCANOUT_LAYOUTS,
    SCHEMA_VERSION, SCREEN_ORIENTATIONS, SCREENSAVER_MINUTES, TV_60HZ_GAMES, TV_STANDARDS,
    TV_WIDTHS, VERSION_KEY, VERTICAL_MODES, internal_resolution_scale,
};
pub use edit::{Change, EditError, edit};
pub use layer::{
    CORE_KEY_MAX_LEN, CORE_TABLE, CORE_VALUE_MAX_LEN, LETTER_NAME_MAX_LEN, LETTERS_TABLE, Layer,
    SetError,
};
pub use parse::{Issue, IssueKind, Parsed, parse_layer};
pub use resolve::{LayerMismatch, Layers, Resolved, resolve, resolve_key};
pub use schema::{
    AppliesTo, DisplayClass, Entry, Invalid, Kind, Level, Levels, Safety, Schema, SchemaError,
    Source, Value, ValueType,
};
pub use storage::{Loaded, NEW_FILE_MODE, Storage, StorageError, Target, WriteStep};
