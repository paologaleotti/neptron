use super::*;
use crate::boot_file::FILE_NAME;

/// A boot partition of `platform` in a temporary folder, with its marker.
fn boot(name: &str, platform: BootPlatform) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("neptron-boot-write-{}-{name}", std::process::id()));
    // A folder of an earlier run of the same test: a failed removal shows
    // in the asserts below.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("boot folder");
    fs::write(dir.join(platform.marker()), "").expect("marker");
    dir
}

fn remove(dir: &Path) {
    // A folder that stays is only a leftover in the temporary folder; the
    // next run of the same test removes it first.
    let _ = fs::remove_dir_all(dir);
}

/// A mount that records its calls. Read-only only blocks the write
/// through the flag; the folder stays writable for the test.
#[derive(Default)]
struct FakeMount {
    read_only: bool,
    fail_table: bool,
    fail_rw: bool,
    fail_ro: bool,
    calls: Vec<bool>,
}

impl Remount for FakeMount {
    fn read_only(&self, _: &Path) -> io::Result<bool> {
        if self.fail_table {
            return Err(io::Error::other("no table"));
        }
        Ok(self.read_only)
    }

    fn remount(&mut self, _: &Path, writable: bool) -> io::Result<()> {
        self.calls.push(writable);
        if (writable && self.fail_rw) || (!writable && self.fail_ro) {
            return Err(io::Error::other("refused"));
        }
        self.read_only = !writable;
        Ok(())
    }
}

const COMPOSITE: &str = "# a comment\nenable_tvout=1\ndtparam=composite\n";

fn include(dir: &Path) -> String {
    fs::read_to_string(dir.join(INCLUDE_FILE)).expect("the include")
}

#[test]
fn each_platform_has_its_marker() {
    assert_eq!(BootPlatform::of_model(Model::Pc).marker(), "bzImage");
    for model in [Model::Pi3, Model::Pi4, Model::Pi5, Model::OtherArm] {
        assert_eq!(BootPlatform::of_model(model).marker(), "config.txt");
    }
}

#[test]
fn a_folder_with_the_marker_of_its_platform_takes_the_write() {
    for platform in [BootPlatform::Pi, BootPlatform::Pc] {
        let dir = boot(&format!("marker-{platform:?}"), platform);
        let written = write_include(
            &dir,
            platform.marker(),
            COMPOSITE,
            &mut FakeMount::default(),
        )
        .expect("written");
        assert!(written.changed);
        assert_eq!(include(&dir), COMPOSITE);
        remove(&dir);
    }
}

/// A PC folder that has `config.txt` but no `bzImage` is refused, and the
/// reverse on a Pi: the marker names the partition of the image.
#[test]
fn a_folder_with_no_marker_or_the_marker_of_the_other_platform_is_refused() {
    for (platform, other) in [
        (BootPlatform::Pi, BootPlatform::Pc),
        (BootPlatform::Pc, BootPlatform::Pi),
    ] {
        let dir = boot(&format!("other-{platform:?}"), other);
        let error = write_include(
            &dir,
            platform.marker(),
            COMPOSITE,
            &mut FakeMount::default(),
        )
        .expect_err("refused");
        assert_eq!(
            error.to_string(),
            format!(
                "{} has no {}: the boot partition is not mounted",
                dir.display(),
                platform.marker()
            )
        );
        assert!(!dir.join(INCLUDE_FILE).exists());
        assert!(matches!(
            check(&dir, platform.marker()),
            Err(BootWriteError::NotBootPartition { .. })
        ));
        remove(&dir);
    }
}

/// On FAT a power cut in the rename can leave a temporary name and the
/// file on the same clusters. A removal would then free the clusters of
/// the live file, so every write leaves a leftover for the boot check.
#[test]
fn every_leftover_name_refuses_every_write_and_is_kept() {
    assert_eq!(
        LEFTOVERS,
        [
            "neptron.toml.tmp",
            "neptron.toml.bak.tmp",
            "neptron-output.txt.tmp"
        ]
    );
    for leftover in LEFTOVERS {
        let dir = boot("leftover", BootPlatform::Pi);
        fs::write(dir.join(INCLUDE_FILE), COMPOSITE).expect("live file");
        fs::write(dir.join(leftover), "part of a cut write").expect("leftover");
        let mut mount = FakeMount {
            read_only: true,
            ..FakeMount::default()
        };
        let error = write_include(&dir, PI_MARKER, "", &mut mount).expect_err("refused");
        assert!(
            matches!(error, BootWriteError::Leftover { .. }),
            "{leftover}: {error}"
        );
        assert!(mount.calls.is_empty(), "nothing is mounted");
        assert_eq!(include(&dir), COMPOSITE);
        assert_eq!(
            fs::read_to_string(dir.join(leftover)).expect("leftover"),
            "part of a cut write"
        );
        remove(&dir);
    }
}

/// The refusal of a leftover is one line that is true in both cases: the
/// check at the next start removes the file, or the user does.
#[test]
fn the_refusal_of_a_leftover_says_who_removes_it() {
    let error = BootWriteError::Leftover {
        path: PathBuf::from("/boot/neptron.toml.tmp"),
    };
    assert_eq!(
        error.to_string(),
        "/boot/neptron.toml.tmp is a leftover of a power cut. The check at the next start removes it when the boot partition has no errors. If this line shows again, delete neptron.toml.tmp from the boot partition on another computer."
    );
}

#[test]
fn a_write_on_a_read_only_partition_mounts_it_read_only_again() {
    let dir = boot("read-only", BootPlatform::Pi);
    let mut mount = FakeMount {
        read_only: true,
        ..FakeMount::default()
    };
    let written = write_include(&dir, PI_MARKER, COMPOSITE, &mut mount).expect("written");
    assert!(written.changed);
    assert!(written.log.is_empty());
    assert_eq!(mount.calls, [true, false]);
    assert!(mount.read_only);
    assert!(!dir.join(INCLUDE_TEMP).exists());
    let back = write_include(&dir, PI_MARKER, "", &mut mount).expect("written back");
    assert!(back.changed);
    assert_eq!(include(&dir), "");
    remove(&dir);
}

#[test]
fn a_write_on_a_writable_partition_mounts_nothing() {
    let dir = boot("writable", BootPlatform::Pc);
    let mut mount = FakeMount::default();
    write_include(&dir, PC_MARKER, COMPOSITE, &mut mount).expect("written");
    assert!(mount.calls.is_empty());
    remove(&dir);
}

/// The firmware reads only the directive lines: a file with the same
/// lines and other comments is not written, and a missing file is the
/// empty form.
#[test]
fn a_file_with_the_directive_lines_already_is_not_written() {
    let dir = boot("same", BootPlatform::Pi);
    let mut mount = FakeMount {
        read_only: true,
        ..FakeMount::default()
    };
    let missing = write_include(&dir, PI_MARKER, "# auto\n", &mut mount).expect("missing");
    assert!(!missing.changed);
    assert!(!dir.join(INCLUDE_FILE).exists());
    fs::write(
        dir.join(INCLUDE_FILE),
        "# hand edit\nenable_tvout=1\n  dtparam=composite\n",
    )
    .expect("file");
    let same = write_include(&dir, PI_MARKER, COMPOSITE, &mut mount).expect("same");
    assert!(!same.changed);
    assert!(mount.calls.is_empty());
    assert!(include(&dir).starts_with("# hand edit"));
    remove(&dir);
}

#[test]
fn a_failed_write_keeps_the_old_file_and_mounts_read_only_again() {
    let dir = boot("failed", BootPlatform::Pi);
    // A folder in the place of the file: the rename cannot replace it.
    fs::create_dir_all(dir.join(INCLUDE_FILE).join("x")).expect("block");
    let mut mount = FakeMount {
        read_only: true,
        ..FakeMount::default()
    };
    let error = write_include(&dir, PI_MARKER, COMPOSITE, &mut mount).expect_err("blocked");
    assert!(matches!(error, BootWriteError::Write { .. }), "{error}");
    assert_eq!(mount.calls, [true, false]);
    assert!(mount.read_only);
    assert!(
        dir.join(INCLUDE_TEMP).exists(),
        "after a failed rename the temporary file can share clusters: it stays"
    );
    remove(&dir);
}

#[test]
fn a_file_that_reads_back_different_is_an_error() {
    let dir = boot("read-back", BootPlatform::Pi);
    let mut mount = FakeMount::default();
    let error = write_include_with(&dir, PI_MARKER, COMPOSITE, &mut mount, |_| Ok(Vec::new()))
        .expect_err("different");
    assert!(
        matches!(&error, BootWriteError::ReadBack { found: Ok(found), .. } if found.is_empty()),
        "{error}"
    );
    let unreadable =
        write_include_with(&dir, PI_MARKER, "", &mut mount, |_| Err("gone".to_owned()))
            .expect_err("unreadable");
    assert!(
        matches!(&unreadable, BootWriteError::ReadBack { found: Err(_), .. }),
        "{unreadable}"
    );
    remove(&dir);
}

#[test]
fn a_mount_table_that_cannot_be_read_or_a_refused_remount_writes_nothing() {
    let dir = boot("table", BootPlatform::Pi);
    let mut no_table = FakeMount {
        fail_table: true,
        ..FakeMount::default()
    };
    let error = write_include(&dir, PI_MARKER, COMPOSITE, &mut no_table).expect_err("table");
    assert!(
        matches!(error, BootWriteError::MountTable { .. }),
        "{error}"
    );
    let mut refused = FakeMount {
        read_only: true,
        fail_rw: true,
        ..FakeMount::default()
    };
    let error = write_include(&dir, PI_MARKER, COMPOSITE, &mut refused).expect_err("remount");
    assert!(matches!(error, BootWriteError::Remount { .. }), "{error}");
    assert_eq!(refused.calls, [true]);
    assert!(!dir.join(INCLUDE_FILE).exists());
    remove(&dir);
}

#[test]
fn a_partition_left_writable_is_a_log_line_of_the_written_file() {
    let dir = boot("left", BootPlatform::Pi);
    let mut mount = FakeMount {
        read_only: true,
        fail_ro: true,
        ..FakeMount::default()
    };
    let written = write_include(&dir, PI_MARKER, COMPOSITE, &mut mount).expect("written");
    assert_eq!(written.log.len(), 1, "{:?}", written.log);
    assert_eq!(include(&dir), COMPOSITE);
    remove(&dir);
}

#[test]
fn a_panic_while_the_partition_is_writable_mounts_it_read_only_again() {
    let dir = boot("panic", BootPlatform::Pi);
    let mut mount = FakeMount {
        read_only: true,
        ..FakeMount::default()
    };
    let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _session = Session::open(&dir, &mut mount).expect("read-write");
        panic!("a fault between the two remounts");
    }));
    assert!(unwound.is_err());
    assert_eq!(mount.calls, [true, false]);
    assert!(mount.read_only);
    remove(&dir);
}

#[test]
fn a_folder_sync_that_fails_after_the_rename_is_a_written_file() {
    let dir = boot("folder-sync", BootPlatform::Pi);
    let mut log = Vec::new();
    replace_with_sync(
        &dir,
        FILE_NAME,
        FILE_TEMP,
        b"[video]\n",
        &mut log,
        || Ok(()),
        |_| Err(io::Error::other("sync refused")),
    )
    .expect("written");
    assert_eq!(
        fs::read_to_string(dir.join(FILE_NAME)).expect("file"),
        "[video]\n"
    );
    assert_eq!(log.len(), 1);
    assert!(log[0].contains("sync refused"), "{log:?}");
    remove(&dir);
}

/// A cut after the fill leaves the temporary file and the old file; the
/// write that follows is refused until the check of the partition.
#[test]
fn a_cut_before_the_rename_leaves_the_old_file_and_a_leftover() {
    let dir = boot("cut", BootPlatform::Pc);
    fs::write(dir.join(INCLUDE_FILE), "old\n").expect("old");
    let mut log = Vec::new();
    let error = replace(&dir, INCLUDE_FILE, INCLUDE_TEMP, b"new\n", &mut log, || {
        Err(io::Error::other("cut"))
    })
    .expect_err("cut");
    assert_eq!(error.to_string(), "cut");
    assert_eq!(include(&dir), "old\n");
    assert!(matches!(
        check(&dir, PC_MARKER),
        Err(BootWriteError::Leftover { .. })
    ));
    remove(&dir);
}

#[test]
fn the_mount_table_gives_the_options_of_the_last_mount() {
    let table = "/dev/root / ext4 ro,relatime 0 0\n\
                 /dev/mmcblk0p1 /boot vfat ro,nodev,noatime,fmask=0133 0 0\n";
    assert!(mounted_read_only(table, Path::new("/boot")));
    let again = format!("{table}/dev/mmcblk0p1 /boot vfat rw,nodev,noatime 0 0\n");
    assert!(!mounted_read_only(&again, Path::new("/boot")));
    assert!(
        !mounted_read_only(table, Path::new("/data")),
        "no mount point"
    );
    let roaming = "/dev/sda1 /boot vfat rw,errors=remount-ro 0 0\n";
    assert!(!mounted_read_only(roaming, Path::new("/boot")));
}

#[test]
fn a_missing_or_unreadable_include_reads_as_empty() {
    let dir = boot("read", BootPlatform::Pi);
    assert_eq!(read_include(&dir), "");
    fs::write(dir.join(INCLUDE_FILE), COMPOSITE).expect("file");
    assert_eq!(read_include(&dir), COMPOSITE);
    remove(&dir);
}

#[test]
fn the_serial_console_line_of_config_txt_marks_the_development_image() {
    let dir = boot("dev-variant", BootPlatform::Pi);
    let config = dir.join(PI_MARKER);
    fs::write(&config, "dtoverlay=\narm_64bit=1\n").expect("config.txt");
    assert!(!read_dev_variant(&dir));
    fs::write(&config, "dtoverlay=\n# enable_uart=1\narm_64bit=1\n").expect("config.txt");
    assert!(!read_dev_variant(&dir), "a comment is no directive");
    fs::write(&config, "dtoverlay=\n  enable_uart=1 \n[pi3]\n").expect("config.txt");
    assert!(read_dev_variant(&dir));
    fs::remove_file(&config).expect("remove");
    assert!(
        !read_dev_variant(&dir),
        "no file reads as the release image"
    );
    remove(&dir);
}
