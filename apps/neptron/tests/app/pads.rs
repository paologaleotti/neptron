//! The pad of a game through the frontend (`docs/spec/pad-model.md`): the
//! analog pad of the core and the Controller row of the quick menu, and L
//! and R as the triggers of a pad with none.

use neptron::NextRun;
use neptron::relaunch::GameRef;
use neptron_input::{DeviceIdentity, PadButton, PadInfo};
use neptron_library::{Catalog, Source};
use neptron_types::Control;
use neptron_ui::snapshot::SettingValue;

use crate::rig::{Rig, core_path, in_child_with, test_name};

const SCRIPT: &str = "neptron-testcore 7\ncontrollers\n";

/// A system whose core names the analog pad of the test core and has
/// analog triggers.
fn catalog() -> Catalog {
    let system = "format = 1\nfolder = \"testpad\"\naliases = []\nname = \"Test Pad\"\nextensions = [\"ntc\"]\n";
    let core = "format = 1\nid = \"testpad\"\nname = \"Test Pad Core\"\nlibrary = \"testpad_libretro.so\"\nsystems = [\"testpad\"]\nlicence = \"MIT\"\nstick = true\nshoulder_triggers = true\npad_device = { id = 261, name = \"Test DualShock\" }\n";
    Catalog::from_sources(
        &[Source {
            name: "testpad",
            text: system,
        }],
        &[Source {
            name: "testpad",
            text: core,
        }],
    )
    .expect("the test catalog")
}

pub(crate) fn pad_rig(dir: &std::path::Path) -> Rig {
    let mut rig = Rig::new(dir);
    rig.catalog = Some(catalog());
    let link = rig.paths.cores.join("testpad_libretro.so");
    if !link.exists() {
        std::os::unix::fs::symlink(core_path(), link).expect("the core link");
    }
    let roms = rig.paths.roms().join("testpad");
    std::fs::create_dir_all(&roms).expect("the folder");
    std::fs::write(roms.join("Racer.ntc"), SCRIPT).expect("the game");
    rig
}

pub(crate) fn racer() -> NextRun {
    NextRun {
        pads: Vec::new(),
        game: Some(GameRef {
            system: "testpad".to_owned(),
            path: "testpad/Racer.ntc".to_owned(),
        }),
        notice: None,
    }
}

#[test]
#[ignore = "tier 2"]
fn a_game_plays_on_the_analog_pad_of_its_core_and_l_presses_l2_on_a_pad_with_none() {
    let name = test_name(
        module_path!(),
        "a_game_plays_on_the_analog_pad_of_its_core_and_l_presses_l2_on_a_pad_with_none",
    );
    in_child_with(&name, SCRIPT, |dir| {
        let mut rig = pad_rig(dir);
        rig.boot(Some(racer()));
        assert!(rig.shell().in_game());
        assert_eq!(rig.shell().port_devices().expect("a game")[0], 261);
        // The pad joins the game, so the rule of the core reaches it at
        // its connect.
        let snes = rig.plug_without_triggers(PadInfo {
            identity: DeviceIdentity::from_parts(&[b"snes"]),
            path: DeviceIdentity::from_parts(&[b"/dev/input/event9"]),
            name: "SNES pad".to_owned(),
        });
        rig.frames(10);
        rig.pads.set(snes, PadButton::LeftShoulder, true);
        rig.frames(1);
        let ports = rig.shell().ports().expect("a game");
        assert_eq!(ports.value(0, Control::L), 1);
        assert_eq!(ports.value(0, Control::L2), 1);
        assert_eq!(ports.value(0, Control::L2Analog), i16::MAX);
        rig.pads.set(snes, PadButton::LeftShoulder, false);
        rig.frames(2);

        rig.open_menu();
        rig.focus("Controller type");
        let row = rig
            .shell()
            .snapshot()
            .settings
            .rows
            .iter()
            .find(|r| r.label == "Controller type")
            .cloned()
            .expect("the row");
        assert_eq!(row.unavailable, None);
        let SettingValue::Choice { options, index } = row.value else {
            panic!("a choice")
        };
        assert_eq!(index, 0);
        let labels: Vec<_> = options.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(labels, ["Test DualShock", "Digital"]);
        rig.finish();
    });
}
