//! The folders that the launch gives a core that writes next to its
//! content when a folder is missing or is the content folder (Flycast,
//! `docs/spec/dreamcast.md`, section 1.5).

use neptron_session::{CoreFolder, CoreFolderFault, LaunchError};
use neptron_testkit::{DisplayOptions, Render};

use crate::harness::{Rig, Setup, save_folders};
use crate::with_script;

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
