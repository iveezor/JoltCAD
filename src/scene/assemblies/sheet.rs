//! Diagnostic orthographic passes. Rasterize selected frontmost samples into
//! one depth buffer. No material, helper object or override gets into a GLB.
use super::*;
use crate::{delivery, operation::checkpoint};
use glam::DVec2 as P;
use serde_json::json;

#[derive(Clone, Copy)]
struct Sample {
    depth: f64,
    p: V,
    n: V,
    object: usize,
    face: usize,
}
const EMPTY: Sample = Sample {
    depth: f64::NEG_INFINITY,
    p: V::ZERO,
    n: V::ZERO,
    object: usize::MAX,
    face: usize::MAX,
};
impl Sample {
    fn valid(self) -> bool {
        self.object != usize::MAX
    }
}

struct Screen {
    size: usize,
    center: V,
    span: f64,
    environment: V,
    radius: f64,
    view: V,
    right: V,
    up: V,
}
impl Screen {
    fn new(s: &Scene, keys: &[String], size: usize, az: f64, el: f64) -> Res<Self> {
        let view = view_direction(az, el);
        let right = V::new(az.to_radians().cos(), az.to_radians().sin(), 0.);
        let up = view.cross(right);
        let basis = DMat3::from_cols(right, up, view);
        let mut lo = V::splat(f64::INFINITY);
        let mut hi = -lo;
        let (mut low, mut high) = (lo, hi);
        for key in keys {
            let o = s.get(key)?;
            for (i, &p) in o.mesh.positions.iter().enumerate() {
                if i.is_multiple_of(4096) {
                    checkpoint()?;
                }
                let point = checked(world(o, Vec3::from(p).as_dvec3()))?;
                low = low.min(point);
                high = high.max(point);
                let q = basis.transpose() * point;
                lo = lo.min(q);
                hi = hi.max(q);
            }
        }
        let center = basis * ((lo + hi) * 0.5);
        let span = (hi - lo).truncate().max_element() * 1.06;
        if !span.is_finite() || span < 1e-9 {
            return Err("empty orthographic silhouette".into());
        }
        Ok(Self {
            size,
            center,
            span,
            environment: (low + high) * 0.5,
            radius: 3. * low.distance(high),
            view,
            right,
            up,
        })
    }
    fn xy(&self, p: V) -> P {
        let p = p - self.center;
        P::new(p.dot(self.right), -p.dot(self.up)) * (self.size as f64 / self.span)
            + (self.size as f64 - 1.) * 0.5
    }
    fn raster(&self, s: &Scene, keys: &[String]) -> Res<Vec<Sample>> {
        let size = self.size;
        let mut pixels = vec![EMPTY; size * size];
        let mut budget = 96_000_000usize;
        for (object, key) in keys.iter().enumerate() {
            let o = s.get(key)?;
            let q = rot(o);
            let scale = o.scale.as_dvec3();
            for (face, tri) in o.mesh.indices.as_chunks::<3>().0.iter().enumerate() {
                if face.is_multiple_of(512) {
                    checkpoint()?;
                }
                let p = triangle(o, *tri);
                let [a, b, c] = p.map(|x| self.xy(x));
                let lo = a.min(b).min(c).ceil().max(P::ZERO);
                let hi = a.max(b).max(c).floor().min(P::splat(size as f64 - 1.));
                let det = (b - a).perp_dot(c - a);
                if !lo.cmple(hi).all() || det.abs() < 1e-12 {
                    continue;
                }
                let (x0, x1, y0, y1) = (lo.x as usize, hi.x as usize, lo.y as usize, hi.y as usize);
                budget = budget
                    .checked_sub((x1 - x0 + 1) * (y1 - y0 + 1))
                    .ok_or("sheet overdraw limit, reduce size or isolate fewer parts")?;
                let normals = tri.map(|v| {
                    (q * (Vec3::from(o.mesh.normals[v as usize]).as_dvec3() / scale))
                        .normalize_or_zero()
                });
                let face_n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
                for y in y0..=y1 {
                    if y.is_multiple_of(64) {
                        checkpoint()?;
                    }
                    for x in x0..=x1 {
                        let v = P::new(x as f64, y as f64) - a;
                        let r = v.perp_dot(c - a) / det;
                        let t = (b - a).perp_dot(v) / det;
                        let w = 1. - r - t;
                        if r.min(t).min(w) < -1e-9 {
                            continue;
                        }
                        let pos = p[0] * w + p[1] * r + p[2] * t;
                        let depth = (pos - self.center).dot(self.view);
                        let hit = &mut pixels[y * size + x];
                        if hit.depth >= depth {
                            continue;
                        }
                        let n = (normals[0] * w + normals[1] * r + normals[2] * t)
                            .try_normalize()
                            .or_else(|| (face_n != V::ZERO).then_some(face_n))
                            .unwrap_or(self.view);
                        *hit = Sample {
                            depth,
                            p: pos,
                            n,
                            object,
                            face,
                        };
                    }
                }
            }
        }
        Ok(pixels)
    }

    /// A finite spherical strip environment makes lines move continuously
    /// over flat and curved panels. The same environment is used on every part.
    fn stripes(&self, p: Sample) -> (f64, f64) {
        let reflected = p.n * (2. * p.n.dot(self.view)) - self.view;
        let x = (p.p - self.environment) / self.radius;
        let b = x.dot(reflected);
        let distance = -b + (b * b + 1. - x.length_squared()).sqrt();
        let ray = x + reflected * distance;
        let phase = (ray.x + 0.33 * ray.z + 0.12 * ray.y) * 25.;
        let stripe = (phase * std::f64::consts::TAU).cos();
        let zebra = (0.5 + stripe * 3.).clamp(0., 1.);
        let lines = (1. - (phase - phase.round()).abs() * 10.).clamp(0., 1.);
        (zebra, lines)
    }

    fn curvature(&self, pixels: &[Sample], k: usize) -> f64 {
        let a = pixels[k];
        let (x, y) = (k % self.size, k / self.size);
        let mut total = 0.;
        let mut n = 0;
        for j in [
            x.checked_sub(1).map(|_| k - 1),
            (x + 1 < self.size).then_some(k + 1),
            y.checked_sub(1).map(|_| k - self.size),
            (y + 1 < self.size).then_some(k + self.size),
        ]
        .into_iter()
        .flatten()
        {
            let b = pixels[j];
            if b.object != a.object || b.n.dot(a.n) < 0.9 {
                continue;
            }
            let d = b.p - a.p;
            if d.length_squared() < 1e-20 || d.length() > 6. * self.span / self.size as f64 {
                continue;
            }
            total -= (b.n - a.n).dot(d) / d.length_squared();
            n += 1;
        }
        total / n.max(1) as f64
    }
}

fn color(a: [u8; 3], b: [u8; 3], n: f64) -> [u8; 3] {
    std::array::from_fn(|i| {
        (a[i] as f64 + (b[i] as f64 - a[i] as f64) * n.clamp(0., 1.)).round() as u8
    })
}
fn signed_color(v: f64) -> [u8; 3] {
    color(
        [236, 235, 218],
        if v < 0. { [24, 91, 172] } else { [215, 60, 30] },
        v.abs(),
    )
}
fn png(size: usize, rgb: &[u8]) -> Res<Vec<u8>> {
    crate::media::encode_rgb_png(size as u32, size as u32, rgb, false)
}
const PASSES: [&str; 5] = ["zebra", "lines", "curvature", "sections", "deviation"];
struct Sheet {
    size: usize,
    passes: Vec<Vec<u8>>,
    report: serde_json::Value,
}

fn render(
    s: &Scene,
    selector: &str,
    az: &str,
    el: &str,
    opts: &[&str],
    only: Option<usize>,
) -> Res<Sheet> {
    let terminal = only.is_some();
    if opts.len() > if terminal { 2 } else { 3 } {
        return Err("expected [reference|- [range [size]]]".into());
    }
    let (az, el) = (angle(az)?, elevation(el)?);
    let selected = s.select(selector)?;
    let reference = opts.first().copied().filter(|&k| k != "-");
    if only == Some(4) && reference.is_none() {
        return Err("deviation needs a reference object or selector".into());
    }
    let compare = reference.map(|k| s.select(k)).transpose()?;
    let limit = positive(s, opts.get(1).copied().unwrap_or("3mm"))?;
    if limit < 1e-9 {
        return Err("sheet range too small".into());
    }
    let size = if terminal {
        64
    } else {
        count(opts.get(2).copied().unwrap_or("512"), 64, 1024)?
    };
    let screen = Screen::new(s, &selected, size, az, el)?;
    let samples = screen.raster(s, &selected)?;
    let target = compare
        .as_ref()
        .map(|keys| screen.raster(s, keys))
        .transpose()?;
    let channels = if target.is_some() { 5 } else { 4 };
    let out_count = if only.is_some() { 1 } else { channels };
    let mut passes: Vec<_> = (0..out_count)
        .map(|_| Vec::with_capacity(size * size * 3))
        .collect();
    let want = |pass: usize| only.is_none_or(|k| k == pass);
    let mut coverage = 0;
    let mut common = 0;
    let mut max_delta = (0.0_f64, EMPTY);
    let mut max_k = (0.0_f64, EMPTY);
    let mut sum = 0.;
    for (i, &p) in samples.iter().enumerate() {
        if i.is_multiple_of(4096) {
            checkpoint()?;
        }
        if !p.valid() {
            for (slot, buf) in passes.iter_mut().enumerate() {
                let layer = only.unwrap_or(slot);
                let c = if layer == 4 && target.as_ref().is_some_and(|t| t[i].valid()) {
                    [238, 184, 41]
                } else {
                    [29, 33, 37]
                };
                buf.extend(c);
            }
            continue;
        }
        coverage += 1;
        let k = screen.curvature(&samples, i);
        if k.abs() > max_k.0.abs() || !max_k.1.valid() {
            max_k = (k, p);
        }
        let mut emit = |layer: usize, rgb: [u8; 3]| {
            if let Some(k) = only {
                if k == layer {
                    passes[0].extend(rgb);
                }
            } else {
                passes[layer].extend(rgb);
            }
        };
        if want(0) || want(1) {
            let (stripe, line) = screen.stripes(p);
            if want(0) {
                emit(0, color([12, 16, 22], [252, 250, 245], stripe));
            }
            if want(1) {
                emit(1, color([37, 57, 83], [245, 249, 255], line));
            }
        }
        if want(2) {
            emit(2, signed_color((k * screen.span / 2.).asinh() / 2.));
        }
        if want(3) {
            let section = (p.p.z - screen.center.z) / screen.span * 24.;
            let section_line =
                ((section - section.round()).abs() * size as f64 / 24.).clamp(0., 1.);
            emit(3, color([249, 173, 62], [53, 68, 85], section_line));
        }
        if let Some(t) = &target {
            let c = if t[i].valid() {
                let d = p.depth - t[i].depth;
                if d.abs() > max_delta.0.abs() || !max_delta.1.valid() {
                    max_delta = (d, p);
                }
                sum += d * d;
                common += 1;
                signed_color(d / limit)
            } else {
                [189, 62, 169]
            };
            if want(4) {
                emit(4, c);
            }
        }
    }
    if coverage == 0 {
        return Err("view contains no visible samples".into());
    }
    let peak = |sample: Sample| {
        sample.valid().then(||json!({"part":selected[sample.object],"triangle":sample.face,"world_m":sample.p.to_array()}))
    };
    let report = json!({
        "selection":selector,"azimuth_deg":az,"elevation_deg":el,"pixels_per_side":size,
        "center_m":screen.center.to_array(),"span_m":screen.span,"covered_pixels":coverage,
        "peak_curvature_inv_m":max_k.0,"curvature_peak":peak(max_k.1),
        "reference":reference,"shared_pixels":common,"unmatched_pixels":target.as_ref().map(|p|samples.iter().zip(p).filter(|(a,b)|a.valid()!=b.valid()).count()),
        "depth_range_mm":limit*1000.,"peak_signed_depth_mm":max_delta.1.valid().then_some(max_delta.0*1000.),
        "depth_peak":peak(max_delta.1),"rms_depth_mm":(common>0).then(||(sum/common as f64).sqrt()*1000.),
        "deviation_legend":"Orthographic depth along the eye vector. Red toward eye, blue away. Gold only in reference, violet only in selection.",
        "passes":&PASSES[..channels]
    });
    Ok(Sheet {
        size,
        passes,
        report,
    })
}

pub(super) fn map(
    s: &Scene,
    selector: &str,
    mode: &str,
    az: &str,
    el: &str,
    opts: &[&str],
) -> Res<String> {
    let k = PASSES
        .iter()
        .position(|&v| v == mode)
        .ok_or("expected zebra, lines, curvature, sections or deviation")?;
    let sheet = render(s, selector, az, el, opts, Some(k))?;
    let rgb = &sheet.passes[0];
    let mut result = sheet.report.to_string();
    for line in rgb.chunks_exact(sheet.size * 3) {
        result.push('\n');
        for &px in line.as_chunks::<3>().0 {
            let glyph = if px == [29, 33, 37] {
                ' '
            } else if k == 2 || k == 4 {
                match px[0] as i32 - px[2] as i32 {
                    d if d < -75 => '<',
                    d if d < -5 => '-',
                    d if d > 115 => '>',
                    d if d > 35 => '+',
                    _ => '.',
                }
            } else {
                b" .:-~+*#%@"[(px[0] as usize) * 10 / 256] as char
            };
            result.push(glyph);
        }
    }
    Ok(result)
}

pub(in crate::scene) fn write(s: &Scene, fields: &[&str], dir: &Path) -> Res<String> {
    let ["bodysheet", folder, selector, az, el, opts @ ..] = fields else {
        return Err("bodysheet NEW_FOLDER S az el [reference|- [range=3mm [size=512]]]".into());
    };
    if !delivery::safe(folder) {
        return Err("expected a fresh sibling folder".into());
    }
    delivery::bundle(&dir.join(folder), |out| {
        checkpoint()?;
        let sheet = render(s, selector, az, el, opts, None)?;
        for (&name, rgb) in PASSES.iter().zip(&sheet.passes) {
            checkpoint()?;
            out.put(&format!("{name}.png"), &png(sheet.size, rgb)?)?;
        }
        out.put(
            "review.json",
            &serde_json::to_vec_pretty(&sheet.report).map_err(|e| e.to_string())?,
        )?;
        Ok(sheet.report.to_string())
    })
}
