//! The writer thread: every file write of the frame loop goes here, so the
//! frame thread does no file I/O.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError};
use std::thread::JoinHandle;

use neptron_library::Index;
use neptron_settings::{Change, Schema, Storage, StorageError, Target, Value, WriteStep};
use neptron_video::GuardRecord;

use crate::config::LetterChanges;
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
/// The results of moves of buttons that the channel back holds. The player
/// makes one move for each visit of the quick menu, and the frame thread
/// takes the results in each frame.
const MOVE_RESULTS: usize = 16;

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

/// The write of `[video]` of a [`Job::VideoOutput`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VideoWrite {
    /// A pick of the Video output row ([`crate::video_output::write`]).
    Pick(crate::video_output::VideoEdit),
    /// The recovery hold ([`crate::video_output::write_recovery`]): a
    /// missing file or a file with an error stays as it is, and
    /// `display.output` of `global.toml` is unset.
    Recovery,
}

/// The result of a [`Job::VideoOutput`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VideoWritten {
    /// The file is written, and the include when the job has one.
    Done,
    /// The file is written and the include is not, with the error. The
    /// file holds the new choice, so the next start takes it and writes
    /// the include itself.
    FileOnly(String),
    /// Nothing is written, with the error. The file holds its old text.
    NotWritten(String),
}

/// The write of a [`Job::Letters`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LettersWrite {
    /// Set or unset letters by name: `None` unsets, and an empty name is no
    /// button.
    Change(LetterChanges),
    /// Remove every letter, also a damaged one.
    Clear,
}

/// The move of buttons from the file of the game to a wider one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LettersMove {
    /// The number of the move, for its result.
    pub id: u32,
    /// The wider file, and what it gets.
    pub wide: (FileTarget, LetterChanges),
    /// The file of the game, and what it loses.
    pub game: (FileTarget, LetterChanges),
}

/// What the files hold after a [`Job::MoveLetters`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveResult {
    /// Both files have their new buttons.
    Stored,
    /// The wider file has its new buttons, and the file of the game kept its
    /// old ones.
    OnlyWide,
    /// Both files have their old buttons.
    Nothing,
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
    /// Set or unset the buttons of the actions of the games in one settings
    /// file (`[controls.letters]`).
    Letters {
        /// The file.
        target: FileTarget,
        /// The write.
        write: LettersWrite,
    },
    /// Write the wider file, then the file of the game. The file of the game
    /// stays as it is when the first write fails, so no button is lost. The
    /// result comes back through [`Outbox::move_result`], after the failure
    /// message, if there is one.
    MoveLetters(Box<LettersMove>),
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
    /// Write a pick of the Video output row or the recovery: `[video]` in
    /// `neptron.toml`, then the boot include when the change restarts the
    /// machine ([`crate::boot_write::write_include`]). The include is not
    /// written when the file is not. Its result comes back through
    /// [`Outbox::output_result`], not as a failure message.
    VideoOutput {
        /// The write of `[video]`.
        write: VideoWrite,
        /// The marker file of the boot partition of the platform.
        marker: &'static str,
        /// The text of the include, for a change that restarts the
        /// machine.
        include: Option<String>,
    },
    /// Remove the output of this boot ([`crate::boot_output::clear`]),
    /// so that the relaunch after a new output chooses again. A failure
    /// comes back as a failure message.
    ForgetBootOutput {
        /// The file of the output of this boot.
        path: PathBuf,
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
    outputs: Receiver<VideoWritten>,
    moves: Receiver<(u32, MoveResult)>,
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
    /// The shipped `neptron.toml`, for a pick with no file on the
    /// partition.
    pub template: PathBuf,
    /// The sysfs root, for the activity LED of a Pi at the recovery.
    pub sysfs: PathBuf,
    /// True when the light of a recovery that restarts NEPTRON shows for
    /// its time before the reply. The tests set false, so no test waits.
    pub light_waits: bool,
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
        let (tx_move, moves) = mpsc::sync_channel(MOVE_RESULTS);
        let replies = Replies {
            failures: tx_fail,
            requests: tx_request,
            outputs: tx_output,
            moves: tx_move,
        };
        let thread = std::thread::Builder::new()
            .name("neptron-writer".to_owned())
            .spawn(move || write_jobs(&places, &rx, &replies))?;
        Ok(Self {
            jobs: Some(jobs),
            failures,
            requests,
            outputs,
            moves,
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

    /// The result of the last [`Job::VideoOutput`], as
    /// [`Self::request_result`] gives that of a format request.
    pub fn output_result(&mut self) -> Option<VideoWritten> {
        match self.outputs.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(VideoWritten::NotWritten(
                "the writer thread stopped".to_owned(),
            )),
        }
    }

    /// The number and the result of the next move of buttons that the writer
    /// thread carried out, if any. It never waits.
    pub fn move_result(&mut self) -> Option<(u32, MoveResult)> {
        self.moves.try_recv().ok()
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
    outputs: SyncSender<VideoWritten>,
    moves: SyncSender<(u32, MoveResult)>,
}

/// Writes `changes` of the letters to the file `target`.
fn write_letters(
    schema: &Schema,
    storage: &Storage,
    target: &FileTarget,
    changes: &LetterChanges,
) -> Result<(), StorageError> {
    let changes: Vec<Change<'_>> = changes
        .iter()
        .map(|(letter, button)| match button {
            Some(button) => Change::SetLetter { letter, button },
            None => Change::UnsetLetter { letter },
        })
        .collect();
    storage.apply(schema, target.as_target(), &changes)
}

/// Carries out a [`Job::MoveLetters`]: what the files hold then, and the
/// error.
fn move_letters(
    schema: &Schema,
    storage: &Storage,
    moved: &LettersMove,
) -> (MoveResult, Result<(), StorageError>) {
    let (target, changes) = &moved.wide;
    if let Err(e) = write_letters(schema, storage, target, changes) {
        // The new content can be lost with the power until the directory is
        // on the disk, so the file of the game keeps its buttons.
        let result = if has_new_content(&e) {
            MoveResult::OnlyWide
        } else {
            MoveResult::Nothing
        };
        return (result, Err(e));
    }
    let (target, changes) = &moved.game;
    let written = write_letters(schema, storage, target, changes);
    let result = if written.as_ref().err().is_none_or(has_new_content) {
        MoveResult::Stored
    } else {
        MoveResult::OnlyWide
    };
    (result, written)
}

/// True for a write that failed after the file got its new content.
fn has_new_content(error: &StorageError) -> bool {
    let step = WriteStep::SyncDir;
    matches!(error, StorageError::Write { step: failed, .. } if *failed == step)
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
            Job::Letters { target, write } => match write {
                LettersWrite::Clear => storage
                    .apply(&schema, target.as_target(), &[Change::ClearLetters])
                    .map_err(|e| e.to_string()),
                LettersWrite::Change(changes) => {
                    write_letters(&schema, &storage, target, changes).map_err(|e| e.to_string())
                }
            },
            Job::MoveLetters(moved) => {
                let (result, written) = move_letters(&schema, &storage, moved);
                let written = written.map_err(|e| e.to_string());
                if let Err(message) = written {
                    // As for every job: a full channel drops the message.
                    let _ = replies.failures.try_send(message);
                }
                // The channel holds more results than a player can make in a
                // frame. A result that finds it full is of a move whose
                // buttons stay in memory as the player left them.
                let _ = replies.moves.try_send((moved.id, result));
                continue;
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
            Job::VideoOutput {
                write,
                marker,
                include,
            } => {
                let mut notes = Vec::new();
                let result = write_video(places, write, marker, include.as_deref(), &mut notes);
                for note in notes {
                    // The note is for the log only. A full channel drops
                    // the line, as for every failure.
                    let _ = replies.failures.try_send(note);
                }
                // As for the format request: one write, then a wait.
                let _ = replies.outputs.try_send(result);
                continue;
            }
            Job::ForgetBootOutput { path } => crate::boot_output::clear(path)
                .map_err(|e| format!("cannot clear {}: {e}", path.display())),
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

/// Writes `[video]` with `write`, then `include` when it is given. The
/// include follows the file, so a failed write of the file leaves the
/// include as it is. The recovery keeps a file that gives `auto` already
/// and still writes the include.
fn write_video(
    places: &Places,
    write: &VideoWrite,
    marker: &'static str,
    include: Option<&str>,
    notes: &mut Vec<String>,
) -> VideoWritten {
    let mut mount = crate::boot_write::SystemMount;
    let written = match write {
        VideoWrite::Pick(edit) => {
            crate::video_output::write(&places.boot, marker, &places.template, edit, &mut mount)
        }
        VideoWrite::Recovery => {
            crate::video_output::write_recovery(&places.boot, marker, &mut mount)
        }
    };
    let written = match written {
        Ok(written) => written,
        Err(e) => return VideoWritten::NotWritten(e.to_string()),
    };
    notes.extend(written.log);
    let file_changed = matches!(
        written.change,
        crate::video_output::FileChange::Written | crate::video_output::FileChange::Created
    );
    // The old place goes after the file and before the include, as in the
    // recovery of the start: a missing file leaves the choice there (R5).
    let mut cleared = false;
    if matches!(write, VideoWrite::Recovery) {
        match crate::video_start::unset_old_output(&places.config) {
            Ok(true) => {
                cleared = true;
                notes.push("the recovery unsets display.output in global.toml".to_owned());
            }
            Ok(false) => {}
            Err(e) => return VideoWritten::NotWritten(e.to_string()),
        }
    }
    if let Some(text) = include {
        match crate::boot_write::write_include(&places.boot, marker, text, &mut mount) {
            Ok(written) => notes.extend(written.log),
            Err(e) => return VideoWritten::FileOnly(e.to_string()),
        }
    }
    let wrote = file_changed || cleared || include.is_some();
    if matches!(write, VideoWrite::Recovery)
        && wrote
        && marker == crate::boot_write::BootPlatform::Pi.marker()
    {
        // The light is the feedback of a recovery with no picture. It
        // shows only what was written, after the write.
        let end = match include {
            Some(_) => crate::power_on::LightEnd::Reboot,
            None => crate::power_on::LightEnd::Restore,
        };
        let pause = |ns: u64| {
            if places.light_waits {
                std::thread::sleep(std::time::Duration::from_nanos(ns));
            }
        };
        notes.extend(crate::power_on::fire_act_led(&places.sysfs, end, pause));
    }
    VideoWritten::Done
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(name: &str) -> Places {
        let dir =
            std::env::temp_dir().join(format!("neptron-outbox-{}-{name}", std::process::id()));
        Places {
            template: dir.join("template.toml"),
            sysfs: dir.join("sys"),
            light_waits: false,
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

    /// The result of the last [`Job::VideoOutput`], with a blocking receive:
    /// a writer that gives no result in the limit fails the test.
    fn output_result(outbox: &mut Outbox) -> VideoWritten {
        outbox
            .outputs
            .recv_timeout(std::time::Duration::from_secs(OUTPUT_RESULT_LIMIT_S))
            .expect("the writer thread gives a result")
    }

    /// The longest wait for a result of the writer thread, in seconds.
    const OUTPUT_RESULT_LIMIT_S: u64 = 10;

    #[test]
    fn a_pick_writes_the_file_then_the_include_and_comes_back_as_its_result() {
        use crate::boot_write::{INCLUDE_FILE, PI_MARKER};
        use crate::video_output::{VideoChoice, VideoEdit};
        let places = places("video-output");
        let mut outbox = Outbox::start(places.clone()).expect("start");
        let job = || Job::VideoOutput {
            write: VideoWrite::Pick(VideoEdit::pick(
                &VideoChoice::parse("Composite-1").expect("parse"),
            )),
            marker: PI_MARKER,
            include: Some("enable_tvout=1\ndtparam=composite\n".to_owned()),
        };
        outbox.send(job());
        let VideoWritten::NotWritten(refused) = output_result(&mut outbox) else {
            panic!("no boot partition");
        };
        assert!(refused.contains(PI_MARKER), "{refused}");
        assert!(
            !places.boot.join(INCLUDE_FILE).exists(),
            "no include with no file"
        );
        std::fs::create_dir_all(&places.boot).expect("boot");
        std::fs::write(places.boot.join(PI_MARKER), "").expect("config.txt");
        std::fs::write(places.boot.join("neptron.toml"), "# mine\n").expect("neptron.toml");
        outbox.send(job());
        assert_eq!(output_result(&mut outbox), VideoWritten::Done);
        assert!(outbox.finish().iter().all(|m| !m.contains("cannot")));
        assert_eq!(
            std::fs::read_to_string(places.boot.join("neptron.toml")).expect("file"),
            "# mine\n[video]\noutput = \"Composite-1\"\n"
        );
        assert_eq!(
            std::fs::read_to_string(places.boot.join(INCLUDE_FILE)).expect("include"),
            "enable_tvout=1\ndtparam=composite\n"
        );
    }

    fn recovery(outbox: &mut Outbox, marker: &'static str, include: Option<&str>) -> VideoWritten {
        outbox.send(Job::VideoOutput {
            write: VideoWrite::Recovery,
            marker,
            include: include.map(str::to_owned),
        });
        output_result(outbox)
    }

    /// The recovery shows the activity LED of a Pi only after a write:
    /// blinking until a machine restart, and with its trigger back when
    /// NEPTRON restarts. A PC, a recovery that writes nothing and a
    /// recovery that fails show no light.
    #[test]
    fn a_recovery_lights_the_activity_led_only_after_a_write() {
        use crate::boot_write::{PC_MARKER, PI_MARKER};
        let places = places("video-recovery-led");
        let act = places.sysfs.join(crate::power_on::ACT_LED_DIR);
        let trigger = act.join("trigger");
        std::fs::create_dir_all(&act).expect("the LED");
        let reset = || std::fs::write(&trigger, "none [mmc0] timer").expect("trigger");
        let read = || std::fs::read_to_string(&trigger).expect("trigger");
        let named = |output: &str| {
            std::fs::write(
                places.boot.join("neptron.toml"),
                format!("[video]\noutput = \"{output}\"\n"),
            )
            .expect("neptron.toml")
        };
        reset();
        let mut outbox = Outbox::start(places.clone()).expect("start");
        assert!(matches!(
            recovery(&mut outbox, PI_MARKER, None),
            VideoWritten::NotWritten(_)
        ));
        assert_eq!(read(), "none [mmc0] timer", "no light for a failed write");

        std::fs::create_dir_all(&places.boot).expect("boot");
        std::fs::write(places.boot.join(PI_MARKER), "").expect("config.txt");
        std::fs::write(places.boot.join(PC_MARKER), "").expect("bzImage");
        named("DPI-1");
        assert_eq!(recovery(&mut outbox, PC_MARKER, None), VideoWritten::Done);
        assert_eq!(read(), "none [mmc0] timer", "no light on a PC");

        assert_eq!(recovery(&mut outbox, PI_MARKER, None), VideoWritten::Done);
        assert_eq!(read(), "none [mmc0] timer", "nothing written: auto already");

        named("HDMI-A-2");
        assert_eq!(recovery(&mut outbox, PI_MARKER, None), VideoWritten::Done);
        assert_eq!(read(), "mmc0", "NEPTRON restarts: the trigger comes back");

        reset();
        named("Composite-1");
        assert_eq!(
            recovery(&mut outbox, PI_MARKER, Some("")),
            VideoWritten::Done
        );
        assert_eq!(
            read(),
            "timer",
            "the machine restarts: it blinks until then"
        );
        assert_eq!(
            std::fs::read_to_string(places.boot.join("neptron.toml")).expect("file"),
            "[video]\noutput = \"auto\"\n"
        );

        reset();
        std::fs::remove_file(places.boot.join("neptron.toml")).expect("no file");
        let schema = neptron_settings::Schema::builtin();
        neptron_settings::Storage::new(places.config.clone())
            .apply(
                &schema,
                neptron_settings::Target::Global,
                &[neptron_settings::Change::Set {
                    key: neptron_settings::DISPLAY_OUTPUT,
                    value: neptron_settings::Value::Text("HDMI-A-2".to_owned()),
                }],
            )
            .expect("global.toml");
        assert_eq!(recovery(&mut outbox, PI_MARKER, None), VideoWritten::Done);
        assert_eq!(read(), "mmc0", "the old place is unset: a light");
        assert!(
            !places.boot.join("neptron.toml").exists(),
            "no file is made"
        );
        outbox.finish();
    }

    /// The file is written and the include is not: a result of its own,
    /// so the run tells of the next start and restarts nothing.
    #[test]
    fn a_failed_include_after_a_written_file_has_its_own_result() {
        use crate::boot_write::{INCLUDE_FILE, PI_MARKER};
        use crate::video_output::{VideoChoice, VideoEdit};
        let places = places("video-include-fails");
        std::fs::create_dir_all(places.boot.join(INCLUDE_FILE)).expect("a folder in its place");
        std::fs::write(places.boot.join(PI_MARKER), "").expect("config.txt");
        std::fs::write(places.boot.join("neptron.toml"), "# mine\n").expect("neptron.toml");
        let mut outbox = Outbox::start(places.clone()).expect("start");
        outbox.send(Job::VideoOutput {
            write: VideoWrite::Pick(VideoEdit::pick(
                &VideoChoice::parse("Composite-1").expect("parse"),
            )),
            marker: PI_MARKER,
            include: Some("enable_tvout=1\n".to_owned()),
        });
        let VideoWritten::FileOnly(error) = output_result(&mut outbox) else {
            panic!("the file only");
        };
        assert!(error.contains(INCLUDE_FILE), "{error}");
        outbox.finish();
        assert_eq!(
            std::fs::read_to_string(places.boot.join("neptron.toml")).expect("file"),
            "# mine\n[video]\noutput = \"Composite-1\"\n"
        );
    }

    /// A recovery from the menus on a machine moved from 0.1 with no
    /// `neptron.toml` (R5) unsets `display.output` of `global.toml`, and
    /// creates no file.
    #[test]
    fn a_recovery_from_the_menus_unsets_the_old_place() {
        use neptron_settings::{Change, DISPLAY_OUTPUT, Schema, Storage, Target, Value};

        use crate::boot_write::PC_MARKER;
        let places = places("video-recovery-old-place");
        std::fs::create_dir_all(&places.boot).expect("boot");
        std::fs::write(places.boot.join(PC_MARKER), "").expect("bzImage");
        let schema = Schema::builtin();
        let storage = Storage::new(places.config.clone());
        storage
            .apply(
                &schema,
                Target::Global,
                &[Change::Set {
                    key: DISPLAY_OUTPUT,
                    value: Value::Text("VGA-1".to_owned()),
                }],
            )
            .expect("global.toml");
        let mut outbox = Outbox::start(places.clone()).expect("start");
        outbox.send(Job::VideoOutput {
            write: VideoWrite::Recovery,
            marker: PC_MARKER,
            include: None,
        });
        assert_eq!(output_result(&mut outbox), VideoWritten::Done);
        outbox.finish();
        let global = storage.load(&schema, Target::Global).expect("global.toml");
        assert_eq!(global.parsed.layer.get(DISPLAY_OUTPUT), None);
        assert!(
            !places.boot.join("neptron.toml").exists(),
            "no file is made"
        );
    }

    /// The writer thread, not the frame thread, removes the output of this
    /// boot before a relaunch for a new output.
    #[test]
    fn the_output_of_this_boot_is_forgotten_by_the_writer() {
        let places = places("forget-boot-output");
        let kept = places.boot.join("run").join("boot-output");
        crate::boot_output::write(&kept, "HDMI-A-1", Some("card1")).expect("kept");
        let mut outbox = Outbox::start(places.clone()).expect("start");
        outbox.send(Job::ForgetBootOutput { path: kept.clone() });
        outbox.send(Job::ForgetBootOutput { path: kept.clone() });
        assert!(outbox.finish().is_empty(), "no file is no error");
        assert!(!kept.exists());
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

    const SYSTEM_FILE: &str = "systems/arcade.toml";
    const GAME_FILE: &str = "games/arcade/Fight.toml";

    /// A move of one button from the file of the game to the file of the
    /// system, and its result. True for each of the two files that holds the
    /// button then, the wider one first.
    fn moved_button(places: &Places) -> (MoveResult, [bool; 2], Vec<String>) {
        let mut outbox = Outbox::start(places.clone()).expect("start");
        let l = |button: Option<&str>| vec![("l", button.map(str::to_owned))];
        outbox.send(Job::MoveLetters(Box::new(LettersMove {
            id: 7,
            wide: (FileTarget::System("arcade".to_owned()), l(Some("x"))),
            game: (
                FileTarget::Game {
                    system: "arcade".to_owned(),
                    game: "Fight".to_owned(),
                },
                l(None),
            ),
        })));
        let (id, result) = loop {
            if let Some(answer) = outbox.move_result() {
                break answer;
            }
            std::thread::yield_now();
        };
        assert_eq!(id, 7);
        let messages = outbox.finish();
        // A file that holds nothing any more is removed.
        let holds = |path| {
            let text = std::fs::read_to_string(places.config.join(path));
            text.is_ok_and(|text| text.contains("l = \"x\""))
        };
        (result, [holds(SYSTEM_FILE), holds(GAME_FILE)], messages)
    }

    fn with_files(name: &str, system: &str, game: &str) -> Places {
        let places = places(name);
        for (file, text) in [(SYSTEM_FILE, system), (GAME_FILE, game)] {
            let file = places.config.join(file);
            std::fs::create_dir_all(file.parent().expect("dir")).expect("dir");
            std::fs::write(file, text).expect("a settings file");
        }
        places
    }

    const EMPTY: &str = "schema_version = 1\n";
    const BUTTON: &str = "schema_version = 1\n[controls.letters]\nl = \"x\"\n";

    #[test]
    fn a_move_of_buttons_tells_what_the_two_files_hold() {
        let broken = "[controls.letters\nl = \"x\"";
        for (name, system, game, result, holds) in [
            ("move", EMPTY, BUTTON, MoveResult::Stored, [true, false]),
            (
                "move-no-wide",
                "[controls.letters\n",
                BUTTON,
                MoveResult::Nothing,
                [false, true],
            ),
            (
                "move-no-game",
                EMPTY,
                broken,
                MoveResult::OnlyWide,
                [true, true],
            ),
        ] {
            let places = with_files(name, system, game);
            let (got, files, messages) = moved_button(&places);
            assert_eq!((got, files), (result, holds), "{name}");
            let fails = usize::from(result != MoveResult::Stored);
            assert_eq!(messages.len(), fails, "{messages:?}");
        }
    }

    #[test]
    fn a_file_whose_folder_is_not_synced_has_its_new_buttons() {
        use std::os::unix::fs::PermissionsExt;

        for (name, file, failed) in [
            ("sync-wide", SYSTEM_FILE, MoveResult::OnlyWide),
            ("sync-game", GAME_FILE, MoveResult::Stored),
        ] {
            let places = with_files(name, EMPTY, BUTTON);
            let file = places.config.join(file);
            let dir = file.parent().expect("dir");
            let mode = |mode| std::fs::set_permissions(dir, PermissionsExt::from_mode(mode));
            // The folder takes a rename, and does not open for the sync.
            mode(0o300).expect("mode");
            // The super user opens it anyway, and then nothing fails.
            let fails = std::fs::File::open(dir).is_err();
            let (got, files, messages) = moved_button(&places);
            mode(0o700).expect("mode");
            let expected = if fails { failed } else { MoveResult::Stored };
            assert_eq!(got, expected, "{name}");
            assert_eq!(files, [true, got == MoveResult::OnlyWide], "{name}");
            assert_eq!(messages.len(), usize::from(fails), "{messages:?}");
        }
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
