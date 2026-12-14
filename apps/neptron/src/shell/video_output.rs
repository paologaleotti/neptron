//! The video output during a run: a pick of the Video output row, the
//! Interlace row of a board, and the reset by the recovery hold at power-on ([`crate::video_start::power_on_hold`]).
//! The writer thread writes `[video]` in `neptron.toml`, then the boot
//! include for a machine restart; the restart waits for its result.

use neptron_backend::{AudioSink, Clock, Display, InputSource};
use neptron_input::PadRoster;
use neptron_ui::snapshot::NoticeKind;

use super::Shell;
use crate::Outcome;
use crate::boot_write::BootPlatform;
use crate::outbox::{Job, VideoWrite, VideoWritten};
use crate::pi_output::{NEXT_START_NOTICE, NOT_CHANGED_NOTICE};
use crate::power::{self, PowerRequest};
use crate::relaunch::{NextRun, PadRecord};
use crate::video_output::{RestartKind, VideoChoice, VideoEdit, restart_kind, validate};
use crate::video_start::{PowerOnHold, in_power_on_window, power_on_hold};

/// What a fire of the blind recovery hotkey does after
/// [`Shell::power_on_recovery`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PowerOnFire {
    /// Not a hold at power-on: the usual blind recovery, with its cue.
    Usual,
    /// A hold at power-on that beeped: the usual blind recovery follows,
    /// with no cue on top of the beep.
    UsualBeeped,
    /// A hold at power-on that beeped and needs nothing more.
    Done,
}

impl<D: Display, S: AudioSink, I: InputSource + PadRoster, C: Clock + Clone> Shell<D, S, I, C> {
    /// A pick of `name` on the Video output row: an entry other than the one in
    /// use writes `[video]` and restarts ([`Self::change_video_output`]).
    /// Anything else changes nothing.
    pub(super) fn choose_output(&mut self, name: &str) {
        let entry = self
            .video_menu
            .as_ref()
            .and_then(|menu| menu.entries.iter().find(|e| e.label == name))
            .filter(|e| e.restart.is_some() && e.refused.is_none())
            .map(|e| e.choice.clone());
        if let Some(choice) = entry {
            self.change_video_output(&choice);
        }
    }

    /// Sends the write of `choice` to the writer thread: `[video]`, then
    /// the include when the change restarts the machine. The restart
    /// follows its result ([`Self::poll_video_output`]). Ignored with no
    /// Video output row, while a write waits, outside the game list, while a
    /// display change waits for its Keep, when the file cannot be written,
    /// for a choice that `validate` refuses, and for a machine restart
    /// that the run cannot carry out.
    ///
    /// The Video output row calls it through its intent. It is public for the
    /// tier 2 tests.
    pub fn change_video_output(&mut self, choice: &VideoChoice) {
        let Some(video) = &self.runtime.video else {
            return;
        };
        let blocked = self
            .video_menu
            .as_ref()
            .is_some_and(|menu| menu.blocked.is_some());
        let state = self.run_state();
        if self.video_change.is_some()
            || self.interlace_change.is_some()
            || blocked
            || !state.in_list
            || state.pending
            || state.ended
        {
            return;
        }
        let Ok(applied) = validate(choice, &video.facts) else {
            return;
        };
        let kind = restart_kind(&applied, &video.facts);
        if kind == RestartKind::Machine && !power::takes_request(state) {
            return;
        }
        let include = match kind {
            RestartKind::Machine => applied.include.as_ref().map(|f| f.text.clone()),
            RestartKind::App => None,
        };
        let marker = BootPlatform::of_model(video.facts.model).marker();
        self.log(format!(
            "video output {choice} asked: a restart of {kind:?}"
        ));
        self.outbox.send(Job::VideoOutput {
            write: VideoWrite::Pick(VideoEdit::pick(choice)),
            marker,
            include,
        });
        self.video_change = Some(kind);
    }

    /// A pick on the Interlace row: the writer thread sets `interlace` in
    /// `[video]`, and nothing restarts. Ignored with no row, while a write
    /// waits, and when the file cannot be written.
    ///
    /// It is public for the tier 2 tests.
    pub fn change_interlace(&mut self, on: bool) {
        let Some(video) = &self.runtime.video else {
            return;
        };
        let blocked = self
            .video_menu
            .as_ref()
            .is_none_or(|menu| menu.interlace.is_none() || menu.blocked.is_some());
        if blocked || self.video_change.is_some() || self.interlace_change.is_some() {
            return;
        }
        let marker = BootPlatform::of_model(video.facts.model).marker();
        self.log(format!("interlace {} asked", if on { "on" } else { "off" }));
        self.outbox.send(Job::VideoOutput {
            write: VideoWrite::Pick(VideoEdit::interlace(on)),
            marker,
            include: None,
        });
        self.interlace_change = Some(on);
    }

    /// Takes the result of a waiting write of the Interlace row: the row
    /// shows the value the file holds, and on a board that drives the
    /// screen the engine takes it at once, with no restart.
    fn poll_interlace(&mut self) {
        let Some(on) = self.interlace_change else {
            return;
        };
        let Some(result) = self.outbox.output_result() else {
            return;
        };
        self.interlace_change = None;
        match result {
            VideoWritten::Done | VideoWritten::FileOnly(_) => {
                self.log(format!(
                    "interlace = {on} is written in [video] of neptron.toml"
                ));
                if let Some(video) = self.runtime.video.as_mut() {
                    video.interlace = Some(on);
                }
                if let Some(menu) = self.video_menu.as_mut() {
                    menu.interlace = Some(on);
                }
                self.apply_interlace();
            }
            VideoWritten::NotWritten(e) => {
                self.log(format!("interlace was not changed: {e}"));
                self.notice(
                    NoticeKind::Warning,
                    format!("The setting was not changed: {}.", e.trim_end_matches('.')),
                );
            }
        }
        self.reload_page();
    }

    /// Gives the engine the interlace that the output choice allows
    /// ([`crate::video_start::RunVideo::interlace_allowed`]). It is public
    /// for the tier 2 tests.
    pub fn apply_interlace(&mut self) {
        let allowed = crate::video_start::run_interlace(self.runtime.video.as_ref());
        self.with_engine(|_, engine| engine.set_interlace(allowed));
    }

    /// Takes the result of a waiting write. Written files end the run with
    /// the restart of the pick: a relaunch of NEPTRON with the output of
    /// this boot forgotten, so the next run chooses again, or a reboot. A
    /// file written with no include restarts nothing: the next start takes
    /// it. A write that failed changes nothing.
    pub(super) fn poll_video_output(&mut self) {
        self.poll_interlace();
        let Some(kind) = self.video_change else {
            return;
        };
        let Some(result) = self.outbox.output_result() else {
            return;
        };
        self.video_change = None;
        match result {
            VideoWritten::Done => {
                match kind {
                    RestartKind::Machine => self.request_power(PowerRequest::Reboot),
                    RestartKind::App => self.relaunch_for_output(),
                }
                if self.outcome.is_none() {
                    // A display change opened its confirmation while the
                    // writer wrote: the next start takes the new output.
                    self.log("the video output changes at the next start".to_owned());
                    self.notice(NoticeKind::Info, NEXT_START_NOTICE.to_owned());
                }
            }
            VideoWritten::FileOnly(e) => {
                // The file holds the new choice, and the next start writes
                // the include: a restart now would show the old output.
                self.log(format!(
                    "the video output changes at the next start; the include was not written: {e}"
                ));
                self.notice(NoticeKind::Info, NEXT_START_NOTICE.to_owned());
            }
            VideoWritten::NotWritten(e) => {
                self.log(format!("the video output was not changed: {e}"));
                self.notice(NoticeKind::Warning, NOT_CHANGED_NOTICE.to_owned());
            }
        }
        self.reload_page();
    }

    /// Ends the run with a relaunch to the game list, after the output of
    /// this boot is forgotten: the relaunch then opens the new choice.
    fn relaunch_for_output(&mut self) {
        let state = self.run_state();
        if !state.in_list || state.pending || state.ended {
            return;
        }
        // The writer thread removes the file: the end of the run waits for
        // its jobs, so the relaunch never reads it.
        self.outbox.send(Job::ForgetBootOutput {
            path: self.paths.boot_output(),
        });
        self.outcome = Some(Outcome::Relaunch(NextRun {
            game: None,
            notice: None,
            pads: PadRecord::list(&self.roster()),
        }));
    }

    /// The recovery hold at power-on ([`power_on_hold`]) on a machine
    /// whose output is named, or whose include is not the `auto` text: the
    /// output goes back to `auto`, with a reboot when the include changes,
    /// else a relaunch. Every hold at power-on beeps once
    /// ([`Self::play_beep`]), also when it is the usual blind recovery.
    pub(super) fn power_on_recovery(&mut self, now_ns: u64) -> PowerOnFire {
        let since_start_ns = self.first_run_ns.map(|start| now_ns.saturating_sub(start));
        let first_run = since_start_ns.is_some();
        let since_start_ns = since_start_ns.unwrap_or(u64::MAX);
        if !in_power_on_window(first_run, since_start_ns) {
            return PowerOnFire::Usual;
        }
        let Some(video) = &self.runtime.video else {
            return PowerOnFire::Usual;
        };
        let hold = power_on_hold(first_run, since_start_ns, &video.current, &video.facts);
        let PowerOnHold::Reset { include, restart } = hold else {
            self.log(
                "the recovery hold at power-on finds the output auto: the usual blind recovery"
                    .to_owned(),
            );
            self.play_beep(now_ns);
            return PowerOnFire::UsualBeeped;
        };
        let marker = BootPlatform::of_model(video.facts.model).marker();
        if self.video_change.is_some() || self.interlace_change.is_some() {
            self.log(
                "the recovery hold at power-on: a change of the video output waits already"
                    .to_owned(),
            );
            self.play_beep(now_ns);
            return PowerOnFire::Done;
        }
        // The recovery ends a change that waits for a Keep, as the usual
        // recovery does.
        self.roll_back();
        if restart == RestartKind::Machine && !power::takes_request(self.run_state()) {
            self.log(
                "the recovery hold at power-on cannot restart the machine now: the usual blind recovery"
                    .to_owned(),
            );
            self.play_beep(now_ns);
            return PowerOnFire::UsualBeeped;
        }
        self.log(format!(
            "the recovery hold at power-on resets the video output: a restart of {restart:?}"
        ));
        self.outbox.send(Job::VideoOutput {
            write: VideoWrite::Recovery,
            marker,
            include,
        });
        // After the send: the write must never wait for the beep.
        self.play_beep(now_ns);
        self.video_change = Some(restart);
        PowerOnFire::Done
    }
}
