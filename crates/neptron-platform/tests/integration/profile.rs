//! The CRT profile built from an EDID.

use neptron_platform::{
    EDID_LINE_RATE_MIN_KHZ, EdidError, PCLOCK_NOT_GIVEN_HZ, ProfileError, TimingFormula,
    profile_from_edid,
};
use neptron_types::{CrtRange, GpuCaps, MonitorKind};

use crate::blobs::{self, at, fix_checksum, with};

#[test]
fn pc_crt_30_to_71_khz_profile() {
    let built = profile_from_edid(&blobs::pc_crt_30_71()).unwrap();
    assert_eq!(built.profile.id, "edid_npt_0071");
    assert_eq!(built.pclock_max_hz, 100_000_000);
    assert_eq!(built.formula, Some(TimingFormula::DefaultGtf));
    assert_eq!(built.name.as_deref(), Some("TEST CRT 17"));
    let MonitorKind::Crt { ranges } = built.profile.kind else {
        panic!("not a CRT profile");
    };
    // The porches and syncs are worked out by hand in the unit tests of
    // the gtf module; the line limits in those of the profile module.
    assert_eq!(
        ranges,
        vec![CrtRange {
            h_min_mhz: 30_000_000,
            h_max_mhz: 71_000_000,
            v_min_mhz: 50_000,
            v_max_mhz: 160_000,
            h_front_porch_ns: 817,
            h_sync_ns: 2_667,
            h_back_porch_ns: 3_334,
            v_front_porch_ns: 33_334,
            v_sync_ns: 100_000,
            v_back_porch_ns: 507_747,
            hsync_positive: false,
            vsync_positive: true,
            progressive_lines_min: 169,
            progressive_lines_max: 1_374,
            interlaced_lines_min: 0,
            interlaced_lines_max: 0,
        }]
    );
}

#[test]
fn the_profile_holds_480p_and_240p_at_120_hz() {
    let built = profile_from_edid(&blobs::pc_crt_30_71()).unwrap();
    let MonitorKind::Crt { ranges } = built.profile.kind else {
        panic!("not a CRT profile");
    };
    let range = ranges[0];
    for lines in [224, 240, 448, 480] {
        assert!((range.progressive_lines_min..=range.progressive_lines_max).contains(&lines));
    }
    // 31.5 kHz and both 60 Hz and 120 Hz are inside the rates.
    assert!((range.h_min_mhz..=range.h_max_mhz).contains(&31_500_000));
    assert!((range.v_min_mhz..=range.v_max_mhz).contains(&60_000));
    assert!((range.v_min_mhz..=range.v_max_mhz).contains(&120_000));
}

#[test]
fn rates_above_255_are_kept_exactly() {
    let built = profile_from_edid(&blobs::edid_14_high_rate()).unwrap();
    let MonitorKind::Crt { ranges } = built.profile.kind else {
        panic!("not a CRT profile");
    };
    assert_eq!(ranges[0].h_max_mhz, 300_000_000);
    assert_eq!(built.pclock_max_hz, 190_000_000);
}

#[test]
fn limit_caps_lowers_only_the_highest_pixel_clock() {
    let built = profile_from_edid(&blobs::pc_crt_30_71()).unwrap();
    let caps = GpuCaps {
        pclock_min_hz: 25_000_000,
        pclock_max_hz: 165_000_000,
        interlace: false,
        flip_per_field: false,
        pclock_grid: None,
        max_width: 1920,
        max_height: 1200,
    };
    let limited = built.limit_caps(&caps);
    assert_eq!(limited.pclock_max_hz, 100_000_000);
    assert_eq!(
        GpuCaps {
            pclock_max_hz: 165_000_000,
            ..limited
        },
        caps
    );
    let slow = GpuCaps {
        pclock_max_hz: 80_000_000,
        ..caps
    };
    assert_eq!(built.limit_caps(&slow), slow);
}

#[test]
fn an_edid_that_does_not_parse_gives_no_profile() {
    let b = with(blobs::pc_crt_30_71(), 0, 0x01);
    assert!(matches!(
        profile_from_edid(&b),
        Err(ProfileError::Edid(EdidError::Header { .. }))
    ));
}

#[test]
fn a_digital_input_gives_no_profile() {
    let b = with(blobs::pc_crt_30_71(), at::INPUT, 0x80);
    assert_eq!(
        profile_from_edid(&b),
        Err(ProfileError::NotAnalog {
            id: "edid_npt_0071".into()
        })
    );
}

#[test]
fn edid_1_4_without_continuous_frequency_gives_no_profile() {
    let b = with(blobs::edid_14_high_rate(), at::FEATURES, 0xea);
    assert_eq!(
        profile_from_edid(&b),
        Err(ProfileError::NotContinuous {
            id: "edid_npt_0071".into(),
            revision: 4
        })
    );
}

#[test]
fn edid_1_3_without_default_gtf_gives_no_profile() {
    let b = with(blobs::pc_crt_30_71(), at::FEATURES, 0xea);
    assert_eq!(
        profile_from_edid(&b),
        Err(ProfileError::NotContinuous {
            id: "edid_npt_0071".into(),
            revision: 3
        })
    );
}

#[test]
fn no_range_limits_descriptor_gives_no_profile() {
    let mut b = blobs::pc_crt_30_71();
    let d = at::DESCRIPTOR_2;
    b[d..d + 18].fill(0);
    b[d + 3] = 0x10;
    fix_checksum(&mut b, 0);
    assert_eq!(
        profile_from_edid(&b),
        Err(ProfileError::NoRangeLimits {
            id: "edid_npt_0071".into()
        })
    );
}

#[test]
fn rates_of_1_khz_give_no_profile() {
    // 1 to 1 kHz at 255 Hz, with a junk timing first so that the range
    // agrees. The floor of 30 kHz refuses it before the line count, which
    // the unit tests of the profile module check.
    let mut b = blobs::pc_crt_30_71();
    b[at::DESCRIPTOR_1..at::DESCRIPTOR_1 + 18].fill(0x01);
    let d = at::DESCRIPTOR_2;
    b[d + 5..d + 9].copy_from_slice(&[255, 255, 1, 1]);
    fix_checksum(&mut b, 0);
    assert_eq!(
        profile_from_edid(&b),
        Err(ProfileError::BelowLineRateFloor {
            id: "edid_npt_0071".to_owned(),
            h_max_khz: 1
        })
    );
}

/// The range of `built`, the one range of a CRT profile.
fn only_range(built: &neptron_platform::EdidProfile) -> CrtRange {
    let MonitorKind::Crt { ranges } = &built.profile.kind else {
        panic!("not a CRT profile");
    };
    assert_eq!(ranges.len(), 1);
    ranges[0]
}

#[test]
fn an_edid_1_2_builds_a_profile() {
    let b = with(blobs::pc_crt_30_71(), at::REVISION, 2);
    let built = profile_from_edid(&b).unwrap();
    assert_eq!(only_range(&built).h_min_mhz, 30_000_000);
    assert_eq!(only_range(&built).h_max_mhz, 71_000_000);
}

#[test]
fn a_range_under_30_khz_is_cut_at_30_khz() {
    // A projector or a KVM switch: 15 to 71 kHz.
    let b = with(blobs::pc_crt_30_71(), at::DESCRIPTOR_2 + 7, 15);
    let built = profile_from_edid(&b).unwrap();
    let range = only_range(&built);
    assert_eq!(
        range.h_min_mhz,
        u64::from(EDID_LINE_RATE_MIN_KHZ) * 1_000_000
    );
    assert_eq!(range.h_max_mhz, 71_000_000);
    // The cut profile is the profile of an EDID that says 30 kHz.
    assert_eq!(profile_from_edid(&blobs::pc_crt_30_71()).unwrap(), built);
}

#[test]
fn a_range_that_ends_under_30_khz_builds_no_profile() {
    // 15 to 29 kHz, with a 15 kHz timing first so that the range agrees.
    let mut b = blobs::pc_crt_30_71();
    b[at::DESCRIPTOR_1..at::DESCRIPTOR_1 + 18].copy_from_slice(&blobs::dtd(
        13_500,
        [720, 19, 62, 858],
        [240, 4, 3, 262],
        false,
        false,
    ));
    b[at::DESCRIPTOR_2 + 7] = 15;
    b[at::DESCRIPTOR_2 + 8] = 29;
    fix_checksum(&mut b, 0);
    assert_eq!(
        profile_from_edid(&b),
        Err(ProfileError::BelowLineRateFloor {
            id: "edid_npt_0071".to_owned(),
            h_max_khz: 29
        })
    );
}

#[test]
fn a_detailed_timing_outside_the_range_refuses_the_profile() {
    // 30 to 48 kHz with a preferred timing of 60 kHz (1024x768 at 75 Hz),
    // as the CTX EX951F gives 30 to 48 kHz with a 91 kHz timing.
    let b = with(blobs::pc_crt_30_71(), at::DESCRIPTOR_2 + 8, 48);
    assert!(matches!(
        profile_from_edid(&b),
        Err(ProfileError::RangeDisagrees {
            width: 1024,
            height: 768,
            ..
        })
    ));
    // A field rate outside the range refuses it too: 77 to 160 Hz.
    let b = with(blobs::pc_crt_30_71(), at::DESCRIPTOR_2 + 5, 77);
    assert!(matches!(
        profile_from_edid(&b),
        Err(ProfileError::RangeDisagrees { .. })
    ));
    // One unit of tolerance: the timing is 60.02 kHz and 75.03 Hz, and a
    // range of whole units rounds them to 60 kHz and 76 Hz.
    let b = with(blobs::pc_crt_30_71(), at::DESCRIPTOR_2 + 8, 60);
    assert!(profile_from_edid(&b).is_ok());
    let b = with(blobs::pc_crt_30_71(), at::DESCRIPTOR_2 + 5, 76);
    assert!(profile_from_edid(&b).is_ok());
}

#[test]
fn a_junk_detailed_timing_is_skipped() {
    // Filler bytes 0x01 make a 1x1 timing of about 10 kHz.
    let mut b = blobs::pc_crt_30_71();
    b[at::DESCRIPTOR_4..at::DESCRIPTOR_4 + 18].fill(0x01);
    fix_checksum(&mut b, 0);
    assert!(profile_from_edid(&b).is_ok());
}

#[test]
fn an_edid_with_no_pixel_clock_limit_gives_none() {
    let b = with(blobs::pc_crt_30_71(), at::DESCRIPTOR_2 + 9, 0xff);
    let built = profile_from_edid(&b).unwrap();
    assert_eq!(built.pclock_max_hz, PCLOCK_NOT_GIVEN_HZ);
}

#[test]
fn a_false_edid_1_4_builds_no_profile() {
    let b = with(blobs::edid_14_high_rate(), at::YEAR, 5);
    assert_eq!(
        profile_from_edid(&b),
        Err(ProfileError::Edid(EdidError::FalseRevision { year: 1995 }))
    );
}
