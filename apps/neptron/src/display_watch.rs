//! The watch for another monitor during a run.
//!
//! A thread of its own reads the DRM connectors under sysfs when the frame
//! thread asks. When the status of the driven connector changed and then
//! held ([`ProbeRule`]), the thread first makes the kernel probe the
//! connector, so that the EDID in sysfs is the one of the monitor on it
//! now. It sends a read when the driven connector differs from the read
//! before, and again for each next read that agrees with it, up to
//! [`AGREEING_READS_NO_EDID`] reads in a row. The frame thread asks once
//! per [`DISPLAY_WATCH_PERIOD_NS`] of its clock, takes a read with no
//! wait, and decides in pure code ([`ReplugFilter`]) whether the monitor
//! on the driven connector changed.
//!
//! The blind recovery asks the thread for a probe and a read at once, and
//! waits for the answer for at most [`RECOVERY_PROBE_WAIT_NS`]
//! ([`RecoveryAsk`]).

mod probe_rule;
mod recovery;

use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use neptron_kms::{ConnectorProbe, ProbeError, ProbedStatus};
use neptron_platform::{Connector, ConnectorStatus, Platform};

pub use probe_rule::{PROBE_BURST_LIMIT_NS, PROBE_EDID_RETRIES, PROBE_SETTLE_NS, ProbeRule};
pub use recovery::{Fallback, RECOVERY_PROBE_WAIT_NS, RecoveryAsk, RecoveryRead, RecoveryView};

use crate::display::{Detected, NO_EDID_IDENTITY};

/// The time between two reads of the connectors, in nanoseconds of the
/// clock of the frame loop.
pub const DISPLAY_WATCH_PERIOD_NS: u64 = 1_000_000_000;

/// The reads in a row that must agree before another monitor counts.
pub const AGREEING_READS: u8 = 2;

/// The reads in a row that must agree before a monitor with no EDID takes
/// the place of a monitor with an EDID, after a disconnect. The first DDC
/// reads after a plug often fail, so a 31 kHz CRT with an EDID can read as
/// a monitor with none and get its 15 kHz safe default. At one read per
/// second, a tube with no EDID keeps the old mode for about 5 s.
pub const AGREEING_READS_NO_EDID: u8 = 5;

// The first probe after a change comes at the second read that agrees,
// and each retry at the next read. So the last retry comes before the
// read that makes a monitor with no EDID count, and an EDID that a retry
// finds is never late for the decision.
const _: () = assert!(2 + PROBE_EDID_RETRIES < AGREEING_READS_NO_EDID);

/// One read of the connectors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchRead {
    /// What the read found.
    pub platform: Platform,
    /// How many reads in a row found the same driven connector, up to
    /// [`AGREEING_READS_NO_EDID`].
    pub in_a_row: u8,
    /// The result of the probe that came before this read, when the
    /// thread probed.
    pub probe: Option<Result<ProbedStatus, ProbeError>>,
}

/// What a read tells the run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    /// Nothing to act on.
    Nothing,
    /// The driven connector reads `disconnected`, the first time since
    /// the monitor of the run was last read.
    Disconnected,
    /// Reads in a row give no EDID for a monitor that gave one, with no
    /// disconnect in between: the run keeps its monitor and its picture,
    /// and new proposals take no EDID.
    EdidLost,
    /// The EDID of the monitor of the run reads again after
    /// [`Seen::EdidLost`]: the detection of that read, with no TV
    /// standards and not fitted to the caps. Boxed as for `Another`.
    EdidBack(Box<Detected>),
    /// Another monitor is on the driven connector. Boxed: a detection is
    /// large, and most reads are `Nothing`.
    Another(Box<Detected>),
}

/// The decision of the frame thread on the reads of the watch. A DDC read
/// can fail once and give no EDID, so a monitor with an EDID would read
/// as a CRT with none, and a 31 kHz CRT would drop to its 15 kHz safe
/// default. So:
///
/// - a change from an EDID identity to `none` counts only when the
///   connector read `disconnected` after the monitor of the run was last
///   read;
/// - that change counts only when [`AGREEING_READS_NO_EDID`] reads in a
///   row find it;
/// - every other change counts when [`AGREEING_READS`] reads in a row find
///   it.
#[derive(Debug, Clone, Default)]
pub struct ReplugFilter {
    disconnected: bool,
    place: Option<String>,
    /// [`Seen::EdidLost`] was said, and no read gave the EDID since.
    edid_lost: bool,
}

impl ReplugFilter {
    /// The filter of a run that names the identity of its guard place
    /// ([`Detected::with_place`]): every read of the connector has that
    /// identity.
    pub fn for_place(place: Option<String>) -> Self {
        Self {
            disconnected: false,
            place,
            edid_lost: false,
        }
    }

    /// Takes `read` for `output` of `card`, the connector that the
    /// backend drives, with `seen`, the monitor identity of the place of
    /// the run. A connector of the same name on another card is not the
    /// driven one.
    ///
    /// A missing connector tells nothing. A disconnected connector is no
    /// other monitor: the mode stays on the wire, and the monitor that
    /// comes back is decided when it comes. The detection of
    /// [`Seen::Another`] has no TV standards and is not fitted to the
    /// caps; the caller adds them.
    pub fn take(
        &mut self,
        read: &WatchRead,
        card: Option<&str>,
        output: &str,
        subconnector: Option<&str>,
        seen: &str,
    ) -> Seen {
        let Some(connector) = read.platform.connector(card, output) else {
            return Seen::Nothing;
        };
        if connector.status == ConnectorStatus::Disconnected {
            if self.disconnected {
                return Seen::Nothing;
            }
            self.disconnected = true;
            return Seen::Disconnected;
        }
        let detected = Detected::of_on(&read.platform, card, output, subconnector)
            .with_place(self.place.clone());
        let identity = detected.identity();
        if identity == seen {
            self.disconnected = false;
            if std::mem::take(&mut self.edid_lost) {
                return Seen::EdidBack(Box::new(detected));
            }
            return Seen::Nothing;
        }
        let edid_lost = identity == NO_EDID_IDENTITY && seen != NO_EDID_IDENTITY;
        if edid_lost && !self.disconnected {
            // Said once, at the count where another EDID would count.
            return if read.in_a_row == AGREEING_READS {
                self.edid_lost = true;
                Seen::EdidLost
            } else {
                Seen::Nothing
            };
        }
        let needed = if edid_lost {
            AGREEING_READS_NO_EDID
        } else {
            AGREEING_READS
        };
        if read.in_a_row < needed {
            return Seen::Nothing;
        }
        self.disconnected = false;
        self.edid_lost = false;
        Seen::Another(Box::new(detected))
    }
}

/// The thread that reads the connectors when the frame thread asks. Drop
/// ends the thread and joins it. A read is a few small sysfs files, but a
/// probe that runs can take as long as the driver needs for the EDID, so
/// the join waits for at most one probe.
#[derive(Debug)]
pub struct DisplayWatch {
    requests: Option<SyncSender<u64>>,
    results: Receiver<WatchRead>,
    /// The requests of the recovery: the time of the frame clock, which
    /// names the request, and the real time of the request, which gives
    /// its age.
    recoveries: SyncSender<(u64, Instant)>,
    recovered: Receiver<RecoveryRead>,
    thread: Option<JoinHandle<()>>,
}

/// The answers to the recovery that the channel holds: the answer to a
/// request that the frame thread gave up on can come after its drain, and
/// before the answer to the next request.
const RECOVERY_ANSWERS: usize = 2;

impl DisplayWatch {
    /// Starts the thread for the sysfs root `sysfs` and the driven
    /// connector `output` of `card`, with `probe`, the forced probe of
    /// that connector, when the backend gives one.
    ///
    /// # Errors
    ///
    /// The error of the thread start.
    pub fn start(
        sysfs: PathBuf,
        card: Option<String>,
        output: String,
        probe: Option<Box<dyn ConnectorProbe>>,
    ) -> io::Result<Self> {
        Self::with_reader(card, output, probe, move || {
            neptron_platform::detect(&sysfs).ok()
        })
    }

    /// Starts the thread with `read`, which reads the connectors, or gives
    /// `None` when the read fails.
    fn with_reader(
        card: Option<String>,
        output: String,
        probe: Option<Box<dyn ConnectorProbe>>,
        read: impl FnMut() -> Option<Platform> + Send + 'static,
    ) -> io::Result<Self> {
        let (requests, asked) = mpsc::sync_channel(1);
        let (sender, results) = mpsc::sync_channel(1);
        let (recoveries, recover_asked) = mpsc::sync_channel(1);
        let (recover_sender, recovered) = mpsc::sync_channel(RECOVERY_ANSWERS);
        let watcher = Watcher::new(card, output, probe, read);
        let ends = ThreadEnds {
            asked,
            reads: sender,
            recover_asked,
            recovered: recover_sender,
        };
        let thread = thread::Builder::new()
            .name("display-watch".to_owned())
            .spawn(move || watch(watcher, &ends))?;
        Ok(Self {
            requests: Some(requests),
            results,
            recoveries,
            recovered,
            thread: Some(thread),
        })
    }

    /// Asks for a read at `now_ns` of the clock of the frame loop. It never
    /// waits: when a request waits already, this one merges with it.
    pub fn request(&self, now_ns: u64) {
        if let Some(requests) = &self.requests {
            // Full: a read is asked for already. Disconnected: the thread
            // has ended, and the run keeps its monitor.
            let _ = requests.try_send(now_ns);
        }
    }

    /// A read that the thread sent, when one came. It never waits.
    pub fn poll(&self) -> Option<WatchRead> {
        // Empty: no new read. Disconnected: the thread has ended, and the
        // run keeps its monitor.
        self.results.try_recv().ok()
    }

    /// Asks for a probe and a read for the blind recovery at `now_ns` of
    /// the clock of the frame loop. It never waits. The probe runs even in
    /// a burst that [`ProbeRule`] would let settle.
    ///
    /// # Errors
    ///
    /// [`Fallback::Busy`] when an earlier request of the recovery waits
    /// still, [`Fallback::Ended`] when the thread has ended.
    pub fn ask_recovery(&self, now_ns: u64) -> Result<RecoveryAsk, Fallback> {
        // Answers that the frame thread gave up on.
        while self.recovered.try_recv().is_ok() {}
        match self.recoveries.try_send((now_ns, Instant::now())) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => return Err(Fallback::Busy),
            Err(TrySendError::Disconnected(_)) => return Err(Fallback::Ended),
        }
        let Some(requests) = &self.requests else {
            return Err(Fallback::Ended);
        };
        // The thread waits on the requests of the reads only, so this one
        // wakes it. Full: a request waits already and wakes it. The thread
        // takes the request of the recovery before the read.
        if let Err(TrySendError::Disconnected(_)) = requests.try_send(now_ns) {
            return Err(Fallback::Ended);
        }
        Ok(RecoveryAsk::new(now_ns))
    }

    /// Waits for the answer to `ask`, for at most
    /// [`RECOVERY_PROBE_WAIT_NS`] of real time. This blocks the caller:
    /// only the blind recovery calls it, when the picture counts as lost.
    /// An answer to an older request is not taken.
    pub fn wait_recovery(&self, ask: &RecoveryAsk) -> Option<RecoveryRead> {
        self.wait_recovery_for(ask, Duration::from_nanos(RECOVERY_PROBE_WAIT_NS))
    }

    /// [`Self::wait_recovery`] for at most `limit` of real time.
    fn wait_recovery_for(&self, ask: &RecoveryAsk, limit: Duration) -> Option<RecoveryRead> {
        let deadline = Instant::now() + limit;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.recovered.recv_timeout(left) {
                Ok(answer) if ask.answered_by(&answer) => return Some(answer),
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return None,
            }
        }
    }
}

impl Drop for DisplayWatch {
    fn drop(&mut self) {
        // With no sender left, the wait of the thread ends.
        self.requests = None;
        if let Some(thread) = self.thread.take() {
            // A thread that panicked has nothing left to stop.
            let _ = thread.join();
        }
    }
}

/// The work of the thread for one request: the read, the probe when the
/// rule asks for one, and the choice of the reads to send.
struct Watcher<R> {
    read: R,
    probe: Option<Box<dyn ConnectorProbe>>,
    rule: ProbeRule,
    dedupe: Dedupe,
}

impl<R: FnMut() -> Option<Platform>> Watcher<R> {
    fn new(
        card: Option<String>,
        output: String,
        probe: Option<Box<dyn ConnectorProbe>>,
        read: R,
    ) -> Self {
        Self {
            read,
            probe,
            rule: ProbeRule::default(),
            dedupe: Dedupe::new(card, output),
        }
    }

    /// The read to send for a request at `now_ns`, if any. A read that
    /// fails sends nothing: a desktop or a test has no DRM class, and the
    /// blind recovery reads again on its own. A probe that fails leaves
    /// the read before it: the view of the last probe, as with no probe.
    /// So does a read after the probe that fails; the status that the
    /// probe gave is then the base of the rule, so the same change gets no
    /// second probe. A connector or a device that is gone gets no later
    /// probe.
    fn step(&mut self, now_ns: u64) -> Option<WatchRead> {
        let mut platform = (self.read)()?;
        let mut report = None;
        if self.rule.take(now_ns, self.dedupe.status(&platform)) {
            report = self.probe_once();
            let mut base = None;
            let mut no_edid = false;
            if let Some(Ok(status)) = &report {
                base = Some(connector_status(*status));
                if let Some(fresh) = (self.read)() {
                    no_edid = self.dedupe.has_no_edid(&fresh);
                    platform = fresh;
                }
            }
            self.rule.probed(
                now_ns,
                base.or_else(|| self.dedupe.status(&platform)),
                no_edid,
            );
        }
        self.dedupe.next(platform, report)
    }

    /// The answer to the blind recovery that asked at `asked_ns`: a probe
    /// now, whatever the rule says, and a read after it. The user holds
    /// the recovery because the picture is lost, so it does not wait for
    /// a burst to settle. A probe that works ends the burst, as any probe,
    /// and asks for the retries of a missing EDID. A request older than
    /// [`RECOVERY_PROBE_WAIT_NS`] of real time (`age_ns`) gets no probe and
    /// no answer: the frame thread has given up on it, and a probe would
    /// only load the DDC bus and the kernel locks again.
    fn recover(&mut self, asked_ns: u64, age_ns: u64) -> Option<RecoveryRead> {
        if age_ns > RECOVERY_PROBE_WAIT_NS {
            return None;
        }
        let probe = self.probe_once();
        let platform = (self.read)();
        if let Some(Ok(status)) = &probe {
            let no_edid = platform
                .as_ref()
                .is_some_and(|p| self.dedupe.has_no_edid(p));
            self.rule
                .probed(asked_ns, Some(connector_status(*status)), no_edid);
        }
        Some(RecoveryRead {
            asked_ns,
            platform,
            probe,
        })
    }

    /// One probe, when the watch has one. A connector or a device that is
    /// gone gets no later probe.
    fn probe_once(&mut self) -> Option<Result<ProbedStatus, ProbeError>> {
        let result = self.probe.as_mut()?.probe();
        if result.as_ref().is_err_and(ProbeError::is_final) {
            self.probe = None;
        }
        Some(result)
    }

    /// The frame thread did not take the read before, `unread`.
    fn dropped(&mut self, unread: WatchRead) {
        self.dedupe.dropped(unread);
    }
}

/// Which reads the thread sends: a read whose driven connector differs
/// from the one before, each next read that agrees, up to
/// [`AGREEING_READS_NO_EDID`] in a row, and each read after a probe. Only
/// the driven connector counts, so another connector that changes does not
/// start the count again. The result of a probe in a read that the frame
/// thread did not take goes with the next read, so its log line stays.
#[derive(Debug)]
struct Dedupe {
    card: Option<String>,
    output: String,
    /// The driven connector of the last read; `Some(None)` when the read
    /// had no such connector.
    last: Option<Option<Connector>>,
    in_a_row: u8,
    /// The result of the last probe whose read was dropped.
    unsent_probe: Option<Result<ProbedStatus, ProbeError>>,
}

impl Dedupe {
    fn new(card: Option<String>, output: String) -> Self {
        Self {
            card,
            output,
            last: None,
            in_a_row: 0,
            unsent_probe: None,
        }
    }

    /// True when `platform` has the driven connector with no EDID.
    fn has_no_edid(&self, platform: &Platform) -> bool {
        platform
            .connector(self.card.as_deref(), &self.output)
            .is_some_and(|c| c.edid.is_none())
    }

    /// The status of the driven connector in `platform`.
    fn status(&self, platform: &Platform) -> Option<ConnectorStatus> {
        platform
            .connector(self.card.as_deref(), &self.output)
            .map(|c| c.status)
    }

    /// The read to send for `platform`, if any. A read with the result
    /// of a probe always goes, so the frame thread can log the result.
    fn next(
        &mut self,
        platform: Platform,
        probe: Option<Result<ProbedStatus, ProbeError>>,
    ) -> Option<WatchRead> {
        let probe = probe.or_else(|| self.unsent_probe.take());
        let driven = platform
            .connector(self.card.as_deref(), &self.output)
            .cloned();
        if self.last.as_ref() == Some(&driven) {
            let counted = self.in_a_row >= AGREEING_READS_NO_EDID;
            if counted && probe.is_none() {
                return None;
            }
            self.in_a_row = (self.in_a_row + 1).min(AGREEING_READS_NO_EDID);
        } else {
            self.last = Some(driven);
            self.in_a_row = 1;
        }
        Some(WatchRead {
            platform,
            in_a_row: self.in_a_row,
            probe,
        })
    }

    /// The frame thread did not take the read before, so `unread` was
    /// dropped: the next read counts from one again, and carries the
    /// result of the probe of `unread`.
    fn dropped(&mut self, unread: WatchRead) {
        self.last = None;
        self.in_a_row = 0;
        if unread.probe.is_some() {
            self.unsent_probe = unread.probe;
        }
    }
}

/// The status in sysfs that matches the result of a probe.
fn connector_status(probed: ProbedStatus) -> ConnectorStatus {
    match probed {
        ProbedStatus::Connected => ConnectorStatus::Connected,
        ProbedStatus::Disconnected => ConnectorStatus::Disconnected,
        ProbedStatus::Unknown => ConnectorStatus::Unknown,
    }
}

/// The ends of the channels that the thread holds.
struct ThreadEnds {
    asked: Receiver<u64>,
    reads: SyncSender<WatchRead>,
    recover_asked: Receiver<(u64, Instant)>,
    recovered: SyncSender<RecoveryRead>,
}

/// The loop of the thread: for each request, the answer to a waiting
/// request of the recovery first, then one step.
fn watch<R: FnMut() -> Option<Platform>>(mut watcher: Watcher<R>, ends: &ThreadEnds) {
    while let Ok(now_ns) = ends.asked.recv() {
        if let Ok((asked_ns, asked_at)) = ends.recover_asked.try_recv() {
            let age_ns = u64::try_from(asked_at.elapsed().as_nanos()).unwrap_or(u64::MAX);
            if let Some(answer) = watcher.recover(asked_ns, age_ns) {
                match ends.recovered.try_send(answer) {
                    // Full: answers that the frame thread gave up on, which
                    // it drains before its next request.
                    Ok(()) | Err(TrySendError::Full(_)) => {}
                    Err(TrySendError::Disconnected(_)) => return,
                }
            }
        }
        let Some(found) = watcher.step(now_ns) else {
            continue;
        };
        match ends.reads.try_send(found) {
            Ok(()) => {}
            Err(TrySendError::Full(unread)) => watcher.dropped(unread),
            Err(TrySendError::Disconnected(_)) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex, PoisonError};
    use std::time::Duration;

    use super::*;

    /// The longest real-time wait for the thread in a test.
    const THREAD_WAIT_MAX: Duration = Duration::from_secs(30);

    fn connector(name: &str, status: ConnectorStatus, edid: Option<Vec<u8>>) -> Connector {
        Connector {
            card: "card0".to_owned(),
            name: name.to_owned(),
            kind: name
                .rsplit_once('-')
                .map_or(name, |(kind, _)| kind)
                .to_owned(),
            status,
            edid,
        }
    }

    fn platform(connectors: Vec<Connector>) -> Platform {
        Platform {
            gpus: Vec::new(),
            connectors,
        }
    }

    fn vga(status: ConnectorStatus, edid: Option<Vec<u8>>) -> Platform {
        platform(vec![connector("VGA-1", status, edid)])
    }

    /// Bytes that stand for an EDID: the identity is a hash of the bytes,
    /// and a block that does not parse gives no profile, only a notice.
    fn edid(byte: u8) -> Vec<u8> {
        vec![byte; 128]
    }

    fn read(platform: Platform, in_a_row: u8) -> WatchRead {
        WatchRead {
            platform,
            in_a_row,
            probe: None,
        }
    }

    fn identity(platform: &Platform) -> String {
        Detected::of(platform, "VGA-1", None).identity()
    }

    #[test]
    fn another_identity_counts_when_two_reads_agree() {
        let before = identity(&vga(ConnectorStatus::Connected, Some(edid(1))));
        let swapped = vga(ConnectorStatus::Connected, Some(edid(2)));
        let mut filter = ReplugFilter::default();
        assert_eq!(
            filter.take(&read(swapped.clone(), 1), None, "VGA-1", None, &before),
            Seen::Nothing,
            "one read"
        );
        let Seen::Another(other) = filter.take(&read(swapped, 2), None, "VGA-1", None, &before)
        else {
            panic!("two reads agree");
        };
        assert_ne!(other.identity(), before);
        let same = vga(ConnectorStatus::Connected, Some(edid(1)));
        assert_eq!(
            filter.take(&read(same, 2), None, "VGA-1", None, &before),
            Seen::Nothing
        );
    }

    /// The `DPI` connector of a board has no EDID: its place names the
    /// board and the answer, so no read of it is another monitor.
    #[test]
    fn a_dpi_place_never_reads_as_another_monitor() {
        let dpi = platform(vec![connector("DPI-1", ConnectorStatus::Connected, None)]);
        let place = "dpi-vga666-31khz";
        let mut filter = ReplugFilter::for_place(Some(place.to_owned()));
        for in_a_row in 1..=AGREEING_READS_NO_EDID.saturating_add(2) {
            assert_eq!(
                filter.take(&read(dpi.clone(), in_a_row), None, "DPI-1", None, place),
                Seen::Nothing,
                "read {in_a_row}"
            );
        }
        let mut bare = ReplugFilter::default();
        assert_eq!(
            bare.take(&read(dpi, AGREEING_READS), None, "DPI-1", None, place),
            Seen::EdidLost,
            "with no place the read is the identity none"
        );
    }

    /// One failed DDC read says nothing. Two in a row say `EdidLost` once,
    /// and the first read of the same EDID after it says `EdidBack` once,
    /// with that EDID.
    #[test]
    fn a_lost_edid_that_reads_again_comes_back_once() {
        let crt = vga(ConnectorStatus::Connected, Some(edid(1)));
        let before = identity(&crt);
        let lost = vga(ConnectorStatus::Connected, None);
        let mut filter = ReplugFilter::default();
        let mut take =
            |p: &Platform, n| filter.take(&read(p.clone(), n), None, "VGA-1", None, &before);
        assert_eq!(take(&lost, 1), Seen::Nothing, "one failed read");
        assert_eq!(take(&crt, 1), Seen::Nothing, "it was no loss");
        assert_eq!(take(&lost, 1), Seen::Nothing);
        assert_eq!(take(&lost, 2), Seen::EdidLost);
        assert_eq!(take(&lost, 3), Seen::Nothing, "said once");
        let Seen::EdidBack(back) = take(&crt, 1) else {
            panic!("no EdidBack");
        };
        assert_eq!(back.identity(), before);
        assert!(back.edid_hash.is_some(), "the read has the EDID");
        assert_eq!(take(&crt, 2), Seen::Nothing, "said once");
    }

    /// A CRT with an EDID and failed DDC reads: no read of `none` counts
    /// until the connector read `disconnected` in between.
    #[test]
    fn a_lost_edid_counts_only_after_a_disconnected_read() {
        let before = identity(&vga(ConnectorStatus::Connected, Some(edid(1))));
        let lost = vga(ConnectorStatus::Connected, None);
        let mut filter = ReplugFilter::default();
        assert_eq!(
            filter.take(&read(lost.clone(), 1), None, "VGA-1", None, &before),
            Seen::Nothing,
            "one failed DDC read"
        );
        assert_eq!(
            filter.take(&read(lost, 2), None, "VGA-1", None, &before),
            Seen::EdidLost,
            "two failed DDC reads"
        );
        let off = vga(ConnectorStatus::Disconnected, None);
        assert_eq!(
            filter.take(&read(off.clone(), 1), None, "VGA-1", None, &before),
            Seen::Disconnected
        );
        assert_eq!(
            filter.take(&read(off, 2), None, "VGA-1", None, &before),
            Seen::Nothing,
            "said once"
        );
        let unknown = vga(ConnectorStatus::Unknown, None);
        for in_a_row in 1..AGREEING_READS_NO_EDID {
            assert_eq!(
                filter.take(
                    &read(unknown.clone(), in_a_row),
                    None,
                    "VGA-1",
                    None,
                    &before
                ),
                Seen::Nothing,
                "{in_a_row} reads with no EDID after a disconnect"
            );
        }
        let Seen::Another(other) = filter.take(
            &read(unknown, AGREEING_READS_NO_EDID),
            None,
            "VGA-1",
            None,
            &before,
        ) else {
            panic!("a CRT with no EDID after a disconnect");
        };
        assert_eq!(other.identity(), NO_EDID_IDENTITY);
    }

    /// A 31 kHz CRT with an EDID is plugged in again, and its first DDC
    /// reads fail: the reads with no EDID do not count before the EDID
    /// reads, so it never gets the safe default of a monitor with no EDID.
    #[test]
    fn a_replugged_monitor_whose_first_ddc_reads_fail_keeps_its_edid() {
        let first = vga(ConnectorStatus::Connected, Some(edid(1)));
        let before = identity(&first);
        let mut filter = ReplugFilter::default();
        let off = vga(ConnectorStatus::Disconnected, None);
        assert_eq!(
            filter.take(&read(off, 1), None, "VGA-1", None, &before),
            Seen::Disconnected
        );
        let failing = vga(ConnectorStatus::Connected, None);
        for in_a_row in 1..AGREEING_READS_NO_EDID {
            assert_eq!(
                filter.take(
                    &read(failing.clone(), in_a_row),
                    None,
                    "VGA-1",
                    None,
                    &before
                ),
                Seen::Nothing,
                "failed DDC read {in_a_row}"
            );
        }
        let other = vga(ConnectorStatus::Connected, Some(edid(2)));
        assert_eq!(
            filter.take(&read(other.clone(), 1), None, "VGA-1", None, &before),
            Seen::Nothing
        );
        let Seen::Another(found) = filter.take(&read(other, 2), None, "VGA-1", None, &before)
        else {
            panic!("an EDID counts with two reads");
        };
        assert_ne!(found.identity(), NO_EDID_IDENTITY);
    }

    /// The loss of an EDID with no disconnect is said once, not at each
    /// read that agrees.
    #[test]
    fn a_lost_edid_is_said_once() {
        let before = identity(&vga(ConnectorStatus::Connected, Some(edid(1))));
        let lost = vga(ConnectorStatus::Connected, None);
        let mut filter = ReplugFilter::default();
        let seen: Vec<Seen> = (1..=AGREEING_READS_NO_EDID)
            .map(|in_a_row| {
                filter.take(&read(lost.clone(), in_a_row), None, "VGA-1", None, &before)
            })
            .collect();
        assert_eq!(
            seen.iter().filter(|s| **s == Seen::EdidLost).count(),
            1,
            "{seen:?}"
        );
    }

    /// The monitor of the run that reads again ends the disconnect: a
    /// later loss of its EDID needs a new one.
    #[test]
    fn the_monitor_of_the_run_back_needs_a_new_disconnect() {
        let first = vga(ConnectorStatus::Connected, Some(edid(1)));
        let before = identity(&first);
        let mut filter = ReplugFilter::default();
        let off = vga(ConnectorStatus::Disconnected, None);
        assert_eq!(
            filter.take(&read(off, 1), None, "VGA-1", None, &before),
            Seen::Disconnected
        );
        assert_eq!(
            filter.take(&read(first, 1), None, "VGA-1", None, &before),
            Seen::Nothing
        );
        let lost = vga(ConnectorStatus::Connected, None);
        assert_eq!(
            filter.take(&read(lost, 2), None, "VGA-1", None, &before),
            Seen::EdidLost
        );
    }

    /// From a monitor with no EDID, an EDID counts with two reads and no
    /// disconnect.
    #[test]
    fn an_edid_that_comes_needs_no_disconnect() {
        let mut filter = ReplugFilter::default();
        let found = vga(ConnectorStatus::Connected, Some(edid(4)));
        assert_eq!(
            filter.take(
                &read(found.clone(), 1),
                None,
                "VGA-1",
                None,
                NO_EDID_IDENTITY
            ),
            Seen::Nothing
        );
        assert!(matches!(
            filter.take(&read(found, 2), None, "VGA-1", None, NO_EDID_IDENTITY),
            Seen::Another(_)
        ));
    }

    #[test]
    fn a_missing_connector_tells_nothing() {
        let seen = format!("edid-{:016x}", 1);
        let elsewhere = platform(vec![connector(
            "HDMI-A-2",
            ConnectorStatus::Connected,
            Some(edid(3)),
        )]);
        let mut filter = ReplugFilter::default();
        assert_eq!(
            filter.take(&read(elsewhere, 2), None, "HDMI-A-1", None, &seen),
            Seen::Nothing,
            "another connector is not the driven one"
        );
        assert_eq!(
            filter.take(
                &read(platform(Vec::new()), 2),
                None,
                "HDMI-A-1",
                None,
                &seen
            ),
            Seen::Nothing
        );
    }

    #[test]
    fn the_thread_sends_a_read_until_the_longest_count_and_again_after_a_drop() {
        let one = vga(ConnectorStatus::Connected, Some(edid(1)));
        let two = vga(ConnectorStatus::Connected, Some(edid(2)));
        let mut dedupe = Dedupe::new(None, "VGA-1".to_owned());
        for in_a_row in 1..=AGREEING_READS_NO_EDID {
            assert_eq!(
                dedupe.next(one.clone(), None),
                Some(read(one.clone(), in_a_row))
            );
        }
        assert_eq!(dedupe.next(one.clone(), None), None, "one more read agrees");
        assert_eq!(dedupe.next(two.clone(), None), Some(read(two.clone(), 1)));
        let unread = dedupe.next(one.clone(), None).expect("a read");
        assert_eq!(unread, read(one.clone(), 1));
        dedupe.dropped(unread);
        assert_eq!(
            dedupe.next(one.clone(), None),
            Some(read(one, 1)),
            "the frame thread did not take the read: it comes again"
        );
    }

    /// Another connector that changes between two reads does not reset the
    /// count of the driven one.
    #[test]
    fn another_connector_does_not_reset_the_count() {
        let hdmi = |edid: Option<Vec<u8>>| {
            connector(
                "HDMI-A-1",
                if edid.is_some() {
                    ConnectorStatus::Connected
                } else {
                    ConnectorStatus::Disconnected
                },
                edid,
            )
        };
        let driven = connector("VGA-1", ConnectorStatus::Connected, Some(edid(1)));
        let with_hdmi = platform(vec![driven.clone(), hdmi(Some(edid(9)))]);
        let without_hdmi = platform(vec![driven, hdmi(None)]);
        let mut dedupe = Dedupe::new(None, "VGA-1".to_owned());
        assert_eq!(
            dedupe.next(with_hdmi.clone(), None).map(|r| r.in_a_row),
            Some(1)
        );
        assert_eq!(
            dedupe.next(without_hdmi.clone(), None).map(|r| r.in_a_row),
            Some(2)
        );
        assert_eq!(dedupe.next(with_hdmi, None).map(|r| r.in_a_row), Some(3));
        assert_eq!(dedupe.next(without_hdmi, None).map(|r| r.in_a_row), Some(4));
    }

    /// The loop on a real thread: a read for each request, a full channel
    /// that drops a read so the next read counts from one again, and a
    /// drop that joins. The reader waits for the test at each call, and
    /// the thread calls it only after the send of the read before, so the
    /// test sees the channel after each send.
    #[test]
    fn the_watch_loop_resends_after_a_full_channel_and_joins_on_drop() {
        let one = vga(ConnectorStatus::Connected, Some(edid(1)));
        let (started, calls) = mpsc::channel();
        let (go, gate) = mpsc::channel::<()>();
        let found = one.clone();
        let watch = DisplayWatch::with_reader(None, "VGA-1".to_owned(), None, move || {
            // The test waits for this message, and the reader for the
            // test; a closed channel only ends the wait.
            let _ = started.send(());
            let _ = gate.recv_timeout(THREAD_WAIT_MAX);
            Some(found.clone())
        })
        .expect("the thread");
        let next_call = || {
            calls
                .recv_timeout(THREAD_WAIT_MAX)
                .expect("the thread reads");
        };
        let release = || go.send(()).expect("the reader waits");

        watch.request(DISPLAY_WATCH_PERIOD_NS);
        next_call();
        release();
        watch.request(2 * DISPLAY_WATCH_PERIOD_NS);
        next_call();
        // The first read waits in the channel: the second finds it full.
        release();
        watch.request(3 * DISPLAY_WATCH_PERIOD_NS);
        next_call();
        assert_eq!(watch.poll(), Some(read(one.clone(), 1)));
        assert_eq!(watch.poll(), None, "the second read was dropped");
        release();
        watch.request(4 * DISPLAY_WATCH_PERIOD_NS);
        next_call();
        assert_eq!(
            watch.poll(),
            Some(read(one.clone(), 1)),
            "after a drop the read comes again, from one"
        );
        release();
        watch.request(5 * DISPLAY_WATCH_PERIOD_NS);
        next_call();
        assert_eq!(watch.poll(), Some(read(one, 2)));
        release();
        drop(watch);
        assert!(
            matches!(calls.try_recv(), Err(mpsc::TryRecvError::Disconnected)),
            "the thread ended and dropped its reader"
        );
    }

    /// The kernel of a test: the connectors as they are now, and the
    /// sysfs view, whose `edid` files hold the EDID of the last probe.
    #[derive(Debug)]
    struct Kernel {
        now: Platform,
        sysfs: Platform,
        calls: u32,
        fails: Option<ProbeError>,
        /// The sysfs read after the next probe that works fails.
        read_fails_after_probe: bool,
        read_fails: bool,
        /// The next probes that find the monitor but whose DDC read fails.
        late_ddc_probes: u32,
    }

    #[derive(Debug, Clone)]
    struct FakeKernel(Arc<Mutex<Kernel>>);

    impl FakeKernel {
        fn new(platform: Platform) -> Self {
            Self(Arc::new(Mutex::new(Kernel {
                now: platform.clone(),
                sysfs: platform,
                calls: 0,
                fails: None,
                read_fails_after_probe: false,
                read_fails: false,
                late_ddc_probes: 0,
            })))
        }

        fn lock(&self) -> std::sync::MutexGuard<'_, Kernel> {
            self.0.lock().unwrap_or_else(PoisonError::into_inner)
        }

        /// The monitor changes to `now`. A hot plug interrupt updates the
        /// status in sysfs, and the EDID stays the one of the last probe.
        fn hot_plug(&self, now: Platform) {
            let mut kernel = self.lock();
            for seen in &mut kernel.sysfs.connectors {
                if let Some(real) = now.connectors.iter().find(|c| c.name == seen.name) {
                    seen.status = real.status;
                }
            }
            kernel.now = now;
        }

        /// The monitor changes to `now` with no hot plug interrupt: only a
        /// probe shows it.
        fn change_unseen(&self, now: Platform) {
            self.lock().now = now;
        }

        /// The DDC read of the next `probes` probes fails.
        fn late_ddc(&self, probes: u32) {
            self.lock().late_ddc_probes = probes;
        }

        fn fail_read_after_probe(&self) {
            self.lock().read_fails_after_probe = true;
        }

        fn fail_with(&self, error: Option<ProbeError>) {
            self.lock().fails = error;
        }

        fn calls(&self) -> u32 {
            self.lock().calls
        }

        fn reader(&self) -> impl FnMut() -> Option<Platform> + Send + 'static {
            let kernel = self.clone();
            move || {
                let mut kernel = kernel.lock();
                if std::mem::take(&mut kernel.read_fails) {
                    return None;
                }
                Some(kernel.sysfs.clone())
            }
        }

        fn probe(&self) -> Box<dyn ConnectorProbe> {
            Box::new(KernelProbe(self.clone()))
        }
    }

    /// The forced probe of `VGA-1` on a [`FakeKernel`].
    #[derive(Debug)]
    struct KernelProbe(FakeKernel);

    impl ConnectorProbe for KernelProbe {
        fn connector(&self) -> &str {
            "VGA-1"
        }

        fn probe(&mut self) -> Result<ProbedStatus, ProbeError> {
            let mut kernel = self.0.lock();
            kernel.calls += 1;
            if let Some(error) = kernel.fails.clone() {
                return Err(error);
            }
            kernel.sysfs = kernel.now.clone();
            if kernel.late_ddc_probes > 0 {
                kernel.late_ddc_probes -= 1;
                for c in &mut kernel.sysfs.connectors {
                    c.edid = None;
                }
            }
            kernel.read_fails = std::mem::take(&mut kernel.read_fails_after_probe);
            Ok(match kernel.now.connectors[0].status {
                ConnectorStatus::Connected => ProbedStatus::Connected,
                ConnectorStatus::Disconnected => ProbedStatus::Disconnected,
                ConnectorStatus::Unknown => ProbedStatus::Unknown,
            })
        }
    }

    fn at(period: u64) -> u64 {
        period * DISPLAY_WATCH_PERIOD_NS
    }

    /// Monitor 1 is unplugged and monitor 2 is plugged in between two
    /// reads. The `edid` file keeps the EDID of monitor 1, so with no
    /// probe the run never sees monitor 2. With the probe it does.
    #[test]
    fn a_stale_edid_shows_the_new_monitor_only_after_a_probe() {
        let first = vga(ConnectorStatus::Connected, Some(edid(1)));
        let before = identity(&first);
        let after = identity(&vga(ConnectorStatus::Connected, Some(edid(2))));
        let run = |with_probe: bool| {
            let kernel = FakeKernel::new(first.clone());
            let probe = with_probe.then(|| kernel.probe());
            let mut watcher = Watcher::new(None, "VGA-1".to_owned(), probe, kernel.reader());
            let mut filter = ReplugFilter::default();
            let mut seen = Vec::new();
            // The monitor of the run, which the frame thread changes at
            // another monitor.
            let mut current = before.clone();
            let mut take = |watcher: &mut Watcher<_>, period: u64| {
                if let Some(read) = watcher.step(at(period)) {
                    let found = filter.take(&read, None, "VGA-1", None, &current);
                    if let Seen::Another(d) = &found {
                        current = d.identity();
                    }
                    seen.push(found);
                }
            };
            take(&mut watcher, 0);
            kernel.hot_plug(vga(ConnectorStatus::Disconnected, None));
            take(&mut watcher, 1);
            kernel.hot_plug(vga(ConnectorStatus::Connected, Some(edid(2))));
            for period in 2..10 {
                take(&mut watcher, period);
            }
            (seen, kernel.calls())
        };
        let (seen, calls) = run(false);
        assert_eq!(calls, 0);
        assert!(
            !seen.iter().any(|s| matches!(s, Seen::Another(_))),
            "the sysfs view alone: {seen:?}"
        );
        let (seen, calls) = run(true);
        assert_eq!(calls, 1, "one probe after the plug settles");
        let found: Vec<String> = seen
            .iter()
            .filter_map(|s| match s {
                Seen::Another(d) => Some(d.identity()),
                _ => None,
            })
            .collect();
        assert_eq!(found, vec![after], "{seen:?}");
    }

    /// The frame thread on the reads of `watcher` from `period` to `end`:
    /// what the filter saw, from the monitor of the run `current`, which
    /// changes at another monitor.
    fn seen_from(
        watcher: &mut Watcher<impl FnMut() -> Option<Platform>>,
        filter: &mut ReplugFilter,
        current: &mut String,
        periods: std::ops::Range<u64>,
    ) -> Vec<(u8, Seen)> {
        let mut seen = Vec::new();
        for period in periods {
            if let Some(read) = watcher.step(at(period)) {
                let found = filter.take(&read, None, "VGA-1", None, current);
                if let Seen::Another(d) = &found {
                    *current = d.identity();
                }
                seen.push((read.in_a_row, found));
            }
        }
        seen
    }

    /// A CRT with an EDID is unplugged and plugged in again, and the DDC
    /// read of the first probe after the plug fails. The probe at the
    /// disconnect cleared the EDID, so the `edid` file stays empty until a
    /// probe reads it: the watch probes again, and the run keeps the
    /// monitor and its settings.
    #[test]
    fn a_replugged_crt_whose_first_probe_has_no_edid_keeps_its_monitor() {
        let first = vga(ConnectorStatus::Connected, Some(edid(1)));
        let kernel = FakeKernel::new(first.clone());
        let mut watcher = Watcher::new(
            None,
            "VGA-1".to_owned(),
            Some(kernel.probe()),
            kernel.reader(),
        );
        let mut filter = ReplugFilter::default();
        let mut current = identity(&first);
        seen_from(&mut watcher, &mut filter, &mut current, 0..1);
        kernel.hot_plug(vga(ConnectorStatus::Disconnected, None));
        seen_from(&mut watcher, &mut filter, &mut current, 1..3);
        assert_eq!(kernel.calls(), 1, "the probe at the disconnect");
        kernel.late_ddc(1);
        kernel.hot_plug(first.clone());
        let seen = seen_from(&mut watcher, &mut filter, &mut current, 3..15);
        assert!(
            !seen.iter().any(|(_, s)| matches!(s, Seen::Another(_))),
            "{seen:?}"
        );
        assert_eq!(current, identity(&first));
        assert_eq!(kernel.calls(), 3, "the probe after the plug and one more");
    }

    /// A monitor with no EDID takes the place of one with an EDID: the
    /// probes after the plug stop at [`PROBE_EDID_RETRIES`], before the
    /// read that makes the change count, and the change counts at
    /// [`AGREEING_READS_NO_EDID`] reads, as with no probe.
    #[test]
    fn the_probes_for_a_missing_edid_stop_at_the_limit() {
        let first = vga(ConnectorStatus::Connected, Some(edid(1)));
        let kernel = FakeKernel::new(first.clone());
        let mut watcher = Watcher::new(
            None,
            "VGA-1".to_owned(),
            Some(kernel.probe()),
            kernel.reader(),
        );
        let mut filter = ReplugFilter::default();
        let mut current = identity(&first);
        seen_from(&mut watcher, &mut filter, &mut current, 0..1);
        kernel.hot_plug(vga(ConnectorStatus::Disconnected, None));
        seen_from(&mut watcher, &mut filter, &mut current, 1..3);
        kernel.hot_plug(vga(ConnectorStatus::Connected, None));
        let seen = seen_from(&mut watcher, &mut filter, &mut current, 3..30);
        let another: Vec<u8> = seen
            .iter()
            .filter(|(_, s)| matches!(s, Seen::Another(_)))
            .map(|(in_a_row, _)| *in_a_row)
            .collect();
        assert_eq!(another, vec![AGREEING_READS_NO_EDID], "{seen:?}");
        assert_eq!(current, NO_EDID_IDENTITY);
        assert_eq!(
            kernel.calls(),
            2 + u32::from(PROBE_EDID_RETRIES),
            "the probe at the disconnect, the probe after the plug, the retries"
        );
    }

    /// The read after a probe carries its result, and the read that sees
    /// the change carries none.
    #[test]
    fn the_read_after_a_probe_carries_its_result() {
        let kernel = FakeKernel::new(vga(ConnectorStatus::Connected, Some(edid(1))));
        let mut watcher = Watcher::new(
            None,
            "VGA-1".to_owned(),
            Some(kernel.probe()),
            kernel.reader(),
        );
        assert_eq!(watcher.step(at(0)).and_then(|r| r.probe), None);
        kernel.hot_plug(vga(ConnectorStatus::Disconnected, None));
        assert_eq!(watcher.step(at(1)).and_then(|r| r.probe), None);
        let read = watcher.step(at(2)).expect("a read");
        assert_eq!(read.probe, Some(Ok(ProbedStatus::Disconnected)));
        assert_eq!(
            read.platform.connectors[0].edid, None,
            "the probe of a disconnected connector clears its EDID"
        );
    }

    /// A probe that fails leaves the sysfs view, says why, and is tried
    /// again at the next change.
    #[test]
    fn a_failed_probe_keeps_the_read_and_tries_again_at_the_next_change() {
        let kernel = FakeKernel::new(vga(ConnectorStatus::Connected, Some(edid(1))));
        let mut watcher = Watcher::new(
            None,
            "VGA-1".to_owned(),
            Some(kernel.probe()),
            kernel.reader(),
        );
        watcher.step(at(0));
        let failed = ProbeError::Failed {
            connector: "VGA-1".to_owned(),
            reason: "Interrupted system call (os error 4)".to_owned(),
        };
        kernel.fail_with(Some(failed.clone()));
        kernel.hot_plug(vga(ConnectorStatus::Connected, Some(edid(2))));
        kernel.hot_plug(vga(ConnectorStatus::Unknown, Some(edid(2))));
        watcher.step(at(1));
        let read = watcher.step(at(2)).expect("a read");
        assert_eq!(read.probe, Some(Err(failed)));
        assert_eq!(
            read.platform.connectors[0].edid,
            Some(edid(1)),
            "the view of the last probe"
        );
        for period in 3..6 {
            assert!(
                watcher.step(at(period)).is_none_or(|r| r.probe.is_none()),
                "one probe for one change"
            );
        }
        assert_eq!(kernel.calls(), 1);
        kernel.fail_with(None);
        kernel.hot_plug(vga(ConnectorStatus::Connected, Some(edid(2))));
        watcher.step(at(6));
        let read = watcher.step(at(7)).expect("a read");
        assert_eq!(read.probe, Some(Ok(ProbedStatus::Connected)));
        assert_eq!(read.platform.connectors[0].edid, Some(edid(2)));
    }

    /// A probe that works and a sysfs read after it that fails: the read
    /// before the probe goes with the result, the burst ends, and the
    /// status that the probe gave is the new base, so the same change gets
    /// no second probe.
    #[test]
    fn a_failed_read_after_a_probe_keeps_the_read_and_probes_once() {
        let kernel = FakeKernel::new(vga(ConnectorStatus::Connected, Some(edid(1))));
        let mut watcher = Watcher::new(
            None,
            "VGA-1".to_owned(),
            Some(kernel.probe()),
            kernel.reader(),
        );
        watcher.step(at(0));
        kernel.hot_plug(vga(ConnectorStatus::Unknown, Some(edid(2))));
        kernel.change_unseen(vga(ConnectorStatus::Connected, Some(edid(2))));
        kernel.fail_read_after_probe();
        watcher.step(at(1));
        let read = watcher.step(at(2)).expect("a read");
        assert_eq!(read.probe, Some(Ok(ProbedStatus::Connected)));
        assert_eq!(
            read.platform.connectors[0].status,
            ConnectorStatus::Unknown,
            "the read before the probe"
        );
        assert_eq!(read.platform.connectors[0].edid, Some(edid(1)));
        for period in 3..10 {
            if let Some(read) = watcher.step(at(period)) {
                assert_eq!(read.probe, None, "period {period}");
            }
        }
        assert_eq!(kernel.calls(), 1, "one probe for one change");
    }

    /// After `gone`, a probe can never work again: a later change gets no
    /// probe, and the run keeps the sysfs view.
    fn no_probe_after(gone: ProbeError) {
        let kernel = FakeKernel::new(vga(ConnectorStatus::Connected, Some(edid(1))));
        let mut watcher = Watcher::new(
            None,
            "VGA-1".to_owned(),
            Some(kernel.probe()),
            kernel.reader(),
        );
        watcher.step(at(0));
        kernel.fail_with(Some(gone.clone()));
        kernel.hot_plug(vga(ConnectorStatus::Disconnected, None));
        watcher.step(at(1));
        let read = watcher.step(at(2)).expect("a read");
        assert_eq!(read.probe, Some(Err(gone)));
        kernel.fail_with(None);
        kernel.hot_plug(vga(ConnectorStatus::Connected, Some(edid(2))));
        for period in 3..10 {
            if let Some(read) = watcher.step(at(period)) {
                assert_eq!(read.probe, None);
            }
        }
        assert_eq!(kernel.calls(), 1);
    }

    #[test]
    fn a_connector_that_is_gone_gets_no_more_probes() {
        no_probe_after(ProbeError::ConnectorGone {
            connector: "VGA-1".to_owned(),
            errno: neptron_kms::ERRNO_NO_ENTRY,
        });
    }

    #[test]
    fn a_device_that_is_gone_gets_no_more_probes() {
        no_probe_after(ProbeError::DeviceGone {
            connector: "VGA-1".to_owned(),
            errno: neptron_kms::ERRNO_NO_DEVICE,
        });
    }

    /// A read with the result of a probe goes to the frame thread even
    /// when [`AGREEING_READS_NO_EDID`] reads agreed before it.
    #[test]
    fn a_read_after_a_probe_always_goes() {
        let one = vga(ConnectorStatus::Connected, Some(edid(1)));
        let mut dedupe = Dedupe::new(None, "VGA-1".to_owned());
        for _ in 0..AGREEING_READS_NO_EDID {
            assert!(dedupe.next(one.clone(), None).is_some());
        }
        assert_eq!(dedupe.next(one.clone(), None), None);
        let read = dedupe
            .next(one, Some(Ok(ProbedStatus::Connected)))
            .expect("the read after a probe");
        assert_eq!(read.in_a_row, AGREEING_READS_NO_EDID);
    }

    /// A read with the result of a probe that the frame thread did not
    /// take: the result goes with the next read, once.
    #[test]
    fn the_result_of_a_probe_in_a_dropped_read_goes_with_the_next_read() {
        let one = vga(ConnectorStatus::Connected, Some(edid(1)));
        let mut dedupe = Dedupe::new(None, "VGA-1".to_owned());
        let failed = ProbeError::Failed {
            connector: "VGA-1".to_owned(),
            reason: "Interrupted system call (os error 4)".to_owned(),
        };
        let dropped = dedupe
            .next(one.clone(), Some(Err(failed.clone())))
            .expect("the read after a probe");
        dedupe.dropped(dropped);
        let next = dedupe.next(one.clone(), None).expect("the next read");
        assert_eq!(next.probe, Some(Err(failed)));
        assert_eq!(next.in_a_row, 1);
        assert_eq!(
            dedupe.next(one, None).and_then(|r| r.probe),
            None,
            "said once"
        );
    }

    /// A dropped read with no probe does not clear the result of a probe
    /// that waits for a read.
    #[test]
    fn a_dropped_read_with_no_probe_keeps_the_waiting_result() {
        let one = vga(ConnectorStatus::Connected, Some(edid(1)));
        let mut dedupe = Dedupe::new(None, "VGA-1".to_owned());
        let first = dedupe
            .next(one.clone(), Some(Ok(ProbedStatus::Connected)))
            .expect("a read");
        dedupe.dropped(first);
        let second = dedupe.next(one.clone(), None).expect("a read");
        assert_eq!(second.probe, Some(Ok(ProbedStatus::Connected)));
        dedupe.dropped(second);
        let third = dedupe.next(one, None).expect("a read");
        assert_eq!(third.probe, Some(Ok(ProbedStatus::Connected)));
    }

    /// The thread takes the time of each request: a change that holds
    /// for the settle time gets a probe, and the drop joins the thread.
    #[test]
    fn the_thread_probes_at_the_time_of_the_request() {
        let kernel = FakeKernel::new(vga(ConnectorStatus::Connected, Some(edid(1))));
        let watch = DisplayWatch::with_reader(
            None,
            "VGA-1".to_owned(),
            Some(kernel.probe()),
            kernel.reader(),
        )
        .expect("the thread");
        let next = |period: u64| {
            watch.request(at(period));
            watch
                .results
                .recv_timeout(THREAD_WAIT_MAX)
                .expect("the thread reads")
        };
        assert_eq!(next(0).probe, None);
        kernel.hot_plug(vga(ConnectorStatus::Disconnected, None));
        assert_eq!(next(1).probe, None);
        assert_eq!(next(2).probe, Some(Ok(ProbedStatus::Disconnected)));
        drop(watch);
        assert_eq!(kernel.calls(), 1);
    }

    /// A KVM switch: the monitor changes and the status stays
    /// `connected`. The recovery probes at once and reads the new EDID.
    #[test]
    fn the_recovery_probes_with_no_change_of_the_status() {
        let kernel = FakeKernel::new(vga(ConnectorStatus::Connected, Some(edid(1))));
        let mut watcher = Watcher::new(
            None,
            "VGA-1".to_owned(),
            Some(kernel.probe()),
            kernel.reader(),
        );
        watcher.step(at(0));
        kernel.change_unseen(vga(ConnectorStatus::Connected, Some(edid(2))));
        assert!(watcher.step(at(1)).is_none_or(|r| r.probe.is_none()));
        let answer = watcher.recover(at(2), 0).expect("an answer");
        assert_eq!(answer.asked_ns, at(2));
        assert_eq!(answer.probe, Some(Ok(ProbedStatus::Connected)));
        assert_eq!(
            answer.platform.map(|p| p.connectors[0].edid.clone()),
            Some(Some(edid(2)))
        );
    }

    /// The recovery comes in a burst that has not settled: it probes at
    /// once, and the burst ends, so the same change gets no second probe.
    #[test]
    fn the_recovery_does_not_wait_for_a_burst() {
        let kernel = FakeKernel::new(vga(ConnectorStatus::Connected, Some(edid(1))));
        let mut watcher = Watcher::new(
            None,
            "VGA-1".to_owned(),
            Some(kernel.probe()),
            kernel.reader(),
        );
        watcher.step(at(0));
        kernel.hot_plug(vga(ConnectorStatus::Disconnected, None));
        watcher.step(at(1));
        kernel.hot_plug(vga(ConnectorStatus::Connected, Some(edid(2))));
        watcher.step(at(1) + PROBE_SETTLE_NS / 2);
        assert_eq!(kernel.calls(), 0, "the burst has not settled");
        let answer = watcher
            .recover(at(1) + PROBE_SETTLE_NS / 2 + 1, 0)
            .expect("an answer");
        assert_eq!(answer.probe, Some(Ok(ProbedStatus::Connected)));
        assert_eq!(kernel.calls(), 1);
        for period in 2..10 {
            if let Some(read) = watcher.step(at(period)) {
                assert_eq!(read.probe, None, "period {period}");
            }
        }
        assert_eq!(kernel.calls(), 1, "one probe for one change");
    }

    /// A probe that fails at the recovery leaves the burst: the change
    /// gets its probe when it settles.
    #[test]
    fn a_failed_probe_at_the_recovery_keeps_the_burst() {
        let kernel = FakeKernel::new(vga(ConnectorStatus::Connected, Some(edid(1))));
        let mut watcher = Watcher::new(
            None,
            "VGA-1".to_owned(),
            Some(kernel.probe()),
            kernel.reader(),
        );
        watcher.step(at(0));
        kernel.hot_plug(vga(ConnectorStatus::Connected, Some(edid(2))));
        kernel.hot_plug(vga(ConnectorStatus::Unknown, Some(edid(2))));
        watcher.step(at(1));
        let failed = ProbeError::Failed {
            connector: "VGA-1".to_owned(),
            reason: "Interrupted system call (os error 4)".to_owned(),
        };
        kernel.fail_with(Some(failed.clone()));
        let answer = watcher.recover(at(1) + 1, 0).expect("an answer");
        assert_eq!(answer.probe, Some(Err(failed)));
        assert_eq!(
            answer.platform.map(|p| p.connectors[0].edid.clone()),
            Some(Some(edid(1))),
            "the view of the last probe"
        );
        kernel.fail_with(None);
        let read = watcher.step(at(2)).expect("a read");
        assert_eq!(read.probe, Some(Ok(ProbedStatus::Unknown)));
        assert_eq!(kernel.calls(), 2);
    }

    /// The thread answers the recovery in time, also when it is in a read
    /// as the recovery asks; a second request before the thread took the
    /// first is busy.
    #[test]
    fn the_thread_answers_the_recovery_after_the_read_in_work() {
        let kernel = FakeKernel::new(vga(ConnectorStatus::Connected, Some(edid(1))));
        let (started, calls) = mpsc::channel();
        let (go, gate) = mpsc::channel::<()>();
        let mut read = kernel.reader();
        let watch =
            DisplayWatch::with_reader(None, "VGA-1".to_owned(), Some(kernel.probe()), move || {
                // The test waits for this message, and the reader for the
                // test; a closed channel only ends the wait.
                let _ = started.send(());
                let _ = gate.recv_timeout(THREAD_WAIT_MAX);
                read()
            })
            .expect("the thread");
        watch.request(at(0));
        calls
            .recv_timeout(THREAD_WAIT_MAX)
            .expect("the thread reads");
        kernel.change_unseen(vga(ConnectorStatus::Connected, Some(edid(2))));
        let ask = watch.ask_recovery(at(1)).expect("the request goes");
        assert_eq!(watch.ask_recovery(at(1) + 1), Err(Fallback::Busy));
        // The read in work, the read of the recovery, and the read of the
        // request that woke the thread.
        for _ in 0..3 {
            go.send(()).expect("the reader waits");
        }
        let answer = watch.wait_recovery(&ask).expect("an answer");
        assert_eq!(
            ask.take(Some(answer)),
            RecoveryView::Watch {
                platform: vga(ConnectorStatus::Connected, Some(edid(2))),
                probe: Some(Ok(ProbedStatus::Connected)),
            }
        );
        drop(watch);
        assert_eq!(kernel.calls(), 1);
    }

    /// A request of the recovery that the frame thread has given up on
    /// gets no probe and no answer; one at the limit still does.
    #[test]
    fn a_request_given_up_on_gets_no_probe() {
        let kernel = FakeKernel::new(vga(ConnectorStatus::Connected, Some(edid(1))));
        let mut watcher = Watcher::new(
            None,
            "VGA-1".to_owned(),
            Some(kernel.probe()),
            kernel.reader(),
        );
        watcher.step(at(0));
        assert_eq!(watcher.recover(at(1), RECOVERY_PROBE_WAIT_NS + 1), None);
        assert_eq!(kernel.calls(), 0);
        assert!(watcher.recover(at(2), RECOVERY_PROBE_WAIT_NS).is_some());
        assert_eq!(kernel.calls(), 1);
    }

    /// The reader of a test thread that waits for the test at each call,
    /// and tells it when it starts.
    fn gated_reader(
        kernel: &FakeKernel,
    ) -> (
        impl FnMut() -> Option<Platform> + Send + 'static,
        Receiver<()>,
        mpsc::Sender<()>,
    ) {
        let (started, calls) = mpsc::channel();
        let (go, gate) = mpsc::channel::<()>();
        let mut read = kernel.reader();
        let reader = move || {
            // The test waits for this message, and the reader for the
            // test; a closed channel only ends the wait.
            let _ = started.send(());
            let _ = gate.recv_timeout(THREAD_WAIT_MAX);
            read()
        };
        (reader, calls, go)
    }

    /// The answer to a request that the frame thread gave up on comes
    /// after the drain of the next request: the wait skips it and takes
    /// the answer to its own request. With no answer in the limit, the
    /// wait gives none.
    #[test]
    fn the_wait_takes_the_answer_to_its_own_request() {
        let kernel = FakeKernel::new(vga(ConnectorStatus::Connected, Some(edid(1))));
        let (reader, calls, go) = gated_reader(&kernel);
        let watch =
            DisplayWatch::with_reader(None, "VGA-1".to_owned(), Some(kernel.probe()), reader)
                .expect("the thread");
        let next_call = || {
            calls
                .recv_timeout(THREAD_WAIT_MAX)
                .expect("the thread reads");
        };
        let first = watch.ask_recovery(at(1)).expect("the request goes");
        // The thread is in the read after the probe of the first request.
        next_call();
        assert_eq!(
            watch.wait_recovery_for(&first, Duration::from_millis(1)),
            None,
            "no answer in the limit"
        );
        kernel.change_unseen(vga(ConnectorStatus::Connected, Some(edid(2))));
        let second = watch.ask_recovery(at(2)).expect("the request goes");
        // The first answer, the read of its wake, the second answer and
        // the read of its wake.
        for _ in 0..4 {
            go.send(()).expect("the reader waits");
        }
        let answer = watch.wait_recovery(&second).expect("an answer");
        assert_eq!(answer.asked_ns, at(2));
        assert_eq!(
            answer.platform.map(|p| p.connectors[0].edid.clone()),
            Some(Some(edid(2)))
        );
    }

    #[test]
    fn a_watch_that_has_ended_gives_no_answer() {
        let mut watch =
            DisplayWatch::with_reader(None, "VGA-1".to_owned(), None, || None).expect("the thread");
        watch.requests = None;
        if let Some(thread) = watch.thread.take() {
            thread.join().expect("the thread ends");
        }
        assert_eq!(watch.ask_recovery(at(1)), Err(Fallback::Ended));
    }

    /// Two cards with an `HDMI-A-1` each: the run drives the one of
    /// `card1`.
    fn two_cards(card0: Option<Vec<u8>>, card1: Option<Vec<u8>>) -> Platform {
        let on = |card: &str, edid: Option<Vec<u8>>| Connector {
            card: card.to_owned(),
            ..connector("HDMI-A-1", ConnectorStatus::Connected, edid)
        };
        platform(vec![on("card0", card0), on("card1", card1)])
    }

    #[test]
    fn a_change_on_another_card_with_the_same_name_tells_nothing() {
        let before = Detected::of_on(
            &two_cards(None, Some(edid(1))),
            Some("card1"),
            "HDMI-A-1",
            None,
        )
        .identity();
        let mut filter = ReplugFilter::default();
        let other_card = two_cards(Some(edid(5)), Some(edid(1)));
        for in_a_row in 1..=AGREEING_READS_NO_EDID {
            assert_eq!(
                filter.take(
                    &read(other_card.clone(), in_a_row),
                    Some("card1"),
                    "HDMI-A-1",
                    None,
                    &before
                ),
                Seen::Nothing,
                "the monitor of card0 is not the driven one"
            );
        }
        let swapped = two_cards(Some(edid(5)), Some(edid(2)));
        assert!(matches!(
            filter.take(
                &read(swapped, AGREEING_READS),
                Some("card1"),
                "HDMI-A-1",
                None,
                &before
            ),
            Seen::Another(_)
        ));
        let mut card1_off = two_cards(Some(edid(5)), None);
        card1_off.connectors[1].status = ConnectorStatus::Disconnected;
        assert_eq!(
            ReplugFilter::default().take(
                &read(card1_off, 1),
                Some("card1"),
                "HDMI-A-1",
                None,
                &before
            ),
            Seen::Disconnected
        );
    }

    #[test]
    fn the_thread_counts_the_connector_of_its_own_card() {
        let mut dedupe = Dedupe::new(Some("card1".to_owned()), "HDMI-A-1".to_owned());
        let first = two_cards(Some(edid(5)), Some(edid(1)));
        let card0_changed = two_cards(Some(edid(6)), Some(edid(1)));
        assert_eq!(dedupe.next(first, None).map(|r| r.in_a_row), Some(1));
        assert_eq!(
            dedupe.next(card0_changed, None).map(|r| r.in_a_row),
            Some(2),
            "a change on card0 does not reset the count"
        );
    }
}
