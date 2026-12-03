//! The write rule for user data and machine state: temp file, fsync,
//! rename, then fsync of the folder.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

/// Writes `bytes` to `path` so that a crash leaves the old file or the new
/// one. The folder is made when it is missing. An entry at the temporary
/// path is removed first, and the temporary file is made with
/// `create_new`, so the write never follows a link.
///
/// The sync of the folder comes after the rename, so the file holds the
/// new content then. A sync that fails is no failed write: the run log
/// gets one line, and a power cut before the kernel writes the folder can
/// still bring back the old file. The run log is standard error, where
/// [`crate::logbook`] writes too, so the line needs no log handle from
/// the caller.
///
/// # Errors
///
/// The error of the first step that failed, up to the rename. The file at
/// `path` then holds its old content.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_with(
        path,
        bytes,
        |dir| File::open(dir)?.sync_all(),
        |line| {
            // A line that cannot be written is lost: the file is written,
            // and the write must not fail over its log.
            let _ = writeln!(io::stderr(), "neptron: {line}");
        },
    )
}

/// [`write`] with the folder sync `sync` and the log `log`.
fn write_with(
    path: &Path,
    bytes: &[u8],
    sync: impl FnOnce(&Path) -> io::Result<()>,
    log: impl FnOnce(String),
) -> io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".tmp");
    let temp = dir.join(name);
    match fs::remove_file(&temp) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temp, path)?;
    if let Err(e) = sync(dir) {
        log(format!(
            "{} is written, but its folder did not sync: {e}",
            path.display()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_write_replaces_the_file_and_leaves_no_temp_file() {
        let dir = std::env::temp_dir().join(format!("neptron-atomic-{}", std::process::id()));
        let path = dir.join("sub").join("file.toml");
        write(&path, b"one").expect("first write");
        fs::write(dir.join("sub").join("file.toml.tmp"), b"stale").expect("stale temp");
        write(&path, b"two").expect("second write");
        assert_eq!(fs::read(&path).expect("read"), b"two");
        assert!(!dir.join("sub").join("file.toml.tmp").exists());
        // The folder is the test's own; a failed removal leaves a temp folder.
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_folder_sync_that_fails_after_the_rename_is_a_written_file() {
        let dir = std::env::temp_dir().join(format!("neptron-atomic-sync-{}", std::process::id()));
        let path = dir.join("file.toml");
        let mut lines = Vec::new();
        write_with(
            &path,
            b"new",
            |_| Err(io::Error::other("sync refused")),
            |line| lines.push(line),
        )
        .expect("the file holds the new content");
        assert_eq!(fs::read(&path).expect("read"), b"new");
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("sync refused"), "{lines:?}");
        // The folder is the test's own; a failed removal leaves a temp folder.
        let _ = fs::remove_dir_all(&dir);
    }
}
