//! A safe default with no signal: a named fixed-frequency preset on a
//! display with no usable EDID. Safe mode and the blind recovery try the
//! preset under a prompt, and a revert to no signal writes no setting.

use neptron_video::{
    DisplayConfig, GuardEvent, GuardRecord, Monitor, Phase, RevertReason, SafeReason,
};

use crate::guard_rig::{GuardRig, config, confirmed, crt_31, mode_of};

fn no_signal() -> DisplayConfig {
    config(Monitor::no_signal("pc_31_120@no_signal".to_owned()))
}

fn in_safe_mode(last_known_good: Option<Monitor>) -> GuardRecord {
    GuardRecord {
        last_known_good,
        safe_mode: true,
        ..GuardRecord::default()
    }
}

/// The output is off: no mode on the wire, and the engine blanked it.
fn assert_no_signal(rig: &mut GuardRig) {
    for _ in 0..3 {
        rig.frame();
    }
    assert_eq!(rig.wire(), None);
    assert!(rig.engine.blanked());
    assert!(rig.guard.active().monitor.gives_no_signal());
}

#[test]
fn safe_mode_with_no_signal_opens_the_prompt_of_the_preset() {
    for last_known_good in [None, Some(crt_31().monitor)] {
        let mut rig = GuardRig::boot(in_safe_mode(last_known_good.clone()), crt_31(), no_signal());
        let Some(GuardEvent::PromptOpened(_)) = rig.event_list().first().cloned() else {
            panic!("{last_known_good:?}: {:?}", rig.event_list());
        };
        assert!(rig.guard.record().safe_mode, "until a Keep");
        rig.frame();
        rig.frame();
        assert_eq!(rig.wire(), Some(mode_of(&crt_31())), "the preset shows");
        rig.run_past_deadline();
        assert_eq!(rig.guard.phase(), Phase::Safe(SafeReason::Recovery));
        assert_eq!(
            rig.event_list().last(),
            Some(&GuardEvent::Reverted {
                reason: RevertReason::Timeout,
                rewrite: None,
                changed: true,
            }),
            "no signal writes no setting"
        );
        assert_no_signal(&mut rig);
    }

    let failed = GuardRecord {
        failed_boots: 2,
        ..GuardRecord::default()
    };
    let mut rig = GuardRig::boot(failed, crt_31(), no_signal());
    assert!(matches!(rig.guard.phase(), Phase::Pending(_)));
    rig.run_past_deadline();
    assert_eq!(rig.guard.phase(), Phase::Safe(SafeReason::FailedBoots));
    assert_no_signal(&mut rig);
}

#[test]
fn a_kept_preset_ends_safe_mode_and_the_next_boot_needs_no_prompt() {
    let mut rig = GuardRig::boot(in_safe_mode(None), crt_31(), no_signal());
    let prompt = rig.guard.pending().expect("the prompt");
    rig.frame();
    rig.frame();
    let step = rig
        .guard
        .confirm(prompt.id, rig.now(), &rig.engine)
        .expect("a Keep");
    rig.take(step);
    let record = rig.guard.record().clone();
    assert!(!record.safe_mode);
    assert_eq!(record.last_known_good, Some(crt_31().monitor));
    let next = GuardRig::boot(record, crt_31(), no_signal());
    assert_eq!(next.guard.phase(), Phase::Confirmed);
    assert!(next.event_list().is_empty(), "{:?}", next.event_list());
}

#[test]
fn the_recovery_with_no_signal_opens_the_prompt_of_the_preset() {
    let mut rig = GuardRig::confirmed_on(crt_31(), no_signal());
    rig.frame();
    let saves = rig.saves.len();
    rig.recover();
    assert!(
        matches!(rig.event_list().last(), Some(GuardEvent::PromptOpened(_))),
        "{:?}",
        rig.event_list()
    );
    assert!(rig.guard.record().safe_mode);
    assert!(
        rig.saves[saves..].iter().any(|r| r.safe_mode),
        "saved at once"
    );
    rig.run_past_deadline();
    assert_eq!(rig.guard.phase(), Phase::Safe(SafeReason::Recovery));
    assert_no_signal(&mut rig);
    // A second hold tries the preset again.
    rig.recover();
    assert!(matches!(rig.guard.phase(), Phase::Pending(_)));
}

#[test]
fn a_revert_to_no_signal_writes_no_setting() {
    let mut rig = GuardRig::boot(GuardRecord::default(), crt_31(), no_signal());
    assert!(matches!(rig.guard.phase(), Phase::Pending(_)));
    rig.run_past_deadline();
    assert_eq!(rig.guard.phase(), Phase::Safe(SafeReason::NothingConfirmed));
    assert!(
        rig.event_list()
            .iter()
            .any(|e| matches!(e, GuardEvent::Reverted { rewrite: None, .. }))
    );
    assert_no_signal(&mut rig);

    let mut rig = GuardRig::continued(GuardRecord::default(), crt_31(), no_signal());
    assert_eq!(rig.guard.phase(), Phase::Safe(SafeReason::NothingConfirmed));
    assert_no_signal(&mut rig);

    let rig = GuardRig::continued(confirmed(crt_31().monitor), crt_31(), no_signal());
    assert_eq!(rig.guard.phase(), Phase::Confirmed, "a kept preset");
}
