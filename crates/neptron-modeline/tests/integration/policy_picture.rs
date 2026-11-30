//! The picture position and width of the player (docs/spec/picture-position.md):
//! a CRT changes the timing of the line, keeps every game pixel at a whole
//! number of mode pixels, and stops at the limits of the preset; a TV
//! moves the picture in its fixed mode; a flat panel ignores it.

use neptron_modeline::policy::{
    GameWidths, HorizontalStrategy, PICTURE_STEPS_MAX, PictureAdjust, PictureAxis, PolicySettings,
    Proposal, decide, h_step_ps,
};
use neptron_safety::validate;
use neptron_types::{
    ActiveTime, ConsoleTiming, CrtRange, GpuCaps, Modeline, MonitorKind, MonitorProfile,
    SourceGeometry, TimingRegion, TimingRow, TvStandard,
};

use crate::presets::{all_presets, gpu_table, intel_gen9, open_caps, panel_1080, preset, source};

const PS_PER_S: i128 = 1_000_000_000_000;

fn adjust(h: i16, v: i16, width: i16) -> PictureAdjust {
    PictureAdjust { h, v, width }
}

/// The SNES: 256 pixels at 5.369 MHz, 47.68 µs.
fn snes() -> &'static ConsoleTiming {
    let rows = [TimingRow {
        region: TimingRegion::Any,
        width: Some(256),
        time: ActiveTime::DotClockHz(5_369_318),
    }];
    Box::leak(Box::new(ConsoleTiming::from_rows(&rows).unwrap()))
}

/// The Neo Geo: 304 pixels at 6 MHz, longer than the porch floors of
/// `generic_15` allow.
fn neogeo() -> &'static ConsoleTiming {
    let rows = [TimingRow {
        region: TimingRegion::Any,
        width: Some(304),
        time: ActiveTime::DotClockHz(6_000_000),
    }];
    Box::leak(Box::new(ConsoleTiming::from_rows(&rows).unwrap()))
}

fn settings(picture: PictureAdjust) -> PolicySettings {
    PolicySettings {
        picture,
        ..PolicySettings::default()
    }
}

/// The first proposal that the validator takes: the mode on the screen.
fn winner(
    game: &SourceGeometry,
    settings: &PolicySettings,
    profile: &MonitorProfile,
    caps: &GpuCaps,
) -> Option<Proposal> {
    decide(game, settings, profile, caps)
        .unwrap()
        .considered
        .into_iter()
        .filter_map(|c| c.outcome.ok())
        .find(|p| validate(&p.mode, profile, caps).is_ok())
}

fn range_of(profile: &MonitorProfile, p: &Proposal) -> CrtRange {
    match &profile.kind {
        MonitorKind::Crt { ranges } => ranges[p.source_index],
        _ => panic!("not a CRT"),
    }
}

fn active_ps(m: &Modeline) -> i128 {
    i128::from(m.hactive) * PS_PER_S / i128::from(m.pclock_hz)
}

/// The time from the sync edge to the centre of the picture.
fn centre_ps(m: &Modeline) -> i128 {
    (2 * i128::from(m.htotal - m.hsync_start) + i128::from(m.hactive)) * PS_PER_S
        / (2 * i128::from(m.pclock_hz))
}

/// The most steps the mode reaches on `axis` in the direction of `sign`.
fn reach(
    game: &SourceGeometry,
    base: &PolicySettings,
    profile: &MonitorProfile,
    axis: PictureAxis,
    sign: i16,
) -> i16 {
    let caps = intel_gen9();
    let mut most = 0;
    for n in 1..=PICTURE_STEPS_MAX {
        let picture = PictureAdjust::ZERO.with(axis, sign * n);
        let s = PolicySettings { picture, ..*base };
        let Some(p) = winner(game, &s, profile, &caps) else {
            break;
        };
        if p.picture.at_limit(axis) {
            break;
        }
        most = n;
    }
    most
}

/// The limits of the spec table: a SNES game (256x224 at 60.099 Hz), with
/// and without its console timing, on the three presets of the spec.
#[test]
fn the_limits_of_the_spec_table() {
    let game = source(256, 224, 60_099);
    let console = PolicySettings {
        console: Some(snes()),
        ..PolicySettings::default()
    };
    let plain = PolicySettings::default();
    let cases: [(&str, &PolicySettings, [i16; 6]); 5] = [
        ("generic_15", &console, [6, 4, 8, 9, 11, 20]),
        ("arcade_15", &console, [7, 4, 8, 9, 11, 20]),
        ("generic_15", &plain, [3, 1, 8, 9, 4, 20]),
        ("arcade_15", &plain, [3, 1, 8, 9, 4, 20]),
        ("pc_31_120", &plain, [3, 1, 20, 20, 3, 20]),
    ];
    let mut got_all = Vec::new();
    for (id, base, _) in &cases {
        let profile = preset(id);
        let got = [
            reach(&game, base, &profile, PictureAxis::H, -1),
            reach(&game, base, &profile, PictureAxis::H, 1),
            reach(&game, base, &profile, PictureAxis::V, 1),
            reach(&game, base, &profile, PictureAxis::V, -1),
            reach(&game, base, &profile, PictureAxis::Width, 1),
            reach(&game, base, &profile, PictureAxis::Width, -1),
        ];
        got_all.push(format!("{id} console={}: {got:?}", base.console.is_some()));
    }
    let want: Vec<String> = cases
        .iter()
        .map(|(id, base, want)| format!("{id} console={}: {want:?}", base.console.is_some()))
        .collect();
    assert_eq!(
        got_all, want,
        "left: measured; order: left, right, down, up, wider, narrower"
    );
}

/// A width step keeps the centre of the picture and the active pixels; a
/// position step keeps the width; a vertical step keeps the line.
#[test]
fn each_axis_changes_only_itself() {
    let caps = intel_gen9();
    let game = source(256, 224, 60_099);
    for id in ["generic_15", "arcade_15", "pc_31_120"] {
        let profile = preset(id);
        let base = PolicySettings {
            console: Some(snes()),
            ..PolicySettings::default()
        };
        let zero = winner(&game, &base, &profile, &caps).unwrap();
        let step = i128::from(h_step_ps(&range_of(&profile, &zero)));
        let pixel = PS_PER_S / i128::from(zero.mode.pclock_hz);
        let s = |picture| PolicySettings { picture, ..base };

        let narrower = winner(&game, &s(adjust(0, 0, -4)), &profile, &caps).unwrap();
        let m = narrower.mode;
        assert_eq!(
            (m.hactive, m.vactive),
            (zero.mode.hactive, zero.mode.vactive)
        );
        assert!(
            (active_ps(&m) - (active_ps(&zero.mode) - 4 * step)).abs() <= step / 2,
            "{id}: {m:?}"
        );
        assert!(
            (centre_ps(&m) - centre_ps(&zero.mode)).abs() <= 2 * pixel,
            "{id}"
        );
        assert_eq!(narrower.picture.got, adjust(0, 0, -4));
        assert_eq!(
            narrower.placement, zero.placement,
            "{id}: the game keeps its pixels"
        );

        let left = winner(&game, &s(adjust(-1, 0, 0)), &profile, &caps).unwrap();
        let m = left.mode;
        assert!(
            (active_ps(&m) - active_ps(&zero.mode)).abs() <= pixel,
            "{id}"
        );
        assert!(
            (centre_ps(&m) - (centre_ps(&zero.mode) - step)).abs() <= step / 2,
            "{id}: {m:?}"
        );
        assert_eq!(left.picture.got, adjust(-1, 0, 0), "{id}");

        let down = winner(&game, &s(adjust(0, 2, 0)), &profile, &caps).unwrap();
        let m = down.mode;
        assert_eq!(
            (m.pclock_hz, m.htotal, m.hsync_start, m.vtotal),
            (
                zero.mode.pclock_hz,
                zero.mode.htotal,
                zero.mode.hsync_start,
                zero.mode.vtotal
            )
        );
        assert_eq!(m.vsync_start + 2, zero.mode.vsync_start, "{id}");
    }
}

/// The sum is clamped to the mode, never refused: a sum past every limit
/// still gives the mode of the game, at the limits.
#[test]
fn a_sum_past_the_limits_is_clamped_not_refused() {
    let caps = intel_gen9();
    let game = source(256, 224, 60_099);
    for profile in all_presets() {
        let zero = winner(&game, &PolicySettings::default(), &profile, &caps);
        for picture in [
            adjust(20, 20, 20),
            adjust(-20, -20, -20),
            adjust(20, -20, 20),
        ] {
            let got = winner(&game, &settings(picture), &profile, &caps);
            assert_eq!(got.is_some(), zero.is_some(), "{}", profile.id);
            if let (Some(got), Some(zero)) = (got, zero) {
                // The dynamic super width may take another whole multiple at
                // another clock: the game stays pixel exact.
                if got.mode.hactive != zero.mode.hactive {
                    assert_eq!(got.mode.hactive % game.width, 0, "{}", profile.id);
                    assert_eq!(zero.mode.hactive % game.width, 0, "{}", profile.id);
                }
                assert_eq!(
                    got.placement.scale.x.is_some(),
                    zero.placement.scale.x.is_some(),
                    "{}",
                    profile.id
                );
                assert_eq!(got.mode.vactive, zero.mode.vactive, "{}", profile.id);
                assert_eq!(got.picture.asked, picture);
            }
        }
    }
}

/// The Neo Geo is at the floors of `generic_15` already: a wider step is
/// at the limit, a narrower one gives the time.
#[test]
fn a_console_at_the_floors_gets_no_wider() {
    let caps = intel_gen9();
    let game = source(304, 224, 59_185);
    let profile = preset("generic_15");
    let base = PolicySettings {
        console: Some(neogeo()),
        ..PolicySettings::default()
    };
    let wider = winner(
        &game,
        &settings(adjust(0, 0, 1)).with(base),
        &profile,
        &caps,
    )
    .unwrap();
    assert!(wider.picture.at_limit(PictureAxis::Width));
    let narrower = winner(
        &game,
        &settings(adjust(0, 0, -1)).with(base),
        &profile,
        &caps,
    )
    .unwrap();
    assert_eq!(narrower.picture.got.width, -1);
}

/// The wide mode keeps its width and its factors.
#[test]
fn a_wide_mode_keeps_its_width() {
    let caps = intel_gen9();
    let game = source(256, 224, 60_099);
    let profile = preset("generic_15");
    let base = PolicySettings {
        horizontal: Some(HorizontalStrategy::Wide {
            widths: GameWidths::from_slice(&[256, 512]).unwrap(),
        }),
        console: Some(snes()),
        ..PolicySettings::default()
    };
    let zero = winner(&game, &base, &profile, &caps).unwrap();
    let got = winner(
        &game,
        &PolicySettings {
            picture: adjust(2, 1, 3),
            ..base
        },
        &profile,
        &caps,
    )
    .unwrap();
    assert_eq!(got.mode.hactive, zero.mode.hactive);
    assert_eq!(got.placement, zero.placement);
    assert_eq!(got.picture.got, adjust(2, 1, 3));
}

/// An interlaced mode moves by one scan line, two units of the mode.
#[test]
fn an_interlaced_mode_moves_by_whole_scan_lines() {
    let game = SourceGeometry {
        interlaced: true,
        ..source(640, 480, 59_940)
    };
    let caps = open_caps();
    let profile = preset("generic_15");
    let zero = winner(&game, &PolicySettings::default(), &profile, &caps).unwrap();
    assert!(zero.mode.interlace, "{zero:?}");
    let down = winner(&game, &settings(adjust(0, 1, 0)), &profile, &caps).unwrap();
    assert_eq!(down.mode.vsync_start + 2, zero.mode.vsync_start);
    assert_eq!(down.picture.got.v, 1);
}

/// A TV moves the picture in its fixed mode and has no width; a flat panel
/// has no adjustment.
#[test]
fn a_tv_moves_the_placement_and_a_panel_ignores_it() {
    let game = source(256, 224, 60_099);
    let tv = TvStandard::Ntsc.profile();
    let caps = gpu_table()
        .into_iter()
        .find(|(id, _)| id == "pi_vc4_composite")
        .map(|(_, caps)| caps)
        .unwrap();
    let zero = winner(&game, &PolicySettings::default(), &tv, &caps).unwrap();
    let got = winner(&game, &settings(adjust(2, 1, 5)), &tv, &caps).unwrap();
    assert_eq!(got.mode, zero.mode);
    assert_eq!(got.placement.dest.x, zero.placement.dest.x + 8);
    assert_eq!(got.placement.dest.y, zero.placement.dest.y + 1);
    assert_eq!(got.placement.dest.w, zero.placement.dest.w);
    assert_eq!(got.picture.asked, adjust(2, 1, 0));
    assert_eq!(got.picture.got, adjust(2, 1, 0));

    let caps = intel_gen9();
    let panel = panel_1080();
    let zero = winner(&game, &PolicySettings::default(), &panel, &caps).unwrap();
    let got = winner(&game, &settings(adjust(2, 1, 5)), &panel, &caps).unwrap();
    assert_eq!(got, zero);
}

/// Every adjusted mode the policy gives on every CRT preset passes the
/// validator wherever the mode with no adjustment passes. Fixed seed.
#[test]
fn every_adjusted_mode_passes_the_validator() {
    let caps = intel_gen9();
    let mut seed: u64 = 0x5308_2026;
    let mut next = |n: i16| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let span = u64::try_from(2 * n + 1).unwrap();
        i16::try_from((seed >> 33) % span).unwrap() - n
    };
    let games = [
        (source(256, 224, 60_099), Some(snes())),
        (source(320, 224, 59_922), None),
        (source(304, 224, 59_185), Some(neogeo())),
        (source(384, 224, 59_637), None),
        (
            SourceGeometry {
                interlaced: true,
                ..source(640, 480, 59_940)
            },
            None,
        ),
        (source(256, 240, 50_007), None),
    ];
    let mut checked = 0;
    for profile in all_presets() {
        for (game, console) in &games {
            let base = PolicySettings {
                console: *console,
                ..PolicySettings::default()
            };
            let zero = decide(game, &base, &profile, &caps).unwrap().considered;
            for _ in 0..6 {
                let picture = adjust(next(20), next(20), next(20));
                let s = PolicySettings { picture, ..base };
                let plan = decide(game, &s, &profile, &caps).unwrap();
                for (i, c) in plan.considered.into_iter().enumerate() {
                    let Ok(p) = c.outcome else { continue };
                    let Some(Ok(z)) = zero
                        .get(i)
                        .filter(|z| z.rung == c.rung && z.target == c.target)
                        .map(|z| z.outcome.as_ref())
                    else {
                        continue;
                    };
                    if z.mode.hactive != p.mode.hactive {
                        continue;
                    }
                    if validate(&z.mode, &profile, &caps).is_err() {
                        continue;
                    }
                    assert!(
                        validate(&p.mode, &profile, &caps).is_ok(),
                        "{} {game:?} {picture:?} #{i}: {:?} from {:?}: {:?}",
                        profile.id,
                        p.mode,
                        z.mode,
                        validate(&p.mode, &profile, &caps).err()
                    );
                    assert!(p.mode.pclock_is_whole_khz());
                    assert_eq!(p.placement, z.placement, "{}", profile.id);
                    checked += 1;
                }
            }
        }
    }
    assert!(checked > 1_000, "{checked}");
}

trait With {
    fn with(self, base: PolicySettings) -> PolicySettings;
}

impl With for PolicySettings {
    fn with(self, base: PolicySettings) -> PolicySettings {
        PolicySettings {
            picture: self.picture,
            ..base
        }
    }
}
