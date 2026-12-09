//! The video output: where the picture goes, as one choice.
//!
//! [`VideoChoice`] holds the choice, [`MachineFacts`] holds what the start
//! knows about the machine, and [`validate`] checks the one against the
//! other. The start, the Output row and the recovery all use [`validate`],
//! so they cannot disagree. Everything here is pure: the caller reads the
//! facts and writes the files.
//!
//! `auto` is the result of every error and of the recovery. It never
//! drives a GPIO pin: its include has no overlay line on any model.

mod choice;
mod facts;
mod include;
mod refusal;
mod section;
mod validate;

pub use choice::{AUTO, CARD_PREFIX, CHOICES, ChoiceRow, ChoiceValue, VideoChoice};
pub use facts::{COMPATIBLE_FILE, Card, MachineFacts, Model};
pub use include::{IncludeForms, directive_lines};
pub use refusal::{OUTPUT_KEY, Reason, Refusal};
pub use section::{
    CUSTOM_KEY, Located, MONITOR_KEY, OLD_SECTION, OldKey, SECTION, SECTION_KEYS, Section,
    SectionError, StartChoice, choose, parse_section,
};
pub use validate::{Applied, Notice, Open, RestartKind, applied_auto, restart_kind, validate};
