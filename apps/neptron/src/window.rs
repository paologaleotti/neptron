//! The desktop window backend: the SDL3 window, the keyboard as a pad and
//! the SDL3 audio sink, in real time.

use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use neptron::devices::{audio_output_setting, open_audio};
use neptron::logbook::LogLines;
use neptron::options::Options;
use neptron::relaunch::Taken;
use neptron::{Devices, Runtime, Shell};
use neptron_audio::{Resampling, Sdl3Outputs};
use neptron_backend::{Clock, InputSource};
use neptron_session::RunRateSource;
use neptron_types::InputEvent;
use neptron_window::KeyboardPad;

/// The keyboard of the window, which also reports a closed window.
struct WindowInput {
    pad: KeyboardPad,
    quit: Arc<AtomicBool>,
}

impl InputSource for WindowInput {
    fn poll(&mut self, out: &mut Vec<InputEvent>) {
        self.pad.poll(out);
        if self.pad.quit_requested() {
            self.quit.store(true, Ordering::Relaxed);
        }
    }
}

/// The window has no gamepad: the keyboard plays as player 1.
impl neptron_input::PadRoster for WindowInput {
    fn roster(&self) -> neptron_input::Roster {
        neptron_input::Roster::new()
    }

    fn roster_changes(&self) -> u64 {
        0
    }
}

/// Runs the frontend in a desktop window.
pub fn run(options: &Options, taken: Taken, quit: Arc<AtomicBool>, log: LogLines) -> ExitCode {
    let Taken { next, refused } = taken;
    let (display, pad) = match neptron_window::open("NEPTRON") {
        Ok(window) => window,
        Err(e) => {
            crate::say!("neptron: cannot open the window: {e}");
            return ExitCode::FAILURE;
        }
    };
    // A desktop window opens no connector: its facts have no card, so a
    // connector in `[video]` gives `auto` with the notice of the file.
    let facts =
        neptron::video_output::MachineFacts::new(neptron::video_output::Model::Pc, Vec::new());
    let prestart =
        neptron::prestart::prepare(&options.paths, facts, &mut neptron::pi_output::SystemMount);
    let mut notices = Vec::new();
    // The device opens here, once per process, before the first frame:
    // every launch and every return to the game list is a new process, so
    // a new output takes effect at the next run.
    let opened = open_audio(
        Sdl3Outputs::start().map_err(|e| e.to_string()),
        &audio_output_setting(&options.paths),
        None,
    );
    crate::say!("neptron: {}", opened.log);
    for notice in &opened.notices {
        crate::say!("neptron: {notice}");
    }
    notices.extend(opened.notices);
    let audio = opened.sink;
    let clock = display.clock();
    let runtime = Runtime {
        run_rate: RunRateSource::Measured,
        resampling: Resampling::Sinc,
        pace: Box::new(move |until_ns| {
            let now_ns = clock.now_ns();
            if until_ns > now_ns {
                std::thread::sleep(Duration::from_nanos(until_ns - now_ns));
            }
        }),
        quit: Some(quit.clone()),
        log: Some(log),
        output: "window".to_owned(),
        card: None,
        subconnector: None,
        drives_wire: false,
        probe: None,
        tv_standards: None,
        notices,
        boot_file: prestart.imported,
        start_log: refused.into_iter().collect(),
        audio_outputs: opened.outputs,
        // A desktop run never turns off the computer it runs on.
        power: false,
        // The window has no watchdog: a hung game closes with its window.
        pulse: neptron::heartbeat::Pulse::default(),
        prompt_hung: false,
        catalog: None,
        machine: None,
        video: None,
        // A desktop run has no hold at power-on and plays no PC speaker.
        tones: None,
        video_output: None,

        version: neptron::VERSION,
    };
    let devices = Devices {
        display,
        audio,
        input: WindowInput { pad, quit },
        clock,
    };
    let booted = Shell::boot(options.paths.clone(), devices, runtime, next);
    crate::run_booted(options, booted).0
}
