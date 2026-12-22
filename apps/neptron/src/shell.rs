//! The frontend of one run: the game list or one game, the UI over it, the
//! guard on the display, and the settings the menus write.
//!
//! One run is one process: it shows the game list, or it runs one game (a
//! core per process). A launch and the end of a game end the run with a
//! relaunch; the launcher starts the next run at once.

mod boot;
mod controls;
mod core_options;
mod frame;
mod game_controls;
mod guard_events;
mod intents;
mod mapping;
mod pad_page;
mod pad_test;
mod pair;

pub use pair::PAIR_WRITE_LOG;
pub use view::{CONFIRM_TEXT, line_rate_text};
mod picture;
mod position;
mod protocol;
mod replug;
mod screensaver;
mod sixty_hz;
mod states;
mod video_output;
mod view;

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use neptron_audio::Resampling;
use neptron_backend::{AudioSink, Clock, Display, InputSource};
use neptron_input::{Hotkey, Hotkeys, PortStates};
use neptron_input::{PadRoster, Roster};
use neptron_session::{RunRateSource, Session};
use neptron_settings::{Level, Value};
use neptron_types::{InputEvent, Modeline, Rotation, SourceGeometry, TvStandard};
use neptron_ui::screens::Screens;
use neptron_ui::{SceneCanvas, Snapshot, UiAction, UiFrame};
use neptron_video::{DisplayConfig, Guard, VideoEngine, VideoStatusText};

use crate::config::Config;
use crate::display::Detected;
use crate::library::Library;
use crate::nav::Navigator;
use crate::outbox::Outbox;
use crate::paths::Paths;
use crate::presets::Presets;
use crate::relaunch::{GameRef, NextRun};

pub use boot::{BootError, Booted};

/// The source of the menus: the 320x240 canvas at 60 Hz, 4:3. The engine
/// picks the menu's mode for it with the same policy and validator as for
/// a game.
pub const MENU_SOURCE: SourceGeometry = SourceGeometry {
    width: 320,
    height: 240,
    refresh_mhz: 60_000,
    aspect_milli: 1_333,
    interlaced: false,
    rotation: Rotation::R0,
};

/// The frame time the loop waits for itself when no flip paces it (the
/// output is off, or the display failed), in nanoseconds: one frame at
/// 60 Hz.
pub const UNPACED_FRAME_NS: u64 = 16_666_667;

/// The lines the control protocol's log keeps.
const LOG_LINES: usize = 64;

/// The display, audio, input and clock of a run.
#[derive(Debug)]
pub struct Devices<D, S, I, C> {
    /// The display.
    pub display: D,
    /// The audio sink.
    pub audio: S,
    /// The input source.
    pub input: I,
    /// The clock. Clones share one time.
    pub clock: C,
}

/// What the backend decides about a run.
pub struct Runtime {
    /// Where the session takes the run rate of the audio.
    pub run_rate: RunRateSource,
    /// The resampler.
    pub resampling: Resampling,
    /// Waits until a time of the clock, in nanoseconds. It paces the loop
    /// while no flip does.
    pub pace: Box<dyn FnMut(u64)>,
    /// Set when the run must end as a quit: SIGTERM, SIGINT, or a closed
    /// window. `None` for a run that only ends by itself.
    pub quit: Option<Arc<AtomicBool>>,
    /// The log of the run off the frame thread; `None` keeps the lines in
    /// the protocol log only.
    pub log: Option<crate::logbook::LogLines>,
    /// The name of the output, for the display panel and the guard record.
    pub output: String,
    /// The card of the output, such as `card1`, when the backend names
    /// one. Two cards can each have a connector of one name: only the
    /// connector of this card gives the EDID and the replug reads.
    pub card: Option<String>,
    /// The `subconnector` property of the output, when the backend reads
    /// one: `VGA` names a DAC behind a DisplayPort connector.
    pub subconnector: Option<String>,
    /// The backend drives a connector of a DRM card: a KMS run. False for
    /// the desktop window and a test backend with no display hardware: no
    /// tube can be on them, so they keep the 15 kHz safe start with no
    /// Screen type (`docs/spec/tube-choice.md`, section 3).
    pub drives_wire: bool,
    /// The forced probe of the output, when the backend has one. The
    /// display watch owns it and runs it on its own thread, after the
    /// status of the output changed
    /// ([`crate::display_watch::ProbeRule`]).
    pub probe: Option<Box<dyn neptron_kms::ConnectorProbe>>,
    /// The TV standards of the output, as the backend reads its `TV mode`
    /// property: `None` when it has none (HDMI, VGA, a window). With the
    /// property, every mode of the run comes from a TV profile.
    pub tv_standards: Option<Vec<TvStandard>>,
    /// What the backend could not open, as notices for the player: a run
    /// goes on with no sound or no gamepad.
    pub notices: Vec<String>,
    /// What the import of `neptron.toml` found before the backend opened
    /// ([`crate::prestart::prepare`]): its problems and log lines.
    pub boot_file: crate::boot_file::Imported,
    /// Lines for the log of the run from before the run: why the relaunch
    /// file was refused ([`crate::relaunch::Taken::refused`]).
    pub start_log: Vec<String>,
    /// The playback devices the audio backend listed at start, as the
    /// options of the audio output row after `auto`.
    pub audio_outputs: Vec<neptron_audio::OutputDevice>,
    /// True when the launcher carries out a reboot or a power-off
    /// ([`crate::power::POWER_ENV`]). Else the rows of the Machine panel
    /// are disabled.
    pub power: bool,
    /// The game frames for the watchdog of the launcher
    /// ([`crate::heartbeat`]). With no heartbeat thread nobody reads it.
    pub pulse: crate::heartbeat::Pulse,
    /// The launcher killed the run before, which hung with a display
    /// change that waited for a Keep ([`crate::heartbeat::PROMPT_HUNG_ENV`]).
    /// The start continues the boot, on the revert target of the change,
    /// with a notice.
    pub prompt_hung: bool,
    /// The systems and cores of the run. `None` takes the ones built into
    /// the binary; a test gives a test system.
    pub catalog: Option<neptron_library::Catalog>,
    /// The machine class for the defaults of the core files. `None`: the
    /// boot detects it from the GPU ([`crate::machine::detect`]); a test
    /// gives one.
    pub machine: Option<neptron_library::MachineClass>,
    /// What the Video output row needs. `None` makes the row read-only: a run
    /// with no connector of its own, such as a desktop window.
    pub video: Option<crate::video_start::RunVideo>,
    /// The tone devices of the beep of the recovery hold, such as the PC
    /// speaker. `None` beeps on the sound card only.
    pub tones: Option<crate::beep::ToneSource>,
    /// What the start read about the video output, for the control request
    /// `output`. `None`: a run with no connector of its own, such as a
    /// desktop window.
    pub video_output: Option<crate::output_report::StartOutput>,
    /// The version of NEPTRON for the home title: [`crate::VERSION`] in a
    /// product run. A test gives a fixed one, so a new release changes no
    /// golden picture.
    pub version: &'static str,
}

/// How a run ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Start the next run at once with this relaunch file.
    Relaunch(NextRun),
    /// Stop: the user closed the window.
    Quit,
    /// Stop, and ask the launcher to reboot the machine.
    Reboot,
    /// Stop, and ask the launcher to turn the machine off.
    PowerOff,
}

/// The input of a run with the events of the control protocol added: the
/// session polls one source, so the protocol's events must come through
/// it.
#[derive(Debug)]
pub struct ControlInput<I> {
    inner: I,
    queue: Rc<RefCell<VecDeque<(u64, InputEvent)>>>,
    frame: Rc<Cell<u64>>,
}

/// The frontend of one run.
pub struct Shell<D: Display, S: AudioSink, I: InputSource + PadRoster, C: Clock + Clone> {
    paths: Paths,
    config: Config,
    presets: Presets,
    detected: Detected,
    safe: DisplayConfig,
    library: Library,
    guard: Guard,
    /// The reader of the connectors for another monitor, `None` when its
    /// thread did not start. It comes before `stage`, so a drop stops and
    /// joins its thread before the display goes: the probe of the thread
    /// holds a second descriptor of the display, and with it the DRM
    /// master.
    display_watch: Option<crate::display_watch::DisplayWatch>,
    stage: Stage<D, S, I, C>,
    clock: C,
    runtime: Runtime,
    screens: Screens,
    ui: UiFrame,
    canvas: SceneCanvas,
    /// The canvas of the other form, kept after the first change of form,
    /// so a later change makes no new buffer.
    spare_canvas: Option<SceneCanvas>,
    snap: Snapshot,
    nav: Navigator,
    actions: Vec<UiAction>,
    events: Vec<InputEvent>,
    outbox: Outbox,
    pending: Vec<PendingChange>,
    status_text: VideoStatusText,
    shown_mode: Option<Modeline>,
    shown_safe: bool,
    now_ns: u64,
    menu_hotkey: bool,
    picture_notice: PictureNotice,
    /// When the notices of a slow game show.
    speed_notices: crate::speed_notice::SpeedNotices,
    /// The last speed notice of each cause (`speed_notice::cause_slot`),
    /// which the player may not have seen yet: a new one of that cause
    /// replaces its text while it waits.
    speed_notice_ids: [Option<neptron_ui::snapshot::NoticeId>; crate::speed_notice::SPEED_CAUSES],
    /// The keep of the batch of intents in work.
    keep_batch: pair::KeepBatch,
    /// The request of the picture answers of the loaded page, if it shows
    /// the picture rows.
    page_ask: Option<neptron_video::AnswerRequest>,
    /// The picture position screen on show: its level and whether the
    /// last press stopped at a limit.
    picture_edit: Option<position::PictureEdit>,
    /// The requests of the keep prompt in a game, with their levels
    /// (`Self::keep_requests`).
    keep_asks: Vec<(Level, neptron_video::AnswerRequest)>,
    /// The last settled picture answers of a page, which it shows while
    /// its new answers are in work.
    last_answers: Option<(neptron_ui::snapshot::PageId, neptron_video::PictureChoices)>,
    /// The one-time notices shown already, as the notices file holds them.
    shown_notices: crate::notices::ShownNotices,
    /// The pad notices of this power cycle and the silent pad rule.
    pad_notes: crate::pad_notes::PadNotes,
    /// The controller layouts of the player, as the file holds them.
    pad_maps: crate::pad_maps::PadMapsFile,
    /// The controllers whose kind NEPTRON knows.
    controllers: Vec<neptron_input::ListedController>,
    /// The layouts of the games of each system.
    layouts: Vec<neptron_input::SystemLayouts>,
    /// The pad of the head of the page of a controller in the snapshot.
    head_pad: Option<pad_page::HeadPad>,
    /// The mapping that runs, in the game list.
    mapping: Option<mapping::MappingRun>,
    /// The next poll of the input source in the game list reads a pad with
    /// another map, or again after a capture.
    pads_reread: bool,
    /// The id of the last mapping.
    next_mapping: u32,
    /// The test of a controller that shows.
    pad_test: Option<pad_test::TestRun>,
    /// The id of the last test of a controller.
    next_pad_test: u32,
    /// The change of the button of an action of the game that runs.
    button_choice: Option<game_controls::ButtonChoice>,
    /// The overrides of the game when the quick menu opened, while it is
    /// open: the keep prompt moves what changed since.
    visit_overrides: Option<neptron_input::LetterOverrides>,
    /// The moves of buttons that the writer thread did not answer yet.
    button_moves: crate::button_moves::ButtonMoves,
    /// The notices of the input source of the frame, a buffer made at the
    /// start.
    input_notices: Vec<neptron_input::InputNotice>,
    next_notice: u32,
    /// The notice that asks whether to start an arcade game that cannot be
    /// checked, and that game.
    unchecked_launch: Option<(neptron_ui::snapshot::NoticeId, neptron_ui::snapshot::GameId)>,
    /// The notice that asks whether to restart the game after a change of
    /// a core option that needs a restart.
    restart_notice: Option<neptron_ui::snapshot::NoticeId>,
    /// The values of shown options that the files of the player offer,
    /// read at the boot ([`crate::bios_offers::read`]).
    offers: neptron_library::Offers,
    /// The [`Library::bios_changes`] of the BIOS files page on show: a new
    /// survey loads the page again.
    bios_seen: u64,
    frame: Rc<Cell<u64>>,
    control_queue: Rc<RefCell<VecDeque<(u64, InputEvent)>>>,
    log: VecDeque<String>,
    /// The connector and the monitor of this run, the place of the guard
    /// record.
    here: crate::record::Place,
    /// The last known good of every place in the guard record, as the
    /// last write left them.
    places: Vec<crate::record::PlaceEntry>,
    /// The format of the share partition that the storage script offers
    /// at this boot.
    share_offer: Option<crate::storage::FormatOffer>,
    format_request: FormatRequest,
    /// The reader of the network status, `None` when its thread did not
    /// start.
    network: Option<crate::network::NetworkWatch>,
    /// The last network status the reader gave, `None` before its first,
    /// `Unknown` when the reader did not start.
    network_info: Option<crate::network::NetworkInfo>,
    /// The time of the next read while the Network panel is open, in
    /// nanoseconds of the clock.
    network_next_ns: u64,
    /// The time of the next read while the Network panel is closed, for
    /// the collision of the name, in nanoseconds of the clock.
    name_next_ns: u64,
    /// The name of the machine as the last read gave it.
    name_info: crate::network::NameInfo,
    /// The notices of the name shown in this run: the refused setting and
    /// the collision show once in each run.
    name_notices: NameNotices,
    /// True when the Network panel was the screen on show in the last
    /// frame.
    network_shown: bool,
    /// The reads asked for since the start.
    network_requests: u64,
    /// The builds of the Network page since the start.
    network_builds: u64,
    /// The decision on the reads of the display watch.
    replug: crate::display_watch::ReplugFilter,
    /// The time of the next read of the connectors, in nanoseconds of the
    /// clock.
    display_next_ns: u64,
    /// The roster counter of the input source at the last check.
    pad_changes: u64,
    screensaver: screensaver::Screensaver,
    /// The rate of the game of this run at its launch, in millihertz.
    /// `None` in the game list. It decides the TV standard of the game.
    game_mhz: Option<u32>,
    /// True while the keep prompt of the first 60 Hz picture on a PAL TV
    /// is open.
    sixty_hz_asking: bool,
    /// The start of the run on the clock, in nanoseconds, when it is the
    /// first run of a boot; `None` for a relaunch.
    first_run_ns: Option<u64>,
    /// The restart of a pick of the Video output row whose files the writer
    /// thread writes; the restart waits for its result.
    video_change: Option<crate::video_output::RestartKind>,
    /// The value of the Interlace row whose write to `[video]` waits for
    /// the writer thread.
    interlace_change: Option<bool>,
    /// The beep of the recovery hold at power-on: one at a time, and the
    /// owner of its tone thread.
    beeper: crate::beep::Beeper,
    /// True while a fire of the blind recovery that beeped runs the usual
    /// recovery: the beep is its sound, so no cue plays.
    cue_muted: bool,
    /// The Video output row, from [`Runtime::video`]; `None` keeps it read-only.
    video_menu: Option<crate::pages::VideoMenu>,
    outcome: Option<Outcome>,
}

/// The notices of the name of the machine shown in this run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct NameNotices {
    /// The notice of a custom name that is not valid.
    refused: bool,
    /// The notice of a collision.
    conflict: bool,
}

/// Where the format request of this run is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FormatRequest {
    /// None was asked for.
    None,
    /// The writer thread has the request file; the reboot waits for its
    /// result.
    Waiting,
    /// The request file was not written: nothing is formatted, and the row
    /// stays disabled in this run.
    Failed,
    /// The request file is written, but the run took no reboot: the next
    /// start formats, and the row stays disabled in this run.
    Written,
}

/// What the run shows.
enum Stage<D: Display, S: AudioSink, I: InputSource, C: Clock> {
    /// The menus with no game: the app drives the engine and the input.
    List(Box<ListStage<D, S, I>>),
    /// One game: the session drives the engine and the input.
    Game(Box<GameStage<D, S, I, C>>),
    /// The game ended; the run ends with this frame.
    Ended,
}

struct ListStage<D: Display, S: AudioSink, I: InputSource> {
    engine: VideoEngine<D>,
    input: ControlInput<I>,
    audio: S,
    ports: PortStates,
    hotkeys: Hotkeys,
    fired: Vec<Hotkey>,
}

struct GameStage<D: Display, S: AudioSink, I: InputSource, C: Clock> {
    session: Session<D, S, ControlInput<I>, C>,
    reference: GameRef,
    core: String,
    /// The name of the analog pad of the core in the menus (`pad_device`),
    /// or `None` for a core with none: the Controller row of the quick
    /// menu is then disabled.
    pad_name: Option<String>,
    /// The number of each disc for the Disc page, the first disc first.
    /// Empty for a game that is not a disc game.
    disc_numbers: Vec<u8>,
    /// The slots as the pages last showed them: a change loads the page
    /// on show again.
    states_seen: Option<neptron_session::StateSlots>,
    /// The notice of the resume at launch was given, or there is none.
    resume_told: bool,
    /// The low space notice was given in this game.
    low_space_said: bool,
    /// The notice of saves kept inside was given in this game.
    saves_inside_said: bool,
    /// The notice of a restored save was given in this game.
    restored_said: bool,
}

/// When the picture notice of a game shows.
#[derive(Debug, Clone, Copy, PartialEq)]
enum PictureNotice {
    /// At the first picture of the game.
    Launch,
    /// After a change of the picture mode or the refresh choice in the
    /// game, when the engine has the picture of the new settings on screen
    /// (`VideoEngine::settled`): the notice shows if that picture differs
    /// from the one with the hash `before` (`proposal_hash`). A slow
    /// modeset only makes the wait longer.
    AfterChange {
        /// The hash of the proposal before the change.
        before: u64,
    },
    /// Shown; nothing waits.
    Shown,
}

impl PictureNotice {
    /// The state after a change of the picture mode or refresh choice,
    /// with the current proposal `current`.
    fn after_change(current: u64) -> Self {
        Self::AfterChange { before: current }
    }

    /// One frame with the proposal `current` on screen, `settled` when the
    /// engine placed it for its current inputs: the next state, and
    /// whether the notice shows now.
    fn step(self, current: u64, settled: bool) -> (Self, bool) {
        match self {
            Self::Shown => (Self::Shown, false),
            Self::Launch => (Self::Shown, true),
            Self::AfterChange { .. } if !settled => (self, false),
            Self::AfterChange { before } => (Self::Shown, before != current),
        }
    }
}

/// The decisions of the picture answers that one frame makes for a page
/// that waits for them. One decision takes about 0.15 ms on the
/// development machine and an estimated 2 to 3 ms on a Raspberry Pi 3
/// (about 15 times slower); two stay inside the 8 ms that the frame thread
/// gives to work of its own. A cold page of Settings > Display (eleven
/// sources, about 100 decisions) then takes about 50 frames.
pub(crate) const PICTURE_DECISIONS_PER_FRAME: usize = 2;

/// The hash of a proposal, to tell a new picture from the one before a
/// change.
fn proposal_hash(proposal: &neptron_video::Proposal) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::hash::DefaultHasher::new();
    proposal.hash(&mut hasher);
    hasher.finish()
}

/// A display setting that is in memory and on screen, and waits for the
/// confirmation before it reaches its file.
#[derive(Debug, Clone, PartialEq)]
struct PendingChange {
    level: Level,
    key: &'static str,
    old: Option<Value>,
    new: Option<Value>,
}

impl<I: InputSource> ControlInput<I> {
    /// `inner` with the events of `queue` added at their frame.
    fn new(
        inner: I,
        queue: Rc<RefCell<VecDeque<(u64, InputEvent)>>>,
        frame: Rc<Cell<u64>>,
    ) -> Self {
        Self {
            inner,
            queue,
            frame,
        }
    }
}

impl<I: InputSource> InputSource for ControlInput<I> {
    fn poll(&mut self, out: &mut Vec<InputEvent>) {
        self.inner.poll(out);
        let frame = self.frame.get();
        let mut queue = self.queue.borrow_mut();
        while queue.front().is_some_and(|(at, _)| *at <= frame) {
            if let Some((_, event)) = queue.pop_front() {
                out.push(event);
            }
        }
    }
}

impl<I: PadRoster> PadRoster for ControlInput<I> {
    fn roster(&self) -> Roster {
        self.inner.roster()
    }

    fn roster_changes(&self) -> u64 {
        self.inner.roster_changes()
    }

    fn take_notices(&self, out: &mut Vec<neptron_input::InputNotice>) {
        self.inner.take_notices(out);
    }

    fn activity(&self) -> neptron_input::PadActivity {
        self.inner.activity()
    }

    fn set_player_maps(&mut self, maps: &neptron_input::PlayerMaps) {
        self.inner.set_player_maps(maps);
    }

    fn capture(&mut self, pad: Option<neptron_input::PadKey>) {
        self.inner.capture(pad);
    }

    fn captured(&self) -> neptron_input::Capture {
        self.inner.captured()
    }

    fn watch(&mut self, pad: Option<neptron_input::PadKey>) {
        self.inner.watch(pad);
    }

    fn watched(&self) -> neptron_input::Watch {
        self.inner.watched()
    }

    fn pad_map(&self, pad: neptron_input::PadKey) -> Option<neptron_input::PadMap> {
        self.inner.pad_map(pad)
    }

    fn pad_facts(&self, pad: neptron_input::PadKey) -> Option<neptron_input::PadFacts> {
        self.inner.pad_facts(pad)
    }

    fn set_shoulder_triggers(&mut self, on: bool) {
        self.inner.set_shoulder_triggers(on);
    }
}

impl<D: Display, S: AudioSink, I: InputSource + PadRoster, C: Clock + Clone> Shell<D, S, I, C> {
    /// Runs frames until the run ends.
    pub fn run(&mut self) -> Outcome {
        loop {
            if let Some(outcome) = self.step() {
                return outcome;
            }
        }
    }

    /// The pad on each port of the input source now.
    pub fn roster(&self) -> Roster {
        match &self.stage {
            Stage::List(list) => list.input.roster(),
            Stage::Game(game) => game.session.input().roster(),
            Stage::Ended => Roster::new(),
        }
    }

    /// The time of the last frame, in nanoseconds of the clock.
    pub fn now_ns(&self) -> u64 {
        self.now_ns
    }

    /// The frame counter: frames run since the start.
    pub fn frame(&self) -> u64 {
        self.frame.get()
    }

    /// The snapshot the UI showed last.
    pub fn snapshot(&self) -> &Snapshot {
        &self.snap
    }

    /// The UI frame of the last frame: its scene, its tree, its intents.
    pub fn ui(&self) -> &UiFrame {
        &self.ui
    }

    /// The canvas of the UI: the pixels of the last scene drawn, and how
    /// many scenes it drew.
    pub fn canvas(&self) -> &SceneCanvas {
        &self.canvas
    }

    /// The guard.
    pub fn guard(&self) -> &Guard {
        &self.guard
    }

    /// The guard place of the run: the connector and the identity of the
    /// monitor that the guard record keys its last known good by.
    pub fn guard_place(&self) -> &crate::record::Place {
        &self.here
    }

    /// The reads of the network status asked for, and the builds of the
    /// Network page, since the start: they stay still while the panel is
    /// closed.
    pub fn network_counts(&self) -> (u64, u64) {
        (self.network_requests, self.network_builds)
    }

    /// The library.
    pub fn library(&self) -> &Library {
        &self.library
    }

    /// The folders of the run.
    pub fn paths(&self) -> &Paths {
        &self.paths
    }

    /// The settings of the run.
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// True while a game runs.
    pub fn in_game(&self) -> bool {
        matches!(self.stage, Stage::Game(_))
    }

    /// The volume of the running game's audio, in percent. `None` with no
    /// game, or after its audio was lost.
    pub fn game_volume_percent(&self) -> Option<u32> {
        match &self.stage {
            Stage::Game(game) => game.session.volume_percent(),
            _ => None,
        }
    }

    /// The RetroPad state of each port after the last frame: what the
    /// menus read. In a game the core reads it through [`Self::controls`].
    /// `None` after the end.
    pub fn ports(&self) -> Option<&PortStates> {
        match &self.stage {
            Stage::List(list) => Some(&list.ports),
            Stage::Game(game) => Some(game.session.ports()),
            Stage::Ended => None,
        }
    }

    /// What the letters of the controller on `port` are in the running
    /// game. `None` with no game, and for a port that no player has.
    pub fn controls(&self, port: usize) -> Option<neptron_input::ControlTable> {
        match &self.stage {
            Stage::Game(game) => game.session.controls(port),
            Stage::List(_) | Stage::Ended => None,
        }
    }

    /// The device that each core port got at the load of the game: the
    /// analog pad of the core or the joypad. `None` with no game.
    pub fn port_devices(&self) -> Option<[u32; neptron_session::CORE_PORTS]> {
        match &self.stage {
            Stage::Game(game) => Some(game.session.host().port_devices()),
            _ => None,
        }
    }

    /// The value that the core gets for its option `key` now, as
    /// `GET_VARIABLE` answers it. `None` with no game or for a key the core
    /// does not declare.
    pub fn core_option(&self, key: &str) -> Option<String> {
        match &self.stage {
            Stage::Game(game) => game
                .session
                .host()
                .options()
                .iter()
                .find(|o| o.key() == key)
                .map(|o| o.value().to_owned()),
            _ => None,
        }
    }

    /// The lines that the core logged in the last call into it, as the
    /// texts of its log interface.
    pub fn core_log(&self) -> Vec<String> {
        match &self.stage {
            Stage::Game(game) => game
                .session
                .core_logs()
                .iter()
                .filter(|r| r.source == neptron_session::LogSource::Core)
                .map(|r| r.text.clone())
                .collect(),
            _ => Vec::new(),
        }
    }

    /// True while the session of the game is paused under the quick menu.
    pub fn paused(&self) -> bool {
        matches!(&self.stage, Stage::Game(g) if g.session.paused())
    }

    /// The counters of the audio pipeline of the game. `None` in the game
    /// list and after the audio was lost.
    pub fn audio_stats(&self) -> Option<neptron_audio::AudioStats> {
        match &self.stage {
            Stage::Game(game) => game.session.audio_stats().copied(),
            _ => None,
        }
    }

    /// The counters of the session of the game. `None` in the game list.
    pub fn session_counters(&self) -> Option<neptron_session::Counters> {
        match &self.stage {
            Stage::Game(game) => Some(*game.session.counters()),
            _ => None,
        }
    }

    /// What the start read about the video output of the run.
    pub fn output_start(&self) -> Option<&crate::output_report::StartOutput> {
        self.runtime.video_output.as_ref()
    }

    /// The video engine: the mode on screen and the trace.
    pub fn engine(&self) -> Option<&VideoEngine<D>> {
        match &self.stage {
            Stage::List(list) => Some(&list.engine),
            Stage::Game(game) => Some(game.session.video()),
            Stage::Ended => None,
        }
    }

    /// Ends the run off the frame loop: every queued write reaches its
    /// file, then the tone thread of a beep is joined. Returns the writes
    /// that failed and the problems of the beep on the tone devices. The
    /// end is clean, so the guard record clears its run marker first.
    pub fn finish(mut self) -> Vec<String> {
        // The writes below (the guard record, the last save RAM flush, the
        // outbox) can take longer than the watchdog waits.
        self.runtime.pulse.leave_game();
        if let Some(record) = self.guard.close_run().save {
            self.save_record(record);
        }
        // The probe of the watch holds a second descriptor of the display,
        // and with it the DRM master: the thread ends before the display
        // goes with `stage`. The join waits for at most one probe.
        self.display_watch = None;
        let mut messages = Vec::new();
        if let Stage::Game(game) = std::mem::replace(&mut self.stage, Stage::Ended) {
            let report = game.session.quit();
            self.log(intents::frame_times_line(&report.frame_times));
            if let Some(text) = intents::lost_save(&report) {
                messages.push(text);
            }
        }
        // The other fields drop at the end of this function, after the
        // joins: the sound sink of the game list stays open until the tone
        // thread ends, so the end of the run does not cut the beep on the
        // sound card first.
        let Self { outbox, beeper, .. } = self;
        // The writes of a recovery reach their files before the run waits
        // for the rest of its beep.
        messages.extend(outbox.finish());
        messages.extend(beeper.finish());
        messages
    }

    /// Adds a line to the log of the control protocol, and queues it for
    /// the log of the run. The frame thread never writes it itself.
    fn log(&mut self, line: String) {
        if let Some(log) = &self.runtime.log {
            log.send(format!("neptron: {line}"));
        }
        if self.log.len() == LOG_LINES {
            self.log.pop_front();
        }
        self.log.push_back(line);
    }
}

#[cfg(test)]
mod picture_notice_tests {
    use super::*;

    /// After a change, the notice waits for the picture of the new
    /// settings, however many frames the modeset takes; the same picture
    /// shows no notice and stops the wait.
    #[test]
    fn a_change_waits_for_its_picture_and_shows_only_a_new_one() {
        let mut state = PictureNotice::after_change(7);
        for _ in 0..1_000 {
            let (next, show) = state.step(7, false);
            assert!(!show);
            state = next;
        }
        assert_eq!(state.step(7, true), (PictureNotice::Shown, false));
        assert_eq!(state.step(8, true), (PictureNotice::Shown, true));
        assert_eq!(
            PictureNotice::Shown.step(9, true),
            (PictureNotice::Shown, false)
        );
        assert_eq!(
            PictureNotice::Launch.step(1, false),
            (PictureNotice::Shown, true)
        );
    }
}
