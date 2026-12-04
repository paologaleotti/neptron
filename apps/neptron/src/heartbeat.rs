//! The heartbeats for the watchdogs of the launcher: the beat of a game
//! (`docs/spec/hw-render.md`, section 13a), and the beat of a display
//! change that waits for a Keep (`docs/spec/display-guard.md`). A core or
//! a frame loop that does not return holds the frame thread, so a thread
//! of its own sends the beats: the frame thread only writes atomics.

use std::ffi::OsStr;
use std::io;
use std::os::unix::net::UnixDatagram;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{RecvTimeoutError, SyncSender, sync_channel};
use std::thread::JoinHandle;
use std::time::Duration;

/// The variable with the path of the heartbeat socket of the launcher. It
/// equals `HEARTBEAT_ENV` of `neptron-launch`.
pub const HEARTBEAT_ENV: &str = "NEPTRON_HEARTBEAT";

/// The variable with which the launcher tells this start that it killed
/// the run before for a hung game. It equals `HUNG_ENV` of
/// `neptron-launch`.
pub const HUNG_ENV: &str = "NEPTRON_HUNG";

/// The value of [`HUNG_ENV`] and of [`PROMPT_HUNG_ENV`] after a kill. It
/// equals `HUNG_ENV_ON` of `neptron-launch`.
pub const HUNG_ENV_ON: &str = "1";

/// The notice of the game list after the launcher killed a hung game.
pub const HUNG_NOTICE: &str = "The game stopped: it did not answer for 15 seconds.";

/// The time between two looks of the heartbeat thread, in nanoseconds. The
/// launcher waits 15 s, so a few lost beats do not count.
pub const HEARTBEAT_PERIOD_NS: u64 = 1_000_000_000;

/// The datagram of a game whose frames advance. It equals `BEAT` of
/// `neptron-launch`.
pub const BEAT: u8 = b'B';

/// The datagram of a run with no game. It equals `DISARM` of
/// `neptron-launch`.
pub const DISARM: u8 = b'D';

/// The first byte of the datagram of a display change that waits for a
/// Keep while the frames of the loop advance. The next 8 bytes are the
/// time left until its deadline, in nanoseconds, little endian. It equals
/// `PROMPT` of `neptron-launch`.
pub const PROMPT: u8 = b'P';

/// The datagram of a run with no display change that waits. It equals
/// `NO_PROMPT` of `neptron-launch`.
pub const NO_PROMPT: u8 = b'N';

/// The variable with which the launcher tells this start that it killed
/// the run before, which hung with a display change that waited for a
/// Keep. It equals `PROMPT_HUNG_ENV` of `neptron-launch`.
pub const PROMPT_HUNG_ENV: &str = "NEPTRON_PROMPT_HUNG";

/// The notice of the game list after the launcher killed a run that hung
/// with the keep dialog open.
pub const PROMPT_HUNG_NOTICE: &str = "Display change undone: NEPTRON did not answer.";

/// The value of the prompt atomic with no display change that waits.
const NO_PROMPT_LEFT: u64 = u64::MAX;

/// What the frame thread tells the heartbeat thread: whether a game runs,
/// and how many of its frames ended. Clones share one state. Each call is
/// one atomic store or add, so the frame thread does no I/O and takes no
/// lock for it.
#[derive(Debug, Clone, Default)]
pub struct Pulse {
    state: Arc<PulseState>,
}

#[derive(Debug)]
struct PulseState {
    in_game: AtomicBool,
    frames: AtomicU64,
    /// The time left of the display change that waits, in nanoseconds;
    /// [`NO_PROMPT_LEFT`] with none.
    prompt_left_ns: AtomicU64,
    /// The frames of the loop, in the game list and in a game.
    loops: AtomicU64,
}

impl Default for PulseState {
    fn default() -> Self {
        Self {
            in_game: AtomicBool::new(false),
            frames: AtomicU64::new(0),
            prompt_left_ns: AtomicU64::new(NO_PROMPT_LEFT),
            loops: AtomicU64::new(0),
        }
    }
}

/// The heartbeat thread and its stop. Dropping it stops and joins the
/// thread.
#[derive(Debug)]
pub struct Heartbeat {
    stop: Option<SyncSender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Pulse {
    /// A game starts: the watchdog of the launcher watches it from the
    /// next look.
    pub fn enter_game(&self) {
        self.state.in_game.store(true, Ordering::Release);
    }

    /// The game ends: the watchdog stops watching. Call it before the last
    /// save RAM flush, which can take longer than a frame.
    pub fn leave_game(&self) {
        self.state.in_game.store(false, Ordering::Release);
    }

    /// True between [`Pulse::enter_game`] and [`Pulse::leave_game`]: the
    /// watchdog of the launcher watches.
    pub fn in_game(&self) -> bool {
        self.state.in_game.load(Ordering::Acquire)
    }

    /// A frame of the game ended.
    pub fn frame(&self) {
        self.state.frames.fetch_add(1, Ordering::Relaxed);
    }

    /// The display change that waits for a Keep has `prompt_left_ns` left
    /// until its deadline, or no change waits (`None`). Call it when a
    /// change opens, before the engine sets its mode: the commit or the
    /// first flip of that mode can block the frame thread, and the
    /// launcher must know the deadline before it.
    pub fn prompt(&self, prompt_left_ns: Option<u64>) {
        let left = prompt_left_ns.map_or(NO_PROMPT_LEFT, |ns| ns.min(NO_PROMPT_LEFT - 1));
        self.state.prompt_left_ns.store(left, Ordering::Release);
    }

    /// The user kept the display change. It disarms the launcher at the
    /// next look, also when the loop hangs before its end: the kept mode is
    /// on the wire and good, and a Keep sets no new mode. So it counts as
    /// a loop that moved.
    pub fn kept(&self) {
        self.prompt(None);
        self.state.loops.fetch_add(1, Ordering::Release);
    }

    /// A frame of the loop ended, with `prompt_left_ns` as for
    /// [`Pulse::prompt`].
    pub fn loop_end(&self, prompt_left_ns: Option<u64>) {
        self.prompt(prompt_left_ns);
        self.state.loops.fetch_add(1, Ordering::Release);
    }

    /// The time left of the display change that waits, as the frame
    /// thread stored it last; `None` with none.
    pub fn prompt_left_ns(&self) -> Option<u64> {
        self.read_prompt().0
    }

    fn read_prompt(&self) -> (Option<u64>, u64) {
        let loops = self.state.loops.load(Ordering::Acquire);
        let left = self.state.prompt_left_ns.load(Ordering::Acquire);
        ((left != NO_PROMPT_LEFT).then_some(left), loops)
    }

    fn read(&self) -> (bool, u64) {
        (
            self.state.in_game.load(Ordering::Acquire),
            self.state.frames.load(Ordering::Relaxed),
        )
    }
}

/// The datagram of one look, from what the frame thread says now and
/// `seen`, the frame count of the last beat in this game: a beat at the
/// first look in a game and when the count moved, nothing when it did
/// not, and a disarm out of a game.
fn look((in_game, frames): (bool, u64), seen: &mut Option<u64>) -> Option<u8> {
    if !in_game {
        *seen = None;
        return Some(DISARM);
    }
    if *seen == Some(frames) {
        return None;
    }
    *seen = Some(frames);
    Some(BEAT)
}

/// The datagram of one look for the display change, from what the frame
/// thread says now and `seen`, the loop count of the last prompt datagram
/// and whether it was a beat:
///
/// - a change waits: a beat with the time left when the loop moved, or
///   when the last datagram was no beat (the change opened in a loop that
///   has not ended yet); else nothing;
/// - no change waits: [`NO_PROMPT`] when the loop moved, else nothing. A
///   loop that stopped after it stored no change can still hang on the
///   modeset that a revert asked for, so only a loop that moves, or a
///   Keep ([`Pulse::kept`]), disarms the launcher.
fn look_prompt(
    (left_ns, loops): (Option<u64>, u64),
    seen: &mut Option<(u64, bool)>,
) -> Option<Vec<u8>> {
    let moved = seen.is_none_or(|(at, _)| at != loops);
    let was_beat = seen.is_some_and(|(_, beat)| beat);
    match left_ns {
        Some(left_ns) if moved || !was_beat => {
            *seen = Some((loops, true));
            let mut datagram = Vec::with_capacity(9);
            datagram.push(PROMPT);
            datagram.extend_from_slice(&left_ns.to_le_bytes());
            Some(datagram)
        }
        None if moved => {
            *seen = Some((loops, false));
            Some(vec![NO_PROMPT])
        }
        Some(_) | None => None,
    }
}

impl Heartbeat {
    /// Starts the thread that sends the beats of `pulse` to the launcher's
    /// socket in [`HEARTBEAT_ENV`], one look every [`HEARTBEAT_PERIOD_NS`].
    /// `None` with no variable: a run with no launcher has no watchdog.
    ///
    /// # Errors
    ///
    /// The socket or the thread could not be made.
    pub fn from_env(pulse: Pulse) -> Option<io::Result<Self>> {
        let path = std::env::var_os(HEARTBEAT_ENV)?;
        Some(Self::start(
            PathBuf::from(path),
            pulse,
            Duration::from_nanos(HEARTBEAT_PERIOD_NS),
        ))
    }

    /// Starts the thread that sends the beats of `pulse` to `path`, one
    /// look every `period`.
    ///
    /// # Errors
    ///
    /// The socket or the thread could not be made.
    pub fn start(path: PathBuf, pulse: Pulse, period: Duration) -> io::Result<Self> {
        let socket = UnixDatagram::unbound()?;
        socket.set_nonblocking(true)?;
        let (stop, stopped) = sync_channel::<()>(1);
        let thread = std::thread::Builder::new()
            .name("heartbeat".to_owned())
            .spawn(move || {
                let mut seen = None;
                let mut seen_loops = None;
                while let Err(RecvTimeoutError::Timeout) = stopped.recv_timeout(period) {
                    if let Some(byte) = look(pulse.read(), &mut seen) {
                        // A beat that does not go (a full socket, no
                        // launcher) is one of many: the launcher waits 15
                        // looks.
                        let _ = socket.send_to(&[byte], &path);
                    }
                    if let Some(datagram) = look_prompt(pulse.read_prompt(), &mut seen_loops) {
                        // As above: the launcher waits for the deadline and
                        // a grace of several looks.
                        let _ = socket.send_to(&datagram, &path);
                    }
                }
            })?;
        Ok(Self {
            stop: Some(stop),
            thread: Some(thread),
        })
    }
}

impl Drop for Heartbeat {
    fn drop(&mut self) {
        // The thread ends at the closed channel within one period.
        drop(self.stop.take());
        if let Some(thread) = self.thread.take() {
            // The thread only sends datagrams; a panic there has nothing
            // left to report at the end of the run.
            let _ = thread.join();
        }
    }
}

/// The Warning notice for `value`, the value of [`HUNG_ENV`]. `None` with
/// no value or another one.
pub fn hung_notice(value: Option<&OsStr>) -> Option<&'static str> {
    value.filter(|v| *v == HUNG_ENV_ON).map(|_| HUNG_NOTICE)
}

/// True for `value`, the value of [`PROMPT_HUNG_ENV`], when the launcher
/// killed the run before with a display change that waited.
pub fn prompt_hung(value: Option<&OsStr>) -> bool {
    value.is_some_and(|v| v == HUNG_ENV_ON)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_beats_when_its_frames_advance_and_only_then() {
        let mut seen = None;
        assert_eq!(
            look((true, 0), &mut seen),
            Some(BEAT),
            "the first look arms"
        );
        assert_eq!(
            look((true, 0), &mut seen),
            None,
            "a hung game sends nothing"
        );
        assert_eq!(look((true, 5), &mut seen), Some(BEAT));
        assert_eq!(look((true, 5), &mut seen), None);
        assert_eq!(look((false, 5), &mut seen), Some(DISARM));
        assert_eq!(
            look((false, 5), &mut seen),
            Some(DISARM),
            "again at each look"
        );
        assert_eq!(
            look((true, 5), &mut seen),
            Some(BEAT),
            "a new game arms again"
        );
    }

    fn beat(left: u64) -> Vec<u8> {
        let mut d = vec![PROMPT];
        d.extend_from_slice(&left.to_le_bytes());
        d
    }

    #[test]
    fn a_prompt_beats_while_its_frames_advance() {
        let mut seen = None;
        assert_eq!(
            look_prompt((None, 0), &mut seen),
            Some(vec![NO_PROMPT]),
            "no change waits"
        );
        assert_eq!(
            look_prompt((None, 0), &mut seen),
            None,
            "a loop that does not run disarms nothing"
        );
        assert_eq!(
            look_prompt((Some(15_000), 3), &mut seen),
            Some(beat(15_000))
        );
        assert_eq!(
            look_prompt((Some(15_000), 3), &mut seen),
            None,
            "a loop that does not run sends nothing"
        );
        assert_eq!(look_prompt((Some(9_000), 70), &mut seen), Some(beat(9_000)));
        assert_eq!(look_prompt((None, 71), &mut seen), Some(vec![NO_PROMPT]));
        assert_eq!(
            look_prompt((Some(4_000), 72), &mut seen),
            Some(beat(4_000)),
            "a new change beats at once"
        );
    }

    /// The boot prompt opens before the first frame, and a change of the
    /// menu opens inside a loop. The pulse shows it before the engine sets
    /// its mode, so a loop that hangs in that modeset is still watched.
    #[test]
    fn a_change_shows_before_the_first_present_of_its_mode() {
        let pulse = Pulse::default();
        let mut seen = None;
        pulse.prompt(Some(15_000));
        assert_eq!(
            look_prompt(pulse.read_prompt(), &mut seen),
            Some(beat(15_000)),
            "the boot prompt, before any loop ended"
        );
        assert_eq!(look_prompt(pulse.read_prompt(), &mut seen), None);

        let pulse = Pulse::default();
        let mut seen = None;
        pulse.loop_end(None);
        assert_eq!(
            look_prompt(pulse.read_prompt(), &mut seen),
            Some(vec![NO_PROMPT])
        );
        pulse.prompt(Some(15_000));
        assert_eq!(
            look_prompt(pulse.read_prompt(), &mut seen),
            Some(beat(15_000)),
            "a change in a loop that has not ended"
        );
        assert_eq!(
            look_prompt(pulse.read_prompt(), &mut seen),
            None,
            "the loop hangs: no beat, and no disarm"
        );
    }

    /// A Keep disarms the launcher at once: the kept mode is on the wire
    /// and good, and a loop that hangs after it hangs on no change.
    #[test]
    fn a_keep_disarms_with_no_loop_end() {
        let pulse = Pulse::default();
        let mut seen = None;
        pulse.prompt(Some(15_000));
        assert_eq!(
            look_prompt(pulse.read_prompt(), &mut seen),
            Some(beat(15_000))
        );
        pulse.kept();
        assert_eq!(
            look_prompt(pulse.read_prompt(), &mut seen),
            Some(vec![NO_PROMPT]),
            "no loop ended after the Keep"
        );
        assert_eq!(look_prompt(pulse.read_prompt(), &mut seen), None, "once");
    }

    #[test]
    fn the_loop_writes_the_time_left_of_the_prompt() {
        let pulse = Pulse::default();
        assert_eq!(pulse.read_prompt(), (None, 0));
        pulse.loop_end(Some(12_345));
        assert_eq!(pulse.read_prompt(), (Some(12_345), 1));
        pulse.loop_end(None);
        assert_eq!(pulse.read_prompt(), (None, 2));
        pulse.loop_end(Some(u64::MAX));
        assert_eq!(
            pulse.read_prompt(),
            (Some(u64::MAX - 1), 3),
            "a time left never reads as no prompt"
        );
    }

    #[test]
    fn the_prompt_hang_comes_only_with_the_value_of_the_launcher() {
        assert!(prompt_hung(Some(OsStr::new("1"))));
        assert!(!prompt_hung(Some(OsStr::new("0"))));
        assert!(!prompt_hung(None));
    }

    #[test]
    fn the_notice_comes_only_with_the_value_of_the_launcher() {
        assert_eq!(hung_notice(Some(OsStr::new("1"))), Some(HUNG_NOTICE));
        assert_eq!(hung_notice(Some(OsStr::new("0"))), None);
        assert_eq!(hung_notice(None), None);
    }

    #[test]
    fn the_thread_sends_the_beats_of_the_frames_and_stops_on_drop() {
        let path = std::env::temp_dir().join(format!("neptron-heartbeat-{}", std::process::id()));
        // A leftover of an earlier run with the same process id; absence is fine.
        let _ = std::fs::remove_file(&path);
        let launcher = UnixDatagram::bind(&path).expect("bind");
        launcher
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("a timeout");
        let pulse = Pulse::default();
        let heartbeat =
            Heartbeat::start(path.clone(), pulse.clone(), Duration::from_millis(5)).expect("start");
        let mut byte = [0_u8; 1];
        launcher.recv(&mut byte).expect("a datagram");
        assert_eq!(byte[0], DISARM, "no game yet");
        pulse.enter_game();
        loop {
            launcher.recv(&mut byte).expect("a datagram");
            if byte[0] == BEAT {
                break;
            }
        }
        pulse.frame();
        loop {
            launcher.recv(&mut byte).expect("a datagram");
            if byte[0] == BEAT {
                break;
            }
        }
        drop(heartbeat);
        // The test's own socket; a failed removal leaves a temp file.
        let _ = std::fs::remove_file(&path);
    }
}
