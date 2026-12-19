//! Section-driven ornament. Every ridge, land, trough and tip belongs to
//! the same closed skin, with named finish slots in triangle order.
use super::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

fn dimensions(o: &Opts, defaults: [f32; 3]) -> Res<[f32; 3]> {
    Ok([
        o.number("length", defaults[0], 1e-5, 1e5)?,
        o.number("width", defaults[1], 1e-5, 1e5)?,
        o.number("height", defaults[2], 1e-5, 1e5)?,
    ])
}
struct Grind {
    length: f32,
    half: Vec2,
    fuller: f32,
    depth: f32,
    edge: f32,
    ridge: f32,
    point: f32,
    bulge: f32,
}
impl Grind {
    fn read(spec: &Spec) -> Res<Self> {
        spec.check(&[
            "length", "width", "height", "fuller", "depth", "edge", "ridge", "point", "style",
            "polish", "floor", "land", "steps",
        ])?;
        if !spec.args.is_empty() {
            return Err("bladegrind id [key=value ...]".into());
        }
        let o = &spec.opts;
        let [length, w, h] = dimensions(o, [0.82, 0.074, 0.012])?;
        let half = Vec2::new(w, h) * 0.5;
        let fuller = o.number("fuller", w * 0.26, 1e-6, w)?;
        let depth = o.number("depth", h * 0.13, 1e-7, h)?;
        let edge = o.number("edge", h * 0.025, 1e-7, h)?;
        let ridge = o.number("ridge", w * 0.255, 1e-6, w)?;
        let point = o.number("point", 0.79, 0.05, 0.98)?;
        let bulge = match o.value("style", "flat") {
            "flat" => 0.,
            "hollow" => -0.18,
            "convex" => 0.18,
            _ => return Err("grind style must be flat, hollow or convex".into()),
        };
        if edge >= half.y * 0.65
            || depth >= half.y * 0.95
            || ridge <= fuller * 0.5 + depth * 0.7 + edge
            || ridge >= half.x - edge * 2.
        {
            return Err(
                "edge, ridge or groove wall collides; leave a land and positive fuller thickness"
                    .into(),
            );
        }
        Ok(Self {
            length,
            half,
            fuller,
            depth,
            edge,
            ridge,
            point,
            bulge,
        })
    }
    fn scale(&self, t: f32) -> Vec2 {
        let u = ((t - self.point) / (1. - self.point)).clamp(0., 1.);
        Vec2::new(1. - u.powf(1.65), 1. - u.powf(1.3))
    }
    fn section(&self, q: Quality) -> Res<(Vec<Vec2>, Vec<u8>)> {
        let mut pts = vec![Vec2::new(self.half.x, 0.)];
        let mut tags = vec![];
        let mut add = |p, tag| {
            pts.push(p);
            tags.push(tag);
        };
        let n = q.arc(self.edge, FRAC_PI_2, 2, 64)?;
        for i in 1..=n {
            let phi = FRAC_PI_2 * i as f32 / n as f32;
            add(
                Vec2::new(self.half.x - self.edge, 0.) + Vec2::from_angle(phi) * self.edge,
                1,
            );
        }
        let shoulder = self.edge.min(self.half.y * 0.2);
        let a = Vec2::new(self.half.x - self.edge, self.edge);
        let b = Vec2::new(self.ridge + shoulder, self.half.y - shoulder * 0.4);
        let grind = |u: f32| {
            Vec2::new(
                a.x + (b.x - a.x) * u,
                a.y + (b.y - a.y) * (u + 4. * self.bulge * u * (1. - u)),
            )
        };
        let samples = adaptive(vec![0., 1.], q, |t| Ok(vec![grind(t as f32).extend(0.)]))?;
        for t in samples.into_iter().skip(1) {
            add(grind(t as f32), 0);
        }
        add(Vec2::new(self.ridge, self.half.y), 2);
        add(
            Vec2::new(self.fuller * 0.5 + self.depth * 0.7, self.half.y),
            2,
        );
        add(Vec2::new(self.fuller * 0.5, self.half.y - self.depth), 3);
        add(Vec2::new(0., self.half.y - self.depth), 3);
        let mut ring = vec![];
        let mut sides = vec![];
        for quadrant in 0..4 {
            let sign = [
                Vec2::ONE,
                Vec2::new(-1., 1.),
                -Vec2::ONE,
                Vec2::new(1., -1.),
            ][quadrant];
            for i in 0..tags.len() {
                let j = if quadrant % 2 == 0 {
                    i
                } else {
                    tags.len() - 1 - i
                };
                ring.push(pts[j + quadrant % 2] * sign);
                sides.push(tags[j]);
            }
        }
        Ok((ring, sides))
    }
}
pub(super) fn slice(s: &Scene, k: &str, t: &str) -> Res<String> {
    let r = recipes::get(s, k)?;
    let spec = r
        .stack
        .iter()
        .find(|a| a.op == "bladegrind")
        .ok_or("expected bladegrind recipe")?;
    let g = Grind::read(spec)?;
    let u = between(t, 0., 1.)?;
    let f = g.scale(u);
    Ok(format!(
        "{k} z_m={:.8} width_m={:.8} height_m={:.8} edge_m={:.8} fuller_m={:.8} floor_thickness_m={:.8} ridge_x_m={:.8} tip={}",
        g.length * u,
        g.half.x * 2. * f.x,
        g.half.y * 2. * f.y,
        g.edge * f.x,
        g.fuller * f.x,
        (g.half.y - g.depth) * 2. * f.y,
        g.ridge * f.x,
        u == 1.
    ))
}
pub(super) fn blade(spec: &Spec, q: Quality) -> Res<Built> {
    let g = Grind::read(spec)?;
    let o = &spec.opts;
    let (perimeter, tags) = g.section(q)?;
    let mut initial = vec![0., g.point as f64, 1.];
    // Very long strips on a tiny polished edge can round their corner
    // angle to zero in an f32 importer. Bound the aspect ratio on the
    // straight land, independently of the adaptive tip.
    let shortest = perimeter
        .iter()
        .zip(perimeter.iter().cycle().skip(1))
        .map(|(a, b)| a.distance(*b))
        .fold(f32::INFINITY, f32::min);
    let straight = ((g.length * g.point / (shortest * 1024.)).ceil() as usize).max(1);
    if straight > 512 {
        return Err("micro-bevel too fine for the blade length".into());
    }
    initial.extend((1..straight).map(|j| g.point as f64 * j as f64 / straight as f64));
    let steps = o.count("steps", 1, 1, 512)?;
    for j in 1..steps {
        initial.push(j as f64 / steps as f64);
    }
    let stations = adaptive(initial, q, |t| {
        let scale = g.scale(t as f32);
        Ok(vec![(g.half * scale).extend(t as f32 * g.length)])
    })?;
    if stations.len() * perimeter.len() * 2 > MAX_FACES {
        return Err("blade tessellation exceeds budget".into());
    }
    let mut rows = vec![];
    for &t in &stations {
        let z = g.length * t as f32;
        let scale = g.scale(t as f32);
        let pts = if t == 1. {
            vec![Vec3::Z * z]
        } else {
            perimeter.iter().map(|v| (*v * scale).extend(z)).collect()
        };
        rows.push(Ring::new(pts, z));
    }
    let mut b = Builder::new(spec.repeat()?);
    let tip = rows.pop().unwrap();
    let last = rows.last().unwrap();
    // The f32 angle between two rays from the pole to adjacent micro-bevel
    // samples can round to zero. Coalesce just the polished arc in the
    // last half-span. Keep every land, groove and material boundary.
    let distance = g.length - last.v;
    let arc = tags.iter().take_while(|&&tag| tag == 1).count();
    let quarter = perimeter.len() / 4;
    let spacing = last.p[0].distance(last.p[1]);
    let mut segments =
        ((arc as f32 * spacing / (distance * 0.001)) as usize).clamp(arc.div_ceil(4), arc);
    let radius = g.edge * g.scale(last.v / g.length).max_element();
    while segments < arc {
        let step = FRAC_PI_2 * arc.div_ceil(segments) as f32 / arc as f32;
        if radius * (1. - (step * 0.5).cos()) <= q.chord {
            break;
        }
        segments += 1;
    }
    // Reflect the same subdivision schedule on all four quadrants. In
    // particular, never combine the two sides across a cutting-edge apex.
    let mut selected = vec![false; arc + 1];
    for i in 0..=segments {
        selected[(i * arc + segments / 2) / segments] = true;
    }
    let keep = (0..perimeter.len())
        .filter(|&j| {
            let index = j % (2 * quarter);
            let local = index.min(2 * quarter - index);
            local > arc || selected[local]
        })
        .collect::<Vec<_>>();
    b.tube(&rows, &tags, false)?;
    b.cap(&[&rows[0].p], -Vec3::Z, 0)?;
    if keep.len() == last.p.len() {
        b.band(last, &tip, &tags)?;
    } else {
        let z = last.v + distance * 0.5;
        let scale = g.scale(z / g.length);
        let near = Ring::new(
            keep.iter()
                .map(|&i| (perimeter[i] * scale).extend(z))
                .collect(),
            z,
        );
        let mut near_tags = Vec::new();
        for (i, &a) in keep.iter().enumerate() {
            let bnd = keep.get(i + 1).copied().unwrap_or(last.p.len());
            let p = near.p[i];
            let q = near.p[(i + 1) % near.p.len()];
            let left = Vec2::new(near.u[i], -z);
            let right = Vec2::new(near.u[i + 1], -z);
            near_tags.push(tags[a]);
            let mid = (a + bnd - 1) / 2;
            for j in a..bnd {
                let x = last.p[j];
                let y = last.p[(j + 1) % last.p.len()];
                let u = Vec2::new(last.u[j], -last.v);
                let v = Vec2::new(last.u[j + 1], -last.v);
                match j.cmp(&mid) {
                    std::cmp::Ordering::Less => b.tri([x, y, p], [u, v, left], tags[a])?,
                    std::cmp::Ordering::Equal => {
                        b.quad([x, y, q, p], [u, v, right, left], tags[a])?
                    }
                    std::cmp::Ordering::Greater => b.tri([x, y, q], [u, v, right], tags[a])?,
                }
            }
        }
        b.band(&near, &tip, &near_tags)?;
    }
    let mut out = b.finish(spec.crease(16.)?)?;
    out.describe(0, "primary", g.half.x - g.ridge, None);
    out.describe(1, "edge", g.edge, o.get("polish"));
    out.describe(
        2,
        "ridge",
        g.ridge - g.fuller * 0.5 - g.depth * 0.7,
        o.get("land"),
    );
    out.describe(3, "fuller", g.fuller, o.get("floor"));
    out.report = format!(
        "style={} stations={} columns={} edge_m={} fuller_m={} floor_thickness_m={:.8} tip=closed",
        o.value("style", "flat"),
        rows.len() + 1 + usize::from(keep.len() != last.p.len()),
        perimeter.len(),
        g.edge,
        g.fuller,
        (g.half.y - g.depth) * 2.
    );
    Ok(out)
}

pub(super) fn feathers(spec: &Spec, q: Quality) -> Res<Built> {
    spec.check(&[
        "length",
        "width",
        "height",
        "count",
        "spread",
        "overlap",
        "layer",
        "asym",
        "bend",
        "arc",
        "marks",
        "markwidth",
        "crest",
        "trough",
        "chase",
        "steps",
        "hand",
    ])?;
    if !spec.args.is_empty() {
        return Err("quillwing id [key=value ...]".into());
    }
    let o = &spec.opts;
    let [length, w, h] = dimensions(o, [0.21, 0.043, 0.007])?;
    let count = o.count("count", 1, 1, 16)?;
    let spread = o.number("spread", 24., -140., 140.)?.to_radians();
    let overlap = o.number("overlap", 0.34, 0., 0.9)?;
    // Preserve the projected overlap without sending a rear crest through
    // its neighbour. A deeper bend can be given additional layer clearance.
    let layer = o.number("layer", h * (1. + overlap * 0.37), 1e-7, 1e5)?;
    let asym = o.number("asym", 0.11, -0.25, 0.25)?;
    let bend = o.number("bend", w * 0.22, -length, length)?;
    let arc = o.number("arc", h * 1.3, -length, length)?;
    let marks = o.count("marks", 8, 0, 64)?;
    let mw = o.number("markwidth", length * 0.004, 1e-6, length * 0.1)?;
    let hand = match o.value("hand", "right") {
        "right" => 1.,
        "left" => -1.,
        _ => return Err("hand expects left or right".into()),
    };
    if mw * (marks as f32 + 1.) >= length * 0.55 || w > length * 2. || h >= w * 0.8 {
        return Err("feather proportions or mark spacing invalid".into());
    }
    let steps = o.count("steps", [9, 17, 28][q.level as usize], 4, 256)?;
    let mut b = Builder::new(spec.repeat()?);
    let mut total = 0;
    for k in 0..count {
        let f = if count == 1 {
            0.
        } else {
            k as f32 / (count - 1) as f32
        };
        let theta = spread * f;
        let shift = Vec3::new(w * k as f32 * (1. - overlap) * 0.52, -layer * k as f32, 0.);
        let rot = Quat::from_rotation_y(theta);
        let local_len = length * (1. - 0.19 * f);
        let base = |t: f32| {
            let swell = (PI * t).sin().max(0.);
            let halfwidth = 0.5 * w * (0.24 * (1. - t) + 0.91 * swell.sqrt());
            let thickness = h * (0.45 + 0.6 * swell) * (1. - t.powi(5)).max(0.).sqrt();
            (
                Vec3::new(bend * t * t, arc * t * t, local_len * t),
                halfwidth,
                thickness,
            )
        };
        let mut stops = (0..=steps)
            .map(|i| i as f64 / steps as f64)
            .collect::<Vec<_>>();
        let mut cuts = vec![];
        for i in 0..marks {
            let center = 0.18 + 0.64 * (i + 1) as f64 / (marks + 1) as f64;
            let half = mw as f64 / (2. * local_len as f64);
            cuts.push((center, half));
            stops.retain(|s| (*s - center).abs() > half * 1.15);
            stops.extend([center - half, center, center + half]);
        }
        let samples = adaptive(stops, q, |t| {
            let (p, r, h) = base(t as f32);
            Ok(vec![p + Vec3::new(r, h, 0.), p - Vec3::new(r, h, 0.)])
        })?;
        let mut previous = None;
        // Traversal is CCW viewed from +Z. The crown faces the -Y camera.
        let tags = [0, 0, 0, 0, 0, 0, 2, 2, 1, 1, 1, 2, 2, 0, 0, 0];
        let mut last_chased = false;
        for &t in &samples {
            let u = t as f32;
            let (center, r, thick) = base(u);
            let spine = asym * 2. * (1. - u * 0.35);
            let half = 0.15 - 0.1 * u;
            let notch = cuts
                .iter()
                .map(|&(c, h)| (1. - (t - c).abs() / h).max(0.) as f32)
                .fold(0_f32, f32::max);
            let v = local_len * u;
            let pts = if t == 1. {
                vec![center]
            } else {
                let shape = [
                    (1., 0.),
                    (0.92, 0.12),
                    (0.26, 0.28),
                    (-0.38, 0.24),
                    (-0.93, 0.09),
                    (-1., -0.02),
                    (spine - 0.38, -0.18),
                    (spine - 0.24, -0.06),
                    (spine - half, -0.19),
                    (spine - 0.03, -0.62),
                    (spine + 0.02, -0.69),
                    (spine + half, -0.28),
                    (spine + 0.215, -0.08),
                    (spine + 0.34, -0.2),
                    (0.84, -0.18),
                    (0.97, -0.08),
                ];
                shape
                    .into_iter()
                    .enumerate()
                    .map(|(j, (x, y))| {
                        let groove = if matches!(j, 6 | 7 | 13 | 14) {
                            notch * 0.15
                        } else {
                            0.
                        };
                        let chase_slant = local_len * 0.045 * (x - spine).abs() * (PI * u).sin();
                        center + Vec3::new(r * x, thick * (y + groove), chase_slant)
                    })
                    .collect::<Vec<_>>()
            };
            let mut p = pts.into_iter().map(|v| shift + rot * v).collect::<Vec<_>>();
            let mut ids = tags;
            if notch > 0.0001 || last_chased {
                for j in [5, 6, 12, 13, 14] {
                    ids[j] = 3;
                }
            }
            if hand < 0. {
                for v in &mut p {
                    v.x = -v.x;
                }
                p[1..].reverse();
                ids.reverse();
            }
            let ring = Ring::new(p, v);
            if let Some(last) = &previous {
                b.band(last, &ring, &ids)?;
            } else {
                b.cap(&[&ring.p], -ring_normal(&ring.p)?, 0)?;
            }
            previous = Some(ring);
            last_chased = notch > 0.0001;
        }
        total += samples.len();
    }
    let mut out = b.finish(spec.crease(30.)?)?;
    out.describe(0, "vane", w, None);
    out.describe(1, "crest", w * 0.058, o.get("crest"));
    out.describe(2, "trough", w * 0.085, o.get("trough"));
    if marks > 0 {
        out.describe(3, "chase", mw, o.get("chase"));
    }
    out.report = format!(
        "feathers={count} stations={total} marks={} overlap={overlap} layer_m={layer} hand={}",
        marks * count,
        o.value("hand", "right")
    );
    Ok(out)
}

pub(super) fn gem(spec: &Spec, q: Quality) -> Res<Built> {
    spec.check(&[
        "diameter", "sides", "crown", "table", "girdle", "pavilion", "bezel", "prongs", "claw",
        "gap", "metal", "fallback", "opaque",
    ])?;
    if !spec.args.is_empty() {
        return Err("gemcut id [key=value ...]".into());
    }
    let o = &spec.opts;
    let r = o.number("diameter", 0.032, 1e-5, 1e5)? * 0.5;
    let n = o.count("sides", 12, 5, 128)?;
    let facets = o.count("prongs", 4, 0, n.min(24))?;
    let table = o.number("table", 0.54, 0.12, 0.9)?;
    let crown = o.number("crown", 35., 8., 78.)?.to_radians();
    let pavilion = o.number("pavilion", 41., 8., 78.)?.to_radians();
    let g = o.number("girdle", r * 0.065, r * 0.001, r * 0.5)?;
    let bezel = o.number("bezel", r * 0.11, r * 0.004, r * 0.45)?;
    let claw = o.number("claw", r * 0.068, r * 0.005, r * 0.3)?;
    let gap = o.number("gap", r * 0.012, 0., r * 0.25)?;
    let apothem = r * (PI / n as f32).cos();
    let pavilion_h = apothem * pavilion.tan();
    let crown_h = (1. - table) * apothem * crown.tan();
    if gap >= pavilion_h * 0.3
        || (facets > 1 && claw * 2.4 > 2. * apothem * (PI * (n / facets) as f32 / n as f32).sin())
    {
        return Err("prongs collide or bezel misses pavilion".into());
    }
    let mut b = Builder::new(spec.repeat()?);
    let circle = |radius: f32, z: f32| -> Vec<Vec3> {
        (0..n)
            .map(|j| (Vec2::from_angle(TAU * (j as f32 + 0.5) / n as f32) * radius).extend(z))
            .collect()
    };
    let top = g * 0.5 + crown_h;
    let bottom = -g * 0.5 - pavilion_h;
    let lower = (r * r + pavilion_h * pavilion_h).sqrt();
    let upper = ((r * (1. - table)).powi(2) + crown_h * crown_h).sqrt();
    let stone = [
        Ring::new(vec![Vec3::Z * bottom], 0.),
        Ring::new(circle(r, -g * 0.5), lower),
        Ring::new(circle(r, g * 0.5), lower + g),
        Ring::new(circle(r * table, top), lower + g + upper),
    ];
    b.tube(&stone, &[0], true)?;
    // The seat follows the same regular polygon and pavilion slope as the
    // stone. Only its upper lip makes contact; the inside flares below it.
    let lip = -g * 0.5 - gap;
    let seat = r * (1. - gap / pavilion_h);
    let z0 = lip - pavilion_h * 0.33;
    let path = [
        (seat + bezel, z0),
        (seat + bezel, lip - (lip - z0) * 0.16),
        (seat + 0.74 * bezel, lip),
        (seat, lip),
        (seat - r * 0.23, z0),
        (seat + bezel, z0),
    ];
    let mut v = 0.;
    let mut rings = vec![];
    for (i, &(rad, z)) in path.iter().enumerate() {
        if i > 0 {
            let (a, h) = path[i - 1];
            v += (rad - a).hypot(z - h);
        }
        rings.push(Ring::new(circle(rad, z), v));
    }
    b.tube(&rings, &[1], false)?;
    let sides = q.arc(claw, TAU, 8, 64)?.next_multiple_of(2);
    let mut contact_error = 0_f32;
    for i in 0..facets {
        // A claw is seated on the midpoint of a facet (the apothem), not
        // on a circumscribed circle. Its inside follows the crown above it.
        let idx = (i * n) / facets;
        let x = Vec2::from_angle(TAU * idx as f32 / n as f32).extend(0.);
        let y = Vec3::Z.cross(x);
        let reach = (crown_h * 0.37).min(claw * 1.15);
        let foot_z = lip - (lip - z0) * 0.5;
        let seat_r = seat * (PI / n as f32).cos();
        let mut rows = vec![];
        let mut contact = vec![
            (foot_z, seat_r + bezel * 0.54 + claw, claw * 0.9),
            (lip, seat_r + claw + bezel * 0.19, claw),
        ];
        if gap > 0. {
            contact.push((-g * 0.5, apothem + claw, claw));
        }
        contact.extend([
            (0., apothem + claw, claw),
            (g * 0.5, apothem + claw, claw),
            (
                g * 0.5 + reach,
                apothem - reach / crown.tan() + claw * 0.81,
                claw * 0.81,
            ),
            (
                g * 0.5 + reach + claw * 0.47,
                apothem - reach / crown.tan() + claw * 0.81,
                claw * 0.51,
            ),
            (
                g * 0.5 + reach + claw * 0.64,
                apothem - reach / crown.tan() + claw * 0.81,
                0.,
            ),
        ]);
        for (z, distance, radius) in contact {
            let center = x * distance + Vec3::Z * z;
            let points = if radius == 0. {
                vec![center]
            } else {
                (0..sides)
                    .map(|i| {
                        let angle = TAU * i as f32 / sides as f32;
                        center + (x * angle.cos() + y * angle.sin()) * radius
                    })
                    .collect::<Vec<_>>()
            };
            if z == 0. || z == g * 0.5 + reach {
                let inner = points[sides / 2].dot(x);
                let target = apothem - (z - g * 0.5).max(0.) / crown.tan();
                contact_error = contact_error.max((inner - target).abs());
            }
            rows.push(Ring::new(points, z - foot_z));
        }
        b.tube(&rows, &[2], true)?;
    }
    let mut out = b.finish(spec.crease(0.)?)?;
    let opaque = o.flag("opaque", false)?;
    let fallback = if opaque {
        Some(
            o.get("fallback")
                .ok_or("opaque=on requires fallback=material")?,
        )
    } else {
        None
    };
    out.describe(0, "stone", r * 2., fallback);
    out.describe(1, "bezel", bezel, o.get("metal"));
    if facets > 0 {
        out.describe(2, "prong", claw * 2., o.get("metal"));
    }
    out.report = format!(
        "facets={n} diameter_m={} crown_m={crown_h:.8} pavilion_m={pavilion_h:.8} girdle_m={g:.8} prongs={facets} contact_error_m={contact_error:.10} crown_clearance_m={:.8} opaque={opaque}",
        r * 2.,
        g * 0.5 - lip
    );
    Ok(out)
}
