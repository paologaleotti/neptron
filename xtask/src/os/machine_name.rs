//! Tests of the files in `os/` that apply the name of the machine:
//! `S39neptron-name`, the mDNS conflict watcher, the Windows discovery
//! package, and that no fixed name is left where the name must be per
//! machine. `docs/spec/machine-name.md` is the spec.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::defconfig::parse;

fn os_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../os")
}

fn read(rel: &str) -> String {
    let path = os_dir().join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

const OVERLAY: &str = "board/common/rootfs-overlay";
const NAME_SCRIPT: &str = "board/common/rootfs-overlay/etc/init.d/S39neptron-name";
const WATCH_SCRIPT: &str = "board/common/rootfs-overlay/usr/libexec/neptron/mdns-watch";

/// A folder that is removed when the test ends, also when it fails.
struct TempDir(PathBuf);

impl TempDir {
    fn create(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("xtask-name-{name}-{}", std::process::id()));
        if dir.exists() {
            std::fs::remove_dir_all(&dir).unwrap();
        }
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        TempDir(dir)
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.0.join(rel)
    }

    /// Writes an executable fake command to `bin/<name>`.
    fn fake(&self, name: &str, body: &str) {
        use std::os::unix::fs::PermissionsExt;
        let path = self.path("bin").join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.path("log")).unwrap_or_default()
    }

    /// Runs `script` with `args`, the fakes first on the PATH, `input` on
    /// standard input; returns whether it succeeded and its output.
    fn run(&self, script: &str, args: &[&str], input: &str) -> (bool, String) {
        self.run_in(None, script, args, input)
    }

    /// As [`Self::run`], with the locale of the shell set to `locale`.
    fn run_in(
        &self,
        locale: Option<&str>,
        script: &str,
        args: &[&str],
        input: &str,
    ) -> (bool, String) {
        use std::io::Write;
        let path = format!(
            "{}:{}",
            self.path("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let mut command = Command::new("sh");
        if let Some(locale) = locale {
            command.env("LC_ALL", locale);
        }
        let mut child = command
            .arg(os_dir().join(script))
            .args(args)
            .env("PATH", path)
            .env("LOG", self.path("log"))
            .env("NEPTRON_RUN", self.path("run"))
            .env("NEPTRON_NAME_TOOL", self.path("bin/neptronctl"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
        text.push_str(&String::from_utf8_lossy(&out.stderr));
        (out.status.success(), text)
    }

    /// Fakes `hostname` (prints `neptron`, logs a set), `logger` and a
    /// `neptronctl` that prints `name` and exits with `code`.
    fn name_fakes(&self, name: &str, code: u8) {
        self.fake(
            "hostname",
            "if [ $# -gt 0 ]; then echo \"hostname $*\" >> \"$LOG\"; else echo neptron; fi",
        );
        self.fake("logger", "echo \"logger $*\" >> \"$LOG\"");
        self.fake(
            "neptronctl",
            &format!("echo \"neptronctl $*\" >> \"$LOG\"; echo '{name}'; exit {code}"),
        );
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        // A folder left in the system temp folder does no harm.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_boot_sets_the_host_name_that_neptronctl_decides() {
    let dir = TempDir::create("set");
    dir.name_fakes("neptron-7f3a", 0);
    let (ok, out) = dir.run(NAME_SCRIPT, &["start"], "");
    assert!(ok, "{out}");
    assert!(
        out.contains("the name of this machine is neptron-7f3a"),
        "{out}"
    );
    let log = dir.log();
    assert!(
        log.starts_with("neptronctl machine-name\nhostname neptron-7f3a\n"),
        "{log}"
    );
}

#[test]
fn a_name_that_fails_the_check_leaves_the_host_name() {
    for (case, name) in [
        ("empty", ""),
        ("upper", "Neptron"),
        ("accent", "neptr\u{f3}n"),
        ("long", "abcdefghij12345"),
        ("first", "-neptron"),
        ("last", "neptron-"),
        ("dot", "a.b"),
        ("space", "a b"),
        ("two", "a\nb"),
    ] {
        // In en_US.UTF-8 the sh of macOS lets a range such as a-z match
        // capital and accented letters.
        for locale in ["C", "en_US.UTF-8"] {
            let dir = TempDir::create(&format!("bad-{case}-{locale}"));
            dir.name_fakes(name, 0);
            let (ok, out) = dir.run_in(Some(locale), NAME_SCRIPT, &["start"], "");
            assert!(ok, "{case} in {locale}: {out}");
            assert!(
                out.contains("the host name stays neptron"),
                "{case} in {locale}: {out}"
            );
            assert!(
                !dir.log().contains("hostname "),
                "{case} in {locale}: {}",
                dir.log()
            );
        }
    }
    // Together these names hold each permitted character once.
    for name in ["abcdefghijklmn", "opqrstuvwxyz01", "23456789-0"] {
        for locale in ["C", "en_US.UTF-8"] {
            let dir = TempDir::create(&format!("good-{name}-{locale}"));
            dir.name_fakes(name, 0);
            let (ok, out) = dir.run_in(Some(locale), NAME_SCRIPT, &["start"], "");
            assert!(
                ok && dir.log().contains(&format!("hostname {name}\n")),
                "{name} in {locale}: {out}"
            );
        }
    }
}

#[test]
fn a_failed_run_of_neptronctl_still_uses_the_printed_name() {
    let dir = TempDir::create("code");
    dir.name_fakes("neptron-7f3a", 5);
    let (ok, out) = dir.run(NAME_SCRIPT, &["start"], "");
    assert!(ok, "{out}");
    assert!(out.contains("exit code 5"), "{out}");
    assert!(dir.log().contains("hostname neptron-7f3a"), "{}", dir.log());
    let none = TempDir::create("none");
    none.name_fakes("", 5);
    let (ok, out) = none.run(NAME_SCRIPT, &["start"], "");
    assert!(ok, "the boot never stops: {out}");
    assert!(out.contains("the host name stays neptron"), "{out}");
}

#[test]
fn the_name_is_set_before_the_network_starts() {
    let scripts: Vec<String> = std::fs::read_dir(os_dir().join(OVERLAY).join("etc/init.d"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    let mut sorted = scripts.clone();
    sorted.sort();
    let at = |name: &str| sorted.iter().position(|s| s == name).unwrap();
    assert!(at("S06neptron-storage") < at("S39neptron-name"));
    assert!(at("S39neptron-name") < at("S40neptron-network"));
    assert!(at("S39neptron-name") < at("S45neptron-share"));
    let network = read(&format!("{OVERLAY}/etc/init.d/S40neptron-network"));
    assert!(network.contains("-x \"hostname:$(hostname)\""));
}

#[test]
fn a_conflict_line_of_mdnsd_writes_the_conflict_file_and_every_line_goes_to_syslog() {
    let dir = TempDir::create("watch");
    dir.fake("logger", "echo \"logger $*\" >> \"$LOG\"");
    let input = "mdnsd 1.1 starting.\n\
                 eth0: conflicting name detected neptron-7f3a.local. for type 1, reloading config ...\n";
    let (ok, out) = dir.run(WATCH_SCRIPT, &[], input);
    assert!(ok, "{out}");
    assert_eq!(
        std::fs::read_to_string(dir.path("run/name-conflict")).unwrap(),
        "neptron-7f3a.local.\n"
    );
    let log = dir.log();
    assert!(
        log.contains("logger -t mdnsd -- mdnsd 1.1 starting."),
        "{log}"
    );
    assert!(
        log.contains("logger -t neptron-name another machine on the network has the name"),
        "{log}"
    );
    let quiet = TempDir::create("watch-quiet");
    quiet.fake("logger", "true");
    let (ok, out) = quiet.run(WATCH_SCRIPT, &[], "mdnsd 1.1 starting.\nprobing ...\n");
    assert!(ok, "{out}");
    assert!(
        !quiet.path("run/name-conflict").exists(),
        "no conflict line"
    );
}

#[test]
fn a_conflict_name_from_the_network_keeps_only_the_characters_of_a_dns_name() {
    let dir = TempDir::create("watch-odd");
    dir.fake("logger", "true");
    let input = "eth0: conflicting name detected ne$p;t`r\"on.local. for type 1\n";
    let (ok, out) = dir.run(WATCH_SCRIPT, &[], input);
    assert!(ok, "{out}");
    assert_eq!(
        std::fs::read_to_string(dir.path("run/name-conflict")).unwrap(),
        "neptron.local.\n"
    );
}

#[test]
fn the_share_starts_mdnsd_through_the_watcher_and_forgets_an_old_conflict() {
    let share = read(&format!("{OVERLAY}/etc/init.d/S45neptron-share"));
    assert!(share.contains("\"$MDNS_SERVICES\" 2>&1 | \"$MDNS_WATCH\""));
    assert!(share.contains("rm -f \"$CONFLICT\""));
    assert!(share.contains("ksmbd.mountd -C \"$KSMBD_CONF\""));
}

/// No fixed `neptron` or `NEPTRON` is left where the name must be per
/// machine: the names of ksmbd, the mDNS service file and the start of
/// wsdd2 and mdnsd take the host name.
#[test]
fn no_fixed_name_is_left_where_the_name_is_per_machine() {
    let template = read(&format!("{OVERLAY}/etc/ksmbd/ksmbd.conf.in"));
    for line in template.lines().map(str::trim) {
        if line.starts_with(';') || line.starts_with("comment") {
            continue;
        }
        assert!(!line.to_lowercase().contains("neptron"), "{line}");
    }
    assert!(!os_dir().join(OVERLAY).join("etc/ksmbd/ksmbd.conf").exists());
    let service = read(&format!("{OVERLAY}/etc/neptron/mdns.d/smb.service"));
    assert!(
        !service.contains("name"),
        "the instance name is the host name"
    );
    let share = read(&format!("{OVERLAY}/etc/init.d/S45neptron-share"));
    for line in share.lines().filter(|l| !l.trim_start().starts_with('#')) {
        if line.contains("wsdd2 --") || line.contains("mdnsd --") || line.contains("-H ") {
            assert!(!line.to_lowercase().contains(" neptron"), "{line}");
        }
    }
}

#[test]
fn every_image_has_the_windows_discovery_service_and_its_machine_id() {
    for defconfig in [
        "configs/neptron_pc_x86_64_defconfig",
        "configs/neptron_qemu_aarch64_defconfig",
        "configs/neptron_rpi_arm64_defconfig",
    ] {
        assert_eq!(
            parse(&read(defconfig))
                .get("BR2_PACKAGE_WSDD2")
                .map(String::as_str),
            Some("y"),
            "{defconfig}"
        );
    }
    assert!(read("Config.in").contains("package/wsdd2/Config.in"));
    let mk = read("package/wsdd2/wsdd2.mk");
    assert!(mk.contains("WSDD2_LICENSE = GPL-3.0+\n"), "{mk}");
    assert!(mk.contains("WSDD2_LICENSE_FILES = LICENSE\n"), "{mk}");
    let hash = read("package/wsdd2/wsdd2.hash");
    assert_eq!(
        hash.lines().filter(|l| l.starts_with("sha256  ")).count(),
        2,
        "the archive and the licence file"
    );
    for board in ["pc", "rpi"] {
        let licences = read(&format!("board/{board}/LICENCES.txt"));
        assert!(licences.contains("`wsdd2`"), "{board}");
        assert!(
            licences.contains("General Public License 3.0 or later"),
            "{board}"
        );
    }
    let post_build = read("board/common/post-build.sh");
    assert!(post_build.contains("ln -sfn ../run/neptron/machine-id \"$target/etc/machine-id\""));
}
