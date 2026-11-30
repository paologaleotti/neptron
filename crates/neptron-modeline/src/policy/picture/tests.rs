use super::*;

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

/// A Mega Drive mode on `generic_15` after the console step: 1280 pixels
/// over 47.7 µs of a 63.94 µs line, 59.922 Hz.
fn md_1280() -> Modeline {
    Modeline {
        pclock_hz: 26_846_000,
        hactive: 1_280,
        hsync_start: 1_352,
        hsync_end: 1_478,
        htotal: 1_716,
        vactive: 224,
        vsync_start: 235,
        vsync_end: 240,
        vtotal: 261,
        interlace: false,
        doublescan: false,
        hsync_positive: false,
        vsync_positive: false,
    }
}

fn adjust(h: i16, v: i16, width: i16) -> PictureAdjust {
    PictureAdjust { h, v, width }
}

#[test]
fn the_levels_add_and_the_sum_stops_at_the_most_steps() {
    let sum = PictureAdjust::sum(&[adjust(3, -1, 2), adjust(-1, 0, 1), adjust(0, 2, 0)]);
    assert_eq!(sum, adjust(2, 1, 3));
    let sum = PictureAdjust::sum(&[adjust(15, -15, 20), adjust(15, -15, 20), adjust(1, 0, 0)]);
    assert_eq!(sum, adjust(20, -20, 20));
    assert_eq!(PictureAdjust::sum(&[]), PictureAdjust::ZERO);
    assert_eq!(adjust(i16::MAX, i16::MIN, 0).held(), adjust(20, -20, 0));
}

#[test]
fn one_step_is_half_a_percent_of_the_nominal_picture_time() {
    // 63.492 µs less 14.7 µs of blank, times 0.005.
    assert_eq!(h_step_ps(&generic_15()), 243_960);
    let arcade_15 = CrtRange {
        h_max_mhz: 16_200_000,
        ..generic_15()
    };
    assert_eq!(h_step_ps(&arcade_15), 235_141);
    let pc_31 = CrtRange {
        h_min_mhz: 31_400_000,
        h_max_mhz: 31_600_000,
        h_front_porch_ns: 671,
        h_sync_ns: 2_683,
        h_back_porch_ns: 3_353,
        ..generic_15()
    };
    assert_eq!(h_step_ps(&pc_31), 124_692);
    // A blank longer than the line leaves no picture time.
    let empty = CrtRange {
        h_max_mhz: 1_000_000_000_000,
        ..generic_15()
    };
    assert_eq!(h_step_ps(&empty), 1);
}

#[test]
fn a_press_stops_only_away_from_zero_at_a_limit() {
    let at = |asked: PictureAdjust, got: PictureAdjust| PictureOutcome { asked, got };
    let before = adjust(3, 0, 0);
    // Reached: it applies.
    assert!(!press_stops(
        before,
        &at(adjust(4, 0, 0), adjust(4, 0, 0)),
        PictureAxis::H
    ));
    // Short of the asked value: the limit.
    assert!(press_stops(
        before,
        &at(adjust(4, 0, 0), adjust(3, 0, 0)),
        PictureAxis::H
    ));
    // Back towards 0 always applies, even short of it.
    assert!(!press_stops(
        before,
        &at(adjust(2, 0, 0), adjust(1, 0, 0)),
        PictureAxis::H
    ));
    // The most steps: the held sum does not move.
    let most = adjust(0, 0, PICTURE_STEPS_MAX);
    assert!(press_stops(most, &at(most, most), PictureAxis::Width));
    // Another axis at its limit does not stop this one.
    assert!(!press_stops(
        PictureAdjust::ZERO,
        &at(adjust(0, 1, 5), adjust(0, 1, 2)),
        PictureAxis::V
    ));
}

#[test]
fn zero_gives_the_mode_as_it_is() {
    let (mode, out) = adjusted(md_1280(), &generic_15(), PictureAdjust::ZERO);
    assert_eq!(mode, md_1280());
    assert_eq!(out, PictureOutcome::default());
}

#[test]
fn a_vertical_step_moves_the_sync_by_one_line() {
    let (mode, out) = adjusted(md_1280(), &generic_15(), adjust(0, 2, 0));
    assert_eq!((mode.vsync_start, mode.vsync_end), (233, 238));
    assert_eq!(out.got, adjust(0, 2, 0));
    let (mode, out) = adjusted(md_1280(), &generic_15(), adjust(0, -3, 0));
    assert_eq!((mode.vsync_start, mode.vsync_end), (238, 243));
    assert_eq!(out.got, adjust(0, -3, 0));
    // Nothing else moves.
    assert_eq!(
        Modeline {
            vsync_start: 235,
            vsync_end: 240,
            ..mode
        },
        md_1280()
    );
}

#[test]
fn the_vertical_step_stops_at_the_porch_floors() {
    // Front porch 11 lines; its floor is 1 line (64 µs less one line).
    let (mode, out) = adjusted(md_1280(), &generic_15(), adjust(0, 20, 0));
    assert_eq!(out.got.v, 10);
    assert_eq!(mode.vsync_start - mode.vactive, 1);
    // Back porch 21 lines; its floor is 921.6 µs, 15 lines of 63.94 µs.
    let (mode, out) = adjusted(md_1280(), &generic_15(), adjust(0, -20, 0));
    assert_eq!(out.got.v, -6);
    assert_eq!(mode.vtotal - mode.vsync_end, 15);
    assert!(out.at_limit(PictureAxis::V));
}

#[test]
fn an_interlaced_line_is_two_units() {
    let interlaced = Modeline {
        vactive: 480,
        vsync_start: 490,
        vsync_end: 496,
        vtotal: 525,
        interlace: true,
        ..md_1280()
    };
    let (mode, out) = adjusted(interlaced, &generic_15(), adjust(0, 1, 0));
    assert_eq!((mode.vsync_start, mode.vsync_end), (488, 494));
    assert_eq!(out.got.v, 1);
}

#[test]
fn the_shortest_vertical_porch_follows_the_validator() {
    assert_eq!(v_min_ns(64_000, 63_492), 508);
    assert_eq!(v_min_ns(1_024_000, 63_492), 921_600);
    assert_eq!(v_min_ns(0, 63_492), 1);
}

#[test]
fn a_tv_picture_moves_in_whole_steps_inside_the_mode() {
    let mode = Modeline {
        pclock_hz: 13_500_000,
        hactive: 720,
        vactive: 240,
        vtotal: 262,
        ..md_1280()
    };
    let rect = Rect {
        x: 40,
        y: 8,
        w: 640,
        h: 224,
    };
    let (moved, got) = tv_rect(rect, &mode, adjust(2, -3, 5));
    assert_eq!((moved.x, moved.y), (48, 5));
    assert_eq!(got, adjust(2, -3, 0));
    // The right edge at 720: 10 steps of 4 samples, then the limit.
    let (moved, got) = tv_rect(rect, &mode, adjust(20, 20, 0));
    assert_eq!((moved.x, moved.y), (80, 16));
    assert_eq!(got, adjust(10, 8, 0));
    let (moved, got) = tv_rect(rect, &mode, adjust(-20, -20, 0));
    assert_eq!((moved.x, moved.y), (0, 0));
    assert_eq!(got, adjust(-10, -8, 0));
}

#[test]
fn an_interlaced_tv_line_is_two_mode_lines() {
    let mode = Modeline {
        hactive: 720,
        vactive: 480,
        interlace: true,
        ..md_1280()
    };
    let rect = Rect {
        x: 40,
        y: 16,
        w: 640,
        h: 448,
    };
    let (moved, got) = tv_rect(rect, &mode, adjust(0, 3, 0));
    assert_eq!(moved.y, 22);
    assert_eq!(got.v, 3);
    let (moved, got) = tv_rect(rect, &mode, adjust(0, 30, 0));
    assert_eq!(moved.y, 32);
    assert_eq!(got.v, 8);
}

#[test]
fn whole_steps_round_to_the_nearest() {
    assert_eq!(steps(0, 100), 0);
    assert_eq!(steps(149, 100), 1);
    assert_eq!(steps(150, 100), 2);
    assert_eq!(steps(-149, 100), -1);
    assert_eq!(steps(-150, 100), -2);
    assert_eq!(steps(5, 0), 5);
}
