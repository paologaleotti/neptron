//! The test of a controller, in the game list and in a game: the raw watch
//! of the pad, the model of the test, and its view in the snapshot.
//!
//! The pad keeps sending its events while it is watched, so the hotkeys
//! go on. The navigator ignores the device of the pad, so its A, B and
//! D-pad are test inputs and drive no menu. In a game the core is paused
//! under the quick menu: it reads no input of the test, and the session
//! holds back the buttons still held at resume. The test belongs to the
//! pad: it follows the pad when its port changes.

use neptron_backend::{AudioSink, Clock, Display, InputSource};
use neptron_input::{
    ControllerKind, GAMEPAD_DEVICE_BASE, PLAYER_PORTS, PadFacts, PadKey, PadRoster,
    PadTest as Model, TestLeave, TestStep, Watch,
};
use neptron_ui::snapshot::NoticeKind;

use super::{Shell, Stage};
use crate::controls_page::words_on_pad;
use crate::pad_test_view::{GameWord, TEST_GONE_NOTICE, TestFacts, joypad_id, test_view};
use crate::pages::fit_name;

/// The longest name of a controller on the test screen, in characters.
const TEST_NAME_MAX_CHARS: usize = 30;

/// The `RETRO_DEVICE_JOYPAD` device of libretro.
const RETRO_DEVICE_JOYPAD: u32 = 1;

/// A test of a controller that shows.
#[derive(Debug)]
pub(super) struct TestRun {
    id: u32,
    pad: PadKey,
    /// The port of the pad now. In the menus a pad moves down when another
    /// one goes away.
    port: u8,
    /// The roster changes that `port` follows.
    changes: u64,
    /// The name on screen.
    name: String,
    kind: ControllerKind,
    facts: PadFacts,
    model: Model,
    /// The words of the game for the port, in a game whose core gave
    /// input descriptors for it.
    game: Option<Vec<GameWord>>,
}

impl<D: Display, S: AudioSink, I: InputSource + PadRoster, C: Clock + Clone> Shell<D, S, I, C> {
    /// Opens the test of the pad on `port`, in the game list or in a
    /// game. It opens with the pad present and no guided mapping; else it
    /// opens nothing and returns false.
    pub(super) fn start_pad_test(&mut self, port: u8, now_ns: u64) -> bool {
        if self.mapping.is_some() || self.pad_test.is_some() || self.button_choice.is_some() {
            return false;
        }
        let roster = self.roster();
        let Some(entry) = roster.get(port).filter(|e| e.present) else {
            return false;
        };
        let key = entry.pad.key();
        let name = fit_name(&entry.pad.name, TEST_NAME_MAX_CHARS);
        let game = self.words_on_pad(port);
        let (kind, _) = self.kind_of_pad(&entry.pad);
        let facts = self.pad_facts_of(key).unwrap_or_default();
        if !self.watch_pad(Some(key)) {
            return false;
        }
        self.nav.mute(Some(pad_device(port)));
        self.next_pad_test = self.next_pad_test.wrapping_add(1);
        self.log(format!("test of {}", entry.pad.name));
        self.pad_test = Some(TestRun {
            id: self.next_pad_test,
            pad: key,
            port,
            changes: self.roster_changes(),
            name,
            kind,
            facts,
            model: Model::new(now_ns),
            game,
        });
        true
    }

    /// Follows the test for one frame, after the poll of the source: reads
    /// the watched pad, puts the view in the snapshot, and ends the test
    /// by its rules or when its pad goes away.
    pub(super) fn poll_pad_test(&mut self, now_ns: u64) {
        self.follow_test_port();
        let Some(run) = &mut self.pad_test else {
            return;
        };
        let watched = match &self.stage {
            Stage::List(list) => list.input.watched(),
            Stage::Game(game) => game.session.watched(),
            Stage::Ended => Watch::Gone,
        };
        let pad = match watched {
            Watch::Waiting => return,
            Watch::Gone => {
                self.end_pad_test();
                self.notice(NoticeKind::Info, TEST_GONE_NOTICE.to_owned());
                return;
            }
            Watch::Pad(pad) => pad,
        };
        match run.model.update(&pad, now_ns) {
            TestStep::Stay => {}
            TestStep::Leave(why) => {
                let why = match why {
                    TestLeave::Held => "A and B were held",
                    TestLeave::Idle => "no input",
                    TestLeave::TooLong => "its longest time",
                };
                self.log(format!("the test ended: {why}"));
                self.end_pad_test();
                return;
            }
        }
        let facts = TestFacts {
            id: run.id,
            player: if run.port < PLAYER_PORTS {
                run.port + 1
            } else {
                0
            },
            name: &run.name,
            kind: run.kind,
            pad: run.facts,
            game: run.game.as_deref(),
        };
        self.snap.pad_test = Some(test_view(&run.model, &facts, now_ns));
    }

    /// Finds the port of the tested pad again after a change of the roster,
    /// so the mute, the player and the words of the game follow the pad and
    /// not the port. It runs before the navigator reads the events.
    fn follow_test_port(&mut self) {
        let changes = self.roster_changes();
        let Some(pad) = self
            .pad_test
            .as_ref()
            .filter(|run| run.changes != changes)
            .map(|run| run.pad)
        else {
            return;
        };
        let roster = self.roster();
        let port = (0..).zip(roster.ports()).find_map(|(port, entry)| {
            let entry = entry.as_ref()?;
            (entry.present && entry.pad.key() == pad).then_some(port)
        });
        let game = port.and_then(|port| self.words_on_pad(port));
        let Some(run) = &mut self.pad_test else {
            return;
        };
        run.changes = changes;
        // A pad with no port went away: the watch says so.
        if let Some(port) = port.filter(|port| *port != run.port) {
            run.port = port;
            run.game = game;
            self.nav.mute(Some(pad_device(port)));
        }
    }

    fn roster_changes(&self) -> u64 {
        match &self.stage {
            Stage::List(list) => list.input.roster_changes(),
            Stage::Game(game) => game.session.input().roster_changes(),
            Stage::Ended => 0,
        }
    }

    /// Ends the test that shows: the watch ends, and the pad drives the
    /// menus again. What it holds now acts only after its release.
    pub(super) fn end_pad_test(&mut self) {
        if self.pad_test.take().is_none() {
            return;
        }
        self.snap.pad_test = None;
        self.watch_pad(None);
        self.nav.mute(None);
    }

    /// Sets the pad that the source of the stage watches. False when the
    /// stage has no source.
    pub(super) fn watch_pad(&mut self, pad: Option<PadKey>) -> bool {
        match &mut self.stage {
            Stage::List(list) => list.input.watch(pad),
            Stage::Game(game) => game.session.watch(pad),
            Stage::Ended => return false,
        }
        true
    }

    /// The words of the game for the letters of the controller on `port`,
    /// through its layout. `None` as [`Self::game_words`].
    fn words_on_pad(&self, port: u8) -> Option<Vec<GameWord>> {
        let words = self.game_words(port)?;
        Some(words_on_pad(words, &self.control_table(port)))
    }

    /// The words of the game for the letters of the game on `port`, from
    /// the input descriptors of the core. `None` in the game list, and when
    /// the core gave no descriptor of the joypad of the port.
    pub(super) fn game_words(&self, port: u8) -> Option<Vec<GameWord>> {
        let Stage::Game(game) = &self.stage else {
            return None;
        };
        let words: Vec<GameWord> = game
            .session
            .input_descriptors()
            .iter()
            .filter(|d| d.port == u32::from(port) && d.device == RETRO_DEVICE_JOYPAD)
            .filter_map(|d| {
                let letter = crate::pad_test_view::JOYPAD_LETTERS
                    .into_iter()
                    .find(|c| joypad_id(*c) == Some(d.id))?;
                Some(GameWord {
                    letter,
                    words: d.description.clone(),
                })
            })
            .collect();
        (!words.is_empty()).then_some(words)
    }
}

/// The device id of the pad on `port`.
fn pad_device(port: u8) -> u32 {
    GAMEPAD_DEVICE_BASE.saturating_add(u32::from(port))
}
