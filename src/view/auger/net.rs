//! A convolutional denoiser on the same device as the tracer. The published
//! Open Image Denoise weights (Apache 2.0, see weights/LICENSE.txt) run in
//! our own kernels, without its library or a second copy of the image.
use super::{
    device::{Job, bind, pipeline},
    *,
};
use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;
use w::BufferUsages as U;
use wgpu as w;
#[path = "tensor.rs"]
mod tensor;
pub(super) use tensor::supported;

const WEIGHTS: &[u8] = include_bytes!("weights/rt_hdr_calb_cnrm.tza");
/// Pixels that can influence a result, rounded up to the pooling grid.
const OVERLAP: usize = 96;
const ALIGN: usize = 16;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Layer {
    size: [u32; 2],
    blocks: u32,
    kernel: u32,
    a_width: u32,
    a_blocks: u32,
    a_shift: u32,
    b_blocks: u32,
    stride: u32,
    rectify: u32,
    pad: [u32; 2],
}
unsafe impl Zeroable for Layer {}
unsafe impl Pod for Layer {}
struct Tensor {
    shape: Vec<usize>,
    data: Vec<f32>,
}
fn half(h: u16) -> f32 {
    let (sign, exp, frac) = (h >> 15, (h >> 10) & 31, (h & 1023) as f32);
    let v = match exp {
        0 => frac * 2f32.powi(-24),
        31 => f32::INFINITY,
        e => (1. + frac / 1024.) * 2f32.powi(e as i32 - 15),
    };
    if sign == 1 { -v } else { v }
}
/// Tensor archive: a header, 64-byte aligned data and a trailing table.
fn parse(bytes: &[u8]) -> Option<HashMap<String, Tensor>> {
    let mut at = u64::from_le_bytes(bytes.get(4..12)?.try_into().ok()?) as usize;
    if bytes.get(..2)? != [0xd7, 0x41] {
        return None;
    }
    let mut take = |n: usize| {
        let s = bytes.get(at..at + n);
        at += n;
        s
    };
    let count = u32::from_le_bytes(take(4)?.try_into().ok()?);
    let mut out = HashMap::new();
    for _ in 0..count {
        let n = u16::from_le_bytes(take(2)?.try_into().ok()?);
        let name = String::from_utf8(take(n as usize)?.to_vec()).ok()?;
        let dims = take(1)?[0] as usize;
        let shape = take(dims * 4)?
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| u32::from_le_bytes(*c) as usize)
            .collect::<Vec<_>>();
        take(dims)?;
        if take(1)? != b"h" {
            return None;
        }
        let from = u64::from_le_bytes(take(8)?.try_into().ok()?) as usize;
        let len = shape.iter().product::<usize>() * 2;
        let data = bytes
            .get(from..from + len)?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| half(u16::from_le_bytes(*c)))
            .collect();
        out.insert(name, Tensor { shape, data });
    }
    Some(out)
}

struct Conv {
    kernel: u32,
    stride: u32,
    input: usize,
    output: usize,
}
/// Reorder a kernel so one invocation reads its weights sequentially.
fn arrange(
    t: &HashMap<String, Tensor>,
    name: &str,
    first: usize,
    out: &mut Vec<[f32; 16]>,
) -> Res<Conv> {
    let w = t.get(&format!("{name}.weight")).ok_or("denoiser weights")?;
    let b = t.get(&format!("{name}.bias")).ok_or("denoiser weights")?;
    let [o, i, 3, 3] = w.shape[..] else {
        return Err("denoiser weights".into());
    };
    // `first` channels come from the first input, padded to whole blocks.
    let ia = first.div_ceil(4);
    let ib = (i - first).div_ceil(4);
    let input = |block: usize, c: usize| {
        if block < ia {
            Some(block * 4 + c).filter(|&k| k < first)
        } else {
            Some(first + (block - ia) * 4 + c).filter(|&k| k < i)
        }
    };
    let kernel = out.len() as u32;
    for group in 0..o.div_ceil(16) {
        let row = |block: usize, r: usize| Some(group * 16 + block * 4 + r).filter(|&k| k < o);
        out.push(std::array::from_fn(|k| {
            row(k / 4, k % 4).map_or(0., |k| b.data[k])
        }));
        for k in 0..9 {
            for block in 0..ia + ib {
                for part in 0..4 {
                    out.push(std::array::from_fn(|e| {
                        match (row(part, e % 4), input(block, e / 4)) {
                            (Some(o), Some(c)) => w.data[(o * i + c) * 9 + k],
                            _ => 0.,
                        }
                    }));
                }
            }
        }
    }
    Ok(Conv {
        kernel,
        stride: 1 + 36 * (ia + ib) as u32,
        input: i,
        output: o,
    })
}

struct Step {
    /// Convolution, joining convolution or pooling.
    kind: usize,
    group: w::BindGroup,
    size: [u32; 3],
}
struct Plan {
    extent: [usize; 2],
    pitch: u32,
    steps: Vec<Step>,
    input: w::Buffer,
    output: w::Buffer,
}
/// Plain shader arithmetic, for adapters without matrix cores.
struct Plain {
    conv: w::ComputePipeline,
    pool: w::ComputePipeline,
    kernels: w::Buffer,
    layers: Vec<Conv>,
}
enum Cores {
    Plain(Plain),
    Matrix(tensor::Matrices),
}
pub(super) struct Net {
    cores: Cores,
    enter: w::ComputePipeline,
    leave: w::ComputePipeline,
    meter: w::ComputePipeline,
    expose: w::ComputePipeline,
    plan: Option<Plan>,
    bins: Option<w::Buffer>,
}
const NAMES: [&str; 16] = [
    "enc_conv0",
    "enc_conv1",
    "enc_conv2",
    "enc_conv3",
    "enc_conv4",
    "enc_conv5a",
    "enc_conv5b",
    "dec_conv4a",
    "dec_conv4b",
    "dec_conv3a",
    "dec_conv3b",
    "dec_conv2a",
    "dec_conv2b",
    "dec_conv1a",
    "dec_conv1b",
    "dec_conv0",
];
fn buffer(d: &w::Device, label: &str, size: usize, usage: U) -> w::Buffer {
    d.create_buffer(&w::BufferDescriptor {
        label: Some(label),
        size: size.next_multiple_of(16) as u64,
        usage: usage | U::COPY_DST,
        mapped_at_creation: false,
    })
}
fn uniform<T: Pod>(d: &w::Device, q: &w::Queue, value: &T) -> w::Buffer {
    let b = buffer(d, "layer", size_of::<T>(), U::UNIFORM);
    q.write_buffer(&b, 0, bytemuck::bytes_of(value));
    b
}

impl Plain {
    fn new(d: &w::Device, q: &w::Queue, tensors: &HashMap<String, Tensor>) -> Res<Self> {
        let width = |name: &str| tensors[&format!("{name}.weight")].shape[1];
        // Channels in each skip connection: pool3, pool2, pool1 and the image.
        let mut data = Vec::new();
        let mut layers = Vec::new();
        let out = |name: &str| tensors[&format!("{name}.weight")].shape[0];
        for name in NAMES {
            let first = match name {
                "dec_conv4a" => out("enc_conv5b"),
                "dec_conv3a" => out("dec_conv4b"),
                "dec_conv2a" => out("dec_conv3b"),
                "dec_conv1a" => out("dec_conv2b"),
                _ => width(name),
            };
            layers.push(arrange(tensors, name, first, &mut data)?);
        }
        let kernels = buffer(d, "network", data.len() * 64, U::STORAGE);
        q.write_buffer(&kernels, 0, bytemuck::cast_slice(&data));
        let module = d.create_shader_module(w::include_wgsl!("net.wgsl"));
        Ok(Self {
            conv: pipeline(d, &module, "conv"),
            pool: pipeline(d, &module, "pool"),
            kernels,
            layers,
        })
    }
    /// Buffers and bindings for one padded tile size.
    fn plan(&self, d: &w::Device, q: &w::Queue, extent: [usize; 2]) -> Plan {
        let [w0, h0] = extent;
        let area = |level: usize| (w0 >> level) * (h0 >> level);
        let tensor = |level: usize, channels: usize| {
            buffer(
                d,
                "features",
                area(level) * channels.div_ceil(4) * 8,
                U::STORAGE,
            )
        };
        let l = &self.layers;
        let mut steps = Vec::new();
        let mut conv = |i: usize,
                        level: usize,
                        a: &w::Buffer,
                        up: bool,
                        skip: Option<(&w::Buffer, usize)>,
                        dst: &w::Buffer| {
            let k = &self.layers[i];
            let size = [(w0 >> level) as u32, (h0 >> level) as u32];
            let b_channels = skip.map_or(0, |s| s.1);
            let layer = uniform(
                d,
                q,
                &Layer {
                    size,
                    blocks: k.output.div_ceil(4) as u32,
                    kernel: k.kernel,
                    a_width: size[0] >> up as u32,
                    a_blocks: (k.input - b_channels).div_ceil(4) as u32,
                    a_shift: up as u32,
                    b_blocks: b_channels.div_ceil(4) as u32,
                    stride: k.stride,
                    rectify: u32::from(i != 15),
                    pad: [0; 2],
                },
            );
            steps.push(Step {
                kind: 0,
                group: bind(
                    d,
                    &self.conv,
                    0,
                    &[
                        (0, layer.as_entire_binding()),
                        (1, a.as_entire_binding()),
                        (2, skip.map_or(a, |s| s.0).as_entire_binding()),
                        (3, self.kernels.as_entire_binding()),
                        (4, dst.as_entire_binding()),
                    ],
                ),
                size: [
                    size[0].div_ceil(8),
                    size[1].div_ceil(8),
                    k.output.div_ceil(16) as u32,
                ],
            });
        };
        let mut pools = Vec::new();
        let input = tensor(0, 12);
        // Full-size scratch pairs are shared between the two ends of the net.
        let wide = tensor(0, l[13].output.max(l[0].output));
        let full = tensor(0, l[1].output.max(l[14].output));
        let mut pool = |level: usize, channels: usize, src: &w::Buffer, dst: &w::Buffer| {
            let size = [(w0 >> level) as u32, (h0 >> level) as u32];
            let layer = uniform(
                d,
                q,
                &Layer {
                    size,
                    blocks: channels.div_ceil(4) as u32,
                    a_width: size[0] * 2,
                    ..Default::default()
                },
            );
            pools.push(Step {
                kind: 2,
                group: bind(
                    d,
                    &self.pool,
                    0,
                    &[
                        (0, layer.as_entire_binding()),
                        (1, src.as_entire_binding()),
                        (4, dst.as_entire_binding()),
                    ],
                ),
                size: [
                    size[0].div_ceil(8),
                    size[1].div_ceil(8),
                    channels.div_ceil(4) as u32,
                ],
            });
        };
        let skips: Vec<_> = (1..=4)
            .map(|k| tensor(k, l[[1, 2, 3, 4][k - 1]].output))
            .collect();
        conv(0, 0, &input, false, None, &wide);
        conv(1, 0, &wide, false, None, &full);
        pool(1, l[1].output, &full, &skips[0]);
        let mut down = Vec::new();
        for k in 1..4 {
            let t = tensor(k, l[k + 1].output);
            conv(k + 1, k, &skips[k - 1], false, None, &t);
            pool(k + 1, l[k + 1].output, &t, &skips[k]);
            down.push(t);
        }
        let deep = tensor(4, l[5].output);
        let mut x = tensor(4, l[6].output);
        conv(5, 4, &skips[3], false, None, &deep);
        conv(6, 4, &deep, false, None, &x);
        for (level, i) in [(3, 7), (2, 9), (1, 11)] {
            let a = tensor(level, l[i].output);
            let b = tensor(level, l[i + 1].output);
            let skip = (&skips[level - 1], l[i].input - l[i - 1].output);
            conv(i, level, &x, true, Some(skip), &a);
            conv(i + 1, level, &a, false, None, &b);
            x = b;
        }
        conv(
            13,
            0,
            &x,
            true,
            Some((&input, l[13].input - l[12].output)),
            &wide,
        );
        conv(14, 0, &wide, false, None, &full);
        let output = tensor(0, 4);
        conv(15, 0, &full, false, None, &output);
        // Interleave: conv0 conv1 pool conv2 pool conv3 pool conv4 pool rest.
        let mut merged = Vec::new();
        let mut pools = pools.into_iter();
        for (i, step) in steps.into_iter().enumerate() {
            merged.push(step);
            if (1..=4).contains(&i) {
                merged.extend(pools.next());
            }
        }
        Plan {
            extent,
            pitch: w0 as u32,
            steps: merged,
            input,
            output,
        }
    }
}
impl Net {
    pub fn new(d: &w::Device, q: &w::Queue, film: &w::ShaderModule) -> Res<Self> {
        let tensors = parse(WEIGHTS).ok_or("denoiser weights are damaged")?;
        let matrix = d
            .features()
            .contains(w::Features::EXPERIMENTAL_COOPERATIVE_MATRIX);
        let cores = if matrix {
            Cores::Matrix(tensor::Matrices::new(d, q, &tensors)?)
        } else {
            Cores::Plain(Plain::new(d, q, &tensors)?)
        };
        let arranged = |entry: &str| {
            d.create_compute_pipeline(&w::ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: film,
                entry_point: Some(entry),
                compilation_options: w::PipelineCompilationOptions {
                    constants: &[("MATRIX", f64::from(u8::from(matrix)))],
                    ..Default::default()
                },
                cache: None,
            })
        };
        Ok(Self {
            cores,
            enter: arranged("enter"),
            leave: arranged("leave"),
            meter: pipeline(d, film, "meter"),
            expose: pipeline(d, film, "expose"),
            plan: None,
            bins: None,
        })
    }
    /// Filter `film` with its guides into `clean`.
    pub fn run(
        &mut self,
        d: &w::Device,
        q: &w::Queue,
        size: [u32; 2],
        [film, guide, clean]: [&w::Buffer; 3],
        mark: impl FnOnce(&mut w::CommandEncoder),
    ) -> Res<()> {
        let [width, height] = size.map(|v| v as usize);
        let bins = width.div_ceil(16) * height.div_ceil(16) * 4 + 16;
        if self.bins.as_ref().is_none_or(|b| b.size() < bins as u64) {
            self.bins = Some(buffer(d, "exposure", bins, U::STORAGE));
        }
        // Full HD fits in one tile. Larger films share a tile-sized plan.
        const SIDE: [usize; 2] = [2048, 1152];
        let cut = |n: usize, side: usize| {
            if n <= side {
                return (n.next_multiple_of(ALIGN), vec![(0, 0, n)]);
            }
            let inner = side - 2 * OVERLAP;
            let mut parts = Vec::new();
            let mut at = 0;
            while at < n {
                let corner = at.saturating_sub(OVERLAP) / ALIGN * ALIGN;
                let from = at - corner;
                let keep = inner.min(side - OVERLAP - from).min(n - at);
                // The last tile may use its right margin.
                let keep = if corner + side >= n { n - at } else { keep };
                parts.push((corner, from, keep));
                at += keep;
            }
            (side, parts)
        };
        let (tw, columns) = cut(width, SIDE[0]);
        let (th, rows) = cut(height, SIDE[1]);
        if self.plan.as_ref().is_none_or(|p| p.extent != [tw, th]) {
            self.plan = None;
            self.plan = Some(match &self.cores {
                Cores::Plain(net) => net.plan(d, q, [tw, th]),
                Cores::Matrix(net) => net.plan(d, q, [tw, th]),
            });
        }
        let plan = self.plan.as_ref().unwrap();
        let bins = self.bins.as_ref().unwrap();
        let mut encoder = d.create_command_encoder(&Default::default());
        let head = uniform(
            d,
            q,
            &Job {
                size,
                ..Default::default()
            },
        );
        let grid = [size[0].div_ceil(16), size[1].div_ceil(16)];
        let meter = bind(
            d,
            &self.meter,
            0,
            &[
                (0, head.as_entire_binding()),
                (1, film.as_entire_binding()),
                (7, bins.as_entire_binding()),
            ],
        );
        let expose = bind(
            d,
            &self.expose,
            0,
            &[(0, head.as_entire_binding()), (7, bins.as_entire_binding())],
        );
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.meter);
            pass.set_bind_group(0, &meter, &[]);
            pass.dispatch_workgroups(grid[0].div_ceil(8), grid[1].div_ceil(8), 1);
            pass.set_pipeline(&self.expose);
            pass.set_bind_group(0, &expose, &[]);
            pass.dispatch_workgroups(1, 1, 1);
        }
        for &(cy, fy, ky) in &rows {
            for &(cx, fx, kx) in &columns {
                let job = uniform(
                    d,
                    q,
                    &Job {
                        size,
                        corner: [cx as u32, cy as u32],
                        extent: [tw as u32, th as u32],
                        keep_from: [fx as u32, fy as u32],
                        keep_size: [kx as u32, ky as u32],
                        pitch: plan.pitch,
                        ..Default::default()
                    },
                );
                let enter = bind(
                    d,
                    &self.enter,
                    0,
                    &[
                        (0, job.as_entire_binding()),
                        (1, film.as_entire_binding()),
                        (3, guide.as_entire_binding()),
                        (7, bins.as_entire_binding()),
                        (8, plan.input.as_entire_binding()),
                    ],
                );
                let leave = bind(
                    d,
                    &self.leave,
                    0,
                    &[
                        (0, job.as_entire_binding()),
                        (7, bins.as_entire_binding()),
                        (8, plan.output.as_entire_binding()),
                        (9, clean.as_entire_binding()),
                    ],
                );
                let mut pass = encoder.begin_compute_pass(&Default::default());
                pass.set_pipeline(&self.enter);
                pass.set_bind_group(0, &enter, &[]);
                pass.dispatch_workgroups(tw.div_ceil(8) as u32, th.div_ceil(8) as u32, 1);
                for step in &plan.steps {
                    pass.set_pipeline(match &self.cores {
                        Cores::Matrix(net) => net.pipe(step.kind),
                        Cores::Plain(net) if step.kind == 0 => &net.conv,
                        Cores::Plain(net) => &net.pool,
                    });
                    pass.set_bind_group(0, &step.group, &[]);
                    let [x, y, z] = step.size;
                    pass.dispatch_workgroups(x, y, z);
                }
                pass.set_pipeline(&self.leave);
                pass.set_bind_group(0, &leave, &[]);
                pass.dispatch_workgroups(kx.div_ceil(8) as u32, ky.div_ceil(8) as u32, 1);
            }
        }
        mark(&mut encoder);
        q.submit([encoder.finish()]);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn half_floats() {
        for (h, v) in [
            (0x3c00, 1.),
            (0xc000, -2.),
            (0x3555, 0.333_251_95),
            (0x0001, 5.960_464_5e-8),
            (0x7bff, 65504.),
        ] {
            assert_eq!(half(h), v);
        }
    }
    #[test]
    fn weights_are_complete() {
        let t = parse(WEIGHTS).unwrap();
        for name in NAMES {
            let w = &t[&format!("{name}.weight")];
            assert_eq!(w.shape[2..], [3, 3]);
            assert!(w.data.iter().all(|v| v.is_finite()));
            assert_eq!(t[&format!("{name}.bias")].data.len(), w.shape[0]);
        }
    }
}
