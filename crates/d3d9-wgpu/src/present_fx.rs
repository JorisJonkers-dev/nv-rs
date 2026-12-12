// SPDX-License-Identifier: GPL-3.0-only
//! The port's picture steps on the finished frame at `Present` (the fork's graphics module `post`,
//! ADR-0019's insertion point `at_present`). **Not 1:1 with FalloutNV.exe**: the game has no such
//! step; every setting's original value leaves the step out, so the frame shown is the game's.
//!
//! **Where.** In the pass slot before the interface ([`crate::pass_slots`]): after the game's
//! image space, on the back buffer, before its HUD and menus are drawn into it; a frame that does
//! not reach the slot with the back buffer bound runs it at `Present` instead, over the interface.
//! Either way before the dithered last step ([`crate::dither`]) and the port's own overlays (the
//! F11 counter and the F10 panel). What the game reads back of its back buffer
//! (`GetRenderTargetData`) after the slot holds the stepped picture.
//!
//! **Sharpening** (`post.sharpen`, nv-rs#643): contrast-adaptive sharpening, adapted from AMD
//! FidelityFX CAS 1.0 (`ffx_cas.h`, its path without scaling), MIT licence; the notice is below.
//! Each channel of a pixel is pushed away from its four direct neighbours by a weight that shrinks
//! where the 3x3 neighbourhood already has strong contrast, so soft detail gains and edges do not
//! ring ([`cas`]). The setting `s` in `0..=1` is both CAS's sharpness and the share of the result
//! mixed over the game's pixel, so the step grows from the game's picture at 0.
//!
//! **Colour grading** (`post.exposure`, `post.warmth`, `post.saturation`, `post.contrast`,
//! nv-rs#665): after sharpening, per pixel ([`grade`]). The frame holds display values (the game's
//! sRGB-encoded bytes), so exposure, warmth and saturation work on their linear light (the sRGB
//! curve, IEC 61966-2-1) and go back through it; contrast works on the display value around
//! middle grey. Exposure is a gain of `2^stops`; warmth a gain of `1 + 0.1 w` on red and
//! `1 - 0.1 w` on blue (a plain white-balance tilt, not a colour temperature model); saturation
//! moves each channel from the pixel's Rec. 709 luminance by its factor; contrast is
//! `(v - 0.5) * k + 0.5`. All four at their original values leave the grade out, so the bytes are
//! the game's.
//!
//! **Film effects** (`post.vignette`, `post.grain`, the plan's `cinematic`): last, per pixel
//! ([`film`]). The vignette darkens the linear light toward the corners by `1 - 0.5 v r^4`, with
//! `r` the distance from the middle of the frame measured so the corners are at 1 (the width's
//! share follows the frame's shape): the middle stays as it is, the corners lose up to half their
//! light. The grain adds one value per pixel to all three display channels, `n * 0.1 g * 4 l (1 -
//! l)`, with `n` in `-0.5..0.5` an integer scramble of the pixel's place and the frame's number
//! ([`grain_noise`]) and `l` the pixel's Rec. 709 luma: mean zero, none on black or white (the
//! HUD's white text and black bars stay), most in the middle tones; it changes every frame as
//! film grain does, and two runs give the same grain for the same frame number.
//!
//! **Lens fringe** (`post.chromatic`, the plan's `lens`): first, on the pixel itself (its
//! neighbours for sharpening stay the game's). Red is read from the point `1 + 0.006 c` times as
//! far from the frame's middle and blue from `1 - 0.006 c` times as far, each filtered from the
//! four nearest pixels ([`fringe_points`], [`bilinear`]); green stays. The middle has no fringe;
//! at 1 a corner of a 2560-wide frame shows about 8 pixels of colour fringe, as a cheap lens does.
//!
//! ```text
//! Copyright (c) 2019 Advanced Micro Devices, Inc. All rights reserved.
//!
//! Permission is hereby granted, free of charge, to any person obtaining a copy
//! of this software and associated documentation files (the "Software"), to deal
//! in the Software without restriction, including without limitation the rights
//! to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
//! copies of the Software, and to permit persons to whom the Software is
//! furnished to do so, subject to the following conditions:
//!
//! The above copyright notice and this permission notice shall be included in
//! all copies or substantial portions of the Software.
//!
//! THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
//! IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
//! FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
//! AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
//! LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
//! OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
//! THE SOFTWARE.
//! ```

use std::sync::Mutex;

/// The step's values, set by the host at start and by the F10 panel (live).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    /// `post.sharpen`: 0 (the game's picture) to 1.
    pub sharpen: f32,
    /// `post.exposure`: stops, -2 to 2; 0 is the game's.
    pub exposure: f32,
    /// `post.warmth`: -1 (cooler) to 1 (warmer); 0 is the game's.
    pub warmth: f32,
    /// `post.saturation`: 0 (grey) to 2; 1 is the game's.
    pub saturation: f32,
    /// `post.contrast`: 0.5 to 1.5; 1 is the game's.
    pub contrast: f32,
    /// `post.vignette`: 0 (the game's) to 1.
    pub vignette: f32,
    /// `post.grain`: 0 (the game's) to 1.
    pub grain: f32,
    /// `post.chromatic`: 0 (the game's) to 1.
    pub chromatic: f32,
}

impl Params {
    /// Every value its original: the step is left out.
    pub const ORIGINAL: Params = Params {
        sharpen: 0.0,
        exposure: 0.0,
        warmth: 0.0,
        saturation: 1.0,
        contrast: 1.0,
        vignette: 0.0,
        grain: 0.0,
        chromatic: 0.0,
    };

    /// Whether the frame is shown as the game drew it (no step drawn).
    pub fn is_original(&self) -> bool {
        !self.sharpens() && !self.grades() && !self.films()
    }

    /// Whether a film effect is drawn.
    pub fn films(&self) -> bool {
        self.vignette > 0.0 || self.grain > 0.0 || self.chromatic > 0.0
    }

    /// Whether sharpening is drawn.
    fn sharpens(&self) -> bool {
        self.sharpen > 0.0
    }

    /// Whether any part of the colour grade is drawn.
    pub fn grades(&self) -> bool {
        let o = Params::ORIGINAL;
        self.exposure != o.exposure
            || self.warmth != o.warmth
            || self.saturation != o.saturation
            || self.contrast != o.contrast
    }

    /// The values clamped to their ranges (a non-finite value is the original's).
    pub fn clamped(self) -> Params {
        let o = Params::ORIGINAL;
        let at = |v: f32, lo: f32, hi: f32, orig: f32| {
            if v.is_finite() {
                v.clamp(lo, hi)
            } else {
                orig
            }
        };
        Params {
            sharpen: at(self.sharpen, 0.0, 1.0, o.sharpen),
            exposure: at(self.exposure, -2.0, 2.0, o.exposure),
            warmth: at(self.warmth, -1.0, 1.0, o.warmth),
            saturation: at(self.saturation, 0.0, 2.0, o.saturation),
            contrast: at(self.contrast, 0.5, 1.5, o.contrast),
            vignette: at(self.vignette, 0.0, 1.0, o.vignette),
            grain: at(self.grain, 0.0, 1.0, o.grain),
            chromatic: at(self.chromatic, 0.0, 1.0, o.chromatic),
        }
    }

    /// The shader's uniform block (48 bytes): sharpen, whether to grade, the exposure gain,
    /// contrast; saturation, the red and blue gains of warmth, unused; vignette, grain, the frame's
    /// number (as `u32`), chromatic.
    fn uniform(&self, frame: u32) -> [u8; 48] {
        let words = [
            self.sharpen,
            if self.grades() { 1.0 } else { 0.0 },
            self.exposure.exp2(),
            self.contrast,
            self.saturation,
            1.0 + WARMTH * self.warmth,
            1.0 - WARMTH * self.warmth,
            0.0,
            self.vignette,
            self.grain,
            f32::from_bits(frame),
            self.chromatic,
        ];
        let mut b = [0u8; 48];
        for (i, w) in words.iter().enumerate() {
            b[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
        }
        b
    }
}

/// The red and blue gain of warmth at its ends (`1 +- 0.1`).
const WARMTH: f32 = 0.1;

/// The values now (read once a present).
static PARAMS: Mutex<Params> = Mutex::new(Params::ORIGINAL);

/// Sets the values the next frames are shown with.
pub fn set(p: Params) {
    *PARAMS.lock().unwrap_or_else(|e| e.into_inner()) = p.clamped();
}

/// The picture steps as one pass of the effect chain ([`crate::effect_chain`]): before the
/// interface, after SMAA, wanted while a value is away from the original's.
pub static SPEC: crate::effect_chain::Spec = crate::effect_chain::Spec {
    name: "picture steps",
    slot: crate::pass_slots::Slot::BeforeInterface,
    reads: &[crate::effect_chain::Input::Colour],
    after: &["smaa"],
    before: &[],
    exclusive: false,
    wanted: || !get().is_original(),
};

/// The pass: its [`Step`], made at its first frame and dropped in a frame it is off in.
#[derive(Default)]
pub(crate) struct Effect {
    step: Option<Step>,
}

impl crate::effect_chain::Effect for Effect {
    fn spec(&self) -> &'static crate::effect_chain::Spec {
        &SPEC
    }

    fn draw(
        &mut self,
        f: &mut crate::effect_chain::Frame<'_>,
        source: &wgpu::TextureView,
    ) -> (wgpu::Texture, wgpu::TextureView) {
        let step = self
            .step
            .get_or_insert_with(|| Step::new(f.device, f.format));
        step.draw(
            f.device,
            f.encoder,
            source,
            f.size,
            f.format,
            (get(), f.number),
        )
    }

    fn release(&mut self) {
        self.step = None;
    }
}

/// The values now.
pub fn get() -> Params {
    *PARAMS.lock().unwrap_or_else(|e| e.into_inner())
}

/// An sRGB-encoded value as linear light (IEC 61966-2-1).
fn to_linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// Linear light as an sRGB-encoded value.
fn to_display(v: f32) -> f32 {
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

/// The colour grade of one pixel's display values `rgb` (`0..=1`) with `p`; `rgb` as it is when
/// `p` grades nothing. The shader does the same.
pub fn grade(rgb: [f32; 3], p: &Params) -> [f32; 3] {
    if !p.grades() {
        return rgb;
    }
    let gain = p.exposure.exp2();
    let tilt = [1.0 + WARMTH * p.warmth, 1.0, 1.0 - WARMTH * p.warmth];
    let lin = [0, 1, 2].map(|c| to_linear(rgb[c].clamp(0.0, 1.0)) * gain * tilt[c]);
    let luma = 0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2];
    lin.map(|v| {
        let v = (luma + (v - luma) * p.saturation).clamp(0.0, 1.0);
        ((to_display(v) - 0.5) * p.contrast + 0.5).clamp(0.0, 1.0)
    })
}

/// The grain's value at pixel (`x`, `y`) of frame `frame`, in `-0.5..0.5`: an integer scramble of
/// the three (the shader computes the same bits), its top 24 bits as a fraction.
pub fn grain_noise(x: u32, y: u32, frame: u32) -> f32 {
    let mut h =
        x.wrapping_mul(0x8da6_b343) ^ y.wrapping_mul(0xd816_3841) ^ frame.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    (h >> 8) as f32 / 16_777_216.0 - 0.5
}

/// The vignette's gain at pixel (`x`, `y`) of a `w` by `h` frame for `v`: `1 - 0.5 v r^4`, `r^2`
/// the squared distance from the middle with the corners at 1.
pub fn vignette_gain(x: u32, y: u32, w: u32, h: u32, v: f32) -> f32 {
    let (wf, hf) = (w as f32, h as f32);
    let dx = ((x as f32 + 0.5) / wf - 0.5) * 2.0;
    let dy = ((y as f32 + 0.5) / hf - 0.5) * 2.0;
    let a = wf / hf;
    let r2 = (dx * dx * a * a + dy * dy) / (a * a + 1.0);
    1.0 - 0.5 * v * r2 * r2
}

/// The film effects on one pixel's display values `rgb` at (`x`, `y`) of a `w` by `h` frame,
/// frame number `frame`; `rgb` as it is when `p` has none. The shader does the same.
/// How far the lens fringe moves red outward and blue inward at `c = 1`, as a share of the
/// distance from the frame's middle.
const FRINGE: f32 = 0.006;

/// Where pixel (`x`, `y`) of a `w` by `h` frame reads its red and its blue with `post.chromatic`
/// at `c`, in pixel units (pixel `i`'s middle at `i + 0.5`).
pub fn fringe_points(x: u32, y: u32, w: u32, h: u32, c: f32) -> ([f32; 2], [f32; 2]) {
    let mid = [w as f32 * 0.5, h as f32 * 0.5];
    let at = [x as f32 + 0.5, y as f32 + 0.5];
    let scaled = |k: f32| [mid[0] + (at[0] - mid[0]) * k, mid[1] + (at[1] - mid[1]) * k];
    (scaled(1.0 + FRINGE * c), scaled(1.0 - FRINGE * c))
}

/// The value at point `p` (pixel units) of a `w` by `h` picture read by `read`, filtered from the
/// four nearest pixels, edges clamped. The shader does the same.
pub fn bilinear(read: impl Fn(u32, u32) -> f32, w: u32, h: u32, p: [f32; 2]) -> f32 {
    let (fx, fy) = (p[0] - 0.5, p[1] - 0.5);
    let (x0, y0) = (fx.floor(), fy.floor());
    let (tx, ty) = (fx - x0, fy - y0);
    let clamp = |v: f32, n: u32| (v as i32).clamp(0, n as i32 - 1) as u32;
    let (xa, xb) = (clamp(x0, w), clamp(x0 + 1.0, w));
    let (ya, yb) = (clamp(y0, h), clamp(y0 + 1.0, h));
    let top = read(xa, ya) * (1.0 - tx) + read(xb, ya) * tx;
    let bottom = read(xa, yb) * (1.0 - tx) + read(xb, yb) * tx;
    top * (1.0 - ty) + bottom * ty
}

pub fn film(rgb: [f32; 3], p: &Params, at: (u32, u32), size: (u32, u32), frame: u32) -> [f32; 3] {
    if !p.films() {
        return rgb;
    }
    let mut rgb = rgb.map(|v| v.clamp(0.0, 1.0));
    if p.vignette > 0.0 {
        let g = vignette_gain(at.0, at.1, size.0, size.1, p.vignette);
        rgb = rgb.map(|v| to_display(to_linear(v) * g).clamp(0.0, 1.0));
    }
    if p.grain > 0.0 {
        let l = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
        let d = grain_noise(at.0, at.1, frame) * 0.1 * p.grain * 4.0 * l * (1.0 - l);
        rgb = rgb.map(|v| (v + d).clamp(0.0, 1.0));
    }
    rgb
}

/// CAS's weight of the four direct neighbours for one channel: `mn` and `mx` are the channel's
/// minimum and maximum over the cross (the pixel and its four direct neighbours) plus those over
/// the whole 3x3 neighbourhood, so both lie in `0..=2`. Zero (no change) where the neighbourhood is
/// black.
fn weight(mn: f32, mx: f32, sharpness: f32) -> f32 {
    if mx.is_nan() || mx <= 0.0 {
        return 0.0;
    }
    let amp = ((mn.min(2.0 - mx)) / mx).clamp(0.0, 1.0).sqrt();
    let peak = -1.0 / (8.0 + (5.0 - 8.0) * sharpness);
    amp * peak
}

/// The sharpened channel of the middle pixel `e` of the 3x3 neighbourhood `n` (rows top to bottom:
/// `a b c`, `d e f`, `g h i`), at setting `s` (`0..=1`). The shader does the same per channel.
pub fn cas(n: [f32; 9], s: f32) -> f32 {
    let n = n.map(|v| v.clamp(0.0, 1.0));
    let [a, b, c, d, e, f, g, h, i] = n;
    let cross_mn = d.min(e).min(f).min(b).min(h);
    let cross_mx = d.max(e).max(f).max(b).max(h);
    let mn = cross_mn + cross_mn.min(a).min(c).min(g).min(i);
    let mx = cross_mx + cross_mx.max(a).max(c).max(g).max(i);
    let w = weight(mn, mx, s);
    let sharp = (((b + d + f + h) * w + e) / (1.0 + 4.0 * w)).clamp(0.0, 1.0);
    e + (sharp - e) * s
}

/// The step: one texel read of the 3x3 neighbourhood per pixel (same size, edges clamped), CAS
/// per colour channel ([`cas`]); alpha is the game's.
pub(crate) const SHADER: &str = "
struct P { sharpen: f32, grade: f32, gain: f32, contrast: f32, saturation: f32, warm_r: f32, warm_b: f32, pad: f32, vignette: f32, grain: f32, frame: u32, chromatic: f32 }
@group(0) @binding(0) var t: texture_2d<f32>;
@group(0) @binding(1) var<uniform> p: P;
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let c = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(c.x * 2.0 - 1.0, 1.0 - c.y * 2.0, 0.0, 1.0);
}
fn to_linear(v: vec3<f32>) -> vec3<f32> {
    return select(pow((v + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4)), v / 12.92, v <= vec3<f32>(0.04045));
}
fn to_display(v: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(v, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055), v * 12.92, v <= vec3<f32>(0.0031308));
}
fn noise(q: vec2<u32>, frame: u32) -> f32 {
    var h = (q.x * 0x8da6b343u) ^ (q.y * 0xd8163841u) ^ (frame * 0xcb1ab31fu);
    h = h ^ (h >> 16u);
    h = h * 0x7feb352du;
    h = h ^ (h >> 15u);
    h = h * 0x846ca68bu;
    h = h ^ (h >> 16u);
    return f32(h >> 8u) / 16777216.0 - 0.5;
}
fn bilinear(pt: vec2<f32>, m: vec2<i32>) -> vec4<f32> {
    let f = pt - vec2<f32>(0.5);
    let o = floor(f);
    let tt = f - o;
    let a = vec2<i32>(o);
    let x0 = clamp(a.x, 0, m.x);
    let x1 = clamp(a.x + 1, 0, m.x);
    let y0 = clamp(a.y, 0, m.y);
    let y1 = clamp(a.y + 1, 0, m.y);
    let top = mix(textureLoad(t, vec2<i32>(x0, y0), 0), textureLoad(t, vec2<i32>(x1, y0), 0), tt.x);
    let bottom = mix(textureLoad(t, vec2<i32>(x0, y1), 0), textureLoad(t, vec2<i32>(x1, y1), 0), tt.x);
    return mix(top, bottom, tt.y);
}
fn at(q: vec2<i32>, m: vec2<i32>) -> vec3<f32> {
    return saturate(textureLoad(t, clamp(q, vec2<i32>(0), m), 0).rgb);
}
@fragment fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let m = vec2<i32>(textureDimensions(t)) - vec2<i32>(1);
    let q = vec2<i32>(pos.xy);
    let mid = textureLoad(t, q, 0);
    var e = saturate(mid.rgb);
    if (p.chromatic > 0.0) {
        let size = vec2<f32>(textureDimensions(t));
        let middle = size * 0.5;
        let here = vec2<f32>(q) + vec2<f32>(0.5);
        let k = 0.006 * p.chromatic;
        e.r = saturate(bilinear(middle + (here - middle) * (1.0 + k), m).r);
        e.b = saturate(bilinear(middle + (here - middle) * (1.0 - k), m).b);
    }
    let s = p.sharpen;
    var rgb = e;
    if (s > 0.0) {
        let a = at(q + vec2<i32>(-1, -1), m);
        let b = at(q + vec2<i32>(0, -1), m);
        let c = at(q + vec2<i32>(1, -1), m);
        let d = at(q + vec2<i32>(-1, 0), m);
        let f = at(q + vec2<i32>(1, 0), m);
        let g = at(q + vec2<i32>(-1, 1), m);
        let h = at(q + vec2<i32>(0, 1), m);
        let i = at(q + vec2<i32>(1, 1), m);
        let cmn = min(min(min(d, e), min(f, b)), h);
        let cmx = max(max(max(d, e), max(f, b)), h);
        let mn = cmn + min(cmn, min(min(a, c), min(g, i)));
        let mx = cmx + max(cmx, max(max(a, c), max(g, i)));
        let safe = max(mx, vec3<f32>(1e-30));
        let amp = sqrt(saturate(min(mn, vec3<f32>(2.0) - mx) / safe));
        let peak = -1.0 / mix(8.0, 5.0, s);
        let w = select(vec3<f32>(0.0), amp * peak, mx > vec3<f32>(0.0));
        let sharp = saturate(((b + d + f + h) * w + e) / (vec3<f32>(1.0) + 4.0 * w));
        rgb = e + (sharp - e) * s;
    }
    if (p.grade > 0.5) {
        let lin = to_linear(saturate(rgb)) * p.gain * vec3<f32>(p.warm_r, 1.0, p.warm_b);
        let luma = dot(lin, vec3<f32>(0.2126, 0.7152, 0.0722));
        let sat = saturate(vec3<f32>(luma) + (lin - vec3<f32>(luma)) * p.saturation);
        rgb = saturate((to_display(sat) - vec3<f32>(0.5)) * p.contrast + vec3<f32>(0.5));
    }
    if (p.vignette > 0.0) {
        let size = vec2<f32>(textureDimensions(t));
        let d = ((vec2<f32>(q) + vec2<f32>(0.5)) / size - vec2<f32>(0.5)) * 2.0;
        let a = size.x / size.y;
        let r2 = (d.x * d.x * a * a + d.y * d.y) / (a * a + 1.0);
        let g = 1.0 - 0.5 * p.vignette * r2 * r2;
        rgb = saturate(to_display(to_linear(saturate(rgb)) * g));
    }
    if (p.grain > 0.0) {
        let c = saturate(rgb);
        let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
        let d = noise(vec2<u32>(q), p.frame) * 0.1 * p.grain * 4.0 * l * (1.0 - l);
        rgb = saturate(c + vec3<f32>(d));
    }
    return vec4<f32>(rgb, mid.a);
}
";

/// The bind group layout of [`SHADER`]: the finished frame and the values.
pub(crate) fn layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("present fx"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    })
}

/// [`SHADER`]'s pipeline into a frame of `format` (the back buffer's own).
pub(crate) fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("present fx"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("present fx"),
        layout: Some(&pl),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// The step's objects in the device, made at its first use: the pipeline for the back buffer's
/// format, the values' buffer (made again when the values change, so no write waits on the
/// queue's order), and the frame it draws (again when the size or format changes).
pub(crate) struct Step {
    layout: wgpu::BindGroupLayout,
    pipeline: (wgpu::TextureFormat, wgpu::RenderPipeline),
    /// The values and the frame number the buffer holds (the number only while grain is drawn).
    values: Option<((Params, u32), wgpu::Buffer)>,
    frame: Option<(wgpu::Texture, wgpu::TextureView)>,
}

impl Step {
    pub(crate) fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Step {
        let layout = layout(device);
        let pipeline = (format, pipeline(device, &layout, format));
        Step {
            layout,
            pipeline,
            values: None,
            frame: None,
        }
    }

    /// The frame `source` (of `size`, `format`) turned into with `p` as frame `number` (the grain's
    /// seed): made or reused, then drawn by `encoder`.
    pub(crate) fn draw(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        source: &wgpu::TextureView,
        size: (u32, u32),
        format: wgpu::TextureFormat,
        (p, number): (Params, u32),
    ) -> (wgpu::Texture, wgpu::TextureView) {
        // The grain changes with the frame; nothing else does.
        let key = (p, if p.grain > 0.0 { number } else { 0 });
        if self.pipeline.0 != format {
            self.pipeline = (format, pipeline(device, &self.layout, format));
        }
        if self
            .frame
            .as_ref()
            .is_none_or(|(t, _)| (t.width(), t.height()) != size || t.format() != format)
        {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("present fx frame"),
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            self.frame = Some((texture, view));
        }
        if self.values.as_ref().is_none_or(|(had, _)| *had != key) {
            let bytes = p.uniform(key.1);
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("present fx values"),
                size: bytes.len() as u64,
                usage: wgpu::BufferUsages::UNIFORM,
                mapped_at_creation: true,
            });
            if let Ok(mut mapped) = buffer.slice(..).get_mapped_range_mut() {
                mapped.copy_from_slice(&bytes);
            }
            buffer.unmap();
            self.values = Some((key, buffer));
        }
        let (texture, view) = self.frame.clone().expect("made above");
        let values = &self.values.as_ref().expect("made above").1;
        draw(
            device,
            encoder,
            &self.pipeline.1,
            &self.layout,
            source,
            values,
            &view,
        );
        (texture, view)
    }
}

/// Draws `source` into `target` (a texture of its size) through [`SHADER`] with the values in
/// `values`.
pub(crate) fn draw(
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    pipeline: &wgpu::RenderPipeline,
    layout: &wgpu::BindGroupLayout,
    source: &wgpu::TextureView,
    values: &wgpu::Buffer,
    target: &wgpu::TextureView,
) {
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("present fx"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(source),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: values.as_entire_binding(),
            },
        ],
    });
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("present fx"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &group, &[]);
    pass.draw(0..3, 0..1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_original_values_leave_the_step_out() {
        assert!(Params::ORIGINAL.is_original());
        assert!(Params {
            sharpen: f32::NAN,
            ..Params::ORIGINAL
        }
        .clamped()
        .is_original());
        assert!(Params {
            sharpen: -1.0,
            ..Params::ORIGINAL
        }
        .clamped()
        .is_original());
        assert!(!Params {
            sharpen: 0.05,
            ..Params::ORIGINAL
        }
        .is_original());
        assert_eq!(
            Params {
                sharpen: 3.0,
                ..Params::ORIGINAL
            }
            .clamped()
            .sharpen,
            1.0
        );
    }

    #[test]
    fn the_values_set_are_the_values_read() {
        set(Params {
            sharpen: 0.4,
            ..Params::ORIGINAL
        });
        assert_eq!(
            get(),
            Params {
                sharpen: 0.4,
                ..Params::ORIGINAL
            }
        );
        set(Params::ORIGINAL);
        assert!(get().is_original());
    }

    #[test]
    fn sharpening_at_zero_is_the_game_s_pixel() {
        let n = [0.1, 0.9, 0.3, 0.7, 0.5, 0.2, 0.0, 1.0, 0.4];
        assert_eq!(cas(n, 0.0), 0.5);
    }

    #[test]
    fn a_flat_patch_stays_flat() {
        for v in [0.0, 0.01, 0.5, 0.99, 1.0] {
            for s in [0.25, 0.5, 1.0] {
                let got = cas([v; 9], s);
                assert!((got - v).abs() < 1e-6, "{v} at {s}: {got}");
            }
        }
    }

    #[test]
    fn a_soft_edge_gets_steeper_and_stays_in_range() {
        // A soft vertical step, columns 0.4, 0.45, 0.55, 0.6: the two pixels on the step move
        // apart.
        let dark = [0.4, 0.45, 0.55, 0.4, 0.45, 0.55, 0.4, 0.45, 0.55];
        let light = [0.45, 0.55, 0.6, 0.45, 0.55, 0.6, 0.45, 0.55, 0.6];
        let dark_side = cas(dark, 0.8);
        let light_side = cas(light, 0.8);
        assert!(dark_side < 0.45, "{dark_side}");
        assert!(light_side > 0.55, "{light_side}");
        // More sharpening moves them further.
        let more = cas(dark, 1.0);
        assert!(more < dark_side, "{more} against {dark_side}");
        for s in [0.1, 0.5, 1.0] {
            for n in [
                [0.0, 1.0, 0.0, 1.0, 0.5, 1.0, 0.0, 1.0, 0.0],
                [1.0, 0.0, 1.0, 0.0, 0.5, 0.0, 1.0, 0.0, 1.0],
            ] {
                let got = cas(n, s);
                assert!((0.0..=1.0).contains(&got), "{n:?} at {s}: {got}");
            }
        }
    }

    #[test]
    fn strong_contrast_is_sharpened_less_than_soft_detail() {
        // The same bump, once in a quiet patch and once in a neighbourhood that spans black to
        // white: CAS's weight shrinks as the neighbourhood's contrast grows, to none at the full
        // range, so hard edges do not ring.
        let quiet = cas([0.5, 0.5, 0.5, 0.5, 0.55, 0.5, 0.5, 0.5, 0.5], 1.0);
        let loud = cas([0.0, 1.0, 0.0, 0.5, 0.55, 0.5, 0.0, 1.0, 0.0], 1.0);
        assert!(quiet > 0.56, "{quiet}");
        assert_eq!(loud, 0.55);
        let w = |mn, mx| weight(mn, mx, 1.0).abs();
        assert!(w(1.0, 1.1) > w(0.8, 1.3), "less contrast, more weight");
        assert!(w(0.8, 1.3) > w(0.2, 1.9));
    }

    #[test]
    fn a_black_neighbourhood_is_left_as_it_is() {
        assert_eq!(cas([0.0; 9], 1.0), 0.0);
        assert_eq!(weight(0.0, 0.0, 1.0), 0.0);
    }

    /// A device on this machine's first API (none: skipped).
    fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::PRIMARY,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter =
            crate::device::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: None,
                apply_limit_buckets: false,
            }))
            .ok()?;
        crate::device::block_on(adapter.request_device(&Default::default())).ok()
    }

    /// A synthetic picture: soft and hard edges, a gradient, flat areas and both ends of the range.
    fn picture(w: u32, h: u32) -> Vec<[u8; 4]> {
        let mut v = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let ramp = (x * 255 / (w - 1)) as u8;
                let checker = if (x / 3 + y / 3) % 2 == 0 { 40 } else { 200 };
                let soft =
                    (128.0 + 60.0 * ((x as f32) * 0.7).sin() * ((y as f32) * 0.4).cos()) as u8;
                v.push(match y % 4 {
                    0 => [ramp, soft, checker, 255],
                    1 => [checker, ramp, soft, 128],
                    2 => [soft, checker, ramp, 255],
                    _ => [if x < w / 2 { 0 } else { 255 }, 77, soft, 0],
                });
            }
        }
        v
    }

    /// [`cas`] over `pic` at (`x`, `y`), channel `c`, edges clamped as the shader clamps them.
    fn reference(pic: &[[u8; 4]], w: u32, h: u32, x: u32, y: u32, c: usize, s: f32) -> f32 {
        reference_lens(pic, w, h, x, y, c, s, 0.0)
    }

    /// [`reference`] with the lens fringe at `k` on the middle pixel.
    #[allow(clippy::too_many_arguments)]
    fn reference_lens(
        pic: &[[u8; 4]],
        w: u32,
        h: u32,
        x: u32,
        y: u32,
        c: usize,
        s: f32,
        k: f32,
    ) -> f32 {
        let mut n = [0.0; 9];
        for (k, (dx, dy)) in [
            (-1, -1),
            (0, -1),
            (1, -1),
            (-1, 0),
            (0, 0),
            (1, 0),
            (-1, 1),
            (0, 1),
            (1, 1),
        ]
        .into_iter()
        .enumerate()
        {
            let qx = (x as i32 + dx).clamp(0, w as i32 - 1) as u32;
            let qy = (y as i32 + dy).clamp(0, h as i32 - 1) as u32;
            n[k] = f32::from(pic[(qy * w + qx) as usize][c]) / 255.0;
        }
        if k > 0.0 && c != 1 {
            let (red, blue) = fringe_points(x, y, w, h, k);
            let read = |px: u32, py: u32| f32::from(pic[(py * w + px) as usize][c]) / 255.0;
            n[4] = bilinear(read, w, h, if c == 0 { red } else { blue }).clamp(0.0, 1.0);
        }
        cas(n, s)
    }

    /// Runs the step over [`picture`] in `format` (a B8G8R8A8 frame, as the device's) at `s` and
    /// returns the frame as R, G, B, A bytes.
    fn run(device: &wgpu::Device, queue: &wgpu::Queue, w: u32, h: u32, p: Params) -> Vec<[u8; 4]> {
        let pic = picture(w, h);
        let format = wgpu::TextureFormat::Bgra8Unorm;
        let size = wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        };
        let source = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let bytes: Vec<u8> = pic.iter().flat_map(|p| [p[2], p[1], p[0], p[3]]).collect();
        queue.write_texture(
            source.as_image_copy(),
            &bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            size,
        );
        let mut step = Step::new(device, format);
        let mut encoder = device.create_command_encoder(&Default::default());
        let (target, _) = step.draw(
            device,
            &mut encoder,
            &source.create_view(&Default::default()),
            (w, h),
            format,
            (p, FRAME),
        );
        let row = (w * 4).div_ceil(256) * 256;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(h),
                },
            },
            size,
        );
        queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("the read-back");
        let data = buffer.slice(..).get_mapped_range().expect("mapped");
        let mut out = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let p = (y * row + x * 4) as usize;
                out.push([data[p + 2], data[p + 1], data[p], data[p + 3]]);
            }
        }
        out
    }

    #[test]
    fn the_shader_sharpens_as_this_module_works_out() {
        let Some((device, queue)) = device() else {
            eprintln!("no adapter: skipped");
            return;
        };
        let (w, h) = (48u32, 16u32);
        let pic = picture(w, h);
        for s in [0.0f32, 0.3, 1.0] {
            let got = run(
                &device,
                &queue,
                w,
                h,
                Params {
                    sharpen: s,
                    ..Params::ORIGINAL
                },
            );
            let mut changed = 0;
            for y in 0..h {
                for x in 0..w {
                    let i = (y * w + x) as usize;
                    // Alpha is the game's, byte for byte.
                    assert_eq!(got[i][3], pic[i][3], "alpha at ({x}, {y}), {s}");
                    for c in 0..3 {
                        let want = reference(&pic, w, h, x, y, c, s) * 255.0;
                        let g = f32::from(got[i][c]);
                        assert!(
                            (g - want).abs() <= 1.0,
                            "({x}, {y}) channel {c} at {s}: {g} against {want}"
                        );
                        if s == 0.0 {
                            assert_eq!(got[i][c], pic[i][c], "({x}, {y}) {c}: identity at 0");
                        }
                        changed += usize::from(got[i][c] != pic[i][c]);
                    }
                }
            }
            if s > 0.0 {
                assert!(changed > 100, "{s}: only {changed} channels changed");
            }
        }
    }

    fn graded(p: Params) -> Params {
        Params { sharpen: 0.0, ..p }
    }

    #[test]
    fn the_original_grade_is_the_game_s_pixel() {
        let o = Params::ORIGINAL;
        assert!(!o.grades());
        for v in [[0.0, 0.5, 1.0], [0.2, 0.3, 0.9]] {
            assert_eq!(grade(v, &o), v);
        }
        // Each value away from its original grades.
        for p in [
            Params { exposure: 0.5, ..o },
            Params { warmth: -0.2, ..o },
            Params {
                saturation: 1.2,
                ..o
            },
            Params { contrast: 0.9, ..o },
        ] {
            assert!(p.grades() && !p.is_original(), "{p:?}");
        }
    }

    #[test]
    fn the_srgb_curve_goes_there_and_back() {
        for i in 0..=255 {
            let v = i as f32 / 255.0;
            assert!((to_display(to_linear(v)) - v).abs() < 1e-5, "{i}");
        }
        // Middle grey's display value is about 0.21 of linear light.
        assert!((to_linear(0.5) - 0.214).abs() < 0.001);
    }

    #[test]
    fn exposure_doubles_the_light_per_stop() {
        let p = graded(Params {
            exposure: 1.0,
            ..Params::ORIGINAL
        });
        let [r, ..] = grade([0.3, 0.3, 0.3], &p);
        assert!((to_linear(r) - 2.0 * to_linear(0.3)).abs() < 1e-4);
        // Clipped at white.
        assert!(grade([0.9, 0.9, 0.9], &p)
            .iter()
            .all(|v| (v - 1.0).abs() < 1e-6));
    }

    #[test]
    fn saturation_zero_is_grey_and_keeps_the_luminance() {
        let p = graded(Params {
            saturation: 0.0,
            ..Params::ORIGINAL
        });
        let [r, g, b] = grade([0.8, 0.4, 0.1], &p);
        assert!((r - g).abs() < 1e-6 && (g - b).abs() < 1e-6);
        let luma = 0.2126 * to_linear(0.8) + 0.7152 * to_linear(0.4) + 0.0722 * to_linear(0.1);
        assert!((to_linear(r) - luma).abs() < 1e-5);
        // A grey pixel keeps its value at any saturation.
        let more = graded(Params {
            saturation: 2.0,
            ..Params::ORIGINAL
        });
        let [r, g, b] = grade([0.4, 0.4, 0.4], &more);
        assert!((r - 0.4).abs() < 1e-5 && (g - 0.4).abs() < 1e-5 && (b - 0.4).abs() < 1e-5);
    }

    #[test]
    fn warmth_tilts_red_against_blue() {
        let warm = graded(Params {
            warmth: 1.0,
            ..Params::ORIGINAL
        });
        let [r, g, b] = grade([0.5, 0.5, 0.5], &warm);
        assert!(r > 0.5 && b < 0.5 && (g - 0.5).abs() < 1e-5, "{r} {g} {b}");
        let cool = graded(Params {
            warmth: -1.0,
            ..Params::ORIGINAL
        });
        let [r, _, b] = grade([0.5, 0.5, 0.5], &cool);
        assert!(r < 0.5 && b > 0.5);
    }

    #[test]
    fn contrast_turns_about_middle_grey() {
        let p = graded(Params {
            contrast: 1.5,
            ..Params::ORIGINAL
        });
        assert!((grade([0.5; 3], &p)[0] - 0.5).abs() < 1e-5);
        assert!((grade([0.7; 3], &p)[0] - 0.8).abs() < 1e-5);
        assert!((grade([0.3; 3], &p)[0] - 0.2).abs() < 1e-5);
        let flat = graded(Params {
            contrast: 0.5,
            ..Params::ORIGINAL
        });
        assert!((grade([1.0; 3], &flat)[0] - 0.75).abs() < 1e-5);
    }

    #[test]
    fn the_grade_values_clamp_to_their_ranges() {
        let p = Params {
            exposure: 9.0,
            warmth: -9.0,
            saturation: f32::NAN,
            contrast: 0.0,
            ..Params::ORIGINAL
        }
        .clamped();
        assert_eq!(
            (p.exposure, p.warmth, p.saturation, p.contrast),
            (2.0, -1.0, 1.0, 0.5)
        );
    }

    #[test]
    fn the_shader_grades_as_this_module_works_out() {
        let Some((device, queue)) = device() else {
            eprintln!("no adapter: skipped");
            return;
        };
        let (w, h) = (48u32, 16u32);
        let pic = picture(w, h);
        for p in [
            Params {
                exposure: 0.7,
                warmth: 0.4,
                saturation: 1.4,
                contrast: 1.2,
                ..Params::ORIGINAL
            },
            Params {
                exposure: -1.0,
                warmth: -0.8,
                saturation: 0.3,
                contrast: 0.7,
                ..Params::ORIGINAL
            },
            Params {
                sharpen: 0.5,
                saturation: 1.3,
                ..Params::ORIGINAL
            },
        ] {
            let got = run(&device, &queue, w, h, p);
            for y in 0..h {
                for x in 0..w {
                    let i = (y * w + x) as usize;
                    assert_eq!(got[i][3], pic[i][3], "alpha at ({x}, {y})");
                    let sharp = [0, 1, 2].map(|c| reference(&pic, w, h, x, y, c, p.sharpen));
                    let want = grade(sharp, &p);
                    for c in 0..3 {
                        let g = f32::from(got[i][c]);
                        assert!(
                            (g - want[c] * 255.0).abs() <= 1.0,
                            "({x}, {y}) channel {c} with {p:?}: {g} against {}",
                            want[c] * 255.0
                        );
                    }
                }
            }
        }
    }

    /// The frame number the GPU tests draw.
    const FRAME: u32 = 7;

    #[test]
    fn the_film_effects_are_off_at_zero() {
        let o = Params::ORIGINAL;
        assert!(!o.films());
        assert_eq!(
            film([0.3, 0.6, 0.9], &o, (5, 5), (64, 32), 3),
            [0.3, 0.6, 0.9]
        );
        for p in [Params { vignette: 0.1, ..o }, Params { grain: 0.1, ..o }] {
            assert!(p.films() && !p.is_original());
        }
        let c = Params {
            vignette: 3.0,
            grain: f32::NAN,
            ..o
        }
        .clamped();
        assert_eq!((c.vignette, c.grain), (1.0, 0.0));
    }

    #[test]
    fn the_vignette_leaves_the_middle_and_darkens_the_corners_by_up_to_half() {
        let (w, h) = (2560, 1440);
        let mid = vignette_gain(w / 2, h / 2, w, h, 1.0);
        assert!(mid > 0.999_999, "{mid}");
        let corner = vignette_gain(0, 0, w, h, 1.0);
        assert!((corner - 0.5).abs() < 0.01, "{corner}");
        assert!((vignette_gain(w - 1, h - 1, w, h, 1.0) - corner).abs() < 1e-6);
        // Half as strong, half the loss; nearer the middle, less.
        assert!((vignette_gain(0, 0, w, h, 0.5) - 0.75).abs() < 0.01);
        assert!(vignette_gain(w / 4, h / 4, w, h, 1.0) > corner);
        // In linear light: a corner pixel's light halves.
        let p = Params {
            vignette: 1.0,
            ..Params::ORIGINAL
        };
        let [r, ..] = film([0.6, 0.6, 0.6], &p, (0, 0), (w, h), 0);
        assert!((to_linear(r) / to_linear(0.6) - corner).abs() < 1e-3);
    }

    #[test]
    fn the_grain_averages_to_nothing_and_spares_black_and_white() {
        let p = Params {
            grain: 1.0,
            ..Params::ORIGINAL
        };
        let (mut sum, mut moved, n) = (0.0f64, 0, 128u32);
        for y in 0..n {
            for x in 0..n {
                let [r, ..] = film([0.5, 0.5, 0.5], &p, (x, y), (n, n), 3);
                sum += f64::from(r - 0.5);
                moved += usize::from(r != 0.5);
                assert!((r - 0.5).abs() <= 0.05 + 1e-6, "{r}");
                assert_eq!(film([0.0; 3], &p, (x, y), (n, n), 3), [0.0; 3]);
                assert_eq!(film([1.0; 3], &p, (x, y), (n, n), 3), [1.0; 3]);
            }
        }
        assert!((sum / f64::from(n * n)).abs() < 0.001, "{sum}");
        assert!(moved > (n * n) as usize * 9 / 10);
        // Another frame, other grain; the same frame, the same grain.
        assert_eq!(grain_noise(10, 20, 3), grain_noise(10, 20, 3));
        assert_ne!(grain_noise(10, 20, 3), grain_noise(10, 20, 4));
        for (x, y, f) in [(0, 0, 0), (u32::MAX, 3, 9), (2559, 1439, 12345)] {
            assert!((-0.5..0.5).contains(&grain_noise(x, y, f)));
        }
    }

    #[test]
    fn the_shader_draws_the_film_effects_as_this_module_works_out() {
        let Some((device, queue)) = device() else {
            eprintln!("no adapter: skipped");
            return;
        };
        let (w, h) = (48u32, 16u32);
        let pic = picture(w, h);
        for p in [
            Params {
                vignette: 1.0,
                ..Params::ORIGINAL
            },
            Params {
                grain: 1.0,
                ..Params::ORIGINAL
            },
            Params {
                sharpen: 0.4,
                saturation: 1.2,
                vignette: 0.6,
                grain: 0.5,
                ..Params::ORIGINAL
            },
        ] {
            let got = run(&device, &queue, w, h, p);
            for y in 0..h {
                for x in 0..w {
                    let i = (y * w + x) as usize;
                    assert_eq!(got[i][3], pic[i][3], "alpha at ({x}, {y})");
                    let sharp = [0, 1, 2].map(|c| reference(&pic, w, h, x, y, c, p.sharpen));
                    let want = film(grade(sharp, &p), &p, (x, y), (w, h), FRAME);
                    for c in 0..3 {
                        let g = f32::from(got[i][c]);
                        assert!(
                            (g - want[c] * 255.0).abs() <= 1.0,
                            "({x}, {y}) channel {c} with {p:?}: {g} against {}",
                            want[c] * 255.0
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_lens_fringe_leaves_the_middle_and_moves_red_out_and_blue_in() {
        let (w, h) = (2560, 1440);
        let (r, b) = fringe_points(w / 2, h / 2, w, h, 1.0);
        assert!((r[0] - 1280.5).abs() < 0.01 && (b[0] - 1280.5).abs() < 0.01);
        let (r, b) = fringe_points(0, 0, w, h, 1.0);
        // The corner pixel: red read about 7.7 pixels further out, blue as far in.
        assert!((r[0] - (0.5 - 1279.5 * 0.006)).abs() < 1e-3, "{r:?}");
        assert!((b[0] - (0.5 + 1279.5 * 0.006)).abs() < 1e-3, "{b:?}");
        let none = fringe_points(17, 33, w, h, 0.0);
        assert_eq!(none.0, [17.5, 33.5]);
        let p = Params {
            chromatic: 0.5,
            ..Params::ORIGINAL
        };
        assert!(p.films() && !p.is_original());
        assert_eq!(
            Params {
                chromatic: 4.0,
                ..Params::ORIGINAL
            }
            .clamped()
            .chromatic,
            1.0
        );
    }

    #[test]
    fn bilinear_reads_a_pixel_at_its_middle_and_blends_between() {
        let read = |x: u32, y: u32| (x + 10 * y) as f32;
        assert_eq!(bilinear(read, 4, 4, [1.5, 2.5]), 21.0);
        assert!((bilinear(read, 4, 4, [2.0, 2.5]) - 21.5).abs() < 1e-6);
        assert!((bilinear(read, 4, 4, [1.5, 3.0]) - 26.0).abs() < 1e-6);
        // Past the edge it clamps.
        assert_eq!(bilinear(read, 4, 4, [-3.0, 0.5]), 0.0);
        assert_eq!(bilinear(read, 4, 4, [9.0, 3.5]), 33.0);
    }

    #[test]
    fn the_shader_draws_the_lens_fringe_as_this_module_works_out() {
        let Some((device, queue)) = device() else {
            eprintln!("no adapter: skipped");
            return;
        };
        let (w, h) = (48u32, 16u32);
        let pic = picture(w, h);
        for p in [
            Params {
                chromatic: 1.0,
                ..Params::ORIGINAL
            },
            Params {
                chromatic: 0.7,
                sharpen: 0.5,
                saturation: 1.2,
                ..Params::ORIGINAL
            },
        ] {
            let got = run(&device, &queue, w, h, p);
            for y in 0..h {
                for x in 0..w {
                    let i = (y * w + x) as usize;
                    let sharp = [0, 1, 2]
                        .map(|c| reference_lens(&pic, w, h, x, y, c, p.sharpen, p.chromatic));
                    let want = film(grade(sharp, &p), &p, (x, y), (w, h), FRAME);
                    for c in 0..3 {
                        let g = f32::from(got[i][c]);
                        assert!(
                            (g - want[c] * 255.0).abs() <= 1.0,
                            "({x}, {y}) channel {c} with {p:?}: {g} against {}",
                            want[c] * 255.0
                        );
                    }
                }
            }
        }
    }
}
