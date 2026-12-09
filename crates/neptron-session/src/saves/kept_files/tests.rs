use super::*;
use crate::saves::fake::FakeFs;
use crate::saves::kept::KEPT_COPIES_MAX;

fn pattern(text: &str) -> InPlacePattern {
    InPlacePattern::parse(text).expect("a valid pattern")
}

fn flycast_save() -> Vec<InPlacePattern> {
    vec![pattern("*.[A-D][12].bin"), pattern("reicast/*")]
}

#[test]
fn the_card_pattern_takes_the_cards_of_each_port_only() {
    for name in ["NEP-00001.A1.bin", "x.D2.bin", "Game (USA).B1.bin"] {
        assert!(matches("*.[A-D][12].bin", name), "{name}");
    }
    for name in [
        "NEP-00001.E1.bin",
        "x.A3.bin",
        "x.a1.bin",
        "x.A1.bin.bak",
        "A1.bin",
        "x.A1.srm",
    ] {
        assert!(!matches("*.[A-D][12].bin", name), "{name}");
    }
    assert!(matches(".[A-D][12].bin", ".A1.bin"));
    assert!(matches("x[-a]", "x-"), "a dash at the start is itself");
    assert!(matches("x[a-]", "x-"), "a dash at the end is itself");
    assert!(!matches("x[a-c]", "x-"));
}

#[test]
fn a_card_with_no_copy_gets_one_and_a_same_copy_is_not_written_again() {
    let fs = FakeFs::with_folders(&["/s"]);
    fs.add_file("/s/NEP-00001.A1.bin", b"card one");
    fs.add_file("/s/Other.srm", b"ram");
    let report = keep_copies(&fs, Path::new("/s"), &flycast_save(), LastEnd::Clean);
    assert_eq!(report.copied, [PathBuf::from("/s/NEP-00001.A1.bin")]);
    assert_eq!(
        fs.file("/s/NEP-00001.A1.bin.bak").as_deref(),
        Some(&b"card one"[..])
    );
    assert_eq!(
        fs.file("/s/Other.srm.bak"),
        None,
        "not a pattern of the core"
    );
    let again = keep_copies(&fs, Path::new("/s"), &flycast_save(), LastEnd::Clean);
    assert!(again.copied.is_empty());
    assert_eq!(again.same, 1);
}

/// The decision reads the content, not the time of change.
#[test]
fn a_changed_card_replaces_its_copy() {
    let fs = FakeFs::with_folders(&["/s"]);
    fs.add_file("/s/NEP-00001.A1.bin", b"new");
    fs.add_file("/s/NEP-00001.A1.bin.bak", b"old");
    fs.add_file("/s/Other.B2.bin", b"other game");
    let report = keep_copies(&fs, Path::new("/s"), &flycast_save(), LastEnd::Clean);
    assert_eq!(report.copied.len(), 2, "{report:?}");
    assert_eq!(
        fs.file("/s/NEP-00001.A1.bin.bak").as_deref(),
        Some(&b"new"[..])
    );
    assert_eq!(fs.file("/s/NEP-00001.A1.bin").as_deref(), Some(&b"new"[..]));
    assert_eq!(
        fs.file("/s/Other.B2.bin.bak").as_deref(),
        Some(&b"other game"[..])
    );
}

#[test]
fn every_regular_file_of_the_nvram_folder_is_kept_but_no_copy_of_a_copy() {
    let fs = FakeFs::with_folders(&["/s", "/s/reicast", "/s/reicast/sub"]);
    fs.add_file("/s/reicast/neptest.zip.nvmem", b"nv");
    fs.add_file("/s/reicast/wavegame.zip.nvmem2", b"nv2");
    fs.add_file("/s/reicast/neptest.zip.eeprom", b"ee");
    fs.add_file("/s/reicast/old.nvmem.bak", b"copy");
    fs.add_file("/s/reicast/write.tmp", b"half");
    fs.add_file("/s/reicast/neptest.zip.nvmem.kept-1", b"kept");
    let report = keep_copies(&fs, Path::new("/s"), &flycast_save(), LastEnd::Clean);
    assert_eq!(report.copied.len(), 3, "{report:?}");
    assert!(report.failed.is_empty());
    let files = fs.files();
    assert!(!files.contains_key(Path::new("/s/reicast/old.nvmem.bak.bak")));
    assert!(!files.contains_key(Path::new("/s/reicast/write.tmp.bak")));
    assert!(!files.contains_key(Path::new("/s/reicast/neptest.zip.nvmem.kept-1.bak")));
    assert_eq!(
        fs.file("/s/reicast/wavegame.zip.nvmem2.bak").as_deref(),
        Some(&b"nv2"[..])
    );
}

#[test]
fn the_flash_in_the_system_folder_is_kept() {
    let fs = FakeFs::with_folders(&["/sys", "/sys/dc"]);
    fs.add_file("/sys/dc/dc_nvmem.bin", b"flash");
    fs.add_file("/sys/dc/dc_boot.bin", b"bios");
    let report = keep_copies(
        &fs,
        Path::new("/sys"),
        &[pattern("dc/dc_nvmem.bin")],
        LastEnd::Clean,
    );
    assert_eq!(report.copied, [PathBuf::from("/sys/dc/dc_nvmem.bin")]);
    assert_eq!(fs.file("/sys/dc/dc_boot.bin.bak"), None);
}

#[test]
fn a_missing_folder_is_no_fault() {
    let fs = FakeFs::with_folders(&["/s"]);
    fs.add_file("/s/x.A1.bin", b"card");
    let report = keep_copies(
        &fs,
        Path::new("/s"),
        &[pattern("reicast/*")],
        LastEnd::Clean,
    );
    assert_eq!(report, KeptReport::default());
    let report = keep_copies(&fs, Path::new("/none"), &flycast_save(), LastEnd::Clean);
    assert_eq!(report, KeptReport::default());
}

/// A power cut while the core writes leaves the card empty or cut. The
/// copy is then the only good one, so the rule keeps it.
#[test]
fn an_empty_or_shorter_card_never_replaces_a_good_copy() {
    for card in [&b""[..], b"card"] {
        let fs = FakeFs::with_folders(&["/s"]);
        fs.add_file("/s/x.A1.bin", card);
        fs.add_file("/s/x.A1.bin.bak", b"card one");
        let report = keep_copies(&fs, Path::new("/s"), &flycast_save(), LastEnd::Clean);
        assert!(report.copied.is_empty(), "{report:?}");
        assert_eq!(report.failed.len(), 1, "{report:?}");
        assert_eq!(report.failed[0].0, PathBuf::from("/s/x.A1.bin"));
        assert_eq!(
            fs.file("/s/x.A1.bin.bak").as_deref(),
            Some(&b"card one"[..])
        );
        assert_eq!(fs.file("/s/x.A1.bin").as_deref(), Some(card));
    }
}

#[test]
fn a_card_of_the_same_length_or_longer_replaces_its_copy() {
    for card in [&b"card two"[..], b"card two and more"] {
        let fs = FakeFs::with_folders(&["/s"]);
        fs.add_file("/s/x.A1.bin", card);
        fs.add_file("/s/x.A1.bin.bak", b"card one");
        let report = keep_copies(&fs, Path::new("/s"), &flycast_save(), LastEnd::Clean);
        assert_eq!(report.copied, [PathBuf::from("/s/x.A1.bin")]);
        assert_eq!(fs.file("/s/x.A1.bin.bak").as_deref(), Some(card));
    }
}

/// An empty copy holds nothing to keep.
#[test]
fn an_empty_copy_takes_any_card() {
    let fs = FakeFs::with_folders(&["/s"]);
    fs.add_file("/s/x.A1.bin", b"card");
    fs.add_file("/s/x.A1.bin.bak", b"");
    let report = keep_copies(&fs, Path::new("/s"), &flycast_save(), LastEnd::Clean);
    assert_eq!(report.copied, [PathBuf::from("/s/x.A1.bin")]);
}

#[test]
fn a_copy_that_cannot_be_written_is_reported_and_the_file_stays() {
    let fs = FakeFs::with_folders(&["/s"]);
    fs.add_file("/s/x.A1.bin", b"card");
    fs.disk().read_only = Some(PathBuf::from("/s"));
    let report = keep_copies(&fs, Path::new("/s"), &flycast_save(), LastEnd::Clean);
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(fs.file("/s/x.A1.bin").as_deref(), Some(&b"card"[..]));
}

#[test]
fn a_file_over_the_limit_gets_no_copy_and_is_named() {
    let fs = FakeFs::with_folders(&["/s"]);
    fs.add_file("/s/x.A1.bin", &vec![1; KEPT_FILE_MAX_BYTES + 1]);
    let report = keep_copies(&fs, Path::new("/s"), &flycast_save(), LastEnd::Clean);
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(fs.file("/s/x.A1.bin.bak"), None);
}

/// Case A: a power cut during an in-place write leaves a damaged card of
/// full length, and the session never ended clean. The `.bak` stays byte
/// for byte, and its content also goes to a kept name.
#[test]
fn a_damaged_card_after_an_end_that_was_not_clean_never_replaces_the_copy() {
    let fs = FakeFs::with_folders(&["/s"]);
    fs.add_file("/s/x.A1.bin", b"card bad");
    fs.add_file("/s/x.A1.bin.bak", b"card one");
    let report = keep_copies(&fs, Path::new("/s"), &flycast_save(), LastEnd::Unknown);
    assert!(report.copied.is_empty(), "{report:?}");
    assert_eq!(
        report.kept,
        [(
            PathBuf::from("/s/x.A1.bin"),
            PathBuf::from("/s/x.A1.bin.kept-1")
        )]
    );
    assert_eq!(
        fs.file("/s/x.A1.bin.bak").as_deref(),
        Some(&b"card one"[..])
    );
    assert_eq!(
        fs.file("/s/x.A1.bin.kept-1").as_deref(),
        Some(&b"card one"[..])
    );
    assert_eq!(fs.file("/s/x.A1.bin").as_deref(), Some(&b"card bad"[..]));
    let again = keep_copies(&fs, Path::new("/s"), &flycast_save(), LastEnd::Unknown);
    assert_eq!(again.kept, report.kept, "the same content keeps one name");
    assert_eq!(fs.file("/s/x.A1.bin.kept-2"), None);
}

#[test]
fn a_card_with_no_copy_gets_one_after_any_end() {
    let fs = FakeFs::with_folders(&["/s"]);
    fs.add_file("/s/x.A1.bin", b"card");
    let report = keep_copies(&fs, Path::new("/s"), &flycast_save(), LastEnd::Unknown);
    assert_eq!(report.copied, [PathBuf::from("/s/x.A1.bin")]);
    assert!(report.kept.is_empty());
    assert_eq!(fs.file("/s/x.A1.bin.bak").as_deref(), Some(&b"card"[..]));
}

/// The length guard keeps the good content under a kept name too, so no
/// later launch can lose it.
#[test]
fn a_tripped_length_guard_also_keeps_the_copy_under_a_kept_name() {
    let fs = FakeFs::with_folders(&["/s"]);
    fs.add_file("/s/x.A1.bin", b"");
    fs.add_file("/s/x.A1.bin.bak", b"card one");
    let report = keep_copies(&fs, Path::new("/s"), &flycast_save(), LastEnd::Clean);
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(
        report.kept,
        [(
            PathBuf::from("/s/x.A1.bin"),
            PathBuf::from("/s/x.A1.bin.kept-1")
        )]
    );
    assert_eq!(
        fs.file("/s/x.A1.bin.kept-1").as_deref(),
        Some(&b"card one"[..])
    );
    assert_eq!(
        fs.file("/s/x.A1.bin.bak").as_deref(),
        Some(&b"card one"[..])
    );
}

/// The oldest kept copies stay; past the limit the `.bak` stays too, and
/// the log names the file.
#[test]
fn no_kept_copy_grows_past_the_limit() {
    let fs = FakeFs::with_folders(&["/s"]);
    fs.add_file("/s/x.A1.bin", b"card new");
    fs.add_file("/s/x.A1.bin.bak", b"card one");
    for n in 1..=KEPT_COPIES_MAX {
        fs.add_file(
            &format!("/s/x.A1.bin.kept-{n}"),
            format!("old {n}").as_bytes(),
        );
    }
    let report = keep_copies(&fs, Path::new("/s"), &flycast_save(), LastEnd::Unknown);
    assert!(report.kept.is_empty(), "{report:?}");
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(report.failed[0].0, PathBuf::from("/s/x.A1.bin"));
    let over = format!("/s/x.A1.bin.kept-{}", KEPT_COPIES_MAX + 1);
    assert_eq!(fs.file(&over), None);
    assert_eq!(
        fs.file("/s/x.A1.bin.kept-1").as_deref(),
        Some(&b"old 1"[..])
    );
    assert_eq!(
        fs.file("/s/x.A1.bin.bak").as_deref(),
        Some(&b"card one"[..])
    );
}

#[test]
fn a_name_that_is_not_utf8_is_named_in_the_report() {
    use std::os::unix::ffi::OsStringExt as _;
    let fs = FakeFs::with_folders(&["/s", "/s/reicast"]);
    let name = std::ffi::OsString::from_vec(b"/s/reicast/set\xff.nvmem".to_vec());
    fs.disk()
        .files
        .insert(PathBuf::from(name.clone()), b"nv".to_vec());
    let report = keep_copies(&fs, Path::new("/s"), &flycast_save(), LastEnd::Clean);
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(report.failed[0].0, PathBuf::from(name));
    assert!(report.copied.is_empty());
}

/// The rule on the disk, with links. Each link check is the
/// `symlink_metadata` of `DiskFs`.
mod links {
    use super::*;
    use crate::saves::DiskFs;

    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("neptron-kept-files-{}-{name}", std::process::id()));
            // A leftover of an earlier run with the same process id;
            // absence is fine.
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("s")).expect("save folder");
            std::fs::create_dir_all(dir.join("outside")).expect("outside");
            Self(dir)
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            // A test folder; a failed removal leaves only a temp folder.
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_card_that_is_a_link_is_skipped() {
        let dir = Dir::new("card-link");
        let target = dir.0.join("outside/x.A1.bin");
        std::fs::write(&target, b"card").expect("target");
        std::os::unix::fs::symlink(&target, dir.0.join("s/x.A1.bin")).expect("link");
        let report = keep_copies(&DiskFs, &dir.0.join("s"), &flycast_save(), LastEnd::Clean);
        assert_eq!(report, KeptReport::default());
        assert!(!dir.0.join("s/x.A1.bin.bak").exists());
    }

    /// The copy goes through a rename, which takes the place of the link
    /// and writes nothing through it.
    #[test]
    fn a_copy_that_is_a_link_is_replaced_and_not_written_through() {
        let dir = Dir::new("bak-link");
        let target = dir.0.join("outside/held");
        std::fs::write(&target, b"card").expect("target");
        std::fs::write(dir.0.join("s/x.A1.bin"), b"card").expect("card");
        let copy = dir.0.join("s/x.A1.bin.bak");
        std::os::unix::fs::symlink(&target, &copy).expect("link");
        let report = keep_copies(&DiskFs, &dir.0.join("s"), &flycast_save(), LastEnd::Clean);
        assert_eq!(report.copied, [dir.0.join("s/x.A1.bin")]);
        assert!(std::fs::symlink_metadata(&copy).expect("copy").is_file());
        assert_eq!(std::fs::read(&copy).expect("copy"), b"card");
        assert_eq!(std::fs::read(&target).expect("target"), b"card");
    }

    #[test]
    fn a_nvram_folder_that_is_a_link_is_skipped() {
        let dir = Dir::new("folder-link");
        std::fs::write(dir.0.join("outside/neptest.zip.nvmem"), b"nv").expect("nvram");
        std::os::unix::fs::symlink(dir.0.join("outside"), dir.0.join("s/reicast")).expect("link");
        let report = keep_copies(&DiskFs, &dir.0.join("s"), &flycast_save(), LastEnd::Clean);
        assert_eq!(report, KeptReport::default());
        assert!(!dir.0.join("outside/neptest.zip.nvmem.bak").exists());
    }
}
