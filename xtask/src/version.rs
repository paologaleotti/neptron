//! `cargo xtask release-version`: the check that a release tag names the
//! version of the workspace.
//!
//! The `version` key of `[workspace.package]` in the root `Cargo.toml` is
//! the one source of the version. Every crate of the workspace takes it
//! (`version.workspace = true`), so it is the version that this program was
//! built with.

use crate::release;

/// An error of `release-version`.
#[derive(Debug, thiserror::Error)]
pub enum VersionError {
    /// The arguments are wrong.
    #[error("{0}\nusage: {USAGE}")]
    Usage(String),
    /// The tag is not `v` and a version.
    #[error("{0:?} is not a release tag (v0.1.0, v0.2.0-rc.1)")]
    BadTag(String),
    /// The tag names a version that is not the workspace version.
    #[error(
        "the tag {tag} names version {tagged}, but the workspace version of its commit is \
         {workspace} (root Cargo.toml, [workspace.package]); a release tag names a commit \
         that carries its version"
    )]
    Mismatch {
        /// The tag.
        tag: String,
        /// The version that the tag names.
        tagged: String,
        /// The workspace version.
        workspace: String,
    },
}

/// The usage of the command.
pub const USAGE: &str = "cargo xtask release-version --tag vX.Y.Z";

/// The workspace version that this program was built with.
pub const WORKSPACE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Checks that `tag` is a release tag whose version is exactly `workspace`.
/// A pre-release tag needs the same pre-release part in the workspace
/// version, so the programs of a release show the version of its tag.
pub fn check_tag(tag: &str, workspace: &str) -> Result<(), VersionError> {
    if !release::is_release_tag(tag) {
        return Err(VersionError::BadTag(tag.to_owned()));
    }
    let tagged = tag.trim_start_matches('v');
    if tagged != workspace {
        return Err(VersionError::Mismatch {
            tag: tag.to_owned(),
            tagged: tagged.to_owned(),
            workspace: workspace.to_owned(),
        });
    }
    Ok(())
}

/// Runs `release-version` with `args`: checks the tag against the
/// workspace version and prints one line when they agree.
pub fn run(args: &[&str]) -> Result<(), VersionError> {
    let tag = match args {
        ["--tag", tag] => *tag,
        _ => return Err(VersionError::Usage(format!("wrong arguments {args:?}"))),
    };
    check_tag(tag, WORKSPACE_VERSION)?;
    println!("release {tag} names the workspace version {WORKSPACE_VERSION}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
    }

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    #[test]
    fn a_tag_of_the_workspace_version_passes() {
        assert!(check_tag("v0.1.0", "0.1.0").is_ok());
        assert!(check_tag("v10.20.30", "10.20.30").is_ok());
        assert!(check_tag("v0.2.0-rc.1", "0.2.0-rc.1").is_ok());
        assert!(run(&["--tag", &format!("v{WORKSPACE_VERSION}")]).is_ok());
    }

    #[test]
    fn a_tag_of_another_version_is_refused() {
        let err = check_tag("v0.1.1", "0.1.0").unwrap_err();
        assert!(
            matches!(
                &err,
                VersionError::Mismatch { tag, tagged, workspace }
                    if tag == "v0.1.1" && tagged == "0.1.1" && workspace == "0.1.0"
            ),
            "{err:?}"
        );
        let text = err.to_string();
        assert!(text.contains("v0.1.1") && text.contains("0.1.0"), "{text}");
        assert!(text.contains("root Cargo.toml"), "{text}");
        for (tag, workspace) in [
            ("v0.2.0", "0.1.0"),
            ("v1.0.0", "1.0.1"),
            ("v0.1.0", "0.1.0-dev"),
        ] {
            assert!(
                matches!(
                    check_tag(tag, workspace),
                    Err(VersionError::Mismatch { .. })
                ),
                "{tag} {workspace}"
            );
        }
    }

    #[test]
    fn a_pre_release_tag_needs_the_same_pre_release_version() {
        for (tag, workspace) in [
            ("v0.2.0-rc1", "0.2.0"),
            ("v0.2.0-rc1", "0.2.0-rc2"),
            ("v0.2.0-rc1", "0.2.0-rc.1"),
            ("v0.2.0", "0.2.0-rc1"),
        ] {
            assert!(
                matches!(
                    check_tag(tag, workspace),
                    Err(VersionError::Mismatch { .. })
                ),
                "{tag} {workspace}"
            );
        }
        assert!(check_tag("v0.2.0-rc1", "0.2.0-rc1").is_ok());
    }

    #[test]
    fn a_malformed_tag_is_refused_before_the_version_is_compared() {
        for tag in ["0.1.0", "v0.1", "v0.1.0.0", "v0.1.0-", "vx.1.0", "main", ""] {
            assert!(
                matches!(check_tag(tag, "0.1.0"), Err(VersionError::BadTag(_))),
                "{tag}"
            );
        }
        for bad in [
            &[][..],
            &["--tag"],
            &["--tag", "v0.1.0", "x"],
            &["--nope", "v0.1.0"],
        ] {
            assert!(matches!(run(bad), Err(VersionError::Usage(_))), "{bad:?}");
        }
    }

    /// Every crate takes the version of `[workspace.package]`, so
    /// [`WORKSPACE_VERSION`] is that version and every program shows it.
    #[test]
    fn every_crate_takes_the_workspace_version() {
        let mut manifests = vec![root().join("xtask/Cargo.toml")];
        for group in ["crates", "apps", "tools"] {
            for entry in std::fs::read_dir(root().join(group)).unwrap() {
                let manifest = entry.unwrap().path().join("Cargo.toml");
                if manifest.is_file() {
                    manifests.push(manifest);
                }
            }
        }
        assert!(manifests.len() > 10, "{manifests:?}");
        for manifest in manifests {
            let text = read(&manifest);
            let package: Vec<&str> = text
                .lines()
                .skip_while(|l| l.trim() != "[package]")
                .skip(1)
                .take_while(|l| !l.starts_with('['))
                .collect();
            let versions: Vec<&&str> = package
                .iter()
                .filter(|l| l.trim_start().starts_with("version"))
                .collect();
            assert_eq!(
                versions,
                [&"version.workspace = true"],
                "{}",
                manifest.display()
            );
        }
    }
}
