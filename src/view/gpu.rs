//! Hardware visibility and key-light depth. The CPU keeps the same material,
//! texture, lighting, particle and UI paths for all backends.
use super::{Draw, Frame, Hit, KeyShadow};
use crate::Mesh;
use glam::{Vec2, Vec3, vec2};
use std::{
    cell::RefCell,
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use wgpu as w;
type Res<T> = Result<T, String>;
type Samples = (Vec<Hit>, Vec<f32>);
const VIS: w::TextureFormat = w::TextureFormat::Rgba32Uint;
const SHADOW: w::TextureFormat = w::TextureFormat::R32Float;
const DEPTH: w::TextureFormat = w::TextureFormat::Depth32Float;

#[repr(C)]
#[derive(Clone, Copy)]
struct Object {
    world: [[f32; 4]; 4],
    first: [u32; 4],
}
unsafe impl bytemuck::Zeroable for Object {}
unsafe impl bytemuck::Pod for Object {}
type Camera = [[f32; 4]; 5];
fn camera(f: &Frame, size: (u32, u32), shadow: Option<&KeyShadow>) -> Camera {
    let wh = vec2(size.0 as f32, size.1 as f32);
    let (right, down, eye, scale, inv, offset) = if let Some(s) = shadow {
        let axes = s.basis.transpose();
        (
            axes.x_axis,
            axes.y_axis,
            axes.z_axis,
            s.scale,
            0.,
            Vec2::splat(0.5),
        )
    } else {
        (
            f.right,
            -f.up,
            f.eye,
            f.scale,
            f.inv_focal(),
            f.origin + 0.5 - wh * 0.5,
        )
    };
    let depth = 0.45 / (scale * f.extent) * (1. - 0.5 * scale * f.extent * inv).clamp(0.01, 1.);
    [
        f.center.extend(scale).to_array(),
        right.extend(inv).to_array(),
        down.extend(depth).to_array(),
        eye.extend(0.).to_array(),
        [offset.x, offset.y, 2. / wh.x, -2. / wh.y],
    ]
}

struct Pass {
    pipeline: w::RenderPipeline,
    camera: w::Buffer,
    format: w::TextureFormat,
    clear: f64,
}
impl Pass {
    fn new(
        d: &w::Device,
        module: &w::ShaderModule,
        format: w::TextureFormat,
        entry: &str,
        clear: f64,
    ) -> Self {
        let pipeline = d.create_render_pipeline(&w::RenderPipelineDescriptor {
            label: Some(entry),
            layout: None,
            vertex: w::VertexState {
                module,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: Some(w::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(true),
                depth_compare: Some(w::CompareFunction::Greater),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(w::FragmentState {
                module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let camera = buffer(
            d,
            size_of::<Camera>(),
            w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST,
        );
        Self {
            pipeline,
            camera,
            format,
            clear,
        }
    }
    fn bind(&self, d: &w::Device, streams: &[w::Buffer; 3]) -> w::BindGroup {
        let buffers = [&streams[0], &streams[1], &streams[2], &self.camera];
        let entries: [_; 4] = std::array::from_fn(|i| w::BindGroupEntry {
            binding: i as u32,
            resource: buffers[i].as_entire_binding(),
        });
        d.create_bind_group(&w::BindGroupDescriptor {
            label: None,
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &entries,
        })
    }
    fn draw(
        &self,
        encoder: &mut w::CommandEncoder,
        target: &Target,
        group: &w::BindGroup,
        count: u32,
    ) {
        {
            let mut pass = encoder.begin_render_pass(&w::RenderPassDescriptor {
                color_attachments: &[Some(w::RenderPassColorAttachment {
                    view: &target.color,
                    depth_slice: None,
                    resolve_target: None,
                    ops: w::Operations {
                        load: w::LoadOp::Clear(w::Color {
                            r: self.clear,
                            ..w::Color::TRANSPARENT
                        }),
                        store: w::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(w::RenderPassDepthStencilAttachment {
                    view: &target.depth,
                    depth_ops: Some(w::Operations {
                        load: w::LoadOp::Clear(0.),
                        store: w::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..count, 0..1);
        }
        encoder.copy_texture_to_buffer(
            target.texture.as_image_copy(),
            w::TexelCopyBufferInfo {
                buffer: &target.read,
                layout: w::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(target.pitch),
                    rows_per_image: None,
                },
            },
            target.texture.size(),
        );
    }
}
fn buffer(d: &w::Device, size: usize, usage: w::BufferUsages) -> w::Buffer {
    d.create_buffer(&w::BufferDescriptor {
        label: None,
        size: size as u64,
        usage,
        mapped_at_creation: false,
    })
}
struct Target {
    texture: w::Texture,
    color: w::TextureView,
    depth: w::TextureView,
    pitch: u32,
    read: w::Buffer,
}
impl Target {
    fn new(d: &w::Device, format: w::TextureFormat, (width, height): (u32, u32)) -> Self {
        let make = |format, usage| {
            d.create_texture(&w::TextureDescriptor {
                label: None,
                size: w::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: w::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let texture = make(
            format,
            w::TextureUsages::RENDER_ATTACHMENT | w::TextureUsages::COPY_SRC,
        );
        let color = texture.create_view(&Default::default());
        let depth =
            make(DEPTH, w::TextureUsages::RENDER_ATTACHMENT).create_view(&Default::default());
        let pitch = (width * if format == VIS { 16 } else { 4 })
            .next_multiple_of(w::COPY_BYTES_PER_ROW_ALIGNMENT);
        let read = buffer(
            d,
            (pitch * height) as usize,
            w::BufferUsages::MAP_READ | w::BufferUsages::COPY_DST,
        );
        Self {
            texture,
            color,
            depth,
            pitch,
            read,
        }
    }
    fn copy_mapped<T: bytemuck::Pod>(&self) -> Res<Vec<T>> {
        let w = self.texture.width() as usize;
        let mut out = Vec::with_capacity(w * self.texture.height() as usize);
        let view = self.read.get_mapped_range(..).map_err(|e| e.to_string())?;
        for row in view.chunks_exact(self.pitch as usize) {
            out.extend_from_slice(bytemuck::cast_slice(&row[..w * size_of::<T>()]));
        }
        Ok(out)
    }
}

struct Geometry {
    shape: Vec<(usize, usize)>,
    sources: Vec<Weak<Mesh>>,
    streams: [w::Buffer; 3],
    groups: [w::BindGroup; 2],
    count: u32,
}
impl Geometry {
    fn new(d: &w::Device, passes: &[Pass; 2], items: &[Draw]) -> Res<Self> {
        let mut vertices = 0;
        let mut indices = 0;
        let mut shape = Vec::with_capacity(items.len());
        for item in items {
            let m = &item.mesh;
            vertices += m.positions.len();
            indices += m.indices.len();
            shape.push((m.positions.len(), m.indices.len()));
            if !m.indices.len().is_multiple_of(3) {
                return Err("incomplete triangles".into());
            }
        }
        let sizes = [
            vertices * 12,
            indices * 8,
            items.len() * size_of::<Object>(),
        ];
        if sizes
            .iter()
            .any(|&s| s == 0 || s as u64 > d.limits().max_storage_buffer_binding_size)
        {
            return Err("scene exceeds GPU storage limits".into());
        }
        let streams =
            sizes.map(|s| buffer(d, s, w::BufferUsages::STORAGE | w::BufferUsages::COPY_DST));
        let groups = std::array::from_fn(|i| passes[i].bind(d, &streams));
        Ok(Self {
            shape,
            sources: (0..items.len()).map(|_| Weak::new()).collect(),
            streams,
            groups,
            count: indices as u32,
        })
    }
    fn update(&mut self, q: &w::Queue, items: &[Draw]) -> Res<()> {
        let mut objects = Vec::with_capacity(items.len());
        let mut vertex = 0u32;
        let mut offset = 0u32;
        for (id, item) in items.iter().enumerate() {
            let mesh = &item.mesh;
            let key = Arc::downgrade(mesh);
            if !key.ptr_eq(&self.sources[id]) {
                if mesh
                    .indices
                    .iter()
                    .any(|&i| i as usize >= mesh.positions.len())
                {
                    return Err("invalid vertex index".into());
                }
                let indices: Vec<_> = mesh
                    .indices
                    .iter()
                    .map(|&i| [vertex + i, id as u32])
                    .collect();
                q.write_buffer(
                    &self.streams[0],
                    vertex as u64 * 12,
                    bytemuck::cast_slice(&mesh.positions),
                );
                q.write_buffer(
                    &self.streams[1],
                    offset as u64 * 8,
                    bytemuck::cast_slice(&indices),
                );
                self.sources[id] = key;
            }
            objects.push(Object {
                world: item.matrix.to_cols_array_2d(),
                first: [offset, 0, 0, 0],
            });
            offset += mesh.indices.len() as u32;
            vertex += mesh.positions.len() as u32;
        }
        q.write_buffer(&self.streams[2], 0, bytemuck::cast_slice(&objects));
        Ok(())
    }
}
/// The best adapter for work without a window. The Vulkan loader crashes when
/// one thread opens it while another opens or closes it, so the process keeps
/// one connection to the driver and never lets go of it. OpenGL starts slowly
/// and has fewer bindings, so it only steps in when asked and needed.
pub(crate) fn adapter(old: bool) -> Res<w::Adapter> {
    use std::sync::{Mutex, OnceLock};
    static OPEN: Mutex<()> = Mutex::new(());
    static MODERN: OnceLock<w::Instance> = OnceLock::new();
    static OLD: OnceLock<w::Instance> = OnceLock::new();
    let find = |list: &'static OnceLock<w::Instance>, backends| {
        let instance = {
            let _one = OPEN.lock().unwrap_or_else(|e| e.into_inner());
            list.get_or_init(|| {
                let mut about = w::InstanceDescriptor::new_without_display_handle();
                about.backends = backends;
                w::Instance::new(about)
            })
        };
        pollster::block_on(instance.request_adapter(&w::RequestAdapterOptions {
            power_preference: w::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .map_err(|e| e.to_string())
    };
    let cpu = |a: &w::Adapter| a.get_info().device_type == w::DeviceType::Cpu;
    match find(&MODERN, w::Backends::PRIMARY) {
        Ok(a) if !cpu(&a) => Ok(a),
        first if old => find(&OLD, w::Backends::GL).or(first),
        first => first,
    }
}
/// Shows whether a graphics card did its work. Metal reports a submission that
/// the driver aborted as finished, and later ones then do nothing at all. So
/// each submission also copies a new number, which only arrives when it ran.
pub(super) struct Stamp {
    from: w::Buffer,
    last: std::cell::Cell<u32>,
}
pub(super) struct Proof {
    to: w::Buffer,
    number: u32,
}
impl Stamp {
    pub(super) fn new(d: &w::Device) -> Self {
        Self {
            from: d.create_buffer(&w::BufferDescriptor {
                label: Some("stamp"),
                size: 4,
                usage: w::BufferUsages::COPY_SRC | w::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            last: std::cell::Cell::new(0x4a6f_6c74),
        }
    }
    /// Mark the work so far. Submit the encoder before marking another one.
    pub(super) fn mark(&self, d: &w::Device, q: &w::Queue, e: &mut w::CommandEncoder) -> Proof {
        let number = self.last.get().wrapping_add(1);
        self.last.set(number);
        q.write_buffer(&self.from, 0, &number.to_le_bytes());
        let to = d.create_buffer(&w::BufferDescriptor {
            label: Some("proof"),
            size: 8,
            usage: w::BufferUsages::MAP_READ | w::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        e.copy_buffer_to_buffer(&self.from, 0, &to, 0, 4);
        Proof { to, number }
    }
    /// Whether the card does anything at all.
    pub(super) fn greet(&self, d: &w::Device, q: &w::Queue) -> Res<()> {
        let mut e = d.create_command_encoder(&Default::default());
        let proof = self.mark(d, q, &mut e);
        proof.check(d, q.submit([e.finish()])).map(drop)
    }
}
impl Proof {
    /// Bring back one more number from the start of a buffer.
    pub(super) fn attach(&self, e: &mut w::CommandEncoder, from: &w::Buffer) {
        e.copy_buffer_to_buffer(from, 0, &self.to, 4, 4);
    }
    /// Wait for a submission, and return the attached number if it ran.
    pub(super) fn check(self, d: &w::Device, index: w::SubmissionIndex) -> Res<u32> {
        self.to.map_async(w::MapMode::Read, .., |_| {});
        d.poll(w::PollType::Wait {
            submission_index: Some(index),
            timeout: Some(Duration::from_secs(60)),
        })
        .map_err(|e| e.to_string())?;
        let view = self.to.get_mapped_range(..).map_err(|e| e.to_string())?;
        let word = |i: usize| u32::from_le_bytes([view[i], view[i + 1], view[i + 2], view[i + 3]]);
        if word(0) == self.number {
            Ok(word(4))
        } else {
            Err("the graphics driver stopped the work".into())
        }
    }
}
pub(super) struct Gpu {
    pub(super) name: String,
    pub(super) device: w::Device,
    pub(super) queue: w::Queue,
    pub(super) failed: Arc<AtomicBool>,
    passes: [Pass; 2],
    geometry: Option<Geometry>,
    targets: Option<[Target; 2]>,
    stamp: Stamp,
}
impl Gpu {
    pub(super) fn open() -> Res<Self> {
        let adapter = adapter(true)?;
        let info = adapter.get_info();
        if info.device_type == w::DeviceType::Cpu {
            return Err("software-only adapter".into());
        }
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))
            .map_err(|e| e.to_string())?;
        let failed = Arc::new(AtomicBool::new(false));
        let flag = failed.clone();
        device.on_uncaptured_error(Arc::new(move |e: w::Error| {
            flag.store(true, Ordering::Release);
            eprintln!("JoltCAD GPU: {e}");
        }));
        let flag = failed.clone();
        device.set_device_lost_callback(move |_, _| flag.store(true, Ordering::Release));
        let shader = device.create_shader_module(w::include_wgsl!("visibility.wgsl"));
        let passes = [
            Pass::new(
                &device,
                &shader,
                VIS,
                "visibility",
                f32::NEG_INFINITY.to_bits() as f64,
            ),
            Pass::new(&device, &shader, SHADOW, "shadow", -1e20),
        ];
        if failed.load(Ordering::Acquire) {
            return Err("pipeline creation failed".into());
        }
        let stamp = Stamp::new(&device);
        stamp.greet(&device, &queue)?;
        Ok(Self {
            name: format!("{} ({:?})", info.name, info.backend),
            stamp,
            device,
            queue,
            failed,
            passes,
            geometry: None,
            targets: None,
        })
    }
    fn sample(
        &mut self,
        items: &[Draw],
        f: &Frame,
        size: (u32, u32),
        shadow: &KeyShadow,
    ) -> Res<Samples> {
        let d = &self.device;
        let q = &self.queue;
        if self.failed.load(Ordering::Acquire) {
            return Err("device lost".into());
        }
        if size.0.max(size.1) > d.limits().max_texture_dimension_2d {
            return Err("viewport exceeds device limits".into());
        }
        if !self.geometry.as_ref().is_some_and(|g| {
            g.shape.iter().copied().eq(items
                .iter()
                .map(|o| (o.mesh.positions.len(), o.mesh.indices.len())))
        }) {
            self.geometry = Some(Geometry::new(d, &self.passes, items)?);
        }
        let geom = self.geometry.as_mut().unwrap();
        geom.update(q, items)?;
        let sizes = [size, (shadow.side as u32, shadow.side as u32)];
        if !self.targets.as_ref().is_some_and(|t| {
            t.iter()
                .zip(sizes)
                .all(|(a, (w, h))| a.texture.width() == w && a.texture.height() == h)
        }) {
            self.targets = Some(std::array::from_fn(|i| {
                Target::new(d, self.passes[i].format, sizes[i])
            }));
        }
        let targets = self.targets.as_ref().unwrap();
        let mut encoder = d.create_command_encoder(&Default::default());
        for (i, p) in self.passes.iter().enumerate() {
            q.write_buffer(
                &p.camera,
                0,
                bytemuck::bytes_of(&camera(f, sizes[i], (i == 1).then_some(shadow))),
            );
            p.draw(&mut encoder, &targets[i], &geom.groups[i], geom.count);
        }
        let proof = self.stamp.mark(d, q, &mut encoder);
        let submission = q.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        for (i, target) in targets.iter().enumerate() {
            let tx = tx.clone();
            target.read.map_async(w::MapMode::Read, .., move |r| {
                let _ = tx.send((i, r));
            });
        }
        drop(tx);
        struct Unmap<'a> {
            targets: &'a [Target; 2],
            mapped: [bool; 2],
        }
        impl Drop for Unmap<'_> {
            fn drop(&mut self) {
                for (target, &is_mapped) in self.targets.iter().zip(&self.mapped) {
                    if is_mapped {
                        target.read.unmap();
                    }
                }
            }
        }
        let mut guard = Unmap {
            targets,
            mapped: [false; 2],
        };
        if let Err(e) = d.poll(w::PollType::Wait {
            submission_index: Some(submission.clone()),
            timeout: Some(Duration::from_secs(5)),
        }) {
            while let Ok((i, Ok(()))) = rx.try_recv() {
                guard.mapped[i] = true;
            }
            return Err(e.to_string());
        }
        let mut map_err = None;
        for _ in 0..2 {
            match rx.try_recv() {
                Ok((i, Ok(()))) => guard.mapped[i] = true,
                Ok((_, Err(e))) => {
                    map_err.get_or_insert_with(|| e.to_string());
                }
                Err(e) => {
                    map_err.get_or_insert_with(|| e.to_string());
                }
            }
        }
        if let Some(e) = map_err {
            return Err(e);
        }
        if self.failed.load(Ordering::Acquire) {
            return Err("GPU submission failed".into());
        }
        if let Err(e) = proof.check(d, submission) {
            // Nothing sent to this device will run any more.
            self.failed.store(true, Ordering::Release);
            return Err(e);
        }
        let vis = targets[0].copy_mapped()?;
        let shd = targets[1].copy_mapped()?;
        Ok((vis, shd))
    }
}

thread_local! {static ENGINE:RefCell<Option<Res<Gpu>>>=const{RefCell::new(None)};}
pub(super) fn sample(
    items: &[Draw],
    f: &Frame,
    size: (usize, usize),
    shadow: &KeyShadow,
    repeated: bool,
) -> Option<Samples> {
    let pref = std::env::var_os("JOLTCAD_GPU");
    if items.is_empty()
        || items.iter().any(Draw::holed)
        || pref.as_deref() == Some(std::ffi::OsStr::new("off"))
        || (pref.as_deref() != Some(std::ffi::OsStr::new("on"))
            && (!repeated || items.iter().map(|o| o.mesh.indices.len()).sum::<usize>() < 60000))
    {
        return None;
    }
    ENGINE.with_borrow_mut(|engine| {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let gpu = engine.get_or_insert_with(Gpu::open).as_mut().ok()?;
            let res = gpu.sample(items, f, (size.0 as u32, size.1 as u32), shadow);
            let fatal = gpu.failed.load(Ordering::Acquire);
            Some((res, fatal))
        }));
        match result {
            Ok(Some((Ok(data), _))) => Some(data),
            Ok(None) => None,
            Ok(Some((Err(_), false))) => None,
            _ => {
                eprintln!("JoltCAD: GPU unavailable, using CPU");
                *engine = Some(Err("unavailable".into()));
                None
            }
        }
    })
}
pub(super) fn probe() -> Res<String> {
    let mut gpu = Gpu::open()?;
    let scene = crate::Scene::default()
        .batch("box test 1 1 1", std::path::Path::new("."))?
        .0
        .unwrap();
    let items = scene.items();
    let f = Frame::fit(
        &items,
        97,
        95,
        super::Camera::viewport(),
        None,
        super::Mode::Studio,
    );
    let key = KeyShadow::setup(&f, Vec3::new(1., 1., 1.).normalize(), true);
    let (hits, depth) = gpu.sample(&items, &f, (97, 95), &key)?;
    let center = hits[47 * 97 + 48];
    if hits[0].z != f32::NEG_INFINITY
        || !center.z.is_finite()
        || center.id != 0
        || center.first >= 36
        || !depth.iter().any(|z| *z > 0.)
    {
        return Err("GPU visibility test failed".into());
    }
    Ok(format!("{} · visibility and shadow test passed", gpu.name))
}

#[cfg(test)]
#[test]
fn work_that_never_ran_is_noticed() {
    let Ok(adapter) = adapter(false) else { return };
    let Ok((d, q)) = pollster::block_on(adapter.request_device(&Default::default())) else {
        return;
    };
    let stamp = Stamp::new(&d);
    stamp.greet(&d, &q).unwrap();
    let mut encoder = d.create_command_encoder(&Default::default());
    let lost = stamp.mark(&d, &q, &mut encoder);
    drop(encoder);
    let error = lost.check(&d, q.submit([])).unwrap_err();
    assert!(error.contains("stopped the work"), "{error}");
    stamp.greet(&d, &q).unwrap();
}
#[cfg(test)]
#[test]
#[ignore = "requires a hardware GPU. Run with cargo test --release --lib gpu_parity -- --ignored"]
fn gpu_parity() {
    use super::{Camera, Mode, cpu_samples};
    println!("{}", probe().unwrap());
    let mut gpu = Gpu::open().unwrap();
    let mut scene = crate::Scene::default();
    for (perspective, commands) in [
        (
            false,
            "box beam 2 1 .2;cone post .5 .25 1 32 @1,0,.5;mirror post left x;pattern post posts line 4 0 1 0",
        ),
        (
            true,
            "reshape beam box 1 2 .2;move left 0 2 0;rotate post 10 0 45",
        ),
        (true, "sphere ball .75 48 24 @0,-1,1"),
    ] {
        scene = scene
            .batch(commands, std::path::Path::new("."))
            .unwrap()
            .0
            .unwrap();
        let items = scene.items();
        for (w, h) in [(241, 199), (353, 271)] {
            let camera = Camera {
                perspective: Some(perspective),
                pan: vec2(0.03, -0.07),
                ..Camera::viewport()
            };
            let f = Frame::fit(&items, w, h, camera, None, Mode::Studio);
            let key = KeyShadow::setup(&f, Vec3::new(2., -1., 3.).normalize(), true);
            let (hits, shadow) = gpu.sample(&items, &f, (w as u32, h as u32), &key).unwrap();
            let (reference, depth) = cpu_samples(&items, &f, (w, h), &key);
            assert_eq!((hits.len(), shadow.len()), (reference.len(), depth.len()));
            // Hardware rasterizers snap coverage to a subpixel grid. A sliver
            // can change owner or have a large local UV shift. Bound both the
            // average weight error on matching faces and the number of outliers.
            let mut error = 0u64;
            let mut matched = 0u64;
            for (a, b) in hits.iter().zip(&reference) {
                if a.z.is_finite() && b.z.is_finite() && a.id == b.id && a.first == b.first {
                    matched += 1;
                    error += u64::from(a.b.abs_diff(b.b)) + u64::from(a.c.abs_diff(b.c));
                }
            }
            assert!(
                matched > 1000 && error < matched * 2 * 65,
                "excessive mean weight error {error} over {matched} samples"
            );
            let different = hits
                .iter()
                .zip(&reference)
                .filter(|(a, b)| {
                    a.z.is_finite() != b.z.is_finite()
                        || (b.z.is_finite()
                            && (a.id != b.id
                                || a.first != b.first
                                || (a.z - b.z).abs() > 0.05
                                || a.b.abs_diff(b.b) > 1024
                                || a.c.abs_diff(b.c) > 1024))
                })
                .count();
            assert!(
                different < hits.len() / 500,
                "{different} visibility mismatches"
            );
            let different = shadow
                .iter()
                .zip(&depth)
                .filter(|(a, b)| {
                    **a > -1e19 && !b.is_finite() || b.is_finite() && (*a - *b).abs() > 0.05
                })
                .count();
            assert!(
                different < shadow.len() / 500,
                "{different} shadow mismatches"
            );
        }
    }
}
