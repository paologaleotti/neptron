//! The watch for another monitor during a run.
//!
//! A thread of its own reads the DRM connectors under sysfs when the frame
//! thread asks. It sends a read when the driven connector differs from the
//! read before, and again for each next read that agrees with it, up to
//! [`AGREEING_READS_NO_EDID`] reads in a row. The frame thread asks once per [`DISPLAY_WATCH_PERIOD_NS`] of its clock,
//! takes a read with no wait, and decides in pure code ([`ReplugFilter`])
//! whether the monitor on the driven connector changed.

use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::thread::{self, JoinHandle};

use neptron_platform::{Connector, ConnectorStatus, Platform};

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

/// One read of the connectors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchRead {
    /// What the read found.
    pub platform: Platform,
    /// How many reads in a row found the same driven connector, up to
    /// [`AGREEING_READS_NO_EDID`].
    pub in_a_row: u8,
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
    /// disconnect in between: the run keeps its monitor.
    EdidLost,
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
}

impl ReplugFilter {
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
        let detected = Detected::of_on(&read.platform, card, output, subconnector);
        let identity = detected.identity();
        if identity == seen {
            self.disconnected = false;
            return Seen::Nothing;
        }
        let edid_lost = identity == NO_EDID_IDENTITY && seen != NO_EDID_IDENTITY;
        if edid_lost && !self.disconnected {
            // Said once, at the count where another EDID would count.
            return if read.in_a_row == AGREEING_READS {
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
        Seen::Another(Box::new(detected))
    }
}

/// The thread that reads the connectors when the frame thread asks. Drop
/// ends the thread and joins it: a read is a few small sysfs files, so the
/// join does not wait long.
#[derive(Debug)]
pub struct DisplayWatch {
    requests: Option<SyncSender<()>>,
    results: Receiver<WatchRead>,
    thread: Option<JoinHandle<()>>,
}

impl DisplayWatch {
    /// Starts the thread for the sysfs root `sysfs` and the driven
    /// connector `output` of `card`.
    ///
    /// # Errors
    ///
    /// The error of the thread start.
    pub fn start(sysfs: PathBuf, card: Option<String>, output: String) -> io::Result<Self> {
        Self::with_reader(card, output, move || neptron_platform::detect(&sysfs).ok())
    }

    /// Starts the thread with `read`, which reads the connectors, or gives
    /// `None` when the read fails.
    fn with_reader(
        card: Option<String>,
        output: String,
        read: impl FnMut() -> Option<Platform> + Send + 'static,
    ) -> io::Result<Self> {
        let (requests, asked) = mpsc::sync_channel(1);
        let (sender, results) = mpsc::sync_channel(1);
        let dedupe = Dedupe::new(card, output);
        let thread = thread::Builder::new()
            .name("display-watch".to_owned())
            .spawn(move || watch(read, dedupe, &asked, &sender))?;
        Ok(Self {
            requests: Some(requests),
            results,
            thread: Some(thread),
        })
    }

    /// Asks for a read. It never waits: when a request waits already, this
    /// one merges with it.
    pub fn request(&self) {
        if let Some(requests) = &self.requests {
            // Full: a read is asked for already. Disconnected: the thread
            // has ended, and the run keeps its monitor.
            let _ = requests.try_send(());
        }
    }

    /// A read that the thread sent, when one came. It never waits.
    pub fn poll(&self) -> Option<WatchRead> {
        // Empty: no new read. Disconnected: the thread has ended, and the
        // run keeps its monitor.
        self.results.try_recv().ok()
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

/// Which reads the thread sends: a read whose driven connector differs
/// from the one before, and each next read that agrees, up to
/// [`AGREEING_READS_NO_EDID`] in a row. Only the driven connector counts,
/// so another connector that changes does not start the count again.
#[derive(Debug)]
struct Dedupe {
    card: Option<String>,
    output: String,
    /// The driven connector of the last read; `Some(None)` when the read
    /// had no such connector.
    last: Option<Option<Connector>>,
    in_a_row: u8,
}

impl Dedupe {
    fn new(card: Option<String>, output: String) -> Self {
        Self {
            card,
            output,
            last: None,
            in_a_row: 0,
        }
    }

    /// The read to send for `platform`, if any.
    fn next(&mut self, platform: Platform) -> Option<WatchRead> {
        let driven = platform
            .connector(self.card.as_deref(), &self.output)
            .cloned();
        if self.last.as_ref() == Some(&driven) {
            if self.in_a_row >= AGREEING_READS_NO_EDID {
                return None;
            }
            self.in_a_row += 1;
        } else {
            self.last = Some(driven);
            self.in_a_row = 1;
        }
        Some(WatchRead {
            platform,
            in_a_row: self.in_a_row,
        })
    }

    /// The frame thread did not take the read before, so the last read
    /// was dropped: the next read counts from one again.
    fn dropped(&mut self) {
        self.last = None;
        self.in_a_row = 0;
    }
}

/// The loop of the thread: one read for each request. A read that fails
/// sends nothing: a desktop or a test has no DRM class, and the blind
/// recovery reads again on its own.
fn watch(
    mut read: impl FnMut() -> Option<Platform>,
    mut dedupe: Dedupe,
    asked: &Receiver<()>,
    sender: &SyncSender<WatchRead>,
) {
    while asked.recv().is_ok() {
        let Some(found) = read().and_then(|platform| dedupe.next(platform)) else {
            continue;
        };
        match sender.try_send(found) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => dedupe.dropped(),
            Err(TrySendError::Disconnected(_)) => return,
        }
    }
}

#[cfg(test)]
mod tests {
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
        WatchRead { platform, in_a_row }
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
            assert_eq!(dedupe.next(one.clone()), Some(read(one.clone(), in_a_row)));
        }
        assert_eq!(dedupe.next(one.clone()), None, "one more read agrees");
        assert_eq!(dedupe.next(two.clone()), Some(read(two.clone(), 1)));
        assert_eq!(dedupe.next(one.clone()), Some(read(one.clone(), 1)));
        dedupe.dropped();
        assert_eq!(
            dedupe.next(one.clone()),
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
        assert_eq!(dedupe.next(with_hdmi.clone()).map(|r| r.in_a_row), Some(1));
        assert_eq!(
            dedupe.next(without_hdmi.clone()).map(|r| r.in_a_row),
            Some(2)
        );
        assert_eq!(dedupe.next(with_hdmi).map(|r| r.in_a_row), Some(3));
        assert_eq!(dedupe.next(without_hdmi).map(|r| r.in_a_row), Some(4));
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
        let watch = DisplayWatch::with_reader(None, "VGA-1".to_owned(), move || {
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

        watch.request();
        next_call();
        release();
        watch.request();
        next_call();
        // The first read waits in the channel: the second finds it full.
        release();
        watch.request();
        next_call();
        assert_eq!(watch.poll(), Some(read(one.clone(), 1)));
        assert_eq!(watch.poll(), None, "the second read was dropped");
        release();
        watch.request();
        next_call();
        assert_eq!(
            watch.poll(),
            Some(read(one.clone(), 1)),
            "after a drop the read comes again, from one"
        );
        release();
        watch.request();
        next_call();
        assert_eq!(watch.poll(), Some(read(one, 2)));
        release();
        drop(watch);
        assert!(
            matches!(calls.try_recv(), Err(mpsc::TryRecvError::Disconnected)),
            "the thread ended and dropped its reader"
        );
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
        assert_eq!(dedupe.next(first).map(|r| r.in_a_row), Some(1));
        assert_eq!(
            dedupe.next(card0_changed).map(|r| r.in_a_row),
            Some(2),
            "a change on card0 does not reset the count"
        );
    }
}
