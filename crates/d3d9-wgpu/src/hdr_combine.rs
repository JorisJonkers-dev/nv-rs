// SPDX-License-Identifier: GPL-3.0-only
//! The HDR seam (docs/fork/GRAPHICS.md, "Pass slots"): the tone curve and the bloom's strength of
//! the game's HDR step. **Not 1:1 with FalloutNV.exe** while a value here is away from its
//! original; at the originals nothing is recorded and the game's own pass draws.
//!
//! The HDR step (`ImageSpaceEffectHDR::Render`, `00badb90`) ends with one pass that combines the
//! scene, the bloom and the adapted light into the chain's target and grades it: the pixel shader
//! `ISHDRBLENDINSHADERCIN.pso` (sub-effect 3), or `ISHDRBLENDINSHADERCINAM.pso` (sub-effect 4,
//! with the byte `012005a2`), read from the game's shader packages. With `Src0` (`s0`, the bloom:
//! the bright part stepped down and blurred, its alpha the light it was adapted to), `DestBlend`
//! (`s1`, the scene) and the constants `HDRParam` (`c1`), `BlurScale` (`c2`), `Cinematic`
//! (`c19`), `Tint` (`c20`), `Fade` (`c22`) and `UseAlphaMask` (`c23`), it works out, per pixel:
//!
//! - `m = max(bloom.a, c1.x)`; the colour `x = scene * (c1.x / m) + max(bloom * (0.5 / m), 0)`:
//!   the scene scaled down where the adapted light is above `c1.x`, and the bloom added;
//! - the grade: the luminance `l = dot(x, (0.299, 0.587, 0.114))`, saturation
//!   `s = lerp(l, x, c19.x)`, tint `s + c20.w * (l * c20.rgb - s)`, brightness and contrast
//!   `c19.z * (c19.w * t - c19.y) + c19.y`, fade `lerp(that, c22.rgb, c22.w)`;
//! - `CINAM` only: the scene at `t0` again, `d`; where its alpha is 0 the pixel is `d`, else
//!   `lerp(d, graded, c23.w)`;
//! - alpha `c2.z`.
//!
//! The game has no tone curve: `x` goes to the 8-bit target as it is and the target clips it at 1.
//! The port's two values go into that pass: the bloom term is multiplied by [`Params::bloom`], and
//! [`Params::curve`] maps `x` before the grade, in linear light: `x` holds display values, so it
//! goes through the sRGB curve to linear light, the tone curve, and back ([`tone`]). The platform records [`STATE`] around the pass
//! while a value is away from its original ([`wanted`]); the device then draws that pass itself
//! ([`SHADER`], the game's maths above with the two values) on the textures and constants the game
//! bound, and leaves the game's draw out ([`Device::hdr_combine`](crate::device)).

use std::sync::Mutex;

/// The port's word around the HDR step's last pass (a `SetTransform` of a number no Direct3D 9
/// transform has, as [`crate::pass_slots::BEFORE_INTERFACE_STATE`]): word 0 is 1 before the pass
/// and 0 after it, word 1 the byte `012005a2` (the `CINAM` shader) before it.
pub const STATE: u32 = u32::from_le_bytes(*b"NVHD");

/// The names the seam's two values carry in the settings' `owns` (`fork_gfx::Owns::Pass` at
/// `in_hdr_step`). The seam replaces one of the game's draws: it is no pass of the effect chain
/// ([`crate::effect_chain::REPLACED`]).
pub const PASSES: [&str; 2] = ["tone curve", "bloom strength"];

/// The tone curve applied to the HDR step's colour before its grade.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    /// The game's: none; the target clips at 1.
    Original,
    /// Khronos' PBR Neutral: the colours stay as they are up to 0.76, brighter ones are
    /// compressed toward white and lose a little colour.
    PbrNeutral,
    /// Narkowicz' fit of the ACES film curve: a toe in the dark tones and a soft shoulder.
    Aces,
    /// Reinhard's `x / (1 + x)` on each channel.
    Reinhard,
}

impl Curve {
    /// The settings' id of each choice (`post.tonemap`), in order.
    pub const IDS: [&'static str; 4] = ["game", "neutral", "aces", "reinhard"];

    /// The curve a setting's id names; an unknown id is the game's.
    pub fn parse(id: &str) -> Curve {
        match id {
            "neutral" => Curve::PbrNeutral,
            "aces" => Curve::Aces,
            "reinhard" => Curve::Reinhard,
            _ => Curve::Original,
        }
    }

    fn number(self) -> f32 {
        match self {
            Curve::Original => 0.0,
            Curve::PbrNeutral => 1.0,
            Curve::Aces => 2.0,
            Curve::Reinhard => 3.0,
        }
    }
}

/// The seam's values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    pub curve: Curve,
    /// The bloom's strength, a multiple of the game's (0 to 3).
    pub bloom: f32,
}

impl Params {
    pub const ORIGINAL: Params = Params {
        curve: Curve::Original,
        bloom: 1.0,
    };

    /// Whether the game's own pass is drawn as it is.
    pub fn is_original(&self) -> bool {
        self.curve == Curve::Original && self.bloom == 1.0
    }

    /// The values in their ranges (a number that is none: the original's).
    pub fn clamped(self) -> Params {
        Params {
            curve: self.curve,
            bloom: if self.bloom.is_nan() {
                1.0
            } else {
                self.bloom.clamp(0.0, 3.0)
            },
        }
    }
}

static PARAMS: Mutex<Params> = Mutex::new(Params::ORIGINAL);

/// Sets the values (the settings at the start and whenever the player changes them).
pub fn set(p: Params) {
    *PARAMS.lock().unwrap_or_else(|e| e.into_inner()) = p.clamped();
}

pub fn get() -> Params {
    *PARAMS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether the platform records [`STATE`] around the pass: a value away from its original.
pub fn wanted() -> bool {
    !get().is_original()
}

/// The pass's constants as the game set them (`c1`, `c2`, `c19`, `c20`, `c22`, `c23`).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Consts {
    pub hdr: [f32; 4],
    pub blur_scale: [f32; 4],
    pub cinematic: [f32; 4],
    pub tint: [f32; 4],
    pub fade: [f32; 4],
    pub alpha_mask: [f32; 4],
}

impl Consts {
    /// From the pixel shader's float constant registers (16 bytes each, as the device keeps them).
    pub fn from_registers(regs: &[u8]) -> Consts {
        let at = |r: usize| -> [f32; 4] {
            let mut v = [0.0; 4];
            for (k, x) in v.iter_mut().enumerate() {
                let o = 16 * r + 4 * k;
                *x = regs
                    .get(o..o + 4)
                    .map_or(0.0, |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]));
            }
            v
        };
        Consts {
            hdr: at(1),
            blur_scale: at(2),
            cinematic: at(19),
            tint: at(20),
            fade: at(22),
            alpha_mask: at(23),
        }
    }

    /// The uniform the shader reads: the six constants, then the curve, the bloom's strength and
    /// whether the pass is the `CINAM` one.
    fn uniform(&self, p: &Params, masked: bool) -> [u8; 112] {
        let mut out = [0u8; 112];
        let extra = [p.curve.number(), p.bloom, f32::from(u8::from(masked)), 0.0];
        for (r, v) in [
            self.hdr,
            self.blur_scale,
            self.cinematic,
            self.tint,
            self.fade,
            self.alpha_mask,
            extra,
        ]
        .iter()
        .enumerate()
        {
            for (k, x) in v.iter().enumerate() {
                out[16 * r + 4 * k..16 * r + 4 * k + 4].copy_from_slice(&x.to_le_bytes());
            }
        }
        out
    }
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Khronos PBR Neutral (the tone mapper's published specification, its constants: compression
/// from 0.8 - 0.04, desaturation 0.15).
pub fn pbr_neutral(c: [f32; 3]) -> [f32; 3] {
    const START: f32 = 0.8 - 0.04;
    const DESATURATION: f32 = 0.15;
    let x = c[0].min(c[1]).min(c[2]);
    let offset = if x < 0.08 { x - 6.25 * x * x } else { 0.04 };
    let c = c.map(|v| v - offset);
    let peak = c[0].max(c[1]).max(c[2]);
    if peak < START {
        return c;
    }
    let d = 1.0 - START;
    let new_peak = 1.0 - d * d / (peak + d - START);
    let c = c.map(|v| v * new_peak / peak);
    let g = 1.0 - 1.0 / (DESATURATION * (peak - new_peak) + 1.0);
    c.map(|v| lerp(v, new_peak, g))
}

/// Narkowicz' ACES fit, `x (2.51 x + 0.03) / (x (2.43 x + 0.59) + 0.14)`, clamped to 0..1.
pub fn aces(c: [f32; 3]) -> [f32; 3] {
    c.map(|x| (x * (2.51 * x + 0.03) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0))
}

/// Reinhard's curve on each channel (negative values, which the game's maths never makes, at 0).
pub fn reinhard(c: [f32; 3]) -> [f32; 3] {
    c.map(|x| {
        let x = x.max(0.0);
        x / (1.0 + x)
    })
}

/// A display value (the sRGB curve, IEC 61966-2-1) as linear light. Values past 1, which the
/// HDR step makes, continue the curve's power segment; negative ones are 0.
pub fn to_linear(v: f32) -> f32 {
    let v = v.max(0.0);
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// Linear light as a display value, the inverse of [`to_linear`].
pub fn to_display(v: f32) -> f32 {
    let v = v.max(0.0);
    if v <= 0.0031308 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

/// `curve` on the colour. The step's colour holds the game's display values (scaled by its
/// exposure); a curve is made for linear light, so the colour goes to linear light first and
/// back after (the game's own, [`Curve::Original`], is left as it is).
pub fn tone(c: [f32; 3], curve: Curve) -> [f32; 3] {
    let lin = c.map(to_linear);
    let mapped = match curve {
        Curve::Original => return c,
        Curve::PbrNeutral => pbr_neutral(lin),
        Curve::Aces => aces(lin),
        Curve::Reinhard => reinhard(lin),
    };
    mapped.map(to_display)
}

/// The pass's pixel (see the module): `scene` (`DestBlend` at the pixel; `CINAM`, `masked`, reads
/// it again at `t0`, the same pixel of a target of the scene's size), `bloom` (`Src0` there), with
/// the port's values `p`. At [`Params::ORIGINAL`] it is the game's pixel shader's maths.
pub fn combine(scene: [f32; 4], bloom: [f32; 4], k: &Consts, masked: bool, p: &Params) -> [f32; 4] {
    let h = k.hdr[0];
    let m = bloom[3].max(h);
    let r = 1.0 / m;
    let exposure = r * h;
    let bw = r * 0.5;
    let mut x = [0.0f32; 3];
    for c in 0..3 {
        let b = (bloom[c] * bw).max(0.0) * p.bloom;
        x[c] = exposure * scene[c] + b;
    }
    let x = tone(x, p.curve);
    let l = dot3(x, [0.299, 0.587, 0.114]);
    let cin = k.cinematic;
    let mut out = [0.0f32; 4];
    for c in 0..3 {
        let s = lerp(l, x[c], cin[0]);
        let t = k.tint[3] * (l * k.tint[c] - s) + s;
        let g = cin[2] * (cin[3] * t - cin[1]) + cin[1];
        let f = lerp(g, k.fade[c], k.fade[3]);
        out[c] = if !masked {
            f
        } else if scene[3] * scene[3] == 0.0 {
            // `cmp` on `-a * a`: 0 there takes the scene as it is.
            scene[c]
        } else {
            lerp(scene[c], f, k.alpha_mask[3])
        };
    }
    out[3] = k.blur_scale[2];
    out
}

/// The bloom texture read between its four nearest texels at `p` (its pixels' units, their
/// middles at .5), edges clamped, as the shader reads it.
pub fn bilinear(read: impl Fn(u32, u32) -> [f32; 4], w: u32, h: u32, p: [f32; 2]) -> [f32; 4] {
    let fx = p[0] - 0.5;
    let fy = p[1] - 0.5;
    let x0 = fx.floor();
    let y0 = fy.floor();
    let (ax, ay) = (fx - x0, fy - y0);
    let cx = |x: f32| (x as i32).clamp(0, w as i32 - 1) as u32;
    let cy = |y: f32| (y as i32).clamp(0, h as i32 - 1) as u32;
    let (a, b) = (read(cx(x0), cy(y0)), read(cx(x0 + 1.0), cy(y0)));
    let (c, d) = (read(cx(x0), cy(y0 + 1.0)), read(cx(x0 + 1.0), cy(y0 + 1.0)));
    let mut out = [0.0; 4];
    for k in 0..4 {
        out[k] = lerp(lerp(a[k], b[k], ax), lerp(c[k], d[k], ax), ay);
    }
    out
}

/// The pass drawn by the port: the game's maths ([`combine`]) on a full-screen triangle; the scene
/// read at the pixel, the bloom between its texels at the same place in the frame.
pub(crate) const SHADER: &str = "
struct V {
    hdr: vec4<f32>,
    blur_scale: vec4<f32>,
    cinematic: vec4<f32>,
    tint: vec4<f32>,
    fade: vec4<f32>,
    alpha_mask: vec4<f32>,
    // curve, bloom strength, CINAM, unused
    port: vec4<f32>,
}
@group(0) @binding(0) var scene: texture_2d<f32>;
@group(0) @binding(1) var bloom: texture_2d<f32>;
@group(0) @binding(2) var<uniform> v: V;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
}

fn texel(t: texture_2d<f32>, q: vec2<i32>) -> vec4<f32> {
    let m = vec2<i32>(textureDimensions(t)) - vec2<i32>(1);
    return textureLoad(t, clamp(q, vec2<i32>(0), m), 0);
}

fn pbr_neutral(c0: vec3<f32>) -> vec3<f32> {
    let start = 0.8 - 0.04;
    let desaturation = 0.15;
    let x = min(c0.r, min(c0.g, c0.b));
    var offset = 0.04;
    if (x < 0.08) {
        offset = x - 6.25 * x * x;
    }
    var c = c0 - vec3<f32>(offset);
    let peak = max(c.r, max(c.g, c.b));
    if (peak < start) {
        return c;
    }
    let d = 1.0 - start;
    let new_peak = 1.0 - d * d / (peak + d - start);
    c = c * (new_peak / peak);
    let g = 1.0 - 1.0 / (desaturation * (peak - new_peak) + 1.0);
    return mix(c, vec3<f32>(new_peak), g);
}

fn to_linear(v0: vec3<f32>) -> vec3<f32> {
    let v = max(v0, vec3<f32>(0.0));
    return select(pow((v + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4)), v / 12.92, v <= vec3<f32>(0.04045));
}

fn to_display(v0: vec3<f32>) -> vec3<f32> {
    let v = max(v0, vec3<f32>(0.0));
    return select(1.055 * pow(v, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055), v * 12.92, v <= vec3<f32>(0.0031308));
}

fn tone(x0: vec3<f32>, curve: f32) -> vec3<f32> {
    if (curve == 0.0) {
        return x0;
    }
    let x = to_linear(x0);
    var y = x;
    if (curve == 1.0) {
        y = pbr_neutral(x);
    }
    if (curve == 2.0) {
        y = clamp(x * (2.51 * x + 0.03) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
    }
    if (curve == 3.0) {
        y = x / (vec3<f32>(1.0) + x);
    }
    return to_display(y);
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let q = vec2<i32>(pos.xy);
    let scene_px = texel(scene, q);
    // The bloom at the same place in the frame, between its four nearest texels.
    let size = vec2<f32>(textureDimensions(scene));
    let bsize = vec2<f32>(textureDimensions(bloom));
    let f = pos.xy / size * bsize - vec2<f32>(0.5);
    let o = floor(f);
    let a = f - o;
    let b0 = vec2<i32>(o);
    let top = mix(texel(bloom, b0), texel(bloom, b0 + vec2<i32>(1, 0)), a.x);
    let bottom = mix(texel(bloom, b0 + vec2<i32>(0, 1)), texel(bloom, b0 + vec2<i32>(1, 1)), a.x);
    let bl = mix(top, bottom, a.y);
    let h = v.hdr.x;
    let r = 1.0 / max(bl.a, h);
    let x = tone(r * h * scene_px.rgb + max(bl.rgb * (r * 0.5), vec3<f32>(0.0)) * v.port.y, v.port.x);
    let l = dot(x, vec3<f32>(0.299, 0.587, 0.114));
    let s = mix(vec3<f32>(l), x, v.cinematic.x);
    let t = v.tint.w * (l * v.tint.rgb - s) + s;
    let g = v.cinematic.z * (v.cinematic.w * t - vec3<f32>(v.cinematic.y)) + vec3<f32>(v.cinematic.y);
    var out = mix(g, v.fade.rgb, v.fade.w);
    if (v.port.z != 0.0) {
        if (scene_px.a * scene_px.a == 0.0) {
            out = scene_px.rgb;
        } else {
            out = mix(scene_px.rgb, out, v.alpha_mask.w);
        }
    }
    return vec4<f32>(out, v.blur_scale.z);
}
";

/// The bind group layout of [`SHADER`]: the scene, the bloom and the values.
fn layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let texture = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("hdr combine"),
        entries: &[
            texture(0),
            texture(1),
            wgpu::BindGroupLayoutEntry {
                binding: 2,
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

fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("hdr combine"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("hdr combine"),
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

/// The pass's objects in the device, made at its first use: the pipeline for the target's format
/// (again when it changes).
pub(crate) struct Step {
    layout: wgpu::BindGroupLayout,
    pipeline: (wgpu::TextureFormat, wgpu::RenderPipeline),
}

impl Step {
    pub(crate) fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Step {
        let layout = layout(device);
        let pipeline = (format, pipeline(device, &layout, format));
        Step { layout, pipeline }
    }

    /// Draws the pass into `target` (of `format`) from `scene` and `bloom` with the game's
    /// constants `k` and the port's values `p`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        scene: &wgpu::TextureView,
        bloom: &wgpu::TextureView,
        target: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        (k, masked, p): (&Consts, bool, &Params),
    ) {
        if self.pipeline.0 != format {
            self.pipeline = (format, pipeline(device, &self.layout, format));
        }
        let bytes = k.uniform(p, masked);
        let values = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hdr combine values"),
            size: bytes.len() as u64,
            usage: wgpu::BufferUsages::UNIFORM,
            mapped_at_creation: true,
        });
        if let Ok(mut mapped) = values.slice(..).get_mapped_range_mut() {
            mapped.copy_from_slice(&bytes);
        }
        values.unmap();
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("hdr combine"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(scene),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(bloom),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: values.as_entire_binding(),
                },
            ],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("hdr combine"),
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
        pass.set_pipeline(&self.pipeline.1);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// Whether the device draws the pass itself: the seam's word came before this draw, one
/// single-sampled colour target with its view, the scene and the bloom bound as 2D textures of one
/// sample, and no blending (the game's pass blends nothing; anything else is left to the game).
pub fn fits(armed: bool, one_target: bool, samples: u32, inputs: bool, blending: bool) -> bool {
    armed && one_target && samples == 1 && inputs && !blending
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Constants that leave the grade out: saturation 1, brightness 1, contrast 1 about 0, no tint,
    /// no fade; `HDRParam` `h`, alpha `0.75`.
    fn plain(h: f32) -> Consts {
        Consts {
            hdr: [h, 0.0, 0.0, 0.0],
            blur_scale: [0.0, 0.0, 0.75, 0.0],
            cinematic: [1.0, 0.0, 1.0, 1.0],
            tint: [0.0; 4],
            fade: [0.0; 4],
            alpha_mask: [0.0; 4],
        }
    }

    fn near(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5)
    }

    #[test]
    fn the_original_values_leave_the_pass_to_the_game() {
        assert!(Params::ORIGINAL.is_original());
        let p = Params {
            bloom: f32::NAN,
            ..Params::ORIGINAL
        };
        assert!(p.clamped().is_original());
        let p = Params {
            bloom: 9.0,
            ..Params::ORIGINAL
        };
        assert_eq!(p.clamped().bloom, 3.0);
        for id in Curve::IDS {
            assert_eq!(Curve::parse(id) == Curve::Original, id == "game", "{id}");
        }
        assert_eq!(Curve::parse("unknown"), Curve::Original);
        set(Params {
            curve: Curve::Aces,
            bloom: 1.0,
        });
        assert!(wanted());
        set(Params::ORIGINAL);
        assert!(!wanted());
    }

    /// The game's maths at the originals, worked by hand: `m = max(2, 1) = 2`, the scene halved,
    /// the bloom a quarter, added; alpha `c2.z`.
    #[test]
    fn the_original_pass_is_the_game_s_shader() {
        let got = combine(
            [0.5, 0.25, 1.0, 1.0],
            [0.2, 0.4, 0.6, 2.0],
            &plain(1.0),
            false,
            &Params::ORIGINAL,
        );
        assert!(near(got, [0.3, 0.225, 0.65, 0.75]), "{got:?}");
        // With the adapted light below `h` the scene is taken as it is.
        let got = combine(
            [0.5, 0.25, 1.0, 1.0],
            [0.2, 0.4, 0.6, 0.5],
            &plain(1.0),
            false,
            &Params::ORIGINAL,
        );
        assert!(near(got, [0.6, 0.45, 1.3, 0.75]), "{got:?}");
    }

    #[test]
    fn the_grade_follows_the_game_s_constants() {
        let mut k = plain(1.0);
        // Saturation 0: the luminance.
        k.cinematic[0] = 0.0;
        let got = combine(
            [0.5, 0.25, 1.0, 1.0],
            [0.0; 4],
            &k,
            false,
            &Params::ORIGINAL,
        );
        let l = 0.299 * 0.5 + 0.587 * 0.25 + 0.114;
        assert!(near(got, [l, l, l, 0.75]), "{got:?}");
        // A full fade to red.
        let mut k = plain(1.0);
        k.fade = [1.0, 0.0, 0.0, 1.0];
        let got = combine(
            [0.5, 0.25, 1.0, 1.0],
            [0.0; 4],
            &k,
            false,
            &Params::ORIGINAL,
        );
        assert!(near(got, [1.0, 0.0, 0.0, 0.75]), "{got:?}");
        // Contrast 2 about 0.5, brightness 1.
        let mut k = plain(1.0);
        k.cinematic = [1.0, 0.5, 2.0, 1.0];
        let got = combine(
            [0.75, 0.5, 0.25, 1.0],
            [0.0; 4],
            &k,
            false,
            &Params::ORIGINAL,
        );
        assert!(near(got, [1.0, 0.5, 0.0, 0.75]), "{got:?}");
    }

    #[test]
    fn the_alpha_mask_keeps_the_scene_where_its_alpha_is_zero() {
        let mut k = plain(1.0);
        k.alpha_mask = [1.0, 0.0, 0.0, 0.5];
        k.fade = [1.0, 1.0, 1.0, 1.0];
        let p = Params::ORIGINAL;
        let kept = combine([0.2, 0.4, 0.6, 0.0], [0.0; 4], &k, true, &p);
        assert!(near(kept, [0.2, 0.4, 0.6, 0.75]), "{kept:?}");
        let half = combine([0.2, 0.4, 0.6, 1.0], [0.0; 4], &k, true, &p);
        assert!(near(half, [0.6, 0.7, 0.8, 0.75]), "{half:?}");
        // Without the mask (sub-effect 3) the alpha is not read.
        let plain_pass = combine([0.2, 0.4, 0.6, 0.0], [0.0; 4], &k, false, &p);
        assert!(near(plain_pass, [1.0, 1.0, 1.0, 0.75]), "{plain_pass:?}");
    }

    #[test]
    fn the_bloom_strength_scales_the_bloom_alone() {
        let k = plain(1.0);
        let at = |bloom| {
            combine(
                [0.5, 0.25, 1.0, 1.0],
                [0.2, 0.4, 0.6, 2.0],
                &k,
                false,
                &Params {
                    curve: Curve::Original,
                    bloom,
                },
            )
        };
        assert!(near(at(0.0), [0.25, 0.125, 0.5, 0.75]), "no bloom");
        assert!(near(at(2.0), [0.35, 0.325, 0.8, 0.75]), "twice the bloom");
        // A negative bloom (the game's max with 0) stays out at any strength.
        let got = combine(
            [0.5, 0.25, 1.0, 1.0],
            [-0.2, 0.4, 0.6, 2.0],
            &k,
            false,
            &Params {
                curve: Curve::Original,
                bloom: 3.0,
            },
        );
        assert!((got[0] - 0.25).abs() < 1e-6);
    }

    #[test]
    fn pbr_neutral_keeps_the_darks_and_compresses_the_highlights() {
        // Below the knee only the black offset goes: 0.04 for a colour whose least channel is
        // 0.08 or more.
        let got = pbr_neutral([0.5, 0.3, 0.1]);
        assert!(
            got.iter()
                .zip([0.46, 0.26, 0.06])
                .all(|(a, b)| (a - b).abs() < 1e-6),
            "{got:?}"
        );
        assert_eq!(pbr_neutral([0.0; 3]), [0.0; 3]);
        // Above it the peak stays under 1 and keeps its order.
        let mut last = 0.0;
        for v in [0.8, 1.0, 2.0, 8.0, 1000.0] {
            let p = pbr_neutral([v; 3])[0];
            assert!(p > last && p < 1.0, "{v}: {p}");
            last = p;
        }
        // A bright colour loses some of its colour (toward its peak).
        let c = pbr_neutral([4.0, 1.0, 0.5]);
        assert!(c[2] / c[0] > 0.5 / 4.0, "{c:?}");
    }

    #[test]
    fn aces_and_reinhard_rise_from_black_toward_white() {
        assert_eq!(aces([0.0; 3]), [0.0; 3]);
        assert_eq!(reinhard([0.0; 3]), [0.0; 3]);
        assert_eq!(reinhard([1.0; 3]), [0.5; 3]);
        let mut last = (0.0, 0.0);
        for v in [0.05, 0.18, 0.5, 1.0, 4.0, 64.0] {
            let (a, r) = (aces([v; 3])[0], reinhard([v; 3])[0]);
            assert!(a > last.0 && a <= 1.0, "aces {v}: {a}");
            assert!(r > last.1 && r < 1.0, "reinhard {v}: {r}");
            last = (a, r);
        }
        assert!(aces([1000.0; 3])[0] > 0.99);
        assert_eq!(tone([2.0, 0.5, 0.1], Curve::Original), [2.0, 0.5, 0.1]);
    }

    #[test]
    fn a_curve_works_on_linear_light_and_gives_display_values() {
        // The sRGB curve and its inverse, past 1 too.
        for v in [0.0, 0.002, 0.04, 0.18, 0.5, 1.0, 3.0] {
            assert!((to_display(to_linear(v)) - v).abs() < 1e-5, "{v}");
        }
        assert!((to_linear(0.5) - 0.214_041).abs() < 1e-5);
        assert!((to_linear(1.0) - 1.0).abs() < 1e-6);
        // Display 0.5 is 0.214 of linear light: Reinhard makes 0.214 / 1.214 of it, shown as
        // display 0.457 (on the display values it was 0.5 / 1.5).
        let r = tone([0.5; 3], Curve::Reinhard)[0];
        let want = to_display(to_linear(0.5) / (1.0 + to_linear(0.5)));
        assert!((r - want).abs() < 1e-6 && (r - 0.457).abs() < 1e-3, "{r}");
        // PBR Neutral takes its black offset of 0.04 from linear light, not from the display value.
        let n = tone([0.5; 3], Curve::PbrNeutral)[0];
        assert!((n - to_display(to_linear(0.5) - 0.04)).abs() < 1e-6, "{n}");
        // Black stays black, and every curve keeps white's order under 1.
        for (_, curve) in CURVES {
            assert_eq!(tone([0.0; 3], curve), [0.0; 3], "{curve:?}");
        }
    }

    #[test]
    fn the_seam_draws_only_where_it_can() {
        assert!(fits(true, true, 1, true, false));
        assert!(
            !fits(false, true, 1, true, false),
            "no word before the draw"
        );
        assert!(!fits(true, false, 1, true, false), "more targets");
        assert!(!fits(true, true, 4, true, false), "multisampled");
        assert!(!fits(true, true, 1, false, false), "the textures missing");
        assert!(!fits(true, true, 1, true, true), "blending");
    }

    #[test]
    fn the_word_is_no_direct3d_transform_and_no_other_port_word() {
        const { assert!(STATE > 511) };
        assert_ne!(STATE, crate::pass_slots::BEFORE_INTERFACE_STATE);
        assert_ne!(STATE, crate::scene_light::STATE);
        assert_ne!(STATE, crate::scene_light::SWITCH_STATE);
        assert_ne!(STATE, crate::sun_shadow::STATE);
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

    fn float_texture(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        w: u32,
        h: u32,
        px: &[[f32; 4]],
    ) -> wgpu::Texture {
        let size = wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        };
        let t = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let bytes: Vec<u8> = px.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        queue.write_texture(
            t.as_image_copy(),
            &bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 16),
                rows_per_image: Some(h),
            },
            size,
        );
        t
    }

    /// The scene (`w` x `h`, values past 1, alpha 0 in one column) and a quarter-size bloom.
    fn inputs(w: u32, h: u32) -> (Vec<[f32; 4]>, Vec<[f32; 4]>) {
        let mut scene = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let a = if x == 3 { 0.0 } else { 1.0 };
                scene.push([
                    x as f32 / w as f32 * 3.0,
                    y as f32 / h as f32,
                    ((x * 7 + y * 3) % 11) as f32 / 5.0,
                    a,
                ]);
            }
        }
        let (bw, bh) = (w / 4, h / 4);
        let mut bloom = Vec::new();
        for y in 0..bh {
            for x in 0..bw {
                bloom.push([
                    (x + y) as f32 * 0.3,
                    0.5,
                    x as f32 * 0.2,
                    0.5 + (x * y) as f32 * 0.25,
                ]);
            }
        }
        (scene, bloom)
    }

    /// Draws the pass on the GPU over [`inputs`] into an 8-bit target and returns it as floats.
    fn run(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        (w, h): (u32, u32),
        k: &Consts,
        masked: bool,
        p: &Params,
    ) -> Vec<[f32; 4]> {
        let (scene, bloom) = inputs(w, h);
        run_on(device, queue, (w, h), (&scene, &bloom), k, masked, p)
    }

    /// As [`run`], over the given scene (`w` x `h`) and quarter-size bloom.
    fn run_on(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        (w, h): (u32, u32),
        (scene, bloom): (&[[f32; 4]], &[[f32; 4]]),
        k: &Consts,
        masked: bool,
        p: &Params,
    ) -> Vec<[f32; 4]> {
        let st = float_texture(device, queue, w, h, scene);
        let bt = float_texture(device, queue, w / 4, h / 4, bloom);
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let size = wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        };
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let mut step = Step::new(device, format);
        let mut encoder = device.create_command_encoder(&Default::default());
        step.draw(
            device,
            &mut encoder,
            &st.create_view(&Default::default()),
            &bt.create_view(&Default::default()),
            &target.create_view(&Default::default()),
            format,
            (k, masked, p),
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
                let o = (y * row + x * 4) as usize;
                out.push([0, 1, 2, 3].map(|c| f32::from(data[o + c]) / 255.0));
            }
        }
        out
    }

    #[test]
    fn the_shader_draws_the_pass_as_this_module_works_it_out() {
        let Some((device, queue)) = device() else {
            eprintln!("no GPU: skipped");
            return;
        };
        let (w, h) = (16u32, 12u32);
        let (scene, bloom) = inputs(w, h);
        let mut graded = plain(0.8);
        graded.cinematic = [0.7, 0.4, 1.2, 0.9];
        graded.tint = [1.0, 0.6, 0.3, 0.25];
        graded.fade = [0.1, 0.2, 0.3, 0.1];
        graded.alpha_mask = [1.0, 0.0, 0.0, 0.6];
        for (k, masked) in [(plain(1.0), false), (graded, false), (graded, true)] {
            for curve in [
                Curve::Original,
                Curve::PbrNeutral,
                Curve::Aces,
                Curve::Reinhard,
            ] {
                for bloom_strength in [0.0, 1.0, 2.5] {
                    let p = Params {
                        curve,
                        bloom: bloom_strength,
                    };
                    let got = run(&device, &queue, (w, h), &k, masked, &p);
                    for y in 0..h {
                        for x in 0..w {
                            let read = |bx: u32, by: u32| bloom[(by * (w / 4) + bx) as usize];
                            let at = [
                                (x as f32 + 0.5) / w as f32 * (w / 4) as f32,
                                (y as f32 + 0.5) / h as f32 * (h / 4) as f32,
                            ];
                            let b = bilinear(read, w / 4, h / 4, at);
                            let want = combine(scene[(y * w + x) as usize], b, &k, masked, &p)
                                .map(|v| v.clamp(0.0, 1.0));
                            let g = got[(y * w + x) as usize];
                            for c in 0..4 {
                                assert!(
                                    (g[c] - want[c]).abs() <= 1.5 / 255.0,
                                    "{curve:?} bloom {bloom_strength} masked {masked} at ({x}, {y}) channel {c}: {} against {}",
                                    g[c],
                                    want[c]
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    const CURVES: [(&str, Curve); 4] = [
        ("game", Curve::Original),
        ("neutral", Curve::PbrNeutral),
        ("aces", Curve::Aces),
        ("reinhard", Curve::Reinhard),
    ];

    /// CIE lightness (0 to 100) of an 8-bit grey read as sRGB: one unit is about the smallest
    /// step an eye sees between two flat patches.
    fn lightness(code: f32) -> f32 {
        let c = code / 255.0;
        let y = if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        };
        if y > 0.008856 {
            116.0 * y.cbrt() - 16.0
        } else {
            903.3 * y
        }
    }

    /// What a curve does to a grey ramp from 0 to 4 times white, drawn by the shader into an 8-bit
    /// target: the 8-bit codes of mid-grey (0.5) and of 0.18, the number of different codes the
    /// part above white (1 to 4) comes out as, and the codes at 1, 2 and 4.
    struct Ramp {
        mid: f32,
        low: f32,
        levels: usize,
        at: [f32; 3],
    }

    fn ramp(device: &wgpu::Device, queue: &wgpu::Queue, curve: Curve) -> Ramp {
        let (w, h) = (1024u32, 4u32);
        let scene: Vec<[f32; 4]> = (0..h)
            .flat_map(|_| {
                (0..w).map(|x| {
                    let v = x as f32 / 256.0;
                    [v, v, v, 1.0]
                })
            })
            .collect();
        // No bloom, adapted light under `HDRParam.x`: the scene as it is.
        let bloom = vec![[0.0f32; 4]; (w / 4 * h / 4) as usize];
        let p = Params { curve, bloom: 1.0 };
        let got = run_on(
            device,
            queue,
            (w, h),
            (&scene, &bloom),
            &plain(1.0),
            false,
            &p,
        );
        let code = |x: usize| (got[x][0] * 255.0).round();
        let mut above: Vec<u32> = (256..1024).map(|x| code(x) as u32).collect();
        above.dedup();
        Ramp {
            mid: code(128),
            low: code(46),
            levels: above.len(),
            at: [code(256), code(512), code(1023)],
        }
    }

    /// The owner's question (2026-12-12): may the `modern` preset take a tone curve? Only one that
    /// keeps detail in the light the game clips and moves mid-grey by less than a step an eye
    /// sees. Measured on the GPU: every curve keeps the detail, and every curve moves mid-grey by
    /// several such steps, on linear light as on the display values: the curves themselves move it
    /// (PBR Neutral's black offset, the ACES fit's lift, Reinhard's division). So no preset chooses one
    /// (`fork-gfx`'s `the_tone_curve_is_the_game_s_unless_chosen`); this test fails when a curve
    /// changes enough to ask the question again. Run with `--nocapture` for the numbers.
    #[test]
    fn every_curve_keeps_the_highlights_and_moves_mid_grey_visibly() {
        let Some((device, queue)) = device() else {
            eprintln!("no GPU: skipped");
            return;
        };
        let game = ramp(&device, &queue, Curve::Original);
        assert_eq!((game.mid, game.low), (128.0, 46.0));
        assert_eq!(
            game.levels, 1,
            "the game's pass clips all light above white"
        );
        assert_eq!(game.at, [255.0; 3]);
        eprintln!("curve     0.18->code  0.5->code  dL*(0.5)  codes for 1..4  code at 1, 2, 4");
        for (name, curve) in CURVES {
            let r = ramp(&device, &queue, curve);
            let moved = lightness(r.mid) - lightness(game.mid);
            eprintln!(
                "{name:<9} {:>10} {:>10} {:>9.2} {:>15}  {:?}",
                r.low, r.mid, moved, r.levels, r.at
            );
            if curve == Curve::Original {
                continue;
            }
            assert!(r.levels >= 16, "{name}: {} codes above white", r.levels);
            assert!(
                moved.abs() > 1.0,
                "{name}: mid-grey moves by {moved} L*, less than a visible step: `modern` may take it"
            );
        }
    }

    /// The same question on pictures: each `<name>-<w>x<h>.rgb` file (8-bit RGB rows) in the folder
    /// `NV_TONE_PICTURES` through each curve, as the scene and as the scene twice as bright (the
    /// repository's pictures are the game's finished 8-bit frames, with nothing above white). Per
    /// curve: the share of pixels with a channel at 255, the number of different colours among
    /// the pixels the game's pass clips, and the mean and greatest change of lightness of the
    /// pixels it does not clip. Prints only; `cargo test -p d3d9-wgpu --lib pictures_through --
    /// --ignored --nocapture`.
    #[test]
    #[ignore = "needs NV_TONE_PICTURES"]
    fn pictures_through_each_curve() {
        let Some((device, queue)) = device() else {
            eprintln!("no GPU: skipped");
            return;
        };
        let Ok(dir) = std::env::var("NV_TONE_PICTURES") else {
            eprintln!("NV_TONE_PICTURES is not set: skipped");
            return;
        };
        let mut files: Vec<_> = std::fs::read_dir(dir)
            .expect("the folder")
            .filter_map(|e| Some(e.ok()?.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "rgb"))
            .collect();
        files.sort();
        for file in files {
            let stem = file.file_stem().unwrap().to_string_lossy().to_string();
            let (name, size) = stem.rsplit_once('-').expect("<name>-<w>x<h>.rgb");
            let (pw, ph) = size.split_once('x').expect("<w>x<h>");
            let (pw, ph): (u32, u32) = (pw.parse().unwrap(), ph.parse().unwrap());
            let bytes = std::fs::read(&file).unwrap();
            assert_eq!(bytes.len() as u32, pw * ph * 3, "{stem}");
            let (w, h) = (pw / 4 * 4, ph / 4 * 4);
            let bloom = vec![[0.0f32; 4]; (w / 4 * h / 4) as usize];
            for gain in [1.0f32, 2.0] {
                let scene: Vec<[f32; 4]> = (0..h)
                    .flat_map(|y| (0..w).map(move |x| ((y * pw + x) * 3) as usize))
                    .map(|o| {
                        let c = |i: usize| f32::from(bytes[o + i]) / 255.0 * gain;
                        [c(0), c(1), c(2), 1.0]
                    })
                    .collect();
                let draw = |curve| {
                    let p = Params { curve, bloom: 1.0 };
                    run_on(
                        &device,
                        &queue,
                        (w, h),
                        (&scene, &bloom),
                        &plain(1.0),
                        false,
                        &p,
                    )
                };
                let game = draw(Curve::Original);
                let clipped = |p: &[f32; 4]| p[..3].iter().any(|&c| c >= 1.0);
                let luma = |p: &[f32; 4]| {
                    lightness(255.0 * (0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]))
                };
                for (id, curve) in CURVES {
                    let got = draw(curve);
                    let at_white = got.iter().filter(|p| clipped(p)).count();
                    let mut colours: Vec<[u8; 3]> = Vec::new();
                    let (mut sum, mut most, mut n) = (0.0f64, 0.0f32, 0u32);
                    for (g, o) in game.iter().zip(&got) {
                        if clipped(g) {
                            colours.push([0, 1, 2].map(|c| (o[c] * 255.0).round() as u8));
                        } else {
                            let d = (luma(o) - luma(g)).abs();
                            sum += f64::from(d);
                            most = most.max(d);
                            n += 1;
                        }
                    }
                    colours.sort_unstable();
                    colours.dedup();
                    eprintln!(
                        "{name} x{gain} {id:<8} at white {:>6.2}%  colours where the game clips {:>6}  dL* mean {:>5.2} max {:>5.2}",
                        100.0 * at_white as f64 / got.len() as f64,
                        colours.len(),
                        sum / f64::from(n.max(1)),
                        most
                    );
                }
            }
        }
    }
}
