//! The read-back of the DPI pixel clock of a board run on a Raspberry Pi 3
//! and 4, after each mode commit.
//!
//! The start reads the rates of the parents of the DPI clock once. After
//! each commit, [`ClockWatch`] reads the clock back and [`clock_verdict`]
//! compares it with the replay of the kernel arithmetic for the asked
//! clock and those rates. A mismatch means that a parent rate changed
//! after the start, or that the replay is wrong: the watch turns the
//! output off at once, writes the record of [`CLOCK_FAULT_FILE`] so each
//! later start of the boot takes the output rule, refuses every later mode
//! and frame, and asks the run to end, which [`fault_end`] decides. The
//! record is written at the fault, so a crash, a hang or a kill of the run
//! after it still leaves the record. When the record in the run folder
//! cannot be written, a second record with the boot id goes to the state
//! partition ([`state_verdict`] reads it). When both writes fail, the run
//! turns the machine off. A read that gives nothing (no
//! `debugfs`) is logged once, and the validator wall stays the only wall.
//!
//! The read is file I/O on the frame thread, an exception to the rule that
//! the frame thread does no file I/O. Its bound: two small `debugfs` files
//! (`clk_rate` and `clk_parent`), at most
//! [`neptron_kms::CLOCK_FILE_LIMIT_BYTES`] and one more byte each, read only
//! after a mode set, which blocks on its commit already and never comes in
//! a steady frame. The write of the records at a fault is the same
//! exception: at most two small files, once per run.
//!
//! The verdict and the end of a fault are pure. The watch runs the read in
//! `set_mode`, beside the commit of the backend.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use neptron_backend::{CoreRender, Display, DisplayError, GpuFrameTime, OutputPicture, ReadError};
use neptron_kms::{DpiClock, DpiClockError};
use neptron_types::{FlipEvent, GpuCaps, Modeline, Scene};
use neptron_video::{ClockParent, ValidatedMode, dpi_clock_choice};

use crate::dpi_start::{ClockRead, ClockReadError, DpiOpen, DpiRefusal};
use crate::video_output::Model;
use crate::video_restart::RuleOutput;

mod records;

pub use records::{
    BOOT_ID_FILE, BOOT_ID_LEN, STATE_RECORD_LIMIT_BYTES, StateRecord, StateVerdict, parse_boot_id,
    read_boot_id, read_state_record, record_fault_walls, state_record_bytes, state_verdict,
    write_state_record, write_walls,
};

/// The record file in the run folder: a board clock that was not as
/// expected in this boot. It lives on a RAM file system, so the next boot
/// reads the parent rates again and tries the board again.
pub const CLOCK_FAULT_FILE: &str = "board-clock-fault";

/// The start of the name of a `pllc` parent: `bcm2835_clk_is_pllc` of the
/// kernel compares the first four bytes of the name.
pub const PLLC_PREFIX: &str = "pllc";

/// The rates that the replay of a commit takes: the parents of the DPI
/// clock as the start read them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClockReplay {
    /// The parents, in the order of the clock mux.
    pub parents: Vec<ClockParent>,
    /// The SoC follows the rule of the kernel for the BCM2835, which the Pi
    /// 3 has: a `pllc` parent is skipped unless the clock runs from a
    /// `pllc` parent before the commit. The BCM2711 of a Pi 4 skips none.
    pub soc_skips_pllc: bool,
    /// The clock at the start: its parent (empty for a clock with no
    /// parent) and its rate.
    pub start: DpiClock,
}

/// A clock read back that is not the clock of the replay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClockFault {
    /// The pixel clock of the committed mode, in hertz.
    pub asked_hz: u64,
    /// The parent and the rate of the replay, or `None` when no parent
    /// gives the clock.
    pub expected: Option<(String, u64)>,
    /// The clock read back.
    pub read: DpiClock,
}

/// What a read-back shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClockVerdict {
    /// The parent and the rate of the replay, or the clock kept from
    /// before: the clock read back.
    Match(DpiClock),
    /// Another parent or another rate.
    Mismatch(ClockFault),
    /// The read gives nothing; the line for the log.
    NoRead(String),
}

/// How a run with a clock fault ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FaultEnd {
    /// No fault: the run ends with its own exit code.
    Run,
    /// The record is written, so the next start takes the output rule:
    /// relaunch, and the next run shows the notice.
    Relaunch {
        /// The notice of the next run.
        notice: String,
    },
    /// The record is not written, so a new start would open the board
    /// again: the run ends with the power-off exit code, and the launcher
    /// asks init to turn the machine off.
    PowerOff {
        /// The line for the log.
        line: String,
    },
}

/// A fault, and the result of the write of its record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaultRecord {
    /// The fault.
    pub fault: ClockFault,
    /// The write of the record: the error with its path when it failed.
    pub written: Result<(), String>,
}

/// Tells how many mode commits of a display reached the wire, so the watch
/// knows whether a `set_mode` that failed changed the clock.
pub trait ModeCommits {
    /// The number of modeset commits that reached the wire since the open.
    fn mode_commits(&self) -> u64;
}

impl ClockReplay {
    /// The replay of a board run on `model`, from the parent rates of the
    /// start: `None` for a model with no clock grid (a Pi 5, any other
    /// machine).
    pub fn of(model: Model, read: &ClockRead) -> Option<Self> {
        let soc_skips_pllc = match model {
            Model::Pi3 => true,
            Model::Pi4 => false,
            Model::Pi5 | Model::Pc | Model::OtherArm => return None,
        };
        Some(Self {
            parents: read.parents.clone(),
            soc_skips_pllc,
            start: DpiClock {
                rate_hz: read.current_rate_hz,
                parent: read.current.clone(),
            },
        })
    }

    /// True when the replay of a commit skips the `pllc` parents, for a
    /// clock that runs from `current` before the commit.
    pub fn skips_pllc(&self, current: &str) -> bool {
        self.soc_skips_pllc && !current.starts_with(PLLC_PREFIX)
    }
}

impl ClockFault {
    /// The line for the log, with the asked, the expected and the read
    /// values.
    pub fn line(&self) -> String {
        let expected = match &self.expected {
            Some((parent, hz)) => format!("{parent} at {hz} Hz"),
            None => "no parent".to_owned(),
        };
        format!(
            "the board clock was not as expected: the mode asks {} Hz, the replay gives {expected}, \
             and the clock reads {} at {} Hz",
            self.asked_hz, self.read.parent, self.read.rate_hz
        )
    }
}

/// The verdict of a read-back after a mode set with the pixel clock
/// `asked_hz`, on a clock that ran from `current` before it. The rate must
/// equal the rate of the replay to the hertz: both come from the same
/// divider and parent rate. `kept` is the clock of the last read that
/// matched, for a mode set that failed: it may have left the clock as it
/// was, which is no fault. A match allocates nothing.
pub fn clock_verdict(
    asked_hz: u64,
    replay: &ClockReplay,
    current: &str,
    kept: Option<&DpiClock>,
    read: Result<DpiClock, DpiClockError>,
) -> ClockVerdict {
    let read = match read {
        Ok(read) => read,
        Err(e) => {
            return ClockVerdict::NoRead(format!(
                "no read-back of the board clock, the validator is the only wall: {e}"
            ));
        }
    };
    let choice = dpi_clock_choice(&replay.parents, asked_hz, replay.skips_pllc(current));
    let expected = choice.and_then(|c| replay.parents.get(c.parent).map(|p| (p, c.rate_hz)));
    let replayed = expected
        .is_some_and(|(parent, rate_hz)| parent.name == read.parent && rate_hz == read.rate_hz);
    if replayed || kept == Some(&read) {
        return ClockVerdict::Match(read);
    }
    ClockVerdict::Mismatch(ClockFault {
        asked_hz,
        expected: expected.map(|(parent, rate_hz)| (parent.name.clone(), rate_hz)),
        read,
    })
}

/// The replay of a run, when the run drives a board on the `DPI`
/// connector that the start checks opened on a Pi 3 or 4: `Ok(None)` for
/// every other run, and `Err` with the line for the log when the start
/// could not read the parent rates, so no replay exists.
///
/// # Errors
///
/// The line for the log of a board run with no parent rates.
pub fn run_replay(
    model: Model,
    drives_board: bool,
    checked: Option<&Result<DpiOpen, DpiRefusal>>,
    clocks: Option<&Result<ClockRead, ClockReadError>>,
) -> Result<Option<ClockReplay>, String> {
    if !drives_board || !matches!(checked, Some(Ok(_))) {
        return Ok(None);
    }
    match clocks {
        Some(Ok(read)) => Ok(ClockReplay::of(model, read)),
        Some(Err(e)) if matches!(model, Model::Pi3 | Model::Pi4) => Err(format!(
            "no read-back of the board clock, the validator is the only wall: {e}"
        )),
        Some(Err(_)) | None => Ok(None),
    }
}

/// The notice of a start after a board clock that was not as expected, for
/// a boot whose output rule is `rule`.
pub fn clock_fault_notice(rule: RuleOutput) -> String {
    format!(
        "NEPTRON turned the RGB board off: its signal timing was wrong. Until you restart, the video output is {}.",
        rule.words()
    )
}

/// How a run ends after `record`, the fault of the run and the write of
/// its record, or `None` when the run found no fault. A fault decides the
/// end whatever the run asked for (Quit, Reboot, PowerOff): the output is
/// off, and only the record keeps the next start off the board.
pub fn fault_end(record: Option<&FaultRecord>, rule: RuleOutput) -> FaultEnd {
    match record.map(|r| &r.written) {
        None => FaultEnd::Run,
        Some(Ok(())) => FaultEnd::Relaunch {
            notice: clock_fault_notice(rule),
        },
        Some(Err(e)) => FaultEnd::PowerOff {
            line: format!(
                "no record of the board clock fault is written ({e}); the machine turns off, \
                 so the board is not opened again"
            ),
        },
    }
}

/// True when the run folder holds the record of [`CLOCK_FAULT_FILE`]. A
/// check that fails counts as a record: the start then takes the output
/// rule.
pub fn fault_recorded(path: &Path) -> bool {
    path.try_exists().unwrap_or(true)
}

/// Writes the record of a fault, with its line, to `path` in the run
/// folder.
///
/// # Errors
///
/// The error of the write.
pub fn record_fault(path: &Path, line: &str) -> std::io::Result<()> {
    crate::atomic::write(path, format!("{line}\n").as_bytes())
}

/// Reads the DPI clock after a commit.
pub type ClockReader = Box<dyn FnMut() -> Result<DpiClock, DpiClockError>>;

/// Takes a line for the log.
pub type LogSink = Box<dyn FnMut(&str)>;

/// Writes the record of a fault; the error with its path when it fails.
pub type RecordWriter = Box<dyn FnMut(&ClockFault) -> Result<(), String>>;

/// What the watch needs on a board run with a replay.
pub struct Watch {
    /// The rates of the start.
    pub replay: ClockReplay,
    /// The read of the clock.
    pub read: ClockReader,
    /// The log.
    pub log: LogSink,
    /// The write of the record at a fault.
    pub record: RecordWriter,
    /// Set when the run must end; the frame loop reads it.
    pub stop: Arc<AtomicBool>,
    /// The fault and the write of its record, for the caller after the run.
    pub fault: Arc<OnceLock<FaultRecord>>,
}

/// How a mode set ended, for the check of its clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SetEnd {
    /// The mode is on the wire.
    Committed,
    /// A commit reached the wire, then a later step failed.
    FailedOnWire,
    /// No commit reached the wire: the clock is what it was.
    FailedBeforeWire,
}

/// A display that checks the DPI clock after each commit of a mode. With no
/// [`Watch`] it passes every call through.
pub struct ClockWatch<D: Display + ModeCommits> {
    inner: D,
    watch: Option<Watch>,
    no_read_logged: bool,
    /// The parent that the clock runs from now, as the last read gave it.
    current: String,
    /// The clock on the wire as the last read gave it: the start read, then
    /// each read that matched. `None` after a commit with no read: the
    /// clock is then unknown.
    kept: Option<DpiClock>,
    /// The output did not turn off at a fault: each later call tries
    /// again, and so does the drop, before the inner display drops.
    blank_failed: bool,
}

impl<D: Display + ModeCommits> ClockWatch<D> {
    /// The display `inner`, checked by `watch` when there is one.
    pub fn new(inner: D, watch: Option<Watch>) -> Self {
        let start = watch.as_ref().map(|w| w.replay.start.clone());
        Self {
            inner,
            watch,
            no_read_logged: false,
            current: start.as_ref().map(|s| s.parent.clone()).unwrap_or_default(),
            kept: start,
            blank_failed: false,
        }
    }

    fn faulted(&self) -> bool {
        self.watch.as_ref().is_some_and(|w| w.fault.get().is_some())
    }

    /// After a fault: true when the run must refuse the call. A blank that
    /// failed is tried again first.
    fn refuses(&mut self) -> bool {
        if !self.faulted() {
            return false;
        }
        self.retry_blank();
        true
    }

    fn retry_blank(&mut self) {
        if !self.blank_failed {
            return;
        }
        match self.inner.blank() {
            Ok(()) => {
                self.blank_failed = false;
                self.log("the output is off after the board clock fault");
            }
            Err(e) => self.log(&format!("the output still does not turn off: {e}")),
        }
    }

    fn log(&mut self, line: &str) {
        if let Some(watch) = self.watch.as_mut() {
            (watch.log)(line);
        }
    }

    /// Reads the clock after a mode set of `mode` that ended as `end`.
    fn check(&mut self, mode: &Modeline, end: SetEnd) -> Result<(), DisplayError> {
        let Some(watch) = self.watch.as_mut() else {
            return Ok(());
        };
        if end == SetEnd::FailedBeforeWire && self.kept.is_none() {
            // The clock did not change, and it was not known before.
            return Ok(());
        }
        let read = (watch.read)();
        let kept = match end {
            SetEnd::FailedBeforeWire => self.kept.as_ref(),
            SetEnd::Committed | SetEnd::FailedOnWire => None,
        };
        match clock_verdict(
            u64::from(mode.pclock_hz),
            &watch.replay,
            &self.current,
            kept,
            read,
        ) {
            ClockVerdict::Match(read) => {
                self.current.clone_from(&read.parent);
                self.kept = Some(read);
                Ok(())
            }
            ClockVerdict::NoRead(line) => {
                if !self.no_read_logged {
                    self.no_read_logged = true;
                    (watch.log)(&line);
                }
                if end != SetEnd::FailedBeforeWire {
                    self.kept = None;
                }
                Ok(())
            }
            ClockVerdict::Mismatch(fault) => {
                let line = fault.line();
                (watch.log)(&line);
                if let Err(e) = self.inner.blank() {
                    (watch.log)(&format!("the output does not turn off: {e}"));
                    self.blank_failed = true;
                }
                let written = (watch.record)(&fault);
                if let Err(e) = &written {
                    (watch.log)(&format!("the record of the fault is not written: {e}"));
                }
                // The first fault stays: the record names the commit that
                // found it.
                let _ = watch.fault.set(FaultRecord { fault, written });
                watch.stop.store(true, Ordering::Relaxed);
                Err(DisplayError::Device {
                    operation: "clock read-back",
                    reason: line,
                })
            }
        }
    }
}

#[cfg(all(feature = "kms", target_os = "linux"))]
impl ModeCommits for neptron_kms::KmsDisplay {
    fn mode_commits(&self) -> u64 {
        neptron_kms::KmsDisplay::mode_commits(self)
    }
}

impl<D: Display + ModeCommits> Drop for ClockWatch<D> {
    fn drop(&mut self) {
        // The inner display drops after this, and its restore keeps the
        // mode on the wire: the output must be off before it.
        self.retry_blank();
        if self.blank_failed {
            // A flip that is still queued holds the blank back; once it
            // lands the blank can go through. Its own error does not
            // matter here: the blank after it tells.
            let _ = self.inner.wait_flip();
            self.retry_blank();
        }
    }
}

impl<D: Display + ModeCommits> Display for ClockWatch<D> {
    fn caps(&self) -> &GpuCaps {
        self.inner.caps()
    }

    fn set_mode(&mut self, mode: &ValidatedMode) -> Result<Modeline, DisplayError> {
        if self.refuses() {
            return Err(DisplayError::NoMode);
        }
        let commits = self.inner.mode_commits();
        match self.inner.set_mode(mode) {
            Ok(shown) => {
                self.check(mode.mode(), SetEnd::Committed)?;
                Ok(shown)
            }
            // A device error can come after the commit reached the wire
            // (the read-back of the commit failed), so the clock is read
            // too.
            Err(error @ DisplayError::Device { .. }) => {
                let end = if self.inner.mode_commits() == commits {
                    SetEnd::FailedBeforeWire
                } else {
                    SetEnd::FailedOnWire
                };
                self.check(mode.mode(), end)?;
                Err(error)
            }
            Err(error) => Err(error),
        }
    }

    fn present(&mut self, scene: &Scene) -> Result<(), DisplayError> {
        if self.refuses() {
            return Err(DisplayError::NoMode);
        }
        self.inner.present(scene)
    }

    fn wait_flip(&mut self) -> Result<FlipEvent, DisplayError> {
        if self.faulted() {
            if self.blank_failed {
                // A flip that is still queued holds the blank back: it
                // lands first, then the blank goes through.
                if let Err(e) = self.inner.wait_flip() {
                    self.log(&format!("the queued flip did not land: {e}"));
                }
                self.retry_blank();
            }
            return Err(DisplayError::NoMode);
        }
        self.inner.wait_flip()
    }

    fn blank(&mut self) -> Result<(), DisplayError> {
        let result = self.inner.blank();
        if result.is_ok() {
            self.blank_failed = false;
        }
        result
    }

    fn present_read(
        &mut self,
        scene: &Scene,
    ) -> Result<Result<OutputPicture, ReadError>, DisplayError> {
        if self.refuses() {
            return Err(DisplayError::NoMode);
        }
        self.inner.present_read(scene)
    }

    fn core_render(&mut self) -> Option<&mut dyn CoreRender> {
        if self.refuses() {
            return None;
        }
        self.inner.core_render()
    }

    fn gpu_time(&self) -> Option<GpuFrameTime> {
        self.inner.gpu_time()
    }
}

#[cfg(test)]
mod tests;
