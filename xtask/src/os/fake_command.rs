//! Fake commands for the tests of the shell scripts of the image.
//!
//! macOS checks each new executable file the first time it runs. The check
//! takes about a second for one file, and tens of seconds when many tests
//! start new files at the same time, which is longer than the bounded
//! waits of the tests. A fake has the same text in every run, so each text
//! is written once, under its hash, in one shared folder, and a test links
//! the command name to that file. A known file starts in milliseconds.

use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Puts an executable file with `text` at `path`, as a symbolic link to
/// the shared copy of that text. An entry at `path` goes first, so a test
/// can replace a fake.
pub fn install(path: &Path, text: &str) {
    let shared = shared_copy(text);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    match std::fs::remove_file(path) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => panic!("{}: {e}", path.display()),
    }
    std::os::unix::fs::symlink(&shared, path).unwrap();
}

/// The shared file of `text`. It is read-only, so a test that writes
/// through a link fails and cannot change the fake of another test.
fn shared_copy(text: &str) -> PathBuf {
    let store = std::env::temp_dir().join("xtask-fake-commands");
    std::fs::create_dir_all(&store).unwrap();
    let file = store.join(crate::sha256::hex(text.as_bytes()));
    if std::fs::read(&file).is_ok_and(|bytes| bytes == text.as_bytes()) {
        return file;
    }
    // Test processes and test threads can write the same text at the same
    // time: each writes its own temp file, and a hard link puts it in
    // place only when no copy is there yet.
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let tmp = store.join(format!(
        ".{}.{}.{}",
        file.file_name().unwrap().to_string_lossy(),
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&tmp, text).unwrap();
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o555)).unwrap();
    match std::fs::hard_link(&tmp, &file) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            let bytes = std::fs::read(&file).unwrap();
            if bytes != text.as_bytes() {
                // A damaged copy from an earlier run: put the new one in
                // its place.
                std::fs::rename(&tmp, &file).unwrap();
                return file;
            }
        }
        Err(e) => panic!("{}: {e}", file.display()),
    }
    std::fs::remove_file(&tmp).unwrap();
    file
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fake_runs_and_a_second_install_replaces_it() {
        let dir = std::env::temp_dir().join(format!("xtask-fake-{}", std::process::id()));
        // A run before this one can leave the folder; it may not exist.
        let _ = std::fs::remove_dir_all(&dir);
        let fake = dir.join("bin/hello");
        install(&fake, "#!/bin/sh\necho one \"$@\"\n");
        let out = std::process::Command::new(&fake).arg("x").output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), "one x\n");
        install(&fake, "#!/bin/sh\necho two\n");
        let out = std::process::Command::new(&fake).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), "two\n");
        let mode = std::fs::metadata(&fake).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o555, "a shared copy is read-only");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_same_text_shares_one_file() {
        let text = "#!/bin/sh\nexit 0\n";
        assert_eq!(shared_copy(text), shared_copy(text));
        assert_ne!(shared_copy(text), shared_copy("#!/bin/sh\nexit 1\n"));
    }
}
