//! The layout of the scanout buffers: the modifiers that the GBM surface
//! may take, and how the framebuffer of a buffer goes to the kernel.
//!
//! i915 renders into an X-tiled buffer much faster than into a linear one:
//! on an HD 530 the clear of a 2560x1440 linear buffer takes 4.3 ms of GPU
//! time, and 1.1 ms X-tiled. i915 scans out an X-tiled buffer in every
//! mode, interlaced modes included; it refuses only Y-tiled buffers there.
//! The frame buffer compression (FBC) of gen9 needs a tiled buffer, so it
//! can turn on with X-tiled buffers. Every other driver keeps the linear
//! layout, the one layout that each driver scans out in every mode.

/// `DRM_FORMAT_MOD_LINEAR`.
pub const MOD_LINEAR: u64 = 0;
/// `I915_FORMAT_MOD_X_TILED`: `fourcc_mod_code(INTEL, 1)`.
pub const MOD_I915_X_TILED: u64 = 0x0100_0000_0000_0001;
/// `DRM_FORMAT_MOD_INVALID`: an implicit layout. A surface made with the
/// linear usage flag reports it, and its layout is linear.
pub const MOD_INVALID: u64 = 0x00ff_ffff_ffff_ffff;

/// The driver name of the Intel display driver that takes
/// [`MOD_I915_X_TILED`].
const I915: &str = "i915";

/// The scanout layout that the caller allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanoutLayout {
    /// The list of [`scanout_modifiers`], and linear buffers when the
    /// X-tiled ones fail at a first step ([`linear_fallback`]).
    Auto,
    /// Linear buffers only.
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

/// The first steps of the scanout buffers, at which a failure of X-tiled
/// buffers makes linear ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanoutStep {
    /// The GBM surface or the renderer on it, at open.
    Buffers,
    /// The first framebuffer, which open adds.
    FirstFramebuffer,
    /// The test-only commit of the first mode.
    FirstTestCommit,
}

/// The list that only a linear surface asks for.
pub const LINEAR_ONLY: &[u64] = &[MOD_LINEAR];

/// How the framebuffer of a scanout buffer goes to the kernel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FramebufferLayout {
    /// A linear buffer: `ADDFB` with no modifier, the implicit linear
    /// layout.
    Linear,
    /// `ADDFB2` with `DRM_MODE_FB_MODIFIERS` and this modifier.
    Modifier(u64),
}

/// The modifiers of the GBM surface of `driver`. GBM picks the one it
/// ranks best among those the driver can render into and scan out; Mesa
/// does not keep the order of the list. So the list holds only layouts
/// that NEPTRON accepts in every mode. `addfb2_modifiers` is the driver capability `DRM_CAP_ADDFB2_MODIFIERS`:
/// without it no framebuffer can name a modifier, so the list is linear
/// only.
/// `layout` [`ScanoutLayout::Linear`] gives the linear list on every
/// driver.
pub fn scanout_modifiers(
    driver: &str,
    addfb2_modifiers: bool,
    layout: ScanoutLayout,
) -> &'static [u64] {
    if layout == ScanoutLayout::Auto && driver == I915 && addfb2_modifiers {
        &[MOD_I915_X_TILED, MOD_LINEAR]
    } else {
        LINEAR_ONLY
    }
}

/// True when the failed buffers may be linear ones next: the caller
/// allows it ([`ScanoutLayout::Auto`]), and the failed buffers are
/// X-tiled, or were to be X-tiled when no framebuffer exists yet. A linear
/// surface never falls back.
pub fn linear_fallback(layout: ScanoutLayout, asked: &[u64], modifier: Option<u64>) -> bool {
    if layout != ScanoutLayout::Auto {
        return false;
    }
    match modifier {
        Some(m) => m == MOD_I915_X_TILED,
        None => asked.contains(&MOD_I915_X_TILED),
    }
}

/// True when a failure at a first step ([`ScanoutStep`]) makes the
/// buffers again, linear. `tried`: a fall back ran already, so a failure
/// now is final and the buffers are made at most twice. `first_mode_done`:
/// a mode is on the wire, and its buffers stay. `has_core`: a core context
/// lives in the renderer, and a new renderer would lose it. The rest is
/// [`linear_fallback`].
pub fn fallback_allowed(
    tried: bool,
    first_mode_done: bool,
    has_core: bool,
    layout: ScanoutLayout,
    asked: &[u64],
    modifier: Option<u64>,
) -> bool {
    !tried && !first_mode_done && !has_core && linear_fallback(layout, asked, modifier)
}

/// The log line of a fall back to linear buffers at `step`, with the
/// error that made it.
pub fn fallback_line(step: ScanoutStep, error: &str) -> String {
    let what = match step {
        ScanoutStep::Buffers => "making the X-tiled scanout buffers failed",
        ScanoutStep::FirstFramebuffer => "the first framebuffer of the X-tiled buffers failed",
        ScanoutStep::FirstTestCommit => {
            "the test-only commit of the first mode failed with X-tiled buffers"
        }
    };
    format!("{what} ({error}); the buffers are linear for the session")
}

/// How the framebuffer of a buffer with `modifier` goes to the kernel, for
/// a surface made with the list `offered` (empty for a surface made with
/// the linear usage flag). `None` for a layout that the surface did not
/// ask for: the backend refuses that buffer.
pub fn framebuffer_layout(modifier: u64, offered: &[u64]) -> Option<FramebufferLayout> {
    match modifier {
        MOD_LINEAR => Some(FramebufferLayout::Linear),
        MOD_INVALID if offered.is_empty() => Some(FramebufferLayout::Linear),
        MOD_I915_X_TILED if offered.contains(&MOD_I915_X_TILED) => {
            Some(FramebufferLayout::Modifier(MOD_I915_X_TILED))
        }
        _ => None,
    }
}

/// The name of a scanout modifier for a log line or a report.
pub fn modifier_name(modifier: u64) -> &'static str {
    match modifier {
        MOD_LINEAR => "linear",
        MOD_I915_X_TILED => "X-tiled",
        MOD_INVALID => "linear by the usage flag",
        _ => "not accepted",
    }
}

/// The log line of the scanout buffers: the modifier of the first
/// framebuffer and the list that the surface asked for.
pub fn scanout_line(asked: &[u64], modifier: Option<u64>) -> String {
    let asked: Vec<&str> = asked.iter().map(|&m| modifier_name(m)).collect();
    let asked = asked.join(", ");
    match modifier {
        Some(m) => format!(
            "scanout buffers {} ({m:#x}), asked for [{asked}]",
            modifier_name(m)
        ),
        None => format!("scanout buffers with no framebuffer yet, asked for [{asked}]"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_names_the_layout_and_the_list() {
        assert_eq!(
            scanout_line(
                scanout_modifiers("i915", true, ScanoutLayout::Auto),
                Some(MOD_I915_X_TILED)
            ),
            "scanout buffers X-tiled (0x100000000000001), asked for [X-tiled, linear]"
        );
        assert_eq!(
            scanout_line(&[MOD_LINEAR], Some(MOD_INVALID)),
            "scanout buffers linear by the usage flag (0xffffffffffffff), asked for [linear]"
        );
        assert_eq!(
            scanout_line(&[MOD_LINEAR], None),
            "scanout buffers with no framebuffer yet, asked for [linear]"
        );
    }

    #[test]
    fn a_layout_has_a_name_on_the_command_line() {
        assert_eq!(ScanoutLayout::named("auto"), Some(ScanoutLayout::Auto));
        assert_eq!(ScanoutLayout::named("linear"), Some(ScanoutLayout::Linear));
        for name in ["", "Linear", "x-tiled", "tiled"] {
            assert_eq!(ScanoutLayout::named(name), None, "{name}");
        }
    }

    #[test]
    fn each_modifier_has_its_name() {
        assert_eq!(modifier_name(MOD_LINEAR), "linear");
        assert_eq!(modifier_name(MOD_I915_X_TILED), "X-tiled");
        assert_eq!(modifier_name(MOD_INVALID), "linear by the usage flag");
        assert_eq!(modifier_name(0x0100_0000_0000_0002), "not accepted");
    }

    #[test]
    fn i915_with_modifier_framebuffers_offers_x_tiled_and_linear() {
        assert_eq!(
            scanout_modifiers("i915", true, ScanoutLayout::Auto),
            [MOD_I915_X_TILED, MOD_LINEAR]
        );
    }

    #[test]
    fn every_other_case_asks_for_linear_only() {
        assert_eq!(
            scanout_modifiers("i915", false, ScanoutLayout::Auto),
            [MOD_LINEAR]
        );
        for driver in ["vc4", "v3d", "vkms", "amdgpu", "xe", "nouveau", ""] {
            assert_eq!(
                scanout_modifiers(driver, true, ScanoutLayout::Auto),
                [MOD_LINEAR],
                "{driver}"
            );
        }
    }

    #[test]
    fn a_linear_layout_asks_for_linear_on_i915_too() {
        assert_eq!(
            scanout_modifiers("i915", true, ScanoutLayout::Linear),
            [MOD_LINEAR]
        );
    }

    #[test]
    fn x_tiled_buffers_that_fail_at_a_first_step_fall_back_to_linear() {
        let i915 = scanout_modifiers("i915", true, ScanoutLayout::Auto);
        assert!(
            linear_fallback(ScanoutLayout::Auto, i915, None),
            "the buffers"
        );
        assert!(linear_fallback(
            ScanoutLayout::Auto,
            i915,
            Some(MOD_I915_X_TILED)
        ));
    }

    #[test]
    fn linear_buffers_and_a_linear_layout_never_fall_back() {
        let i915 = scanout_modifiers("i915", true, ScanoutLayout::Auto);
        assert!(
            !linear_fallback(ScanoutLayout::Auto, i915, Some(MOD_LINEAR)),
            "GBM picked linear from the list"
        );
        assert!(!linear_fallback(ScanoutLayout::Auto, LINEAR_ONLY, None));
        assert!(!linear_fallback(
            ScanoutLayout::Auto,
            LINEAR_ONLY,
            Some(MOD_LINEAR)
        ));
        assert!(!linear_fallback(
            ScanoutLayout::Auto,
            &[],
            Some(MOD_INVALID)
        ));
        assert!(!linear_fallback(ScanoutLayout::Linear, i915, None));
        assert!(!linear_fallback(
            ScanoutLayout::Linear,
            i915,
            Some(MOD_I915_X_TILED)
        ));
    }

    #[test]
    fn the_fallback_line_says_what_failed_and_the_error() {
        assert_eq!(
            fallback_line(
                ScanoutStep::FirstTestCommit,
                "Invalid argument (os error 22)"
            ),
            "the test-only commit of the first mode failed with X-tiled buffers \
             (Invalid argument (os error 22)); the buffers are linear for the session"
        );
        assert_eq!(
            fallback_line(ScanoutStep::Buffers, "e"),
            "making the X-tiled scanout buffers failed (e); the buffers are linear for the session"
        );
        assert_eq!(
            fallback_line(ScanoutStep::FirstFramebuffer, "e"),
            "the first framebuffer of the X-tiled buffers failed (e); \
             the buffers are linear for the session"
        );
    }

    #[test]
    fn an_implicit_modifier_on_the_i915_list_never_falls_back() {
        let i915 = scanout_modifiers("i915", true, ScanoutLayout::Auto);
        assert!(!linear_fallback(
            ScanoutLayout::Auto,
            i915,
            Some(MOD_INVALID)
        ));
    }

    /// X-tiled buffers on i915 that failed before any framebuffer: the one
    /// case that falls back when no guard holds.
    fn allowed(tried: bool, first_mode_done: bool, has_core: bool) -> bool {
        let i915 = scanout_modifiers("i915", true, ScanoutLayout::Auto);
        fallback_allowed(
            tried,
            first_mode_done,
            has_core,
            ScanoutLayout::Auto,
            i915,
            Some(MOD_I915_X_TILED),
        )
    }

    #[test]
    fn a_first_failure_of_x_tiled_buffers_falls_back() {
        assert!(allowed(false, false, false));
    }

    #[test]
    fn a_fall_back_that_ran_already_is_final() {
        assert!(!allowed(true, false, false));
    }

    #[test]
    fn a_committed_mode_keeps_its_buffers() {
        assert!(!allowed(false, true, false));
    }

    #[test]
    fn a_core_context_keeps_its_renderer() {
        assert!(!allowed(false, false, true));
    }

    #[test]
    fn the_guards_keep_the_rule_of_the_layout() {
        let i915 = scanout_modifiers("i915", true, ScanoutLayout::Auto);
        assert!(!fallback_allowed(
            false,
            false,
            false,
            ScanoutLayout::Linear,
            i915,
            Some(MOD_I915_X_TILED)
        ));
        assert!(!fallback_allowed(
            false,
            false,
            false,
            ScanoutLayout::Auto,
            i915,
            Some(MOD_LINEAR)
        ));
    }

    #[test]
    fn a_linear_buffer_goes_with_no_modifier() {
        let i915 = scanout_modifiers("i915", true, ScanoutLayout::Auto);
        assert_eq!(
            framebuffer_layout(MOD_LINEAR, i915),
            Some(FramebufferLayout::Linear)
        );
        assert_eq!(
            framebuffer_layout(MOD_LINEAR, &[MOD_LINEAR]),
            Some(FramebufferLayout::Linear)
        );
    }

    #[test]
    fn an_implicit_layout_is_linear_only_from_the_usage_flag() {
        assert_eq!(
            framebuffer_layout(MOD_INVALID, &[]),
            Some(FramebufferLayout::Linear)
        );
        assert_eq!(framebuffer_layout(MOD_INVALID, &[MOD_LINEAR]), None);
    }

    #[test]
    fn an_x_tiled_buffer_goes_with_its_modifier_only_when_asked_for() {
        let i915 = scanout_modifiers("i915", true, ScanoutLayout::Auto);
        assert_eq!(
            framebuffer_layout(MOD_I915_X_TILED, i915),
            Some(FramebufferLayout::Modifier(MOD_I915_X_TILED))
        );
        assert_eq!(framebuffer_layout(MOD_I915_X_TILED, &[MOD_LINEAR]), None);
        assert_eq!(framebuffer_layout(MOD_I915_X_TILED, &[]), None);
    }

    #[test]
    fn a_y_tiled_or_compressed_buffer_is_refused() {
        let i915 = scanout_modifiers("i915", true, ScanoutLayout::Auto);
        // I915_FORMAT_MOD_Y_TILED and I915_FORMAT_MOD_Y_TILED_CCS: i915
        // refuses them in an interlaced mode.
        for modifier in [0x0100_0000_0000_0002, 0x0100_0000_0000_0004] {
            assert_eq!(framebuffer_layout(modifier, i915), None);
        }
    }
}
