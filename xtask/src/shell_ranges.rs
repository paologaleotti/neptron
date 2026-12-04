//! The check that no shell script of the image uses a range in a bracket
//! expression. A range such as `a-z` or `0-9` follows the locale of the
//! shell or the tool: in a UTF-8 locale it can match capital or accented
//! letters. The Linux runner of the gate runs in the C locale and never
//! shows that fault, so this static check finds it. A script lists the
//! characters one by one instead.

use std::path::{Path, PathBuf};

/// The folders of the image scripts, relative to the repository root.
pub const SCRIPT_DIRS: [&str; 2] = ["os/board", "os/package"];

/// Reads every shell script under [`SCRIPT_DIRS`] of `root` and returns one
/// violation per range, with the file and the line.
pub fn check(root: &Path) -> Vec<String> {
    let mut files = Vec::new();
    let mut errors = Vec::new();
    for dir in SCRIPT_DIRS {
        collect(&root.join(dir), &mut files, &mut errors);
    }
    files.sort();
    let mut v = errors;
    for path in files {
        let Ok(text) = std::fs::read_to_string(&path) else {
            // A file that is not UTF-8 text is not a shell script.
            continue;
        };
        if !is_shell_script(&path, &text) {
            continue;
        }
        let shown = path.strip_prefix(root).unwrap_or(&path).display();
        for (line, range) in ranges(&text) {
            v.push(format!(
                "shell: {shown}:{line} has the range {range} in a bracket expression, \
                 which follows the locale; list the characters one by one"
            ));
        }
    }
    v
}

/// True for a file named `*.sh`, a file with a `#!` line that names a
/// shell, or any file in a `libexec` or `init.d` folder: the image keeps
/// its scripts there, and a script that is sourced has no `#!` line.
pub fn is_shell_script(path: &Path, text: &str) -> bool {
    if path.extension().is_some_and(|e| e == "sh") {
        return true;
    }
    let in_script_dir = path
        .parent()
        .is_some_and(|dir| dir.iter().any(|d| d == "libexec" || d == "init.d"));
    if in_script_dir {
        return true;
    }
    let first = text.lines().next().unwrap_or("");
    first.starts_with("#!")
        && first
            .split(|c: char| c == '/' || c.is_whitespace())
            .any(|word| matches!(word, "sh" | "ash" | "bash" | "dash"))
}

/// The ranges in the bracket expressions of `text`, as (line from 1,
/// range). A range has two printable ASCII ends and a `-` between them;
/// a `-` first or last in the list is a member. Classes such as
/// `[:alpha:]` are members. A line whose first text is `#` is a comment
/// and is skipped. The test command `[` or `[[`, a word of its own at the
/// start of a word, is no bracket expression.
pub fn ranges(text: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if line.trim_start().starts_with('#') {
            continue;
        }
        let b = line.as_bytes();
        let mut i = 0;
        while i < b.len() {
            if b[i] != b'[' {
                i += 1;
                continue;
            }
            if let Some(after) = test_command(b, i) {
                i = after;
                continue;
            }
            match bracket(b, i + 1) {
                Some((members, end)) => {
                    found.extend(ranges_in(&members).map(|r| (index + 1, r)));
                    i = end;
                }
                None => i += 1,
            }
        }
    }
    found
}

/// One member of a bracket expression: a byte, or a class such as
/// `[:alpha:]`, `[.a.]` or `[=a=]`, which is never the end of a range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Member {
    Byte(u8),
    Class,
}

/// When the `[` at `at` is the test command (`[` or `[[` with a blank
/// after it, at the start of a line or after a blank or one of `;&|(!`),
/// the index after it.
fn test_command(b: &[u8], at: usize) -> Option<usize> {
    let word_start =
        at == 0 || matches!(b[at - 1], b' ' | b'\t' | b';' | b'&' | b'|' | b'(' | b'!');
    let len = if b.get(at + 1) == Some(&b'[') { 2 } else { 1 };
    let blank_after = matches!(b.get(at + len), None | Some(b' ' | b'\t'));
    (word_start && blank_after).then_some(at + len)
}

/// The members of the bracket expression whose body starts at `start`
/// (after its `[`), and the index after its `]`; `None` with no `]`.
fn bracket(b: &[u8], start: usize) -> Option<(Vec<Member>, usize)> {
    let mut i = start;
    if matches!(b.get(i), Some(b'!' | b'^')) {
        i += 1;
    }
    let mut members = Vec::new();
    // A `]` first in the list is a member.
    if b.get(i) == Some(&b']') {
        members.push(Member::Byte(b']'));
        i += 1;
    }
    while i < b.len() {
        match (b[i], b.get(i + 1)) {
            (b']', _) => return Some((members, i + 1)),
            (b'[', Some(&kind @ (b':' | b'.' | b'='))) => {
                let close = [kind, b']'];
                let end = b[i + 2..].windows(2).position(|w| w == close)?;
                members.push(Member::Class);
                i += 2 + end + 2;
            }
            (byte, _) => {
                members.push(Member::Byte(byte));
                i += 1;
            }
        }
    }
    None
}

fn ranges_in(members: &[Member]) -> impl Iterator<Item = String> + '_ {
    members.windows(3).filter_map(|w| match w {
        [Member::Byte(from), Member::Byte(b'-'), Member::Byte(to)]
            if is_end(*from) && is_end(*to) =>
        {
            Some(format!("{}-{}", *from as char, *to as char))
        }
        _ => None,
    })
}

/// A byte that can end a range: printable ASCII, the space included.
fn is_end(byte: u8) -> bool {
    (b' '..=b'~').contains(&byte)
}

fn collect(dir: &Path, files: &mut Vec<PathBuf>, errors: &mut Vec<String>) {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => {
            errors.push(format!("shell: cannot read {}: {e}", dir.display()));
            return;
        }
    };
    for entry in entries {
        let Ok(entry) = entry else { continue };
        let path = entry.path();
        match entry.file_type() {
            Ok(t) if t.is_dir() => collect(&path, files, errors),
            Ok(t) if t.is_file() => files.push(path),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_in_each_kind_of_bracket_expression_is_found() {
        let text = "#!/bin/sh\n\
                    case $1 in *[!a-z]*) ;; esac\n\
                    x=${y%%[0-9]*}\n\
                    grep -q '[A-Z]' f\n\
                    sed 's/[^a-fA-F]//' f\n\
                    awk '/[0-9]+/' f\n";
        let found: Vec<_> = ranges(text)
            .into_iter()
            .map(|(l, r)| format!("{l} {r}"))
            .collect();
        assert_eq!(
            found,
            ["2 a-z", "3 0-9", "4 A-Z", "5 a-f", "5 A-F", "6 0-9"]
        );
    }

    #[test]
    fn clean_text_has_no_range() {
        let text = "#!/bin/sh\n\
                    # a comment with [a-z] is no code\n\
                    case $1 in *[!0123456789abcdef-]*) ;; esac\n\
                    [ -e \"$x/rootfs-overlay\" ] && echo a-b\n\
                    if [ \"$a\" != \"b-c\" ]; then :; fi\n\
                    sed 's/[^ ]*[- ]//' f\n\
                    case $1 in *[]a-]*) ;; esac\n\
                    grep '[[:digit:]]' f\n";
        assert_eq!(ranges(text), []);
    }

    #[test]
    fn a_closing_bracket_first_is_a_member() {
        assert_eq!(ranges("x=[]0-9]\n"), [(1, "0-9".to_owned())]);
        assert_eq!(ranges("x=[!]a-c]\n"), [(1, "a-c".to_owned())]);
    }

    #[test]
    fn a_range_after_a_class_or_with_other_printable_ends_is_found() {
        assert_eq!(
            ranges("case $1 in *[![:alpha:]a-z]*) ;; esac\n"),
            [(1, "a-z".to_owned())]
        );
        assert_eq!(ranges("x=${y#[[.-.]0-9]}\n"), [(1, "0-9".to_owned())]);
        assert_eq!(ranges("tr -d '[ -~]' < f\n"), [(1, " -~".to_owned())]);
        assert_eq!(ranges("sed 's/[+--]//' f\n"), [(1, "+--".to_owned())]);
    }

    #[test]
    fn blanks_at_both_ends_are_a_pattern_unless_it_is_the_test_command() {
        assert_eq!(ranges("sed 's/x[ a-z ]//' f\n"), [(1, "a-z".to_owned())]);
        assert_eq!(ranges("grep -q '=[ 0-9 ]' f\n"), [(1, "0-9".to_owned())]);
        let tests = "[ -e a-b ] && x=1\n\
                     if [ \"$a\" != \"b-c\" ]; then :; fi\n\
                     while ! [ -x a-b ]; do :; done\n\
                     x=1;[ -n a-b ] || [[ -e c-d ]]\n";
        assert_eq!(ranges(tests), []);
    }

    #[test]
    fn a_class_alone_or_an_open_bracket_is_no_range() {
        assert_eq!(ranges("grep '[[:digit:][:space:]]' f\n"), []);
        assert_eq!(ranges("echo '[a' 'b-c'\n"), []);
        assert_eq!(ranges("grep '[[:alpha:' f\n"), []);
    }

    #[test]
    fn scripts_are_found_by_name_by_their_first_line_or_by_their_folder() {
        assert!(is_shell_script(Path::new("post-build.sh"), ""));
        assert!(is_shell_script(Path::new("S06x"), "#!/bin/sh\n"));
        assert!(is_shell_script(Path::new("x"), "#!/usr/bin/env bash\n"));
        assert!(!is_shell_script(Path::new("x.mk"), "a-z\n"));
        assert!(!is_shell_script(
            Path::new("x.py"),
            "#!/usr/bin/env python3\n"
        ));
        assert!(is_shell_script(
            Path::new("os/board/common/rootfs-overlay/usr/libexec/neptron/mesa-cache"),
            "# Sourced by the launch scripts\n"
        ));
        assert!(is_shell_script(Path::new("etc/init.d/S10x"), "\n"));
        assert!(!is_shell_script(Path::new("etc/neptron/x.conf"), "\n"));
    }

    #[test]
    fn the_scripts_of_the_image_have_no_range() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        assert_eq!(check(&root), Vec::<String>::new());
    }
}
