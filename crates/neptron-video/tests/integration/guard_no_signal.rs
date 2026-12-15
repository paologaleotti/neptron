//! A safe default with no signal: a named fixed-frequency preset on a
//! display with no usable EDID. Safe mode and the blind recovery try the
//! preset under a prompt, and a revert to no signal writes no setting.

use neptron_video::{
    DisplayConfig, GuardEvent, GuardRecord, Monitor, Phase, RevertReason, SafeReason,
};

use crate::guard_rig::{GuardRig, config, confirmed, crt_15, crt_31, mode_of};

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

/// With no Screen type the wanted configuration gives no signal too, so
/// there is nothing to try: a boot in safe mode, after failed boots or
/// with nothing in the record, and the blind recovery, stay on no signal
/// with no prompt (`docs/spec/tube-choice.md`, rule 4.8).
#[test]
fn no_signal_in_the_settings_and_the_safe_default_opens_no_prompt() {
    let nothing = || config(Monitor::no_signal("auto@no_screen_type".to_owned()));
    let mut rig = GuardRig::boot(in_safe_mode(None), nothing(), nothing());
    assert_eq!(rig.guard.phase(), Phase::Safe(SafeReason::Recovery));
    assert_no_signal(&mut rig);

    let failed = GuardRecord {
        failed_boots: 2,
        ..GuardRecord::default()
    };
    let mut rig = GuardRig::boot(failed, nothing(), nothing());
    assert_eq!(rig.guard.phase(), Phase::Safe(SafeReason::FailedBoots));
    assert_no_signal(&mut rig);

    let mut rig = GuardRig::boot(GuardRecord::default(), nothing(), nothing());
    assert_eq!(rig.guard.phase(), Phase::Confirmed);
    assert!(rig.event_list().is_empty(), "{:?}", rig.event_list());
    assert_no_signal(&mut rig);
    rig.recover();
    assert_eq!(rig.guard.phase(), Phase::Safe(SafeReason::Recovery));
    assert!(
        !rig.event_list()
            .iter()
            .any(|e| matches!(e, GuardEvent::PromptOpened(_))),
        "{:?}",
        rig.event_list()
    );
    assert_no_signal(&mut rig);
}

/// The no signal of a safe default that gives no signal is the state the
/// run wants, not a fault: past the no-picture limit it stays confirmed,
/// with no event, at a boot and at the start of a later run.
#[test]
fn the_no_signal_of_the_safe_default_outlasts_the_no_picture_limit() {
    let nothing = || config(Monitor::no_signal("auto@no_screen_type".to_owned()));
    let long_ns = 5 * neptron_video::NO_PICTURE_LIMIT_NS;
    let starts = [
        GuardRig::boot(GuardRecord::default(), nothing(), nothing()),
        GuardRig::continued(GuardRecord::default(), nothing(), nothing()),
    ];
    for mut rig in starts {
        rig.run_for(long_ns);
        assert_eq!(rig.guard.phase(), Phase::Confirmed);
        assert!(rig.event_list().is_empty(), "{:?}", rig.event_list());
        assert_no_signal(&mut rig);
    }

    // A picture that the safe default has stays under the rule: a
    // confirmed no signal with a safe default that shows a picture gives
    // way to it.
    let mut rig = GuardRig::boot(confirmed(nothing().monitor), nothing(), crt_15());
    assert_eq!(rig.guard.phase(), Phase::Confirmed);
    rig.run_for(long_ns);
    assert_eq!(
        rig.event_list().first(),
        Some(&GuardEvent::SafeMode(SafeReason::NoValidMode)),
        "{:?}",
        rig.event_list()
    );
    assert_eq!(rig.wire(), Some(mode_of(&crt_15())));
}

/// The monitor of the boot is a PC CRT that gives an EDID. Then the EDID
/// is gone with no hot plug event (a KVM switch, a read that fails): the
/// app gives the guard the no signal of a display with no Screen type as
/// the safe default. The blind recovery puts no signal on the wire and
/// never tries the monitor of the boot under a prompt, with or without
/// the new settings from the app.
#[test]
fn the_blind_recovery_never_tries_the_monitor_of_the_boot_on_a_display_with_no_screen_type() {
    let nothing = || config(Monitor::no_screen_type("auto"));
    for new_wanted in [false, true] {
        let mut rig = GuardRig::confirmed_on(crt_31(), crt_31());
        rig.guard.set_safe(nothing());
        if new_wanted {
            rig.guard.set_wanted(nothing());
        }
        let calls = rig.fake.mode_calls().len();
        rig.recover();
        assert_eq!(
            rig.guard.phase(),
            Phase::Safe(SafeReason::Recovery),
            "new wanted {new_wanted}"
        );
        assert!(
            !rig.event_list()
                .iter()
                .any(|e| matches!(e, GuardEvent::PromptOpened(_))),
            "new wanted {new_wanted}: {:?}",
            rig.event_list()
        );
        assert_no_signal(&mut rig);
        assert_eq!(rig.fake.mode_calls().len(), calls, "no mode");
        assert!(rig.guard.record().safe_mode);
    }
}

/// The settings that the app gives after a new detection are the ones the
/// blind recovery tries: a named fixed preset on a display with no EDID.
#[test]
fn the_blind_recovery_tries_the_settings_the_app_gave_last() {
    let mut rig = GuardRig::confirmed_on(crt_31(), no_signal());
    rig.guard.set_wanted(crt_15());
    rig.recover();
    let Some(GuardEvent::PromptOpened(_)) = rig.event_list().last().cloned() else {
        panic!("{:?}", rig.event_list());
    };
    rig.frame();
    rig.frame();
    assert_eq!(rig.wire(), Some(mode_of(&crt_15())));
}
