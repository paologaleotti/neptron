//! The `.bak` copies of the files that a core writes in place itself: the
//! memory cards of a disc core, the NVRAM of an arcade board, the flash of
//! a console. NEPTRON does not write these files, so before the launch it
//! keeps a copy of each one whose content differs from its copy.
//!
//! The core writes in place, so a power cut can leave a damaged file of
//! full length. A file replaces its copy only when the last session of
//! the core folders ended with a clean unload ([`LastEnd::Clean`]); else
//! the copy stays, and its content also goes to a kept name.

use std::path::{Path, PathBuf};

use neptron_types::InPlacePattern;

use super::fs::{EntryKind, SaveFs, with_suffix, write_atomic};
use super::kept::keep_copy;

/// The longest file that the rule copies, in bytes. A larger file is left
/// alone and named in the report.
pub const KEPT_FILE_MAX_BYTES: usize = 16 * 1024 * 1024;

/// The name ending of a kept copy.
pub const KEPT_COPY_SUFFIX: &str = ".bak";

/// The patterns of the files that a core writes in place, in its save
/// folder and in its system folder. Empty for a core that writes none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeptFiles<'a> {
    /// The patterns under the save folder that the core gets.
    pub save: &'a [InPlacePattern],
    /// The patterns under the system folder that the core gets.
    pub system: &'a [InPlacePattern],
    /// The clean-unload marker of these core folders, under `state/`.
    /// With `None`, no session is known to end clean, so no file ever
    /// replaces a copy that differs.
    pub clean_marker: Option<&'a Path>,
}

/// How the last session of the core folders ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LastEnd {
    /// With a clean unload.
    Clean,
    /// Not known to be clean.
    Unknown,
}

/// What the rule did before a launch.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeptReport {
    /// The files whose copy the rule wrote.
    pub copied: Vec<PathBuf>,
    /// The files whose copy was already the same.
    pub same: usize,
    /// The files that the rule could not copy, with the reason.
    pub failed: Vec<(PathBuf, String)>,
    /// The files whose `.bak` content went to a kept name, with that name.
    pub kept: Vec<(PathBuf, PathBuf)>,
}

/// Keeps a `.bak` of each regular file under `root` that a pattern names.
/// A file with no copy gets one. A file whose content differs from its
/// copy replaces it only after a [`LastEnd::Clean`], and never when it is
/// empty or shorter than a copy that is not empty; else the copy stays,
/// and its content also goes to a kept name (`<file>.kept-<n>`). A copy
/// is written as temp file, sync, rename. The rule follows no link, reads
/// no copy or kept name as a file of its own, and never changes the file
/// itself. A name that is not UTF-8 is named in the report.
pub fn keep_copies(
    fs: &impl SaveFs,
    root: &Path,
    patterns: &[InPlacePattern],
    last_end: LastEnd,
) -> KeptReport {
    let mut report = KeptReport::default();
    for pattern in patterns {
        let name = pattern.name();
        let dir = pattern
            .folder()
            .map_or_else(|| root.to_path_buf(), |f| root.join(f));
        let entries = match fs.kind(&dir) {
            Ok(Some(EntryKind::Folder)) => match fs.list(&dir) {
                Ok(entries) => entries,
                Err(e) => {
                    report.failed.push((dir, format!("list: {e}")));
                    continue;
                }
            },
            Ok(_) => continue,
            Err(e) => {
                report.failed.push((dir, format!("look: {e}")));
                continue;
            }
        };
        for (file, kind) in entries {
            if kind != EntryKind::File {
                continue;
            }
            let Some(text) = file.to_str() else {
                report.failed.push((
                    dir.join(&file),
                    "the name is not UTF-8, so no pattern can name it".to_owned(),
                ));
                continue;
            };
            if is_own_file(text) || !matches(name, text) {
                continue;
            }
            keep_one(fs, &dir.join(text), last_end, &mut report);
        }
    }
    report
}

/// A copy, a kept name, or a temp file of a write.
fn is_own_file(name: &str) -> bool {
    let kept = name
        .rsplit_once(".kept-")
        .is_some_and(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    kept || name.ends_with(KEPT_COPY_SUFFIX) || name.ends_with(".tmp")
}

/// The rule for one file; the outcome goes into `report`.
///
/// A power cut while the core writes in place can leave the file damaged
/// at full length, or cut. So only a file of a clean session replaces a
/// copy that differs, and even then not when it is empty or shorter than
/// a copy that is not empty. A copy that is kept also goes to a kept name,
/// so no later launch can lose its content.
fn keep_one(fs: &impl SaveFs, path: &Path, last_end: LastEnd, report: &mut KeptReport) {
    let bytes = match fs.read(path, KEPT_FILE_MAX_BYTES) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return,
        Err(e) => {
            report.failed.push((path.to_owned(), e.to_string()));
            return;
        }
    };
    let copy = with_suffix(path, KEPT_COPY_SUFFIX);
    // A copy that cannot be read (a link, a folder, too large) is not a
    // good copy; the write below replaces it, or fails and says why.
    let old = fs.read(&copy, KEPT_FILE_MAX_BYTES).ok().flatten();
    match old {
        Some(old) if old == bytes => report.same += 1,
        Some(old) if last_end == LastEnd::Unknown => keep_old(fs, path, &old, report),
        Some(old) if !old.is_empty() && bytes.len() < old.len() => {
            report.failed.push((
                path.to_owned(),
                format!(
                    "the file has {} bytes and its copy {}; a cut file never replaces a good copy",
                    bytes.len(),
                    old.len()
                ),
            ));
            keep_old(fs, path, &old, report);
        }
        _ => match write_atomic(fs, &copy, &bytes) {
            Ok(()) => report.copied.push(path.to_owned()),
            Err(e) => report.failed.push((path.to_owned(), e.to_string())),
        },
    }
}

/// Puts the content of the copy of `path` under a kept name, once.
fn keep_old(fs: &impl SaveFs, path: &Path, old: &[u8], report: &mut KeptReport) {
    match keep_copy(fs, path, old, KEPT_FILE_MAX_BYTES) {
        Ok(kept) => report.kept.push((path.to_owned(), kept)),
        Err(e) => report.failed.push((
            path.to_owned(),
            format!("its copy stays, with no kept name: {e}"),
        )),
    }
}

/// Matches a file name against a pattern of `*`, `[...]` and literal
/// characters.
fn matches(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let n: Vec<char> = name.chars().collect();
    matches_at(&p, &n)
}

/// True when `c` is in the class: each character stands for itself, and
/// `x-y` for every character from `x` to `y`.
fn in_class(class: &[char], c: char) -> bool {
    let mut i = 0;
    while i < class.len() {
        if let (Some('-'), Some(&high)) = (class.get(i + 1), class.get(i + 2)) {
            if (class[i]..=high).contains(&c) {
                return true;
            }
            i += 3;
        } else {
            if class[i] == c {
                return true;
            }
            i += 1;
        }
    }
    false
}

fn matches_at(p: &[char], n: &[char]) -> bool {
    match p.first() {
        None => n.is_empty(),
        Some('*') => (0..=n.len()).any(|skip| matches_at(&p[1..], &n[skip..])),
        Some('[') => {
            let Some(end) = p.iter().position(|&c| c == ']') else {
                return false;
            };
            n.first().is_some_and(|c| in_class(&p[1..end], *c))
                && matches_at(&p[end + 1..], &n[1..])
        }
        Some(c) => n.first() == Some(c) && matches_at(&p[1..], &n[1..]),
    }
}

#[cfg(test)]
mod tests;
