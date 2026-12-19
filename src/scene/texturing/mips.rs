//! Fixed-footprint, linear-light mip chains. Integrate fractional boxes for
//! odd sizes, filter normals as vectors and add their unresolved variance
//! to roughness. Coverage is conserved at the requested alpha threshold.
use super::*;
use std::time::Instant;
pub(super) struct Level {
    pub(super) color: Arc<Texture>,
    pub(super) alpha: Option<Arc<Texture>>,
    normal: Option<Arc<Texture>>,
    rough: Option<Arc<Texture>>,
}
pub(super) struct Chain {
    pub(super) levels: Vec<Level>,
}
fn byte(x: f32) -> u8 {
    (x.clamp(0., 1.) * 255.).round() as u8
}
fn vector(tex: &Texture, i: usize) -> Vec3 {
    Vec3::from(tex.rgb.as_chunks::<3>().0[i].map(|c| c as f32 / 127.5 - 1.)).normalize_or(Vec3::Z)
}
fn scalar_at(tex: &Texture, i: usize) -> f32 {
    tex.rgb[if tex.is_grayscale() { i } else { 3 * i }] as f32 / 255.
}
fn scalar_map(size: u32, value: u8) -> Texture {
    Texture {
        width: size,
        height: size,
        rgb: vec![value; (size * size) as usize],
    }
}
fn coverage(tex: &Texture, cut: u8) -> f64 {
    tex.rgb.iter().filter(|&&a| a >= cut).count() as f64 / tex.rgb.len() as f64
}
fn conserve(tex: &mut Texture, cut: u8, ratio: f64) {
    let target = (ratio * tex.rgb.len() as f64).round() as usize;
    let mut histogram = [0usize; 256];
    for &a in &tex.rgb {
        histogram[a as usize] += 1
    }
    if histogram[cut as usize..].iter().sum::<usize>() == target {
        return;
    }
    let mut pivot = 255usize;
    let mut above = 0;
    while pivot > 0 && above + histogram[pivot] < target {
        above += histogram[pivot];
        pivot -= 1;
    }
    let needed = target.saturating_sub(above);
    let adjustment = cut as f32 / pivot.max(1) as f32;
    // Break ties deterministically when an entire stroke filtered to the
    // same value. Distribute the chosen survivors across the image.
    let mut carry = histogram[pivot] / 2;
    for value in &mut tex.rgb {
        let before = *value as usize;
        let kept = if before == pivot {
            carry += needed;
            if carry >= histogram[pivot] {
                carry -= histogram[pivot];
                true
            } else {
                false
            }
        } else {
            before > pivot
        };
        let scaled = (before as f32 * adjustment).round() as u8;
        *value = if kept {
            scaled.max(cut)
        } else {
            scaled.min(cut - 1)
        };
    }
}
impl Level {
    fn downsample(&self, cut: u8, target: f64) -> Res<Level> {
        let input = self.color.width;
        let size = (input / 2).max(1);
        let mut color = atlas::empty(size);
        let mut alpha = self.alpha.as_ref().map(|_| scalar_map(size, 0));
        let mut normal = self.normal.as_ref().map(|_| atlas::empty(size));
        let mut rough = self.rough.as_ref().map(|_| scalar_map(size, 0));
        let factor = input as f64 / size as f64;
        let interval = |idx: u32| (idx as f64 * factor, (idx + 1) as f64 * factor);
        let src = self.color.rgb.as_chunks::<3>().0;
        let dst = color.rgb.as_chunks_mut::<3>().0;
        for y in 0..size {
            if y.is_multiple_of(32) {
                crate::operation::checkpoint()?
            }
            let (y0, y1) = interval(y);
            for x in 0..size {
                let (x0, x1) = interval(x);
                let mut total = 0.;
                let mut opacity = 0.;
                let mut rgb = Vec3::ZERO;
                let mut n = Vec3::ZERO;
                let mut rough2 = 0.;
                for sy in y0.floor() as u32..(y1.ceil() as u32).min(input) {
                    let wy = y1.min((sy + 1) as f64) - y0.max(sy as f64);
                    for sx in x0.floor() as u32..(x1.ceil() as u32).min(input) {
                        let wx = x1.min((sx + 1) as f64) - x0.max(sx as f64);
                        let weight = (wx * wy) as f32;
                        let i = (sy * input + sx) as usize;
                        let alpha = self.alpha.as_ref().map_or(1., |t| scalar_at(t, i));
                        rgb += linear(src[i]) * (alpha * weight);
                        opacity += alpha * weight;
                        total += weight;
                        if let Some(map) = &self.normal {
                            n += vector(map, i) * weight
                        }
                        if let Some(map) = &self.rough {
                            rough2 += scalar_at(map, i).powi(2) * weight
                        }
                    }
                }
                let i = (y * size + x) as usize;
                dst[i] = atlas::srgb(rgb / opacity.max(1e-12));
                if let Some(map) = alpha.as_mut() {
                    map.rgb[i] = byte(opacity / total)
                }
                if let Some(map) = normal.as_mut() {
                    map.rgb.as_chunks_mut::<3>().0[i] =
                        (n.normalize_or(Vec3::Z) * 0.5 + 0.5).to_array().map(byte)
                }
                if let Some(map) = rough.as_mut() {
                    let variance = if normal.is_some() {
                        (1. - n.length() / total).max(0.)
                    } else {
                        0.
                    };
                    map.rgb[i] = byte((rough2 / total + variance).sqrt())
                }
            }
        }
        if let Some(map) = alpha.as_mut() {
            conserve(map, cut, target)
        }
        Ok(Self {
            color: Arc::new(color),
            alpha: alpha.map(Arc::new),
            normal: normal.map(Arc::new),
            rough: rough.map(Arc::new),
        })
    }
}

impl Chain {
    pub(super) fn make(mat: &Material, alpha: Option<Texture>, cut: u8) -> Res<Self> {
        let color = mat
            .texture
            .clone()
            .ok_or("mip generation needs base color texture")?;
        if color.width != color.height || color.width == 0 || color.width > 4096 {
            return Err("mips need square base image 1..4096".into());
        }
        let size = color.width;
        if [&mat.maps.normal, &mat.maps.roughness]
            .into_iter()
            .flatten()
            .any(|t| t.width != size || t.height != size)
        {
            return Err("match normal, roughness and albedo dimensions before filtering".into());
        }
        let target = alpha.as_ref().map_or(1., |t| coverage(t, cut));
        let rough = mat.maps.roughness.clone().or_else(|| {
            mat.maps
                .normal
                .as_ref()
                .map(|_| Arc::new(scalar_map(size, byte(mat.roughness))))
        });
        let mut levels = vec![Level {
            color,
            alpha: alpha.map(Arc::new),
            normal: mat.maps.normal.clone(),
            rough,
        }];
        while levels.last().unwrap().color.width > 1 {
            levels.push(levels.last().unwrap().downsample(cut, target)?);
        }
        Ok(Self { levels })
    }
    /// Principal axes of a projected pixel's footprint in texture space.
    pub(super) fn footprint(&self, dx: Vec2, dy: Vec2, max_aniso: u32) -> Footprint {
        let size = self.levels[0].color.width as f32;
        let a = dx * size;
        let b = dy * size;
        let xx = a.x * a.x + b.x * b.x;
        let yy = a.y * a.y + b.y * b.y;
        let xy = 2. * (a.x * a.y + b.x * b.y);
        let angle = 0.5 * xy.atan2(xx - yy);
        let major = ((xx + yy + (xx - yy).hypot(xy)) * 0.5).sqrt().max(1.);
        let minor = (a.perp_dot(b).abs() / major)
            .max(1.)
            .max(major / max_aniso as f32);
        let lod = minor.log2().clamp(0., (self.levels.len() - 1) as f32);
        let span = (major / minor).clamp(1., max_aniso as f32);
        Footprint {
            lod,
            step: Vec2::from_angle(angle) * (minor / size),
            span,
        }
    }
    pub(super) fn sample(&self, p: Vec2, footprint: Footprint) -> Vec3 {
        let lower = footprint.lod.floor() as usize;
        let upper = (lower + 1).min(self.levels.len() - 1);
        let mut result = Vec3::ZERO;
        // Give the final fractional tap its true width. Existing samples
        // move continuously as anisotropy crosses an integer boundary.
        for k in 0..(footprint.span.ceil() as u32) {
            let width = (footprint.span - k as f32).min(1.);
            let uv = p + footprint.step * (k as f32 + 0.5 * (width - footprint.span));
            let sample = |level: &Level| {
                let color = view::texture(&level.color, uv);
                if let Some(alpha) = &level.alpha {
                    Vec3::splat(0.18).lerp(color, view::sample_map(alpha, uv, false).x)
                } else {
                    color
                }
            };
            let lo = sample(&self.levels[lower]);
            let hi = if lower == upper {
                lo
            } else {
                sample(&self.levels[upper])
            };
            result += lo.lerp(hi, footprint.lod.fract()) * width;
        }
        result / footprint.span
    }
}
#[derive(Clone, Copy)]
pub(super) struct Footprint {
    lod: f32,
    step: Vec2,
    span: f32,
}

pub(super) fn write(
    s: &Scene,
    name: &str,
    args: &[&str],
    dir: &Path,
    out: &mut delivery::Output,
) -> Res<String> {
    let mat = &s.materials[&s.get(name)?.mat];
    single_material(s, name)?;
    let opts = Options::parse(args, &["alpha", "cut", "aniso", "gpu", "steps"])?;
    let steps = opts.uint("steps", 4, 1, 8)?;
    let size = mat
        .texture
        .as_ref()
        .ok_or("mips need a textured object")?
        .width;
    let alpha = opts
        .get("alpha")
        .map(|file| {
            paint::stencil(dir, file, size, false).map(|rgb| Texture {
                width: size,
                height: size,
                rgb,
            })
        })
        .transpose()?;
    let cut = byte(opts.number("cut", 0.5, 0.004, 1.)?).max(1);
    let aniso = opts.uint("aniso", 8, 1, 16)?;
    let gpu = opts.enabled("gpu", false)?;
    crate::operation::stage("mip_filter");
    let chain = Chain::make(mat, alpha, cut)?;
    let timing = if gpu {
        Some(super::mip_gpu::measure(&chain, aniso)?)
    } else {
        None
    };
    let mut data = Vec::new();
    let mut frames = Vec::new();
    let mut memory = 0usize;
    for (i, level) in chain.levels.iter().enumerate() {
        crate::operation::checkpoint()?;
        let n = level.color.width;
        put_png(out, &format!("base_{i}.png"), n, &level.color.rgb)?;
        for (key, channel) in [
            ("normal", &level.normal),
            ("roughness", &level.rough),
            ("alpha", &level.alpha),
        ] {
            if let Some(t) = channel {
                put_png(out, &format!("{key}_{i}.png"), n, &t.rgb)?
            }
        }
        let bytes = (n * n) as usize
            * (4 + 4 * usize::from(level.normal.is_some()) + usize::from(level.rough.is_some()));
        memory += bytes;
        // A time-resolved pullback at fixed screen resolution. Keep a
        // grazing footprint to exercise anisotropic and trilinear filtering.
        let mut frame = atlas::empty(128);
        let mut elapsed = 0;
        for sub in 0..if n == 1 { 1 } else { steps } {
            crate::operation::checkpoint()?;
            let octave = i as f32 + sub as f32 / steps as f32;
            let period = octave.exp2() / size as f32;
            let dx = Vec2::new(period, 0.);
            let dy = Vec2::new(period * 0.2, period * 4.);
            let footprint = chain.footprint(dx, dy, aniso);
            let start = Instant::now();
            for (j, px) in frame.rgb.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                let uv = Vec2::splat(0.5)
                    + ((j % 128) as f32 - 63.5) * dx
                    + ((j / 128) as f32 - 63.5) * dy;
                *px = atlas::srgb(chain.sample(uv, footprint));
            }
            let time = start.elapsed().as_micros();
            if sub == 0 {
                elapsed = time
            }
            let file = if sub == 0 {
                format!("pullback_{i}.png")
            } else {
                format!("pullback_{i}_step_{sub}.png")
            };
            put_png(out, &file, 128, &frame.rgb)?;
            frames.push(json!({"file":file,"octave":octave,"cpu_frame_us":time,"relative_distance":octave.exp2()}));
        }
        data.push(json!({"level":i,"size":n,"texture_bytes":bytes,"cpu_frame_us":elapsed,
            "gpu_frame_us":timing.as_ref().map(|t|t.times[i]),"alpha_coverage":level.alpha.as_ref().map(|t|coverage(t,cut))}));
    }
    put_json(
        out,
        "manifest.json",
        &json!({"schema":"joltcad.mips.v1","levels":data,"max_anisotropy":aniso,"alpha_cutoff8":cut,
        "gpu":timing.as_ref().map(|t|&t.adapter),"gpu_method":"Optional 256x256 textured draw, median encode/submit/fence time. GPU payload RGBA8 color and alpha, optional RGBA8 normal and R8 roughness, no allocator overhead.",
        "cpu_method":"128x128 grazing footprint, trilinear filtering and principal-axis taps, excludes PNG encoding.",
        "total_texture_bytes":memory,"pullback":frames}),
    )?;
    Ok(format!(
        "{} levels bytes={memory} aniso={aniso} gpu={gpu}",
        chain.levels.len()
    ))
}
