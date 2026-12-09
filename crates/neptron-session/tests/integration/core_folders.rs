//! The folders that the launch gives a core that writes next to its
//! content when a folder is missing or is the content folder (Flycast,
//! `docs/spec/dreamcast.md`, section 1.5), and the `.bak` copies of the
//! files that such a core writes in place (section 5). The files stand
//! for what the core wrote in an earlier session.

use neptron_session::{CoreFolder, CoreFolderFault, LaunchError};
use neptron_testkit::{DisplayOptions, Render};
use neptron_types::InPlacePattern;

use crate::harness::{Rig, Setup, save_folders};
use crate::{with_script, with_steps};

const SCRIPT: &str = "\
neptron-testcore 1
pixel_format rgb565
geometry 128 112 1333
timing 60000 48000
";

fn flycast(dir: &std::path::Path) -> Setup {
    let system = dir.join("state/system/dreamcast");
    std::fs::create_dir_all(system.join("dc")).unwrap();
    Setup {
        display: DisplayOptions {
            render: Render::Off,
            ..DisplayOptions::default()
        },
        own_core_folders: true,
        player_folders: vec![dir.join("roms"), dir.join("bios")],
        system_dir: Some(system),
        kept_save: ["*.[A-D][12].bin", "reicast/*"]
            .map(|p| InPlacePattern::parse(p).expect("valid"))
            .to_vec(),
        kept_system: vec![InPlacePattern::parse("dc/dc_nvmem.bin").expect("valid")],
        clean_marker: Some(dir.join(MARKER)),
        ..Setup::default()
    }
}

fn refusal(dir: &std::path::Path, setup: Setup) -> CoreFolderFault {
    let failed = Rig::start(dir, setup).err().expect("a refused launch");
    match failed.error {
        LaunchError::CoreFolder(fault) => fault,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_cards_the_nvram_and_the_flash_get_a_copy_before_the_load() {
    with_script!(
        "the_cards_the_nvram_and_the_flash_get_a_copy_before_the_load",
        SCRIPT,
        |dir| {
            let setup = flycast(dir);
            let system = setup.system_dir.clone().unwrap();
            let (share, _, _) = save_folders(dir);
            std::fs::create_dir_all(share.join("reicast")).unwrap();
            std::fs::write(share.join("NEP-00001.A1.bin"), b"card").unwrap();
            std::fs::write(share.join("reicast/neptest.zip.nvmem"), b"nvram").unwrap();
            std::fs::write(system.join("dc/dc_nvmem.bin"), b"flash").unwrap();
            std::fs::write(system.join("dc/dc_boot.bin"), b"bios").unwrap();
            let mut rig = Rig::launch(dir, setup);
            rig.run(2);
            let notes = rig.session.save_notes().to_vec();
            drop(rig.session.quit());
            for (path, bytes) in [
                (share.join("NEP-00001.A1.bin.bak"), &b"card"[..]),
                (share.join("reicast/neptest.zip.nvmem.bak"), b"nvram"),
                (system.join("dc/dc_nvmem.bin.bak"), b"flash"),
            ] {
                assert_eq!(std::fs::read(&path).unwrap(), bytes, "{}", path.display());
            }
            assert!(!system.join("dc/dc_boot.bin.bak").exists());
            assert_eq!(notes.len(), 3, "{notes:?}");
            assert!(notes.iter().all(|n| n.starts_with("kept a copy of ")));
        }
    );
}

/// Flycast puts `dc/` and the flash next to the games when the system
/// folder is the content folder.
#[test]
fn a_system_folder_that_is_the_content_folder_stops_the_launch() {
    with_script!(
        "a_system_folder_that_is_the_content_folder_stops_the_launch",
        SCRIPT,
        |dir| {
            let setup = Setup {
                system_dir: Some(dir.join(".")),
                ..flycast(dir)
            };
            let fault = refusal(dir, setup);
            assert!(
                matches!(
                    fault,
                    CoreFolderFault::ContentFolder {
                        which: CoreFolder::System,
                        ..
                    }
                ),
                "{fault:?}"
            );
            assert!(!dir.join("dc").exists());
        }
    );
}

/// Flycast puts the NVRAM next to the set when the save folder is the
/// content folder; a link must not hide it.
#[test]
fn a_save_folder_that_links_to_the_content_folder_stops_the_launch() {
    with_script!(
        "a_save_folder_that_links_to_the_content_folder_stops_the_launch",
        SCRIPT,
        |dir| {
            let setup = flycast(dir);
            let (share, _, _) = save_folders(dir);
            std::os::unix::fs::symlink(dir, &share).unwrap();
            let fault = refusal(dir, setup);
            assert!(
                matches!(
                    fault,
                    CoreFolderFault::ContentFolder {
                        which: CoreFolder::Save,
                        ..
                    }
                ),
                "{fault:?}"
            );
        }
    );
}

/// NEPTRON never lets the core write into the BIOS folder, even through
/// a link.
#[test]
fn a_save_folder_that_links_into_the_bios_folder_stops_the_launch() {
    with_script!(
        "a_save_folder_that_links_into_the_bios_folder_stops_the_launch",
        SCRIPT,
        |dir| {
            let setup = flycast(dir);
            let (share, _, _) = save_folders(dir);
            std::fs::create_dir_all(dir.join("bios/dc")).unwrap();
            std::os::unix::fs::symlink(dir.join("bios/dc"), &share).unwrap();
            let fault = refusal(dir, setup);
            assert!(
                matches!(
                    fault,
                    CoreFolderFault::PlayerFolder {
                        which: CoreFolder::Save,
                        ..
                    }
                ),
                "{fault:?}"
            );
            assert_eq!(std::fs::read_dir(dir.join("bios/dc")).unwrap().count(), 0);
        }
    );
}

/// With no system folder, Flycast falls back to the content folder.
#[test]
fn a_missing_system_folder_stops_the_launch() {
    with_script!("a_missing_system_folder_stops_the_launch", SCRIPT, |dir| {
        let setup = Setup {
            system_dir: Some(dir.join("state/system/naomi")),
            ..flycast(dir)
        };
        let fault = refusal(dir, setup);
        assert!(
            matches!(
                fault,
                CoreFolderFault::Missing {
                    which: CoreFolder::System,
                    ..
                }
            ),
            "{fault:?}"
        );
    });
}

/// A core that does not ask for the check keeps the launch of today, with
/// a system folder that does not exist.
#[test]
fn a_core_without_the_check_launches_with_a_missing_system_folder() {
    with_script!(
        "a_core_without_the_check_launches_with_a_missing_system_folder",
        SCRIPT,
        |dir| {
            let setup = Setup {
                own_core_folders: false,
                kept_save: Vec::new(),
                kept_system: Vec::new(),
                system_dir: Some(dir.join("none")),
                ..flycast(dir)
            };
            let mut rig = Rig::launch(dir, setup);
            rig.run(2);
            assert!(rig.session.save_notes().is_empty());
            drop(rig.session.quit());
        }
    );
}

/// A core with no system folder of its own shares `bios`, and NEPTRON
/// never writes there: the system patterns do not run, and the log says
/// so.
#[test]
fn the_system_patterns_do_not_run_on_a_shared_system_folder() {
    with_script!(
        "the_system_patterns_do_not_run_on_a_shared_system_folder",
        SCRIPT,
        |dir| {
            let setup = Setup {
                own_core_folders: false,
                ..flycast(dir)
            };
            let system = setup.system_dir.clone().unwrap();
            std::fs::write(system.join("dc/dc_nvmem.bin"), b"flash").unwrap();
            let mut rig = Rig::launch(dir, setup);
            rig.run(2);
            let notes = rig.session.save_notes().to_vec();
            drop(rig.session.quit());
            assert!(!system.join("dc/dc_nvmem.bin.bak").exists());
            assert_eq!(notes.len(), 1, "{notes:?}");
            assert!(notes[0].contains("not the core's own"), "{notes:?}");
        }
    );
}

/// The clean-unload marker of the Dreamcast core folders.
const MARKER: &str = "state/clean-unload/dreamcast";

/// A test core that refuses the game.
const REFUSE: &str = "\
neptron-testcore 2
load refuse
";

/// The card of the tests: a full card is 128 KiB.
const CARD_BYTES: usize = 128 * 1024;

fn card(byte: u8) -> Vec<u8> {
    vec![byte; CARD_BYTES]
}

/// One launch that ends with a clean quit.
fn clean_session(dir: &std::path::Path) -> Vec<String> {
    let mut rig = Rig::launch(dir, flycast(dir));
    rig.run(2);
    let notes = rig.session.save_notes().to_vec();
    drop(rig.session.quit());
    notes
}

/// A clean quit writes the marker after the unload, and the next launch
/// trusts the card and refreshes its `.bak`.
#[test]
fn a_clean_session_refreshes_the_copy() {
    with_steps!(
        "a_clean_session_refreshes_the_copy",
        SCRIPT,
        2,
        |dir, step| {
            let (share, _, _) = save_folders(dir);
            let file = share.join("NEP-00001.A1.bin");
            match step {
                0 => {
                    std::fs::create_dir_all(&share).unwrap();
                    std::fs::write(&file, card(1)).unwrap();
                    clean_session(dir);
                    assert!(
                        dir.join(MARKER).is_file(),
                        "the clean quit writes the marker"
                    );
                }
                _ => {
                    std::fs::write(&file, card(2)).unwrap();
                    let notes = clean_session(dir);
                    assert_eq!(
                        std::fs::read(share.join("NEP-00001.A1.bin.bak")).unwrap(),
                        card(2)
                    );
                    assert!(!share.join("NEP-00001.A1.bin.kept-1").exists(), "{notes:?}");
                }
            }
        }
    );
}

/// A session that a power cut ends: the core wrote `bytes` into the card,
/// and the session never quits.
fn cut_session(dir: &std::path::Path, bytes: &[u8]) {
    let (share, _, _) = save_folders(dir);
    let mut rig = Rig::launch(dir, flycast(dir));
    rig.run(2);
    std::fs::write(share.join("NEP-00001.A1.bin"), bytes).unwrap();
    drop(rig);
}

/// Case B: a card cut to zero, then a new empty card that the core makes
/// in a clean session. The good content stays in a kept file.
#[test]
fn a_card_cut_to_zero_then_formatted_keeps_the_good_content() {
    with_steps!(
        "a_card_cut_to_zero_then_formatted_keeps_the_good_content",
        SCRIPT,
        4,
        |dir, step| {
            let (share, _, _) = save_folders(dir);
            let file = share.join("NEP-00001.A1.bin");
            match step {
                0 => {
                    std::fs::create_dir_all(&share).unwrap();
                    std::fs::write(&file, card(1)).unwrap();
                    clean_session(dir);
                }
                1 => cut_session(dir, b""),
                2 => {
                    // No marker: the core formats a new card in this session.
                    let notes = clean_session(dir);
                    assert_eq!(
                        std::fs::read(share.join("NEP-00001.A1.bin.bak")).unwrap(),
                        card(1)
                    );
                    assert!(
                        notes.iter().any(|n| n.contains("NEP-00001.A1.bin.kept-1")),
                        "{notes:?}"
                    );
                    std::fs::write(&file, card(0)).unwrap();
                }
                _ => {
                    clean_session(dir);
                    assert_eq!(
                        std::fs::read(share.join("NEP-00001.A1.bin.bak")).unwrap(),
                        card(0)
                    );
                    assert_eq!(
                        std::fs::read(share.join("NEP-00001.A1.bin.kept-1")).unwrap(),
                        card(1)
                    );
                }
            }
        }
    );
}

/// Case A on the disk: a damaged card of full length after a session that
/// did not end clean.
#[test]
fn a_damaged_card_after_a_session_that_did_not_end_clean_keeps_the_copy() {
    with_steps!(
        "a_damaged_card_after_a_session_that_did_not_end_clean_keeps_the_copy",
        SCRIPT,
        3,
        |dir, step| {
            let (share, _, _) = save_folders(dir);
            let file = share.join("NEP-00001.A1.bin");
            match step {
                0 => {
                    std::fs::create_dir_all(&share).unwrap();
                    std::fs::write(&file, card(1)).unwrap();
                    clean_session(dir);
                }
                1 => cut_session(dir, &card(9)),
                _ => {
                    clean_session(dir);
                    assert_eq!(
                        std::fs::read(share.join("NEP-00001.A1.bin.bak")).unwrap(),
                        card(1)
                    );
                    assert_eq!(
                        std::fs::read(share.join("NEP-00001.A1.bin.kept-1")).unwrap(),
                        card(1)
                    );
                    assert_eq!(std::fs::read(&file).unwrap(), card(9));
                }
            }
        }
    );
}

/// The launch removes the marker before the core opens, a session that
/// never quits writes none, and a clean quit writes it again.
#[test]
fn only_a_clean_quit_writes_the_marker() {
    with_steps!(
        "only_a_clean_quit_writes_the_marker",
        SCRIPT,
        3,
        |dir, step| {
            let marker = dir.join(MARKER);
            let first = dir.join("marker-of-step-0");
            match step {
                0 => {
                    clean_session(dir);
                    std::fs::copy(&marker, &first).expect("the marker");
                }
                1 => {
                    let mut rig = Rig::launch(dir, flycast(dir));
                    assert!(!marker.exists(), "the launch removes the marker");
                    rig.run(2);
                    drop(rig);
                    assert!(!marker.exists(), "a session with no quit writes none");
                }
                _ => {
                    clean_session(dir);
                    assert_eq!(
                        std::fs::read(&marker).unwrap(),
                        std::fs::read(&first).unwrap()
                    );
                }
            }
        }
    );
}

#[test]
fn a_launch_that_fails_removes_the_marker_and_writes_none() {
    with_script!(
        "a_launch_that_fails_removes_the_marker_and_writes_none",
        REFUSE,
        |dir| {
            let marker = dir.join(MARKER);
            std::fs::create_dir_all(marker.parent().unwrap()).unwrap();
            let setup = flycast(dir);
            let text = "a marker of an earlier session";
            std::fs::write(&marker, text).unwrap();
            let failed = Rig::start(dir, setup).err().expect("a refused load");
            assert!(
                matches!(failed.error, LaunchError::Refused { .. }),
                "{:?}",
                failed.error
            );
            assert!(!marker.exists());
        }
    );
}
