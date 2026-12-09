use std::fs;
use std::io;
use std::path::PathBuf;

use neptron_platform::{Connector, ConnectorStatus, Gpu};

use super::*;
use crate::pi_output::{COMPOSITE_TEXT, FIRMWARE_CONFIG, OUTPUT_FILE};

/// A boot partition in a temporary folder, with its `config.txt`.
fn boot(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "neptron-output-start-{}-{name}",
        std::process::id()
    ));
    // A folder of an earlier run of the same test: a failed removal shows
    // in the asserts below.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("boot folder");
    fs::write(dir.join(FIRMWARE_CONFIG), "include neptron-output.txt\n").expect("config.txt");
    dir
}

/// A mount that refuses the remount read-write when `fail` is true.
struct Mount {
    fail: bool,
}

impl Remount for Mount {
    fn read_only(&self, _: &Path) -> io::Result<bool> {
        Ok(true)
    }

    fn remount(&mut self, _: &Path, writable: bool) -> io::Result<()> {
        if writable && self.fail {
            Err(io::Error::other("refused"))
        } else {
            Ok(())
        }
    }
}

/// The steps on a fixed platform, with a wait that ends as `no_display`
/// says, or with a stop for `None`.
struct Steps {
    platform: Platform,
    no_display: Option<bool>,
    mount: Mount,
    waits: u32,
    lines: Vec<String>,
}

impl Steps {
    fn on(platform: Platform) -> Self {
        Self {
            platform,
            no_display: Some(false),
            mount: Mount { fail: false },
            waits: 0,
            lines: Vec::new(),
        }
    }
}

impl StartSteps for Steps {
    type Mount = Mount;

    fn platform(&mut self) -> Platform {
        self.platform.clone()
    }

    fn wait(&mut self) -> Option<bool> {
        self.waits += 1;
        self.no_display
    }

    fn mount(&mut self) -> &mut Mount {
        &mut self.mount
    }

    fn log(&mut self, line: String) {
        self.lines.push(line);
    }
}

fn gpu(card: &str, driver: &str, compatible: &str) -> Gpu {
    Gpu {
        card: card.to_owned(),
        driver: Some(driver.to_owned()),
        pci_id: None,
        of_compatible: vec![compatible.to_owned()],
    }
}

fn connector(card: &str, name: &str, status: ConnectorStatus) -> Connector {
    Connector {
        card: card.to_owned(),
        name: name.to_owned(),
        kind: name
            .rsplit_once('-')
            .map_or(name, |(kind, _)| kind)
            .to_owned(),
        status,
        edid: None,
    }
}

/// A Pi 4 in the HDMI state: two HDMI ports, a display on the first.
fn pi4_hdmi() -> Platform {
    Platform {
        gpus: vec![gpu("card1", "vc4-drm", "brcm,bcm2711-vc5")],
        connectors: vec![
            connector("card1", "HDMI-A-1", ConnectorStatus::Connected),
            connector("card1", "HDMI-A-2", ConnectorStatus::Disconnected),
        ],
    }
}

/// A Pi 4 in the composite state.
fn pi4_composite() -> Platform {
    Platform {
        gpus: vec![gpu("card1", "vc4-drm", "brcm,bcm2711-vc5")],
        connectors: vec![
            connector("card1", "Composite-1", ConnectorStatus::Unknown),
            connector("card1", "HDMI-A-1", ConnectorStatus::Disconnected),
        ],
    }
}

fn facts<'a>(boot: &'a Path, named: Option<&'a str>) -> StartFacts<'a> {
    StartFacts {
        named,
        named_card: None,
        kept: None,
        first_run: true,
        arm: true,
        boot,
        power: true,
        matrix: None,
        held: None,
    }
}

fn opening(start: Start) -> Opening {
    match start {
        Start::Open(opening) => opening,
        other => panic!("the display opens: {other:?}"),
    }
}

/// Sets one case up: the boot folder, the facts and the steps.
type SetCase = fn(&Path, &mut StartFacts<'_>, &mut Steps);

const STAYS_ON_HDMI: &str = "The video output did not change. This start uses HDMI.";

/// The four ways in which a Pi 4 in the HDMI state with `Composite-1`
/// named takes no reboot: each takes the rule on HDMI, with a notice.
#[test]
fn a_pi_4_that_cannot_switch_to_a_named_output_takes_the_rule() {
    let cases: [(&str, SetCase); 4] = [
        ("the boot file gives composite already", |boot, _, _| {
            fs::write(boot.join(OUTPUT_FILE), COMPOSITE_TEXT).expect("boot file");
        }),
        ("no power control", |_, facts, _| facts.power = false),
        ("not the boot partition", |boot, _, _| {
            fs::remove_file(boot.join(FIRMWARE_CONFIG)).expect("config.txt");
        }),
        ("the remount fails", |_, _, steps| steps.mount.fail = true),
    ];
    for (i, (case, set)) in cases.into_iter().enumerate() {
        let boot = boot(&format!("false-path-{i}"));
        let mut facts = facts(&boot, Some("Composite-1"));
        let mut steps = Steps::on(pi4_hdmi());
        set(&boot, &mut facts, &mut steps);
        let opened = opening(start_output(&mut steps, &facts));
        assert_eq!(opened.plan, OutputPlan::Rule, "{case}");
        assert_eq!(opened.output, None, "{case}: the connector choice decides");
        assert_eq!(opened.card.as_deref(), Some("card1"), "{case}");
        assert_eq!(opened.notice.as_deref(), Some(STAYS_ON_HDMI), "{case}");
        assert_eq!(steps.waits, 1, "{case}: the rule waits");
        assert!(
            steps.lines.iter().any(|l| l.contains("cannot be driven")),
            "{case}: {:?}",
            steps.lines
        );
    }
}

#[test]
fn a_pi_4_that_can_switch_to_a_named_output_reboots() {
    let boot = boot("switch");
    let mut steps = Steps::on(pi4_hdmi());
    let start = start_output(&mut steps, &facts(&boot, Some("Composite-1")));
    assert_eq!(start, Start::Reboot);
    assert_eq!(
        fs::read_to_string(boot.join(OUTPUT_FILE)).expect("boot file"),
        COMPOSITE_TEXT
    );
}

#[test]
fn a_named_hdmi_output_in_the_composite_state_is_dropped_on_a_relaunch_too() {
    let boot = boot("relaunch");
    let kept = KeptOutput {
        connector: "Composite-1".to_owned(),
        card: Some("card1".to_owned()),
    };
    let mut steps = Steps::on(pi4_composite());
    let facts = StartFacts {
        kept: Some(&kept),
        first_run: false,
        ..facts(&boot, Some("HDMI-A-1"))
    };
    let opened = opening(start_output(&mut steps, &facts));
    assert_eq!(opened.plan, OutputPlan::Kept("Composite-1".to_owned()));
    assert_eq!(opened.output.as_deref(), Some("Composite-1"));
    assert_eq!(opened.notice, None, "the first run showed it");
    assert_eq!(steps.waits, 0, "a relaunch keeps the output with no wait");
    assert!(
        !boot.join(OUTPUT_FILE).exists(),
        "a relaunch writes nothing"
    );
}

#[test]
fn a_named_output_that_no_card_shows_takes_the_rule_on_every_machine() {
    let boot = boot("missing");
    let pc = Platform {
        gpus: vec![gpu("card0", "i915", "")],
        connectors: vec![connector("card0", "HDMI-A-1", ConnectorStatus::Connected)],
    };
    let mut steps = Steps::on(pc);
    let facts = StartFacts {
        arm: false,
        ..facts(&boot, Some("VGA-1"))
    };
    let opened = opening(start_output(&mut steps, &facts));
    assert_eq!(opened.plan, OutputPlan::Rule);
    assert_eq!(opened.machine, MachineClass::Pc);
    assert_eq!(
        opened.notice.as_deref(),
        Some("The output VGA-1 is not on this machine. The output is chosen automatically.")
    );
}

#[test]
fn a_named_output_with_no_display_is_still_opened() {
    let boot = boot("no-display");
    let mut steps = Steps::on(pi4_hdmi());
    let opened = opening(start_output(&mut steps, &facts(&boot, Some("HDMI-A-2"))));
    assert_eq!(opened.plan, OutputPlan::Named("HDMI-A-2".to_owned()));
    assert_eq!(opened.output.as_deref(), Some("HDMI-A-2"));
    assert_eq!(opened.notice, None);
    assert_eq!(steps.waits, 0);
}

#[test]
fn auto_on_a_pi_4_with_no_display_switches_to_composite() {
    let boot = boot("auto");
    let mut steps = Steps::on(pi4_hdmi());
    steps.no_display = Some(true);
    assert_eq!(start_output(&mut steps, &facts(&boot, None)), Start::Reboot);
    steps.no_display = None;
    assert_eq!(
        start_output(&mut steps, &facts(&boot, None)),
        Start::Stopped
    );
}

#[test]
fn the_card_of_a_pi_5_follows_the_connector() {
    let boot = boot("pi5");
    let pi5 = Platform {
        gpus: vec![
            gpu("card1", "vc4-drm", "brcm,bcm2712-vc6"),
            gpu("card2", "drm-rp1-vec", "raspberrypi,rp1vec"),
        ],
        connectors: vec![
            connector("card1", "HDMI-A-1", ConnectorStatus::Disconnected),
            connector("card2", "Composite-1", ConnectorStatus::Unknown),
        ],
    };
    let mut steps = Steps::on(pi5);
    let opened = opening(start_output(&mut steps, &facts(&boot, Some("Composite-1"))));
    assert_eq!(opened.machine, MachineClass::Pi5);
    assert_eq!(opened.card.as_deref(), Some("card2"));
    assert_eq!(opened.notice, None);
}

/// A Pi 4 in the HDMI state with only a TV on the jack and a name that no
/// card shows: the name is dropped, and the rule switches to composite.
#[test]
fn an_unknown_name_on_a_pi_4_with_no_hdmi_display_switches_to_composite() {
    for name in ["VGA-1", "DP-1", "HDMI-A-3"] {
        let boot = boot(&format!("unknown-{name}"));
        let mut steps = Steps::on(Platform {
            gpus: vec![gpu("card1", "vc4-drm", "brcm,bcm2711-vc5")],
            connectors: vec![
                connector("card1", "HDMI-A-1", ConnectorStatus::Disconnected),
                connector("card1", "HDMI-A-2", ConnectorStatus::Disconnected),
            ],
        });
        steps.no_display = Some(true);
        assert_eq!(
            start_output(&mut steps, &facts(&boot, Some(name))),
            Start::Reboot,
            "{name}: {:?}",
            steps.lines
        );
        assert_eq!(
            fs::read_to_string(boot.join(OUTPUT_FILE)).expect("boot file"),
            COMPOSITE_TEXT
        );
    }
}

#[test]
fn an_unknown_name_on_a_pi_4_in_the_composite_state_stays_with_no_reboot() {
    let boot = boot("unknown-composite");
    fs::write(boot.join(OUTPUT_FILE), COMPOSITE_TEXT).expect("boot file");
    let mut steps = Steps::on(pi4_composite());
    steps.no_display = Some(true);
    let opened = opening(start_output(&mut steps, &facts(&boot, Some("HDMI-A-3"))));
    assert_eq!(opened.plan, OutputPlan::Rule);
    assert_eq!(
        fs::read_to_string(boot.join(OUTPUT_FILE)).expect("boot file"),
        COMPOSITE_TEXT,
        "nothing written"
    );
}

/// A PC whose sysfs shows a card that the launcher does not hold.
fn pc_with_a_card_not_held() -> Platform {
    Platform {
        gpus: vec![gpu("card0", "i915", ""), gpu("card1", "amdgpu", "")],
        connectors: vec![
            connector("card0", "HDMI-A-1", ConnectorStatus::Disconnected),
            connector("card1", "DP-1", ConnectorStatus::Connected),
        ],
    }
}

#[test]
fn the_rule_sees_only_the_cards_that_the_launcher_holds() {
    let boot = boot("held");
    let held = ["card0".to_owned()];
    let mut steps = Steps::on(pc_with_a_card_not_held());
    let facts = StartFacts {
        arm: false,
        held: Some(&held),
        ..facts(&boot, None)
    };
    let opened = opening(start_output(&mut steps, &facts));
    assert_eq!(opened.plan, OutputPlan::Rule);
    assert_ne!(opened.card.as_deref(), Some("card1"), "card1 is not held");
    let named = StartFacts {
        named_card: None,
        named: Some("DP-1"),
        ..facts
    };
    let opened = opening(start_output(&mut steps, &named));
    assert_eq!(opened.plan, OutputPlan::Rule, "DP-1 is on a card not held");
    assert_ne!(opened.card.as_deref(), Some("card1"));
}

#[test]
fn a_relaunch_whose_kept_card_is_not_held_takes_the_rule() {
    let boot = boot("kept-not-held");
    let held = ["card0".to_owned()];
    let kept = KeptOutput {
        connector: "DP-1".to_owned(),
        card: Some("card1".to_owned()),
    };
    let mut steps = Steps::on(pc_with_a_card_not_held());
    let facts = StartFacts {
        arm: false,
        first_run: false,
        kept: Some(&kept),
        held: Some(&held),
        ..facts(&boot, None)
    };
    let opened = opening(start_output(&mut steps, &facts));
    assert_eq!(opened.plan, OutputPlan::Rule);
    assert_ne!(opened.card.as_deref(), Some("card1"));
    assert!(
        steps.lines.iter().any(|l| l.contains("is gone")),
        "{:?}",
        steps.lines
    );
}

/// A named connector opens on the card that the choice names, also when
/// another card has a connector of that name with a display on it.
#[test]
fn a_named_connector_opens_on_its_own_card() {
    let boot = boot("named-card");
    let platform = Platform {
        gpus: Vec::new(),
        connectors: vec![
            connector("card0", "HDMI-A-1", ConnectorStatus::Connected),
            connector("card1", "HDMI-A-1", ConnectorStatus::Disconnected),
        ],
    };
    let mut steps = Steps::on(platform);
    let facts = StartFacts {
        named_card: Some("card1"),
        arm: false,
        ..facts(&boot, Some("HDMI-A-1"))
    };
    let opened = opening(start_output(&mut steps, &facts));
    assert_eq!(opened.output.as_deref(), Some("HDMI-A-1"));
    assert_eq!(opened.card.as_deref(), Some("card1"));
    // The folder is the test's own; a failed removal leaves a temp folder.
    let _ = fs::remove_dir_all(&boot);
}
