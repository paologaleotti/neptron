//! 60 Hz games on a PAL TV: the standard of the game of the run, and the
//! one-time keep prompt of its first 60 Hz picture.

use neptron_backend::{AudioSink, Clock, Display, InputSource};
use neptron_input::PadRoster;
use neptron_settings::{DISPLAY_TV_60HZ_GAMES, Level, Value};
use neptron_ui::snapshot::NoticeKind;
use neptron_video::{Monitor, Phase, RevertReason, SixtyHzGames};

use super::{PendingChange, Shell};
use crate::config::Config;
use crate::display::Detected;
use crate::pages::TV_60HZ_NOT_SHOWN;

impl<D: Display, S: AudioSink, I: InputSource + PadRoster, C: Clock + Clone> Shell<D, S, I, C> {
    /// The monitor of the game of the run when the settings want `wanted`.
    /// A TV with no answer in the global file gives a game its 50 Hz
    /// standard: only the keep prompt puts a 60 Hz picture on it first.
    pub(super) fn game_monitor(&self, wanted: Monitor) -> Monitor {
        match self.game_mhz {
            Some(game_mhz) => game_monitor(&self.detected, &self.config, wanted, game_mhz),
            None => wanted,
        }
    }

    /// Whether the game of the run asks the TV for its 60 Hz picture: the
    /// TV has no answer in the global file, and the answer 60 Hz would give
    /// the game another monitor than `wanted`.
    pub(super) fn asks_sixty_hz(&self, wanted: &Monitor) -> bool {
        let Some(game_mhz) = self.game_mhz else {
            return false;
        };
        self.config.tv_60hz_answer().is_none()
            && &self
                .detected
                .game_monitor(wanted.clone(), SixtyHzGames::Sixty, game_mhz)
                != wanted
    }

    /// Proposes the 60 Hz picture of the game under the keep prompt. The
    /// answer `60hz` waits on the list of waiting changes: a Keep writes
    /// it, and a revert takes it back.
    pub(super) fn ask_sixty_hz(&mut self, now_ns: u64) {
        if self.guard.phase() != Phase::Confirmed {
            return;
        }
        let new = Value::Text("60hz".to_owned());
        let Ok(old) = self
            .config
            .set(Level::Global, DISPLAY_TV_60HZ_GAMES, new.clone())
        else {
            return;
        };
        self.pending.push(PendingChange {
            level: Level::Global,
            key: DISPLAY_TV_60HZ_GAMES,
            old,
            new: Some(new),
        });
        self.sixty_hz_asking = true;
        self.log("guard: the first 60 Hz game on this PAL TV asks for its picture".to_owned());
        self.propose(now_ns);
    }

    /// Ends the prompt of the 60 Hz picture, after the guard took back
    /// the waiting changes: `reverted` is the reason of a revert, `None`
    /// for a Keep or safe mode. Returns true when the notice of the 60 Hz
    /// picture shows in place of the notice of the revert.
    ///
    /// A revert by the user or by the guard writes `50hz`. A superseded
    /// change writes nothing, and safe mode neither: the next 60 Hz game
    /// asks again.
    pub(super) fn sixty_hz_ended(&mut self, reverted: Option<RevertReason>) -> bool {
        if !std::mem::take(&mut self.sixty_hz_asking) {
            return false;
        }
        match reverted {
            None | Some(RevertReason::Superseded) => false,
            Some(_) => {
                let fifty = Value::Text("50hz".to_owned());
                if self
                    .config
                    .set(Level::Global, DISPLAY_TV_60HZ_GAMES, fifty.clone())
                    .is_ok()
                {
                    self.write_setting(Level::Global, DISPLAY_TV_60HZ_GAMES, Some(fifty));
                }
                self.notice(NoticeKind::Info, TV_60HZ_NOT_SHOWN.to_owned());
                true
            }
        }
    }
}

/// The monitor of a game of `game_mhz` when the settings of `config` want
/// `wanted` on the output of `detected`. A TV with no answer in the global
/// file gives the game its 50 Hz standard.
pub(super) fn game_monitor(
    detected: &Detected,
    config: &Config,
    wanted: Monitor,
    game_mhz: u32,
) -> Monitor {
    let games = config.tv_60hz_answer().unwrap_or(SixtyHzGames::Fifty);
    detected.game_monitor(wanted, games, game_mhz)
}
