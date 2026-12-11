//! The layout walk: other scanout buffers for a step that failed with the
//! buffers the display has. `crate::walk_step` decides each list; this
//! file makes the surfaces and proves them.
//!
//! A step makes a new GBM surface on the same GBM device and a new window
//! surface of the same renderer, so the GL contexts and a core stay. The
//! old buffers stay on the wire until the new ones pass the real commit.

use std::io;
use std::rc::Rc;

use neptron_backend::DisplayError;
use neptron_gfx::gles::{GbmTarget, GlesError};

use super::KmsError;
use super::display::{FB_SLOTS, FbTable, KmsDisplay, add_framebuffer, remove_framebuffers};
use super::ffi::{Bo, Gbm, GbmDevice};
use super::mode::black;
use super::request::{self, ALLOW_MODESET, Refusal, Request};
use crate::{ScanoutStep, WalkStep};

/// A walk that a check forces at the next mode change, so that the walk
/// runs also on a driver that offers linear only. The product never sets
/// one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForcedWalk {
    /// The test-only commit of the buffers the display has counts as
    /// refused, with no request sent. The walk makes the linear list again
    /// ([`crate::forced_step`]) and sets the mode with the new buffers.
    Adopt,
    /// As [`ForcedWalk::Adopt`], and the new buffers count as refused at
    /// their test-only commit too. The old buffers and the old mode stay,
    /// and the caller gets [`DisplayError::ModeRefused`].
    Refuse,
}

impl KmsDisplay {
    /// Check only: the product never calls it. Forces a walk at the next
    /// mode change that commits ([`ForcedWalk`]), for the check of the walk
    /// on `vkms`.
    pub fn force_walk(&mut self, walk: ForcedWalk) {
        self.forced_walk = Some(walk);
    }

    /// The surfaces that the walks of the session adopted after the first
    /// one at open, at most [`crate::LAYOUT_SURFACES_MAX`]. A refused step
    /// does not count.
    pub fn layout_surfaces_made(&self) -> u32 {
        self.surfaces_made
    }

    /// Check only: the product never calls it. The framebuffer ids of the
    /// scanout buffers, in their table. A walk that adopts new buffers
    /// changes them all.
    pub fn scanout_framebuffers(&self) -> Vec<u32> {
        self.framebuffers
            .iter()
            .flatten()
            .map(|&(_, fb)| fb)
            .collect()
    }

    /// Check only: the product never calls it. Asks the renderer for two
    /// window surfaces that it must refuse, and
    /// draws after each refusal: a second new surface while one is
    /// pending, and a surface of another GBM device. Gives the two
    /// errors. For the check of the error paths of the walk on `vkms`;
    /// the buffers and the mode of the display do not change.
    ///
    /// # Errors
    ///
    /// What went otherwise: a surface that could not be made, a refusal
    /// with another error, a surface accepted, or a draw that failed.
    pub fn check_window_refusals(&mut self) -> Result<[String; 2], String> {
        let (w, h) = (
            u32::from(self.config.buffer_width),
            u32::from(self.config.buffer_height),
        );
        let surface = |device: &Rc<GbmDevice>| -> Result<Rc<Gbm>, String> {
            Gbm::new(Rc::clone(device), w, h, &self.scanout_asked)
                .map(Rc::new)
                .map_err(|e| e.to_string())
        };
        let first = surface(self.gbm.device())?;
        let second = surface(self.gbm.device())?;
        let device = GbmDevice::new(self.card.duplicate().map_err(|e| e.to_string())?)
            .map(Rc::new)
            .map_err(|e| e.to_string())?;
        let foreign = surface(&device)?;
        let first: Rc<dyn GbmTarget> = first;
        self.renderer
            .replace_window(first)
            .map_err(|e| format!("the first new window surface failed: {e}"))?;
        let pending = self.renderer.replace_window(second);
        self.renderer.restore_window();
        let pending = match pending {
            Err(e @ GlesError::WindowPending) => e.to_string(),
            other => return Err(format!("a second new surface gave {other:?}")),
        };
        self.draw_black(w, h)?;
        let other = match self.renderer.replace_window(foreign) {
            Err(e @ GlesError::WindowDevice) => e.to_string(),
            Ok(()) => {
                self.renderer.restore_window();
                return Err("a surface of another GBM device was accepted".to_owned());
            }
            Err(e) => return Err(format!("a surface of another GBM device gave {e}")),
        };
        self.draw_black(w, h)?;
        Ok([pending, other])
    }

    /// Draws black into the window, for a check that the renderer still
    /// draws, and gives the swapped buffer back to the surface: GBM wants
    /// a lock after each swap.
    fn draw_black(&mut self, w: u32, h: u32) -> Result<(), String> {
        self.renderer
            .draw_to_window(&black(), w, h)
            .map_err(|e| format!("the renderer does not draw after a refusal: {e}"))?;
        let bo = self
            .gbm
            .lock_front()
            .ok_or("the window has no swapped buffer after a refusal")?;
        self.gbm.release(bo);
        Ok(())
    }

    /// Takes the forced walk of the next mode change.
    pub(super) fn take_forced_walk(&mut self) -> Option<ForcedWalk> {
        self.forced_walk.take()
    }

    /// Walks after the test-only commit of a mode refused the buffers with
    /// `refused`, for `error`. `send` makes the same modeset request for
    /// another framebuffer; `draw` is the size of the mode. `Ok(Some(bo))`:
    /// new buffers passed the real commit, and `bo` is on the screen.
    /// `Ok(None)`: no step passed, and the display is as before.
    ///
    /// # Errors
    ///
    /// [`DisplayError`] when the real commit of a step failed after its
    /// test passed. The display is as before.
    pub(super) fn walk_mode(
        &mut self,
        refused: u64,
        error: &io::Error,
        forced: Option<ForcedWalk>,
        send: &dyn Fn(&KmsDisplay, u32) -> Request,
        draw: (u32, u32),
    ) -> Result<Option<Bo>, DisplayError> {
        let error = error.to_string();
        let adopted = self.scanout_asked.clone();
        let mut refused_here: Vec<u64> = Vec::new();
        let mut failed = Some(refused);
        let mut after = None;
        let mut made = 0;
        let layout = self.config.scanout;
        let by_setting = forced.is_none()
            && crate::setting_walk_step(
                layout,
                &self.scanout_auto,
                &[],
                failed,
                0,
                self.surfaces_made,
            )
            .is_some();
        if by_setting {
            self.note_now(crate::LINEAR_REFUSED_LINE.to_owned());
        }
        loop {
            let next = match forced {
                Some(_) if made == 0 => crate::forced_step(&adopted, self.surfaces_made)
                    .map(|list| (WalkStep::Linear, list)),
                Some(_) => None,
                None if by_setting => crate::setting_walk_step(
                    layout,
                    &self.scanout_auto,
                    &refused_here,
                    failed,
                    made,
                    self.surfaces_made,
                )
                .map(|list| (WalkStep::WithoutRefused, list)),
                None => crate::walk_step(
                    &adopted,
                    &refused_here,
                    failed,
                    after,
                    made,
                    self.surfaces_made,
                ),
            };
            let Some((step, list)) = next else {
                return Ok(None);
            };
            self.note_now(crate::walk_line(
                ScanoutStep::TestCommit,
                Some(refused),
                &error,
                &list,
            ));
            refused_here.extend(failed);
            after = Some(step);
            made += 1;
            let refuse = forced == Some(ForcedWalk::Refuse);
            match self.try_surface(&list, draw, Proof::Commit(send), refuse) {
                StepEnd::Adopted(bo) => {
                    self.surfaces_made += 1;
                    let line = crate::scanout_line(&self.scanout_asked, self.scanout_modifier);
                    self.note_now(line);
                    return Ok(Some(bo));
                }
                StepEnd::Refused { why, modifier } => {
                    self.note_now(format!("the walk step failed: {why}"));
                    failed = modifier;
                }
                StepEnd::Stopped(e) => return Err(e),
            }
        }
    }

    /// Walks after the first framebuffer at open failed with `first`. No
    /// mode is on the wire yet.
    ///
    /// # Errors
    ///
    /// [`KmsError::FirstFramebuffer`] with `first` when no step passes.
    pub(super) fn walk_first_framebuffer(&mut self, first: DisplayError) -> Result<(), KmsError> {
        let error = first.to_string();
        let draw = (
            u32::from(self.config.buffer_width),
            u32::from(self.config.buffer_height),
        );
        let adopted = self.scanout_asked.clone();
        let mut refused_here: Vec<u64> = Vec::new();
        // The first framebuffer can fail before its buffer exists (the
        // draw), so the walk at open goes to the linear list at once.
        let mut failed = None;
        let mut after = None;
        let mut made = 0;
        loop {
            let Some((step, list)) = crate::walk_step(
                &adopted,
                &refused_here,
                failed,
                after,
                made,
                self.surfaces_made,
            ) else {
                return Err(KmsError::FirstFramebuffer(first));
            };
            self.note(crate::walk_line(
                ScanoutStep::FirstFramebuffer,
                None,
                &error,
                &list,
            ));
            refused_here.extend(failed);
            after = Some(step);
            made += 1;
            match self.try_surface(&list, draw, Proof::Framebuffer, false) {
                StepEnd::Adopted(bo) => {
                    self.surfaces_made += 1;
                    self.gbm.release(bo);
                    return Ok(());
                }
                StepEnd::Refused { why, modifier } => {
                    self.note(format!("the walk step failed: {why}"));
                    failed = modifier;
                }
                StepEnd::Stopped(e) => return Err(KmsError::FirstFramebuffer(e)),
            }
        }
    }

    /// Adds a line to [`scanout_fallback`](Self::scanout_fallback).
    pub(super) fn note(&mut self, line: String) {
        crate::push_walk_line(&mut self.scanout_lines, line);
        self.scanout_fallback = Some(self.scanout_lines.join("; "));
    }

    /// [`note`](Self::note), and the line on stderr at once: after open the
    /// display reaches no log of the app, and stderr goes to the same log.
    fn note_now(&mut self, line: String) {
        eprintln!("neptron-kms: {line}");
        self.note(line);
    }

    /// One walk step: a surface with `list`, its proof, then the adoption
    /// of the new buffers, or the old surface again.
    fn try_surface(
        &mut self,
        list: &[u64],
        draw: (u32, u32),
        proof: Proof<'_>,
        refuse: bool,
    ) -> StepEnd {
        let made = Gbm::new(
            Rc::clone(self.gbm.device()),
            u32::from(self.config.buffer_width),
            u32::from(self.config.buffer_height),
            list,
        );
        let gbm = match made {
            Ok(gbm) => Rc::new(gbm),
            Err(e) => return StepEnd::no_buffer(e.to_string()),
        };
        let target: Rc<dyn GbmTarget> = gbm.clone();
        if let Err(e) = self.renderer.replace_window(target) {
            return StepEnd::no_buffer(e.to_string());
        }
        let mut table: FbTable = [None; FB_SLOTS];
        let end = self.prove(&gbm, &mut table, draw, proof, refuse);
        match &end {
            StepEnd::Adopted(bo) => {
                let modifier = gbm.modifier(bo);
                self.adopt(gbm, table, modifier);
            }
            StepEnd::Refused { .. } | StepEnd::Stopped(_) => {
                remove_framebuffers(&self.card, &mut table);
                // The old window surface is current again, and the renderer
                // lets the new one and its target go; `gbm` drops last.
                self.renderer.restore_window();
            }
        }
        end
    }

    /// Draws black into the new surface, adds the framebuffer of the
    /// buffer into `table`, and proves it. Every buffer that does not
    /// pass goes back to `gbm`.
    fn prove(
        &mut self,
        gbm: &Gbm,
        table: &mut FbTable,
        (w, h): (u32, u32),
        proof: Proof<'_>,
        refuse: bool,
    ) -> StepEnd {
        if let Err(e) = self.renderer.draw_to_window(&black(), w, h) {
            return StepEnd::no_buffer(e.to_string());
        }
        let Some(bo) = gbm.lock_front() else {
            return StepEnd::no_buffer("the new surface has no swapped buffer".to_owned());
        };
        let modifier = Some(gbm.modifier(&bo));
        let fb = match add_framebuffer(&self.card, gbm, table, &bo) {
            Ok((fb, _)) => fb,
            Err(e) => {
                gbm.release(bo);
                let why = e.to_string();
                return StepEnd::Refused { why, modifier };
            }
        };
        let Proof::Commit(send) = proof else {
            return StepEnd::Adopted(bo);
        };
        if refuse {
            gbm.release(bo);
            let why = FORCED_REFUSAL.to_owned();
            return StepEnd::Refused { why, modifier };
        }
        let req = send(self, fb);
        match request::test_then_commit(&req, &self.card, ALLOW_MODESET) {
            Ok(()) => StepEnd::Adopted(bo),
            Err(Refusal::Test(e)) => {
                gbm.release(bo);
                let why = format!("the test-only commit failed: {e}");
                StepEnd::Refused { why, modifier }
            }
            Err(other) => {
                gbm.release(bo);
                StepEnd::Stopped(other.device("modeset commit"))
            }
        }
    }

    /// Makes the proven buffers the buffers of the display. A real commit
    /// with the new buffer returned, or no mode is on the wire, so the old
    /// buffers are off the screen and their framebuffers can go. The
    /// display keeps the list that the surface really has: GBM falls back
    /// to the usage flag when it refuses the list.
    fn adopt(&mut self, gbm: Rc<Gbm>, table: FbTable, modifier: u64) {
        if let Some(old) = self.front.take() {
            self.gbm.release(old);
        }
        remove_framebuffers(&self.card, &mut self.framebuffers);
        // The old EGL surface goes before the old GBM surface it was made
        // on; the old Gbm drops at the assignment below.
        self.renderer.keep_window();
        self.scanout_asked = gbm.offered().to_vec();
        self.gbm = gbm;
        self.framebuffers = table;
        self.scanout_modifier = Some(modifier);
    }
}

/// The error of a test-only commit that a [`ForcedWalk`] refuses.
pub(super) const FORCED_REFUSAL: &str = "refused by a forced walk";

/// What proves the buffers of a walk step.
enum Proof<'a> {
    /// The first framebuffer at open: no commit.
    Framebuffer,
    /// The modeset request for a framebuffer, test-only first.
    Commit(&'a dyn Fn(&KmsDisplay, u32) -> Request),
}

/// How a walk step ended.
enum StepEnd {
    /// The new buffers are the buffers of the display; the buffer of the
    /// proof, on the screen after a commit.
    Adopted(Bo),
    /// The step failed, and the walk may go on.
    Refused {
        /// The reason, for the log.
        why: String,
        /// The modifier of the buffer that failed, `None` when the step
        /// failed before a buffer existed.
        modifier: Option<u64>,
    },
    /// The real commit failed after its test passed: the walk stops.
    Stopped(DisplayError),
}

impl StepEnd {
    /// A step that failed before a buffer existed.
    fn no_buffer(why: String) -> Self {
        Self::Refused {
            why,
            modifier: None,
        }
    }
}
