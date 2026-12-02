//! What the session holds for the states of a running game: the worker,
//! the buffers, the view of the slots for the quick menu, the undo state
//! and the events for the app.

use super::format::{StateFault, StateIdentity, StatePicture};
use super::store::{STATE_SLOTS, SlotInfo, StateFile};
use super::worker::StateWorker;

/// The events that wait for the app. The app takes them each frame, so a
/// few are enough; a further one replaces the oldest.
const EVENTS_MAX: usize = 8;

/// Why a game offers no state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatesOff {
    /// The core makes no state, its states cannot stand alone
    /// (`INCOMPLETE`, `SINGLE_SESSION`), or the game has no save name.
    NotForThisGame,
    /// A disc change waits for its frames: the tray is open.
    TrayOpen,
}

/// What one slot shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlotView {
    /// No state.
    Empty,
    /// A state the game can load, as far as its header says.
    Used {
        /// The time of the save in Unix seconds, 0 when the clock was not
        /// known.
        saved_at_s: u64,
        /// Its place among the used slots, newest first, from 1.
        rank: u8,
        /// The picture of the moment.
        picture: Option<StatePicture>,
    },
    /// A file that cannot load. It is kept.
    Bad(StateFault),
    /// The file could not be read.
    Unreadable,
}

/// A state job in flight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateBusy {
    /// A save of this file.
    Saving(StateFile),
    /// A read or a load of this file.
    Loading(StateFile),
    /// The undo load.
    Undoing,
}

/// The slots of a game for the quick menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateSlots {
    /// Slot 1 first. Empty until the first list of the worker comes.
    pub slots: Vec<SlotView>,
    /// The job in flight.
    pub busy: Option<StateBusy>,
    /// An undo state is held: the quick menu offers "Undo load".
    pub undo: bool,
}

/// Why a load gave no new moment. The game stays where it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadFault {
    /// The file is gone.
    Missing,
    /// The file cannot load.
    File(StateFault),
    /// The core refused the state.
    Refused,
    /// The moment before the load could not be kept, so nothing loaded.
    NoUndo,
    /// The file could not be read.
    Io(String),
}

/// What happened to a state job, for the notices of the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StateEvent {
    /// A state is in its slot.
    Saved {
        /// The slot, from 1.
        slot: u8,
        /// The free bytes after the write, when known.
        free_bytes: Option<u64>,
    },
    /// The save failed; the old file of the slot stays.
    SaveFailed {
        /// The slot, from 1.
        slot: u8,
        /// The disk is full.
        full: bool,
        /// The reason, for the notice and the log.
        reason: String,
    },
    /// A state loaded.
    Loaded {
        /// The slot, from 1; `None` for the undo load.
        slot: Option<u8>,
        /// The first load of the session in a game with save RAM: the app
        /// says that the save from before is kept as a backup.
        first_with_save_ram: bool,
    },
    /// A load failed.
    LoadFailed {
        /// The slot, from 1; `None` for the undo load.
        slot: Option<u8>,
        /// Why.
        fault: LoadFault,
    },
}

/// The result of "Resume on start" at the launch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResumeOutcome {
    /// The game continues from the resume state.
    Resumed,
    /// No resume state: the game starts as usual, with nothing to say.
    NoState,
    /// The resume state did not load: the game starts as usual.
    Failed(LoadFault),
}

/// Why a state request was not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum StateRequestError {
    /// The game offers no state now.
    #[error("the game offers no state now: {0:?}")]
    Off(StatesOff),
    /// Another state job is in flight.
    #[error("another state job is in flight")]
    Busy,
    /// The slot is not from 1 to the slot count.
    #[error("slot {0} is not a slot")]
    NoSlot(u8),
    /// No undo state is held.
    #[error("no load to undo")]
    NoUndo,
    /// The core could not make the state.
    #[error("the core could not make the state: {0}")]
    Core(neptron_libretro::StateError),
    /// The session has ended.
    #[error("the game has ended")]
    Ended,
}

/// A load that waits for the save RAM rule, or runs now.
#[derive(Debug)]
pub(crate) enum PendingLoad {
    File {
        file: StateFile,
        state: Vec<u8>,
        disc: Option<u32>,
    },
    Undo,
}

/// The states of a running game.
pub(crate) struct LiveStates {
    pub worker: StateWorker,
    pub identity: StateIdentity,
    pub view: StateSlots,
    /// The buffer of a save, `None` while the worker has it.
    pub state_buf: Option<Vec<u8>>,
    /// The buffer of a load, `None` while the worker has it.
    pub load_buf: Option<Vec<u8>>,
    /// The moment before the last load, and its disc.
    pub undo: Vec<u8>,
    pub undo_disc: Option<u32>,
    pub picture: StatePicture,
    pub pending: Option<PendingLoad>,
    /// The save RAM rule ran for the pending load.
    pub backup_done: bool,
    pub next_sequence: u64,
    /// Loads from the quick menu in this session.
    pub loads: u32,
    pub events: Vec<StateEvent>,
    /// A list is in flight.
    pub listing: bool,
    /// A list must be asked for again: the last ask found the channel
    /// full.
    pub relist: bool,
    pub resume_on_quit: bool,
    /// The save RAM right after the last load: at the next load, the same
    /// save RAM is no newer save, so the backup stays.
    pub ram_after_load: Option<Vec<u8>>,
    /// A buffer for the save RAM of now, made at the first load.
    pub ram_scratch: Vec<u8>,
}

impl StateFile {
    /// The slot, from 1; `None` for the resume state.
    pub fn slot(self) -> Option<u8> {
        match self {
            Self::Slot(n) => Some(n),
            Self::Resume => None,
        }
    }
}

impl LiveStates {
    pub(crate) fn new(worker: StateWorker, identity: StateIdentity, capacity: usize) -> Self {
        Self {
            worker,
            identity,
            view: StateSlots {
                slots: Vec::with_capacity(usize::from(STATE_SLOTS)),
                busy: None,
                undo: false,
            },
            state_buf: Some(Vec::with_capacity(capacity)),
            load_buf: Some(Vec::with_capacity(capacity)),
            undo: Vec::with_capacity(capacity),
            undo_disc: None,
            picture: StatePicture::black(),
            pending: None,
            backup_done: false,
            next_sequence: 1,
            loads: 0,
            events: Vec::with_capacity(EVENTS_MAX),
            listing: false,
            relist: true,
            resume_on_quit: false,
            ram_after_load: None,
            ram_scratch: Vec::new(),
        }
    }

    pub(crate) fn push(&mut self, event: StateEvent) {
        if self.events.len() == EVENTS_MAX {
            self.events.remove(0);
        }
        self.events.push(event);
    }

    /// Takes a list of the worker: the views with their ranks, and the next
    /// sequence.
    pub(crate) fn listed(&mut self, slots: &[SlotInfo]) {
        let mut sequences: Vec<u64> = slots
            .iter()
            .filter_map(|s| match s {
                SlotInfo::Used(p) => Some(p.header.sequence),
                _ => None,
            })
            .collect();
        sequences.sort_unstable_by(|a, b| b.cmp(a));
        if let Some(&max) = sequences.first() {
            self.next_sequence = self.next_sequence.max(max.saturating_add(1));
        }
        self.view.slots.clear();
        for slot in slots {
            self.view.slots.push(match slot {
                SlotInfo::Empty => SlotView::Empty,
                SlotInfo::Unreadable => SlotView::Unreadable,
                SlotInfo::Bad(fault) => SlotView::Bad(*fault),
                SlotInfo::Used(p) => {
                    let rank = sequences
                        .iter()
                        .position(|&s| s == p.header.sequence)
                        .map_or(u8::MAX, |i| u8::try_from(i + 1).unwrap_or(u8::MAX));
                    SlotView::Used {
                        saved_at_s: p.header.saved_at_s,
                        rank,
                        picture: p.header.picture.clone(),
                    }
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::states::format::{ParsedState, StateHeader};

    fn used(sequence: u64) -> SlotInfo {
        SlotInfo::Used(Box::new(ParsedState {
            header: StateHeader {
                saved_at_s: sequence * 10,
                sequence,
                disc: None,
                core_id: String::new(),
                core_version: String::new(),
                platform: String::new(),
                game: String::new(),
                picture: None,
            },
            header_bytes: 0,
            state_bytes: 0,
            state_crc: 0,
            payload_bytes: 0,
        }))
    }

    fn rank(view: &SlotView) -> Option<u8> {
        match view {
            SlotView::Used { rank, .. } => Some(*rank),
            _ => None,
        }
    }

    #[test]
    fn the_newest_state_has_rank_1_and_the_next_sequence_follows_it() {
        let mut slots: Vec<SlotInfo> = (0..10).map(|_| SlotInfo::Empty).collect();
        slots[0] = used(3);
        slots[4] = used(9);
        slots[9] = used(5);
        slots[2] = SlotInfo::Bad(StateFault::OtherVersion);
        let worker = super::super::worker::StateWorker::start(
            super::super::store::StateStore::new(
                super::super::store::RealFs,
                std::env::temp_dir().join("neptron-live-unused"),
            ),
            super::super::worker::WorkerSetup {
                identity: StateIdentity {
                    core_id: String::new(),
                    core_version: String::new(),
                    platform: String::new(),
                    game: String::new(),
                    platform_bound: false,
                },
                discs: None,
                now_s: || 0,
            },
        )
        .unwrap();
        let identity = StateIdentity {
            core_id: String::new(),
            core_version: String::new(),
            platform: String::new(),
            game: String::new(),
            platform_bound: false,
        };
        let mut live = LiveStates::new(worker, identity, 0);
        live.listed(&slots);
        let ranks: Vec<Option<u8>> = live.view.slots.iter().map(rank).collect();
        assert_eq!(
            ranks,
            [
                Some(3),
                None,
                None,
                None,
                Some(1),
                None,
                None,
                None,
                None,
                Some(2)
            ]
        );
        assert_eq!(live.view.slots[2], SlotView::Bad(StateFault::OtherVersion));
        assert_eq!(live.next_sequence, 10);
    }
}
