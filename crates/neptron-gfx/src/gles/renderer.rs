use std::ops::Range;
use std::rc::Rc;

use neptron_types::{Frame, FrameOrigin, GamePicture, GpuFrame, Rect, Scene, VerticalBlend};

use super::changed::Shown;
use super::cover::{Area, outside, uncovered};
use super::ffi::{
    Buffer, CoreGl, Discard, EglContext, Framebuffer, GbmTarget, Gl, Mark, Program, StampQueries,
    Storage, Texture, Uniform,
};
use super::gpu_time::GpuTimes;
use super::{CoreOffer, FrameGpuTimes, GlesError};

mod core;
use super::quad::{Quad, quad};
use super::shader::{self, VARIANTS, Variant};
use super::texels;
use crate::reference::{Pattern, Turn, check_frame, check_output, check_rect, check_scanlines};
use crate::{Image, OutputBuffer, RectKind};

/// Draws a [`Scene`] with EGL and OpenGL ES 2, with the pixel rules of
/// [`ReferenceRenderer`](crate::ReferenceRenderer).
///
/// # Pixels
///
/// The renderer draws two quads: the game frame into `dest`, then the UI
/// canvas into `ui_dest`, over black. The UI canvas is opaque, so the game
/// quad is drawn only in the parts of its area outside the UI quad, with
/// one scissor rectangle each, and not at all (with no upload) when the UI
/// covers it. The pixels are the same, and a menu or a dialog over a game
/// costs the GPU less than the game alone.
///
/// A quad covers only the output pixels whose source pixel is inside the
/// frame; the rest stays black, as in the reference. Each quad uses the
/// program of the axes that blend: sharp bilinear at a scale that is not
/// a whole number. The fragment shader computes the taps of each output
/// pixel from its position with the integer rules of the reference, in
/// 32-bit floats that hold every value exactly, and reads each tap with
/// one `NEAREST` texture read. Each source image is a texture of 8-bit
/// channels, expanded on upload exactly as the reference expands them. So
/// nearest output equals the reference byte for byte.
/// The shader blends the taps and rounds half up, as the reference does,
/// but in floats: a blend whose exact value is within float error of a
/// half can round the other way, so a channel can differ by 1. The shader
/// needs highp floats with the 23-bit precision of an IEEE 32-bit float,
/// and [`headless`](Self::headless) checks that the driver gives it.
///
/// A turn of the game picture (`scene.rotation`) costs no extra pass. The
/// quad and its per-axis maths work on the axes of the turned picture, as
/// the reference does: for `R90` and `R270` the columns of the quad take
/// the lines of the crop, and an axis that runs against the frame takes
/// the mirrored crop. The shader then maps each tap to its frame pixel
/// with an exact integer offset and sign per axis and a swap of the two
/// axes, before its texture read. The texture is not turned.
///
/// The UI canvas takes the same path with its own turn and filter
/// (`scene.ui_rotation` and `scene.ui_filter`) and the whole canvas as the
/// crop, so a turned canvas also costs no extra pass, and a canvas below a
/// scale of 1 with sharp bilinear uses the blend programs of the game.
///
/// Scanlines follow the same split. The pattern of dark lines comes from
/// the reference code and reaches the shader as a uniform. On a nearest
/// pixel the shader darkens with exact integer steps, so it equals the
/// reference. On a blended pixel it scales the float blend before its one
/// rounding, so a channel can differ by 1.
///
/// The flicker filter (`scene.vertical_blend`) is a constant of the
/// program too: its programs compute the scaled picture on the line above,
/// the line and the line below, each rounded once, and blend them with the
/// exact integer rule of the reference. The game quad then covers one more
/// line of `dest` above and below the lines that sample inside the frame,
/// as a black line next to the picture takes a quarter of it. A nearest
/// picture equals the reference; a blended pixel of sharp bilinear can
/// differ by 1, as its three lines can.
///
/// The renderer refuses what the reference refuses, with
/// [`GlesError::Scene`]. It also refuses a scene that the shader cannot
/// compute exactly ([`GlesError::ScaleTooLarge`]), and images or outputs
/// above the GL limits.
///
/// # Target
///
/// [`headless`](Self::headless) makes a context with no display on the
/// Mesa surfaceless platform. It draws into a framebuffer object, and
/// [`render`](Self::render) reads the pixels back.
///
/// All surfaceless renderers of a process share one EGL display. When EGL
/// has `EGL_KHR_display_reference`, each renderer holds a reference to it,
/// and dropping one renderer leaves the others working. Without that
/// extension a renderer never terminates the display, so the display stays
/// initialized until the process ends.
///
/// [`on_gbm`](Self::on_gbm) makes a context on the GBM platform with a
/// window surface on the KMS backend's GBM surface, and
/// [`draw_to_window`](Self::draw_to_window) draws into it and swaps. That
/// display belongs to the renderer alone and ends with it. Both targets
/// share one draw function, so they give the same pixels.
///
/// # Threads and allocation
///
/// The renderer is not `Send`: its GL context stays on the thread that
/// made it. Each call makes the context current first, which replaces any
/// other context that is current on the thread. Dropping the renderer
/// releases the current context of the thread. Textures, the buffer of
/// source texels, the copy of the UI canvas and the read-back buffer are
/// made on the first call. A source texture, the buffer of source texels
/// and the copy of the canvas only grow; the read-back buffer is made
/// again when the output size changes. Other calls allocate nothing.
///
/// # UI uploads
///
/// The UI texture keeps its canvas between calls. A call sends only the
/// rows of the canvas from the first to the last that differ from the
/// canvas the texture holds, and a canvas with no change sends nothing
/// ([`ui_rows_uploaded`](Self::ui_rows_uploaded) counts the rows sent).
/// The texture holds the canvas upright, whatever its turn, so the rows
/// are canvas rows: a turn or a change of the turn sends nothing.
/// The game frame goes whole in every call.
///
/// # GPU pictures
///
/// A [`GamePicture::Gpu`] picture names the image of the context of a GL
/// core that this renderer made ([`core_create`](Self::core_create)). The
/// renderer samples that image through the same quad, shader, scale,
/// filter, scanlines and turn as a frame in memory; a bottom-left origin
/// turns the frame lines upside down before the turn. An image that the
/// renderer does not hold gives [`GlesError::UnknownImage`]. The draw
/// waits in the GPU for the draws of the core and orders the next core
/// frame after itself.
///
/// # GPU times
///
/// Where GL has timestamps (`GL_EXT_disjoint_timer_query`, or
/// `GL_ARB_timer_query` for a desktop GL core), each draw into the window
/// and each core frame write a start and an end timestamp, and
/// [`gpu_time`](Self::gpu_time) gives the times of the newest frame whose
/// timestamps are there. No call waits for a timestamp.
///
/// # Byte order
///
/// Source pixels are native-endian. An `XRGB8888` pixel goes to GL as the
/// bytes B, G, R, X, which is its little-endian layout, so the module does
/// not build for a big-endian target.
pub struct GlesRenderer {
    game: SourceTexture,
    ui: SourceTexture,
    ui_rows_uploaded: u64,
    game_uploads: u64,
    game_parts_drawn: u64,
    target: Option<Offscreen>,
    /// The context of a core that draws with GL, and its image. It goes
    /// before `context` in the drop order, though [`Drop`] destroys it
    /// first in any case.
    core: Option<CoreGl>,
    /// The probe of [`core_offer`](Self::core_offer), once per renderer.
    core_offer: Option<CoreOffer>,
    /// The id of the last core image made.
    last_image: u32,
    /// One program for each [`Variant`], in [`Variant::index`] order.
    programs: [(Program, Uniforms); VARIANTS],
    corners: Buffer,
    max_texture: u32,
    max_output: u32,
    /// The timestamp queries of the renderer's context.
    stamps: Option<StampQueries>,
    /// `glDiscardFramebufferEXT` of the renderer's context.
    discard: Option<Discard>,
    gpu_times: GpuTimes,
    context: EglContext,
}

/// The strings of an EGL display.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EglStrings {
    /// `EGL_VENDOR`, such as `Mesa Project`.
    pub vendor: String,
    /// `EGL_VERSION`, such as `1.5`.
    pub version: String,
    /// `EGL_CLIENT_APIS`, such as `OpenGL OpenGL_ES`.
    pub client_apis: String,
    /// `EGL_EXTENSIONS` of the display, separated by spaces.
    pub extensions: String,
}

impl std::fmt::Debug for GlesRenderer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GlesRenderer")
            .field("output", &self.target.as_ref().map(|t| (t.width, t.height)))
            .finish_non_exhaustive()
    }
}

impl GlesRenderer {
    /// A renderer with no display: an OpenGL ES 2 context on the EGL
    /// surfaceless platform of Mesa.
    ///
    /// # Errors
    ///
    /// [`GlesError`] when EGL does not load, the platform or an OpenGL ES 2
    /// context is not available, highp floats are not 32-bit floats, GL has
    /// no `GL_EXT_texture_format_BGRA8888`, or the program does not compile.
    pub fn headless() -> Result<Self, GlesError> {
        Self::on(EglContext::surfaceless()?)
    }

    /// A renderer that draws into a window surface on the GBM surface of
    /// `target`, for the KMS backend. It also renders into an output buffer
    /// as [`headless`](Self::headless) does. The renderer holds `target`
    /// until it drops, so the GBM objects outlive its EGL surface.
    ///
    /// # Errors
    ///
    /// [`GlesError`] as for [`headless`](Self::headless), and when EGL has
    /// no GBM platform or no config of the GBM format.
    pub fn on_gbm(target: Rc<dyn GbmTarget>) -> Result<Self, GlesError> {
        Self::on(EglContext::on_gbm(target)?)
    }

    /// Makes a window surface on the GBM surface of `target`, a new GBM
    /// surface of the same GBM device, size and format, and draws into it
    /// from now on. The context, its programs and textures, the context of
    /// a core and its image stay, so a core sees no change. The old window
    /// surface stays until [`keep_window`](Self::keep_window), which lets
    /// it go, or [`restore_window`](Self::restore_window), which makes it
    /// the window again. The renderer holds `target` as it holds the
    /// target of [`on_gbm`](Self::on_gbm).
    ///
    /// # Errors
    ///
    /// [`GlesError::CoreFrameOpen`] inside a core frame,
    /// [`GlesError::NoWindow`] on a renderer that was not made on GBM,
    /// [`GlesError::WindowPending`] while an old window surface is kept,
    /// [`GlesError::WindowDevice`] when `target` is on another GBM device,
    /// [`GlesError::WindowLeaked`] after a restore that EGL could not
    /// finish, and [`GlesError::Egl`] when EGL refuses the surface. After an error
    /// the renderer draws into its window surface as before.
    pub fn replace_window(&mut self, target: Rc<dyn GbmTarget>) -> Result<(), GlesError> {
        self.check_no_core_frame("replace the window")?;
        self.context.replace_window(target)
    }

    /// Lets the old window surface go after a
    /// [`replace_window`](Self::replace_window): the new one stays the
    /// window. Nothing happens when no old window surface is kept.
    pub fn keep_window(&mut self) {
        self.context.keep_window();
    }

    /// Makes the old window surface the window again after a
    /// [`replace_window`](Self::replace_window), and lets the new one go.
    /// Nothing happens when no old window surface is kept.
    pub fn restore_window(&mut self) {
        self.context.restore_window();
    }

    /// A renderer with no display that draws into an EGL pbuffer of
    /// `width` by `height` through [`draw_to_window`](Self::draw_to_window),
    /// and reads it back with [`read_window`](Self::read_window). A pbuffer
    /// is a window-system framebuffer, as the window surface on GBM is, so
    /// drivers treat it as a window (Mesa turns `gl_FragCoord` upside down
    /// for it and not for a framebuffer object). It is for checks of the
    /// window path, such as `gles_compare`.
    ///
    /// # Errors
    ///
    /// [`GlesError`] as for [`headless`](Self::headless), and when EGL
    /// cannot make the pbuffer.
    pub fn pbuffer(width: u32, height: u32) -> Result<Self, GlesError> {
        Self::on(EglContext::surfaceless_pbuffer(width, height)?)
    }

    /// Reads the `out.width` by `out.height` pixels at the origin of the
    /// window surface into `out`, as [`render`](Self::render) reads its
    /// framebuffer object: after a [`draw_to_window`](Self::draw_to_window)
    /// of that size, the drawn picture. It allocates its read buffer on
    /// each call, so it is for checks, not for a frame loop.
    ///
    /// # Errors
    ///
    /// [`GlesError::NoWindow`] on a renderer with no window surface,
    /// [`GlesError::Scene`] for an output buffer that is too small, and
    /// [`GlesError::Gl`] for a failed read.
    pub fn read_window(&mut self, out: &mut OutputBuffer<'_>) -> Result<(), GlesError> {
        if !self.context.has_window() {
            return Err(GlesError::NoWindow);
        }
        check_output(out)?;
        let gl = self.context.current()?;
        gl.bind_window();
        let mut pixels = vec![0; out.width as usize * out.height as usize * 4];
        gl.read_rgba(out.width, out.height, &mut pixels)?;
        gl.check("glReadPixels of the window")?;
        copy_out(&pixels, out);
        Ok(())
    }

    /// Draws `scene` into the window surface as a `width` by `height`
    /// output at the GL origin, the bottom left, and swaps: the frame
    /// becomes the front buffer of the GBM surface. The pixels are the
    /// pixels of [`render`](Self::render). A window surface stores the last
    /// GL row first, so the picture is in the last `height` rows of the
    /// surface buffer. The renderer does not touch the rest of the surface,
    /// and after a discard its content is undefined: the plane reads only
    /// the picture. An output with a zero side draws nothing and does not
    /// swap: the surface keeps its front buffer, as `render` leaves its
    /// output unchanged.
    ///
    /// # Errors
    ///
    /// The errors of [`render`](Self::render), and [`GlesError::NoWindow`]
    /// on a renderer with no window surface. Nothing is swapped after an
    /// error.
    pub fn draw_to_window(
        &mut self,
        scene: &Scene<'_>,
        width: u32,
        height: u32,
    ) -> Result<(), GlesError> {
        if !self.context.has_window() {
            return Err(GlesError::NoWindow);
        }
        if !self.draw(scene, width, height, Surface::Window)? {
            return Ok(());
        }
        self.context.swap()
    }

    /// [`draw_to_window`](Self::draw_to_window) as an `out.width` by
    /// `out.height` output, with a read of the drawn picture into `out`
    /// before the swap, as [`read_window`](Self::read_window) reads it.
    /// After the swap the back buffer of a window surface is undefined, so
    /// the read cannot come later. The read stalls the GPU and allocates,
    /// so it is for a request, not for a steady frame.
    ///
    /// The outer result is the draw and the swap; the inner result is the
    /// read. A failed read still swaps, so the frame goes to the display.
    ///
    /// # Errors
    ///
    /// The errors of [`draw_to_window`](Self::draw_to_window). The inner
    /// error is [`GlesError::Scene`] for an output buffer that is too small,
    /// or [`GlesError::Gl`] for a failed read.
    pub fn draw_to_window_read(
        &mut self,
        scene: &Scene<'_>,
        out: &mut OutputBuffer<'_>,
    ) -> Result<Result<(), GlesError>, GlesError> {
        if !self.context.has_window() {
            return Err(GlesError::NoWindow);
        }
        if !self.draw(scene, out.width, out.height, Surface::Window)? {
            return Ok(Ok(()));
        }
        let read = self.read_window(out);
        self.context.swap()?;
        Ok(read)
    }

    fn on(context: EglContext) -> Result<Self, GlesError> {
        let gl = context.current()?;
        gl.check_highp()?;
        gl.require_extension(BGRA_EXTENSION)?;
        // On an error below, dropping the context deletes every object
        // made in it.
        let [a, b, c, d, e, f, g, h] =
            Variant::ALL.map(|v| gl.program(v.name(), shader::VERTEX, &v.fragment()));
        let programs = [a?, b?, c?, d?, e?, f?, g?, h?].map(|p| (p, Uniforms::of(&gl, p)));
        let corners = gl.corner_buffer()?;
        let game = SourceTexture::new(&gl)?;
        let ui = SourceTexture::new(&gl)?;
        let (max_texture, max_viewport) = gl.limits();
        gl.check("renderer setup")?;
        let stamps = context.stamp_queries(&gl)?;
        let discard = context.discard(&gl);
        Ok(Self {
            game,
            ui,
            ui_rows_uploaded: 0,
            game_uploads: 0,
            game_parts_drawn: 0,
            target: None,
            core: None,
            core_offer: None,
            last_image: 0,
            programs,
            corners,
            max_texture,
            max_output: max_texture.min(max_viewport),
            stamps,
            discard,
            gpu_times: GpuTimes::new(),
            context,
        })
    }

    /// Draws `scene` into `out`, with the rules of
    /// [`ReferenceRenderer`](crate::ReferenceRenderer).
    ///
    /// # Errors
    ///
    /// [`GlesError::Scene`] for what the reference refuses,
    /// [`GlesError::CoreFrameOpen`] between
    /// [`core_begin`](Self::core_begin) and [`core_end`](Self::core_end),
    /// and the other [`GlesError`] values for a scene or an output above a limit of this
    /// renderer, or a failed GL call. The renderer checks the scene before
    /// it draws, and `out` is unchanged after an error.
    pub fn render(
        &mut self,
        scene: &Scene<'_>,
        out: &mut OutputBuffer<'_>,
    ) -> Result<(), GlesError> {
        check_output(out)?;
        if !self.draw(scene, out.width, out.height, Surface::Offscreen)? {
            return Ok(());
        }
        let gl = self.context.current()?;
        // The draw made the target at this size, so this changes nothing.
        let target = ensure_target(&gl, &mut self.target, out.width, out.height)?;
        gl.read_rgba(out.width, out.height, &mut target.pixels)?;
        gl.check("glReadPixels")?;
        copy_out(&target.pixels, out);
        Ok(())
    }

    /// Checks `scene` for an output of `width` by `height` and draws it into
    /// `surface`. Returns false, with nothing drawn, for an output with a
    /// zero side. Every target and every finish step goes through this one
    /// function, so they all get the same pixels.
    fn draw(
        &mut self,
        scene: &Scene<'_>,
        width: u32,
        height: u32,
        surface: Surface,
    ) -> Result<bool, GlesError> {
        self.check_no_core_frame("draw")?;
        let size = (width, height);
        let game = match &scene.game {
            Some(GamePicture::Gpu(gpu)) => {
                let storage = self.gpu_storage(gpu)?;
                self.game_draw(scene, (gpu.width, gpu.height), size)?
                    .map(|mut quad| {
                        if gpu.origin == FrameOrigin::BottomLeft {
                            quad.flip_rows();
                        }
                        Draw {
                            picture: Picture::Gpu { storage },
                            quad,
                        }
                    })
            }
            Some(GamePicture::Memory(frame)) => {
                check_frame(frame, Image::Game)?;
                self.game_draw(scene, (frame.width, frame.height), size)?
                    .map(|quad| Draw {
                        picture: Picture::Memory(*frame),
                        quad,
                    })
            }
            None => None,
        };
        let ui = match &scene.ui {
            Some(frame) => {
                check_frame(frame, Image::Ui)?;
                check_rect(&scene.ui_dest, RectKind::UiDest)?;
                let whole = Rect {
                    x: 0,
                    y: 0,
                    w: u32::from(frame.width),
                    h: u32::from(frame.height),
                };
                let (rects, kind) = ((whole, scene.ui_dest), RectKind::UiDest);
                let (rotation, filter) = (scene.ui_rotation, scene.ui_filter);
                let picture = (frame.width, frame.height);
                let effects = (None, VerticalBlend::None);
                quad(picture, rects, rotation, filter, effects, kind, size)?.map(|quad| Draw {
                    picture: Picture::Memory(*frame),
                    quad,
                })
            }
            None => None,
        };
        if width == 0 || height == 0 {
            return Ok(false);
        }
        self.check_sizes(size, game.as_ref(), ui.as_ref())?;

        // The UI is opaque and drawn last, so the game is drawn only
        // outside it, and not at all when the UI covers it.
        let cover = ui.as_ref().and_then(|d| Area::of(d.quad.visible));
        let parts = match (game.as_ref().and_then(|d| Area::of(d.quad.visible)), cover) {
            (Some(area), Some(cover)) => outside(area, cover),
            (area, None) => [area, None, None, None],
            (None, Some(_)) => [None; 4],
        };
        let game = game.filter(|_| parts.iter().any(Option::is_some));
        // Both quads are opaque, so only the pixels that neither draws
        // need a clear.
        let covers = [&game, &ui].map(|d| d.as_ref().and_then(|d| Area::within(d.quad.visible)));
        let clears = Area::new(0, 0, width, height).map(|screen| uncovered(screen, covers));
        let read_core = game
            .as_ref()
            .is_some_and(|d| matches!(d.picture, Picture::Gpu { .. }));

        let gl = self.context.current()?;
        gl.drain_errors()?;
        if read_core {
            // Before the start timestamp, so the time of the composite holds
            // no wait for the core.
            self.core
                .as_mut()
                .ok_or(GlesError::NoCoreContext {
                    operation: "draw a GPU picture",
                })?
                .before_read(&self.context)?;
        }
        let stamp = match (surface, &self.stamps) {
            (Surface::Window, Some(queries)) => {
                queries.read_compose(&gl, &mut self.gpu_times);
                Some(ComposeStamp::start(
                    queries,
                    self.gpu_times.compose_slot(read_core),
                ))
            }
            _ => None,
        };
        match surface {
            Surface::Offscreen => {
                let target = ensure_target(&gl, &mut self.target, width, height)?;
                gl.begin(target.framebuffer, width, height);
            }
            Surface::Window => {
                gl.begin_window(width, height);
                if let Some(discard) = &self.discard {
                    discard.window();
                }
            }
        }
        if let Some(clears) = &clears {
            gl.clear_parts(clears, height);
        }
        if let Some(draw) = &game {
            let (texture, storage) = match draw.picture {
                Picture::Memory(frame) => {
                    self.game.upload(&gl, &frame)?;
                    self.game_uploads = self.game_uploads.saturating_add(1);
                    (self.game.texture, self.game.size)
                }
                Picture::Gpu { storage } => {
                    let core = self.core.as_ref().ok_or(GlesError::NoCoreContext {
                        operation: "draw a GPU picture",
                    })?;
                    (core.imported(), storage)
                }
            };
            self.bind(&gl, draw, texture, storage, (width, height));
            for part in parts.into_iter().flatten() {
                gl.scissor(cover.map(|_| part), height);
                gl.draw_quad();
                self.game_parts_drawn = self.game_parts_drawn.saturating_add(1);
            }
            gl.scissor(None, height);
        }
        if let Some(draw) = &ui {
            if let Picture::Memory(frame) = draw.picture {
                let rows = self.ui.upload_changed(&gl, &frame)?;
                self.ui_rows_uploaded = self.ui_rows_uploaded.saturating_add(u64::from(rows));
            }
            self.bind(&gl, draw, self.ui.texture, self.ui.size, (width, height));
            gl.draw_quad();
        }
        drop(stamp);
        gl.check("draw")?;
        if read_core && let Some(core) = self.core.as_mut() {
            core.after_read(&self.context, &gl)?;
        }
        Ok(true)
    }

    /// Binds the program, `texture` with its `storage` size in texels, and
    /// the uniforms of `draw`.
    fn bind(
        &self,
        gl: &Gl<'_>,
        draw: &Draw<'_>,
        texture: Texture,
        storage: (u32, u32),
        size: (u32, u32),
    ) {
        // Variant::index is below VARIANTS for every variant: the shader
        // tests check it for each one.
        let (program, uniforms) = &self.programs[draw.quad.variant.index()];
        gl.bind_quad(*program, self.corners, texture);
        uniforms.set(gl, &draw.quad, size, storage);
    }

    /// The quad of the game picture of `scene`, a picture of `picture`
    /// pixels, after the checks of the reference.
    fn game_draw(
        &self,
        scene: &Scene<'_>,
        picture: (u16, u16),
        size: (u32, u32),
    ) -> Result<Option<Quad>, GlesError> {
        check_rect(&scene.crop, RectKind::Crop)?;
        check_rect(&scene.dest, RectKind::Dest)?;
        check_scanlines(&scene.scanlines)?;
        let turn = Turn::of(scene.crop, picture, scene.rotation);
        let pattern = Pattern::of(scene.scanlines, turn.lines.crop_len, scene.dest.h);
        let rects = (scene.crop, scene.dest);
        let (rotation, filter) = (scene.rotation, scene.filter);
        quad(
            picture,
            rects,
            rotation,
            filter,
            (pattern, scene.vertical_blend),
            RectKind::Dest,
            size,
        )
    }

    /// The storage size of the core image that `gpu` names, after a check
    /// that the renderer holds it and that the picture fits it.
    fn gpu_storage(&self, gpu: &GpuFrame) -> Result<(u32, u32), GlesError> {
        let core = self
            .core
            .as_ref()
            .filter(|core| core.id() == gpu.image)
            .ok_or(GlesError::UnknownImage { image: gpu.image })?;
        let (max_width, max_height) = core.size();
        if gpu.width > max_width || gpu.height > max_height {
            return Err(GlesError::PictureTooLarge {
                width: gpu.width,
                height: gpu.height,
                max_width,
                max_height,
            });
        }
        Ok((u32::from(max_width), u32::from(max_height)))
    }

    /// The GPU times of the newest frame whose timestamps came in, or
    /// `None` before the first one. It reads nothing from the GPU: the
    /// draws and the core frames read the timestamps that are there.
    pub fn gpu_time(&self) -> Option<FrameGpuTimes> {
        self.gpu_times.latest()
    }

    /// True when the renderer's context has timestamps, so a draw into
    /// the window has a composite time.
    pub fn measures_gpu_time(&self) -> bool {
        self.stamps.is_some()
    }

    /// Frames that never got times, each counted once: the result of their
    /// composite was not there when its query slot came round, a jump of
    /// the GPU clock spoiled it, a newer frame was given while it waited
    /// for its core half, or the frame took longer than 1 s. A frame whose
    /// core half is lost keeps its composite time and is not counted.
    pub fn gpu_times_dropped(&self) -> u64 {
        self.gpu_times.dropped()
    }

    /// The GL renderer and version strings, such as `softpipe` and
    /// `OpenGL ES 3.1 Mesa 26.1.8`, for logs and reports.
    ///
    /// # Errors
    ///
    /// [`GlesError::Egl`] when the context cannot be made current.
    pub fn gl_strings(&self) -> Result<(String, String), GlesError> {
        Ok(self.context.current()?.names())
    }

    /// The EGL vendor, version, client APIs and extensions of the display,
    /// for a probe of a machine. A string that EGL does not give is empty.
    pub fn egl_strings(&self) -> EglStrings {
        let [vendor, version, client_apis, extensions] = self.context.strings();
        EglStrings {
            vendor,
            version,
            client_apis,
            extensions,
        }
    }

    /// The rows of UI canvases that went to the GPU since the renderer was
    /// made. A canvas goes only in the rows that differ from the canvas
    /// that the texture holds, so a UI that does not change adds nothing.
    pub fn ui_rows_uploaded(&self) -> u64 {
        self.ui_rows_uploaded
    }

    /// The game frames that went to the GPU since the renderer was made. A
    /// game that the UI covers wholly is not sent.
    pub fn game_uploads(&self) -> u64 {
        self.game_uploads
    }

    /// The draws of the game quad since the renderer was made: one for a
    /// game with no UI over it, else one for each part of the game outside
    /// the UI (at most four), and none for a game that the UI covers.
    pub fn game_parts_drawn(&self) -> u64 {
        self.game_parts_drawn
    }

    /// `GL_MAX_TEXTURE_SIZE`: a source image with more pixels in a row, or
    /// more rows, gives [`GlesError::TextureTooLarge`].
    pub fn max_texture_side(&self) -> u32 {
        self.max_texture
    }

    /// The largest output side, from `GL_MAX_TEXTURE_SIZE` and
    /// `GL_MAX_VIEWPORT_DIMS`: a larger output gives
    /// [`GlesError::OutputTooLarge`].
    pub fn max_output_side(&self) -> u32 {
        self.max_output
    }

    fn check_sizes(
        &self,
        (width, height): (u32, u32),
        game: Option<&Draw<'_>>,
        ui: Option<&Draw<'_>>,
    ) -> Result<(), GlesError> {
        if width > self.max_output || height > self.max_output {
            return Err(GlesError::OutputTooLarge {
                width,
                height,
                limit: self.max_output,
            });
        }
        for (draw, image) in [(game, Image::Game), (ui, Image::Ui)] {
            let Some(Picture::Memory(frame)) = draw.map(|d| d.picture) else {
                continue;
            };
            let (width, height) = texture_size(&frame);
            if width > u64::from(self.max_texture) || height > self.max_texture {
                return Err(GlesError::TextureTooLarge {
                    image,
                    width,
                    height,
                    limit: self.max_texture,
                });
            }
        }
        Ok(())
    }
}

/// Where [`GlesRenderer::draw`] draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Surface {
    /// The framebuffer object that `render` reads back.
    Offscreen,
    /// The window surface on GBM, from its origin.
    Window,
}

/// One quad to draw, with the picture that it shows.
struct Draw<'a> {
    picture: Picture<'a>,
    quad: Quad,
}

/// The source of a quad.
#[derive(Clone, Copy)]
enum Picture<'a> {
    /// A frame in memory, uploaded to a texture of the renderer.
    Memory(Frame<'a>),
    /// The image of the core context, with its storage size in texels.
    Gpu {
        /// Width and height of the storage.
        storage: (u32, u32),
    },
}

/// The texture of a source image: one texel per pixel.
fn texture_size(frame: &Frame<'_>) -> (u64, u32) {
    (u64::from(frame.width), u32::from(frame.height))
}

/// The GL extension that uploads `XRGB8888` with no conversion. Mesa has
/// it on every driver.
const BGRA_EXTENSION: &str = "GL_EXT_texture_format_BGRA8888";

/// A texture that holds one source image, with the size of its storage,
/// the buffer that holds texels that GL cannot read from the frame, and
/// the copy of the rows it holds for [`SourceTexture::upload_changed`].
struct SourceTexture {
    texture: Texture,
    size: (u32, u32),
    staging: Vec<u32>,
    shown: Shown,
}

impl SourceTexture {
    fn new(gl: &Gl<'_>) -> Result<Self, GlesError> {
        Ok(Self {
            texture: gl.texture()?,
            size: (0, 0),
            staging: Vec::new(),
            shown: Shown::default(),
        })
    }

    /// Copies `frame` into the top left of the texture.
    fn upload(&mut self, gl: &Gl<'_>, frame: &Frame<'_>) -> Result<(), GlesError> {
        self.reserve(gl, frame);
        self.shown.forget();
        self.write_rows(gl, frame, 0..frame.height)
    }

    /// Copies the rows of `frame` that differ from the image the texture
    /// holds, and returns how many. A frame with no change copies nothing.
    /// The texture keeps its image between frames, so this is for an
    /// image that is often the same, as the UI canvas is.
    fn upload_changed(&mut self, gl: &Gl<'_>, frame: &Frame<'_>) -> Result<u16, GlesError> {
        self.reserve(gl, frame);
        let Some(rows) = self.shown.changed(frame) else {
            return Ok(0);
        };
        if let Err(e) = self.write_rows(gl, frame, rows.clone()) {
            self.shown.forget();
            return Err(e);
        }
        self.shown.record(frame, rows.clone());
        Ok(rows.end - rows.start)
    }

    /// Makes the storage large enough for `frame`. The storage only grows,
    /// so a game that switches between sizes (a hi-res or interlaced SNES
    /// frame, the two widths of the Mega Drive) allocates at its largest
    /// size once, not at each switch. New storage holds no image. The
    /// caller checked the frame and the texture limit, so both sides fit
    /// a `u32`.
    fn reserve(&mut self, gl: &Gl<'_>, frame: &Frame<'_>) {
        let size = (u32::from(frame.width), u32::from(frame.height));
        let storage = grown(self.size, size);
        if storage != self.size {
            gl.allocate(self.texture, Storage::Source, storage.0, storage.1);
            self.size = storage;
            self.shown.forget();
        }
    }

    /// Copies `rows` of `frame` into the same rows of the texture.
    fn write_rows(
        &mut self,
        gl: &Gl<'_>,
        frame: &Frame<'_>,
        rows: Range<u16>,
    ) -> Result<(), GlesError> {
        let band = band(frame, rows.clone())?;
        let data = texels::packed(&band, &mut self.staging)?;
        let (first, count) = (u32::from(rows.start), u32::from(band.height));
        gl.upload(self.texture, data, u32::from(frame.width), first, count)?;
        gl.check("source texture upload")
    }
}

/// The frame of `rows` of `frame`.
fn band<'a>(frame: &Frame<'a>, rows: Range<u16>) -> Result<Frame<'a>, GlesError> {
    let start = usize::from(rows.start) * frame.pitch;
    let data = frame
        .data
        .get(start..)
        .ok_or(GlesError::UploadOutOfBounds {
            len: frame.data.len(),
            width: u32::from(frame.width),
            rows: u32::from(frame.height),
            pitch: frame.pitch,
        })?;
    Ok(Frame {
        data,
        height: rows.end.saturating_sub(rows.start),
        ..*frame
    })
}

/// The storage that holds a frame of `frame` texels after storage of
/// `storage`: each side only grows.
fn grown(storage: (u32, u32), frame: (u32, u32)) -> (u32, u32) {
    (storage.0.max(frame.0), storage.1.max(frame.1))
}

/// The framebuffer object that the headless renderer draws into, and the
/// buffer that receives its pixels.
struct Offscreen {
    framebuffer: Framebuffer,
    texture: Texture,
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

/// The offscreen target of `width` by `height`. Its storage changes only
/// with the size. GL objects live as long as the context, which deletes
/// them when it is destroyed.
fn ensure_target<'t>(
    gl: &Gl<'_>,
    target: &'t mut Option<Offscreen>,
    width: u32,
    height: u32,
) -> Result<&'t mut Offscreen, GlesError> {
    let t = match target {
        Some(t) => t,
        None => {
            let texture = gl.texture()?;
            let framebuffer = gl.framebuffer(texture)?;
            target.insert(Offscreen {
                framebuffer,
                texture,
                width: 0,
                height: 0,
                pixels: Vec::new(),
            })
        }
    };
    if (t.width, t.height) != (width, height) {
        gl.allocate(t.texture, Storage::Target, width, height);
        gl.check_framebuffer(t.framebuffer)?;
        gl.check("framebuffer setup")?;
        t.pixels.clear();
        t.pixels.resize(width as usize * height as usize * 4, 0);
        (t.width, t.height) = (width, height);
    }
    Ok(t)
}

/// Writes the RGBA rows from GL, bottom row first, into `out` as XRGB8888
/// rows from the top.
fn copy_out(pixels: &[u8], out: &mut OutputBuffer<'_>) {
    let row_bytes = out.width as usize * 4;
    for (y, gl_row) in pixels.chunks_exact(row_bytes).rev().enumerate() {
        let start = y * out.pitch;
        let Some(row) = out.data.get_mut(start..start + row_bytes) else {
            continue;
        };
        for (px, rgba) in row.chunks_exact_mut(4).zip(gl_row.chunks_exact(4)) {
            px.copy_from_slice(&[rgba[2], rgba[1], rgba[0], 0xFF]);
        }
    }
}

/// The uniform locations of the program.
struct Uniforms {
    output: Option<Uniform>,
    visible: Option<Uniform>,
    dest: Option<Uniform>,
    crop: Option<Uniform>,
    frame: Option<Uniform>,
    axis: Option<Uniform>,
    bounds: Option<Uniform>,
    turn: Option<Uniform>,
    swap: Option<Uniform>,
    scan: Option<Uniform>,
    lines: Option<Uniform>,
    texture: Option<Uniform>,
}

impl Uniforms {
    fn of(gl: &Gl<'_>, program: Program) -> Self {
        Self {
            output: gl.uniform(program, "u_output"),
            visible: gl.uniform(program, "u_visible"),
            dest: gl.uniform(program, "u_dest"),
            crop: gl.uniform(program, "u_crop"),
            frame: gl.uniform(program, "u_frame"),
            axis: gl.uniform(program, "u_axis"),
            bounds: gl.uniform(program, "u_bounds"),
            turn: gl.uniform(program, "u_turn"),
            swap: gl.uniform(program, "u_swap"),
            scan: gl.uniform(program, "u_scan"),
            lines: gl.uniform(program, "u_lines"),
            texture: gl.uniform(program, "u_texture"),
        }
    }

    /// Sets every uniform of `quad` on an output of `width` by `height`,
    /// from a texture whose storage is `storage` texels.
    fn set(&self, gl: &Gl<'_>, quad: &Quad, (width, height): (u32, u32), storage: (u32, u32)) {
        gl.set_vec4(
            self.output.as_ref(),
            [width as f32, height as f32, 0.0, 0.0],
        );
        gl.set_vec4(self.visible.as_ref(), quad.visible);
        gl.set_vec4(self.dest.as_ref(), quad.dest);
        gl.set_vec4(self.crop.as_ref(), quad.crop);
        let [frame_width, frame_height, ..] = quad.frame;
        let inverse = |side: u32| 1.0 / side.max(1) as f32;
        gl.set_vec4(
            self.frame.as_ref(),
            [
                frame_width,
                frame_height,
                inverse(storage.0),
                inverse(storage.1),
            ],
        );
        gl.set_vec4(self.axis.as_ref(), quad.axis);
        gl.set_vec4(self.bounds.as_ref(), quad.bounds);
        gl.set_vec4(self.turn.as_ref(), quad.turn);
        gl.set_vec4(self.swap.as_ref(), quad.swap);
        gl.set_vec4(self.scan.as_ref(), quad.scan);
        gl.set_vec4(self.lines.as_ref(), quad.lines);
        gl.set_int(self.texture.as_ref(), 0);
    }
}

/// The timestamps of one draw into the window: the start is written when
/// it is made, and the end when it drops, so a draw that stops on an error
/// still ends its slot. A slot with a start and no end would make a later
/// read of it a GL error.
struct ComposeStamp<'a> {
    queries: &'a StampQueries,
    slot: usize,
}

impl<'a> ComposeStamp<'a> {
    /// Writes the start timestamp of `slot`. The renderer's context is
    /// current.
    fn start(queries: &'a StampQueries, slot: usize) -> Self {
        queries.mark(slot, Mark::Start);
        Self { queries, slot }
    }
}

impl Drop for ComposeStamp<'_> {
    fn drop(&mut self) {
        self.queries.mark(self.slot, Mark::End);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(target_os = "linux"))]
    #[test]
    fn headless_without_libegl_is_a_load_error() {
        let err = GlesRenderer::headless().unwrap_err();
        assert!(matches!(err, GlesError::LoadEgl { .. }), "{err}");
    }

    #[test]
    fn the_source_storage_only_grows() {
        assert_eq!(grown((0, 0), (256, 224)), (256, 224));
        assert_eq!(grown((256, 224), (512, 224)), (512, 224));
        assert_eq!(grown((512, 224), (256, 448)), (512, 448));
        assert_eq!(grown((512, 448), (256, 224)), (512, 448));
    }

    #[test]
    fn copy_out_flips_rows_and_swaps_channels() {
        // Two rows of one pixel, bottom row first as GL gives them.
        let pixels = [1, 2, 3, 0, 4, 5, 6, 0];
        let mut data = [0xAA_u8; 12];
        let mut out = OutputBuffer {
            data: &mut data,
            width: 1,
            height: 2,
            pitch: 8,
        };
        copy_out(&pixels, &mut out);
        assert_eq!(data[..4], [6, 5, 4, 0xFF]);
        assert_eq!(data[4..8], [0xAA; 4], "row padding is not written");
        assert_eq!(data[8..], [3, 2, 1, 0xFF]);
    }
}
