//! The guard on the `DPI` connector of a board. The place of the connector
//! names the board and the monitor answer, so the last known good of one
//! answer is never looked up for another. The screen type of the answer is
//! the named setting of every guard path, so a last known good of the
//! other class at the place of the answer is dropped too. On each guard
//! path (the boot, a continued boot, safe mode after failed boots and safe
//! mode of a recovery) no mode of the other class reaches the display, and the
//! safe default is the one of the answer: no signal at 31 kHz, as a `DPI`
//! connector gives no EDID, and the 15 kHz safe start at 15 kHz.

use std::path::Path;

use neptron::NextRun;
use neptron::record::{MonitorRef, PlaceEntry};
use neptron::video_output::{Board, MachineFacts, Model, MonitorAnswer, VideoChoice, validate};
use neptron_backend::Display;
use neptron_library::MachineClass;
use neptron_testkit::preset::validated_mode;
use neptron_video::{GuardRecord, Phase, SAFE_MODE_FAILED_BOOTS, SafeReason};

use crate::panel::CONFIRM_WINDOW_FRAMES;
use crate::rig::{Rig, in_child, test_name};

/// The connector of the board.
const DPI: &str = "DPI-1";

/// A record entry of the other class, and the answer of the run. The
/// first two put the entry at the place of the answer before, so the place
/// keeps it away; the last two put it at the place of the answer of the
/// run by hand, so the bound alone keeps it away.
const CASES: [(&str, &str, MonitorAnswer); 4] = [
    ("dpi-vga666-15khz", "generic_15", MonitorAnswer::Khz31),
    ("dpi-vga666-31khz", "pc_31_120", MonitorAnswer::Khz15),
    ("dpi-vga666-31khz", "generic_15", MonitorAnswer::Khz31),
    ("dpi-vga666-15khz", "pc_31_120", MonitorAnswer::Khz15),
];

/// A Pi 4 under `dir/<case>` whose `[video]` holds a VGA666 board with
/// `answer`, with the start checks passed, and a guard record whose only
/// entry is `preset` at the place `(DPI-1, place)`.
fn dpi_rig(dir: &Path, place: &str, preset: &str, answer: MonitorAnswer) -> Rig {
    let root = dir.join(format!("{place}-{preset}-{}", answer.value()));
    std::fs::create_dir_all(&root).expect("the folder");
    let mut rig = Rig::new(&root);
    rig.machine = Some(MachineClass::Pi4);
    rig.output = DPI.to_owned();
    rig.board = Some(answer);
    std::fs::create_dir_all(&rig.paths.boot).expect("boot");
    std::fs::write(rig.paths.boot.join(neptron::pi_output::FIRMWARE_CONFIG), "")
        .expect("config.txt");
    let file = format!(
        "[video]\noutput = \"vga666\"\nmonitor = \"{}\"\n",
        answer.value()
    );
    std::fs::write(rig.paths.boot_file(), file).expect("neptron.toml");
    let board = VideoChoice::Board {
        board: Board::Vga666,
        monitor: Some(answer),
    };
    let facts = MachineFacts::new(Model::Pi4, Vec::new());
    let include = validate(&board, &facts)
        .expect("valid")
        .include
        .expect("a Pi");
    std::fs::write(
        rig.paths.boot.join(neptron::boot_write::INCLUDE_FILE),
        include.text,
    )
    .expect("the include");
    let record = rig.paths.guard_record();
    std::fs::create_dir_all(record.parent().expect("a folder")).expect("the state folder");
    let entry = PlaceEntry {
        output: DPI.to_owned(),
        monitor: place.to_owned(),
        last_known_good: MonitorRef::Profile {
            id: preset.to_owned(),
        },
    };
    neptron::record::save(&record, &GuardRecord::default(), &[entry]).expect("the record");
    rig
}

/// Every mode sent from call `from` on passes the validator for the
/// default preset of `answer`.
fn assert_inside(rig: &Rig, from: usize, answer: MonitorAnswer, path: &str) {
    let caps = *rig.display.caps();
    let preset = answer.default_preset();
    for call in &rig.display.mode_calls()[from..] {
        if let Err(e) = validated_mode(&call.requested, preset, &caps) {
            panic!(
                "{path}, {}: call {} is no mode of {preset}: {e}",
                answer.value(),
                call.call
            );
        }
    }
}

/// The safe default of the run is the one of `answer` on a connector with
/// no EDID.
fn assert_safe_default(rig: &mut Rig, answer: MonitorAnswer, path: &str) {
    let safe = rig.shell().guard().safe().monitor.clone();
    match answer {
        MonitorAnswer::Khz31 => assert!(
            safe.gives_no_signal(),
            "{path}: the safe default is {}",
            safe.profile().id
        ),
        MonitorAnswer::Khz15 | MonitorAnswer::Khz15And31 => {
            assert_eq!(safe.profile().id, "generic_15", "{path}");
        }
    }
}

/// Runs frames until the guard is in safe mode for `reason`. With a safe
/// default of no signal, the guard first tries the settings under a prompt
/// that nobody keeps, so the wait covers its revert.
fn until_safe(rig: &mut Rig, reason: SafeReason, answer: MonitorAnswer) {
    if answer == MonitorAnswer::Khz31 {
        assert!(
            matches!(rig.shell().guard().phase(), Phase::Pending(_)),
            "{reason:?}: no signal, so the settings wait under a prompt"
        );
    }
    rig.until(4 * CONFIRM_WINDOW_FRAMES, "the safe mode", |r| {
        r.shell().guard().phase() == Phase::Safe(reason)
    });
}

/// Runs frames until no change waits for a Keep.
fn past_the_boot_prompt(rig: &mut Rig) {
    rig.frames(2);
    rig.until(4 * CONFIRM_WINDOW_FRAMES, "the revert", |r| {
        !matches!(r.shell().guard().phase(), Phase::Pending(_))
    });
}

#[test]
#[ignore = "tier 2"]
fn the_boot_on_a_dpi_place_keeps_the_other_class_away_and_records_the_answer() {
    in_child(
        &test_name(
            module_path!(),
            "the_boot_on_a_dpi_place_keeps_the_other_class_away_and_records_the_answer",
        ),
        |dir| {
            for (place, preset, answer) in CASES {
                let mut rig = dpi_rig(dir, place, preset, answer);
                rig.boot(None);
                rig.frames(2);
                assert_inside(&rig, 0, answer, "boot");
                assert_safe_default(&mut rig, answer, "boot");
                let here = rig.shell().guard_place().clone();
                assert_eq!(here.output, DPI);
                assert_eq!(here.monitor, format!("dpi-vga666-{}", answer.value()));
                let kept = rig.shell().guard().pending().is_some();
                if kept {
                    rig.keep();
                }
                past_the_boot_prompt(&mut rig);
                rig.frames(10);
                assert_inside(&rig, 0, answer, "boot");
                rig.finish();
                let record = rig.state_file("video/guard.toml");
                assert!(
                    record.contains(&format!("monitor = \"{place}\"")),
                    "the entry stays: {record}"
                );
                assert!(
                    !record.contains("monitor = \"none\""),
                    "no DPI place is none: {record}"
                );
                if kept {
                    let here = format!("monitor = \"dpi-vga666-{}\"", answer.value());
                    assert!(record.contains(&here), "the keep is at {here}: {record}");
                }
            }
        },
    );
}

/// A preset inside the class of the `15khz-31khz` answer and inside the
/// named preset of a `31khz` run: neither the class nor the bound drops
/// it, so only the place keeps its entry away.
const BOTH_CLASSES: &str = "pc_31_120";

/// A Keep at the `15khz-31khz` answer confirms nothing for a `31khz` run
/// on the same board. The entry of the old answer is at its place, and at
/// the identity of a `DPI` connector with no place (no EDID), where a run
/// of either answer would look it up if the place were lost. Used, it
/// would make the settings known, and the boot would drive them with no
/// prompt.
#[test]
#[ignore = "tier 2"]
fn the_last_known_good_of_another_answer_inside_the_class_is_not_used() {
    in_child(
        &test_name(
            module_path!(),
            "the_last_known_good_of_another_answer_inside_the_class_is_not_used",
        ),
        |dir| {
            let answer = MonitorAnswer::Khz31;
            let mut rig = dpi_rig(dir, "dpi-vga666-15khz-31khz", BOTH_CLASSES, answer);
            let path = rig.paths.guard_record();
            let mut stored = neptron::record::load(&path).expect("the record");
            let mut no_place = stored.places[0].clone();
            no_place.monitor = "none".to_owned();
            stored.places.push(no_place);
            neptron::record::save(&path, &stored.record, &stored.places).expect("the record");
            let (presets, _) = neptron::presets::Presets::load(
                &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/monitors"),
            )
            .expect("the presets");
            let both = presets.get(BOTH_CLASSES).expect("the preset");
            assert!(answer.admits(both) && MonitorAnswer::Khz15And31.admits(both));

            rig.boot(None);
            rig.frames(2);
            assert!(
                rig.shell().guard().pending().is_some(),
                "the entry of the other answer made the settings known"
            );
            past_the_boot_prompt(&mut rig);
            rig.frames(10);
            assert!(
                rig.shell().guard().active().monitor.gives_no_signal(),
                "nobody keeps, so the revert takes the safe default of the answer"
            );
            assert_inside(&rig, 0, answer, "boot");
            rig.finish();
        },
    );
}

#[test]
#[ignore = "tier 2"]
fn a_continued_boot_on_a_dpi_place_keeps_the_other_class_away() {
    in_child(
        &test_name(
            module_path!(),
            "a_continued_boot_on_a_dpi_place_keeps_the_other_class_away",
        ),
        |dir| {
            for (place, preset, answer) in CASES {
                let mut rig = dpi_rig(dir, place, preset, answer);
                rig.boot(Some(NextRun {
                    pads: Vec::new(),
                    game: None,
                    notice: None,
                }));
                rig.frames(10);
                assert!(
                    !matches!(rig.shell().guard().phase(), Phase::Pending(_)),
                    "a continued boot opens no prompt"
                );
                assert_inside(&rig, 0, answer, "continue_boot");
                assert_safe_default(&mut rig, answer, "continue_boot");
                rig.finish();
            }
        },
    );
}

#[test]
#[ignore = "tier 2"]
fn safe_mode_after_failed_boots_on_a_dpi_place_keeps_the_other_class_away() {
    in_child(
        &test_name(
            module_path!(),
            "safe_mode_after_failed_boots_on_a_dpi_place_keeps_the_other_class_away",
        ),
        |dir| {
            for (place, preset, answer) in CASES {
                let mut rig = dpi_rig(dir, place, preset, answer);
                for _ in 0..SAFE_MODE_FAILED_BOOTS {
                    rig.boot(None);
                    rig.frames(2);
                    // The run dies: no `finish`, so no clean exit.
                    rig.shell = None;
                }
                rig.boot(None);
                until_safe(&mut rig, SafeReason::FailedBoots, answer);
                rig.frames(10);
                assert_inside(&rig, 0, answer, "Safe(FailedBoots)");
                assert_safe_default(&mut rig, answer, "Safe(FailedBoots)");
                rig.finish();
            }
        },
    );
}

/// The blind recovery of a board run takes the output back to HDMI and
/// restarts (video-output 5.5), so `Safe(Recovery)` reaches a `DPI` place
/// only at a boot whose record is in safe mode: a recovery that was not
/// confirmed before the user chose the board again.
#[test]
#[ignore = "tier 2"]
fn safe_mode_of_a_recovery_on_a_dpi_place_keeps_the_other_class_away() {
    in_child(
        &test_name(
            module_path!(),
            "safe_mode_of_a_recovery_on_a_dpi_place_keeps_the_other_class_away",
        ),
        |dir| {
            for (place, preset, answer) in CASES {
                let mut rig = dpi_rig(dir, place, preset, answer);
                let path = rig.paths.guard_record();
                let mut stored = neptron::record::load(&path).expect("the record");
                stored.record.safe_mode = true;
                neptron::record::save(&path, &stored.record, &stored.places).expect("the record");
                rig.boot(None);
                until_safe(&mut rig, SafeReason::Recovery, answer);
                rig.frames(10);
                assert_inside(&rig, 0, answer, "Safe(Recovery)");
                assert_safe_default(&mut rig, answer, "Safe(Recovery)");
                rig.finish();
            }
        },
    );
}
