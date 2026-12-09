//! The writer thread: every file write of the frame loop goes here, so the
//! frame thread does no file I/O.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError};
use std::thread::JoinHandle;

use neptron_library::Index;
use neptron_settings::{Change, Schema, Storage, Target, Value};
use neptron_video::GuardRecord;

use crate::record;

/// The jobs the channel holds. A job that finds it full waits in the
/// backlog of the frame thread and goes at a later frame.
const CHANNEL_JOBS: usize = 16;
/// The failure messages the channel back holds. More are dropped and
/// counted.
const FAILURE_MESSAGES: usize = 16;
/// The results of format request writes the channel back holds. The run
/// sends one request and waits for its result before it sends another.
const REQUEST_RESULTS: usize = 1;
/// The results of boot output writes the channel back holds, by the same
/// rule.
const OUTPUT_RESULTS: usize = 1;

/// The settings file of one level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileTarget {
    /// `global.toml`.
    Global,
    /// `systems/<system>.toml`.
    System(String),
    /// `games/<system>/<game>.toml`.
    Game {
        /// The system.
        system: String,
        /// The game name.
        game: String,
    },
    /// `monitors/<profile>.toml`: the picture position of a monitor
    /// profile.
    Monitor(String),
}

/// One write.
#[derive(Debug, Clone, PartialEq)]
pub enum Job {
    /// Set or unset keys in one settings file. `None` unsets.
    Settings {
        /// The file.
        target: FileTarget,
        /// The keys and their new values.
        changes: Vec<(&'static str, Option<Value>)>,
    },
    /// Set or unset the user values of the core options of `core` in one
    /// settings file (`[core.<core>]`). `None` unsets.
    CoreOptions {
        /// The file.
        target: FileTarget,
        /// The core id.
        core: String,
        /// The keys and their new values.
        changes: Vec<(String, Option<String>)>,
    },
    /// Write the guard record, with the place of its last known good.
    Record {
        /// The record.
        record: GuardRecord,
        /// The last known good of each place, the place used last at the
        /// end.
        places: Vec<record::PlaceEntry>,
    },
    /// Write the library index cache.
    Cache {
        /// The index, shared with the library, which never changes it.
        index: Arc<Index>,
        /// The index comes from a scan that read every folder. After the
        /// cache, the writer then marks the run folder (see
        /// [`Places::scanned`]).
        full_scan: bool,
    },
    /// Write the request for the format of the share partition at the next
    /// boot (see [`Places::share_request`]), with the write rule of user
    /// data: the storage script formats only what a whole request names.
    /// Its result comes back through [`Outbox::request_result`], not as a
    /// failure message.
    ShareFormatRequest {
        /// The text of the request file.
        text: String,
    },
    /// Write the video output file of a Raspberry Pi 4 on the boot
    /// partition ([`crate::boot_write::write_include`]). Its result comes back
    /// through [`Outbox::output_result`], not as a failure message.
    PiOutput {
        /// The output the file gives.
        output: crate::pi_output::PiOutput,
    },
    /// Write the file of the one-time notices shown already, whole.
    Notices {
        /// The text of the file.
        text: String,
    },
    /// Write the file of the pad notices of this power cycle, whole.
    PadNotes {
        /// The text of the file.
        text: String,
    },
    /// Write the file of the controller layouts of the player, whole.
    PadMaps {
        /// The text of the file.
        text: String,
        /// Keep the file on disk as `<name>.bak` before the first write of
        /// the run: it is of a newer version, and the write replaces it.
        /// The file is not written when the backup fails.
        backup: bool,
    },
}

/// The frame thread's side of the writer thread. Drop or
/// [`Outbox::finish`] stops and joins it.
#[derive(Debug)]
pub struct Outbox {
    jobs: Option<SyncSender<Job>>,
    failures: Receiver<String>,
    requests: Receiver<Result<(), String>>,
    outputs: Receiver<Result<(), String>>,
    backlog: VecDeque<Job>,
    thread: Option<JoinHandle<()>>,
}

/// Where the writer thread writes.
#[derive(Debug, Clone)]
pub struct Places {
    /// The settings folder.
    pub config: PathBuf,
    /// The guard record file.
    pub record: PathBuf,
    /// The library cache file.
    pub cache: PathBuf,
    /// The marker in the run folder (a RAM folder): a full scan of this
    /// power cycle reached the cache.
    pub scanned: PathBuf,
    /// The format request file on the state partition.
    pub share_request: PathBuf,
    /// The file of the one-time notices shown already.
    pub notices: PathBuf,
    /// The file of the pad notices of this power cycle, in the run folder.
    pub pad_notes: PathBuf,
    /// The file of the controller layouts of the player.
    pub pad_maps: PathBuf,
    /// The boot partition.
    pub boot: PathBuf,
}

/// The suffix of the backup of a file of the controller layouts.
const BACKUP_SUFFIX: &str = ".bak";

impl Outbox {
    /// Starts the writer thread.
    ///
    /// # Errors
    ///
    /// The thread cannot start.
    pub fn start(places: Places) -> std::io::Result<Self> {
        let (jobs, rx) = mpsc::sync_channel::<Job>(CHANNEL_JOBS);
        let (tx_fail, failures) = mpsc::sync_channel::<String>(FAILURE_MESSAGES);
        let (tx_request, requests) = mpsc::sync_channel(REQUEST_RESULTS);
        let (tx_output, outputs) = mpsc::sync_channel(OUTPUT_RESULTS);
        let replies = Replies {
            failures: tx_fail,
            requests: tx_request,
            outputs: tx_output,
        };
        let thread = std::thread::Builder::new()
            .name("neptron-writer".to_owned())
            .spawn(move || write_jobs(&places, &rx, &replies))?;
        Ok(Self {
            jobs: Some(jobs),
            failures,
            requests,
            outputs,
            backlog: VecDeque::new(),
            thread: Some(thread),
        })
    }

    /// Queues a write. It never waits: a full channel keeps the job in the
    /// backlog, in order.
    pub fn send(&mut self, job: Job) {
        self.backlog.push_back(job);
        self.flush();
    }

    /// Moves the backlog into the channel as far as it has room. Call it
    /// once per frame.
    pub fn flush(&mut self) {
        let Some(jobs) = &self.jobs else {
            return;
        };
        while let Some(job) = self.backlog.pop_front() {
            match jobs.try_send(job) {
                Ok(()) => {}
                Err(TrySendError::Full(job)) => {
                    self.backlog.push_front(job);
                    return;
                }
                Err(TrySendError::Disconnected(job)) => {
                    self.backlog.push_front(job);
                    self.jobs = None;
                    return;
                }
            }
        }
    }

    /// The next failure message of the writer thread, if any.
    pub fn failure(&mut self) -> Option<String> {
        match self.failures.try_recv() {
            Ok(message) => Some(message),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => self
                .thread
                .is_some()
                .then(|| "the writer thread stopped; changes are not saved".to_owned())
                .inspect(|_| self.thread = None),
        }
    }

    /// The result of the last [`Job::ShareFormatRequest`], once the writer
    /// thread has carried it out. It never waits. A writer thread that has
    /// stopped gives an error: the request will never be written.
    pub fn request_result(&mut self) -> Option<Result<(), String>> {
        match self.requests.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("the writer thread stopped".to_owned())),
        }
    }

    /// The result of the last [`Job::PiOutput`], as
    /// [`Self::request_result`] gives that of a format request.
    pub fn output_result(&mut self) -> Option<Result<(), String>> {
        match self.outputs.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("the writer thread stopped".to_owned())),
        }
    }

    /// Writes the backlog, stops the thread and waits for every write.
    /// For the end of a run, off the frame loop.
    pub fn finish(mut self) -> Vec<String> {
        let mut messages = Vec::new();
        if let Some(jobs) = self.jobs.take() {
            for job in self.backlog.drain(..) {
                if jobs.send(job).is_err() {
                    break;
                }
            }
        }
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            messages.push("the writer thread panicked".to_owned());
        }
        messages.extend(self.failures.try_iter());
        messages
    }
}

impl Drop for Outbox {
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(thread) = self.thread.take() {
            // Drop has no caller to report to; `finish` reports.
            let _ = thread.join();
        }
    }
}

/// The writer thread's channels back to the frame thread.
struct Replies {
    failures: SyncSender<String>,
    requests: SyncSender<Result<(), String>>,
    outputs: SyncSender<Result<(), String>>,
}

fn write_jobs(places: &Places, jobs: &Receiver<Job>, replies: &Replies) {
    let schema = Schema::builtin();
    let storage = Storage::new(&places.config);
    // Only the first write of the run finds the newer file on disk; a
    // later backup would replace it with a file of this run.
    let mut pad_maps_backed_up = false;
    for job in jobs {
        let result = match &job {
            Job::Settings { target, changes } => {
                let changes: Vec<Change<'_>> = changes
                    .iter()
                    .map(|(key, value)| match value {
                        Some(value) => Change::Set {
                            key,
                            value: value.clone(),
                        },
                        None => Change::Unset { key },
                    })
                    .collect();
                storage
                    .apply(&schema, target.as_target(), &changes)
                    .map_err(|e| e.to_string())
            }
            Job::CoreOptions {
                target,
                core,
                changes,
            } => {
                let changes: Vec<Change<'_>> = changes
                    .iter()
                    .map(|(key, value)| match value {
                        Some(value) => Change::SetCore { core, key, value },
                        None => Change::UnsetCore { core, key },
                    })
                    .collect();
                storage
                    .apply(&schema, target.as_target(), &changes)
                    .map_err(|e| e.to_string())
            }
            Job::Record {
                record: r,
                places: p,
            } => record::save(&places.record, r, p)
                .map_err(|e| format!("cannot write the guard record: {e}")),
            Job::ShareFormatRequest { text } => {
                let result =
                    crate::atomic::write(&places.share_request, text.as_bytes()).map_err(|e| {
                        format!(
                            "cannot write the format request {}: {e}",
                            places.share_request.display()
                        )
                    });
                // The run sends one request and waits for this result, so
                // the channel has room; a run that has ended reads nothing.
                let _ = replies.requests.try_send(result);
                continue;
            }
            Job::PiOutput { output } => {
                let mut mount = crate::boot_write::SystemMount;
                let result = crate::boot_write::write_include(
                    &places.boot,
                    crate::boot_write::PI_MARKER,
                    output.file_text(),
                    &mut mount,
                )
                .map(|written| {
                    for note in written.log {
                        // The file is written, so the result is Ok; the
                        // log gets the note. A full channel drops the
                        // line, as for every failure.
                        let _ = replies.failures.try_send(note);
                    }
                })
                .map_err(|e| e.to_string());
                // As for the format request: one write, then a wait.
                let _ = replies.outputs.try_send(result);
                continue;
            }
            Job::Notices { text } => crate::atomic::write(&places.notices, text.as_bytes())
                .map_err(|e| {
                    format!(
                        "cannot write the notices file {}: {e}",
                        places.notices.display()
                    )
                }),
            Job::PadNotes { text } => crate::atomic::write(&places.pad_notes, text.as_bytes())
                .map_err(|e| {
                    format!(
                        "cannot write the pad notes file {}: {e}",
                        places.pad_notes.display()
                    )
                }),
            Job::PadMaps { text, backup } => {
                let backed_up = if *backup && !pad_maps_backed_up {
                    back_up(&places.pad_maps)
                } else {
                    Ok(())
                };
                backed_up
                    .inspect(|()| pad_maps_backed_up |= *backup)
                    .and_then(|()| {
                        crate::atomic::write(&places.pad_maps, text.as_bytes()).map_err(|e| {
                            format!(
                                "cannot write the controller layouts {}: {e}",
                                places.pad_maps.display()
                            )
                        })
                    })
            }
            Job::Cache { index, full_scan } => write_cache(&places.cache, index).and_then(|()| {
                if *full_scan {
                    mark_scanned(&places.scanned)
                } else {
                    Ok(())
                }
            }),
        };
        if let Err(message) = result {
            // A full channel drops the message: the frame thread shows the
            // first ones, and the next write tries again.
            let _ = replies.failures.try_send(message);
        }
    }
}

/// Copies the file at `path`, if there is one, to `<path>.bak` with the
/// write rule of user data.
fn back_up(path: &std::path::Path) -> Result<(), String> {
    let mut name = path.as_os_str().to_owned();
    name.push(BACKUP_SUFFIX);
    let bak = PathBuf::from(name);
    let failed = |e: std::io::Error| {
        format!(
            "cannot keep {} as {}, so it is not replaced: {e}",
            path.display(),
            bak.display()
        )
    };
    match std::fs::read(path) {
        Ok(bytes) => crate::atomic::write(&bak, &bytes).map_err(failed),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(failed(e)),
    }
}

/// The cache folder must exist before `cache::write`, which makes only the
/// file.
fn write_cache(path: &std::path::Path, index: &Index) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("cannot make the cache folder {}: {e}", dir.display()))?;
    }
    neptron_library::cache::write(path, index)
        .map_err(|e| format!("cannot write the library cache: {e}"))
}

/// Makes the marker of a full scan. It holds nothing: its presence in the
/// RAM folder is the fact.
fn mark_scanned(path: &std::path::Path) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("cannot make the run folder {}: {e}", dir.display()))?;
    }
    std::fs::write(path, b"")
        .map_err(|e| format!("cannot mark the scan in {}: {e}", path.display()))
}

impl FileTarget {
    /// The storage target of the file.
    pub fn as_target(&self) -> Target<'_> {
        match self {
            Self::Global => Target::Global,
            Self::System(system) => Target::System { system },
            Self::Game { system, game } => Target::Game { system, game },
            Self::Monitor(profile) => Target::Monitor { profile },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(name: &str) -> Places {
        let dir =
            std::env::temp_dir().join(format!("neptron-outbox-{}-{name}", std::process::id()));
        Places {
            config: dir.join("config"),
            record: dir.join("video").join("guard.toml"),
            cache: dir.join("cache").join("library.cache"),
            scanned: dir.join("run").join("library-scanned"),
            share_request: dir.join("state").join("share-format-request"),
            notices: dir.join("config").join("notices.toml"),
            pad_notes: dir.join("run").join("pad-notes.toml"),
            pad_maps: dir.join("config").join("input").join("pads.toml"),
            boot: dir.join("boot"),
        }
    }

    /// The result of the last [`Job::PiOutput`], with a blocking receive:
    /// a writer that gives no result in the limit fails the test.
    fn output_result(outbox: &mut Outbox) -> Result<(), String> {
        outbox
            .outputs
            .recv_timeout(std::time::Duration::from_secs(OUTPUT_RESULT_LIMIT_S))
            .expect("the writer thread gives a result")
    }

    /// The longest wait for a result of the writer thread, in seconds.
    const OUTPUT_RESULT_LIMIT_S: u64 = 10;

    #[test]
    fn the_pi_output_file_comes_back_as_its_result() {
        use crate::pi_output::{FIRMWARE_CONFIG, OUTPUT_FILE, PiOutput};
        let places = places("pi-output");
        let mut outbox = Outbox::start(places.clone()).expect("start");
        outbox.send(Job::PiOutput {
            output: PiOutput::Composite,
        });
        let refused = output_result(&mut outbox).expect_err("no boot partition");
        assert!(refused.contains(FIRMWARE_CONFIG), "{refused}");
        std::fs::create_dir_all(&places.boot).expect("boot");
        std::fs::write(places.boot.join(FIRMWARE_CONFIG), "").expect("config.txt");
        outbox.send(Job::PiOutput {
            output: PiOutput::Composite,
        });
        assert_eq!(output_result(&mut outbox), Ok(()));
        assert!(outbox.finish().is_empty());
        assert_eq!(
            crate::pi_output::file_output(&places.boot),
            PiOutput::Composite
        );
        assert!(places.boot.join(OUTPUT_FILE).is_file());
    }

    #[test]
    fn the_notices_file_is_written_whole() {
        let places = places("notices");
        let mut outbox = Outbox::start(places.clone()).expect("start");
        outbox.send(Job::Notices {
            text: "format = 1\nshown = [\"vertical_interlaced\"]\n".to_owned(),
        });
        assert!(outbox.finish().is_empty());
        assert_eq!(
            std::fs::read_to_string(&places.notices).expect("the file"),
            "format = 1\nshown = [\"vertical_interlaced\"]\n"
        );
    }

    #[test]
    fn the_pad_notes_file_is_written_whole() {
        let places = places("pad-notes");
        let mut outbox = Outbox::start(places.clone()).expect("start");
        outbox.send(Job::PadNotes {
            text: "format = 1\n".to_owned(),
        });
        assert!(outbox.finish().is_empty());
        assert_eq!(
            std::fs::read_to_string(&places.pad_notes).expect("the file"),
            "format = 1\n"
        );
    }

    #[test]
    fn the_pad_maps_file_is_written_whole_in_its_folder() {
        let places = places("pad-maps");
        let mut outbox = Outbox::start(places.clone()).expect("start");
        outbox.send(Job::PadMaps {
            text: "version = 1\n".to_owned(),
            backup: false,
        });
        assert!(outbox.finish().is_empty());
        assert_eq!(
            std::fs::read_to_string(&places.pad_maps).expect("the file"),
            "version = 1\n"
        );
    }

    #[test]
    fn a_newer_pad_maps_file_is_kept_as_its_backup_once() {
        let places = places("pad-maps-backup");
        let bak = places.pad_maps.with_extension("toml.bak");
        crate::atomic::write(&places.pad_maps, b"version = 2\n").expect("the newer file");
        let mut outbox = Outbox::start(places.clone()).expect("start");
        for text in ["version = 1\n# one\n", "version = 1\n# two\n"] {
            outbox.send(Job::PadMaps {
                text: text.to_owned(),
                backup: true,
            });
        }
        assert!(outbox.finish().is_empty());
        assert_eq!(
            std::fs::read_to_string(&places.pad_maps).expect("the file"),
            "version = 1\n# two\n"
        );
        assert_eq!(
            std::fs::read_to_string(&bak).expect("the backup"),
            "version = 2\n",
            "the second write does not replace the backup"
        );
    }

    #[test]
    fn the_format_request_is_written_whole() {
        let places = places("request");
        let mut outbox = Outbox::start(places.clone()).expect("start");
        outbox.send(Job::ShareFormatRequest {
            text: "device=/dev/sda4\n".to_owned(),
        });
        let result = loop {
            if let Some(result) = outbox.request_result() {
                break result;
            }
            std::thread::yield_now();
        };
        assert_eq!(result, Ok(()));
        assert!(outbox.finish().is_empty());
        assert_eq!(
            std::fs::read_to_string(&places.share_request).expect("the request"),
            "device=/dev/sda4\n"
        );
    }

    #[test]
    fn a_format_request_that_cannot_be_written_comes_back_as_its_result() {
        let places = places("request-fail");
        let dir = places.share_request.parent().expect("dir").to_owned();
        std::fs::create_dir_all(dir.parent().expect("dir")).expect("dir");
        std::fs::write(&dir, b"a file where the folder must be").expect("file");
        let mut outbox = Outbox::start(places).expect("start");
        outbox.send(Job::ShareFormatRequest {
            text: "device=/dev/sda4\n".to_owned(),
        });
        let result = loop {
            if let Some(result) = outbox.request_result() {
                break result;
            }
            std::thread::yield_now();
        };
        let message = result.expect_err("the write fails");
        assert!(
            message.contains("cannot write the format request"),
            "{message}"
        );
        assert!(outbox.finish().is_empty(), "no second message");
    }

    #[test]
    fn jobs_are_written_in_order_by_the_end() {
        let places = places("order");
        let mut outbox = Outbox::start(places.clone()).expect("start");
        for strength in [10, 20, 30] {
            outbox.send(Job::Settings {
                target: FileTarget::Global,
                changes: vec![("display.scanline_strength", Some(Value::Int(strength)))],
            });
        }
        outbox.send(Job::Record {
            record: GuardRecord {
                failed_boots: 1,
                ..GuardRecord::default()
            },
            places: Vec::new(),
        });
        assert!(outbox.finish().is_empty());
        let text = std::fs::read_to_string(places.config.join("global.toml")).expect("global");
        assert!(text.contains("scanline_strength = 30"), "{text}");
        let record = std::fs::read_to_string(&places.record).expect("record");
        assert!(record.contains("failed_boots = 1"), "{record}");
    }

    #[test]
    fn only_the_cache_of_a_full_scan_marks_the_run_folder() {
        let places = places("scanned");
        let outbox = Outbox::start(places.clone()).expect("start");
        let mut outbox = outbox;
        outbox.send(Job::Cache {
            index: Arc::default(),
            full_scan: false,
        });
        assert!(outbox.finish().is_empty());
        assert!(places.cache.exists());
        assert!(!places.scanned.exists());
        let mut outbox = Outbox::start(places.clone()).expect("start");
        outbox.send(Job::Cache {
            index: Arc::default(),
            full_scan: true,
        });
        assert!(outbox.finish().is_empty());
        assert!(places.scanned.exists());
    }

    #[test]
    fn a_failed_cache_write_does_not_mark_the_run_folder() {
        let places = places("scanned-fail");
        let dir = places.cache.parent().expect("dir").to_owned();
        std::fs::create_dir_all(dir.parent().expect("dir")).expect("dir");
        std::fs::write(&dir, b"a file where the folder must be").expect("file");
        let mut outbox = Outbox::start(places.clone()).expect("start");
        outbox.send(Job::Cache {
            index: Arc::default(),
            full_scan: true,
        });
        assert_eq!(outbox.finish().len(), 1);
        assert!(!places.scanned.exists());
    }

    #[test]
    fn a_failed_write_comes_back_as_a_message() {
        let places = places("fail");
        std::fs::create_dir_all(places.config.parent().expect("dir")).expect("dir");
        std::fs::write(&places.config, b"a file where the folder must be").expect("file");
        let mut outbox = Outbox::start(places).expect("start");
        outbox.send(Job::Settings {
            target: FileTarget::Global,
            changes: vec![("display.style", Some(Value::Text("2x".to_owned())))],
        });
        let messages = outbox.finish();
        assert_eq!(messages.len(), 1, "{messages:?}");
    }
}
