//! Every ROM, size and CRC here is invented for the tests, and every set
//! name except Killer Instinct's of the public DAT. The zips
//! hold a central directory only: the check reads nothing else.

use neptron_library::arcade::{ArcadeIndex, DiskRecord, IndexSource, RomRecord, SetRecord};

use super::*;

/// A zip with a central directory of `entries` (name, size, CRC) and no
/// data.
fn zip_bytes(entries: &[(&str, u32, u32)]) -> Vec<u8> {
    let mut directory = Vec::new();
    for (name, size, crc) in entries {
        directory.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        directory.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        directory.extend_from_slice(&crc.to_le_bytes());
        directory.extend_from_slice(&size.to_le_bytes());
        directory.extend_from_slice(&size.to_le_bytes());
        directory.extend_from_slice(&(name.len() as u16).to_le_bytes());
        directory.extend_from_slice(&[0; 12]);
        directory.extend_from_slice(&0u32.to_le_bytes());
        directory.extend_from_slice(name.as_bytes());
    }
    let mut zip = directory.clone();
    zip.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    zip.extend_from_slice(&[0, 0, 0, 0]);
    let count = (entries.len() as u16).to_le_bytes();
    zip.extend_from_slice(&count);
    zip.extend_from_slice(&count);
    zip.extend_from_slice(&(directory.len() as u32).to_le_bytes());
    zip.extend_from_slice(&0u32.to_le_bytes());
    zip.extend_from_slice(&0u16.to_le_bytes());
    zip
}

/// A share with `roms/arcade/` and `bios/`, removed on drop.
struct Share(PathBuf);

impl Share {
    fn new(label: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("neptron-set-check-{label}-{}", std::process::id()));
        // A leftover of an earlier run with the same process id.
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("roms/arcade")).expect("folder");
        std::fs::create_dir_all(dir.join("bios/fbneo")).expect("folder");
        Self(dir)
    }

    fn zip(&self, path: &str, entries: &[(&str, u32, u32)]) {
        std::fs::write(self.0.join(path), zip_bytes(entries)).expect("zip");
    }

    fn job(&self, stem: &str, arcade: ArcadeState) -> CheckJob {
        CheckJob {
            stem: stem.to_owned(),
            game_folder: self.0.join("roms/arcade"),
            bios: self.0.join("bios"),
            arcade,
            arcade_file: self.0.join("missing.idx"),
        }
    }
}

impl Drop for Share {
    fn drop(&mut self) {
        // A folder left in the temporary directory does no harm.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn rom(name: &str, size: u64, crc: u32) -> RomRecord {
    RomRecord {
        name: name.to_owned(),
        size,
        crc: Some(crc),
        merge: None,
    }
}

fn ready() -> ArcadeState {
    let mut bios = SetRecord::new("zbios".to_owned(), "Zed BIOS".to_owned());
    bios.flags.bios = true;
    bios.roms = vec![rom("z1.bin", 128, 0xb1)];
    let mut parent = SetRecord::new("starpat".to_owned(), "Star Patrol".to_owned());
    parent.romof = Some("zbios".to_owned());
    parent.roms = vec![rom("sp1.bin", 1024, 0x11)];
    let mut clone = SetRecord::new("starpatj".to_owned(), "Star Patrol".to_owned());
    clone.parent = Some("starpat".to_owned());
    clone.romof = Some("starpat".to_owned());
    clone.roms = vec![rom("sp1.bin", 1024, 0x11), rom("spj.bin", 64, 0x22)];
    // Killer Instinct and a clone, with the set and disk names of the
    // public DAT and invented ROM values.
    let disk = || DiskRecord {
        name: "kinst".to_owned(),
        sha1: None,
    };
    let mut kinst = SetRecord::new("kinst".to_owned(), "Killer Instinct".to_owned());
    kinst.roms = vec![rom("k1.bin", 16, 0x51)];
    kinst.disks = vec![disk()];
    let mut kinst13 = SetRecord::new("kinst13".to_owned(), "Killer Instinct".to_owned());
    kinst13.parent = Some("kinst".to_owned());
    kinst13.romof = Some("kinst".to_owned());
    kinst13.roms = vec![rom("k13.bin", 16, 0x52)];
    kinst13.disks = vec![disk()];
    let index = ArcadeIndex::from_sets(
        IndexSource::default(),
        vec![bios, parent, clone, kinst, kinst13],
    )
    .expect("valid sets");
    ArcadeState::Ready(Arc::new(index))
}

fn verdict(job: CheckJob) -> Verdict {
    run(job, &AtomicBool::new(false)).expect("not cancelled").0
}

impl Share {
    /// A file of dummy bytes at `path` under `roms/arcade`, as a disk image
    /// that the check only sees.
    fn file(&self, path: &str) {
        let path = self.0.join("roms/arcade").join(path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("folder");
        std::fs::write(path, b"not a disk image").expect("file");
    }
}

fn is_missing_disk(verdict: &Verdict) -> bool {
    matches!(verdict, Verdict::MissingDisk { .. })
}

#[test]
fn a_disk_image_counts_where_the_core_looks_for_it() {
    for (stem, file) in [
        ("kinst", "kinst/kinst.chd"),
        ("kinst", "kinst/kinst.img"),
        ("kinst13", "kinst13/kinst.chd"),
        ("kinst13", "kinst/kinst.chd"),
        ("kinst13", "kinst/kinst.img"),
    ] {
        let share = Share::new(&format!("disk-{}", file.replace('/', "-")));
        share.zip("roms/arcade/kinst.zip", &[("k1.bin", 16, 0x51)]);
        share.zip("roms/arcade/kinst13.zip", &[("k13.bin", 16, 0x52)]);
        share.file(file);
        let found = verdict(share.job(stem, ready()));
        assert!(
            matches!(found, Verdict::Pass { .. }),
            "{stem} {file}: {found:?}"
        );
    }
}

#[test]
fn a_disk_image_elsewhere_is_missing() {
    for file in [
        "kinst.chd",
        "kinst/kinst.bin",
        "kinst/kinst.chd.zip",
        "kinst13/kinst.chd",
        "other/kinst.chd",
    ] {
        let share = Share::new(&format!("nodisk-{}", file.replace('/', "-")));
        share.zip("roms/arcade/kinst.zip", &[("k1.bin", 16, 0x51)]);
        share.file(file);
        let found = verdict(share.job("kinst", ready()));
        assert!(is_missing_disk(&found), "{file}: {found:?}");
    }
    let share = Share::new("nodisk-folder");
    share.zip("roms/arcade/kinst.zip", &[("k1.bin", 16, 0x51)]);
    std::fs::create_dir_all(share.0.join("roms/arcade/kinst/kinst.chd")).expect("folder");
    assert!(
        is_missing_disk(&verdict(share.job("kinst", ready()))),
        "a folder is not a file"
    );
}

#[test]
fn a_split_clone_finds_its_parent_and_its_bios_in_the_core_places() {
    let share = Share::new("split");
    share.zip("roms/arcade/starpatj.zip", &[("spj.bin", 64, 0x22)]);
    share.zip("roms/arcade/starpat.zip", &[("sp1.bin", 1024, 0x11)]);
    share.zip("bios/fbneo/zbios.zip", &[("z1.bin", 128, 0xb1)]);
    assert_eq!(
        verdict(share.job("starpatj", ready())),
        Verdict::Pass {
            bios_differences: Vec::new()
        }
    );
}

#[test]
fn every_found_zip_counts_in_the_core_order() {
    let share = Share::new("order");
    share.zip("roms/arcade/starpat.zip", &[("sp1.bin", 1024, 0x11)]);
    // A damaged copy of the BIOS in `bios/` is opened too, as the core
    // opens it.
    share.zip("bios/fbneo/zbios.zip", &[("z1.bin", 128, 0xb1)]);
    std::fs::write(share.0.join("bios/zbios.zip"), b"not a zip").expect("file");
    let found = verdict(share.job("starpat", ready()));
    assert!(
        matches!(&found, Verdict::Unreadable { file, .. } if file == "zbios.zip"),
        "{found:?}"
    );
}

#[test]
fn a_missing_bios_stops_the_launch() {
    let share = Share::new("no-bios");
    share.zip("roms/arcade/starpat.zip", &[("sp1.bin", 1024, 0x11)]);
    assert_eq!(
        verdict(share.job("starpat", ready())),
        Verdict::MissingBios {
            bios: "zbios".to_owned()
        }
    );
}

#[test]
fn an_unknown_stem_and_a_missing_index_have_their_verdicts() {
    let share = Share::new("unknown");
    share.zip("roms/arcade/mystery.zip", &[]);
    assert!(matches!(
        verdict(share.job("mystery", ready())),
        Verdict::UnknownSet { .. }
    ));
    let (found, state) = run(
        share.job("mystery", ArcadeState::Unread),
        &AtomicBool::new(false),
    )
    .expect("not cancelled");
    assert_eq!(found, Verdict::NoIndex);
    assert!(matches!(state, ArcadeState::Failed(_)), "the file was read");
}

#[test]
fn a_cancelled_check_gives_nothing() {
    let share = Share::new("cancel");
    share.zip("roms/arcade/starpat.zip", &[("sp1.bin", 1024, 0x11)]);
    assert!(run(share.job("starpat", ready()), &AtomicBool::new(true)).is_none());
}

#[test]
fn the_check_thread_gives_its_verdict_and_drop_joins_it() {
    let share = Share::new("thread");
    share.zip("roms/arcade/starpat.zip", &[("sp1.bin", 1024, 0x11)]);
    share.zip("bios/zbios.zip", &[("z1.bin", 128, 0xb1)]);
    let checking = Checking::start(GameId(7), share.job("starpat", ready())).expect("starts");
    while !checking.is_finished() {
        std::thread::yield_now();
    }
    assert_eq!(checking.game, GameId(7));
    let (found, _) = checking.join().expect("a verdict");
    assert!(matches!(found, Verdict::Pass { .. }), "{found:?}");
    let dropped = Checking::start(GameId(8), share.job("starpat", ready())).expect("starts");
    drop(dropped);
}

#[test]
fn the_places_follow_the_core() {
    let [game, core, bios] = places(
        Path::new("/share/roms/arcade/sub"),
        Path::new("/share/bios"),
    );
    assert_eq!(game, Path::new("/share/roms/arcade/sub"));
    assert_eq!(core, Path::new("/share/bios/fbneo"));
    assert_eq!(bios, Path::new("/share/bios"));
}

/// The longest texts of messages 4 and 5 fit the notice dialog on the
/// 320x240 canvas of the UI with no line cut: two ROM names at their
/// longest, a large count, and the version of the real index.
#[test]
fn the_longest_check_messages_fit_the_dialog() {
    use neptron_library::arcade::{NAMED_ROM_CHARS_MAX, Problem, RomProblem};
    use neptron_ui::screens::Screens;
    use neptron_ui::snapshot::{Notice, NoticeId, NoticeKind};
    use neptron_ui::{Snapshot, Theme, UiFrame, WidgetKind};

    let wanted = "1.0.0.03 (commit d7450cf)".to_owned();
    let problems: Vec<RomProblem> = (0..9_999)
        .map(|i| RomProblem {
            rom: format!("{i:0width$}", width = NAMED_ROM_CHARS_MAX + 8),
            problem: Problem::Missing,
        })
        .collect();
    let verdicts = [
        Verdict::Roms {
            problems: problems.clone(),
            checked: 99_999,
            wanted: wanted.clone(),
        },
        Verdict::Roms {
            problems,
            checked: 10_000,
            wanted: wanted.clone(),
        },
        Verdict::BiosMismatch {
            bios: "namcoc75".to_owned(),
            wanted,
        },
    ];
    for verdict in verdicts {
        let text = verdict.message("FinalBurn Neo").expect("a message");
        let mut snap = Snapshot::default();
        snap.notices
            .push(Notice::new(NoticeId(1), text.clone(), NoticeKind::Warning));
        let mut screens = Screens::new(Theme::default());
        let mut frame = UiFrame::new();
        screens.update(&snap, &[], &mut frame);
        let row = frame
            .tree
            .rows()
            .find(|r| r.widget == WidgetKind::Dialog)
            .expect("the notice dialog");
        assert!(!row.clipped, "cut: {text}");
    }
}

/// The CRC of the invented program ROM of the BIOS set `zbios`.
const ZBIOS_CRC: u32 = 0x5a5a_5a5a;

/// An index of the `flycast` core with an invented BIOS set, a game of
/// that BIOS and its clone.
fn flycast() -> ArcadeState {
    let rom = |name: &str, crc: u32| RomRecord {
        name: name.to_owned(),
        size: 0x20_0000,
        crc: Some(crc),
        merge: None,
    };
    let mut bios = SetRecord::new("zbios".to_owned(), "Zed BIOS".to_owned());
    bios.flags.bios = true;
    bios.board = "zbios".to_owned();
    bios.roms.push(rom("zbios.ic27", ZBIOS_CRC));
    let mut game = SetRecord::new("tallship".to_owned(), "Tall Ship".to_owned());
    game.romof = Some("zbios".to_owned());
    game.board = "zbios".to_owned();
    game.roms.push(rom("tallship.ic22", 0x1234_5678));
    let mut clone = SetRecord::new("tallshipj".to_owned(), "Tall Ship".to_owned());
    clone.parent = Some("tallship".to_owned());
    clone.romof = Some("tallship".to_owned());
    clone.board = "zbios".to_owned();
    clone.roms.push(rom("tallshipj.ic22", 0x8765_4321));
    let source = IndexSource {
        core: "flycast".to_owned(),
        ..IndexSource::default()
    };
    let index = ArcadeIndex::from_sets(source, vec![bios, game, clone]).expect("valid sets");
    ArcadeState::Ready(Arc::new(index))
}

impl Share {
    fn board_job(&self, stem: &str, index: ArcadeState) -> BoardJob {
        let game_folder = self.0.join("roms/naomi");
        BoardJob {
            stem: stem.to_owned(),
            content: game_folder.join(format!("{stem}.zip")),
            game_folder,
            system_dc: self.0.join("state/system/naomi/dc"),
            index,
            index_file: self.0.join("missing.idx"),
        }
    }

    fn naomi(&self) {
        std::fs::create_dir_all(self.0.join("roms/naomi")).expect("folder");
    }
}

fn board_check(job: BoardJob) -> Verdict {
    run_board(job, &AtomicBool::new(false))
        .expect("not cancelled")
        .0
}

fn missing_zbios() -> Verdict {
    Verdict::MissingBoardBios {
        bios: "zbios".to_owned(),
    }
}

#[test]
fn a_naomi_game_needs_its_bios_zip_in_a_place_of_the_core() {
    let share = Share::new("board");
    share.naomi();
    std::fs::write(share.0.join("bios/zbios.zip"), b"zip").expect("a zip in bios");
    std::fs::write(share.0.join("bios/fbneo/zbios.zip"), b"zip").expect("a zip in bios");
    assert_eq!(
        board_check(share.board_job("tallship", flycast())),
        missing_zbios(),
        "a zip in bios does not count: the core does not look there"
    );
    std::fs::write(share.0.join("roms/naomi/zbios.zip"), b"zip").expect("the zip");
    let found = board_check(share.board_job("TALLSHIP", flycast()));
    assert!(matches!(found, Verdict::Pass { .. }), "{found:?}");
}

#[test]
fn a_bios_archive_in_the_dc_folder_or_as_7z_passes() {
    let share = Share::new("board-places");
    share.naomi();
    std::fs::create_dir_all(share.0.join("state/system/naomi/dc")).expect("folder");
    std::fs::write(share.0.join("state/system/naomi/dc/zbios.zip"), b"zip").expect("dc");
    let in_dc = board_check(share.board_job("tallship", flycast()));
    assert!(matches!(in_dc, Verdict::Pass { .. }), "{in_dc:?}");

    let share = Share::new("board-7z");
    share.naomi();
    std::fs::write(share.0.join("roms/naomi/zbios.7z"), b"7z").expect("7z");
    let seven = board_check(share.board_job("tallship", flycast()));
    assert!(matches!(seven, Verdict::Pass { .. }), "{seven:?}");
}

#[test]
fn a_full_non_merged_set_passes_with_no_bios_zip() {
    let share = Share::new("board-full");
    share.naomi();
    share.zip(
        "roms/naomi/tallship.zip",
        &[("tallship.ic22", 0x20_0000, 0x1234_5678)],
    );
    assert_eq!(
        board_check(share.board_job("tallship", flycast())),
        missing_zbios(),
        "a split set needs the BIOS zip"
    );
    share.zip(
        "roms/naomi/tallship.zip",
        &[
            ("tallship.ic22", 0x20_0000, 0x1234_5678),
            ("bios.bin", 0x20_0000, ZBIOS_CRC),
        ],
    );
    let full = board_check(share.board_job("tallship", flycast()));
    assert!(matches!(full, Verdict::Pass { .. }), "{full:?}");
}

#[test]
fn a_clone_passes_when_its_parent_zip_holds_the_bios_rom() {
    let share = Share::new("board-parent");
    share.naomi();
    share.zip(
        "roms/naomi/tallshipj.zip",
        &[("tallshipj.ic22", 0x20_0000, 0x8765_4321)],
    );
    assert_eq!(
        board_check(share.board_job("tallshipj", flycast())),
        missing_zbios()
    );
    share.zip(
        "roms/naomi/tallship.zip",
        &[("zbios.ic27", 0x20_0000, 0x0bad_0bad)],
    );
    let parent = board_check(share.board_job("tallshipj", flycast()));
    assert!(
        matches!(parent, Verdict::Pass { .. }),
        "the name matches, as the core falls back to it: {parent:?}"
    );
}

#[test]
fn a_7z_game_or_a_damaged_game_zip_passes() {
    let share = Share::new("board-7z-game");
    share.naomi();
    std::fs::write(share.0.join("roms/naomi/tallship.7z"), b"7z").expect("7z");
    let mut job = share.board_job("tallship", flycast());
    job.content = share.0.join("roms/naomi/tallship.7z");
    let seven = board_check(job);
    assert!(matches!(seven, Verdict::Pass { .. }), "{seven:?}");

    std::fs::write(share.0.join("roms/naomi/tallship.zip"), b"not a zip").expect("zip");
    let damaged = board_check(share.board_job("tallship", flycast()));
    assert!(matches!(damaged, Verdict::Pass { .. }), "{damaged:?}");
}

#[test]
fn a_game_folder_that_is_a_file_gives_message_6() {
    let share = Share::new("board-not-dir");
    std::fs::write(share.0.join("roms/naomi"), b"a file").expect("file");
    let verdict = board_check(share.board_job("tallship", flycast()));
    let Verdict::Unreadable { file, reason } = &verdict else {
        panic!("{verdict:?}");
    };
    assert_eq!(file, "zbios.zip");
    assert!(!reason.is_empty());
    assert!(verdict.stops());
}

#[test]
fn a_naomi_game_starts_unchecked_with_no_index_or_an_unknown_set() {
    let share = Share::new("board-unknown");
    let (verdict, state) = run_board(
        share.board_job("tallship", ArcadeState::Unread),
        &AtomicBool::new(false),
    )
    .expect("not cancelled");
    assert!(matches!(verdict, Verdict::Pass { .. }), "{verdict:?}");
    assert!(
        matches!(state, ArcadeState::Failed(_)),
        "the index file is missing"
    );
    let unknown = board_check(share.board_job("mystery", flycast()));
    assert!(matches!(unknown, Verdict::Pass { .. }), "{unknown:?}");
    let bios = board_check(share.board_job("zbios", flycast()));
    assert!(matches!(bios, Verdict::Pass { .. }), "{bios:?}");
}

#[test]
fn a_folder_with_the_name_of_the_bios_zip_is_no_zip() {
    let share = Share::new("board-folder");
    std::fs::create_dir_all(share.0.join("roms/naomi/zbios.zip")).expect("folder");
    assert_eq!(
        board_check(share.board_job("tallship", flycast())),
        missing_zbios()
    );
}

#[test]
fn a_cancelled_board_check_gives_nothing_and_its_thread_gives_the_verdict() {
    let share = Share::new("board-thread");
    assert!(
        run_board(
            share.board_job("tallship", flycast()),
            &AtomicBool::new(true)
        )
        .is_none()
    );
    let checking =
        Checking::start_board(GameId(9), share.board_job("tallship", flycast())).expect("starts");
    assert_eq!(checking.index, CheckedIndex::Naomi);
    while !checking.is_finished() {
        std::thread::yield_now();
    }
    let (found, state) = checking.join().expect("a verdict");
    assert_eq!(found, missing_zbios());
    assert!(matches!(state, ArcadeState::Ready(_)));
    let dropped =
        Checking::start_board(GameId(10), share.board_job("tallship", flycast())).expect("starts");
    drop(dropped);
}
