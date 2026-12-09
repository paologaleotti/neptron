use std::cell::Cell;
use std::fs;

use super::*;
use crate::boot_write::INCLUDE_TEMP;
use crate::video_output::choice::VideoChoice;

const MARKER: &str = "config.txt";

/// A boot partition in a temporary folder, with its marker.
fn boot(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("neptron-video-write-{}-{name}", std::process::id()));
    // A folder of an earlier run of the same test: a failed removal shows
    // in the asserts below.
    remove(&dir);
    fs::create_dir_all(&dir).expect("boot folder");
    fs::write(dir.join(MARKER), "include neptron-output.txt\n").expect("marker");
    dir
}

/// A mount that records its calls. Read-only only blocks the write
/// through the flag; the folder stays writable for the test.
#[derive(Default)]
struct FakeMount {
    read_only: bool,
    fail_rw: bool,
    calls: Vec<bool>,
}

impl Remount for FakeMount {
    fn read_only(&self, _: &Path) -> io::Result<bool> {
        Ok(self.read_only)
    }

    fn remount(&mut self, _: &Path, writable: bool) -> io::Result<()> {
        self.calls.push(writable);
        if writable && self.fail_rw {
            return Err(io::Error::other("refused"));
        }
        self.read_only = !writable;
        Ok(())
    }
}

/// Removes the folder of a test at its end.
fn remove(dir: &Path) {
    // A folder that stays is only a leftover in the temporary folder; the
    // next run of the same test removes it first.
    let _ = fs::remove_dir_all(dir);
}

fn pick(value: &str) -> VideoEdit {
    VideoEdit::pick(&VideoChoice::parse(value).expect("a value"))
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).expect("read")
}

fn no_template(dir: &Path) -> PathBuf {
    dir.join("no-template.toml")
}

const USER: &str = "# mine\n[video]\noutput = \"auto\" # first\n";

#[test]
fn a_write_keeps_the_old_text_in_the_bak_and_writes_the_new_text() {
    let dir = boot("write");
    fs::write(dir.join(FILE_NAME), USER).expect("the file");
    fs::write(dir.join(BAK_FILE), "an older copy").expect("an old bak");
    let mut mount = FakeMount::default();
    let written = write(
        &dir,
        MARKER,
        &no_template(&dir),
        &pick("HDMI-A-1"),
        &mut mount,
    )
    .expect("written");
    assert_eq!(written.change, FileChange::Written);
    assert_eq!(
        read(&dir.join(FILE_NAME)),
        "# mine\n[video]\noutput = \"HDMI-A-1\" # first\n"
    );
    assert_eq!(written.text, read(&dir.join(FILE_NAME)));
    assert_eq!(
        read(&dir.join(BAK_FILE)),
        USER,
        "one .bak, replaced by each write"
    );
    assert!(!dir.join(FILE_TEMP).exists());
    assert!(!dir.join(BAK_TEMP).exists());
    assert!(
        mount.calls.is_empty(),
        "a writable partition is not mounted again"
    );
    remove(&dir);
}

#[test]
fn a_file_with_the_keys_already_is_not_written() {
    let dir = boot("same");
    fs::write(dir.join(FILE_NAME), USER).expect("the file");
    let mut mount = FakeMount {
        read_only: true,
        ..FakeMount::default()
    };
    let written =
        write(&dir, MARKER, &no_template(&dir), &pick("auto"), &mut mount).expect("no write");
    assert_eq!(written.change, FileChange::Unchanged);
    assert!(!dir.join(BAK_FILE).exists());
    assert!(mount.calls.is_empty());
    remove(&dir);
}

#[test]
fn a_value_in_other_quotes_is_the_same_and_is_not_written() {
    let dir = boot("same-value");
    let text = "[video]\r\noutput = 'auto'\n";
    fs::write(dir.join(FILE_NAME), text).expect("the file");
    let mut mount = FakeMount {
        read_only: true,
        ..FakeMount::default()
    };
    let written = write(&dir, MARKER, &no_template(&dir), &pick("auto"), &mut mount)
        .expect("nothing to write");
    assert_eq!(written.change, FileChange::Unchanged);
    assert_eq!(read(&dir.join(FILE_NAME)), text, "byte for byte");
    assert!(!dir.join(BAK_FILE).exists(), "no copy");
    assert!(mount.calls.is_empty(), "no remount");
    remove(&dir);
}

#[test]
fn a_read_only_partition_is_mounted_writable_and_read_only_again() {
    let dir = boot("ro");
    fs::write(dir.join(FILE_NAME), USER).expect("the file");
    let mut mount = FakeMount {
        read_only: true,
        ..FakeMount::default()
    };
    write(&dir, MARKER, &no_template(&dir), &pick("VGA-1"), &mut mount).expect("written");
    assert_eq!(mount.calls, [true, false]);
    remove(&dir);
}

#[test]
fn a_failed_remount_writes_nothing() {
    let dir = boot("rw-refused");
    fs::write(dir.join(FILE_NAME), USER).expect("the file");
    let mut mount = FakeMount {
        read_only: true,
        fail_rw: true,
        ..FakeMount::default()
    };
    let error =
        write(&dir, MARKER, &no_template(&dir), &pick("VGA-1"), &mut mount).expect_err("refused");
    assert!(
        matches!(error, WriteError::Boot(BootWriteError::Remount { .. })),
        "{error}"
    );
    assert_eq!(read(&dir.join(FILE_NAME)), USER);
    assert!(!dir.join(BAK_FILE).exists());
    remove(&dir);
}

#[test]
fn a_folder_with_no_marker_is_refused_and_nothing_is_written() {
    let dir = boot("marker");
    fs::remove_file(dir.join(MARKER)).expect("no marker");
    let error = write(
        &dir,
        MARKER,
        &no_template(&dir),
        &pick("auto"),
        &mut FakeMount::default(),
    )
    .expect_err("refused");
    assert_eq!(
        error.to_string(),
        format!(
            "{} has no config.txt: the boot partition is not mounted",
            dir.display()
        )
    );
    assert!(!dir.join(FILE_NAME).exists());
    remove(&dir);
}

#[test]
fn a_file_that_does_not_parse_is_never_written() {
    let dir = boot("unparseable");
    let bad = "# mine\n[video\noutput = \"auto\"\n";
    fs::write(dir.join(FILE_NAME), bad).expect("the file");
    let error = write(
        &dir,
        MARKER,
        &no_template(&dir),
        &pick("HDMI-A-1"),
        &mut FakeMount::default(),
    )
    .expect_err("refused");
    assert_eq!(error.to_string(), "Fix neptron.toml first (line 2).");
    assert_eq!(read(&dir.join(FILE_NAME)), bad);
    assert!(!dir.join(BAK_FILE).exists());
    remove(&dir);
}

#[test]
fn a_file_that_is_not_text_is_never_written() {
    let dir = boot("binary");
    fs::write(dir.join(FILE_NAME), [0xff, 0xfe, 0x00]).expect("the file");
    let error = write(
        &dir,
        MARKER,
        &no_template(&dir),
        &pick("auto"),
        &mut FakeMount::default(),
    )
    .expect_err("refused");
    assert!(matches!(error, WriteError::NotText { .. }), "{error}");
    assert_eq!(
        fs::read(dir.join(FILE_NAME)).expect("read"),
        [0xff, 0xfe, 0x00]
    );
    remove(&dir);
}

#[test]
fn each_leftover_refuses_the_write_and_is_not_removed() {
    for leftover in [FILE_TEMP, BAK_TEMP, INCLUDE_TEMP] {
        let dir = boot("leftover");
        fs::write(dir.join(FILE_NAME), USER).expect("the file");
        fs::write(dir.join(leftover), "part of a cut write").expect("leftover");
        let error = write(
            &dir,
            MARKER,
            &no_template(&dir),
            &pick("VGA-1"),
            &mut FakeMount::default(),
        )
        .expect_err("refused");
        assert!(
            matches!(error, WriteError::Boot(BootWriteError::Leftover { .. })),
            "{leftover}: {error}"
        );
        assert_eq!(read(&dir.join(FILE_NAME)), USER);
        assert_eq!(read(&dir.join(leftover)), "part of a cut write");
        remove(&dir);
    }
}

#[test]
fn a_failed_copy_to_the_bak_stops_the_write() {
    let dir = boot("bak-fails");
    fs::write(dir.join(FILE_NAME), USER).expect("the file");
    let mut mount = FakeMount {
        read_only: true,
        ..FakeMount::default()
    };
    let error = write_with(
        &dir,
        MARKER,
        &no_template(&dir),
        &pick("VGA-1"),
        &mut mount,
        &mut |step| match step {
            Step::Backup => Err(io::Error::other("cut")),
            _ => Ok(()),
        },
    )
    .expect_err("stopped");
    assert!(matches!(error, WriteError::Backup { .. }), "{error}");
    assert_eq!(read(&dir.join(FILE_NAME)), USER);
    assert_eq!(
        mount.calls,
        [true, false],
        "read-only again on the error path"
    );
    remove(&dir);
}

#[test]
fn a_cut_after_the_copy_leaves_the_old_file_and_its_copy() {
    let dir = boot("cut-file");
    fs::write(dir.join(FILE_NAME), USER).expect("the file");
    let error = write_with(
        &dir,
        MARKER,
        &no_template(&dir),
        &pick("VGA-1"),
        &mut FakeMount::default(),
        &mut |step| match step {
            Step::File => Err(io::Error::other("cut")),
            _ => Ok(()),
        },
    )
    .expect_err("stopped");
    assert!(matches!(error, WriteError::Write { .. }), "{error}");
    assert_eq!(read(&dir.join(FILE_NAME)), USER);
    assert_eq!(read(&dir.join(BAK_FILE)), USER);
    remove(&dir);
}

#[test]
fn a_cut_after_the_fill_leaves_the_temp_file_and_the_old_file() {
    let dir = boot("cut-filled");
    fs::write(dir.join(FILE_NAME), USER).expect("the file");
    let error = write_with(
        &dir,
        MARKER,
        &no_template(&dir),
        &pick("VGA-1"),
        &mut FakeMount::default(),
        &mut |step| match step {
            Step::FileFilled => Err(io::Error::other("cut")),
            _ => Ok(()),
        },
    )
    .expect_err("stopped");
    assert!(matches!(error, WriteError::Write { .. }), "{error}");
    assert_eq!(read(&dir.join(FILE_NAME)), USER);
    assert_eq!(read(&dir.join(BAK_FILE)), USER);
    assert!(
        read(&dir.join(FILE_TEMP)).contains("VGA-1"),
        "the temp file stays"
    );
    let next = write(
        &dir,
        MARKER,
        &no_template(&dir),
        &pick("VGA-1"),
        &mut FakeMount::default(),
    )
    .expect_err("the next write waits for the check");
    assert!(
        matches!(next, WriteError::Boot(BootWriteError::Leftover { .. })),
        "{next}"
    );
    assert_eq!(read(&dir.join(FILE_NAME)), USER);
    remove(&dir);
}

#[test]
fn a_failed_rename_keeps_the_temp_file_and_the_old_file() {
    let dir = boot("rename-fails");
    fs::write(dir.join(FILE_NAME), USER).expect("the file");
    // A folder with a file in it cannot be the target of a rename.
    fs::create_dir_all(dir.join(BAK_FILE).join("x")).expect("a folder as the bak");
    let error = write(
        &dir,
        MARKER,
        &no_template(&dir),
        &pick("VGA-1"),
        &mut FakeMount::default(),
    )
    .expect_err("the rename fails");
    assert!(matches!(error, WriteError::Backup { .. }), "{error}");
    assert_eq!(read(&dir.join(FILE_NAME)), USER);
    assert_eq!(read(&dir.join(BAK_TEMP)), USER, "the temp file stays");
    assert!(!dir.join(FILE_TEMP).exists(), "the file is not touched");
    remove(&dir);
}

#[test]
fn the_copy_comes_before_the_file() {
    let dir = boot("order");
    fs::write(dir.join(FILE_NAME), USER).expect("the file");
    let steps = Cell::new(Vec::new());
    write_with(
        &dir,
        MARKER,
        &no_template(&dir),
        &pick("VGA-1"),
        &mut FakeMount::default(),
        &mut |step| {
            let mut seen = steps.take();
            if step == Step::File {
                assert_eq!(read(&dir.join(BAK_FILE)), USER, "the copy is whole first");
            }
            seen.push(step);
            steps.set(seen);
            Ok(())
        },
    )
    .expect("written");
    assert_eq!(
        steps.take(),
        [
            Step::Backup,
            Step::BackupFilled,
            Step::File,
            Step::FileFilled
        ]
    );
    remove(&dir);
}

#[test]
fn a_missing_file_is_made_from_the_template_with_no_copy() {
    let dir = boot("template");
    let template = dir.join("template.toml");
    fs::write(
        &template,
        "# NEPTRON settings.\n\n[video]\n# output = \"auto\"\n\n[display]\n# tv = \"auto\"\n",
    )
    .expect("template");
    let written = write(
        &dir,
        MARKER,
        &template,
        &pick("HDMI-A-1"),
        &mut FakeMount::default(),
    )
    .expect("created");
    assert_eq!(written.change, FileChange::Created);
    assert_eq!(
        read(&dir.join(FILE_NAME)),
        "# NEPTRON settings.\n\n[video]\noutput = \"HDMI-A-1\"\n# output = \"auto\"\n\n[display]\n# tv = \"auto\"\n",
        "the new key comes right after the header; the comments of the template stay"
    );
    assert!(!dir.join(BAK_FILE).exists());
    remove(&dir);
}

/// A user's file is edited in place: the template of the image is only
/// for a missing or empty file, so a new template never replaces it.
#[test]
fn an_existing_file_is_edited_and_the_template_is_never_used() {
    let dir = boot("existing");
    let template = dir.join("template.toml");
    fs::write(
        &template,
        include_str!("../../../../../os/board/rpi/neptron.toml"),
    )
    .expect("template");
    fs::write(dir.join(FILE_NAME), USER).expect("the file");
    let written = write(
        &dir,
        MARKER,
        &template,
        &pick("Composite-1"),
        &mut FakeMount::default(),
    )
    .expect("written");
    assert_eq!(written.change, FileChange::Written);
    assert_eq!(
        read(&dir.join(FILE_NAME)),
        "# mine\n[video]\noutput = \"Composite-1\" # first\n"
    );
    assert_eq!(read(&dir.join(BAK_FILE)), USER);
    remove(&dir);
}

#[test]
fn a_missing_template_gives_the_section_alone() {
    let dir = boot("no-template");
    let written = write(
        &dir,
        MARKER,
        &no_template(&dir),
        &pick("HDMI-A-1"),
        &mut FakeMount::default(),
    )
    .expect("created");
    assert_eq!(written.change, FileChange::Created);
    assert_eq!(
        read(&dir.join(FILE_NAME)),
        "[video]\noutput = \"HDMI-A-1\"\n"
    );
    assert_eq!(written.log.len(), 1, "{:?}", written.log);
    remove(&dir);
}

#[test]
fn a_template_that_does_not_parse_gives_the_section_alone() {
    let dir = boot("bad-template");
    let template = dir.join("template.toml");
    fs::write(&template, "[video\n").expect("template");
    let written = write(
        &dir,
        MARKER,
        &template,
        &pick("auto"),
        &mut FakeMount::default(),
    )
    .expect("created");
    assert_eq!(read(&dir.join(FILE_NAME)), "[video]\noutput = \"auto\"\n");
    assert!(
        written.log[0].contains("cannot be used"),
        "{:?}",
        written.log
    );
    remove(&dir);
}

/// The text of the user in an older `.bak`.
const USER_BAK: &str = "# the text of the user\n[video]\noutput = \"VGA-1\"\n";

/// A cut in the rename can leave `neptron.toml` empty. A pick then makes
/// the file from the template, as with no file, and the `.bak` keeps the
/// text of the user byte for byte.
#[test]
fn a_pick_on_an_empty_file_makes_it_from_the_template_and_keeps_the_bak() {
    for (case, empty) in [("empty-0", ""), ("empty-space", " \n\t\r\n")] {
        let dir = boot(case);
        let template = dir.join("template.toml");
        fs::write(&template, "# shipped\n").expect("template");
        fs::write(dir.join(FILE_NAME), empty).expect("the file");
        fs::write(dir.join(BAK_FILE), USER_BAK).expect("the bak");
        let written = write(
            &dir,
            MARKER,
            &template,
            &pick("HDMI-A-1"),
            &mut FakeMount::default(),
        )
        .expect("written");
        assert_eq!(written.change, FileChange::Created, "{case}");
        assert_eq!(
            read(&dir.join(FILE_NAME)),
            "# shipped\n[video]\noutput = \"HDMI-A-1\"\n",
            "{case}"
        );
        assert_eq!(read(&dir.join(BAK_FILE)), USER_BAK, "{case}");
        remove(&dir);
    }
}

/// The copy step has its own guard: it never replaces the `.bak` with an
/// empty text.
#[test]
fn the_copy_never_writes_an_empty_bak() {
    for (case, empty) in [("guard-0", ""), ("guard-space", "\n  \n")] {
        let dir = boot(case);
        fs::write(dir.join(BAK_FILE), USER_BAK).expect("the bak");
        let mut log = Vec::new();
        let change = steps(
            &dir,
            Some(empty),
            "[video]\noutput = \"auto\"\n",
            &mut |_| Ok(()),
            &mut log,
        )
        .expect("written");
        assert_eq!(change, FileChange::Written, "{case}");
        assert_eq!(read(&dir.join(BAK_FILE)), USER_BAK, "{case}");
        assert!(!log.is_empty(), "{case}: the skip is logged");
        remove(&dir);
    }
}

#[test]
fn a_file_over_the_limit_is_never_written() {
    let dir = boot("too-large");
    let large = format!("# {}\n", "x".repeat(MAX_FILE_BYTES as usize));
    fs::write(dir.join(FILE_NAME), &large).expect("the file");
    let error = write(
        &dir,
        MARKER,
        &no_template(&dir),
        &pick("auto"),
        &mut FakeMount::default(),
    )
    .expect_err("refused");
    assert!(matches!(error, WriteError::NotText { .. }), "{error}");
    assert_eq!(read(&dir.join(FILE_NAME)), large);
    assert!(!dir.join(BAK_FILE).exists());
    remove(&dir);
}

/// A cut after the temp copy is full: the temp copy stays, the file and
/// the old `.bak` are not touched, and the next write waits for the check
/// of the partition.
#[test]
fn a_cut_after_the_copy_is_filled_leaves_the_temp_copy_and_both_files() {
    let dir = boot("cut-bak-filled");
    fs::write(dir.join(FILE_NAME), USER).expect("the file");
    fs::write(dir.join(BAK_FILE), USER_BAK).expect("the bak");
    let error = write_with(
        &dir,
        MARKER,
        &no_template(&dir),
        &pick("VGA-1"),
        &mut FakeMount::default(),
        &mut |step| match step {
            Step::BackupFilled => Err(io::Error::other("cut")),
            _ => Ok(()),
        },
    )
    .expect_err("stopped");
    assert!(matches!(error, WriteError::Backup { .. }), "{error}");
    assert_eq!(read(&dir.join(FILE_NAME)), USER);
    assert_eq!(read(&dir.join(BAK_FILE)), USER_BAK);
    assert_eq!(read(&dir.join(BAK_TEMP)), USER, "the temp copy stays");
    let next = write(
        &dir,
        MARKER,
        &no_template(&dir),
        &pick("VGA-1"),
        &mut FakeMount::default(),
    )
    .expect_err("the next write waits for the check");
    assert!(
        matches!(next, WriteError::Boot(BootWriteError::Leftover { .. })),
        "{next}"
    );
    assert_eq!(read(&dir.join(FILE_NAME)), USER);
    remove(&dir);
}

/// The recovery sets `auto`, removes `monitor` and `[display] output`,
/// and keeps every other line.
#[test]
fn the_recovery_writes_auto_with_no_monitor_and_no_old_output() {
    let dir = boot("recovery");
    fs::write(
        dir.join(FILE_NAME),
        "# mine\n[display]\noutput = \"HDMI-A-1\"\nstyle = \"2x\"\n[video]\noutput = \"vga666\"\nmonitor = \"15khz\"\n",
    )
    .expect("file");
    let written = write_recovery(&dir, MARKER, &mut FakeMount::default()).expect("written");
    assert_eq!(written.change, FileChange::Written);
    assert_eq!(
        read(&dir.join(FILE_NAME)),
        "# mine\n[display]\nstyle = \"2x\"\n[video]\noutput = \"auto\"\n"
    );
    remove(&dir);
}

/// A file with an error and a missing file give `auto` already: the
/// recovery leaves them as they are, and makes no file.
#[test]
fn the_recovery_keeps_a_file_with_an_error_and_makes_no_file() {
    for (case, text) in [
        ("recovery-parse", Some("[video\noutput = \"HDMI-A-1\"\n")),
        ("recovery-section", Some("video = 1\n")),
        ("recovery-missing", None),
    ] {
        let dir = boot(case);
        if let Some(text) = text {
            fs::write(dir.join(FILE_NAME), text).expect("file");
        }
        let mut mount = FakeMount::default();
        let written = write_recovery(&dir, MARKER, &mut mount).expect(case);
        assert_eq!(written.change, FileChange::Kept, "{case}");
        assert!(!written.log.is_empty(), "{case}");
        assert_eq!(
            fs::read_to_string(dir.join(FILE_NAME)).ok().as_deref(),
            text,
            "{case}: byte for byte"
        );
        assert!(!dir.join(BAK_FILE).exists(), "{case}");
        assert!(mount.calls.is_empty(), "{case}: no remount");
        remove(&dir);
    }
}

/// An empty file left by a cut gives `auto` already: the recovery keeps
/// it, and the `.bak` keeps the text of the user byte for byte.
#[test]
fn the_recovery_keeps_an_empty_file_and_its_bak() {
    for (case, empty) in [("recovery-empty", ""), ("recovery-space", "\n \n")] {
        let dir = boot(case);
        fs::write(dir.join(FILE_NAME), empty).expect("the file");
        fs::write(dir.join(BAK_FILE), USER_BAK).expect("the bak");
        let written = write_recovery(&dir, MARKER, &mut FakeMount::default()).expect(case);
        assert_eq!(written.change, FileChange::Kept, "{case}");
        assert_eq!(read(&dir.join(FILE_NAME)), empty, "{case}");
        assert_eq!(read(&dir.join(BAK_FILE)), USER_BAK, "{case}");
        remove(&dir);
    }
}

/// A file over the limit is not a settings file: the start reads `auto`
/// from it, and the recovery keeps it.
#[test]
fn the_recovery_keeps_a_file_over_the_limit() {
    let dir = boot("recovery-large");
    let large = format!("# {}\n", "x".repeat(MAX_FILE_BYTES as usize));
    fs::write(dir.join(FILE_NAME), &large).expect("the file");
    let written = write_recovery(&dir, MARKER, &mut FakeMount::default()).expect("kept");
    assert_eq!(written.change, FileChange::Kept);
    assert_eq!(read(&dir.join(FILE_NAME)), large);
    assert!(!dir.join(BAK_FILE).exists());
    remove(&dir);
}
