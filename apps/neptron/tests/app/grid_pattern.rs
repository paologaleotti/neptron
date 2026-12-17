//! The grid pattern through the app: its plate shows the mode on the wire
//! and its line rate, from the same snapshot field as the Mode fact of the
//! Display page.

use neptron::pages::GRID_LABEL;
use neptron_types::Control;

use crate::rig::{Rig, in_child, test_name};

/// On `generic_15`, Settings > Display > Grid pattern shows `NEPTRON`, the
/// mode of the Display page and the line rate of the mode on the wire.
#[test]
#[ignore = "tier 2"]
fn the_plate_shows_the_live_mode_and_its_line_rate() {
    let test = test_name(
        module_path!(),
        "the_plate_shows_the_live_mode_and_its_line_rate",
    );
    in_child(&test, |dir| {
        let mut rig = Rig::new(dir);
        let config = rig.paths.config();
        std::fs::create_dir_all(&config).expect("the config folder");
        std::fs::write(
            config.join("global.toml"),
            "schema_version = 1\n\n[display]\nmonitor = \"generic_15\"\n",
        )
        .expect("the settings");
        rig.boot(None);
        rig.scanned();
        rig.focus("Settings");
        rig.tap(&[Control::A]);
        rig.focus("Display");
        rig.tap(&[Control::A]);
        let display = rig.shell().snapshot().display.clone().expect("a display");
        let wire = rig.display.active_mode().expect("a mode");
        assert_eq!(display.line_rate, neptron::shell::line_rate_text(&wire));
        assert!(display.mode.starts_with("320x240p "), "{}", display.mode);
        rig.focus(GRID_LABEL);
        rig.tap(&[Control::A]);
        rig.frames(2);
        assert_eq!(rig.screen(), "pattern/grid");
        let labels: Vec<String> = rig.tree().rows.into_iter().map(|r| r.label).collect();
        assert_eq!(
            labels,
            [
                "NEPTRON".to_owned(),
                display.mode,
                display.line_rate,
                "Back: return".to_owned(),
            ]
        );
        rig.finish();
    });
}
