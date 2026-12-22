//! The mapping of a controller in the game list: its kind, the capture of
//! the pad, the prompts, the questions, the trial of the new map, and the
//! keep or the cancel; and the reset of a map of the player.
//!
//! The mapping runs only in the game list: there the app owns the input
//! source. In a game the session owns it, and the page of a controller is
//! read only.

use neptron_backend::{AudioSink, Clock, Display, InputSource};
use neptron_input::{
    Capture, ControllerKind, Guided, GuidedMapping, GuidedNote, KindSource, MAX_RAW_BUTTONS,
    MENU_CONTROLS, PLAYER_PORTS, PadFacts, PadKey, PadMap, PadRoster, PadTest as Model, PlayerMap,
    Prompt, Watch,
};
use neptron_types::Control;
use neptron_ui::snapshot::{
    DrawKind, LineTone, MappingId, MappingStage, NoticeKind, PadDrawing, PadMapping, PadTestLine,
};

use super::{Shell, Stage};
use crate::outbox::Job;
use crate::pad_map_view as texts;
use crate::pad_page::{self, MAPPING_NAME_MAX_CHARS};
use crate::pad_test_view::{
    LAST_LABEL, NOTE_LABEL, draw_kind, input_text, kind_of_draw, last_line, live_drawing,
};
use crate::pages::fit_name;

/// How long a question of the mapping waits for the player, and how long
/// the trial of a new map waits for an input of its pad, in nanoseconds.
/// With no answer the old map comes back.
pub const MAP_REVIEW_TIMEOUT_NS: u64 = 15_000_000_000;

/// The longest trial of a new map, in nanoseconds. Each input of the pad
/// starts [`MAP_REVIEW_TIMEOUT_NS`] again, so an input that chatters could
/// else hold a map that cannot answer.
pub const MAP_TRIAL_TOTAL_NS: u64 = 300_000_000_000;

/// The controls that the menus read beside [`MENU_CONTROLS`]: the menu
/// button and the left stick, which moves as the D-pad.
const MENU_EXTRAS: [Control; 3] = [Control::X, Control::LeftX, Control::LeftY];

const NANOS_PER_SECOND: u64 = 1_000_000_000;

/// What the kind picker says of a kind that NEPTRON proposes.
const PROPOSED: &str = "Proposed";
/// What the kind picker says of the kind of the controller.
const IN_USE: &str = "In use";

/// The notice of a pad that goes away while it is mapped.
const GONE_NOTICE: &str = "The controller went away. Its layout did not change.";

/// A mapping that runs.
#[derive(Debug)]
pub(super) struct MappingRun {
    id: u32,
    key: PadKey,
    name: String,
    /// The player of the pad, from 1; 0 for a pad that only drives the
    /// menus.
    player: u8,
    kind: ControllerKind,
    facts: PadFacts,
    /// The map that the change started from.
    base: PlayerMap,
    /// The pad reads its known map: the first change moves the whole pad
    /// to a map of raw inputs.
    from_known: bool,
    /// The input of the control before its change, as the screen names it.
    now: String,
    task: Task,
    stage: RunStage,
    /// What the snapshot shows, so a frame that changes nothing on screen
    /// builds no text.
    shown: Option<Shown>,
}

/// What the player maps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Task {
    /// The kind alone.
    Kind,
    /// Every control of the kind.
    Full,
    /// The controls that a map lacks for the menus.
    Missing,
    /// One control.
    Change(Control),
}

#[derive(Debug)]
enum RunStage {
    /// The kind picker. The pads drive it as any menu, so it has no limit
    /// of time.
    Kind,
    /// The source captures the pad, and the guided mapping reads it.
    Capture(Box<GuidedMapping>),
    /// The map is done, and an input of the pad is still down: a step
    /// skipped by a hold ends so. If the new map read the pad now, that
    /// input would answer the next screen. So the capture goes on until
    /// the pad is neutral.
    Settling {
        guided: Box<GuidedMapping>,
        map: PlayerMap,
        deadline_ns: u64,
    },
    /// The new input drives another control already, and `map` has the two
    /// inputs swapped. The old map reads the pad.
    Shared { map: PlayerMap, deadline_ns: u64 },
    /// The map lacks a control of the menus. The old map reads the pad.
    Incomplete { map: PlayerMap, deadline_ns: u64 },
    /// The new map reads the pad until the player answers or gives no
    /// input.
    Trial {
        map: PlayerMap,
        model: Box<Model>,
        started_ns: u64,
    },
}

/// The part of the snapshot of a mapping that changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shown {
    Prompt(Prompt),
    /// The seconds before the old map comes back.
    Left(u64),
    /// The pad must be released, with these seconds left.
    Release(u64),
}

/// What a frame of the mapping does.
enum Next {
    Show(Shown),
    /// The trial goes on, with this time left in nanoseconds.
    Live(u64),
    Done(PlayerMap),
    Settled(PlayerMap),
    Gone,
    TimedOut,
}

impl<D: Display, S: AudioSink, I: InputSource + PadRoster, C: Clock + Clone> Shell<D, S, I, C> {
    /// Opens the kind picker for the pad `key`. With `then_map` the choice
    /// of a kind starts the guided mapping. Like every start of this file
    /// it works only in the game list, with the pad present, one mapping
    /// at a time, and with a file of layouts that can be written; else it
    /// starts nothing and returns false.
    pub(super) fn start_kind(&mut self, key: PadKey, then_map: bool) -> bool {
        let Some((mut run, source)) = self.new_mapping(key) else {
            return false;
        };
        run.task = if then_map { Task::Full } else { Task::Kind };
        let note = if then_map || source == KindSource::Proposed {
            PROPOSED
        } else {
            IN_USE
        };
        let focus = draw_kind(run.kind);
        let mut view = run.view(MappingStage::Kind { focus, note }, 0);
        view.drawing = texts::map_drawing(ControllerKind::Other, &run.base, run.buttons());
        view.drawing.kind = focus;
        self.snap.pad_mapping = Some(view);
        self.mapping = Some(run);
        true
    }

    /// Starts the guided mapping of the pad `key`.
    pub(super) fn start_mapping(&mut self, key: PadKey) -> bool {
        let Some((mut run, _)) = self.new_mapping(key) else {
            return false;
        };
        run.task = Task::Full;
        self.log(format!("guided mapping of {}", run.name));
        let guided = GuidedMapping::new(run.kind);
        self.mapping = Some(run);
        self.capture_with(guided);
        true
    }

    /// Starts the change of the input of `control` on the pad `key`.
    pub(super) fn start_change(&mut self, key: PadKey, control: Control) -> bool {
        let Some((mut run, _)) = self.new_mapping(key) else {
            return false;
        };
        let Some(map) = self.pad_map_of(key) else {
            return false;
        };
        let Some(base) = pad_page::base_map(&map, &run.facts) else {
            return false;
        };
        run.base = base;
        run.from_known = matches!(map, PadMap::Known);
        run.now = texts::now_text(input_text(control, &map, &run.facts).as_deref());
        run.task = Task::Change(control);
        self.mapping = Some(run);
        self.capture_with(GuidedMapping::single(control, base));
        true
    }

    /// Starts the mapping of the controls that the stored map of the pad
    /// `key` lacks for the menus. Its other controls keep their inputs.
    pub(super) fn start_missing(&mut self, key: PadKey) -> bool {
        let Some((mut run, _)) = self.new_mapping(key) else {
            return false;
        };
        let Some(stored) = self.fitted_map(key) else {
            return false;
        };
        run.base = stored;
        run.task = Task::Missing;
        let guided = GuidedMapping::missing(run.kind, stored);
        self.mapping = Some(run);
        self.capture_with(guided);
        true
    }

    /// A mapping of the pad `key` before its first stage, and the source of
    /// the kind.
    fn new_mapping(&mut self, key: PadKey) -> Option<(MappingRun, KindSource)> {
        let list = matches!(self.stage, Stage::List(_));
        if self.mapping.is_some() || self.pad_maps.locked().is_some() || !list {
            return None;
        }
        let roster = self.roster();
        let (port, entry) = (0u8..).zip(roster.ports()).find_map(|(port, entry)| {
            let entry = entry.as_ref()?;
            (entry.present && entry.pad.key() == key).then_some((port, entry))
        })?;
        let (kind, source) = self.kind_of_pad(&entry.pad);
        self.next_mapping = self.next_mapping.wrapping_add(1);
        let run = MappingRun {
            id: self.next_mapping,
            key,
            name: fit_name(&entry.pad.name, MAPPING_NAME_MAX_CHARS),
            player: if port < PLAYER_PORTS { port + 1 } else { 0 },
            kind,
            facts: self.pad_facts_of(key).unwrap_or_default(),
            base: PlayerMap::new(),
            from_known: false,
            now: String::new(),
            task: Task::Full,
            stage: RunStage::Kind,
            shown: None,
        };
        Some((run, source))
    }

    /// Reads the pad of the mapping with `guided` from the next poll. The
    /// maps of the file read every pad again: a trial can end here.
    fn capture_with(&mut self, guided: GuidedMapping) {
        let (Some(run), Stage::List(list)) = (&mut self.mapping, &mut self.stage) else {
            return;
        };
        self.pads_reread = true;
        list.input.watch(None);
        list.input.set_player_maps(self.pad_maps.maps());
        list.input.capture(Some(run.key));
        run.stage = RunStage::Capture(Box::new(guided));
        run.shown = None;
    }

    /// Follows the mapping for one frame, after the poll of the source:
    /// reads the pad, moves to the next stage, and ends the mapping when
    /// its time runs out or its pad goes away.
    pub(super) fn poll_mapping(&mut self, now_ns: u64) {
        let (Some(run), Stage::List(list)) = (&mut self.mapping, &mut self.stage) else {
            return;
        };
        let input = &list.input;
        let gone = input.pad_map(run.key).is_none();
        let next = match &mut run.stage {
            RunStage::Kind if gone => Next::Gone,
            RunStage::Kind => return,
            RunStage::Capture(guided) => match input.captured() {
                Capture::Waiting => return,
                Capture::Gone => Next::Gone,
                Capture::Pad(state) => match guided.update(&state, now_ns) {
                    Guided::Prompt(prompt) => Next::Show(Shown::Prompt(Prompt {
                        // Whole seconds, so a frame that only counts down
                        // within a second changes nothing on screen.
                        remaining_ns: whole_seconds(prompt.remaining_ns)
                            .saturating_mul(NANOS_PER_SECOND),
                        holding: false,
                        ..prompt
                    })),
                    Guided::Done(map) => Next::Done(map),
                    Guided::TimedOut => Next::TimedOut,
                },
            },
            RunStage::Settling {
                guided,
                map,
                deadline_ns,
            } => match input.captured() {
                Capture::Waiting => return,
                Capture::Gone => Next::Gone,
                Capture::Pad(state) => {
                    // Done already: only the neutral test counts.
                    let _ = guided.update(&state, now_ns);
                    let left = deadline_ns.saturating_sub(now_ns);
                    if guided.neutral() {
                        Next::Settled(*map)
                    } else if left == 0 {
                        Next::TimedOut
                    } else {
                        Next::Show(Shown::Release(whole_seconds(left)))
                    }
                }
            },
            RunStage::Shared { deadline_ns, .. } | RunStage::Incomplete { deadline_ns, .. } => {
                match deadline_ns.saturating_sub(now_ns) {
                    _ if gone => Next::Gone,
                    0 => Next::TimedOut,
                    left => Next::Show(Shown::Left(whole_seconds(left))),
                }
            }
            RunStage::Trial {
                model, started_ns, ..
            } => {
                let watched = input.watched();
                if let Watch::Pad(pad) = &watched {
                    // The rules that end a test do not end a trial: it has
                    // its own times.
                    let _ = model.update(pad, now_ns);
                }
                let total = MAP_TRIAL_TOTAL_NS.saturating_sub(now_ns.saturating_sub(*started_ns));
                let left = MAP_REVIEW_TIMEOUT_NS
                    .saturating_sub(model.idle_ns(now_ns))
                    .min(total);
                match watched {
                    Watch::Gone => Next::Gone,
                    _ if left == 0 => Next::TimedOut,
                    _ => Next::Live(left),
                }
            }
        };
        match next {
            Next::Show(shown) => self.show_mapping(shown),
            Next::Live(left) => self.show_trial(left, now_ns),
            Next::Done(map) => self.settle(map, now_ns),
            Next::Settled(map) => self.mapped(map, now_ns),
            Next::Gone => {
                self.end_mapping();
                self.notice(NoticeKind::Info, GONE_NOTICE.to_owned());
            }
            Next::TimedOut => {
                self.log("the mapping timed out; nothing changed".to_owned());
                self.end_mapping();
            }
        }
    }

    /// Goes on with the map of the last step when the pad is neutral, else
    /// waits for that.
    fn settle(&mut self, map: PlayerMap, now_ns: u64) {
        let Some(run) = &mut self.mapping else {
            return;
        };
        let RunStage::Capture(guided) = core::mem::replace(&mut run.stage, RunStage::Kind) else {
            return;
        };
        let neutral = guided.neutral();
        run.stage = RunStage::Settling {
            guided,
            map,
            deadline_ns: now_ns.saturating_add(MAP_REVIEW_TIMEOUT_NS),
        };
        if neutral {
            self.mapped(map, now_ns);
        }
    }

    /// Takes the map of a neutral pad: a new input that drives another
    /// control asks first.
    fn mapped(&mut self, map: PlayerMap, now_ns: u64) {
        let (Some(run), Stage::List(list)) = (&mut self.mapping, &mut self.stage) else {
            return;
        };
        self.pads_reread = true;
        list.input.capture(None);
        let Task::Change(control) = run.task else {
            self.take_map(map, now_ns);
            return;
        };
        if map == run.base {
            self.end_mapping();
            return;
        }
        let shared = map.get(control).and_then(|binding| {
            let others: Vec<Control> = run.base.shared_with(control, binding).collect();
            (!others.is_empty()).then_some((binding, others))
        });
        let Some((binding, others)) = shared else {
            self.take_map(map, now_ns);
            return;
        };
        run.stage = RunStage::Shared {
            map,
            deadline_ns: now_ns.saturating_add(MAP_REVIEW_TIMEOUT_NS),
        };
        let (title, message) = texts::shared_text(control, binding, &others, &map);
        self.ask(MappingStage::Shared { title, message });
    }

    /// The answer `Swap` when the new input drives another control.
    pub(super) fn swap_inputs(&mut self, now_ns: u64) {
        let Some(run) = &self.mapping else {
            return;
        };
        if let RunStage::Shared { map, .. } = run.stage {
            self.take_map(map, now_ns);
        }
    }

    /// Goes on with a whole map: a map that cannot drive the menus asks
    /// for the rest, a change that leaves every menu action as it was is
    /// kept at once, and every other map goes on trial.
    fn take_map(&mut self, map: PlayerMap, now_ns: u64) {
        let Some(run) = &mut self.mapping else {
            return;
        };
        if map.menu_gaps().next().is_some() {
            run.stage = RunStage::Incomplete {
                map,
                deadline_ns: now_ns.saturating_add(MAP_REVIEW_TIMEOUT_NS),
            };
            let message = texts::missing_text(&map);
            self.ask(MappingStage::Incomplete { message });
            return;
        }
        let safe = matches!(run.task, Task::Change(_))
            && !run.from_known
            && MENU_CONTROLS
                .into_iter()
                .chain(MENU_EXTRAS)
                .all(|c| map.get(c) == run.base.get(c));
        if safe {
            self.store_map(&map);
            self.end_mapping();
        } else {
            self.try_map(map, now_ns);
        }
    }

    /// Maps the controls that the menus need and the new map lacks.
    pub(super) fn map_missing(&mut self) {
        let Some(run) = &mut self.mapping else {
            return;
        };
        let RunStage::Incomplete { map, .. } = run.stage else {
            return;
        };
        run.task = Task::Missing;
        let guided = GuidedMapping::missing(run.kind, map);
        self.capture_with(guided);
    }

    /// Maps again from the start: every control, or the one control of a
    /// change.
    pub(super) fn redo_mapping(&mut self) {
        let Some(run) = &mut self.mapping else {
            return;
        };
        if !matches!(run.stage, RunStage::Trial { .. }) {
            return;
        }
        let guided = match run.task {
            Task::Change(control) => GuidedMapping::single(control, run.base),
            Task::Kind | Task::Full | Task::Missing => {
                run.task = Task::Full;
                GuidedMapping::new(run.kind)
            }
        };
        self.capture_with(guided);
    }

    /// The choice of the kind picker: the file gets it, and the guided
    /// mapping follows when the picker opened for it.
    pub(super) fn choose_kind(&mut self, chosen: DrawKind) {
        let Some(run) = &mut self.mapping else {
            return;
        };
        if !matches!(run.stage, RunStage::Kind) {
            return;
        }
        let kind = kind_of_draw(chosen);
        run.kind = kind;
        let (key, name, task) = (run.key, run.name.clone(), run.task);
        self.store_kind(key, &name, kind);
        if task == Task::Kind {
            self.end_mapping();
        } else {
            self.log(format!("guided mapping of {name}"));
            self.capture_with(GuidedMapping::new(kind));
        }
    }

    /// Keeps `kind` for the model of the pad `key` in the file.
    pub(super) fn store_kind(&mut self, key: PadKey, name: &str, kind: ControllerKind) {
        match self.pad_maps.store_kind(key.identity, name, kind) {
            Ok(text) => {
                self.send_pad_maps(text);
                self.log(format!("the kind of {name} is {}", kind.label()));
            }
            Err(e) => self.notice(NoticeKind::Warning, format!("The kind is not kept: {e}.")),
        }
    }

    /// Keeps that the player answered the notice of a new controller for
    /// the model of the pad `key`. The kind stays a proposal.
    pub(super) fn store_asked(&mut self, key: PadKey, name: &str) {
        match self.pad_maps.store_asked(key.identity, name) {
            Ok(text) => self.send_pad_maps(text),
            // The notice can only show again.
            Err(e) => self.log(format!("the answer for {name} is not kept: {e}")),
        }
    }

    /// Keeps the map of the trial: the file gets it, and the source keeps
    /// it for every pad of the model.
    pub(super) fn keep_mapping(&mut self) {
        let Some(run) = &self.mapping else {
            return;
        };
        if let RunStage::Trial { map, .. } = run.stage {
            self.store_map(&map);
        }
        self.end_mapping();
    }

    fn store_map(&mut self, map: &PlayerMap) {
        let Some(run) = &self.mapping else {
            return;
        };
        let (identity, name) = (run.key.identity, run.name.clone());
        match self.pad_maps.store(identity, &name, map) {
            Ok(text) => {
                self.send_pad_maps(text);
                self.log(format!("the layout of {name} is kept"));
            }
            Err(e) => self.notice(NoticeKind::Warning, format!("The layout is not kept: {e}.")),
        }
    }

    fn send_pad_maps(&mut self, text: String) {
        let backup = self.pad_maps.backs_up();
        self.outbox.send(Job::PadMaps { text, backup });
    }

    /// True while a mapping waits for an answer in a limited time.
    pub(super) fn mapping_is_timed(&self) -> bool {
        let stage = self.mapping.as_ref().map(|run| &run.stage);
        stage.is_some_and(|stage| !matches!(stage, RunStage::Kind))
    }

    /// Ends the mapping: the capture and the watch end, and the maps of the
    /// file read every pad.
    pub(super) fn end_mapping(&mut self) {
        if self.mapping.take().is_none() {
            return;
        }
        self.snap.pad_mapping = None;
        if let Stage::List(list) = &mut self.stage {
            self.pads_reread = true;
            list.input.capture(None);
            list.input.watch(None);
            list.input.set_player_maps(self.pad_maps.maps());
        }
        self.reload_page();
    }

    /// Removes the map of the player of the pad on `port`, in the game
    /// list. The kind stays.
    pub(super) fn reset_layout(&mut self, port: u8) {
        let roster = self.roster();
        let Some(entry) = roster.get(port).filter(|e| e.present) else {
            return;
        };
        let Stage::List(list) = &mut self.stage else {
            return;
        };
        match self.pad_maps.remove(entry.pad.identity) {
            Ok(text) => {
                self.pads_reread = true;
                list.input.set_player_maps(self.pad_maps.maps());
                self.send_pad_maps(text);
                self.log(format!("the layout of {} is reset", entry.pad.name));
            }
            Err(e) => self.notice(
                NoticeKind::Warning,
                format!("The layout is not reset: {e}."),
            ),
        }
        self.reload_page();
    }

    /// Puts `map` on trial: the source reads the pad with it, so the player
    /// tests it before he keeps it.
    fn try_map(&mut self, map: PlayerMap, now_ns: u64) {
        let (Some(run), Stage::List(list)) = (&mut self.mapping, &mut self.stage) else {
            return;
        };
        self.pads_reread = true;
        let mut trial = self.pad_maps.maps().clone();
        trial.insert(run.key.identity, map);
        list.input.set_player_maps(&trial);
        list.input.watch(Some(run.key));
        run.stage = RunStage::Trial {
            map,
            model: Box::new(Model::new(now_ns)),
            started_ns: now_ns,
        };
        let mut view = run.view(MappingStage::Trial, MAP_REVIEW_TIMEOUT_NS);
        view.drawing = texts::map_drawing(run.kind, &map, run.buttons());
        rest_done(&mut view.drawing);
        self.snap.pad_mapping = Some(view);
    }

    /// Shows the live trial, with `left` nanoseconds before the old map
    /// comes back. It writes in place and allocates nothing.
    fn show_trial(&mut self, left: u64, now_ns: u64) {
        let (Some(run), Some(view)) = (&self.mapping, &mut self.snap.pad_mapping) else {
            return;
        };
        let RunStage::Trial { map, model, .. } = &run.stage else {
            return;
        };
        view.remaining_ns = left;
        // Before the first state of the watch the model has no map.
        if model.bound(Control::A) {
            view.drawing = live_drawing(model, run.kind, now_ns);
        }
        let mut note = PadTestLine::default();
        if !map.has_menu_combo() {
            note.label = NOTE_LABEL;
            note.text.push_cut(texts::NO_COMBO_NOTE);
            note.tone = LineTone::Warning;
        }
        let last = PadTestLine {
            label: LAST_LABEL,
            text: last_line(model, run.kind, &run.facts),
            tone: LineTone::Accent,
        };
        for (slot, line) in view.lines.iter_mut().zip([last, note]) {
            *slot = line;
        }
    }

    /// Puts a question of the mapping in the snapshot.
    fn ask(&mut self, stage: MappingStage) {
        let Some(run) = &mut self.mapping else {
            return;
        };
        run.shown = None;
        self.snap.pad_mapping = Some(run.view(stage, MAP_REVIEW_TIMEOUT_NS));
    }

    /// Puts the view of the mapping in the snapshot when it changed.
    fn show_mapping(&mut self, shown: Shown) {
        let Some(run) = &mut self.mapping else {
            return;
        };
        if run.shown == Some(shown) && self.snap.pad_mapping.is_some() {
            return;
        }
        run.shown = Some(shown);
        let prompt = match (shown, &mut self.snap.pad_mapping) {
            (Shown::Prompt(prompt), _) => prompt,
            (Shown::Left(seconds) | Shown::Release(seconds), view) => {
                if let Some(view) = view {
                    view.remaining_ns = seconds.saturating_mul(NANOS_PER_SECOND);
                    let note = match &mut view.stage {
                        MappingStage::Step { note, .. } => Some(note),
                        MappingStage::Change { now, .. } => Some(now),
                        _ => None,
                    };
                    if let Some(note) = note.filter(|_| matches!(shown, Shown::Release(_))) {
                        texts::RELEASE_NOTE.clone_into(note);
                    }
                }
                return;
            }
        };
        let RunStage::Capture(guided) = &run.stage else {
            return;
        };
        let mut drawing = texts::mapping_drawing(run.kind, guided.map(), &prompt, run.buttons());
        let stage = if let Task::Change(control) = run.task {
            rest_done(&mut drawing);
            let says = prompt.release || prompt.note == Some(GuidedNote::SameInput);
            MappingStage::Change {
                prompt: texts::change_text(run.kind, control, prompt.end),
                now: if says {
                    texts::prompt_note(&prompt)
                } else {
                    run.now.clone()
                },
            }
        } else {
            let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
            MappingStage::Step {
                prompt: texts::step_text(run.kind, prompt.control),
                step: count(prompt.step + 1),
                steps: count(prompt.steps),
                note: texts::prompt_note(&prompt),
            }
        };
        let mut view = run.view(stage, prompt.remaining_ns);
        view.drawing = drawing;
        self.snap.pad_mapping = Some(view);
    }
}

impl MappingRun {
    /// The view of the mapping at `stage`, with the drawing of its kind.
    fn view(&self, stage: MappingStage, remaining_ns: u64) -> PadMapping {
        let id = MappingId(self.id);
        let mut view = PadMapping::new(id, self.name.clone(), stage, remaining_ns);
        view.player = self.player;
        view.drawing = PadDrawing::new(draw_kind(self.kind));
        view
    }

    /// The number of raw buttons that the drawing of `Other` shows.
    fn buttons(&self) -> u8 {
        raw_buttons(&self.facts)
    }
}

/// The number of raw buttons of a pad that the drawing of `Other` shows.
pub(super) fn raw_buttons(facts: &PadFacts) -> u8 {
    let counts = facts.layout.map(|layout| layout.counts());
    counts.map_or(0, |c| {
        u8::try_from(c.buttons).map_or(MAX_RAW_BUTTONS, |n| n.min(MAX_RAW_BUTTONS))
    })
}

/// Draws the letters with an input at rest: outside the guided steps no
/// letter is done.
fn rest_done(drawing: &mut PadDrawing) {
    use neptron_ui::snapshot::PartLook;
    let sticks = drawing.sticks.iter_mut().map(|s| &mut s.look);
    for look in drawing.parts.iter_mut().chain(sticks) {
        if *look == PartLook::Done {
            *look = PartLook::Rest;
        }
    }
}

pub(super) fn whole_seconds(ns: u64) -> u64 {
    ns.div_ceil(NANOS_PER_SECOND)
}
