//! The width of the real console on a 15 kHz CRT
//! (docs/spec/console-line-width.md): the policy gives the picture the
//! active time of `data/timing`, keeps the centre and the rates of
//! Switchres, stops at the porch floors of the preset, and keeps the mode
//! of Switchres with a reason where the rule does not apply.

use std::path::Path;

use neptron_modeline::policy::{
    CableSignal, ConsoleWidth, GameWidths, HorizontalStrategy, PolicySettings, Proposal,
    SwitchresReason, VGA_LINE_RATE_MHZ, cable_signal, decide,
};
use neptron_safety::validate;
use neptron_types::{
    ActiveTime, ConsoleTiming, CrtRange, GpuCaps, Modeline, MonitorKind, MonitorProfile, Rotation,
    SourceGeometry, TimingRegion, TimingRow,
};

use crate::presets::{all_presets, gpu_table, intel_gen9, preset, source};

/// The 15 kHz rows of `data/timing/<id>.toml`, read as the product reads
/// them.
fn timing(id: &str) -> ConsoleTiming {
    timing_on(id, "15khz")
}

/// The rows of `output` (`15khz`, the default of a row, or `31khz`) of
/// `data/timing/<id>.toml`.
fn timing_on(id: &str, output: &str) -> ConsoleTiming {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../data/timing/{id}.toml"));
    let text = std::fs::read_to_string(&path).unwrap();
    let file: toml::Value = toml::from_str(&text).unwrap();
    let mut rows = Vec::new();
    for row in file["active"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row.get("output").map_or("15khz", |o| o.as_str().unwrap()) == output)
    {
        let region = match row["region"].as_str().unwrap() {
            "ntsc" => TimingRegion::Ntsc,
            "pal" => TimingRegion::Pal,
            _ => TimingRegion::Any,
        };
        let time = match (row.get("dot_clock_hz"), row.get("active_ns")) {
            (Some(hz), None) => {
                ActiveTime::DotClockHz(u32::try_from(hz.as_integer().unwrap()).unwrap())
            }
            (None, Some(ns)) => ActiveTime::Ns(u32::try_from(ns.as_integer().unwrap()).unwrap()),
            _ => panic!("{id}: one time per row"),
        };
        let widths: Vec<Option<u16>> = match row.get("widths") {
            Some(w) => w
                .as_array()
                .unwrap()
                .iter()
                .map(|w| Some(u16::try_from(w.as_integer().unwrap()).unwrap()))
                .collect(),
            None => vec![None],
        };
        for width in widths {
            rows.push(TimingRow {
                region,
                width,
                time,
            });
        }
    }
    ConsoleTiming::from_rows(&rows).unwrap()
}

fn with(console: ConsoleTiming, widths: &[u16]) -> PolicySettings {
    PolicySettings {
        // The product keeps one timing for the whole process.
        console: Some(Box::leak(Box::new(console))),
        horizontal: (widths.len() >= 2).then(|| HorizontalStrategy::Wide {
            widths: GameWidths::from_slice(widths).unwrap(),
        }),
        ..PolicySettings::default()
    }
}

fn without(settings: &PolicySettings) -> PolicySettings {
    PolicySettings {
        console: None,
        ..*settings
    }
}

fn caps(id: &str) -> GpuCaps {
    gpu_table()
        .into_iter()
        .find(|(gpu, _)| gpu == id)
        .map(|(_, caps)| caps)
        .unwrap()
}

fn proposals(
    game: &SourceGeometry,
    settings: &PolicySettings,
    profile: &MonitorProfile,
    caps: &GpuCaps,
) -> Vec<Proposal> {
    decide(game, settings, profile, caps)
        .unwrap()
        .considered
        .into_iter()
        .filter_map(|c| c.outcome.ok())
        .collect()
}

fn ranges(profile: &MonitorProfile) -> &[CrtRange] {
    match &profile.kind {
        MonitorKind::Crt { ranges } => ranges,
        _ => &[],
    }
}

fn ps(pixels: u16, mode: &Modeline) -> u64 {
    u64::from(pixels) * 1_000_000_000_000 / u64::from(mode.pclock_hz)
}

/// Twice the time from the leading edge of the sync to the centre of the
/// picture, in picoseconds.
fn centre2_ps(m: &Modeline) -> u64 {
    (2 * u64::from(m.htotal - m.hsync_start) + u64::from(m.hactive)) * 1_000_000_000_000
        / u64::from(m.pclock_hz)
}

/// The proposal of the plan with no timing that the console proposal
/// replaces: the same range, size and scan.
fn twin<'a>(p: &Proposal, today: &'a [Proposal]) -> Option<&'a Proposal> {
    today.iter().find(|t| {
        t.source_index == p.source_index
            && t.timing.target == p.timing.target
            && (
                t.mode.hactive,
                t.mode.vactive,
                t.mode.vtotal,
                t.mode.interlace,
            ) == (
                p.mode.hactive,
                p.mode.vactive,
                p.mode.vtotal,
                p.mode.interlace,
            )
    })
}

/// The games of each file: each width at 224 lines, at 60 Hz and at
/// 50 Hz where a PAL row exists, with the widths of the system in play.
/// A timing file, its frame widths, the widths of the system in play and
/// its game rates.
type System = (&'static str, &'static [u16], &'static [u16], &'static [u32]);

fn games() -> Vec<(&'static str, &'static [u16], SourceGeometry)> {
    let mut out = Vec::new();
    let systems: [System; 6] = [
        ("nes", &[256], &[], &[60_099, 50_007]),
        ("snes", &[256, 512], &[256, 512], &[60_099, 50_007]),
        ("megadrive", &[320, 256], &[320, 256], &[59_922, 49_701]),
        (
            "playstation",
            &[320, 256, 640, 512, 368],
            &[320, 256, 640, 512, 368],
            &[59_826, 49_761],
        ),
        ("neogeo", &[304, 320], &[], &[59_185]),
        ("cps", &[384], &[], &[59_637]),
    ];
    for (id, frames, widths, rates) in systems {
        for &width in frames {
            for &rate in rates {
                out.push((id, widths, source(width, 224, rate)));
            }
        }
    }
    out
}

fn fifteen_khz(profile: &MonitorProfile) -> bool {
    ranges(profile).iter().any(|r| r.h_max_mhz < 20_000_000)
}

/// Every game of every file on every 15 kHz preset, on the PC and on the
/// Raspberry Pi: each corrected proposal passes the validator wherever the
/// mode of Switchres passes, keeps the porch floors, the sync, the centre,
/// the vertical timing and the field rate of Switchres, and has the
/// console's active time within one pixel and 0.1 %, or the longest time
/// the floors allow.
#[test]
fn every_corrected_mode_keeps_the_rules_of_the_mode_it_replaces() {
    let mut corrected = 0;
    let mut clamped = 0;
    let mut centred = 0;
    for profile in all_presets().iter().filter(|p| fifteen_khz(p)) {
        for gpu in ["intel_gen9", "pi5_rp1_dpi"] {
            let caps = caps(gpu);
            for (id, widths, game) in games() {
                let settings = with(timing(id), widths);
                let today = proposals(&game, &without(&settings), profile, &caps);
                for p in proposals(&game, &settings, profile, &caps) {
                    let case = format!(
                        "{} {gpu} {id} {}@{}: {:?}",
                        profile.id, game.width, game.refresh_mhz, p.mode
                    );
                    let (target, active) = match p.console_width {
                        ConsoleWidth::Console {
                            target_ps,
                            active_ps,
                        } => {
                            // One pixel of the line: a narrow native mode
                            // keeps the exact field rate before the width.
                            // A range of one field rate takes that rate
                            // only, so a narrow mode there is within the
                            // 1 % of the screen gate.
                            let single = ranges(profile)
                                .get(p.source_index)
                                .is_some_and(|r| r.v_min_mhz == r.v_max_mhz);
                            let bound = if single {
                                target_ps / 100
                            } else {
                                target_ps / 1_000 + ps(1, &p.mode)
                            };
                            assert!(active_ps.abs_diff(target_ps) <= bound, "{case}");
                            corrected += 1;
                            (target_ps, active_ps)
                        }
                        ConsoleWidth::Clamped {
                            target_ps,
                            active_ps,
                        } => {
                            assert!(active_ps < target_ps, "{case}");
                            clamped += 1;
                            (target_ps, active_ps)
                        }
                        ConsoleWidth::Switchres(_) => continue,
                    };
                    assert_eq!(active, ps(p.mode.hactive, &p.mode), "{case}");
                    assert!(target > 0);
                    assert!(p.mode.pclock_is_whole_khz(), "{case}");
                    let range = &ranges(profile)[p.source_index];
                    let floor = |ns: u32| u64::from(ns) * 900;
                    let m = &p.mode;
                    assert!(
                        ps(m.hsync_start - m.hactive, m) >= floor(range.h_front_porch_ns),
                        "{case}"
                    );
                    assert!(
                        ps(m.htotal - m.hsync_end, m) >= floor(range.h_back_porch_ns),
                        "{case}"
                    );
                    let Some(t) = twin(&p, &today) else { continue };
                    if validate(&t.mode, profile, &caps).is_ok() {
                        assert!(validate(&p.mode, profile, &caps).is_ok(), "{case}");
                    }
                    let one = ps(1, m).max(ps(1, &t.mode));
                    assert!(
                        ps(m.hsync_end - m.hsync_start, m)
                            .abs_diff(ps(t.mode.hsync_end - t.mode.hsync_start, &t.mode))
                            <= one,
                        "{case}"
                    );
                    assert_eq!(
                        (m.vsync_start, m.vsync_end),
                        (t.mode.vsync_start, t.mode.vsync_end),
                        "{case}"
                    );
                    assert!(
                        m.field_rate_mhz().abs_diff(t.mode.field_rate_mhz()) < 5,
                        "{case}"
                    );
                    // A porch at its floor moves the picture by the least
                    // amount; every other corrected mode keeps the centre.
                    let at_floor = ps(m.hsync_start - m.hactive, m)
                        < floor(range.h_front_porch_ns) + one
                        || ps(m.htotal - m.hsync_end, m) < floor(range.h_back_porch_ns) + one;
                    if matches!(p.console_width, ConsoleWidth::Console { .. }) && !at_floor {
                        centred += 1;
                        assert!(
                            centre2_ps(m).abs_diff(centre2_ps(&t.mode)) <= 2 * one,
                            "{case}: centre moved from {:?}",
                            t.mode
                        );
                    }
                }
            }
        }
    }
    assert!(corrected > 1_000, "{corrected}");
    assert!(clamped > 10, "{clamped}");
    assert!(centred * 4 > corrected * 3, "{centred} of {corrected}");
}

/// A Mega Drive game on `generic_15` with the PC: one 1280-pixel mode for
/// H40 and H32 with the 47.68 µs of the console, the centre of Switchres,
/// and 26.85 MHz above the floor of the GPU.
#[test]
fn a_mega_drive_on_generic_15_gets_47_68_us_in_its_wide_mode() {
    let profile = preset("generic_15");
    let settings = with(timing("megadrive"), &[320, 256]);
    let h40 = proposals(
        &source(320, 224, 59_922),
        &settings,
        &profile,
        &intel_gen9(),
    );
    let h32 = proposals(
        &source(256, 224, 59_922),
        &settings,
        &profile,
        &intel_gen9(),
    );
    let (a, b) = (h40[0], h32[0]);
    assert_eq!(a.mode, b.mode);
    assert_eq!(a.mode.hactive, 1_280);
    let ConsoleWidth::Console {
        target_ps,
        active_ps,
    } = a.console_width
    else {
        panic!("{:?}", a.console_width);
    };
    assert_eq!(target_ps / 10_000, 4_767);
    assert!(active_ps.abs_diff(target_ps) < 20_000, "{active_ps}");
    assert!(
        a.mode.pclock_hz > 26_800_000 && a.mode.pclock_hz < 26_900_000,
        "{:?}",
        a.mode
    );
    let today = proposals(
        &source(320, 224, 59_922),
        &without(&settings),
        &profile,
        &intel_gen9(),
    );
    assert!(centre2_ps(&a.mode).abs_diff(centre2_ps(&today[0].mode)) <= 2 * ps(1, &a.mode));
    // 48.9 µs before: the porches of the preset set the width.
    assert!(ps(today[0].mode.hactive, &today[0].mode) > 48_800_000);
}

/// A Neo Geo game on `generic_15` gets the longest active time that the
/// porch floors allow, 50.07 µs of the 50.67 µs of the board.
#[test]
fn a_neo_geo_stops_at_the_limit_of_the_preset() {
    let profile = preset("generic_15");
    let settings = PolicySettings {
        arcade: true,
        ..with(timing("neogeo"), &[])
    };
    let p = proposals(
        &source(304, 224, 59_185),
        &settings,
        &profile,
        &intel_gen9(),
    )[0];
    let ConsoleWidth::Clamped {
        target_ps,
        active_ps,
    } = p.console_width
    else {
        panic!("{:?}", p.console_width);
    };
    assert_eq!(target_ps, 50_666_666);
    assert!((50_000_000..50_100_000).contains(&active_ps), "{active_ps}");
    assert!(validate(&p.mode, &profile, &intel_gen9()).is_ok());
    // On the `ntsc` RGB preset the blank is short: the board's own time.
    let ntsc = preset("ntsc");
    let p = proposals(&source(304, 224, 59_185), &settings, &ntsc, &intel_gen9())[0];
    assert!(
        matches!(p.console_width, ConsoleWidth::Console { .. }),
        "{:?}",
        p.console_width
    );
}

/// The mode of Switchres stays, with its reason, where the rule does not
/// apply: equal, field for field, to the plan with no timing.
#[test]
fn the_mode_of_switchres_stays_with_its_reason() {
    let md = timing("megadrive");
    let cases: [(&str, SourceGeometry, &str, SwitchresReason); 4] = [
        // The 348-pixel frame of the overscan option of the core.
        (
            "megadrive 348",
            source(348, 224, 59_922),
            "generic_15",
            SwitchresReason::NoRow,
        ),
        // A 31 kHz monitor.
        (
            "megadrive 320",
            source(320, 224, 59_922),
            "pc_31_120",
            SwitchresReason::NotFifteenKhz,
        ),
        // A turned frame: the line of the mode is a column of the frame.
        (
            "megadrive turned",
            SourceGeometry {
                rotation: Rotation::R90,
                ..source(320, 224, 59_922)
            },
            "generic_15",
            SwitchresReason::Turned,
        ),
        (
            "megadrive 25 kHz",
            source(320, 224, 59_922),
            "arcade_25",
            SwitchresReason::NotFifteenKhz,
        ),
    ];
    for (name, game, id, reason) in cases {
        let profile = preset(id);
        let settings = with(md, &[]);
        let got = proposals(&game, &settings, &profile, &intel_gen9());
        let today = proposals(&game, &without(&settings), &profile, &intel_gen9());
        assert!(!got.is_empty(), "{name}");
        assert_eq!(got.len(), today.len(), "{name}");
        for (g, t) in got.iter().zip(&today) {
            assert_eq!(g.mode, t.mode, "{name}");
        }
        assert!(
            got.iter()
                .any(|p| p.console_width == ConsoleWidth::Switchres(reason)),
            "{name}: {:?}",
            got.iter().map(|p| p.console_width).collect::<Vec<_>>()
        );
    }
    // No timing at all.
    let rtype = proposals(
        &source(384, 256, 55_000),
        &PolicySettings::default(),
        &preset("generic_15"),
        &intel_gen9(),
    );
    assert!(
        rtype
            .iter()
            .all(|p| p.console_width == ConsoleWidth::Switchres(SwitchresReason::NoTiming))
    );
}

/// On a range of one field rate the corrected mode keeps that rate to the
/// millihertz.
#[test]
fn the_ntsc_preset_keeps_its_one_field_rate() {
    let profile = preset("ntsc");
    let settings = with(timing("megadrive"), &[320, 256]);
    let p = proposals(
        &source(320, 224, 59_922),
        &settings,
        &profile,
        &intel_gen9(),
    )[0];
    assert!(
        matches!(p.console_width, ConsoleWidth::Console { .. }),
        "{:?}",
        p.console_width
    );
    assert_eq!(p.mode.field_rate_mhz(), 59_940);
}

/// The Dreamcast with both outputs, as the launch gives it.
fn dreamcast() -> PolicySettings {
    PolicySettings {
        console_31khz: Some(Box::leak(Box::new(timing_on("dreamcast", "31khz")))),
        ..with(timing("dreamcast"), &[])
    }
}

fn without_31khz(settings: &PolicySettings) -> PolicySettings {
    PolicySettings {
        console_31khz: None,
        ..*settings
    }
}

/// The Dreamcast games: 640x480 progressive (VGA cable) and interlaced
/// (TV cable), and the 320x240 game.
fn dreamcast_games() -> [SourceGeometry; 3] {
    [
        source(640, 480, 59_944),
        SourceGeometry {
            interlaced: true,
            ..source(640, 480, 59_944)
        },
        source(320, 240, 59_830),
    ]
}

/// 640 clocks of 27 MHz, in picoseconds.
const VGA_ACTIVE_PS: u64 = 23_703_703;

fn holds_vga_line(range: &CrtRange) -> bool {
    (range.h_min_mhz..=range.h_max_mhz).contains(&31_468_531)
}

/// A Dreamcast 480p game on each 31 kHz monitor gets the line of the
/// console's VGA output: about 858 clocks of 27 MHz, 640 of them active,
/// at the line and field rate of Switchres, and the validator takes it.
#[test]
fn a_dreamcast_on_a_31_khz_monitor_gets_the_line_of_its_vga_output() {
    let caps = intel_gen9();
    for id in ["arcade_31", "pc_31_120", "arcade_15_25_31", "d9800"] {
        let profile = preset(id);
        for game in [source(640, 480, 59_944), source(320, 240, 59_830)] {
            let got = proposals(&game, &dreamcast(), &profile, &caps);
            let today = proposals(&game, &without_31khz(&dreamcast()), &profile, &caps);
            let p = got
                .iter()
                .find(|p| (31_200_000..31_700_000).contains(&p.mode.line_rate_mhz()))
                .unwrap_or_else(|| panic!("{id} {}: no 31 kHz proposal", game.width));
            let case = format!("{id} {}: {:?}", game.width, p.mode);
            let ConsoleWidth::Console {
                target_ps,
                active_ps,
            } = p.console_width
            else {
                panic!("{case}: {:?}", p.console_width);
            };
            assert_eq!(target_ps, VGA_ACTIVE_PS, "{case}");
            assert!(
                active_ps.abs_diff(target_ps) <= target_ps / 1_000 + ps(1, &p.mode),
                "{case}"
            );
            assert!(validate(&p.mode, &profile, &caps).is_ok(), "{case}");
            let t = twin(p, &today).unwrap();
            assert_eq!(
                t.console_width,
                ConsoleWidth::Switchres(SwitchresReason::NotFifteenKhz)
            );
            assert!(
                p.mode.line_rate_mhz().abs_diff(t.mode.line_rate_mhz()) < 10_000,
                "{case}"
            );
            assert!(
                p.mode.field_rate_mhz().abs_diff(t.mode.field_rate_mhz()) < 5,
                "{case}"
            );
            // The VGA line of the console: 858 clocks of 27 MHz for 640
            // active pixels, and the same time at the width of the mode.
            let total_ps = ps(p.mode.htotal, &p.mode);
            assert!(total_ps.abs_diff(31_777_777) < 120_000, "{case}");
        }
    }
}

/// Every Dreamcast game on every preset, on the PC and on the Raspberry
/// Pi: a mode with the 31 kHz rows is only made on a range that holds the
/// VGA line, keeps the range, the porch floors, the sync, the line rate
/// and the field rate of the mode it replaces, and passes the validator
/// wherever that mode passes. Off the VGA line the mode is the mode of
/// today.
#[test]
fn the_31_khz_rows_never_leave_the_mode_of_the_range() {
    let mut vga = 0;
    for profile in all_presets() {
        for gpu in ["intel_gen9", "pi5_rp1_dpi"] {
            let caps = caps(gpu);
            for game in dreamcast_games() {
                let got = proposals(&game, &dreamcast(), &profile, &caps);
                let today = proposals(&game, &without_31khz(&dreamcast()), &profile, &caps);
                assert_eq!(got.len(), today.len(), "{} {gpu}", profile.id);
                for (p, same_place) in got.iter().zip(&today) {
                    let case = format!("{} {gpu} {game:?}: {:?}", profile.id, p.mode);
                    let line = p.mode.line_rate_mhz();
                    let range = ranges(&profile).get(p.source_index);
                    let at_vga = (31_200_000..31_700_000).contains(&line)
                        && range.is_some_and(holds_vga_line);
                    if !at_vga {
                        assert_eq!(p.mode, same_place.mode, "{case}");
                        assert_eq!(p.console_width, same_place.console_width, "{case}");
                        continue;
                    }
                    // The console's clock can lift a narrower width over
                    // the floor of the GPU, so the twin is the mode of
                    // Switchres of the same width.
                    let Some(t) = twin(p, &today) else {
                        assert!(validate(&p.mode, &profile, &caps).is_ok(), "{case}");
                        continue;
                    };
                    if p.mode == t.mode {
                        continue;
                    }
                    vga += 1;
                    assert!(
                        matches!(
                            p.console_width,
                            ConsoleWidth::Console { .. } | ConsoleWidth::Clamped { .. }
                        ),
                        "{case}: {:?}",
                        p.console_width
                    );
                    if validate(&t.mode, &profile, &caps).is_ok() {
                        assert!(validate(&p.mode, &profile, &caps).is_ok(), "{case}");
                    }
                    let m = &p.mode;
                    let range = range.unwrap();
                    let floor = |ns: u32| u64::from(ns) * 900;
                    assert!(ps(m.hsync_start - m.hactive, m) >= floor(range.h_front_porch_ns));
                    assert!(ps(m.htotal - m.hsync_end, m) >= floor(range.h_back_porch_ns));
                    let one = ps(1, m).max(ps(1, &t.mode));
                    assert!(
                        ps(m.hsync_end - m.hsync_start, m)
                            .abs_diff(ps(t.mode.hsync_end - t.mode.hsync_start, &t.mode))
                            <= one,
                        "{case}"
                    );
                    assert_eq!(
                        (
                            m.hactive,
                            m.vactive,
                            m.vtotal,
                            m.vsync_start,
                            m.vsync_end,
                            m.interlace
                        ),
                        (
                            t.mode.hactive,
                            t.mode.vactive,
                            t.mode.vtotal,
                            t.mode.vsync_start,
                            t.mode.vsync_end,
                            t.mode.interlace
                        ),
                        "{case}"
                    );
                    assert!(
                        m.field_rate_mhz().abs_diff(t.mode.field_rate_mhz()) < 5,
                        "{case}"
                    );
                    assert!(m.line_rate_mhz().abs_diff(line) < 10_000, "{case}");
                }
            }
        }
    }
    assert!(vga > 10, "{vga}");
}

/// On a 25 kHz and on a 31 kHz monitor, each mode that the 31 kHz rows do
/// not change keeps the mode of Switchres with a fixed reason: a game with
/// no timing `NoTiming`, a turned game with timing `Turned` (with 31 kHz
/// rows too), and a console with 15 kHz rows only `NotFifteenKhz` (or
/// `Turned` for a shape with a border). Each mode is the mode of the plan
/// with no timing, in the same order.
#[test]
fn a_mode_off_the_vga_line_keeps_the_mode_of_switchres_with_its_reason() {
    let md = with(timing("megadrive"), &[]);
    let turned = |game: SourceGeometry| SourceGeometry {
        rotation: Rotation::R90,
        ..game
    };
    let cases: [(&str, SourceGeometry, PolicySettings, SwitchresReason); 4] = [
        (
            "no timing",
            source(320, 224, 59_922),
            PolicySettings::default(),
            SwitchresReason::NoTiming,
        ),
        (
            "megadrive turned",
            turned(source(320, 224, 59_922)),
            md,
            SwitchresReason::Turned,
        ),
        (
            "dreamcast turned",
            turned(source(640, 480, 59_944)),
            dreamcast(),
            SwitchresReason::Turned,
        ),
        (
            "megadrive, 15 kHz rows only",
            source(320, 224, 59_922),
            md,
            SwitchresReason::NotFifteenKhz,
        ),
    ];
    for id in ["arcade_25", "arcade_31", "pc_31_120"] {
        let profile = preset(id);
        for (name, game, settings, reason) in &cases {
            let case = format!("{id} {name}");
            let got = proposals(game, settings, &profile, &intel_gen9());
            let no_timing = PolicySettings {
                console: None,
                console_31khz: None,
                ..*settings
            };
            let switchres = proposals(game, &no_timing, &profile, &intel_gen9());
            assert!(!got.is_empty(), "{case}");
            assert_eq!(got.len(), switchres.len(), "{case}");
            let mut found = false;
            for (g, t) in got.iter().zip(&switchres) {
                assert_eq!(g.mode, t.mode, "{case}");
                if g.mode.line_rate_mhz() < 20_000_000 {
                    continue;
                }
                let ConsoleWidth::Switchres(got_reason) = g.console_width else {
                    panic!("{case}: {:?}", g.console_width);
                };
                // A shape wider than the frame (a border) does not map the
                // frame alone: `Turned`, before the line is read.
                let border = *reason == SwitchresReason::NotFifteenKhz
                    && got_reason == SwitchresReason::Turned;
                assert!(got_reason == *reason || border, "{case}: {got_reason:?}");
                found |= got_reason == *reason;
            }
            assert!(found, "{case}: no mode with {reason:?}");
        }
    }
}

/// The VGA line is the console's: 858 clocks of 27 MHz. The cable that
/// each preset gets is the cable of the line of 31.469 kHz in whole Hz
/// that it had before.
#[test]
fn the_vga_line_is_the_console_line_and_keeps_the_cable_of_each_preset() {
    assert_eq!(VGA_LINE_RATE_MHZ, 27_000_000 * 1_000 / 858);
    for profile in all_presets() {
        let before = match &profile.kind {
            MonitorKind::FlatPanel { .. } => CableSignal::Vga,
            MonitorKind::Tv { .. } => CableSignal::Interlaced,
            MonitorKind::Crt { ranges } => {
                if ranges
                    .iter()
                    .any(|r| (r.h_min_mhz..=r.h_max_mhz).contains(&31_469_000))
                {
                    CableSignal::Vga
                } else {
                    CableSignal::Interlaced
                }
            }
        };
        assert_eq!(cable_signal(&profile), before, "{}", profile.id);
    }
}

/// A range that does not hold the VGA line, and a range whose porches
/// leave less than the console's time, never get a mode outside them: the
/// first keeps the mode of today, the second the longest time its porch
/// floors allow.
#[test]
fn a_31_khz_range_that_cannot_take_the_vga_line_keeps_its_mode() {
    let caps = intel_gen9();
    let game = source(640, 480, 59_944);
    let base = ranges(&preset("arcade_31"))[0];
    let low = CrtRange {
        h_min_mhz: 28_000_000,
        h_max_mhz: 30_000_000,
        ..base
    };
    let long_porches = CrtRange {
        h_front_porch_ns: 3_000,
        h_sync_ns: 3_800,
        h_back_porch_ns: 6_000,
        ..base
    };
    for (name, range) in [("28 to 30 kHz", low), ("long porches", long_porches)] {
        let profile = MonitorProfile {
            kind: MonitorKind::Crt {
                ranges: vec![range],
            },
            ..preset("arcade_31")
        };
        let got = proposals(&game, &dreamcast(), &profile, &caps);
        let today = proposals(&game, &without_31khz(&dreamcast()), &profile, &caps);
        assert!(!got.is_empty(), "{name}");
        for p in &got {
            assert!(
                validate(&p.mode, &profile, &caps).is_ok(),
                "{name}: {:?}",
                p.mode
            );
        }
        if name == "28 to 30 kHz" {
            for (p, t) in got.iter().zip(&today) {
                assert_eq!(p.mode, t.mode, "{name}");
                assert_eq!(
                    p.console_width,
                    ConsoleWidth::Switchres(SwitchresReason::NotFifteenKhz)
                );
            }
        } else {
            assert!(
                got.iter()
                    .all(|p| !matches!(p.console_width, ConsoleWidth::Console { .. })),
                "{name}: {:?}",
                got.iter().map(|p| p.console_width).collect::<Vec<_>>()
            );
        }
    }
}
