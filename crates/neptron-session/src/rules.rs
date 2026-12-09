//! The owned core options whose value a fact of the launch picks, and the
//! scan rule of a tall frame that the same fact decides. Pure code.

use neptron_video::CableSignal;

/// An owned core option whose value a fact of the launch picks (the rule
/// options of the core data).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleOption<'a> {
    /// The signal of the cable of the display picks the value.
    Cable {
        /// The key of the core option.
        key: &'a str,
        /// The value for a VGA signal.
        vga: &'a str,
        /// The value for an interlaced signal.
        interlaced: &'a str,
    },
    /// The region of the file name of the game picks the value.
    Region {
        /// The key of the core option.
        key: &'a str,
        /// The value for a game with the region `pal`.
        pal: &'a str,
        /// The value for every other game.
        other: &'a str,
    },
}

/// What a launch decides from its one cable signal and the region of the
/// game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchRules {
    /// The value of each rule option, in the order of the rules.
    pub options: Vec<(String, String)>,
    /// The cable signal that decides the scan of a tall frame, for
    /// [`FrameRules::cable`](crate::FrameRules::cable). `None` when the
    /// line count decides.
    pub frame_cable: Option<CableSignal>,
}

impl LaunchRules {
    /// The values of `rules` and the scan rule for one `signal`, so the
    /// cable of the core and the scan of its frames come from one fact.
    /// `scan_by_cable` is the system data key `tall_frame_scan = "cable"`.
    /// `pal` is true for a game whose file name has the region `pal`.
    pub fn decide(
        rules: &[RuleOption<'_>],
        scan_by_cable: bool,
        pal: bool,
        signal: CableSignal,
    ) -> Self {
        let options = rules
            .iter()
            .map(|rule| match *rule {
                RuleOption::Cable {
                    key,
                    vga,
                    interlaced,
                } => match signal {
                    CableSignal::Vga => (key, vga),
                    CableSignal::Interlaced => (key, interlaced),
                },
                RuleOption::Region { key, pal: p, other } => (key, if pal { p } else { other }),
            })
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect();
        Self {
            options,
            frame_cable: scan_by_cable.then_some(signal),
        }
    }
}

#[cfg(test)]
mod tests {
    use neptron_libretro::{GameGeometry, Timing};
    use neptron_types::Rotation;

    use super::*;
    use crate::{FrameRules, source_geometry};

    const FLYCAST: [RuleOption<'static>; 2] = [
        RuleOption::Cable {
            key: "reicast_cable_type",
            vga: "VGA",
            interlaced: "TV (RGB)",
        },
        RuleOption::Region {
            key: "reicast_broadcast",
            pal: "PAL",
            other: "NTSC",
        },
    ];

    const GEOMETRY: GameGeometry = GameGeometry {
        base_width: 640,
        base_height: 480,
        max_width: 640,
        max_height: 640,
        aspect_milli: 1_333,
        aspect_from_core: true,
    };
    const TIMING: Timing = Timing {
        fps_mhz: 59_940,
        sample_rate_mhz: 44_100_000,
    };

    fn interlaced(rules: &LaunchRules, height: u16) -> bool {
        let frame = FrameRules {
            rotation: Rotation::R0,
            always_progressive: false,
            cable: rules.frame_cable,
        };
        source_geometry(640, height, &GEOMETRY, &TIMING, frame).interlaced
    }

    fn value<'a>(rules: &'a LaunchRules, key: &str) -> Option<&'a str> {
        rules
            .options
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    #[test]
    fn an_interlaced_cable_gives_a_tv_cable_and_an_interlaced_480_line_frame() {
        let rules = LaunchRules::decide(&FLYCAST, true, false, CableSignal::Interlaced);
        assert_eq!(value(&rules, "reicast_cable_type"), Some("TV (RGB)"));
        assert!(interlaced(&rules, 480));
    }

    #[test]
    fn a_vga_cable_gives_a_vga_cable_and_a_progressive_480_line_frame() {
        let rules = LaunchRules::decide(&FLYCAST, true, false, CableSignal::Vga);
        assert_eq!(value(&rules, "reicast_cable_type"), Some("VGA"));
        assert!(!interlaced(&rules, 480));
    }

    #[test]
    fn a_frame_of_288_lines_or_fewer_stays_progressive_with_both_signals() {
        for signal in [CableSignal::Vga, CableSignal::Interlaced] {
            let rules = LaunchRules::decide(&FLYCAST, true, false, signal);
            for height in [240, 288] {
                assert!(!interlaced(&rules, height), "{signal:?} {height}");
            }
        }
    }

    /// One signal goes into both decisions, so the cable of the core and
    /// the scan cannot differ.
    #[test]
    fn the_core_cable_and_the_scan_come_from_one_signal() {
        for signal in [CableSignal::Vga, CableSignal::Interlaced] {
            let rules = LaunchRules::decide(&FLYCAST, true, false, signal);
            assert_eq!(rules.frame_cable, Some(signal));
            let tv = value(&rules, "reicast_cable_type") == Some("TV (RGB)");
            assert_eq!(tv, interlaced(&rules, 480), "{signal:?}");
        }
    }

    #[test]
    fn a_system_of_the_line_rule_keeps_it_on_vga() {
        let rules = LaunchRules::decide(&FLYCAST, false, false, CableSignal::Vga);
        assert_eq!(rules.frame_cable, None);
        assert!(interlaced(&rules, 480));
    }

    #[test]
    fn the_region_of_the_file_name_picks_the_broadcast() {
        let pal = LaunchRules::decide(&FLYCAST, true, true, CableSignal::Interlaced);
        assert_eq!(value(&pal, "reicast_broadcast"), Some("PAL"));
        let other = LaunchRules::decide(&FLYCAST, true, false, CableSignal::Interlaced);
        assert_eq!(value(&other, "reicast_broadcast"), Some("NTSC"));
    }

    #[test]
    fn no_rules_give_no_values() {
        let rules = LaunchRules::decide(&[], true, true, CableSignal::Vga);
        assert!(rules.options.is_empty());
    }
}
