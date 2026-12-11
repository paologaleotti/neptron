//! Calls of the core that find no lent state: from a thread of the core,
//! outside a call of the host, or nested in another callback. A callback
//! copies the plain values of such a call into a message and sends it over
//! a bounded channel, or marks a refused call in a table of atomics. The
//! frame thread drains both before and after `retro_run` and gives each
//! message to the state, through the code of a call on its own thread.
//! `docs/spec/core-threads.md` is the specification.
//!
//! The channels and the tables are process globals because the callbacks
//! carry no user pointer, and one core runs per process.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

use crate::log::LOG_TEXT_MAX_BYTES;
use crate::state::{CoreAvInfo, State};

/// The most AV info and geometry calls of other threads that wait for the
/// frame thread.
pub const FOREIGN_EVENT_CAPACITY: usize = 16;
/// The most log lines and messages of other threads that wait for the
/// frame thread.
pub const FOREIGN_NOTE_CAPACITY: usize = 64;
/// The longest text of a log line or a message of another thread, in
/// bytes: the limit of a log record on the frame thread, so both paths
/// keep the same text. A longer text is cut.
pub const FOREIGN_TEXT_MAX_BYTES: usize = LOG_TEXT_MAX_BYTES;
/// The most environment command numbers that get their one refusal line.
pub const FOREIGN_REFUSAL_COMMANDS: usize = 16;

/// A call of another thread that changes the geometry or the timing, with
/// its place in the order of such calls of every thread
/// ([`next_sequence`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ForeignEvent {
    sequence: u64,
    change: Change,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Change {
    /// `SET_SYSTEM_AV_INFO`.
    AvInfo(CoreAvInfo),
    /// `SET_GEOMETRY`: the base size and the aspect.
    Geometry {
        width: u32,
        height: u32,
        aspect: f32,
    },
}

/// A callback that the host refuses outside its calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Callback {
    Video,
    Audio,
    Input,
}

/// A log line or a message of another thread.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ForeignNote {
    kind: NoteKind,
    text: ForeignText,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NoteKind {
    /// A line of the log interface, with its `retro_log_level`.
    Log { level: u32 },
    /// `SET_MESSAGE`.
    Message { frames: u32 },
}

/// A text of at most [`FOREIGN_TEXT_MAX_BYTES`], in a fixed array, so a
/// message needs no allocation.
#[derive(Debug, Clone, Copy)]
struct ForeignText {
    len: usize,
    bytes: [u8; FOREIGN_TEXT_MAX_BYTES],
}

impl ForeignEvent {
    /// `SET_SYSTEM_AV_INFO`, placed in the order now.
    pub(crate) fn av_info(av: CoreAvInfo) -> Self {
        Self {
            sequence: next_sequence(),
            change: Change::AvInfo(av),
        }
    }

    /// `SET_GEOMETRY`, placed in the order now.
    pub(crate) fn geometry(width: u32, height: u32, aspect: f32) -> Self {
        Self {
            sequence: next_sequence(),
            change: Change::Geometry {
                width,
                height,
                aspect,
            },
        }
    }
}

impl ForeignNote {
    /// A line of the log interface, with its `retro_log_level`.
    pub(crate) fn log(level: u32, text: &[u8]) -> Self {
        Self {
            kind: NoteKind::Log { level },
            text: ForeignText::cut(text),
        }
    }

    /// `SET_MESSAGE`.
    pub(crate) fn message(frames: u32, text: &[u8]) -> Self {
        Self {
            kind: NoteKind::Message { frames },
            text: ForeignText::cut(text),
        }
    }
}

impl ForeignText {
    const EMPTY: Self = Self {
        len: 0,
        bytes: [0; FOREIGN_TEXT_MAX_BYTES],
    };

    /// The first [`FOREIGN_TEXT_MAX_BYTES`] of `text`. A cut inside a UTF-8
    /// character steps back to its start; a character has at most three
    /// continuation bytes, so text that is not UTF-8 loses at most three.
    fn cut(text: &[u8]) -> Self {
        let mut len = text.len().min(FOREIGN_TEXT_MAX_BYTES);
        let floor = len.saturating_sub(3);
        while len > floor && text.get(len).is_some_and(|b| b & 0xC0 == 0x80) {
            len -= 1;
        }
        let mut out = Self::EMPTY;
        if let (Some(to), Some(from)) = (out.bytes.get_mut(..len), text.get(..len)) {
            to.copy_from_slice(from);
            out.len = len;
        }
        out
    }

    fn bytes(&self) -> &[u8] {
        self.bytes.get(..self.len).unwrap_or_default()
    }
}

impl Callback {
    const ALL: [Callback; 3] = [Callback::Video, Callback::Audio, Callback::Input];

    fn name(self) -> &'static str {
        match self {
            Callback::Video => "video_refresh",
            Callback::Audio => "audio_sample",
            Callback::Input => "input_state",
        }
    }

    fn refusal(self) -> &'static AtomicU8 {
        match self {
            Callback::Video => &VIDEO_REFUSAL,
            Callback::Audio => &AUDIO_REFUSAL,
            Callback::Input => &INPUT_REFUSAL,
        }
    }
}

/// The sending ends of the two channels, for every thread: the events
/// never wait behind a noisy log.
struct Senders {
    events: SyncSender<ForeignEvent>,
    notes: SyncSender<ForeignNote>,
}

/// The receiving ends of the two channels. The host owns them, and it is
/// `!Send`, so only the frame thread receives, with no lock.
#[derive(Debug)]
pub(crate) struct Queues {
    events: Receiver<ForeignEvent>,
    notes: Receiver<ForeignNote>,
}

static SENDERS: OnceLock<Senders> = OnceLock::new();
static SEQUENCE: AtomicU64 = AtomicU64::new(1);
static DROPPED_EVENTS: AtomicUsize = AtomicUsize::new(0);
static DROPPED_NOTES: AtomicUsize = AtomicUsize::new(0);
/// A full event queue dropped an event: the drain reads the AV info of the
/// core again, since the dropped one may hold the last rate.
static RESYNC: AtomicBool = AtomicBool::new(false);

/// The states of a refusal. A refusal is a mark in a table, not a message,
/// so a full queue never loses its line.
const NOT_SEEN: u8 = 0;
const PENDING: u8 = 1;
const REPORTED: u8 = 2;

static VIDEO_REFUSAL: AtomicU8 = AtomicU8::new(NOT_SEEN);
static AUDIO_REFUSAL: AtomicU8 = AtomicU8::new(NOT_SEEN);
static INPUT_REFUSAL: AtomicU8 = AtomicU8::new(NOT_SEEN);
/// One slot per refused command: the state in the high 32 bits, the
/// command in the low 32. A free slot is 0, which has the state
/// `NOT_SEEN`, so every command number fits.
static COMMAND_REFUSALS: [AtomicU64; FOREIGN_REFUSAL_COMMANDS] =
    [const { AtomicU64::new(0) }; FOREIGN_REFUSAL_COMMANDS];

/// Makes the channels and their buffers, once per process, and gives the
/// receiving ends to the first caller. The host calls it before it gives
/// the core its callbacks; until then a foreign call is dropped. One core
/// runs per process, so a second caller (only a test can make one) gets
/// `None` and drains nothing.
pub(crate) fn install() -> Option<Queues> {
    let mut queues = None;
    let _senders = SENDERS.get_or_init(|| {
        let (events, event_queue) = sync_channel(FOREIGN_EVENT_CAPACITY);
        let (notes, note_queue) = sync_channel(FOREIGN_NOTE_CAPACITY);
        queues = Some(Queues {
            events: event_queue,
            notes: note_queue,
        });
        Senders { events, notes }
    });
    queues
}

/// The next place in the order of the geometry and timing calls of every
/// thread. One atomic counter orders them all.
pub(crate) fn next_sequence() -> u64 {
    // The ordering must stay at least `AcqRel`. `drain_load` clears the
    // resync flag before the host takes `read_sequence` here. A core thread
    // that takes a later number reads the counter after that step, so with
    // acquire and release the clear happens before the flag that the thread
    // sets for a dropped event, and the clear cannot erase it.
    SEQUENCE.fetch_add(1, Ordering::SeqCst)
}

/// Sends an event to the frame thread with no wait. False when the queue
/// is full or not made yet. A full queue counts the event as dropped and
/// asks the next drain for a new read of the AV info.
pub(crate) fn post_event(event: ForeignEvent) -> bool {
    let Some(senders) = SENDERS.get() else {
        return false;
    };
    let sent = senders.events.try_send(event).is_ok();
    if !sent {
        DROPPED_EVENTS.fetch_add(1, Ordering::Relaxed);
        RESYNC.store(true, Ordering::Release);
    }
    sent
}

/// Sends a note to the frame thread with no wait. False when the queue is
/// full (the note is counted as a dropped log record) or not made yet.
pub(crate) fn post_note(note: ForeignNote) -> bool {
    let Some(senders) = SENDERS.get() else {
        return false;
    };
    let sent = senders.notes.try_send(note).is_ok();
    if !sent {
        DROPPED_NOTES.fetch_add(1, Ordering::Relaxed);
    }
    sent
}

/// Marks a refused environment call, once per command number.
pub(crate) fn note_refused_command(cmd: u32) {
    let _first = mark_command(&COMMAND_REFUSALS, cmd);
}

/// Marks a refused callback, once per kind.
pub(crate) fn note_refused_callback(callback: Callback) {
    let _first = mark_pending(callback.refusal());
}

/// Gives the waiting calls to `state`: the events first, then a line for
/// each new refusal, then the notes. Each queue gives at most its
/// capacity, so a thread that sends all the time cannot hold the frame
/// thread. `queues` is `None` for a host that did not get them.
///
/// True when an event was dropped since the last drain: the caller then
/// reads the AV info of the core again.
pub(crate) fn drain(queues: Option<&Queues>, state: &mut State) -> bool {
    if let Some(queues) = queues {
        for event in queues.events.try_iter().take(FOREIGN_EVENT_CAPACITY) {
            apply_event(state, &event);
        }
    }
    report_refusals(state);
    if let Some(queues) = queues {
        apply_notes(state, queues);
    }
    state.count_dropped(
        DROPPED_EVENTS.swap(0, Ordering::Relaxed),
        DROPPED_NOTES.swap(0, Ordering::Relaxed),
    );
    RESYNC.swap(false, Ordering::AcqRel)
}

/// The drain at the end of `retro_load_game`, whether the core took the
/// game or not. The events are discarded: the AV info that the host reads
/// after the load, or the refusal, makes them stale. The refusals and the
/// notes go to the log of the load.
///
/// The refusal marks stay for the process: one core runs per process, and
/// a second `retro_load_game` of the same host follows only a refused load
/// of the same game, so a refusal already reported needs no second line.
pub(crate) fn drain_load(queues: Option<&Queues>, state: &mut State) {
    if let Some(queues) = queues {
        let _discarded = queues
            .events
            .try_iter()
            .take(FOREIGN_EVENT_CAPACITY)
            .count();
    }
    DROPPED_EVENTS.store(0, Ordering::Relaxed);
    RESYNC.store(false, Ordering::Release);
    report_refusals(state);
    if let Some(queues) = queues {
        apply_notes(state, queues);
    }
    state.count_dropped(0, DROPPED_NOTES.swap(0, Ordering::Relaxed));
}

fn apply_event(state: &mut State, event: &ForeignEvent) {
    match event.change {
        Change::AvInfo(av) => state.foreign_av_info(event.sequence, &av),
        Change::Geometry {
            width,
            height,
            aspect,
        } => state.foreign_geometry(event.sequence, width, height, aspect),
    }
}

fn apply_notes(state: &mut State, queues: &Queues) {
    for note in queues.notes.try_iter().take(FOREIGN_NOTE_CAPACITY) {
        match note.kind {
            NoteKind::Log { level } => state.core_log(level, note.text.bytes()),
            NoteKind::Message { frames } => state.message(note.text.bytes(), frames),
        }
    }
}

fn report_refusals(state: &mut State) {
    for callback in Callback::ALL {
        if take_pending(callback.refusal()) {
            state.host_warning(format_args!(
                "{} outside a call of the host ignored",
                callback.name()
            ));
        }
    }
    take_pending_commands(&COMMAND_REFUSALS, |cmd| {
        state.host_warning(format_args!(
            "environment call {cmd:#x} outside a call of the host refused"
        ));
    });
}

/// Turns a mark that was not seen into a pending one. True for that first
/// time; false means the mark is there already.
fn mark_pending(mark: &AtomicU8) -> bool {
    let exchange = mark.compare_exchange(NOT_SEEN, PENDING, Ordering::AcqRel, Ordering::Acquire);
    exchange.is_ok()
}

/// Turns a pending mark into a reported one. True when it was pending.
fn take_pending(mark: &AtomicU8) -> bool {
    let exchange = mark.compare_exchange(PENDING, REPORTED, Ordering::AcqRel, Ordering::Acquire);
    exchange.is_ok()
}

fn slot_value(cmd: u32, status: u8) -> u64 {
    (u64::from(status) << 32) | u64::from(cmd)
}

fn slot_command(value: u64) -> u32 {
    (value & u64::from(u32::MAX)) as u32
}

fn slot_status(value: u64) -> u64 {
    value >> 32
}

/// Marks `cmd` pending the first time it comes here, for up to
/// `table.len()` numbers. True for that first time. Two threads with the
/// same new number: one of them marks it.
fn mark_command(table: &[AtomicU64], cmd: u32) -> bool {
    let pending = slot_value(cmd, PENDING);
    for slot in table {
        match slot.compare_exchange(0, pending, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => return true,
            Err(found) if slot_command(found) == cmd => return false,
            Err(_) => {}
        }
    }
    false
}

/// Calls `report` for each pending command, and marks it reported.
fn take_pending_commands(table: &[AtomicU64], mut report: impl FnMut(u32)) {
    for slot in table {
        let found = slot.load(Ordering::Acquire);
        if slot_status(found) != u64::from(PENDING) {
            continue;
        }
        let cmd = slot_command(found);
        let reported = slot_value(cmd, REPORTED);
        if slot
            .compare_exchange(found, reported, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            report(cmd);
        }
    }
}

// The channels, the marks and the sequence are process globals. Each test
// runs in a process of its own under `cargo nextest`, which
// `cargo xtask test` uses; the tests of the tables use tables of their
// own.
#[cfg(test)]
mod tests {
    use super::*;

    fn table<const N: usize>() -> [AtomicU64; N] {
        [const { AtomicU64::new(0) }; N]
    }

    #[test]
    fn a_short_text_is_kept_whole() {
        assert_eq!(
            ForeignText::cut(b"REIOS: Booting up").bytes(),
            b"REIOS: Booting up"
        );
        assert_eq!(ForeignText::cut(b"").bytes(), b"");
    }

    #[test]
    fn a_long_text_is_cut_on_a_character_boundary() {
        let long = "x".repeat(FOREIGN_TEXT_MAX_BYTES + 10);
        assert_eq!(
            ForeignText::cut(long.as_bytes()).bytes().len(),
            FOREIGN_TEXT_MAX_BYTES
        );
        // A two-byte character across the limit goes whole.
        let mut text = "x".repeat(FOREIGN_TEXT_MAX_BYTES - 1);
        text.push('é');
        let cut = ForeignText::cut(text.as_bytes());
        assert_eq!(cut.bytes().len(), FOREIGN_TEXT_MAX_BYTES - 1);
        assert!(std::str::from_utf8(cut.bytes()).is_ok());
    }

    #[test]
    fn text_that_is_not_utf8_loses_at_most_three_bytes() {
        let bytes = vec![0x80u8; FOREIGN_TEXT_MAX_BYTES + 4];
        assert_eq!(
            ForeignText::cut(&bytes).bytes().len(),
            FOREIGN_TEXT_MAX_BYTES - 3
        );
    }

    #[test]
    fn a_command_is_marked_once_and_reported_once() {
        let marks = table::<2>();
        assert!(mark_command(&marks, 0x46));
        assert!(!mark_command(&marks, 0x46));
        assert!(mark_command(&marks, u32::MAX), "every number fits");
        assert!(!mark_command(&marks, 0x17), "the table is full");
        let mut reported = Vec::new();
        take_pending_commands(&marks, |cmd| reported.push(cmd));
        take_pending_commands(&marks, |cmd| reported.push(cmd));
        assert_eq!(reported, [0x46, u32::MAX]);
        assert!(!mark_command(&marks, 0x46), "a reported command stays");
    }

    #[test]
    fn two_threads_mark_a_command_once() {
        for _ in 0..200 {
            let marks = table::<4>();
            let start = std::sync::Barrier::new(2);
            let mark = || {
                start.wait();
                mark_command(&marks, 9)
            };
            let firsts = std::thread::scope(|s| {
                let a = s.spawn(mark);
                let b = s.spawn(mark);
                [a.join().unwrap(), b.join().unwrap()]
            });
            assert_eq!(firsts.iter().filter(|f| **f).count(), 1);
            let used = marks
                .iter()
                .filter(|m| m.load(Ordering::Relaxed) != 0)
                .count();
            assert_eq!(used, 1, "one slot for the command");
        }
    }

    #[test]
    fn a_refusal_is_reported_once_without_a_channel() {
        note_refused_callback(Callback::Input);
        note_refused_callback(Callback::Input);
        note_refused_command(0x3);
        note_refused_command(0x3);
        let mut state = State::new(c"/bios".to_owned(), c"/saves".to_owned());
        assert!(!drain(None, &mut state));
        drain(None, &mut state);
        let logs: Vec<_> = state.logs().iter().map(|l| l.text.clone()).collect();
        assert_eq!(
            logs,
            [
                "input_state outside a call of the host ignored",
                "environment call 0x3 outside a call of the host refused",
            ]
        );
    }

    #[test]
    fn a_full_event_queue_counts_and_asks_for_a_resync() {
        let queues = install();
        assert!(queues.is_some(), "the first caller gets the queues");
        assert!(install().is_none(), "a second caller gets none");
        let av = CoreAvInfo {
            base_width: 640,
            base_height: 480,
            max_width: 640,
            max_height: 480,
            aspect: 0.0,
            fps: 50.0,
            sample_rate: 44_100.0,
        };
        let sent = (0..FOREIGN_EVENT_CAPACITY + 3)
            .filter(|_| post_event(ForeignEvent::av_info(av)))
            .count();
        assert_eq!(sent, FOREIGN_EVENT_CAPACITY);
        let mut state = State::new(c"/bios".to_owned(), c"/saves".to_owned());
        state.set_loaded_av(av.convert().unwrap()).unwrap();
        state.begin_run();
        assert!(
            drain(queues.as_ref(), &mut state),
            "a dropped event asks for a resync"
        );
        let out = state.output();
        assert_eq!(out.events.len(), FOREIGN_EVENT_CAPACITY);
        assert_eq!(out.dropped.events, 3);
        assert!(!drain(queues.as_ref(), &mut state), "once");
    }

    #[test]
    fn the_load_drain_discards_the_events() {
        let queues = install();
        let av = CoreAvInfo {
            base_width: 640,
            base_height: 480,
            max_width: 640,
            max_height: 480,
            aspect: 0.0,
            fps: 50.0,
            sample_rate: 44_100.0,
        };
        assert!(post_event(ForeignEvent::av_info(av)));
        assert!(post_note(ForeignNote::log(1, b"loading")));
        let mut state = State::new(c"/bios".to_owned(), c"/saves".to_owned());
        drain_load(queues.as_ref(), &mut state);
        assert_eq!(state.logs().len(), 1);
        state.set_loaded_av(av.convert().unwrap()).unwrap();
        state.begin_run();
        assert!(!drain(queues.as_ref(), &mut state));
        assert!(state.output().events.is_empty());
    }
}
