//! Sweep sections in a rotation-minimizing frame, or in a frame constrained
//! by surface normals or guide rails. All law keys are arc-distance fractions.
use super::*;
use std::f32::consts::{FRAC_PI_2, TAU};

const RIBBON: [[f32; 2]; 4] = [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]];
const CHISEL: [[f32; 2]; 6] = [
    [-0.5, -0.5],
    [0.5, -0.5],
    [0.5, -0.1],
    [0.17, 0.5],
    [-0.3, 0.5],
    [-0.5, 0.1],
];

#[derive(Clone, Copy)]
struct Station {
    center: Vec3,
    guide_pos: Vec3,
    contact: Vec3,
    normal: Option<Vec3>,
    x: Option<Vec3>,
    rail_span: Option<f32>,
}
enum Profile {
    Basic(Vec<Vec2>),
    Custom {
        stops: Vec<f64>,
        rows: Vec<Vec<Vec2>>,
    },
}
impl Profile {
    fn read(s: &Scene, o: &Opts, q: Quality, refs: &mut Inputs, r: f32) -> Res<Self> {
        if let Some(v) = o.get("profiles") {
            if o.contains_key("shape") || o.contains_key("sides") {
                return Err("use profiles alone for custom sections".into());
            }
            let mut stops = vec![];
            let mut sections = vec![];
            for token in v.split(',') {
                let (t, k) = if let Some((t, k)) = token.split_once(':') {
                    (between(t, 0., 1.)? as f64, k)
                } else if !v.contains(',') {
                    (0., token)
                } else {
                    return Err("profiles=section or 0:section,...,1:section".into());
                };
                if sections.len() >= 32 || stops.last().is_some_and(|&prev| t <= prev) {
                    return Err("need up to 32 strictly increasing profile keys".into());
                }
                stops.push(t);
                sections.push(refs.section(s, k)?);
            }
            if stops.len() == 1 {
                stops.push(1.);
                sections.push(sections[0]);
            }
            if stops[0] != 0. || stops.last() != Some(&1.) {
                return Err("profiles must cover 0..1".into());
            }
            let matched = sections::profile(&sections)?;
            return Ok(Self::Custom {
                stops,
                rows: matched.rows,
            });
        }
        let points = match o.value("shape", "oval") {
            "oval" => {
                let sides = if o.contains_key("sides") {
                    o.count("sides", 12, 4, 256)?
                } else {
                    q.arc(r, TAU, 8, 256)?.next_multiple_of(4)
                };
                circle_points(sides, 0.5, 0.).collect()
            }
            "ribbon" | "chisel" if o.contains_key("sides") => {
                return Err("sides is for oval profiles".into());
            }
            "ribbon" => RIBBON.map(Vec2::from).to_vec(),
            "chisel" => CHISEL.map(Vec2::from).to_vec(),
            _ => return Err("expected oval, ribbon, chisel or profiles=...".into()),
        };
        Ok(Self::Basic(points))
    }
    fn count(&self) -> usize {
        match self {
            Self::Basic(p) => p.len(),
            Self::Custom { rows, .. } => rows[0].len(),
        }
    }
    fn at(&self, t: f64, width: Option<f32>, height: Option<f32>, scale: f32) -> Res<Vec<Vec2>> {
        let points = match self {
            Self::Basic(p) => {
                return Ok(p
                    .iter()
                    .map(|v| *v * Vec2::new(width.unwrap(), height.unwrap()) * scale)
                    .collect());
            }
            Self::Custom { stops, rows } => {
                let (a, b, u) = bracket_by(stops, t, |&s| s);
                let u = u as f32;
                rows[a]
                    .iter()
                    .zip(&rows[b])
                    .map(|(p, r)| p.lerp(*r, u))
                    .collect::<Vec<_>>()
            }
        };
        let lo = points.iter().copied().fold(Vec2::INFINITY, Vec2::min);
        let hi = points.iter().copied().fold(Vec2::NEG_INFINITY, Vec2::max);
        let size = hi - lo;
        let mul = Vec2::new(
            match width {
                Some(_) if size.x <= 1e-12 => {
                    return Err("interpolated profile collapses in width".into());
                }
                Some(w) => w / size.x,
                None => 1.,
            },
            match height {
                Some(_) if size.y <= 1e-12 => {
                    return Err("interpolated profile collapses in height".into());
                }
                Some(h) => h / size.y,
                None => 1.,
            },
        );
        Ok(points.iter().map(|p| *p * mul * scale).collect())
    }
}

fn cap_scale(t: f64, extent: f64, kind: &str) -> f32 {
    let u = (t / extent).clamp(0., 1.) as f32;
    match kind {
        "tip" => u,
        "round" => (1. - (1. - u).powi(2)).max(0.).sqrt(),
        _ => 1.,
    }
}
fn endpoint_stops(
    stops: &mut Vec<f64>,
    extent: f64,
    kind: &str,
    start: bool,
    q: Quality,
    r: f32,
) -> Res<()> {
    let map = |t: f64| if start { t } else { 1. - t };
    match kind {
        "flat" => {}
        "tip" => stops.push(map(extent)),
        "round" => {
            let n = q.arc(r, FRAC_PI_2, 3, 64)?;
            for i in 1..=n {
                let a = std::f64::consts::FRAC_PI_2 * i as f64 / n as f64;
                stops.push(map(extent * (1. - a.cos())));
            }
        }
        _ => return Err("caps must be flat, round or tip".into()),
    }
    Ok(())
}

pub(super) fn build(s: &Scene, spec: &Spec, q: Quality, refs: &mut Inputs) -> Res<Built> {
    let mounted = spec.op == "inlaywire";
    let mut keys = vec![
        "shape", "profiles", "width", "height", "sides", "roll", "twist", "taper", "branch",
        "start", "end", "caplen", "steps",
    ];
    if mounted {
        keys.extend([
            "axis",
            "faces",
            "embed",
            "clearance",
            "keepout",
            "wall",
            "reach",
        ]);
    } else {
        keys.extend(["up", "bank", "rails"]);
    }
    spec.check(&keys)?;
    let o = &spec.opts;
    let (name, host) = match spec.args.as_slice() {
        [k] if !mounted => (k, None),
        [k, host] if mounted => (k, Some(refs.host(s, host, true)?)),
        _ => {
            return Err(
                "railform id path[,branch...] or inlaywire id path[,branch...] host".into(),
            );
        }
    };
    let curves = name
        .split(',')
        .take(33)
        .map(|k| refs.curve(s, k))
        .collect::<Res<Vec<_>>>()?;
    if curves.len() > 32 {
        return Err("at most 32 sweep branches".into());
    }
    let rails = if let Some(v) = o.get("rails") {
        let rr = v
            .split(',')
            .take(3)
            .map(|k| refs.curve(s, k))
            .collect::<Res<Vec<_>>>()?;
        if rr.len() > 2 || curves.len() > 1 {
            return Err("use one or two rails with a single guide".into());
        }
        rr
    } else {
        vec![]
    };
    let width = Law::read(o, "width", 0.01, 1e-6, 1e5)?;
    let height = Law::read(o, "height", 0.01, 1e-6, 1e5)?;
    let roll = Law::read(o, "roll", 0., -3600., 3600.)?;
    let bank = Law::read(o, "bank", 0., -80., 80.)?;
    let twist = o.number("twist", 0., -3600., 3600.)?;
    let taper = Law::read(o, "taper", 1., 0.0001, 100.)?;
    let branch = o.number("branch", 0.65, 0.005, 10.)?;
    let start = o.value("start", "flat");
    let end = o.value("end", "flat");
    let steps = o.count("steps", 1, 1, 2048)?;
    let up = o.opt_vec("up")?;
    let radius = width.max().max(height.max()) * taper.max() * 0.5;
    let profile = Profile::read(s, o, q, refs, radius)?;
    let custom = matches!(profile, Profile::Custom { .. });
    if custom && mounted {
        return Err("mounted trim needs a centered oval, ribbon or chisel".into());
    }
    let surface = host.map(|obj| mount::Patch::new(obj, o)).transpose()?;
    let mut build = Builder::new(spec.repeat()?);
    let mut total_stations = 0;
    let mut total_length = 0.;
    let mut min_relief = f32::INFINITY;
    for (i, c) in curves.iter().enumerate() {
        let branch_scale = if i == 0 { 1. } else { branch };
        if c.closed && (start != "flat" || end != "flat" || o.contains_key("caplen")) {
            return Err("closed sweeps have no terminal caps".into());
        }
        if c.closed
            && ((width.at(0.) - width.at(1.)).abs() > 1e-7
                || (height.at(0.) - height.at(1.)).abs() > 1e-7
                || (bank.at(0.) - bank.at(1.)).abs() > 1e-5
                || (taper.at(0.) - taper.at(1.)).abs() > 1e-6
                || ((roll.at(1.) + twist - roll.at(0.)).to_radians().cos() - 1.).abs() > 1e-6
                || rails.iter().any(|r| !r.closed))
        {
            return Err(
                "closed path requires matching dimensions, rails and roll at its seam".into(),
            );
        }
        let caplen = o.number(
            "caplen",
            (radius as f64).min(c.length * 0.2) as f32,
            1e-8,
            1e5,
        )? as f64;
        let extent = caplen / c.length;
        if extent * (usize::from(start != "flat") + usize::from(end != "flat")) as f64 >= 1. {
            return Err("terminal caps overlap; reduce caplen".into());
        }
        let mut initial = c.stops.clone();
        // A mathematically straight guide may still cross a local opening
        // or exclusion. Bound projection intervals by its narrowest footprint.
        if mounted {
            let interval = (width.min() * taper.min() * branch_scale * 0.8) as f64;
            let count = (c.length / interval).ceil() as usize;
            if count > 2048 {
                return Err("trim length-to-width ratio exceeds contact sample budget".into());
            }
            for j in 1..count {
                initial.push(j as f64 / count as f64);
            }
        }
        for law in [&width, &height, &taper, &roll, &bank] {
            initial.extend(law.stops());
        }
        if let Profile::Custom { stops, .. } = &profile {
            initial.extend_from_slice(stops);
        }
        for r in &rails {
            initial.extend_from_slice(&r.stops);
        }
        for j in 1..steps {
            initial.push(j as f64 / steps as f64);
        }
        endpoint_stops(&mut initial, extent, start, true, q, radius)?;
        endpoint_stops(&mut initial, extent, end, false, q, radius)?;
        normalize_stops(&mut initial)?;
        let angle = |t: f64| (roll.at(t) + twist * t as f32).to_radians();
        // Integrate requested roll spans explicitly, including complete turns
        // whose endpoints and midpoint would otherwise be indistinguishable.
        let mut extra = vec![];
        for pair in initial.windows(2) {
            let delta = (angle(pair[1]) - angle(pair[0])).abs()
                + (bank.at(pair[1]) - bank.at(pair[0])).abs().to_radians();
            let n = (delta / q.angle).ceil() as usize;
            if n + extra.len() > MAX_STATIONS {
                return Err("twist exceeds station budget".into());
            }
            for j in 1..n {
                extra.push(pair[0] + (pair[1] - pair[0]) * j as f64 / n as f64);
            }
        }
        initial.extend(extra);
        let dims = |t: f64| {
            let scale = taper.at(t) * branch_scale;
            (width.at(t) * scale, height.at(t) * scale)
        };
        let cap = |t: f64| cap_scale(t, extent, start) * cap_scale(1. - t, extent, end);
        let station_at = |t: f64, p: Vec3| -> Res<Station> {
            if let Some(patch) = &surface {
                let (w, h) = dims(t);
                let (center, contact, n) = patch.project(p, w, h, cap(t))?;
                return Ok(Station {
                    center,
                    guide_pos: p,
                    contact,
                    normal: Some(n),
                    x: None,
                    rail_span: None,
                });
            }
            let (x, rail_span) = match rails.as_slice() {
                [a] => (Some(a.at(t) - p), None),
                [a, b] => {
                    let span = b.at(t) - a.at(t);
                    (Some(span), Some(span.length()))
                }
                _ => (None, None),
            };
            Ok(Station {
                center: p,
                guide_pos: p,
                contact: p,
                normal: None,
                x,
                rail_span,
            })
        };
        let mut stops = adaptive(initial, q, |t| {
            let station = station_at(t, c.at(t))?;
            let mut row = vec![station.center];
            for rail in &rails {
                row.push(rail.at(t));
            }
            if let Some(n) = station.normal {
                row.push(station.center + n * radius);
            }
            Ok(row)
        })?;
        let section_at = |t: f64, rail_span: Option<f32>, k: f32| -> Res<Vec<Vec2>> {
            let w = if o.contains_key("width") {
                Some(width.at(t))
            } else if rail_span.is_some() {
                rail_span
            } else if custom {
                None
            } else {
                Some(width.at(t))
            };
            let h = if custom && !o.contains_key("height") {
                None
            } else {
                Some(height.at(t))
            };
            profile.at(t, w, h, taper.at(t) * branch_scale * k)
        };
        // A straight guide can still produce a curved silhouette. Resolve
        // the compound profile laws in an unbent frame before transporting
        // the final rings. This also samples long rails with wide twist.
        if custom
            || rails.len() == 2
            || twist != 0.
            || roll.min() != roll.max()
            || bank.min() != bank.max()
            || (taper.min() != taper.max()
                && (width.min() != width.max() || height.min() != height.max()))
        {
            stops = adaptive(stops, q, |t| {
                let rail_span = match rails.as_slice() {
                    [a, b] => Some(a.at(t).distance(b.at(t))),
                    _ => None,
                };
                let rot = Quat::from_rotation_z(angle(t))
                    * Quat::from_rotation_x(bank.at(t).to_radians());
                let origin = Vec3::Z * (c.length * t) as f32;
                Ok(section_at(t, rail_span, cap(t))?
                    .into_iter()
                    .map(|v| origin + rot * v.extend(0.))
                    .collect())
            })?;
        }
        if stops.len() * profile.count() * 2 + build.count() > MAX_FACES {
            return Err("sweep exceeds triangle budget".into());
        }
        let mut stations = Vec::with_capacity(stops.len());
        let mut tangents = Vec::with_capacity(stops.len());
        let mut distances = Vec::with_capacity(stops.len());
        let mut d = 0.;
        if surface.is_some() {
            for &t in &stops {
                stations.push(station_at(t, c.at(t))?);
            }
            for (j, st) in stations.iter().enumerate() {
                if j > 0 {
                    d += st.center.distance(stations[j - 1].center);
                }
                distances.push(d);
                let last = stations.len() - 1;
                let a = if j == 0 && c.closed {
                    last - 1
                } else {
                    j.saturating_sub(1)
                };
                let b = if j == last && c.closed {
                    1
                } else {
                    (j + 1).min(last)
                };
                let diff = (st.center - stations[a].center).normalize_or_zero()
                    + (stations[b].center - st.center).normalize_or_zero();
                tangents.push(project_axis(diff, st.normal.unwrap())?);
            }
        } else {
            for &t in &stops {
                let (p, tan) = c.at_and_tangent(t)?;
                stations.push(station_at(t, p)?);
                tangents.push(tan);
                distances.push((t * c.length) as f32);
            }
        }
        let axes = if surface.is_none() && rails.is_empty() {
            frames(&tangents, &stops, up, c.closed)?
        } else {
            vec![]
        };
        let mut rows: Vec<Ring> = Vec::with_capacity(stops.len());
        let mut prev_ring_n = Vec3::ZERO;
        for (j, &t) in stops.iter().enumerate() {
            let st = stations[j];
            let dir = tangents[j];
            let base = if let Some(n) = st.normal {
                n.cross(dir).normalize()
            } else if let Some(x) = st.x {
                project_axis(x, dir)?
            } else {
                axes[j]
            };
            let x = Quat::from_axis_angle(dir, angle(t)) * base;
            let y = Quat::from_axis_angle(x, bank.at(t).to_radians()) * dir.cross(x);
            let ring_n = x.cross(y);
            let k = cap(t);
            let p = if k == 0. {
                vec![st.center]
            } else {
                section_at(t, st.rail_span, k)?
                    .into_iter()
                    .map(|uv| st.center + x * uv.x + y * uv.y)
                    .collect::<Vec<_>>()
            };
            if let Some(patch) = &surface {
                let (w, h) = dims(t);
                min_relief = min_relief.min(patch.verify(
                    st.guide_pos,
                    st.contact,
                    st.normal.unwrap(),
                    st.center,
                    x,
                    dir,
                    w,
                    h,
                    &p,
                    k,
                )?);
            }
            if j > 0 && rows[j - 1].p.len() == p.len() && p.len() > 1 {
                let forward = ring_n + prev_ring_n;
                for (&a, &b) in rows[j - 1].p.iter().zip(&p) {
                    if (b - a).dot(forward) <= 0. {
                        return Err(format!(
                            "profile folds at station {j}; reduce radius or split the cusp"
                        ));
                    }
                }
            }
            prev_ring_n = ring_n;
            if c.closed && j + 1 == stops.len() {
                if p.iter()
                    .zip(&rows[0].p)
                    .any(|(a, b)| a.distance(*b) > radius * 1e-4 + 1e-6)
                {
                    return Err("profile seam does not close".into());
                }
                rows.push(Ring::new(rows[0].p.clone(), distances[j]));
            } else {
                rows.push(Ring::new(p, distances[j]));
            }
        }
        if let Some(patch) = &surface {
            for j in 1..stops.len() {
                let (w0, h0) = dims(stops[j - 1]);
                let (w1, h1) = dims(stops[j]);
                let seg_r = (w0.max(h0) * cap(stops[j - 1])).max(w1.max(h1) * cap(stops[j])) * 0.5;
                patch.exclusions(stations[j - 1].center, stations[j].center, seg_r)?;
                let t = (stops[j] + stops[j - 1]) * 0.5;
                let center = stations[j].center.lerp(stations[j - 1].center, 0.5);
                let (w, h) = dims(t);
                patch.check_span(c.at(t), center, w, h, cap(t))?;
            }
        }
        build.tube(&rows, &[0], !c.closed)?;
        total_stations += rows.len();
        total_length += *distances.last().unwrap();
    }
    let mut out = build.finish(spec.crease(
        if custom || o.value("shape", "oval") != "oval" {
            32.
        } else {
            62.
        },
    )?)?;
    out.describe(0, "wire", width.max().min(height.max()), None);
    out.report = format!(
        "branches={} stations={} columns={} length_m={total_length:.8} repeat_m={} chord_m={:.8}",
        curves.len(),
        total_stations,
        profile.count(),
        spec.repeat()?,
        q.chord
    );
    if let Some(p) = surface {
        out.report.push_str(&format!(
            " embed_m={} relief_m={min_relief:.8} projected={}",
            p.embed, total_stations
        ));
    }
    Ok(out)
}
