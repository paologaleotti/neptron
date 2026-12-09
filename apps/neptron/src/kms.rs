//! The device backend: DRM/KMS on the launcher's descriptor, SDL3
//! gamepads, evdev keyboards and the SDL3 audio sink.

use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use neptron::boot_output::{self, OutputPlan};
use neptron::devices::{audio_output_setting, open_audio};
use neptron::display::{AUTO, Detected, usable_tv_output};
use neptron::display_wait::{
    Look, NO_DISPLAY_EXIT_CODE, OpenFailure, Waited, open_failure_exit_code, wait_line,
    wait_with_looks,
};
use neptron::logbook::LogLines;
use neptron::options::Options;
use neptron::output_start::{Opening, Start, StartFacts, StartSteps, held_only, start_output};
use neptron::pi_output::SystemMount;
use neptron::presets::Presets;
use neptron::prestart::Prestart;
use neptron::video_output::{DEVICE_TREE, MachineFacts, Model};
use neptron::video_restart::{
    NoInputYet, counter_after_ready, counter_value, include_step, read_counter, write_counter,
};
use neptron::video_start::{
    BootFiles, IncludeOutcome, OpenPlan, RunVideo, carry_out, open_plan, rule_output, run_applied,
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
}

impl InputSource for Inputs {
    fn poll(&mut self, out: &mut Vec<InputEvent>) {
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

    fn pad_map(&self, pad: neptron_input::PadKey) -> Option<neptron_input::PadMap> {
        self.pads.as_ref().and_then(|pads| pads.pad_map(pad))
    }

    fn set_shoulder_triggers(&mut self, on: bool) {
        if let Some(pads) = &mut self.pads {
            pads.set_shoulder_triggers(on);
        }
    }
}

/// Runs the frontend on the DRM device that the launcher holds.
pub fn run(
    options: &Options,
    next: Option<NextRun>,
    stop: Arc<AtomicBool>,
    log: LogLines,
) -> ExitCode {
    let paths = &options.paths;
    let clock = Monotonic {
        start: Instant::now(),
    };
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
    // no-display exit and scans the cards again.
    if held.as_ref().is_some_and(Vec::is_empty) {
        crate::say!("neptron: the launcher passes no display card");
        return ExitCode::from(NO_DISPLAY_EXIT_CODE);
    }
    let power =
        neptron::power::control_from(std::env::var_os(neptron::power::POWER_ENV).as_deref());
    let platform = held_only(
        neptron_platform::detect(&paths.sysfs).unwrap_or_default(),
        held.as_deref(),
    );
    let model = Model::read(std::path::Path::new(DEVICE_TREE));
    let facts = MachineFacts::of_platform(
        model,
        &platform,
        held.as_deref(),
        neptron::boot_write::read_include(&paths.boot),
    );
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
    let file_choice = video.applied.choice.clone();
    let file_forms = video.applied.include.clone();
    let mut applied = video.applied;
    let mut video_notice = None;
    if next.is_none() {
        let step = include_step(
            applied.include.as_ref(),
            &facts.include,
            counter,
            power,
            &mut NoInputYet,
        );
        let marker = neptron::boot_write::BootPlatform::of_model(model).marker();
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
        match outcome {
            IncludeOutcome::Restart => return ExitCode::from(neptron::power::REBOOT_EXIT_CODE),
            IncludeOutcome::Run {
                applied: run,
                notice,
            } => {
                applied = run;
                video_notice = notice;
            }
            IncludeOutcome::Recovered { applied: run } => applied = run,
        }
        // A write of the step that failed after its rename leaves another
        // include than the one the start read.
        facts.include = neptron::boot_write::read_include(&paths.boot);
    }
    let applied = run_applied(applied, &facts);
    let run_video = RunVideo::new(
        facts.clone(),
        file_choice,
        &neptron::boot_file::read(&paths.boot_file()),
        &platform,
    );
    let (named, named_card) = match open_plan(&applied, &platform, held.as_deref(), rule) {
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
    // The table is built in, so a failure is a build defect: logged once,
    // and the wait then has no composite to fall back on.
    let matrix = Matrix::builtin()
        .inspect_err(|e| crate::say!("neptron: {e}; no composite fallback"))
        .ok();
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
    // Before the display opens, the subconnector is not known: the class
    // here only orders the connectors, and the boot reads the class again
    // for the connector in use.
    let detected = Detected::read_on(
        &paths.sysfs,
        card.as_deref(),
        output.as_deref().unwrap_or(AUTO),
        None,
    );
    let presets = Presets::load(&paths.monitors())
        .map(|(p, _)| p)
        .unwrap_or_default();
    // The buffers are made once, at the size of the largest mode the caps
    // allow, so the boot cuts the panel's modes to them.
    let caps = detected.backend_caps(&monitor);
    let config = KmsConfig {
        caps,
        output,
        crt: detected.is_crt(&monitor, &presets),
        buffer_width: caps.max_width,
        buffer_height: caps.max_height,
        writeback: false,
    };
    let mut display = match KmsDisplay::from_env_on(card.as_deref(), config) {
        Ok(display) => display,
        Err(e) => {
            crate::say!("neptron: cannot open the display: {e}");
            let failure = match e {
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
    let output = display.connector_name().to_owned();
    // The card that opened, which `run/output` keeps: with no card from
    // the start, the backend opens the first card of the launcher.
    let card = display.card_name().map(str::to_owned);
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
    let display_card = neptron::devices::pi_hdmi_audio_card(machine, &output);
    let opened = open_audio(
        Sdl3Outputs::start().map_err(|e| e.to_string()),
        &audio_output_setting(paths),
        display_card.as_deref(),
    );
    crate::say!("neptron: {}", opened.log);
    for notice in &opened.notices {
        crate::say!("neptron: {notice}");
    }
    notices.extend(opened.notices);
    if let Some(text) = neptron::devices::board_sound_notice(machine, &output, &opened.outputs) {
        crate::say!("neptron: {text}");
        // Each game launch is a new run: the notice shows in the first run
        // of a boot only, and the log has it in each run.
        if next.is_none() {
            notices.push(text.to_owned());
        }
    }
    let audio = opened.sink;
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
        probe,
        tv_standards,
        notices,
        boot_file: imported,
        audio_outputs: opened.outputs,
        power: neptron::power::control_from(std::env::var_os(neptron::power::POWER_ENV).as_deref()),
        pulse,
        prompt_hung,
        catalog: None,
        machine: None,
        video: Some(run_video),
    };
    let devices = Devices {
        display,
        audio,
        input: Inputs {
            pads,
            keyboards: neptron_input::EvdevKeyboards::new(),
            keyboard_notices: std::cell::RefCell::new(Vec::with_capacity(
                neptron_input::MAX_NOTICES + 1,
            )),
        },
        clock,
    };
    let booted = Shell::boot(paths.clone(), devices, runtime, next);
    if matches!(booted, Ok(neptron::Booted::Ready(_)))
        && let Some(value) = counter_after_ready(counter, file_forms.as_ref(), &facts.include)
        && let Err(e) = write_counter(&counter_path, value)
    {
        crate::say!("neptron: cannot reset the restart counter of the video output: {e}");
    }
    let code = crate::run_booted(options, booted);
    drop(heartbeat);
    code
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
