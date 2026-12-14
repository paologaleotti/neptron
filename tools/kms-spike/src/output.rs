//! The connector choice. Pure: the KMS side lists the connectors, this
//! module decides.

use std::fmt;

/// A connector as the kernel lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connector {
    /// The name the kernel gives it, for example `VGA-1` or `DP-1`.
    pub name: String,
    /// The connection state.
    pub state: State,
}

/// The connection state of a connector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// The kernel sees a display.
    Connected,
    /// The kernel sees no display.
    Disconnected,
    /// The kernel cannot tell.
    Unknown,
}

/// Why no connector is chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChoiceError {
    /// The named connector does not exist.
    NotFound {
        /// The name asked for.
        name: String,
        /// Every connector name.
        available: Vec<String>,
    },
    /// No connector is named and none is connected.
    NoneConnected {
        /// Every connector name.
        available: Vec<String>,
    },
    /// No connector is named and more than one is connected.
    Several {
        /// The connected connector names.
        connected: Vec<String>,
    },
    /// The chosen connector is a parallel RGB output. Its clock is exact
    /// only on the grid of the board, which the tool does not know, so a
    /// mode of the tool can reach the tube at another line rate.
    Dpi {
        /// The connector name.
        name: String,
    },
    /// The chosen connector is on a `vc4` card and is neither its HDMI nor
    /// its composite output: the DPI behind a bridge, such as the `VGA-1`
    /// of `vc4-kms-vga666`, whose clock comes from the same divider.
    Vc4Parallel {
        /// The connector name.
        name: String,
    },
}

/// The start of the name of a parallel RGB connector.
const DPI_NAME_PREFIX: &str = "DPI-";

/// The DRM driver name of the Raspberry Pi 3 and 4 display pipeline.
pub const VC4_DRM_DRIVER_NAME: &str = "vc4";

/// The starts of the names of the connectors of a `vc4` card whose clock
/// does not come from the DPI divider.
const VC4_DIGITAL_NAME_PREFIXES: [&str; 2] = ["HDMI-A-", "Composite-"];

/// The index of the connector to use on a card of the DRM driver
/// `driver`. A named connector wins, whatever its state, because a VGA
/// monitor often reports nothing. With no name, the one connected
/// connector is used; with none or several, the user must name one. A DPI
/// connector is refused, and on a `vc4` card every connector but HDMI and
/// composite.
pub fn choose(
    connectors: &[Connector],
    name: Option<&str>,
    driver: &str,
) -> Result<usize, ChoiceError> {
    let index = pick(connectors, name)?;
    let chosen = &connectors[index].name;
    if chosen.starts_with(DPI_NAME_PREFIX) {
        return Err(ChoiceError::Dpi {
            name: chosen.clone(),
        });
    }
    let digital = VC4_DIGITAL_NAME_PREFIXES
        .iter()
        .any(|prefix| chosen.starts_with(prefix));
    if driver == VC4_DRM_DRIVER_NAME && !digital {
        return Err(ChoiceError::Vc4Parallel {
            name: chosen.clone(),
        });
    }
    Ok(index)
}

fn pick(connectors: &[Connector], name: Option<&str>) -> Result<usize, ChoiceError> {
    let names = || connectors.iter().map(|c| c.name.clone()).collect();
    if let Some(name) = name {
        return connectors
            .iter()
            .position(|c| c.name == name)
            .ok_or_else(|| ChoiceError::NotFound {
                name: name.to_owned(),
                available: names(),
            });
    }
    let connected: Vec<usize> = connectors
        .iter()
        .enumerate()
        .filter(|(_, c)| c.state == State::Connected)
        .map(|(i, _)| i)
        .collect();
    match connected.as_slice() {
        [one] => Ok(*one),
        [] => Err(ChoiceError::NoneConnected { available: names() }),
        _ => Err(ChoiceError::Several {
            connected: connected
                .iter()
                .map(|&i| connectors[i].name.clone())
                .collect(),
        }),
    }
}

/// A note for the chosen connector, when it needs one.
pub fn note(connector: &Connector) -> Option<String> {
    let mut notes = Vec::new();
    if connector.state != State::Connected {
        notes.push(format!(
            "{} reports {}: the kernel sees no display, so check the cable and the monitor",
            connector.name,
            connector.state.name()
        ));
    }
    if connector.name.starts_with("DP-") {
        notes.push(format!(
            "{} is a DisplayPort connector; on boards with a DP-to-VGA bridge the VGA port \
             shows up as DisplayPort, and the bridge may limit the pixel clock",
            connector.name
        ));
    }
    (!notes.is_empty()).then(|| notes.join("\n"))
}

impl State {
    /// The name in the report.
    pub fn name(self) -> &'static str {
        match self {
            State::Connected => "connected",
            State::Disconnected => "disconnected",
            State::Unknown => "unknown",
        }
    }
}

impl fmt::Display for ChoiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ChoiceError::NotFound { name, available } => write!(
                f,
                "no connector {name:?}; the device has: {}",
                available.join(", ")
            ),
            ChoiceError::NoneConnected { available } => write!(
                f,
                "no connector reports a display; name one with --connector (the device has: {})",
                available.join(", ")
            ),
            ChoiceError::Several { connected } => write!(
                f,
                "several connectors report a display ({}); name one with --connector",
                connected.join(", ")
            ),
            ChoiceError::Dpi { name } => write!(
                f,
                "{name} is a DPI output, whose clock is exact only on the grid of its board; \
                 the tool does not know the grid, so it refuses the output"
            ),
            ChoiceError::Vc4Parallel { name } => write!(
                f,
                "{name} is on a vc4 card and is not its HDMI or composite output, so it is the \
                 DPI behind a bridge, whose clock is exact only on the grid of its board; \
                 the tool refuses the output"
            ),
        }
    }
}

impl std::error::Error for ChoiceError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(name: &str, state: State) -> Connector {
        Connector {
            name: name.to_owned(),
            state,
        }
    }

    #[test]
    fn a_named_connector_wins_in_any_state() {
        let list = [c("VGA-1", State::Unknown), c("HDMI-A-1", State::Connected)];
        assert_eq!(choose(&list, Some("VGA-1"), "i915"), Ok(0));
        assert_eq!(choose(&list, Some("HDMI-A-1"), "i915"), Ok(1));
    }

    #[test]
    fn an_unknown_name_lists_the_connectors() {
        let list = [c("VGA-1", State::Connected)];
        assert_eq!(
            choose(&list, Some("vga-1"), "i915"),
            Err(ChoiceError::NotFound {
                name: "vga-1".to_owned(),
                available: vec!["VGA-1".to_owned()]
            })
        );
    }

    #[test]
    fn the_one_connected_connector_is_used() {
        let list = [
            c("DP-1", State::Disconnected),
            c("VGA-1", State::Connected),
            c("HDMI-A-1", State::Unknown),
        ];
        assert_eq!(choose(&list, None, "i915"), Ok(1));
    }

    #[test]
    fn the_tool_never_guesses_between_several() {
        let list = [c("DP-1", State::Connected), c("VGA-1", State::Connected)];
        let err = choose(&list, None, "i915").unwrap_err();
        assert_eq!(
            err,
            ChoiceError::Several {
                connected: vec!["DP-1".to_owned(), "VGA-1".to_owned()]
            }
        );
        assert!(err.to_string().contains("--connector"));
    }

    #[test]
    fn no_connected_connector_needs_a_name() {
        let list = [c("VGA-1", State::Unknown)];
        assert!(matches!(
            choose(&list, None, "i915"),
            Err(ChoiceError::NoneConnected { .. })
        ));
        assert!(matches!(
            choose(&[], None, "i915"),
            Err(ChoiceError::NoneConnected { .. })
        ));
    }

    #[test]
    fn a_dpi_connector_is_refused_named_or_alone() {
        let list = [
            c("DPI-1", State::Connected),
            c("HDMI-A-1", State::Disconnected),
        ];
        let dpi = ChoiceError::Dpi {
            name: "DPI-1".to_owned(),
        };
        assert_eq!(choose(&list, Some("DPI-1"), "i915"), Err(dpi.clone()));
        assert_eq!(choose(&list, None, "i915"), Err(dpi.clone()));
        assert!(dpi.to_string().contains("grid"));
        assert_eq!(choose(&list, Some("HDMI-A-1"), "i915"), Ok(1));
    }

    #[test]
    fn a_vc4_card_gives_only_its_hdmi_and_composite() {
        let list = [
            c("VGA-1", State::Connected),
            c("HDMI-A-1", State::Disconnected),
            c("Composite-1", State::Unknown),
        ];
        let vga = ChoiceError::Vc4Parallel {
            name: "VGA-1".to_owned(),
        };
        let vc4 = VC4_DRM_DRIVER_NAME;
        assert_eq!(choose(&list, Some("VGA-1"), vc4), Err(vga.clone()));
        assert_eq!(choose(&list, None, vc4), Err(vga.clone()));
        assert!(vga.to_string().contains("grid"));
        assert_eq!(choose(&list, Some("HDMI-A-1"), vc4), Ok(1));
        assert_eq!(choose(&list, Some("Composite-1"), vc4), Ok(2));
        // The VGA of a PC stays usable.
        assert_eq!(choose(&list, Some("VGA-1"), "i915"), Ok(0));
    }

    #[test]
    fn notes_cover_the_bridge_and_an_unconnected_port() {
        assert_eq!(note(&c("VGA-1", State::Connected)), None);
        let dp = note(&c("DP-1", State::Connected)).unwrap();
        assert!(dp.contains("DP-to-VGA"), "{dp}");
        let vga = note(&c("VGA-1", State::Unknown)).unwrap();
        assert!(vga.contains("reports unknown"), "{vga}");
    }
}
