//! Optional offscreen texture timing. Nothing is created during regular
//! edits or display. Measure completed, explicitly synchronized draws.
use super::*;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use wgpu as w;
pub(super) struct Timing {
    pub(super) adapter: String,
    pub(super) times: Vec<u64>,
}
const SHADER: &str = r#"
@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var trilinear: sampler;
@group(0) @binding(2) var<uniform> params: vec4<f32>;
@vertex fn vs(@builtin(vertex_index) idx: u32) -> @builtin(position) vec4<f32> {
    let corners = array(vec2<f32>(-1., -1.), vec2<f32>(3., -1.), vec2<f32>(-1., 3.));
    return vec4<f32>(corners[idx], 0., 1.);
}
@fragment fn fs(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = vec2<f32>(p.x + p.y * 0.2, p.y * 4.) * params.x;
    return textureSample(source, trilinear, uv);
}
"#;
pub(super) fn measure(chain: &mips::Chain, aniso: u32) -> Res<Timing> {
    let instance = w::Instance::new(w::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&w::RequestAdapterOptions {
        power_preference: w::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .map_err(|e| e.to_string())?;
    let info = adapter.get_info();
    if info.device_type == w::DeviceType::Cpu {
        return Err("hardware GPU unavailable, omit gpu=on to keep CPU measurements".into());
    }
    let (d, q) = pollster::block_on(adapter.request_device(&Default::default()))
        .map_err(|e| e.to_string())?;
    let fail = Arc::new(AtomicBool::new(false));
    let flag = fail.clone();
    d.on_uncaptured_error(Arc::new(move |_: w::Error| {
        flag.store(true, Ordering::Release);
    }));
    let module = d.create_shader_module(w::ShaderModuleDescriptor {
        label: Some("JoltCAD texture proof"),
        source: w::ShaderSource::Wgsl(SHADER.into()),
    });
    let format = w::TextureFormat::Rgba8UnormSrgb;
    let pipeline = d.create_render_pipeline(&w::RenderPipelineDescriptor {
        label: None,
        layout: None,
        vertex: w::VertexState {
            module: &module,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(w::FragmentState {
            module: &module,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(format.into())],
        }),
        multiview_mask: None,
        cache: None,
    });
    if fail.load(Ordering::Acquire) {
        return Err("GPU mip pipeline creation failed".into());
    }
    let texture = |n: u32, count: u32, usage| {
        d.create_texture(&w::TextureDescriptor {
            label: None,
            size: w::Extent3d {
                width: n,
                height: n,
                depth_or_array_layers: 1,
            },
            mip_level_count: count,
            sample_count: 1,
            dimension: w::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
    };
    let target =
        texture(256, 1, w::TextureUsages::RENDER_ATTACHMENT).create_view(&Default::default());
    let base_size = chain.levels[0].color.width;
    let image = texture(
        base_size,
        chain.levels.len() as u32,
        w::TextureUsages::TEXTURE_BINDING | w::TextureUsages::COPY_DST,
    );
    let mut rgba = Vec::with_capacity((base_size * base_size * 4) as usize);
    for (i, level) in chain.levels.iter().enumerate() {
        let n = level.color.width;
        rgba.clear();
        for (j, rgb) in level.color.rgb.as_chunks::<3>().0.iter().enumerate() {
            rgba.extend_from_slice(rgb);
            rgba.push(level.alpha.as_ref().map_or(255, |a| a.rgb[j]));
        }
        let mut dest = image.as_image_copy();
        dest.mip_level = i as u32;
        q.write_texture(
            dest,
            &rgba,
            w::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * n),
                rows_per_image: None,
            },
            w::Extent3d {
                width: n,
                height: n,
                depth_or_array_layers: 1,
            },
        );
    }
    let sampler = d.create_sampler(&w::SamplerDescriptor {
        address_mode_u: w::AddressMode::Repeat,
        address_mode_v: w::AddressMode::Repeat,
        min_filter: w::FilterMode::Linear,
        mag_filter: w::FilterMode::Linear,
        mipmap_filter: w::MipmapFilterMode::Linear,
        anisotropy_clamp: aniso as u16,
        ..Default::default()
    });
    let view = image.create_view(&w::TextureViewDescriptor {
        base_mip_level: 0,
        mip_level_count: None,
        ..Default::default()
    });
    let params = d.create_buffer(&w::BufferDescriptor {
        label: None,
        size: 16,
        usage: w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bindings = d.create_bind_group(&w::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            w::BindGroupEntry {
                binding: 0,
                resource: w::BindingResource::TextureView(&view),
            },
            w::BindGroupEntry {
                binding: 1,
                resource: w::BindingResource::Sampler(&sampler),
            },
            w::BindGroupEntry {
                binding: 2,
                resource: params.as_entire_binding(),
            },
        ],
    });
    let mut times = Vec::new();
    for i in 0..chain.levels.len() {
        crate::operation::checkpoint()?;
        let period = (i as f32).exp2() / base_size as f32;
        q.write_buffer(&params, 0, bytemuck::cast_slice(&[period, 0f32, 0., 0.]));
        let mut timings = [0u64; 5];
        for trial in 0..=5 {
            let start = Instant::now();
            let mut encoder = d.create_command_encoder(&Default::default());
            {
                let mut pass = encoder.begin_render_pass(&w::RenderPassDescriptor {
                    color_attachments: &[Some(w::RenderPassColorAttachment {
                        view: &target,
                        depth_slice: None,
                        resolve_target: None,
                        ops: w::Operations {
                            load: w::LoadOp::Clear(w::Color::BLACK),
                            store: w::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                pass.set_pipeline(&pipeline);
                pass.set_bind_group(0, &bindings, &[]);
                pass.draw(0..3, 0..1);
            }
            let submission = q.submit([encoder.finish()]);
            d.poll(w::PollType::Wait {
                submission_index: Some(submission),
                timeout: Some(Duration::from_secs(5)),
            })
            .map_err(|e| e.to_string())?;
            if fail.load(Ordering::Acquire) {
                return Err("GPU mip submission failed".into());
            }
            if trial != 0 {
                timings[trial - 1] = start.elapsed().as_micros() as u64
            }
        }
        timings.sort_unstable();
        times.push(timings[2]);
    }
    Ok(Timing {
        adapter: format!("{} ({:?})", info.name, info.backend),
        times,
    })
}
