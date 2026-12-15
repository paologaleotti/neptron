//! The read-back of the DPI pixel clock of a Raspberry Pi 3 and 4 from
//! `debugfs`, after a commit. The rate of `clk_rate` comes from the divider
//! register, so a wrong parent or a wrong divider shows in it; it does not
//! measure the wire.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use thiserror::Error;

/// The folder of the DPI clock in `debugfs`.
pub const DPI_CLOCK_FOLDER: &str = "/sys/kernel/debug/clk/dpi";

/// The longest file of the read, in bytes. A rate or a clock name is far
/// shorter; a longer file is not a clock file.
pub const CLOCK_FILE_LIMIT_BYTES: u64 = 64;

/// The DPI clock as the kernel reports it after a commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DpiClock {
    /// The rate, in hertz (`clk_rate`).
    pub rate_hz: u64,
    /// The parent (`clk_parent`).
    pub parent: String,
}

/// Why the read-back gives nothing.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DpiClockError {
    /// A file cannot be read: no `debugfs`, or a clock with another name.
    #[error("cannot read {path}: {error}")]
    Read {
        /// The file.
        path: PathBuf,
        /// The error of the read.
        error: String,
    },
    /// A file is longer than [`CLOCK_FILE_LIMIT_BYTES`].
    #[error("{path} is longer than {CLOCK_FILE_LIMIT_BYTES} bytes")]
    TooLong {
        /// The file.
        path: PathBuf,
    },
    /// The rate is not a whole number of hertz.
    #[error("{path} holds {text:?}, not a rate in hertz")]
    Rate {
        /// The file.
        path: PathBuf,
        /// Its text, trimmed.
        text: String,
    },
    /// The parent is empty.
    #[error("{path} names no parent")]
    Parent {
        /// The file.
        path: PathBuf,
    },
}

/// Reads `clk_rate` and `clk_parent` of the clock folder `folder`, such as
/// [`DPI_CLOCK_FOLDER`].
///
/// # Errors
///
/// [`DpiClockError`] for the first file that cannot be read, that is too
/// long or that does not parse.
pub fn read_dpi_clock(folder: &Path) -> Result<DpiClock, DpiClockError> {
    let path = folder.join("clk_rate");
    let text = read_text(&path)?;
    let rate_hz = text
        .parse()
        .map_err(|_| DpiClockError::Rate { path, text })?;
    let path = folder.join("clk_parent");
    let parent = read_text(&path)?;
    if parent.is_empty() {
        return Err(DpiClockError::Parent { path });
    }
    Ok(DpiClock { rate_hz, parent })
}

fn read_text(path: &Path) -> Result<String, DpiClockError> {
    let read_error = |e: std::io::Error| DpiClockError::Read {
        path: path.to_path_buf(),
        error: e.to_string(),
    };
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(read_error)?
        .take(CLOCK_FILE_LIMIT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(read_error)?;
    if u64::try_from(bytes.len()).map_or(true, |len| len > CLOCK_FILE_LIMIT_BYTES) {
        return Err(DpiClockError::TooLong {
            path: path.to_path_buf(),
        });
    }
    let text = String::from_utf8_lossy(&bytes);
    Ok(text.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A new empty folder for one test.
    fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("neptron-kms-clock-{}-{name}", std::process::id()));
        // A leftover of an earlier run with the same process id; absence is fine.
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the folder");
        dir
    }

    fn clock(name: &str, rate: &str, parent: &str) -> PathBuf {
        let dir = folder(name);
        std::fs::write(dir.join("clk_rate"), rate).expect("the rate");
        std::fs::write(dir.join("clk_parent"), parent).expect("the parent");
        dir
    }

    #[test]
    fn the_read_gives_the_rate_and_the_parent() {
        let dir = clock("ok", "6400000\n", "osc\n");
        assert_eq!(
            read_dpi_clock(&dir),
            Ok(DpiClock {
                rate_hz: 6_400_000,
                parent: "osc".to_owned(),
            })
        );
    }

    #[test]
    fn no_debugfs_is_a_read_error_with_its_path() {
        let dir = folder("none");
        let err = read_dpi_clock(&dir).expect_err("no file");
        assert!(
            matches!(&err, DpiClockError::Read { path, .. } if *path == dir.join("clk_rate")),
            "{err:?}"
        );
    }

    #[test]
    fn a_rate_that_is_not_a_number_is_refused() {
        let dir = clock("rate", "6.4 MHz\n", "osc\n");
        assert_eq!(
            read_dpi_clock(&dir),
            Err(DpiClockError::Rate {
                path: dir.join("clk_rate"),
                text: "6.4 MHz".to_owned(),
            })
        );
    }

    #[test]
    fn an_empty_parent_is_refused() {
        let dir = clock("parent", "6400000\n", "\n");
        assert_eq!(
            read_dpi_clock(&dir),
            Err(DpiClockError::Parent {
                path: dir.join("clk_parent"),
            })
        );
    }

    #[test]
    fn a_file_over_the_limit_is_refused_and_one_at_the_limit_is_read() {
        let at_limit = "1".repeat(usize::try_from(CLOCK_FILE_LIMIT_BYTES).expect("small"));
        let dir = clock("limit", &at_limit, "osc");
        assert!(matches!(
            read_dpi_clock(&dir),
            Err(DpiClockError::Rate { .. })
        ));
        let over = format!("{at_limit}1");
        let dir = clock("over", &over, "osc");
        assert_eq!(
            read_dpi_clock(&dir),
            Err(DpiClockError::TooLong {
                path: dir.join("clk_rate"),
            })
        );
    }
}
