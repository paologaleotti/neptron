//! The launcher. It holds the DRM descriptor of every display card,
//! starts the frontend, passes the cards in `NEPTRON_DRM_FD` and respawns
//! the frontend with a backoff.

#![forbid(unsafe_code)]

mod args;
mod backoff;
mod device;
mod power;
mod power_button;
mod stopping;
mod supervise;
mod watchdog;

use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::process::{Command, ExitCode};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process};

use args::Devices;
use backoff::Backoff;
use device::{DRI_DIR, DRM_CLASS, DRM_FD_ENV, DeviceError, Held};
use power::{POWER_ENV, POWER_ENV_ON, POWER_FAILED_ENV, Power};
use power_button::{BUTTON_NAME, INPUT_CLASS, INPUT_DIR, PowerButton};
use stopping::{STOP_WAIT_NS, StopAction, Stopping};
use supervise::{Ended, Frontend, Time, supervise};
use watchdog::{
    HANG_WAIT_NS, HEARTBEAT_ENV, HUNG_ENV, HUNG_ENV_ON, HeartbeatSocket, PROMPT_GRACE_NS,
    PROMPT_HUNG_ENV, PromptWatch, Watchdog, socket_path,
};

fn main() -> ExitCode {
    let options = match args::parse(std::env::args_os().skip(1)) {
        Ok(options) => options,
        Err(e) => {
            say!("neptron-launch: {e}");
            return ExitCode::from(2);
        }
    };
    // The signals are watched before the device opens, so a stop ends
    // the wait after a failed open at once.
    let stop = Arc::new(AtomicBool::new(false));
    for signal in [signal_hook::consts::SIGTERM, signal_hook::consts::SIGINT] {
        if let Err(e) = signal_hook::flag::register(signal, Arc::clone(&stop)) {
            say!("neptron-launch: cannot watch signal {signal}: {e}");
            return ExitCode::FAILURE;
        }
    }
    let mut time = MonotonicTime {
        start: Instant::now(),
        stop: Arc::clone(&stop),
    };
    let Ok(device) = open_device(
        &options.device,
        Path::new(DRM_CLASS),
        Path::new(DRI_DIR),
        &mut time,
    ) else {
        return ExitCode::FAILURE;
    };
    let heartbeat =
        match HeartbeatSocket::bind(socket_path(&std::env::temp_dir(), std::process::id())) {
            Ok(socket) => Some(socket),
            Err(e) => {
                say!("neptron-launch: no watchdog for a hung game: cannot bind its socket: {e}");
                None
            }
        };
    let button = if options.power {
        open_power_button(Path::new(INPUT_CLASS), Path::new(INPUT_DIR))
    } else {
        None
    };
    let mut frontend = Process {
        program: options.program,
        args: options.args,
        drm: device.as_ref().map(Held::env_value),
        held: device,
        power: options.power,
        power_failed: None,
        stop: Arc::clone(&stop),
        stop_wait: Duration::from_nanos(STOP_WAIT_NS),
        heartbeat,
        hang_wait: Duration::from_nanos(HANG_WAIT_NS),
        hung: false,
        prompt_grace: Duration::from_nanos(PROMPT_GRACE_NS),
        prompt_hung: false,
        button,
        button_pressed: false,
    };
    // The devices stay open until the launcher exits, also during a power
    // request: the last validated mode stays on the wire until init stops
    // the launcher.
    let mut backoff = Backoff::new();
    loop {
        match supervise(&mut frontend, &mut time, &mut backoff) {
            Ok(Ended { runs, power: None }) => {
                say!("neptron-launch: the frontend ended after {runs} runs");
                return ExitCode::SUCCESS;
            }
            Ok(Ended {
                power: Some(power), ..
            }) => match carry_out(power, options.power, power::run_command, &mut time, &stop) {
                AfterPower::Stop => return ExitCode::SUCCESS,
                AfterPower::Failed => frontend.power_failed = Some(power),
            },
            Err(e) => {
                say!("neptron-launch: {e}");
                return ExitCode::FAILURE;
            }
        }
    }
}

/// What the launcher does after a power request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AfterPower {
    /// Stop, as after a quit.
    Stop,
    /// The request failed and the machine still runs: start the frontend
    /// again, and tell it.
    Failed,
}

/// Writes a line to standard error. A failed write loses the line: the
/// launcher must not panic or stop over its log, and `eprintln!` panics on
/// a write error.
macro_rules! say {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        // A line that cannot be written is lost; see above.
        let _ = writeln!(std::io::stderr(), $($arg)*);
    }};
}
use say;

/// Carries out the reboot or the power-off that the frontend asked for,
/// when the launcher has power control (`control`): it asks init with
/// `run`, then waits for the stop signal of the shutdown. With no power
/// control, or after a stop signal, the launcher stops as after a quit.
///
/// A request that fails leaves the machine running. The launcher then
/// starts the frontend again, with [`POWER_FAILED_ENV`] for that start, so
/// the menus come back with a word about it.
fn carry_out(
    power: Power,
    control: bool,
    run: impl FnOnce(&'static str) -> io::Result<Option<i32>>,
    time: &mut impl Time,
    stop: &AtomicBool,
) -> AfterPower {
    if !control {
        say!(
            "neptron-launch: the frontend asks for {}, and the launcher has no --power; it stops",
            power.name()
        );
        return AfterPower::Stop;
    }
    // A stop between the end of the run and here comes from init or a
    // bench tool, which stops the launcher for its own reason: it wins.
    if stop.load(Ordering::Relaxed) {
        say!(
            "neptron-launch: the frontend asks for {}, and a stop signal came first; it stops",
            power.name()
        );
        return AfterPower::Stop;
    }
    say!(
        "neptron-launch: the frontend asks for {}; {}",
        power.name(),
        power.command()
    );
    match power::request(power, run, time, || stop.load(Ordering::Relaxed)) {
        Ok(()) => {
            say!(
                "neptron-launch: init stops the launcher for {}",
                power.name()
            );
            AfterPower::Stop
        }
        Err(e) => {
            say!("neptron-launch: {e}; the frontend starts again and says so");
            AfterPower::Failed
        }
    }
}

/// How often the launcher looks at its child and at the stop signal.
const CHILD_POLL: Duration = Duration::from_millis(20);

/// The wait after a failed open of the DRM devices before the launcher
/// exits, in nanoseconds. Init starts the launcher again at once, so with
/// no wait a missing display card (a driver that has not bound yet) would
/// start it in a tight loop.
const DEVICE_MISSING_WAIT_NS: u64 = 2_000_000_000;

/// Waits `ns` with `sleep`, in steps of [`CHILD_POLL`], and ends at once
/// when `stop` is set: init must not wait for the backoff to stop the
/// launcher. The steps add up to `ns` with no stop.
fn wait_or_stop(ns: u64, stop: &AtomicBool, mut sleep: impl FnMut(u64)) {
    let step_ns = u64::try_from(CHILD_POLL.as_nanos()).unwrap_or(u64::MAX);
    let mut left = ns;
    while left > 0 && !stop.load(Ordering::Relaxed) {
        let step = left.min(step_ns);
        sleep(step);
        left -= step;
    }
}

/// Opens the DRM devices of `devices`: every display card that the DRM
/// class folder `class` shows, from the node folder `dri`, or the named
/// device. No card with a connector is an empty list, not a failure. A
/// failure is logged in one line and followed by
/// [`DEVICE_MISSING_WAIT_NS`] on `time`.
fn open_device(
    devices: &Devices,
    class: &Path,
    dri: &Path,
    time: &mut impl Time,
) -> Result<Option<Held>, DeviceError> {
    let held = match devices {
        Devices::None => return Ok(None),
        Devices::Named(path) => Held::named(path),
        Devices::EveryDisplayCard => Held::every_display_card(class, dri).map(|(held, lines)| {
            for line in lines {
                say!("neptron-launch: {line}");
            }
            held
        }),
    };
    held.map(Some).map_err(|e| {
        say!(
            "neptron-launch: {e}; exit in {} ms",
            DEVICE_MISSING_WAIT_NS / 1_000_000
        );
        time.wait_ns(DEVICE_MISSING_WAIT_NS);
        e
    })
}

/// Opens the power button of a Pi 5 under the input class folder `class`
/// and the node folder `dev`. With none, or one that does not open, the
/// launcher runs with no button: a log line says why.
fn open_power_button(class: &Path, dev: &Path) -> Option<PowerButton> {
    let path = power_button::find(class, dev)?;
    match PowerButton::open(path.clone()) {
        Ok(button) => {
            say!(
                "neptron-launch: the power button {BUTTON_NAME} is {}",
                path.display()
            );
            Some(button)
        }
        Err(e) => {
            say!(
                "neptron-launch: cannot open the power button {}: {e}",
                path.display()
            );
            None
        }
    }
}

/// The frontend as a child process with the cards and their descriptor
/// numbers in its environment.
struct Process {
    program: OsString,
    args: Vec<OsString>,
    /// The value of [`DRM_FD_ENV`]; `None` with no device.
    drm: Option<String>,
    /// The devices; each run scans the display cards again first
    /// ([`Held::scan_again`]).
    held: Option<Held>,
    /// True when the launcher has power control: the frontend gets
    /// [`POWER_ENV`].
    power: bool,
    /// The power request that failed before this start: the next start
    /// only gets [`POWER_FAILED_ENV`].
    power_failed: Option<Power>,
    /// Set by SIGTERM or SIGINT.
    stop: Arc<AtomicBool>,
    /// The wait between the forwarded SIGTERM and SIGKILL.
    stop_wait: Duration,
    /// The socket of the heartbeats of a game; `None` runs with no
    /// watchdog.
    heartbeat: Option<HeartbeatSocket>,
    /// How long a game may send no heartbeat before SIGKILL.
    hang_wait: Duration,
    /// The watchdog killed the last run: the next start only gets
    /// [`HUNG_ENV`].
    hung: bool,
    /// How long after the deadline of a display change that waits the
    /// frontend may send no new time before SIGKILL.
    prompt_grace: Duration,
    /// The prompt watch killed the last run: the next start only gets
    /// [`PROMPT_HUNG_ENV`].
    prompt_hung: bool,
    /// The power button of a Pi 5, read only with power control.
    button: Option<PowerButton>,
    /// The power button stopped the run: the launcher powers off after it.
    button_pressed: bool,
}

impl Frontend for Process {
    /// Runs the child to its end. A stop signal is forwarded to it as
    /// SIGTERM once, and the launcher waits for it, so no orphan keeps DRM
    /// master. A child still there after the stop wait gets SIGKILL: a
    /// frontend stuck inside a core never reads its stop flag.
    ///
    /// A game that sent a heartbeat and then none for the hang wait gets
    /// SIGKILL too, with no SIGTERM, for the same reason; the next start
    /// learns of it. So does a frontend that sent the time left of a
    /// display change and no new time past its deadline and the grace.
    ///
    /// A press of the power button while no frontend runs (in the wait of
    /// the backoff) waits in the device: no run starts, and the supervisor
    /// powers off.
    fn run(&mut self) -> io::Result<Option<i32>> {
        self.read_button();
        if self.button_pressed {
            return Ok(None);
        }
        if let Some(held) = &mut self.held {
            for line in held.scan_again() {
                say!("neptron-launch: {line}");
            }
            self.drm = Some(held.env_value());
        }
        let mut command = Command::new(&self.program);
        command.args(&self.args);
        if let Some(drm) = &self.drm {
            command.env(DRM_FD_ENV, drm);
        }
        if self.power {
            command.env(POWER_ENV, POWER_ENV_ON);
        } else {
            command.env_remove(POWER_ENV);
        }
        match self.power_failed.take() {
            Some(power) => command.env(POWER_FAILED_ENV, power.failed_value()),
            None => command.env_remove(POWER_FAILED_ENV),
        };
        match &self.heartbeat {
            Some(socket) => command.env(HEARTBEAT_ENV, socket.path()),
            None => command.env_remove(HEARTBEAT_ENV),
        };
        if std::mem::take(&mut self.hung) {
            command.env(HUNG_ENV, HUNG_ENV_ON);
        } else {
            command.env_remove(HUNG_ENV);
        }
        if std::mem::take(&mut self.prompt_hung) {
            command.env(PROMPT_HUNG_ENV, HUNG_ENV_ON);
        } else {
            command.env_remove(PROMPT_HUNG_ENV);
        }
        // Beats left from the run before must not arm this one.
        if let Some(socket) = &self.heartbeat {
            socket.drain(|_| {});
        }
        let mut child = command.spawn()?;
        let start = Instant::now();
        let wait_ns = u64::try_from(self.stop_wait.as_nanos()).unwrap_or(u64::MAX);
        let mut stopping = Stopping::new(wait_ns);
        let mut watchdog =
            Watchdog::new(u64::try_from(self.hang_wait.as_nanos()).unwrap_or(u64::MAX));
        let mut prompt_watch =
            PromptWatch::new(u64::try_from(self.prompt_grace.as_nanos()).unwrap_or(u64::MAX));
        loop {
            if let Some(status) = child.try_wait()? {
                return Ok(status.code());
            }
            let now_ns = u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX);
            if let Some(socket) = &self.heartbeat {
                socket.drain(|datagram| {
                    watchdog.take(datagram[0], now_ns);
                    prompt_watch.take(datagram, now_ns);
                });
            }
            if watchdog.expired(now_ns) {
                // The signal goes first, as for the stop below.
                kill_process(Pid::from_child(&child), Signal::KILL)?;
                self.hung = true;
                say!(
                    "neptron-launch: the game sent no heartbeat for {} ms; SIGKILL",
                    self.hang_wait.as_millis()
                );
            }
            if prompt_watch.expired(now_ns) {
                // The signal goes first, as for the stop below.
                kill_process(Pid::from_child(&child), Signal::KILL)?;
                self.prompt_hung = true;
                say!(
                    "neptron-launch: the frontend sent no heartbeat {} ms after the deadline of its display change; SIGKILL",
                    self.prompt_grace.as_millis()
                );
            }
            self.read_button();
            match stopping.next(self.stopping() || self.button_pressed, now_ns) {
                StopAction::Wait => {}
                StopAction::Term => kill_process(Pid::from_child(&child), Signal::TERM)?,
                StopAction::Kill => {
                    // The signal goes first: a log write can block on a
                    // stuck log pipe, and the stop must not wait for it.
                    kill_process(Pid::from_child(&child), Signal::KILL)?;
                    say!(
                        "neptron-launch: the frontend did not end {} ms after SIGTERM; SIGKILL",
                        self.stop_wait.as_millis()
                    );
                }
            }
            std::thread::sleep(CHILD_POLL);
        }
    }

    fn stopping(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn take_power_press(&mut self) -> bool {
        std::mem::take(&mut self.button_pressed)
    }
}

impl Process {
    /// Looks at the power button once. A press stops the frontend as a stop
    /// signal does; the power-off follows its end. A device that cannot be
    /// read is closed for the rest of the boot.
    fn read_button(&mut self) {
        if self.button_pressed {
            return;
        }
        let Some(button) = &mut self.button else {
            return;
        };
        match button.pressed() {
            Ok(false) => {}
            Ok(true) => {
                self.button_pressed = true;
                say!(
                    "neptron-launch: the power button: the frontend stops, then the machine powers off"
                );
            }
            Err(e) => {
                say!(
                    "neptron-launch: cannot read the power button {}: {e}; it does nothing in this boot",
                    button.path().display()
                );
                self.button = None;
            }
        }
    }
}

struct MonotonicTime {
    start: Instant,
    /// Set by SIGTERM or SIGINT: it ends a wait at once.
    stop: Arc<AtomicBool>,
}

impl Time for MonotonicTime {
    fn now_ns(&self) -> u64 {
        u64::try_from(self.start.elapsed().as_nanos()).unwrap_or(u64::MAX)
    }

    fn wait_ns(&mut self, ns: u64) {
        wait_or_stop(ns, &self.stop, |step| {
            std::thread::sleep(Duration::from_nanos(step));
        });
    }
}

#[cfg(test)]
mod tests {
    use std::os::fd::AsRawFd;

    use super::*;
    use crate::backoff::RELAUNCH_EXIT_CODE;

    fn shell(script: &str, fd: Option<i32>) -> Process {
        Process {
            program: "/bin/sh".into(),
            args: vec!["-c".into(), script.into()],
            drm: fd.map(|fd| fd.to_string()),
            held: None,
            power: false,
            power_failed: None,
            stop: Arc::new(AtomicBool::new(false)),
            stop_wait: Duration::from_nanos(STOP_WAIT_NS),
            heartbeat: None,
            hang_wait: Duration::from_nanos(HANG_WAIT_NS),
            hung: false,
            prompt_grace: Duration::from_nanos(PROMPT_GRACE_NS),
            prompt_hung: false,
            button: None,
            button_pressed: false,
        }
    }

    #[test]
    fn a_game_with_no_heartbeat_is_killed_and_the_next_start_learns_of_it() {
        let dir = std::env::temp_dir();
        let ready = dir.join(format!("neptron-launch-hang-{}", std::process::id()));
        // A leftover of an earlier run with the same process id; absence is fine.
        let _ = std::fs::remove_file(&ready);
        let path = socket_path(&dir, std::process::id());
        let socket = HeartbeatSocket::bind(path.clone()).expect("bind");
        let check = format!(
            "test \"${HEARTBEAT_ENV}\" = {} && test -z \"${{{HUNG_ENV}+set}}\" && : > {} && exec sleep 30",
            path.display(),
            ready.display()
        );
        let mut child = shell(&check, None);
        child.heartbeat = Some(socket);
        child.hang_wait = Duration::from_millis(300);
        let runner = std::thread::spawn(move || {
            let code = child.run();
            (child, code)
        });
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while !ready.exists() {
            assert!(
                std::time::Instant::now() < deadline,
                "the child did not start"
            );
            std::thread::yield_now();
        }
        let beat = std::time::Instant::now();
        let sender = std::os::unix::net::UnixDatagram::unbound().expect("a sender");
        sender.send_to(&[watchdog::BEAT], &path).expect("one beat");
        let (mut child, code) = runner.join().expect("the runner");
        assert_eq!(code.expect("run"), None, "SIGKILL ends it");
        let after = beat.elapsed();
        assert!(
            after >= Duration::from_millis(300) && after < Duration::from_secs(10),
            "killed after the hang wait: {after:?}"
        );
        assert!(child.hung);
        let hung = format!("test \"${HUNG_ENV}\" = {HUNG_ENV_ON}");
        child.args = vec!["-c".into(), hung.into()];
        assert_eq!(
            child.run().expect("run"),
            Some(0),
            "the next start learns of it"
        );
        let once = format!("test -z \"${{{HUNG_ENV}+set}}\"");
        child.args = vec!["-c".into(), once.into()];
        assert_eq!(child.run().expect("run"), Some(0), "once");
        // The file is the test's own; a failed removal leaves a temp file.
        let _ = std::fs::remove_file(&ready);
    }

    #[test]
    fn a_frontend_that_hangs_with_the_dialog_open_is_killed_and_the_next_start_learns_of_it() {
        let dir = std::env::temp_dir();
        let ready = dir.join(format!("neptron-launch-prompt-{}", std::process::id()));
        // A leftover of an earlier run with the same process id; absence is fine.
        let _ = std::fs::remove_file(&ready);
        let path = dir.join(format!(
            "neptron-launch-prompt-{}.heartbeat",
            std::process::id()
        ));
        let socket = HeartbeatSocket::bind(path.clone()).expect("bind");
        let check = format!(
            "test -z \"${{{PROMPT_HUNG_ENV}+set}}\" && : > {} && exec sleep 30",
            ready.display()
        );
        let mut child = shell(&check, None);
        child.heartbeat = Some(socket);
        child.prompt_grace = Duration::from_millis(200);
        let runner = std::thread::spawn(move || {
            let code = child.run();
            (child, code)
        });
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while !ready.exists() {
            assert!(
                std::time::Instant::now() < deadline,
                "the child did not start"
            );
            std::thread::yield_now();
        }
        let beat = std::time::Instant::now();
        let sender = std::os::unix::net::UnixDatagram::unbound().expect("a sender");
        let mut datagram = vec![watchdog::PROMPT];
        datagram.extend_from_slice(&100_000_000_u64.to_le_bytes());
        sender.send_to(&datagram, &path).expect("one prompt beat");
        let (mut child, code) = runner.join().expect("the runner");
        assert_eq!(code.expect("run"), None, "SIGKILL ends it");
        let after = beat.elapsed();
        assert!(
            after >= Duration::from_millis(300) && after < Duration::from_secs(10),
            "killed after the deadline and the grace: {after:?}"
        );
        assert!(child.prompt_hung);
        assert!(!child.hung, "the game watchdog did not fire");
        let hung = format!("test \"${PROMPT_HUNG_ENV}\" = {HUNG_ENV_ON}");
        child.args = vec!["-c".into(), hung.into()];
        assert_eq!(
            child.run().expect("run"),
            Some(0),
            "the next start learns of it"
        );
        let once = format!("test -z \"${{{PROMPT_HUNG_ENV}+set}}\"");
        child.args = vec!["-c".into(), once.into()];
        assert_eq!(child.run().expect("run"), Some(0), "once");
        // The file is the test's own; a failed removal leaves a temp file.
        let _ = std::fs::remove_file(&ready);
    }

    #[test]
    fn a_game_that_never_beats_is_never_killed() {
        let path = socket_path(&std::env::temp_dir(), std::process::id());
        let mut child = shell("sleep 1; exit 0", None);
        child.heartbeat = Some(HeartbeatSocket::bind(path).expect("bind"));
        child.hang_wait = Duration::from_millis(100);
        assert_eq!(child.run().expect("run"), Some(0));
        assert!(!child.hung);
    }

    #[test]
    fn the_frontend_learns_of_power_control_from_its_environment() {
        let check = format!("test \"${POWER_ENV}\" = {POWER_ENV_ON}");
        let mut on = shell(&check, None);
        on.power = true;
        assert_eq!(on.run().expect("run"), Some(0));
        let check_unset = format!("test -z \"${{{POWER_ENV}+set}}\"");
        assert_eq!(shell(&check_unset, None).run().expect("run"), Some(0));
    }

    #[test]
    fn only_the_start_after_a_failed_request_learns_of_it() {
        let check = format!(
            "test \"${POWER_FAILED_ENV}\" = {}",
            Power::PowerOff.failed_value()
        );
        let mut child = shell(&check, None);
        child.power_failed = Some(Power::PowerOff);
        assert_eq!(child.run().expect("run"), Some(0));
        assert_eq!(child.power_failed, None, "one start only");
        let unset = format!("test -z \"${{{POWER_FAILED_ENV}+set}}\"");
        child.args = vec!["-c".into(), unset.into()];
        assert_eq!(child.run().expect("run"), Some(0));
    }

    #[test]
    fn a_power_request_runs_the_command_once_and_exits_cleanly_on_the_stop() {
        let stop = AtomicBool::new(false);
        let mut runs = Vec::new();
        let mut waits = StopInWait {
            stop: &stop,
            waits: Vec::new(),
        };
        let code = carry_out(
            Power::PowerOff,
            true,
            |c| {
                runs.push(c);
                Ok(Some(0))
            },
            &mut waits,
            &stop,
        );
        assert_eq!(code, AfterPower::Stop);
        assert_eq!(runs, [power::POWER_OFF_COMMAND]);
        assert_eq!(waits.waits, [power::POWER_STOP_WAIT_NS]);
    }

    #[test]
    fn a_failed_power_request_starts_the_frontend_again() {
        let stop = AtomicBool::new(false);
        let mut clock = Waits(Vec::new());
        let failed = carry_out(Power::Reboot, true, |_| Ok(Some(1)), &mut clock, &stop);
        assert_eq!(failed, AfterPower::Failed);
        let missing = carry_out(
            Power::Reboot,
            true,
            |_| Err(io::Error::from(io::ErrorKind::NotFound)),
            &mut clock,
            &stop,
        );
        assert_eq!(missing, AfterPower::Failed);
        assert!(clock.0.is_empty(), "no wait after a failed command");
        let no_stop = carry_out(Power::Reboot, true, |_| Ok(Some(0)), &mut clock, &stop);
        assert_eq!(
            no_stop,
            AfterPower::Failed,
            "init never stopped the launcher"
        );
        assert_eq!(clock.0, [power::POWER_STOP_WAIT_NS]);
    }

    #[test]
    fn a_stop_that_came_before_the_command_wins_and_runs_nothing() {
        let stop = AtomicBool::new(true);
        let mut clock = Waits(Vec::new());
        for power in [Power::Reboot, Power::PowerOff] {
            let code = carry_out(
                power,
                true,
                |c| panic!("{c} must not run after a stop"),
                &mut clock,
                &stop,
            );
            assert_eq!(code, AfterPower::Stop);
        }
        assert!(clock.0.is_empty(), "no wait after a stop");
    }

    #[test]
    fn with_no_power_control_a_request_runs_nothing_and_stops() {
        let stop = AtomicBool::new(false);
        let mut clock = Waits(Vec::new());
        let code = carry_out(
            Power::PowerOff,
            false,
            |c| panic!("{c} must not run"),
            &mut clock,
            &stop,
        );
        assert_eq!(code, AfterPower::Stop);
        assert!(clock.0.is_empty());
    }

    /// A clock whose wait ends with the stop flag set, as the SIGTERM of
    /// the stop script does.
    struct StopInWait<'a> {
        stop: &'a AtomicBool,
        waits: Vec<u64>,
    }

    impl Time for StopInWait<'_> {
        fn now_ns(&self) -> u64 {
            0
        }

        fn wait_ns(&mut self, ns: u64) {
            self.waits.push(ns);
            self.stop.store(true, Ordering::Relaxed);
        }
    }

    #[test]
    fn a_stop_signal_is_forwarded_to_the_child() {
        let mut child = shell("sleep 30", None);
        child.stop.store(true, Ordering::Relaxed);
        let start = std::time::Instant::now();
        assert_eq!(
            child.run().expect("run"),
            None,
            "the child ends by the signal"
        );
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "{:?}",
            start.elapsed()
        );
        assert!(child.stopping());
    }

    /// The bytes of one press of `KEY_POWER` as evdev gives it.
    fn power_press() -> Vec<u8> {
        let mut press = vec![0u8; 2 * std::mem::size_of::<usize>()];
        press.extend(1u16.to_ne_bytes());
        press.extend(116u16.to_ne_bytes());
        press.extend(1i32.to_ne_bytes());
        press
    }

    #[test]
    fn a_press_of_the_power_button_stops_the_child_and_asks_for_the_power_off() {
        let node =
            std::env::temp_dir().join(format!("neptron-launch-button-{}", std::process::id()));
        std::fs::write(&node, b"").expect("node");
        // The child itself presses the button, so the press comes while it
        // runs.
        let octal: String = power_press().iter().map(|b| format!("\\{b:03o}")).collect();
        let mut child = shell(
            &format!("printf '{octal}' >> '{}'; sleep 30", node.display()),
            None,
        );
        child.button = Some(PowerButton::open(node.clone()).expect("open"));
        let start = std::time::Instant::now();
        assert_eq!(child.run().expect("run"), None, "the child ends by SIGTERM");
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "{:?}",
            start.elapsed()
        );
        assert!(!child.stopping(), "no stop signal");
        assert!(child.take_power_press());
        assert!(!child.take_power_press(), "once");
        std::fs::remove_file(&node).expect("clean");
    }

    /// A press while no frontend runs (in the wait of the backoff) powers off
    /// with no new run: the frontend does not start only to stop.
    #[test]
    fn a_press_before_a_run_powers_off_with_no_run() {
        let node =
            std::env::temp_dir().join(format!("neptron-launch-early-press-{}", std::process::id()));
        std::fs::write(&node, power_press()).expect("node");
        // A program that does not exist: a start of it is an error.
        let mut child = shell("", None);
        child.program = "/nonexistent/neptron".into();
        child.button = Some(PowerButton::open(node.clone()).expect("open"));
        assert_eq!(child.run().expect("no frontend starts"), None);
        assert!(child.take_power_press());
        std::fs::remove_file(&node).expect("clean");
    }

    #[test]
    fn a_child_that_ignores_sigterm_gets_sigkill_after_the_stop_wait() {
        let ready =
            std::env::temp_dir().join(format!("neptron-launch-ignore-{}", std::process::id()));
        // A leftover of an earlier run with the same process id; absence is fine.
        let _ = std::fs::remove_file(&ready);
        // The shell ignores SIGTERM before it says it is ready, so the stop
        // comes only after the trap is set.
        let mut child = shell(
            &format!("trap '' TERM; : > {}; while :; do :; done", ready.display()),
            None,
        );
        child.stop_wait = Duration::from_millis(300);
        let stop = Arc::clone(&child.stop);
        let runner = std::thread::spawn(move || child.run());
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while !ready.exists() {
            assert!(
                std::time::Instant::now() < deadline,
                "the child did not start"
            );
            std::thread::yield_now();
        }
        let stopped = std::time::Instant::now();
        stop.store(true, Ordering::Relaxed);
        let code = runner.join().expect("the runner").expect("run");
        assert_eq!(code, None, "SIGKILL ends it");
        let after = stopped.elapsed();
        assert!(
            after >= Duration::from_millis(300) && after < Duration::from_secs(10),
            "SIGTERM was ignored and SIGKILL came after the wait: {after:?}"
        );
        // The file is the test's own; a failed removal leaves a temp file.
        let _ = std::fs::remove_file(&ready);
    }

    /// Runs `wait_or_stop` for `ns` on a simulated clock, with the stop
    /// flag set when the clock reaches `stop_at_ns`. Returns the time the
    /// wait took on that clock.
    fn simulated_wait(ns: u64, stop_at_ns: Option<u64>) -> u64 {
        let stop = AtomicBool::new(false);
        let mut clock = 0;
        wait_or_stop(ns, &stop, |step| {
            clock += step;
            if stop_at_ns.is_some_and(|at| clock >= at) {
                stop.store(true, Ordering::Relaxed);
            }
        });
        clock
    }

    #[test]
    fn the_backoff_wait_runs_its_time_with_no_stop() {
        assert_eq!(simulated_wait(8_000_000_000, None), 8_000_000_000);
        assert_eq!(simulated_wait(5_000_000, None), 5_000_000);
    }

    #[test]
    fn a_stop_during_the_backoff_wait_ends_it_within_one_poll() {
        let poll = u64::try_from(CHILD_POLL.as_nanos()).unwrap();
        let waited = simulated_wait(8_000_000_000, Some(1_000_000_000));
        assert!(
            waited >= 1_000_000_000 && waited < 1_000_000_000 + poll,
            "{waited}"
        );
        let stop = AtomicBool::new(true);
        let mut slept = 0;
        wait_or_stop(8_000_000_000, &stop, |step| slept += step);
        assert_eq!(slept, 0, "a stop before the wait ends it at once");
    }

    /// A clock that records its waits.
    struct Waits(Vec<u64>);

    impl Time for Waits {
        fn now_ns(&self) -> u64 {
            0
        }

        fn wait_ns(&mut self, ns: u64) {
            self.0.push(ns);
        }
    }

    #[test]
    fn a_missing_device_waits_before_the_launcher_exits_and_no_card_does_not() {
        let mut waits = Waits(Vec::new());
        let missing = std::path::Path::new("/nonexistent/neptron/dri/card0");
        let nowhere = std::path::Path::new("/nonexistent/neptron/drm");
        let named = Devices::Named(missing.to_owned());
        assert!(open_device(&named, nowhere, nowhere, &mut waits).is_err());
        assert_eq!(waits.0, [DEVICE_MISSING_WAIT_NS]);
        let mut no_card = Waits(Vec::new());
        let every = Devices::EveryDisplayCard;
        let held = open_device(&every, nowhere, nowhere, &mut no_card)
            .expect("no display card is no failure")
            .expect("an empty list");
        assert_eq!(held.env_value(), "", "the frontend gets a list of no cards");
        assert!(no_card.0.is_empty(), "no wait, no exit");
        let mut none = Waits(Vec::new());
        assert!(matches!(
            open_device(&Devices::None, nowhere, nowhere, &mut none),
            Ok(None)
        ));
        assert!(none.0.is_empty());
    }

    #[test]
    fn with_no_card_the_child_gets_the_variable_set_and_empty() {
        let nowhere = std::path::Path::new("/nonexistent/neptron/drm");
        let (held, _) = device::Held::opened_or_none(nowhere, nowhere, &[], device::Device::open)
            .expect("an empty list");
        let script = format!("test \"${{{DRM_FD_ENV}+set}}\" = set && test -z \"${DRM_FD_ENV}\"");
        let mut child = shell(&script, None);
        child.held = Some(held);
        assert_eq!(child.run().expect("run"), Some(0));
    }

    #[test]
    fn a_child_reports_its_exit_code() {
        let mut child = shell(&format!("exit {RELAUNCH_EXIT_CODE}"), None);
        assert_eq!(child.run().expect("run"), Some(RELAUNCH_EXIT_CODE));
        assert_eq!(shell("exit 0", None).run().expect("run"), Some(0));
        assert_eq!(shell("kill -9 $$", None).run().expect("run"), None);
    }

    #[test]
    fn a_child_gets_the_descriptor_under_its_number() {
        let path =
            std::env::temp_dir().join(format!("neptron-launch-child-{}", std::process::id()));
        std::fs::write(&path, b"held").expect("write");
        let file = std::fs::File::open(&path).expect("open");
        device::inheritable(&file).expect("inheritable");
        let script = format!(
            "test \"${DRM_FD_ENV}\" = {fd} && test \"$(cat <&{fd})\" = held",
            fd = file.as_raw_fd()
        );
        let code = shell(&script, Some(file.as_raw_fd())).run().expect("run");
        assert_eq!(
            code,
            Some(0),
            "the child reads the descriptor of the launcher"
        );
        // The file is the test's own; a failed removal leaves a temp file.
        let _ = std::fs::remove_file(&path);
    }
}
