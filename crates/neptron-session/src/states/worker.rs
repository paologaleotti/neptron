//! The state worker: a thread that compresses and writes states, reads
//! and checks them, and lists the slots, so that the frame thread does no
//! file work (`docs/spec/save-states.md`, section 6.1).

use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::thread::{self, JoinHandle};

use super::format::{self, StateFault, StateHeader, StateIdentity};
use super::store::{STATE_SLOTS, SlotInfo, StateFile, StateFs, StateStore, StoreError, Written};

/// The jobs and the answers that can wait in each channel. The frame
/// thread keeps at most one save, one read and one list in flight.
const CHANNEL_ROOM: usize = 3;

/// A job of the worker.
#[derive(Debug)]
pub(crate) enum Job {
    /// Write `state` as `file` with `header`. The worker sets the time.
    Save {
        file: StateFile,
        header: Box<StateHeader>,
        state: Vec<u8>,
    },
    /// Read, check and inflate `file` into `buffer`.
    Read { file: StateFile, buffer: Vec<u8> },
    /// Read the header of every slot.
    List,
}

/// Why a read gave no state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ReadFailure {
    /// No file.
    Missing,
    /// The file cannot load.
    Fault(StateFault),
    /// The file could not be read.
    Io(String),
}

/// An answer of the worker.
#[derive(Debug)]
pub(crate) enum Done {
    Saved {
        file: StateFile,
        state: Vec<u8>,
        result: Result<Written, StoreError>,
    },
    Read {
        file: StateFile,
        buffer: Vec<u8>,
        /// The disc of the state.
        result: Result<Option<u32>, ReadFailure>,
    },
    Listed(Box<[SlotInfo; STATE_SLOTS as usize]>),
}

/// The thread and its two channels. Dropping it closes the job channel
/// and joins the thread after the job it has.
pub(crate) struct StateWorker {
    jobs: Option<SyncSender<Job>>,
    done: Receiver<Done>,
    thread: Option<JoinHandle<()>>,
}

/// What the worker checks a state against.
#[derive(Debug, Clone)]
pub(crate) struct WorkerSetup {
    pub identity: StateIdentity,
    /// The disc count of the game; `None` with no disc control interface.
    pub discs: Option<u32>,
    /// The time now, in Unix seconds, or 0 when the clock is not known.
    pub now_s: fn() -> u64,
}

impl StateWorker {
    /// Starts the thread `save-states` for the folder of `store`.
    pub(crate) fn start<F: StateFs + Send + 'static>(
        store: StateStore<F>,
        setup: WorkerSetup,
    ) -> std::io::Result<Self> {
        let (jobs, queue) = mpsc::sync_channel::<Job>(CHANNEL_ROOM);
        let (done_tx, done) = mpsc::sync_channel::<Done>(CHANNEL_ROOM);
        let thread = thread::Builder::new()
            .name("save-states".to_owned())
            .spawn(move || work(&store, &setup, &queue, &done_tx))?;
        Ok(Self {
            jobs: Some(jobs),
            done,
            thread: Some(thread),
        })
    }

    /// Sends a job. Never blocks: a full or closed channel gives the job
    /// back.
    pub(crate) fn send(&self, job: Job) -> Result<(), Job> {
        let Some(jobs) = &self.jobs else {
            return Err(job);
        };
        jobs.try_send(job).map_err(|e| match e {
            TrySendError::Full(job) | TrySendError::Disconnected(job) => job,
        })
    }

    /// An answer, if one is there. Never blocks.
    pub(crate) fn poll(&self) -> Option<Done> {
        self.done.try_recv().ok()
    }

    /// Waits for an answer, at the end of a game, where a wait stops no
    /// frame. `None` when the thread has stopped.
    pub(crate) fn wait(&self) -> Option<Done> {
        self.done.recv().ok()
    }
}

impl Drop for StateWorker {
    fn drop(&mut self) {
        self.jobs = None;
        // The thread ends after the jobs it has, and it can block on a full
        // answer channel: reading every answer until it closes lets it end.
        // The game has ended, so this wait stops no frame.
        while self.done.recv().is_ok() {}
        if let Some(thread) = self.thread.take() {
            // A panic of the thread has no one to report to here; the
            // frame thread saw its channel close already.
            let _ = thread.join();
        }
    }
}

fn work<F: StateFs>(
    store: &StateStore<F>,
    setup: &WorkerSetup,
    jobs: &Receiver<Job>,
    done: &SyncSender<Done>,
) {
    let mut file_bytes = Vec::new();
    for job in jobs {
        let answer = match job {
            Job::Save {
                file,
                mut header,
                state,
            } => {
                header.saved_at_s = (setup.now_s)();
                let result = match format::encode(&header, &state, &mut file_bytes) {
                    Ok(()) => store.write(file, &file_bytes),
                    Err(fault) => Err(StoreError::Write {
                        path: store.path(file),
                        step: super::store::WriteStep::Write,
                        source: std::io::Error::other(fault.to_string()),
                    }),
                };
                file_bytes.clear();
                file_bytes.shrink_to(0);
                Done::Saved {
                    file,
                    state,
                    result,
                }
            }
            Job::Read { file, mut buffer } => {
                let result = read(store, setup, file, &mut buffer);
                Done::Read {
                    file,
                    buffer,
                    result,
                }
            }
            Job::List => Done::Listed(Box::new(std::array::from_fn(|i| {
                // `i` is below STATE_SLOTS, which fits in u8.
                let slot = u8::try_from(i + 1).unwrap_or(STATE_SLOTS);
                store.info(StateFile::Slot(slot), &setup.identity, setup.discs)
            }))),
        };
        if done.send(answer).is_err() {
            return;
        }
    }
}

/// Reads `file`, checks it and inflates its state into `buffer`. Gives the
/// disc of the state.
pub(crate) fn read<F: StateFs>(
    store: &StateStore<F>,
    setup: &WorkerSetup,
    file: StateFile,
    buffer: &mut Vec<u8>,
) -> Result<Option<u32>, ReadFailure> {
    let (bytes, len) = match store.read(file) {
        Ok(Some(found)) => found,
        Ok(None) => return Err(ReadFailure::Missing),
        Err(e) => return Err(ReadFailure::Io(e.to_string())),
    };
    let parsed = format::parse(&bytes, len).map_err(ReadFailure::Fault)?;
    parsed
        .check(&setup.identity, setup.discs)
        .map_err(ReadFailure::Fault)?;
    format::decode(&bytes, &parsed, buffer).map_err(ReadFailure::Fault)?;
    Ok(parsed.header.disc)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::states::format::StatePicture;
    use crate::states::store::RealFs;

    fn identity() -> StateIdentity {
        StateIdentity {
            core_id: "core".to_owned(),
            core_version: "1".to_owned(),
            platform: "aarch64".to_owned(),
            game: "nes/Game".to_owned(),
            platform_bound: false,
        }
    }

    fn header() -> Box<StateHeader> {
        Box::new(StateHeader {
            saved_at_s: 0,
            sequence: 1,
            disc: None,
            core_id: "core".to_owned(),
            core_version: "1".to_owned(),
            platform: "aarch64".to_owned(),
            game: "nes/Game".to_owned(),
            picture: Some(StatePicture::black()),
        })
    }

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "neptron-state-worker-{}-{name}",
            std::process::id()
        ));
        // A leftover of an earlier run with the same process id.
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn setup() -> WorkerSetup {
        WorkerSetup {
            identity: identity(),
            discs: None,
            now_s: || 1_800_000_000,
        }
    }

    #[test]
    fn the_worker_saves_lists_and_reads_a_state() {
        let dir = dir("round");
        let store = StateStore::new(RealFs, dir.join("Game.states"));
        let worker = StateWorker::start(store, setup()).unwrap();
        let state: Vec<u8> = (0..50_000u32).map(|i| (i % 97) as u8).collect();
        worker
            .send(Job::Save {
                file: StateFile::Slot(4),
                header: header(),
                state: state.clone(),
            })
            .unwrap();
        let Some(Done::Saved {
            file,
            state: back,
            result,
        }) = worker.wait()
        else {
            panic!("no save answer");
        };
        assert_eq!((file, back.len()), (StateFile::Slot(4), 50_000));
        assert!(result.unwrap().free_bytes.is_some());
        worker.send(Job::List).unwrap();
        let Some(Done::Listed(slots)) = worker.wait() else {
            panic!("no list");
        };
        assert_eq!(slots[0], SlotInfo::Empty);
        let SlotInfo::Used(parsed) = &slots[3] else {
            panic!("slot 4: {:?}", slots[3]);
        };
        assert_eq!(parsed.header.saved_at_s, 1_800_000_000);
        worker
            .send(Job::Read {
                file: StateFile::Slot(4),
                buffer: Vec::new(),
            })
            .unwrap();
        let Some(Done::Read { buffer, result, .. }) = worker.wait() else {
            panic!("no read");
        };
        assert_eq!(result, Ok(None));
        assert_eq!(buffer, state);
        worker
            .send(Job::Read {
                file: StateFile::Slot(5),
                buffer,
            })
            .unwrap();
        let Some(Done::Read { result, .. }) = worker.wait() else {
            panic!("no read");
        };
        assert_eq!(result, Err(ReadFailure::Missing));
        drop(worker);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_full_channel_gives_the_job_back() {
        let dir = dir("full");
        let store = StateStore::new(RealFs, dir.join("Game.states"));
        let worker = StateWorker::start(store, setup()).unwrap();
        let mut refused = 0;
        for _ in 0..50 {
            if worker.send(Job::List).is_err() {
                refused += 1;
            }
        }
        assert!(refused > 0, "the channel is bounded");
        drop(worker);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
