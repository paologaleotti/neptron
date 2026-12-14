//! The console's width on a 15 kHz CRT through the launch path
//! (`docs/spec/console-line-width.md`): a game run finds the timing of its
//! system, or of the board of its set in the arcade index, and the mode
//! on the wire is the mode that the screen simulator gives the same game
//! through the policy. A Neo Geo set gets one mode from the `neogeo` and
//! the `arcade` folder; a board with no timing keeps the mode of
//! Switchres. The arcade index holds the set names and boards of the
//! FinalBurn Neo DAT, and no ROM.

use std::path::Path;

use neptron::NextRun;
use neptron_library::arcade::{self, ArcadeIndex, IndexSource, SetRecord};
use neptron_testkit::screen::{GlassOptions, Tables, card_of, simulate};
use neptron_types::Modeline;

use crate::rig::{Rig, in_child_with, in_children_with, test_name};

/// A Mega Drive game in H40: 320x224 at 59.922 Hz.
const MEGA_DRIVE_SCRIPT: &str = "\
neptron-testcore 1
geometry 320 224 1333
timing 59922 48000
";

/// A Neo Geo game as FinalBurn Neo draws it: 304x224 at 59.180 Hz, the
/// rate of the arcade table.
const NEO_GEO_SCRIPT: &str = "\
neptron-testcore 1
geometry 304 224 1333
timing 59180 48000
";

/// R-Type: 384x256 at 55 Hz.
const RTYPE_SCRIPT: &str = "\
neptron-testcore 1
geometry 384 256 1333
timing 55000 48000
";

/// The GPU entry whose limits are those of the rig's display for these
/// modes: no clock floor that the modes reach, widths to 1920, and no
/// clock grid, as the fake display has none. A Pi 3 or 4 DPI has a grid
/// and gets other modes.
const SIMULATOR_GPU: &str = "pi5_rp1_dpi";

fn launch(system: &str, path: &str) -> NextRun {
    NextRun {
        pads: Vec::new(),
        game: Some(neptron::relaunch::GameRef {
            system: system.to_owned(),
            path: path.to_owned(),
        }),
        notice: None,
    }
}

/// A rig on `generic_15` with the test core under the library name of
/// `library`.
fn crt_rig(dir: &Path, library: &str) -> Rig {
    let rig = Rig::new(dir);
    let config = rig.paths.config();
    std::fs::create_dir_all(&config).expect("the config folder");
    std::fs::write(
        config.join("global.toml"),
        "schema_version = 1\n\n[display]\nmonitor = \"generic_15\"\n",
    )
    .expect("the settings");
    let link = rig.paths.cores.join(library);
    if !link.exists() {
        std::os::unix::fs::symlink(crate::rig::core_path(), link).expect("the core link");
    }
    rig
}

/// Gives the rig a data folder with the shipped data and an arcade index
/// of the sets `(name, board)`.
fn with_boards(rig: &mut Rig, root: &Path, sets: &[(&str, &str)]) {
    let shipped = rig.paths.data.clone();
    let data = root.join("data");
    std::fs::create_dir_all(data.join("arcade")).expect("folder");
    for entry in std::fs::read_dir(&shipped).expect("the shipped data") {
        let entry = entry.expect("an entry");
        let target = data.join(entry.file_name());
        if !target.exists() {
            std::os::unix::fs::symlink(entry.path(), target).expect("a link");
        }
    }
    let sets = sets
        .iter()
        .map(|(name, board)| {
            let mut set = SetRecord::new((*name).to_owned(), (*name).to_owned());
            set.board = (*board).to_owned();
            set
        })
        .collect();
    let source = IndexSource {
        core: "fbneo".to_owned(),
        ..IndexSource::default()
    };
    let index = ArcadeIndex::from_sets(source, sets).expect("valid sets");
    std::fs::write(
        data.join("arcade/fbneo.idx"),
        arcade::encode(&index).expect("encodes"),
    )
    .expect("the index");
    rig.paths.data = data;
}

/// The file of a set. The core host gives a zip to a core whose own rules
/// ask for it whole (FinalBurn Neo); the test core asks for a path, so the
/// set is a plain file with the name of the set, and the test core reads
/// its script, not the content.
fn write_set(path: &Path) {
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("folder");
    std::fs::write(path, b"test core content").expect("the set");
}

/// Boots the game run of `next` and gives the mode on the wire once the
/// game's lines show.
fn game_mode(rig: &mut Rig, next: NextRun, lines: u16) -> Modeline {
    rig.boot(Some(next));
    rig.scanned();
    rig.until(600, "the game's mode", |r| {
        r.display.active_mode().is_some_and(|m| m.vactive == lines)
    });
    let mode = rig.display.active_mode().expect("a mode");
    rig.finish();
    mode
}

/// The mode that the screen simulator gives `source` on `generic_15`:
/// the policy of the product, with the timing of the source, or with none
/// when `untimed`.
fn simulated(source: &str, untimed: bool) -> Modeline {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tables = Tables::load(&root).expect("the tables");
    let mut case = tables
        .named_case_on("generic_15", Some(SIMULATOR_GPU), source, &[])
        .expect("the case");
    if untimed {
        // A name with no timing key: the same source and widths, no timing.
        case.source.name = format!("untimed {source}");
    }
    let options = GlassOptions {
        overscan_permille: None,
        size: (64, 48),
        turn: neptron_testkit::screen::Turn::R0,
    };
    let frame = card_of(&case);
    let outcome = simulate(&case, &frame, &options).expect("the case runs");
    outcome.wire.shown.expect("a picture").mode
}

/// The active time of `mode`, in nanoseconds.
fn active_ns(mode: &Modeline) -> u64 {
    u64::from(mode.hactive) * 1_000_000_000 / u64::from(mode.pclock_hz)
}

/// A Mega Drive game on `generic_15` gets the mode of its timing: the
/// 47.68 µs of the console, not the 48.9 µs of the preset's porches.
#[test]
#[ignore = "tier 2"]
fn a_console_game_gets_the_mode_of_its_timing() {
    let test = test_name(module_path!(), "a_console_game_gets_the_mode_of_its_timing");
    in_child_with(&test, MEGA_DRIVE_SCRIPT, |dir| {
        let mut rig = crt_rig(dir, "genesis_plus_gx_libretro.so");
        let game = rig.paths.roms().join("megadrive");
        std::fs::create_dir_all(&game).expect("folder");
        std::fs::write(game.join("Sonic.md"), b"test core content").expect("a game");
        let wire = game_mode(&mut rig, launch("megadrive", "megadrive/Sonic.md"), 224);
        assert_eq!(wire, simulated("md_320", false));
        let untimed = simulated("md_320", true);
        assert_ne!(wire, untimed, "the timing changes the mode");
        assert_eq!(wire.hactive, untimed.hactive);
        assert!(active_ns(&wire).abs_diff(47_678) <= 50, "{wire:?}");
        assert!(active_ns(&untimed) > 48_500, "{untimed:?}");
    });
}

/// A Neo Geo set gets one mode from the `neogeo` and the `arcade` folder:
/// the board of the set decides.
#[test]
#[ignore = "tier 2"]
fn a_neo_geo_set_gets_one_mode_from_both_folders() {
    let test = test_name(
        module_path!(),
        "a_neo_geo_set_gets_one_mode_from_both_folders",
    );
    // One process hosts one core: a stage for each folder, and the mode of
    // each stage in a file for the last one to compare.
    in_children_with(&test, NEO_GEO_SCRIPT, 2, |dir, stage| {
        let folder = ["neogeo", "arcade"][usize::try_from(stage).expect("a stage")];
        let root = dir.join(folder);
        std::fs::create_dir_all(&root).expect("folder");
        let mut rig = crt_rig(&root, "fbneo_libretro.so");
        with_boards(&mut rig, &root, &[("mslug", "neogeo/d_neogeo.cpp")]);
        write_set(&rig.paths.roms().join(folder).join("mslug.ntc"));
        let path = format!("{folder}/mslug.ntc");
        let mode = game_mode(&mut rig, launch(folder, &path), 224);
        std::fs::write(dir.join(format!("mode-{folder}")), format!("{mode:?}")).expect("the mode");
        if stage == 1 {
            let read =
                |f: &str| std::fs::read_to_string(dir.join(format!("mode-{f}"))).expect("a mode");
            assert_eq!(read("neogeo"), read("arcade"), "one mode from both folders");
            assert_eq!(mode, simulated("neogeo", false));
            assert_ne!(
                mode,
                simulated("neogeo", true),
                "the board's timing applies"
            );
        }
    });
}

/// R-Type's board has no timing: the game keeps the mode of Switchres.
#[test]
#[ignore = "tier 2"]
fn an_arcade_game_with_no_timing_keeps_the_mode_of_switchres() {
    let test = test_name(
        module_path!(),
        "an_arcade_game_with_no_timing_keeps_the_mode_of_switchres",
    );
    in_child_with(&test, RTYPE_SCRIPT, |dir| {
        let mut rig = crt_rig(dir, "fbneo_libretro.so");
        with_boards(&mut rig, dir, &[("rtype", "irem/d_m72.cpp")]);
        let roms = rig.paths.roms().join("arcade");
        std::fs::create_dir_all(&roms).expect("folder");
        write_set(&roms.join("rtype.ntc"));
        let wire = game_mode(&mut rig, launch("arcade", "arcade/rtype.ntc"), 256);
        assert_eq!(wire, simulated("rtype", true));
        assert_eq!(wire, simulated("rtype", false), "no timing for the board");
    });
}
