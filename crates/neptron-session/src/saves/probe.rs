//! Whether the share works for saves: the mount that the storage script
//! reports, and a real write probe.

use std::io;
use std::path::{Path, PathBuf};

use super::fs::{SaveFs, parent_of, remove_if_there};

/// The name of the probe file in the saves folder of the share. A dot
/// name, so the library scan and a file manager skip it.
pub const PROBE_FILE: &str = ".neptron-probe";
/// The bytes that the probe writes.
pub const PROBE_BYTES: usize = 64;

/// The share partition as the storage script mounted it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShareMount {
    /// The partition, read-write.
    Partition,
    /// The partition, read-only: its check left errors.
    ReadOnly,
    /// A RAM folder: what is written there is lost at power-off.
    Ram,
    /// No status: a desktop run. The probe decides.
    Unknown,
}

/// Why the share does not work for saves.
#[derive(Debug, thiserror::Error)]
pub enum ProbeError {
    /// The share is a RAM folder.
    #[error("the share is a RAM folder, so a save there is lost at power-off")]
    Ram,
    /// The share is mounted read-only.
    #[error("the share partition is mounted read-only")]
    ReadOnly,
    /// A step of the probe failed.
    #[error("the write probe failed at {path} ({step}): {source}")]
    Step {
        /// The file or folder.
        path: PathBuf,
        /// The step.
        step: &'static str,
        /// The cause.
        #[source]
        source: io::Error,
    },
    /// The probe read back other bytes.
    #[error("the write probe read back other bytes from {path}")]
    Differs {
        /// The probe file.
        path: PathBuf,
    },
}

/// Decides whether the share works for saves: the mount first, then the
/// probe in `saves`, the saves folder of the share, which it makes when it
/// is missing. A share that works passes both.
///
/// # Errors
///
/// [`ProbeError`] says why the share does not work.
pub fn share_works(fs: &impl SaveFs, mount: ShareMount, saves: &Path) -> Result<(), ProbeError> {
    match mount {
        ShareMount::Ram => return Err(ProbeError::Ram),
        ShareMount::ReadOnly => return Err(ProbeError::ReadOnly),
        ShareMount::Partition | ShareMount::Unknown => {}
    }
    probe(fs, saves)
}

/// The write probe: make the folder, remove a left probe file, make it
/// with `create_new`, write [`PROBE_BYTES`], sync, read back and compare,
/// remove it, sync the folder.
///
/// # Errors
///
/// [`ProbeError::Step`] at the first step that fails, or
/// [`ProbeError::Differs`].
pub fn probe(fs: &impl SaveFs, saves: &Path) -> Result<(), ProbeError> {
    let step = |path: &Path, step: &'static str| {
        let path = path.to_owned();
        move |source| ProbeError::Step { path, step, source }
    };
    fs.make_folder(saves).map_err(step(saves, "folder"))?;
    let file = saves.join(PROBE_FILE);
    let bytes = probe_bytes();
    remove_if_there(fs, &file).map_err(step(&file, "remove"))?;
    fs.write_new(&file, &bytes).map_err(step(&file, "write"))?;
    let back = fs.read(&file, PROBE_BYTES).map_err(step(&file, "read"))?;
    let removed = fs.remove(&file).map_err(step(&file, "remove"));
    if back.as_deref() != Some(&bytes[..]) {
        return Err(ProbeError::Differs { path: file });
    }
    removed?;
    fs.sync_folder(parent_of(&file))
        .map_err(step(saves, "sync"))
}

fn probe_bytes() -> [u8; PROBE_BYTES] {
    let mut bytes = [0u8; PROBE_BYTES];
    for (i, b) in bytes.iter_mut().enumerate() {
        // Every byte value differs from its neighbours, so a cut or a
        // shifted read differs.
        *b = (i as u8).wrapping_mul(37).wrapping_add(11);
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::super::fake::FakeFs;
    use super::*;

    const SAVES: &str = "/share/saves";

    #[test]
    fn the_probe_passes_on_a_share_that_works() {
        let fs = FakeFs::with_folders(&["/share"]);
        fs.add_file("/share/saves/.neptron-probe", b"left by a stop");
        share_works(&fs, ShareMount::Partition, Path::new(SAVES)).unwrap();
        share_works(&fs, ShareMount::Unknown, Path::new(SAVES)).unwrap();
        assert!(fs.files().is_empty(), "the probe file goes");
        assert!(fs.disk().folders.contains(Path::new(SAVES)));
    }

    #[test]
    fn the_probe_fails_on_a_read_only_share() {
        let fs = FakeFs::with_folders(&["/share/saves"]);
        fs.disk().read_only = Some(PathBuf::from("/share"));
        let e = share_works(&fs, ShareMount::Partition, Path::new(SAVES)).unwrap_err();
        assert!(matches!(e, ProbeError::Step { step: "write", .. }), "{e}");
        let fs = FakeFs::with_folders(&["/share"]);
        fs.disk().read_only = Some(PathBuf::from("/share"));
        let e = share_works(&fs, ShareMount::Partition, Path::new(SAVES)).unwrap_err();
        assert!(matches!(e, ProbeError::Step { step: "folder", .. }), "{e}");
    }

    #[test]
    fn the_probe_fails_on_a_full_share() {
        let fs = FakeFs::with_folders(&["/share/saves"]);
        {
            let mut disk = fs.disk();
            disk.limited = Some(PathBuf::from("/share"));
            disk.free = 10;
        }
        let e = share_works(&fs, ShareMount::Partition, Path::new(SAVES)).unwrap_err();
        assert!(matches!(e, ProbeError::Step { step: "write", .. }), "{e}");
    }

    #[test]
    fn a_ram_share_or_a_read_only_mount_does_not_work() {
        let fs = FakeFs::with_folders(&["/share"]);
        assert!(matches!(
            share_works(&fs, ShareMount::Ram, Path::new(SAVES)),
            Err(ProbeError::Ram)
        ));
        assert!(matches!(
            share_works(&fs, ShareMount::ReadOnly, Path::new(SAVES)),
            Err(ProbeError::ReadOnly)
        ));
        assert_eq!(fs.disk().changes, 0, "no write on such a share");
    }
}
