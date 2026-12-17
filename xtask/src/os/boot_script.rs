//! Tests of `S07neptron-boot`, the init script that mounts the boot
//! partition read-only and checks it after a power cut in a write of the
//! frontend. The script runs on the host with every path below a test
//! folder, which the tests give as its second argument: a fake sysfs, a
//! boot folder, and fake commands for every program that touches a device.
//! The fakes write their calls to a log that the tests read.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::fake_command;

const SCRIPT: &str = "board/common/rootfs-overlay/etc/init.d/S07neptron-boot";

/// The temporary names of the writes of the frontend: `FILE_TEMP` and
/// `BAK_TEMP` of `video_output::write`, and `INCLUDE_TEMP` of
/// `boot_write`.
const LEFTOVERS: [&str; 3] = [
    "neptron.toml.tmp",
    "neptron.toml.bak.tmp",
    "neptron-output.txt.tmp",
];

/// The fake commands. Each reads its behaviour from `FAKE_*` variables.
const FAKES: &[(&str, &str)] = &[
    ("mountpoint", "echo 8:2"),
    (
        "mount",
        "echo \"mount $*\" >> \"$LOG\"\n\
         case \"$*\" in\n\
         *remount,rw*) exit \"${FAKE_REMOUNT_RW_EXIT:-0}\" ;;\n\
         esac\n\
         exit \"${FAKE_MOUNT_EXIT:-0}\"",
    ),
    (
        "umount",
        "echo \"umount $*\" >> \"$LOG\"; exit \"${FAKE_UMOUNT_EXIT:-0}\"",
    ),
    (
        "fsck.fat",
        "echo \"fsck.fat $*\" >> \"$LOG\"\n\
         case \"$1\" in\n\
         -a) exit \"${FAKE_FSCK_A_EXIT:-0}\" ;;\n\
         -n) exit \"${FAKE_FSCK_N_EXIT:-0}\" ;;\n\
         esac",
    ),
    ("logger", "exit 0"),
];

/// The tools of the host that the script runs and that change nothing
/// outside the test folder. The script runs with only these and the fakes
/// on its path: a host tool in a shared folder such as `/usr/sbin` (a
/// real `fsck.fat` on Linux) would change the result on that host only.
const BASE_TOOLS: [&str; 4] = ["cat", "mkdir", "readlink", "rm"];

/// The folders where a base tool of the host is.
const HOST_TOOL_DIRS: [&str; 2] = ["/usr/bin", "/bin"];

/// One boot folder with partition 2 as the root and partition 1 as the
/// boot partition, and the fakes.
struct Run {
    dir: PathBuf,
}

impl Run {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("xtask-boot-{name}-{}", std::process::id()));
        if dir.exists() {
            std::fs::remove_dir_all(&dir).unwrap();
        }
        let run = Run { dir };
        for (name, body) in FAKES {
            fake_command::install(&run.path("bin").join(name), &format!("#!/bin/sh\n{body}\n"));
        }
        std::fs::create_dir_all(run.path("tools")).unwrap();
        for name in BASE_TOOLS {
            let host = HOST_TOOL_DIRS
                .iter()
                .map(|dir| Path::new(dir).join(name))
                .find(|path| path.is_file())
                .unwrap_or_else(|| panic!("{name} is in none of {HOST_TOOL_DIRS:?}"));
            std::os::unix::fs::symlink(host, run.path("tools").join(name)).unwrap();
        }
        for part in ["sda1", "sda2"] {
            let dir = run.path("sys/devices/blk/sda").join(part);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("partition"), &part[3..]).unwrap();
        }
        std::fs::create_dir_all(run.path("sys/dev/block")).unwrap();
        std::fs::create_dir_all(run.path("dev")).unwrap();
        std::fs::create_dir_all(run.path("boot")).unwrap();
        std::os::unix::fs::symlink(
            run.path("sys/devices/blk/sda/sda2"),
            run.path("sys/dev/block/8:2"),
        )
        .unwrap();
        run
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.dir.join(rel)
    }

    fn put(&self, name: &str, text: &str) {
        std::fs::write(self.path("boot").join(name), text).unwrap();
    }

    fn has(&self, name: &str) -> bool {
        self.path("boot").join(name).exists()
    }

    /// Runs the script with `start` and the test folder, with `fsck.fat`
    /// on the path when `fsck` is true.
    fn boot(&self, fsck: bool, env: &[(&str, &str)]) -> Outcome {
        let fsck_path = self.path("bin/fsck.fat");
        let hidden = self.path("fsck.fat.off");
        match (fsck, fsck_path.exists()) {
            (false, true) => std::fs::rename(&fsck_path, &hidden).unwrap(),
            (true, false) if hidden.exists() => std::fs::rename(&hidden, &fsck_path).unwrap(),
            _ => {}
        }
        // A file that is not there is the state wanted.
        let _ = std::fs::remove_file(self.path("log"));
        let path = format!(
            "{}:{}",
            self.path("bin").display(),
            self.path("tools").display()
        );
        // An absolute path: the child's PATH, which holds no shell, is
        // the one that names the program.
        let out = Command::new("/bin/sh")
            .arg(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../os")
                    .join(SCRIPT),
            )
            .arg("start")
            .arg(&self.dir)
            .env("PATH", path)
            .env("LOG", self.path("log"))
            .envs(env.iter().copied())
            .stdin(Stdio::null())
            .output()
            .unwrap();
        Outcome {
            ok: out.status.success(),
            console: String::from_utf8_lossy(&out.stdout).into_owned(),
            errors: String::from_utf8_lossy(&out.stderr).into_owned(),
            log: std::fs::read_to_string(self.path("log")).unwrap_or_default(),
        }
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        // A folder left in the system temp folder does no harm.
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[derive(Debug)]
struct Outcome {
    ok: bool,
    console: String,
    errors: String,
    log: String,
}

impl Outcome {
    fn calls(&self, prefix: &str) -> usize {
        self.log.lines().filter(|l| l.starts_with(prefix)).count()
    }

    fn first(&self, prefix: &str) -> usize {
        self.log
            .lines()
            .position(|l| l.starts_with(prefix))
            .unwrap_or_else(|| panic!("no {prefix}: {self:#?}"))
    }
}

/// The path of the script holds the fakes and the base tools only, so no
/// tool of the host, also one in `/usr/sbin`, changes the result.
#[test]
fn the_script_sees_only_the_fakes_and_the_base_tools() {
    let run = Run::new("hermetic");
    let mut names: Vec<String> = ["bin", "tools"]
        .iter()
        .flat_map(|dir| std::fs::read_dir(run.path(dir)).unwrap())
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let mut expected: Vec<String> = FAKES
        .iter()
        .map(|(name, _)| *name)
        .chain(BASE_TOOLS)
        .map(str::to_owned)
        .collect();
    expected.sort();
    assert_eq!(names, expected);
    run.put("neptron.toml.tmp", "cut");
    let out = run.boot(false, &[]);
    assert!(out.ok, "{out:#?}");
    assert!(
        out.console.contains("no fsck.fat checks the partition"),
        "{out:#?}"
    );
    assert_eq!(out.errors, "", "every tool the script runs is there");
}

#[test]
fn a_boot_with_no_leftover_mounts_read_only_and_checks_nothing() {
    let run = Run::new("clean");
    run.put("neptron.toml", "[video]\noutput = \"auto\"\n");
    let out = run.boot(true, &[]);
    assert!(out.ok, "{out:#?}");
    assert_eq!(out.calls("mount -t vfat -o ro,"), 1, "{out:#?}");
    assert_eq!(out.calls("fsck.fat"), 0, "{out:#?}");
    assert_eq!(out.calls("umount"), 0, "{out:#?}");
    assert_eq!(out.calls("mount -o remount,rw"), 0, "{out:#?}");
    assert!(
        out.console.contains("mounted read-only at /boot"),
        "{out:#?}"
    );
}

#[test]
fn each_leftover_name_starts_the_check_and_is_removed_after_a_clean_check() {
    for name in LEFTOVERS {
        let run = Run::new(&format!("one-{name}"));
        run.put(name, "cut");
        run.put("neptron.toml", "# mine\n");
        let out = run.boot(true, &[]);
        assert!(out.ok, "{name}: {out:#?}");
        let order = [
            "umount",
            "fsck.fat -a",
            "fsck.fat -n",
            "mount -t vfat -o ro,",
            "mount -o remount,rw",
            "mount -o remount,ro",
        ];
        assert_eq!(
            out.first("umount"),
            1,
            "{name}: the first mount, then the check"
        );
        for pair in order.windows(2) {
            let after_first = |p: &str| {
                out.log
                    .lines()
                    .enumerate()
                    .skip(1)
                    .find(|(_, l)| l.starts_with(p))
                    .map(|(i, _)| i)
                    .unwrap_or_else(|| panic!("{name}: no {p}: {out:#?}"))
            };
            assert!(
                after_first(pair[0]) < after_first(pair[1]),
                "{name}: {} before {}: {out:#?}",
                pair[0],
                pair[1]
            );
        }
        assert!(!run.has(name), "{name} is removed");
        assert!(
            out.console.contains(&format!(
                "removed {}",
                run.path("boot").join(name).display()
            )),
            "{name}: {out:#?}"
        );
        assert_eq!(
            std::fs::read_to_string(run.path("boot/neptron.toml")).unwrap(),
            "# mine\n",
            "{name}: neptron.toml is the user's file"
        );
    }
}

#[test]
fn every_leftover_goes_after_one_check() {
    let run = Run::new("all");
    for name in LEFTOVERS {
        run.put(name, "cut");
    }
    let out = run.boot(true, &[]);
    assert!(out.ok, "{out:#?}");
    assert_eq!(out.calls("fsck.fat -a"), 1, "{out:#?}");
    assert_eq!(out.calls("mount -o remount,rw"), 1, "{out:#?}");
    for name in LEFTOVERS {
        assert!(!run.has(name), "{name}");
    }
}

#[test]
fn a_check_that_finds_errors_keeps_every_leftover() {
    let run = Run::new("dirty");
    for name in LEFTOVERS {
        run.put(name, "cut");
    }
    let out = run.boot(
        true,
        &[("FAKE_FSCK_A_EXIT", "1"), ("FAKE_FSCK_N_EXIT", "1")],
    );
    assert!(out.ok, "{out:#?}");
    assert_eq!(out.calls("mount -o remount,rw"), 0, "{out:#?}");
    for name in LEFTOVERS {
        assert!(run.has(name), "{name} stays");
    }
    assert!(out.console.contains("fsck.fat -n with exit 1"), "{out:#?}");
}

/// The repair pass can end clean while the check pass still sees an
/// error: only the check pass decides, so the leftovers stay.
#[test]
fn a_clean_repair_with_a_check_that_finds_errors_keeps_every_leftover() {
    let run = Run::new("repair-clean");
    for name in LEFTOVERS {
        run.put(name, "cut");
    }
    let out = run.boot(
        true,
        &[("FAKE_FSCK_A_EXIT", "0"), ("FAKE_FSCK_N_EXIT", "1")],
    );
    assert!(out.ok, "{out:#?}");
    assert_eq!(out.calls("mount -o remount,rw"), 0, "{out:#?}");
    for name in LEFTOVERS {
        assert!(run.has(name), "{name} stays");
    }
}

/// A repair pass that fixed errors ends with exit 1; a clean check pass
/// after it lets the script remove the leftovers.
#[test]
fn a_repair_that_fixed_errors_with_a_clean_check_removes_every_leftover() {
    let run = Run::new("repair-fixed");
    for name in LEFTOVERS {
        run.put(name, "cut");
    }
    let out = run.boot(
        true,
        &[("FAKE_FSCK_A_EXIT", "1"), ("FAKE_FSCK_N_EXIT", "0")],
    );
    assert!(out.ok, "{out:#?}");
    for name in LEFTOVERS {
        assert!(!run.has(name), "{name} is removed");
    }
}

#[test]
fn with_no_fsck_fat_the_leftovers_stay_and_the_partition_stays_mounted() {
    let run = Run::new("no-fsck");
    run.put("neptron.toml.bak.tmp", "cut");
    let out = run.boot(false, &[]);
    assert!(out.ok, "{out:#?}");
    assert_eq!(out.calls("umount"), 0, "{out:#?}");
    assert!(run.has("neptron.toml.bak.tmp"));
    assert!(
        out.console.contains("no fsck.fat checks the partition"),
        "{out:#?}"
    );
}

#[test]
fn a_partition_that_cannot_be_unmounted_is_not_checked() {
    let run = Run::new("busy");
    run.put("neptron.toml.tmp", "cut");
    let out = run.boot(true, &[("FAKE_UMOUNT_EXIT", "1")]);
    assert!(out.ok, "{out:#?}");
    assert_eq!(out.calls("fsck.fat"), 0, "{out:#?}");
    assert!(run.has("neptron.toml.tmp"));
}

#[test]
fn a_missing_neptron_toml_stays_missing() {
    let run = Run::new("no-file");
    run.put("neptron.toml.tmp", "cut");
    let out = run.boot(true, &[]);
    assert!(out.ok, "{out:#?}");
    assert!(!run.has("neptron.toml"), "the script makes no neptron.toml");
}

/// The script names every temporary file of the frontend, so a leftover
/// of each write starts the check.
#[test]
fn the_script_names_the_temporary_files_of_the_frontend() {
    let script = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../os")
            .join(SCRIPT),
    )
    .unwrap();
    assert!(
        script.contains(&format!("LEFTOVERS=\"{}\"", LEFTOVERS.join(" "))),
        "S07neptron-boot lists the leftovers"
    );
    let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("../apps/neptron/src");
    let sources = [
        std::fs::read_to_string(app.join("video_output/write.rs")).unwrap(),
        std::fs::read_to_string(app.join("boot_write.rs")).unwrap(),
    ]
    .concat();
    for (constant, name) in [
        ("FILE_TEMP", LEFTOVERS[0]),
        ("BAK_TEMP", LEFTOVERS[1]),
        ("INCLUDE_TEMP", LEFTOVERS[2]),
    ] {
        assert!(
            sources.contains(&format!("pub const {constant}: &str = \"{name}\";")),
            "the frontend names {constant} {name}"
        );
    }
    assert!(
        !script.contains("> \"$BOOT/neptron.toml\"") && !script.contains("cp "),
        "the script writes no neptron.toml"
    );
}
