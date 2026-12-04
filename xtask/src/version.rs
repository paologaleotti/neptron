//! `cargo xtask release-version`: the check that a release tag names the
//! version of the workspace.
//!
//! The `version` key of `[workspace.package]` in the root `Cargo.toml` is
//! the one source of the version. Every crate of the workspace takes it
//! (`version.workspace = true`), so it is the version that this program was
//! built with. The Buildroot packages of the workspace and the notes of the
//! image read it with `os/package/neptron/workspace-version.sh`.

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
    use std::process::Command;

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

    fn workspace_version_sh(manifest: &Path) -> std::process::Output {
        workspace_version_sh_in(manifest, "C")
    }

    fn workspace_version_sh_in(manifest: &Path, locale: &str) -> std::process::Output {
        Command::new("sh")
            .arg(root().join("os/package/neptron/workspace-version.sh"))
            .arg(manifest)
            .env("LC_ALL", locale)
            .output()
            .unwrap()
    }

    /// A temporary manifest for the script, in a folder of its own.
    struct Manifest(PathBuf);

    impl Manifest {
        fn create(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("xtask-version-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Manifest(dir.join("Cargo.toml"))
        }

        /// The version that the script reads from `text` in `locale`, or
        /// its error message.
        fn read(&self, text: &str, locale: &str) -> Result<String, String> {
            std::fs::write(&self.0, text).unwrap();
            let out = workspace_version_sh_in(&self.0, locale);
            if out.status.success() {
                Ok(String::from_utf8_lossy(&out.stdout).into_owned())
            } else {
                Err(String::from_utf8_lossy(&out.stderr).into_owned())
            }
        }
    }

    impl Drop for Manifest {
        fn drop(&mut self) {
            if let Some(dir) = self.0.parent() {
                // A folder left in the system temp folder does no harm.
                let _ = std::fs::remove_dir_all(dir);
            }
        }
    }

    /// The locales of the checks: C, and UTF-8 locales where a range in a
    /// bracket can follow collation. A locale that the machine does not
    /// have falls back to C.
    const LOCALES: [&str; 3] = ["C", "en_US.UTF-8", "C.UTF-8"];

    #[test]
    fn the_image_build_reads_the_version_that_cargo_reads() {
        let out = workspace_version_sh(&root().join("Cargo.toml"));
        assert!(out.status.success(), "{out:?}");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            format!("{WORKSPACE_VERSION}\n")
        );
    }

    #[test]
    fn the_image_build_stops_on_a_version_that_it_cannot_read() {
        let manifest = Manifest::create("form");
        assert_eq!(
            manifest.read(
                "[workspace]\nmembers = []\n\n[workspace.package]\nedition = \"2024\"\n\
                 version = \"1.2.3-rc.1\" # the next one\n\n[workspace.dependencies]\n\
                 version = \"9.9.9\"\n",
                "C"
            ),
            Ok("1.2.3-rc.1\n".to_owned()),
            "the key of the table only, with a comment after it"
        );
        for (bad, message) in [
            ("[workspace]\n", "no line version"),
            ("[package]\nversion = \"1.0.0\"\n", "no line version"),
            (
                "[ workspace.package ]\nversion = \"1.0.0\"\n",
                "no line version = \"X.Y.Z\" in a table [workspace.package]",
            ),
            (
                "[workspace.package]\r\nversion = \"1.0.0\"\r\n",
                "CR LF line ends",
            ),
            (
                "[workspace.package]\nversion = '1.0.0'\n",
                "not in double quotes",
            ),
            (
                "[workspace.package]\nversion = \"1.0.0\"\nversion = \"1.0.1\"\n",
                "more than one version",
            ),
            (
                "[workspace.package]\nversion = \"1.0\"\n",
                "is not a version",
            ),
            (
                "[workspace.package]\nversion = \"1.0.0 \"\n",
                "is not a version",
            ),
            ("[workspace.package]\nversion = \"\"\n", "no line version"),
        ] {
            let err = manifest.read(bad, "C").expect_err(bad);
            assert!(err.contains(message), "{bad:?}: {err}");
        }
    }

    /// The check of the value lists its characters one by one, so it gives
    /// the same answer in every locale.
    #[test]
    fn the_version_check_is_the_same_in_every_locale() {
        let manifest = Manifest::create("locale");
        let text = |v: &str| format!("[workspace.package]\nversion = \"{v}\"\n");
        let every = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz.-";
        for locale in LOCALES {
            for good in [
                "0.1.0".to_owned(),
                "10.20.30".to_owned(),
                "9876543210.1.2".to_owned(),
                format!("1.2.3-{every}"),
            ] {
                assert_eq!(
                    manifest.read(&text(&good), locale),
                    Ok(format!("{good}\n")),
                    "{locale}"
                );
            }
            for bad in [
                "0.1.0-\u{e9}",
                "0.1.0-r\u{e9}c",
                "0.1.0-\u{c9}",
                "0.\u{b2}.0",
                "0.1.0-rc_1",
                "0.1.0-rc+1",
                "0.1.0-",
                "0.1.0.0",
                "0.1",
                "a.b.c",
                "0.1.0-rc 1",
            ] {
                let err = manifest.read(&text(bad), locale).expect_err(bad);
                assert!(err.contains("is not a version"), "{locale} {bad}: {err}");
            }
        }
    }

    /// The Rust packages of the image take the workspace version from
    /// external.mk, which reads it with workspace-version.sh.
    #[test]
    fn the_rust_packages_of_the_image_take_the_workspace_version() {
        let external = read(&root().join("os/external.mk"));
        assert!(
            external.contains(
                "NEPTRON_WORKSPACE_VERSION := $(shell sh \
                 $(BR2_EXTERNAL_NEPTRON_PATH)/package/neptron/workspace-version.sh \
                 $(NEPTRON_WORKSPACE)/Cargo.toml)"
            ),
            "external.mk reads the version"
        );
        assert!(external.contains("ifeq ($(NEPTRON_WORKSPACE_VERSION),)\n$(error "));
        let define = external.find("NEPTRON_WORKSPACE_VERSION :=").unwrap();
        let include = external.find("include $(sort").unwrap();
        assert!(define < include, "the packages see the version");
        for (package, prefix) in [
            ("neptron", "NEPTRON"),
            ("neptron-launch", "NEPTRON_LAUNCH"),
            ("neptronctl", "NEPTRONCTL"),
        ] {
            let mk = read(&root().join(format!("os/package/{package}/{package}.mk")));
            let line = format!("\n{prefix}_VERSION = $(NEPTRON_WORKSPACE_VERSION)\n");
            assert!(mk.contains(&line), "{package}.mk");
        }
    }

    fn files(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                files(&path, out);
            } else {
                out.push(path);
            }
        }
    }

    /// No file of the image build or of CI holds a copy of the version in
    /// a name that the build makes from it.
    #[test]
    fn the_image_build_and_ci_hold_no_copy_of_the_version() {
        let mut paths = Vec::new();
        for dir in ["os/package", "os/board", "os/configs", ".github"] {
            files(&root().join(dir), &mut paths);
        }
        paths.push(root().join("os/external.mk"));
        paths.push(root().join("os/README.md"));
        let names: Vec<String> = ["neptron", "neptronctl", "neptron-launch"]
            .iter()
            .map(|p| format!("{p}-{WORKSPACE_VERSION}"))
            .collect();
        let lines: Vec<String> = ["NEPTRON", "NEPTRON_LAUNCH", "NEPTRONCTL"]
            .iter()
            .map(|p| format!("{p}_VERSION = {WORKSPACE_VERSION}"))
            .collect();
        for path in paths {
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let at = path.display();
            for name in &names {
                assert!(
                    !text.contains(name.as_str()),
                    "{at} holds {name:?}; take the version from the root Cargo.toml"
                );
            }
            for line in text.lines().map(str::trim_start) {
                assert!(
                    !lines.iter().any(|l| line.starts_with(l.as_str())),
                    "{at} holds {line:?}; take the version from the root Cargo.toml"
                );
            }
        }
    }
}
