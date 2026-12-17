//! The display configuration of the guard: the detected output, the
//! monitor of the settings and the safe default.

use std::path::Path;

use neptron_platform::{
    ANALOG_CONNECTOR_KINDS, ANALOG_SUBCONNECTORS, Connector, ConnectorStatus, DisplayClass,
    EdidProfile, Matrix, Platform, ProfileError, caps_without_entry, display_class, listed_modes,
    panel_profile_on_wire, profile_for_display, profile_from_edid,
};
use neptron_types::{GpuCaps, Modeline, MonitorKind, OutputKind, TvStandard};
use neptron_video::{
    DisplayConfig, Monitor, NO_SCREEN_TYPE_SUFFIX, PolicySettings, SixtyHzGames, policy_settings,
    standard_for_game,
};

use crate::presets::Presets;
use crate::record::MonitorRef;

mod bound;
mod scanout;

pub use bound::DERIVED_ID_MARK;
pub use scanout::{scanout_layout, scanout_open_line, scanout_setting};

/// The preset of the safe start of a run that drives no wire (a `Virtual`
/// connector, or no DRM display): a 15 kHz profile, NTSC-timed modes
/// included. A physical output with no usable EDID and no chosen Screen
/// type gets no signal instead ([`NO_SCREEN_TYPE_ID`]).
pub const SAFE_START_PROFILE: &str = "generic_15";

/// The id part of the no signal of a physical output with no usable EDID
/// and no chosen Screen type (`<setting>@no_screen_type`): a wrong line
/// rate can harm an unknown tube, and only the user can name it.
pub const NO_SCREEN_TYPE_ID: &str = "no_screen_type";

/// The lowest pixel clock of a converter path, in hertz: the floor of an
/// unknown DP-to-VGA or HDMI-to-VGA converter, of HDMI and of the i915
/// DAC. Most active converters refuse a lower clock.
pub const CONVERTER_PCLOCK_MIN_HZ: u32 = 25_000_000;

/// The connector type of a virtual display (`vkms`, `virtio-gpu`): it has
/// no wire, so no tube can be on it.
pub const VIRTUAL_CONNECTOR_KIND: &str = "Virtual";

/// What `auto` drives on a physical output with no usable EDID and no
/// chosen Screen type, for the Display page.
pub const NO_SCREEN_TYPE_TEXT: &str = "No signal: set a Screen type";

/// The value of `display.monitor` and `display.output` that lets the
/// frontend decide.
pub const AUTO: &str = "auto";

/// The value of `display.monitor` that drives the connected display as a
/// flat panel in the modes its EDID lists, whatever its input type: the
/// choice for an LCD with a VGA input that the user wants in its native
/// mode.
pub const FLAT: &str = "flat";

/// The widest flat-panel mode the frontend sets, in pixels: 4K UHD. A
/// scanout buffer of 3840x2160 in XRGB8888 is 33 MB.
pub const PANEL_WIDTH_MAX_PX: u16 = 3_840;
/// The tallest flat-panel mode the frontend sets, in lines.
pub const PANEL_HEIGHT_MAX_PX: u16 = 2_160;

/// The widest scanout buffer of a CRT mode, in pixels: the super width of
/// the policy.
pub const CRT_BUFFER_WIDTH_PX: u16 = 2_560;
/// The tallest scanout buffer of a CRT mode, in lines: 576i and the 31 kHz
/// modes of a PC CRT.
pub const CRT_BUFFER_HEIGHT_PX: u16 = 1_200;

/// The standard of `display.tv = auto`, and the safe default of a TV
/// output: the owner's choice, and the standard of every 60 Hz console.
pub const TV_SAFE_STANDARD: TvStandard = TvStandard::Ntsc;

/// The id of the safe default with no signal when no safe default can be
/// made ([`Detected::safe_or_no_signal`]), and the id part of the one of a
/// named fixed-frequency preset (`<preset>@no_signal`).
pub const NO_SIGNAL_ID: &str = "no_signal";

/// The monitor identity of a connector that reports no EDID.
pub const NO_EDID_IDENTITY: &str = "none";

/// FNV-1a 64 of `bytes`: stable on every host and in every build.
fn fnv1a_64(bytes: &[u8]) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    bytes
        .iter()
        .fold(OFFSET, |hash, b| (hash ^ u64::from(*b)).wrapping_mul(PRIME))
}

/// What the guard starts with on a display ([`Detected::guard_start`]):
/// the boot and the replug give it to `Guard::boot`, `Guard::continue_boot`
/// and `Guard::replug`.
#[derive(Debug, Clone, PartialEq)]
pub struct GuardStart {
    /// The monitor of the settings, or the safe default when the settings
    /// give none ([`Self::wanted_error`]).
    pub wanted: Monitor,
    /// Why the settings give no monitor, for a notice.
    pub wanted_error: Option<MonitorError>,
    /// The safe default.
    pub safe: DisplayConfig,
    /// The wanted monitor is trusted by the class of the display.
    pub trusted: bool,
    /// The last known good that the guard may use
    /// ([`Detected::usable_last_known_good`]).
    pub last_known_good: Option<Monitor>,
}

/// What the frontend found about the outputs at start.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Detected {
    /// The connected outputs, by connector name.
    pub outputs: Vec<String>,
    /// The profile of the display by its class (`display_class` of
    /// `neptron-platform`): a CRT profile from the range limits, or a
    /// flat-panel profile of the listed modes that the system can send.
    /// It comes from the output in use; when no connected output has that
    /// name, from the first connected output that gives one.
    pub edid: Option<EdidProfile>,
    /// The flat-panel profile of the same EDID, whatever its class, for
    /// [`FLAT`].
    pub panel: Option<EdidProfile>,
    /// The capabilities of the GPU of that output, from the capability
    /// table, or from the driver and the connector kind when the table or
    /// the driver is missing (`caps_without_entry`); `None` when no
    /// connector was detected.
    pub caps: Option<GpuCaps>,
    /// The kind of link of that output, by the class rule: digital only
    /// for a flat panel on a digital link, else analog.
    pub output: OutputKind,
    /// The capabilities of that output as a digital link: `caps` with the
    /// digital limits of the table (`Matrix::caps_for_output`).
    pub digital_caps: Option<GpuCaps>,
    /// What the player must know about the fit of a flat panel: a panel
    /// mode above the limits, a panel with no mode that fits.
    pub notices: Vec<String>,
    /// The EDID of the named output that gives no profile, and why.
    pub edid_refused: Option<EdidRefused>,
    /// The FNV-1a 64 hash of the EDID of the named output, the connector
    /// the backend drives. `None` when it reports no EDID.
    pub edid_hash: Option<u64>,
    /// The TV standards of the connector in use, as the backend reads its
    /// `TV mode` property: `None` when it has none. A connector with the
    /// property takes only the modes of a TV profile, so every monitor of
    /// the run is a TV profile of one of these standards.
    pub tv: Option<Vec<TvStandard>>,
    /// The output is the composite output of the RP1 of a Raspberry Pi 5,
    /// whose encoder has no SECAM.
    pub rp1_composite: bool,
    /// The identity of the guard place that the run names in place of the
    /// EDID: `dpi-<board>-<answer>` on the `DPI` connector of a board,
    /// which gives no EDID, so that each monitor answer is its own place.
    pub place: Option<String>,
    /// The run drives no wire: the driven connector is a `Virtual`
    /// connector, or the run opened no DRM display (the desktop window, a
    /// test backend: [`Self::with_wire`]). No tube can be on it, so it
    /// keeps the 15 kHz safe start. `false` is the safe reading: a missing
    /// card or a connector that sysfs does not show is physical.
    pub no_wire: bool,
    /// The driven connector ends in a converter
    /// (`docs/spec/tube-choice.md`, section 3): a digital connector with an
    /// analog subconnector, with a display that gives an analog EDID, or a
    /// `DP` connector that reads `unknown`.
    pub converter: bool,
}

/// An EDID of the named output that gives no profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EdidRefused {
    /// The name of the connector, `DP-3`.
    pub connector: String,
    /// The FNV-1a 64 hash of the EDID, which names the monitor.
    pub edid_hash: u64,
    /// Why the EDID gives no profile.
    pub error: ProfileError,
}

/// A notice of the detection with its cause. Each run of a boot detects
/// the display again, so the owner of the run shows a notice only for a
/// cause that no earlier run of the boot showed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayNotice {
    /// What makes the notice: the same display gives the same cause in
    /// every run of a boot, another monitor gives another cause.
    pub cause: String,
    /// A line for the log only.
    pub log: Option<String>,
    /// The notice for the player, which the log also gets.
    pub text: Option<String>,
}

/// The driver of the composite output of the RP1 of a Raspberry Pi 5.
pub const RP1_COMPOSITE_DRIVER: &str = "drm-rp1-vec";

/// The monitor a setting names cannot be used.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MonitorError {
    /// No preset has this id.
    #[error("the monitor profile {0:?} is not installed; the safe default is used")]
    Unknown(String),
    /// `display.tv` names a standard that the TV output does not offer.
    #[error("the TV standard {0:?} is not offered by this output; the safe default is used")]
    TvStandard(String),
    /// The connector has a `TV mode` property with no standard that
    /// NEPTRON knows, so it takes no mode at all.
    #[error("the TV mode property of this output lists no standard that NEPTRON knows")]
    NoTvStandard,
    /// `flat` with no EDID that lists a mode the system can send.
    #[error(
        "the monitor profile \"flat\" needs a display that lists its modes; the safe default is used"
    )]
    NoPanel,
    /// A physical output with no usable EDID and no chosen Screen type: the
    /// output is off until the user names the monitor.
    #[error(
        "no Screen type is set and the display gives no usable EDID, so the output is off. Set [display] monitor in neptron.toml on the boot partition, for example generic_15 (a 15 kHz TV or arcade monitor) or pc_31_120 (a 31 kHz PC monitor)"
    )]
    NoScreenType,
    /// Neither the EDID nor the safe start preset is there.
    #[error(
        "no safe monitor profile: no EDID and no {SAFE_START_PROFILE} preset in the monitor folder"
    )]
    NoSafeProfile,
}

impl Detected {
    /// What `platform` shows for the output `output`, with the
    /// `subconnector` property of that output when the backend read it.
    ///
    /// A named output (the connector the backend drives, or the one the
    /// settings name) uses only its own EDID, whatever its status: a VGA
    /// output with no EDID is often `unknown`, and it must never get the
    /// profile of another display. A name that no connector has gives no
    /// EDID. Only `auto` takes the first connected display that gives a
    /// profile. An EDID that gives no profile is skipped; for the named
    /// output, [`Self::edid_refused`] says why.
    pub fn of(platform: &Platform, output: &str, subconnector: Option<&str>) -> Self {
        Self::of_on(platform, None, output, subconnector)
    }

    /// [`of`](Self::of) for the output `output` of `card`. Two cards can
    /// each have a connector of one name, and only the connector of the
    /// card that the backend drives gives the EDID and the capabilities.
    /// With no card, [`Platform::connector`] decides. With a card, `auto`
    /// and the list of outputs see only the connectors of that card.
    pub fn of_on(
        platform: &Platform,
        card: Option<&str>,
        output: &str,
        subconnector: Option<&str>,
    ) -> Self {
        Self::detect(platform, card, output, subconnector, true)
    }

    /// [`of_on`](Self::of_on) before the display opens, for the caps and
    /// the buffers of the open. No probe has run yet, so every `DP`
    /// connector reads `unknown`: such a connector gets the floor of a
    /// converter, but its display is classed by its EDID, as a probed
    /// connector is. The read after the open applies the whole rule, and
    /// the open narrows its caps to the policy caps of that read before
    /// any mode is set.
    pub fn of_before_probe(platform: &Platform, card: Option<&str>, output: &str) -> Self {
        Self::detect(platform, card, output, None, false)
    }

    /// [`of_before_probe`](Self::of_before_probe) of the platform under
    /// `sysfs`, as [`read_on`](Self::read_on) reads it.
    pub fn read_before_probe(sysfs: &Path, card: Option<&str>, output: &str) -> Self {
        // A root that cannot be read classes the output as one with no
        // connector, which is a physical output.
        let platform = neptron_platform::detect(sysfs).unwrap_or_default();
        Self::of_before_probe(&platform, card, output)
    }

    /// [`of_on`](Self::of_on), with `probed` false before the probe of
    /// the open: a `DP` that reads `unknown` is then no proof of a
    /// converter for the class of its display.
    fn detect(
        platform: &Platform,
        card: Option<&str>,
        output: &str,
        subconnector: Option<&str>,
        probed: bool,
    ) -> Self {
        let connected: Vec<_> = platform
            .connectors
            .iter()
            .filter(|c| {
                c.status == ConnectorStatus::Connected && card.is_none_or(|card| c.card == card)
            })
            .collect();
        let named = platform.connector(card, output);
        let mut edid_refused = None;
        let (source, edid) = match named {
            Some(c) => (
                Some(c),
                profile_of(c, subconnector, probed).unwrap_or_else(|refused| {
                    edid_refused = Some(refused);
                    None
                }),
            ),
            None if output == AUTO => connected
                .iter()
                .find_map(|c| {
                    profile_of(c, None, probed)
                        .ok()
                        .flatten()
                        .map(|p| (Some(*c), Some(p)))
                })
                .unwrap_or((None, None)),
            None => (None, None),
        };
        let chosen = named.or(source).or_else(|| connected.first().copied());
        let matrix = Matrix::builtin().ok();
        let gpu = chosen.and_then(|c| Some((platform.gpu_of(c)?, c.kind.as_str())));
        // With no entry, no table or no driver, what is known of the
        // connector decides, so a DPI of a Pi never gets the caps of a PC.
        let caps = chosen.map(|c| match (platform.gpu_of(c), matrix.as_ref()) {
            (Some(g), Some(m)) => m.caps_for(g, &c.kind),
            (g, _) => caps_without_entry(
                g.and_then(|g| g.driver.as_deref()),
                g.is_some_and(|g| g.pci_id.is_some()),
                &c.kind,
            ),
        });
        let digital_caps = gpu.and_then(|(g, kind)| {
            Some(
                matrix
                    .as_ref()?
                    .caps_for_output(g, kind, OutputKind::Digital),
            )
        });
        let driven = named.or(source);
        let converter = driven.is_some_and(|c| {
            let sub = if Some(c) == named { subconnector } else { None };
            ends_in_converter(c, sub)
        });
        let output = if converter && probed {
            OutputKind::Analog
        } else {
            source
                .and_then(|c| {
                    let sub = if Some(c) == named { subconnector } else { None };
                    display_class(&c.kind, sub, c.edid.as_deref()?).ok()
                })
                .map_or(OutputKind::Analog, DisplayClass::output_kind)
        };
        let edid_hash = named
            .and_then(|c| c.edid.as_deref())
            .filter(|e| !e.is_empty())
            .map(fnv1a_64);
        let rp1_composite = named
            .and_then(|c| platform.gpu_of(c))
            .is_some_and(|g| g.driver.as_deref() == Some(RP1_COMPOSITE_DRIVER));
        let no_wire = driven.is_some_and(|c| c.kind == VIRTUAL_CONNECTOR_KIND);
        // The wire decides the floor, not the input bit of the EDID: a
        // digital EDID read through a converter or on a VGA pin can list
        // 15 kHz modes that reach a deflection.
        let analog_wire = output == OutputKind::Analog || converter;
        let panel = source
            .and_then(|c| c.edid.as_deref())
            .and_then(|e| panel_profile_on_wire(e, analog_wire).ok());
        Self {
            outputs: connected.iter().map(|c| c.name.clone()).collect(),
            edid,
            panel,
            caps,
            output,
            digital_caps,
            notices: Vec::new(),
            edid_refused,
            edid_hash,
            tv: None,
            rp1_composite,
            place: None,
            no_wire,
            converter,
        }
    }

    /// `self` for a run whose backend drives a connector of a DRM card
    /// (`drives_wire`, [`crate::shell::Runtime::drives_wire`]), or not: a
    /// run that opened no DRM display drives no wire ([`Self::no_wire`]).
    #[must_use]
    pub fn with_wire(self, drives_wire: bool) -> Self {
        Self {
            no_wire: self.no_wire || !drives_wire,
            ..self
        }
    }

    /// `self` with the TV standards of the connector in use, as the backend
    /// reads them after the open (`None`: no `TV mode` property).
    #[must_use]
    pub fn with_tv(self, tv: Option<Vec<TvStandard>>) -> Self {
        Self { tv, ..self }
    }

    /// `self` with the identity of the guard place that the run names
    /// (`None`: the identity of the EDID).
    #[must_use]
    pub fn with_place(self, place: Option<String>) -> Self {
        Self { place, ..self }
    }

    /// Whether the output in use is a TV: its connector has the `TV mode`
    /// property.
    pub fn is_tv(&self) -> bool {
        self.tv.is_some()
    }

    /// Whether `standard` can be set on the TV output.
    pub fn offers(&self, standard: TvStandard) -> bool {
        self.tv.as_ref().is_some_and(|s| s.contains(&standard))
    }

    /// The identity of the physical monitor on the driven connector, for
    /// the guard record: `edid-` and the hash of its EDID in 16 hex
    /// digits, or `none` with no EDID. The hash covers the serial number,
    /// so two monitors of one model differ. A place that the run names
    /// ([`Self::with_place`]) comes first.
    pub fn identity(&self) -> String {
        if let Some(place) = &self.place {
            return place.clone();
        }
        match self.edid_hash {
            Some(hash) => format!("edid-{hash:016x}"),
            None => NO_EDID_IDENTITY.to_owned(),
        }
    }

    /// Reads the platform under `sysfs`. A root that cannot be read (a
    /// desktop, a test) gives nothing detected: a physical output with no
    /// EDID, unless [`Self::with_wire`] says that the run drives no wire.
    pub fn read(sysfs: &Path, output: &str, subconnector: Option<&str>) -> Self {
        Self::read_on(sysfs, None, output, subconnector)
    }

    /// [`read`](Self::read) for the output `output` of `card`
    /// ([`of_on`](Self::of_on)).
    pub fn read_on(
        sysfs: &Path,
        card: Option<&str>,
        output: &str,
        subconnector: Option<&str>,
    ) -> Self {
        // A root that cannot be read classes the output as one with no
        // connector, which is a physical output.
        let platform = neptron_platform::detect(sysfs).unwrap_or_default();
        Self::of_on(&platform, card, output, subconnector)
    }

    /// Cuts the flat-panel profiles to the modes that `caps` and the
    /// panel buffer limits allow. A panel whose preferred mode does not fit
    /// starts in its largest mode that fits, with a notice; a panel with no
    /// mode that fits gives no profile, with a notice.
    pub fn fit_to(&mut self, caps: &GpuCaps) {
        let limits = format!(
            "{}x{} at {} MHz",
            caps.max_width.min(PANEL_WIDTH_MAX_PX),
            caps.max_height.min(PANEL_HEIGHT_MAX_PX),
            caps.pclock_max_hz / 1_000_000
        );
        let mut notices = Vec::new();
        for slot in [&mut self.edid, &mut self.panel] {
            let Some(profile) = slot.take() else {
                continue;
            };
            match profile.fit_panel(caps, PANEL_WIDTH_MAX_PX, PANEL_HEIGHT_MAX_PX) {
                Some(fit) => {
                    if let (Some(native), Some(shown)) =
                        (fit.native_left_out, fit.profile.panel_mode())
                    {
                        notices.push(format!(
                            "The panel's native mode {} is above what this system sends ({limits}). It runs at {}.",
                            mode_text(&native),
                            mode_text(shown)
                        ));
                    }
                    *slot = Some(fit.profile);
                }
                None => notices.push(format!(
                    "The panel lists no mode that this system sends ({limits})."
                )),
            }
        }
        notices.dedup();
        self.notices.extend(notices);
    }

    /// The notice of `error`, the error of the monitor that `setting`
    /// names, with its cause. `safe` is the monitor that the run uses in
    /// its place: the text says what it is and what to do.
    pub fn wanted_error_notice(
        &self,
        error: &MonitorError,
        setting: &str,
        safe: &Monitor,
    ) -> DisplayNotice {
        let start = match error {
            MonitorError::Unknown(id) => Some(format!("The Screen type \"{id}\" is not installed")),
            MonitorError::NoPanel => {
                Some("The Screen type flat needs a display that lists its modes".to_owned())
            }
            MonitorError::TvStandard(_)
            | MonitorError::NoTvStandard
            | MonitorError::NoScreenType
            | MonitorError::NoSafeProfile => None,
        };
        let full = match (start, outcome_text(safe)) {
            (Some(start), Some(end)) => format!("{start}, so {end}"),
            _ => error.to_string(),
        };
        let text = crate::video_start::fit_notice(&full);
        DisplayNotice {
            cause: format!("monitor_error:{setting}:{error}"),
            log: (text != full).then(|| format!("display: {full}")),
            text: Some(text),
        }
    }

    /// The notices of this detection under `setting`, the Screen type of
    /// the run, each with its cause.
    ///
    /// An EDID that gives no profile is a notice only with no chosen
    /// Screen type (`auto` or a name that no preset has): a chosen preset
    /// is the authority and the EDID only narrows it, `flat` takes the
    /// panel modes of the EDID or gives its own notice with none, and a TV
    /// output takes `display.tv`. Then the log alone gets the reason. The
    /// cause holds which of the two it is, so a change of the Screen type
    /// in the boot shows the notice.
    pub fn display_notices(&self, presets: &Presets, setting: &str) -> Vec<DisplayNotice> {
        let refused = self.edid_refused.iter().map(|r| {
            let cause = format!("edid_no_profile:{}:{:016x}", r.connector, r.edid_hash);
            let reason = format!(
                "display: the EDID of {} gives no profile ({})",
                r.connector, r.error
            );
            let chosen = if self.is_tv() {
                Some("the TV output uses display.tv".to_owned())
            } else if setting == FLAT && self.panel.is_none() {
                Some("the Screen type flat is set, with no panel modes".to_owned())
            } else if setting == FLAT || presets.get(setting).is_some() {
                Some(format!("the Screen type {setting} is used"))
            } else {
                None
            };
            match chosen {
                Some(chosen) => DisplayNotice {
                    cause: format!("{cause}:log"),
                    log: Some(format!("{reason}; {chosen}")),
                    text: None,
                },
                None => DisplayNotice {
                    cause: format!("{cause}:notice"),
                    log: Some(reason),
                    text: Some(edid_refused_text(&r.connector, self.no_wire)),
                },
            }
        });
        let fit = self.notices.iter().map(|text| DisplayNotice {
            cause: format!("panel_fit:{text}"),
            log: None,
            text: Some(text.clone()),
        });
        refused.chain(fit).collect()
    }

    /// The safe default for the detected output, with the picture mode
    /// `auto` and the refresh rate `exact` (Auto). `setting` is the value of
    /// `display.monitor` at boot.
    ///
    /// - `auto` or `flat`, or a name that no preset has, on a CRT that
    ///   gives EDID: its range profile; on a converter path, no signal
    ///   (`<setting>@no_screen_type`), so the EDID profile needs a Keep.
    /// - A trusted flat panel ([`Self::trusts`] for `setting`): the panel
    ///   in its native mode.
    /// - A named CRT preset: a profile whose every mode is a mode of the
    ///   preset (`bound::safe_for_preset`): the analog EDID profile inside
    ///   it, the preset inside the EDID, their common part, or else the
    ///   15 kHz safe start or the 15 kHz ranges of the preset. A named
    ///   preset says which monitor is on the wire: a 15 kHz CRT can be
    ///   behind an adapter, a KVM or an EDID dongle that shows the EDID of
    ///   another display, digital or analog.
    /// - A named preset with no CRT range, such as a custom panel or TV
    ///   profile, bounds no line rate: the 15 kHz safe start.
    /// - Every other case, with no chosen Screen type and no usable EDID:
    ///   no signal ([`Self::no_screen_type`]).
    ///
    /// A TV output overrides all of these: its safe default is the TV
    /// profile of NTSC ([`TV_SAFE_STANDARD`]), or of the first standard it
    /// offers when it does not offer NTSC. A connector with the `TV mode`
    /// property takes no other mode.
    ///
    /// # Errors
    ///
    /// [`MonitorError::NoSafeProfile`], and [`MonitorError::NoTvStandard`]
    /// for a TV output that offers no standard: it would refuse every
    /// profile, so none is given.
    pub fn safe(&self, presets: &Presets, setting: &str) -> Result<DisplayConfig, MonitorError> {
        if let Some(offered) = &self.tv {
            let standard = if offered.contains(&TV_SAFE_STANDARD) {
                TV_SAFE_STANDARD
            } else {
                *offered.first().ok_or(MonitorError::NoTvStandard)?
            };
            return Ok(DisplayConfig {
                monitor: Monitor::Profile(standard.profile()),
                settings: safe_settings(),
            });
        }
        let named = match setting {
            AUTO | FLAT => None,
            id => presets.get(id),
        };
        let monitor = match (&self.edid, named) {
            (Some(edid), None) if !is_panel(edid) && !self.converter => Monitor::Edid(edid.clone()),
            (Some(edid), _) if self.trusts(setting) => Monitor::Edid(edid.clone()),
            (edid, Some(preset)) => bound::safe_for_preset(
                preset,
                edid.as_ref().filter(|e| !is_panel(e)),
                safe_start(presets)?,
            ),
            _ => self.no_screen_type(presets, setting)?,
        };
        Ok(DisplayConfig {
            monitor,
            settings: safe_settings(),
        })
    }

    /// The monitor of a display with no usable EDID and no chosen Screen
    /// type under `setting`: no signal, with the id
    /// `<setting>@no_screen_type`, so a revert writes `setting` back and
    /// never a line rate. A run that drives no wire
    /// ([`Self::no_wire`]) keeps the 15 kHz safe start.
    ///
    /// # Errors
    ///
    /// [`MonitorError::NoSafeProfile`] for a run with no wire and no
    /// `generic_15` preset.
    pub fn no_screen_type(
        &self,
        presets: &Presets,
        setting: &str,
    ) -> Result<Monitor, MonitorError> {
        if self.no_wire {
            return safe_start(presets);
        }
        Ok(Monitor::no_screen_type(setting))
    }

    /// [`Detected::safe`], or no signal ([`Monitor::no_signal`]) when it
    /// fails: during a run the safe default before belongs to the monitor
    /// before, so it never stays. The error comes back for the log.
    pub fn safe_or_no_signal(
        &self,
        presets: &Presets,
        setting: &str,
    ) -> (DisplayConfig, Option<MonitorError>) {
        match self.safe(presets, setting) {
            Ok(safe) => (safe, None),
            Err(e) => (
                DisplayConfig {
                    monitor: Monitor::no_signal(NO_SIGNAL_ID.to_owned()),
                    settings: safe_settings(),
                },
                Some(e),
            ),
        }
    }

    /// What the guard starts with under `setting` (the Screen type of the
    /// run) and `tv` (the value of `display.tv`), with `last_known_good`
    /// from the record of the place.
    ///
    /// # Errors
    ///
    /// The error of [`Self::safe`]: no safe default can be made.
    pub fn guard_start(
        &self,
        presets: &Presets,
        setting: &str,
        tv: &str,
        last_known_good: Option<Monitor>,
    ) -> Result<GuardStart, MonitorError> {
        let safe = self.safe(presets, setting)?;
        let (wanted, wanted_error) = match self.wanted(setting, tv, presets) {
            Ok(monitor) => (monitor, None),
            Err(e) => (safe.monitor.clone(), Some(e)),
        };
        Ok(GuardStart {
            wanted,
            wanted_error,
            trusted: self.trusts(setting),
            last_known_good: self.usable_last_known_good(presets, setting, last_known_good),
            safe,
        })
    }

    /// The last known good that the guard may use under `setting`, the
    /// value of `display.monitor`. A named CRT preset says which monitor is
    /// on the wire, so a last known good outside it
    /// (`bound::within_preset`) is not used: a revert to it would drive that
    /// monitor out of its ranges and write the other monitor to the
    /// settings. The guard then falls back to the safe default of the
    /// preset. The record keeps the entry of the place. With no chosen
    /// Screen type (`auto`, `flat`, a name with no preset) only a line rate
    /// that an EDID can allow counts: a last known good with a CRT range
    /// under 30 kHz is not used, because nobody named that line rate. A TV
    /// output ignores `display.monitor`.
    pub fn usable_last_known_good(
        &self,
        presets: &Presets,
        setting: &str,
        last_known_good: Option<Monitor>,
    ) -> Option<Monitor> {
        let named = match setting {
            AUTO | FLAT => None,
            id => presets.get(id),
        };
        match named {
            Some(preset) if !self.is_tv() => {
                last_known_good.filter(|monitor| bound::within_preset(monitor, preset))
            }
            None if !self.is_tv() && !self.no_wire => {
                last_known_good.filter(bound::at_or_above_edid_floor)
            }
            _ => last_known_good,
        }
    }

    /// Whether the display on the driven connector is trusted by its class
    /// when `display.monitor` is `setting`, so a boot drives it with no
    /// prompt:
    ///
    /// - a TV output: it takes only the fixed modes of its standards;
    /// - a flat panel on a digital link whose EDID the driven connector
    ///   reports, with `setting` `auto` or `flat`. A named preset is never
    ///   trusted.
    pub fn trusts(&self, setting: &str) -> bool {
        self.is_tv() || (self.trusted_panel() && matches!(setting, AUTO | FLAT))
    }

    /// The driven connector is a digital link to a flat panel. The output
    /// kind is digital only for a digital connector with no analog
    /// subconnector and an EDID with a digital input
    /// (`DisplayClass::output_kind`).
    fn trusted_panel(&self) -> bool {
        self.output == OutputKind::Digital && self.edid_hash.is_some() && self.auto_is_panel()
    }

    /// The monitor that `name` (a value of `display.monitor`) gives:
    /// `auto` is the profile of the detected display, or with no EDID the
    /// monitor of [`Self::no_screen_type`].
    ///
    /// # Errors
    ///
    /// [`MonitorError::Unknown`] for an id with no preset,
    /// [`MonitorError::NoPanel`] for [`FLAT`] with no panel profile,
    /// [`MonitorError::NoSafeProfile`] for `auto` with neither.
    pub fn monitor(&self, name: &str, presets: &Presets) -> Result<Monitor, MonitorError> {
        match name {
            AUTO => match &self.edid {
                Some(edid) => Ok(Monitor::Edid(edid.clone())),
                None => self.no_screen_type(presets, AUTO),
            },
            FLAT => self
                .panel
                .clone()
                .map(Monitor::Edid)
                .ok_or(MonitorError::NoPanel),
            _ => presets
                .get(name)
                .cloned()
                .map(Monitor::Profile)
                .ok_or_else(|| MonitorError::Unknown(name.to_owned())),
        }
    }

    /// The monitor that the settings ask for: on a TV output the TV profile
    /// of `tv` (a value of `display.tv`, `auto` is NTSC), and `monitor` has
    /// no effect; on any other output the monitor that `monitor` (a value
    /// of `display.monitor`) gives ([`Self::monitor`]).
    ///
    /// # Errors
    ///
    /// [`MonitorError::TvStandard`] for a standard that the TV output does
    /// not offer, or a value that names none; the errors of
    /// [`Self::monitor`] elsewhere.
    pub fn wanted(
        &self,
        monitor: &str,
        tv: &str,
        presets: &Presets,
    ) -> Result<Monitor, MonitorError> {
        if !self.is_tv() {
            return self.monitor(monitor, presets);
        }
        tv_standard(tv)
            .filter(|s| self.offers(*s))
            .map(|s| Monitor::Profile(s.profile()))
            .ok_or_else(|| MonitorError::TvStandard(tv.to_owned()))
    }

    /// The monitor of a game of `game_mhz` when the settings want
    /// `wanted`: on a TV, the profile of the standard of the game
    /// (`standard_for_game`), when this output offers it. Every other
    /// monitor, and a standard the output does not offer, stays `wanted`.
    pub fn game_monitor(&self, wanted: Monitor, games: SixtyHzGames, game_mhz: u32) -> Monitor {
        let standard = match &wanted.profile().kind {
            MonitorKind::Tv { standard } => *standard,
            MonitorKind::Crt { .. } | MonitorKind::FlatPanel { .. } => return wanted,
        };
        let game = standard_for_game(standard, games, game_mhz);
        if game != standard && self.offers(game) {
            Monitor::Profile(game.profile())
        } else {
            wanted
        }
    }

    /// Whether `auto` gives a flat panel.
    pub fn auto_is_panel(&self) -> bool {
        self.edid.as_ref().is_some_and(is_panel)
    }

    /// The monitor of a guard record entry again: a preset by its id, or
    /// a profile of the connected display's EDID when its id matches, or a
    /// safe default made from a named preset when the display and the
    /// presets make the same one again.
    ///
    /// On a TV output only the TV profile of a standard it offers comes
    /// back, and on any other output never a TV profile: a connector with
    /// the `TV mode` property takes no other mode, and one without it
    /// cannot set a standard.
    pub fn rebuild(&self, presets: &Presets, entry: &MonitorRef) -> Option<Monitor> {
        let (MonitorRef::Profile { id } | MonitorRef::Edid { id }) = entry;
        if let Some(named) = bound::named_preset_of(id) {
            return self
                .safe(presets, named)
                .ok()
                .map(|safe| safe.monitor)
                .filter(|monitor| &monitor.profile().id == id);
        }
        match entry {
            MonitorRef::Profile { id } => match TvStandard::from_profile_id(id) {
                Some(standard) if self.offers(standard) => {
                    Some(Monitor::Profile(standard.profile()))
                }
                Some(_) => None,
                None if self.is_tv() => None,
                None => presets.get(id).cloned().map(Monitor::Profile),
            },
            MonitorRef::Edid { .. } if self.is_tv() => None,
            MonitorRef::Edid { id } => [&self.edid, &self.panel]
                .into_iter()
                .flatten()
                .find(|e| &e.profile.id == id)
                .cloned()
                .map(Monitor::Edid),
        }
    }

    /// The value of `display.monitor` that names `monitor`: its preset id,
    /// `auto` for the profile the detection gives, `flat` for the panel
    /// profile of a display that the detection drives as a CRT. A TV
    /// profile is `auto`: `display.tv` names it ([`tv_setting`]). A safe
    /// default made from a named preset (its id holds
    /// [`DERIVED_ID_MARK`]) is that preset's id, never `auto`: the next
    /// boot must make the same safe default again. The no signal of a
    /// display with no Screen type is the setting it was made for.
    pub fn monitor_setting(&self, monitor: &Monitor) -> String {
        if tv_setting(monitor).is_some() {
            return AUTO.to_owned();
        }
        // The setting of a no signal with no Screen type can hold the mark
        // of a derived id itself, so the suffix goes first.
        if let Some(setting) = monitor.profile().id.strip_suffix(NO_SCREEN_TYPE_SUFFIX)
            && monitor.lacks_screen_type()
        {
            return setting.to_owned();
        }
        if let Some(named) = bound::named_preset_of(&monitor.profile().id) {
            return named.to_owned();
        }
        match monitor {
            Monitor::Profile(profile) => profile.id.clone(),
            Monitor::Edid(edid) if self.edid.as_ref() == Some(edid) => AUTO.to_owned(),
            Monitor::Edid(edid) if is_panel(edid) => FLAT.to_owned(),
            Monitor::Edid(_) => AUTO.to_owned(),
        }
    }

    /// What `auto` drives, for the display panel: the panel's name and the
    /// mode it starts in, the name of a CRT that gives EDID, the safe
    /// start profile of a run with no wire, or [`NO_SCREEN_TYPE_TEXT`].
    pub fn auto_text(&self) -> String {
        match &self.edid {
            Some(edid) => describe(edid),
            None if self.no_wire => SAFE_START_PROFILE.to_owned(),
            None => NO_SCREEN_TYPE_TEXT.to_owned(),
        }
    }

    /// What `flat` drives, for the display panel; `None` when there is no
    /// panel profile.
    pub fn flat_text(&self) -> Option<String> {
        self.panel.as_ref().map(describe)
    }

    /// The kind of link that `name` (a value of `display.monitor`) drives:
    /// digital only when the output is a digital link to a flat panel and
    /// `name` gives that panel (`auto` or `flat`). A CRT preset on a
    /// digital output is ambiguous, so it is analog, and `flat` on an
    /// analog output stays analog.
    pub fn output_for(&self, name: &str) -> OutputKind {
        match (self.output, name) {
            (OutputKind::Digital, AUTO | FLAT) => OutputKind::Digital,
            _ => OutputKind::Analog,
        }
    }

    /// The caps the policy and the validator get from a display opened
    /// with `opened`. When the output in use is analog, the highest pixel
    /// clock and the largest mode are cut to the analog caps of the table,
    /// so no CRT path runs with the digital limits: a DAC that the kernel
    /// reports only after the display opened, or a digital adapter with no
    /// EDID. The clock grid of the table stays when `opened` has none. A
    /// converter path has a lowest pixel clock of at least
    /// [`CONVERTER_PCLOCK_MIN_HZ`]. A digital output keeps `opened`.
    pub fn policy_caps(&self, opened: &GpuCaps) -> GpuCaps {
        if self.output == OutputKind::Digital {
            return *opened;
        }
        let analog = self.caps.unwrap_or(neptron_platform::UNKNOWN_GPU_CAPS);
        GpuCaps {
            pclock_min_hz: self.converter_floor(opened.pclock_min_hz),
            pclock_max_hz: opened.pclock_max_hz.min(analog.pclock_max_hz),
            max_width: opened.max_width.min(analog.max_width),
            max_height: opened.max_height.min(analog.max_height),
            // A backend that does not carry the grid must not turn a DPI
            // into an output of free clocks.
            pclock_grid: opened.pclock_grid.or(analog.pclock_grid),
            ..*opened
        }
    }

    /// The caps of the KMS display for `name` (a value of
    /// `display.monitor`), with the scanout buffer size as the largest
    /// mode. An analog output gets the table's caps and buffers of
    /// 2560x1200 at most, as before panels. A digital link to a flat panel
    /// gets the table's digital limits, and buffers that also hold the
    /// panel's largest listed mode within the panel limits, so no listed
    /// mode is refused for its size. Each value is cut to the caps. With
    /// no table entry, the unknown-GPU caps. A converter path has the
    /// floor of [`Self::policy_caps`].
    pub fn backend_caps(&self, name: &str) -> GpuCaps {
        let digital = self.output_for(name) == OutputKind::Digital;
        let caps = if digital {
            self.digital_caps.or(self.caps)
        } else {
            self.caps
        }
        .unwrap_or(neptron_platform::UNKNOWN_GPU_CAPS);
        let (panel_w, panel_h) = if digital {
            self.panel_size().unwrap_or((0, 0))
        } else {
            (0, 0)
        };
        GpuCaps {
            pclock_min_hz: self.converter_floor(caps.pclock_min_hz),
            max_width: caps.max_width.min(CRT_BUFFER_WIDTH_PX.max(panel_w)),
            max_height: caps.max_height.min(CRT_BUFFER_HEIGHT_PX.max(panel_h)),
            ..caps
        }
    }

    /// `pclock_min_hz`, raised to [`CONVERTER_PCLOCK_MIN_HZ`] on a
    /// converter path.
    fn converter_floor(&self, pclock_min_hz: u32) -> u32 {
        if self.converter {
            pclock_min_hz.max(CONVERTER_PCLOCK_MIN_HZ)
        } else {
            pclock_min_hz
        }
    }

    /// Whether the display that `name` (a value of `display.monitor`)
    /// gives is a CRT, for the connector rule of the backend: a preset of
    /// the CRT kind, or `auto` with no flat-panel profile.
    pub fn is_crt(&self, name: &str, presets: &Presets) -> bool {
        match name {
            FLAT => self.panel.is_none(),
            AUTO => !self.edid.as_ref().is_some_and(is_panel),
            _ => !presets
                .get(name)
                .is_some_and(|p| matches!(p.kind, MonitorKind::FlatPanel { .. })),
        }
    }

    /// The largest flat-panel mode within the panel limits that a profile
    /// of this detection can ask for, as width and height: the scanout
    /// buffers must hold it. `None` when there is no panel profile.
    pub fn panel_size(&self) -> Option<(u16, u16)> {
        let modes = [&self.edid, &self.panel]
            .into_iter()
            .flatten()
            .filter_map(|e| match &e.profile.kind {
                MonitorKind::FlatPanel { modes } => Some(modes),
                MonitorKind::Crt { .. } | MonitorKind::Tv { .. } => None,
            })
            .flatten()
            .filter(|m| m.hactive <= PANEL_WIDTH_MAX_PX && m.vactive <= PANEL_HEIGHT_MAX_PX);
        modes.fold(None, |size, m| {
            let (w, h) = size.unwrap_or((0, 0));
            Some((w.max(m.hactive), h.max(m.vactive)))
        })
    }
}

/// The end of a display notice when the output is off, with what to do.
const OFF_TEXT: &str = "the output is off. Set the Screen type: [display] monitor in neptron.toml.";

/// The end of a display notice when the 15 kHz safe start is used.
const SAFE_START_TEXT: &str =
    "the 15 kHz safe start is used. Set the Screen type in Settings > Display.";

/// The end of a display notice when the profile of the EDID is used.
const EDID_TEXT: &str =
    "the profile of the EDID is used. Set the Screen type in Settings > Display.";

/// The end of a display notice for `monitor`, the monitor that the run
/// uses: `None` for a monitor that no text names.
fn outcome_text(monitor: &Monitor) -> Option<&'static str> {
    if monitor.gives_no_signal() {
        Some(OFF_TEXT)
    } else if matches!(monitor, Monitor::Edid(_)) {
        Some(EDID_TEXT)
    } else if monitor.profile().id == SAFE_START_PROFILE {
        Some(SAFE_START_TEXT)
    } else {
        None
    }
}

/// The notice of an EDID of `connector` that gives no profile, with no
/// chosen Screen type: on a physical output the output is off, and a run
/// that drives no wire (`no_wire`) uses the 15 kHz safe start.
fn edid_refused_text(connector: &str, no_wire: bool) -> String {
    let end = if no_wire { SAFE_START_TEXT } else { OFF_TEXT };
    format!("The EDID of {connector} is not usable and no Screen type is set, so {end}")
}

/// Whether a connector whose `TV mode` property offers `tv` (`None`: no
/// such property) can show a picture. A property that lists no standard
/// NEPTRON knows makes every mode refused (ADR 0012), so such a connector
/// is no usable display.
pub fn usable_tv_output(tv: Option<&[TvStandard]>) -> bool {
    tv.is_none_or(|standards| !standards.is_empty())
}

/// The standard that `value` (a value of `display.tv`) names: `auto` is
/// [`TV_SAFE_STANDARD`].
pub fn tv_standard(value: &str) -> Option<TvStandard> {
    if value == AUTO {
        Some(TV_SAFE_STANDARD)
    } else {
        TvStandard::from_key(value)
    }
}

/// The value of `display.tv` that names `monitor`, the key of its
/// standard; `None` for a monitor that is no TV profile.
pub fn tv_setting(monitor: &Monitor) -> Option<&'static str> {
    match &monitor.profile().kind {
        MonitorKind::Tv { standard } => Some(standard.key()),
        MonitorKind::Crt { .. } | MonitorKind::FlatPanel { .. } => None,
    }
}

/// The profile of the EDID of `connector`: `None` with no EDID, and why
/// when its EDID gives none. `probed` is false before the probe of the
/// open ([`Detected::of_before_probe`]).
fn profile_of(
    connector: &Connector,
    subconnector: Option<&str>,
    probed: bool,
) -> Result<Option<EdidProfile>, EdidRefused> {
    let Some(edid) = connector.edid.as_deref() else {
        return Ok(None);
    };
    // A converter path is analog whatever the input bit of its EDID says:
    // a DP that reads `unknown` has no subconnector that shows the DAC.
    let profile = if probed && ends_in_converter(connector, subconnector) {
        profile_from_edid(edid)
    } else {
        profile_for_display(&connector.kind, subconnector, edid)
    };
    profile.map(Some).map_err(|error| EdidRefused {
        connector: connector.name.clone(),
        edid_hash: fnv1a_64(edid),
        error,
    })
}

/// Whether `connector`, with the `subconnector` property `subconnector`,
/// ends in a converter: a digital connector type (not analog, not `DVI-I`,
/// not `Virtual`) with an analog downstream port, with a display that
/// gives an analog EDID, or a `DP` connector that reads `unknown` (i915
/// gives that status to a VGA converter whose monitor gives no EDID).
fn ends_in_converter(connector: &Connector, subconnector: Option<&str>) -> bool {
    let digital = !ANALOG_CONNECTOR_KINDS.contains(&connector.kind.as_str())
        && !matches!(connector.kind.as_str(), "DVI-I" | VIRTUAL_CONNECTOR_KIND);
    let analog_port = subconnector.is_some_and(|s| ANALOG_SUBCONNECTORS.contains(&s));
    let analog_edid = connector
        .edid
        .as_deref()
        .and_then(|e| listed_modes(e).ok())
        .is_some_and(|l| l.analog);
    let unknown_dp = connector.kind == "DP" && connector.status == ConnectorStatus::Unknown;
    digital && (analog_port || analog_edid || unknown_dp)
}

/// The preset of the 15 kHz safe start.
fn safe_start(presets: &Presets) -> Result<Monitor, MonitorError> {
    presets
        .get(SAFE_START_PROFILE)
        .cloned()
        .map(Monitor::Profile)
        .ok_or(MonitorError::NoSafeProfile)
}

fn is_panel(edid: &EdidProfile) -> bool {
    matches!(edid.profile.kind, MonitorKind::FlatPanel { .. })
}

/// The name and the first mode of a panel, or the name of a CRT.
fn describe(edid: &EdidProfile) -> String {
    let name = edid.name.as_deref().unwrap_or(&edid.profile.id);
    match edid.panel_mode() {
        Some(mode) => format!("{name}  {}", mode_text(mode)),
        None => format!("{name}  EDID ranges"),
    }
}

/// `1920x1080 60 Hz`, with the hundredths when the rate has them.
fn mode_text(mode: &Modeline) -> String {
    let rate = mode.field_rate_mhz();
    let hundredths = rate % 1_000 / 10;
    if hundredths == 0 {
        format!("{}x{} {} Hz", mode.hactive, mode.vactive, rate / 1_000)
    } else {
        format!(
            "{}x{} {}.{hundredths:02} Hz",
            mode.hactive,
            mode.vactive,
            rate / 1_000
        )
    }
}

/// Picture style `auto`, refresh rate `exact` (Auto), TV width `aspect`.
fn safe_settings() -> PolicySettings {
    // The values are choices of the schema, which the policy maps.
    policy_settings("auto", "exact", None, "aspect").unwrap_or_default()
}

#[cfg(test)]
mod tests;
