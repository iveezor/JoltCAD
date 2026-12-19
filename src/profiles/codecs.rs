//! Lossless EXT_meshopt_compression bitstreams. Attribute blocks operate on
//! bytes, so no prediction or floating-point round-trip changes vertex data.
//! Specification and wire format are linked in docs/profiles.md.
use super::*;

pub(super) fn meshopt(input: &[u8], stride: usize, elements: bool) -> Res<Vec<u8>> {
    if elements {
        return index_stream(input, stride);
    }
    let mut out = vec![0xa0];
    let block = ((8192 / stride) & !15).min(256);
    let mut last = input[..stride].to_vec();
    for (i, rows) in input.chunks(block * stride).enumerate() {
        if i.is_multiple_of(64) {
            operation::checkpoint()?;
        }
        let count = rows.len() / stride;
        let groups = count.div_ceil(16);
        for lane in 0..stride {
            let header = out.len();
            out.resize(header + groups.div_ceil(4), 0);
            for g in 0..groups {
                let mut values = [0u8; 16];
                for (i, v) in values.iter_mut().take(count - g * 16).enumerate() {
                    let b = rows[(g * 16 + i) * stride + lane];
                    let d = b.wrapping_sub(last[lane]);
                    *v = (d << 1) ^ ((d as i8 >> 7) as u8);
                    last[lane] = b;
                }
                if values == [0; 16] {
                    continue;
                }
                let tiny = 4 + values.iter().filter(|&&v| v >= 3).count();
                let small = 8 + values.iter().filter(|&&v| v >= 15).count();
                let mode = if tiny.min(small) >= 16 {
                    3
                } else if tiny <= small {
                    1
                } else {
                    2
                };
                out[header + g / 4] |= mode << (g % 4 * 2);
                if mode == 3 {
                    out.extend_from_slice(&values);
                    continue;
                }
                let bits = 2 * mode;
                let max = (1 << bits) - 1;
                for group in values.chunks_exact(8 / bits as usize) {
                    out.push(group.iter().fold(0u8, |b, &v| (b << bits) | v.min(max)));
                }
                out.extend(values.iter().copied().filter(|&v| v >= max));
            }
        }
    }
    out.resize(out.len() + 32usize.saturating_sub(stride), 0);
    out.extend_from_slice(&input[..stride]);
    Ok(out)
}
fn index_stream(input: &[u8], stride: usize) -> Res<Vec<u8>> {
    let mut out = vec![0xd1];
    let mut last = [0i32; 2];
    for (i, row) in input.chunks_exact(stride).enumerate() {
        if i.is_multiple_of(32768) {
            operation::checkpoint()?;
        }
        let n = if stride == 2 {
            i32::from(u16::from_le_bytes(row.try_into().unwrap()))
        } else {
            i32::from_le_bytes(row.try_into().unwrap())
        };
        let pick = usize::from(n.abs_diff(last[1]) < n.abs_diff(last[0]));
        let d = n - last[pick];
        last[pick] = n;
        let mut code = (((d << 1) ^ (d >> 31)) as u32) << 1 | pick as u32;
        while code >= 128 {
            out.push(code as u8 | 128);
            code >>= 7;
        }
        out.push(code as u8);
    }
    out.extend_from_slice(&[0; 4]);
    Ok(out)
}

type Sidecars = (Vec<(String, Vec<u8>)>, Vec<Value>, usize);

static SRGB_LUT: std::sync::LazyLock<[f32; 256]> = std::sync::LazyLock::new(|| {
    std::array::from_fn(|i| {
        let v = i as f32 / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    })
});

// GPU clients that explicitly select DDS can upload straight RGBA8 mip
// chains without a PNG decoder. GLB consumers retain the original PNGs.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Role {
    Srgb,
    Linear,
    Normal,
}
impl Role {
    fn name(self) -> &'static str {
        match self {
            Self::Srgb => "srgb",
            Self::Linear => "linear",
            Self::Normal => "normal",
        }
    }
}
pub(super) struct Textures {
    pub views: Vec<usize>,
    pub sources: Vec<usize>,
    pub slots: Vec<Vec<(usize, Role)>>,
}
impl Textures {
    pub fn read(doc: &Doc<'_>) -> Res<Self> {
        use input::{index, list, optional_list};
        let mut views = Vec::new();
        let mut sources = Vec::new();
        for img in optional_list(&doc.root, "images")? {
            views.push(index(&img["bufferView"], doc.views.len())?);
        }
        for tex in optional_list(&doc.root, "textures")? {
            sources.push(index(&tex["source"], views.len())?);
        }
        fn collect(m: &Value, slots: &mut Vec<(usize, Role)>, max: usize) -> Res<()> {
            if let Some(obj) = m.as_object() {
                for (k, v) in obj {
                    if k == "extras" {
                        continue;
                    }
                    if k.ends_with("Texture") && v.get("index").is_some() {
                        let role = match k.as_str() {
                            "baseColorTexture"
                            | "emissiveTexture"
                            | "specularColorTexture"
                            | "sheenColorTexture"
                            | "diffuseTexture" => Role::Srgb,
                            "normalTexture" | "clearcoatNormalTexture" => Role::Normal,
                            _ => Role::Linear,
                        };
                        slots.push((index(&v["index"], max)?, role));
                    } else {
                        collect(v, slots, max)?;
                    }
                }
            }
            Ok(())
        }
        let mut slots = vec![];
        for mat in list(&doc.root, "materials")? {
            let mut uses = Vec::new();
            collect(mat, &mut uses, sources.len())?;
            slots.push(uses);
        }
        Ok(Self {
            views,
            sources,
            slots,
        })
    }

    pub fn sidecars(&self, doc: &Doc<'_>, mut budget: usize, query: bool) -> Res<Sidecars> {
        let mut files = Vec::new();
        let mut info = Vec::new();
        let mut total_bytes = 0;
        let mut keys = BTreeMap::<(usize, Role), std::collections::BTreeSet<usize>>::new();
        for &(id, role) in self.slots.iter().flatten() {
            keys.entry((self.sources[id], role)).or_default().insert(id);
        }
        for ((img, role), textures) in keys {
            operation::checkpoint()?;
            if doc.root["images"][img]["mimeType"] != "image/png" {
                return Err("DDS sidecars require an embedded static 8-bit PNG".into());
            }
            let file = format!("Texture{img:03}_{}.dds", role.name());
            let (bytes, w, h, levels, size) = dds(doc.views[self.views[img]], role, budget, query)?;
            budget -= size;
            total_bytes += size;
            info.push(
                json!({"file":file, "image":img, "textures":textures, "role":role.name(),
                "format": if role == Role::Srgb {"RGBA8_UNORM_SRGB"} else {"RGBA8_UNORM"},
                "width":w,"height":h,"levels":levels, "bytes":size}),
            );
            if !query {
                files.push((file, bytes));
            }
        }
        Ok((files, info, total_bytes))
    }
}
fn dds(
    png: &[u8],
    role: Role,
    budget: usize,
    query: bool,
) -> Res<(Vec<u8>, usize, usize, u32, usize)> {
    use rayon::prelude::*;
    let mut decoder = png::Decoder::new(png);
    decoder.set_transformations(png::Transformations::EXPAND);
    decoder.set_ignore_iccp_chunk(true);
    decoder.set_ignore_text_chunk(true);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let info = reader.info();
    let (w, h) = (info.width as usize, info.height as usize);
    if w == 0
        || h == 0
        || w > 4096
        || h > 4096
        || info.bit_depth != png::BitDepth::Eight
        || info.animation_control.is_some()
    {
        return Err("DDS sidecars need static 8-bit PNGs up to 4096 per side".into());
    }
    let levels = w.max(h).ilog2() + 1;
    let expected = 148
        + (0..levels)
            .map(|i| (w >> i).max(1) * (h >> i).max(1) * 4)
            .sum::<usize>();
    if expected > budget {
        return Err("texture sidecars exceed the bundle limit".into());
    }
    if query {
        return Ok((Vec::new(), w, h, levels, expected));
    }
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(expected)
        .map_err(|_| "insufficient memory for DDS sidecars")?;
    // DDS_HEADER, DDS_PIXELFORMAT (DX10 fourCC), DDS_HEADER_DXT10.
    let mut words = [0u32; 37];
    words[..8].copy_from_slice(&[
        u32::from_le_bytes(*b"DDS "),
        124,
        0x2100f,
        h as u32,
        w as u32,
        (4 * w) as u32,
        0,
        levels,
    ]);
    words[19..22].copy_from_slice(&[32, 4, u32::from_le_bytes(*b"DX10")]);
    words[27] = if levels == 1 { 0x1000 } else { 0x401008 };
    words[32..].copy_from_slice(&[if role == Role::Srgb { 29 } else { 28 }, 3, 0, 1, 1]);
    for word in words {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.resize(148 + 4 * w * h, 0);
    let data = &mut bytes[148..];
    let frame = reader.next_frame(data).map_err(|e| e.to_string())?;
    reader.finish().map_err(|e| e.to_string())?;
    let samples = frame.color_type.samples();
    if samples != 4 {
        for i in (0..w * h).rev() {
            let rgba = match data[i * samples..(i + 1) * samples] {
                [v] => [v, v, v, 255],
                [v, a] => [v, v, v, a],
                [r, g, b] => [r, g, b, 255],
                _ => return Err("unsupported expanded PNG channels".into()),
            };
            data[4 * i..4 * i + 4].copy_from_slice(&rgba);
        }
    }
    let lut = &*SRGB_LUT;
    let token = operation::token();
    let (mut sw, mut sh, mut start) = (w, h, 148);
    for _ in 1..levels {
        let next = bytes.len();
        let (dw, dh) = ((sw / 2).max(1), (sh / 2).max(1));
        bytes.resize(next + dw * dh * 4, 0);
        let (prefix, dst) = bytes.split_at_mut(next);
        let src = &prefix[start..];
        let fill_row = |(y, row): (usize, &mut [u8])| -> Res<()> {
            if y.is_multiple_of(32) {
                token.check()?;
            }
            let y0 = y * sh / dh;
            let y1 = (y + 1) * sh / dh;
            for x in 0..dw {
                let x0 = x * sw / dw;
                let x1 = (x + 1) * sw / dw;
                let mut sum = Vec3::ZERO;
                let mut alpha = 0.;
                let mut count = 0.;
                // Integer endpoints cover odd-sized edge texels too.
                for j in y0..y1 {
                    for i in x0..x1 {
                        let idx = 4 * (j * sw + i);
                        let a = src[idx + 3] as f32 / 255.;
                        sum += match role {
                            Role::Srgb => {
                                Vec3::new(
                                    lut[src[idx] as usize],
                                    lut[src[idx + 1] as usize],
                                    lut[src[idx + 2] as usize],
                                ) * a
                            }
                            Role::Linear => Vec3::new(
                                src[idx] as f32 / 255.,
                                src[idx + 1] as f32 / 255.,
                                src[idx + 2] as f32 / 255.,
                            ),
                            Role::Normal => Vec3::new(
                                src[idx] as f32 / 255. * 2. - 1.,
                                src[idx + 1] as f32 / 255. * 2. - 1.,
                                src[idx + 2] as f32 / 255. * 2. - 1.,
                            ),
                        };
                        count += 1.;
                        alpha += a;
                    }
                }
                let mean = match role {
                    Role::Srgb => (sum / alpha.max(1e-8)).map(|v| {
                        if v <= 0.0031308 {
                            v * 12.92
                        } else {
                            1.055 * v.powf(1. / 2.4) - 0.055
                        }
                    }),
                    Role::Linear => sum / count,
                    Role::Normal => sum.try_normalize().unwrap_or(Vec3::Z) * 0.5 + Vec3::splat(0.5),
                };
                let dst_px = &mut row[4 * x..4 * x + 4];
                dst_px[0] = (mean.x * 255.).round().clamp(0., 255.) as u8;
                dst_px[1] = (mean.y * 255.).round().clamp(0., 255.) as u8;
                dst_px[2] = (mean.z * 255.).round().clamp(0., 255.) as u8;
                dst_px[3] = (alpha / count * 255.).round().clamp(0., 255.) as u8;
            }
            Ok(())
        };
        if dw * dh >= 4096 {
            dst.par_chunks_mut(dw * 4)
                .enumerate()
                .try_for_each(fill_row)?;
        } else {
            dst.chunks_mut(dw * 4).enumerate().try_for_each(fill_row)?;
        }
        start = next;
        sw = dw;
        sh = dh;
    }
    Ok((bytes, w, h, levels, expected))
}
