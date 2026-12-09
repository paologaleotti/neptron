use super::*;
use crate::video_output::{Card, MachineFacts, VideoChoice, applied_auto, validate};

/// A hold check that gives `hold` and counts its calls.
struct FakeHold {
    hold: Hold,
    checks: u32,
}

impl FakeHold {
    fn new(hold: Hold) -> Self {
        Self { hold, checks: 0 }
    }
}

impl HoldCheck for FakeHold {
    fn check(&mut self) -> Hold {
        self.checks += 1;
        self.hold
    }
}

const COMPOSITE_INCLUDE: &str = "enable_tvout=1\ndtparam=composite\n";

/// A Pi 4 in the HDMI state with `include`, and the forms of
/// `Composite-1` on it.
fn composite_on_pi4(include: &str) -> (IncludeForms, String) {
    let mut facts = MachineFacts::new(Model::Pi4, vec![Card::new("card1", &["HDMI-A-1"])]);
    facts.include = include.to_owned();
    let choice = VideoChoice::parse("Composite-1").expect("a choice");
    let applied = validate(&choice, &facts).expect("valid");
    (applied.include.expect("a Pi has an include"), facts.include)
}

fn step(counter: u32, power: bool, hold: &mut FakeHold) -> IncludeStep {
    let (forms, include) = composite_on_pi4("");
    include_step(Some(&forms), &include, counter, power, hold)
}

#[test]
fn a_counter_of_0_restarts_and_stores_1() {
    let mut hold = FakeHold::new(Hold::NotSeen);
    let (forms, _) = composite_on_pi4("");
    assert_eq!(
        step(0, true, &mut hold),
        IncludeStep::Restart {
            text: forms.text,
            counter: 1
        }
    );
    assert_eq!(hold.checks, 1, "the hold is checked before the restart");
}

#[test]
fn a_counter_of_1_takes_the_safe_rule_with_the_notice() {
    let mut hold = FakeHold::new(Hold::NotSeen);
    assert_eq!(
        step(1, true, &mut hold),
        IncludeStep::SafeRule(Stopped::Counter)
    );
    assert_eq!(
        step(7, true, &mut hold),
        IncludeStep::SafeRule(Stopped::Counter)
    );
    assert_eq!(hold.checks, 0, "no restart, so no check");
    assert_eq!(
        no_effect_notice(RuleOutput::Hdmi),
        "The video output did not take effect after a restart. This start uses HDMI. See the log."
    );
    assert_eq!(
        no_effect_notice(RuleOutput::Composite),
        "The video output did not take effect after a restart. This start uses composite. See the log."
    );
}

#[test]
fn an_include_that_matches_needs_nothing() {
    let mut hold = FakeHold::new(Hold::Fired);
    let (forms, include) = composite_on_pi4(COMPOSITE_INCLUDE);
    assert_eq!(
        include_step(Some(&forms), &include, 0, true, &mut hold),
        IncludeStep::Matches
    );
    assert_eq!(
        include_step(None, "anything", 0, true, &mut hold),
        IncludeStep::Matches,
        "a PC has no include"
    );
    assert_eq!(hold.checks, 0);
}

#[test]
fn with_no_power_control_no_restart_is_made() {
    let mut hold = FakeHold::new(Hold::NotSeen);
    assert_eq!(
        step(0, false, &mut hold),
        IncludeStep::SafeRule(Stopped::NoPower)
    );
}

/// A hold at the restart decision acts in place of the restart: the
/// start writes `auto`, and its restart does not count.
#[test]
fn the_recovery_combination_down_at_the_restart_decision_recovers() {
    let mut hold = FakeHold::new(Hold::Fired);
    assert_eq!(step(0, true, &mut hold), IncludeStep::Recover);
    assert_eq!(hold.checks, 1);
}

#[test]
fn a_start_with_no_input_sees_no_hold() {
    assert_eq!(NoInputYet.check(), Hold::NotSeen);
}

#[test]
fn a_frame_loop_with_a_matching_include_resets_the_counter() {
    assert_eq!(reset_after_frame_loop(1, true), Some(0));
    assert_eq!(
        reset_after_frame_loop(0, true),
        None,
        "a normal start writes nothing"
    );
}

/// The run on the safe rule after a stopped restart reaches its frame
/// loop with an include that does not match: the counter stays at 1, and
/// the next boot does not restart either.
#[test]
fn the_safe_run_leaves_the_counter_and_the_next_boot_does_not_restart() {
    assert_eq!(reset_after_frame_loop(1, false), None);
    let mut hold = FakeHold::new(Hold::NotSeen);
    assert_eq!(
        step(1, true, &mut hold),
        IncludeStep::SafeRule(Stopped::Counter)
    );
}

/// The reset of a run that reaches its frame loop follows the choice of
/// the file and the include of the boot, as the KMS backend reads them.
#[test]
fn the_counter_resets_only_when_the_include_matches_the_choice_of_the_file() {
    let facts = MachineFacts::new(Model::Pi4, vec![Card::new("card1", &["HDMI-A-1"])]);
    let composite =
        validate(&VideoChoice::parse("Composite-1").expect("parse"), &facts).expect("valid");
    let forms = composite.include.as_ref();
    let composite_text = "enable_tvout=1\ndtparam=composite\n";
    assert_eq!(counter_after_ready(1, forms, composite_text), Some(0));
    assert_eq!(
        counter_after_ready(1, forms, ""),
        None,
        "the safe run on HDMI leaves the counter"
    );
    assert_eq!(counter_after_ready(0, forms, composite_text), None);
    assert_eq!(counter_after_ready(1, None, ""), Some(0), "no include");
}

#[test]
fn a_damaged_counter_counts_as_the_limit() {
    assert_eq!(counter_value(&CounterRead::Missing), 0);
    assert_eq!(counter_value(&CounterRead::Text("0\n".to_owned())), 0);
    assert_eq!(counter_value(&CounterRead::Text("1\n".to_owned())), 1);
    for damaged in ["", "x", "-1", "1.5", "99999999999999999999"] {
        assert_eq!(
            counter_value(&CounterRead::Text(damaged.to_owned())),
            PRESTART_RESTARTS_MAX,
            "{damaged:?}"
        );
    }
    assert_eq!(
        counter_value(&CounterRead::Unreadable),
        PRESTART_RESTARTS_MAX
    );
}

#[test]
fn the_counter_file_reads_back_what_was_written() {
    let dir = std::env::temp_dir().join(format!("neptron-video-restart-{}", std::process::id()));
    // A folder of an earlier run of the same test; absence is fine.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("folder");
    let path = dir.join(RESTARTS_FILE);
    assert_eq!(read_counter(&path), CounterRead::Missing);
    write_counter(&path, 1).expect("written");
    assert_eq!(counter_value(&read_counter(&path)), 1);
    write_counter(&path, 0).expect("written");
    assert_eq!(counter_value(&read_counter(&path)), 0);
    // The folder is the test's own; a failed removal leaves a temp folder.
    let _ = std::fs::remove_dir_all(&dir);
}

/// `auto` accepts the empty and the composite form of a Pi 4, so it never
/// asks for a restart there; a board form left from another card does.
#[test]
fn auto_restarts_only_away_from_a_form_it_does_not_accept() {
    let mut hold = FakeHold::new(Hold::NotSeen);
    let facts = MachineFacts::new(Model::Pi4, Vec::new());
    let auto = applied_auto(&facts);
    let forms = auto.include.as_ref();
    for include in ["", COMPOSITE_INCLUDE, "# only a comment\n"] {
        assert_eq!(
            include_step(forms, include, 0, true, &mut hold),
            IncludeStep::Matches
        );
    }
    assert!(matches!(
        include_step(
            forms,
            "dtparam=composite=off\ndtoverlay=vc4-kms-dpi-generic\n",
            0,
            true,
            &mut hold
        ),
        IncludeStep::Restart { counter: 1, .. }
    ));
}

#[test]
fn the_notices_name_the_output_of_the_rule() {
    assert_eq!(RuleOutput::of_boot(Model::Pi4, false), RuleOutput::Hdmi);
    assert_eq!(RuleOutput::of_boot(Model::Pi4, true), RuleOutput::Composite);
    for model in [Model::Pi3, Model::Pi5, Model::Pc, Model::OtherArm] {
        assert_eq!(RuleOutput::of_boot(model, true), RuleOutput::Automatic);
    }
    assert_eq!(
        did_not_change_notice(RuleOutput::Hdmi),
        "The video output did not change. This start uses HDMI."
    );
    assert_eq!(
        did_not_change_notice(RuleOutput::Automatic),
        "The video output did not change. This start uses the automatic output."
    );
}
