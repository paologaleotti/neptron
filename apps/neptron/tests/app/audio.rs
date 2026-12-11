//! The audio settings from the menus: the audio panel at home writes the
//! global file, and the volume row of the quick menu reaches the running
//! game at once and keeps its value for the next game.

use neptron::NextRun;
use neptron_backend::Clock;
use neptron_settings::{AUDIO_OUTPUT, AUDIO_VOLUME, Level, Value};
use neptron_types::Control;

use crate::rig::{Rig, in_child, in_children, test_name};

fn game() -> NextRun {
    NextRun {
        pads: Vec::new(),
        game: Some(neptron::relaunch::GameRef {
            system: "nes".to_owned(),
            path: "nes/Test Game.nes".to_owned(),
        }),
        notice: None,
    }
}

#[test]
#[ignore = "tier 2"]
fn the_audio_panel_writes_the_volume_and_the_output_to_the_global_file() {
    in_child(
        &test_name(
            module_path!(),
            "the_audio_panel_writes_the_volume_and_the_output_to_the_global_file",
        ),
        |dir| {
            let mut rig = Rig::new(dir);
            rig.boot(None);
            rig.frames(2);
            rig.until(600, "the scan", |r| {
                !r.shell().snapshot().systems.is_empty()
            });
            rig.focus("Settings");
            rig.tap(&[Control::A]);
            assert_eq!(rig.screen(), "settings");
            rig.focus("Audio");
            rig.tap(&[Control::A]);
            assert_eq!(rig.screen(), "audio");
            rig.focus("Volume");
            rig.tap(&[Control::Left]);
            rig.tap(&[Control::Left]);
            rig.focus("Audio output");
            rig.tap(&[Control::A]);
            assert_eq!(rig.screen(), "options");
            rig.focus("Analog (USB Audio)");
            rig.tap(&[Control::A]);
            rig.frames(2);
            let config = rig.shell().config().clone();
            assert_eq!(
                config.get(Level::Global, AUDIO_VOLUME),
                Some(&Value::Int(70))
            );
            assert_eq!(
                config.get(Level::Global, AUDIO_OUTPUT),
                Some(&Value::Text("hw:CARD=Device,DEV=0".to_owned()))
            );
            rig.finish();
            let file = std::fs::read_to_string(rig.paths.config().join("global.toml"))
                .expect("the global file");
            assert!(file.contains("volume = 70"), "{file}");
            assert!(file.contains("output = \"hw:CARD=Device,DEV=0\""), "{file}");
        },
    );
}

#[test]
#[ignore = "tier 2"]
fn the_quick_menu_volume_reaches_the_game_at_once() {
    // One process hosts one core, so each run is a stage of its own, as
    // the launcher starts a process for each run.
    in_children(
        &test_name(
            module_path!(),
            "the_quick_menu_volume_reaches_the_game_at_once",
        ),
        3,
        |dir, stage| {
            let mut rig = Rig::new(dir);
            match stage {
                // A first boot with nothing confirmed: keep the display,
                // so no prompt or notice stands in the way of the game.
                0 => {
                    rig.boot(None);
                    rig.frames(2);
                }
                1 => {
                    rig.boot(Some(game()));
                    rig.frames(30);
                    assert_eq!(rig.shell().game_volume_percent(), Some(80));
                    rig.open_menu();
                    rig.frames(1);
                    assert_eq!(rig.screen(), "quick-menu");
                    rig.focus("Volume");
                    rig.tap(&[Control::Left]);
                    assert_eq!(rig.shell().game_volume_percent(), Some(75));
                    rig.tap(&[Control::Left]);
                    assert_eq!(rig.shell().game_volume_percent(), Some(70));
                    assert_eq!(
                        rig.shell().config().get(Level::Game, AUDIO_VOLUME),
                        Some(&Value::Int(70))
                    );
                }
                _ => {
                    rig.boot(Some(game()));
                    rig.frames(30);
                    assert_eq!(
                        rig.shell().game_volume_percent(),
                        Some(70),
                        "the next run of the game resolves its volume"
                    );
                }
            }
            rig.finish();
        },
    );
}

/// The `audio_underruns` stat counts the times the audio queue ran empty
/// in play: here the frame loop stalls for 300 ms, longer than the queue.
#[test]
#[ignore = "tier 2"]
fn the_stats_count_an_audio_underrun() {
    in_child(
        &test_name(module_path!(), "the_stats_count_an_audio_underrun"),
        |dir| {
            let mut rig = crate::pause::in_game(dir);
            rig.frames(30);
            assert_eq!(rig.shell().stats_now().audio_underruns, 0);
            rig.clock.advance(300_000_000);
            rig.frames(2);
            assert!(!rig.audio.underruns().is_empty());
            assert_eq!(rig.shell().stats_now().audio_underruns, 1);
            rig.finish();
        },
    );
}

/// The `fields_missed` stat counts the fields in which no new frame reached
/// the display while the core ran: none in steady play, and each blank
/// that a 300 ms stall of the frame loop let pass with no flip.
#[test]
#[ignore = "tier 2"]
fn the_stats_count_the_fields_with_no_new_frame() {
    in_child(
        &test_name(
            module_path!(),
            "the_stats_count_the_fields_with_no_new_frame",
        ),
        |dir| {
            let mut rig = crate::pause::in_game(dir);
            rig.frames(30);
            let stats = rig.shell().stats_now();
            assert_eq!(stats.fields_missed, Some(0));
            let dropped = stats.frames_dropped;
            let before = rig.display.flips().len();
            rig.clock.advance(300_000_000);
            rig.frames(2);
            let flips = rig.display.flips();
            let late: u64 = flips[before - 1..]
                .windows(2)
                .map(|pair| pair[1].sequence - pair[0].sequence - 1)
                .sum();
            let stats = rig.shell().stats_now();
            assert!(
                late >= 17,
                "a 300 ms stall passes 17 or more blanks: {late}"
            );
            assert_eq!(stats.fields_missed, Some(late));
            assert_eq!(
                stats.frames_dropped, dropped,
                "frames_dropped keeps its meaning"
            );
            rig.finish();
        },
    );
}

/// The `input_to_frame_ns` stat is the delay from the poll of an input
/// to the flip of the frame that ran the core with it: none before an
/// input, one flip interval for a game that fits in its field.
#[test]
#[ignore = "tier 2"]
fn the_stats_give_the_delay_from_an_input_to_its_flip() {
    in_child(
        &test_name(
            module_path!(),
            "the_stats_give_the_delay_from_an_input_to_its_flip",
        ),
        |dir| {
            let mut rig = crate::pause::in_game(dir);
            rig.frames(30);
            assert_eq!(rig.shell().stats_now().input_to_frame_ns, 0);
            rig.tap(&[Control::A]);
            let flips = rig.display.flips();
            let interval = flips[flips.len() - 1].time_ns - flips[flips.len() - 2].time_ns;
            let delay = rig.shell().stats_now().input_to_frame_ns;
            assert!(
                delay.abs_diff(interval) <= 1,
                "{delay} ns for {interval} ns"
            );
            rig.finish();
        },
    );
}

/// A 300 ms stall of the frame loop is a late frame: the loop goes to
/// late pacing, which the stats count and the log says, and back to wait
/// pacing after the hold, which the log says too.
#[test]
#[ignore = "tier 2"]
fn the_stats_and_the_log_show_the_late_pacing() {
    in_child(
        &test_name(module_path!(), "the_stats_and_the_log_show_the_late_pacing"),
        |dir| {
            let mut rig = crate::pause::in_game(dir);
            rig.frames(30);
            let stats = rig.shell().stats_now();
            assert_eq!((stats.late_frames, stats.late_flips), (Some(0), Some(0)));
            rig.clock.advance(300_000_000);
            rig.frames(2);
            assert!(rig.shell().stats_now().late_frames > Some(0));
            rig.frames(60);
            let lines = rig.shell().log_lines(20);
            let late = lines.iter().position(|l| l.starts_with("late pacing:"));
            let wait = lines.iter().position(|l| l.starts_with("wait pacing:"));
            assert!(late.is_some() && wait > late, "{lines:?}");
            rig.finish();
        },
    );
}

/// A game whose frames take 40 ms, 2.4 fields at 60 Hz, runs at about
/// 42% speed with its sound off: the player gets one notice with the speed
/// and the sound sentence, and the log has it once. No notice comes again
/// while the game stays slow.
#[test]
#[ignore = "tier 2"]
fn a_slow_game_tells_its_speed_and_its_sound_off() {
    in_child(
        &test_name(
            module_path!(),
            "a_slow_game_tells_its_speed_and_its_sound_off",
        ),
        |dir| {
            let mut rig = crate::pause::in_game(dir);
            rig.until(600, "the speed notice", |rig| {
                rig.clock.advance(SLOW_FRAME_NS);
                !speed_texts(rig).is_empty()
            });
            let texts = speed_texts(&mut rig);
            assert_eq!(texts.len(), 1, "{texts:?}");
            let suffix = format!(
                "% speed. This machine is too slow for it. {}",
                neptron::speed_notice::SOUND_OFF_SENTENCE
            );
            let percent = texts[0]
                .strip_prefix("This game runs at ")
                .and_then(|t| t.strip_suffix(suffix.as_str()))
                .and_then(|p| p.parse::<u32>().ok());
            assert!(percent.is_some_and(|p| (40..=44).contains(&p)), "{texts:?}");
            for _ in 0..600 {
                rig.clock.advance(SLOW_FRAME_NS);
                rig.frames(1);
            }
            assert_eq!(speed_lines(&mut rig), texts, "one notice in the log");
            // A notice waits while the game runs alone, and shows over
            // the quick menu.
            rig.open_menu();
            assert_eq!(rig.screen(), "notice");
            let tree = format!("{:?}", rig.tree());
            assert!(tree.contains("This game runs at "), "{tree}");
            rig.finish();
        },
    );
}

/// A slow game that gets clearly slower before the player opens the quick
/// menu: the new speed replaces the text of the notice that waits, so the
/// player sees one speed notice. Its text is the settled speed of the
/// slower scene, with the sound sentence, and the log has both texts.
#[test]
#[ignore = "tier 2"]
fn a_waiting_speed_notice_takes_the_new_speed() {
    in_child(
        &test_name(module_path!(), "a_waiting_speed_notice_takes_the_new_speed"),
        |dir| {
            let mut rig = crate::pause::in_game(dir);
            rig.until(600, "the first speed notice", |rig| {
                rig.clock.advance(SLOWER_FRAME_NS / 2);
                !speed_texts(rig).is_empty()
            });
            let first = speed_texts(&mut rig);
            rig.until(600, "the speed notice with the sound", |rig| {
                rig.clock.advance(SLOWER_FRAME_NS);
                speed_texts(rig)
                    .iter()
                    .any(|t| t.ends_with(neptron::speed_notice::SOUND_OFF_SENTENCE))
            });
            let texts = speed_texts(&mut rig);
            assert_eq!(texts.len(), 1, "{texts:?}");
            let suffix = format!(
                "% speed. This machine is too slow for it. {}",
                neptron::speed_notice::SOUND_OFF_SENTENCE
            );
            let percent = texts[0]
                .strip_prefix("This game runs at ")
                .and_then(|t| t.strip_suffix(suffix.as_str()))
                .and_then(|p| p.parse::<u32>().ok());
            assert!(
                percent.is_some_and(|p| (31..=34).contains(&p)),
                "the settled speed of 50 ms frames: {texts:?}"
            );
            assert_eq!(
                speed_lines(&mut rig),
                vec![first[0].clone(), texts[0].clone()]
            );
            rig.finish();
        },
    );
}

/// The time of one frame of the game that gets slower, in nanoseconds:
/// 3 fields at 60 Hz, below half speed; half of it is 1.5 fields.
const SLOWER_FRAME_NS: u64 = 50_000_000;

/// A game that fits, on a display that shows one flip in four a field
/// late, as the bench PC did: over two minutes the player gets one speed
/// notice, which names the display and says nothing of the sound, and the
/// log has it once.
#[test]
#[ignore = "tier 2"]
fn late_flips_of_the_display_give_one_notice() {
    in_child(
        &test_name(module_path!(), "late_flips_of_the_display_give_one_notice"),
        |dir| {
            let mut rig = Rig::new(dir);
            rig.display = neptron_testkit::FakeDisplay::with_options(
                rig.clock.clone(),
                neptron_testkit::preset::CAPS_LOW_CLOCK,
                neptron_testkit::DisplayOptions {
                    render: neptron_testkit::Render::Off,
                    late_flips: Some(neptron_testkit::LateFlips {
                        seed: 0xBE7C,
                        per_million: 250_000,
                        max_vblanks: 1,
                    }),
                    ..neptron_testkit::DisplayOptions::default()
                },
            );
            rig.boot(Some(game()));
            let start = rig.clock.now_ns();
            while rig.clock.now_ns() < start + LATE_FLIPS_RUN_NS {
                rig.frames(1);
            }
            let lines = speed_lines(&mut rig);
            assert_eq!(lines.len(), 1, "{lines:?}");
            assert!(
                lines[0].ends_with("% speed. The display shows its frames late."),
                "{lines:?}"
            );
            rig.finish();
        },
    );
}

/// The run of the test of late flips: 2 minutes of the simulated clock.
const LATE_FLIPS_RUN_NS: u64 = 120_000_000_000;

/// The time of one frame of the slow game of the test, in nanoseconds.
const SLOW_FRAME_NS: u64 = 40_000_000;

/// The lines of the log of the run that are speed notices: one for each
/// notice that showed or replaced the text of a waiting one. The log keeps
/// its last 64 lines.
fn speed_lines(rig: &mut Rig) -> Vec<String> {
    rig.shell()
        .log_lines(64)
        .into_iter()
        .filter(|line| line.starts_with("This game runs at "))
        .collect()
}

/// The texts of the speed notices that wait.
fn speed_texts(rig: &mut Rig) -> Vec<String> {
    rig.shell()
        .snapshot()
        .notices
        .iter()
        .filter(|n| n.text.starts_with("This game runs at "))
        .map(|n| n.text.clone())
        .collect()
}
