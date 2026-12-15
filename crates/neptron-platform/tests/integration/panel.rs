//! The class of a display, the modes its EDID lists, and the flat-panel
//! profile, on blobs built from the specification.

use neptron_platform::{
    DisplayClass, EdidError, Gpu, Matrix, ProfileError, UNKNOWN_GPU_CAPS, display_class,
    listed_modes, panel_profile_from_edid, panel_profile_on_wire, profile_for_display,
};
use neptron_types::{GpuCaps, Modeline, MonitorKind, OutputKind};

use crate::blobs::{self, fix_checksum};

/// `(width, height, field rate in mHz)` of each listed mode.
fn sizes(modes: &[Modeline]) -> Vec<(u16, u16, u64)> {
    modes
        .iter()
        .map(|m| (m.hactive, m.vactive, m.field_rate_mhz()))
        .collect()
}

fn broken() -> Vec<u8> {
    let mut b = blobs::panel_1080p();
    b[0x40] ^= 0x01;
    b
}

/// What the row is, the connector type, the subconnector, the EDID and
/// the class.
type Row<'a> = (&'a str, &'a str, Option<&'a str>, &'a [u8], DisplayClass);

fn edid_class(kind: &str, sub: Option<&str>, edid: &[u8]) -> Result<DisplayClass, EdidError> {
    display_class(kind, sub, edid)
}

#[test]
fn the_class_of_each_display() {
    use DisplayClass::{Crt, FlatPanel};
    let crt = blobs::pc_crt_30_71();
    let fhd = blobs::panel_1080p();
    let uhd = blobs::panel_2160p();
    let tv = blobs::tv_720p();
    let rows: [Row<'_>; 14] = [
        ("1080p HDMI panel", "HDMI-A", None, &fhd, FlatPanel),
        (
            "4K DisplayPort panel",
            "DP",
            Some("Native"),
            &uhd,
            FlatPanel,
        ),
        (
            "720p TV, CTA modes, no range limits",
            "HDMI-A",
            None,
            &tv,
            FlatPanel,
        ),
        ("laptop panel", "eDP", None, &fhd, FlatPanel),
        ("DVI-D panel", "DVI-D", None, &fhd, FlatPanel),
        ("analog VGA CRT", "VGA", None, &crt, Crt),
        (
            "DP-to-VGA bridge, the CRT's EDID",
            "DP",
            Some("VGA"),
            &crt,
            Crt,
        ),
        (
            "DP with an analog EDID, no subconnector",
            "DP",
            None,
            &crt,
            Crt,
        ),
        (
            "HDMI-to-VGA adapter, the CRT's EDID",
            "HDMI-A",
            None,
            &crt,
            Crt,
        ),
        (
            "DP-to-VGA adapter with its own digital EDID",
            "DP",
            Some("VGA"),
            &fhd,
            Crt,
        ),
        ("VGA connector with a digital EDID", "VGA", None, &fhd, Crt),
        (
            "DVI-I with a panel: the EDID decides",
            "DVI-I",
            None,
            &fhd,
            FlatPanel,
        ),
        (
            "DVI-I with a CRT: the EDID decides",
            "DVI-I",
            None,
            &crt,
            Crt,
        ),
        (
            "DVI-I on its analog pins",
            "DVI-I",
            Some("DVI-A"),
            &fhd,
            Crt,
        ),
    ];
    for (what, kind, sub, edid, class) in rows {
        assert_eq!(edid_class(kind, sub, edid), Ok(class), "{what}");
        let output = match class {
            Crt => OutputKind::Analog,
            FlatPanel => OutputKind::Digital,
        };
        assert_eq!(class.output_kind(), output, "{what}");
    }
    assert!(
        matches!(
            edid_class("HDMI-A", None, &broken()),
            Err(EdidError::Checksum { block: 0, .. })
        ),
        "a broken EDID gives no class"
    );
    assert!(edid_class("HDMI-A", None, &[]).is_err(), "no EDID");
}

#[test]
fn the_profile_of_each_display() {
    let fhd = profile_for_display("HDMI-A", None, &blobs::panel_1080p()).unwrap();
    assert_eq!(fhd.profile.id, "panel_npt_1080");
    assert_eq!(fhd.name.as_deref(), Some("NPT FHD 24"));
    assert_eq!(fhd.formula, None);
    let crt = profile_for_display("DP", Some("VGA"), &blobs::pc_crt_30_71()).unwrap();
    assert_eq!(crt.profile.id, "edid_npt_0071");
    assert!(matches!(crt.profile.kind, MonitorKind::Crt { .. }));
    // A DAC with its own digital EDID: the CRT path refuses the EDID, so
    // the caller uses its safe start.
    assert_eq!(
        profile_for_display("DP", Some("VGA"), &blobs::panel_1080p()),
        Err(ProfileError::NotAnalog {
            id: "edid_npt_1080".to_owned()
        })
    );
    assert!(matches!(
        profile_for_display("HDMI-A", None, &broken()),
        Err(ProfileError::Edid(_))
    ));
}

#[test]
fn a_1080p_panel_lists_its_native_mode_first_and_its_50_hz_modes() {
    let listed = listed_modes(&blobs::panel_1080p()).unwrap();
    assert!(!listed.analog);
    assert_eq!(listed.name.as_deref(), Some("NPT FHD 24"));
    assert_eq!(
        sizes(&listed.modes),
        [
            (1920, 1080, 60_000),
            (1920, 1080, 50_000),
            (1280, 720, 60_000),
            (1280, 720, 50_000),
            (720, 576, 50_000),
        ]
    );
    // The detailed timing is the CTA-861 timing of code 16, field for
    // field, so the code and the standard timing add nothing.
    assert_eq!(
        listed.modes[0],
        Modeline {
            pclock_hz: 148_500_000,
            hactive: 1920,
            hsync_start: 2008,
            hsync_end: 2052,
            htotal: 2200,
            vactive: 1080,
            vsync_start: 1084,
            vsync_end: 1089,
            vtotal: 1125,
            interlace: false,
            doublescan: false,
            hsync_positive: true,
            vsync_positive: true,
        }
    );
}

#[test]
fn a_4k_panel_and_a_720p_tv() {
    let uhd = listed_modes(&blobs::panel_2160p()).unwrap();
    assert_eq!(
        sizes(&uhd.modes),
        [
            (3840, 2160, 60_000),
            (3840, 2160, 50_000),
            (3840, 2160, 30_000),
            (1920, 1080, 60_000),
            (1920, 1080, 50_000),
            // The standard timing 1280x720 at 60 Hz.
            (1280, 720, 60_000),
        ]
    );
    let tv = listed_modes(&blobs::tv_720p()).unwrap();
    // 1080i, as a detailed timing and as code 5, is left out.
    assert_eq!(
        sizes(&tv.modes),
        [(1280, 720, 60_000), (1280, 720, 50_000), (720, 576, 50_000)]
    );
}

#[test]
fn established_and_standard_timings_of_a_dmt_monitor() {
    // The CRT blob lists 640x480, 800x600 and 1024x768 at 60 Hz as
    // established timings, after its 1024x768 at 75 Hz detailed timing.
    let listed = listed_modes(&blobs::pc_crt_30_71()).unwrap();
    assert!(listed.analog);
    assert_eq!(
        sizes(&listed.modes),
        [
            (1024, 768, 75_029),
            (640, 480, 59_940),
            (800, 600, 60_317),
            (1024, 768, 60_004),
        ]
    );
}

#[test]
fn a_panel_with_no_progressive_mode_has_no_profile() {
    let mut b = blobs::digital_base(0x0001, blobs::dtd_1080i60(), "NPT I", false);
    b[0x26..0x36].fill(0x01);
    fix_checksum(&mut b, 0);
    assert_eq!(
        panel_profile_from_edid(&b),
        Err(ProfileError::NoListedModes {
            id: "panel_npt_0001".to_owned()
        })
    );
}

#[test]
fn a_mode_above_the_limits_leaves_the_largest_mode_that_fits_first() {
    let uhd = panel_profile_from_edid(&blobs::panel_2160p()).unwrap();
    assert_eq!(uhd.pclock_max_hz, 594_000_000);
    let fit = uhd.fit_panel(&UNKNOWN_GPU_CAPS, 3840, 2160).unwrap();
    let native = uhd.panel_mode().copied();
    assert_eq!(fit.native_left_out, native);
    let MonitorKind::FlatPanel { modes } = &fit.profile.profile.kind else {
        panic!("a panel");
    };
    assert_eq!(
        sizes(modes),
        [
            (1920, 1080, 60_000),
            (1920, 1080, 50_000),
            (1280, 720, 60_000)
        ]
    );
    assert_eq!(fit.profile.pclock_max_hz, 148_500_000);

    let wide = GpuCaps {
        pclock_max_hz: 600_000_000,
        max_width: 4096,
        max_height: 4096,
        ..UNKNOWN_GPU_CAPS
    };
    let all = uhd.fit_panel(&wide, 3840, 2160).unwrap();
    assert_eq!(all.native_left_out, None);
    assert_eq!(all.profile, uhd);
    let buffer = uhd.fit_panel(&wide, 2560, 1440).unwrap();
    assert_eq!(buffer.native_left_out, native);
    let narrow = GpuCaps {
        max_width: 1024,
        ..UNKNOWN_GPU_CAPS
    };
    assert!(uhd.fit_panel(&narrow, 3840, 2160).is_none(), "no mode fits");
}

/// A 4K TV whose preferred mode is 3840x2160 at 30 Hz, on the HDMI of a
/// Raspberry Pi 4 or 5: the Pi sends at most 1920x1080 to a panel (OP-134,
/// Q7), so 1080p60 comes first and the policy takes it as the preferred
/// size. A 60 Hz game never runs on a 30 Hz mode there.
#[test]
fn a_4k30_preferred_mode_gives_1080p60_on_the_hdmi_of_a_pi() {
    let preferred = blobs::dtd(
        297_000,
        [3840, 176, 88, 4400],
        [2160, 8, 10, 2250],
        true,
        true,
    );
    let tv = panel_profile_from_edid(&blobs::with_cta(
        blobs::digital_base(0x4030, preferred, "NPT UHD 30", true),
        &[95, 31, 16, 4],
        &[],
    ))
    .unwrap();
    let MonitorKind::FlatPanel { modes } = &tv.profile.kind else {
        panic!("a panel");
    };
    assert_eq!(modes[0].field_rate_mhz(), 30_000, "the preferred mode");
    let matrix = Matrix::builtin().unwrap();
    for compatible in ["brcm,bcm2711-vc5", "brcm,bcm2712-vc6"] {
        let gpu = Gpu {
            card: "card1".into(),
            driver: Some("vc4-drm".into()),
            pci_id: None,
            of_compatible: vec![compatible.into()],
        };
        let caps = matrix.caps_for_output(&gpu, "HDMI-A", OutputKind::Digital);
        let fit = tv.fit_panel(&caps, 3840, 2160).unwrap();
        assert_eq!(
            fit.native_left_out,
            tv.panel_mode().copied(),
            "{compatible}"
        );
        assert_eq!(
            fit.profile
                .panel_mode()
                .map(|m| (m.hactive, m.vactive, m.field_rate_mhz())),
            Some((1920, 1080, 60_000)),
            "{compatible}"
        );
    }
}

/// A TV whose preferred mode is slower than every game rate (2160p30,
/// 2160p25) and that does not fit: of the modes of the largest size that
/// fits, the one nearest a whole multiple of the preferred rate comes
/// first. A TV of 30 Hz gets 1080p60 and one of 25 Hz gets 1080p50, in
/// whatever order the EDID lists them.
#[test]
fn a_slow_preferred_mode_falls_to_the_game_rate_of_its_multiple() {
    let narrow = GpuCaps {
        pclock_max_hz: 165_000_000,
        ..UNKNOWN_GPU_CAPS
    };
    for (htotal, rate_mhz, want_mhz) in [(4400, 30_000, 60_000), (5280, 25_000, 50_000)] {
        let preferred = blobs::dtd(
            297_000,
            [3840, htotal - 3840 - 88 - 296, 88, htotal],
            [2160, 8, 10, 2250],
            true,
            true,
        );
        for vics in [[31, 16, 4], [16, 31, 4]] {
            let tv = panel_profile_from_edid(&blobs::with_cta(
                blobs::digital_base(0x4030, preferred, "NPT UHD SLOW", true),
                &vics,
                &[],
            ))
            .unwrap();
            assert_eq!(tv.panel_mode().map(|m| m.field_rate_mhz()), Some(rate_mhz));
            let fit = tv.fit_panel(&narrow, 3840, 2160).unwrap();
            assert_eq!(
                fit.profile
                    .panel_mode()
                    .map(|m| (m.hactive, m.vactive, m.field_rate_mhz())),
                Some((1920, 1080, want_mhz)),
                "{rate_mhz} mHz, VICs {vics:?}"
            );
        }
    }
}

#[test]
fn a_1080p_panel_fits_the_unknown_gpu() {
    let fhd = panel_profile_from_edid(&blobs::panel_1080p()).unwrap();
    let fit = fhd.fit_panel(&UNKNOWN_GPU_CAPS, 3840, 2160).unwrap();
    assert_eq!(fit.native_left_out, None);
    assert_eq!(fit.profile, fhd);
}

#[test]
fn every_listed_mode_has_a_whole_khz_clock() {
    // A detailed timing counts its clock in 10 kHz and the timing tables
    // in kHz, so every listed mode is whole kHz, as the backends ask.
    for edid in [
        blobs::panel_1080p(),
        blobs::panel_2160p(),
        blobs::tv_720p(),
        blobs::pc_crt_30_71(),
    ] {
        for mode in listed_modes(&edid).unwrap().modes {
            assert!(mode.pclock_is_whole_khz(), "{mode:?}");
        }
    }
}

#[test]
fn a_fallback_mode_keeps_a_game_rate_before_a_larger_size() {
    // HD 530 on DisplayPort: 533.25 MHz. The CTA-861 2160p60 and 2160p50
    // modes (594 MHz) are out; 2160p30 fits, but it would halve the speed
    // of a 60 Hz game, so 1080p60 comes first.
    let dp = GpuCaps {
        pclock_max_hz: 533_250_000,
        max_width: 4096,
        max_height: 2160,
        ..UNKNOWN_GPU_CAPS
    };
    let uhd = panel_profile_from_edid(&blobs::panel_2160p()).unwrap();
    let fit = uhd.fit_panel(&dp, 3840, 2160).unwrap();
    let MonitorKind::FlatPanel { modes } = &fit.profile.profile.kind else {
        panic!("a panel");
    };
    assert_eq!(sizes(modes)[0], (1920, 1080, 60_000));
    assert!(sizes(modes).contains(&(3840, 2160, 30_000)));
}

/// EDID blobs of `apps/neptron/tests/fixtures/edid`. `neptron-kms` reads
/// the same files in its test of this table.
const FIXTURE_PANEL: &[u8] =
    include_bytes!("../../../../apps/neptron/tests/fixtures/edid/panel_1080p.bin");
const FIXTURE_CRT: &[u8] =
    include_bytes!("../../../../apps/neptron/tests/fixtures/edid/crt_analog.bin");

/// The DVI-I rows of the class rule: the same rows as the test
/// `dvi_i_takes_the_class_of_a_valid_edid_and_else_is_analog` of
/// `neptron-kms`. No class (no EDID, or one that fails the checks) is
/// analog, as the app takes it.
/// What a DVI-I row is, its subconnector, its EDID and the output kind.
type DviRow<'a> = (&'a str, Option<&'a str>, Option<&'a [u8]>, OutputKind);

#[test]
fn dvi_i_follows_the_kms_rule() {
    let mut checksum = FIXTURE_PANEL.to_vec();
    checksum[0x40] ^= 0x01;
    let mut header = FIXTURE_PANEL.to_vec();
    header[1] = 0;
    header[127] = header[127].wrapping_add(0xff);
    let rows: [DviRow<'_>; 7] = [
        ("a panel", None, Some(FIXTURE_PANEL), OutputKind::Digital),
        ("a CRT", None, Some(FIXTURE_CRT), OutputKind::Analog),
        (
            "a panel on the analog pins",
            Some("DVI-A"),
            Some(FIXTURE_PANEL),
            OutputKind::Analog,
        ),
        (
            "a panel on the digital pins",
            Some("DVI-D"),
            Some(FIXTURE_PANEL),
            OutputKind::Digital,
        ),
        ("a bad checksum", None, Some(&checksum), OutputKind::Analog),
        ("a bad header", None, Some(&header), OutputKind::Analog),
        ("no EDID", None, None, OutputKind::Analog),
    ];
    for (what, sub, edid, kind) in rows {
        let class = edid.and_then(|e| display_class("DVI-I", sub, e).ok());
        let found = class.map_or(OutputKind::Analog, DisplayClass::output_kind);
        assert_eq!(found, kind, "{what}");
    }
}

#[test]
fn an_analog_panel_list_drops_every_mode_under_30_khz() {
    let mut b = blobs::pc_crt_30_71();
    b[blobs::at::DESCRIPTOR_4..blobs::at::DESCRIPTOR_4 + 18].copy_from_slice(&blobs::dtd(
        13_500,
        [720, 19, 62, 858],
        [240, 4, 3, 262],
        false,
        false,
    ));
    blobs::fix_checksum(&mut b, 0);
    let listed = neptron_platform::listed_modes(&b).expect("listed");
    assert!(listed.modes.iter().any(|m| m.line_rate_mhz() < 30_000_000));
    let panel = panel_profile_from_edid(&b).expect("a panel");
    let MonitorKind::FlatPanel { modes } = panel.profile.kind else {
        panic!("not a panel");
    };
    assert!(!modes.is_empty());
    assert!(
        modes.iter().all(|m| m.line_rate_mhz() >= 30_000_000),
        "{modes:?}"
    );
}

/// A digital EDID of a 240p display: 720x240 preferred and 1440x240 as a
/// second detailed timing, both near 15.7 kHz. With `standard` false it
/// lists no other mode.
fn digital_240p(standard: bool) -> Vec<u8> {
    let dtd_720 = blobs::dtd(13_500, [720, 19, 62, 858], [240, 4, 3, 262], false, false);
    let dtd_1440 = blobs::dtd(
        27_000,
        [1440, 38, 124, 1716],
        [240, 4, 3, 262],
        false,
        false,
    );
    let mut b = blobs::digital_base(0x0240, dtd_720, "NPT 240P", false);
    let d4 = blobs::at::DESCRIPTOR_4;
    b[d4..d4 + 18].copy_from_slice(&dtd_1440);
    if !standard {
        b[0x26..0x36].fill(0x01);
    }
    blobs::fix_checksum(&mut b, 0);
    b
}

#[test]
fn an_analog_wire_drops_the_15_khz_modes_of_a_digital_edid() {
    let b = digital_240p(true);
    let listed = neptron_platform::listed_modes(&b).expect("listed");
    assert!(!listed.analog, "the EDID says digital");
    let low = |m: &Modeline| m.line_rate_mhz() < 30_000_000;
    let digital = panel_profile_on_wire(&b, false).expect("a panel");
    let MonitorKind::FlatPanel { modes } = digital.profile.kind else {
        panic!("not a panel");
    };
    assert_eq!(
        modes
            .iter()
            .filter(|m| low(m))
            .map(|m| m.hactive)
            .collect::<Vec<_>>(),
        [720, 1440],
        "a digital wire keeps them: {modes:?}"
    );
    let analog = panel_profile_on_wire(&b, true).expect("a panel");
    let MonitorKind::FlatPanel { modes } = analog.profile.kind else {
        panic!("not a panel");
    };
    assert!(!modes.is_empty());
    assert!(!modes.iter().any(low), "{modes:?}");

    let only_15 = digital_240p(false);
    assert!(panel_profile_on_wire(&only_15, false).is_ok());
    assert!(
        matches!(
            panel_profile_on_wire(&only_15, true),
            Err(ProfileError::NoListedModes { .. })
        ),
        "no mode stays, so no panel profile"
    );
}
