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
pub fn scanout_modifiers(driver: &str, addfb2_modifiers: bool) -> &'static [u64] {
    if driver == I915 && addfb2_modifiers {
        &[MOD_I915_X_TILED, MOD_LINEAR]
    } else {
        &[MOD_LINEAR]
    }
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
            scanout_line(scanout_modifiers("i915", true), Some(MOD_I915_X_TILED)),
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
    fn each_modifier_has_its_name() {
        assert_eq!(modifier_name(MOD_LINEAR), "linear");
        assert_eq!(modifier_name(MOD_I915_X_TILED), "X-tiled");
        assert_eq!(modifier_name(MOD_INVALID), "linear by the usage flag");
        assert_eq!(modifier_name(0x0100_0000_0000_0002), "not accepted");
    }

    #[test]
    fn i915_with_modifier_framebuffers_offers_x_tiled_and_linear() {
        assert_eq!(
            scanout_modifiers("i915", true),
            [MOD_I915_X_TILED, MOD_LINEAR]
        );
    }

    #[test]
    fn every_other_case_asks_for_linear_only() {
        assert_eq!(scanout_modifiers("i915", false), [MOD_LINEAR]);
        for driver in ["vc4", "v3d", "vkms", "amdgpu", "xe", "nouveau", ""] {
            assert_eq!(scanout_modifiers(driver, true), [MOD_LINEAR], "{driver}");
        }
    }

    #[test]
    fn a_linear_buffer_goes_with_no_modifier() {
        let i915 = scanout_modifiers("i915", true);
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
        let i915 = scanout_modifiers("i915", true);
        assert_eq!(
            framebuffer_layout(MOD_I915_X_TILED, i915),
            Some(FramebufferLayout::Modifier(MOD_I915_X_TILED))
        );
        assert_eq!(framebuffer_layout(MOD_I915_X_TILED, &[MOD_LINEAR]), None);
        assert_eq!(framebuffer_layout(MOD_I915_X_TILED, &[]), None);
    }

    #[test]
    fn a_y_tiled_or_compressed_buffer_is_refused() {
        let i915 = scanout_modifiers("i915", true);
        // I915_FORMAT_MOD_Y_TILED and I915_FORMAT_MOD_Y_TILED_CCS: i915
        // refuses them in an interlaced mode.
        for modifier in [0x0100_0000_0000_0002, 0x0100_0000_0000_0004] {
            assert_eq!(framebuffer_layout(modifier, i915), None);
        }
    }
}
