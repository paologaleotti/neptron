//! The folder of the states of one game, and the write path of
//! `docs/spec/save-states.md`, section 4. The file system is a trait, so
//! the tests can stop a write at each step and fill the disk.

use std::io;
use std::path::{Path, PathBuf};

use super::format::{
    self, MAX_FILE_BYTES, MAX_PREFIX_BYTES, ParsedState, StateFault, StateIdentity,
};

/// The slots of a game.
pub const STATE_SLOTS: u8 = 10;
/// Free space that a save leaves at least, over its file, in bytes.
pub const STATE_SPACE_MARGIN_BYTES: u64 = 1024 * 1024;
/// Below this free space after a save, the app says that space is low, in
/// bytes.
pub const LOW_SPACE_BYTES: u64 = 64 * 1024 * 1024;

/// A file of the folder: a slot from 1 to [`STATE_SLOTS`], or the resume
/// state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateFile {
    /// A slot, from 1.
    Slot(u8),
    /// The state of "Resume on start".
    Resume,
}

/// The step of a write, for the errors and for the tests that stop there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteStep {
    /// The free space before the write.
    Space,
    /// Making the folder.
    Folder,
    /// Removing a temp file left by an earlier write.
    RemoveTemp,
    /// Making the temp file.
    Create,
    /// Writing the temp file.
    Write,
    /// `fsync` of the temp file.
    Sync,
    /// The rename over the state file.
    Rename,
    /// `fsync` of the folder.
    SyncFolder,
}

/// Why a write or a read of a state file failed.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// The disk has no room for the file and the margin.
    #[error("the disk is full: {path} needs {need} bytes and {free} are free")]
    Full {
        /// The file.
        path: PathBuf,
        /// The bytes of the file and the margin.
        need: u64,
        /// The free bytes.
        free: u64,
    },
    /// A step of the write failed.
    #[error("cannot write {path} ({step:?}): {source}")]
    Write {
        /// The file or the folder.
        path: PathBuf,
        /// The step.
        step: WriteStep,
        /// The cause.
        #[source]
        source: io::Error,
    },
    /// The read failed.
    #[error("cannot read {path}: {source}")]
    Read {
        /// The file.
        path: PathBuf,
        /// The cause.
        #[source]
        source: io::Error,
    },
}

/// What one slot holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlotInfo {
    /// No file.
    Empty,
    /// A state that the running game can load, as far as its header says.
    Used(Box<ParsedState>),
    /// A file that cannot load. It is kept.
    Bad(StateFault),
    /// The file could not be read.
    Unreadable,
}

/// What a good write leaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Written {
    /// The free bytes of the file system after the write; `None` when they
    /// could not be read.
    pub free_bytes: Option<u64>,
}

/// The file system calls of the store. The real one is [`RealFs`].
pub trait StateFs {
    /// Free bytes for a user on the file system of `dir`, or of its
    /// nearest folder that exists.
    fn free_bytes(&self, dir: &Path) -> io::Result<u64>;
    /// Makes `dir` when it is missing. An entry there that is a link or
    /// not a folder is an error. The parent must exist.
    fn make_folder(&self, dir: &Path) -> io::Result<()>;
    /// Removes the file `path`. A missing file is `NotFound`.
    fn remove(&self, path: &Path) -> io::Result<()>;
    /// Makes `path` with `create_new`, writes `bytes`, and syncs it, in the
    /// steps [`WriteStep::Create`], [`WriteStep::Write`] and
    /// [`WriteStep::Sync`].
    fn write_new(&self, path: &Path, bytes: &[u8]) -> Result<(), (WriteStep, io::Error)>;
    /// Renames `from` over `to`.
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    /// Syncs the folder `dir`.
    fn sync_folder(&self, dir: &Path) -> io::Result<()>;
    /// Reads at most `max` bytes from the start of the regular file `path`,
    /// and its length. `None` when it is missing. A link or a file that is
    /// not regular is an error.
    fn read_prefix(&self, path: &Path, max: usize) -> io::Result<Option<(Vec<u8>, u64)>>;
}

/// The states folder of one game.
#[derive(Debug, Clone)]
pub struct StateStore<F> {
    fs: F,
    dir: PathBuf,
}

impl StateFile {
    /// The file name: `slot-01.state` to `slot-10.state`, `resume.state`.
    pub fn name(self) -> String {
        match self {
            Self::Slot(n) => format!("slot-{n:02}.state"),
            Self::Resume => "resume.state".to_owned(),
        }
    }
}

impl<F: StateFs> StateStore<F> {
    /// The store of the folder `dir`, which it makes at the first write.
    pub fn new(fs: F, dir: PathBuf) -> Self {
        Self { fs, dir }
    }

    /// The folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The path of `file`.
    pub fn path(&self, file: StateFile) -> PathBuf {
        self.dir.join(file.name())
    }

    /// Writes `bytes`, a whole state file, as `file`: free space, folder,
    /// temp file, sync, rename, folder sync. A failure at any step leaves
    /// the old file as it was.
    pub fn write(&self, file: StateFile, bytes: &[u8]) -> Result<Written, StoreError> {
        let path = self.path(file);
        let tmp = self.dir.join(format!("{}.tmp", file.name()));
        let need = bytes.len() as u64 + STATE_SPACE_MARGIN_BYTES;
        let free = self
            .fs
            .free_bytes(&self.dir)
            .map_err(|source| write_error(&self.dir, WriteStep::Space, source))?;
        if free < need {
            return Err(StoreError::Full { path, need, free });
        }
        self.fs
            .make_folder(&self.dir)
            .map_err(|source| write_error(&self.dir, WriteStep::Folder, source))?;
        match self.fs.remove(&tmp) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(source) => return Err(write_error(&tmp, WriteStep::RemoveTemp, source)),
        }
        if let Err((step, source)) = self.fs.write_new(&tmp, bytes) {
            // The temp file is never read, and the next write of the slot
            // removes it; this remove only saves the space now.
            let _ = self.fs.remove(&tmp);
            return Err(full_or(&path, step, source, need));
        }
        if let Err(source) = self.fs.rename(&tmp, &path) {
            // As above.
            let _ = self.fs.remove(&tmp);
            return Err(write_error(&path, WriteStep::Rename, source));
        }
        self.fs
            .sync_folder(&self.dir)
            .map_err(|source| write_error(&self.dir, WriteStep::SyncFolder, source))?;
        Ok(Written {
            free_bytes: self.fs.free_bytes(&self.dir).ok(),
        })
    }

    /// Reads the header and the picture of `file`, and checks them against
    /// the running game.
    pub fn info(&self, file: StateFile, identity: &StateIdentity, discs: Option<u32>) -> SlotInfo {
        let path = self.path(file);
        match self.fs.read_prefix(&path, MAX_PREFIX_BYTES) {
            Ok(None) => SlotInfo::Empty,
            Ok(Some((bytes, len))) => match format::parse(&bytes, len) {
                Ok(parsed) => match parsed.check(identity, discs) {
                    Ok(()) => SlotInfo::Used(Box::new(parsed)),
                    Err(fault) => SlotInfo::Bad(fault),
                },
                Err(fault) => SlotInfo::Bad(fault),
            },
            Err(_) => SlotInfo::Unreadable,
        }
    }

    /// Reads the whole of `file`: at most [`MAX_FILE_BYTES`] and one more,
    /// so a longer file shows as one. `None` when it is missing.
    pub fn read(&self, file: StateFile) -> Result<Option<(Vec<u8>, u64)>, StoreError> {
        let path = self.path(file);
        self.fs
            .read_prefix(&path, MAX_FILE_BYTES + 1)
            .map_err(|source| StoreError::Read { path, source })
    }
}

fn write_error(path: &Path, step: WriteStep, source: io::Error) -> StoreError {
    StoreError::Write {
        path: path.to_owned(),
        step,
        source,
    }
}

/// A write that ran out of space is [`StoreError::Full`]: the free space
/// changed after the check, or the check could not see a quota.
fn full_or(path: &Path, step: WriteStep, source: io::Error, need: u64) -> StoreError {
    if source.kind() == io::ErrorKind::StorageFull {
        return StoreError::Full {
            path: path.to_owned(),
            need,
            free: 0,
        };
    }
    write_error(path, step, source)
}

/// The file system of the machine.
#[derive(Debug, Clone, Copy, Default)]
pub struct RealFs;

impl StateFs for RealFs {
    fn free_bytes(&self, dir: &Path) -> io::Result<u64> {
        let mut at = dir;
        loop {
            match rustix::fs::statvfs(at) {
                Ok(stat) => return Ok(free_of(&stat)),
                Err(e) if e == rustix::io::Errno::NOENT => {
                    at = at.parent().ok_or_else(|| io::Error::from(e))?;
                }
                Err(e) => return Err(e.into()),
            }
        }
    }

    fn make_folder(&self, dir: &Path) -> io::Result<()> {
        match std::fs::symlink_metadata(dir) {
            Ok(meta) if meta.is_dir() => Ok(()),
            Ok(_) => Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "a link or a file is at the path of the states folder",
            )),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                std::fs::create_dir(dir)?;
                if let Some(parent) = dir.parent() {
                    std::fs::File::open(parent)?.sync_all()?;
                }
                Ok(())
            }
            Err(e) => Err(e),
        }
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        std::fs::remove_file(path)
    }

    fn write_new(&self, path: &Path, bytes: &[u8]) -> Result<(), (WriteStep, io::Error)> {
        use std::io::Write as _;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|e| (WriteStep::Create, e))?;
        file.write_all(bytes).map_err(|e| (WriteStep::Write, e))?;
        file.sync_all().map_err(|e| (WriteStep::Sync, e))
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        std::fs::rename(from, to)
    }

    fn sync_folder(&self, dir: &Path) -> io::Result<()> {
        std::fs::File::open(dir)?.sync_all()
    }

    fn read_prefix(&self, path: &Path, max: usize) -> io::Result<Option<(Vec<u8>, u64)>> {
        use std::io::Read as _;
        let meta = match std::fs::symlink_metadata(path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        if !meta.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the state file is a link or not a regular file",
            ));
        }
        let file = std::fs::File::open(path)?;
        let len = file.metadata()?.len();
        let mut bytes = Vec::new();
        file.take(max as u64).read_to_end(&mut bytes)?;
        Ok(Some((bytes, len)))
    }
}

// The field types differ: u64 on Linux, u32 and c_ulong in the libc of
// macOS, where the tests also run.
#[allow(clippy::useless_conversion)]
fn free_of(stat: &rustix::fs::StatVfs) -> u64 {
    u64::from(stat.f_bavail).saturating_mul(u64::from(stat.f_frsize))
}

#[cfg(test)]
pub(crate) mod fake {
    //! A file system in memory that can stop at a step and can be full.

    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::io;
    use std::path::{Path, PathBuf};
    use std::rc::Rc;

    use super::{StateFs, WriteStep};

    #[derive(Debug, Default)]
    pub(crate) struct Disk {
        pub(crate) files: BTreeMap<PathBuf, Vec<u8>>,
        pub(crate) folders: Vec<PathBuf>,
        /// Free bytes. Every file takes its length.
        pub(crate) free: u64,
        /// The write stops with an error at this step, as a crash or a
        /// power cut there: what is on the disk stays.
        pub(crate) stop_at: Option<WriteStep>,
        /// At `Write`, the bytes written before the stop.
        pub(crate) written_before_stop: usize,
    }

    #[derive(Debug, Clone, Default)]
    pub(crate) struct FakeFs(pub(crate) Rc<RefCell<Disk>>);

    fn stop() -> io::Error {
        io::Error::other("stopped")
    }

    impl FakeFs {
        pub(crate) fn with_free(free: u64) -> Self {
            let fs = Self::default();
            fs.0.borrow_mut().free = free;
            fs
        }

        fn stops(&self, step: WriteStep) -> bool {
            self.0.borrow().stop_at == Some(step)
        }
    }

    impl StateFs for FakeFs {
        fn free_bytes(&self, _dir: &Path) -> io::Result<u64> {
            if self.stops(WriteStep::Space) {
                return Err(stop());
            }
            Ok(self.0.borrow().free)
        }

        fn make_folder(&self, dir: &Path) -> io::Result<()> {
            if self.stops(WriteStep::Folder) {
                return Err(stop());
            }
            let mut disk = self.0.borrow_mut();
            if !disk.folders.iter().any(|f| f == dir) {
                disk.folders.push(dir.to_owned());
            }
            Ok(())
        }

        fn remove(&self, path: &Path) -> io::Result<()> {
            if self.stops(WriteStep::RemoveTemp) {
                return Err(stop());
            }
            let mut disk = self.0.borrow_mut();
            match disk.files.remove(path) {
                Some(old) => {
                    disk.free += old.len() as u64;
                    Ok(())
                }
                None => Err(io::ErrorKind::NotFound.into()),
            }
        }

        fn write_new(&self, path: &Path, bytes: &[u8]) -> Result<(), (WriteStep, io::Error)> {
            let mut disk = self.0.borrow_mut();
            if disk.stop_at == Some(WriteStep::Create) {
                return Err((WriteStep::Create, stop()));
            }
            if disk.files.contains_key(path) {
                return Err((WriteStep::Create, io::ErrorKind::AlreadyExists.into()));
            }
            let room = usize::try_from(disk.free).unwrap_or(usize::MAX);
            let (len, fault) = if disk.stop_at == Some(WriteStep::Write) {
                (disk.written_before_stop.min(bytes.len()), Some(stop()))
            } else if bytes.len() > room {
                (room, Some(io::ErrorKind::StorageFull.into()))
            } else {
                (bytes.len(), None)
            };
            disk.free -= len as u64;
            disk.files.insert(path.to_owned(), bytes[..len].to_vec());
            if let Some(fault) = fault {
                return Err((WriteStep::Write, fault));
            }
            if disk.stop_at == Some(WriteStep::Sync) {
                return Err((WriteStep::Sync, stop()));
            }
            Ok(())
        }

        fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
            if self.stops(WriteStep::Rename) {
                return Err(stop());
            }
            let mut disk = self.0.borrow_mut();
            let bytes = disk.files.remove(from).ok_or(io::ErrorKind::NotFound)?;
            if let Some(old) = disk.files.insert(to.to_owned(), bytes) {
                disk.free += old.len() as u64;
            }
            Ok(())
        }

        fn sync_folder(&self, _dir: &Path) -> io::Result<()> {
            if self.stops(WriteStep::SyncFolder) {
                return Err(stop());
            }
            Ok(())
        }

        fn read_prefix(&self, path: &Path, max: usize) -> io::Result<Option<(Vec<u8>, u64)>> {
            let disk = self.0.borrow();
            Ok(disk.files.get(path).map(|bytes| {
                let len = bytes.len() as u64;
                (bytes[..bytes.len().min(max)].to_vec(), len)
            }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::FakeFs;
    use super::*;
    use crate::states::format::{StateHeader, StatePicture, encode};

    const GB: u64 = 1 << 30;

    fn identity() -> StateIdentity {
        StateIdentity {
            core_id: "core".to_owned(),
            core_version: "1".to_owned(),
            platform: "aarch64".to_owned(),
            game: "nes/Game".to_owned(),
            platform_bound: false,
        }
    }

    fn file(sequence: u64, fill: u8) -> Vec<u8> {
        let header = StateHeader {
            saved_at_s: 0,
            sequence,
            disc: None,
            core_id: "core".to_owned(),
            core_version: "1".to_owned(),
            platform: "aarch64".to_owned(),
            game: "nes/Game".to_owned(),
            picture: Some(StatePicture::black()),
        };
        let mut out = Vec::new();
        encode(&header, &[fill; 5000], &mut out).unwrap();
        out
    }

    fn store(fs: &FakeFs) -> StateStore<FakeFs> {
        StateStore::new(fs.clone(), PathBuf::from("/saves/nes/Game.states"))
    }

    fn sequence_of(store: &StateStore<FakeFs>) -> Option<u64> {
        match store.info(StateFile::Slot(1), &identity(), None) {
            SlotInfo::Used(p) => Some(p.header.sequence),
            _ => None,
        }
    }

    #[test]
    fn the_names_of_the_files() {
        assert_eq!(StateFile::Slot(1).name(), "slot-01.state");
        assert_eq!(StateFile::Slot(10).name(), "slot-10.state");
        assert_eq!(StateFile::Resume.name(), "resume.state");
    }

    #[test]
    fn a_write_makes_the_folder_and_the_file() {
        let fs = FakeFs::with_free(GB);
        let store = store(&fs);
        assert_eq!(
            store.info(StateFile::Slot(1), &identity(), None),
            SlotInfo::Empty
        );
        let written = store.write(StateFile::Slot(1), &file(1, 3)).unwrap();
        assert!(written.free_bytes.unwrap() < GB);
        assert_eq!(sequence_of(&store), Some(1));
        let disk = fs.0.borrow();
        assert_eq!(disk.folders, [PathBuf::from("/saves/nes/Game.states")]);
        assert_eq!(disk.files.len(), 1, "no temp file stays");
    }

    /// A stop at each step of a write over a good state: the older state
    /// still loads, and the next write succeeds.
    #[test]
    fn a_stop_at_each_step_keeps_the_older_state() {
        use WriteStep::*;
        for step in [Space, Folder, RemoveTemp, Create, Write, Sync, Rename] {
            let fs = FakeFs::with_free(GB);
            let store = store(&fs);
            store.write(StateFile::Slot(1), &file(1, 1)).unwrap();
            {
                let mut disk = fs.0.borrow_mut();
                disk.stop_at = Some(step);
                disk.written_before_stop = 100;
            }
            assert!(
                store.write(StateFile::Slot(1), &file(2, 2)).is_err(),
                "{step:?}"
            );
            assert_eq!(sequence_of(&store), Some(1), "{step:?}");
            let (bytes, len) = store.read(StateFile::Slot(1)).unwrap().unwrap();
            let parsed = format::parse(&bytes, len).unwrap();
            let mut state = Vec::new();
            format::decode(&bytes, &parsed, &mut state).unwrap();
            assert_eq!(state, [1; 5000], "{step:?}");
            fs.0.borrow_mut().stop_at = None;
            store.write(StateFile::Slot(1), &file(3, 3)).unwrap();
            assert_eq!(sequence_of(&store), Some(3), "{step:?}");
        }
    }

    /// A stop after the rename, before the folder sync: the new state is
    /// there.
    #[test]
    fn a_stop_at_the_folder_sync_has_the_new_state() {
        let fs = FakeFs::with_free(GB);
        let store = store(&fs);
        store.write(StateFile::Slot(1), &file(1, 1)).unwrap();
        fs.0.borrow_mut().stop_at = Some(WriteStep::SyncFolder);
        assert!(store.write(StateFile::Slot(1), &file(2, 2)).is_err());
        assert_eq!(sequence_of(&store), Some(2));
    }

    /// A temp file that a crash left is removed by the next write, and is
    /// never read as a state.
    #[test]
    fn a_left_temp_file_is_replaced() {
        let fs = FakeFs::with_free(GB);
        let store = store(&fs);
        fs.0.borrow_mut().files.insert(
            PathBuf::from("/saves/nes/Game.states/slot-01.state.tmp"),
            vec![9; 10],
        );
        assert_eq!(
            store.info(StateFile::Slot(1), &identity(), None),
            SlotInfo::Empty
        );
        store.write(StateFile::Slot(1), &file(1, 1)).unwrap();
        assert_eq!(fs.0.borrow().files.len(), 1);
    }

    #[test]
    fn a_full_disk_writes_nothing() {
        let fs = FakeFs::with_free(GB);
        let store = store(&fs);
        store.write(StateFile::Slot(1), &file(1, 1)).unwrap();
        let before = fs.0.borrow().files.clone();
        fs.0.borrow_mut().free = 100;
        assert!(matches!(
            store.write(StateFile::Slot(2), &file(2, 2)),
            Err(StoreError::Full { .. })
        ));
        assert_eq!(fs.0.borrow().files, before);
    }

    /// The space check passes, but the disk fills during the write (a
    /// quota, another writer): full, and the older state stays.
    #[test]
    fn a_disk_that_fills_during_the_write_is_full() {
        let fs = FakeFs::with_free(GB);
        let store = store(&fs);
        store.write(StateFile::Slot(1), &file(1, 1)).unwrap();
        let tight = StateStore::new(TightFs(fs.clone()), PathBuf::from("/saves/nes/Game.states"));
        assert!(matches!(
            tight.write(StateFile::Slot(1), &file(2, 2)),
            Err(StoreError::Full { .. })
        ));
        assert_eq!(sequence_of(&store), Some(1));
        assert!(
            !fs.0
                .borrow()
                .files
                .contains_key(Path::new("/saves/nes/Game.states/slot-01.state.tmp"))
        );
    }

    /// Reports more room than the disk has.
    struct TightFs(FakeFs);

    impl StateFs for TightFs {
        fn free_bytes(&self, _dir: &Path) -> io::Result<u64> {
            Ok(u64::MAX)
        }
        fn make_folder(&self, dir: &Path) -> io::Result<()> {
            self.0.make_folder(dir)
        }
        fn remove(&self, path: &Path) -> io::Result<()> {
            self.0.remove(path)
        }
        fn write_new(&self, path: &Path, bytes: &[u8]) -> Result<(), (WriteStep, io::Error)> {
            self.0.0.borrow_mut().free = 10;
            self.0.write_new(path, bytes)
        }
        fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
            self.0.rename(from, to)
        }
        fn sync_folder(&self, dir: &Path) -> io::Result<()> {
            self.0.sync_folder(dir)
        }
        fn read_prefix(&self, path: &Path, max: usize) -> io::Result<Option<(Vec<u8>, u64)>> {
            self.0.read_prefix(path, max)
        }
    }

    #[test]
    fn bad_files_are_listed_with_their_fault_and_kept() {
        let fs = FakeFs::with_free(GB);
        let store = store(&fs);
        let good = file(1, 1);
        let dir = PathBuf::from("/saves/nes/Game.states");
        {
            let mut disk = fs.0.borrow_mut();
            disk.files
                .insert(dir.join("slot-01.state"), good[..good.len() / 2].to_vec());
            disk.files
                .insert(dir.join("slot-02.state"), vec![0x5A; 300]);
        }
        assert!(matches!(
            store.info(StateFile::Slot(1), &identity(), None),
            SlotInfo::Bad(StateFault::Damaged(_))
        ));
        assert!(matches!(
            store.info(StateFile::Slot(2), &identity(), None),
            SlotInfo::Bad(StateFault::Damaged(_))
        ));
        store.write(StateFile::Slot(3), &good).unwrap();
        let other = StateIdentity {
            core_version: "2".to_owned(),
            ..identity()
        };
        assert_eq!(
            store.info(StateFile::Slot(3), &other, None),
            SlotInfo::Bad(StateFault::OtherVersion)
        );
        let game = StateIdentity {
            game: "nes/Other".to_owned(),
            ..identity()
        };
        assert_eq!(
            store.info(StateFile::Slot(3), &game, None),
            SlotInfo::Bad(StateFault::OtherGame)
        );
        assert_eq!(fs.0.borrow().files.len(), 3, "nothing is removed");
    }

    #[test]
    fn the_real_file_system_writes_reads_and_refuses_a_link() {
        let dir = std::env::temp_dir().join(format!("neptron-states-{}", std::process::id()));
        // A leftover of an earlier run with the same process id.
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = StateStore::new(RealFs, dir.join("Game.states"));
        let good = file(4, 4);
        store.write(StateFile::Slot(2), &good).unwrap();
        assert!(matches!(
            store.info(StateFile::Slot(2), &identity(), None),
            SlotInfo::Used(_)
        ));
        let (bytes, len) = store.read(StateFile::Slot(2)).unwrap().unwrap();
        assert_eq!((bytes, len), (good.clone(), good.len() as u64));
        assert!(RealFs.free_bytes(&dir.join("missing/below")).unwrap() > 0);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(
                store.path(StateFile::Slot(2)),
                store.path(StateFile::Slot(3)),
            )
            .unwrap();
            assert_eq!(
                store.info(StateFile::Slot(3), &identity(), None),
                SlotInfo::Unreadable
            );
            std::os::unix::fs::symlink(&dir, dir.join("Linked.states")).unwrap();
            let linked = StateStore::new(RealFs, dir.join("Linked.states"));
            assert!(linked.write(StateFile::Slot(1), &good).is_err());
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
