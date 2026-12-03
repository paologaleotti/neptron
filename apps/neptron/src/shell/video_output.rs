//! The video output of a Raspberry Pi 4 during a run: a pick of the
//! Output row, and the reset by the recovery hold at power-on
//! ([`crate::pi_output`]). The writer thread writes the boot file; the
//! reboot waits for its result.

use neptron_backend::{AudioSink, Clock, Display, InputSource};
use neptron_input::PadRoster;
use neptron_settings::{DISPLAY_OUTPUT, Level, Value};
use neptron_ui::snapshot::NoticeKind;

use super::Shell;
use crate::display::AUTO;
use crate::outbox::Job;
use crate::pages::Pi4Menu;
use crate::pi_output::{self, NEXT_START_NOTICE, NOT_CHANGED_NOTICE, VideoChoice};
use crate::power::{self, PowerRequest};

impl<D: Display, S: AudioSink, I: InputSource + PadRoster, C: Clock + Clone> Shell<D, S, I, C> {
    /// What the Output row needs on a Pi 4; `None` on every other machine.
    pub(super) fn pi4_menu(&self) -> Option<Pi4Menu> {
        self.pi4.map(|state| Pi4Menu {
            state,
            power: self.runtime.power,
        })
    }

    /// A pick of `name` on the Output row: on a Pi 4 a change of the value
    /// writes the boot file and restarts ([`pi_output::output_change`]).
    /// Anything else changes nothing.
    pub(super) fn choose_output(&mut self, name: &str) {
        if let Some(choice) = pi_output::output_change(self.pi4, &self.config.output(), name) {
            self.change_video_output(choice);
        }
    }

    /// Sends the boot file of `choice` to the writer thread. The setting
    /// and the reboot follow its result ([`Self::poll_video_output`]).
    /// Ignored on a machine that is no Pi 4, while a write waits, and when
    /// the run takes no reboot ([`power::takes_request`]).
    ///
    /// The Output row calls it through its intent. It is public for the
    /// tier 2 tests.
    pub fn change_video_output(&mut self, choice: VideoChoice) {
        if self.pi4.is_none()
            || self.video_change.is_some()
            || !power::takes_request(self.run_state())
        {
            return;
        }
        self.log(format!(
            "video output {} asked: the boot file gives {:?}",
            choice.setting(),
            choice.output()
        ));
        self.outbox.send(Job::PiOutput {
            output: choice.output(),
        });
        self.video_change = Some(choice);
    }

    /// Takes the result of a waiting boot file write. A written file
    /// stores the choice in `display.output` and ends the run with a
    /// reboot, also on the side in use: the run opens its connector only
    /// at a start. A file that was not written changes nothing.
    pub(super) fn poll_video_output(&mut self) {
        let Some(choice) = self.video_change else {
            return;
        };
        let Some(result) = self.outbox.output_result() else {
            return;
        };
        self.video_change = None;
        match result {
            Ok(()) => {
                self.store_output(choice);
                self.request_power(PowerRequest::Reboot);
                if self.outcome.is_none() {
                    // A display change opened its confirmation while the
                    // writer wrote: the next start takes the new output.
                    self.log("the video output changes at the next start".to_owned());
                    self.notice(NoticeKind::Info, NEXT_START_NOTICE.to_owned());
                }
            }
            Err(e) => {
                self.log(format!("the video output was not changed: {e}"));
                self.notice(NoticeKind::Warning, NOT_CHANGED_NOTICE.to_owned());
            }
        }
        self.reload_page();
    }

    /// The recovery hold at power-on on a Pi 4 in the composite state or
    /// with a named output ([`pi_output::power_on_recovery`]): the output
    /// goes back to `auto` on HDMI, with a reboot. With an HDMI display the
    /// Pi comes up on it; with none, the boot rule brings composite back.
    /// Returns false when the hold is the usual blind recovery.
    pub(super) fn power_on_recovery(&mut self, now_ns: u64) -> bool {
        let since_start_ns = self.first_run_ns.map(|start| now_ns.saturating_sub(start));
        let named = self.config.output() != AUTO;
        let takes = pi_output::power_on_recovery(
            self.pi4,
            since_start_ns.is_some(),
            since_start_ns.unwrap_or(u64::MAX),
            named,
        );
        if !takes {
            return false;
        }
        if self.video_change.is_some() {
            return true;
        }
        // The recovery ends a change that waits for a Keep, as the usual
        // recovery does.
        self.roll_back();
        if !power::takes_request(self.run_state()) {
            return false;
        }
        self.log("the recovery hold at power-on resets the video output".to_owned());
        self.play_cue();
        self.change_video_output(VideoChoice::Auto);
        true
    }

    /// Stores `choice` in `display.output` at the global level.
    fn store_output(&mut self, choice: VideoChoice) {
        let value = Value::Text(choice.setting().to_owned());
        if let Err(e) = self
            .config
            .set(Level::Global, DISPLAY_OUTPUT, value.clone())
        {
            self.log(format!("display.output is not changed in memory: {e}"));
        }
        self.write_setting(Level::Global, DISPLAY_OUTPUT, Some(value));
    }
}
