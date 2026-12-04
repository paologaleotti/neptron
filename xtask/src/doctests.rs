//! The crates that the doctest step tests. `cargo test --doc` runs rustdoc
//! on each library of the workspace, and that costs minutes for the few
//! crates that have a doctest. The step passes only the crates whose
//! library can hold one. Too many crates is safe, too few is not, so the
//! scan selects a crate on any sign of a code block in its documentation.

use std::path::{Path, PathBuf};

use crate::load::LoadPolicy;
use crate::rules::{self, RulesError};

/// A library of the workspace and the Rust files under its `src/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Library {
    /// The package name.
    pub name: String,
    /// The text of each `.rs` file under `src/`.
    pub sources: Vec<String>,
}

/// The names of the libraries in `libraries` that can hold a doctest, in
/// the order given.
pub fn select(libraries: &[Library]) -> Vec<String> {
    libraries
        .iter()
        .filter(|lib| lib.sources.iter().any(|text| can_hold_doctest(text)))
        .map(|lib| lib.name.clone())
        .collect()
}

/// True when `text` has a doc comment line (`///` or `//!` after leading
/// blanks) that opens a code fence, an indented code block (four blanks
/// or a tab after the one blank of the comment, after an empty doc line),
/// a block doc comment, a `doc` attribute, which can hold a fence or
/// include a file such as a README, or an `include!` of other source.
pub fn can_hold_doctest(text: &str) -> bool {
    let mut after_empty_doc_line = false;
    text.lines().any(|line| {
        let line = line.trim_start();
        let doc_line = line
            .strip_prefix("///")
            .filter(|rest| !rest.starts_with('/'))
            .or_else(|| line.strip_prefix("//!"));
        if let Some(rest) = doc_line {
            let rest = rest.strip_prefix(' ').unwrap_or(rest);
            let indented = rest.starts_with("    ") || rest.starts_with('\t');
            let block = indented && after_empty_doc_line;
            let rest = rest.trim_start();
            after_empty_doc_line = rest.is_empty();
            return block || rest.starts_with("```") || rest.starts_with("~~~");
        }
        after_empty_doc_line = false;
        let attribute = line.starts_with("#[") || line.starts_with("#![");
        let doc_attribute = attribute && (line.contains("doc =") || line.contains("doc="));
        doc_attribute
            || line.starts_with("/**")
            || line.starts_with("/*!")
            || line.starts_with("include!(")
    })
}

/// The packages to pass to `cargo test --doc`: the selected workspace
/// libraries under `root`.
///
/// # Errors
///
/// [`RulesError`] when `cargo metadata` fails.
pub fn packages(root: &Path, policy: &LoadPolicy) -> Result<Vec<String>, RulesError> {
    let ws = rules::load(root, policy)?;
    let libraries: Vec<Library> = ws
        .members
        .iter()
        .filter(|p| p.target_roots.iter().any(|r| r.ends_with("src/lib.rs")))
        .map(|p| Library {
            name: p.name.clone(),
            sources: rust_files(&p.dir.join("src"))
                .iter()
                .filter_map(|f| std::fs::read_to_string(f).ok())
                .collect(),
        })
        .collect();
    Ok(select(&libraries))
}

/// The `.rs` files under `dir`, sorted. A folder that cannot be read adds
/// nothing.
fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(dir) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                todo.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lib(name: &str, text: &str) -> Library {
        Library {
            name: name.to_owned(),
            sources: vec!["//! A crate.\npub fn f() {}\n".to_owned(), text.to_owned()],
        }
    }

    #[test]
    fn a_crate_with_an_example_is_selected_and_one_without_is_not() {
        let with = lib(
            "with",
            "/// Adds.\n///\n///   ```\n/// assert_eq!(1 + 1, 2);\n/// ```\npub fn add() {}\n",
        );
        let module = lib(
            "module",
            "    //! ```compile_fail\n    //! x\n    //! ```\n",
        );
        let tilde = lib("tilde", "/// ~~~\n/// 1;\n/// ~~~\n");
        let indented = lib("indented", "/// Text.\n///\n///     let x = 1;\n");
        let text_fence = lib("text_fence", "/// ```text\n/// a\n/// ```\n");
        let without = lib("without", "/// Adds `1` and `2`.\npub fn add() {}\n");
        assert_eq!(
            select(&[with, module, tilde, indented, text_fence, without]),
            ["with", "module", "tilde", "indented", "text_fence"]
        );
    }

    #[test]
    fn a_fence_in_a_normal_comment_or_a_string_or_a_list_line_is_no_doctest() {
        for text in [
            "// ```\n// 1;\n// ```\n",
            "//// ```\n",
            "let s = \"/// ```\";\n",
            "/* ``` */\n",
            "fn f() {} // /// ```\n",
            "/// - a list item\n///     that goes on\n",
        ] {
            assert!(!can_hold_doctest(text), "{text:?}");
        }
    }

    #[test]
    fn a_doc_attribute_an_included_file_or_included_source_selects_the_crate() {
        for text in [
            "#![doc = include_str!(\"../README.md\")]\n",
            "#![cfg_attr(doc, doc = include_str!(\"../README.md\"))]\n",
            "    #[doc = \"```\\n1;\\n```\"]\n",
            "#[doc=\"x\"]\n",
            "/** A block doc comment. */\n",
            "/*! A block doc comment. */\n",
            "include!(concat!(env!(\"OUT_DIR\"), \"/rails.rs\"));\n",
        ] {
            assert!(can_hold_doctest(text), "{text:?}");
        }
    }

    /// The scan of the real tree. neptron-safety (two compile_fail
    /// examples) and neptron-settings (one example) have doctests today.
    #[test]
    fn the_crates_with_doctests_today_are_selected() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let policy = LoadPolicy::resolve(false, None, None).unwrap();
        let selected = packages(&root, &policy).unwrap();
        for name in ["neptron-safety", "neptron-settings"] {
            assert!(selected.iter().any(|s| s == name), "{name}: {selected:?}");
        }
        assert!(
            !selected.iter().any(|s| s == "neptron-types"),
            "neptron-types has no code block: {selected:?}"
        );
    }
}
