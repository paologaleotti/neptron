//! The save RAM flush: the frame thread copies the core's save RAM into a
//! buffer, and a writer thread writes it to the save file.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError};
use std::thread::{self, JoinHandle};

use neptron_libretro::{SaveFileError, SaveRamError};

use crate::saves::{SaveFs, SaveTarget, TargetError, WriteNote};

/// How often the session flushes the save RAM while the game runs, in
/// nanoseconds. A crash loses at most this much of the game's saves. The
/// file is written only when the save RAM changed, so a game that saves
/// once costs one write; a game that changes its save RAM all the time
/// costs one write of two files in this time (three at the first write of
/// the session, which also makes the backup), which an SD card takes.
pub const SAVE_RAM_FLUSH_INTERVAL_NS: u64 = 30_000_000_000;

/// The buffers that travel between the frame thread and the writer: one
/// in the writer, one for the next copy. Both channels hold this many and
/// one backup job, so neither side ever finds a channel full.
const BUFFERS: usize = 2;
/// The backup jobs that can wait in the channels: one, since the frame
/// thread sends the next one only after the writer answered.
const BACKUPS: usize = 1;

/// What a flush did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flush {
    /// The save RAM went to the writer thread.
    Sent,
    /// The save RAM equals the last copy sent or loaded. Nothing to write.
    Unchanged,
    /// Both buffers are with the writer. The next flush tries again.
    Busy,
    /// The copy failed. [`SaveStats::last_error`] has the reason.
    Failed,
    /// The core has no save RAM, or the content has no save file, or the
    /// core gave zero bytes of save RAM after it had some at launch.
    /// Nothing is written.
    NoSaveRam,
    /// At exit: the writer wrote the save RAM, and has stopped.
    Written,
    /// At exit: the save RAM changed but the file does not hold it: the
    /// last write failed or the writer stopped. [`SaveStats::last_error`]
    /// has the reason.
    WriteFailed,
}

/// The counters and the last error of the save RAM writer.
#[derive(Debug, Default)]
pub struct SaveStats {
    /// Flushes that sent the save RAM to the writer.
    pub sent: u64,
    /// Files written.
    pub written: u64,
    /// Flushes with nothing to write.
    pub unchanged: u64,
    /// Flushes that found no save RAM: the core gave zero bytes after it
    /// had save RAM at launch. Nothing is written, so the file keeps the
    /// last save.
    pub no_save_ram: u64,
    /// Flushes that found both buffers with the writer.
    pub busy: u64,
    /// Backups made before a save state loaded.
    pub backups: u64,
    /// Failed copies or writes.
    pub failures: u64,
    /// The share failed during this session, and the writes go to the
    /// internal folder: the error of the share
    /// (`docs/spec/saves-on-share.md`, section 7).
    pub saves_inside: Option<String>,
    /// Share files that a computer changed during play, kept beside under
    /// a kept name before the game's write.
    pub kept: Vec<PathBuf>,
    /// The last failure of a step on the internal partition (the write
    /// record or the last good copy) of a write that reached the share.
    pub guard_issue: Option<String>,
    /// The last failure, if any.
    pub last_error: Option<SaveError>,
    /// Bytes of the loaded save file beyond the core's save RAM. Every
    /// write keeps them at the end of the file, so a file longer than the
    /// save RAM is never cut.
    pub kept_tail_bytes: usize,
}

/// A failure of the save RAM flush.
#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    /// The host could not copy the save RAM.
    #[error("cannot copy the save RAM: {0}")]
    Copy(#[from] SaveRamError),
    /// The writer could not write the save file.
    #[error("cannot write the save file: {0}")]
    Write(#[from] SaveFileError),
    /// The writer could not write the save file, on the share or inside.
    #[error("cannot write the save file: {0}")]
    Target(#[from] TargetError),
    /// The writer thread stopped: it panicked.
    #[error("the save RAM writer for {path} stopped")]
    WriterStopped {
        /// The save file.
        path: PathBuf,
    },
}

/// The save RAM writer: a thread that writes save files, and the buffers
/// of the frame thread. The owner calls [`SaveRamWriter::finish`], which
/// stops and joins the thread.
#[derive(Debug)]
pub(crate) struct SaveRamWriter {
    path: PathBuf,
    jobs: Option<SyncSender<Job>>,
    done: Receiver<Done>,
    worker: Option<JoinHandle<()>>,
    /// Buffers back from the writer, ready for the next copy.
    spare: Vec<Vec<u8>>,
    /// The save RAM as the file holds it, or will once the writer is done.
    last: Vec<u8>,
    /// The bytes of the loaded file beyond the core's save RAM, written
    /// after the save RAM each time.
    tail: Vec<u8>,
    stats: SaveStats,
    /// The result of the last write the writer sent back.
    last_write_ok: Option<bool>,
    /// A backup job is with the writer.
    backup_in_flight: bool,
}

/// What the writer does.
#[derive(Debug)]
enum Job {
    /// Write the save file.
    Write(Vec<u8>),
    /// Copy the save file to its backup, after the writes before it.
    Backup,
}

#[derive(Debug)]
struct Done {
    /// The buffer of a write; `None` for a backup.
    buffer: Option<Vec<u8>>,
    result: Result<WriteNote, TargetError>,
}

/// What [`SaveRamWriter::back_up`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BackupRequest {
    /// The backup job is queued after the writes before it.
    Queued,
    /// A backup job is with the writer already; ask again later.
    Busy,
    /// The writer has stopped.
    Stopped,
}

impl SaveRamWriter {
    /// Starts the writer for `target`. `loaded` is the save file as it was
    /// loaded (empty when there was none), and `ram_bytes` the size of the
    /// core's save RAM, so that no copy allocates. With `rewrite` the first
    /// flush writes the save RAM even when it did not change: the launch
    /// restored the last good copy (`docs/spec/saves-on-share.md`,
    /// section 5).
    ///
    /// The host loads only the first `ram_bytes` of a longer file. The rest
    /// is user data the core does not see, so every write appends it after
    /// the save RAM: the file never gets shorter, and the backup of a write
    /// is never a cut copy.
    ///
    /// # Errors
    ///
    /// The error of [`thread::Builder::spawn`].
    pub(crate) fn start<F: SaveFs + Send + 'static>(
        target: SaveTarget<F>,
        loaded: &[u8],
        ram_bytes: usize,
        rewrite: bool,
    ) -> std::io::Result<Self> {
        let (jobs, job_queue) = mpsc::sync_channel::<Job>(BUFFERS + BACKUPS);
        let (done_tx, done) = mpsc::sync_channel::<Done>(BUFFERS + BACKUPS);
        let path = target.path().to_owned();
        let worker = thread::Builder::new()
            .name("save-ram".to_owned())
            .spawn(move || write_loop(target, &job_queue, &done_tx))?;
        let tail = loaded.get(ram_bytes..).unwrap_or_default().to_vec();
        let file_bytes = ram_bytes + tail.len();
        let mut last = Vec::with_capacity(file_bytes);
        // A restored save is not on the share yet: with no last copy the
        // first flush writes it, also when the save RAM did not change.
        if !rewrite {
            last.extend_from_slice(loaded);
        }
        Ok(Self {
            path,
            jobs: Some(jobs),
            done,
            worker: Some(worker),
            spare: (0..BUFFERS)
                .map(|_| Vec::with_capacity(file_bytes))
                .collect(),
            last,
            stats: SaveStats {
                kept_tail_bytes: tail.len(),
                ..SaveStats::default()
            },
            tail,
            last_write_ok: None,
            backup_in_flight: false,
        })
    }

    /// Asks the writer to copy the save file to its `.bak`, after the
    /// writes it has: the save as the file holds it then is the backup.
    /// Never blocks.
    pub(crate) fn back_up(&mut self) -> BackupRequest {
        self.collect();
        if self.backup_in_flight {
            return BackupRequest::Busy;
        }
        let Some(jobs) = &self.jobs else {
            return BackupRequest::Stopped;
        };
        match jobs.try_send(Job::Backup) {
            Ok(()) => {
                self.backup_in_flight = true;
                BackupRequest::Queued
            }
            // The channel has room for every buffer and one backup.
            Err(TrySendError::Full(_)) => BackupRequest::Busy,
            Err(TrySendError::Disconnected(_)) => BackupRequest::Stopped,
        }
    }

    /// True when no write and no backup is with the writer.
    #[cfg(test)]
    pub(crate) fn idle(&mut self) -> bool {
        self.collect();
        !self.backup_in_flight && self.spare.len() == BUFFERS
    }

    /// Copies the save RAM with `copy` and sends it to the writer when it
    /// changed. Never blocks.
    pub(crate) fn flush(
        &mut self,
        copy: impl FnOnce(&mut Vec<u8>) -> Result<usize, SaveRamError>,
    ) -> Flush {
        self.collect();
        let Some(buffer) = self.spare.pop() else {
            self.stats.busy += 1;
            return Flush::Busy;
        };
        self.copy_and_send(buffer, copy)
    }

    /// The last flush, at exit: waits for the writes in flight, sends the
    /// save RAM when it changed, stops the writer, joins it, and gives the
    /// result of that last write: [`Flush::Written`], [`Flush::WriteFailed`],
    /// [`Flush::Unchanged`], or [`Flush::Failed`] for a failed copy. The
    /// frame loop has ended, so the waits here stop no frame.
    pub(crate) fn finish(
        &mut self,
        copy: impl FnOnce(&mut Vec<u8>) -> Result<usize, SaveRamError>,
    ) -> Flush {
        // A write in flight can still fail and clear `last`, so the
        // comparison below waits for every result first.
        self.collect();
        while (self.spare.len() < BUFFERS || self.backup_in_flight) && self.wait_for_done() {}
        let flush = match self.spare.pop() {
            Some(buffer) => self.copy_and_send(buffer, copy),
            None => Flush::Busy,
        };
        self.stop();
        match flush {
            Flush::Sent if self.last_write_ok == Some(true) => Flush::Written,
            Flush::Sent | Flush::Busy => Flush::WriteFailed,
            Flush::NoSaveRam if self.last_write_ok == Some(false) => Flush::WriteFailed,
            other => other,
        }
    }

    /// Stops the writer after the jobs it has, and joins it.
    pub(crate) fn stop(&mut self) {
        self.jobs = None;
        if let Some(worker) = self.worker.take()
            && worker.join().is_err()
        {
            self.fail(SaveError::WriterStopped {
                path: self.path.clone(),
            });
        }
        self.collect();
    }

    /// The counters.
    pub(crate) fn stats(&self) -> &SaveStats {
        &self.stats
    }

    /// Takes the counters, for the exit report.
    pub(crate) fn take_stats(&mut self) -> SaveStats {
        std::mem::take(&mut self.stats)
    }

    fn copy_and_send(
        &mut self,
        mut buffer: Vec<u8>,
        copy: impl FnOnce(&mut Vec<u8>) -> Result<usize, SaveRamError>,
    ) -> Flush {
        match copy(&mut buffer) {
            Err(error) => {
                self.spare.push(buffer);
                self.fail(error.into());
                return Flush::Failed;
            }
            // The writer starts only for a core with save RAM at launch,
            // so zero bytes now is a core that dropped its pointer for a
            // moment. An empty file would replace the save.
            Ok(0) => {
                self.spare.push(buffer);
                self.stats.no_save_ram += 1;
                return Flush::NoSaveRam;
            }
            Ok(_) => {}
        }
        buffer.extend_from_slice(&self.tail);
        if buffer == self.last {
            self.spare.push(buffer);
            self.stats.unchanged += 1;
            return Flush::Unchanged;
        }
        let Some(jobs) = &self.jobs else {
            self.spare.push(buffer);
            return Flush::Busy;
        };
        self.last.clear();
        self.last.extend_from_slice(&buffer);
        match jobs.try_send(Job::Write(buffer)) {
            Ok(()) => {
                self.stats.sent += 1;
                Flush::Sent
            }
            // The channel holds every buffer and one backup, so it is never
            // full. A disconnected channel means the writer stopped.
            Err(
                TrySendError::Full(Job::Write(buffer))
                | TrySendError::Disconnected(Job::Write(buffer)),
            ) => {
                self.spare.push(buffer);
                self.last.clear();
                self.fail(SaveError::WriterStopped {
                    path: self.path.clone(),
                });
                Flush::Busy
            }
            Err(TrySendError::Full(Job::Backup) | TrySendError::Disconnected(Job::Backup)) => {
                Flush::Busy
            }
        }
    }

    /// Takes the buffers and the results that the writer sent back.
    fn collect(&mut self) {
        loop {
            match self.done.try_recv() {
                Ok(done) => self.take(done),
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => return,
            }
        }
    }

    /// Waits for one result of the writer. False when the writer has
    /// stopped.
    fn wait_for_done(&mut self) -> bool {
        match self.done.recv() {
            Ok(done) => {
                self.take(done);
                true
            }
            Err(_) => false,
        }
    }

    fn take(&mut self, done: Done) {
        let Some(buffer) = done.buffer else {
            self.backup_in_flight = false;
            match done.result {
                Ok(_) => self.stats.backups += 1,
                Err(error) => self.fail(error.into()),
            }
            return;
        };
        self.last_write_ok = Some(done.result.is_ok());
        match done.result {
            Ok(note) => {
                self.stats.written += 1;
                if note.went_inside.is_some() && self.stats.saves_inside.is_none() {
                    self.stats.saves_inside = note.went_inside;
                }
                self.stats.kept.extend(note.kept);
                if note.guard_issue.is_some() {
                    self.stats.guard_issue = note.guard_issue;
                }
            }
            Err(error) => {
                // The file does not hold `last`, so the next flush must
                // write again even when the save RAM did not change.
                self.last.clear();
                self.fail(error.into());
            }
        }
        self.spare.push(buffer);
    }

    fn fail(&mut self, error: SaveError) {
        self.stats.failures += 1;
        self.stats.last_error = Some(error);
    }
}

impl Drop for SaveRamWriter {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The writer thread: writes each buffer it gets, and sends it back with
/// the result. It ends when the frame thread drops its sender.
///
/// The first write of the session copies the save file to the `.bak`
/// first: the save as it was when the game started. Every later write of
/// the session leaves the `.bak`, so a bad save that the game writes in
/// play never reaches it. A backup job copies the file again: before a
/// save state loads, the save of that moment becomes the backup. The
/// target writes on the share or inside ([`SaveTarget::write`]).
fn write_loop<F: SaveFs>(mut target: SaveTarget<F>, jobs: &Receiver<Job>, done: &SyncSender<Done>) {
    for job in jobs {
        let done_job = match job {
            Job::Backup => Done {
                buffer: None,
                result: target.back_up().map(|()| WriteNote::default()),
            },
            Job::Write(buffer) => {
                let result = target.write(&buffer);
                Done {
                    buffer: Some(buffer),
                    result,
                }
            }
        };
        if done.send(done_job).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use neptron_libretro::read_save_file;

    use super::*;
    use crate::saves::{DiskFs, SavePaths};

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "neptron-session-save-{}-{name}",
            std::process::id()
        ));
        // A leftover of an earlier run with the same process id; absence is
        // fine.
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A writer that plays inside: the writes of the session before the
    /// saves went to the share.
    fn start(path: PathBuf, loaded: &[u8], ram_bytes: usize) -> std::io::Result<SaveRamWriter> {
        let last_good = path.with_extension("last-good");
        let paths = SavePaths {
            share: None,
            internal: path,
            last_good,
        };
        SaveRamWriter::start(
            SaveTarget::new(DiskFs, paths, loaded),
            loaded,
            ram_bytes,
            false,
        )
    }

    fn ram(bytes: &[u8]) -> impl FnOnce(&mut Vec<u8>) -> Result<usize, SaveRamError> + '_ {
        move |out: &mut Vec<u8>| {
            out.clear();
            out.extend_from_slice(bytes);
            Ok(bytes.len())
        }
    }

    fn read(path: &Path) -> Option<Vec<u8>> {
        read_save_file(path).unwrap()
    }

    #[test]
    fn a_changed_save_ram_is_written_with_a_backup() {
        let dir = temp_dir("changed");
        let path = dir.join("game.srm");
        std::fs::write(&path, [1, 2, 3, 4]).unwrap();
        let mut writer = start(path.clone(), &[1, 2, 3, 4], 4).unwrap();
        assert_eq!(writer.flush(ram(&[1, 2, 3, 4])), Flush::Unchanged);
        assert_eq!(writer.finish(ram(&[9, 2, 3, 4])), Flush::Written);
        assert_eq!(read(&path), Some(vec![9, 2, 3, 4]));
        assert_eq!(read(&dir.join("game.srm.bak")), Some(vec![1, 2, 3, 4]));
        let stats = writer.stats();
        assert_eq!((stats.sent, stats.written, stats.unchanged), (1, 1, 1));
        assert_eq!(stats.failures, 0);
    }

    #[test]
    fn a_file_longer_than_the_save_ram_keeps_its_tail() {
        let dir = temp_dir("tail");
        let path = dir.join("game.srm");
        let old = [1, 2, 3, 4, 5, 6, 7, 8];
        std::fs::write(&path, old).unwrap();
        let mut writer = start(path.clone(), &old, 4).unwrap();
        assert_eq!(writer.stats().kept_tail_bytes, 4);
        assert_eq!(writer.flush(ram(&[1, 2, 3, 4])), Flush::Unchanged);
        assert_eq!(writer.finish(ram(&[9, 2, 3, 4])), Flush::Written);
        assert_eq!(read(&path), Some(vec![9, 2, 3, 4, 5, 6, 7, 8]));
        assert_eq!(read(&dir.join("game.srm.bak")), Some(old.to_vec()));
    }

    #[test]
    fn a_file_shorter_than_the_save_ram_grows() {
        let dir = temp_dir("short");
        let path = dir.join("game.srm");
        std::fs::write(&path, [1, 2]).unwrap();
        let mut writer = start(path.clone(), &[1, 2], 4).unwrap();
        assert_eq!(writer.stats().kept_tail_bytes, 0);
        assert_eq!(writer.finish(ram(&[1, 2, 0, 0])), Flush::Written);
        assert_eq!(read(&path), Some(vec![1, 2, 0, 0]));
    }

    #[test]
    fn an_unchanged_save_ram_writes_no_file() {
        let dir = temp_dir("unchanged");
        let path = dir.join("game.srm");
        let mut writer = start(path.clone(), &[0; 8], 8).unwrap();
        assert_eq!(writer.finish(ram(&[0; 8])), Flush::Unchanged);
        assert_eq!(read(&path), None);
    }

    #[test]
    fn the_last_write_wins_and_the_writer_never_blocks() {
        let dir = temp_dir("many");
        let path = dir.join("game.srm");
        let mut writer = start(path.clone(), &[], 1).unwrap();
        for value in 0..50_u8 {
            let flush = writer.flush(ram(&[value]));
            assert!(matches!(flush, Flush::Sent | Flush::Busy), "{flush:?}");
        }
        assert_eq!(writer.finish(ram(&[200])), Flush::Written);
        assert_eq!(read(&path), Some(vec![200]));
        assert_eq!(writer.stats().failures, 0);
        assert_eq!(writer.stats().written, writer.stats().sent);
    }

    #[test]
    fn a_failed_write_is_counted_and_kept() {
        let dir = temp_dir("fails");
        // A folder at the file's path makes the final rename fail.
        let path = dir.join("game.srm");
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join("inside"), [0]).unwrap();
        let mut writer = start(path.clone(), &[], 2).unwrap();
        assert_eq!(writer.flush(ram(&[1, 2])), Flush::Sent);
        while writer.stats().failures == 0 {
            assert!(writer.wait_for_done());
        }
        assert_eq!(writer.finish(ram(&[1, 2])), Flush::WriteFailed);
        let stats = writer.stats();
        assert_eq!(
            stats.sent, 2,
            "the same bytes are sent again after a failure"
        );
        assert_eq!(stats.failures, 2);
        assert!(matches!(stats.last_error, Some(SaveError::Target(_))));
        assert!(path.join("inside").exists(), "nothing is removed");
    }

    /// A core that drops its save RAM pointer for a moment (a reset, a disk
    /// change) gives zero bytes. That is no save: the file keeps the game's
    /// save, at every flush and at exit.
    #[test]
    fn a_save_ram_that_reads_empty_after_launch_writes_nothing() {
        let dir = temp_dir("empty");
        let path = dir.join("game.srm");
        std::fs::write(&path, [1, 2, 3, 4]).unwrap();
        let mut writer = start(path.clone(), &[1, 2, 3, 4], 4).unwrap();
        assert_eq!(writer.flush(ram(&[])), Flush::NoSaveRam);
        assert_eq!(writer.finish(ram(&[])), Flush::NoSaveRam);
        assert_eq!(read(&path), Some(vec![1, 2, 3, 4]));
        assert_eq!(read(&dir.join("game.srm.bak")), None);
        let stats = writer.stats();
        assert_eq!((stats.sent, stats.written, stats.no_save_ram), (0, 0, 2));
    }

    /// A file longer than the save RAM: its tail alone is no save either.
    #[test]
    fn an_empty_save_ram_never_leaves_only_the_tail() {
        let dir = temp_dir("empty-tail");
        let path = dir.join("game.srm");
        let old = [1, 2, 3, 4, 5, 6];
        std::fs::write(&path, old).unwrap();
        let mut writer = start(path.clone(), &old, 4).unwrap();
        assert_eq!(writer.finish(ram(&[])), Flush::NoSaveRam);
        assert_eq!(read(&path), Some(old.to_vec()));
    }

    /// A failed write, then no save RAM at exit: the file does not hold the
    /// last save RAM, and the exit says so.
    #[test]
    fn an_empty_save_ram_after_a_failed_write_is_a_failed_save() {
        let dir = temp_dir("empty-after-fail");
        let path = dir.join("game.srm");
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join("inside"), [0]).unwrap();
        let mut writer = start(path.clone(), &[], 2).unwrap();
        assert_eq!(writer.flush(ram(&[1, 2])), Flush::Sent);
        while writer.stats().failures == 0 {
            assert!(writer.wait_for_done());
        }
        assert_eq!(writer.finish(ram(&[])), Flush::WriteFailed);
    }

    #[test]
    fn a_failed_copy_is_counted() {
        let dir = temp_dir("copy");
        let mut writer = start(dir.join("game.srm"), &[], 2).unwrap();
        let flush = writer.flush(|_| Err(SaveRamError::NoGame));
        assert_eq!(flush, Flush::Failed);
        assert!(matches!(
            writer.stats().last_error,
            Some(SaveError::Copy(SaveRamError::NoGame))
        ));
    }

    /// A backup job copies the file as the writes before it left it: the
    /// newest save becomes the backup, and the next writes leave it.
    #[test]
    fn a_backup_job_keeps_the_newest_save() {
        let dir = temp_dir("backup-job");
        let path = dir.join("game.srm");
        std::fs::write(&path, [1, 1]).unwrap();
        let mut writer = start(path.clone(), &[1, 1], 2).unwrap();
        assert_eq!(writer.flush(ram(&[2, 2])), Flush::Sent);
        assert_eq!(writer.back_up(), BackupRequest::Queued);
        assert_eq!(writer.back_up(), BackupRequest::Busy);
        while !writer.idle() {
            assert!(writer.wait_for_done());
        }
        assert_eq!(read(&dir.join("game.srm.bak")), Some(vec![2, 2]));
        assert_eq!(writer.finish(ram(&[3, 3])), Flush::Written);
        assert_eq!(read(&path), Some(vec![3, 3]));
        assert_eq!(read(&dir.join("game.srm.bak")), Some(vec![2, 2]));
        assert_eq!(writer.stats().backups, 1);
        assert_eq!(writer.back_up(), BackupRequest::Stopped);
    }
}
