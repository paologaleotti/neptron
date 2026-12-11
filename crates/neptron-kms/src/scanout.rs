//! The layout of the scanout buffers: the modifiers that the plane offers,
//! the ones that the GBM surface may take, and how the framebuffer of a
//! buffer goes to the kernel.
//!
//! The rule names no driver. The primary plane lists its layouts in its
//! `IN_FORMATS` blob; a layout whose buffer has exactly one plane is
//! accepted, and GBM picks the best accepted layout that the GPU renders
//! into. A layout with an aux plane (Intel CCS, AMD DCC) is denied: those
//! are the layouts with known display faults, and one plane keeps the
//! commit path to one handle, one pitch and one offset. Only the test-only
//! commit of a mode proves a layout for that mode.

/// `DRM_FORMAT_MOD_LINEAR`.
pub const MOD_LINEAR: u64 = 0;
/// `DRM_FORMAT_MOD_INVALID`: an implicit layout. A surface made with the
/// linear usage flag reports it, and its layout is linear.
pub const MOD_INVALID: u64 = 0x00ff_ffff_ffff_ffff;
/// `DRM_FORMAT_XRGB8888`, the fourcc `XR24`: the format of the scanout
/// buffers.
pub const FORMAT_XRGB8888: u32 = 0x3432_5258;

/// The scanout layout that the caller allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanoutLayout {
    /// The layouts of the plane that [`accepted_modifiers`] accepts.
    Auto,
    /// Linear buffers. A mode that refuses them walks over the tiled
    /// layouts of `Auto` ([`setting_walk_step`]).
    Linear,
}

impl ScanoutLayout {
    /// The layout of a name on a command line: `auto` or `linear`.
    pub fn named(name: &str) -> Option<ScanoutLayout> {
        match name {
            "auto" => Some(ScanoutLayout::Auto),
            "linear" => Some(ScanoutLayout::Linear),
            _ => None,
        }
    }
}

/// The layout of a second open after an open with `layout` failed, or
/// `None` for no second open. A setting of linear buffers must not leave
/// a machine with no picture, so `Linear` opens once more with `Auto`.
/// `Auto` already walks to linear, so it gets no second open.
pub fn open_retry_layout(layout: ScanoutLayout) -> Option<ScanoutLayout> {
    match layout {
        ScanoutLayout::Linear => Some(ScanoutLayout::Auto),
        ScanoutLayout::Auto => None,
    }
}

/// The log line of a second open that [`open_retry_layout`] asked for,
/// with the error of the first open.
pub fn open_retry_line(error: &str) -> String {
    format!(
        "the open with linear scanout buffers failed ({error}); \
         the display opened again with the layouts of the plane"
    )
}

/// The steps of the scanout buffers at which a failure starts a walk
/// ([`walk_step`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanoutStep {
    /// The GBM surface or the renderer on it, at open.
    Buffers,
    /// The first framebuffer, which open adds.
    FirstFramebuffer,
    /// The test-only commit of a mode.
    TestCommit,
}

/// Why an `IN_FORMATS` blob cannot be read. Each case is a blob that the
/// kernel did not write: the backend then takes no offer from it.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum InFormatsError {
    /// The blob is shorter than its header.
    #[error("the IN_FORMATS blob has {len} bytes, fewer than its header of {header} bytes")]
    Short {
        /// The size of the blob, in bytes.
        len: usize,
        /// The size of the header, in bytes.
        header: usize,
    },
    /// The header names a layout of the blob that this code does not know.
    #[error("the IN_FORMATS blob has version {version}; only version {known} is known")]
    Version {
        /// The version of the blob.
        version: u32,
        /// The version this code reads.
        known: u32,
    },
    /// A list of the blob ends past the end of the blob.
    #[error("the {list} list of the IN_FORMATS blob ends past its {len} bytes")]
    PastEnd {
        /// `formats` or `modifiers`.
        list: &'static str,
        /// The size of the blob, in bytes.
        len: usize,
    },
    /// A modifier names a format index that the format list does not
    /// hold.
    #[error(
        "the modifier {modifier:#x} of the IN_FORMATS blob names format {index}, past the {count} formats"
    )]
    FormatPastList {
        /// The modifier.
        modifier: u64,
        /// The format index it names.
        index: u64,
        /// The number of formats.
        count: u32,
    },
}

/// The modifiers that an `IN_FORMATS` blob lists for `format`, in the
/// order of the blob, each once. Every offset and length is checked
/// against the size of the blob.
///
/// The blob is `struct drm_format_modifier_blob` of
/// `include/uapi/drm/drm_mode.h`, in the byte order of the machine: a
/// header of six `u32` (version, flags, the count and the offset of the
/// formats, the count and the offset of the modifiers), the formats as
/// `u32` fourccs, and the modifiers as entries of 24 bytes: a `u64` mask
/// of 64 formats from a `u32` start index, 4 bytes of padding, and the
/// `u64` modifier.
///
/// # Errors
///
/// [`InFormatsError`] for a blob that is too short, of an unknown
/// version, with a list past its end, or with a format index past the
/// format list.
pub fn offered_modifiers(blob: &[u8], format: u32) -> Result<Vec<u64>, InFormatsError> {
    if blob.len() < BLOB_HEADER_BYTES {
        return Err(InFormatsError::Short {
            len: blob.len(),
            header: BLOB_HEADER_BYTES,
        });
    }
    let header = |i: usize| read_u32(blob, i * 4).unwrap_or(0);
    let version = header(0);
    if version != FORMAT_BLOB_VERSION {
        return Err(InFormatsError::Version {
            version,
            known: FORMAT_BLOB_VERSION,
        });
    }
    let (count_formats, formats_offset) = (header(2), header(3));
    let (count_modifiers, modifiers_offset) = (header(4), header(5));
    let formats =
        list(blob, formats_offset, count_formats, FORMAT_BYTES).ok_or(InFormatsError::PastEnd {
            list: "formats",
            len: blob.len(),
        })?;
    let entries = list(
        blob,
        modifiers_offset,
        count_modifiers,
        MODIFIER_ENTRY_BYTES,
    )
    .ok_or(InFormatsError::PastEnd {
        list: "modifiers",
        len: blob.len(),
    })?;
    let index = formats
        .chunks_exact(FORMAT_BYTES)
        .position(|f| read_u32(f, 0) == Some(format))
        .map(|i| i as u64);
    let mut offered = Vec::new();
    for entry in entries.chunks_exact(MODIFIER_ENTRY_BYTES) {
        let mask = read_u64(entry, 0).unwrap_or(0);
        let start = u64::from(read_u32(entry, 8).unwrap_or(0));
        let modifier = read_u64(entry, 16).unwrap_or(0);
        for bit in 0..u64::BITS {
            if mask & (1 << bit) != 0 && start + u64::from(bit) >= u64::from(count_formats) {
                return Err(InFormatsError::FormatPastList {
                    modifier,
                    index: start + u64::from(bit),
                    count: count_formats,
                });
            }
        }
        let named = index.is_some_and(|i| {
            i.checked_sub(start)
                .is_some_and(|bit| bit < u64::from(u64::BITS) && mask & (1 << bit) != 0)
        });
        if named && !offered.contains(&modifier) {
            offered.push(modifier);
        }
    }
    Ok(offered)
}

/// The modifiers of `offer` that the GBM surface may take, in the order of
/// `offer`. `planes` gives the number of planes of a buffer of
/// XRGB8888 with a modifier, as GBM counts them (-1 when GBM does not
/// know).
///
/// With [`ScanoutLayout::Auto`], a modifier with exactly one plane is
/// accepted, and `DRM_FORMAT_MOD_LINEAR` always when the plane offers it.
/// `DRM_FORMAT_MOD_INVALID` is never accepted. With
/// [`ScanoutLayout::Linear`] only `DRM_FORMAT_MOD_LINEAR` is. An empty
/// offer (no blob, or a driver without `DRM_CAP_ADDFB2_MODIFIERS`) gives
/// an empty list: the surface then uses the linear usage flag.
pub fn accepted_modifiers(
    offer: &[u64],
    planes: impl Fn(u64) -> i32,
    layout: ScanoutLayout,
) -> Vec<u64> {
    let mut accepted = Vec::new();
    for &modifier in offer {
        let take = match (modifier, layout) {
            (MOD_LINEAR, _) => true,
            (MOD_INVALID, _) | (_, ScanoutLayout::Linear) => false,
            (_, ScanoutLayout::Auto) => planes(modifier) == ONE_PLANE,
        };
        if take && !accepted.contains(&modifier) {
            accepted.push(modifier);
        }
    }
    accepted
}

/// The linear list of `list`: `[DRM_FORMAT_MOD_LINEAR]` when `list` holds
/// it, else empty, which makes a surface with the linear usage flag.
pub fn linear_modifiers(list: &[u64]) -> Vec<u64> {
    if list.contains(&MOD_LINEAR) {
        vec![MOD_LINEAR]
    } else {
        Vec::new()
    }
}

/// True for the modifier of a linear buffer: `DRM_FORMAT_MOD_LINEAR`, or
/// `DRM_FORMAT_MOD_INVALID` of a surface made with the linear usage flag.
pub fn is_linear(modifier: u64) -> bool {
    modifier == MOD_LINEAR || modifier == MOD_INVALID
}

/// The surfaces that one walk makes at most: enough for two tiled layouts
/// and linear after them.
pub const WALK_SURFACES_MAX: u32 = 3;
/// The surfaces that a session adopts at most after the first one at
/// open, over all its walks. A refused step does not count. After that a
/// refusal goes to the caller with no walk.
pub const LAYOUT_SURFACES_MAX: u32 = 4;

/// A step of the walk ([`walk_step`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WalkStep {
    /// The adopted list without every modifier refused in this walk: GBM
    /// picks again.
    WithoutRefused,
    /// The linear list of the adopted one ([`linear_modifiers`]).
    Linear,
}

/// The next step of a walk and the modifier list of its surface, or
/// `None` when the walk ends.
///
/// `adopted` is the list of the buffers of the display when the walk
/// starts, `refused` the modifiers that earlier steps of this walk
/// refused, `failed` the modifier of the buffers that failed last (`None`
/// when the failure came before a buffer existed), `after` the last step
/// of this walk (`None` at its start), `walk_made` the surfaces that this
/// walk made, and `surfaces_made` the surfaces that the session adopted
/// after the first one at open.
///
/// Each step is `adopted` without `failed` and every modifier in
/// `refused`, so the walk tries other accepted layouts before linear. The
/// last surface of the walk is always the linear list, so a plane that
/// offers many tiled layouts still reaches linear. A failure with no
/// buffer goes straight to the linear list. The walk ends at
/// [`WALK_SURFACES_MAX`] or [`LAYOUT_SURFACES_MAX`], when the failed
/// buffers are linear, and after [`WalkStep::Linear`]. A list that equals
/// the linear list or removes nothing more is skipped: it would make the
/// same buffers again.
pub fn walk_step(
    adopted: &[u64],
    refused: &[u64],
    failed: Option<u64>,
    after: Option<WalkStep>,
    walk_made: u32,
    surfaces_made: u32,
) -> Option<(WalkStep, Vec<u64>)> {
    if walk_made >= WALK_SURFACES_MAX || surfaces_made >= LAYOUT_SURFACES_MAX {
        return None;
    }
    if failed.is_some_and(is_linear) || after == Some(WalkStep::Linear) {
        return None;
    }
    let linear = linear_modifiers(adopted);
    if let Some(m) = failed.filter(|_| walk_made + 1 < WALK_SURFACES_MAX) {
        let before: Vec<u64> = adopted
            .iter()
            .copied()
            .filter(|a| !refused.contains(a))
            .collect();
        let without: Vec<u64> = before.iter().copied().filter(|&a| a != m).collect();
        // `without` keeps the linear modifier of `adopted`, which no step
        // refuses (a refused linear buffer ends the walk above), so it is
        // empty only when it equals the empty linear list.
        if without != linear && without != before {
            return Some((WalkStep::WithoutRefused, without));
        }
    }
    if linear == adopted {
        return None;
    }
    Some((WalkStep::Linear, linear))
}

/// The next list of the walk that [`ScanoutLayout::Linear`] allows when
/// the test-only commit of a mode refuses its linear buffers, or `None`.
///
/// Linear buffers by the setting must not leave a mode with no picture,
/// so a walk that starts on refused linear buffers tries the tiled
/// layouts of `auto`, the list that [`ScanoutLayout::Auto`] accepts. Its
/// first step is every tiled layout of `auto`; each later step is the
/// [`walk_step`] without the refused ones. It makes no linear step, as the
/// linear buffers failed already. The arguments are those of
/// [`walk_step`], with `failed` the refused linear modifier at the start.
pub fn setting_walk_step(
    layout: ScanoutLayout,
    auto: &[u64],
    refused: &[u64],
    failed: Option<u64>,
    walk_made: u32,
    surfaces_made: u32,
) -> Option<Vec<u64>> {
    if layout != ScanoutLayout::Linear {
        return None;
    }
    let tiled: Vec<u64> = auto.iter().copied().filter(|&m| !is_linear(m)).collect();
    if tiled.is_empty() {
        return None;
    }
    if walk_made == 0 {
        let start = failed.is_some_and(is_linear) && surfaces_made < LAYOUT_SURFACES_MAX;
        return start.then_some(tiled);
    }
    match walk_step(
        &tiled,
        refused,
        failed,
        Some(WalkStep::WithoutRefused),
        walk_made,
        surfaces_made,
    ) {
        Some((WalkStep::WithoutRefused, list)) => Some(list),
        _ => None,
    }
}

/// The log line of a walk that [`setting_walk_step`] starts.
pub const LINEAR_REFUSED_LINE: &str = "the linear scanout buffers of the setting do not hold \
     for this mode; the walk tries the layouts of the plane";

/// The walk lines that a display keeps for its log: the last ones, so the
/// text does not grow in a long session.
pub const WALK_LINES_MAX: usize = 16;

/// Adds `line` to `lines`, and drops the oldest lines past
/// [`WALK_LINES_MAX`].
pub fn push_walk_line(lines: &mut Vec<String>, line: String) {
    lines.push(line);
    let extra = lines.len().saturating_sub(WALK_LINES_MAX);
    lines.drain(..extra);
}

/// The list of a walk that a check forces: the linear list of `adopted`
/// once more, so that a walk runs also on a driver that offers linear
/// only. `None` at [`LAYOUT_SURFACES_MAX`].
pub fn forced_step(adopted: &[u64], surfaces_made: u32) -> Option<Vec<u64>> {
    (surfaces_made < LAYOUT_SURFACES_MAX).then(|| linear_modifiers(adopted))
}

/// The log line of a walk step: what failed at `cause`, with the modifier
/// of the refused buffers when they exist, the error, and the list of the
/// next surface.
pub fn walk_line(cause: ScanoutStep, refused: Option<u64>, error: &str, next: &[u64]) -> String {
    let what = match cause {
        ScanoutStep::Buffers => "making the scanout buffers failed".to_owned(),
        ScanoutStep::FirstFramebuffer => {
            "the first framebuffer of the scanout buffers failed".to_owned()
        }
        ScanoutStep::TestCommit => "the test-only commit of the mode failed".to_owned(),
    };
    let buffers = match refused {
        Some(m) => format!(" with the scanout buffers {}", modifier_name(m)),
        None => String::new(),
    };
    format!(
        "{what}{buffers} ({error}); the next scanout buffers ask for [{}]",
        list_names(next)
    )
}

/// How the framebuffer of a scanout buffer goes to the kernel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FramebufferLayout {
    /// A linear buffer: `ADDFB` with no modifier, the implicit linear
    /// layout.
    Linear,
    /// `ADDFB2` with `DRM_MODE_FB_MODIFIERS`, this modifier and one plane.
    Modifier(u64),
}

/// How the framebuffer of a buffer with `modifier` goes to the kernel, for
/// a surface made with the list `adopted` (empty for a surface made with
/// the linear usage flag). `None` for a layout that the surface did not
/// ask for: the backend refuses that buffer.
pub fn framebuffer_layout(modifier: u64, adopted: &[u64]) -> Option<FramebufferLayout> {
    match modifier {
        MOD_LINEAR => Some(FramebufferLayout::Linear),
        MOD_INVALID if adopted.is_empty() => Some(FramebufferLayout::Linear),
        MOD_INVALID => None,
        _ if adopted.contains(&modifier) => Some(FramebufferLayout::Modifier(modifier)),
        _ => None,
    }
}

/// The name of a scanout modifier for a log line: `linear`, `linear by
/// the usage flag` for `DRM_FORMAT_MOD_INVALID`, else the vendor of
/// `include/uapi/drm/drm_fourcc.h` and the code, such as `intel:0x1`.
pub fn modifier_name(modifier: u64) -> String {
    match modifier {
        MOD_LINEAR => "linear".to_owned(),
        MOD_INVALID => "linear by the usage flag".to_owned(),
        _ => {
            let vendor = modifier >> VENDOR_SHIFT;
            let code = modifier & CODE_MASK;
            match usize::try_from(vendor).ok().and_then(|v| VENDORS.get(v)) {
                Some(name) => format!("{name}:{code:#x}"),
                None => format!("vendor {vendor:#x}:{code:#x}"),
            }
        }
    }
}

/// The log line of the scanout buffers: the modifier of the first
/// framebuffer and the list that the surface asked for.
pub fn scanout_line(asked: &[u64], modifier: Option<u64>) -> String {
    let asked = list_names(asked);
    match modifier {
        Some(m) => format!(
            "scanout buffers {} ({m:#x}), asked for [{asked}]",
            modifier_name(m)
        ),
        None => format!("scanout buffers with no framebuffer yet, asked for [{asked}]"),
    }
}

/// The size of the header of the `IN_FORMATS` blob, in bytes.
const BLOB_HEADER_BYTES: usize = 24;
/// `FORMAT_BLOB_CURRENT` of `drm_mode.h`: the one layout of the blob.
const FORMAT_BLOB_VERSION: u32 = 1;
/// The size of one format of the blob, in bytes.
const FORMAT_BYTES: usize = 4;
/// The size of one `struct drm_format_modifier` of the blob, in bytes.
const MODIFIER_ENTRY_BYTES: usize = 24;
/// The plane count of a buffer whose framebuffer has one handle, one pitch
/// and one offset.
const ONE_PLANE: i32 = 1;
/// The vendor of a modifier is its top 8 bits (`fourcc_mod_code`).
const VENDOR_SHIFT: u32 = 56;
/// The code of a modifier is its low 56 bits.
const CODE_MASK: u64 = (1 << VENDOR_SHIFT) - 1;
/// The vendors of `drm_fourcc.h` (`DRM_FORMAT_MOD_VENDOR_*`), by number.
const VENDORS: [&str; 13] = [
    "none",
    "intel",
    "amd",
    "nvidia",
    "samsung",
    "qcom",
    "vivante",
    "broadcom",
    "arm",
    "allwinner",
    "amlogic",
    "mtk",
    "apple",
];

/// The names of a modifier list for a log line; an empty list makes a
/// surface with the linear usage flag.
fn list_names(list: &[u64]) -> String {
    if list.is_empty() {
        return modifier_name(MOD_INVALID);
    }
    let names: Vec<String> = list.iter().map(|&m| modifier_name(m)).collect();
    names.join(", ")
}

/// The bytes of `count` items of `size` bytes from `offset`, when they are
/// all inside `blob`.
fn list(blob: &[u8], offset: u32, count: u32, size: usize) -> Option<&[u8]> {
    let start = usize::try_from(offset).ok()?;
    let len = usize::try_from(count).ok()?.checked_mul(size)?;
    blob.get(start..start.checked_add(len)?)
}

fn read_u32(bytes: &[u8], at: usize) -> Option<u32> {
    let raw: [u8; 4] = bytes.get(at..at.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_ne_bytes(raw))
}

fn read_u64(bytes: &[u8], at: usize) -> Option<u64> {
    let raw: [u8; 8] = bytes.get(at..at.checked_add(8)?)?.try_into().ok()?;
    Some(u64::from_ne_bytes(raw))
}

#[cfg(test)]
mod tests;
