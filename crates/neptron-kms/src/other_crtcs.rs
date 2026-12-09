//! The other CRTCs of the chosen card: turned off before the first commit
//! on the chosen connector, so one connector is driven at a time.

use crate::ObjectState;

/// The atomic commit that turns off every CRTC of the card but `chosen`:
/// each such CRTC with no mode and inactive, and each connector and plane
/// attached to it detached. The chosen CRTC and what is attached to it are
/// not in the commit: the first mode commit sets them. Every value is 0,
/// so the commit can never set a mode. Empty when every other CRTC is off
/// already.
pub fn other_crtcs_off_commit(objects: &[ObjectState], chosen: u32) -> Vec<(u32, Vec<(u32, u64)>)> {
    let other = |crtc: u64| crtc != 0 && crtc != u64::from(chosen);
    objects
        .iter()
        .filter_map(|o| match *o {
            ObjectState::Connector {
                id,
                crtc_prop,
                crtc,
            } => other(crtc).then(|| (id, vec![(crtc_prop, 0)])),
            ObjectState::Plane {
                id,
                fb_prop,
                crtc_prop,
                crtc,
            } => other(crtc).then(|| (id, vec![(fb_prop, 0), (crtc_prop, 0)])),
            ObjectState::Crtc {
                id,
                active_prop,
                mode_prop,
                active,
                mode,
            } => (id != chosen && (active != 0 || mode != 0))
                .then(|| (id, vec![(mode_prop, 0), (active_prop, 0)])),
        })
        .collect()
}

/// The ids of the CRTCs that `commit` turns off, for an error text.
pub fn crtcs_in(commit: &[(u32, Vec<(u32, u64)>)], objects: &[ObjectState]) -> Vec<u32> {
    objects
        .iter()
        .filter_map(|o| match *o {
            ObjectState::Crtc { id, .. } if commit.iter().any(|(c, _)| *c == id) => Some(id),
            _ => None,
        })
        .collect()
}

/// The steps on the chosen card before its first commit. The KMS backend
/// implements them on the device; a test records them.
pub trait ChosenCardSteps {
    /// The connectors, planes and CRTCs of the card with the properties
    /// that the off commit needs.
    ///
    /// # Errors
    ///
    /// Why the state cannot be read, as text for the log.
    fn objects(&mut self) -> Result<Vec<ObjectState>, String>;
    /// Sends `commit`, test-only first, with `ALLOW_MODESET`.
    ///
    /// # Errors
    ///
    /// Why the kernel refused it, as text for the log.
    fn commit_off(&mut self, commit: &[(u32, Vec<(u32, u64)>)]) -> Result<(), String>;
}

/// The other CRTCs of the chosen card could not be turned off.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("cannot turn off CRTC {crtcs:?} beside CRTC {chosen}: {reason}")]
pub struct OtherCrtcsError {
    /// The chosen CRTC.
    pub chosen: u32,
    /// The CRTCs that stay on (empty when the state could not be read).
    pub crtcs: Vec<u32>,
    /// What failed.
    pub reason: String,
}

/// Turns off every CRTC of the card but `chosen`, with one atomic commit.
/// A card with every other CRTC off gets no commit.
///
/// # Errors
///
/// [`OtherCrtcsError`]: the open must stop, because a mode beside a CRTC
/// that stays on would drive two connectors.
pub fn turn_off_other_crtcs<S: ChosenCardSteps>(
    steps: &mut S,
    chosen: u32,
) -> Result<(), OtherCrtcsError> {
    let objects = steps.objects().map_err(|reason| OtherCrtcsError {
        chosen,
        crtcs: Vec::new(),
        reason,
    })?;
    let commit = other_crtcs_off_commit(&objects, chosen);
    if commit.is_empty() {
        return Ok(());
    }
    steps.commit_off(&commit).map_err(|reason| OtherCrtcsError {
        chosen,
        crtcs: crtcs_in(&commit, &objects),
        reason,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crtc(id: u32, active: u64) -> ObjectState {
        ObjectState::Crtc {
            id,
            active_prop: id + 1,
            mode_prop: id + 2,
            active,
            mode: active * 99,
        }
    }

    fn connector(id: u32, crtc: u64) -> ObjectState {
        ObjectState::Connector {
            id,
            crtc_prop: id + 1,
            crtc,
        }
    }

    fn plane(id: u32, crtc: u64) -> ObjectState {
        ObjectState::Plane {
            id,
            fb_prop: id + 1,
            crtc_prop: id + 2,
            crtc,
        }
    }

    /// A card of three CRTCs, all on: 60 drives connector 40 with plane
    /// 50, 70 drives 41 with 51, 80 drives 42 with 52.
    fn three_crtcs() -> Vec<ObjectState> {
        vec![
            connector(40, 60),
            connector(41, 70),
            connector(42, 80),
            plane(50, 60),
            plane(51, 70),
            plane(52, 80),
            crtc(60, 1),
            crtc(70, 1),
            crtc(80, 1),
        ]
    }

    /// One atomic commit: each object with its properties and values.
    type Commit = Vec<(u32, Vec<(u32, u64)>)>;

    /// Records each step in order; the first mode commit counts after the
    /// off step.
    #[derive(Default)]
    struct FakeCard {
        objects: Vec<ObjectState>,
        steps: Vec<String>,
        sent: Vec<Commit>,
        refuse: bool,
    }

    impl ChosenCardSteps for FakeCard {
        fn objects(&mut self) -> Result<Vec<ObjectState>, String> {
            self.steps.push("read".to_owned());
            Ok(self.objects.clone())
        }

        fn commit_off(&mut self, commit: &[(u32, Vec<(u32, u64)>)]) -> Result<(), String> {
            if self.refuse {
                return Err("the test-only commit failed".to_owned());
            }
            self.steps.push("off".to_owned());
            self.sent.push(commit.to_vec());
            Ok(())
        }
    }

    impl FakeCard {
        fn open_and_commit(&mut self, chosen: u32) -> Result<(), OtherCrtcsError> {
            turn_off_other_crtcs(self, chosen)?;
            self.steps.push(format!("mode on {chosen}"));
            Ok(())
        }
    }

    #[test]
    fn other_crtcs_of_the_chosen_card_are_off_before_the_first_commit() {
        let mut card = FakeCard {
            objects: three_crtcs(),
            ..FakeCard::default()
        };
        card.open_and_commit(70).expect("the open goes on");
        assert_eq!(card.steps, ["read", "off", "mode on 70"]);
        assert_eq!(card.sent.len(), 1, "one atomic commit");
        let commit = &card.sent[0];
        let ids: Vec<u32> = commit.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, [40, 42, 50, 52, 60, 80]);
        for id in [70, 41, 51] {
            assert!(!ids.contains(&id), "{id} is of the chosen CRTC");
        }
        assert!(
            commit
                .iter()
                .flat_map(|(_, sets)| sets)
                .all(|&(_, v)| v == 0),
            "the off commit sets no mode"
        );
    }

    #[test]
    fn a_card_with_the_other_crtcs_off_gets_no_off_commit() {
        let mut card = FakeCard {
            objects: vec![connector(41, 70), plane(51, 70), crtc(60, 0), crtc(70, 1)],
            ..FakeCard::default()
        };
        card.open_and_commit(70).expect("the open goes on");
        assert_eq!(card.steps, ["read", "mode on 70"]);
    }

    #[test]
    fn a_connector_or_plane_on_another_crtc_is_detached() {
        let objects = [connector(41, 60), plane(51, 60), crtc(60, 0), crtc(70, 0)];
        assert_eq!(
            other_crtcs_off_commit(&objects, 70),
            vec![(41, vec![(42, 0)]), (51, vec![(52, 0), (53, 0)])]
        );
    }

    #[test]
    fn a_refused_off_commit_stops_the_open_and_names_the_crtcs() {
        let mut card = FakeCard {
            objects: three_crtcs(),
            refuse: true,
            ..FakeCard::default()
        };
        let error = card.open_and_commit(60).expect_err("the open stops");
        assert_eq!(error.crtcs, [70, 80]);
        assert_eq!(error.chosen, 60);
        assert!(
            !card.steps.iter().any(|s| s.starts_with("mode")),
            "{:?}",
            card.steps
        );
        assert_eq!(
            error.to_string(),
            "cannot turn off CRTC [70, 80] beside CRTC 60: the test-only commit failed"
        );
    }
}
