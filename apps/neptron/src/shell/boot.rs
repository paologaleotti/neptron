//! The start of a run, before the first frame: settings, presets, the
//! detected output, the library, the guard and the stage.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::SystemTime;

use neptron_backend::{AudioSink, Clock, ContextOffer, Display, InputSource};
use neptron_input::PadRoster;
use neptron_input::{Hotkeys, PortStates};
use neptron_library::disc::{self, Region};
use neptron_library::{Catalog, CoreDef, MachineClass, Offers, OptionRule, TallFrameScan};
use neptron_session::saves::{KeptFiles, SaveRoots};
use neptron_session::{
    Devices as SessionDevices, GameLaunch, InternalScale, PadSetup, RuleOption, Session,
    SessionOptions, StateSetup, VideoSetup,
};
use neptron_settings::{Level, Storage};
use neptron_ui::screens::Screens;
use neptron_ui::snapshot::{DisplayInfo, NoticeKind, ProfileEntry, ProfileId};
use neptron_ui::{SceneCanvas, Snapshot, Theme, UiFrame};
use neptron_video::{
    Content, DisplayConfig, Guard, GuardEvent, GuardRecord, SafeReason, ScanlineSettings,
    VideoEngine, VideoStatusText,
};

use super::{ControlInput, Devices, GameStage, ListStage, Runtime, Shell, Stage};
use crate::bios_offers::{BiosOffers, GameSets};
use crate::config::{Config, GameContext};
use crate::display::{Detected, DisplayNotice, MonitorError};
use crate::display_watch::DisplayWatch;
use crate::game_files::{self, GameFiles};
use crate::heartbeat::PROMPT_HUNG_NOTICE;
use crate::library::{Library, ScanKind, console_timing, runs_arcade_boards};
use crate::nav::Navigator;
use crate::network::{NetworkInfo, NetworkWatch};
use crate::notices::ShownNotices;
use crate::outbox::{Outbox, Places};
use crate::pad_maps::PadMapsFile;
use crate::pad_notes::PadNotes;
use crate::paths::Paths;
use crate::presets::Presets;
use crate::record;
use crate::relaunch::{GameRef, NextRun, PadRecord};
use crate::storage::StorageStatus;
use crate::{gl_offer, start_failure};

/// A run that cannot start. The binary reports it and exits; the launcher
/// starts it again after its backoff.
#[derive(Debug, thiserror::Error)]
pub enum BootError {
    /// The built-in system and core definitions do not load.
    #[error("the system and core definitions do not load: {0}")]
    Catalog(#[from] neptron_library::CatalogError),
    /// No safe monitor profile exists.
    #[error(transparent)]
    Monitor(#[from] MonitorError),
    /// The settings and the policy disagree.
    #[error("the settings do not map to the policy: {0}")]
    Settings(#[from] neptron_video::SettingsError),
    /// A board run has no screen type inside the class of its answer in
    /// the presets of the run.
    #[error(transparent)]
    ScreenType(#[from] crate::video_output::NoScreenType),
    /// The writer thread cannot start.
    #[error("cannot start the writer thread: {0}")]
    Writer(#[source] std::io::Error),
}

/// What [`Shell::boot`] gives.
pub enum Booted<D: Display, S: AudioSink, I: InputSource + PadRoster, C: Clock + Clone> {
    /// The run is ready for its first frame.
    Ready(Box<Shell<D, S, I, C>>),
    /// The game did not start, and the display went with it: the run ends
    /// with a relaunch to the game list, which shows why.
    Relaunch {
        /// The relaunch to the game list, with the notice.
        next: NextRun,
        /// The lines for the log: the notice, and the error lines of the
        /// core.
        log: Vec<String>,
    },
}

/// What the start found, for the notices of the first frame.
struct Found {
    issues: Vec<(NoticeKind, String)>,
}

impl<D: Display, S: AudioSink, I: InputSource + PadRoster, C: Clock + Clone> Shell<D, S, I, C> {
    /// Starts a run: the game list when `next` names no game, else that
    /// game. `next` is the relaunch file of the run before; `None` is a new
    /// boot. The guard record is written before the first modeset.
    ///
    /// # Errors
    ///
    /// [`BootError`].
    pub fn boot(
        paths: Paths,
        devices: Devices<D, S, I, C>,
        mut runtime: Runtime,
        next: Option<NextRun>,
    ) -> Result<Booted<D, S, I, C>, BootError> {
        let mut found = Found { issues: Vec::new() };
        let imported = std::mem::take(&mut runtime.boot_file);
        let start_log = std::mem::take(&mut runtime.start_log);
        found.warn_all(runtime.notices.iter().cloned());
        // The guard boots and its record is written before every step
        // that can fail for a reason other than the display, so a start
        // that fails later still counts as a boot.
        let presets = load_presets(&paths.monitors(), &mut found);
        let machine = runtime
            .machine
            .unwrap_or_else(|| crate::machine::detect(&paths.sysfs));
        runtime.machine = Some(machine);
        // A system has one core on each machine class; the catalog of the
        // run keeps the core of this machine, and drops a system that has
        // none here.
        let catalog = match runtime.catalog.take() {
            Some(catalog) => catalog,
            None => Catalog::builtin()?,
        }
        .for_machine(machine);
        let storage_status = match StorageStatus::read(&paths.run) {
            Ok(status) => status,
            Err(e) => {
                found.warn(e.to_string());
                None
            }
        };
        // Before any game: the launch takes the place of the saves from
        // it, and the move runs before the frame loop.
        let saves = crate::share_saves::at_start_on_disk(&paths, storage_status.as_ref());
        let game = next.as_ref().and_then(|n| n.game.clone());
        let storage = Storage::new(paths.config());
        let mut game_log = Vec::new();
        let files = game.as_ref().map(|g| {
            let mut issues = Vec::new();
            let files = game_files::find(&paths.roms(), &catalog, g, &mut issues);
            found.warn_all(issues);
            game_log.extend(files.long_folder.clone());
            if files.adopt_flat {
                adopt_flat_settings(&storage, &g.system, &files, &mut found);
            }
            files
        });
        let context = game.as_ref().zip(files.as_ref()).map(|(g, f)| {
            let (console, issue) =
                console_timing(&catalog, &g.system, &f.stem, &paths.arcade_folder());
            found.warn_all(issue);
            GameContext::at_launch(
                g.system.clone(),
                f.key(),
                runs_arcade_boards(&catalog, &g.system),
                catalog
                    .system(&g.system)
                    .map(|s| s.widths.clone())
                    .unwrap_or_default(),
                console,
            )
        });
        // Read before the stage, which takes the catalog: the files that
        // the player has now give the values that the pages list and that
        // a launch holds.
        let game_sets = game.as_ref().zip(files.as_ref()).map(|(g, f)| {
            bios_game_sets(&catalog, &paths, &g.system, paths.game(&g.path), &f.stem)
        });
        let BiosOffers {
            offers,
            issues: bios_issues,
        } = crate::bios_offers::read(&catalog, &paths.roms(), &paths.bios(), game_sets.as_ref());
        let (mut config, issues) = Config::load(&storage, context);
        found.warn_all(issues);
        found.warn_all(config.load_systems(&storage, &crate::core_pages::settable_ids(&catalog)));
        let (shown_notices, issue) = ShownNotices::load(&paths.notices());
        found.warn_all(issue);
        let (pad_notes, pad_notes_issue) = PadNotes::load(&paths.pad_notes());
        let (pad_maps, pad_maps_issues) = PadMapsFile::load(&paths.pad_maps());
        if let Some(reason) = pad_maps.locked() {
            found.warn(format!(
                "{reason}. The controller layouts are not used, and a new one is not kept."
            ));
        }
        if let Some(reason) = pad_maps.newer() {
            found.warn(format!(
                "{reason}. Its controller layouts are not used. A new layout starts a new file and keeps the old one as pads.toml.bak."
            ));
        }
        let (controllers, controllers_issues) = crate::controllers::load(&paths.controllers());
        let (layouts, layouts_issues) = crate::layouts::load(&paths.layouts());
        if let Some(notice) = next.as_ref().and_then(|n| n.notice.clone()) {
            found.issues.push((NoticeKind::Error, notice));
        }
        if runtime.prompt_hung {
            found
                .issues
                .push((NoticeKind::Info, PROMPT_HUNG_NOTICE.to_owned()));
        }
        let place = runtime
            .video
            .as_ref()
            .and_then(crate::video_start::RunVideo::place_identity);
        // The output the backend drives, so the EDID and the class are
        // those of the display on the wire.
        let mut detected = Detected::read_on(
            &paths.sysfs,
            runtime.card.as_deref(),
            &runtime.output,
            runtime.subconnector.as_deref(),
        )
        .with_tv(runtime.tv_standards.clone())
        .with_place(place.clone())
        .with_wire(runtime.drives_wire);
        detected.fit_to(devices.display.caps());
        let here = record::Place {
            output: runtime.output.clone(),
            monitor: detected.identity(),
        };
        let (mut record, places) = load_record(&paths, &detected, &presets, &here, &mut found);
        // A board run takes only a screen type inside the class of its
        // answer: the setting outside it stays in the file, unused. The
        // presets load once per run, so this check covers every later
        // screen type of the run.
        if let Some(answer) = runtime.video.as_ref().and_then(|v| v.board) {
            crate::video_output::default_screen_type(answer, &presets)?;
        }
        let (setting, board_notice) = match runtime.video.as_ref() {
            Some(video) => video.screen_type(&config.monitor(), &presets),
            None => (config.monitor(), None),
        };
        if next.is_none() {
            found.warn_all(board_notice);
        }
        let start = detected.guard_start(
            &presets,
            &setting,
            &config.tv(),
            record.last_known_good.take(),
        )?;
        record.last_known_good = start.last_known_good;
        let safe = start.safe;
        let trusted = start.trusted;
        // A relaunch is a run of the same boot: the first run said it.
        if next.is_none() && detected.is_tv() && config.monitor() != crate::display::AUTO {
            found.warn(format!(
                "display.monitor {:?} has no effect on a TV output: display.tv sets its standard.",
                config.monitor()
            ));
        }
        // A game run can end with no quick menu, so its notices may never
        // show: only a list run gathers them, and so records them.
        let mut display_notices = Vec::new();
        if game.is_none() {
            display_notices = detected.display_notices(&presets, &setting);
            if let Some(e) = &start.wanted_error {
                display_notices.push(detected.wanted_error_notice(e, &setting, &safe.monitor));
            }
        }
        let display_seen = DisplaySeen::of(&paths, display_notices, &mut found);
        let monitor = start.wanted;
        let no_screen_type = monitor.lacks_screen_type();
        // Only a new boot beeps for a start on no signal: a relaunch
        // continues a boot that beeped.
        let new_boot = next.is_none() && !runtime.prompt_hung;
        config.set_monitor_profile(&monitor.profile().id);
        let settings = config.global_policy().unwrap_or_else(|e| {
            found.warn(format!("{e}; the safe picture mode applies"));
            safe.settings
        });
        let wanted = DisplayConfig { monitor, settings };
        let wanted_monitor = wanted.monitor.clone();
        let scanlines = config.scanlines().unwrap_or_else(|e| {
            found.warn(format!("{e}; no scanlines are drawn"));
            ScanlineSettings::OFF
        });
        let flicker_filter = config.flicker_filter().unwrap_or_else(|e| {
            found.warn(format!("{e}; the flicker filter is off"));
            false
        });
        let frame = Rc::new(Cell::new(0));
        let queue = Rc::new(RefCell::new(VecDeque::new()));
        let mut source = devices.input;
        // Before the first poll, so every pad opens with its map.
        source.set_player_maps(pad_maps.maps());
        let input = ControlInput::new(source, queue.clone(), frame.clone());

        let now_ns = devices.clock.now_ns();
        let (stage, guard, mut step, library, game_mhz) = match &game {
            None => {
                let mut engine = VideoEngine::new(
                    devices.display,
                    wanted.monitor.clone(),
                    wanted.settings,
                    crate::video_start::run_interlace(runtime.video.as_ref()),
                );
                engine.set_scanlines(scanlines);
                engine.set_flicker_filter(flicker_filter);
                // Before the guard sets the first mode: the first picture
                // of the boot is already turned.
                engine.set_content(Content::Menu);
                engine.set_orientation(config.orientation());
                // A return from a game is a run of the same boot: the first
                // run had the boot prompt, so this one never prompts. A
                // start after a run that hung with a change that waited
                // continues that boot too: the change is not kept, and the
                // hang is no failed boot.
                let start = if next.is_some() || runtime.prompt_hung {
                    Guard::continue_boot
                } else {
                    Guard::boot
                };
                let (guard, step) =
                    start(record, wanted, safe.clone(), trusted, now_ns, &mut engine);
                let mut hotkeys = Hotkeys::new();
                hotkeys.set_start_hold_ns(config.start_hold_ns());
                let list = ListStage {
                    engine,
                    input,
                    audio: devices.audio,
                    ports: PortStates::new(),
                    hotkeys,
                    fired: Vec::new(),
                };
                (Stage::List(Box::new(list)), guard, step, None, None)
            }
            // A game run follows a relaunch file, so the run before it
            // has counted this boot already, and it had the boot prompt:
            // the game run starts on what was kept, with no prompt.
            Some(reference) => {
                // Made above for every game.
                let files = files.clone().unwrap_or_else(|| GameFiles::of(reference));
                let (mut library, issue) = Library::load(
                    catalog.clone(),
                    &paths.library_cache(),
                    &paths.arcade_folder(),
                );
                found.warn_all(issue);
                // The BIOS files page of the quick menu surveys the folder
                // when it opens, on a thread of the library.
                library.set_bios_folder(paths.bios());
                library.set_core_systems(paths.core_systems());
                // Taken before the launch takes the input: a launch that
                // fails gives the order of the players back to the list.
                let pads = PadRecord::list(&input.roster());
                let mut display = devices.display;
                let offer = gl_offer::kept_offer(&paths.gl_offer(), &mut display, &mut |w| {
                    found.warn(w);
                });
                let launched = launch(
                    &paths,
                    &library,
                    (&config, &offers),
                    reference,
                    &files,
                    &wanted,
                    &runtime,
                    saves.share_works,
                    SessionDevices {
                        audio: devices.audio,
                        input,
                        clock: devices.clock.clone(),
                    },
                    (display, offer),
                );
                let mut game = match launched {
                    Ok(game) => {
                        found.warn_all(start_failure::fallback_line(
                            game.session.host().hw_refusal(),
                        ));
                        // A core can log why it failed and still run its
                        // own error screen as a game.
                        game_log.extend(start_failure::core_log(game.session.start_errors()));
                        game_log
                            .extend(start_failure::lost_lines(game.session.start_dropped_logs()));
                        game_log.extend(game.session.disc_issues().iter().cloned());
                        game_log.extend(
                            game.session
                                .save_notes()
                                .iter()
                                .map(|note| format!("saves: {note}")),
                        );
                        if let Some((system, core)) = library.resolve(&reference.system) {
                            game_log.extend(crate::core_pages::launch_lines(
                                core,
                                &system.folder,
                                machine,
                                &config,
                                &game.session.host().held_option_report(),
                                &offers,
                            ));
                        }
                        runtime.pulse.enter_game();
                        game
                    }
                    Err((text, mut log)) => {
                        log.insert(0, text.clone());
                        return Ok(Booted::Relaunch {
                            next: NextRun {
                                pads,
                                game: None,
                                notice: Some(text),
                            },
                            log,
                        });
                    }
                };
                // The rate at the launch decides the TV standard of the game
                // for the whole run.
                let game_mhz = game.session.source().refresh_mhz;
                let monitor = super::sixty_hz::game_monitor(
                    &detected,
                    &config,
                    wanted.monitor.clone(),
                    game_mhz,
                );
                let (guard, step) = Guard::continue_boot(
                    record,
                    DisplayConfig {
                        monitor,
                        settings: wanted.settings,
                    },
                    safe.clone(),
                    trusted,
                    now_ns,
                    game.session.video_mut(),
                );
                (
                    Stage::Game(Box::new(game)),
                    guard,
                    step,
                    Some(library),
                    Some(game_mhz),
                )
            }
        };
        // A record in a RAM folder still counts the failed boots of this
        // power cycle, so safe mode comes after crashes as on a partition,
        // and a new power cycle has no last known good: its boot prompt
        // reverts to the safe default. Only a write that fails is a boot
        // that counts nothing.
        let mut places = places;
        let unrecorded = step.save.take().and_then(|saved| {
            places = record::merge(&places, &here, saved.last_known_good.as_ref());
            record::save(&paths.guard_record(), &saved, &places)
                .err()
                .map(|e| {
                    format!(
                        "Safe mode: the guard record cannot be written ({e}). This start uses the safe picture."
                    )
                })
        });
        let library = match library {
            Some(library) => library,
            None => {
                let (mut library, issue) =
                    Library::load(catalog, &paths.library_cache(), &paths.arcade_folder());
                found.warn_all(issue);
                // A relaunch file and the marker of a full scan mean that
                // the cache comes from this power cycle: every change since
                // came through this device. A cache of an earlier power
                // cycle may miss a change made on another computer, whose
                // exFAT driver may leave the folder times.
                let kind = if next.is_some() && paths.library_scanned().exists() {
                    ScanKind::Check
                } else {
                    ScanKind::Boot
                };
                library.set_bios_folder(paths.bios());
                library.set_core_systems(paths.core_systems());
                if let Err(e) = library.start_scan(paths.roms(), kind, SystemTime::now()) {
                    found.warn(format!("the game scan did not start: {e}"));
                }
                library
            }
        };
        let outbox = Outbox::start(Places {
            config: paths.config(),
            record: paths.guard_record(),
            cache: paths.library_cache(),
            scanned: paths.library_scanned(),
            share_request: paths.share_format_request(),
            notices: paths.notices(),
            pad_notes: paths.pad_notes(),
            pad_maps: paths.pad_maps(),
            boot: paths.boot.clone(),
            template: paths.boot_template(),
            sysfs: paths.sysfs.clone(),
            light_waits: true,
        })
        .map_err(BootError::Writer)?;
        let share_offer = storage_status
            .as_ref()
            .and_then(StorageStatus::format_offer);
        // The first read starts now, so the Network panel has its rows when
        // the player opens it.
        let (network, network_info) =
            match NetworkWatch::start(paths.run.clone(), paths.state.clone()) {
                Ok(watch) => {
                    watch.request();
                    (Some(watch), None)
                }
                Err(e) => (
                    None,
                    Some(NetworkInfo::Unknown {
                        reason: format!("the reader thread did not start: {e}"),
                    }),
                ),
            };
        let display_watch = match DisplayWatch::start(
            paths.sysfs.clone(),
            runtime.card.clone(),
            runtime.output.clone(),
            runtime.probe.take(),
        ) {
            Ok(watch) => Some(watch),
            Err(e) => {
                found.warn(format!(
                    "Another screen is not seen during the run: the watch did not start ({e})."
                ));
                None
            }
        };
        let theme = load_theme(&paths.skin(), &mut found);
        let video_menu = runtime.video.as_ref().map(|video| crate::pages::VideoMenu {
            entries: crate::video_output::menu_entries(
                &video.facts,
                &video.current,
                &video.displays,
            ),
            power: runtime.power,
            blocked: video.blocked.clone(),
            interlace: video.interlace,
            board: video.board,
        });
        let screensaver =
            super::screensaver::Screensaver::new(now_ns, config.screensaver_timeout_ns());
        let beeper = crate::beep::Beeper::new(runtime.tones.clone());
        let snap = empty_snapshot(runtime.version);
        let mut shell = Shell {
            paths,
            config,
            presets,
            detected,
            safe,
            library,
            guard,
            display_watch,
            stage,
            clock: devices.clock,
            runtime,
            screens: Screens::new(theme),
            ui: UiFrame::new(),
            canvas: SceneCanvas::new(),
            spare_canvas: None,
            snap,
            nav: Navigator::new(),
            actions: Vec::with_capacity(16),
            events: Vec::with_capacity(256),
            outbox,
            pending: Vec::new(),
            status_text: VideoStatusText::default(),
            shown_mode: None,
            shown_safe: false,
            now_ns,
            menu_hotkey: false,
            picture_notice: super::PictureNotice::Launch,
            speed_notices: crate::speed_notice::SpeedNotices::new(),
            speed_notice_ids: [None; crate::speed_notice::SPEED_CAUSES],
            keep_batch: super::pair::KeepBatch::default(),
            page_ask: None,
            picture_edit: None,
            keep_asks: Vec::new(),
            last_answers: None,
            shown_notices,
            pad_notes,
            pad_maps,
            controllers,
            layouts,
            head_pad: None,
            mapping: None,
            pads_reread: false,
            next_mapping: 0,
            pad_test: None,
            next_pad_test: 0,
            button_choice: None,
            visit_overrides: None,
            button_moves: Default::default(),
            input_notices: Vec::with_capacity(INPUT_NOTICES_CAPACITY),
            next_notice: 1,
            unchecked_launch: None,
            restart_notice: None,
            offers,
            bios_seen: 0,
            frame,
            control_queue: queue,
            log: VecDeque::new(),
            here,
            places,
            share_offer,
            format_request: super::FormatRequest::None,
            network,
            network_info,
            network_next_ns: 0,
            name_next_ns: crate::network::NAME_CHECK_NS,
            name_info: crate::network::NameInfo::default(),
            name_notices: super::NameNotices::default(),
            network_shown: false,
            network_requests: 0,
            network_builds: 0,
            replug: crate::display_watch::ReplugFilter::for_place(place),
            display_next_ns: 0,
            pad_changes: 0,
            screensaver,
            game_mhz,
            sixty_hz_asking: false,
            first_run_ns: next.is_none().then_some(now_ns),
            video_change: None,
            interlace_change: None,
            beeper,
            cue_muted: false,
            video_menu,
            outcome: None,
        };
        shell.first_snapshot();
        shell.sync_form();
        for line in start_log {
            shell.log(line);
        }
        for line in bios_issues {
            shell.log(line);
        }
        for line in imported.log {
            shell.log(line);
        }
        for line in game_log {
            shell.log(line);
        }
        for line in &display_seen.log {
            shell.log(line.clone());
        }
        // A relaunch is a run of the same boot: its first run showed the
        // problems already.
        if next.is_none() {
            found.warn_all(imported.problems);
            for text in imported.info {
                found.issues.push((NoticeKind::Info, text));
            }
        } else {
            for problem in imported.problems.into_iter().chain(imported.info) {
                shell.log(problem);
            }
        }
        if let Some(issue) = pad_notes_issue {
            shell.log(format!("input: {issue}"));
        }
        for issue in pad_maps_issues {
            shell.log(format!("input: {issue}"));
        }
        for issue in controllers_issues {
            shell.log(format!("input: controllers.toml: {issue}"));
        }
        for issue in layouts_issues {
            shell.log(format!("input: layouts.toml: {issue}"));
        }
        for issue in shell.config.letter_issues() {
            shell.log(format!("input: {issue}"));
        }
        shell.apply_controls();
        if let n @ 1.. = shell.pad_maps.unusable() {
            shell.log(format!(
                "input: {n} stored layouts lack a direction, A or B and are not used"
            ));
        }
        if let Some(NetworkInfo::Unknown { reason }) = &shell.network_info {
            // The panel shows `Not known` for this run; the run goes on.
            let line = format!("network: {reason}");
            shell.log(line);
        }
        if let Some(GuardEvent::SafeMode(reason)) = step.event.take() {
            shell.start_in_safe_mode(reason);
        }
        // An event of the guard that puts no signal on the engine plays the
        // tone in `on_guard`; a start on no signal with no event does not.
        let silent_start = step.event.is_none();
        if no_screen_type {
            let why = crate::display::MonitorError::NoScreenType;
            shell.log(format!("display: {why}"));
        }
        shell.on_guard(step, now_ns);
        if let Some(text) = unrecorded {
            // A boot that cannot count itself could fail again and again
            // and never reach safe mode, so it starts in the safe default.
            shell.safe_for_this_run(text);
        }
        // After the safe default of a record that cannot be written, so a
        // boot on no signal plays one tone in every case.
        if new_boot && silent_start && shell.guard.active().monitor.gives_no_signal() {
            shell.play_cue();
        }
        let power = shell.runtime.power;
        for line in &saves.log {
            shell.log(line.clone());
        }
        for text in crate::share_saves::notices(&saves, &shell.paths.saves_inside_told()) {
            let kind = if text == crate::share_saves::MOVED_NOTICE {
                NoticeKind::Info
            } else {
                NoticeKind::Warning
            };
            found.issues.push((kind, text.to_owned()));
        }
        for text in storage_status.iter().flat_map(|s| s.notices(power)) {
            shell.log(format!("storage: {text}"));
            let kind = if text == crate::storage::FORMATTED_NOTICE {
                NoticeKind::Info
            } else {
                NoticeKind::Warning
            };
            found.issues.push((kind, text));
        }
        if shell.in_game() {
            let settings = shell.config.policy()?;
            if let Some(step) =
                shell.with_engine(|guard, engine| guard.follow_settings(settings, engine))
            {
                shell.on_guard(step, now_ns);
            }
            if shell.asks_sixty_hz(&wanted_monitor) {
                shell.ask_sixty_hz(now_ns);
            }
        }
        for (kind, text) in found.issues {
            shell.notice(kind, text);
        }
        // Only now: a boot that stops before its notices are in the run
        // must not hide them from the next run.
        if let Some(line) = display_seen.record() {
            shell.log(line);
        }
        Ok(Booted::Ready(Box::new(shell)))
    }

    /// The notice of a start in safe mode, once per power cycle: every
    /// relaunch and every restart of the launcher starts in it again, and
    /// the notice would stand in the way each time. It plays no tone; the
    /// tone confirms a hold of the blind recovery.
    fn start_in_safe_mode(&mut self, reason: SafeReason) {
        self.log(format!("guard: start in safe mode ({reason:?})"));
        let marker = self.paths.safe_notice_shown();
        if marker.exists() {
            return;
        }
        // With no marker the next start of this power cycle shows the
        // notice again, which only repeats it.
        let _ =
            std::fs::create_dir_all(&self.paths.run).and_then(|()| std::fs::write(&marker, b""));
        self.notice(
            NoticeKind::Warning,
            super::guard_events::safe_text(reason).to_owned(),
        );
    }

    fn first_snapshot(&mut self) {
        self.snap.systems = self.library.systems();
        self.snap.profiles = self
            .presets
            .profiles()
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let name = crate::presets::screen_type_name(&p.id).map_or(p.id.as_str(), |n| n.0);
                ProfileEntry::new(profile_id(i), name)
            })
            .collect();
        self.snap.display = Some(DisplayInfo::new(self.runtime.output.clone(), String::new()));
        self.refresh_profile();
    }
}

/// The game of a game run for the BIOS row: the archive of the set and,
/// for a system of arcade boards, the archive of its parent from the
/// arcade index. An index that cannot be read gives no parent: the board
/// lookup of the same launch reports that file.
fn bios_game_sets(
    catalog: &Catalog,
    paths: &Paths,
    system: &str,
    file: PathBuf,
    stem: &str,
) -> GameSets {
    let mut archives = vec![format!("{stem}.zip")];
    if runs_arcade_boards(catalog, system)
        && let Some(core) = catalog.core_for(system)
    {
        let index = crate::library::index_file(&paths.arcade_folder(), &core.id);
        if let Ok(Some(parent)) = neptron_library::arcade::parent_of(&index, stem) {
            archives.push(format!("{parent}.zip"));
        }
    }
    GameSets {
        system: system.to_owned(),
        file,
        archives,
    }
}

impl Found {
    fn warn(&mut self, text: String) {
        self.issues.push((NoticeKind::Warning, text));
    }

    fn warn_all(&mut self, texts: impl IntoIterator<Item = String>) {
        for text in texts {
            self.warn(text);
        }
    }
}

/// The input notices one frame can take with no allocation: the queue of
/// the gamepad source and of the keyboard source, each with its count of
/// dropped notices.
const INPUT_NOTICES_CAPACITY: usize = 2 * (neptron_input::MAX_NOTICES + 1);

/// The profile number of the preset at `index`.
pub(super) fn profile_id(index: usize) -> ProfileId {
    ProfileId(u32::try_from(index).unwrap_or(u32::MAX))
}

/// The game name of a path under the ROM folder: the file name without its
/// extension, as the library and the settings files name a game.
pub(super) fn game_name(path: &str) -> String {
    Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(path)
        .to_owned()
}

/// Copies the flat settings file of a game in a folder to its own file,
/// when its own file is missing (see [`game_files`]). A failed copy is a
/// warning: the game then runs on the settings of its system.
fn adopt_flat_settings(storage: &Storage, system: &str, files: &GameFiles, found: &mut Found) {
    if let Err(e) = storage.copy_game_file(system, &files.stem, &files.key()) {
        found.warn(format!(
            "the earlier settings of {} are not copied to its folder: {e}",
            files.stem
        ));
    }
}

fn load_presets(dir: &Path, found: &mut Found) -> Presets {
    match Presets::load(dir) {
        Ok((presets, issues)) => {
            found.warn_all(issues.iter().map(ToString::to_string));
            presets
        }
        Err(e) => {
            found.warn(e.to_string());
            Presets::default()
        }
    }
}

/// The notices of the display that this run is the first of its boot to
/// give, and the record of their causes, which the end of the boot
/// writes. Each run of a boot detects the display again: a notice at
/// every game launch and every return to the list would only repeat it.
struct DisplaySeen {
    /// The lines for the log.
    log: Vec<String>,
    /// The record file in the run folder.
    path: PathBuf,
    /// The record with the causes of this run; `None` when it holds no
    /// new cause.
    shown: Option<ShownNotices>,
}

impl DisplaySeen {
    /// Puts the notices of `notices` whose cause no earlier run of this
    /// boot showed into `found`.
    fn of(paths: &Paths, notices: Vec<DisplayNotice>, found: &mut Found) -> Self {
        let path = paths.display_notices();
        let (mut shown, issue) =
            ShownNotices::load_as(&path, "the notices of the display show again in this boot");
        let mut log: Vec<String> = issue.map(|i| format!("display: {i}")).into_iter().collect();
        let fresh = shown.first_times(notices, |n| n.cause.as_str());
        let shown = (!fresh.is_empty()).then_some(shown);
        for notice in fresh {
            log.extend(notice.log);
            found.warn_all(notice.text);
        }
        Self { log, path, shown }
    }

    /// Writes the record, and gives the line for the log when the write
    /// fails.
    fn record(&self) -> Option<String> {
        let shown = self.shown.as_ref()?;
        crate::atomic::write(&self.path, shown.to_text().as_bytes())
            .err()
            .map(|e| {
                format!(
                    "display: cannot write {}: {e}; the notices of the display show again in the next run",
                    self.path.display()
                )
            })
    }
}

/// The record for this start at `here`, and the last known good of every
/// place, which every later write of the record keeps.
fn load_record(
    paths: &Paths,
    detected: &Detected,
    presets: &Presets,
    here: &record::Place,
    found: &mut Found,
) -> (GuardRecord, Vec<record::PlaceEntry>) {
    let stored = record::load(&paths.guard_record()).unwrap_or_else(|e| {
        found.warn(format!("{e}; the guard starts with no last known good"));
        record::Stored::default()
    });
    let record = record::for_place(&stored, here, |r| detected.rebuild(presets, r));
    (record, stored.places)
}

fn load_theme(path: &Path, found: &mut Found) -> Theme {
    let parsed = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read the skin {}: {e}", path.display()))
        .and_then(|text| {
            neptron_ui::skin::parse(&text).map_err(|e| format!("the skin {}: {e}", path.display()))
        });
    parsed.unwrap_or_else(|e| {
        found.warn(e);
        Theme::default()
    })
}

/// The pad of a game of `core`: its analog pad when it names one and
/// `analog` is on (`input.pad_type`), and the left stick as the D-pad when
/// its consoles have no stick.
pub(super) fn pad_setup(core: &CoreDef, analog: bool) -> PadSetup {
    PadSetup {
        device: core
            .pad_device
            .as_ref()
            .filter(|_| analog)
            .map(|pad| pad.id),
        stick_dpad: !core.stick,
    }
}

/// The rule options of `core` in the form of the session.
pub(super) fn rule_options(core: &CoreDef) -> Vec<RuleOption<'_>> {
    core.option_rules()
        .map(|(key, rule)| match rule {
            OptionRule::Cable { vga, interlaced } => RuleOption::Cable {
                key,
                vga,
                interlaced,
            },
            OptionRule::Region { pal, other } => RuleOption::Region { key, pal, other },
        })
        .collect()
}

/// A launch that failed: the notice of the game list, and the log lines.
type Failure = (String, Vec<String>);

/// Launches the game of a relaunch file. The error is the notice of the
/// game list and the log lines of the failure.
#[allow(clippy::too_many_arguments)]
fn launch<D: Display, S: AudioSink, I: InputSource + PadRoster, C: Clock + Clone>(
    paths: &Paths,
    library: &Library,
    (config, offers): (&Config, &Offers),
    reference: &GameRef,
    files: &GameFiles,
    wanted: &DisplayConfig,
    runtime: &Runtime,
    share_works: bool,
    devices: SessionDevices<S, ControlInput<I>, C>,
    (display, core_offer): (D, ContextOffer),
) -> Result<GameStage<D, S, I, C>, Failure> {
    let name = game_name(&reference.path);
    let (system, core) = library.resolve(&reference.system).ok_or_else(|| {
        let text = format!(
            "{name} did not start: the system {} is unknown.",
            reference.system
        );
        (text, Vec::new())
    })?;
    let machine = runtime.machine.unwrap_or(MachineClass::Pc);
    let options = core.resolve_options(
        &system.folder,
        machine,
        &config.core_values(Level::Game, &core.id),
        &config.core_values(Level::System, &core.id),
        offers,
    );
    let core_path = paths.core(&core.library);
    let content = paths.game(&reference.path);
    // A game the index does not list yet takes its file name; a disc game
    // then takes its name with no disc tag, as the list shows a group.
    let title = match library.find(reference) {
        None if system.has_discs() => files.stem.clone(),
        _ => library.title(reference),
    };
    let discs = crate::disc_launch::prepare(
        system,
        &content,
        &title,
        (&paths.bios(), &paths.core_system(&system.folder)),
        &crate::disc_launch::CoreLayout::of(core),
    )?;
    let system_dir = discs.system_dir.clone();
    let share_saves = paths.saves(&system.folder);
    let internal_saves = paths.internal_saves().join(&system.folder);
    let last_good = paths.last_good().join(&system.folder);
    let clean_marker = paths.clean_unload(&system.folder);
    let state_game = format!("{}/{}", system.folder, files.key());
    let rule_options = rule_options(core);
    let (roms, bios) = (paths.roms(), paths.bios());
    let player_folders = [roms.as_path(), bios.as_path()];
    let game = GameLaunch {
        core: &core_path,
        content: Some(&content),
        extensions: &system.extensions,
        system_dir: &system_dir,
        saves: SaveRoots {
            share: &share_saves,
            internal: &internal_saves,
            last_good: &last_good,
            share_works,
        },
        save_folders: &files.folders,
        adopt_flat_save: files.adopt_flat,
        core_options: &options.values,
        always_progressive: system.always_progressive,
        scan_by_cable: system.tall_frame_scan == TallFrameScan::Cable,
        rule_options: &rule_options,
        pal: disc::region_of(&files.stem) == Some(Region::Pal),
        internal_scale: core.internal_resolution.as_ref().map(|r| InternalScale {
            option: &r.option,
            native_lines: r.native_lines,
            values: &r.values,
            machine_max: r.machine_limit(machine),
            wanted: config.internal_resolution(),
        }),
        more_discs: &discs.more_discs,
        save_name: system.has_discs().then_some(files.stem.as_str()),
        core_saves_in_game_folder: system.has_discs(),
        own_core_folders: core.own_system_folder,
        player_folders: &player_folders,
        kept_files: KeptFiles {
            save: &core.in_place_files.save,
            system: &core.in_place_files.system,
            clean_marker: Some(&clean_marker),
        },
        pad: pad_setup(core, config.analog_pad()),
        states: Some(StateSetup {
            game: &state_game,
            resume: config.resume_on_start(),
            now_s: crate::state_pages::now_s,
        }),
    };
    let policy = config.policy().map_err(|e| (e.to_string(), Vec::new()))?;
    let scanlines = config
        .scanlines()
        .map_err(|e| (e.to_string(), Vec::new()))?;
    let flicker_filter = config
        .flicker_filter()
        .map_err(|e| (e.to_string(), Vec::new()))?;
    let video = VideoSetup {
        display,
        monitor: wanted.monitor.clone(),
        policy,
        scanlines,
        flicker_filter,
        interlace_allowed: crate::video_start::run_interlace(runtime.video.as_ref()),
        core_offer: Some(core_offer),
    };
    let options = SessionOptions {
        resampling: runtime.resampling,
        run_rate: runtime.run_rate,
        start_hold_ns: config.start_hold_ns(),
        volume_percent: config.volume_percent(),
    };
    let mut devices = devices;
    devices.input.set_shoulder_triggers(core.shoulder_triggers);
    let mut session = Session::launch(&game, video, devices, options).map_err(|e| {
        (
            start_failure::launch_notice(&name, &e),
            start_failure::launch_log(&e),
        )
    })?;
    // The launch sets no mode; the first `run_frame` does, with this
    // orientation.
    session.video_mut().set_orientation(config.orientation());
    Ok(GameStage {
        session,
        reference: reference.clone(),
        core: core.id.clone(),
        pad_name: core.pad_device.as_ref().map(|pad| pad.name.clone()),
        disc_numbers: discs.numbers,
        states_seen: None,
        resume_told: false,
        low_space_said: false,
        saves_inside_said: false,
        restored_said: false,
    })
}

/// The snapshot before the first frame: empty, with the version for the
/// home title.
fn empty_snapshot(version: &'static str) -> Snapshot {
    let mut snap = Snapshot::default();
    snap.version = version;
    snap
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The setting schema keeps a Screen type name short, so only a test
    /// can give a notice text that `fit_notice` cuts.
    #[test]
    fn a_cut_notice_of_the_display_logs_its_whole_text_once_per_boot() {
        let root =
            std::env::temp_dir().join(format!("neptron-display-seen-{}", std::process::id()));
        let paths = Paths {
            run: root.join("run"),
            ..Paths::image()
        };
        std::fs::create_dir_all(&paths.run).expect("the run folder");
        let id = "x".repeat(300);
        let notice = Detected::default().wanted_error_notice(
            &MonitorError::Unknown(id.clone()),
            &id,
            &neptron_video::Monitor::no_screen_type(&id),
        );
        let whole = format!("\"{id}\" is not installed");
        let run = || {
            let mut found = Found { issues: Vec::new() };
            let seen = DisplaySeen::of(&paths, vec![notice.clone()], &mut found);
            assert_eq!(seen.record(), None, "the record is written");
            let texts: Vec<String> = found.issues.into_iter().map(|(_, t)| t).collect();
            let lines = seen.log.iter().filter(|l| l.contains(&whole)).count();
            (texts, lines)
        };
        let (texts, lines) = run();
        assert_eq!(texts.len(), 1, "{texts:?}");
        assert!(texts[0].ends_with("See the log."), "{}", texts[0]);
        assert!(!texts[0].contains(&whole), "{}", texts[0]);
        assert_eq!(lines, 1, "the log has the whole text");
        assert_eq!(run(), (Vec::new(), 0), "a later run of the boot");
        std::fs::remove_dir_all(&root).expect("the test folder");
    }

    fn core(text: &str) -> CoreDef {
        let systems = [neptron_library::Source {
            name: "nes",
            text: "format = 1\nfolder = \"nes\"\naliases = []\nname = \"NES\"\nextensions = [\"nes\"]\n",
        }];
        let base = "format = 1\nid = \"c\"\nname = \"C\"\nlibrary = \"c.so\"\nsystems = [\"nes\"]\nlicence = \"MIT\"\n";
        let text = format!("{base}{text}");
        let cores = [neptron_library::Source {
            name: "c",
            text: &text,
        }];
        Catalog::from_sources(&systems, &cores)
            .expect("the catalog")
            .core_for("nes")
            .expect("the core")
            .clone()
    }

    #[test]
    fn a_game_plays_on_the_analog_pad_of_its_core_unless_the_setting_says_digital() {
        let dualshock = core("stick = true\npad_device = { id = 261, name = \"DualShock\" }\n");
        assert_eq!(
            pad_setup(&dualshock, true),
            PadSetup {
                device: Some(261),
                stick_dpad: false
            }
        );
        assert_eq!(pad_setup(&dualshock, false).device, None);
    }

    #[test]
    fn a_core_with_no_stick_moves_the_d_pad_with_the_left_stick() {
        let plain = core("");
        assert_eq!(
            pad_setup(&plain, true),
            PadSetup {
                device: None,
                stick_dpad: true
            }
        );
    }
}
