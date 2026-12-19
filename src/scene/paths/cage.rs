//! Non-destructive local-space deformation. The input mesh, its corner UVs
//! and its authored hard-normal splits are independent of the evaluated cage.
use super::*;
use glam::Mat3;

fn axis(v: &str) -> Res<usize> {
    match v {
        "x" => Ok(0),
        "y" => Ok(1),
        "z" => Ok(2),
        _ => Err("expected x, y or z axis".into()),
    }
}
fn indices(s: &str, lo: usize, hi: [usize; 3]) -> Res<[usize; 3]> {
    let fields = s.split(',').take(4).collect::<Vec<_>>();
    let [x, y, z] = fields.as_slice() else {
        return Err("expected i,j,k".into());
    };
    Ok([
        integer(x, lo, hi[0])?,
        integer(y, lo, hi[1])?,
        integer(z, lo, hi[2])?,
    ])
}
fn bernstein(n: usize, i: usize, t: f32) -> f32 {
    let mut c = 1.;
    for j in 0..i {
        c *= ((n - j) as f32) / (j + 1) as f32;
    }
    c * t.powi(i as i32) * (1. - t).powi((n - i) as i32)
}
struct Bend {
    frames: Vec<Quat>,
    points: Vec<Vec3>,
}
impl Bend {
    fn new(c: &Curve, up: Option<Vec3>, preferred: Vec3, fallback: Vec3) -> Res<Self> {
        if c.closed {
            return Err("bend needs an open path".into());
        }
        let samples = (0..=512).map(|i| i as f64 / 512.).collect::<Vec<_>>();
        let mut points = Vec::with_capacity(samples.len());
        let mut tangents = Vec::with_capacity(samples.len());
        for &t in &samples {
            let (p, tan) = c.at_and_tangent(t)?;
            points.push(p);
            tangents.push(tan);
        }
        let up = up.or_else(|| {
            Some(if tangents[0].dot(preferred).abs() < 0.99 {
                preferred
            } else {
                fallback
            })
        });
        let axes = frames(&tangents, &samples, up, false)?;
        let frames = tangents
            .iter()
            .zip(&axes)
            .map(|(&t, &x)| Quat::from_mat3(&Mat3::from_cols(x, t.cross(x), t)).normalize())
            .collect();
        Ok(Self { frames, points })
    }
    fn at(&self, t: f32, p: Vec2) -> Vec3 {
        let s = t * (self.frames.len() - 1) as f32;
        let i = (s as usize).min(self.frames.len() - 2);
        let u = s - i as f32;
        self.points[i].lerp(self.points[i + 1], u)
            + self.frames[i].slerp(self.frames[i + 1], u) * p.extend(0.)
    }
}

fn refit(m: &mut Mesh, source: &[[f32; 3]]) -> Res<()> {
    // Transform the original shading frame with each triangle's local
    // differential. Merge contributions only across identical source normals.
    let mut normals = HashMap::new();
    let key = |i: usize| (surface::key(source[i]), surface::key(m.normals[i]));
    let ref_old = Vec3::from(source.first().copied().unwrap_or([0.; 3])).as_dvec3();
    let ref_new = Vec3::from(m.positions.first().copied().unwrap_or([0.; 3])).as_dvec3();
    let mut old_volume = 0_f64;
    let mut new_volume = 0_f64;
    let corner = |p: [Vec3; 3], origin: glam::DVec3, volume: &mut f64| -> Res<Mat3> {
        let [a, b, c] = p;
        let (x, y) = (b - a, c - a);
        let area = x.cross(y);
        let n = area.try_normalize().ok_or("cage collapses a triangle")?;
        let da = a.as_dvec3() - origin;
        let db = b.as_dvec3() - origin;
        let dc = c.as_dvec3() - origin;
        *volume += da.dot(db.cross(dc));
        Ok(Mat3::from_cols(x, y, n * area.length().sqrt()))
    };
    for face in m.indices.as_chunks::<3>().0 {
        let old = face.map(|i| Vec3::from(source[i as usize]));
        let new = face.map(|i| Vec3::from(m.positions[i as usize]));
        let (a, b) = (
            corner(old, ref_old, &mut old_volume)?,
            corner(new, ref_new, &mut new_volume)?,
        );
        let transform = b.inverse().transpose() * a.transpose();
        if !transform.is_finite() {
            return Err("singular deformation".into());
        }
        for j in 0..3 {
            let i = face[j] as usize;
            let dx = new[(j + 1) % 3] - new[j];
            let dy = new[(j + 2) % 3] - new[j];
            let angle = dx.cross(dy).length().atan2(dx.dot(dy));
            let n = (transform * Vec3::from(m.normals[i]))
                .try_normalize()
                .ok_or("invalid deformed normal")?;
            *normals.entry(key(i)).or_insert(Vec3::ZERO) += n * angle;
        }
    }
    if old_volume * new_volume <= 0. {
        return Err("deformation inverts or crushes the solid".into());
    }
    let mapped = (0..m.positions.len())
        .map(|i| {
            let n = normals
                .get(&key(i))
                .copied()
                .unwrap_or_else(|| Vec3::from(m.normals[i]));
            n.try_normalize()
                .map(|n| n.to_array())
                .ok_or_else(|| "opposing normals after deformation".to_string())
        })
        .collect::<Res<Vec<_>>>()?;
    m.normals = mapped;
    for f in m.indices.as_chunks::<3>().0 {
        let [a, b, c] = f.map(|i| Vec3::from(m.positions[i as usize]));
        let sum: Vec3 = f.iter().map(|&i| Vec3::from(m.normals[i as usize])).sum();
        if (b - a).cross(c - a).dot(sum) <= 0. {
            return Err("cage folds a local shading frame".into());
        }
    }
    Ok(())
}

pub(super) fn apply(
    s: &Scene,
    k: &str,
    spec: &Spec,
    refs: &mut Inputs,
    mut b: Built,
) -> Res<Built> {
    let [mode, targets @ ..] = spec.args.as_slice() else {
        return Err("cagewarp id mode [target] [options]".into());
    };
    let o = &spec.opts;
    let mut keys = vec![
        "axis", "falloff", "freeze", "anchors", "symmetry", "strength", "bounds",
    ];
    match (mode.as_str(), targets) {
        ("lattice", []) => keys.extend(["grid", "controls"]),
        ("bend", [_]) => keys.push("up"),
        ("shrink", [_]) => keys.extend(["direction", "offset", "reach", "miss"]),
        ("twist", []) => keys.push("angle"),
        ("taper" | "squash" | "stretch", []) => keys.push("factor"),
        _ => {
            return Err(
                "expected lattice, bend path, shrink host, twist, taper, squash or stretch".into(),
            );
        }
    }
    o.check(&keys)?;
    let z = axis(o.value("axis", "z"))?;
    let (x, y) = ((z + 1) % 3, (z + 2) % 3);
    let symmetry = o.get("symmetry").map(|v| axis(v)).transpose()?;
    let strength = o.number("strength", 1., 0., 1.)?;
    let law = Law::read(o, "falloff", 1., 0., 1.)?;
    let anchors = o.spheres("anchors", 32, 1e-8, 1e5)?;
    let mut frozen = vec![];
    if let Some(v) = o.get("freeze") {
        for token in v.split(',') {
            if frozen.len() >= 8 {
                return Err("too many freeze constraints".into());
            }
            let lock = match token {
                "base" => (z, 0.),
                "tip" => (z, 1.),
                "xmin" => (0, 0.),
                "xmax" => (0, 1.),
                "ymin" => (1, 0.),
                "ymax" => (1, 1.),
                "zmin" => (2, 0.),
                "zmax" => (2, 1.),
                "rim" => {
                    frozen.extend([(x, 0.), (x, 1.), (y, 0.)]);
                    (y, 1.)
                }
                _ => return Err("freeze=base,tip,rim,xmin,xmax,ymin,ymax,zmin,zmax".into()),
            };
            frozen.push(lock);
        }
    }
    let m = &mut b.mesh;
    let (lo, hi) = if let Some(v) = o.get("bounds") {
        let (a, c) = v.split_once('|').ok_or("bounds=minXYZ|maxXYZ")?;
        (point(a)?, point(c)?)
    } else {
        m.bounds(None)
            .unwrap_or((Vec3::INFINITY, Vec3::NEG_INFINITY))
    };
    let span = hi - lo;
    if span.min_element() < 1e-8 {
        return Err("cage bounds must have positive extents".into());
    }
    let center = (lo + hi) * 0.5;
    let mut controls = vec![];
    let grid = indices(o.value("grid", "3,3,3"), 2, [8; 3])?;
    if mode == "lattice" {
        let mut used = BTreeSet::new();
        for token in o
            .get("controls")
            .ok_or("lattice needs controls=i,j,k:dx,dy,dz|...")?
            .split('|')
        {
            let (at, delta) = token.split_once(':').ok_or("controls=i,j,k:dx,dy,dz|...")?;
            let ijk = indices(at, 0, grid.map(|n| n - 1))?;
            if !used.insert(ijk) {
                return Err("duplicate lattice control".into());
            }
            controls.push((ijk, point(delta)?));
        }
        if controls.len() * m.positions.len() > 12_000_000 {
            return Err("lattice work budget exceeded".into());
        }
    }
    let bend = if mode == "bend" {
        Some(Bend::new(
            refs.curve(s, &targets[0])?,
            o.opt_vec("up")?,
            Vec3::AXES[x],
            Vec3::AXES[y],
        )?)
    } else {
        None
    };
    let shrink = if mode == "shrink" {
        let target = refs.host(s, &targets[0], false)?;
        if target.tris() > 250_000 || m.positions.len() > 125_000 {
            return Err("shrinkwrap sample or target limit".into());
        }
        let local = object_matrix(s.get(k)?);
        refs.local_frame = Some(local);
        let items = [Draw {
            mesh: target.mesh.clone(),
            matrix: local.inverse() * object_matrix(target),
            mat: Material::default(),
        }];
        let tree = crate::rays::Tree::new(&items)?;
        Some((tree, items))
    } else {
        None
    };
    let direction = o
        .vector("direction", -Vec3::AXES[z])?
        .try_normalize()
        .ok_or("zero shrink direction")?;
    let reach = o.number("reach", 1e6, 1e-6, 1e6)?;
    let offset = o.number("offset", 0., -1e5, 1e5)?;
    let hold = match o.value("miss", "error") {
        "error" => false,
        "hold" => true,
        _ => return Err("miss=hold or error".into()),
    };
    let factor = o.number(
        "factor",
        if mode == "squash" { 0.7 } else { 1.25 },
        0.01,
        100.,
    )?;
    if (mode == "stretch" && factor < 1.) || (mode == "squash" && factor > 1.) {
        return Err("squash needs factor <=1, stretch >=1".into());
    }
    let angle = o.number("angle", 45., -3600., 3600.)?.to_radians();
    let mut changed = 0;
    let mut skipped = 0;
    let mut by_pos = HashMap::new();
    let source = m.positions.clone();
    for (i, p) in m.positions.iter_mut().enumerate() {
        if i % 512 == 0 {
            crate::operation::checkpoint()?;
        }
        let key = surface::key(*p);
        if let Some(q) = by_pos.get(&key) {
            *p = *q;
            continue;
        }
        let mut v = Vec3::from(*p);
        let uvw = (v - lo) / span;
        let t = uvw[z].clamp(0., 1.);
        let weight = strength * law.at(t as f64);
        if uvw.min_element() < 0.
            || uvw.max_element() > 1.
            || weight <= 0.
            || frozen.iter().any(|&(a, b)| (uvw[a] - b).abs() < 1e-6)
            || anchors.iter().any(|&(c, r)| c.distance(v) <= r)
        {
            skipped += 1;
            by_pos.insert(key, *p);
            continue;
        }
        let reflect = symmetry.is_some_and(|a| v[a] < center[a]);
        if let Some(a) = symmetry
            && reflect
        {
            v[a] = 2. * center[a] - v[a];
        }
        let uvw = ((v - lo) / span).clamp(Vec3::ZERO, Vec3::ONE);
        let local = v - center;
        let mut result = v;
        match mode.as_str() {
            "lattice" => {
                for &(ijk, delta) in &controls {
                    let influence = (0..3)
                        .map(|a| bernstein(grid[a] - 1, ijk[a], uvw[a]))
                        .product::<f32>();
                    result += delta * influence;
                }
            }
            "bend" => {
                result = bend
                    .as_ref()
                    .unwrap()
                    .at(uvw[z], Vec2::new(local[x], local[y]))
            }
            "shrink" => {
                let (tree, items) = shrink.as_ref().unwrap();
                let hit = tree.cast(items, v, direction, reach);
                if let Some(hit) = hit {
                    result = v + direction * hit.distance + hit.normal * offset;
                } else if !hold {
                    return Err(format!("shrink ray missed at {:?}", v.to_array()));
                }
            }
            "twist" => {
                result = center + Quat::from_axis_angle(Vec3::AXES[z], angle * uvw[z]) * local
            }
            "taper" => {
                let f = 1. + (factor - 1.) * uvw[z];
                result[x] = center[x] + local[x] * f;
                result[y] = center[y] + local[y] * f;
            }
            "squash" | "stretch" => {
                result[z] = lo[z] + (v[z] - lo[z]) * factor;
                result[x] = center[x] + local[x] / factor.sqrt();
                result[y] = center[y] + local[y] / factor.sqrt();
            }
            _ => unreachable!(),
        }
        if let Some(a) = symmetry {
            if reflect {
                result[a] = 2. * center[a] - result[a];
            }
            if local[a].abs() < span[a] * 1e-7 {
                result[a] = center[a];
            }
        }
        let src = Vec3::from(*p);
        let dest = src.lerp(result, weight);
        if !dest.is_finite() || dest.abs().max_element() > 1e6 {
            return Err("cage vertex out of range".into());
        }
        if dest != src {
            changed += 1;
        }
        *p = dest.into();
        by_pos.insert(key, *p);
    }
    refit(m, &source)?;
    b.report.push_str(&format!(
        " cage={mode} displaced={changed} frozen={skipped} uv=preserved"
    ));
    Ok(b)
}
