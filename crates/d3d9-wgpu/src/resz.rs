// SPDX-License-Identifier: GPL-3.0-only
//! RESZ (nv-rs#683): the Direct3D 9 driver extension that copies the bound depth-stencil surface's
//! depth into the depth texture bound at sampler 0 (an `INTZ` texture), so a shader can read the
//! scene's depth. A program asks for it by setting `D3DRS_POINTSIZE` to [`RESZ`] (AMD's
//! extension, read in DXVK's ResolveZ, zlib, as behaviour; used by Depth Resolve, nv-rs#520, after
//! a point draw with its colour and depth writes off). The value is a request, not a point size:
//! the point size keeps its value.
//!
//! The copy is a draw here: wgpu copies no 24-bit depth, so a full-screen triangle writes each
//! pixel's depth (`frag_depth`) from the source read as a texture; a multisampled source gives its
//! sample 0 (as DXVK's resolve does for depth). The stencil is not copied (RESZ copies depth).

/// `D3DRS_POINTSIZE`'s value that asks for the copy: `RESZ_CODE` of AMD's extension.
pub const RESZ: u32 = 0x7fa0_5000;

/// Why a request was not done (said once each by the device).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skipped {
    /// No depth surface bound, or no texture at sampler 0.
    Nothing,
    /// The texture at sampler 0 is no depth texture, or is multisampled.
    NotDepth,
    /// The bound depth surface cannot be read as a texture yet (a multisampled one made before
    /// anything read depth: the device makes it readable for the next frames).
    NotReadable,
}

/// What the copy needs to know of its two textures; `None` when it can be done.
pub fn skipped(source: Option<(u32, bool)>, target: Option<(bool, u32)>) -> Option<Skipped> {
    let (Some((_, readable)), Some((depth, samples))) = (source, target) else {
        return Some(Skipped::Nothing);
    };
    if !depth || samples != 1 {
        return Some(Skipped::NotDepth);
    }
    if !readable {
        return Some(Skipped::NotReadable);
    }
    None
}

/// The copy's shader: a full-screen triangle writing the source's depth (`multi`: its sample 0).
fn source(multi: bool) -> String {
    let (ty, read) = if multi {
        (
            "texture_depth_multisampled_2d",
            "textureLoad(depth, vec2<i32>(at.xy), 0)",
        )
    } else {
        (
            "texture_depth_2d",
            "textureLoad(depth, vec2<i32>(at.xy), 0)",
        )
    };
    format!(
        "@group(0) @binding(0) var depth: {ty};
@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {{
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}}
@fragment
fn fs(@builtin(position) at: vec4<f32>) -> @builtin(frag_depth) f32 {{
    return {read};
}}
"
    )
}

/// The copy's pipelines, made at the first request, one per (target format, source multisampled).
#[derive(Default)]
pub(crate) struct Copy {
    pipelines: Vec<((wgpu::TextureFormat, bool), wgpu::RenderPipeline)>,
}

impl Copy {
    fn pipeline(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        multi: bool,
    ) -> wgpu::RenderPipeline {
        if let Some((_, p)) = self.pipelines.iter().find(|(k, _)| *k == (format, multi)) {
            return p.clone();
        }
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("resz"),
            source: wgpu::ShaderSource::Wgsl(source(multi).into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("resz"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: multi,
                },
                count: None,
            }],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("resz"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let p = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("resz"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[],
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        self.pipelines.push(((format, multi), p.clone()));
        p
    }

    /// `source` (a depth texture, `samples` a pixel) copied into level 0 of `target` (a
    /// single-sampled depth texture) over the size both have, by `encoder`.
    pub(crate) fn copy(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        source: &wgpu::Texture,
        target: &wgpu::Texture,
    ) {
        let multi = source.sample_count() > 1;
        let pipeline = self.pipeline(device, target.format(), multi);
        let from = source.create_view(&wgpu::TextureViewDescriptor {
            label: Some("resz source"),
            aspect: wgpu::TextureAspect::DepthOnly,
            mip_level_count: Some(1),
            ..Default::default()
        });
        let to = target.create_view(&wgpu::TextureViewDescriptor {
            label: Some("resz target"),
            base_mip_level: 0,
            mip_level_count: Some(1),
            ..Default::default()
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("resz"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&from),
            }],
        });
        let has_stencil = target.format().has_stencil_aspect();
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("resz"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &to,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: has_stencil.then_some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                }),
            }),
            ..Default::default()
        });
        let w = source.width().min(target.width());
        let h = source.height().min(target.height());
        pass.set_viewport(0.0, 0.0, w as f32, h as f32, 0.0, 1.0);
        pass.set_scissor_rect(0, 0, w, h);
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_request_is_no_point_size_and_no_other_driver_word() {
        assert!(
            f32::from_bits(RESZ).is_nan(),
            "no point size a program sets"
        );
        assert_ne!(RESZ, u32::from_le_bytes(*b"A2M1"));
        assert_ne!(RESZ, u32::from_le_bytes(*b"A2M0"));
    }

    #[test]
    fn the_copy_wants_a_readable_depth_surface_and_a_single_sampled_depth_texture() {
        assert_eq!(skipped(Some((1, true)), Some((true, 1))), None);
        assert_eq!(skipped(Some((4, true)), Some((true, 1))), None, "sample 0");
        assert_eq!(skipped(None, Some((true, 1))), Some(Skipped::Nothing));
        assert_eq!(skipped(Some((1, true)), None), Some(Skipped::Nothing));
        assert_eq!(
            skipped(Some((1, true)), Some((false, 1))),
            Some(Skipped::NotDepth)
        );
        assert_eq!(
            skipped(Some((1, true)), Some((true, 4))),
            Some(Skipped::NotDepth)
        );
        assert_eq!(
            skipped(Some((4, false)), Some((true, 1))),
            Some(Skipped::NotReadable)
        );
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
        let features = adapter.features() & wgpu::Features::DEPTH32FLOAT_STENCIL8;
        crate::device::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_features: features,
            ..Default::default()
        }))
        .ok()
    }

    const W: u32 = 8;
    const H: u32 = 4;

    fn depth(device: &wgpu::Device, format: wgpu::TextureFormat, samples: u32) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: W,
                height: H,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    }

    /// A scene's depth: cleared to `far`, then the left half at depth 0.25
    /// (a depth-only pass, as a world's).
    fn draw_scene(
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        scene: &wgpu::Texture,
        far: f32,
    ) {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(
                "@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
                    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
                    return vec4<f32>(p * 2.0 - 1.0, 0.25, 1.0);
                }"
                .into(),
            ),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: None,
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: scene.format(),
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: scene.sample_count(),
                ..Default::default()
            },
            multiview_mask: None,
            cache: None,
        });
        let view = scene.create_view(&Default::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(far),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_scissor_rect(0, 0, W / 2, H);
        pass.set_pipeline(&pipeline);
        pass.draw(0..3, 0..1);
    }

    /// `target`'s depth read back (a 32-bit float format).
    fn read(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        mut encoder: wgpu::CommandEncoder,
        target: &wgpu::Texture,
    ) -> Vec<f32> {
        let row = (W * 4).div_ceil(256) * 256;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * H),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::DepthOnly,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(H),
                },
            },
            wgpu::Extent3d {
                width: W,
                height: H,
                depth_or_array_layers: 1,
            },
        );
        queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("the read-back");
        let data = buffer.slice(..).get_mapped_range().expect("mapped");
        let mut out = Vec::new();
        for y in 0..H {
            for x in 0..W {
                let p = (y * row + x * 4) as usize;
                out.push(f32::from_le_bytes(data[p..p + 4].try_into().unwrap()));
            }
        }
        out
    }

    #[test]
    fn the_scene_s_depth_arrives_in_the_depth_texture_single_and_multisampled() {
        let Some((device, queue)) = device() else {
            eprintln!("no GPU adapter: skipped");
            return;
        };
        // The 32-bit float formats (`textures.precise_depth`) can be read back; the copy is the
        // same draw for the 24-bit ones.
        let stencil = device
            .features()
            .contains(wgpu::Features::DEPTH32FLOAT_STENCIL8);
        for (format, samples, far) in [
            (wgpu::TextureFormat::Depth32Float, 1, 1.0),
            (wgpu::TextureFormat::Depth32Float, 4, 0.0),
            (wgpu::TextureFormat::Depth32FloatStencil8, 1, 1.0),
            (wgpu::TextureFormat::Depth32FloatStencil8, 4, 0.0),
        ] {
            if format.has_stencil_aspect() && !stencil {
                continue;
            }
            let scene = depth(&device, format, samples);
            let target = depth(&device, format, 1);
            let mut encoder = device.create_command_encoder(&Default::default());
            draw_scene(&device, &mut encoder, &scene, far);
            Copy::default().copy(&device, &mut encoder, &scene, &target);
            let got = read(&device, &queue, encoder, &target);
            for y in 0..H {
                for x in 0..W {
                    let want = if x < W / 2 { 0.25 } else { far };
                    assert_eq!(
                        got[(y * W + x) as usize],
                        want,
                        "{format:?} x{samples} at ({x}, {y})"
                    );
                }
            }
        }
    }
}
