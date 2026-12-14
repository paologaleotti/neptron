use neptron_types::{GpuCaps, MonitorKind, MonitorProfile};

use super::*;
use crate::policy::picture::{PictureAdjust, grid_adjusted};

/// The `generic_15` range, as `data/monitors/generic_15.toml` gives it.
fn generic_15() -> CrtRange {
    CrtRange {
        h_min_mhz: 15_625_000,
        h_max_mhz: 15_750_000,
        v_min_mhz: 49_500,
        v_max_mhz: 65_000,
        h_front_porch_ns: 2_000,
        h_sync_ns: 4_700,
        h_back_porch_ns: 8_000,
        v_front_porch_ns: 64_000,
        v_sync_ns: 192_000,
        v_back_porch_ns: 1_024_000,
        hsync_positive: false,
        vsync_positive: false,
        progressive_lines_min: 192,
        progressive_lines_max: 288,
        interlaced_lines_min: 448,
        interlaced_lines_max: 576,
    }
}

/// The 31 kHz range of `pc_31_120` from 50 to 65 Hz.
fn pc_31() -> CrtRange {
    CrtRange {
        h_min_mhz: 31_400_000,
        h_max_mhz: 31_600_000,
        v_min_mhz: 50_000,
        v_max_mhz: 65_000,
        h_front_porch_ns: 671,
        h_sync_ns: 2_683,
        h_back_porch_ns: 3_353,
        v_front_porch_ns: 34_000,
        v_sync_ns: 101_000,
        v_back_porch_ns: 436_000,
        progressive_lines_min: 384,
        progressive_lines_max: 600,
        interlaced_lines_min: 0,
        interlaced_lines_max: 0,
        ..generic_15()
    }
}

fn grid(clocks_khz: &[u32]) -> PclockGrid {
    PclockGrid::from_khz(clocks_khz).unwrap()
}

/// List A of a Pi 3.
fn pi3() -> PclockGrid {
    grid(&[
        1_280, 1_600, 1_920, 2_400, 3_200, 3_840, 4_800, 6_400, 9_600, 19_200,
    ])
}

/// List A and list B of a Pi 3 whose `plld_per` runs at 500 MHz.
fn pi3_with_plld() -> PclockGrid {
    grid(&[
        1_280, 1_600, 1_920, 2_400, 3_200, 3_840, 4_800, 6_400, 9_600, 19_200, 33_333, 35_714,
        38_461, 41_666, 45_454, 50_000,
    ])
}

/// List A of a Pi 4.
fn pi4() -> PclockGrid {
    grid(&[
        3_600, 4_500, 5_400, 6_000, 6_750, 9_000, 10_800, 13_500, 18_000, 27_000, 54_000,
    ])
}

/// The active time of the SNES, the Mega Drive and the PlayStation at 320
/// pixels, in picoseconds: 256 pixels at 5.369 MHz.
const CONSOLE_PS: u64 = 47_680_000;

const WIDEST: u16 = 1_920;

fn mode(pclock_hz: u32, h: [u16; 4], v: [u16; 4], interlace: bool) -> Modeline {
    Modeline {
        pclock_hz,
        hactive: h[0],
        hsync_start: h[1],
        hsync_end: h[2],
        htotal: h[3],
        vactive: v[0],
        vsync_start: v[1],
        vsync_end: v[2],
        vtotal: v[3],
        interlace,
        doublescan: false,
        hsync_positive: false,
        vsync_positive: false,
    }
}

/// A mode of Switchres for 320x240 at 59.94 Hz on `generic_15`, with the
/// nominal porches.
fn switchres_320() -> Modeline {
    mode(6_532_980, [320, 333, 364, 416], [240, 243, 246, 262], false)
}

/// 256x224 at 60.098 Hz on `generic_15`.
fn switchres_256() -> Modeline {
    mode(5_243_310, [256, 266, 291, 333], [224, 227, 230, 262], false)
}

/// 640x480i at 59.94 Hz on `generic_15`.
fn switchres_480i() -> Modeline {
    mode(13_106_630, [640, 666, 728, 833], [480, 489, 495, 525], true)
}

/// 720x576i at 50 Hz on `generic_15`.
fn switchres_576i() -> Modeline {
    mode(14_609_375, [720, 749, 818, 935], [576, 585, 591, 625], true)
}

/// The 640x480 menu at 59.94 Hz on `generic_15`: 240 lines.
fn switchres_menu_15() -> Modeline {
    mode(
        13_065_960,
        [640, 666, 727, 832],
        [240, 243, 246, 262],
        false,
    )
}

/// The 640x480 menu at 59.94 Hz on the 31 kHz range.
fn switchres_menu_31() -> Modeline {
    mode(
        25_520_953,
        [640, 657, 725, 811],
        [480, 483, 486, 525],
        false,
    )
}

/// The clock, the total and the active pixels.
fn key(found: &GridMode) -> (u32, u16, u16) {
    (found.mode.pclock_hz, found.mode.htotal, found.mode.hactive)
}

#[test]
fn the_main_modes_of_the_design_take_the_console_time() {
    let range = generic_15();
    for (grid, switchres, want) in [
        (pi3(), switchres_320(), (19_200_000, 1_227, 915)),
        (pi4(), switchres_320(), (27_000_000, 1_726, 1_287)),
        (pi3(), switchres_256(), (19_200_000, 1_224, 915)),
        (pi4(), switchres_256(), (27_000_000, 1_728, 1_287)),
        (pi3(), switchres_480i(), (19_200_000, 1_220, 915)),
        (pi4(), switchres_480i(), (27_000_000, 1_716, 1_287)),
    ] {
        let found = onto_grid(switchres, &grid, &range, CONSOLE_PS, WIDEST).unwrap();
        assert_eq!(key(&found), want, "{switchres:?}");
        assert!(!found.clamped);
        assert!(inside(&found.mode, &range));
        // Within half a pixel of the console's time.
        let pixel_ps = 1_000_000_000_000 / u64::from(found.mode.pclock_hz);
        assert!(found.active_ps.abs_diff(CONSOLE_PS) <= pixel_ps / 2 + 1);
        // Within half a step of the total, or the total on the other side
        // of the aim leaves the range.
        let aim = switchres.field_rate_mhz();
        let error = found.mode.field_rate_mhz().abs_diff(aim);
        let step = if found.mode.interlace { 2 } else { 1 };
        let other = Modeline {
            htotal: if found.mode.field_rate_mhz() < aim {
                found.mode.htotal - step
            } else {
                found.mode.htotal + step
            },
            ..found.mode
        };
        assert!(
            error < match_mhz(&found.mode) || !inside(&other, &range),
            "{error} mHz"
        );
    }
}

#[test]
fn the_interlaced_modes_take_the_frame_of_the_pixel_valve() {
    let range = generic_15();
    for (grid, switchres, want) in [
        (pi3(), switchres_480i(), (19_200_000, 1_220, 525)),
        (pi4(), switchres_480i(), (27_000_000, 1_716, 525)),
        (pi3(), switchres_576i(), (19_200_000, 1_228, 625)),
        (pi4(), switchres_576i(), (27_000_000, 1_728, 625)),
    ] {
        let target = nominal_picture_ps(&switchres, &range);
        let found = onto_grid(switchres, &grid, &range, target, WIDEST).unwrap();
        let got = found.mode;
        assert_eq!((got.pclock_hz, got.htotal, got.vtotal), want);
        assert_eq!(got.htotal % 2, 0);
        assert_eq!(
            (got.vsync_start % 2, got.vsync_end % 2, got.vactive % 2),
            (0, 0, 0)
        );
        assert!(got.vsync_start >= got.vactive + 2);
    }
}

#[test]
fn the_576i_picture_fills_the_nominal_time_on_both_models() {
    let range = generic_15();
    let target = nominal_picture_ps(&switchres_576i(), &range);
    let pi3 = onto_grid(switchres_576i(), &pi3(), &range, target, WIDEST).unwrap();
    let pi4 = onto_grid(switchres_576i(), &pi4(), &range, target, WIDEST).unwrap();
    assert_eq!((pi3.mode.hactive, pi4.mode.hactive), (947, 1_331));
}

#[test]
fn the_menu_has_a_mode_at_31_khz_with_list_a_of_a_pi_3() {
    let range = pc_31();
    let switchres = switchres_menu_31();
    let target = nominal_picture_ps(&switchres, &range);
    for (grid, want) in [
        (pi3(), (19_200_000, 609, 481)),
        (pi3_with_plld(), (50_000_000, 1_592, 1_254)),
        (pi4(), (54_000_000, 1_716, 1_354)),
    ] {
        let found = onto_grid(switchres, &grid, &range, target, WIDEST).unwrap();
        assert_eq!(key(&found), want);
        assert!(inside(&found.mode, &range));
    }
}

#[test]
fn the_menu_at_15_khz_takes_the_nominal_picture_time() {
    let range = generic_15();
    let switchres = switchres_menu_15();
    let target = nominal_picture_ps(&switchres, &range);
    assert_eq!(target, 48_976_913);
    let pi3 = onto_grid(switchres, &pi3(), &range, target, WIDEST).unwrap();
    let pi4 = onto_grid(switchres, &pi4(), &range, target, WIDEST).unwrap();
    assert_eq!(key(&pi3), (19_200_000, 1_227, 940));
    assert_eq!(key(&pi4), (27_000_000, 1_726, 1_322));
}

#[test]
fn the_clock_follows_the_picture_not_the_line_rate() {
    // 15.24 kHz: under 15.625 kHz a total of 1 728 at 27 MHz is passed,
    // and the clock stays.
    let low = CrtRange {
        h_min_mhz: 15_200_000,
        h_max_mhz: 16_500_000,
        ..generic_15()
    };
    let switchres = mode(6_278_880, [320, 333, 363, 412], [240, 243, 246, 254], false);
    let found = onto_grid(switchres, &pi4(), &low, CONSOLE_PS, WIDEST).unwrap();
    assert_eq!(key(&found), (27_000_000, 1_772, 1_287));
}

#[test]
fn a_clock_whose_picture_is_wider_than_the_gpu_gives_way_to_a_slower_one() {
    let range = generic_15();
    // 54 MHz gives 2 575 pixels: wider than 1 920, so 27 MHz.
    let found = onto_grid(switchres_320(), &pi4(), &range, CONSOLE_PS, WIDEST).unwrap();
    assert_eq!(found.mode.pclock_hz, 27_000_000);
    let narrow = onto_grid(switchres_320(), &pi4(), &range, CONSOLE_PS, 700).unwrap();
    assert_eq!(key(&narrow), (13_500_000, 863, 644));
}

/// List B of a Pi 3 gives 38 461 kHz for the console time: 1 834 pixels,
/// near the widest mode. A wider picture asked by the player stops at the
/// widest mode, and so does a layout for a longer time.
#[test]
fn the_width_setting_never_passes_the_widest_mode() {
    let range = generic_15();
    let base = onto_grid(
        switchres_320(),
        &pi3_with_plld(),
        &range,
        CONSOLE_PS,
        WIDEST,
    )
    .unwrap();
    assert_eq!(base.mode.pclock_hz, 38_461_000);
    assert!(base.mode.hactive <= WIDEST);
    let (wider, outcome) = grid_adjusted(
        &base,
        &range,
        PictureAdjust {
            h: 0,
            v: 0,
            width: 20,
        },
        WIDEST,
    );
    assert!(wider.hactive <= WIDEST && wider.hactive > base.mode.hactive);
    assert!(outcome.got.width < 20, "{outcome:?}");
    assert_eq!(wider.htotal, base.mode.htotal);
    let long = layout(
        base.mode,
        &range,
        base.shape,
        base.mode.pclock_hz,
        base.mode.htotal,
        60_000_000,
        0,
        WIDEST,
    )
    .unwrap();
    assert!(long.mode.hactive <= WIDEST, "{:?}", long.mode);
    assert!(long.clamped);
}

#[test]
fn a_time_longer_than_the_porches_allow_is_clamped() {
    let range = generic_15();
    let long = 60_000_000;
    let found = onto_grid(switchres_320(), &pi4(), &range, long, WIDEST).unwrap();
    assert!(found.clamped);
    assert!(found.active_ps < long);
    let blank = blank_px(&range, found.mode.pclock_hz, found.shape.sync_ps);
    assert_eq!(
        u128::from(found.mode.hactive) + blank.sum(),
        u128::from(found.mode.htotal)
    );
}

#[test]
fn no_mode_when_no_total_keeps_the_range() {
    let away = CrtRange {
        h_min_mhz: 15_000_000,
        h_max_mhz: 15_100_000,
        ..generic_15()
    };
    assert_eq!(
        onto_grid(switchres_320(), &pi4(), &away, CONSOLE_PS, WIDEST),
        None
    );
}

#[test]
fn no_mode_when_the_porches_leave_no_room() {
    let wide_porches = CrtRange {
        h_front_porch_ns: 35_000,
        h_back_porch_ns: 35_000,
        ..generic_15()
    };
    assert_eq!(
        onto_grid(switchres_320(), &pi4(), &wide_porches, CONSOLE_PS, WIDEST),
        None
    );
}

#[test]
fn no_mode_for_an_interlaced_mode_the_valve_cannot_send() {
    let range = generic_15();
    let odd = Modeline {
        vactive: 479,
        ..switchres_480i()
    };
    assert_eq!(onto_grid(odd, &pi4(), &range, CONSOLE_PS, WIDEST), None);
    let late_sync = Modeline {
        vsync_start: 518,
        vsync_end: 523,
        ..switchres_480i()
    };
    assert_eq!(interlace_form(late_sync), None, "no back porch is left");
}

#[test]
fn the_interlace_form_keeps_the_sync_length_on_even_lines() {
    let ntsc = mode(13_500_000, [704, 723, 787, 858], [480, 489, 495, 525], true);
    let got = interlace_form(ntsc).unwrap();
    assert_eq!(
        (got.vsync_start, got.vsync_end, got.vtotal),
        (490, 496, 525)
    );
    let tight = Modeline {
        vsync_start: 481,
        vsync_end: 487,
        ..ntsc
    };
    let got = interlace_form(tight).unwrap();
    assert_eq!((got.vsync_start, got.vsync_end), (482, 488));
    // A sync of 5 lines becomes 6, never 4: each field keeps the sync.
    let five = Modeline {
        vsync_start: 490,
        vsync_end: 495,
        ..ntsc
    };
    let got = interlace_form(five).unwrap();
    assert_eq!((got.vsync_start, got.vsync_end), (490, 496));
    let pal = mode(13_500_000, [704, 723, 787, 864], [576, 581, 586, 625], true);
    let got = interlace_form(pal).unwrap();
    assert_eq!(
        (got.vsync_start, got.vsync_end, got.vtotal),
        (582, 588, 625)
    );
}

#[test]
fn the_interlace_form_takes_525_lines_from_55_hz() {
    let at = |field_mhz: u64| {
        // 640x480i with the clock for the field rate at 858 x 525.
        let pclock = field_mhz * 858 * 525 / 2 / 1_000;
        let m = mode(
            u32::try_from(pclock).unwrap(),
            [704, 723, 787, 858],
            [480, 489, 495, 525],
            true,
        );
        interlace_form(m).map(|f| f.vtotal)
    };
    assert_eq!(at(55_000), Some(525));
    assert_eq!(at(54_990), Some(625));
    let tall = Modeline {
        vactive: 512,
        vsync_start: 514,
        vsync_end: 520,
        ..switchres_480i()
    };
    assert_eq!(interlace_form(tall), None, "512 lines do not fit 525");
}

#[test]
fn the_picture_settings_move_pixels_inside_the_grid_mode() {
    let range = generic_15();
    let base = onto_grid(switchres_320(), &pi3(), &range, CONSOLE_PS, WIDEST).unwrap();
    let front = |m: &Modeline| m.hsync_start - m.hactive;
    let back = |m: &Modeline| m.htotal - m.hsync_end;
    let (right, outcome) = grid_adjusted(
        &base,
        &range,
        PictureAdjust {
            h: 2,
            v: 0,
            width: 0,
        },
        u16::MAX,
    );
    assert_eq!(
        (right.pclock_hz, right.htotal, right.hactive),
        key(&base),
        "the clock, the total and the width stay"
    );
    assert!(back(&right) > back(&base.mode));
    assert!(front(&right) < front(&base.mode));
    assert_eq!(outcome.got.h, 2);
    let (wider, outcome) = grid_adjusted(
        &base,
        &range,
        PictureAdjust {
            h: 0,
            v: 0,
            width: 3,
        },
        u16::MAX,
    );
    assert!(wider.hactive > base.mode.hactive);
    assert_eq!(
        (wider.pclock_hz, wider.htotal),
        (base.mode.pclock_hz, base.mode.htotal)
    );
    assert_eq!(wider.field_rate_mhz(), base.mode.field_rate_mhz());
    assert_eq!(outcome.got.width, 3);
    // Far to the right the front porch stops at its floor.
    let (far, outcome) = grid_adjusted(
        &base,
        &range,
        PictureAdjust {
            h: 20,
            v: 0,
            width: 0,
        },
        u16::MAX,
    );
    let floor = blank_px(&range, far.pclock_hz, base.shape.sync_ps).front_min;
    assert_eq!(u128::from(front(&far)), floor);
    assert!(outcome.got.h < 20);
}

#[test]
fn the_match_is_half_a_step_of_the_total() {
    let range = generic_15();
    let found = onto_grid(switchres_320(), &pi3(), &range, CONSOLE_PS, WIDEST).unwrap();
    // 59.954 Hz over 1 227 pixels: 24 mHz per half pixel.
    assert_eq!(match_mhz(&found.mode), REFRESH_MATCH_MHZ + 24);
    let interlaced = onto_grid(switchres_480i(), &pi4(), &range, CONSOLE_PS, WIDEST).unwrap();
    // Two pixels per step at 1 716: 34 mHz per half step.
    assert_eq!(match_mhz(&interlaced.mode), REFRESH_MATCH_MHZ + 34);
}

fn crt(id: &str, ranges: Vec<CrtRange>) -> MonitorProfile {
    MonitorProfile {
        id: id.to_owned(),
        kind: MonitorKind::Crt { ranges },
    }
}

fn grid_caps(grid: PclockGrid, interlace: bool) -> GpuCaps {
    GpuCaps {
        pclock_min_hz: 0,
        pclock_max_hz: u32::MAX,
        interlace,
        flip_per_field: false,
        pclock_grid: Some(grid),
        max_width: WIDEST,
        max_height: 1_200,
    }
}

/// The ranges of `data/monitors/ntsc.toml` and `pal.toml`, with the line
/// rate of NTSC as `h` in millihertz.
fn one_rate(h: u64, v: u64, lines: (u16, u16), interlaced: (u16, u16)) -> CrtRange {
    CrtRange {
        h_min_mhz: h,
        h_max_mhz: h,
        v_min_mhz: v,
        v_max_mhz: v,
        progressive_lines_min: lines.0,
        progressive_lines_max: lines.1,
        interlaced_lines_min: interlaced.0,
        interlaced_lines_max: interlaced.1,
        ..generic_15()
    }
}

#[test]
fn a_one_rate_preset_has_no_progressive_grid_mode() {
    let ntsc = crt(
        "ntsc",
        vec![one_rate(15_734_260, 59_940, (192, 240), (448, 480))],
    );
    let pal = crt(
        "pal",
        vec![one_rate(15_625_000, 50_000, (192, 288), (448, 576))],
    );
    for grid in [pi3(), pi3_with_plld(), pi4()] {
        for interlace in [false, true] {
            let caps = grid_caps(grid, interlace);
            assert!(
                !grid_has_progressive_mode(&ntsc, &caps),
                "ntsc {grid:?} {interlace}"
            );
            assert!(grid_has_progressive_mode(
                &crt("g", vec![generic_15()]),
                &caps
            ));
            assert!(grid_has_progressive_mode(&crt("p", vec![pc_31()]), &caps));
        }
        assert!(
            !grid_has_progressive_mode(&pal, &grid_caps(grid, false)),
            "{grid:?}"
        );
    }
}

/// 576i at 27 MHz and 1 728 on a Pi 4, and at 50 MHz and 3 200 on a Pi 3
/// with list B, is the only mode of `pal` there: the frame of the pixel
/// valve. A game that fits the progressive lines of `pal` has no picture
/// in it, so interlace on does not offer the preset.
#[test]
fn a_one_rate_preset_with_only_a_pixel_valve_frame_is_not_offered() {
    let pal = crt(
        "pal",
        vec![one_rate(15_625_000, 50_000, (192, 288), (448, 576))],
    );
    for grid in [pi3(), pi3_with_plld(), pi4()] {
        assert!(
            !grid_has_progressive_mode(&pal, &grid_caps(grid, true)),
            "{grid:?}"
        );
    }
}

#[test]
fn the_standard_ntsc_line_rate_gives_only_480i_on_a_pi_4_and_is_not_offered() {
    // 4.5 MHz / 286 is 15 734 265.7 mHz: the preset holds it cut, not
    // rounded, and 27 MHz / 1 716 rounds to 15 734 266.
    let standard = crt(
        "ntsc",
        vec![one_rate(15_734_266, 59_940, (192, 240), (448, 480))],
    );
    assert!(!grid_has_progressive_mode(
        &standard,
        &grid_caps(pi4(), true)
    ));
    assert!(!grid_has_progressive_mode(
        &standard,
        &grid_caps(pi4(), false)
    ));
    assert!(!grid_has_progressive_mode(
        &standard,
        &grid_caps(pi3_with_plld(), true)
    ));
}

#[test]
fn an_output_with_no_grid_has_a_mode_for_every_preset() {
    let ntsc = crt(
        "ntsc",
        vec![one_rate(15_734_260, 59_940, (192, 240), (448, 480))],
    );
    let free = GpuCaps {
        pclock_grid: None,
        ..grid_caps(pi4(), false)
    };
    assert!(grid_has_progressive_mode(&ntsc, &free));
}

/// The total nearest 60.099 Hz on a Pi 3 at 19.2 MHz and 260 lines is
/// 1229, 15.622 kHz, under the band of `generic_15`: the nearest inside is
/// 1228, 60.135 Hz, and it matches within one full step (48 mHz).
#[test]
fn a_total_cut_off_at_the_low_edge_of_the_band_matches_within_a_step() {
    let at_edge = mode(
        19_200_000,
        [945, 983, 1_074, 1_228],
        [240, 243, 246, 260],
        false,
    );
    assert_eq!(at_edge.field_rate_mhz(), 60_135);
    assert_eq!(match_mhz(&at_edge), 5 + 24);
    assert_eq!(edge_match_mhz(&at_edge, &generic_15(), 60_099), 5 + 48);
    assert!(at_edge.field_rate_mhz().abs_diff(60_099) < 5 + 48);
}

/// The total nearest 60.116 Hz at 262 lines is 1219, 15.751 kHz, over the
/// band: the nearest inside is 1220, and it matches within one full step.
#[test]
fn a_total_cut_off_at_the_high_edge_of_the_band_matches_within_a_step() {
    let at_edge = mode(
        19_200_000,
        [945, 983, 1_074, 1_220],
        [240, 243, 246, 262],
        false,
    );
    let full = 5 + at_edge.field_rate_mhz() / 1_220;
    assert_eq!(edge_match_mhz(&at_edge, &generic_15(), 60_116), full);
    assert!(full > match_mhz(&at_edge));
}

/// A Pi 4 at 27 MHz: 1728 gives 15.625 kHz, the low edge itself; the
/// total nearest 59.602 Hz at 262 lines is 1729, under the band.
#[test]
fn the_pi_4_edge_is_one_full_step_too() {
    let at_edge = mode(
        27_000_000,
        [1_287, 1_350, 1_477, 1_728],
        [240, 243, 246, 262],
        false,
    );
    let full = 5 + at_edge.field_rate_mhz() / 1_728;
    assert_eq!(edge_match_mhz(&at_edge, &generic_15(), 59_602), full);
}

/// Where the nearest total lies inside the band the match stays half a
/// step: the band edge gives no wider match.
#[test]
fn a_total_inside_the_band_keeps_the_half_step() {
    let inside_band = mode(
        19_200_000,
        [945, 983, 1_074, 1_223],
        [240, 243, 246, 262],
        false,
    );
    assert_eq!(
        edge_match_mhz(&inside_band, &generic_15(), 59_940),
        match_mhz(&inside_band)
    );
    let interlaced = mode(
        19_200_000,
        [915, 950, 1_040, 1_220],
        [480, 490, 496, 525],
        true,
    );
    assert_eq!(
        edge_match_mhz(&interlaced, &generic_15(), 59_940),
        match_mhz(&interlaced)
    );
}

/// A 625-line frame on `generic_15` reaches 50.000 to 50.400 Hz: a PAL
/// game at 49.761 Hz lies under it, on a Pi 3 and on a Pi 4; 50.000 Hz is
/// reached; a progressive mode is never held by its frame.
#[test]
fn a_625_line_frame_cannot_reach_a_rate_under_50_hz() {
    let pi3 = mode(
        19_200_000,
        [924, 960, 1_050, 1_228],
        [576, 582, 588, 625],
        true,
    );
    let pi4 = mode(
        27_000_000,
        [1_299, 1_350, 1_477, 1_728],
        [576, 582, 588, 625],
        true,
    );
    for m in [pi3, pi4] {
        assert!(frame_cannot_reach(&m, &generic_15(), 49_761), "{m:?}");
        assert!(!frame_cannot_reach(&m, &generic_15(), 50_000), "{m:?}");
        assert!(!frame_cannot_reach(&m, &generic_15(), 50_400), "{m:?}");
        assert!(frame_cannot_reach(&m, &generic_15(), 50_401), "{m:?}");
        let progressive = Modeline {
            interlace: false,
            ..m
        };
        assert!(!frame_cannot_reach(&progressive, &generic_15(), 49_761));
    }
    assert_eq!(pi3.field_rate_mhz(), 50_033);
    assert_eq!(pi4.field_rate_mhz(), 50_000);
}

/// A target outside the field rates of the range, or one that the frame
/// misses by more than the bound, is no near miss: the refresh check keeps
/// its say.
#[test]
fn a_frame_far_from_the_target_is_no_near_miss() {
    let pi4 = mode(
        27_000_000,
        [1_299, 1_350, 1_477, 1_728],
        [576, 582, 588, 625],
        true,
    );
    for target in [30_000, 75_000, 49_499] {
        assert!(!frame_cannot_reach(&pi4, &generic_15(), target), "{target}");
    }
    let wide = CrtRange {
        v_min_mhz: 30_000,
        v_max_mhz: 80_000,
        ..generic_15()
    };
    // 50.000 Hz is 0.50 % above 49.751 Hz and 1.01 % above 49.500 Hz.
    assert!(frame_cannot_reach(&pi4, &wide, 49_751));
    assert!(!frame_cannot_reach(&pi4, &wide, 49_500));
    assert!(!frame_cannot_reach(&pi4, &wide, 30_000));
    assert!(!frame_cannot_reach(&pi4, &wide, 75_000));
    assert_eq!(FRAME_RATE_CHANGE_MAX_PPM, 10_000);
}

/// A progressive mode tries the lines of Switchres and two more or fewer:
/// 256x224 at 60.098 Hz on a Pi 3 takes 261 lines and a total of 1 224,
/// 60.1007 Hz, where 262 lines give 60.065 Hz or 60.115 Hz.
#[test]
fn a_progressive_mode_takes_the_lines_nearest_the_rate() {
    let found = onto_grid(switchres_256(), &pi3(), &generic_15(), CONSOLE_PS, WIDEST).unwrap();
    assert_eq!(
        (found.mode.pclock_hz, found.mode.vtotal, found.mode.htotal),
        (19_200_000, 261, 1_224)
    );
    assert_eq!(found.mode.field_rate_mhz(), 60_101);
    // One line fewer comes from the back porch: the front porch and the
    // sync keep their lines.
    let sw = switchres_256();
    assert_eq!(found.mode.vactive, sw.vactive);
    assert_eq!(
        (found.mode.vsync_start, found.mode.vsync_end),
        (sw.vsync_start, sw.vsync_end)
    );
    // An interlaced mode keeps the frame of the pixel valve.
    let interlaced =
        onto_grid(switchres_480i(), &pi4(), &generic_15(), CONSOLE_PS, WIDEST).unwrap();
    assert_eq!(interlaced.mode.vtotal, 525);
}

/// Lines added or taken split over both porches, and a porch with no line
/// left gives no mode.
#[test]
fn more_or_fewer_lines_split_over_both_porches() {
    let sw = switchres_256();
    let plus_two = with_vtotal(sw, 2).unwrap();
    assert_eq!(
        (plus_two.vsync_start, plus_two.vsync_end, plus_two.vtotal),
        (228, 231, 264)
    );
    let minus_two = with_vtotal(sw, -2).unwrap();
    assert_eq!(
        (minus_two.vsync_start, minus_two.vsync_end, minus_two.vtotal),
        (226, 229, 260)
    );
    let tight = Modeline {
        vsync_start: 225,
        ..sw
    };
    assert_eq!(with_vtotal(tight, -2), None);
}

/// An independent search: at the clock of the chosen mode, no pair of
/// lines (Switchres and two more or fewer, each vertical porch at its
/// floor) and total (line rate inside the band, field rate inside the
/// range) gives a rate nearer the aim than the chosen pair.
#[test]
fn no_pair_of_lines_and_total_is_nearer_the_rate_than_the_chosen_one() {
    let cases = [
        (switchres_256(), pi3(), generic_15()),
        (switchres_256(), pi4(), generic_15()),
        (switchres_320(), pi3(), generic_15()),
        (switchres_320(), pi4(), generic_15()),
        (switchres_320(), pi3_with_plld(), generic_15()),
        (switchres_menu_15(), pi3(), generic_15()),
        (switchres_menu_31(), pi3_with_plld(), pc_31()),
        (switchres_menu_31(), pi4(), pc_31()),
    ];
    for (sw, grid, range) in cases {
        let found = onto_grid(sw, &grid, &range, CONSOLE_PS, WIDEST).unwrap();
        let aim = sw.field_rate_mhz();
        let got = found.mode.field_rate_mhz().abs_diff(aim);
        let (low, high) = line_band(&range, aim);
        for delta in -2_i16..=2 {
            let Some(lines) = sw.vtotal.checked_add_signed(delta) else {
                continue;
            };
            for htotal in 1..=u16::MAX {
                let pair = Modeline {
                    htotal,
                    vtotal: lines,
                    vsync_start: sw.vsync_start.saturating_add_signed(delta / 2),
                    vsync_end: sw.vsync_end.saturating_add_signed(delta / 2),
                    ..found.mode
                };
                let line = pair.line_rate_mhz();
                let field = pair.field_rate_mhz();
                if !(low..=high).contains(&line)
                    || !(range.v_min_mhz..=range.v_max_mhz).contains(&field)
                    || pair.vsync_start <= pair.vactive
                    || pair.vtotal <= pair.vsync_end
                    || (delta != 0 && !vertical_floors_hold(&pair, &range))
                {
                    continue;
                }
                assert!(
                    field.abs_diff(aim) >= got,
                    "{sw:?}: {lines} x {htotal} gives {field} mHz, nearer {aim} than {}",
                    found.mode.field_rate_mhz()
                );
            }
        }
    }
}

/// At 31 kHz the edge rule holds too: the 640x480 menu at the rate of
/// Switchres is within its match, and where the top of the band cuts off
/// the nearest total the match is a full step. At 54 MHz and 525 lines the
/// total nearest 59.94 Hz is 1 716, 31.469 kHz; under a top of 31.465 kHz
/// the next total, 1 717, gives 59.905 Hz.
#[test]
fn the_edge_rule_holds_at_31_khz() {
    let aim = switchres_menu_31().field_rate_mhz();
    for grid in [pi3_with_plld(), pi4()] {
        let found = onto_grid(switchres_menu_31(), &grid, &pc_31(), CONSOLE_PS, WIDEST).unwrap();
        let bound = edge_match_mhz(&found.mode, &pc_31(), aim);
        assert!(
            found.mode.field_rate_mhz().abs_diff(aim) <= bound,
            "{:?}",
            found.mode
        );
    }
    let low_top = CrtRange {
        h_max_mhz: 31_465_000,
        ..pc_31()
    };
    let cut = Modeline {
        pclock_hz: 54_000_000,
        htotal: 1_717,
        ..switchres_menu_31()
    };
    let edge = edge_match_mhz(&cut, &low_top, aim);
    let off = cut.field_rate_mhz().abs_diff(aim);
    assert!(off > match_mhz(&cut), "{off}");
    assert!(off <= edge, "{off} {edge}");
    assert_eq!(edge_match_mhz(&cut, &pc_31(), aim), match_mhz(&cut));
}
