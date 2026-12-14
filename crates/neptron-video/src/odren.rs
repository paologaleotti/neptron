use neptron_backend::DisplayError;
use neptron_modeline::policy::{PolicySettings, Proposal, Switch, panel_scanlines, switch_for};
use neptron_safety::{Rejection, ValidatedMode, validate};
use neptron_types::{
    FlipEvent, Form, Frame, GamePicture, GpuCaps, Modeline, Orientation, Scene, SourceGeometry,
    Turns,
};

use crate::answers::{AnswerCache, AnswerRequest};
use crate::cache::Cache;
use crate::decision::{Decision, Inputs};
use crate::{
    Chosen, Content, Monitor, Outcome, READ_BACK_RATE_NOTICE_MHZ, ScanlineSettings, SceneInputs,
    StatusInputs, SwitchRecord, SwitchTrace, Trigger, UiBand, Unshowable, Veto, VideoStatusText,
    build_scene, form_of, menu_source, write_video_status,
};

/// A source that asks for a new mode must stay the same for this many core
/// frames before the engine sets the mode. A core that flickers between
/// two sizes then causes no modeset.
pub const DEBOUNCE_FRAMES: u32 = 3;

/// The shortest time between two modesets that the game's own frames ask
/// for, in nanoseconds: a game that changes its mode faster keeps the mode
/// on screen until it settles, so the monitor gets at most one such mode
/// change in a second. The time is the core frames since the last of them
/// at the rate of the source on screen. The launch, a change of the
/// inputs, a retry and a restore start no hold.
pub const MODESET_MIN_INTERVAL_NS: u64 = 1_000_000_000;

/// How many times the engine asks for a modeset that a monitor, settings
/// or retry change needs, when `set_mode` fails on the device. A busy or
/// transient device error clears within three frames; a lasting one must
/// not cost a `set_mode` call on every frame. After the last attempt the
/// mode on screen stays, and `current_refused` tells whether the inputs
/// refuse it. A `blank` that fails on the device is tried as often.
pub const MODESET_ATTEMPTS: u32 = 3;

/// The mode on screen and the game's place in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Current {
    /// The winner that the engine set, with its token and its placement.
    pub chosen: Chosen,
    /// The mode the driver read back. Its field rate is the real rate for
    /// frame pacing and audio rate control.
    pub read_back: Modeline,
    /// The display source the placement is for: the core's source with
    /// the turn of the orientation ([`Orientation::display_source`]). Its
    /// rotation is the turn of the game picture.
    pub source: SourceGeometry,
}

impl Current {
    /// The screen lines that the lines of the game cover: the height of the
    /// destination, or its width for a picture that turns across the
    /// lines. The internal resolution of a GL core never gives more lines.
    pub fn game_lines(&self) -> u32 {
        let dest = self.chosen.proposal.placement.dest;
        if self.source.rotation.across() {
            dest.w
        } else {
            dest.h
        }
    }
}

/// What a core frame does to the display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Directive {
    /// Nothing changes.
    Steady,
    /// The winner equals the mode on screen: only crop, destination and
    /// filter change, at once.
    Rescale,
    /// The source asks for a new mode, and the debounce or the hold of
    /// [`MODESET_MIN_INTERVAL_NS`] waits.
    Waiting {
        /// Core frames the source has been the same, this one included.
        stable_frames: u32,
    },
    /// The next present sets a new mode. Mute the audio first.
    Modeset,
    /// The engine has no mode for the source, and the mode on screen stays.
    /// The trace has the reason.
    Kept,
    /// No valid mode exists for the inputs, and the mode on the display is
    /// one they refuse: the next present turns the output off, with no
    /// mode, and returns `NoMode`. The trace has the reason and the result.
    Blank,
}

/// What the display does after a `set_mode` result.
#[derive(Debug, Clone)]
pub(crate) enum AfterModeSet {
    Done,
    /// Set this mode again: the last good one.
    Restore(ModeOrder),
}

/// A token and the generation of the inputs it was validated for. Only
/// [`Odren::authorize`] gives the token out, and only while the inputs are
/// that generation, so a token from before a change of the monitor, the
/// settings, the veto or the driver refusals never reaches `set_mode`.
#[derive(Debug, Clone)]
pub(crate) struct ModeOrder {
    token: ValidatedMode,
    generation: u64,
}

/// The ODREN state machine: debounce, decision, commit and trace. It does
/// no I/O and holds no display: it takes the source of each core frame and
/// the results of the display calls, and says what to do next.
pub struct Odren {
    inputs: Inputs,
    /// Counts the changes of the inputs that judge a mode.
    generation: u64,
    /// Counts the changes of the inputs that the picture answers do not
    /// carry in their request: the monitor (with its profile and caps), the
    /// veto and the driver refusals. A change of the settings or of the
    /// scanlines is no change here.
    answers_generation: u64,
    /// Scanlines change the scene only, never the mode.
    scanlines: ScanlineSettings,
    /// The setting `display.flicker_filter`: it changes the scene only.
    flicker_filter: bool,
    /// The rows of the UI canvas that the UI frame of the run holds.
    ui_band: Option<UiBand>,
    /// The screen orientation and the game override.
    orientation: Orientation,
    /// What the engine shows: games, or the menu.
    content: Content,
    cache: Cache,
    answers: AnswerCache,
    current: Option<Current>,
    /// The generation of the inputs whose decision placed `current`. A
    /// restore of the last good mode keeps the old one.
    current_generation: u64,
    request: Option<Request>,
    /// Decide on the next frame with no debounce, for this reason.
    redo: Option<Trigger>,
    commit: Option<Commit>,
    /// A source whose `set_mode` failed on the device. The engine does not
    /// try it again until the source on screen comes back, or the monitor
    /// or the settings change.
    blocked: Option<SourceGeometry>,
    /// Device errors of the modeset that the last input change asked for.
    failed_attempts: u32,
    frame: u64,
    /// The mode on the display is one the inputs refuse, or one the engine
    /// does not know after a failed restore.
    refused_on_screen: bool,
    /// The next present turns the output off.
    blank_due: bool,
    /// The output is off after a `blank`, until the next modeset.
    blanked: bool,
    /// Failed `blank` calls since the last input change or modeset.
    blank_failures: u32,
    muted: bool,
    /// The last good mode that the executor sets again.
    restoring: Option<Modeline>,
    /// The trace number of the modeset that waits for its first flip.
    awaiting_flip: Option<u64>,
    /// The core frame of the last modeset that the game's own frames asked
    /// for and that reached the display.
    last_modeset_frame: Option<u64>,
    last_flip_ns: Option<u64>,
    trace: SwitchTrace,
    /// False when the choice of the output takes interlace away, such as
    /// the Interlace row of a GPIO board set to Off.
    interlace_allowed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Request {
    source: SourceGeometry,
    asked_frame: u64,
    stable: u32,
}

#[derive(Debug)]
struct Commit {
    chosen: Chosen,
    generation: u64,
    source: SourceGeometry,
    record: SwitchRecord,
}

impl Odren {
    /// A machine with no mode on screen. `gpu` is the display's caps; the
    /// monitor's limit is applied here. `interlace_allowed` false takes
    /// interlaced modes away from the start ([`Self::set_interlace`]).
    pub fn new(
        gpu: &GpuCaps,
        monitor: Monitor,
        settings: PolicySettings,
        interlace_allowed: bool,
    ) -> Self {
        let caps = monitor.caps_for(gpu);
        Self {
            inputs: Inputs {
                caps: GpuCaps {
                    interlace: caps.interlace && interlace_allowed,
                    ..caps
                },
                monitor,
                // The scanlines start off (`ScanlineSettings::OFF`).
                settings: PolicySettings {
                    panel_scanlines: false,
                    ..settings
                },
                veto: None,
                driver_refused: Vec::new(),
            },
            generation: 0,
            answers_generation: 0,
            scanlines: ScanlineSettings::OFF,
            flicker_filter: false,
            ui_band: None,
            orientation: Orientation::NORMAL,
            content: Content::Game,
            cache: Cache::new(),
            answers: AnswerCache::default(),
            current: None,
            current_generation: 0,
            request: None,
            redo: None,
            commit: None,
            blocked: None,
            failed_attempts: 0,
            frame: 0,
            refused_on_screen: false,
            blank_due: false,
            blanked: false,
            blank_failures: 0,
            muted: false,
            restoring: None,
            awaiting_flip: None,
            last_modeset_frame: None,
            last_flip_ns: None,
            trace: SwitchTrace::new(),
            interlace_allowed,
        }
    }

    /// Allows interlaced modes, or takes them away: the caps of the policy
    /// and the validator have interlace only when `gpu` (the display's
    /// caps) has it and this allows it. It never turns interlace on where
    /// `gpu` has it off. The next frame decides again with no debounce.
    pub fn set_interlace(&mut self, gpu: &GpuCaps, allowed: bool) {
        if allowed == self.interlace_allowed {
            return;
        }
        self.interlace_allowed = allowed;
        self.inputs.caps = self.limited_caps(gpu);
        self.answers_generation += 1;
        self.invalidate(Trigger::Settings);
    }

    /// Adds a check that runs before the validator. It can only refuse
    /// more modes.
    pub fn set_veto(&mut self, veto: Veto) {
        self.inputs.veto = Some(veto);
        self.answers_generation += 1;
        self.invalidate(Trigger::Settings);
    }

    /// A new monitor. The next frame decides again with no debounce.
    pub fn set_monitor(&mut self, gpu: &GpuCaps, monitor: Monitor) {
        self.inputs.monitor = monitor;
        self.inputs.caps = self.limited_caps(gpu);
        self.inputs.settings.panel_scanlines =
            panel_scanlines(&self.inputs.monitor.profile().kind, self.scanlines);
        self.inputs.driver_refused.clear();
        self.answers_generation += 1;
        self.invalidate(Trigger::Monitor);
    }

    /// New policy settings. The next frame decides again with no debounce.
    /// `panel_scanlines` comes from the scanline settings of the engine,
    /// not from `settings`.
    pub fn set_settings(&mut self, settings: PolicySettings) {
        let settings = PolicySettings {
            panel_scanlines: panel_scanlines(&self.inputs.monitor.profile().kind, self.scanlines),
            ..settings
        };
        if settings != self.inputs.settings {
            self.inputs.settings = settings;
            self.invalidate(Trigger::Settings);
        }
    }

    /// Lifts the block of a source whose `set_mode` failed on the device,
    /// and the counts of failed modeset and blank attempts. The next frame
    /// decides again with no debounce. The session calls it when the player asks (for example
    /// when the quick menu closes); the engine never retries a blocked
    /// source by itself.
    pub fn retry(&mut self) {
        self.blocked = None;
        self.failed_attempts = 0;
        self.blank_failures = 0;
        self.redo = Some(Trigger::Retry);
    }

    /// New scanline settings. The next scene takes them, with no modeset
    /// and no debounce. When they turn the scanlines of a flat panel on or
    /// off, the policy decides again: a panel with scanlines takes a whole
    /// vertical scale.
    pub fn set_scanlines(&mut self, scanlines: ScanlineSettings) {
        self.scanlines = scanlines;
        // Only a flat panel reads the field; elsewhere the scene alone
        // changes, with no new decision.
        let on = panel_scanlines(&self.inputs.monitor.profile().kind, scanlines);
        if on != self.inputs.settings.panel_scanlines {
            self.inputs.settings.panel_scanlines = on;
            self.invalidate(Trigger::Settings);
        }
    }

    /// The scanline settings.
    pub fn scanlines(&self) -> ScanlineSettings {
        self.scanlines
    }

    /// The setting `display.flicker_filter`, off until it is set. The next
    /// scene takes it, with no modeset and no new decision: the filter
    /// changes no mode. The scene blends only an interlaced mode on a CRT
    /// or a TV ([`build_scene`]).
    pub fn set_flicker_filter(&mut self, on: bool) {
        self.flicker_filter = on;
    }

    /// The rows of the UI canvas that the UI frame of the next scenes
    /// holds, or `None` for the whole canvas ([`SceneInputs::ui_band`]).
    pub fn set_ui_band(&mut self, band: Option<UiBand>) {
        self.ui_band = band;
    }

    /// The setting `display.flicker_filter`.
    pub fn flicker_filter(&self) -> bool {
        self.flicker_filter
    }

    /// The screen orientation and the game override. From the next frame
    /// the policy plans the display source of each core source
    /// ([`Orientation::display_source`]): a new turn of the game picture
    /// is a new source, and goes through the debounce as a new size does.
    /// The next scene turns the UI canvas, and the picture answers are
    /// made again for the new display sources. The validator judges every
    /// mode as before: the orientation changes no limit of the monitor.
    ///
    /// The game picture takes its turn from the source on screen, and the
    /// canvas from this orientation. So when the new display source has no
    /// winner, or its `set_mode` failed and it is blocked
    /// ([`Directive::Kept`]), the game keeps the old turn under a canvas
    /// with the new one, until the source changes. The trace records that
    /// display source with its rotation: in the record of the decision with
    /// no winner, or in the record of the failed modeset.
    pub fn set_orientation(&mut self, orientation: Orientation) {
        if orientation != self.orientation {
            self.orientation = orientation;
            self.answers_generation += 1;
            // The player asked for the new turn: its modeset is not held.
            self.last_modeset_frame = None;
        }
    }

    /// The screen orientation and the game override.
    pub fn orientation(&self) -> Orientation {
        self.orientation
    }

    /// What the engine shows: [`Content::Game`] by default. The menu
    /// engine sets [`Content::Menu`], so that the policy plans the raster
    /// of the canvas after its turn, and so that the picture answers of
    /// Settings > Display read no game override. A change is taken as
    /// [`Odren::set_orientation`] takes one.
    pub fn set_content(&mut self, content: Content) {
        if content != self.content {
            self.content = content;
            self.answers_generation += 1;
            self.last_modeset_frame = None;
        }
    }

    /// What the engine shows.
    pub fn content(&self) -> Content {
        self.content
    }

    /// The form of the UI on the monitor at the screen orientation
    /// ([`form_of`]). The app draws the canvas of this form.
    pub fn form(&self) -> Form {
        form_of(
            &self.inputs.monitor.profile().kind,
            self.inputs.settings.solver.monitor_aspect,
            self.orientation.screen,
        )
    }

    /// The source that the policy plans for the core source `source`.
    fn plan_source(&self, source: &SourceGeometry) -> SourceGeometry {
        match self.content {
            Content::Game => self.orientation.display_source(source),
            Content::Menu => menu_source(self.form(), self.orientation.ui_turn(), source),
        }
    }

    /// The orientation of the picture answers, the offer and the preview:
    /// the menu's answers are those of the games at Auto.
    fn answer_orientation(&self) -> Orientation {
        match self.content {
            Content::Game => self.orientation,
            Content::Menu => Orientation {
                game_override: None,
                ..self.orientation
            },
        }
    }

    /// The turns of a game whose core source is `source`, in the
    /// orientation of the engine. The menu engine reads no game override,
    /// as for its answers. `Turns::horizontal_on_turned_screen`
    /// says when the app adds its sentence to the picture notice.
    pub fn turns(&self, source: &SourceGeometry) -> Turns {
        self.answer_orientation().turns(source.rotation)
    }

    /// The scene of the mode on screen, or `None` before the first mode.
    pub fn scene<'a>(&self, game: Option<Frame<'a>>, ui: Option<Frame<'a>>) -> Option<Scene<'a>> {
        self.picture_scene(game.map(GamePicture::Memory), 1, ui)
    }

    /// The scene of the mode on screen for a game picture in memory or on
    /// the GPU, at the internal resolution `picture_scale` (see
    /// [`SceneInputs::picture_scale`]), or `None` before the first mode.
    pub fn picture_scene<'a>(
        &self,
        game: Option<GamePicture<'a>>,
        picture_scale: u16,
        ui: Option<Frame<'a>>,
    ) -> Option<Scene<'a>> {
        let current = self.current.as_ref()?;
        let inputs = SceneInputs {
            placement: &current.chosen.proposal.placement,
            source: &current.source,
            monitor: &self.inputs.monitor.profile().kind,
            mode: &current.read_back,
            scanlines: self.scanlines,
            ui_turn: self.orientation.ui_turn(),
            form: self.form(),
            picture_scale,
            flicker_filter: self.flicker_filter,
            frame_interlaced: self
                .request
                .as_ref()
                .map_or(current.source.interlaced, |r| r.source.interlaced),
            ui_picture: self.inputs.settings.picture,
            ui_band: self.ui_band,
        };
        Some(build_scene(&inputs, game, ui))
    }

    /// The scene that `proposal` would show for the core source `source`,
    /// for the preview of the Display panel: the same function, monitor,
    /// scanline settings and orientation as the run. `proposal` is an
    /// answer of the engine, planned for the display source of `source`.
    pub fn preview_scene<'a>(
        &self,
        proposal: &Proposal,
        source: &SourceGeometry,
        game: Option<Frame<'a>>,
        ui: Option<Frame<'a>>,
    ) -> Scene<'a> {
        let source = self.answer_orientation().display_source(source);
        let inputs = SceneInputs {
            placement: &proposal.placement,
            source: &source,
            monitor: &self.inputs.monitor.profile().kind,
            mode: &proposal.mode,
            scanlines: self.scanlines,
            ui_turn: self.orientation.ui_turn(),
            form: self.form(),
            picture_scale: 1,
            flicker_filter: self.flicker_filter,
            frame_interlaced: source.interlaced,
            ui_picture: self.inputs.settings.picture,
            ui_band: None,
        };
        build_scene(&inputs, game.map(GamePicture::Memory), ui)
    }

    /// Writes the video status of the mode on screen into `out`, from its
    /// read back. `None` before the first mode is on screen.
    pub fn video_status<'o>(&self, out: &'o mut VideoStatusText) -> Option<&'o VideoStatusText> {
        let inputs = self.current.as_ref().map(StatusInputs::of);
        write_video_status(inputs.as_ref(), out)
    }

    /// The monitor.
    pub fn monitor(&self) -> &Monitor {
        &self.inputs.monitor
    }

    /// The policy settings.
    pub fn settings(&self) -> &PolicySettings {
        &self.inputs.settings
    }

    /// The caps the policy and the validator get.
    pub fn caps(&self) -> &GpuCaps {
        &self.inputs.caps
    }

    /// The mode on screen, or `None` before the first modeset.
    pub fn current(&self) -> Option<&Current> {
        self.current.as_ref()
    }

    /// The switch trace.
    pub fn trace(&self) -> &SwitchTrace {
        &self.trace
    }

    /// The number of the last core frame, from 1.
    pub fn frame(&self) -> u64 {
        self.frame
    }

    /// The mode on the display is one that the current inputs refuse, or
    /// one the engine does not know (a read back it refused, with no good
    /// mode to restore). It stays set until a valid mode is on screen or
    /// the output is off. When no valid mode exists, the engine turns the
    /// output off ([`Directive::Blank`]); when that fails
    /// [`MODESET_ATTEMPTS`] times, it stays set, and the guard must act.
    pub fn current_refused(&self) -> bool {
        self.refused_on_screen
    }

    /// A source is blocked: its `set_mode` failed on the device, and the
    /// engine does not try it again until the source on screen comes back,
    /// an input changes, or [`Odren::retry`].
    pub fn source_blocked(&self) -> bool {
        self.blocked.is_some()
    }

    /// The engine has not yet decided on its current inputs: an input
    /// change or `retry` waits for the next frame, a modeset of that
    /// decision failed and is tried again on the next frame, or a modeset
    /// waits for its present. While it is false, the mode on the display
    /// is the result of a decision on the current inputs.
    pub fn decision_due(&self) -> bool {
        self.redo.is_some() || self.commit.is_some()
    }

    /// The mode on the display is the winner of a decision on the current
    /// inputs: no decision is due, and the last modeset or scale-only
    /// change was decided after the last change of the monitor, the
    /// settings, the veto or the driver refusals. False before the first
    /// mode, after a blank, while the mode of older inputs stays (a modeset
    /// failed [`MODESET_ATTEMPTS`] times, the decision kept the mode with
    /// no winner, a restore of the last good mode), and while
    /// [`Odren::decision_due`] is true.
    pub fn settled(&self) -> bool {
        !self.decision_due() && self.current.is_some() && self.current_generation == self.generation
    }

    /// The output is off after a `blank`: no mode, no signal. It stays set
    /// until the next modeset.
    pub fn blanked(&self) -> bool {
        self.blanked
    }

    /// The next present turns the output off.
    pub(crate) fn blank_due(&self) -> bool {
        self.blank_due
    }

    /// Audio must be silent now: a modeset is due or the new mode has not
    /// flipped yet.
    pub fn muted(&self) -> bool {
        self.muted
    }

    /// The token of the modeset that the next present sets.
    pub fn pending_modeset(&self) -> Option<&ValidatedMode> {
        self.commit.as_ref().map(|c| &c.chosen.token)
    }

    /// The modeset that the next present sets, for the executor.
    pub(crate) fn pending_order(&self) -> Option<ModeOrder> {
        self.commit.as_ref().map(|c| ModeOrder {
            token: c.chosen.token.clone(),
            generation: c.generation,
        })
    }

    /// The token of `order`, or `None` when the inputs changed since it was
    /// validated.
    pub(crate) fn authorize<'o>(&self, order: &'o ModeOrder) -> Option<&'o ValidatedMode> {
        (order.generation == self.generation).then_some(&order.token)
    }

    /// Takes the source of one core frame: debounce, decision, and what the
    /// display does. Call it once per core frame, not once per flip. The
    /// policy, the cache and the trace see its display source.
    pub fn on_frame(&mut self, source: SourceGeometry) -> Directive {
        let source = self.plan_source(&source);
        self.frame += 1;
        if let Some(stale) = self.commit.take() {
            self.keep_trigger(stale.record.trigger);
        }
        let mut directive = self.step(source);
        // A monitor with no signal takes no mode, so with no mode of the
        // engine on the display the mode on the wire is the one of the
        // console of the kernel, which the engine never validated.
        let unknown_on_wire =
            self.current.is_none() && !self.blanked && self.inputs.monitor.gives_no_signal();
        self.blank_due = (self.refused_on_screen || unknown_on_wire)
            && matches!(directive, Directive::Kept | Directive::Steady)
            && self.blank_failures < MODESET_ATTEMPTS;
        if self.blank_due {
            directive = Directive::Blank;
        }
        if directive == Directive::Modeset {
            self.muted = true;
        } else if self.awaiting_flip.is_none() {
            self.muted = false;
        }
        directive
    }

    fn step(&mut self, source: SourceGeometry) -> Directive {
        let trigger = match (self.redo.take(), &self.current) {
            (Some(trigger), _) => trigger,
            (None, None) => Trigger::Launch,
            (None, Some(current)) if current.source == source => {
                self.request = None;
                self.blocked = None;
                return Directive::Steady;
            }
            (None, Some(_)) => Trigger::Geometry,
        };
        let request = match &mut self.request {
            Some(r) if r.source == source => {
                r.stable += 1;
                *r
            }
            slot => *slot.insert(Request {
                source,
                asked_frame: self.frame,
                stable: 1,
            }),
        };
        let debounced = matches!(trigger, Trigger::Geometry | Trigger::Launch);
        if debounced && self.blocked == Some(source) {
            return Directive::Kept;
        }
        // A refused mode on screen with a failing device: each source would
        // block only itself, so a source that changes every frame would
        // try a modeset on every frame. The attempts count across sources,
        // and then the frame keeps the mode, which makes the blank due.
        if self.refused_on_screen && self.failed_attempts >= MODESET_ATTEMPTS {
            return Directive::Kept;
        }
        let inputs = &self.inputs;
        let index = self.cache.find_or_insert(source, || inputs.decide(&source));
        let winner = self.cache.get(index).and_then(|d| d.winner.clone());
        let Some(winner) = winner else {
            if !debounced || request.stable == 1 {
                let reason = self.decision(index).and_then(Decision::unshowable_reason);
                let record = self.record(trigger, request, None, Some(index));
                self.trace.push(SwitchRecord {
                    outcome: Outcome::Kept(reason.unwrap_or(Unshowable::NoWinner)),
                    ..record
                });
            }
            return Directive::Kept;
        };
        match self.switch_to(&winner) {
            Switch::ScaleOnly => {
                let record = self.record(trigger, request, Some(winner.clone()), None);
                if let Some(current) = &mut self.current {
                    current.chosen = winner;
                    current.source = source;
                    self.current_generation = self.generation;
                }
                self.request = None;
                self.trace.push(SwitchRecord {
                    outcome: Outcome::ScaleOnly,
                    ..record
                });
                Directive::Rescale
            }
            // A refused mode on screen must leave the wire: a source that
            // changes every frame would otherwise wait forever, and the
            // engine would neither set a valid mode nor blank.
            Switch::Modeset
                if trigger == Trigger::Geometry
                    && (request.stable < DEBOUNCE_FRAMES || self.within_modeset_interval())
                    && !self.refused_on_screen =>
            {
                Directive::Waiting {
                    stable_frames: request.stable,
                }
            }
            Switch::Modeset => {
                let record = self.record(trigger, request, Some(winner.clone()), Some(index));
                self.commit = Some(Commit {
                    chosen: winner,
                    generation: self.generation,
                    source,
                    record,
                });
                Directive::Modeset
            }
        }
    }

    /// The last modeset is less than [`MODESET_MIN_INTERVAL_NS`] ago, at
    /// the rate of the source on screen.
    fn within_modeset_interval(&self) -> bool {
        let (Some(last), Some(current)) = (self.last_modeset_frame, &self.current) else {
            return false;
        };
        let frames = u128::from(self.frame.saturating_sub(last));
        let elapsed_ns = frames * 1_000_000_000_000 / u128::from(current.source.refresh_mhz.max(1));
        elapsed_ns < u128::from(MODESET_MIN_INTERVAL_NS)
    }

    /// Step 7, judged on the mode on the display. `switch_for` compares
    /// the requested modes, but the display holds the read back, which the
    /// driver may have rounded. When the inputs refuse the mode on the
    /// display, a winner equal to the requested mode is set again, so that
    /// a refused mode never stays on screen behind a scale-only change.
    /// The read back of that modeset is checked as usual, and a refused one
    /// leaves the candidate list with the next one following, so the loop
    /// ends with the list.
    fn switch_to(&self, winner: &Chosen) -> Switch {
        let Some(current) = &self.current else {
            return Switch::Modeset;
        };
        let on_screen_refused =
            self.refused_on_screen || self.inputs.check(&current.read_back).is_err();
        if on_screen_refused {
            return Switch::Modeset;
        }
        // A TV standard is part of the signal but not of the mode: two
        // standards of one line system share their modes, and only a
        // modeset puts the new standard on the wire.
        if current.chosen.token.tv_standard() != winner.token.tv_standard() {
            return Switch::Modeset;
        }
        switch_for(Some(current.chosen.token.mode()), winner.token.mode())
    }

    /// Takes the result of `set_mode` for the pending modeset.
    pub(crate) fn on_mode_set(&mut self, result: &Result<Modeline, DisplayError>) -> AfterModeSet {
        let Some(commit) = self.commit.take() else {
            return AfterModeSet::Done;
        };
        let requested = *commit.chosen.token.mode();
        if result.is_ok() {
            self.blanked = false;
        }
        match result {
            Ok(read_back) if self.read_back_holds(&requested, read_back) => {
                let drift = requested
                    .field_rate_mhz()
                    .abs_diff(read_back.field_rate_mhz());
                self.trace.push(SwitchRecord {
                    read_back: Some(*read_back),
                    rate_drift_mhz: (drift >= READ_BACK_RATE_NOTICE_MHZ).then_some(drift),
                    outcome: Outcome::Modeset,
                    ..commit.record
                });
                self.awaiting_flip = Some(self.trace.total());
                if commit.record.trigger == Trigger::Geometry {
                    self.last_modeset_frame = Some(self.frame);
                }
                self.current = Some(Current {
                    chosen: commit.chosen,
                    read_back: *read_back,
                    source: commit.source,
                });
                self.current_generation = commit.generation;
                self.request = None;
                self.blocked = None;
                self.failed_attempts = 0;
                self.blank_failures = 0;
                self.refused_on_screen = false;
                AfterModeSet::Done
            }
            Ok(read_back) => {
                self.refused_by_driver(requested);
                self.trace.push(SwitchRecord {
                    read_back: Some(*read_back),
                    outcome: Outcome::ReadBackRefused {
                        read_back: *read_back,
                    },
                    ..commit.record
                });
                self.refused_on_screen = true;
                self.restore_order(commit.record.trigger)
            }
            Err(error) => {
                if matches!(error, DisplayError::ModeRefused { .. }) {
                    self.refused_by_driver(requested);
                } else {
                    self.after_device_error(commit.record.trigger, commit.source);
                }
                self.trace.push(SwitchRecord {
                    outcome: Outcome::SetModeFailed(error.clone()),
                    ..commit.record
                });
                self.muted = false;
                AfterModeSet::Done
            }
        }
    }

    /// The last good mode, validated again with the current inputs, to set
    /// after a refused read back. With no good mode, or one the inputs now
    /// refuse, the engine sets nothing, forgets its mode, and turns the
    /// output off in the same present: the refused read back must not stay
    /// on the wire.
    fn restore_order(&mut self, trigger: Trigger) -> AfterModeSet {
        let Some(current) = &self.current else {
            self.blank_due = self.blank_failures < MODESET_ATTEMPTS;
            return AfterModeSet::Done;
        };
        match self.inputs.check(current.chosen.token.mode()) {
            Ok(token) => {
                self.restoring = Some(*token.mode());
                AfterModeSet::Restore(ModeOrder {
                    token,
                    generation: self.generation,
                })
            }
            Err(refusal) => {
                let request = Request {
                    source: current.source,
                    asked_frame: self.frame,
                    stable: 1,
                };
                let record = self.record(trigger, request, None, None);
                self.trace.push(SwitchRecord {
                    outcome: Outcome::Kept(Unshowable::CurrentRefused(refusal)),
                    ..record
                });
                self.current = None;
                self.blank_due = self.blank_failures < MODESET_ATTEMPTS;
                AfterModeSet::Done
            }
        }
    }

    /// Takes the result of setting the last good mode again. Its read back
    /// must hold as for a modeset. Otherwise the mode on the display is
    /// not known, so the engine forgets its mode, turns the output off in
    /// the same present, and decides again on the next frame.
    pub(crate) fn on_restore(&mut self, result: &Result<Modeline, DisplayError>) {
        let restoring = self.restoring.take();
        let held = match (result, restoring) {
            (Ok(read_back), Some(asked)) => self.read_back_holds(&asked, read_back),
            _ => false,
        };
        if let (true, Ok(read_back), Some(current)) = (held, result, &mut self.current) {
            current.read_back = *read_back;
            let winner = current.chosen.clone();
            if let Some(last) = self.trace.last() {
                // The refused record holds the requested mode as its winner.
                let previous = last.winner.as_ref().map(|w| *w.token.mode());
                let record = SwitchRecord {
                    decided_frame: self.frame,
                    count: 1,
                    shown_frame: None,
                    gap_ns: None,
                    previous,
                    winner: Some(winner),
                    read_back: Some(*read_back),
                    rate_drift_mhz: None,
                    outcome: Outcome::Restored,
                    dropped: Vec::new(),
                    refused: Vec::new(),
                    ..last.clone()
                };
                self.trace.push(record);
            }
            self.awaiting_flip = Some(self.trace.total());
            self.refused_on_screen = false;
            return;
        }
        if let (Ok(read_back), Some(last)) = (result, self.trace.last()) {
            let record = SwitchRecord {
                read_back: Some(*read_back),
                outcome: Outcome::ReadBackRefused {
                    read_back: *read_back,
                },
                winner: None,
                dropped: Vec::new(),
                refused: Vec::new(),
                ..last.clone()
            };
            self.trace.push(record);
        }
        self.refused_on_screen = true;
        self.blank_due = self.blank_failures < MODESET_ATTEMPTS;
        self.current = None;
        self.awaiting_flip = None;
        self.muted = false;
    }

    /// Takes the result of `blank`. A blank that succeeds forgets the mode:
    /// the output is off, which every display takes. A failed one leaves
    /// the refused mode on the display, and the next frame tries again, up
    /// to [`MODESET_ATTEMPTS`] in all.
    pub(crate) fn on_blank(&mut self, result: &Result<(), DisplayError>) {
        self.blank_due = false;
        let previous = self.current.as_ref().map(|c| *c.chosen.token.mode());
        let outcome = match result {
            Ok(()) => {
                self.blanked = true;
                self.blank_failures = 0;
                // The device errors counted for the refused mode, which
                // the blank ends.
                self.failed_attempts = 0;
                self.refused_on_screen = false;
                self.current = None;
                self.awaiting_flip = None;
                Outcome::Blanked
            }
            Err(error) => {
                self.blank_failures += 1;
                Outcome::BlankFailed(error.clone())
            }
        };
        // A blank is due only while `refused_on_screen` is set or a decision
        // with no winner ran, and each path that sets the first or runs the
        // second pushes a record first, so `last` is there.
        let Some(last) = self.trace.last() else {
            return;
        };
        let record = SwitchRecord {
            decided_frame: self.frame,
            count: 1,
            shown_frame: None,
            gap_ns: None,
            previous,
            winner: None,
            read_back: None,
            rate_drift_mhz: None,
            outcome,
            dropped: Vec::new(),
            refused: Vec::new(),
            ..last.clone()
        };
        self.trace.push(record);
    }

    /// Takes a completed flip. The first flip in a new mode ends the mute.
    pub(crate) fn on_flip(&mut self, event: &FlipEvent) {
        if let Some(id) = self.awaiting_flip.take() {
            let gap_ns = self.last_flip_ns.map(|t| event.time_ns.saturating_sub(t));
            let frame = self.frame;
            if let Some(record) = self.trace.by_number_mut(id) {
                record.shown_frame = Some(frame);
                record.gap_ns = gap_ns;
            }
            if self.commit.is_none() {
                self.muted = false;
            }
        }
        self.last_flip_ns = Some(event.time_ns);
    }

    /// The answers of `neptron_modeline::policy::offer` for the options of
    /// the picture mode and the refresh rows, with the settings and the
    /// scanlines of the engine, from the same policy, caps and validator.
    /// The answers come from the cache of [`Self::answers`], finished at
    /// once.
    pub fn picture_choices(
        &self,
        source: &SourceGeometry,
    ) -> Result<neptron_modeline::policy::PictureChoices, crate::Unshowable> {
        self.answers_now(&self.request_for(source))
    }

    /// The request of the answers for `source` with the settings and the
    /// scanlines of the engine.
    pub fn request_for(&self, source: &SourceGeometry) -> AnswerRequest {
        AnswerRequest {
            sources: vec![*source],
            settings: self.inputs.settings,
            scanlines: self.scanlines,
        }
    }

    /// The answers of `request`, from the cache, or `None` while they are
    /// in work: a request that the cache does not hold starts its work,
    /// which [`Self::step_answers`] makes a few decisions at a time. The
    /// cache holds the answers until an input of the engine changes.
    pub fn answers(
        &self,
        request: &AnswerRequest,
    ) -> Option<Result<neptron_modeline::policy::PictureChoices, crate::Unshowable>> {
        self.answers
            .get(self.answers_generation, self.answer_orientation(), request)
            .map(|done| done.map_err(crate::Unshowable::Policy))
    }

    /// Makes at most `budget` decisions of the answers in work: of the
    /// first request of `waited` in work (the page on show, then the
    /// prompt), else of the oldest request in work. The requests of
    /// `waited` stay in the cache. Returns whether a request got its
    /// answers.
    pub fn step_answers<'r>(
        &self,
        waited: impl IntoIterator<Item = &'r AnswerRequest> + Clone,
        budget: usize,
    ) -> bool {
        self.answers.step(
            self.answers_generation,
            self.answer_orientation(),
            waited,
            |work| {
                work.step(
                    self.inputs.monitor.profile(),
                    &self.inputs.caps,
                    |mode| self.inputs.check(mode).map(drop),
                    budget,
                )
            },
        )
    }

    /// The steps of [`Self::step_answers`] that ran work so far.
    pub fn answer_runs(&self) -> u64 {
        self.answers.runs()
    }

    /// Whether answers are in work.
    pub fn answers_in_work(&self) -> bool {
        self.answers.working()
    }

    /// The answers of `request`, with its work finished at once: for a set
    /// that must be judged now, such as a value set from the control
    /// protocol.
    pub fn answers_now(
        &self,
        request: &AnswerRequest,
    ) -> Result<neptron_modeline::policy::PictureChoices, crate::Unshowable> {
        loop {
            if let Some(done) = self.answers(request) {
                return done;
            }
            while !self.step_answers([request], usize::MAX) {}
        }
    }

    /// The winner that `settings` would give for the core source `source`
    /// on the monitor and the content of the engine, with no change to the
    /// engine. `None` when no proposal validates.
    pub fn winner_with(
        &self,
        source: &SourceGeometry,
        settings: &PolicySettings,
    ) -> Option<neptron_modeline::policy::Proposal> {
        self.inputs
            .decide_with(&self.plan_source(source), settings)
            .winner
            .map(|chosen| chosen.proposal)
    }

    /// The answer of `neptron_modeline::policy::offer` for the settings
    /// and the scanlines of the engine.
    pub fn offer(
        &self,
        source: &SourceGeometry,
    ) -> Result<neptron_modeline::policy::Offer, crate::Unshowable> {
        self.inputs.offer(
            &self.answer_orientation().display_source(source),
            self.scanlines,
        )
    }

    /// A modeset of a monitor, settings or retry change that did not reach
    /// the display is decided again on the next frame. A geometry or
    /// launch modeset needs no help: its source asks again.
    fn keep_trigger(&mut self, trigger: Trigger) {
        if !matches!(trigger, Trigger::Geometry | Trigger::Launch) && self.redo.is_none() {
            self.redo = Some(trigger);
        }
    }

    /// A geometry or launch modeset blocks its source; under a refused mode
    /// on screen it also counts toward [`MODESET_ATTEMPTS`]. Any other is
    /// tried again, up to [`MODESET_ATTEMPTS`] in all.
    fn after_device_error(&mut self, trigger: Trigger, source: SourceGeometry) {
        if matches!(trigger, Trigger::Geometry | Trigger::Launch) {
            if self.refused_on_screen {
                self.failed_attempts += 1;
            }
            self.blocked = Some(source);
            return;
        }
        self.failed_attempts += 1;
        if self.failed_attempts < MODESET_ATTEMPTS {
            self.keep_trigger(trigger);
        } else {
            self.blocked = Some(source);
        }
    }

    fn invalidate(&mut self, trigger: Trigger) {
        self.failed_attempts = 0;
        self.blank_failures = 0;
        self.blank_due = false;
        self.generation += 1;
        self.commit = None;
        self.cache.clear();
        self.blocked = None;
        self.request = None;
        self.redo = Some(trigger);
        self.check_on_screen(trigger);
    }

    /// Judges the mode on the display with the new inputs, and records a
    /// refusal.
    fn check_on_screen(&mut self, trigger: Trigger) {
        let Some(current) = &self.current else {
            return;
        };
        let Err(refusal) = self.inputs.check(&current.read_back) else {
            self.refused_on_screen = false;
            return;
        };
        self.refused_on_screen = true;
        let request = Request {
            source: current.source,
            asked_frame: self.frame,
            stable: 1,
        };
        let record = self.record(trigger, request, None, None);
        self.trace.push(SwitchRecord {
            outcome: Outcome::Kept(Unshowable::CurrentRefused(refusal)),
            ..record
        });
    }

    fn refused_by_driver(&mut self, mode: Modeline) {
        if !self.inputs.driver_refused.contains(&mode) {
            self.inputs.driver_refused.push(mode);
        }
        self.generation += 1;
        self.answers_generation += 1;
        self.commit = None;
        self.cache.clear();
        self.redo = Some(Trigger::Retry);
    }

    /// The driver may round the pixel clock. It must keep the size and the
    /// scan, and the mode it reports must still pass the validator.
    fn read_back_holds(&self, requested: &Modeline, read_back: &Modeline) -> bool {
        let same_shape = read_back.hactive == requested.hactive
            && read_back.vactive == requested.vactive
            && read_back.interlace == requested.interlace
            && read_back.doublescan == requested.doublescan;
        same_shape && self.check_read_back(read_back).is_ok()
    }

    fn check_read_back(&self, read_back: &Modeline) -> Result<ValidatedMode, Rejection> {
        if let Some(veto) = &self.inputs.veto {
            veto(read_back)?;
        }
        validate(read_back, self.inputs.monitor.profile(), &self.inputs.caps)
    }

    fn decision(&self, index: usize) -> Option<&Decision> {
        self.cache.get(index)
    }

    fn record(
        &self,
        trigger: Trigger,
        request: Request,
        winner: Option<Chosen>,
        reasons_from: Option<usize>,
    ) -> SwitchRecord {
        let decision = reasons_from.and_then(|i| self.decision(i));
        SwitchRecord {
            asked_frame: request.asked_frame,
            decided_frame: self.frame,
            count: 1,
            shown_frame: None,
            gap_ns: None,
            trigger,
            source: request.source,
            previous: self.current.as_ref().map(|c| *c.chosen.token.mode()),
            winner,
            read_back: None,
            rate_drift_mhz: None,
            outcome: Outcome::ScaleOnly,
            dropped: decision.map(Decision::dropped).unwrap_or_default(),
            refused: decision.map(|d| d.refused.clone()).unwrap_or_default(),
        }
    }
}

impl Odren {
    /// The caps of the policy and the validator: the monitor's limit on
    /// `gpu`, with interlace only when the output choice allows it.
    fn limited_caps(&self, gpu: &GpuCaps) -> GpuCaps {
        let caps = self.inputs.monitor.caps_for(gpu);
        GpuCaps {
            interlace: caps.interlace && self.interlace_allowed,
            ..caps
        }
    }
}

#[cfg(test)]
mod tests {
    use neptron_testkit::preset::{CAPS_LOW_CLOCK, monitor_preset};
    use neptron_types::Rotation;

    use super::*;

    const SNES: SourceGeometry = SourceGeometry {
        width: 256,
        height: 224,
        refresh_mhz: 60_099,
        aspect_milli: 1_333,
        interlaced: false,
        rotation: Rotation::R0,
    };

    fn monitor(id: &str) -> Monitor {
        Monitor::Profile(monitor_preset(id).unwrap())
    }

    #[test]
    fn an_order_from_older_inputs_is_not_authorized() {
        let mut odren = Odren::new(
            &CAPS_LOW_CLOCK,
            monitor("pc_31_120"),
            PolicySettings::default(),
            true,
        );
        assert_eq!(odren.on_frame(SNES), Directive::Modeset);
        let order = odren.pending_order().unwrap();
        assert!(odren.authorize(&order).is_some());
        odren.set_monitor(&CAPS_LOW_CLOCK, monitor("pc_31_120"));
        assert!(odren.authorize(&order).is_none());
        assert!(odren.pending_order().is_none());
    }

    /// The device errors under a refused mode end with the blank: they
    /// counted for that refused mode, which is gone.
    #[test]
    fn a_blank_ends_the_count_of_failed_attempts() {
        let mut odren = Odren::new(
            &CAPS_LOW_CLOCK,
            monitor("pc_31_120"),
            PolicySettings::default(),
            true,
        );
        odren.refused_on_screen = true;
        odren.failed_attempts = MODESET_ATTEMPTS;
        odren.on_blank(&Err(DisplayError::Device {
            operation: "blank",
            reason: "EIO".to_owned(),
        }));
        assert_eq!(odren.failed_attempts, MODESET_ATTEMPTS, "a failed blank");
        odren.on_blank(&Ok(()));
        assert_eq!(odren.failed_attempts, 0);
        assert!(!odren.refused_on_screen);
    }

    #[test]
    fn the_interlace_of_the_output_choice_limits_the_caps_and_comes_back() {
        let gpu = GpuCaps {
            interlace: true,
            ..CAPS_LOW_CLOCK
        };
        let mut odren = Odren::new(&gpu, monitor("generic_15"), PolicySettings::default(), true);
        assert!(odren.caps().interlace);
        odren.set_interlace(&gpu, false);
        assert!(!odren.caps().interlace);
        odren.set_monitor(&gpu, monitor("arcade_15"));
        assert!(!odren.caps().interlace, "a new monitor keeps the choice");
        odren.set_interlace(&gpu, true);
        assert!(odren.caps().interlace, "on again with no new display");
        let progressive = GpuCaps {
            interlace: false,
            ..gpu
        };
        odren.set_monitor(&progressive, monitor("generic_15"));
        odren.set_interlace(&progressive, true);
        assert!(
            !odren.caps().interlace,
            "never on where the display has it off"
        );
    }

    #[test]
    fn an_engine_made_with_no_interlace_has_none_from_its_first_frame() {
        let gpu = GpuCaps {
            interlace: true,
            ..CAPS_LOW_CLOCK
        };
        let odren = Odren::new(
            &gpu,
            monitor("generic_15"),
            PolicySettings::default(),
            false,
        );
        assert!(!odren.caps().interlace);
        let mut odren = Odren::new(&gpu, monitor("generic_15"), PolicySettings::default(), true);
        assert!(odren.caps().interlace);
        odren.set_interlace(&gpu, false);
        assert!(!odren.caps().interlace);
    }

    #[test]
    fn a_change_of_the_interlace_choice_decides_again() {
        let gpu = GpuCaps {
            interlace: true,
            ..CAPS_LOW_CLOCK
        };
        let mut odren = Odren::new(&gpu, monitor("pc_31_120"), PolicySettings::default(), true);
        assert_eq!(odren.on_frame(SNES), Directive::Modeset);
        let order = odren.pending_order().unwrap();
        odren.set_interlace(&gpu, false);
        assert!(
            odren.authorize(&order).is_none(),
            "an order of the old caps"
        );
    }
}
