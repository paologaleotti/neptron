//! The video output of a start: the choice of this start, the boot
//! include, and what the display opens.
//!
//! The choice comes from one path only. A value of `[video]` goes through
//! [`choose`]; a value of an old place, which the migration gives for this
//! start, goes through [`VideoChoice::parse`] and [`validate`] in
//! [`choice_of`]. So no value reaches the include or the open of a
//! connector with no check.
//!
//! A machine restart for the include happens only in [`carry_out`], after
//! the include is written, synced and read back equal, and after the
//! restart counter is stored. Any failure on that path makes no restart:
//! the run takes the output rule with a notice.
//!
//! [`open_plan`] turns the open of the choice into what the display opens
//! on the cards of this boot. A connector with no card, or on a card that
//! is gone, falls back to the output rule with a notice: never a
//! connector of the same name on another card, never a `DPI` connector.
//! A board choice opens its `DPI` connector only through [`run_plan`],
//! after the start checks of `crate::dpi_start` passed; a refusal takes
//! the rule with its notice. [`board_video`] then keeps the board state
//! only for the checked output, and [`BoardVideo::check_opened`] stops a
//! run whose display opened another output, or a `DPI` connector with no
//! check.
//!
//! Every run, not only the first of a boot, opens [`run_applied`]: a
//! choice that the include of the boot does not bring takes the rule.
//!
//! The recovery hold writes `auto` ([`recovery_include`],
//! [`power_on_hold`]). The machine restarts only when the include
//! changes; else NEPTRON restarts, or the start goes on with `auto`.

use std::path::{Path, PathBuf};

use neptron_platform::Platform;
use neptron_settings::{Change, DISPLAY_OUTPUT, Schema, Storage, StorageError, Target};
use neptron_types::GpuCaps;
use neptron_ui::snapshot::NoticeKind;

use crate::boot_file::{FILE_NAME, FileRead};
use crate::boot_write::{self, BootWriteError, Remount};
use crate::display::Detected;
use crate::dpi_start::{DpiOpen, DpiRefusal};
use crate::pi_output::POWER_ON_RECOVERY_WINDOW_NS;
use crate::presets::Presets;
use crate::video_output::{
    Applied, MachineFacts, Model, MonitorAnswer, Notice, Open, RestartKind, StartChoice, ThisStart,
    VideoChoice, applied_auto, choose, directive_lines, include_pins, validate,
};
use crate::video_output::{FileChange, VideoEdit, WriteError, write_recovery};
use crate::video_restart::{
    IncludeStep, RuleOutput, Stopped, did_not_change_notice, no_effect_notice, pins_off_notice,
    write_counter,
};

/// The end of the notice of a refused value.
const AUTO_END: &str = "The video output is auto.";

/// The longest notice of the file, in characters. Every text of the
/// spec fits; a longer one (the connectors of a PC with many cards) is cut
/// by [`fit_notice`].
pub const NOTICE_MAX_CHARS: usize = 200;

/// The end of a notice that [`fit_notice`] cut.
const SEE_THE_LOG: &str = "See the log.";

/// The choice of this start, with its notices: the `[video]` section of
/// `file` for [`ThisStart::File`], else the value of the old place, which
/// is checked as a value of the file. A refused value gives `auto` and one
/// Warning notice with the reason and the allowed values.
pub fn choice_of(this_start: &ThisStart, file: &FileRead, facts: &MachineFacts) -> StartChoice {
    let value = match this_start {
        ThisStart::File => return choose(file, facts),
        ThisStart::Value(value) => value,
    };
    match VideoChoice::parse(value).and_then(|c| validate(&c, facts)) {
        Ok(applied) => StartChoice {
            notices: applied.notices.clone(),
            applied,
        },
        Err(refusal) => crate::video_output::start_auto(
            vec![Notice {
                kind: NoticeKind::Warning,
                text: format!("{FILE_NAME}: {refusal} {AUTO_END}"),
            }],
            facts,
        ),
    }
}

/// Why an effect of the include step failed.
#[derive(Debug, thiserror::Error)]
pub enum IncludeError {
    /// The include was not written, or reads back different.
    #[error(transparent)]
    Include(#[from] BootWriteError),
    /// The restart counter was not stored.
    #[error("cannot store the restart counter {}: {source}", path.display())]
    Counter {
        /// The counter file.
        path: PathBuf,
        /// The error of the write.
        #[source]
        source: std::io::Error,
    },
    /// `neptron.toml` was not written. It holds its old text.
    #[error(transparent)]
    File(#[from] WriteError),
    /// `display.output` of `global.toml` was not unset. The file holds its
    /// old text.
    #[error("cannot unset display.output in global.toml: {0}")]
    Settings(#[source] StorageError),
}

/// The effects of the include step, so that a test can make each one
/// fail.
pub trait IncludeIo {
    /// Writes `text` to the include, syncs it and reads it back.
    ///
    /// # Errors
    ///
    /// [`IncludeError::Include`], also for a read back that differs.
    fn write_include(&mut self, text: &str) -> Result<(), IncludeError>;

    /// Stores `value` in the restart counter.
    ///
    /// # Errors
    ///
    /// [`IncludeError::Counter`].
    fn write_counter(&mut self, value: u32) -> Result<(), IncludeError>;

    /// Writes the recovery to `neptron.toml`
    /// ([`crate::video_output::write_recovery`]): `auto`, or nothing for a
    /// file that gives `auto` already. Returns what changed.
    ///
    /// # Errors
    ///
    /// [`IncludeError::File`].
    fn write_auto(&mut self) -> Result<FileChange, IncludeError>;

    /// Unsets `display.output` of `global.toml`, the old place of the
    /// choice (migration rule R5). Returns true when a value was unset.
    ///
    /// # Errors
    ///
    /// [`IncludeError::Settings`].
    fn clear_old_output(&mut self) -> Result<bool, IncludeError>;
}

/// The files of the include step: the boot partition with its marker,
/// and the counter file.
pub struct BootFiles<'a, M: Remount> {
    /// The boot partition.
    pub boot: &'a Path,
    /// The marker file of the platform.
    pub marker: &'static str,
    /// The restart counter file.
    pub counter: PathBuf,
    /// The settings folder, which holds `global.toml`.
    pub settings: PathBuf,
    /// The mount of the boot partition.
    pub mount: &'a mut M,
    /// Reads the directive lines of the include back after the write.
    pub read_back: fn(&Path) -> Result<Vec<String>, String>,
    /// Lines for the log.
    pub log: Vec<String>,
}

impl<'a, M: Remount> BootFiles<'a, M> {
    /// The files of `boot` with the real read back.
    pub fn new(
        boot: &'a Path,
        marker: &'static str,
        counter: PathBuf,
        settings: PathBuf,
        mount: &'a mut M,
    ) -> Self {
        Self {
            boot,
            marker,
            counter,
            settings,
            mount,
            read_back: boot_write::read_lines,
            log: Vec::new(),
        }
    }
}

impl<M: Remount> IncludeIo for BootFiles<'_, M> {
    fn write_include(&mut self, text: &str) -> Result<(), IncludeError> {
        let written = boot_write::write_include_with(
            self.boot,
            self.marker,
            text,
            self.mount,
            self.read_back,
        )?;
        self.log.extend(written.log);
        Ok(())
    }

    fn write_counter(&mut self, value: u32) -> Result<(), IncludeError> {
        write_counter(&self.counter, value).map_err(|source| IncludeError::Counter {
            path: self.counter.clone(),
            source,
        })
    }

    fn write_auto(&mut self) -> Result<FileChange, IncludeError> {
        let written = write_recovery(self.boot, self.marker, self.mount)?;
        self.log.extend(written.log);
        Ok(written.change)
    }

    fn clear_old_output(&mut self) -> Result<bool, IncludeError> {
        let cleared = unset_old_output(&self.settings).map_err(IncludeError::Settings)?;
        if cleared {
            self.log
                .push("the recovery unsets display.output in global.toml".to_owned());
        }
        Ok(cleared)
    }
}

/// Unsets `display.output` of `global.toml` in the settings folder
/// `settings`, the old place of the choice (migration rule R5), with the
/// atomic write of the settings store. Gives true when a value was unset.
/// A `global.toml` that does not parse gives no value, so it is not
/// touched.
///
/// # Errors
///
/// The [`StorageError`] of the load or of the write. The file then holds
/// its old text.
pub fn unset_old_output(settings: &Path) -> Result<bool, StorageError> {
    let schema = Schema::builtin();
    let storage = Storage::new(settings);
    let loaded = storage.load(&schema, Target::Global)?;
    if loaded.parsed.layer.get(DISPLAY_OUTPUT).is_none() {
        return Ok(false);
    }
    storage.apply(
        &schema,
        Target::Global,
        &[Change::Unset {
            key: DISPLAY_OUTPUT,
        }],
    )?;
    Ok(true)
}

/// What the start does after the include step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IncludeOutcome {
    /// The run goes on with `applied`, and shows `notice`.
    Run {
        /// The choice that the run opens.
        applied: Applied,
        /// The notice of a restart that did not happen.
        notice: Option<String>,
    },
    /// The recovery changed `neptron.toml` or `global.toml` and the
    /// include is right: the run goes on with `applied`, and no restart.
    Recovered {
        /// The choice that the run opens: `auto`.
        applied: Applied,
    },
    /// The include and the counter are written: the machine restarts.
    Restart,
}

/// Carries out `step` for `applied` on the machine of `facts`. `rule` is
/// the output that the rule gives in this boot, for the notices. Each
/// step goes to `log`.
pub fn carry_out(
    step: IncludeStep,
    applied: Applied,
    facts: &MachineFacts,
    rule: RuleOutput,
    io: &mut impl IncludeIo,
    log: &mut Vec<String>,
) -> IncludeOutcome {
    let safe = |notice: String| IncludeOutcome::Run {
        applied: applied_auto(facts),
        notice: Some(notice),
    };
    match step {
        IncludeStep::Matches => IncludeOutcome::Run {
            applied,
            notice: None,
        },
        IncludeStep::Restart { text, counter } => {
            if let Err(e) = io.write_include(&text) {
                log.push(format!("the boot include is not written ({e}); no restart"));
                return safe(did_not_change_notice(rule));
            }
            if let Err(e) = io.write_counter(counter) {
                log.push(format!(
                    "the restart counter is not stored ({e}); no restart"
                ));
                return safe(did_not_change_notice(rule));
            }
            log.push(format!(
                "the boot include is written for {}; the machine restarts ({counter} in a row)",
                applied.choice
            ));
            IncludeOutcome::Restart
        }
        IncludeStep::SafeRule(stopped) => {
            let notice = match stopped {
                Stopped::Counter => {
                    log.push(format!(
                        "the boot include does not match {} after a restart; the output rule decides",
                        applied.choice
                    ));
                    no_effect_notice(rule)
                }
                Stopped::NoPower => {
                    log.push(format!(
                        "the boot include does not match {}, and the launcher carries out no reboot; the output rule decides",
                        applied.choice
                    ));
                    did_not_change_notice(rule)
                }
            };
            if stop_extra_pins(&applied, facts, io, log) {
                safe(pins_off_notice(&notice))
            } else {
                safe(notice)
            }
        }
        IncludeStep::Recover => recover(facts, rule, io, log),
    }
}

/// After a restart that the start stopped: when the include on disk in
/// `facts` drives a pin that `applied` does not drive, writes the `auto`
/// include, with no restart and no change of the counter. `auto` drives
/// no pin and no restart follows, so this makes no loop, and the next
/// power-on drives no pin against a HAT that this boot found. Gives true
/// when the include is written.
fn stop_extra_pins(
    applied: &Applied,
    facts: &MachineFacts,
    io: &mut impl IncludeIo,
    log: &mut Vec<String>,
) -> bool {
    let wanted = applied
        .include
        .as_ref()
        .map(|forms| include_pins(&forms.text))
        .unwrap_or_default();
    let extra: Vec<u32> = include_pins(&facts.include)
        .into_iter()
        .filter(|pin| !wanted.contains(pin))
        .collect();
    if extra.is_empty() {
        return false;
    }
    let Some(text) = recovery_include(facts) else {
        return false;
    };
    match io.write_include(&text) {
        Ok(()) => {
            log.push(format!(
                "the boot include drives GPIO {extra:?}, which {} does not; the include is auto from the next power-on, with no restart",
                applied.choice
            ));
            true
        }
        Err(e) => {
            log.push(format!(
                "the boot include drives GPIO {extra:?}, which {} does not, and auto is not written ({e})",
                applied.choice
            ));
            false
        }
    }
}

/// The recovery at the restart decision: `auto` in the file, no
/// `display.output` in `global.toml`, and the `auto` text in the include
/// with a restart that does not count when the include changes. With the
/// include right already, the start goes on with `auto` and no restart;
/// [`IncludeOutcome::Run`] with no notice says that nothing changed.
fn recover(
    facts: &MachineFacts,
    rule: RuleOutput,
    io: &mut impl IncludeIo,
    log: &mut Vec<String>,
) -> IncludeOutcome {
    let auto = applied_auto(facts);
    let include = recovery_include(facts);
    // The file first, then the old place, then the include: the old place
    // is cleared only when the file holds no other choice, and the include
    // follows the choice (3.6).
    let written = io.write_auto().and_then(|change| {
        let cleared = io.clear_old_output()?;
        if let Some(text) = include.as_deref() {
            io.write_include(text)?;
        }
        Ok(matches!(change, FileChange::Written | FileChange::Created) || cleared)
    });
    match written {
        Ok(_) if include.is_some() => {
            log.push("the recovery hold sets the output to auto; the machine restarts".to_owned());
            IncludeOutcome::Restart
        }
        Ok(true) => {
            log.push(
                "the recovery hold sets the output to auto; the include is auto already, so the start goes on"
                    .to_owned(),
            );
            IncludeOutcome::Recovered { applied: auto }
        }
        Ok(false) => {
            log.push(
                "the recovery hold finds the output auto already; nothing changes, and the start goes on"
                    .to_owned(),
            );
            IncludeOutcome::Run {
                applied: auto,
                notice: None,
            }
        }
        Err(e) => {
            log.push(format!("the recovery cannot write auto ({e}); no restart"));
            IncludeOutcome::Run {
                applied: auto,
                notice: Some(did_not_change_notice(rule)),
            }
        }
    }
}

/// What the display opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenPlan {
    /// The output rule of the machine.
    Rule {
        /// The notice of a named connector that this boot cannot open.
        notice: Option<String>,
    },
    /// This connector on this card.
    Named {
        /// The card.
        card: String,
        /// The connector.
        connector: String,
    },
}

/// What the display opens for `applied` when `platform` shows the
/// connectors of the cards that this boot can open, and `held` names the
/// cards that the launcher holds (`None` when it names none). A named
/// connector opens only on its own card, and only when that card shows it
/// now. A choice with a card prefix needs the names of the held cards:
/// with none, the card that opens can be another card. Else the rule
/// decides, with a notice. `rule` names the output of the rule.
pub fn open_plan(
    applied: &Applied,
    platform: &Platform,
    held: Option<&[String]>,
    rule: RuleOutput,
) -> OpenPlan {
    let prefixed = matches!(applied.choice, VideoChoice::Connector { card: Some(_), .. });
    match &applied.open {
        Open::Rule => OpenPlan::Rule { notice: None },
        // A board opens its `DPI` connector only after the checks of the
        // start: the live device tree, the clock table of the model, and
        // no composite card on a Pi 5. With no such checks the run takes
        // the rule, as for a boot that does not show the board.
        Open::Dpi => OpenPlan::Rule {
            notice: Some(did_not_change_notice(rule)),
        },
        Open::Named {
            card: None,
            connector: _,
        } => OpenPlan::Rule {
            notice: Some(did_not_change_notice(rule)),
        },
        Open::Named {
            card: Some(card),
            connector,
        } => {
            let shown = (held.is_some() || !prefixed)
                && platform
                    .connectors
                    .iter()
                    .any(|c| c.card == *card && c.name == *connector);
            if shown {
                OpenPlan::Named {
                    card: card.clone(),
                    connector: connector.clone(),
                }
            } else {
                OpenPlan::Rule {
                    notice: Some(gone_notice(card, connector)),
                }
            }
        }
    }
}

/// What the display opens for `applied`: for a board choice whose start
/// checks ran (`checked`, see [`crate::dpi_start::check`]), its `DPI`
/// connector when they pass, else the output rule with the notice of the
/// refusal; for every other choice, [`open_plan`].
pub fn run_plan(
    applied: &Applied,
    platform: &Platform,
    held: Option<&[String]>,
    rule: RuleOutput,
    checked: Option<&Result<DpiOpen, DpiRefusal>>,
) -> OpenPlan {
    match checked {
        Some(Ok(open)) => OpenPlan::Named {
            card: open.card.clone(),
            connector: open.connector.clone(),
        },
        Some(Err(refusal)) => OpenPlan::Rule {
            notice: Some(refusal.notice(rule)),
        },
        None => open_plan(applied, platform, held, rule),
    }
}

/// The board state, the screen type and the caps of the display of a
/// run, for the output that the start gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardVideo {
    /// The monitor answer of the board that the run drives; `None` for
    /// every other run.
    pub board: Option<MonitorAnswer>,
    /// The card and the connector of that board, as the start checks
    /// found them.
    pub dpi: Option<(String, String)>,
    /// The screen type that the run uses for `display.monitor`.
    pub monitor: String,
    /// The caps of the display.
    pub caps: GpuCaps,
    /// A line for the log when the start gives another output than the
    /// checked `DPI` connector.
    pub log: Option<String>,
}

/// The board state of a run whose start gives the output `output` on
/// `card`. A board run needs start checks that passed (`checked`) for
/// that very card and connector, and the default preset of its answer
/// inside its class in `presets`: else the run drives no board, with a
/// line for the log. A board run takes the screen type inside the
/// class of its answer for the setting `setting`, and the caps of its
/// checks cut to the buffers of `detected`
/// ([`crate::dpi_start::board_caps`]); every other run takes the setting
/// and the caps of `detected`.
pub fn board_video(
    applied: &Applied,
    checked: Option<&Result<DpiOpen, DpiRefusal>>,
    card: Option<&str>,
    output: Option<&str>,
    setting: &str,
    presets: &Presets,
    detected: &Detected,
) -> BoardVideo {
    let passed = match checked {
        Some(Ok(open)) => Some(open),
        _ => None,
    };
    let (open, log) = match passed {
        Some(open)
            if card == Some(open.card.as_str()) && output == Some(open.connector.as_str()) =>
        {
            (Some(open), None)
        }
        Some(open) => (
            None,
            Some(format!(
                "the start gives {} on {}, not the checked {} on {}: the run drives no board",
                output.unwrap_or("no output"),
                card.unwrap_or("no card"),
                open.connector,
                open.card
            )),
        ),
        None => (None, None),
    };
    let (open, log) = match (open, applied.monitor) {
        (Some(_), Some(answer)) => {
            match crate::video_output::default_screen_type(answer, presets) {
                Ok(_) => (open, log),
                Err(e) => (None, Some(format!("{e}: the run drives no board"))),
            }
        }
        _ => (open, log),
    };
    let board = open.and(applied.monitor);
    let monitor = match board {
        Some(answer) => crate::video_output::screen_type_for(answer, setting, presets).0,
        None => setting.to_owned(),
    };
    let backend = detected.backend_caps(&monitor);
    let (caps, dpi) = match (open, board) {
        (Some(open), Some(_)) => (
            crate::dpi_start::board_caps(&backend, open),
            Some((open.card.clone(), open.connector.clone())),
        ),
        _ => (backend, None),
    };
    BoardVideo {
        board,
        dpi,
        monitor,
        caps,
        log,
    }
}

impl BoardVideo {
    /// Checks the output that the display opened, of the connector type
    /// `kind`, against the board state. A board run must open its checked
    /// card and connector: the display has the caps of the board, so
    /// another output cannot drop the state cleanly, and the run stops.
    /// Every other run must not open a `DPI` connector: no start check
    /// passed for it.
    ///
    /// # Errors
    ///
    /// The line for the log of an open of another output.
    pub fn check_opened(
        &self,
        card: Option<&str>,
        connector: &str,
        kind: Option<&str>,
    ) -> Result<(), String> {
        if self.dpi.is_none() && kind == Some(crate::dpi_start::DPI_KIND) {
            return Err(format!(
                "the display opened the DPI connector {connector} on {}, and no start check passed \
                 for it",
                card.unwrap_or("no card")
            ));
        }
        match &self.dpi {
            Some((dpi_card, dpi_connector))
                if card != Some(dpi_card.as_str()) || connector != dpi_connector =>
            {
                Err(format!(
                    "the display opened {connector} on {}, not the checked {dpi_connector} on \
                     {dpi_card}, with the caps of the board",
                    card.unwrap_or("no card")
                ))
            }
            _ => Ok(()),
        }
    }
}

/// The choice that a run opens: `applied` when the include of the boot in
/// `facts` accepts it, else `auto`. The include brings what the boot
/// shows, so a choice that it does not bring (after a start that took the
/// safe rule) never opens in a relaunch either.
pub fn run_applied(applied: Applied, facts: &MachineFacts) -> Applied {
    match &applied.include {
        Some(forms) if !forms.accepts(&facts.include) => applied_auto(facts),
        _ => applied,
    }
}

/// The text that the recovery writes to the include of the machine of
/// `facts`: the `auto` text, when the directive lines of the include on
/// disk differ from it. `None` when the include is right already, and on
/// a machine with no include.
pub fn recovery_include(facts: &MachineFacts) -> Option<String> {
    let text = applied_auto(facts).include?.text;
    (directive_lines(&facts.include) != directive_lines(&text)).then_some(text)
}

/// What the recovery hold does in a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PowerOnHold {
    /// The usual blind recovery: the safe default, with no write.
    Usual,
    /// `auto` in `neptron.toml`, `include` in the boot include when it is
    /// given, then `restart`.
    Reset {
        /// The text of the include, when it changes.
        include: Option<String>,
        /// The machine when the include changes, else NEPTRON.
        restart: RestartKind,
    },
}

/// What the recovery hold does `since_start_ns` after the start of a run
/// whose `[video]` holds `current`, on the machine of `facts`, whose
/// `include` is the include on disk. Only the first run of a boot
/// (`first_run`), inside [`POWER_ON_RECOVERY_WINDOW_NS`], resets the
/// output, on every machine. With `auto` and an include that is right
/// already, the hold is the usual recovery.
pub fn power_on_hold(
    first_run: bool,
    since_start_ns: u64,
    current: &VideoChoice,
    facts: &MachineFacts,
) -> PowerOnHold {
    if !in_power_on_window(first_run, since_start_ns) {
        return PowerOnHold::Usual;
    }
    let include = recovery_include(facts);
    if *current == VideoChoice::Auto && include.is_none() {
        return PowerOnHold::Usual;
    }
    let restart = if include.is_some() {
        RestartKind::Machine
    } else {
        RestartKind::App
    };
    PowerOnHold::Reset { include, restart }
}

/// True when a hold `since_start_ns` after the start of a run is a hold
/// at power-on: only in the first run of a boot (`first_run`), inside
/// [`POWER_ON_RECOVERY_WINDOW_NS`]. Such a hold beeps also when it is the
/// usual recovery.
pub fn in_power_on_window(first_run: bool, since_start_ns: u64) -> bool {
    first_run && since_start_ns <= POWER_ON_RECOVERY_WINDOW_NS
}

/// `text` as a notice of one line: the text itself when it has at most
/// [`NOTICE_MAX_CHARS`], else its head, cut after a whole value of a list,
/// with `...`, the end of a refusal when the text has it, and
/// [`SEE_THE_LOG`]. The log keeps the whole text.
pub fn fit_notice(text: &str) -> String {
    if text.chars().count() <= NOTICE_MAX_CHARS {
        return text.to_owned();
    }
    let (body, end) = match text.strip_suffix(AUTO_END) {
        Some(body) => (body.trim_end(), format!("... {AUTO_END} {SEE_THE_LOG}")),
        None => (text, format!("... {SEE_THE_LOG}")),
    };
    let room = NOTICE_MAX_CHARS.saturating_sub(end.chars().count() + 1);
    let head: String = body.chars().take(room).collect();
    let cut = head.rfind(", ").map_or(head.as_str(), |at| &head[..at + 1]);
    format!("{cut} {end}")
}

/// What the Video output row of a run needs: the facts of the start, the value
/// of `[video] output`, and why the file cannot be written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunVideo {
    /// What the start knew of the machine.
    pub facts: MachineFacts,
    /// The choice that `[video]` holds as the start read it: `auto` for
    /// a file with an error.
    pub current: VideoChoice,
    /// Why a pick cannot write the file (it does not parse), as the row
    /// shows it; `None` when it can.
    pub blocked: Option<String>,
    /// The connectors with a display on them, as `(card, name)`.
    pub displays: Vec<(String, String)>,
    /// The value of the Interlace row ([`interlace_row`]); `None` hides
    /// the row.
    pub interlace: Option<bool>,
    /// The monitor answer of the board that this run drives on its `DPI`
    /// connector; `None` for every other output, also for a board choice
    /// whose start checks failed.
    pub board: Option<MonitorAnswer>,
}

impl RunVideo {
    /// The row of a run on the machine of `facts` with `current`, whose
    /// `neptron.toml` reads as `file`, with the connectors of `platform`.
    pub fn new(
        facts: MachineFacts,
        current: VideoChoice,
        file: &FileRead,
        platform: &Platform,
    ) -> Self {
        Self {
            interlace: interlace_row(&current, facts.model, file),
            board: None,
            facts,
            current,
            blocked: edit_block(file),
            displays: platform
                .connectors
                .iter()
                .filter(|c| c.status == neptron_platform::ConnectorStatus::Connected)
                .map(|c| (c.card.clone(), c.name.clone()))
                .collect(),
        }
    }
}

/// True when the engine of a run with the output state `video` may make
/// an interlaced mode ([`RunVideo::interlace_allowed`]); a run with no
/// output state of its own allows it. Every engine of the run takes it at
/// its construction, and the Interlace row gives it again on a change.
pub fn run_interlace(video: Option<&RunVideo>) -> bool {
    video.is_none_or(RunVideo::interlace_allowed)
}

impl RunVideo {
    /// True when the engine may make an interlaced mode: always for an
    /// output that is not a board, and for a board only while its
    /// Interlace row is On. A board with no row (no interlace on the
    /// model) gets none. The caps of the display still decide.
    pub fn interlace_allowed(&self) -> bool {
        match self.board {
            Some(_) => self.interlace == Some(true),
            None => true,
        }
    }

    /// The value that a rewrite of the global settings (after a revert or
    /// a keep) stores in `display.monitor` for the screen type `written`
    /// of the picture; `None` keeps the stored setting `stored`. On a
    /// board run, a stored setting that the run maps to `written` (one of
    /// the other class, or `auto`) stays: the board bounds the run, not
    /// the file.
    pub fn monitor_to_store(
        &self,
        written: &str,
        stored: &str,
        presets: &Presets,
    ) -> Option<String> {
        match self.board {
            Some(answer)
                if crate::video_output::screen_type_for(answer, stored, presets).0 == written =>
            {
                None
            }
            _ => Some(written.to_owned()),
        }
    }

    /// The screen type that this run uses for the setting
    /// `display.monitor`, and the notice when the setting is not used: a
    /// board run takes only a screen type inside the class of its answer
    /// ([`crate::video_output::screen_type_for`]); every other run uses
    /// the setting.
    pub fn screen_type(&self, setting: &str, presets: &Presets) -> (String, Option<String>) {
        match self.board {
            Some(answer) => crate::video_output::screen_type_for(answer, setting, presets),
            None => (setting.to_owned(), None),
        }
    }

    /// The identity of the guard place of a run that drives a board on its
    /// `DPI` connector: `dpi-<board>-<answer>`, such as
    /// `dpi-vga666-15khz`. A new answer is a new place, so the last known
    /// good of one answer is never looked up for another. `None` for every
    /// other run, which takes the identity of its EDID.
    pub fn place_identity(&self) -> Option<String> {
        let VideoChoice::Board { board, .. } = self.current else {
            return None;
        };
        let answer = self.board?;
        Some(format!("dpi-{}-{}", board.preset().value, answer.value()))
    }
}

/// The value of the Interlace row for the choice `current` of `[video]`
/// on `model`, from the `interlace` line of `file`: true when the line is
/// missing or is not a boolean, as the start reads it. `None`, so no row,
/// for a choice that is not a board and for a board that offers no
/// interlace on `model`.
pub fn interlace_row(current: &VideoChoice, model: Model, file: &FileRead) -> Option<bool> {
    let VideoChoice::Board { board, .. } = current else {
        return None;
    };
    if !board.preset().interlace_models.contains(&model) {
        return None;
    }
    let line = match file {
        FileRead::Read(bytes) => std::str::from_utf8(bytes)
            .ok()
            .and_then(|text| crate::video_output::parse_section(text).ok())
            .and_then(|section| section.interlace),
        FileRead::Missing | FileRead::Unreadable { .. } | FileRead::TooLarge { .. } => None,
    };
    Some(line.and_then(|(value, _)| value).unwrap_or(true))
}

/// Why a pick cannot write the file as it reads now: the text of the
/// writer refusal. A missing file can be made from the template, and a
/// file that cannot be read is refused at the write.
pub fn edit_block(file: &FileRead) -> Option<String> {
    let FileRead::Read(bytes) = file else {
        return None;
    };
    let text = std::str::from_utf8(bytes).ok()?;
    crate::video_output::edit(text, &VideoEdit::pick(&VideoChoice::Auto))
        .err()
        .map(|e| e.to_string())
}

/// The notice of a connector whose card is gone at the open.
pub fn gone_notice(card: &str, connector: &str) -> String {
    format!("The video output {card}/{connector} is not on this machine. NEPTRON uses Auto.")
}

/// The output of the rule of a boot on `model` whose cards show
/// `platform`: on a Pi 4, composite when a card shows the composite
/// connector.
pub fn rule_output(model: Model, platform: &Platform) -> RuleOutput {
    let composite = platform
        .connectors
        .iter()
        .any(|c| c.name.starts_with("Composite-"));
    RuleOutput::of_boot(model, composite)
}

#[cfg(test)]
mod tests;
