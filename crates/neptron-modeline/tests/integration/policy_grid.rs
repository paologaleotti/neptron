//! The policy on an output with a pixel clock grid, the DPI of a Raspberry
//! Pi 3 and 4: every proposal is a mode that the validator takes, with a
//! clock of the grid, over the systems of tests/golden/systems.toml, on
//! each grid model, with interlace off and on. The field rate of a winner
//! at the game's own rate is within half a step of the total, or one step
//! where the band of the range cuts off the nearest total; an interlaced
//! frame that cannot reach the rate keeps its own, with the speed alert.

use neptron_modeline::policy::{
    ConsoleWidth, HorizontalScale, PictureStyle, PolicySettings, RefreshKind, SoftReason, choose,
    decide,
};
use neptron_safety::validate;
use neptron_types::{GpuCaps, PclockGrid, SourceGeometry};

use crate::golden::golden;
use crate::presets::preset;

/// List A of a Pi 3, in kHz.
const PI3_KHZ: [u32; 10] = [
    1_280, 1_600, 1_920, 2_400, 3_200, 3_840, 4_800, 6_400, 9_600, 19_200,
];

/// List B of a Pi 3 whose `plld_per` runs at 500 MHz, in kHz.
const PI3_PLLD_KHZ: [u32; 6] = [33_333, 35_714, 38_461, 41_666, 45_454, 50_000];

/// List A of a Pi 4, in kHz.
const PI4_KHZ: [u32; 11] = [
    3_600, 4_500, 5_400, 6_000, 6_750, 9_000, 10_800, 13_500, 18_000, 27_000, 54_000,
];

/// The presets of a tube that a GPIO board drives.
const PRESETS: [&str; 5] = [
    "generic_15",
    "arcade_15",
    "arcade_15_25_31",
    "arcade_31",
    "pc_31_120",
];

fn caps(clocks_khz: &[u32], interlace: bool) -> GpuCaps {
    let grid = PclockGrid::from_khz(clocks_khz).unwrap();
    let clocks = grid.clocks_khz();
    GpuCaps {
        pclock_min_hz: clocks[0] * 1_000,
        pclock_max_hz: clocks[clocks.len() - 1] * 1_000,
        interlace,
        flip_per_field: false,
        pclock_grid: Some(grid),
        max_width: 1_920,
        max_height: 1_200,
    }
}

/// The grid models: the Pi 3 with list A, with list A and B, and the Pi 4.
fn models() -> Vec<(&'static str, Vec<u32>)> {
    let with_plld = PI3_KHZ.iter().chain(&PI3_PLLD_KHZ).copied().collect();
    vec![
        ("pi3", PI3_KHZ.to_vec()),
        ("pi3+plld", with_plld),
        ("pi4", PI4_KHZ.to_vec()),
    ]
}

fn systems() -> Vec<(String, SourceGeometry)> {
    golden()
        .system
        .iter()
        .map(|s| {
            (
                s.name.clone(),
                SourceGeometry {
                    width: s.width,
                    height: s.height,
                    refresh_mhz: s.refresh_mhz,
                    aspect_milli: 1_333,
                    interlaced: s.interlaced,
                    rotation: s.rotation,
                },
            )
        })
        .collect()
}

#[test]
fn every_proposal_on_a_grid_is_a_grid_mode_that_the_validator_takes() {
    let mut refused = Vec::new();
    let mut proposals = 0;
    for (model, clocks) in models() {
        for interlace in [false, true] {
            let caps = caps(&clocks, interlace);
            let grid = caps.pclock_grid.unwrap();
            for id in PRESETS {
                let profile = preset(id);
                for (name, source) in systems() {
                    let plan = decide(&source, &PolicySettings::default(), &profile, &caps)
                        .unwrap_or_else(|e| panic!("{model} {id} {name}: {e}"));
                    for (_, _, p) in plan.proposals() {
                        proposals += 1;
                        let m = &p.mode;
                        assert!(grid.contains_hz(m.pclock_hz), "{model} {id} {name}: {m:?}");
                        assert_eq!(
                            p.horizontal,
                            Some(HorizontalScale::Fixed(m.hactive)),
                            "{model} {id} {name}: the game is scaled into the mode"
                        );
                        if let Err(why) = validate(m, &profile, &caps) {
                            refused.push(format!(
                                "{model} interlace {interlace} {id} {name}: {why} ({m:?})"
                            ));
                        }
                    }
                }
            }
        }
    }
    assert!(proposals > 500, "{proposals}");
    assert!(
        refused.is_empty(),
        "{} of {proposals} grid proposals are refused:\n{}",
        refused.len(),
        refused.join("\n")
    );
}

/// The total nearest `target_mhz` at the clock and lines of `m` (an even
/// one for interlace) gives a line rate outside 15.625 to 15.750 kHz, the
/// band of `generic_15`.
fn nearest_total_leaves_generic_15(m: &neptron_types::Modeline, target_mhz: u64) -> bool {
    let step = if m.interlace { 2 } else { 1 };
    let num = u64::from(m.pclock_hz) * 1_000 * step;
    let field = |h: u64| num / (h * u64::from(m.vtotal));
    let below = num / (u64::from(m.vtotal) * target_mhz) / step * step;
    let nearest = [below, below + step]
        .into_iter()
        .min_by_key(|&h| field(h).abs_diff(target_mhz))
        .unwrap();
    let line = u64::from(m.pclock_hz) * 1_000 / nearest;
    !(15_625_000..=15_750_000).contains(&line)
}

#[test]
fn a_winner_at_the_game_rate_is_within_half_a_step_or_one_step_at_the_band_edge() {
    let profile = preset("generic_15");
    for (model, clocks) in models() {
        let caps = caps(&clocks, true);
        for (name, source) in systems() {
            let plan = decide(&source, &PolicySettings::default(), &profile, &caps).unwrap();
            let choice = choose(&plan, |m| validate(m, &profile, &caps));
            let Some(w) = choice.winner else {
                continue;
            };
            let t = &w.proposal.timing;
            if w.considered.target.kind != RefreshKind::Exact {
                continue;
            }
            let m = &w.proposal.mode;
            if m.interlace {
                let frame = |line_mhz: u64| line_mhz * 2 / u64::from(m.vtotal);
                let game = u64::from(t.target.rate_mhz);
                if game < frame(15_625_000) || game > frame(15_750_000) {
                    assert!(t.changes_speed(), "{model} {name}: the alert of the speed");
                    continue;
                }
            }
            let step = if m.interlace { 2 } else { 1 };
            let half_step = m.field_rate_mhz() * step / (2 * u64::from(m.htotal));
            let full_step = m.field_rate_mhz() * step / u64::from(m.htotal);
            let reach = if nearest_total_leaves_generic_15(m, u64::from(t.target.rate_mhz)) {
                full_step
            } else {
                half_step
            };
            assert_eq!(
                t.speed_match_mhz,
                neptron_modeline::policy::REFRESH_MATCH_MHZ + reach,
                "{model} {name}"
            );
            let shown = u64::from(t.game_mhz) * u64::from(t.repeat());
            assert!(
                t.field_rate_mhz.abs_diff(shown) < t.speed_match_mhz,
                "{model} {name}: {} mHz against {shown} mHz",
                t.field_rate_mhz
            );
            assert!(!t.changes_speed(), "{model} {name}");
        }
    }
}

#[test]
fn every_strategy_gives_the_same_grid_mode() {
    use neptron_modeline::policy::{GameWidths, HorizontalStrategy};
    let profile = preset("generic_15");
    let caps = caps(&PI3_KHZ, false);
    let ps1 = |width| SourceGeometry {
        width,
        height: 240,
        refresh_mhz: 59_826,
        aspect_milli: 1_333,
        interlaced: false,
        rotation: neptron_types::Rotation::R0,
    };
    let widths = GameWidths::from_slice(&[256, 320, 368, 512, 640]).unwrap();
    let mut modes = Vec::new();
    for strategy in [
        HorizontalStrategy::Native,
        HorizontalStrategy::DynamicSuperWidth,
        HorizontalStrategy::FixedSuperWidth { width: 2_560 },
        HorizontalStrategy::Wide { widths },
    ] {
        let settings = PolicySettings {
            horizontal: Some(strategy),
            ..PolicySettings::default()
        };
        for width in [256, 320, 368, 512, 640] {
            let plan = decide(&ps1(width), &settings, &profile, &caps).unwrap();
            let choice = choose(&plan, |m| validate(m, &profile, &caps));
            let w = choice
                .winner
                .unwrap_or_else(|| panic!("{strategy:?} {width}: no mode"));
            assert!(
                matches!(w.proposal.console_width, ConsoleWidth::Switchres(_)),
                "no console timing in the default settings"
            );
            let m = w.proposal.mode;
            modes.push((m.pclock_hz, m.htotal, m.hactive, m.vtotal, m.vactive));
        }
    }
    // The sync and the centre come from the mode of Switchres for each
    // width and may move by a pixel; the clock, the totals and the active
    // area are one.
    assert!(modes.windows(2).all(|w| w[0] == w[1]), "{modes:?}");
}

/// Little Robin runs at 30 Hz, and `arcade_25` has one line rate,
/// 24.960 kHz. On a Pi 3 the total nearest 60 Hz at the lines of Switchres
/// lies over the band; the line search finds 415 lines and a total inside
/// the band at 60.007 Hz, within half a step: the game shows at twice its rate with
/// no speed alert.
#[test]
fn a_one_rate_band_takes_the_nearest_total_inside_it() {
    let profile = preset("arcade_25");
    let caps = caps(&PI3_KHZ, false);
    let plan = decide(
        &crate::presets::source(338, 288, 30_000),
        &PolicySettings::default(),
        &profile,
        &caps,
    )
    .unwrap();
    let choice = choose(&plan, |m| validate(m, &profile, &caps));
    let w = choice.winner.expect("a picture");
    assert_eq!(w.considered.target.rate_mhz, 60_000);
    let m = &w.proposal.mode;
    assert_eq!(m.pclock_hz, 19_200_000);
    assert_eq!((m.htotal, m.vtotal), (771, 415), "{m:?}");
    assert_eq!(m.field_rate_mhz(), 60_007);
    let half_step = m.field_rate_mhz() / u64::from(m.htotal) / 2;
    assert!(
        m.field_rate_mhz().abs_diff(60_000) <= 5 + half_step,
        "{m:?}"
    );
    assert!(!w.proposal.timing.changes_speed(), "{m:?}");
}

/// The winner of `source` with `style` on `profile` with the grid `khz`
/// and interlace on, or `None` when the validator refuses every proposal.
fn winner_on(
    profile_id: &str,
    source: SourceGeometry,
    style: PictureStyle,
    khz: &[u32],
) -> Option<neptron_types::Modeline> {
    let profile = preset(profile_id);
    let caps = caps(khz, true);
    let settings = PolicySettings {
        style,
        ..PolicySettings::default()
    };
    let plan = decide(&source, &settings, &profile, &caps).unwrap();
    let choice = choose(&plan, |m| validate(m, &profile, &caps));
    choice.winner.map(|w| w.proposal.mode)
}

/// The pixel valve sends interlace only in its frames of 525 and 625
/// lines at 15 kHz. A 512i game on `arcade_25` (24.960 kHz) gets no such
/// frame, so it shows progressive, as on an output with no interlace.
#[test]
fn an_interlaced_game_with_no_pixel_valve_frame_shows_progressive() {
    let amiga = SourceGeometry {
        interlaced: true,
        ..crate::presets::source(640, 512, 50_000)
    };
    for khz in [&PI3_KHZ[..], &PI4_KHZ[..]] {
        for style in [PictureStyle::Auto, PictureStyle::Fit, PictureStyle::Native] {
            let mode = winner_on("arcade_25", amiga, style, khz)
                .unwrap_or_else(|| panic!("{style:?}: a picture"));
            assert!(!mode.interlace, "{style:?}: {mode:?}");
        }
    }
}

/// A 384-line game at 57.524 Hz on `generic_15`: the 525-line frame
/// reaches 59.5 to 60.0 Hz only, so the fill that Switchres makes
/// interlaced is shown progressive in `auto`, and needs no Fit fallback.
#[test]
fn a_tall_game_off_the_frame_rates_fills_progressive_in_auto() {
    let bnzabros = crate::presets::source(496, 384, 57_524);
    for khz in [&PI3_KHZ[..], &PI4_KHZ[..]] {
        let mode =
            winner_on("generic_15", bnzabros, PictureStyle::Auto, khz).expect("a picture in auto");
        assert!(!mode.interlace, "{mode:?}");
    }
}

/// `pal` on a Pi 4 has no progressive mode on the grid (one line rate,
/// 288 lines at 50 Hz: no clock and total make it), only the 625-line
/// frame of the pixel valve. A turned game of 320 lines in `fit` gets that
/// frame, not no picture. The Screen type row does not offer `pal` there,
/// but the policy still gives a picture for a stored setting.
#[test]
fn a_fit_on_pal_with_no_progressive_grid_mode_takes_the_pixel_valve_frame() {
    let profile = preset("pal");
    assert!(!neptron_modeline::policy::grid_has_progressive_mode(
        &profile,
        &caps(&PI4_KHZ, true)
    ));
    let ddonpach = SourceGeometry {
        rotation: neptron_types::Rotation::R90,
        ..crate::presets::source(320, 240, 57_550)
    };
    let mode = winner_on("pal", ddonpach, PictureStyle::Fit, &PI4_KHZ).expect("a picture in fit");
    assert!(mode.interlace, "{mode:?}");
    assert_eq!(mode.vtotal, 625, "{mode:?}");
}

/// A 480i game at 57.5 Hz on `generic_15`: the 525-line frame of the
/// pixel valve reaches 59.52 to 60.00 Hz, more than 1 % away, so the game
/// shows in progressive lines. The notice names the frames of the output,
/// not a screen too short for the game.
#[test]
fn an_interlaced_game_off_the_frame_rates_names_the_frames_of_the_output() {
    let game = SourceGeometry {
        interlaced: true,
        ..crate::presets::source(640, 480, 57_500)
    };
    let profile = preset("generic_15");
    for khz in [&PI3_KHZ[..], &PI4_KHZ[..]] {
        let caps = caps(khz, true);
        let plan = decide(&game, &PolicySettings::default(), &profile, &caps).unwrap();
        let w = choose(&plan, |m| validate(m, &profile, &caps))
            .winner
            .expect("a picture");
        assert!(!w.proposal.mode.interlace, "{:?}", w.proposal.mode);
        let soft = neptron_modeline::policy::notice(&plan, w.considered).and_then(|n| n.soft);
        assert_eq!(soft, Some(SoftReason::InterlaceFramesOnly { lines: 480 }));
    }
}
