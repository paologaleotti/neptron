use std::fmt;

use neptron_kms::{ProbeError, ProbedStatus};
use neptron_platform::Platform;

/// The longest time that the blind recovery waits on the channel for the
/// probe and the read of the display watch, in nanoseconds of real time.
/// It is also the age, in real time, after which the thread drops a
/// request of the recovery with no probe: the frame thread has given up
/// on it.
///
/// The frame thread waits only in the recovery, when the picture counts
/// as lost already. This bound is for the wait on the channel only. When
/// the probe still runs at the end of the wait, the kernel holds its
/// locks (`mode_config.mutex`, the connection lock) until the probe
/// ends, so the fallback read of the `edid` file and the modeset of the
/// recovery can wait in the kernel for the rest of that probe: tens of
/// milliseconds for a normal monitor, seconds for a DDC bus that hangs.
/// The watchdog of a game waits 15 s.
pub const RECOVERY_PROBE_WAIT_NS: u64 = 1_000_000_000;

/// The answer of the watch to the blind recovery.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryRead {
    /// The time of the request, which names it: an answer to an older
    /// request is not taken.
    pub asked_ns: u64,
    /// The read of the connectors after the probe, `None` when it failed.
    pub platform: Option<Platform>,
    /// The result of the probe, `None` when the watch has no probe.
    pub probe: Option<Result<ProbedStatus, ProbeError>>,
}

/// What the blind recovery reads the display from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecoveryView {
    /// The read of the watch, after its probe when it has one.
    Watch {
        /// What the read found.
        platform: Platform,
        /// The result of the probe, `None` when the watch has no probe.
        probe: Option<Result<ProbedStatus, ProbeError>>,
    },
    /// The frame thread reads sysfs itself, as with no watch.
    ReadHere(Fallback),
}

/// Why the blind recovery reads sysfs itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fallback {
    /// The run has no watch thread.
    NoWatch,
    /// An earlier request of the recovery waits still: the thread is in a
    /// probe that does not end.
    Busy,
    /// The thread has ended.
    Ended,
    /// No answer came in [`RECOVERY_PROBE_WAIT_NS`] of real time.
    NoAnswer,
    /// The read of the thread after its probe failed.
    ReadFailed {
        /// The result of the probe, `None` when the watch has no probe.
        probe: Option<Result<ProbedStatus, ProbeError>>,
    },
}

impl fmt::Display for Fallback {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoWatch => f.write_str("the run has no display watch"),
            Self::Busy => f.write_str("the display watch is in a probe that does not end"),
            Self::Ended => f.write_str("the display watch has ended"),
            Self::NoAnswer => write!(
                f,
                "the display watch gave no answer in {} ms",
                RECOVERY_PROBE_WAIT_NS / 1_000_000
            ),
            Self::ReadFailed { .. } => f.write_str("the display watch could not read sysfs"),
        }
    }
}

/// A request of the blind recovery to the watch, sent at `asked_ns`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecoveryAsk {
    asked_ns: u64,
}

impl RecoveryAsk {
    /// A request sent at `asked_ns` of the clock of the frame loop.
    pub fn new(asked_ns: u64) -> Self {
        Self { asked_ns }
    }

    /// The time of the request, which names it.
    pub fn asked_ns(&self) -> u64 {
        self.asked_ns
    }

    /// True when `answer` answers this request.
    pub fn answered_by(&self, answer: &RecoveryRead) -> bool {
        answer.asked_ns == self.asked_ns
    }

    /// Takes `answer`, the answer of the watch to this request when one
    /// came in [`RECOVERY_PROBE_WAIT_NS`] of real time. An answer with a
    /// read gives that read, also after a probe that failed: the read is
    /// then the view of the last probe, as the frame thread would read it.
    pub fn take(&self, answer: Option<RecoveryRead>) -> RecoveryView {
        let Some(answer) = answer.filter(|a| self.answered_by(a)) else {
            return RecoveryView::ReadHere(Fallback::NoAnswer);
        };
        match answer.platform {
            Some(platform) => RecoveryView::Watch {
                platform,
                probe: answer.probe,
            },
            None => RecoveryView::ReadHere(Fallback::ReadFailed {
                probe: answer.probe,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use neptron_platform::{Connector, ConnectorStatus};

    use super::*;

    const ASKED_NS: u64 = 40_000_000_000;

    fn vga() -> Platform {
        Platform {
            gpus: Vec::new(),
            connectors: vec![Connector {
                card: "card0".to_owned(),
                name: "VGA-1".to_owned(),
                kind: "VGA".to_owned(),
                status: ConnectorStatus::Connected,
                edid: Some(vec![2; 128]),
            }],
        }
    }

    fn answer(probe: Option<Result<ProbedStatus, ProbeError>>) -> RecoveryRead {
        RecoveryRead {
            asked_ns: ASKED_NS,
            platform: Some(vga()),
            probe,
        }
    }

    #[test]
    fn an_answer_in_time_gives_the_read_after_the_probe() {
        let ask = RecoveryAsk::new(ASKED_NS);
        assert_eq!(
            ask.take(Some(answer(Some(Ok(ProbedStatus::Connected))))),
            RecoveryView::Watch {
                platform: vga(),
                probe: Some(Ok(ProbedStatus::Connected)),
            }
        );
    }

    #[test]
    fn no_answer_reads_here() {
        let ask = RecoveryAsk::new(ASKED_NS);
        assert_eq!(ask.take(None), RecoveryView::ReadHere(Fallback::NoAnswer));
    }

    #[test]
    fn the_answer_to_an_older_request_is_not_taken() {
        let ask = RecoveryAsk::new(ASKED_NS + 1);
        assert_eq!(
            ask.take(Some(answer(None))),
            RecoveryView::ReadHere(Fallback::NoAnswer)
        );
    }

    /// A probe that failed leaves the view of the last probe, which the
    /// read of the watch holds: it counts, with the error for the log.
    #[test]
    fn a_probe_error_gives_the_read_with_the_error() {
        let failed = ProbeError::Failed {
            connector: "VGA-1".to_owned(),
            reason: "Interrupted system call (os error 4)".to_owned(),
        };
        let ask = RecoveryAsk::new(ASKED_NS);
        assert_eq!(
            ask.take(Some(answer(Some(Err(failed.clone()))))),
            RecoveryView::Watch {
                platform: vga(),
                probe: Some(Err(failed)),
            }
        );
    }

    #[test]
    fn a_failed_read_of_the_watch_reads_here() {
        let ask = RecoveryAsk::new(ASKED_NS);
        let failed_read = RecoveryRead {
            platform: None,
            ..answer(Some(Ok(ProbedStatus::Connected)))
        };
        assert_eq!(
            ask.take(Some(failed_read)),
            RecoveryView::ReadHere(Fallback::ReadFailed {
                probe: Some(Ok(ProbedStatus::Connected))
            })
        );
    }
}
