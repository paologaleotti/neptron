//! A `wait` that holds across a relaunch of the frontend.
//!
//! A relaunch (into a game, back to the game list) ends the process of the
//! run and starts a new one. The old run answers its open waits with
//! `unavailable` or closes the connection. Its socket file goes away with
//! it, and the new run binds the socket again only after its boot. A client
//! that sends `session launch` and then `wait` meets one of these. So a
//! `wait` asks again, within its own time, until a run answers it.

use std::io::ErrorKind;
use std::time::{Duration, Instant};

use neptron_backend::Clock;
use neptron_ipc::{ClientError, ErrorCode, Reply, WaitArgs};

/// How long a `wait` pauses before it asks again while the frontend is
/// between two runs, in milliseconds.
pub const RETRY_PAUSE_MS: u64 = 100;

/// Sends the wait `args` through `call` until a run answers it, or until
/// `args.timeout_ms` has passed on `clock`. Each new call asks only for the
/// time that is left, and the last call comes at the deadline. `pause`
/// waits between two calls.
///
/// # Errors
///
/// The error of the last call: the frontend stayed between two runs for
/// the whole time, or a run answered with another error.
pub fn wait_across_runs(
    args: &WaitArgs,
    clock: &dyn Clock,
    pause: &mut dyn FnMut(Duration),
    call: &mut dyn FnMut(WaitArgs) -> Result<Reply, ClientError>,
) -> Result<Reply, ClientError> {
    let deadline_ns = clock
        .now_ns()
        .saturating_add(u64::from(args.timeout_ms).saturating_mul(1_000_000));
    loop {
        let left_ms = deadline_ns.saturating_sub(clock.now_ns()) / 1_000_000;
        let outcome = call(WaitArgs {
            until: args.until.clone(),
            timeout_ms: u32::try_from(left_ms).unwrap_or(u32::MAX),
        });
        let left_ns = deadline_ns.saturating_sub(clock.now_ns());
        if !between_runs(&outcome) || left_ns == 0 {
            return outcome;
        }
        pause(Duration::from_nanos(
            left_ns.min(RETRY_PAUSE_MS * 1_000_000),
        ));
    }
}

/// The time of the process, for the deadline of a wait.
#[derive(Debug, Clone, Copy)]
pub struct ProcessClock {
    start: Instant,
}

impl ProcessClock {
    /// A clock that starts now.
    pub fn new() -> Self {
        Self {
            start: Instant::now(),
        }
    }
}

impl Clock for ProcessClock {
    fn now_ns(&self) -> u64 {
        u64::try_from(self.start.elapsed().as_nanos()).unwrap_or(u64::MAX)
    }
}

/// True when `outcome` says that no run serves the socket now: no socket
/// file, a socket that nobody accepts on, a run that ended before it
/// answered, or a run that answered `unavailable` (it ends, or it is busy).
fn between_runs(outcome: &Result<Reply, ClientError>) -> bool {
    match outcome {
        Err(ClientError::Connect { source, .. }) => matches!(
            source.kind(),
            ErrorKind::NotFound | ErrorKind::ConnectionRefused
        ),
        Err(ClientError::Closed) => true,
        Err(ClientError::Io(e)) => {
            matches!(e.kind(), ErrorKind::ConnectionReset | ErrorKind::BrokenPipe)
        }
        Err(ClientError::Server(body)) => body.code == ErrorCode::Unavailable,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::io;

    use neptron_ipc::{ErrorBody, FrameReached, WaitCondition};
    use neptron_testkit::SimClock;

    use super::*;

    const MS: u64 = 1_000_000;

    fn args(timeout_ms: u32) -> WaitArgs {
        WaitArgs {
            until: WaitCondition::Screen("game_list".into()),
            timeout_ms,
        }
    }

    fn reached() -> Result<Reply, ClientError> {
        Ok(Reply::Wait(FrameReached { frame: 9 }))
    }

    fn no_socket() -> Result<Reply, ClientError> {
        Err(ClientError::Connect {
            target: "/run/neptron/control.sock".into(),
            source: io::Error::from(ErrorKind::NotFound),
        })
    }

    fn run_ended() -> Result<Reply, ClientError> {
        Err(ClientError::Server(ErrorBody::new(
            ErrorCode::Unavailable,
            "the run has ended",
        )))
    }

    /// Runs a wait of `timeout_ms` against the answers `answers`, in order;
    /// each call takes `call_ms` of simulated time. Gives the outcome, the
    /// `timeout_ms` of each call and the time at the end.
    fn run(
        timeout_ms: u32,
        call_ms: u64,
        answers: Vec<Result<Reply, ClientError>>,
    ) -> (Result<Reply, ClientError>, Vec<u32>, u64) {
        let clock = SimClock::new();
        let answers = RefCell::new(answers.into_iter());
        let mut asked = Vec::new();
        let outcome = {
            let mut pause = |d: Duration| {
                clock.advance(u64::try_from(d.as_nanos()).unwrap());
            };
            let mut call = |a: WaitArgs| {
                asked.push(a.timeout_ms);
                clock.advance(call_ms * MS);
                answers
                    .borrow_mut()
                    .next()
                    .expect("an answer for each call")
            };
            wait_across_runs(&args(timeout_ms), &clock, &mut pause, &mut call)
        };
        (outcome, asked, clock.now_ns())
    }

    #[test]
    fn a_wait_asks_again_while_the_frontend_relaunches() {
        let (outcome, asked, _) = run(
            10_000,
            0,
            vec![run_ended(), no_socket(), no_socket(), reached()],
        );
        assert!(matches!(
            outcome,
            Ok(Reply::Wait(FrameReached { frame: 9 }))
        ));
        assert_eq!(asked, [10_000, 9_900, 9_800, 9_700]);
    }

    #[test]
    fn a_closed_connection_a_refused_socket_and_a_reset_count_as_a_relaunch() {
        let refused = Err(ClientError::Connect {
            target: "s".into(),
            source: io::Error::from(ErrorKind::ConnectionRefused),
        });
        let reset = Err(ClientError::Io(io::Error::from(ErrorKind::ConnectionReset)));
        let (outcome, asked, _) = run(
            1_000,
            0,
            vec![Err(ClientError::Closed), refused, reset, reached()],
        );
        assert!(outcome.is_ok());
        assert_eq!(asked.len(), 4);
    }

    #[test]
    fn a_wait_gives_up_with_the_last_error_when_its_time_ends() {
        let (outcome, asked, now) = run(250, 0, (0..4).map(|_| no_socket()).collect());
        assert!(matches!(outcome, Err(ClientError::Connect { .. })));
        assert_eq!(asked, [250, 150, 50, 0]);
        assert_eq!(now, 250 * MS);
        let (outcome, asked, _) = run(0, 0, vec![no_socket()]);
        assert!(matches!(outcome, Err(ClientError::Connect { .. })));
        assert_eq!(asked, [0]);
    }

    #[test]
    fn the_time_of_each_call_counts_against_the_wait() {
        let (outcome, asked, _) = run(1_000, 400, vec![run_ended(), run_ended(), run_ended()]);
        assert!(matches!(outcome, Err(ClientError::Server(_))));
        assert_eq!(asked, [1_000, 500, 0]);
    }

    #[test]
    fn other_errors_end_the_wait_at_once() {
        let timeout = Err(ClientError::Server(ErrorBody::new(
            ErrorCode::Timeout,
            "the condition did not hold in time",
        )));
        let (outcome, asked, _) = run(10_000, 0, vec![timeout]);
        assert!(matches!(outcome, Err(ClientError::Server(b)) if b.code == ErrorCode::Timeout));
        assert_eq!(asked.len(), 1);
        let denied = Err(ClientError::Connect {
            target: "s".into(),
            source: io::Error::from(ErrorKind::PermissionDenied),
        });
        let (outcome, asked, _) = run(10_000, 0, vec![denied, reached()]);
        assert!(outcome.is_err());
        assert_eq!(asked.len(), 1);
        let (_, asked, _) = run(10_000, 0, vec![Err(ClientError::Timeout), reached()]);
        assert_eq!(asked.len(), 1);
    }

    #[test]
    fn the_process_clock_never_goes_back() {
        let clock = ProcessClock::new();
        let first = clock.now_ns();
        assert!(clock.now_ns() >= first);
    }
}
