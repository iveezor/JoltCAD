//! The denoising network on matrix cores, through cooperative matrices.
use super::*;

pub(super) struct Matrices {
    pipes: [w::ComputePipeline; 3],
    kernels: w::Buffer,
    layers: Vec<Conv>,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Layer {
    size: [u32; 2],
    pitch: u32,
    plane: u32,
    a_pitch: u32,
    a_plane: u32,
    a_blocks: u32,
    b_blocks: u32,
    kernel: u32,
    stride: u32,
    rectify: u32,
    pad: u32,
}
unsafe impl Zeroable for Layer {}
unsafe impl Pod for Layer {}

/// Whether an adapter multiplies 16 x 16 half floats in subgroups of 32.
pub(in super::super) fn supported(adapter: &w::Adapter) -> bool {
    let half = w::CooperativeScalarType::F16;
    let info = adapter.get_info();
    adapter
        .features()
        .contains(w::Features::EXPERIMENTAL_COOPERATIVE_MATRIX | w::Features::SHADER_F16)
        && (info.subgroup_min_size, info.subgroup_max_size) == (32, 32)
        && adapter.cooperative_matrix_properties().iter().any(|p| {
            (p.m_size, p.n_size, p.k_size) == (16, 16, 16) && p.ab_type == half && p.cr_type == half
        })
}
/// Pixels from one row to the next. Doubling a row of 16 stays inside.
pub(super) fn pitch(width: usize) -> usize {
    width.next_multiple_of(32) + 2
}
fn plane(width: usize, height: usize) -> usize {
    pitch(width) * (height.next_multiple_of(4) + 2) * 16
}
fn to_half(v: f32) -> u16 {
    let bits = v.to_bits();
    let sign = (bits >> 16) as u16 & 0x8000;
    let size = v.abs();
    if size >= 65520. {
        return sign | 0x7c00;
    }
    if size < 2f32.powi(-14) {
        return sign | (size * 2f32.powi(24)).round_ties_even() as u16;
    }
    let rest = bits & 0x7fff_ffff;
    // Round to nearest even while dropping 13 bits, then rebias the exponent.
    let rounded = (rest + 0x0fff + ((rest >> 13) & 1)) >> 13;
    sign | (rounded - (112 << 10)) as u16
}
/// Kernels in the order the shader reads them, as input rows by output columns.
fn arrange(
    t: &HashMap<String, Tensor>,
    name: &str,
    first: Option<usize>,
    out: &mut Vec<u16>,
) -> Res<Conv> {
    let w = t.get(&format!("{name}.weight")).ok_or("denoiser weights")?;
    let b = t.get(&format!("{name}.bias")).ok_or("denoiser weights")?;
    let [o, i, 3, 3] = w.shape[..] else {
        return Err("denoiser weights".into());
    };
    let kernel = out.len() as u32;
    let a = first.unwrap_or(i);
    let mut stride = 0;
    for group in 0..o.div_ceil(16) {
        let begin = out.len();
        let output = |c: usize| Some(group * 16 + c).filter(|&k| k < o);
        for _ in 0..16 {
            out.extend((0..16).map(|c| output(c).map_or(0, |k| to_half(b.data[k]))));
        }
        // The sum of some taps between a block of inputs and this output block.
        let mut block = |from: usize, end: usize, taps: &[usize]| {
            for r in 0..16 {
                let input = Some(from + r).filter(|&k| k < end);
                out.extend((0..16).map(|c| {
                    match (input, output(c)) {
                        (Some(i_), Some(o_)) => to_half(
                            taps.iter()
                                .map(|&k| w.data[(o_ * i + i_) * 9 + k])
                                .sum::<f32>(),
                        ),
                        _ => 0,
                    }
                }));
            }
        };
        if first.is_some() {
            const FOLD: [[&[usize]; 2]; 2] = [[&[0], &[1, 2]], [&[0, 1], &[2]]];
            for from in (0..a).step_by(16) {
                for corner in 0..4 {
                    for tap in 0..4 {
                        let xs = FOLD[corner & 1][tap & 1];
                        let ys = FOLD[corner >> 1][tap >> 1];
                        let taps: Vec<_> = ys
                            .iter()
                            .flat_map(|y| xs.iter().map(move |x| y * 3 + x))
                            .collect();
                        block(from, a, &taps);
                    }
                }
            }
        }
        for k in 0..9 {
            let from = if first.is_some() { a } else { 0 };
            for from in (from..i).step_by(16) {
                block(from, i, &[k]);
            }
        }
        stride = out.len() - begin;
    }
    Ok(Conv {
        kernel,
        stride: stride as u32,
        input: i,
        output: o,
    })
}

impl Matrices {
    pub fn new(d: &w::Device, q: &w::Queue, tensors: &HashMap<String, Tensor>) -> Res<Self> {
        let mut data = Vec::new();
        let out = |name: &str| tensors[&format!("{name}.weight")].shape[0];
        let layers = NAMES
            .iter()
            .map(|name| {
                let first = match *name {
                    "dec_conv4a" => Some(out("enc_conv5b")),
                    "dec_conv3a" => Some(out("dec_conv4b")),
                    "dec_conv2a" => Some(out("dec_conv3b")),
                    "dec_conv1a" => Some(out("dec_conv2b")),
                    _ => None,
                };
                arrange(tensors, name, first, &mut data)
            })
            .collect::<Res<_>>()?;
        let kernels = buffer(d, "network", data.len() * 2, U::STORAGE);
        q.write_buffer(&kernels, 0, bytemuck::cast_slice(&data));
        // SAFETY: every index is bounded by the layout that `plan` allocates.
        let module = unsafe {
            d.create_shader_module_trusted(
                w::include_wgsl!("tensor.wgsl"),
                w::ShaderRuntimeChecks::unchecked(),
            )
        };
        Ok(Self {
            pipes: ["conv", "rise", "pool"].map(|entry| pipeline(d, &module, entry)),
            kernels,
            layers,
        })
    }
    pub fn pipe(&self, kind: usize) -> &w::ComputePipeline {
        &self.pipes[kind]
    }
    pub fn plan(&self, d: &w::Device, q: &w::Queue, [w0, h0]: [usize; 2]) -> Plan {
        let l = &self.layers;
        let size = |level: usize| [w0 >> level, h0 >> level];
        let tensor = |level: usize, channels: usize| {
            let [w, h] = size(level);
            buffer(
                d,
                "features",
                plane(w, h) * channels.div_ceil(16) * 2,
                U::STORAGE,
            )
        };
        let shape = |level: usize, from: usize| {
            let ([w, h], [aw, ah]) = (size(level), size(from));
            Layer {
                size: [w as u32, h as u32],
                pitch: pitch(w) as u32,
                plane: plane(w, h) as u32,
                a_pitch: pitch(aw) as u32,
                a_plane: plane(aw, ah) as u32,
                rectify: 1,
                ..Default::default()
            }
        };
        let step = |kind: usize, layer: Layer, items: &[&w::Buffer], size: [u32; 3]| {
            let settings = uniform(d, q, &layer);
            let mut entries = vec![(0, settings.as_entire_binding())];
            let slots: &[u32] = [&[1, 4, 3][..], &[1, 4, 3, 2], &[1, 4]][kind];
            entries.extend(
                slots
                    .iter()
                    .zip(items)
                    .map(|(&k, b)| (k, b.as_entire_binding())),
            );
            Step {
                kind,
                group: bind(d, &self.pipes[kind], 0, &entries),
                size,
            }
        };
        let blocks = |channels: usize| channels.div_ceil(16) as u32;
        let conv = |i: usize, level: usize, a: &w::Buffer, dst: &w::Buffer| {
            let k = &l[i];
            let layer = Layer {
                a_blocks: blocks(k.input),
                kernel: k.kernel,
                stride: k.stride,
                rectify: u32::from(i != 15),
                ..shape(level, level)
            };
            let [w, h] = layer.size;
            let groups = [w.div_ceil(16), h.div_ceil(4), blocks(k.output)];
            step(0, layer, &[a, dst, &self.kernels], groups)
        };
        let rise = |i: usize, level: usize, a: &w::Buffer, b: &w::Buffer, dst: &w::Buffer| {
            let k = &l[i];
            let first = l[i - 1].output;
            let layer = Layer {
                a_blocks: blocks(first),
                b_blocks: blocks(k.input - first),
                kernel: k.kernel,
                stride: k.stride,
                ..shape(level, level + 1)
            };
            let [w, h] = size(level + 1).map(|v| v as u32);
            let groups = [w.div_ceil(16), h, blocks(k.output)];
            step(1, layer, &[a, dst, &self.kernels, b], groups)
        };
        let pool = |level: usize, channels: usize, a: &w::Buffer, dst: &w::Buffer| {
            let layer = shape(level, level - 1);
            let [w, h] = layer.size;
            let groups = [w.div_ceil(8), h.div_ceil(8), blocks(channels)];
            step(2, layer, &[a, dst], groups)
        };
        let input = tensor(0, l[0].input);
        // Full-size scratch pairs are shared between the two ends of the net.
        let wide = tensor(0, l[13].output.max(l[0].output));
        let full = tensor(0, l[1].output.max(l[14].output));
        let skips: Vec<_> = (1..=4).map(|k| tensor(k, l[k].output)).collect();
        let mut steps = vec![
            conv(0, 0, &input, &wide),
            conv(1, 0, &wide, &full),
            pool(1, l[1].output, &full, &skips[0]),
        ];
        for k in 1..4 {
            let t = tensor(k, l[k + 1].output);
            steps.push(conv(k + 1, k, &skips[k - 1], &t));
            steps.push(pool(k + 1, l[k + 1].output, &t, &skips[k]));
        }
        let deep = tensor(4, l[5].output);
        let mut x = tensor(4, l[6].output);
        steps.push(conv(5, 4, &skips[3], &deep));
        steps.push(conv(6, 4, &deep, &x));
        for (level, i) in [(3, 7), (2, 9), (1, 11)] {
            let a = tensor(level, l[i].output);
            let b = tensor(level, l[i + 1].output);
            steps.push(rise(i, level, &x, &skips[level - 1], &a));
            steps.push(conv(i + 1, level, &a, &b));
            x = b;
        }
        let output = tensor(0, 4);
        steps.push(rise(13, 0, &x, &input, &wide));
        steps.push(conv(14, 0, &wide, &full));
        steps.push(conv(15, 0, &full, &output));
        Plan {
            extent: [w0, h0],
            pitch: pitch(w0) as u32,
            steps,
            input,
            output,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn halves_survive_a_round_trip() {
        for h in 0..=u16::MAX {
            if (h >> 10) & 31 != 31 {
                assert_eq!(to_half(half(h)), h);
            }
        }
        assert_eq!(to_half(1. + 1. / 2048.), 0x3c00);
        assert_eq!(to_half(1. + 3. / 2048.), 0x3c02);
        assert_eq!(to_half(1e9), 0x7c00);
    }
}
