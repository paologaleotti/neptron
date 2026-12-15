//! The video output: where the picture goes, as one choice.
//!
//! [`VideoChoice`] holds the choice, [`MachineFacts`] holds what the start
//! knows about the machine, and [`validate`] checks the one against the
//! other. The start, the Video output row and the recovery all use [`validate`],
//! so they cannot disagree. Everything here is pure: the caller reads the
//! facts and writes the files.
//!
//! [`write`] is the one writer of `[video]` in `neptron.toml`: it edits
//! only its keys, keeps one copy of the old text, and never writes a file
//! that it cannot parse.
//!
//! `auto` is the result of every error and of the recovery. It never
//! drives a GPIO pin: its include has no overlay line on any model. Only
//! a board choice, written by the user or by a confirmed pick, drives the
//! pins.

mod board;
mod choice;
mod edit;
mod facts;
mod hat;
mod include;
mod menu;
mod migrate;
mod refusal;
mod section;
mod validate;
mod write;

pub use board::{
    BOARDS, Board, BoardPreset, BoardSound, BusFormat, MonitorAnswer, NoScreenType, PANEL_15_KHZ,
    PANEL_31_KHZ, PanelTiming, default_screen_type, screen_type_for, shown_screen_type,
};
pub use choice::{AUTO, CARD_PREFIX, CHOICES, CUSTOM, ChoiceRow, ChoiceValue, VideoChoice};
pub use edit::{EditError, MonitorEdit, VideoEdit, edit};
pub use facts::{COMPATIBLE_FILE, Card, DEVICE_TREE, MachineFacts, Model};
pub use hat::{
    HAT_FOLDER, HAT_PROPERTY_LIMIT_BYTES, Hat, RGB_DUAL_2_PRODUCT, RGB_DUAL_PRODUCT, RGB_DUAL_UUID,
};
pub use include::{IncludeForms, directive_lines, include_pins};
pub use menu::{
    APP_RESTART_MESSAGE, BOARD_RESTART_MESSAGE, CHANGE_QUESTION, FOUND_MARK, FOUND_UNTESTED_MARK,
    MACHINE_RESTART_MESSAGE, MenuEntry, NO_DISPLAY_HELP, RGB_DUAL_15_MESSAGE, RGB_DUAL_31_MESSAGE,
    UNTESTED_MARK, confirm_message, in_use, menu_entries,
};
pub use migrate::{
    FilesIo, Migrated, MigrationError, MigrationInput, MigrationIo, MigrationPlan, ThisStart,
    execute, migrate, plan,
};
pub use refusal::{
    HAT_UNREADABLE, OUTPUT_KEY, RGB_DUAL_2_FITTED, RGB_DUAL_FITTED, Reason, Refusal,
};
pub use section::{
    CUSTOM_KEY, INTERLACE_KEY, Located, MONITOR_KEY, OLD_SECTION, OldKey, PI_DAC_NAME, SECTION,
    SECTION_KEYS, Section, SectionError, StartChoice, choose, interlace_notice, parse_section,
    start_auto,
};
pub use validate::{
    Applied, Notice, Open, RGB_DUAL_2_NOTICE, RGB_DUAL_FOUND_NOTICE, RGB_DUAL_NOT_FOUND_NOTICE,
    RestartKind, SERIAL_OFF_NOTICE, TWELVE_BIT_NOTICE, UNTESTED_HELP, applied_auto, restart_kind,
    untested_notice, validate,
};
pub use write::{
    BAK_FILE, BAK_TEMP, FILE_TEMP, FileChange, WriteError, Written, write, write_recovery,
};
