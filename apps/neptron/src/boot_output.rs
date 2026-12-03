//! The output of a boot: chosen once, by the first run of the boot, and
//! kept by every relaunch after it.
//!
//! Each game launch and each return to the game list is a new process. If
//! each one ran the output rule again, a Pi with composite only would wait
//! [`crate::display_wait::COMPOSITE_FALLBACK_WAIT_NS`] at every launch, and
//! an HDMI display that answers late could take a game away from the TV
//! that shows the menu: HDMI and composite share one pixel valve, so the
//! TV goes black. So the first run writes the connector it drives to
//! `run/output` ([`crate::Paths::boot_output`]), and a relaunch opens that
//! connector by name, with no wait.
//!
//! The name is a file of its own and not a field of the relaunch file: the
//! KMS backend chooses and opens the connector, and it is the only part of
//! the run that knows whether the name came from the settings or from the
//! rule; the relaunch file is written by the shell, from many places. The
//! run folder is a RAM folder, and the first run of a boot removes the file
//! before it chooses, so a name never outlives its boot.
//!
//! The file also names the card of the connector (ADR 0028): a Raspberry
//! Pi 5 has HDMI on one card and composite on another, and the launcher
//! passes every display card. The number of a card does not change during
//! a boot.

use std::io;
use std::path::Path;

use neptron_platform::{ConnectorStatus, Platform};

use crate::atomic;

/// Where the output of a run comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputPlan {
    /// `display.output` names the connector: it wins over everything.
    Named(String),
    /// The connector of this boot, which the first run chose: no wait.
    Kept(String),
    /// The output rule: the wait, the connector choice of the backend and
    /// the composite fallback.
    Rule,
}

/// The output of this boot, as the first run wrote it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptOutput {
    /// The connector, such as `HDMI-A-1`.
    pub connector: String,
    /// Its card, such as `card1`. `None` in a file with the connector
    /// alone.
    pub card: Option<String>,
}

/// The plan of a run. `setting` is `display.output` when it names a
/// connector, `kept` the output of this boot (`None` on the first run of a
/// boot). A kept connector that sysfs no longer shows on its card, or
/// shows as `disconnected`, is no longer usable, and the run takes the
/// rule.
pub fn plan(setting: Option<&str>, kept: Option<&KeptOutput>, platform: &Platform) -> OutputPlan {
    if let Some(name) = setting {
        return OutputPlan::Named(name.to_owned());
    }
    match kept {
        Some(kept) if usable(platform, kept) => OutputPlan::Kept(kept.connector.clone()),
        _ => OutputPlan::Rule,
    }
}

/// Whether sysfs shows the kept connector on its card, and not as
/// `disconnected`. A composite connector always reads `unknown`.
fn usable(platform: &Platform, kept: &KeptOutput) -> bool {
    platform.connectors.iter().any(|c| {
        c.name == kept.connector
            && kept.card.as_ref().is_none_or(|card| *card == c.card)
            && c.status != ConnectorStatus::Disconnected
    })
}

/// The card of the run, among the cards that the launcher passes: the card
/// of `connector` when sysfs shows it, else the first card with a
/// connected display, else `None` (the backend takes the first card). When
/// two cards have a connector of that name, the card with a connected
/// display on it wins ([`Platform::connector`]).
pub fn card_of(platform: &Platform, connector: Option<&str>) -> Option<String> {
    let named = connector.and_then(|name| platform.connector(None, name));
    named
        .or_else(|| {
            platform
                .connectors
                .iter()
                .find(|c| c.status == ConnectorStatus::Connected)
        })
        .map(|c| c.card.clone())
}

/// The output of this boot in the file at `path`, or `None` when there is
/// no such file or it holds no name.
pub fn read(path: &Path) -> Option<KeptOutput> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut words = text.split_whitespace();
    let connector = words.next()?.to_owned();
    Some(KeptOutput {
        connector,
        card: words.next().map(str::to_owned),
    })
}

/// Writes `connector` on `card` as the output of this boot.
///
/// # Errors
///
/// The error of the write.
pub fn write(path: &Path, connector: &str, card: Option<&str>) -> io::Result<()> {
    let line = match card {
        Some(card) => format!("{connector} {card}\n"),
        None => format!("{connector}\n"),
    };
    atomic::write(path, line.as_bytes())
}

/// Removes the connector of an earlier boot. No file is no error.
///
/// # Errors
///
/// The error of the removal.
pub fn clear(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use neptron_platform::Connector;

    use super::*;

    fn kept(connector: &str) -> KeptOutput {
        KeptOutput {
            connector: connector.to_owned(),
            card: Some("card1".to_owned()),
        }
    }

    fn pi3(hdmi: ConnectorStatus, composite: bool) -> Platform {
        let connector = |name: &str, kind: &str, status| Connector {
            card: "card1".to_owned(),
            name: name.to_owned(),
            kind: kind.to_owned(),
            status,
            edid: None,
        };
        let mut connectors = vec![connector("HDMI-A-1", "HDMI-A", hdmi)];
        if composite {
            connectors.push(connector(
                "Composite-1",
                "Composite",
                ConnectorStatus::Unknown,
            ));
        }
        Platform {
            gpus: Vec::new(),
            connectors,
        }
    }

    #[test]
    fn a_relaunch_keeps_the_connector_of_the_boot_with_no_wait() {
        let p = pi3(ConnectorStatus::Disconnected, true);
        assert_eq!(
            plan(None, Some(&kept("Composite-1")), &p),
            OutputPlan::Kept("Composite-1".to_owned())
        );
    }

    #[test]
    fn an_hdmi_display_that_answers_later_does_not_take_the_boot_away() {
        let p = pi3(ConnectorStatus::Connected, true);
        assert_eq!(
            plan(None, Some(&kept("Composite-1")), &p),
            OutputPlan::Kept("Composite-1".to_owned())
        );
    }

    #[test]
    fn a_connector_that_is_gone_or_disconnected_gives_the_rule() {
        let p = pi3(ConnectorStatus::Connected, false);
        assert_eq!(plan(None, Some(&kept("Composite-1")), &p), OutputPlan::Rule);
        let unplugged = pi3(ConnectorStatus::Disconnected, true);
        assert_eq!(
            plan(None, Some(&kept("HDMI-A-1")), &unplugged),
            OutputPlan::Rule
        );
        assert_eq!(plan(None, None, &p), OutputPlan::Rule, "the first run");
    }

    /// A Pi 5: HDMI on the `vc4` card, composite on the RP1 card.
    fn pi5(hdmi: ConnectorStatus) -> Platform {
        let connector = |card: &str, name: &str, kind: &str, status| Connector {
            card: card.to_owned(),
            name: name.to_owned(),
            kind: kind.to_owned(),
            status,
            edid: None,
        };
        Platform {
            gpus: Vec::new(),
            connectors: vec![
                connector("card1", "HDMI-A-1", "HDMI-A", ConnectorStatus::Disconnected),
                connector("card1", "HDMI-A-2", "HDMI-A", hdmi),
                connector(
                    "card1",
                    "Writeback-1",
                    "Writeback",
                    ConnectorStatus::Unknown,
                ),
                connector(
                    "card2",
                    "Composite-1",
                    "Composite",
                    ConnectorStatus::Unknown,
                ),
            ],
        }
    }

    #[test]
    fn the_card_of_the_run_is_the_card_of_its_connector() {
        let p = pi5(ConnectorStatus::Connected);
        assert_eq!(card_of(&p, Some("Composite-1")).as_deref(), Some("card2"));
        assert_eq!(card_of(&p, Some("HDMI-A-2")).as_deref(), Some("card1"));
        assert_eq!(
            card_of(&p, None).as_deref(),
            Some("card1"),
            "the rule of the backend: the card of the connected display"
        );
        assert_eq!(
            card_of(&pi5(ConnectorStatus::Disconnected), None),
            None,
            "no display: the backend takes the first card"
        );
    }

    #[test]
    fn a_kept_connector_counts_only_on_its_card() {
        let p = pi5(ConnectorStatus::Connected);
        let on_card2 = KeptOutput {
            connector: "Composite-1".to_owned(),
            card: Some("card2".to_owned()),
        };
        assert_eq!(
            plan(None, Some(&on_card2), &p),
            OutputPlan::Kept("Composite-1".to_owned())
        );
        let elsewhere = KeptOutput {
            card: Some("card1".to_owned()),
            ..on_card2
        };
        assert_eq!(plan(None, Some(&elsewhere), &p), OutputPlan::Rule);
    }

    /// A PC with two GPUs that both have `HDMI-A-1`.
    fn two_gpus(first: ConnectorStatus, second: ConnectorStatus) -> Platform {
        let hdmi = |card: &str, status| Connector {
            card: card.to_owned(),
            name: "HDMI-A-1".to_owned(),
            kind: "HDMI-A".to_owned(),
            status,
            edid: None,
        };
        Platform {
            gpus: Vec::new(),
            connectors: vec![hdmi("card0", first), hdmi("card1", second)],
        }
    }

    #[test]
    fn a_name_on_two_cards_gives_the_card_with_the_display() {
        use ConnectorStatus::{Connected, Disconnected};
        let p = two_gpus(Disconnected, Connected);
        assert_eq!(card_of(&p, Some("HDMI-A-1")).as_deref(), Some("card1"));
        let p = two_gpus(Connected, Disconnected);
        assert_eq!(card_of(&p, Some("HDMI-A-1")).as_deref(), Some("card0"));
    }

    #[test]
    fn a_kept_connector_on_two_cards_is_read_on_its_own_card() {
        use ConnectorStatus::{Connected, Disconnected};
        let on_card1 = KeptOutput {
            connector: "HDMI-A-1".to_owned(),
            card: Some("card1".to_owned()),
        };
        assert_eq!(
            plan(None, Some(&on_card1), &two_gpus(Connected, Disconnected)),
            OutputPlan::Rule,
            "the display of card0 does not keep the connector of card1"
        );
        assert_eq!(
            plan(None, Some(&on_card1), &two_gpus(Disconnected, Connected)),
            OutputPlan::Kept("HDMI-A-1".to_owned())
        );
    }

    #[test]
    fn a_machine_with_one_card_keeps_its_card() {
        let p = pi3(ConnectorStatus::Connected, true);
        assert_eq!(card_of(&p, Some("HDMI-A-1")).as_deref(), Some("card1"));
        assert_eq!(card_of(&p, None).as_deref(), Some("card1"));
    }

    #[test]
    fn a_named_output_wins_over_the_connector_of_the_boot() {
        let p = pi3(ConnectorStatus::Connected, true);
        assert_eq!(
            plan(Some("HDMI-A-1"), Some(&kept("Composite-1")), &p),
            OutputPlan::Named("HDMI-A-1".to_owned())
        );
        assert_eq!(
            plan(Some("Composite-1"), None, &Platform::default()),
            OutputPlan::Named("Composite-1".to_owned()),
            "a name is used whatever sysfs shows"
        );
    }

    #[test]
    fn the_file_holds_one_name_and_clears() {
        let dir = std::env::temp_dir().join(format!("neptron-boot-output-{}", std::process::id()));
        let path = dir.join("output");
        assert_eq!(read(&path), None);
        clear(&path).expect("no file is no error");
        write(&path, "Composite-1", Some("card2")).expect("write");
        assert_eq!(
            read(&path),
            Some(KeptOutput {
                connector: "Composite-1".to_owned(),
                card: Some("card2".to_owned()),
            })
        );
        write(&path, "VGA-1", None).expect("write");
        assert_eq!(
            read(&path),
            Some(KeptOutput {
                connector: "VGA-1".to_owned(),
                card: None,
            })
        );
        std::fs::write(&path, "  \n").expect("write");
        assert_eq!(read(&path), None, "no name");
        clear(&path).expect("clear");
        assert!(!path.exists());
        // The folder is the test's own; a failed removal leaves a temp folder.
        let _ = std::fs::remove_dir_all(&dir);
    }
}
