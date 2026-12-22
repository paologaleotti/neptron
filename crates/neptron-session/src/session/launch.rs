//! Launch: open the core, load the content and the save RAM, settle the
//! source, start the audio and the save RAM writer.

use std::path::{Path, PathBuf};

use neptron_audio::{AudioPipeline, CoreTiming, FlipRateMeter};
use neptron_backend::{AudioSink, Clock, ContextOffer, Display, InputSource};
use neptron_input::{ControlTable, Hotkeys, PortStates};
use neptron_libretro::{
    Backup, ContentRequest, Host, HostConfig, LOG_TEXT_MAX_BYTES, LoadError, MESSAGE_MAX_BYTES,
    SaveFileError, read_save_file, save_file_path, save_folder, write_save_file,
};
use neptron_video::{VideoEngine, cable_signal};

use super::hw::ScaleRule;
use super::{INPUT_EVENTS_CAPACITY, Session, State};
use crate::pacing::{FlipClock, Pacing};
use crate::pads::{CORE_PORTS, PadMask};
use crate::picture::Picture;
use crate::rules::LaunchRules;
use crate::save::{SAVE_RAM_FLUSH_INTERVAL_NS, SaveRamWriter};
use crate::saves::{
    CleanUnload, DiskFs, KEPT_COPY_SUFFIX, KeptFiles, KeptReport, LastEnd, Place, SavePaths,
    SaveTarget, game_place, keep_copies, prepare,
};
use crate::source::{FrameRules, LaunchSettle, source_geometry};
use crate::speed::Speed;
use crate::speed_watch::SpeedWatch;
use crate::start::{START_ERRORS_MAX, StartFacts, collect_errors};
use crate::{
    CoreFolder, Counters, Devices, FlipSample, FrameSample, FrameTimes, GameLaunch, LaunchError,
    SessionOptions, VideoSetup, check_core_folder,
};

/// The save file of a game and what it held at launch.
struct SaveFile {
    paths: SavePaths,
    loaded: Vec<u8>,
    /// The bytes that the share file holds now.
    share_holds: Vec<u8>,
    ram_bytes: usize,
    /// The place of the session.
    place: Place,
    /// The launch restored the last good copy.
    restored: bool,
}

impl<D: Display, S: AudioSink, I: InputSource, C: Clock> Session<D, S, I, C> {
    /// Launches a game.
    ///
    /// 1. Makes the save folder, opens the core, gives it the context
    ///    types that the display offers and the core option values to
    ///    hold, with the internal resolution of a GL core (see
    ///    [`internal_scale`](crate::internal_scale)), and loads the
    ///    content. A core that declares its options during the load gets
    ///    the values too.
    /// 2. Reads the save file and loads it into the core's save RAM.
    /// 3. For a core that asked for a GL context: makes the context with an
    ///    image of the core's largest frame, gives the core its framebuffer
    ///    and lookup, and calls `context_reset` inside the context
    ///    (`docs/spec/hw-render.md`, section 3.1).
    /// 4. Runs the core with no display until its source settles (see
    ///    [`LAUNCH_STABLE_FRAMES`](crate::LAUNCH_STABLE_FRAMES)), so the
    ///    first mode is the game's mode. The audio of these frames is
    ///    dropped and the core reads no input.
    /// 5. Starts the audio pipeline at the core's own rate and the save
    ///    RAM writer thread.
    ///
    /// The first [`Session::run_frame`] sets the first mode. Launch is not
    /// part of the frame loop, so its file reads are here.
    ///
    /// # Errors
    ///
    /// [`LaunchError`]. The save file is never written by a failed launch.
    pub fn launch(
        game: &GameLaunch<'_>,
        video: VideoSetup<D>,
        devices: Devices<S, I, C>,
        options: SessionOptions,
    ) -> Result<Self, LaunchError> {
        let folders: Vec<&str> = game.save_folders.iter().map(String::as_str).collect();
        check_folder_names(&folders).map_err(LaunchError::SaveFolder)?;
        let rel = save_rel(game);
        let place = game_place(&DiskFs, &game.saves, rel.as_deref());
        let save_root = place_root(game, place);
        std::fs::create_dir_all(save_root).map_err(|source| LaunchError::SaveDir {
            path: save_root.to_owned(),
            source,
        })?;
        let core_save_dir = if game.core_saves_in_game_folder {
            save_folder(save_root, &folders).map_err(LaunchError::SaveFolder)?
        } else {
            save_root.to_owned()
        };
        let config = if game.own_core_folders {
            let check = |which, folder: &Path| {
                check_core_folder(which, folder, game.content, game.player_folders)
                    .map_err(LaunchError::CoreFolder)
            };
            HostConfig {
                system_dir: check(CoreFolder::System, game.system_dir)?,
                save_dir: check(CoreFolder::Save, &core_save_dir)?,
            }
        } else {
            HostConfig {
                system_dir: game.system_dir.to_owned(),
                save_dir: core_save_dir,
            }
        };
        let (clean_unload, last_end) = take_clean_unload(&game.kept_files, &config)?;
        let mut save_notes = kept_notes(&[
            keep_copies(&DiskFs, &config.save_dir, game.kept_files.save, last_end),
            keep_system_copies(game, &config.system_dir, last_end),
        ]);
        let mut display = video.display;
        let offer = video.core_offer.unwrap_or_else(|| {
            display
                .core_render()
                .map_or(ContextOffer::NONE, |render| render.offer())
        });
        let mut scale_rule = game.internal_scale.map(|scale| ScaleRule::new(&scale));
        let (scale, scale_pair, scale_note) = scale_rule.as_mut().map_or((1, None, None), |rule| {
            let pick = rule.pick(video.monitor.profile(), video.scanlines.mode, None);
            (pick.k, rule.option_pair(pick.k), rule.note(pick))
        });
        // One signal for the cable option and the scan: the core reads its
        // cable only at the first start, so a later monitor change keeps it.
        let launch_rules = LaunchRules::decide(
            game.rule_options,
            game.scan_by_cable,
            game.pal,
            cable_signal(video.monitor.profile()),
        );
        // The values of the rules come last, so they win over a value of
        // the core data for the same key.
        let held: Vec<(String, String)> = game
            .core_options
            .iter()
            .cloned()
            .chain(scale_pair)
            .chain(launch_rules.options)
            .collect();
        // Held before `retro_init`: a core can read an option there.
        let mut host = Host::open_holding(game.core, config, &held)?;
        host.set_hw_offer(offer);
        host.set_pad_device(game.pad.device);
        let request = game.content.map(|path| ContentRequest {
            path,
            extensions: game.extensions,
        });
        let loaded = host.load_game(request);
        let mut start_errors = Vec::with_capacity(START_ERRORS_MAX);
        collect_errors(&mut start_errors, host.error_logs());
        let start_dropped_logs = host.dropped_logs();
        let av = match loaded {
            Ok(av) => av,
            Err(LoadError::Refused) => {
                return Err(LaunchError::Refused {
                    core_errors: start_errors,
                    dropped_logs: start_dropped_logs,
                    hw_refusal: host.hw_refusal(),
                });
            }
            Err(e) => return Err(LaunchError::Load(e)),
        };
        let refused_options = host.held_option_report().len();
        let disc_issues = add_discs(&mut host, game.more_discs);
        let save = load_save_file(&mut host, game, save_root, &mut save_notes)?;
        let save_root = save
            .as_ref()
            .map_or(save_root, |save| place_root(game, save.place))
            .to_owned();
        let save_restored = save.as_ref().is_some_and(|save| save.restored);

        let mut engine = VideoEngine::new(
            display,
            video.monitor,
            video.policy,
            video.interlace_allowed,
        );
        engine.set_scanlines(video.scanlines);
        engine.set_flicker_filter(video.flicker_filter);
        // A display that ran before, for the menu or an earlier game, holds
        // GPU times that are not of this game.
        let last_gpu_frame = engine.display().gpu_time().map(|t| t.frame);
        let mut hotkeys = Hotkeys::new();
        hotkeys.set_start_hold_ns(options.start_hold_ns);
        let geometry = av.geometry;
        let rules = FrameRules {
            rotation: host.rotation(),
            always_progressive: game.always_progressive,
            cable: launch_rules.frame_cable,
        };
        let mut session = Self {
            host,
            engine,
            audio: None,
            resampling: options.resampling,
            input: devices.input,
            clock: devices.clock,
            events: Vec::with_capacity(INPUT_EVENTS_CAPACITY),
            ports: PortStates::new(),
            hotkeys,
            fired: Vec::with_capacity(INPUT_EVENTS_CAPACITY),
            mask: PadMask::new(game.pad.stick_dpad),
            controls: [ControlTable::SAME; CORE_PORTS],
            picture: Picture::new(geometry.max_width, geometry.max_height),
            hw: None,
            picture_scale: 1,
            gl_picture: crate::gl_picture::GlPictureNote::default(),
            scale_rule,
            scale_note,
            no_picture: false,
            geometry,
            timing: av.timing,
            always_progressive: game.always_progressive,
            frame_cable: launch_rules.frame_cable,
            source: source_geometry(
                geometry.base_width,
                geometry.base_height,
                &geometry,
                &av.timing,
                rules,
            ),
            state: State::Running,
            run_rate: options.run_rate,
            meter: FlipRateMeter::new(),
            refused_run_rate: None,
            writer: None,
            next_flush_ns: 0,
            message: String::with_capacity(MESSAGE_MAX_BYTES),
            message_frames: 0,
            start_errors,
            start_dropped_logs,
            start: StartFacts {
                picture: false,
                said_at_launch: false,
                started_ns: 0,
            },
            last_error: String::with_capacity(LOG_TEXT_MAX_BYTES),
            flipless: 0,
            last_flip: None,
            last_flip_session_ns: None,
            latency_from: None,
            flip_clock: FlipClock::default(),
            pacing: Pacing::new(),
            deferred: false,
            queued_ran_core: false,
            queued_paced: false,
            cycle_start_ns: 0,
            cycle_ns: 0,
            speed: Speed::new(),
            frame_work_ns: 0,
            watch: SpeedWatch::new(),
            run_rate_slewing: false,
            queue_level: 0,
            too_slow_for_sound: false,
            picture_hidden: false,
            disc_close_frames: 0,
            disc_issues,
            save_root,
            save_notes,
            save_restored,
            states: None,
            resume: None,
            after_load: crate::after_load::AfterLoad::default(),
            after_load_buffer: vec![0; crate::after_load::AFTER_LOAD_CHUNK_SAMPLES],
            hidden_in_image: false,
            clean_unload,
            frame_times: FrameTimes::new(),
            frame_sample: FrameSample::default(),
            last_gpu_frame,
            queued_sample: FlipSample::default(),
            queued_commit_ns: None,
            counters: Counters {
                refused_options: refused_options as u64,
                ..Counters::default()
            },
        };
        if let Some(request) = session.host.hw_request() {
            let native_lines = game.internal_scale.map_or(0, |s| s.native_lines);
            session.start_hw(request, (scale, native_lines))?;
        }
        session.settle()?;
        session.start.said_at_launch =
            !session.start_errors.is_empty() || !session.message.is_empty();
        session.start.started_ns = session.clock.now_ns();

        let timing = CoreTiming {
            sample_rate_mhz: u64::from(session.timing.sample_rate_mhz),
            frame_rate_mhz: u64::from(session.timing.fps_mhz),
        };
        let pipeline = AudioPipeline::new(
            devices.audio,
            timing,
            timing.frame_rate_mhz,
            session.resampling,
        )
        .map_err(LaunchError::Audio)?
        .with_volume_percent(options.volume_percent);
        session.audio = Some(pipeline);
        if let Some(save) = save {
            let target = SaveTarget::new(DiskFs, save.paths, &save.share_holds);
            let writer = SaveRamWriter::start(target, &save.loaded, save.ram_bytes, save.restored)
                .map_err(LaunchError::Writer)?;
            session.writer = Some(writer);
        }
        session.start_states(game);
        session.cycle_start_ns = session.clock.now_ns();
        session.next_flush_ns = session
            .clock
            .now_ns()
            .saturating_add(SAVE_RAM_FLUSH_INTERVAL_NS);
        Ok(session)
    }

    /// Runs core frames until the source settles. A core that asks to
    /// stop in these frames, or during the load, stops the launch.
    fn settle(&mut self) -> Result<(), LaunchError> {
        let mut settle = LaunchSettle::default();
        loop {
            self.run_core(false).map_err(LaunchError::Run)?;
            self.hw_fault().map_err(LaunchError::Session)?;
            self.counters.settle_frames += 1;
            collect_errors(&mut self.start_errors, self.host.error_logs());
            self.start_dropped_logs += self.host.dropped_logs();
            if self.state == State::Ended {
                return Err(LaunchError::CoreStopped {
                    core_errors: std::mem::take(&mut self.start_errors),
                    dropped_logs: self.start_dropped_logs,
                });
            }
            if settle.push(self.source) {
                return Ok(());
            }
        }
    }
}

/// Reads the save file into the core's save RAM, by the launch rule of
/// `docs/spec/saves-on-share.md`, section 5. `None` when the core has no
/// save RAM or the content has no file name.
fn load_save_file(
    host: &mut Host,
    game: &GameLaunch<'_>,
    root: &Path,
    notes: &mut Vec<String>,
) -> Result<Option<SaveFile>, LaunchError> {
    let mut scratch = Vec::new();
    let ram_bytes = host
        .copy_save_ram(&mut scratch)
        .map_err(LaunchError::SaveRam)?;
    let (Some(content), Some(rel), true) = (game.content, save_rel(game), ram_bytes > 0) else {
        return Ok(None);
    };
    let folders: Vec<&str> = game.save_folders.iter().map(String::as_str).collect();
    let folder = save_folder(root, &folders).map_err(LaunchError::SaveFolder)?;
    if game.adopt_flat_save && !folders.is_empty() {
        let flat = save_path(root, content, game.save_name);
        if let Some(path) = save_path(&folder, content, game.save_name) {
            adopt_flat_save(flat, &path)?;
        }
    }
    let prepared = prepare(&DiskFs, &game.saves, &rel).map_err(LaunchError::Saves)?;
    notes.extend(prepared.notes);
    if !prepared.loaded.is_empty() {
        host.load_save_ram(&prepared.loaded)
            .map_err(LaunchError::SaveRam)?;
    }
    Ok(Some(SaveFile {
        paths: prepared.paths,
        loaded: prepared.loaded,
        share_holds: prepared.share_holds,
        ram_bytes,
        place: prepared.choice.place,
        restored: prepared.choice.restores(),
    }))
}

/// The save file of the game below its system folder:
/// `<folders>/<save name>.srm`. `None` when the content has no file stem.
fn save_rel(game: &GameLaunch<'_>) -> Option<PathBuf> {
    let folders: PathBuf = game.save_folders.iter().collect();
    save_path(&folders, game.content?, game.save_name)
}

/// The system folder of the place.
fn place_root<'a>(game: &GameLaunch<'a>, place: Place) -> &'a Path {
    match place {
        Place::Share => game.saves.share,
        Place::Inside => game.saves.internal,
    }
}

/// Refuses a folder name that could leave the save folder, before any
/// path is read: the rule of `neptron_libretro::save_folder`.
fn check_folder_names(folders: &[&str]) -> Result<(), SaveFileError> {
    match folders
        .iter()
        .find(|name| name.is_empty() || name.starts_with('.') || name.contains(['/', '\\', '\0']))
    {
        Some(name) => Err(SaveFileError::BadFolderName {
            name: (*name).to_owned(),
        }),
        None => Ok(()),
    }
}

/// The save file of a game in `folder`: `<save name>.srm` with the save
/// name of the launch, else the file of the content. A save name that is
/// empty, starts with `.` or holds a separator or NUL cannot name a file
/// in the folder, so the content names it then. `None` when the content
/// has no file stem.
fn save_path(
    folder: &std::path::Path,
    content: &std::path::Path,
    save_name: Option<&str>,
) -> Option<PathBuf> {
    match save_name {
        Some(name)
            if !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\\', '\0']) =>
        {
            Some(folder.join(format!("{name}.srm")))
        }
        _ => save_file_path(folder, content),
    }
}

/// Adds each disc of `more` after the load, in order. A core with no disc
/// control interface plays the first disc only. Returns what went wrong,
/// for the log of the app; nothing here stops the launch.
fn add_discs(host: &mut Host, more: &[PathBuf]) -> Vec<String> {
    let mut issues = Vec::new();
    for disc in more {
        if let Err(e) = host.add_disc(disc) {
            issues.push(format!("disc {} not added: {e}", disc.display()));
            if e == neptron_libretro::DiscError::NoInterface {
                break;
            }
        }
    }
    issues
}

/// Copies the flat save `<save_dir>/<stem>.srm` to `path`, the game's own
/// save file, when `path` has no file yet and the flat save exists, once:
/// the empty file `<path>.adopted` records it. The
/// flat save stays as it is. The copy is a full write (temp file, fsync,
/// rename), so a crash leaves no half copy, and it makes no backup: the
/// first write of the session does.
fn adopt_flat_save(flat: Option<PathBuf>, path: &std::path::Path) -> Result<(), LaunchError> {
    let mut record = path.as_os_str().to_owned();
    record.push(ADOPTED_SUFFIX);
    let record = std::path::PathBuf::from(record);
    if std::fs::symlink_metadata(&record).is_ok() {
        return Ok(());
    }
    let own = read_save_file(path).map_err(LaunchError::ReadSave)?;
    let flat = match (own, flat) {
        (None, Some(flat)) => read_save_file(&flat).map_err(LaunchError::ReadSave)?,
        _ => None,
    };
    if let Some(bytes) = flat {
        write_save_file(path, &bytes, Backup::Keep).map_err(LaunchError::AdoptSave)?;
    }
    // The record settles the question once, also when nothing was copied:
    // a player who removes the save later to start again gets no copy.
    write_save_file(&record, &[], Backup::Keep).map_err(LaunchError::AdoptSave)
}

/// The suffix of the empty file beside a save that records that its game
/// took, or did not need, the flat save once.
const ADOPTED_SUFFIX: &str = ".adopted";

/// The lines of the game log for the `.bak` copies of the files that the
/// core writes in place: each copy written and each one that failed.
fn kept_notes(reports: &[KeptReport]) -> Vec<String> {
    let mut notes = Vec::new();
    for report in reports {
        notes.extend(report.copied.iter().map(|path| {
            format!(
                "kept a copy of {} as {}{KEPT_COPY_SUFFIX}",
                path.display(),
                path.display()
            )
        }));
        notes.extend(report.failed.iter().map(|(path, why)| {
            format!(
                "no copy of {}: {why}; the file is as it was",
                path.display()
            )
        }));
        notes.extend(report.kept.iter().map(|(path, kept)| {
            format!(
                "the copy {}{KEPT_COPY_SUFFIX} stays, and its content is kept as {}",
                path.display(),
                kept.display()
            )
        }));
    }
    notes
}

/// The `.bak` rule in the system folder. It runs only on a system folder
/// that passed the check of the core's own folders: any other system
/// folder is the shared `bios` folder, and NEPTRON never writes there.
fn keep_system_copies(game: &GameLaunch<'_>, system_dir: &Path, last_end: LastEnd) -> KeptReport {
    if game.own_core_folders {
        return keep_copies(&DiskFs, system_dir, game.kept_files.system, last_end);
    }
    let mut report = KeptReport::default();
    if !game.kept_files.system.is_empty() {
        report.failed.push((
            system_dir.to_owned(),
            "the system folder is not the core's own, so the core files in it get no copy"
                .to_owned(),
        ));
    }
    report
}

/// Takes the clean-unload marker of the core folders before the core
/// opens. A core with no file written in place, or a launch with no
/// marker path, has none, and its last end is never known to be clean.
fn take_clean_unload(
    kept: &KeptFiles<'_>,
    config: &HostConfig,
) -> Result<(CleanUnload, LastEnd), LaunchError> {
    let Some(path) = kept.clean_marker else {
        return Ok((CleanUnload::none(), LastEnd::Unknown));
    };
    if kept.save.is_empty() && kept.system.is_empty() {
        return Ok((CleanUnload::none(), LastEnd::Unknown));
    }
    CleanUnload::take(&DiskFs, path, &config.save_dir, &config.system_dir).map_err(|source| {
        LaunchError::CleanMarker {
            path: path.to_owned(),
            source,
        }
    })
}
