//! The flicker filter in the scene: the setting, the mode and the monitor
//! decide it (docs/spec/interlaced-systems.md, section 5).

use neptron_testkit::preset::monitor_preset;
use neptron_testkit::{FakeDisplay, SimClock};
use neptron_types::{GpuCaps, SourceGeometry, VerticalBlend};
use neptron_video::{Monitor, PolicySettings, VideoEngine};

use crate::harness::{Rig, frame, hold_frames, source};
use crate::panel::{mode, panel};

const PSX_480I: SourceGeometry = SourceGeometry {
    interlaced: true,
    ..source(640, 480, 59_940)
};
const PSX_240P: SourceGeometry = source(320, 240, 59_826);

fn generic_15() -> Rig {
    Rig::new(
        Monitor::Profile(monitor_preset("generic_15").unwrap()),
        PolicySettings::default(),
    )
}

/// Frames of `source` until its mode is on screen; the blend of the last
/// scene.
fn settle(rig: &mut Rig, source: SourceGeometry) -> VerticalBlend {
    for _ in 0..=hold_frames(&source) {
        rig.frame(source);
    }
    rig.fake.frames().last().unwrap().scene.vertical_blend
}

#[test]
fn the_filter_blends_an_interlaced_mode_on_a_crt() {
    let mut rig = generic_15();
    rig.engine.set_flicker_filter(true);
    assert_eq!(settle(&mut rig, PSX_480I), VerticalBlend::Flicker);
    assert!(rig.current_mode().interlace);
    assert_eq!(settle(&mut rig, PSX_240P), VerticalBlend::None);
    assert!(!rig.current_mode().interlace);
}

#[test]
fn the_filter_is_off_until_it_is_set() {
    let mut rig = generic_15();
    assert!(!rig.engine.odren().flicker_filter());
    assert_eq!(settle(&mut rig, PSX_480I), VerticalBlend::None);
}

#[test]
fn a_change_of_the_filter_takes_the_next_frame_with_no_modeset() {
    let mut rig = generic_15();
    settle(&mut rig, PSX_480I);
    let calls = rig.fake.mode_calls().len();
    rig.engine.set_flicker_filter(true);
    rig.frame(PSX_480I);
    let last = |rig: &Rig| rig.fake.frames().last().unwrap().scene.vertical_blend;
    assert_eq!(last(&rig), VerticalBlend::Flicker);
    rig.engine.set_flicker_filter(false);
    rig.frame(PSX_480I);
    assert_eq!(last(&rig), VerticalBlend::None);
    assert_eq!(rig.fake.mode_calls().len(), calls);
    assert!(!rig.engine.muted());
}

/// The preview of the Display panel builds its scene with the same
/// function and the same setting as the run.
#[test]
fn the_preview_takes_the_filter_of_the_run() {
    let mut rig = generic_15();
    rig.engine.set_flicker_filter(true);
    settle(&mut rig, PSX_480I);
    let proposal = rig.engine.current().unwrap().chosen.proposal;
    let preview = rig
        .engine
        .preview_scene(&proposal, &PSX_480I, Some(frame(&PSX_480I)), None);
    assert_eq!(preview.vertical_blend, VerticalBlend::Flicker);
}

/// A flat panel shows no interlaced picture: the filter changes nothing.
#[test]
fn the_filter_does_nothing_on_a_flat_panel() {
    let caps = GpuCaps {
        pclock_min_hz: 25_000_000,
        pclock_max_hz: 600_000_000,
        interlace: false,
        flip_per_field: false,
        pclock_grid: None,
        max_width: 4_096,
        max_height: 4_096,
    };
    let fake = FakeDisplay::new(SimClock::new(), caps);
    let monitor = panel(vec![mode(1_920, 1_080, 60)]);
    let mut engine = VideoEngine::new(fake.clone(), monitor, PolicySettings::default(), true);
    engine.set_flicker_filter(true);
    for _ in 0..=hold_frames(&PSX_480I) {
        engine.begin_frame(PSX_480I);
        engine.present(Some(frame(&PSX_480I)), None).unwrap();
        engine.wait_flip().unwrap();
    }
    let last = fake.frames().last().unwrap().scene;
    assert!(last.game.is_some());
    assert_eq!(last.vertical_blend, VerticalBlend::None);
}
