//! The commits that turn off a card that the frontend does not drive
//! (ADR 0028), and the other CRTCs of the chosen card. They set no mode,
//! so they need no `ValidatedMode`.

use std::os::fd::AsFd as _;

use drm::control::Device as ControlDevice;

use super::device::Card;
use super::request::{ALLOW_MODESET, TEST_ONLY};
use crate::{ChosenCardSteps, ObjectState, off_commit};

/// Turns every active CRTC of `card` off and detaches its connectors and
/// planes, test-only first. A card that is off already gets no commit.
///
/// # Errors
///
/// What failed, as text for the log. A refusal changes nothing, because a
/// commit is all or nothing.
pub(super) fn turn_off(card: &Card) -> Result<(), String> {
    let objects = read_state(card)?;
    let commit = off_commit(&objects);
    if commit.is_empty() {
        return Ok(());
    }
    send(card, &commit)
}

/// The steps of [`crate::turn_off_other_crtcs`] on the chosen card.
pub(super) struct ChosenCard<'a>(pub(super) &'a Card);

impl ChosenCardSteps for ChosenCard<'_> {
    fn objects(&mut self) -> Result<Vec<ObjectState>, String> {
        read_state(self.0)
    }

    fn commit_off(&mut self, commit: &[(u32, Vec<(u32, u64)>)]) -> Result<(), String> {
        send(self.0, commit)
    }
}

/// Sends an off commit, test-only first, with `ALLOW_MODESET`.
fn send(card: &Card, commit: &[(u32, Vec<(u32, u64)>)]) -> Result<(), String> {
    let mut ids = Vec::with_capacity(commit.len());
    let mut counts = Vec::with_capacity(commit.len());
    let mut props = Vec::new();
    let mut values = Vec::new();
    for (object, sets) in commit {
        ids.push(*object);
        counts.push(u32::try_from(sets.len()).map_err(|e| e.to_string())?);
        for &(prop, value) in sets {
            props.push(prop);
            values.push(value);
        }
    }
    for (flags, step) in [
        (ALLOW_MODESET | TEST_ONLY, "the test-only commit"),
        (ALLOW_MODESET, "the commit"),
    ] {
        // The ioctl takes mutable arrays: each step sends its own copies.
        drm_ffi::mode::atomic_commit(
            card.as_fd(),
            flags,
            &mut ids.clone(),
            &mut counts.clone(),
            &mut props.clone(),
            &mut values.clone(),
        )
        .map_err(|e| format!("{step} that turns CRTCs off failed: {e}"))?;
    }
    Ok(())
}

/// The connectors, planes and CRTCs of `card` with the properties that the
/// off commit needs.
fn read_state(card: &Card) -> Result<Vec<ObjectState>, String> {
    let res = card
        .resource_handles()
        .map_err(|e| format!("cannot read the DRM resources: {e}"))?;
    let planes = card
        .plane_handles()
        .map_err(|e| format!("cannot list the planes: {e}"))?;
    let mut out = Vec::new();
    for &handle in res.connectors() {
        let p = card.properties(handle).map_err(|e| e.to_string())?;
        if let Some((crtc_prop, crtc)) = find(&p, "CRTC_ID") {
            out.push(ObjectState::Connector {
                id: handle.into(),
                crtc_prop,
                crtc,
            });
        }
    }
    for handle in planes {
        let p = card.properties(handle).map_err(|e| e.to_string())?;
        if let (Some((fb_prop, _)), Some((crtc_prop, crtc))) =
            (find(&p, "FB_ID"), find(&p, "CRTC_ID"))
        {
            out.push(ObjectState::Plane {
                id: handle.into(),
                fb_prop,
                crtc_prop,
                crtc,
            });
        }
    }
    for &handle in res.crtcs() {
        let p = card.properties(handle).map_err(|e| e.to_string())?;
        if let (Some((active_prop, active)), Some((mode_prop, mode))) =
            (find(&p, "ACTIVE"), find(&p, "MODE_ID"))
        {
            out.push(ObjectState::Crtc {
                id: handle.into(),
                active_prop,
                mode_prop,
                active,
                mode,
            });
        }
    }
    Ok(out)
}

/// The id and the value of the property `name`.
fn find(props: &[(String, u32, u64)], name: &str) -> Option<(u32, u64)> {
    props
        .iter()
        .find(|(n, _, _)| n == name)
        .map(|&(_, id, value)| (id, value))
}
