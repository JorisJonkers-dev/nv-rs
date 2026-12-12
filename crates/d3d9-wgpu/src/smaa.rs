// SPDX-License-Identifier: GPL-3.0-only
//! SMAA 1x on the finished frame at `Present` (the fork's graphics setting `post.smaa`, nv-rs#615).
//! **Not 1:1 with FalloutNV.exe**: the game has no such step; `off` (the original) leaves it out and
//! the frame shown is the game's.
//!
//! **Where.** First of the port's picture steps, in the pass slot before the interface
//! ([`crate::pass_slots`]: after the game's image space, before its HUD and menus), else at
//! `Present`; before the picture steps ([`crate::present_fx`]) and the dithered last step
//! ([`crate::dither`]).
//!
//! **What.** A port to WGSL of SMAA by Jimenez, Echevarria, Sousa and Gutierrez (iryoku/smaa,
//! `SMAA.hlsl`, MIT licence; the notice is below), its three passes as written there: luma edge
//! detection with local contrast adaptation, the blending weights from the orthogonal searches
//! and the precomputed area texture (with corner rounding at `high` and `ultra`), and the
//! neighbourhood blending. The quality levels are SMAA's presets (threshold, search steps,
//! corners) without its diagonal detection, which is not ported: diagonal steps are smoothed as
//! orthogonal ones, as SMAA's own `low` and `medium` presets do. The two lookup textures are not
//! shipped as data: they are made here at the first use by the same rules as iryoku's generator
//! scripts (`AreaTex.py`, the orthogonal part for SMAA 1x, and `SearchTex.py`), and a test checks
//! them byte for byte against iryoku's textures ([`area_texture`], [`search_texture`]).
//!
//! ```text
//! Copyright (C) 2013 Jorge Jimenez (jorge@iryoku.com)
//! Copyright (C) 2013 Jose I. Echevarria (joseignacioechevarria@gmail.com)
//! Copyright (C) 2013 Belen Masia (bmasia@unizar.es)
//! Copyright (C) 2013 Fernando Navarro (fernandn@microsoft.com)
//! Copyright (C) 2013 Diego Gutierrez (diegog@unizar.es)
//!
//! Permission is hereby granted, free of charge, to any person obtaining a copy
//! this software and associated documentation files (the "Software"), to deal in
//! the Software without restriction, including without limitation the rights to
//! use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of
//! the Software, and to permit persons to whom the Software is furnished to do so,
//! subject to the following conditions:
//!
//! The above copyright notice and this permission notice shall be included in all
//! copies or substantial portions of the Software. As clarification, there is no
//! requirement that the copyright notice and permission be included in binary
//! distributions of the Software.
//!
//! THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
//! IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS
//! FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
//! COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER
//! IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN
//! CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
//! ```

use std::sync::atomic::{AtomicU8, Ordering};

/// SMAA's quality presets (`SMAA_PRESET_*`), without diagonal detection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    /// The game's frame: no step.
    Off,
    /// Threshold 0.15, 4 search steps, no corner rounding.
    Low,
    /// Threshold 0.1, 8 search steps, no corner rounding.
    Medium,
    /// Threshold 0.1, 16 search steps, corner rounding 25%.
    High,
    /// Threshold 0.05, 32 search steps, corner rounding 25%.
    Ultra,
}

impl Quality {
    /// The setting's choice (`off`, `low`, `medium`, `high`, `ultra`); `None` for another word.
    pub fn parse(s: &str) -> Option<Quality> {
        Some(match s {
            "off" => Quality::Off,
            "low" => Quality::Low,
            "medium" => Quality::Medium,
            "high" => Quality::High,
            "ultra" => Quality::Ultra,
            _ => return None,
        })
    }

    /// The preset's edge threshold, search steps and corner rounding (`None`: no corner step).
    pub fn preset(self) -> Option<(f32, u32, Option<f32>)> {
        match self {
            Quality::Off => None,
            Quality::Low => Some((0.15, 4, None)),
            Quality::Medium => Some((0.1, 8, None)),
            Quality::High => Some((0.1, 16, Some(0.25))),
            Quality::Ultra => Some((0.05, 32, Some(0.25))),
        }
    }

    fn index(self) -> u8 {
        match self {
            Quality::Off => 0,
            Quality::Low => 1,
            Quality::Medium => 2,
            Quality::High => 3,
            Quality::Ultra => 4,
        }
    }
}

static QUALITY: AtomicU8 = AtomicU8::new(0);

/// Sets the quality from the next frame on (the host at start and the F10 panel, live).
pub fn set(q: Quality) {
    QUALITY.store(q.index(), Ordering::Relaxed);
}

/// SMAA as a pass of the effect chain ([`crate::effect_chain`]): before the interface, on the
/// game's own pixels (the picture steps run after it), wanted while `post.smaa` is not off.
pub static SPEC: crate::effect_chain::Spec = crate::effect_chain::Spec {
    name: "smaa",
    slot: crate::pass_slots::Slot::BeforeInterface,
    reads: &[crate::effect_chain::Input::Colour],
    after: &[],
    before: &[],
    exclusive: false,
    wanted: || get() != Quality::Off,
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
            .get_or_insert_with(|| Step::new(f.device, f.queue, f.format));
        step.draw(f.device, f.encoder, source, f.size, f.format, get())
    }

    fn release(&mut self) {
        self.step = None;
    }
}

/// The quality now.
pub fn get() -> Quality {
    match QUALITY.load(Ordering::Relaxed) {
        1 => Quality::Low,
        2 => Quality::Medium,
        3 => Quality::High,
        4 => Quality::Ultra,
        _ => Quality::Off,
    }
}

/// The area texture's side for SMAA 1x: 5 edge values by 16 distances (`SMAA_AREATEX_MAX_DISTANCE`).
pub const AREA_SIZE: u32 = 80;
const AREA_DISTANCE: usize = 16;
const SMOOTH_MAX_DISTANCE: f64 = 32.0;
/// The crossing edges `(e1, e2)` of each of the 16 orthogonal patterns, in fourths (`edgesortho`).
const EDGES_ORTHO: [(usize, usize); 16] = [
    (0, 0),
    (3, 0),
    (0, 3),
    (3, 3),
    (1, 0),
    (4, 0),
    (1, 3),
    (4, 3),
    (0, 1),
    (3, 1),
    (0, 4),
    (3, 4),
    (1, 1),
    (4, 1),
    (1, 4),
    (4, 4),
];

/// The area under the line from `p1` to `p2` over the pixel at `x`, split into the parts below and
/// above the edge (`areaortho`'s inner `area`).
fn area_line(p1: (f64, f64), p2: (f64, f64), x: f64) -> (f64, f64) {
    let d = (p2.0 - p1.0, p2.1 - p1.1);
    let x1 = x;
    let x2 = x + 1.0;
    let y1 = p1.1 + d.1 * (x1 - p1.0) / d.0;
    let y2 = p1.1 + d.1 * (x2 - p1.0) / d.0;
    let inside = (x1 >= p1.0 && x1 < p2.0) || (x2 > p1.0 && x2 <= p2.0);
    if !inside {
        return (0.0, 0.0);
    }
    let trapezoid = 1f64.copysign(y1) == 1f64.copysign(y2) || y1.abs() < 1e-4 || y2.abs() < 1e-4;
    if trapezoid {
        let a = (y1 + y2) / 2.0;
        return if a < 0.0 {
            (a.abs(), 0.0)
        } else {
            (0.0, a.abs())
        };
    }
    // Two triangles, split where the line crosses the edge.
    let xc = -p1.1 * d.0 / d.1 + p1.0;
    let frac = xc.fract();
    let a1 = if xc > p1.0 { y1 * frac / 2.0 } else { 0.0 };
    let a2 = if xc < p2.0 {
        y2 * (1.0 - frac) / 2.0
    } else {
        0.0
    };
    let a = if a1.abs() > a2.abs() { a1 } else { -a2 };
    if a < 0.0 {
        (a1.abs(), a2.abs())
    } else {
        (a2.abs(), a1.abs())
    }
}

/// `smootharea`: short lines take the square root's softer area, long ones the true one.
fn smooth(d: f64, a1: (f64, f64), a2: (f64, f64)) -> ((f64, f64), (f64, f64)) {
    let b = |a: (f64, f64)| ((a.0 * 2.0).sqrt() * 0.5, (a.1 * 2.0).sqrt() * 0.5);
    let (b1, b2) = (b(a1), b(a2));
    let p = (d / SMOOTH_MAX_DISTANCE).clamp(0.0, 1.0);
    let lerp = |b: (f64, f64), a: (f64, f64)| (b.0 + (a.0 - b.0) * p, b.1 + (a.1 - b.1) * p);
    (lerp(b1, a1), lerp(b2, a2))
}

/// The two areas of orthogonal pattern `pattern` at distances `left` and `right` (`areaortho` with
/// the subsample offset 0 of SMAA 1x).
pub fn area_ortho(pattern: usize, left: f64, right: f64) -> (f64, f64) {
    let d = left + right + 1.0;
    let o1 = 0.5;
    let o2 = -0.5;
    let half = (d / 2.0, 0.0);
    let sum = |a: (f64, f64), b: (f64, f64)| (a.0 + b.0, a.1 + b.1);
    match pattern {
        1 if left <= right => area_line((0.0, o2), half, left),
        2 if left >= right => area_line(half, (d, o2), left),
        3 => {
            let (a1, a2) = smooth(
                d,
                area_line((0.0, o2), half, left),
                area_line(half, (d, o2), left),
            );
            sum(a1, a2)
        }
        4 if left <= right => area_line((0.0, o1), half, left),
        6 | 7 | 14 => area_line((0.0, o1), (d, o2), left),
        8 if left >= right => area_line(half, (d, o1), left),
        9 | 11 | 13 => area_line((0.0, o2), (d, o1), left),
        12 => {
            let (a1, a2) = smooth(
                d,
                area_line((0.0, o1), half, left),
                area_line(half, (d, o1), left),
            );
            sum(a1, a2)
        }
        _ => (0.0, 0.0),
    }
}

/// The area texture of SMAA 1x (`AREA_SIZE` square, two bytes a texel: the areas below and above),
/// laid out as iryoku's `AreaTex` holds its subsample 0: pattern `(e1, e2)` at `16 * (e1, e2)`,
/// the distances compressed quadratically (texel `(l, r)` holds the distances `l^2`, `r^2`).
pub fn area_texture() -> Vec<u8> {
    let side = AREA_SIZE as usize;
    let mut out = vec![0u8; side * side * 2];
    for (pattern, &(e1, e2)) in EDGES_ORTHO.iter().enumerate() {
        for left in 0..AREA_DISTANCE {
            for right in 0..AREA_DISTANCE {
                let (a, b) = area_ortho(pattern, (left * left) as f64, (right * right) as f64);
                let x = e1 * AREA_DISTANCE + left;
                let y = e2 * AREA_DISTANCE + right;
                out[(y * side + x) * 2] = (255.0 * a) as u8;
                out[(y * side + x) * 2 + 1] = (255.0 * b) as u8;
            }
        }
    }
    out
}

/// The search texture's size (`SMAA_SEARCHTEX_PACKED_SIZE`).
pub const SEARCH_SIZE: (u32, u32) = (64, 16);

/// The search texture (`SEARCH_SIZE`, one byte a texel), made as iryoku's `SearchTex.py` makes it:
/// for each bilinear fetch of four edges, how many pixels the search's last step overshot (0, 1 or
/// 2, times 127), the left search in the left half and the right search in the right.
pub fn search_texture() -> Vec<u8> {
    // The bilinear value of four edges fetched at the search's offsets, as the script keys them.
    let bilinear = |e: [u8; 4]| {
        let lerp = |a: f64, b: f64, p: f64| a + (b - a) * p;
        let a = lerp(f64::from(e[0]), f64::from(e[1]), 1.0 - 0.25);
        let b = lerp(f64::from(e[2]), f64::from(e[3]), 1.0 - 0.25);
        lerp(a, b, 1.0 - 0.125)
    };
    let edges = |v: f64| {
        (0..16u8)
            .map(|i| [i >> 3 & 1, i >> 2 & 1, i >> 1 & 1, i & 1])
            .find(|e| bilinear(*e) == v)
    };
    let delta_left = |left: [u8; 4], top: [u8; 4]| {
        let mut d = 0;
        if top[3] == 1 {
            d += 1;
        }
        if d == 1 && top[2] == 1 && left[1] != 1 && left[3] != 1 {
            d += 1;
        }
        d
    };
    let delta_right = |left: [u8; 4], top: [u8; 4]| {
        let mut d = 0;
        if top[3] == 1 && left[1] != 1 && left[3] != 1 {
            d += 1;
        }
        if d == 1 && top[2] == 1 && left[0] != 1 && left[2] != 1 {
            d += 1;
        }
        d
    };
    let mut image = vec![0u8; 66 * 33];
    for x in 0..33usize {
        for y in 0..33usize {
            let (Some(l), Some(t)) = (edges(0.03125 * x as f64), edges(0.03125 * y as f64)) else {
                continue;
            };
            image[y * 66 + x] = 127 * delta_left(l, t);
            image[y * 66 + 33 + x] = 127 * delta_right(l, t);
        }
    }
    // Cropped to rows 17..33 and columns 0..64, then flipped top to bottom.
    let (w, h) = (SEARCH_SIZE.0 as usize, SEARCH_SIZE.1 as usize);
    let mut out = vec![0u8; w * h];
    for row in 0..h {
        let from = 32 - row;
        out[row * w..(row + 1) * w].copy_from_slice(&image[from * 66..from * 66 + w]);
    }
    out
}

/// The luma SMAA's edge detection compares (Rec. 709 weights on the display values).
pub fn luma(rgb: [f32; 3]) -> f32 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

/// SMAA's luma edge detection at one pixel (`SMAALumaEdgeDetectionPS`): `read(dx, dy)` is the luma
/// of the neighbour at that offset (the frame's edges clamped). Returns the left and top edges, each
/// 0 or 1.
pub fn edges(read: impl Fn(i32, i32) -> f32, threshold: f32) -> [f32; 2] {
    let l = read(0, 0);
    let (left, top) = (read(-1, 0), read(0, -1));
    let delta = [(l - left).abs(), (l - top).abs()];
    let mut e = delta.map(|d| if d >= threshold { 1.0 } else { 0.0 });
    if e == [0.0, 0.0] {
        return e;
    }
    let (right, bottom) = (read(1, 0), read(0, 1));
    let mut max = [
        delta[0].max((l - right).abs()),
        delta[1].max((l - bottom).abs()),
    ];
    let (ll, tt) = (read(-2, 0), read(0, -2));
    max = [max[0].max((left - ll).abs()), max[1].max((top - tt).abs())];
    let last = max[0].max(max[1]);
    for i in 0..2 {
        if 2.0 * delta[i] < last {
            e[i] = 0.0;
        }
    }
    e
}

/// The three passes, from `SMAA.hlsl`'s pixel shaders (SMAA 1x, no diagonal detection). Each pass
/// is a full-screen triangle; `@builtin(position)` is the pixel's middle, so `tc` is SMAA's texcoord.
pub(crate) const SHADER: &str = "
struct M { rt: vec4<f32>, threshold: f32, steps: f32, corner: f32, pad: f32 }
@group(0) @binding(0) var color_t: texture_2d<f32>;
@group(0) @binding(1) var edges_t: texture_2d<f32>;
@group(0) @binding(2) var area_t: texture_2d<f32>;
@group(0) @binding(3) var search_t: texture_2d<f32>;
@group(0) @binding(4) var blend_t: texture_2d<f32>;
@group(0) @binding(5) var lin: sampler;
@group(0) @binding(7) var<uniform> m: M;

@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

fn luma_at(q: vec2<i32>) -> f32 {
    let size = vec2<i32>(textureDimensions(color_t));
    let c = clamp(q, vec2<i32>(0), size - 1);
    return dot(textureLoad(color_t, c, 0).rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
}

// SMAALumaEdgeDetectionPS.
@fragment fn edges(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let q = vec2<i32>(pos.xy);
    let l = luma_at(q);
    let left = luma_at(q + vec2<i32>(-1, 0));
    let top = luma_at(q + vec2<i32>(0, -1));
    let delta = abs(l - vec2<f32>(left, top));
    var e = step(vec2<f32>(m.threshold), delta);
    if (e.x + e.y == 0.0) {
        discard;
    }
    let right = luma_at(q + vec2<i32>(1, 0));
    let bottom = luma_at(q + vec2<i32>(0, 1));
    var mx = max(delta, abs(l - vec2<f32>(right, bottom)));
    let ll = luma_at(q + vec2<i32>(-2, 0));
    let tt = luma_at(q + vec2<i32>(0, -2));
    mx = max(mx, abs(vec2<f32>(left, top) - vec2<f32>(ll, tt)));
    let last = max(mx.x, mx.y);
    e = e * step(vec2<f32>(last), 2.0 * delta);
    return vec4<f32>(e, 0.0, 0.0);
}

fn edge(tc: vec2<f32>) -> vec2<f32> {
    return textureSampleLevel(edges_t, lin, tc, 0.0).rg;
}

// SMAASearchLength: the search texture is packed (64 x 16) and flipped.
fn search_length(e: vec2<f32>, offset: f32) -> f32 {
    var scale = vec2<f32>(66.0, 33.0) * vec2<f32>(0.5, -1.0);
    var bias = vec2<f32>(66.0, 33.0) * vec2<f32>(offset, 1.0);
    scale = scale + vec2<f32>(-1.0, 1.0);
    bias = bias + vec2<f32>(0.5, -0.5);
    scale = scale / vec2<f32>(64.0, 16.0);
    bias = bias / vec2<f32>(64.0, 16.0);
    return textureSampleLevel(search_t, lin, scale * e + bias, 0.0).r;
}

fn search_x_left(start: vec2<f32>, end: f32) -> f32 {
    var tc = start;
    var e = vec2<f32>(0.0, 1.0);
    loop {
        if (!(tc.x > end && e.g > 0.8281 && e.r == 0.0)) { break; }
        e = edge(tc);
        tc = tc - vec2<f32>(2.0, 0.0) * m.rt.xy;
    }
    let off = -(255.0 / 127.0) * search_length(e, 0.0) + 3.25;
    return m.rt.x * off + tc.x;
}

fn search_x_right(start: vec2<f32>, end: f32) -> f32 {
    var tc = start;
    var e = vec2<f32>(0.0, 1.0);
    loop {
        if (!(tc.x < end && e.g > 0.8281 && e.r == 0.0)) { break; }
        e = edge(tc);
        tc = tc + vec2<f32>(2.0, 0.0) * m.rt.xy;
    }
    let off = -(255.0 / 127.0) * search_length(e, 0.5) + 3.25;
    return -m.rt.x * off + tc.x;
}

fn search_y_up(start: vec2<f32>, end: f32) -> f32 {
    var tc = start;
    var e = vec2<f32>(1.0, 0.0);
    loop {
        if (!(tc.y > end && e.r > 0.8281 && e.g == 0.0)) { break; }
        e = edge(tc);
        tc = tc - vec2<f32>(0.0, 2.0) * m.rt.xy;
    }
    let off = -(255.0 / 127.0) * search_length(e.gr, 0.0) + 3.25;
    return m.rt.y * off + tc.y;
}

fn search_y_down(start: vec2<f32>, end: f32) -> f32 {
    var tc = start;
    var e = vec2<f32>(1.0, 0.0);
    loop {
        if (!(tc.y < end && e.r > 0.8281 && e.g == 0.0)) { break; }
        e = edge(tc);
        tc = tc + vec2<f32>(0.0, 2.0) * m.rt.xy;
    }
    let off = -(255.0 / 127.0) * search_length(e.gr, 0.5) + 3.25;
    return -m.rt.y * off + tc.y;
}

// SMAAArea on the 80 x 80 area texture of subsample 0 (iryoku's texture's top-left corner).
fn area(dist: vec2<f32>, e1: f32, e2: f32) -> vec2<f32> {
    let tc = 16.0 * round(4.0 * vec2<f32>(e1, e2)) + dist;
    return textureSampleLevel(area_t, lin, (tc + 0.5) / 80.0, 0.0).rg;
}

fn corner_h(w: vec2<f32>, tc: vec4<f32>, d: vec2<f32>) -> vec2<f32> {
    if (m.corner < 0.0) { return w; }
    let lr = step(d.xy, d.yx);
    let rounding = (1.0 - m.corner) * lr / (lr.x + lr.y);
    var f = vec2<f32>(1.0);
    f.x = f.x - rounding.x * textureSampleLevel(edges_t, lin, tc.xy, 0.0, vec2<i32>(0, 1)).r;
    f.x = f.x - rounding.y * textureSampleLevel(edges_t, lin, tc.zw, 0.0, vec2<i32>(1, 1)).r;
    f.y = f.y - rounding.x * textureSampleLevel(edges_t, lin, tc.xy, 0.0, vec2<i32>(0, -2)).r;
    f.y = f.y - rounding.y * textureSampleLevel(edges_t, lin, tc.zw, 0.0, vec2<i32>(1, -2)).r;
    return w * clamp(f, vec2<f32>(0.0), vec2<f32>(1.0));
}

fn corner_v(w: vec2<f32>, tc: vec4<f32>, d: vec2<f32>) -> vec2<f32> {
    if (m.corner < 0.0) { return w; }
    let lr = step(d.xy, d.yx);
    let rounding = (1.0 - m.corner) * lr / (lr.x + lr.y);
    var f = vec2<f32>(1.0);
    f.x = f.x - rounding.x * textureSampleLevel(edges_t, lin, tc.xy, 0.0, vec2<i32>(1, 0)).g;
    f.x = f.x - rounding.y * textureSampleLevel(edges_t, lin, tc.zw, 0.0, vec2<i32>(1, 1)).g;
    f.y = f.y - rounding.x * textureSampleLevel(edges_t, lin, tc.xy, 0.0, vec2<i32>(-2, 0)).g;
    f.y = f.y - rounding.y * textureSampleLevel(edges_t, lin, tc.zw, 0.0, vec2<i32>(-2, 1)).g;
    return w * clamp(f, vec2<f32>(0.0), vec2<f32>(1.0));
}

// SMAABlendingWeightCalculationPS (SMAA 1x: subsample indices 0).
@fragment fn weights(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let tc = pos.xy * m.rt.xy;
    let pix = pos.xy;
    let o0 = m.rt.xyxy * vec4<f32>(-0.25, -0.125, 1.25, -0.125) + tc.xyxy;
    let o1 = m.rt.xyxy * vec4<f32>(-0.125, -0.25, -0.125, 1.25) + tc.xyxy;
    let o2 = m.rt.xxyy * vec4<f32>(-2.0, 2.0, -2.0, 2.0) * m.steps + vec4<f32>(o0.xz, o1.yw);
    var w = vec4<f32>(0.0);
    let e = edge(tc);
    if (e.g > 0.0) {
        let x = search_x_left(o0.xy, o2.x);
        let y = o1.y;
        let e1 = textureSampleLevel(edges_t, lin, vec2<f32>(x, y), 0.0).r;
        let z = search_x_right(o0.zw, o2.y);
        let d = abs(round(m.rt.zz * vec2<f32>(x, z) - pix.xx));
        let e2 = textureSampleLevel(edges_t, lin, vec2<f32>(z, y), 0.0, vec2<i32>(1, 0)).r;
        let a = corner_h(area(sqrt(d), e1, e2), vec4<f32>(x, tc.y, z, tc.y), d);
        w.r = a.x;
        w.g = a.y;
    }
    if (e.r > 0.0) {
        let y = search_y_up(o1.xy, o2.z);
        let x = o0.x;
        let e1 = textureSampleLevel(edges_t, lin, vec2<f32>(x, y), 0.0).g;
        let z = search_y_down(o1.zw, o2.w);
        let d = abs(round(m.rt.ww * vec2<f32>(y, z) - pix.yy));
        let e2 = textureSampleLevel(edges_t, lin, vec2<f32>(x, z), 0.0, vec2<i32>(0, 1)).g;
        let a = corner_v(area(sqrt(d), e1, e2), vec4<f32>(tc.x, y, tc.x, z), d);
        w.b = a.x;
        w.a = a.y;
    }
    return w;
}

// SMAANeighborhoodBlendingPS.
@fragment fn blend(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let tc = pos.xy * m.rt.xy;
    let off = m.rt.xyxy * vec4<f32>(1.0, 0.0, 0.0, 1.0) + tc.xyxy;
    let here = textureSampleLevel(blend_t, lin, tc, 0.0);
    let a = vec4<f32>(
        textureSampleLevel(blend_t, lin, off.xy, 0.0).a,
        textureSampleLevel(blend_t, lin, off.zw, 0.0).g,
        here.z,
        here.x,
    );
    if (dot(a, vec4<f32>(1.0)) < 1e-5) {
        return textureSampleLevel(color_t, lin, tc, 0.0);
    }
    let h = max(a.x, a.z) > max(a.y, a.w);
    var bo = vec4<f32>(0.0, a.y, 0.0, a.w);
    var bw = a.yw;
    if (h) {
        bo = vec4<f32>(a.x, 0.0, a.z, 0.0);
        bw = a.xz;
    }
    bw = bw / dot(bw, vec2<f32>(1.0));
    let bc = bo * vec4<f32>(m.rt.xy, -m.rt.xy) + tc.xyxy;
    return bw.x * textureSampleLevel(color_t, lin, bc.xy, 0.0)
        + bw.y * textureSampleLevel(color_t, lin, bc.zw, 0.0);
}
";

fn pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    entry: &str,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("smaa"),
        layout: None,
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(entry),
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

fn texture(
    device: &wgpu::Device,
    label: &str,
    size: (u32, u32),
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> (wgpu::Texture, wgpu::TextureView) {
    let t = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    });
    let v = t.create_view(&Default::default());
    (t, v)
}

/// The frame-sized targets: the edges, the weights and the result.
struct Targets {
    size: (u32, u32),
    format: wgpu::TextureFormat,
    edges: (wgpu::Texture, wgpu::TextureView),
    weights: (wgpu::Texture, wgpu::TextureView),
    out: (wgpu::Texture, wgpu::TextureView),
}

/// The step's objects in the device, made at its first use: the three pipelines (the last for the
/// frame's format), the lookup textures, the sampler, and the targets (again when the frame's size
/// or format changes).
pub(crate) struct Step {
    module: wgpu::ShaderModule,
    edges: wgpu::RenderPipeline,
    weights: wgpu::RenderPipeline,
    blend: (wgpu::TextureFormat, wgpu::RenderPipeline),
    area: wgpu::TextureView,
    search: wgpu::TextureView,
    sampler: wgpu::Sampler,
    targets: Option<Targets>,
}

impl Step {
    pub(crate) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
    ) -> Step {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("smaa"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let edges = pipeline(device, &module, "edges", wgpu::TextureFormat::Rg8Unorm);
        let weights = pipeline(device, &module, "weights", wgpu::TextureFormat::Rgba8Unorm);
        let blend = (format, pipeline(device, &module, "blend", format));
        let upload = |label: &str, size: (u32, u32), format, bytes: &[u8], texel: u32| {
            let (t, v) = texture(
                device,
                label,
                size,
                format,
                wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            );
            queue.write_texture(
                t.as_image_copy(),
                bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(size.0 * texel),
                    rows_per_image: Some(size.1),
                },
                wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
            );
            v
        };
        let area = upload(
            "smaa area",
            (AREA_SIZE, AREA_SIZE),
            wgpu::TextureFormat::Rg8Unorm,
            &area_texture(),
            2,
        );
        let search = upload(
            "smaa search",
            SEARCH_SIZE,
            wgpu::TextureFormat::R8Unorm,
            &search_texture(),
            1,
        );
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("smaa"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Step {
            module,
            edges,
            weights,
            blend,
            area,
            search,
            sampler,
            targets: None,
        }
    }

    /// The frame `source` (of `size`, `format`) smoothed at quality `q`: the three passes recorded
    /// into `encoder`; the result (made or reused) is returned. `q` is never [`Quality::Off`].
    pub(crate) fn draw(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        source: &wgpu::TextureView,
        size: (u32, u32),
        format: wgpu::TextureFormat,
        q: Quality,
    ) -> (wgpu::Texture, wgpu::TextureView) {
        let (threshold, steps, corner) = q.preset().unwrap_or((0.1, 8, None));
        if self.blend.0 != format {
            self.blend = (format, pipeline(device, &self.module, "blend", format));
        }
        if self
            .targets
            .as_ref()
            .is_none_or(|t| t.size != size || t.format != format)
        {
            let frame =
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
            self.targets = Some(Targets {
                size,
                format,
                edges: texture(
                    device,
                    "smaa edges",
                    size,
                    wgpu::TextureFormat::Rg8Unorm,
                    // Read back by the tests.
                    frame | wgpu::TextureUsages::COPY_SRC,
                ),
                weights: texture(
                    device,
                    "smaa weights",
                    size,
                    wgpu::TextureFormat::Rgba8Unorm,
                    frame,
                ),
                out: texture(
                    device,
                    "smaa frame",
                    size,
                    format,
                    frame | wgpu::TextureUsages::COPY_SRC,
                ),
            });
        }
        let t = self.targets.as_ref().expect("made above");
        let mut values = Vec::with_capacity(32);
        for v in [
            1.0 / size.0 as f32,
            1.0 / size.1 as f32,
            size.0 as f32,
            size.1 as f32,
            threshold,
            steps as f32,
            corner.unwrap_or(-1.0),
            0.0,
        ] {
            values.extend_from_slice(&v.to_le_bytes());
        }
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("smaa values"),
            size: values.len() as u64,
            usage: wgpu::BufferUsages::UNIFORM,
            mapped_at_creation: true,
        });
        if let Ok(mut mapped) = uniform.slice(..).get_mapped_range_mut() {
            mapped.copy_from_slice(&values);
        }
        uniform.unmap();
        let group = |pipeline: &wgpu::RenderPipeline, entries: &[(u32, wgpu::BindingResource)]| {
            let entries: Vec<wgpu::BindGroupEntry> = entries
                .iter()
                .map(|(binding, resource)| wgpu::BindGroupEntry {
                    binding: *binding,
                    resource: resource.clone(),
                })
                .collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("smaa"),
                layout: &pipeline.get_bind_group_layout(0),
                entries: &entries,
            })
        };
        let passes = [
            (
                &self.edges,
                group(
                    &self.edges,
                    &[
                        (0, wgpu::BindingResource::TextureView(source)),
                        (7, uniform.as_entire_binding()),
                    ],
                ),
                &t.edges.1,
            ),
            (
                &self.weights,
                group(
                    &self.weights,
                    &[
                        (1, wgpu::BindingResource::TextureView(&t.edges.1)),
                        (2, wgpu::BindingResource::TextureView(&self.area)),
                        (3, wgpu::BindingResource::TextureView(&self.search)),
                        (5, wgpu::BindingResource::Sampler(&self.sampler)),
                        (7, uniform.as_entire_binding()),
                    ],
                ),
                &t.weights.1,
            ),
            (
                &self.blend.1,
                group(
                    &self.blend.1,
                    &[
                        (0, wgpu::BindingResource::TextureView(source)),
                        (4, wgpu::BindingResource::TextureView(&t.weights.1)),
                        (5, wgpu::BindingResource::Sampler(&self.sampler)),
                        (7, uniform.as_entire_binding()),
                    ],
                ),
                &t.out.1,
            ),
        ];
        for (pipeline, group, target) in &passes {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("smaa"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
        t.out.clone()
    }

    /// The edges texture of the last draw (tests read it back).
    #[cfg(test)]
    fn edges_texture(&self) -> Option<&wgpu::Texture> {
        self.targets.as_ref().map(|t| &t.edges.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// FNV-1a (64 bits) of `bytes`.
    fn fnv(bytes: &[u8]) -> u64 {
        bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        })
    }

    /// The area texture is iryoku's `AreaTex` (`Textures/AreaTex.h`), its subsample-0 orthogonal
    /// corner: the 80 x 80 texels at its top left, whose FNV-1a was taken from that file.
    #[test]
    fn the_area_texture_is_iryoku_s() {
        let t = area_texture();
        assert_eq!(t.len(), 80 * 80 * 2);
        assert_eq!(fnv(&t), 0x0555_c846_761f_4b59);
        // Pattern 0 (no crossing edges) has no area anywhere.
        assert!((0..16).all(|y| (0..16).all(|x| t[(y * 80 + x) * 2] == 0)));
    }

    /// The search texture is iryoku's `SearchTex` (`Textures/SearchTex.h`, 64 x 16, FNV-1a taken
    /// from that file), and holds only 0, 1 and 2 steps (times 127).
    #[test]
    fn the_search_texture_is_iryoku_s() {
        let t = search_texture();
        assert_eq!(t.len(), 64 * 16);
        assert_eq!(fnv(&t), 0x21c1_fcf0_aa63_1065);
        assert!(t.iter().all(|&v| v == 0 || v == 127 || v == 254));
    }

    #[test]
    fn a_long_line_splits_its_area_where_it_crosses_the_edge() {
        // Pattern 7: the line from half a pixel above the edge at the left end to half below at
        // the right, 4 pixels on each side (d = 9): the middle pixel is split at x = 4.5 into two
        // triangles of 1/72 each.
        let (a, b) = area_ortho(7, 4.0, 4.0);
        assert!(
            (a - 1.0 / 72.0).abs() < 1e-9 && (b - 1.0 / 72.0).abs() < 1e-9,
            "{a} {b}"
        );
        assert_eq!(area_ortho(0, 3.0, 5.0), (0.0, 0.0));
        assert_eq!(area_ortho(1, 5.0, 3.0), (0.0, 0.0));
    }

    #[test]
    fn edges_are_found_only_over_the_threshold_and_against_local_contrast() {
        let flat = |_: i32, _: i32| 0.5;
        assert_eq!(edges(flat, 0.1), [0.0, 0.0]);
        // A step on the left of 0.3: an edge at 0.1, none at 0.4.
        let step = |dx: i32, _: i32| if dx < 0 { 0.2 } else { 0.5 };
        assert_eq!(edges(step, 0.1), [1.0, 0.0]);
        assert_eq!(edges(step, 0.4), [0.0, 0.0]);
        // A weak edge next to a strong one (over twice as strong) is dropped.
        let strong = |dx: i32, _: i32| match dx {
            -2 => 1.0,
            -1 => 0.0,
            _ => 0.15,
        };
        assert_eq!(edges(strong, 0.1), [0.0, 0.0]);
    }

    #[test]
    fn the_quality_names_its_preset() {
        assert_eq!(Quality::parse("off"), Some(Quality::Off));
        assert_eq!(Quality::parse("ultra"), Some(Quality::Ultra));
        assert_eq!(Quality::parse("x"), None);
        assert_eq!(Quality::Off.preset(), None);
        assert_eq!(Quality::Low.preset(), Some((0.15, 4, None)));
        assert_eq!(Quality::High.preset(), Some((0.1, 16, Some(0.25))));
        for q in [
            Quality::Off,
            Quality::Low,
            Quality::Medium,
            Quality::High,
            Quality::Ultra,
        ] {
            set(q);
            assert_eq!(get(), q);
        }
        set(Quality::Off);
    }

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

    /// Reads `texture` (`w` x `h`, `bpp` bytes a texel) back as rows of bytes.
    fn read(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: wgpu::CommandEncoder,
        texture: &wgpu::Texture,
        bpp: u32,
    ) -> Vec<Vec<u8>> {
        let mut encoder = encoder;
        let (w, h) = (texture.width(), texture.height());
        let row = (w * bpp).div_ceil(256) * 256;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(h),
                },
            },
            texture.size(),
        );
        queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("the read-back");
        let data = buffer.slice(..).get_mapped_range().expect("mapped");
        (0..h)
            .map(|y| data[(y * row) as usize..(y * row + w * bpp) as usize].to_vec())
            .collect()
    }

    /// A synthetic picture (grey levels, B8G8R8A8): a dark shape whose upper edge rises one pixel
    /// every `run` pixels (a shallow staircase, as a far roof line draws without anti-aliasing),
    /// over a light ground, and a flat patch in the bottom rows.
    fn staircase(w: u32, h: u32, run: u32) -> Vec<u8> {
        let mut v = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let top = 8 + x / run;
                let g = if y >= h - 4 {
                    128
                } else if y >= top {
                    30
                } else {
                    220
                };
                v.extend_from_slice(&[g, g, g, 255]);
            }
        }
        v
    }

    /// Runs the step over `pic` at `q`: the frame and the edges.
    fn run(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pic: &[u8],
        (w, h): (u32, u32),
        q: Quality,
    ) -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
        let format = wgpu::TextureFormat::Bgra8Unorm;
        let (source, view) = texture(
            device,
            "source",
            (w, h),
            format,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );
        queue.write_texture(
            source.as_image_copy(),
            pic,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            source.size(),
        );
        let mut step = Step::new(device, queue, format);
        let mut encoder = device.create_command_encoder(&Default::default());
        let (out, _) = step.draw(device, &mut encoder, &view, (w, h), format, q);
        let frame = read(device, queue, encoder, &out, 4);
        let edges = read(
            device,
            queue,
            device.create_command_encoder(&Default::default()),
            step.edges_texture().expect("drawn"),
            2,
        );
        (frame, edges)
    }

    /// The edges pass on the GPU is [`edges`] on the same picture, texel for texel.
    #[test]
    fn the_shader_finds_the_edges_this_module_finds() {
        let Some((device, queue)) = device() else {
            eprintln!("no adapter: skipped");
            return;
        };
        let (w, h) = (64u32, 32u32);
        let pic = staircase(w, h, 8);
        let lum = |x: i32, y: i32| {
            let x = x.clamp(0, w as i32 - 1) as u32;
            let y = y.clamp(0, h as i32 - 1) as u32;
            let p = ((y * w + x) * 4) as usize;
            luma([pic[p + 2], pic[p + 1], pic[p]].map(|c| f32::from(c) / 255.0))
        };
        for q in [Quality::Low, Quality::Ultra] {
            let threshold = q.preset().unwrap().0;
            let (_, gpu) = run(&device, &queue, &pic, (w, h), q);
            for y in 0..h as i32 {
                for x in 0..w as i32 {
                    let want = edges(|dx, dy| lum(x + dx, y + dy), threshold);
                    let got = &gpu[y as usize][x as usize * 2..x as usize * 2 + 2];
                    assert_eq!(
                        [f32::from(got[0]) / 255.0, f32::from(got[1]) / 255.0],
                        want,
                        "{q:?} at {x},{y}"
                    );
                }
            }
        }
    }

    /// The staircase's steps are blended into a ramp along the edge; pixels away from it keep
    /// their bytes; every value stays between the two sides.
    #[test]
    fn the_shader_smooths_a_staircase_and_leaves_the_rest() {
        let Some((device, queue)) = device() else {
            eprintln!("no adapter: skipped");
            return;
        };
        let (w, h) = (64u32, 32u32);
        let pic = staircase(w, h, 8);
        for q in [Quality::Low, Quality::Medium, Quality::High, Quality::Ultra] {
            let (frame, _) = run(&device, &queue, &pic, (w, h), q);
            let mut blended = 0;
            for y in 0..h {
                for x in 0..w {
                    let p = (x * 4) as usize;
                    let got = frame[y as usize][p + 1];
                    let was = pic[((y * w + x) * 4 + 1) as usize];
                    let top = 8 + x / 8;
                    let near = y + 1 >= top && y <= top;
                    if !near && y < h - 5 {
                        assert_eq!(got, was, "{q:?} at {x},{y}: away from the edge");
                    }
                    assert!(
                        (30..=220).contains(&got) || y >= h - 4,
                        "{q:?} at {x},{y}: {got}"
                    );
                    if got != was {
                        blended += 1;
                        assert!(near, "{q:?} at {x},{y}: changed away from the edge");
                    }
                }
            }
            assert!(blended >= 16, "{q:?}: {blended} pixels blended");
            // The flat patch is the game's bytes.
            for y in h - 3..h {
                assert!(frame[y as usize]
                    .chunks(4)
                    .all(|c| c[0..3] == [128, 128, 128]));
            }
        }
    }

    /// A picture with no edge is the game's frame, byte for byte.
    #[test]
    fn a_picture_without_edges_is_left_as_it_is() {
        let Some((device, queue)) = device() else {
            eprintln!("no adapter: skipped");
            return;
        };
        let (w, h) = (32u32, 16u32);
        let pic: Vec<u8> = (0..w * h)
            .flat_map(|i| {
                let v = (i % w * 2) as u8;
                [v, v, v, 255]
            })
            .collect();
        let (frame, _) = run(&device, &queue, &pic, (w, h), Quality::Ultra);
        let flat: Vec<u8> = frame.concat();
        assert_eq!(flat, pic);
    }
}
