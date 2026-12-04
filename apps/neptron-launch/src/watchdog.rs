//! The watchdogs of a hung frontend. A core or a frame loop that does not
//! return holds the main thread of the frontend, and only the launcher can
//! end it.
//!
//! - A hung game (`docs/spec/hw-render.md`, section 13a): the frontend
//!   sends a heartbeat datagram while the frames of a game advance; the
//!   launcher kills a frontend whose game sent none for [`HANG_WAIT_NS`].
//! - A hung display change (`docs/spec/display-guard.md`): while a change
//!   waits for a Keep, the frontend sends the time left until its
//!   deadline; the launcher kills a frontend that sent no new time when
//!   that deadline and [`PROMPT_GRACE_NS`] have passed. The next start
//!   continues on the old picture.

use std::io;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixDatagram;
use std::path::{Path, PathBuf};

/// The variable that gives the frontend the path of the heartbeat socket.
/// The frontend has the same name in `neptron::heartbeat::HEARTBEAT_ENV`.
pub const HEARTBEAT_ENV: &str = "NEPTRON_HEARTBEAT";

/// The variable that tells the start after a kill of the watchdog that the
/// game of the run before hung. The frontend has the same name in
/// `neptron::heartbeat::HUNG_ENV`.
pub const HUNG_ENV: &str = "NEPTRON_HUNG";

/// The value of [`HUNG_ENV`] and of [`PROMPT_HUNG_ENV`] after a kill. The
/// frontend has the same value in `neptron::heartbeat::HUNG_ENV_ON`.
pub const HUNG_ENV_ON: &str = "1";

/// How long a game may send no heartbeat before the launcher kills the
/// frontend, in nanoseconds: 15 s, room for a 3D core that compiles its
/// shaders in its first frames.
pub const HANG_WAIT_NS: u64 = 15_000_000_000;

/// The mode of the socket file: read and write for its owner only.
pub const SOCKET_MODE: u32 = 0o600;

/// The datagram of a game whose frames advance. It arms the watchdog.
pub const BEAT: u8 = b'B';

/// The datagram of a frontend with no game. It disarms the watchdog.
pub const DISARM: u8 = b'D';

/// The first byte of the datagram of a display change that waits for a
/// Keep. The next 8 bytes are the time left until its deadline, in
/// nanoseconds, little endian. The frontend has the same byte in
/// `neptron::heartbeat::PROMPT`.
pub const PROMPT: u8 = b'P';

/// The datagram of a frontend with no display change that waits. It
/// disarms the prompt watch. The frontend has the same byte in
/// `neptron::heartbeat::NO_PROMPT`.
pub const NO_PROMPT: u8 = b'N';

/// The variable that tells the start after a kill of the prompt watch that
/// the run before hung with a display change that waited. The frontend
/// has the same name in `neptron::heartbeat::PROMPT_HUNG_ENV`.
pub const PROMPT_HUNG_ENV: &str = "NEPTRON_PROMPT_HUNG";

/// The time after the deadline of a display change before the launcher
/// kills a frontend that sent no new time, in nanoseconds. A frontend that
/// runs reverts the change at its deadline and says so within one look,
/// but one long frame (a slow state load, a reset of the GL context) can
/// hold the loop for seconds near the deadline. With the confirm window
/// of 15 s, one unkept change lives at most 25 s. A chain of changes ends
/// at most 30 s after its first change, so its last unkept mode lives at
/// most 40 s.
pub const PROMPT_GRACE_NS: u64 = 10_000_000_000;

/// The prompt watch of one run of the frontend: disarmed until the first
/// [`PROMPT`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptWatch {
    grace_ns: u64,
    limit_ns: Option<u64>,
    fired: bool,
}

impl PromptWatch {
    /// A disarmed watch that fires `grace_ns` after the deadline of the
    /// last prompt beat.
    pub fn new(grace_ns: u64) -> Self {
        Self {
            grace_ns,
            limit_ns: None,
            fired: false,
        }
    }

    /// Takes one datagram that came at `now_ns`. A [`PROMPT`] sets the
    /// limit from its time left, also a later or an earlier one than
    /// before: the deadline moves once, at the first settled frame of the
    /// change. A [`NO_PROMPT`] disarms the watch. Any other datagram, and a
    /// [`PROMPT`] with fewer than 8 bytes of time, changes nothing.
    pub fn take(&mut self, datagram: &[u8], now_ns: u64) {
        match datagram {
            [PROMPT, left @ ..] => {
                let Some(left) = left.get(..8).and_then(|b| <[u8; 8]>::try_from(b).ok()) else {
                    return;
                };
                let left_ns = u64::from_le_bytes(left);
                self.limit_ns = Some(now_ns.saturating_add(left_ns).saturating_add(self.grace_ns));
            }
            [NO_PROMPT, ..] => self.limit_ns = None,
            _ => {}
        }
    }

    /// True once, at the first look at `now_ns` when the watch is armed and
    /// its limit has passed.
    pub fn expired(&mut self, now_ns: u64) -> bool {
        let due = self.limit_ns.is_some_and(|limit| now_ns >= limit);
        if due && !self.fired {
            self.fired = true;
            return true;
        }
        false
    }
}

/// The watchdog of one run of the frontend: disarmed until the first
/// [`BEAT`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Watchdog {
    wait_ns: u64,
    last_beat_ns: Option<u64>,
    fired: bool,
}

impl Watchdog {
    /// A disarmed watchdog that fires `wait_ns` after the last beat.
    pub fn new(wait_ns: u64) -> Self {
        Self {
            wait_ns,
            last_beat_ns: None,
            fired: false,
        }
    }

    /// Takes one datagram byte that came at `now_ns`. Another byte changes
    /// nothing.
    pub fn take(&mut self, byte: u8, now_ns: u64) {
        match byte {
            BEAT => self.last_beat_ns = Some(now_ns),
            DISARM => self.last_beat_ns = None,
            _ => {}
        }
    }

    /// True once, at the first look at `now_ns` when the watchdog is armed
    /// and no beat came for the wait.
    pub fn expired(&mut self, now_ns: u64) -> bool {
        let due = self
            .last_beat_ns
            .is_some_and(|beat| now_ns.saturating_sub(beat) >= self.wait_ns);
        if due && !self.fired {
            self.fired = true;
            return true;
        }
        false
    }
}

/// The socket where the heartbeats of every run arrive. The launcher binds
/// it once; its file goes when the launcher drops it.
#[derive(Debug)]
pub struct HeartbeatSocket {
    socket: UnixDatagram,
    path: PathBuf,
}

/// The path of the heartbeat socket of the launcher with process id `pid`
/// in `dir`.
pub fn socket_path(dir: &Path, pid: u32) -> PathBuf {
    dir.join(format!("neptron-launch-{pid}.heartbeat"))
}

impl HeartbeatSocket {
    /// Binds a non-blocking datagram socket at `path`, with mode 0600, so
    /// only the user of the launcher (and of the frontend it starts) can
    /// send to it. A file left at the path by an earlier launcher with the
    /// same process id goes first.
    ///
    /// # Errors
    ///
    /// The error of the bind or of the mode change.
    pub fn bind(path: PathBuf) -> io::Result<Self> {
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let socket = UnixDatagram::bind(&path)?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(SOCKET_MODE))?;
        socket.set_nonblocking(true)?;
        Ok(Self { socket, path })
    }

    /// The path that the frontend sends to.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Gives each datagram that arrived to `take`, until none is left. An
    /// empty datagram is skipped, and a datagram longer than 16 bytes is
    /// cut to 16.
    pub fn drain(&self, mut take: impl FnMut(&[u8])) {
        let mut buffer = [0_u8; 16];
        while let Ok(len) = self.socket.recv(&mut buffer) {
            if let Some(datagram) = buffer.get(..len).filter(|d| !d.is_empty()) {
                take(datagram);
            }
        }
    }
}

impl Drop for HeartbeatSocket {
    fn drop(&mut self) {
        // A file that cannot be removed is replaced by the next bind of a
        // launcher with the same process id.
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u64 = 1_000_000_000;

    #[test]
    fn a_watchdog_with_no_beat_never_fires() {
        let mut dog = Watchdog::new(HANG_WAIT_NS);
        assert!(!dog.expired(0));
        assert!(!dog.expired(3_600 * S));
    }

    #[test]
    fn a_beat_arms_it_and_fires_it_once_after_the_wait() {
        let mut dog = Watchdog::new(HANG_WAIT_NS);
        dog.take(BEAT, 10 * S);
        assert!(!dog.expired(24 * S));
        dog.take(BEAT, 20 * S);
        assert!(!dog.expired(34 * S), "the wait counts from the last beat");
        assert!(dog.expired(35 * S));
        assert!(!dog.expired(36 * S), "once");
    }

    #[test]
    fn the_end_of_a_game_disarms_it() {
        let mut dog = Watchdog::new(HANG_WAIT_NS);
        dog.take(BEAT, 0);
        dog.take(DISARM, S);
        assert!(!dog.expired(60 * S));
        dog.take(b'x', 61 * S);
        assert!(!dog.expired(120 * S), "an unknown byte does not arm it");
    }

    fn prompt(left_ns: u64) -> Vec<u8> {
        let mut datagram = vec![PROMPT];
        datagram.extend_from_slice(&left_ns.to_le_bytes());
        datagram
    }

    #[test]
    fn the_prompt_watch_fires_after_the_deadline_and_the_grace() {
        let mut watch = PromptWatch::new(PROMPT_GRACE_NS);
        assert!(!watch.expired(3_600 * S), "disarmed until a prompt beat");
        watch.take(&prompt(15 * S), 10 * S);
        assert!(!watch.expired(34 * S));
        watch.take(&prompt(14 * S), 11 * S);
        assert!(!watch.expired(34 * S), "the same deadline");
        assert!(watch.expired(35 * S), "deadline 25 s, grace 10 s");
        assert!(!watch.expired(36 * S), "once");
    }

    /// A frame of 9 s that starts 1 s before the deadline (a slow state
    /// load) sends nothing until it ends, then the revert disarms.
    #[test]
    fn a_long_frame_at_the_deadline_is_not_killed() {
        let mut watch = PromptWatch::new(PROMPT_GRACE_NS);
        watch.take(&prompt(S), 0);
        assert!(!watch.expired(9 * S));
        assert!(!watch.expired(10 * S + S / 2));
        watch.take(&[NO_PROMPT], 10 * S + S / 2);
        assert!(!watch.expired(3_600 * S));
    }

    #[test]
    fn the_grace_is_ten_seconds() {
        assert_eq!(PROMPT_GRACE_NS, 10 * S);
    }

    #[test]
    fn a_moved_deadline_moves_the_limit_and_no_prompt_disarms() {
        let mut watch = PromptWatch::new(PROMPT_GRACE_NS);
        watch.take(&prompt(15 * S), 0);
        // The first settled frame at 2 s: the deadline is now 17 s.
        watch.take(&prompt(15 * S), 2 * S);
        assert!(!watch.expired(26 * S));
        assert!(watch.expired(27 * S));
        let mut watch = PromptWatch::new(PROMPT_GRACE_NS);
        watch.take(&prompt(S), 0);
        watch.take(&[NO_PROMPT], S);
        assert!(!watch.expired(60 * S), "the change ended");
        watch.take(&[PROMPT, 1, 2], 61 * S);
        watch.take(&[BEAT], 61 * S);
        assert!(
            !watch.expired(120 * S),
            "a short or other datagram does not arm it"
        );
    }

    #[test]
    fn the_limit_is_fifteen_seconds() {
        assert_eq!(HANG_WAIT_NS, 15 * S);
    }

    #[test]
    fn a_socket_takes_the_bytes_that_a_frontend_sends_and_removes_its_file() {
        let dir = std::env::temp_dir();
        let path = socket_path(&dir, std::process::id());
        let socket = HeartbeatSocket::bind(path.clone()).expect("bind");
        let mode = std::fs::metadata(&path)
            .expect("the socket file")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, SOCKET_MODE, "only the owner sends: {mode:o}");
        let sender = UnixDatagram::unbound().expect("a sender");
        sender.send_to(&[BEAT], &path).expect("send");
        sender.send_to(&[DISARM, BEAT], &path).expect("send");
        let mut got = Vec::new();
        socket.drain(|d| got.push(d[0]));
        assert_eq!(got, [BEAT, DISARM]);
        socket.drain(|d| got.push(d[0]));
        assert_eq!(got.len(), 2, "nothing more");
        let again = HeartbeatSocket::bind(path.clone());
        drop(again.expect("a second bind replaces a file left behind"));
        drop(socket);
        assert!(!path.exists());
    }
}
