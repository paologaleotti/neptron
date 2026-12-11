use std::os::fd::OwnedFd;
use std::rc::Rc;
use std::time::Duration;

use neptron_backend::{CoreRender, Display, DisplayError, GpuFrameTime, OutputPicture, ReadError};
use neptron_gfx::OutputBuffer;
use neptron_gfx::gles::{GbmTarget, GlesError, GlesRenderer};
use neptron_safety::ValidatedMode;
use neptron_types::{FlipEvent, GpuCaps, Modeline, Scene, TvStandard};

use super::KmsError;
use super::device::{self, Card, Objects, PLANE_FB_ID};
use super::events;
use super::ffi::{self, Bo, Gbm, GbmDevice, LinearBy};
use super::request::{self, NONBLOCK, PAGE_FLIP_EVENT, Request};
use crate::{
    ConnectorClass, FlipState, FramebufferLayout, ScanoutLayout, ScanoutStep, VblankCounter,
    WireMode,
};

/// What the caller decides for the display. The backend decides nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KmsConfig {
    /// The GPU capabilities from the capability table.
    pub caps: GpuCaps,
    /// The output named in the settings, such as `VGA-1`.
    pub output: Option<String>,
    /// The monitor profile is a CRT; it decides the connector when several
    /// are connected.
    pub crt: bool,
    /// Width of the scanout buffers: the widest mode the caller will set.
    pub buffer_width: u16,
    /// Height of the scanout buffers: the tallest mode the caller will set.
    pub buffer_height: u16,
    /// Route a writeback connector with each mode, for
    /// [`KmsDisplay::capture`]. Off in the product.
    pub writeback: bool,
    /// The scanout layout that the caller allows
    /// ([`crate::accepted_modifiers`], [`crate::linear_fallback`]).
    pub scanout: ScanoutLayout,
}

/// The [`Display`] on DRM/KMS. `docs/spec/kms.md` defines it.
///
/// Only a [`ValidatedMode`] reaches the kernel. The display is not `Send`:
/// its GL context stays on the thread that made it.
pub struct KmsDisplay {
    // Drop order: the renderer (EGL surface and context), then the GBM
    // surface and device, then the descriptor. Drop restores first.
    pub(super) renderer: GlesRenderer,
    pub(super) gbm: Rc<Gbm>,
    pub(super) card: Card,
    pub(super) objects: Objects,
    pub(super) config: KmsConfig,
    pub(super) state: FlipState,
    pub(super) wire: WireMode,
    pub(super) framebuffers: [Option<(usize, u32)>; FB_SLOTS],
    pub(super) front: Option<Bo>,
    pub(super) queued: Option<Bo>,
    pub(super) counter: VblankCounter,
    pub(super) driver: String,
    pub(super) left_on: Vec<String>,
    pub(super) card_name: Option<String>,
    /// The modifier list that the surface asked for.
    pub(super) scanout_asked: Vec<u64>,
    /// The modifier of the first framebuffer, which open adds.
    pub(super) scanout_modifier: Option<u64>,
    /// Why the buffers fell back to linear, for the log.
    pub(super) scanout_fallback: Option<String>,
    /// A mode was committed once: the buffers stay as they are.
    pub(super) first_mode_done: bool,
    /// A fall back to linear buffers ran, so a failure now is final.
    pub(super) fallback_tried: bool,
}

/// The steps of [`crate::open_in_order`] on the descriptors of the
/// launcher.
struct LauncherSteps {
    config: KmsConfig,
}

impl crate::CardSteps for LauncherSteps {
    type Opened = KmsDisplay;
    type Error = KmsError;

    fn turn_off(&mut self, card: &crate::LauncherCard) -> Result<(), String> {
        let fd = ffi::take_launcher_fd(card.fd).map_err(|e| e.to_string())?;
        let card = Card::new(fd, false).map_err(|e| e.to_string())?;
        // The descriptor of this process closes at the return; the
        // launcher keeps its own, so the card stays open and off.
        super::others::turn_off(&card)
    }

    fn open(&mut self, card: &crate::LauncherCard) -> Result<KmsDisplay, KmsError> {
        KmsDisplay::open(ffi::take_launcher_fd(card.fd)?, self.config.clone())
    }
}

/// Framebuffers kept, one per GBM buffer. Mesa's GBM surface has at most
/// four buffers.
pub(super) const FB_SLOTS: usize = 4;
/// The longest wait for a page flip. The slowest field of a shipped profile
/// is about 20 ms and an interlaced frame about 40 ms; this also covers
/// `vkms` under a loaded QEMU.
pub const FLIP_WAIT_LIMIT_MS: u64 = 500;
/// The name of the variable that holds the descriptor from the launcher.
pub const DRM_FD_ENV: &str = "NEPTRON_DRM_FD";

impl KmsDisplay {
    /// The display on the first card that the launcher passes in
    /// `NEPTRON_DRM_FD`: [`from_env_on`](Self::from_env_on) with no card.
    ///
    /// # Errors
    ///
    /// As [`from_env_on`](Self::from_env_on).
    pub fn from_env(config: KmsConfig) -> Result<KmsDisplay, KmsError> {
        KmsDisplay::from_env_on(None, config)
    }

    /// The display on `card`, such as `card1`, of the cards that the
    /// launcher passes in `NEPTRON_DRM_FD`; the first card when `card` is
    /// `None` ([`crate::card_plan`]). Every other card is turned off first
    /// ([`crate::open_in_order`], ADR 0028). A process takes each
    /// descriptor once.
    ///
    /// # Errors
    ///
    /// [`KmsError`] when the variable is missing or wrong, the launcher
    /// does not hold `card`, the descriptor is not a DRM device, or
    /// [`open`](Self::open) fails.
    pub fn from_env_on(card: Option<&str>, config: KmsConfig) -> Result<KmsDisplay, KmsError> {
        let (value, cards) = launcher_value()?;
        let plan = crate::card_plan(&cards, card)
            .map_err(|reason| KmsError::CardPlan { value, reason })?;
        let mut steps = LauncherSteps { config };
        let opened = crate::open_in_order(&plan, &mut steps);
        let mut display = opened.result?;
        display.left_on = opened.left_on;
        display.card_name = plan.chosen.name.clone();
        Ok(display)
    }

    /// The cards that the launcher passes in `NEPTRON_DRM_FD`, each
    /// descriptor marked close-on-exec at once. A run calls it before it
    /// starts any child, such as the mount command of the boot switch of a
    /// Pi 4, so no child gets a DRM master, also of a card that the run
    /// never takes.
    ///
    /// An empty variable is a list of no cards: the launcher found no
    /// card with a connector.
    ///
    /// # Errors
    ///
    /// [`KmsError`] when the variable is missing or wrong, a descriptor is
    /// not a DRM device, or the flag cannot be set.
    pub fn launcher_cards() -> Result<Vec<crate::LauncherCard>, KmsError> {
        let (_, cards) = launcher_value()?;
        for card in &cards {
            ffi::launcher_fd_close_on_exec(card.fd)?;
        }
        Ok(cards)
    }

    /// The card name of the display, such as `card1`, as the launcher
    /// names it. `None` for one card of no name, and for a display that
    /// [`open`](Self::open) made.
    pub fn card_name(&self) -> Option<&str> {
        self.card_name.as_deref()
    }

    /// The other cards of the launcher that refused the commit that turns
    /// them off, each with the reason. Empty on a machine with one card.
    pub fn cards_left_on(&self) -> &[String] {
        &self.left_on
    }

    /// The display on an open DRM device. It chooses the connector, the
    /// CRTC and the plane, makes the buffers and the renderer, and sets no
    /// mode.
    ///
    /// # Errors
    ///
    /// [`KmsError`] for a descriptor that is not a DRM device with atomic
    /// modesetting, no connector by the rule, no CRTC or plane, a buffer
    /// size above the GPU limits, or a GBM or EGL failure.
    pub fn open(fd: OwnedFd, config: KmsConfig) -> Result<KmsDisplay, KmsError> {
        let (w, h) = (config.buffer_width, config.buffer_height);
        if w == 0 || h == 0 || w > config.caps.max_width || h > config.caps.max_height {
            return Err(KmsError::BufferSize {
                width: w,
                height: h,
                max_width: config.caps.max_width,
                max_height: config.caps.max_height,
            });
        }
        let card = Card::new(fd, config.writeback)?;
        let driver = card.driver_name();
        let objects = device::select(
            &card,
            config.output.as_deref(),
            config.crt,
            config.writeback,
        )?;
        crate::turn_off_other_crtcs(&mut super::others::ChosenCard(&card), objects.crtc)?;
        let device = Rc::new(GbmDevice::new(card.duplicate()?)?);
        let (offer, unread) = scanout_offer(&card, &objects);
        let asked = crate::accepted_modifiers(&offer, |m| device.plane_count(m), config.scanout);
        let (gbm, renderer, asked, fallback, fallback_tried) =
            match buffers(&device, (w, h), &asked) {
                Ok((gbm, renderer)) => (gbm, renderer, asked, unread, false),
                Err(e)
                    if crate::fallback_allowed(
                        false,
                        false,
                        false,
                        config.scanout,
                        &asked,
                        None,
                    ) =>
                {
                    let why = crate::fallback_line(ScanoutStep::Buffers, &e.to_string());
                    let linear = crate::linear_modifiers(&asked);
                    // A device of its own gives the new renderer an EGL
                    // display of its own, as in make_linear.
                    let device = Rc::new(GbmDevice::new(card.duplicate()?)?);
                    let (gbm, renderer) = buffers(&device, (w, h), &linear)?;
                    (gbm, renderer, linear, Some(why), true)
                }
                Err(e) => return Err(e),
            };
        let mut display = KmsDisplay {
            renderer,
            gbm,
            card,
            objects,
            config,
            state: FlipState::new(),
            wire: WireMode::new(),
            framebuffers: [None; FB_SLOTS],
            front: None,
            queued: None,
            counter: VblankCounter::new(),
            driver,
            left_on: Vec::new(),
            card_name: None,
            scanout_asked: asked,
            scanout_modifier: None,
            scanout_fallback: fallback,
            first_mode_done: false,
            fallback_tried,
        };
        if let Err(e) = display.first_framebuffer() {
            if !display.may_fall_back() {
                return Err(KmsError::FirstFramebuffer(e));
            }
            display.make_linear(ScanoutStep::FirstFramebuffer, &e.to_string())?;
        }
        Ok(display)
    }

    /// True when a failure of the buffers now makes them again, linear
    /// ([`crate::fallback_allowed`]).
    pub(super) fn may_fall_back(&self) -> bool {
        crate::fallback_allowed(
            self.fallback_tried,
            self.first_mode_done,
            self.renderer.has_core(),
            self.config.scanout,
            &self.scanout_asked,
            self.scanout_modifier,
        )
    }

    /// Makes the buffers and the renderer again with linear buffers, after
    /// a failure of buffers that are not linear at `step`, and adds the
    /// first framebuffer. Only before the first mode: no buffer is on
    /// screen or queued, and no core context lives in the renderer yet.
    pub(super) fn make_linear(&mut self, step: ScanoutStep, error: &str) -> Result<(), KmsError> {
        // Set before any step that can fail, so that a failed fall back is
        // final.
        self.fallback_tried = true;
        for (_, fb) in self.framebuffers.iter_mut().filter_map(Option::take) {
            // The kernel removes a framebuffer it still has when the
            // descriptor closes; none of these is on screen.
            let _ = drm_ffi::mode::rm_fb(std::os::fd::AsFd::as_fd(&self.card), fb);
        }
        let size = (self.config.buffer_width, self.config.buffer_height);
        let linear = crate::linear_modifiers(&self.scanout_asked);
        // A device of its own gives the new renderer an EGL display of its
        // own: the old renderer terminates its display when it drops.
        let device = Rc::new(GbmDevice::new(self.card.duplicate()?)?);
        let (gbm, renderer) = buffers(&device, size, &linear)?;
        // The old renderer holds the old surface: it goes first.
        self.renderer = renderer;
        self.gbm = gbm;
        self.scanout_asked = linear;
        self.scanout_modifier = None;
        self.scanout_fallback = Some(crate::fallback_line(step, error));
        self.first_framebuffer().map_err(KmsError::FirstFramebuffer)
    }

    /// Why the buffers are linear although the caller allowed other
    /// layouts: a fall back, or an `IN_FORMATS` blob that cannot be read;
    /// `None` when no step failed.
    pub fn scanout_fallback(&self) -> Option<&str> {
        self.scanout_fallback.as_deref()
    }

    /// Draws black into one buffer of the surface and adds its
    /// framebuffer, with no commit: the layout of the buffers is known,
    /// and proven to go to the kernel, before the first mode.
    fn first_framebuffer(&mut self) -> Result<(), DisplayError> {
        let (w, h) = (self.config.buffer_width, self.config.buffer_height);
        self.renderer
            .draw_to_window(&super::mode::black(), u32::from(w), u32::from(h))
            .map_err(render_error)?;
        let (bo, _) = self.lock_swapped()?;
        self.gbm.release(bo);
        Ok(())
    }

    /// The modifier list that the surface asked for
    /// ([`crate::accepted_modifiers`]); empty for a surface made with the
    /// linear usage flag from the start.
    pub fn scanout_modifiers_asked(&self) -> &[u64] {
        &self.scanout_asked
    }

    /// The modifier of the scanout buffers, from the first framebuffer:
    /// `MOD_LINEAR`, an accepted modifier of the plane, or `MOD_INVALID`
    /// for a surface made with the linear usage flag. `None` only before
    /// that framebuffer, which open adds.
    pub fn scanout_modifier(&self) -> Option<u64> {
        self.scanout_modifier
    }

    /// The frames whose GPU times the renderer dropped, each counted once
    /// (`GlesRenderer::gpu_times_dropped`).
    pub fn gpu_times_dropped(&self) -> u64 {
        self.renderer.gpu_times_dropped()
    }

    /// The connector in use, such as `VGA-1`.
    pub fn connector_name(&self) -> &str {
        &self.objects.connector_name
    }

    /// The `subconnector` property of the connector in use, by its enum
    /// name: `VGA`, `DVI-D`, `HDMI`, `DP`, `Native`, `Unknown` for
    /// DisplayPort, `DVI-D` or `DVI-A` for DVI-I. `None` when the
    /// connector has none.
    pub fn subconnector(&self) -> Option<&str> {
        self.objects.subconnector.as_deref()
    }

    /// The class of the connector in use: a composite connector is
    /// [`ConnectorClass::Analog`].
    pub fn connector_class(&self) -> ConnectorClass {
        self.objects.class
    }

    /// The TV standards the connector in use can set: `None` when it has
    /// no `TV mode` property (HDMI, VGA, `vkms`), else the standards whose
    /// [`TvStandard::kms_name`] is a value of the property. A name with two
    /// line systems (`PAL`, `Mono`) gives both standards; the driver's
    /// check refuses a pair it does not have, and `set_mode` then refuses
    /// the mode. A mode without a standard is refused on a connector with
    /// the property.
    pub fn tv_standards(&self) -> Option<Vec<TvStandard>> {
        self.objects.tv_mode.as_ref().map(crate::tv::offered)
    }

    /// Lowers the caps that [`Display::caps`] reports to `limit`: the
    /// highest pixel clock and the largest mode, never up. The buffers
    /// stay. The caller decides it, for an output that turns out to be
    /// analog after the display opened with digital limits.
    pub fn lower_caps(&mut self, limit: &GpuCaps) {
        self.config.caps = crate::lowered_caps(&self.config.caps, limit);
    }

    /// The kernel id of the CRTC in use.
    pub fn crtc_id(&self) -> u32 {
        self.objects.crtc
    }

    /// The driver name, such as `i915` or `vkms`.
    pub fn driver_name(&self) -> &str {
        &self.driver
    }

    /// True when the surface was made with a modifier list
    /// ([`crate::accepted_modifiers`]), false when with the linear usage
    /// flag.
    pub fn linear_by_modifier(&self) -> bool {
        self.gbm.linear_by() == LinearBy::Modifier
    }

    /// The framebuffer of a locked buffer: from the table, or added once.
    pub(super) fn framebuffer_for(&mut self, bo: &Bo) -> Result<u32, DisplayError> {
        let key = bo.key();
        if let Some((_, fb)) = self.framebuffers.iter().flatten().find(|(k, _)| *k == key) {
            return Ok(*fb);
        }
        let Some(slot) = self.framebuffers.iter().position(Option::is_none) else {
            return Err(DisplayError::Device {
                operation: "add a framebuffer",
                reason: format!("the GBM surface gave more than {FB_SLOTS} buffers"),
            });
        };
        let modifier = self.gbm.modifier(bo);
        let Some(layout) = crate::framebuffer_layout(modifier, self.gbm.offered()) else {
            return Err(DisplayError::Device {
                operation: "add a framebuffer",
                reason: format!(
                    "the GBM buffer has the modifier {modifier:#x}, which the surface did not ask for"
                ),
            });
        };
        self.scanout_modifier.get_or_insert(modifier);
        let info = self.gbm.info(bo);
        let fd = std::os::fd::AsFd::as_fd(&self.card);
        let added = match layout {
            FramebufferLayout::Linear => drm_ffi::mode::add_fb(
                fd,
                info.width,
                info.height,
                info.stride,
                BITS_PER_PIXEL,
                COLOUR_DEPTH,
                info.handle,
            )
            .map(|fb| fb.fb_id),
            FramebufferLayout::Modifier(modifier) => drm_ffi::mode::add_fb2(
                fd,
                info.width,
                info.height,
                crate::FORMAT_XRGB8888,
                &[info.handle, 0, 0, 0],
                &[info.stride, 0, 0, 0],
                &[0; 4],
                &[modifier, 0, 0, 0],
                FB_MODIFIERS,
            )
            .map(|fb| fb.fb_id),
        };
        let fb = added.map_err(|e| DisplayError::Device {
            operation: "add a framebuffer",
            reason: e.to_string(),
        })?;
        self.framebuffers[slot] = Some((key, fb));
        Ok(fb)
    }

    /// Queues the page flip of the buffer that the last swap made the
    /// front buffer of the GBM surface.
    fn commit_swapped(&mut self) -> Result<(), DisplayError> {
        let (bo, fb) = self.lock_swapped()?;
        let mut req = Request::new();
        req.add(
            self.objects.plane,
            self.objects.props.plane[PLANE_FB_ID],
            u64::from(fb),
        );
        if let Err(refusal) = request::commit(&req, &self.card, NONBLOCK | PAGE_FLIP_EVENT) {
            self.gbm.release(bo);
            return Err(refusal.device("page flip commit"));
        }
        self.queued = Some(bo);
        self.state.flip_queued();
        Ok(())
    }

    /// Locks the buffer the renderer just swapped, with its framebuffer.
    pub(super) fn lock_swapped(&mut self) -> Result<(Bo, u32), DisplayError> {
        let bo = self.gbm.lock_front().ok_or(DisplayError::Device {
            operation: "lock the GBM front buffer",
            reason: "the surface has no swapped buffer".to_owned(),
        })?;
        match self.framebuffer_for(&bo) {
            Ok(fb) => Ok((bo, fb)),
            Err(e) => {
                self.gbm.release(bo);
                Err(e)
            }
        }
    }
}

/// The GBM surface of `size` with `modifiers` on `device`, and the
/// renderer on it.
fn buffers(
    device: &Rc<GbmDevice>,
    (w, h): (u16, u16),
    modifiers: &[u64],
) -> Result<(Rc<Gbm>, GlesRenderer), KmsError> {
    let gbm = Rc::new(Gbm::new(
        Rc::clone(device),
        u32::from(w),
        u32::from(h),
        modifiers,
    )?);
    let target: Rc<dyn GbmTarget> = gbm.clone();
    let renderer = GlesRenderer::on_gbm(target)?;
    Ok((gbm, renderer))
}

/// The modifiers that the primary plane offers for XRGB8888, from its
/// `IN_FORMATS` blob. A driver without `DRM_CAP_ADDFB2_MODIFIERS` or a
/// plane with no blob offers none. Plane properties or a blob that cannot
/// be read offer none too, with the reason for the log.
fn scanout_offer(card: &Card, objects: &Objects) -> (Vec<u64>, Option<String>) {
    if !card.addfb2_modifiers() {
        return (Vec::new(), None);
    }
    let id = match &objects.in_formats {
        Ok(Some(id)) => *id,
        Ok(None) => return (Vec::new(), None),
        Err(e) => {
            return (
                Vec::new(),
                Some(format!(
                    "no scanout layout read from the plane ({e}); the buffers are linear"
                )),
            );
        }
    };
    let read = card.blob(id).map_err(|e| e.to_string()).and_then(|bytes| {
        crate::offered_modifiers(&bytes, crate::FORMAT_XRGB8888).map_err(|e| e.to_string())
    });
    match read {
        Ok(offer) => (offer, None),
        Err(e) => (
            Vec::new(),
            Some(format!(
                "no scanout layout read from the plane ({e}); the buffers are linear"
            )),
        ),
    }
}

const BITS_PER_PIXEL: u32 = 32;
const COLOUR_DEPTH: u32 = 24;
/// `DRM_MODE_FB_MODIFIERS`: the `modifier` field of `ADDFB2` is valid.
const FB_MODIFIERS: u32 = 2;

impl Display for KmsDisplay {
    fn caps(&self) -> &GpuCaps {
        &self.config.caps
    }

    fn set_mode(&mut self, mode: &ValidatedMode) -> Result<Modeline, DisplayError> {
        self.commit_mode(mode)
    }

    fn present(&mut self, scene: &Scene) -> Result<(), DisplayError> {
        self.state.check_present()?;
        let Some(m) = self.wire.on_wire() else {
            return Err(DisplayError::NoMode);
        };
        self.renderer
            .draw_to_window(scene, u32::from(m.hactive), u32::from(m.vactive))
            .map_err(render_error)?;
        self.commit_swapped()
    }

    fn present_read(
        &mut self,
        scene: &Scene,
    ) -> Result<Result<OutputPicture, ReadError>, DisplayError> {
        self.state.check_present()?;
        let Some(m) = self.wire.on_wire() else {
            return Err(DisplayError::NoMode);
        };
        let (width, height) = (u32::from(m.hactive), u32::from(m.vactive));
        let mut pixels = vec![0; width as usize * height as usize * 4];
        let mut out = OutputBuffer {
            data: &mut pixels,
            width,
            height,
            pitch: width as usize * 4,
        };
        let read = self
            .renderer
            .draw_to_window_read(scene, &mut out)
            .map_err(render_error)?;
        self.commit_swapped()?;
        Ok(match read {
            Ok(()) => Ok(OutputPicture {
                width,
                height,
                pixels,
            }),
            Err(e) => Err(ReadError::Failed {
                reason: e.to_string(),
            }),
        })
    }

    fn wait_flip(&mut self) -> Result<FlipEvent, DisplayError> {
        self.state.check_wait()?;
        let limit = Duration::from_millis(FLIP_WAIT_LIMIT_MS);
        match events::wait_flip(&self.card, self.objects.crtc, limit) {
            Ok(Some(flip)) => {
                self.flip_done();
                Ok(FlipEvent {
                    time_ns: flip.time_ns,
                    sequence: self.counter.extend(flip.frame),
                })
            }
            Ok(None) => Err(DisplayError::Device {
                operation: "wait for the page flip",
                reason: format!(
                    "no page-flip event within {FLIP_WAIT_LIMIT_MS} ms; the flip stays pending"
                ),
            }),
            Err(e) => Err(DisplayError::Device {
                operation: "read the DRM events",
                reason: e.to_string(),
            }),
        }
    }

    fn blank(&mut self) -> Result<(), DisplayError> {
        self.commit_blank()
    }

    fn core_render(&mut self) -> Option<&mut dyn CoreRender> {
        Some(self)
    }

    fn gpu_time(&self) -> Option<GpuFrameTime> {
        self.renderer.gpu_time().map(|t| GpuFrameTime {
            frame: t.frame,
            core_ns: t.core_ns,
            compose_ns: t.compose_ns,
            gap_ns: t.gap_ns,
            span_ns: t.span_ns,
        })
    }
}

impl KmsDisplay {
    /// The queued buffer is on the screen now; the one before goes back.
    pub(super) fn flip_done(&mut self) {
        self.state.flip_done();
        if let Some(old) = self.front.take() {
            self.gbm.release(old);
        }
        self.front = self.queued.take();
    }
}

/// A scene the renderer refuses is the caller's error; anything else is the
/// device's.
pub(super) fn render_error(e: GlesError) -> DisplayError {
    match e {
        GlesError::Scene(_)
        | GlesError::ScaleTooLarge { .. }
        | GlesError::TextureTooLarge { .. }
        | GlesError::OutputTooLarge { .. }
        | GlesError::UnknownImage { .. }
        | GlesError::PictureTooLarge { .. } => DisplayError::SceneRefused {
            reason: e.to_string(),
        },
        other => DisplayError::Device {
            operation: "draw the scene",
            reason: other.to_string(),
        },
    }
}

/// The value of `NEPTRON_DRM_FD` and its cards. A missing variable is an
/// error; an empty one is a list of no cards.
fn launcher_value() -> Result<(String, Vec<crate::LauncherCard>), KmsError> {
    let Some(raw) = std::env::var_os(DRM_FD_ENV) else {
        return Err(KmsError::Env {
            value: String::new(),
            reason: crate::CardListError::Missing,
        });
    };
    let value = raw.to_string_lossy().into_owned();
    let cards = crate::parse_launcher_cards(&value).map_err(|reason| KmsError::Env {
        value: value.clone(),
        reason,
    })?;
    Ok((value, cards))
}
