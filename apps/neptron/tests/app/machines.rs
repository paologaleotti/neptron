//! One core for each machine class (`docs/spec/playstation.md`, section
//! 3): a system with a core for the PC and another for the Pis runs the
//! core of the machine, and a system with no core on the machine is hidden
//! there.

use neptron::NextRun;
use neptron::relaunch::GameRef;
use neptron_library::{Catalog, MachineClass, Source};

use crate::rig::{Rig, core_path, in_children_with, test_name};

const SCRIPT: &str = "neptron-testcore 8\n";

const SYSTEM: &str =
    "format = 1\nfolder = \"twin\"\naliases = []\nname = \"Twin\"\nextensions = [\"ntc\"]\n";

const PI_SYSTEM: &str =
    "format = 1\nfolder = \"pionly\"\naliases = []\nname = \"Pi Only\"\nextensions = [\"ntp\"]\n";

/// The core of `id` for `machines` on `systems`, which owns the mode of
/// the test core at `mode`, so the run tells which file it took.
fn core(id: &str, systems: &str, machines: &str, mode: &str) -> String {
    format!(
        "format = 1\nid = \"{id}\"\nname = \"Twin Core\"\nlibrary = \"{id}_libretro.so\"\n\
         systems = {systems}\nlicence = \"MIT\"\nmachines = {machines}\n\n\
         [options]\nneptron_testcore_mode = \"{mode}\"\n\n\
         [[option]]\nkey = \"neptron_testcore_mode\"\nclass = \"owned\"\nrule = \"fixed\"\n"
    )
}

fn catalog() -> Catalog {
    let pc = core("twinpc", "[\"twin\"]", "[\"pc\"]", "alpha");
    let pi = core(
        "twinpi",
        "[\"twin\", \"pionly\"]",
        "[\"pi3\", \"pi4\", \"pi5\"]",
        "gamma",
    );
    Catalog::from_sources(
        &[
            Source {
                name: "twin",
                text: SYSTEM,
            },
            Source {
                name: "pionly",
                text: PI_SYSTEM,
            },
        ],
        &[
            Source {
                name: "twinpc",
                text: &pc,
            },
            Source {
                name: "twinpi",
                text: &pi,
            },
        ],
    )
    .expect("the test catalog")
}

fn rig(dir: &std::path::Path, machine: MachineClass) -> Rig {
    let mut rig = Rig::new(dir);
    rig.catalog = Some(catalog());
    rig.machine = Some(machine);
    for library in ["twinpc_libretro.so", "twinpi_libretro.so"] {
        let link = rig.paths.cores.join(library);
        if !link.exists() {
            std::os::unix::fs::symlink(core_path(), link).expect("the core link");
        }
    }
    for (folder, file) in [("twin", "Quest.ntc"), ("pionly", "Quest.ntp")] {
        let roms = rig.paths.roms().join(folder);
        std::fs::create_dir_all(&roms).expect("the folder");
        std::fs::write(roms.join(file), b"game").expect("the game");
    }
    rig
}

fn game(system: &str, path: &str) -> NextRun {
    NextRun {
        pads: Vec::new(),
        game: Some(GameRef {
            system: system.to_owned(),
            path: path.to_owned(),
        }),
        notice: None,
    }
}

#[test]
#[ignore = "tier 2"]
fn a_game_runs_the_core_of_the_machine() {
    let name = test_name(module_path!(), "a_game_runs_the_core_of_the_machine");
    in_children_with(&name, SCRIPT, 2, |dir, stage| {
        let (machine, mode) = if stage == 0 {
            (MachineClass::Pc, "alpha")
        } else {
            (MachineClass::Pi3, "gamma")
        };
        let mut rig = rig(dir, machine);
        rig.boot(Some(game("twin", "twin/Quest.ntc")));
        assert!(rig.shell().in_game(), "{machine:?}");
        assert_eq!(
            rig.shell().core_option("neptron_testcore_mode").as_deref(),
            Some(mode),
            "{machine:?}"
        );
    });
}

#[test]
#[ignore = "tier 2"]
fn a_system_with_no_core_on_the_machine_does_not_start() {
    let name = test_name(
        module_path!(),
        "a_system_with_no_core_on_the_machine_does_not_start",
    );
    in_children_with(&name, SCRIPT, 2, |dir, stage| {
        let machine = if stage == 0 {
            MachineClass::Pc
        } else {
            MachineClass::Pi4
        };
        let mut rig = rig(dir, machine);
        let relaunch = rig.try_boot(Some(game("pionly", "pionly/Quest.ntp")));
        if stage == 0 {
            let (next, _) = relaunch.expect("the game does not start on the PC");
            assert_eq!(next.game, None, "the run goes back to the list");
            assert_eq!(
                next.notice.as_deref(),
                Some("Quest did not start: the system pionly is unknown.")
            );
        } else {
            assert!(relaunch.is_none(), "{machine:?}");
            assert!(rig.shell().in_game(), "{machine:?}");
        }
    });
}
