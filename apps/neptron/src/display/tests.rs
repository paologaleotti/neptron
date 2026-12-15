use neptron_platform::{Connector, Gpu, UNKNOWN_GPU_CAPS};
use neptron_types::{CrtRange, MonitorKind, MonitorProfile, TvStandard};

use super::*;

/// EDID blobs of `tests/fixtures/edid`, made from the VESA E-EDID and
/// CTA-861 specifications. No blob is the EDID of a real display.
const PANEL_1080P: &[u8] = include_bytes!("../../tests/fixtures/edid/panel_1080p.bin");
const PANEL_2160P: &[u8] = include_bytes!("../../tests/fixtures/edid/panel_2160p.bin");
const TV_720P: &[u8] = include_bytes!("../../tests/fixtures/edid/tv_720p.bin");
const CRT_ANALOG: &[u8] = include_bytes!("../../tests/fixtures/edid/crt_analog.bin");

fn presets() -> Presets {
    let profile = |id: &str| MonitorProfile {
        id: id.to_owned(),
        kind: MonitorKind::Crt { ranges: Vec::new() },
    };
    Presets::from_profiles(vec![profile(SAFE_START_PROFILE), profile("pc_31_120")])
}

fn connector(name: &str, kind: &str, edid: Option<&[u8]>) -> Connector {
    Connector {
        card: "card0".to_owned(),
        name: name.to_owned(),
        kind: kind.to_owned(),
        status: ConnectorStatus::Connected,
        edid: edid.map(<[u8]>::to_vec),
    }
}

fn platform(connectors: Vec<Connector>) -> Platform {
    Platform {
        gpus: vec![Gpu {
            card: "card0".to_owned(),
            driver: Some("i915".to_owned()),
            pci_id: None,
            of_compatible: Vec::new(),
        }],
        connectors,
    }
}

fn broken() -> Vec<u8> {
    let mut b = PANEL_1080P.to_vec();
    b[0x40] ^= 0x01;
    b
}

#[test]
fn with_no_edid_the_safe_default_is_the_15_khz_start() {
    let safe = Detected::default().safe(&presets(), AUTO).expect("safe");
    let detected = Detected::default();
    assert_eq!(detected.monitor_setting(&safe.monitor), SAFE_START_PROFILE);
    assert_eq!(safe.settings.style.key(), "auto");
    assert_eq!(safe.settings.refresh.key(), "exact");
    assert_eq!(
        Detected::default().safe(&Presets::default(), AUTO),
        Err(MonitorError::NoSafeProfile)
    );
}

/// What `auto` drives on each display: `(what, connector type,
/// subconnector, EDID, monitor id)`.
type Row<'a> = (&'a str, &'a str, Option<&'a str>, Option<&'a [u8]>, &'a str);

#[test]
fn auto_and_the_safe_start_of_each_display() {
    let broken = broken();
    let rows: [Row<'_>; 9] = [
        (
            "1080p HDMI panel",
            "HDMI-A",
            None,
            Some(PANEL_1080P),
            "panel_npt_1080",
        ),
        (
            "4K DisplayPort panel",
            "DP",
            Some("Native"),
            Some(PANEL_2160P),
            "panel_npt_2160",
        ),
        ("720p TV", "HDMI-A", None, Some(TV_720P), "panel_npt_0720"),
        (
            "DP with an analog EDID",
            "DP",
            None,
            Some(CRT_ANALOG),
            "edid_npt_0071",
        ),
        (
            "HDMI with an analog EDID",
            "HDMI-A",
            None,
            Some(CRT_ANALOG),
            "edid_npt_0071",
        ),
        (
            "DP to VGA with a digital EDID",
            "DP",
            Some("VGA"),
            Some(PANEL_1080P),
            SAFE_START_PROFILE,
        ),
        ("VGA CRT", "VGA", None, Some(CRT_ANALOG), "edid_npt_0071"),
        (
            "broken EDID",
            "HDMI-A",
            None,
            Some(&broken),
            SAFE_START_PROFILE,
        ),
        ("no EDID", "HDMI-A", None, None, SAFE_START_PROFILE),
    ];
    for (what, kind, sub, edid, id) in rows {
        let name = format!("{kind}-1");
        let p = platform(vec![connector(&name, kind, edid)]);
        let mut detected = Detected::of(&p, &name, sub);
        detected.fit_to(&UNKNOWN_GPU_CAPS);
        let auto = detected.monitor(AUTO, &presets()).expect("auto");
        assert_eq!(auto.profile().id, id, "{what}");
        // A panel on a digital link is trusted with `auto`; a named
        // preset on it is not trusted.
        let panel = id.starts_with("panel_");
        assert_eq!(detected.trusts(AUTO), panel, "{what}");
        assert_eq!(detected.trusts(FLAT), panel, "{what}");
        assert!(!detected.trusts("pc_31_120"), "{what}");
        let safe = detected.safe(&presets(), AUTO).expect("safe");
        assert_eq!(safe.monitor.profile().id, id, "{what}");
        // A named preset bounds its safe default. `pc_31_120` lies inside
        // the 30 to 71 kHz analog EDID, so the safe default has its
        // ranges with the pixel clock limit of the EDID; with a panel EDID
        // or none, no signal, because it has no range under 19 kHz.
        let named = detected
            .safe(&shipped_presets(), "pc_31_120")
            .expect("safe");
        let expected = if id.starts_with("edid_") {
            format!("pc_31_120@{id}")
        } else {
            "pc_31_120@no_signal".to_owned()
        };
        assert_eq!(named.monitor.profile().id, expected, "{what} with a preset");
        assert_eq!(
            detected.notices.is_empty(),
            !matches!(
                what,
                "broken EDID" | "DP to VGA with a digital EDID" | "4K DisplayPort panel"
            ),
            "{what}: {:?}",
            detected.notices
        );
    }
}

/// The shipped presets of `data/monitors`.
fn shipped_presets() -> Presets {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/monitors");
    let (presets, issues) = Presets::load(&dir).expect("the monitor folder");
    assert!(issues.is_empty(), "{issues:?}");
    presets
}

/// The highest line rate of a CRT profile, in millihertz.
fn highest_line_rate_mhz(profile: &MonitorProfile) -> u64 {
    match &profile.kind {
        MonitorKind::Crt { ranges } => ranges.iter().map(|r| r.h_max_mhz).max().expect("a range"),
        MonitorKind::FlatPanel { .. } | MonitorKind::Tv { .. } => panic!("no CRT: {profile:?}"),
    }
}

/// A 15 kHz CRT behind a device that reports an analog EDID of a PC
/// monitor (30 to 71 kHz): the safe default of a named 15 kHz preset is
/// never the EDID profile, on a VGA output and on a digital connector.
#[test]
fn a_named_15_khz_preset_never_falls_back_to_a_pc_range_edid() {
    let presets = shipped_presets();
    for kind in ["VGA", "DP", "HDMI-A"] {
        let name = format!("{kind}-1");
        let p = platform(vec![connector(&name, kind, Some(CRT_ANALOG))]);
        let detected = Detected::of(&p, &name, None);
        let edid = detected.edid.as_ref().expect("an analog EDID profile");
        assert!(
            highest_line_rate_mhz(&edid.profile) > 31_000_000,
            "{edid:?}"
        );
        for setting in ["arcade_15", "generic_15"] {
            let named = presets.get(setting).expect("the preset");
            let safe = detected.safe(&presets, setting).expect("safe");
            assert_eq!(
                safe.monitor.profile().id,
                SAFE_START_PROFILE,
                "{kind} with {setting}"
            );
            assert!(
                highest_line_rate_mhz(safe.monitor.profile()) <= highest_line_rate_mhz(named),
                "{kind} with {setting}: {safe:?}"
            );
            assert_eq!(
                detected.monitor_setting(&safe.monitor),
                SAFE_START_PROFILE,
                "a revert to it never names auto"
            );
        }
        let auto = detected.safe(&presets, AUTO).expect("safe");
        assert_eq!(
            auto.monitor,
            Monitor::Edid(edid.clone()),
            "auto keeps the EDID"
        );
    }
}

/// An analog EDID inside the named preset gives the safe default: it
/// knows the display, and every mode it gives is a mode of the preset. The
/// safe default carries the preset's id, so a revert writes the preset,
/// never `auto`.
#[test]
fn an_analog_edid_inside_the_named_preset_stays_the_safe_default() {
    let presets = shipped_presets();
    let arcade = presets.get("arcade_15").expect("arcade_15").clone();
    let edid = EdidProfile {
        profile: MonitorProfile {
            id: "edid_npt_0015".to_owned(),
            kind: arcade.kind.clone(),
        },
        pclock_max_hz: 30_000_000,
        formula: None,
        name: None,
    };
    let detected = Detected {
        edid: Some(edid.clone()),
        ..Detected::default()
    };
    let safe = detected.safe(&presets, "arcade_15").expect("safe");
    let Monitor::Edid(got) = &safe.monitor else {
        panic!("{safe:?}");
    };
    assert_eq!(
        got.profile.kind, edid.profile.kind,
        "the ranges of the EDID"
    );
    assert_eq!(got.profile.id, "arcade_15@edid_npt_0015");
    assert_eq!(got.pclock_max_hz, edid.pclock_max_hz);
    assert_eq!(detected.monitor_setting(&safe.monitor), "arcade_15");
}

/// An EDID range carries the sync polarity of its timing formula (GTF
/// gives a negative horizontal and a positive vertical pulse), and the
/// presets carry their own. An EDID inside the preset gives its ranges
/// with the polarity of the preset, or the validator refuses every mode of
/// the safe default.
#[test]
fn an_edid_inside_the_preset_takes_the_sync_polarity_of_the_preset() {
    let presets = shipped_presets();
    let preset = presets.get("pc_70_120").expect("pc_70_120");
    let mut range = ranges(preset)[1];
    range.h_min_mhz = 31_000_000;
    range.h_max_mhz = 60_000_000;
    range.hsync_positive = false;
    range.vsync_positive = true;
    let mut edid = pc_edid();
    edid.profile.kind = MonitorKind::Crt {
        ranges: vec![range],
    };
    assert!(inside(&edid.profile, preset));
    let (safe, written) = safe_of(&analog(edid), "pc_70_120");
    let got = ranges(safe.profile());
    assert_eq!(
        line_rates_khz(safe.profile()),
        [(31, 60)],
        "the EDID ranges"
    );
    for r in got {
        assert_eq!(
            (r.hsync_positive, r.vsync_positive),
            (false, false),
            "the polarity of pc_70_120: {r:?}"
        );
    }
    assert_eq!(written, "pc_70_120");
}

/// `arcade_15` named on a 15 kHz EDID inside it, a revert to the safe
/// default, then a device that shows a PC EDID of 30 to 71 kHz (a KVM, a
/// dongle): the setting still names `arcade_15`, so the next safe default
/// is inside `arcade_15` too, never the 31 kHz EDID.
#[test]
fn a_revert_on_an_edid_inside_the_preset_keeps_the_preset_named() {
    let presets = shipped_presets();
    let arcade = presets.get("arcade_15").expect("arcade_15").clone();
    let inner = EdidProfile {
        profile: MonitorProfile {
            id: "edid_npt_0015".to_owned(),
            kind: arcade.kind.clone(),
        },
        pclock_max_hz: 30_000_000,
        formula: None,
        name: None,
    };
    let first = analog(inner);
    let safe = first.safe(&presets, "arcade_15").expect("safe");
    let written = first.monitor_setting(&safe.monitor);
    assert_eq!(written, "arcade_15", "a revert writes the preset");
    assert!(inside(safe.monitor.profile(), &arcade));

    let switched = analog(pc_edid());
    let next = switched.safe(&presets, &written).expect("safe");
    assert!(inside(next.monitor.profile(), &arcade), "{next:?}");
    let wanted = switched.monitor(&written, &presets).expect("wanted");
    assert!(inside(wanted.profile(), &arcade));
}

/// A named preset whose highest line rate is under that of the safe
/// start is its own safe default, on every display that is not trusted.
#[test]
fn a_preset_under_the_safe_start_is_its_own_safe_default() {
    let presets = shipped_presets();
    let start = presets.get(SAFE_START_PROFILE).expect("the safe start");
    let ntsc = presets.get("ntsc").expect("ntsc");
    assert!(highest_line_rate_mhz(ntsc) < highest_line_rate_mhz(start));
    let vga = platform(vec![connector("VGA-1", "VGA", Some(CRT_ANALOG))]);
    let panel = platform(vec![connector("HDMI-A-1", "HDMI-A", Some(PANEL_1080P))]);
    for detected in [
        Detected::default(),
        Detected::of(&vga, "VGA-1", None),
        Detected::of(&panel, "HDMI-A-1", None),
    ] {
        let safe = detected.safe(&presets, "ntsc").expect("safe");
        assert_eq!(safe.monitor, Monitor::Profile(ntsc.clone()), "{detected:?}");
    }
}

#[test]
fn a_named_output_never_takes_the_edid_of_another_display() {
    let p = platform(vec![
        connector("HDMI-A-1", "HDMI-A", Some(PANEL_1080P)),
        connector("VGA-1", "VGA", None),
    ]);
    let vga = Detected::of(&p, "VGA-1", None);
    assert_eq!(vga.edid, None);
    assert_eq!(vga.panel, None);
    let auto = Detected::of(&p, AUTO, None);
    assert_eq!(
        auto.edid.map(|e| e.profile.id).as_deref(),
        Some("panel_npt_1080")
    );
    assert_eq!(vga.outputs, ["HDMI-A-1", "VGA-1"]);
    // A VGA output with no EDID is often `unknown` (a 15 kHz CRT), and a
    // named output can be `disconnected`: neither takes the panel's EDID.
    for status in [ConnectorStatus::Unknown, ConnectorStatus::Disconnected] {
        let p = platform(vec![
            connector("HDMI-A-1", "HDMI-A", Some(PANEL_1080P)),
            Connector {
                status,
                ..connector("VGA-1", "VGA", None)
            },
        ]);
        let vga = Detected::of(&p, "VGA-1", None);
        assert_eq!(vga.edid, None, "{status:?}");
        assert_eq!(vga.panel, None, "{status:?}");
        let safe = vga.safe(&presets(), AUTO).expect("safe");
        assert_eq!(safe.monitor.profile().id, SAFE_START_PROFILE, "{status:?}");
    }
    // A name that no connector has (a window, a typo) takes no EDID
    // either; only `auto` looks at the other displays.
    let window = Detected::of(&p, "window", None);
    assert_eq!(window.edid, None);
}

/// A PC with a VGA CRT with no EDID on `card0` and an HDMI panel on
/// `card1`: with `auto`, the class and the EDID come from the card that
/// the backend drives.
#[test]
fn auto_reads_only_the_connectors_of_its_card() {
    let p = Platform {
        gpus: Vec::new(),
        connectors: vec![
            connector("VGA-1", "VGA", None),
            Connector {
                card: "card1".to_owned(),
                ..connector("HDMI-A-1", "HDMI-A", Some(PANEL_1080P))
            },
        ],
    };
    let on_vga = Detected::of_on(&p, Some("card0"), AUTO, None);
    assert_eq!(on_vga.edid, None, "the panel is on the other card");
    assert_eq!(on_vga.panel, None);
    assert_eq!(on_vga.outputs, ["VGA-1"]);
    let on_panel = Detected::of_on(&p, Some("card1"), AUTO, None);
    assert!(on_panel.panel.is_some());
    assert_eq!(on_panel.outputs, ["HDMI-A-1"]);
}

#[test]
fn a_connector_name_on_two_cards_uses_the_edid_of_its_own_card() {
    let p = Platform {
        gpus: Vec::new(),
        connectors: vec![
            connector("HDMI-A-1", "HDMI-A", Some(PANEL_1080P)),
            Connector {
                card: "card1".to_owned(),
                ..connector("HDMI-A-1", "HDMI-A", Some(TV_720P))
            },
        ],
    };
    let id = |d: Detected| d.edid.map(|e| e.profile.id);
    assert_eq!(
        id(Detected::of_on(&p, Some("card1"), "HDMI-A-1", None)).as_deref(),
        Some("panel_npt_0720")
    );
    assert_eq!(
        id(Detected::of_on(&p, Some("card0"), "HDMI-A-1", None)).as_deref(),
        Some("panel_npt_1080")
    );
    assert_eq!(
        id(Detected::of_on(&p, Some("card2"), "HDMI-A-1", None)),
        None,
        "no such connector on that card: no EDID"
    );
}

#[test]
fn only_the_composite_output_of_the_rp1_is_marked() {
    let gpu = |card: &str, driver: &str| Gpu {
        card: card.to_owned(),
        driver: Some(driver.to_owned()),
        pci_id: None,
        of_compatible: Vec::new(),
    };
    let on = |card: &str, name: &str, kind: &str| Connector {
        card: card.to_owned(),
        status: ConnectorStatus::Unknown,
        ..connector(name, kind, None)
    };
    let pi5 = Platform {
        gpus: vec![gpu("card1", "vc4-drm"), gpu("card2", RP1_COMPOSITE_DRIVER)],
        connectors: vec![
            on("card1", "HDMI-A-1", "HDMI-A"),
            on("card2", "Composite-1", "Composite"),
        ],
    };
    assert!(Detected::of_on(&pi5, Some("card2"), "Composite-1", None).rp1_composite);
    assert!(!Detected::of_on(&pi5, Some("card1"), "HDMI-A-1", None).rp1_composite);
    let pi4 = Platform {
        gpus: vec![gpu("card1", "vc4-drm")],
        connectors: vec![on("card1", "Composite-1", "Composite")],
    };
    assert!(!Detected::of_on(&pi4, Some("card1"), "Composite-1", None).rp1_composite);
}

#[test]
fn a_1080p_panel_starts_in_its_native_mode() {
    let p = platform(vec![connector("HDMI-A-1", "HDMI-A", Some(PANEL_1080P))]);
    let mut detected = Detected::of(&p, "HDMI-A-1", None);
    detected.fit_to(&UNKNOWN_GPU_CAPS);
    assert_eq!(detected.auto_text(), "NPT FHD 24  1920x1080 60 Hz");
    assert_eq!(
        detected.flat_text().as_deref(),
        Some("NPT FHD 24  1920x1080 60 Hz")
    );
    assert!(!detected.is_crt(AUTO, &presets()));
    assert!(
        detected.is_crt("pc_31_120", &presets()),
        "a CRT preset wins"
    );
    assert!(!detected.is_crt(FLAT, &presets()));
    assert_eq!(detected.panel_size(), Some((1920, 1080)));
    let auto = detected.monitor(AUTO, &presets()).expect("auto");
    assert_eq!(detected.monitor_setting(&auto), AUTO);
    assert!(detected.auto_is_panel());
    assert!(detected.trusts(AUTO));
    let safe = detected.safe(&presets(), AUTO).expect("safe");
    assert_eq!(
        safe.monitor, auto,
        "a trusted panel is its own safe default"
    );
    let named = detected.safe(&presets(), "pc_31_120").expect("safe");
    assert_eq!(named.monitor.profile().id, SAFE_START_PROFILE);
    assert_eq!(detected.monitor_setting(&named.monitor), SAFE_START_PROFILE);
}

#[test]
fn a_4k_panel_above_the_limits_starts_in_its_largest_mode_that_fits() {
    let p = platform(vec![connector("DP-1", "DP", Some(PANEL_2160P))]);
    let mut detected = Detected::of(&p, "DP-1", None);
    assert_eq!(detected.panel_size(), Some((3840, 2160)), "before the fit");
    detected.fit_to(&UNKNOWN_GPU_CAPS);
    assert_eq!(detected.auto_text(), "NPT UHD 27  1920x1080 60 Hz");
    assert_eq!(
        detected.notices,
        [
            "The panel's native mode 3840x2160 60 Hz is above what this system sends (1920x1200 at 165 MHz). It runs at 1920x1080 60 Hz."
        ]
    );
    let wide = GpuCaps {
        pclock_max_hz: 600_000_000,
        max_width: 4096,
        max_height: 4096,
        ..UNKNOWN_GPU_CAPS
    };
    let mut native = Detected::of(&p, "DP-1", None);
    native.fit_to(&wide);
    assert_eq!(native.auto_text(), "NPT UHD 27  3840x2160 60 Hz");
    assert!(native.notices.is_empty());
}

#[test]
fn flat_drives_an_lcd_with_a_vga_input_in_its_listed_modes() {
    let p = platform(vec![connector("DP-1", "DP", Some(CRT_ANALOG))]);
    let mut detected = Detected::of(&p, "DP-1", Some("VGA"));
    detected.fit_to(&UNKNOWN_GPU_CAPS);
    assert!(!detected.trusts(FLAT), "an analog link is never trusted");
    let safe = detected.safe(&presets(), AUTO).expect("safe");
    assert_eq!(
        safe.monitor.profile().id,
        "edid_npt_0071",
        "auto is the CRT path"
    );
    assert_eq!(detected.monitor_setting(&safe.monitor), AUTO);
    assert!(detected.is_crt(AUTO, &presets()));
    let flat = detected.monitor(FLAT, &presets()).expect("flat");
    assert_eq!(flat.profile().id, "panel_npt_0071");
    assert_eq!(detected.monitor_setting(&flat), FLAT);
    let entry = MonitorRef::of(&flat);
    assert_eq!(detected.rebuild(&presets(), &entry), Some(flat));
    assert_eq!(
        Detected::default().monitor(FLAT, &presets()),
        Err(MonitorError::NoPanel)
    );
}

#[test]
fn a_monitor_setting_names_a_preset_or_auto() {
    let detected = Detected::default();
    let safe = detected.safe(&presets(), AUTO).expect("safe");
    let auto = detected.monitor(AUTO, &presets()).expect("auto");
    assert_eq!(auto, safe.monitor);
    let pc = detected.monitor("pc_31_120", &presets()).expect("pc");
    assert_eq!(detected.monitor_setting(&pc), "pc_31_120");
    assert_eq!(
        detected.monitor("gone", &presets()),
        Err(MonitorError::Unknown("gone".to_owned()))
    );
    assert_eq!(detected.auto_text(), SAFE_START_PROFILE);
    assert_eq!(detected.flat_text(), None);
    assert!(detected.is_crt(AUTO, &presets()));
}

#[test]
fn a_record_entry_is_built_again() {
    let detected = Detected::default();
    let id = |id: &str| MonitorRef::Profile { id: id.to_owned() };
    assert!(detected.rebuild(&presets(), &id("pc_31_120")).is_some());
    assert!(detected.rebuild(&presets(), &id("gone")).is_none());
    let edid = MonitorRef::Edid {
        id: "edid_npt_0071".to_owned(),
    };
    assert!(detected.rebuild(&presets(), &edid).is_none(), "no EDID now");
    let p = platform(vec![connector("HDMI-A-1", "HDMI-A", Some(PANEL_1080P))]);
    let panel = Detected::of(&p, "HDMI-A-1", None);
    assert!(
        panel.rebuild(&presets(), &edid).is_none(),
        "another display"
    );
    let entry = MonitorRef::Edid {
        id: "panel_npt_1080".to_owned(),
    };
    assert!(panel.rebuild(&presets(), &entry).is_some());
}

#[test]
fn an_unreadable_sysfs_detects_nothing() {
    assert_eq!(
        Detected::read(Path::new("/nonexistent/sys"), AUTO, None),
        Detected::default()
    );
}

#[test]
fn every_mode_of_the_fixtures_has_a_whole_khz_clock() {
    for edid in [PANEL_1080P, PANEL_2160P, TV_720P, CRT_ANALOG] {
        let panel = panel_profile_from_edid(edid).expect("a panel profile");
        let MonitorKind::FlatPanel { modes } = panel.profile.kind else {
            panic!("a panel");
        };
        for mode in modes {
            assert!(mode.pclock_is_whole_khz(), "{mode:?}");
        }
    }
}

const PANEL_2160P_RB: &[u8] = include_bytes!("../../tests/fixtures/edid/panel_2160p_rb.bin");

/// An HD 530, the GPU of the bench.
fn hd_530(connectors: Vec<Connector>) -> Platform {
    let mut p = platform(connectors);
    p.gpus[0].pci_id = Some(neptron_platform::PciId {
        vendor: 0x8086,
        device: 0x1912,
    });
    p
}

#[test]
fn a_4k_displayport_panel_runs_in_its_native_mode_on_an_hd_530() {
    let p = hd_530(vec![connector("DP-1", "DP", Some(PANEL_2160P_RB))]);
    let mut detected = Detected::of(&p, "DP-1", None);
    let caps = detected.backend_caps(AUTO);
    assert_eq!(
        (caps.pclock_max_hz, caps.max_width, caps.max_height),
        (533_250_000, 3840, 2160),
        "the buffers hold the native mode"
    );
    detected.fit_to(&caps);
    assert_eq!(detected.auto_text(), "NPT UHD DP  3840x2160 59.99 Hz");
    assert!(detected.notices.is_empty(), "{:?}", detected.notices);
}

#[test]
fn a_4k_hdmi_panel_falls_to_1080p60_not_2160p30() {
    // HDMI 1.4 on the HD 530: 300 MHz. 2160p60 and 2160p50 (594 MHz) are
    // out, 2160p30 would halve a 60 Hz game.
    let p = hd_530(vec![connector("HDMI-A-1", "HDMI-A", Some(PANEL_2160P))]);
    let mut detected = Detected::of(&p, "HDMI-A-1", None);
    let caps = detected.backend_caps(AUTO);
    assert_eq!(caps.pclock_max_hz, 300_000_000);
    detected.fit_to(&caps);
    assert_eq!(detected.auto_text(), "NPT UHD 27  1920x1080 60 Hz");
    assert_eq!(detected.notices.len(), 1, "{:?}", detected.notices);
}

/// A 4K TV whose preferred mode is 2160p30: the 2160p60 detailed timing
/// of `PANEL_2160P` at half its pixel clock, with the checksum made again.
fn tv_2160p30() -> Vec<u8> {
    let mut edid = PANEL_2160P.to_vec();
    let clock_10khz: u16 = 29_700;
    edid[0x36..0x38].copy_from_slice(&clock_10khz.to_le_bytes());
    let sum = edid[..127].iter().fold(0u8, |s, b| s.wrapping_add(*b));
    edid[127] = 0u8.wrapping_sub(sum);
    edid
}

/// The Pi sends at most 1920x1080 to a panel (OP-134, Q7). From the EDID
/// to the cut of the detection, 1080p60 is the mode of a 4K TV with a
/// 30 Hz preferred mode, never 2160p30, which drops every other frame of
/// a 60 Hz game.
#[test]
fn a_4k30_preferred_mode_gives_1080p60_on_the_hdmi_of_a_pi() {
    let edid = tv_2160p30();
    for compatible in ["brcm,bcm2711-vc5", "brcm,bcm2712-vc6"] {
        let p = Platform {
            gpus: vec![Gpu {
                card: "card0".to_owned(),
                driver: Some("vc4-drm".to_owned()),
                pci_id: None,
                of_compatible: vec![compatible.to_owned()],
            }],
            connectors: vec![connector("HDMI-A-1", "HDMI-A", Some(&edid))],
        };
        let mut detected = Detected::of(&p, "HDMI-A-1", None);
        let preferred = detected
            .edid
            .as_ref()
            .and_then(|e| e.panel_mode())
            .map(|m| (m.hactive, m.field_rate_mhz()));
        assert_eq!(preferred, Some((3840, 30_000)), "{compatible}");
        let caps = detected.backend_caps(AUTO);
        assert_eq!(
            (caps.max_width, caps.max_height),
            (1920, 1080),
            "{compatible}"
        );
        detected.fit_to(&caps);
        assert!(
            detected.auto_text().ends_with("1920x1080 60 Hz"),
            "{compatible}: {}",
            detected.auto_text()
        );
        assert_eq!(detected.notices.len(), 1, "{:?}", detected.notices);
    }
}

#[test]
fn the_crt_path_keeps_its_caps_and_buffers() {
    let analog = |kind: &str, sub| {
        let p = hd_530(vec![connector(
            &format!("{kind}-1"),
            kind,
            Some(CRT_ANALOG),
        )]);
        Detected::of(&p, &format!("{kind}-1"), sub).backend_caps(AUTO)
    };
    let bench = analog("DP", None);
    assert_eq!(
        (bench.pclock_max_hz, bench.max_width, bench.max_height),
        (165_000_000, 1920, 1200),
        "the DP-to-VGA bench"
    );
    assert_eq!(analog("VGA", None), bench);
    // A CRT preset on a panel output keeps the analog caps.
    let p = hd_530(vec![connector("DP-1", "DP", Some(PANEL_2160P_RB))]);
    let panel = Detected::of(&p, "DP-1", None);
    let preset = panel.backend_caps("pc_31_120");
    assert_eq!(preset.pclock_max_hz, 165_000_000);
}

const PANEL_1440P: &[u8] = include_bytes!("../../tests/fixtures/edid/panel_1440p.bin");

/// An Intel GPU of gen12 or newer on i915: no digital limits in the table.
fn gen12(connectors: Vec<Connector>) -> Platform {
    let mut p = hd_530(connectors);
    p.gpus[0].pci_id = Some(neptron_platform::PciId {
        vendor: 0x8086,
        device: 0x9a49,
    });
    p
}

/// What `auto` starts in for `edid` on connector `kind` of `platform`.
fn start(platform: fn(Vec<Connector>) -> Platform, kind: &str, edid: &[u8]) -> (String, GpuCaps) {
    let name = format!("{kind}-1");
    let p = platform(vec![connector(&name, kind, Some(edid))]);
    let mut detected = Detected::of(&p, &name, None);
    let caps = detected.backend_caps(AUTO);
    detected.fit_to(&caps);
    (detected.auto_text(), caps)
}

/// What a start shows: (what, GPU, connector type, EDID, `auto` text).
type StartRow<'a> = (
    &'a str,
    fn(Vec<Connector>) -> Platform,
    &'a str,
    &'a [u8],
    &'a str,
);

#[test]
fn a_digital_link_takes_the_panel_native_mode_when_the_link_allows_it() {
    let rows: [StartRow<'_>; 6] = [
        (
            "1440p on DP",
            hd_530,
            "DP",
            PANEL_1440P,
            "NPT QHD 27  2560x1440 59.95 Hz",
        ),
        (
            "1440p on HDMI",
            hd_530,
            "HDMI-A",
            PANEL_1440P,
            "NPT QHD 27  2560x1440 59.95 Hz",
        ),
        (
            "2160p on DP",
            hd_530,
            "DP",
            PANEL_2160P_RB,
            "NPT UHD DP  3840x2160 59.99 Hz",
        ),
        (
            "2160p on HDMI 1.4",
            hd_530,
            "HDMI-A",
            PANEL_2160P_RB,
            "NPT UHD DP  1920x1080 60 Hz",
        ),
        (
            "1440p, no digital limits",
            gen12,
            "DP",
            PANEL_1440P,
            "NPT QHD 27  1920x1080 60 Hz",
        ),
        (
            "1080p on DP",
            hd_530,
            "DP",
            PANEL_1080P,
            "NPT FHD 24  1920x1080 60 Hz",
        ),
    ];
    for (what, platform, kind, edid, text) in rows {
        let (shown, caps) = start(platform, kind, edid);
        assert_eq!(shown, text, "{what}");
        assert!(caps.pclock_max_hz >= 165_000_000, "{what}");
    }
}

#[test]
fn the_output_kind_picks_the_limits() {
    // (what, connector, subconnector, EDID, monitor setting, output kind,
    // highest pixel clock, buffer size)
    let analog = (OutputKind::Analog, 165_000_000, (1920, 1200));
    type Row<'a> = (
        &'a str,
        &'a str,
        Option<&'a str>,
        &'a [u8],
        &'a str,
        (OutputKind, u32, (u16, u16)),
    );
    let rows: [Row<'_>; 7] = [
        (
            "panel on DP",
            "DP",
            None,
            PANEL_2160P_RB,
            AUTO,
            (OutputKind::Digital, 533_250_000, (3840, 2160)),
        ),
        (
            "panel on HDMI",
            "HDMI-A",
            None,
            PANEL_1440P,
            AUTO,
            (OutputKind::Digital, 300_000_000, (2560, 1440)),
        ),
        (
            "flat on the same panel",
            "DP",
            None,
            PANEL_1440P,
            FLAT,
            (OutputKind::Digital, 533_250_000, (2560, 1440)),
        ),
        (
            "the bench: analog EDID over DP",
            "DP",
            None,
            CRT_ANALOG,
            AUTO,
            analog,
        ),
        (
            "flat on the bench keeps the analog limits",
            "DP",
            None,
            CRT_ANALOG,
            FLAT,
            analog,
        ),
        (
            "a CRT preset on a panel output",
            "DP",
            None,
            PANEL_1440P,
            "pc_31_120",
            analog,
        ),
        (
            "a DAC with a digital EDID",
            "DP",
            Some("VGA"),
            PANEL_1440P,
            AUTO,
            analog,
        ),
    ];
    for (what, kind, sub, edid, name, (output, clock, size)) in rows {
        let connector_name = format!("{kind}-1");
        let p = hd_530(vec![connector(&connector_name, kind, Some(edid))]);
        let detected = Detected::of(&p, &connector_name, sub);
        assert_eq!(detected.output_for(name), output, "{what}");
        let caps = detected.backend_caps(name);
        assert_eq!(
            (caps.pclock_max_hz, (caps.max_width, caps.max_height)),
            (clock, size),
            "{what}"
        );
    }
    assert_eq!(Detected::default().output, OutputKind::Analog, "no EDID");
}

#[test]
fn before_the_display_opens_the_caps_follow_the_profile() {
    // auto with a VGA output first: the caps come from the HDMI panel that
    // gave the profile, not from the first connected output.
    let p = hd_530(vec![
        connector("HDMI-A-1", "HDMI-A", Some(PANEL_1440P)),
        connector("VGA-1", "VGA", None),
    ]);
    let mut p2 = p.clone();
    p2.connectors.reverse();
    let auto = Detected::of(&p2, AUTO, None);
    assert_eq!(
        auto.digital_caps.map(|c| c.pclock_max_hz),
        Some(300_000_000)
    );
    assert_eq!(auto.backend_caps(AUTO).pclock_max_hz, 300_000_000);
    let named = Detected::of(&p2, "VGA-1", None);
    assert_eq!(named.backend_caps(AUTO).pclock_max_hz, 165_000_000);
}

#[test]
fn an_analog_output_never_runs_with_the_digital_limits() {
    // The display opened with the digital caps of a DP panel EDID, then
    // the kernel reports a VGA subconnector: a DAC. The policy gets the
    // analog caps.
    let p = hd_530(vec![connector("DP-1", "DP", Some(PANEL_1440P))]);
    let before = Detected::of(&p, AUTO, None);
    let opened = before.backend_caps(AUTO);
    assert_eq!(opened.pclock_max_hz, 533_250_000);
    let after = Detected::of(&p, "DP-1", Some("VGA"));
    assert_eq!(after.output, OutputKind::Analog);
    let policy = after.policy_caps(&opened);
    assert_eq!(
        (policy.pclock_max_hz, policy.max_width, policy.max_height),
        (165_000_000, 1920, 1200)
    );
    assert_eq!(policy.pclock_min_hz, opened.pclock_min_hz);
    // A digital adapter with no EDID, opened ahead of a panel: analog.
    let bare = hd_530(vec![
        connector("DP-1", "DP", None),
        connector("HDMI-A-1", "HDMI-A", Some(PANEL_1440P)),
    ]);
    let adapter = Detected::of(&bare, "DP-1", None);
    assert_eq!(adapter.output, OutputKind::Analog);
    assert_eq!(adapter.policy_caps(&opened).pclock_max_hz, 165_000_000);
    // A digital panel keeps the caps the display opened with.
    let panel = Detected::of(&p, "DP-1", None);
    assert_eq!(panel.policy_caps(&opened), opened);
}

#[test]
fn the_identity_names_the_monitor_on_the_driven_connector() {
    assert_eq!(Detected::default().identity(), NO_EDID_IDENTITY);
    let one = platform(vec![
        connector("VGA-1", "VGA", Some(CRT_ANALOG)),
        connector("HDMI-A-1", "HDMI-A", Some(PANEL_1080P)),
    ]);
    let vga = Detected::of(&one, "VGA-1", None).identity();
    let hdmi = Detected::of(&one, "HDMI-A-1", None).identity();
    assert!(vga.starts_with("edid-") && vga.len() == 21, "{vga}");
    assert_ne!(vga, hdmi);
    assert_eq!(vga, Detected::of(&one, "VGA-1", None).identity(), "stable");
    let blind = platform(vec![connector("VGA-1", "VGA", None)]);
    assert_eq!(Detected::of(&blind, "VGA-1", None).identity(), "none");
    assert_eq!(
        Detected::of(&one, AUTO, None).identity(),
        "none",
        "only the driven connector counts"
    );
}

/// A Pi 3: HDMI with no display and the composite connector, whose status
/// is always `unknown`.
fn pi3() -> Platform {
    Platform {
        gpus: vec![Gpu {
            card: "card1".to_owned(),
            driver: Some("vc4-drm".to_owned()),
            pci_id: None,
            of_compatible: vec!["brcm,bcm2835-vc4".to_owned()],
        }],
        connectors: vec![
            Connector {
                card: "card1".to_owned(),
                status: ConnectorStatus::Disconnected,
                ..connector("HDMI-A-1", "HDMI-A", None)
            },
            Connector {
                card: "card1".to_owned(),
                status: ConnectorStatus::Unknown,
                ..connector("Composite-1", "Composite", None)
            },
        ],
    }
}

fn composite(offered: &[TvStandard]) -> Detected {
    Detected::of(&pi3(), "Composite-1", None).with_tv(Some(offered.to_vec()))
}

#[test]
fn a_tv_output_drives_the_profile_of_its_standard_whatever_the_monitor() {
    let detected = composite(&TvStandard::ALL);
    assert!(detected.is_tv());
    assert_eq!(
        detected.caps.map(|c| c.max_height),
        Some(576),
        "the composite entry"
    );
    for (monitor, tv, expected) in [
        (AUTO, AUTO, TvStandard::Ntsc),
        (AUTO, "pal", TvStandard::Pal),
        ("pc_31_120", "pal_60", TvStandard::Pal60),
        (FLAT, "mono_50", TvStandard::Mono50),
    ] {
        let wanted = detected
            .wanted(monitor, tv, &presets())
            .expect("a TV profile");
        assert_eq!(
            wanted,
            Monitor::Profile(expected.profile()),
            "{monitor} {tv}"
        );
        assert_eq!(detected.monitor_setting(&wanted), AUTO, "never a TV id");
        assert_eq!(tv_setting(&wanted), Some(expected.key()));
    }
    let pc = detected.monitor("pc_31_120", &presets()).expect("pc");
    assert_eq!(tv_setting(&pc), None);
}

#[test]
fn a_standard_the_tv_output_does_not_offer_is_an_error() {
    let detected = composite(&[TvStandard::Ntsc, TvStandard::Pal]);
    assert_eq!(
        detected.wanted(AUTO, "secam", &presets()),
        Err(MonitorError::TvStandard("secam".to_owned()))
    );
    assert_eq!(
        detected.wanted(AUTO, "pal_70", &presets()),
        Err(MonitorError::TvStandard("pal_70".to_owned()))
    );
    assert!(detected.wanted(AUTO, "pal", &presets()).is_ok());
}

#[test]
fn the_safe_default_of_a_tv_output_is_ntsc() {
    for setting in [AUTO, "pc_31_120"] {
        let tv = composite(&TvStandard::ALL);
        assert!(tv.trusts(setting), "a TV output is trusted");
        let safe = tv
            .safe(&Presets::default(), setting)
            .expect("no preset is needed");
        assert_eq!(safe.monitor, Monitor::Profile(TvStandard::Ntsc.profile()));
        assert_eq!(safe.settings.style.key(), "auto");
    }
    assert_eq!(
        composite(&[]).safe(&presets(), AUTO),
        Err(MonitorError::NoTvStandard),
        "never a profile the connector refuses"
    );
    assert!(!usable_tv_output(Some(&[])));
    assert!(usable_tv_output(Some(&[TvStandard::Pal])));
    assert!(usable_tv_output(None));
    let pal_only = composite(&[TvStandard::Pal, TvStandard::Secam]);
    let safe = pal_only.safe(&presets(), AUTO).expect("safe");
    assert_eq!(
        safe.monitor,
        Monitor::Profile(TvStandard::Pal.profile()),
        "the first standard offered"
    );
}

#[test]
fn a_record_gives_a_tv_profile_only_on_a_tv_output_that_offers_it() {
    let id = |id: &str| MonitorRef::Profile { id: id.to_owned() };
    let tv = composite(&[TvStandard::Ntsc, TvStandard::Pal]);
    assert_eq!(
        tv.rebuild(&presets(), &id("tv_pal")),
        Some(Monitor::Profile(TvStandard::Pal.profile()))
    );
    assert_eq!(tv.rebuild(&presets(), &id("tv_secam")), None);
    assert_eq!(
        tv.rebuild(&presets(), &id("pc_31_120")),
        None,
        "no CRT preset"
    );
    assert_eq!(
        tv.rebuild(
            &presets(),
            &MonitorRef::Edid {
                id: "edid_x".to_owned()
            }
        ),
        None
    );
    let crt = Detected::default();
    assert_eq!(crt.rebuild(&presets(), &id("tv_ntsc")), None);
    assert!(crt.rebuild(&presets(), &id("pc_31_120")).is_some());
}

#[test]
fn the_tv_setting_names_a_standard_and_auto_is_ntsc() {
    assert_eq!(tv_standard(AUTO), Some(TvStandard::Ntsc));
    for standard in TvStandard::ALL {
        assert_eq!(tv_standard(standard.key()), Some(standard));
    }
    assert_eq!(tv_standard("pal_70"), None);
    for value in neptron_settings::TV_STANDARDS {
        assert!(tv_standard(value).is_some(), "{value}");
    }
}

#[test]
fn a_tv_output_with_no_property_is_no_tv() {
    let detected = Detected::of(&pi3(), "Composite-1", None);
    assert!(!detected.is_tv(), "the backend decides with the property");
    assert_eq!(
        detected.wanted(AUTO, "pal", &presets()),
        detected.monitor(AUTO, &presets())
    );
}

/// The analog EDID profile of `CRT_ANALOG` (30 to 71 kHz, 50 to 160 Hz),
/// as the VGA connector gives it.
fn pc_edid() -> EdidProfile {
    let p = platform(vec![connector("VGA-1", "VGA", Some(CRT_ANALOG))]);
    Detected::of(&p, "VGA-1", None)
        .edid
        .expect("an analog EDID profile")
}

/// `pc_edid` with the line rates `h_min_khz` to `h_max_khz` and its own id.
fn edid_khz(h_min_khz: u64, h_max_khz: u64) -> EdidProfile {
    let mut edid = pc_edid();
    edid.profile.id = format!("edid_npt_{h_min_khz}{h_max_khz}");
    let MonitorKind::Crt { ranges } = &mut edid.profile.kind else {
        panic!("a CRT EDID");
    };
    for range in ranges {
        range.h_min_mhz = h_min_khz * 1_000_000;
        range.h_max_mhz = h_max_khz * 1_000_000;
    }
    edid
}

/// A display on an analog link that gives `edid`.
fn analog(edid: EdidProfile) -> Detected {
    Detected {
        edid: Some(edid),
        ..Detected::default()
    }
}

fn ranges(profile: &MonitorProfile) -> &[CrtRange] {
    match &profile.kind {
        MonitorKind::Crt { ranges } => ranges,
        MonitorKind::FlatPanel { .. } | MonitorKind::Tv { .. } => panic!("no CRT: {profile:?}"),
    }
}

/// Every range of `inner` lies inside one range of `outer`: line rates,
/// field rates and line counts.
fn inside(inner: &MonitorProfile, outer: &MonitorProfile) -> bool {
    ranges(inner).iter().all(|i| {
        ranges(outer).iter().any(|o| {
            o.h_min_mhz <= i.h_min_mhz
                && i.h_max_mhz <= o.h_max_mhz
                && o.v_min_mhz <= i.v_min_mhz
                && i.v_max_mhz <= o.v_max_mhz
                && o.progressive_lines_min <= i.progressive_lines_min
                && i.progressive_lines_max <= o.progressive_lines_max
                && (i.interlaced_lines_max == 0
                    || (o.interlaced_lines_min <= i.interlaced_lines_min
                        && i.interlaced_lines_max <= o.interlaced_lines_max))
        })
    })
}

/// The line rates of the ranges of `profile`, in kHz rounded down.
fn line_rates_khz(profile: &MonitorProfile) -> Vec<(u64, u64)> {
    ranges(profile)
        .iter()
        .map(|r| (r.h_min_mhz / 1_000_000, r.h_max_mhz / 1_000_000))
        .collect()
}

/// The safe default of `setting` on `detected`, and the value of
/// `display.monitor` that a revert to it writes.
fn safe_of(detected: &Detected, setting: &str) -> (Monitor, String) {
    let safe = detected.safe(&shipped_presets(), setting).expect("safe");
    let written = detected.monitor_setting(&safe.monitor);
    (safe.monitor, written)
}

/// A preset inside the EDID gives the ranges of the preset, with the
/// pixel clock limit of the EDID, which the validator then enforces. A
/// revert writes the preset's id.
#[test]
fn a_preset_inside_the_edid_keeps_the_pixel_clock_limit_of_the_edid() {
    let presets = shipped_presets();
    let mut edid = pc_edid();
    edid.pclock_max_hz = 20_000_000;
    let detected = analog(edid.clone());
    for setting in ["pc_31_120", "pc_70_120"] {
        let preset = presets.get(setting).expect("the preset");
        assert!(inside(preset, &edid.profile), "{setting}");
        let (safe, written) = safe_of(&detected, setting);
        let Monitor::Edid(got) = &safe else {
            panic!("{setting}: {safe:?}");
        };
        assert_eq!(
            got.profile.kind, preset.kind,
            "{setting}: the preset's ranges"
        );
        assert_eq!(got.pclock_max_hz, 20_000_000, "{setting}");
        let caps = safe.caps_for(&UNKNOWN_GPU_CAPS);
        assert!(caps.pclock_max_hz <= 20_000_000, "{setting}: {caps:?}");
        assert_eq!(written, setting);
    }
}

/// An EDID that covers only part of the preset gives their common part,
/// range by range, with the timings of the preset and the pixel clock
/// limit of the EDID. A revert to it writes the preset's id.
#[test]
fn a_part_in_common_is_the_safe_default() {
    let presets = shipped_presets();
    // A tri-sync preset, an EDID of 31 to 38 kHz: no mode from 32 to 37 kHz.
    let edid = edid_khz(31, 38);
    let detected = analog(edid.clone());
    let (safe, written) = safe_of(&detected, "d9200");
    let Monitor::Edid(common) = &safe else {
        panic!("{safe:?}");
    };
    assert_eq!(line_rates_khz(&common.profile), [(31, 32), (37, 38)]);
    assert_eq!(common.pclock_max_hz, edid.pclock_max_hz);
    let d9200 = presets.get("d9200").expect("d9200");
    assert!(inside(&common.profile, d9200));
    assert!(inside(&common.profile, &edid.profile));
    assert_eq!(written, "d9200", "never auto, never an id with no preset");
    let entry = MonitorRef::Edid {
        id: common.profile.id.clone(),
    };
    assert_eq!(
        detected.rebuild(&presets, &entry),
        Some(safe.clone()),
        "a kept common part comes back"
    );

    // Presets with a 15 kHz part on the 30 to 71 kHz EDID: the 31 kHz
    // part they share.
    let detected = analog(pc_edid());
    for (setting, rates) in [
        ("arcade_15_31", [(31_400_000, 31_500_000)]),
        ("pstar", [(31_500_000, 31_600_000)]),
    ] {
        let (safe, written) = safe_of(&detected, setting);
        let preset = presets.get(setting).expect("the preset");
        let got: Vec<(u64, u64)> = ranges(safe.profile())
            .iter()
            .map(|r| (r.h_min_mhz, r.h_max_mhz))
            .collect();
        assert_eq!(got, rates, "{setting}");
        assert!(inside(safe.profile(), preset), "{setting}");
        assert!(inside(safe.profile(), &pc_edid().profile), "{setting}");
        assert_eq!(written, setting);
    }

    // A 15 kHz preset on an EDID of 15 to 16 kHz, which goes under the
    // lowest line rate of the preset: the common part, not the EDID.
    let edid = edid_khz(15, 16);
    let detected = analog(edid.clone());
    let (safe, written) = safe_of(&detected, "arcade_15");
    let arcade = presets.get("arcade_15").expect("arcade_15");
    assert!(!inside(&edid.profile, arcade));
    let got: Vec<(u64, u64)> = ranges(safe.profile())
        .iter()
        .map(|r| (r.h_min_mhz, r.h_max_mhz))
        .collect();
    assert_eq!(got, [(15_625_000, 16_000_000)]);
    assert!(inside(safe.profile(), arcade));
    assert!(inside(safe.profile(), &edid.profile));
    assert_eq!(written, "arcade_15");
}

/// With no part in common, a panel EDID or no EDID: the safe start when
/// it lies inside the preset, else the 15 kHz ranges of the preset, else
/// the safe start.
#[test]
fn with_nothing_in_common_the_safe_default_is_15_khz() {
    let presets = shipped_presets();
    let panel = platform(vec![connector("HDMI-A-1", "HDMI-A", Some(PANEL_1080P))]);
    let displays = [
        ("PC EDID", analog(pc_edid())),
        ("no EDID", Detected::default()),
        ("panel EDID", Detected::of(&panel, "HDMI-A-1", None)),
    ];
    for (what, detected) in &displays {
        let (safe, written) = safe_of(detected, "arcade_15");
        assert_eq!(safe.profile().id, SAFE_START_PROFILE, "arcade_15, {what}");
        assert_eq!(written, SAFE_START_PROFILE);
    }
    // `pstar` does not hold the safe start: its own ranges under 19 kHz.
    for (what, detected) in &displays[1..] {
        let (safe, written) = safe_of(detected, "pstar");
        assert_eq!(
            line_rates_khz(safe.profile()),
            [(15, 15), (16, 16)],
            "pstar, {what}"
        );
        assert!(inside(safe.profile(), presets.get("pstar").expect("pstar")));
        assert_eq!(written, "pstar", "{what}");
        let entry = MonitorRef::Profile {
            id: safe.profile().id.clone(),
        };
        assert_eq!(detected.rebuild(&presets, &entry), Some(safe), "{what}");
    }
}

/// For every shipped preset on every kind of display, the safe default
/// lies inside the preset, or it is no signal for a preset with no 15 kHz
/// range. A revert to it never writes `auto`.
#[test]
fn every_shipped_preset_bounds_its_safe_default() {
    let presets = shipped_presets();
    let start = presets.get(SAFE_START_PROFILE).expect("the safe start");
    let panel = platform(vec![connector("HDMI-A-1", "HDMI-A", Some(PANEL_1080P))]);
    let arcade = presets.get("arcade_15").expect("arcade_15");
    let mut inner = edid_with(arcade.kind.clone(), "edid_npt_0015");
    inner.pclock_max_hz = 15_000_000;
    let mut field = pc_edid();
    field.profile.id = "edid_npt_0060".to_owned();
    for_ranges(&mut field, |r| {
        r.v_min_mhz = 55_000;
        r.v_max_mhz = 60_000;
    });
    let mut lines = pc_edid();
    lines.profile.id = "edid_npt_0300".to_owned();
    for_ranges(&mut lines, |r| {
        r.progressive_lines_min = 250;
        r.progressive_lines_max = 300;
    });
    let displays = [
        analog(pc_edid()),
        analog(edid_khz(15, 16)),
        analog(edid_khz(31, 38)),
        analog(edid_khz(15, 40)),
        analog(inner),
        analog(field),
        analog(lines),
        Detected::default(),
        Detected::of(&panel, "HDMI-A-1", None),
    ];
    for preset in presets.profiles() {
        let has_15_khz = ranges(preset).iter().any(|r| r.h_max_mhz < 19_000_000);
        for detected in &displays {
            let (safe, written) = safe_of(detected, &preset.id);
            let what = format!(
                "{} on {:?}",
                preset.id,
                detected.edid.as_ref().map(|e| &e.profile.id)
            );
            if safe.gives_no_signal() {
                assert!(!has_15_khz, "{what}");
                assert_eq!(safe.profile().id, format!("{}@no_signal", preset.id));
                assert_eq!(written, preset.id, "{what}");
            } else {
                assert!(
                    safe.profile() != start || inside(start, preset),
                    "{what}: never 15 kHz outside the preset"
                );
                assert!(inside(safe.profile(), preset), "{what}: {safe:?}");
            }
            if let Monitor::Edid(got) = &safe {
                let edid = detected.edid.as_ref().expect("an EDID");
                assert!(inside(&got.profile, &edid.profile), "{what}: {safe:?}");
                assert!(got.pclock_max_hz <= edid.pclock_max_hz, "{what}");
            }
            assert_ne!(written, AUTO, "{what}");
        }
    }
}

/// `edid` profile with `kind` and `id`, and the pixel clock limit of
/// `pc_edid`.
fn edid_with(kind: MonitorKind, id: &str) -> EdidProfile {
    let mut edid = pc_edid();
    edid.profile = MonitorProfile {
        id: id.to_owned(),
        kind,
    };
    edid
}

/// Changes every range of `edid` with `change`.
fn for_ranges(edid: &mut EdidProfile, change: impl Fn(&mut CrtRange)) {
    let MonitorKind::Crt { ranges } = &mut edid.profile.kind else {
        panic!("a CRT EDID");
    };
    ranges.iter_mut().for_each(change);
}

/// A record entry of a safe default made from a preset and an EDID is
/// made again only from the EDID detected now, and never wider: another
/// EDID drops it, and the same EDID id with other ranges gives a profile
/// inside the preset and inside the new EDID.
#[test]
fn a_record_entry_of_a_cut_is_dropped_or_narrowed_after_a_change_of_edid() {
    let presets = shipped_presets();
    let d9200 = presets.get("d9200").expect("d9200");
    let first = analog(edid_khz(31, 38));
    let (safe, _) = safe_of(&first, "d9200");
    let entry = MonitorRef::Edid {
        id: safe.profile().id.clone(),
    };
    assert_eq!(first.rebuild(&presets, &entry), Some(safe));

    let other = analog(pc_edid());
    assert_eq!(
        other.rebuild(&presets, &entry),
        None,
        "another EDID drops it"
    );
    assert_eq!(
        Detected::default().rebuild(&presets, &entry),
        None,
        "no EDID drops it"
    );

    let mut narrower = edid_khz(31, 38);
    for_ranges(&mut narrower, |r| r.h_max_mhz = 32_000_000);
    let same_id = analog(narrower.clone());
    let rebuilt = same_id.rebuild(&presets, &entry).expect("the same id");
    assert!(inside(rebuilt.profile(), d9200));
    assert!(inside(rebuilt.profile(), &narrower.profile));
}

#[test]
fn a_60_hz_game_on_pal_gets_the_pal_60_profile_when_the_output_offers_it() {
    let pal = Monitor::Profile(TvStandard::Pal.profile());
    let pal_60 = Monitor::Profile(TvStandard::Pal60.profile());
    let every = composite(&TvStandard::ALL);
    assert_eq!(
        every.game_monitor(pal.clone(), SixtyHzGames::Sixty, 60_099),
        pal_60
    );
    assert_eq!(
        every.game_monitor(pal.clone(), SixtyHzGames::Sixty, 50_007),
        pal,
        "a 50 Hz game keeps PAL"
    );
    assert_eq!(
        every.game_monitor(pal.clone(), SixtyHzGames::Fifty, 60_099),
        pal,
        "the answer 50 Hz keeps PAL"
    );
    let ntsc = Monitor::Profile(TvStandard::Ntsc.profile());
    assert_eq!(
        every.game_monitor(ntsc.clone(), SixtyHzGames::Sixty, 50_007),
        ntsc,
        "a 50 Hz game on NTSC keeps NTSC"
    );
    let only_625 = composite(&[TvStandard::Pal, TvStandard::Secam]);
    assert_eq!(
        only_625.game_monitor(pal.clone(), SixtyHzGames::Sixty, 60_099),
        pal,
        "an output that offers no 525-line PAL keeps PAL"
    );
    let crt = presets().get("generic_15").cloned().map(Monitor::Profile);
    if let Some(crt) = crt {
        assert_eq!(
            Detected::default().game_monitor(crt.clone(), SixtyHzGames::Sixty, 60_099),
            crt
        );
    }
}

/// With no safe default to make (here no EDID and no 15 kHz safe start),
/// the safe default is no signal, never one of the display before.
#[test]
fn with_no_safe_default_to_make_the_safe_default_is_no_signal() {
    let none = Presets::from_profiles(Vec::new());
    let detected = Detected::default();
    assert!(detected.safe(&none, AUTO).is_err());
    let (safe, error) = detected.safe_or_no_signal(&none, AUTO);
    assert!(safe.monitor.gives_no_signal(), "{safe:?}");
    assert_eq!(safe.monitor.profile().id, NO_SIGNAL_ID);
    assert!(
        matches!(error, Some(MonitorError::NoSafeProfile)),
        "{error:?}"
    );

    let (safe, error) = detected.safe_or_no_signal(&presets(), AUTO);
    assert_eq!(safe.monitor.profile().id, SAFE_START_PROFILE);
    assert_eq!(error, None);
}

/// The presets with no range under 19 kHz.
fn fixed_presets() -> Vec<MonitorProfile> {
    shipped_presets()
        .profiles()
        .iter()
        .filter(|p| ranges(p).iter().all(|r| r.h_max_mhz >= 19_000_000))
        .cloned()
        .collect()
}

/// A named preset with no range under 19 kHz and no usable EDID (no EDID,
/// a panel EDID, an analog EDID with nothing in common) gives no signal,
/// never 15 kHz. A revert to it keeps the preset named.
#[test]
fn a_fixed_preset_with_no_usable_edid_gives_no_signal() {
    let fixed = fixed_presets();
    let ids: Vec<&str> = fixed.iter().map(|p| p.id.as_str()).collect();
    for id in ["pc_31_120", "pc_70_120", "arcade_25", "arcade_31"] {
        assert!(ids.contains(&id), "{id} in {ids:?}");
    }
    let panel = platform(vec![connector("HDMI-A-1", "HDMI-A", Some(PANEL_1080P))]);
    let displays = [
        ("no EDID", Detected::default()),
        ("panel EDID", Detected::of(&panel, "HDMI-A-1", None)),
        ("15 kHz EDID", analog(edid_khz(15, 16))),
    ];
    for preset in &fixed {
        for (what, detected) in &displays {
            let (safe, written) = safe_of(detected, &preset.id);
            assert!(safe.gives_no_signal(), "{} on {what}: {safe:?}", preset.id);
            assert_eq!(safe.profile().id, format!("{}@no_signal", preset.id));
            assert_eq!(written, preset.id, "{what}");
        }
    }
    // `arcade_25` has nothing in common with a PC EDID of 30 to 71 kHz.
    let (safe, _) = safe_of(&analog(pc_edid()), "arcade_25");
    assert!(safe.gives_no_signal(), "{safe:?}");
    // A preset with a range under 19 kHz keeps that range.
    let (safe, _) = safe_of(&Detected::default(), "arcade_15_31");
    assert_eq!(safe.profile().id, SAFE_START_PROFILE);
}

/// An analog EDID inside the preset, or one that holds it, always gives a
/// picture: the owner's 31 kHz monitor has an EDID, so no signal must
/// never start there.
#[test]
fn an_edid_inside_the_preset_never_gives_no_signal() {
    for preset in fixed_presets() {
        let own = edid_with(preset.kind.clone(), "edid_npt_0031");
        for (what, edid) in [("inside", own), ("around", edid_khz(15, 200))] {
            let (safe, written) = safe_of(&analog(edid), &preset.id);
            assert!(!safe.gives_no_signal(), "{} {what}: {safe:?}", preset.id);
            assert!(!ranges(safe.profile()).is_empty(), "{} {what}", preset.id);
            assert_eq!(written, preset.id);
        }
    }
    for id in ["pc_31_120", "pc_70_120"] {
        let (safe, _) = safe_of(&analog(pc_edid()), id);
        assert!(!safe.gives_no_signal(), "{id} on the PC EDID");
    }
}

/// A named CRT preset uses only a last known good inside its ranges: the
/// preset itself, or a safe default made from it. A 15 kHz monitor kept
/// before is no fallback of a 31 kHz preset. `auto`, a preset with a range
/// under 19 kHz that holds it, and a TV output keep it.
#[test]
fn a_named_preset_uses_no_last_known_good_outside_its_ranges() {
    let presets = shipped_presets();
    let monitor = |id: &str| Monitor::Profile(presets.get(id).expect(id).clone());
    let none = Detected::default();
    let usable = |detected: &Detected, setting: &str, kept: Monitor| {
        detected.usable_last_known_good(&presets, setting, Some(kept))
    };
    assert_eq!(usable(&none, "pc_31_120", monitor("generic_15")), None);
    assert_eq!(usable(&none, "arcade_31", monitor("generic_15")), None);
    assert_eq!(usable(&none, "arcade_31", monitor("pc_31_120")), None);
    let preset = monitor("pc_31_120");
    assert_eq!(usable(&none, "pc_31_120", preset.clone()), Some(preset));
    let (bounded, _) = safe_of(&analog(pc_edid()), "pc_31_120");
    assert_eq!(
        usable(&analog(pc_edid()), "pc_31_120", bounded.clone()),
        Some(bounded),
        "a safe default made from the preset"
    );
    assert_eq!(
        usable(&none, AUTO, monitor("generic_15")),
        Some(monitor("generic_15"))
    );
    assert_eq!(
        usable(&none, "arcade_15_31", monitor("generic_15")),
        Some(monitor("generic_15"))
    );
    let no_signal = Monitor::no_signal("pc_31_120@no_signal".to_owned());
    assert_eq!(usable(&none, "pc_31_120", no_signal), None);
    let tv = none.clone().with_tv(Some(vec![TvStandard::Ntsc]));
    let ntsc = Monitor::Profile(TvStandard::Ntsc.profile());
    assert_eq!(usable(&tv, "pc_31_120", ntsc.clone()), Some(ntsc));
    assert_eq!(
        none.usable_last_known_good(&presets, "pc_31_120", None),
        None
    );
}

/// A connector of the DPI of a Pi never gets the caps of a PC: a `VGA-1`
/// of a `vc4-drm` card (the bridge of `vc4-kms-vga666`) with no entry, and
/// a `DPI` or `VGA` connector whose card has no known driver, get the
/// no-mode caps, and the backend and the policy get them too.
#[test]
fn a_pi_dpi_output_with_no_entry_or_no_driver_gets_no_mode() {
    let none = neptron_platform::UNMATCHED_VC4_DPI_CAPS;
    let mut vga = pi3();
    vga.connectors.push(Connector {
        card: "card1".to_owned(),
        ..connector("VGA-1", "VGA", None)
    });
    let detected = Detected::of(&vga, "VGA-1", None);
    assert_eq!(detected.caps, Some(none));
    assert_eq!(detected.backend_caps("15khz").pclock_max_hz, 0);
    assert_eq!(detected.policy_caps(&none).pclock_max_hz, 0);

    for (name, kind) in [("DPI-1", "DPI"), ("VGA-1", "VGA")] {
        let blind = Platform {
            gpus: Vec::new(),
            connectors: vec![connector(name, kind, None)],
        };
        assert_eq!(Detected::of(&blind, name, None).caps, Some(none), "{name}");
    }
    let hdmi = Platform {
        gpus: Vec::new(),
        connectors: vec![connector("HDMI-A-1", "HDMI-A", None)],
    };
    assert_eq!(
        Detected::of(&hdmi, "HDMI-A-1", None).caps,
        Some(neptron_platform::UNKNOWN_GPU_CAPS)
    );
}

/// The clock grid of the table reaches the policy when the caps of the
/// open display carry none.
#[test]
fn the_policy_caps_keep_the_grid_of_the_table() {
    let grid = neptron_types::PclockGrid::from_khz(&[9_600, 19_200]).expect("a grid");
    let table = GpuCaps {
        pclock_grid: Some(grid),
        ..neptron_platform::UNKNOWN_GPU_CAPS
    };
    let detected = Detected {
        caps: Some(table),
        ..Detected::default()
    };
    let opened = neptron_platform::UNKNOWN_GPU_CAPS;
    assert_eq!(detected.policy_caps(&opened).pclock_grid, Some(grid));
}

#[test]
fn a_dpi_place_names_the_board_and_the_answer_in_place_of_the_edid() {
    let dpi = platform(vec![connector("DPI-1", "DPI", None)]);
    let bare = Detected::of(&dpi, "DPI-1", None);
    assert_eq!(bare.identity(), NO_EDID_IDENTITY);
    let placed = bare.with_place(Some("dpi-vga666-31khz".to_owned()));
    assert_eq!(placed.identity(), "dpi-vga666-31khz");
    assert_eq!(placed.with_place(None).identity(), NO_EDID_IDENTITY);
}
