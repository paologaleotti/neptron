//! The build record of a Buildroot output volume, and the decision which
//! packages of the output `os build` builds again.
//!
//! Buildroot builds a package once. It does not build it again when its
//! options, its patches or the files it reads change, and it never takes
//! the files of a package out of the target, staging or images folder. An
//! output from before such a change ends with an error or, worse, with old
//! packages and no error. So each build compares the inputs of today with
//! the record of the build before, and cleans what the change can reach.
//!
//! A `<package>-dirclean` builds a package again, but the files that its
//! old build installed stay. Buildroot lists the installed files of each
//! package, but that list is not complete: a reinstall lists only the files
//! whose time, inode, mode or size changed (BusyBox lists 7 of its files on
//! the Pi development volume), and a path that two packages install has one
//! owner. So no file is removed one by one. A change that can make a
//! package install fewer files or other names cleans the whole output: a
//! symbol that is no longer set, a symbol with another value, a package
//! with another version, source or provider, a dependency that is gone, a
//! patch that leaves the list of a package, a file that leaves a package
//! folder or the patch folder.
//! A change that only adds or rebuilds cleans the packages it reaches: a
//! symbol that is new, a dependency that is new, a changed file of the
//! checkout that a package reads (a fragment, a patch, a hash file, its
//! package folder). Such a package then installs its files again over the
//! old ones; a file that it no longer installs after an edit of its make
//! file or a patch stays, and only a full clean removes it.
//!
//! When the decision cannot tell what a change reaches, it cleans the whole
//! output.
//!
//! The record lives in the output volume, beside the files it describes: a
//! new or a removed volume takes its record with it, and every checkout
//! that builds in one volume reads the same record. A build writes it after
//! its clean steps and before the first package builds, so the record
//! always holds the inputs that every package in the output was built
//! from. A failed build keeps that true: the packages it built used the
//! inputs of the record, and the others are not built yet.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

/// The hash of a root that a build reads and that does not exist.
pub const MISSING: &str = "missing";

/// Where the record is in the output volume, as the container sees it.
pub const RECORD_PATH: &str = "/work/out/neptron-build-record";

/// The script of the inspection step, run in the container with the output
/// at `/work/out` after the configuration steps. It prints the sections
/// that [`parse_inspection`] reads: `@@built` when a build step of a
/// package left a stamp file (the configuration steps put only the
/// `buildroot-config` folder, with no stamp, in `build`), the record when
/// there is one, the merged `.config`, the JSON of `make show-info`, and for each
/// package the `BR2_` symbols that the make files of its package folder
/// name.
pub const INSPECT_SCRIPT: &str = r#"set -eu
cd /work/out
for stamp in build/*/.stamp_*; do if [ -e "$stamp" ]; then echo '@@built'; break; fi; done
if [ -f neptron-build-record ]; then echo '@@record'; cat neptron-build-record; fi
echo '@@config'
cat .config
make --no-print-directory -s -C /opt/buildroot O=/work/out show-info > /tmp/show-info.json
echo '@@show-info'
cat /tmp/show-info.json
echo '@@readers'
python3 -I -c '
import glob, json, re
info = json.load(open("/tmp/show-info.json"))
for name, package in sorted(info.items()):
    folder = package.get("package_dir")
    if not folder:
        continue
    if not folder.startswith("/"):
        folder = "/opt/buildroot/" + folder
    symbols = set()
    for path in glob.glob(folder + "/*.mk"):
        symbols.update(re.findall(r"BR2_[A-Za-z0-9_]+", open(path).read()))
    for symbol in sorted(symbols):
        print(name, symbol)
'"#;

/// The script that writes standard input to the record, through a
/// temporary file and a rename, so that a cut leaves the old record or the
/// new one. Its argument is [`RECORD_PATH`].
pub const WRITE_RECORD_SCRIPT: &str = r#"set -eu
cat > "$1.tmp"
mv -f "$1.tmp" "$1""#;

/// Why the state of an output cannot be read.
#[derive(Debug, thiserror::Error)]
pub enum StaleError {
    /// A line of the inspection comes before its first section.
    #[error("the inspection prints {line:?} before its first section")]
    NoSection {
        /// The line.
        line: String,
    },
    /// The inspection lacks a section.
    #[error("the inspection has no {section} section")]
    MissingSection {
        /// The section marker.
        section: &'static str,
    },
    /// A line of the readers section is not `<package> <symbol>`.
    #[error("the readers line {line:?} is not a package and a symbol")]
    BadReader {
        /// The line.
        line: String,
    },
    /// The output of `make show-info` is not JSON.
    #[error("the output of make show-info is not JSON: {source}")]
    ShowInfoJson {
        /// The parse error.
        source: serde_json::Error,
    },
    /// The output of `make show-info` is not an object of packages.
    #[error("the output of make show-info is not an object of packages")]
    ShowInfoShape,
    /// A package of `make show-info` lacks a field that the decision reads.
    #[error(
        "make show-info gives package {package} no {field:?} field, which the check of \
         the output needs"
    )]
    MissingField {
        /// The package.
        package: String,
        /// The field.
        field: &'static str,
    },
    /// A command printed text that is not UTF-8.
    #[error("the output of {cmd} is not UTF-8")]
    NotUtf8 {
        /// The command line.
        cmd: String,
    },
}

/// What the inspection step found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inspection {
    /// The state of the output before the build.
    pub last: Last,
    /// The merged `.config`.
    pub config: String,
    /// The JSON of `make show-info`.
    pub show_info: String,
    /// For each `BR2_` symbol, the packages whose make files name it.
    pub readers: BTreeMap<String, BTreeSet<String>>,
}

/// One package of the output, from the JSON of `make show-info`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    /// `target`, `host` or `rootfs`.
    pub kind: String,
    /// The packages it needs: build, download, extract and patch
    /// dependencies, the optional ones that are on included.
    pub dependencies: Vec<String>,
    /// The fields of `show-info` that decide its build, as one JSON line:
    /// the type, the virtual flag, the version, the dependencies, the
    /// providers, the sources, the patches, the hash files and the package
    /// folder.
    pub fingerprint: String,
    /// The files and folders of the checkout that it names, relative to
    /// the checkout: its package folder, hash files and patches in `os/`.
    pub files: Vec<String>,
}

/// A file or a folder of the checkout that a build reads, and what reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Root {
    /// The path relative to the checkout.
    pub path: String,
    /// What reads it.
    pub owner: Owner,
}

/// What reads a [`Root`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Owner {
    /// The configuration symbol that names it.
    Symbol(String),
    /// The package whose folder, hash file or patch it is.
    Package(String),
    /// Every package of the br2-external tree (`os/external.mk`).
    ExternalPackages,
    /// A rootfs overlay: copied again by every build, but a file that
    /// leaves it stays in the target folder.
    Overlay,
    /// A folder of `BR2_GLOBAL_PATCH_DIR`: `<folder>/<package>/...` holds
    /// the patches and hash files of that package.
    PatchDir,
    /// A post-build, post-fakeroot or post-image script. It changes the
    /// target or images folder in place, so a change of it cleans
    /// everything.
    Script,
    /// The folder of such a script: the `*.sh` files directly in it, which
    /// the script can call. They clean everything as the script does.
    ScriptFolder,
    /// A word of a symbol that names the br2-external tree or the checkout
    /// in a form that this module does not read. It cleans everything.
    Unread(String),
}

/// The inputs of one build of an output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// The Buildroot release and the SHA-256 of its archive.
    pub buildroot: String,
    /// The development container: its tag and its image id.
    pub container: String,
    /// Every set symbol of the merged `.config`, with its value.
    pub config: BTreeMap<String, String>,
    /// Every package, with its [`Package::fingerprint`].
    pub packages: BTreeMap<String, String>,
    /// The SHA-256 of every file under a [`Root`] that is not an overlay,
    /// `link:<target>` for a symbolic link, `missing` for a root that does
    /// not exist.
    pub files: BTreeMap<String, String>,
    /// Every file under a rootfs overlay.
    pub overlay: BTreeSet<String>,
}

/// One build of an output: its record, and what the decision needs to
/// follow a change of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Build {
    /// The record of the build.
    pub record: Record,
    /// The packages of the build.
    pub packages: BTreeMap<String, Package>,
    /// What reads each file of the record.
    pub roots: Vec<Root>,
    /// For each symbol, the packages whose make files name it.
    pub readers: BTreeMap<String, BTreeSet<String>>,
}

/// What the output holds before the build, from the inspection step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Last {
    /// No package is built yet.
    Empty,
    /// Packages are built, and no record says from which inputs.
    NoRecord,
    /// Packages are built, and this is the text of the record.
    Record(String),
}

/// What a build cleans before it builds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rebuild {
    /// Nothing changed that the output holds.
    Nothing {
        /// Why.
        reason: String,
    },
    /// These packages, with `<package>-dirclean`.
    Packages {
        /// The packages, sorted.
        packages: Vec<String>,
        /// The changes that reach them.
        reasons: Vec<String>,
    },
    /// The whole output, with `make clean`.
    Everything {
        /// Why.
        reason: String,
    },
}

impl Rebuild {
    /// One line for the log: what the build cleans and why.
    pub fn summary(&self) -> String {
        match self {
            Self::Nothing { reason } => format!("the output is current ({reason})"),
            Self::Packages { packages, reasons } => {
                let shown: Vec<&str> = reasons
                    .iter()
                    .take(SHOWN_REASONS)
                    .map(String::as_str)
                    .collect();
                let more = match reasons.len().saturating_sub(SHOWN_REASONS) {
                    0 => String::new(),
                    n => format!("; and {n} more changes"),
                };
                format!(
                    "builds {} packages again ({}): {}{more}",
                    packages.len(),
                    packages.join(", "),
                    shown.join("; ")
                )
            }
            Self::Everything { reason } => {
                format!("cleans the whole output and builds every package again: {reason}")
            }
        }
    }
}

/// Reads the output of [`INSPECT_SCRIPT`].
pub fn parse_inspection(text: &str) -> Result<Inspection, StaleError> {
    let mut built = false;
    let mut section = None;
    let mut parts: BTreeMap<&str, String> = BTreeMap::new();
    for line in text.lines() {
        match line {
            "@@built" => built = true,
            "@@record" | "@@config" | "@@show-info" | "@@readers" => {
                section = Some(line);
                parts.insert(line, String::new());
            }
            _ => {
                let Some(name) = section else {
                    return Err(StaleError::NoSection {
                        line: line.to_owned(),
                    });
                };
                let part = parts.entry(name).or_default();
                part.push_str(line);
                part.push('\n');
            }
        }
    }
    let mut take = |section: &'static str| {
        parts
            .remove(section)
            .ok_or(StaleError::MissingSection { section })
    };
    let config = take("@@config")?;
    let show_info = take("@@show-info")?;
    let mut readers: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for line in take("@@readers")?.lines() {
        let Some((package, symbol)) = line.split_once(' ') else {
            return Err(StaleError::BadReader {
                line: line.to_owned(),
            });
        };
        readers
            .entry(symbol.to_owned())
            .or_default()
            .insert(package.to_owned());
    }
    let last = match (built, parts.remove("@@record")) {
        (false, _) => Last::Empty,
        (true, None) => Last::NoRecord,
        (true, Some(record)) => Last::Record(record),
    };
    Ok(Inspection {
        last,
        config,
        show_info,
        readers,
    })
}

/// Parses the `.config` of an output: each set symbol and its value. A
/// symbol that is not set has no entry.
pub fn parse_config(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter(|l| l.starts_with("BR2_"))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect()
}

/// Parses the JSON of `make show-info`. Paths in the checkout start with
/// `checkout_mount`. Every package needs `type` and `dependencies`; a
/// package that is not virtual and not a root filesystem also needs
/// `version`, `downloads`, `patches`, `hashes` and `package_dir`, and a
/// virtual one `package_dir`. A missing field is an error, not an empty
/// value: the decision would miss the change it holds.
pub fn parse_show_info(
    json: &str,
    checkout_mount: &str,
) -> Result<BTreeMap<String, Package>, StaleError> {
    let value: Value =
        serde_json::from_str(json).map_err(|source| StaleError::ShowInfoJson { source })?;
    let object = value.as_object().ok_or(StaleError::ShowInfoShape)?;
    let prefix = format!("{checkout_mount}/");
    let mut packages = BTreeMap::new();
    for (name, info) in object {
        let need = |field: &'static str| {
            info.get(field).ok_or_else(|| StaleError::MissingField {
                package: name.clone(),
                field,
            })
        };
        let kind = need("type")?.as_str().unwrap_or_default().to_owned();
        let dependencies = strings(need("dependencies")?);
        let is_virtual = info.get("virtual").and_then(Value::as_bool) == Some(true);
        if kind == "rootfs" {
            packages.insert(
                name.clone(),
                Package {
                    fingerprint: serde_json::json!({"type": kind, "dependencies": dependencies})
                        .to_string(),
                    kind,
                    dependencies,
                    files: Vec::new(),
                },
            );
            continue;
        }
        let package_dir = need("package_dir")?.as_str().unwrap_or_default().to_owned();
        let full = |field: &'static str| {
            if is_virtual {
                Ok(info.get(field).cloned().unwrap_or(Value::Null))
            } else {
                need(field).cloned()
            }
        };
        let version = full("version")?;
        let mut sources: Vec<String> = full("downloads")?
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|d| d.get("source").and_then(Value::as_str))
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        sources.sort();
        let hashes = strings(&full("hashes")?);
        let patches = strings(&full("patches")?);
        let fingerprint = serde_json::json!({
            "type": kind,
            "virtual": is_virtual,
            "version": version,
            "dependencies": dependencies,
            "provides": strings(info.get("provides").unwrap_or(&Value::Null)),
            "sources": sources,
            "hashes": hashes,
            "patches": patches,
            "package_dir": package_dir,
        })
        .to_string();
        let files = hashes
            .iter()
            .chain(&patches)
            .chain([&package_dir])
            .filter_map(|p| p.strip_prefix(&prefix))
            .map(str::to_owned)
            .collect();
        packages.insert(
            name.clone(),
            Package {
                kind,
                dependencies,
                fingerprint,
                files,
            },
        );
    }
    Ok(packages)
}

/// The files and folders of the checkout that a build with `config` and
/// `packages` reads: `os/external.mk`; the folder of each package of the
/// br2-external tree (`external`, the folders of `os/package`); the paths
/// that a symbol names in the tree (each word of its value that starts
/// with `$(BR2_EXTERNAL_NEPTRON_PATH)/`), with the folder of each script
/// as a script root; and the files of each package that `show-info`
/// names. A symbol that every build applies again is left out, unless a
/// make file of a package names it; the rootfs overlay has its own rule. `checkout_mount` is where the container sees the
/// checkout: a word that names it, or names the tree in another form, is
/// an [`Owner::Unread`] root.
pub fn roots(
    config: &BTreeMap<String, String>,
    packages: &BTreeMap<String, Package>,
    external: &[String],
    readers: &BTreeMap<String, BTreeSet<String>>,
    checkout_mount: &str,
) -> Vec<Root> {
    let mut roots = vec![Root {
        path: EXTERNAL_MK.to_owned(),
        owner: Owner::ExternalPackages,
    }];
    for name in external {
        roots.push(Root {
            path: format!("{EXTERNAL_PACKAGES}/{name}"),
            owner: Owner::Package(name.clone()),
        });
    }
    for (symbol, value) in config {
        let owner = if symbol == OVERLAY {
            Owner::Overlay
        } else if symbol == PATCH_DIR {
            Owner::PatchDir
        } else if SCRIPTS.contains(&symbol.as_str()) {
            Owner::Script
        } else if skipped(symbol, readers) {
            continue;
        } else {
            Owner::Symbol(symbol.clone())
        };
        for word in value.trim_matches('"').split_whitespace() {
            if let Some(rest) = word.strip_prefix(EXTERNAL_VAR) {
                let path = format!("os{rest}");
                if owner == Owner::Script
                    && let Some((folder, _)) = path.rsplit_once('/')
                {
                    roots.push(Root {
                        path: folder.to_owned(),
                        owner: Owner::ScriptFolder,
                    });
                }
                roots.push(Root {
                    path,
                    owner: owner.clone(),
                });
            } else if word.contains("BR2_EXTERNAL") || word.contains(checkout_mount) {
                roots.push(Root {
                    path: word.to_owned(),
                    owner: Owner::Unread(symbol.clone()),
                });
            }
        }
    }
    for (name, package) in packages {
        for file in &package.files {
            roots.push(Root {
                path: file.clone(),
                owner: Owner::Package(name.clone()),
            });
        }
    }
    roots
}

/// The Buildroot release and archive hash that the `Dockerfile` pins.
pub fn buildroot_pin(dockerfile: &str) -> String {
    let arg = |name: &str| {
        dockerfile
            .lines()
            .find_map(|l| l.strip_prefix(&format!("ARG {name}=")))
            .unwrap_or("unknown")
            .trim()
            .to_owned()
    };
    format!("{} {}", arg("BUILDROOT_VERSION"), arg("BUILDROOT_SHA256"))
}

impl Record {
    /// The record of a build with these inputs. `files` and `overlay` come
    /// from reading the [`roots`] of `config` and `packages`.
    pub fn new(
        buildroot: String,
        container: String,
        config: BTreeMap<String, String>,
        packages: &BTreeMap<String, Package>,
        files: BTreeMap<String, String>,
        overlay: BTreeSet<String>,
    ) -> Self {
        Self {
            buildroot,
            container,
            config,
            packages: packages
                .iter()
                .map(|(n, p)| (n.clone(), p.fingerprint.clone()))
                .collect(),
            files,
            overlay,
        }
    }

    /// The text of the record: one entry per line, and a last line with
    /// the count of the entries, so that a cut record reads as no record.
    pub fn render(&self) -> String {
        let mut lines = vec![
            format!("buildroot {}", self.buildroot),
            format!("container {}", self.container),
        ];
        lines.extend(self.config.iter().map(|(s, v)| format!("config {s}={v}")));
        lines.extend(
            self.packages
                .iter()
                .map(|(n, f)| format!("package {n} {f}")),
        );
        lines.extend(self.files.iter().map(|(p, h)| format!("file {h} {p}")));
        lines.extend(self.overlay.iter().map(|p| format!("overlay {p}")));
        let mut out = format!("{RECORD_HEADER}\n");
        for line in &lines {
            out.push_str(line);
            out.push('\n');
        }
        out.push_str(&format!("end {}\n", lines.len()));
        out
    }

    /// Reads a record that [`render`](Self::render) wrote, or `None` for a
    /// text of another format or a record that is cut.
    pub fn parse(text: &str) -> Option<Self> {
        let lines: Vec<&str> = text.lines().collect();
        let (&header, entries) = lines.split_first()?;
        let (&end, entries) = entries.split_last()?;
        if header != RECORD_HEADER || end != format!("end {}", entries.len()) {
            return None;
        }
        let mut record = Self {
            buildroot: String::new(),
            container: String::new(),
            config: BTreeMap::new(),
            packages: BTreeMap::new(),
            files: BTreeMap::new(),
            overlay: BTreeSet::new(),
        };
        for line in entries {
            let (kind, rest) = line.split_once(' ')?;
            match kind {
                "buildroot" => rest.clone_into(&mut record.buildroot),
                "container" => rest.clone_into(&mut record.container),
                "config" => {
                    let (k, v) = rest.split_once('=')?;
                    record.config.insert(k.to_owned(), v.to_owned());
                }
                "package" => {
                    let (k, v) = rest.split_once(' ')?;
                    record.packages.insert(k.to_owned(), v.to_owned());
                }
                "file" => {
                    let (hash, path) = rest.split_once(' ')?;
                    record.files.insert(path.to_owned(), hash.to_owned());
                }
                "overlay" => {
                    record.overlay.insert(rest.to_owned());
                }
                _ => return None,
            }
        }
        Some(record)
    }
}

/// Decides what a build cleans: `last` is the state of the output before
/// the build, `today` this build. When in doubt, it cleans more.
pub fn decide(last: &Last, today: &Build) -> Rebuild {
    let text = match last {
        Last::Empty => {
            return Rebuild::Nothing {
                reason: "no package is built yet".to_owned(),
            };
        }
        Last::NoRecord => {
            return everything(
                "the output has no build record, so the inputs of its packages are not known",
            );
        }
        Last::Record(text) => text,
    };
    let Some(before) = Record::parse(text) else {
        return everything("the build record of the output is cut or of another format");
    };
    match changes(&before, today) {
        Ok(found) => close(found, &today.packages),
        Err(reason) => everything(&reason),
    }
}

/// The first line of a record of this format.
const RECORD_HEADER: &str = "neptron-build-record 2";
const SHOWN_REASONS: usize = 4;
const EXTERNAL_VAR: &str = "$(BR2_EXTERNAL_NEPTRON_PATH)";
const EXTERNAL_MK: &str = "os/external.mk";
/// The folder of the packages of the br2-external tree.
pub const EXTERNAL_PACKAGES: &str = "os/package";
const OVERLAY: &str = "BR2_ROOTFS_OVERLAY";
const PATCH_DIR: &str = "BR2_GLOBAL_PATCH_DIR";
const SCRIPTS: [&str; 3] = [
    "BR2_ROOTFS_POST_BUILD_SCRIPT",
    "BR2_ROOTFS_POST_FAKEROOT_SCRIPT",
    "BR2_ROOTFS_POST_IMAGE_SCRIPT",
];
/// Symbols that each build applies again (target-finalize, the root
/// filesystem and image steps), or that change no output file. Their
/// change cleans nothing. The overlay, the patch folder and the scripts
/// have rules of their own.
const NO_REBUILD: [&str; 11] = [
    "BR2_ROOTFS_USERS_TABLES",
    "BR2_ROOTFS_DEVICE_TABLE",
    "BR2_ROOTFS_STATIC_DEVICE_TABLE",
    "BR2_TARGET_GENERIC_HOSTNAME",
    "BR2_TARGET_GENERIC_ISSUE",
    "BR2_JLEVEL",
    "BR2_DL_DIR",
    "BR2_DOWNLOAD_FORCE_CHECK_HASHES",
    "BR2_BACKUP_SITE",
    // The path of the defconfig, for `make savedefconfig`.
    "BR2_DEFCONFIG",
    "BR2_PACKAGE_OVERRIDE_FILE",
];
/// `BR2_EXTERNAL_<NAME>_VERSION` holds the `git describe` of the checkout
/// and changes with every commit; the other `BR2_EXTERNAL_` symbols name
/// the tree at its fixed mount.
const NO_REBUILD_PREFIXES: [&str; 4] = [
    "BR2_TARGET_ROOTFS_",
    "BR2_CCACHE",
    "BR2_PRIMARY_SITE",
    "BR2_EXTERNAL_",
];
/// The kernel symbols that change only the build of the kernel, not its
/// source. Every other kernel symbol changes the source, which the kernel
/// headers also use with `BR2_KERNEL_HEADERS_AS_KERNEL`.
const KERNEL_BUILD_ONLY: [&str; 23] = [
    "BR2_LINUX_KERNEL_DEFCONFIG",
    "BR2_LINUX_KERNEL_USE_",
    "BR2_LINUX_KERNEL_CUSTOM_CONFIG_FILE",
    "BR2_LINUX_KERNEL_CONFIG_FRAGMENT_FILES",
    "BR2_LINUX_KERNEL_DTS_SUPPORT",
    "BR2_LINUX_KERNEL_INTREE_DTS",
    "BR2_LINUX_KERNEL_CUSTOM_DTS",
    "BR2_LINUX_KERNEL_DTB",
    "BR2_LINUX_KERNEL_IMAGE",
    "BR2_LINUX_KERNEL_ZIMAGE",
    "BR2_LINUX_KERNEL_UIMAGE",
    "BR2_LINUX_KERNEL_APPENDED",
    "BR2_LINUX_KERNEL_VMLINUX",
    "BR2_LINUX_KERNEL_INSTALL_TARGET",
    "BR2_LINUX_KERNEL_NEEDS_HOST_",
    "BR2_LINUX_KERNEL_GZIP",
    "BR2_LINUX_KERNEL_LZ4",
    "BR2_LINUX_KERNEL_LZMA",
    "BR2_LINUX_KERNEL_LZO",
    "BR2_LINUX_KERNEL_XZ",
    "BR2_LINUX_KERNEL_ZSTD",
    "BR2_LINUX_KERNEL_UNCOMPRESSED",
    "BR2_LINUX_KERNEL_TOOL_",
];
/// The fields of a package fingerprint whose change can make the package
/// install other files.
const REPLACING_FIELDS: [&str; 6] = [
    "type",
    "virtual",
    "version",
    "provides",
    "sources",
    "package_dir",
];
/// The package that every target package depends on. A clean that reaches
/// it reaches every package.
const TOOLCHAIN: &str = "toolchain";
const KERNEL: &str = "linux";
const EXTERNAL_PREFIX: &str = "BR2_EXTERNAL_";

/// The packages that a change reaches before the closure, with reasons.
#[derive(Debug, Default)]
struct Found {
    packages: BTreeSet<String>,
    reasons: Vec<String>,
    /// The first change of a target package: a package can turn on kernel
    /// options (`<PKG>_LINUX_CONFIG_FIXUPS`), so it rebuilds the kernel.
    kernel_options: Option<String>,
}

impl Found {
    fn add(&mut self, packages: &[String], reason: String, all: &BTreeMap<String, Package>) {
        if self.kernel_options.is_none()
            && packages
                .iter()
                .any(|p| p != KERNEL && all.get(p).is_some_and(|p| p.kind == "target"))
        {
            self.kernel_options = Some(reason.clone());
        }
        self.packages.extend(packages.iter().cloned());
        self.reasons.push(reason);
    }
}

fn everything(reason: &str) -> Rebuild {
    Rebuild::Everything {
        reason: reason.to_owned(),
    }
}

fn no_rebuild(symbol: &str) -> bool {
    NO_REBUILD.contains(&symbol) || NO_REBUILD_PREFIXES.iter().any(|p| symbol.starts_with(p))
}

/// A symbol whose change cleans nothing: on the no-rebuild list, and named
/// by no make file of a package. A symbol of the br2-external tree stays
/// skipped: its version symbol changes with each commit.
fn skipped(symbol: &str, readers: &BTreeMap<String, BTreeSet<String>>) -> bool {
    no_rebuild(symbol) && (symbol.starts_with(EXTERNAL_PREFIX) || !readers.contains_key(symbol))
}

fn strings(value: &Value) -> Vec<String> {
    let mut items: Vec<String> = value
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    items.sort();
    items
}

/// The changes from `before` to `today`, or the reason to clean everything.
fn changes(before: &Record, today: &Build) -> Result<Found, String> {
    let now = &today.record;
    if before.buildroot != now.buildroot {
        return Err(format!(
            "Buildroot changed from {} to {}",
            before.buildroot, now.buildroot
        ));
    }
    if before.container != now.container {
        return Err(format!(
            "the development container changed from {} to {}",
            before.container, now.container
        ));
    }
    if let Some(root) = today
        .roots
        .iter()
        .find(|r| matches!(r.owner, Owner::Unread(_)))
        && let Owner::Unread(symbol) = &root.owner
    {
        return Err(format!(
            "{symbol} names {} in a form that the check of the output does not read",
            root.path
        ));
    }
    for name in before.packages.keys() {
        if !now.packages.contains_key(name) {
            return Err(format!(
                "{name} is no longer in the configuration, and Buildroot does not remove \
                 its files"
            ));
        }
    }
    if let Some(path) = before.overlay.difference(&now.overlay).next() {
        return Err(format!(
            "{path} left the rootfs overlay, and Buildroot does not remove it from the \
             target folder"
        ));
    }
    let mut found = Found::default();
    symbol_changes(before, today, &mut found)?;
    package_changes(before, today, &mut found)?;
    file_changes(before, today, &mut found)?;
    if let Some(cause) = found.kernel_options.clone()
        && today.packages.contains_key(KERNEL)
    {
        found.add(
            &[KERNEL.to_owned()],
            format!("{cause}, and a package can turn on kernel options"),
            &today.packages,
        );
    }
    found.packages.retain(|p| today.packages.contains_key(p));
    Ok(found)
}

fn symbol_changes(before: &Record, today: &Build, found: &mut Found) -> Result<(), String> {
    let now = &today.record;
    let headers_as_kernel = [before, now].iter().any(|r| {
        r.config
            .get("BR2_KERNEL_HEADERS_AS_KERNEL")
            .map(String::as_str)
            == Some("y")
    });
    let names: BTreeSet<&str> = before
        .packages
        .keys()
        .chain(now.packages.keys())
        .map(String::as_str)
        .collect();
    let symbols: BTreeSet<&String> = before.config.keys().chain(now.config.keys()).collect();
    for symbol in symbols {
        let (old, new) = (before.config.get(symbol), now.config.get(symbol));
        if old == new || skipped(symbol, &today.readers) {
            continue;
        }
        match (old, new) {
            (Some(_), None) => {
                return Err(format!(
                    "{symbol} is no longer set, and Buildroot does not remove the files \
                     that it added"
                ));
            }
            (Some(old), Some(new)) => {
                return Err(format!(
                    "{symbol} changed from {old} to {new}, and Buildroot does not remove \
                     the files of the old value"
                ));
            }
            _ => {}
        }
        let reached = effect(symbol, &names, headers_as_kernel, &today.readers)
            .ok_or_else(|| format!("{symbol} is new, and no package is known to read it"))?;
        found.add(&reached, format!("{symbol} is new"), &today.packages);
    }
    Ok(())
}

fn package_changes(before: &Record, today: &Build, found: &mut Found) -> Result<(), String> {
    for (name, fingerprint) in &today.record.packages {
        let Some(old) = before.packages.get(name) else {
            if today.packages.get(name).is_some_and(|p| p.kind == "target") {
                found
                    .kernel_options
                    .get_or_insert_with(|| format!("{name} is new"));
            }
            continue;
        };
        if old == fingerprint {
            continue;
        }
        let parse = |text: &str| serde_json::from_str::<Value>(text).ok();
        let (Some(old), Some(new)) = (parse(old), parse(fingerprint)) else {
            return Err(format!("the record of {name} is not readable"));
        };
        if let Some(field) = REPLACING_FIELDS
            .iter()
            .find(|f| old.get(**f) != new.get(**f))
        {
            return Err(format!(
                "the {field} of {name} changed, and Buildroot does not remove the files of \
                 the old one"
            ));
        }
        let (old_patches, new_patches) = (strings(&old["patches"]), strings(&new["patches"]));
        if let Some(gone) = old_patches.iter().find(|p| !new_patches.contains(p)) {
            return Err(format!(
                "{name} no longer applies {gone}, and Buildroot does not remove what the patch \
                 installed"
            ));
        }
        let (old_deps, new_deps) = (strings(&old["dependencies"]), strings(&new["dependencies"]));
        if let Some(gone) = old_deps.iter().find(|d| !new_deps.contains(d)) {
            return Err(format!(
                "{name} no longer depends on {gone}, so it can install fewer files"
            ));
        }
        found.add(
            std::slice::from_ref(name),
            format!("the dependencies, patches or hash files of {name} changed"),
            &today.packages,
        );
    }
    Ok(())
}

fn file_changes(before: &Record, today: &Build, found: &mut Found) -> Result<(), String> {
    let now = &today.record;
    let names: BTreeSet<&str> = before
        .packages
        .keys()
        .chain(now.packages.keys())
        .map(String::as_str)
        .collect();
    let headers_as_kernel = now
        .config
        .get("BR2_KERNEL_HEADERS_AS_KERNEL")
        .map(String::as_str)
        == Some("y");
    let paths: BTreeSet<&String> = before.files.keys().chain(now.files.keys()).collect();
    for path in paths {
        if before.files.get(path) == now.files.get(path) {
            continue;
        }
        let owners: Vec<&Root> = today.roots.iter().filter(|r| r.covers(path)).collect();
        let removed = !now.files.contains_key(path)
            || now.files.get(path).map(String::as_str) == Some(MISSING);
        if removed
            && owners
                .iter()
                .any(|r| matches!(r.owner, Owner::Package(_) | Owner::PatchDir))
        {
            return Err(format!(
                "{path} is gone, and Buildroot does not remove what its package installed \
                 with it"
            ));
        }
        if owners.is_empty() {
            return Err(format!(
                "{path} changed, and nothing in this build reads it any more"
            ));
        }
        for root in owners {
            let reached = match &root.owner {
                Owner::Overlay | Owner::Unread(_) => continue,
                Owner::Script | Owner::ScriptFolder => {
                    return Err(format!(
                        "{path} changed, and a script that changes the output in place \
                         reads it"
                    ));
                }
                Owner::Package(name) => vec![name.clone()],
                Owner::ExternalPackages => today
                    .roots
                    .iter()
                    .filter_map(|r| match &r.owner {
                        Owner::Package(n) if r.path.starts_with(EXTERNAL_PACKAGES) => {
                            Some(n.clone())
                        }
                        _ => None,
                    })
                    .collect(),
                Owner::PatchDir => {
                    let inside = path
                        .strip_prefix(root.path.trim_end_matches('/'))
                        .unwrap_or_default()
                        .trim_start_matches('/');
                    match inside.split_once('/') {
                        Some((package, _)) => vec![package.to_owned(), format!("host-{package}")],
                        None => {
                            return Err(format!(
                                "{path} changed, and it is in the patch folder but in no \
                                 package folder"
                            ));
                        }
                    }
                }
                Owner::Symbol(symbol) => effect(symbol, &names, headers_as_kernel, &today.readers)
                    .ok_or_else(|| {
                        format!("{path} changed, and no package is known to read {symbol}")
                    })?,
            };
            found.add(&reached, format!("{path} changed"), &today.packages);
        }
    }
    Ok(())
}

/// Adds every package that depends on a package of `found`, and cleans
/// everything when that reaches the toolchain.
fn close(found: Found, packages: &BTreeMap<String, Package>) -> Rebuild {
    let mut all = found.packages;
    loop {
        let more: Vec<String> = packages
            .iter()
            .filter(|(n, p)| !all.contains(*n) && p.dependencies.iter().any(|d| all.contains(d)))
            .map(|(n, _)| n.clone())
            .collect();
        if more.is_empty() {
            break;
        }
        all.extend(more);
    }
    if all.contains(TOOLCHAIN) {
        let first = found.reasons.first().cloned().unwrap_or_default();
        return everything(&format!(
            "{first}, and that reaches the toolchain, which every package uses"
        ));
    }
    all.retain(|p| packages.get(p).is_some_and(|p| p.kind != "rootfs"));
    if all.is_empty() {
        return Rebuild::Nothing {
            reason: "no change reaches a package".to_owned(),
        };
    }
    Rebuild::Packages {
        packages: all.into_iter().collect(),
        reasons: found.reasons,
    }
}

impl Root {
    /// `path` is this root or a file that it reads: a file in its folder,
    /// or for a script folder a `*.sh` file directly in it.
    pub fn covers(&self, path: &str) -> bool {
        let Some(rest) = path
            .strip_prefix(self.path.trim_end_matches('/'))
            .and_then(|rest| rest.strip_prefix('/'))
        else {
            return path == self.path;
        };
        match self.owner {
            Owner::ScriptFolder => !rest.contains('/') && rest.ends_with(".sh"),
            _ => true,
        }
    }
}

/// The packages that read `symbol`, or `None` when no package is known to
/// read it. `names` are the packages of the build before and of today,
/// `readers` the packages whose make files name a symbol.
fn effect(
    symbol: &str,
    names: &BTreeSet<&str>,
    headers_as_kernel: bool,
    readers: &BTreeMap<String, BTreeSet<String>>,
) -> Option<Vec<String>> {
    let read_by = || -> Vec<String> {
        readers
            .get(symbol)
            .map(|r| r.iter().cloned().collect())
            .unwrap_or_default()
    };
    if symbol == "BR2_LINUX_KERNEL" || symbol.starts_with("BR2_LINUX_KERNEL_") {
        let mut packages = vec![KERNEL.to_owned()];
        if headers_as_kernel && !KERNEL_BUILD_ONLY.iter().any(|p| symbol.starts_with(p)) {
            packages.push("linux-headers".to_owned());
        }
        packages.extend(read_by());
        return Some(packages);
    }
    if symbol.starts_with("BR2_PACKAGE_HOST_LINUX_HEADERS_") {
        let mut packages = vec!["linux-headers".to_owned()];
        packages.extend(read_by());
        return Some(packages);
    }
    if let Some(rest) = symbol.strip_prefix("BR2_PACKAGE_") {
        let host = rest
            .strip_prefix("HOST_")
            .and_then(|r| owner_of(r, names.iter().filter_map(|n| n.strip_prefix("host-"))))
            .map(|n| format!("host-{n}"));
        let mut packages: Vec<String> = host
            .or_else(|| owner_of(rest, target_names(names)))
            .into_iter()
            .collect();
        // A provider flag of a virtual package (`HAS_`, `PROVIDES_`) or a
        // helper of a package outside the build (`<NAME>_ARCH_SUPPORTS`)
        // reaches only the packages whose make files name it. With none,
        // a make file outside the package folders can read it.
        packages.extend(read_by());
        return (!packages.is_empty()).then_some(packages);
    }
    if let Some(rest) = symbol.strip_prefix("BR2_TARGET_")
        && let Some(name) = owner_of(rest, target_names(names))
    {
        let mut packages = vec![name];
        packages.extend(read_by());
        return Some(packages);
    }
    let packages = read_by();
    (!packages.is_empty()).then_some(packages)
}

fn target_names<'a>(names: &'a BTreeSet<&'a str>) -> impl Iterator<Item = &'a str> {
    names.iter().copied().filter(|n| !n.starts_with("host-"))
}

/// The longest name of `names` whose symbol form (upper case, `_` for
/// every other character) is `rest` or starts `rest` before a `_`.
fn owner_of<'a>(rest: &str, names: impl Iterator<Item = &'a str>) -> Option<String> {
    names
        .filter(|n| {
            let key: String = n
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() {
                        c.to_ascii_uppercase()
                    } else {
                        '_'
                    }
                })
                .collect();
            rest == key
                || rest
                    .strip_prefix(&key)
                    .is_some_and(|tail| tail.starts_with('_'))
        })
        .max_by_key(|n| n.len())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const MOUNT: &str = "/src/repo";
    const REAL_SHOW_INFO: &str = include_str!("testdata/show-info-rpi-arm64-dev.json");
    const REAL_CONFIG: &str = include_str!("testdata/rpi-arm64-dev.config");

    /// A small output: the toolchain under every target package, the
    /// kernel and its headers, the firmware, Mesa and its users, and the
    /// frontend from the br2-external tree.
    fn show_info(changes: &[(&str, Value)]) -> String {
        let pkg = |kind: &str, deps: &[&str], version: &str| {
            json!({
                "type": kind,
                "virtual": false,
                "version": version,
                "dependencies": deps,
                "downloads": [{"source": format!("src-{version}.tar.gz"), "uris": ["https://x"]}],
                "hashes": [],
                "patches": [],
                "package_dir": "package/x",
            })
        };
        let mut all = json!({
            "linux-headers": pkg("target", &["host-skeleton"], "6.18"),
            "glibc": pkg("target", &["linux-headers"], "2.44"),
            "toolchain": {"type": "target", "virtual": true, "dependencies": ["glibc"],
                          "package_dir": "toolchain/toolchain"},
            "linux": pkg("target", &["toolchain"], "custom"),
            "rpi-firmware": pkg("target", &["toolchain"], "063b"),
            "busybox": pkg("target", &["toolchain"], "1.38.0"),
            "mesa3d": pkg("target", &["toolchain"], "26.1.8"),
            "libgles": pkg("target", &["mesa3d"], ""),
            "sdl3": pkg("target", &["libgles", "toolchain"], "3.4.12"),
            "neptron": pkg("target", &["sdl3", "host-rustc", "toolchain"], "0.1.0"),
            "host-skeleton": pkg("host", &[], ""),
            "host-rustc": pkg("host", &["host-skeleton"], "1.97"),
            "host-dtc": pkg("host", &["host-skeleton"], "1.7.2"),
            "rootfs-erofs": {"type": "rootfs", "dependencies": ["host-skeleton"]},
        });
        all["linux"]["hashes"] = json!(["/src/repo/os/board/rpi/patches/linux/linux.hash"]);
        all["neptron"]["package_dir"] = json!("/src/repo/os/package/neptron");
        for (name, value) in changes {
            if value.is_null() {
                all.as_object_mut().unwrap().remove(*name);
            } else {
                all[*name] = value.clone();
            }
        }
        all.to_string()
    }

    const CONFIG: &str = "\
BR2_aarch64=y
BR2_TOOLCHAIN_BUILDROOT_GLIBC=y
BR2_KERNEL_HEADERS_AS_KERNEL=y
BR2_TARGET_GENERIC_HOSTNAME=\"neptron\"
# BR2_TARGET_GENERIC_GETTY is not set
BR2_EXTERNAL_NEPTRON_PATH=\"/src/repo/os\"
BR2_EXTERNAL_NEPTRON_VERSION=\"v0.1.1-344-g1669aaae\"
BR2_GLOBAL_PATCH_DIR=\"$(BR2_EXTERNAL_NEPTRON_PATH)/board/rpi/patches\"
BR2_ROOTFS_OVERLAY=\"$(BR2_EXTERNAL_NEPTRON_PATH)/board/common/rootfs-overlay\"
BR2_ROOTFS_POST_IMAGE_SCRIPT=\"$(BR2_EXTERNAL_NEPTRON_PATH)/board/rpi/post-image.sh\"
BR2_LINUX_KERNEL=y
BR2_LINUX_KERNEL_CUSTOM_TARBALL_LOCATION=\"https://x/linux-ea17.tar.gz\"
BR2_LINUX_KERNEL_CONFIG_FRAGMENT_FILES=\"$(BR2_EXTERNAL_NEPTRON_PATH)/board/rpi/system.config $(BR2_EXTERNAL_NEPTRON_PATH)/board/rpi/video.config\"
BR2_PACKAGE_BUSYBOX=y
BR2_PACKAGE_RPI_FIRMWARE=y
BR2_PACKAGE_RPI_FIRMWARE_VARIANT_PI=y
BR2_PACKAGE_MESA3D=y
BR2_PACKAGE_MESA3D_GALLIUM_DRIVER_VC4=y
BR2_PACKAGE_HAS_LIBGLES=y
BR2_PACKAGE_PROVIDES_LIBGLES=\"mesa3d\"
BR2_PACKAGE_SDL3=y
BR2_PACKAGE_NEPTRON=y
BR2_PACKAGE_HOST_RUSTC=y
";

    const FILES: [(&str, &str); 6] = [
        ("os/external.mk", "e1"),
        ("os/board/rpi/system.config", "s1"),
        ("os/board/rpi/video.config", "v1"),
        ("os/board/rpi/patches/linux/linux.hash", "h1"),
        ("os/board/rpi/post-image.sh", "p1"),
        ("os/package/neptron/neptron.mk", "n1"),
    ];
    const OVERLAY: [&str; 2] = [
        "os/board/common/rootfs-overlay/etc/inittab",
        "os/board/common/rootfs-overlay/etc/init.d/S07neptron-boot",
    ];

    /// An output built from `config` and `info`, with the files of the
    /// checkout in `files` and the overlay files in `overlay`.
    fn build(config: &str, info: &str, files: &[(&str, &str)], overlay: &[&str]) -> Build {
        let mut readers: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        readers
            .entry("BR2_PACKAGE_HOST_DTC".to_owned())
            .or_default()
            .insert("linux".to_owned());
        build_read(config, info, files, overlay, readers)
    }

    /// [`build`] with `readers` for the symbols that make files name.
    fn build_read(
        config: &str,
        info: &str,
        files: &[(&str, &str)],
        overlay: &[&str],
        readers: BTreeMap<String, BTreeSet<String>>,
    ) -> Build {
        let config = parse_config(config);
        let packages = parse_show_info(info, MOUNT).unwrap();
        let roots = roots(&config, &packages, &["neptron".to_owned()], &readers, MOUNT);
        let record = Record::new(
            "2026.08.1 38a6".to_owned(),
            "neptron-dev:0123 sha256:4567".to_owned(),
            config,
            &packages,
            files
                .iter()
                .map(|(p, h)| ((*p).to_owned(), (*h).to_owned()))
                .collect(),
            overlay.iter().map(|p| (*p).to_owned()).collect(),
        );
        Build {
            record,
            packages,
            roots,
            readers,
        }
    }

    fn base() -> Build {
        build(CONFIG, &show_info(&[]), &FILES, &OVERLAY)
    }

    /// The decision for a build of today after a build of [`base`].
    fn after(today: &Build) -> Rebuild {
        decide(&Last::Record(base().record.render()), today)
    }

    fn packages_of(rebuild: &Rebuild) -> Vec<&str> {
        match rebuild {
            Rebuild::Packages { packages, .. } => packages.iter().map(String::as_str).collect(),
            other => panic!("not a package rebuild: {other:?}"),
        }
    }

    fn everything_because(rebuild: &Rebuild) -> &str {
        match rebuild {
            Rebuild::Everything { reason } => reason,
            other => panic!("not a full clean: {other:?}"),
        }
    }

    fn with_config(change: impl Fn(&str) -> String) -> Build {
        build(&change(CONFIG), &show_info(&[]), &FILES, &OVERLAY)
    }

    fn with_files(change: impl Fn(&mut Vec<(&'static str, &'static str)>)) -> Build {
        let mut files = FILES.to_vec();
        change(&mut files);
        build(CONFIG, &show_info(&[]), &files, &OVERLAY)
    }

    fn set(files: &mut Vec<(&'static str, &'static str)>, path: &str, hash: &'static str) {
        let at = files.iter().position(|(p, _)| *p == path).unwrap();
        files[at].1 = hash;
    }

    #[test]
    fn the_config_keeps_the_set_symbols_only() {
        let config = parse_config(CONFIG);
        assert_eq!(config["BR2_TARGET_GENERIC_HOSTNAME"], "\"neptron\"");
        assert_eq!(config["BR2_aarch64"], "y");
        assert!(!config.contains_key("BR2_TARGET_GENERIC_GETTY"));
        assert!(parse_config("#\n# Toolchain\n#\n").is_empty());
    }

    #[test]
    fn show_info_gives_the_graph_the_fingerprint_and_the_checkout_files() {
        let packages = base().packages;
        assert_eq!(packages["sdl3"].dependencies, ["libgles", "toolchain"]);
        assert_eq!(packages["rootfs-erofs"].kind, "rootfs");
        assert_eq!(
            packages["linux"].files,
            ["os/board/rpi/patches/linux/linux.hash"]
        );
        assert_eq!(packages["neptron"].files, ["os/package/neptron"]);
        assert!(
            packages["mesa3d"].files.is_empty(),
            "the Buildroot tree is pinned"
        );
        let mut patched = serde_json::from_str::<Value>(&show_info(&[])).unwrap();
        patched["mesa3d"]["patches"] = json!(["package/mesa3d/0001-fix.patch"]);
        let patched = parse_show_info(&patched.to_string(), MOUNT).unwrap();
        assert_ne!(
            patched["mesa3d"].fingerprint,
            packages["mesa3d"].fingerprint
        );
        let mut moved = serde_json::from_str::<Value>(&show_info(&[])).unwrap();
        moved["mesa3d"]["downloads"][0]["uris"] = json!(["https://mirror"]);
        let moved = parse_show_info(&moved.to_string(), MOUNT).unwrap();
        assert_eq!(
            moved["mesa3d"].fingerprint, packages["mesa3d"].fingerprint,
            "a mirror is not an input"
        );
        assert!(matches!(
            parse_show_info("[1]", MOUNT),
            Err(StaleError::ShowInfoShape)
        ));
        assert!(matches!(
            parse_show_info("{", MOUNT),
            Err(StaleError::ShowInfoJson { .. })
        ));
    }

    /// A field that the decision reads and that `show-info` does not give
    /// stops the build: an empty value would hide its change.
    #[test]
    fn a_package_without_a_field_that_the_decision_reads_is_an_error() {
        let fields = [
            "type",
            "version",
            "dependencies",
            "downloads",
            "patches",
            "hashes",
            "package_dir",
        ];
        for field in fields {
            let mut info = serde_json::from_str::<Value>(&show_info(&[])).unwrap();
            info["mesa3d"].as_object_mut().unwrap().remove(field);
            match parse_show_info(&info.to_string(), MOUNT) {
                Err(StaleError::MissingField { package, field: f }) => {
                    assert_eq!((package.as_str(), f), ("mesa3d", field));
                }
                other => panic!("{field}: {other:?}"),
            }
        }
        let mut info = serde_json::from_str::<Value>(&show_info(&[])).unwrap();
        info["toolchain"]
            .as_object_mut()
            .unwrap()
            .remove("package_dir");
        assert!(matches!(
            parse_show_info(&info.to_string(), MOUNT),
            Err(StaleError::MissingField {
                field: "package_dir",
                ..
            })
        ));
        let mut info = serde_json::from_str::<Value>(&show_info(&[])).unwrap();
        info["rootfs-erofs"]
            .as_object_mut()
            .unwrap()
            .remove("dependencies");
        assert!(matches!(
            parse_show_info(&info.to_string(), MOUNT),
            Err(StaleError::MissingField {
                field: "dependencies",
                ..
            })
        ));
    }

    /// The `make show-info` of the Pi development output of the pinned
    /// Buildroot, as it is: every package has the fields that the decision
    /// reads, and the dependencies are `<PKG>_FINAL_ALL_DEPENDENCIES`: the
    /// toolchain and what the package framework adds.
    #[test]
    fn the_real_show_info_of_the_pinned_buildroot_parses() {
        let packages = parse_show_info(REAL_SHOW_INFO, MOUNT).unwrap();
        assert_eq!(packages.len(), 120);
        assert_eq!(packages["rootfs-erofs"].kind, "rootfs");
        for name in ["busybox", "mesa3d", "linux", "neptron"] {
            assert!(
                packages[name].dependencies.iter().any(|d| d == "toolchain"),
                "{name}: {:?}",
                packages[name].dependencies
            );
        }
        for added in ["skeleton", "host-ccache"] {
            assert!(
                packages["linux"].dependencies.iter().any(|d| d == added),
                "the package framework adds {added}"
            );
        }
        assert_eq!(
            packages["linux"].files,
            ["os/board/rpi/patches/linux/linux.hash"]
        );
        assert!(
            packages["neptron"]
                .files
                .iter()
                .any(|f| f == "os/package/neptron")
        );
    }

    #[test]
    fn the_real_pi_configuration_names_every_path_in_a_form_that_is_read() {
        let config = parse_config(REAL_CONFIG);
        let packages = parse_show_info(REAL_SHOW_INFO, MOUNT).unwrap();
        let found = roots(
            &config,
            &packages,
            &["neptron".to_owned()],
            &BTreeMap::new(),
            MOUNT,
        );
        let unread: Vec<&Root> = found
            .iter()
            .filter(|r| matches!(r.owner, Owner::Unread(_)))
            .collect();
        assert!(unread.is_empty(), "{unread:?}");
        let owner = |path: &str| found.iter().find(|r| r.path == path).map(|r| &r.owner);
        assert_eq!(owner("os/board/rpi/patches"), Some(&Owner::PatchDir));
        assert_eq!(
            owner("os/board/common/rootfs-overlay"),
            Some(&Owner::Overlay)
        );
        assert_eq!(owner("os/board/rpi/post-image.sh"), Some(&Owner::Script));
        assert_eq!(owner("os/board/rpi"), Some(&Owner::ScriptFolder));
        let today = Build {
            record: Record::new(
                "2026.08.1 38a6".to_owned(),
                "neptron-dev:0123 sha256:4567".to_owned(),
                config.clone(),
                &packages,
                BTreeMap::new(),
                BTreeSet::new(),
            ),
            packages: packages.clone(),
            roots: found.clone(),
            readers: BTreeMap::new(),
        };
        let last = Last::Record(today.record.render());
        let same = decide(&last, &today);
        assert!(matches!(same, Rebuild::Nothing { .. }), "{same:?}");
        let mut next = today.clone();
        next.record.config.insert(
            "BR2_EXTERNAL_NEPTRON_VERSION".to_owned(),
            "\"v0.1.1-345-gabcdef01\"".to_owned(),
        );
        let commit = decide(&last, &next);
        assert!(matches!(commit, Rebuild::Nothing { .. }), "{commit:?}");
    }

    #[test]
    fn the_roots_are_the_files_that_a_rebuild_can_follow() {
        let roots = base().roots;
        let find = |path: &str| roots.iter().find(|r| r.path == path).map(|r| &r.owner);
        assert_eq!(find("os/external.mk"), Some(&Owner::ExternalPackages));
        assert_eq!(
            find("os/board/rpi/video.config"),
            Some(&Owner::Symbol(
                "BR2_LINUX_KERNEL_CONFIG_FRAGMENT_FILES".to_owned()
            ))
        );
        assert_eq!(
            find("os/board/common/rootfs-overlay"),
            Some(&Owner::Overlay)
        );
        assert_eq!(
            find("os/package/neptron"),
            Some(&Owner::Package("neptron".to_owned()))
        );
        assert_eq!(find("os/board/rpi/patches"), Some(&Owner::PatchDir));
        assert_eq!(find("os/board/rpi/post-image.sh"), Some(&Owner::Script));
        assert_eq!(find("os/board/rpi"), Some(&Owner::ScriptFolder));
        let folder = roots.iter().find(|r| r.path == "os/board/rpi").unwrap();
        assert!(folder.covers("os/board/rpi/helper.sh"));
        assert!(!folder.covers("os/board/rpi/genimage.cfg"));
        assert!(!folder.covers("os/board/rpi/patches/x.sh"));
        assert!(!folder.covers("os/board/rpi-other/x.sh"));
    }

    #[test]
    fn a_path_in_a_form_that_is_not_read_cleans_everything() {
        for value in [
            "\"/src/repo/os/board/rpi/linux.config\"",
            "\"${BR2_EXTERNAL_NEPTRON_PATH}/board/rpi/linux.config\"",
            "\"$(BR2_EXTERNAL)/board/rpi/linux.config\"",
        ] {
            let today =
                with_config(|c| format!("{c}BR2_LINUX_KERNEL_CUSTOM_CONFIG_FILE={value}\n"));
            let reason = everything_because(&after(&today)).to_owned();
            assert!(
                reason.starts_with("BR2_LINUX_KERNEL_CUSTOM_CONFIG_FILE names")
                    && reason.contains("does not read"),
                "{value}: {reason}"
            );
        }
    }

    #[test]
    fn a_record_reads_back_as_written() {
        let record = base().record;
        let text = record.render();
        assert!(text.starts_with("neptron-build-record 2\n"), "{text}");
        assert!(
            text.contains("\ncontainer neptron-dev:0123 sha256:4567\n"),
            "{text}"
        );
        assert!(
            text.contains("\nconfig BR2_PACKAGE_PROVIDES_LIBGLES=\"mesa3d\"\n"),
            "{text}"
        );
        assert!(
            text.contains("\nfile v1 os/board/rpi/video.config\n"),
            "{text}"
        );
        let lines = text.lines().count();
        assert!(text.ends_with(&format!("\nend {}\n", lines - 2)), "{text}");
        assert_eq!(Record::parse(&text), Some(record));
        let cut: String = text
            .lines()
            .take(lines - 1)
            .map(|l| format!("{l}\n"))
            .collect();
        assert_eq!(Record::parse(&cut), None, "a record with no end line");
        let short: String = text
            .lines()
            .enumerate()
            .filter(|(n, _)| *n != 3)
            .map(|(_, l)| format!("{l}\n"))
            .collect();
        assert_eq!(Record::parse(&short), None, "a record with a lost line");
        assert_eq!(Record::parse(&format!("{text}file x y\n")), None);
        assert_eq!(
            Record::parse("neptron-build-record 2\nend 0\n").map(|_| ()),
            Some(())
        );
        assert_eq!(Record::parse("neptron-build-record 1\nend 0\n"), None);
        assert_eq!(
            Record::parse("neptron-build-record 2\nlater x\nend 1\n"),
            None
        );
        assert_eq!(Record::parse(""), None);
    }

    #[test]
    fn a_cut_record_cleans_everything() {
        let text = base().record.render();
        let cut = &text[..text.rfind("end ").unwrap()];
        let rebuild = decide(&Last::Record(cut.to_owned()), &base());
        assert!(everything_because(&rebuild).contains("cut"));
    }

    #[test]
    fn the_inspection_tells_an_empty_output_from_one_without_a_record() {
        let text = "@@config\nBR2_aarch64=y\n@@show-info\n{}\n@@readers\nlinux BR2_PACKAGE_HOST_DTC\n\
                    linux BR2_PACKAGE_HOST_KMOD\nutil-linux BR2_PACKAGE_HOST_DTC\n";
        let empty = parse_inspection(text).unwrap();
        assert_eq!(empty.last, Last::Empty);
        assert_eq!(empty.config, "BR2_aarch64=y\n");
        assert_eq!(empty.show_info, "{}\n");
        assert_eq!(
            empty.readers["BR2_PACKAGE_HOST_DTC"]
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            ["linux", "util-linux"]
        );
        assert_eq!(empty.readers.len(), 2);
        assert_eq!(
            parse_inspection(&format!("@@built\n{text}")).unwrap().last,
            Last::NoRecord
        );
        let with = parse_inspection(&format!(
            "@@built\n@@record\nneptron-build-record 2\n{text}"
        ))
        .unwrap();
        assert_eq!(
            with.last,
            Last::Record("neptron-build-record 2\n".to_owned())
        );
        assert_eq!(
            parse_inspection(&format!("@@record\nneptron-build-record 2\n{text}"))
                .unwrap()
                .last,
            Last::Empty,
            "a record with no package built cleans nothing"
        );
        assert!(matches!(
            parse_inspection("@@config\n@@show-info\n"),
            Err(StaleError::MissingSection {
                section: "@@readers"
            })
        ));
        assert!(matches!(
            parse_inspection("noise\n@@config\n"),
            Err(StaleError::NoSection { .. })
        ));
        assert!(matches!(
            parse_inspection("@@config\n@@show-info\n@@readers\nlinux\n"),
            Err(StaleError::BadReader { .. })
        ));
    }

    #[test]
    fn a_first_build_cleans_nothing_and_an_unrecorded_output_cleans_everything() {
        let today = base();
        let first = decide(&Last::Empty, &today);
        assert!(matches!(first, Rebuild::Nothing { .. }), "{first:?}");
        let old = decide(&Last::NoRecord, &today);
        assert!(everything_because(&old).contains("no build record"));
        let other = decide(
            &Last::Record("neptron-build-record 1\nend 0\n".to_owned()),
            &today,
        );
        assert!(everything_because(&other).contains("another format"));
    }

    #[test]
    fn the_same_inputs_clean_nothing() {
        let rebuild = after(&base());
        assert!(matches!(rebuild, Rebuild::Nothing { .. }), "{rebuild:?}");
    }

    #[test]
    fn a_new_buildroot_or_container_cleans_everything() {
        let mut today = base();
        today.record.buildroot = "2026.11 ffff".to_owned();
        assert!(everything_because(&after(&today)).contains("Buildroot changed"));
        let mut today = base();
        today.record.container = "neptron-dev:0123 sha256:89ab".to_owned();
        assert!(
            everything_because(&after(&today)).contains("container changed"),
            "the same tag with another image"
        );
    }

    /// The case of S09 on the Pi development volume: the Pi 4 firmware
    /// variant, a kernel option and a Mesa driver are new.
    #[test]
    fn new_package_options_build_their_packages_and_the_users_again() {
        let today = build(
            &CONFIG.replace(
                "BR2_PACKAGE_RPI_FIRMWARE_VARIANT_PI=y\n",
                "BR2_PACKAGE_RPI_FIRMWARE_VARIANT_PI=y\nBR2_PACKAGE_RPI_FIRMWARE_VARIANT_PI4=y\n\
                 BR2_PACKAGE_MESA3D_GALLIUM_DRIVER_V3D=y\n",
            ),
            &show_info(&[]),
            &[
                FILES[0],
                FILES[1],
                ("os/board/rpi/video.config", "v2"),
                FILES[3],
                FILES[4],
                FILES[5],
            ],
            &OVERLAY,
        );
        let rebuild = after(&today);
        assert_eq!(
            packages_of(&rebuild),
            [
                "libgles",
                "linux",
                "mesa3d",
                "neptron",
                "rpi-firmware",
                "sdl3"
            ]
        );
        let line = rebuild.summary();
        assert!(
            line.starts_with(
                "builds 6 packages again (libgles, linux, mesa3d, neptron, rpi-firmware, sdl3): "
            ),
            "{line}"
        );
        for reason in [
            "BR2_PACKAGE_MESA3D_GALLIUM_DRIVER_V3D is new",
            "BR2_PACKAGE_RPI_FIRMWARE_VARIANT_PI4 is new",
            "os/board/rpi/video.config changed",
        ] {
            assert!(line.contains(reason), "{reason}: {line}");
        }
    }

    #[test]
    fn a_kernel_fragment_or_a_kernel_hash_builds_the_kernel_alone() {
        let today = with_files(|f| set(f, "os/board/rpi/system.config", "s2"));
        let rebuild = after(&today);
        assert_eq!(packages_of(&rebuild), ["linux"]);
        assert!(
            rebuild
                .summary()
                .contains("os/board/rpi/system.config changed")
        );
        let today = with_files(|f| set(f, "os/board/rpi/patches/linux/linux.hash", "h2"));
        assert_eq!(packages_of(&after(&today)), ["linux"]);
    }

    /// The patch folder of the configuration, read from the file system:
    /// `<folder>/<package>/...` belongs to that package even when
    /// `show-info` does not name the file.
    #[test]
    fn a_file_of_the_global_patch_folder_builds_its_package_and_the_kernel() {
        let today = with_files(|f| f.push(("os/board/rpi/patches/busybox/0001-fix.patch", "b1")));
        let rebuild = after(&today);
        assert_eq!(packages_of(&rebuild), ["busybox", "linux"]);
        assert!(
            rebuild
                .summary()
                .contains("a package can turn on kernel options"),
            "{}",
            rebuild.summary()
        );
        let today = with_files(|f| f.push(("os/board/rpi/patches/README", "r1")));
        assert!(everything_because(&after(&today)).contains("in no package folder"));
    }

    #[test]
    fn a_changed_value_cleans_everything() {
        let today = with_config(|c| c.replace("linux-ea17", "linux-ff00"));
        let reason = everything_because(&after(&today)).to_owned();
        assert!(
            reason.starts_with("BR2_LINUX_KERNEL_CUSTOM_TARBALL_LOCATION changed from"),
            "{reason}"
        );
        let today = with_config(|c| c.replace("/rpi/video.config", "/rpi/video2.config"));
        assert!(
            everything_because(&after(&today))
                .starts_with("BR2_LINUX_KERNEL_CONFIG_FRAGMENT_FILES changed")
        );
    }

    #[test]
    fn a_new_kernel_source_option_reaches_the_headers_and_cleans_everything() {
        let today = with_config(|c| format!("{c}BR2_LINUX_KERNEL_PATCH=\"x.patch\"\n"));
        let reason = everything_because(&after(&today)).to_owned();
        assert!(
            reason.contains("BR2_LINUX_KERNEL_PATCH is new") && reason.contains("toolchain"),
            "{reason}"
        );
        let without = CONFIG.replace("BR2_KERNEL_HEADERS_AS_KERNEL=y\n", "");
        let before = build(&without, &show_info(&[]), &FILES, &OVERLAY);
        let today = build(
            &format!("{without}BR2_LINUX_KERNEL_PATCH=\"x.patch\"\n"),
            &show_info(&[]),
            &FILES,
            &OVERLAY,
        );
        let rebuild = decide(&Last::Record(before.record.render()), &today);
        assert_eq!(packages_of(&rebuild), ["linux"], "own headers stay");
        let today = with_config(|c| format!("{c}BR2_LINUX_KERNEL_INSTALL_TARGET=y\n"));
        assert_eq!(
            packages_of(&after(&today)),
            ["linux"],
            "a build option of the kernel leaves its source"
        );
    }

    #[test]
    fn something_turned_off_cleans_everything() {
        let today = with_config(|c| c.replace("BR2_PACKAGE_MESA3D_GALLIUM_DRIVER_VC4=y\n", ""));
        assert!(
            everything_because(&after(&today))
                .starts_with("BR2_PACKAGE_MESA3D_GALLIUM_DRIVER_VC4 is no longer set")
        );
        let today = build(
            CONFIG,
            &show_info(&[("busybox", Value::Null)]),
            &FILES,
            &OVERLAY,
        );
        assert!(everything_because(&after(&today)).starts_with("busybox is no longer"));
        let today = build(CONFIG, &show_info(&[]), &FILES, &OVERLAY[..1]);
        assert!(
            everything_because(&after(&today)).contains("S07neptron-boot left the rootfs overlay")
        );
    }

    #[test]
    fn a_symbol_that_no_package_reads_cleans_everything() {
        let today = with_config(|c| {
            c.replace(
                "BR2_TOOLCHAIN_BUILDROOT_GLIBC=y\n",
                "BR2_TOOLCHAIN_BUILDROOT_GLIBC=y\nBR2_TOOLCHAIN_BUILDROOT_CXX=y\n",
            )
        });
        assert!(
            everything_because(&after(&today))
                .starts_with("BR2_TOOLCHAIN_BUILDROOT_CXX is new, and no package is known")
        );
        let today = with_config(|c| format!("{c}BR2_TARGET_UBOOT=y\n"));
        assert!(everything_because(&after(&today)).contains("BR2_TARGET_UBOOT"));
        let today = with_config(|c| format!("{c}BR2_PACKAGE_KODI_ARCH_SUPPORTS=y\n"));
        assert!(
            everything_because(&after(&today)).contains("BR2_PACKAGE_KODI_ARCH_SUPPORTS"),
            "a helper symbol that no make file of a package names"
        );
    }

    #[test]
    fn a_step_that_every_build_runs_again_cleans_nothing() {
        let today = build(
            &CONFIG.replace("\"neptron\"", "\"retro\""),
            &show_info(&[]),
            &FILES,
            &[
                OVERLAY[0],
                OVERLAY[1],
                "os/board/common/rootfs-overlay/etc/new",
            ],
        );
        let rebuild = after(&today);
        assert!(matches!(rebuild, Rebuild::Nothing { .. }), "{rebuild:?}");
        let today = with_config(|c| format!("{c}BR2_TARGET_ROOTFS_EXT2=y\nBR2_CCACHE=y\n"));
        let rebuild = after(&today);
        assert!(matches!(rebuild, Rebuild::Nothing { .. }), "{rebuild:?}");
        let today = with_config(|c| c.replace("344-g1669aaae", "345-gabcdef01"));
        let rebuild = after(&today);
        assert!(
            matches!(rebuild, Rebuild::Nothing { .. }),
            "a new commit: {rebuild:?}"
        );
    }

    #[test]
    fn a_host_option_builds_the_host_package_and_not_the_kernel() {
        let today = with_config(|c| format!("{c}BR2_PACKAGE_HOST_RUSTC_TARGET_X=y\n"));
        let rebuild = after(&today);
        assert_eq!(packages_of(&rebuild), ["host-rustc", "neptron"]);
    }

    /// The make file of the kernel names `BR2_PACKAGE_HOST_DTC`, a package
    /// that it does not depend on.
    #[test]
    fn a_new_symbol_builds_every_package_whose_make_file_names_it() {
        let today = with_config(|c| format!("{c}BR2_PACKAGE_HOST_DTC=y\n"));
        let rebuild = after(&today);
        assert_eq!(packages_of(&rebuild), ["host-dtc", "linux"]);
    }

    #[test]
    fn a_new_package_rebuilds_the_packages_that_now_use_it_and_the_kernel() {
        let mut sdl3 = serde_json::from_str::<Value>(&show_info(&[])).unwrap()["sdl3"].clone();
        sdl3["dependencies"] = json!(["libgles", "alsa-lib", "toolchain"]);
        let mut alsa = sdl3.clone();
        alsa["dependencies"] = json!(["toolchain"]);
        let info = show_info(&[("alsa-lib", alsa), ("sdl3", sdl3)]);
        let today = build(
            &format!("{CONFIG}BR2_PACKAGE_ALSA_LIB=y\n"),
            &info,
            &FILES,
            &OVERLAY,
        );
        assert_eq!(
            packages_of(&after(&today)),
            ["alsa-lib", "linux", "neptron", "sdl3"]
        );
    }

    #[test]
    fn a_file_of_the_external_tree_builds_its_packages_and_the_kernel_again() {
        let today = with_files(|f| set(f, "os/package/neptron/neptron.mk", "n2"));
        assert_eq!(packages_of(&after(&today)), ["linux", "neptron"]);
        let today = with_files(|f| f.push(("os/package/neptron/0001-fix.patch", "p1")));
        assert_eq!(
            packages_of(&after(&today)),
            ["linux", "neptron"],
            "a new file in a package folder"
        );
        let today = with_files(|f| set(f, "os/external.mk", "e2"));
        assert_eq!(packages_of(&after(&today)), ["linux", "neptron"]);
    }

    #[test]
    fn a_script_that_changes_the_output_in_place_cleans_everything() {
        let today = with_files(|f| set(f, "os/board/rpi/post-image.sh", "p2"));
        assert!(everything_because(&after(&today)).contains("a script"));
        let today = with_files(|f| f.push(("os/board/rpi/helper.sh", "x1")));
        assert!(
            everything_because(&after(&today)).contains("a script"),
            "a new script in the folder of a script"
        );
        let today = with_config(|c| c.replace("/rpi/post-image.sh", "/rpi/post-image2.sh"));
        assert!(
            everything_because(&after(&today)).starts_with("BR2_ROOTFS_POST_IMAGE_SCRIPT changed")
        );
    }

    #[test]
    fn a_changed_path_that_nothing_reads_cleans_everything() {
        let mut before = base();
        before
            .record
            .files
            .insert("os/board/rpi/old.config".to_owned(), "o1".to_owned());
        let rebuild = decide(&Last::Record(before.record.render()), &base());
        assert!(
            everything_because(&rebuild)
                .starts_with("os/board/rpi/old.config changed, and nothing in this build reads it")
        );
    }

    #[test]
    fn a_new_version_cleans_everything_and_new_patches_build_the_users() {
        let mut mesa = serde_json::from_str::<Value>(&show_info(&[])).unwrap()["mesa3d"].clone();
        mesa["version"] = json!("26.2.0");
        let today = build(CONFIG, &show_info(&[("mesa3d", mesa)]), &FILES, &OVERLAY);
        assert!(everything_because(&after(&today)).starts_with("the version of mesa3d changed"));
        let mut mesa = serde_json::from_str::<Value>(&show_info(&[])).unwrap()["mesa3d"].clone();
        mesa["patches"] = json!(["package/mesa3d/0001-fix.patch"]);
        let today = build(CONFIG, &show_info(&[("mesa3d", mesa)]), &FILES, &OVERLAY);
        let rebuild = after(&today);
        assert_eq!(
            packages_of(&rebuild),
            ["libgles", "linux", "mesa3d", "neptron", "sdl3"]
        );
        assert!(
            rebuild
                .summary()
                .contains("the dependencies, patches or hash files of mesa3d changed")
        );
        let mut sdl3 = serde_json::from_str::<Value>(&show_info(&[])).unwrap()["sdl3"].clone();
        sdl3["dependencies"] = json!(["toolchain"]);
        let today = build(CONFIG, &show_info(&[("sdl3", sdl3)]), &FILES, &OVERLAY);
        assert!(
            everything_because(&after(&today)).starts_with("sdl3 no longer depends on libgles")
        );
    }

    /// A file that leaves a package folder or the patch folder can take
    /// away a file that the package installed, and a rebuild of the package
    /// leaves that file in the target folder.
    #[test]
    fn a_file_that_leaves_a_package_or_the_patch_folder_cleans_everything() {
        let mut files = FILES.to_vec();
        files.push(("os/package/neptron/0001-fix.patch", "p1"));
        files.push(("os/board/rpi/patches/busybox/0001-fix.patch", "b1"));
        let before = build(CONFIG, &show_info(&[]), &files, &OVERLAY);
        for gone in [
            "os/package/neptron/0001-fix.patch",
            "os/board/rpi/patches/busybox/0001-fix.patch",
        ] {
            let left: Vec<(&str, &str)> =
                files.iter().copied().filter(|(p, _)| *p != gone).collect();
            let today = build(CONFIG, &show_info(&[]), &left, &OVERLAY);
            let rebuild = decide(&Last::Record(before.record.render()), &today);
            assert_eq!(
                everything_because(&rebuild),
                format!(
                    "{gone} is gone, and Buildroot does not remove what its package installed \
                     with it"
                )
            );
        }
        let today = with_files(|f| set(f, "os/package/neptron/neptron.mk", MISSING));
        assert!(everything_because(&after(&today)).contains("is gone"));
    }

    #[test]
    fn a_patch_that_leaves_the_list_of_a_package_cleans_everything() {
        let patched = |patches: Value| {
            let mut mesa =
                serde_json::from_str::<Value>(&show_info(&[])).unwrap()["mesa3d"].clone();
            mesa["patches"] = patches;
            build(CONFIG, &show_info(&[("mesa3d", mesa)]), &FILES, &OVERLAY)
        };
        let before = patched(json!([
            "package/mesa3d/0001-a.patch",
            "package/mesa3d/0002-b.patch"
        ]));
        let today = patched(json!(["package/mesa3d/0001-a.patch"]));
        let rebuild = decide(&Last::Record(before.record.render()), &today);
        assert!(
            everything_because(&rebuild)
                .starts_with("mesa3d no longer applies package/mesa3d/0002-b.patch"),
            "{rebuild:?}"
        );
    }

    /// `linux.mk` names `BR2_TARGET_ROOTFS_INITRAMFS`, a symbol of the root
    /// filesystem steps that every build runs again.
    #[test]
    fn a_skipped_symbol_that_a_make_file_names_reaches_its_readers() {
        let config = format!("{CONFIG}BR2_TARGET_ROOTFS_INITRAMFS=y\n");
        let read = |symbol: &str| {
            let mut readers: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
            readers
                .entry(symbol.to_owned())
                .or_default()
                .insert("linux".to_owned());
            readers
        };
        let today = build_read(
            &config,
            &show_info(&[]),
            &FILES,
            &OVERLAY,
            read("BR2_TARGET_ROOTFS_INITRAMFS"),
        );
        assert_eq!(packages_of(&after(&today)), ["linux"]);
        let today = build(&config, &show_info(&[]), &FILES, &OVERLAY);
        let rebuild = after(&today);
        assert!(matches!(rebuild, Rebuild::Nothing { .. }), "{rebuild:?}");
        let today = build_read(
            &CONFIG.replace("344-g1669aaae", "345-gabcdef01"),
            &show_info(&[]),
            &FILES,
            &OVERLAY,
            read("BR2_EXTERNAL_NEPTRON_VERSION"),
        );
        let rebuild = after(&today);
        assert!(
            matches!(rebuild, Rebuild::Nothing { .. }),
            "the version of the tree changes with each commit: {rebuild:?}"
        );
    }

    /// The line of the inspection that tells an output with built packages,
    /// run by the `sh` of this machine. The configuration steps leave only
    /// `build/buildroot-config`, with no stamp file.
    #[test]
    fn only_a_stamp_of_a_package_marks_the_output_as_built() {
        let line = INSPECT_SCRIPT
            .lines()
            .find(|l| l.contains("@@built"))
            .unwrap();
        let root = std::env::temp_dir().join(format!("xtask-built-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root); // A folder of an earlier run may not exist.
        let run = || {
            let out = std::process::Command::new("sh")
                .args(["-c", &format!("set -eu\n{line}")])
                .current_dir(&root)
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
            String::from_utf8(out.stdout).unwrap()
        };
        std::fs::create_dir_all(root.join("build/buildroot-config/lxdialog")).unwrap();
        std::fs::write(root.join("build/buildroot-config/conf"), "").unwrap();
        std::fs::create_dir_all(root.join("host")).unwrap();
        assert_eq!(run(), "", "a configured output with no package");
        std::fs::create_dir_all(root.join("build/busybox-1.38.0")).unwrap();
        std::fs::write(root.join("build/busybox-1.38.0/.stamp_downloaded"), "").unwrap();
        assert_eq!(run(), "@@built\n");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_summary_names_at_most_four_reasons() {
        let rebuild = Rebuild::Packages {
            packages: vec!["a".to_owned()],
            reasons: (1..=6).map(|n| format!("r{n}")).collect(),
        };
        assert_eq!(
            rebuild.summary(),
            "builds 1 packages again (a): r1; r2; r3; r4; and 2 more changes"
        );
        assert_eq!(
            everything("x").summary(),
            "cleans the whole output and builds every package again: x"
        );
    }

    #[test]
    fn the_buildroot_pin_comes_from_the_dockerfile() {
        let text = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../Dockerfile"),
        )
        .unwrap();
        let pin = buildroot_pin(&text);
        let (version, hash) = pin.split_once(' ').unwrap();
        let parts: Vec<&str> = version.split('.').collect();
        assert!(
            (2..=3).contains(&parts.len())
                && parts
                    .iter()
                    .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())),
            "{pin}"
        );
        assert!(
            hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()),
            "{pin}"
        );
        assert_eq!(
            buildroot_pin("ARG BUILDROOT_VERSION=2027.02\nARG BUILDROOT_SHA256=ab\n"),
            "2027.02 ab"
        );
        assert_eq!(buildroot_pin(""), "unknown unknown");
    }
}
