//! One persistent device. Pipelines, network weights and film memory survive
//! between frames, so an animation pays for setup once.
use super::{
    pack::{Frame3, Images, Vertex},
    *,
};
use crate::Mesh;
use bytemuck::{Pod, Zeroable};
use glam::Mat4;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};
use w::BufferUsages as U;
use wgpu as w;

/// Mirrors `Params` in trace.wgsl.
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Params {
    pub size: [u32; 2],
    pub first: u32,
    pub count: u32,
    pub right: [f32; 3],
    pub origin_x: f32,
    pub up: [f32; 3],
    pub origin_y: f32,
    pub eye: [f32; 3],
    pub scale: f32,
    pub center: [f32; 3],
    pub inv_distance: f32,
    pub sun_dir: [f32; 3],
    pub sun_slope: f32,
    pub sun: [f32; 3],
    pub extent: f32,
    pub sky: [f32; 3],
    pub day: f32,
    pub horizon: [f32; 3],
    pub aperture: f32,
    pub below: [f32; 3],
    pub focus: f32,
    pub env_size: [u32; 2],
    pub env_turn: f32,
    pub env_gain: f32,
    pub opaque: u32,
    pub lamps: u32,
    pub lights: u32,
    pub spare: u32,
    pub bounces: u32,
    pub seed: u32,
    pub clamp: f32,
    pub filter_width: f32,
    pub log_samples: u32,
    pub walk: u32,
    pub first_light: u32,
    pub tiles: u32,
    pub offset: [u32; 2],
    pub shutter: [f32; 2],
    pub layer: [f32; 2],
    pub pad: [f32; 2],
    pub mist: [f32; 4],
    pub sweep: [[f32; 4]; 4],
}
unsafe impl Zeroable for Params {}
unsafe impl Pod for Params {}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct Job {
    pub size: [u32; 2],
    pub corner: [u32; 2],
    pub extent: [u32; 2],
    pub keep_from: [u32; 2],
    pub keep_size: [u32; 2],
    pub threshold: f32,
    pub pitch: u32,
    pub gain: f32,
    pub look: u32,
}
unsafe impl Zeroable for Job {}
unsafe impl Pod for Job {}

/// Which pixels to bring back to the CPU.
#[derive(Clone, Copy, Default)]
pub(super) struct Want {
    pub linear: bool,
    /// Tone curve and exposure for display pixels.
    pub display: Option<(u32, f32)>,
}
/// Progress of the picture on the GPU between passes.
pub(super) struct Run {
    size: [u32; 2],
    done: u32,
    /// Largest next pass, and when noise is measured again.
    batch: u32,
    next_test: u32,
    /// Which tile list is up to date.
    current: usize,
    waiting: std::collections::VecDeque<(w::SubmissionIndex, u32, Option<w::Buffer>)>,
    last: Instant,
    clock: Instant,
    denoise: bool,
    making: Option<std::thread::JoinHandle<Res<net::Net>>>,
    timing: Timing,
}
impl Run {
    /// Leave other work out of the tracing time.
    pub fn skip(&mut self, spent: Duration) {
        self.clock += spent;
    }
}
/// What a finished frame reports besides its pixels.
#[derive(Clone, Copy, Default, Debug)]
pub(super) struct Timing {
    /// Shader compilation, only the first time a driver sees it.
    pub compile: f64,
    pub trace: f64,
    pub denoise: f64,
    pub read: f64,
    /// Mean samples per pixel after adaptive stopping.
    pub samples: f64,
}

struct Slot {
    buffer: w::Buffer,
}
/// Grow-only storage for one binding.
#[derive(Default)]
struct Pool(Option<Slot>);
impl Pool {
    fn fit(&mut self, d: &w::Device, label: &str, size: u64, usage: U) -> Res<&w::Buffer> {
        let size = size.max(512).next_multiple_of(16);
        if size > d.limits().max_storage_buffer_binding_size {
            return Err(format!(
                "{label} needs {} MB, over this GPU's limit. Reduce geometry, textures or size",
                size >> 20
            ));
        }
        if self.0.as_ref().is_none_or(|s| s.buffer.size() < size) {
            self.0 = None;
            self.0 = Some(Slot {
                buffer: d.create_buffer(&w::BufferDescriptor {
                    label: Some(label),
                    size,
                    usage,
                    mapped_at_creation: false,
                }),
            });
        }
        Ok(&self.0.as_ref().unwrap().buffer)
    }
    fn get(&self) -> &w::Buffer {
        &self.0.as_ref().expect("filled binding").buffer
    }
}

struct Pipelines {
    /// Path tracers by whether they handle clear and deep materials and fog.
    /// The first of a pair also learns where rays pay off.
    trace: [Option<[w::ComputePipeline; 2]>; 8],
    sift: w::ComputePipeline,
    schedule: w::ComputePipeline,
    average: w::ComputePipeline,
    develop: w::ComputePipeline,
}

enum Space {
    /// One structure for each group of triangles.
    Hardware {
        parts: Vec<Part>,
        tlas: w::Tlas,
    },
    Software,
}
struct Part {
    group: usize,
    size: w::BlasTriangleGeometrySizeDescriptor,
    blas: w::Blas,
}
struct World {
    corners: w::Buffer,
    space: Space,
    /// What was built, to tell which items moved since.
    built: Vec<(Arc<Mesh>, Mat4)>,
    moving: Vec<bool>,
    runs: Vec<(usize, usize)>,
    glowing: Vec<u32>,
    groups: [usize; 5],
}

/// Entries in the shader's array of texture views, two for each image.
const VIEWS: usize = 2048;

pub(super) struct Engine {
    pub name: String,
    pub hardware: bool,
    device: w::Device,
    queue: w::Queue,
    failed: Arc<AtomicBool>,
    pipes: Pipelines,
    /// Derived layouts have no arrays, so the tracer states its own.
    layout: w::PipelineLayout,
    module: w::ShaderModule,
    tracer: w::ShaderModule,
    /// Which path tracer the loaded scene needs.
    kind: usize,
    pub images: Images,
    /// Texture views when the adapter has arrays of them, and their sampler.
    views: Vec<w::TextureView>,
    sampler: Option<w::Sampler>,
    uploaded: usize,
    /// Materials, objects, images, texels, lamps, picks, dome, dome table, nodes.
    data: [Pool; 9],
    film: Pool,
    even: Pool,
    guide: Pool,
    /// What each kind of light sample has been worth, for every pixel.
    stats: Pool,
    clean: Pool,
    display: Pool,
    lists: [Pool; 2],
    args: w::Buffer,
    readback: Pool,
    world: Option<World>,
    net: Option<net::Net>,
}
fn usage() -> U {
    U::STORAGE | U::COPY_DST | U::COPY_SRC
}

impl Engine {
    pub fn open(software: bool) -> Res<Self> {
        let mut about = w::InstanceDescriptor::new_without_display_handle();
        // OpenGL has too few bindings and is slow to start.
        about.backends = w::Backends::PRIMARY;
        let instance = w::Instance::new(about);
        let adapter = pollster::block_on(instance.request_adapter(&w::RequestAdapterOptions {
            power_preference: w::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .map_err(|e| e.to_string())?;
        let info = adapter.get_info();
        if info.device_type == w::DeviceType::Cpu {
            return Err("software-only adapter".into());
        }
        let limits = adapter.limits();
        if limits.max_storage_buffers_per_shader_stage < 14 {
            return Err("adapter offers too few storage bindings".into());
        }
        let hardware = !software
            && adapter
                .features()
                .contains(w::Features::EXPERIMENTAL_RAY_QUERY);
        let mut features = w::Features::empty();
        if hardware {
            features |= w::Features::EXPERIMENTAL_RAY_QUERY;
        }
        let arrays = w::Features::TEXTURE_BINDING_ARRAY
            | w::Features::SAMPLED_TEXTURE_AND_STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING
            | w::Features::PARTIALLY_BOUND_BINDING_ARRAY;
        let units = !software
            && adapter.features().contains(arrays)
            && limits.max_binding_array_elements_per_shader_stage >= VIEWS as u32
            && limits.max_texture_dimension_2d >= 16384;
        if units {
            features |= arrays;
        }
        if !software && net::supported(&adapter) {
            features |= w::Features::EXPERIMENTAL_COOPERATIVE_MATRIX | w::Features::SHADER_F16;
        }
        let (device, queue) = pollster::block_on(adapter.request_device(&w::DeviceDescriptor {
            label: Some("JoltCAD render"),
            required_features: features,
            required_limits: limits,
            // SAFETY: only ray queries and cooperative matrices are requested.
            // Buffers keep wgpu's initialization tracking.
            experimental_features: if !features.is_empty() {
                unsafe { w::ExperimentalFeatures::enabled() }
            } else {
                w::ExperimentalFeatures::disabled()
            },
            memory_hints: w::MemoryHints::MemoryUsage,
            trace: w::Trace::Off,
        }))
        .map_err(|e| e.to_string())?;
        let failed = Arc::new(AtomicBool::new(false));
        let flag = failed.clone();
        device.on_uncaptured_error(Arc::new(move |e: w::Error| {
            flag.store(true, Ordering::Release);
            eprintln!("JoltCAD render: {e}");
        }));
        let flag = failed.clone();
        device.set_device_lost_callback(move |_, _| flag.store(true, Ordering::Release));
        let mut source = String::new();
        if units {
            source += include_str!("units.wgsl");
        }
        // Directives come first in a module.
        source = match hardware {
            true => include_str!("query.wgsl").replacen("enable wgpu_ray_query;", "", 1) + &source,
            false => include_str!("bvh.wgsl").to_string() + &source,
        };
        if !units {
            source += include_str!("texels.wgsl");
        }
        let mut head = String::new();
        if hardware {
            head += "enable wgpu_ray_query;\n";
        }
        if units {
            source = source.replacen("enable wgpu_binding_array;", "", 1);
            head += "enable wgpu_binding_array;\n";
        }
        let source = head + &source + include_str!("trace.wgsl");
        let tracer = w::ShaderModuleDescriptor {
            label: Some("path tracer"),
            source: w::ShaderSource::Wgsl(source.into()),
        };
        // Bounds and loop checks made tracing ten times slower. Packed scenes
        // are validated on the CPU, and debug builds keep the checks.
        let tracer = if cfg!(debug_assertions) {
            device.create_shader_module(tracer)
        } else {
            unsafe {
                device.create_shader_module_trusted(tracer, w::ShaderRuntimeChecks::unchecked())
            }
        };
        let module = device.create_shader_module(w::include_wgsl!("film.wgsl"));
        let pipes = Pipelines {
            trace: Default::default(),
            sift: pipeline(&device, &module, "sift"),
            schedule: pipeline(&device, &module, "schedule"),
            average: pipeline(&device, &module, "average"),
            develop: pipeline(&device, &module, "develop"),
        };
        let layout = layout(&device, hardware, units);
        let args = device.create_buffer(&w::BufferDescriptor {
            label: Some("dispatch"),
            size: 16,
            usage: usage() | U::INDIRECT,
            mapped_at_creation: false,
        });
        let sampler = units.then(|| {
            device.create_sampler(&w::SamplerDescriptor {
                label: Some("tiled"),
                address_mode_u: w::AddressMode::Repeat,
                address_mode_v: w::AddressMode::Repeat,
                mag_filter: w::FilterMode::Linear,
                min_filter: w::FilterMode::Linear,
                mipmap_filter: w::MipmapFilterMode::Linear,
                ..Default::default()
            })
        });
        if failed.load(Ordering::Acquire) {
            return Err("render pipeline failed".into());
        }
        Ok(Self {
            name: format!("{} ({:?})", info.name, info.backend),
            hardware,
            device,
            queue,
            failed,
            pipes,
            tracer,
            layout,
            kind: 0,
            module,
            images: Images::new(units),
            views: Vec::new(),
            sampler,
            uploaded: 0,
            data: Default::default(),
            film: Pool::default(),
            even: Pool::default(),
            guide: Pool::default(),
            stats: Pool::default(),
            clean: Pool::default(),
            display: Pool::default(),
            lists: Default::default(),
            args,
            readback: Pool::default(),
            world: None,
            net: None,
        })
    }
    fn alive(&self) -> Res<()> {
        if self.failed.load(Ordering::Acquire) {
            return Err("GPU render failed".into());
        }
        Ok(())
    }
    fn wait(&self, index: w::SubmissionIndex) -> Res<()> {
        self.device
            .poll(w::PollType::Wait {
                submission_index: Some(index),
                timeout: Some(Duration::from_secs(60)),
            })
            .map_err(|e| e.to_string())?;
        self.alive()
    }
    fn store<T: Pod>(&mut self, slot: usize, label: &str, data: &[T]) -> Res<()> {
        let bytes: &[u8] = bytemuck::cast_slice(data);
        let buffer = self.data[slot].fit(&self.device, label, bytes.len() as u64, usage())?;
        if !bytes.is_empty() {
            self.queue.write_buffer(buffer, 0, bytes);
        }
        Ok(())
    }
    /// Move new images into textures.
    fn hang(&mut self) -> Res<()> {
        let fresh = self.images.fresh.as_mut().map(std::mem::take);
        for image in fresh.into_iter().flatten() {
            if self.views.len() + 2 > VIEWS {
                return Err(format!("more than {} images in one render", VIEWS / 2));
            }
            let (plain, decoded, bytes) = if image.gray {
                (w::TextureFormat::R8Unorm, w::TextureFormat::R8Unorm, 1)
            } else {
                let srgb = w::TextureFormat::Rgba8UnormSrgb;
                (w::TextureFormat::Rgba8Unorm, srgb, 4)
            };
            let size = |level: u32| w::Extent3d {
                width: (image.size[0] >> level).max(1),
                height: (image.size[1] >> level).max(1),
                depth_or_array_layers: 1,
            };
            let formats = [decoded];
            let texture = self.device.create_texture(&w::TextureDescriptor {
                label: Some("image"),
                size: size(0),
                mip_level_count: image.data.len() as u32,
                sample_count: 1,
                dimension: w::TextureDimension::D2,
                format: plain,
                usage: w::TextureUsages::TEXTURE_BINDING | w::TextureUsages::COPY_DST,
                view_formats: if image.gray { &[] } else { &formats },
            });
            for (level, data) in image.data.iter().enumerate() {
                let size = size(level as u32);
                self.queue.write_texture(
                    w::TexelCopyTextureInfo {
                        texture: &texture,
                        mip_level: level as u32,
                        origin: w::Origin3d::ZERO,
                        aspect: w::TextureAspect::All,
                    },
                    data,
                    w::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(size.width * bytes),
                        rows_per_image: None,
                    },
                    size,
                );
            }
            for format in [plain, decoded] {
                self.views
                    .push(texture.create_view(&w::TextureViewDescriptor {
                        format: Some(format),
                        ..Default::default()
                    }));
            }
            // Large scenes would otherwise stage every image at once.
            self.queue.submit([]);
        }
        self.alive()
    }
    /// Upload one posed frame and build its acceleration structure.
    pub fn load(
        &mut self,
        items: &[Draw],
        frame: &Frame3,
        dome: Option<&pack::Packed>,
        moving: Vec<bool>,
    ) -> Res<()> {
        self.kind = usize::from(frame.opaque != frame.triangles) | usize::from(frame.deep) << 1;
        self.store(0, "materials", &frame.materials)?;
        self.store(1, "objects", &frame.objects)?;
        self.hang()?;
        let texels = std::mem::take(&mut self.images.texels);
        if self.uploaded != texels.len() + self.images.table.len() {
            let table = std::mem::take(&mut self.images.table);
            let result = self
                .store(2, "image table", &table)
                .and_then(|()| self.store(3, "images", &texels));
            self.images.table = table;
            self.uploaded = texels.len() + self.images.table.len();
            self.images.texels = texels;
            result?;
        } else {
            self.images.texels = texels;
        }
        self.store(4, "lights", &frame.tree.0)?;
        if let Some((texels, table)) = dome {
            self.store(6, "sky", texels)?;
            self.store(7, "sky table", table)?;
        } else if self.data[6].0.is_none() {
            self.store::<[f32; 4]>(6, "sky", &[])?;
            self.store::<[f32; 2]>(7, "sky table", &[])?;
        }
        if let Some(world) = self.world.as_mut().filter(|w| {
            w.groups == frame.groups && w.runs == frame.runs && w.glowing == frame.glowing
        }) {
            let still = items.iter().zip(&world.built).all(|(d, b)| same(d, b));
            if still {
                return Ok(());
            }
            if let Space::Hardware { parts, tlas } = &world.space {
                for g in [1, 3] {
                    let (first, end) = (frame.groups[g], frame.groups[g + 1]);
                    let row = size_of::<Vertex>() as u64 * 3;
                    let Some(size) = w::BufferSize::new((end - first) as u64 * row) else {
                        continue;
                    };
                    let mut view = self
                        .queue
                        .write_buffer_with(&world.corners, first as u64 * row, size)
                        .ok_or("GPU upload failed")?;
                    let mut bytes = view.slice(..);
                    let start = bytes.as_raw_element_ptr();
                    // SAFETY: the staging memory is exclusive, lives for this
                    // block, spans these vertices and is suitably aligned.
                    // `corners` only writes, and Vertex is plain data.
                    let out = unsafe {
                        std::slice::from_raw_parts_mut(
                            start.cast::<Vertex>().as_ptr(),
                            (end - first) * 3,
                        )
                    };
                    frame.corners(items, first, out);
                }
                let moved = parts.iter().filter(|p| p.group % 2 == 1);
                build(
                    &self.device,
                    &self.queue,
                    &world.corners,
                    frame,
                    moved,
                    tlas,
                );
                world.built = items.iter().map(|d| (d.mesh.clone(), d.matrix)).collect();
                return self.alive();
            }
        }
        // Release the previous frame first. Peak memory stays at one copy.
        self.world = None;
        let count = frame.triangles * 3;
        let size = (count * size_of::<Vertex>()) as u64;
        if size > self.device.limits().max_storage_buffer_binding_size {
            return Err(format!(
                "{} triangles exceed this GPU's storage limit",
                frame.triangles
            ));
        }
        let corners = self.device.create_buffer(&w::BufferDescriptor {
            label: Some("corners"),
            size,
            usage: U::STORAGE
                | U::COPY_DST
                | if self.hardware {
                    U::BLAS_INPUT
                } else {
                    U::empty()
                },
            mapped_at_creation: true,
        });
        {
            let mut view = corners
                .get_mapped_range_mut(..)
                .map_err(|e| e.to_string())?;
            let mut bytes = view.slice(..);
            let start = bytes.as_raw_element_ptr();
            // SAFETY: the mapping is exclusive, lives for this block, spans
            // `count` vertices and is at least 8-byte aligned. `corners` only
            // writes, and Vertex is plain data.
            let out =
                unsafe { std::slice::from_raw_parts_mut(start.cast::<Vertex>().as_ptr(), count) };
            frame.corners(items, 0, out);
        }
        corners.unmap();
        let space = if self.hardware {
            self.accelerate(&corners, frame)?
        } else {
            let mut nodes = Vec::new();
            nodes.extend_from_slice(bytemuck::cast_slice::<_, u8>(&frame.nodes));
            self.store(8, "hierarchy", &nodes)?;
            Space::Software
        };
        self.world = Some(World {
            corners,
            space,
            built: items.iter().map(|d| (d.mesh.clone(), d.matrix)).collect(),
            moving,
            runs: frame.runs.clone(),
            glowing: frame.glowing.clone(),
            groups: frame.groups,
        });
        self.alive()
    }
    fn accelerate(&self, corners: &w::Buffer, frame: &Frame3) -> Res<Space> {
        let mut parts = Vec::new();
        for (group, ends) in frame.groups.windows(2).enumerate() {
            let count = ends[1] - ends[0];
            if count == 0 {
                continue;
            }
            // Instances have 24 bits for the index of their first triangle.
            if count as u64 > self.device.limits().max_blas_primitive_count as u64
                || ends[0] >= 1 << 24
            {
                return Err("too many triangles for this GPU's ray tracing hardware".into());
            }
            let size = w::BlasTriangleGeometrySizeDescriptor {
                vertex_format: w::VertexFormat::Float32x3,
                vertex_count: count as u32 * 3,
                index_format: None,
                index_count: None,
                flags: w::AccelerationStructureGeometryFlags::OPAQUE,
            };
            let blas = self.device.create_blas(
                &w::CreateBlasDescriptor {
                    label: Some("triangles"),
                    flags: w::AccelerationStructureFlags::PREFER_FAST_TRACE,
                    update_mode: w::AccelerationStructureUpdateMode::Build,
                },
                w::BlasGeometrySizeDescriptors::Triangles {
                    descriptors: vec![size.clone()],
                },
            );
            parts.push(Part { group, size, blas });
        }
        let mut tlas = self.device.create_tlas(&w::CreateTlasDescriptor {
            label: Some("scene"),
            max_instances: 4,
            flags: w::AccelerationStructureFlags::PREFER_FAST_TRACE,
            update_mode: w::AccelerationStructureUpdateMode::Build,
        });
        const IDENTITY: [f32; 12] = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.];
        for (k, part) in parts.iter().enumerate() {
            // Shadow rays look for opaque triangles first.
            tlas[k] = Some(w::TlasInstance::new(
                &part.blas,
                IDENTITY,
                frame.groups[part.group] as u32,
                1 << (part.group / 2),
            ));
        }
        build(
            &self.device,
            &self.queue,
            corners,
            frame,
            parts.iter(),
            &tlas,
        );
        Ok(Space::Hardware { parts, tlas })
    }
    /// Which items changed since the last frame, or in any frame before it
    /// with the same parts. Those are kept apart so the rest can stay.
    pub fn moving(&self, items: &[Draw]) -> Vec<bool> {
        match &self.world {
            Some(w) if self.hardware && w.built.len() == items.len() => items
                .iter()
                .zip(w.built.iter().zip(&w.moving))
                .map(|(d, (b, moved))| *moved || !same(d, b))
                .collect(),
            _ => vec![false; items.len()],
        }
    }
    fn bind(
        &self,
        pipe: &w::ComputePipeline,
        group: u32,
        items: &[(u32, w::BindingResource)],
    ) -> w::BindGroup {
        bind(&self.device, pipe, group, items)
    }

    /// Prepare an empty picture.
    pub fn begin(&mut self, size: [u32; 2], denoise: bool) -> Res<Run> {
        let clock = Instant::now();
        let [width, height] = size;
        let pixels = width as u64 * height as u64;
        let grid = [width.div_ceil(8), height.div_ceil(8)];
        let tiles = grid[0] * grid[1];
        let d = &self.device;
        for (pool, label, size) in [
            (&mut self.film, "film", 16),
            (&mut self.even, "half film", 16),
            (&mut self.guide, "guides", 32),
            (&mut self.clean, "image", 16),
            (&mut self.display, "display", 4),
        ] {
            pool.fit(d, label, pixels * size, usage())?;
        }
        self.stats
            .fit(d, "ray budgets", tiles as u64 * 80, usage())?;
        for list in &mut self.lists {
            list.fit(d, "tiles", (tiles as u64 + 1) * 4, usage())?;
        }
        // The denoiser gets ready on another thread while samples arrive.
        let making = (denoise && self.net.is_none()).then(|| {
            let (d, q, module) = (d.clone(), self.queue.clone(), self.module.clone());
            std::thread::spawn(move || net::Net::new(&d, &q, &module))
        });
        let mut list = Vec::with_capacity(tiles as usize + 1);
        list.push(tiles);
        // Visit tiles in Morton order. Neighbors then share cache lines.
        let mut order: Vec<_> = (0..grid[1])
            .flat_map(|y| (0..grid[0]).map(move |x| x | y << 16))
            .collect();
        order.sort_by_key(|&t| morton(t & 0xffff) | morton(t >> 16) << 1);
        list.extend(order);
        let q = &self.queue;
        q.write_buffer(self.lists[0].get(), 0, bytemuck::cast_slice(&list));
        q.write_buffer(
            &self.args,
            0,
            bytemuck::cast_slice(&[tiles.min(16384), tiles.div_ceil(16384), 1, 0]),
        );
        Ok(Run {
            size,
            done: 0,
            batch: 4,
            next_test: 16,
            current: 0,
            waiting: Default::default(),
            last: Instant::now(),
            clock,
            denoise,
            making,
            timing: Timing::default(),
        })
    }
    fn job(&self, size: [u32; 2], threshold: f32, want: Want) -> w::Buffer {
        self.uniform(bytemuck::bytes_of(&Job {
            size,
            threshold,
            gain: want.display.map_or(0., |v| v.1),
            look: want.display.map_or(0, |v| v.0),
            ..Default::default()
        }))
    }
    fn uniform(&self, bytes: &[u8]) -> w::Buffer {
        let b = self.device.create_buffer(&w::BufferDescriptor {
            label: Some("settings"),
            size: bytes.len() as u64,
            usage: U::UNIFORM | U::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&b, 0, bytes);
        b
    }
    /// Add samples of the loaded scene, up to a total or until every tile
    /// meets the threshold.
    pub fn sample(&mut self, r: &mut Run, mut p: Params, samples: u32, threshold: f32) -> Res<()> {
        let (d, q) = (&self.device, &self.queue);
        let tiles = p.size[0].div_ceil(8) * p.size[1].div_ceil(8);
        let kind = self.kind | usize::from(p.mist[3] > 0.) << 2;
        if self.pipes.trace[kind].is_none() {
            let started = Instant::now();
            let on = |bit: usize| f64::from(u8::from(kind & bit != 0));
            let make = |learn: bool| {
                d.create_compute_pipeline(&w::ComputePipelineDescriptor {
                    label: Some("path tracer"),
                    layout: Some(&self.layout),
                    module: &self.tracer,
                    entry_point: Some("main"),
                    compilation_options: w::PipelineCompilationOptions {
                        constants: &[
                            ("CLEAR", on(1)),
                            ("DEEP", on(2)),
                            ("FOG", on(4)),
                            ("LEARN", f64::from(u8::from(learn))),
                        ],
                        // Every lane writes its row before anyone reads it.
                        zero_initialize_workgroup_memory: false,
                    },
                    cache: None,
                })
            };
            let pair = std::thread::scope(|s| {
                let other = s.spawn(|| make(false));
                let learning = make(true);
                other.join().map(|steady| [learning, steady])
            });
            self.pipes.trace[kind] = Some(pair.map_err(|_| "shader setup stopped")?);
            r.timing.compile += seconds(started);
            r.clock += started.elapsed();
        }
        let tracers = self.pipes.trace[kind].as_ref().unwrap();
        let world = self.world.as_ref().ok_or("no geometry loaded")?;
        let empty = d
            .create_texture(&w::TextureDescriptor {
                label: Some("blank"),
                size: w::Extent3d::default(),
                mip_level_count: 1,
                sample_count: 1,
                dimension: w::TextureDimension::D2,
                format: w::TextureFormat::R8Unorm,
                usage: w::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let blank = [&empty];
        let space = match &world.space {
            Space::Hardware { tlas, .. } => tlas.as_binding(),
            Space::Software => self.data[8].get().as_entire_binding(),
        };
        let views: Vec<_> = self.views.iter().collect();
        let mut entries = vec![(0, space)];
        if let Some(sampler) = &self.sampler {
            // An array needs one entry even when nothing is textured.
            let some: &[_] = if views.is_empty() { &blank } else { &views };
            entries.push((1, w::BindingResource::TextureViewArray(some)));
            entries.push((2, w::BindingResource::Sampler(sampler)));
        }
        let space = self.bind(&tracers[0], 1, &entries);
        let job = self.job(p.size, threshold, Want::default());
        let groups: Vec<_> = (0..2)
            .map(|i| {
                let (from, to) = (self.lists[i].get(), self.lists[1 - i].get());
                (
                    self.bind(
                        &self.pipes.sift,
                        0,
                        &[
                            (0, job.as_entire_binding()),
                            (1, self.film.get().as_entire_binding()),
                            (2, self.even.get().as_entire_binding()),
                            (4, from.as_entire_binding()),
                            (5, to.as_entire_binding()),
                            (6, self.args.as_entire_binding()),
                        ],
                    ),
                    self.bind(
                        &self.pipes.schedule,
                        0,
                        &[
                            (5, to.as_entire_binding()),
                            (6, self.args.as_entire_binding()),
                        ],
                    ),
                )
            })
            .collect();
        // Passes up to this sample count gather evidence for ray budgets.
        const LEARNED: u32 = 32;
        let adaptive = threshold > 0.;
        // Noise tests at growing intervals. The GPU shortens its own tile list,
        // so the CPU only reads the outcome later, to stop early.
        while r.done < samples {
            operation::checkpoint()?;
            self.alive()?;
            let until = if adaptive { r.next_test } else { samples };
            let count = run(r.done, until.min(samples), r.batch);
            let tracer = &tracers[usize::from(r.done >= LEARNED)];
            p.first = r.done;
            p.count = count;
            p.tiles = tiles;
            let params = self.uniform(bytemuck::bytes_of(&p));
            let mut bindings = vec![
                (0, params.as_entire_binding()),
                (1, world.corners.as_entire_binding()),
            ];
            for (slot, binding) in [(1, 2), (0, 3), (2, 4), (3, 5), (4, 6), (6, 8), (7, 9)] {
                bindings.push((binding, self.data[slot].get().as_entire_binding()));
            }
            bindings.extend([
                (7, self.stats.get().as_entire_binding()),
                (10, self.lists[r.current].get().as_entire_binding()),
                (11, self.film.get().as_entire_binding()),
                (12, self.even.get().as_entire_binding()),
                (13, self.guide.get().as_entire_binding()),
            ]);
            let group = self.bind(tracer, 0, &bindings);
            let mut encoder = d.create_command_encoder(&Default::default());
            {
                let mut pass = encoder.begin_compute_pass(&Default::default());
                pass.set_pipeline(tracer);
                pass.set_bind_group(0, &group, &[]);
                pass.set_bind_group(1, &space, &[]);
                pass.dispatch_workgroups_indirect(&self.args, 0);
            }
            r.done += count;
            let mut status = None;
            if adaptive && r.done == r.next_test && r.done < samples {
                // 16, 24, 32, 48, 64, 96 and so on keep runs aligned.
                r.next_test = if r.done.is_power_of_two() {
                    r.done * 3 / 2
                } else {
                    r.done.next_power_of_two()
                };
                // Sifting cannot read its own dispatch size while counting.
                let mut pass = encoder.begin_compute_pass(&Default::default());
                pass.set_pipeline(&self.pipes.sift);
                pass.set_bind_group(0, &groups[r.current].0, &[]);
                pass.dispatch_workgroups(tiles.min(16384), tiles.div_ceil(16384), 1);
                pass.set_pipeline(&self.pipes.schedule);
                pass.set_bind_group(0, &groups[r.current].1, &[]);
                pass.dispatch_workgroups(1, 1, 1);
                drop(pass);
                let left = d.create_buffer(&w::BufferDescriptor {
                    label: Some("status"),
                    size: 16,
                    usage: U::MAP_READ | U::COPY_DST,
                    mapped_at_creation: false,
                });
                encoder.copy_buffer_to_buffer(self.lists[1 - r.current].get(), 0, &left, 0, 4);
                status = Some(left);
                r.current = 1 - r.current;
            }
            let index = q.submit([encoder.finish()]);
            r.waiting.push_back((index, count, status));
            // Two submissions in flight hide the round trip to the CPU.
            if r.waiting.len() > 1 {
                let (index, count, status) = r.waiting.pop_front().unwrap();
                let left = match status {
                    Some(status) => self.peek(&status, index)?,
                    None => {
                        self.wait(index)?;
                        1
                    }
                };
                if left == 0 {
                    break;
                }
                let now = Instant::now();
                r.batch = pace(count, now.duration_since(r.last).as_secs_f64());
                r.last = now;
            }
        }
        Ok(())
    }
    /// Denoise, map to the display and bring the picture back.
    pub fn finish(&mut self, mut r: Run, want: Want) -> Res<(Vec<[f32; 4]>, Vec<u32>, Timing)> {
        if let Some((index, ..)) = r.waiting.pop_back() {
            self.wait(index)?;
        }
        let mut timing = r.timing;
        timing.trace = seconds(r.clock);
        let pixels = r.size[0] as u64 * r.size[1] as u64;
        let grid = [r.size[0].div_ceil(8), r.size[1].div_ceil(8)];
        let job = self.job(r.size, 0., want);
        let (d, q) = (&self.device, &self.queue);
        let clock = Instant::now();
        if r.denoise {
            if let Some(net) = r.making.take() {
                self.net = Some(net.join().map_err(|_| "denoiser setup stopped")??);
            }
            let net = self.net.as_mut().unwrap();
            net.run(
                d,
                q,
                r.size,
                [self.film.get(), self.guide.get(), self.clean.get()],
            )?;
        } else {
            let average = self.bind(
                &self.pipes.average,
                0,
                &[
                    (0, job.as_entire_binding()),
                    (1, self.film.get().as_entire_binding()),
                    (9, self.clean.get().as_entire_binding()),
                ],
            );
            let mut encoder = d.create_command_encoder(&Default::default());
            {
                let mut pass = encoder.begin_compute_pass(&Default::default());
                pass.set_pipeline(&self.pipes.average);
                pass.set_bind_group(0, &average, &[]);
                pass.dispatch_workgroups(grid[0], grid[1], 1);
            }
            q.submit([encoder.finish()]);
        }
        if want.display.is_some() {
            let group = self.bind(
                &self.pipes.develop,
                0,
                &[
                    (0, job.as_entire_binding()),
                    (9, self.clean.get().as_entire_binding()),
                    (10, self.display.get().as_entire_binding()),
                ],
            );
            let mut encoder = d.create_command_encoder(&Default::default());
            {
                let mut pass = encoder.begin_compute_pass(&Default::default());
                pass.set_pipeline(&self.pipes.develop);
                pass.set_bind_group(0, &group, &[]);
                pass.dispatch_workgroups(grid[0], grid[1], 1);
            }
            q.submit([encoder.finish()]);
        }
        let index = q.submit([]);
        self.wait(index)?;
        timing.denoise = seconds(clock);
        let clock = Instant::now();
        let image = match want.linear {
            true => self.read(0, pixels)?,
            false => Vec::new(),
        };
        let display = match want.display {
            Some(_) => self.read(3, pixels)?,
            None => Vec::new(),
        };
        timing.read = seconds(clock);
        timing.samples = r.done as f64;
        Ok((image, display, timing))
    }
    /// Object ID, distance and summed surface color of each pixel's first hit.
    pub fn guides(&mut self, size: [u32; 2]) -> Res<Vec<(u32, f32, Vec3)>> {
        let pixels = size[0] as u64 * size[1] as u64;
        let ids: Vec<[f32; 4]> = self.read(1, pixels * 2)?;
        let depth: Vec<[f32; 4]> = self.read(2, pixels)?;
        Ok(ids
            .as_chunks::<2>()
            .0
            .iter()
            .zip(depth)
            .map(|(g, e)| (g[0][3].to_bits(), e[3], vec3(g[0][0], g[0][1], g[0][2])))
            .collect())
    }
    fn peek(&self, status: &w::Buffer, index: w::SubmissionIndex) -> Res<u32> {
        let (tx, rx) = mpsc::channel();
        status.map_async(w::MapMode::Read, .., move |r| {
            let _ = tx.send(r);
        });
        self.wait(index)?;
        rx.try_recv()
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        let n = {
            let view = status.get_mapped_range(..4).map_err(|e| e.to_string())?;
            u32::from_le_bytes([view[0], view[1], view[2], view[3]])
        };
        status.unmap();
        Ok(n)
    }
    fn read<T: Pod>(&mut self, source: usize, count: u64) -> Res<Vec<T>> {
        let size = count * size_of::<T>() as u64;
        self.readback
            .fit(&self.device, "readback", size, U::MAP_READ | U::COPY_DST)?;
        let to = self.readback.get();
        let from = [&self.clean, &self.guide, &self.even, &self.display][source].get();
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(from, 0, to, 0, size);
        let index = self.queue.submit([encoder.finish()]);
        let (tx, rx) = mpsc::channel();
        to.map_async(w::MapMode::Read, ..size, move |r| {
            let _ = tx.send(r);
        });
        self.wait(index)?;
        rx.try_recv()
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        let out = {
            let view = to.get_mapped_range(..size).map_err(|e| e.to_string())?;
            bytemuck::cast_slice(&view).to_vec()
        };
        to.unmap();
        Ok(out)
    }
}
fn same(d: &Draw, (mesh, matrix): &(Arc<Mesh>, Mat4)) -> bool {
    Arc::ptr_eq(&d.mesh, mesh) && d.matrix == *matrix
}
/// Build the given parts from their vertices, then the scene over all parts.
fn build<'a>(
    d: &w::Device,
    q: &w::Queue,
    corners: &w::Buffer,
    frame: &Frame3,
    parts: impl Iterator<Item = &'a Part>,
    tlas: &w::Tlas,
) {
    let entries: Vec<_> = parts
        .map(|part| w::BlasBuildEntry {
            blas: &part.blas,
            geometry: w::BlasGeometries::TriangleGeometries(vec![w::BlasTriangleGeometry {
                size: &part.size,
                vertex_buffer: corners,
                first_vertex: frame.groups[part.group] as u32 * 3,
                vertex_stride: size_of::<Vertex>() as u64,
                index_buffer: None,
                first_index: None,
                transform_buffer: None,
                transform_buffer_offset: None,
            }]),
        })
        .collect();
    let mut encoder = d.create_command_encoder(&Default::default());
    encoder.build_acceleration_structures(entries.iter(), [tlas]);
    q.submit([encoder.finish()]);
}
/// Samples in the next pass. Low discrepancy sequences cover a pixel evenly in
/// runs of a power of two that start at a multiple of their length.
fn run(done: u32, until: u32, budget: u32) -> u32 {
    let most = budget.min(until - done);
    let aligned = if done == 0 {
        most
    } else {
        done.isolate_lowest_one()
    };
    let length = 1 << most.min(aligned).ilog2();
    length.max(2)
}
/// Aim each submission at a tenth of a second. The display stays responsive
/// and slow adapters keep well inside driver timeouts.
fn pace(count: u32, spent: f64) -> u32 {
    let next = count as f64 * (0.1 / spent.max(1e-4)).clamp(0.25, 4.);
    (next as u32).clamp(2, 256)
}
fn seconds(t: Instant) -> f64 {
    t.elapsed().as_secs_f64()
}
fn morton(v: u32) -> u32 {
    let mut v = v & 0xffff;
    v = (v | (v << 8)) & 0x00ff00ff;
    v = (v | (v << 4)) & 0x0f0f0f0f;
    v = (v | (v << 2)) & 0x33333333;
    (v | (v << 1)) & 0x55555555
}
/// Bindings of the path tracer.
fn layout(d: &w::Device, hardware: bool, units: bool) -> w::PipelineLayout {
    let buffer = |ty| w::BindingType::Buffer {
        ty,
        has_dynamic_offset: false,
        min_binding_size: None,
    };
    let storage = |read_only| buffer(w::BufferBindingType::Storage { read_only });
    let group = |items: Vec<w::BindingType>, array: Option<u32>| {
        let entries: Vec<_> = (0..)
            .zip(items)
            .map(|(binding, ty)| w::BindGroupLayoutEntry {
                binding,
                visibility: w::ShaderStages::COMPUTE,
                ty,
                count: std::num::NonZeroU32::new(VIEWS as u32).filter(|_| array == Some(binding)),
            })
            .collect();
        d.create_bind_group_layout(&w::BindGroupLayoutDescriptor {
            label: Some("path tracer"),
            entries: &entries,
        })
    };
    let mut data = vec![buffer(w::BufferBindingType::Uniform)];
    data.extend((1..14).map(|i| storage(!matches!(i, 7 | 11..))));
    let mut space = vec![if hardware {
        w::BindingType::AccelerationStructure {
            vertex_return: false,
        }
    } else {
        storage(true)
    }];
    if units {
        space.push(w::BindingType::Texture {
            sample_type: w::TextureSampleType::Float { filterable: true },
            view_dimension: w::TextureViewDimension::D2,
            multisampled: false,
        });
        space.push(w::BindingType::Sampler(w::SamplerBindingType::Filtering));
    }
    let (data, space) = (group(data, None), group(space, Some(1)));
    d.create_pipeline_layout(&w::PipelineLayoutDescriptor {
        label: Some("path tracer"),
        bind_group_layouts: &[Some(&data), Some(&space)],
        ..Default::default()
    })
}
pub(super) fn pipeline(d: &w::Device, m: &w::ShaderModule, entry: &str) -> w::ComputePipeline {
    d.create_compute_pipeline(&w::ComputePipelineDescriptor {
        label: Some(entry),
        layout: None,
        module: m,
        entry_point: Some(entry),
        compilation_options: Default::default(),
        cache: None,
    })
}
pub(super) fn bind(
    d: &w::Device,
    pipe: &w::ComputePipeline,
    group: u32,
    items: &[(u32, w::BindingResource)],
) -> w::BindGroup {
    let entries: Vec<_> = items
        .iter()
        .map(|(binding, resource)| w::BindGroupEntry {
            binding: *binding,
            resource: resource.clone(),
        })
        .collect();
    d.create_bind_group(&w::BindGroupDescriptor {
        label: None,
        layout: &pipe.get_bind_group_layout(group),
        entries: &entries,
    })
}
