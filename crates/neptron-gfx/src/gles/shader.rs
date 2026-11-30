//! The programs of the renderer, in GLSL ES 1.00: one source, built once
//! for each pair of axes that blend. They draw the game quad and the UI
//! quad. The fragment shader repeats the integer rules of the reference
//! renderer in 32-bit floats: every value is an integer below `2^24`, so
//! it is exact, and every division is corrected to the exact quotient.
//!
//! The shader blends the taps itself, from `NEAREST` texture reads: the
//! `LINEAR` filter of the `vc4` texture unit computes its weights in fixed
//! point, outside the tolerance of 1 of the reference.

/// One build of the fragment program. Which axes blend, and whether the
/// lines blend with the flicker filter, are constants of the source, not
/// uniforms: the `vc4` compiler of the Raspberry Pi turns a branch on a
/// uniform into a select, so with a uniform every pixel would read every
/// tap. An axis blends only with sharp bilinear at a scale that is not a
/// whole number; at a whole scale its weight is always 0, so such an axis
/// reads one tap, and sharp bilinear at a whole scale on both axes is the
/// nearest program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Variant {
    /// The columns blend: two taps across.
    pub(super) blend_x: bool,
    /// The lines blend: two taps down.
    pub(super) blend_y: bool,
    /// The flicker filter blends each line of `dest` with its neighbours:
    /// three lines of taps (`VerticalBlend::Flicker`).
    pub(super) vblend: bool,
}

/// The number of programs: one per pair of axes that blend, with and
/// without the flicker filter.
pub(super) const VARIANTS: usize = 8;

impl Variant {
    /// Every variant, in [`index`](Self::index) order.
    pub(super) const ALL: [Variant; VARIANTS] = [
        Self::new(false, false, false),
        Self::new(true, false, false),
        Self::new(false, true, false),
        Self::new(true, true, false),
        Self::new(false, false, true),
        Self::new(true, false, true),
        Self::new(false, true, true),
        Self::new(true, true, true),
    ];

    const fn new(blend_x: bool, blend_y: bool, vblend: bool) -> Self {
        Self {
            blend_x,
            blend_y,
            vblend,
        }
    }

    /// The place of this variant in [`ALL`](Self::ALL).
    pub(super) fn index(self) -> usize {
        usize::from(self.blend_x) + 2 * usize::from(self.blend_y) + 4 * usize::from(self.vblend)
    }

    /// The name of the program, for an error.
    pub(super) fn name(self) -> &'static str {
        match (self.blend_x, self.blend_y, self.vblend) {
            (false, false, false) => "nearest",
            (true, false, false) => "sharp bilinear across columns",
            (false, true, false) => "sharp bilinear across lines",
            (true, true, false) => "sharp bilinear across columns and lines",
            (false, false, true) => "nearest with the flicker filter",
            (true, false, true) => "sharp bilinear across columns with the flicker filter",
            (false, true, true) => "sharp bilinear across lines with the flicker filter",
            (true, true, true) => "sharp bilinear across columns and lines with the flicker filter",
        }
    }

    /// The fragment shader source of this variant.
    pub(super) fn fragment(self) -> String {
        format!(
            "#version 100\n#define BLEND_X {}\n#define BLEND_Y {}\n#define VBLEND {}\n{FRAGMENT_BODY}",
            u8::from(self.blend_x),
            u8::from(self.blend_y),
            u8::from(self.vblend)
        )
    }
}

/// Maps the unit square to the visible rectangle, given in output pixels
/// from the top left, and gives the fragment shader the destination index
/// of each corner.
pub(super) const VERTEX: &str = r"#version 100
attribute vec2 a_corner;
uniform vec4 u_visible;
uniform vec4 u_output;
uniform vec4 u_dest;
// The destination column and line, counted from the top left; at a pixel
// centre the index plus one half.
varying vec2 v_index;

void main() {
    vec2 p = (u_visible.xy + a_corner * u_visible.zw) / u_output.xy * 2.0 - 1.0;
    gl_Position = vec4(p.x, -p.y, 0.0, 1.0);
    v_index = u_dest.xy + a_corner * u_visible.zw;
}
";

/// The texture holds 8-bit channels, so one `NEAREST` read gives a source
/// pixel. `BLEND_X`, `BLEND_Y` and `VBLEND` come from
/// [`Variant::fragment`]. The quad covers only output pixels whose near
/// source pixel is inside the frame, so no pixel needs a test for it,
/// except with `VBLEND`: the quad then covers one more line above and
/// below, and a line outside `u_lines` reads as black.
const FRAGMENT_BODY: &str = r"#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
#error the renderer needs highp floats in the fragment shader
#endif

uniform sampler2D u_texture;
uniform vec4 u_dest;
uniform vec4 u_crop;
// The frame width and height in pixels, then the inverse width and height
// of the texture storage, which can be larger than the frame.
uniform vec4 u_frame;
// 1 / (2 * dest width) and 1 / (2 * dest height), then the prescale of
// each axis.
uniform vec4 u_axis;
// The first and the last pixel of the crop inside the frame: x, y, x, y,
// mirrored on a backward axis of the turn.
uniform vec4 u_bounds;
// The frame coordinate of a tap is offset + sign * coordinate: the offset
// and the sign of the columns, then of the lines.
uniform vec4 u_turn;
// x is 1 when the columns read the lines of the frame (R90 and R270).
uniform vec4 u_swap;
// Period, first dark line, kept percent and inverse period of the
// scanlines; period 0 for none.
uniform vec4 u_scan;
// The first and the end destination line whose sample is inside the
// frame, then 0 and 0.
uniform vec4 u_lines;
varying vec2 v_index;

// floor(a / b) and the remainder, exact for integers a < 2^24 and b > 0,
// with rb the float inverse of b. The float quotient can be one off, and
// the correction fixes that.
vec2 divmod(float a, float b, float rb) {
    float q = floor(a * rb);
    float r = a - q * b;
    if (r < 0.0) {
        q -= 1.0;
        r += b;
    } else if (r >= b) {
        q += 1.0;
        r -= b;
    }
    return vec2(q, r);
}

// The tap of destination index i on one axis: (near, far, weight). This is
// AxisMap::tap of the reference renderer. With blend false it is nearest.
vec3 tap(float i, float crop_start, float n, float m, float rm, float p,
         float first, float last, bool blend) {
    float den = 2.0 * m;
    vec2 qr = divmod((2.0 * i + 1.0) * n, den, rm);
    float near = crop_start + qr.x;
    if (!blend) {
        return vec3(near, near, 0.0);
    }
    // The reference weight is max(0, dist * p - (p - 1) * den), over 4m.
    // It equals den - (den - dist) * p, and that product is exact whenever
    // it is below den.
    float e = den - abs(2.0 * qr.y - den);
    float weight = max(0.0, den - e * p);
    float far = 2.0 * qr.y < den ? near - 1.0 : near + 1.0;
    // weight / (4m), with the float inverse of 2m: its error, below 2^-22
    // of the weight, moves a channel by less than 0.001, inside the
    // tolerance of 1. vc4 computes a division as that same reciprocal.
    return vec3(near, clamp(far, first, last), weight * rm * 0.5);
}

// The 8-bit channels of the source pixel at column c and line l of the
// turned picture, as frame coordinates. Every term is an integer below
// 2^16 times 0 or 1, so the swap is exact.
vec3 pixel(float c, float l) {
    vec2 f = mix(vec2(c, l), vec2(l, c), u_swap.x);
    vec2 uv = vec2((f.x + 0.5) * u_frame.z, (f.y + 0.5) * u_frame.w);
    // A channel is n / 255, and no n is within float error of a half.
    return floor(texture2D(u_texture, uv).rgb * 255.0 + 0.5);
}

// round(v * keep / 100) with a half rounded up, exact for an integer
// channel v: v * keep + 50 is an integer below 2^15.
float darken(float v, float keep) {
    return divmod(v * keep + 50.0, 100.0, 0.01).x;
}

// The 8-bit channels of line j of the destination at the column tap tx
// (already in frame coordinates), each an integer rounded once as the
// reference rounds it, with no scanlines: the scaled picture of the
// flicker filter. A line whose sample is outside the frame is black.
vec3 scaled(vec3 tx, float j) {
    vec3 ty = tap(j, u_crop.y, u_crop.w, u_dest.w, u_axis.y, u_axis.w,
                  u_bounds.y, u_bounds.w, BLEND_Y == 1);
    ty.xy = u_turn.z + u_turn.w * ty.xy;
    vec3 c = pixel(tx.x, ty.x);
#if BLEND_X == 1 || BLEND_Y == 1
    if (tx.z > 0.0 || ty.z > 0.0) {
#if BLEND_X == 1
        c = mix(c, pixel(tx.y, ty.x), tx.z);
#endif
#if BLEND_Y == 1
#if BLEND_X == 1
        vec3 below = mix(pixel(tx.x, ty.y), pixel(tx.y, ty.y), tx.z);
#else
        vec3 below = pixel(tx.x, ty.y);
#endif
        c = mix(c, below, ty.z);
#endif
        c = floor(c + 0.5);
    }
#endif
    return (j >= u_lines.x && j < u_lines.y) ? c : vec3(0.0);
}

void main() {
    // The index comes from a varying, not from gl_FragCoord: vc4 gives
    // gl_FragCoord at the pixel corner, and Mesa turns its y upside down
    // for a window surface and not for a framebuffer object. The varying
    // is half a pixel from any edge, so floor is exact.
    float i = floor(v_index.x);
    float j = floor(v_index.y);
    vec3 tx = tap(i, u_crop.x, u_crop.z, u_dest.z, u_axis.x, u_axis.z,
                  u_bounds.x, u_bounds.z, BLEND_X == 1);
    // A backward axis of the turn reads the mirrored frame: an integer
    // offset less the coordinate, exact.
    tx.xy = u_turn.x + u_turn.y * tx.xy;
    // j is the destination line, so the pattern follows the source lines
    // of the turned picture and not the output line parity.
    bool dark = u_scan.x > 0.5 && divmod(j, u_scan.x, u_scan.w).y >= u_scan.y;
#if VBLEND == 1
    // The edge lines of dest repeat outside it. Every term is an integer
    // below 1024 and the quarter is a power of two, so floor is exact.
    float up = max(j - 1.0, 0.0);
    float down = min(j + 1.0, u_dest.w - 1.0);
    vec3 f = floor((scaled(tx, up) + 2.0 * scaled(tx, j) + scaled(tx, down) + 2.0) * 0.25);
    if (dark) {
        f = vec3(darken(f.r, u_scan.z), darken(f.g, u_scan.z), darken(f.b, u_scan.z));
    }
    gl_FragColor = vec4(f / 255.0, 1.0);
#else
    vec3 ty = tap(j, u_crop.y, u_crop.w, u_dest.w, u_axis.y, u_axis.w,
                  u_bounds.y, u_bounds.w, BLEND_Y == 1);
    ty.xy = u_turn.z + u_turn.w * ty.xy;
    vec3 c = pixel(tx.x, ty.x);
#if BLEND_X == 1 || BLEND_Y == 1
    if (tx.z > 0.0 || ty.z > 0.0) {
#if BLEND_X == 1
        c = mix(c, pixel(tx.y, ty.x), tx.z);
#endif
#if BLEND_Y == 1
#if BLEND_X == 1
        vec3 below = mix(pixel(tx.x, ty.y), pixel(tx.y, ty.y), tx.z);
#else
        vec3 below = pixel(tx.x, ty.y);
#endif
        c = mix(c, below, ty.z);
#endif
        // The reference scales the exact blend before its one rounding.
        if (dark) {
            c = c * (u_scan.z / 100.0);
        }
        // Round half up as the reference does, so the output is an exact
        // n / 255 and the conversion to 8 bits in GL does not round again.
        gl_FragColor = vec4(floor(c + 0.5) / 255.0, 1.0);
        return;
    }
#endif
    if (dark) {
        c = vec3(darken(c.r, u_scan.z), darken(c.g, u_scan.z), darken(c.b, u_scan.z));
    }
    gl_FragColor = vec4(c / 255.0, 1.0);
#endif
}
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flicker_variants_follow_the_plain_ones() {
        for variant in &Variant::ALL[..4] {
            let blended = Variant {
                vblend: true,
                ..*variant
            };
            assert_eq!(blended.index(), variant.index() + 4, "{variant:?}");
        }
    }

    #[test]
    fn every_variant_has_its_own_index_and_name() {
        for (i, variant) in Variant::ALL.iter().enumerate() {
            assert_eq!(variant.index(), i, "{variant:?}");
            let same_name = Variant::ALL.iter().filter(|v| v.name() == variant.name());
            assert_eq!(same_name.count(), 1, "{variant:?}");
        }
    }

    /// Which axes blend is a constant of each program, and the texture
    /// holds 8-bit channels: no source reads either from a uniform, so no
    /// driver has a branch on them.
    #[test]
    fn a_variant_fixes_its_axes_in_its_source() {
        for variant in Variant::ALL {
            let source = variant.fragment();
            assert!(source.starts_with("#version 100\n"), "{variant:?}");
            let x = format!("#define BLEND_X {}\n", u8::from(variant.blend_x));
            let y = format!("#define BLEND_Y {}\n", u8::from(variant.blend_y));
            let v = format!("#define VBLEND {}\n", u8::from(variant.vblend));
            assert!(source.contains(&x) && source.contains(&y), "{variant:?}");
            assert!(source.contains(&v), "{variant:?}");
            assert!(!source.contains("u_mode"), "{variant:?}");
            assert!(!source.contains("FORMAT"), "{variant:?}");
        }
    }
}
