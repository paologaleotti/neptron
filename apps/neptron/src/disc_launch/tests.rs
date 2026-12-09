use super::*;

use crate::test_disc::{Dir, EU, US, catalog};

fn run(dir: &Dir, content: &Path, game: &str) -> Result<DiscLaunch, Stop> {
    let catalog = catalog();
    let system = catalog.system("testdisc").unwrap().clone();
    prepare(
        &system,
        content,
        game,
        (&dir.0.join("bios"), &dir.0.join("state/system/testdisc")),
        &CoreLayout::default(),
    )
}

#[test]
fn a_missing_bios_names_the_file_of_the_region_and_the_folder() {
    let dir = Dir::new("missing");
    let game = dir.put("roms/Quest (Europe).chd", b"");
    let (notice, log) = run(&dir, &game, "Quest (Europe)").unwrap_err();
    assert_eq!(
        notice,
        "Quest (Europe) did not start: the Test Disc BIOS is missing. Put td-eu.bin in the bios folder."
    );
    assert_eq!(log, ["BIOS td-us.bin: missing", "BIOS td-eu.bin: missing"]);
}

#[test]
fn a_wrong_file_under_the_right_name_is_named() {
    let dir = Dir::new("wrong");
    dir.put("bios/sub/TD-US.BIN", b"not the bios 16b");
    let game = dir.put("roms/Quest (USA).chd", b"");
    let (notice, _) = run(&dir, &game, "Quest (USA)").unwrap_err();
    assert_eq!(
        notice,
        "Quest (USA) did not start: td-us.bin is not a good Test Disc BIOS. Put a good copy of td-us.bin in the bios folder."
    );
}

#[test]
fn a_good_copy_under_any_name_goes_to_the_system_folder_of_the_core() {
    let dir = Dir::new("found");
    dir.put("bios/psx/my europe bios.bin", EU);
    dir.put("state/system/testdisc/old.bin", b"a file of the core");
    dir.put("state/system/testdisc/td-us.bin", b"an old copy");
    let game = dir.put("roms/Quest (USA).chd", b"");
    let launch = run(&dir, &game, "Quest (USA)").expect("any region serves");
    let folder = dir.0.join("state/system/testdisc");
    assert_eq!(launch.system_dir, folder);
    assert_eq!(fs::read(folder.join("td-eu.bin")).unwrap(), EU);
    assert_eq!(
        fs::read(folder.join("old.bin")).unwrap(),
        b"a file of the core",
        "a file of another name stays"
    );
    assert!(
        !folder.join("td-us.bin").exists(),
        "an old copy of a BIOS file that is gone goes"
    );
    assert_eq!(launch.numbers, [1]);
    let survey = launch.survey.expect("the survey");
    assert!(survey.entries("testdisc")[1].is_found());
    assert_eq!(
        fs::read(dir.0.join("bios/psx/my europe bios.bin")).unwrap(),
        EU,
        "the user's file is as it was"
    );
}

#[test]
fn the_disc_files_are_checked_before_the_bios() {
    let dir = Dir::new("discs");
    dir.put("bios/us.bin", US);
    let cue = dir.put("roms/Saga (Disc 1).cue", b"FILE \"s1.bin\" BINARY\n");
    dir.put("roms/Saga (Disc 2).cue", b"FILE \"s2.bin\" BINARY\n");
    dir.put("roms/s1.bin", b"");
    let (notice, _) = run(&dir, &cue, "Saga").unwrap_err();
    assert_eq!(
        notice,
        "Saga did not start: the disc file s2.bin is missing. Put it beside Saga (Disc 2).cue."
    );
    dir.put("roms/s2.bin", b"");
    let launch = run(&dir, &cue, "Saga").expect("the launch");
    assert_eq!(launch.more_discs, [dir.0.join("roms/Saga (Disc 2).cue")]);
    assert_eq!(launch.numbers, [1, 2]);
    let m3u = dir.put("roms/Empty.m3u", b"# nothing\n");
    let (notice, _) = run(&dir, &m3u, "Empty").unwrap_err();
    assert_eq!(notice, "Empty did not start: Empty.m3u names no disc file.");
}

#[test]
fn a_folder_that_cannot_be_made_stops_the_launch() {
    let dir = Dir::new("blocked");
    dir.put("bios/us.bin", US);
    dir.put("state/system", b"a file where the folder goes");
    let game = dir.put("roms/Quest (USA).chd", b"");
    let (notice, log) = run(&dir, &game, "Quest (USA)").unwrap_err();
    assert_eq!(
        notice,
        "Quest (USA) did not start: the BIOS files could not be prepared."
    );
    assert!(
        log.last()
            .unwrap()
            .starts_with("cannot write the BIOS copies")
    );
}

#[test]
fn a_system_with_no_discs_and_no_bios_keeps_the_bios_folder() {
    let dir = Dir::new("plain");
    let catalog = neptron_library::Catalog::builtin().unwrap();
    let nes = catalog.system("nes").unwrap();
    let game = dir.put("roms/Game.nes", b"");
    let launch = prepare(
        nes,
        &game,
        "Game",
        (&dir.0.join("bios"), &dir.0.join("sys")),
        &CoreLayout::default(),
    )
    .unwrap();
    assert_eq!(launch.system_dir, dir.0.join("bios"));
    assert_eq!(launch.survey, None);
    assert!(launch.numbers.is_empty());
}

#[test]
fn an_equal_copy_is_not_written_again() {
    let dir = Dir::new("same-copy");
    dir.put("bios/eu.bin", EU);
    let game = dir.put("roms/Quest (Europe).chd", b"");
    run(&dir, &game, "Quest (Europe)").expect("the first launch");
    let copy = dir.0.join("state/system/testdisc/td-eu.bin");
    let first = fs::metadata(&copy).unwrap();
    // A hard link shares the inode: a write by rename would replace it.
    let witness = dir.0.join("witness");
    fs::hard_link(&copy, &witness).unwrap();
    run(&dir, &game, "Quest (Europe)").expect("the second launch");
    let again = fs::metadata(&copy).unwrap();
    use std::os::unix::fs::MetadataExt;
    assert_eq!(again.ino(), first.ino(), "no new file");
    fs::write(&copy, b"damaged copy 16b").unwrap();
    run(&dir, &game, "Quest (Europe)").expect("the third launch");
    assert_eq!(fs::read(&copy).unwrap(), EU, "a different copy is written");
}

#[test]
fn a_source_that_changed_after_the_check_is_not_copied() {
    let dir = Dir::new("changed");
    let source = dir.put("bios/eu.bin", EU);
    let catalog = catalog();
    let system = catalog.system("testdisc").unwrap();
    let survey = bios::survey_systems(
        &dir.0.join("bios"),
        &[system],
        &std::sync::atomic::AtomicBool::new(false),
    );
    fs::write(&source, b"other content 16").unwrap();
    let folder = dir.0.join("sys");
    let entries = survey.entries("testdisc");
    let copies = plan_copies(entries, &[], None);
    let err = fill_system_folder(&folder, entries, &[], &copies).unwrap_err();
    assert!(err.to_string().contains("changed after the check"), "{err}");
    assert!(!folder.join("td-eu.bin").exists());
}

fn entry(file: &str, region: Option<Region>, found: bool) -> BiosEntry {
    BiosEntry {
        file: bios::BiosFile {
            file: file.to_owned(),
            region,
            size: 16,
            crc32: vec![1],
        },
        status: if found {
            BiosStatus::Found(PathBuf::from(format!("/bios/{file}")))
        } else {
            BiosStatus::Missing
        },
    }
}

fn targets(copies: &[(String, &BiosEntry)]) -> Vec<(String, String)> {
    copies
        .iter()
        .map(|(name, e)| (name.clone(), e.file.file.clone()))
        .collect()
}

fn pair(a: &str, b: &str) -> (String, String) {
    (a.to_owned(), b.to_owned())
}

/// Two versions of one region and a file of no region: a core that finds
/// its BIOS by content gets the file of no region and the first found
/// version of each region, in file order.
#[test]
fn a_core_that_reads_the_content_gets_the_first_version_of_each_region() {
    let entries = [
        entry("us-new.bin", Some(Region::NtscU), false),
        entry("us-a.bin", Some(Region::NtscU), true),
        entry("us-b.bin", Some(Region::NtscU), true),
        entry("eu.bin", Some(Region::Pal), true),
        entry("all.bin", None, true),
    ];
    assert_eq!(
        targets(&plan_copies(&entries, &[], Some(Region::Pal))),
        [
            pair("all.bin", "all.bin"),
            pair("us-a.bin", "us-a.bin"),
            pair("eu.bin", "eu.bin")
        ]
    );
}

/// A core that opens one name for each region gets the first version of
/// that region under its name; a region with none gets the BIOS of the
/// game's region, and else any found BIOS (OP-119, point 11).
#[test]
fn a_core_that_opens_names_gets_the_bios_of_the_rule_under_each_name() {
    let names = [
        (Region::NtscJ, "jp.bin".to_owned()),
        (Region::NtscU, "us.bin".to_owned()),
        (Region::Pal, "eu.bin".to_owned()),
    ];
    let entries = [
        entry("scph-us-1.bin", Some(Region::NtscU), false),
        entry("scph-us-2.bin", Some(Region::NtscU), true),
        entry("scph-eu.bin", Some(Region::Pal), true),
    ];
    assert_eq!(
        targets(&plan_copies(&entries, &names, Some(Region::Pal))),
        [
            pair("jp.bin", "scph-eu.bin"),
            pair("us.bin", "scph-us-2.bin"),
            pair("eu.bin", "scph-eu.bin")
        ]
    );
    assert_eq!(
        targets(&plan_copies(&entries, &names, None))[0],
        pair("jp.bin", "scph-us-2.bin"),
        "no region known: the first found BIOS"
    );
    let none = [entry("scph-us-1.bin", Some(Region::NtscU), false)];
    assert!(plan_copies(&none, &names, None).is_empty());
}

/// The copies go in under the names of the core only, and an old copy
/// under the name of an entry is removed.
#[test]
fn the_names_of_the_core_get_the_copies_and_old_copies_go() {
    let dir = Dir::new("names");
    dir.put("bios/my us bios.bin", US);
    dir.put("state/system/testdisc/td-eu.bin", b"an old copy");
    dir.put("state/system/testdisc/memcard.bin", b"a file of the core");
    let game = dir.put("roms/Quest (Europe).chd", b"");
    let catalog = catalog();
    let system = catalog.system("testdisc").unwrap().clone();
    let names = [(Region::NtscU, "core-us.bin".to_owned())];
    let launch = prepare(
        &system,
        &game,
        "Quest (Europe)",
        (&dir.0.join("bios"), &dir.0.join("state/system/testdisc")),
        &CoreLayout {
            bios_names: &names,
            ..CoreLayout::default()
        },
    )
    .expect("a BIOS of another region serves");
    let folder = launch.system_dir;
    assert_eq!(fs::read(folder.join("core-us.bin")).unwrap(), US);
    assert!(!folder.join("td-eu.bin").exists(), "an old copy goes");
    assert!(
        !folder.join("td-us.bin").exists(),
        "only the names of the core"
    );
    assert_eq!(
        fs::read(folder.join("memcard.bin")).unwrap(),
        b"a file of the core"
    );
}

/// A core that opens its BIOS in a subfolder of its system folder gets the
/// copies there, and its system folder is the folder above.
#[test]
fn the_copies_go_in_the_bios_subfolder_of_the_core() {
    let dir = Dir::new("subfolder");
    dir.put("bios/us.bin", US);
    let game = dir.put("roms/Quest (USA).chd", b"");
    let catalog = catalog();
    let system = catalog.system("testdisc").unwrap().clone();
    let core_system = dir.0.join("state/system/testdisc");
    let launch = prepare(
        &system,
        &game,
        "Quest (USA)",
        (&dir.0.join("bios"), &core_system),
        &CoreLayout {
            bios_subfolder: Some("dc"),
            own_system_folder: true,
            ..CoreLayout::default()
        },
    )
    .expect("the launch");
    assert_eq!(launch.system_dir, core_system);
    assert_eq!(fs::read(core_system.join("dc/td-us.bin")).unwrap(), US);
    assert!(!core_system.join("td-us.bin").exists());
}

/// A system with no BIOS files whose core writes into its system folder
/// gets a folder of its own under the state area, never `share/bios`.
#[test]
fn a_core_with_its_own_folder_never_gets_the_bios_folder() {
    let dir = Dir::new("own-folder");
    let catalog = neptron_library::Catalog::builtin().unwrap();
    let naomi = catalog.system("naomi").unwrap();
    let flycast = catalog.core_for("naomi").unwrap();
    let game = dir.put("roms/naomi/set.zip", b"");
    let core_system = dir.0.join("state/system/naomi");
    let launch = prepare(
        naomi,
        &game,
        "Set",
        (&dir.0.join("bios"), &core_system),
        &CoreLayout::of(flycast),
    )
    .unwrap();
    assert_eq!(launch.system_dir, core_system);
    assert!(core_system.is_dir(), "the folder exists before the load");
    assert!(!dir.0.join("bios").exists(), "nothing in share/bios");
    assert_eq!(launch.survey, None);

    let blocked = Dir::new("own-folder-blocked");
    blocked.put("state/system", b"a file where the folder goes");
    let (notice, log) = prepare(
        naomi,
        &game,
        "Set",
        (
            &blocked.0.join("bios"),
            &blocked.0.join("state/system/naomi"),
        ),
        &CoreLayout::of(flycast),
    )
    .unwrap_err();
    assert_eq!(
        notice,
        "Set did not start: the folder of the core could not be made."
    );
    assert!(log[0].starts_with("cannot make "), "{log:?}");
}

/// The Dreamcast BIOS goes to `dc/dc_boot.bin` in the system folder of the
/// Dreamcast, where Flycast opens it.
#[test]
fn the_dreamcast_bios_goes_where_flycast_opens_it() {
    let dir = Dir::new("dreamcast");
    let catalog = neptron_library::Catalog::builtin().unwrap();
    let dreamcast = catalog.system("dreamcast").unwrap();
    let flycast = catalog.core_for("dreamcast").unwrap();
    let game = dir.put("roms/dreamcast/Game (USA).gdi", b"1\n1 0 4 2352 t1.bin 0\n");
    dir.put("roms/dreamcast/t1.bin", b"");
    let core_system = dir.0.join("state/system/dreamcast");
    let (notice, _) = prepare(
        dreamcast,
        &game,
        "Game (USA)",
        (&dir.0.join("bios"), &core_system),
        &CoreLayout::of(flycast),
    )
    .unwrap_err();
    assert_eq!(
        notice,
        "Game (USA) did not start: the Dreamcast BIOS is missing. Put dc_boot.bin in the bios folder."
    );
    assert!(!core_system.join("dc").exists());
}
