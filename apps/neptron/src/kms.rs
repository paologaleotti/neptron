//! The device backend: DRM/KMS on the launcher's descriptor, SDL3
//! gamepads, evdev keyboards and the SDL3 audio sink.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use neptron::beep::{EarlyBeep, ToneSource};
use neptron::boot_output::{self, OutputPlan};
use neptron::clock_watch::{
    BOOT_ID_FILE, CLOCK_FAULT_FILE, ClockWatch, FaultEnd, StateVerdict, Watch, fault_end,
    fault_recorded, read_boot_id, read_state_record, record_fault_walls, run_replay, state_verdict,
    write_state_record,
};
use neptron::devices::{MaybeSink, audio_output_setting, open_audio};
use neptron::display::{AUTO, Detected, usable_tv_output};
use neptron::display_wait::{
    Look, NO_DISPLAY_EXIT_CODE, OpenFailure, Waited, open_failure_exit_code, wait_line,
    wait_with_looks,
};
use neptron::dpi_start::{
    BOARD_STOP_FILE, CLOCK_FOLDER, ClockRead, ClockReadError, DpiFacts, DpiOpen, DpiRefusal,
    read_clock_parents, read_crystal, read_device_tree,
};
use neptron::logbook::LogLines;
use neptron::options::Options;
use neptron::output_start::{Opening, Start, StartFacts, StartSteps, held_only, start_output};
use neptron::pi_output::SystemMount;
use neptron::power_on::{
    EarlyFire, FireExit, LedCue, Light, LightEnd, LightError, ListenHold, Listener, StartPlan,
    WINDOW_MARK_FILE, WindowMark, act_on_early_fire, after_recovery, fire_exit, start_plan,
    wait_for_hold, wait_for_window, window_mark,
};
use neptron::presets::Presets;
use neptron::prestart::Prestart;
use neptron::relaunch::Taken;
use neptron::video_output::{Applied, DEVICE_TREE, MachineFacts, Model, Open, VideoChoice};
use neptron::video_restart::{
    Hold, IncludeStep, NoInputYet, RuleOutput, counter_after_ready, counter_value, include_step,
    read_counter, write_counter,
};
use neptron::video_start::{
    BootFiles, IncludeOutcome, OpenPlan, RunVideo, board_video, carry_out, rule_output,
    run_applied, run_plan,
};
use neptron::{Devices, NextRun, Runtime, Shell};
use neptron_audio::{Resampling, Sdl3Outputs};
use neptron_backend::{Clock, Display, InputSource};
use neptron_kms::{ChoiceError, KmsConfig, KmsDisplay, KmsError};
use neptron_platform::Matrix;
use neptron_session::RunRateSource;
use neptron_types::InputEvent;

/// The monotonic clock of the device.
#[derive(Debug, Clone, Copy)]
struct Monotonic {
    start: Instant,
}

impl Clock for Monotonic {
    fn now_ns(&self) -> u64 {
        u64::try_from(self.start.elapsed().as_nanos()).unwrap_or(u64::MAX)
    }
}

/// The gamepads and the keyboards as one source.
struct Inputs {
    pads: Option<neptron_input::SdlGamepads>,
    keyboards: neptron_input::EvdevKeyboards,
    /// The notices of the keyboards, taken in each poll: the frontend reads
    /// them through a shared reference, and the keyboard source needs a
    /// unique one. Made with room for one queue, so a poll allocates
    /// nothing.
    keyboard_notices: std::cell::RefCell<Vec<neptron_input::InputNotice>>,
    /// The controls that are down at the end of the power-on listener,
    /// which read their press: the first poll of the run gives them.
    replay: Vec<InputEvent>,
}

impl InputSource for Inputs {
    fn poll(&mut self, out: &mut Vec<InputEvent>) {
        out.append(&mut self.replay);
        if let Some(pads) = &mut self.pads {
            pads.poll(out);
        }
        self.keyboards.poll(out);
        self.keyboards.take_notices(self.keyboard_notices.get_mut());
    }
}

impl neptron_input::PadRoster for Inputs {
    fn roster(&self) -> neptron_input::Roster {
        self.pads
            .as_ref()
            .map(neptron_input::PadRoster::roster)
            .unwrap_or_default()
    }

    fn roster_changes(&self) -> u64 {
        self.pads
            .as_ref()
            .map_or(0, neptron_input::PadRoster::roster_changes)
    }

    fn take_notices(&self, out: &mut Vec<neptron_input::InputNotice>) {
        if let Some(pads) = &self.pads {
            pads.take_notices(out);
        }
        out.append(&mut self.keyboard_notices.borrow_mut());
    }

    fn activity(&self) -> neptron_input::PadActivity {
        self.pads
            .as_ref()
            .map(neptron_input::PadRoster::activity)
            .unwrap_or_default()
    }

    fn set_player_maps(&mut self, maps: &neptron_input::PlayerMaps) {
        if let Some(pads) = &mut self.pads {
            pads.set_player_maps(maps);
        }
    }

    fn capture(&mut self, pad: Option<neptron_input::PadKey>) {
        if let Some(pads) = &mut self.pads {
            pads.capture(pad);
        }
    }

    fn captured(&self) -> neptron_input::Capture {
        self.pads.as_ref().map_or(
            neptron_input::Capture::Gone,
            neptron_input::PadRoster::captured,
        )
    }

    fn watch(&mut self, pad: Option<neptron_input::PadKey>) {
        if let Some(pads) = &mut self.pads {
            pads.watch(pad);
        }
    }

    fn watched(&self) -> neptron_input::Watch {
        self.pads.as_ref().map_or(
            neptron_input::Watch::Gone,
            neptron_input::PadRoster::watched,
        )
    }

    fn pad_map(&self, pad: neptron_input::PadKey) -> Option<neptron_input::PadMap> {
        self.pads.as_ref().and_then(|pads| pads.pad_map(pad))
    }

    fn pad_facts(&self, pad: neptron_input::PadKey) -> Option<neptron_input::PadFacts> {
        self.pads.as_ref().and_then(|pads| pads.pad_facts(pad))
    }

    fn set_shoulder_triggers(&mut self, on: bool) {
        if let Some(pads) = &mut self.pads {
            pads.set_shoulder_triggers(on);
        }
    }
}

/// Runs the frontend on the DRM device that the launcher holds.
pub fn run(options: &Options, taken: Taken, stop: Arc<AtomicBool>, log: LogLines) -> ExitCode {
    let Taken { next, refused } = taken;
    let paths = &options.paths;
    let clock = Monotonic {
        start: Instant::now(),
    };
    // A beep of an earlier process that ended in an abort or a kill leaves
    // the PC speaker on, also in a boot whose later runs exit at once with
    // no display card. This runs on the main thread before anything that
    // can beep: one read of the input class of sysfs and one event to each
    // tone device, with no wait.
    for line in neptron_audio::silence_tone_devices(&paths.sysfs, std::path::Path::new(DEV_ROOT)) {
        crate::say!("neptron: {line}");
    }
    let boot_output = paths.boot_output();
    // The first run of a boot chooses the output; a relaunch keeps it.
    let kept = match &next {
        Some(_) => boot_output::read(&boot_output),
        None => {
            if let Err(e) = boot_output::clear(&boot_output) {
                crate::say!("neptron: cannot clear {}: {e}", boot_output.display());
            }
            None
        }
    };
    // Every descriptor of the launcher is close-on-exec before a write of
    // the boot partition can start the mount command. A list that does
    // not read is logged here, and the open below fails with its error.
    let held: Option<Vec<String>> = match KmsDisplay::launcher_cards() {
        Ok(cards) => cards.into_iter().map(|card| card.name).collect(),
        Err(e) => {
            crate::say!("neptron: {e}");
            None
        }
    };
    // An empty list: the launcher found no card with a connector. No
    // picture can come in this run; the launcher starts it again after the
    // no-display exit and scans the cards again. Only the run that opens
    // the window of the boot listens for the recovery hold.
    let no_card = held.as_ref().is_some_and(Vec::is_empty);
    let mark = window_mark(next.is_some(), &paths.run.join(WINDOW_MARK_FILE));
    if let WindowMark::Failed(e) = &mark {
        crate::say!("neptron: {e}; this run does not listen for the recovery hold");
    }
    let plan = start_plan(no_card, &mark);
    if plan == StartPlan::NoCardExit {
        crate::say!("neptron: the launcher passes no display card");
        return ExitCode::from(NO_DISPLAY_EXIT_CODE);
    }
    let model = Model::read(std::path::Path::new(DEVICE_TREE));
    let mut input_notices = Vec::new();
    let mut listener = Listener::new(open_inputs(&next, paths, &mut input_notices));
    // The thread of the cue turns the light off when the window closes;
    // the drop of the cue turns it off earlier and joins the thread.
    let mut led = None;
    if plan != StartPlan::NoListen {
        listener.poll(clock.now_ns());
        if no_card {
            listener.window().cue(clock.now_ns());
        }
        if model == Model::Pc {
            led = caps_lock_cue(&mut listener, &clock);
        }
    }
    let power =
        neptron::power::control_from(std::env::var_os(neptron::power::POWER_ENV).as_deref());
    let platform = held_only(
        neptron_platform::detect(&paths.sysfs).unwrap_or_default(),
        held.as_deref(),
    );
    let hat = neptron::video_output::Hat::read(std::path::Path::new(DEVICE_TREE));
    if let neptron::video_output::Hat::Unreadable(why) = &hat {
        crate::say!("neptron: the HAT cannot be read ({why}); only the RGB Dual board is allowed");
    }
    let facts = MachineFacts {
        dev_variant: neptron::boot_write::read_dev_variant(&paths.boot),
        hat,
        ..MachineFacts::of_platform(
            model,
            &platform,
            held.as_deref(),
            neptron::boot_write::read_include(&paths.boot),
        )
    };
    let mut mount = SystemMount;
    let Prestart {
        imported,
        video,
        mut facts,
        monitor,
    } = neptron::prestart::prepare(paths, facts, &mut mount);
    let rule = rule_output(model, &platform);
    let counter_path = paths.video_restarts();
    let counter = counter_value(&read_counter(&counter_path));
    let mut file_choice = video.applied.choice.clone();
    let file_forms = video.applied.include.clone();
    let mut applied = video.applied;
    let mut video_notice = None;
    // A hold that wrote the recovery is spent: the run must not count it
    // again. A hold on `auto` is the usual blind recovery of the run.
    let mut hold_spent = false;
    let marker = neptron::boot_write::BootPlatform::of_model(model).marker();
    let pause = |ns: u64| std::thread::sleep(Duration::from_nanos(ns));
    let stopped = || stop.load(Ordering::Relaxed);
    if no_card {
        let hold = wait_for_window(&mut listener, || clock.now_ns(), pause, stopped);
        drop(led);
        if hold == Hold::NotSeen {
            crate::say!("neptron: the launcher passes no display card, and no recovery hold came");
            return ExitCode::from(NO_DISPLAY_EXIT_CODE);
        }
        let mut files = BootFiles::new(
            &paths.boot,
            marker,
            counter_path.clone(),
            paths.config(),
            &mut mount,
        );
        let fire = early_fire(&file_choice, applied, &facts, rule, &mut files);
        let beep = early_beep(paths, &clock);
        fire_light(model, paths, None, fire.light());
        end_beep(beep, &clock);
        return match fire_exit(&fire, true) {
            FireExit::Reboot => ExitCode::from(neptron::power::REBOOT_EXIT_CODE),
            FireExit::NoDisplay | FireExit::GoOn => ExitCode::from(NO_DISPLAY_EXIT_CODE),
        };
    }
    if next.is_none() {
        // A hold from power-on fires here, before the display wait: the
        // window opens at the first poll when no cue came.
        if plan == StartPlan::Listen
            && wait_for_hold(&mut listener, || clock.now_ns(), pause, stopped) == Hold::Fired
        {
            hold_spent = true;
            let mut files = BootFiles::new(
                &paths.boot,
                marker,
                counter_path.clone(),
                paths.config(),
                &mut mount,
            );
            let fire = early_fire(&file_choice, applied.clone(), &facts, rule, &mut files);
            // With the output auto already, the hold goes on to the run,
            // whose own fire beeps: one beep for one hold, and the player
            // holds on until the usual recovery of the run.
            let beep = (fire != EarlyFire::Usual).then(|| early_beep(paths, &clock));
            fire_light(model, paths, led.take(), fire.light());
            if let Some(beep) = beep {
                end_beep(beep, &clock);
            }
            if fire_exit(&fire, false) == FireExit::Reboot {
                return ExitCode::from(neptron::power::REBOOT_EXIT_CODE);
            }
            match fire {
                EarlyFire::Recovered { applied: run } => {
                    file_choice = VideoChoice::Auto;
                    applied = run;
                }
                EarlyFire::Run {
                    applied: run,
                    notice,
                } => {
                    if notice.is_none() {
                        file_choice = VideoChoice::Auto;
                    }
                    applied = run;
                    video_notice = notice;
                }
                // The output is auto: the hold is the usual blind recovery
                // of the run.
                EarlyFire::Usual | EarlyFire::Reboot => hold_spent = false,
            }
        }
        // Only the window of the boot reads the hold at the restart
        // decision, and a hold that wrote the recovery is not read again.
        let step = if plan == StartPlan::Listen && !hold_spent {
            include_step(
                applied.include.as_ref(),
                &facts.include,
                counter,
                power,
                &mut ListenHold {
                    listener: &mut listener,
                    now: || clock.now_ns(),
                    pause,
                    stopped,
                },
            )
        } else {
            include_step(
                applied.include.as_ref(),
                &facts.include,
                counter,
                power,
                &mut NoInputYet,
            )
        };
        let recovers = step == IncludeStep::Recover;
        hold_spent |= recovers;
        let mut files = BootFiles::new(
            &paths.boot,
            marker,
            counter_path.clone(),
            paths.config(),
            &mut mount,
        );
        let mut lines = Vec::new();
        let outcome = carry_out(step, applied, &facts, rule, &mut files, &mut lines);
        for line in files.log.iter().chain(&lines) {
            crate::say!("neptron: {line}");
        }
        if recovers {
            let beep = early_beep(paths, &clock);
            let after = after_recovery(&outcome);
            fire_light(model, paths, led.take(), after.light);
            end_beep(beep, &clock);
            if after.auto {
                file_choice = VideoChoice::Auto;
            }
        }
        match outcome {
            IncludeOutcome::Restart => return ExitCode::from(neptron::power::REBOOT_EXIT_CODE),
            IncludeOutcome::Run {
                applied: run,
                notice,
            } => {
                applied = run;
                if notice.is_some() {
                    video_notice = notice;
                }
            }
            IncludeOutcome::Recovered { applied: run } => applied = run,
        }
        // A write of the step that failed after its rename leaves another
        // include than the one the start read.
        facts.include = neptron::boot_write::read_include(&paths.boot);
    }
    let applied = run_applied(applied, &facts);
    let mut run_video = RunVideo::new(
        facts.clone(),
        file_choice,
        &neptron::boot_file::read(&paths.boot_file()),
        &platform,
    );
    // The table is built in, so a failure is a build defect: logged once,
    // and the wait then has no composite to fall back on.
    let matrix = Matrix::builtin()
        .inspect_err(|e| crate::say!("neptron: {e}; no composite fallback"))
        .ok();
    let presets = Presets::load(&paths.monitors())
        .map(|(p, _)| p)
        .unwrap_or_default();
    let clock_fault_path = paths.run.join(CLOCK_FAULT_FILE);
    let boot_id = read_boot_id(std::path::Path::new(BOOT_ID_FILE));
    let (dpi, start_clocks) = match board_checks(
        &applied,
        model,
        &platform,
        matrix.as_ref(),
        &presets,
        &BoardRecords {
            stop: paths.run.join(BOARD_STOP_FILE),
            clock_fault: clock_fault_path.clone(),
            state: paths.board_clock_fault(),
            boot_id: boot_id.clone(),
            power_failed: std::env::var_os(neptron::power::POWER_FAILED_ENV)
                .is_some_and(|v| v == neptron::power::POWER_OFF_FAILED),
        },
    ) {
        Some((checked, clocks)) => (Some(checked), Some(clocks)),
        None => (None, None),
    };
    let (named, named_card) =
        match run_plan(&applied, &platform, held.as_deref(), rule, dpi.as_ref()) {
            OpenPlan::Named { card, connector } => (Some(connector), Some(card)),
            OpenPlan::Rule { notice } => {
                if let Some(text) = notice {
                    crate::say!("neptron: {text}");
                    if next.is_none() {
                        video_notice.get_or_insert(text);
                    }
                }
                (None, None)
            }
        };
    let facts_of_start = StartFacts {
        named: named.as_deref(),
        named_card: named_card.as_deref(),
        kept: kept.as_ref(),
        first_run: next.is_none(),
        arm: cfg!(target_arch = "aarch64"),
        boot: &paths.boot,
        power,
        matrix: matrix.as_ref(),
        held: held.as_deref(),
    };
    let mut steps = KmsSteps {
        sysfs: &paths.sysfs,
        matrix: matrix.as_ref(),
        clock: &clock,
        stop: &stop,
        mount,
    };
    let opening = match start_output(&mut steps, &facts_of_start) {
        Start::Reboot => return ExitCode::from(neptron::power::REBOOT_EXIT_CODE),
        Start::Stopped => return ExitCode::SUCCESS,
        Start::Open(opening) => opening,
    };
    let Opening {
        plan,
        output,
        card,
        machine,
        notice: start_notice,
    } = opening;
    // Before the display opens, the subconnector is not known and no probe
    // has run: the class here only orders the connectors and sizes the
    // buffers, and the boot reads the class again for the connector in use.
    let detected = Detected::read_before_probe(
        &paths.sysfs,
        card.as_deref(),
        output.as_deref().unwrap_or(AUTO),
    );
    // The buffers are made once, at the size of the largest mode the caps
    // allow, so the boot cuts the panel's modes to them.
    let board = board_video(
        &applied,
        dpi.as_ref(),
        card.as_deref(),
        output.as_deref(),
        &monitor,
        &presets,
        &detected,
    );
    if let Some(line) = &board.log {
        crate::say!("neptron: {line}");
    }
    run_video.board = board.board;
    let monitor = board.monitor.clone();
    let caps = board.caps;
    // The setting applies at the next open of the display: a change in the
    // menu makes no buffers in a run. When the open with linear buffers
    // fails, the backend opens with the layouts of the plane and gives the
    // line in its fall back lines below.
    let scanout = neptron::display::scanout_setting(&paths.config());
    let config = KmsConfig {
        caps,
        output,
        crt: detected.is_crt(&monitor, &presets),
        buffer_width: caps.max_width,
        buffer_height: caps.max_height,
        writeback: false,
        scanout,
    };
    let mut display = match KmsDisplay::from_env_on(card.as_deref(), config) {
        Ok(display) => display,
        Err(e) => {
            crate::say!("neptron: cannot open the display: {e}");
            let failure = match e.last_open() {
                KmsError::Choice(ChoiceError::NoneConnected { .. }) => OpenFailure::NoneConnected,
                KmsError::OtherCrtcs(_) => OpenFailure::OtherCrtcs,
                _ => OpenFailure::Other,
            };
            return ExitCode::from(open_failure_exit_code(failure));
        }
    };
    for card in display.cards_left_on() {
        crate::say!("neptron: a card stays on beside the output: {card}");
    }
    crate::say!(
        "neptron: {}",
        neptron::display::scanout_open_line(
            display.scanout_modifiers_asked(),
            display.scanout_modifier(),
            display.scanout_layout(),
        )
    );
    if let Some(why) = display.scanout_fallback() {
        crate::say!("neptron: {why}");
    }
    let output = display.connector_name().to_owned();
    // The card that opened, which `run/output` keeps: with no card from
    // the start, the backend opens the first card of the launcher.
    let card = display.card_name().map(str::to_owned);
    let kind = platform
        .connector(card.as_deref(), &output)
        .map(|c| c.kind.clone());
    let output_start = neptron::output_report::StartOutput {
        model,
        include: model.is_pi().then(|| facts.include.clone()),
        board: match (&applied.choice, dpi.as_ref()) {
            (VideoChoice::Board { board, .. }, Some(checked)) => {
                Some(neptron::output_report::BoardStart {
                    board: *board,
                    checked: checked
                        .as_ref()
                        .map(|open| (open.entry.clone(), open.tree.clone()))
                        .map_err(ToString::to_string),
                })
            }
            _ => None,
        },
        card: card.clone(),
        connector: output.clone(),
    };
    if let Err(line) = board.check_opened(card.as_deref(), &output, kind.as_deref()) {
        crate::say!("neptron: {line}; the run stops");
        let record = paths.run.join(BOARD_STOP_FILE);
        if let Err(e) = neptron::atomic::write(&record, format!("{line}\n").as_bytes()) {
            crate::say!("neptron: cannot write {}: {e}", record.display());
        }
        return ExitCode::from(NO_DISPLAY_EXIT_CODE);
    }
    let tv_standards = display.tv_standards();
    if !usable_tv_output(tv_standards.as_deref()) {
        crate::say!(
            "neptron: cannot use {output}: its TV mode property lists no standard that NEPTRON \
             knows, so it would refuse every mode"
        );
        return ExitCode::from(NO_DISPLAY_EXIT_CODE);
    }
    // Only the rule writes the name: a named output is named again in
    // every run, and a kept one is in the file already.
    if plan == OutputPlan::Rule
        && let Err(e) = boot_output::write(&boot_output, &output, card.as_deref())
    {
        crate::say!("neptron: cannot keep the output of this boot: {e}");
    }
    let subconnector = display.subconnector().map(str::to_owned);
    // The kernel reports the subconnector only now: a DAC behind the DP
    // connector, or a digital adapter with no EDID, makes the output
    // analog, and the CRT path must not run with the digital limits.
    let driven = Detected::read_on(
        &paths.sysfs,
        card.as_deref(),
        &output,
        subconnector.as_deref(),
    );
    let policy = driven.policy_caps(display.caps());
    display.lower_caps(&policy);
    let probe: Option<Box<dyn neptron_kms::ConnectorProbe>> = match display.connector_probe() {
        Ok(probe) => Some(Box::new(probe)),
        Err(e) => {
            crate::say!(
                "neptron: no probe of {output} after a hot plug, the watch reads sysfs only: {e}"
            );
            None
        }
    };
    // A missing sound device or gamepad subsystem is a notice: the run
    // still shows the picture, reads the keyboards and reaches its guard,
    // so a box with no usable audio does not restart forever.
    let mut notices = Vec::new();
    if let Some(text) = video_notice {
        notices.push(text);
    }
    if let Some(text) = start_notice {
        crate::say!("neptron: {text}");
        notices.push(text);
    }
    // The device opens here, once per process, before the first frame:
    // every launch and every return to the game list is a new process, so
    // a new output takes effect at the next run.
    let board_sound = match (&run_video.current, run_video.board) {
        (neptron::video_output::VideoChoice::Board { board, .. }, Some(answer)) => {
            Some(board.sound(model, answer))
        }
        _ => None,
    };
    let backend = Sdl3Outputs::start().map_err(|e| e.to_string());
    let setting = audio_output_setting(paths);
    let opened = match board_sound {
        Some(sound) => neptron::devices::open_board_audio(backend, &setting, sound),
        None => {
            let display_card = neptron::devices::pi_hdmi_audio_card(machine, &output);
            open_audio(backend, &setting, display_card.as_deref())
        }
    };
    crate::say!("neptron: {}", opened.log);
    for notice in &opened.notices {
        crate::say!("neptron: {notice}");
    }
    notices.extend(opened.notices);
    if let Some(text) = neptron::devices::board_sound_notice(
        machine,
        &output,
        board_sound.is_some(),
        &setting,
        &opened.outputs,
    ) {
        crate::say!("neptron: {text}");
        // Each game launch is a new run: the notice shows in the first run
        // of a boot only, and the log has it in each run.
        if next.is_none() {
            notices.push(text.to_owned());
        }
    }
    let audio = opened.sink;
    notices.extend(input_notices);
    let failed = std::env::var_os(neptron::power::POWER_FAILED_ENV);
    if let Some(text) = neptron::power::failed_notice(failed.as_deref()) {
        crate::say!("neptron: {text}");
        notices.push(text.to_owned());
    }
    let hung = std::env::var_os(neptron::heartbeat::HUNG_ENV);
    if let Some(text) = neptron::heartbeat::hung_notice(hung.as_deref()) {
        crate::say!("neptron: the launcher killed the run before for a hung game");
        notices.push(text.to_owned());
    }
    let prompt_hung = neptron::heartbeat::prompt_hung(
        std::env::var_os(neptron::heartbeat::PROMPT_HUNG_ENV).as_deref(),
    );
    if prompt_hung {
        crate::say!(
            "neptron: the launcher killed the run before, which hung with the keep dialog open"
        );
    }
    let pulse = neptron::heartbeat::Pulse::default();
    // The thread lives until the run ends: dropping it stops and joins it.
    let heartbeat = match neptron::heartbeat::Heartbeat::from_env(pulse.clone()) {
        Some(Ok(heartbeat)) => Some(heartbeat),
        Some(Err(e)) => {
            crate::say!("neptron: no heartbeat for the watchdog of the launcher: {e}");
            None
        }
        None => None,
    };
    let clock_fault = Arc::new(OnceLock::new());
    let watch = match run_replay(
        model,
        run_video.board.is_some(),
        dpi.as_ref(),
        start_clocks.as_ref(),
    ) {
        Ok(Some(replay)) => Some(Watch {
            replay,
            read: Box::new(|| {
                neptron_kms::read_dpi_clock(std::path::Path::new(neptron_kms::DPI_CLOCK_FOLDER))
            }),
            log: Box::new(|line| crate::say!("neptron: {line}")),
            record: {
                let run = clock_fault_path.clone();
                let state = paths.board_clock_fault();
                Box::new(move |fault| record_fault_walls(&run, &state, &boot_id, &fault.line()))
            },
            stop: stop.clone(),
            fault: clock_fault.clone(),
        }),
        Ok(None) => None,
        Err(line) => {
            crate::say!("neptron: {line}");
            None
        }
    };
    let display = ClockWatch::new(display, watch);
    let runtime = Runtime {
        run_rate: RunRateSource::ReadBack,
        resampling: Resampling::Sinc,
        pace: Box::new(move |until_ns| {
            let now_ns = clock.now_ns();
            if until_ns > now_ns {
                std::thread::sleep(Duration::from_nanos(until_ns - now_ns));
            }
        }),
        quit: Some(stop),
        log: Some(log),
        output,
        card,
        subconnector,
        drives_wire: true,
        probe,
        tv_standards,
        notices,
        boot_file: imported,
        start_log: refused.into_iter().collect(),
        audio_outputs: opened.outputs,
        power: neptron::power::control_from(std::env::var_os(neptron::power::POWER_ENV).as_deref()),
        pulse,
        prompt_hung,
        catalog: None,
        machine: None,
        video: Some(run_video),
        tones: Some(tone_source(paths)),
        video_output: Some(output_start),

        version: neptron::VERSION,
    };
    let (mut input, held_down) = listener.into_parts();
    if !hold_spent {
        input.replay = held_down;
    }
    let devices = Devices {
        display,
        audio,
        input,
        clock,
    };
    let booted = Shell::boot(paths.clone(), devices, runtime, next);
    drop(led);
    if matches!(booted, Ok(neptron::Booted::Ready(_)))
        && let Some(value) = counter_after_ready(counter, file_forms.as_ref(), &facts.include)
        && let Err(e) = write_counter(&counter_path, value)
    {
        crate::say!("neptron: cannot reset the restart counter of the video output: {e}");
    }
    let (code, pads) = crate::run_booted(options, booted);
    drop(heartbeat);
    match fault_end(clock_fault.get(), rule) {
        FaultEnd::Run => code,
        FaultEnd::Relaunch { notice } => {
            let next = NextRun {
                game: None,
                notice: Some(notice),
                pads,
            };
            crate::relaunch(paths, &next)
        }
        FaultEnd::PowerOff { line } => {
            crate::say!("neptron: {line}");
            ExitCode::from(neptron::power::POWER_OFF_EXIT_CODE)
        }
    }
}

/// The records in the run folder of an earlier run of this boot that a
/// board start must not repeat.
struct BoardRecords {
    stop: PathBuf,
    clock_fault: PathBuf,
    /// The record on the state partition, for a fault whose record in the
    /// run folder was not written.
    state: PathBuf,
    boot_id: Result<String, String>,
    /// The power-off of the run before failed.
    power_failed: bool,
}

/// The line of the records that a start writes after a failed power-off.
const POWER_OFF_FAILED_LINE: &str =
    "the power-off of the run before failed, and it can be the end of a board clock fault";

/// The line of a state record that replaces a damaged one.
const REPLACED_LINE: &str = "a damaged record of a board clock fault, replaced at the start";

/// The verdict of the state record for this boot, with the log and the
/// replace of a damaged record.
fn state_fault(records: &BoardRecords) -> bool {
    let record = read_state_record(&records.state);
    let verdict = state_verdict(&record, &records.boot_id);
    match (&verdict, &record, &records.boot_id) {
        (StateVerdict::Clear, _, _) => {}
        (StateVerdict::Fault, _, Err(e)) => crate::say!(
            "neptron: {} is present and the boot id cannot be read ({e}): a board clock fault",
            records.state.display()
        ),
        (StateVerdict::Fault, _, Ok(_)) => crate::say!(
            "neptron: {} holds a board clock fault of this boot",
            records.state.display()
        ),
        (StateVerdict::Replace { boot_id }, record, _) => {
            crate::say!("neptron: the record of a board clock fault is damaged: {record:?}");
            match write_state_record(&records.state, boot_id, REPLACED_LINE) {
                Ok(()) => crate::say!(
                    "neptron: {} now holds this boot, and the next boot ignores it",
                    records.state.display()
                ),
                Err(e) => crate::say!("neptron: the damaged record is not replaced: {e}"),
            }
        }
    }
    verdict.is_fault()
}

/// The checks of the start for a board choice that opens the `DPI`
/// connector, with the reads of the device tree, of the clock rates and of
/// the records of this boot: `None` for every other choice. The parent
/// rates come back for the clock read-back. The result goes to the log.
fn board_checks(
    applied: &Applied,
    model: Model,
    platform: &neptron_platform::Platform,
    matrix: Option<&Matrix>,
    presets: &Presets,
    records: &BoardRecords,
) -> Option<(
    Result<DpiOpen, DpiRefusal>,
    Result<ClockRead, ClockReadError>,
)> {
    let VideoChoice::Board { board, monitor } = applied.choice else {
        return None;
    };
    if applied.open != Open::Dpi {
        return None;
    }
    let tree = read_device_tree(std::path::Path::new(DEVICE_TREE)).map_err(|e| e.to_string());
    let clock_folder = std::path::Path::new(CLOCK_FOLDER);
    let clocks = read_clock_parents(clock_folder, model);
    let crystal = read_crystal(clock_folder);
    let checked = neptron::dpi_start::check(&DpiFacts {
        model,
        board,
        answer: monitor,
        platform,
        matrix,
        tree: &tree,
        clocks: &clocks,
        crystal: &crystal,
        presets,
        stopped_before: records.stop.try_exists().unwrap_or(true),
        clock_fault: fault_recorded(&records.clock_fault) || state_fault(records),
        power_failed: records.power_failed,
    });
    if checked == Err(DpiRefusal::PowerOffFailed) {
        // The run before can have turned the machine off because it could
        // not write a record of a clock fault: this start writes them for it.
        if let Err(e) = record_fault_walls(
            &records.clock_fault,
            &records.state,
            &records.boot_id,
            POWER_OFF_FAILED_LINE,
        ) {
            crate::say!("neptron: no record of the failed power-off is written: {e}");
        }
    }
    match &checked {
        Ok(open) => {
            for line in &open.log {
                crate::say!("neptron: {line}");
            }
        }
        Err(e) => crate::say!("neptron: the DPI connector does not open: {e}"),
    }
    Some((checked, clocks))
}

/// Opens the gamepads and the keyboards of the run. A failure to open the
/// gamepads is a notice: the run reads the keyboards.
fn open_inputs(
    next: &Option<NextRun>,
    paths: &neptron::paths::Paths,
    notices: &mut Vec<String>,
) -> Inputs {
    let rule = match next.as_ref().and_then(|n| n.game.as_ref()) {
        Some(_) => neptron_input::PortRule::Game,
        None => neptron_input::PortRule::Menus,
    };
    let earlier = next
        .as_ref()
        .map(|n| neptron::relaunch::PadRecord::roster(&n.pads))
        .unwrap_or_default();
    let mappings = paths.data.join(neptron_input::MAPPING_FILE);
    let community = std::path::Path::new(neptron_input::COMMUNITY_MAPPING_FILE);
    let pads = match neptron_input::SdlGamepads::open(rule, &earlier, &[&mappings, community]) {
        Ok(pads) => Some(pads),
        Err(e) => {
            crate::say!("neptron: cannot open the gamepads, the run reads keyboards only: {e}");
            notices.push(format!("No gamepads: they did not open ({e})."));
            None
        }
    };
    Inputs {
        pads,
        keyboards: neptron_input::EvdevKeyboards::new(),
        keyboard_notices: std::cell::RefCell::new(Vec::with_capacity(
            neptron_input::MAX_NOTICES + 1,
        )),
        replay: Vec::new(),
    }
}

/// The Caps Lock light of every keyboard, for the power-on cue.
struct CapsLock(neptron_input::CapsLockLights);

impl Light for CapsLock {
    fn set(&mut self, on: bool) -> Result<bool, LightError> {
        self.0
            .set(on)
            .map(|count| count > 0)
            .map_err(|source| LightError::Device {
                light: "the Caps Lock light",
                on,
                source: Box::new(source),
            })
    }
}

/// Starts the Caps Lock light for the power-on window, and opens the
/// window when one keyboard shows it. With no light, no cue: the window
/// opens later.
fn caps_lock_cue(listener: &mut Listener<Inputs>, clock: &Monotonic) -> Option<LedCue> {
    let window_ns = neptron::pi_output::POWER_ON_RECOVERY_WINDOW_NS;
    let (cue, log) = LedCue::start(CapsLock(neptron_input::CapsLockLights::new()), window_ns);
    for line in log {
        crate::say!("neptron: {line}");
    }
    if cue.is_some() {
        listener.window().cue(clock.now_ns());
    }
    cue
}

/// The light after a recovery that wrote its files (`end`): the activity
/// LED of a Pi, or the Caps Lock light of a PC, which ends the cue first.
/// A recovery that wrote nothing shows no light.
fn fire_light(
    model: Model,
    paths: &neptron::paths::Paths,
    cue: Option<LedCue>,
    end: Option<LightEnd>,
) {
    let Some(end) = end else {
        return;
    };
    let pause = |ns: u64| std::thread::sleep(Duration::from_nanos(ns));
    if model != Model::Pc {
        for line in neptron::power_on::fire_act_led(&paths.sysfs, end, pause) {
            crate::say!("neptron: {line}");
        }
        return;
    }
    for line in cue.map(LedCue::finish).unwrap_or_default() {
        crate::say!("neptron: {line}");
    }
    if let Some(line) =
        neptron::power_on::blink(&mut CapsLock(neptron_input::CapsLockLights::new()), pause)
    {
        crate::say!("neptron: {line}");
    }
}

/// The root of the device files of the machine.
const DEV_ROOT: &str = "/dev";

/// The tone devices of the machine for the beep of the recovery hold. The
/// beep thread waits with a real sleep; it is not the frame thread.
fn tone_source(paths: &neptron::paths::Paths) -> ToneSource {
    ToneSource {
        sysfs: paths.sysfs.clone(),
        dev: PathBuf::from(DEV_ROOT),
        pause: Arc::new(|ns: u64| std::thread::sleep(Duration::from_nanos(ns))),
    }
}

/// Starts the beep of a hold that fired before the run opened its sound:
/// on the device that `audio.output` names, opened for the beep alone, and
/// on the tone devices. The HDMI card of the display is not known yet, so
/// `auto` takes no display card.
fn early_beep(
    paths: &neptron::paths::Paths,
    clock: &Monotonic,
) -> EarlyBeep<neptron_audio::Sdl3Sink> {
    let opened = open_audio(
        Sdl3Outputs::start().map_err(|e| e.to_string()),
        &audio_output_setting(paths),
        None,
    );
    crate::say!("neptron: the beep: {}", opened.log);
    let card = match opened.sink {
        MaybeSink::Device(sink) => Some(sink),
        MaybeSink::Silent => None,
    };
    let mut log = Vec::new();
    let beep = EarlyBeep::start(card, Some(&tone_source(paths)), clock.now_ns(), &mut log);
    for line in log {
        crate::say!("neptron: {line}");
    }
    beep
}

/// Waits for the end of an early beep, then closes its sound card before
/// the run opens it again, and logs the lines of the beep.
fn end_beep(beep: EarlyBeep<neptron_audio::Sdl3Sink>, clock: &Monotonic) {
    let pause = |ns: u64| std::thread::sleep(Duration::from_nanos(ns));
    for line in beep.finish(|| clock.now_ns(), pause) {
        crate::say!("neptron: {line}");
    }
}

/// The writes of a hold that fired before the picture, with their log.
fn early_fire(
    current: &neptron::video_output::VideoChoice,
    applied: neptron::video_output::Applied,
    facts: &MachineFacts,
    rule: RuleOutput,
    files: &mut BootFiles<'_, SystemMount>,
) -> EarlyFire {
    let mut lines = Vec::new();
    let fire = act_on_early_fire(current, applied, facts, rule, files, &mut lines);
    for line in files.log.iter().chain(&lines) {
        crate::say!("neptron: {line}");
    }
    fire
}

/// The steps of the start on the machine: sysfs, the wait with the
/// clock of the run, and the mount command of the system.
struct KmsSteps<'a> {
    sysfs: &'a std::path::Path,
    matrix: Option<&'a Matrix>,
    clock: &'a Monotonic,
    stop: &'a AtomicBool,
    mount: SystemMount,
}

impl StartSteps for KmsSteps<'_> {
    type Mount = SystemMount;

    fn platform(&mut self) -> neptron_platform::Platform {
        neptron_platform::detect(self.sysfs).unwrap_or_default()
    }

    fn wait(&mut self) -> Option<bool> {
        let waited = wait_for_a_display(self.sysfs, self.matrix, self.clock, self.stop);
        if self.stop.load(Ordering::Relaxed) {
            return None;
        }
        Some(matches!(waited, Waited::TimedOut { .. }))
    }

    fn mount(&mut self) -> &mut SystemMount {
        &mut self.mount
    }

    fn log(&mut self, line: String) {
        crate::say!("neptron: {line}");
    }
}

/// Waits a bounded time for a connector that qualifies, and logs how the
/// wait ended. A stop request ends the wait.
fn wait_for_a_display(
    sysfs: &std::path::Path,
    matrix: Option<&Matrix>,
    clock: &Monotonic,
    stop: &AtomicBool,
) -> Waited {
    let pause = |until_ns: u64| {
        let now_ns = clock.now_ns();
        if until_ns > now_ns {
            std::thread::sleep(Duration::from_nanos(until_ns - now_ns));
        }
    };
    let waited = wait_with_looks(
        clock,
        pause,
        || stop.load(Ordering::Relaxed),
        || Look::at(&neptron_platform::detect(sysfs).unwrap_or_default(), matrix),
    );
    if let Some(line) = wait_line(waited) {
        crate::say!("neptron: {line}");
    }
    waited
}
