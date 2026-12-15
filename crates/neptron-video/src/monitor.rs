use neptron_platform::EdidProfile;
use neptron_types::{GpuCaps, MonitorKind, MonitorProfile};

/// The end of the id of the no signal of a display that nobody named
/// ([`Monitor::no_screen_type`]): `<setting>@no_screen_type`.
pub const NO_SCREEN_TYPE_SUFFIX: &str = "@no_screen_type";

/// The monitor the engine drives: a profile, and where it comes from.
///
/// A profile built from EDID carries the monitor's highest pixel clock
/// beside it. The engine lowers the GPU caps to it before every call of the
/// policy and of the validator, so no caller can forget it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Monitor {
    /// A preset of `data/monitors` or a custom profile.
    Profile(MonitorProfile),
    /// A profile built from the EDID of the connected display: a CRT
    /// profile from its range limits, or a flat-panel profile from its
    /// listed modes.
    Edid(EdidProfile),
}

impl Monitor {
    /// A monitor that takes no mode: a CRT profile with no range, named
    /// `id`. The validator refuses every mode for it, so the engine sets
    /// none and turns the output off: no sync for any display.
    pub fn no_signal(id: String) -> Self {
        Self::Profile(MonitorProfile {
            id,
            kind: MonitorKind::Crt { ranges: Vec::new() },
        })
    }

    /// The no signal of a physical output with no usable EDID and no chosen
    /// Screen type under the setting `setting`: the id
    /// `<setting>@no_screen_type`, so a revert writes `setting` back and
    /// never a line rate.
    pub fn no_screen_type(setting: &str) -> Self {
        Self::no_signal(format!("{setting}{NO_SCREEN_TYPE_SUFFIX}"))
    }

    /// The monitor is the no signal of [`Monitor::no_screen_type`]. Nothing
    /// that the run knows names a line rate for the display, so the guard
    /// never tries one under a prompt either.
    pub fn lacks_screen_type(&self) -> bool {
        self.gives_no_signal() && self.profile().id.ends_with(NO_SCREEN_TYPE_SUFFIX)
    }

    /// The monitor takes no mode: a CRT profile with no range
    /// ([`Monitor::no_signal`]) or a flat panel with no mode.
    pub fn gives_no_signal(&self) -> bool {
        match &self.profile().kind {
            MonitorKind::Crt { ranges } => ranges.is_empty(),
            MonitorKind::FlatPanel { modes } => modes.is_empty(),
            MonitorKind::Tv { .. } => false,
        }
    }

    /// The monitor profile.
    pub fn profile(&self) -> &MonitorProfile {
        match self {
            Self::Profile(profile) => profile,
            Self::Edid(edid) => &edid.profile,
        }
    }

    /// The caps the policy and the validator get: `gpu` with the EDID
    /// pixel clock limit applied, or `gpu` unchanged for a profile.
    pub fn caps_for(&self, gpu: &GpuCaps) -> GpuCaps {
        match self {
            Self::Profile(_) => *gpu,
            Self::Edid(edid) => edid.limit_caps(gpu),
        }
    }
}

#[cfg(test)]
mod tests {
    use neptron_platform::TimingFormula;

    use super::*;

    const GPU: GpuCaps = GpuCaps {
        pclock_min_hz: 25_000_000,
        pclock_max_hz: 400_000_000,
        interlace: false,
        flip_per_field: false,
        pclock_grid: None,
        max_width: 4_096,
        max_height: 4_096,
    };

    #[test]
    fn a_display_with_no_screen_type_gives_no_signal() {
        let none = Monitor::no_screen_type("auto");
        assert_eq!(none.profile().id, "auto@no_screen_type");
        assert!(none.gives_no_signal());
        assert!(none.lacks_screen_type());
        assert!(!Monitor::no_signal("pc_31_120@no_signal".to_owned()).lacks_screen_type());
        let named = Monitor::Profile(MonitorProfile {
            id: "x@no_screen_type".to_owned(),
            kind: MonitorKind::Tv {
                standard: neptron_types::TvStandard::Ntsc,
            },
        });
        assert!(!named.lacks_screen_type(), "a profile that sends a signal");
    }

    fn profile() -> MonitorProfile {
        MonitorProfile {
            id: "edid_npt_0071".to_owned(),
            kind: MonitorKind::Crt { ranges: Vec::new() },
        }
    }

    #[test]
    fn an_edid_monitor_lowers_the_highest_pixel_clock() {
        let monitor = Monitor::Edid(EdidProfile {
            profile: profile(),
            pclock_max_hz: 140_000_000,
            formula: Some(TimingFormula::DefaultGtf),
            name: None,
        });
        let caps = monitor.caps_for(&GPU);
        assert_eq!(caps.pclock_max_hz, 140_000_000);
        assert_eq!(caps.pclock_min_hz, GPU.pclock_min_hz);
        assert_eq!(monitor.profile(), &profile());
    }

    #[test]
    fn an_edid_limit_above_the_gpu_keeps_the_gpu_limit() {
        let monitor = Monitor::Edid(EdidProfile {
            profile: profile(),
            pclock_max_hz: 500_000_000,
            formula: Some(TimingFormula::DefaultGtf),
            name: None,
        });
        assert_eq!(monitor.caps_for(&GPU), GPU);
    }

    #[test]
    fn a_monitor_with_no_signal_has_no_range() {
        let monitor = Monitor::no_signal("arcade_31@no_signal".to_owned());
        assert!(monitor.gives_no_signal());
        assert_eq!(monitor.profile().id, "arcade_31@no_signal");
        let tv = MonitorProfile {
            id: "tv".to_owned(),
            kind: MonitorKind::Tv {
                standard: neptron_types::TvStandard::Ntsc,
            },
        };
        assert!(!Monitor::Profile(tv).gives_no_signal());
    }

    #[test]
    fn a_profile_keeps_the_gpu_caps() {
        assert_eq!(Monitor::Profile(profile()).caps_for(&GPU), GPU);
    }
}
