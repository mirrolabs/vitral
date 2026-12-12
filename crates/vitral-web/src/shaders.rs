// SPDX-License-Identifier: AGPL-3.0-only
//! WebGL 1.0 shaders implementing single-pass AMD FidelityFX FSR 1.0 EASU
//! directional edge-adaptive upscaling + Contrast Adaptive Sharpening (CAS)
//! for DRS-scaled video textures.
//!
//! Lossless desktop updates, the GPU cursor, and 1:1 native-resolution video
//! bypass the upscaler completely (`sharpen == 0.0`, zero extra texture
//! fetches). When Dynamic Resolution Scaling encodes a video layer below its
//! display size, the fragment shader reconstructs diagonal edges and text
//! using a 12-tap anisotropic Lanczos2 filter clamped to the inner 2x2
//! neighborhood (anti-ringing), followed by zero-extra-fetch CAS sharpening.

use vitral_proto::Rect;

/// Default sharpening strength combined with EASU on upscaled video textures.
pub const CAS_STRENGTH: f32 = 0.65;

/// Two triangles over `place`: its bottom-left and top-right corners, in
/// the canvas's coordinates from -1 to 1.
pub const VERTEX: &str = "
attribute vec2 corner;
uniform vec4 place;
varying vec2 at;
void main() {
    vec2 t = (corner + 1.0) * 0.5;
    at = vec2(t.x, 1.0 - t.y);
    gl_Position = vec4(mix(place.xy, place.zw, t), 0.0, 1.0);
}";

/// Single-pass WebGL 1.0 fragment shader:
/// - `swapped`: converts XRGB8888 (little-endian BGRX) desktop textures.
/// - `sharpen > 0.0`: runs 12-tap FSR 1.0 EASU directional upscaling + CAS
///   on DRS-scaled video layers (`video_size` = coded dimensions,
///   `video_texel` = `1 / video_size`).
pub const FRAGMENT: &str = "
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying vec2 at;
uniform sampler2D picture;
uniform bool swapped;
uniform bool blended;
uniform bool masked;
uniform sampler2D mask;
uniform vec2 mask_scale;
uniform vec2 video_size;
uniform vec2 video_texel;
uniform float sharpen;

float luma(vec3 c) {
    return dot(c, vec3(0.299, 0.587, 0.114));
}

void easu_set(inout vec2 dir, inout float len, float w, float c, float l, float r, float u, float d) {
    float dx = r - l;
    float dy = d - u;
    float lx = max(abs(r - c), abs(c - l));
    float ly = max(abs(d - c), abs(c - u));
    float ax = clamp(abs(dx) / max(lx, 1e-4), 0.0, 1.0);
    float ay = clamp(abs(dy) / max(ly, 1e-4), 0.0, 1.0);
    dir += vec2(dx, dy) * w;
    len += 0.5 * (ax * ax + ay * ay) * w;
}

void easu_tap(
    inout vec3 acc,
    inout float wsum,
    vec2 off,
    vec2 dir,
    vec2 scale,
    float lob,
    float clp,
    vec3 color
) {
    vec2 r = vec2(off.x * dir.x + off.y * dir.y, -off.x * dir.y + off.y * dir.x) * scale;
    float d2 = min(dot(r, r), clp);
    float a = 0.4 * d2 - 1.0;
    float b = lob * d2 - 1.0;
    float w = (1.5625 * a * a - 0.5625) * (b * b);
    acc += color * w;
    wsum += w;
}

vec3 fsr_easu_cas(vec2 uv, vec2 size, vec2 t, float amount) {
    vec2 tc = uv * size - 0.5;
    vec2 f = fract(tc);
    vec2 p = (floor(tc) + 0.5) * t;

    vec3 b = texture2D(picture, p + vec2(0.0, -t.y)).rgb;
    vec3 c = texture2D(picture, p + vec2(t.x, -t.y)).rgb;
    vec3 e = texture2D(picture, p + vec2(-t.x, 0.0)).rgb;
    vec3 fp = texture2D(picture, p).rgb;
    vec3 g = texture2D(picture, p + vec2(t.x, 0.0)).rgb;
    vec3 h = texture2D(picture, p + vec2(2.0 * t.x, 0.0)).rgb;
    vec3 i = texture2D(picture, p + vec2(-t.x, t.y)).rgb;
    vec3 j = texture2D(picture, p + vec2(0.0, t.y)).rgb;
    vec3 k = texture2D(picture, p + vec2(t.x, t.y)).rgb;
    vec3 l = texture2D(picture, p + vec2(2.0 * t.x, t.y)).rgb;
    vec3 n = texture2D(picture, p + vec2(0.0, 2.0 * t.y)).rgb;
    vec3 o = texture2D(picture, p + vec2(t.x, 2.0 * t.y)).rgb;

    float lb = luma(b), lc = luma(c), le = luma(e), lf = luma(fp);
    float lg = luma(g), lh = luma(h), li = luma(i), lj = luma(j);
    float lk = luma(k), ll = luma(l), ln = luma(n), lo = luma(o);

    vec2 dir = vec2(0.0);
    float len = 0.0;
    easu_set(dir, len, (1.0 - f.x) * (1.0 - f.y), lf, le, lg, lb, lj);
    easu_set(dir, len, f.x * (1.0 - f.y), lg, lf, lh, lc, lk);
    easu_set(dir, len, (1.0 - f.x) * f.y, lj, li, lk, lf, ln);
    easu_set(dir, len, f.x * f.y, lk, lj, ll, lg, lo);

    float d2 = dot(dir, dir);
    dir = d2 > 1e-5 ? dir * inversesqrt(d2) : vec2(1.0, 0.0);
    float len2 = len * len;
    float stretch = 1.0 / max(abs(dir.x), abs(dir.y));
    vec2 scale = vec2(1.0 + (stretch - 1.0) * len2, 1.0 - 0.5 * len2);
    float lob = 0.5 - 0.29 * len2;
    float clp = 1.0 / lob;

    vec3 acc = vec3(0.0);
    float wsum = 0.0;
    easu_tap(acc, wsum, vec2(0.0, -1.0) - f, dir, scale, lob, clp, b);
    easu_tap(acc, wsum, vec2(1.0, -1.0) - f, dir, scale, lob, clp, c);
    easu_tap(acc, wsum, vec2(-1.0, 0.0) - f, dir, scale, lob, clp, e);
    easu_tap(acc, wsum, vec2(0.0, 0.0) - f, dir, scale, lob, clp, fp);
    easu_tap(acc, wsum, vec2(1.0, 0.0) - f, dir, scale, lob, clp, g);
    easu_tap(acc, wsum, vec2(2.0, 0.0) - f, dir, scale, lob, clp, h);
    easu_tap(acc, wsum, vec2(-1.0, 1.0) - f, dir, scale, lob, clp, i);
    easu_tap(acc, wsum, vec2(0.0, 1.0) - f, dir, scale, lob, clp, j);
    easu_tap(acc, wsum, vec2(1.0, 1.0) - f, dir, scale, lob, clp, k);
    easu_tap(acc, wsum, vec2(2.0, 1.0) - f, dir, scale, lob, clp, l);
    easu_tap(acc, wsum, vec2(0.0, 2.0) - f, dir, scale, lob, clp, n);
    easu_tap(acc, wsum, vec2(1.0, 2.0) - f, dir, scale, lob, clp, o);

    vec3 mn4 = min(min(fp, g), min(j, k));
    vec3 mx4 = max(max(fp, g), max(j, k));
    vec3 up = clamp(acc / max(wsum, 1e-4), mn4, mx4);

    // Zero-extra-fetch CAS refinement reusing the already-sampled inner quad.
    vec3 mn = min(mn4, up);
    vec3 mx = max(mx4, up);
    vec3 amp = sqrt(clamp(min(mn, 1.0 - mx) / max(mx, vec3(0.001)), 0.0, 1.0));
    vec3 w = amp * (-amount * 0.14);
    return clamp(((fp + g + j + k) * w + up) / (1.0 + 4.0 * w), 0.0, 1.0);
}

void main() {
    if (masked && texture2D(mask, at * mask_scale).r < 0.5) {
        discard;
    }
    vec4 c;
    if (sharpen > 0.0) {
        c = vec4(fsr_easu_cas(at, video_size, video_texel, sharpen), 1.0);
    } else {
        c = texture2D(picture, at);
    }
    gl_FragColor = swapped ? vec4(c.b, c.g, c.r, 1.0) : vec4(c.rgb, blended ? c.a : 1.0);
}";

/// Sharpening amount for a video texture of `coded` pixels stretched over
/// `display`: active only when the texture is genuinely upscaled.
pub fn cas_amount(coded: (u32, u32), display: Rect) -> f32 {
    if coded.0 > 0 && coded.1 > 0 && (coded.0 < display.w || coded.1 < display.h) {
        CAS_STRENGTH
    } else {
        0.0
    }
}

/// Coded size `(w, h)` and one texel step `(1/w, 1/h)` for the shader.
pub fn texel_step(coded: (u32, u32)) -> (f32, f32) {
    (1.0 / coded.0.max(1) as f32, 1.0 / coded.1.max(1) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Host mirror of `fsr_easu_cas` on a monochrome 4x4 neighborhood,
    /// verifying flat identity, directional alignment, and anti-ringing bounds.
    fn easu_cas_scalar(grid: [[f32; 4]; 4], fx: f32, fy: f32, amount: f32) -> (f32, f32, f32) {
        let (b, c) = (grid[0][1], grid[0][2]);
        let (e, fp, g, h) = (grid[1][0], grid[1][1], grid[1][2], grid[1][3]);
        let (i, j, k, l) = (grid[2][0], grid[2][1], grid[2][2], grid[2][3]);
        let (n, o) = (grid[3][1], grid[3][2]);

        let mut dir = (0.0f32, 0.0f32);
        let mut len = 0.0f32;
        let mut set = |w: f32, ctr: f32, lt: f32, rt: f32, up: f32, dn: f32| {
            let dx = rt - lt;
            let dy = dn - up;
            let lx = (rt - ctr).abs().max((ctr - lt).abs());
            let ly = (dn - ctr).abs().max((ctr - up).abs());
            let ax = (dx.abs() / lx.max(1e-4)).clamp(0.0, 1.0);
            let ay = (dy.abs() / ly.max(1e-4)).clamp(0.0, 1.0);
            dir.0 += dx * w;
            dir.1 += dy * w;
            len += 0.5 * (ax * ax + ay * ay) * w;
        };
        set((1.0 - fx) * (1.0 - fy), fp, e, g, b, j);
        set(fx * (1.0 - fy), g, fp, h, c, k);
        set((1.0 - fx) * fy, j, i, k, fp, n);
        set(fx * fy, k, j, l, g, o);

        let d2 = dir.0 * dir.0 + dir.1 * dir.1;
        dir = if d2 > 1e-5 {
            let inv = d2.sqrt().recip();
            (dir.0 * inv, dir.1 * inv)
        } else {
            (1.0, 0.0)
        };
        let len2 = len * len;
        let stretch = 1.0 / dir.0.abs().max(dir.1.abs());
        let scale = (1.0 + (stretch - 1.0) * len2, 1.0 - 0.5 * len2);
        let lob = 0.5 - 0.29 * len2;
        let clp = 1.0 / lob;

        let mut acc = 0.0f32;
        let mut wsum = 0.0f32;
        for (ox, oy, val) in [
            (0.0, -1.0, b),
            (1.0, -1.0, c),
            (-1.0, 0.0, e),
            (0.0, 0.0, fp),
            (1.0, 0.0, g),
            (2.0, 0.0, h),
            (-1.0, 1.0, i),
            (0.0, 1.0, j),
            (1.0, 1.0, k),
            (2.0, 1.0, l),
            (0.0, 2.0, n),
            (1.0, 2.0, o),
        ] {
            let dx = ox - fx;
            let dy = oy - fy;
            let rx = (dx * dir.0 + dy * dir.1) * scale.0;
            let ry = (-dx * dir.1 + dy * dir.0) * scale.1;
            let dist2 = (rx * rx + ry * ry).min(clp);
            let a = 0.4 * dist2 - 1.0;
            let b_w = lob * dist2 - 1.0;
            let w = (1.5625 * a * a - 0.5625) * (b_w * b_w);
            acc += val * w;
            wsum += w;
        }
        let mn4 = fp.min(g).min(j.min(k));
        let mx4 = fp.max(g).max(j.max(k));
        let up = (acc / wsum.max(1e-4)).clamp(mn4, mx4);
        let mn = mn4.min(up);
        let mx = mx4.max(up);
        let amp = (mn.min(1.0 - mx) / mx.max(0.001)).clamp(0.0, 1.0).sqrt();
        let w = amp * (-amount * 0.14);
        let den = 1.0 + 4.0 * w;
        assert!(den > 0.35, "CAS denominator must stay strictly positive");
        let out = (((fp + g + j + k) * w + up) / den).clamp(0.0, 1.0);
        (out, mn4, mx4)
    }

    #[test]
    fn easu_cas_is_only_enabled_when_upscaling() {
        let display = Rect::new(0, 0, 2560, 1600);
        assert_eq!(cas_amount((2560, 1600), display), 0.0);
        assert_eq!(cas_amount((0, 0), display), 0.0);
        assert_eq!(cas_amount((1664, 1040), display), CAS_STRENGTH);
        assert_eq!(cas_amount((1664, 1600), display), CAS_STRENGTH);
        let (tx, ty) = texel_step((1664, 1040));
        assert!((tx - 1.0 / 1664.0).abs() < 1e-7);
        assert!((ty - 1.0 / 1040.0).abs() < 1e-7);
    }

    #[test]
    fn easu_cas_preserves_flat_areas_and_prevents_ringing() {
        for v in [0.0f32, 0.2, 0.5, 0.8, 1.0] {
            let flat = [[v; 4]; 4];
            for (fx, fy) in [(0.0, 0.0), (0.25, 0.75), (0.5, 0.5)] {
                let (out, _, _) = easu_cas_scalar(flat, fx, fy, CAS_STRENGTH);
                assert!((out - v).abs() < 1e-5, "flat {v} drifted to {out}");
            }
        }
        // Sharp diagonal edge: output stays strictly clamped inside [mn4, mx4]
        // (zero overshoot/ringing) and sharpens more decisively than bilinear.
        let diag = [
            [1.0, 1.0, 0.0, 0.0],
            [1.0, 1.0, 1.0, 0.0],
            [0.0, 1.0, 1.0, 1.0],
            [0.0, 0.0, 1.0, 1.0],
        ];
        let (on_stripe, mn4, mx4) = easu_cas_scalar(diag, 0.5, 0.5, CAS_STRENGTH);
        assert!(on_stripe >= mn4 && on_stripe <= mx4);
        assert!(
            on_stripe > 0.9,
            "diagonal stripe should stay bright: {on_stripe}"
        );

        let step = [
            [0.0, 0.0, 1.0, 1.0],
            [0.0, 0.0, 1.0, 1.0],
            [0.0, 0.0, 1.0, 1.0],
            [0.0, 0.0, 1.0, 1.0],
        ];
        let (left, mn, mx) = easu_cas_scalar(step, 0.2, 0.5, CAS_STRENGTH);
        let (right, _, _) = easu_cas_scalar(step, 0.8, 0.5, CAS_STRENGTH);
        assert!(left >= mn && left <= mx && right >= mn && right <= mx);
        assert!(
            left < 0.15 && right > 0.85,
            "step edge crispness: {left}, {right}"
        );
    }

    #[test]
    fn fragment_shader_declares_required_uniforms() {
        for name in [
            "uniform sampler2D picture;",
            "uniform bool swapped;",
            "uniform bool blended;",
            "uniform bool masked;",
            "uniform vec2 mask_scale;",
            "uniform vec2 video_size;",
            "uniform vec2 video_texel;",
            "uniform float sharpen;",
        ] {
            assert!(FRAGMENT.contains(name), "missing uniform {name}");
        }
    }
}
