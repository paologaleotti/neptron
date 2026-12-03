//! Scripted scenarios of another monitor during a run (`Guard::replug`).

use neptron_video::{GuardEvent, Phase, SafeReason};

use crate::guard_rig::{FRAME_NS, GuardRig, arcade_15_25_31, config, crt_15, crt_31, mode_of};

/// Runs a few frames so the engine sets the mode of the new inputs.
fn settle(rig: &mut GuardRig) {
    for _ in 0..3 {
        rig.frame();
    }
}

#[test]
fn another_known_monitor_gets_the_settings() {
    let mut rig = GuardRig::confirmed_on(crt_31(), crt_15());
    let wanted = config(arcade_15_25_31());
    let step = rig
        .guard
        .replug(None, wanted.clone(), crt_15(), true, &mut rig.engine);
    assert_eq!(step.event, None);
    assert_eq!(step.save, None);
    rig.take(step);
    settle(&mut rig);
    assert_eq!(rig.guard.phase(), Phase::Confirmed);
    assert_eq!(rig.guard.active(), &wanted);
    assert_eq!(rig.wire(), Some(mode_of(&wanted)));
}

#[test]
fn another_unknown_monitor_gets_the_safe_default() {
    let mut rig = GuardRig::confirmed_on(crt_31(), crt_31());
    let step = rig
        .guard
        .replug(None, crt_31(), crt_15(), false, &mut rig.engine);
    assert_eq!(
        step.event,
        Some(GuardEvent::SafeMode(SafeReason::OtherDisplay))
    );
    assert_eq!(step.save, None, "the record does not change");
    rig.take(step);
    settle(&mut rig);
    assert_eq!(rig.guard.phase(), Phase::Safe(SafeReason::OtherDisplay));
    assert_eq!(rig.guard.safe(), &crt_15());
    assert_eq!(rig.wire(), Some(mode_of(&crt_15())));
    assert!(!rig.guard.record().safe_mode, "the next boot decides again");
}

#[test]
fn another_monitor_with_a_last_known_good_gets_it() {
    let mut rig = GuardRig::confirmed_on(crt_31(), crt_15());
    let step = rig.guard.replug(
        Some(arcade_15_25_31()),
        crt_31(),
        crt_15(),
        false,
        &mut rig.engine,
    );
    assert_eq!(step.event, None);
    rig.take(step);
    settle(&mut rig);
    assert_eq!(rig.guard.phase(), Phase::Confirmed);
    let kept = config(arcade_15_25_31());
    assert_eq!(rig.guard.active(), &kept);
    assert_eq!(rig.wire(), Some(mode_of(&kept)));
    assert_eq!(
        rig.guard.record().last_known_good,
        Some(arcade_15_25_31()),
        "the record holds the last known good of the new place"
    );
}

#[test]
fn another_monitor_in_safe_mode_stays_in_safe_mode() {
    let mut rig = GuardRig::confirmed_on(crt_31(), crt_31());
    rig.recover();
    settle(&mut rig);
    let new_safe = config(arcade_15_25_31());
    let step = rig
        .guard
        .replug(None, crt_31(), new_safe.clone(), true, &mut rig.engine);
    assert_eq!(
        step.event,
        Some(GuardEvent::SafeMode(SafeReason::OtherDisplay))
    );
    assert_eq!(step.save, None, "safe mode was in the record already");
    rig.take(step);
    settle(&mut rig);
    assert_eq!(rig.guard.phase(), Phase::Safe(SafeReason::Recovery));
    assert_eq!(rig.wire(), Some(mode_of(&new_safe)));
}

#[test]
fn another_monitor_ends_a_pending_change_with_no_revert() {
    let mut rig = GuardRig::confirmed_on(crt_15(), crt_15());
    let prompt = rig.propose(crt_31());
    rig.frame();
    let step = rig
        .guard
        .replug(None, crt_15(), crt_15(), false, &mut rig.engine);
    assert_eq!(step.event, None, "the safe default is the wanted monitor");
    rig.take(step);
    assert_eq!(rig.guard.pending(), None);
    rig.run_until(prompt.deadline_ns + FRAME_NS);
    assert!(
        !rig.event_list()
            .iter()
            .any(|e| matches!(e, GuardEvent::Reverted { .. })),
        "the ended change does not revert later"
    );
    assert_eq!(rig.guard.phase(), Phase::Confirmed);
    assert_eq!(rig.wire(), Some(mode_of(&crt_15())));
}
