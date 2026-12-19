//! Closed, indexed, right-handed Z-up triangle meshes with split UV and normal seams.
mod bevel;
pub(crate) use bevel::bevel;
mod forms;
mod lettering;
use crate::Mesh;
use glam::{Vec2, Vec3, vec2, vec3};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

pub const HELP: &str = "text id width height depth WORDS_WITH_SPACES (Inter, XY, extrusion Z)
mesh id x,y,z,u,v ... / i,j,k ... (closed, zero based)
leaf id length width fold arc [steps=16]
sweep id radiusX radiusY twistDegrees sides x,y,z x,y,z ...
box id x y z [bevel=0 [segments=3]]
cylinder id radius depth [sides=32]
cone id bottom_radius top_radius depth [sides=32]
sphere id radius [sides=32 [rings=16]]
torus id major_radius minor_radius [sides=48 [tube_sides=12]]
extrude id depth x,y x,y x,y ...
lathe id sides radius,z radius,z ... (ascending z)
tube id radius sides x,y,z x,y,z ...
taper id z,w,d[,x,y] z,w,d[,x,y] ... (ascending z)
loft id z:x,y:x,y:x,y z:x,y:x,y:x,y ... (ascending z, matched simple rings)";

fn number(arg: &str) -> Result<f32, String> {
    arg.parse::<f32>()
        .ok()
        .filter(|v| v.abs() <= 1e6)
        .ok_or_else(|| format!("expected a number in [-1e6,1e6], got {arg:.40}"))
}
fn positive(arg: &str) -> Result<f32, String> {
    let v = number(arg)?;
    if v > 0. {
        Ok(v)
    } else {
        Err(format!("expected a positive length, got {v}"))
    }
}
fn tuple<const N: usize>(s: &str) -> Result<[f32; N], String> {
    let mut v = [0.; N];
    let mut parts = s.split(',');
    for x in &mut v {
        *x = number(
            parts
                .next()
                .ok_or_else(|| format!("expected {N} comma-separated numbers"))?,
        )?;
    }
    if parts.next().is_some() {
        return Err(format!("expected {N} comma-separated numbers"));
    }
    Ok(v)
}

pub fn build(op: &str, a: &[&str]) -> Result<Mesh, String> {
    let count = |index: usize, default: usize, min: usize, max: usize| match a.get(index) {
        None => Ok(default),
        Some(v) => v
            .parse::<usize>()
            .ok()
            .filter(|n| (min..=max).contains(n))
            .ok_or_else(|| format!("expected an integer in {min}..={max}, got {v:.40}")),
    };
    let sides = |i| count(i, 32, 3, 512);
    let mesh = match (op, a.len()) {
        ("text", 4) => lettering::build(a[3], positive(a[0])?, positive(a[1])?, positive(a[2])?)?,
        ("mesh", _) => return forms::indexed(a),
        ("leaf", 4..=5) => forms::leaf(
            positive(a[0])?,
            positive(a[1])?,
            positive(a[2])?,
            number(a[3])?,
            count(4, 16, 2, 127)?,
        )?,
        ("sweep", 6..=516) => {
            let n = sides(3)?;
            budget(a.len() - 4, n)?;
            let p = a[4..]
                .iter()
                .map(|v| tuple(v).map(Vec3::from_array))
                .collect::<Result<Vec<_>, _>>()?;
            tube(
                &p,
                vec2(positive(a[0])?, positive(a[1])?),
                number(a[2])?.to_radians(),
                n,
            )?
        }
        ("box", 3..=5) => {
            let half = vec3(positive(a[0])?, positive(a[1])?, positive(a[2])?) * 0.5;
            let bevel = a.get(3).map(|v| number(v)).transpose()?.unwrap_or(0.);
            if bevel < 0. || bevel >= half.min_element() {
                return Err("box bevel must be >= 0 and < half the shortest edge".into());
            }
            rounded_box(half, bevel, count(4, 3, 1, 32)?)
        }
        ("cylinder", 2..=3) => {
            let r = positive(a[0])?;
            let z = positive(a[1])? * 0.5;
            lathe(&[vec2(r, -z), vec2(r, z)], sides(2)?)
        }
        ("cone", 3..=4) => {
            let r = number(a[0])?;
            let t = number(a[1])?;
            if r < 0. || t < 0. || r + t == 0. {
                return Err("cone radii must be nonnegative and cannot both be zero".into());
            }
            let z = positive(a[2])? * 0.5;
            lathe(&[vec2(r, -z), vec2(t, z)], sides(3)?)
        }
        ("sphere", 1..=3) => sphere(positive(a[0])?, sides(1)?, count(2, 16, 2, 256)?),
        ("torus", 2..=4) => {
            let major = positive(a[0])?;
            let minor = positive(a[1])?;
            if minor >= major {
                return Err("torus requires major radius > minor radius".into());
            }
            torus(major, minor, count(2, 48, 3, 512)?, count(3, 12, 3, 256)?)
        }
        ("extrude", 4..=513) => {
            let points = a[1..]
                .iter()
                .map(|s| tuple(s).map(Vec2::from_array))
                .collect::<Result<Vec<_>, _>>()?;
            extrude(points, positive(a[0])? * 0.5)?
        }
        ("lathe", 3..=513) => {
            let points = a[1..]
                .iter()
                .map(|s| tuple(s).map(Vec2::from_array))
                .collect::<Result<Vec<_>, _>>()?;
            if points.windows(2).any(|p| p[1].y <= p[0].y)
                || points
                    .iter()
                    .enumerate()
                    .any(|(i, p)| p.x < 0. || (p.x == 0. && i != 0 && i + 1 != points.len()))
                || points.iter().all(|p| p.x == 0.)
            {
                return Err("lathe needs strictly ascending z and positive radii (only endpoints may be tips, at least one radius must be positive)".into());
            }
            let n = sides(0)?;
            budget(points.len(), n)?;
            lathe(&points, n)
        }
        ("loft" | "taper", 2..=128) => loft(a, op == "taper")?,
        ("tube", 4..=514) => {
            let n = sides(1)?;
            budget(a.len() - 2, n)?;
            let p = a[2..]
                .iter()
                .map(|s| tuple(s).map(Vec3::from_array))
                .collect::<Result<Vec<_>, _>>()?;
            tube(&p, Vec2::splat(positive(a[0])?), 0., n)?
        }
        _ => {
            return Err(HELP
                .lines()
                .find(|s| s.split_whitespace().next() == Some(op))
                .map_or_else(
                    || format!("unknown operation {op:.40}"),
                    |s| format!("usage: {s}"),
                ));
        }
    };
    // Catch ill-conditioned inputs, including dimensions that round together in f32.
    for t in mesh.indices.as_chunks::<3>().0 {
        let p = |i: u32| Vec3::from(mesh.positions[i as usize]);
        let cross = (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0]));
        let normals = t
            .iter()
            .map(|&i| Vec3::from(mesh.normals[i as usize]))
            .sum::<Vec3>();
        let dot = cross.dot(normals);
        if !dot.is_finite() || dot <= 0. || cross.length_squared() == 0. {
            return Err(
                "degenerate or folded triangle, check scale, profile and bend radius".into(),
            );
        }
        // The top-left texture origin gives outward faces clockwise UV
        // winding. Reject collapsed charts before the scene accepts the mesh.
        let [u, v, w] = t.map(|i| Vec2::from(mesh.uvs[i as usize]));
        let determinant = (v - u).perp_dot(w - u);
        if !determinant.is_finite() || determinant >= 0. {
            return Err("degenerate or flipped UVs, check profile scale and tessellation".into());
        }
    }
    Ok(mesh)
}
fn budget(len: usize, n: usize) -> Result<(), String> {
    if len * n > 65536 {
        Err("point count times sides must be <= 65536".into())
    } else {
        Ok(())
    }
}
// Size the buffers once. At high tessellation the next power of two can
// reserve almost twice the memory required by a UV seam.
fn buffers(vertices: usize, triangles: usize) -> Mesh {
    Mesh {
        positions: Vec::with_capacity(vertices),
        normals: Vec::with_capacity(vertices),
        uvs: Vec::with_capacity(vertices),
        indices: Vec::with_capacity(triangles * 3),
    }
}

fn vertex(m: &mut Mesh, p: Vec3, n: Vec3, uv: Vec2) -> u32 {
    let i = m.positions.len() as u32;
    m.positions.push(p.into());
    m.normals.push(n.into());
    // GLB, PNG and the viewport use a top-left texture origin.
    m.uvs.push([uv.x, 1. - uv.y]);
    i
}
fn quad(m: &mut Mesh, a: u32, b: u32, c: u32, d: u32) {
    m.indices.extend([a, b, c, a, c, d]);
}
fn circle(i: usize, n: usize) -> Vec2 {
    // Reuse the exact seam direction to avoid cracks when welding exported positions.
    let k = i % n;
    match k * 4 {
        0 => Vec2::X,
        v if v == n => Vec2::Y,
        v if v == n * 2 => -Vec2::X,
        v if v == n * 3 => -Vec2::Y,
        _ => Vec2::from_angle(TAU * (k as f32 / n as f32)),
    }
}
fn directions(n: usize) -> Vec<Vec2> {
    (0..=n).map(|i| circle(i, n)).collect()
}

fn cap(m: &mut Mesh, start: u32, n: usize, normal: Vec3, top: bool) {
    let base = m.positions.len() as u32;
    for i in 0..n {
        let p = m.positions[start as usize + i].into();
        let mut dir = circle(i, n);
        if !top {
            dir.x = -dir.x;
        }
        let uv = dir * 0.125 + vec2(if top { 0.75 } else { 0.25 }, 0.875);
        vertex(m, p, normal, uv);
    }
    for i in 1..n as u32 - 1 {
        let b = base + i;
        m.indices.extend(if top {
            [base, b, b + 1]
        } else {
            [base, b + 1, b]
        });
    }
}
// A ring stores one extra vertex at its UV seam. A pole has one sample per incident face.
fn connect(m: &mut Mesh, a: u32, b: u32, n: usize, lo_tip: bool, hi_tip: bool) {
    for i in 0..n as u32 {
        let (l, h) = (a + i, b + i);
        if !lo_tip {
            m.indices.extend([l, l + 1, h]);
        }
        if !hi_tip {
            m.indices.extend([l + u32::from(!lo_tip), h + 1, h]);
        }
    }
}
fn lathe(profile: &[Vec2], n: usize) -> Mesh {
    let rings = profile.len();
    let mut m = buffers(2 * (rings - 1) * (n + 1) + 2 * n, 2 * rings * n - 4);
    let dirs = directions(n);
    let total = profile.windows(2).map(|e| e[0].distance(e[1])).sum::<f32>();
    let mut dist = 0.;
    for (i, e) in profile.windows(2).enumerate() {
        let delta = e[1] - e[0];
        let norm = vec2(delta.y, -delta.x).normalize();
        let mut starts = [0; 2];
        for (j, &pt) in e.iter().enumerate() {
            starts[j] = m.positions.len() as u32;
            let tip = pt.x == 0.;
            for (k, &radial) in dirs.iter().take(n + 1 - usize::from(tip)).enumerate() {
                let u = (k as f32 + if tip { 0.5 } else { 0. }) / n as f32;
                let r = if tip {
                    Vec2::from_angle(TAU * u)
                } else {
                    radial
                };
                vertex(
                    &mut m,
                    (r * pt.x).extend(pt.y),
                    (r * norm.x).extend(norm.y),
                    vec2(u, 0.75 * dist / total),
                );
            }
            if j == 0 {
                dist += delta.length();
            }
        }
        connect(&mut m, starts[0], starts[1], n, e[0].x == 0., e[1].x == 0.);
        if i == 0 && e[0].x != 0. {
            cap(&mut m, starts[0], n, -Vec3::Z, false);
        }
        if i + 2 == profile.len() && e[1].x != 0. {
            cap(&mut m, starts[1], n, Vec3::Z, true);
        }
    }
    m
}
fn sphere(radius: f32, n: usize, rings: usize) -> Mesh {
    let mut m = buffers((rings + 1) * (n + 1) - 2, 2 * (rings - 1) * n);
    let dirs = directions(n);
    let mut prev = 0;
    for i in 0..=rings {
        let start = m.positions.len() as u32;
        let tip = i == 0 || i == rings;
        let v = i as f32 / rings as f32;
        let (z, r) = (PI * v - FRAC_PI_2).sin_cos();
        for (j, &radial) in dirs.iter().take(n + 1 - usize::from(tip)).enumerate() {
            let normal = if i == 0 {
                -Vec3::Z
            } else if i == rings {
                Vec3::Z
            } else {
                (radial * r).extend(z)
            };
            let u = (j as f32 + if tip { 0.5 } else { 0. }) / n as f32;
            vertex(&mut m, radius * normal, normal, vec2(u, v));
        }
        if i > 0 {
            connect(&mut m, prev, start, n, i == 1, i == rings);
        }
        prev = start;
    }
    m
}
fn torus(major: f32, minor: f32, n: usize, rings: usize) -> Mesh {
    let mut m = buffers((rings + 1) * (n + 1), 2 * rings * n);
    let dirs = directions(n);
    let mut prev = 0;
    for i in 0..=rings {
        let start = m.positions.len() as u32;
        let sec = circle(i, rings);
        for (j, &dir) in dirs.iter().enumerate() {
            let normal = (dir * sec.x).extend(sec.y);
            vertex(
                &mut m,
                (dir * major).extend(0.) + minor * normal,
                normal,
                vec2(j as f32 / n as f32, i as f32 / rings as f32),
            );
        }
        if i > 0 {
            connect(&mut m, prev, start, n, false, false);
        }
        prev = start;
    }
    m
}
fn tube(path: &[Vec3], radius: Vec2, twist: f32, n: usize) -> Result<Mesh, String> {
    let mut m = buffers(path.len() * (n + 1) + 2 * n, 2 * path.len() * n - 4);
    let section = directions(n);
    let total = path.windows(2).map(|e| e[0].distance(e[1])).sum::<f32>();
    let mut dist = 0.;
    let dirs = path
        .windows(2)
        .map(|w| {
            (w[1] - w[0])
                .try_normalize()
                .ok_or("tube contains repeated points")
        })
        .collect::<Result<Vec<_>, _>>()?;
    if path.first() == path.last() {
        return Err("tube path must be open".into());
    }
    let mut prev = 0;
    let mut tangent = dirs[0];
    let mut x = tangent.any_orthonormal_vector();
    for (i, &center) in path.iter().enumerate() {
        if i > 0 {
            dist += path[i - 1].distance(center);
            let next = if i == dirs.len() {
                dirs[i - 1]
            } else {
                (dirs[i - 1] + dirs[i])
                    .try_normalize()
                    .ok_or("tube reverses direction")?
            };
            if tangent.dot(next) < -0.9999 {
                return Err("tube bend is too sharp".into());
            }
            x = glam::Quat::from_rotation_arc(tangent, next) * x;
            x = (x - next * x.dot(next)).normalize();
            tangent = next;
        }
        let y = tangent.cross(x);
        // Preserve the original tube basis, including signed zero in exported normals.
        let (axis, side) = if twist == 0. {
            (x, y)
        } else {
            let (s, c) = (twist * dist / total).sin_cos();
            (x * c + y * s, y * c - x * s)
        };
        let start = m.positions.len() as u32;
        for (j, &r) in section.iter().enumerate() {
            let normal = if radius.x == radius.y {
                axis * r.x + side * r.y
            } else {
                (axis * (r.x / radius.x) + side * (r.y / radius.y)).normalize()
            };
            let offset = if radius.x == radius.y {
                normal * radius.x
            } else {
                axis * (r.x * radius.x) + side * (r.y * radius.y)
            };
            vertex(
                &mut m,
                center + offset,
                normal,
                vec2(j as f32 / n as f32, 0.75 * dist / total),
            );
        }
        if i > 0 {
            connect(&mut m, prev, start, n, false, false);
        }
        prev = start;
    }
    cap(&mut m, 0, n, -dirs[0], false);
    cap(&mut m, prev, n, tangent, true);
    Ok(m)
}

// The rounded cuboid is six faces, twelve quarter cylinders and eight spherical
// octants. A common sine table keeps the two evaluations of every seam identical.
fn rounded_box(half: Vec3, b: f32, segments: usize) -> Mesh {
    let mut m = if b == 0. {
        buffers(24, 12)
    } else {
        buffers(
            24 + 24 * (segments + 1) + 4 * (segments + 1) * (segments + 2),
            12 + 24 * segments + 8 * segments * segments,
        )
    };
    let axes = [Vec3::X, Vec3::Y, Vec3::Z];
    let signs = [-1., 1.];
    let core = half - Vec3::splat(b);
    let s = if b == 0. {
        Vec::new()
    } else {
        (0..=segments)
            .map(|i| (FRAC_PI_2 * i as f32 / segments as f32).sin())
            .collect::<Vec<_>>()
    };
    // Project each patch into the corresponding face's cell in a 3 by 2 UV atlas.
    // Reserve UV space even for a tiny bevel. A pure planar projection
    // would compress a sphere's rim into nearly zero-area UV triangles.
    let band = if b == 0. {
        Vec3::ZERO
    } else {
        (Vec3::splat(b) / half).clamp(Vec3::splat(0.0001), Vec3::splat(0.9999))
    };
    let sample = |m: &mut Mesh, center: Vec3, dir: Vec3, flat: Vec3, axis: usize| {
        let dir = dir.normalize();
        let pos = center + b * dir;
        // Project the corner octant onto a triangle instead of a disk.
        let f = center.signum() * (1. - band) + dir / dir.abs().element_sum() * band;
        // A bevel boundary can have zero in the projected axis, so derive
        // the chart sign from the patch, not from the endpoint normal.
        let sign = flat[axis].signum();
        let (u, v) = match axis {
            0 => (f.y, f.z),
            1 => (-f.x, f.z),
            _ => (f.x, f.y),
        };
        let uv = vec2(
            (u * sign * 0.5 + 0.5 + axis as f32) / 3.,
            (v * 0.5 + 0.5 + if sign > 0. { 1. } else { 0. }) / 2.,
        );
        vertex(
            m,
            pos,
            if segments == 1 { flat.normalize() } else { dir },
            uv,
        )
    };
    for k in 0..3 {
        let (i, j) = ((k + 1) % 3, (k + 2) % 3);
        for sk in signs {
            let norm = axes[k] * sk;
            let center = core[k] * norm;
            let u = axes[i] * core[i] * sk;
            let v = axes[j] * core[j];
            let a = m.positions.len() as u32;
            for p in [
                center - u - v,
                center + u - v,
                center + u + v,
                center - u + v,
            ] {
                sample(&mut m, p, norm, norm, k);
            }
            quad(&mut m, a, a + 1, a + 2, a + 3);
        }
        if b == 0. {
            continue;
        }
        for si in signs {
            for sj in signs {
                let u = axes[i] * si;
                let v = axes[j] * sj;
                let center = u * core[i] + v * core[j];
                let dz = axes[k] * core[k] * si * sj;
                for t in 0..=segments {
                    let normal = u * s[segments - t] + v * s[t];
                    let a = sample(&mut m, center - dz, normal, u + v, i);
                    sample(&mut m, center + dz, normal, u + v, i);
                    if t > 0 {
                        quad(&mut m, a - 2, a, a + 1, a - 1);
                    }
                }
            }
        }
    }
    if b == 0. {
        return m;
    }
    for x in signs {
        for y in signs {
            for z in signs {
                let d = vec3(x, y, z);
                let triangle = |m: &mut Mesh, a: u32, b: u32, c: u32| {
                    m.indices
                        .extend(if x * y * z > 0. { [a, b, c] } else { [a, c, b] });
                };
                for i in 0..=segments {
                    let row = segments - i;
                    for j in 0..=row {
                        let norm = d * vec3(s[i], s[j], s[row - j]);
                        let a = sample(&mut m, d * core, norm, d, 2);
                        if j < row {
                            let next = a + row as u32 + 1;
                            triangle(&mut m, a, next, a + 1);
                            if j + 1 < row {
                                triangle(&mut m, next, next + 1, a + 1);
                            }
                        }
                    }
                }
            }
        }
    }
    m
}
fn orient(a: Vec2, b: Vec2, c: Vec2) -> f64 {
    let a = a.as_dvec2();
    (b.as_dvec2() - a).perp_dot(c.as_dvec2() - a)
}
fn intersects(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> bool {
    a.min(b).cmple(c.max(d)).all()
        && c.min(d).cmple(a.max(b)).all()
        && orient(a, b, c) * orient(a, b, d) <= 0.
        && orient(c, d, a) * orient(c, d, b) <= 0.
}
fn extrude(mut p: Vec<Vec2>, half: f32) -> Result<Mesh, String> {
    let n = p.len();
    let mut area = 0.;
    let mut lo = p[0];
    let mut hi = p[0];
    let mut perimeter = 0.;
    for i in 0..n {
        let (a, b) = (p[i], p[(i + 1) % n]);
        if orient(a, b, p[(i + 2) % n]) == 0. {
            return Err("remove repeated or collinear extrude points".into());
        }
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            if intersects(a, b, p[j], p[(j + 1) % n]) {
                return Err(format!(
                    "extrude segments {} and {} intersect",
                    i + 1,
                    j + 1
                ));
            }
        }
        lo = lo.min(a);
        hi = hi.max(a);
        perimeter += a.distance(b);
        area += orient(Vec2::ZERO, a, b);
    }
    if area < 0. {
        p[1..].reverse();
    }
    if area == 0. {
        return Err("extrude polygon has zero area".into());
    }
    let triangles = triangulate(&p)?;
    let mut m = buffers(6 * n, 4 * n - 4);
    for z in [-1., 1.] {
        let base = m.positions.len() as u32;
        for &pt in &p {
            let uv = (pt - lo) / (hi - lo);
            let uv = vec2((1. + uv.x * z) * 0.5, 0.75 + 0.25 * uv.y);
            vertex(&mut m, pt.extend(half * z), Vec3::Z * z, uv);
        }
        for t in triangles.as_chunks::<3>().0 {
            let mut ids = [t[0], t[1], t[2]];
            if orient(p[ids[0]], p[ids[1]], p[ids[2]]) * (z as f64) < 0. {
                ids.swap(1, 2);
            }
            m.indices.extend(ids.map(|i| base + i as u32));
        }
    }
    let mut dist = 0.;
    for i in 0..n {
        let (a, b) = (p[i], p[(i + 1) % n]);
        let d = b - a;
        let normal = vec3(d.y, -d.x, 0.).normalize();
        let base = m.positions.len() as u32;
        let u = dist / perimeter;
        dist += d.length();
        let v = dist / perimeter;
        vertex(&mut m, a.extend(-half), normal, vec2(u, 0.));
        vertex(&mut m, b.extend(-half), normal, vec2(v, 0.));
        vertex(&mut m, b.extend(half), normal, vec2(v, 0.75));
        vertex(&mut m, a.extend(half), normal, vec2(u, 0.75));
        quad(&mut m, base, base + 1, base + 2, base + 3);
    }
    Ok(m)
}

fn triangulate(p: &[Vec2]) -> Result<Vec<usize>, String> {
    let n = p.len();
    let xy = p
        .iter()
        .flat_map(|v| v.as_dvec2().to_array())
        .collect::<Vec<_>>();
    let triangles = earcutr::earcut(&xy, &[], 2).map_err(|_| "cannot triangulate polygon")?;
    if triangles.len() != 3 * (n - 2) {
        return Err("incomplete polygon triangulation".into());
    }
    Ok(triangles)
}

// A horizontal slice of a side triangle is parallel to its base. Its two
// endpoints and every tested edge move linearly with height. Test the exact
// height of contact, including a path lying in the triangle's plane.
fn crosses_side(path: [Vec2; 2], base: [Vec2; 2], tip: Vec2) -> bool {
    let [a, b] = base.map(|v| v.as_dvec2());
    let [u, v] = path.map(|v| v.as_dvec2());
    let edge = b - a;
    let x = u - a;
    let y = v - tip.as_dvec2();
    let (l, r) = (edge.perp_dot(x), edge.perp_dot(y));
    if l * r > 0. {
        return false;
    }
    let (s, e) = (edge.dot(x), edge.dot(y));
    if l == r {
        return !(s < 0. && e < 0. || s > edge.length_squared() && e > 0.);
    }
    let t = l / (l - r);
    let d = s * (1. - t) + e * t;
    d >= 0. && d <= (1. - t) * edge.length_squared()
}

fn check_sides(lower: &[Vec2], upper: &[Vec2], band: usize) -> Result<(), String> {
    let n = lower.len();
    let diagonal = |i: usize| {
        let j = (i + 1) % n;
        if (lower[j] - lower[i]).perp_dot(upper[j] - upper[i]) >= 0. {
            [lower[j], upper[i]]
        } else {
            [lower[i], upper[j]]
        }
    };
    for i in 0..n {
        let k = (i + 1) % n;
        for j in 0..n {
            let h = (j + 1) % n;
            if i == j || k == j || h == i {
                continue;
            }
            let [bot, top] = diagonal(j);
            for [a, b] in [[lower[i], upper[i]], [lower[k], upper[k]], diagonal(i)] {
                if crosses_side([a, b], [lower[j], lower[h]], top)
                    || crosses_side([b, a], [upper[j], upper[h]], bot)
                {
                    return Err(format!(
                        "loft band {band} sides {} and {} intersect",
                        i + 1,
                        j + 1
                    ));
                }
            }
        }
    }
    Ok(())
}

fn loft(rings: &[&str], taper: bool) -> Result<Mesh, String> {
    let mut sections: Vec<(f32, Vec<Vec2>)> = Vec::with_capacity(rings.len());
    let mut winding = None;
    let mut concave = false;
    for (index, ring) in rings.iter().enumerate() {
        let (z, mut profile) = if taper {
            let fields = ring.split(',').take(6).collect::<Vec<_>>();
            let [z, w, d, offset @ ..] = fields.as_slice() else {
                return Err("taper expects z,width,depth[,x,y]".into());
            };
            let center = match offset {
                [] => Vec2::ZERO,
                [x, y] => vec2(number(x)?, number(y)?),
                _ => return Err("taper expects z,width,depth[,x,y]".into()),
            };
            let (x, y) = (positive(w)? * 0.5, positive(d)? * 0.5);
            (
                number(z)?,
                vec![
                    center + vec2(-x, -y),
                    center + vec2(x, -y),
                    center + vec2(x, y),
                    center + vec2(-x, y),
                ],
            )
        } else {
            let mut parts = ring.split(':');
            let z = number(parts.next().unwrap())?;
            let profile = parts
                .take(129)
                .map(|s| tuple(s).map(Vec2::from_array))
                .collect::<Result<Vec<_>, _>>()?;
            (z, profile)
        };
        let n = profile.len();
        if !(3..=128).contains(&n) {
            return Err("loft requires 3..128 points in each z:x,y:x,y:x,y ring".into());
        }
        if let Some((prev, points)) = sections.last()
            && (*prev >= z || points.len() != n)
        {
            return Err("loft needs ascending z and equal vertex counts".into());
        }
        let mut area = 0.;
        for i in 0..n {
            let (a, b) = (profile[i], profile[(i + 1) % n]);
            area += orient(Vec2::ZERO, a, b);
            if orient(a, b, profile[(i + 2) % n]) == 0. {
                return Err(format!(
                    "loft ring {} repeated or collinear corner {}",
                    index + 1,
                    (i + 1) % n + 1
                ));
            }
            for j in i + 2..n {
                if i == 0 && j == n - 1 {
                    continue;
                }
                if intersects(a, b, profile[j], profile[(j + 1) % n]) {
                    return Err(format!(
                        "loft ring {} segments {} and {} intersect",
                        index + 1,
                        i + 1,
                        j + 1
                    ));
                }
            }
        }
        let ccw = area > 0.;
        if *winding.get_or_insert(ccw) != ccw {
            return Err("loft rings must share a winding".into());
        }
        if !ccw {
            profile[1..].reverse();
        }
        concave |=
            (0..n).any(|i| orient(profile[i], profile[(i + 1) % n], profile[(i + 2) % n]) < 0.);
        sections.push((z, profile));
    }
    let n = sections[0].1.len();
    let mut m = buffers(2 * n + 6 * n * (rings.len() - 1), 2 * n * rings.len() - 4);
    let first = &sections[0];
    let last = &sections[sections.len() - 1];
    for (s, sign) in [(first, -1.), (last, 1.)] {
        let base = m.positions.len() as u32;
        let lo = s.1.iter().copied().reduce(Vec2::min).unwrap();
        let hi = s.1.iter().copied().reduce(Vec2::max).unwrap();
        for &p in &s.1 {
            let f = (p - lo) / (hi - lo);
            vertex(
                &mut m,
                p.extend(s.0),
                Vec3::Z * sign,
                vec2((1. + sign * f.x) * 0.5, 0.75 + 0.25 * f.y),
            );
        }
        // Preserve the original triangle order for existing convex documents.
        let cap = if concave {
            triangulate(&s.1)?
        } else {
            (1..n - 1).flat_map(|i| [0, i, i + 1]).collect()
        };
        for tri in cap.as_chunks::<3>().0 {
            let mut ids = tri.map(|i| base + i as u32);
            if sign < 0. {
                ids.swap(1, 2)
            }
            m.indices.extend(ids);
        }
    }
    let v = |z| 0.75 * (z - first.0) / (last.0 - first.0);
    for (band, pair) in sections.windows(2).enumerate() {
        let (z0, lower) = &pair[0];
        let (z1, upper) = &pair[1];
        if concave {
            check_sides(lower, upper, band + 1)?;
        }
        for i in 0..n {
            let j = (i + 1) % n;
            let k = (i + 2) % n;
            let low = lower[j] - lower[i];
            let high = upper[j] - upper[i];
            let turn = low.perp_dot(lower[k] - lower[j]).signum();
            if low.dot(high) <= 0.
                || high.perp_dot(upper[k] - upper[j]) * turn <= 0.
                || low.perp_dot(upper[k] - upper[j]) * turn <= 0.
                || high.perp_dot(lower[k] - lower[j]) * turn <= 0.
            {
                return Err(
                    "loft twists too far, align starting points or add intermediate rings".into(),
                );
            }
            let pts = [
                lower[i].extend(*z0),
                lower[j].extend(*z0),
                upper[j].extend(*z1),
                upper[i].extend(*z1),
            ];
            let u0 = i as f32 / n as f32;
            let u1 = (i + 1) as f32 / n as f32;
            let uv = [
                vec2(u0, v(*z0)),
                vec2(u1, v(*z0)),
                vec2(u1, v(*z1)),
                vec2(u0, v(*z1)),
            ];
            let indices = if low.perp_dot(high) >= 0. {
                [[0, 1, 3], [1, 2, 3]]
            } else {
                [[0, 1, 2], [0, 2, 3]]
            };
            for ids in indices {
                let [a, b, c] = ids.map(|idx| pts[idx]);
                let normal = (b - a).cross(c - a).normalize();
                for idx in ids {
                    let index = vertex(&mut m, pts[idx], normal, uv[idx]);
                    m.indices.push(index);
                }
            }
        }
    }
    Ok(m)
}

/// Transform normals by the inverse transpose of the local derivative.
pub(crate) fn deform(mesh: &mut Mesh, kind: &str, degrees: f32) -> Result<(), String> {
    if !matches!(kind, "bend" | "twist") || degrees.abs() > 360. {
        return Err("deform needs bend|twist and ±360 degrees".into());
    }
    if degrees == 0. {
        return Ok(());
    }
    let (lo, hi) = mesh
        .positions
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p[2]), hi.max(p[2]))
        });
    if hi - lo < 1e-6 {
        return Err("deform needs local Z span".into());
    }
    let k = degrees.to_radians() / (hi - lo);
    for (p, n) in mesh.positions.iter_mut().zip(&mut mesh.normals) {
        let [x, y, z] = *p;
        let [nx, ny, nz] = *n;
        let a = k * (z - lo);
        let (s, c) = a.sin_cos();
        let normal = if kind == "bend" {
            let scale = 1. - k * x;
            if scale <= 0.001 {
                return Err("bend crosses its radius, reduce angle".into());
            }
            *p = [
                x * c + 2. * (0.5 * a).sin().powi(2) / k,
                y,
                lo + s * scale / k,
            ];
            vec3(nx * c + nz * s / scale, ny, nz * c / scale - nx * s)
        } else {
            *p = [x * c - y * s, x * s + y * c, z];
            vec3(nx * c - ny * s, nx * s + ny * c, nz + k * (y * nx - x * ny))
        };
        *n = normal
            .try_normalize()
            .ok_or("invalid deformed normal")?
            .into();
    }
    for (i, face) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
        let [a, b, c] = face.map(|j| Vec3::from(mesh.positions[j as usize]));
        let n: Vec3 = face
            .iter()
            .map(|j| Vec3::from(mesh.normals[*j as usize]))
            .sum();
        let d = (b - a).cross(c - a).dot(n);
        if !d.is_finite() || d <= 0. {
            return Err(format!(
                "deform folds face {i}, add subdivisions or reduce angle"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn parse(s: &str) -> Result<Mesh, String> {
        let mut tok = s.split_whitespace();
        build(tok.next().unwrap(), &tok.collect::<Vec<_>>())
    }

    fn check_closed(s: &str, expected: usize) {
        let m = parse(s).unwrap_or_else(|e| panic!("{s}: {e}"));
        let count = m.positions.len();
        assert_eq!(m.indices.len(), 3 * expected, "{s}");
        assert_eq!(count, m.normals.len());
        assert_eq!(count, m.uvs.len());
        assert!(m.positions.iter().flatten().all(|x| x.is_finite()));
        assert!(
            m.uvs
                .iter()
                .flatten()
                .all(|&x| (-0.00001..=1.00001).contains(&x)),
            "{s}"
        );
        assert!(
            m.normals.iter().all(|&n| Vec3::from(n).is_normalized()),
            "{s}"
        );
        let mut edges = HashMap::new();
        let mut used = vec![false; count];
        let mut volume = 0.;
        for t in m.indices.as_chunks::<3>().0 {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| i as usize);
            let [u, v, w] = [a, b, c].map(|i| Vec2::from(m.uvs[i]));
            let [p, q, r] = [a, b, c].map(|i| Vec3::from(m.positions[i]));
            let norm = (q - p).cross(r - p);
            assert!(norm.length_squared() > 0., "{s}");
            assert!((u - v).perp_dot(u - w) < 0., "{s}");
            volume += norm.dot(p) / 6.;
            for (i, j) in [(a, b), (b, c), (c, a)] {
                used[i] = true;
                let key = |i: usize| m.positions[i].map(|x| if x == 0. { 0 } else { x.to_bits() });
                let edge = (key(i), key(j));
                assert!(
                    edges.insert(edge, ()).is_none(),
                    "{s} has a duplicate directed edge"
                );
            }
        }
        assert!(volume > 0., "{s}");
        for (p, q) in edges.keys() {
            assert!(
                edges.contains_key(&(*q, *p)),
                "{s} has a crack between {:?} and {:?}",
                p.map(f32::from_bits),
                q.map(f32::from_bits)
            );
        }
        assert!(used.iter().all(|&v| v), "{s}");
    }

    #[test]
    fn sealed_boxes_have_exact_bounds() {
        check_closed("box 1 2 3", 12);
        check_closed("box 1 1 1 .0001 32", 8972);
        for n in [1, 2, 3, 4, 7, 32] {
            let cmd = format!("box 2 3 4 0.125 {n}");
            check_closed(&cmd, 12 + 24 * n + 8 * n * n);
            let p = parse(&cmd).unwrap().positions;
            let bounds = p
                .iter()
                .map(|&v| Vec3::from(v))
                .fold((Vec3::MAX, Vec3::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
            assert_eq!(bounds, (-vec3(1., 1.5, 2.), vec3(1., 1.5, 2.)));
        }
    }
    #[test]
    fn surfaces_of_revolution_are_closed() {
        for (cmd, tris) in [
            ("cylinder 1 2", 124),
            ("cylinder 1 2 3", 8),
            ("cone 0 2 3 5", 8),
            ("cone 2 0 3 4", 6),
            ("cone 2 1 3 16", 60),
            ("sphere 1 3 2", 6),
            ("sphere 2", 960),
            ("torus 1 .4", 1152),
            ("torus 1 .5 3 3", 18),
            ("lathe 6 1,-2 .25,0 2,1 .3,2", 44),
            ("lathe 8 0,-2 2,0 2,1 0,2", 32),
        ] {
            check_closed(cmd, tris);
        }
    }
    #[test]
    fn winding_and_sweep_frames() {
        check_closed("extrude 2 0,0 3,0 1,1 0,3", 12);
        check_closed("extrude 2 0,0 0,3 1,1 3,0", 12);
        check_closed("extrude 2 0,0 1,0 1,1", 8);
        check_closed("tube .1 16 0,0,0 1,0,0 1,1,1 2,2,1", 124);
        check_closed("tube .1 6 0,0,0 0,0,-1", 20);
    }
    #[test]
    fn loft_sections_are_sealed() {
        check_closed(
            "loft 0:0,0:3,0:3,1:1,1:1,3:0,3 1:0,0:2,0:2,.8:.8,.8:.8,2:0,2",
            20,
        );
        check_closed(
            "loft 0:0,0:0,3:1,3:1,1:3,1:3,0 2:0,0:0,3:1,3:1,1:3,1:3,0",
            20,
        );
        assert!(
            parse("loft 0:0,0:1,1:0,1:1,0 1:0,0:1,0:1,1:0,1")
                .unwrap_err()
                .contains("ring 1 segments 1 and 3")
        );
        assert!(
            parse("extrude 1 0,0 1,1 0,1 1,0")
                .unwrap_err()
                .contains("segments 1 and 3")
        );
        check_closed("loft 0:-2,-1:2,-1:2,1:-2,1 3:-1,-1:1,-1:1,1:-1,1", 12);
        check_closed("loft -1:0,0:0,2:2,0 0:0,0:0,1:1,0 1:1,0:1,1:3,0", 14);
        check_closed("loft 0:0,0:2,0:2,2:0,2 1:1,0:2,1:1,2:0,1", 12);
        for cmd in [
            "loft 0:0,0:1,0:0,1 0:0,0:1,0:0,1",
            "loft 0:0,0:1,0:0,1 1:0,0:0,1:1,0",
            "loft 0:0,0:1,0:0,1 1:0,0:1,0:1,1:0,1",
            "loft 0:0,0:3,0:1,1:0,3 1:0,0:1,0:1,1:0,1",
            "loft 0:0,0:1,0:1,1:0,1 1:1,0:1,1:0,1:0,0",
        ] {
            assert!(parse(cmd).is_err(), "accepted {cmd}");
        }
    }

    #[test]
    fn handoff_example_runs_as_a_single_batch() {
        let doc = include_str!("../docs/geometry.md");
        let code = doc
            .split("```text")
            .nth(2)
            .unwrap()
            .split("```")
            .next()
            .unwrap();
        let (scene, _, output) = crate::Scene::default()
            .batch(code, std::path::Path::new("."))
            .unwrap();
        let scene = scene.unwrap();
        assert_eq!(scene.items().len(), 9);
        assert_eq!(
            scene
                .items()
                .iter()
                .map(|d| d.mesh.indices.len() / 3)
                .sum::<usize>(),
            2860
        );
        assert!(output.contains("flagged=0"), "{output}");
    }

    #[test]
    fn invalid_shapes_return_diagnostics() {
        for cmd in [
            "box -1 1 1",
            "box 1 1 1 .5",
            "box 1 1 1 0 33",
            "box 1 1 nan",
            "sphere inf",
            "sphere 1 4 1",
            "cone 0 0 1",
            "torus 1 1",
            "cylinder 1 .2 1024",
            "sphere 1 3 2 1",
            "extrude 1 0,0 1,1 0,1 1,0",
            "extrude 1 0,0 2,0 1,0 1,1",
            "extrude 1 0,0 1,1 0,1 1,0,0",
            "extrude 1 0,0 1,0 1,1 0,0",
            "lathe 8 1,0 1,0",
            "lathe 8 1,0 0,1 1,2",
            "lathe 8 0,0 0,1",
            "tube 1 8 0,0,0 0,0,0",
            "tube .01 8 0,0,0 1,0,0 -1,0,0",
            "sphere 1e-42",
            "sphere 1e40",
            "bad",
        ] {
            assert!(parse(cmd).is_err(), "accepted {cmd}");
        }
    }
}
