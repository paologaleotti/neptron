use neptron_platform::ConnectorStatus;

/// How long the status of the driven connector must hold, after its last
/// change, before the watch probes it, in nanoseconds of the clock of the
/// frame loop. A plug gives several hot plug interrupts while the pins
/// make contact, and the probe reads the EDID once, after them. At one
/// read per [`super::DISPLAY_WATCH_PERIOD_NS`], this is the next read
/// that agrees.
pub const PROBE_SETTLE_NS: u64 = 1_000_000_000;

/// The longest time from the first change of a burst to its probe, in
/// nanoseconds. A connector whose status keeps changing (a loose cable)
/// gets a probe at this time anyway, so its EDID is never older.
pub const PROBE_BURST_LIMIT_NS: u64 = 5_000_000_000;

/// The most probes again, in retries, after a probe that leaves the
/// driven connector `connected` with no EDID, one per
/// [`PROBE_SETTLE_NS`]. The DDC lines of a plug make contact after the
/// pins of the status, so the first probe can find the monitor and fail
/// its EDID. The probe at a disconnect cleared the EDID, so with no new
/// probe the `edid` file stays empty, and a CRT with an EDID would get the
/// safe default of a display with none. The retries end before the read
/// that makes a monitor with no EDID count (`AGREEING_READS_NO_EDID`).
pub const PROBE_EDID_RETRIES: u8 = 2;

/// The decision when the watch probes the driven connector: once after
/// its status changes and then holds for [`PROBE_SETTLE_NS`], or when a
/// burst of changes lasts [`PROBE_BURST_LIMIT_NS`]. A probe that leaves
/// the connector `connected` with no EDID gets up to
/// [`PROBE_EDID_RETRIES`] more, one per [`PROBE_SETTLE_NS`], while the
/// status holds. So one change of the status gives at most
/// `1 + PROBE_EDID_RETRIES` probes, and no probe runs while the status
/// holds after them.
///
/// The kernel updates the `status` file at a hot plug interrupt or at its
/// own poll, but the `edid` file only at a probe. So a change of the
/// status is the sign that the EDID can be old. The open of the display
/// probed every connector, so the first read needs no probe.
#[derive(Debug, Clone, Default)]
pub struct ProbeRule {
    /// The status of the driven connector at the last read: `None` before
    /// the first read, `Some(None)` when the read had no such connector.
    last: Option<Option<ConnectorStatus>>,
    burst: Option<Burst>,
    retries: Option<Retries>,
}

/// The probes again for a missing EDID.
#[derive(Debug, Clone, Copy)]
struct Retries {
    /// The time of the last probe, in nanoseconds.
    last_ns: u64,
    /// The retries left.
    left: u8,
}

/// The changes of the status since the last probe.
#[derive(Debug, Clone, Copy)]
struct Burst {
    first_ns: u64,
    last_ns: u64,
}

impl ProbeRule {
    /// Takes the status of the driven connector that a read at `now_ns`
    /// found, `None` when the read had no such connector, and tells
    /// whether to probe now. A missing connector has nothing to probe and
    /// ends the burst.
    pub fn take(&mut self, now_ns: u64, status: Option<ConnectorStatus>) -> bool {
        let Some(last) = self.last.replace(status) else {
            return false;
        };
        if status.is_none() {
            self.burst = None;
            self.retries = None;
            return false;
        }
        if last != status {
            let first_ns = self.burst.map_or(now_ns, |b| b.first_ns);
            self.burst = Some(Burst {
                first_ns,
                last_ns: now_ns,
            });
            self.retries = None;
        }
        if let Some(b) = self.burst {
            return now_ns.saturating_sub(b.last_ns) >= PROBE_SETTLE_NS
                || now_ns.saturating_sub(b.first_ns) >= PROBE_BURST_LIMIT_NS;
        }
        self.retries
            .is_some_and(|r| now_ns.saturating_sub(r.last_ns) >= PROBE_SETTLE_NS)
    }

    /// Ends the burst after a probe at `now_ns`, or after a probe that
    /// could not run. `status` is the status that the probe gave, or else
    /// the status that the read after it found: a change that the probe
    /// itself shows is no new burst. `no_edid` is true when a probe worked
    /// and the read after it has no EDID for the driven connector: with
    /// the status `connected`, it asks for a retry, up to
    /// [`PROBE_EDID_RETRIES`] for one change.
    pub fn probed(&mut self, now_ns: u64, status: Option<ConnectorStatus>, no_edid: bool) {
        self.burst = None;
        self.last = Some(status);
        if !(no_edid && status == Some(ConnectorStatus::Connected)) {
            self.retries = None;
            return;
        }
        self.retries = match self.retries {
            None if PROBE_EDID_RETRIES > 0 => Some(Retries {
                last_ns: now_ns,
                left: PROBE_EDID_RETRIES,
            }),
            Some(r) if r.left > 1 => Some(Retries {
                last_ns: now_ns,
                left: r.left - 1,
            }),
            _ => None,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND_NS: u64 = 1_000_000_000;

    use ConnectorStatus::{Connected, Disconnected, Unknown};

    #[test]
    fn the_first_read_needs_no_probe() {
        let mut rule = ProbeRule::default();
        assert!(!rule.take(0, Some(Disconnected)));
        assert!(!rule.take(SECOND_NS, Some(Disconnected)));
    }

    #[test]
    fn one_probe_after_a_change_holds_for_the_settle_time() {
        let mut rule = ProbeRule::default();
        assert!(!rule.take(0, Some(Connected)));
        assert!(!rule.take(SECOND_NS, Some(Disconnected)), "the change");
        assert!(
            !rule.take(SECOND_NS + PROBE_SETTLE_NS - 1, Some(Disconnected)),
            "not settled yet"
        );
        assert!(rule.take(SECOND_NS + PROBE_SETTLE_NS, Some(Disconnected)));
        rule.probed(0, Some(Disconnected), false);
        assert!(
            !rule.take(10 * SECOND_NS, Some(Disconnected)),
            "one probe for one change"
        );
    }

    /// An unplug and a plug between two reads give one probe, after the
    /// last change.
    #[test]
    fn a_burst_of_changes_gives_one_probe_after_the_last() {
        let mut rule = ProbeRule::default();
        assert!(!rule.take(0, Some(Connected)));
        assert!(!rule.take(SECOND_NS, Some(Disconnected)));
        assert!(!rule.take(2 * SECOND_NS, Some(Connected)));
        assert!(!rule.take(3 * SECOND_NS, Some(Unknown)));
        assert!(rule.take(4 * SECOND_NS, Some(Unknown)));
        rule.probed(0, Some(Unknown), false);
        assert!(!rule.take(5 * SECOND_NS, Some(Unknown)));
    }

    #[test]
    fn a_status_that_keeps_changing_gets_a_probe_at_the_burst_limit() {
        let mut rule = ProbeRule::default();
        assert!(!rule.take(0, Some(Connected)));
        let mut probed_at = None;
        for step in 1..=10_u64 {
            let status = if step % 2 == 0 {
                Connected
            } else {
                Disconnected
            };
            let now_ns = step * SECOND_NS;
            if rule.take(now_ns, Some(status)) {
                probed_at = Some(now_ns);
                rule.probed(0, Some(status), false);
                break;
            }
        }
        assert_eq!(probed_at, Some(SECOND_NS + PROBE_BURST_LIMIT_NS));
    }

    /// A probe that shows another status than the read before it starts
    /// no new burst.
    #[test]
    fn the_status_after_a_probe_is_the_new_base() {
        let mut rule = ProbeRule::default();
        assert!(!rule.take(0, Some(Connected)));
        assert!(!rule.take(SECOND_NS, Some(Disconnected)));
        assert!(rule.take(2 * SECOND_NS, Some(Disconnected)));
        rule.probed(0, Some(Connected), false);
        assert!(!rule.take(3 * SECOND_NS, Some(Connected)));
        assert!(!rule.take(4 * SECOND_NS, Some(Connected)));
    }

    /// A probe that leaves the connector `connected` with no EDID gets
    /// one retry per settle time while the status holds, up to the limit,
    /// and none after it.
    #[test]
    fn a_missing_edid_gets_retries_up_to_the_limit() {
        let mut rule = ProbeRule::default();
        assert!(!rule.take(0, Some(Disconnected)));
        assert!(!rule.take(SECOND_NS, Some(Connected)));
        assert!(rule.take(2 * SECOND_NS, Some(Connected)));
        rule.probed(2 * SECOND_NS, Some(Connected), true);
        let mut probes = Vec::new();
        for step in 3..20_u64 {
            let now_ns = step * SECOND_NS;
            if rule.take(now_ns, Some(Connected)) {
                probes.push(step);
                rule.probed(now_ns, Some(Connected), true);
            }
        }
        let retries: Vec<u64> = (0..u64::from(PROBE_EDID_RETRIES)).map(|r| 3 + r).collect();
        assert_eq!(probes, retries);
    }

    #[test]
    fn a_retry_waits_for_the_settle_time_and_ends_at_an_edid() {
        let mut rule = ProbeRule::default();
        assert!(!rule.take(0, Some(Disconnected)));
        assert!(!rule.take(SECOND_NS, Some(Connected)));
        assert!(rule.take(2 * SECOND_NS, Some(Connected)));
        rule.probed(2 * SECOND_NS, Some(Connected), true);
        assert!(!rule.take(3 * SECOND_NS - 1, Some(Connected)));
        assert!(rule.take(3 * SECOND_NS, Some(Connected)));
        rule.probed(3 * SECOND_NS, Some(Connected), false);
        assert!(!rule.take(10 * SECOND_NS, Some(Connected)), "the EDID came");
    }

    /// No EDID on a status other than `connected` asks for no retry, and a
    /// change of the status ends the retries: the new change has its own
    /// probe.
    #[test]
    fn retries_only_for_connected_and_until_a_change() {
        let mut rule = ProbeRule::default();
        assert!(!rule.take(0, Some(Connected)));
        assert!(!rule.take(SECOND_NS, Some(Unknown)));
        assert!(rule.take(2 * SECOND_NS, Some(Unknown)));
        rule.probed(2 * SECOND_NS, Some(Unknown), true);
        assert!(!rule.take(5 * SECOND_NS, Some(Unknown)));
        assert!(!rule.take(6 * SECOND_NS, Some(Connected)));
        assert!(rule.take(7 * SECOND_NS, Some(Connected)));
        rule.probed(7 * SECOND_NS, Some(Connected), true);
        assert!(!rule.take(8 * SECOND_NS, Some(Disconnected)), "a change");
        assert!(rule.take(9 * SECOND_NS, Some(Disconnected)));
        rule.probed(9 * SECOND_NS, Some(Disconnected), false);
        assert!(!rule.take(20 * SECOND_NS, Some(Disconnected)));
    }

    #[test]
    fn a_missing_connector_ends_the_burst_and_its_return_is_a_change() {
        let mut rule = ProbeRule::default();
        assert!(!rule.take(0, Some(Connected)));
        assert!(!rule.take(SECOND_NS, Some(Disconnected)));
        assert!(!rule.take(2 * SECOND_NS, None), "nothing to probe");
        assert!(!rule.take(3 * SECOND_NS, None));
        assert!(!rule.take(4 * SECOND_NS, Some(Connected)), "the change");
        assert!(rule.take(5 * SECOND_NS, Some(Connected)));
    }
}
