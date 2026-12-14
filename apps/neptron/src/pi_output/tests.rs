use std::fs;
use std::io;
use std::path::PathBuf;

use neptron_platform::{Connector, ConnectorStatus, Gpu};

use super::*;

/// A boot partition in a temporary folder, with its `config.txt`.
fn boot(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("neptron-pi-output-{}-{name}", std::process::id()));
    // A folder of an earlier run of the same test: a failed removal shows
    // in the asserts below.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("boot folder");
    fs::write(dir.join(FIRMWARE_CONFIG), "include neptron-output.txt\n").expect("config.txt");
    dir
}

/// A writable mount.
#[derive(Default)]
struct FakeMount {
    read_only: bool,
}

impl Remount for FakeMount {
    fn read_only(&self, _: &Path) -> io::Result<bool> {
        Ok(self.read_only)
    }

    fn remount(&mut self, _: &Path, writable: bool) -> io::Result<()> {
        self.read_only = !writable;
        Ok(())
    }
}

fn pi4(connectors: &[&str]) -> Platform {
    Platform {
        gpus: vec![Gpu {
            card: "card1".to_owned(),
            driver: Some("vc4-drm".to_owned()),
            pci_id: None,
            of_compatible: vec!["brcm,bcm2711-vc5".to_owned()],
        }],
        connectors: connectors
            .iter()
            .map(|kind| Connector {
                card: "card1".to_owned(),
                name: format!("{kind}-1"),
                kind: (*kind).to_owned(),
                status: ConnectorStatus::Unknown,
                edid: None,
            })
            .collect(),
    }
}

#[test]
fn only_a_dtparam_composite_line_gives_composite() {
    assert_eq!(PiOutput::of_file(""), PiOutput::Hdmi);
    assert_eq!(PiOutput::of_file(COMPOSITE_TEXT), PiOutput::Composite);
    assert_eq!(PiOutput::of_file("enable_tvout=1\n"), PiOutput::Hdmi);
    assert_eq!(PiOutput::of_file("\u{0}\u{1}garbage"), PiOutput::Hdmi);
    assert_eq!(
        PiOutput::of_file(&String::from_utf8_lossy(
            PiOutput::Hdmi.file_text().as_bytes()
        )),
        PiOutput::Hdmi
    );
}

#[test]
fn the_state_of_a_boot_is_composite_only_with_a_composite_connector_on_a_pi_4() {
    let hdmi = pi4(&["HDMI-A", "HDMI-A", "Writeback"]);
    let composite = pi4(&["Composite", "Writeback"]);
    assert_eq!(boot_state(&hdmi, MachineClass::Pi4), Some(PiOutput::Hdmi));
    assert_eq!(
        boot_state(&composite, MachineClass::Pi4),
        Some(PiOutput::Composite)
    );
    for other in [MachineClass::Pi3, MachineClass::Pi5, MachineClass::Pc] {
        assert_eq!(boot_state(&composite, other), None, "{other:?}");
    }
}

#[test]
fn auto_with_no_hdmi_display_switches_to_composite_once() {
    use PiOutput::{Composite, Hdmi};
    assert_eq!(boot_switch(Hdmi, None, true, Hdmi), Some(Composite));
    assert_eq!(
        boot_switch(Hdmi, None, false, Hdmi),
        None,
        "a display answered"
    );
    assert_eq!(boot_switch(Composite, None, true, Composite), None);
    assert_eq!(
        boot_switch(Hdmi, None, true, Composite),
        None,
        "the file says composite and the boot is on HDMI: no second reboot"
    );
}

#[test]
fn a_named_output_switches_the_state_it_needs_and_never_loops() {
    use PiOutput::{Composite, Hdmi};
    assert_eq!(
        boot_switch(Hdmi, Some("Composite-1"), false, Hdmi),
        Some(Composite)
    );
    assert_eq!(
        boot_switch(Composite, Some("HDMI-A-1"), false, Composite),
        Some(Hdmi)
    );
    assert_eq!(
        boot_switch(Composite, Some("HDMI-A-2"), true, Composite),
        Some(Hdmi)
    );
    assert_eq!(
        boot_switch(Hdmi, Some("HDMI-A-1"), true, Hdmi),
        None,
        "no switch to composite"
    );
    assert_eq!(
        boot_switch(Composite, Some("Composite-1"), false, Composite),
        None
    );
    assert_eq!(
        boot_switch(Hdmi, Some("Composite-1"), false, Composite),
        None
    );
}

/// A name that is no output of a Pi 4 is `auto` for the switch: else a
/// Pi 4 in the HDMI state with only a TV on the jack never gets a picture,
/// and a name such as `HDMI-A-3` in the composite state reboots at every
/// boot.
#[test]
fn a_name_that_is_no_output_of_a_pi_4_switches_as_auto() {
    use PiOutput::{Composite, Hdmi};
    for name in ["VGA-1", "DP-1", "HDMI-A-3", "Composite-2", "HDMI-A-10"] {
        assert_eq!(PiOutput::of_connector(name), None, "{name}");
        assert_eq!(
            boot_switch(Hdmi, Some(name), true, Hdmi),
            Some(Composite),
            "{name}: no display"
        );
        assert_eq!(boot_switch(Hdmi, Some(name), false, Hdmi), None, "{name}");
        assert_eq!(
            boot_switch(Composite, Some(name), false, Composite),
            None,
            "{name}: auto stays on composite"
        );
    }
    assert_eq!(PiOutput::of_connector("HDMI-A-2"), Some(Hdmi));
    assert_eq!(PiOutput::of_connector("Composite-1"), Some(Composite));
}

#[test]
fn the_switch_at_boot_writes_the_file_and_asks_for_a_reboot() {
    let dir = boot("switch");
    let mut mount = FakeMount::default();
    let mut lines = Vec::new();
    let reboot = switch_at_boot(&dir, PiOutput::Hdmi, None, true, true, &mut mount, |l| {
        lines.push(l)
    });
    assert!(reboot);
    assert_eq!(file_output(&dir), PiOutput::Composite);
    // The second boot came up on HDMI all the same: no second reboot.
    let again = switch_at_boot(&dir, PiOutput::Hdmi, None, true, true, &mut mount, |l| {
        lines.push(l)
    });
    assert!(!again);
    fs::remove_dir_all(&dir).expect("clean");
}

#[test]
fn the_switch_at_boot_writes_nothing_with_no_power_control_or_a_failed_write() {
    let dir = boot("no-power");
    let mut mount = FakeMount::default();
    let mut lines = Vec::new();
    let named = Some("Composite-1");
    assert!(!switch_at_boot(
        &dir,
        PiOutput::Hdmi,
        named,
        false,
        false,
        &mut mount,
        |l| lines.push(l)
    ));
    assert!(!dir.join(OUTPUT_FILE).exists());
    fs::remove_file(dir.join(FIRMWARE_CONFIG)).expect("unmount");
    assert!(!switch_at_boot(
        &dir,
        PiOutput::Hdmi,
        named,
        false,
        true,
        &mut mount,
        |l| lines.push(l)
    ));
    assert!(
        lines.iter().any(|l| l.contains("the output stays")),
        "{lines:?}"
    );
    fs::remove_dir_all(&dir).expect("clean");
}

#[test]
fn the_state_of_a_run_follows_its_connector_on_a_pi_4_only() {
    assert_eq!(
        run_state(MachineClass::Pi4, "Composite-1"),
        Some(PiOutput::Composite)
    );
    assert_eq!(
        run_state(MachineClass::Pi4, "HDMI-A-2"),
        Some(PiOutput::Hdmi)
    );
    assert_eq!(run_state(MachineClass::Pi5, "Composite-1"), None);
    assert_eq!(run_state(MachineClass::Pc, "HDMI-A-1"), None);
}

/// The Pi scenes of the UI show the texts of the app.
#[test]
fn the_pi_scenes_show_the_texts_of_the_app() {
    use crate::output_start::not_driven_notice;
    use neptron_ui::screens::pi_texts;

    assert_eq!(RESTARTING, pi_texts::RESTARTING);
    assert_eq!(
        crate::video_output::CHANGE_QUESTION,
        pi_texts::CHANGE_QUESTION
    );
    assert_eq!(
        crate::video_output::MACHINE_RESTART_MESSAGE,
        pi_texts::CHANGE_MESSAGE
    );
    assert_eq!(
        crate::video_output::APP_RESTART_MESSAGE,
        pi_texts::APP_RESTART_MESSAGE
    );
    assert_eq!(crate::video_output::NO_DISPLAY_HELP, pi_texts::NO_DISPLAY);
    assert_eq!(
        crate::video_restart::no_effect_notice(crate::video_restart::RuleOutput::Hdmi),
        pi_texts::NO_EFFECT_HDMI
    );
    assert_eq!(
        crate::video_start::edit_block(&crate::boot_file::FileRead::Read(
            b"a = 1\n\n\n\n\n\n[video\n".to_vec()
        ))
        .as_deref()
        .map(|t| t.trim_end_matches('.')),
        Some(pi_texts::FIX_FILE)
    );
    assert_eq!(NOT_CHANGED_NOTICE, pi_texts::NOT_CHANGED);
    assert_eq!(NEXT_START_NOTICE, pi_texts::NEXT_START);
    assert_eq!(
        not_driven_notice(Some(PiOutput::Hdmi), "Composite-1"),
        pi_texts::STAYS_ON_HDMI
    );
    assert_eq!(
        not_driven_notice(Some(PiOutput::Composite), "HDMI-A-1"),
        pi_texts::STAYS_ON_COMPOSITE
    );
    assert_eq!(
        not_driven_notice(None, "Composite-1"),
        pi_texts::NOT_HERE_COMPOSITE
    );
    assert_eq!(not_driven_notice(None, "HDMI-A-2"), pi_texts::NOT_HERE_HDMI);
    assert_eq!(
        crate::devices::NO_BOARD_SOUND_NOTICE,
        pi_texts::NO_BOARD_SOUND
    );
    assert_eq!(crate::pages::NOT_ON_BOARD, pi_texts::NOT_ON_BOARD);
    let facts = crate::video_output::MachineFacts::new(crate::video_output::Model::Pi4, Vec::new());
    let entries: Vec<String> =
        crate::video_output::menu_entries(&facts, &crate::video_output::VideoChoice::Auto, &[])
            .into_iter()
            .map(|e| crate::pages::shown_name(&e.label).to_owned())
            .collect();
    assert_eq!(entries, pi_texts::PI4_OUTPUTS);
    let menu =
        crate::video_output::menu_entries(&facts, &crate::video_output::VideoChoice::Auto, &[]);
    let shorts: Vec<&str> = menu.iter().filter_map(|e| e.short.as_deref()).collect();
    assert_eq!(shorts, pi_texts::BOARD_SHORTS);
    assert_eq!(crate::video_output::UNTESTED_HELP, pi_texts::UNTESTED_HELP);
    assert_eq!(
        crate::video_output::BOARD_RESTART_MESSAGE,
        pi_texts::BOARD_RESTART_MESSAGE
    );
    assert_eq!(
        crate::video_output::RGB_DUAL_15_MESSAGE,
        pi_texts::RGB_DUAL_15_MESSAGE
    );
    assert_eq!(
        crate::video_output::RGB_DUAL_31_MESSAGE,
        pi_texts::RGB_DUAL_31_MESSAGE
    );
    assert_eq!(
        format!(
            "Not for {}",
            crate::video_output::MonitorAnswer::Khz15.screen()
        ),
        pi_texts::NOT_FOR_15_KHZ
    );
}

/// The options of the board scene are those of the real Screen type row
/// of a board run on a 15 kHz screen on the DPI of a Pi 4, with the caps
/// of its table entry: the names, the short forms and the reasons of the
/// grid rule and of the class rule.
#[test]
fn the_screen_types_of_the_board_scene_are_those_of_the_row() {
    use neptron_ui::screens::pi_texts;
    use neptron_ui::snapshot::SettingValue;
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/monitors");
    let (presets, refused) = crate::presets::Presets::load(&dir).expect("the presets");
    assert!(refused.is_empty(), "{refused:?}");
    let gpu = Gpu {
        card: "card0".to_owned(),
        driver: Some("vc4-drm".to_owned()),
        pci_id: None,
        of_compatible: vec!["brcm,bcm2711-vc5".to_owned()],
    };
    let caps = neptron_platform::Matrix::builtin()
        .expect("the table")
        .caps_for(&gpu, "DPI");
    let detected = crate::display::Detected {
        caps: Some(caps),
        ..crate::display::Detected::default()
    };
    let menu = crate::pages::VideoMenu {
        entries: Vec::new(),
        power: true,
        blocked: None,
        interlace: Some(true),
        board: Some(crate::video_output::MonitorAnswer::Khz15),
    };
    let names = crate::pages::Names {
        presets: &presets,
        detected: &detected,
        choices: None,
        judging: false,
        scope: crate::pages::Scope::EveryGame,
        class: neptron_settings::DisplayClass::Crt,
        outputs: &[],
        video: Some(&menu),
    };
    let config =
        crate::config::Config::load(&neptron_settings::Storage::new("/nonexistent/config"), None).0;
    let page = crate::pages::display_page(&config, names, false);
    let row = page
        .rows
        .into_iter()
        .find(|r| r.label == "Screen type")
        .expect("the screen type row");
    let SettingValue::Choice { options, .. } = row.value else {
        panic!("a choice");
    };
    let real: Vec<(String, Option<String>, Option<String>)> = options
        .iter()
        .map(|o| (o.label.clone(), o.short.clone(), o.unavailable.clone()))
        .collect();
    let scene: Vec<(String, Option<String>, Option<String>)> = pi_texts::BOARD_15_SCREEN_TYPES
        .iter()
        .map(|(name, short, reason)| {
            (
                (*name).to_owned(),
                short.map(str::to_owned),
                reason.map(str::to_owned),
            )
        })
        .collect();
    assert_eq!(scene, real);
    assert_eq!(crate::pages::NO_GRID_MODE, pi_texts::NO_GRID_MODE);
}
