//! The no-mode caps of a vc4 DPI output with no entry of the capability
//! table go through the policy and the validator and give no mode.

use neptron_modeline::policy::{PolicySettings, choose, decide};
use neptron_platform::UNMATCHED_VC4_DPI_CAPS;
use neptron_safety::validate;
use neptron_testkit::preset::monitor_preset;

use crate::harness::{PAL_239, SNES, source};

#[test]
fn the_no_mode_caps_give_no_mode_through_the_policy_and_the_validator() {
    let caps = UNMATCHED_VC4_DPI_CAPS;
    for preset in ["generic_15", "arcade_15", "arcade_31", "pc_31_120"] {
        let profile = monitor_preset(preset).unwrap();
        for game in [SNES, PAL_239, source(640, 480, 59_940)] {
            // A policy that refuses the caps outright gives no mode too.
            let Ok(plan) = decide(&game, &PolicySettings::default(), &profile, &caps) else {
                continue;
            };
            for (_, _, proposal) in plan.proposals() {
                assert!(
                    validate(&proposal.mode, &profile, &caps).is_err(),
                    "{preset} {game:?}: {:?}",
                    proposal.mode
                );
            }
            let choice = choose(&plan, |m| validate(m, &profile, &caps));
            assert!(choice.winner.is_none(), "{preset} {game:?}");
        }
    }
}
