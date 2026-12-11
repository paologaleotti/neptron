use neptron_types::GpuImageId;

use super::CoreApi;
use crate::{Image, RectKind, RenderError};

/// Why [`GlesRenderer`](super::GlesRenderer) could not start or draw.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum GlesError {
    /// `libEGL.so.1` is missing or does not provide EGL 1.5.
    #[error("cannot load EGL 1.5 from libEGL.so.1: {reason}")]
    LoadEgl {
        /// The loader error.
        reason: String,
    },
    /// An EGL call failed.
    #[error("{call} failed with EGL error {code:#06x}: {message}")]
    Egl {
        /// The EGL call.
        call: &'static str,
        /// The EGL error code.
        code: i32,
        /// The text of the error.
        message: String,
    },
    /// The display has no config for OpenGL ES 2 of the surface kind the
    /// renderer needs: pbuffer with no surface, or a window of the GBM
    /// format.
    #[error("eglChooseConfig found no config for OpenGL ES 2")]
    NoConfig,
    /// A draw into a window surface on a renderer made with no surface.
    #[error("the renderer has no window surface")]
    NoWindow,
    /// A new window surface while the renderer still keeps the one it
    /// replaced.
    #[error("the renderer still keeps the window surface it replaced: keep or restore it first")]
    WindowPending,
    /// A new window surface on a GBM surface of another GBM device than
    /// the one of the EGL display.
    #[error("the new GBM surface is not on the GBM device of the EGL display")]
    WindowDevice,
    /// A new window surface after EGL refused to release a window surface
    /// of an earlier restore: that GBM surface is kept alive, and the
    /// renderer makes no more.
    #[error("the renderer makes no new window surface: EGL kept an earlier one current")]
    WindowLeaked,
    /// `GL_VERSION` is missing or does not name OpenGL ES 2 or later in a
    /// form the GL loader parses.
    #[error("the GL version string {text:?} is not OpenGL ES 2 or later")]
    GlVersion {
        /// The string, or what was wrong instead of it.
        text: String,
    },
    /// A highp float of the fragment shader has fewer mantissa bits than
    /// the exact integer maths of the shader needs.
    #[error(
        "highp floats of the fragment shader have {bits:?} bits of precision; the renderer needs {needed}"
    )]
    LowPrecision {
        /// The precision that `glGetShaderPrecisionFormat` gives, or `None`
        /// when the driver gives none.
        bits: Option<i32>,
        /// The precision the renderer needs.
        needed: i32,
    },
    /// GL lacks an extension that the renderer needs.
    #[error("GL has no {name}")]
    MissingExtension {
        /// The name of the extension.
        name: &'static str,
    },
    /// GL could not make an object.
    #[error("{call} failed: {message}")]
    GlObject {
        /// The GL call.
        call: &'static str,
        /// The text that the GL wrapper gave.
        message: String,
    },
    /// A shader did not compile.
    #[error("the {stage} shader of the {program} program does not compile:\n{log}")]
    Compile {
        /// The program: the filter and the axes that blend.
        program: &'static str,
        /// `vertex` or `fragment`.
        stage: &'static str,
        /// The info log of the shader.
        log: String,
    },
    /// The program did not link.
    #[error("the {program} shader program does not link:\n{log}")]
    Link {
        /// The program: the filter and the axes that blend.
        program: &'static str,
        /// The info log of the program.
        log: String,
    },
    /// The framebuffer object is not complete.
    #[error("the framebuffer is not complete: status {status:#06x}")]
    Framebuffer {
        /// The value of `glCheckFramebufferStatus`.
        status: u32,
    },
    /// GL raised an error.
    #[error("{call} raised GL error {code:#06x}")]
    Gl {
        /// The step that raised it.
        call: &'static str,
        /// The value of `glGetError`.
        code: u32,
    },
    /// The scene or the output buffer is not valid. The reference renderer
    /// refuses it too.
    #[error(transparent)]
    Scene(#[from] RenderError),
    /// An image needs a texture above the GL limit.
    #[error(
        "the {image} needs a texture of {width}x{height} texels, above the GL limit of {limit}"
    )]
    TextureTooLarge {
        /// The image.
        image: Image,
        /// Texture width: one texel per pixel.
        width: u64,
        /// Texture height, in rows.
        height: u32,
        /// `GL_MAX_TEXTURE_SIZE`.
        limit: u32,
    },
    /// The output is larger than GL can draw.
    #[error("the output of {width}x{height} pixels is above the GL limit of {limit} per side")]
    OutputTooLarge {
        /// Output width.
        width: u32,
        /// Output height.
        height: u32,
        /// The smaller of `GL_MAX_TEXTURE_SIZE` and `GL_MAX_VIEWPORT_DIMS`.
        limit: u32,
    },
    /// On one axis, the source side times the destination side is above
    /// [`MAX_AXIS_PRODUCT`](super::MAX_AXIS_PRODUCT), so the shader could
    /// not compute the sample positions exactly.
    #[error(
        "the {rect} maps {source_len} source pixels to {dest_len} pixels; their product is \
         above the limit of {limit}"
    )]
    ScaleTooLarge {
        /// The rectangle of the destination.
        rect: RectKind,
        /// The source side: the crop side, or the canvas side.
        source_len: u32,
        /// The destination side.
        dest_len: u32,
        /// [`MAX_AXIS_PRODUCT`](super::MAX_AXIS_PRODUCT).
        limit: u64,
    },
    /// EGL lacks an extension that the context of a core needs.
    #[error("EGL has no {name}")]
    MissingEglExtension {
        /// The name of the extension.
        name: &'static str,
    },
    /// The renderer cannot make the context that a core asks for.
    #[error("the renderer offers no {api:?} {major}.{minor} context")]
    CoreNotOffered {
        /// The API.
        api: CoreApi,
        /// The major version.
        major: u8,
        /// The minor version.
        minor: u8,
    },
    /// A call needs the context of a core, and none is made or begun.
    #[error("{operation} needs a core context, and none is ready")]
    NoCoreContext {
        /// The call.
        operation: &'static str,
    },
    /// A call that needs the renderer's context came between
    /// `core_begin` and `core_end`, while the core context is current.
    #[error("{operation} cannot run inside a core frame: call core_end first")]
    CoreFrameOpen {
        /// The call.
        operation: &'static str,
    },
    /// The GPU lost the context of the core, and the end of its frame
    /// failed too: a lost context fails its fence or its release.
    #[error("the GPU lost the core context, and {cause}")]
    CoreContextLost {
        /// The failure of the end of the frame.
        cause: Box<GlesError>,
    },
    /// A size of a core image is 0 or above the limit.
    #[error("{operation} cannot take {width}x{height}: the limit is {max_width}x{max_height}")]
    CoreSize {
        /// The call.
        operation: &'static str,
        /// The width given.
        width: u16,
        /// The height given.
        height: u16,
        /// The largest width.
        max_width: u16,
        /// The largest height.
        max_height: u16,
    },
    /// The output buffer of a read back is too short.
    #[error("the read back needs {min} bytes, and the buffer holds {len}")]
    CoreBufferTooSmall {
        /// Bytes in the buffer.
        len: usize,
        /// Bytes needed.
        min: usize,
    },
    /// A scene names a GPU image that the renderer did not make, or that
    /// is gone.
    #[error("the scene names the GPU image {image:?}, which the renderer does not hold")]
    UnknownImage {
        /// The image of the scene.
        image: GpuImageId,
    },
    /// The GPU picture of a scene is larger than its image.
    #[error(
        "the GPU picture of {width}x{height} is larger than its image of {max_width}x{max_height}"
    )]
    PictureTooLarge {
        /// The width of the picture.
        width: u16,
        /// The height of the picture.
        height: u16,
        /// The width of the image.
        max_width: u16,
        /// The height of the image.
        max_height: u16,
    },
    /// A buffer is smaller than a GL transfer needs. The renderer checks
    /// every image first, so this means a fault in the renderer.
    #[error(
        "a GL transfer of {rows} rows of {width} bytes with a pitch of {pitch} bytes \
         needs more than the {len} bytes of its buffer"
    )]
    UploadOutOfBounds {
        /// Bytes in the buffer.
        len: usize,
        /// Bytes per row.
        width: u32,
        /// Rows.
        rows: u32,
        /// Bytes from one row to the next.
        pitch: usize,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_compile_or_link_error_names_the_program() {
        let compile = GlesError::Compile {
            program: "sharp bilinear across columns",
            stage: "fragment",
            log: "0:1: error".to_owned(),
        };
        let text = compile.to_string();
        assert!(text.contains("fragment shader of the sharp bilinear across columns program"));
        assert!(text.ends_with("0:1: error"), "{text}");
        let link = GlesError::Link {
            program: "nearest",
            log: "no main".to_owned(),
        };
        assert!(link.to_string().starts_with("the nearest shader program"));
    }

    #[test]
    fn a_refused_window_says_what_to_do() {
        assert!(
            GlesError::WindowPending
                .to_string()
                .ends_with("keep or restore it first")
        );
        assert!(
            GlesError::WindowDevice
                .to_string()
                .contains("not on the GBM device")
        );
        assert!(
            GlesError::WindowLeaked
                .to_string()
                .contains("makes no new window surface")
        );
    }
}
