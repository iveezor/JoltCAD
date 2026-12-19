//! The right singular vectors of the differential from physical surface
//! coordinates to image pixels identify the maximum sampling direction.
//! Accumulate quantiles by clipped world area, never by triangle count.
use super::*;

struct Sample {
    area: f64,
    ratio: f64,
    raw: f64,
    density: f64,
    minor: f64,
    direction: DVec3,
    chart: usize,
    face: usize,
}
pub(super) fn axis(s: &str) -> Res<usize> {
    match s {
        "x" => Ok(0),
        "y" => Ok(1),
        "z" => Ok(2),
        _ => Err("expected x|y|z".into()),
    }
}
fn clipped_area(p: [DVec3; 3], band: Option<(usize, f64, f64)>) -> f64 {
    let Some((axis, lo, hi)) = band else {
        return (p[1] - p[0]).cross(p[2] - p[0]).length() * 0.5;
    };
    let mut poly = p.to_vec();
    for (sign, level) in [(1., lo), (-1., hi)] {
        if poly.is_empty() {
            return 0.;
        }
        let mut next = Vec::with_capacity(5);
        let mut last = poly[poly.len() - 1];
        for &v in &poly {
            let a = sign * (last[axis] - level);
            let b = sign * (v[axis] - level);
            if (a >= 0.) != (b >= 0.) {
                next.push(last.lerp(v, a / (a - b)))
            }
            if b >= 0. {
                next.push(v)
            }
            last = v;
        }
        poly = next;
    }
    (2..poly.len())
        .map(|i| (poly[i - 1] - poly[0]).cross(poly[i] - poly[0]).length() * 0.5)
        .sum()
}

fn weighted(samples: &mut [Sample], total: f64, p: f64, key: fn(&Sample) -> f64) -> f64 {
    samples.sort_unstable_by(|a, b| key(a).total_cmp(&key(b)));
    let mut sum = 0.;
    for row in &*samples {
        sum += row.area;
        if sum >= p * total {
            return key(row);
        }
    }
    key(samples.last().unwrap())
}
fn singular(x: DVec2, y: DVec2) -> (f64, f64, f64) {
    let a = x.length_squared();
    let b = y.length_squared();
    let c = 2. * x.dot(y);
    let high = ((a + b + (a - b).hypot(c)) * 0.5).sqrt();
    let low = if high > 0. {
        x.perp_dot(y).abs() / high
    } else {
        0.
    };
    let angle = 0.5 * c.atan2(a - b);
    (
        if low > 0. { high / low } else { f64::INFINITY },
        low,
        angle,
    )
}
fn dimensions(x: &str) -> Res<DVec2> {
    let (w, h) = x.split_once('x').unwrap_or((x, x));
    Ok(DVec2::new(
        integer(w, "image width", 1, 16384)? as f64,
        integer(h, "image height", 1, 16384)? as f64,
    ))
}
pub(super) struct Analysis {
    pub(super) density: f64,
    pub(super) p95: f64,
    pub(super) text: String,
}
pub(super) fn check(s: &Scene, selector: &str, args: &[&str]) -> Res<String> {
    analyze(s, selector, args).map(|a| a.text)
}
pub(super) fn analyze(s: &Scene, selector: &str, args: &[&str]) -> Res<Analysis> {
    let (args, strict) = args
        .strip_suffix(&["strict"])
        .map_or((args, false), |rest| (rest, true));
    let opts = Options::parse(
        args,
        &[
            "size", "limit", "min", "grain", "band", "normal", "scale", "island", "set",
        ],
    )?;
    let set = opts.uint("set", 0, 0, 7)?;
    let mut staged;
    let s = if set == 0 {
        s
    } else {
        let names = s.select(selector)?;
        if names
            .iter()
            .map(|name| s.objects[name].tris())
            .sum::<usize>()
            > 524288
        {
            return Err("uvcheck exceeds 524288 faces, narrow selection".into());
        }
        staged = s.clone();
        for name in names {
            let coords = mapping::get(s, &name, set)?;
            let mesh = mapping::with_uvs(&s.objects[&name].mesh, &coords)?;
            islands::reassign(&mut staged, &name, &mesh)?;
            Arc::make_mut(&mut staged.objects)
                .get_mut(&name)
                .unwrap()
                .mesh = Arc::new(mesh);
        }
        &staged
    };
    let size = opts.get("size").map(dimensions).transpose()?;
    let limit = opts.number("limit", 1.25, 1., 1e6)? as f64;
    let min = opts.number("min", 1., 0., 1e6)? as f64;
    let repeat = opts.number("scale", 1., 1e-6, 1e6)? as f64;
    let band = match opts.get("band") {
        None => None,
        Some(x) => {
            let [a, start, end] = tuple::<3>(x)?;
            let (lo, hi) = (scalar(start)? as f64, scalar(end)? as f64);
            if lo >= hi {
                return Err("band expects axis,min,max in world meters".into());
            }
            Some((axis(a)?, lo, hi))
        }
    };
    let normal = match opts.get("normal") {
        None => None,
        Some(x) => {
            let [a, threshold] = tuple::<2>(x)?;
            Some((
                axis(a)?,
                bounded(threshold, "normal threshold", 0., 1.)? as f64,
            ))
        }
    };
    let grain = opts.get("grain").unwrap_or("equal");
    let correction = match grain {
        "equal" => DVec2::ONE,
        value => {
            let [a, v] = tuple::<2>(value)?;
            let r = bounded(v, "grain ratio", 1., 1e6)? as f64;
            match a {
                "u" => DVec2::new(r, 1.),
                "v" => DVec2::new(1., r),
                _ => return Err("grain expects equal|u,ratio|v,ratio".into()),
            }
        }
    };
    let mut samples = Vec::new();
    let mut charts = Vec::new();
    let mut area = 0.;
    let mut pixels = 0.;
    let mut collapsed = 0;
    let mut mirrored = 0;
    let mut faces = 0;
    let mut assumed = 0;
    for (name, draw) in s.selected(selector)? {
        let m = &draw.mesh;
        faces += m.indices.len() / 3;
        if faces > 524288 {
            return Err("uvcheck exceeds 524288 faces, narrow selection".into());
        }
        let resolution =
            size.unwrap_or_else(|| match draw.mat.channels().into_iter().flatten().next() {
                Some(tex) => DVec2::new(tex.width as f64, tex.height as f64),
                None => {
                    assumed += 1;
                    DVec2::splat(1024.)
                }
            }) * repeat;
        let (labels, count) = atlas::islands(m);
        let offset = charts.len();
        let wanted = opts
            .get("island")
            .map(|label| island_index(s, &name, label, count))
            .transpose()?;
        for i in 0..count {
            charts.push(island_name(s, &name, i));
        }
        for (f, t) in m.indices.as_chunks::<3>().0.iter().enumerate() {
            if f.is_multiple_of(4096) {
                crate::operation::checkpoint()?;
            }
            if wanted.is_some_and(|label| labels[f] != label) {
                continue;
            }
            let pos = t.map(|i| {
                draw.matrix
                    .as_dmat4()
                    .transform_point3(Vec3::from(m.positions[i as usize]).as_dvec3())
            });
            let delta = pos[1] - pos[0];
            let other = pos[2] - pos[0];
            let n = delta
                .cross(other)
                .try_normalize()
                .ok_or_else(|| format!("{name}: degenerate face {f}"))?;
            if normal.is_some_and(|(axis, threshold)| n[axis].abs() < threshold) {
                continue;
            }
            let weight = clipped_area(pos, band);
            if weight <= 0. {
                continue;
            }
            let x = delta.normalize();
            let y = n.cross(x);
            let [u, v, w] = t.map(|i| Vec2::from(m.uvs[i as usize]).as_dvec2() * resolution);
            let dx = (v - u) / delta.length();
            let dy = (w - u - dx * other.dot(x)) / other.dot(y);
            let dx = dx * 0.001;
            let dy = dy * 0.001;
            let (raw, minor, phi) = singular(dx, dy);
            let (ratio, _, _) = singular(dx / correction, dy / correction);
            if !ratio.is_finite() {
                collapsed += 1
            }
            let det = dx.perp_dot(dy);
            if det < 0. {
                mirrored += 1
            }
            area += weight;
            pixels += weight * det.abs();
            let direction = x * phi.cos() + y * phi.sin();
            samples.push(Sample {
                area: weight,
                ratio,
                raw,
                density: det.abs().sqrt(),
                minor,
                direction,
                chart: offset + labels[f],
                face: f,
            });
        }
    }
    if samples.is_empty() {
        return Err("no surface in requested UV analysis region".into());
    }
    let density = (pixels / area).sqrt();
    let density50 = weighted(&mut samples, area, 0.5, |m| m.density);
    let min05 = weighted(&mut samples, area, 0.05, |m| m.minor);
    let p50 = weighted(&mut samples, area, 0.5, |m| m.ratio);
    let p95 = weighted(&mut samples, area, 0.95, |m| m.ratio);
    let raw95 = weighted(&mut samples, area, 0.95, |m| m.raw);
    let flagged = collapsed > 0 || p95 > limit;
    let low = min05 < min;
    let mut summary = format!(
        "stretch={} p50={p50:.5} p95={p95:.5} raw_p95={raw95:.5} limit={limit:.4} grain={grain} collapsed={collapsed} density={} texels/mm={density:.5} median={density50:.5} minor_p05={min05:.5} min={min:.4} area_cm2={:.5} faces={} mirrored={mirrored} assumed_1024={assumed}",
        if flagged { "warn" } else { "pass" },
        if low { "low" } else { "pass" },
        area * 1e4,
        samples.len()
    );
    summary += &format!(" set={set}");
    samples.sort_unstable_by(|a, b| a.chart.cmp(&b.chart).then(a.ratio.total_cmp(&b.ratio)));
    let mut worst = Vec::new();
    for island in samples.chunk_by(|a, b| a.chart == b.chart) {
        let weight = island.iter().map(|f| f.area).sum::<f64>();
        let mut total = 0.;
        let row = island
            .iter()
            .find(|f| {
                total += f.area;
                total >= weight * 0.95
            })
            .unwrap_or_else(|| island.last().unwrap());
        worst.push((row, weight));
    }
    worst.sort_unstable_by(|(a, wa), (b, wb)| {
        b.ratio
            .total_cmp(&a.ratio)
            .then(wb.total_cmp(wa))
            .then(a.chart.cmp(&b.chart))
    });
    summary += &format!(" islands={}", worst.len());
    for (row, weight) in worst.into_iter().take(8) {
        let d = row.direction;
        summary += &format!(
            "\n{} p95={:.5} major_xyz={:.4},{:.4},{:.4} face={} area={:.2}%",
            charts[row.chart],
            row.ratio,
            d.x,
            d.y,
            d.z,
            row.face,
            100. * weight / area
        );
    }
    if strict && (flagged || low) {
        return Err(summary);
    }
    Ok(Analysis {
        density,
        p95,
        text: summary,
    })
}
